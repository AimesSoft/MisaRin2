//! HandRef M1 core hand engine: GLB loading + Loop subdivision, 25-joint / 23-DOF anatomical
//! skeleton, Thenar auxiliary bone, 3 body styles (Realistic + boniness morph, Doll BJD via SDF +
//! Surface Nets, Planar block hand with 4-region vertex colors), 16 hand presets, single/pair &
//! custom world placement, and 6 anatomical camera view presets.

mod asset;
mod presets;
mod rig;
mod sdf;
mod styles;

#[cfg(test)]
mod tests;

pub use asset::{DEFAULT_SUBDIVISION_LEVELS, HandAsset, SkinnedHandMesh, compute_vertex_normals};
pub use presets::{
    FingerParams, HAND_PRESETS, HAND_VIEW_PRESETS, HandFrame, HandPreset, HandSceneConfig,
    HandSceneOutput, HandViewPreset, HandWorldPlacement, PoseParams, ThumbParams,
    angles_from_params, build_hand_meshes, build_single_hand_mesh, canonical_orientation,
    hand_camera_preset, hand_preset_by_id, preset_angles,
};
pub use rig::{
    ANGLE_LOWER, ANGLE_UPPER, CENTER_JOINTS, CENTER_RATIO, CHILD, DofKind, FINGERS, Finger,
    HAND_DOF_SPECS, HandAngles, HandDofSpec, HandPose, HandRefError, JOINT_DOFS, JOINTS,
    JointDof, LANDMARK_COUNT, LANDMARK_JOINTS, LANDMARK_PARENT, LONG_FINGERS,
    PALM_LANDMARK_INDEX, PALM_LANDMARK_MIDDLE, PALM_LANDMARK_WRIST, PARENT,
    RIGID_PALM_LANDMARKS, RestRig, THENAR_JOINT_INDEX, THUMB_MCP, THUMB_METACARPAL, Thenar,
    WRIST, angle_offset, average_angles, clamp_angles, finger_angles, forward_kinematics,
    joint_index, pose_from_angles, pose_from_angles_at, rest_angles, slerp_pose,
    thumb_base_rotation,
};
pub use sdf::{Girth, measure_girth};
pub use styles::{
    HandBodies, PLANAR_COLOR_FINGER, PLANAR_COLOR_FOREARM, PLANAR_COLOR_PALM,
    PLANAR_COLOR_THENAR, build_doll_asset, build_planar_asset, build_realistic_asset,
};
