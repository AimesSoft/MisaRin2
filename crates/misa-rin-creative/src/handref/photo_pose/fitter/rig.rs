//! Rig definition, bone girth, and optional JSON prior loaders (`posePrior.json` / `orderModel.json`).

use glam::{DQuat, DVec3};
use serde::Deserialize;

use super::super::super::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT};
use super::math::{PARENT, finger_angle_indices};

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
    pub(super) fingers: [FingerGmm; 5],
}

#[derive(Debug, Clone)]
pub(super) struct FingerGmm {
    pub(super) cond_dim: usize,
    pub(super) angle_indices: Vec<usize>,
    pub(super) components: Vec<GmmComponent>,
    pub(super) floor: f64,
}

#[derive(Debug, Clone)]
pub(super) struct GmmComponent {
    pub(super) mean: Vec<f64>,
    pub(super) whiten: Vec<f64>,
    pub(super) gate: f64,
    pub(super) offset: f64,
}

/// Parsed and validated `orderModel.json` (12D 5-NN thumb-over-finger occlusion order classifier).
#[derive(Debug, Clone)]
pub struct OrderModelData {
    pub(super) scale: [f64; 12],
    pub(super) weights: Vec<[f64; 12]>,
    pub(super) signs: Vec<i8>,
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
