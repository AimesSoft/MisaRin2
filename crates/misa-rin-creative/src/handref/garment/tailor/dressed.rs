//! 1:1 port of `src/garment/DressedForm.ts`, `src/garment/cloth.worker.ts` (`garmentOf` / `frameOf`),
//! `src/garment/ClothSimulation.ts` (`ClothSimulation` assembly, `pull`, `bindGrip`), and `src/torso/skinning.ts` (`LinearBlendSkin`).
//!
//! Assembles the complete `TailoredRig` for all 6 garments:
//! - Solver mesh (`sewn_mesh` with sewn `CollarFit` middle layer on Shirt), `TailorGuards`, `TailorTopology`,
//!   and `to_legacy_cloth_pattern()` bridge;
//! - Per-frame `ClothSurface` (1-step Loop subdivision + body/board clearance + `FoldedSurface` + Down `quilt_height`/`Headroom`),
//!   `CollarFit`, `FrontLap`, `Buttonholes`, `BeltFit`, and 4-bone LBS Coat collar;
//! - 3D 4-hole beveled buttons (`BUTTON_RADIUS = 0.0055, BUTTON_THICKNESS = 0.0022, BUTTON_LIFT = 0.0015`)
//!   + 12-sided button shanks (`SHANK_RADIUS = 0.0007`);
//! - `4096 px` `RasterizedSeamTexture` (`seam_bump_scale = 1.5`) + `FINISHES` / `BELT_FINISH` + per-vertex `part_ids`
//!   so collar edges, placket/lap edges, waistband edges, and pressed trouser creases / pleat folds render crisp ink lines in `LineArt`;
//! - Exact Möller–Trumbore ray-picking (`pick_cloth_ray` / `pick_cloth_screen`) with occluder testing and
//!   subdivision/collar weight mapping back to solver vertices.

use std::collections::{BTreeMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

use glam::{Mat4, Quat, Vec3};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation as SpadeTriangulation};

use crate::handref::garment::archive::FabricTuning;
use crate::handref::garment::pattern::{
    ClothDrag, ClothPattern as LegacyClothPattern, GarmentBuildConfig,
};
use crate::handref::garment::torso::{
    BodyShape, Figure, TORSO_SCALE, TorsoFrames, ViewportProjector, compute_vertex_normals,
};
use crate::handref::types::{HandRefCamera, MeshMaterialKind, RenderMesh, TORSO_JOINT_COUNT};

use super::charts::TORSO_AXIS_Z;
use super::collar_lap_holes::{BeltFit, Buttonholes, CollarFit, FrontLap};
use super::garment_mesh::{
    DraftedGarment, TailorGuards, TailorTopology, build_drafted_garment, build_tailor_guards,
    build_tailor_topology, compute_vertex_inverse_mass,
};
use super::placket_waist::{BUTTON_RADIUS, BUTTON_THICKNESS, SHANK_RADIUS};
use super::seam_texture::{RasterizedSeamTexture, build_seam_texture};
use super::specs::{BELT_FINISH, TailorFabric, finish_for, tuned_fabric};
use super::surface::{ClothSurface, SurfacePickWeights};
use super::trims_belt::GarmentPartMaterial;

/// Button hover offset along cloth normal (`DressedForm.ts:397`).
pub const BUTTON_LIFT: f32 = 0.0015;

/// Button outer/inner rim bevel thickness & size (`DressedForm.ts:405`).
pub const BUTTON_BEVEL: f32 = 0.00028;

/// Studio off-white cloth & collar albedo `#d9d4ca` (`DressedForm.ts:399`).
pub const CLOTH_COLOR: [f32; 3] = [
    0xd9 as f32 / 255.0,
    0xd4 as f32 / 255.0,
    0xca as f32 / 255.0,
];

/// Brown leather strap & keeper albedo `#8a7058` (`DressedForm.ts:400`).
pub const LEATHER_COLOR: [f32; 3] = [
    0x8a as f32 / 255.0,
    0x70 as f32 / 255.0,
    0x58 as f32 / 255.0,
];

/// Dark horn buckle & prong albedo `#4b3f36` (`DressedForm.ts:400`).
pub const HORN_COLOR: [f32; 3] = [
    0x4b as f32 / 255.0,
    0x3f as f32 / 255.0,
    0x36 as f32 / 255.0,
];

/// Mother-of-pearl / horn greyish-taupe button albedo `#c3bcb1` (`DressedForm.ts:401`).
pub const BUTTON_COLOR: [f32; 3] = [
    0xc3 as f32 / 255.0,
    0xbc as f32 / 255.0,
    0xb1 as f32 / 255.0,
];

/// Mesh-level & per-vertex line-art IDs (`clothProtocol.ts:BUTTON_ID = 5, FABRIC_ID = 6`).
pub const BELT_MESH_PART_ID: u8 = 4;
pub const BUTTON_PART_ID: u8 = 5;
pub const FABRIC_PART_ID: u8 = 6;
pub const COLLAR_LINE_PART_ID: f32 = 20.0;

/// UV-space normal perturbation strength for `SeamTexture` (`materials.ts:SEAM_BUMP = 1.5`).
pub const SEAM_BUMP_SCALE: f32 = 1.5;

/// Default XPBD substep duration used when precomputing woven element compliance (`1 / (60 * 8)` s).
pub const DEFAULT_SUBSTEP_DT: f32 = 1.0 / 480.0;

/// Default in-plane compression compliance (`COMPRESSION = 0.4 m/N` in `ClothSolver.ts:70`).
pub const DEFAULT_COMPRESSION_COMPLIANCE: f32 = 0.4;

/// Transforms a point from Body Space (meters) into Scene Space (`DressedForm.ts:52`).
#[inline]
pub fn body_to_scene_point(figure: &Figure, p: [f32; 3]) -> [f32; 3] {
    ((Vec3::from_array(p) - figure.center) * TORSO_SCALE).to_array()
}

/// Transforms a point from Scene Space back into Body Space (meters) (`DressedForm.ts:54`).
#[inline]
pub fn scene_to_body_point(figure: &Figure, p: [f32; 3]) -> [f32; 3] {
    (Vec3::from_array(p) / TORSO_SCALE + figure.center).to_array()
}

// ============================================================================
// 1:1 LinearBlendSkin (`src/torso/skinning.ts`)
// ============================================================================

/// 4-influence Linear Blend Skinning bound at a reference `TorsoFrames` (`pattern_frames`).
#[derive(Debug, Clone)]
pub struct TailorLinearBlendSkin {
    inverse: [Mat4; TORSO_JOINT_COUNT],
    matrices: [Mat4; TORSO_JOINT_COUNT],
    steps: [Mat4; TORSO_JOINT_COUNT],
}

impl TailorLinearBlendSkin {
    pub fn new(bind: &TorsoFrames) -> Self {
        let mut inverse = [Mat4::IDENTITY; TORSO_JOINT_COUNT];
        let mut matrices = [Mat4::IDENTITY; TORSO_JOINT_COUNT];
        for j in 0..TORSO_JOINT_COUNT {
            let m = Mat4::from_rotation_translation(bind.q[j], bind.p[j]);
            inverse[j] = m.inverse();
            matrices[j] = Mat4::IDENTITY;
        }
        Self {
            inverse,
            matrices,
            steps: [Mat4::IDENTITY; TORSO_JOINT_COUNT],
        }
    }

    pub fn set_pose(&mut self, frames: &TorsoFrames) {
        for j in 0..TORSO_JOINT_COUNT {
            let prev_inv = self.matrices[j].inverse();
            let cur = Mat4::from_rotation_translation(frames.q[j], frames.p[j]) * self.inverse[j];
            self.matrices[j] = cur;
            self.steps[j] = cur * prev_inv;
        }
    }

    #[inline]
    pub fn apply_point(&self, joints: [u16; 4], weights: [f32; 4], p: [f32; 3]) -> [f32; 3] {
        let pt = Vec3::from_array(p);
        let mut acc = Vec3::ZERO;
        for k in 0..4 {
            let w = weights[k];
            if w == 0.0 {
                continue;
            }
            let j = (joints[k] as usize).min(TORSO_JOINT_COUNT - 1);
            acc += self.matrices[j].transform_point3(pt) * w;
        }
        acc.to_array()
    }

    #[inline]
    pub fn apply_direction(&self, joints: [u16; 4], weights: [f32; 4], d: [f32; 3]) -> [f32; 3] {
        let dir = Vec3::from_array(d);
        let mut acc = Vec3::ZERO;
        for k in 0..4 {
            let w = weights[k];
            if w == 0.0 {
                continue;
            }
            let j = (joints[k] as usize).min(TORSO_JOINT_COUNT - 1);
            acc += self.matrices[j].transform_vector3(dir) * w;
        }
        acc.normalize_or_zero().to_array()
    }

    #[inline]
    pub fn carry_delta(&self, joints: [u16; 4], weights: [f32; 4], x: [f32; 3]) -> [f32; 3] {
        let pt = Vec3::from_array(x);
        let mut acc = Vec3::ZERO;
        for k in 0..4 {
            let w = weights[k];
            if w == 0.0 {
                continue;
            }
            let j = (joints[k] as usize).min(TORSO_JOINT_COUNT - 1);
            acc += self.steps[j].transform_point3(pt) * w;
        }
        (acc - pt).to_array()
    }
}

/// Skinned solver anchor targets for a pose transition (`ClothSimulation.pull`).
#[derive(Debug, Clone)]
pub struct SkinnedSolverAnchors {
    pub position: Vec<[f32; 3]>,
    pub carried: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    pub slide: Vec<[f32; 3]>,
}

// ============================================================================
// 1:1 3D 4-Hole Beveled Button & 12-Sided Shank Geometry (`DressedForm.ts:403-419`)
// ============================================================================

struct ButtonTemplateMesh {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    indices: Vec<u32>,
}

fn button_template() -> &'static ButtonTemplateMesh {
    static TEMPLATE: OnceLock<ButtonTemplateMesh> = OnceLock::new();
    TEMPLATE.get_or_init(build_4_hole_beveled_button_template)
}

/// Builds the 1:1 4-hole beveled button in local coordinates (axis along `+Y`, centered at `y = 0`).
fn build_4_hole_beveled_button_template() -> ButtonTemplateMesh {
    const N_OUTER: usize = 36;
    const N_HOLE: usize = 14;
    const BEVEL_STEPS: usize = 3;
    const HOLE_OFF: f32 = 0.0013;
    const HOLE_RADIUS: f32 = 0.00072;

    let bevel = BUTTON_BEVEL;
    let half_h = BUTTON_THICKNESS * 0.5;
    let r_cap = (BUTTON_RADIUS - bevel).max(0.002);
    let r_hole_cap = HOLE_RADIUS + bevel;
    let hole_centers: [[f32; 2]; 4] = [
        [-HOLE_OFF, -HOLE_OFF],
        [-HOLE_OFF, HOLE_OFF],
        [HOLE_OFF, -HOLE_OFF],
        [HOLE_OFF, HOLE_OFF],
    ];

    // 1. Triangulate 2D perforated cap disc in (x, z) plane with Constrained Delaunay Triangulation.
    let mut ring_pts_2d: Vec<[f32; 2]> = Vec::with_capacity(N_OUTER + 4 * N_HOLE);
    for i in 0..N_OUTER {
        let a = (i as f32 / N_OUTER as f32) * TAU;
        ring_pts_2d.push([r_cap * a.cos(), r_cap * a.sin()]);
    }
    for &[hx, hz] in &hole_centers {
        for i in 0..N_HOLE {
            let a = (i as f32 / N_HOLE as f32) * TAU;
            ring_pts_2d.push([hx + r_hole_cap * a.cos(), hz + r_hole_cap * a.sin()]);
        }
    }

    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::new();
    let mut handles = Vec::with_capacity(ring_pts_2d.len());
    for &[x, z] in &ring_pts_2d {
        handles.push(
            cdt.insert(Point2::new(x as f64, z as f64))
                .expect("valid button cap point"),
        );
    }
    for i in 0..N_OUTER {
        let j = (i + 1) % N_OUTER;
        let _ = cdt.add_constraint(handles[i], handles[j]);
    }
    for h in 0..4 {
        let base = N_OUTER + h * N_HOLE;
        for i in 0..N_HOLE {
            let j = (i + 1) % N_HOLE;
            let _ = cdt.add_constraint(handles[base + i], handles[base + j]);
        }
    }

    let mut handle_to_idx = std::collections::HashMap::with_capacity(handles.len());
    for (idx, &h) in handles.iter().enumerate() {
        handle_to_idx.insert(h, idx as u32);
    }

    let mut cap_tris: Vec<[u32; 3]> = Vec::new();
    for face in cdt.inner_faces() {
        let verts = face.vertices();
        let (Some(&ia), Some(&ib), Some(&ic)) = (
            handle_to_idx.get(&verts[0].fix()),
            handle_to_idx.get(&verts[1].fix()),
            handle_to_idx.get(&verts[2].fix()),
        ) else {
            continue;
        };
        let pa = ring_pts_2d[ia as usize];
        let pb = ring_pts_2d[ib as usize];
        let pc = ring_pts_2d[ic as usize];
        let cx = (pa[0] + pb[0] + pc[0]) / 3.0;
        let cz = (pa[1] + pb[1] + pc[1]) / 3.0;
        if cx * cx + cz * cz >= r_cap * r_cap {
            continue;
        }
        let inside_hole = hole_centers.iter().any(|&[hx, hz]| {
            let dx = cx - hx;
            let dz = cz - hz;
            dx * dx + dz * dz < r_hole_cap * r_hole_cap
        });
        if inside_hole {
            continue;
        }
        // Ensure CCW winding when viewed from +Y: cross((pb - pa), (pc - pa)) along +Y means
        // (bz - az)*(cx - ax) - (bx - ax)*(cz - az) > 0 in right-handed (X, Y, Z)!
        let cross_y = (pb[1] - pa[1]) * (pc[0] - pa[0]) - (pb[0] - pa[0]) * (pc[1] - pa[1]);
        if cross_y >= 0.0 {
            cap_tris.push([ia, ib, ic]);
        } else {
            cap_tris.push([ia, ic, ib]);
        }
    }

    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Top flat cap (+Y)
    let top_base = positions.len() as u32;
    for &[x, z] in &ring_pts_2d {
        positions.push(Vec3::new(x, half_h, z));
        normals.push(Vec3::Y);
    }
    for &[a, b, c] in &cap_tris {
        indices.extend_from_slice(&[top_base + a, top_base + b, top_base + c]);
    }

    // Bottom flat cap (-Y)
    let bot_base = positions.len() as u32;
    for &[x, z] in &ring_pts_2d {
        positions.push(Vec3::new(x, -half_h, z));
        normals.push(Vec3::NEG_Y);
    }
    for &[a, b, c] in &cap_tris {
        indices.extend_from_slice(&[bot_base + a, bot_base + c, bot_base + b]);
    }

    // Helper to sweep a closed profile `(radius, y, nr, ny)` around `(cx, cz)`.
    let mut add_lathe_wall = |cx: f32,
                              cz: f32,
                              seg_count: usize,
                              profile: &[(f32, f32, f32, f32)],
                              flip_winding: bool| {
        let rows = profile.len();
        let base = positions.len() as u32;
        for i in 0..seg_count {
            let a = (i as f32 / seg_count as f32) * TAU;
            let (sin_a, cos_a) = a.sin_cos();
            for &(r, y, nr, ny) in profile {
                positions.push(Vec3::new(cx + r * cos_a, y, cz + r * sin_a));
                normals.push(Vec3::new(nr * cos_a, ny, nr * sin_a).normalize_or(Vec3::Y));
            }
        }
        for i in 0..seg_count {
            let ni = (i + 1) % seg_count;
            for j in 0..(rows - 1) {
                let a = base + (i * rows + j) as u32;
                let b = base + (ni * rows + j) as u32;
                let c = a + 1;
                let d = b + 1;
                if flip_winding {
                    indices.extend_from_slice(&[a, b, d, a, d, c]);
                } else {
                    indices.extend_from_slice(&[a, d, b, a, c, d]);
                }
            }
        }
    };

    // 2. Outer beveled rim profile (from top cap edge down to bottom cap edge).
    let mut outer_profile: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(2 * (BEVEL_STEPS + 1));
    for s in 0..=BEVEL_STEPS {
        let theta = (s as f32 / BEVEL_STEPS as f32) * (PI * 0.5);
        let (sin_t, cos_t) = theta.sin_cos();
        outer_profile.push((
            r_cap + bevel * sin_t,
            (half_h - bevel) + bevel * cos_t,
            sin_t,
            cos_t,
        ));
    }
    for s in 0..=BEVEL_STEPS {
        let theta = (s as f32 / BEVEL_STEPS as f32) * (PI * 0.5);
        let (sin_t, cos_t) = theta.sin_cos();
        outer_profile.push((
            r_cap + bevel * cos_t,
            -(half_h - bevel) - bevel * sin_t,
            cos_t,
            -sin_t,
        ));
    }
    add_lathe_wall(0.0, 0.0, N_OUTER, &outer_profile, false);

    // 3. Four inner beveled through-hole barrels (normals point inward toward hole center).
    let mut hole_profile: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(2 * (BEVEL_STEPS + 1));
    for s in 0..=BEVEL_STEPS {
        let theta = (s as f32 / BEVEL_STEPS as f32) * (PI * 0.5);
        let (sin_t, cos_t) = theta.sin_cos();
        hole_profile.push((
            r_hole_cap - bevel * sin_t,
            (half_h - bevel) + bevel * cos_t,
            -sin_t,
            cos_t,
        ));
    }
    for s in 0..=BEVEL_STEPS {
        let theta = (s as f32 / BEVEL_STEPS as f32) * (PI * 0.5);
        let (sin_t, cos_t) = theta.sin_cos();
        hole_profile.push((
            r_hole_cap - bevel * cos_t,
            -(half_h - bevel) - bevel * sin_t,
            -cos_t,
            -sin_t,
        ));
    }
    for &[hx, hz] in &hole_centers {
        add_lathe_wall(hx, hz, N_HOLE, &hole_profile, true);
    }

    ButtonTemplateMesh {
        positions,
        normals,
        indices,
    }
}

#[inline]
fn rotation_from_y(axis: Vec3) -> Quat {
    let dir = axis.normalize_or(Vec3::Y);
    if dir.y < -0.999_9 {
        Quat::from_axis_angle(Vec3::X, PI)
    } else {
        Quat::from_rotation_arc(Vec3::Y, dir)
    }
}

fn append_button_instance(
    figure: &Figure,
    center_body: Vec3,
    normal_body: Vec3,
    out_positions: &mut Vec<[f32; 3]>,
    out_normals: &mut Vec<[f32; 3]>,
    out_indices: &mut Vec<u32>,
) {
    let tpl = button_template();
    let n = normal_body.normalize_or(Vec3::Z);
    let rot = rotation_from_y(n);
    let lifted = center_body + n * BUTTON_LIFT;
    let base = out_positions.len() as u32;

    for (&lp, &ln) in tpl.positions.iter().zip(tpl.normals.iter()) {
        let bp = lifted + rot * lp;
        let bn = (rot * ln).normalize_or(n);
        out_positions.push(body_to_scene_point(figure, bp.to_array()));
        out_normals.push(bn.to_array());
    }
    out_indices.extend(tpl.indices.iter().map(|&i| base + i));
}

fn append_shank_cylinder(
    figure: &Figure,
    base_body: Vec3,
    exit_body: Vec3,
    out_positions: &mut Vec<[f32; 3]>,
    out_normals: &mut Vec<[f32; 3]>,
    out_indices: &mut Vec<u32>,
) {
    const SEGMENTS: usize = 12;
    let axis = exit_body - base_body;
    let len = axis.length();
    if len <= 1e-5 {
        return;
    }
    let dir = axis / len;
    let rot = rotation_from_y(dir);
    let base = out_positions.len() as u32;

    for i in 0..SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * TAU;
        let (sin_a, cos_a) = a.sin_cos();
        let radial_local = Vec3::new(cos_a, 0.0, sin_a);
        let radial_world = (rot * radial_local).normalize_or(Vec3::X);
        let offset = radial_world * SHANK_RADIUS;
        out_positions.push(body_to_scene_point(figure, (base_body + offset).to_array()));
        out_normals.push(radial_world.to_array());
        out_positions.push(body_to_scene_point(figure, (exit_body + offset).to_array()));
        out_normals.push(radial_world.to_array());
    }

    for i in 0..SEGMENTS {
        let ni = (i + 1) % SEGMENTS;
        let b0 = base + (i * 2) as u32;
        let t0 = b0 + 1;
        let b1 = base + (ni * 2) as u32;
        let t1 = b1 + 1;
        out_indices.extend_from_slice(&[b0, t1, b1, b0, t0, t1]);
    }
}

// ============================================================================
// Ray-Picking Result (`pickCloth` + `bindGrip`)
// ============================================================================

/// Result of picking a cloth triangle on `TailoredRig` and mapping barycentric weights back to solver vertices.
#[derive(Debug, Clone)]
pub struct ClothPickHit {
    /// Hit point in Body Space (meters).
    pub point_body: [f32; 3],
    /// Hit point in Scene Space (`(point_body - figure.center) * TORSO_SCALE`).
    pub point_scene: [f32; 3],
    /// Interpolated cloth surface normal in Body Space.
    pub normal_body: [f32; 3],
    /// Ray hit distance in Body Space (meters).
    pub distance_body: f32,
    /// Triangle index in the unrolled display cloth mesh.
    pub triangle_index: usize,
    /// Display cloth vertex indices `[v0, v1, v2]`.
    pub display_vertices: [u32; 3],
    /// Barycentric weights `[w0, w1, w2]` summing to `1.0`.
    pub barycentric: [f32; 3],
    /// Weighted solver vertex influences `(solver_vertex_index, weight)` mapped through Loop subdivision / `CollarFit` (`ClothSimulation.bindGrip`).
    pub solver_influences: Vec<(u32, f32)>,
    /// Weighted solver-space grip origin (`sum_k w_k * solver_positions[v_k]`) in Body Space (`ClothSimulation.ts:154`).
    pub grip_origin_body: [f32; 3],
}

// ============================================================================
// Complete `TailoredRig` (`ClothSimulation` + `cloth.worker.ts` + `DressedForm`)
// ============================================================================

/// Full 1:1 tailored garment rig holding both the XPBD solver representation and the subdivided,
/// trim-fitted, `4096 px` seam-textured `RenderMesh` assembly.
#[derive(Debug, Clone)]
pub struct TailoredRig {
    pub config: GarmentBuildConfig,
    pub substep_dt: f32,
    pub fabric: TailorFabric,
    /// Original drafted garment mesh (bodice/sleeves/skirt/trousers before sewing `CollarFit` middle layer).
    pub garment: DraftedGarment,
    /// Solver mesh (equals `garment` plus sewn `CollarFit` middle grid on Shirt).
    pub sewn_mesh: DraftedGarment,
    /// First solver vertex index belonging to `CollarFit`'s sewn middle layer (`== garment.positions.len()`).
    pub collar_start: usize,
    /// Backstop depth, outward pattern-pose normals, and cuff slide directions.
    pub guards: TailorGuards,
    /// Effective per-solver-vertex pinned mask after applying `config.unbuttoned` neck release.
    pub effective_pinned: Vec<bool>,
    /// Set of solver button anchor vertices released by `config.unbuttoned`.
    pub open_buttons: HashSet<u32>,
    /// Complete XPBD solver topology (anisotropic woven / warp-compressed edges, pressed-crease & collar hinges, inverse mass).
    pub topology: TailorTopology,
    /// Body SDF crevice radius (`topology.self_distance * 0.5 + fabric.thickness`, `ClothSimulation.ts:107`).
    pub body_crevice: f32,
    /// 4-bone LBS helper bound at `sewn_mesh.pattern_frames` for solver anchor pulling.
    pub solver_skin: TailorLinearBlendSkin,

    /// 1-step Loop-subdivided cloth surface (`ClothSurface.ts`).
    pub surface: ClothSurface,
    /// Sewn & frame-deformed 3D Shirt collar (`CollarFit.ts`).
    pub collar_fit: Option<CollarFit>,
    /// Overlapping Coat front lap & quarter-circle rolled edge (`FrontLap.ts`).
    pub front_lap: Option<FrontLap>,
    /// Re-triangulated 20-vertex stadium buttonholes & shank exit tracker (`Buttonholes.ts`).
    pub buttonholes: Option<Buttonholes>,
    /// `128 × 5` surface-bound 3D leather belt, keeper, horn buckle, prong & cloth loops (`BeltFit.ts`).
    pub belt_fit: Option<BeltFit>,
    /// `4096 px` pressed seam groove, lap shadow, 5mm dashed topstitch & quilting texture (`SeamTexture.ts`).
    pub seam_texture: RasterizedSeamTexture,

    /// Maps unrolled display cloth vertices `0..source_map.len()` back to subdivided `ClothSurface` vertices (`ClothSimulation.source`).
    pub source_map: Vec<u32>,

    // Precomputed static display buffers & indices
    cloth_indices: Vec<u32>,
    pick_topology: OnceLock<Arc<PickTopology>>,
    /// Number of indices in `cloth_indices` that belong to solver-pickable cloth + `CollarFit`
    /// (excludes rigid LBS Coat collar triangles, which act as self-occluders in `pick_cloth`).
    pickable_index_len: usize,
    cloth_uvs_norm: Vec<[f32; 2]>,
    cloth_part_ids: Vec<f32>,
    belt_uvs_norm: Vec<[f32; 2]>,
    belt_colors: Vec<[f32; 3]>,
    belt_part_ids: Vec<f32>,
    shank_anchors: Vec<usize>,
    coat_collar_skin: Option<TailorLinearBlendSkin>,

    // Latest frame state in Body Space (meters)
    latest_solver_positions: Vec<[f32; 3]>,
    display_cloth_positions_body: Vec<[f32; 3]>,
    display_cloth_normals_body: Vec<[f32; 3]>,
}

impl TailoredRig {
    /// Builds a complete 1:1 `TailoredRig` for `config` using `DEFAULT_SUBSTEP_DT`.
    pub fn new(config: GarmentBuildConfig) -> Self {
        Self::with_substep_dt(config, DEFAULT_SUBSTEP_DT)
    }

    /// Builds a complete 1:1 `TailoredRig` for `config` with explicit XPBD `substep_dt` (seconds).
    pub fn with_substep_dt(config: GarmentBuildConfig, substep_dt: f32) -> Self {
        let pleated_opt = if config.kind == crate::handref::types::GarmentKind::Pleated {
            Some(config.pleated_length_cm)
        } else {
            None
        };
        let garment = build_drafted_garment(
            config.kind,
            config.shirt_fit,
            config.upper_figure,
            config.shirt_sleeve,
            pleated_opt,
        );
        let fabric = tuned_fabric(&garment.spec, config.tuning);
        let collar_start = garment.positions.len();

        let collar_fit = if !garment.fasteners.is_empty() {
            garment.collar.as_ref().map(|trim| {
                CollarFit::new(
                    trim.clone(),
                    &garment.stand_top,
                    &garment.positions,
                    garment.cell,
                )
            })
        } else {
            None
        };

        let mut pattern_body = BodyShape::new(garment.figure, 0.0);
        pattern_body.set_pose(&garment.pattern_frames);

        let sewn_mesh = if let Some(ref cf) = collar_fit {
            cf.sew(&garment, &pattern_body)
        } else {
            garment.clone()
        };

        let guards = build_tailor_guards(&sewn_mesh, fabric.thickness, collar_start);

        let (open_buttons, effective_pinned) =
            compute_unbuttoned_state(&sewn_mesh, config.unbuttoned);

        let topology = build_tailor_topology(
            &sewn_mesh,
            &effective_pinned,
            collar_start,
            fabric,
            substep_dt.max(1e-5),
            DEFAULT_COMPRESSION_COMPLIANCE,
        );

        let body_crevice = topology.self_distance * 0.5 + fabric.thickness;
        let mut sim_body = BodyShape::new(sewn_mesh.figure, body_crevice);
        sim_body.set_pose(&sewn_mesh.pattern_frames);

        let mut solver_skin = TailorLinearBlendSkin::new(&sewn_mesh.pattern_frames);
        solver_skin.set_pose(&sewn_mesh.pattern_frames);

        // Initialize Loop-subdivided surface at pattern pose BEFORE binding Buttonholes / BeltFit / FrontLap
        // (`ClothSimulation.ts:110-116`).
        let mut surface = ClothSurface::new(&garment, fabric.thickness);
        surface.update(
            &sewn_mesh.positions[..collar_start],
            &sim_body,
            &[],
            false,
            0.0,
        );

        let buttonholes = if !sewn_mesh.fasteners.is_empty() {
            Some(Buttonholes::new(&garment, &surface))
        } else {
            None
        };
        let belt_fit = sewn_mesh
            .belt
            .as_ref()
            .map(|b| BeltFit::new(b.clone(), &surface));
        let front_lap = sewn_mesh
            .lap
            .map(|lap| FrontLap::new(lap, &garment, &surface));

        let seam_texture = build_seam_texture(&garment.sheet);

        let mut source_map = surface.cut.vertex.clone();
        if let Some(ref lap) = front_lap {
            source_map.extend_from_slice(&lap.source);
        } else if let Some(ref holes) = buttonholes {
            source_map.extend_from_slice(&holes.source);
        }

        // Assemble static unrolled cloth + collar index, normalized UVs, and LineArt `part_ids`.
        let base_cut_len = surface.cut.vertex.len();
        let mut cloth_indices: Vec<u32> = if let Some(ref holes) = buttonholes {
            holes.index.clone()
        } else {
            surface.cut.index.clone()
        };
        if let Some(ref lap) = front_lap {
            let base_u32 = base_cut_len as u32;
            cloth_indices.extend(lap.index.iter().map(|&v| base_u32 + v));
        }

        let mut cloth_uvs_meters: Vec<[f32; 2]> = surface.cut.uv.clone();
        if let Some(ref lap) = front_lap {
            cloth_uvs_meters.extend_from_slice(&lap.uv);
        } else if let Some(ref holes) = buttonholes {
            cloth_uvs_meters.extend_from_slice(&holes.uv);
        }

        // Shirt `CollarFit` is sewn into solver vertices and pickable (`cloth.worker.ts:62`).
        if let Some(ref cf) = collar_fit {
            let collar_v_base = source_map.len() as u32;
            cloth_indices.extend(cf.trim.index.iter().map(|&v| collar_v_base + v));
            cloth_uvs_meters.extend_from_slice(&cf.trim.uv);
        }
        let pickable_index_len = cloth_indices.len();

        // Coat rigid LBS collar (`collar_fit.is_none() && garment.collar.is_some()`):
        // appended after `pickable_index_len` so it renders seamlessly with `CLOTH_COLOR` + `seam_texture`
        // and self-occludes `pick_cloth` hits (`DressedForm.ts:164, 203`).
        let coat_collar_skin = if collar_fit.is_none() && garment.collar.is_some() {
            let trim = garment.collar.as_ref().unwrap();
            let collar_v_base = cloth_uvs_meters.len() as u32;
            cloth_indices.extend(trim.index.iter().map(|&v| collar_v_base + v));
            cloth_uvs_meters.extend_from_slice(&trim.uv);
            let mut skin = TailorLinearBlendSkin::new(&garment.pattern_frames);
            skin.set_pose(&garment.pattern_frames);
            Some(skin)
        } else {
            None
        };

        let cloth_uvs_norm: Vec<[f32; 2]> = cloth_uvs_meters
            .iter()
            .map(|&uv| seam_texture.normalize_uv(uv))
            .collect();

        let cloth_part_ids = build_cloth_line_part_ids(
            &garment,
            &surface,
            front_lap.as_ref(),
            buttonholes.as_ref(),
            collar_fit.as_ref(),
            cloth_uvs_norm.len(),
        );

        let (belt_uvs_norm, belt_colors, belt_part_ids) = if let Some(ref bf) = belt_fit {
            build_belt_static_attributes(&bf.mesh, &seam_texture)
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

        let shank_anchors: Vec<usize> = garment
            .fasteners
            .iter()
            .map(|f| {
                surface
                    .cut
                    .vertex
                    .iter()
                    .position(|&cv| cv == f.button)
                    .expect("fastener button vertex must exist in surface.cut.vertex")
            })
            .collect();

        let total_display_verts = cloth_uvs_norm.len();
        let init_solver_pos = sewn_mesh.positions.clone();
        let init_frames = sewn_mesh.pattern_frames.clone();

        let mut rig = Self {
            config,
            substep_dt: substep_dt.max(1e-5),
            fabric,
            garment,
            sewn_mesh,
            collar_start,
            guards,
            effective_pinned,
            open_buttons,
            topology,
            body_crevice,
            solver_skin,
            surface,
            collar_fit,
            front_lap,
            buttonholes,
            belt_fit,
            seam_texture,
            source_map,
            cloth_indices,
            pick_topology: OnceLock::new(),
            pickable_index_len,
            cloth_uvs_norm,
            cloth_part_ids,
            belt_uvs_norm,
            belt_colors,
            belt_part_ids,
            shank_anchors,
            coat_collar_skin,
            latest_solver_positions: init_solver_pos.clone(),
            display_cloth_positions_body: vec![[0.0; 3]; total_display_verts],
            display_cloth_normals_body: vec![[0.0, 0.0, 1.0]; total_display_verts],
        };
        rig.update(&init_solver_pos, &sim_body, &init_frames, &[]);
        rig
    }

    /// Creates a `BodyShape` configured with the exact `body_crevice` (`self_distance / 2 + thickness`) for this garment.
    #[inline]
    pub fn create_body_shape(&self) -> BodyShape {
        BodyShape::new(self.sewn_mesh.figure, self.body_crevice)
    }

    /// Updates the unbuttoned bitmask (`bit 0` = top collar button) without redrafting the pattern (`ClothSimulation.ts:97-103`).
    pub fn set_unbuttoned(&mut self, mask: u8) {
        if self.config.unbuttoned == mask {
            return;
        }
        self.config.unbuttoned = mask;
        let (open, pinned) = compute_unbuttoned_state(&self.sewn_mesh, mask);
        self.open_buttons = open;
        self.effective_pinned = pinned;
        self.topology.inv_mass = compute_vertex_inverse_mass(
            &self.sewn_mesh,
            &self.effective_pinned,
            self.fabric.density,
            self.collar_start,
        );
        for edge in &mut self.topology.edges {
            edge.inv_mass0 = self.topology.inv_mass[edge.v0 as usize];
            edge.inv_mass1 = self.topology.inv_mass[edge.v1 as usize];
        }
    }

    /// Updates user fabric tuning (`stiffness`, `sharpness`) without redrafting the pattern.
    pub fn set_tuning(&mut self, tuning: FabricTuning) {
        self.config.tuning = tuning;
        self.fabric = tuned_fabric(&self.garment.spec, tuning);
    }

    /// Exports a `LegacyClothPattern` compatible with `UnifiedClothSolver`.
    pub fn to_legacy_cloth_pattern(&self) -> LegacyClothPattern {
        self.topology.to_legacy_cloth_pattern(
            &self.sewn_mesh,
            &self.guards,
            &self.effective_pinned,
            self.collar_start,
            self.config,
        )
    }

    /// Skins pattern-pose anchors, carries current solver positions from the previous pose, and rotates
    /// backstop normals & cuff slide vectors to `frames` (`ClothSimulation.ts:123-133`).
    pub fn pull_solver_anchors(
        &mut self,
        frames: &TorsoFrames,
        solver_positions: &[[f32; 3]],
    ) -> SkinnedSolverAnchors {
        self.solver_skin.set_pose(frames);
        let n = self.sewn_mesh.anchors.len();
        let mut position = Vec::with_capacity(n);
        let mut carried = Vec::with_capacity(n);
        let mut normal = Vec::with_capacity(n);
        let mut slide = Vec::with_capacity(n);

        for i in 0..n {
            let js = self.sewn_mesh.joints[i];
            let ws = self.sewn_mesh.weights[i];
            position.push(
                self.solver_skin
                    .apply_point(js, ws, self.sewn_mesh.anchors[i]),
            );
            let cur_x = solver_positions
                .get(i)
                .copied()
                .unwrap_or(self.sewn_mesh.positions[i]);
            carried.push(self.solver_skin.carry_delta(js, ws, cur_x));
            normal.push(
                self.solver_skin
                    .apply_direction(js, ws, self.guards.normals[i]),
            );
            let sl = self.guards.slide[i];
            if sl[0] == 0.0 && sl[1] == 0.0 && sl[2] == 0.0 {
                slide.push([0.0; 3]);
            } else {
                slide.push(self.solver_skin.apply_direction(js, ws, sl));
            }
        }

        SkinnedSolverAnchors {
            position,
            carried,
            normal,
            slide,
        }
    }

    /// Updates `ClothSurface`, `CollarFit`, `FrontLap`, `Buttonholes`, `BeltFit`, and Coat LBS collar
    /// from the latest solver vertex positions (`solver_positions.len() >= collar_start`).
    pub fn update(
        &mut self,
        solver_positions: &[[f32; 3]],
        body: &BodyShape,
        frames: &TorsoFrames,
        touched: &[u32],
    ) {
        assert!(
            solver_positions.len() >= self.collar_start,
            "solver_positions length ({}) must be >= collar_start ({})",
            solver_positions.len(),
            self.collar_start
        );

        self.latest_solver_positions.clear();
        self.latest_solver_positions
            .extend_from_slice(solver_positions);

        let bodice = &solver_positions[..self.collar_start];
        self.surface
            .update(bodice, body, touched, frames.board, frames.stool);

        if let Some(ref mut cf) = self.collar_fit {
            cf.update(solver_positions);
        }
        if let Some(ref mut lap) = self.front_lap {
            lap.update(&self.surface);
        }
        if let Some(ref mut holes) = self.buttonholes {
            holes.update(&self.surface, &self.open_buttons);
        }
        if let Some(ref mut bf) = self.belt_fit {
            bf.update(&self.surface.positions);
        }

        // Gather unrolled display cloth positions & normals in Body Space (`cloth.worker.ts:32-39`).
        let base_cut_len = self.surface.cut.vertex.len();
        for i in 0..base_cut_len {
            let cv = self.surface.cut.vertex[i] as usize;
            let nv = self.surface.normal_of[i] as usize;
            self.display_cloth_positions_body[i] = self.surface.positions[cv];
            self.display_cloth_normals_body[i] = self.surface.normals[nv];
        }
        let mut cursor = base_cut_len;
        if let Some(ref lap) = self.front_lap {
            let len = lap.positions.len();
            self.display_cloth_positions_body[cursor..cursor + len].copy_from_slice(&lap.positions);
            self.display_cloth_normals_body[cursor..cursor + len].copy_from_slice(&lap.normals);
            cursor += len;
        } else if let Some(ref holes) = self.buttonholes {
            let len = holes.positions.len();
            self.display_cloth_positions_body[cursor..cursor + len]
                .copy_from_slice(&holes.positions);
            self.display_cloth_normals_body[cursor..cursor + len].copy_from_slice(&holes.normals);
            cursor += len;
        }

        if let Some(ref cf) = self.collar_fit {
            let len = cf.positions.len();
            self.display_cloth_positions_body[cursor..cursor + len].copy_from_slice(&cf.positions);
            self.display_cloth_normals_body[cursor..cursor + len].copy_from_slice(&cf.normals);
        } else if let (Some(skin), Some(trim)) =
            (self.coat_collar_skin.as_mut(), self.garment.collar.as_ref())
        {
            skin.set_pose(frames);
            let len = trim.positions.len();
            for i in 0..len {
                self.display_cloth_positions_body[cursor + i] =
                    skin.apply_point(trim.joints[i], trim.weights[i], trim.positions[i]);
            }
            let posed_normals = compute_vertex_normals(
                &self.display_cloth_positions_body[cursor..cursor + len],
                &trim.index,
            );
            self.display_cloth_normals_body[cursor..cursor + len].copy_from_slice(&posed_normals);
        }

        if let Some(ref holes) = self.buttonholes {
            holes.place_buttons(
                &mut self.display_cloth_positions_body,
                &mut self.display_cloth_normals_body,
            );
        }
        if let Some(ref lap) = self.front_lap {
            lap.raise(
                &mut self.display_cloth_positions_body,
                &self.display_cloth_normals_body,
                base_cut_len,
            );
        }
    }

    /// Exports the current frame's `RenderMesh` list in Scene Space (`DressedForm.ts`):
    /// 1. Cloth (+ Collar) `RenderMesh` (`CLOTH_COLOR = #d9d4ca`, `seam_texture`, `seam_bump_scale = 1.5`, `FINISHES[kind]`, `part_ids`);
    /// 2. Belt `RenderMesh` (`#d9d4ca` loops / `#8a7058` leather / `#4b3f36` horn, `BELT_FINISH`, `seam_texture`);
    /// 3. 3D 4-hole beveled Buttons & Shanks `RenderMesh` (`BUTTON_COLOR = #c3bcb1`, `part_id = 5`).
    pub fn build_dressed_render_meshes(&self) -> Vec<RenderMesh> {
        let figure = self.garment.figure;
        let finish = finish_for(self.config.kind);
        let mut out = Vec::with_capacity(3);

        // 1. Cloth + Collar mesh
        let cloth_positions_scene: Vec<[f32; 3]> = self
            .display_cloth_positions_body
            .iter()
            .map(|&p| body_to_scene_point(figure, p))
            .collect();

        out.push(RenderMesh {
            positions: cloth_positions_scene,
            normals: self.display_cloth_normals_body.clone(),
            colors: None,
            uvs: Some(self.cloth_uvs_norm.clone()),
            part_ids: Some(self.cloth_part_ids.clone()),
            indices: self.cloth_indices.clone(),
            part_id: FABRIC_PART_ID,
            material: MeshMaterialKind::Fabric,
            base_color: CLOTH_COLOR,
            seam_texture: Some(self.seam_texture.texture.clone()),
            seam_bump_scale: SEAM_BUMP_SCALE,
            fabric_finish: Some(finish),
            double_sided: true,
            front_face_shadow_only: true,
        });

        // 2. Fitted 3D Belt mesh (Coat & Trousers)
        if let Some(ref bf) = self.belt_fit {
            let belt_positions_scene: Vec<[f32; 3]> = bf
                .positions
                .iter()
                .map(|&p| body_to_scene_point(figure, p))
                .collect();
            out.push(RenderMesh {
                positions: belt_positions_scene,
                normals: bf.normals.clone(),
                colors: Some(self.belt_colors.clone()),
                uvs: Some(self.belt_uvs_norm.clone()),
                part_ids: Some(self.belt_part_ids.clone()),
                indices: bf.mesh.index.clone(),
                part_id: BELT_MESH_PART_ID,
                material: MeshMaterialKind::Trim,
                base_color: LEATHER_COLOR,
                seam_texture: Some(self.seam_texture.texture.clone()),
                seam_bump_scale: SEAM_BUMP_SCALE,
                fabric_finish: Some(BELT_FINISH),
                double_sided: false,
                front_face_shadow_only: false,
            });
        }

        // 3. 3D 4-hole beveled Buttons & Shanks mesh (`DressedForm.ts:255-273, 403-427`)
        if !self.garment.buttons.is_empty() {
            let mut btn_positions: Vec<[f32; 3]> = Vec::new();
            let mut btn_normals: Vec<[f32; 3]> = Vec::new();
            let mut btn_indices: Vec<u32> = Vec::new();

            for (b_idx, &v_u32) in self.garment.buttons.iter().enumerate() {
                let v = v_u32 as usize;
                let pos = Vec3::from_array(self.display_cloth_positions_body[v]);
                let nrm =
                    Vec3::from_array(self.display_cloth_normals_body[v]).normalize_or(Vec3::Z);

                if let Some(&anchor_idx) = self.shank_anchors.get(b_idx) {
                    let base = Vec3::from_array(self.display_cloth_positions_body[anchor_idx]);
                    append_shank_cylinder(
                        figure,
                        base,
                        pos,
                        &mut btn_positions,
                        &mut btn_normals,
                        &mut btn_indices,
                    );
                }

                append_button_instance(
                    figure,
                    pos,
                    nrm,
                    &mut btn_positions,
                    &mut btn_normals,
                    &mut btn_indices,
                );
            }

            if !btn_indices.is_empty() {
                let v_len = btn_positions.len();
                out.push(RenderMesh {
                    positions: btn_positions,
                    normals: btn_normals,
                    colors: None,
                    // UV-less parts sample `(0.0, 0.0)` untouched white cloth on `SeamTexture` (`DressedForm.ts:425`).
                    uvs: Some(vec![[0.0, 0.0]; v_len]),
                    part_ids: Some(vec![BUTTON_PART_ID as f32; v_len]),
                    indices: btn_indices,
                    part_id: BUTTON_PART_ID,
                    material: MeshMaterialKind::Trim,
                    base_color: BUTTON_COLOR,
                    seam_texture: Some(self.seam_texture.texture.clone()),
                    seam_bump_scale: 0.0,
                    fabric_finish: Some(finish),
                    double_sided: false,
                    front_face_shadow_only: false,
                });
            }
        }

        out
    }

    /// Convenience method: runs `update(...)` and immediately returns `build_dressed_render_meshes()`.
    pub fn update_and_build_render_meshes(
        &mut self,
        solver_positions: &[[f32; 3]],
        body: &BodyShape,
        frames: &TorsoFrames,
        touched: &[u32],
    ) -> Vec<RenderMesh> {
        self.update(solver_positions, body, frames, touched);
        self.build_dressed_render_meshes()
    }

    /// Capture just the solver data needed to pick the matching display meshes.
    /// Vertex remapping and sewn collar bindings stay fixed for the lifetime of a pattern.
    pub fn pick_snapshot(&self) -> ClothPickSnapshot {
        let topology = self.pick_topology.get_or_init(|| {
            let mut collar = Vec::new();
            if let Some(fit) = &self.collar_fit {
                for v in 0..fit.positions.len() {
                    let mut weights = [(0, 0.0); 4];
                    let mut entries = weights.iter_mut();
                    fit.influences(v, &mut |i, w| *entries.next().unwrap() = (i, w));
                    collar.push(weights);
                }
            }
            Arc::new(PickTopology {
                source_map: self.source_map.clone(),
                collar,
                pickable_index_len: self.pickable_index_len,
                vertex_count: self.display_cloth_positions_body.len(),
            })
        });
        ClothPickSnapshot {
            figure: self.garment.figure,
            topology: Arc::clone(topology),
            weights: self.surface.pick_weights.clone(),
            solver_positions: self.latest_solver_positions.clone(),
        }
    }

    /// Ray-picks the visible cloth surface from screen pixel `(px, py)` (`DressedForm.pickCloth` + `ClothSimulation.bindGrip`).
    pub fn pick_cloth_screen(
        &self,
        camera: &HandRefCamera,
        width: u32,
        height: u32,
        px: f32,
        py: f32,
        occluders_scene: &[RenderMesh],
    ) -> Option<ClothPickHit> {
        let proj = ViewportProjector::from_camera(camera, width, height);
        let (ray_origin_body, ray_dir_body) = proj.unproject_body_ray(self.garment.figure, px, py);
        self.pick_cloth_ray(ray_origin_body, ray_dir_body, occluders_scene)
    }

    /// Ray-picks the visible cloth surface in Body Space (`ray_origin_body`, `ray_dir_body`),
    /// testing `occluders_scene` (mannequin, floor, stool) as well as belt and rigid Coat collar occluders,
    /// and maps the hit barycentric coordinates back to solver vertex weights (`ClothSimulation.ts:142-160`).
    pub fn pick_cloth_ray(
        &self,
        ray_origin_body: Vec3,
        ray_dir_body: Vec3,
        occluders_scene: &[RenderMesh],
    ) -> Option<ClothPickHit> {
        let dir_body = ray_dir_body.normalize_or_zero();
        if dir_body.length_squared() < 1e-12 {
            return None;
        }
        let figure = self.garment.figure;

        let ray_origin_scene = (ray_origin_body - figure.center) * TORSO_SCALE;
        let mut limit =
            occlusion_distance(ray_origin_scene, dir_body, occluders_scene.iter()) / TORSO_SCALE;
        if let Some(belt) = &self.belt_fit {
            if let Some(hit) = nearest_triangle(
                ray_origin_body,
                dir_body,
                &belt.positions,
                &belt.mesh.index,
                limit,
            ) {
                limit = hit.distance;
            }
        }

        let hit = visible_cloth(
            ray_origin_body,
            dir_body,
            &self.display_cloth_positions_body,
            &self.cloth_indices,
            self.pickable_index_len,
            limit,
        )?;
        let TriangleHit {
            triangle_index,
            display_vertices,
            barycentric,
            distance: best_t,
        } = hit;
        let point_body_v = ray_origin_body + dir_body * best_t;
        let na = Vec3::from_array(self.display_cloth_normals_body[display_vertices[0] as usize]);
        let nb = Vec3::from_array(self.display_cloth_normals_body[display_vertices[1] as usize]);
        let nc = Vec3::from_array(self.display_cloth_normals_body[display_vertices[2] as usize]);
        let normal_body_v =
            (na * barycentric[0] + nb * barycentric[1] + nc * barycentric[2]).normalize_or(Vec3::Z);

        let (solver_influences, grip_origin) =
            hit.bind_grip(&self.latest_solver_positions, |dv, add| {
                if let Some(&v) = self.source_map.get(dv) {
                    self.surface.influences(v as usize, add);
                } else if let Some(cf) = &self.collar_fit {
                    cf.influences(dv - self.source_map.len(), add);
                }
            });

        let point_body = point_body_v.to_array();
        Some(ClothPickHit {
            point_body,
            point_scene: body_to_scene_point(figure, point_body),
            normal_body: normal_body_v.to_array(),
            distance_body: best_t,
            triangle_index,
            display_vertices,
            barycentric,
            solver_influences,
            grip_origin_body: grip_origin.to_array(),
        })
    }
}

#[derive(Debug)]
struct PickTopology {
    source_map: Vec<u32>,
    collar: Vec<[(u32, f32); 4]>,
    pickable_index_len: usize,
    vertex_count: usize,
}

/// Immutable grip data for one displayed frame. Scene meshes are already owned by the renderer.
#[derive(Debug, Clone)]
pub struct ClothPickSnapshot {
    figure: &'static Figure,
    topology: Arc<PickTopology>,
    weights: SurfacePickWeights,
    solver_positions: Vec<[f32; 3]>,
}

impl ClothPickSnapshot {
    /// Pick against the full scene produced by `GarmentSession::build_render_meshes`
    /// for this frame. Only the resulting drag uses body-space coordinates.
    pub fn pick(
        &self,
        camera: &HandRefCamera,
        w: u32,
        h: u32,
        px: f32,
        py: f32,
        scene: &[RenderMesh],
    ) -> Option<ClothDrag> {
        let cloth = scene
            .iter()
            .find(|m| m.material == MeshMaterialKind::Fabric)?;
        let map = &self.topology;
        if cloth.positions.len() != map.vertex_count {
            return None;
        }

        let proj = ViewportProjector::from_camera(camera, w, h);
        let (body_origin, dir) = proj.unproject_body_ray(self.figure, px, py);
        let origin = (body_origin - self.figure.center) * TORSO_SCALE;
        // The mannequin, props and belt occlude cloth. Buttons are part of the grip surface.
        let occluders = scene.iter().filter(|m| {
            matches!(
                m.material,
                MeshMaterialKind::Mannequin | MeshMaterialKind::Prop
            ) || m.part_id == BELT_MESH_PART_ID
        });
        let limit = occlusion_distance(origin, dir, occluders);
        let hit = visible_cloth(
            origin,
            dir,
            &cloth.positions,
            &cloth.indices,
            map.pickable_index_len,
            limit,
        )?;
        let (items, goal) = hit.bind_grip(&self.solver_positions, |dv, add| {
            if let Some(&v) = map.source_map.get(dv) {
                self.weights.influences(v as usize, add);
            } else if let Some(weights) = map.collar.get(dv - map.source_map.len()) {
                for &(v, weight) in weights {
                    add(v, weight);
                }
            }
        });
        (!items.is_empty()).then_some(ClothDrag {
            items,
            goal,
            plane_origin: body_origin + dir * (hit.distance / TORSO_SCALE),
        })
    }
}

struct TriangleHit {
    triangle_index: usize,
    display_vertices: [u32; 3],
    barycentric: [f32; 3],
    distance: f32,
}

impl TriangleHit {
    // Accumulate identical solver vertices before applying the original weight cutoffs.
    fn bind_grip(
        &self,
        positions: &[[f32; 3]],
        mut influences: impl FnMut(usize, &mut dyn FnMut(u32, f32)),
    ) -> (Vec<(u32, f32)>, Vec3) {
        let mut points: BTreeMap<u32, f32> = BTreeMap::new();
        for (&vertex, &bw) in self.display_vertices.iter().zip(&self.barycentric) {
            if bw > 0.0 {
                influences(vertex as usize, &mut |v, weight| {
                    let contribution = bw * weight;
                    if contribution.abs() > 1e-8 {
                        *points.entry(v).or_insert(0.0) += contribution;
                    }
                });
            }
        }
        let items: Vec<_> = points
            .into_iter()
            .filter(|&(_, w)| w.abs() > 1e-7)
            .collect();
        let mut goal = Vec3::ZERO;
        for &(v, weight) in &items {
            if let Some(&p) = positions.get(v as usize) {
                goal += Vec3::from_array(p) * weight;
            }
        }
        (items, goal)
    }
}

fn occlusion_distance<'a>(
    origin: Vec3,
    dir: Vec3,
    occluders: impl Iterator<Item = &'a RenderMesh>,
) -> f32 {
    let mut limit = f32::INFINITY;
    for mesh in occluders {
        if let Some(hit) = nearest_triangle(origin, dir, &mesh.positions, &mesh.indices, limit) {
            limit = hit.distance;
        }
    }
    limit
}

fn visible_cloth(
    origin: Vec3,
    dir: Vec3,
    positions: &[[f32; 3]],
    indices: &[u32],
    pickable_index_len: usize,
    mut limit: f32,
) -> Option<TriangleHit> {
    // Rigid coat collars share the fabric mesh but occlude the pickable portion.
    let (fabric, rigid) = indices.split_at_checked(pickable_index_len)?;
    if let Some(collar) = nearest_triangle(origin, dir, positions, rigid, limit) {
        limit = collar.distance;
    }
    nearest_triangle(origin, dir, positions, fabric, limit)
}

fn nearest_triangle(
    origin: Vec3,
    dir: Vec3,
    positions: &[[f32; 3]],
    indices: &[u32],
    mut limit: f32,
) -> Option<TriangleHit> {
    let mut best = None;
    for (triangle_index, tri) in indices.chunks_exact(3).enumerate() {
        let a = Vec3::from_array(positions[tri[0] as usize]);
        let b = Vec3::from_array(positions[tri[1] as usize]);
        let c = Vec3::from_array(positions[tri[2] as usize]);
        if let Some((distance, barycentric)) =
            ray_intersect_triangle_both_sides(origin, dir, a, b, c)
        {
            if distance < limit {
                limit = distance;
                best = Some(TriangleHit {
                    triangle_index,
                    display_vertices: [tri[0], tri[1], tri[2]],
                    barycentric,
                    distance,
                });
            }
        }
    }
    best
}

// ============================================================================
// Internal Helpers
// ============================================================================

fn compute_unbuttoned_state(sewn: &DraftedGarment, unbuttoned: u8) -> (HashSet<u32>, Vec<bool>) {
    let open: HashSet<u32> = sewn
        .fasteners
        .iter()
        .enumerate()
        .filter(|&(i, _)| i < 8 && (unbuttoned & (1u8 << i)) != 0)
        .map(|(_, f)| f.button)
        .collect();

    let open_neck = (unbuttoned & 1) != 0 && !sewn.fasteners.is_empty();
    let pinned = if open_neck {
        sewn.pinned
            .iter()
            .enumerate()
            .map(|(i, &fixed)| {
                let p = sewn.positions[i];
                fixed && (p[2] as f64) < TORSO_AXIS_Z && p[0].abs() <= sewn.cell
            })
            .collect()
    } else {
        sewn.pinned.clone()
    };

    (open, pinned)
}

fn structural_panel_part_offset(name: &str) -> f32 {
    match name {
        "waistband" => 4.0,
        "placket" | "placket-L" | "placket-R" | "zip" => 6.0,
        "stand" => 8.0,
        "cuff-L" | "cuff-R" => 10.0,
        "collar" => 14.0,
        _ => 0.0,
    }
}

/// Builds per-display-vertex `part_ids` (`>= 6.0` everywhere on cloth & collar so Apparent Ridges apply,
/// with `>= 1.0 >= 0.625` jumps across pressed creases/pleats, front lap edge, collar rim, placket,
/// waistband, stand, and cuffs for crisp `LineArt` ink boundaries).
fn build_cloth_line_part_ids(
    garment: &DraftedGarment,
    surface: &ClothSurface,
    front_lap: Option<&FrontLap>,
    buttonholes: Option<&Buttonholes>,
    collar_fit: Option<&CollarFit>,
    total_len: usize,
) -> Vec<f32> {
    let base_cut_len = surface.cut.vertex.len();
    let mut ids = vec![FABRIC_PART_ID as f32; total_len];

    if let Some(lap) = front_lap {
        for (i, &r) in lap.raised.iter().enumerate() {
            if i < ids.len() {
                ids[i] = FABRIC_PART_ID as f32 + r;
            }
        }
    } else {
        let fold_ids = surface.fold_ids(FABRIC_PART_ID as f32 + 1.0);
        if fold_ids.len() == base_cut_len {
            ids[..base_cut_len].copy_from_slice(&fold_ids);
        }
    }

    // Add distinct integer offsets for structural trim panels (`waistband`, `placket`, `stand`, `cuff`)
    // so their seam boundaries against main body panels draw crisp `LineArt` lines.
    if !garment.panel_names.is_empty() {
        let mut cut_panel_offset = vec![0.0f32; base_cut_len];
        for (corner, &cv_u32) in surface.cut.index.iter().enumerate() {
            let tri_coarse = corner / 12;
            if let Some(&p_idx) = garment.panel.get(tri_coarse) {
                if let Some(name) = garment.panel_names.get(p_idx as usize) {
                    let off = structural_panel_part_offset(name);
                    if off > 0.0 {
                        cut_panel_offset[cv_u32 as usize] = off;
                    }
                }
            }
        }
        for i in 0..base_cut_len {
            ids[i] += cut_panel_offset[i];
        }
    }

    let mut cursor = base_cut_len;
    if let Some(lap) = front_lap {
        cursor += lap.positions.len();
    } else if let Some(holes) = buttonholes {
        // Stadium hole rim vertices inherit the outer placket's `part_id` so the 1-ring CDT patch
        // blends seamlessly into the placket face without an artificial ring outline.
        let holes_per_btn = if garment.buttons.is_empty() {
            0
        } else {
            holes.positions.len() / garment.buttons.len()
        };
        for i in 0..holes.positions.len() {
            let btn_idx = if holes_per_btn > 0 {
                (i / holes_per_btn).min(garment.buttons.len() - 1)
            } else {
                0
            };
            let center_cut = garment.buttons.get(btn_idx).copied().unwrap_or(0) as usize;
            ids[cursor + i] = ids
                .get(center_cut)
                .copied()
                .unwrap_or(FABRIC_PART_ID as f32);
        }
        cursor += holes.positions.len();
    }

    // Collar vertices (either Shirt `CollarFit` or Coat LBS `SkinnedTrim`) get `COLLAR_LINE_PART_ID` (`20.0 >= 6.0`).
    let collar_len = if let Some(cf) = collar_fit {
        cf.positions.len()
    } else if let Some(ref trim) = garment.collar {
        trim.positions.len()
    } else {
        0
    };
    for slot in &mut ids[cursor..(cursor + collar_len).min(total_len)] {
        *slot = COLLAR_LINE_PART_ID;
    }

    ids
}

fn build_belt_static_attributes(
    mesh: &super::trims_belt::BeltMesh,
    seam_texture: &RasterizedSeamTexture,
) -> (Vec<[f32; 2]>, Vec<[f32; 3]>, Vec<f32>) {
    let n = mesh.uv.len();
    let uvs_norm: Vec<[f32; 2]> = mesh
        .uv
        .iter()
        .map(|&uv| seam_texture.normalize_uv(uv))
        .collect();
    let mut colors = vec![LEATHER_COLOR; n];
    let mut part_ids = vec![1.0f32; n];

    for (part_idx, part) in mesh.parts.iter().enumerate() {
        let color = match part.material {
            GarmentPartMaterial::Cloth => CLOTH_COLOR,
            GarmentPartMaterial::Leather => LEATHER_COLOR,
            GarmentPartMaterial::Horn => HORN_COLOR,
        };
        // `part_idx + 1` -> 1.0 (strap), 2.0 (keeper), 3.0 (buckle + prong), 4.0 (cloth loops),
        // matching `DressedForm.ts:451` (`ids.setX(v, id === 0 ? FABRIC_ID : id)` where belt parts start at id=1)!
        let pid = if part.material == GarmentPartMaterial::Cloth {
            FABRIC_PART_ID as f32 + 10.0 // cloth loops get fabric ridge treatment + boundary against bodice (`16.0`)
        } else {
            (part_idx + 1) as f32
        };
        let end = (part.start + part.count).min(mesh.index.len());
        for &v_u32 in &mesh.index[part.start..end] {
            let vi = v_u32 as usize;
            if vi < n {
                colors[vi] = color;
                part_ids[vi] = pid;
            }
        }
    }

    (uvs_norm, colors, part_ids)
}

/// Two-sided Möller–Trumbore ray-triangle intersection returning `(t, [w_a, w_b, w_c])` for `t > 1e-5`.
fn ray_intersect_triangle_both_sides(
    origin: Vec3,
    dir: Vec3,
    a: Vec3,
    b: Vec3,
    c: Vec3,
) -> Option<(f32, [f32; 3])> {
    let ab = b - a;
    let ac = c - a;
    let pvec = dir.cross(ac);
    let det = ab.dot(pvec);
    if det.abs() <= 1e-10 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - a;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(ab);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = ac.dot(qvec) * inv_det;
    if t <= 1e-5 {
        return None;
    }
    Some((t, [1.0 - u - v, u, v]))
}
