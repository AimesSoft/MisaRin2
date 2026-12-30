//! Complete Rust port of HandRef's `HandFitter`, `HandInteraction`, anatomical constraints,
//! bounded Levenberg–Marquardt solver, Horn 1987 rigid rotation fit, and optional external priors
//! (`posePrior.json` 28D 32-component GMM + `orderModel.json` 12D 5-NN occlusion order).

mod constraints;
mod interaction;
mod math;
mod rig;

pub use interaction::{FittedHand, fit_detected_hands, solve_two_hand_interaction};
pub use math::{
    GLOBAL_PARAMS, HandObservation, LANDMARK_COUNT, SINGLE_HAND_PARAMS, WRIST, fit_rotation,
    mirror_observation, observe_hand, segment_distance, solve_least_squares, webcam_focal,
};
pub use rig::{
    BoneGirth, FitterRig, OptionalPriors, OrderModelData, PosePriorData, load_order_model_json,
    load_pose_prior_json,
};

use constraints::{
    ActiveOrderConstraint, PosePriorEval, ThumbCollision, ThumbContact, build_order_constraints,
};
use glam::{DQuat, DVec3};
use math::{
    CENTER_JOINTS, CENTER_RATIO, DEPTH_REFERENCE, DofKind, FINGER_CHAINS, JOINT_DOFS, JointDof,
    LANDMARK_JOINTS, LANDMARK_NOISE, RIGID_PALM_LANDMARKS, RigD, centroid, forward_kinematics,
    landmark_positions, palm_span, param_bounds, rest_landmarks, rotation_vector_quat,
    sum_of_squares, write_pose_from_params,
};

use super::super::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT};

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
