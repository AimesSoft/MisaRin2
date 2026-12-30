//! 1:1 HandRef tailoring pattern drafting, Constrained Delaunay / ARAP / cotangent-harmonic meshing,
//! seam welding, shelf-packing layout, 3D trims (`CollarFit`, `FrontLap`, `BeltFit`, `Buttonholes`,
//! 4-hole beveled buttons & shanks), 1-step Loop-subdivided `ClothSurface` (with `FoldedSurface`,
//! body/board clearance, and Down-jacket `quilt_height` + `Headroom` + `pinch()`),
//! `4096 px` `SeamTexture` rasterizer, `RenderMesh` assembly, and cloth ray-picking.

pub mod charts;
pub mod collar_lap_holes;
pub mod cut;
pub mod draft_tops;
pub mod draft_trousers;
pub mod dressed;
pub mod garment_mesh;
pub mod panel_mesh;
pub mod placket_waist;
pub mod seam_texture;
pub mod shirt_pattern;
pub mod skirts;
pub mod specs;
pub mod surface;
pub mod trims_belt;

pub use charts::{
    ArmChart, LegChart, SleeveChart, TORSO_AXIS_Z, TORSO_TOP, TORSO_TOP_RADIUS, TorsoChart,
};
pub use collar_lap_holes::{BeltFit, Buttonholes, CollarFit, FrontLap, closest_point_on_triangle};
pub use cut::{
    CUT_GAP, Cut, CutHoles, CutOutline, CutRun, CutSheet, Mark, Quilting, SHEET_WIDTH, lay_out,
};
pub use dressed::{
    BELT_MESH_PART_ID, BUTTON_BEVEL, BUTTON_COLOR, BUTTON_LIFT, BUTTON_PART_ID, CLOTH_COLOR,
    COLLAR_LINE_PART_ID, ClothPickHit, ClothPickSnapshot, DEFAULT_COMPRESSION_COMPLIANCE,
    DEFAULT_SUBSTEP_DT, FABRIC_PART_ID, HORN_COLOR, LEATHER_COLOR, SEAM_BUMP_SCALE,
    SkinnedSolverAnchors, TailorLinearBlendSkin, TailoredRig, body_to_scene_point,
    scene_to_body_point,
};
pub use garment_mesh::{
    BACKSTOP_DEPTH, BUTTON_MASS, DraftedGarment, FOLD_STIFFNESS, FOLD_YIELD, Lap, NO_BACKSTOP,
    SEAM_STIFFNESS, TETHER, TailorGuards, TailorTopology, WeaveElement, build_drafted_garment,
    build_tailor_guards, build_tailor_topology, build_weave_elements, compute_vertex_inverse_mass,
};
pub use panel_mesh::{
    ButtonRow, Draft, DraftCurve, DraftLap, DraftMark, DraftOutlineSeg, DraftPanel, Fold, Measure,
    PanelMesh, Paper, PaperLine, Sewn, Triangulation, bind_point, flatten, place_pattern,
    sample_curve, sew, triangulate, triangulate_points,
};
pub use placket_waist::{
    BAND_STIFFNESS, BUTTON_RADIUS, BUTTON_THICKNESS, COLLAR_STIFFNESS, Fastener, PLACKET_GAP,
    SHANK_LENGTH, SHANK_RADIUS, SLOT_HALF, SLOT_RADIUS, WaistStop, assemble_placket,
    draft_waistband, waist_chart,
};
pub use seam_texture::{
    GROOVE_LAYERS, HOLE_SHADE_ALPHA, LAP_SHADE_LAYERS, RasterizedSeamTexture, SEAM_TEXTURE_WIDTH,
    STITCH_DASH_OFF, STITCH_DASH_ON, STITCH_OFFSET, STITCH_THREAD_ALPHA, STITCH_TROUGH_ALPHA,
    STITCH_WIDTH, build_seam_texture,
};
pub use skirts::{
    BuiltSkirt, Hang, OPENING, PLEAT_STACK, SKIRT_STRETCH, SkirtDrape, WaistRing,
    build_flared_skirt, build_pleated_skirt, smooth_skirt,
};
pub use specs::{
    BELT_FINISH, BeltSpec, ClosingStyle, DEFAULT_PLEATED_LENGTH_CM, FabricStretch, FlaredSpec,
    GarmentSpec, PLEATED_LENGTH_MAX_CM, PLEATED_LENGTH_MIN_CM, PleatedSpec, SHIRT_BUTTONS,
    ShirtBlock, TailorFabric, TopSpec, TrousersSpec, Weave, fabric_for, finish_for, garment_spec,
    pattern_angles, pattern_frames, resize_pleats, sized_garment, standing_angles, tuned_fabric,
};
pub use surface::{
    ClothSurface, DenseSpatialHash, FoldedSurface, Headroom, Subdivision, build_subdivision,
    normal_groups, normal_regions, refine_2d, refine_3d, refine_skin,
};
pub use trims_belt::{
    BELT_ROWS, BELT_STATIONS, BeltMesh, COLLAR_AROUND, COLLAR_LEAF, COLLAR_ROLL, COLLAR_ROW,
    GarmentPart, GarmentPartMaterial, SkinnedTrim, belt_seat, build_belt, build_collar,
    button_heights, nearest_vertex, place_buttons, seat_girth, skin_weights_for_positions,
};

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, VecDeque};

    use glam::Vec3;

    use crate::handref::garment::archive::FabricTuning;
    use crate::handref::garment::pattern::{FabricParams, GarmentBuildConfig};
    use crate::handref::garment::torso::{SupportMode, figure_for, torso_forward_kinematics};
    use crate::handref::types::{GarmentKind, HandRefCamera, ShirtFit, ShirtSleeve, UpperFigure};

    use super::*;

    #[test]
    fn pick_snapshot_matches_live_solver_after_frame_advance() {
        use crate::handref::garment::GarmentSession;
        use crate::handref::render::{DEFAULT_CAMERA_FILL, fit_camera_to_points};
        use crate::handref::types::MeshMaterialKind;

        let mut session = GarmentSession::new(GarmentBuildConfig::default());
        for kind in [GarmentKind::Shirt, GarmentKind::Pleated] {
            if session.config.kind != kind {
                session.set_garment_kind(kind);
            }
            let scene = session.build_render_meshes();
            let fabric_index = scene
                .iter()
                .position(|mesh| mesh.material == MeshMaterialKind::Fabric)
                .unwrap();
            let snapshot = session.rig().pick_snapshot();
            let cam = fit_camera_to_points(
                &HandRefCamera {
                    eye: [0.5, 0.15, 0.8],
                    target: [0.0; 3],
                    up: [0.0, 1.0, 0.0],
                    fov_deg: 35.0,
                },
                &session.framing_points(),
                1200.0 / 980.0,
                DEFAULT_CAMERA_FILL,
            );
            let expected = session
                .rig()
                .pick_cloth_screen(&cam, 1200, 980, 600.0, 490.0, &scene[..fabric_index])
                .expect("正面应命中布料");
            // 推进物理后仍需按当时显示的网格和折痕权重拾取。
            session.step_frames(2, 1.0 / 60.0);
            let drag = snapshot
                .pick(&cam, 1200, 980, 600.0, 490.0, &scene)
                .unwrap();
            assert!(
                drag.plane_origin
                    .distance(Vec3::from_array(expected.point_body))
                    < 1e-4
            );
            assert!(
                drag.goal
                    .distance(Vec3::from_array(expected.grip_origin_body))
                    < 1e-4
            );
            let mut delta: HashMap<u32, f32> = expected.solver_influences.into_iter().collect();
            for (vertex, weight) in drag.items {
                *delta.entry(vertex).or_default() -= weight;
            }
            assert!(delta.values().all(|d| d.abs() < 1e-3), "{kind:?} {delta:?}");
            assert!(snapshot.pick(&cam, 1200, 980, 5.0, 5.0, &scene).is_none());
        }
    }

    fn make_config(
        kind: GarmentKind,
        upper_figure: UpperFigure,
        shirt_fit: ShirtFit,
        shirt_sleeve: ShirtSleeve,
        pleated_length_cm: u32,
        unbuttoned: u8,
    ) -> GarmentBuildConfig {
        GarmentBuildConfig {
            kind,
            upper_figure,
            shirt_fit,
            shirt_sleeve,
            unbuttoned,
            pleated_length_cm,
            tuning: FabricTuning {
                stiffness: 1.0,
                sharpness: FabricParams::for_kind(kind).sharpness,
            },
        }
    }

    fn connected_components_count(vertex_count: usize, index: &[u32]) -> usize {
        let mut adj: Vec<Vec<u32>> = vec![Vec::new(); vertex_count];
        let mut used = vec![false; vertex_count];
        for tri in index.chunks_exact(3) {
            let a = tri[0] as usize;
            let b = tri[1] as usize;
            let c = tri[2] as usize;
            used[a] = true;
            used[b] = true;
            used[c] = true;
            adj[a].extend_from_slice(&[tri[1], tri[2]]);
            adj[b].extend_from_slice(&[tri[0], tri[2]]);
            adj[c].extend_from_slice(&[tri[0], tri[1]]);
        }
        let mut visited = vec![false; vertex_count];
        let mut comps = 0usize;
        let mut queue = VecDeque::new();
        for v in 0..vertex_count {
            if !used[v] || visited[v] {
                continue;
            }
            comps += 1;
            visited[v] = true;
            queue.push_back(v);
            while let Some(cur) = queue.pop_front() {
                for &nxt in &adj[cur] {
                    let ni = nxt as usize;
                    if !visited[ni] {
                        visited[ni] = true;
                        queue.push_back(ni);
                    }
                }
            }
        }
        comps
    }

    fn verify_tailored_rig_invariants(rig: &TailoredRig, label: &str) {
        // 1. Solver mesh vertices & triangles must be finite and non-degenerate.
        assert!(
            !rig.sewn_mesh.positions.is_empty() && !rig.sewn_mesh.index.is_empty(),
            "{label}: empty sewn_mesh"
        );
        for (vi, p) in rig.sewn_mesh.positions.iter().enumerate() {
            assert!(
                p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
                "{label}: non-finite sewn_mesh position at {vi}: {p:?}"
            );
        }
        for (ti, tri) in rig.sewn_mesh.index.chunks_exact(3).enumerate() {
            let ia = tri[0] as usize;
            let ib = tri[1] as usize;
            let ic = tri[2] as usize;
            assert!(
                ia < rig.sewn_mesh.positions.len()
                    && ib < rig.sewn_mesh.positions.len()
                    && ic < rig.sewn_mesh.positions.len(),
                "{label}: out-of-bounds 3D index in tri {ti}"
            );
            assert!(
                ia != ib && ib != ic && ia != ic,
                "{label}: duplicate vertex indices in 3D tri {ti}: {tri:?}"
            );
            let a = Vec3::from_array(rig.sewn_mesh.positions[ia]);
            let b = Vec3::from_array(rig.sewn_mesh.positions[ib]);
            let c = Vec3::from_array(rig.sewn_mesh.positions[ic]);
            let area2 = (b - a).cross(c - a).length();
            let p_name = rig
                .sewn_mesh
                .panel
                .get(ti)
                .and_then(|&pi| rig.sewn_mesh.panel_names.get(pi as usize))
                .map(|s| s.as_str())
                .unwrap_or("?");
            assert!(
                area2.is_finite() && area2 > 1e-9,
                "{label}: degenerate 3D triangle {ti} in panel `{p_name}` verts=({ia},{ib},{ic}) pts=({a:?}, {b:?}, {c:?}) (2*area = {area2})"
            );
        }

        // 2. 2D Cut triangles must be non-degenerate and packed within `sheet.size`
        // (`lay_out` wraps rows at `SHEET_WIDTH = 2.0 m` and sets `sheet.size[0]` to the actual packed row width).
        let [sheet_w, sheet_h] = rig.garment.sheet.size;
        assert!(
            sheet_w > 0.2 && sheet_w < 4.0 && sheet_h > 0.05,
            "{label}: unexpected sheet size {:?}",
            rig.garment.sheet.size
        );
        for (ti, tri) in rig.garment.cut.index.chunks_exact(3).enumerate() {
            let ua = rig.garment.cut.uv[tri[0] as usize];
            let ub = rig.garment.cut.uv[tri[1] as usize];
            let uc = rig.garment.cut.uv[tri[2] as usize];
            for uv in [ua, ub, uc] {
                assert!(
                    uv[0].is_finite()
                        && uv[1].is_finite()
                        && uv[0] >= -1e-4
                        && uv[0] <= sheet_w + 1e-3
                        && uv[1] >= -1e-4
                        && uv[1] <= sheet_h + 1e-3,
                    "{label}: cut UV {uv:?} outside sheet [0..{sheet_w}, 0..{sheet_h}]"
                );
            }
            let area2_uv =
                ((ub[0] - ua[0]) * (uc[1] - ua[1]) - (uc[0] - ua[0]) * (ub[1] - ua[1])).abs();
            assert!(
                area2_uv > 1e-11,
                "{label}: degenerate 2D cut triangle {ti} (2*area = {area2_uv})"
            );
        }

        // 3. Seam welding closure & single connected component (no underarm holes or floating legs!).
        assert!(
            rig.sewn_mesh.positions.len() < rig.sewn_mesh.cut.vertex.len(),
            "{label}: seams were not welded ({} 3D verts vs {} cut verts)",
            rig.sewn_mesh.positions.len(),
            rig.sewn_mesh.cut.vertex.len()
        );
        let comps = connected_components_count(rig.sewn_mesh.positions.len(), &rig.sewn_mesh.index);
        // Shirt, Coat, Down, Flared Skirt, and Trousers weld into 1 single connected 3D manifold shell;
        // Pleated Skirt (`skirts.ts:120-163`) consists of 1 closed pinned waistband ring + 1 closed 20-pleat
        // skirt cylinder whose `row == 0` is pinned `WAIST_GAP = 1.5 mm` below the waistband so the 3 stacked
        // pleat layers (`PLEAT_STACK = [5 mm, 14 mm]`) stay radially separated without self-intersection.
        let expected_comps = if rig.config.kind == GarmentKind::Pleated {
            2
        } else {
            1
        };
        assert_eq!(
            comps, expected_comps,
            "{label}: unexpected 3D connected component count (got {comps}, expected {expected_comps})"
        );

        // Count welded seam edges (shared 3D edge whose two adjacent triangles have distinct 2D cut vertices).
        let mut edge_cuts: HashMap<u64, (u32, u32, usize)> = HashMap::new();
        let mut welded_seam_edges = 0usize;
        for t in (0..rig.garment.index.len()).step_by(3) {
            for k in 0..3 {
                let i = t + k;
                let j = t + ((k + 1) % 3);
                let a = rig.garment.index[i];
                let b = rig.garment.index[j];
                let ca = rig.garment.cut.index[i];
                let cb = rig.garment.cut.index[j];
                let key = if a < b {
                    ((a as u64) << 32) | (b as u64)
                } else {
                    ((b as u64) << 32) | (a as u64)
                };
                if let Some(&(first_ca, first_cb, count)) = edge_cuts.get(&key) {
                    if first_ca != cb || first_cb != ca {
                        welded_seam_edges += 1;
                    }
                    edge_cuts.insert(key, (first_ca, first_cb, count + 1));
                } else {
                    edge_cuts.insert(key, (ca, cb, 1));
                }
            }
        }
        assert!(
            welded_seam_edges > 10,
            "{label}: expected welded seam edges > 10, got {welded_seam_edges}"
        );

        // 4. Loop subdivision invariants.
        assert_eq!(
            rig.surface.index().len(),
            rig.garment.index.len() * 4,
            "{label}: 1-step Loop subdivision must quadruple triangle count"
        );
        for (vi, p) in rig.surface.positions.iter().enumerate() {
            assert!(
                p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
                "{label}: non-finite subdivided surface position {vi}"
            );
        }
        for (ni, n) in rig.surface.normals.iter().enumerate() {
            let len = Vec3::from_array(*n).length();
            assert!(
                len.is_finite() && (len - 1.0).abs() < 1e-2,
                "{label}: invalid subdivided surface normal {ni}: {n:?} (len={len})"
            );
        }

        // 5. 4096-px SeamTexture invariants.
        let tex = &rig.seam_texture.texture;
        assert_eq!(
            tex.width, SEAM_TEXTURE_WIDTH,
            "{label}: seam texture width must be 4096"
        );
        assert!(
            tex.height > 100,
            "{label}: seam texture height too small: {}",
            tex.height
        );
        assert_eq!(
            tex.data[0], 255,
            "{label}: top-left origin pixel (0,0) must remain white (255) for UV-less buttons/shanks"
        );
        let min_px = tex.data.iter().copied().min().unwrap_or(255);
        let darkened_count = tex.data.iter().filter(|&&v| v < 250).count();
        assert!(
            min_px < 210 && darkened_count > 2_000,
            "{label}: seam texture lacks rasterized grooves/stitches (min={min_px}, darkened={darkened_count})"
        );

        // 6. Exported `RenderMesh` invariants.
        let meshes = rig.build_dressed_render_meshes();
        assert!(!meshes.is_empty(), "{label}: empty render meshes");
        let cloth_mesh = &meshes[0];
        assert_eq!(
            cloth_mesh.base_color, CLOTH_COLOR,
            "{label}: cloth base_color mismatch"
        );
        assert_eq!(cloth_mesh.part_id, FABRIC_PART_ID);
        assert!((cloth_mesh.seam_bump_scale - SEAM_BUMP_SCALE).abs() < 1e-6);
        assert!(cloth_mesh.seam_texture.is_some());
        assert_eq!(cloth_mesh.fabric_finish, Some(finish_for(rig.config.kind)));

        for (mi, m) in meshes.iter().enumerate() {
            assert!(!m.positions.is_empty() && !m.indices.is_empty());
            assert_eq!(m.positions.len(), m.normals.len());
            assert_eq!(m.indices.len() % 3, 0);
            for p in &m.positions {
                assert!(
                    p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
                    "{label}: mesh {mi} has non-finite position {p:?}"
                );
            }
            for n in &m.normals {
                let len = Vec3::from_array(*n).length();
                assert!(
                    len.is_finite() && len > 0.5,
                    "{label}: mesh {mi} has invalid normal {n:?}"
                );
            }
            if let Some(ref uvs) = m.uvs {
                assert_eq!(uvs.len(), m.positions.len());
                for uv in uvs {
                    assert!(
                        uv[0].is_finite()
                            && uv[1].is_finite()
                            && uv[0] >= -1e-3
                            && uv[0] <= 1.0 + 1e-3
                            && uv[1] >= -1e-3
                            && uv[1] <= 1.0 + 1e-3,
                        "{label}: mesh {mi} normalized UV out of range: {uv:?}"
                    );
                }
            }
            if let Some(ref cols) = m.colors {
                assert_eq!(cols.len(), m.positions.len());
                for c in cols {
                    assert!(c[0].is_finite() && c[1].is_finite() && c[2].is_finite());
                }
            }
            if let Some(ref pids) = m.part_ids {
                assert_eq!(pids.len(), m.positions.len());
                for &pid in pids {
                    assert!(
                        pid.is_finite() && pid >= 1.0 && pid <= 60.0,
                        "{label}: mesh {mi} invalid part_id {pid}"
                    );
                }
            }
            for &idx in &m.indices {
                assert!(
                    (idx as usize) < m.positions.len(),
                    "{label}: mesh {mi} index {idx} >= len {}",
                    m.positions.len()
                );
            }
        }

        // Cloth `part_ids` must all be >= 6.0 (fabric Apparent Ridges) and have >1 distinct structural/fold value.
        let cloth_pids = cloth_mesh.part_ids.as_ref().unwrap();
        assert!(
            cloth_pids.iter().all(|&p| p >= FABRIC_PART_ID as f32 - 0.5),
            "{label}: cloth part_ids must all be in fabric range"
        );
        let min_pid = cloth_pids.iter().copied().fold(f32::INFINITY, f32::min);
        let max_pid = cloth_pids.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_pid - min_pid >= 0.99,
            "{label}: expected distinct structural/crease part_ids for LineArt, got range [{min_pid}, {max_pid}]"
        );

        // 7. Legacy ClothPattern bridge invariants.
        let legacy = rig.to_legacy_cloth_pattern();
        assert_eq!(legacy.rest_positions.len(), rig.sewn_mesh.positions.len());
        assert!(!legacy.edges.is_empty() && !legacy.hinges.is_empty());
        assert_ne!(legacy.pattern_hash, 0);

        // 8. Ray-picking (`pick_cloth_ray`) must hit visible cloth and return solver weights summing to ~1.0.
        let sample_y = if rig.config.kind.is_upper() {
            1.18
        } else {
            0.82
        };
        let sample_x = if rig.config.kind == GarmentKind::Trousers {
            0.09
        } else {
            0.04
        };
        let hit = rig
            .pick_cloth_ray(Vec3::new(sample_x, sample_y, 1.2), Vec3::NEG_Z, &[])
            .or_else(|| rig.pick_cloth_ray(Vec3::new(0.0, sample_y, -1.2), Vec3::Z, &[]));
        let hit = hit.unwrap_or_else(|| panic!("{label}: ray pick missed cloth at y={sample_y}"));
        let bary_sum = hit.barycentric[0] + hit.barycentric[1] + hit.barycentric[2];
        assert!(
            (bary_sum - 1.0).abs() < 1e-4,
            "{label}: barycentric sum = {bary_sum}"
        );
        assert!(
            !hit.solver_influences.is_empty(),
            "{label}: empty solver_influences"
        );
        let mut weight_sum = 0.0f32;
        for &(sv, w) in &hit.solver_influences {
            assert!(
                (sv as usize) < rig.sewn_mesh.positions.len(),
                "{label}: solver influence vertex {sv} out of bounds"
            );
            weight_sum += w;
        }
        assert!(
            (weight_sum - 1.0).abs() < 1e-3,
            "{label}: solver influence weights must sum to 1.0, got {weight_sum}"
        );
    }

    #[test]
    fn shirt_all_figures_fits_sleeves_and_unbuttoning() {
        for &fig in &[UpperFigure::Male, UpperFigure::Female] {
            for &fit in &[ShirtFit::Slim, ShirtFit::Regular, ShirtFit::Loose] {
                for &sleeve in &[ShirtSleeve::Long, ShirtSleeve::Short] {
                    let label = format!("Shirt-{fig:?}-{fit:?}-{sleeve:?}");
                    let mut rig =
                        TailoredRig::new(make_config(GarmentKind::Shirt, fig, fit, sleeve, 46, 0));
                    assert_eq!(
                        rig.garment.fasteners.len(),
                        7,
                        "{label}: must have 7 fasteners"
                    );
                    assert_eq!(rig.garment.buttons.len(), 7, "{label}: must have 7 buttons");
                    assert!(
                        rig.collar_fit.is_some(),
                        "{label}: must have sewn CollarFit"
                    );
                    assert!(
                        rig.buttonholes.is_some(),
                        "{label}: must have stadium Buttonholes"
                    );
                    assert!(
                        !rig.topology.weave_elements.is_empty(),
                        "{label}: shirt must build anisotropic WeaveElements"
                    );

                    verify_tailored_rig_invariants(&rig, &label);

                    let meshes = rig.build_dressed_render_meshes();
                    assert_eq!(
                        meshes.len(),
                        2,
                        "{label}: expected [cloth+collar, buttons+shanks]"
                    );
                    assert_eq!(meshes[1].base_color, BUTTON_COLOR);
                    assert_eq!(meshes[1].part_id, BUTTON_PART_ID);

                    // Test unbuttoning top collar button (unpins front collar stand while keeping back neck pinned).
                    let pinned_closed = rig.effective_pinned.iter().filter(|&&p| p).count();
                    rig.set_unbuttoned(0b0000_0001);
                    let pinned_open_top = rig.effective_pinned.iter().filter(|&&p| p).count();
                    assert!(
                        pinned_open_top < pinned_closed && pinned_open_top > 0,
                        "{label}: top unbuttoning must release front stand while keeping back neck support ({pinned_open_top} vs {pinned_closed})"
                    );
                    rig.set_unbuttoned(0b0111_1111);
                    assert_eq!(rig.open_buttons.len(), 7);
                    let body = rig.create_body_shape();
                    let init_pos = rig.sewn_mesh.positions.clone();
                    let init_frames = rig.sewn_mesh.pattern_frames.clone();
                    let meshes_open =
                        rig.update_and_build_render_meshes(&init_pos, &body, &init_frames, &[]);
                    assert_eq!(meshes_open.len(), 2);
                }
            }
        }
    }

    #[test]
    fn coat_and_down_jacket_male_and_female() {
        for &fig in &[UpperFigure::Male, UpperFigure::Female] {
            // 1. Balmacaan Coat (FrontLap + BeltFit + 5 buttons + LBS Collar)
            let coat_label = format!("Coat-{fig:?}");
            let mut coat_rig = TailoredRig::new(make_config(
                GarmentKind::Coat,
                fig,
                ShirtFit::Regular,
                ShirtSleeve::Long,
                46,
                0,
            ));
            assert!(
                coat_rig.front_lap.is_some(),
                "{coat_label}: must have FrontLap"
            );
            assert!(
                coat_rig.belt_fit.is_some(),
                "{coat_label}: must have BeltFit"
            );
            assert!(
                coat_rig.garment.collar.is_some(),
                "{coat_label}: must have 3D collar"
            );
            // Coat `spec.buttons == 5` evenly spaced along center front, with the 1 middle button under the
            // waist belt filtered out by `buttonHeights` (`trims.ts:209, 216`: "被皮带遮住的一个不钉") -> 4 visible buttons.
            assert_eq!(
                coat_rig.garment.buttons.len(),
                4,
                "{coat_label}: 5-button grid minus 1 under-belt button must yield 4 visible buttons"
            );
            verify_tailored_rig_invariants(&coat_rig, &coat_label);

            let coat_meshes = coat_rig.build_dressed_render_meshes();
            assert_eq!(
                coat_meshes.len(),
                3,
                "{coat_label}: expected [cloth+collar, belt, buttons]"
            );
            let belt_mesh = &coat_meshes[1];
            assert_eq!(belt_mesh.fabric_finish, Some(BELT_FINISH));
            let belt_cols = belt_mesh.colors.as_ref().unwrap();
            assert!(
                belt_cols.contains(&CLOTH_COLOR),
                "{coat_label}: belt missing cloth loop color"
            );
            assert!(
                belt_cols.contains(&LEATHER_COLOR),
                "{coat_label}: belt missing leather color"
            );
            assert!(
                belt_cols.contains(&HORN_COLOR),
                "{coat_label}: belt missing horn buckle color"
            );

            // Pose Coat to standing angles to verify LBS collar & pull_solver_anchors.
            let figure_ref = coat_rig.sewn_mesh.figure;
            let stand_ang = standing_angles(figure_ref);
            let stand_frames =
                torso_forward_kinematics(figure_ref, &stand_ang, SupportMode::Disabled);
            let pos_copy = coat_rig.sewn_mesh.positions.clone();
            let pulled = coat_rig.pull_solver_anchors(&stand_frames, &pos_copy);
            assert_eq!(pulled.position.len(), pos_copy.len());
            let mut stand_body = coat_rig.create_body_shape();
            stand_body.set_pose(&stand_frames);
            let posed_meshes =
                coat_rig.update_and_build_render_meshes(&pos_copy, &stand_body, &stand_frames, &[]);
            assert_eq!(posed_meshes.len(), 3);

            // 2. Down Jacket (Yoke + Zip storm flap + Stand collar + Quilting puff & Headroom)
            let down_label = format!("Down-{fig:?}");
            let down_rig = TailoredRig::new(make_config(
                GarmentKind::Down,
                fig,
                ShirtFit::Regular,
                ShirtSleeve::Long,
                46,
                0,
            ));
            assert!(
                down_rig.garment.sheet.quilting.is_some(),
                "{down_label}: must have Quilting spec"
            );
            verify_tailored_rig_invariants(&down_rig, &down_label);
        }
    }

    #[test]
    fn pleated_lengths_flared_skirt_and_trousers() {
        // 1. Pleated skirt across 30 cm, 46 cm, and 85 cm: verify `resize_pleats` flare adjustment & 20 pleats.
        let spec_30 = match sized_garment(
            garment_spec(
                GarmentKind::Pleated,
                ShirtFit::Regular,
                UpperFigure::Female,
                ShirtSleeve::Long,
            ),
            Some(30),
        ) {
            GarmentSpec::Pleated(p) => p,
            _ => unreachable!(),
        };
        let spec_85 = match sized_garment(
            garment_spec(
                GarmentKind::Pleated,
                ShirtFit::Regular,
                UpperFigure::Female,
                ShirtSleeve::Long,
            ),
            Some(85),
        ) {
            GarmentSpec::Pleated(p) => p,
            _ => unreachable!(),
        };
        assert!(
            spec_30.flare > spec_85.flare,
            "shorter pleated skirt must widen flare angle to preserve hem circumference ({} vs {})",
            spec_30.flare,
            spec_85.flare
        );

        for &len_cm in &[30u32, 46, 85] {
            let label = format!("Pleated-{len_cm}cm");
            let mut rig = TailoredRig::new(make_config(
                GarmentKind::Pleated,
                UpperFigure::Female,
                ShirtFit::Regular,
                ShirtSleeve::Long,
                len_cm,
                0,
            ));
            assert!(
                rig.garment.folds.len() >= spec_30.pleats * 2,
                "{label}: expected >= 40 pressed pleat fold segments, got {}",
                rig.garment.folds.len()
            );
            assert!(
                rig.garment.skirt.is_some(),
                "{label}: must carry SkirtDrape"
            );
            verify_tailored_rig_invariants(&rig, &label);

            // Exercise `SkirtDrape` (`gather`, `lift`, `place`, `smooth_skirt`) & screen ray-picking.
            let fig = figure_for(
                crate::handref::garment::torso::BodyHalf::Lower,
                UpperFigure::Female,
            );
            let stand_ang = standing_angles(fig);
            let stand_frames = torso_forward_kinematics(fig, &stand_ang, SupportMode::Disabled);
            let mut test_pos = rig.sewn_mesh.positions.clone();
            let mut test_vel = vec![[0.0f32; 3]; test_pos.len()];
            let skirt_drape = rig.garment.skirt.as_ref().unwrap();
            skirt_drape.gather(&stand_frames, &mut test_pos);
            let lift_dur = skirt_drape.lift(
                &rig.garment.pattern_frames,
                &stand_frames,
                &test_pos,
                &rig.effective_pinned,
                &mut test_vel,
                1.2,
            );
            assert!(lift_dur.is_finite() && lift_dur >= 0.0);
            let mut stand_body = rig.create_body_shape();
            stand_body.set_pose(&stand_frames);
            skirt_drape.place(
                fig,
                &rig.garment.pattern_frames,
                &stand_body,
                &stand_frames,
                &mut test_pos,
                &rig.effective_pinned,
                rig.garment.cell,
            );
            rig.update(&test_pos, &stand_body, &stand_frames, &[]);

            let target_scene = body_to_scene_point(fig, [0.0, 0.88, 0.0]);
            let cam = HandRefCamera {
                eye: [target_scene[0], target_scene[1], 1.2],
                target: target_scene,
                up: [0.0, 1.0, 0.0],
                fov_deg: 35.0,
            };
            let screen_hit = rig.pick_cloth_screen(&cam, 800, 800, 400.0, 400.0, &[]);
            assert!(
                screen_hit.is_some(),
                "{label}: center screen ray should hit pleated skirt"
            );
        }

        // 2. Flared circle skirt
        let skirt_rig = TailoredRig::new(make_config(
            GarmentKind::Skirt,
            UpperFigure::Female,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            46,
            0,
        ));
        assert!(skirt_rig.garment.skirt.is_some());
        assert_eq!(skirt_rig.garment.buttons.len(), 1);
        verify_tailored_rig_invariants(&skirt_rig, "FlaredSkirt");

        // 3. Tailored Trousers (8 crease-split sub-panels + waistband + 7-loop BeltFit + warp_compression 12.5)
        let trousers_rig = TailoredRig::new(make_config(
            GarmentKind::Trousers,
            UpperFigure::Male,
            ShirtFit::Regular,
            ShirtSleeve::Long,
            46,
            0,
        ));
        assert!(
            trousers_rig.belt_fit.is_some(),
            "Trousers must have 7-loop BeltFit"
        );
        assert!(
            !trousers_rig.garment.folds.is_empty(),
            "Trousers must have pressed front/back creases"
        );
        assert_eq!(trousers_rig.fabric.warp_compression, Some(12.5));
        verify_tailored_rig_invariants(&trousers_rig, "Trousers");
        let trousers_meshes = trousers_rig.build_dressed_render_meshes();
        assert_eq!(trousers_meshes.len(), 2, "Trousers expected [cloth, belt]");
        let t_belt_cols = trousers_meshes[1].colors.as_ref().unwrap();
        assert!(
            t_belt_cols.contains(&CLOTH_COLOR)
                && t_belt_cols.contains(&LEATHER_COLOR)
                && t_belt_cols.contains(&HORN_COLOR)
        );
    }
}
