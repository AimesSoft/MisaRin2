use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

use super::pose_ops::{mirror_pose_side, sync_symmetric_bone};
use super::two_bone::{
    AnimeIkHandle, AnimeLimbKind, compute_limb_pole_angle_deg, node_world_delta_quat,
    project_perp_unit, safe_rotation_arc, solve_limb_two_bone_ik_internal,
};
use crate::anime_pose::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeCustomPose, AnimePoseAsset,
    AnimePoseRenderParams, anatomical_bone_quat, quat_to_anatomical_bone_degs,
};

// ============================================================================
// 4. 合法自由度 FK 3D 旋转圆弧采样、视口指针拾取与状态机
// ============================================================================

/// 19 根主控骨骼的父子连线拓扑 `(parent_bone_idx, child_bone_idx)`
pub const ANIME_SKELETON_SEGMENTS: [(usize, usize); 18] = [
    (0, 1),   // hips -> spine
    (1, 2),   // spine -> chest
    (2, 3),   // chest -> neck
    (3, 4),   // neck -> head
    (2, 5),   // chest -> shoulderL
    (5, 6),   // shoulderL -> upperArmL
    (6, 7),   // upperArmL -> lowerArmL
    (7, 8),   // lowerArmL -> handL
    (2, 9),   // chest -> shoulderR
    (9, 10),  // shoulderR -> upperArmR
    (10, 11), // upperArmR -> lowerArmR
    (11, 12), // lowerArmR -> handR
    (0, 13),  // hips -> upperLegL
    (13, 14), // upperLegL -> lowerLegL
    (14, 15), // lowerLegL -> footL
    (0, 16),  // hips -> upperLegR
    (16, 17), // upperLegR -> lowerLegR
    (17, 18), // lowerLegR -> footR
];

/// X 珊瑚红、Y 翠绿、Z 天蓝
pub(super) const AXIS_COLORS_RGB: [[u8; 3]; 3] = [[255, 97, 102], [98, 192, 115], [82, 168, 255]];

const IK_HANDLE_GRAB_RADIUS_PX: f32 = 15.0;
const FK_ARC_GRAB_HALF_WIDTH_PX: f32 = 11.5;
const JOINT_DOT_GRAB_RADIUS_PX: f32 = 11.0;
const BONE_SEGMENT_GRAB_HALF_WIDTH_PX: f32 = 7.5;
const ARC_SLIDE_DETOUR_PX: f32 = 34.0;
const ARC_SLIDE_AMBIGUOUS_PX: f32 = 4.0;

#[inline]
fn screen_apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[inline]
fn project_share(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-8 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    }
}

#[inline]
pub(super) fn point_along(line: &[[f32; 2]], t: f32) -> [f32; 2] {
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

/// 沿屏幕投影圆弧折线从当前参数 `t` 平滑连续滑动到指针位置（防止侧视圆环前后分支重影跳变）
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
    if (preferred - t).abs() > 1e-6
        && distance(preferred) <= distance(other) + ARC_SLIDE_AMBIGUOUS_PX
    {
        preferred
    } else {
        other
    }
}

/// 将屏幕像素坐标反投影到穿过 `plane_anchor_world` 且平行于相机成像平面的三维世界点
fn unproject_onto_camera_plane(
    px: f32,
    py: f32,
    width: f32,
    height: f32,
    cam_pos: Vec3,
    view: &Mat4,
    proj: &Mat4,
    plane_anchor_world: Vec3,
) -> Vec3 {
    if width <= 1.0 || height <= 1.0 {
        return plane_anchor_world;
    }
    let ndc_x = (px / width) * 2.0 - 1.0;
    let ndc_y = 1.0 - (py / height) * 2.0;
    let inv_vp = (*proj * *view).inverse();
    let near4 = inv_vp * Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
    let far4 = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    if near4.w.abs() <= 1e-7 || far4.w.abs() <= 1e-7 {
        return plane_anchor_world;
    }
    let near_pt = near4.truncate() / near4.w;
    let far_pt = far4.truncate() / far4.w;
    let ray_dir = (far_pt - near_pt).normalize_or_zero();

    // 相机前向单位法向量（在 view 空间为 -Z）
    let view_inv = view.inverse();
    let cam_fwd = (-view_inv.z_axis.truncate()).normalize_or_zero();
    let denom = ray_dir.dot(cam_fwd);
    if denom.abs() > 1e-5 {
        let t = (plane_anchor_world - cam_pos).dot(cam_fwd) / denom;
        if t.is_finite() && t > 0.02 {
            return cam_pos + ray_dir * t;
        }
    }
    plane_anchor_world
}

pub(super) struct SampledFkArc {
    pub(super) axis_index: usize,
    pub(super) center_world: Vec3,
    pub(super) points_world: Vec<Vec3>,
    pub(super) points_screen: Vec<[f32; 2]>,
    pub(super) behind_flags: Vec<bool>,
    pub(super) current_param_t: f32,
}

/// 按关节实际 `XZY` / `YXZ` 欧拉次序计算单轴旋转的世界旋转轴与圆弧采样点（仅对 `active_axes[axis] == true` 生成）
pub(super) fn sample_bone_fk_arcs(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    world_mats: &[Mat4],
    bone_index: usize,
    cam_pos: Vec3,
    view: &Mat4,
    proj: &Mat4,
    width: f32,
    height: f32,
) -> Vec<SampledFkArc> {
    if bone_index >= ANIME_BONE_DOF_SPECS.len() {
        return Vec::new();
    }
    let spec = &ANIME_BONE_DOF_SPECS[bone_index];
    let Some(node_idx) = asset.find_node_index(spec.name) else {
        return Vec::new();
    };
    let center_world = world_mats[node_idx].w_axis.truncate();
    let parent_world_delta = asset
        .node_parent_index(node_idx)
        .map(|pi| node_world_delta_quat(asset, world_mats, pi))
        .unwrap_or(Quat::IDENTITY);

    // 自适应屏幕等尺寸圆弧半径（约 52px，随缩放自动贴合关节）
    let cam_dist = (cam_pos - center_world).length().max(0.25);
    let fov_rad = params.fov_deg.clamp(16.0, 85.0).to_radians();
    let world_per_px = (2.0 * cam_dist * (fov_rad * 0.5).tan()) / height.max(1.0);
    let arc_radius = (world_per_px * 52.0).clamp(0.055, 0.26);

    let eulers = pose.bone_eulers[bone_index];
    let rx = eulers[0].to_radians();
    let ry = eulers[1].to_radians();
    let rz = eulers[2].to_radians();
    let q_rx = Quat::from_rotation_x(rx);
    let q_ry = Quat::from_rotation_y(ry);
    let q_rz = Quat::from_rotation_z(rz);
    let delta_cur = anatomical_bone_quat(spec.name, eulers);
    let w_bone = (parent_world_delta * delta_cur).normalize();

    let to_cam = (cam_pos - center_world).normalize_or_zero();
    let mut out = Vec::with_capacity(3);

    for axis_idx in 0..3 {
        if !spec.active_axes[axis_idx] {
            continue;
        }
        let lo = spec.min_deg[axis_idx];
        let hi = spec.max_deg[axis_idx];
        if (hi - lo).abs() < 1e-3 {
            continue;
        }

        // 精确对应欧拉分解次序的单轴瞬时世界旋转轴 + 随骨骼姿态对齐的起始径向指针
        let (world_axis, raw_radial) = if spec.is_limb {
            // XZY: Delta = Rx(rx) * Rz(rz) * Ry(ry)
            match axis_idx {
                0 => (
                    parent_world_delta.mul_vec3(Vec3::X),
                    w_bone.mul_vec3(Vec3::new(0.0, -0.72, 0.69)),
                ),
                2 => (
                    parent_world_delta.mul_vec3(q_rx.mul_vec3(Vec3::Z)),
                    w_bone.mul_vec3(Vec3::NEG_Y),
                ),
                _ => (
                    parent_world_delta.mul_vec3((q_rx * q_rz).mul_vec3(Vec3::Y)),
                    w_bone.mul_vec3(Vec3::Z),
                ),
            }
        } else {
            // YXZ: Delta = Ry(ry) * Rx(rx) * Rz(rz)
            match axis_idx {
                1 => (
                    parent_world_delta.mul_vec3(Vec3::Y),
                    w_bone.mul_vec3(Vec3::Z),
                ),
                0 => (
                    parent_world_delta.mul_vec3(q_ry.mul_vec3(Vec3::X)),
                    w_bone.mul_vec3(Vec3::new(0.0, 0.55, 0.83)),
                ),
                _ => (
                    parent_world_delta.mul_vec3((q_ry * q_rx).mul_vec3(Vec3::Z)),
                    w_bone.mul_vec3(Vec3::Y),
                ),
            }
        };

        let axis_unit = world_axis.normalize_or_zero();
        if axis_unit.length_squared() < 0.5 {
            continue;
        }
        let radial_unit = project_perp_unit(raw_radial, axis_unit, to_cam);
        let cur_deg = eulers[axis_idx].clamp(lo, hi);

        let span = (hi - lo).abs();
        let steps = ((span / 5.0).ceil() as usize).clamp(24, 72);
        let mut pts_w = Vec::with_capacity(steps + 1);
        let mut pts_s = Vec::with_capacity(steps + 1);
        let mut behind = Vec::with_capacity(steps + 1);

        for s_i in 0..=steps {
            let share = s_i as f32 / steps as f32;
            let deg = lo + (hi - lo) * share;
            let d_rad = (deg - cur_deg).to_radians();
            let q_step = Quat::from_axis_angle(axis_unit, d_rad);
            let offset = q_step.mul_vec3(radial_unit) * arc_radius;
            let pw = center_world + offset;
            if let Some((sp, _)) =
                AnimePoseAsset::project_world_point(pw, view, proj, width, height)
            {
                pts_w.push(pw);
                pts_s.push([sp.x, sp.y]);
                behind.push(offset.dot(to_cam) < 0.0);
            }
        }

        if pts_s.len() >= 2 {
            let cur_share = ((cur_deg - lo) / (hi - lo)).clamp(0.0, 1.0);
            let cur_t = cur_share * (pts_s.len() - 1) as f32;
            out.push(SampledFkArc {
                axis_index: axis_idx,
                center_world,
                points_world: pts_w,
                points_screen: pts_s,
                behind_flags: behind,
                current_param_t: cur_t,
            });
        }
    }

    out
}

#[inline]
pub(super) fn handle_anchor_world_pos(
    asset: &AnimePoseAsset,
    world_mats: &[Mat4],
    bone_index: usize,
) -> Option<Vec3> {
    if bone_index >= ANIME_POSE_BONE_NAMES.len() {
        return None;
    }
    let name = ANIME_POSE_BONE_NAMES[bone_index];
    if name == "head" {
        if let Some(hi) = asset.find_node_index("head") {
            let off = Vec3::from_array(asset.meta.head_local_offset_gltf);
            return Some(world_mats[hi].transform_point3(off));
        }
    }
    asset.bone_world_position(world_mats, name)
}

/// 视口 Gizmo 拾取命中类型
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnimePoseGizmoHit {
    /// 命中当前选中骨骼的某条合法自由度旋转圆弧
    FkArc {
        bone_index: usize,
        axis_index: usize,
        /// 圆弧归一化位置 `[0.0, 1.0]`
        param_t: f32,
        screen_dist: f32,
    },
    /// 命中 7 个主控 IK 圆球之一
    IkHandle {
        handle: AnimeIkHandle,
        screen_dist: f32,
    },
    /// 命中其余骨骼关节点或骨骼连线（点选切换 `selected_bone`）
    BoneNode { bone_index: usize, screen_dist: f32 },
}

/// 视口活动拖拽模式
#[derive(Debug, Clone, PartialEq)]
pub enum AnimePoseDragMode {
    /// 单自由度 FK 旋转圆弧拖拽
    FkArcDrag {
        bone_index: usize,
        axis_index: usize,
        start_pose: AnimeCustomPose,
        start_deg: f32,
        grab_param_t: f32,
        arc_screen_pts: Vec<[f32; 2]>,
    },
    /// 四肢末端（手腕/脚踝）双骨解析 IK 拖拽
    IkLimbDrag {
        handle: AnimeIkHandle,
        limb: AnimeLimbKind,
        start_pose: AnimeCustomPose,
        start_target_world: Vec3,
        grab_plane_world: Vec3,
        pole_angle_deg: f32,
        mirror_pole_angle_deg: f32,
        end_world_rot: Option<Quat>,
        mirror_end_world_rot: Option<Quat>,
    },
    /// 骨盆重心拖拽（支持 `pin_feet` 实时双腿 IK 钉地屈膝下蹲/歪胯）
    IkPelvisDrag {
        start_pose: AnimeCustomPose,
        start_hips_world: Vec3,
        grab_plane_world: Vec3,
        pin_feet: bool,
        pinned_foot_l: Vec3,
        pinned_foot_r: Vec3,
        pinned_foot_l_rot: Option<Quat>,
        pinned_foot_r_rot: Option<Quat>,
        pole_l: f32,
        pole_r: f32,
    },
    /// 胸腔联动拖拽（`spine` 40% + `chest` 60%）
    IkChestDrag {
        start_pose: AnimeCustomPose,
        start_chest_world: Vec3,
        pivot_hips_world: Vec3,
        grab_plane_world: Vec3,
    },
    /// 头部朝向拖拽（`neck` 30% + `head` 70%）
    IkHeadDrag {
        start_pose: AnimeCustomPose,
        start_head_world: Vec3,
        pivot_neck_world: Vec3,
        grab_plane_world: Vec3,
    },
    /// 仅点选骨骼（按下消费事件以防误触旋转相机，松开后直接展示该骨骼的合法 FK 旋转弧）
    SelectBoneOnly { bone_index: usize },
}

impl AnimePoseDragMode {
    #[inline]
    pub fn active_bone_index(&self) -> usize {
        match self {
            Self::FkArcDrag { bone_index, .. } => *bone_index,
            Self::IkLimbDrag { handle, .. } => handle.bone_index(),
            Self::IkPelvisDrag { .. } => AnimeIkHandle::Pelvis.bone_index(),
            Self::IkChestDrag { .. } => AnimeIkHandle::Chest.bone_index(),
            Self::IkHeadDrag { .. } => AnimeIkHandle::Head.bone_index(),
            Self::SelectBoneOnly { bone_index } => *bone_index,
        }
    }

    #[inline]
    pub fn active_fk_axis(&self) -> Option<(usize, usize)> {
        match self {
            Self::FkArcDrag {
                bone_index,
                axis_index,
                ..
            } => Some((*bone_index, *axis_index)),
            _ => None,
        }
    }
}

/// 对视口屏幕像素坐标 `(px, py)` 执行 Gizmo 拾取命中测试（未命中任何 Gizmo/关节点/骨骼段时返回 `None`）
pub fn hit_test_pose_gizmo(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    selected_bone: Option<usize>,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
) -> Option<AnimePoseGizmoHit> {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let aspect = wf / hf;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, aspect);
    let world_mats = asset.evaluate_world_matrices(pose);
    let ptr = [px, py];

    // 先检查 7 个主控 IK 圆球屏幕距离
    let mut best_ik: Option<(AnimeIkHandle, f32, f32)> = None;
    for handle in AnimeIkHandle::ALL {
        let Some(wp) = handle_anchor_world_pos(asset, &world_mats, handle.bone_index()) else {
            continue;
        };
        let Some((sp, depth)) = AnimePoseAsset::project_world_point(wp, &view, &proj, wf, hf)
        else {
            continue;
        };
        let d = screen_apart(ptr, [sp.x, sp.y]);
        if d <= IK_HANDLE_GRAB_RADIUS_PX {
            let better = match best_ik {
                Some((_, best_d, best_z)) => {
                    d + 1.5 < best_d || ((d - best_d).abs() <= 1.5 && depth < best_z)
                }
                None => true,
            };
            if better {
                best_ik = Some((handle, d, depth));
            }
        }
    }

    // 若指针未直接落在某个 IK 圆球核心 (< 9.5px)，优先检测当前选中骨骼的合法 FK 旋转弧
    let ik_core_hit = best_ik.is_some_and(|(_, d, _)| d < 9.5);
    if !ik_core_hit {
        if let Some(sel_idx) = selected_bone {
            let arcs = sample_bone_fk_arcs(
                asset,
                params,
                pose,
                &world_mats,
                sel_idx,
                cam_pos,
                &view,
                &proj,
                wf,
                hf,
            );
            let mut best_arc: Option<AnimePoseGizmoHit> = None;
            for arc in &arcs {
                if arc.points_screen.len() < 2 {
                    continue;
                }
                let segs = (arc.points_screen.len() - 1) as f32;
                for i in 0..(arc.points_screen.len() - 1) {
                    let a = arc.points_screen[i];
                    let b = arc.points_screen[i + 1];
                    let lt = project_share(a, b, ptr);
                    let q = [a[0] + (b[0] - a[0]) * lt, a[1] + (b[1] - a[1]) * lt];
                    let d = screen_apart(ptr, q);
                    if d <= FK_ARC_GRAB_HALF_WIDTH_PX {
                        let better = match best_arc {
                            Some(AnimePoseGizmoHit::FkArc { screen_dist, .. }) => d < screen_dist,
                            _ => true,
                        };
                        if better {
                            best_arc = Some(AnimePoseGizmoHit::FkArc {
                                bone_index: sel_idx,
                                axis_index: arc.axis_index,
                                param_t: ((i as f32 + lt) / segs).clamp(0.0, 1.0),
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

    if let Some((handle, d, _)) = best_ik {
        return Some(AnimePoseGizmoHit::IkHandle {
            handle,
            screen_dist: d,
        });
    }

    // 其次检测其余 12 个次级关节点圆点
    let mut screen_bones: [Option<(Vec2, f32)>; 19] = [None; 19];
    for idx in 0..19 {
        if let Some(wp) = handle_anchor_world_pos(asset, &world_mats, idx) {
            screen_bones[idx] = AnimePoseAsset::project_world_point(wp, &view, &proj, wf, hf);
        }
    }

    let mut best_joint: Option<(usize, f32)> = None;
    for idx in 0..19 {
        if let Some((sp, _)) = screen_bones[idx] {
            let d = screen_apart(ptr, [sp.x, sp.y]);
            if d <= JOINT_DOT_GRAB_RADIUS_PX {
                if best_joint.is_none_or(|(_, bd)| d < bd) {
                    best_joint = Some((idx, d));
                }
            }
        }
    }
    if let Some((bone_index, screen_dist)) = best_joint {
        return Some(AnimePoseGizmoHit::BoneNode {
            bone_index,
            screen_dist,
        });
    }

    // 最后检测 18 根骨骼连线段（点击大腿/大臂/小臂等骨段自动选中该上端受控关节）
    let mut best_seg: Option<(usize, f32)> = None;
    for &(p_idx, c_idx) in &ANIME_SKELETON_SEGMENTS {
        if let (Some((pa, _)), Some((pb, _))) = (screen_bones[p_idx], screen_bones[c_idx]) {
            let a = [pa.x, pa.y];
            let b = [pb.x, pb.y];
            let lt = project_share(a, b, ptr);
            let q = [a[0] + (b[0] - a[0]) * lt, a[1] + (b[1] - a[1]) * lt];
            let d = screen_apart(ptr, q);
            if d <= BONE_SEGMENT_GRAB_HALF_WIDTH_PX {
                // 靠近子端点 <25% 选子骨骼，其余选驱动该骨段的父关节（如点大臂选 upperArmL、点小臂选 lowerArmL）
                let target_idx = if lt > 0.82 { c_idx } else { p_idx };
                if best_seg.is_none_or(|(_, bd)| d < bd) {
                    best_seg = Some((target_idx, d));
                }
            }
        }
    }
    if let Some((bone_index, screen_dist)) = best_seg {
        return Some(AnimePoseGizmoHit::BoneNode {
            bone_index,
            screen_dist,
        });
    }

    None
}

/// 根据命中结果初始化拖拽上下文，并返回最新选中的骨骼索引 `(new_selected_bone, drag_mode)`
pub fn begin_pose_gizmo_drag(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    hit: AnimePoseGizmoHit,
    pin_feet: bool,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
) -> (usize, AnimePoseDragMode) {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, wf / hf);
    let world_mats = asset.evaluate_world_matrices(pose);

    match hit {
        AnimePoseGizmoHit::FkArc {
            bone_index,
            axis_index,
            param_t,
            ..
        } => {
            let arcs = sample_bone_fk_arcs(
                asset,
                params,
                pose,
                &world_mats,
                bone_index,
                cam_pos,
                &view,
                &proj,
                wf,
                hf,
            );
            let arc_pts = arcs
                .into_iter()
                .find(|a| a.axis_index == axis_index)
                .map(|a| a.points_screen)
                .unwrap_or_default();
            let start_deg = pose.bone_eulers[bone_index][axis_index];
            (
                bone_index,
                AnimePoseDragMode::FkArcDrag {
                    bone_index,
                    axis_index,
                    start_pose: pose.clone(),
                    start_deg,
                    grab_param_t: param_t,
                    arc_screen_pts: arc_pts,
                },
            )
        }
        AnimePoseGizmoHit::IkHandle { handle, .. } => {
            let bidx = handle.bone_index();
            let anchor = handle_anchor_world_pos(asset, &world_mats, bidx).unwrap_or(Vec3::ZERO);
            let grab_plane =
                unproject_onto_camera_plane(px, py, wf, hf, cam_pos, &view, &proj, anchor);

            if let Some(limb) = handle.limb_kind() {
                let (_, _, _, end_name) = limb.chain_bone_names();
                let mirror_limb = limb.mirror();
                let (_, _, _, mirror_end_name) = mirror_limb.chain_bone_names();
                let pole = compute_limb_pole_angle_deg(asset, pose, limb);
                let mirror_pole = compute_limb_pole_angle_deg(asset, pose, mirror_limb);
                let end_rot = asset.bone_world_rotation(&world_mats, end_name);
                let mirror_end_rot = asset.bone_world_rotation(&world_mats, mirror_end_name);
                return (
                    bidx,
                    AnimePoseDragMode::IkLimbDrag {
                        handle,
                        limb,
                        start_pose: pose.clone(),
                        start_target_world: anchor,
                        grab_plane_world: grab_plane,
                        pole_angle_deg: pole,
                        mirror_pole_angle_deg: mirror_pole,
                        end_world_rot: end_rot,
                        mirror_end_world_rot: mirror_end_rot,
                    },
                );
            }

            match handle {
                AnimeIkHandle::Pelvis => {
                    let foot_l = asset
                        .bone_world_position(&world_mats, "footL")
                        .unwrap_or(Vec3::new(0.062, 0.079, 0.004));
                    let foot_r = asset
                        .bone_world_position(&world_mats, "footR")
                        .unwrap_or(Vec3::new(-0.062, 0.079, 0.004));
                    let foot_l_rot = asset.bone_world_rotation(&world_mats, "footL");
                    let foot_r_rot = asset.bone_world_rotation(&world_mats, "footR");
                    let pole_l = compute_limb_pole_angle_deg(asset, pose, AnimeLimbKind::LeftLeg);
                    let pole_r = compute_limb_pole_angle_deg(asset, pose, AnimeLimbKind::RightLeg);
                    (
                        bidx,
                        AnimePoseDragMode::IkPelvisDrag {
                            start_pose: pose.clone(),
                            start_hips_world: anchor,
                            grab_plane_world: grab_plane,
                            pin_feet,
                            pinned_foot_l: foot_l,
                            pinned_foot_r: foot_r,
                            pinned_foot_l_rot: foot_l_rot,
                            pinned_foot_r_rot: foot_r_rot,
                            pole_l,
                            pole_r,
                        },
                    )
                }
                AnimeIkHandle::Chest => {
                    let hips_w = asset
                        .bone_world_position(&world_mats, "hips")
                        .unwrap_or(Vec3::new(0.0, 0.82, 0.05));
                    (
                        bidx,
                        AnimePoseDragMode::IkChestDrag {
                            start_pose: pose.clone(),
                            start_chest_world: anchor,
                            pivot_hips_world: hips_w,
                            grab_plane_world: grab_plane,
                        },
                    )
                }
                AnimeIkHandle::Head => {
                    let neck_w = asset
                        .bone_world_position(&world_mats, "neck")
                        .unwrap_or(Vec3::new(0.0, 1.27, 0.03));
                    (
                        bidx,
                        AnimePoseDragMode::IkHeadDrag {
                            start_pose: pose.clone(),
                            start_head_world: anchor,
                            pivot_neck_world: neck_w,
                            grab_plane_world: grab_plane,
                        },
                    )
                }
                _ => (bidx, AnimePoseDragMode::SelectBoneOnly { bone_index: bidx }),
            }
        }
        AnimePoseGizmoHit::BoneNode { bone_index, .. } => {
            (bone_index, AnimePoseDragMode::SelectBoneOnly { bone_index })
        }
    }
}

/// 在 `Move` 阶段根据当前指针像素坐标 `(px, py)` 推进拖拽更新（支持 `symmetry_mode` 对称同步）
pub fn update_pose_gizmo_drag(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &mut AnimeCustomPose,
    drag: &AnimePoseDragMode,
    symmetry_mode: bool,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
) -> bool {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, wf / hf);

    match drag {
        AnimePoseDragMode::FkArcDrag {
            bone_index,
            axis_index,
            start_pose,
            start_deg,
            grab_param_t,
            arc_screen_pts,
        } => {
            if *bone_index >= ANIME_BONE_DOF_SPECS.len() || arc_screen_pts.len() < 2 {
                return false;
            }
            let spec = &ANIME_BONE_DOF_SPECS[*bone_index];
            let lo = spec.min_deg[*axis_index];
            let hi = spec.max_deg[*axis_index];
            if (hi - lo).abs() < 1e-4 {
                return false;
            }
            let last = (arc_screen_pts.len() - 1) as f32;
            let start_t = ((*start_deg - lo) / (hi - lo)).clamp(0.0, 1.0) * last;
            let cur_deg = pose.bone_eulers[*bone_index][*axis_index];
            let cur_t = ((cur_deg - lo) / (hi - lo)).clamp(0.0, 1.0) * last;

            let grab_pt = point_along(arc_screen_pts, grab_param_t.clamp(0.0, 1.0) * last);
            let anchor_pt = point_along(arc_screen_pts, start_t);
            let virtual_ptr = [
                px + (anchor_pt[0] - grab_pt[0]),
                py + (anchor_pt[1] - grab_pt[1]),
            ];
            let next_t = slide_along(arc_screen_pts, cur_t, virtual_ptr, ARC_SLIDE_DETOUR_PX);
            let next_deg = lo + (hi - lo) * (next_t / last).clamp(0.0, 1.0);

            let mut eulers = start_pose.bone_eulers[*bone_index];
            eulers[*axis_index] = next_deg;
            pose.set_bone(spec.name, eulers);
            if symmetry_mode {
                sync_symmetric_bone(pose, *bone_index);
            }
            true
        }
        AnimePoseDragMode::IkLimbDrag {
            limb,
            start_pose,
            start_target_world,
            grab_plane_world,
            pole_angle_deg,
            mirror_pole_angle_deg,
            end_world_rot,
            mirror_end_world_rot,
            ..
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_target_world,
            );
            let delta_w = cur_plane - *grab_plane_world;
            let target_w = *start_target_world + delta_w;

            *pose = start_pose.clone();
            solve_limb_two_bone_ik_internal(
                asset,
                pose,
                *limb,
                target_w,
                *pole_angle_deg,
                true,
                *end_world_rot,
            );
            if symmetry_mode {
                // 在骨盆局部镜像对称目标点并对另一侧肢体同步执行双骨解析 IK（确保即便骨盆微转也能精确镜像）
                let _ = (mirror_pole_angle_deg, mirror_end_world_rot);
                mirror_pose_side(pose, limb.is_left());
            }
            true
        }
        AnimePoseDragMode::IkPelvisDrag {
            start_pose,
            start_hips_world,
            grab_plane_world,
            pin_feet,
            pinned_foot_l,
            pinned_foot_r,
            pinned_foot_l_rot,
            pinned_foot_r_rot,
            pole_l,
            pole_r,
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_hips_world,
            );
            let mut delta_w = cur_plane - *grab_plane_world;
            if symmetry_mode {
                delta_w.x = 0.0;
            }
            *pose = start_pose.clone();
            pose.hips_offset = [
                (start_pose.hips_offset[0] + delta_w.x).clamp(-2.5, 2.5),
                (start_pose.hips_offset[1] + delta_w.y).clamp(-1.5, 1.8),
                (start_pose.hips_offset[2] + delta_w.z).clamp(-2.5, 2.5),
            ];
            if *pin_feet {
                solve_limb_two_bone_ik_internal(
                    asset,
                    pose,
                    AnimeLimbKind::LeftLeg,
                    *pinned_foot_l,
                    *pole_l,
                    false,
                    *pinned_foot_l_rot,
                );
                solve_limb_two_bone_ik_internal(
                    asset,
                    pose,
                    AnimeLimbKind::RightLeg,
                    *pinned_foot_r,
                    *pole_r,
                    false,
                    *pinned_foot_r_rot,
                );
            }
            true
        }
        AnimePoseDragMode::IkChestDrag {
            start_pose,
            start_chest_world,
            pivot_hips_world,
            grab_plane_world,
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_chest_world,
            );
            let delta_w = cur_plane - *grab_plane_world;
            let start_mats = asset.evaluate_world_matrices(start_pose);
            let w_hips = asset
                .find_node_index("hips")
                .map(|hi| node_world_delta_quat(asset, &start_mats, hi))
                .unwrap_or(Quat::IDENTITY);
            let inv_hips = w_hips.conjugate();

            let rest_v = inv_hips
                .mul_vec3(*start_chest_world - *pivot_hips_world)
                .normalize_or_zero();
            let cur_v = inv_hips
                .mul_vec3((*start_chest_world + delta_w) - *pivot_hips_world)
                .normalize_or_zero();
            if rest_v.length_squared() < 0.1 || cur_v.length_squared() < 0.1 {
                return false;
            }
            let swing = safe_rotation_arc(rest_v, cur_v, Vec3::X);
            let d_eulers = quat_to_anatomical_bone_degs("chest", swing);
            let delta_local = inv_hips.mul_vec3(delta_w);
            // 横向推拉胸腔时附加自然转体联动
            let extra_yaw = (-delta_local.x * 55.0).clamp(-35.0, 35.0);

            let d_rx = d_eulers[0];
            let d_ry = if symmetry_mode {
                0.0
            } else {
                d_eulers[1] + extra_yaw
            };
            let d_rz = if symmetry_mode { 0.0 } else { d_eulers[2] };

            *pose = start_pose.clone();
            let sp0 = start_pose.get_bone("spine");
            let ch0 = start_pose.get_bone("chest");
            pose.set_bone(
                "spine",
                [
                    sp0[0] + d_rx * 0.40,
                    sp0[1] + d_ry * 0.40,
                    sp0[2] + d_rz * 0.40,
                ],
            );
            pose.set_bone(
                "chest",
                [
                    ch0[0] + d_rx * 0.60,
                    ch0[1] + d_ry * 0.60,
                    ch0[2] + d_rz * 0.60,
                ],
            );
            true
        }
        AnimePoseDragMode::IkHeadDrag {
            start_pose,
            start_head_world,
            pivot_neck_world,
            grab_plane_world,
        } => {
            let cur_plane = unproject_onto_camera_plane(
                px,
                py,
                wf,
                hf,
                cam_pos,
                &view,
                &proj,
                *start_head_world,
            );
            let delta_w = cur_plane - *grab_plane_world;
            let start_mats = asset.evaluate_world_matrices(start_pose);
            let w_chest = asset
                .find_node_index("chest")
                .map(|ci| node_world_delta_quat(asset, &start_mats, ci))
                .unwrap_or(Quat::IDENTITY);
            let delta_local = w_chest.conjugate().mul_vec3(delta_w);
            let lever = (*start_head_world - *pivot_neck_world).length().max(0.14);

            // 垂直位移 + 前后位移驱动低抬头俯仰，水平位移驱动左右转头与轻微歪头
            let d_pitch = ((-delta_local.y + delta_local.z * 0.45) / lever)
                .atan()
                .to_degrees()
                * 1.15;
            let d_yaw = if symmetry_mode {
                0.0
            } else {
                (delta_local.x / lever).atan().to_degrees() * 1.45
            };
            let d_roll = if symmetry_mode {
                0.0
            } else {
                (-delta_local.x / lever).atan().to_degrees() * 0.35
            };

            *pose = start_pose.clone();
            let nk0 = start_pose.get_bone("neck");
            let hd0 = start_pose.get_bone("head");
            pose.set_bone(
                "neck",
                [
                    nk0[0] + d_pitch * 0.30,
                    nk0[1] + d_yaw * 0.30,
                    nk0[2] + d_roll * 0.30,
                ],
            );
            pose.set_bone(
                "head",
                [
                    hd0[0] + d_pitch * 0.70,
                    hd0[1] + d_yaw * 0.70,
                    hd0[2] + d_roll * 0.70,
                ],
            );
            true
        }
        AnimePoseDragMode::SelectBoneOnly { .. } => true,
    }
}
