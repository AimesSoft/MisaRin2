use super::*;
use crate::handref::{
    garment::GarmentSession,
    render::{DEFAULT_CAMERA_FILL, fit_camera_to_points, orbit_camera, render_handref},
};
use pollster::block_on;

fn hardware() -> Option<PreviewGpu> {
    match block_on(PreviewGpu::new()) {
        Ok(gpu) => Some(gpu),
        // Headless Linux CI can have no hardware adapter. Never mask validation failures.
        Err(e) if !cfg!(target_os = "macos") && (e.contains("适配器") || e.contains("adapter")) =>
        {
            eprintln!("Skipping GPU-only test: {e}");
            None
        }
        Err(e) => panic!("HandRef GPU: {e}"),
    }
}

#[test]
fn garment_preview_matches_still_across_modes_and_resize() {
    let Some(mut gpu) = hardware() else {
        return;
    };
    let session = GarmentSession::new(Default::default());
    let mut meshes = session.build_render_meshes();
    let light = HandRefLight::default();
    let cam = fit_camera_to_points(
        &HandRefCamera {
            eye: [0.5, 0.15, 0.8],
            target: [0.; 3],
            up: [0., 1., 0.],
            fov_deg: 35.,
        },
        &session.framing_points(),
        1.34,
        DEFAULT_CAMERA_FILL,
    );
    let mut first = None;
    for (mode, shade, yaw, size) in [
        (HandRefShadingMode::Skin, false, 0., (321, 239)),
        (HandRefShadingMode::Notan, false, 0.17, (321, 239)),
        (HandRefShadingMode::LineArt, false, 0., (389, 291)),
        (HandRefShadingMode::LineArt, true, -0.21, (389, 291)),
        (HandRefShadingMode::Skin, false, 0., (321, 239)),
    ] {
        let shading = HandRefShading {
            mode,
            line_shade: shade,
            ..Default::default()
        };
        let camera = orbit_camera(&cam, yaw, 0.);
        let image = block_on(gpu.render(&meshes, &camera, &light, &shading, None, size)).unwrap();
        let still = render_handref(&meshes, &camera, &light, &shading, None, size);
        assert_eq!(image.len(), still.len());
        assert!(image.chunks_exact(4).all(|p| p[3] == 255));
        let bg = &still[..4];
        let mut samples = 0;
        let mut covered = 0;
        let mut error = 0;
        for (actual, expected) in image.chunks_exact(4).zip(still.chunks_exact(4)) {
            if actual == bg && expected == bg {
                continue;
            }
            if actual != bg {
                covered += 1;
            }
            error += actual[..3]
                .iter()
                .zip(expected)
                .map(|(a, b)| a.abs_diff(*b) as u64)
                .sum::<u64>();
            samples += 3;
        }
        let mae = error as f64 / samples as f64;
        eprintln!("{mode:?} shade={shade} covered={covered} mae={mae:.3}");
        assert!(covered > 1000);
        let tolerance = match mode {
            HandRefShadingMode::Skin => 12.,
            HandRefShadingMode::Notan => 18.,
            HandRefShadingMode::LineArt if shade => 20.,
            HandRefShadingMode::LineArt => 65.,
        };
        assert!(mae < tolerance, "preview diverged from CPU still: {mae}");
        if mode == HandRefShadingMode::Skin {
            if let Some(ref original) = first {
                assert_eq!(&image, original);
            }
            first = Some(image);
        }
    }
    let shading = HandRefShading::default();
    assert!(block_on(gpu.render(&meshes, &cam, &light, &shading, None, (0, 320))).is_err());
    let image = block_on(gpu.render(&meshes, &cam, &light, &shading, None, (321, 239))).unwrap();
    for mesh in &mut meshes {
        for p in &mut mesh.positions {
            p[0] += 0.1;
        }
    }
    let moved = block_on(gpu.render(&meshes, &cam, &light, &shading, None, (321, 239))).unwrap();
    assert!(
        image != moved,
        "cached vertex uploads must change on deformation"
    );
}

// A narrow fold has an interior ridge. Without the ridge pass, a silhouette-only
// outline looks correct around the outside but loses the feature the artist needs.
#[test]
fn line_art_preserves_fold_and_rejects_flat_fabric() {
    use crate::handref::MeshMaterialKind;
    let Some(mut gpu) = hardware() else {
        return;
    };
    let camera = HandRefCamera {
        eye: [0., 0., 0.45],
        target: [0.; 3],
        up: [0., 1., 0.],
        fov_deg: 35.,
    };
    let shading = HandRefShading {
        mode: HandRefShadingMode::LineArt,
        transparent_bg: true,
        line_threshold_deg: 10.,
        ..Default::default()
    };
    let mut cloth = RenderMesh {
        part_id: super::super::FABRIC_PART_ID,
        material: MeshMaterialKind::Fabric,
        double_sided: true,
        ..Default::default()
    };
    // Reverse winding to also exercise the double-sided path.
    for i in 0..=64 {
        let x = (i as f32 / 64. - 0.5) * 0.24;
        let z = 0.026 * (-(x / 0.014).powi(2)).exp();
        let n = glam::Vec3::new(2. * x * z / (0.014 * 0.014), 0., 1.).normalize();
        for y in [-0.12, 0.12] {
            cloth.positions.push([x, y, z]);
            cloth.normals.push((-n).to_array());
        }
        if i > 0 {
            let a = i * 2;
            cloth
                .indices
                .extend_from_slice(&[a - 2, a - 1, a + 1, a - 2, a + 1, a]);
        }
    }
    for folded in [true, false] {
        if !folded {
            cloth.positions.iter_mut().for_each(|p| p[2] = 0.);
            cloth.normals.fill([0., 0., -1.]);
        }
        let img = block_on(gpu.render(
            std::slice::from_ref(&cloth),
            &camera,
            &HandRefLight::default(),
            &shading,
            None,
            (160, 160),
        ))
        .unwrap();
        let center_ink = (48..112)
            .map(|y| {
                (68..92)
                    .filter(|&x| img[(y * 160 + x) * 4 + 3] > 80)
                    .count()
            })
            .sum::<usize>();
        if folded {
            assert!(center_ink >= 64, "ridge missing ({center_ink} pixels)");
        } else {
            assert_eq!(center_ink, 0);
        }
    }
}

#[test]
fn hand_preview_tracks_skin_and_line_art_for_both_sides() {
    use crate::handref::{
        hand::{HandAsset, HandBodies, HandSceneConfig, build_hand_meshes, hand_camera_preset},
        types::{HandSide, HandsMode},
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../misa-rin-core/tests/fixtures/plugins/handref-3d/assets/hand-right.glb");
    let Some(mut gpu) = hardware() else {
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let mut bodies =
        HandBodies::new(HandAsset::from_glb_bytes_with_subdivision(&bytes, 1).unwrap());
    for (mode, side) in [
        (HandsMode::Single, HandSide::Left),
        (HandsMode::Both, HandSide::Right),
    ] {
        let scene = build_hand_meshes(
            &mut bodies,
            &HandSceneConfig {
                mode,
                single_side: side,
                ..Default::default()
            },
        );
        let cam = hand_camera_preset(
            "back-34",
            &scene.primary_frame,
            scene.framing_radius,
            35.,
            None,
        )
        .unwrap();
        let light = HandRefLight::default();
        let size = (305, 305);
        for shading_mode in [
            HandRefShadingMode::Skin,
            HandRefShadingMode::Notan,
            HandRefShadingMode::LineArt,
        ] {
            let shading = HandRefShading {
                mode: shading_mode,
                ..Default::default()
            };
            let image =
                block_on(gpu.render(&scene.meshes, &cam, &light, &shading, None, size)).unwrap();
            let still = render_handref(&scene.meshes, &cam, &light, &shading, None, size);
            let bg = &still[..4];
            let mut coverage = 0;
            let mut diff = 0u64;
            let mut count = 0;
            for (p, q) in image.chunks_exact(4).zip(still.chunks_exact(4)) {
                if p == bg && q == bg {
                    continue;
                }
                coverage += usize::from(p != bg);
                diff += p[..3]
                    .iter()
                    .zip(q)
                    .map(|(a, b)| u64::from(a.abs_diff(*b)))
                    .sum::<u64>();
                count += 3;
            }
            let mae = diff as f64 / count as f64;
            eprintln!("hand {shading_mode:?} coverage={coverage} mae={mae:.3}");
            assert!(coverage > 400);
            assert!(
                mae < match shading_mode {
                    HandRefShadingMode::Skin => 12.,
                    HandRefShadingMode::Notan => 18.,
                    HandRefShadingMode::LineArt => 65.,
                }
            );
        }
    }
}
