//! 1:1 port of `src/garment/placket.ts` and `src/garment/waist.ts`.
//!
//! - `assemble_placket`: pairs outer buttonhole rows and inner button rows across the 7 shirt buttons,
//!   and lifts the outer placket plus `ceil(closing.width / cell)` surrounding vertex rings along smooth
//!   vertex normals by `PLACKET_GAP = 0.0034 m` so the two placket layers start cleanly separated without a step.
//! - `waist_chart` & `draft_waistband`: stiffened (`BAND_STIFFNESS = 20`) pinned waistband shared by
//!   Pleated skirt, Flared circle skirt, and Tailored trousers.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use glam::{DVec3, Vec3};

use crate::handref::garment::torso::BodyShape;
use crate::handref::types::UpperFigure;

use super::charts::{Chart, Field, TorsoChart};
use super::panel_mesh::{DraftCurve, DraftMark, DraftOutlineSeg, DraftPanel, PanelMesh};
use super::specs::{TopSpec, WaistSpec};

/// Button & vertical buttonhole dimensions in meters (`placket.ts:6-14`).
pub const BUTTON_RADIUS: f32 = 0.0055;
pub const BUTTON_THICKNESS: f32 = 0.0022;
pub const BUTTON_LIFT: f32 = 0.0015;
pub const PLACKET_GAP: f64 = 0.0034;
pub const COMPRESSED_GAP: f32 = 0.001;
pub const SHANK_LENGTH: f32 = 0.0014;
pub const SHANK_RADIUS: f32 = 0.0007;
pub const SLOT_RADIUS: f32 = 0.0013;
pub const SLOT_HALF: f32 = BUTTON_RADIUS + 0.001 - SLOT_RADIUS;

/// Interfacing bending/compression stiffness multipliers (`draft.ts:96-101`).
pub const PLACKET_STIFFNESS: f64 = 3.0;
pub const BAND_STIFFNESS: f64 = 20.0;
pub const COLLAR_STIFFNESS: f64 = 6.0;
pub const LAP_STIFFNESS: f64 = 10.0;

const WAIST_SAMPLES: usize = 192;
pub const WAISTBAND_NAME: &str = "waistband";

/// Paired shirt button & buttonhole closure (`Fastener` in `placket.ts:24-31`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fastener {
    /// Buttonhole center vertex on outer placket.
    pub center: u32,
    pub minus: u32,
    pub plus: u32,
    /// Button anchor vertex on inner placket.
    pub button: u32,
    /// Free edge vertices of outer & inner plackets (used for initial unbutton release push).
    pub eye_edge: u32,
    pub button_edge: u32,
    /// Neighboring center vertices below and above the buttonhole (define slot orientation).
    pub below: u32,
    pub above: u32,
}

/// Area-weighted vertex normals in `f64` matching `math/normals.ts`.
pub fn compute_dvec3_normals(points: &[DVec3], index: &[u32]) -> Vec<DVec3> {
    let mut normals = vec![DVec3::ZERO; points.len()];
    for tri in index.chunks_exact(3) {
        let a = points[tri[0] as usize];
        let b = points[tri[1] as usize];
        let c = points[tri[2] as usize];
        let n = (b - a).cross(c - a);
        normals[tri[0] as usize] += n;
        normals[tri[1] as usize] += n;
        normals[tri[2] as usize] += n;
    }
    for n in &mut normals {
        let len = n.length();
        if len > 1e-15 {
            *n /= len;
        }
    }
    normals
}

/// 1:1 `assemblePlacket` (`placket.ts:39-75`).
pub fn assemble_placket(
    spec: &TopSpec,
    heights: &[f64],
    points: &mut [DVec3],
    index: &[u32],
    left: &PanelMesh,
    right: &PanelMesh,
) -> (Vec<Fastener>, Vec<u32>) {
    let (outer, inner, outer_is_left) = match spec.figure {
        UpperFigure::Male => (left, right, true),
        UpperFigure::Female => (right, left, false),
    };
    let rows = &outer.button_rows;
    let inner_rows = &inner.button_rows;
    assert!(
        rows.len() >= 3 && rows.len() == inner_rows.len(),
        "placket button_rows invalid: outer={}, inner={}",
        rows.len(),
        inner_rows.len()
    );

    let fasteners: Vec<Fastener> = heights
        .iter()
        .map(|&y| {
            let mut best = 1usize;
            let dist = |i: usize| (points[rows[i].center as usize].y - y).abs();
            for i in 2..rows.len() - 1 {
                if dist(i) < dist(best) {
                    best = i;
                }
            }
            let eye = rows[best];
            let base = inner_rows[best];
            let inner_is_left = !outer_is_left;
            Fastener {
                center: eye.center,
                minus: eye.minus,
                plus: eye.plus,
                button: base.center,
                eye_edge: if outer_is_left { eye.minus } else { eye.plus },
                button_edge: if inner_is_left { base.minus } else { base.plus },
                below: rows[best - 1].center,
                above: rows[best + 1].center,
            }
        })
        .collect();

    // Smoothly lift outer placket and `rings` adjacent bodice/stand vertex rings along surface normals.
    let normals = compute_dvec3_normals(points, index);
    let rings = ((spec.closing.width / spec.cell).ceil() as u8).max(1);
    let mut weights = vec![0u8; points.len()];
    for &v in &outer.vertices {
        weights[v as usize] = rings;
    }
    for level in (2..=rings).rev() {
        for tri in index.chunks_exact(3) {
            let a = tri[0] as usize;
            let b = tri[1] as usize;
            let c = tri[2] as usize;
            let max_w = weights[a].max(weights[b]).max(weights[c]);
            if max_w != level {
                continue;
            }
            for v in [a, b, c] {
                if weights[v] == 0 {
                    weights[v] = level - 1;
                }
            }
        }
    }

    for (i, &level) in weights.iter().enumerate() {
        if level > 0 {
            points[i] += normals[i] * (PLACKET_GAP * (level as f64 / rings as f64));
        }
    }

    let mut overlap = Vec::with_capacity(outer.vertices.len() + inner.vertices.len());
    overlap.extend_from_slice(&outer.vertices);
    overlap.extend_from_slice(&inner.vertices);
    (fasteners, overlap)
}

/// 1:1 `waistChart` (`waist.ts:14-17`).
pub fn waist_chart(waist: &WaistSpec, body: &BodyShape) -> Arc<TorsoChart> {
    let ease = waist.ease;
    let body_clone = body.clone();
    let trunk_mask = body_clone.trunk_mask;
    let field: Field = Arc::new(move |x: f64, y: f64, z: f64| -> f64 {
        body_clone.distance(Vec3::new(x as f32, y as f32, z as f32), trunk_mask) as f64 - ease
    });
    TorsoChart::new(field)
}

/// Stop node along the lower edge of the waistband (`stops` in `waist.ts:23`).
#[derive(Debug, Clone)]
pub struct WaistStop {
    pub node: String,
    pub angle: f64,
}

/// Drafted waistband output (`draftWaistband` in `waist.ts:23-55`).
pub struct DraftedWaistband {
    pub nodes: Vec<(String, DVec3)>,
    pub curves: Vec<(String, DraftCurve)>,
    pub panel: DraftPanel,
}

/// 1:1 `draftWaistband` (`waist.ts:23-55`).
pub fn draft_waistband(
    waist: &WaistSpec,
    chart: Arc<TorsoChart>,
    stops: &[WaistStop],
    opening: f64,
    topstitch: bool,
) -> DraftedWaistband {
    let mut nodes: Vec<(String, DVec3)> = Vec::new();
    let mut curves: Vec<(String, DraftCurve)> = Vec::new();
    let stitch_target = if topstitch {
        Some(WAISTBAND_NAME.to_string())
    } else {
        None
    };
    let bottom = waist.top - waist.width;

    let ring = |from: f64, to: f64, height: f64| -> Vec<[f64; 2]> {
        let count = (((WAIST_SAMPLES as f64 * (to - from)) / TAU).ceil() as usize).max(4);
        (0..=count)
            .map(|k| [from + ((to - from) * k as f64) / count as f64, height])
            .collect()
    };

    // Deduplicate stop node names (first & last stops are both back-center 'B').
    let mut seen_nodes = std::collections::HashSet::new();
    for stop in stops {
        if seen_nodes.insert(stop.node.clone()) {
            nodes.push((stop.node.clone(), chart.point(stop.angle, bottom)));
        } else if let Some(entry) = nodes.iter_mut().find(|(n, _)| n == &stop.node) {
            entry.1 = chart.point(stop.angle, bottom);
        }
    }
    let back = stops[0].node.clone();
    nodes.push(("waist-top".to_string(), chart.point(-PI, waist.top)));

    let chart_dyn: Arc<dyn Chart> = chart;
    let mut outline = Vec::with_capacity(stops.len() + 2);
    for (k, stop) in stops[1..].iter().enumerate() {
        let name = format!("waist-{k}");
        curves.push((
            name.clone(),
            DraftCurve {
                chart: chart_dyn.clone(),
                path: ring(stops[k].angle, stop.angle, bottom),
                from: stops[k].node.clone(),
                to: stop.node.clone(),
                stitch: stitch_target.clone(),
                dart: false,
                lapped: false,
                fold: None,
            },
        ));
        outline.push(DraftOutlineSeg::new(name, false));
    }

    curves.push((
        "waist-end".to_string(),
        DraftCurve {
            chart: chart_dyn.clone(),
            path: vec![[-PI, bottom], [-PI, waist.top]],
            from: back,
            to: "waist-top".to_string(),
            stitch: None,
            dart: false,
            lapped: false,
            fold: None,
        },
    ));
    curves.push((
        "waist-top".to_string(),
        DraftCurve {
            chart: chart_dyn.clone(),
            path: ring(-PI, PI, waist.top),
            from: "waist-top".to_string(),
            to: "waist-top".to_string(),
            stitch: stitch_target,
            dart: false,
            lapped: false,
            fold: None,
        },
    ));

    outline.push(DraftOutlineSeg::new("waist-end", false));
    outline.push(DraftOutlineSeg::new("waist-top", true));
    outline.push(DraftOutlineSeg::new("waist-end", true));

    let panel = DraftPanel {
        name: WAISTBAND_NAME.to_string(),
        chart: chart_dyn,
        outline,
        pinned: true,
        cuff: false,
        stiffness: Some(Arc::new(|_, _, _| BAND_STIFFNESS)),
        shift: None,
        gather: None,
        marks: vec![DraftMark {
            path: vec![[opening, bottom], [opening, waist.top]],
            groove: true,
            stitched: false,
        }],
        quilted: false,
    };

    DraftedWaistband {
        nodes,
        curves,
        panel,
    }
}
