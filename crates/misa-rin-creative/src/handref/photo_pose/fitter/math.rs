//! Hand skeleton constants, observation model, Levenberg–Marquardt solver, Horn 1987 rotation fit, and FK.

use glam::{DQuat, DVec3};
use std::f64::consts::PI;

use super::super::super::types::{HAND_ANGLE_COUNT, HAND_JOINT_COUNT};
use super::rig::{BoneGirth, FitterRig};

// ---------------------------------------------------------------------------
// Skeleton, anatomy, and landmark calibration constants (HandRef exact parity)
// ---------------------------------------------------------------------------

pub const WRIST: usize = 0;
pub const LANDMARK_COUNT: usize = 21;
pub const GLOBAL_PARAMS: usize = 6;
pub const SINGLE_HAND_PARAMS: usize = GLOBAL_PARAMS + HAND_ANGLE_COUNT; // 29

pub(super) const PARENT: [i8; HAND_JOINT_COUNT] = [
    -1, // 0 wrist
    0, 1, 2, 3, // 1..4 thumb
    0, 5, 6, 7, 8, // 5..9 index
    0, 10, 11, 12, 13, // 10..14 middle
    0, 15, 16, 17, 18, // 15..19 ring
    0, 20, 21, 22, 23, // 20..24 pinky
];

pub(super) const CHILD: [i8; HAND_JOINT_COUNT] = [
    1, // 0 wrist -> first child (unused for bone segments)
    2, 3, 4, -1, // thumb
    6, 7, 8, 9, -1, // index
    11, 12, 13, 14, -1, // middle
    16, 17, 18, 19, -1, // ring
    21, 22, 23, 24, -1, // pinky
];

pub(super) const LANDMARK_JOINTS: [usize; LANDMARK_COUNT] = [
    0, // 0 wrist
    1, 2, 3, 4, // 1..4 thumb
    6, 7, 8, 9, // 5..8 index
    11, 12, 13, 14, // 9..12 middle
    16, 17, 18, 19, // 13..16 ring
    21, 22, 23, 24, // 17..20 pinky
];

pub(super) const DEPTH_REFERENCE: [i8; LANDMARK_COUNT] = [
    -1, // 0 wrist
    0, 1, 2, 3, // thumb
    0, 5, 6, 7, // index (knuckle 5 -> wrist 0)
    5, 9, 10, 11, // middle (knuckle 9 -> index knuckle 5)
    9, 13, 14, 15, // ring (knuckle 13 -> middle knuckle 9)
    13, 17, 18, 19, // pinky (knuckle 17 -> ring knuckle 13)
];

pub(super) const RIGID_PALM_LANDMARKS: [usize; 4] = [0, 1, 5, 9];
pub(super) const CENTER_JOINTS: (usize, usize) = (WRIST, 11); // wrist -> middle-finger-phalanx-proximal
pub(super) const CENTER_RATIO: f64 = 0.75;
pub(super) const THUMB_PRONATION: f64 = 1.2;

pub(super) const FINGER_CHAINS: [&[usize]; 5] = [
    &[1, 2, 3, 4],
    &[5, 6, 7, 8, 9],
    &[10, 11, 12, 13, 14],
    &[15, 16, 17, 18, 19],
    &[20, 21, 22, 23, 24],
];

pub(super) const PALM_BONES: [usize; 4] = [5, 10, 15, 20];
pub(super) const INDEX_KNUCKLE: usize = 6;
pub(super) const PINKY_KNUCKLE: usize = 21;

/// Calibrated MediaPipe landmark offsets in local joint coordinates (meters).
pub(super) const LANDMARK_OFFSETS: [[f64; 3]; LANDMARK_COUNT] = [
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
pub(super) const LANDMARK_NOISE: [(f64, f64); LANDMARK_COUNT] = [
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
pub(super) enum DofKind {
    Hinge,
    Saddle,
    Opposition,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct JointDof {
    pub(super) joint: usize,
    pub(super) kind: DofKind,
    /// Offset in the 23-element joint angle array.
    pub(super) offset: usize,
}

pub(super) const JOINT_DOFS: [JointDof; 17] = [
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

pub(super) fn deg(d: f64) -> f64 {
    d * PI / 180.0
}

pub(super) fn angle_bounds() -> ([f64; HAND_ANGLE_COUNT], [f64; HAND_ANGLE_COUNT]) {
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

pub(super) fn param_bounds() -> ([f64; SINGLE_HAND_PARAMS], [f64; SINGLE_HAND_PARAMS]) {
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

pub(super) fn finger_angle_indices(finger_idx: usize) -> Vec<usize> {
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
pub(super) const THUMB_CONDITION_OFFSETS: [usize; 6] = [5, 7, 8, 9, 11, 12];

// ---------------------------------------------------------------------------
// Observation geometry (geometry.ts exact parity)
// ---------------------------------------------------------------------------

pub(super) const WEBCAM_FOV_LONG_DEG: f64 = 77.0;
pub(super) const MEDIAPIPE_DEPTH_SCALE: f64 = 0.79;

/// Single-hand pinhole camera observation in right-hand space (camera at origin looking along `-Z`, `+Y` up).
#[derive(Debug, Clone)]
pub struct HandObservation {
    pub points: [DVec3; LANDMARK_COUNT],
    pub depth: f64,
}

pub fn webcam_focal(width: u32, height: u32) -> f64 {
    (width.max(height) as f64) * 0.5 / (deg(WEBCAM_FOV_LONG_DEG) * 0.5).tan()
}

pub(super) fn palm_span(points: &[DVec3; LANDMARK_COUNT]) -> f64 {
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

pub(super) const LM_DIFF_STEP: f64 = 1e-6;
pub(super) const LM_TOLERANCE: f64 = 1e-9;
pub(super) const LM_MAX_DAMPING: f64 = 1e10;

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

pub(super) fn cholesky_solve(a: &mut [f64], b: &mut [f64], n: usize) {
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
pub(super) fn sum_of_squares(v: &[f64]) -> f64 {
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

pub(super) fn centroid(points: &[DVec3]) -> DVec3 {
    let mut sum = DVec3::ZERO;
    for &p in points {
        sum += p;
    }
    sum / (points.len().max(1) as f64)
}

pub(super) fn largest_eigenvector_4x4(mut a: [[f64; 4]; 4]) -> [f64; 4] {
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
pub(super) struct RigD {
    pub(super) positions: [DVec3; HAND_JOINT_COUNT],
    pub(super) quaternions: [DQuat; HAND_JOINT_COUNT],
    pub(super) local_quaternions: [DQuat; HAND_JOINT_COUNT],
    pub(super) local_offsets: [DVec3; HAND_JOINT_COUNT],
    pub(super) girth: [BoneGirth; HAND_JOINT_COUNT],
}

impl RigD {
    pub(super) fn from_fitter_rig(r: &FitterRig) -> Self {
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
pub(super) fn rotation_vector_quat(x: f64, y: f64, z: f64) -> DQuat {
    let angle = (x * x + y * y + z * z).sqrt();
    if angle < 1e-12 {
        DQuat::IDENTITY
    } else {
        DQuat::from_axis_angle(DVec3::new(x / angle, y / angle, z / angle), angle)
    }
}

#[inline]
pub(super) fn thumb_base_rotation(lift: f64, across: f64, twist: f64) -> DQuat {
    let pronation = -(lift + across) * THUMB_PRONATION + twist;
    DQuat::from_rotation_y(lift)
        * DQuat::from_rotation_x(-across)
        * DQuat::from_rotation_z(pronation)
}

pub(super) fn write_pose_from_params(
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

pub(super) fn forward_kinematics(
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

pub(super) fn landmark_positions(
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

pub(super) fn rest_landmarks(rig: &RigD) -> [DVec3; LANDMARK_COUNT] {
    let mut out = [DVec3::ZERO; LANDMARK_COUNT];
    landmark_positions(&rig.quaternions, &rig.positions, &mut out);
    out
}
