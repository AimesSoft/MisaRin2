use glam::{Mat4, Quat, Vec3};
use thiserror::Error;

use crate::handref::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT};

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

pub(super) const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;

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
