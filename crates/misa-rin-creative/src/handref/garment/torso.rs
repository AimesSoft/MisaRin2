//! HandRef M3 人台骨架、资产（`legs.glb` / `legs.json`）、`BodyShape` SDF 碰撞场、
//! 末端 IK (`reach`) 与 3D 关节弧线 Gizmo (`ViewportOverlay`)。
//!
//! 坐标系约定（人体空间，米）：Y 向上，人面朝 +Z，人的左侧在 +X，站立时脚底在 y = 0。
//! 场景显示时缩放 `TORSO_SCALE = 0.4` 并以 `figure.center` 居中到原点，与手部参考共用同一相机标尺。

mod figure;
mod gizmo;
mod ik;
mod kinematics;
mod mesh;
mod sdf;
mod skeleton;
#[cfg(test)]
mod torso_tests;

pub use figure::{
    LEGS_JSON, LegsJsonContour, figure_for, lower_figure, lower_leg_contours, upper_figure,
};
pub use gizmo::{
    ARC_STEP, CarriedPoint, GarmentFramingSpec, RING_POINTS, TorsoGizmoHit, TwistRing,
    ViewportProjector, build_torso_gizmo_overlay, distance_to_polyline, dof_arc, drag_joint_or_arc,
    dragged_point, garment_framing_points, garment_framing_points_with_figure, handle_axes,
    hit_test_joint, point_along, ring_through, sample_dof_arc, slide_along,
};
pub use ik::{
    ARM_RADIUS, CLOTH_GAP, ClosingHipSpec, FOOT_GAP, LEG_SAMPLES, TorsoHandle, approach_angles,
    clear_shin, closing_hip, convex_gap, directly_clear, follow_orbit, joint_frames, leg_clearance,
    limb_clearance, nearest_clearance, reach, room_samples, torso_handles,
};
pub use kinematics::{
    BOARD_DEPTH, BOARD_FRONT, BOARD_HEIGHT, BOARD_ROUND, BOARD_WIDTH, BOARD_Z, BodyPrimitive,
    CutPlane, FLOOR_HEIGHT, FLOOR_RADIUS, FLOOR_ROUND, FLOOR_Z, Figure, PrimitiveShape,
    STOOL_RADIUS, STOOL_ROUND, STOOL_Z, SeatSpec, SupportMode, SupportPoint, TorsoFrames,
    articulate, interpolate_frames, outside_seat, preset_seat, settle_frames, stand_in_front,
    stool_clearance, torso_forward_kinematics, visible_stool_height,
};
pub use mesh::{
    DRESS_FORM_CELL, DRESS_FORM_COLOR, DRESS_FORM_FINISH, JointShape, LegMesh, MANNEQUIN_COLOR,
    PROP_COLOR, SurfaceMesh, build_mannequin_mesh, build_support_prop_meshes,
    build_support_prop_meshes_with_target, clip_mesh, compute_vertex_normals, joint_shape,
    surface_nets,
};
pub use sdf::{BodyShape, round_cone_sdf, smooth_union};
pub use skeleton::{
    BodyHalf, JOINT_ANKLE_L, JOINT_ANKLE_R, JOINT_CHEST, JOINT_ELBOW_L, JOINT_ELBOW_R, JOINT_HIP_L,
    JOINT_HIP_R, JOINT_KNEE_L, JOINT_KNEE_R, JOINT_NECK, JOINT_PELVIS, JOINT_SHOULDER_L,
    JOINT_SHOULDER_R, JOINT_TOE_L, JOINT_TOE_R, JOINT_WRIST_L, JOINT_WRIST_R, LOWER_PRESET_IDS,
    TORSO_CHILD, TORSO_DOFS, TORSO_JOINTS, TORSO_PARENT, TORSO_SCALE, TorsoAngles, TorsoDofSpec,
    UPPER_PRESET_IDS, joint_side, mirror_rotation, mirror_x, rest_torso_angles,
    torso_angles_by_preset, torso_pose_from_angles,
};
