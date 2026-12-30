use glam::{Vec2, Vec3};

use super::asset::{HandAsset, INFLUENCES, SkinnedHandMesh, compute_vertex_normals};
use super::rig::{
    CHILD, FINGERS, Finger, LONG_FINGERS, PARENT, RestRig, THENAR_JOINT_INDEX, THUMB_METACARPAL,
    WRIST,
};
use super::sdf::{
    Aabb3, Girth, Metacarpal, SdfPart, blend_skin, eval_palm_skin, measure_girth, merge_parts,
    rest_frame, rigid_part, round_box, round_cone, smooth_intersect, smooth_union, smoothstep,
    triangle_2d,
};
use crate::handref::types::{HAND_JOINT_COUNT, HandStyle};

fn bell(distance: f32, width: f32) -> f32 {
    let t = distance / width;
    (-t * t).exp()
}

fn joint_relief(joint: usize, distance: f32) -> f32 {
    let child = CHILD[joint];
    if child >= 0 && CHILD[child as usize] < 0 {
        0.62 * bell(distance + 1.0, 6.0)
    } else {
        bell(distance + 1.5, 8.0)
    }
}

fn finger_offset(p: Vec3, joint: usize, rig: &RestRig) -> Vec3 {
    let child = CHILD[joint] as usize;
    let proximal = PARENT[PARENT[joint] as usize] == WRIST as i8;
    let length = rig.local_offsets[child].length() * 1000.0;
    let along = -p.z;
    let dorsal = smoothstep(p.y, 0.0, 5.0);
    let fade = if proximal {
        smoothstep(along / length.max(1e-6), 0.1, 0.6)
    } else {
        1.0
    };
    let base = if proximal {
        0.0
    } else {
        joint_relief(joint, along)
    };
    let end = if CHILD[child] < 0 {
        0.0
    } else {
        joint_relief(child, along - length)
    };
    let ridge = base + end;
    let side = 0.055 * p.x * ridge * smoothstep(p.y, -4.0, 1.0);
    let plane = 0.85 * smoothstep(p.x.abs(), 0.0, 6.0) - 0.55;
    Vec3::new(side, dorsal * (plane * fade + 1.85 * ridge), 0.0)
}

fn palm_relief(p: Vec3, heads: &[Vec3; 4]) -> f32 {
    let along = -p.z;
    let palm = smoothstep(along, 0.0, 45.0) * (1.0 - smoothstep(along, 84.0, 116.0));
    let hollow = 4.5 * bell(p.x, 15.0) * bell(along - 56.0, 22.0) * smoothstep(-p.y, 12.0, 23.0);
    let mut relief = -2.0 * palm * smoothstep(p.y, -12.0, 5.0);
    for head in heads {
        let t = p.z / head.z;
        let back = smoothstep(p.y - head.y, 2.0, 11.0);
        let across = p.x - head.x * (0.28 + 0.72 * t);
        let tendon = smoothstep(t, 0.02, 0.47) * (1.0 - smoothstep(t, 0.82, 1.08));
        let knuckle = bell(along + head.z, 10.0);
        relief += back * (3.4 * tendon * bell(across, 4.5) + 5.4 * knuckle * bell(across, 8.0));
    }
    hollow + relief
}

/// Build the Realistic hand asset with `boniness` morph target and Thenar bone rebinding.
pub fn build_realistic_asset(base: &HandAsset) -> HandAsset {
    let rig = &base.rig;
    let mut heads = [Vec3::ZERO; 4];
    for (i, &finger) in LONG_FINGERS.iter().enumerate() {
        let joint = finger.chain()[1];
        heads[i] = rig.bone_inverses[WRIST].transform_point3(rig.positions[joint]) * 1000.0;
    }

    let dorsal = rig.quaternions[WRIST] * Vec3::Y;
    let mut skin_joints = base.mesh.skin_joints.clone();
    let mut morph_positions = Vec::with_capacity(base.mesh.positions.len());

    for (v, &point) in base.mesh.positions.iter().enumerate() {
        let local_w = rig.bone_inverses[WRIST].transform_point3(point) * 1000.0;
        let mut offset = dorsal * palm_relief(local_w, &heads);
        for k in 0..INFLUENCES {
            let weight = base.mesh.skin_weights[v][k];
            if weight <= 0.0 {
                break;
            }
            let joint = base.mesh.skin_joints[v][k] as usize;
            if joint == THUMB_METACARPAL {
                skin_joints[v][k] = THENAR_JOINT_INDEX as u16;
            }
            if joint >= HAND_JOINT_COUNT || PARENT[joint] <= WRIST as i8 || CHILD[joint] < 0 {
                continue;
            }
            let local_j = rig.bone_inverses[joint].transform_point3(point) * 1000.0;
            let f_off = finger_offset(local_j, joint, rig);
            offset += (rig.quaternions[joint] * f_off) * weight;
        }
        morph_positions.push(point + offset * 0.001);
    }

    let morph_normals = compute_vertex_normals(&morph_positions, &base.mesh.indices);
    HandAsset {
        rig: base.rig.clone(),
        mesh: SkinnedHandMesh {
            positions: base.mesh.positions.clone(),
            normals: base.mesh.normals.clone(),
            colors: None,
            skin_joints,
            skin_weights: base.mesh.skin_weights.clone(),
            indices: base.mesh.indices.clone(),
            morph_positions: Some(morph_positions),
            morph_normals: Some(morph_normals),
        },
    }
}

// ───────────────────────────── Style 2: Doll (BJD) ─────────────────────────────

mod doll_const {
    pub const FINGER_SLIM: f32 = 0.88;
    pub const BALL: f32 = 0.72;
    pub const GAP: f32 = 0.42;
    pub const BEVEL: f32 = 0.22;
    pub const CLEARANCE: f32 = 0.07;
    pub const EDGE: f32 = 0.3;
    pub const RIM: f32 = 0.0016;
    pub const FLAT: f32 = 0.9;
    pub const THUMB_BASE_GIRTH: f32 = 0.68;
    pub const KNUCKLE: f32 = 0.85;
    pub const HEEL_SWELL: f32 = 1.08;
    pub const PALM_FLAT: f32 = 1.0;
    pub const PALM_BLEND: f32 = 0.014;
    pub const HEEL: f32 = 0.6;
    pub const PALM_SKIN_FALLOFF: f32 = 0.008;
    pub const FOREARM_LENGTH: f32 = 0.032;
    pub const FOREARM_FLARE: f32 = 1.1;
    pub const FOREARM_END_ROUND: f32 = 0.6;
    pub const CELL: f32 = 0.0009;
    pub const PALM_CELL: f32 = 0.0011;
}

fn doll_forearm_section(girth: &[Girth; HAND_JOINT_COUNT]) -> (f32, f32) {
    let palm_half_width: f32 = LONG_FINGERS
        .iter()
        .map(|f| doll_const::KNUCKLE * girth[f.chain()[0]].end)
        .sum();
    (palm_half_width * 0.55, palm_half_width * 0.33)
}

/// Build the BJD ball-jointed doll hand asset via SDF + Surface Nets.
pub fn build_doll_asset(base: &HandAsset) -> HandAsset {
    use doll_const::*;
    let rig = &base.rig;
    let measured = measure_girth(base);
    let girth = |j: usize| -> Girth {
        let scale = FINGER_SLIM
            * if j == THUMB_METACARPAL {
                THUMB_BASE_GIRTH
            } else {
                1.0
            };
        Girth {
            start: scale * measured[j].start,
            end: scale * measured[j].end,
            thickness: measured[j].thickness,
            reach: measured[j].reach,
        }
    };
    let ball = |j: usize| -> f32 {
        let p = PARENT[j] as usize;
        BALL * girth(j).start.min(girth(p).end)
    };

    let mut parts: Vec<SdfPart> = Vec::with_capacity(38);

    for finger in FINGERS {
        let chain = finger.chain();
        let segments = if finger == Finger::Thumb {
            &chain[..chain.len() - 1]
        } else {
            &chain[1..chain.len() - 1]
        };
        for (k, &j) in segments.iter().enumerate() {
            let next = segments.get(k + 1).copied();
            let g = girth(j);
            let start_ball = ball(j);
            let end_ball = next.map(ball);
            let reach = if next.is_none() { Some(g.reach) } else { None };

            // Joint ball
            parts.push(rigid_part(
                rig,
                j,
                Box::new(move |x, y, z| (x * x + y * y + z * z).sqrt() - start_ball),
                Aabb3::around(Vec3::ZERO, start_ball),
                CELL,
                None,
            ));

            // Phalanx shell
            let end = rig.local_offsets[CHILD[j] as usize];
            let length = end.length();
            let dir = end / length.max(1e-8);
            let tip = dir
                * match reach {
                    Some(r) => r - g.end,
                    None => length,
                };
            let tip_flat = Vec3::new(tip.x, tip.y / FLAT, tip.z);
            let start_cut = GAP * start_ball;
            let start_cup = start_ball * (1.0 + CLEARANCE);
            let end_cut = end_ball.map_or(f32::INFINITY, |b| length - GAP * b);
            let end_cup = end_ball.map_or(0.0, |b| b * (1.0 + CLEARANCE));
            let edge = EDGE * start_ball;
            let has_end = end_ball.is_some();
            let r_max = g.start.max(g.end);
            let bounds = Aabb3::around(Vec3::ZERO, r_max).union(Aabb3::around(tip, r_max));

            parts.push(rigid_part(
                rig,
                j,
                Box::new(move |x, y, z| {
                    let along = x * dir.x + y * dir.y + z * dir.z;
                    let mut d =
                        round_cone(x, y / FLAT, z, Vec3::ZERO, tip_flat, g.start, g.end) * FLAT;
                    d = smooth_intersect(d, start_cut - BEVEL * y - along, edge);
                    d = smooth_intersect(d, start_cup - (x * x + y * y + z * z).sqrt(), RIM);
                    if has_end {
                        d = smooth_intersect(d, along - end_cut - BEVEL * y, edge);
                        let dx = x - end.x;
                        let dy = y - end.y;
                        let dz = z - end.z;
                        d = smooth_intersect(
                            d,
                            end_cup - (dx * dx + dy * dy + dz * dz).sqrt(),
                            RIM,
                        );
                    }
                    d
                }),
                bounds,
                CELL,
                None,
            ));
        }
    }

    // Palm part (wrist space)
    {
        let to_wrist = rig.bone_inverses[WRIST];
        let local = |j: usize| to_wrist.transform_point3(rig.positions[j]);
        let flat = |v: Vec3| Vec3::new(v.x, v.y / PALM_FLAT, v.z);

        let mut palm_bones: [(Metacarpal, Vec3, Vec3, f32, f32); 4] = [(
            Metacarpal {
                meta: 0,
                heel: Vec3::ZERO,
                head: Vec3::ZERO,
            },
            Vec3::ZERO,
            Vec3::ZERO,
            0.0,
            0.0,
        ); 4];
        let mut meta_arr = [Metacarpal {
            meta: 0,
            heel: Vec3::ZERO,
            head: Vec3::ZERO,
        }; 4];
        let mut bounds = Aabb3::empty();

        for (i, &f) in LONG_FINGERS.iter().enumerate() {
            let meta = f.chain()[0];
            let prox = f.chain()[1];
            let base_p = local(meta);
            let head = local(prox);
            let dir = (head - base_p).normalize_or_zero();
            let radius = KNUCKLE * measured[meta].end;
            let heel = base_p.lerp(Vec3::ZERO, HEEL);
            let knuckle = head - dir * (GAP * ball(prox));
            let cup = ball(prox) * (1.0 + CLEARANCE);
            let mc = Metacarpal { meta, heel, head };
            meta_arr[i] = mc;
            palm_bones[i] = (mc, flat(heel), flat(knuckle), radius, cup);
            bounds = bounds
                .union(Aabb3::around(head, radius * 2.0))
                .union(Aabb3::around(heel, radius * 2.2));
        }

        let cmc = local(THUMB_METACARPAL);
        let web_from = flat(palm_bones[0].0.heel);
        let web_to = flat(cmc);
        let web_radius = palm_bones[0].3 * HEEL_SWELL;
        let web_cup = ball(THUMB_METACARPAL) * (1.0 + CLEARANCE);
        let wrist_ball = BALL * doll_forearm_section(&measured).1;
        let wrist_cup = wrist_ball * (1.0 + CLEARANCE);
        bounds = bounds.union(Aabb3::around(cmc, web_radius * 2.0));

        parts.push(SdfPart {
            field: Box::new(move |x, y, z| {
                let fy = y / PALM_FLAT;
                let mut d = f32::INFINITY;
                for &(_, f_heel, f_knuckle, radius, _) in &palm_bones {
                    d = smooth_union(
                        d,
                        round_cone(x, fy, z, f_heel, f_knuckle, radius * HEEL_SWELL, radius),
                        PALM_BLEND,
                    );
                }
                d = smooth_union(
                    d,
                    round_cone(x, fy, z, web_from, web_to, web_radius, web_radius * 0.8),
                    PALM_BLEND,
                );
                d *= PALM_FLAT;
                for &(mc, _, _, _, cup) in &palm_bones {
                    let dx = x - mc.head.x;
                    let dy = y - mc.head.y;
                    let dz = z - mc.head.z;
                    d = smooth_intersect(d, cup - (dx * dx + dy * dy + dz * dz).sqrt(), RIM);
                }
                let dx = x - cmc.x;
                let dy = y - cmc.y;
                let dz = z - cmc.z;
                d = smooth_intersect(d, web_cup - (dx * dx + dy * dy + dz * dz).sqrt(), RIM);
                smooth_intersect(d, wrist_cup - (x * x + y * y + z * z).sqrt(), RIM)
            }),
            bounds,
            cell: PALM_CELL,
            frame: rest_frame(rig, WRIST),
            skin: Box::new(move |p| eval_palm_skin(p, &meta_arr, PALM_SKIN_FALLOFF)),
            color: None,
        });
    }

    // Wrist ball + forearm stub
    {
        let (half_w, half_t) = doll_forearm_section(&measured);
        let w_ball = BALL * half_t;
        parts.push(rigid_part(
            rig,
            WRIST,
            Box::new(move |x, y, z| (x * x + y * y + z * z).sqrt() - w_ball),
            Aabb3::around(Vec3::ZERO, w_ball),
            CELL,
            None,
        ));

        let start = GAP * w_ball;
        let cup = w_ball * (1.0 + CLEARANCE);
        let edge = EDGE * w_ball;
        let a = Vec3::ZERO;
        let b = Vec3::new(0.0, 0.0, FOREARM_LENGTH * 2.0);
        let aspect = half_w / half_t.max(1e-6);
        let bounds = Aabb3 {
            min: Vec3::new(-half_w * 1.2, -half_t * 1.2, 0.0),
            max: Vec3::new(half_w * 1.2, half_t * 1.2, FOREARM_LENGTH * 1.1),
        };
        parts.push(rigid_part(
            rig,
            WRIST,
            Box::new(move |x, y, z| {
                let mut d = round_cone(x / aspect, y, z, a, b, half_t, half_t * FOREARM_FLARE);
                d = smooth_intersect(d, start - z, edge);
                d = smooth_intersect(d, z - FOREARM_LENGTH, FOREARM_END_ROUND * half_t);
                smooth_intersect(d, cup - (x * x + y * y + z * z).sqrt(), RIM)
            }),
            bounds,
            PALM_CELL,
            None,
        ));
    }

    HandAsset {
        rig: base.rig.clone(),
        mesh: merge_parts(parts),
    }
}

// ───────────────────────────── Style 3: Planar (Block Hand) ─────────────────────────────

/// 4-region sRGB vertex colors for the Planar block hand style.
pub const PLANAR_COLOR_FINGER: [f32; 3] = [
    0xf3 as f32 / 255.0,
    0xea as f32 / 255.0,
    0xd3 as f32 / 255.0,
];
pub const PLANAR_COLOR_PALM: [f32; 3] = [
    0xc9 as f32 / 255.0,
    0xdf as f32 / 255.0,
    0xee as f32 / 255.0,
];
pub const PLANAR_COLOR_THENAR: [f32; 3] = [
    0xef as f32 / 255.0,
    0xc6 as f32 / 255.0,
    0xd6 as f32 / 255.0,
];
pub const PLANAR_COLOR_FOREARM: [f32; 3] = [
    0xe3 as f32 / 255.0,
    0xec as f32 / 255.0,
    0xbd as f32 / 255.0,
];

mod planar_const {
    pub const FINGER_SLIM: f32 = 0.9;
    pub const GAP: f32 = 0.16;
    pub const ROUND: f32 = 0.4;
    pub const THENAR_EDGE: f32 = 0.15;
    pub const THENAR_EMBED: f32 = 0.05;
    pub const PALM_THICK: f32 = 0.8;
    pub const HEEL_DISTANCE: f32 = 0.006;
    pub const HEEL_NARROW: f32 = 0.88;
    pub const PALM_SKIN_FALLOFF: f32 = 0.014;
    pub const FOREARM_START: f32 = 0.003;
    pub const FOREARM_LENGTH: f32 = 0.04;
    pub const FOREARM_WIDTH: f32 = 0.55;
    pub const FOREARM_THICK: f32 = 0.36;
    pub const FOREARM_FLARE: f32 = 1.12;
    pub const CELL: f32 = 0.0009;
    pub const PALM_CELL: f32 = 0.0011;
}

#[derive(Clone, Copy)]
struct BlockSpec {
    from: Vec3,
    to: Vec3,
    up: Vec3,
    width: [f32; 2],
    thickness: [f32; 2],
}

impl BlockSpec {
    fn eval(&self, x: f32, y: f32, z: f32) -> f32 {
        let diff = self.to - self.from;
        let length = diff.length().max(1e-8);
        let axis = diff / length;
        let v = (self.up - axis * self.up.dot(axis)).normalize_or_zero();
        let u = axis.cross(v);
        let round = planar_const::ROUND * self.width[0].min(self.thickness[0]);
        let px = x - self.from.x;
        let py = y - self.from.y;
        let pz = z - self.from.z;
        let along = px * axis.x + py * axis.y + pz * axis.z;
        let t = (along / length).clamp(0.0, 1.0);
        let hw = self.width[0] + (self.width[1] - self.width[0]) * t;
        let ht = self.thickness[0] + (self.thickness[1] - self.thickness[0]) * t;
        let pu = px * u.x + py * u.y + pz * u.z;
        let pv = px * v.x + py * v.y + pz * v.z;
        round_box(pu, pv, along - length * 0.5, hw, ht, length * 0.5, round)
    }

    fn bounds(&self) -> Aabb3 {
        let r = self.width[0]
            .max(self.width[1])
            .max(self.thickness[0])
            .max(self.thickness[1])
            * 1.5;
        Aabb3::around(self.from, r).union(Aabb3::around(self.to, r))
    }
}

/// Build the Planar block hand asset with 4-region sRGB vertex colors.
pub fn build_planar_asset(base: &HandAsset) -> HandAsset {
    use planar_const::*;
    let rig = &base.rig;
    let girth = measure_girth(base);
    let to_wrist = rig.bone_inverses[WRIST];
    let local = |j: usize| to_wrist.transform_point3(rig.positions[j]);

    // Palm layout
    let axis = local(Finger::Middle.chain()[1]).normalize_or_zero();
    let up = (Vec3::Y - axis * Vec3::Y.dot(axis)).normalize_or_zero();
    let at_heel = |p: Vec3| p + axis * (HEEL_DISTANCE - p.dot(axis));

    let mut metacarpals = [Metacarpal {
        meta: 0,
        heel: Vec3::ZERO,
        head: Vec3::ZERO,
    }; 4];
    let mut knuckles = [Vec3::ZERO; 4];
    for (i, &f) in LONG_FINGERS.iter().enumerate() {
        let meta = f.chain()[0];
        let prox = f.chain()[1];
        let head = local(prox);
        let knuckle = head
            - (head - local(meta)).normalize_or_zero()
                * (GAP * FINGER_SLIM * girth[prox].thickness);
        metacarpals[i] = Metacarpal {
            meta,
            heel: at_heel(knuckle),
            head,
        };
        knuckles[i] = knuckle;
    }
    let first = knuckles[0];
    let last = knuckles[3];
    let mut radial = first - last;
    radial = (radial - axis * radial.dot(axis) - up * radial.dot(up)).normalize_or_zero();
    let palm_width = first.distance(last) * 0.5 + girth[Finger::Index.chain()[0]].end;
    let heel = at_heel((first + last) * 0.5);
    let palm_thick = PALM_THICK
        * metacarpals
            .iter()
            .map(|m| girth[m.meta].thickness)
            .fold(0.0f32, f32::max);
    let reach = knuckles
        .iter()
        .map(|k| k.dot(axis))
        .fold(f32::NEG_INFINITY, f32::max);
    let palm_block = BlockSpec {
        from: heel,
        to: heel + axis * (reach - heel.dot(axis)),
        up,
        width: [HEEL_NARROW * palm_width, palm_width],
        thickness: [palm_thick, palm_thick],
    };
    let mut cut = up.cross(last - first).normalize_or_zero();
    if cut.dot(axis) < 0.0 {
        cut = -cut;
    }
    let palm_round = ROUND * palm_width.min(palm_thick);

    let eval_palm_sdf = move |x: f32, y: f32, z: f32| -> f32 {
        smooth_intersect(
            palm_block.eval(x, y, z),
            (x - first.x) * cut.x + (y - first.y) * cut.y + (z - first.z) * cut.z,
            palm_round,
        )
    };

    let mut parts: Vec<SdfPart> = Vec::with_capacity(20);

    for finger in FINGERS {
        let chain = finger.chain();
        let segments = if finger == Finger::Thumb {
            &chain[..chain.len() - 1]
        } else {
            &chain[1..chain.len() - 1]
        };
        for &j in segments {
            if j == THUMB_METACARPAL {
                // Thenar triangular slab
                let child = CHILD[j] as usize;
                let cmc = local(j);
                let mcp = local(child);
                let thumb = mcp
                    - (mcp - cmc).normalize_or_zero()
                        * (GAP * FINGER_SLIM * girth[child].thickness);
                let length = palm_block.from.distance(palm_block.to).max(1e-8);
                let embed = THENAR_EMBED * palm_thick;
                let inset = palm_round * (1.0 - std::f32::consts::FRAC_1_SQRT_2) + embed;
                let start = palm_block.from + radial * (palm_block.width[0] - inset)
                    - up * (palm_thick - inset);
                let direction = (palm_block.to - palm_block.from) / length
                    + radial * ((palm_block.width[1] - palm_block.width[0]) / length);
                let end = -(start - knuckles[0]).dot(cut) / direction.dot(cut);
                let heel_corner = start + direction * palm_round;
                let knuckle_corner = start + direction * (end - palm_round);

                let e1 = (knuckle_corner - heel_corner).normalize_or_zero();
                let normal = e1.cross(thumb - heel_corner).normalize_or_zero();
                let e2 = normal.cross(e1);
                let to_2d = move |p: Vec3| -> Vec2 {
                    let d = p - heel_corner;
                    Vec2::new(d.dot(e1), d.dot(e2))
                };
                let a = to_2d(heel_corner);
                let b = to_2d(knuckle_corner);
                let c = to_2d(thumb);
                let base_edge = b - a;
                let side_fn = move |q: Vec2| (q.x - a.x) * base_edge.y - (q.y - a.y) * base_edge.x;
                let apex = side_fn(c);
                let toward_thumb = move |q: Vec2| (side_fn(q) / apex).clamp(0.0, 1.0);
                let edge_half = THENAR_EDGE * palm_thick;
                let thumb_half = FINGER_SLIM * girth[child].thickness;

                let bounds = Aabb3::from_points(&[heel_corner, knuckle_corner, thumb])
                    .expand(thumb_half * 1.5);
                let j_u16 = j as u16;
                parts.push(SdfPart {
                    field: Box::new(move |x, y, z| {
                        let dx = x - heel_corner.x;
                        let dy = y - heel_corner.y;
                        let dz = z - heel_corner.z;
                        let q = Vec2::new(
                            dx * e1.x + dy * e1.y + dz * e1.z,
                            dx * e2.x + dy * e2.y + dz * e2.z,
                        );
                        let half = edge_half + (thumb_half - edge_half) * toward_thumb(q);
                        let round = ROUND * half;
                        let in_plane = triangle_2d(q.x, q.y, a, b, c) + round;
                        let across =
                            (dx * normal.x + dy * normal.y + dz * normal.z).abs() - half + round;
                        let slab = in_plane.max(across).min(0.0)
                            + (in_plane.max(0.0).powi(2) + across.max(0.0).powi(2)).sqrt()
                            - round;
                        slab.max(-(eval_palm_sdf(x, y, z) + embed))
                    }),
                    bounds,
                    cell: CELL,
                    frame: rest_frame(rig, WRIST),
                    skin: Box::new(move |p| {
                        let w = toward_thumb(to_2d(p));
                        let t = w * w * (3.0 - 2.0 * w);
                        blend_skin(eval_palm_skin(p, &metacarpals, PALM_SKIN_FALLOFF), j_u16, t)
                    }),
                    color: Some(PLANAR_COLOR_THENAR),
                });
            } else {
                // Phalanx block
                let g = girth[j];
                let child = CHILD[j] as usize;
                let offset = rig.local_offsets[child];
                let dir = offset.normalize_or_zero();
                let is_tip = CHILD[child] < 0;
                let end_at = if is_tip {
                    g.reach
                } else {
                    offset.length() - GAP * FINGER_SLIM * girth[child].thickness
                };
                let ratio = if g.start > 1e-8 { g.end / g.start } else { 1.0 };
                let block = BlockSpec {
                    from: dir * (GAP * FINGER_SLIM * g.thickness),
                    to: dir * end_at,
                    up: Vec3::Y,
                    width: [FINGER_SLIM * g.start, FINGER_SLIM * g.end],
                    thickness: [FINGER_SLIM * g.thickness, FINGER_SLIM * g.thickness * ratio],
                };
                parts.push(rigid_part(
                    rig,
                    j,
                    Box::new(move |x, y, z| block.eval(x, y, z)),
                    block.bounds(),
                    CELL,
                    Some(PLANAR_COLOR_FINGER),
                ));
            }
        }
    }

    // Palm block
    parts.push(SdfPart {
        field: Box::new(eval_palm_sdf),
        bounds: palm_block.bounds(),
        cell: PALM_CELL,
        frame: rest_frame(rig, WRIST),
        skin: Box::new(move |p| eval_palm_skin(p, &metacarpals, PALM_SKIN_FALLOFF)),
        color: Some(PLANAR_COLOR_PALM),
    });

    // Forearm block
    let f_width = FOREARM_WIDTH * palm_width;
    let f_thick = FOREARM_THICK * palm_width;
    let forearm_block = BlockSpec {
        from: Vec3::new(0.0, 0.0, FOREARM_START),
        to: Vec3::new(0.0, 0.0, FOREARM_START + FOREARM_LENGTH),
        up: Vec3::Y,
        width: [f_width, FOREARM_FLARE * f_width],
        thickness: [f_thick, FOREARM_FLARE * f_thick],
    };
    parts.push(rigid_part(
        rig,
        WRIST,
        Box::new(move |x, y, z| forearm_block.eval(x, y, z)),
        forearm_block.bounds(),
        PALM_CELL,
        Some(PLANAR_COLOR_FOREARM),
    ));

    HandAsset {
        rig: base.rig.clone(),
        mesh: merge_parts(parts),
    }
}

/// Lazy cache of all three derived hand body styles (`Realistic`, `Doll`, `Planar`).
#[derive(Debug, Clone)]
pub struct HandBodies {
    base: HandAsset,
    realistic: Option<HandAsset>,
    doll: Option<HandAsset>,
    planar: Option<HandAsset>,
}

impl HandBodies {
    pub fn new(base: HandAsset) -> Self {
        Self {
            base,
            realistic: None,
            doll: None,
            planar: None,
        }
    }

    /// Access the unmodified base hand asset (used by M2 photo fitting and girth queries).
    pub fn base(&self) -> &HandAsset {
        &self.base
    }

    /// Retrieve or lazily build the hand asset for `style`.
    pub fn get(&mut self, style: HandStyle) -> &HandAsset {
        match style {
            HandStyle::Realistic => self
                .realistic
                .get_or_insert_with(|| build_realistic_asset(&self.base)),
            HandStyle::Doll => self
                .doll
                .get_or_insert_with(|| build_doll_asset(&self.base)),
            HandStyle::Planar => self
                .planar
                .get_or_insert_with(|| build_planar_asset(&self.base)),
        }
    }
}
