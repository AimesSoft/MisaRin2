//! 1:1 port of `src/garment/skirts.ts` and `src/garment/skirtDrape.ts`.
//!
//! - `build_pleated_skirt`: stiffened waistband (`WaistRing`) + 20 unidirectional pressed knife pleats
//!   (`PLEAT_STACK = [0.005, 0.014]`) with `DENSE_CELLS (5+3)` -> `SKIRT_CELLS (4+2)` -> `DENSE_CELLS`
//!   below-knee density transitions (`bridge`) so pleats stay crisp from waist to hem;
//! - `build_flared_skirt`: 2-gore conical sector circle skirt + stiffened waistband;
//! - `SkirtDrape`: ruling coordinates, `place` (hip/knee/board collision-free flare opening),
//!   `gather` (front-of-stool gathering), `lift` (outward & upward skirt toss), and `smooth_skirt`
//!   (damped thigh-back smoothing push while sitting down).

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::{DVec3, Vec3};

use crate::handref::garment::torso::{
    BOARD_DEPTH, BOARD_FRONT, BOARD_ROUND, BOARD_WIDTH, BOARD_Z, BodyShape, Figure, JOINT_KNEE_R,
    JOINT_PELVIS, PrimitiveShape, STOOL_RADIUS, STOOL_ROUND, TorsoFrames, joint_side,
};

use super::cut::{CutOutline, CutRun};
use super::panel_mesh::{Fold, PanelMesh, Sewn, sew, triangulate};
use super::placket_waist::{WaistStop, draft_waistband, waist_chart};
use super::specs::{FlaredSpec, PleatedSpec, ramp, three_smoothstep};

/// Left-side waistband opening angle (`skirts.ts:14`).
pub const OPENING: f64 = FRAC_PI_2;

/// Skirt long-range tether & redrape stretch allowance (`skirtDrape.ts:19`).
pub const SKIRT_STRETCH: f64 = 0.03;

const GORES: usize = 2;
const DENSE_FORWARD: usize = 5;
const DENSE_BACK: usize = 3;
const SKIRT_FORWARD: usize = 4;
const SKIRT_BACK: usize = 2;
pub const PLEAT_STACK: [f64; 2] = [0.005, 0.014];
const STACK_DEPTH: f64 = 0.05;
const WAIST_GAP: f64 = 0.0015;

const DRAPE_SAMPLES: usize = 96;
const DRAPE_STEP: f64 = TAU / DRAPE_SAMPLES as f64;
const DRAPE_WINDOW: isize = 5;
const DRAPE_BLEND: f64 = 0.1;

/// Skinning & tether data (`Hang` in `pattern.ts:173`).
#[derive(Debug, Clone)]
pub struct Hang {
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub anchors: Vec<[f32; 3]>,
    pub leash: Vec<f32>,
    pub clearance: Vec<f32>,
}

/// Complete built skirt (`buildSkirt` output in `skirts.ts:21`).
#[derive(Debug, Clone)]
pub struct BuiltSkirt {
    pub sewn: Sewn,
    pub hang: Hang,
    pub skirt: SkirtDrape,
}

/// Closed lower waistband loop parameterized by normalized arc-length `share ∈ [0, 1)` (`WaistRing` in `skirts.ts:33-54`).
#[derive(Debug, Clone)]
pub struct WaistRing {
    pub length: f64,
    points: Vec<DVec3>,
    along: Vec<f64>,
}

impl WaistRing {
    pub fn new(points: Vec<DVec3>) -> Self {
        let mut along = Vec::with_capacity(points.len());
        along.push(0.0);
        for k in 1..points.len() {
            along.push(along[k - 1] + points[k].distance(points[k - 1]));
        }
        let length = *along.last().unwrap_or(&0.0);
        Self {
            length,
            points,
            along,
        }
    }

    pub fn at(&self, share: f64) -> DVec3 {
        let target = (share - share.floor()) * self.length;
        let k = self
            .along
            .iter()
            .position(|&s| s > target)
            .unwrap_or(self.points.len() - 1)
            .max(1);
        let span = (self.along[k] - self.along[k - 1]).max(1e-12);
        let t = ((target - self.along[k - 1]) / span).clamp(0.0, 1.0);
        self.points[k - 1].lerp(self.points[k], t)
    }

    pub fn outward(&self, share: f64) -> DVec3 {
        let angle = TAU * share - PI;
        DVec3::new(angle.sin(), 0.0, angle.cos())
    }
}

#[derive(Debug, Clone, Copy)]
struct OutDrop {
    out: f64,
    drop: f64,
}

#[inline]
fn cone_profile(flare: f64, down: f64) -> OutDrop {
    OutDrop {
        out: down * flare.sin(),
        drop: down * flare.cos(),
    }
}

#[derive(Debug, Clone, Copy)]
struct Ruling {
    waist: DVec3,
    radial: DVec3,
}

#[derive(Debug, Clone, Copy)]
struct SkirtPoint {
    waist: DVec3,
    radial: DVec3,
    share: f64,
    out: f64,
    drop: f64,
    lift: f64,
}

#[derive(Debug, Clone, Copy)]
struct PleatProfile {
    stack: f64,
    hip: OutDrop,
    hem: OutDrop,
}

fn make_ruling(ring: &WaistRing, share: f64) -> Ruling {
    Ruling {
        waist: ring.at(share),
        radial: ring.outward(share),
    }
}

/// 1:1 `SkirtDrape` (`src/garment/skirtDrape.ts:162-254`).
#[derive(Debug, Clone)]
pub struct SkirtDrape {
    ring: WaistRing,
    hem: f64,
    pleats: Option<PleatProfile>,
    pivot: f64,
    samples: Vec<Ruling>,
    points: Vec<Option<SkirtPoint>>,
}

impl SkirtDrape {
    fn new(ring: WaistRing, hem: f64, pleats: Option<PleatProfile>) -> Self {
        let pivot = pleats.map(|p| p.stack).unwrap_or(0.0);
        let samples = (0..DRAPE_SAMPLES)
            .map(|i| make_ruling(&ring, i as f64 / DRAPE_SAMPLES as f64))
            .collect();
        Self {
            ring,
            hem,
            pleats,
            pivot,
            samples,
            points: Vec::new(),
        }
    }

    pub fn waist_length(&self) -> f64 {
        self.ring.length
    }

    fn record_point(&mut self, vertex: usize, share: f64, od: OutDrop, lift: f64) -> DVec3 {
        let r = make_ruling(&self.ring, share);
        if self.points.len() <= vertex {
            self.points.resize(vertex + 1, None);
        }
        self.points[vertex] = Some(SkirtPoint {
            waist: r.waist,
            radial: r.radial,
            share,
            out: od.out,
            drop: od.drop,
            lift,
        });
        let mut p = r.waist + r.radial * (od.out + lift);
        p.y -= od.drop;
        p
    }

    /// 1:1 `SkirtDrape.lift` (`skirtDrape.ts:187-199`): imparts outward & upward initial velocity
    /// around the waist seam and returns the toss duration in seconds.
    pub fn lift(
        &self,
        bind: &TorsoFrames,
        pose: &TorsoFrames,
        positions: &[[f32; 3]],
        pinned: &[bool],
        velocity: &mut [[f32; 3]],
        speed: f32,
    ) -> f32 {
        let q_pelvis = pose.q[JOINT_PELVIS];
        let p_pelvis = pose.p[JOINT_PELVIS];
        let bind_pelvis = bind.p[JOINT_PELVIS];
        let scale = speed / (self.hem as f32).max(1e-4);

        for (v, entry) in self.points.iter().enumerate() {
            if v >= positions.len() || pinned.get(v).copied().unwrap_or(false) {
                continue;
            }
            let Some(sp) = entry else {
                continue;
            };
            let waist_f = sp.waist.as_vec3();
            let radial_f = sp.radial.as_vec3();
            let root = q_pelvis * (waist_f - bind_pelvis) + p_pelvis;
            let arm = Vec3::from_array(positions[v]) - root;
            let mut outward = q_pelvis * radial_f;
            outward.y = 0.0;
            outward = outward.normalize_or_zero();
            let rise = outward.dot(arm).max(0.0);
            let mut vel = outward * (-arm.y).max(0.0);
            vel.y = rise;
            velocity[v] = (vel * scale).to_array();
        }
        (self.waist_length() as f32) / (std::f32::consts::TAU * speed.max(1e-4))
    }

    /// 1:1 `SkirtDrape.place` (`skirtDrape.ts:201-241`): unfolds the skirt directly from the waist
    /// around posed legs, floor, and rectangular seat board without breaking pleat layering.
    pub fn place(
        &self,
        figure: &Figure,
        bind: &TorsoFrames,
        body: &BodyShape,
        pose: &TorsoFrames,
        positions: &mut [[f32; 3]],
        pinned: &[bool],
        cell: f32,
    ) {
        let lift_waist = waist_support(&self.samples, bind, body, pose, cell as f64 + self.pivot);
        let (supports, up) = opening_angles(
            &self.samples,
            figure,
            bind,
            pose,
            self.hem,
            cell as f64,
            self.pleats,
        );
        let radius = self.ring.length / TAU;
        let bind_pelvis = bind.p[JOINT_PELVIS].as_dvec3();
        let pose_pelvis = pose.p[JOINT_PELVIS].as_dvec3();
        let q_pelvis = pose.q[JOINT_PELVIS];

        for v in 0..pinned.len().min(positions.len()) {
            let mut p = if pinned[v] {
                Vec3::from_array(positions[v]).as_dvec3()
            } else if let Some(Some(sp)) = self.points.get(v) {
                let at = sp.share * DRAPE_SAMPLES as f64;
                let i = at.floor() as usize;
                let frac = at - i as f64;
                let a = supports[i % DRAPE_SAMPLES];
                let b = supports[(i + 1) % DRAPE_SAMPLES];
                let angle = a.0 + (b.0 - a.0) * frac;
                let reach = a.1 + (b.1 - a.1) * frac;
                let diff = angle - sp.out.atan2(sp.drop);
                let delta = if diff.abs() < DRAPE_BLEND {
                    (diff + DRAPE_BLEND).powi(2) / (4.0 * DRAPE_BLEND)
                } else {
                    diff.max(0.0)
                };
                let sin_d = delta.sin();
                let cos_d = delta.cos();
                let span = sp.out * cos_d + sp.drop * sin_d;
                let scale = if self.pleats.is_some() {
                    (2.0 * radius + sp.out)
                        / (radius + (radius * radius + span * (2.0 * radius + sp.out)).sqrt())
                } else {
                    sp.out / span.max(1e-9)
                };
                let excess = if self.pleats.is_some() && pose.board {
                    (span * scale - reach).max(0.0)
                } else {
                    0.0
                };
                let mut pt = sp.waist
                    + sp.radial
                        * (span * scale - excess + self.pivot + (sp.lift - self.pivot) * cos_d);
                let tail = if excess > 0.0 {
                    excess / span.max(1e-9)
                } else {
                    0.0
                };
                pt.y += (sp.lift - self.pivot) * sin_d
                    + (sp.out * sin_d - sp.drop * cos_d) * (scale - tail);
                if tail > 0.0 {
                    pt -= up * (tail * sp.out.hypot(sp.drop));
                }
                pt
            } else {
                Vec3::from_array(positions[v]).as_dvec3()
            };

            let root = self
                .points
                .get(v)
                .and_then(|o| *o)
                .map(|sp| sp.waist)
                .unwrap_or(p);
            p.y += lift_waist(root.x, root.z);
            let local = (p - bind_pelvis).as_vec3();
            let world = (q_pelvis * local).as_dvec3() + pose_pelvis;
            positions[v] = [world.x as f32, world.y as f32, world.z as f32];
        }
    }

    /// 1:1 `SkirtDrape.gather` (`skirtDrape.ts:244-253`): tucks backward-flaring skirt rulings forward
    /// in front of the stool before sitting down so the stool does not pierce inside the skirt.
    pub fn gather(&self, start: &TorsoFrames, positions: &mut [[f32; 3]]) {
        let room = (start.p[JOINT_PELVIS].z - BOARD_FRONT - STOOL_ROUND) as f64;
        for (v, entry) in self.points.iter().enumerate() {
            if v >= positions.len() {
                break;
            }
            let Some(sp) = entry else {
                continue;
            };
            let excess = -sp.radial.z * (sp.out + self.pivot) - sp.waist.z - room;
            if excess <= 0.0 {
                continue;
            }
            let back = -sp.radial.z * sp.out;
            positions[v][2] += excess as f32;
            let dy = (sp.drop * sp.drop + excess * (2.0 * back - excess))
                .max(0.0)
                .sqrt()
                - sp.drop;
            positions[v][1] -= dy as f32;
        }
    }
}

/// 1:1 `smoothSkirt` (`skirtDrape.ts:257-273`): damped forward smoothing force along the back of the thighs
/// during seat-down transitions.
pub fn smooth_skirt(
    frames: &TorsoFrames,
    figure: &Figure,
    positions: &[[f32; 3]],
    velocity: &[[f32; 3]],
    push: &mut [[f32; 3]],
) {
    let pelvis = frames.p[JOINT_PELVIS];
    let release = three_smoothstep(
        (pelvis.z - figure.rest[JOINT_PELVIS].z) as f64,
        0.0,
        STOOL_ROUND as f64,
    ) as f32;
    if release <= 0.0 {
        return;
    }
    let edge = (BOARD_FRONT + 2.0 * STOOL_ROUND).max(pelvis.z + STOOL_RADIUS);
    for i in 0..positions.len().min(velocity.len()).min(push.len()) {
        let x = positions[i];
        let gap = edge - x[2];
        let drop = pelvis.y - x[1];
        if gap <= 0.0 || !(0.12..=0.35).contains(&drop) {
            continue;
        }
        let across = 1.0 - three_smoothstep((x[0].abs()) as f64, 0.12, 0.22) as f32;
        let below = three_smoothstep(drop as f64, 0.12, 0.205) as f32;
        let t_lim = three_smoothstep(drop as f64, 0.27, 0.35) as f32;
        let limit = 280.0 * (1.0 - t_lim);
        let pressure = (2400.0 * gap - 75.0 * velocity[i][2]).clamp(0.0, limit);
        push[i][2] += release * across * below * pressure;
    }
}

fn leg_balls(figure: &Figure, bind: &TorsoFrames, pose: &TorsoFrames) -> Vec<(DVec3, f64)> {
    let inv_pelvis = pose.q[JOINT_PELVIS].inverse();
    let p_pelvis = pose.p[JOINT_PELVIS];
    let bind_pelvis = bind.p[JOINT_PELVIS];
    let mut balls = Vec::new();
    for prim in &figure.primitives {
        if joint_side(prim.joint).is_none() {
            continue;
        }
        let mut add = |pt: Vec3, r: f32| {
            let world = pose.q[prim.joint] * (pt - figure.rest[prim.joint]) + pose.p[prim.joint];
            let local = inv_pelvis * (world - p_pelvis) + bind_pelvis;
            balls.push((local.as_dvec3(), r as f64));
        };
        match prim.shape {
            PrimitiveShape::Cone { a, b, r1, r2 } => {
                add(a, r1);
                add(b, r2);
            }
            PrimitiveShape::Ellipsoid { c, r } => {
                add(c, r.x.max(r.z));
            }
        }
    }
    balls
}

fn inside_pleats(pleats: PleatProfile, along: f64, down: f64, radius: f64) -> bool {
    let seg = |x: f64, y: f64, dx: f64, dy: f64| -> bool {
        let len = dx.hypot(dy);
        (along - x) * dy - (down - y) * dx + radius * len <= 0.0
    };
    seg(0.0, 0.0, pleats.hip.out, pleats.hip.drop)
        && seg(
            pleats.hip.out,
            pleats.hip.drop,
            pleats.hem.out - pleats.hip.out,
            pleats.hem.drop - pleats.hip.drop,
        )
}

fn opening_angles(
    samples: &[Ruling],
    figure: &Figure,
    bind: &TorsoFrames,
    pose: &TorsoFrames,
    hem: f64,
    cell: f64,
    pleats: Option<PleatProfile>,
) -> (Vec<(f64, f64)>, DVec3) {
    let balls = leg_balls(figure, bind, pose);
    let origin = pose.p[JOINT_PELVIS].as_dvec3();
    let bind_pelvis = bind.p[JOINT_PELVIS].as_dvec3();
    let inv_pelvis = pose.q[JOINT_PELVIS].inverse();
    let up = (inv_pelvis * Vec3::Y).as_dvec3();

    let mut edge = 0.0f64;
    if pose.board {
        let half = (BOARD_WIDTH * 0.5 - BOARD_ROUND) as f64;
        let zs = [
            (BOARD_Z - BOARD_DEPTH * 0.5 + BOARD_ROUND) as f64,
            (BOARD_FRONT - BOARD_ROUND) as f64,
        ];
        for x in [-half, half] {
            for z in zs {
                let c_world = DVec3::new(x, (pose.stool - BOARD_ROUND) as f64, z) - origin;
                let corner = (inv_pelvis * c_world.as_vec3()).as_dvec3();
                edge = edge.max(corner.x.hypot(corner.z) + BOARD_ROUND as f64);
            }
        }
    }

    let supports: Vec<(f64, f64)> = samples
        .iter()
        .map(|s| {
            let mut angle = 0.0f64;
            let mut reach = 0.0f64;
            for &(center, radius) in &balls {
                let along = s.radial.dot(center) - s.radial.dot(s.waist);
                reach = reach.max(along + radius + cell);
                let down = (s.waist.y - center.y).max(0.055);
                if let Some(pl) = pleats {
                    if inside_pleats(pl, along, down, radius + cell) {
                        continue;
                    }
                }
                let dist = along.hypot(down).max(1e-9);
                let tangent = along.atan2(down) + ((radius + cell) / dist).min(1.0).asin();
                angle = angle.max(tangent.min(1.86));
            }
            let tilt = up.dot(s.radial);
            let height = origin.y + up.dot(s.waist) - up.dot(bind_pelvis) - cell;
            let vertical = up.y.hypot(tilt).max(1e-9);
            let lean = tilt.atan2(up.y);
            if height < hem * vertical {
                let c = (height / (hem * vertical)).clamp(-1.0, 1.0);
                angle = angle.max(c.acos() - lean);
            }
            if pose.board {
                let reach_to_edge =
                    edge - (s.radial.dot(s.waist) - s.radial.dot(bind_pelvis)) + cell;
                reach = reach.max(reach_to_edge);
                let down = height - pose.stool as f64;
                angle = angle.max((reach_to_edge * up.y).atan2(down + reach_to_edge * tilt));
            }
            (angle, reach)
        })
        .collect();

    let spread: Vec<f64> = (0..DRAPE_SAMPLES)
        .map(|i| {
            let mut peak = 0.0f64;
            for (j, &(ang_j, _)) in supports.iter().enumerate() {
                let gap = i.abs_diff(j);
                let wrap_gap = gap.min(DRAPE_SAMPLES - gap) as f64;
                peak = peak.max(ang_j - 0.72 * DRAPE_STEP * wrap_gap);
            }
            peak
        })
        .collect();

    let result: Vec<(f64, f64)> = (0..DRAPE_SAMPLES)
        .map(|i| {
            let mut sum = 0.0;
            for k in -DRAPE_WINDOW..=DRAPE_WINDOW {
                let idx = (i as isize + k).rem_euclid(DRAPE_SAMPLES as isize) as usize;
                sum += spread[idx];
            }
            (sum / (2 * DRAPE_WINDOW + 1) as f64, supports[i].1)
        })
        .collect();

    (result, up)
}

fn waist_support(
    samples: &[Ruling],
    bind: &TorsoFrames,
    body: &BodyShape,
    pose: &TorsoFrames,
    cell: f64,
) -> impl Fn(f64, f64) -> f64 {
    let limb_mask = body.limb_masks[0] | body.limb_masks[1];
    let bind_pelvis = bind.p[JOINT_PELVIS].as_dvec3();
    let pose_pelvis = pose.p[JOINT_PELVIS].as_dvec3();
    let q_pelvis = pose.q[JOINT_PELVIS];
    let mut pressure: Vec<(DVec3, f64)> = Vec::new();
    for s in samples {
        let local = (s.waist + s.radial * cell - bind_pelvis).as_vec3();
        let world = (q_pelvis * local).as_dvec3() + pose_pelvis;
        let gap = body.distance(world.as_vec3(), limb_mask) as f64;
        if gap < cell {
            pressure.push((s.waist, cell - gap));
        }
    }
    move |x: f64, z: f64| -> f64 {
        let mut lift = 0.0f64;
        for &(at, l) in &pressure {
            let d = (at.x - x).hypot(at.z - z);
            lift = lift.max(l * (1.0 - three_smoothstep(d, 0.0, 0.2)));
        }
        lift
    }
}

/// 1:1 `buildSkirt` for `PleatedSpec` (`skirts.ts:21-30, 127-216`).
pub fn build_pleated_skirt(spec: &PleatedSpec, figure: &Figure, body: &BodyShape) -> BuiltSkirt {
    let chart = waist_chart(&spec.waist, body);
    let stops = vec![
        WaistStop {
            node: "B".to_string(),
            angle: -PI,
        },
        WaistStop {
            node: "B".to_string(),
            angle: PI,
        },
    ];
    let wb = draft_waistband(&spec.waist, chart, &stops, OPENING, true);
    let mut sewn = sew(&wb.nodes, &wb.curves, &[wb.panel], None, spec.cell);
    let ring = WaistRing::new(
        sewn.curves["waist-0"]
            .iter()
            .map(|&v| sewn.points[v as usize])
            .collect(),
    );
    let knee_y = figure.rest[JOINT_KNEE_R].y as f64;
    let skirt = add_pleats(spec, &ring, &mut sewn, knee_y);
    let hang = hanging(&sewn, &ring);
    BuiltSkirt { sewn, hang, skirt }
}

/// 1:1 `buildSkirt` for `FlaredSpec` (`skirts.ts:21-30, 67-112`).
pub fn build_flared_skirt(spec: &FlaredSpec, body: &BodyShape) -> BuiltSkirt {
    let chart = waist_chart(&spec.waist, body);
    let stops = vec![
        WaistStop {
            node: "B".to_string(),
            angle: -PI,
        },
        WaistStop {
            node: "B".to_string(),
            angle: PI,
        },
    ];
    let wb = draft_waistband(&spec.waist, chart, &stops, OPENING, true);
    let mut sewn = sew(&wb.nodes, &wb.curves, &[wb.panel], None, spec.cell);
    let ring = WaistRing::new(
        sewn.curves["waist-0"]
            .iter()
            .map(|&v| sewn.points[v as usize])
            .collect(),
    );
    let skirt = add_flare(spec, &ring, &mut sewn);
    let hang = hanging(&sewn, &ring);
    BuiltSkirt { sewn, hang, skirt }
}

fn plain_panel(
    vertices: Vec<u32>,
    triangles: Vec<u32>,
    uv: Vec<[f32; 2]>,
    outline: CutOutline,
) -> PanelMesh {
    let n = vertices.len();
    PanelMesh {
        vertices,
        button_rows: Vec::new(),
        triangles,
        uv,
        gather: vec![1.0; n],
        stiffness: vec![1.0; n],
        outline,
    }
}

fn add_flare(spec: &FlaredSpec, ring: &WaistRing, sewn: &mut Sewn) -> SkirtDrape {
    let mut skirt = SkirtDrape::new(ring.clone(), spec.length, None);
    let inner = skirt.waist_length() / spec.sweep;
    let flare_angle = (spec.sweep / TAU).clamp(-1.0, 1.0).asin();
    let top = sewn.curves["waist-0"].clone();
    let rows = (spec.length / spec.cell).round().max(1.0) as usize;

    let mut place = |pts: &mut Vec<DVec3>, share: f64, down: f64| -> u32 {
        let vid = pts.len();
        let pt = skirt.record_point(vid, share, cone_profile(flare_angle, down), 0.0);
        pts.push(pt);
        vid as u32
    };

    let starts: Vec<usize> = (0..GORES)
        .map(|g| ((top.len() - 1) as f64 * ((g as f64 + 0.5) / GORES as f64)).round() as usize)
        .collect();
    let share_of = |k: usize| k as f64 / (top.len() - 1) as f64;

    let seams: Vec<Vec<u32>> = starts
        .iter()
        .map(|&k| {
            let sh = share_of(k);
            let mut s = Vec::with_capacity(rows + 1);
            s.push(top[k]);
            for r in 0..rows {
                s.push(place(
                    &mut sewn.points,
                    sh,
                    (spec.length * (r + 1) as f64) / rows as f64,
                ));
            }
            s
        })
        .collect();

    for g in 0..GORES {
        let from = starts[g];
        let to = starts[(g + 1) % GORES] + if g + 1 == GORES { top.len() - 1 } else { 0 };
        let s0 = share_of(from);
        let s1 = share_of(to);
        let middle = 0.5 * (s0 + s1);
        let flat = |share: f64, down: f64| -> [f64; 2] {
            let angle = (share - middle) * spec.sweep;
            let r = inner + down;
            [angle.sin() * r, -angle.cos() * r]
        };

        let upper: Vec<u32> = (0..=(to - from))
            .map(|i| top[(from + i) % (top.len() - 1)])
            .collect();
        let hem_count = (((inner + spec.length) * spec.sweep * (s1 - s0)) / spec.cell)
            .round()
            .max(2.0) as usize;
        let hem_share = |k: usize| s0 + ((s1 - s0) * k as f64) / hem_count as f64;

        let mut outline_v: Vec<u32> = Vec::new();
        let mut outline_at: Vec<[f64; 2]> = Vec::new();
        let mut runs: Vec<CutRun> = Vec::new();

        let mut push_side = |stitched: bool, line: Vec<(u32, [f64; 2])>| {
            runs.push(CutRun {
                start: outline_v.len(),
                segments: line.len() - 1,
                stitched,
                lapped: false,
                fold: false,
                dart: false,
            });
            for (v, at) in line
                .into_iter()
                .take_while(|_| true)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .skip(1)
                .rev()
            {
                outline_v.push(v);
                outline_at.push(at);
            }
        };

        let on_seam = |share: f64, line: &[u32]| -> Vec<(u32, [f64; 2])> {
            line.iter()
                .enumerate()
                .map(|(k, &v)| (v, flat(share, (spec.length * k as f64) / rows as f64)))
                .collect()
        };

        // CCW: left seam down, hem right, right seam up, waist left
        push_side(false, on_seam(s0, &seams[g]));
        let hem_line: Vec<(u32, [f64; 2])> = (0..=hem_count)
            .map(|k| {
                let sh = hem_share(k);
                let v = if k == 0 {
                    seams[g][rows]
                } else if k == hem_count {
                    seams[(g + 1) % GORES][rows]
                } else {
                    place(&mut sewn.points, sh, spec.length)
                };
                (v, flat(sh, spec.length))
            })
            .collect();
        push_side(true, hem_line);

        let mut right_seam = on_seam(s1, &seams[(g + 1) % GORES]);
        right_seam.reverse();
        push_side(false, right_seam);

        let mut waist_line: Vec<(u32, [f64; 2])> = upper
            .iter()
            .enumerate()
            .map(|(i, &v)| (v, flat(share_of(from + i), 0.0)))
            .collect();
        waist_line.reverse();
        push_side(false, waist_line);

        let flat_outline: Vec<f64> = outline_at.iter().flat_map(|&[u, v]| [u, v]).collect();
        let fine = triangulate(&flat_outline, spec.cell, &format!("skirt-{g}"), None);
        let mut vertices = outline_v;
        for i in (vertices.len() * 2..fine.uv.len()).step_by(2) {
            let u = fine.uv[i];
            let v = fine.uv[i + 1];
            let r = u.hypot(v);
            let share = middle + u.atan2(-v) / spec.sweep;
            vertices.push(place(&mut sewn.points, share, r - inner));
        }
        let uv_f32: Vec<[f32; 2]> = fine
            .uv
            .chunks_exact(2)
            .map(|c| [c[0] as f32, c[1] as f32])
            .collect();
        let outline_pts: Vec<[f32; 2]> = outline_at
            .iter()
            .map(|&[u, v]| [u as f32, v as f32])
            .collect();
        sewn.panels.push(plain_panel(
            vertices,
            fine.triangles,
            uv_f32,
            CutOutline {
                points: outline_pts,
                runs,
                quilt: None,
                holes: None,
                marks: Vec::new(),
            },
        ));
    }

    skirt
}

fn add_pleats(spec: &PleatedSpec, ring: &WaistRing, sewn: &mut Sewn, knee_y: f64) -> SkirtDrape {
    let top = (STACK_DEPTH / spec.cell).ceil() as usize;
    let depth = top as f64 * spec.cell;
    let extra_rows = if spec.length > depth {
        (((spec.length - depth) * (SKIRT_FORWARD + SKIRT_BACK) as f64) / spec.pitch).ceil() as usize
    } else {
        0
    };
    let rows = (top + extra_rows).max(top + 1);

    let profile = |down: f64| -> OutDrop {
        let upper = cone_profile(spec.yoke.flare, down.min(spec.yoke.depth));
        let lower = cone_profile(spec.flare, (down - spec.yoke.depth).max(0.0));
        OutDrop {
            out: upper.out + lower.out,
            drop: WAIST_GAP + upper.drop + lower.drop,
        }
    };

    let mut skirt = SkirtDrape::new(
        ring.clone(),
        spec.length,
        Some(PleatProfile {
            stack: PLEAT_STACK[1],
            hip: profile(spec.yoke.depth),
            hem: profile(spec.length),
        }),
    );

    let knee_drop = spec.waist.top - spec.waist.width - knee_y;
    let mut vertices: Vec<u32> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut triangles: Vec<u32> = Vec::new();

    #[derive(Clone, Copy)]
    struct RowLine {
        start: usize,
        cells: usize,
        forward: usize,
    }
    let mut lines: Vec<RowLine> = Vec::with_capacity(rows + 1);

    for row in 0..=rows {
        let d = if row <= top {
            row as f64 * spec.cell
        } else {
            depth + (spec.length - depth) * (row - top) as f64 / (rows - top) as f64
        };
        let at = profile(d);
        let (forward, back) = if row <= top || at.drop >= knee_drop {
            (DENSE_FORWARD, DENSE_BACK)
        } else {
            (SKIRT_FORWARD, SKIRT_BACK)
        };
        let cells = forward + back;
        let columns = cells * spec.pleats;
        let start = vertices.len();
        lines.push(RowLine {
            start,
            cells,
            forward,
        });
        let girth = skirt.waist_length() + TAU * at.out;
        let stack = PLEAT_STACK[0] + (PLEAT_STACK[1] - PLEAT_STACK[0]) * ramp(d, 0.0, STACK_DEPTH);
        let shown = girth / spec.pleats as f64;
        let hidden = (spec.pitch - shown) * 0.5;

        for column in 0..=columns {
            let k = column / cells;
            let c = column - k * cells;
            let onward = c <= forward;
            let walked = if onward {
                ((shown + hidden) * c as f64) / forward as f64
            } else {
                shown + hidden + (hidden * (c - forward) as f64) / back as f64
            };
            let along = if onward {
                walked
            } else {
                2.0 * (shown + hidden) - walked
            };
            let lift = stack
                * if onward {
                    c as f64 / forward as f64
                } else {
                    (cells - c) as f64 / back as f64
                };
            uv.push([(k as f64 * spec.pitch + walked) as f32, (-d) as f32]);
            let vid = if column == columns {
                vertices[start]
            } else {
                let id = sewn.points.len();
                let pt = skirt.record_point(id, (k as f64 * shown + along) / girth, at, lift);
                sewn.points.push(pt);
                id as u32
            };
            vertices.push(vid);
            if row == 0 {
                sewn.pinned.insert(vid);
            }
        }
    }

    let bridge = |tris: &mut Vec<u32>, a: usize, end_a: usize, b: usize, end_b: usize| {
        let mut i = a;
        let mut j = b;
        let span_a = (end_a - a).max(1) as f64;
        let span_b = (end_b - b).max(1) as f64;
        while i < end_a || j < end_b {
            let next_a = if i < end_a {
                (i - a) as f64 + 0.5
            } else {
                f64::INFINITY
            } / span_a;
            let next_b = if j < end_b {
                (j - b) as f64 + 0.5
            } else {
                f64::INFINITY
            } / span_b;
            if next_a < next_b {
                tris.extend_from_slice(&[i as u32, j as u32, (i + 1) as u32]);
                i += 1;
            } else {
                tris.extend_from_slice(&[i as u32, j as u32, (j + 1) as u32]);
                j += 1;
            }
        }
    };

    let crease_f32 = spec.crease as f32;
    for row in 0..rows {
        let upper = lines[row];
        let lower = lines[row + 1];
        for k in 0..spec.pleats {
            let a = upper.start + k * upper.cells;
            let b = lower.start + k * lower.cells;
            let outer_a = a + upper.forward;
            let outer_b = b + lower.forward;
            sewn.folds.push(Fold {
                a: vertices[outer_a],
                b: vertices[outer_b],
                angle: crease_f32,
            });
            sewn.folds.push(Fold {
                a: vertices[a],
                b: vertices[b],
                angle: -crease_f32,
            });
            if upper.cells == lower.cells {
                for j in 0..upper.cells {
                    let u = (a + j) as u32;
                    let v = (b + j) as u32;
                    if j % 2 == 1 {
                        triangles.extend_from_slice(&[u, v, v + 1, u, v + 1, u + 1]);
                    } else {
                        triangles.extend_from_slice(&[u, v, u + 1, u + 1, v, v + 1]);
                    }
                }
            } else {
                bridge(&mut triangles, a, outer_a, b, outer_b);
                bridge(
                    &mut triangles,
                    outer_a,
                    a + upper.cells,
                    outer_b,
                    b + lower.cells,
                );
            }
        }
    }

    let sides: [Vec<usize>; 4] = [
        (0..rows).map(|r| lines[r].start).collect(),
        (0..lines[rows].cells * spec.pleats)
            .map(|c| lines[rows].start + c)
            .collect(),
        (0..rows)
            .map(|r| lines[rows - r].start + lines[rows - r].cells * spec.pleats)
            .collect(),
        (0..lines[0].cells * spec.pleats)
            .map(|c| lines[0].cells * spec.pleats - c)
            .collect(),
    ];

    let mut outline_pts = Vec::new();
    let mut runs = Vec::with_capacity(4);
    let mut start = 0usize;
    for (i, side) in sides.iter().enumerate() {
        for &v in side {
            outline_pts.push(uv[v]);
        }
        runs.push(CutRun {
            start,
            segments: side.len(),
            stitched: i == 1,
            lapped: false,
            fold: i % 2 == 0,
            dart: false,
        });
        start += side.len();
    }

    sewn.panels.push(plain_panel(
        vertices,
        triangles,
        uv,
        CutOutline {
            points: outline_pts,
            runs,
            quilt: None,
            holes: None,
            marks: Vec::new(),
        },
    ));

    skirt
}

fn hanging(sewn: &Sewn, ring: &WaistRing) -> Hang {
    let n = sewn.points.len();
    let pelvis = JOINT_PELVIS as u16;
    let joints = vec![[pelvis, 0, 0, 0]; n];
    let weights = vec![[1.0f32, 0.0, 0.0, 0.0]; n];
    let mut anchors: Vec<[f32; 3]> = sewn
        .points
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let mut leash = vec![0.0f32; n];

    for panel in sewn.panels.iter().skip(1) {
        for &v in &panel.vertices {
            if sewn.pinned.contains(&v) {
                continue;
            }
            let pt = sewn.points[v as usize];
            let share = (pt.x.atan2(pt.z) + PI) / TAU;
            let anchor = ring.at(share);
            anchors[v as usize] = [anchor.x as f32, anchor.y as f32, anchor.z as f32];
            leash[v as usize] = (anchor.distance(pt) * (1.0 + SKIRT_STRETCH)) as f32;
        }
    }

    Hang {
        joints,
        weights,
        anchors,
        leash,
        clearance: vec![f32::INFINITY; n],
    }
}
