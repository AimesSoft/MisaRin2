//! Capsule collision/contact terms, 5-finger GMM pose prior evaluator, and occlusion order constraints.

use glam::DVec3;
use std::collections::HashMap;

use super::super::super::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT};
use super::math::{
    CHILD, FINGER_CHAINS, GLOBAL_PARAMS, HandObservation, INDEX_KNUCKLE, LANDMARK_COUNT,
    LANDMARK_JOINTS, LANDMARK_NOISE, PALM_BONES, PINKY_KNUCKLE, THUMB_CONDITION_OFFSETS, WRIST,
    segment_distance,
};
use super::rig::{BoneGirth, FingerGmm, OrderModelData, PosePriorData};

// ---------------------------------------------------------------------------
// Capsule collision & contact priors (collision.ts exact parity)
// ---------------------------------------------------------------------------

pub(super) const COLLISION_SLACK: f64 = 0.005;
pub(super) const COLLISION_SIGMA: f64 = 0.001;
pub(super) const THUMB_CONTACT_REACH: f64 = 0.008;
pub(super) const HANDS_CONTACT_REACH: f64 = 0.004;
pub(super) const CONTACT_SCALE: f64 = 0.005;

#[derive(Debug, Clone, Copy)]
pub(super) struct Capsule {
    pub(super) joint: usize,
    pub(super) radius: f64,
    pub(super) layer: f64,
}

pub(super) fn bone_capsules(girth: &[BoneGirth; HAND_JOINT_COUNT], joint: usize) -> Vec<Capsule> {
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

pub(super) fn finger_capsules(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Vec<Capsule> {
    let mut out = Vec::new();
    for f in 1..5 {
        for &j in &FINGER_CHAINS[f][0..4] {
            out.extend(bone_capsules(girth, j));
        }
    }
    out
}

pub(super) fn hand_capsules(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Vec<Capsule> {
    let mut out = Vec::new();
    for j in 1..HAND_JOINT_COUNT {
        if CHILD[j] >= 0 {
            out.extend(bone_capsules(girth, j));
        }
    }
    out
}

#[derive(Debug, Clone)]
pub(super) struct CapsuleAxes {
    pub(super) capsules: Vec<Capsule>,
    pub(super) from: Vec<DVec3>,
    pub(super) to: Vec<DVec3>,
}

impl CapsuleAxes {
    pub(super) fn new(capsules: Vec<Capsule>) -> Self {
        let n = capsules.len();
        Self {
            capsules,
            from: vec![DVec3::ZERO; n],
            to: vec![DVec3::ZERO; n],
        }
    }

    pub(super) fn update(&mut self, joints: &[DVec3; HAND_JOINT_COUNT]) {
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
pub(super) fn surface_distance(a: &CapsuleAxes, i: usize, b: &CapsuleAxes, j: usize) -> f64 {
    segment_distance(a.from[i], a.to[i], b.from[j], b.to[j])
        - a.capsules[i].radius
        - b.capsules[j].radius
}

#[inline]
pub(super) fn penetration(a: &CapsuleAxes, i: usize, b: &CapsuleAxes, j: usize) -> f64 {
    (-COLLISION_SLACK - surface_distance(a, i, b, j)).max(0.0) / COLLISION_SIGMA
}

#[inline]
pub(super) fn contact_residual(gap: f64) -> f64 {
    let g = gap.max(0.0) / CONTACT_SCALE;
    (2.0 * (g * g).ln_1p()).sqrt()
}

#[derive(Debug, Clone)]
pub(super) struct ThumbCollision {
    pub(super) axes: CapsuleAxes,
    pub(super) thumb_count: usize,
    pub(super) count: usize,
}

impl ThumbCollision {
    pub(super) fn new(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Self {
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

    pub(super) fn write(
        &mut self,
        joint_p: &[DVec3; HAND_JOINT_COUNT],
        out: &mut [f64],
        start: usize,
    ) {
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
pub(super) struct ThumbContact {
    pub(super) axes: CapsuleAxes,
    pub(super) ends: Vec<(usize, usize)>,
    pub(super) partners: Vec<usize>,
}

impl ThumbContact {
    pub(super) fn new(girth: &[BoneGirth; HAND_JOINT_COUNT]) -> Self {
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

    pub(super) fn select(&mut self, obs: &HandObservation) {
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

    pub(super) fn write(
        &mut self,
        joint_p: &[DVec3; HAND_JOINT_COUNT],
        out: &mut [f64],
        start: usize,
    ) {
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
pub(super) enum PosePriorEval {
    Learned {
        fingers: [FingerGmmState; 5],
        total_count: usize,
    },
    Fallback {
        sigmas: [f64; HAND_ANGLE_COUNT],
    },
}

#[derive(Debug, Clone)]
pub(super) struct FingerGmmState {
    gmm: FingerGmm,
    last_z: Vec<f64>,
    last_out: Vec<f64>,
    z_buf: Vec<f64>,
    whitened: Vec<Vec<f64>>,
    gates: Vec<f64>,
    costs: Vec<f64>,
}

impl PosePriorEval {
    pub(super) fn new(data: Option<&PosePriorData>) -> Self {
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

    pub(super) fn count(&self) -> usize {
        match self {
            Self::Learned { total_count, .. } => *total_count,
            Self::Fallback { .. } => HAND_ANGLE_COUNT,
        }
    }

    pub(super) fn thumb_starts(&self) -> Vec<[f64; 5]> {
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

    pub(super) fn write(&mut self, p: &[f64], out: &mut [f64], mut start: usize) {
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

pub(super) fn log_sum_exp(costs: &[f64]) -> f64 {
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
pub(super) struct ActiveOrderConstraint {
    pub(super) b: usize,
    pub(super) t: f64,
    pub(super) s: f64,
    pub(super) dz: f64,
    pub(super) sign: f64,
    pub(super) delta_x: f64,
    pub(super) delta_y: f64,
    pub(super) sigma: f64,
    pub(super) obs_depth: f64,
}

pub(super) fn build_order_constraints(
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

pub(super) fn closest_2d(a0: DVec3, a1: DVec3, b0: DVec3, b1: DVec3) -> (f64, f64, f64) {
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

pub(super) fn order_vote(model: &OrderModelData, obs: &HandObservation, b: usize) -> i8 {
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
