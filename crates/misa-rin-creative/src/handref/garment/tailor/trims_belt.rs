//! 1:1 port of `src/garment/trims.ts` and `src/garment/belt.ts`.
//!
//! - `build_collar`: `96 × (6 + 10 + 1)` 3-layer thickened collar leaf mesh (`outer` + `inner` + crisp side-wall)
//!   with collision-free `flare_angles` search against `shell_field` + 12-pass monotone smoothing.
//! - `button_heights`, `place_buttons`, `nearest_vertex`, `skin_weights_for_positions`.
//! - `belt_seat`, `seat_girth`, `build_belt`: full 3D swept leather strap (`TAIL = 0.15, TIP = 0.022`,
//!   3 punched holes), leather `KEEPER`, rounded horn `BUCKLE` & `PRONG`, and cloth belt `LOOPS`.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::{DVec3, Vec3};

use crate::handref::garment::torso::BodyShape;

use super::charts::{Chart, Field, TorsoChart};
use super::cut::{CutHoles, CutOutline, CutRun};
use super::specs::{BeltSpec, COLLAR_OPENING, TopSpec};

// ============================================================================
// 1:1 Collar & Button Placement (`trims.ts`)
// ============================================================================

pub const COLLAR_AROUND: usize = 96;
pub const COLLAR_ROLL: usize = 6;
pub const COLLAR_LEAF: usize = 10;
pub const COLLAR_ROW: usize = COLLAR_ROLL + COLLAR_LEAF + 1;

const COLLAR_SPREAD: f64 = 0.75;
const COLLAR_BELLY: f64 = 0.14;
const FLARE_STEP: f64 = 0.02;
const FLARE_MAX: f64 = 1.9;
const FLARE_SMOOTHING: usize = 12;

/// Skinned 3D collar trim (`SkinnedTrim` in `trims.ts:23-33`).
#[derive(Debug, Clone)]
pub struct SkinnedTrim {
    pub positions: Vec<[f32; 3]>,
    pub index: Vec<u32>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub uv: Vec<[f32; 2]>,
    pub outline: CutOutline,
    /// Middle-surface sample index (`0 .. (COLLAR_AROUND + 1) * COLLAR_ROW`) for each vertex.
    pub middle: Vec<u16>,
}

#[derive(Clone, Copy)]
struct CollarProfile {
    fold: DVec3,
    outward: DVec3,
    width: f64,
    roll: f64,
}

#[inline]
fn smooth_fall(end: f64) -> f64 {
    let t = 1.0 - end;
    let t2 = t * t;
    t2 * t2
}

fn walk_profile(profile: &CollarProfile, flare: f64, mut visit: impl FnMut(DVec3, DVec3)) {
    let mut p = profile.fold;
    let turned = PI - flare - COLLAR_BELLY;
    let leaf = profile.width - profile.roll * (turned - FRAC_PI_2);
    let advance = |pt: &mut DVec3, angle: f64, length: f64| {
        *pt += profile.outward * (angle.sin() * length);
        pt.y += angle.cos() * length;
    };
    let emit = |pt: DVec3, angle: f64, cb: &mut dyn FnMut(DVec3, DVec3)| {
        let mut n = profile.outward * (-angle.cos());
        n.y = angle.sin();
        cb(pt, n);
    };

    emit(p, 0.0, &mut visit);
    for j in 1..=COLLAR_ROLL {
        advance(
            &mut p,
            (turned * (j as f64 - 0.5)) / COLLAR_ROLL as f64,
            (profile.roll * turned) / COLLAR_ROLL as f64,
        );
        emit(p, (turned * j as f64) / COLLAR_ROLL as f64, &mut visit);
    }
    for j in 1..=COLLAR_LEAF {
        advance(
            &mut p,
            turned + (2.0 * COLLAR_BELLY * (j as f64 - 0.5)) / COLLAR_LEAF as f64,
            leaf / COLLAR_LEAF as f64,
        );
        emit(
            p,
            turned + (2.0 * COLLAR_BELLY * j as f64) / COLLAR_LEAF as f64,
            &mut visit,
        );
    }
}

fn flare_angles(profiles: &[CollarProfile], shell: &Field, gap: f64) -> Vec<f64> {
    let clears = |profile: &CollarProfile, flare: f64| -> bool {
        let mut step = 0usize;
        let mut clear = true;
        walk_profile(profile, flare, |p, _| {
            if step > COLLAR_ROLL && shell(p.x, p.y, p.z) < gap {
                clear = false;
            }
            step += 1;
        });
        clear
    };

    let needed: Vec<f64> = profiles
        .iter()
        .map(|profile| {
            let mut flare = 0.0;
            while flare < FLARE_MAX && !clears(profile, flare) {
                flare += FLARE_STEP;
            }
            flare
        })
        .collect();

    let mut flare = needed.clone();
    let n = flare.len();
    for _ in 0..FLARE_SMOOTHING {
        let prev = flare.clone();
        for i in 0..n {
            let left = if i > 0 { prev[i - 1] } else { prev[i] };
            let right = if i + 1 < n { prev[i + 1] } else { prev[i] };
            flare[i] = needed[i].max((left + 2.0 * prev[i] + right) * 0.25);
        }
    }
    flare
}

fn collar_cut(middle: &[DVec3]) -> (Vec<[f32; 2]>, Vec<usize>, CutOutline) {
    let row = COLLAR_ROW;
    let last = COLLAR_ROW - 1;
    let mut uv = vec![[0.0f32; 2]; (COLLAR_AROUND + 1) * row];
    let mut along = 0.0f64;
    for i in 0..=COLLAR_AROUND {
        if i > 0 {
            along += middle[i * row].distance(middle[(i - 1) * row]);
        }
        let mut down = 0.0f64;
        for j in 0..=last {
            let v = i * row + j;
            if j > 0 {
                down += middle[v].distance(middle[v - 1]);
            }
            uv[v] = [along as f32, -down as f32];
        }
    }

    let sides: [(Vec<usize>, bool); 4] = [
        ((0..last).collect(), true),
        ((0..COLLAR_AROUND).map(|i| i * row + last).collect(), true),
        (
            (0..last).map(|j| COLLAR_AROUND * row + last - j).collect(),
            true,
        ),
        (
            (0..COLLAR_AROUND)
                .map(|i| (COLLAR_AROUND - i) * row)
                .collect(),
            false,
        ),
    ];

    let mut ring = Vec::new();
    let mut runs = Vec::with_capacity(4);
    for (side_ring, stitched) in sides {
        let start = ring.len();
        let segments = side_ring.len();
        ring.extend_from_slice(&side_ring);
        runs.push(CutRun {
            start,
            segments,
            stitched,
            lapped: false,
            fold: false,
            dart: false,
        });
    }
    let points: Vec<[f32; 2]> = ring.iter().map(|&v| uv[v]).collect();
    let outline = CutOutline {
        points,
        runs,
        quilt: None,
        holes: None,
        marks: Vec::new(),
    };
    (uv, ring, outline)
}

fn thicken_collar(
    outer: &[[f32; 3]],
    inner: &[[f32; 3]],
    uv: &[[f32; 2]],
    ring: &[usize],
) -> (Vec<[f32; 3]>, Vec<u32>, Vec<[f32; 2]>) {
    let n = outer.len() as u32;
    let mut index = Vec::new();
    for i in 0..COLLAR_AROUND as u32 {
        for j in 0..(COLLAR_ROW - 1) as u32 {
            let a = i * COLLAR_ROW as u32 + j;
            let b = a + COLLAR_ROW as u32;
            index.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
            index.extend_from_slice(&[n + a, n + b, n + a + 1, n + a + 1, n + b, n + b + 1]);
        }
    }
    let rim = 2 * n;
    let count = ring.len() as u32;
    for k in 0..count {
        let a = rim + k;
        let b = rim + ((k + 1) % count);
        index.extend_from_slice(&[a, a + count, b, b, a + count, b + count]);
    }

    let mut positions = Vec::with_capacity(outer.len() * 2 + ring.len() * 2);
    positions.extend_from_slice(outer);
    positions.extend_from_slice(inner);
    for &v in ring {
        positions.push(outer[v]);
    }
    for &v in ring {
        positions.push(inner[v]);
    }

    let mut uvs = Vec::with_capacity(uv.len() * 2 + ring.len() * 2);
    uvs.extend_from_slice(uv);
    uvs.extend_from_slice(uv);
    for &v in ring {
        uvs.push(uv[v]);
    }
    for &v in ring {
        uvs.push(uv[v]);
    }

    (positions, index, uvs)
}

/// 1:1 `skinWeights` (`trims.ts:249-260`).
pub fn skin_weights_for_positions(
    positions: &[[f32; 3]],
    body: &BodyShape,
) -> (Vec<[u16; 4]>, Vec<[f32; 4]>) {
    let mut joints = Vec::with_capacity(positions.len());
    let mut weights = Vec::with_capacity(positions.len());
    for &p in positions {
        let (js, ws) = body.skin_weights(Vec3::from_array(p), body.all_mask);
        joints.push(js);
        weights.push(ws);
    }
    (joints, weights)
}

/// 1:1 `buildCollar` (`trims.ts:56-90`).
pub fn build_collar(
    spec: &TopSpec,
    shell: &Field,
    body: &BodyShape,
    fold: Option<&(dyn Fn(f64) -> DVec3 + Send + Sync)>,
) -> Option<SkinnedTrim> {
    let fall = spec.collar.fall?;
    let fold_fn = fold?;
    let thickness = spec.fabric.thickness as f64;

    let profiles: Vec<CollarProfile> = (0..=COLLAR_AROUND)
        .map(|i| {
            let u = i as f64 / COLLAR_AROUND as f64;
            let tip = smooth_fall(u.min(1.0 - u) * 2.0);
            let angle = COLLAR_OPENING + (TAU - 2.0 * COLLAR_OPENING) * u;
            let dir_sign = if u < 0.5 { 1.0 } else { -1.0 };
            let heading = angle + dir_sign * COLLAR_SPREAD * tip;
            CollarProfile {
                fold: fold_fn(angle),
                outward: DVec3::new(heading.sin(), 0.0, heading.cos()),
                width: fall.width + fall.point * tip,
                roll: thickness,
            }
        })
        .collect();

    let flare = flare_angles(&profiles, shell, thickness);
    let count = (COLLAR_AROUND + 1) * COLLAR_ROW;
    let mut middle = Vec::with_capacity(count);
    let mut outer = Vec::with_capacity(count);
    let mut inner = Vec::with_capacity(count);

    for (i, profile) in profiles.iter().enumerate() {
        walk_profile(profile, flare[i], |p, normal| {
            middle.push(p);
            let o = p + normal * (0.5 * thickness);
            let inn = p - normal * (0.5 * thickness);
            outer.push([o.x as f32, o.y as f32, o.z as f32]);
            inner.push([inn.x as f32, inn.y as f32, inn.z as f32]);
        });
    }

    let (base_uv, ring, outline) = collar_cut(&middle);
    let (positions, index, uv) = thicken_collar(&outer, &inner, &base_uv, &ring);
    let total_verts = positions.len();
    let middle_map: Vec<u16> = (0..total_verts)
        .map(|v| {
            if v < count * 2 {
                (v % count) as u16
            } else {
                ring[(v - count * 2) % ring.len()] as u16
            }
        })
        .collect();
    let (joints, weights) = skin_weights_for_positions(&positions, body);

    Some(SkinnedTrim {
        positions,
        index,
        joints,
        weights,
        uv,
        outline,
        middle: middle_map,
    })
}

/// 1:1 `buttonHeights` (`trims.ts:211-217`).
pub fn button_heights(spec: &TopSpec, neckline: f64) -> Vec<f64> {
    let count = spec.buttons;
    if count == 0 {
        return Vec::new();
    }
    let top = neckline - 0.015;
    let bottom = spec.hem + 0.09;
    let denom = count.saturating_sub(1).max(1) as f64;
    (0..count)
        .map(|b| top + ((bottom - top) * b as f64) / denom)
        .filter(|&y| {
            spec.belt
                .map(|belt| (y - belt.height).abs() > belt.width)
                .unwrap_or(true)
        })
        .collect()
}

/// 1:1 `placeButtons` (`trims.ts:220-230`).
pub fn place_buttons(heights: &[f64], positions: &[[f32; 3]]) -> Vec<u32> {
    heights
        .iter()
        .map(|&y| {
            let mut best = 0u32;
            let mut best_d = f64::INFINITY;
            for (i, p) in positions.iter().enumerate() {
                if p[2] < 0.0 {
                    continue;
                }
                let d = (p[0] as f64).abs() + (p[1] as f64 - y).abs();
                if d < best_d {
                    best = i as u32;
                    best_d = d;
                }
            }
            best
        })
        .collect()
}

/// 1:1 `nearestVertex` (`trims.ts:233-241`).
pub fn nearest_vertex(positions: &[[f32; 3]], target: DVec3) -> u32 {
    let mut best = 0u32;
    let mut best_d2 = f64::INFINITY;
    for (i, p) in positions.iter().enumerate() {
        let q = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let d2 = q.distance_squared(target);
        if d2 < best_d2 {
            best = i as u32;
            best_d2 = d2;
        }
    }
    best
}

// ============================================================================
// 1:1 3D Leather Belt, Keeper, Horn Buckle, Prong & Cloth Loops (`belt.ts`)
// ============================================================================

pub const BELT_ROWS: usize = 5;
pub const BELT_STATIONS: usize = 128;

const RING_SAMPLES: usize = 360;
const BELT_THICKNESS: f64 = 0.0032;
const PLY_GAP: f64 = 0.0004;
const TAIL: f64 = 0.15;
const TIP: f64 = 0.022;
const CLIMB: [f64; 2] = [0.075, 0.032];
const STRAP_STEP: f64 = 0.006;
const TIP_STEPS: usize = 8;

const BUCKLE_HALF: f64 = 0.026;
const BUCKLE_MARGIN: f64 = 0.006;
const BUCKLE_BAR: f64 = 0.008;
const BUCKLE_THICKNESS: f64 = 0.005;
const BUCKLE_CORNER: f64 = 0.007;

const PRONG_WIDTH: f64 = 0.005;
const PRONG_THICKNESS: f64 = 0.003;

const HOLES_FROM: f64 = 0.063;
const HOLES_SPACING: f64 = 0.025;
const HOLES_COUNT: usize = 3;
const HOLES_RADIUS: f32 = 0.0021;

const KEEPER_AT: f64 = 0.045;
const KEEPER_WIDTH: f64 = 0.012;
const KEEPER_THICKNESS: f64 = 0.0022;

const LOOPS_WIDTH: f64 = 0.012;
const LOOPS_THICKNESS: f64 = 0.0016;
const LOOPS_MARGIN: f64 = 0.005;

/// Sub-material identifier for `GarmentPart` (`clothProtocol.ts:33-37`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GarmentPartMaterial {
    Cloth,
    Leather,
    Horn,
}

/// Contiguous index slice sharing one material (`GarmentPart` in `clothProtocol.ts:33-37`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GarmentPart {
    pub material: GarmentPartMaterial,
    pub start: usize,
    pub count: usize,
}

/// Unrolled 3D belt geometry in belt-local coordinates `[at, along, across, up]` (`BeltMesh` in `belt.ts:18-33`).
#[derive(Debug, Clone)]
pub struct BeltMesh {
    pub spec: BeltSpec,
    /// `BELT_STATIONS * BELT_ROWS` 3D points sampled on the pattern-pose shell.
    pub seat: Vec<[f32; 3]>,
    /// Per-vertex `[at, along, across, up]`.
    pub place: Vec<[f32; 4]>,
    pub index: Vec<u32>,
    pub parts: Vec<GarmentPart>,
    pub uv: Vec<[f32; 2]>,
    pub outline: CutOutline,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
}

/// 1:1 `beltSeat` (`belt.ts:136-148`).
pub fn belt_seat(height: f64, width: f64, torso: &TorsoChart) -> Vec<[f32; 3]> {
    let ring: Vec<DVec3> = (0..=RING_SAMPLES)
        .map(|k| torso.point((TAU * k as f64) / RING_SAMPLES as f64, height))
        .collect();
    let mut along = Vec::with_capacity(RING_SAMPLES + 1);
    along.push(0.0);
    for k in 1..=RING_SAMPLES {
        along.push(along[k - 1] + ring[k].distance(ring[k - 1]));
    }
    let total = along[RING_SAMPLES];
    let mut seat = Vec::with_capacity(BELT_STATIONS * BELT_ROWS);
    let mut k = 0usize;
    for station in 0..BELT_STATIONS {
        let target = (total * station as f64) / BELT_STATIONS as f64;
        while k + 1 < RING_SAMPLES && along[k + 1] <= target {
            k += 1;
        }
        let seg = (along[k + 1] - along[k]).max(1e-12);
        let a = (TAU * (k as f64 + (target - along[k]) / seg)) / RING_SAMPLES as f64;
        for row in 0..BELT_ROWS {
            let b = height + width * (row as f64 / (BELT_ROWS - 1) as f64 - 0.5);
            let p = torso.point(a, b);
            seat.push([p.x as f32, p.y as f32, p.z as f32]);
        }
    }
    seat
}

/// 1:1 `seatGirth` (`belt.ts:151-154`).
pub fn seat_girth(seat: &[[f32; 3]]) -> f64 {
    let mid = BELT_ROWS >> 1;
    let ring: Vec<DVec3> = (0..BELT_STATIONS)
        .map(|k| {
            let p = seat[k * BELT_ROWS + mid];
            DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)
        })
        .collect();
    let mut sum = 0.0;
    for k in 0..BELT_STATIONS {
        sum += ring[k].distance(ring[(k + 1) % BELT_STATIONS]);
    }
    sum
}

#[inline]
fn smooth01(t: f64) -> f64 {
    let s = t.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

fn bar_profile(half: f64, bottom: f64, top: f64) -> Vec<[f64; 2]> {
    let c = half.min((top - bottom) * 0.5) * 0.35;
    vec![
        [-half + c, bottom],
        [half - c, bottom],
        [half, bottom + c],
        [half, top - c],
        [half - c, top],
        [-half + c, top],
        [-half, top - c],
        [-half, bottom + c],
    ]
}

fn rounded_rect(a: f64, b: f64, corner: f64, arc: usize) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = Vec::with_capacity(4 * (arc + 1));
    for quarter in 0..4usize {
        let sx = if quarter == 0 || quarter == 3 {
            1.0
        } else {
            -1.0
        };
        let sy = if quarter < 2 { 1.0 } else { -1.0 };
        let x = sx * (a - corner);
        let y = sy * (b - corner);
        for k in 0..=arc {
            let angle = ((quarter as f64 + k as f64 / arc as f64) * PI) * 0.5;
            let dir = [angle.cos(), angle.sin()];
            out.push(([x + dir[0] * corner, y + dir[1] * corner], dir));
        }
    }
    out
}

struct Sweep {
    places: Vec<[f64; 4]>,
    uv: Vec<[f32; 2]>,
    index: Vec<u32>,
    parts: Vec<GarmentPart>,
}

impl Sweep {
    fn new() -> Self {
        Self {
            places: Vec::new(),
            uv: Vec::new(),
            index: Vec::new(),
            parts: Vec::new(),
        }
    }

    fn part(&mut self, material: GarmentPartMaterial) {
        self.parts.push(GarmentPart {
            material,
            start: self.index.len(),
            count: 0,
        });
    }

    fn along(
        &mut self,
        path: &[Box<dyn Fn([f64; 2]) -> [f64; 4]>],
        profile: &[[f64; 2]],
        uv_fn: &dyn Fn(usize, [f64; 2]) -> [f64; 2],
    ) {
        self.walls(path, profile, uv_fn, false);
        for (station, flip) in [(0usize, true), (path.len() - 1, false)] {
            let base = self.places.len() as u32;
            for &pt in profile {
                self.push_vertex(path[station](pt), uv_fn(station, pt));
            }
            for i in 1..(profile.len() - 1) as u32 {
                let (b, c) = if flip {
                    (base + i + 1, base + i)
                } else {
                    (base + i, base + i + 1)
                };
                self.push_triangle(base, b, c);
            }
        }
    }

    fn ring(
        &mut self,
        path: &[Box<dyn Fn([f64; 2]) -> [f64; 4]>],
        profile: &[[f64; 2]],
        uv_fn: &dyn Fn(usize, [f64; 2]) -> [f64; 2],
    ) {
        self.walls(path, profile, uv_fn, true);
    }

    fn walls(
        &mut self,
        path: &[Box<dyn Fn([f64; 2]) -> [f64; 4]>],
        profile: &[[f64; 2]],
        uv_fn: &dyn Fn(usize, [f64; 2]) -> [f64; 2],
        closed_ring: bool,
    ) {
        let total_stations = path.len() + usize::from(closed_ring);
        for (i, &from) in profile.iter().enumerate() {
            let to = profile[(i + 1) % profile.len()];
            let base = self.places.len() as u32;
            for k in 0..total_stations {
                let station_idx = k % path.len();
                for pt in [from, to] {
                    self.push_vertex(path[station_idx](pt), uv_fn(k, pt));
                }
                if k == 0 {
                    continue;
                }
                let a = base + ((k - 1) * 2) as u32;
                self.push_triangle(a, a + 1, a + 2);
                self.push_triangle(a + 1, a + 3, a + 2);
            }
        }
    }

    fn push_vertex(&mut self, place: [f64; 4], uv: [f64; 2]) {
        self.places.push(place);
        self.uv.push([uv[0] as f32, uv[1] as f32]);
    }

    fn push_triangle(&mut self, a: u32, b: u32, c: u32) {
        self.index.extend_from_slice(&[a, b, c]);
        self.parts.last_mut().unwrap().count += 3;
    }
}

fn strap_outline(along: &[f64], half: f64, taper: &dyn Fn(f64) -> f64) -> CutOutline {
    let n = along.len();
    let mut points = Vec::with_capacity(2 * n);
    for &s in along {
        points.push([s as f32, (-half * taper(s)) as f32]);
    }
    for &s in along.iter().rev() {
        points.push([s as f32, (half * taper(s)) as f32]);
    }
    let hole_start = along[n - 1] - TAIL + HOLES_FROM;
    let centers: Vec<[f32; 2]> = (0..HOLES_COUNT)
        .map(|k| [(hole_start + k as f64 * HOLES_SPACING) as f32, 0.0])
        .collect();

    CutOutline {
        points,
        runs: vec![
            CutRun {
                start: 0,
                segments: 2 * n - 1,
                stitched: true,
                lapped: false,
                fold: false,
                dart: false,
            },
            CutRun {
                start: 2 * n - 1,
                segments: 1,
                stitched: false,
                lapped: false,
                fold: false,
                dart: false,
            },
        ],
        quilt: None,
        holes: Some(CutHoles {
            radius: HOLES_RADIUS,
            centers,
        }),
        marks: Vec::new(),
    }
}

fn seat_skin(
    places: &[[f64; 4]],
    seat: &[[f32; 3]],
    body: &BodyShape,
) -> (Vec<[u16; 4]>, Vec<[f32; 4]>) {
    let mid = BELT_ROWS >> 1;
    let stations: Vec<([u16; 4], [f32; 4])> = (0..BELT_STATIONS)
        .map(|k| {
            let p = seat[k * BELT_ROWS + mid];
            body.skin_weights(Vec3::from_array(p), body.all_mask)
        })
        .collect();
    let mut joints = Vec::with_capacity(places.len());
    let mut weights = Vec::with_capacity(places.len());
    for &[at, _, _, _] in places {
        let st = ((at * BELT_STATIONS as f64).round() as isize).rem_euclid(BELT_STATIONS as isize)
            as usize;
        joints.push(stations[st].0);
        weights.push(stations[st].1);
    }
    (joints, weights)
}

/// 1:1 `buildBelt` (`belt.ts:69-133`).
pub fn build_belt(spec: BeltSpec, seat: Vec<[f32; 3]>, body: &BodyShape) -> BeltMesh {
    let half = spec.width * 0.5;
    let mut sweep = Sweep::new();

    // 1. Leather strap + tapered tip
    let length = spec.girth + TAIL;
    let steps = ((length - TIP) / STRAP_STEP).ceil() as usize;
    let mut along = Vec::with_capacity(steps + TIP_STEPS + 1);
    for k in 0..steps {
        along.push(((length - TIP) * k as f64) / steps as f64);
    }
    for k in 0..=TIP_STEPS {
        along.push(length - TIP + TIP * ((PI * k as f64) / (2.0 * TIP_STEPS as f64)).sin());
    }

    let taper = move |s: f64| -> f64 {
        let u = ((s - length + TIP) / TIP).max(0.0);
        (1.0 - u * u * 0.96).max(0.0).sqrt()
    };
    let lift = move |s: f64| -> f64 {
        (BELT_THICKNESS + PLY_GAP) * smooth01((s - spec.girth + CLIMB[0]) / (CLIMB[0] - CLIMB[1]))
    };

    sweep.part(GarmentPartMaterial::Leather);
    let strap_path: Vec<Box<dyn Fn([f64; 2]) -> [f64; 4]>> = along
        .iter()
        .map(|&s| -> Box<dyn Fn([f64; 2]) -> [f64; 4]> {
            let girth = spec.girth;
            Box::new(move |[p, q]: [f64; 2]| [s / girth, 0.0, p * taper(s), lift(s) + q])
        })
        .collect();
    let strap_bar = bar_profile(half, 0.0, BELT_THICKNESS);
    sweep.along(&strap_path, &strap_bar, &|k, [p, _]| {
        let s = along[k.min(along.len() - 1)];
        [s, p * taper(s)]
    });

    let plain = [spec.girth * 0.5, 0.0];
    let blank = move |_: usize, _: [f64; 2]| plain;
    let top = 2.0 * BELT_THICKNESS + PLY_GAP;

    // 2. Leather keeper loop
    sweep.part(GarmentPartMaterial::Leather);
    let keeper_loop = rounded_rect(
        half + KEEPER_THICKNESS * 0.5,
        top * 0.5 + KEEPER_THICKNESS * 0.5,
        KEEPER_THICKNESS,
        2,
    );
    let keeper_path: Vec<Box<dyn Fn([f64; 2]) -> [f64; 4]>> = keeper_loop
        .into_iter()
        .map(|([across, up], out)| -> Box<dyn Fn([f64; 2]) -> [f64; 4]> {
            let girth = spec.girth;
            Box::new(move |[p, q]: [f64; 2]| {
                [
                    KEEPER_AT / girth,
                    p,
                    across + out[0] * q,
                    top * 0.5 + up + out[1] * q,
                ]
            })
        })
        .collect();
    let keeper_bar = bar_profile(
        KEEPER_WIDTH * 0.5,
        -KEEPER_THICKNESS * 0.5,
        KEEPER_THICKNESS * 0.5,
    );
    sweep.ring(&keeper_path, &keeper_bar, &blank);

    // 3. Horn buckle frame + prong
    sweep.part(GarmentPartMaterial::Horn);
    let frame = rounded_rect(BUCKLE_HALF, half + BUCKLE_MARGIN, BUCKLE_CORNER, 6);
    let buckle_path: Vec<Box<dyn Fn([f64; 2]) -> [f64; 4]>> = frame
        .into_iter()
        .map(|([x, y], out)| -> Box<dyn Fn([f64; 2]) -> [f64; 4]> {
            Box::new(move |[p, q]: [f64; 2]| [0.0, x - out[0] * p, y - out[1] * p, top + q])
        })
        .collect();
    let buckle_bar = bar_profile(BUCKLE_BAR * 0.5, 0.0, BUCKLE_THICKNESS);
    sweep.ring(&buckle_path, &buckle_bar, &blank);

    let reach = BUCKLE_HALF + BUCKLE_BAR * 0.5;
    let prong_xs = [-0.004, 0.002, BUCKLE_HALF - BUCKLE_BAR, reach];
    let prong_zs = [-0.001, 0.001, BUCKLE_THICKNESS, BUCKLE_THICKNESS];
    let prong_path: Vec<Box<dyn Fn([f64; 2]) -> [f64; 4]>> = (0..4)
        .map(|k| -> Box<dyn Fn([f64; 2]) -> [f64; 4]> {
            let x = prong_xs[k];
            let z = prong_zs[k];
            let scale_p = if k == 3 { 0.6 } else { 1.0 };
            Box::new(move |[p, q]: [f64; 2]| [0.0, x, p * scale_p, top + z + q])
        })
        .collect();
    let prong_bar = bar_profile(PRONG_WIDTH * 0.5, 0.0, PRONG_THICKNESS);
    sweep.along(&prong_path, &prong_bar, &blank);

    // 4. Cloth belt loops
    sweep.part(GarmentPartMaterial::Cloth);
    let end = half + LOOPS_MARGIN;
    let loop_bar = bar_profile(LOOPS_WIDTH * 0.5, 0.0, LOOPS_THICKNESS);
    for &at in spec.loops {
        let over = (if at * spec.girth < TAIL + LOOPS_WIDTH {
            top
        } else {
            BELT_THICKNESS
        }) + PLY_GAP;
        let pts = [
            [-end, -0.004],
            [-half - 0.0015, over - 0.0015],
            [-half, over],
            [half, over],
            [half + 0.0015, over - 0.0015],
            [end, -0.004],
        ];
        let loop_path: Vec<Box<dyn Fn([f64; 2]) -> [f64; 4]>> = pts
            .into_iter()
            .map(|[across, up]| -> Box<dyn Fn([f64; 2]) -> [f64; 4]> {
                Box::new(move |[p, q]: [f64; 2]| [at, -p, across, up + q])
            })
            .collect();
        sweep.along(&loop_path, &loop_bar, &blank);
    }

    let outline = strap_outline(&along, half, &taper);
    let (joints, weights) = seat_skin(&sweep.places, &seat, body);
    let place: Vec<[f32; 4]> = sweep
        .places
        .iter()
        .map(|&[a, b, c, d]| [a as f32, b as f32, c as f32, d as f32])
        .collect();

    BeltMesh {
        spec,
        seat,
        place,
        index: sweep.index,
        parts: sweep.parts,
        uv: sweep.uv,
        outline,
        joints,
        weights,
    }
}
