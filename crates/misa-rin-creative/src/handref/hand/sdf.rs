use glam::{Mat3, Mat4, Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::asset::{HandAsset, SkinnedHandMesh};
use super::rig::{CHILD, RestRig};
use crate::handref::types::HAND_JOINT_COUNT;

// ───────────────────────────── Girth Measurement ─────────────────────────────

/// Cross-section girth measurements (meters) for one bone segment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Girth {
    pub start: f32,
    pub end: f32,
    pub thickness: f32,
    pub reach: f32,
}

fn quantile(mut values: Vec<f32>, q: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let idx = ((q * (values.len() - 1) as f32).floor() as usize).min(values.len() - 1);
    values[idx]
}

/// Measure per-joint segment girth from the base realistic hand mesh.
pub fn measure_girth(asset: &HandAsset) -> [Girth; HAND_JOINT_COUNT] {
    let mut local: [Vec<Vec3>; HAND_JOINT_COUNT] = std::array::from_fn(|_| Vec::new());
    for (v, &p) in asset.mesh.positions.iter().enumerate() {
        let j = asset.mesh.skin_joints[v][0] as usize;
        if j < HAND_JOINT_COUNT {
            local[j].push(asset.rig.bone_inverses[j].transform_point3(p));
        }
    }
    let mut out = [Girth::default(); HAND_JOINT_COUNT];
    for j in 0..HAND_JOINT_COUNT {
        let child = CHILD[j];
        if child < 0 || local[j].is_empty() {
            continue;
        }
        let length = asset.rig.local_offsets[child as usize].length();
        let half_spread = |axis_x: bool, from: f32, to: f32| -> f32 {
            let vals: Vec<f32> = local[j]
                .iter()
                .filter(|p| -p.z >= from * length && -p.z <= to * length)
                .map(|p| if axis_x { p.x } else { p.y })
                .collect();
            (quantile(vals.clone(), 0.95) - quantile(vals, 0.05)) * 0.5
        };
        let z_vals: Vec<f32> = local[j].iter().map(|p| -p.z).collect();
        out[j] = Girth {
            start: half_spread(true, 0.4, 0.6),
            end: half_spread(true, 0.7, 0.9),
            thickness: half_spread(false, 0.4, 0.9),
            reach: quantile(z_vals, 0.995),
        };
    }
    out
}

// ───────────────────────────── SDF & Surface Nets ─────────────────────────────

#[inline]
pub(super) fn sign_zero(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

#[inline]
pub(super) fn smoothstep(x: f32, min: f32, max: f32) -> f32 {
    if x <= min {
        return 0.0;
    }
    if x >= max {
        return 1.0;
    }
    let t = (x - min) / (max - min);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(super) fn round_cone(px: f32, py: f32, pz: f32, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    let bax = b.x - a.x;
    let bay = b.y - a.y;
    let baz = b.z - a.z;
    let l2 = bax * bax + bay * bay + baz * baz;
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pax = px - a.x;
    let pay = py - a.y;
    let paz = pz - a.z;
    let y = pax * bax + pay * bay + paz * baz;
    let z = y - l2;
    let qx = pax * l2 - bax * y;
    let qy = pay * l2 - bay * y;
    let qz = paz * l2 - baz * y;
    let x2 = qx * qx + qy * qy + qz * qz;
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = sign_zero(rr) * rr * rr * x2;
    if sign_zero(z) * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if sign_zero(y) * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).max(0.0).sqrt() + y * rr) * il2 - r1
}

#[inline]
pub(super) fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
pub(super) fn smooth_intersect(a: f32, b: f32, k: f32) -> f32 {
    -smooth_union(-a, -b, k)
}

#[inline]
pub(super) fn round_box(x: f32, y: f32, z: f32, hx: f32, hy: f32, hz: f32, r: f32) -> f32 {
    let qx = x.abs() - hx + r;
    let qy = y.abs() - hy + r;
    let qz = z.abs() - hz + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    let oz = qz.max(0.0);
    let outside = (ox * ox + oy * oy + oz * oz).sqrt();
    outside + qx.max(qy).max(qz).min(0.0) - r
}

#[inline]
pub(super) fn triangle_2d(px: f32, py: f32, a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let edge = |p0: Vec2, p1: Vec2| -> (f32, f32) {
        let ex = p1.x - p0.x;
        let ey = p1.y - p0.y;
        let vx = px - p0.x;
        let vy = py - p0.y;
        let t = ((vx * ex + vy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let qx = vx - ex * t;
        let qy = vy - ey * t;
        (qx * qx + qy * qy, vx * ey - vy * ex)
    };
    let s = sign_zero((b.x - a.x) * (a.y - c.y) - (b.y - a.y) * (a.x - c.x));
    let (d0, c0) = edge(a, b);
    let (d1, c1) = edge(b, c);
    let (d2, c2) = edge(c, a);
    let dist_sq = d0.min(d1).min(d2);
    let inside = (s * c0).min(s * c1).min(s * c2);
    -dist_sq.sqrt() * sign_zero(inside)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Aabb3 {
    pub(super) min: Vec3,
    pub(super) max: Vec3,
}

impl Aabb3 {
    pub(super) fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    pub(super) fn around(center: Vec3, r: f32) -> Self {
        Self {
            min: center - Vec3::splat(r),
            max: center + Vec3::splat(r),
        }
    }

    pub(super) fn from_points(pts: &[Vec3]) -> Self {
        let mut b = Self::empty();
        for &p in pts {
            b.min = b.min.min(p);
            b.max = b.max.max(p);
        }
        b
    }

    pub(super) fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub(super) fn expand(self, r: f32) -> Self {
        Self {
            min: self.min - Vec3::splat(r),
            max: self.max + Vec3::splat(r),
        }
    }
}

struct SurfaceMesh {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    indices: Vec<u32>,
}

const CUBE_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

fn surface_nets<F: Fn(f32, f32, f32) -> f32>(field: &F, bounds: Aabb3, cell: f32) -> SurfaceMesh {
    let origin = bounds.min - Vec3::splat(cell);
    let size = (bounds.max + Vec3::splat(cell)) - origin;
    let nx = (size.x / cell).ceil() as usize + 1;
    let ny = (size.y / cell).ceil() as usize + 1;
    let nz = (size.z / cell).ceil() as usize + 1;
    let n = [nx, ny, nz];
    let at = |i: usize, j: usize, k: usize| -> usize { i + nx * (j + ny * k) };

    let mut values = vec![0.0f32; nx * ny * nz];
    for k in 0..nz {
        let z = origin.z + k as f32 * cell;
        for j in 0..ny {
            let y = origin.y + j as f32 * cell;
            let row = at(0, j, k);
            for i in 0..nx {
                values[row + i] = field(origin.x + i as f32 * cell, y, z);
            }
        }
    }

    let cx = nx - 1;
    let cy = ny - 1;
    let cz = nz - 1;
    let cell_at = |i: usize, j: usize, k: usize| -> usize { i + cx * (j + cy * k) };
    let mut cell_vertex = vec![-1i32; cx * cy * cz];
    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut corner = [0.0f32; 8];
    let eps = cell * 0.25;

    for k in 0..cz {
        for j in 0..cy {
            for i in 0..cx {
                let mut inside = 0u32;
                for c in 0..8 {
                    let v = values[at(i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1))];
                    corner[c] = v;
                    if v < 0.0 {
                        inside += 1;
                    }
                }
                if inside == 0 || inside == 8 {
                    continue;
                }

                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                let mut sz = 0.0f32;
                let mut count = 0.0f32;
                for &(a, b) in &CUBE_EDGES {
                    if (corner[a] < 0.0) == (corner[b] < 0.0) {
                        continue;
                    }
                    let t = corner[a] / (corner[a] - corner[b]);
                    sx += (a & 1) as f32 + ((b & 1) as f32 - (a & 1) as f32) * t;
                    sy +=
                        ((a >> 1) & 1) as f32 + (((b >> 1) & 1) as f32 - ((a >> 1) & 1) as f32) * t;
                    sz +=
                        ((a >> 2) & 1) as f32 + (((b >> 2) & 1) as f32 - ((a >> 2) & 1) as f32) * t;
                    count += 1.0;
                }

                let mut x = origin.x + (i as f32 + sx / count) * cell;
                let mut y = origin.y + (j as f32 + sy / count) * cell;
                let mut z = origin.z + (k as f32 + sz / count) * cell;

                let mut gx = field(x + eps, y, z) - field(x - eps, y, z);
                let mut gy = field(x, y + eps, z) - field(x, y - eps, z);
                let mut gz = field(x, y, z + eps) - field(x, y, z - eps);
                let g2 = gx * gx + gy * gy + gz * gz;
                if g2 > 0.0 {
                    let step = (field(x, y, z) * 2.0 * eps) / g2;
                    x -= gx * step;
                    y -= gy * step;
                    z -= gz * step;
                    gx = field(x + eps, y, z) - field(x - eps, y, z);
                    gy = field(x, y + eps, z) - field(x, y - eps, z);
                    gz = field(x, y, z + eps) - field(x, y, z - eps);
                }
                let gl = (gx * gx + gy * gy + gz * gz).sqrt();
                let inv_gl = if gl > 1e-12 { 1.0 / gl } else { 1.0 };
                cell_vertex[cell_at(i, j, k)] = positions.len() as i32;
                positions.push(Vec3::new(x, y, z));
                normals.push(Vec3::new(gx * inv_gl, gy * inv_gl, gz * inv_gl));
            }
        }
    }

    let mut indices: Vec<u32> = Vec::new();
    const QUAD_OFFSETS: [(isize, isize); 4] = [(-1, -1), (0, -1), (0, 0), (-1, 0)];
    for axis in 0..3 {
        let u = (axis + 1) % 3;
        let w = (axis + 2) % 3;
        let mut step = [0usize; 3];
        step[axis] = 1;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = [i, j, k];
                    if c[axis] + 1 >= n[axis]
                        || c[u] == 0
                        || c[w] == 0
                        || c[u] >= n[u] - 1
                        || c[w] >= n[w] - 1
                    {
                        continue;
                    }
                    let v0 = values[at(i, j, k)];
                    let v1 = values[at(i + step[0], j + step[1], k + step[2])];
                    if (v0 < 0.0) == (v1 < 0.0) {
                        continue;
                    }
                    let mut quad = [0u32; 4];
                    let mut valid = true;
                    for (qi, &(du, dw)) in QUAD_OFFSETS.iter().enumerate() {
                        let mut q = [i as isize, j as isize, k as isize];
                        q[u] += du;
                        q[w] += dw;
                        let vid = cell_vertex[cell_at(q[0] as usize, q[1] as usize, q[2] as usize)];
                        if vid < 0 {
                            valid = false;
                            break;
                        }
                        quad[qi] = vid as u32;
                    }
                    if !valid {
                        continue;
                    }
                    let [a, b, cc, d] = if v0 < 0.0 {
                        quad
                    } else {
                        [quad[0], quad[3], quad[2], quad[1]]
                    };
                    let diag_ac = positions[a as usize].distance_squared(positions[cc as usize]);
                    let diag_bd = positions[b as usize].distance_squared(positions[d as usize]);
                    if diag_ac <= diag_bd {
                        indices.extend_from_slice(&[a, b, cc, a, cc, d]);
                    } else {
                        indices.extend_from_slice(&[a, b, d, b, cc, d]);
                    }
                }
            }
        }
    }

    SurfaceMesh {
        positions,
        normals,
        indices,
    }
}

// ───────────────────────────── Shared SDF Part Utilities ─────────────────────────────

pub(super) type SkinFn = Box<dyn Fn(Vec3) -> ([u16; 4], [f32; 4]) + Send + Sync>;
pub(super) type FieldFn = Box<dyn Fn(f32, f32, f32) -> f32 + Send + Sync>;

pub(super) struct SdfPart {
    pub(super) field: FieldFn,
    pub(super) bounds: Aabb3,
    pub(super) cell: f32,
    pub(super) frame: Mat4,
    pub(super) skin: SkinFn,
    pub(super) color: Option<[f32; 3]>,
}

#[derive(Clone, Copy)]
pub(super) struct Metacarpal {
    pub(super) meta: usize,
    pub(super) heel: Vec3,
    pub(super) head: Vec3,
}

pub(super) fn rest_frame(rig: &RestRig, joint: usize) -> Mat4 {
    rig.bone_inverses[joint].inverse()
}

pub(super) fn rigid_part(
    rig: &RestRig,
    joint: usize,
    field: FieldFn,
    bounds: Aabb3,
    cell: f32,
    color: Option<[f32; 3]>,
) -> SdfPart {
    let j = joint as u16;
    SdfPart {
        field,
        bounds,
        cell,
        frame: rest_frame(rig, joint),
        skin: Box::new(move |_| ([j, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])),
        color,
    }
}

pub(super) fn distance_to_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let denom = ab.length_squared();
    let t = if denom > 1e-12 {
        ((p - a).dot(ab) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * t)
}

pub(super) fn eval_palm_skin(
    p: Vec3,
    bones: &[Metacarpal; 4],
    falloff: f32,
) -> ([u16; 4], [f32; 4]) {
    let mut dists = [0.0f32; 4];
    let mut nearest = f32::INFINITY;
    for i in 0..4 {
        dists[i] = distance_to_segment(p, bones[i].heel, bones[i].head);
        nearest = nearest.min(dists[i]);
    }
    let mut ws = [0.0f32; 4];
    let mut sum = 0.0f32;
    let inv_f = 1.0 / falloff;
    for i in 0..4 {
        let d = (dists[i] - nearest) * inv_f;
        ws[i] = (-d * d).exp();
        sum += ws[i];
    }
    let mut js = [0u16; 4];
    let inv_s = if sum > 0.0 { 1.0 / sum } else { 1.0 };
    for i in 0..4 {
        js[i] = bones[i].meta as u16;
        ws[i] *= inv_s;
    }
    (js, ws)
}

pub(super) fn blend_skin(
    from: ([u16; 4], [f32; 4]),
    to_joint: u16,
    t: f32,
) -> ([u16; 4], [f32; 4]) {
    let mut pairs: Vec<(u16, f32)> = Vec::with_capacity(5);
    let omt = 1.0 - t;
    for k in 0..4 {
        let w = from.1[k] * omt;
        if w > 0.0 {
            if let Some(slot) = pairs.iter_mut().find(|(j, _)| *j == from.0[k]) {
                slot.1 += w;
            } else {
                pairs.push((from.0[k], w));
            }
        }
    }
    if t > 0.0 {
        if let Some(slot) = pairs.iter_mut().find(|(j, _)| *j == to_joint) {
            slot.1 += t;
        } else {
            pairs.push((to_joint, t));
        }
    }
    pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
    pairs.truncate(4);
    let sum: f32 = pairs.iter().map(|(_, w)| *w).sum();
    let mut js = [0u16; 4];
    let mut ws = [0.0f32; 4];
    let inv = if sum > 0.0 { 1.0 / sum } else { 1.0 };
    for (k, &(j, w)) in pairs.iter().enumerate() {
        js[k] = j;
        ws[k] = w * inv;
    }
    (js, ws)
}

pub(super) fn merge_parts(parts: Vec<SdfPart>) -> SkinnedHandMesh {
    let colored = parts.iter().all(|p| p.color.is_some());

    #[cfg(not(target_family = "wasm"))]
    let meshed: Vec<SurfaceMesh> = parts
        .par_iter()
        .map(|part| surface_nets(&part.field, part.bounds, part.cell))
        .collect();
    #[cfg(target_family = "wasm")]
    let meshed: Vec<SurfaceMesh> = parts
        .iter()
        .map(|part| surface_nets(&part.field, part.bounds, part.cell))
        .collect();

    let total_verts: usize = meshed.iter().map(|m| m.positions.len()).sum();
    let total_indices: usize = meshed.iter().map(|m| m.indices.len()).sum();
    let mut positions = Vec::with_capacity(total_verts);
    let mut normals = Vec::with_capacity(total_verts);
    let mut colors = if colored {
        Some(Vec::with_capacity(total_verts))
    } else {
        None
    };
    let mut skin_joints = Vec::with_capacity(total_verts);
    let mut skin_weights = Vec::with_capacity(total_verts);
    let mut indices = Vec::with_capacity(total_indices);

    let mut vertex_base = 0u32;
    for (part, mesh) in parts.iter().zip(meshed.iter()) {
        let rot = Mat3::from_mat4(part.frame);
        for v in 0..mesh.positions.len() {
            let p_local = mesh.positions[v];
            let (js, ws) = (part.skin)(p_local);
            skin_joints.push(js);
            skin_weights.push(ws);
            positions.push(part.frame.transform_point3(p_local));
            normals.push((rot * mesh.normals[v]).normalize_or_zero());
            if let (Some(cols), Some(c)) = (&mut colors, part.color) {
                cols.push(c);
            }
        }
        for &idx in &mesh.indices {
            indices.push(idx + vertex_base);
        }
        vertex_base += mesh.positions.len() as u32;
    }

    SkinnedHandMesh {
        positions,
        normals,
        colors,
        skin_joints,
        skin_weights,
        indices,
        morph_positions: None,
        morph_normals: None,
    }
}
