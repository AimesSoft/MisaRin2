use glam::Vec3;
use crate::handref::types::{HAND_ANGLE_COUNT, HandStyle, HandsMode};
use super::presets::HAND_RADIUS;
use super::*;
use std::path::Path;

const REFERENCE_GLB: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/hand-right.glb";

#[test]
fn all_16_presets_within_anatomical_limits() {
    assert_eq!(HAND_PRESETS.len(), 16);
    assert_eq!(HAND_DOF_SPECS.len(), HAND_ANGLE_COUNT);
    for preset in &HAND_PRESETS {
        let angles = angles_from_params(&preset.params);
        for i in 0..HAND_ANGLE_COUNT {
            assert!(
                angles[i] >= ANGLE_LOWER[i] - 1e-4 && angles[i] <= ANGLE_UPPER[i] + 1e-4,
                "preset '{}' DOF {} ({}) out of bounds: {} not in [{}, {}]",
                preset.id,
                i,
                HAND_DOF_SPECS[i].label_en,
                angles[i].to_degrees(),
                ANGLE_LOWER[i].to_degrees(),
                ANGLE_UPPER[i].to_degrees()
            );
        }
    }
}

#[test]
fn dof_specs_match_joint_dofs() {
    let mut cursor = 0;
    for dof in &JOINT_DOFS {
        assert_eq!(dof.offset, cursor);
        for k in 0..dof.kind.size() {
            let spec = &HAND_DOF_SPECS[cursor + k];
            assert_eq!(spec.index, cursor + k);
            assert_eq!(spec.joint, dof.joint);
            assert!((spec.min_rad - ANGLE_LOWER[cursor + k]).abs() < 1e-5);
            assert!((spec.max_rad - ANGLE_UPPER[cursor + k]).abs() < 1e-5);
        }
        cursor += dof.kind.size();
    }
    assert_eq!(cursor, HAND_ANGLE_COUNT);
}

#[test]
fn glb_load_subdivide_and_all_three_styles() {
    let path = Path::new(REFERENCE_GLB);
    if !path.exists() {
        return;
    }
    let bytes = std::fs::read(path).expect("read hand-right.glb");

    // Test level 0 and level 2 (default)
    let base_l0 = HandAsset::from_glb_bytes_with_subdivision(&bytes, 0).expect("load L0");
    let base_l2 = HandAsset::from_glb_bytes(&bytes).expect("load L2");
    assert!(base_l0.mesh.indices.len() >= 6000);
    assert_eq!(base_l2.mesh.indices.len(), base_l0.mesh.indices.len() * 16);
    assert!(base_l2.mesh.positions.len() > 15_000);

    // Verify normalized skin weights
    for ws in &base_l2.mesh.skin_weights {
        let sum: f32 = ws.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "skin weights sum = {sum}");
    }

    // Verify all 3 body styles via lazy cache
    let mut bodies = HandBodies::new(base_l2);
    let realistic = bodies.get(HandStyle::Realistic).clone();
    assert!(realistic.mesh.morph_positions.is_some());
    assert!(realistic.mesh.morph_normals.is_some());
    assert!(
        realistic
            .mesh
            .skin_joints
            .iter()
            .flatten()
            .any(|&j| j as usize == THENAR_JOINT_INDEX),
        "realistic style must rebind thumb metacarpal to Thenar bone"
    );

    let doll = bodies.get(HandStyle::Doll).clone();
    assert!(!doll.mesh.positions.is_empty());
    assert!(!doll.mesh.indices.is_empty());
    assert_eq!(doll.mesh.indices.len() % 3, 0);

    let planar = bodies.get(HandStyle::Planar).clone();
    assert!(!planar.mesh.positions.is_empty());
    assert!(!planar.mesh.indices.is_empty());
    assert!(planar.mesh.colors.is_some());
    assert_eq!(
        planar.mesh.colors.as_ref().unwrap().len(),
        planar.mesh.positions.len()
    );

    // Build both-hands scene & verify camera presets
    let cfg = HandSceneConfig {
        mode: HandsMode::Both,
        style: HandStyle::Planar,
        ..Default::default()
    };
    let scene = build_hand_meshes(&mut bodies, &cfg);
    assert_eq!(scene.meshes.len(), 2);
    assert!(scene.framing_radius > HAND_RADIUS);
    for vp in &HAND_VIEW_PRESETS {
        let cam = hand_camera_preset(
            vp.id,
            &scene.primary_frame,
            scene.framing_radius,
            35.0,
            None,
        )
        .expect("valid view preset");
        assert!(Vec3::from_array(cam.eye).length() > 0.1);
    }
}
