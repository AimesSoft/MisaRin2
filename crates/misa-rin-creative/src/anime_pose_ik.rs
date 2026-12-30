//! 二次元全身人偶 IK/FK 视口交互、合法自由度圆弧 Gizmo、抗锯齿 2D 叠加光栅化与画师快捷宏模块。

mod gizmo;
mod gizmo_overlay;
mod overlay;
mod pose_ops;
mod two_bone;

#[cfg(test)]
mod tests;

pub use gizmo::{
    ANIME_SKELETON_SEGMENTS, AnimePoseDragMode, AnimePoseGizmoHit, begin_pose_gizmo_drag,
    hit_test_pose_gizmo, slide_along, update_pose_gizmo_drag,
};
pub use gizmo_overlay::{AnimePoseInteractiveState, build_pose_gizmo_overlay};
pub use overlay::{
    AnimePoseGizmoOverlay, PoseOverlayCircle, PoseOverlayLine, PoseOverlayPolyline,
    draw_pose_gizmo_overlay,
};
pub use pose_ops::{
    AnimePoseResetPart, apply_auto_ground, apply_contrapposto, apply_look_at_camera,
    apply_torso_arch, flip_pose_left_right, mirror_pose_side, reset_pose_part,
    sync_symmetric_bone,
};
pub use two_bone::{
    AnimeIkHandle, AnimeLimbKind, compute_limb_pole_angle_deg, set_limb_pole_angle_deg,
    solve_limb_two_bone_ik,
};
