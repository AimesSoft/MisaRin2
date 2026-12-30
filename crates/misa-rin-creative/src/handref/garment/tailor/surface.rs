//! 1:1 port of `src/math/subdivide.ts`, `src/math/normalGroups.ts`, `src/math/SpatialHash.ts`,
//! `src/garment/Headroom.ts`, and `src/garment/ClothSurface.ts`.
//!
//! - 1-step Loop subdivision with seam & pressed-crease hard edges and button anchor pinning;
//! - `2 * x - refine(x)` shrinkage pre-compensation on non-quilted thin fabrics;
//! - `FoldedSurface` smooth-to-linear transition preventing folded layers from crossing;
//! - `clear_body` (4-step tetrahedral SDF gradient pushout to `CLEARANCE = 5e-4 m`) and `clear_board` (rounded board corner projection);
//! - Down-jacket `quilt_height` (`SEAM_TAPER = 0.035 m` + `sqrt(|sin|)`) + two-level `Headroom` inscribed-sphere curvature + quadratic `pinch()` anti-inversion.

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::Arc;

use glam::Vec3;

use crate::handref::garment::torso::{
    BOARD_DEPTH, BOARD_HEIGHT, BOARD_ROUND, BOARD_WIDTH, BOARD_Z, BodyShape,
};
use crate::handref::types::TORSO_JOINT_COUNT;

use super::cut::{Cut, CutOutline, Quilting};
use super::garment_mesh::DraftedGarment;

// Note: helper to inspect BodyShape pose board/stool without needing private fields.
// We pass `(has_board, stool_top)` explicitly or via `TorsoFrames`.

const CLEARANCE: f32 = 5e-4;
const CLEAR_STEPS: usize = 4;
const SEAM_TAPER: f32 = 0.035;
const ROOM_SHARE: f32 = 0.6;
const ROOMY: f32 = 0.3;
const OVERHEAD: f32 = 0.16;

// ============================================================================
// 1:1 Loop Subdivision Table (`math/subdivide.ts`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct Subdivision {
    /// Subdivided triangle indices (`4 * coarse_triangles * 3`).
    pub index: Vec<u32>,
    /// Total subdivided vertex count (first `coarse_count` are original vertices, followed by edge midpoints).
    pub count: usize,
    /// CSR row offsets into `source` / `weight` (`len == count + 1`).
    pub start: Vec<u32>,
    pub source: Vec<u32>,
    pub weight: Vec<f32>,
}

struct SubdivEdge {
    a: u32,
    b: u32,
    hard: bool,
    corner: usize,
    opposite: Vec<u32>,
    vertex: u32,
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

/// 1:1 `subdivision` (`math/subdivide.ts:38-109`).
pub fn build_subdivision(
    index: &[u32],
    vertex_count: usize,
    mut is_hard: impl FnMut(usize, usize) -> bool,
    is_fixed: impl Fn(usize) -> bool,
) -> Subdivision {
    // Preserve insertion order with a Vec + key->idx map (matching JS `Map` insertion iteration order!).
    let mut edge_list: Vec<SubdivEdge> = Vec::new();
    let mut edge_map: HashMap<u64, usize> = HashMap::new();

    for t in (0..index.len()).step_by(3) {
        for k in 0..3 {
            let a = index[t + k];
            let b = index[t + ((k + 1) % 3)];
            let c = index[t + ((k + 2) % 3)];
            let key = edge_key(a, b);
            if let Some(&e_idx) = edge_map.get(&key) {
                let corner_first = edge_list[e_idx].corner;
                edge_list[e_idx].opposite.push(c);
                edge_list[e_idx].hard = is_hard(corner_first, t + ((k + 1) % 3));
            } else {
                let e_idx = edge_list.len();
                edge_map.insert(key, e_idx);
                edge_list.push(SubdivEdge {
                    a,
                    b,
                    hard: true,
                    corner: t + k,
                    opposite: vec![c],
                    vertex: 0,
                });
            }
        }
    }

    let mut start: Vec<u32> = Vec::with_capacity(vertex_count + edge_list.len() + 1);
    start.push(0);
    let mut source: Vec<u32> = Vec::new();
    let mut weight: Vec<f32> = Vec::new();

    let mut neighbors: Vec<Vec<u32>> = vec![Vec::new(); vertex_count];
    let mut hard_neighbors: Vec<Vec<u32>> = vec![Vec::new(); vertex_count];
    for e in &edge_list {
        neighbors[e.a as usize].push(e.b);
        neighbors[e.b as usize].push(e.a);
        if e.hard {
            hard_neighbors[e.a as usize].push(e.b);
            hard_neighbors[e.b as usize].push(e.a);
        }
    }

    for v in 0..vertex_count {
        let line = &hard_neighbors[v];
        if line.len() > 2 || is_fixed(v) || neighbors[v].is_empty() {
            source.push(v as u32);
            weight.push(1.0);
        } else if line.len() == 2 {
            source.extend_from_slice(&[v as u32, line[0], line[1]]);
            weight.extend_from_slice(&[0.75, 0.125, 0.125]);
        } else {
            let ring = &neighbors[v];
            let n = ring.len();
            let beta = if n == 3 {
                3.0 / 16.0
            } else {
                3.0 / (8.0 * n as f32)
            };
            source.push(v as u32);
            weight.push(1.0 - n as f32 * beta);
            for &u in ring {
                source.push(u);
                weight.push(beta);
            }
        }
        start.push(source.len() as u32);
    }

    let mut next = vertex_count as u32;
    for e in &mut edge_list {
        e.vertex = next;
        next += 1;
        if e.hard || e.opposite.len() < 2 {
            source.extend_from_slice(&[e.a, e.b]);
            weight.extend_from_slice(&[0.5, 0.5]);
        } else {
            source.extend_from_slice(&[e.a, e.b, e.opposite[0], e.opposite[1]]);
            weight.extend_from_slice(&[0.375, 0.375, 0.125, 0.125]);
        }
        start.push(source.len() as u32);
    }

    let mut out_index = Vec::with_capacity(index.len() * 4);
    let mid = |a: u32, b: u32| -> u32 { edge_list[edge_map[&edge_key(a, b)]].vertex };
    for t in (0..index.len()).step_by(3) {
        let a = index[t];
        let b = index[t + 1];
        let c = index[t + 2];
        let ab = mid(a, b);
        let bc = mid(b, c);
        let ca = mid(c, a);
        out_index.extend_from_slice(&[a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
    }

    Subdivision {
        index: out_index,
        count: next as usize,
        start,
        source,
        weight,
    }
}

pub fn refine_3d(table: &Subdivision, data: &[[f32; 3]], out: &mut [[f32; 3]]) {
    for (v, slot) in out.iter_mut().enumerate() {
        let mut acc = [0.0f32; 3];
        let s0 = table.start[v] as usize;
        let s1 = table.start[v + 1] as usize;
        for k in s0..s1 {
            let p = data[table.source[k] as usize];
            let w = table.weight[k];
            acc[0] += p[0] * w;
            acc[1] += p[1] * w;
            acc[2] += p[2] * w;
        }
        *slot = acc;
    }
}

pub fn refine_2d(table: &Subdivision, data: &[[f32; 2]], out: &mut [[f32; 2]]) {
    for (v, slot) in out.iter_mut().enumerate() {
        let mut acc = [0.0f32; 2];
        let s0 = table.start[v] as usize;
        let s1 = table.start[v + 1] as usize;
        for k in s0..s1 {
            let p = data[table.source[k] as usize];
            let w = table.weight[k];
            acc[0] += p[0] * w;
            acc[1] += p[1] * w;
        }
        *slot = acc;
    }
}

/// 1:1 `refineSkin` (`torso/skinning.ts:88-104`).
pub fn refine_skin(
    table: &Subdivision,
    joints: &[[u16; 4]],
    weights: &[[f32; 4]],
) -> (Vec<[u16; 4]>, Vec<[f32; 4]>) {
    let mut out_j = vec![[0u16; 4]; table.count];
    let mut out_w = vec![[0.0f32; 4]; table.count];
    let mut total = [0.0f64; TORSO_JOINT_COUNT];

    for v in 0..table.count {
        total.fill(0.0);
        let s0 = table.start[v] as usize;
        let s1 = table.start[v + 1] as usize;
        for k in s0..s1 {
            let src = table.source[k] as usize;
            let sw = table.weight[k] as f64;
            for i in 0..4 {
                let j = (joints[src][i] as usize).min(TORSO_JOINT_COUNT - 1);
                total[j] += sw * (weights[src][i] as f64);
            }
        }
        let mut order: [usize; TORSO_JOINT_COUNT] = std::array::from_fn(|j| j);
        order.sort_by(|&a, &b| total[b].total_cmp(&total[a]));
        let sum: f64 = order[..4].iter().map(|&j| total[j]).sum();
        if sum > 1e-12 {
            for k in 0..4 {
                let j = order[k];
                out_j[v][k] = j as u16;
                out_w[v][k] = (total[j] / sum) as f32;
            }
        } else {
            out_w[v][0] = 1.0;
        }
    }
    (out_j, out_w)
}

// ============================================================================
// 1:1 Hard-Crease Normal Groups & Connected Normal Regions (`math/normalGroups.ts`)
// ============================================================================

struct DisjointSets {
    parent: Vec<u32>,
}

impl DisjointSets {
    fn new(count: usize) -> Self {
        Self {
            parent: (0..count as u32).collect(),
        }
    }

    fn root(&mut self, mut c: u32) -> u32 {
        while self.parent[c as usize] != c {
            let gp = self.parent[self.parent[c as usize] as usize];
            self.parent[c as usize] = gp;
            c = gp;
        }
        c
    }

    fn join(&mut self, a: u32, b: u32) {
        let ra = self.root(a);
        let rb = self.root(b);
        self.parent[ra as usize] = rb;
    }
}

pub fn normal_groups(
    index: &[u32],
    vertex_count: usize,
    is_hard: impl Fn(u32, u32) -> bool,
) -> (Vec<u32>, usize) {
    let mut dsu = DisjointSets::new(index.len());
    let mut open: HashMap<u64, (u32, u32)> = HashMap::new();
    let dir_key = |a: u32, b: u32| ((a as u64) << 32) | (b as u64);

    for t in (0..index.len()).step_by(3) {
        for k in 0..3 {
            let i = (t + k) as u32;
            let j = (t + ((k + 1) % 3)) as u32;
            let a = index[i as usize];
            let b = index[j as usize];
            if is_hard(a, b) {
                continue;
            }
            if let Some(&(oi, oj)) = open.get(&dir_key(b, a)) {
                dsu.join(i, oj);
                dsu.join(j, oi);
            } else {
                open.insert(dir_key(a, b), (i, j));
            }
        }
    }

    let mut named: HashMap<u32, u32> = HashMap::new();
    let mut taken = vec![false; vertex_count];
    let mut count = vertex_count as u32;
    let mut groups = Vec::with_capacity(index.len());

    for (corner, &v) in index.iter().enumerate() {
        let r = dsu.root(corner as u32);
        let g = *named.entry(r).or_insert_with(|| {
            if taken[v as usize] {
                let id = count;
                count += 1;
                id
            } else {
                taken[v as usize] = true;
                v
            }
        });
        groups.push(g);
    }

    (groups, count as usize)
}

pub fn normal_regions(normal_index: &[u32], count: usize) -> Vec<u32> {
    let mut dsu = DisjointSets::new(count);
    for tri in normal_index.chunks_exact(3) {
        dsu.join(tri[1], tri[0]);
        dsu.join(tri[2], tri[0]);
    }
    let mut regions: HashMap<u32, u32> = HashMap::new();
    (0..count as u32)
        .map(|n| {
            let r = dsu.root(n);
            let next_id = regions.len() as u32;
            *regions.entry(r).or_insert(next_id)
        })
        .collect()
}

pub fn compute_grouped_normals(
    positions: &[[f32; 3]],
    index: &[u32],
    groups: &[u32],
    out: &mut [[f32; 3]],
) {
    for n in out.iter_mut() {
        *n = [0.0, 0.0, 0.0];
    }
    for t in (0..index.len()).step_by(3) {
        let pa = Vec3::from_array(positions[index[t] as usize]);
        let pb = Vec3::from_array(positions[index[t + 1] as usize]);
        let pc = Vec3::from_array(positions[index[t + 2] as usize]);
        let n = (pb - pa).cross(pc - pa);
        for k in 0..3 {
            let g = groups[t + k] as usize;
            out[g][0] += n.x;
            out[g][1] += n.y;
            out[g][2] += n.z;
        }
    }
    for n in out.iter_mut() {
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 1e-12 {
            n[0] /= len;
            n[1] /= len;
            n[2] /= len;
        } else {
            *n = [0.0, 0.0, 1.0];
        }
    }
}

// ============================================================================
// 1:1 Dense SpatialHash & Inscribed-Sphere Headroom (`SpatialHash.ts`, `Headroom.ts`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct DenseSpatialHash {
    size: usize,
    cell_start: Vec<u32>,
    entries: Vec<u32>,
    spacing: f32,
    visited: Vec<u32>,
    query_id: u32,
}

impl DenseSpatialHash {
    pub fn new(count: usize) -> Self {
        let size = (2 * count).max(16);
        Self {
            size,
            cell_start: vec![0; size + 1],
            entries: vec![0; count],
            spacing: 1.0,
            visited: vec![0; size],
            query_id: 0,
        }
    }

    #[inline]
    fn hash_cell(&self, i: i32, j: i32, k: i32) -> usize {
        let h = (i.wrapping_mul(92_837_111))
            ^ (j.wrapping_mul(689_287_499))
            ^ (k.wrapping_mul(283_923_481));
        (h.unsigned_abs() as usize) % self.size
    }

    #[inline]
    fn hash_pos(&self, p: [f32; 3]) -> usize {
        let inv = 1.0 / self.spacing;
        self.hash_cell(
            (p[0] * inv).floor() as i32,
            (p[1] * inv).floor() as i32,
            (p[2] * inv).floor() as i32,
        )
    }

    pub fn build(&mut self, positions: &[[f32; 3]], spacing: f32) {
        self.spacing = spacing.max(1e-5);
        self.cell_start.fill(0);
        let count = positions.len().min(self.entries.len());
        for &p in &positions[..count] {
            let h = self.hash_pos(p);
            self.cell_start[h] += 1;
        }
        for h in 1..=self.size {
            self.cell_start[h] += self.cell_start[h - 1];
        }
        for (i, &p) in positions[..count].iter().enumerate() {
            let h = self.hash_pos(p);
            self.cell_start[h] -= 1;
            self.entries[self.cell_start[h] as usize] = i as u32;
        }
    }

    pub fn query(&mut self, p: [f32; 3], out: &mut [u32]) -> usize {
        let inv = 1.0 / self.spacing;
        let cx = (p[0] * inv).floor() as i32;
        let cy = (p[1] * inv).floor() as i32;
        let cz = (p[2] * inv).floor() as i32;
        if self.query_id == u32::MAX - 1 {
            self.visited.fill(0);
            self.query_id = 0;
        }
        self.query_id += 1;
        let id = self.query_id;
        let mut n = 0usize;
        for i in (cx - 1)..=(cx + 1) {
            for j in (cy - 1)..=(cy + 1) {
                for k in (cz - 1)..=(cz + 1) {
                    let h = self.hash_cell(i, j, k);
                    if self.visited[h] == id {
                        continue;
                    }
                    self.visited[h] = id;
                    let start = self.cell_start[h] as usize;
                    let end = self.cell_start[h + 1] as usize;
                    for e in start..end {
                        out[n] = self.entries[e];
                        n += 1;
                    }
                }
            }
        }
        n
    }
}

/// 1:1 `Headroom` (`src/garment/Headroom.ts`).
#[derive(Debug, Clone)]
pub struct Headroom {
    pub curvature: Vec<f32>,
    radius: f32,
    spacing: f32,
    hash: DenseSpatialHash,
    nearby: Vec<u32>,
}

impl Headroom {
    pub fn new(count: usize, radius: f32, spacing: f32) -> Self {
        Self {
            curvature: vec![0.0; count],
            radius,
            spacing,
            hash: DenseSpatialHash::new(count),
            nearby: vec![0; count.max(1)],
        }
    }

    pub fn measure(
        &mut self,
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
        wanted: impl Fn(usize) -> bool,
    ) {
        self.hash.build(positions, 2.0 * self.radius);
        let spacing2 = self.spacing * self.spacing;
        for i in 0..self.curvature.len().min(positions.len()) {
            self.curvature[i] = 0.0;
            if !wanted(i) {
                continue;
            }
            let p = Vec3::from_array(positions[i]);
            let n = Vec3::from_array(normals[i]);
            let mut sharpest = 0.0f32;
            let found = self.hash.query(positions[i], &mut self.nearby);
            for k in 0..found {
                let qi = self.nearby[k] as usize;
                let q = Vec3::from_array(positions[qi]);
                let nq = Vec3::from_array(normals[qi]);
                let d = q - p;
                let up = d.dot(n);
                if up <= 0.0 {
                    continue;
                }
                let d2 = d.length_squared();
                if d2 <= 1e-12 {
                    continue;
                }
                sharpest = sharpest.max((2.0 * up) / d2);

                let distance = -d.dot(nq);
                if distance < 0.0 && up * up < OVERHEAD * d2 {
                    continue;
                }
                let side = if distance >= 0.0 { 1.0 } else { -1.0 };
                let m = nq * side;
                let facing = n.dot(m);
                if distance > 0.0 && facing >= 0.0 {
                    continue;
                }
                let denom = (1.0 - facing).max(1e-6);
                let r = distance.abs() / denom;
                if r > 1e-6 {
                    let t = (n - m) * r - d;
                    if t.length_squared() < spacing2 {
                        sharpest = sharpest.max(1.0 / r);
                    }
                }
            }
            self.curvature[i] = sharpest;
        }
    }
}

// ============================================================================
// 1:1 FoldedSurface & ClothSurface (`ClothSurface.ts`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct FoldedSurface {
    coarse_count: usize,
    hinges: Arc<[[u32; 4]]>,
    smooth: Vec<f32>,
}

impl FoldedSurface {
    fn new(coarse_count: usize, fine_count: usize, hinges: Vec<[u32; 4]>) -> Self {
        Self {
            coarse_count,
            hinges: hinges.into(),
            smooth: vec![1.0; fine_count],
        }
    }

    fn constrain(&mut self, coarse: &[[f32; 3]], loop_sub: &Subdivision, out: &mut [[f32; 3]]) {
        self.smooth[..self.coarse_count].fill(1.0);
        for &[a, b, p, q] in self.hinges.iter() {
            let pa = Vec3::from_array(coarse[a as usize]);
            let ab = Vec3::from_array(coarse[b as usize]) - pa;
            let ap = Vec3::from_array(coarse[p as usize]) - pa;
            let aq = Vec3::from_array(coarse[q as usize]) - pa;
            let first = ab.cross(ap);
            let second = aq.cross(ab);
            let dot = first.dot(second);
            let denom = first.length_squared() * second.length_squared();
            let w = if dot > 0.0 && denom > 1e-20 {
                (dot * dot / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            for v in [a, b, p, q] {
                let vi = v as usize;
                self.smooth[vi] = self.smooth[vi].min(w);
            }
        }

        for v in 0..loop_sub.count {
            let (a, b) = if v < self.coarse_count {
                (v, v)
            } else {
                let s0 = loop_sub.start[v] as usize;
                (
                    loop_sub.source[s0] as usize,
                    loop_sub.source[s0 + 1] as usize,
                )
            };
            let w = self.smooth[a].min(self.smooth[b]);
            self.smooth[v] = w;
            for k in 0..3 {
                let linear = 0.5 * (coarse[a][k] + coarse[b][k]);
                out[v][k] = linear + w * (out[v][k] - linear);
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Filling {
    loft: f32,
    height: Vec<f32>,
    cloth_normals: Vec<[f32; 3]>,
    coarse: Headroom,
    fine: Headroom,
    curvature: Vec<f32>,
}

/// The stencil and hinge list never change. A frame snapshot copies only fold blends.
#[derive(Debug, Clone)]
pub(super) struct SurfacePickWeights {
    loop_sub: Arc<Subdivision>,
    folded: Option<FoldedSurface>,
}

impl SurfacePickWeights {
    /// Maps a subdivided 3D vertex `v` back to coarse solver vertices & weights (`ClothSurface.ts:100-113`).
    pub fn influences(&self, v: usize, add: &mut dyn FnMut(u32, f32)) {
        let blend = self
            .folded
            .as_ref()
            .and_then(|f| f.smooth.get(v).copied())
            .unwrap_or(1.0);
        if let Some(ref f) = self.folded {
            if blend < 1.0 {
                if v < f.coarse_count {
                    add(v as u32, 1.0 - blend);
                } else {
                    let s0 = self.loop_sub.start[v] as usize;
                    add(self.loop_sub.source[s0], 0.5 * (1.0 - blend));
                    add(self.loop_sub.source[s0 + 1], 0.5 * (1.0 - blend));
                }
            }
        }
        if blend == 0.0 {
            return;
        }
        let s0 = self.loop_sub.start[v] as usize;
        let s1 = self.loop_sub.start[v + 1] as usize;
        for k in s0..s1 {
            add(self.loop_sub.source[k], self.loop_sub.weight[k] * blend);
        }
    }
}

/// 1:1 `ClothSurface` (`src/garment/ClothSurface.ts`).
#[derive(Debug, Clone)]
pub struct ClothSurface {
    pub cut: Cut,
    pub normal_of: Vec<u32>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub skin_joints: Vec<[u16; 4]>,
    pub skin_weights: Vec<[f32; 4]>,

    pub(super) pick_weights: SurfacePickWeights,
    filling: Option<Filling>,
    normal_index: Vec<u32>,
    cloth_index: Vec<u32>,
    spread: Option<Vec<[f32; 3]>>,
    thickness: f32,
}

impl ClothSurface {
    pub fn new(garment: &DraftedGarment, thickness: f32) -> Self {
        let count = garment.positions.len();
        let pressed: HashSet<u64> = garment
            .folds
            .iter()
            .filter(|f| f.angle != 0.0)
            .map(|f| edge_key(f.a, f.b))
            .collect();

        let next_corner = |i: usize| if i % 3 == 2 { i - 2 } else { i + 1 };
        let mut hinges: Vec<[u32; 4]> = Vec::new();
        let anchors: HashSet<usize> = garment
            .fasteners
            .iter()
            .flat_map(|f| [f.center as usize, f.button as usize])
            .collect();

        let loop_sub = build_subdivision(
            &garment.index,
            count,
            |i, j| {
                let a = garment.index[i];
                let b = garment.index[next_corner(i)];
                if !pressed.is_empty() {
                    hinges.push([
                        a,
                        b,
                        garment.index[next_corner(next_corner(i))],
                        garment.index[next_corner(j)],
                    ]);
                }
                garment.cut.index[i] != garment.cut.index[j] || pressed.contains(&edge_key(a, b))
            },
            |v| anchors.contains(&v),
        );

        let folded = if !hinges.is_empty() {
            Some(FoldedSurface::new(count, loop_sub.count, hinges))
        } else {
            None
        };

        let flat = build_subdivision(
            &garment.cut.index,
            garment.cut.vertex.len(),
            |_, _| false,
            |v| {
                let cv = garment.cut.vertex[v] as usize;
                loop_sub.start[cv + 1] - loop_sub.start[cv] == 1
            },
        );

        let mut whole: HashMap<u32, u64> = HashMap::new();
        for (corner, &v) in loop_sub.index.iter().enumerate() {
            if corner % 12 >= 9 || corner % 3 != 1 {
                continue;
            }
            let t = (corner / 12) * 3;
            let k = (corner % 12) / 3;
            whole.insert(
                v,
                edge_key(garment.index[t + k], garment.index[t + ((k + 1) % 3)]),
            );
        }
        let (normal_index, normal_count) =
            normal_groups(&loop_sub.index, loop_sub.count, |a, b| {
                (a.min(b) as usize) < count
                    && whole
                        .get(&a.max(b))
                        .map(|ek| pressed.contains(ek))
                        .unwrap_or(false)
            });

        let has_quilting = garment.sheet.quilting.is_some();
        let spread = if has_quilting {
            None
        } else {
            Some(vec![[0.0f32; 3]; count])
        };

        let mut uv_out = vec![[0.0f32; 2]; flat.count];
        if has_quilting {
            refine_2d(&flat, &garment.cut.uv, &mut uv_out);
        } else {
            let mut uv_spread = vec![[0.0f32; 2]; garment.cut.uv.len()];
            refine_2d(&flat, &garment.cut.uv, &mut uv_spread);
            for i in 0..garment.cut.uv.len() {
                uv_spread[i][0] = 2.0 * garment.cut.uv[i][0] - uv_spread[i][0];
                uv_spread[i][1] = 2.0 * garment.cut.uv[i][1] - uv_spread[i][1];
            }
            refine_2d(&flat, &uv_spread, &mut uv_out);
        }

        let (cut, normal_of) = split_cut(&flat.index, &uv_out, &loop_sub.index, &normal_index);

        let filling = garment.sheet.quilting.map(|q| Filling {
            loft: q.puff,
            curvature: vec![0.0; loop_sub.count],
            height: quilt_height(
                &cut,
                loop_sub.count,
                &garment.panel,
                &garment.sheet.outlines,
                q,
            ),
            cloth_normals: vec![[0.0; 3]; count],
            coarse: Headroom::new(count, q.puff, garment.cell),
            fine: Headroom::new(loop_sub.count, q.puff, garment.cell * 0.5),
        });

        let (skin_joints, skin_weights) = refine_skin(&loop_sub, &garment.joints, &garment.weights);

        Self {
            cut,
            normal_of,
            positions: vec![[0.0; 3]; loop_sub.count],
            normals: vec![[0.0; 3]; normal_count],
            skin_joints,
            skin_weights,
            pick_weights: SurfacePickWeights {
                loop_sub: Arc::new(loop_sub),
                folded,
            },
            filling,
            normal_index,
            cloth_index: garment.index.clone(),
            spread,
            thickness,
        }
    }

    #[inline]
    pub fn index(&self) -> &[u32] {
        &self.pick_weights.loop_sub.index
    }

    /// Maps a subdivided 3D vertex to the current solver vertices and weights.
    pub fn influences(&self, v: usize, add: &mut dyn FnMut(u32, f32)) {
        self.pick_weights.influences(v, add);
    }

    /// 1:1 `foldIds` (`ClothSurface.ts:123-138`): returns per-cut-vertex fold region IDs starting at `first_id`,
    /// or empty `Vec` when there are no split hard-crease normals.
    pub fn fold_ids(&self, first_id: f32) -> Vec<f32> {
        let normal_count = self.normals.len();
        if normal_count == self.pick_weights.loop_sub.count {
            return Vec::new();
        }
        let regions = normal_regions(&self.normal_index, normal_count);
        let mut ids: Vec<f32> = regions.iter().map(|&r| r as f32).collect();
        for (i, &n) in self.normal_of.iter().enumerate() {
            let v = self.cut.vertex[i] as usize;
            let ni = n as usize;
            if ni != v && regions[ni] == regions[v] {
                ids[v] = regions[v] as f32 - 0.5;
                ids[ni] = regions[ni] as f32 + 0.5;
            }
        }
        self.normal_of
            .iter()
            .map(|&n| first_id + ids[n as usize])
            .collect()
    }

    /// Updates subdivided `positions` and `normals` from `bodice_positions` (`solver_positions[..bodice_len]`),
    /// `body`, `touching` part masks, and `(has_board, stool_top)` (`ClothSurface.ts:211-222`).
    pub fn update(
        &mut self,
        bodice_positions: &[[f32; 3]],
        body: &BodyShape,
        touching: &[u32],
        has_board: bool,
        stool_top: f32,
    ) {
        if let Some(ref mut spread) = self.spread {
            let n = spread.len();
            refine_3d(&self.pick_weights.loop_sub, &bodice_positions[..n], spread);
            for i in 0..n {
                for k in 0..3 {
                    spread[i][k] = 2.0 * bodice_positions[i][k] - spread[i][k];
                }
            }
            refine_3d(&self.pick_weights.loop_sub, spread, &mut self.positions);
        } else {
            refine_3d(
                &self.pick_weights.loop_sub,
                bodice_positions,
                &mut self.positions,
            );
        }

        self.clear_body(body, touching);
        if let Some(ref mut folded) = self.pick_weights.folded {
            folded.constrain(
                bodice_positions,
                &self.pick_weights.loop_sub,
                &mut self.positions,
            );
        }
        if has_board && stool_top > 0.0 {
            self.clear_board(stool_top);
        }

        compute_grouped_normals(
            &self.positions,
            &self.pick_weights.loop_sub.index,
            &self.normal_index,
            &mut self.normals,
        );

        if self.filling.is_some() {
            self.puff(bodice_positions);
            compute_grouped_normals(
                &self.positions,
                &self.pick_weights.loop_sub.index,
                &self.normal_index,
                &mut self.normals,
            );
        }
    }

    fn clear_body(&mut self, body: &BodyShape, touching: &[u32]) {
        for v in 0..self.pick_weights.loop_sub.count {
            let mut parts = 0u32;
            let s0 = self.pick_weights.loop_sub.start[v] as usize;
            let s1 = self.pick_weights.loop_sub.start[v + 1] as usize;
            for k in s0..s1 {
                let src = self.pick_weights.loop_sub.source[k] as usize;
                if let Some(&mask) = touching.get(src) {
                    parts |= mask;
                }
            }
            if parts == 0 {
                continue;
            }
            let mut p = Vec3::from_array(self.positions[v]);
            for _ in 0..CLEAR_STEPS {
                if body.distance(p, parts) >= CLEARANCE {
                    break;
                }
                let (avg_d, slope) = body_gradient(body, p, parts);
                let len2 = slope.length_squared();
                if len2 <= 1e-12 {
                    break;
                }
                let depth = CLEARANCE - avg_d;
                p += slope * (depth / len2);
            }
            self.positions[v] = p.to_array();
        }
    }

    fn clear_board(&mut self, top: f32) {
        let radius = BOARD_ROUND + self.thickness;
        let project = |positions: &mut [[f32; 3]], indices: &[usize]| {
            let mut pt = Vec3::ZERO;
            for &idx in indices {
                pt += Vec3::from_array(positions[idx]);
            }
            pt /= indices.len() as f32;
            let dx = pt.x;
            let dy = pt.y - top + BOARD_HEIGHT * 0.5;
            let dz = pt.z - BOARD_Z;
            if dy.abs() >= BOARD_HEIGHT * 0.5 + self.thickness {
                return;
            }
            let a = dx.abs() - BOARD_WIDTH * 0.5 + BOARD_ROUND;
            let b = dy.abs() - BOARD_HEIGHT * 0.5 + BOARD_ROUND;
            let c = dz.abs() - BOARD_DEPTH * 0.5 + BOARD_ROUND;
            let mut slope = Vec3::new(a.max(0.0), b.max(0.0), c.max(0.0));
            let d = slope.length();
            if d >= radius {
                return;
            }
            if d > 0.0 {
                slope *= (radius - d) / d;
            } else {
                let nearest = a.max(b).max(c);
                if nearest == a {
                    slope.x = radius - nearest;
                } else if nearest == c {
                    slope.z = radius - nearest;
                } else {
                    slope.y = radius - nearest;
                }
            }
            slope.x *= dx.signum();
            slope.y *= dy.signum();
            slope.z *= dz.signum();
            for &idx in indices {
                positions[idx][0] += slope.x;
                positions[idx][1] += slope.y;
                positions[idx][2] += slope.z;
            }
        };

        for i in 0..self.positions.len() {
            project(&mut self.positions, &[i]);
        }
        let high = top + self.thickness;
        let low = top - BOARD_HEIGHT - self.thickness;
        for tri in self.pick_weights.loop_sub.index.chunks_exact(3) {
            let i = tri[0] as usize;
            let j = tri[1] as usize;
            let k = tri[2] as usize;
            let min_y = self.positions[i][1]
                .min(self.positions[j][1])
                .min(self.positions[k][1]);
            let max_y = self.positions[i][1]
                .max(self.positions[j][1])
                .max(self.positions[k][1]);
            if min_y >= high || max_y <= low {
                continue;
            }
            project(&mut self.positions, &[i, j]);
            project(&mut self.positions, &[j, k]);
            project(&mut self.positions, &[k, i]);
            project(&mut self.positions, &[i, j, k]);
        }
    }

    fn puff(&mut self, cloth: &[[f32; 3]]) {
        let Some(ref mut filling) = self.filling else {
            return;
        };
        let crowded = ROOMY / filling.loft.max(1e-6);
        compute_grouped_normals(
            cloth,
            &self.cloth_index,
            &self.cloth_index,
            &mut filling.cloth_normals,
        );
        filling
            .coarse
            .measure(cloth, &filling.cloth_normals, |_| true);

        let loop_sub = &self.pick_weights.loop_sub;
        let height = &filling.height;
        let coarse_curv = &filling.coarse.curvature;
        // Down jackets have no pressed folds, so `normals.len() == loop_sub.count`.
        filling.fine.measure(&self.positions, &self.normals, |v| {
            let s0 = loop_sub.start[v] as usize;
            let s1 = loop_sub.start[v + 1] as usize;
            for k in s0..s1 {
                if coarse_curv[loop_sub.source[k] as usize] > crowded {
                    return height[v] > 0.0;
                }
            }
            false
        });

        filling.curvature.fill(0.0);
        for tri in self.pick_weights.loop_sub.index.chunks_exact(3) {
            let a = tri[0] as usize;
            let b = tri[1] as usize;
            let c = tri[2] as usize;
            let sharpest = filling.fine.curvature[a]
                .max(filling.fine.curvature[b])
                .max(filling.fine.curvature[c])
                .max(pinch(&self.positions, &self.normals, a, b, c));
            filling.curvature[a] = filling.curvature[a].max(sharpest);
            filling.curvature[b] = filling.curvature[b].max(sharpest);
            filling.curvature[c] = filling.curvature[c].max(sharpest);
        }

        for v in 0..self.pick_weights.loop_sub.count {
            let h = filling.height[v];
            let ratio = (h * filling.curvature[v]) / ROOM_SHARE;
            let lift = h / (1.0 + ratio.powi(4)).powf(0.25);
            let n = self.normals[v];
            self.positions[v][0] += n[0] * lift;
            self.positions[v][1] += n[1] * lift;
            self.positions[v][2] += n[2] * lift;
        }
    }
}

/// Tetrahedral finite-difference SDF gradient (`bodyShape.ts:427-436`).
fn body_gradient(body: &BodyShape, p: Vec3, mask: u32) -> (f32, Vec3) {
    let h = 5e-4f32;
    let a = body.distance(p + Vec3::new(h, -h, -h), mask);
    let b = body.distance(p + Vec3::new(-h, -h, h), mask);
    let c = body.distance(p + Vec3::new(-h, h, -h), mask);
    let d = body.distance(p + Vec3::new(h, h, h), mask);
    let k = 1.0 / (4.0 * h);
    let grad = Vec3::new(
        (a - b - c + d) * k,
        (-a - b + c + d) * k,
        (-a + b - c + d) * k,
    );
    (0.25 * (a + b + c + d), grad)
}

fn split_cut(
    cut_index: &[u32],
    cut_uv: &[[f32; 2]],
    cloth_index: &[u32],
    normals: &[u32],
) -> (Cut, Vec<u32>) {
    let count = cut_uv.len();
    let mut vertex: Vec<Option<u32>> = vec![None; count];
    let mut normal_of: Vec<Option<u32>> = vec![None; count];
    let mut extra_uv: Vec<[f32; 2]> = Vec::new();
    let mut added: HashMap<(u32, u32), u32> = HashMap::new();
    let mut out_index = Vec::with_capacity(cut_index.len());

    for (corner, &v) in cut_index.iter().enumerate() {
        let vi = v as usize;
        let n = normals[corner];
        let c_vert = cloth_index[corner];
        if normal_of[vi].is_none() {
            vertex[vi] = Some(c_vert);
            normal_of[vi] = Some(n);
            out_index.push(v);
        } else if normal_of[vi] == Some(n) {
            out_index.push(v);
        } else {
            let new_id = *added.entry((v, n)).or_insert_with(|| {
                let id = vertex.len() as u32;
                extra_uv.push(cut_uv[vi]);
                vertex.push(Some(c_vert));
                normal_of.push(Some(n));
                id
            });
            out_index.push(new_id);
        }
    }

    let mut all_uv = cut_uv.to_vec();
    all_uv.extend_from_slice(&extra_uv);
    let final_vertex: Vec<u32> = vertex.into_iter().map(|v| v.unwrap_or(0)).collect();
    let final_normal_of: Vec<u32> = normal_of.into_iter().map(|n| n.unwrap_or(0)).collect();

    (
        Cut {
            vertex: final_vertex,
            index: out_index,
            uv: all_uv,
        },
        final_normal_of,
    )
}

/// 1:1 `pinch` (`ClothSurface.ts:319-329`): returns `1 / h_flip` for normal-offset triangle inversion.
fn pinch(positions: &[[f32; 3]], normals: &[[f32; 3]], a: usize, b: usize, c: usize) -> f32 {
    let pa = Vec3::from_array(positions[a]);
    let along_p = Vec3::from_array(positions[b]) - pa;
    let along_q = Vec3::from_array(positions[c]) - pa;
    let na = Vec3::from_array(normals[a]);
    let turn_p = Vec3::from_array(normals[b]) - na;
    let turn_q = Vec3::from_array(normals[c]) - na;

    let plane = along_p.cross(along_q);
    let s0 = plane.length_squared();
    if s0 <= 1e-20 {
        return 0.0;
    }
    let s1 = plane.dot(along_p.cross(turn_q)) + plane.dot(turn_p.cross(along_q));
    let s2 = plane.dot(turn_p.cross(turn_q));
    let disc = (s1 * s1 - 4.0 * s0 * s2).max(0.0);
    ((-s1 + disc.sqrt()) / (2.0 * s0)).max(0.0)
}

/// 1:1 `quiltHeight` (`ClothSurface.ts:369-383`).
fn quilt_height(
    cut: &Cut,
    count: usize,
    panel: &[u8],
    outlines: &[CutOutline],
    quilting: Quilting,
) -> Vec<f32> {
    let mut out = vec![f32::INFINITY; count];
    let mut done = vec![false; cut.vertex.len()];
    for (corner, &v) in cut.index.iter().enumerate() {
        let vi = v as usize;
        if done[vi] {
            continue;
        }
        done[vi] = true;
        let panel_idx = panel[corner / 12] as usize;
        let outline = &outlines[panel_idx];
        let uv = cut.uv[vi];
        let height = if let Some(q0) = outline.quilt {
            let rise = (outline_distance(&outline.points, uv[0], uv[1]) / SEAM_TAPER).min(1.0);
            let phase = (PI * (uv[1] - q0)) / quilting.spacing;
            quilting.puff * phase.sin().abs().sqrt() * rise * (2.0 - rise)
        } else {
            0.0
        };
        let cv = cut.vertex[vi] as usize;
        out[cv] = out[cv].min(height);
    }
    for v in &mut out {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    out
}

fn outline_distance(points: &[[f32; 2]], x: f32, y: f32) -> f32 {
    if points.is_empty() {
        return 0.0;
    }
    let mut d2 = f32::INFINITY;
    let n = points.len();
    let mut j = n - 1;
    for i in 0..n {
        let ux = points[i][0] - points[j][0];
        let uy = points[i][1] - points[j][1];
        let wx = x - points[j][0];
        let wy = y - points[j][1];
        let len2 = ux * ux + uy * uy;
        let t = if len2 > 1e-18 {
            ((wx * ux + wy * uy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = wx - t * ux;
        let dy = wy - t * uy;
        d2 = d2.min(dx * dx + dy * dy);
        j = i;
    }
    d2.sqrt()
}
