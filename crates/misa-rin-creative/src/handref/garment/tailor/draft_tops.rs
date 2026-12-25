//! 1:1 port of `src/garment/draft.ts`.
//!
//! Drafts all 3 upper-body garments:
//! - Dress Shirt (`ClosingStyle::Placket`): flat pattern block (`shirt_pattern`) + draped yoke & collar stand (`COLLAR_STIFFNESS = 6`) + cuffs (`BAND_STIFFNESS = 20`) + female bust darts;
//! - Balmacaan Coat (`ClosingStyle::Lap`): draped over `shell_field` + chest/hem `spread_shift` + `belt_gather` + overlapping front lap (`LAP_STIFFNESS = 10` & lapped topstitch) + raised sleeve `cap`;
//! - Down Jacket (`ClosingStyle::Zip`): draped yoke + center-front storm flap (`placket`) + puff stand collar + horizontal `quilting`.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use glam::DVec3;

use crate::handref::garment::torso::{
    BodyShape, JOINT_ELBOW_L, JOINT_ELBOW_R, JOINT_SHOULDER_L, JOINT_SHOULDER_R, JOINT_WRIST_L,
    JOINT_WRIST_R, TorsoFrames,
};
use crate::handref::types::{HandSide, UpperFigure};

use super::charts::{
    BICEP_AT, Chart, SleeveChart, SleeveProfile, TORSO_TOP, TORSO_TOP_RADIUS, TorsoChart,
    arm_primitive_mask, shell_field, trace_down,
};
use super::panel_mesh::{Draft, DraftCurve, DraftLap, DraftOutlineSeg, DraftPanel, Measure};
use super::placket_waist::{BAND_STIFFNESS, COLLAR_STIFFNESS, LAP_STIFFNESS, PLACKET_STIFFNESS};
use super::shirt_pattern::shirt_pattern;
use super::specs::{COLLAR_OPENING, ClosingStyle, SleeveReach, TopSpec, bisect, ramp};
use super::trims_belt::{belt_seat, seat_girth};

const NECK_LIMIT: f64 = TORSO_TOP + 1.48 * TORSO_TOP_RADIUS;
const PATH_SAMPLES: usize = 48;
const SLEEVE_GAP: f64 = 0.006;
const SPREAD_FROM: f64 = 0.035;
const SPREAD_TOP: f64 = 1.4;
const SPREAD_CHEST: f64 = 1.26;
const GATHER_BAND: f64 = 0.045;
const CAP_END: f64 = 0.14;

fn along(a0: f64, a1: f64, at: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
    (0..=PATH_SAMPLES)
        .map(|k| {
            let a = a0 + ((a1 - a0) * k as f64) / PATH_SAMPLES as f64;
            [a, at(a)]
        })
        .collect()
}

fn spread_width(spec: &TopSpec, b: f64) -> f64 {
    let Some(spread) = spec.spread else {
        return 0.0;
    };
    let chest = spread.chest * ramp(-b, -SPREAD_TOP, -SPREAD_CHEST);
    let t = ramp(-b, -SPREAD_CHEST, -spec.hem);
    chest + t * spread.hem
}

fn spread_shift(
    spec: &TopSpec,
    torso: Arc<TorsoChart>,
    middle: f64,
) -> Option<Arc<dyn Fn(f64, f64, DVec3) -> [f64; 2] + Send + Sync>> {
    let spread = spec.spread?;
    if spread.chest == 0.0 && spread.hem == 0.0 {
        return None;
    }
    let spec_copy = *spec;
    Some(Arc::new(move |a: f64, b: f64, _pt: DVec3| -> [f64; 2] {
        let turn = (a - middle).sin().atan2((a - middle).cos());
        let sign = if turn > 0.0 {
            1.0
        } else if turn < 0.0 {
            -1.0
        } else {
            0.0
        };
        let r = torso.radius(b).max(1e-6);
        [
            sign * spread_width(&spec_copy, b) * ramp(turn.abs(), SPREAD_FROM / r, FRAC_PI_2),
            0.0,
        ]
    }))
}

fn belt_gather(spec: &TopSpec, seat: &[[f32; 3]]) -> Option<Arc<dyn Fn(f64) -> f64 + Send + Sync>> {
    let belt = spec.belt?;
    let around = seat_girth(seat) + 4.0 * spread_width(spec, belt.height);
    Some(Arc::new(move |b: f64| -> f64 {
        let t = 1.0
            - ramp(
                (b - belt.height).abs(),
                belt.width * 0.5,
                belt.width * 0.5 + GATHER_BAND,
            );
        1.0 - (1.0 - belt.girth / around) * t * t * (3.0 - 2.0 * t)
    }))
}

#[derive(Default, Clone, Copy)]
struct SideParams {
    neck: f64,
    edge_hem: f64,
    edge_neck: f64,
    yoke: f64,
}

/// 1:1 `draftGarment` (`draft.ts:114-401`).
pub fn draft_garment(spec: &TopSpec, body: &BodyShape, frames: &TorsoFrames) -> Draft {
    let shell = shell_field(spec, body, frames);
    let torso = TorsoChart::new(shell.clone());
    let torso_dyn: Arc<dyn Chart> = torso.clone();

    let mut nodes: Vec<(String, DVec3)> = Vec::new();
    let mut node_lookup: HashMap<String, DVec3> = HashMap::new();
    let mut curves: Vec<(String, DraftCurve)> = Vec::new();
    let mut panels: Vec<DraftPanel> = Vec::new();

    fn push_node(
        nodes: &mut Vec<(String, DVec3)>,
        node_lookup: &mut HashMap<String, DVec3>,
        name: String,
        chart: &dyn Chart,
        ab: [f64; 2],
    ) -> [f64; 2] {
        let pt = chart.point(ab[0], ab[1]);
        node_lookup.insert(name.clone(), pt);
        nodes.push((name, pt));
        ab
    }

    let topstitch = spec.topstitch;
    fn push_curve(
        curves: &mut Vec<(String, DraftCurve)>,
        topstitch: bool,
        name: String,
        chart: Arc<dyn Chart>,
        path: Vec<[f64; 2]>,
        from: String,
        to: String,
        stitch: Option<String>,
        dart: bool,
    ) {
        curves.push((
            name,
            DraftCurve {
                chart,
                path,
                from,
                to,
                stitch: if topstitch { stitch } else { None },
                dart,
                lapped: false,
                fold: None,
            },
        ));
    }

    let z_at = |a: f64, b: f64| torso.point(a, b).z;
    let x_at = |a: f64, b: f64| torso.point(a, b).x;

    let neck_s = TORSO_TOP + ((spec.collar.neckline * PI) / 180.0) * TORSO_TOP_RADIUS;
    let has_stand = spec.collar.stand > 0.0;
    let stand_height = spec.collar.stand;
    let torso_for_stand = torso.clone();
    let stand_top_fn: Option<Arc<dyn Fn(f64) -> f64 + Send + Sync>> = if has_stand {
        Some(Arc::new(move |a: f64| -> f64 {
            let target_y = torso_for_stand.point(a, neck_s).y + stand_height;
            bisect(
                |b| torso_for_stand.point(a, b).y - target_y,
                neck_s,
                NECK_LIMIT,
            )
        }))
    } else {
        None
    };

    let hem_at = |a: f64| spec.hem + spec.hem_rise * a.sin().powi(2);
    let split = spec.closing.style == ClosingStyle::Placket;
    let center_node = |s: &str| -> String {
        if split && s == "R" {
            "C-R".to_string()
        } else {
            "C".to_string()
        }
    };
    let lap_side: Option<&'static str> = if spec.closing.style == ClosingStyle::Lap {
        Some(match spec.figure {
            UpperFigure::Male => "R",
            UpperFigure::Female => "L",
        })
    } else {
        None
    };

    let sides = [
        ("R", -1.0f64, HandSide::Right),
        ("L", 1.0f64, HandSide::Left),
    ];
    let mut side_at: HashMap<&'static str, SideParams> = HashMap::new();

    for &(s, sign, hand_side) in &sides {
        let shoulder_joint = match hand_side {
            HandSide::Right => JOINT_SHOULDER_R,
            HandSide::Left => JOINT_SHOULDER_L,
        };
        let shoulder_pos = frames.p[shoulder_joint].as_dvec3();
        let tip = trace_down(&shell, sign * spec.armhole.shoulder, shoulder_pos.z);
        let [tip_a, tip_b] = torso.coords(tip);
        let side_a = sign * FRAC_PI_2;
        let depth = spec.armhole.depth;
        let middle = 0.5 * (depth + tip_b);
        let half = 0.5 * (tip_b - depth);
        let width = spec.armhole.width / torso.radius(middle);

        let arm_loop = |alpha: f64| -> [f64; 2] {
            [
                side_a + ((tip_a - side_a) * (1.0 - alpha.cos())) * 0.5
                    - sign * width * alpha.sin() * (1.0 - 0.3 * (-alpha.cos()).max(0.0)),
                middle - half * alpha.cos(),
            ]
        };
        let loop_path = |a0: f64, a1: f64| -> Vec<[f64; 2]> {
            along(a0, a1, |alpha| alpha)
                .into_iter()
                .map(|[alpha, _]| arm_loop(alpha))
                .collect()
        };

        let shoulder_alpha = bisect(
            |alpha| {
                let [la, lb] = arm_loop(alpha);
                z_at(la, lb) - spec.shoulder
            },
            FRAC_PI_2,
            PI,
        );
        let neck_a = bisect(|a| z_at(a, neck_s) - spec.shoulder, 0.0, sign * PI);
        let yoke_alpha = match spec.yoke {
            None => shoulder_alpha,
            Some(yk) => TAU - (((middle - yk) / half).clamp(-1.0, 1.0)).acos(),
        };

        push_node(
            &mut nodes,
            &mut node_lookup,
            format!("A{s}"),
            torso.as_ref(),
            arm_loop(0.0),
        );
        push_node(
            &mut nodes,
            &mut node_lookup,
            format!("S{s}"),
            torso.as_ref(),
            arm_loop(shoulder_alpha),
        );
        let yoke_node = if spec.yoke.is_none() {
            format!("S{s}")
        } else {
            let yn = format!("B{s}");
            push_node(
                &mut nodes,
                &mut node_lookup,
                yn.clone(),
                torso.as_ref(),
                arm_loop(yoke_alpha),
            );
            yn
        };
        push_node(
            &mut nodes,
            &mut node_lookup,
            format!("N{s}"),
            torso.as_ref(),
            [neck_a, neck_s],
        );
        push_node(
            &mut nodes,
            &mut node_lookup,
            format!("H{s}"),
            torso.as_ref(),
            [side_a, hem_at(side_a)],
        );

        let front_name = format!("front-{s}");
        let back_name = "back".to_string();
        let upper_name = if spec.yoke.is_none() {
            back_name.clone()
        } else {
            "yoke".to_string()
        };

        push_curve(
            &mut curves,
            topstitch,
            format!("side-{s}"),
            torso_dyn.clone(),
            along(hem_at(side_a), depth, |b| b)
                .into_iter()
                .map(|[b, _]| [side_a, b])
                .collect(),
            format!("H{s}"),
            format!("A{s}"),
            Some(back_name.clone()),
            false,
        );

        if spec.block.map(|b| b.dart > 0.0).unwrap_or(false) {
            let dart_tip = push_node(
                &mut nodes,
                &mut node_lookup,
                format!("D{s}"),
                torso.as_ref(),
                [sign * 0.73, depth - 0.03],
            );
            let dart_path: Vec<[f64; 2]> = along(0.0, 1.0, |t| t)
                .into_iter()
                .map(|[t, _]| {
                    [
                        side_a + (dart_tip[0] - side_a) * t,
                        depth + (dart_tip[1] - depth) * t,
                    ]
                })
                .collect();
            push_curve(
                &mut curves,
                topstitch,
                format!("dart-{s}"),
                torso_dyn.clone(),
                dart_path,
                format!("A{s}"),
                format!("D{s}"),
                None,
                true,
            );
        }

        push_curve(
            &mut curves,
            topstitch,
            format!("armhole-front-{s}"),
            torso_dyn.clone(),
            loop_path(0.0, shoulder_alpha),
            format!("A{s}"),
            format!("S{s}"),
            Some(front_name.clone()),
            false,
        );
        push_curve(
            &mut curves,
            topstitch,
            format!("armhole-back-{s}"),
            torso_dyn.clone(),
            loop_path(TAU, yoke_alpha),
            format!("A{s}"),
            yoke_node.clone(),
            Some(back_name),
            false,
        );
        if spec.yoke.is_some() {
            push_curve(
                &mut curves,
                topstitch,
                format!("armhole-yoke-{s}"),
                torso_dyn.clone(),
                loop_path(yoke_alpha, shoulder_alpha),
                format!("B{s}"),
                format!("S{s}"),
                Some("yoke".to_string()),
                false,
            );
        }
        let shoulder_pt = arm_loop(shoulder_alpha);
        push_curve(
            &mut curves,
            topstitch,
            format!("shoulder-{s}"),
            torso_dyn.clone(),
            along(0.0, 1.0, |t| t)
                .into_iter()
                .map(|[t, _]| {
                    [
                        neck_a + (shoulder_pt[0] - neck_a) * t,
                        neck_s + (shoulder_pt[1] - neck_s) * t,
                    ]
                })
                .collect(),
            format!("N{s}"),
            format!("S{s}"),
            Some(upper_name),
            false,
        );

        let mut sp = SideParams {
            neck: neck_a,
            edge_hem: 0.0,
            edge_neck: 0.0,
            yoke: arm_loop(yoke_alpha)[0],
        };

        if lap_side.is_none() || lap_side == Some(s) {
            let edge_x = 0.5 * sign * spec.closing.width;
            let on_edge = |b: f64| bisect(|a| x_at(a, b) - edge_x, 0.0, side_a);
            let hem_a = bisect(|a| x_at(a, hem_at(a)) - edge_x, 0.0, side_a);
            let neck_edge_a = bisect(|a| x_at(a, neck_s) - edge_x, 0.0, neck_a);
            push_node(
                &mut nodes,
                &mut node_lookup,
                format!("EH{s}"),
                torso.as_ref(),
                [hem_a, hem_at(hem_a)],
            );
            push_node(
                &mut nodes,
                &mut node_lookup,
                format!("EN{s}"),
                torso.as_ref(),
                [neck_edge_a, neck_s],
            );
            let mut path: Vec<[f64; 2]> = along(hem_at(hem_a), neck_s, |b| b)
                .into_iter()
                .map(|[b, _]| [on_edge(b), b])
                .collect();
            path[0] = [hem_a, hem_at(hem_a)];
            let last_p = path.len() - 1;
            path[last_p] = [neck_edge_a, neck_s];

            push_curve(
                &mut curves,
                topstitch,
                format!("front-edge-{s}"),
                torso_dyn.clone(),
                path,
                format!("EH{s}"),
                format!("EN{s}"),
                Some(if split {
                    format!("placket-{s}")
                } else {
                    "placket".to_string()
                }),
                false,
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("hem-front-{s}"),
                torso_dyn.clone(),
                along(side_a, hem_a, hem_at),
                format!("H{s}"),
                format!("EH{s}"),
                Some(front_name.clone()),
                false,
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("neck-front-{s}"),
                torso_dyn.clone(),
                along(neck_a, neck_edge_a, |_| neck_s),
                format!("N{s}"),
                format!("EN{s}"),
                Some(if has_stand {
                    "stand".to_string()
                } else {
                    front_name.clone()
                }),
                false,
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("neck-center-{s}"),
                torso_dyn.clone(),
                along(neck_edge_a, 0.0, |_| neck_s),
                format!("EN{s}"),
                center_node(s),
                Some(if has_stand {
                    "stand".to_string()
                } else {
                    "placket".to_string()
                }),
                false,
            );
            sp.edge_hem = hem_a;
            sp.edge_neck = neck_edge_a;
        } else {
            push_curve(
                &mut curves,
                topstitch,
                format!("neck-front-{s}"),
                torso_dyn.clone(),
                along(neck_a, 0.0, |_| neck_s),
                format!("N{s}"),
                "C".to_string(),
                Some(if has_stand {
                    "stand".to_string()
                } else {
                    front_name
                }),
                false,
            );
        }
        side_at.insert(s, sp);

        // Sleeve & optional cuff
        let armhole_pts: Vec<DVec3> = along(0.0, TAU, |alpha| alpha)
            .into_iter()
            .take(PATH_SAMPLES)
            .map(|[alpha, _]| {
                let [la, lb] = arm_loop(alpha);
                torso.point(la, lb)
            })
            .collect();

        let sleeve_spec = spec.sleeve;
        let axis_end_joint = match (sleeve_spec.reach, hand_side) {
            (SleeveReach::UpperArm(_), HandSide::Right) => JOINT_ELBOW_R,
            (SleeveReach::UpperArm(_), HandSide::Left) => JOINT_ELBOW_L,
            (SleeveReach::Wrist(_), HandSide::Right) => JOINT_WRIST_R,
            (SleeveReach::Wrist(_), HandSide::Left) => JOINT_WRIST_L,
        };
        let axis_end = frames.p[axis_end_joint].as_dvec3();
        let span = shoulder_pos.distance(axis_end);
        let length = match sleeve_spec.reach {
            SleeveReach::UpperArm(frac) => span * frac,
            SleeveReach::Wrist(extra) => span + extra,
        } - sleeve_spec.band;

        let arm_mask = arm_primitive_mask(frames_figure_ref(body, frames), hand_side);
        let sleeve = SleeveChart::new(
            body,
            shoulder_pos,
            axis_end,
            SleeveProfile {
                armhole: armhole_pts,
                bicep: sleeve_spec.bicep,
                end: sleeve_spec.end,
                length,
                arm_mask,
                gap: SLEEVE_GAP,
            },
        );
        let sleeve_dyn: Arc<dyn Chart> = sleeve.clone();
        let cuff_name = if sleeve_spec.band > 0.0 {
            Some(format!("cuff-{s}"))
        } else {
            None
        };

        push_node(
            &mut nodes,
            &mut node_lookup,
            format!("E{s}"),
            sleeve.as_ref(),
            [0.0, length],
        );
        let t0 = sleeve.armhole_at(0.0)[0];
        push_curve(
            &mut curves,
            topstitch,
            format!("underarm-{s}"),
            sleeve_dyn.clone(),
            along(t0, length, |t| t)
                .into_iter()
                .map(|[t, _]| [0.0, t])
                .collect(),
            format!("A{s}"),
            format!("E{s}"),
            None,
            false,
        );
        push_curve(
            &mut curves,
            topstitch,
            format!("sleeve-end-{s}"),
            sleeve_dyn.clone(),
            along(0.0, TAU, |_| length),
            format!("E{s}"),
            format!("E{s}"),
            Some(cuff_name.clone().unwrap_or_else(|| format!("sleeve-{s}"))),
            false,
        );

        let s_pt = node_lookup[&format!("S{s}")];
        let forward = sleeve.coords(s_pt)[0] < PI;
        let mut sleeve_outline = if spec.yoke.is_none() {
            vec![
                DraftOutlineSeg::new(format!("armhole-front-{s}"), false),
                DraftOutlineSeg::new(format!("armhole-back-{s}"), true),
            ]
        } else {
            vec![
                DraftOutlineSeg::new(format!("armhole-front-{s}"), false),
                DraftOutlineSeg::new(format!("armhole-yoke-{s}"), true),
                DraftOutlineSeg::new(format!("armhole-back-{s}"), true),
            ]
        };
        sleeve_outline.push(DraftOutlineSeg::new(format!("underarm-{s}"), false));
        sleeve_outline.push(DraftOutlineSeg::new(format!("sleeve-end-{s}"), forward));
        sleeve_outline.push(DraftOutlineSeg::new(format!("underarm-{s}"), true));

        let sleeve_shift = sleeve_spec.cap.map(|cap_h| {
            let sleeve_for_shift = sleeve.clone();
            let slack = sleeve_spec.slack;
            Arc::new(move |psi: f64, t: f64, _pt: DVec3| -> [f64; 2] {
                let arm_t = sleeve_for_shift.armhole_at(psi)[0];
                [
                    0.0,
                    slack * ramp(t, BICEP_AT, length)
                        - cap_h * ((1.0 - psi.cos()) * 0.5) * (1.0 - ramp(t, arm_t, CAP_END)),
                ]
            }) as Arc<dyn Fn(f64, f64, DVec3) -> [f64; 2] + Send + Sync>
        });

        panels.push(DraftPanel {
            name: format!("sleeve-{s}"),
            chart: sleeve_dyn.clone(),
            outline: sleeve_outline,
            pinned: false,
            cuff: false,
            stiffness: None,
            shift: sleeve_shift,
            gather: None,
            marks: Vec::new(),
            quilted: spec.quilting.is_some(),
        });

        if let Some(cuff) = cuff_name {
            let end = length + sleeve_spec.band;
            push_node(
                &mut nodes,
                &mut node_lookup,
                format!("F{s}"),
                sleeve.as_ref(),
                [0.0, end],
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("cuff-seam-{s}"),
                sleeve_dyn.clone(),
                along(length, end, |t| t)
                    .into_iter()
                    .map(|[t, _]| [0.0, t])
                    .collect(),
                format!("E{s}"),
                format!("F{s}"),
                None,
                false,
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("cuff-end-{s}"),
                sleeve_dyn.clone(),
                along(0.0, TAU, |_| end),
                format!("F{s}"),
                format!("F{s}"),
                Some(cuff.clone()),
                false,
            );
            panels.push(DraftPanel {
                name: cuff,
                chart: sleeve_dyn,
                outline: vec![
                    DraftOutlineSeg::new(format!("sleeve-end-{s}"), false),
                    DraftOutlineSeg::new(format!("cuff-seam-{s}"), false),
                    DraftOutlineSeg::new(format!("cuff-end-{s}"), true),
                    DraftOutlineSeg::new(format!("cuff-seam-{s}"), true),
                ],
                pinned: false,
                cuff: true,
                stiffness: Some(Arc::new(|_, _, _| BAND_STIFFNESS)),
                shift: None,
                gather: None,
                marks: Vec::new(),
                quilted: false,
            });
        }
    }

    // Center front, back neck, back hem, yoke seam, collar stand
    push_node(
        &mut nodes,
        &mut node_lookup,
        "C".to_string(),
        torso.as_ref(),
        [0.0, neck_s],
    );
    if split {
        push_node(
            &mut nodes,
            &mut node_lookup,
            center_node("R"),
            torso.as_ref(),
            [0.0, neck_s],
        );
    }
    let r_at = side_at["R"];
    let l_at = side_at["L"];

    push_curve(
        &mut curves,
        topstitch,
        "neck-back".to_string(),
        torso_dyn.clone(),
        along(l_at.neck, r_at.neck + TAU, |_| neck_s),
        "NL".to_string(),
        "NR".to_string(),
        Some(if has_stand {
            "stand".to_string()
        } else if spec.yoke.is_none() {
            "back".to_string()
        } else {
            "yoke".to_string()
        }),
        false,
    );
    push_curve(
        &mut curves,
        topstitch,
        "hem-back".to_string(),
        torso_dyn.clone(),
        along(FRAC_PI_2, 3.0 * FRAC_PI_2, hem_at),
        "HL".to_string(),
        "HR".to_string(),
        Some("back".to_string()),
        false,
    );
    if let Some(yk) = spec.yoke {
        push_curve(
            &mut curves,
            topstitch,
            "yoke-seam".to_string(),
            torso_dyn.clone(),
            along(l_at.yoke, r_at.yoke + TAU, |_| yk),
            "BL".to_string(),
            "BR".to_string(),
            Some("yoke".to_string()),
            false,
        );
    }

    let quilted = spec.quilting.is_some();
    let seat = spec
        .belt
        .map(|b| belt_seat(b.height, b.width, torso.as_ref()));
    let gather_fn = seat.as_ref().and_then(|st| belt_gather(spec, st));

    let has_dart = spec.block.map(|b| b.dart > 0.0).unwrap_or(false);
    let front_side = |s: &str| -> Vec<DraftOutlineSeg> {
        let mut v = vec![DraftOutlineSeg::new(format!("side-{s}"), false)];
        if has_dart {
            v.push(DraftOutlineSeg::new(format!("dart-{s}"), false));
            v.push(DraftOutlineSeg::new(format!("dart-{s}"), true));
        }
        v.push(DraftOutlineSeg::new(format!("armhole-front-{s}"), false));
        v.push(DraftOutlineSeg::new(format!("shoulder-{s}"), true));
        v.push(DraftOutlineSeg::new(format!("neck-front-{s}"), false));
        v
    };

    let make_bodice = |name: String,
                       middle: f64,
                       outline: Vec<DraftOutlineSeg>,
                       stiffness: Option<Arc<dyn Fn(f64, f64, DVec3) -> f64 + Send + Sync>>|
     -> DraftPanel {
        DraftPanel {
            name,
            chart: torso_dyn.clone(),
            outline,
            pinned: false,
            cuff: false,
            stiffness,
            shift: spread_shift(spec, torso.clone(), middle),
            gather: gather_fn.clone(),
            marks: Vec::new(),
            quilted,
        }
    };

    let front_to_edge = |s: &str| -> DraftPanel {
        let mut out = front_side(s);
        out.push(DraftOutlineSeg::new(format!("front-edge-{s}"), true));
        out.push(DraftOutlineSeg::new(format!("hem-front-{s}"), true));
        make_bodice(format!("front-{s}"), 0.0, out, None)
    };

    let mut lap: Option<DraftLap> = None;
    if let Some(ls) = lap_side {
        let upper = if ls == "R" { "L" } else { "R" };
        let start_a = if upper == "R" { -FRAC_PI_2 } else { FRAC_PI_2 };
        push_curve(
            &mut curves,
            topstitch,
            "hem-lap".to_string(),
            torso_dyn.clone(),
            along(start_a, side_at[ls].edge_hem, hem_at),
            format!("H{upper}"),
            format!("EH{ls}"),
            Some(format!("front-{upper}")),
            false,
        );
        panels.push(front_to_edge(ls));

        let torso_for_lap = torso.clone();
        let half_lap = 0.5 * spec.closing.width;
        let double_stiff: Arc<dyn Fn(f64, f64, DVec3) -> f64 + Send + Sync> =
            Arc::new(move |a: f64, b: f64, _pt: DVec3| -> f64 {
                if torso_for_lap.point(a, b).x.abs() < half_lap {
                    LAP_STIFFNESS
                } else {
                    1.0
                }
            });
        let mut upper_outline = front_side(upper);
        upper_outline.push(DraftOutlineSeg::new(format!("neck-center-{ls}"), true));
        upper_outline.push(DraftOutlineSeg::new(format!("front-edge-{ls}"), true));
        upper_outline.push(DraftOutlineSeg::new("hem-lap", true));
        let upper_panel_name = format!("front-{upper}");
        panels.push(make_bodice(
            upper_panel_name.clone(),
            0.0,
            upper_outline,
            Some(double_stiff),
        ));
        lap = Some(DraftLap {
            upper: upper_panel_name.clone(),
            under: format!("front-{ls}"),
        });

        // `draft.ts:335`: front lap edge ALWAYS gets topstitch + lapped=true even on non-topstitched coats!
        let target_edge = format!("front-edge-{ls}");
        if let Some((_, c)) = curves.iter_mut().find(|(n, _)| n == &target_edge) {
            c.stitch = Some(upper_panel_name);
            c.lapped = true;
        }
    } else if split {
        for &(s, _, _) in &sides {
            panels.push(front_to_edge(s));
            let other = if s == "L" { "R" } else { "L" };
            let name = format!("placket-{s}");
            let other_at = side_at[other];
            push_node(
                &mut nodes,
                &mut node_lookup,
                format!("tip-{s}"),
                torso.as_ref(),
                [other_at.edge_neck, neck_s],
            );
            push_node(
                &mut nodes,
                &mut node_lookup,
                format!("bottom-{s}"),
                torso.as_ref(),
                [other_at.edge_hem, hem_at(other_at.edge_hem)],
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("tab-{s}"),
                torso_dyn.clone(),
                along(0.0, other_at.edge_neck, |_| neck_s),
                center_node(s),
                format!("tip-{s}"),
                Some("stand".to_string()),
                false,
            );
            let other_edge_path = curves
                .iter()
                .find(|(n, _)| n == &format!("front-edge-{other}"))
                .unwrap()
                .1
                .path
                .clone();
            push_curve(
                &mut curves,
                topstitch,
                format!("free-{s}"),
                torso_dyn.clone(),
                other_edge_path,
                format!("bottom-{s}"),
                format!("tip-{s}"),
                Some(name.clone()),
                false,
            );
            push_curve(
                &mut curves,
                topstitch,
                format!("hem-{name}"),
                torso_dyn.clone(),
                along(other_at.edge_hem, side_at[s].edge_hem, hem_at),
                format!("bottom-{s}"),
                format!("EH{s}"),
                Some(name.clone()),
                false,
            );
            panels.push(DraftPanel {
                name: name.clone(),
                chart: torso_dyn.clone(),
                outline: vec![
                    DraftOutlineSeg::new(format!("hem-{name}"), false),
                    DraftOutlineSeg::new(format!("front-edge-{s}"), false),
                    DraftOutlineSeg::new(format!("neck-center-{s}"), false),
                    DraftOutlineSeg::new(format!("tab-{s}"), false),
                    DraftOutlineSeg::new(format!("free-{s}"), true),
                ],
                pinned: false,
                cuff: false,
                stiffness: Some(Arc::new(|_, _, _| PLACKET_STIFFNESS)),
                shift: None,
                gather: None,
                marks: Vec::new(),
                quilted: false,
            });
        }
    } else {
        push_curve(
            &mut curves,
            topstitch,
            "hem-placket".to_string(),
            torso_dyn.clone(),
            along(r_at.edge_hem, l_at.edge_hem, hem_at),
            "EHR".to_string(),
            "EHL".to_string(),
            Some("placket".to_string()),
            false,
        );
        for s in ["R", "L"] {
            panels.push(front_to_edge(s));
        }
        panels.push(DraftPanel {
            name: "placket".to_string(),
            chart: torso_dyn.clone(),
            outline: vec![
                DraftOutlineSeg::new("hem-placket", false),
                DraftOutlineSeg::new("front-edge-L", false),
                DraftOutlineSeg::new("neck-center-L", false),
                DraftOutlineSeg::new("neck-center-R", true),
                DraftOutlineSeg::new("front-edge-R", true),
            ],
            pinned: false,
            cuff: false,
            stiffness: Some(Arc::new(|_, _, _| PLACKET_STIFFNESS)),
            shift: None,
            gather: gather_fn.clone(),
            marks: Vec::new(),
            quilted: false,
        });
    }

    // Back & Yoke
    if spec.yoke.is_some() {
        panels.push(make_bodice(
            "back".to_string(),
            PI,
            vec![
                DraftOutlineSeg::new("hem-back", false),
                DraftOutlineSeg::new("side-R", false),
                DraftOutlineSeg::new("armhole-back-R", false),
                DraftOutlineSeg::new("yoke-seam", true),
                DraftOutlineSeg::new("armhole-back-L", true),
                DraftOutlineSeg::new("side-L", true),
            ],
            None,
        ));
        panels.push(DraftPanel {
            name: "yoke".to_string(),
            chart: torso_dyn.clone(),
            outline: vec![
                DraftOutlineSeg::new("yoke-seam", false),
                DraftOutlineSeg::new("armhole-yoke-R", false),
                DraftOutlineSeg::new("shoulder-R", true),
                DraftOutlineSeg::new("neck-back", true),
                DraftOutlineSeg::new("shoulder-L", false),
                DraftOutlineSeg::new("armhole-yoke-L", true),
            ],
            pinned: false,
            cuff: false,
            stiffness: None,
            shift: None,
            gather: None,
            marks: Vec::new(),
            quilted,
        });
    } else {
        panels.push(make_bodice(
            "back".to_string(),
            PI,
            vec![
                DraftOutlineSeg::new("hem-back", false),
                DraftOutlineSeg::new("side-R", false),
                DraftOutlineSeg::new("armhole-back-R", false),
                DraftOutlineSeg::new("shoulder-R", true),
                DraftOutlineSeg::new("neck-back", true),
                DraftOutlineSeg::new("shoulder-L", false),
                DraftOutlineSeg::new("armhole-back-L", true),
                DraftOutlineSeg::new("side-L", true),
            ],
            None,
        ));
    }

    // Collar stand
    if let Some(ref st_fn) = stand_top_fn {
        let neck_side = |s: &str| -> Vec<DraftOutlineSeg> {
            let mut v = vec![DraftOutlineSeg::new(format!("neck-front-{s}"), false)];
            if lap_side.is_none() || lap_side == Some(s) {
                v.push(DraftOutlineSeg::new(format!("neck-center-{s}"), false));
            }
            if split {
                v.push(DraftOutlineSeg::new(format!("tab-{s}"), false));
            }
            v
        };
        let mut neck_ring: Vec<DraftOutlineSeg> = neck_side("L")
            .into_iter()
            .map(|seg| DraftOutlineSeg::new(seg.curve, true))
            .rev()
            .collect();
        neck_ring.push(DraftOutlineSeg::new("neck-back", false));
        neck_ring.extend(neck_side("R"));

        let mut build_end = |s: &str, base: f64, a: f64| -> (String, String, f64) {
            let top = format!("CT-{s}");
            let name = format!("stand-end-{s}");
            let height = st_fn(a);
            push_node(
                &mut nodes,
                &mut node_lookup,
                top.clone(),
                torso.as_ref(),
                [a, height],
            );
            let path: Vec<[f64; 2]> = if split {
                along(0.0, FRAC_PI_2, |t| neck_s + (height - neck_s) * t.sin())
                    .into_iter()
                    .map(|[t, b]| [a + (base - a) * t.cos(), b])
                    .collect()
            } else {
                along(neck_s, height, |b| b)
                    .into_iter()
                    .map(|[b, _]| [a, b])
                    .collect()
            };
            push_curve(
                &mut curves,
                topstitch,
                name.clone(),
                torso_dyn.clone(),
                path,
                if split {
                    format!("tip-{s}")
                } else {
                    "C".to_string()
                },
                top.clone(),
                None,
                false,
            );
            (top, name, a)
        };

        let (left_top, left_name, left_a) = if split {
            build_end("L", r_at.edge_neck, COLLAR_OPENING)
        } else {
            build_end("L", 0.0, 0.0)
        };
        let (right_top, right_name, right_a) = if split {
            build_end("R", l_at.edge_neck, -COLLAR_OPENING)
        } else {
            (left_top.clone(), left_name.clone(), left_a)
        };

        push_curve(
            &mut curves,
            topstitch,
            "stand-top".to_string(),
            torso_dyn.clone(),
            along(left_a, TAU + right_a, |a| st_fn(a)),
            left_top,
            right_top,
            Some("stand".to_string()),
            false,
        );

        let mut stand_outline = neck_ring;
        stand_outline.push(DraftOutlineSeg::new(right_name, false));
        stand_outline.push(DraftOutlineSeg::new("stand-top", true));
        stand_outline.push(DraftOutlineSeg::new(left_name, true));

        let stand_stiff = if split {
            COLLAR_STIFFNESS
        } else {
            BAND_STIFFNESS
        };
        panels.push(DraftPanel {
            name: "stand".to_string(),
            chart: torso_dyn.clone(),
            outline: stand_outline,
            pinned: true,
            cuff: false,
            stiffness: Some(Arc::new(move |_, _, _| stand_stiff)),
            shift: None,
            gather: None,
            marks: Vec::new(),
            quilted: false,
        });
    }

    let collar_fold = stand_top_fn.map(|st_fn| {
        let torso_for_fold = torso.clone();
        Arc::new(move |a: f64| -> DVec3 { torso_for_fold.point(a, st_fn(a)) })
            as Arc<dyn Fn(f64) -> DVec3 + Send + Sync>
    });

    let paper = spec.block.map(|block| {
        let spec_copy = *spec;
        Box::new(move |measure: Measure<'_>| shirt_pattern(&spec_copy, &block, measure))
            as Box<dyn Fn(Measure<'_>) -> HashMap<String, super::panel_mesh::Paper> + Send + Sync>
    });

    Draft {
        paper,
        shell: Some(shell),
        collar_fold,
        belt_seat: seat,
        nodes,
        curves,
        panels,
        lap,
    }
}

fn frames_figure_ref(
    _body: &BodyShape,
    frames: &TorsoFrames,
) -> &'static crate::handref::garment::torso::Figure {
    use crate::handref::garment::torso::{figure_for, upper_figure};
    match frames.half {
        crate::handref::garment::torso::BodyHalf::Lower => {
            figure_for(frames.half, UpperFigure::Male)
        }
        crate::handref::garment::torso::BodyHalf::Upper => {
            // Shoulder rest X distinguishes male (|x| >= 0.175) vs female (|x| < 0.175).
            let male_fig = upper_figure(UpperFigure::Male);
            let fem_fig = upper_figure(UpperFigure::Female);
            let d_male = (frames.p[0] - male_fig.rest[0]).length_squared();
            let d_fem = (frames.p[0] - fem_fig.rest[0]).length_squared();
            if d_male <= d_fem { male_fig } else { fem_fig }
        }
    }
}
