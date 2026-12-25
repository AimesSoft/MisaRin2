//! 1:1 port of `src/garment/charts.ts` and `shellField` / `traceDown` (`src/garment/draft.ts`).
//!
//! Provides cylindrical/conical/spherical body surface parameterizations (`TorsoChart`, `SleeveChart`, `LegChart`)
//! with lazy 1-cm tabulated mean radius and inward sphere-tracing over SDF fields.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::{Arc, RwLock};

use glam::{DVec3, Vec3};

use crate::handref::garment::torso::{
    BodyShape, Figure, JOINT_ELBOW_L, JOINT_ELBOW_R, JOINT_SHOULDER_L, JOINT_SHOULDER_R,
    TorsoFrames,
};
use crate::handref::types::HandSide;

use super::specs::{TopSpec, ramp, unit_smoothstep};

/// Signed distance field in body space (meters, negative inside).
pub type Field = Arc<dyn Fn(f64, f64, f64) -> f64 + Send + Sync>;

/// Vertical axis Z, upper oblique ray origin Y, and elevation scale radius (`charts.ts:54-56`).
pub const TORSO_AXIS_Z: f64 = -0.01;
pub const TORSO_TOP: f64 = 1.33;
pub const TORSO_TOP_RADIUS: f64 = 0.17;

/// Distance from shoulder joint to widest bicep section (`charts.ts:218`).
pub const BICEP_AT: f64 = 0.1;

const RADIUS_SAMPLES: usize = 48;
const BLEND: f64 = 0.09;
const GAP_BLEND: f64 = 0.02;
const EXIT_STEP: f64 = 0.003;
const REACH: f64 = 0.6;

/// Drape shell constants (`draft.ts:83-90, 465-466`).
pub const DRAPE_TOP: f64 = 1.3;
pub const DRAPE_CAP: f64 = 0.16;
pub const REST_FROM: f64 = 1.36;
pub const REST_TO: f64 = 1.46;
pub const REST_GAP: f64 = 0.0015;
pub const DRAPE_BELOW_HEM: f64 = 0.05;
pub const GIRDLE_CENTER: DVec3 = DVec3::new(0.0, 1.37, -0.02);
pub const GIRDLE_RADIUS: DVec3 = DVec3::new(0.07, 0.1, 0.11);
pub const GIRDLE_BLEND: f64 = 0.04;

/// 2D chart `(a, b) <-> 3D surface point` (`Chart` in `charts.ts`).
pub trait Chart: Send + Sync {
    /// Surface point at chart coordinates `(a, b)`.
    fn point(&self, a: f64, b: f64) -> DVec3;
    /// Chart coordinates `[a, b]` of a point on or near the surface.
    fn coords(&self, p: DVec3) -> [f64; 2];
    /// Tabulated mean circumference radius at axial coordinate `b`.
    fn radius(&self, b: f64) -> f64;
    /// True when this chart is a `TorsoChart` (used for trunk skinning mask binding in `pattern.ts:123`).
    fn is_torso(&self) -> bool {
        false
    }
}

/// Lazy 1-cm tabulated function (`tabulate` in `charts.ts:249-260`).
struct Tabulated {
    eval: Box<dyn Fn(f64) -> f64 + Send + Sync>,
    table: RwLock<HashMap<i32, f64>>,
}

impl Tabulated {
    fn new(eval: impl Fn(f64) -> f64 + Send + Sync + 'static) -> Self {
        Self {
            eval: Box::new(eval),
            table: RwLock::new(HashMap::new()),
        }
    }

    fn entry(&self, k: i32) -> f64 {
        if let Some(&v) = self.table.read().unwrap().get(&k) {
            return v;
        }
        let v = (self.eval)(k as f64 / 100.0);
        self.table.write().unwrap().insert(k, v);
        v
    }

    fn get(&self, x: f64) -> f64 {
        let scaled = x * 100.0;
        let k = scaled.floor() as i32;
        let v0 = self.entry(k);
        let v1 = self.entry(k + 1);
        v0 + (v1 - v0) * (scaled - k as f64)
    }
}

fn mean_over_turn(mut f: impl FnMut(f64) -> f64) -> f64 {
    let mut sum = 0.0;
    for k in 0..RADIUS_SAMPLES {
        sum += f((TAU * k as f64) / RADIUS_SAMPLES as f64);
    }
    sum / RADIUS_SAMPLES as f64
}

/// Sphere-trace inward from `origin + dir * REACH` along `-dir` (`traceInward` in `charts.ts:231`).
pub fn trace_inward(field: &Field, ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64) -> f64 {
    let mut r = REACH;
    for _ in 0..200 {
        let d = field(ox + dx * r, oy + dy * r, oz + dz * r);
        if d.abs() < 1e-6 {
            return r;
        }
        r -= d;
    }
    r
}

/// Sphere-trace straight downward from `y = 1.9` to locate the shoulder apex (`traceDown` in `draft.ts:472`).
pub fn trace_down(field: &Field, x: f64, z: f64) -> DVec3 {
    let mut y = 1.9;
    for _ in 0..200 {
        let d = field(x, y, z);
        if d.abs() < 1e-6 {
            break;
        }
        y -= d;
    }
    DVec3::new(x, y, z)
}

/// Quadratic smooth union in `f64` (`math/sdf.ts`).
#[inline]
pub fn smooth_union_f64(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// Bitmask of all primitives on `shoulder` or `elbow` of `side` (includes deltoid, matching `body.parts.arm[side]`).
pub fn arm_primitive_mask(figure: &Figure, side: HandSide) -> u32 {
    let (shoulder, elbow) = match side {
        HandSide::Right => (JOINT_SHOULDER_R, JOINT_ELBOW_R),
        HandSide::Left => (JOINT_SHOULDER_L, JOINT_ELBOW_L),
    };
    let mut mask = 0u32;
    for (i, prim) in figure.primitives.iter().enumerate() {
        if i < 31 && (prim.joint == shoulder || prim.joint == elbow) {
            mask |= 1u32 << i;
        }
    }
    mask
}

/// 1:1 `shellField` (`draft.ts:407-429`): trunk + ease merged smoothly with straight elliptic drape tube
/// and the cross-shoulder `GIRDLE` ellipsoid bridging armpit hollows.
pub fn shell_field(spec: &TopSpec, body: &BodyShape, frames: &TorsoFrames) -> Field {
    let drape = spec.drape;
    let hem = spec.hem;
    let ease = spec.ease;
    let resting = ((spec.fabric.thickness as f64) + REST_GAP).min(ease);
    let bottom = hem - DRAPE_BELOW_HEM;
    let shoulder_r_x = (frames.p[JOINT_SHOULDER_R].x as f64).abs();
    let girdle_r = DVec3::new(
        shoulder_r_x + GIRDLE_RADIUS.x,
        GIRDLE_RADIUS.y,
        GIRDLE_RADIUS.z,
    );
    let body_clone = body.clone();
    let trunk_mask = body_clone.trunk_mask;

    Arc::new(move |x: f64, y: f64, z: f64| -> f64 {
        let t = ((DRAPE_TOP - y) / (DRAPE_TOP - hem)).clamp(0.0, 1.0);
        let a = drape.top[0] + (drape.hem[0] - drape.top[0]) * t;
        let b = drape.top[1] + (drape.hem[1] - drape.top[1]) * t;
        let cap = (y - DRAPE_TOP).max(0.0) / DRAPE_CAP;
        let u0 = x / a;
        let v0 = z / b;
        let k0 = (u0 * u0 + v0 * v0 + cap * cap).sqrt();
        let u1 = x / (a * a);
        let v1 = z / (b * b);
        let w1 = cap / DRAPE_CAP;
        let k1 = (u1 * u1 + v1 * v1 + w1 * w1).sqrt();
        let tube_raw = if k1 > 0.0 {
            (k0 * (k0 - 1.0)) / k1
        } else {
            -a.min(b)
        };
        let tube = tube_raw.max(bottom - y);
        let loose = ease + (resting - ease) * ramp(y, REST_FROM, REST_TO);
        let body_d =
            body_clone.distance(Vec3::new(x as f32, y as f32, z as f32), trunk_mask) as f64;
        let trunk = smooth_union_f64(body_d - loose, tube, 0.05);

        let gx = x / girdle_r.x;
        let gy = (y - GIRDLE_CENTER.y) / girdle_r.y;
        let gz = (z - GIRDLE_CENTER.z) / girdle_r.z;
        let g0 = (gx * gx + gy * gy + gz * gz).sqrt();
        let gx1 = gx / girdle_r.x;
        let gy1 = gy / girdle_r.y;
        let gz1 = gz / girdle_r.z;
        let g1 = (gx1 * gx1 + gy1 * gy1 + gz1 * gz1).sqrt();
        let girdle_d = if g1 > 0.0 {
            (g0 * (g0 - 1.0)) / g1
        } else {
            -girdle_r.x.min(girdle_r.y).min(girdle_r.z)
        };
        smooth_union_f64(trunk, girdle_d, GIRDLE_BLEND)
    })
}

/// 1:1 `TorsoChart` (`charts.ts:26-51`).
pub struct TorsoChart {
    pub field: Field,
    radius_table: Tabulated,
}

impl TorsoChart {
    pub fn new(field: Field) -> Arc<Self> {
        let f_for_radius = field.clone();
        let radius_table = Tabulated::new(move |b| {
            mean_over_turn(|a| {
                let p = Self::eval_point(&f_for_radius, a, b);
                p.x.hypot(p.z - TORSO_AXIS_Z)
            })
        });
        Arc::new(Self {
            field,
            radius_table,
        })
    }

    fn eval_point(field: &Field, a: f64, b: f64) -> DVec3 {
        let elevation = if b > TORSO_TOP {
            (b - TORSO_TOP) / TORSO_TOP_RADIUS
        } else {
            0.0
        };
        let oy = b.min(TORSO_TOP);
        let c = elevation.cos();
        let dx = a.sin() * c;
        let dy = elevation.sin();
        let dz = a.cos() * c;
        let r = trace_inward(field, 0.0, oy, TORSO_AXIS_Z, dx, dy, dz);
        DVec3::new(dx * r, oy + dy * r, TORSO_AXIS_Z + dz * r)
    }
}

impl Chart for TorsoChart {
    fn point(&self, a: f64, b: f64) -> DVec3 {
        Self::eval_point(&self.field, a, b)
    }

    fn coords(&self, p: DVec3) -> [f64; 2] {
        let a = p.x.atan2(p.z - TORSO_AXIS_Z);
        if p.y <= TORSO_TOP {
            [a, p.y]
        } else {
            let elevation = (p.y - TORSO_TOP).atan2(p.x.hypot(p.z - TORSO_AXIS_Z));
            [a, TORSO_TOP + elevation * TORSO_TOP_RADIUS]
        }
    }

    fn radius(&self, b: f64) -> f64 {
        self.radius_table.get(b)
    }

    fn is_torso(&self) -> bool {
        true
    }
}

/// Sleeve geometry profile (`SleeveProfile` in `charts.ts:60-71`).
#[derive(Clone)]
pub struct SleeveProfile {
    pub armhole: Vec<DVec3>,
    pub bicep: f64,
    pub end: f64,
    pub length: f64,
    pub arm_mask: u32,
    pub gap: f64,
}

#[derive(Clone)]
struct SleeveCore {
    body: BodyShape,
    shoulder: DVec3,
    axis: DVec3,
    d0: DVec3,
    d1: DVec3,
    loop_psi: Vec<f64>,
    loop_t: Vec<f64>,
    loop_r: Vec<f64>,
    profile: SleeveProfile,
}

impl SleeveCore {
    fn coords(&self, p: DVec3) -> [f64; 2] {
        let q = p - self.shoulder;
        let t = q.dot(self.axis);
        let mut psi = q.dot(self.d1).atan2(q.dot(self.d0));
        if psi < 0.0 {
            psi += TAU;
        }
        [psi, t]
    }

    fn armhole_at(&self, psi: f64) -> [f64; 2] {
        let n = self.loop_psi.len();
        let a = psi.rem_euclid(TAU);
        let mut hi = 0usize;
        while hi < n && self.loop_psi[hi] < a {
            hi += 1;
        }
        let lo = (hi + n - 1) % n;
        hi %= n;
        let raw_span = (self.loop_psi[hi] - self.loop_psi[lo]).rem_euclid(TAU);
        let span = if raw_span == 0.0 { TAU } else { raw_span };
        let w = (a - self.loop_psi[lo]).rem_euclid(TAU) / span;
        [
            self.loop_t[lo] + (self.loop_t[hi] - self.loop_t[lo]) * w,
            self.loop_r[lo] + (self.loop_r[hi] - self.loop_r[lo]) * w,
        ]
    }

    fn direction(&self, psi: f64) -> DVec3 {
        self.d0 * psi.cos() + self.d1 * psi.sin()
    }

    fn cone_radius(&self, t: f64) -> f64 {
        let denom = self.profile.length - BICEP_AT;
        let w = if denom.abs() < 1e-9 {
            0.0
        } else {
            ((t - BICEP_AT) / denom).clamp(0.0, 1.0)
        };
        self.profile.bicep + (self.profile.end - self.profile.bicep) * w
    }

    fn exit(&self, t: f64, dir: DVec3) -> f64 {
        let o = self.shoulder + self.axis * t;
        let inside = |r: f64| -> bool {
            let p = o + dir * r;
            self.body.distance(
                Vec3::new(p.x as f32, p.y as f32, p.z as f32),
                self.profile.arm_mask,
            ) < 0.0
        };
        if !inside(0.0) {
            return 0.0;
        }
        let mut r = 0.0;
        while inside(r + EXIT_STEP) && r < REACH {
            r += EXIT_STEP;
        }
        let mut lo = r;
        let mut hi = r + EXIT_STEP;
        for _ in 0..12 {
            let mid = 0.5 * (lo + hi);
            if inside(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi
    }

    fn point(&self, psi: f64, t: f64) -> DVec3 {
        let [t_a, r_a] = self.armhole_at(psi);
        let dir = self.direction(psi);
        let w = unit_smoothstep((t - t_a) / BLEND);
        let free = r_a + (self.cone_radius(t) - r_a) * w;
        let r =
            free.max(self.exit(t, dir) + self.profile.gap * unit_smoothstep((t - t_a) / GAP_BLEND));
        self.shoulder + self.axis * t + dir * r
    }
}

/// 1:1 `SleeveChart` (`charts.ts:79-175`, referred to as `ArmChart` / `SleeveChart`).
pub struct SleeveChart {
    core: Arc<SleeveCore>,
    radius_table: Tabulated,
}

/// Alias matching task specification naming.
pub type ArmChart = SleeveChart;

impl SleeveChart {
    pub fn new(
        body: &BodyShape,
        shoulder: DVec3,
        axis_end: DVec3,
        profile: SleeveProfile,
    ) -> Arc<Self> {
        let axis = (axis_end - shoulder).normalize();
        let v = profile.armhole[0] - shoulder;
        let d0 = (v - axis * v.dot(axis)).normalize();
        let d1 = axis.cross(d0);

        let mut temp_core = SleeveCore {
            body: body.clone(),
            shoulder,
            axis,
            d0,
            d1,
            loop_psi: Vec::new(),
            loop_t: Vec::new(),
            loop_r: Vec::new(),
            profile,
        };

        let mut samples: Vec<(f64, f64, f64)> = temp_core
            .profile
            .armhole
            .iter()
            .map(|&p| {
                let q = p - shoulder;
                let t = q.dot(axis);
                let [psi, _] = temp_core.coords(p);
                let r = (q - axis * t).length();
                (psi, t, r)
            })
            .collect();
        samples.sort_by(|x, y| x.0.total_cmp(&y.0));
        temp_core.loop_psi = samples.iter().map(|s| s.0).collect();
        temp_core.loop_t = samples.iter().map(|s| s.1).collect();
        temp_core.loop_r = samples.iter().map(|s| s.2).collect();

        let core = Arc::new(temp_core);
        let core_for_radius = core.clone();
        let radius_table = Tabulated::new(move |t| {
            mean_over_turn(|psi| {
                let t_clamped = t.max(core_for_radius.armhole_at(psi)[0]);
                let q = core_for_radius.point(psi, t_clamped) - core_for_radius.shoulder;
                (q - core_for_radius.axis * q.dot(core_for_radius.axis)).length()
            })
        });

        Arc::new(Self { core, radius_table })
    }

    pub fn armhole_at(&self, psi: f64) -> [f64; 2] {
        self.core.armhole_at(psi)
    }
}

impl Chart for SleeveChart {
    fn point(&self, psi: f64, t: f64) -> DVec3 {
        self.core.point(psi, t)
    }

    fn coords(&self, p: DVec3) -> [f64; 2] {
        self.core.coords(p)
    }

    fn radius(&self, t: f64) -> f64 {
        self.radius_table.get(t)
    }
}

/// 1:1 `LegChart` (`charts.ts:181-212`).
pub struct LegChart {
    pub field: Field,
    hip: DVec3,
    axis: DVec3,
    d0: DVec3,
    d1: DVec3,
    radius_table: Tabulated,
}

impl LegChart {
    pub fn new(field: Field, hip: DVec3, ankle: DVec3) -> Arc<Self> {
        let axis = (ankle - hip).normalize();
        let d0 = (DVec3::new(0.0, 0.0, 1.0) - axis * axis.z).normalize();
        let d1 = axis.cross(d0);
        let f_for_radius = field.clone();
        let radius_table = Tabulated::new(move |b| {
            mean_over_turn(|a| {
                let p = Self::eval_point(&f_for_radius, hip, axis, d0, d1, a, b);
                let q = p - hip;
                (q - axis * b).length()
            })
        });
        Arc::new(Self {
            field,
            hip,
            axis,
            d0,
            d1,
            radius_table,
        })
    }

    fn eval_point(
        field: &Field,
        hip: DVec3,
        axis: DVec3,
        d0: DVec3,
        d1: DVec3,
        a: f64,
        b: f64,
    ) -> DVec3 {
        let o = hip + axis * b;
        let d = d0 * a.cos() + d1 * a.sin();
        let r = trace_inward(field, o.x, o.y, o.z, d.x, d.y, d.z);
        o + d * r
    }
}

impl Chart for LegChart {
    fn point(&self, a: f64, b: f64) -> DVec3 {
        Self::eval_point(&self.field, self.hip, self.axis, self.d0, self.d1, a, b)
    }

    fn coords(&self, p: DVec3) -> [f64; 2] {
        let q = p - self.hip;
        [q.dot(self.d1).atan2(q.dot(self.d0)), q.dot(self.axis)]
    }

    fn radius(&self, b: f64) -> f64 {
        self.radius_table.get(b)
    }
}
