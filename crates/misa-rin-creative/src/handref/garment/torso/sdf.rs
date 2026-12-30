//! 人体基本形 SDF 与 `BodyShape` 碰撞场（含肘窝/膝窝 Crevice、Press、大腿受压与蒙皮权重）。

use super::kinematics::{BodyPrimitive, Figure, PrimitiveShape, TorsoFrames, smoothstep};
use super::skeleton::{
    BodyHalf, JOINT_ANKLE_L, JOINT_ANKLE_R, JOINT_ELBOW_L, JOINT_ELBOW_R, JOINT_HIP_L, JOINT_HIP_R,
    JOINT_KNEE_L, JOINT_KNEE_R, JOINT_SHOULDER_L, JOINT_SHOULDER_R, JOINT_WRIST_L, JOINT_WRIST_R,
    joint_side,
};
use crate::handref::types::{HandSide, TORSO_JOINT_COUNT};
use glam::Vec3;
use std::f32::consts::PI;

// ============================================================================
// SDF 与 BodyShape 碰撞场（含肘窝/膝窝 Crevice、Press、腿部受压）
// ============================================================================

#[inline]
pub fn round_cone_sdf(p: Vec3, a: Vec3, b: Vec3, r1: f32, r2: f32) -> f32 {
    let ba = b - a;
    let l2 = ba.length_squared();
    if l2 < 1e-12 {
        return p.distance(a) - r1.max(r2);
    }
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let q = pa * l2 - ba * y;
    let x2 = q.length_squared();
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if y.signum() * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).max(0.0).sqrt() + y * rr) * il2 - r1
}

#[inline]
pub fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-6 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
pub(super) fn shape_sdf(shape: PrimitiveShape, p: Vec3) -> f32 {
    match shape {
        PrimitiveShape::Cone { a, b, r1, r2 } => round_cone_sdf(p, a, b, r1, r2),
        PrimitiveShape::Ellipsoid { c, r } => {
            let d = p - c;
            let pe = d / r;
            let qe = pe / r;
            let k0 = pe.length();
            let k1 = qe.length();
            let dist = if k1 > 1e-12 {
                k0 * (k0 - 1.0) / k1
            } else {
                -r.x.min(r.y).min(r.z)
            };
            if dist <= 0.0 {
                return dist;
            }
            let bx = (d.x.abs() - r.x).max(0.0);
            let by = (d.y.abs() - r.y).max(0.0);
            let bz = (d.z.abs() - r.z).max(0.0);
            dist.max((bx * bx + by * by + bz * bz).sqrt())
        }
    }
}

#[inline]
pub(super) fn primitive_sdf(prim: &BodyPrimitive, p: Vec3) -> f32 {
    let d = shape_sdf(prim.shape, p);
    if let Some(cut) = prim.cut {
        d.max((p - cut.point).dot(cut.normal))
    } else {
        d
    }
}

#[derive(Debug, Clone, Copy)]
struct Crevice {
    root: usize,
    bend: usize,
    end: usize,
    proximal: u32,
    distal: u32,
    length: f32,
    at: Vec3,
    across: Vec3,
    into: Vec3,
    width: f32,
}

#[derive(Debug, Clone, Copy)]
struct PressPair {
    one: u32,
    other: u32,
    joined: u32,
}

#[derive(Debug, Clone)]
pub struct BodyShape {
    figure: &'static Figure,
    pub crevice: f32,
    to_rest_rot: [[f32; 9]; TORSO_JOINT_COUNT],
    to_rest_trans: [Vec3; TORSO_JOINT_COUNT],
    last_to_rest_rot: [[f32; 9]; TORSO_JOINT_COUNT],
    last_to_rest_trans: [Vec3; TORSO_JOINT_COUNT],
    centers: Vec<Vec3>,
    motion: Vec<f32>,
    posed: Option<TorsoFrames>,
    crevices: [Crevice; 2],
    presses: Vec<PressPair>,
    shins_mask: u32,
    pub all_mask: u32,
    pub trunk_mask: u32,
    pub limb_masks: [u32; 2],
}

impl BodyShape {
    pub fn new(figure: &'static Figure, crevice: f32) -> Self {
        let mask_of = |pred: &dyn Fn(&BodyPrimitive) -> bool| -> u32 {
            let mut m = 0u32;
            for (i, p) in figure.primitives.iter().enumerate() {
                if i < 31 && pred(p) {
                    m |= 1u32 << i;
                }
            }
            m
        };

        let all_mask = mask_of(&|_| true);
        let trunk_mask = mask_of(&|p| !p.is_limb);
        let limb_r = mask_of(&|p| p.is_limb && joint_side(p.joint) == Some(HandSide::Right));
        let limb_l = mask_of(&|p| p.is_limb && joint_side(p.joint) == Some(HandSide::Left));
        let shins_mask = mask_of(&|p| {
            matches!(
                p.joint,
                JOINT_KNEE_R | JOINT_ANKLE_R | JOINT_KNEE_L | JOINT_ANKLE_L
            )
        });

        let make_crevice = |side: HandSide| -> Crevice {
            let (root, bend, end) = match (figure.half, side) {
                (BodyHalf::Upper, HandSide::Right) => {
                    (JOINT_SHOULDER_R, JOINT_ELBOW_R, JOINT_WRIST_R)
                }
                (BodyHalf::Upper, HandSide::Left) => {
                    (JOINT_SHOULDER_L, JOINT_ELBOW_L, JOINT_WRIST_L)
                }
                (BodyHalf::Lower, HandSide::Right) => (JOINT_HIP_R, JOINT_KNEE_R, JOINT_ANKLE_R),
                (BodyHalf::Lower, HandSide::Left) => (JOINT_HIP_L, JOINT_KNEE_L, JOINT_ANKLE_L),
            };
            let pelvis = if figure.grounded { trunk_mask } else { 0 };
            let proximal = pelvis
                | mask_of(&|p| p.joint == root && matches!(p.shape, PrimitiveShape::Cone { .. }));
            let distal = mask_of(&|p| {
                (p.joint == bend && matches!(p.shape, PrimitiveShape::Cone { .. }))
                    || (figure.grounded && p.joint == end)
            });
            Crevice {
                root,
                bend,
                end,
                proximal,
                distal,
                length: figure.rest[bend].distance(figure.rest[end]),
                at: Vec3::ZERO,
                across: Vec3::Y,
                into: Vec3::Z,
                width: 0.0,
            }
        };

        let presses = if figure.half == BodyHalf::Lower {
            vec![PressPair {
                one: limb_r,
                other: limb_l,
                joined: trunk_mask,
            }]
        } else {
            vec![
                PressPair {
                    one: mask_of(&|p| p.joint == JOINT_ELBOW_R),
                    other: mask_of(&|p| p.joint != JOINT_ELBOW_R && p.joint != JOINT_SHOULDER_R),
                    joined: 0,
                },
                PressPair {
                    one: mask_of(&|p| p.joint == JOINT_ELBOW_L),
                    other: mask_of(&|p| p.joint != JOINT_ELBOW_L && p.joint != JOINT_SHOULDER_L),
                    joined: 0,
                },
            ]
        };

        let n = figure.primitives.len();
        Self {
            figure,
            crevice,
            to_rest_rot: [[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]; TORSO_JOINT_COUNT],
            to_rest_trans: [Vec3::ZERO; TORSO_JOINT_COUNT],
            last_to_rest_rot: [[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]; TORSO_JOINT_COUNT],
            last_to_rest_trans: [Vec3::ZERO; TORSO_JOINT_COUNT],
            centers: vec![Vec3::ZERO; n],
            motion: vec![f32::INFINITY; n],
            posed: None,
            crevices: [make_crevice(HandSide::Right), make_crevice(HandSide::Left)],
            presses,
            shins_mask,
            all_mask,
            trunk_mask,
            limb_masks: [limb_r, limb_l],
        }
    }

    pub fn set_pose(&mut self, frames: &TorsoFrames) {
        if let Some(ref prev) = self.posed {
            for (i, prim) in self.figure.primitives.iter().enumerate() {
                let dp = frames.p[prim.joint].distance(prev.p[prim.joint]);
                let da = prev.q[prim.joint].angle_between(frames.q[prim.joint]);
                let arm = prim.center.distance(self.figure.rest[prim.joint]) + prim.radius;
                self.motion[i] = dp + da * arm;
            }
        }
        let first_pose = self.posed.is_none();
        self.posed = Some(frames.clone());
        self.last_to_rest_rot = self.to_rest_rot;
        self.last_to_rest_trans = self.to_rest_trans;

        for j in 0..TORSO_JOINT_COUNT {
            let q = frames.q[j];
            let (x, y, z, w) = (q.x, q.y, q.z, q.w);
            let m = [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + w * z),
                2.0 * (x * z - w * y),
                2.0 * (x * y - w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + w * x),
                2.0 * (x * z + w * y),
                2.0 * (y * z - w * x),
                1.0 - 2.0 * (x * x + y * y),
            ];
            let pj = frames.p[j];
            let rest = self.figure.rest[j];
            let tx = rest.x - (m[0] * pj.x + m[1] * pj.y + m[2] * pj.z);
            let ty = rest.y - (m[3] * pj.x + m[4] * pj.y + m[5] * pj.z);
            let tz = rest.z - (m[6] * pj.x + m[7] * pj.y + m[8] * pj.z);
            self.to_rest_rot[j] = m;
            self.to_rest_trans[j] = Vec3::new(tx, ty, tz);
        }

        for (i, prim) in self.figure.primitives.iter().enumerate() {
            let j = prim.joint;
            self.centers[i] = frames.p[j] + frames.q[j] * (prim.center - self.figure.rest[j]);
        }

        if self.crevice > 0.0 {
            for c in &mut self.crevices {
                c.at = frames.p[c.bend];
                let u = (frames.p[c.root] - c.at).normalize_or_zero();
                let f = (frames.p[c.end] - c.at).normalize_or_zero();
                let flexion = PI - u.dot(f).clamp(-1.0, 1.0).acos();
                let fold = if self.figure.grounded {
                    smoothstep(110.0_f32.to_radians(), 140.0_f32.to_radians(), flexion)
                } else {
                    0.0
                };
                c.width = self.crevice
                    * smoothstep(50.0_f32.to_radians(), 90.0_f32.to_radians(), flexion)
                    * (1.0 + fold);
                c.across = (u - f).normalize_or_zero();
                c.into = (u + f).normalize_or_zero();
            }
        }

        if first_pose {
            self.last_to_rest_rot = self.to_rest_rot;
            self.last_to_rest_trans = self.to_rest_trans;
            for m in &mut self.motion {
                *m = 0.0;
            }
        }
    }

    pub fn stationary(&self) -> bool {
        self.motion.iter().all(|&m| m <= 1e-7)
    }

    pub fn moved(&self, mut mask: u32) -> f32 {
        let mut max_m = 0.0f32;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            max_m = max_m.max(self.motion[i]);
        }
        max_m
    }

    #[inline]
    fn rest_point(&self, joint: usize, p: Vec3) -> Vec3 {
        let m = self.to_rest_rot[joint];
        let t = self.to_rest_trans[joint];
        Vec3::new(
            m[0] * p.x + m[1] * p.y + m[2] * p.z + t.x,
            m[3] * p.x + m[4] * p.y + m[5] * p.z + t.y,
            m[6] * p.x + m[7] * p.y + m[8] * p.z + t.z,
        )
    }

    #[inline]
    fn last_rest_point(&self, joint: usize, p: Vec3) -> Vec3 {
        let m = self.last_to_rest_rot[joint];
        let t = self.last_to_rest_trans[joint];
        Vec3::new(
            m[0] * p.x + m[1] * p.y + m[2] * p.z + t.x,
            m[3] * p.x + m[4] * p.y + m[5] * p.z + t.y,
            m[6] * p.x + m[7] * p.y + m[8] * p.z + t.z,
        )
    }

    pub fn carry(&self, p: Vec3, reach: f32) -> Option<Vec3> {
        let mut parts = [f32::INFINITY; 32];
        let mask = self.nearby(p, reach, &mut parts);
        if mask == 0 {
            return None;
        }
        let mut best_joint = 0usize;
        let mut closest = f32::INFINITY;
        let mut bits = mask;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if parts[i] < closest {
                closest = parts[i];
                best_joint = self.figure.primitives[i].joint;
            }
        }
        let rest_p = self.last_rest_point(best_joint, p);
        let m = self.to_rest_rot[best_joint];
        let t = self.to_rest_trans[best_joint];
        let r = rest_p - t;
        Some(Vec3::new(
            m[0] * r.x + m[3] * r.y + m[6] * r.z,
            m[1] * r.x + m[4] * r.y + m[7] * r.z,
            m[2] * r.x + m[5] * r.y + m[8] * r.z,
        ))
    }

    fn nearby(&self, p: Vec3, reach: f32, parts: &mut [f32; 32]) -> u32 {
        let mut mask = 0u32;
        for (i, prim) in self.figure.primitives.iter().enumerate() {
            if i >= 31 {
                break;
            }
            let far = prim.radius + reach + prim.blend;
            if p.distance_squared(self.centers[i]) > far * far {
                continue;
            }
            let rp = self.rest_point(prim.joint, p);
            let d = primitive_sdf(prim, rp);
            if d <= reach + prim.blend {
                mask |= 1u32 << i;
                parts[i] = d;
            }
        }
        mask
    }

    fn union_parts(&self, mask: u32, parts: &[f32; 32]) -> f32 {
        if mask == 0 {
            return f32::INFINITY;
        }
        let first = mask.trailing_zeros() as usize;
        let mut d = parts[first];
        let mut bits = mask & (mask - 1);
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            d = smooth_union(d, parts[i], self.figure.primitives[i].blend);
        }
        d
    }

    fn nearest_parts(mut mask: u32, parts: &[f32; 32]) -> f32 {
        let mut best = f32::INFINITY;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            best = best.min(parts[i]);
        }
        best
    }

    fn combine(&self, p: Vec3, mask: u32, parts: &[f32; 32]) -> f32 {
        let mut d = self.union_parts(mask, parts);
        if self.crevice <= 0.0 || mask == 0 {
            return d;
        }
        if self.figure.grounded {
            d = d.max(2.0 * self.crevice - p.y);
        }
        for pair in &self.presses {
            if (mask & pair.one) == 0 || (mask & pair.other) == 0 {
                continue;
            }
            let apart = (Self::nearest_parts(mask & pair.one, parts)
                - Self::nearest_parts(mask & pair.other, parts))
            .abs()
                * 0.5;
            let joined_d = if pair.joined != 0 {
                Self::nearest_parts(mask & pair.joined, parts)
            } else {
                f32::INFINITY
            };
            d = d.max((self.crevice - apart).min(joined_d));
        }
        for c in &self.crevices {
            if c.width <= 0.0 || (mask & c.proximal) == 0 || (mask & c.distal) == 0 {
                continue;
            }
            let rel = p - c.at;
            let into = rel.dot(c.into);
            if into <= 0.0 {
                continue;
            }
            let across = rel.dot(c.across).abs();
            let slot = d.max(c.width.min(into) - across);
            let blend = if self.shins_mask != 0 && c.length > 1e-4 {
                smoothstep(0.5, 0.85, into / c.length)
            } else {
                0.0
            };
            if blend > 0.0 {
                let thigh = self.union_parts(mask & !self.shins_mask, parts);
                let shin = self.union_parts(mask & self.shins_mask, parts);
                let side = thigh.min(shin);
                let opp = thigh.max(shin);
                let gap = side.max(c.width + (side - opp) * 0.5);
                d = slot + (d.max(gap) - slot) * blend;
            } else {
                d = slot;
            }
        }
        d
    }

    pub fn sample(&self, p: Vec3, reach: f32) -> (u32, f32) {
        let mut parts = [f32::INFINITY; 32];
        let mask = self.nearby(p, reach, &mut parts);
        let d = self.combine(p, mask, &parts);
        (mask, d)
    }

    pub fn distance(&self, p: Vec3, mask: u32) -> f32 {
        let mut parts = [f32::INFINITY; 32];
        let mut bits = mask;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let prim = &self.figure.primitives[i];
            parts[i] = primitive_sdf(prim, self.rest_point(prim.joint, p));
        }
        self.combine(p, mask, &parts)
    }

    pub fn gradient(&self, p: Vec3, mask: u32) -> (Vec3, f32) {
        let h = 5e-4;
        let a = self.distance(p + Vec3::new(h, -h, -h), mask);
        let b = self.distance(p + Vec3::new(-h, -h, h), mask);
        let c = self.distance(p + Vec3::new(-h, h, -h), mask);
        let d = self.distance(p + Vec3::new(h, h, h), mask);
        let k = 1.0 / (4.0 * h);
        let grad = Vec3::new(
            (a - b - c + d) * k,
            (-a - b + c + d) * k,
            (-a + b - c + d) * k,
        );
        (grad, (a + b + c + d) * 0.25)
    }

    pub fn normal(&self, p: Vec3, mask: u32) -> Vec3 {
        self.gradient(p, mask).0.normalize_or_zero()
    }

    /// 从当前姿态换到 `frames` 时人台表面点移动距离的上界（米，对齐 `bodyShape.ts:travelTo`）。
    pub fn travel_to(&self, frames: &TorsoFrames) -> f32 {
        let Some(ref from) = self.posed else {
            return 0.0;
        };
        if !self.figure.grounded {
            return self
                .figure
                .primitives
                .iter()
                .map(|prim| {
                    let dp = frames.p[prim.joint].distance(from.p[prim.joint]);
                    let da = from.q[prim.joint].angle_between(frames.q[prim.joint]);
                    let arm = prim.center.distance(self.figure.rest[prim.joint]) + prim.radius;
                    dp + da * arm
                })
                .fold(0.0f32, f32::max);
        }
        self.figure
            .primitives
            .iter()
            .map(|prim| {
                let offset = prim.center - self.figure.rest[prim.joint];
                let c0 = from.p[prim.joint] + from.q[prim.joint] * offset;
                let c1 = frames.p[prim.joint] + frames.q[prim.joint] * offset;
                c0.distance(c1)
                    + prim.radius * from.q[prim.joint].angle_between(frames.q[prim.joint])
            })
            .fold(0.0f32, f32::max)
    }

    /// 深屈膝时压缩臀/大腿显示网格，给夹在膝窝的布料留出与碰撞体一致的空间。
    pub fn compress_thighs(&self, rest_positions: &[[f32; 3]], posed: &mut [[f32; 3]]) {
        if self.crevice <= 0.0 {
            return;
        }
        for c in &self.crevices {
            if c.width <= self.crevice {
                continue;
            }
            let knee_rest = self.figure.rest[c.bend];
            let fold = c.width / self.crevice - 1.0;
            let reach = 4.0 * c.width;
            for i in 0..posed.len().min(rest_positions.len()) {
                let rp = rest_positions[i];
                if rp[0] * knee_rest.x < 0.0 || rp[1] <= knee_rest.y {
                    continue;
                }
                let p = Vec3::from_array(posed[i]);
                let rel = p - c.at;
                let into = rel.dot(c.into);
                let blend = if c.length > 1e-4 {
                    smoothstep(0.5, 0.85, into / c.length)
                } else {
                    0.0
                };
                if blend <= 0.0 {
                    continue;
                }
                let mut parts = [f32::INFINITY; 32];
                let mask = self.nearby(p, reach, &mut parts);
                if (mask & c.distal) == 0 || (mask & c.proximal) == 0 {
                    continue;
                }
                let thigh = self.union_parts(mask & !self.shins_mask, &parts);
                let shin = self.union_parts(mask & self.shins_mask, &parts);
                let plane = c.width - rel.dot(c.across);
                let comp = thigh.max(c.width + (thigh - shin) * 0.5);
                let depth = plane + (comp - plane) * blend;
                if depth <= 0.0 {
                    continue;
                }
                let shift = depth
                    * fold
                    * smoothstep(0.0, 0.5, blend)
                    * (1.0 - smoothstep(reach * 0.5, reach, shin));
                let shifted = p + c.across * shift;
                posed[i] = shifted.to_array();
            }
        }
    }

    /// 软最小蒙皮权重（返回最多 4 个 `(joint, weight)`，总和为 1）。
    pub fn skin_weights(&self, p: Vec3, mask: u32) -> ([u16; 4], [f32; 4]) {
        let mut nearest = [f32::INFINITY; TORSO_JOINT_COUNT];
        for (i, prim) in self.figure.primitives.iter().enumerate() {
            if i >= 31 || (mask & (1u32 << i)) == 0 {
                continue;
            }
            let d = primitive_sdf(prim, self.rest_point(prim.joint, p));
            nearest[prim.joint] = nearest[prim.joint].min(d);
        }
        let min_d = nearest.iter().copied().fold(f32::INFINITY, f32::min);
        let mut list: Vec<(usize, f32)> = nearest
            .iter()
            .enumerate()
            .filter(|(_, d)| d.is_finite())
            .map(|(j, &d)| {
                let z = (d - min_d) / 0.03;
                (j, (-z * z).exp())
            })
            .filter(|(_, w)| *w > 1e-3)
            .collect();
        list.sort_by(|a, b| b.1.total_cmp(&a.1));
        list.truncate(4);
        let sum: f32 = list.iter().map(|(_, w)| *w).sum();
        let mut js = [0u16; 4];
        let mut ws = [0.0f32; 4];
        if sum > 1e-8 {
            for (k, &(j, w)) in list.iter().enumerate() {
                js[k] = j as u16;
                ws[k] = w / sum;
            }
        } else {
            ws[0] = 1.0;
        }
        (js, ws)
    }
}
