//! Complete Rust port of HandRef's `HandFitter`, `HandInteraction`, anatomical constraints,
//! bounded Levenberg–Marquardt solver, Horn 1987 rigid rotation fit, and optional external priors
//! (`posePrior.json` 28D 32-component GMM + `orderModel.json` 12D 5-NN occlusion order).

use glam::{DQuat, DVec3};
use serde::Deserialize;
use std::collections::HashMap;
use std::f64::consts::{PI, SQRT_2};

use super::super::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT, HandSide};

// ---------------------------------------------------------------------------
// Public rig & optional prior types
// ---------------------------------------------------------------------------

/// Measured cross-section girth for one bone segment (meters).
#[derive(Debug, Clone, Copy, Default)]
pub struct BoneGirth {
    /// Half-width near the proximal/mid segment (meters).
    pub start: f32,
    /// Half-width near the distal end (meters).
    pub end: f32,
    /// Dorsal-to-palmar half-thickness (meters).
    pub thickness: f32,
    /// Distal mesh extent along `-Z` (meters).
    pub reach: f32,
}

/// Self-contained 25-joint rest skeleton & bone girth descriptor used by `HandFitter`.
///
/// Joint order matches WebXR Hand Input / HandRef `JOINTS` (right-hand space,
/// `-Z` distal along bone, `+Y` dorsal, `+X` ulnar/pinky side).
#[derive(Debug, Clone)]
pub struct FitterRig {
    /// Rest joint positions in hand root space (meters).
    pub positions: [[f32; 3]; HAND_JOINT_COUNT],
    /// Rest joint orientations `[x, y, z, w]` in hand root space.
    pub quaternions: [[f32; 4]; HAND_JOINT_COUNT],
    /// Rest local orientations `[x, y, z, w]` relative to parent joint.
    pub local_quaternions: [[f32; 4]; HAND_JOINT_COUNT],
    /// Rest local translation offsets relative to parent joint frame.
    pub local_offsets: [[f32; 3]; HAND_JOINT_COUNT],
    /// Per-joint bone girth (for capsule collision & contact priors).
    pub girth: [BoneGirth; HAND_JOINT_COUNT],
}

impl FitterRig {
    /// Build a `FitterRig` from world/root-space rest positions, orientations (`[x,y,z,w]`), and bone girths.
    pub fn from_world_pose(
        positions: [[f32; 3]; HAND_JOINT_COUNT],
        quaternions: [[f32; 4]; HAND_JOINT_COUNT],
        girth: [BoneGirth; HAND_JOINT_COUNT],
    ) -> Self {
        let pos_d: [DVec3; HAND_JOINT_COUNT] = std::array::from_fn(|i| {
            DVec3::new(
                positions[i][0] as f64,
                positions[i][1] as f64,
                positions[i][2] as f64,
            )
        });
        let quat_d: [DQuat; HAND_JOINT_COUNT] = std::array::from_fn(|i| {
            DQuat::from_xyzw(
                quaternions[i][0] as f64,
                quaternions[i][1] as f64,
                quaternions[i][2] as f64,
                quaternions[i][3] as f64,
            )
            .normalize()
        });

        let mut local_quaternions = [[0.0f32; 4]; HAND_JOINT_COUNT];
        let mut local_offsets = [[0.0f32; 3]; HAND_JOINT_COUNT];
        for i in 0..HAND_JOINT_COUNT {
            let p = PARENT[i];
            if p < 0 {
                let q = quat_d[i];
                local_quaternions[i] = [q.x as f32, q.y as f32, q.z as f32, q.w as f32];
                local_offsets[i] = positions[i];
            } else {
                let pu = p as usize;
                let inv_p = quat_d[pu].inverse();
                let lq = (inv_p * quat_d[i]).normalize();
                let lo = inv_p * (pos_d[i] - pos_d[pu]);
                local_quaternions[i] = [lq.x as f32, lq.y as f32, lq.z as f32, lq.w as f32];
                local_offsets[i] = [lo.x as f32, lo.y as f32, lo.z as f32];
            }
        }

        Self {
            positions,
            quaternions,
            local_quaternions,
            local_offsets,
            girth,
        }
    }

    /// Standard anatomical WebXR right-hand rest rig (meters) with realistic human bone girths.
    /// Useful for tests or callers that do not yet have a skinned hand mesh loaded.
    pub fn default_anatomical() -> Self {
        let positions: [[f32; 3]; HAND_JOINT_COUNT] = [
            [0.039126, 0.055775, 0.009157],    // 0 wrist
            [0.019968, 0.019817, -0.018871],   // 1 thumb-metacarpal
            [0.004818, -0.003443, -0.035799],  // 2 thumb-phalanx-proximal
            [-0.004586, -0.027348, -0.057755], // 3 thumb-phalanx-distal
            [-0.009786, -0.035903, -0.068741], // 4 thumb-tip
            [0.032062, 0.026563, -0.001006],   // 5 index-metacarpal
            [0.031810, -0.032773, -0.014394],  // 6 index-proximal
            [0.028576, -0.077979, -0.012865],  // 7 index-intermediate
            [0.026357, -0.102145, -0.011534],  // 8 index-distal
            [0.026967, -0.113642, -0.010268],  // 9 index-tip
            [0.033072, 0.026669, 0.005730],    // 10 middle-metacarpal
            [0.036583, -0.035871, 0.007431],   // 11 middle-proximal
            [0.032105, -0.082340, 0.011797],   // 12 middle-intermediate
            [0.029333, -0.109580, 0.014843],   // 13 middle-distal
            [0.030363, -0.121632, 0.016460],   // 14 middle-tip
            [0.033072, 0.028785, 0.017255],    // 15 ring-metacarpal
            [0.032597, -0.028918, 0.026622],   // 16 ring-proximal
            [0.028241, -0.070539, 0.035918],   // 17 ring-intermediate
            [0.024957, -0.096112, 0.042349],   // 18 ring-distal
            [0.024184, -0.107797, 0.044680],   // 19 ring-tip
            [0.029706, 0.021702, 0.032156],    // 20 pinky-metacarpal
            [0.025435, -0.018120, 0.044211],   // 21 pinky-proximal
            [0.021009, -0.051627, 0.051525],   // 22 pinky-intermediate
            [0.018154, -0.070628, 0.058112],   // 23 pinky-distal
            [0.017364, -0.082131, 0.061088],   // 24 pinky-tip
        ];
        let quaternions: [[f32; 4]; HAND_JOINT_COUNT] = [
            [-0.500000, -0.500000, -0.500000, 0.500000],
            [-0.464330, 0.158257, -0.209365, 0.845883],
            [-0.418267, 0.035194, -0.255945, 0.870808],
            [-0.344972, 0.108748, -0.208582, 0.908659],
            [-0.343486, 0.114166, -0.214832, 0.907100],
            [-0.480212, -0.454859, -0.521946, 0.538584],
            [-0.542580, -0.463695, -0.502931, 0.487499],
            [-0.537272, -0.486956, -0.507620, 0.465333],
            [-0.507597, -0.542286, -0.463131, 0.483510],
            [-0.512512, -0.547705, -0.458035, 0.477026],
            [-0.462260, -0.513635, -0.541776, 0.478512],
            [-0.545212, -0.501496, -0.505165, 0.442780],
            [-0.547738, -0.518615, -0.496014, 0.430108],
            [-0.484146, -0.578653, -0.464074, 0.464111],
            [-0.480411, -0.576434, -0.468972, 0.465827],
            [-0.470717, -0.585441, -0.530684, 0.392504],
            [-0.554501, -0.553794, -0.488066, 0.384229],
            [-0.545993, -0.578631, -0.491282, 0.354569],
            [-0.512239, -0.576574, -0.503119, 0.389929],
            [-0.510669, -0.577271, -0.505771, 0.387519],
            [-0.459375, -0.642968, -0.534767, 0.299319],
            [-0.518028, -0.580733, -0.524518, 0.345365],
            [-0.515963, -0.626419, -0.499638, 0.302893],
            [-0.484381, -0.621213, -0.509596, 0.346094],
            [-0.498105, -0.631593, -0.496324, 0.326564],
        ];
        let g = |start: f32, end: f32, thickness: f32, reach: f32| BoneGirth {
            start,
            end,
            thickness,
            reach,
        };
        let girth: [BoneGirth; HAND_JOINT_COUNT] = [
            g(0.0, 0.0, 0.0, 0.0),           // 0 wrist
            g(0.014, 0.012, 0.014, 0.032),   // 1 thumb-meta
            g(0.011, 0.010, 0.011, 0.032),   // 2 thumb-prox
            g(0.009, 0.008, 0.009, 0.020),   // 3 thumb-dist
            g(0.0, 0.0, 0.0, 0.0),           // 4 thumb-tip
            g(0.011, 0.010, 0.017, 0.062),   // 5 index-meta
            g(0.0095, 0.0085, 0.009, 0.045), // 6 index-prox
            g(0.008, 0.0075, 0.008, 0.025),  // 7 index-inter
            g(0.007, 0.006, 0.0065, 0.018),  // 8 index-dist
            g(0.0, 0.0, 0.0, 0.0),           // 9 index-tip
            g(0.011, 0.010, 0.0175, 0.064),  // 10 middle-meta
            g(0.0095, 0.0085, 0.009, 0.047), // 11 middle-prox
            g(0.0085, 0.0075, 0.008, 0.028), // 12 middle-inter
            g(0.007, 0.006, 0.0065, 0.018),  // 13 middle-dist
            g(0.0, 0.0, 0.0, 0.0),           // 14 middle-tip
            g(0.0105, 0.0095, 0.017, 0.060), // 15 ring-meta
            g(0.009, 0.008, 0.0085, 0.042),  // 16 ring-prox
            g(0.008, 0.007, 0.0075, 0.026),  // 17 ring-inter
            g(0.0068, 0.0058, 0.006, 0.017), // 18 ring-dist
            g(0.0, 0.0, 0.0, 0.0),           // 19 ring-tip
            g(0.010, 0.009, 0.016, 0.045),   // 20 pinky-meta
            g(0.008, 0.0072, 0.0078, 0.035), // 21 pinky-prox
            g(0.007, 0.0065, 0.0068, 0.020), // 22 pinky-inter
            g(0.006, 0.0052, 0.0055, 0.016), // 23 pinky-dist
            g(0.0, 0.0, 0.0, 0.0),           // 24 pinky-tip
        ];
        Self::from_world_pose(positions, quaternions, girth)
    }
}

/// Optional external statistical priors loaded from user-supplied JSON files.
#[derive(Debug, Clone, Default)]
pub struct OptionalPriors {
    pub pose_prior: Option<PosePriorData>,
    pub order_model: Option<OrderModelData>,
}

/// Parsed and validated `posePrior.json` (5-finger full-covariance GMM over 23 DOFs).
#[derive(Debug, Clone)]
pub struct PosePriorData {
    fingers: [FingerGmm; 5],
}

#[derive(Debug, Clone)]
struct FingerGmm {
    cond_dim: usize,
    angle_indices: Vec<usize>,
    components: Vec<GmmComponent>,
    floor: f64,
}

#[derive(Debug, Clone)]
struct GmmComponent {
    mean: Vec<f64>,
    whiten: Vec<f64>,
    gate: f64,
    offset: f64,
}

/// Parsed and validated `orderModel.json` (12D 5-NN thumb-over-finger occlusion order classifier).
#[derive(Debug, Clone)]
pub struct OrderModelData {
    scale: [f64; 12],
    weights: Vec<[f64; 12]>,
    signs: Vec<i8>,
}

#[derive(Deserialize)]
struct RawPosePrior {
    dimensions: usize,
    fingers: Vec<RawFingerPrior>,
}

#[derive(Deserialize)]
struct RawFingerPrior {
    finger: String,
    components: Vec<RawGmmComponent>,
}

#[derive(Deserialize)]
struct RawGmmComponent {
    weight: f64,
    mean: Vec<f64>,
    whiten: Vec<f64>,
}

#[derive(Deserialize)]
struct RawOrderModel {
    scale: Vec<f64>,
    weights: Vec<Vec<f64>>,
    signs: Vec<i8>,
}

/// Parse and validate `posePrior.json` bytes.
pub fn load_pose_prior_json(bytes: &[u8]) -> Result<PosePriorData, String> {
    let raw: RawPosePrior =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid posePrior.json: {e}"))?;
    if raw.dimensions != HAND_ANGLE_COUNT {
        return Err(format!(
            "posePrior.json dimensions mismatch: expected {HAND_ANGLE_COUNT}, got {}",
            raw.dimensions
        ));
    }

    let mut parsed: [Option<FingerGmm>; 5] = [None, None, None, None, None];
    for rf in raw.fingers {
        let fidx = match rf.finger.as_str() {
            "thumb" => 0,
            "index" => 1,
            "middle" => 2,
            "ring" => 3,
            "pinky" => 4,
            other => return Err(format!("Unknown finger '{other}' in posePrior.json")),
        };
        if rf.components.is_empty() {
            return Err(format!("Finger '{}' has 0 GMM components", rf.finger));
        }
        let cond_dim = if fidx == 0 { 1 } else { 0 };
        let angle_indices = finger_angle_indices(fidx);
        let d = angle_indices.len();
        let n = cond_dim + d;

        let mut comps = Vec::with_capacity(rf.components.len());
        let mut min_offset = f64::INFINITY;
        for (ci, rc) in rf.components.into_iter().enumerate() {
            if !rc.weight.is_finite() || rc.weight <= 0.0 {
                return Err(format!(
                    "Finger '{}' component {ci} has invalid weight {}",
                    rf.finger, rc.weight
                ));
            }
            if rc.mean.len() != n || rc.whiten.len() != n * n {
                return Err(format!(
                    "Finger '{}' component {ci} dimension mismatch (expected N={n}, got mean={}, whiten={})",
                    rf.finger,
                    rc.mean.len(),
                    rc.whiten.len()
                ));
            }
            let log_det = |from: usize, to: usize| -> Result<f64, String> {
                let mut sum = 0.0;
                for i in from..to {
                    let diag = rc.whiten[i * n + i];
                    if !diag.is_finite() || diag <= 0.0 {
                        return Err(format!(
                            "Finger '{}' component {ci} has non-positive whiten diag[{i}]={diag}",
                            rf.finger
                        ));
                    }
                    sum -= 2.0 * diag.ln();
                }
                Ok(sum)
            };
            let gate = -2.0 * rc.weight.ln() + log_det(0, cond_dim)?;
            let offset = log_det(cond_dim, n)?;
            if offset < min_offset {
                min_offset = offset;
            }
            comps.push(GmmComponent {
                mean: rc.mean,
                whiten: rc.whiten,
                gate,
                offset,
            });
        }
        let floor = 2.0 * (comps.len() as f64).ln() - min_offset;
        parsed[fidx] = Some(FingerGmm {
            cond_dim,
            angle_indices,
            components: comps,
            floor,
        });
    }

    let fingers = [
        parsed[0]
            .take()
            .ok_or_else(|| "posePrior.json missing 'thumb'".to_string())?,
        parsed[1]
            .take()
            .ok_or_else(|| "posePrior.json missing 'index'".to_string())?,
        parsed[2]
            .take()
            .ok_or_else(|| "posePrior.json missing 'middle'".to_string())?,
        parsed[3]
            .take()
            .ok_or_else(|| "posePrior.json missing 'ring'".to_string())?,
        parsed[4]
            .take()
            .ok_or_else(|| "posePrior.json missing 'pinky'".to_string())?,
    ];
    Ok(PosePriorData { fingers })
}

/// Parse and validate `orderModel.json` bytes.
pub fn load_order_model_json(bytes: &[u8]) -> Result<OrderModelData, String> {
    let raw: RawOrderModel =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid orderModel.json: {e}"))?;
    if raw.scale.len() != 12 {
        return Err(format!(
            "orderModel.json scale must have 12 elements, got {}",
            raw.scale.len()
        ));
    }
    if raw.weights.is_empty() || raw.weights.len() != raw.signs.len() {
        return Err(format!(
            "orderModel.json weights/signs length mismatch ({} vs {})",
            raw.weights.len(),
            raw.signs.len()
        ));
    }
    let mut scale = [0.0f64; 12];
    for i in 0..12 {
        if !raw.scale[i].is_finite() {
            return Err("orderModel.json scale contains non-finite value".to_string());
        }
        scale[i] = raw.scale[i];
    }
    let mut weights = Vec::with_capacity(raw.weights.len());
    for (idx, row) in raw.weights.into_iter().enumerate() {
        if row.len() != 12 {
            return Err(format!(
                "orderModel.json weights[{idx}] must have 12 elements, got {}",
                row.len()
            ));
        }
        let mut arr = [0.0f64; 12];
        for j in 0..12 {
            arr[j] = row[j];
        }
        weights.push(arr);
    }
    for (idx, &s) in raw.signs.iter().enumerate() {
        if s != -1 && s != 1 {
            return Err(format!(
                "orderModel.json signs[{idx}] must be -1 or 1, got {s}"
            ));
        }
    }
    Ok(OrderModelData {
        scale,
        weights,
        signs: raw.signs,
    })
}

// ---------------------------------------------------------------------------
// Skeleton, anatomy, and landmark calibration constants (HandRef exact parity)
// ---------------------------------------------------------------------------

pub const WRIST: usize = 0;
pub const LANDMARK_COUNT: usize = 21;
pub const GLOBAL_PARAMS: usize = 6;
pub const SINGLE_HAND_PARAMS: usize = GLOBAL_PARAMS + HAND_ANGLE_COUNT; // 29

const PARENT: [i8; HAND_JOINT_COUNT] = [
    -1, // 0 wrist
    0, 1, 2, 3, // 1..4 thumb
    0, 5, 6, 7, 8, // 5..9 index
    0, 10, 11, 12, 13, // 10..14 middle
    0, 15, 16, 17, 18, // 15..19 ring
    0, 20, 21, 22, 23, // 20..24 pinky
];

const CHILD: [i8; HAND_JOINT_COUNT] = [
    1, // 0 wrist -> first child (unused for bone segments)
    2, 3, 4, -1, // thumb
    6, 7, 8, 9, -1, // index
    11, 12, 13, 14, -1, // middle
    16, 17, 18, 19, -1, // ring
    21, 22, 23, 24, -1, // pinky
];

const LANDMARK_JOINTS: [usize; LANDMARK_COUNT] = [
    0, // 0 wrist
    1, 2, 3, 4, // 1..4 thumb
    6, 7, 8, 9, // 5..8 index
    11, 12, 13, 14, // 9..12 middle
    16, 17, 18, 19, // 13..16 ring
    21, 22, 23, 24, // 17..20 pinky
];

const DEPTH_REFERENCE: [i8; LANDMARK_COUNT] = [
    -1, // 0 wrist
    0, 1, 2, 3, // thumb
    0, 5, 6, 7, // index (knuckle 5 -> wrist 0)
    5, 9, 10, 11, // middle (knuckle 9 -> index knuckle 5)
    9, 13, 14, 15, // ring (knuckle 13 -> middle knuckle 9)
    13, 17, 18, 19, // pinky (knuckle 17 -> ring knuckle 13)
];

const RIGID_PALM_LANDMARKS: [usize; 4] = [0, 1, 5, 9];
const CENTER_JOINTS: (usize, usize) = (WRIST, 11); // wrist -> middle-finger-phalanx-proximal
const CENTER_RATIO: f64 = 0.75;
const THUMB_PRONATION: f64 = 1.2;

const FINGER_CHAINS: [&[usize]; 5] = [
    &[1, 2, 3, 4],
    &[5, 6, 7, 8, 9],
    &[10, 11, 12, 13, 14],
    &[15, 16, 17, 18, 19],
    &[20, 21, 22, 23, 24],
];

const PALM_BONES: [usize; 4] = [5, 10, 15, 20];
const INDEX_KNUCKLE: usize = 6;
const PINKY_KNUCKLE: usize = 21;

/// Calibrated MediaPipe landmark offsets in local joint coordinates (meters).
const LANDMARK_OFFSETS: [[f64; 3]; LANDMARK_COUNT] = [
    [0.0035, -0.0027, -0.0184],
    [0.0005, -0.0019, -0.0069],
    [0.0020, 0.0021, -0.0036],
    [0.0000, -0.0014, 0.0060],
    [0.0008, -0.0008, -0.0004],
    [0.0016, 0.0018, -0.0102],
    [0.0005, -0.0021, 0.0002],
    [0.0002, -0.0013, 0.0025],
    [-0.0002, -0.0014, -0.0014],
    [-0.0008, -0.0031, -0.0076],
    [0.0003, -0.0024, -0.0005],
    [-0.0001, -0.0021, 0.0029],
    [-0.0002, -0.0034, -0.0016],
    [-0.0022, -0.0017, -0.0061],
    [-0.0018, -0.0038, -0.0010],
    [-0.0019, -0.0044, 0.0019],
    [-0.0011, -0.0038, 0.0001],
    [-0.0035, 0.0014, -0.0065],
    [-0.0004, -0.0030, -0.0007],
    [-0.0019, -0.0036, 0.0008],
    [-0.0021, -0.0031, 0.0012],
];

/// Calibrated landmark observation noise `(plane_m, depth_m)`.
const LANDMARK_NOISE: [(f64, f64); LANDMARK_COUNT] = [
    (0.0052, 0.0),
    (0.0050, 0.00405),
    (0.0042, 0.00485),
    (0.0036, 0.00465),
    (0.0036, 0.00505),
    (0.0037, 0.0080),
    (0.0031, 0.0087),
    (0.0031, 0.0050),
    (0.0040, 0.0057),
    (0.0031, 0.0039),
    (0.0034, 0.0086),
    (0.0038, 0.0050),
    (0.0045, 0.0059),
    (0.0041, 0.0047),
    (0.0039, 0.0092),
    (0.0046, 0.0061),
    (0.0049, 0.0058),
    (0.0052, 0.0044),
    (0.0044, 0.0075),
    (0.0047, 0.0053),
    (0.0057, 0.0055),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DofKind {
    Hinge,
    Saddle,
    Opposition,
}

#[derive(Debug, Clone, Copy)]
struct JointDof {
    joint: usize,
    kind: DofKind,
    /// Offset in the 23-element joint angle array.
    offset: usize,
}

const JOINT_DOFS: [JointDof; 17] = [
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

fn deg(d: f64) -> f64 {
    d * PI / 180.0
}

fn angle_bounds() -> ([f64; HAND_ANGLE_COUNT], [f64; HAND_ANGLE_COUNT]) {
    let lower_deg: [f64; HAND_ANGLE_COUNT] = [
        -30.0, -40.0, -30.0, -25.0, -35.0, // thumb
        -35.0, -30.0, -8.0, -20.0, // index
        -35.0, -30.0, -8.0, -20.0, // middle
        -3.0, -35.0, -30.0, -8.0, -20.0, // ring
        -3.0, -35.0, -30.0, -8.0, -20.0, // pinky
    ];
    let upper_deg: [f64; HAND_ANGLE_COUNT] = [
        70.0, 70.0, 30.0, 105.0, 90.0, // thumb
        100.0, 30.0, 115.0, 90.0, // index
        100.0, 30.0, 115.0, 90.0, // middle
        15.0, 100.0, 30.0, 115.0, 90.0, // ring
        25.0, 100.0, 30.0, 115.0, 90.0, // pinky
    ];
    let lower = std::array::from_fn(|i| deg(lower_deg[i]));
    let upper = std::array::from_fn(|i| deg(upper_deg[i]));
    (lower, upper)
}

fn param_bounds() -> ([f64; SINGLE_HAND_PARAMS], [f64; SINGLE_HAND_PARAMS]) {
    let (al, au) = angle_bounds();
    let mut lower = [f64::NEG_INFINITY; SINGLE_HAND_PARAMS];
    let mut upper = [f64::INFINITY; SINGLE_HAND_PARAMS];
    for i in 0..3 {
        lower[i] = -PI;
        upper[i] = PI;
    }
    upper[5] = -0.05; // MIN_DEPTH
    lower[GLOBAL_PARAMS..].copy_from_slice(&al);
    upper[GLOBAL_PARAMS..].copy_from_slice(&au);
    (lower, upper)
}

fn finger_angle_indices(finger_idx: usize) -> Vec<usize> {
    let chain = FINGER_CHAINS[finger_idx];
    let mut out = Vec::new();
    for d in &JOINT_DOFS {
        if chain.contains(&d.joint) {
            let sz = match d.kind {
                DofKind::Hinge => 1,
                DofKind::Saddle => 2,
                DofKind::Opposition => 3,
            };
            for k in 0..sz {
                out.push(d.offset + k);
            }
        }
    }
    out
}

/// Angle offsets for index & middle MCP/PIP/DIP flexion (used as thumb GMM condition).
const THUMB_CONDITION_OFFSETS: [usize; 6] = [5, 7, 8, 9, 11, 12];

// ---------------------------------------------------------------------------
// Observation geometry (geometry.ts exact parity)
// ---------------------------------------------------------------------------

const WEBCAM_FOV_LONG_DEG: f64 = 77.0;
const MEDIAPIPE_DEPTH_SCALE: f64 = 0.79;

/// Single-hand pinhole camera observation in right-hand space (camera at origin looking along `-Z`, `+Y` up).
#[derive(Debug, Clone)]
pub struct HandObservation {
    pub points: [DVec3; LANDMARK_COUNT],
    pub depth: f64,
}

pub fn webcam_focal(width: u32, height: u32) -> f64 {
    (width.max(height) as f64) * 0.5 / (deg(WEBCAM_FOV_LONG_DEG) * 0.5).tan()
}

fn palm_span(points: &[DVec3; LANDMARK_COUNT]) -> f64 {
    points[0].distance(points[5]) + points[0].distance(points[9]) + points[5].distance(points[9])
}

pub fn observe_hand(
    landmarks_px: &[[f32; 3]; LANDMARK_COUNT],
    width: u32,
    height: u32,
    model_palm_span: f64,
) -> HandObservation {
    let focal = webcam_focal(width, height);
    let image: [DVec3; LANDMARK_COUNT] = std::array::from_fn(|i| {
        DVec3::new(
            landmarks_px[i][0] as f64,
            landmarks_px[i][1] as f64,
            landmarks_px[i][2] as f64 * MEDIAPIPE_DEPTH_SCALE,
        )
    });
    let span = palm_span(&image).max(1e-6);
    let units_per_pixel = model_palm_span / span;
    let cx = width as f64 * 0.5;
    let cy = height as f64 * 0.5;
    let points = std::array::from_fn(|i| {
        DVec3::new(
            (image[i].x - cx) / focal,
            -(image[i].y - cy) / focal,
            -image[i].z * units_per_pixel,
        )
    });
    HandObservation {
        points,
        depth: focal * units_per_pixel,
    }
}

pub fn mirror_observation(o: &HandObservation) -> HandObservation {
    HandObservation {
        points: std::array::from_fn(|i| DVec3::new(-o.points[i].x, o.points[i].y, o.points[i].z)),
        depth: o.depth,
    }
}

// ---------------------------------------------------------------------------
// Core math: Levenberg–Marquardt, Horn 1987 rigid fit, segment distance
// ---------------------------------------------------------------------------

const LM_DIFF_STEP: f64 = 1e-6;
const LM_TOLERANCE: f64 = 1e-9;
const LM_MAX_DAMPING: f64 = 1e10;

/// Bounded Levenberg–Marquardt least-squares solver (`min sum r_i(p)^2`, `lower <= p <= upper`).
pub fn solve_least_squares<F>(
    lower: &[f64],
    upper: &[f64],
    residual_count: usize,
    mut eval_residuals: F,
    params: &mut [f64],
    max_iterations: usize,
) -> f64
where
    F: FnMut(&[f64], &mut [f64]),
{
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
    let mut nonzero = vec![0usize; n];

    eval_residuals(params, &mut r);
    let mut cost = sum_of_squares(&r);
    let mut damping = 1e-3f64;

    for _ in 0..max_iterations {
        if cost <= 0.0 {
            break;
        }
        // Forward-difference Jacobian (inward step at upper bound)
        for j in 0..n {
            let saved = params[j];
            let mut h = LM_DIFF_STEP * saved.abs().max(1.0);
            if saved + h > upper[j] {
                h = -h;
            }
            params[j] = saved + h;
            eval_residuals(params, &mut r_probe);
            params[j] = saved;
            let inv_h = 1.0 / h;
            for i in 0..m {
                jac[i * n + j] = (r_probe[i] - r[i]) * inv_h;
            }
        }

        // Accumulate J^T J and g = J^T r using sparse nonzero columns per row
        jtj.fill(0.0);
        g.fill(0.0);
        for i in 0..m {
            let row = i * n;
            let mut count = 0usize;
            for a in 0..n {
                if jac[row + a] != 0.0 {
                    nonzero[count] = a;
                    count += 1;
                }
            }
            let ri = r[i];
            for u in 0..count {
                let a = nonzero[u];
                let ja = jac[row + a];
                g[a] += ja * ri;
                for v in u..count {
                    let b = nonzero[v];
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
        while damping < LM_MAX_DAMPING {
            a_mat.copy_from_slice(&jtj);
            for a in 0..n {
                a_mat[a * n + a] += damping * jtj[a * n + a].max(1e-9);
            }
            for a in 0..n {
                delta[a] = -g[a];
            }
            cholesky_solve(&mut a_mat, &mut delta, n);
            for a in 0..n {
                trial[a] = (params[a] + delta[a]).clamp(lower[a], upper[a]);
            }
            eval_residuals(&trial, &mut r_probe);
            let trial_cost = sum_of_squares(&r_probe);
            if trial_cost < cost {
                let decrease = cost - trial_cost;
                params.copy_from_slice(&trial);
                r.copy_from_slice(&r_probe);
                cost = trial_cost;
                damping = (damping / 3.0).max(1e-12);
                accepted = decrease > LM_TOLERANCE * cost;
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

fn cholesky_solve(a: &mut [f64], b: &mut [f64], n: usize) {
    for j in 0..n {
        let mut d = a[j * n + j];
        for k in 0..j {
            let v = a[j * n + k];
            d -= v * v;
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

#[inline]
fn sum_of_squares(v: &[f64]) -> f64 {
    let mut s = 0.0;
    for &x in v {
        s += x * x;
    }
    s
}

/// Horn 1987 closed-form unit quaternion rotation fitting (`min sum ||R*(a_i - a_bar) - (b_i - b_bar)||^2`).
pub fn fit_rotation(rest: &[DVec3], observed: &[DVec3]) -> DQuat {
    let ca = centroid(rest);
    let cb = centroid(observed);

    let mut s = [0.0f64; 9];
    for (pa, pb) in rest.iter().zip(observed.iter()) {
        let a = (*pa - ca).to_array();
        let b = (*pb - cb).to_array();
        for i in 0..3 {
            for j in 0..3 {
                s[i * 3 + j] += a[i] * b[j];
            }
        }
    }
    let [xx, xy, xz, yx, yy, yz, zx, zy, zz] = s;
    let n_mat = [
        [xx + yy + zz, yz - zy, zx - xz, xy - yx],
        [yz - zy, xx - yy - zz, xy + yx, zx + xz],
        [zx - xz, xy + yx, -xx + yy - zz, yz + zy],
        [xy - yx, zx + xz, yz + zy, -xx - yy + zz],
    ];
    let [w, x, y, z] = largest_eigenvector_4x4(n_mat);
    DQuat::from_xyzw(x, y, z, w).normalize()
}

fn centroid(points: &[DVec3]) -> DVec3 {
    let mut sum = DVec3::ZERO;
    for &p in points {
        sum += p;
    }
    sum / (points.len().max(1) as f64)
}

fn largest_eigenvector_4x4(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for _ in 0..32 {
        let mut off = 0.0;
        for p in 0..4 {
            for q in (p + 1)..4 {
                off += a[p][q] * a[p][q];
            }
        }
        if off < 1e-30 {
            break;
        }
        for p in 0..4 {
            for q in (p + 1)..4 {
                if a[p][q] == 0.0 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let sign = if theta < 0.0 { -1.0 } else { 1.0 };
                let t = sign / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..4 {
                    let akp = a[k][p];
                    let akq = a[k][q];
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..4 {
                    let apk = a[p][k];
                    let aqk = a[q][k];
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for k in 0..4 {
                    let vkp = v[k][p];
                    let vkq = v[k][q];
                    v[k][p] = c * vkp - s * vkq;
                    v[k][q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let mut best = 0usize;
    for i in 1..4 {
        if a[i][i] > a[best][best] {
            best = i;
        }
    }
    [v[0][best], v[1][best], v[2][best], v[3][best]]
}

/// Exact 3D distance between line segments `p1-q1` and `p2-q2`.
pub fn segment_distance(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> f64 {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.length_squared();
    let e = d2.length_squared();
    let f = d2.dot(r);

    let (s, t) = if a < 1e-12 && e < 1e-12 {
        return r.length();
    } else if a < 1e-12 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e < 1e-12 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > 1e-12 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };

    let c1 = p1 + d1 * s;
    let c2 = p2 + d2 * t;
    c1.distance(c2)
}

// ---------------------------------------------------------------------------
// Forward kinematics & pose generation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RigD {
    positions: [DVec3; HAND_JOINT_COUNT],
    quaternions: [DQuat; HAND_JOINT_COUNT],
    local_quaternions: [DQuat; HAND_JOINT_COUNT],
    local_offsets: [DVec3; HAND_JOINT_COUNT],
    girth: [BoneGirth; HAND_JOINT_COUNT],
}

impl RigD {
    fn from_fitter_rig(r: &FitterRig) -> Self {
        Self {
            positions: std::array::from_fn(|i| {
                DVec3::new(
                    r.positions[i][0] as f64,
                    r.positions[i][1] as f64,
                    r.positions[i][2] as f64,
                )
            }),
            quaternions: std::array::from_fn(|i| {
                DQuat::from_xyzw(
                    r.quaternions[i][0] as f64,
                    r.quaternions[i][1] as f64,
                    r.quaternions[i][2] as f64,
                    r.quaternions[i][3] as f64,
                )
                .normalize()
            }),
            local_quaternions: std::array::from_fn(|i| {
                DQuat::from_xyzw(
                    r.local_quaternions[i][0] as f64,
                    r.local_quaternions[i][1] as f64,
                    r.local_quaternions[i][2] as f64,
                    r.local_quaternions[i][3] as f64,
                )
                .normalize()
            }),
            local_offsets: std::array::from_fn(|i| {
                DVec3::new(
                    r.local_offsets[i][0] as f64,
                    r.local_offsets[i][1] as f64,
                    r.local_offsets[i][2] as f64,
                )
            }),
            girth: r.girth,
        }
    }
}

#[inline]
fn rotation_vector_quat(x: f64, y: f64, z: f64) -> DQuat {
    let angle = (x * x + y * y + z * z).sqrt();
    if angle < 1e-12 {
        DQuat::IDENTITY
    } else {
        DQuat::from_axis_angle(DVec3::new(x / angle, y / angle, z / angle), angle)
    }
}

#[inline]
fn thumb_base_rotation(lift: f64, across: f64, twist: f64) -> DQuat {
    let pronation = -(lift + across) * THUMB_PRONATION + twist;
    DQuat::from_rotation_y(lift)
        * DQuat::from_rotation_x(-across)
        * DQuat::from_rotation_z(pronation)
}

fn write_pose_from_params(
    rig: &RigD,
    anchor: DQuat,
    p: &[f64],
    out_pose: &mut [DQuat; HAND_JOINT_COUNT],
) {
    *out_pose = rig.local_quaternions;
    for d in &JOINT_DOFS {
        let a = GLOBAL_PARAMS + d.offset;
        let r = &mut out_pose[d.joint];
        match d.kind {
            DofKind::Hinge => {
                *r = *r * DQuat::from_rotation_x(-p[a]);
            }
            DofKind::Saddle => {
                *r = *r * DQuat::from_rotation_y(p[a + 1]) * DQuat::from_rotation_x(-p[a]);
            }
            DofKind::Opposition => {
                *r = *r * thumb_base_rotation(p[a], p[a + 1], p[a + 2]);
            }
        }
    }
    out_pose[WRIST] =
        rotation_vector_quat(p[0], p[1], p[2]) * anchor * rig.local_quaternions[WRIST];
}

fn forward_kinematics(
    rig: &RigD,
    pose: &[DQuat; HAND_JOINT_COUNT],
    world_q: &mut [DQuat; HAND_JOINT_COUNT],
    world_p: &mut [DVec3; HAND_JOINT_COUNT],
) {
    for i in 0..HAND_JOINT_COUNT {
        let p = PARENT[i];
        if p < 0 {
            world_q[i] = pose[i];
            world_p[i] = rig.local_offsets[i];
        } else {
            let pu = p as usize;
            world_q[i] = world_q[pu] * pose[i];
            world_p[i] = world_q[pu] * rig.local_offsets[i] + world_p[pu];
        }
    }
}

fn landmark_positions(
    joint_q: &[DQuat; HAND_JOINT_COUNT],
    joint_p: &[DVec3; HAND_JOINT_COUNT],
    out: &mut [DVec3; LANDMARK_COUNT],
) {
    for i in 0..LANDMARK_COUNT {
        let j = LANDMARK_JOINTS[i];
        let off = DVec3::from_array(LANDMARK_OFFSETS[i]);
        out[i] = joint_q[j] * off + joint_p[j];
    }
}

fn rest_landmarks(rig: &RigD) -> [DVec3; LANDMARK_COUNT] {
    let mut out = [DVec3::ZERO; LANDMARK_COUNT];
    landmark_positions(&rig.quaternions, &rig.positions, &mut out);
    out
}

// ---------------------------------------------------------------------------
// Capsule collision & contact priors (collision.ts exact parity)
// ---------------------------------------------------------------------------

const COLLISION_SLACK: f64 = 0.005;
const COLLISION_SIGMA: f64 = 0.001;
const THUMB_CONTACT_REACH: f64 = 0.008;
const HANDS_CONTACT_REACH: f64 = 0.004;
const CONTACT_SCALE: f64 = 0.005;

#[derive(Debug, Clone, Copy)]
struct Capsule {
    joint: usize,
    radius: f64,
    layer: f64,
}

fn bone_capsules(girth: &[BoneGirth; HAND_JOINT_COUNT], joint: usize) -> Vec<Capsule> {
    let g = girth[joint];
    let radius = ((g.start + g.end) * 0.5) as f64;
    let layer = if PALM_BONES.contains(&joint) {
        (g.thickness as f64 - radius).max(0.0)
    } else {
        0.0
    };
    if layer > 0.0 {
        vec![
            Capsule {
                joint,
                radius,
                layer,
            },
            Capsule {
                joint,
                radius,
                layer: -layer,
            },
        ]
    } else {
        vec![Capsule {
            joint,
            radius,
            layer: 0.0,
        }]
    }
}

fn finger_capsules(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Vec<Capsule> {
    let mut out = Vec::new();
    for f in 1..5 {
        for &j in &FINGER_CHAINS[f][0..4] {
            out.extend(bone_capsules(girth, j));
        }
    }
    out
}

fn hand_capsules(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Vec<Capsule> {
    let mut out = Vec::new();
    for j in 1..HAND_JOINT_COUNT {
        if CHILD[j] >= 0 {
            out.extend(bone_capsules(girth, j));
        }
    }
    out
}

#[derive(Debug, Clone)]
struct CapsuleAxes {
    capsules: Vec<Capsule>,
    from: Vec<DVec3>,
    to: Vec<DVec3>,
}

impl CapsuleAxes {
    fn new(capsules: Vec<Capsule>) -> Self {
        let n = capsules.len();
        Self {
            capsules,
            from: vec![DVec3::ZERO; n],
            to: vec![DVec3::ZERO; n],
        }
    }

    fn update(&mut self, joints: &[DVec3; HAND_JOINT_COUNT]) {
        let wrist = joints[WRIST];
        let normal = (joints[INDEX_KNUCKLE] - wrist)
            .cross(joints[PINKY_KNUCKLE] - wrist)
            .normalize_or_zero();
        for (k, c) in self.capsules.iter().enumerate() {
            let off = normal * c.layer;
            self.from[k] = joints[c.joint] + off;
            self.to[k] = joints[CHILD[c.joint] as usize] + off;
        }
    }
}

#[inline]
fn surface_distance(a: &CapsuleAxes, i: usize, b: &CapsuleAxes, j: usize) -> f64 {
    segment_distance(a.from[i], a.to[i], b.from[j], b.to[j])
        - a.capsules[i].radius
        - b.capsules[j].radius
}

#[inline]
fn penetration(a: &CapsuleAxes, i: usize, b: &CapsuleAxes, j: usize) -> f64 {
    (-COLLISION_SLACK - surface_distance(a, i, b, j)).max(0.0) / COLLISION_SIGMA
}

#[inline]
fn contact_residual(gap: f64) -> f64 {
    let g = gap.max(0.0) / CONTACT_SCALE;
    (2.0 * (g * g).ln_1p()).sqrt()
}

#[derive(Debug, Clone)]
struct ThumbCollision {
    axes: CapsuleAxes,
    thumb_count: usize,
    count: usize,
}

impl ThumbCollision {
    fn new(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Self {
        let mut thumb = Vec::new();
        for &j in &FINGER_CHAINS[0][1..3] {
            thumb.extend(bone_capsules(girth, j));
        }
        let others = finger_capsules(girth);
        let thumb_count = thumb.len();
        let count = thumb_count * others.len();
        thumb.extend(others);
        Self {
            axes: CapsuleAxes::new(thumb),
            thumb_count,
            count,
        }
    }

    fn write(&mut self, joint_p: &[DVec3; HAND_JOINT_COUNT], out: &mut [f64], start: usize) {
        self.axes.update(joint_p);
        let others = self.axes.capsules.len() - self.thumb_count;
        for i in 0..self.thumb_count {
            for j in 0..others {
                out[start + i * others + j] =
                    penetration(&self.axes, i, &self.axes, self.thumb_count + j);
            }
        }
    }
}

#[derive(Debug, Clone)]
struct ThumbContact {
    axes: CapsuleAxes,
    ends: Vec<(usize, usize)>,
    partners: Vec<usize>,
}

impl ThumbContact {
    fn new(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Self {
        let mut caps = bone_capsules(girth, FINGER_CHAINS[0][2]);
        caps.extend(finger_capsules(girth));
        let landmark_of = |joint: usize| -> usize {
            LANDMARK_JOINTS
                .iter()
                .position(|&j| j == joint)
                .unwrap_or(0)
        };
        let ends = caps
            .iter()
            .map(|c| (landmark_of(c.joint), landmark_of(CHILD[c.joint] as usize)))
            .collect();
        Self {
            axes: CapsuleAxes::new(caps),
            ends,
            partners: Vec::new(),
        }
    }

    fn select(&mut self, obs: &HandObservation) {
        let at = |lm: usize| {
            DVec3::new(
                obs.points[lm].x * obs.depth,
                obs.points[lm].y * obs.depth,
                0.0,
            )
        };
        let thumb_r = self.axes.capsules[0].radius;
        let (t0, t1) = self.ends[0];
        let pt0 = at(t0);
        let pt1 = at(t1);
        self.partners.clear();
        for k in 1..self.axes.capsules.len() {
            let (b0, b1) = self.ends[k];
            let apart =
                segment_distance(pt0, pt1, at(b0), at(b1)) - thumb_r - self.axes.capsules[k].radius;
            if apart <= THUMB_CONTACT_REACH {
                self.partners.push(k);
            }
        }
    }

    fn write(&mut self, joint_p: &[DVec3; HAND_JOINT_COUNT], out: &mut [f64], start: usize) {
        if self.partners.is_empty() {
            out[start] = 0.0;
            return;
        }
        self.axes.update(joint_p);
        let mut min_gap = f64::INFINITY;
        for &k in &self.partners {
            let d = surface_distance(&self.axes, 0, &self.axes, k);
            if d < min_gap {
                min_gap = d;
            }
        }
        out[start] = contact_residual(min_gap);
    }
}

// ---------------------------------------------------------------------------
// Pose prior (full 28D 32-component GMM or graceful weak fallback)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum PosePriorEval {
    Learned {
        fingers: [FingerGmmState; 5],
        total_count: usize,
    },
    Fallback {
        sigmas: [f64; HAND_ANGLE_COUNT],
    },
}

#[derive(Debug, Clone)]
struct FingerGmmState {
    gmm: FingerGmm,
    last_z: Vec<f64>,
    last_out: Vec<f64>,
    z_buf: Vec<f64>,
    whitened: Vec<Vec<f64>>,
    gates: Vec<f64>,
    costs: Vec<f64>,
}

impl PosePriorEval {
    fn new(data: Option<&PosePriorData>) -> Self {
        if let Some(pp) = data {
            let fingers = std::array::from_fn(|i| {
                let gmm = pp.fingers[i].clone();
                let n = gmm.cond_dim + gmm.angle_indices.len();
                let d = gmm.angle_indices.len();
                let k = gmm.components.len();
                FingerGmmState {
                    gmm,
                    last_z: vec![f64::NAN; n],
                    last_out: vec![0.0; d + 1],
                    z_buf: vec![0.0; n],
                    whitened: vec![vec![0.0; n]; k],
                    gates: vec![0.0; k],
                    costs: vec![0.0; k],
                }
            });
            let total_count = fingers.iter().map(|f| f.gmm.angle_indices.len() + 1).sum();
            Self::Learned {
                fingers,
                total_count,
            }
        } else {
            // Weak anatomical regularization when posePrior.json is not provided.
            // Wide sigmas on main flexion DOFs so observations dominate, moderate on spread/twist.
            let sigmas: [f64; HAND_ANGLE_COUNT] = [
                1.2, 1.2, 0.45, 1.4, 1.4, // thumb
                1.5, 0.45, 1.6, 1.4, // index
                1.5, 0.45, 1.6, 1.4, // middle
                0.35, 1.5, 0.45, 1.6, 1.4, // ring
                0.45, 1.5, 0.45, 1.6, 1.4, // pinky
            ];
            Self::Fallback { sigmas }
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Learned { total_count, .. } => *total_count,
            Self::Fallback { .. } => HAND_ANGLE_COUNT,
        }
    }

    fn thumb_starts(&self) -> Vec<[f64; 5]> {
        match self {
            Self::Learned { fingers, .. } => {
                let thumb = &fingers[0].gmm;
                let c = thumb.cond_dim;
                thumb
                    .components
                    .iter()
                    .map(|comp| {
                        [
                            comp.mean[c],
                            comp.mean[c + 1],
                            comp.mean[c + 2],
                            comp.mean[c + 3],
                            comp.mean[c + 4],
                        ]
                    })
                    .collect()
            }
            Self::Fallback { .. } => {
                // Curated anatomical thumb starting poses covering all major local minima
                vec![
                    [0.0, 0.0, 0.0, 0.0, 0.0],       // neutral open
                    [0.55, 0.05, 0.0, 0.05, 0.05],   // abducted out
                    [0.25, 0.65, 0.0, 0.30, 0.25],   // relaxed in front of palm
                    [0.60, 0.70, 0.05, 0.55, 0.55],  // pinch / opposed to index
                    [0.10, 0.90, -0.05, 0.75, 0.60], // tucked across palm
                    [0.45, 0.85, 0.10, 1.15, 0.85],  // fist-wrapped thumb
                    [-0.15, -0.25, 0.0, 0.10, 0.0],  // flat dorsal extended
                    [0.85, 0.40, 0.0, 0.15, 0.10],   // lifted thumbs-up
                ]
            }
        }
    }

    fn write(&mut self, p: &[f64], out: &mut [f64], mut start: usize) {
        match self {
            Self::Learned { fingers, .. } => {
                for f in fingers.iter_mut() {
                    let c = f.gmm.cond_dim;
                    let d = f.gmm.angle_indices.len();
                    let n = c + d;
                    if c == 1 {
                        let sum: f64 = THUMB_CONDITION_OFFSETS
                            .iter()
                            .map(|&k| p[GLOBAL_PARAMS + k])
                            .sum();
                        f.z_buf[0] = sum * 0.5;
                    }
                    for j in 0..d {
                        f.z_buf[c + j] = p[GLOBAL_PARAMS + f.gmm.angle_indices[j]];
                    }
                    if f.z_buf == f.last_z {
                        out[start..start + d + 1].copy_from_slice(&f.last_out);
                        start += d + 1;
                        continue;
                    }

                    for (k, comp) in f.gmm.components.iter().enumerate() {
                        let mut gate = comp.gate;
                        let mut cost = comp.offset;
                        for i in 0..n {
                            let mut r = 0.0;
                            let row = i * n;
                            for j in 0..=i {
                                r += comp.whiten[row + j] * (f.z_buf[j] - comp.mean[j]);
                            }
                            f.whitened[k][i] = r;
                            if i < c {
                                gate += r * r;
                            } else {
                                cost += r * r;
                            }
                        }
                        f.gates[k] = gate;
                        f.costs[k] = cost;
                    }

                    let gate_sum = log_sum_exp(&f.gates);
                    let mut best = 0usize;
                    for k in 0..f.costs.len() {
                        f.gates[k] += 2.0 * gate_sum;
                        f.costs[k] += f.gates[k];
                        if f.costs[k] < f.costs[best] {
                            best = k;
                        }
                    }
                    let sum = log_sum_exp(&f.costs) + f.costs[best] * 0.5;
                    f.last_out[..d].copy_from_slice(&f.whitened[best][c..c + d]);
                    let scalar_sq = (f.gmm.components[best].offset + f.gates[best] - 2.0 * sum
                        + f.gmm.floor)
                        .max(0.0);
                    f.last_out[d] = scalar_sq.sqrt();
                    f.last_z.copy_from_slice(&f.z_buf);
                    out[start..start + d + 1].copy_from_slice(&f.last_out);
                    start += d + 1;
                }
            }
            Self::Fallback { sigmas } => {
                for i in 0..HAND_ANGLE_COUNT {
                    out[start + i] = p[GLOBAL_PARAMS + i] / sigmas[i];
                }
            }
        }
    }
}

fn log_sum_exp(costs: &[f64]) -> f64 {
    let mut min_c = f64::INFINITY;
    for &c in costs {
        if c < min_c {
            min_c = c;
        }
    }
    let mut sum = 0.0;
    for &c in costs {
        sum += (-(c - min_c) * 0.5).exp();
    }
    sum.ln() - min_c * 0.5
}

// ---------------------------------------------------------------------------
// Optional occlusion order constraint (occlusion/{segments,orderVote,orderFit}.ts)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ActiveOrderConstraint {
    b: usize,
    t: f64,
    s: f64,
    dz: f64,
    sign: f64,
    delta_x: f64,
    delta_y: f64,
    sigma: f64,
    obs_depth: f64,
}

fn build_order_constraints(
    obs: &HandObservation,
    girth: &[BoneGirth; HAND_JOINT_COUNT],
    model: Option<&OrderModelData>,
) -> Vec<ActiveOrderConstraint> {
    let Some(model) = model else {
        return Vec::new();
    };

    let pts_2d: [DVec3; LANDMARK_COUNT] = std::array::from_fn(|i| {
        DVec3::new(
            obs.points[i].x * obs.depth,
            obs.points[i].y * obs.depth,
            0.0,
        )
    });
    let radius_lm = |lm: usize| -> f64 {
        let g = girth[LANDMARK_JOINTS[lm]];
        ((g.start + g.end) * 0.5) as f64
    };

    struct PairInfo {
        b: usize,
        t: f64,
        s: f64,
        width: f64,
        ratio: f64,
        finger: usize,
        sign: i8,
        sigma: f64,
    }

    let mut pairs = Vec::new();
    for (fi, &root) in [5usize, 9, 13, 17].iter().enumerate() {
        for b in root..=root + 2 {
            let (t, s, gap) = closest_2d(pts_2d[3], pts_2d[4], pts_2d[b], pts_2d[b + 1]);
            let width = radius_lm(3) + radius_lm(b);
            if width <= 1e-9 {
                continue;
            }
            let ratio = gap / width;
            if ratio < 1.0 {
                let sign = order_vote(model, obs, b);
                let p3 = LANDMARK_NOISE[3].0;
                let p4 = LANDMARK_NOISE[4].0;
                let pb = LANDMARK_NOISE[b].0;
                let pb1 = LANDMARK_NOISE[b + 1].0;
                let sigma = (((1.0 - t) * p3).powi(2)
                    + (t * p4).powi(2)
                    + ((1.0 - s) * pb).powi(2)
                    + (s * pb1).powi(2))
                .sqrt();
                pairs.push(PairInfo {
                    b,
                    t,
                    s,
                    width,
                    ratio,
                    finger: fi + 1,
                    sign,
                    sigma,
                });
            }
        }
    }
    pairs.sort_by(|a, b| {
        a.ratio
            .partial_cmp(&b.ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.t.partial_cmp(&a.t).unwrap_or(std::cmp::Ordering::Equal))
    });

    // Supported filter (single-frame fresh): centerline intersection OR >=2 segments with overlap > sigma
    let mut supported_dir: HashMap<usize, i8> = HashMap::new();
    for p in &pairs {
        if p.sign == 0 || supported_dir.contains_key(&p.finger) {
            continue;
        }
        let mut any_cross = false;
        let mut strong_count = 0usize;
        for q in &pairs {
            if q.finger == p.finger && q.sign == p.sign {
                if q.ratio == 0.0 {
                    any_cross = true;
                }
                if q.width * (1.0 - q.ratio) > q.sigma {
                    strong_count += 1;
                }
            }
        }
        if any_cross || strong_count >= 2 {
            supported_dir.insert(p.finger, p.sign);
        }
    }

    let mut active = Vec::new();
    for p in &pairs {
        if supported_dir.get(&p.finger).copied().unwrap_or(0) != p.sign || p.sign == 0 {
            continue;
        }
        let dz = p.width * (1.0 - p.ratio * p.ratio).max(0.0).sqrt();
        let a_pt = obs.points[3].lerp(obs.points[4], p.t);
        let b_pt = obs.points[p.b].lerp(obs.points[p.b + 1], p.s);
        let delta = (a_pt - b_pt) * obs.depth;
        active.push(ActiveOrderConstraint {
            b: p.b,
            t: p.t,
            s: p.s,
            dz,
            sign: p.sign as f64,
            delta_x: delta.x,
            delta_y: delta.y,
            sigma: p.sigma,
            obs_depth: obs.depth,
        });
    }
    active
}

fn closest_2d(a0: DVec3, a1: DVec3, b0: DVec3, b1: DVec3) -> (f64, f64, f64) {
    let u = a1 - a0;
    let v = b1 - b0;
    let cross = |x: DVec3, y: DVec3| x.x * y.y - x.y * y.x;
    let d = cross(u, v);
    if d != 0.0 {
        let w = b0 - a0;
        let t = cross(w, v) / d;
        let s = cross(w, u) / d;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
            return (t, s, 0.0);
        }
    }
    let proj_param = |p0: DVec3, p1: DVec3, pt: DVec3| -> f64 {
        let dp = p1 - p0;
        let len_sq = dp.length_squared();
        if len_sq < 1e-18 {
            0.0
        } else {
            ((pt - p0).dot(dp) / len_sq).clamp(0.0, 1.0)
        }
    };
    let candidates = [
        (0.0, proj_param(b0, b1, a0)),
        (1.0, proj_param(b0, b1, a1)),
        (proj_param(a0, a1, b0), 0.0),
        (proj_param(a0, a1, b1), 1.0),
    ];
    let mut best = (0.0, 0.0, f64::INFINITY);
    for (t, s) in candidates {
        let gap = a0.lerp(a1, t).distance(b0.lerp(b1, s));
        if gap < best.2 {
            best = (t, s, gap);
        }
    }
    best
}

fn order_vote(model: &OrderModelData, obs: &HandObservation, b: usize) -> i8 {
    let up = obs.points[9] - obs.points[0];
    let len = up.x.hypot(up.y);
    if len <= 1e-12 {
        return 0;
    }
    let tips = [
        obs.points[3],
        obs.points[4],
        obs.points[b],
        obs.points[b + 1],
    ];
    let center = (tips[0] + tips[1] + tips[2] + tips[3]) * 0.25;
    let mut feat = [0.0f64; 12];
    for (idx, &p) in tips.iter().enumerate() {
        let d = p - center;
        feat[idx * 3] = ((up.y * d.x - up.x * d.y) * obs.depth / len) * model.scale[idx * 3];
        feat[idx * 3 + 1] =
            ((up.x * d.x + up.y * d.y) * obs.depth / len) * model.scale[idx * 3 + 1];
        feat[idx * 3 + 2] = d.z * model.scale[idx * 3 + 2];
    }

    const K: usize = 5;
    let mut distances = [f64::INFINITY; K];
    let mut votes = [0i8; K];
    for (i, row) in model.weights.iter().enumerate() {
        let mut d = 0.0;
        for j in 0..12 {
            let diff = row[j] - feat[j];
            d += diff * diff;
            if d >= distances[K - 1] {
                break;
            }
        }
        if d >= distances[K - 1] {
            continue;
        }
        let mut at = K - 1;
        while at > 0 && d < distances[at - 1] {
            distances[at] = distances[at - 1];
            votes[at] = votes[at - 1];
            at -= 1;
        }
        distances[at] = d;
        votes[at] = model.signs[i];
    }
    if votes.iter().all(|&v| v == votes[0]) {
        votes[0]
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// Single-hand 29D MAP Fitter (HandFitter.ts exact parity)
// ---------------------------------------------------------------------------

const PLANE_ROBUST_SCALE: f64 = 4.0;
const DEPTH_ROBUST_SCALE: f64 = 2.5;
const COLD_ITERATIONS: usize = 60;
const THUMB_ITERATIONS: usize = 5;
const START_CURLS: [f64; 2] = [0.0, 0.7];

#[inline]
fn robust_scale(squared: f64, c: f64) -> f64 {
    if squared < 1e-12 {
        return 1.0;
    }
    let c2 = c * c;
    ((c2 * (squared / c2).ln_1p()) / squared).sqrt()
}

struct FingerSpec {
    landmarks: Vec<usize>,
    param_range: (usize, usize),
    curls: Vec<usize>,
}

struct BendSpec {
    flex_param: usize,
    landmarks: [usize; 3],
    rest_angle: f64,
}

fn bend_angle(points: &[DVec3; LANDMARK_COUNT], [a, b, c]: [usize; 3]) -> f64 {
    let v1 = points[b] - points[a];
    let v2 = points[c] - points[b];
    let d1 = v1.length();
    let d2 = v2.length();
    if d1 < 1e-12 || d2 < 1e-12 {
        0.0
    } else {
        (v1.dot(v2) / (d1 * d2)).clamp(-1.0, 1.0).acos()
    }
}

/// Single-hand 29D MAP fitter (reusable across frames or single-photo inference).
pub struct HandFitter {
    rig: RigD,
    lower: [f64; SINGLE_HAND_PARAMS],
    upper: [f64; SINGLE_HAND_PARAMS],
    fingers: [FingerSpec; 5],
    bends: Vec<BendSpec>,
    rest_palm: [DVec3; 4],
    model_palm_span: f64,
    pose_prior: PosePriorEval,
    thumb_starts: Vec<[f64; 5]>,
    collision: ThumbCollision,
    contact: ThumbContact,
    order_constraints: Vec<ActiveOrderConstraint>,
    observation: HandObservation,
    params: [f64; SINGLE_HAND_PARAMS],
    anchor: DQuat,
    robust: bool,
    last_error: f64,
    // Reusable scratch for FK
    work_pose: [DQuat; HAND_JOINT_COUNT],
    world_q: [DQuat; HAND_JOINT_COUNT],
    world_p: [DVec3; HAND_JOINT_COUNT],
    landmarks: [DVec3; LANDMARK_COUNT],
}

impl HandFitter {
    pub fn new(rig: &FitterRig, priors: &OptionalPriors) -> Self {
        let rig_d = RigD::from_fitter_rig(rig);
        let (lower, upper) = param_bounds();
        let rest = rest_landmarks(&rig_d);
        let model_palm_span = palm_span(&rest);
        let rest_palm = std::array::from_fn(|i| rest[RIGID_PALM_LANDMARKS[i]]);

        let fingers = std::array::from_fn(|fi| {
            let chain = FINGER_CHAINS[fi];
            let own: Vec<&JointDof> = JOINT_DOFS
                .iter()
                .filter(|d| chain.contains(&d.joint))
                .collect();
            let first = own[0];
            let last = own[own.len() - 1];
            let last_sz = match last.kind {
                DofKind::Hinge => 1,
                DofKind::Saddle => 2,
                DofKind::Opposition => 3,
            };
            let landmarks: Vec<usize> = chain
                .iter()
                .filter_map(|&j| LANDMARK_JOINTS.iter().position(|&lj| lj == j))
                .collect();
            let curls: Vec<usize> = own
                .iter()
                .filter(|d| d.kind != DofKind::Opposition)
                .map(|d| GLOBAL_PARAMS + d.offset)
                .collect();
            FingerSpec {
                landmarks,
                param_range: (
                    GLOBAL_PARAMS + first.offset,
                    GLOBAL_PARAMS + last.offset + last_sz,
                ),
                curls,
            }
        });

        let mut bends = Vec::new();
        for fi in 1..5 {
            let chain = FINGER_CHAINS[fi];
            let lm_pts: [usize; 5] = [
                0,
                LANDMARK_JOINTS.iter().position(|&j| j == chain[1]).unwrap(),
                LANDMARK_JOINTS.iter().position(|&j| j == chain[2]).unwrap(),
                LANDMARK_JOINTS.iter().position(|&j| j == chain[3]).unwrap(),
                LANDMARK_JOINTS.iter().position(|&j| j == chain[4]).unwrap(),
            ];
            for k in 1..=3 {
                let lms = [lm_pts[k - 1], lm_pts[k], lm_pts[k + 1]];
                let flex_off = JOINT_DOFS
                    .iter()
                    .find(|d| d.joint == chain[k])
                    .unwrap()
                    .offset;
                bends.push(BendSpec {
                    flex_param: GLOBAL_PARAMS + flex_off,
                    landmarks: lms,
                    rest_angle: bend_angle(&rest, lms),
                });
            }
        }

        let pose_prior = PosePriorEval::new(priors.pose_prior.as_ref());
        let thumb_starts = pose_prior.thumb_starts();
        let collision = ThumbCollision::new(&rig_d.girth);
        let contact = ThumbContact::new(&rig_d.girth);

        Self {
            rig: rig_d,
            lower,
            upper,
            fingers,
            bends,
            rest_palm,
            model_palm_span,
            pose_prior,
            thumb_starts,
            collision,
            contact,
            order_constraints: Vec::new(),
            observation: HandObservation {
                points: [DVec3::ZERO; LANDMARK_COUNT],
                depth: 0.4,
            },
            params: [0.0; SINGLE_HAND_PARAMS],
            anchor: DQuat::IDENTITY,
            robust: true,
            last_error: f64::INFINITY,
            work_pose: [DQuat::IDENTITY; HAND_JOINT_COUNT],
            world_q: [DQuat::IDENTITY; HAND_JOINT_COUNT],
            world_p: [DVec3::ZERO; HAND_JOINT_COUNT],
            landmarks: [DVec3::ZERO; LANDMARK_COUNT],
        }
    }

    pub fn model_palm_span(&self) -> f64 {
        self.model_palm_span
    }

    pub fn residual_count(&self) -> usize {
        LANDMARK_COUNT * 3
            + self.pose_prior.count()
            + self.collision.count
            + 1 // ThumbContact
            + self.order_constraints.len() * 3
    }

    /// Evaluate the single-hand MAP residual vector for `p` into `out`.
    pub fn eval_residuals(&mut self, p: &[f64], out: &mut [f64]) {
        write_pose_from_params(&self.rig, self.anchor, p, &mut self.work_pose);
        forward_kinematics(
            &self.rig,
            &self.work_pose,
            &mut self.world_q,
            &mut self.world_p,
        );
        landmark_positions(&self.world_q, &self.world_p, &mut self.landmarks);

        let origin = self.landmarks[0];
        let depth = self.observation.depth;

        for i in 0..LANDMARK_COUNT {
            let lm = self.landmarks[i];
            let x = p[3] + lm.x - origin.x;
            let y = p[4] + lm.y - origin.y;
            let relative = lm.z - origin.z;
            let distance = -(p[5] + relative);
            let o = self.observation.points[i];
            let (plane_noise, depth_noise) = LANDMARK_NOISE[i];

            let ex = ((x / distance - o.x) * depth) / plane_noise;
            let ey = ((y / distance - o.y) * depth) / plane_noise;
            let ez = if i == 0 {
                0.0
            } else {
                let r_idx = DEPTH_REFERENCE[i] as usize;
                let ref_rel = self.landmarks[r_idx].z - origin.z;
                (relative - ref_rel - (o.z - self.observation.points[r_idx].z)) / depth_noise
            };

            let plane = if self.robust {
                robust_scale(ex * ex + ey * ey, PLANE_ROBUST_SCALE)
            } else {
                1.0
            };
            let deep = if self.robust {
                robust_scale(ez * ez, DEPTH_ROBUST_SCALE)
            } else {
                1.0
            };
            out[i * 3] = ex * plane;
            out[i * 3 + 1] = ey * plane;
            out[i * 3 + 2] = ez * deep;
        }

        let prior_start = LANDMARK_COUNT * 3;
        self.pose_prior.write(p, out, prior_start);
        let col_start = prior_start + self.pose_prior.count();
        self.collision.write(&self.world_p, out, col_start);
        let contact_start = col_start + self.collision.count;
        self.contact.write(&self.world_p, out, contact_start);

        let order_start = contact_start + 1;
        if !self.order_constraints.is_empty() {
            let wrist_t = DVec3::new(p[3], p[4], p[5]);
            for (idx, r) in self.order_constraints.iter().enumerate() {
                let j = order_start + idx * 3;
                let j3 = wrist_t + self.world_p[LANDMARK_JOINTS[3]] - origin;
                let j4 = wrist_t + self.world_p[LANDMARK_JOINTS[4]] - origin;
                let jb = wrist_t + self.world_p[LANDMARK_JOINTS[r.b]] - origin;
                let jb1 = wrist_t + self.world_p[LANDMARK_JOINTS[r.b + 1]] - origin;
                let a = j3.lerp(j4, r.t);
                let c = jb.lerp(jb1, r.s);
                out[j] = (r.dz - r.sign * (a.z - c.z)).max(0.0) / 0.001;
                out[j + 1] = ((c.x / c.z - a.x / a.z) * r.obs_depth - r.delta_x) / r.sigma;
                out[j + 2] = ((c.y / c.z - a.y / a.z) * r.obs_depth - r.delta_y) / r.sigma;
            }
        }
    }

    /// Compute camera-space joints for parameter vector `p` (assumes `eval_residuals(p)` was just called).
    pub fn camera_joints(&self, p: &[f64], out: &mut [DVec3; HAND_JOINT_COUNT]) {
        let origin = self.landmarks[0];
        let t = DVec3::new(p[3], p[4], p[5]);
        for j in 0..HAND_JOINT_COUNT {
            out[j] = t + self.world_p[j] - origin;
        }
    }

    /// Fold wrist rotation increment into `anchor` and zero `params[0..3]`.
    pub fn commit(&mut self) {
        let inc = rotation_vector_quat(self.params[0], self.params[1], self.params[2]);
        self.anchor = (inc * self.anchor).normalize();
        self.params[0] = 0.0;
        self.params[1] = 0.0;
        self.params[2] = 0.0;
    }

    /// Fit a single-frame observation using full multi-start cold start.
    pub fn solve_cold(
        &mut self,
        observation: HandObservation,
        order_model: Option<&OrderModelData>,
    ) {
        self.observation = observation;
        self.contact.select(&self.observation);
        self.order_constraints =
            build_order_constraints(&self.observation, &self.rig.girth, order_model);

        self.initialize_palm();
        let palm_params = self.params;
        let palm_anchor = self.anchor;

        let lower = self.lower;
        let upper = self.upper;
        let m = self.residual_count();

        // 3 starts: open (0.0), fist (0.7), and bendStart
        let mut start_solutions: Vec<([f64; SINGLE_HAND_PARAMS], Vec<f64>)> = Vec::with_capacity(3);
        self.robust = false;

        for &curl in &START_CURLS {
            self.params = palm_params;
            self.anchor = palm_anchor;
            for f in &self.fingers {
                for &k in &f.curls {
                    self.params[k] = curl * upper[k];
                }
            }
            let mut p = self.params;
            solve_least_squares(
                &lower,
                &upper,
                m,
                |x, out| self.eval_residuals(x, out),
                &mut p,
                COLD_ITERATIONS,
            );
            let mut res = vec![0.0; m];
            self.eval_residuals(&p, &mut res);
            start_solutions.push((p, res));
        }

        // bendStart
        {
            self.params = palm_params;
            self.anchor = palm_anchor;
            self.apply_bend_start();
            let mut p = self.params;
            solve_least_squares(
                &lower,
                &upper,
                m,
                |x, out| self.eval_residuals(x, out),
                &mut p,
                COLD_ITERATIONS,
            );
            let mut res = vec![0.0; m];
            self.eval_residuals(&p, &mut res);
            start_solutions.push((p, res));
        }

        // Base = lowest total residual start
        let base_idx = start_solutions
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                sum_of_squares(&a.1)
                    .partial_cmp(&sum_of_squares(&b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
            .unwrap_or(0);

        let mut combined = start_solutions[base_idx].0;
        let mut together = start_solutions[base_idx].0;

        for (fi, f) in self.fingers.iter().enumerate() {
            let pick = start_solutions
                .iter()
                .min_by(|a, b| {
                    let cost = |r: &[f64]| -> f64 {
                        f.landmarks
                            .iter()
                            .map(|&k| {
                                r[k * 3].powi(2) + r[k * 3 + 1].powi(2) + r[k * 3 + 2].powi(2)
                            })
                            .sum()
                    };
                    cost(&a.1)
                        .partial_cmp(&cost(&b.1))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap();
            let (from, to) = f.param_range;
            combined[from..to].copy_from_slice(&pick.0[from..to]);
            if fi == 0 {
                together[from..to].copy_from_slice(&pick.0[from..to]);
            }
        }

        let candidates = if combined == together {
            vec![combined]
        } else {
            vec![combined, together]
        };

        let mut best_params = combined;
        let mut best_cost = f64::INFINITY;
        for mut cand in candidates {
            self.anchor = palm_anchor;
            self.robust = false;
            solve_least_squares(
                &lower,
                &upper,
                m,
                |x, out| self.eval_residuals(x, out),
                &mut cand,
                COLD_ITERATIONS,
            );
            self.robust = true;
            let cost = solve_least_squares(
                &lower,
                &upper,
                m,
                |x, out| self.eval_residuals(x, out),
                &mut cand,
                COLD_ITERATIONS,
            );
            if cost < best_cost {
                best_cost = cost;
                best_params = cand;
            }
        }

        // Explore typical thumb poses (bestThumb) then refine full hand
        let mut thumb_cand = self.best_thumb(&best_params);
        self.robust = true;
        let thumb_cost = solve_least_squares(
            &lower,
            &upper,
            m,
            |x, out| self.eval_residuals(x, out),
            &mut thumb_cand,
            COLD_ITERATIONS,
        );
        if thumb_cost < best_cost {
            best_params = thumb_cand;
        }

        self.params = best_params;
        self.last_error = self.plane_error();
        self.commit();
    }

    fn best_thumb(&mut self, base: &[f64; SINGLE_HAND_PARAMS]) -> [f64; SINGLE_HAND_PARAMS] {
        let (from, to) = self.fingers[0].param_range;
        let mut thumb_lower = [0.0f64; 5];
        let mut thumb_upper = [0.0f64; 5];
        thumb_lower.copy_from_slice(&self.lower[from..to]);
        thumb_upper.copy_from_slice(&self.upper[from..to]);
        let m = self.residual_count();
        let starts = self.thumb_starts.clone();

        let mut best_thumb = [0.0f64; 5];
        best_thumb.copy_from_slice(&base[from..to]);
        let mut best_cost = f64::INFINITY;

        let mut full = *base;
        for start in starts {
            let mut thumb = start;
            for k in 0..5 {
                thumb[k] = thumb[k].clamp(thumb_lower[k], thumb_upper[k]);
            }
            let cost = solve_least_squares(
                &thumb_lower,
                &thumb_upper,
                m,
                |t_slice, out| {
                    full[from..to].copy_from_slice(t_slice);
                    self.eval_residuals(&full, out);
                },
                &mut thumb,
                THUMB_ITERATIONS,
            );
            if cost < best_cost {
                best_cost = cost;
                best_thumb = thumb;
            }
        }
        full[from..to].copy_from_slice(&best_thumb);
        full
    }

    fn apply_bend_start(&mut self) {
        let depth = self.observation.depth;
        let at: [DVec3; LANDMARK_COUNT] = std::array::from_fn(|i| {
            let p = self.observation.points[i];
            DVec3::new(p.x * depth, p.y * depth, p.z - depth)
        });
        for b in &self.bends {
            let bend = bend_angle(&at, b.landmarks) - b.rest_angle;
            self.params[b.flex_param] =
                bend.clamp(self.lower[b.flex_param], self.upper[b.flex_param]);
        }
    }

    fn initialize_palm(&mut self) {
        let depth = self.observation.depth;
        let observed: [DVec3; 4] = std::array::from_fn(|i| {
            let p = self.observation.points[RIGID_PALM_LANDMARKS[i]];
            DVec3::new(p.x * depth, p.y * depth, p.z - depth)
        });
        self.anchor = fit_rotation(&self.rest_palm, &observed);
        let offset = self.anchor * (centroid(&self.rest_palm) - self.rest_palm[0]);
        let wrist = centroid(&observed) - offset;
        self.params.fill(0.0);
        self.params[3] = wrist.x;
        self.params[4] = wrist.y;
        self.params[5] = wrist.z.min(self.upper[5]);
    }

    /// Image-plane RMS landmark fit error (meters at reference depth, un-robustified).
    pub fn plane_error(&mut self) -> f64 {
        let m = self.residual_count();
        let mut r = vec![0.0; m];
        let prev_robust = self.robust;
        self.robust = false;
        let p = self.params;
        self.eval_residuals(&p, &mut r);
        self.robust = prev_robust;

        let mut sum = 0.0;
        for i in 0..LANDMARK_COUNT {
            let noise = LANDMARK_NOISE[i].0;
            sum += (r[i * 3].powi(2) + r[i * 3 + 1].powi(2)) * noise * noise;
        }
        (sum / (LANDMARK_COUNT as f64 * 2.0)).sqrt()
    }

    pub fn last_error(&self) -> f32 {
        self.last_error as f32
    }

    pub fn angles(&self) -> [f32; HAND_ANGLE_COUNT] {
        std::array::from_fn(|i| self.params[GLOBAL_PARAMS + i] as f32)
    }

    /// Wrist orientation `[x, y, z, w]` in right-hand placement space.
    pub fn wrist_rotation(&self) -> [f32; 4] {
        [
            self.anchor.x as f32,
            self.anchor.y as f32,
            self.anchor.z as f32,
            self.anchor.w as f32,
        ]
    }

    /// Hand center in right-hand solver camera space (meters).
    pub fn hand_center(&mut self) -> DVec3 {
        let p = self.params;
        write_pose_from_params(&self.rig, self.anchor, &p, &mut self.work_pose);
        forward_kinematics(
            &self.rig,
            &self.work_pose,
            &mut self.world_q,
            &mut self.world_p,
        );
        landmark_positions(&self.world_q, &self.world_p, &mut self.landmarks);
        let (a, b) = CENTER_JOINTS;
        let offset = self.world_p[a].lerp(self.world_p[b], CENTER_RATIO) - self.landmarks[0];
        offset + DVec3::new(p[3], p[4], p[5])
    }
}

// ---------------------------------------------------------------------------
// Dual-hand 60D Joint Interaction Solver (HandInteraction.ts exact parity)
// ---------------------------------------------------------------------------

const DEPTH_FIT_SPREAD: f64 = 0.067;
const MAX_SHIFT: f64 = 1.0;
const FINGERTIP_TOUCH: f64 = 0.025;
const MAX_PARALLEL: f64 = std::f64::consts::FRAC_1_SQRT_2;
const TIP_DEPTH_SCALE: f64 = 0.005;
const PLACEMENT_ITERATIONS: usize = 30;
const TOUCH_STEPS: usize = 20;
const TOUCH_BISECTIONS: usize = 6;
const JOINT_ITERATIONS: usize = 10;
const COLLISION_CONTINUATION: [f64; 3] = [0.125, 0.25, 0.5];
const CONTINUATION_ITERATIONS: usize = 4;

struct HandBlock<'a> {
    fitter: &'a mut HandFitter,
    mirrored: bool,
    residual_count: usize,
    residuals: Vec<f64>,
    joints: [DVec3; HAND_JOINT_COUNT],
    axes: CapsuleAxes,
    placed: CapsuleAxes,
    center: DVec3,
    bone_centers: Vec<DVec3>,
    bone_bounds: Vec<f64>,
    extent: f64,
    cached_params: [f64; SINGLE_HAND_PARAMS],
}

impl<'a> HandBlock<'a> {
    fn new(fitter: &'a mut HandFitter, mirrored: bool, capsules: &[Capsule]) -> Self {
        let rc = fitter.residual_count();
        let n_caps = capsules.len();
        Self {
            fitter,
            mirrored,
            residual_count: rc,
            residuals: vec![0.0; rc],
            joints: [DVec3::ZERO; HAND_JOINT_COUNT],
            axes: CapsuleAxes::new(capsules.to_vec()),
            placed: CapsuleAxes::new(capsules.to_vec()),
            center: DVec3::ZERO,
            bone_centers: vec![DVec3::ZERO; n_caps],
            bone_bounds: vec![0.0; n_caps],
            extent: 0.0,
            cached_params: [f64::NAN; SINGLE_HAND_PARAMS],
        }
    }

    fn evaluate(&mut self, p: &[f64]) {
        if p == self.cached_params.as_slice() {
            return;
        }
        self.cached_params.copy_from_slice(p);
        self.fitter.eval_residuals(p, &mut self.residuals);
        self.fitter.camera_joints(p, &mut self.joints);
        if self.mirrored {
            for j in &mut self.joints {
                j.x = -j.x;
            }
        }
        let (ca, cb) = CENTER_JOINTS;
        self.center = self.joints[ca].lerp(self.joints[cb], CENTER_RATIO);
        self.axes.update(&self.joints);
        self.extent = 0.0;
        for (k, c) in self.axes.capsules.iter().enumerate() {
            let from = self.axes.from[k];
            let to = self.axes.to[k];
            self.bone_centers[k] = (from + to) * 0.5;
            self.bone_bounds[k] = from.distance(to) * 0.5 + c.radius;
            let reach = self.bone_centers[k].distance(self.center) + self.bone_bounds[k];
            if reach > self.extent {
                self.extent = reach;
            }
        }
    }

    fn place(&mut self, offset: DVec3) {
        for k in 0..self.axes.capsules.len() {
            self.placed.from[k] = self.axes.from[k] + offset;
            self.placed.to[k] = self.axes.to[k] + offset;
        }
    }
}

struct ContactGroup {
    bone: usize,
    partners: Vec<usize>,
    from_a: bool,
}

fn touching_in_image(a: &CapsuleAxes, b: &CapsuleAxes) -> Vec<(usize, usize)> {
    let project = |p: DVec3| DVec3::new(p.x / -p.z, p.y / -p.z, 0.0);
    let mut pairs = Vec::new();
    for (i, ca) in a.capsules.iter().enumerate() {
        let a0 = project(a.from[i]);
        let a1 = project(a.to[i]);
        let depth_a = -(a.from[i].z + a.to[i].z) * 0.5;
        for (j, cb) in b.capsules.iter().enumerate() {
            let depth = (depth_a - (b.from[j].z + b.to[j].z) * 0.5) * 0.5;
            let apart = segment_distance(a0, a1, project(b.from[j]), project(b.to[j])) * depth;
            if apart - ca.radius - cb.radius <= HANDS_CONTACT_REACH {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

fn tips_touching_in_image(
    a: &CapsuleAxes,
    b: &CapsuleAxes,
    distal: &[usize; 5],
) -> Vec<(usize, usize)> {
    let project = |p: DVec3| DVec3::new(p.x / -p.z, p.y / -p.z, 0.0);
    let mut pairs = Vec::new();
    for &i in distal {
        let a0 = project(a.from[i]);
        let a1 = project(a.to[i]);
        let da = (a1 - a0).normalize_or_zero();
        for &j in distal {
            let b0 = project(b.from[j]);
            let b1 = project(b.to[j]);
            let db = (b1 - b0).normalize_or_zero();
            let depth = -(a.to[i].z + b.to[j].z) * 0.5;
            if da.dot(db) < MAX_PARALLEL && a1.distance(b1) * depth < FINGERTIP_TOUCH {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

fn contact_groups(pairs: &[(usize, usize)]) -> Vec<ContactGroup> {
    let mut groups: Vec<ContactGroup> = Vec::new();
    let mut index: HashMap<(bool, usize), usize> = HashMap::new();
    let mut add = |bone: usize, partner: usize, from_a: bool| {
        let key = (from_a, bone);
        if let Some(&gi) = index.get(&key) {
            groups[gi].partners.push(partner);
        } else {
            index.insert(key, groups.len());
            groups.push(ContactGroup {
                bone,
                partners: vec![partner],
                from_a,
            });
        }
    };
    for &(i, j) in pairs {
        add(i, j, true);
        add(j, i, false);
    }
    groups
}

/// Jointly optimize two fitted hands (60D: `29 + 29 + 2`) with non-penetration & contact priors.
/// Updates both `HandFitter` instances in place (committed) and returns `[scale_a, scale_b]`
/// along the line of sight to multiply each hand's center by.
pub fn solve_two_hand_interaction(
    rig: &FitterRig,
    fitter_a: &mut HandFitter,
    mirrored_a: bool,
    fitter_b: &mut HandFitter,
    mirrored_b: bool,
) -> [f64; 2] {
    let capsules = hand_capsules(&rig.girth);
    let distal: [usize; 5] = std::array::from_fn(|fi| {
        let chain = FINGER_CHAINS[fi];
        let joint = chain[chain.len() - 2];
        capsules.iter().position(|c| c.joint == joint).unwrap_or(0)
    });

    let mut a = HandBlock::new(fitter_a, mirrored_a, &capsules);
    let mut b = HandBlock::new(fitter_b, mirrored_b, &capsules);
    let n_caps = capsules.len();
    const SHIFT: usize = SINGLE_HAND_PARAMS * 2;
    const JOINT_DIM: usize = SHIFT + 2; // 60

    let mut x0 = [0.0f64; JOINT_DIM];
    x0[..SINGLE_HAND_PARAMS].copy_from_slice(&a.fitter.params);
    x0[SINGLE_HAND_PARAMS..SHIFT].copy_from_slice(&b.fitter.params);
    a.evaluate(&x0[..SINGLE_HAND_PARAMS]);
    b.evaluate(&x0[SINGLE_HAND_PARAMS..SHIFT]);

    let mean_depth = (-a.center.z - b.center.z) * 0.5;
    let observed = (-a.center.z).max(1e-6).ln() - (-b.center.z).max(1e-6).ln();
    let contacts = contact_groups(&touching_in_image(&a.axes, &b.axes));
    let tips = tips_touching_in_image(&a.axes, &b.axes, &distal);

    let contact_start = a.residual_count + b.residual_count + 3;
    let tip_start = contact_start + contacts.len();
    let collision_start = tip_start + tips.len();
    let residual_count = collision_start + n_caps * n_caps;

    let eval_joint = |a: &mut HandBlock<'_>,
                      b: &mut HandBlock<'_>,
                      x: &[f64],
                      collision_weight: f64,
                      out: &mut [f64]| {
        a.evaluate(&x[..SINGLE_HAND_PARAMS]);
        b.evaluate(&x[SINGLE_HAND_PARAMS..SHIFT]);
        out[..a.residual_count].copy_from_slice(&a.residuals);
        out[a.residual_count..a.residual_count + b.residual_count].copy_from_slice(&b.residuals);

        let sa = x[SHIFT];
        let sb = x[SHIFT + 1];
        let mut k = a.residual_count + b.residual_count;
        out[k] = sa / DEPTH_FIT_SPREAD;
        k += 1;
        out[k] = sb / DEPTH_FIT_SPREAD;
        k += 1;
        out[k] = 0.0; // single photo: no temporal prior
        k += 1;

        let offset_a = a.center * sa.exp_m1();
        let offset_b = b.center * sb.exp_m1();
        a.place(offset_a);
        b.place(offset_b);

        for cg in &contacts {
            let mut min_gap = f64::INFINITY;
            for &p in &cg.partners {
                let d = if cg.from_a {
                    surface_distance(&a.placed, cg.bone, &b.placed, p)
                } else {
                    surface_distance(&a.placed, p, &b.placed, cg.bone)
                };
                if d < min_gap {
                    min_gap = d;
                }
            }
            out[k] = contact_residual(min_gap) / SQRT_2;
            k += 1;
        }
        for &(i, j) in &tips {
            out[k] = (a.placed.to[i].z - b.placed.to[j].z) / TIP_DEPTH_SCALE;
            k += 1;
        }

        out[collision_start..residual_count].fill(0.0);
        let t = (a.center + offset_a) - (b.center + offset_b);
        if t.length() > a.extent + b.extent {
            return;
        }
        let between = offset_a - offset_b;
        for i in 0..n_caps {
            for j in 0..n_caps {
                if (between + a.bone_centers[i] - b.bone_centers[j]).length()
                    <= a.bone_bounds[i] + b.bone_bounds[j]
                {
                    out[k] = collision_weight * penetration(&a.placed, i, &b.placed, j);
                }
                k += 1;
            }
        }
    };

    let mut scratch_res = vec![0.0f64; residual_count];
    let place = |a: &mut HandBlock<'_>,
                 b: &mut HandBlock<'_>,
                 start: f64,
                 weight: f64,
                 iterations: usize|
     -> [f64; JOINT_DIM] {
        let mut s = [(start - observed) * 0.5, -(start - observed) * 0.5];
        let mut x_work = x0;
        if iterations > 0 {
            let s_lower = [-MAX_SHIFT, -MAX_SHIFT];
            let s_upper = [MAX_SHIFT, MAX_SHIFT];
            solve_least_squares(
                &s_lower,
                &s_upper,
                residual_count,
                |sv, out| {
                    x_work[SHIFT] = sv[0];
                    x_work[SHIFT + 1] = sv[1];
                    eval_joint(a, b, &x_work, weight, out);
                },
                &mut s,
                iterations,
            );
        }
        x_work[SHIFT] = s[0];
        x_work[SHIFT + 1] = s[1];
        x_work
    };

    let mut best = place(&mut a, &mut b, observed, 1.0, PLACEMENT_ITERATIONS);
    eval_joint(&mut a, &mut b, &best, 1.0, &mut scratch_res);
    let is_touching = scratch_res[collision_start..].iter().any(|&r| r > 0.0);

    if is_touching || !tips.is_empty() {
        let apart = (a.extent + b.extent) / mean_depth.max(1e-6);
        let mut j_lower = [0.0f64; JOINT_DIM];
        let mut j_upper = [0.0f64; JOINT_DIM];
        j_lower[..SINGLE_HAND_PARAMS].copy_from_slice(&a.fitter.lower);
        j_lower[SINGLE_HAND_PARAMS..SHIFT].copy_from_slice(&b.fitter.lower);
        j_lower[SHIFT] = -MAX_SHIFT;
        j_lower[SHIFT + 1] = -MAX_SHIFT;
        j_upper[..SINGLE_HAND_PARAMS].copy_from_slice(&a.fitter.upper);
        j_upper[SINGLE_HAND_PARAMS..SHIFT].copy_from_slice(&b.fitter.upper);
        j_upper[SHIFT] = MAX_SHIFT;
        j_upper[SHIFT + 1] = MAX_SHIFT;

        // Hypothesis 1: interlaced (continuation from collision_weight 0 -> 1)
        let mut x_interlaced = place(&mut a, &mut b, observed, 0.0, PLACEMENT_ITERATIONS);
        for &w in &COLLISION_CONTINUATION {
            solve_least_squares(
                &j_lower,
                &j_upper,
                residual_count,
                |xv, out| eval_joint(&mut a, &mut b, xv, w, out),
                &mut x_interlaced,
                CONTINUATION_ITERATIONS,
            );
        }
        let cost_interlaced = solve_least_squares(
            &j_lower,
            &j_upper,
            residual_count,
            |xv, out| eval_joint(&mut a, &mut b, xv, 1.0, out),
            &mut x_interlaced,
            CONTINUATION_ITERATIONS,
        );

        // Hypothesis 2: separated (start from just-touching depth difference)
        let behind = if observed >= 0.0 { 1.0 } else { -1.0 };
        let mut free = apart;
        let mut hit = 0.0;
        for k in (0..TOUCH_STEPS).rev() {
            let t = apart * (k as f64) / (TOUCH_STEPS as f64);
            let probe = place(&mut a, &mut b, behind * t, 1.0, 0);
            eval_joint(&mut a, &mut b, &probe, 1.0, &mut scratch_res);
            if scratch_res[collision_start..].iter().any(|&r| r > 0.0) {
                hit = t;
                break;
            }
            free = t;
        }
        for _ in 0..TOUCH_BISECTIONS {
            let mid = (free + hit) * 0.5;
            let probe = place(&mut a, &mut b, behind * mid, 1.0, 0);
            eval_joint(&mut a, &mut b, &probe, 1.0, &mut scratch_res);
            if scratch_res[collision_start..].iter().any(|&r| r > 0.0) {
                hit = mid;
            } else {
                free = mid;
            }
        }
        let mut x_separated = place(&mut a, &mut b, behind * free, 1.0, PLACEMENT_ITERATIONS);
        let cost_separated = solve_least_squares(
            &j_lower,
            &j_upper,
            residual_count,
            |xv, out| eval_joint(&mut a, &mut b, xv, 1.0, out),
            &mut x_separated,
            JOINT_ITERATIONS,
        );

        best = if cost_separated < cost_interlaced {
            x_separated
        } else {
            x_interlaced
        };
        a.fitter.params.copy_from_slice(&best[..SINGLE_HAND_PARAMS]);
        b.fitter
            .params
            .copy_from_slice(&best[SINGLE_HAND_PARAMS..SHIFT]);
        a.fitter.commit();
        b.fitter.commit();
    }

    [best[SHIFT].exp(), best[SHIFT + 1].exp()]
}

/// Fitted pose output for a single detected hand.
#[derive(Debug, Clone)]
pub struct FittedHand {
    pub side: HandSide,
    pub score: f32,
    pub angles: [f32; HAND_ANGLE_COUNT],
    /// Unit quaternion `[x, y, z, w]` in right-hand placement space.
    pub wrist_rotation: [f32; 4],
    /// Hand center in camera coordinates (meters, `+X` right, `+Y` up, `-Z` forward).
    pub hand_center: [f32; 3],
    /// Normalized 2D landmarks `[x/w, y/h]` in `[0, 1]`.
    pub landmarks_2d_norm: [[f32; 2]; LANDMARK_COUNT],
    /// Image-plane RMS landmark fit error (meters).
    pub fit_error_m: f32,
}

/// Fit 1 or 2 detected hands from a single image, running 60D dual-hand interaction when 2 hands are present.
pub fn fit_detected_hands(
    hands: &[super::detector::DetectedHand],
    width: u32,
    height: u32,
    rig: &FitterRig,
    priors: &OptionalPriors,
) -> Vec<FittedHand> {
    if hands.is_empty() {
        return Vec::new();
    }

    // Disambiguate sides (highest-score hand first; prevent duplicate side assignment).
    let mut assigned: Vec<(HandSide, &super::detector::DetectedHand)> = Vec::new();
    let mut has_left = false;
    let mut has_right = false;
    for h in hands.iter().take(2) {
        let side = match h.side {
            HandSide::Left if !has_left => {
                has_left = true;
                HandSide::Left
            }
            HandSide::Right if !has_right => {
                has_right = true;
                HandSide::Right
            }
            HandSide::Left if !has_right => {
                has_right = true;
                HandSide::Right
            }
            HandSide::Right if !has_left => {
                has_left = true;
                HandSide::Left
            }
            _ => continue,
        };
        assigned.push((side, h));
    }

    let mut fitters: Vec<(HandSide, &super::detector::DetectedHand, HandFitter)> = assigned
        .into_iter()
        .map(|(side, det)| {
            let mut fitter = HandFitter::new(rig, priors);
            let mut obs = observe_hand(&det.landmarks_px, width, height, fitter.model_palm_span());
            if side == HandSide::Left {
                obs = mirror_observation(&obs);
            }
            fitter.solve_cold(obs, priors.order_model.as_ref());
            (side, det, fitter)
        })
        .collect();

    let mut scales = vec![1.0f64; fitters.len()];
    if fitters.len() == 2 {
        let (left_slice, right_slice) = fitters.split_at_mut(1);
        let (side_a, _, ref mut fa) = left_slice[0];
        let (side_b, _, ref mut fb) = right_slice[0];
        let s = solve_two_hand_interaction(
            rig,
            fa,
            side_a == HandSide::Left,
            fb,
            side_b == HandSide::Left,
        );
        scales[0] = s[0];
        scales[1] = s[1];
    }

    fitters
        .into_iter()
        .zip(scales)
        .map(|((side, det, mut fitter), scale)| {
            let mut center = fitter.hand_center() * scale;
            if side == HandSide::Left {
                center.x = -center.x;
            }
            FittedHand {
                side,
                score: det.score,
                angles: fitter.angles(),
                wrist_rotation: fitter.wrist_rotation(),
                hand_center: [center.x as f32, center.y as f32, center.z as f32],
                landmarks_2d_norm: det.landmarks_2d_norm,
                fit_error_m: fitter.last_error(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horn_rigid_rotation_recovers_known_quat() {
        let rest = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.03, 0.01, -0.02),
            DVec3::new(-0.02, 0.04, -0.05),
            DVec3::new(0.01, -0.03, -0.07),
        ];
        let target_q = DQuat::from_euler(glam::EulerRot::XYZ, 0.4, -0.7, 0.25).normalize();
        let shift = DVec3::new(0.12, -0.08, -0.45);
        let obs: Vec<DVec3> = rest.iter().map(|&p| target_q * p + shift).collect();
        let recovered = fit_rotation(&rest, &obs);
        let dot = recovered.dot(target_q).abs();
        assert!(
            dot > 0.999999,
            "expected exact rotation recovery, dot={dot}"
        );
    }

    #[test]
    fn lm_solves_bounded_rosenbrock_like() {
        let lower = [-1.0, -1.0];
        let upper = [0.5, 2.0];
        let mut p = [-0.5, 0.0];
        let cost = solve_least_squares(
            &lower,
            &upper,
            2,
            |x, out| {
                out[0] = x[0] - 0.8; // clamped at upper bound 0.5
                out[1] = x[1] - 1.2;
            },
            &mut p,
            30,
        );
        assert!((p[0] - 0.5).abs() < 1e-6);
        assert!((p[1] - 1.2).abs() < 1e-6);
        assert!((cost - 0.09).abs() < 1e-6);
    }
}
