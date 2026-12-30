use glam::Vec2;

use super::gizmo::{
    ANIME_SKELETON_SEGMENTS, AXIS_COLORS_RGB, AnimePoseDragMode, begin_pose_gizmo_drag,
    handle_anchor_world_pos, hit_test_pose_gizmo, point_along, sample_bone_fk_arcs,
    update_pose_gizmo_drag,
};
use super::overlay::{
    AnimePoseGizmoOverlay, PoseOverlayCircle, PoseOverlayLine, PoseOverlayPolyline,
};
use super::two_bone::AnimeIkHandle;
use crate::anime_pose::{AnimeCustomPose, AnimePoseAsset, AnimePoseRenderParams};

/// 构建当前姿态与交互状态下的 3D 视口 Gizmo 叠加图元（柔和骨骼线 + 次级关节 + 7 个主控 IK 圆球 + `selected_bone` 合法自由度旋转弧）
pub fn build_pose_gizmo_overlay(
    asset: &AnimePoseAsset,
    params: &AnimePoseRenderParams,
    pose: &AnimeCustomPose,
    selected_bone: Option<usize>,
    active_drag: Option<&AnimePoseDragMode>,
    width: u32,
    height: u32,
) -> AnimePoseGizmoOverlay {
    let mut ov = AnimePoseGizmoOverlay::default();
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let (cam_pos, view, proj) = AnimePoseAsset::camera_matrices(params, wf / hf);
    let world_mats = asset.evaluate_world_matrices(pose);

    let mut screen_pts: [Option<(Vec2, f32)>; 19] = [None; 19];
    for idx in 0..19 {
        if let Some(wp) = handle_anchor_world_pos(asset, &world_mats, idx) {
            screen_pts[idx] = AnimePoseAsset::project_world_point(wp, &view, &proj, wf, hf);
        }
    }

    // 1. 柔和半透明骨骼连线
    for &(p_idx, c_idx) in &ANIME_SKELETON_SEGMENTS {
        if let (Some((pa, _)), Some((pb, _))) = (screen_pts[p_idx], screen_pts[c_idx]) {
            let highlighted = selected_bone == Some(p_idx) || selected_bone == Some(c_idx);
            // 底层柔暗描边垫底，确保在浅色赛璐珞皮肤上依然清晰可读
            ov.lines.push(PoseOverlayLine {
                x0: pa.x,
                y0: pa.y,
                x1: pb.x,
                y1: pb.y,
                width: if highlighted { 3.8 } else { 3.0 },
                color: [22, 28, 42, if highlighted { 130 } else { 88 }],
                dashed: false,
            });
            ov.lines.push(PoseOverlayLine {
                x0: pa.x,
                y0: pa.y,
                x1: pb.x,
                y1: pb.y,
                width: if highlighted { 2.2 } else { 1.6 },
                color: if highlighted {
                    [255, 212, 96, 225]
                } else {
                    [138, 196, 255, 165]
                },
                dashed: false,
            });
        }
    }

    // 2. 选中骨骼的合法自由度 3D 旋转圆弧（后方半球自动切换 dashed: true 虚线）
    let active_fk = active_drag.and_then(|d| d.active_fk_axis());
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
        let _ = arcs.first().map(|a| (a.center_world, a.points_world.len()));
        for arc in &arcs {
            if let Some((drag_b, drag_ax)) = active_fk {
                if drag_b == sel_idx && drag_ax != arc.axis_index {
                    continue;
                }
            }
            let rgb = AXIS_COLORS_RGB[arc.axis_index.min(2)];
            let is_dragging_this = active_fk == Some((sel_idx, arc.axis_index));

            for target_behind in [true, false] {
                let mut run: Vec<[f32; 2]> = Vec::new();
                for i in 0..(arc.points_screen.len() - 1) {
                    let seg_behind = arc.behind_flags[i] && arc.behind_flags[i + 1];
                    if seg_behind == target_behind {
                        if run.is_empty() {
                            run.push(arc.points_screen[i]);
                        }
                        run.push(arc.points_screen[i + 1]);
                    } else if run.len() >= 2 {
                        ov.polylines.push(PoseOverlayPolyline {
                            points: std::mem::take(&mut run),
                            width: if target_behind {
                                1.6
                            } else if is_dragging_this {
                                3.4
                            } else {
                                2.3
                            },
                            color: [
                                rgb[0],
                                rgb[1],
                                rgb[2],
                                if target_behind {
                                    108
                                } else if is_dragging_this {
                                    255
                                } else {
                                    218
                                },
                            ],
                            dashed: target_behind,
                        });
                    } else {
                        run.clear();
                    }
                }
                if run.len() >= 2 {
                    ov.polylines.push(PoseOverlayPolyline {
                        points: run,
                        width: if target_behind {
                            1.6
                        } else if is_dragging_this {
                            3.4
                        } else {
                            2.3
                        },
                        color: [
                            rgb[0],
                            rgb[1],
                            rgb[2],
                            if target_behind {
                                108
                            } else if is_dragging_this {
                                255
                            } else {
                                218
                            },
                        ],
                        dashed: target_behind,
                    });
                }
            }

            // 当前角度握柄小圆珠
            let knob = point_along(&arc.points_screen, arc.current_param_t);
            ov.circles.push(PoseOverlayCircle {
                cx: knob[0],
                cy: knob[1],
                radius: if is_dragging_this { 5.8 } else { 4.4 },
                fill: [rgb[0], rgb[1], rgb[2], 250],
                stroke: [255, 255, 255, 245],
                stroke_width: 1.8,
            });
        }
    }

    // 3. 次级关节小圆点（非 7 主控 IK 的其余 12 个关节）
    for idx in 0..19 {
        if AnimeIkHandle::from_bone_index(idx).is_some() {
            continue;
        }
        let Some((sp, _)) = screen_pts[idx] else {
            continue;
        };
        let is_sel = selected_bone == Some(idx);
        ov.circles.push(PoseOverlayCircle {
            cx: sp.x,
            cy: sp.y,
            radius: if is_sel { 6.2 } else { 4.0 },
            fill: if is_sel {
                [255, 200, 72, 245]
            } else {
                [245, 250, 255, 205]
            },
            stroke: if is_sel {
                [255, 255, 255, 250]
            } else {
                [56, 118, 216, 215]
            },
            stroke_width: if is_sel { 2.2 } else { 1.6 },
        });
    }

    // 4. 醒目的 7 个主控 IK 圆球（选中或拖拽态高亮放大）
    let active_drag_bone = active_drag.map(|d| d.active_bone_index());
    for handle in AnimeIkHandle::ALL {
        let idx = handle.bone_index();
        let Some((sp, _)) = screen_pts[idx] else {
            continue;
        };
        let is_sel = selected_bone == Some(idx);
        let is_dragging = active_drag_bone == Some(idx)
            && !matches!(active_drag, Some(AnimePoseDragMode::FkArcDrag { .. }));

        let base_rgb: [u8; 3] = match handle {
            AnimeIkHandle::LeftWrist | AnimeIkHandle::LeftAnkle => [64, 176, 255],
            AnimeIkHandle::RightWrist | AnimeIkHandle::RightAnkle => [255, 108, 146],
            AnimeIkHandle::Pelvis => [255, 176, 68],
            AnimeIkHandle::Chest => [98, 222, 164],
            AnimeIkHandle::Head => [182, 138, 255],
        };

        let base_r = if handle == AnimeIkHandle::Pelvis {
            8.2
        } else {
            7.4
        };
        let radius = if is_dragging {
            base_r + 3.0
        } else if is_sel {
            base_r + 1.8
        } else {
            base_r
        };

        if is_sel || is_dragging {
            ov.circles.push(PoseOverlayCircle {
                cx: sp.x,
                cy: sp.y,
                radius: radius + 3.2,
                fill: [base_rgb[0], base_rgb[1], base_rgb[2], 58],
                stroke: [base_rgb[0], base_rgb[1], base_rgb[2], 145],
                stroke_width: 1.4,
            });
        }

        ov.circles.push(PoseOverlayCircle {
            cx: sp.x,
            cy: sp.y,
            radius,
            fill: [
                base_rgb[0],
                base_rgb[1],
                base_rgb[2],
                if is_dragging { 255 } else { 236 },
            ],
            stroke: if is_sel || is_dragging {
                [255, 255, 255, 255]
            } else {
                [248, 250, 255, 235]
            },
            stroke_width: if is_sel || is_dragging { 2.6 } else { 2.0 },
        });
    }

    ov
}

/// 视口交互会话状态机（可直接嵌入宿主 `CoreState` 并对接 `dispatch_viewport3d_pointer`）
#[derive(Debug, Clone, PartialEq)]
pub struct AnimePoseInteractiveState {
    pub selected_bone: Option<usize>,
    pub active_drag: Option<AnimePoseDragMode>,
    pub pin_feet: bool,
    pub symmetry_mode: bool,
    pub show_gizmo: bool,
}

impl Default for AnimePoseInteractiveState {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimePoseInteractiveState {
    pub const fn new() -> Self {
        Self {
            selected_bone: None,
            active_drag: None,
            pin_feet: true,
            symmetry_mode: false,
            show_gizmo: true,
        }
    }

    pub fn clear_drag(&mut self) {
        self.active_drag = None;
    }

    /// 处理归一化视口指针事件（`phase`: `0=Down, 1=Move, 2=Up, 3=Cancel`; `u, v ∈ [0.0, 1.0]`）。
    ///
    /// - 仅当 `show_gizmo == true` 且点中 IK 圆球、选中骨骼的合法 FK 旋转弧或骨骼关节点时，`Down` 才返回 `true`；
    /// - 点在空白背景或远离骨架的模型区域时，`Down` 严格返回 `false`，保证宿主原生视口 100% 顺滑进入左键相机 Orbit！
    pub fn handle_viewport_pointer(
        &mut self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &mut AnimeCustomPose,
        width: u32,
        height: u32,
        phase: u32,
        u: f64,
        v: f64,
    ) -> bool {
        let w = width.max(1);
        let h = height.max(1);
        let px = (u.clamp(0.0, 1.0) as f32) * (w as f32);
        let py = (v.clamp(0.0, 1.0) as f32) * (h as f32);
        match phase {
            0 => self.pointer_down(asset, params, pose, w, h, px, py),
            1 => self.pointer_move(asset, params, pose, w, h, px, py),
            2 | 3 => self.pointer_up(),
            _ => false,
        }
    }

    pub fn pointer_down(
        &mut self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &AnimeCustomPose,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> bool {
        if !self.show_gizmo {
            self.active_drag = None;
            return false;
        }
        let Some(hit) = hit_test_pose_gizmo(
            asset,
            params,
            pose,
            self.selected_bone,
            width,
            height,
            px,
            py,
        ) else {
            self.active_drag = None;
            return false;
        };
        let (sel_idx, drag) = begin_pose_gizmo_drag(
            asset,
            params,
            pose,
            hit,
            self.pin_feet,
            width,
            height,
            px,
            py,
        );
        self.selected_bone = Some(sel_idx);
        self.active_drag = Some(drag);
        true
    }

    pub fn pointer_move(
        &mut self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &mut AnimeCustomPose,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
    ) -> bool {
        let Some(ref drag) = self.active_drag else {
            return false;
        };
        update_pose_gizmo_drag(
            asset,
            params,
            pose,
            drag,
            self.symmetry_mode,
            width,
            height,
            px,
            py,
        )
    }

    pub fn pointer_up(&mut self) -> bool {
        if self.active_drag.take().is_some() {
            true
        } else {
            false
        }
    }

    pub fn build_overlay(
        &self,
        asset: &AnimePoseAsset,
        params: &AnimePoseRenderParams,
        pose: &AnimeCustomPose,
        width: u32,
        height: u32,
    ) -> Option<AnimePoseGizmoOverlay> {
        if !self.show_gizmo {
            return None;
        }
        Some(build_pose_gizmo_overlay(
            asset,
            params,
            pose,
            self.selected_bone,
            self.active_drag.as_ref(),
            width,
            height,
        ))
    }
}
