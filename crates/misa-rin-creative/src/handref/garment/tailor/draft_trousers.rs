//! 1:1 port of `src/garment/draftTrousers.ts`.
//!
//! Drafts tailored 4-panel-per-leg trousers (8 leg sub-panels split along pressed front & back creases
//! so mesh edges align strictly with the creases + stiffened waistband):
//! - Left & right `LegChart` clipped at midline `x = 0`;
//! - Exact arc-length crotch fork (`FRONT_RISE_SHARE = 0.45`, `FRONT_ANGLE_SHARE = 0.46`);
//! - Front waist drop (`FRONT_DROP = 0.014`) & back waist lift (`BACK_LIFT = 0.012`);
//! - Fly & slant-pocket double-layer stiffness taper (`LINED_STIFFNESS = 2.0`), J-stitch fly mark,
//!   slant pocket groove + topstitch, back welt pocket & back dart;
//! - Pressed front & back leg creases ramping from `CREASE_FROM = 0.075` to `CREASE_FULL = 0.21`.

use std::f64::consts::PI;
use std::sync::Arc;

use glam::{DVec3, Vec3};

use crate::handref::garment::torso::{
    BodyShape, JOINT_ANKLE_L, JOINT_ANKLE_R, JOINT_HIP_L, JOINT_HIP_R, JOINT_KNEE_L, JOINT_KNEE_R,
    TorsoFrames,
};

use super::charts::{Chart, Field, LegChart, TORSO_AXIS_Z, smooth_union_f64};
use super::panel_mesh::{DraftCurve, DraftMark, DraftOutlineSeg, DraftPanel};
use super::placket_waist::{WaistStop, draft_waistband, waist_chart};
use super::specs::{TrousersSpec, bisect, ramp, three_smoothstep};

const PATH_SAMPLES: usize = 48;
const FRONT_RISE_SHARE: f64 = 0.45;
const FRONT_ANGLE_SHARE: f64 = 0.46;
const FRONT_DROP: f64 = 0.014;
const BACK_LIFT: f64 = 0.012;
const HIP_BLEND: f64 = 0.045;
const LINED_STIFFNESS: f64 = 2.0;
const THIGH_CAP: f64 = 1.5;
const THIGH_LINE: f64 = 0.14;
const CREASE_FROM: f64 = 0.075;
const CREASE_FULL: f64 = 0.21;
const CROTCH_CENTER: DVec3 = DVec3::new(0.0, 0.9, TORSO_AXIS_Z);

const FLY_WIDTH: f64 = 0.034;
const FLY_DEPTH: f64 = 0.175;
const FLY_TURN: f64 = 0.05;

const SLANT_INSET: f64 = 0.04;
const SLANT_DEPTH: f64 = 0.175;
const SLANT_STITCH: f64 = 0.006;
const FRONT_REACH: f64 = 0.3;

const WELT_DEPTH: f64 = 0.075;
const WELT_WIDTH: f64 = 0.115;
const WELT_HEIGHT: f64 = 0.011;
const WELT_SHIFT: f64 = 0.022;

/// Drafted trousers output ready for `sew()`.
pub struct DraftedTrousers {
    pub nodes: Vec<(String, DVec3)>,
    pub curves: Vec<(String, DraftCurve)>,
    pub panels: Vec<DraftPanel>,
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn lining(across: f64, width: f64, down: f64, depth: f64, taper: f64) -> f64 {
    let coverage =
        (1.0 - three_smoothstep(across, width * 0.5, width)) * ramp(depth - down, 0.0, taper);
    lerp(1.0, LINED_STIFFNESS, coverage)
}

fn fork_angle(at: &dyn Fn(f64) -> DVec3, start: f64, end: f64) -> f64 {
    let arc: Vec<DVec3> = (0..=PATH_SAMPLES)
        .map(|i| at(lerp(start, end, i as f64 / PATH_SAMPLES as f64)))
        .collect();
    let mut lengths = Vec::with_capacity(PATH_SAMPLES + 1);
    lengths.push(0.0);
    for i in 1..arc.len() {
        lengths.push(lengths[i - 1] + arc[i].distance(arc[i - 1]));
    }
    let target = lengths[PATH_SAMPLES] * FRONT_RISE_SHARE;
    let j = lengths
        .iter()
        .position(|&d| d >= target)
        .unwrap_or(PATH_SAMPLES)
        .max(1);
    let span = (lengths[j] - lengths[j - 1]).max(1e-12);
    let frac = ((target - lengths[j - 1]) / span).clamp(0.0, 1.0);
    lerp(start, end, (j as f64 - 1.0 + frac) / PATH_SAMPLES as f64)
}

fn fly_path(chart: &LegChart, sign: f64, waistline: f64) -> Vec<[f64; 2]> {
    let bottom = waistline - FLY_DEPTH;
    (0..=PATH_SAMPLES)
        .map(|k| {
            let y = waistline - (FLY_DEPTH * k as f64) / PATH_SAMPLES as f64;
            let turn = ramp(bottom + FLY_TURN - y, 0.0, FLY_TURN);
            let x = sign * FLY_WIDTH * (1.0 - turn * turn).max(0.0).sqrt();
            let z = bisect(|z| (chart.field)(x, y, z), 0.0, FRONT_REACH);
            chart.coords(DVec3::new(x, y, z))
        })
        .collect()
}

struct PocketMarks {
    slant: Vec<DraftMark>,
    back_out: Vec<DraftMark>,
    back_in: Vec<DraftMark>,
}

fn pocket_marks(
    chart: &LegChart,
    angle_front: f64,
    angle_side: f64,
    angle_back: f64,
    top_front: f64,
    top_side: f64,
    top_back: f64,
) -> PocketMarks {
    let _ = angle_front;
    let turn = |distance: f64, b: f64| distance / chart.radius(b).max(1e-6);
    let outward = if angle_side >= 0.0 { 1.0 } else { -1.0 };
    let t_side = turn(SLANT_INSET, top_side);
    let slant = vec![
        [
            angle_side - outward * t_side,
            top_side + ((top_front - top_side) * t_side) / angle_side.abs().max(1e-6),
        ],
        [angle_side, top_side + SLANT_DEPTH],
    ];
    let slant_stitch: Vec<[f64; 2]> = slant
        .iter()
        .map(|&[a, t]| [a - outward * turn(SLANT_STITCH, t), t])
        .collect();

    let b = top_back + WELT_DEPTH;
    let welt = |towards: f64| -> Vec<DraftMark> {
        let end = angle_back + towards * turn(WELT_WIDTH * 0.5 - towards * outward * WELT_SHIFT, b);
        let upper = b - WELT_HEIGHT * 0.5;
        let lower = b + WELT_HEIGHT * 0.5;
        vec![
            DraftMark {
                path: vec![
                    [angle_back, upper],
                    [end, upper],
                    [end, lower],
                    [angle_back, lower],
                ],
                groove: true,
                stitched: false,
            },
            DraftMark {
                path: vec![[angle_back, b], [end, b]],
                groove: true,
                stitched: false,
            },
        ]
    };

    let dart = angle_back - outward * turn(WELT_SHIFT, b);
    let mut back_out = welt(-outward);
    back_out.push(DraftMark {
        path: vec![[dart, top_back], [dart, b - WELT_HEIGHT * 0.5]],
        groove: true,
        stitched: false,
    });

    PocketMarks {
        slant: vec![
            DraftMark {
                path: slant,
                groove: true,
                stitched: false,
            },
            DraftMark {
                path: slant_stitch,
                groove: false,
                stitched: true,
            },
        ],
        back_out,
        back_in: welt(outward),
    }
}

fn leg_field(
    spec: &TrousersSpec,
    body: &BodyShape,
    hip: DVec3,
    knee: DVec3,
    ankle: DVec3,
    waistline: f64,
) -> Field {
    let ease = spec.ease;
    let waist_ease = spec.waist.ease;
    let leg = spec.leg;
    let rise = spec.rise;
    let axis = (ankle - hip).normalize();
    let knee_at = (knee - hip).dot(axis);
    let end = ankle.distance(hip);
    let sign = if hip.x >= 0.0 { 1.0 } else { -1.0 };
    let outward = DVec3::new(-axis.y * sign, axis.x * sign, 0.0).normalize();
    let trunk_mask = body.trunk_mask;
    let hip_width = leg.thigh[0].min(bisect(
        |w| {
            body.distance(
                Vec3::new((hip.x + sign * w) as f32, hip.y as f32, hip.z as f32),
                trunk_mask,
            ) as f64
        },
        0.0,
        FRONT_REACH,
    ));
    let body_clone = body.clone();

    Arc::new(move |x: f64, y: f64, z: f64| -> f64 {
        let drop = (hip.y - y).max(0.0);
        let sample_y = hip.y - drop + rise * three_smoothstep(drop, 0.0, THIGH_LINE);
        let trunk = body_clone.distance(Vec3::new(x as f32, sample_y as f32, z as f32), trunk_mask)
            as f64
            - ease;

        let mut q = DVec3::new(x, y, z) - hip;
        let t = q.dot(axis);
        let lower = t >= knee_at;
        let (from, to) = if lower {
            (leg.knee, leg.hem)
        } else {
            (leg.thigh, leg.knee)
        };
        let share = if lower {
            ramp(t, knee_at, end)
        } else {
            ramp(t, THIGH_LINE, knee_at)
        };
        let depth = lerp(from[1], to[1], share);
        q -= axis * t;
        let side = q.dot(outward);
        let width = if side > 0.0 && t < THIGH_LINE {
            lerp(
                hip_width,
                leg.thigh[0],
                three_smoothstep(t, 0.0, THIGH_LINE),
            )
        } else {
            lerp(from[0], to[0], share)
        };
        let deep = (q - outward * side).length();
        let cap = (-t).max(0.0) / THIGH_CAP;
        let u = (deep * width) / depth;
        let tube = (side * side + u * u + cap * cap).sqrt() - width;
        let hip_shape = smooth_union_f64(trunk, tube, HIP_BLEND);
        if y <= hip.y {
            return hip_shape;
        }
        let top = body_clone.distance(Vec3::new(x as f32, waistline as f32, z as f32), trunk_mask)
            as f64
            - waist_ease;
        lerp(top, hip_shape, ramp(waistline - y, 0.0, waistline - hip.y))
    })
}

/// 1:1 `draftTrousers` (`draftTrousers.ts:48-170`).
pub fn draft_trousers(
    spec: &TrousersSpec,
    body: &BodyShape,
    frames: &TorsoFrames,
) -> DraftedTrousers {
    let waist = spec.waist;
    let waistline = waist.top - waist.width;
    let band = waist_chart(&waist, body);

    struct LegInfo {
        s: &'static str,
        sign: f64,
        chart: Arc<LegChart>,
        field: Field,
        knee_at: f64,
        length: f64,
    }

    let leg_configs = [
        ("R", -1.0f64, JOINT_HIP_R, JOINT_KNEE_R, JOINT_ANKLE_R),
        ("L", 1.0f64, JOINT_HIP_L, JOINT_KNEE_L, JOINT_ANKLE_L),
    ];

    let legs: Vec<LegInfo> = leg_configs
        .into_iter()
        .map(|(s, sign, j_hip, j_knee, j_ankle)| {
            let hip = frames.p[j_hip].as_dvec3();
            let knee = frames.p[j_knee].as_dvec3();
            let ankle = frames.p[j_ankle].as_dvec3();
            let field = leg_field(spec, body, hip, knee, ankle, waistline);
            let f_clip = field.clone();
            let clipped: Field =
                Arc::new(move |x: f64, y: f64, z: f64| f_clip(x, y, z).max(-sign * x));
            let chart = LegChart::new(clipped, hip, ankle);
            let knee_at = chart.coords(knee)[1];
            let length = hip.distance(ankle) + spec.hem;
            LegInfo {
                s,
                sign,
                chart,
                field,
                knee_at,
                length,
            }
        })
        .collect();

    let outside = |sign: f64| -sign * PI * FRONT_ANGLE_SHARE;
    let on_waist = |chart: &LegChart, a: f64| -> (f64, f64) {
        let b = bisect(|t| chart.point(a, t).y - waistline, -0.22, 0.05);
        let angle = band.coords(chart.point(a, b))[0];
        (b, angle)
    };

    #[derive(Clone)]
    struct WaistNode {
        node: String,
        b: f64,
        angle: f64,
    }
    struct LegTops {
        front: WaistNode,
        side: WaistNode,
        back: WaistNode,
    }

    let tops: Vec<LegTops> = legs
        .iter()
        .map(|leg| {
            let (fb, fa) = on_waist(leg.chart.as_ref(), 0.0);
            let (sb, sa) = on_waist(leg.chart.as_ref(), outside(leg.sign));
            let (bb, ba) = on_waist(leg.chart.as_ref(), PI);
            LegTops {
                front: WaistNode {
                    node: format!("F{}", leg.s),
                    b: fb,
                    angle: fa,
                },
                side: WaistNode {
                    node: format!("S{}", leg.s),
                    b: sb,
                    angle: sa,
                },
                back: WaistNode {
                    node: format!("B{}", leg.s),
                    b: bb,
                    angle: ba,
                },
            }
        })
        .collect();

    let r_top = &tops[0];
    let l_top = &tops[1];
    let stops = vec![
        WaistStop {
            node: "B".to_string(),
            angle: -PI,
        },
        WaistStop {
            node: r_top.back.node.clone(),
            angle: r_top.back.angle,
        },
        WaistStop {
            node: r_top.side.node.clone(),
            angle: r_top.side.angle,
        },
        WaistStop {
            node: r_top.front.node.clone(),
            angle: r_top.front.angle,
        },
        WaistStop {
            node: "F".to_string(),
            angle: 0.0,
        },
        WaistStop {
            node: l_top.front.node.clone(),
            angle: l_top.front.angle,
        },
        WaistStop {
            node: l_top.side.node.clone(),
            angle: l_top.side.angle,
        },
        WaistStop {
            node: l_top.back.node.clone(),
            angle: l_top.back.angle,
        },
        WaistStop {
            node: "B".to_string(),
            angle: PI,
        },
    ];

    let wb = draft_waistband(&waist, band, &stops, 0.0, false);
    let mut nodes = wb.nodes;
    let mut curves = wb.curves;
    let mut panels = vec![wb.panel];

    let find_node = |list: &[(String, DVec3)], name: &str| -> DVec3 {
        list.iter()
            .find(|(n, _)| n == name)
            .map(|(_, p)| *p)
            .unwrap_or_else(|| panic!("missing trouser node `{name}`"))
    };

    let straight = |a0: f64, b0: f64, a1: f64, b1: f64| -> Vec<[f64; 2]> {
        (0..=PATH_SAMPLES)
            .map(|k| {
                let t = k as f64 / PATH_SAMPLES as f64;
                [a0 + (a1 - a0) * t, b0 + (b1 - b0) * t]
            })
            .collect()
    };

    let mut add_line =
        |name: String,
         chart: Arc<LegChart>,
         path: Vec<[f64; 2]>,
         from: String,
         to: String,
         fold: Option<Arc<dyn Fn(f64) -> f64 + Send + Sync>>| {
            curves.push((
                name,
                DraftCurve {
                    chart,
                    path,
                    from,
                    to,
                    stitch: None,
                    dart: false,
                    lapped: false,
                    fold,
                },
            ));
        };

    // Crotch rise arc on right leg chart
    let right = &legs[0];
    let front_pt = find_node(&nodes, "F");
    let back_pt = find_node(&nodes, "B");
    let around = |q: DVec3| (q.z - CROTCH_CENTER.z).atan2(-(q.y - CROTCH_CENTER.y));
    let right_field = right.field.clone();
    let crotch_at = move |gamma: f64| -> DVec3 {
        let eval = |r: f64| {
            DVec3::new(
                0.0,
                CROTCH_CENTER.y - gamma.cos() * r,
                CROTCH_CENTER.z + gamma.sin() * r,
            )
        };
        let r = bisect(
            |t| {
                let p = eval(t);
                right_field(p.x, p.y, p.z)
            },
            0.0,
            0.5,
        );
        eval(r)
    };

    let start = around(front_pt);
    let end = around(back_pt);
    let fork = fork_angle(&crotch_at, start, end);
    let k_pt = crotch_at(fork);
    nodes.push(("K".to_string(), k_pt));

    let crotch_curve = |from: f64, to: f64| -> Vec<[f64; 2]> {
        (0..=PATH_SAMPLES)
            .map(|k| {
                let g = from + ((to - from) * k as f64) / PATH_SAMPLES as f64;
                right.chart.coords(crotch_at(g))
            })
            .collect()
    };

    add_line(
        "rise-front".to_string(),
        right.chart.clone(),
        crotch_curve(start, fork),
        "F".to_string(),
        "K".to_string(),
        None,
    );
    add_line(
        "rise-back".to_string(),
        right.chart.clone(),
        crotch_curve(end, fork),
        "B".to_string(),
        "K".to_string(),
        None,
    );

    let crease_angle = spec.crease;
    let crease_fn: Arc<dyn Fn(f64) -> f64 + Send + Sync> =
        Arc::new(move |b: f64| crease_angle * ramp(b, CREASE_FROM, CREASE_FULL));

    for (i, leg) in legs.iter().enumerate() {
        let s = leg.s;
        let out = outside(leg.sign);
        let inner = -out;
        let top = &tops[i];
        let back_corner = PI * (if out >= 0.0 { 1.0 } else { -1.0 });
        let length = leg.length;

        let mut push_hem_node = |name: String, a: f64| {
            nodes.push((name, leg.chart.point(a, length)));
        };
        push_hem_node(format!("HF{s}"), 0.0);
        push_hem_node(format!("HS{s}"), out);
        push_hem_node(format!("HB{s}"), back_corner);
        push_hem_node(format!("HI{s}"), inner);

        let [crotch_a, crotch_b] = leg.chart.coords(k_pt);
        add_line(
            format!("crease-front-{s}"),
            leg.chart.clone(),
            straight(0.0, top.front.b, 0.0, length),
            top.front.node.clone(),
            format!("HF{s}"),
            Some(crease_fn.clone()),
        );
        add_line(
            format!("crease-back-{s}"),
            leg.chart.clone(),
            straight(back_corner, top.back.b, back_corner, length),
            top.back.node.clone(),
            format!("HB{s}"),
            Some(crease_fn.clone()),
        );
        add_line(
            format!("side-{s}"),
            leg.chart.clone(),
            straight(out, top.side.b, out, length),
            top.side.node.clone(),
            format!("HS{s}"),
            None,
        );

        let inseam: Vec<[f64; 2]> = straight(crotch_a, crotch_b, inner, length)
            .into_iter()
            .map(|[_, b]| {
                [
                    lerp(crotch_a, inner, three_smoothstep(b, crotch_b, leg.knee_at)),
                    b,
                ]
            })
            .collect();
        add_line(
            format!("inseam-{s}"),
            leg.chart.clone(),
            inseam,
            "K".to_string(),
            format!("HI{s}"),
            None,
        );
        add_line(
            format!("hem-front-in-{s}"),
            leg.chart.clone(),
            straight(0.0, length, inner, length),
            format!("HF{s}"),
            format!("HI{s}"),
            None,
        );
        add_line(
            format!("hem-front-out-{s}"),
            leg.chart.clone(),
            straight(0.0, length, out, length),
            format!("HF{s}"),
            format!("HS{s}"),
            None,
        );
        add_line(
            format!("hem-back-out-{s}"),
            leg.chart.clone(),
            straight(back_corner, length, out, length),
            format!("HB{s}"),
            format!("HS{s}"),
            None,
        );
        add_line(
            format!("hem-back-in-{s}"),
            leg.chart.clone(),
            straight(-back_corner, length, inner, length),
            format!("HB{s}"),
            format!("HI{s}"),
            None,
        );

        let [back_in, back_out, front_out, front_in] = if s == "R" {
            ["waist-0", "waist-1", "waist-2", "waist-3"]
        } else {
            ["waist-7", "waist-6", "waist-5", "waist-4"]
        };
        let mirrored = s == "L";
        let marks = pocket_marks(
            leg.chart.as_ref(),
            0.0,
            out,
            back_corner,
            top.front.b,
            top.side.b,
            top.back.b,
        );
        let fly_marks = if (leg.sign as i32) == spec.fly {
            vec![DraftMark {
                path: fly_path(leg.chart.as_ref(), leg.sign, waistline),
                groove: false,
                stitched: true,
            }]
        } else {
            Vec::new()
        };

        let fly_lining: Arc<dyn Fn(f64, f64, DVec3) -> f64 + Send + Sync> =
            Arc::new(move |_, _, p: DVec3| {
                lining(p.x.abs(), FLY_WIDTH, waistline - p.y, FLY_DEPTH, FLY_TURN)
            });
        let chart_for_pocket = leg.chart.clone();
        let pocket_lining: Arc<dyn Fn(f64, f64, DVec3) -> f64 + Send + Sync> =
            Arc::new(move |a: f64, b: f64, p: DVec3| {
                lining(
                    (a - out).abs() * chart_for_pocket.radius(b),
                    2.0 * SLANT_INSET,
                    waistline - p.y,
                    SLANT_DEPTH,
                    SLANT_INSET,
                )
            });

        let half_waist = find_node(&nodes, &top.side.node).x.abs().max(1e-6);
        let pieces: [(
            &str,
            Vec<DraftOutlineSeg>,
            Vec<DraftMark>,
            Option<Arc<dyn Fn(f64, f64, DVec3) -> f64 + Send + Sync>>,
        ); 4] = [
            (
                "front-in",
                vec![
                    DraftOutlineSeg::new(front_in, mirrored),
                    DraftOutlineSeg::new("rise-front", false),
                    DraftOutlineSeg::new(format!("inseam-{s}"), false),
                    DraftOutlineSeg::new(format!("hem-front-in-{s}"), true),
                    DraftOutlineSeg::new(format!("crease-front-{s}"), true),
                ],
                fly_marks,
                Some(fly_lining),
            ),
            (
                "front-out",
                vec![
                    DraftOutlineSeg::new(front_out, mirrored),
                    DraftOutlineSeg::new(format!("crease-front-{s}"), false),
                    DraftOutlineSeg::new(format!("hem-front-out-{s}"), false),
                    DraftOutlineSeg::new(format!("side-{s}"), true),
                ],
                marks.slant,
                Some(pocket_lining),
            ),
            (
                "back-out",
                vec![
                    DraftOutlineSeg::new(back_out, mirrored),
                    DraftOutlineSeg::new(format!("side-{s}"), false),
                    DraftOutlineSeg::new(format!("hem-back-out-{s}"), true),
                    DraftOutlineSeg::new(format!("crease-back-{s}"), true),
                ],
                marks.back_out,
                None,
            ),
            (
                "back-in",
                vec![
                    DraftOutlineSeg::new(back_in, mirrored),
                    DraftOutlineSeg::new(format!("crease-back-{s}"), false),
                    DraftOutlineSeg::new(format!("hem-back-in-{s}"), false),
                    DraftOutlineSeg::new(format!("inseam-{s}"), true),
                    DraftOutlineSeg::new("rise-back", true),
                ],
                marks.back_in,
                None,
            ),
        ];

        let chart_dyn: Arc<dyn Chart> = leg.chart.clone();
        for (base_name, outline, panel_marks, stiffness) in pieces {
            let waist_shift = if base_name.starts_with("front") {
                FRONT_DROP
            } else {
                -BACK_LIFT
            };
            panels.push(DraftPanel {
                name: format!("{base_name}-{s}"),
                chart: chart_dyn.clone(),
                outline,
                pinned: false,
                cuff: false,
                stiffness,
                shift: Some(Arc::new(move |_, _, point: DVec3| -> [f64; 2] {
                    let to_center = 1.0 - ramp(point.x.abs(), 0.0, half_waist);
                    [
                        0.0,
                        waist_shift * to_center * ramp(point.y, CROTCH_CENTER.y, waistline),
                    ]
                })),
                gather: None,
                marks: panel_marks,
                quilted: false,
            });
        }
    }

    DraftedTrousers {
        nodes,
        curves,
        panels,
    }
}
