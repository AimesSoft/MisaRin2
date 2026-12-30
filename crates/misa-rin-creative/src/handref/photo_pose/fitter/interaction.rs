//! Dual-hand 60D joint interaction solver and high-level `fit_detected_hands` entry point.

use glam::DVec3;
use std::collections::HashMap;
use std::f64::consts::SQRT_2;

use super::super::super::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT, HandSide};
use super::HandFitter;
use super::constraints::{
    Capsule, CapsuleAxes, HANDS_CONTACT_REACH, contact_residual, hand_capsules, penetration,
    surface_distance,
};
use super::math::{
    CENTER_JOINTS, CENTER_RATIO, FINGER_CHAINS, LANDMARK_COUNT, SINGLE_HAND_PARAMS,
    mirror_observation, observe_hand, segment_distance, solve_least_squares,
};
use super::rig::{FitterRig, OptionalPriors};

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
    hands: &[super::super::detector::DetectedHand],
    width: u32,
    height: u32,
    rig: &FitterRig,
    priors: &OptionalPriors,
) -> Vec<FittedHand> {
    if hands.is_empty() {
        return Vec::new();
    }

    // Disambiguate sides (highest-score hand first; prevent duplicate side assignment).
    let mut assigned: Vec<(HandSide, &super::super::detector::DetectedHand)> = Vec::new();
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

    let mut fitters: Vec<(HandSide, &super::super::detector::DetectedHand, HandFitter)> = assigned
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
