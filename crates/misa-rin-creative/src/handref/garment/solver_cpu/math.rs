//! 几何距离、射线穿刺、空间哈希网格、定点累加与坐板碰撞纯函数。

use super::{
    EDGE_EDGE_BIT, FLAG_CROWDED, FLAG_TANGLED, GRID_HEADERS, GRID_TABLE_SIZE, GapResult, HitResult,
    MoveVec, PARALLEL_SIN,
};
use crate::handref::garment::torso::{BOARD_DEPTH, BOARD_HEIGHT, BOARD_ROUND, BOARD_WIDTH};
use glam::{IVec3, Vec3, Vec4};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

// ============================================================================
// 6. 几何、空间哈希与定点累加纯函数（1:1 contactGeometry.wgsl / contactFind.wgsl / support.wgsl）
// ============================================================================

#[inline]
pub(super) fn limit_vec(v: Vec3, lim: f32) -> Vec3 {
    let l = v.length();
    if l > lim && l > 1e-9 {
        v * (lim / l)
    } else {
        v
    }
}

#[inline]
pub(super) fn within_sphere(p: Vec3, center: Vec3, radius: f32) -> Vec3 {
    let away = p - center;
    center + away * (radius / away.length().max(1e-12)).min(1.0)
}

#[inline]
pub(super) fn cell_of(p: Vec3, size: f32) -> IVec3 {
    IVec3::new(
        (p.x / size).floor() as i32,
        (p.y / size).floor() as i32,
        (p.z / size).floor() as i32,
    )
}

#[inline]
pub(super) fn bucket_of(c: IVec3) -> usize {
    let h = (c.x as u32).wrapping_mul(92_837_111)
        ^ (c.y as u32).wrapping_mul(689_287_499)
        ^ (c.z as u32).wrapping_mul(283_923_481);
    (h as usize) & (GRID_TABLE_SIZE - 1)
}

#[inline]
pub(super) fn neighbor_offset(k: u32) -> IVec3 {
    IVec3::new(
        (k % 3) as i32 - 1,
        ((k / 3) % 3) as i32 - 1,
        (k / 9) as i32 - 1,
    )
}

#[inline]
pub(super) fn enroll_grid(grid: &[AtomicU32], item: usize, cell: IVec3, radius: f32) {
    let bucket = bucket_of(cell);
    let prev = grid[bucket].swap((item + 1) as u32, Ordering::Relaxed);
    grid[GRID_HEADERS + item].store(prev, Ordering::Relaxed);
    if radius > 0.0 {
        grid[GRID_TABLE_SIZE + bucket].fetch_max(radius.to_bits(), Ordering::Relaxed);
    }
}

#[inline]
pub(super) fn first_in_grid(grid: &[AtomicU32], cell: IVec3) -> u32 {
    grid[bucket_of(cell)].load(Ordering::Relaxed)
}

#[inline]
pub(super) fn next_of_grid(grid: &[AtomicU32], n: u32) -> u32 {
    grid[GRID_HEADERS + (n - 1) as usize].load(Ordering::Relaxed)
}

#[inline]
pub(super) fn in_reach_grid(
    grid: &[AtomicU32],
    center: Vec3,
    cell: IVec3,
    size: f32,
    radius: f32,
) -> bool {
    let cell_center = (cell.as_vec3() + Vec3::splat(0.5)) * size;
    let d = ((center - cell_center).abs() - Vec3::splat(0.5 * size)).max(Vec3::ZERO);
    let max_r = f32::from_bits(grid[GRID_TABLE_SIZE + bucket_of(cell)].load(Ordering::Relaxed));
    let reach = radius + max_r;
    d.length_squared() <= reach * reach
}

#[inline]
pub(super) fn near_ball(own: [f32; 4], ball: [f32; 4], reach: f32, cell: IVec3, size: f32) -> bool {
    let bc = Vec3::new(ball[0], ball[1], ball[2]);
    let d = Vec3::new(own[0], own[1], own[2]) - bc;
    let far = own[3] + ball[3] + reach;
    d.length_squared() <= far * far && cell_of(bc, size) == cell
}

#[inline]
pub(super) fn is_crowded(flags: &[AtomicU32], v: usize) -> bool {
    (flags[v].load(Ordering::Relaxed) & FLAG_CROWDED) != 0
}

#[inline]
pub(super) fn is_tangled(flags: &[AtomicU32], v: usize) -> bool {
    (flags[v].load(Ordering::Relaxed) & FLAG_TANGLED) != 0
}

#[inline]
pub(super) fn apart_move(moves: &[MoveVec], a: usize, b: usize) -> f32 {
    let p = moves[a].own;
    let q = moves[b].own;
    moves[a].led.distance(moves[b].led) + p.distance(q).max(p.length().max(q.length()))
}

#[inline]
pub(super) fn decode_contact(raw: [u32; 4]) -> ([usize; 4], bool) {
    let edge_edge = (raw[0] & EDGE_EDGE_BIT) != 0;
    (
        [
            (raw[0] & !EDGE_EDGE_BIT) as usize,
            raw[1] as usize,
            raw[2] as usize,
            raw[3] as usize,
        ],
        edge_edge,
    )
}

#[inline]
pub(super) fn accumulate_fixed(sum: &[AtomicI32], v: usize, by: Vec3, unit: f32) {
    let qx = (by.x * unit).round() as i32;
    let qy = (by.y * unit).round() as i32;
    let qz = (by.z * unit).round() as i32;
    let base = v * 4;
    sum[base].fetch_add(qx, Ordering::Relaxed);
    sum[base + 1].fetch_add(qy, Ordering::Relaxed);
    sum[base + 2].fetch_add(qz, Ordering::Relaxed);
    sum[base + 3].fetch_add(1, Ordering::Relaxed);
}

#[inline]
pub(super) fn collect_fixed_mut(sum: &mut [AtomicI32], v: usize, unit: f32) -> Vec3 {
    let base = v * 4;
    let n = std::mem::replace(sum[base + 3].get_mut(), 0);
    if n == 0 {
        *sum[base].get_mut() = 0;
        *sum[base + 1].get_mut() = 0;
        *sum[base + 2].get_mut() = 0;
        return Vec3::ZERO;
    }
    let qx = std::mem::replace(sum[base].get_mut(), 0) as f32;
    let qy = std::mem::replace(sum[base + 1].get_mut(), 0) as f32;
    let qz = std::mem::replace(sum[base + 2].get_mut(), 0) as f32;
    Vec3::new(qx, qy, qz) / (unit * (n.max(1) as f32))
}

#[inline]
pub(super) fn face_gap(p: Vec3, a: Vec3, b: Vec3, c: Vec3, inside: bool) -> GapResult {
    let u = b - a;
    let v = c - a;
    let w = p - a;
    let n = u.cross(v);
    let l = n.length();
    if l < 1e-9 {
        return GapResult::default();
    }
    let normal = n / l;
    let beta = w.cross(v).dot(normal) / l;
    let gamma = u.cross(w).dot(normal) / l;
    GapResult {
        normal,
        distance: w.dot(normal),
        weight: Vec4::new(1.0, beta + gamma - 1.0, -beta, -gamma),
        valid: !inside || (beta >= 0.0 && gamma >= 0.0 && beta + gamma <= 1.0),
    }
}

#[inline]
pub(super) fn edge_gap(a: Vec3, b: Vec3, p: Vec3, q: Vec3, inside: bool) -> GapResult {
    let u = b - a;
    let v = q - p;
    let r = a - p;
    let uu = u.length_squared();
    let vv = v.length_squared();
    let uv = u.dot(v);
    let n = u.cross(v);
    let n2 = n.length_squared();
    if n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv {
        return GapResult::default();
    }
    let ur = u.dot(r);
    let vr = v.dot(r);
    let s = (uv * vr - vv * ur) / n2;
    let t = (uu * vr - uv * ur) / n2;
    let normal = n / n2.sqrt();
    GapResult {
        normal,
        distance: r.dot(normal),
        weight: Vec4::new(1.0 - s, s, t - 1.0, -t),
        valid: !inside || ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)),
    }
}

#[inline]
pub(super) fn measure_gap(
    edge_edge: bool,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
    inside: bool,
) -> GapResult {
    if edge_edge {
        edge_gap(a, b, c, d, inside)
    } else {
        face_gap(a, b, c, d, inside)
    }
}

#[inline]
pub(super) fn segment_distance(a: Vec3, b: Vec3, p: Vec3, q: Vec3) -> f32 {
    let u = b - a;
    let v = q - p;
    let r = a - p;
    let uu = u.length_squared();
    let vv = v.length_squared();
    let uv = u.dot(v);
    let ur = u.dot(r);
    let vr = v.dot(r);
    let n2 = uu * vv - uv * uv;
    let mut s = if n2 > 1e-6 * uu * vv {
        ((uv * vr - ur * vv) / n2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = if vv > 1e-18 { (uv * s + vr) / vv } else { 0.0 };
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = if uu > 1e-18 {
            ((uv * t - ur) / uu).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    (r + u * s - v * t).length()
}

#[inline]
pub(super) fn point_segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let u = b - a;
    let uu = u.length_squared();
    let t = if uu > 1e-18 {
        ((p - a).dot(u) / uu).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - u * t).length()
}

#[inline]
pub(super) fn triangle_distance(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let g = face_gap(p, a, b, c, true);
    if g.valid {
        return g.distance.abs();
    }
    point_segment_distance(p, a, b)
        .min(point_segment_distance(p, b, c))
        .min(point_segment_distance(p, c, a))
}

#[inline]
pub(super) fn separation_dist(edge_edge: bool, a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    if edge_edge {
        segment_distance(a, b, c, d)
    } else {
        triangle_distance(a, b, c, d)
    }
}

#[inline]
pub(super) fn spread_dist(edge_edge: bool, a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    let first = a.distance(c).max(a.distance(d));
    let second = if edge_edge {
        b.distance(c).max(b.distance(d))
    } else {
        a.distance(b)
    };
    first.max(second)
}

#[inline]
pub(super) fn pierce_segment_tri(a: Vec3, b: Vec3, p: Vec3, q: Vec3, r: Vec3) -> HitResult {
    let u = q - p;
    let v = r - p;
    let n = u.cross(v);
    let l = n.length();
    if l < 1e-9 {
        return HitResult::default();
    }
    let normal = n / l;
    let da = normal.dot(a - p);
    let db = normal.dot(b - p);
    if da * db >= 0.0 {
        return HitResult::default();
    }
    let s = da / (da - db);
    let w = a.lerp(b, s) - p;
    let kq = w.cross(v).dot(normal) / l;
    let kr = u.cross(w).dot(normal) / l;
    HitResult {
        normal,
        s,
        weight: Vec3::new(1.0 - kq - kr, kq, kr),
        valid: kq >= 0.0 && kr >= 0.0 && kq + kr <= 1.0,
    }
}

#[inline]
pub(super) fn apply_rest_friction(
    p: Vec3,
    from_p: Vec3,
    normal: Vec3,
    depth: f32,
    drift: Vec3,
    friction: f32,
) -> Vec3 {
    let out_p = p + normal * depth;
    let moved = out_p - from_p - drift;
    let slide = moved - normal * moved.dot(normal);
    let dist = slide.length();
    if dist <= 1e-12 {
        return out_p;
    }
    out_p - slide * (friction * depth / dist).min(1.0)
}

#[inline]
pub(super) fn collide_board(
    p: Vec3,
    prev_p: Vec3,
    top: f32,
    stool_z: f32,
    drift: Vec3,
    thickness: f32,
    friction: f32,
) -> (Vec3, bool) {
    let r = BOARD_ROUND;
    let bx = BOARD_WIDTH * 0.5;
    let by = BOARD_HEIGHT * 0.5;
    let bz = BOARD_DEPTH * 0.5;
    let delta = p - Vec3::new(0.0, top - by, stool_z);
    let q = delta.abs() - Vec3::new(bx, by, bz) + Vec3::splat(r);
    let outside = q.max(Vec3::ZERO);
    let d = outside.length();
    let nearest = q.x.max(q.y).max(q.z);
    let depth = thickness + r - d - nearest.min(0.0);
    if depth <= 0.0 {
        return (p, false);
    }
    let n = if d > 0.0 {
        outside / d
    } else if nearest == q.x {
        Vec3::X
    } else if nearest == q.z {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let sgn = Vec3::new(
        if delta.x >= 0.0 { 1.0 } else { -1.0 },
        if delta.y >= 0.0 { 1.0 } else { -1.0 },
        if delta.z >= 0.0 { 1.0 } else { -1.0 },
    );
    (
        apply_rest_friction(p, prev_p, n * sgn, depth, drift, friction),
        true,
    )
}

#[inline]
pub(super) fn board_correction(
    p: Vec3,
    has_board: bool,
    top: f32,
    floor_y: f32,
    stool_z: f32,
    thickness: f32,
    friction: f32,
) -> Vec3 {
    if has_board && top > floor_y {
        let by = BOARD_HEIGHT * 0.5;
        if (p.y - top + by).abs() < by + thickness {
            let (np, _) = collide_board(p, p, top, stool_z, Vec3::ZERO, thickness, friction);
            return np - p;
        }
    }
    Vec3::ZERO
}
