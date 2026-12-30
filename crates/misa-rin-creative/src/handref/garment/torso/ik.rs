//! 人台末端拖拽句柄、GJK 肢体防穿透间隙检测与有界 Levenberg–Marquardt 末端 IK（`reach`）。

use super::figure::{lower_figure, lower_leg_contours};
use super::kinematics::{
    Figure, SeatSpec, SupportMode, SupportPoint, TorsoFrames, articulate, interpolate_frames,
    skin_support_point, torso_forward_kinematics,
};
use super::sdf::BodyShape;
use super::skeleton::{
    BodyHalf, JOINT_ANKLE_L, JOINT_ANKLE_R, JOINT_CHEST, JOINT_ELBOW_L, JOINT_ELBOW_R,
    JOINT_HIP_L, JOINT_HIP_R, JOINT_KNEE_L, JOINT_KNEE_R, JOINT_NECK, JOINT_PELVIS,
    JOINT_SHOULDER_L, JOINT_SHOULDER_R, JOINT_TOE_L, JOINT_TOE_R, JOINT_WRIST_L, JOINT_WRIST_R,
    TORSO_DOFS, TorsoAngles, torso_pose_from_angles,
};
use crate::handref::types::TORSO_ANGLE_COUNT;
use glam::{DVec3, Vec3};
use std::sync::OnceLock;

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
