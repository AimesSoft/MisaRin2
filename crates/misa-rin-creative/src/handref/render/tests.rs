use super::*;
use crate::handref::hand::{
    HandAsset, HandBodies, HandSceneConfig, build_hand_meshes, hand_camera_preset,
};
use crate::handref::types::{
    FabricFinish, GrayTexture, HandSide, HandStyle, HandsMode, OverlayCircle, OverlayLine,
    OverlayPolyline,
};
use std::path::Path;
use std::sync::Arc;

const REFERENCE_GLB: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/hand-right.glb";

fn unit_cube_mesh(part_id: u8, material: MeshMaterialKind) -> RenderMesh {
    let r = 0.06f32;
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [0.0, 0.0, 1.0],
            [[-r, -r, r], [r, -r, r], [r, r, r], [-r, r, r]],
        ),
        (
            [0.0, 0.0, -1.0],
            [[r, -r, -r], [-r, -r, -r], [-r, r, -r], [r, r, -r]],
        ),
        (
            [1.0, 0.0, 0.0],
            [[r, -r, r], [r, -r, -r], [r, r, -r], [r, r, r]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [[-r, -r, -r], [-r, -r, r], [-r, r, r], [-r, r, -r]],
        ),
        (
            [0.0, 1.0, 0.0],
            [[-r, r, r], [r, r, r], [r, r, -r], [-r, r, -r]],
        ),
        (
            [0.0, -1.0, 0.0],
            [[-r, -r, -r], [r, -r, -r], [r, -r, r], [-r, -r, r]],
        ),
    ];
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for (n, verts) in faces {
        let base = positions.len() as u32;
        for v in verts {
            positions.push(v);
            normals.push(n);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    RenderMesh {
        positions,
        normals,
        colors: None,
        indices,
        part_id,
        material,
        base_color: [0.9, 0.78, 0.68],
        double_sided: false,
        front_face_shadow_only: false,
        ..Default::default()
    }
}

#[test]
fn camera_helpers_roundtrip_hitchcock_and_fit_points() {
    let cam = HandRefCamera::default();
    let w = 640u32;
    let h = 480u32;
    let (orig, dir) = screen_ray(&cam, 320.0, 240.0, w, h);
    let p = [
        orig[0] + dir[0] * 0.4,
        orig[1] + dir[1] * 0.4,
        orig[2] + dir[2] * 0.4,
    ];
    let proj = project_point(&cam, p, w, h).expect("center point projects");
    assert!((proj[0] - 320.0).abs() < 1e-3);
    assert!((proj[1] - 240.0).abs() < 1e-3);
    assert!((proj[2] - 0.4).abs() < 1e-3);

    let zoomed = zoom_camera(&cam, 0.5);
    let d0 = (Vec3::from_array(cam.eye) - Vec3::from_array(cam.target)).length();
    let d1 = (Vec3::from_array(zoomed.eye) - Vec3::from_array(zoomed.target)).length();
    assert!((d1 - d0 * 0.5).abs() < 1e-4);

    let dolly = hitchcock_fov(&cam, 70.0);
    assert!((dolly.fov_deg - 70.0).abs() < 1e-4);
    let dd = (Vec3::from_array(dolly.eye) - Vec3::from_array(dolly.target)).length();
    assert!(
        dd < d0,
        "wider FOV moves camera closer to preserve subject scale"
    );

    let orb = orbit_camera(&cam, 0.4, 0.2);
    let do_dist = (Vec3::from_array(orb.eye) - Vec3::from_array(orb.target)).length();
    assert!((do_dist - d0).abs() < 1e-4);

    // Positive delta_pitch_rad (drag down) must raise camera elevation, matching
    // `trackball_orbit_camera` and clamping cleanly at ±88° without pole flip.
    let flat_cam = HandRefCamera {
        eye: [0.0, 0.0, 1.0],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_deg: 35.0,
    };
    let orb_down = orbit_camera(&flat_cam, 0.0, 0.3);
    let tb_down = trackball_orbit_camera(&flat_cam, 0.0, 0.3);
    assert!(
        orb_down.eye[1] > 0.25 && (orb_down.eye[1] - tb_down.eye[1]).abs() < 1e-5,
        "orbit_camera positive pitch must raise eye identically to trackball_orbit_camera: orb={:?} tb={:?}",
        orb_down.eye,
        tb_down.eye
    );
    let orb_up = orbit_camera(&flat_cam, 0.0, -0.3);
    let tb_up = trackball_orbit_camera(&flat_cam, 0.0, -0.3);
    assert!(
        orb_up.eye[1] < -0.25 && (orb_up.eye[1] - tb_up.eye[1]).abs() < 1e-5,
        "orbit_camera negative pitch must lower eye identically to trackball_orbit_camera: orb={:?} tb={:?}",
        orb_up.eye,
        tb_up.eye
    );

    let mut high = flat_cam;
    let mut low = flat_cam;
    for _ in 0..20 {
        high = orbit_camera(&high, 0.1, 0.4);
        low = orbit_camera(&low, -0.1, -0.4);
    }
    let max_sin = (88.0 * DEG_TO_RAD).sin();
    assert!(
        (high.eye[1] - max_sin).abs() < 1e-3,
        "upper pole clamp failed: eye={:?}",
        high.eye
    );
    assert!(
        (low.eye[1] + max_sin).abs() < 1e-3,
        "lower pole clamp failed: eye={:?}",
        low.eye
    );
    // Pulling back away from clamped poles must move smoothly in the opposite direction.
    let backed_off_high = orbit_camera(&high, 0.0, -0.3);
    let backed_off_low = orbit_camera(&low, 0.0, 0.3);
    assert!(backed_off_high.eye[1] < high.eye[1] - 0.01);
    assert!(backed_off_low.eye[1] > low.eye[1] + 0.01);

    // Verify `fit_camera_to_points` encloses full upper/lower mannequin + floor disc without clipping
    let mut points = Vec::new();
    for &y in &[-0.28f32, 0.0, 0.31] {
        for k in 0..16 {
            let a = (k as f32 / 16.0) * std::f32::consts::TAU;
            let rad = if y < -0.2 { 0.22 } else { 0.16 };
            points.push([rad * a.cos(), y, rad * a.sin()]);
        }
    }
    let base_view_dir = (Vec3::from_array(cam.eye) - Vec3::from_array(cam.target)).normalize();

    for &(vw, vh) in &[(360u32, 640u32), (720, 540), (960, 420)] {
        let aspect = vw as f32 / vh as f32;
        let fitted = fit_camera_to_points(&cam, &points, aspect, DEFAULT_CAMERA_FILL);
        let fitted_dir =
            (Vec3::from_array(fitted.eye) - Vec3::from_array(fitted.target)).normalize();
        assert!(
            fitted_dir.dot(base_view_dir) > 0.9999,
            "fit_camera_to_points must preserve viewing direction"
        );

        let margin_x = vw as f32 * (1.0 - DEFAULT_CAMERA_FILL) * 0.5;
        let margin_y = vh as f32 * (1.0 - DEFAULT_CAMERA_FILL) * 0.5;
        let mut min_sx = f32::INFINITY;
        let mut max_sx = f32::NEG_INFINITY;
        let mut min_sy = f32::INFINITY;
        let mut max_sy = f32::NEG_INFINITY;
        for &pt in &points {
            let sp = project_point(&fitted, pt, vw, vh).expect("fitted point visible");
            min_sx = min_sx.min(sp[0]);
            max_sx = max_sx.max(sp[0]);
            min_sy = min_sy.min(sp[1]);
            max_sy = max_sy.max(sp[1]);
        }
        assert!(
            min_sx >= margin_x - 0.5
                && max_sx <= vw as f32 - margin_x + 0.5
                && min_sy >= margin_y - 0.5
                && max_sy <= vh as f32 - margin_y + 0.5,
            "points clipped outside fill bounds on {vw}x{vh}: x=[{min_sx}, {max_sx}], y=[{min_sy}, {max_sy}]"
        );
        // At least one axis must tightly match the fill margin
        let tight_x =
            (min_sx - margin_x).abs() < 1.0 || ((vw as f32 - margin_x) - max_sx).abs() < 1.0;
        let tight_y =
            (min_sy - margin_y).abs() < 1.0 || ((vh as f32 - margin_y) - max_sy).abs() < 1.0;
        assert!(tight_x || tight_y, "framing must tightly fit subject");
    }
}

#[test]
fn shadow_map_zero_acne_on_grazing_slopes_and_smooth_bilinear_pcf() {
    // Large sloped flat quad tilted at 74° to the light (harsh grazing angle test)
    let tilt = 74.0 * DEG_TO_RAD;
    let n = Vec3::new(tilt.sin(), 0.0, tilt.cos()).normalize();
    let tangent = Vec3::new(tilt.cos(), 0.0, -tilt.sin()).normalize();
    let bitan = Vec3::Y;
    let r = 0.14f32;
    let corners = [
        -tangent * r - bitan * r,
        tangent * r - bitan * r,
        tangent * r + bitan * r,
        -tangent * r + bitan * r,
    ];
    let receiver = RenderMesh {
        positions: corners.map(|v| v.to_array()).to_vec(),
        normals: vec![n.to_array(); 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        part_id: 1,
        material: MeshMaterialKind::Mannequin,
        base_color: [0.85, 0.85, 0.85],
        ..Default::default()
    };

    let key_dir = Vec3::Z;
    let shadow_alone = ShadowMap::build(&[receiver.clone()], key_dir, SHADOW_MAP_SIZE);
    for iy in -25..=25 {
        for ix in -25..=25 {
            let p = tangent * (ix as f32 * 0.004) + bitan * (iy as f32 * 0.004);
            let vis = shadow_alone.sample_pcf(p, n);
            assert!(
                (vis - 1.0).abs() < 1e-4,
                "unoccluded 74°-tilted surface must have zero shadow acne (got vis={vis} at ({ix},{iy}))"
            );
        }
    }

    // Add a small close contact occluder 5mm in front of the plane -> verify crisp shadow + smooth bilinear penumbra
    let occ_z = 0.005f32;
    let occ_r = 0.025f32;
    let occluder = RenderMesh {
        positions: vec![
            [-occ_r, -occ_r, occ_z],
            [occ_r, -occ_r, occ_z],
            [occ_r, occ_r, occ_z],
            [-occ_r, occ_r, occ_z],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        part_id: 6,
        material: MeshMaterialKind::Fabric,
        double_sided: true,
        front_face_shadow_only: true,
        ..Default::default()
    };
    let flat_receiver = RenderMesh {
        positions: vec![
            [-0.12, -0.12, 0.0],
            [0.12, -0.12, 0.0],
            [0.12, 0.12, 0.0],
            [-0.12, 0.12, 0.0],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        part_id: 1,
        material: MeshMaterialKind::Mannequin,
        ..Default::default()
    };
    let shadow_contact = ShadowMap::build(&[flat_receiver, occluder], key_dir, SHADOW_MAP_SIZE);
    assert!(
        shadow_contact.sample_pcf(Vec3::ZERO, Vec3::Z) < 0.02,
        "5mm close contact shadow under collar/finger must be preserved"
    );
    // Sweep across the penumbra edge at x = occ_r (0.025m) in fine 0.05mm sub-texel steps
    let mut prev_vis = 0.0f32;
    let mut intermediate_taps = 0usize;
    for k in 0..40 {
        let x = occ_r - 0.001 + (k as f32) * 0.00005;
        let vis = shadow_contact.sample_pcf(Vec3::new(x, 0.0, 0.0), Vec3::Z);
        assert!(
            vis + 1e-4 >= prev_vis,
            "bilinear PCF penumbra must increase monotonically without stair-step jumps ({prev_vis} -> {vis})"
        );
        if vis > 0.05 && vis < 0.95 {
            intermediate_taps += 1;
        }
        prev_vis = vis;
    }
    assert!(
        intermediate_taps >= 12,
        "sub-texel bilinear PCF must produce smooth continuous penumbra (got {intermediate_taps} intermediate steps)"
    );
}

#[test]
fn seam_texture_bump_and_fabric_finish_studio_highlights() {
    // Build a 128x128 GrayTexture with a vertical dark seam groove around u = 0.5
    let tw = 128u32;
    let th = 128u32;
    let mut data = vec![255u8; (tw * th) as usize];
    for y in 0..th {
        for x in 0..tw {
            let du = ((x as f32) / (tw - 1) as f32 - 0.5).abs();
            let groove = (-((du / 0.035).powi(2))).exp() * 0.5;
            data[(y * tw + x) as usize] = to_u8(1.0 - groove);
        }
    }
    let seam_tex = Arc::new(GrayTexture {
        width: tw,
        height: th,
        data,
    });

    let cloth_quad = |bump_scale: f32, finish: FabricFinish| -> RenderMesh {
        let r = 0.09f32;
        RenderMesh {
            positions: vec![[-r, -r, 0.0], [r, -r, 0.0], [r, r, 0.0], [-r, r, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
            indices: vec![0, 1, 2, 0, 2, 3],
            part_id: FABRIC_PART_ID,
            material: MeshMaterialKind::Fabric,
            base_color: [0.85, 0.83, 0.79],
            seam_texture: Some(Arc::clone(&seam_tex)),
            seam_bump_scale: bump_scale,
            fabric_finish: Some(finish),
            double_sided: true,
            front_face_shadow_only: true,
            ..Default::default()
        }
    };

    let cam = HandRefCamera {
        eye: [0.0, 0.0, 0.34],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_deg: 35.0,
    };
    // Side light from the LEFT (-65° azimuth): left inner wall of groove should darken, right inner wall catch light
    let side_light = HandRefLight {
        azimuth_deg: -65.0,
        elevation_deg: 15.0,
        intensity: 3.0,
        ambient: 0.35,
        rim: 0.0,
    };
    let shading = HandRefShading {
        mode: HandRefShadingMode::Skin,
        ..Default::default()
    };

    let flat_img = render_handref(
        &[cloth_quad(0.0, FabricFinish::default())],
        &cam,
        &side_light,
        &shading,
        None,
        (128, 128),
    );
    let bump_img = render_handref(
        &[cloth_quad(1.5, FabricFinish::default())],
        &cam,
        &side_light,
        &shading,
        None,
        (128, 128),
    );

    let luma = |img: &[u8], x: usize, y: usize| -> f32 {
        let i = (y * 128 + x) * 4;
        0.299 * img[i] as f32 + 0.587 * img[i + 1] as f32 + 0.114 * img[i + 2] as f32
    };
    // Center groove (`x = 64`) is darkened by `seam_texture` albedo relative to untouched cloth (`x = 32`)
    assert!(
        luma(&flat_img, 64, 64) + 25.0 < luma(&flat_img, 32, 64),
        "SeamTexture must darken groove albedo"
    );
    // With bump = 1.5 and light from left (-X), right wall of groove (`x = 66`) is brighter than left wall (`x = 62`)
    let flat_asym = luma(&flat_img, 66, 64) - luma(&flat_img, 62, 64);
    let bump_asym = luma(&bump_img, 66, 64) - luma(&bump_img, 62, 64);
    assert!(
        bump_asym > flat_asym + 8.0,
        "UV bump perturbation must create directional 3D groove relief (flat_asym={flat_asym}, bump_asym={bump_asym})"
    );

    // Verify Down-jacket clearcoat (`clearcoat = 0.55`) produces stronger studio reflection than matte wool Coat
    let down_finish = FabricFinish {
        roughness: 0.55,
        sheen: 0.0,
        sheen_roughness: 0.0,
        specular_intensity: 0.5,
        clearcoat: 0.55,
        clearcoat_roughness: 0.32,
    };
    let coat_finish = FabricFinish {
        roughness: 0.95,
        sheen: 1.0,
        sheen_roughness: 0.85,
        specular_intensity: 0.08,
        clearcoat: 0.0,
        clearcoat_roughness: 0.0,
    };
    let ambient_only = HandRefLight {
        azimuth_deg: 0.0,
        elevation_deg: 45.0,
        intensity: 0.0,
        ambient: 1.2,
        rim: 0.0,
    };
    let down_img = render_handref(
        &[cloth_quad(0.0, down_finish)],
        &cam,
        &ambient_only,
        &shading,
        None,
        (96, 96),
    );
    let coat_img = render_handref(
        &[cloth_quad(0.0, coat_finish)],
        &cam,
        &ambient_only,
        &shading,
        None,
        (96, 96),
    );
    let down_center = down_img[(48 * 96 + 48) * 4];
    let coat_center = coat_img[(48 * 96 + 48) * 4];
    assert!(
        down_center > coat_center + 4,
        "clearcoat nylon must reflect front RoomEnvironment fill softbox more strongly than matte wool ({down_center} vs {coat_center})"
    );
}

#[test]
fn lineart_per_vertex_part_ids_half_step_vs_panel_boundary() {
    let cam = HandRefCamera {
        eye: [0.0, 0.0, 0.35],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_deg: 35.0,
    };
    let light = HandRefLight::default();
    let shading = HandRefShading {
        mode: HandRefShadingMode::LineArt,
        line_shade: false,
        transparent_bg: true,
        line_width: 1.5,
        ..Default::default()
    };

    // Coplanar two-panel quad split vertically at x = 0:
    // Case A: half-step 6.0 vs 6.5 (`|6.0 - 6.5| = 0.5 < 0.625` -> NO inner line!)
    let make_split_quad = |right_part: f32| -> RenderMesh {
        let r = 0.08f32;
        RenderMesh {
            positions: vec![
                [-r, -r, 0.0],
                [0.0, -r, 0.0],
                [0.0, r, 0.0],
                [-r, r, 0.0],
                [0.0, -r, 0.0],
                [r, -r, 0.0],
                [r, r, 0.0],
                [0.0, r, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 8],
            part_ids: Some(vec![
                6.0, 6.0, 6.0, 6.0, right_part, right_part, right_part, right_part,
            ]),
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            part_id: FABRIC_PART_ID,
            material: MeshMaterialKind::Fabric,
            double_sided: true,
            front_face_shadow_only: true,
            ..Default::default()
        }
    };

    let half_step_img = render_handref(
        &[make_split_quad(6.5)],
        &cam,
        &light,
        &shading,
        None,
        (128, 128),
    );
    let full_step_img = render_handref(
        &[make_split_quad(7.0)],
        &cam,
        &light,
        &shading,
        None,
        (128, 128),
    );

    let count_center_seam_ink = |img: &[u8]| -> usize {
        let mut n = 0;
        for y in 44..84 {
            for x in 61..67 {
                if img[(y * 128 + x) * 4 + 3] > 32 {
                    n += 1;
                }
            }
        }
        n
    };
    assert_eq!(
        count_center_seam_ink(&half_step_img),
        0,
        "0.5 half-step part_id gradient must NOT produce spurious inner seam line"
    );
    assert!(
        count_center_seam_ink(&full_step_img) >= 40,
        "1.0 discrete part_id boundary must draw crisp inner seam line"
    );
}

#[test]
fn render_three_modes_and_transparent_baking_on_cube() {
    let mesh = unit_cube_mesh(0, MeshMaterialKind::Skin);
    let cam = HandRefCamera::default();
    let light = HandRefLight::default();

    // 1. Skin transparent background (2× SSAA with premultiplied alpha resolve)
    let mut shading = HandRefShading {
        mode: HandRefShadingMode::Skin,
        transparent_bg: true,
        ..Default::default()
    };
    let rgba = render_handref(&[mesh.clone()], &cam, &light, &shading, None, (128, 128));
    assert_eq!(rgba.len(), 128 * 128 * 4);
    assert_eq!(rgba[3], 0, "corner background pixel must have alpha = 0");
    let opaque_count = rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
    assert!(
        opaque_count > 500,
        "subject must have opaque interior pixels"
    );
    // Verify semi-transparent silhouette AA pixels exist and have uncontaminated non-dark skin RGB
    let edge_pixels: Vec<&[u8]> = rgba
        .chunks_exact(4)
        .filter(|p| p[3] > 0 && p[3] < 255)
        .collect();
    assert!(
        edge_pixels.len() > 30,
        "2× SSAA must produce smooth anti-aliased silhouette edge pixels"
    );
    for px in &edge_pixels {
        assert!(
            px[0] > 60,
            "premultiplied alpha resolve must prevent black halo on semi-transparent skin edge (got {:?})",
            px
        );
    }

    // 2. Notan transparent background
    shading.mode = HandRefShadingMode::Notan;
    let notan = render_handref(&[mesh.clone()], &cam, &light, &shading, None, (128, 128));
    assert_eq!(notan[3], 0);
    assert!(notan.chunks_exact(4).filter(|p| p[3] == 255).count() > 500);

    // 3. LineArt transparent pure-ink baking (line_shade = false)
    shading.mode = HandRefShadingMode::LineArt;
    shading.line_shade = false;
    let lineart = render_handref(&[mesh.clone()], &cam, &light, &shading, None, (128, 128));
    assert_eq!(
        lineart[3], 0,
        "background must be transparent in lineart bake"
    );
    let ink_pixels: Vec<&[u8]> = lineart.chunks_exact(4).filter(|p| p[3] > 0).collect();
    assert!(
        ink_pixels.len() > 80,
        "lineart must produce visible ink strokes"
    );
    for px in &ink_pixels {
        assert_eq!([px[0], px[1], px[2]], INK_RGBA_U8);
    }

    // 4. LineArt with shade + fabric apparent ridges (part_id = 6)
    let fabric_mesh = unit_cube_mesh(FABRIC_PART_ID, MeshMaterialKind::Fabric);
    shading.line_shade = true;
    shading.transparent_bg = true;
    let fabric_line = render_handref(&[fabric_mesh], &cam, &light, &shading, None, (128, 128));
    assert_eq!(fabric_line[3], 0);
    assert!(fabric_line.chunks_exact(4).filter(|p| p[3] > 200).count() > 500);

    // 5. Overlay rendering smoke test
    let overlay = ViewportOverlay {
        lines: vec![OverlayLine {
            x0: 10.0,
            y0: 10.0,
            x1: 110.0,
            y1: 20.0,
            width: 2.0,
            color: [255, 64, 64, 255],
            dashed: true,
        }],
        circles: vec![OverlayCircle {
            cx: 64.0,
            cy: 64.0,
            radius: 8.0,
            fill: [255, 255, 255, 220],
            stroke: [20, 20, 20, 255],
            stroke_width: 2.0,
        }],
        polylines: vec![OverlayPolyline {
            points: vec![[20.0, 90.0], [60.0, 100.0], [100.0, 85.0]],
            width: 2.0,
            color: [64, 160, 255, 255],
            dashed: false,
        }],
    };
    shading.transparent_bg = false;
    shading.mode = HandRefShadingMode::Skin;
    let with_ov = render_handref(&[mesh], &cam, &light, &shading, Some(&overlay), (128, 128));
    assert_eq!(with_ov[3], 255);
}

#[test]
fn render_real_hand_glb_all_modes() {
    let path = Path::new(REFERENCE_GLB);
    if !path.exists() {
        return;
    }
    let bytes = std::fs::read(path).expect("read hand-right.glb");
    let base = HandAsset::from_glb_bytes_with_subdivision(&bytes, 1).expect("load hand L1");
    let mut bodies = HandBodies::new(base);
    let cfg = HandSceneConfig {
        mode: HandsMode::Single,
        single_side: HandSide::Right,
        style: HandStyle::Realistic,
        ..Default::default()
    };
    let scene = build_hand_meshes(&mut bodies, &cfg);
    let cam = hand_camera_preset(
        "back-34",
        &scene.primary_frame,
        scene.framing_radius,
        35.0,
        None,
    )
    .expect("back-34 camera");
    let light = HANDREF_LIGHT_PRESETS[0].apply_to(HandRefLight::default());

    for (mode, line_shade) in [
        (HandRefShadingMode::Skin, false),
        (HandRefShadingMode::Notan, false),
        (HandRefShadingMode::LineArt, false),
        (HandRefShadingMode::LineArt, true),
    ] {
        let shading = HandRefShading {
            mode,
            line_shade,
            transparent_bg: true,
            ..Default::default()
        };
        let img = render_handref(&scene.meshes, &cam, &light, &shading, None, (192, 192));
        assert_eq!(img[3], 0, "mode {mode:?} corner must be transparent");
        let non_empty = img.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(
            non_empty > 400,
            "mode {mode:?} (line_shade={line_shade}) rendered too few pixels: {non_empty}"
        );
    }

    // Verify mirrored Left hand renders front-facing (not backface-culled) & all 3 styles render
    for (style, side, boniness) in [
        (HandStyle::Realistic, HandSide::Left, 0.85),
        (HandStyle::Doll, HandSide::Right, 0.0),
        (HandStyle::Planar, HandSide::Left, 0.0),
    ] {
        let c = HandSceneConfig {
            mode: HandsMode::Single,
            single_side: side,
            style,
            boniness,
            ..Default::default()
        };
        let s = build_hand_meshes(&mut bodies, &c);
        let cam_s =
            hand_camera_preset("back-34", &s.primary_frame, s.framing_radius, 35.0, None)
                .expect("camera");
        let sh = HandRefShading {
            mode: HandRefShadingMode::Skin,
            transparent_bg: true,
            ..Default::default()
        };
        let img = render_handref(&s.meshes, &cam_s, &light, &sh, None, (160, 160));
        assert_eq!(img[3], 0);
        let opaque = img.chunks_exact(4).filter(|p| p[3] == 255).count();
        assert!(
            opaque > 800,
            "style={style:?} side={side:?} rendered too few opaque pixels: {opaque}"
        );
    }
}

#[test]
fn fabric_apparent_ridges_detect_cloth_fold() {
    // Build a double-sided cloth sheet with a realistic cloth fold along Y
    // (`w = 0.014` in scene space = 3.5 cm fold in body space at TORSO_SCALE = 0.4).
    let make_cloth_fold = |nx: usize, ny: usize, fold_half_w: f32, amp: f32| -> RenderMesh {
        let mut positions = Vec::with_capacity((nx + 1) * (ny + 1));
        let mut normals = Vec::with_capacity((nx + 1) * (ny + 1));
        let mut indices = Vec::with_capacity(nx * ny * 6);
        for iy in 0..=ny {
            let v = (iy as f32 / ny as f32 - 0.5) * 0.24;
            for ix in 0..=nx {
                let u = (ix as f32 / nx as f32 - 0.5) * 0.24;
                let z = amp * (-(u / fold_half_w).powi(2)).exp();
                let dz_du = z * (-2.0 * u / (fold_half_w * fold_half_w));
                let n = Vec3::new(-dz_du, 0.0, 1.0).normalize();
                positions.push([u, v, z]);
                normals.push([n.x, n.y, n.z]);
            }
        }
        for iy in 0..ny {
            for ix in 0..nx {
                let a = (iy * (nx + 1) + ix) as u32;
                let b = a + 1;
                let c = a + (nx + 1) as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        RenderMesh {
            positions,
            normals,
            colors: None,
            indices,
            part_id: FABRIC_PART_ID,
            material: MeshMaterialKind::Fabric,
            base_color: [0.85, 0.85, 0.88],
            double_sided: true,
            front_face_shadow_only: true,
            ..Default::default()
        }
    };

    let cam = HandRefCamera {
        eye: [0.0, 0.0, 0.45],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_deg: 35.0,
    };
    let light = HandRefLight::default();
    let shading = HandRefShading {
        mode: HandRefShadingMode::LineArt,
        line_shade: false,
        line_threshold_deg: 10.0,
        line_width: 1.5,
        transparent_bg: true,
        ..Default::default()
    };

    let cloth_fold = make_cloth_fold(64, 16, 0.014, 0.026);
    let img = render_handref(&[cloth_fold], &cam, &light, &shading, None, (160, 160));
    // Inspect the central interior band (away from outer sheet silhouette) for ridge ink pixels
    let mut center_ink = 0usize;
    for y in 48..112 {
        for x in 68..92 {
            if img[(y * 160 + x) * 4 + 3] > 80 {
                center_ink += 1;
            }
        }
    }
    assert!(
        center_ink >= 64,
        "apparent ridges must detect the central cloth fold peak (got {center_ink} bold ink pixels)"
    );

    // Broad low-curvature dome must NOT be painted black (`apparentRidges.ts:65`)
    let broad_dome = make_cloth_fold(64, 16, 0.09, 0.020);
    let dome_img = render_handref(&[broad_dome], &cam, &light, &shading, None, (160, 160));
    let mut dome_ink = 0usize;
    for y in 48..112 {
        for x in 68..92 {
            if dome_img[(y * 160 + x) * 4 + 3] > 20 {
                dome_ink += 1;
            }
        }
    }
    assert_eq!(
        dome_ink, 0,
        "broad uniform-curvature region must not produce false ridge lines"
    );
}
