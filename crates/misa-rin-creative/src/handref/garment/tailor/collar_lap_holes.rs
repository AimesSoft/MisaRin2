//! 1:1 port of `src/garment/CollarFit.ts`, `src/garment/FrontLap.ts`,
//! `src/garment/Buttonholes.ts`, and `src/garment/BeltFit.ts`.
//!
//! - `CollarFit`: sews the middle layer of the 3D `96 × 17` thickened collar onto `stand_top` for solver
//!   simulation and deforms outer/inner/rim collar faces with local rotated frames each frame;
//! - `FrontLap`: lifts the upper overlapping coat front by `0.0045 m` and generates a 4-step `0.004 m`
//!   quarter-circle rolled edge tapered smoothly into the collar seam and under the belt;
//! - `Buttonholes`: cuts out 1-ring subdivided patches around all 7 shirt buttonhole centers, re-triangulates
//!   with 20-vertex stadium holes (`SLOT_RADIUS = 0.0013 m`) via `spade` CDT, and tracks button shank exits;
//! - `BeltFit`: binds `128 × 5` waist stations onto `ClothSurface`, relaxes center & up rings (24 passes),
//!   computes collision-free outward push (12 monotone passes), and lofts the 3D leather strap, keeper,
//!   horn buckle, prong, and cloth belt loops every frame.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI};

use glam::{DVec3, Mat3, Quat, Vec2, Vec3};

use crate::handref::garment::torso::{BodyShape, compute_vertex_normals};

use super::garment_mesh::{DraftedGarment, Lap, TETHER};
use super::panel_mesh::{Triangulation, bind_point, flatten, triangulate_points};
use super::placket_waist::{
    COLLAR_STIFFNESS, Fastener, SHANK_LENGTH, SHANK_RADIUS, SLOT_HALF, SLOT_RADIUS,
};
use super::specs::three_smoothstep;
use super::surface::ClothSurface;
use super::trims_belt::{
    BELT_ROWS, BELT_STATIONS, BeltMesh, COLLAR_AROUND, COLLAR_ROLL, COLLAR_ROW, SkinnedTrim,
    skin_weights_for_positions,
};

// ============================================================================
// 1:1 CollarFit (`src/garment/CollarFit.ts`)
// ============================================================================

#[derive(Debug, Clone)]
struct CollarFrame {
    at: Vec3,
    inverse: Quat,
    rotation: Quat,
}

#[derive(Debug, Clone)]
struct CollarSample {
    corners: [usize; 4],
    weights: [f32; 4],
    offset: Vec3,
}

#[derive(Debug, Clone)]
pub struct CollarFit {
    pub trim: SkinnedTrim,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub grid: Vec<u32>,
    pub rows: usize,
    frames: Vec<CollarFrame>,
    samples: Vec<CollarSample>,
}

impl CollarFit {
    pub fn new(trim: SkinnedTrim, seam: &[u32], cloth: &[[f32; 3]], cell: f32) -> Self {
        let count = (COLLAR_AROUND + 1) * COLLAR_ROW;
        let middle = |v: usize| -> Vec3 {
            let o = Vec3::from_array(trim.positions[v]);
            let inn = Vec3::from_array(trim.positions[v + count]);
            o.lerp(inn, 0.5)
        };

        let columns = seam.len().saturating_sub(1).max(1);
        let back = (COLLAR_AROUND / 2) * COLLAR_ROW;
        let depth = (middle(back).distance(middle(back + COLLAR_ROW - 1)) / cell)
            .round()
            .max(1.0) as usize;
        let rows = depth + 1;

        let at = |i: usize, j: usize| -> Vec3 {
            let x = (i as f32 / columns as f32) * COLLAR_AROUND as f32;
            let y = if j == 0 {
                0.0
            } else {
                COLLAR_ROLL as f32
                    + (j as f32 / depth as f32) * (COLLAR_ROW - 1 - COLLAR_ROLL) as f32
            };
            let y0 = y.floor() as usize;
            let y1 = (y.ceil() as usize).min(COLLAR_ROW - 1);
            let fy = y.fract();
            let sample_col = |c: usize| -> Vec3 {
                let c_clamped = c.min(COLLAR_AROUND);
                middle(c_clamped * COLLAR_ROW + y0).lerp(middle(c_clamped * COLLAR_ROW + y1), fy)
            };
            let x0 = x.floor() as usize;
            let x1 = (x.ceil() as usize).min(COLLAR_AROUND);
            sample_col(x0).lerp(sample_col(x1), x.fract())
        };

        let mut grid = Vec::with_capacity((columns + 1) * rows);
        let mut frames = Vec::with_capacity((columns + 1) * rows);
        let mut next = cloth.len() as u32;

        for i in 0..=columns {
            let root = seam[i];
            let shift = Vec3::from_array(cloth[root as usize]) - at(i, 0);
            for j in 0..=depth {
                if j == 0 {
                    grid.push(root);
                } else {
                    grid.push(next);
                    next += 1;
                }
                frames.push(CollarFrame {
                    at: at(i, j) + shift * (1.0 - j as f32 / depth as f32),
                    inverse: Quat::IDENTITY,
                    rotation: Quat::IDENTITY,
                });
            }
        }

        for i in 0..frames.len() {
            let q = Self::frame_orientation(&frames, rows, i);
            frames[i].inverse = q.inverse();
        }

        let samples: Vec<CollarSample> = trim
            .middle
            .iter()
            .enumerate()
            .map(|(k, &v_u16)| {
                let v = v_u16 as usize;
                let x = ((v / COLLAR_ROW) as f32 / COLLAR_AROUND as f32) * columns as f32;
                let row_rem = (v % COLLAR_ROW).saturating_sub(COLLAR_ROLL);
                let y = (row_rem as f32 / (COLLAR_ROW - 1 - COLLAR_ROLL) as f32) * depth as f32;
                let i = (x.floor() as usize).min(columns - 1);
                let j = (y.floor() as usize).min(depth - 1);
                let a = i * rows + j;
                let b = a + rows;
                let u = x - i as f32;
                let w = y - j as f32;
                let corners = [a, b, a + 1, b + 1];
                let weights = [(1.0 - u) * (1.0 - w), u * (1.0 - w), (1.0 - u) * w, u * w];
                let mut offset = Vec3::from_array(trim.positions[k]);
                let join = frames[i * rows].at.lerp(frames[(i + 1) * rows].at, u);
                offset += (join - middle(v - (v % COLLAR_ROW))) * (1.0 - y / depth as f32);
                for (l, &c) in corners.iter().enumerate() {
                    offset -= frames[c].at * weights[l];
                }
                CollarSample {
                    corners,
                    weights,
                    offset,
                }
            })
            .collect();

        let positions = trim.positions.clone();
        let normals = compute_vertex_normals(&positions, &trim.index);

        Self {
            trim,
            positions,
            normals,
            grid,
            rows,
            frames,
            samples,
        }
    }

    fn frame_orientation(frames: &[CollarFrame], rows: usize, k: usize) -> Quat {
        let j = k % rows;
        let next_col = if k + rows < frames.len() { k + rows } else { k };
        let prev_col = if k < rows { k } else { k - rows };
        let across = (frames[next_col].at - frames[prev_col].at).normalize_or(Vec3::X);
        let next_row = if j == rows - 1 { k } else { k + 1 };
        let prev_row = if j == 0 { k } else { k - 1 };
        let down_raw = frames[next_row].at - frames[prev_row].at;
        let normal = across.cross(down_raw).normalize_or(Vec3::Z);
        let down = normal.cross(across).normalize_or(Vec3::Y);
        Quat::from_mat3(&Mat3::from_cols(across, down, normal)).normalize()
    }

    pub fn influences(&self, trim_vertex: usize, add: &mut dyn FnMut(u32, f32)) {
        let s = &self.samples[trim_vertex];
        for (k, &corner) in s.corners.iter().enumerate() {
            add(self.grid[corner], s.weights[k]);
        }
    }

    /// 1:1 `CollarFit.sew` (`CollarFit.ts:76-130`): appends non-seam middle-grid vertices & ARAP-flattened
    /// triangles onto `garment` to create the unified solver mesh.
    pub fn sew(&self, garment: &DraftedGarment, body: &BodyShape) -> DraftedGarment {
        let rows = self.rows;
        let points_d: Vec<DVec3> = self.frames.iter().map(|f| f.at.as_dvec3()).collect();
        let extra: Vec<[f32; 3]> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(k, _)| k % rows != 0)
            .map(|(_, f)| f.at.to_array())
            .collect();
        let (extra_joints, extra_weights) = skin_weights_for_positions(&extra, body);

        let columns = self.grid.len() / rows - 1;
        let arc = |j: usize| -> f64 {
            let mut length = 0.0;
            let mut i = j;
            while i + rows < self.grid.len() {
                length += points_d[i].distance(points_d[i + rows]);
                i += rows;
            }
            length
        };
        let back = (columns / 2) * rows;
        let width = points_d[back].distance(points_d[back + rows - 1]).max(1e-6);
        let inner = arc(0);
        let angle = ((arc(rows - 1) - inner) / width).max(1e-4);

        let mut uv: Vec<f64> = Vec::with_capacity(self.grid.len() * 2);
        let mut triangles: Vec<u32> = Vec::new();
        for a in 0..self.grid.len() {
            let i = a / rows;
            let j = a % rows;
            let t = angle * (i as f64 / columns as f64 - 0.5);
            let radius = inner / angle + points_d[a - j].distance(points_d[a]);
            uv.push(radius * t.sin());
            uv.push(radius * t.cos());
            let b = a + rows;
            if b >= self.grid.len() || j == rows - 1 {
                continue;
            }
            let a32 = a as u32;
            let b32 = b as u32;
            if points_d[a].distance_squared(points_d[b + 1])
                < points_d[b].distance_squared(points_d[a + 1])
            {
                triangles.extend_from_slice(&[a32, b32, b32 + 1, a32, b32 + 1, a32 + 1]);
            } else {
                triangles.extend_from_slice(&[a32, b32, a32 + 1, a32 + 1, b32, b32 + 1]);
            }
        }

        let flat = flatten(
            &Triangulation {
                uv,
                triangles: triangles.clone(),
            },
            &points_d,
        );
        let flat_uv: Vec<[f32; 2]> = flat
            .chunks_exact(2)
            .map(|c| [c[0] as f32, c[1] as f32])
            .collect();

        let collar_panel_idx = garment
            .sheet
            .outlines
            .iter()
            .position(|o| o == &self.trim.outline)
            .unwrap_or(garment.panel_names.len()) as u8;

        let mut out = garment.clone();
        out.anchors.extend_from_slice(&extra);
        out.leash.extend(std::iter::repeat_n(TETHER, extra.len()));
        out.positions.extend_from_slice(&extra);
        out.index
            .extend(triangles.iter().map(|&v| self.grid[v as usize]));

        let cut_base = out.cut.vertex.len() as u32;
        out.cut.vertex.extend_from_slice(&self.grid);
        out.cut
            .index
            .extend(triangles.iter().map(|&v| cut_base + v));
        out.cut.uv.extend_from_slice(&flat_uv);

        out.gather.extend(std::iter::repeat_n(1.0, self.grid.len()));
        out.stiffness.extend(std::iter::repeat_n(
            COLLAR_STIFFNESS as f32,
            triangles.len() / 3,
        ));
        out.panel
            .extend(std::iter::repeat_n(collar_panel_idx, triangles.len() / 3));
        if out.panel_names.len() <= collar_panel_idx as usize {
            out.panel_names.push("collar".to_string());
        }
        out.pinned.extend(std::iter::repeat_n(false, extra.len()));
        out.cuff.extend(std::iter::repeat_n(false, extra.len()));
        out.clearance.extend(
            extra
                .iter()
                .map(|&p| body.distance(Vec3::from_array(p), body.all_mask)),
        );
        out.joints.extend_from_slice(&extra_joints);
        out.weights.extend_from_slice(&extra_weights);
        out
    }

    pub fn update(&mut self, solver_positions: &[[f32; 3]]) {
        for (k, f) in self.frames.iter_mut().enumerate() {
            let idx = self.grid[k] as usize;
            if idx < solver_positions.len() {
                f.at = Vec3::from_array(solver_positions[idx]);
            }
        }
        for k in 0..self.frames.len() {
            let q = Self::frame_orientation(&self.frames, self.rows, k);
            self.frames[k].rotation = (q * self.frames[k].inverse).normalize();
        }
        for (v, s) in self.samples.iter().enumerate() {
            let mut p = Vec3::ZERO;
            for i in 0..4 {
                let f = &self.frames[s.corners[i]];
                p += (f.rotation * s.offset + f.at) * s.weights[i];
            }
            self.positions[v] = p.to_array();
        }
        self.normals = compute_vertex_normals(&self.positions, &self.trim.index);
    }
}

// ============================================================================
// 1:1 FrontLap (`src/garment/FrontLap.ts`)
// ============================================================================

const LAP_THICKNESS: f32 = 0.0045;
const LAP_ROLL: f32 = 0.004;
const ROLL_STEPS: usize = 4;
const NECK_TAPER: f64 = 0.02;
const BELT_TAPER: f64 = 0.015;

#[derive(Debug, Clone, Copy)]
struct LapEdgeNode {
    vertex: usize,
    cloth: usize,
    before: usize,
    after: usize,
}

#[derive(Debug, Clone)]
pub struct FrontLap {
    pub index: Vec<u32>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub source: Vec<u32>,
    pub raised: Vec<f32>,
    edge: Vec<LapEdgeNode>,
}

impl FrontLap {
    pub fn new(lap: Lap, garment: &DraftedGarment, surface: &ClothSurface) -> Self {
        let path = shared_lap_edge(surface, &garment.panel, lap);
        let height_of = |cloth: usize| surface.positions[cloth][1] as f64;
        let neck = path
            .iter()
            .map(|&v| height_of(surface.cut.vertex[v] as usize))
            .fold(f64::NEG_INFINITY, f64::max);
        let belt_info = garment
            .belt
            .as_ref()
            .map(|b| (b.spec.height, b.spec.width * 0.5));
        let from_belt = |y: f64| -> f64 {
            belt_info
                .map(|(bh, hw)| (y - bh).abs() - hw)
                .unwrap_or(f64::INFINITY)
        };
        let full = |y: f64| -> f32 {
            (three_smoothstep(neck - y, 0.0, NECK_TAPER)
                * three_smoothstep(from_belt(y), 0.0, BELT_TAPER)) as f32
        };

        let row = ROLL_STEPS + 1;
        let base_cut_len = surface.cut.vertex.len();
        let mut raised = vec![0.0f32; base_cut_len + path.len() * row];

        for v in panel_cut_vertices(&surface.cut.index, &garment.panel, lap.upper) {
            let uv_v = surface.cut.uv[v];
            let mut dist = f32::INFINITY;
            for &e in &path {
                let uv_e = surface.cut.uv[e];
                dist = dist.min((uv_v[0] - uv_e[0]).hypot(uv_v[1] - uv_e[1]));
            }
            let falloff = 1.0
                - three_smoothstep(dist as f64, lap.width as f64, (2.0 * lap.width) as f64) as f32;
            raised[v] = falloff * full(height_of(surface.cut.vertex[v] as usize));
        }

        let edge: Vec<LapEdgeNode> = path
            .iter()
            .enumerate()
            .map(|(k, &vertex)| LapEdgeNode {
                vertex,
                cloth: surface.cut.vertex[vertex] as usize,
                before: surface.cut.vertex[path[k.saturating_sub(1)]] as usize,
                after: surface.cut.vertex[path[(k + 1).min(path.len() - 1)]] as usize,
            })
            .collect();

        let count = path.len() * row;
        for (k, &v) in path.iter().enumerate() {
            let r_val = raised[v];
            for j in 0..row {
                raised[base_cut_len + k * row + j] = r_val;
            }
        }
        let source: Vec<u32> = (0..count).map(|i| edge[i / row].cloth as u32).collect();
        let uv: Vec<[f32; 2]> = (0..count).map(|i| surface.cut.uv[path[i / row]]).collect();

        let mut index = Vec::with_capacity(path.len().saturating_sub(1) * ROLL_STEPS * 6);
        for k in 0..path.len().saturating_sub(1) {
            for j in 0..ROLL_STEPS {
                let a = (k * row + j) as u32;
                let b = a + row as u32;
                index.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
            }
        }

        let mut out = Self {
            index,
            positions: vec![[0.0; 3]; count],
            normals: vec![[0.0; 3]; count],
            uv,
            source,
            raised,
            edge,
        };
        out.update(surface);
        out
    }

    pub fn update(&mut self, surface: &ClothSurface) {
        let row = ROLL_STEPS + 1;
        for (k, node) in self.edge.iter().enumerate() {
            let origin = Vec3::from_array(surface.positions[node.cloth]);
            // On Coats without pressed folds, `normal_of` equals `cloth` index.
            let up = Vec3::from_array(surface.normals[surface.normal_of[node.vertex] as usize]);
            let along = Vec3::from_array(surface.positions[node.after])
                - Vec3::from_array(surface.positions[node.before]);
            let out_dir = along.cross(up).normalize_or_zero();
            let r_val = self.raised[node.vertex];
            for j in 0..=ROLL_STEPS {
                let angle = FRAC_PI_2 * (j as f32 / ROLL_STEPS as f32);
                let (sin_a, cos_a) = angle.sin_cos();
                let o = k * row + j;
                let pos = origin
                    + up * (LAP_THICKNESS * r_val * cos_a)
                    + out_dir * (LAP_ROLL * r_val * sin_a);
                let norm = (up * cos_a + out_dir * sin_a).normalize_or(up);
                self.positions[o] = pos.to_array();
                self.normals[o] = norm.to_array();
            }
        }
    }

    pub fn raise(&self, positions: &mut [[f32; 3]], normals: &[[f32; 3]], count: usize) {
        for v in 0..count.min(self.raised.len()).min(positions.len()) {
            let r = self.raised[v];
            if r > 0.0 {
                let lift = LAP_THICKNESS * r;
                positions[v][0] += normals[v][0] * lift;
                positions[v][1] += normals[v][1] * lift;
                positions[v][2] += normals[v][2] * lift;
            }
        }
    }
}

fn panel_cut_vertices(cut_index: &[u32], panel: &[u8], piece: usize) -> HashSet<usize> {
    let mut set = HashSet::new();
    for (corner, &v) in cut_index.iter().enumerate() {
        if panel[corner / 12] as usize == piece {
            set.insert(v as usize);
        }
    }
    set
}

fn shared_lap_edge(surface: &ClothSurface, panel: &[u8], lap: Lap) -> Vec<usize> {
    let below: HashSet<u32> = panel_cut_vertices(&surface.cut.index, panel, lap.under)
        .into_iter()
        .map(|v| surface.cut.vertex[v])
        .collect();

    let mut sides: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for (corner, &a_u32) in surface.cut.index.iter().enumerate() {
        if panel[corner / 12] as usize != lap.upper {
            continue;
        }
        let next_c = if corner % 3 == 2 {
            corner - 2
        } else {
            corner + 1
        };
        let a = a_u32 as usize;
        let b = surface.cut.index[next_c] as usize;
        if !below.contains(&surface.cut.vertex[a]) || !below.contains(&surface.cut.vertex[b]) {
            continue;
        }
        if sides.remove(&(b, a)).is_none() {
            sides.insert((a, b), (a, b));
        }
    }

    let mut next_map: HashMap<usize, usize> = HashMap::with_capacity(sides.len());
    let mut ends: HashSet<usize> = HashSet::with_capacity(sides.len());
    for &(a, b) in sides.values() {
        next_map.insert(a, b);
        ends.insert(b);
    }
    let Some(&start) = next_map.keys().find(|v| !ends.contains(v)) else {
        return Vec::new();
    };
    let mut path = vec![start];
    let mut cur = start;
    while let Some(&nxt) = next_map.get(&cur) {
        if path.len() > next_map.len() + 1 {
            break;
        }
        path.push(nxt);
        cur = nxt;
    }
    path
}

// ============================================================================
// 1:1 Buttonholes (`src/garment/Buttonholes.ts`)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct HoleBinding {
    a: usize,
    b: usize,
    c: usize,
    wa: f32,
    wb: f32,
    wc: f32,
}

#[derive(Debug, Clone)]
pub struct Buttonholes {
    pub index: Vec<u32>,
    pub uv: Vec<[f32; 2]>,
    pub source: Vec<u32>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,

    fasteners: Vec<Fastener>,
    buttons: Vec<u32>,
    exits: Vec<[f32; 3]>,
    axes: Vec<[f32; 3]>,
    bindings: Vec<HoleBinding>,
    patch_index: Vec<u32>,
    patch_outer: Vec<usize>,
    patch_positions: Vec<[f32; 3]>,
    patch_normals: Vec<[f32; 3]>,
}

fn buttonhole_rim() -> Vec<Vec2> {
    let mut rim = Vec::with_capacity(20);
    for side in [1.0f32, -1.0f32] {
        rim.push(Vec2::new(side * SLOT_RADIUS, 0.0));
        for i in 0..=8 {
            let a = (i as f32) * PI / 8.0;
            rim.push(Vec2::new(
                side * SLOT_RADIUS * a.cos(),
                side * (SLOT_HALF + SLOT_RADIUS * a.sin()),
            ));
        }
    }
    rim
}

fn is_clockwise_2d(poly: &[Vec2]) -> bool {
    let mut area = 0.0f32;
    let n = poly.len();
    for i in 0..n {
        let p = poly[i];
        let q = poly[(i + 1) % n];
        area += (q.x - p.x) * (q.y + p.y);
    }
    area > 0.0
}

impl Buttonholes {
    pub fn new(garment: &DraftedGarment, surface: &ClothSurface) -> Self {
        let rim = buttonhole_rim();
        let buttons = garment.buttons.clone();
        let fasteners = garment.fasteners.clone();

        struct RingPatch {
            edges: HashMap<u32, u32>,
            first_key: Option<u32>,
            faces: Vec<u32>,
        }
        let mut rings: HashMap<u32, RingPatch> = buttons
            .iter()
            .map(|&c| {
                (
                    c,
                    RingPatch {
                        edges: HashMap::new(),
                        first_key: None,
                        faces: Vec::new(),
                    },
                )
            })
            .collect();

        let mut index: Vec<u32> = Vec::with_capacity(surface.cut.index.len() + buttons.len() * 96);
        let mut uv: Vec<[f32; 2]> = Vec::with_capacity(buttons.len() * rim.len());
        let mut source: Vec<u32> = Vec::with_capacity(buttons.len() * rim.len());
        let mut bindings: Vec<HoleBinding> = Vec::with_capacity(buttons.len() * rim.len());

        let coarse_idx = &garment.cut.index;
        let fine_faces = &surface.cut.index;
        let fine_vertex = &surface.cut.vertex;
        let fine_uv_f64: Vec<f64> = surface
            .cut
            .uv
            .iter()
            .flat_map(|&[u, v]| [u as f64, v as f64])
            .collect();
        let uv_pt = |v: u32| Vec2::from_array(surface.cut.uv[v as usize]);

        for t in (0..coarse_idx.len()).step_by(3) {
            let mut hit_corner = None;
            for i in 0..3 {
                if rings.contains_key(&coarse_idx[t + i]) {
                    hit_corner = Some(i);
                    break;
                }
            }
            let Some(i) = hit_corner else {
                index.extend_from_slice(&fine_faces[4 * t..4 * t + 12]);
                continue;
            };
            let ring = rings.get_mut(&coarse_idx[t + i]).unwrap();
            ring.faces.extend_from_slice(&fine_faces[4 * t..4 * t + 12]);
            let a = (i + 1) % 3;
            let b = (i + 2) % 3;
            let mid = fine_faces[4 * t + 3 * a + 1];
            let ka = coarse_idx[t + a];
            if ring.first_key.is_none() {
                ring.first_key = Some(ka);
            }
            ring.edges.insert(ka, mid);
            ring.edges.insert(mid, coarse_idx[t + b]);
        }

        let start = index.len();
        for (i, &c) in buttons.iter().enumerate() {
            let ring = &rings[&c];
            let mut ids = vec![ring.first_key.expect("buttonhole ring must be non-empty")];
            while ids.len() < ring.edges.len() {
                let last = *ids.last().unwrap();
                ids.push(ring.edges[&last]);
            }
            let outline: Vec<Vec2> = ids.iter().map(|&v| uv_pt(v)).collect();
            let center = uv_pt(c);
            let above_cut = fine_vertex
                .iter()
                .position(|&cv| cv == fasteners[i].above)
                .unwrap() as u32;
            let below_cut = fine_vertex
                .iter()
                .position(|&cv| cv == fasteners[i].below)
                .unwrap() as u32;
            let along = (uv_pt(above_cut) - uv_pt(below_cut)).normalize_or(Vec2::Y);
            let across = Vec2::new(along.y, -along.x);

            let mut hole_pts = Vec::with_capacity(rim.len());
            for &r_pt in &rim {
                let p = center + across * r_pt.x + along * r_pt.y;
                let hit = bind_point(&ring.faces, &fine_uv_f64, p.x as f64, p.y as f64);
                bindings.push(HoleBinding {
                    a: fine_vertex[hit.a] as usize,
                    b: fine_vertex[hit.b] as usize,
                    c: fine_vertex[hit.c] as usize,
                    wa: hit.wa as f32,
                    wb: hit.wb as f32,
                    wc: hit.wc as f32,
                });
                ids.push((fine_vertex.len() + source.len()) as u32);
                source.push(fine_vertex[c as usize]);
                uv.push([p.x, p.y]);
                hole_pts.push(p);
            }

            let reverse = is_clockwise_2d(&outline);
            let mut flat_pts = Vec::with_capacity((outline.len() + hole_pts.len()) * 2);
            for pt in outline.iter().chain(hole_pts.iter()) {
                flat_pts.push(pt.x as f64);
                flat_pts.push(pt.y as f64);
            }
            let tri = triangulate_points(&flat_pts, outline.len(), "buttonhole", hole_pts.len());
            for t in tri.triangles.chunks_exact(3) {
                let a = ids[t[0] as usize];
                let b = ids[t[1] as usize];
                let d = ids[t[2] as usize];
                if reverse {
                    index.extend_from_slice(&[a, d, b]);
                } else {
                    index.extend_from_slice(&[a, b, d]);
                }
            }
        }

        let mut patch_outer: Vec<usize> = Vec::new();
        let patch_index: Vec<u32> = index[start..]
            .iter()
            .map(|&v| {
                let vi = v as usize;
                if vi >= fine_vertex.len() {
                    (vi - fine_vertex.len()) as u32
                } else {
                    let cloth_v = fine_vertex[vi] as usize;
                    let pos = patch_outer
                        .iter()
                        .position(|&ov| ov == cloth_v)
                        .unwrap_or_else(|| {
                            patch_outer.push(cloth_v);
                            patch_outer.len() - 1
                        });
                    (source.len() + pos) as u32
                }
            })
            .collect();

        let patch_len = source.len() + patch_outer.len();
        let hole_len = source.len();
        let btn_len = buttons.len();

        Self {
            index,
            uv,
            source,
            positions: vec![[0.0; 3]; hole_len],
            normals: vec![[0.0; 3]; hole_len],
            fasteners,
            buttons,
            exits: vec![[0.0; 3]; btn_len],
            axes: vec![[0.0, 0.0, 1.0]; btn_len],
            bindings,
            patch_index,
            patch_outer,
            patch_positions: vec![[0.0; 3]; patch_len],
            patch_normals: vec![[0.0; 3]; patch_len],
        }
    }

    pub fn update(&mut self, surface: &ClothSurface, open_buttons: &HashSet<u32>) {
        for (idx, b) in self.bindings.iter().enumerate() {
            let pa = Vec3::from_array(surface.positions[b.a]);
            let pb = Vec3::from_array(surface.positions[b.b]);
            let pc = Vec3::from_array(surface.positions[b.c]);
            let p = pa * b.wa + pb * b.wb + pc * b.wc;
            self.positions[idx] = p.to_array();
            self.patch_positions[idx] = p.to_array();
        }

        for (i, f) in self.fasteners.iter().enumerate() {
            let center = Vec3::from_array(surface.positions[f.center as usize]);
            let mut normal = Vec3::from_array(surface.normals[f.center as usize]);
            let along_raw = Vec3::from_array(surface.positions[f.above as usize])
                - Vec3::from_array(surface.positions[f.below as usize]);
            let across = along_raw.cross(normal).normalize_or(Vec3::X);
            let along = normal.cross(across).normalize_or(Vec3::Y);
            let mut p = Vec3::from_array(surface.positions[f.button as usize]);

            if open_buttons.contains(&f.button) {
                normal = Vec3::from_array(surface.normals[f.button as usize]);
                p += normal * SHANK_LENGTH;
            } else {
                let mut rel = p - center;
                rel -= normal * rel.dot(normal);
                let slide = rel.dot(along).clamp(-SLOT_HALF, SLOT_HALF);
                let mut lat = rel - along * slide;
                let max_lat = (SLOT_RADIUS - SHANK_RADIUS).max(0.0);
                let lat_len = lat.length();
                if lat_len > max_lat && lat_len > 1e-8 {
                    lat *= max_lat / lat_len;
                }
                p = center + along * slide + lat;
            }
            self.exits[i] = p.to_array();
            self.axes[i] = normal.to_array();
        }

        let hole_len = self.source.len();
        for (k, &v) in self.patch_outer.iter().enumerate() {
            self.patch_positions[hole_len + k] = surface.positions[v];
        }
        self.patch_normals = compute_vertex_normals(&self.patch_positions, &self.patch_index);
        self.normals
            .copy_from_slice(&self.patch_normals[..hole_len]);
    }

    pub fn place_buttons(&self, positions: &mut [[f32; 3]], normals: &mut [[f32; 3]]) {
        for (i, &v) in self.buttons.iter().enumerate() {
            let vi = v as usize;
            if vi < positions.len() {
                positions[vi] = self.exits[i];
                normals[vi] = self.axes[i];
            }
        }
    }
}

// ============================================================================
// 1:1 BeltFit (`src/garment/BeltFit.ts`)
// ============================================================================

const BELT_SURFACE_GAP: f32 = 5e-4;
const LINE_SMOOTHING: usize = 24;
const PUSH_SMOOTHING: usize = 12;

#[derive(Debug, Clone)]
struct BeltStation {
    seat: [Vec3; BELT_ROWS],
    center: Vec3,
    forward: Vec3,
    up: Vec3,
    out: Vec3,
    along: f32,
}

impl Default for BeltStation {
    fn default() -> Self {
        Self {
            seat: [Vec3::ZERO; BELT_ROWS],
            center: Vec3::ZERO,
            forward: Vec3::X,
            up: Vec3::Y,
            out: Vec3::Z,
            along: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BeltFit {
    pub mesh: BeltMesh,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    corners: Vec<[u32; 3]>,
    shares: Vec<[f32; 3]>,
    stations: Vec<BeltStation>,
}

impl BeltFit {
    pub fn new(mesh: BeltMesh, surface: &ClothSurface) -> Self {
        let (corners, shares) = bind_belt_to_surface(&mesh, surface.index(), &surface.positions);
        let n_verts = mesh.place.len();
        let mut fit = Self {
            mesh,
            positions: vec![[0.0; 3]; n_verts],
            normals: vec![[0.0; 3]; n_verts],
            corners,
            shares,
            stations: vec![BeltStation::default(); BELT_STATIONS],
        };
        fit.update(&surface.positions);
        fit
    }

    pub fn update(&mut self, surface_positions: &[[f32; 3]]) {
        for (k, st) in self.stations.iter_mut().enumerate() {
            st.center = Vec3::ZERO;
            for j in 0..BELT_ROWS {
                let idx = k * BELT_ROWS + j;
                let c = self.corners[idx];
                let s = self.shares[idx];
                let p = Vec3::from_array(surface_positions[c[0] as usize]) * s[0]
                    + Vec3::from_array(surface_positions[c[1] as usize]) * s[1]
                    + Vec3::from_array(surface_positions[c[2] as usize]) * s[2];
                st.seat[j] = p;
                st.center += p * (1.0 / BELT_ROWS as f32);
            }
            st.up = st.seat[BELT_ROWS - 1] - st.seat[0];
        }

        let mut centers: Vec<Vec3> = self.stations.iter().map(|s| s.center).collect();
        let mut ups: Vec<Vec3> = self.stations.iter().map(|s| s.up).collect();
        relax_ring(&mut centers);
        relax_ring(&mut ups);
        for k in 0..BELT_STATIONS {
            self.stations[k].center = centers[k];
            self.stations[k].up = ups[k];
        }

        for k in 0..BELT_STATIONS {
            let prev = centers[(k + BELT_STATIONS - 1) % BELT_STATIONS];
            let next = centers[(k + 1) % BELT_STATIONS];
            let forward = (next - prev).normalize_or(Vec3::X);
            let out = forward.cross(self.stations[k].up).normalize_or(Vec3::Z);
            let up = out.cross(forward).normalize_or(Vec3::Y);
            self.stations[k].forward = forward;
            self.stations[k].out = out;
            self.stations[k].up = up;
        }

        let needed: Vec<f32> = self
            .stations
            .iter()
            .map(|st| {
                let max_dot = st
                    .seat
                    .iter()
                    .map(|&p| (p - st.center).dot(st.out))
                    .fold(f32::NEG_INFINITY, f32::max);
                BELT_SURFACE_GAP + max_dot
            })
            .collect();
        let mut push = needed.clone();
        for _ in 0..PUSH_SMOOTHING {
            let prev = push.clone();
            for k in 0..BELT_STATIONS {
                let l = prev[(k + BELT_STATIONS - 1) % BELT_STATIONS];
                let r = prev[(k + 1) % BELT_STATIONS];
                push[k] = needed[k].max(0.25 * (l + 2.0 * prev[k] + r));
            }
        }
        for (k, st) in self.stations.iter_mut().enumerate() {
            st.center += st.out * push[k];
        }
        self.stations[0].along = 0.0;
        for k in 1..BELT_STATIONS {
            let d = self.stations[k]
                .center
                .distance(self.stations[k - 1].center);
            self.stations[k].along = self.stations[k - 1].along + d;
        }

        self.lay();
    }

    fn lay(&mut self) {
        let last = &self.stations[BELT_STATIONS - 1];
        let round = (last.along + last.center.distance(self.stations[0].center)).max(1e-6);

        for (v, &[at, along, across, up]) in self.mesh.place.iter().enumerate() {
            let s = (at - at.floor()) * round;
            let mut lo = 0usize;
            let mut hi = BELT_STATIONS;
            while hi - lo > 1 {
                let mid = (lo + hi) >> 1;
                if self.stations[mid].along <= s {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let a = &self.stations[lo];
            let b = &self.stations[(lo + 1) % BELT_STATIONS];
            let end_along = if hi == BELT_STATIONS { round } else { b.along };
            let span = (end_along - a.along).max(1e-6);
            let t = ((s - a.along) / span).clamp(0.0, 1.0);

            let mut pt = a.center.lerp(b.center, t);
            pt += a.forward.lerp(b.forward, t).normalize_or(a.forward) * along;
            pt += a.up.lerp(b.up, t).normalize_or(a.up) * across;
            pt += a.out.lerp(b.out, t).normalize_or(a.out) * up;
            self.positions[v] = pt.to_array();
        }
        self.normals = compute_vertex_normals(&self.positions, &self.mesh.index);
    }
}

fn relax_ring(ring: &mut [Vec3]) {
    let n = ring.len();
    let mut before = ring.to_vec();
    for _ in 0..LINE_SMOOTHING {
        before.copy_from_slice(ring);
        for k in 0..n {
            ring[k] = (before[k] * 2.0 + before[(k + n - 1) % n] + before[(k + 1) % n]) * 0.25;
        }
    }
}

fn bind_belt_to_surface(
    mesh: &BeltMesh,
    index: &[u32],
    positions: &[[f32; 3]],
) -> (Vec<[u32; 3]>, Vec<[f32; 3]>) {
    let height = mesh.spec.height as f32;
    let width = mesh.spec.width as f32;
    let mut near: Vec<usize> = (0..index.len())
        .step_by(3)
        .filter(|&t| (positions[index[t] as usize][1] - height).abs() < width)
        .collect();
    if near.is_empty() {
        near = (0..index.len()).step_by(3).collect();
    }

    let mut corners = Vec::with_capacity(mesh.seat.len());
    let mut shares = Vec::with_capacity(mesh.seat.len());
    for &s_pt in &mesh.seat {
        let target = Vec3::from_array(s_pt);
        let mut best_d2 = f32::INFINITY;
        let mut best_c = [0u32; 3];
        let mut best_bary = [1.0f32, 0.0, 0.0];
        for &t in &near {
            let ia = index[t];
            let ib = index[t + 1];
            let ic = index[t + 2];
            let a = Vec3::from_array(positions[ia as usize]);
            let b = Vec3::from_array(positions[ib as usize]);
            let c = Vec3::from_array(positions[ic as usize]);
            let (closest, bary) = closest_point_on_triangle(target, a, b, c);
            let d2 = closest.distance_squared(target);
            if d2 < best_d2 {
                best_d2 = d2;
                best_c = [ia, ib, ic];
                best_bary = bary;
            }
        }
        corners.push(best_c);
        shares.push(best_bary);
    }
    (corners, shares)
}

/// Exact closest point & barycentric coordinates on 3D triangle `(a, b, c)` (Ericson, Real-Time Collision Detection).
pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, [f32; 3]) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-12);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-12);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-12);
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }

    let denom = 1.0 / (va + vb + vc).max(1e-12);
    let v = vb * denom;
    let w = vc * denom;
    let u = 1.0 - v - w;
    (a + ab * v + ac * w, [u, v, w])
}
