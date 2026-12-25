//! 1:1 port of `src/garment/pattern.ts`, `src/garment/clothTopology.ts`, and `guards` (`src/garment/ClothSimulation.ts`).
//!
//! Orchestrates all 6 garments from specification -> drafting -> seam-welded `sew()` -> `lay_out` shelf packing
//! -> `assemble_placket` / `build_collar` / `build_belt` -> skinning & tether `Hang` -> XPBD `TailorTopology`
//! (anisotropic woven / warp-compressed edges, pressed-crease & collar-shaped hinges, vertex inverse mass,
//! graph-colored independent constraint groups, and backstop/cuff `TailorGuards`).

use std::collections::HashMap;

use glam::{DVec3, Vec3};

use crate::handref::garment::archive::fnv1a_64_pattern_hash;
use crate::handref::garment::pattern::{
    BeltRing, ButtonClosure, ClothPattern as LegacyClothPattern, ConstraintGroup, EdgeConstraint,
    FabricParams, GarmentBuildConfig, HingeConstraint,
};
use crate::handref::garment::torso::{
    BodyHalf, BodyShape, Figure, TORSO_CHILD, TorsoFrames, compute_vertex_normals, figure_for,
};
use crate::handref::types::{GarmentKind, ShirtFit, ShirtSleeve, UpperFigure};

use super::cut::{Cut, CutSheet, LayoutPiece, lay_out};
use super::draft_tops::draft_garment;
use super::draft_trousers::draft_trousers;
use super::panel_mesh::{Fold, PanelMesh, Sewn, sew};
use super::placket_waist::{Fastener, SLOT_HALF, SLOT_RADIUS, assemble_placket, waist_chart};
use super::skirts::{Hang, OPENING, SkirtDrape, build_flared_skirt, build_pleated_skirt};
use super::specs::{
    BeltSpec, ClosingStyle, FabricStretch, GarmentSpec, TailorFabric, Weave, garment_spec,
    pattern_frames, sized_garment,
};
use super::trims_belt::{
    BELT_ROWS, BELT_STATIONS, BeltMesh, SkinnedTrim, belt_seat, build_belt, build_collar,
    button_heights, nearest_vertex, place_buttons, seat_girth,
};

/// Maximum distance (m) a fitted garment vertex may stray from its skinned body anchor (`pattern.ts:64`).
pub const TETHER: f32 = 0.12;

/// Skirt waist button angular offset from opening (`pattern.ts:96`).
const BUTTON_INSET: f64 = 0.1;

/// Backstop penetration allowance & non-backstopped limit (`ClothSimulation.ts:30-32`).
pub const BACKSTOP_DEPTH: f32 = 0.015;
pub const NO_BACKSTOP: f32 = 10.0;

///Topology stiffness & mass constants (`clothTopology.ts:10-17`, `ClothSolver.ts:19`).
pub const SEAM_STIFFNESS: f32 = 4.0;
pub const FOLD_STIFFNESS: f32 = 8.0;
pub const FOLD_YIELD: f32 = 20.0;
pub const BUTTON_MASS: f32 = 0.00016;
pub const NO_VERTEX: u32 = 0xffff_ffff;
pub const MESH_SHARE: f32 = 0.45;

/// Overlapping front panels descriptor (`Lap` in `FrontLap.ts:13-17`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lap {
    pub upper: usize,
    pub under: usize,
    pub width: f32,
}

/// Complete drafted & welded garment mesh in pattern pose (`GarmentMesh` in `pattern.ts:31-61`).
#[derive(Debug, Clone)]
pub struct DraftedGarment {
    pub kind: GarmentKind,
    pub spec: GarmentSpec,
    pub figure: &'static Figure,
    pub pattern_frames: TorsoFrames,
    pub skirt: Option<SkirtDrape>,
    /// Welded 3D cloth vertices in body space (meters).
    pub positions: Vec<[f32; 3]>,
    /// Welded 3D triangle vertex indices (`len % 3 == 0`).
    pub index: Vec<u32>,
    /// Unrolled 2D cut-pattern vertices & UVs (meters on `sheet`).
    pub cut: Cut,
    /// Per-cut-vertex horizontal belt gather factor.
    pub gather: Vec<f32>,
    /// Per-triangle interfacing bending/compression stiffness multiplier.
    pub stiffness: Vec<f32>,
    /// Per-triangle panel index into `sheet.outlines`.
    pub panel: Vec<u8>,
    /// Panel names corresponding to `0..panel_names.len()`.
    pub panel_names: Vec<String>,
    /// Pressed crease edges.
    pub folds: Vec<Fold>,
    /// Per-3D-vertex pinned flag.
    pub pinned: Vec<bool>,
    /// Per-3D-vertex cuff flag (slides towards elbow, blocked by wrist).
    pub cuff: Vec<bool>,
    /// Paired button/buttonhole fasteners (7 on Shirt).
    pub fasteners: Vec<Fastener>,
    /// Initially overlapping placket 3D vertices.
    pub overlap: Vec<u32>,
    /// Collar-stand top seam 3D vertex chain (used to sew `CollarFit`).
    pub stand_top: Vec<u32>,
    /// 3D thickened collar trim (`Some` on Shirt & Coat, `None` on Down & Bottoms).
    pub collar: Option<SkinnedTrim>,
    /// Cut-vertex indices where exterior buttons are placed (`cut.vertex[b]` is the 3D vertex).
    pub buttons: Vec<u32>,
    /// 3D belt mesh (`Some` on Coat & Trousers).
    pub belt: Option<BeltMesh>,
    /// Front lap panel indices (`Some` on Coat).
    pub lap: Option<Lap>,
    /// Packed 2D cut sheet (meters).
    pub sheet: CutSheet,
    /// Target mesh edge length (meters).
    pub cell: f32,
    /// 4-influence LBS joint indices & weights bound at `pattern_frames`.
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    /// Pattern-pose anchor positions, tether radius, and body SDF clearance.
    pub anchors: Vec<[f32; 3]>,
    pub leash: Vec<f32>,
    pub clearance: Vec<f32>,
}

struct JoinedPanels {
    positions: Vec<[f32; 3]>,
    index: Vec<u32>,
    cut: Cut,
    gather: Vec<f32>,
    panel: Vec<u8>,
    stiffness: Vec<f32>,
    folds: Vec<Fold>,
    pinned: Vec<bool>,
    cuff: Vec<bool>,
}

fn join_panels(sewn: &Sewn) -> JoinedPanels {
    let mut cut_vertex: Vec<u32> = Vec::new();
    let mut cut_index: Vec<u32> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut gather: Vec<f32> = Vec::new();
    let mut stiffness: Vec<f32> = Vec::new();
    let mut panel: Vec<u8> = Vec::new();

    for (i, mesh) in sewn.panels.iter().enumerate() {
        let base = cut_vertex.len() as u32;
        cut_vertex.extend_from_slice(&mesh.vertices);
        uv.extend_from_slice(&mesh.uv);
        gather.extend_from_slice(&mesh.gather);
        for &t in &mesh.triangles {
            cut_index.push(base + t);
        }
        for tri in mesh.triangles.chunks_exact(3) {
            panel.push(i as u8);
            let avg_stiff = (mesh.stiffness[tri[0] as usize]
                + mesh.stiffness[tri[1] as usize]
                + mesh.stiffness[tri[2] as usize])
                / 3.0;
            stiffness.push(avg_stiff);
        }
    }

    let positions: Vec<[f32; 3]> = sewn
        .points
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let index: Vec<u32> = cut_index.iter().map(|&c| cut_vertex[c as usize]).collect();
    let n = sewn.points.len();
    let pinned: Vec<bool> = (0..n).map(|v| sewn.pinned.contains(&(v as u32))).collect();
    let cuff: Vec<bool> = (0..n).map(|v| sewn.cuff.contains(&(v as u32))).collect();

    JoinedPanels {
        positions,
        index,
        cut: Cut {
            vertex: cut_vertex,
            index: cut_index,
            uv,
        },
        gather,
        panel,
        stiffness,
        folds: sewn.folds.clone(),
        pinned,
        cuff,
    }
}

fn fitted_hang(points: &[DVec3], body: &BodyShape, binding: &[u32]) -> Hang {
    let n = points.len();
    let mut joints = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    let mut anchors = Vec::with_capacity(n);
    let mut clearance = Vec::with_capacity(n);

    for (i, &p) in points.iter().enumerate() {
        let mask = binding.get(i).copied().unwrap_or(body.all_mask);
        let pf = Vec3::new(p.x as f32, p.y as f32, p.z as f32);
        let (js, ws) = body.skin_weights(pf, mask);
        joints.push(js);
        weights.push(ws);
        anchors.push(pf.to_array());
        clearance.push(body.distance(pf, mask));
    }

    Hang {
        joints,
        weights,
        anchors,
        leash: vec![TETHER; n],
        clearance,
    }
}

fn lay_out_with_trims(
    panels: &mut [PanelMesh],
    mut collar: Option<&mut SkinnedTrim>,
    mut belt: Option<&mut BeltMesh>,
    quilting: Option<super::cut::Quilting>,
) -> CutSheet {
    let mut pieces: Vec<LayoutPiece<'_>> = panels
        .iter_mut()
        .map(|p| LayoutPiece {
            uv: &mut p.uv,
            outline: &mut p.outline,
        })
        .collect();
    if let Some(ref mut c) = collar {
        pieces.push(LayoutPiece {
            uv: &mut c.uv,
            outline: &mut c.outline,
        });
    }
    if let Some(ref mut b) = belt {
        pieces.push(LayoutPiece {
            uv: &mut b.uv,
            outline: &mut b.outline,
        });
    }
    lay_out(&mut pieces, quilting)
}

/// 1:1 `buildGarment` (`pattern.ts:72-140`).
pub fn build_drafted_garment(
    kind: GarmentKind,
    fit: ShirtFit,
    upper_figure: UpperFigure,
    sleeve: ShirtSleeve,
    pleated_length_cm: Option<u32>,
) -> DraftedGarment {
    let spec = sized_garment(
        garment_spec(kind, fit, upper_figure, sleeve),
        pleated_length_cm,
    );
    let half = if spec.is_upper() {
        BodyHalf::Upper
    } else {
        BodyHalf::Lower
    };
    let figure = figure_for(half, upper_figure);
    let frames = pattern_frames(figure);
    let mut body = BodyShape::new(figure, 0.0);
    body.set_pose(&frames);

    match spec {
        GarmentSpec::Top(top) => {
            let draft = draft_garment(&top, &body, &frames);
            let panel_names: Vec<String> = draft.panels.iter().map(|p| p.name.clone()).collect();
            let mut sewn = sew(
                &draft.nodes,
                &draft.curves,
                &draft.panels,
                draft.paper.as_deref(),
                top.cell,
            );
            if top.collar.stand == 0.0 {
                for (name, ids) in &sewn.curves {
                    if name.starts_with("neck-") {
                        sewn.pinned.extend(ids.iter().copied());
                    }
                }
            }
            let mut collar = draft
                .shell
                .as_ref()
                .and_then(|sh| build_collar(&top, sh, &body, draft.collar_fold.as_deref()));
            let mut belt = top
                .belt
                .zip(draft.belt_seat.clone())
                .map(|(bs, seat)| build_belt(bs, seat, &body));

            let sheet = lay_out_with_trims(
                &mut sewn.panels,
                collar.as_mut(),
                belt.as_mut(),
                top.quilting,
            );
            let mut joined = join_panels(&sewn);

            let piece_of = |name: &str| -> usize {
                draft
                    .panels
                    .iter()
                    .position(|p| p.name == name)
                    .unwrap_or_else(|| panic!("missing panel `{name}`"))
            };

            let c_y = draft
                .nodes
                .iter()
                .find(|(n, _)| n == "C")
                .map(|(_, p)| p.y)
                .expect("missing neck center node C");
            let heights = button_heights(&top, c_y);
            let split = top.closing.style == ClosingStyle::Placket;
            let (fasteners, overlap) = if split {
                let l_idx = piece_of("placket-L");
                let r_idx = piece_of("placket-R");
                let left_clone = sewn.panels[l_idx].clone();
                let right_clone = sewn.panels[r_idx].clone();
                assemble_placket(
                    &top,
                    &heights,
                    &mut sewn.points,
                    &joined.index,
                    &left_clone,
                    &right_clone,
                )
            } else {
                (Vec::new(), Vec::new())
            };

            // Record lifted positions & trunk-masked skinning after placket separation.
            for (i, p) in sewn.points.iter().enumerate() {
                joined.positions[i] = [p.x as f32, p.y as f32, p.z as f32];
            }
            let mut binding = vec![body.all_mask; sewn.points.len()];
            for (i, dp) in draft.panels.iter().enumerate() {
                if dp.chart.is_torso() {
                    for &v in &sewn.panels[i].vertices {
                        binding[v as usize] = body.trunk_mask;
                    }
                }
            }
            let hang = fitted_hang(&sewn.points, &body, &binding);

            let button_cloth_verts: Vec<u32> = if split {
                fasteners.iter().map(|f| f.center).collect()
            } else {
                place_buttons(&heights, &joined.positions)
            };
            let buttons: Vec<u32> = button_cloth_verts
                .into_iter()
                .map(|v| {
                    joined
                        .cut
                        .vertex
                        .iter()
                        .position(|&cv| cv == v)
                        .expect("button vertex must exist in cut.vertex") as u32
                })
                .collect();

            let stand_top = if top.collar.stand > 0.0 {
                sewn.curves.get("stand-top").cloned().unwrap_or_default()
            } else {
                Vec::new()
            };
            let lap = draft.lap.map(|l| Lap {
                upper: piece_of(&l.upper),
                under: piece_of(&l.under),
                width: top.closing.width as f32,
            });

            DraftedGarment {
                kind,
                spec,
                figure,
                pattern_frames: frames,
                skirt: None,
                positions: joined.positions,
                index: joined.index,
                cut: joined.cut,
                gather: joined.gather,
                stiffness: joined.stiffness,
                panel: joined.panel,
                panel_names,
                folds: joined.folds,
                pinned: joined.pinned,
                cuff: joined.cuff,
                fasteners,
                overlap,
                stand_top,
                collar,
                buttons,
                belt,
                lap,
                sheet,
                cell: top.cell as f32,
                joints: hang.joints,
                weights: hang.weights,
                anchors: hang.anchors,
                leash: hang.leash,
                clearance: hang.clearance,
            }
        }
        GarmentSpec::Trousers(tr) => {
            let dt = draft_trousers(&tr, &body, &frames);
            let panel_names: Vec<String> = dt.panels.iter().map(|p| p.name.clone()).collect();
            let mut sewn = sew(&dt.nodes, &dt.curves, &dt.panels, None, tr.cell);
            let band_height = tr.waist.top - tr.waist.width * 0.5;
            let w_chart = waist_chart(&tr.waist, &body);
            let seat = belt_seat(band_height, tr.belt.width, w_chart.as_ref());
            let belt_spec = BeltSpec {
                height: band_height,
                girth: seat_girth(&seat),
                width: tr.belt.width,
                loops: tr.belt.loops,
            };
            let mut belt = Some(build_belt(belt_spec, seat, &body));
            let sheet = lay_out_with_trims(&mut sewn.panels, None, belt.as_mut(), tr.quilting);
            let joined = join_panels(&sewn);
            let binding = vec![body.all_mask; sewn.points.len()];
            let hang = fitted_hang(&sewn.points, &body, &binding);

            DraftedGarment {
                kind,
                spec,
                figure,
                pattern_frames: frames,
                skirt: None,
                positions: joined.positions,
                index: joined.index,
                cut: joined.cut,
                gather: joined.gather,
                stiffness: joined.stiffness,
                panel: joined.panel,
                panel_names,
                folds: joined.folds,
                pinned: joined.pinned,
                cuff: joined.cuff,
                fasteners: Vec::new(),
                overlap: Vec::new(),
                stand_top: Vec::new(),
                collar: None,
                buttons: Vec::new(),
                belt,
                lap: None,
                sheet,
                cell: tr.cell as f32,
                joints: hang.joints,
                weights: hang.weights,
                anchors: hang.anchors,
                leash: hang.leash,
                clearance: hang.clearance,
            }
        }
        GarmentSpec::Pleated(pl) => {
            let mut built = build_pleated_skirt(&pl, figure, &body);
            let panel_names = vec!["waistband".to_string(), "pleats".to_string()];
            let sheet = lay_out_with_trims(&mut built.sewn.panels, None, None, pl.quilting);
            let joined = join_panels(&built.sewn);
            let target = super::charts::Chart::point(
                waist_chart(&pl.waist, &body).as_ref(),
                OPENING + BUTTON_INSET,
                pl.waist.top - pl.waist.width * 0.5,
            );
            let btn_v = nearest_vertex(&joined.positions, target);
            let btn_cut = joined
                .cut
                .vertex
                .iter()
                .position(|&cv| cv == btn_v)
                .unwrap_or(0) as u32;

            DraftedGarment {
                kind,
                spec,
                figure,
                pattern_frames: frames,
                skirt: Some(built.skirt),
                positions: joined.positions,
                index: joined.index,
                cut: joined.cut,
                gather: joined.gather,
                stiffness: joined.stiffness,
                panel: joined.panel,
                panel_names,
                folds: joined.folds,
                pinned: joined.pinned,
                cuff: joined.cuff,
                fasteners: Vec::new(),
                overlap: Vec::new(),
                stand_top: Vec::new(),
                collar: None,
                buttons: vec![btn_cut],
                belt: None,
                lap: None,
                sheet,
                cell: pl.cell as f32,
                joints: built.hang.joints,
                weights: built.hang.weights,
                anchors: built.hang.anchors,
                leash: built.hang.leash,
                clearance: built.hang.clearance,
            }
        }
        GarmentSpec::Flared(fl) => {
            let mut built = build_flared_skirt(&fl, &body);
            let panel_names = vec![
                "waistband".to_string(),
                "skirt-0".to_string(),
                "skirt-1".to_string(),
            ];
            let sheet = lay_out_with_trims(&mut built.sewn.panels, None, None, fl.quilting);
            let joined = join_panels(&built.sewn);
            let target = super::charts::Chart::point(
                waist_chart(&fl.waist, &body).as_ref(),
                OPENING + BUTTON_INSET,
                fl.waist.top - fl.waist.width * 0.5,
            );
            let btn_v = nearest_vertex(&joined.positions, target);
            let btn_cut = joined
                .cut
                .vertex
                .iter()
                .position(|&cv| cv == btn_v)
                .unwrap_or(0) as u32;

            DraftedGarment {
                kind,
                spec,
                figure,
                pattern_frames: frames,
                skirt: Some(built.skirt),
                positions: joined.positions,
                index: joined.index,
                cut: joined.cut,
                gather: joined.gather,
                stiffness: joined.stiffness,
                panel: joined.panel,
                panel_names,
                folds: joined.folds,
                pinned: joined.pinned,
                cuff: joined.cuff,
                fasteners: Vec::new(),
                overlap: Vec::new(),
                stand_top: Vec::new(),
                collar: None,
                buttons: vec![btn_cut],
                belt: None,
                lap: None,
                sheet,
                cell: fl.cell as f32,
                joints: built.hang.joints,
                weights: built.hang.weights,
                anchors: built.hang.anchors,
                leash: built.hang.leash,
                clearance: built.hang.clearance,
            }
        }
    }
}

// ============================================================================
// 1:1 Backstop & Cuff Slide Guards (`ClothSimulation.ts:324-350`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct TailorGuards {
    /// Outward cloth normals in pattern pose (flipped for sewn collar leaf `>= bodice_vertex_count`).
    pub normals: Vec<[f32; 3]>,
    /// Maximum inward penetration depth along `-normals` (meters).
    pub depth: Vec<f32>,
    /// Forearm-to-elbow slide unit vector on cuff vertices (`[0, 0, 0]` elsewhere).
    pub slide: Vec<[f32; 3]>,
}

pub fn build_tailor_guards(
    sewn: &DraftedGarment,
    thickness: f32,
    bodice_vertex_count: usize,
) -> TailorGuards {
    let n = sewn.positions.len();
    let depth: Vec<f32> = sewn
        .clearance
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let offset = if sewn.cuff[i] {
                -thickness
            } else {
                BACKSTOP_DEPTH
            };
            (c.max(0.0) + offset).min(NO_BACKSTOP)
        })
        .collect();

    let mut slide = vec![[0.0f32; 3]; n];
    for i in 0..n {
        if !sewn.cuff[i] {
            continue;
        }
        let elbow = sewn.joints[i][0] as usize;
        let child = TORSO_CHILD[elbow];
        if child >= 0 {
            let dir = (sewn.pattern_frames.p[elbow] - sewn.pattern_frames.p[child as usize])
                .normalize_or_zero();
            slide[i] = dir.to_array();
        }
    }

    let mut normals = compute_vertex_normals(&sewn.positions, &sewn.index);
    for norm in normals.iter_mut().skip(bodice_vertex_count) {
        norm[0] = -norm[0];
        norm[1] = -norm[1];
        norm[2] = -norm[2];
    }

    TailorGuards {
        normals,
        depth,
        slide,
    }
}

// ============================================================================
// 1:1 XPBD Topology, Graph Coloring, Inverse Mass & Anisotropic Weave (`clothTopology.ts`)
// ============================================================================

/// Finite-element triangle descriptor for anisotropic woven fabrics (`weaveElements` in `clothTopology.ts:216-235`).
#[derive(Debug, Clone, Copy)]
pub struct WeaveElement {
    pub vertices: [u32; 3],
    pub du_dx: [f32; 3],
    pub dv_dx: [f32; 3],
    /// `[scale / weft, scale / warp, scale / shear, scale * compression_compliance / stiffness]`.
    pub compliance: [f32; 4],
}

/// Complete physical solver topology derived from a `DraftedGarment` (`clothTopology.ts`).
#[derive(Debug, Clone)]
pub struct TailorTopology {
    pub edges: Vec<EdgeConstraint>,
    pub edge_opposite: Vec<[u32; 2]>,
    pub edge_groups: Vec<ConstraintGroup>,
    pub hinges: Vec<HingeConstraint>,
    pub hinge_groups: Vec<ConstraintGroup>,
    pub weave_elements: Vec<WeaveElement>,
    pub weave_groups: Vec<ConstraintGroup>,
    pub inv_mass: Vec<f32>,
    pub self_distance: f32,
    pub pattern_hash: u64,
}

#[inline]
fn edge_key(a: u32, b: u32) -> u64 {
    let (lo, hi) = if a < b {
        (a as u64, b as u64)
    } else {
        (b as u64, a as u64)
    };
    (lo << 32) | hi
}

fn cut_triangle_area(cut: &Cut, t: usize) -> f32 {
    let a = cut.uv[cut.index[t] as usize];
    let b = cut.uv[cut.index[t + 1] as usize];
    let c = cut.uv[cut.index[t + 2] as usize];
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()
}

/// Signed dihedral angle matching `bend.wgsl` and `clothTopology.ts:194-200`.
pub fn fold_angle(positions: &[[f32; 3]], a: u32, b: u32, p: u32, r: u32) -> f32 {
    let pa = Vec3::from_array(positions[a as usize]);
    let pb = Vec3::from_array(positions[b as usize]);
    let pp = Vec3::from_array(positions[p as usize]);
    let pr = Vec3::from_array(positions[r as usize]);
    let edge = (pb - pa).normalize_or_zero();
    let first = edge.cross(pp - pa).normalize_or_zero();
    let second = (pr - pa).cross(edge).normalize_or_zero();
    second.cross(first).dot(edge).atan2(first.dot(second))
}

fn independent_groups(
    vertices: &[u32],
    arity: usize,
    pinned: &[bool],
) -> (Vec<usize>, Vec<ConstraintGroup>) {
    let n_verts = pinned.len();
    let mut used: Vec<u128> = vec![0u128; n_verts];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut idle: Vec<usize> = Vec::new();

    for (c, item) in vertices.chunks_exact(arity).enumerate() {
        let mut taken = 0u128;
        let mut has_free = false;
        for &v in item {
            let vi = v as usize;
            if vi < n_verts && !pinned[vi] {
                has_free = true;
                taken |= used[vi];
            }
        }
        if !has_free {
            idle.push(c);
            continue;
        }
        let group = (!taken).trailing_zeros() as usize;
        if group < 128 {
            for &v in item {
                let vi = v as usize;
                if vi < n_verts && !pinned[vi] {
                    used[vi] |= 1u128 << group;
                }
            }
            if members.len() <= group {
                members.resize_with(group + 1, Vec::new);
            }
            members[group].push(c);
        } else {
            // Overflow fallback into dedicated singleton/overflow group.
            members.push(vec![c]);
        }
    }

    let mut order = Vec::with_capacity(vertices.len() / arity);
    let mut groups = Vec::with_capacity(members.len());
    let mut start = 0usize;
    for list in members {
        if list.is_empty() {
            continue;
        }
        let count = list.len();
        groups.push(ConstraintGroup { start, count });
        start += count;
        order.extend(list);
    }
    order.extend(idle);
    (order, groups)
}

/// 1:1 `vertexInverseMass` (`clothTopology.ts:203-213`).
pub fn compute_vertex_inverse_mass(
    sewn: &DraftedGarment,
    pinned: &[bool],
    density: f32,
    collar_start: usize,
) -> Vec<f32> {
    let mut mass = vec![0.0f32; pinned.len()];
    for t in (0..sewn.index.len()).step_by(3) {
        let v0 = sewn.index[t];
        let v1 = sewn.index[t + 1];
        let v2 = sewn.index[t + 2];
        let layers = if v0.max(v1).max(v2) as usize >= collar_start {
            2.0
        } else {
            1.0
        };
        let share = (cut_triangle_area(&sewn.cut, t) * density * layers) / 3.0;
        mass[v0 as usize] += share;
        mass[v1 as usize] += share;
        mass[v2 as usize] += share;
    }
    for f in &sewn.fasteners {
        if (f.button as usize) < mass.len() {
            mass[f.button as usize] += BUTTON_MASS;
        }
    }
    mass.into_iter()
        .enumerate()
        .map(|(i, m)| {
            if pinned[i] || m <= 1e-12 {
                0.0
            } else {
                1.0 / m
            }
        })
        .collect()
}

/// 1:1 `weaveElements` (`clothTopology.ts:216-235`).
pub fn build_weave_elements(
    sewn: &DraftedGarment,
    pinned: &[bool],
    weave: Weave,
    step_dt: f32,
    compression_compliance: f32,
) -> (Vec<WeaveElement>, Vec<ConstraintGroup>) {
    let (order, groups) = independent_groups(&sewn.index, 3, pinned);
    let mut elements = Vec::with_capacity(order.len());
    for &face in &order {
        let t = face * 3;
        let ua = sewn.cut.uv[sewn.cut.index[t] as usize];
        let ub = sewn.cut.uv[sewn.cut.index[t + 1] as usize];
        let uc = sewn.cut.uv[sewn.cut.index[t + 2] as usize];
        let u1 = ub[0] - ua[0];
        let v1 = ub[1] - ua[1];
        let u2 = uc[0] - ua[0];
        let v2 = uc[1] - ua[1];
        let det = u1 * v2 - u2 * v1;
        let safe_det = if det.abs() < 1e-12 {
            1e-12_f32.copysign(det)
        } else {
            det
        };
        let scale = 2.0 / (safe_det.abs() * step_dt * step_dt);
        let stiff = sewn.stiffness[face].max(1e-6);
        elements.push(WeaveElement {
            vertices: [sewn.index[t], sewn.index[t + 1], sewn.index[t + 2]],
            du_dx: [(v1 - v2) / safe_det, v2 / safe_det, -v1 / safe_det],
            dv_dx: [(u2 - u1) / safe_det, -u2 / safe_det, u1 / safe_det],
            compliance: [
                scale / weave.weft,
                scale / weave.warp,
                scale / weave.shear,
                scale * compression_compliance / stiff,
            ],
        });
    }
    (elements, groups)
}

/// 1:1 `clothTopology` (`clothTopology.ts:82-154`) + `vertexInverseMass` + `weaveElements`.
pub fn build_tailor_topology(
    sewn: &DraftedGarment,
    pinned: &[bool],
    collar_start: usize,
    fabric: TailorFabric,
    substep_dt: f32,
    compression_compliance: f32,
) -> TailorTopology {
    struct FirstEdge {
        a: u32,
        b: u32,
        opposite: u32,
        cut_a: u32,
        triangle: usize,
        edge: usize,
    }

    let warp_compression = fabric.warp_compression_factor();
    let woven = fabric.is_woven();
    let mut first: HashMap<u64, FirstEdge> = HashMap::new();
    let mut raw_pairs: Vec<u32> = Vec::new();
    let mut raw_lengths: Vec<f32> = Vec::new();
    let mut raw_resistances: Vec<f32> = Vec::new();
    let mut raw_opposites: Vec<[u32; 2]> = Vec::new();
    let mut raw_hinge_verts: Vec<u32> = Vec::new();
    let mut raw_hinges: Vec<HingeConstraint> = Vec::new();

    let mut pressed: HashMap<u64, f32> = HashMap::with_capacity(sewn.folds.len());
    for f in &sewn.folds {
        pressed.insert(edge_key(f.a, f.b), f.angle);
    }

    for t in (0..sewn.index.len()).step_by(3) {
        for k in 0..3 {
            let i = t + k;
            let j = t + ((k + 1) % 3);
            let a = sewn.index[i];
            let b = sewn.index[j];
            let opposite = sewn.index[t + ((k + 2) % 3)];
            let cut_a = sewn.cut.index[i];
            let cut_b = sewn.cut.index[j];

            let uv_a = sewn.cut.uv[cut_a as usize];
            let uv_b = sewn.cut.uv[cut_b as usize];
            let g_avg = 0.5 * (sewn.gather[cut_a as usize] + sewn.gather[cut_b as usize]);
            let du = (uv_a[0] - uv_b[0]) * g_avg;
            let dv = uv_a[1] - uv_b[1];
            let length = du.hypot(dv).max(1e-7);

            let compression = if (warp_compression - 1.0).abs() < 1e-6 {
                1.0
            } else {
                1.0 + (warp_compression - 1.0) * (dv / length).powi(2)
            };
            let resistance = sewn.stiffness[t / 3] / compression;
            let e = edge_key(a, b);

            if let Some(seen) = first.get(&e) {
                let seam = seen.cut_a != cut_b;
                let rest = 0.5 * (raw_lengths[seen.edge] + length);
                raw_lengths[seen.edge] = rest;
                raw_opposites[seen.edge][1] = opposite;
                raw_resistances[seen.edge] = 0.5 * (raw_resistances[seen.edge] + resistance);

                let left = sewn.stiffness[seen.triangle / 3].max(1e-6);
                let right = sewn.stiffness[t / 3].max(1e-6);
                let area_l = cut_triangle_area(&sewn.cut, seen.triangle);
                let area_r = cut_triangle_area(&sewn.cut, t);
                let lined = if woven {
                    let denom = area_l / left + area_r / right;
                    if denom > 1e-12 {
                        (area_l + area_r) / denom
                    } else {
                        0.5 * (left + right)
                    }
                } else {
                    0.5 * (left + right)
                };

                let shaped =
                    seen.a.max(seen.b).max(seen.opposite).max(opposite) as usize >= collar_start;
                let fold = pressed.get(&e).copied();
                let sewn_seam =
                    seam && (!woven || (left - right).abs() < 1e-5) && !shaped && fold.is_none();
                let factor = lined
                    * if fold.is_some() {
                        FOLD_STIFFNESS
                    } else if sewn_seam {
                        SEAM_STIFFNESS
                    } else {
                        1.0
                    };
                let compliance_ratio =
                    (area_l + area_r) / (3.0 * (rest * rest).max(1e-12) * factor.max(1e-6));
                let yield_mult = lined * if fold.is_some() { FOLD_YIELD } else { 1.0 };
                let rest_angle = if shaped {
                    fold_angle(&sewn.positions, seen.a, seen.b, seen.opposite, opposite)
                } else {
                    -fold.unwrap_or(0.0)
                };

                raw_hinge_verts.extend_from_slice(&[seen.a, seen.b, seen.opposite, opposite]);
                raw_hinges.push(HingeConstraint {
                    e0: seen.a,
                    e1: seen.b,
                    w0: seen.opposite,
                    w1: opposite,
                    compliance_ratio,
                    yield_mult,
                    rest_angle,
                });
            } else {
                let edge_idx = raw_lengths.len();
                first.insert(
                    e,
                    FirstEdge {
                        a,
                        b,
                        opposite,
                        cut_a,
                        triangle: t,
                        edge: edge_idx,
                    },
                );
                raw_pairs.extend_from_slice(&[a, b]);
                raw_lengths.push(length);
                raw_resistances.push(resistance);
                raw_opposites.push([opposite, NO_VERTEX]);
            }
        }
    }

    let inv_mass = compute_vertex_inverse_mass(sewn, pinned, fabric.density, collar_start);
    let (edge_order, edge_groups) = independent_groups(&raw_pairs, 2, pinned);
    let (hinge_order, hinge_groups) = independent_groups(&raw_hinge_verts, 4, pinned);

    let mut edges = Vec::with_capacity(edge_order.len());
    let mut edge_opposite = Vec::with_capacity(edge_order.len());
    let mut sum_len = 0.0f32;
    for &e in &edge_order {
        let v0 = raw_pairs[e * 2];
        let v1 = raw_pairs[e * 2 + 1];
        let rest_len = raw_lengths[e];
        sum_len += rest_len;
        edges.push(EdgeConstraint {
            v0,
            v1,
            rest_len,
            inv_mass0: inv_mass[v0 as usize],
            inv_mass1: inv_mass[v1 as usize],
            stiffness: raw_resistances[e],
        });
        edge_opposite.push(raw_opposites[e]);
    }

    let hinges: Vec<HingeConstraint> = hinge_order.into_iter().map(|h| raw_hinges[h]).collect();
    let mean_edge = if edges.is_empty() {
        sewn.cell
    } else {
        sum_len / edges.len() as f32
    };
    let self_distance = (2.0 * fabric.thickness).min(MESH_SHARE * mean_edge);
    let pattern_hash = fnv1a_64_pattern_hash(
        sewn.kind,
        sewn.positions.len(),
        sewn.indices_slice(),
        edges.len(),
        hinges.len(),
        sewn.cut.vertex.len() as u64,
    );

    let (weave_elements, weave_groups) = match fabric.stretch {
        FabricStretch::Woven(w) => {
            build_weave_elements(sewn, pinned, w, substep_dt, compression_compliance)
        }
        FabricStretch::Compliance(_) => (Vec::new(), Vec::new()),
    };

    TailorTopology {
        edges,
        edge_opposite,
        edge_groups,
        hinges,
        hinge_groups,
        weave_elements,
        weave_groups,
        inv_mass,
        self_distance,
        pattern_hash,
    }
}

impl DraftedGarment {
    #[inline]
    pub fn indices_slice(&self) -> &[u32] {
        &self.index
    }
}

impl TailorTopology {
    /// Converts this 1:1 `DraftedGarment` + `TailorTopology` + `TailorGuards` into `pattern::ClothPattern`
    /// for seamless execution on `UnifiedClothSolver` (Metal / D3D11 / GL / Rayon CPU).
    pub fn to_legacy_cloth_pattern(
        &self,
        sewn: &DraftedGarment,
        guards: &TailorGuards,
        effective_pinned: &[bool],
        collar_start: usize,
        config: GarmentBuildConfig,
    ) -> LegacyClothPattern {
        // Average 2D cut UV per 3D vertex for legacy per-vertex UV slot (true unrolled cut UVs live on `sewn.cut`).
        let n = sewn.positions.len();
        let mut uv_acc = vec![[0.0f32; 2]; n];
        let mut uv_cnt = vec![0u32; n];
        for (ci, &vi) in sewn.cut.vertex.iter().enumerate() {
            let idx = vi as usize;
            if idx < n {
                uv_acc[idx][0] += sewn.cut.uv[ci][0];
                uv_acc[idx][1] += sewn.cut.uv[ci][1];
                uv_cnt[idx] += 1;
            }
        }
        for i in 0..n {
            let c = uv_cnt[i].max(1) as f32;
            uv_acc[i][0] /= c;
            uv_acc[i][1] /= c;
        }

        let all_closures: Vec<ButtonClosure> = sewn
            .fasteners
            .iter()
            .enumerate()
            .map(|(idx, f)| ButtonClosure {
                button_v: f.button,
                eye_v: f.center,
                left_v: f.minus,
                right_v: f.plus,
                down_v: f.below,
                up_v: f.above,
                slot_half: SLOT_HALF,
                slot_radius: SLOT_RADIUS,
                button_index: idx,
            })
            .collect();

        let button_vertices: Vec<usize> = sewn
            .buttons
            .iter()
            .map(|&cut_v| sewn.cut.vertex[cut_v as usize] as usize)
            .collect();

        let belt_ring = sewn.belt.as_ref().map(|b| {
            let mid = BELT_ROWS >> 1;
            let mut ring_vertices = Vec::with_capacity(BELT_STATIONS);
            for st in 0..BELT_STATIONS {
                let target = DVec3::from_array([
                    b.seat[st * BELT_ROWS + mid][0] as f64,
                    b.seat[st * BELT_ROWS + mid][1] as f64,
                    b.seat[st * BELT_ROWS + mid][2] as f64,
                ]);
                ring_vertices
                    .push(nearest_vertex(&sewn.positions[..collar_start], target) as usize);
            }
            BeltRing {
                ring_vertices,
                width: b.spec.width as f32,
                thickness: 0.0032,
                color: [
                    0x8a as f32 / 255.0,
                    0x70 as f32 / 255.0,
                    0x58 as f32 / 255.0,
                ],
            }
        });

        let quilting = sewn.sheet.quilting.map(|q| (q.spacing, q.puff));
        let half = if sewn.kind.is_upper() {
            BodyHalf::Upper
        } else {
            BodyHalf::Lower
        };

        LegacyClothPattern {
            config,
            half,
            fabric: FabricParams::tuned(config.kind, config.tuning),
            bind_frames: sewn.pattern_frames.clone(),
            rest_positions: sewn.positions.clone(),
            rest_normals: guards.normals.clone(),
            uv: uv_acc,
            indices: sewn.index.clone(),
            inv_mass: self.inv_mass.clone(),
            pinned: effective_pinned.to_vec(),
            skin_joints: sewn.joints.clone(),
            skin_weights: sewn.weights.clone(),
            leash: sewn.leash.clone(),
            backstop: guards.depth.clone(),
            cuff_slide: guards.slide.clone(),
            collar_start,
            edges: self.edges.clone(),
            edge_groups: self.edge_groups.clone(),
            hinges: self.hinges.clone(),
            hinge_groups: self.hinge_groups.clone(),
            all_closures,
            button_vertices,
            belt: belt_ring,
            quilting,
            self_distance: self.self_distance,
            pattern_hash: self.pattern_hash,
        }
    }
}
