//! HandRef M1 core hand engine: GLB loading + Loop subdivision, 25-joint / 23-DOF anatomical
//! skeleton, Thenar auxiliary bone, 3 body styles (Realistic + boniness morph, Doll BJD via SDF +
//! Surface Nets, Planar block hand with 4-region vertex colors), 16 hand presets, single/pair &
//! custom world placement, and 6 anatomical camera view presets.

use std::collections::HashMap;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use serde_json::Value;
use thiserror::Error;

use super::types::{
    HAND_ANGLE_COUNT, HAND_JOINT_COUNT, HandRefCamera, HandSide, HandStyle, HandsMode,
    MeshMaterialKind, RenderMesh,
};

// ───────────────────────────── Errors ─────────────────────────────

/// Errors produced by HandRef asset loading and hand operations.
#[derive(Debug, Error)]
pub enum HandRefError {
    #[error("invalid GLB binary: {0}")]
    InvalidGlb(String),
    #[error("missing required GLB data: {0}")]
    MissingData(String),
    #[error("skeleton mismatch: {0}")]
    SkeletonMismatch(String),
    #[error("unknown preset: {0}")]
    UnknownPreset(String),
}

// ───────────────────────────── Skeleton ─────────────────────────────

/// Five anatomical fingers in canonical WebXR / HandRef order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Finger {
    Thumb,
    Index,
    Middle,
    Ring,
    Pinky,
}

impl Finger {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Thumb => "thumb",
            Self::Index => "index",
            Self::Middle => "middle",
            Self::Ring => "ring",
            Self::Pinky => "pinky",
        }
    }

    pub const fn name_zh(self) -> &'static str {
        match self {
            Self::Thumb => "拇指",
            Self::Index => "食指",
            Self::Middle => "中指",
            Self::Ring => "无名指",
            Self::Pinky => "小指",
        }
    }

    pub const fn name_en(self) -> &'static str {
        match self {
            Self::Thumb => "Thumb",
            Self::Index => "Index",
            Self::Middle => "Middle",
            Self::Ring => "Ring",
            Self::Pinky => "Pinky",
        }
    }

    pub const fn chain(self) -> &'static [usize] {
        match self {
            Self::Thumb => &[1, 2, 3, 4],
            Self::Index => &[5, 6, 7, 8, 9],
            Self::Middle => &[10, 11, 12, 13, 14],
            Self::Ring => &[15, 16, 17, 18, 19],
            Self::Pinky => &[20, 21, 22, 23, 24],
        }
    }
}

pub const FINGERS: [Finger; 5] = [
    Finger::Thumb,
    Finger::Index,
    Finger::Middle,
    Finger::Ring,
    Finger::Pinky,
];

pub const LONG_FINGERS: [Finger; 4] = [Finger::Index, Finger::Middle, Finger::Ring, Finger::Pinky];

/// Canonical 25 WebXR hand joint names. Parents always precede children.
pub const JOINTS: [&str; HAND_JOINT_COUNT] = [
    "wrist",
    "thumb-metacarpal",
    "thumb-phalanx-proximal",
    "thumb-phalanx-distal",
    "thumb-tip",
    "index-finger-metacarpal",
    "index-finger-phalanx-proximal",
    "index-finger-phalanx-intermediate",
    "index-finger-phalanx-distal",
    "index-finger-tip",
    "middle-finger-metacarpal",
    "middle-finger-phalanx-proximal",
    "middle-finger-phalanx-intermediate",
    "middle-finger-phalanx-distal",
    "middle-finger-tip",
    "ring-finger-metacarpal",
    "ring-finger-phalanx-proximal",
    "ring-finger-phalanx-intermediate",
    "ring-finger-phalanx-distal",
    "ring-finger-tip",
    "pinky-finger-metacarpal",
    "pinky-finger-phalanx-proximal",
    "pinky-finger-phalanx-intermediate",
    "pinky-finger-phalanx-distal",
    "pinky-finger-tip",
];

pub const WRIST: usize = 0;
pub const THUMB_METACARPAL: usize = 1;
pub const THUMB_MCP: usize = 2;
/// 26th auxiliary bone driving the thenar eminence on the realistic skin mesh.
pub const THENAR_JOINT_INDEX: usize = HAND_JOINT_COUNT;

/// Parent joint index per joint (-1 for wrist).
pub const PARENT: [i8; HAND_JOINT_COUNT] = [
    -1, // 0 wrist
    0, 1, 2, 3, // 1..4 thumb
    0, 5, 6, 7, 8, // 5..9 index
    0, 10, 11, 12, 13, // 10..14 middle
    0, 15, 16, 17, 18, // 15..19 ring
    0, 20, 21, 22, 23, // 20..24 pinky
];

/// First child joint index per joint (-1 for fingertips).
pub const CHILD: [i8; HAND_JOINT_COUNT] = [
    1, // 0 wrist -> thumb-metacarpal (matches PARENT.indexOf(i))
    2, 3, 4, -1, // thumb
    6, 7, 8, 9, -1, // index
    11, 12, 13, 14, -1, // middle
    16, 17, 18, 19, -1, // ring
    21, 22, 23, 24, -1, // pinky
];

/// MediaPipe 21 landmark indices mapped to canonical 25-joint indices.
pub const LANDMARK_COUNT: usize = 21;
pub const LANDMARK_JOINTS: [usize; LANDMARK_COUNT] = [
    0, // 0 wrist
    1, 2, 3, 4, // 1..4 thumb
    6, 7, 8, 9, // 5..8 index MCP..TIP
    11, 12, 13, 14, // 9..12 middle MCP..TIP
    16, 17, 18, 19, // 13..16 ring MCP..TIP
    21, 22, 23, 24, // 17..20 pinky MCP..TIP
];

/// Parent landmark index in MediaPipe 21-landmark topology (-1 for wrist).
pub const LANDMARK_PARENT: [i8; LANDMARK_COUNT] = [
    -1, 0, 1, 2, 3, 0, 5, 6, 7, 0, 9, 10, 11, 0, 13, 14, 15, 0, 17, 18, 19,
];

pub const PALM_LANDMARK_WRIST: usize = 0;
pub const PALM_LANDMARK_INDEX: usize = 5;
pub const PALM_LANDMARK_MIDDLE: usize = 9;
pub const RIGID_PALM_LANDMARKS: [usize; 4] = [0, 1, 5, 9];

/// Hand visual center lies at `lerp(wrist, middle_mcp, CENTER_RATIO)`.
pub const CENTER_JOINTS: [usize; 2] = [WRIST, LANDMARK_JOINTS[PALM_LANDMARK_MIDDLE]];
pub const CENTER_RATIO: f32 = 0.75;

/// Look up canonical joint index by WebXR name.
pub fn joint_index(name: &str) -> Option<usize> {
    JOINTS.iter().position(|&n| n == name)
}

// ───────────────────────────── Anatomy & 23 DOFs ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DofKind {
    Hinge,
    Saddle,
    Opposition,
}

impl DofKind {
    pub const fn size(self) -> usize {
        match self {
            Self::Hinge => 1,
            Self::Saddle => 2,
            Self::Opposition => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointDof {
    pub joint: usize,
    pub kind: DofKind,
    pub offset: usize,
}

/// Ordered list of articulated joints and their offsets into the 23-element angle vector.
pub const JOINT_DOFS: [JointDof; 17] = [
    JointDof {
        joint: 1,
        kind: DofKind::Opposition,
        offset: 0,
    },
    JointDof {
        joint: 2,
        kind: DofKind::Hinge,
        offset: 3,
    },
    JointDof {
        joint: 3,
        kind: DofKind::Hinge,
        offset: 4,
    },
    JointDof {
        joint: 6,
        kind: DofKind::Saddle,
        offset: 5,
    },
    JointDof {
        joint: 7,
        kind: DofKind::Hinge,
        offset: 7,
    },
    JointDof {
        joint: 8,
        kind: DofKind::Hinge,
        offset: 8,
    },
    JointDof {
        joint: 11,
        kind: DofKind::Saddle,
        offset: 9,
    },
    JointDof {
        joint: 12,
        kind: DofKind::Hinge,
        offset: 11,
    },
    JointDof {
        joint: 13,
        kind: DofKind::Hinge,
        offset: 12,
    },
    JointDof {
        joint: 15,
        kind: DofKind::Hinge,
        offset: 13,
    },
    JointDof {
        joint: 16,
        kind: DofKind::Saddle,
        offset: 14,
    },
    JointDof {
        joint: 17,
        kind: DofKind::Hinge,
        offset: 16,
    },
    JointDof {
        joint: 18,
        kind: DofKind::Hinge,
        offset: 17,
    },
    JointDof {
        joint: 20,
        kind: DofKind::Hinge,
        offset: 18,
    },
    JointDof {
        joint: 21,
        kind: DofKind::Saddle,
        offset: 19,
    },
    JointDof {
        joint: 22,
        kind: DofKind::Hinge,
        offset: 21,
    },
    JointDof {
        joint: 23,
        kind: DofKind::Hinge,
        offset: 22,
    },
];

const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;

/// Lower anatomical limits per DOF (radians).
pub const ANGLE_LOWER: [f32; HAND_ANGLE_COUNT] = [
    -30.0 * DEG_TO_RAD, // 0: thumb CMC lift
    -40.0 * DEG_TO_RAD, // 1: thumb CMC across
    -30.0 * DEG_TO_RAD, // 2: thumb CMC twist
    -25.0 * DEG_TO_RAD, // 3: thumb MCP flex
    -35.0 * DEG_TO_RAD, // 4: thumb IP flex
    -35.0 * DEG_TO_RAD, // 5: index MCP flex
    -30.0 * DEG_TO_RAD, // 6: index MCP spread
    -8.0 * DEG_TO_RAD,  // 7: index PIP flex
    -20.0 * DEG_TO_RAD, // 8: index DIP flex
    -35.0 * DEG_TO_RAD, // 9: middle MCP flex
    -30.0 * DEG_TO_RAD, // 10: middle MCP spread
    -8.0 * DEG_TO_RAD,  // 11: middle PIP flex
    -20.0 * DEG_TO_RAD, // 12: middle DIP flex
    -3.0 * DEG_TO_RAD,  // 13: ring CMC flex
    -35.0 * DEG_TO_RAD, // 14: ring MCP flex
    -30.0 * DEG_TO_RAD, // 15: ring MCP spread
    -8.0 * DEG_TO_RAD,  // 16: ring PIP flex
    -20.0 * DEG_TO_RAD, // 17: ring DIP flex
    -3.0 * DEG_TO_RAD,  // 18: pinky CMC flex
    -35.0 * DEG_TO_RAD, // 19: pinky MCP flex
    -30.0 * DEG_TO_RAD, // 20: pinky MCP spread
    -8.0 * DEG_TO_RAD,  // 21: pinky PIP flex
    -20.0 * DEG_TO_RAD, // 22: pinky DIP flex
];

/// Upper anatomical limits per DOF (radians).
pub const ANGLE_UPPER: [f32; HAND_ANGLE_COUNT] = [
    70.0 * DEG_TO_RAD,  // 0: thumb CMC lift
    70.0 * DEG_TO_RAD,  // 1: thumb CMC across
    30.0 * DEG_TO_RAD,  // 2: thumb CMC twist
    105.0 * DEG_TO_RAD, // 3: thumb MCP flex
    90.0 * DEG_TO_RAD,  // 4: thumb IP flex
    100.0 * DEG_TO_RAD, // 5: index MCP flex
    30.0 * DEG_TO_RAD,  // 6: index MCP spread
    115.0 * DEG_TO_RAD, // 7: index PIP flex
    90.0 * DEG_TO_RAD,  // 8: index DIP flex
    100.0 * DEG_TO_RAD, // 9: middle MCP flex
    30.0 * DEG_TO_RAD,  // 10: middle MCP spread
    115.0 * DEG_TO_RAD, // 11: middle PIP flex
    90.0 * DEG_TO_RAD,  // 12: middle DIP flex
    15.0 * DEG_TO_RAD,  // 13: ring CMC flex
    100.0 * DEG_TO_RAD, // 14: ring MCP flex
    30.0 * DEG_TO_RAD,  // 15: ring MCP spread
    115.0 * DEG_TO_RAD, // 16: ring PIP flex
    90.0 * DEG_TO_RAD,  // 17: ring DIP flex
    25.0 * DEG_TO_RAD,  // 18: pinky CMC flex
    100.0 * DEG_TO_RAD, // 19: pinky MCP flex
    30.0 * DEG_TO_RAD,  // 20: pinky MCP spread
    115.0 * DEG_TO_RAD, // 21: pinky PIP flex
    90.0 * DEG_TO_RAD,  // 22: pinky DIP flex
];

/// UI-ready descriptor for each of the 23 hand articulation DOFs.
#[derive(Debug, Clone, Copy)]
pub struct HandDofSpec {
    pub index: usize,
    pub joint: usize,
    pub finger: Finger,
    pub finger_zh: &'static str,
    pub finger_en: &'static str,
    pub joint_zh: &'static str,
    pub joint_en: &'static str,
    pub dof_zh: &'static str,
    pub dof_en: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub min_deg: f32,
    pub max_deg: f32,
    pub default_deg: f32,
    pub min_rad: f32,
    pub max_rad: f32,
    pub default_rad: f32,
}

const fn dof_spec(
    index: usize,
    joint: usize,
    finger: Finger,
    joint_zh: &'static str,
    joint_en: &'static str,
    dof_zh: &'static str,
    dof_en: &'static str,
    label_zh: &'static str,
    label_en: &'static str,
    min_deg: f32,
    max_deg: f32,
) -> HandDofSpec {
    HandDofSpec {
        index,
        joint,
        finger,
        finger_zh: finger.name_zh(),
        finger_en: finger.name_en(),
        joint_zh,
        joint_en,
        dof_zh,
        dof_en,
        label_zh,
        label_en,
        min_deg,
        max_deg,
        default_deg: 0.0,
        min_rad: min_deg * DEG_TO_RAD,
        max_rad: max_deg * DEG_TO_RAD,
        default_rad: 0.0,
    }
}

/// All 23 hand DOF slider specifications with localized Chinese/English labels and ranges.
pub const HAND_DOF_SPECS: [HandDofSpec; HAND_ANGLE_COUNT] = [
    dof_spec(
        0,
        1,
        Finger::Thumb,
        "腕掌",
        "CMC",
        "外展",
        "Abduction",
        "拇指 · 腕掌 · 外展",
        "Thumb · CMC · Abduction",
        -30.0,
        70.0,
    ),
    dof_spec(
        1,
        1,
        Finger::Thumb,
        "腕掌",
        "CMC",
        "内收",
        "Adduction",
        "拇指 · 腕掌 · 内收",
        "Thumb · CMC · Adduction",
        -40.0,
        70.0,
    ),
    dof_spec(
        2,
        1,
        Finger::Thumb,
        "腕掌",
        "CMC",
        "旋转",
        "Rotation",
        "拇指 · 腕掌 · 旋转",
        "Thumb · CMC · Rotation",
        -30.0,
        30.0,
    ),
    dof_spec(
        3,
        2,
        Finger::Thumb,
        "掌指",
        "MCP",
        "弯曲",
        "Flexion",
        "拇指 · 掌指 · 弯曲",
        "Thumb · MCP · Flexion",
        -25.0,
        105.0,
    ),
    dof_spec(
        4,
        3,
        Finger::Thumb,
        "指间",
        "IP",
        "弯曲",
        "Flexion",
        "拇指 · 指间 · 弯曲",
        "Thumb · IP · Flexion",
        -35.0,
        90.0,
    ),
    dof_spec(
        5,
        6,
        Finger::Index,
        "掌指",
        "MCP",
        "弯曲",
        "Flexion",
        "食指 · 掌指 · 弯曲",
        "Index · MCP · Flexion",
        -35.0,
        100.0,
    ),
    dof_spec(
        6,
        6,
        Finger::Index,
        "掌指",
        "MCP",
        "侧摆",
        "Spread",
        "食指 · 掌指 · 侧摆",
        "Index · MCP · Spread",
        -30.0,
        30.0,
    ),
    dof_spec(
        7,
        7,
        Finger::Index,
        "近端指间",
        "PIP",
        "弯曲",
        "Flexion",
        "食指 · 近端指间 · 弯曲",
        "Index · PIP · Flexion",
        -8.0,
        115.0,
    ),
    dof_spec(
        8,
        8,
        Finger::Index,
        "远端指间",
        "DIP",
        "弯曲",
        "Flexion",
        "食指 · 远端指间 · 弯曲",
        "Index · DIP · Flexion",
        -20.0,
        90.0,
    ),
    dof_spec(
        9,
        11,
        Finger::Middle,
        "掌指",
        "MCP",
        "弯曲",
        "Flexion",
        "中指 · 掌指 · 弯曲",
        "Middle · MCP · Flexion",
        -35.0,
        100.0,
    ),
    dof_spec(
        10,
        11,
        Finger::Middle,
        "掌指",
        "MCP",
        "侧摆",
        "Spread",
        "中指 · 掌指 · 侧摆",
        "Middle · MCP · Spread",
        -30.0,
        30.0,
    ),
    dof_spec(
        11,
        12,
        Finger::Middle,
        "近端指间",
        "PIP",
        "弯曲",
        "Flexion",
        "中指 · 近端指间 · 弯曲",
        "Middle · PIP · Flexion",
        -8.0,
        115.0,
    ),
    dof_spec(
        12,
        13,
        Finger::Middle,
        "远端指间",
        "DIP",
        "弯曲",
        "Flexion",
        "中指 · 远端指间 · 弯曲",
        "Middle · DIP · Flexion",
        -20.0,
        90.0,
    ),
    dof_spec(
        13,
        15,
        Finger::Ring,
        "腕掌",
        "CMC",
        "收拢",
        "Cupping",
        "无名指 · 腕掌 · 收拢",
        "Ring · CMC · Cupping",
        -3.0,
        15.0,
    ),
    dof_spec(
        14,
        16,
        Finger::Ring,
        "掌指",
        "MCP",
        "弯曲",
        "Flexion",
        "无名指 · 掌指 · 弯曲",
        "Ring · MCP · Flexion",
        -35.0,
        100.0,
    ),
    dof_spec(
        15,
        16,
        Finger::Ring,
        "掌指",
        "MCP",
        "侧摆",
        "Spread",
        "无名指 · 掌指 · 侧摆",
        "Ring · MCP · Spread",
        -30.0,
        30.0,
    ),
    dof_spec(
        16,
        17,
        Finger::Ring,
        "近端指间",
        "PIP",
        "弯曲",
        "Flexion",
        "无名指 · 近端指间 · 弯曲",
        "Ring · PIP · Flexion",
        -8.0,
        115.0,
    ),
    dof_spec(
        17,
        18,
        Finger::Ring,
        "远端指间",
        "DIP",
        "弯曲",
        "Flexion",
        "无名指 · 远端指间 · 弯曲",
        "Ring · DIP · Flexion",
        -20.0,
        90.0,
    ),
    dof_spec(
        18,
        20,
        Finger::Pinky,
        "腕掌",
        "CMC",
        "收拢",
        "Cupping",
        "小指 · 腕掌 · 收拢",
        "Pinky · CMC · Cupping",
        -3.0,
        25.0,
    ),
    dof_spec(
        19,
        21,
        Finger::Pinky,
        "掌指",
        "MCP",
        "弯曲",
        "Flexion",
        "小指 · 掌指 · 弯曲",
        "Pinky · MCP · Flexion",
        -35.0,
        100.0,
    ),
    dof_spec(
        20,
        21,
        Finger::Pinky,
        "掌指",
        "MCP",
        "侧摆",
        "Spread",
        "小指 · 掌指 · 侧摆",
        "Pinky · MCP · Spread",
        -30.0,
        30.0,
    ),
    dof_spec(
        21,
        22,
        Finger::Pinky,
        "近端指间",
        "PIP",
        "弯曲",
        "Flexion",
        "小指 · 近端指间 · 弯曲",
        "Pinky · PIP · Flexion",
        -8.0,
        115.0,
    ),
    dof_spec(
        22,
        23,
        Finger::Pinky,
        "远端指间",
        "DIP",
        "弯曲",
        "Flexion",
        "小指 · 远端指间 · 弯曲",
        "Pinky · DIP · Flexion",
        -20.0,
        90.0,
    ),
];

/// 23-DOF joint angle array in radians.
pub type HandAngles = [f32; HAND_ANGLE_COUNT];

/// Per-joint local quaternion pose (25 joints).
pub type HandPose = [Quat; HAND_JOINT_COUNT];

/// Rest (zero) joint angles.
pub const fn rest_angles() -> HandAngles {
    [0.0; HAND_ANGLE_COUNT]
}

/// Clamp every DOF to its anatomical limits.
pub fn clamp_angles(angles: &HandAngles) -> HandAngles {
    let mut out = *angles;
    for i in 0..HAND_ANGLE_COUNT {
        out[i] = out[i].clamp(ANGLE_LOWER[i], ANGLE_UPPER[i]);
    }
    out
}

/// Arithmetic mean across a non-empty slice of joint angle arrays.
pub fn average_angles(list: &[HandAngles]) -> HandAngles {
    if list.is_empty() {
        return rest_angles();
    }
    let mut out = [0.0; HAND_ANGLE_COUNT];
    for angles in list {
        for i in 0..HAND_ANGLE_COUNT {
            out[i] += angles[i];
        }
    }
    let inv = 1.0 / list.len() as f32;
    for v in &mut out {
        *v *= inv;
    }
    out
}

/// First DOF offset for a given joint index, if articulated.
pub fn angle_offset(joint: usize) -> Option<usize> {
    JOINT_DOFS
        .iter()
        .find(|d| d.joint == joint)
        .map(|d| d.offset)
}

/// All DOF indices belonging to a given finger.
pub fn finger_angles(finger: Finger) -> Vec<usize> {
    let chain = finger.chain();
    let mut out = Vec::new();
    for d in &JOINT_DOFS {
        if chain.contains(&d.joint) {
            for k in 0..d.kind.size() {
                out.push(d.offset + k);
            }
        }
    }
    out
}

/// Thumb opposition pronation coupling ratio fitted for OK pinch alignment.
const THUMB_PRONATION: f32 = 1.2;

/// Thumb CMC relative rotation: `Ry(lift) * Rx(-across) * Rz(-(lift + across) * 1.2 + twist)`.
pub fn thumb_base_rotation(lift: f32, across: f32, twist: f32) -> Quat {
    let pronation = -(lift + across) * THUMB_PRONATION + twist;
    Quat::from_axis_angle(Vec3::Y, lift)
        * Quat::from_axis_angle(Vec3::X, -across)
        * Quat::from_axis_angle(Vec3::Z, pronation)
}

// ───────────────────────────── Rig & Kinematics ─────────────────────────────

/// Rest-pose skeleton data ordered canonically by `JOINTS` (0..25).
#[derive(Debug, Clone)]
pub struct RestRig {
    pub positions: [Vec3; HAND_JOINT_COUNT],
    pub quaternions: [Quat; HAND_JOINT_COUNT],
    pub local_quaternions: [Quat; HAND_JOINT_COUNT],
    pub local_offsets: [Vec3; HAND_JOINT_COUNT],
    pub bone_inverses: [Mat4; HAND_JOINT_COUNT],
}

impl RestRig {
    pub fn from_rest(
        positions: [Vec3; HAND_JOINT_COUNT],
        quaternions: [Quat; HAND_JOINT_COUNT],
        bone_inverses: [Mat4; HAND_JOINT_COUNT],
    ) -> Self {
        let mut local_quaternions = [Quat::IDENTITY; HAND_JOINT_COUNT];
        let mut local_offsets = [Vec3::ZERO; HAND_JOINT_COUNT];
        for i in 0..HAND_JOINT_COUNT {
            let p = PARENT[i];
            if p < 0 {
                local_quaternions[i] = quaternions[i];
                local_offsets[i] = positions[i];
            } else {
                let p = p as usize;
                let inv_p = quaternions[p].inverse();
                local_quaternions[i] = (inv_p * quaternions[i]).normalize();
                local_offsets[i] = inv_p * (positions[i] - positions[p]);
            }
        }
        Self {
            positions,
            quaternions,
            local_quaternions,
            local_offsets,
            bone_inverses,
        }
    }

    pub fn rest_pose(&self) -> HandPose {
        self.local_quaternions
    }
}

/// Convert 23 DOF angles (starting at `start` in `angles`) into a 25-joint local pose.
pub fn pose_from_angles_at(rig: &RestRig, angles: &[f32], start: usize) -> HandPose {
    let mut out = rig.local_quaternions;
    for dof in &JOINT_DOFS {
        let a = start + dof.offset;
        match dof.kind {
            DofKind::Hinge => {
                out[dof.joint] =
                    (out[dof.joint] * Quat::from_axis_angle(Vec3::X, -angles[a])).normalize();
            }
            DofKind::Saddle => {
                out[dof.joint] = (out[dof.joint]
                    * Quat::from_axis_angle(Vec3::Y, angles[a + 1])
                    * Quat::from_axis_angle(Vec3::X, -angles[a]))
                .normalize();
            }
            DofKind::Opposition => {
                out[dof.joint] = (out[dof.joint]
                    * thumb_base_rotation(angles[a], angles[a + 1], angles[a + 2]))
                .normalize();
            }
        }
    }
    out
}

/// Convert 23 DOF angles into a 25-joint local pose.
pub fn pose_from_angles(rig: &RestRig, angles: &HandAngles) -> HandPose {
    pose_from_angles_at(rig, angles, 0)
}

/// Spherical-linear interpolation between two hand poses.
pub fn slerp_pose(a: &HandPose, b: &HandPose, t: f32) -> HandPose {
    let mut out = [Quat::IDENTITY; HAND_JOINT_COUNT];
    for i in 0..HAND_JOINT_COUNT {
        out[i] = a[i].slerp(b[i], t);
    }
    out
}

/// Forward kinematics: local joint rotations -> hand-space orientations & positions.
pub fn forward_kinematics(
    rig: &RestRig,
    pose: &HandPose,
) -> ([Quat; HAND_JOINT_COUNT], [Vec3; HAND_JOINT_COUNT]) {
    let mut world_q = [Quat::IDENTITY; HAND_JOINT_COUNT];
    let mut world_p = [Vec3::ZERO; HAND_JOINT_COUNT];
    for i in 0..HAND_JOINT_COUNT {
        let p = PARENT[i];
        if p < 0 {
            world_q[i] = pose[i];
            world_p[i] = rig.local_offsets[i];
        } else {
            let p = p as usize;
            world_q[i] = (world_q[p] * pose[i]).normalize();
            world_p[i] = world_p[p] + world_q[p] * rig.local_offsets[i];
        }
    }
    (world_q, world_p)
}

/// 26th auxiliary Thenar bone helper that prevents wrist-side skin buckling during thumb opposition.
#[derive(Debug, Clone, Copy, Default)]
pub struct Thenar;

impl Thenar {
    pub const INDEX: usize = THENAR_JOINT_INDEX;

    pub fn bind_inverses(rig: &RestRig) -> [Mat4; HAND_JOINT_COUNT + 1] {
        let mut inverses = [Mat4::IDENTITY; HAND_JOINT_COUNT + 1];
        inverses[..HAND_JOINT_COUNT].copy_from_slice(&rig.bone_inverses);
        inverses[Self::INDEX] = rig.bone_inverses[THUMB_MCP];
        inverses
    }

    /// Compute the hand-space `(position, quaternion)` of the thenar auxiliary bone.
    pub fn follow(
        rig: &RestRig,
        wrist_q: Quat,
        world_p: &[Vec3; HAND_JOINT_COUNT],
    ) -> (Vec3, Quat) {
        let wrist_delta = wrist_q * rig.quaternions[WRIST].inverse();
        let rest_dir =
            (wrist_delta * (rig.positions[THUMB_MCP] - rig.positions[WRIST])).normalize_or_zero();
        let posed_dir = (world_p[THUMB_MCP] - world_p[WRIST]).normalize_or_zero();
        let swing = if rest_dir.length_squared() > 1e-8 && posed_dir.length_squared() > 1e-8 {
            Quat::from_rotation_arc(rest_dir, posed_dir)
        } else {
            Quat::IDENTITY
        };
        let quat = (swing * wrist_delta * rig.quaternions[THUMB_MCP]).normalize();
        (world_p[THUMB_MCP], quat)
    }
}

// ───────────────────────────── Skinned Hand Asset & GLB Loading ─────────────────────────────

/// Skinned hand geometry in rest pose (right-hand space).
#[derive(Debug, Clone)]
pub struct SkinnedHandMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Optional per-vertex sRGB colors (used by Planar style).
    pub colors: Option<Vec<[f32; 3]>>,
    pub skin_joints: Vec<[u16; 4]>,
    pub skin_weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    /// Optional boniness morph target positions (Realistic style).
    pub morph_positions: Option<Vec<Vec3>>,
    /// Optional boniness morph target normals (Realistic style).
    pub morph_normals: Option<Vec<Vec3>>,
}

/// Loaded hand asset containing right-hand skinned mesh and canonical rest rig.
#[derive(Debug, Clone)]
pub struct HandAsset {
    pub mesh: SkinnedHandMesh,
    pub rig: RestRig,
}

pub const DEFAULT_SUBDIVISION_LEVELS: usize = 2;
const WELD_PRECISION: f64 = 1e5;
const INFLUENCES: usize = 4;

impl HandAsset {
    /// Load `hand-right.glb` from bytes with default Loop subdivision level (2).
    pub fn from_glb_bytes(bytes: &[u8]) -> Result<Self, HandRefError> {
        Self::from_glb_bytes_with_subdivision(bytes, DEFAULT_SUBDIVISION_LEVELS)
    }

    /// Load `hand-right.glb` from bytes with a custom Loop subdivision level (0, 1, 2, ...).
    pub fn from_glb_bytes_with_subdivision(
        bytes: &[u8],
        levels: usize,
    ) -> Result<Self, HandRefError> {
        let (gltf, bin) = parse_glb_chunks(bytes)?;

        let skins = gltf
            .get("skins")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("skins".into()))?;
        let skin = skins
            .first()
            .ok_or_else(|| HandRefError::MissingData("skins[0]".into()))?;
        let skin_joint_nodes = skin
            .get("joints")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("skins[0].joints".into()))?;
        if skin_joint_nodes.len() != HAND_JOINT_COUNT {
            return Err(HandRefError::SkeletonMismatch(format!(
                "expected {} joints, found {}",
                HAND_JOINT_COUNT,
                skin_joint_nodes.len()
            )));
        }

        let nodes = gltf
            .get("nodes")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("nodes".into()))?;

        let ibm_accessor = skin
            .get("inverseBindMatrices")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("inverseBindMatrices".into()))?
            as usize;
        let asset_ibms = read_accessor_mat4(&gltf, bin, ibm_accessor)?;
        if asset_ibms.len() != HAND_JOINT_COUNT {
            return Err(HandRefError::SkeletonMismatch(format!(
                "expected {} inverse bind matrices, found {}",
                HAND_JOINT_COUNT,
                asset_ibms.len()
            )));
        }

        let mut to_joint = vec![0usize; skin_joint_nodes.len()];
        let mut by_joint = [usize::MAX; HAND_JOINT_COUNT];
        let mut asset_positions = Vec::with_capacity(HAND_JOINT_COUNT);
        let mut asset_quats = Vec::with_capacity(HAND_JOINT_COUNT);

        for (skin_idx, node_val) in skin_joint_nodes.iter().enumerate() {
            let node_idx = node_val
                .as_u64()
                .ok_or_else(|| HandRefError::InvalidGlb("non-integer joint node index".into()))?
                as usize;
            let node = nodes
                .get(node_idx)
                .ok_or_else(|| HandRefError::InvalidGlb("joint node index out of range".into()))?;
            let name = node
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| HandRefError::SkeletonMismatch("joint node missing name".into()))?;
            let canonical = joint_index(name).ok_or_else(|| {
                HandRefError::SkeletonMismatch(format!("unknown hand joint '{name}'"))
            })?;
            to_joint[skin_idx] = canonical;
            by_joint[canonical] = skin_idx;

            let (pos, quat) = read_node_pos_quat(node);
            asset_positions.push(pos);
            asset_quats.push(quat);
        }
        if by_joint.iter().any(|&i| i == usize::MAX) {
            return Err(HandRefError::SkeletonMismatch(
                "missing one or more canonical WebXR hand joints".into(),
            ));
        }

        let mut rest_pos = [Vec3::ZERO; HAND_JOINT_COUNT];
        let mut rest_quat = [Quat::IDENTITY; HAND_JOINT_COUNT];
        let mut rest_ibm = [Mat4::IDENTITY; HAND_JOINT_COUNT];
        for j in 0..HAND_JOINT_COUNT {
            let src = by_joint[j];
            rest_pos[j] = asset_positions[src];
            rest_quat[j] = asset_quats[src];
            rest_ibm[j] = asset_ibms[src];
        }
        let rig = RestRig::from_rest(rest_pos, rest_quat, rest_ibm);

        // Read primary mesh primitive
        let meshes = gltf
            .get("meshes")
            .and_then(|v| v.as_array())
            .ok_or_else(|| HandRefError::MissingData("meshes".into()))?;
        let prim = meshes
            .first()
            .and_then(|m| m.get("primitives"))
            .and_then(|p| p.as_array())
            .and_then(|p| p.first())
            .ok_or_else(|| HandRefError::MissingData("meshes[0].primitives[0]".into()))?;
        let attrs = prim
            .get("attributes")
            .ok_or_else(|| HandRefError::MissingData("primitive.attributes".into()))?;

        let pos_acc = attrs
            .get("POSITION")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("POSITION".into()))?
            as usize;
        let joints_acc = attrs
            .get("JOINTS_0")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("JOINTS_0".into()))?
            as usize;
        let weights_acc = attrs
            .get("WEIGHTS_0")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| HandRefError::MissingData("WEIGHTS_0".into()))?
            as usize;
        let idx_acc =
            prim.get("indices")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| HandRefError::MissingData("indices".into()))? as usize;

        let raw_positions = read_accessor_vec3(&gltf, bin, pos_acc)?;
        let raw_joints = read_accessor_joints4(&gltf, bin, joints_acc)?;
        let raw_weights = read_accessor_weights4(&gltf, bin, weights_acc)?;
        let raw_indices = read_accessor_indices(&gltf, bin, idx_acc)?;

        let mesh = build_smooth_geometry(
            &raw_positions,
            &raw_joints,
            &raw_weights,
            &raw_indices,
            &to_joint,
            levels,
        );

        Ok(Self { mesh, rig })
    }
}

fn read_node_pos_quat(node: &Value) -> (Vec3, Quat) {
    if let Some(mat_arr) = node.get("matrix").and_then(|v| v.as_array()) {
        if mat_arr.len() == 16 {
            let mut m = [0.0f32; 16];
            for (i, v) in mat_arr.iter().enumerate() {
                m[i] = v.as_f64().unwrap_or(0.0) as f32;
            }
            let (_, rot, trans) = Mat4::from_cols_array(&m).to_scale_rotation_translation();
            return (trans, rot.normalize());
        }
    }
    let pos = node
        .get("translation")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
            )
        })
        .unwrap_or(Vec3::ZERO);
    let quat = node
        .get("rotation")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 4)
        .map(|a| {
            Quat::from_xyzw(
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
                a[3].as_f64().unwrap_or(1.0) as f32,
            )
            .normalize()
        })
        .unwrap_or(Quat::IDENTITY);
    (pos, quat)
}

fn parse_glb_chunks(bytes: &[u8]) -> Result<(Value, &[u8]), HandRefError> {
    if bytes.len() < 20 {
        return Err(HandRefError::InvalidGlb(
            "file smaller than GLB header".into(),
        ));
    }
    if &bytes[0..4] != b"glTF" {
        return Err(HandRefError::InvalidGlb("bad GLB magic".into()));
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        return Err(HandRefError::InvalidGlb(format!(
            "unsupported glTF version {version}"
        )));
    }
    let total_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if total_len > bytes.len() {
        return Err(HandRefError::InvalidGlb("truncated GLB payload".into()));
    }

    let mut cursor = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;
    while cursor + 8 <= total_len {
        let chunk_len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        let chunk_type = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap());
        cursor += 8;
        if cursor + chunk_len > total_len {
            return Err(HandRefError::InvalidGlb("chunk exceeds GLB length".into()));
        }
        match chunk_type {
            0x4E4F_534A => json_slice = Some(&bytes[cursor..cursor + chunk_len]),
            0x004E_4942 => bin_slice = Some(&bytes[cursor..cursor + chunk_len]),
            _ => {}
        }
        cursor += chunk_len;
    }

    let json_bytes =
        json_slice.ok_or_else(|| HandRefError::InvalidGlb("missing JSON chunk".into()))?;
    let bin = bin_slice.ok_or_else(|| HandRefError::InvalidGlb("missing BIN chunk".into()))?;
    let gltf: Value = serde_json::from_slice(json_bytes)
        .map_err(|e| HandRefError::InvalidGlb(format!("JSON parse error: {e}")))?;
    Ok((gltf, bin))
}

struct AccessorSlice<'a> {
    data: &'a [u8],
    count: usize,
    stride: usize,
    component_type: u32,
}

fn accessor_slice<'a>(
    gltf: &Value,
    bin: &'a [u8],
    accessor_index: usize,
    components_per_elem: usize,
) -> Result<AccessorSlice<'a>, HandRefError> {
    let accessor = gltf
        .get("accessors")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(accessor_index))
        .ok_or_else(|| HandRefError::InvalidGlb(format!("missing accessor {accessor_index}")))?;
    let bv_index = accessor
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| HandRefError::InvalidGlb("accessor missing bufferView".into()))?
        as usize;
    let bv = gltf
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(bv_index))
        .ok_or_else(|| HandRefError::InvalidGlb(format!("missing bufferView {bv_index}")))?;
    let component_type = accessor
        .get("componentType")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| HandRefError::InvalidGlb("accessor missing componentType".into()))?
        as u32;
    let count = accessor
        .get("count")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| HandRefError::InvalidGlb("accessor missing count".into()))?
        as usize;
    let comp_bytes = match component_type {
        5120 | 5121 => 1usize,
        5122 | 5123 => 2usize,
        5125 | 5126 => 4usize,
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported componentType {other}"
            )));
        }
    };
    let elem_bytes = comp_bytes * components_per_elem;
    let bv_offset = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_offset = accessor
        .get("byteOffset")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|s| s as usize)
        .unwrap_or(elem_bytes);
    let start = bv_offset + acc_offset;
    let needed = if count == 0 {
        0
    } else {
        (count - 1) * stride + elem_bytes
    };
    if start + needed > bin.len() {
        return Err(HandRefError::InvalidGlb(
            "accessor range exceeds BIN buffer".into(),
        ));
    }
    Ok(AccessorSlice {
        data: &bin[start..start + needed],
        count,
        stride,
        component_type,
    })
}

fn read_f32(b: &[u8]) -> f32 {
    f32::from_le_bytes(b[0..4].try_into().unwrap())
}

fn read_accessor_vec3(gltf: &Value, bin: &[u8], idx: usize) -> Result<Vec<Vec3>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 3)?;
    if s.component_type != 5126 {
        return Err(HandRefError::InvalidGlb("POSITION must be FLOAT".into()));
    }
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let o = i * s.stride;
        out.push(Vec3::new(
            read_f32(&s.data[o..o + 4]),
            read_f32(&s.data[o + 4..o + 8]),
            read_f32(&s.data[o + 8..o + 12]),
        ));
    }
    Ok(out)
}

fn read_accessor_joints4(
    gltf: &Value,
    bin: &[u8],
    idx: usize,
) -> Result<Vec<[u16; 4]>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 4)?;
    let mut out = Vec::with_capacity(s.count);
    match s.component_type {
        5121 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    s.data[o] as u16,
                    s.data[o + 1] as u16,
                    s.data[o + 2] as u16,
                    s.data[o + 3] as u16,
                ]);
            }
        }
        5123 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    u16::from_le_bytes(s.data[o..o + 2].try_into().unwrap()),
                    u16::from_le_bytes(s.data[o + 2..o + 4].try_into().unwrap()),
                    u16::from_le_bytes(s.data[o + 4..o + 6].try_into().unwrap()),
                    u16::from_le_bytes(s.data[o + 6..o + 8].try_into().unwrap()),
                ]);
            }
        }
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported JOINTS_0 componentType {other}"
            )));
        }
    }
    Ok(out)
}

fn read_accessor_weights4(
    gltf: &Value,
    bin: &[u8],
    idx: usize,
) -> Result<Vec<[f32; 4]>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 4)?;
    let mut out = Vec::with_capacity(s.count);
    match s.component_type {
        5126 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    read_f32(&s.data[o..o + 4]),
                    read_f32(&s.data[o + 4..o + 8]),
                    read_f32(&s.data[o + 8..o + 12]),
                    read_f32(&s.data[o + 12..o + 16]),
                ]);
            }
        }
        5121 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    s.data[o] as f32 / 255.0,
                    s.data[o + 1] as f32 / 255.0,
                    s.data[o + 2] as f32 / 255.0,
                    s.data[o + 3] as f32 / 255.0,
                ]);
            }
        }
        5123 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push([
                    u16::from_le_bytes(s.data[o..o + 2].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(s.data[o + 2..o + 4].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(s.data[o + 4..o + 6].try_into().unwrap()) as f32 / 65535.0,
                    u16::from_le_bytes(s.data[o + 6..o + 8].try_into().unwrap()) as f32 / 65535.0,
                ]);
            }
        }
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported WEIGHTS_0 componentType {other}"
            )));
        }
    }
    Ok(out)
}

fn read_accessor_indices(gltf: &Value, bin: &[u8], idx: usize) -> Result<Vec<u32>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 1)?;
    let mut out = Vec::with_capacity(s.count);
    match s.component_type {
        5121 => {
            for i in 0..s.count {
                out.push(s.data[i * s.stride] as u32);
            }
        }
        5123 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push(u16::from_le_bytes(s.data[o..o + 2].try_into().unwrap()) as u32);
            }
        }
        5125 => {
            for i in 0..s.count {
                let o = i * s.stride;
                out.push(u32::from_le_bytes(s.data[o..o + 4].try_into().unwrap()));
            }
        }
        other => {
            return Err(HandRefError::InvalidGlb(format!(
                "unsupported indices componentType {other}"
            )));
        }
    }
    Ok(out)
}

fn read_accessor_mat4(gltf: &Value, bin: &[u8], idx: usize) -> Result<Vec<Mat4>, HandRefError> {
    let s = accessor_slice(gltf, bin, idx, 16)?;
    if s.component_type != 5126 {
        return Err(HandRefError::InvalidGlb(
            "MAT4 accessor must be FLOAT".into(),
        ));
    }
    let mut out = Vec::with_capacity(s.count);
    for i in 0..s.count {
        let o = i * s.stride;
        let mut cols = [0.0f32; 16];
        for c in 0..16 {
            cols[c] = read_f32(&s.data[o + c * 4..o + c * 4 + 4]);
        }
        out.push(Mat4::from_cols_array(&cols));
    }
    Ok(out)
}

// ───────────────────────────── Welding & Loop Subdivision ─────────────────────────────

struct Subdivision {
    index: Vec<u32>,
    count: usize,
    start: Vec<u32>,
    source: Vec<u32>,
    weight: Vec<f32>,
}

struct SubdivEdge {
    a: usize,
    b: usize,
    hard: bool,
    opposite: Vec<usize>,
    vertex: usize,
}

fn build_subdivision(index: &[u32], vertex_count: usize) -> Subdivision {
    let mut edge_map: HashMap<u64, usize> = HashMap::with_capacity(index.len());
    let mut edges: Vec<SubdivEdge> = Vec::with_capacity(index.len());
    let edge_key = |a: usize, b: usize| -> u64 {
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        (lo as u64) * (vertex_count as u64) + (hi as u64)
    };

    for tri in index.chunks_exact(3) {
        let t = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        for k in 0..3 {
            let a = t[k];
            let b = t[(k + 1) % 3];
            let c = t[(k + 2) % 3];
            let key = edge_key(a, b);
            if let Some(&ei) = edge_map.get(&key) {
                edges[ei].opposite.push(c);
                edges[ei].hard = false;
            } else {
                let ei = edges.len();
                edge_map.insert(key, ei);
                edges.push(SubdivEdge {
                    a,
                    b,
                    hard: true,
                    opposite: vec![c],
                    vertex: 0,
                });
            }
        }
    }

    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    let mut hard_neighbors: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    for e in &edges {
        neighbors[e.a].push(e.b);
        neighbors[e.b].push(e.a);
        if e.hard {
            hard_neighbors[e.a].push(e.b);
            hard_neighbors[e.b].push(e.a);
        }
    }

    let mut start = Vec::with_capacity(vertex_count + edges.len() + 1);
    let mut source = Vec::with_capacity((vertex_count + edges.len()) * 6);
    let mut weight = Vec::with_capacity((vertex_count + edges.len()) * 6);
    start.push(0u32);

    // Original vertices
    for v in 0..vertex_count {
        let line = &hard_neighbors[v];
        if line.len() > 2 {
            source.push(v as u32);
            weight.push(1.0);
        } else if line.len() == 2 {
            source.push(v as u32);
            weight.push(0.75);
            source.push(line[0] as u32);
            weight.push(0.125);
            source.push(line[1] as u32);
            weight.push(0.125);
        } else {
            let ring = &neighbors[v];
            let n = ring.len();
            if n == 0 {
                source.push(v as u32);
                weight.push(1.0);
            } else {
                let beta = if n == 3 {
                    3.0 / 16.0
                } else {
                    3.0 / (8.0 * n as f32)
                };
                source.push(v as u32);
                weight.push(1.0 - n as f32 * beta);
                for &u in ring {
                    source.push(u as u32);
                    weight.push(beta);
                }
            }
        }
        start.push(source.len() as u32);
    }

    // Edge midpoints
    let mut next = vertex_count;
    for e in &mut edges {
        e.vertex = next;
        next += 1;
        if e.hard {
            source.push(e.a as u32);
            weight.push(0.5);
            source.push(e.b as u32);
            weight.push(0.5);
        } else {
            source.push(e.a as u32);
            weight.push(0.375);
            source.push(e.b as u32);
            weight.push(0.375);
            for &c in &e.opposite {
                source.push(c as u32);
                weight.push(0.125);
            }
        }
        start.push(source.len() as u32);
    }

    let mut out_index = Vec::with_capacity(index.len() * 4);
    for tri in index.chunks_exact(3) {
        let a = tri[0] as usize;
        let b = tri[1] as usize;
        let c = tri[2] as usize;
        let ab = edges[edge_map[&edge_key(a, b)]].vertex as u32;
        let bc = edges[edge_map[&edge_key(b, c)]].vertex as u32;
        let ca = edges[edge_map[&edge_key(c, a)]].vertex as u32;
        let (au, bu, cu) = (a as u32, b as u32, c as u32);
        out_index.extend_from_slice(&[au, ab, ca, bu, bc, ab, cu, ca, bc, ab, bc, ca]);
    }

    Subdivision {
        index: out_index,
        count: next,
        start,
        source,
        weight,
    }
}

fn refine_data(sub: &Subdivision, data: &[f32], dim: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; sub.count * dim];
    for v in 0..sub.count {
        let s0 = sub.start[v] as usize;
        let s1 = sub.start[v + 1] as usize;
        let dst = &mut out[v * dim..(v + 1) * dim];
        for k in s0..s1 {
            let from = sub.source[k] as usize * dim;
            let w = sub.weight[k];
            let src = &data[from..from + dim];
            for d in 0..dim {
                dst[d] += src[d] * w;
            }
        }
    }
    out
}

fn build_smooth_geometry(
    raw_positions: &[Vec3],
    raw_joints: &[[u16; 4]],
    raw_weights: &[[f32; 4]],
    raw_indices: &[u32],
    to_joint: &[usize],
    levels: usize,
) -> SkinnedHandMesh {
    let dim = 3 + HAND_JOINT_COUNT;
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(raw_positions.len());
    let mut remap = vec![0u32; raw_positions.len()];
    let mut welded: Vec<f32> = Vec::with_capacity(raw_positions.len() * dim);

    for (v, &p) in raw_positions.iter().enumerate() {
        let key = (
            (p.x as f64 * WELD_PRECISION).round() as i64,
            (p.y as f64 * WELD_PRECISION).round() as i64,
            (p.z as f64 * WELD_PRECISION).round() as i64,
        );
        let id = if let Some(&existing) = weld.get(&key) {
            existing
        } else {
            let new_id = weld.len() as u32;
            weld.insert(key, new_id);
            let base = welded.len();
            welded.resize(base + dim, 0.0);
            welded[base] = p.x;
            welded[base + 1] = p.y;
            welded[base + 2] = p.z;
            for k in 0..INFLUENCES {
                let j_raw = raw_joints[v][k] as usize;
                let w = raw_weights[v][k];
                if j_raw < to_joint.len() && w > 0.0 {
                    welded[base + 3 + to_joint[j_raw]] += w;
                }
            }
            new_id
        };
        remap[v] = id;
    }

    let mut index: Vec<u32> = raw_indices.iter().map(|&i| remap[i as usize]).collect();
    let mut data = welded;
    for _ in 0..levels {
        let sub = build_subdivision(&index, data.len() / dim);
        data = refine_data(&sub, &data, dim);
        index = sub.index;
    }

    let count = data.len() / dim;
    let mut positions = Vec::with_capacity(count);
    let mut skin_joints = Vec::with_capacity(count);
    let mut skin_weights = Vec::with_capacity(count);
    let mut order: [usize; HAND_JOINT_COUNT] = std::array::from_fn(|j| j);

    for v in 0..count {
        let base = v * dim;
        positions.push(Vec3::new(data[base], data[base + 1], data[base + 2]));
        let w = &data[base + 3..base + dim];
        order.sort_by(|&a, &b| w[b].total_cmp(&w[a]));
        let mut js = [0u16; 4];
        let mut ws = [0.0f32; 4];
        let mut sum = 0.0f32;
        for k in 0..INFLUENCES {
            js[k] = order[k] as u16;
            ws[k] = w[order[k]];
            sum += ws[k];
        }
        if sum > 0.0 {
            for wk in &mut ws {
                *wk /= sum;
            }
        } else {
            ws[0] = 1.0;
        }
        skin_joints.push(js);
        skin_weights.push(ws);
    }

    let normals = compute_vertex_normals(&positions, &index);
    SkinnedHandMesh {
        positions,
        normals,
        colors: None,
        skin_joints,
        skin_weights,
        indices: index,
        morph_positions: None,
        morph_normals: None,
    }
}

/// Area-weighted smooth vertex normals (matches Three.js `computeVertexNormals`).
pub fn compute_vertex_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += n;
        normals[b] += n;
        normals[c] += n;
    }
    for n in &mut normals {
        let len = n.length();
        if len > 1e-12 {
            *n /= len;
        } else {
            *n = Vec3::Y;
        }
    }
    normals
}

// ───────────────────────────── Girth Measurement ─────────────────────────────

/// Cross-section girth measurements (meters) for one bone segment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Girth {
    pub start: f32,
    pub end: f32,
    pub thickness: f32,
    pub reach: f32,
}

fn quantile(mut values: Vec<f32>, q: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let idx = ((q * (values.len() - 1) as f32).floor() as usize).min(values.len() - 1);
    values[idx]
}

/// Measure per-joint segment girth from the base realistic hand mesh.
pub fn measure_girth(asset: &HandAsset) -> [Girth; HAND_JOINT_COUNT] {
    let mut local: [Vec<Vec3>; HAND_JOINT_COUNT] = std::array::from_fn(|_| Vec::new());
    for (v, &p) in asset.mesh.positions.iter().enumerate() {
        let j = asset.mesh.skin_joints[v][0] as usize;
        if j < HAND_JOINT_COUNT {
            local[j].push(asset.rig.bone_inverses[j].transform_point3(p));
        }
    }
    let mut out = [Girth::default(); HAND_JOINT_COUNT];
    for j in 0..HAND_JOINT_COUNT {
        let child = CHILD[j];
        if child < 0 || local[j].is_empty() {
            continue;
        }
        let length = asset.rig.local_offsets[child as usize].length();
        let half_spread = |axis_x: bool, from: f32, to: f32| -> f32 {
            let vals: Vec<f32> = local[j]
                .iter()
                .filter(|p| -p.z >= from * length && -p.z <= to * length)
                .map(|p| if axis_x { p.x } else { p.y })
                .collect();
            (quantile(vals.clone(), 0.95) - quantile(vals, 0.05)) * 0.5
        };
        let z_vals: Vec<f32> = local[j].iter().map(|p| -p.z).collect();
        out[j] = Girth {
            start: half_spread(true, 0.4, 0.6),
            end: half_spread(true, 0.7, 0.9),
            thickness: half_spread(false, 0.4, 0.9),
            reach: quantile(z_vals, 0.995),
        };
    }
    out
}

// ───────────────────────────── SDF & Surface Nets ─────────────────────────────

#[inline]
fn sign_zero(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

#[inline]
fn smoothstep(x: f32, min: f32, max: f32) -> f32 {
    if x <= min {
        return 0.0;
    }
    if x >= max {
        return 1.0;
    }
    let t = (x - min) / (max - min);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn round_cone(px: f32, py: f32, pz: f32, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    let bax = b.x - a.x;
    let bay = b.y - a.y;
    let baz = b.z - a.z;
    let l2 = bax * bax + bay * bay + baz * baz;
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pax = px - a.x;
    let pay = py - a.y;
    let paz = pz - a.z;
    let y = pax * bax + pay * bay + paz * baz;
    let z = y - l2;
    let qx = pax * l2 - bax * y;
    let qy = pay * l2 - bay * y;
    let qz = paz * l2 - baz * y;
    let x2 = qx * qx + qy * qy + qz * qz;
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = sign_zero(rr) * rr * rr * x2;
    if sign_zero(z) * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if sign_zero(y) * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).max(0.0).sqrt() + y * rr) * il2 - r1
}

#[inline]
fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
fn smooth_intersect(a: f32, b: f32, k: f32) -> f32 {
    -smooth_union(-a, -b, k)
}

#[inline]
fn round_box(x: f32, y: f32, z: f32, hx: f32, hy: f32, hz: f32, r: f32) -> f32 {
    let qx = x.abs() - hx + r;
    let qy = y.abs() - hy + r;
    let qz = z.abs() - hz + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    let oz = qz.max(0.0);
    let outside = (ox * ox + oy * oy + oz * oz).sqrt();
    outside + qx.max(qy).max(qz).min(0.0) - r
}

#[inline]
fn triangle_2d(px: f32, py: f32, a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let edge = |p0: Vec2, p1: Vec2| -> (f32, f32) {
        let ex = p1.x - p0.x;
        let ey = p1.y - p0.y;
        let vx = px - p0.x;
        let vy = py - p0.y;
        let t = ((vx * ex + vy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let qx = vx - ex * t;
        let qy = vy - ey * t;
        (qx * qx + qy * qy, vx * ey - vy * ex)
    };
    let s = sign_zero((b.x - a.x) * (a.y - c.y) - (b.y - a.y) * (a.x - c.x));
    let (d0, c0) = edge(a, b);
    let (d1, c1) = edge(b, c);
    let (d2, c2) = edge(c, a);
    let dist_sq = d0.min(d1).min(d2);
    let inside = (s * c0).min(s * c1).min(s * c2);
    -dist_sq.sqrt() * sign_zero(inside)
}

#[derive(Debug, Clone, Copy)]
struct Aabb3 {
    min: Vec3,
    max: Vec3,
}

impl Aabb3 {
    fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    fn around(center: Vec3, r: f32) -> Self {
        Self {
            min: center - Vec3::splat(r),
            max: center + Vec3::splat(r),
        }
    }

    fn from_points(pts: &[Vec3]) -> Self {
        let mut b = Self::empty();
        for &p in pts {
            b.min = b.min.min(p);
            b.max = b.max.max(p);
        }
        b
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    fn expand(self, r: f32) -> Self {
        Self {
            min: self.min - Vec3::splat(r),
            max: self.max + Vec3::splat(r),
        }
    }
}

struct SurfaceMesh {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    indices: Vec<u32>,
}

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

fn surface_nets<F: Fn(f32, f32, f32) -> f32>(field: &F, bounds: Aabb3, cell: f32) -> SurfaceMesh {
    let origin = bounds.min - Vec3::splat(cell);
    let size = (bounds.max + Vec3::splat(cell)) - origin;
    let nx = (size.x / cell).ceil() as usize + 1;
    let ny = (size.y / cell).ceil() as usize + 1;
    let nz = (size.z / cell).ceil() as usize + 1;
    let n = [nx, ny, nz];
    let at = |i: usize, j: usize, k: usize| -> usize { i + nx * (j + ny * k) };

    let mut values = vec![0.0f32; nx * ny * nz];
    for k in 0..nz {
        let z = origin.z + k as f32 * cell;
        for j in 0..ny {
            let y = origin.y + j as f32 * cell;
            let row = at(0, j, k);
            for i in 0..nx {
                values[row + i] = field(origin.x + i as f32 * cell, y, z);
            }
        }
    }

    let cx = nx - 1;
    let cy = ny - 1;
    let cz = nz - 1;
    let cell_at = |i: usize, j: usize, k: usize| -> usize { i + cx * (j + cy * k) };
    let mut cell_vertex = vec![-1i32; cx * cy * cz];
    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut corner = [0.0f32; 8];
    let eps = cell * 0.25;

    for k in 0..cz {
        for j in 0..cy {
            for i in 0..cx {
                let mut inside = 0u32;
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
                let mut count = 0.0f32;
                for &(a, b) in &CUBE_EDGES {
                    if (corner[a] < 0.0) == (corner[b] < 0.0) {
                        continue;
                    }
                    let t = corner[a] / (corner[a] - corner[b]);
                    sx += (a & 1) as f32 + ((b & 1) as f32 - (a & 1) as f32) * t;
                    sy +=
                        ((a >> 1) & 1) as f32 + (((b >> 1) & 1) as f32 - ((a >> 1) & 1) as f32) * t;
                    sz +=
                        ((a >> 2) & 1) as f32 + (((b >> 2) & 1) as f32 - ((a >> 2) & 1) as f32) * t;
                    count += 1.0;
                }

                let mut x = origin.x + (i as f32 + sx / count) * cell;
                let mut y = origin.y + (j as f32 + sy / count) * cell;
                let mut z = origin.z + (k as f32 + sz / count) * cell;

                let mut gx = field(x + eps, y, z) - field(x - eps, y, z);
                let mut gy = field(x, y + eps, z) - field(x, y - eps, z);
                let mut gz = field(x, y, z + eps) - field(x, y, z - eps);
                let g2 = gx * gx + gy * gy + gz * gz;
                if g2 > 0.0 {
                    let step = (field(x, y, z) * 2.0 * eps) / g2;
                    x -= gx * step;
                    y -= gy * step;
                    z -= gz * step;
                    gx = field(x + eps, y, z) - field(x - eps, y, z);
                    gy = field(x, y + eps, z) - field(x, y - eps, z);
                    gz = field(x, y, z + eps) - field(x, y, z - eps);
                }
                let gl = (gx * gx + gy * gy + gz * gz).sqrt();
                let inv_gl = if gl > 1e-12 { 1.0 / gl } else { 1.0 };
                cell_vertex[cell_at(i, j, k)] = positions.len() as i32;
                positions.push(Vec3::new(x, y, z));
                normals.push(Vec3::new(gx * inv_gl, gy * inv_gl, gz * inv_gl));
            }
        }
    }

    let mut indices: Vec<u32> = Vec::new();
    const QUAD_OFFSETS: [(isize, isize); 4] = [(-1, -1), (0, -1), (0, 0), (-1, 0)];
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
                    let mut quad = [0u32; 4];
                    let mut valid = true;
                    for (qi, &(du, dw)) in QUAD_OFFSETS.iter().enumerate() {
                        let mut q = [i as isize, j as isize, k as isize];
                        q[u] += du;
                        q[w] += dw;
                        let vid = cell_vertex[cell_at(q[0] as usize, q[1] as usize, q[2] as usize)];
                        if vid < 0 {
                            valid = false;
                            break;
                        }
                        quad[qi] = vid as u32;
                    }
                    if !valid {
                        continue;
                    }
                    let [a, b, cc, d] = if v0 < 0.0 {
                        quad
                    } else {
                        [quad[0], quad[3], quad[2], quad[1]]
                    };
                    let diag_ac = positions[a as usize].distance_squared(positions[cc as usize]);
                    let diag_bd = positions[b as usize].distance_squared(positions[d as usize]);
                    if diag_ac <= diag_bd {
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

// ───────────────────────────── Shared SDF Part Utilities ─────────────────────────────

type SkinFn = Box<dyn Fn(Vec3) -> ([u16; 4], [f32; 4]) + Send + Sync>;
type FieldFn = Box<dyn Fn(f32, f32, f32) -> f32 + Send + Sync>;

struct SdfPart {
    field: FieldFn,
    bounds: Aabb3,
    cell: f32,
    frame: Mat4,
    skin: SkinFn,
    color: Option<[f32; 3]>,
}

#[derive(Clone, Copy)]
struct Metacarpal {
    meta: usize,
    heel: Vec3,
    head: Vec3,
}

fn rest_frame(rig: &RestRig, joint: usize) -> Mat4 {
    rig.bone_inverses[joint].inverse()
}

fn rigid_part(
    rig: &RestRig,
    joint: usize,
    field: FieldFn,
    bounds: Aabb3,
    cell: f32,
    color: Option<[f32; 3]>,
) -> SdfPart {
    let j = joint as u16;
    SdfPart {
        field,
        bounds,
        cell,
        frame: rest_frame(rig, joint),
        skin: Box::new(move |_| ([j, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])),
        color,
    }
}

fn distance_to_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let denom = ab.length_squared();
    let t = if denom > 1e-12 {
        ((p - a).dot(ab) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * t)
}

fn eval_palm_skin(p: Vec3, bones: &[Metacarpal; 4], falloff: f32) -> ([u16; 4], [f32; 4]) {
    let mut dists = [0.0f32; 4];
    let mut nearest = f32::INFINITY;
    for i in 0..4 {
        dists[i] = distance_to_segment(p, bones[i].heel, bones[i].head);
        nearest = nearest.min(dists[i]);
    }
    let mut ws = [0.0f32; 4];
    let mut sum = 0.0f32;
    let inv_f = 1.0 / falloff;
    for i in 0..4 {
        let d = (dists[i] - nearest) * inv_f;
        ws[i] = (-d * d).exp();
        sum += ws[i];
    }
    let mut js = [0u16; 4];
    let inv_s = if sum > 0.0 { 1.0 / sum } else { 1.0 };
    for i in 0..4 {
        js[i] = bones[i].meta as u16;
        ws[i] *= inv_s;
    }
    (js, ws)
}

fn blend_skin(from: ([u16; 4], [f32; 4]), to_joint: u16, t: f32) -> ([u16; 4], [f32; 4]) {
    let mut pairs: Vec<(u16, f32)> = Vec::with_capacity(5);
    let omt = 1.0 - t;
    for k in 0..4 {
        let w = from.1[k] * omt;
        if w > 0.0 {
            if let Some(slot) = pairs.iter_mut().find(|(j, _)| *j == from.0[k]) {
                slot.1 += w;
            } else {
                pairs.push((from.0[k], w));
            }
        }
    }
    if t > 0.0 {
        if let Some(slot) = pairs.iter_mut().find(|(j, _)| *j == to_joint) {
            slot.1 += t;
        } else {
            pairs.push((to_joint, t));
        }
    }
    pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
    pairs.truncate(4);
    let sum: f32 = pairs.iter().map(|(_, w)| *w).sum();
    let mut js = [0u16; 4];
    let mut ws = [0.0f32; 4];
    let inv = if sum > 0.0 { 1.0 / sum } else { 1.0 };
    for (k, &(j, w)) in pairs.iter().enumerate() {
        js[k] = j;
        ws[k] = w * inv;
    }
    (js, ws)
}

fn merge_parts(parts: Vec<SdfPart>) -> SkinnedHandMesh {
    let colored = parts.iter().all(|p| p.color.is_some());

    #[cfg(not(target_family = "wasm"))]
    let meshed: Vec<SurfaceMesh> = parts
        .par_iter()
        .map(|part| surface_nets(&part.field, part.bounds, part.cell))
        .collect();
    #[cfg(target_family = "wasm")]
    let meshed: Vec<SurfaceMesh> = parts
        .iter()
        .map(|part| surface_nets(&part.field, part.bounds, part.cell))
        .collect();

    let total_verts: usize = meshed.iter().map(|m| m.positions.len()).sum();
    let total_indices: usize = meshed.iter().map(|m| m.indices.len()).sum();
    let mut positions = Vec::with_capacity(total_verts);
    let mut normals = Vec::with_capacity(total_verts);
    let mut colors = if colored {
        Some(Vec::with_capacity(total_verts))
    } else {
        None
    };
    let mut skin_joints = Vec::with_capacity(total_verts);
    let mut skin_weights = Vec::with_capacity(total_verts);
    let mut indices = Vec::with_capacity(total_indices);

    let mut vertex_base = 0u32;
    for (part, mesh) in parts.iter().zip(meshed.iter()) {
        let rot = Mat3::from_mat4(part.frame);
        for v in 0..mesh.positions.len() {
            let p_local = mesh.positions[v];
            let (js, ws) = (part.skin)(p_local);
            skin_joints.push(js);
            skin_weights.push(ws);
            positions.push(part.frame.transform_point3(p_local));
            normals.push((rot * mesh.normals[v]).normalize_or_zero());
            if let (Some(cols), Some(c)) = (&mut colors, part.color) {
                cols.push(c);
            }
        }
        for &idx in &mesh.indices {
            indices.push(idx + vertex_base);
        }
        vertex_base += mesh.positions.len() as u32;
    }

    SkinnedHandMesh {
        positions,
        normals,
        colors,
        skin_joints,
        skin_weights,
        indices,
        morph_positions: None,
        morph_normals: None,
    }
}

// ───────────────────────────── Style 1: Realistic + Boniness Morph ─────────────────────────────

#[inline]
fn bell(distance: f32, width: f32) -> f32 {
    let t = distance / width;
    (-t * t).exp()
}

fn joint_relief(joint: usize, distance: f32) -> f32 {
    let child = CHILD[joint];
    if child >= 0 && CHILD[child as usize] < 0 {
        0.62 * bell(distance + 1.0, 6.0)
    } else {
        bell(distance + 1.5, 8.0)
    }
}

fn finger_offset(p: Vec3, joint: usize, rig: &RestRig) -> Vec3 {
    let child = CHILD[joint] as usize;
    let proximal = PARENT[PARENT[joint] as usize] == WRIST as i8;
    let length = rig.local_offsets[child].length() * 1000.0;
    let along = -p.z;
    let dorsal = smoothstep(p.y, 0.0, 5.0);
    let fade = if proximal {
        smoothstep(along / length.max(1e-6), 0.1, 0.6)
    } else {
        1.0
    };
    let base = if proximal {
        0.0
    } else {
        joint_relief(joint, along)
    };
    let end = if CHILD[child] < 0 {
        0.0
    } else {
        joint_relief(child, along - length)
    };
    let ridge = base + end;
    let side = 0.055 * p.x * ridge * smoothstep(p.y, -4.0, 1.0);
    let plane = 0.85 * smoothstep(p.x.abs(), 0.0, 6.0) - 0.55;
    Vec3::new(side, dorsal * (plane * fade + 1.85 * ridge), 0.0)
}

fn palm_relief(p: Vec3, heads: &[Vec3; 4]) -> f32 {
    let along = -p.z;
    let palm = smoothstep(along, 0.0, 45.0) * (1.0 - smoothstep(along, 84.0, 116.0));
    let hollow = 4.5 * bell(p.x, 15.0) * bell(along - 56.0, 22.0) * smoothstep(-p.y, 12.0, 23.0);
    let mut relief = -2.0 * palm * smoothstep(p.y, -12.0, 5.0);
    for head in heads {
        let t = p.z / head.z;
        let back = smoothstep(p.y - head.y, 2.0, 11.0);
        let across = p.x - head.x * (0.28 + 0.72 * t);
        let tendon = smoothstep(t, 0.02, 0.47) * (1.0 - smoothstep(t, 0.82, 1.08));
        let knuckle = bell(along + head.z, 10.0);
        relief += back * (3.4 * tendon * bell(across, 4.5) + 5.4 * knuckle * bell(across, 8.0));
    }
    hollow + relief
}

/// Build the Realistic hand asset with `boniness` morph target and Thenar bone rebinding.
pub fn build_realistic_asset(base: &HandAsset) -> HandAsset {
    let rig = &base.rig;
    let mut heads = [Vec3::ZERO; 4];
    for (i, &finger) in LONG_FINGERS.iter().enumerate() {
        let joint = finger.chain()[1];
        heads[i] = rig.bone_inverses[WRIST].transform_point3(rig.positions[joint]) * 1000.0;
    }

    let dorsal = rig.quaternions[WRIST] * Vec3::Y;
    let mut skin_joints = base.mesh.skin_joints.clone();
    let mut morph_positions = Vec::with_capacity(base.mesh.positions.len());

    for (v, &point) in base.mesh.positions.iter().enumerate() {
        let local_w = rig.bone_inverses[WRIST].transform_point3(point) * 1000.0;
        let mut offset = dorsal * palm_relief(local_w, &heads);
        for k in 0..INFLUENCES {
            let weight = base.mesh.skin_weights[v][k];
            if weight <= 0.0 {
                break;
            }
            let joint = base.mesh.skin_joints[v][k] as usize;
            if joint == THUMB_METACARPAL {
                skin_joints[v][k] = THENAR_JOINT_INDEX as u16;
            }
            if joint >= HAND_JOINT_COUNT || PARENT[joint] <= WRIST as i8 || CHILD[joint] < 0 {
                continue;
            }
            let local_j = rig.bone_inverses[joint].transform_point3(point) * 1000.0;
            let f_off = finger_offset(local_j, joint, rig);
            offset += (rig.quaternions[joint] * f_off) * weight;
        }
        morph_positions.push(point + offset * 0.001);
    }

    let morph_normals = compute_vertex_normals(&morph_positions, &base.mesh.indices);
    HandAsset {
        rig: base.rig.clone(),
        mesh: SkinnedHandMesh {
            positions: base.mesh.positions.clone(),
            normals: base.mesh.normals.clone(),
            colors: None,
            skin_joints,
            skin_weights: base.mesh.skin_weights.clone(),
            indices: base.mesh.indices.clone(),
            morph_positions: Some(morph_positions),
            morph_normals: Some(morph_normals),
        },
    }
}

// ───────────────────────────── Style 2: Doll (BJD) ─────────────────────────────

mod doll_const {
    pub const FINGER_SLIM: f32 = 0.88;
    pub const BALL: f32 = 0.72;
    pub const GAP: f32 = 0.42;
    pub const BEVEL: f32 = 0.22;
    pub const CLEARANCE: f32 = 0.07;
    pub const EDGE: f32 = 0.3;
    pub const RIM: f32 = 0.0016;
    pub const FLAT: f32 = 0.9;
    pub const THUMB_BASE_GIRTH: f32 = 0.68;
    pub const KNUCKLE: f32 = 0.85;
    pub const HEEL_SWELL: f32 = 1.08;
    pub const PALM_FLAT: f32 = 1.0;
    pub const PALM_BLEND: f32 = 0.014;
    pub const HEEL: f32 = 0.6;
    pub const PALM_SKIN_FALLOFF: f32 = 0.008;
    pub const FOREARM_LENGTH: f32 = 0.032;
    pub const FOREARM_FLARE: f32 = 1.1;
    pub const FOREARM_END_ROUND: f32 = 0.6;
    pub const CELL: f32 = 0.0009;
    pub const PALM_CELL: f32 = 0.0011;
}

fn doll_forearm_section(girth: &[Girth; HAND_JOINT_COUNT]) -> (f32, f32) {
    let palm_half_width: f32 = LONG_FINGERS
        .iter()
        .map(|f| doll_const::KNUCKLE * girth[f.chain()[0]].end)
        .sum();
    (palm_half_width * 0.55, palm_half_width * 0.33)
}

/// Build the BJD ball-jointed doll hand asset via SDF + Surface Nets.
pub fn build_doll_asset(base: &HandAsset) -> HandAsset {
    use doll_const::*;
    let rig = &base.rig;
    let measured = measure_girth(base);
    let girth = |j: usize| -> Girth {
        let scale = FINGER_SLIM
            * if j == THUMB_METACARPAL {
                THUMB_BASE_GIRTH
            } else {
                1.0
            };
        Girth {
            start: scale * measured[j].start,
            end: scale * measured[j].end,
            thickness: measured[j].thickness,
            reach: measured[j].reach,
        }
    };
    let ball = |j: usize| -> f32 {
        let p = PARENT[j] as usize;
        BALL * girth(j).start.min(girth(p).end)
    };

    let mut parts: Vec<SdfPart> = Vec::with_capacity(38);

    for finger in FINGERS {
        let chain = finger.chain();
        let segments = if finger == Finger::Thumb {
            &chain[..chain.len() - 1]
        } else {
            &chain[1..chain.len() - 1]
        };
        for (k, &j) in segments.iter().enumerate() {
            let next = segments.get(k + 1).copied();
            let g = girth(j);
            let start_ball = ball(j);
            let end_ball = next.map(ball);
            let reach = if next.is_none() { Some(g.reach) } else { None };

            // Joint ball
            parts.push(rigid_part(
                rig,
                j,
                Box::new(move |x, y, z| (x * x + y * y + z * z).sqrt() - start_ball),
                Aabb3::around(Vec3::ZERO, start_ball),
                CELL,
                None,
            ));

            // Phalanx shell
            let end = rig.local_offsets[CHILD[j] as usize];
            let length = end.length();
            let dir = end / length.max(1e-8);
            let tip = dir
                * match reach {
                    Some(r) => r - g.end,
                    None => length,
                };
            let tip_flat = Vec3::new(tip.x, tip.y / FLAT, tip.z);
            let start_cut = GAP * start_ball;
            let start_cup = start_ball * (1.0 + CLEARANCE);
            let end_cut = end_ball.map_or(f32::INFINITY, |b| length - GAP * b);
            let end_cup = end_ball.map_or(0.0, |b| b * (1.0 + CLEARANCE));
            let edge = EDGE * start_ball;
            let has_end = end_ball.is_some();
            let r_max = g.start.max(g.end);
            let bounds = Aabb3::around(Vec3::ZERO, r_max).union(Aabb3::around(tip, r_max));

            parts.push(rigid_part(
                rig,
                j,
                Box::new(move |x, y, z| {
                    let along = x * dir.x + y * dir.y + z * dir.z;
                    let mut d =
                        round_cone(x, y / FLAT, z, Vec3::ZERO, tip_flat, g.start, g.end) * FLAT;
                    d = smooth_intersect(d, start_cut - BEVEL * y - along, edge);
                    d = smooth_intersect(d, start_cup - (x * x + y * y + z * z).sqrt(), RIM);
                    if has_end {
                        d = smooth_intersect(d, along - end_cut - BEVEL * y, edge);
                        let dx = x - end.x;
                        let dy = y - end.y;
                        let dz = z - end.z;
                        d = smooth_intersect(
                            d,
                            end_cup - (dx * dx + dy * dy + dz * dz).sqrt(),
                            RIM,
                        );
                    }
                    d
                }),
                bounds,
                CELL,
                None,
            ));
        }
    }

    // Palm part (wrist space)
    {
        let to_wrist = rig.bone_inverses[WRIST];
        let local = |j: usize| to_wrist.transform_point3(rig.positions[j]);
        let flat = |v: Vec3| Vec3::new(v.x, v.y / PALM_FLAT, v.z);

        let mut palm_bones: [(Metacarpal, Vec3, Vec3, f32, f32); 4] = [(
            Metacarpal {
                meta: 0,
                heel: Vec3::ZERO,
                head: Vec3::ZERO,
            },
            Vec3::ZERO,
            Vec3::ZERO,
            0.0,
            0.0,
        ); 4];
        let mut meta_arr = [Metacarpal {
            meta: 0,
            heel: Vec3::ZERO,
            head: Vec3::ZERO,
        }; 4];
        let mut bounds = Aabb3::empty();

        for (i, &f) in LONG_FINGERS.iter().enumerate() {
            let meta = f.chain()[0];
            let prox = f.chain()[1];
            let base_p = local(meta);
            let head = local(prox);
            let dir = (head - base_p).normalize_or_zero();
            let radius = KNUCKLE * measured[meta].end;
            let heel = base_p.lerp(Vec3::ZERO, HEEL);
            let knuckle = head - dir * (GAP * ball(prox));
            let cup = ball(prox) * (1.0 + CLEARANCE);
            let mc = Metacarpal { meta, heel, head };
            meta_arr[i] = mc;
            palm_bones[i] = (mc, flat(heel), flat(knuckle), radius, cup);
            bounds = bounds
                .union(Aabb3::around(head, radius * 2.0))
                .union(Aabb3::around(heel, radius * 2.2));
        }

        let cmc = local(THUMB_METACARPAL);
        let web_from = flat(palm_bones[0].0.heel);
        let web_to = flat(cmc);
        let web_radius = palm_bones[0].3 * HEEL_SWELL;
        let web_cup = ball(THUMB_METACARPAL) * (1.0 + CLEARANCE);
        let wrist_ball = BALL * doll_forearm_section(&measured).1;
        let wrist_cup = wrist_ball * (1.0 + CLEARANCE);
        bounds = bounds.union(Aabb3::around(cmc, web_radius * 2.0));

        parts.push(SdfPart {
            field: Box::new(move |x, y, z| {
                let fy = y / PALM_FLAT;
                let mut d = f32::INFINITY;
                for &(_, f_heel, f_knuckle, radius, _) in &palm_bones {
                    d = smooth_union(
                        d,
                        round_cone(x, fy, z, f_heel, f_knuckle, radius * HEEL_SWELL, radius),
                        PALM_BLEND,
                    );
                }
                d = smooth_union(
                    d,
                    round_cone(x, fy, z, web_from, web_to, web_radius, web_radius * 0.8),
                    PALM_BLEND,
                );
                d *= PALM_FLAT;
                for &(mc, _, _, _, cup) in &palm_bones {
                    let dx = x - mc.head.x;
                    let dy = y - mc.head.y;
                    let dz = z - mc.head.z;
                    d = smooth_intersect(d, cup - (dx * dx + dy * dy + dz * dz).sqrt(), RIM);
                }
                let dx = x - cmc.x;
                let dy = y - cmc.y;
                let dz = z - cmc.z;
                d = smooth_intersect(d, web_cup - (dx * dx + dy * dy + dz * dz).sqrt(), RIM);
                smooth_intersect(d, wrist_cup - (x * x + y * y + z * z).sqrt(), RIM)
            }),
            bounds,
            cell: PALM_CELL,
            frame: rest_frame(rig, WRIST),
            skin: Box::new(move |p| eval_palm_skin(p, &meta_arr, PALM_SKIN_FALLOFF)),
            color: None,
        });
    }

    // Wrist ball + forearm stub
    {
        let (half_w, half_t) = doll_forearm_section(&measured);
        let w_ball = BALL * half_t;
        parts.push(rigid_part(
            rig,
            WRIST,
            Box::new(move |x, y, z| (x * x + y * y + z * z).sqrt() - w_ball),
            Aabb3::around(Vec3::ZERO, w_ball),
            CELL,
            None,
        ));

        let start = GAP * w_ball;
        let cup = w_ball * (1.0 + CLEARANCE);
        let edge = EDGE * w_ball;
        let a = Vec3::ZERO;
        let b = Vec3::new(0.0, 0.0, FOREARM_LENGTH * 2.0);
        let aspect = half_w / half_t.max(1e-6);
        let bounds = Aabb3 {
            min: Vec3::new(-half_w * 1.2, -half_t * 1.2, 0.0),
            max: Vec3::new(half_w * 1.2, half_t * 1.2, FOREARM_LENGTH * 1.1),
        };
        parts.push(rigid_part(
            rig,
            WRIST,
            Box::new(move |x, y, z| {
                let mut d = round_cone(x / aspect, y, z, a, b, half_t, half_t * FOREARM_FLARE);
                d = smooth_intersect(d, start - z, edge);
                d = smooth_intersect(d, z - FOREARM_LENGTH, FOREARM_END_ROUND * half_t);
                smooth_intersect(d, cup - (x * x + y * y + z * z).sqrt(), RIM)
            }),
            bounds,
            PALM_CELL,
            None,
        ));
    }

    HandAsset {
        rig: base.rig.clone(),
        mesh: merge_parts(parts),
    }
}

// ───────────────────────────── Style 3: Planar (Block Hand) ─────────────────────────────

/// 4-region sRGB vertex colors for the Planar block hand style.
pub const PLANAR_COLOR_FINGER: [f32; 3] = [
    0xf3 as f32 / 255.0,
    0xea as f32 / 255.0,
    0xd3 as f32 / 255.0,
];
pub const PLANAR_COLOR_PALM: [f32; 3] = [
    0xc9 as f32 / 255.0,
    0xdf as f32 / 255.0,
    0xee as f32 / 255.0,
];
pub const PLANAR_COLOR_THENAR: [f32; 3] = [
    0xef as f32 / 255.0,
    0xc6 as f32 / 255.0,
    0xd6 as f32 / 255.0,
];
pub const PLANAR_COLOR_FOREARM: [f32; 3] = [
    0xe3 as f32 / 255.0,
    0xec as f32 / 255.0,
    0xbd as f32 / 255.0,
];

mod planar_const {
    pub const FINGER_SLIM: f32 = 0.9;
    pub const GAP: f32 = 0.16;
    pub const ROUND: f32 = 0.4;
    pub const THENAR_EDGE: f32 = 0.15;
    pub const THENAR_EMBED: f32 = 0.05;
    pub const PALM_THICK: f32 = 0.8;
    pub const HEEL_DISTANCE: f32 = 0.006;
    pub const HEEL_NARROW: f32 = 0.88;
    pub const PALM_SKIN_FALLOFF: f32 = 0.014;
    pub const FOREARM_START: f32 = 0.003;
    pub const FOREARM_LENGTH: f32 = 0.04;
    pub const FOREARM_WIDTH: f32 = 0.55;
    pub const FOREARM_THICK: f32 = 0.36;
    pub const FOREARM_FLARE: f32 = 1.12;
    pub const CELL: f32 = 0.0009;
    pub const PALM_CELL: f32 = 0.0011;
}

#[derive(Clone, Copy)]
struct BlockSpec {
    from: Vec3,
    to: Vec3,
    up: Vec3,
    width: [f32; 2],
    thickness: [f32; 2],
}

impl BlockSpec {
    fn eval(&self, x: f32, y: f32, z: f32) -> f32 {
        let diff = self.to - self.from;
        let length = diff.length().max(1e-8);
        let axis = diff / length;
        let v = (self.up - axis * self.up.dot(axis)).normalize_or_zero();
        let u = axis.cross(v);
        let round = planar_const::ROUND * self.width[0].min(self.thickness[0]);
        let px = x - self.from.x;
        let py = y - self.from.y;
        let pz = z - self.from.z;
        let along = px * axis.x + py * axis.y + pz * axis.z;
        let t = (along / length).clamp(0.0, 1.0);
        let hw = self.width[0] + (self.width[1] - self.width[0]) * t;
        let ht = self.thickness[0] + (self.thickness[1] - self.thickness[0]) * t;
        let pu = px * u.x + py * u.y + pz * u.z;
        let pv = px * v.x + py * v.y + pz * v.z;
        round_box(pu, pv, along - length * 0.5, hw, ht, length * 0.5, round)
    }

    fn bounds(&self) -> Aabb3 {
        let r = self.width[0]
            .max(self.width[1])
            .max(self.thickness[0])
            .max(self.thickness[1])
            * 1.5;
        Aabb3::around(self.from, r).union(Aabb3::around(self.to, r))
    }
}

/// Build the Planar block hand asset with 4-region sRGB vertex colors.
pub fn build_planar_asset(base: &HandAsset) -> HandAsset {
    use planar_const::*;
    let rig = &base.rig;
    let girth = measure_girth(base);
    let to_wrist = rig.bone_inverses[WRIST];
    let local = |j: usize| to_wrist.transform_point3(rig.positions[j]);

    // Palm layout
    let axis = local(Finger::Middle.chain()[1]).normalize_or_zero();
    let up = (Vec3::Y - axis * Vec3::Y.dot(axis)).normalize_or_zero();
    let at_heel = |p: Vec3| p + axis * (HEEL_DISTANCE - p.dot(axis));

    let mut metacarpals = [Metacarpal {
        meta: 0,
        heel: Vec3::ZERO,
        head: Vec3::ZERO,
    }; 4];
    let mut knuckles = [Vec3::ZERO; 4];
    for (i, &f) in LONG_FINGERS.iter().enumerate() {
        let meta = f.chain()[0];
        let prox = f.chain()[1];
        let head = local(prox);
        let knuckle = head
            - (head - local(meta)).normalize_or_zero()
                * (GAP * FINGER_SLIM * girth[prox].thickness);
        metacarpals[i] = Metacarpal {
            meta,
            heel: at_heel(knuckle),
            head,
        };
        knuckles[i] = knuckle;
    }
    let first = knuckles[0];
    let last = knuckles[3];
    let mut radial = first - last;
    radial = (radial - axis * radial.dot(axis) - up * radial.dot(up)).normalize_or_zero();
    let palm_width = first.distance(last) * 0.5 + girth[Finger::Index.chain()[0]].end;
    let heel = at_heel((first + last) * 0.5);
    let palm_thick = PALM_THICK
        * metacarpals
            .iter()
            .map(|m| girth[m.meta].thickness)
            .fold(0.0f32, f32::max);
    let reach = knuckles
        .iter()
        .map(|k| k.dot(axis))
        .fold(f32::NEG_INFINITY, f32::max);
    let palm_block = BlockSpec {
        from: heel,
        to: heel + axis * (reach - heel.dot(axis)),
        up,
        width: [HEEL_NARROW * palm_width, palm_width],
        thickness: [palm_thick, palm_thick],
    };
    let mut cut = up.cross(last - first).normalize_or_zero();
    if cut.dot(axis) < 0.0 {
        cut = -cut;
    }
    let palm_round = ROUND * palm_width.min(palm_thick);

    let eval_palm_sdf = move |x: f32, y: f32, z: f32| -> f32 {
        smooth_intersect(
            palm_block.eval(x, y, z),
            (x - first.x) * cut.x + (y - first.y) * cut.y + (z - first.z) * cut.z,
            palm_round,
        )
    };

    let mut parts: Vec<SdfPart> = Vec::with_capacity(20);

    for finger in FINGERS {
        let chain = finger.chain();
        let segments = if finger == Finger::Thumb {
            &chain[..chain.len() - 1]
        } else {
            &chain[1..chain.len() - 1]
        };
        for &j in segments {
            if j == THUMB_METACARPAL {
                // Thenar triangular slab
                let child = CHILD[j] as usize;
                let cmc = local(j);
                let mcp = local(child);
                let thumb = mcp
                    - (mcp - cmc).normalize_or_zero()
                        * (GAP * FINGER_SLIM * girth[child].thickness);
                let length = palm_block.from.distance(palm_block.to).max(1e-8);
                let embed = THENAR_EMBED * palm_thick;
                let inset = palm_round * (1.0 - std::f32::consts::FRAC_1_SQRT_2) + embed;
                let start = palm_block.from + radial * (palm_block.width[0] - inset)
                    - up * (palm_thick - inset);
                let direction = (palm_block.to - palm_block.from) / length
                    + radial * ((palm_block.width[1] - palm_block.width[0]) / length);
                let end = -(start - knuckles[0]).dot(cut) / direction.dot(cut);
                let heel_corner = start + direction * palm_round;
                let knuckle_corner = start + direction * (end - palm_round);

                let e1 = (knuckle_corner - heel_corner).normalize_or_zero();
                let normal = e1.cross(thumb - heel_corner).normalize_or_zero();
                let e2 = normal.cross(e1);
                let to_2d = move |p: Vec3| -> Vec2 {
                    let d = p - heel_corner;
                    Vec2::new(d.dot(e1), d.dot(e2))
                };
                let a = to_2d(heel_corner);
                let b = to_2d(knuckle_corner);
                let c = to_2d(thumb);
                let base_edge = b - a;
                let side_fn = move |q: Vec2| (q.x - a.x) * base_edge.y - (q.y - a.y) * base_edge.x;
                let apex = side_fn(c);
                let toward_thumb = move |q: Vec2| (side_fn(q) / apex).clamp(0.0, 1.0);
                let edge_half = THENAR_EDGE * palm_thick;
                let thumb_half = FINGER_SLIM * girth[child].thickness;

                let bounds = Aabb3::from_points(&[heel_corner, knuckle_corner, thumb])
                    .expand(thumb_half * 1.5);
                let j_u16 = j as u16;
                parts.push(SdfPart {
                    field: Box::new(move |x, y, z| {
                        let dx = x - heel_corner.x;
                        let dy = y - heel_corner.y;
                        let dz = z - heel_corner.z;
                        let q = Vec2::new(
                            dx * e1.x + dy * e1.y + dz * e1.z,
                            dx * e2.x + dy * e2.y + dz * e2.z,
                        );
                        let half = edge_half + (thumb_half - edge_half) * toward_thumb(q);
                        let round = ROUND * half;
                        let in_plane = triangle_2d(q.x, q.y, a, b, c) + round;
                        let across =
                            (dx * normal.x + dy * normal.y + dz * normal.z).abs() - half + round;
                        let slab = in_plane.max(across).min(0.0)
                            + (in_plane.max(0.0).powi(2) + across.max(0.0).powi(2)).sqrt()
                            - round;
                        slab.max(-(eval_palm_sdf(x, y, z) + embed))
                    }),
                    bounds,
                    cell: CELL,
                    frame: rest_frame(rig, WRIST),
                    skin: Box::new(move |p| {
                        let w = toward_thumb(to_2d(p));
                        let t = w * w * (3.0 - 2.0 * w);
                        blend_skin(eval_palm_skin(p, &metacarpals, PALM_SKIN_FALLOFF), j_u16, t)
                    }),
                    color: Some(PLANAR_COLOR_THENAR),
                });
            } else {
                // Phalanx block
                let g = girth[j];
                let child = CHILD[j] as usize;
                let offset = rig.local_offsets[child];
                let dir = offset.normalize_or_zero();
                let is_tip = CHILD[child] < 0;
                let end_at = if is_tip {
                    g.reach
                } else {
                    offset.length() - GAP * FINGER_SLIM * girth[child].thickness
                };
                let ratio = if g.start > 1e-8 { g.end / g.start } else { 1.0 };
                let block = BlockSpec {
                    from: dir * (GAP * FINGER_SLIM * g.thickness),
                    to: dir * end_at,
                    up: Vec3::Y,
                    width: [FINGER_SLIM * g.start, FINGER_SLIM * g.end],
                    thickness: [FINGER_SLIM * g.thickness, FINGER_SLIM * g.thickness * ratio],
                };
                parts.push(rigid_part(
                    rig,
                    j,
                    Box::new(move |x, y, z| block.eval(x, y, z)),
                    block.bounds(),
                    CELL,
                    Some(PLANAR_COLOR_FINGER),
                ));
            }
        }
    }

    // Palm block
    parts.push(SdfPart {
        field: Box::new(eval_palm_sdf),
        bounds: palm_block.bounds(),
        cell: PALM_CELL,
        frame: rest_frame(rig, WRIST),
        skin: Box::new(move |p| eval_palm_skin(p, &metacarpals, PALM_SKIN_FALLOFF)),
        color: Some(PLANAR_COLOR_PALM),
    });

    // Forearm block
    let f_width = FOREARM_WIDTH * palm_width;
    let f_thick = FOREARM_THICK * palm_width;
    let forearm_block = BlockSpec {
        from: Vec3::new(0.0, 0.0, FOREARM_START),
        to: Vec3::new(0.0, 0.0, FOREARM_START + FOREARM_LENGTH),
        up: Vec3::Y,
        width: [f_width, FOREARM_FLARE * f_width],
        thickness: [f_thick, FOREARM_FLARE * f_thick],
    };
    parts.push(rigid_part(
        rig,
        WRIST,
        Box::new(move |x, y, z| forearm_block.eval(x, y, z)),
        forearm_block.bounds(),
        PALM_CELL,
        Some(PLANAR_COLOR_FOREARM),
    ));

    HandAsset {
        rig: base.rig.clone(),
        mesh: merge_parts(parts),
    }
}

/// Lazy cache of all three derived hand body styles (`Realistic`, `Doll`, `Planar`).
#[derive(Debug, Clone)]
pub struct HandBodies {
    base: HandAsset,
    realistic: Option<HandAsset>,
    doll: Option<HandAsset>,
    planar: Option<HandAsset>,
}

impl HandBodies {
    pub fn new(base: HandAsset) -> Self {
        Self {
            base,
            realistic: None,
            doll: None,
            planar: None,
        }
    }

    /// Access the unmodified base hand asset (used by M2 photo fitting and girth queries).
    pub fn base(&self) -> &HandAsset {
        &self.base
    }

    /// Retrieve or lazily build the hand asset for `style`.
    pub fn get(&mut self, style: HandStyle) -> &HandAsset {
        match style {
            HandStyle::Realistic => self
                .realistic
                .get_or_insert_with(|| build_realistic_asset(&self.base)),
            HandStyle::Doll => self
                .doll
                .get_or_insert_with(|| build_doll_asset(&self.base)),
            HandStyle::Planar => self
                .planar
                .get_or_insert_with(|| build_planar_asset(&self.base)),
        }
    }
}

// ───────────────────────────── Parametric Poses & 16 Presets ─────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct FingerParams {
    pub base: f32,
    pub curl: f32,
    pub spread: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct ThumbParams {
    pub across: f32,
    pub lift: f32,
    pub curl: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PoseParams {
    pub thumb: ThumbParams,
    pub index: FingerParams,
    pub middle: FingerParams,
    pub ring: FingerParams,
    pub pinky: FingerParams,
}

const DIP_COUPLING: f32 = 0.7;
const THUMB_MCP_SHARE: f32 = 0.55;

/// Convert high-level parametric finger controls (degrees) into the 23-DOF angle array (radians).
pub fn angles_from_params(params: &PoseParams) -> HandAngles {
    let mut angles = rest_angles();
    let mut set = |joint: usize, k: usize, degrees: f32| {
        if let Some(off) = angle_offset(joint) {
            angles[off + k] = degrees * DEG_TO_RAD;
        }
    };

    let long_specs: [(Finger, FingerParams, f32, f32); 4] = [
        (Finger::Index, params.index, 0.0, 1.0),
        (Finger::Middle, params.middle, 0.0, 0.25),
        (Finger::Ring, params.ring, 0.08, -1.0),
        (Finger::Pinky, params.pinky, 0.16, -1.0),
    ];
    for (finger, p, cup, spread_sign) in long_specs {
        let chain = finger.chain();
        if cup > 0.0 {
            set(chain[0], 0, p.base * cup);
        }
        set(chain[1], 0, p.base);
        set(chain[1], 1, p.spread * spread_sign);
        set(chain[2], 0, p.curl);
        set(chain[3], 0, p.curl * DIP_COUPLING);
    }

    let t = params.thumb;
    let tc = Finger::Thumb.chain();
    set(tc[0], 0, t.lift);
    set(tc[0], 1, t.across);
    set(tc[1], 0, t.curl * THUMB_MCP_SHARE);
    set(tc[2], 0, t.curl);
    angles
}

#[derive(Debug, Clone, Copy)]
pub struct HandPreset {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub params: PoseParams,
}

const fn fp(base: f32, curl: f32, spread: f32) -> FingerParams {
    FingerParams { base, curl, spread }
}

const fn tp(across: f32, lift: f32, curl: f32) -> ThumbParams {
    ThumbParams { across, lift, curl }
}

const FIST_THUMB: ThumbParams = tp(5.0, 10.0, 84.5);
const VICTORY_THUMB: ThumbParams = tp(35.5, 3.5, 90.0);
const MIDDLE_RING_THUMB: ThumbParams = tp(23.0, 2.0, 89.0);
const FIST_INDEX: FingerParams = fp(86.0, 100.0, 0.0);
const FIST_MIDDLE: FingerParams = fp(90.0, 100.0, 0.0);
const FIST_RING: FingerParams = fp(92.0, 100.0, 0.0);
const FIST_PINKY: FingerParams = fp(94.0, 100.0, 0.0);

/// All 16 standard HandRef pose presets with localized Chinese & English names.
pub const HAND_PRESETS: [HandPreset; 16] = [
    HandPreset {
        id: "relaxed",
        name_zh: "放松",
        name_en: "Relaxed",
        params: PoseParams {
            thumb: tp(4.0, 6.0, 14.0),
            index: fp(10.0, 16.0, 3.0),
            middle: fp(14.0, 22.0, 1.0),
            ring: fp(18.0, 28.0, 2.0),
            pinky: fp(22.0, 34.0, 5.0),
        },
    },
    HandPreset {
        id: "open",
        name_zh: "张开",
        name_en: "Open",
        params: PoseParams {
            thumb: tp(-22.0, -6.0, -6.0),
            index: fp(-6.0, 0.0, 14.0),
            middle: fp(-6.0, 0.0, 14.0),
            ring: fp(-6.0, 0.0, 14.0),
            pinky: fp(-6.0, 0.0, 14.0),
        },
    },
    HandPreset {
        id: "flat",
        name_zh: "并拢",
        name_en: "Flat",
        params: PoseParams {
            thumb: tp(6.0, -8.0, 0.0),
            index: fp(0.0, 0.0, -3.0),
            middle: fp(0.0, 0.0, -3.0),
            ring: fp(0.0, 0.0, -3.0),
            pinky: fp(0.0, 0.0, -3.0),
        },
    },
    HandPreset {
        id: "fist",
        name_zh: "握拳",
        name_en: "Fist",
        params: PoseParams {
            thumb: FIST_THUMB,
            index: FIST_INDEX,
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "point",
        name_zh: "指向",
        name_en: "Point",
        params: PoseParams {
            thumb: MIDDLE_RING_THUMB,
            index: fp(0.0, 0.0, 2.0),
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "victory",
        name_zh: "剪刀手",
        name_en: "Victory",
        params: PoseParams {
            thumb: VICTORY_THUMB,
            index: fp(0.0, 0.0, 10.0),
            middle: fp(0.0, 0.0, 8.0),
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "ok",
        name_zh: "OK",
        name_en: "OK",
        params: PoseParams {
            thumb: tp(35.0, 12.0, -4.0),
            index: fp(42.0, 55.0, 0.0),
            middle: fp(10.0, 12.0, 6.0),
            ring: fp(14.0, 16.0, 8.0),
            pinky: fp(18.0, 20.0, 12.0),
        },
    },
    HandPreset {
        id: "thumbs-up",
        name_zh: "点赞",
        name_en: "Like",
        params: PoseParams {
            thumb: tp(-12.0, 4.0, -10.0),
            index: FIST_INDEX,
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "rock",
        name_zh: "摇滚",
        name_en: "Rock",
        params: PoseParams {
            thumb: MIDDLE_RING_THUMB,
            index: fp(0.0, 0.0, 6.0),
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: fp(0.0, 0.0, 10.0),
        },
    },
    HandPreset {
        id: "gun",
        name_zh: "手枪",
        name_en: "Gun",
        params: PoseParams {
            thumb: tp(-16.0, 0.0, 0.0),
            index: fp(0.0, 0.0, 0.0),
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "call",
        name_zh: "六",
        name_en: "Call me",
        params: PoseParams {
            thumb: tp(-20.0, 0.0, -4.0),
            index: FIST_INDEX,
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: fp(0.0, 0.0, 16.0),
        },
    },
    HandPreset {
        id: "pinch",
        name_zh: "捏取",
        name_en: "Pinch",
        params: PoseParams {
            thumb: tp(35.0, 12.0, -4.0),
            index: fp(42.0, 55.0, 0.0),
            middle: fp(48.0, 56.0, 2.0),
            ring: fp(58.0, 66.0, 4.0),
            pinky: fp(66.0, 76.0, 6.0),
        },
    },
    HandPreset {
        id: "claw",
        name_zh: "爪",
        name_en: "Claw",
        params: PoseParams {
            thumb: tp(8.0, 22.0, 40.0),
            index: fp(4.0, 84.0, 10.0),
            middle: fp(4.0, 84.0, 10.0),
            ring: fp(4.0, 84.0, 10.0),
            pinky: fp(4.0, 84.0, 10.0),
        },
    },
    HandPreset {
        id: "grip",
        name_zh: "握杯",
        name_en: "Cup grip",
        params: PoseParams {
            thumb: tp(10.0, 46.0, 12.0),
            index: fp(46.0, 56.0, 0.0),
            middle: fp(46.0, 56.0, 0.0),
            ring: fp(46.0, 56.0, 0.0),
            pinky: fp(46.0, 56.0, 0.0),
        },
    },
    HandPreset {
        id: "pen",
        name_zh: "握笔",
        name_en: "Pen grip",
        params: PoseParams {
            thumb: tp(16.0, 40.0, 24.0),
            index: fp(36.0, 30.0, 0.0),
            middle: fp(46.0, 56.0, 0.0),
            ring: fp(62.0, 82.0, 0.0),
            pinky: fp(72.0, 92.0, 0.0),
        },
    },
    HandPreset {
        id: "knife",
        name_zh: "手刀",
        name_en: "Blade",
        params: PoseParams {
            thumb: tp(26.0, 2.0, 12.0),
            index: fp(0.0, 0.0, -3.0),
            middle: fp(0.0, 0.0, -3.0),
            ring: fp(0.0, 0.0, -3.0),
            pinky: fp(0.0, 0.0, -3.0),
        },
    },
];

pub fn hand_preset_by_id(id: &str) -> Option<&'static HandPreset> {
    HAND_PRESETS.iter().find(|p| p.id == id)
}

pub fn preset_angles(id: &str) -> Option<HandAngles> {
    hand_preset_by_id(id).map(|p| angles_from_params(&p.params))
}

// ───────────────────────────── Placement, Skinning & Anatomical Frame ─────────────────────────────

/// Canonical display orientation: fingers pointing +Y, dorsal side facing +Z.
pub fn canonical_orientation() -> Quat {
    Quat::from_mat3(&Mat3::from_cols(Vec3::Z, Vec3::NEG_Y, Vec3::X)).normalize()
}

/// Right-hand-semantic placement in placement space (left hand mirrors X at root).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandWorldPlacement {
    pub position: Vec3,
    pub rotation: Quat,
}

impl HandWorldPlacement {
    /// Centered single-hand preset placement.
    pub fn single_default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: canonical_orientation(),
        }
    }

    /// Side-by-side pair placement (right at `+0.07m`, yaw `-12°`; left mirrors via root X).
    pub fn pair_default() -> Self {
        Self {
            position: Vec3::new(0.07, 0.0, 0.0),
            rotation: (Quat::from_rotation_y(-12.0 * DEG_TO_RAD) * canonical_orientation())
                .normalize(),
        }
    }
}

/// Anatomical coordinate frame of a posed hand in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandFrame {
    /// Wrist -> middle MCP unit vector (finger direction).
    pub fingers: Vec3,
    /// Dorsal (back of hand) unit normal.
    pub dorsal: Vec3,
    /// Toward thumb (radial) unit vector.
    pub radial: Vec3,
}

/// Complete scene configuration for building hand render meshes.
#[derive(Debug, Clone)]
pub struct HandSceneConfig {
    pub mode: HandsMode,
    pub single_side: HandSide,
    pub style: HandStyle,
    /// Realistic boniness morph weight in `[0.0, 1.0]`.
    pub boniness: f32,
    pub right_angles: HandAngles,
    pub left_angles: HandAngles,
    /// Optional external world placement for the right hand (e.g. from M2 photo pose fitting).
    pub right_placement: Option<HandWorldPlacement>,
    /// Optional external world placement for the left hand (right-hand semantics before root X mirror).
    pub left_placement: Option<HandWorldPlacement>,
    /// Base skin color in sRGB 0..=1 (stored on `RenderMesh.base_color`; `Skin` mode may override).
    pub skin_tone: [f32; 3],
}

impl Default for HandSceneConfig {
    fn default() -> Self {
        let relaxed = preset_angles("relaxed").unwrap_or_else(rest_angles);
        Self {
            mode: HandsMode::Single,
            single_side: HandSide::Right,
            style: HandStyle::Realistic,
            boniness: 0.3,
            right_angles: relaxed,
            left_angles: relaxed,
            right_placement: None,
            left_placement: None,
            skin_tone: [
                0xf1 as f32 / 255.0,
                0xc7 as f32 / 255.0,
                0xa8 as f32 / 255.0,
            ],
        }
    }
}

/// Result of posing and skinning one or two hands into `RenderMesh`es.
#[derive(Debug, Clone)]
pub struct HandSceneOutput {
    pub meshes: Vec<RenderMesh>,
    pub primary_frame: HandFrame,
    pub framing_radius: f32,
    pub joint_world_positions: Vec<(HandSide, [Vec3; HAND_JOINT_COUNT])>,
}

const HAND_RADIUS: f32 = 0.125;

/// Skin a single hand asset into a world-space `RenderMesh`, returning the mesh, world joint
/// positions, and anatomical `HandFrame`.
pub fn build_single_hand_mesh(
    asset: &HandAsset,
    side: HandSide,
    angles: &HandAngles,
    boniness: f32,
    placement: HandWorldPlacement,
    skin_tone: [f32; 3],
) -> (RenderMesh, [Vec3; HAND_JOINT_COUNT], HandFrame) {
    let rig = &asset.rig;
    let pose = pose_from_angles(rig, angles);
    let (world_q, world_p) = forward_kinematics(rig, &pose);
    let (thenar_p, thenar_q) = Thenar::follow(rig, world_q[WRIST], &world_p);
    let inverses = Thenar::bind_inverses(rig);

    let mut bone_mats = [Mat4::IDENTITY; HAND_JOINT_COUNT + 1];
    for j in 0..HAND_JOINT_COUNT {
        bone_mats[j] = Mat4::from_rotation_translation(world_q[j], world_p[j]) * inverses[j];
    }
    bone_mats[THENAR_JOINT_INDEX] =
        Mat4::from_rotation_translation(thenar_q, thenar_p) * inverses[THENAR_JOINT_INDEX];

    let center = world_p[CENTER_JOINTS[0]].lerp(world_p[CENTER_JOINTS[1]], CENTER_RATIO);
    let mirror = side == HandSide::Left;
    let mirror_scale = Vec3::new(if mirror { -1.0 } else { 1.0 }, 1.0, 1.0);
    let arm_to_world = Mat4::from_scale(mirror_scale)
        * Mat4::from_rotation_translation(placement.rotation, placement.position)
        * Mat4::from_translation(-center);
    let rot_to_world = Mat3::from_quat(placement.rotation);

    let mut joint_world = [Vec3::ZERO; HAND_JOINT_COUNT];
    for j in 0..HAND_JOINT_COUNT {
        joint_world[j] = arm_to_world.transform_point3(world_p[j]);
    }

    let wrist = joint_world[LANDMARK_JOINTS[PALM_LANDMARK_WRIST]];
    let middle = joint_world[LANDMARK_JOINTS[PALM_LANDMARK_MIDDLE]];
    let index = joint_world[LANDMARK_JOINTS[PALM_LANDMARK_INDEX]];
    let fingers = (middle - wrist).normalize_or_zero();
    let mut radial = index - middle;
    radial = (radial - fingers * radial.dot(fingers)).normalize_or_zero();
    let mut dorsal = fingers.cross(radial).normalize_or_zero();
    if mirror {
        dorsal = -dorsal;
    }
    let frame = HandFrame {
        fingers,
        dorsal,
        radial,
    };

    let mesh = &asset.mesh;
    let b_weight = boniness.clamp(0.0, 1.0);
    let morph_pos = if b_weight > 0.0 {
        mesh.morph_positions.as_deref()
    } else {
        None
    };
    let morph_norm = if b_weight > 0.0 {
        mesh.morph_normals.as_deref()
    } else {
        None
    };

    let vert_count = mesh.positions.len();
    let skin_vertex = |v: usize| -> ([f32; 3], [f32; 3]) {
        let p0 = match morph_pos {
            Some(mp) => mesh.positions[v].lerp(mp[v], b_weight),
            None => mesh.positions[v],
        };
        let n0 = match morph_norm {
            Some(mn) => mesh.normals[v].lerp(mn[v], b_weight).normalize_or_zero(),
            None => mesh.normals[v],
        };
        let js = mesh.skin_joints[v];
        let ws = mesh.skin_weights[v];
        let mut p_arm = Vec3::ZERO;
        let mut n_arm = Vec3::ZERO;
        for k in 0..INFLUENCES {
            let w = ws[k];
            if w <= 0.0 {
                continue;
            }
            let m = bone_mats[js[k] as usize];
            p_arm += m.transform_point3(p0) * w;
            n_arm += m.transform_vector3(n0) * w;
        }
        let pw = arm_to_world.transform_point3(p_arm);
        let mut nw = (rot_to_world * n_arm).normalize_or_zero();
        if mirror {
            nw.x = -nw.x;
        }
        ([pw.x, pw.y, pw.z], [nw.x, nw.y, nw.z])
    };

    let mut positions = vec![[0.0f32; 3]; vert_count];
    let mut normals = vec![[0.0f32; 3]; vert_count];
    #[cfg(not(target_family = "wasm"))]
    {
        positions
            .par_iter_mut()
            .zip(normals.par_iter_mut())
            .enumerate()
            .for_each(|(v, (pos_out, norm_out))| {
                let (p, n) = skin_vertex(v);
                *pos_out = p;
                *norm_out = n;
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for v in 0..vert_count {
            let (p, n) = skin_vertex(v);
            positions[v] = p;
            normals[v] = n;
        }
    }

    // Flip triangle winding for mirrored left hand so front faces remain CCW in world space.
    let indices = if mirror {
        let mut flipped = Vec::with_capacity(mesh.indices.len());
        for tri in mesh.indices.chunks_exact(3) {
            flipped.push(tri[0]);
            flipped.push(tri[2]);
            flipped.push(tri[1]);
        }
        flipped
    } else {
        mesh.indices.clone()
    };

    let render_mesh = RenderMesh {
        positions,
        normals,
        colors: mesh.colors.clone(),
        indices,
        part_id: 0,
        material: MeshMaterialKind::Skin,
        base_color: if mesh.colors.is_some() {
            [1.0, 1.0, 1.0]
        } else {
            skin_tone
        },
        double_sided: false,
        front_face_shadow_only: false,
        ..Default::default()
    };

    (render_mesh, joint_world, frame)
}

/// Build single or paired hand render meshes, anatomical primary frame, and framing radius.
pub fn build_hand_meshes(bodies: &mut HandBodies, config: &HandSceneConfig) -> HandSceneOutput {
    let asset = bodies.get(config.style).clone();
    let sides: Vec<HandSide> = match config.mode {
        HandsMode::Single => vec![config.single_side],
        HandsMode::Both => vec![HandSide::Right, HandSide::Left],
    };
    let default_placement = match config.mode {
        HandsMode::Single => HandWorldPlacement::single_default(),
        HandsMode::Both => HandWorldPlacement::pair_default(),
    };

    let mut meshes = Vec::with_capacity(sides.len());
    let mut joint_world_positions = Vec::with_capacity(sides.len());
    let mut primary_frame = HandFrame {
        fingers: Vec3::Y,
        dorsal: Vec3::Z,
        radial: Vec3::NEG_X,
    };
    let mut max_spread = 0.0f32;

    for (idx, side) in sides.into_iter().enumerate() {
        let (angles, custom_placement) = match side {
            HandSide::Right => (&config.right_angles, config.right_placement),
            HandSide::Left => (&config.left_angles, config.left_placement),
        };
        let placement = custom_placement.unwrap_or(default_placement);
        max_spread = max_spread.max(placement.position.length());
        let (mesh, joints, frame) = build_single_hand_mesh(
            &asset,
            side,
            angles,
            config.boniness,
            placement,
            config.skin_tone,
        );
        if idx == 0 {
            primary_frame = frame;
        }
        meshes.push(mesh);
        joint_world_positions.push((side, joints));
    }

    HandSceneOutput {
        meshes,
        primary_frame,
        framing_radius: HAND_RADIUS + max_spread,
        joint_world_positions,
    }
}

// ───────────────────────────── Hand Camera View Presets ─────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct HandViewPreset {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
}

/// All 6 HandRef hand camera presets (`front`, `back-34`, `back`, `palm`, `thumb`, `pinky`).
pub const HAND_VIEW_PRESETS: [HandViewPreset; 6] = [
    HandViewPreset {
        id: "front",
        name_zh: "正面",
        name_en: "Front",
    },
    HandViewPreset {
        id: "back-34",
        name_zh: "背侧 3/4",
        name_en: "Back 3/4",
    },
    HandViewPreset {
        id: "back",
        name_zh: "手背",
        name_en: "Back",
    },
    HandViewPreset {
        id: "palm",
        name_zh: "掌心",
        name_en: "Palm",
    },
    HandViewPreset {
        id: "thumb",
        name_zh: "拇指侧",
        name_en: "Thumb",
    },
    HandViewPreset {
        id: "pinky",
        name_zh: "小指侧",
        name_en: "Pinky",
    },
];

const CAMERA_MARGIN: f32 = 1.15;

/// Compute a `HandRefCamera` for one of the 6 hand view presets (`front`, `back-34`, `back`,
/// `palm`, `thumb`, `pinky`). `webcam_dir` defaults to `+Z` when `None`.
pub fn hand_camera_preset(
    preset_id: &str,
    frame: &HandFrame,
    framing_radius: f32,
    fov_deg: f32,
    webcam_dir: Option<Vec3>,
) -> Option<HandRefCamera> {
    let (direction, up) = match preset_id {
        "front" => (webcam_dir.unwrap_or(Vec3::Z).normalize_or_zero(), Vec3::Y),
        "back-34" => anatomical_view(frame, 0.8, 0.55, 0.25),
        "back" => anatomical_view(frame, 1.0, 0.0, 0.0),
        "palm" => anatomical_view(frame, -1.0, 0.0, 0.0),
        "thumb" => anatomical_view(frame, 0.0, 1.0, 0.0),
        "pinky" => anatomical_view(frame, 0.0, -1.0, 0.0),
        _ => return None,
    };

    let half_fov = (fov_deg.clamp(8.0, 100.0) * 0.5) * DEG_TO_RAD;
    let distance = (framing_radius * CAMERA_MARGIN) / half_fov.sin().max(1e-4);
    let eye = direction * distance;
    Some(HandRefCamera {
        eye: [eye.x, eye.y, eye.z],
        target: [0.0, 0.0, 0.0],
        up: [up.x, up.y, up.z],
        fov_deg,
    })
}

fn anatomical_view(frame: &HandFrame, d: f32, r: f32, f: f32) -> (Vec3, Vec3) {
    let direction = (frame.dorsal * d + frame.radial * r + frame.fingers * f).normalize_or_zero();
    let along_fingers = direction.dot(frame.fingers).abs() > 0.9;
    let up = if along_fingers {
        frame.dorsal
    } else {
        frame.fingers
    };
    (direction, up.normalize_or_zero())
}

// ───────────────────────────── Unit Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const REFERENCE_GLB: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/hand-right.glb";

    #[test]
    fn all_16_presets_within_anatomical_limits() {
        assert_eq!(HAND_PRESETS.len(), 16);
        assert_eq!(HAND_DOF_SPECS.len(), HAND_ANGLE_COUNT);
        for preset in &HAND_PRESETS {
            let angles = angles_from_params(&preset.params);
            for i in 0..HAND_ANGLE_COUNT {
                assert!(
                    angles[i] >= ANGLE_LOWER[i] - 1e-4 && angles[i] <= ANGLE_UPPER[i] + 1e-4,
                    "preset '{}' DOF {} ({}) out of bounds: {} not in [{}, {}]",
                    preset.id,
                    i,
                    HAND_DOF_SPECS[i].label_en,
                    angles[i].to_degrees(),
                    ANGLE_LOWER[i].to_degrees(),
                    ANGLE_UPPER[i].to_degrees()
                );
            }
        }
    }

    #[test]
    fn dof_specs_match_joint_dofs() {
        let mut cursor = 0;
        for dof in &JOINT_DOFS {
            assert_eq!(dof.offset, cursor);
            for k in 0..dof.kind.size() {
                let spec = &HAND_DOF_SPECS[cursor + k];
                assert_eq!(spec.index, cursor + k);
                assert_eq!(spec.joint, dof.joint);
                assert!((spec.min_rad - ANGLE_LOWER[cursor + k]).abs() < 1e-5);
                assert!((spec.max_rad - ANGLE_UPPER[cursor + k]).abs() < 1e-5);
            }
            cursor += dof.kind.size();
        }
        assert_eq!(cursor, HAND_ANGLE_COUNT);
    }

    #[test]
    fn glb_load_subdivide_and_all_three_styles() {
        let path = Path::new(REFERENCE_GLB);
        if !path.exists() {
            return;
        }
        let bytes = std::fs::read(path).expect("read hand-right.glb");

        // Test level 0 and level 2 (default)
        let base_l0 = HandAsset::from_glb_bytes_with_subdivision(&bytes, 0).expect("load L0");
        let base_l2 = HandAsset::from_glb_bytes(&bytes).expect("load L2");
        assert!(base_l0.mesh.indices.len() >= 6000);
        assert_eq!(base_l2.mesh.indices.len(), base_l0.mesh.indices.len() * 16);
        assert!(base_l2.mesh.positions.len() > 15_000);

        // Verify normalized skin weights
        for ws in &base_l2.mesh.skin_weights {
            let sum: f32 = ws.iter().sum();
            assert!((sum - 1.0).abs() < 1e-3, "skin weights sum = {sum}");
        }

        // Verify all 3 body styles via lazy cache
        let mut bodies = HandBodies::new(base_l2);
        let realistic = bodies.get(HandStyle::Realistic).clone();
        assert!(realistic.mesh.morph_positions.is_some());
        assert!(realistic.mesh.morph_normals.is_some());
        assert!(
            realistic
                .mesh
                .skin_joints
                .iter()
                .flatten()
                .any(|&j| j as usize == THENAR_JOINT_INDEX),
            "realistic style must rebind thumb metacarpal to Thenar bone"
        );

        let doll = bodies.get(HandStyle::Doll).clone();
        assert!(!doll.mesh.positions.is_empty());
        assert!(!doll.mesh.indices.is_empty());
        assert_eq!(doll.mesh.indices.len() % 3, 0);

        let planar = bodies.get(HandStyle::Planar).clone();
        assert!(!planar.mesh.positions.is_empty());
        assert!(!planar.mesh.indices.is_empty());
        assert!(planar.mesh.colors.is_some());
        assert_eq!(
            planar.mesh.colors.as_ref().unwrap().len(),
            planar.mesh.positions.len()
        );

        // Build both-hands scene & verify camera presets
        let cfg = HandSceneConfig {
            mode: HandsMode::Both,
            style: HandStyle::Planar,
            ..Default::default()
        };
        let scene = build_hand_meshes(&mut bodies, &cfg);
        assert_eq!(scene.meshes.len(), 2);
        assert!(scene.framing_radius > HAND_RADIUS);
        for vp in &HAND_VIEW_PRESETS {
            let cam = hand_camera_preset(
                vp.id,
                &scene.primary_frame,
                scene.framing_radius,
                35.0,
                None,
            )
            .expect("valid view preset");
            assert!(Vec3::from_array(cam.eye).length() > 0.1);
        }
    }
}
