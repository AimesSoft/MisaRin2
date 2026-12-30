//! 人台基本形数据结构、圆凳/坐板/圆台支撑与前向运动学（FK / 落座 / 插值）。

use super::figure::lower_figure;
use super::skeleton::{
    BodyHalf, JOINT_ANKLE_L, JOINT_ANKLE_R, JOINT_HIP_L, JOINT_HIP_R, JOINT_KNEE_L, JOINT_KNEE_R,
    JOINT_PELVIS, TORSO_PARENT, TorsoAngles, torso_angles_by_preset, torso_pose_from_angles,
};
use crate::handref::types::TORSO_JOINT_COUNT;
use glam::{Quat, Vec3};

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
pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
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

pub(super) fn skin_support_point(figure: &Figure, frames: &TorsoFrames, pt: &SupportPoint) -> Vec3 {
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
