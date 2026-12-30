//! 视口相机投影、3D 关节弧线/扭转环 Gizmo 叠加层、命中测试、拖拽交互与服装取景框点集。

use super::figure::figure_for;
use super::ik::{TorsoHandle, approach_angles, follow_orbit, reach, torso_handles};
use super::kinematics::{
    Figure, PrimitiveShape, SeatSpec, SupportMode, TorsoFrames, articulate,
    torso_forward_kinematics,
};
use super::sdf::{BodyShape, primitive_sdf, smooth_union};
use super::skeleton::{
    BodyHalf, JOINT_CHEST, JOINT_ELBOW_L, JOINT_ELBOW_R, JOINT_KNEE_L, JOINT_KNEE_R, JOINT_NECK,
    JOINT_PELVIS, JOINT_SHOULDER_L, JOINT_SHOULDER_R, JOINT_WRIST_L, JOINT_WRIST_R, TORSO_CHILD,
    TORSO_DOFS, TORSO_PARENT, TORSO_SCALE, TorsoAngles, TorsoDofSpec, torso_pose_from_angles,
};
use crate::handref::types::{
    GarmentKind, HandRefCamera, OverlayCircle, OverlayLine, OverlayPolyline, ShirtFit, ShirtSleeve,
    UpperFigure, ViewportOverlay,
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

// ============================================================================
// 关节弧线 Gizmo (`ViewportOverlay`) 与指针命中/拖拽交互
// ============================================================================

/// 相机投影辅助。
pub struct ViewportProjector {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub width: f32,
    pub height: f32,
}

impl ViewportProjector {
    pub fn from_camera(cam: &HandRefCamera, width: u32, height: u32) -> Self {
        let eye = Vec3::from_array(cam.eye);
        let target = Vec3::from_array(cam.target);
        let up = Vec3::from_array(cam.up).normalize_or(Vec3::Y);
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let view = Mat4::look_at_rh(eye, target, up);
        let proj = Mat4::perspective_rh(cam.fov_deg.to_radians(), w / h, 0.01, 20.0);
        Self {
            view_proj: proj * view,
            eye,
            width: w,
            height: h,
        }
    }

    pub fn project_body_point(&self, figure: &Figure, body_p: Vec3) -> Option<[f32; 2]> {
        let scene_p = (body_p - figure.center) * TORSO_SCALE;
        let clip = self.view_proj * Vec4::new(scene_p.x, scene_p.y, scene_p.z, 1.0);
        if clip.w <= 1e-5 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some([
            (ndc.x * 0.5 + 0.5) * self.width,
            (0.5 - ndc.y * 0.5) * self.height,
        ])
    }

    /// 将屏幕像素转为人体空间射线 `(origin, dir)`。
    pub fn unproject_body_ray(&self, figure: &Figure, px: f32, py: f32) -> (Vec3, Vec3) {
        let inv = self.view_proj.inverse();
        let nx = (px / self.width) * 2.0 - 1.0;
        let ny = 1.0 - (py / self.height) * 2.0;
        let p_near = inv * Vec4::new(nx, ny, -1.0, 1.0);
        let p_far = inv * Vec4::new(nx, ny, 1.0, 1.0);
        let w_near = p_near.truncate() / p_near.w.max(1e-6);
        let w_far = p_far.truncate() / p_far.w.max(1e-6);
        let dir = (w_far - w_near).normalize_or(Vec3::NEG_Z);
        let origin_body = w_near / TORSO_SCALE + figure.center;
        (origin_body, dir)
    }

    pub fn eye_in_body(&self, figure: &Figure) -> Vec3 {
        self.eye / TORSO_SCALE + figure.center
    }
}

/// 弧上相邻采样点的角度步长（4°，对应 `arcs.ts:ARC_STEP`）。
pub const ARC_STEP: f32 = 4.0 * PI / 180.0;
const TRUNK_RING: f32 = 0.25;
const LIMB_RING_UPPER: f32 = 0.10;
const LIMB_RING_LOWER: f32 = 0.14;
const RING_AT: f32 = 0.30;
/// 扭转引导圆环的一整圈分段数（对应 `arcs.ts:RING_POINTS = 72`）。
pub const RING_POINTS: usize = 72;

const GIZMO_DOT_RADIUS: f32 = 7.0;
const GIZMO_GRAB_RADIUS: f32 = 20.0;
const GIZMO_GRIP_START: f32 = 12.0;
const GIZMO_GRIP_END: f32 = 64.0;
const GIZMO_RING_GRIP: f32 = 60.0 * PI / 180.0;
const GIZMO_ARC_DETOUR: f32 = 12.0;
const GIZMO_RING_DETOUR: f32 = 2.0;
const GIZMO_AMBIGUOUS: f32 = 12.0;
const GIZMO_HEADS_APART: f32 = 24.0;
const GIZMO_SIGHT_RANGE: f32 = 0.60;
const GIZMO_SIGHT_STEP: f32 = 0.008;

/// 跟随某关节刚体运动的局部偏移点（对应 `arcs.ts:Carried`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarriedPoint {
    pub joint: usize,
    pub offset: Vec3,
}

/// 扭转自由度绕骨骼自身 Y 轴旋转一整圈的 72 段引导圆环（对应 `arcs.ts:ringThrough`）。
#[derive(Debug, Clone)]
pub struct TwistRing {
    pub center: Vec3,
    pub line: Vec<Vec3>,
}

/// 获取某个控制点在微调界面上展示的自由度规格列表（对应 `arcs.ts:handleAxes`）。
pub fn handle_axes(handle: &TorsoHandle) -> Vec<TorsoDofSpec> {
    if handle.joint == JOINT_KNEE_R || handle.joint == JOINT_KNEE_L {
        handle.dofs.iter().map(|&i| TORSO_DOFS[i]).collect()
    } else {
        TORSO_DOFS
            .iter()
            .copied()
            .filter(|d| d.joint == handle.joint)
            .collect()
    }
}

/// 计算调节单个自由度 `dof_idx` 时所拖动的受控点（摆动为末端点本身，扭转为套在骨骼上正对镜头的圆环点，对齐 `arcs.ts:draggedPoint`）。
pub fn dragged_point(
    figure: &Figure,
    handle: &TorsoHandle,
    angles: &TorsoAngles,
    dof_idx: usize,
    eye_body: Vec3,
    seat: Option<SeatSpec>,
) -> CarriedPoint {
    let spec = TORSO_DOFS[dof_idx];
    if spec.joint != handle.joint || !spec.twist {
        return CarriedPoint {
            joint: handle.end_joint,
            offset: Vec3::ZERO,
        };
    }
    let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
    let frames = torso_forward_kinematics(figure, angles, mode);
    let mut facing = frames.q[handle.joint].conjugate() * (eye_body - frames.p[handle.joint]);
    facing.y = 0.0;
    let central = matches!(handle.joint, JOINT_PELVIS | JOINT_CHEST | JOINT_NECK);
    let ring_r = if central {
        TRUNK_RING
    } else if figure.half == BodyHalf::Upper {
        LIMB_RING_UPPER
    } else {
        LIMB_RING_LOWER
    };
    let child = TORSO_CHILD[handle.joint];
    let y_off = if child >= 0 {
        figure.offsets[child as usize].y * RING_AT
    } else {
        0.0
    };
    let dir = facing.normalize_or(Vec3::Z);
    CarriedPoint {
        joint: handle.joint,
        offset: Vec3::new(dir.x * ring_r, y_off, dir.z * ring_r),
    }
}

/// 生成受控点绕所在骨骼自身 Y 轴旋转一整圈的 72 段闭合圆环（73 个采样点首尾相接，对齐 `arcs.ts:ringThrough`）。
pub fn ring_through(
    figure: &Figure,
    point: CarriedPoint,
    angles: &TorsoAngles,
    seat: Option<SeatSpec>,
) -> TwistRing {
    let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
    let frames = torso_forward_kinematics(figure, angles, mode);
    let place = |v: Vec3| -> Vec3 { frames.p[point.joint] + frames.q[point.joint] * v };
    let center = place(Vec3::new(0.0, point.offset.y, 0.0));
    let mut line = Vec::with_capacity(RING_POINTS + 1);
    for k in 0..=RING_POINTS {
        let ang = (k as f32 / RING_POINTS as f32) * TAU;
        line.push(place(Quat::from_rotation_y(ang) * point.offset));
    }
    TwistRing { center, line }
}

/// 计算单自由度 `dof_idx` 从下限到上限扫过的人体空间圆弧点列（固定转轴高度防勾脚压扁，对齐 `arcs.ts:dofArc`）。
pub fn dof_arc(
    figure: &Figure,
    point: CarriedPoint,
    angles: &TorsoAngles,
    dof_idx: usize,
    seat: Option<SeatSpec>,
) -> Vec<Vec3> {
    let spec = TORSO_DOFS[dof_idx];
    let lo = spec.min_rad();
    let hi = spec.max_rad();
    let count = ((hi - lo) / ARC_STEP).ceil().max(1.0) as usize + 1;
    let pivot = spec.joint;
    let height = if figure.grounded {
        let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
        torso_forward_kinematics(figure, angles, mode).p[pivot].y
    } else {
        0.0
    };
    let mut turned = *angles;
    let mut pts = Vec::with_capacity(count);
    for k in 0..count {
        let share = k as f32 / (count - 1) as f32;
        turned[dof_idx] = lo + (hi - lo) * share;
        let f = articulate(figure, &torso_pose_from_angles(&turned));
        let mut at = f.p[point.joint] + f.q[point.joint] * point.offset;
        if figure.grounded {
            at.y += height - f.p[pivot].y;
        }
        pts.push(at);
    }
    pts
}

/// 采样指定自由度（绕活动下限到上限）在人体空间中扫过的圆弧点列。
pub fn sample_dof_arc(
    figure: &Figure,
    handle: &TorsoHandle,
    angles: &TorsoAngles,
    dof_idx: usize,
    eye_body: Vec3,
    seat: Option<SeatSpec>,
) -> Vec<Vec3> {
    let pt = dragged_point(figure, handle, angles, dof_idx, eye_body, seat);
    dof_arc(figure, pt, angles, dof_idx, seat)
}

#[inline]
fn screen_apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[inline]
fn project_share(a: [f32; 2], b: [f32; 2], pointer: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let denom = dx * dx + dy * dy;
    if denom <= 1e-8 {
        0.0
    } else {
        (((pointer[0] - a[0]) * dx + (pointer[1] - a[1]) * dy) / denom).clamp(0.0, 1.0)
    }
}

/// 取屏幕折线在连续参数 `t ∈ [0, line.len() - 1]` 处的插值坐标（对齐 `arcs.ts:pointAlong`）。
pub fn point_along(line: &[[f32; 2]], t: f32) -> [f32; 2] {
    if line.is_empty() {
        return [0.0, 0.0];
    }
    if line.len() == 1 {
        return line[0];
    }
    let last = (line.len() - 1) as f32;
    let tc = t.clamp(0.0, last);
    let k = (tc.floor() as usize).min(line.len() - 2);
    let frac = tc - k as f32;
    [
        line[k][0] + (line[k + 1][0] - line[k][0]) * frac,
        line[k][1] + (line[k + 1][1] - line[k][1]) * frac,
    ]
}

/// 计算指针到屏幕折线的最短像素距离（对齐 `arcs.ts:distanceTo`）。
pub fn distance_to_polyline(line: &[[f32; 2]], to: [f32; 2]) -> f32 {
    let mut best = f32::INFINITY;
    for i in 1..line.len() {
        let t = project_share(line[i - 1], line[i], to);
        best = best.min(screen_apart(point_along(line, (i - 1) as f32 + t), to));
    }
    best
}

/// 从屏幕折线上的当前参数 `t` 出发，沿折线局部连续滑动到最接近 `pointer` 的位置（1:1 对齐 `arcs.ts:110-131:slideAlong`）。
///
/// 只逐段向前滑动并在变远超过 `detour` 时停下，防止弧线或扭转环侧对镜头前后重影时跳到另一头。
pub fn slide_along(line: &[[f32; 2]], t: f32, pointer: [f32; 2], detour: f32) -> f32 {
    if line.len() < 2 {
        return 0.0;
    }
    let last = (line.len() - 1) as f32;
    let t = t.clamp(0.0, last);
    let following = |at: f32, way: i32| -> f32 {
        if way > 0 {
            (at.floor() + 1.0).min(last)
        } else {
            (at.ceil() - 1.0).max(0.0)
        }
    };
    let distance = |at: f32| -> f32 { screen_apart(point_along(line, at), pointer) };
    let nearest = |at: f32, way: i32| -> f32 {
        let to = following(at, way);
        let a = point_along(line, at);
        let b = point_along(line, to);
        let share = project_share(a, b, pointer);
        at + (to - at) * share
    };
    let roomy = if t < last * 0.5 { 1 } else { -1 };
    let slide = |way: i32| -> f32 {
        let mut best = t;
        let bound = if way > 0 { last } else { 0.0 };
        let mut at = t;
        while (at - bound).abs() > 1e-6 && distance(at) <= distance(best) + detour {
            let next = nearest(at, way);
            if distance(next) < distance(best) {
                best = next;
            }
            at = following(at, way);
        }
        best
    };
    let preferred = slide(roomy);
    let other = slide(-roomy);
    if (preferred - t).abs() > 1e-6 && distance(preferred) <= distance(other) + GIZMO_AMBIGUOUS {
        preferred
    } else {
        other
    }
}

fn position_on_arc(line_len: usize, dof_idx: usize, value_rad: f32) -> f32 {
    if line_len < 2 {
        return 0.0;
    }
    let spec = TORSO_DOFS[dof_idx];
    let lo = spec.min_rad();
    let hi = spec.max_rad();
    let share = if (hi - lo).abs() > 1e-8 {
        ((value_rad - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    share * (line_len - 1) as f32
}

/// 截取弧线在受控点 `t` 单侧可供拖动的加粗提示段（圆弧让开圆点 12..64px，圆环从 t 起不超过 60°，对齐 `PoseHandles.ts:gripSide`）。
fn grip_side(line: &[[f32; 2]], t: f32, way: i32, is_ring: bool) -> Vec<[f32; 2]> {
    if line.len() < 2 {
        return Vec::new();
    }
    let start = if is_ring { 0.0 } else { GIZMO_GRIP_START };
    let farthest = if is_ring {
        GIZMO_RING_GRIP / ARC_STEP
    } else {
        f32::INFINITY
    };
    let mut side: Vec<[f32; 2]> = Vec::new();
    let mut from = point_along(line, t);
    let mut walked = 0.0f32;
    let mut k = if way > 0 {
        t.floor() as isize + 1
    } else {
        t.ceil() as isize - 1
    };
    while k >= 0
        && (k as usize) < line.len()
        && walked < GIZMO_GRIP_END
        && (k as f32 - t).abs() <= farthest
    {
        let to = line[k as usize];
        let length = screen_apart(from, to);
        if length > 1e-6 {
            let at = |along: f32| -> [f32; 2] {
                let s = ((along - walked) / length).clamp(0.0, 1.0);
                [
                    from[0] + (to[0] - from[0]) * s,
                    from[1] + (to[1] - from[1]) * s,
                ]
            };
            if walked <= start && walked + length > start {
                side.push(at(start));
            }
            if walked + length > start {
                side.push(if walked + length > GIZMO_GRIP_END {
                    at(GIZMO_GRIP_END)
                } else {
                    to
                });
            }
            walked += length;
        }
        from = to;
        k += way as isize;
    }
    side
}

fn direction_at_end(line: &[[f32; 2]]) -> Option<[f32; 2]> {
    if line.len() < 2 {
        return None;
    }
    let a = line[line.len() - 2];
    let b = line[line.len() - 1];
    let len = screen_apart(a, b);
    if len <= 1e-5 {
        None
    } else {
        Some([(b[0] - a[0]) / len, (b[1] - a[1]) / len])
    }
}

fn push_arrowhead(polylines: &mut Vec<OverlayPolyline>, grip: &[[f32; 2]], color: [u8; 4]) {
    let Some(d) = direction_at_end(grip) else {
        return;
    };
    let tip = grip[grip.len() - 1];
    let apex = [tip[0] + 9.0 * d[0], tip[1] + 9.0 * d[1]];
    let wing_l = [
        tip[0] - 3.0 * d[0] - 6.0 * d[1],
        tip[1] - 3.0 * d[1] + 6.0 * d[0],
    ];
    let wing_r = [
        tip[0] - 3.0 * d[0] + 6.0 * d[1],
        tip[1] - 3.0 * d[1] - 6.0 * d[0],
    ];
    let base_mid = [(wing_l[0] + wing_r[0]) * 0.5, (wing_l[1] + wing_r[1]) * 0.5];
    let inner_l = [
        (wing_l[0] + base_mid[0]) * 0.5,
        (wing_l[1] + base_mid[1]) * 0.5,
    ];
    let inner_r = [
        (wing_r[0] + base_mid[0]) * 0.5,
        (wing_r[1] + base_mid[1]) * 0.5,
    ];
    // 外轮廓 + 内部填充笔画，在软件光栅器中呈现与 SVG 实心箭头一致的清晰三角头
    polylines.push(OverlayPolyline {
        points: vec![wing_l, apex, wing_r, wing_l],
        width: 1.8,
        color,
        dashed: false,
    });
    polylines.push(OverlayPolyline {
        points: vec![inner_l, apex, inner_r],
        width: 2.2,
        color,
        dashed: false,
    });
}

fn trunk_distance_direct(figure: &Figure, frames: &TorsoFrames, p: Vec3) -> f32 {
    let mut d = f32::INFINITY;
    for prim in &figure.primitives {
        if prim.is_limb {
            continue;
        }
        let rp =
            figure.rest[prim.joint] + frames.q[prim.joint].conjugate() * (p - frames.p[prim.joint]);
        let pd = primitive_sdf(prim, rp);
        d = if !d.is_finite() {
            pd
        } else {
            smooth_union(d, pd, prim.blend)
        };
    }
    d
}

/// 沿视线向镜头步进检测点 `pt` 是否被躯干遮挡（对齐 `PoseHandles.ts:220-229`，仅看 `trunk_mask` 不被自身手臂误挡）。
fn is_occluded_by_trunk(
    figure: &Figure,
    frames: &TorsoFrames,
    body: Option<&BodyShape>,
    eye_body: Vec3,
    pt: Vec3,
) -> bool {
    let to_eye = eye_body - pt;
    let max_dist = to_eye.length().min(GIZMO_SIGHT_RANGE);
    if max_dist <= 1e-4 {
        return false;
    }
    let sight = to_eye / to_eye.length();
    let mut t = 0.0f32;
    while t < max_dist {
        let probe = pt + sight * t;
        let d = if let Some(b) = body {
            b.distance(probe, b.trunk_mask)
        } else {
            trunk_distance_direct(figure, frames, probe)
        };
        if d < 0.0 {
            return true;
        }
        t += d.max(GIZMO_SIGHT_STEP);
    }
    false
}

fn push_visibility_split_polylines(
    out: &mut Vec<OverlayPolyline>,
    line: &[[f32; 2]],
    hidden: &[bool],
    width: f32,
    front_color: [u8; 4],
    behind_color: [u8; 4],
) {
    if line.len() < 2 || hidden.len() != line.len() {
        return;
    }
    for target_behind in [true, false] {
        let mut run: Vec<[f32; 2]> = Vec::new();
        for i in 0..(line.len() - 1) {
            let seg_behind = hidden[i] && hidden[i + 1];
            if seg_behind == target_behind {
                if run.is_empty() {
                    run.push(line[i]);
                }
                run.push(line[i + 1]);
            } else if run.len() >= 2 {
                out.push(OverlayPolyline {
                    points: std::mem::take(&mut run),
                    width,
                    color: if target_behind {
                        behind_color
                    } else {
                        front_color
                    },
                    dashed: target_behind,
                });
            } else {
                run.clear();
            }
        }
        if run.len() >= 2 {
            out.push(OverlayPolyline {
                points: run,
                width,
                color: if target_behind {
                    behind_color
                } else {
                    front_color
                },
                dashed: target_behind,
            });
        }
    }
}

/// 生成可直接交给 `render.rs` 光栅化的关节/骨骼/扭转引导圆环/可见-遮挡分界虚线弧/双向箭头头 `ViewportOverlay`（1:1 对齐 `PoseHandles.ts`）。
pub fn build_torso_gizmo_overlay(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &Figure,
    frames: &TorsoFrames,
    angles: &TorsoAngles,
    selected_joint: Option<usize>,
    hovered_joint: Option<usize>,
    active_dof: Option<usize>,
    seat: Option<SeatSpec>,
    body: Option<&BodyShape>,
) -> ViewportOverlay {
    let mut ov = ViewportOverlay::default();
    let proj = ViewportProjector::from_camera(camera, width, height);
    let eye_body = proj.eye_in_body(figure);
    let handles = torso_handles(figure.half);

    // 1. 骨骼连线（末端被躯干遮挡时自动切换虚线，对齐 `.pose-bone.behind`）
    for h in &handles {
        let parent_idx = TORSO_PARENT[h.end_joint];
        let from_joint = if parent_idx >= 0 {
            parent_idx as usize
        } else {
            h.joint
        };
        if let (Some(a), Some(b)) = (
            proj.project_body_point(figure, frames.p[from_joint]),
            proj.project_body_point(figure, frames.p[h.end_joint]),
        ) {
            let behind = h.end_joint != JOINT_NECK
                && is_occluded_by_trunk(figure, frames, body, eye_body, frames.p[h.end_joint]);
            ov.lines.push(OverlayLine {
                x0: a[0],
                y0: a[1],
                x1: b[0],
                y1: b[1],
                width: 2.0,
                color: if behind {
                    [78, 128, 238, 130]
                } else {
                    [78, 128, 238, 165]
                },
                dashed: behind,
            });
        }
    }

    // 2. 选中关节的活动极限弧线 + 72 段扭转引导圆环 + 躯干遮挡虚线 + 加粗握柄段与双向拖动箭头头
    if let Some(sel) = selected_joint {
        if let Some(handle) = handles
            .iter()
            .find(|h| h.joint == sel || h.end_joint == sel)
        {
            let axes = handle_axes(handle);
            // X 红 (#ff6166)、Y 绿 (#62c073)、Z 蓝 (#52a8ff)，与 style.css .axis-x/y/z 完全一致
            let axis_rgb: [[u8; 3]; 3] = [[255, 97, 102], [98, 192, 115], [82, 168, 255]];

            for spec in axes {
                if let Some(act) = active_dof {
                    if act != spec.index {
                        continue;
                    }
                }
                let dof_idx = spec.index;
                let is_twist = spec.twist && spec.joint == handle.joint;
                let point = dragged_point(figure, handle, angles, dof_idx, eye_body, seat);
                let arc_3d = dof_arc(figure, point, angles, dof_idx, seat);

                let mut line: Vec<[f32; 2]> = Vec::with_capacity(arc_3d.len());
                let mut valid_3d: Vec<Vec3> = Vec::with_capacity(arc_3d.len());
                for &p3 in &arc_3d {
                    if let Some(p2) = proj.project_body_point(figure, p3) {
                        line.push(p2);
                        valid_3d.push(p3);
                    }
                }
                if line.len() < 2 {
                    continue;
                }

                let t = position_on_arc(line.len(), dof_idx, angles[dof_idx]);
                let mut side_pos = grip_side(&line, t, 1, is_twist);
                let mut side_neg = grip_side(&line, t, -1, is_twist);
                if t > (line.len() - 1) as f32 * 0.5 {
                    std::mem::swap(&mut side_pos, &mut side_neg);
                }
                let main_grip = side_pos;
                let other_grip = side_neg;
                if main_grip.len() < 2 {
                    continue;
                }

                let rgb = axis_rgb[spec.axis.min(2)];
                let circle = if is_twist {
                    Some(ring_through(figure, point, angles, seat))
                } else {
                    None
                };

                // 2a. 扭转自由度的 72 点整圈引导环（.pose-arc .ring）
                if let Some(ref ring) = circle {
                    let mut ring_2d = Vec::with_capacity(ring.line.len());
                    let mut ring_hidden = Vec::with_capacity(ring.line.len());
                    let view_to_center = eye_body - ring.center;
                    for &rp in &ring.line {
                        if let Some(p2) = proj.project_body_point(figure, rp) {
                            let beyond = view_to_center.dot(rp - ring.center) < 0.0;
                            let occ =
                                beyond || is_occluded_by_trunk(figure, frames, body, eye_body, rp);
                            ring_2d.push(p2);
                            ring_hidden.push(occ);
                        }
                    }
                    push_visibility_split_polylines(
                        &mut ov.polylines,
                        &ring_2d,
                        &ring_hidden,
                        1.0,
                        [rgb[0], rgb[1], rgb[2], 70],
                        [rgb[0], rgb[1], rgb[2], 48],
                    );
                }

                // 2b. 整条活动范围弧（可见实线 .range + 被遮挡/绕背虚线 .range.behind）
                let hidden: Vec<bool> = valid_3d
                    .iter()
                    .map(|&p3| {
                        let beyond = circle
                            .as_ref()
                            .is_some_and(|c| (eye_body - c.center).dot(p3 - c.center) < 0.0);
                        beyond || is_occluded_by_trunk(figure, frames, body, eye_body, p3)
                    })
                    .collect();
                push_visibility_split_polylines(
                    &mut ov.polylines,
                    &line,
                    &hidden,
                    1.6,
                    [rgb[0], rgb[1], rgb[2], 145],
                    [rgb[0], rgb[1], rgb[2], 95],
                );

                // 2c. 受控点两侧加粗可拖动段（.grip）与双向箭头头（.head，两端间距 > 24px 时双头，侧对重叠时单头）
                let main_tip = main_grip[main_grip.len() - 1];
                let show_other = other_grip.len() >= 2
                    && screen_apart(main_tip, other_grip[other_grip.len() - 1]) > GIZMO_HEADS_APART;
                let grip_color = if active_dof == Some(dof_idx) {
                    [rgb[0], rgb[1], rgb[2], 255]
                } else {
                    [rgb[0], rgb[1], rgb[2], 240]
                };

                ov.polylines.push(OverlayPolyline {
                    points: main_grip.clone(),
                    width: 3.5,
                    color: grip_color,
                    dashed: false,
                });
                push_arrowhead(&mut ov.polylines, &main_grip, grip_color);

                if show_other {
                    ov.polylines.push(OverlayPolyline {
                        points: other_grip.clone(),
                        width: 3.5,
                        color: grip_color,
                        dashed: false,
                    });
                    push_arrowhead(&mut ov.polylines, &other_grip, grip_color);
                }
            }
        }
    }

    // 3. 关节点圆圈（绘制在弧线层上方，与 PoseHandles.ts 叠放顺序一致）
    for h in &handles {
        if let Some(p2) = proj.project_body_point(figure, frames.p[h.end_joint]) {
            let is_sel = selected_joint == Some(h.joint) || selected_joint == Some(h.end_joint);
            let is_hov = hovered_joint == Some(h.joint) || hovered_joint == Some(h.end_joint);
            let behind = h.end_joint != JOINT_NECK
                && is_occluded_by_trunk(figure, frames, body, eye_body, frames.p[h.end_joint]);
            let alpha: u8 = if behind && !is_sel { 145 } else { 245 };
            ov.circles.push(OverlayCircle {
                cx: p2[0],
                cy: p2[1],
                radius: if is_sel {
                    GIZMO_DOT_RADIUS + 0.5
                } else if is_hov {
                    GIZMO_DOT_RADIUS
                } else {
                    GIZMO_DOT_RADIUS - 0.5
                },
                fill: if is_sel {
                    [58, 122, 254, alpha]
                } else if is_hov {
                    [150, 195, 255, alpha]
                } else {
                    [255, 255, 255, alpha]
                },
                stroke: if is_sel {
                    [255, 255, 255, alpha]
                } else {
                    [58, 122, 254, alpha]
                },
                stroke_width: 2.2,
            });
        }
    }

    ov
}

/// 关节 Gizmo 指针命中结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TorsoGizmoHit {
    /// 命中可拖动末端控制点（用于 IK 拖拽）。
    JointHandle {
        joint: usize,
        end_joint: usize,
        screen_dist: f32,
    },
    /// 命中选中关节的某条活动极限圆弧（用于单自由度精准滑动）。
    DofArc {
        joint: usize,
        dof_index: usize,
        /// 归一化进度 `[0, 1]`。
        param_t: f32,
        screen_dist: f32,
    },
}

fn dist_point_to_segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let l2 = ab.length_squared();
    let t = if l2 > 1e-8 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = a + ab * t;
    (p.distance(q), t)
}

/// 对当前视口中的关节点与选中关节极限圆弧执行屏幕空间命中测试（对齐 `PoseHandles.ts:nearestDot / nearestArc`）。
pub fn hit_test_joint(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &Figure,
    frames: &TorsoFrames,
    angles: &TorsoAngles,
    selected_joint: Option<usize>,
    seat: Option<SeatSpec>,
    px: f32,
    py: f32,
) -> Option<TorsoGizmoHit> {
    let proj = ViewportProjector::from_camera(camera, width, height);
    let ptr = Vec2::new(px, py);
    let handles = torso_handles(figure.half);

    // 优先检测控制点圆球（GRAB = 20px，并腿重叠时选最近圆心）
    let mut best_handle: Option<TorsoGizmoHit> = None;
    for h in &handles {
        if let Some(p2) = proj.project_body_point(figure, frames.p[h.end_joint]) {
            let d = ptr.distance(Vec2::from_array(p2));
            if d <= GIZMO_GRAB_RADIUS {
                let better = match best_handle {
                    Some(TorsoGizmoHit::JointHandle { screen_dist, .. }) => d < screen_dist,
                    _ => true,
                };
                if better {
                    best_handle = Some(TorsoGizmoHit::JointHandle {
                        joint: h.joint,
                        end_joint: h.end_joint,
                        screen_dist: d,
                    });
                }
            }
        }
    }
    if best_handle.is_some() {
        return best_handle;
    }

    // 其次检测选中关节的弧线（半宽阈值 12px，与 .pose-arc .pose-grab stroke-width: 24 一致）
    if let Some(sel) = selected_joint {
        if let Some(handle) = handles
            .iter()
            .find(|h| h.joint == sel || h.end_joint == sel)
        {
            let eye_body = proj.eye_in_body(figure);
            let axes = handle_axes(handle);
            let mut best_arc: Option<TorsoGizmoHit> = None;
            for spec in axes {
                let dof_idx = spec.index;
                let pts = sample_dof_arc(figure, handle, angles, dof_idx, eye_body, seat);
                let spts: Vec<Vec2> = pts
                    .iter()
                    .filter_map(|&p| proj.project_body_point(figure, p).map(Vec2::from_array))
                    .collect();
                if spts.len() < 2 {
                    continue;
                }
                let segs = (spts.len() - 1) as f32;
                for i in 0..(spts.len() - 1) {
                    let (d, local_t) = dist_point_to_segment(ptr, spts[i], spts[i + 1]);
                    if d <= 12.0 {
                        let better = match best_arc {
                            Some(TorsoGizmoHit::DofArc { screen_dist, .. }) => d < screen_dist,
                            _ => true,
                        };
                        if better {
                            best_arc = Some(TorsoGizmoHit::DofArc {
                                joint: handle.joint,
                                dof_index: dof_idx,
                                param_t: (i as f32 + local_t) / segs,
                                screen_dist: d,
                            });
                        }
                    }
                }
            }
            if best_arc.is_some() {
                return best_arc;
            }
        }
    }

    None
}

/// 执行指针拖拽：拖动关节点时经 `follow_orbit` + `reach()` 绕障 IK 求解，拖动弧线/圆环时经 `slide_along()` 连续滑动防重影跳变。
pub fn drag_joint_or_arc(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &'static Figure,
    start_angles: &TorsoAngles,
    current_angles: &TorsoAngles,
    seat: Option<SeatSpec>,
    hit: TorsoGizmoHit,
    px: f32,
    py: f32,
) -> TorsoAngles {
    let proj = ViewportProjector::from_camera(camera, width, height);
    let eye_body = proj.eye_in_body(figure);
    let handles = torso_handles(figure.half);
    match hit {
        TorsoGizmoHit::JointHandle { joint, .. } => {
            let Some(handle) = handles.iter().find(|h| h.joint == joint) else {
                return *current_angles;
            };
            let mode = seat.map(SupportMode::Fixed).unwrap_or(SupportMode::Stool);
            let start_frames = torso_forward_kinematics(figure, start_angles, mode);
            let at = start_frames.p[handle.end_joint];
            let parent_idx = TORSO_PARENT[handle.end_joint];
            let pivot = if parent_idx >= 0 {
                start_frames.p[parent_idx as usize]
            } else {
                figure.center
            };
            let cam_fwd = (Vec3::from_array(camera.target) - Vec3::from_array(camera.eye))
                .normalize_or(Vec3::NEG_Z);
            let (ray_o, ray_d) = proj.unproject_body_ray(figure, px, py);
            let denom = ray_d.dot(cam_fwd);
            let pointer = if denom.abs() > 1e-5 {
                let t = (at - ray_o).dot(cam_fwd) / denom;
                ray_o + ray_d * t.max(0.05)
            } else {
                at
            };
            let target = follow_orbit(at, pivot, eye_body, pointer, figure.half == BodyHalf::Upper);
            reach(figure, handle, start_angles, current_angles, target, seat)
        }
        TorsoGizmoHit::DofArc {
            joint,
            dof_index,
            param_t,
            ..
        } => {
            let Some(handle) = handles.iter().find(|h| h.joint == joint) else {
                return *current_angles;
            };
            let point = dragged_point(figure, handle, start_angles, dof_index, eye_body, seat);
            let pts = dof_arc(figure, point, start_angles, dof_index, seat);
            let spts: Vec<[f32; 2]> = pts
                .iter()
                .filter_map(|&p| proj.project_body_point(figure, p))
                .collect();
            if spts.len() < 2 {
                return *current_angles;
            }
            let spec = TORSO_DOFS[dof_index];
            let detour = if point.joint == spec.joint && spec.twist {
                GIZMO_RING_DETOUR
            } else {
                GIZMO_ARC_DETOUR
            };
            let last = (spts.len() - 1) as f32;
            let start_t = position_on_arc(spts.len(), dof_index, start_angles[dof_index]);
            let cur_t = position_on_arc(spts.len(), dof_index, current_angles[dof_index]);
            let grab_pt = point_along(&spts, param_t.clamp(0.0, 1.0) * last);
            let anchor_pt = point_along(&spts, start_t);
            let virtual_ptr = [
                px + (anchor_pt[0] - grab_pt[0]),
                py + (anchor_pt[1] - grab_pt[1]),
            ];
            let next_t = slide_along(&spts, cur_t, virtual_ptr, detour);
            let lo = spec.min_rad();
            let hi = spec.max_rad();
            let mut next = *current_angles;
            next[dof_index] = lo + (hi - lo) * (next_t / last).clamp(0.0, 1.0);
            approach_angles(figure, current_angles, &next)
        }
    }
}

// ============================================================================
// 服装自动取景包围点 `garment_framing_points`（1:1 对齐 `src/app/garmentFraming.ts`）
// ============================================================================

/// 服装自动取景规格（1:1 对应 `garmentFraming.ts` 所需的上装/下装版型包围参数）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GarmentFramingSpec {
    pub half: BodyHalf,
    pub upper_figure: UpperFigure,
    /// 上装下摆半宽、半厚 `[width, depth]`（米，对应 `spec.drape.hem`）。
    pub drape_hem: [f32; 2],
    /// 上装下摆高度（米，对应 `spec.hem`）。
    pub hem_y: f32,
    /// 上装袖口半径（米，对应 `spec.sleeve.end`）。
    pub sleeve_end: f32,
    /// 短袖开口沿上臂比例（如 `Some(0.75)`，对应 `'upperArm' in spec.sleeve.reach`）；长袖为 `None`。
    pub sleeve_upper_arm_ratio: Option<f32>,
    /// 长袖袖口超出手腕关节的延伸米数（对应 `spec.sleeve.reach.wrist`）。
    pub sleeve_wrist_ext: f32,
    /// 下装是否为西裤（`spec.style === 'trousers'`）；裙装为 `false`。
    pub is_trousers: bool,
    /// 下装腰头上沿高度（米，默认 `1.06`，对应 `spec.waist.top`）。
    pub waist_top: f32,
    /// 下装腰头宽度（米，默认 `0.034`，对应 `spec.waist.width`）。
    pub waist_width: f32,
    /// 下装裙长（腰头以下，米，对应 `spec.length`）。
    pub skirt_length: f32,
}

impl Default for GarmentFramingSpec {
    fn default() -> Self {
        Self::from_garment_options(
            GarmentKind::Shirt,
            UpperFigure::Male,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            None,
        )
    }
}

impl GarmentFramingSpec {
    /// 从原版 `garments.ts` 的 6 款服装、男女体型、衬衫版型/袖长与百褶裙长度构造精确取景规格。
    pub fn from_garment_options(
        kind: GarmentKind,
        upper_figure: UpperFigure,
        shirt_fit: ShirtFit,
        shirt_sleeve: ShirtSleeve,
        pleated_length_cm: Option<u32>,
    ) -> Self {
        if kind.is_lower() {
            let (is_trousers, skirt_length) = match kind {
                GarmentKind::Trousers => (true, 0.0),
                GarmentKind::Skirt => (false, 0.86),
                GarmentKind::Pleated => (
                    false,
                    pleated_length_cm.unwrap_or(46).clamp(30, 85) as f32 * 0.01,
                ),
                _ => (false, 0.46),
            };
            return Self {
                half: BodyHalf::Lower,
                upper_figure,
                drape_hem: [0.0, 0.0],
                hem_y: 0.0,
                sleeve_end: 0.0,
                sleeve_upper_arm_ratio: None,
                sleeve_wrist_ext: 0.0,
                is_trousers,
                waist_top: 1.06,
                waist_width: 0.034,
                skirt_length,
            };
        }

        let (drape_hem, hem_y, bicep, long_end, wrist_ext) = match (upper_figure, kind) {
            (UpperFigure::Male, GarmentKind::Shirt) => match shirt_fit {
                ShirtFit::Slim => ([0.18, 0.125], 0.78, 0.058, 0.037, 0.01),
                ShirtFit::Regular => ([0.20, 0.138], 0.78, 0.066, 0.040, 0.01),
                ShirtFit::Loose => ([0.232, 0.165], 0.78, 0.080, 0.045, 0.01),
            },
            (UpperFigure::Female, GarmentKind::Shirt) => match shirt_fit {
                ShirtFit::Slim => ([0.171, 0.108], 0.880, 0.052, 0.035, 0.01),
                ShirtFit::Regular => ([0.179, 0.112], 0.873, 0.058, 0.035, 0.01),
                ShirtFit::Loose => ([0.190, 0.120], 0.865, 0.072, 0.040, 0.01),
            },
            (UpperFigure::Male, GarmentKind::Coat) => ([0.235, 0.160], 0.66, 0.082, 0.055, 0.025),
            (UpperFigure::Female, GarmentKind::Coat) => ([0.240, 0.165], 0.66, 0.072, 0.050, 0.025),
            (UpperFigure::Male, GarmentKind::Down) => ([0.210, 0.155], 0.84, 0.098, 0.048, 0.0),
            (UpperFigure::Female, GarmentKind::Down) => ([0.212, 0.150], 0.84, 0.087, 0.044, 0.0),
            _ => ([0.20, 0.138], 0.78, 0.066, 0.040, 0.01),
        };

        let (sleeve_end, sleeve_upper_arm_ratio, sleeve_wrist_ext) =
            if kind == GarmentKind::Shirt && shirt_sleeve == ShirtSleeve::Short {
                (bicep, Some(0.75), 0.0)
            } else {
                (long_end, None, wrist_ext)
            };

        Self {
            half: BodyHalf::Upper,
            upper_figure,
            drape_hem,
            hem_y,
            sleeve_end,
            sleeve_upper_arm_ratio,
            sleeve_wrist_ext,
            is_trousers: false,
            waist_top: 1.06,
            waist_width: 0.034,
            skirt_length: 0.0,
        }
    }
}

/// 按显式 `figure` 计算当前姿态与服装版型在场景空间（`TORSO_SCALE = 0.4`）中的稳定取景包围点集。
pub fn garment_framing_points_with_figure(
    figure: &Figure,
    frames: &TorsoFrames,
    spec: &GarmentFramingSpec,
) -> Vec<[f32; 3]> {
    let mut points: Vec<Vec3> = Vec::new();
    let visit_corners = |center: Vec3, radius: Vec3, visit: &mut dyn FnMut(Vec3)| {
        for sx in [-1.0f32, 1.0] {
            for sy in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    visit(center + Vec3::new(sx, sy, sz) * radius);
                }
            }
        }
    };

    let mut hip_width = 0.0f32;
    for prim in &figure.primitives {
        let mut place = |mut pt: Vec3| {
            if let Some(cut) = prim.cut {
                let n = cut.normal.normalize_or_zero();
                let dist = (pt - cut.point).dot(n);
                if dist > 0.0 {
                    pt -= n * dist;
                }
            }
            pt = frames.p[prim.joint] + frames.q[prim.joint] * (pt - figure.rest[prim.joint]);
            if prim.joint == JOINT_PELVIS {
                hip_width = hip_width.max((pt.x - frames.p[prim.joint].x).abs());
            }
            points.push(pt);
        };
        match prim.shape {
            PrimitiveShape::Ellipsoid { c, r } => visit_corners(c, r, &mut place),
            PrimitiveShape::Cone { a, b, r1, r2 } => {
                visit_corners(a, Vec3::splat(r1), &mut place);
                visit_corners(b, Vec3::splat(r2), &mut place);
            }
        }
    }

    if figure.half == BodyHalf::Upper {
        let [width, depth] = spec.drape_hem;
        for x in [-width, width] {
            for z in [-depth, depth] {
                points.push(Vec3::new(x, spec.hem_y, z));
            }
        }
        for &(shoulder, elbow, wrist) in &[
            (JOINT_SHOULDER_R, JOINT_ELBOW_R, JOINT_WRIST_R),
            (JOINT_SHOULDER_L, JOINT_ELBOW_L, JOINT_WRIST_L),
        ] {
            let opening = if let Some(ratio) = spec.sleeve_upper_arm_ratio {
                frames.p[shoulder].lerp(frames.p[elbow], ratio)
            } else {
                let dir = (frames.p[wrist] - frames.p[elbow]).normalize_or_zero();
                frames.p[wrist] + dir * spec.sleeve_wrist_ext
            };
            visit_corners(opening, Vec3::splat(spec.sleeve_end), &mut |pt| {
                points.push(pt);
            });
        }
    } else if !spec.is_trousers {
        // 坐、蹲、跪时，超过腰头到地面距离的裙长向外铺开，用落地 24 点圆环预留裙摆空间
        let drop = spec.waist_top - spec.waist_width + frames.p[JOINT_PELVIS].y
            - figure.rest[JOINT_PELVIS].y;
        if spec.skirt_length > drop {
            let radius = hip_width + spec.skirt_length - drop;
            let samples = 24usize;
            for i in 0..samples {
                let angle = (i as f32 / samples as f32) * TAU;
                points.push(Vec3::new(radius * angle.cos(), 0.0, radius * angle.sin()));
            }
        }
    }

    points
        .into_iter()
        .map(|pt| ((pt - figure.center) * TORSO_SCALE).to_array())
        .collect()
}

/// 计算当前姿态与版型在场景空间（`TORSO_SCALE = 0.4`）中的自动取景包围点集（1:1 对齐 `src/app/garmentFraming.ts:garmentPoints`）。
pub fn garment_framing_points(frames: &TorsoFrames, spec: &GarmentFramingSpec) -> Vec<[f32; 3]> {
    let half = if frames.grounded {
        BodyHalf::Lower
    } else {
        spec.half
    };
    let figure = figure_for(half, spec.upper_figure);
    garment_framing_points_with_figure(figure, frames, spec)
}
