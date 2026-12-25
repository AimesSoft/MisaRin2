//! HandRef M3 人台骨架、资产（`legs.glb` / `legs.json`）、`BodyShape` SDF 碰撞场、
//! 末端 IK (`reach`) 与 3D 关节弧线 Gizmo (`ViewportOverlay`)。
//!
//! 坐标系约定（人体空间，米）：Y 向上，人面朝 +Z，人的左侧在 +X，站立时脚底在 y = 0。
//! 场景显示时缩放 `TORSO_SCALE = 0.4` 并以 `figure.center` 居中到原点，与手部参考共用同一相机标尺。

use crate::handref::types::{
    FabricFinish, GarmentKind, HandRefCamera, HandSide, MeshMaterialKind, OverlayCircle,
    OverlayLine, OverlayPolyline, RenderMesh, ShirtFit, ShirtSleeve, TORSO_ANGLE_COUNT,
    TORSO_JOINT_COUNT, UpperFigure, ViewportOverlay,
};
use glam::{DVec3, Mat4, Quat, Vec2, Vec3, Vec4};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::f32::consts::{PI, TAU};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::OnceLock;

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

fn set_dof_deg(angles: &mut TorsoAngles, joint: usize, key: &str, deg: f32) {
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

// ============================================================================
// 基本形、体型与支撑（圆凳 / 坐板 / 圆台）
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct CutPlane {
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub enum PrimitiveShape {
    Ellipsoid { c: Vec3, r: Vec3 },
    Cone { a: Vec3, b: Vec3, r1: f32, r2: f32 },
}

#[derive(Debug, Clone, Copy)]
pub struct BodyPrimitive {
    pub joint: usize,
    pub shape: PrimitiveShape,
    pub cut: Option<CutPlane>,
    pub blend: f32,
    pub center: Vec3,
    pub radius: f32,
    pub is_limb: bool,
}

/// 支撑点（来自 `legs.json`）：静姿坐标 + 最多 3 对 (joint, weight)。
#[derive(Debug, Clone)]
pub struct SupportPoint {
    pub pos: Vec3,
    pub influences: Vec<(usize, f32)>,
}

/// 体型数据（上身男 / 上身女 / 下身）。
#[derive(Debug, Clone)]
pub struct Figure {
    pub half: BodyHalf,
    pub grounded: bool,
    pub center: Vec3,
    pub rest: [Vec3; TORSO_JOINT_COUNT],
    pub offsets: [Vec3; TORSO_JOINT_COUNT],
    pub primitives: Vec<BodyPrimitive>,
    pub support: Vec<SupportPoint>,
}

/// 坐姿座位参数（对应 HandRef `stool.ts`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeatSpec {
    pub pelvis_y: f32,
    pub stool: f32,
    pub board: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum SupportMode {
    Disabled,
    Stool,
    Board,
    Fixed(SeatSpec),
}

pub const STOOL_RADIUS: f32 = 0.10;
pub const STOOL_ROUND: f32 = 0.02;
pub const STOOL_Z: f32 = 0.08;

pub const BOARD_WIDTH: f32 = 0.60;
pub const BOARD_DEPTH: f32 = 0.22;
pub const BOARD_HEIGHT: f32 = 0.036;
pub const BOARD_ROUND: f32 = 0.016;
pub const BOARD_Z: f32 = 0.025;
pub const BOARD_FRONT: f32 = BOARD_Z + BOARD_DEPTH * 0.5;

pub const FLOOR_RADIUS: f32 = 0.45;
pub const FLOOR_HEIGHT: f32 = 0.02;
pub const FLOOR_ROUND: f32 = 0.006;
pub const FLOOR_Z: f32 = 0.126;

const STOOL_HIGHEST: f32 = 0.52;
const STOOL_GAP: f32 = 0.016;
const BOARD_GAP: f32 = 0.008;

/// 某姿态下各关节在人体空间中的位置、朝向与凳面状态。
#[derive(Debug, Clone)]
pub struct TorsoFrames {
    pub half: BodyHalf,
    pub grounded: bool,
    pub q: [Quat; TORSO_JOINT_COUNT],
    pub p: [Vec3; TORSO_JOINT_COUNT],
    pub stool: f32,
    pub board: bool,
    pub fixed_seat: bool,
}

impl TorsoFrames {
    pub fn rest(figure: &Figure) -> Self {
        Self {
            half: figure.half,
            grounded: figure.grounded,
            q: [Quat::IDENTITY; TORSO_JOINT_COUNT],
            p: figure.rest,
            stool: 0.0,
            board: false,
            fixed_seat: false,
        }
    }
}

/// 仅沿骨架执行正向运动学（不落到地上）。
pub fn articulate(figure: &Figure, pose: &[Quat; TORSO_JOINT_COUNT]) -> TorsoFrames {
    let mut frames = TorsoFrames::rest(figure);
    for i in 0..TORSO_JOINT_COUNT {
        let parent = TORSO_PARENT[i];
        if parent < 0 {
            frames.q[i] = pose[i];
            frames.p[i] = figure.offsets[i];
        } else {
            let pi = parent as usize;
            frames.q[i] = (frames.q[pi] * pose[i]).normalize();
            frames.p[i] = frames.p[pi] + frames.q[pi] * figure.offsets[i];
        }
    }
    frames
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 点到凳面/坐板投影范围外的水平距离。
pub fn outside_seat(x: f32, z: f32, board: bool) -> f32 {
    if !board {
        (x.hypot(z - STOOL_Z) - STOOL_RADIUS).max(0.0)
    } else {
        let dx = (x.abs() - BOARD_WIDTH * 0.5).max(0.0);
        let dz = ((z - BOARD_Z).abs() - BOARD_DEPTH * 0.5).max(0.0);
        dx.hypot(dz)
    }
}

fn skin_support_point(figure: &Figure, frames: &TorsoFrames, pt: &SupportPoint) -> Vec3 {
    let mut out = Vec3::ZERO;
    for &(j, w) in &pt.influences {
        let p = frames.p[j] + frames.q[j] * (pt.pos - figure.rest[j]);
        out += p * w;
    }
    out
}

fn seating_factor(frames: &TorsoFrames) -> f32 {
    let raised_r = {
        let hip = frames.p[JOINT_HIP_R];
        let knee = frames.p[JOINT_KNEE_R];
        (knee.z - hip.z).atan2(hip.y - knee.y)
    };
    let raised_l = {
        let hip = frames.p[JOINT_HIP_L];
        let knee = frames.p[JOINT_KNEE_L];
        (knee.z - hip.z).atan2(hip.y - knee.y)
    };
    let ankle_z = frames.p[JOINT_ANKLE_R].z.max(frames.p[JOINT_ANKLE_L].z);
    let front = if frames.board {
        BOARD_FRONT
    } else {
        STOOL_Z + STOOL_RADIUS
    };
    smoothstep(
        40.0_f32.to_radians(),
        70.0_f32.to_radians(),
        raised_r.min(raised_l),
    ) * smoothstep(front, front + STOOL_RADIUS, ankle_z)
}

fn above_stool(figure: &Figure, frames: &TorsoFrames, prim: &BodyPrimitive) -> f32 {
    let place = |at: Vec3| -> Vec3 {
        frames.p[prim.joint] + frames.q[prim.joint] * (at - figure.rest[prim.joint])
    };
    let ball = |c: Vec3, r: f32| -> f32 {
        let out = outside_seat(c.x, c.z, frames.board);
        if out < r {
            c.y - (r * r - out * out).max(0.0).sqrt()
        } else {
            f32::INFINITY
        }
    };
    match prim.shape {
        PrimitiveShape::Cone { a, b, r1, r2 } => {
            let mut low = f32::INFINITY;
            for k in 0..=12 {
                let t = k as f32 / 12.0;
                let r = r1 + (r2 - r1) * t;
                low = low.min(ball(place(a.lerp(b, t)), r));
            }
            low
        }
        PrimitiveShape::Ellipsoid { c, r } => {
            let q_inv = frames.q[prim.joint].conjugate();
            let down = q_inv * Vec3::NEG_Y;
            let depth = (down * r).length();
            if depth <= 1e-6 {
                return f32::INFINITY;
            }
            let local_off = (down * r * r) / depth;
            let bottom = place(c) + frames.q[prim.joint] * local_off;
            if outside_seat(bottom.x, bottom.z, frames.board) == 0.0 {
                bottom.y
            } else {
                f32::INFINITY
            }
        }
    }
}

fn stool_clearance_with_figure(figure: &Figure, frames: &TorsoFrames) -> f32 {
    let gap = if frames.board { BOARD_GAP } else { STOOL_GAP };
    figure.primitives.iter().fold(f32::INFINITY, |low, prim| {
        low.min(above_stool(figure, frames, prim))
    }) - gap
}

/// 凳子所在范围的实际净空（米），按当前腿部位置计算（对应 HandRef `stool.ts:stoolClearance`）。
pub fn stool_clearance(frames: &TorsoFrames) -> f32 {
    if !frames.grounded && frames.half != BodyHalf::Lower {
        return f32::INFINITY;
    }
    stool_clearance_with_figure(lower_figure(), frames)
}

/// 腿让出位置后整张凳子一次出现；允许 1 毫米误差避免目标姿势附近浮点抖动（对应 HandRef `stool.ts:visibleStoolHeight`）。
pub fn visible_stool_height(frames: &TorsoFrames, target_height: f32) -> f32 {
    if frames.fixed_seat {
        return target_height.max(0.0);
    }
    let min_h = if frames.board {
        BOARD_HEIGHT
    } else {
        STOOL_ROUND
    };
    if target_height > min_h && stool_clearance(frames) >= target_height - 0.001 {
        target_height
    } else {
        0.0
    }
}

/// 把站姿移到凳前，双脚对准落座位置并留一个凳沿圆角余量，防止圆凳从裙底内部穿入（对应 HandRef `stool.ts:standInFront`）。
pub fn stand_in_front(standing: &mut TorsoFrames, goal: &TorsoFrames) -> f32 {
    let feet =
        |pose: &TorsoFrames| -> f32 { (pose.p[JOINT_ANKLE_R].z + pose.p[JOINT_ANKLE_L].z) * 0.5 };
    let forward = feet(goal) - feet(standing) + STOOL_ROUND;
    for p in &mut standing.p {
        p.z += forward;
    }
    standing.stool = goal.stool;
    standing.board = goal.board;
    forward
}

/// 将下装人台落到地面 (y = 0) 并计算圆凳/坐板高度。
pub fn settle_frames(figure: &Figure, frames: &mut TorsoFrames, mode: SupportMode) {
    if !figure.grounded {
        return;
    }
    match mode {
        SupportMode::Fixed(seat) => {
            let rise = seat.pelvis_y - frames.p[JOINT_PELVIS].y;
            for p in &mut frames.p {
                p.y += rise;
            }
            frames.board = seat.board;
            frames.stool = seat.stool;
            frames.fixed_seat = true;
            return;
        }
        SupportMode::Board => {
            frames.board = true;
            frames.fixed_seat = false;
        }
        SupportMode::Stool | SupportMode::Disabled => {
            frames.board = false;
            frames.fixed_seat = false;
        }
    }
    let allow = !matches!(mode, SupportMode::Disabled);
    let seated = if allow { seating_factor(frames) } else { 0.0 };
    let mut floor = f32::INFINITY;
    for pt in &figure.support {
        floor = floor.min(skin_support_point(figure, frames, pt).y);
    }
    if !floor.is_finite() {
        floor = 0.0;
    }
    let above = if seated > 0.0 {
        stool_clearance_with_figure(figure, frames)
    } else {
        0.0
    };
    let rise = -floor;
    for p in &mut frames.p {
        p.y += rise;
    }
    frames.stool = (seated * STOOL_HIGHEST).min(above + rise).max(0.0);
}

/// 正向运动学 + 自动落地/落座。
pub fn torso_forward_kinematics(
    figure: &Figure,
    angles: &TorsoAngles,
    mode: SupportMode,
) -> TorsoFrames {
    let pose = torso_pose_from_angles(angles);
    let mut frames = articulate(figure, &pose);
    settle_frames(figure, &mut frames, mode);
    frames
}

/// 获取坐姿预设（`sit` / `kneesTogether`）对应的固定座位。
pub fn preset_seat(preset_id: &str) -> Option<SeatSpec> {
    if preset_id != "sit" && preset_id != "kneesTogether" {
        return None;
    }
    let figure = lower_figure();
    let angles = torso_angles_by_preset(preset_id)?;
    let mode = if preset_id == "sit" {
        SupportMode::Board
    } else {
        SupportMode::Stool
    };
    let frames = torso_forward_kinematics(figure, &angles, mode);
    Some(SeatSpec {
        pelvis_y: frames.p[JOINT_PELVIS].y,
        stool: frames.stool,
        board: frames.board,
    })
}

/// 在两个姿态间沿骨骼局部旋转 SLERP 插值（严格对齐 `skeleton.ts:149-170`，支持从凳前向后落座平移与坐高插值）。
pub fn interpolate_frames(
    figure: &Figure,
    from: &TorsoFrames,
    to: &TorsoFrames,
    share: f32,
) -> TorsoFrames {
    let t = share.clamp(0.0, 1.0);
    if to.fixed_seat && (t - 1.0).abs() <= 1e-7 {
        return to.clone();
    }
    let mut local = [Quat::IDENTITY; TORSO_JOINT_COUNT];
    for i in 0..TORSO_JOINT_COUNT {
        let p = TORSO_PARENT[i];
        let q0 = if p < 0 {
            from.q[i]
        } else {
            (from.q[p as usize].conjugate() * from.q[i]).normalize()
        };
        let q1 = if p < 0 {
            to.q[i]
        } else {
            (to.q[p as usize].conjugate() * to.q[i]).normalize()
        };
        local[i] = q0.slerp(q1, t);
    }
    let mut out = articulate(figure, &local);
    let origin_z = figure.rest[JOINT_PELVIS].z;
    // 还在从凳前落座时按脚底摆放；已经同位坐稳后插值沿用固定座位
    if to.fixed_seat && (from.p[JOINT_PELVIS].z - to.p[JOINT_PELVIS].z).abs() <= 1e-6 {
        let seat = SeatSpec {
            pelvis_y: from.p[JOINT_PELVIS].y + (to.p[JOINT_PELVIS].y - from.p[JOINT_PELVIS].y) * t,
            stool: from.stool + (to.stool - from.stool) * t,
            board: to.board,
        };
        settle_frames(figure, &mut out, SupportMode::Fixed(seat));
        if (from.p[JOINT_PELVIS].z - origin_z).abs() > 1e-6 {
            let dz = from.p[JOINT_PELVIS].z - origin_z;
            for p in &mut out.p {
                p.z += dz;
            }
        }
        return out;
    }

    let mode = if to.board {
        SupportMode::Board
    } else if from.stool > 0.0 || to.stool > 0.0 {
        SupportMode::Stool
    } else {
        SupportMode::Disabled
    };
    settle_frames(figure, &mut out, mode);

    // 从凳前往后坐时，骨盆有额外的水平位移，凳面从起步就固定在身后
    if (from.p[JOINT_PELVIS].z - origin_z).abs() > 1e-6
        || (to.p[JOINT_PELVIS].z - origin_z).abs() > 1e-6
    {
        let dz =
            (from.p[JOINT_PELVIS].z - origin_z) * (1.0 - t) + (to.p[JOINT_PELVIS].z - origin_z) * t;
        for p in &mut out.p {
            p.z += dz;
        }
        out.stool = from.stool * (1.0 - t) + to.stool * t;
    }
    out
}

// ============================================================================
// legs.json 数据解析与上/下身体型构建
// ============================================================================

#[derive(Debug, Deserialize)]
struct LegsJsonData {
    joints: LegsJsonJoints,
    shapes: Vec<LegsJsonShape>,
    support: Vec<Vec<f32>>,
    #[serde(default)]
    contours: Vec<LegsJsonContour>,
}

#[derive(Debug, Deserialize)]
struct LegsJsonJoints {
    hip: [f32; 3],
    knee: [f32; 3],
    ankle: [f32; 3],
    toe: [f32; 3],
}

#[derive(Debug, Deserialize)]
struct LegsJsonShape {
    joint: String,
    central: bool,
    blend: f32,
    cut: bool,
    kind: String,
    numbers: Vec<f32>,
}

/// 单侧下肢轮廓点云（来自 `legs.json` 的 `contours`，用于双腿间隙与碰撞参考）。
#[derive(Debug, Clone, Deserialize)]
pub struct LegsJsonContour {
    pub thigh: Vec<Vec<f32>>,
    pub shin: Vec<Vec<f32>>,
    pub heel: Vec<Vec<f32>>,
    pub forefoot: Vec<Vec<f32>>,
}

/// 读取 `legs.json` 中的左右腿分段轮廓数据（thigh / shin / heel / forefoot）。
pub fn lower_leg_contours() -> &'static [LegsJsonContour] {
    &parse_legs_json().contours
}

fn make_primitive(
    joint: usize,
    shape: PrimitiveShape,
    blend: f32,
    cut: Option<CutPlane>,
) -> BodyPrimitive {
    let (center, radius) = match shape {
        PrimitiveShape::Ellipsoid { c, r } => (c, r.x.max(r.y).max(r.z)),
        PrimitiveShape::Cone { a, b, r1, r2 } => ((a + b) * 0.5, a.distance(b) * 0.5 + r1.max(r2)),
    };
    let is_limb = matches!(
        joint,
        JOINT_ELBOW_R
            | JOINT_ELBOW_L
            | JOINT_HIP_R
            | JOINT_KNEE_R
            | JOINT_ANKLE_R
            | JOINT_TOE_R
            | JOINT_HIP_L
            | JOINT_KNEE_L
            | JOINT_ANKLE_L
            | JOINT_TOE_L
    ) || (matches!(joint, JOINT_SHOULDER_R | JOINT_SHOULDER_L)
        && matches!(shape, PrimitiveShape::Cone { .. }));
    BodyPrimitive {
        joint,
        shape,
        cut,
        blend,
        center,
        radius,
        is_limb,
    }
}

fn mirror_primitive_shape(shape: PrimitiveShape) -> PrimitiveShape {
    match shape {
        PrimitiveShape::Ellipsoid { c, r } => PrimitiveShape::Ellipsoid { c: mirror_x(c), r },
        PrimitiveShape::Cone { a, b, r1, r2 } => PrimitiveShape::Cone {
            a: mirror_x(a),
            b: mirror_x(b),
            r1,
            r2,
        },
    }
}

fn parse_legs_json() -> &'static LegsJsonData {
    static CACHE: OnceLock<LegsJsonData> = OnceLock::new();
    CACHE.get_or_init(|| {
        serde_json::from_str(LEGS_JSON).expect("embedded legs.json must be valid JSON")
    })
}

fn build_upper_figure(male: bool) -> Figure {
    let legs = parse_legs_json();
    let hip_cut = CutPlane {
        point: Vec3::new(0.0, 0.74, 0.0),
        normal: Vec3::NEG_Y,
    };
    let neck_cut = CutPlane {
        point: Vec3::new(0.0, 1.56, -0.01),
        normal: Vec3::new(0.0, 1.0, 0.15).normalize(),
    };

    let mut rest = [Vec3::ZERO; TORSO_JOINT_COUNT];
    rest[JOINT_PELVIS] = Vec3::new(0.0, 0.97, 0.0);
    rest[JOINT_CHEST] = Vec3::new(0.0, 1.10, -0.01);
    rest[JOINT_NECK] = Vec3::new(0.0, 1.465, -0.03);
    if male {
        rest[JOINT_SHOULDER_R] = Vec3::new(-0.185, 1.395, -0.03);
        rest[JOINT_ELBOW_R] = Vec3::new(-0.195, 1.10, -0.04);
        rest[JOINT_WRIST_R] = Vec3::new(-0.195, 0.845, -0.02);
    } else {
        rest[JOINT_SHOULDER_R] = Vec3::new(-0.163, 1.392, -0.03);
        rest[JOINT_ELBOW_R] = Vec3::new(-0.174, 1.105, -0.04);
        rest[JOINT_WRIST_R] = Vec3::new(-0.186, 0.865, -0.02);
    }
    rest[JOINT_SHOULDER_L] = mirror_x(rest[JOINT_SHOULDER_R]);
    rest[JOINT_ELBOW_L] = mirror_x(rest[JOINT_ELBOW_R]);
    rest[JOINT_WRIST_L] = mirror_x(rest[JOINT_WRIST_R]);
    rest[JOINT_HIP_R] = Vec3::from_array(legs.joints.hip);
    rest[JOINT_KNEE_R] = Vec3::from_array(legs.joints.knee);
    rest[JOINT_ANKLE_R] = Vec3::from_array(legs.joints.ankle);
    rest[JOINT_TOE_R] = Vec3::from_array(legs.joints.toe);
    rest[JOINT_HIP_L] = mirror_x(rest[JOINT_HIP_R]);
    rest[JOINT_KNEE_L] = mirror_x(rest[JOINT_KNEE_R]);
    rest[JOINT_ANKLE_L] = mirror_x(rest[JOINT_ANKLE_R]);
    rest[JOINT_TOE_L] = mirror_x(rest[JOINT_TOE_R]);

    let mut offsets = [Vec3::ZERO; TORSO_JOINT_COUNT];
    for i in 0..TORSO_JOINT_COUNT {
        let p = TORSO_PARENT[i];
        offsets[i] = if p < 0 {
            rest[i]
        } else {
            rest[i] - rest[p as usize]
        };
    }

    let mut primitives = Vec::new();
    let e = |cx, cy, cz, rx, ry, rz| PrimitiveShape::Ellipsoid {
        c: Vec3::new(cx, cy, cz),
        r: Vec3::new(rx, ry, rz),
    };
    let cn = |ax, ay, az, bx, by, bz, r1, r2| PrimitiveShape::Cone {
        a: Vec3::new(ax, ay, az),
        b: Vec3::new(bx, by, bz),
        r1,
        r2,
    };

    if male {
        primitives.push(make_primitive(
            JOINT_PELVIS,
            e(0.0, 0.90, -0.01, 0.162, 0.12, 0.108),
            0.0,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_CHEST,
            e(0.0, 1.06, 0.0, 0.136, 0.10, 0.094),
            0.05,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_CHEST,
            e(0.0, 1.24, -0.008, 0.142, 0.17, 0.11),
            0.06,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_CHEST,
            e(0.0, 1.33, 0.018, 0.158, 0.085, 0.092),
            0.05,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_NECK,
            cn(0.0, 1.46, -0.024, 0.0, 1.58, -0.008, 0.063, 0.056),
            0.035,
            Some(neck_cut),
        ));

        let right_parts: [(usize, usize, PrimitiveShape, f32, Option<CutPlane>); 7] = [
            (
                JOINT_PELVIS,
                JOINT_PELVIS,
                cn(-0.09, 0.90, 0.0, -0.10, 0.70, 0.01, 0.084, 0.072),
                0.04,
                Some(hip_cut),
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                e(-0.098, 1.355, 0.008, 0.084, 0.068, 0.072),
                0.04,
                None,
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                e(-0.088, 1.335, -0.06, 0.084, 0.10, 0.046),
                0.04,
                None,
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                cn(-0.028, 1.468, -0.038, -0.16, 1.386, -0.036, 0.046, 0.041),
                0.05,
                None,
            ),
            (
                JOINT_SHOULDER_R,
                JOINT_SHOULDER_L,
                e(-0.188, 1.358, -0.03, 0.05, 0.068, 0.054),
                0.04,
                None,
            ),
            (
                JOINT_SHOULDER_R,
                JOINT_SHOULDER_L,
                cn(-0.186, 1.364, -0.03, -0.195, 1.11, -0.04, 0.044, 0.037),
                0.03,
                None,
            ),
            (
                JOINT_ELBOW_R,
                JOINT_ELBOW_L,
                cn(-0.195, 1.08, -0.04, -0.195, 0.852, -0.02, 0.04, 0.026),
                0.025,
                None,
            ),
        ];
        for (jr, jl, sh, bl, cut) in right_parts {
            primitives.push(make_primitive(jr, sh, bl, cut));
            primitives.push(make_primitive(jl, mirror_primitive_shape(sh), bl, cut));
        }
    } else {
        primitives.push(make_primitive(
            JOINT_PELVIS,
            e(0.0, 0.895, -0.016, 0.17, 0.125, 0.112),
            0.0,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_CHEST,
            e(0.0, 1.08, -0.004, 0.112, 0.10, 0.08),
            0.06,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_CHEST,
            e(0.0, 1.25, -0.014, 0.122, 0.16, 0.092),
            0.06,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_CHEST,
            e(0.0, 1.345, -0.004, 0.136, 0.075, 0.076),
            0.05,
            None,
        ));
        primitives.push(make_primitive(
            JOINT_NECK,
            cn(0.0, 1.44, -0.028, 0.0, 1.58, -0.008, 0.051, 0.045),
            0.035,
            Some(neck_cut),
        ));

        let right_parts: [(usize, usize, PrimitiveShape, f32, Option<CutPlane>); 8] = [
            (
                JOINT_PELVIS,
                JOINT_PELVIS,
                cn(-0.088, 0.90, 0.0, -0.096, 0.70, 0.01, 0.088, 0.075),
                0.04,
                Some(hip_cut),
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                e(-0.066, 1.262, 0.062, 0.06, 0.062, 0.056),
                0.035,
                None,
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                e(-0.086, 1.36, 0.0, 0.074, 0.06, 0.06),
                0.04,
                None,
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                e(-0.076, 1.335, -0.056, 0.074, 0.094, 0.038),
                0.04,
                None,
            ),
            (
                JOINT_CHEST,
                JOINT_CHEST,
                cn(-0.024, 1.458, -0.038, -0.14, 1.388, -0.036, 0.037, 0.034),
                0.05,
                None,
            ),
            (
                JOINT_SHOULDER_R,
                JOINT_SHOULDER_L,
                e(-0.164, 1.362, -0.03, 0.041, 0.058, 0.045),
                0.04,
                None,
            ),
            (
                JOINT_SHOULDER_R,
                JOINT_SHOULDER_L,
                cn(-0.163, 1.368, -0.03, -0.174, 1.115, -0.04, 0.036, 0.031),
                0.03,
                None,
            ),
            (
                JOINT_ELBOW_R,
                JOINT_ELBOW_L,
                cn(-0.174, 1.086, -0.04, -0.186, 0.872, -0.02, 0.033, 0.022),
                0.025,
                None,
            ),
        ];
        for (jr, jl, sh, bl, cut) in right_parts {
            primitives.push(make_primitive(jr, sh, bl, cut));
            primitives.push(make_primitive(jl, mirror_primitive_shape(sh), bl, cut));
        }
    }

    Figure {
        half: BodyHalf::Upper,
        grounded: false,
        center: Vec3::new(0.0, 1.17, 0.0),
        rest,
        offsets,
        primitives,
        support: Vec::new(),
    }
}

fn build_lower_figure() -> Figure {
    let legs = parse_legs_json();
    let rib_cut = CutPlane {
        point: Vec3::new(0.0, 1.19, 0.0),
        normal: Vec3::Y,
    };

    let mut rest = [Vec3::ZERO; TORSO_JOINT_COUNT];
    rest[JOINT_PELVIS] = Vec3::new(0.0, 0.97, 0.0);
    rest[JOINT_CHEST] = Vec3::new(0.0, 1.055, 0.055);
    rest[JOINT_NECK] = Vec3::new(0.0, 1.465, -0.03);
    rest[JOINT_SHOULDER_R] = Vec3::new(-0.163, 1.392, -0.03);
    rest[JOINT_ELBOW_R] = Vec3::new(-0.174, 1.105, -0.04);
    rest[JOINT_WRIST_R] = Vec3::new(-0.186, 0.865, -0.02);
    rest[JOINT_SHOULDER_L] = mirror_x(rest[JOINT_SHOULDER_R]);
    rest[JOINT_ELBOW_L] = mirror_x(rest[JOINT_ELBOW_R]);
    rest[JOINT_WRIST_L] = mirror_x(rest[JOINT_WRIST_R]);
    rest[JOINT_HIP_R] = Vec3::from_array(legs.joints.hip);
    rest[JOINT_KNEE_R] = Vec3::from_array(legs.joints.knee);
    rest[JOINT_ANKLE_R] = Vec3::from_array(legs.joints.ankle);
    rest[JOINT_TOE_R] = Vec3::from_array(legs.joints.toe);
    rest[JOINT_HIP_L] = mirror_x(rest[JOINT_HIP_R]);
    rest[JOINT_KNEE_L] = mirror_x(rest[JOINT_KNEE_R]);
    rest[JOINT_ANKLE_L] = mirror_x(rest[JOINT_ANKLE_R]);
    rest[JOINT_TOE_L] = mirror_x(rest[JOINT_TOE_R]);

    let mut offsets = [Vec3::ZERO; TORSO_JOINT_COUNT];
    for i in 0..TORSO_JOINT_COUNT {
        let p = TORSO_PARENT[i];
        offsets[i] = if p < 0 {
            rest[i]
        } else {
            rest[i] - rest[p as usize]
        };
    }

    let joint_pair = |name: &str| -> (usize, usize) {
        match name {
            "pelvis" => (JOINT_PELVIS, JOINT_PELVIS),
            "chest" => (JOINT_CHEST, JOINT_CHEST),
            "hip" => (JOINT_HIP_R, JOINT_HIP_L),
            "knee" => (JOINT_KNEE_R, JOINT_KNEE_L),
            "ankle" => (JOINT_ANKLE_R, JOINT_ANKLE_L),
            "toe" => (JOINT_TOE_R, JOINT_TOE_L),
            _ => (JOINT_PELVIS, JOINT_PELVIS),
        }
    };

    let mut primitives = Vec::new();
    for sh in &legs.shapes {
        let a = Vec3::new(sh.numbers[0], sh.numbers[1], sh.numbers[2]);
        let b = Vec3::new(sh.numbers[3], sh.numbers[4], sh.numbers[5]);
        let shape = if sh.kind == "cone" {
            PrimitiveShape::Cone {
                a,
                b,
                r1: sh.numbers[6],
                r2: sh.numbers[7],
            }
        } else {
            PrimitiveShape::Ellipsoid { c: a, r: b }
        };
        let cut = if sh.cut { Some(rib_cut) } else { None };
        let (jr, jl) = joint_pair(&sh.joint);
        if sh.central {
            primitives.push(make_primitive(jr, shape, sh.blend, cut));
        } else {
            primitives.push(make_primitive(jr, shape, sh.blend, cut));
            primitives.push(make_primitive(
                jl,
                mirror_primitive_shape(shape),
                sh.blend,
                cut,
            ));
        }
    }

    let mut support = Vec::with_capacity(legs.support.len());
    for row in &legs.support {
        if row.len() < 5 {
            continue;
        }
        let pos = Vec3::new(row[0], row[1], row[2]);
        let mut influences = Vec::new();
        let mut k = 3;
        while k + 1 < row.len() {
            influences.push((row[k] as usize, row[k + 1]));
            k += 2;
        }
        support.push(SupportPoint { pos, influences });
    }

    Figure {
        half: BodyHalf::Lower,
        grounded: true,
        center: Vec3::new(0.0, 0.56, 0.0),
        rest,
        offsets,
        primitives,
        support,
    }
}

pub fn upper_figure(kind: UpperFigure) -> &'static Figure {
    static MALE: OnceLock<Figure> = OnceLock::new();
    static FEMALE: OnceLock<Figure> = OnceLock::new();
    match kind {
        UpperFigure::Male => MALE.get_or_init(|| build_upper_figure(true)),
        UpperFigure::Female => FEMALE.get_or_init(|| build_upper_figure(false)),
    }
}

pub fn lower_figure() -> &'static Figure {
    static LOWER: OnceLock<Figure> = OnceLock::new();
    LOWER.get_or_init(build_lower_figure)
}

pub fn figure_for(half: BodyHalf, upper: UpperFigure) -> &'static Figure {
    match half {
        BodyHalf::Upper => upper_figure(upper),
        BodyHalf::Lower => lower_figure(),
    }
}

// ============================================================================
// SDF 与 BodyShape 碰撞场（含肘窝/膝窝 Crevice、Press、腿部受压）
// ============================================================================

#[inline]
pub fn round_cone_sdf(p: Vec3, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    let ba = b - a;
    let l2 = ba.length_squared();
    if l2 < 1e-12 {
        return p.distance(a) - r1.max(r2);
    }
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let q = pa * l2 - ba * y;
    let x2 = q.length_squared();
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if y.signum() * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).max(0.0).sqrt() + y * rr) * il2 - r1
}

#[inline]
pub fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-6 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
fn shape_sdf(shape: PrimitiveShape, p: Vec3) -> f32 {
    match shape {
        PrimitiveShape::Cone { a, b, r1, r2 } => round_cone_sdf(p, a, b, r1, r2),
        PrimitiveShape::Ellipsoid { c, r } => {
            let d = p - c;
            let pe = d / r;
            let qe = pe / r;
            let k0 = pe.length();
            let k1 = qe.length();
            let dist = if k1 > 1e-12 {
                k0 * (k0 - 1.0) / k1
            } else {
                -r.x.min(r.y).min(r.z)
            };
            if dist <= 0.0 {
                return dist;
            }
            let bx = (d.x.abs() - r.x).max(0.0);
            let by = (d.y.abs() - r.y).max(0.0);
            let bz = (d.z.abs() - r.z).max(0.0);
            dist.max((bx * bx + by * by + bz * bz).sqrt())
        }
    }
}

#[inline]
fn primitive_sdf(prim: &BodyPrimitive, p: Vec3) -> f32 {
    let d = shape_sdf(prim.shape, p);
    if let Some(cut) = prim.cut {
        d.max((p - cut.point).dot(cut.normal))
    } else {
        d
    }
}

#[derive(Debug, Clone, Copy)]
struct Crevice {
    root: usize,
    bend: usize,
    end: usize,
    proximal: u32,
    distal: u32,
    length: f32,
    at: Vec3,
    across: Vec3,
    into: Vec3,
    width: f32,
}

#[derive(Debug, Clone, Copy)]
struct PressPair {
    one: u32,
    other: u32,
    joined: u32,
}

#[derive(Debug, Clone)]
pub struct BodyShape {
    figure: &'static Figure,
    pub crevice: f32,
    to_rest_rot: [[f32; 9]; TORSO_JOINT_COUNT],
    to_rest_trans: [Vec3; TORSO_JOINT_COUNT],
    last_to_rest_rot: [[f32; 9]; TORSO_JOINT_COUNT],
    last_to_rest_trans: [Vec3; TORSO_JOINT_COUNT],
    centers: Vec<Vec3>,
    motion: Vec<f32>,
    posed: Option<TorsoFrames>,
    crevices: [Crevice; 2],
    presses: Vec<PressPair>,
    shins_mask: u32,
    pub all_mask: u32,
    pub trunk_mask: u32,
    pub limb_masks: [u32; 2],
}

impl BodyShape {
    pub fn new(figure: &'static Figure, crevice: f32) -> Self {
        let mask_of = |pred: &dyn Fn(&BodyPrimitive) -> bool| -> u32 {
            let mut m = 0u32;
            for (i, p) in figure.primitives.iter().enumerate() {
                if i < 31 && pred(p) {
                    m |= 1u32 << i;
                }
            }
            m
        };

        let all_mask = mask_of(&|_| true);
        let trunk_mask = mask_of(&|p| !p.is_limb);
        let limb_r = mask_of(&|p| p.is_limb && joint_side(p.joint) == Some(HandSide::Right));
        let limb_l = mask_of(&|p| p.is_limb && joint_side(p.joint) == Some(HandSide::Left));
        let shins_mask = mask_of(&|p| {
            matches!(
                p.joint,
                JOINT_KNEE_R | JOINT_ANKLE_R | JOINT_KNEE_L | JOINT_ANKLE_L
            )
        });

        let make_crevice = |side: HandSide| -> Crevice {
            let (root, bend, end) = match (figure.half, side) {
                (BodyHalf::Upper, HandSide::Right) => {
                    (JOINT_SHOULDER_R, JOINT_ELBOW_R, JOINT_WRIST_R)
                }
                (BodyHalf::Upper, HandSide::Left) => {
                    (JOINT_SHOULDER_L, JOINT_ELBOW_L, JOINT_WRIST_L)
                }
                (BodyHalf::Lower, HandSide::Right) => (JOINT_HIP_R, JOINT_KNEE_R, JOINT_ANKLE_R),
                (BodyHalf::Lower, HandSide::Left) => (JOINT_HIP_L, JOINT_KNEE_L, JOINT_ANKLE_L),
            };
            let pelvis = if figure.grounded { trunk_mask } else { 0 };
            let proximal = pelvis
                | mask_of(&|p| p.joint == root && matches!(p.shape, PrimitiveShape::Cone { .. }));
            let distal = mask_of(&|p| {
                (p.joint == bend && matches!(p.shape, PrimitiveShape::Cone { .. }))
                    || (figure.grounded && p.joint == end)
            });
            Crevice {
                root,
                bend,
                end,
                proximal,
                distal,
                length: figure.rest[bend].distance(figure.rest[end]),
                at: Vec3::ZERO,
                across: Vec3::Y,
                into: Vec3::Z,
                width: 0.0,
            }
        };

        let presses = if figure.half == BodyHalf::Lower {
            vec![PressPair {
                one: limb_r,
                other: limb_l,
                joined: trunk_mask,
            }]
        } else {
            vec![
                PressPair {
                    one: mask_of(&|p| p.joint == JOINT_ELBOW_R),
                    other: mask_of(&|p| p.joint != JOINT_ELBOW_R && p.joint != JOINT_SHOULDER_R),
                    joined: 0,
                },
                PressPair {
                    one: mask_of(&|p| p.joint == JOINT_ELBOW_L),
                    other: mask_of(&|p| p.joint != JOINT_ELBOW_L && p.joint != JOINT_SHOULDER_L),
                    joined: 0,
                },
            ]
        };

        let n = figure.primitives.len();
        Self {
            figure,
            crevice,
            to_rest_rot: [[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]; TORSO_JOINT_COUNT],
            to_rest_trans: [Vec3::ZERO; TORSO_JOINT_COUNT],
            last_to_rest_rot: [[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]; TORSO_JOINT_COUNT],
            last_to_rest_trans: [Vec3::ZERO; TORSO_JOINT_COUNT],
            centers: vec![Vec3::ZERO; n],
            motion: vec![f32::INFINITY; n],
            posed: None,
            crevices: [make_crevice(HandSide::Right), make_crevice(HandSide::Left)],
            presses,
            shins_mask,
            all_mask,
            trunk_mask,
            limb_masks: [limb_r, limb_l],
        }
    }

    pub fn set_pose(&mut self, frames: &TorsoFrames) {
        if let Some(ref prev) = self.posed {
            for (i, prim) in self.figure.primitives.iter().enumerate() {
                let dp = frames.p[prim.joint].distance(prev.p[prim.joint]);
                let da = prev.q[prim.joint].angle_between(frames.q[prim.joint]);
                let arm = prim.center.distance(self.figure.rest[prim.joint]) + prim.radius;
                self.motion[i] = dp + da * arm;
            }
        }
        let first_pose = self.posed.is_none();
        self.posed = Some(frames.clone());
        self.last_to_rest_rot = self.to_rest_rot;
        self.last_to_rest_trans = self.to_rest_trans;

        for j in 0..TORSO_JOINT_COUNT {
            let q = frames.q[j];
            let (x, y, z, w) = (q.x, q.y, q.z, q.w);
            let m = [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + w * z),
                2.0 * (x * z - w * y),
                2.0 * (x * y - w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + w * x),
                2.0 * (x * z + w * y),
                2.0 * (y * z - w * x),
                1.0 - 2.0 * (x * x + y * y),
            ];
            let pj = frames.p[j];
            let rest = self.figure.rest[j];
            let tx = rest.x - (m[0] * pj.x + m[1] * pj.y + m[2] * pj.z);
            let ty = rest.y - (m[3] * pj.x + m[4] * pj.y + m[5] * pj.z);
            let tz = rest.z - (m[6] * pj.x + m[7] * pj.y + m[8] * pj.z);
            self.to_rest_rot[j] = m;
            self.to_rest_trans[j] = Vec3::new(tx, ty, tz);
        }

        for (i, prim) in self.figure.primitives.iter().enumerate() {
            let j = prim.joint;
            self.centers[i] = frames.p[j] + frames.q[j] * (prim.center - self.figure.rest[j]);
        }

        if self.crevice > 0.0 {
            for c in &mut self.crevices {
                c.at = frames.p[c.bend];
                let u = (frames.p[c.root] - c.at).normalize_or_zero();
                let f = (frames.p[c.end] - c.at).normalize_or_zero();
                let flexion = PI - u.dot(f).clamp(-1.0, 1.0).acos();
                let fold = if self.figure.grounded {
                    smoothstep(110.0_f32.to_radians(), 140.0_f32.to_radians(), flexion)
                } else {
                    0.0
                };
                c.width = self.crevice
                    * smoothstep(50.0_f32.to_radians(), 90.0_f32.to_radians(), flexion)
                    * (1.0 + fold);
                c.across = (u - f).normalize_or_zero();
                c.into = (u + f).normalize_or_zero();
            }
        }

        if first_pose {
            self.last_to_rest_rot = self.to_rest_rot;
            self.last_to_rest_trans = self.to_rest_trans;
            for m in &mut self.motion {
                *m = 0.0;
            }
        }
    }

    pub fn stationary(&self) -> bool {
        self.motion.iter().all(|&m| m <= 1e-7)
    }

    pub fn moved(&self, mut mask: u32) -> f32 {
        let mut max_m = 0.0f32;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            max_m = max_m.max(self.motion[i]);
        }
        max_m
    }

    #[inline]
    fn rest_point(&self, joint: usize, p: Vec3) -> Vec3 {
        let m = self.to_rest_rot[joint];
        let t = self.to_rest_trans[joint];
        Vec3::new(
            m[0] * p.x + m[1] * p.y + m[2] * p.z + t.x,
            m[3] * p.x + m[4] * p.y + m[5] * p.z + t.y,
            m[6] * p.x + m[7] * p.y + m[8] * p.z + t.z,
        )
    }

    #[inline]
    fn last_rest_point(&self, joint: usize, p: Vec3) -> Vec3 {
        let m = self.last_to_rest_rot[joint];
        let t = self.last_to_rest_trans[joint];
        Vec3::new(
            m[0] * p.x + m[1] * p.y + m[2] * p.z + t.x,
            m[3] * p.x + m[4] * p.y + m[5] * p.z + t.y,
            m[6] * p.x + m[7] * p.y + m[8] * p.z + t.z,
        )
    }

    pub fn carry(&self, p: Vec3, reach: f32) -> Option<Vec3> {
        let mut parts = [f32::INFINITY; 32];
        let mask = self.nearby(p, reach, &mut parts);
        if mask == 0 {
            return None;
        }
        let mut best_joint = 0usize;
        let mut closest = f32::INFINITY;
        let mut bits = mask;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if parts[i] < closest {
                closest = parts[i];
                best_joint = self.figure.primitives[i].joint;
            }
        }
        let rest_p = self.last_rest_point(best_joint, p);
        let m = self.to_rest_rot[best_joint];
        let t = self.to_rest_trans[best_joint];
        let r = rest_p - t;
        Some(Vec3::new(
            m[0] * r.x + m[3] * r.y + m[6] * r.z,
            m[1] * r.x + m[4] * r.y + m[7] * r.z,
            m[2] * r.x + m[5] * r.y + m[8] * r.z,
        ))
    }

    fn nearby(&self, p: Vec3, reach: f32, parts: &mut [f32; 32]) -> u32 {
        let mut mask = 0u32;
        for (i, prim) in self.figure.primitives.iter().enumerate() {
            if i >= 31 {
                break;
            }
            let far = prim.radius + reach + prim.blend;
            if p.distance_squared(self.centers[i]) > far * far {
                continue;
            }
            let rp = self.rest_point(prim.joint, p);
            let d = primitive_sdf(prim, rp);
            if d <= reach + prim.blend {
                mask |= 1u32 << i;
                parts[i] = d;
            }
        }
        mask
    }

    fn union_parts(&self, mask: u32, parts: &[f32; 32]) -> f32 {
        if mask == 0 {
            return f32::INFINITY;
        }
        let first = mask.trailing_zeros() as usize;
        let mut d = parts[first];
        let mut bits = mask & (mask - 1);
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            d = smooth_union(d, parts[i], self.figure.primitives[i].blend);
        }
        d
    }

    fn nearest_parts(mut mask: u32, parts: &[f32; 32]) -> f32 {
        let mut best = f32::INFINITY;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            best = best.min(parts[i]);
        }
        best
    }

    fn combine(&self, p: Vec3, mask: u32, parts: &[f32; 32]) -> f32 {
        let mut d = self.union_parts(mask, parts);
        if self.crevice <= 0.0 || mask == 0 {
            return d;
        }
        if self.figure.grounded {
            d = d.max(2.0 * self.crevice - p.y);
        }
        for pair in &self.presses {
            if (mask & pair.one) == 0 || (mask & pair.other) == 0 {
                continue;
            }
            let apart = (Self::nearest_parts(mask & pair.one, parts)
                - Self::nearest_parts(mask & pair.other, parts))
            .abs()
                * 0.5;
            let joined_d = if pair.joined != 0 {
                Self::nearest_parts(mask & pair.joined, parts)
            } else {
                f32::INFINITY
            };
            d = d.max((self.crevice - apart).min(joined_d));
        }
        for c in &self.crevices {
            if c.width <= 0.0 || (mask & c.proximal) == 0 || (mask & c.distal) == 0 {
                continue;
            }
            let rel = p - c.at;
            let into = rel.dot(c.into);
            if into <= 0.0 {
                continue;
            }
            let across = rel.dot(c.across).abs();
            let slot = d.max(c.width.min(into) - across);
            let blend = if self.shins_mask != 0 && c.length > 1e-4 {
                smoothstep(0.5, 0.85, into / c.length)
            } else {
                0.0
            };
            if blend > 0.0 {
                let thigh = self.union_parts(mask & !self.shins_mask, parts);
                let shin = self.union_parts(mask & self.shins_mask, parts);
                let side = thigh.min(shin);
                let opp = thigh.max(shin);
                let gap = side.max(c.width + (side - opp) * 0.5);
                d = slot + (d.max(gap) - slot) * blend;
            } else {
                d = slot;
            }
        }
        d
    }

    pub fn sample(&self, p: Vec3, reach: f32) -> (u32, f32) {
        let mut parts = [f32::INFINITY; 32];
        let mask = self.nearby(p, reach, &mut parts);
        let d = self.combine(p, mask, &parts);
        (mask, d)
    }

    pub fn distance(&self, p: Vec3, mask: u32) -> f32 {
        let mut parts = [f32::INFINITY; 32];
        let mut bits = mask;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let prim = &self.figure.primitives[i];
            parts[i] = primitive_sdf(prim, self.rest_point(prim.joint, p));
        }
        self.combine(p, mask, &parts)
    }

    pub fn gradient(&self, p: Vec3, mask: u32) -> (Vec3, f32) {
        let h = 5e-4;
        let a = self.distance(p + Vec3::new(h, -h, -h), mask);
        let b = self.distance(p + Vec3::new(-h, -h, h), mask);
        let c = self.distance(p + Vec3::new(-h, h, -h), mask);
        let d = self.distance(p + Vec3::new(h, h, h), mask);
        let k = 1.0 / (4.0 * h);
        let grad = Vec3::new(
            (a - b - c + d) * k,
            (-a - b + c + d) * k,
            (-a + b - c + d) * k,
        );
        (grad, (a + b + c + d) * 0.25)
    }

    pub fn normal(&self, p: Vec3, mask: u32) -> Vec3 {
        self.gradient(p, mask).0.normalize_or_zero()
    }

    /// 从当前姿态换到 `frames` 时人台表面点移动距离的上界（米，对齐 `bodyShape.ts:travelTo`）。
    pub fn travel_to(&self, frames: &TorsoFrames) -> f32 {
        let Some(ref from) = self.posed else {
            return 0.0;
        };
        if !self.figure.grounded {
            return self
                .figure
                .primitives
                .iter()
                .map(|prim| {
                    let dp = frames.p[prim.joint].distance(from.p[prim.joint]);
                    let da = from.q[prim.joint].angle_between(frames.q[prim.joint]);
                    let arm = prim.center.distance(self.figure.rest[prim.joint]) + prim.radius;
                    dp + da * arm
                })
                .fold(0.0f32, f32::max);
        }
        self.figure
            .primitives
            .iter()
            .map(|prim| {
                let offset = prim.center - self.figure.rest[prim.joint];
                let c0 = from.p[prim.joint] + from.q[prim.joint] * offset;
                let c1 = frames.p[prim.joint] + frames.q[prim.joint] * offset;
                c0.distance(c1)
                    + prim.radius * from.q[prim.joint].angle_between(frames.q[prim.joint])
            })
            .fold(0.0f32, f32::max)
    }

    /// 深屈膝时压缩臀/大腿显示网格，给夹在膝窝的布料留出与碰撞体一致的空间。
    pub fn compress_thighs(&self, rest_positions: &[[f32; 3]], posed: &mut [[f32; 3]]) {
        if self.crevice <= 0.0 {
            return;
        }
        for c in &self.crevices {
            if c.width <= self.crevice {
                continue;
            }
            let knee_rest = self.figure.rest[c.bend];
            let fold = c.width / self.crevice - 1.0;
            let reach = 4.0 * c.width;
            for i in 0..posed.len().min(rest_positions.len()) {
                let rp = rest_positions[i];
                if rp[0] * knee_rest.x < 0.0 || rp[1] <= knee_rest.y {
                    continue;
                }
                let p = Vec3::from_array(posed[i]);
                let rel = p - c.at;
                let into = rel.dot(c.into);
                let blend = if c.length > 1e-4 {
                    smoothstep(0.5, 0.85, into / c.length)
                } else {
                    0.0
                };
                if blend <= 0.0 {
                    continue;
                }
                let mut parts = [f32::INFINITY; 32];
                let mask = self.nearby(p, reach, &mut parts);
                if (mask & c.distal) == 0 || (mask & c.proximal) == 0 {
                    continue;
                }
                let thigh = self.union_parts(mask & !self.shins_mask, &parts);
                let shin = self.union_parts(mask & self.shins_mask, &parts);
                let plane = c.width - rel.dot(c.across);
                let comp = thigh.max(c.width + (thigh - shin) * 0.5);
                let depth = plane + (comp - plane) * blend;
                if depth <= 0.0 {
                    continue;
                }
                let shift = depth
                    * fold
                    * smoothstep(0.0, 0.5, blend)
                    * (1.0 - smoothstep(reach * 0.5, reach, shin));
                let shifted = p + c.across * shift;
                posed[i] = shifted.to_array();
            }
        }
    }

    /// 软最小蒙皮权重（返回最多 4 个 `(joint, weight)`，总和为 1）。
    pub fn skin_weights(&self, p: Vec3, mask: u32) -> ([u16; 4], [f32; 4]) {
        let mut nearest = [f32::INFINITY; TORSO_JOINT_COUNT];
        for (i, prim) in self.figure.primitives.iter().enumerate() {
            if i >= 31 || (mask & (1u32 << i)) == 0 {
                continue;
            }
            let d = primitive_sdf(prim, self.rest_point(prim.joint, p));
            nearest[prim.joint] = nearest[prim.joint].min(d);
        }
        let min_d = nearest.iter().copied().fold(f32::INFINITY, f32::min);
        let mut list: Vec<(usize, f32)> = nearest
            .iter()
            .enumerate()
            .filter(|(_, d)| d.is_finite())
            .map(|(j, &d)| {
                let z = (d - min_d) / 0.03;
                (j, (-z * z).exp())
            })
            .filter(|(_, w)| *w > 1e-3)
            .collect();
        list.sort_by(|a, b| b.1.total_cmp(&a.1));
        list.truncate(4);
        let sum: f32 = list.iter().map(|(_, w)| *w).sum();
        let mut js = [0u16; 4];
        let mut ws = [0.0f32; 4];
        if sum > 1e-8 {
            for (k, &(j, w)) in list.iter().enumerate() {
                js[k] = j as u16;
                ws[k] = w / sum;
            }
        } else {
            ws[0] = 1.0;
        }
        (js, ws)
    }
}

// ============================================================================
// legs.glb 加载器（2912 顶点 / 5652 三角形 / WEIGHTS_0 u8 ÷ 255.0）与蒙皮
// ============================================================================

/// 加载后的下身真实腿部网格（静止姿态）。
#[derive(Debug, Clone)]
pub struct LegMesh {
    pub rest_positions: Vec<[f32; 3]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl LegMesh {
    /// 从标准 GLB 2.0 二进制字节解析 `POSITION`、`JOINTS_0`、`WEIGHTS_0`（u8 自动 `/ 255.0`）与三角形索引。
    pub fn from_glb_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
            return Err("无效的 GLB 魔数".into());
        }
        let u32_le = |off: usize| -> u32 {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let version = u32_le(4);
        if version != 2 {
            return Err(format!("不支持的 GLB 版本: {version}"));
        }
        let json_len = u32_le(12) as usize;
        if &bytes[16..20] != b"JSON" || 20 + json_len + 8 > bytes.len() {
            return Err("GLB JSON chunk 损坏".into());
        }
        let json_str = std::str::from_utf8(&bytes[20..20 + json_len])
            .map_err(|e| format!("GLB JSON UTF-8 错误: {e}"))?;
        let bin_hdr = 20 + json_len;
        let bin_len = u32_le(bin_hdr) as usize;
        if &bytes[bin_hdr + 4..bin_hdr + 8] != b"BIN\0" || bin_hdr + 8 + bin_len > bytes.len() {
            return Err("GLB BIN chunk 损坏".into());
        }
        let bin = &bytes[bin_hdr + 8..bin_hdr + 8 + bin_len];

        let root: serde_json::Value =
            serde_json::from_str(json_str).map_err(|e| format!("GLB JSON 解析失败: {e}"))?;
        let prim = &root["meshes"][0]["primitives"][0];
        let attrs = &prim["attributes"];
        let accessors = root["accessors"].as_array().ok_or("GLB 缺少 accessors")?;
        let views = root["bufferViews"]
            .as_array()
            .ok_or("GLB 缺少 bufferViews")?;

        let slice_of = |acc_idx: usize| -> Result<(&[u8], usize, u64), String> {
            let acc = &accessors[acc_idx];
            let bv_idx = acc["bufferView"]
                .as_u64()
                .ok_or("accessor 缺少 bufferView")? as usize;
            let bv = &views[bv_idx];
            let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let len = bv["byteLength"]
                .as_u64()
                .ok_or("bufferView 缺少 byteLength")? as usize;
            let count = acc["count"].as_u64().ok_or("accessor 缺少 count")? as usize;
            let comp = acc["componentType"]
                .as_u64()
                .ok_or("accessor 缺少 componentType")?;
            if off + len > bin.len() {
                return Err("GLB bufferView 越界".into());
            }
            Ok((&bin[off..off + len], count, comp))
        };

        let pos_acc = attrs["POSITION"].as_u64().ok_or("缺少 POSITION")? as usize;
        let jnt_acc = attrs["JOINTS_0"].as_u64().ok_or("缺少 JOINTS_0")? as usize;
        let wgt_acc = attrs["WEIGHTS_0"].as_u64().ok_or("缺少 WEIGHTS_0")? as usize;
        let idx_acc = prim["indices"].as_u64().ok_or("缺少 indices")? as usize;

        let (pos_bytes, vcount, pos_comp) = slice_of(pos_acc)?;
        if pos_comp != 5126 || pos_bytes.len() < vcount * 12 {
            return Err("POSITION 格式不是 f32x3".into());
        }
        let mut rest_positions = Vec::with_capacity(vcount);
        for i in 0..vcount {
            let b = i * 12;
            let x = f32::from_le_bytes(pos_bytes[b..b + 4].try_into().unwrap());
            let y = f32::from_le_bytes(pos_bytes[b + 4..b + 8].try_into().unwrap());
            let z = f32::from_le_bytes(pos_bytes[b + 8..b + 12].try_into().unwrap());
            rest_positions.push([x, y, z]);
        }

        let (jnt_bytes, jcount, jnt_comp) = slice_of(jnt_acc)?;
        if jcount != vcount {
            return Err("JOINTS_0 数量与顶点不匹配".into());
        }
        let mut joints = Vec::with_capacity(vcount);
        match jnt_comp {
            5121 => {
                for i in 0..vcount {
                    let b = i * 4;
                    joints.push([
                        jnt_bytes[b] as u16,
                        jnt_bytes[b + 1] as u16,
                        jnt_bytes[b + 2] as u16,
                        jnt_bytes[b + 3] as u16,
                    ]);
                }
            }
            5123 => {
                for i in 0..vcount {
                    let b = i * 8;
                    joints.push([
                        u16::from_le_bytes([jnt_bytes[b], jnt_bytes[b + 1]]),
                        u16::from_le_bytes([jnt_bytes[b + 2], jnt_bytes[b + 3]]),
                        u16::from_le_bytes([jnt_bytes[b + 4], jnt_bytes[b + 5]]),
                        u16::from_le_bytes([jnt_bytes[b + 6], jnt_bytes[b + 7]]),
                    ]);
                }
            }
            _ => return Err(format!("不支持的 JOINTS_0 类型: {jnt_comp}")),
        }

        let (wgt_bytes, wcount, wgt_comp) = slice_of(wgt_acc)?;
        if wcount != vcount {
            return Err("WEIGHTS_0 数量与顶点不匹配".into());
        }
        let mut weights = Vec::with_capacity(vcount);
        match wgt_comp {
            5121 => {
                // legs.glb 使用 u8 归一化字节权重，显式除以 255.0 还原为 0..=1
                for i in 0..vcount {
                    let b = i * 4;
                    weights.push([
                        wgt_bytes[b] as f32 / 255.0,
                        wgt_bytes[b + 1] as f32 / 255.0,
                        wgt_bytes[b + 2] as f32 / 255.0,
                        wgt_bytes[b + 3] as f32 / 255.0,
                    ]);
                }
            }
            5126 => {
                for i in 0..vcount {
                    let b = i * 16;
                    weights.push([
                        f32::from_le_bytes(wgt_bytes[b..b + 4].try_into().unwrap()),
                        f32::from_le_bytes(wgt_bytes[b + 4..b + 8].try_into().unwrap()),
                        f32::from_le_bytes(wgt_bytes[b + 8..b + 12].try_into().unwrap()),
                        f32::from_le_bytes(wgt_bytes[b + 12..b + 16].try_into().unwrap()),
                    ]);
                }
            }
            _ => return Err(format!("不支持的 WEIGHTS_0 类型: {wgt_comp}")),
        }

        let (idx_bytes, icount, idx_comp) = slice_of(idx_acc)?;
        let mut indices = Vec::with_capacity(icount);
        match idx_comp {
            5123 => {
                for i in 0..icount {
                    let b = i * 2;
                    indices.push(u16::from_le_bytes([idx_bytes[b], idx_bytes[b + 1]]) as u32);
                }
            }
            5125 => {
                for i in 0..icount {
                    let b = i * 4;
                    indices.push(u32::from_le_bytes(idx_bytes[b..b + 4].try_into().unwrap()));
                }
            }
            _ => return Err(format!("不支持的 indices 类型: {idx_comp}")),
        }

        Ok(Self {
            rest_positions,
            joints,
            weights,
            indices,
        })
    }

    pub fn from_glb_path(path: &Path) -> Result<Self, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
        Self::from_glb_bytes(&bytes)
    }

    /// 加载内置 `legs.glb`（2912 顶点、5652 三角形），支持外部资产覆盖且全 6 端（含 WASM）零路径依赖。
    pub fn load_default() -> Result<&'static Self, String> {
        static CACHE: OnceLock<Result<LegMesh, String>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let zip_bytes = decode_base64(LEGS_GLB_ZIP_B64)?;
                let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
                    .map_err(|e| format!("解压内置 legs.glb.zip 失败: {e}"))?;
                let mut file = archive
                    .by_index(0)
                    .map_err(|e| format!("读取内置 legs.glb 条目失败: {e}"))?;
                let mut glb = Vec::with_capacity(file.size() as usize);
                file.read_to_end(&mut glb)
                    .map_err(|e| format!("读取内置 legs.glb 内容失败: {e}"))?;
                Self::from_glb_bytes(&glb)
            })
            .as_ref()
            .map_err(|e| e.clone())
    }

    /// 将腿部网格按当前姿态蒙皮并执行膝窝压缩，转换为场景空间 `RenderMesh`（`part_id = 1`）。
    pub fn to_posed_render_mesh(
        &self,
        figure: &Figure,
        frames: &TorsoFrames,
        body: Option<&BodyShape>,
    ) -> RenderMesh {
        let mut mats = [Mat4::IDENTITY; TORSO_JOINT_COUNT];
        for j in 0..TORSO_JOINT_COUNT {
            let bind_inv = Mat4::from_translation(-figure.rest[j]);
            let cur = Mat4::from_rotation_translation(frames.q[j], frames.p[j]);
            mats[j] = cur * bind_inv;
        }
        let mut posed = vec![[0.0f32; 3]; self.rest_positions.len()];
        for i in 0..self.rest_positions.len() {
            let p = Vec3::from_array(self.rest_positions[i]);
            let mut acc = Vec3::ZERO;
            for k in 0..4 {
                let w = self.weights[i][k];
                if w <= 0.0 {
                    continue;
                }
                let j = (self.joints[i][k] as usize).min(TORSO_JOINT_COUNT - 1);
                acc += mats[j].transform_point3(p) * w;
            }
            posed[i] = acc.to_array();
        }
        if let Some(b) = body {
            b.compress_thighs(&self.rest_positions, &mut posed);
        }

        let mut scene_pos = Vec::with_capacity(posed.len());
        for p in &posed {
            let s = (Vec3::from_array(*p) - figure.center) * TORSO_SCALE;
            scene_pos.push(s.to_array());
        }
        let normals = compute_vertex_normals(&scene_pos, &self.indices);
        RenderMesh {
            positions: scene_pos,
            normals,
            colors: None,
            indices: self.indices.clone(),
            part_id: 1,
            material: MeshMaterialKind::Mannequin,
            base_color: DRESS_FORM_COLOR,
            fabric_finish: Some(DRESS_FORM_FINISH),
            double_sided: false,
            front_face_shadow_only: false,
            ..Default::default()
        }
    }
}

/// 人台与圆台/圆凳/坐板统一的浅灰亚麻色 `#b9b4ab`（对应 HandRef `DRESS_FORM_COLOR`）。
pub const DRESS_FORM_COLOR: [f32; 3] = [
    0xb9 as f32 / 255.0,
    0xb4 as f32 / 255.0,
    0xab as f32 / 255.0,
];
/// 人台与圆台/圆凳/坐板统一的亚麻物理材质（对应 HandRef `DRESS_FORM_FINISH`）。
pub const DRESS_FORM_FINISH: FabricFinish = FabricFinish {
    roughness: 0.9,
    sheen: 0.35,
    sheen_roughness: 0.7,
    specular_intensity: 0.2,
    clearcoat: 0.0,
    clearcoat_roughness: 0.0,
};
/// 上半身人台 Surface Nets 网格采样间距（米，对应 HandRef `dressForm.ts:CELL = 0.008`）。
pub const DRESS_FORM_CELL: f32 = 0.008;

/// 人台亚麻色 `#b9b4ab`（向后兼容别名）。
pub const MANNEQUIN_COLOR: [f32; 3] = DRESS_FORM_COLOR;
/// 圆凳/坐板/圆台亚麻色 `#b9b4ab`（统一对齐原版 `DRESS_FORM_COLOR`）。
pub const PROP_COLOR: [f32; 3] = DRESS_FORM_COLOR;

/// 计算三角形网格的平滑顶点法线。
pub fn compute_vertex_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let p0 = Vec3::from_array(positions[i0]);
        let p1 = Vec3::from_array(positions[i1]);
        let p2 = Vec3::from_array(positions[i2]);
        let n = (p1 - p0).cross(p2 - p0);
        acc[i0] += n;
        acc[i1] += n;
        acc[i2] += n;
    }
    acc.into_iter()
        .map(|n| n.normalize_or(Vec3::Y).to_array())
        .collect()
}

// ============================================================================
// 上半身男/女人台 SDF Surface Nets + 平面切口封盖（dressForm.ts + surfaceNets.ts + clip.ts）
// ============================================================================

/// 单根骨骼在静姿人体空间中的平滑融合 SDF 与切平面（对应 `bodyShape.ts:jointShape`）。
#[derive(Debug, Clone)]
pub struct JointShape {
    parts: Vec<BodyPrimitive>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub cut: Option<CutPlane>,
}

impl JointShape {
    #[inline]
    pub fn distance(&self, p: Vec3) -> f32 {
        let mut d = f32::INFINITY;
        for part in &self.parts {
            let pd = shape_sdf(part.shape, p);
            d = if !d.is_finite() {
                pd
            } else {
                smooth_union(d, pd, part.blend)
            };
        }
        d
    }
}

/// 提取某根骨骼上的基本形融合距离场、包围盒与切平面；该骨骼无基本形时返回 `None`。
pub fn joint_shape(figure: &Figure, joint: usize) -> Option<JointShape> {
    let parts: Vec<BodyPrimitive> = figure
        .primitives
        .iter()
        .copied()
        .filter(|p| p.joint == joint)
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut bounds_min = Vec3::splat(f32::INFINITY);
    let mut bounds_max = Vec3::splat(f32::NEG_INFINITY);
    let mut cut = None;
    for p in &parts {
        let ext = Vec3::splat(p.radius);
        bounds_min = bounds_min.min(p.center - ext);
        bounds_max = bounds_max.max(p.center + ext);
        if cut.is_none() && p.cut.is_some() {
            cut = p.cut;
        }
    }
    Some(JointShape {
        parts,
        bounds_min,
        bounds_max,
        cut,
    })
}

/// 等值面或平面裁剪后的三维带法线网格（对应 `surfaceNets.ts:SurfaceMesh`）。
#[derive(Debug, Clone)]
pub struct SurfaceMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// 立方体 12 条棱端点（角点编号 3 bit 依次为 x, y, z）。
const CUBE_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// Surface Nets 等值面提取 + 1 步牛顿法零等值面投影 + SDF 梯度平滑法线（1:1 对齐 `src/math/surfaceNets.ts`）。
pub fn surface_nets<F>(field: F, bounds_min: Vec3, bounds_max: Vec3, cell: f32) -> SurfaceMesh
where
    F: Fn(Vec3) -> f32,
{
    let origin = bounds_min - Vec3::splat(cell);
    let size = (bounds_max + Vec3::splat(cell)) - origin;
    let nx = (size.x / cell).ceil().max(1.0) as usize + 1;
    let ny = (size.y / cell).ceil().max(1.0) as usize + 1;
    let nz = (size.z / cell).ceil().max(1.0) as usize + 1;
    let n = [nx, ny, nz];
    let at = |i: usize, j: usize, k: usize| -> usize { i + nx * (j + ny * k) };

    let mut values = vec![0.0f32; nx * ny * nz];
    for k in 0..nz {
        let z = origin.z + k as f32 * cell;
        for j in 0..ny {
            let y = origin.y + j as f32 * cell;
            for i in 0..nx {
                let x = origin.x + i as f32 * cell;
                values[at(i, j, k)] = field(Vec3::new(x, y, z));
            }
        }
    }

    let cx_len = nx - 1;
    let cy_len = ny - 1;
    let cz_len = nz - 1;
    let mut cell_vertex = vec![-1i32; cx_len * cy_len * cz_len];
    let cell_at = |i: usize, j: usize, k: usize| -> usize { i + cx_len * (j + cy_len * k) };

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let eps = cell * 0.25;

    for k in 0..cz_len {
        for j in 0..cy_len {
            for i in 0..cx_len {
                let mut corner = [0.0f32; 8];
                let mut inside = 0usize;
                for c in 0..8 {
                    let v = values[at(i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1))];
                    corner[c] = v;
                    if v < 0.0 {
                        inside += 1;
                    }
                }
                if inside == 0 || inside == 8 {
                    continue;
                }

                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                let mut sz = 0.0f32;
                let mut count = 0usize;
                for &(a, b) in &CUBE_EDGES {
                    if (corner[a] < 0.0) == (corner[b] < 0.0) {
                        continue;
                    }
                    let t = corner[a] / (corner[a] - corner[b]);
                    let ax = (a & 1) as f32;
                    let ay = ((a >> 1) & 1) as f32;
                    let az = ((a >> 2) & 1) as f32;
                    let bx = (b & 1) as f32;
                    let by = ((b >> 1) & 1) as f32;
                    let bz = ((b >> 2) & 1) as f32;
                    sx += ax + (bx - ax) * t;
                    sy += ay + (by - ay) * t;
                    sz += az + (bz - az) * t;
                    count += 1;
                }
                let inv_c = 1.0 / count as f32;
                let mut p = origin
                    + Vec3::new(
                        i as f32 + sx * inv_c,
                        j as f32 + sy * inv_c,
                        k as f32 + sz * inv_c,
                    ) * cell;

                // 一步牛顿迭代投影到零等值面，随后在表面点处重算 SDF 梯度作为平滑顶点法线
                let mut gx = field(p + Vec3::X * eps) - field(p - Vec3::X * eps);
                let mut gy = field(p + Vec3::Y * eps) - field(p - Vec3::Y * eps);
                let mut gz = field(p + Vec3::Z * eps) - field(p - Vec3::Z * eps);
                let g2 = gx * gx + gy * gy + gz * gz;
                if g2 > 0.0 {
                    let step = (field(p) * 2.0 * eps) / g2;
                    p -= Vec3::new(gx, gy, gz) * step;
                    gx = field(p + Vec3::X * eps) - field(p - Vec3::X * eps);
                    gy = field(p + Vec3::Y * eps) - field(p - Vec3::Y * eps);
                    gz = field(p + Vec3::Z * eps) - field(p - Vec3::Z * eps);
                }
                let g = Vec3::new(gx, gy, gz);
                let gl = g.length();
                let nrm = if gl > 1e-12 { g / gl } else { Vec3::Y };
                cell_vertex[cell_at(i, j, k)] = positions.len() as i32;
                positions.push(p.to_array());
                normals.push(nrm.to_array());
            }
        }
    }

    let mut indices: Vec<u32> = Vec::new();
    for axis in 0..3 {
        let u = (axis + 1) % 3;
        let w = (axis + 2) % 3;
        let mut step = [0usize; 3];
        step[axis] = 1;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = [i, j, k];
                    if c[axis] + 1 >= n[axis]
                        || c[u] == 0
                        || c[w] == 0
                        || c[u] >= n[u] - 1
                        || c[w] >= n[w] - 1
                    {
                        continue;
                    }
                    let v0 = values[at(i, j, k)];
                    let v1 = values[at(i + step[0], j + step[1], k + step[2])];
                    if (v0 < 0.0) == (v1 < 0.0) {
                        continue;
                    }

                    let offsets: [(isize, isize); 4] = [(-1, -1), (0, -1), (0, 0), (-1, 0)];
                    let mut quad = [0u32; 4];
                    for (qi, &(du, dw)) in offsets.iter().enumerate() {
                        let mut q = [i as isize, j as isize, k as isize];
                        q[u] += du;
                        q[w] += dw;
                        quad[qi] = cell_vertex[cell_at(q[0] as usize, q[1] as usize, q[2] as usize)]
                            as u32;
                    }
                    let [a, b, cc, d] = if v0 < 0.0 {
                        quad
                    } else {
                        [quad[0], quad[3], quad[2], quad[1]]
                    };
                    let pa = Vec3::from_array(positions[a as usize]);
                    let pb = Vec3::from_array(positions[b as usize]);
                    let pc = Vec3::from_array(positions[cc as usize]);
                    let pd = Vec3::from_array(positions[d as usize]);
                    if pa.distance_squared(pc) <= pb.distance_squared(pd) {
                        indices.extend_from_slice(&[a, b, cc, a, cc, d]);
                    } else {
                        indices.extend_from_slice(&[a, b, d, b, cc, d]);
                    }
                }
            }
        }
    }

    SurfaceMesh {
        positions,
        normals,
        indices,
    }
}

/// 沿切平面精确裁剪封闭网格并生成独立顶点的平面三角扇封口盖子（1:1 对齐 `src/math/clip.ts:clipMesh`）。
///
/// 去掉 `dot(p - cut.point, cut.normal) >= 0` 的一侧；切口盖子拥有独立顶点，法线严格等于切平面外法线 `cut.normal`。
pub fn clip_mesh(mesh: &SurfaceMesh, cut: CutPlane) -> SurfaceMesh {
    let vcount = mesh.positions.len();
    let cut_pt = DVec3::new(cut.point.x as f64, cut.point.y as f64, cut.point.z as f64);
    let cut_normal_vec = cut.normal.normalize_or(Vec3::Y);
    let cut_n = DVec3::new(
        cut_normal_vec.x as f64,
        cut_normal_vec.y as f64,
        cut_normal_vec.z as f64,
    );

    let mut side = Vec::with_capacity(vcount);
    for p in &mesh.positions {
        let pv = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        side.push((pv - cut_pt).dot(cut_n));
    }

    let mut out_positions: Vec<[f32; 3]> = Vec::new();
    let mut out_normals: Vec<[f32; 3]> = Vec::new();
    let mut out_indices: Vec<u32> = Vec::new();

    let add = |pos: &mut Vec<[f32; 3]>, nrm: &mut Vec<[f32; 3]>, p: Vec3, n: Vec3| -> u32 {
        let idx = pos.len() as u32;
        pos.push(p.to_array());
        nrm.push(n.to_array());
        idx
    };

    let mut kept: HashMap<u32, u32> = HashMap::new();
    let mut crossings: HashMap<u64, u32> = HashMap::new();
    let mut rim: BTreeMap<u32, u32> = BTreeMap::new();

    for tri in mesh.indices.chunks_exact(3) {
        let mut polygon: Vec<u32> = Vec::with_capacity(4);
        let mut from: Option<u32> = None;
        let mut to: Option<u32> = None;

        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let a_in = side[a as usize] < 0.0;
            let b_in = side[b as usize] < 0.0;
            if a_in {
                let kv = *kept.entry(a).or_insert_with(|| {
                    add(
                        &mut out_positions,
                        &mut out_normals,
                        Vec3::from_array(mesh.positions[a as usize]),
                        Vec3::from_array(mesh.normals[a as usize]),
                    )
                });
                polygon.push(kv);
            }
            if a_in == b_in {
                continue;
            }
            let (i, j) = if a < b { (a, b) } else { (b, a) };
            let key = ((i as u64) << 32) | (j as u64);
            let cv = *crossings.entry(key).or_insert_with(|| {
                let si = side[i as usize];
                let sj = side[j as usize];
                let t = (si / (si - sj)) as f32;
                let pi = Vec3::from_array(mesh.positions[i as usize]);
                let pj = Vec3::from_array(mesh.positions[j as usize]);
                let ni = Vec3::from_array(mesh.normals[i as usize]);
                let nj = Vec3::from_array(mesh.normals[j as usize]);
                let p = pi.lerp(pj, t);
                let n = ni.lerp(nj, t).normalize_or(cut_normal_vec);
                add(&mut out_positions, &mut out_normals, p, n)
            });
            polygon.push(cv);
            if a_in {
                from = Some(cv);
            } else {
                to = Some(cv);
            }
        }

        for k in 2..polygon.len() {
            out_indices.extend_from_slice(&[polygon[0], polygon[k - 1], polygon[k]]);
        }
        if let (Some(f), Some(t_end)) = (from, to) {
            rim.insert(f, t_end);
        }
    }

    // 封口盖子：每圈切口环复制独立顶点，法线严格等于切平面外法线 cut_normal_vec，绕序与侧面相反以确保水密外向
    while let Some(&start) = rim.keys().next() {
        let mut loop_verts: Vec<u32> = Vec::new();
        let mut v = start;
        while let Some(next) = rim.remove(&v) {
            loop_verts.push(v);
            v = next;
        }
        if loop_verts.len() < 3 {
            continue;
        }
        let mut sum = Vec3::ZERO;
        let points: Vec<Vec3> = loop_verts
            .iter()
            .map(|&vi| {
                let p = Vec3::from_array(out_positions[vi as usize]);
                sum += p;
                p
            })
            .collect();
        let center_p = sum / (points.len() as f32);
        let center = add(
            &mut out_positions,
            &mut out_normals,
            center_p,
            cut_normal_vec,
        );
        let ring: Vec<u32> = points
            .iter()
            .map(|&p| add(&mut out_positions, &mut out_normals, p, cut_normal_vec))
            .collect();
        for k in 0..ring.len() {
            out_indices.extend_from_slice(&[center, ring[(k + 1) % ring.len()], ring[k]]);
        }
    }

    SurfaceMesh {
        positions: out_positions,
        normals: out_normals,
        indices: out_indices,
    }
}

#[derive(Debug, Clone)]
struct BoneMeshPart {
    joint: usize,
    local_positions: Vec<[f32; 3]>,
    local_normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

fn upper_bone_parts(kind: UpperFigure) -> &'static Vec<BoneMeshPart> {
    static MALE_PARTS: OnceLock<Vec<BoneMeshPart>> = OnceLock::new();
    static FEMALE_PARTS: OnceLock<Vec<BoneMeshPart>> = OnceLock::new();
    let build = |fig: &Figure| -> Vec<BoneMeshPart> {
        let mut parts = Vec::new();
        for joint in 0..TORSO_JOINT_COUNT {
            let Some(shape) = joint_shape(fig, joint) else {
                continue;
            };
            let whole = surface_nets(
                |p| shape.distance(p),
                shape.bounds_min,
                shape.bounds_max,
                DRESS_FORM_CELL,
            );
            let clipped = if let Some(cut) = shape.cut {
                clip_mesh(&whole, cut)
            } else {
                whole
            };
            let origin = fig.rest[joint];
            let local_positions = clipped
                .positions
                .into_iter()
                .map(|p| (Vec3::from_array(p) - origin).to_array())
                .collect();
            parts.push(BoneMeshPart {
                joint,
                local_positions,
                local_normals: clipped.normals,
                indices: clipped.indices,
            });
        }
        parts
    };
    match kind {
        UpperFigure::Male => MALE_PARTS.get_or_init(|| build(upper_figure(UpperFigure::Male))),
        UpperFigure::Female => {
            FEMALE_PARTS.get_or_init(|| build(upper_figure(UpperFigure::Female)))
        }
    }
}

/// 生成当前姿态的上身（男/女，Surface Nets + 切口平面封盖）或下身（真实 `legs.glb`）人台 `RenderMesh`（`part_id = 1`）。
pub fn build_mannequin_mesh(
    half: BodyHalf,
    upper: UpperFigure,
    frames: &TorsoFrames,
    body: Option<&BodyShape>,
) -> RenderMesh {
    match half {
        BodyHalf::Lower => {
            let fig = lower_figure();
            if let Ok(legs) = LegMesh::load_default() {
                legs.to_posed_render_mesh(fig, frames, body)
            } else {
                RenderMesh {
                    positions: Vec::new(),
                    normals: Vec::new(),
                    colors: None,
                    indices: Vec::new(),
                    part_id: 1,
                    material: MeshMaterialKind::Mannequin,
                    base_color: DRESS_FORM_COLOR,
                    fabric_finish: Some(DRESS_FORM_FINISH),
                    double_sided: false,
                    front_face_shadow_only: false,
                    ..Default::default()
                }
            }
        }
        BodyHalf::Upper => {
            let fig = upper_figure(upper);
            let parts = upper_bone_parts(upper);
            let total_verts: usize = parts.iter().map(|p| p.local_positions.len()).sum();
            let total_idx: usize = parts.iter().map(|p| p.indices.len()).sum();
            let mut positions = Vec::with_capacity(total_verts);
            let mut normals = Vec::with_capacity(total_verts);
            let mut indices = Vec::with_capacity(total_idx);
            for part in parts {
                let base = positions.len() as u32;
                let pj = frames.p[part.joint];
                let qj = frames.q[part.joint];
                for (&lp, &ln) in part.local_positions.iter().zip(part.local_normals.iter()) {
                    let wp = pj + qj * Vec3::from_array(lp);
                    let sp = (wp - fig.center) * TORSO_SCALE;
                    let wn = (qj * Vec3::from_array(ln)).normalize_or(Vec3::Y);
                    positions.push(sp.to_array());
                    normals.push(wn.to_array());
                }
                for &i in &part.indices {
                    indices.push(base + i);
                }
            }
            RenderMesh {
                positions,
                normals,
                colors: None,
                indices,
                part_id: 1,
                material: MeshMaterialKind::Mannequin,
                base_color: DRESS_FORM_COLOR,
                fabric_finish: Some(DRESS_FORM_FINISH),
                double_sided: false,
                front_face_shadow_only: false,
                ..Default::default()
            }
        }
    }
}

/// 生成带 7 点上沿圆弧倒角 × 96 段旋转体（Lathe）圆盘/圆凳柱网格，含独立平面法线的顶盖与底盖（对齐 `DressedForm.ts:support`）。
fn append_lathe_support_disc(
    out_pos: &mut Vec<[f32; 3]>,
    out_nrm: &mut Vec<[f32; 3]>,
    out_idx: &mut Vec<u32>,
    figure_center: Vec3,
    cx: f32,
    y_bot: f32,
    y_top: f32,
    cz: f32,
    radius: f32,
    round: f32,
    segs: usize,
) {
    let height = (y_top - y_bot).max(1e-4);
    let r_bevel = round.min(height).min(radius * 0.95);
    let to_scene = |p: Vec3| ((p - figure_center) * TORSO_SCALE).to_array();

    // 1. 独立底盖（平面法线严格为 -Y）
    let bot_center_idx = out_pos.len() as u32;
    out_pos.push(to_scene(Vec3::new(cx, y_bot, cz)));
    out_nrm.push([0.0, -1.0, 0.0]);
    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        let p = Vec3::new(cx + radius * theta.cos(), y_bot, cz + radius * theta.sin());
        out_pos.push(to_scene(p));
        out_nrm.push([0.0, -1.0, 0.0]);
    }
    for i in 0..segs as u32 {
        let d0 = bot_center_idx + 1 + i;
        let d1 = d0 + 1;
        out_idx.extend_from_slice(&[bot_center_idx, d0, d1]);
    }

    // 2. 侧壁（若 height > r_bevel）+ 7 点四分之一圆弧上沿倒角（96 段解析平滑法线）
    // 轮廓环序列：(r, y, nr, ny) 从下往上
    let mut rings: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(8);
    if height > r_bevel + 1e-6 {
        rings.push((radius, y_bot, 1.0, 0.0));
    }
    for k in 0..7 {
        let a = (k as f32 / 6.0) * (PI * 0.5);
        let ca = a.cos();
        let sa = a.sin();
        let r = (radius - r_bevel) + r_bevel * ca;
        let y = (y_top - r_bevel) + r_bevel * sa;
        rings.push((r, y, ca, sa));
    }

    let side_base = out_pos.len() as u32;
    let stride = (segs + 1) as u32;
    for &(r, y, nr, ny) in &rings {
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * TAU;
            let ct = theta.cos();
            let st = theta.sin();
            out_pos.push(to_scene(Vec3::new(cx + r * ct, y, cz + r * st)));
            out_nrm.push(
                Vec3::new(nr * ct, ny, nr * st)
                    .normalize_or(Vec3::Y)
                    .to_array(),
            );
        }
    }
    for ri in 0..(rings.len() as u32 - 1) {
        for i in 0..segs as u32 {
            let a0 = side_base + ri * stride + i;
            let a1 = a0 + 1;
            let b0 = a0 + stride;
            let b1 = b0 + 1;
            out_idx.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        }
    }

    // 3. 独立顶盖（平面法线严格为 +Y）
    let top_r = (radius - r_bevel).max(0.0);
    if top_r > 1e-6 {
        let top_center_idx = out_pos.len() as u32;
        out_pos.push(to_scene(Vec3::new(cx, y_top, cz)));
        out_nrm.push([0.0, 1.0, 0.0]);
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * TAU;
            let p = Vec3::new(cx + top_r * theta.cos(), y_top, cz + top_r * theta.sin());
            out_pos.push(to_scene(p));
            out_nrm.push([0.0, 1.0, 0.0]);
        }
        for i in 0..segs as u32 {
            let t0 = top_center_idx + 1 + i;
            let t1 = t0 + 1;
            out_idx.extend_from_slice(&[top_center_idx, t1, t0]);
        }
    }
}

/// 生成圆凳托板下方的 96 段直圆柱立柱（带独立顶底平面盖）。
fn append_smooth_cylinder(
    out_pos: &mut Vec<[f32; 3]>,
    out_nrm: &mut Vec<[f32; 3]>,
    out_idx: &mut Vec<u32>,
    figure_center: Vec3,
    cx: f32,
    y_bot: f32,
    y_top: f32,
    cz: f32,
    radius: f32,
    segs: usize,
) {
    if y_top <= y_bot + 1e-5 {
        return;
    }
    let to_scene = |p: Vec3| ((p - figure_center) * TORSO_SCALE).to_array();

    // 底盖 (-Y)
    let bot_c = out_pos.len() as u32;
    out_pos.push(to_scene(Vec3::new(cx, y_bot, cz)));
    out_nrm.push([0.0, -1.0, 0.0]);
    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        out_pos.push(to_scene(Vec3::new(
            cx + radius * theta.cos(),
            y_bot,
            cz + radius * theta.sin(),
        )));
        out_nrm.push([0.0, -1.0, 0.0]);
    }
    for i in 0..segs as u32 {
        out_idx.extend_from_slice(&[bot_c, bot_c + 1 + i, bot_c + 2 + i]);
    }

    // 侧面 (平滑径向法线)
    let side_base = out_pos.len() as u32;
    let stride = (segs + 1) as u32;
    for &y in &[y_bot, y_top] {
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * TAU;
            let ct = theta.cos();
            let st = theta.sin();
            out_pos.push(to_scene(Vec3::new(cx + radius * ct, y, cz + radius * st)));
            out_nrm.push([ct, 0.0, st]);
        }
    }
    for i in 0..segs as u32 {
        let a0 = side_base + i;
        let a1 = a0 + 1;
        let b0 = a0 + stride;
        let b1 = b0 + 1;
        out_idx.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
    }

    // 顶盖 (+Y)
    let top_c = out_pos.len() as u32;
    out_pos.push(to_scene(Vec3::new(cx, y_top, cz)));
    out_nrm.push([0.0, 1.0, 0.0]);
    for i in 0..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        out_pos.push(to_scene(Vec3::new(
            cx + radius * theta.cos(),
            y_top,
            cz + radius * theta.sin(),
        )));
        out_nrm.push([0.0, 1.0, 0.0]);
    }
    for i in 0..segs as u32 {
        out_idx.extend_from_slice(&[top_c, top_c + 2 + i, top_c + 1 + i]);
    }
}

/// 生成真圆角长方体（RoundedBox）水密平滑法线网格（对齐 Three.js `RoundedBoxGeometry(BOARD.width, BOARD.height, BOARD.depth, 3, BOARD.round)`）。
fn append_rounded_box(
    out_pos: &mut Vec<[f32; 3]>,
    out_nrm: &mut Vec<[f32; 3]>,
    out_idx: &mut Vec<u32>,
    figure_center: Vec3,
    box_center: Vec3,
    size: Vec3,
    round: f32,
    bevel_segs: usize,
) {
    let seg = bevel_segs.max(1);
    let half = size * 0.5;
    let r = round.min(half.x).min(half.y).min(half.z).max(0.0);
    let inner = (half - Vec3::splat(r)).max(Vec3::ZERO);
    let n_max = 2 * seg + 1;

    let axis_param = |k: usize, inner_half: f32| -> (f32, f32) {
        if k <= seg {
            let phi = ((seg - k) as f32 / seg as f32) * (PI * 0.25);
            (-inner_half, -phi.tan())
        } else {
            let phi = ((k - seg - 1) as f32 / seg as f32) * (PI * 0.25);
            (inner_half, phi.tan())
        }
    };

    let mut vert_map: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut get_vert = |ix: usize, iy: usize, iz: usize| -> u32 {
        *vert_map.entry((ix, iy, iz)).or_insert_with(|| {
            let (cx, dx) = axis_param(ix, inner.x);
            let (cy, dy) = axis_param(iy, inner.y);
            let (cz, dz) = axis_param(iz, inner.z);
            let nrm = Vec3::new(dx, dy, dz).normalize_or(Vec3::Y);
            let p_body = box_center + Vec3::new(cx, cy, cz) + nrm * r;
            let p_scene = (p_body - figure_center) * TORSO_SCALE;
            let idx = out_pos.len() as u32;
            out_pos.push(p_scene.to_array());
            out_nrm.push(nrm.to_array());
            idx
        })
    };

    // 6 个面，(u × v = 外法线) 严格保证全部四边形逆时针外向且跨棱角顶点共享封闭水密
    let mut emit_face = |map_uv: &dyn Fn(usize, usize) -> (usize, usize, usize)| {
        for iv in 0..n_max {
            for iu in 0..n_max {
                let (x00, y00, z00) = map_uv(iu, iv);
                let (x10, y10, z10) = map_uv(iu + 1, iv);
                let (x11, y11, z11) = map_uv(iu + 1, iv + 1);
                let (x01, y01, z01) = map_uv(iu, iv + 1);
                let v00 = get_vert(x00, y00, z00);
                let v10 = get_vert(x10, y10, z10);
                let v11 = get_vert(x11, y11, z11);
                let v01 = get_vert(x01, y01, z01);
                if v00 != v10 && v10 != v11 && v00 != v11 {
                    out_idx.extend_from_slice(&[v00, v10, v11]);
                }
                if v00 != v11 && v11 != v01 && v00 != v01 {
                    out_idx.extend_from_slice(&[v00, v11, v01]);
                }
            }
        }
    };

    // +Z: u = +X, v = +Y
    emit_face(&|u, v| (u, v, n_max));
    // -Z: u = -X, v = +Y
    emit_face(&|u, v| (n_max - u, v, 0));
    // +X: u = -Z, v = +Y
    emit_face(&|u, v| (n_max, v, n_max - u));
    // -X: u = +Z, v = +Y
    emit_face(&|u, v| (0, v, u));
    // +Y: u = +X, v = -Z
    emit_face(&|u, v| (u, n_max, n_max - v));
    // -Y: u = +X, v = +Z
    emit_face(&|u, v| (u, 0, v));
}

/// 生成下装圆台、圆凳与长方形坐板 `RenderMesh`（`part_id = 2`，指定目标坐高 `target_seat_height` 配合 `visible_stool_height` 防穿模显示）。
pub fn build_support_prop_meshes_with_target(
    figure: &Figure,
    frames: &TorsoFrames,
    target_seat_height: f32,
) -> Vec<RenderMesh> {
    if !figure.grounded {
        return Vec::new();
    }
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();

    // 1. FLOOR 圆台（radius = 0.45, height = 0.02, round = 0.006, z = 0.126, 7 点圆角 × 96 段 Lathe）
    append_lathe_support_disc(
        &mut positions,
        &mut normals,
        &mut indices,
        figure.center,
        0.0,
        -FLOOR_HEIGHT,
        0.0,
        FLOOR_Z,
        FLOOR_RADIUS,
        FLOOR_ROUND,
        96,
    );

    // 2. STOOL 圆凳 / BOARD 坐板（按 visible_stool_height 判定腿部让开后整体出现，柱底始终从 y = 0 贴合地台升起）
    let height = visible_stool_height(frames, target_seat_height);
    if height > 0.0 {
        if frames.board {
            let col_top = (height - BOARD_HEIGHT).max(0.0);
            append_smooth_cylinder(
                &mut positions,
                &mut normals,
                &mut indices,
                figure.center,
                0.0,
                0.0,
                col_top,
                BOARD_Z,
                STOOL_RADIUS,
                96,
            );
            append_rounded_box(
                &mut positions,
                &mut normals,
                &mut indices,
                figure.center,
                Vec3::new(0.0, height - BOARD_HEIGHT * 0.5, BOARD_Z),
                Vec3::new(BOARD_WIDTH, BOARD_HEIGHT, BOARD_DEPTH),
                BOARD_ROUND,
                3,
            );
        } else {
            append_lathe_support_disc(
                &mut positions,
                &mut normals,
                &mut indices,
                figure.center,
                0.0,
                0.0,
                height,
                STOOL_Z,
                STOOL_RADIUS,
                STOOL_ROUND,
                96,
            );
        }
    }

    vec![RenderMesh {
        positions,
        normals,
        colors: None,
        indices,
        part_id: 2,
        material: MeshMaterialKind::Mannequin,
        base_color: DRESS_FORM_COLOR,
        fabric_finish: Some(DRESS_FORM_FINISH),
        double_sided: false,
        front_face_shadow_only: false,
        ..Default::default()
    }]
}

/// 生成下装圆台、圆凳与长方形坐板 `RenderMesh`（向后兼容入口，委托 `build_support_prop_meshes_with_target(..., frames.stool)`）。
pub fn build_support_prop_meshes(figure: &Figure, frames: &TorsoFrames) -> Vec<RenderMesh> {
    build_support_prop_meshes_with_target(figure, frames, frames.stool)
}

// ============================================================================
// 末端 IK (`reach`) 与肢体防穿透 (`approach`)
// ============================================================================

/// 画布上可直接拖动的控制点。
#[derive(Debug, Clone)]
pub struct TorsoHandle {
    pub joint: usize,
    pub end_joint: usize,
    pub dofs: Vec<usize>,
}

pub fn torso_handles(half: BodyHalf) -> Vec<TorsoHandle> {
    let dofs_of = |joint: usize, twist: bool| -> Vec<usize> {
        TORSO_DOFS
            .iter()
            .filter(|d| d.joint == joint && d.twist == twist)
            .map(|d| d.index)
            .collect()
    };
    match half {
        BodyHalf::Upper => vec![
            TorsoHandle {
                joint: JOINT_CHEST,
                end_joint: JOINT_NECK,
                dofs: dofs_of(JOINT_CHEST, false),
            },
            TorsoHandle {
                joint: JOINT_SHOULDER_R,
                end_joint: JOINT_ELBOW_R,
                dofs: dofs_of(JOINT_SHOULDER_R, false),
            },
            TorsoHandle {
                joint: JOINT_ELBOW_R,
                end_joint: JOINT_WRIST_R,
                dofs: [
                    dofs_of(JOINT_SHOULDER_R, true),
                    dofs_of(JOINT_ELBOW_R, false),
                ]
                .concat(),
            },
            TorsoHandle {
                joint: JOINT_SHOULDER_L,
                end_joint: JOINT_ELBOW_L,
                dofs: dofs_of(JOINT_SHOULDER_L, false),
            },
            TorsoHandle {
                joint: JOINT_ELBOW_L,
                end_joint: JOINT_WRIST_L,
                dofs: [
                    dofs_of(JOINT_SHOULDER_L, true),
                    dofs_of(JOINT_ELBOW_L, false),
                ]
                .concat(),
            },
        ],
        BodyHalf::Lower => vec![
            TorsoHandle {
                joint: JOINT_HIP_R,
                end_joint: JOINT_KNEE_R,
                dofs: dofs_of(JOINT_HIP_R, false),
            },
            TorsoHandle {
                joint: JOINT_KNEE_R,
                end_joint: JOINT_ANKLE_R,
                dofs: [dofs_of(JOINT_HIP_R, true), dofs_of(JOINT_KNEE_R, false)].concat(),
            },
            TorsoHandle {
                joint: JOINT_ANKLE_R,
                end_joint: JOINT_TOE_R,
                dofs: dofs_of(JOINT_ANKLE_R, false),
            },
            TorsoHandle {
                joint: JOINT_HIP_L,
                end_joint: JOINT_KNEE_L,
                dofs: dofs_of(JOINT_HIP_L, false),
            },
            TorsoHandle {
                joint: JOINT_KNEE_L,
                end_joint: JOINT_ANKLE_L,
                dofs: [dofs_of(JOINT_HIP_L, true), dofs_of(JOINT_KNEE_L, false)].concat(),
            },
            TorsoHandle {
                joint: JOINT_ANKLE_L,
                end_joint: JOINT_TOE_L,
                dofs: dofs_of(JOINT_ANKLE_L, false),
            },
        ],
    }
}

/// 腿间给两层裤片预留的表面间隙（米，对应 `legContact.ts:CLOTH_GAP`）。
pub const CLOTH_GAP: f32 = 0.003;
/// 裸露双脚之间预留的网格精度间隙（米，对应 `legContact.ts:FOOT_GAP`）。
pub const FOOT_GAP: f32 = 0.001;
/// 单腿分段凸包数（`thigh`, `shin`, `heel`, `forefoot`）。
pub const LEG_SAMPLES: usize = 4;
/// 上装前臂碰撞包络半径（米，对应 `limbRoom.ts:ARM_RADIUS`）。
pub const ARM_RADIUS: f32 = 0.055;

const FOREARM_SHARES: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
const ROOM_STRIDE: f32 = 0.05;
const ROOM_REFINEMENTS: usize = 5;
const ROOM_SUNK: f32 = 0.01;
const ROOM_LIMIT: f32 = -1e-5;

#[inline]
fn closest_point_on_segment_to_origin(p: DVec3, q: DVec3) -> DVec3 {
    let pq = q - p;
    let l2 = pq.length_squared();
    if l2 <= 1e-24 {
        return p;
    }
    let t = (-p.dot(pq) / l2).clamp(0.0, 1.0);
    p + pq * t
}

fn closest_point_on_triangle_to_origin(a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = -a;

    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = -b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }

    let cp = -c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }

    let denom = va + vb + vc;
    if denom.abs() <= 1e-30 {
        return closest_point_on_segment_to_origin(a, b);
    }
    let inv = 1.0 / denom;
    a + ab * (vb * inv) + ac * (vc * inv)
}

/// GJK 凸包净间距（米）：计算两组点云凸包的最小分离距离，相交时返回 `0.0`（1:1 对齐 `src/math/convexGap.ts`）。
pub fn convex_gap(a: &[Vec3], b: &[Vec3]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let support = |axis: DVec3| -> DVec3 {
        let mut lo = DVec3::new(a[0].x as f64, a[0].y as f64, a[0].z as f64);
        let mut hi = DVec3::new(b[0].x as f64, b[0].y as f64, b[0].z as f64);
        let mut min_d = lo.dot(axis);
        let mut max_d = hi.dot(axis);
        for &p in &a[1..] {
            let pv = DVec3::new(p.x as f64, p.y as f64, p.z as f64);
            let d = pv.dot(axis);
            if d < min_d {
                min_d = d;
                lo = pv;
            }
        }
        for &p in &b[1..] {
            let pv = DVec3::new(p.x as f64, p.y as f64, p.z as f64);
            let d = pv.dot(axis);
            if d > max_d {
                max_d = d;
                hi = pv;
            }
        }
        lo - hi
    };

    let mut simplex = [DVec3::ZERO; 4];
    simplex[0] = DVec3::new(
        (a[0].x - b[0].x) as f64,
        (a[0].y - b[0].y) as f64,
        (a[0].z - b[0].z) as f64,
    );
    let mut axis = simplex[0];
    let mut gap = 0.0f64;

    for step in 1..=24usize {
        let distance = axis.length();
        if distance < 1e-8 {
            return 0.0;
        }
        let next = support(axis);
        simplex[step.min(3)] = next;
        gap = gap.max(next.dot(axis) / distance);
        if distance - gap < 0.0001 {
            break;
        }
        if step == 1 {
            axis = closest_point_on_segment_to_origin(simplex[0], simplex[1]);
        } else if step == 2 {
            axis = closest_point_on_triangle_to_origin(simplex[0], simplex[1], simplex[2]);
        } else {
            let mut best = f64::INFINITY;
            let mut discard = 0usize;
            for i in 0..3 {
                let cand = closest_point_on_triangle_to_origin(
                    simplex[(i + 1) % 3],
                    simplex[(i + 2) % 3],
                    next,
                );
                let d2 = cand.length_squared();
                if d2 < best {
                    best = d2;
                    discard = i;
                    axis = cand;
                }
            }
            simplex[discard] = next;
        }
    }
    gap.max(0.0) as f32
}

fn parse_contour_points(rows: &[Vec<f32>]) -> Vec<SupportPoint> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if row.len() < 5 {
            continue;
        }
        let pos = Vec3::new(row[0], row[1], row[2]);
        let mut influences = Vec::with_capacity((row.len() - 3) / 2);
        let mut k = 3;
        while k + 1 < row.len() {
            influences.push((row[k] as usize, row[k + 1]));
            k += 2;
        }
        out.push(SupportPoint { pos, influences });
    }
    out
}

fn cached_leg_contours() -> &'static [[Vec<SupportPoint>; LEG_SAMPLES]; 2] {
    static CACHE: OnceLock<[[Vec<SupportPoint>; LEG_SAMPLES]; 2]> = OnceLock::new();
    CACHE.get_or_init(|| {
        let raw = lower_leg_contours();
        let build_leg = |idx: usize| -> [Vec<SupportPoint>; LEG_SAMPLES] {
            if let Some(c) = raw.get(idx) {
                [
                    parse_contour_points(&c.thigh),
                    parse_contour_points(&c.shin),
                    parse_contour_points(&c.heel),
                    parse_contour_points(&c.forefoot),
                ]
            } else {
                [Vec::new(), Vec::new(), Vec::new(), Vec::new()]
            }
        };
        [build_leg(0), build_leg(1)]
    })
}

/// 依次计算左右大腿、小腿、脚跟、前脚掌与对侧腿之间的凸包净间距（米，共 8 项，对齐 `legContact.ts:legClearance`）。
pub fn leg_clearance(frames: &TorsoFrames) -> [f32; LEG_SAMPLES * 2] {
    let fig = lower_figure();
    let contours = cached_leg_contours();
    let pose_leg = |leg: &[Vec<SupportPoint>; LEG_SAMPLES]| -> [Vec<Vec3>; LEG_SAMPLES] {
        std::array::from_fn(|part| {
            leg[part]
                .iter()
                .map(|pt| skin_support_point(fig, frames, pt))
                .collect()
        })
    };
    let right = pose_leg(&contours[0]);
    let left = pose_leg(&contours[1]);

    let mut out = [f32::INFINITY; LEG_SAMPLES * 2];
    for i in 0..LEG_SAMPLES {
        let i_foot = i >= 2;
        for j in 0..LEG_SAMPLES {
            let margin = if i_foot && j >= 2 {
                FOOT_GAP
            } else {
                CLOTH_GAP
            };
            let gap = convex_gap(&right[i], &left[j]) - margin;
            out[i] = out[i].min(gap);
            out[j + LEG_SAMPLES] = out[j + LEG_SAMPLES].min(gap);
        }
    }
    out
}

/// 当前体型肢体碰撞采样点总数（上装双前臂 10 点，下装双腿 8 段，对齐 `limbRoom.ts:roomSamples`）。
pub fn room_samples(figure: &Figure) -> usize {
    if figure.half == BodyHalf::Lower {
        LEG_SAMPLES * 2
    } else {
        FOREARM_SHARES.len() * 2
    }
}

/// 固定骨盆的正向运动学帧（肢体净空与地面高度无关，对齐 `limbRoom.ts:jointFrames`）。
pub fn joint_frames(figure: &Figure, angles: &TorsoAngles) -> TorsoFrames {
    articulate(figure, &torso_pose_from_angles(angles))
}

fn limb_clearance_with_body(
    figure: &'static Figure,
    frames: &TorsoFrames,
    body: &mut BodyShape,
    out: &mut Vec<f32>,
) {
    out.clear();
    if figure.half == BodyHalf::Lower {
        out.extend_from_slice(&leg_clearance(frames));
        return;
    }
    body.set_pose(frames);
    for (s, &(bend, end)) in [
        (JOINT_ELBOW_R, JOINT_WRIST_R),
        (JOINT_ELBOW_L, JOINT_WRIST_L),
    ]
    .iter()
    .enumerate()
    {
        let mask = body.trunk_mask | body.limb_masks[1 - s];
        for &place in &FOREARM_SHARES {
            let pt = frames.p[bend].lerp(frames.p[end], place);
            out.push(body.distance(pt, mask) - ARM_RADIUS);
        }
    }
}

/// 计算上装双前臂或下装双腿扣除所需空间后的净间距（米，负值表示空间不足，对齐 `limbRoom.ts:limbClearance`）。
pub fn limb_clearance(figure: &'static Figure, frames: &TorsoFrames) -> Vec<f32> {
    let mut body = BodyShape::new(figure, 0.0);
    let mut out = Vec::with_capacity(room_samples(figure));
    limb_clearance_with_body(figure, frames, &mut body, &mut out);
    out
}

fn nearest_clearance_with_body(
    figure: &'static Figure,
    frames: &TorsoFrames,
    body: &mut BodyShape,
    buf: &mut Vec<f32>,
) -> [f32; 2] {
    limb_clearance_with_body(figure, frames, body, buf);
    let count = buf.len() / 2;
    let r = buf[..count].iter().copied().fold(f32::INFINITY, f32::min);
    let l = buf[count..].iter().copied().fold(f32::INFINITY, f32::min);
    [r, l]
}

/// 返回右、左两侧肢体各自离身体/对侧最近的净间距（米，对齐 `limbRoom.ts:nearestClearance`）。
pub fn nearest_clearance(figure: &'static Figure, frames: &TorsoFrames) -> [f32; 2] {
    let mut body = BodyShape::new(figure, 0.0);
    let mut buf = Vec::with_capacity(room_samples(figure));
    nearest_clearance_with_body(figure, frames, &mut body, &mut buf)
}

/// 单腿内收收膝自由度索引描述（对应 `limbRoom.ts:closingHip`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosingHipSpec {
    pub sideways: usize,
    pub rotation: usize,
    pub swing: [usize; 2],
}

const CLOSING_HIPS: [ClosingHipSpec; 2] = [
    ClosingHipSpec {
        sideways: 16,
        rotation: 17,
        swing: [15, 16],
    },
    ClosingHipSpec {
        sideways: 22,
        rotation: 23,
        swing: [21, 22],
    },
];

/// 检测是否为单腿内收收膝（直接转髋、摆脚踝或批量换预设时不干预，对齐 `limbRoom.ts:closingHip`）。
pub fn closing_hip(
    figure: &Figure,
    from: &TorsoAngles,
    to: &TorsoAngles,
) -> Option<ClosingHipSpec> {
    if figure.half != BodyHalf::Lower {
        return None;
    }
    CLOSING_HIPS.into_iter().find(|h| {
        to[h.sideways] < from[h.sideways] - 1e-7
            && (0..TORSO_ANGLE_COUNT)
                .all(|i| (from[i] - to[i]).abs() <= 1e-7 || i == h.swing[0] || i == h.swing[1])
    })
}

fn shin_clearance(figure: &Figure, angles: &TorsoAngles) -> f32 {
    let room = leg_clearance(&joint_frames(figure, angles));
    let mut gap = f32::INFINITY;
    for (i, &d) in room.iter().enumerate() {
        if i % LEG_SAMPLES != 0 {
            gap = gap.min(d);
        }
    }
    gap
}

/// 屈膝内收大腿时若踝/小腿比膝先靠拢，自动绕大腿长轴转动找出小腿刚好让开的角度（1:1 对齐 `limbRoom.ts:clearShin`）。
pub fn clear_shin(figure: &Figure, angles: &mut TorsoAngles, rotation: usize, max_turn: f32) {
    let gap = shin_clearance(figure, angles);
    if gap >= ROOM_LIMIT {
        return;
    }
    let start = angles[rotation];
    let limit = (start + max_turn.max(0.0)).min(TORSO_DOFS[rotation].max_rad());
    let mut low = start;
    let mut high = start;
    let mut previous = gap;
    while high < limit {
        high = (high + ROOM_STRIDE).min(limit);
        angles[rotation] = high;
        let next = shin_clearance(figure, angles);
        if next >= 0.0 {
            for _ in 0..ROOM_REFINEMENTS {
                angles[rotation] = (low + high) * 0.5;
                if shin_clearance(figure, angles) < 0.0 {
                    low = angles[rotation];
                } else {
                    high = angles[rotation];
                }
            }
            angles[rotation] = high;
            return;
        }
        if next <= previous {
            break;
        }
        previous = next;
        low = high;
    }
    angles[rotation] = start;
}

fn clear_until<F>(figure: &'static Figure, steps: usize, mut pose_at: F) -> f32
where
    F: FnMut(f32) -> TorsoFrames,
{
    if steps == 0 {
        return 1.0;
    }
    let mut body = BodyShape::new(figure, 0.0);
    let mut buf = Vec::with_capacity(room_samples(figure));
    let mut reached = 0.0f32;
    let init = nearest_clearance_with_body(figure, &pose_at(0.0), &mut body, &mut buf);
    let mut minimum = init.map(|d| {
        if d < -ROOM_SUNK {
            f32::NEG_INFINITY
        } else {
            d.min(ROOM_LIMIT)
        }
    });

    let mut try_step = |share: f32, reached_out: &mut f32| -> bool {
        let next = nearest_clearance_with_body(figure, &pose_at(share), &mut body, &mut buf);
        if next[0] < minimum[0] || next[1] < minimum[1] {
            return false;
        }
        for arm in 0..2 {
            if next[arm] >= ROOM_LIMIT {
                minimum[arm] = ROOM_LIMIT;
            }
        }
        *reached_out = share;
        true
    };

    for s in 1..=steps {
        let share = s as f32 / steps as f32;
        if try_step(share, &mut reached) {
            continue;
        }
        let mut blocked = share;
        for _ in 0..ROOM_REFINEMENTS {
            let middle = (reached + blocked) * 0.5;
            if !try_step(middle, &mut reached) {
                blocked = middle;
            }
        }
        return reached;
    }
    1.0
}

/// 从 `from` 向 `to` 插值推进（含单腿收膝 `clear_shin` 自动外旋让出小腿），若肢体接近穿透身体则二分停在毫米级安全位置（对齐 `limbRoom.ts:approach`）。
pub fn approach_angles(
    figure: &'static Figure,
    from: &TorsoAngles,
    to: &TorsoAngles,
) -> TorsoAngles {
    let hip = closing_hip(figure, from, to);
    let mut last = *from;
    let make_between = |t: f32| -> TorsoAngles {
        if t <= 0.0 {
            return *from;
        }
        let mut angles = if (t - 1.0).abs() <= 1e-7 {
            *to
        } else {
            let mut arr = *from;
            for i in 0..TORSO_ANGLE_COUNT {
                arr[i] = from[i] + (to[i] - from[i]) * t;
            }
            arr
        };
        if let Some(h) = hip {
            let max_turn = 2.0 * (from[h.sideways] - angles[h.sideways]);
            clear_shin(figure, &mut angles, h.rotation, max_turn);
        }
        angles
    };

    let largest = from
        .iter()
        .zip(to.iter())
        .map(|(a, b)| (b - a).abs())
        .fold(0.0f32, f32::max);
    let steps = (largest / ROOM_STRIDE).ceil() as usize;
    if steps == 0 {
        return *to;
    }
    let t = clear_until(figure, steps, |share| {
        let ang = make_between(share);
        last = ang;
        joint_frames(figure, &ang)
    });
    if (t - 1.0).abs() <= 1e-7 {
        last
    } else {
        make_between(t)
    }
}

/// 判断从姿态 `from` 直接 SLERP 插值到 `to` 的全程中，手臂或双腿是否一路畅通无碰撞（1:1 对齐 `limbRoom.ts:directlyClear`）。
pub fn directly_clear(figure: &'static Figure, from: &TorsoFrames, to: &TorsoFrames) -> bool {
    let largest = from
        .q
        .iter()
        .zip(to.q.iter())
        .map(|(q0, q1)| q0.angle_between(*q1))
        .fold(0.0f32, f32::max);
    let steps = (largest / ROOM_STRIDE).ceil() as usize;
    (clear_until(figure, steps, |share| {
        interpolate_frames(figure, from, to, share)
    }) - 1.0)
        .abs()
        <= 1e-7
}

const IK_POSITION_SIGMA: f64 = 0.01;
const IK_MIN_BEND: f64 = 0.05;
const IK_ITERATIONS: usize = 30;
const IK_SLEEVE_MARGIN: f32 = 0.006;
const IK_ROOM_SIGMA: f64 = 0.002;
const IK_SLIDES: usize = 4;
const IK_STUCK: f32 = 1e-3;

/// 有界非线性最小二乘（Levenberg–Marquardt + Cholesky，对齐 `src/math/leastSquares.ts:solveLeastSquares`）。
fn solve_bounded_least_squares<F>(
    lower: &[f64],
    upper: &[f64],
    residual_count: usize,
    params: &mut [f64],
    max_iterations: usize,
    mut eval_residuals: F,
) -> f64
where
    F: FnMut(&[f64], &mut [f64]),
{
    const DIFF_STEP: f64 = 1e-4;
    const TOLERANCE: f64 = 1e-7;
    const MAX_DAMPING: f64 = 1e10;

    let n = params.len();
    let m = residual_count;
    let mut r = vec![0.0f64; m];
    let mut r_probe = vec![0.0f64; m];
    let mut jac = vec![0.0f64; m * n];
    let mut jtj = vec![0.0f64; n * n];
    let mut g = vec![0.0f64; n];
    let mut a_mat = vec![0.0f64; n * n];
    let mut delta = vec![0.0f64; n];
    let mut trial = vec![0.0f64; n];

    eval_residuals(params, &mut r);
    let sum_sq = |v: &[f64]| -> f64 { v.iter().map(|x| x * x).sum() };
    let mut cost = sum_sq(&r);
    let mut damping = 1e-3f64;

    for _ in 0..max_iterations {
        if cost <= 0.0 {
            break;
        }
        for j in 0..n {
            let saved = params[j];
            let mut h = DIFF_STEP * saved.abs().max(1.0);
            if saved + h > upper[j] {
                h = -h;
            }
            params[j] = saved + h;
            eval_residuals(params, &mut r_probe);
            params[j] = saved;
            for i in 0..m {
                jac[i * n + j] = (r_probe[i] - r[i]) / h;
            }
        }

        jtj.fill(0.0);
        g.fill(0.0);
        for i in 0..m {
            let row = i * n;
            let ri = r[i];
            for a in 0..n {
                let ja = jac[row + a];
                if ja == 0.0 {
                    continue;
                }
                g[a] += ja * ri;
                for b in a..n {
                    jtj[a * n + b] += ja * jac[row + b];
                }
            }
        }
        for a in 0..n {
            for b in 0..a {
                jtj[a * n + b] = jtj[b * n + a];
            }
        }

        let mut accepted = false;
        while damping < MAX_DAMPING {
            a_mat.copy_from_slice(&jtj);
            for a in 0..n {
                a_mat[a * n + a] += damping * jtj[a * n + a].max(1e-9);
                delta[a] = -g[a];
            }
            cholesky_solve_in_place(&mut a_mat, &mut delta, n);
            for a in 0..n {
                trial[a] = (params[a] + delta[a]).clamp(lower[a], upper[a]);
            }
            eval_residuals(&trial, &mut r_probe);
            let trial_cost = sum_sq(&r_probe);
            if trial_cost < cost {
                let decrease = cost - trial_cost;
                params.copy_from_slice(&trial);
                r.copy_from_slice(&r_probe);
                cost = trial_cost;
                damping = (damping / 3.0).max(1e-12);
                accepted = decrease > TOLERANCE * cost;
                break;
            }
            damping *= 4.0;
        }
        if !accepted {
            break;
        }
    }
    cost
}

fn cholesky_solve_in_place(a: &mut [f64], b: &mut [f64], n: usize) {
    for j in 0..n {
        let mut d = a[j * n + j];
        for k in 0..j {
            d -= a[j * n + k] * a[j * n + k];
        }
        let l = d.max(1e-300).sqrt();
        a[j * n + j] = l;
        for i in (j + 1)..n {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= a[i * n + k] * a[j * n + k];
            }
            a[i * n + j] = s / l;
        }
    }
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= a[i * n + k] * b[k];
        }
        b[i] = s / a[i * n + i];
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in (i + 1)..n {
            s -= a[k * n + i] * b[k];
        }
        b[i] = s / a[i * n + i];
    }
}

/// 末端 IK 求解：在关节活动范围内使 `handle.end_joint` 尽量接近人体空间中的 `target`（1:1 对齐 `src/torso/reach.ts`）。
///
/// 含 `MIN_BEND = 0.05` 防直肢奇异、单腿收膝 `closing_hip` 直通保护，以及被身体阻挡时最多 `SLIDES = 4` 轮带 `limb_clearance` 残差的绕障滑动。
pub fn reach(
    figure: &'static Figure,
    handle: &TorsoHandle,
    start: &TorsoAngles,
    current: &TorsoAngles,
    target: Vec3,
    seat: Option<SeatSpec>,
) -> TorsoAngles {
    let n = handle.dofs.len();
    if n == 0 {
        return *current;
    }

    let mut goal = target;
    if figure.grounded {
        let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
        let start_frames = torso_forward_kinematics(figure, start, mode);
        goal.y -= start_frames.p[JOINT_PELVIS].y - figure.offsets[JOINT_PELVIS].y;
    }

    let margin = if figure.half == BodyHalf::Upper {
        IK_SLEEVE_MARGIN
    } else {
        0.0
    };
    let room_len = room_samples(figure);
    let lower: Vec<f64> = handle
        .dofs
        .iter()
        .map(|&i| TORSO_DOFS[i].min_rad() as f64)
        .collect();
    let upper: Vec<f64> = handle
        .dofs
        .iter()
        .map(|&i| TORSO_DOFS[i].max_rad() as f64)
        .collect();

    let mut body = BodyShape::new(figure, 0.0);
    let mut room_buf = Vec::with_capacity(room_len);

    let solve_from = |from: &TorsoAngles,
                      avoid: bool,
                      body: &mut BodyShape,
                      room_buf: &mut Vec<f32>,
                      out_angles: &mut TorsoAngles| {
        *out_angles = *from;
        let mut values: Vec<f64> = handle
            .dofs
            .iter()
            .enumerate()
            .map(|(k, &i)| (from[i] as f64).max(lower[k] + IK_MIN_BEND).min(upper[k]))
            .collect();
        let res_count = 3 + n + if avoid { room_len } else { 0 };
        solve_bounded_least_squares(
            &lower,
            &upper,
            res_count,
            &mut values,
            IK_ITERATIONS,
            |vals, out| {
                let mut trial_angles = *from;
                for (k, &idx) in handle.dofs.iter().enumerate() {
                    trial_angles[idx] = vals[k] as f32;
                }
                let frames = joint_frames(figure, &trial_angles);
                let diff = frames.p[handle.end_joint] - goal;
                out[0] = (diff.x as f64) / IK_POSITION_SIGMA;
                out[1] = (diff.y as f64) / IK_POSITION_SIGMA;
                out[2] = (diff.z as f64) / IK_POSITION_SIGMA;
                for (k, &idx) in handle.dofs.iter().enumerate() {
                    out[3 + k] = vals[k] - (start[idx] as f64);
                }
                if avoid {
                    limb_clearance_with_body(figure, &frames, body, room_buf);
                    for (k, &d) in room_buf.iter().enumerate() {
                        out[3 + n + k] = ((margin - d).max(0.0) as f64) / IK_ROOM_SIGMA;
                    }
                }
            },
        );
        for (k, &idx) in handle.dofs.iter().enumerate() {
            out_angles[idx] = values[k] as f32;
        }
    };

    let mut angles = *current;
    solve_from(current, false, &mut body, &mut room_buf, &mut angles);
    let mut reached = approach_angles(figure, current, &angles);
    if closing_hip(figure, current, &angles).is_some() {
        return reached;
    }

    let all_same = handle
        .dofs
        .iter()
        .all(|&i| (reached[i] - angles[i]).abs() <= 1e-6);
    let min_clear = nearest_clearance_with_body(
        figure,
        &joint_frames(figure, &reached),
        &mut body,
        &mut room_buf,
    );
    if all_same && min_clear[0].min(min_clear[1]) >= 0.0 {
        return reached;
    }

    for _ in 0..IK_SLIDES {
        solve_from(&reached, true, &mut body, &mut room_buf, &mut angles);
        let next = approach_angles(figure, &reached, &angles);
        let moved: f32 = handle
            .dofs
            .iter()
            .map(|&i| (next[i] - reached[i]).abs())
            .sum();
        reached = next;
        if moved < IK_STUCK {
            break;
        }
    }
    reached
}

/// 拖动关节圆点时将指针视线映射到围绕父关节球面上的三维目标点（1:1 对齐 `src/torso/orbit.ts:follow`）。
pub fn follow_orbit(at: Vec3, pivot: Vec3, eye: Vec3, pointer: Vec3, prefer_front: bool) -> Vec3 {
    const EASE: f32 = 0.25;
    const BEHIND: f32 = 0.4;

    let from = at - pivot;
    let length = from.length();
    if length <= 1e-6 {
        return at;
    }
    let sight = (pointer - eye).normalize_or(Vec3::NEG_Z);
    let depth = from.dot((at - eye).normalize_or(sight));
    let behind = depth > if prefer_front { BEHIND * length } else { 0.0 };

    let mut to = pointer - pivot;
    to -= sight * to.dot(sight);
    let gap = to.length();
    if gap < length {
        let sign = if behind { 1.0 } else { -1.0 };
        to += sight * (sign * (length * length - gap * gap).max(0.0).sqrt());
    }
    let to_norm = to.normalize_or(from / length) * length;
    let eased = if depth > 0.0 && !behind {
        (pointer.distance(at) / (length * EASE)).min(1.0)
    } else {
        1.0
    };
    let blended = from.lerp(to_norm, eased);
    pivot + blended.normalize_or(from / length) * length
}

// ============================================================================
// 关节弧线 Gizmo (`ViewportOverlay`) 与指针命中/拖拽交互
// ============================================================================

/// 相机投影辅助。
pub struct ViewportProjector {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub width: f32,
    pub height: f32,
}

impl ViewportProjector {
    pub fn from_camera(cam: &HandRefCamera, width: u32, height: u32) -> Self {
        let eye = Vec3::from_array(cam.eye);
        let target = Vec3::from_array(cam.target);
        let up = Vec3::from_array(cam.up).normalize_or(Vec3::Y);
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let view = Mat4::look_at_rh(eye, target, up);
        let proj = Mat4::perspective_rh(cam.fov_deg.to_radians(), w / h, 0.01, 20.0);
        Self {
            view_proj: proj * view,
            eye,
            width: w,
            height: h,
        }
    }

    pub fn project_body_point(&self, figure: &Figure, body_p: Vec3) -> Option<[f32; 2]> {
        let scene_p = (body_p - figure.center) * TORSO_SCALE;
        let clip = self.view_proj * Vec4::new(scene_p.x, scene_p.y, scene_p.z, 1.0);
        if clip.w <= 1e-5 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some([
            (ndc.x * 0.5 + 0.5) * self.width,
            (0.5 - ndc.y * 0.5) * self.height,
        ])
    }

    /// 将屏幕像素转为人体空间射线 `(origin, dir)`。
    pub fn unproject_body_ray(&self, figure: &Figure, px: f32, py: f32) -> (Vec3, Vec3) {
        let inv = self.view_proj.inverse();
        let nx = (px / self.width) * 2.0 - 1.0;
        let ny = 1.0 - (py / self.height) * 2.0;
        let p_near = inv * Vec4::new(nx, ny, -1.0, 1.0);
        let p_far = inv * Vec4::new(nx, ny, 1.0, 1.0);
        let w_near = p_near.truncate() / p_near.w.max(1e-6);
        let w_far = p_far.truncate() / p_far.w.max(1e-6);
        let dir = (w_far - w_near).normalize_or(Vec3::NEG_Z);
        let origin_body = w_near / TORSO_SCALE + figure.center;
        (origin_body, dir)
    }

    pub fn eye_in_body(&self, figure: &Figure) -> Vec3 {
        self.eye / TORSO_SCALE + figure.center
    }
}

/// 弧上相邻采样点的角度步长（4°，对应 `arcs.ts:ARC_STEP`）。
pub const ARC_STEP: f32 = 4.0 * PI / 180.0;
const TRUNK_RING: f32 = 0.25;
const LIMB_RING_UPPER: f32 = 0.10;
const LIMB_RING_LOWER: f32 = 0.14;
const RING_AT: f32 = 0.30;
/// 扭转引导圆环的一整圈分段数（对应 `arcs.ts:RING_POINTS = 72`）。
pub const RING_POINTS: usize = 72;

const GIZMO_DOT_RADIUS: f32 = 7.0;
const GIZMO_GRAB_RADIUS: f32 = 20.0;
const GIZMO_GRIP_START: f32 = 12.0;
const GIZMO_GRIP_END: f32 = 64.0;
const GIZMO_RING_GRIP: f32 = 60.0 * PI / 180.0;
const GIZMO_ARC_DETOUR: f32 = 12.0;
const GIZMO_RING_DETOUR: f32 = 2.0;
const GIZMO_AMBIGUOUS: f32 = 12.0;
const GIZMO_HEADS_APART: f32 = 24.0;
const GIZMO_SIGHT_RANGE: f32 = 0.60;
const GIZMO_SIGHT_STEP: f32 = 0.008;

/// 跟随某关节刚体运动的局部偏移点（对应 `arcs.ts:Carried`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarriedPoint {
    pub joint: usize,
    pub offset: Vec3,
}

/// 扭转自由度绕骨骼自身 Y 轴旋转一整圈的 72 段引导圆环（对应 `arcs.ts:ringThrough`）。
#[derive(Debug, Clone)]
pub struct TwistRing {
    pub center: Vec3,
    pub line: Vec<Vec3>,
}

/// 获取某个控制点在微调界面上展示的自由度规格列表（对应 `arcs.ts:handleAxes`）。
pub fn handle_axes(handle: &TorsoHandle) -> Vec<TorsoDofSpec> {
    if handle.joint == JOINT_KNEE_R || handle.joint == JOINT_KNEE_L {
        handle.dofs.iter().map(|&i| TORSO_DOFS[i]).collect()
    } else {
        TORSO_DOFS
            .iter()
            .copied()
            .filter(|d| d.joint == handle.joint)
            .collect()
    }
}

/// 计算调节单个自由度 `dof_idx` 时所拖动的受控点（摆动为末端点本身，扭转为套在骨骼上正对镜头的圆环点，对齐 `arcs.ts:draggedPoint`）。
pub fn dragged_point(
    figure: &Figure,
    handle: &TorsoHandle,
    angles: &TorsoAngles,
    dof_idx: usize,
    eye_body: Vec3,
    seat: Option<SeatSpec>,
) -> CarriedPoint {
    let spec = TORSO_DOFS[dof_idx];
    if spec.joint != handle.joint || !spec.twist {
        return CarriedPoint {
            joint: handle.end_joint,
            offset: Vec3::ZERO,
        };
    }
    let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
    let frames = torso_forward_kinematics(figure, angles, mode);
    let mut facing = frames.q[handle.joint].conjugate() * (eye_body - frames.p[handle.joint]);
    facing.y = 0.0;
    let central = matches!(handle.joint, JOINT_PELVIS | JOINT_CHEST | JOINT_NECK);
    let ring_r = if central {
        TRUNK_RING
    } else if figure.half == BodyHalf::Upper {
        LIMB_RING_UPPER
    } else {
        LIMB_RING_LOWER
    };
    let child = TORSO_CHILD[handle.joint];
    let y_off = if child >= 0 {
        figure.offsets[child as usize].y * RING_AT
    } else {
        0.0
    };
    let dir = facing.normalize_or(Vec3::Z);
    CarriedPoint {
        joint: handle.joint,
        offset: Vec3::new(dir.x * ring_r, y_off, dir.z * ring_r),
    }
}

/// 生成受控点绕所在骨骼自身 Y 轴旋转一整圈的 72 段闭合圆环（73 个采样点首尾相接，对齐 `arcs.ts:ringThrough`）。
pub fn ring_through(
    figure: &Figure,
    point: CarriedPoint,
    angles: &TorsoAngles,
    seat: Option<SeatSpec>,
) -> TwistRing {
    let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
    let frames = torso_forward_kinematics(figure, angles, mode);
    let place = |v: Vec3| -> Vec3 { frames.p[point.joint] + frames.q[point.joint] * v };
    let center = place(Vec3::new(0.0, point.offset.y, 0.0));
    let mut line = Vec::with_capacity(RING_POINTS + 1);
    for k in 0..=RING_POINTS {
        let ang = (k as f32 / RING_POINTS as f32) * TAU;
        line.push(place(Quat::from_rotation_y(ang) * point.offset));
    }
    TwistRing { center, line }
}

/// 计算单自由度 `dof_idx` 从下限到上限扫过的人体空间圆弧点列（固定转轴高度防勾脚压扁，对齐 `arcs.ts:dofArc`）。
pub fn dof_arc(
    figure: &Figure,
    point: CarriedPoint,
    angles: &TorsoAngles,
    dof_idx: usize,
    seat: Option<SeatSpec>,
) -> Vec<Vec3> {
    let spec = TORSO_DOFS[dof_idx];
    let lo = spec.min_rad();
    let hi = spec.max_rad();
    let count = ((hi - lo) / ARC_STEP).ceil().max(1.0) as usize + 1;
    let pivot = spec.joint;
    let height = if figure.grounded {
        let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
        torso_forward_kinematics(figure, angles, mode).p[pivot].y
    } else {
        0.0
    };
    let mut turned = *angles;
    let mut pts = Vec::with_capacity(count);
    for k in 0..count {
        let share = k as f32 / (count - 1) as f32;
        turned[dof_idx] = lo + (hi - lo) * share;
        let f = articulate(figure, &torso_pose_from_angles(&turned));
        let mut at = f.p[point.joint] + f.q[point.joint] * point.offset;
        if figure.grounded {
            at.y += height - f.p[pivot].y;
        }
        pts.push(at);
    }
    pts
}

/// 采样指定自由度（绕活动下限到上限）在人体空间中扫过的圆弧点列。
pub fn sample_dof_arc(
    figure: &Figure,
    handle: &TorsoHandle,
    angles: &TorsoAngles,
    dof_idx: usize,
    eye_body: Vec3,
    seat: Option<SeatSpec>,
) -> Vec<Vec3> {
    let pt = dragged_point(figure, handle, angles, dof_idx, eye_body, seat);
    dof_arc(figure, pt, angles, dof_idx, seat)
}

#[inline]
fn screen_apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[inline]
fn project_share(a: [f32; 2], b: [f32; 2], pointer: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let denom = dx * dx + dy * dy;
    if denom <= 1e-8 {
        0.0
    } else {
        (((pointer[0] - a[0]) * dx + (pointer[1] - a[1]) * dy) / denom).clamp(0.0, 1.0)
    }
}

/// 取屏幕折线在连续参数 `t ∈ [0, line.len() - 1]` 处的插值坐标（对齐 `arcs.ts:pointAlong`）。
pub fn point_along(line: &[[f32; 2]], t: f32) -> [f32; 2] {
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

/// 计算指针到屏幕折线的最短像素距离（对齐 `arcs.ts:distanceTo`）。
pub fn distance_to_polyline(line: &[[f32; 2]], to: [f32; 2]) -> f32 {
    let mut best = f32::INFINITY;
    for i in 1..line.len() {
        let t = project_share(line[i - 1], line[i], to);
        best = best.min(screen_apart(point_along(line, (i - 1) as f32 + t), to));
    }
    best
}

/// 从屏幕折线上的当前参数 `t` 出发，沿折线局部连续滑动到最接近 `pointer` 的位置（1:1 对齐 `arcs.ts:110-131:slideAlong`）。
///
/// 只逐段向前滑动并在变远超过 `detour` 时停下，防止弧线或扭转环侧对镜头前后重影时跳到另一头。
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
    if (preferred - t).abs() > 1e-6 && distance(preferred) <= distance(other) + GIZMO_AMBIGUOUS {
        preferred
    } else {
        other
    }
}

fn position_on_arc(line_len: usize, dof_idx: usize, value_rad: f32) -> f32 {
    if line_len < 2 {
        return 0.0;
    }
    let spec = TORSO_DOFS[dof_idx];
    let lo = spec.min_rad();
    let hi = spec.max_rad();
    let share = if (hi - lo).abs() > 1e-8 {
        ((value_rad - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    share * (line_len - 1) as f32
}

/// 截取弧线在受控点 `t` 单侧可供拖动的加粗提示段（圆弧让开圆点 12..64px，圆环从 t 起不超过 60°，对齐 `PoseHandles.ts:gripSide`）。
fn grip_side(line: &[[f32; 2]], t: f32, way: i32, is_ring: bool) -> Vec<[f32; 2]> {
    if line.len() < 2 {
        return Vec::new();
    }
    let start = if is_ring { 0.0 } else { GIZMO_GRIP_START };
    let farthest = if is_ring {
        GIZMO_RING_GRIP / ARC_STEP
    } else {
        f32::INFINITY
    };
    let mut side: Vec<[f32; 2]> = Vec::new();
    let mut from = point_along(line, t);
    let mut walked = 0.0f32;
    let mut k = if way > 0 {
        t.floor() as isize + 1
    } else {
        t.ceil() as isize - 1
    };
    while k >= 0
        && (k as usize) < line.len()
        && walked < GIZMO_GRIP_END
        && (k as f32 - t).abs() <= farthest
    {
        let to = line[k as usize];
        let length = screen_apart(from, to);
        if length > 1e-6 {
            let at = |along: f32| -> [f32; 2] {
                let s = ((along - walked) / length).clamp(0.0, 1.0);
                [
                    from[0] + (to[0] - from[0]) * s,
                    from[1] + (to[1] - from[1]) * s,
                ]
            };
            if walked <= start && walked + length > start {
                side.push(at(start));
            }
            if walked + length > start {
                side.push(if walked + length > GIZMO_GRIP_END {
                    at(GIZMO_GRIP_END)
                } else {
                    to
                });
            }
            walked += length;
        }
        from = to;
        k += way as isize;
    }
    side
}

fn direction_at_end(line: &[[f32; 2]]) -> Option<[f32; 2]> {
    if line.len() < 2 {
        return None;
    }
    let a = line[line.len() - 2];
    let b = line[line.len() - 1];
    let len = screen_apart(a, b);
    if len <= 1e-5 {
        None
    } else {
        Some([(b[0] - a[0]) / len, (b[1] - a[1]) / len])
    }
}

fn push_arrowhead(polylines: &mut Vec<OverlayPolyline>, grip: &[[f32; 2]], color: [u8; 4]) {
    let Some(d) = direction_at_end(grip) else {
        return;
    };
    let tip = grip[grip.len() - 1];
    let apex = [tip[0] + 9.0 * d[0], tip[1] + 9.0 * d[1]];
    let wing_l = [
        tip[0] - 3.0 * d[0] - 6.0 * d[1],
        tip[1] - 3.0 * d[1] + 6.0 * d[0],
    ];
    let wing_r = [
        tip[0] - 3.0 * d[0] + 6.0 * d[1],
        tip[1] - 3.0 * d[1] - 6.0 * d[0],
    ];
    let base_mid = [(wing_l[0] + wing_r[0]) * 0.5, (wing_l[1] + wing_r[1]) * 0.5];
    let inner_l = [
        (wing_l[0] + base_mid[0]) * 0.5,
        (wing_l[1] + base_mid[1]) * 0.5,
    ];
    let inner_r = [
        (wing_r[0] + base_mid[0]) * 0.5,
        (wing_r[1] + base_mid[1]) * 0.5,
    ];
    // 外轮廓 + 内部填充笔画，在软件光栅器中呈现与 SVG 实心箭头一致的清晰三角头
    polylines.push(OverlayPolyline {
        points: vec![wing_l, apex, wing_r, wing_l],
        width: 1.8,
        color,
        dashed: false,
    });
    polylines.push(OverlayPolyline {
        points: vec![inner_l, apex, inner_r],
        width: 2.2,
        color,
        dashed: false,
    });
}

fn trunk_distance_direct(figure: &Figure, frames: &TorsoFrames, p: Vec3) -> f32 {
    let mut d = f32::INFINITY;
    for prim in &figure.primitives {
        if prim.is_limb {
            continue;
        }
        let rp =
            figure.rest[prim.joint] + frames.q[prim.joint].conjugate() * (p - frames.p[prim.joint]);
        let pd = primitive_sdf(prim, rp);
        d = if !d.is_finite() {
            pd
        } else {
            smooth_union(d, pd, prim.blend)
        };
    }
    d
}

/// 沿视线向镜头步进检测点 `pt` 是否被躯干遮挡（对齐 `PoseHandles.ts:220-229`，仅看 `trunk_mask` 不被自身手臂误挡）。
fn is_occluded_by_trunk(
    figure: &Figure,
    frames: &TorsoFrames,
    body: Option<&BodyShape>,
    eye_body: Vec3,
    pt: Vec3,
) -> bool {
    let to_eye = eye_body - pt;
    let max_dist = to_eye.length().min(GIZMO_SIGHT_RANGE);
    if max_dist <= 1e-4 {
        return false;
    }
    let sight = to_eye / to_eye.length();
    let mut t = 0.0f32;
    while t < max_dist {
        let probe = pt + sight * t;
        let d = if let Some(b) = body {
            b.distance(probe, b.trunk_mask)
        } else {
            trunk_distance_direct(figure, frames, probe)
        };
        if d < 0.0 {
            return true;
        }
        t += d.max(GIZMO_SIGHT_STEP);
    }
    false
}

fn push_visibility_split_polylines(
    out: &mut Vec<OverlayPolyline>,
    line: &[[f32; 2]],
    hidden: &[bool],
    width: f32,
    front_color: [u8; 4],
    behind_color: [u8; 4],
) {
    if line.len() < 2 || hidden.len() != line.len() {
        return;
    }
    for target_behind in [true, false] {
        let mut run: Vec<[f32; 2]> = Vec::new();
        for i in 0..(line.len() - 1) {
            let seg_behind = hidden[i] && hidden[i + 1];
            if seg_behind == target_behind {
                if run.is_empty() {
                    run.push(line[i]);
                }
                run.push(line[i + 1]);
            } else if run.len() >= 2 {
                out.push(OverlayPolyline {
                    points: std::mem::take(&mut run),
                    width,
                    color: if target_behind {
                        behind_color
                    } else {
                        front_color
                    },
                    dashed: target_behind,
                });
            } else {
                run.clear();
            }
        }
        if run.len() >= 2 {
            out.push(OverlayPolyline {
                points: run,
                width,
                color: if target_behind {
                    behind_color
                } else {
                    front_color
                },
                dashed: target_behind,
            });
        }
    }
}

/// 生成可直接交给 `render.rs` 光栅化的关节/骨骼/扭转引导圆环/可见-遮挡分界虚线弧/双向箭头头 `ViewportOverlay`（1:1 对齐 `PoseHandles.ts`）。
pub fn build_torso_gizmo_overlay(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &Figure,
    frames: &TorsoFrames,
    angles: &TorsoAngles,
    selected_joint: Option<usize>,
    hovered_joint: Option<usize>,
    active_dof: Option<usize>,
    seat: Option<SeatSpec>,
    body: Option<&BodyShape>,
) -> ViewportOverlay {
    let mut ov = ViewportOverlay::default();
    let proj = ViewportProjector::from_camera(camera, width, height);
    let eye_body = proj.eye_in_body(figure);
    let handles = torso_handles(figure.half);

    // 1. 骨骼连线（末端被躯干遮挡时自动切换虚线，对齐 `.pose-bone.behind`）
    for h in &handles {
        let parent_idx = TORSO_PARENT[h.end_joint];
        let from_joint = if parent_idx >= 0 {
            parent_idx as usize
        } else {
            h.joint
        };
        if let (Some(a), Some(b)) = (
            proj.project_body_point(figure, frames.p[from_joint]),
            proj.project_body_point(figure, frames.p[h.end_joint]),
        ) {
            let behind = h.end_joint != JOINT_NECK
                && is_occluded_by_trunk(figure, frames, body, eye_body, frames.p[h.end_joint]);
            ov.lines.push(OverlayLine {
                x0: a[0],
                y0: a[1],
                x1: b[0],
                y1: b[1],
                width: 2.0,
                color: if behind {
                    [78, 128, 238, 130]
                } else {
                    [78, 128, 238, 165]
                },
                dashed: behind,
            });
        }
    }

    // 2. 选中关节的活动极限弧线 + 72 段扭转引导圆环 + 躯干遮挡虚线 + 加粗握柄段与双向拖动箭头头
    if let Some(sel) = selected_joint {
        if let Some(handle) = handles
            .iter()
            .find(|h| h.joint == sel || h.end_joint == sel)
        {
            let axes = handle_axes(handle);
            // X 红 (#ff6166)、Y 绿 (#62c073)、Z 蓝 (#52a8ff)，与 style.css .axis-x/y/z 完全一致
            let axis_rgb: [[u8; 3]; 3] = [[255, 97, 102], [98, 192, 115], [82, 168, 255]];

            for spec in axes {
                if let Some(act) = active_dof {
                    if act != spec.index {
                        continue;
                    }
                }
                let dof_idx = spec.index;
                let is_twist = spec.twist && spec.joint == handle.joint;
                let point = dragged_point(figure, handle, angles, dof_idx, eye_body, seat);
                let arc_3d = dof_arc(figure, point, angles, dof_idx, seat);

                let mut line: Vec<[f32; 2]> = Vec::with_capacity(arc_3d.len());
                let mut valid_3d: Vec<Vec3> = Vec::with_capacity(arc_3d.len());
                for &p3 in &arc_3d {
                    if let Some(p2) = proj.project_body_point(figure, p3) {
                        line.push(p2);
                        valid_3d.push(p3);
                    }
                }
                if line.len() < 2 {
                    continue;
                }

                let t = position_on_arc(line.len(), dof_idx, angles[dof_idx]);
                let mut side_pos = grip_side(&line, t, 1, is_twist);
                let mut side_neg = grip_side(&line, t, -1, is_twist);
                if t > (line.len() - 1) as f32 * 0.5 {
                    std::mem::swap(&mut side_pos, &mut side_neg);
                }
                let main_grip = side_pos;
                let other_grip = side_neg;
                if main_grip.len() < 2 {
                    continue;
                }

                let rgb = axis_rgb[spec.axis.min(2)];
                let circle = if is_twist {
                    Some(ring_through(figure, point, angles, seat))
                } else {
                    None
                };

                // 2a. 扭转自由度的 72 点整圈引导环（.pose-arc .ring）
                if let Some(ref ring) = circle {
                    let mut ring_2d = Vec::with_capacity(ring.line.len());
                    let mut ring_hidden = Vec::with_capacity(ring.line.len());
                    let view_to_center = eye_body - ring.center;
                    for &rp in &ring.line {
                        if let Some(p2) = proj.project_body_point(figure, rp) {
                            let beyond = view_to_center.dot(rp - ring.center) < 0.0;
                            let occ =
                                beyond || is_occluded_by_trunk(figure, frames, body, eye_body, rp);
                            ring_2d.push(p2);
                            ring_hidden.push(occ);
                        }
                    }
                    push_visibility_split_polylines(
                        &mut ov.polylines,
                        &ring_2d,
                        &ring_hidden,
                        1.0,
                        [rgb[0], rgb[1], rgb[2], 70],
                        [rgb[0], rgb[1], rgb[2], 48],
                    );
                }

                // 2b. 整条活动范围弧（可见实线 .range + 被遮挡/绕背虚线 .range.behind）
                let hidden: Vec<bool> = valid_3d
                    .iter()
                    .map(|&p3| {
                        let beyond = circle
                            .as_ref()
                            .is_some_and(|c| (eye_body - c.center).dot(p3 - c.center) < 0.0);
                        beyond || is_occluded_by_trunk(figure, frames, body, eye_body, p3)
                    })
                    .collect();
                push_visibility_split_polylines(
                    &mut ov.polylines,
                    &line,
                    &hidden,
                    1.6,
                    [rgb[0], rgb[1], rgb[2], 145],
                    [rgb[0], rgb[1], rgb[2], 95],
                );

                // 2c. 受控点两侧加粗可拖动段（.grip）与双向箭头头（.head，两端间距 > 24px 时双头，侧对重叠时单头）
                let main_tip = main_grip[main_grip.len() - 1];
                let show_other = other_grip.len() >= 2
                    && screen_apart(main_tip, other_grip[other_grip.len() - 1]) > GIZMO_HEADS_APART;
                let grip_color = if active_dof == Some(dof_idx) {
                    [rgb[0], rgb[1], rgb[2], 255]
                } else {
                    [rgb[0], rgb[1], rgb[2], 240]
                };

                ov.polylines.push(OverlayPolyline {
                    points: main_grip.clone(),
                    width: 3.5,
                    color: grip_color,
                    dashed: false,
                });
                push_arrowhead(&mut ov.polylines, &main_grip, grip_color);

                if show_other {
                    ov.polylines.push(OverlayPolyline {
                        points: other_grip.clone(),
                        width: 3.5,
                        color: grip_color,
                        dashed: false,
                    });
                    push_arrowhead(&mut ov.polylines, &other_grip, grip_color);
                }
            }
        }
    }

    // 3. 关节点圆圈（绘制在弧线层上方，与 PoseHandles.ts 叠放顺序一致）
    for h in &handles {
        if let Some(p2) = proj.project_body_point(figure, frames.p[h.end_joint]) {
            let is_sel = selected_joint == Some(h.joint) || selected_joint == Some(h.end_joint);
            let is_hov = hovered_joint == Some(h.joint) || hovered_joint == Some(h.end_joint);
            let behind = h.end_joint != JOINT_NECK
                && is_occluded_by_trunk(figure, frames, body, eye_body, frames.p[h.end_joint]);
            let alpha: u8 = if behind && !is_sel { 145 } else { 245 };
            ov.circles.push(OverlayCircle {
                cx: p2[0],
                cy: p2[1],
                radius: if is_sel {
                    GIZMO_DOT_RADIUS + 0.5
                } else if is_hov {
                    GIZMO_DOT_RADIUS
                } else {
                    GIZMO_DOT_RADIUS - 0.5
                },
                fill: if is_sel {
                    [58, 122, 254, alpha]
                } else if is_hov {
                    [150, 195, 255, alpha]
                } else {
                    [255, 255, 255, alpha]
                },
                stroke: if is_sel {
                    [255, 255, 255, alpha]
                } else {
                    [58, 122, 254, alpha]
                },
                stroke_width: 2.2,
            });
        }
    }

    ov
}

/// 关节 Gizmo 指针命中结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TorsoGizmoHit {
    /// 命中可拖动末端控制点（用于 IK 拖拽）。
    JointHandle {
        joint: usize,
        end_joint: usize,
        screen_dist: f32,
    },
    /// 命中选中关节的某条活动极限圆弧（用于单自由度精准滑动）。
    DofArc {
        joint: usize,
        dof_index: usize,
        /// 归一化进度 `[0, 1]`。
        param_t: f32,
        screen_dist: f32,
    },
}

fn dist_point_to_segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let l2 = ab.length_squared();
    let t = if l2 > 1e-8 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = a + ab * t;
    (p.distance(q), t)
}

/// 对当前视口中的关节点与选中关节极限圆弧执行屏幕空间命中测试（对齐 `PoseHandles.ts:nearestDot / nearestArc`）。
pub fn hit_test_joint(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &Figure,
    frames: &TorsoFrames,
    angles: &TorsoAngles,
    selected_joint: Option<usize>,
    seat: Option<SeatSpec>,
    px: f32,
    py: f32,
) -> Option<TorsoGizmoHit> {
    let proj = ViewportProjector::from_camera(camera, width, height);
    let ptr = Vec2::new(px, py);
    let handles = torso_handles(figure.half);

    // 优先检测控制点圆球（GRAB = 20px，并腿重叠时选最近圆心）
    let mut best_handle: Option<TorsoGizmoHit> = None;
    for h in &handles {
        if let Some(p2) = proj.project_body_point(figure, frames.p[h.end_joint]) {
            let d = ptr.distance(Vec2::from_array(p2));
            if d <= GIZMO_GRAB_RADIUS {
                let better = match best_handle {
                    Some(TorsoGizmoHit::JointHandle { screen_dist, .. }) => d < screen_dist,
                    _ => true,
                };
                if better {
                    best_handle = Some(TorsoGizmoHit::JointHandle {
                        joint: h.joint,
                        end_joint: h.end_joint,
                        screen_dist: d,
                    });
                }
            }
        }
    }
    if best_handle.is_some() {
        return best_handle;
    }

    // 其次检测选中关节的弧线（半宽阈值 12px，与 .pose-arc .pose-grab stroke-width: 24 一致）
    if let Some(sel) = selected_joint {
        if let Some(handle) = handles
            .iter()
            .find(|h| h.joint == sel || h.end_joint == sel)
        {
            let eye_body = proj.eye_in_body(figure);
            let axes = handle_axes(handle);
            let mut best_arc: Option<TorsoGizmoHit> = None;
            for spec in axes {
                let dof_idx = spec.index;
                let pts = sample_dof_arc(figure, handle, angles, dof_idx, eye_body, seat);
                let spts: Vec<Vec2> = pts
                    .iter()
                    .filter_map(|&p| proj.project_body_point(figure, p).map(Vec2::from_array))
                    .collect();
                if spts.len() < 2 {
                    continue;
                }
                let segs = (spts.len() - 1) as f32;
                for i in 0..(spts.len() - 1) {
                    let (d, local_t) = dist_point_to_segment(ptr, spts[i], spts[i + 1]);
                    if d <= 12.0 {
                        let better = match best_arc {
                            Some(TorsoGizmoHit::DofArc { screen_dist, .. }) => d < screen_dist,
                            _ => true,
                        };
                        if better {
                            best_arc = Some(TorsoGizmoHit::DofArc {
                                joint: handle.joint,
                                dof_index: dof_idx,
                                param_t: (i as f32 + local_t) / segs,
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

    None
}

/// 执行指针拖拽：拖动关节点时经 `follow_orbit` + `reach()` 绕障 IK 求解，拖动弧线/圆环时经 `slide_along()` 连续滑动防重影跳变。
pub fn drag_joint_or_arc(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &'static Figure,
    start_angles: &TorsoAngles,
    current_angles: &TorsoAngles,
    seat: Option<SeatSpec>,
    hit: TorsoGizmoHit,
    px: f32,
    py: f32,
) -> TorsoAngles {
    let proj = ViewportProjector::from_camera(camera, width, height);
    let eye_body = proj.eye_in_body(figure);
    let handles = torso_handles(figure.half);
    match hit {
        TorsoGizmoHit::JointHandle { joint, .. } => {
            let Some(handle) = handles.iter().find(|h| h.joint == joint) else {
                return *current_angles;
            };
            let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
            let start_frames = torso_forward_kinematics(figure, start_angles, mode);
            let at = start_frames.p[handle.end_joint];
            let parent_idx = TORSO_PARENT[handle.end_joint];
            let pivot = if parent_idx >= 0 {
                start_frames.p[parent_idx as usize]
            } else {
                figure.center
            };
            let cam_fwd = (Vec3::from_array(camera.target) - Vec3::from_array(camera.eye))
                .normalize_or(Vec3::NEG_Z);
            let (ray_o, ray_d) = proj.unproject_body_ray(figure, px, py);
            let denom = ray_d.dot(cam_fwd);
            let pointer = if denom.abs() > 1e-5 {
                let t = (at - ray_o).dot(cam_fwd) / denom;
                ray_o + ray_d * t.max(0.05)
            } else {
                at
            };
            let target = follow_orbit(at, pivot, eye_body, pointer, figure.half == BodyHalf::Upper);
            reach(figure, handle, start_angles, current_angles, target, seat)
        }
        TorsoGizmoHit::DofArc {
            joint,
            dof_index,
            param_t,
            ..
        } => {
            let Some(handle) = handles.iter().find(|h| h.joint == joint) else {
                return *current_angles;
            };
            let point = dragged_point(figure, handle, start_angles, dof_index, eye_body, seat);
            let pts = dof_arc(figure, point, start_angles, dof_index, seat);
            let spts: Vec<[f32; 2]> = pts
                .iter()
                .filter_map(|&p| proj.project_body_point(figure, p))
                .collect();
            if spts.len() < 2 {
                return *current_angles;
            }
            let spec = TORSO_DOFS[dof_index];
            let detour = if point.joint == spec.joint && spec.twist {
                GIZMO_RING_DETOUR
            } else {
                GIZMO_ARC_DETOUR
            };
            let last = (spts.len() - 1) as f32;
            let start_t = position_on_arc(spts.len(), dof_index, start_angles[dof_index]);
            let cur_t = position_on_arc(spts.len(), dof_index, current_angles[dof_index]);
            let grab_pt = point_along(&spts, param_t.clamp(0.0, 1.0) * last);
            let anchor_pt = point_along(&spts, start_t);
            let virtual_ptr = [
                px + (anchor_pt[0] - grab_pt[0]),
                py + (anchor_pt[1] - grab_pt[1]),
            ];
            let next_t = slide_along(&spts, cur_t, virtual_ptr, detour);
            let lo = spec.min_rad();
            let hi = spec.max_rad();
            let mut next = *current_angles;
            next[dof_index] = lo + (hi - lo) * (next_t / last).clamp(0.0, 1.0);
            approach_angles(figure, current_angles, &next)
        }
    }
}

// ============================================================================
// 服装自动取景包围点 `garment_framing_points`（1:1 对齐 `src/app/garmentFraming.ts`）
// ============================================================================

/// 服装自动取景规格（1:1 对应 `garmentFraming.ts` 所需的上装/下装版型包围参数）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GarmentFramingSpec {
    pub half: BodyHalf,
    pub upper_figure: UpperFigure,
    /// 上装下摆半宽、半厚 `[width, depth]`（米，对应 `spec.drape.hem`）。
    pub drape_hem: [f32; 2],
    /// 上装下摆高度（米，对应 `spec.hem`）。
    pub hem_y: f32,
    /// 上装袖口半径（米，对应 `spec.sleeve.end`）。
    pub sleeve_end: f32,
    /// 短袖开口沿上臂比例（如 `Some(0.75)`，对应 `'upperArm' in spec.sleeve.reach`）；长袖为 `None`。
    pub sleeve_upper_arm_ratio: Option<f32>,
    /// 长袖袖口超出手腕关节的延伸米数（对应 `spec.sleeve.reach.wrist`）。
    pub sleeve_wrist_ext: f32,
    /// 下装是否为西裤（`spec.style === 'trousers'`）；裙装为 `false`。
    pub is_trousers: bool,
    /// 下装腰头上沿高度（米，默认 `1.06`，对应 `spec.waist.top`）。
    pub waist_top: f32,
    /// 下装腰头宽度（米，默认 `0.034`，对应 `spec.waist.width`）。
    pub waist_width: f32,
    /// 下装裙长（腰头以下，米，对应 `spec.length`）。
    pub skirt_length: f32,
}

impl Default for GarmentFramingSpec {
    fn default() -> Self {
        Self::from_garment_options(
            GarmentKind::Shirt,
            UpperFigure::Male,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            None,
        )
    }
}

impl GarmentFramingSpec {
    /// 从原版 `garments.ts` 的 6 款服装、男女体型、衬衫版型/袖长与百褶裙长度构造精确取景规格。
    pub fn from_garment_options(
        kind: GarmentKind,
        upper_figure: UpperFigure,
        shirt_fit: ShirtFit,
        shirt_sleeve: ShirtSleeve,
        pleated_length_cm: Option<u32>,
    ) -> Self {
        if kind.is_lower() {
            let (is_trousers, skirt_length) = match kind {
                GarmentKind::Trousers => (true, 0.0),
                GarmentKind::Skirt => (false, 0.86),
                GarmentKind::Pleated => (
                    false,
                    pleated_length_cm.unwrap_or(46).clamp(30, 85) as f32 * 0.01,
                ),
                _ => (false, 0.46),
            };
            return Self {
                half: BodyHalf::Lower,
                upper_figure,
                drape_hem: [0.0, 0.0],
                hem_y: 0.0,
                sleeve_end: 0.0,
                sleeve_upper_arm_ratio: None,
                sleeve_wrist_ext: 0.0,
                is_trousers,
                waist_top: 1.06,
                waist_width: 0.034,
                skirt_length,
            };
        }

        let (drape_hem, hem_y, bicep, long_end, wrist_ext) = match (upper_figure, kind) {
            (UpperFigure::Male, GarmentKind::Shirt) => match shirt_fit {
                ShirtFit::Slim => ([0.18, 0.125], 0.78, 0.058, 0.037, 0.01),
                ShirtFit::Regular => ([0.20, 0.138], 0.78, 0.066, 0.040, 0.01),
                ShirtFit::Loose => ([0.232, 0.165], 0.78, 0.080, 0.045, 0.01),
            },
            (UpperFigure::Female, GarmentKind::Shirt) => match shirt_fit {
                ShirtFit::Slim => ([0.171, 0.108], 0.880, 0.052, 0.035, 0.01),
                ShirtFit::Regular => ([0.179, 0.112], 0.873, 0.058, 0.035, 0.01),
                ShirtFit::Loose => ([0.190, 0.120], 0.865, 0.072, 0.040, 0.01),
            },
            (UpperFigure::Male, GarmentKind::Coat) => ([0.235, 0.160], 0.66, 0.082, 0.055, 0.025),
            (UpperFigure::Female, GarmentKind::Coat) => ([0.240, 0.165], 0.66, 0.072, 0.050, 0.025),
            (UpperFigure::Male, GarmentKind::Down) => ([0.210, 0.155], 0.84, 0.098, 0.048, 0.0),
            (UpperFigure::Female, GarmentKind::Down) => ([0.212, 0.150], 0.84, 0.087, 0.044, 0.0),
            _ => ([0.20, 0.138], 0.78, 0.066, 0.040, 0.01),
        };

        let (sleeve_end, sleeve_upper_arm_ratio, sleeve_wrist_ext) =
            if kind == GarmentKind::Shirt && shirt_sleeve == ShirtSleeve::Short {
                (bicep, Some(0.75), 0.0)
            } else {
                (long_end, None, wrist_ext)
            };

        Self {
            half: BodyHalf::Upper,
            upper_figure,
            drape_hem,
            hem_y,
            sleeve_end,
            sleeve_upper_arm_ratio,
            sleeve_wrist_ext,
            is_trousers: false,
            waist_top: 1.06,
            waist_width: 0.034,
            skirt_length: 0.0,
        }
    }
}

/// 按显式 `figure` 计算当前姿态与服装版型在场景空间（`TORSO_SCALE = 0.4`）中的稳定取景包围点集。
pub fn garment_framing_points_with_figure(
    figure: &Figure,
    frames: &TorsoFrames,
    spec: &GarmentFramingSpec,
) -> Vec<[f32; 3]> {
    let mut points: Vec<Vec3> = Vec::new();
    let visit_corners = |center: Vec3, radius: Vec3, visit: &mut dyn FnMut(Vec3)| {
        for sx in [-1.0f32, 1.0] {
            for sy in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    visit(center + Vec3::new(sx, sy, sz) * radius);
                }
            }
        }
    };

    let mut hip_width = 0.0f32;
    for prim in &figure.primitives {
        let mut place = |mut pt: Vec3| {
            if let Some(cut) = prim.cut {
                let n = cut.normal.normalize_or_zero();
                let dist = (pt - cut.point).dot(n);
                if dist > 0.0 {
                    pt -= n * dist;
                }
            }
            pt = frames.p[prim.joint] + frames.q[prim.joint] * (pt - figure.rest[prim.joint]);
            if prim.joint == JOINT_PELVIS {
                hip_width = hip_width.max((pt.x - frames.p[prim.joint].x).abs());
            }
            points.push(pt);
        };
        match prim.shape {
            PrimitiveShape::Ellipsoid { c, r } => visit_corners(c, r, &mut place),
            PrimitiveShape::Cone { a, b, r1, r2 } => {
                visit_corners(a, Vec3::splat(r1), &mut place);
                visit_corners(b, Vec3::splat(r2), &mut place);
            }
        }
    }

    if figure.half == BodyHalf::Upper {
        let [width, depth] = spec.drape_hem;
        for x in [-width, width] {
            for z in [-depth, depth] {
                points.push(Vec3::new(x, spec.hem_y, z));
            }
        }
        for &(shoulder, elbow, wrist) in &[
            (JOINT_SHOULDER_R, JOINT_ELBOW_R, JOINT_WRIST_R),
            (JOINT_SHOULDER_L, JOINT_ELBOW_L, JOINT_WRIST_L),
        ] {
            let opening = if let Some(ratio) = spec.sleeve_upper_arm_ratio {
                frames.p[shoulder].lerp(frames.p[elbow], ratio)
            } else {
                let dir = (frames.p[wrist] - frames.p[elbow]).normalize_or_zero();
                frames.p[wrist] + dir * spec.sleeve_wrist_ext
            };
            visit_corners(opening, Vec3::splat(spec.sleeve_end), &mut |pt| {
                points.push(pt);
            });
        }
    } else if !spec.is_trousers {
        // 坐、蹲、跪时，超过腰头到地面距离的裙长向外铺开，用落地 24 点圆环预留裙摆空间
        let drop = spec.waist_top - spec.waist_width + frames.p[JOINT_PELVIS].y
            - figure.rest[JOINT_PELVIS].y;
        if spec.skirt_length > drop {
            let radius = hip_width + spec.skirt_length - drop;
            let samples = 24usize;
            for i in 0..samples {
                let angle = (i as f32 / samples as f32) * TAU;
                points.push(Vec3::new(radius * angle.cos(), 0.0, radius * angle.sin()));
            }
        }
    }

    points
        .into_iter()
        .map(|pt| ((pt - figure.center) * TORSO_SCALE).to_array())
        .collect()
}

/// 计算当前姿态与版型在场景空间（`TORSO_SCALE = 0.4`）中的自动取景包围点集（1:1 对齐 `src/app/garmentFraming.ts:garmentPoints`）。
pub fn garment_framing_points(frames: &TorsoFrames, spec: &GarmentFramingSpec) -> Vec<[f32; 3]> {
    let half = if frames.grounded {
        BodyHalf::Lower
    } else {
        spec.half
    };
    let figure = figure_for(half, spec.upper_figure);
    garment_framing_points_with_figure(figure, frames, spec)
}

#[cfg(test)]
mod torso_tests {
    use super::*;

    fn quantize_pos(p: [f32; 3]) -> (i64, i64, i64) {
        (
            (p[0] as f64 * 1e5).round() as i64,
            (p[1] as f64 * 1e5).round() as i64,
            (p[2] as f64 * 1e5).round() as i64,
        )
    }

    fn assert_part_watertight(
        label: &str,
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
        indices: &[u32],
    ) {
        assert!(!positions.is_empty(), "{label}: empty positions");
        assert_eq!(
            positions.len(),
            normals.len(),
            "{label}: normal count mismatch"
        );
        assert_eq!(indices.len() % 3, 0, "{label}: indices not multiple of 3");
        assert!(!indices.is_empty(), "{label}: empty indices");

        for (vi, (&p, &n)) in positions.iter().zip(normals.iter()).enumerate() {
            let pv = Vec3::from_array(p);
            let nv = Vec3::from_array(n);
            assert!(
                pv.is_finite() && nv.is_finite(),
                "{label}: non-finite at {vi}"
            );
            let len = nv.length();
            assert!(
                (len - 1.0).abs() < 1e-3,
                "{label}: non-unit normal at {vi}: len={len}"
            );
        }

        // 按几何坐标合并重合顶点（切口平面盖子与侧面拥有相同坐标但独立法线），验证每条有向边严格配对、无边界空洞
        let mut canon_map: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut next_id = 0u32;
        let canon: Vec<u32> = positions
            .iter()
            .map(|&p| {
                *canon_map.entry(quantize_pos(p)).or_insert_with(|| {
                    let id = next_id;
                    next_id += 1;
                    id
                })
            })
            .collect();

        let mut edge_balance: HashMap<(u32, u32), i32> = HashMap::new();
        for tri in indices.chunks_exact(3) {
            let a = canon[tri[0] as usize];
            let b = canon[tri[1] as usize];
            let c = canon[tri[2] as usize];
            if a == b || b == c || c == a {
                continue;
            }
            for &(u, v) in &[(a, b), (b, c), (c, a)] {
                let (lo, hi, sign) = if u < v { (u, v, 1) } else { (v, u, -1) };
                *edge_balance.entry((lo, hi)).or_insert(0) += sign;
            }
        }
        assert!(
            !edge_balance.is_empty(),
            "{label}: no non-degenerate triangles"
        );
        let open_edges: usize = edge_balance.values().filter(|&&bal| bal != 0).count();
        assert_eq!(
            open_edges, 0,
            "{label}: mesh is not watertight! open/unbalanced edges = {open_edges}"
        );
    }

    #[test]
    fn torso_upper_surface_nets_and_clip_caps_watertight_and_styled() {
        for kind in [UpperFigure::Male, UpperFigure::Female] {
            let fig = upper_figure(kind);
            let parts = upper_bone_parts(kind);
            // pelvis, chest, neck, shoulder-r, elbow-r, shoulder-l, elbow-l 共 7 块刚体骨骼网格
            assert_eq!(parts.len(), 7, "{kind:?} 应生成 7 块骨骼 Surface Nets 网格");
            for part in parts {
                let label = format!("{kind:?}-{}", TORSO_JOINTS[part.joint]);
                assert_part_watertight(
                    &label,
                    &part.local_positions,
                    &part.local_normals,
                    &part.indices,
                );
            }

            // 验证颈部切面 NECK_CUT 与大腿根切面 HIP_CUT 具有独立平面外法线封盖顶点
            let neck_part = parts.iter().find(|p| p.joint == JOINT_NECK).unwrap();
            let neck_cut_n = Vec3::new(0.0, 1.0, 0.15).normalize();
            let neck_cap_verts = neck_part
                .local_normals
                .iter()
                .filter(|&&n| Vec3::from_array(n).dot(neck_cut_n) > 0.9999)
                .count();
            assert!(
                neck_cap_verts >= 10,
                "{kind:?} 颈部切口应包含独立平面封盖顶点, 实际={neck_cap_verts}"
            );

            let pelvis_part = parts.iter().find(|p| p.joint == JOINT_PELVIS).unwrap();
            let pelvis_origin = fig.rest[JOINT_PELVIS];
            let hip_cap_verts = pelvis_part
                .local_positions
                .iter()
                .zip(pelvis_part.local_normals.iter())
                .filter(|&(&lp, &ln)| {
                    let wp = pelvis_origin + Vec3::from_array(lp);
                    (wp.y - 0.74).abs() < 1e-4 && Vec3::from_array(ln).dot(Vec3::NEG_Y) > 0.9999
                })
                .count();
            assert!(
                hip_cap_verts >= 20,
                "{kind:?} 胯部左右双腿切口应包含独立 -Y 法线平面封盖顶点, 实际={hip_cap_verts}"
            );

            let stand_angles = torso_angles_by_preset("akimbo").unwrap();
            let frames = torso_forward_kinematics(fig, &stand_angles, SupportMode::Disabled);
            let mesh = build_mannequin_mesh(BodyHalf::Upper, kind, &frames, None);
            assert_eq!(mesh.base_color, DRESS_FORM_COLOR);
            assert_eq!(mesh.fabric_finish, Some(DRESS_FORM_FINISH));
            assert!(mesh.positions.len() > 2500);
        }

        let lower_fig = lower_figure();
        let lower_angles = torso_angles_by_preset("upright").unwrap();
        let lower_frames = torso_forward_kinematics(lower_fig, &lower_angles, SupportMode::Stool);
        let lower_mesh =
            build_mannequin_mesh(BodyHalf::Lower, UpperFigure::Female, &lower_frames, None);
        assert_eq!(lower_mesh.base_color, DRESS_FORM_COLOR);
        assert_eq!(lower_mesh.fabric_finish, Some(DRESS_FORM_FINISH));
    }

    #[test]
    fn torso_support_props_lathe_rounded_box_and_stand_in_front_seating() {
        let fig = lower_figure();

        // 1. 站姿仅渲染 96 段倒角圆台 FLOOR
        let upright_ang = torso_angles_by_preset("upright").unwrap();
        let mut standing = torso_forward_kinematics(fig, &upright_ang, SupportMode::Stool);
        assert_eq!(standing.stool, 0.0);
        let floor_meshes = build_support_prop_meshes(fig, &standing);
        assert_eq!(floor_meshes.len(), 1);
        let fm = &floor_meshes[0];
        assert_eq!(fm.base_color, DRESS_FORM_COLOR);
        assert_eq!(fm.fabric_finish, Some(DRESS_FORM_FINISH));

        // 2. 并腿坐（圆凳）与侧坐（长方形圆角坐板）法线方向与水密性核验
        for (preset, mode) in [
            ("kneesTogether", SupportMode::Stool),
            ("sit", SupportMode::Board),
        ] {
            let ang = torso_angles_by_preset(preset).unwrap();
            let seated = torso_forward_kinematics(fig, &ang, mode);
            assert!(seated.stool > 0.25, "{preset} 应升起凳子");
            assert_eq!(
                visible_stool_height(&seated, seated.stool),
                seated.stool,
                "{preset} 落座后腿部净空足够，应完整显示目标凳高"
            );

            let props = build_support_prop_meshes_with_target(fig, &seated, seated.stool);
            assert_eq!(props.len(), 1);
            let pm = &props[0];
            assert_eq!(pm.base_color, DRESS_FORM_COLOR);
            assert_eq!(pm.fabric_finish, Some(DRESS_FORM_FINISH));
            assert_part_watertight(
                &format!("props-{preset}"),
                &pm.positions,
                &pm.normals,
                &pm.indices,
            );

            // 检查所有非退化三角形的几何面法线均与顶点法线同向（无内外翻转）
            for tri in pm.indices.chunks_exact(3) {
                let p0 = Vec3::from_array(pm.positions[tri[0] as usize]);
                let p1 = Vec3::from_array(pm.positions[tri[1] as usize]);
                let p2 = Vec3::from_array(pm.positions[tri[2] as usize]);
                let fnrm = (p1 - p0).cross(p2 - p0);
                if fnrm.length_squared() < 1e-14 {
                    continue;
                }
                let vnrm = Vec3::from_array(pm.normals[tri[0] as usize])
                    + Vec3::from_array(pm.normals[tri[1] as usize])
                    + Vec3::from_array(pm.normals[tri[2] as usize]);
                assert!(
                    fnrm.dot(vnrm) > 0.0,
                    "{preset}: 发现翻转三角形! fnrm={fnrm:?}, vnrm={vnrm:?}"
                );
            }
        }

        // 3. stand_in_front 与 interpolate_frames 入座插值防穿模核验
        let sit_ang = torso_angles_by_preset("kneesTogether").unwrap();
        let goal = torso_forward_kinematics(fig, &sit_ang, SupportMode::Stool);
        // 未前移（站在圆凳原位 z≈0）时，双腿占据凳位上方，visible_stool_height 必须为 0（隐藏圆凳防穿裙）
        assert_eq!(visible_stool_height(&standing, goal.stool), 0.0);
        let orig_pelvis_z = standing.p[JOINT_PELVIS].z;
        let forward = stand_in_front(&mut standing, &goal);
        assert!(forward > 0.05, "站姿应前移到圆凳前方, forward={forward}");
        assert!((standing.p[JOINT_PELVIS].z - (orig_pelvis_z + forward)).abs() < 1e-5);
        assert_eq!(standing.stool, goal.stool);
        // 移到凳前站定后，圆凳位于身后无腿遮挡，凳子在身后完整就位等待向后落座
        assert_eq!(visible_stool_height(&standing, goal.stool), goal.stool);

        let mid = interpolate_frames(fig, &standing, &goal, 0.5);
        let expected_mid_z = orig_pelvis_z + forward * 0.5;
        assert!(
            (mid.p[JOINT_PELVIS].z - expected_mid_z).abs() < 1e-4,
            "入座中途 pelvis.z 应平滑向后插值: got={}, expected={expected_mid_z}",
            mid.p[JOINT_PELVIS].z
        );
        assert!((mid.stool - goal.stool).abs() < 1e-4);
    }

    #[test]
    fn torso_convex_gap_clear_shin_and_obstacle_sliding_reach() {
        // 1. GJK convex_gap 精度验证
        let cube_a = [
            Vec3::new(-0.10, 0.0, 0.0),
            Vec3::new(-0.04, 0.0, 0.0),
            Vec3::new(-0.04, 0.1, 0.0),
            Vec3::new(-0.04, 0.0, 0.1),
        ];
        let cube_b = [
            Vec3::new(0.04, 0.0, 0.0),
            Vec3::new(0.10, 0.0, 0.0),
            Vec3::new(0.04, 0.1, 0.0),
            Vec3::new(0.04, 0.0, 0.1),
        ];
        let gap = convex_gap(&cube_a, &cube_b);
        assert!((gap - 0.08).abs() < 1e-3, "间距应为 0.08m, got={gap}");

        let overlap_b = [Vec3::new(-0.06, 0.02, 0.02), Vec3::new(0.05, 0.0, 0.0)];
        assert_eq!(convex_gap(&cube_a, &overlap_b), 0.0);

        // 2. 屈膝外旋（踝比膝更靠中线）时内收单腿：closing_hip + clear_shin 自动内旋髋部让开小腿
        let lower = lower_figure();
        let mut bent = torso_angles_by_preset("upright").unwrap();
        set_dof_deg(&mut bent, JOINT_HIP_R, "forward", 75.0);
        set_dof_deg(&mut bent, JOINT_KNEE_R, "flexion", 95.0);
        set_dof_deg(&mut bent, JOINT_HIP_R, "rotation", -20.0);
        set_dof_deg(&mut bent, JOINT_HIP_L, "forward", 75.0);
        set_dof_deg(&mut bent, JOINT_KNEE_L, "flexion", 95.0);
        set_dof_deg(&mut bent, JOINT_HIP_L, "rotation", -10.0);
        set_dof_deg(&mut bent, JOINT_HIP_R, "sideways", 12.0);
        set_dof_deg(&mut bent, JOINT_HIP_L, "sideways", 6.0);

        let mut adduct = bent;
        set_dof_deg(&mut adduct, JOINT_HIP_R, "sideways", -18.0);
        assert!(closing_hip(lower, &bent, &adduct).is_some());
        let safe = approach_angles(lower, &bent, &adduct);
        let rot_idx = TORSO_DOFS
            .iter()
            .find(|d| d.joint == JOINT_HIP_R && d.key == "rotation")
            .unwrap()
            .index;
        assert!(
            safe[rot_idx] > bent[rot_idx],
            "屈膝内收大腿时 clear_shin 应自动增大髋旋转让出小腿: before={}, after={}",
            bent[rot_idx],
            safe[rot_idx]
        );
        let safe_clear = nearest_clearance(lower, &joint_frames(lower, &safe));
        assert!(
            safe_clear[0] >= -1e-4 && safe_clear[1] >= -1e-4,
            "approach_angles 后双腿不得穿透: {safe_clear:?}"
        );

        // 3. 上装直臂奇异规避（MIN_BEND）与躯干阻挡绕障滑动（SLIDES = 4）
        let upper = upper_figure(UpperFigure::Male);
        let handles = torso_handles(BodyHalf::Upper);
        let forearm_r = handles.iter().find(|h| h.joint == JOINT_ELBOW_R).unwrap();
        let zero = rest_torso_angles();
        let rest_f = joint_frames(upper, &zero);
        // 从完全伸直（flexion=0）往身前上方够，MIN_BEND=0.05 能立刻打破奇异弯肘到达目标
        let front_goal = rest_f.p[JOINT_ELBOW_R] + Vec3::new(0.0, 0.0, 0.24);
        let bent_res = reach(upper, forearm_r, &zero, &zero, front_goal, None);
        let bent_f = joint_frames(upper, &bent_res);
        assert!(
            bent_f.p[JOINT_WRIST_R].distance(front_goal) < 0.03,
            "直臂起步 IK 应顺利弯肘逼近目标, dist={}",
            bent_f.p[JOINT_WRIST_R].distance(front_goal)
        );

        // 目标穿过胸口内部时，reach 应沿躯干表面滑动且保持安全净空
        let stand = torso_angles_by_preset("stand").unwrap();
        let across_chest = Vec3::new(0.12, 1.15, -0.05);
        let slid = reach(upper, forearm_r, &stand, &stand, across_chest, None);
        let slid_clear = nearest_clearance(upper, &joint_frames(upper, &slid));
        assert!(
            slid_clear[0] >= -1e-4 && slid_clear[1] >= -1e-4,
            "躯干绕障 IK 后前臂不得穿入胸廓: {slid_clear:?}"
        );
        assert!(directly_clear(
            upper,
            &joint_frames(upper, &stand),
            &joint_frames(upper, &stand)
        ));
    }

    #[test]
    fn torso_gizmo_slide_along_twist_ring_and_dashed_occlusion() {
        // 1. 构造一条侧对镜头折返重叠的 U 形折线（去程与回程仅相距 3px）：
        // 从去程 t = 1.0 拖动到 x = 40 时，slide_along(detour=2) 必须停留在去程分支 (t ≈ 2.0)，绝不跳到回程分支 (t ≈ 6.0)
        let folded_ring: Vec<[f32; 2]> = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [40.0, 0.0],
            [60.0, 0.0],
            [60.0, 3.0],
            [40.0, 3.0],
            [20.0, 3.0],
            [0.0, 3.0],
        ];
        let slid_t = slide_along(&folded_ring, 1.0, [40.0, 2.5], 2.0);
        assert!(
            (slid_t - 2.0).abs() < 0.25,
            "侧对重影圆环应留在当前前景分支 t≈2.0 而不跳到背面 t≈5.0, got={slid_t}"
        );

        // 2. ring_through 72 段闭合圆环与遮挡虚线/箭头头覆盖层验证
        let fig = upper_figure(UpperFigure::Female);
        let angles = torso_angles_by_preset("twist").unwrap();
        let frames = torso_forward_kinematics(fig, &angles, SupportMode::Disabled);
        let mut body = BodyShape::new(fig, 0.0);
        body.set_pose(&frames);

        let handles = torso_handles(BodyHalf::Upper);
        let chest_handle = handles.iter().find(|h| h.joint == JOINT_CHEST).unwrap();
        let eye_body = Vec3::new(0.0, 1.2, 2.2);
        let carried = dragged_point(fig, chest_handle, &angles, 4, eye_body, None);
        let ring = ring_through(fig, carried, &angles, None);
        assert_eq!(ring.line.len(), RING_POINTS + 1);
        assert!(ring.line[0].distance(ring.line[RING_POINTS]) < 1e-5);

        let cam = HandRefCamera {
            eye: [0.0, 0.02, 0.95],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        };
        let ov = build_torso_gizmo_overlay(
            &cam,
            800,
            600,
            fig,
            &frames,
            &angles,
            Some(JOINT_CHEST),
            None,
            None,
            None,
            Some(&body),
        );
        assert!(
            ov.polylines.iter().any(|p| p.dashed),
            "绕到躯干背面的圆环/圆弧段应生成 dashed=true 虚线折线"
        );
        assert!(
            ov.polylines
                .iter()
                .any(|p| !p.dashed && (p.width - 3.5).abs() < 1e-3),
            "应包含 width=3.5 的加粗 grip 可拖动弧段"
        );
    }

    #[test]
    fn torso_garment_framing_points_upper_and_lower_skirt_spread() {
        // 1. 上装大衣取景：包含下摆最低点 y = 0.66 -> scene y = (0.66 - 1.17) * 0.4 = -0.204
        let male = upper_figure(UpperFigure::Male);
        let stand = torso_angles_by_preset("stand").unwrap();
        let u_frames = torso_forward_kinematics(male, &stand, SupportMode::Disabled);
        let coat_spec = GarmentFramingSpec::from_garment_options(
            GarmentKind::Coat,
            UpperFigure::Male,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            None,
        );
        let coat_pts = garment_framing_points(&u_frames, &coat_spec);
        let min_y = coat_pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let expected_coat_hem_y = (0.66 - male.center.y) * TORSO_SCALE;
        assert!(
            (min_y - expected_coat_hem_y).abs() < 1e-4,
            "大衣下摆取景最低点应等于场景空间 hem_y: got={min_y}, expected={expected_coat_hem_y}"
        );

        // 2. 下装长圆裙（length = 0.86）：站姿 drop = 1.06 - 0.034 = 1.026 > 0.86 不铺地；深蹲时骨盆下降触发 24 点落地圆环
        let lower = lower_figure();
        let upright = torso_angles_by_preset("upright").unwrap();
        let squat = torso_angles_by_preset("squat").unwrap();
        let f_upright = torso_forward_kinematics(lower, &upright, SupportMode::Disabled);
        let f_squat = torso_forward_kinematics(lower, &squat, SupportMode::Disabled);

        let skirt_spec = GarmentFramingSpec::from_garment_options(
            GarmentKind::Skirt,
            UpperFigure::Female,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            None,
        );
        let trousers_spec = GarmentFramingSpec::from_garment_options(
            GarmentKind::Trousers,
            UpperFigure::Female,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            None,
        );

        let pts_upright = garment_framing_points(&f_upright, &skirt_spec);
        let pts_squat_skirt = garment_framing_points(&f_squat, &skirt_spec);
        let pts_squat_trousers = garment_framing_points(&f_squat, &trousers_spec);

        assert_eq!(
            pts_squat_skirt.len(),
            pts_upright.len() + 24,
            "深蹲长裙应额外追加 24 个落地裙摆圆环取景点"
        );
        assert_eq!(
            pts_squat_trousers.len(),
            pts_upright.len(),
            "西裤深蹲不应追加裙摆落地圆环"
        );

        let ground_y_scene = (0.0 - lower.center.y) * TORSO_SCALE;
        for p in &pts_squat_skirt[pts_upright.len()..] {
            assert!((p[1] - ground_y_scene).abs() < 1e-5);
        }
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return Err(format!("非法 base64 字符: {b}")),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

// ============================================================================
// 内置 HandRef 官方下身资产数据（legs.json 与 zip 压缩的 legs.glb）
// ============================================================================

pub const LEGS_JSON: &str = r#"{"joints":{"hip":[-0.1043,0.9017,0],"knee":[-0.065,0.4939,0.0288],"ankle":[-0.05,0.0755,0.0058],"toe":[-0.0636,0.0268,0.1415]},"shapes":[{"joint":"pelvis","central":true,"blend":0,"cut":false,"kind":"ellipsoid","numbers":[0,0.9042,0.0215,0.1802,0.0936,0.078]},{"joint":"pelvis","central":true,"blend":0.05,"cut":false,"kind":"ellipsoid","numbers":[0,1.0059,0.0212,0.1559,0.0938,0.102]},{"joint":"pelvis","central":true,"blend":0.05,"cut":false,"kind":"ellipsoid","numbers":[0,1.0971,0.0375,0.1298,0.0936,0.0924]},{"joint":"chest","central":true,"blend":0.06,"cut":true,"kind":"ellipsoid","numbers":[0,1.2295,0.0382,0.1389,0.1203,0.105]},{"joint":"pelvis","central":false,"blend":0.04,"cut":false,"kind":"ellipsoid","numbers":[-0.0555,0.9246,-0.0369,0.0814,0.0884,0.0666]},{"joint":"hip","central":false,"blend":0.04,"cut":false,"kind":"cone","numbers":[-0.0797,0.8665,-0.016,-0.086,0.7409,0.026,0.0698,0.0585]},{"joint":"hip","central":false,"blend":0.04,"cut":false,"kind":"cone","numbers":[-0.0883,0.7517,0.026,-0.0561,0.5107,0.0395,0.0852,0.0529]},{"joint":"hip","central":false,"blend":0.04,"cut":false,"kind":"ellipsoid","numbers":[-0.1228,0.8317,0.026,0.0429,0.1387,0.0817]},{"joint":"knee","central":false,"blend":0.03,"cut":false,"kind":"cone","numbers":[-0.0632,0.455,0.015,-0.0702,0.3439,0.0028,0.0509,0.0502]},{"joint":"knee","central":false,"blend":0.03,"cut":false,"kind":"cone","numbers":[-0.0666,0.2826,0.0088,-0.0586,0.1455,0.0017,0.0421,0.037]},{"joint":"knee","central":false,"blend":0.03,"cut":false,"kind":"ellipsoid","numbers":[-0.0628,0.3286,-0.0297,0.044,0.1301,0.0351]},{"joint":"ankle","central":false,"blend":0.03,"cut":false,"kind":"ellipsoid","numbers":[-0.0544,0.0461,0.0125,0.0253,0.05,0.0505]},{"joint":"ankle","central":false,"blend":0.03,"cut":false,"kind":"cone","numbers":[-0.069,0.024,-0.0132,-0.0954,0.0251,0.0896,0.0226,0.0203]},{"joint":"ankle","central":false,"blend":0.03,"cut":false,"kind":"cone","numbers":[-0.0556,0.1154,-0.0157,-0.0556,0.0289,0.0942,0.0265,0.0211]},{"joint":"ankle","central":false,"blend":0.025,"cut":false,"kind":"ellipsoid","numbers":[-0.0605,0.0138,0.1293,0.0631,0.0184,0.0685]}],"support":[[0.02,0.8102,0.0239,0,0.5137,13,0.4863],[-0.0199,0.8103,0.0239,0,0.5137,9,0.4863],[0.0224,0.8112,0.0015,0,0.5569,13,0.4431],[-0.0223,0.8112,0.0016,0,0.5569,9,0.4431],[0.0301,0.816,-0.0362,0,0.5176,13,0.4824],[-0.0302,0.8161,-0.0362,0,0.5176,9,0.4824],[-0.0404,0.457,0.0617,9,0.5765,10,0.4235],[-0.0879,0.4693,0.0578,9,0.5059,10,0.4941],[-0.0305,0.4548,0.0469,9,0.5608,10,0.4392],[-0.0958,0.4699,0.0464,9,0.5098,10,0.4902],[-0.0168,0.4614,0.0111,9,0.6039,10,0.3961],[-0.0321,0.093,-0.0009,10,0.5647,11,0.4353],[-0.0786,0.1008,0.0164,10,0.5176,11,0.4824],[-0.0763,0.0979,-0.0082,10,0.5804,11,0.4196],[-0.0399,0.0045,0.1834,11,1],[-0.067,0.0031,0.1832,11,1],[-0.0923,0.0034,0.1721,11,1],[-0.0344,0.003,0.158,11,1],[-0.0651,0,0.158,11,1],[-0.1182,0.0063,0.0984,11,1],[-0.0454,0.0012,-0.0178,11,1],[-0.0587,0.0024,-0.0286,11,1],[-0.0684,0.0042,-0.0326,11,1],[0.0874,0.4693,0.0573,13,0.5059,14,0.4941],[0.0412,0.4575,0.0606,13,0.5765,14,0.4235],[0.0955,0.4699,0.0462,13,0.5098,14,0.4902],[0.0312,0.4551,0.0465,13,0.5608,14,0.4392],[0.0164,0.4613,0.0112,13,0.6039,14,0.3961],[0.0786,0.1008,0.0164,14,0.5176,15,0.4824],[0.0321,0.093,-0.0008,14,0.5647,15,0.4353],[0.0763,0.0979,-0.0082,14,0.5804,15,0.4196],[0.0923,0.0035,0.1721,15,1],[0.0671,0.0031,0.1832,15,1],[0.0376,0.0051,0.1834,15,1],[0.1159,0.007,0.0983,15,1],[0.0651,0,0.158,15,1],[0.0345,0.003,0.158,15,1],[0.0684,0.0042,-0.0326,15,1],[0.0587,0.0024,-0.0286,15,1],[0.0454,0.0012,-0.0178,15,1],[0.1025,0.8818,-0.085,0,0.5294,13,0.4706],[0.0295,0.8377,-0.0585,0,0.6157,13,0.3843],[-0.1289,0.8807,-0.0667,0,0.5569,9,0.4431],[0.0561,0.865,-0.0911,0,0.5882,13,0.4118],[-0.0737,0.5332,-0.0142,9,0.9804,10,0.0196],[-0.0528,0.842,-0.0806,9,0.5098,0,0.4902],[-0.0933,0.8274,-0.0741,9,0.7255,0,0.2745],[-0.125,0.8232,-0.062,9,0.7098,0,0.2902],[-0.0713,0.8598,-0.0909,9,0.5137,0,0.4863],[-0.1263,0.8499,-0.0681,9,0.5765,0,0.4235],[-0.037,0.106,0.0297,10,0.6431,11,0.3569],[-0.0457,0.0034,0.1832,11,1],[-0.0905,0.0029,0.1721,11,1],[-0.1056,0.0045,0.1581,11,1],[-0.0474,0.0006,0.158,11,1],[-0.1018,0.0019,0.143,11,1],[-0.0853,0.004,-0.0162,11,1],[0.0737,0.5332,-0.0142,13,0.9804,14,0.0196],[0.0933,0.8274,-0.0741,13,0.7255,0,0.2745],[0.071,0.8336,-0.0782,13,0.6588,0,0.3412],[0.0527,0.8419,-0.0807,13,0.5098,0,0.4902],[0.0941,0.8531,-0.0855,13,0.5961,0,0.4039],[0.0369,0.106,0.0297,14,0.6431,15,0.3569],[0.0885,0.0025,0.172,15,1],[0.0459,0.0034,0.1832,15,1],[0.0356,0.0062,0.1835,15,1],[0.0759,0.0016,-0.0178,15,1],[0.0378,0.002,0.158,15,1],[0.0301,0.0061,0.1722,15,1],[0.0366,0.0031,-0.0026,15,1],[-0.0374,0.8508,-0.075,0,0.6157,9,0.3843],[-0.1022,0.8824,-0.0852,0,0.5294,9,0.4706],[-0.0562,0.8653,-0.091,0,0.5882,9,0.4118],[-0.071,0.8336,-0.0782,9,0.6588,0,0.3412],[-0.0941,0.8531,-0.0855,9,0.5961,0,0.4039],[-0.0375,0.0052,0.1835,11,1],[-0.0514,0.0031,0.1832,11,1],[-0.0563,0.0001,0.158,11,1],[-0.1066,0.0032,0.1429,11,1],[0.125,0.8232,-0.062,13,0.7098,0,0.2902],[0.0713,0.8598,-0.091,13,0.5137,0,0.4863],[0.0572,0.003,0.1832,15,1],[0.1067,0.0032,0.143,15,1],[0.0734,0,0.158,15,1],[0.0853,0.004,-0.0162,15,1],[0.0053,0.8346,-0.0311,0,0.8902,13,0.1098],[0.0059,0.8609,-0.0716,0,0.898,13,0.102],[-0.0703,0.0033,0.1832,11,1],[-0.0849,0.0002,0.143,11,1],[0.1263,0.8498,-0.0681,13,0.5765,0,0.4235],[0.1056,0.0046,0.1582,15,1],[0.0704,0.0033,0.1832,15,1],[0.04,0.0044,0.1833,15,1],[0.0849,0.0002,0.143,15,1],[-0.0131,0.4801,0.0168,9,0.7216,10,0.2784],[-0.0106,0.4953,0.0229,9,0.8157,10,0.1843],[-0.0119,0.4994,0.008,9,0.7961,10,0.2039],[-0.0318,0.7999,-0.0119,9,0.549,0,0.451],[-0.0149,0.4631,0.0017,10,0.549,9,0.451],[-0.0326,0.1006,0.0146,10,0.6431,11,0.3569],[-0.0437,0.1074,0.039,11,0.5059,10,0.4941],[-0.0311,0.0845,0.0166,11,0.6431,10,0.3569],[-0.0342,0.0155,0.1836,11,1],[-0.0366,0.0184,0.1837,11,1],[-0.029,0.009,0.1725,11,1],[-0.0332,0.0123,0.1836,11,1],[-0.04,0.0141,0.1897,11,1],[0.0131,0.4801,0.0168,13,0.7216,14,0.2784],[0.0119,0.4994,0.008,13,0.7961,14,0.2039],[0.0106,0.4953,0.0229,13,0.8157,14,0.1843],[0.0318,0.7999,-0.0119,13,0.549,0,0.451],[0.0139,0.4631,0.0015,14,0.549,13,0.451],[0.0325,0.1006,0.0146,14,0.6431,15,0.3569],[0.0436,0.1075,0.039,15,0.5059,14,0.4941],[0.0341,0.0158,0.1835,15,1],[0.031,0.0845,0.0166,15,0.6431,14,0.3569],[0.039,0.0132,0.1896,15,1],[0.0325,0.0125,0.1834,15,1],[0.0285,0.0081,0.1721,15,1],[-0.0566,0.4393,0.0594,10,0.7137,9,0.2863],[-0.0796,0.4478,0.0576,10,0.7059,9,0.2941],[-0.0439,0.4338,0.0526,10,0.7294,9,0.2706],[-0.0707,0.4194,0.0552,10,0.9686,9,0.0314],[-0.0815,0.424,0.0532,10,0.949,9,0.051],[-0.056,0.1278,0.0349,10,0.6588,11,0.3412],[-0.0653,0.1256,0.0334,10,0.6235,11,0.3765],[-0.0493,0.1107,0.0403,11,0.5647,10,0.4353],[-0.0682,0.1076,0.0369,11,0.5961,10,0.4039],[-0.0405,0.0204,0.1838,11,1],[-0.05,0.0189,0.1898,11,1],[-0.0793,0.0197,0.1838,11,1],[-0.0437,0.0178,0.1897,11,1],[-0.0468,0.0187,0.1898,11,1],[-0.071,0.0172,0.1898,11,1],[0.0885,0.4498,0.0512,14,0.6902,13,0.3059,10,0.0039],[0.0567,0.4398,0.0581,14,0.7137,13,0.2863],[0.0815,0.424,0.0532,14,0.949,13,0.051],[0.0707,0.4194,0.0552,14,0.9686,13,0.0314],[0.0445,0.4342,0.0516,14,0.7294,13,0.2706],[0.0653,0.1256,0.0334,14,0.6235,15,0.3765],[0.056,0.1278,0.0349,14,0.6588,15,0.3412],[0.0681,0.1076,0.037,15,0.5961,14,0.4039],[0.0492,0.1108,0.0403,15,0.5647,14,0.4353],[0.0794,0.0197,0.1838,15,1],[0.0511,0.0187,0.1897,15,1],[0.0372,0.0184,0.1837,15,1],[0.0713,0.017,0.1898,15,1],[0.0485,0.0186,0.1898,15,1],[0.0426,0.0171,0.1897,15,1]],"contours":[{"thigh":[[-0.0529,0.4551,-0.0334,10,0.7961,9,0.2039],[-0.0305,0.4548,0.0469,9,0.5608,10,0.4392],[-0.11,0.4585,0.0122,10,0.7412,9,0.2588],[-0.0404,0.457,0.0617,9,0.5765,10,0.4235],[-0.1153,0.6747,0.0929,9,1],[-0.0799,0.6975,0.1045,9,1],[-0.1504,0.6967,0.0409,9,1],[-0.1488,0.6907,0.015,9,1],[-0.0393,0.6916,-0.0323,9,1],[-0.1396,0.6843,-0.0084,9,1],[-0.0241,0.4741,0.059,9,0.702,10,0.298],[-0.1286,0.6734,0.0803,9,1],[-0.0176,0.6908,0.0513,9,1],[-0.011,0.6846,0.0287,9,1],[-0.0519,0.6841,0.0977,9,1],[-0.0304,0.6701,0.0781,9,1],[-0.0691,0.4592,-0.0329,10,0.7647,9,0.2353],[-0.0814,0.6727,-0.0409,9,1],[-0.1001,0.4603,-0.0159,10,0.8353,9,0.1647],[-0.0863,0.4614,-0.0269,10,0.7686,9,0.2314],[-0.1235,0.6784,-0.0256,9,1],[-0.0561,0.6686,-0.0381,9,1],[-0.0114,0.5699,0.0577,9,0.9882,10,0.0118],[-0.0123,0.6816,0.0099,9,1],[-0.0288,0.4731,-0.0156,10,0.7882,9,0.2118],[-0.0279,0.6852,-0.0225,9,1],[-0.023,0.458,0.0308,9,0.5922,10,0.4078],[-0.0879,0.4693,0.0578,9,0.5059,10,0.4941],[-0.0958,0.4699,0.0464,9,0.5098,10,0.4902],[-0.069,0.4663,0.0711,9,0.5176,10,0.4824],[-0.1374,0.6701,0.0616,9,1],[-0.0403,0.5418,0.0881,9,0.9647,10,0.0353],[-0.0419,0.5203,0.0871,9,0.8941,10,0.1059],[-0.0225,0.5536,0.0765,9,0.9804,10,0.0196],[-0.0984,0.6733,0.0996,9,1],[-0.0624,0.5522,0.0929,9,0.9686,10,0.0314],[-0.0612,0.5301,0.0901,9,0.8667,10,0.1333],[-0.058,0.4634,0.0716,9,0.549,10,0.451],[-0.0585,0.4843,0.0817,9,0.6745,10,0.3255],[-0.0599,0.5087,0.0869,9,0.7725,10,0.2275],[-0.0415,0.4774,0.0746,9,0.702,10,0.298],[-0.1075,0.46,-0.0025,10,0.8314,9,0.1686],[-0.1042,0.6749,-0.0355,9,1],[-0.0095,0.6222,0.0339,9,1],[-0.0091,0.618,0.0146,9,1],[-0.0086,0.5898,0.013,9,1],[-0.0204,0.4678,-0.0063,10,0.749,9,0.251],[-0.0149,0.4631,0.0017,10,0.549,9,0.451],[-0.0238,0.493,0.0655,9,0.8157,10,0.1843],[-0.0149,0.4927,0.0434,9,0.8,10,0.2],[-0.0168,0.4614,0.0111,9,0.6039,10,0.3961],[-0.0131,0.4801,0.0168,9,0.7216,10,0.2784],[-0.1231,0.6421,0.0761,9,0.9922,10,0.0078],[-0.1065,0.6136,0.0861,9,0.9882,10,0.0118],[-0.024,0.5791,0.0776,9,0.9882,10,0.0118],[-0.0264,0.6083,0.0794,9,1],[-0.0286,0.6396,0.0794,9,1],[-0.0472,0.6226,0.0937,9,1],[-0.041,0.5655,0.0891,9,0.9804,10,0.0196],[-0.0425,0.4995,0.0823,9,0.8196,10,0.1804],[-0.0106,0.4953,0.0229,9,0.8157,10,0.1843],[-0.0119,0.4994,0.008,9,0.7961,10,0.2039],[-0.0183,0.6822,-0.0071,9,1],[-0.0162,0.6491,-0.0029,9,1],[-0.0095,0.5459,0.0111,9,0.9922,10,0.0078],[-0.0118,0.5469,0.0554,9,0.9804,10,0.0196],[-0.1112,0.6434,0.0896,9,1],[-0.0781,0.4686,0.0662,10,0.502,9,0.498],[-0.0838,0.583,0.092,9,0.9765,10,0.0235],[-0.0081,0.5461,0.0307,9,0.9843,10,0.0157],[-0.1009,0.5854,0.0824,9,0.9529,10,0.0471],[-0.0946,0.6423,0.0969,9,1],[-0.0079,0.5678,0.0325,9,0.9882,10,0.0118],[-0.0894,0.6113,0.0942,9,0.9922,10,0.0078]],"shin":[[-0.0318,0.0777,0.0002,11,0.6471,10,0.3529],[-0.0549,0.0774,0.0634,11,0.7765,10,0.2235],[-0.0509,0.076,-0.0313,11,0.7333,10,0.2667],[-0.0238,0.493,0.0655,9,0.8157,10,0.1843],[-0.0194,0.4933,-0.0012,9,0.6471,10,0.3529],[-0.1059,0.4917,0.032,9,0.5804,10,0.4196],[-0.0884,0.4885,0.0601,9,0.6549,10,0.3451],[-0.1065,0.3698,0.0327,10,1],[-0.0651,0.0804,0.0576,11,0.8039,10,0.1961],[-0.0852,0.4805,-0.0203,10,0.5373,9,0.4627],[-0.1119,0.4086,0.0225,10,1],[-0.1119,0.4389,0.008,10,0.9176,9,0.0824],[-0.0415,0.4774,0.0746,9,0.702,10,0.298],[-0.0585,0.4843,0.0817,9,0.6745,10,0.3255],[-0.0422,0.0835,0.053,11,0.7333,10,0.2667],[-0.0311,0.0845,0.0166,11,0.6431,10,0.3569],[-0.0601,0.0786,0.0617,11,0.7961,10,0.2039],[-0.0679,0.4873,0.0765,9,0.6392,10,0.3608],[-0.0985,0.4898,0.0483,9,0.6431,10,0.3569],[-0.1084,0.4774,0.0163,10,0.6078,9,0.3922],[-0.0409,0.2845,-0.052,10,0.9804,11,0.0196],[-0.052,0.2909,-0.0581,10,0.9804,11,0.0196],[-0.0477,0.3343,-0.0595,10,0.9882,11,0.0118],[-0.0131,0.4801,0.0168,9,0.7216,10,0.2784],[-0.0178,0.3439,-0.0204,10,1],[-0.0195,0.3081,-0.0224,10,0.9922,11,0.0078],[-0.0361,0.0816,-0.0162,11,0.6745,10,0.3255],[-0.0238,0.3155,-0.0392,10,0.9922,11,0.0078],[-0.044,0.0773,-0.0279,11,0.7765,10,0.2235],[-0.0349,0.0865,0.0347,11,0.5294,10,0.4706],[-0.0661,0.2951,-0.0602,10,0.9843,11,0.0157],[-0.082,0.2971,-0.0567,10,0.9843,11,0.0157],[-0.0657,0.3412,-0.0618,10,0.9922,11,0.0078],[-0.1143,0.3731,0.0177,10,1],[-0.1153,0.3787,-0.0031,10,1],[-0.1049,0.328,0.0283,10,0.9843,11,0.0157],[-0.1132,0.3311,0.0121,10,0.9882,11,0.0118],[-0.0698,0.0825,0.0517,11,0.8118,10,0.1882],[-0.0794,0.0882,0.0058,11,0.6,10,0.4],[-0.0776,0.488,0.069,9,0.651,10,0.349],[-0.0856,0.3444,-0.0569,10,0.9922,11,0.0078],[-0.0267,0.4177,-0.0307,10,0.9804,9,0.0196],[-0.0238,0.3888,-0.0334,10,1],[-0.0354,0.398,-0.0441,10,1],[-0.0328,0.3631,-0.0471,10,1],[-0.0145,0.4859,0.0037,9,0.6706,10,0.3294],[-0.0149,0.4927,0.0434,9,0.8,10,0.2],[-0.1157,0.3367,-0.0088,10,0.9922,11,0.0078],[-0.0729,0.0766,-0.0187,11,0.8824,10,0.1176],[-0.1075,0.46,-0.0025,10,0.8314,9,0.1686],[-0.104,0.3838,-0.0379,10,1],[-0.0886,0.3862,-0.05,10,1],[-0.0992,0.3414,-0.0452,10,0.9882,11,0.0118],[-0.0939,0.2949,-0.045,10,0.9804,11,0.0196],[-0.1106,0.3385,-0.0294,10,0.9882,11,0.0118],[-0.022,0.3526,-0.0352,10,1],[-0.0345,0.325,-0.0508,10,0.9922,11,0.0078],[-0.0475,0.3743,-0.0567,10,1],[-0.1013,0.2398,-0.0075,10,0.9608,11,0.0392],[-0.1083,0.2904,-0.0108,10,0.9843,11,0.0157],[-0.0772,0.0817,-0.0074,11,0.6392,10,0.3608],[-0.1046,0.2918,-0.0282,10,0.9804,11,0.0196],[-0.0794,0.2458,-0.0488,10,0.9647,11,0.0353],[-0.1043,0.478,0.0004,10,0.6157,9,0.3843],[-0.1115,0.3812,-0.0218,10,1],[-0.1031,0.4167,-0.0283,10,1],[-0.0891,0.4199,-0.0415,10,1],[-0.0883,0.4433,-0.0344,10,0.9333,9,0.0667],[-0.0679,0.4174,-0.0489,10,1],[-0.0691,0.4791,-0.0262,10,0.5412,9,0.4588],[-0.0529,0.4789,-0.0251,10,0.5725,9,0.4275],[-0.0525,0.4325,-0.0421,10,0.9569,9,0.0431],[-0.05,0.4077,-0.0498,10,1],[-0.067,0.3824,-0.0563,10,1],[-0.0981,0.2426,-0.0238,10,0.9529,11,0.0471],[-0.0582,0.0853,-0.029,11,0.5725,10,0.4275],[-0.1001,0.4603,-0.0159,10,0.8353,9,0.1647],[-0.0681,0.4394,-0.041,10,0.9451,9,0.0549],[-0.0382,0.4526,-0.0327,10,0.9176,9,0.0824],[-0.0971,0.4789,-0.0106,10,0.5843,9,0.4157],[-0.0379,0.4258,-0.0396,10,0.9804,9,0.0196],[-0.0386,0.4773,-0.0217,10,0.7725,9,0.2275]],"heel":[[-0.037,0.106,0.0297,10,0.6431,11,0.3569],[-0.0329,0.1103,-0.0023,10,0.7373,11,0.2627],[-0.0493,0.1107,0.0403,11,0.5647,10,0.4353],[-0.0418,0.11,-0.0247,10,0.6431,11,0.3569],[-0.079,0.1073,0.0023,10,0.6471,11,0.3529],[-0.0353,0.047,0.0853,11,0.9529,10,0.0471],[-0.0941,0.0037,0.0857,11,1],[-0.0294,0.0219,0.0841,11,1],[-0.0414,0.0103,0.0827,11,1],[-0.0326,0.1006,0.0146,10,0.6431,11,0.3569],[-0.0655,0.1039,-0.0243,10,0.651,11,0.349],[-0.0508,0.0637,-0.0338,11,0.898,10,0.102],[-0.0576,0.0245,-0.0405,11,1],[-0.0491,0.1069,-0.0289,10,0.6196,11,0.3804],[-0.0497,0.0507,-0.0346,11,0.9765,10,0.0235],[-0.0437,0.1074,0.039,11,0.5059,10,0.4941],[-0.0462,0.0621,0.0772,11,0.8941,10,0.1059],[-0.0606,0.061,0.0806,11,0.9059,10,0.0941],[-0.0682,0.1076,0.0369,11,0.5961,10,0.4039],[-0.0797,0.0506,0.0833,11,1],[-0.0889,0.0451,0.0806,11,1],[-0.0347,0.0086,0.0095,11,1],[-0.0337,0.013,0.0084,11,1],[-0.0317,0.042,0.0841,11,1],[-0.0721,0.1033,-0.0174,10,0.6078,11,0.3922],[-0.0574,0.1048,-0.0286,10,0.6314,11,0.3686],[-0.1097,0.0263,0.0756,11,1],[-0.1119,0.0191,0.0743,11,1],[-0.0317,0.0292,0.0254,11,1],[-0.0302,0.0713,0.0176,11,0.9137,10,0.0863],[-0.0311,0.0845,0.0166,11,0.6431,10,0.3569],[-0.0354,0.0999,-0.0147,10,0.5569,11,0.4431],[-0.0491,0.027,-0.0357,11,1],[-0.0498,0.0162,-0.0359,11,1],[-0.042,0.0077,-0.0265,11,1],[-0.0542,0.0076,-0.0354,11,1],[-0.0454,0.0012,-0.0178,11,1],[-0.0366,0.0031,-0.0026,11,1],[-0.0471,0.0023,0.0041,11,1],[-0.0556,0.0004,-0.0061,11,1],[-0.0494,0.0086,0.0793,11,1],[-0.0299,0.0363,0.0807,11,1],[-0.0759,0.0016,-0.0178,11,1],[-0.0853,0.004,-0.0162,11,1],[-0.0684,0.0042,-0.0326,11,1],[-0.0686,0.0106,-0.036,11,1],[-0.0783,0.0309,-0.0289,11,1],[-0.0584,0.0531,-0.0368,11,0.9725,10,0.0275],[-0.1057,0.0319,0.0751,11,1],[-0.0915,0.0268,-0.0066,11,1],[-0.0918,0.0181,-0.0096,11,1],[-0.097,0.0241,0.0085,11,1],[-0.1062,0.0258,0.0498,11,1],[-0.0418,0.0646,-0.0266,11,0.9373,10,0.0627],[-0.0471,0.0388,-0.0334,11,1],[-0.0649,0.0062,0.074,11,1],[-0.1122,0.0109,0.084,11,1],[-0.0787,0.0065,-0.0286,11,1],[-0.0587,0.0024,-0.0286,11,1],[-0.0615,0.0171,-0.0393,11,1],[-0.0866,0.0143,-0.0234,11,1],[-0.0677,0.0279,-0.0385,11,1],[-0.0574,0.0607,-0.0357,11,0.9373,10,0.0627],[-0.1019,0.0262,0.0304,11,1],[-0.1017,0.0195,0.0288,11,1],[-0.097,0.0178,0.0086,11,1],[-0.0416,0.0403,-0.0264,11,1],[-0.0321,0.093,-0.0009,10,0.5647,11,0.4353],[-0.0366,0.0122,-0.01,11,1],[-0.033,0.0216,0.0076,11,1],[-0.0318,0.0647,0.0018,11,0.9294,10,0.0706],[-0.1029,0.0065,0.0853,11,1],[-0.0662,0.0006,-0.0146,11,1],[-0.0879,0.0101,-0.0189,11,1],[-0.0843,0.0101,-0.0271,11,1],[-0.0797,0.0134,-0.0307,11,1],[-0.0736,0.0199,-0.0351,11,1],[-0.0318,0.0777,0.0002,11,0.6471,10,0.3529],[-0.0352,0.0662,-0.0138,11,0.9294,10,0.0706],[-0.0727,0.0396,-0.0324,11,1],[-0.0412,0.0188,-0.0253,11,1],[-0.036,0.0242,-0.01,11,1],[-0.0361,0.0816,-0.0162,11,0.6745,10,0.3255]],"forefoot":[[-0.0544,0.0965,0.0491,11,0.5686,10,0.4314],[-0.0344,0.0198,0.0489,11,1],[-0.091,0.051,0.0486,11,0.9059,10,0.0941],[-0.0698,0.0825,0.0517,11,0.8118,10,0.1882],[-0.1153,0.0233,0.1153,11,1],[-0.1097,0.0254,0.1418,11,1],[-0.1116,0.0238,0.1417,11,1],[-0.1118,0.0268,0.1261,11,1],[-0.029,0.009,0.1725,11,1],[-0.0292,0.0127,0.1725,11,1],[-0.0332,0.0123,0.1836,11,1],[-0.027,0.0135,0.1581,11,1],[-0.0307,0.0168,0.1726,11,1],[-0.0264,0.022,0.111,11,1],[-0.0256,0.0154,0.1153,11,1],[-0.0305,0.0407,0.0572,11,1],[-0.0288,0.0183,0.1582,11,1],[-0.093,0.0209,0.1728,11,1],[-0.1026,0.0234,0.1584,11,1],[-0.0737,0.0209,0.1838,11,1],[-0.0658,0.0184,0.1898,11,1],[-0.0603,0.0187,0.1898,11,1],[-0.0529,0.0189,0.1898,11,1],[-0.0572,0.0126,0.192,11,1],[-0.1049,0.0301,0.0539,11,1],[-0.1062,0.0258,0.0498,11,1],[-0.1129,0.0237,0.0915,11,1],[-0.0912,0.0074,0.0495,11,1],[-0.0532,0.0093,0.051,11,1],[-0.0979,0.0094,0.0528,11,1],[-0.1037,0.0132,0.054,11,1],[-0.1138,0.0244,0.1258,11,1],[-0.1158,0.0216,0.1262,11,1],[-0.0311,0.0085,0.1087,11,1],[-0.0398,0.004,0.104,11,1],[-0.0411,0.014,0.0582,11,1],[-0.0335,0.005,0.1254,11,1],[-0.0303,0.0066,0.1251,11,1],[-0.03,0.0302,0.0664,11,1],[-0.0268,0.0113,0.1144,11,1],[-0.0273,0.0086,0.1255,11,1],[-0.0468,0.0187,0.1898,11,1],[-0.0405,0.0204,0.1838,11,1],[-0.0366,0.0184,0.1837,11,1],[-0.0488,0.0895,0.0537,11,0.7725,10,0.2275],[-0.0255,0.0181,0.1267,11,1],[-0.034,0.0579,0.0586,11,0.8471,10,0.1529],[-0.027,0.009,0.1583,11,1],[-0.0302,0.0066,0.1724,11,1],[-0.0341,0.0077,0.1837,11,1],[-0.0848,0.0107,0.1837,11,1],[-0.0985,0.0105,0.1723,11,1],[-0.098,0.0078,0.1722,11,1],[-0.0904,0.0218,0.1728,11,1],[-0.0793,0.0197,0.1838,11,1],[-0.1049,0.0223,0.1583,11,1],[-0.1065,0.0207,0.1581,11,1],[-0.095,0.0199,0.1728,11,1],[-0.0963,0.0185,0.1728,11,1],[-0.0768,0.0204,0.1838,11,1],[-0.0631,0.0186,0.1898,11,1],[-0.1076,0.0181,0.0571,11,1],[-0.1097,0.0263,0.0756,11,1],[-0.079,0.005,0.0617,11,1],[-0.1182,0.0063,0.0984,11,1],[-0.1119,0.0191,0.0743,11,1],[-0.0352,0.0058,0.1103,11,1],[-0.0349,0.0035,0.143,11,1],[-0.0344,0.003,0.158,11,1],[-0.0386,0.0023,0.143,11,1],[-0.031,0.0045,0.1582,11,1],[-0.031,0.0052,0.1429,11,1],[-0.0352,0.0036,0.1721,11,1],[-0.0437,0.0178,0.1897,11,1],[-0.0413,0.0162,0.1897,11,1],[-0.05,0.0189,0.1898,11,1],[-0.0342,0.0155,0.1836,11,1],[-0.0422,0.0835,0.053,11,0.7333,10,0.2667],[-0.0279,0.0207,0.1423,11,1],[-0.0254,0.0126,0.1267,11,1],[-0.026,0.0103,0.142,11,1],[-0.028,0.0071,0.1424,11,1],[-0.0285,0.0062,0.1583,11,1],[-0.0375,0.0052,0.1835,11,1],[-0.0399,0.0045,0.1834,11,1],[-0.0449,0.0069,0.1903,11,1],[-0.0851,0.0124,0.1837,11,1],[-0.0735,0.0127,0.1898,11,1],[-0.085,0.0141,0.1837,11,1],[-0.0985,0.0127,0.1724,11,1],[-0.098,0.0148,0.1725,11,1],[-0.0973,0.0168,0.1726,11,1],[-0.1085,0.0164,0.1578,11,1],[-0.1091,0.014,0.1577,11,1],[-0.113,0.0216,0.1415,11,1],[-0.1142,0.019,0.1415,11,1],[-0.115,0.0162,0.1416,11,1],[-0.1077,0.0187,0.158,11,1],[-0.0856,0.0055,0.0564,11,1],[-0.0882,0.0027,0.0905,11,1],[-0.0579,0.0011,0.126,11,1],[-0.0508,0.0032,0.1053,11,1],[-0.0479,0.0018,0.126,11,1],[-0.0382,0.0028,0.1721,11,1],[-0.0322,0.005,0.1722,11,1],[-0.0489,0.0007,0.143,11,1],[-0.0259,0.0154,0.1421,11,1],[-0.0838,0.0171,0.1838,11,1],[-0.0728,0.0159,0.1898,11,1],[-0.0828,0.0182,0.1838,11,1],[-0.0721,0.0166,0.1898,11,1],[-0.0813,0.019,0.1838,11,1],[-0.0697,0.0177,0.1897,11,1],[-0.068,0.0181,0.1898,11,1],[-0.0732,0.015,0.1898,11,1],[-0.0731,0.0115,0.1899,11,1],[-0.0721,0.0102,0.19,11,1],[-0.0605,0.0061,0.1904,11,1],[-0.0626,0.0062,0.1903,11,1],[-0.0481,0.0063,0.1904,11,1],[-0.04,0.0141,0.1897,11,1],[-0.0396,0.0119,0.1899,11,1],[-0.0398,0.0102,0.1901,11,1],[-0.0332,0.0096,0.1837,11,1],[-0.0959,0.0049,0.1721,11,1],[-0.0923,0.0034,0.1721,11,1],[-0.0795,0.0049,0.1834,11,1],[-0.082,0.0063,0.1835,11,1],[-0.0684,0.0074,0.1902,11,1],[-0.114,0.0095,0.1423,11,1],[-0.1113,0.0054,0.1427,11,1],[-0.1151,0.0131,0.1419,11,1],[-0.1066,0.0032,0.1429,11,1],[-0.1169,0.0187,0.1265,11,1],[-0.1164,0.0179,0.1089,11,1],[-0.0941,0.0037,0.0857,11,1],[-0.1158,0.0169,0.0948,11,1],[-0.0457,0.0034,0.1832,11,1],[-0.0356,0.0064,0.1836,11,1],[-0.0416,0.0081,0.1902,11,1],[-0.0378,0.002,0.158,11,1],[-0.0585,0.0001,0.143,11,1],[-0.0809,0.0001,0.158,11,1],[-0.0768,0,0.143,11,1],[-0.0734,0,0.158,11,1],[-0.0845,0.0157,0.1837,11,1],[-0.071,0.0172,0.1898,11,1],[-0.0735,0.0139,0.1898,11,1],[-0.0703,0.0033,0.1832,11,1],[-0.0515,0.006,0.1904,11,1],[-0.0548,0.006,0.1904,11,1],[-0.0428,0.0075,0.1903,11,1],[-0.0406,0.009,0.1902,11,1],[-0.1086,0.008,0.158,11,1],[-0.0838,0.0086,0.1836,11,1],[-0.0703,0.0085,0.1901,11,1],[-0.1171,0.0154,0.1262,11,1],[-0.1157,0.0216,0.1122,11,1],[-0.0962,0.001,0.143,11,1],[-0.0905,0.0004,0.143,11,1],[-0.1018,0.0019,0.143,11,1],[-0.0849,0.0002,0.143,11,1],[-0.0862,0.0004,0.158,11,1],[-0.0474,0.0006,0.158,11,1],[-0.054,0.0011,0.172,11,1],[-0.0563,0.0001,0.158,11,1],[-0.0679,0,0.143,11,1],[-0.0651,0,0.158,11,1],[-0.0686,0.001,0.172,11,1],[-0.0616,0.001,0.172,11,1],[-0.0579,0.006,0.1904,11,1],[-0.0647,0.0065,0.1903,11,1],[-0.0665,0.0068,0.1903,11,1],[-0.0674,0.007,0.1903,11,1],[-0.0768,0.0042,0.1833,11,1],[-0.1093,0.0113,0.1578,11,1],[-0.1043,0.0026,0.143,11,1],[-0.1012,0.0028,0.158,11,1],[-0.1056,0.0045,0.1581,11,1],[-0.0915,0.0009,0.158,11,1],[-0.0464,0.0015,0.172,11,1],[-0.075,0.0011,0.172,11,1],[-0.057,0.003,0.1832,11,1],[-0.0783,0.0046,0.1833,11,1],[-0.0905,0.0029,0.1721,11,1],[-0.0885,0.0025,0.172,11,1],[-0.0736,0.0036,0.1832,11,1],[-0.0841,0.0018,0.172,11,1],[-0.0991,0.0022,0.158,11,1],[-0.0966,0.0017,0.158,11,1],[-0.0795,0.0013,0.172,11,1],[-0.0514,0.0031,0.1832,11,1],[-0.067,0.0031,0.1832,11,1],[-0.0622,0.003,0.1832,11,1]]},{"thigh":[[0.0529,0.4551,-0.0334,14,0.7961,13,0.2039],[0.11,0.4585,0.0122,14,0.7412,13,0.2588],[0.0312,0.4551,0.0465,13,0.5608,14,0.4392],[0.1001,0.4603,-0.0159,14,0.8353,13,0.1647],[0.1488,0.6907,0.015,13,1],[0.1504,0.6967,0.0409,13,1],[0.0164,0.4613,0.0112,13,0.6039,14,0.3961],[0.0139,0.4631,0.0015,14,0.549,13,0.451],[0.0415,0.4774,0.0746,13,0.702,14,0.298],[0.058,0.4635,0.0714,13,0.549,14,0.451],[0.0585,0.4843,0.0817,13,0.6745,14,0.3255],[0.1153,0.6747,0.0929,13,1],[0.1286,0.6734,0.0803,13,1],[0.0799,0.6975,0.1045,13,1],[0.1374,0.6701,0.0616,13,1],[0.1075,0.46,-0.0025,14,0.8314,13,0.1686],[0.1396,0.6843,-0.0084,13,1],[0.0393,0.6916,-0.0323,13,1],[0.0288,0.4731,-0.0156,14,0.7882,13,0.2118],[0.0279,0.6852,-0.0225,13,1],[0.0519,0.6841,0.0977,13,1],[0.0226,0.5536,0.0764,13,0.9804,14,0.0196],[0.0411,0.5655,0.089,13,0.9804,14,0.0196],[0.0149,0.4927,0.0434,13,0.8,14,0.2],[0.0176,0.6908,0.0513,13,1],[0.011,0.6846,0.0287,13,1],[0.0114,0.5699,0.0577,13,0.9882,14,0.0118],[0.0304,0.6701,0.0781,13,1],[0.0264,0.6083,0.0794,13,1],[0.0412,0.4575,0.0606,13,0.5765,14,0.4235],[0.0955,0.4699,0.0462,13,0.5098,14,0.4902],[0.0874,0.4693,0.0573,13,0.5059,14,0.4941],[0.0778,0.4687,0.0658,14,0.502,13,0.498],[0.1235,0.6784,-0.0256,13,1],[0.0863,0.4614,-0.0269,14,0.7686,13,0.2314],[0.0691,0.4592,-0.0329,14,0.7647,13,0.2353],[0.0814,0.6727,-0.0409,13,1],[0.0561,0.6686,-0.0381,13,1],[0.0199,0.4678,-0.0066,14,0.749,13,0.251],[0.0123,0.6816,0.0099,13,1],[0.0095,0.6222,0.0339,13,1],[0.0238,0.493,0.0655,13,0.8157,14,0.1843],[0.0419,0.5203,0.0871,13,0.8941,14,0.1059],[0.0247,0.4743,0.0587,13,0.702,14,0.298],[0.0286,0.6396,0.0794,13,1],[0.0241,0.5791,0.0776,13,0.9882,14,0.0118],[0.0403,0.5418,0.0881,13,0.9647,14,0.0353],[0.1231,0.6421,0.0761,13,0.9922,14,0.0078],[0.0686,0.4667,0.0701,13,0.5176,14,0.4824],[0.1065,0.6136,0.0861,13,0.9882,14,0.0118],[0.1042,0.6749,-0.0355,13,1],[0.0091,0.618,0.0146,13,1],[0.0086,0.5898,0.013,13,1],[0.0106,0.4953,0.0229,13,0.8157,14,0.1843],[0.0183,0.6822,-0.0071,13,1],[0.0083,0.5656,0.0122,13,1],[0.0984,0.6733,0.0996,13,1],[0.0425,0.4995,0.0823,13,0.8196,14,0.1804],[0.0118,0.5469,0.0554,13,0.9804,14,0.0196],[0.0233,0.458,0.0307,13,0.5922,14,0.4078],[0.0472,0.6226,0.0937,13,1],[0.0623,0.5522,0.0928,13,0.9686,14,0.0314],[0.0612,0.5301,0.0901,13,0.8667,14,0.1333],[0.0837,0.583,0.0919,13,0.9765,14,0.0235],[0.0599,0.5087,0.0869,13,0.7725,14,0.2275],[0.1008,0.5855,0.0822,13,0.9529,14,0.0471],[0.1112,0.6434,0.0896,13,1],[0.0091,0.5458,0.011,13,0.9922,14,0.0078],[0.0081,0.5461,0.0307,13,0.9843,14,0.0157],[0.0946,0.6423,0.0969,13,1],[0.0079,0.5678,0.0325,13,0.9882,14,0.0118],[0.0893,0.6113,0.0942,13,0.9922,14,0.0078]],"shin":[[0.0415,0.4774,0.0746,13,0.702,14,0.298],[0.0585,0.4843,0.0817,13,0.6745,14,0.3255],[0.0238,0.493,0.0655,13,0.8157,14,0.1843],[0.0551,0.0775,0.0633,15,0.7765,14,0.2235],[0.0423,0.0836,0.0528,15,0.7333,14,0.2667],[0.0661,0.2951,-0.0602,14,0.9843,15,0.0157],[0.0509,0.076,-0.0313,15,0.7333,14,0.2667],[0.052,0.2909,-0.0581,14,0.9804,15,0.0196],[0.0729,0.0766,-0.0187,15,0.8824,14,0.1176],[0.1119,0.4086,0.0225,14,1],[0.0985,0.4898,0.0483,13,0.6431,14,0.3569],[0.1065,0.3698,0.0327,14,1],[0.0884,0.4885,0.0601,13,0.6549,14,0.3451],[0.0409,0.2845,-0.052,14,0.9804,15,0.0196],[0.0195,0.3081,-0.0224,14,0.9922,15,0.0078],[0.0238,0.3155,-0.0392,14,0.9922,15,0.0078],[0.0361,0.0816,-0.0162,15,0.6745,14,0.3255],[0.0149,0.4927,0.0434,13,0.8,14,0.2],[0.0194,0.4933,-0.0012,13,0.6471,14,0.3529],[0.044,0.0773,-0.0279,15,0.7765,14,0.2235],[0.1046,0.2918,-0.0282,14,0.9804,15,0.0196],[0.0939,0.2949,-0.045,14,0.9804,15,0.0196],[0.1157,0.3367,-0.0088,14,0.9922,15,0.0078],[0.1083,0.2904,-0.0108,14,0.9843,15,0.0157],[0.1059,0.4917,0.032,13,0.5804,14,0.4196],[0.1119,0.4389,0.008,14,0.9176,13,0.0824],[0.0852,0.4805,-0.0203,14,0.5373,13,0.4627],[0.0653,0.0803,0.0577,15,0.8039,14,0.1961],[0.0776,0.488,0.069,13,0.651,14,0.349],[0.0386,0.4773,-0.0217,14,0.7725,13,0.2275],[0.0529,0.4789,-0.0251,14,0.5725,13,0.4275],[0.0477,0.3343,-0.0595,14,0.9882,15,0.0118],[0.0657,0.3412,-0.0618,14,0.9922,15,0.0078],[0.0267,0.4177,-0.0307,14,0.9804,13,0.0196],[0.0354,0.398,-0.0441,14,1],[0.0238,0.3888,-0.0334,14,1],[0.0379,0.4258,-0.0396,14,0.9804,13,0.0196],[0.0143,0.4859,0.0036,13,0.6706,14,0.3294],[0.022,0.3526,-0.0352,14,1],[0.0139,0.4631,0.0015,14,0.549,13,0.451],[0.0178,0.3439,-0.0204,14,1],[0.031,0.0845,0.0166,15,0.6431,14,0.3569],[0.0318,0.0777,0.0002,15,0.6471,14,0.3529],[0.0348,0.0865,0.0346,15,0.5294,14,0.4706],[0.0796,0.2458,-0.0487,14,0.9647,15,0.0353],[0.0992,0.3414,-0.0452,14,0.9882,15,0.0118],[0.0856,0.3444,-0.0569,14,0.9922,15,0.0078],[0.104,0.3838,-0.0379,14,1],[0.0982,0.2426,-0.0237,14,0.9529,15,0.0471],[0.0772,0.0817,-0.0074,15,0.6392,14,0.3608],[0.0886,0.3862,-0.05,14,1],[0.0891,0.4199,-0.0415,14,1],[0.1132,0.3311,0.0121,14,0.9882,15,0.0118],[0.0793,0.0882,0.0058,15,0.6,14,0.4],[0.1143,0.3731,0.0177,14,1],[0.1013,0.2398,-0.0073,14,0.9608,15,0.0392],[0.1084,0.4774,0.0163,14,0.6078,13,0.3922],[0.0699,0.0825,0.0519,15,0.8118,14,0.1882],[0.0679,0.4873,0.0765,13,0.6392,14,0.3608],[0.0382,0.4526,-0.0327,14,0.9176,13,0.0824],[0.0475,0.3743,-0.0567,14,1],[0.0345,0.325,-0.0508,14,0.9922,15,0.0078],[0.0131,0.4801,0.0168,13,0.7216,14,0.2784],[0.0582,0.0853,-0.029,15,0.5725,14,0.4275],[0.082,0.2971,-0.0567,14,0.9843,15,0.0157],[0.1031,0.4167,-0.0283,14,1],[0.0883,0.4433,-0.0344,14,0.9333,13,0.0667],[0.1001,0.4603,-0.0159,14,0.8353,13,0.1647],[0.1115,0.3812,-0.0218,14,1],[0.1153,0.3787,-0.0031,14,1],[0.1106,0.3385,-0.0294,14,0.9882,15,0.0118],[0.1049,0.328,0.0283,14,0.9843,15,0.0157],[0.0603,0.0786,0.0616,15,0.7961,14,0.2039],[0.0679,0.4174,-0.0489,14,1],[0.05,0.4077,-0.0498,14,1],[0.0328,0.3631,-0.0471,14,1],[0.1043,0.478,0.0004,14,0.6157,13,0.3843],[0.0971,0.4789,-0.0106,14,0.5843,13,0.4157],[0.067,0.3824,-0.0563,14,1],[0.0691,0.4791,-0.0262,14,0.5412,13,0.4588],[0.0525,0.4325,-0.0421,14,0.9569,13,0.0431],[0.1075,0.46,-0.0025,14,0.8314,13,0.1686],[0.0681,0.4394,-0.041,14,0.9451,13,0.0549]],"heel":[[0.0294,0.0225,0.0837,15,1],[0.1119,0.0113,0.0842,15,1],[0.0365,0.0476,0.0853,15,0.9529,14,0.0471],[0.1057,0.0315,0.075,15,1],[0.0896,0.045,0.0806,15,1],[0.0491,0.1069,-0.0289,14,0.6196,15,0.3804],[0.0418,0.11,-0.0247,14,0.6431,15,0.3569],[0.0574,0.1048,-0.0286,14,0.6314,15,0.3686],[0.0584,0.0531,-0.0368,15,0.9725,14,0.0275],[0.0576,0.0245,-0.0405,15,1],[0.0655,0.1039,-0.0243,14,0.651,15,0.349],[0.079,0.1073,0.0023,14,0.6471,15,0.3529],[0.0721,0.1033,-0.0174,14,0.6078,15,0.3922],[0.0492,0.1108,0.0403,15,0.5647,14,0.4353],[0.0508,0.0637,-0.0338,15,0.898,14,0.102],[0.0574,0.0607,-0.0357,15,0.9373,14,0.0627],[0.0677,0.0279,-0.0385,15,1],[0.0783,0.0309,-0.0289,15,1],[0.0866,0.0143,-0.0234,15,1],[0.08,0.0506,0.0831,15,1],[0.0619,0.0606,0.0811,15,0.9059,14,0.0941],[0.0471,0.0621,0.0772,15,0.8941,14,0.1059],[0.0436,0.1075,0.039,15,0.5059,14,0.4941],[0.0369,0.106,0.0297,14,0.6431,15,0.3569],[0.0329,0.1103,-0.0023,14,0.7373,15,0.2627],[0.031,0.0845,0.0166,15,0.6431,14,0.3569],[0.0325,0.1006,0.0146,14,0.6431,15,0.3569],[0.0542,0.0076,-0.0354,15,1],[0.0686,0.0106,-0.036,15,1],[0.0684,0.0042,-0.0326,15,1],[0.0471,0.0388,-0.0334,15,1],[0.0491,0.027,-0.0357,15,1],[0.042,0.0077,-0.0265,15,1],[0.0454,0.0012,-0.0178,15,1],[0.0337,0.013,0.0084,15,1],[0.033,0.0216,0.0076,15,1],[0.0366,0.0122,-0.01,15,1],[0.0347,0.0086,0.0095,15,1],[0.0317,0.0291,0.0254,15,1],[0.1077,0.0182,0.0572,15,1],[0.1116,0.0191,0.0742,15,1],[0.097,0.0178,0.0087,15,1],[0.0681,0.1076,0.037,15,0.5961,14,0.4039],[0.1096,0.0258,0.0755,15,1],[0.1063,0.0259,0.0497,15,1],[0.1021,0.0263,0.0304,15,1],[0.0971,0.0241,0.0086,15,1],[0.0497,0.0507,-0.0346,15,0.9765,14,0.0235],[0.0615,0.0171,-0.0393,15,1],[0.0843,0.0101,-0.0271,15,1],[0.0727,0.0396,-0.0324,15,1],[0.0418,0.0646,-0.0266,15,0.9373,14,0.0627],[0.0304,0.037,0.0805,15,1],[0.0354,0.0999,-0.0147,14,0.5569,15,0.4431],[0.0318,0.0777,0.0002,15,0.6471,14,0.3529],[0.0321,0.093,-0.0008,14,0.5647,15,0.4353],[0.0498,0.0162,-0.0359,15,1],[0.0759,0.0016,-0.0178,15,1],[0.0853,0.004,-0.0162,15,1],[0.0301,0.0713,0.0176,15,0.9137,14,0.0863],[0.0318,0.0647,0.0018,15,0.9294,14,0.0706],[0.036,0.0242,-0.01,15,1],[0.1018,0.0195,0.0289,15,1],[0.0918,0.0181,-0.0096,15,1],[0.0787,0.0065,-0.0286,15,1],[0.0736,0.0199,-0.0351,15,1],[0.0326,0.0428,0.0838,15,1],[0.0352,0.0662,-0.0138,15,0.9294,14,0.0706],[0.0361,0.0816,-0.0162,15,0.6745,14,0.3255],[0.0412,0.0188,-0.0253,15,1],[0.0416,0.0403,-0.0264,15,1],[0.0587,0.0024,-0.0286,15,1],[0.1029,0.0066,0.0832,15,1],[0.0414,0.0104,0.0828,15,1],[0.0496,0.0086,0.0793,15,1],[0.0915,0.0268,-0.0066,15,1],[0.0879,0.0101,-0.0189,15,1],[0.0797,0.0134,-0.0307,15,1],[0.0366,0.0031,-0.0026,15,1],[0.0556,0.0004,-0.0061,15,1],[0.0651,0.0063,0.074,15,1],[0.0662,0.0006,-0.0146,15,1],[0.0471,0.0023,0.0041,15,1],[0.0791,0.005,0.0618,15,1]],"forefoot":[[0.0543,0.0967,0.0489,15,0.5686,14,0.4314],[0.0909,0.051,0.0486,15,0.9059,14,0.0941],[0.0344,0.0198,0.0489,15,1],[0.0699,0.0825,0.0519,15,0.8118,14,0.1882],[0.1157,0.0225,0.112,15,1],[0.1049,0.0302,0.0535,15,1],[0.0341,0.0158,0.1835,15,1],[0.0372,0.0184,0.1837,15,1],[0.0929,0.021,0.1727,15,1],[0.1026,0.0235,0.158,15,1],[0.11,0.0254,0.1415,15,1],[0.0415,0.0201,0.1837,15,1],[0.1146,0.0244,0.1261,15,1],[0.0913,0.0074,0.0494,15,1],[0.0426,0.0171,0.1897,15,1],[0.0423,0.0836,0.0528,15,0.7333,14,0.2667],[0.0307,0.0166,0.1723,15,1],[0.0305,0.0408,0.057,15,1],[0.0342,0.0579,0.0585,15,0.8471,14,0.1529],[0.0325,0.0125,0.1834,15,1],[0.0287,0.0125,0.1721,15,1],[0.0285,0.0081,0.1721,15,1],[0.0904,0.0219,0.1728,15,1],[0.0794,0.0197,0.1838,15,1],[0.1166,0.0214,0.1263,15,1],[0.1124,0.0269,0.126,15,1],[0.1121,0.0235,0.1416,15,1],[0.0356,0.0056,0.1098,15,1],[0.0333,0.005,0.1253,15,1],[0.0299,0.0069,0.1252,15,1],[0.0274,0.026,0.1148,15,1],[0.0279,0.0249,0.1268,15,1],[0.0266,0.0204,0.1109,15,1],[0.03,0.0305,0.0661,15,1],[0.0265,0.0139,0.1146,15,1],[0.0263,0.0162,0.1418,15,1],[0.0455,0.0181,0.1898,15,1],[0.0571,0.0126,0.192,15,1],[0.0403,0.0154,0.1897,15,1],[0.0488,0.0897,0.0535,15,0.7725,14,0.2275],[0.0291,0.0186,0.1579,15,1],[0.0644,0.0186,0.1898,15,1],[0.0704,0.0213,0.1838,15,1],[0.1138,0.021,0.1419,15,1],[0.1064,0.0206,0.1581,15,1],[0.1047,0.0223,0.158,15,1],[0.1151,0.0183,0.1422,15,1],[0.094,0.0038,0.0868,15,1],[0.1159,0.007,0.0983,15,1],[0.0962,0.001,0.143,15,1],[0.0883,0.0027,0.0904,15,1],[0.1179,0.0183,0.1264,15,1],[0.0316,0.0086,0.1084,15,1],[0.0533,0.0093,0.051,15,1],[0.0411,0.014,0.0583,15,1],[0.0281,0.0073,0.142,15,1],[0.0274,0.0093,0.126,15,1],[0.0286,0.0059,0.158,15,1],[0.0278,0.0108,0.1137,15,1],[0.0325,0.0091,0.1835,15,1],[0.0261,0.0188,0.1264,15,1],[0.0267,0.0084,0.1577,15,1],[0.031,0.0052,0.1425,15,1],[0.0464,0.0015,0.172,15,1],[0.0378,0.002,0.158,15,1],[0.0474,0.0006,0.158,15,1],[0.0485,0.0186,0.1898,15,1],[0.0511,0.0187,0.1897,15,1],[0.039,0.0132,0.1896,15,1],[0.0847,0.0109,0.1838,15,1],[0.0728,0.0111,0.1901,15,1],[0.0837,0.0088,0.1838,15,1],[0.0973,0.0081,0.1725,15,1],[0.0979,0.0108,0.1727,15,1],[0.0602,0.006,0.1904,15,1],[0.0623,0.0062,0.1904,15,1],[0.0704,0.0033,0.1832,15,1],[0.051,0.006,0.1904,15,1],[0.0474,0.0063,0.1903,15,1],[0.0946,0.02,0.1727,15,1],[0.0979,0.013,0.1727,15,1],[0.1087,0.0138,0.1584,15,1],[0.1076,0.0185,0.1583,15,1],[0.0667,0.0183,0.1898,15,1],[0.0735,0.0135,0.1899,15,1],[0.0721,0.0164,0.1898,15,1],[0.0713,0.017,0.1898,15,1],[0.0701,0.0175,0.1898,15,1],[0.0826,0.0183,0.1838,15,1],[0.1086,0.0112,0.1585,15,1],[0.1072,0.0051,0.1033,15,1],[0.1168,0.0193,0.1109,15,1],[0.098,0.0094,0.0528,15,1],[0.1039,0.0132,0.0541,15,1],[0.1063,0.0259,0.0497,15,1],[0.1018,0.0019,0.143,15,1],[0.0967,0.0017,0.158,15,1],[0.1012,0.0028,0.158,15,1],[0.1067,0.0032,0.143,15,1],[0.1056,0.0046,0.1582,15,1],[0.0339,0.0072,0.1836,15,1],[0.0397,0.009,0.19,15,1],[0.0345,0.003,0.158,15,1],[0.0349,0.0034,0.1429,15,1],[0.0386,0.0023,0.143,15,1],[0.0263,0.011,0.1418,15,1],[0.0269,0.0137,0.1576,15,1],[0.0382,0.0028,0.172,15,1],[0.0388,0.0107,0.1898,15,1],[0.0442,0.0069,0.1903,15,1],[0.04,0.0044,0.1833,15,1],[0.0425,0.0075,0.1902,15,1],[0.0376,0.0051,0.1834,15,1],[0.1084,0.0161,0.1584,15,1],[0.0969,0.0169,0.1728,15,1],[0.0686,0.0179,0.1898,15,1],[0.074,0.0209,0.1838,15,1],[0.0534,0.0188,0.1897,15,1],[0.0618,0.0187,0.1898,15,1],[0.0588,0.0188,0.1898,15,1],[0.0728,0.0155,0.1898,15,1],[0.0734,0.0124,0.19,15,1],[0.0812,0.0191,0.1838,15,1],[0.096,0.0186,0.1728,15,1],[0.0841,0.0018,0.172,15,1],[0.0885,0.0025,0.172,15,1],[0.0956,0.0051,0.1722,15,1],[0.0818,0.0065,0.1836,15,1],[0.1171,0.0143,0.111,15,1],[0.108,0.0081,0.1585,15,1],[0.1113,0.0054,0.1428,15,1],[0.1138,0.009,0.1426,15,1],[0.1155,0.0154,0.1424,15,1],[0.1166,0.0105,0.1264,15,1],[0.1116,0.0191,0.0742,15,1],[0.1077,0.0182,0.0572,15,1],[0.1044,0.0026,0.143,15,1],[0.0395,0.0042,0.1039,15,1],[0.0791,0.005,0.0618,15,1],[0.0508,0.0031,0.1051,15,1],[0.0579,0.0011,0.126,15,1],[0.0857,0.0055,0.0562,15,1],[0.0356,0.0062,0.1835,15,1],[0.0323,0.0049,0.1721,15,1],[0.0301,0.0061,0.1722,15,1],[0.0311,0.0044,0.1581,15,1],[0.0262,0.0133,0.1262,15,1],[0.0459,0.0034,0.1832,15,1],[0.0516,0.003,0.1832,15,1],[0.0541,0.0011,0.172,15,1],[0.0563,0.0001,0.158,15,1],[0.0353,0.0036,0.1721,15,1],[0.0716,0.0096,0.1902,15,1],[0.0674,0.0071,0.1903,15,1],[0.0683,0.0074,0.1903,15,1],[0.0976,0.015,0.1727,15,1],[0.0848,0.0142,0.1837,15,1],[0.077,0.0203,0.1838,15,1],[0.056,0.0188,0.1897,15,1],[0.0844,0.0157,0.1837,15,1],[0.085,0.0127,0.1838,15,1],[0.0849,0.0002,0.143,15,1],[0.0809,0.0001,0.158,15,1],[0.0768,0,0.143,15,1],[0.0915,0.0009,0.158,15,1],[0.0737,0.0036,0.1832,15,1],[0.0769,0.0042,0.1833,15,1],[0.0796,0.0051,0.1834,15,1],[0.118,0.0148,0.1265,15,1],[0.1151,0.0154,0.0951,15,1],[0.0991,0.0022,0.158,15,1],[0.0585,0.0001,0.143,15,1],[0.0411,0.0082,0.1902,15,1],[0.0671,0.0031,0.1832,15,1],[0.0624,0.003,0.1832,15,1],[0.0751,0.0011,0.172,15,1],[0.0543,0.006,0.1904,15,1],[0.0572,0.003,0.1832,15,1],[0.0686,0.001,0.172,15,1],[0.0699,0.0082,0.1902,15,1],[0.0643,0.0064,0.1904,15,1],[0.0836,0.0171,0.1838,15,1],[0.0733,0.0145,0.1898,15,1],[0.0862,0.0004,0.158,15,1],[0.0923,0.0035,0.1721,15,1],[0.1152,0.0124,0.1426,15,1],[0.0489,0.0007,0.143,15,1],[0.0679,0,0.143,15,1],[0.0574,0.006,0.1904,15,1],[0.0616,0.001,0.172,15,1],[0.0734,0,0.158,15,1],[0.0662,0.0068,0.1903,15,1],[0.0795,0.0013,0.172,15,1],[0.0905,0.0004,0.143,15,1],[0.0905,0.003,0.1721,15,1],[0.0783,0.0046,0.1834,15,1],[0.0478,0.0018,0.1259,15,1],[0.0651,0,0.158,15,1]]}]}"#;

const LEGS_GLB_ZIP_B64: &str = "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";
