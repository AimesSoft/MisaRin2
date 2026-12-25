//! 1:1 port of `src/garment/panelMesh.ts`.
//!
//! Covers:
//! - `sample_curve`: arc-length equidistant seam sampling on body charts (`DVec3`), welding shared seam nodes/edges across adjacent panels while keeping independent 2D `Cut` UVs;
//! - `triangulate` & `triangulate_points`: uniform interior grid + `spade::ConstrainedDelaunayTriangulation` with boundary & hole constraints;
//! - `flatten`: 400-iteration ARAP (As-Rigid-As-Possible) planar flattening for draped panels;
//! - `place_pattern`: cotangent-Laplacian harmonic interior placement solved via preconditioned Conjugate Gradient (with SOR fallback) to machine precision for flat-drafted panels.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::Arc;

use glam::DVec3;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation as SpadeTriangulation};

use super::charts::{Chart, Field};
use super::cut::{CutOutline, CutRun, Mark};

const FLATTEN_ITERATIONS: usize = 400;
const FLATTEN_STEP: f64 = 0.5;
const COARSE: f64 = 0.6;

/// 2D paper curve evaluator `(t_arc_fraction, reverse) -> [u, v]`.
pub type PaperLine = Arc<dyn Fn(f64, bool) -> [f64; 2] + Send + Sync>;

/// Named map of 2D paper curves for a flat-drafted panel.
pub type Paper = HashMap<String, PaperLine>;

/// Seam arc-length query closure passed to flat pattern drafters (`shirtPattern`).
pub type Measure<'a> = &'a dyn Fn(&str) -> f64;

/// A drafted seam or free boundary curve on a `Chart` (`DraftCurve` in `draft.ts:24-38`).
#[derive(Clone)]
pub struct DraftCurve {
    pub chart: Arc<dyn Chart>,
    pub path: Vec<[f64; 2]>,
    pub from: String,
    pub to: String,
    pub stitch: Option<String>,
    pub dart: bool,
    pub lapped: bool,
    pub fold: Option<Arc<dyn Fn(f64) -> f64 + Send + Sync>>,
}

/// Directed curve reference in a panel outline.
#[derive(Debug, Clone)]
pub struct DraftOutlineSeg {
    pub curve: String,
    pub reverse: bool,
}

impl DraftOutlineSeg {
    pub fn new(curve: impl Into<String>, reverse: bool) -> Self {
        Self {
            curve: curve.into(),
            reverse,
        }
    }
}

/// Interior mark on a `DraftPanel` in chart coordinates.
#[derive(Debug, Clone)]
pub struct DraftMark {
    pub path: Vec<[f64; 2]>,
    pub groove: bool,
    pub stitched: bool,
}

/// A single drafted cloth panel (`DraftPanel` in `draft.ts:40-59`).
#[derive(Clone)]
pub struct DraftPanel {
    pub name: String,
    pub chart: Arc<dyn Chart>,
    pub outline: Vec<DraftOutlineSeg>,
    pub pinned: bool,
    pub cuff: bool,
    pub stiffness: Option<Arc<dyn Fn(f64, f64, DVec3) -> f64 + Send + Sync>>,
    pub shift: Option<Arc<dyn Fn(f64, f64, DVec3) -> [f64; 2] + Send + Sync>>,
    pub gather: Option<Arc<dyn Fn(f64) -> f64 + Send + Sync>>,
    pub marks: Vec<DraftMark>,
    pub quilted: bool,
}

/// Lap overlap specification (`Draft['lap']`).
#[derive(Debug, Clone)]
pub struct DraftLap {
    pub upper: String,
    pub under: String,
}

/// Complete drafted garment ready for `sew()` (`Draft` in `draft.ts:67-80`).
pub struct Draft {
    pub paper: Option<Box<dyn Fn(Measure<'_>) -> HashMap<String, Paper> + Send + Sync>>,
    pub shell: Option<Field>,
    pub collar_fold: Option<Arc<dyn Fn(f64) -> DVec3 + Send + Sync>>,
    pub belt_seat: Option<Vec<[f32; 3]>>,
    pub nodes: Vec<(String, DVec3)>,
    pub curves: Vec<(String, DraftCurve)>,
    pub panels: Vec<DraftPanel>,
    pub lap: Option<DraftLap>,
}

/// Pressed crease edge (`Fold` in `panelMesh.ts:16-20`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fold {
    pub a: u32,
    pub b: u32,
    pub angle: f32,
}

/// Horizontal placket row sampled from hem to collar (`ButtonRow` in `placket.ts:17-21`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonRow {
    pub center: u32,
    pub minus: u32,
    pub plus: u32,
}

/// Triangulated & flattened single panel mesh (`PanelMesh` in `panelMesh.ts:100-108`).
#[derive(Debug, Clone)]
pub struct PanelMesh {
    pub vertices: Vec<u32>,
    pub button_rows: Vec<ButtonRow>,
    pub triangles: Vec<u32>,
    pub uv: Vec<[f32; 2]>,
    pub gather: Vec<f32>,
    pub stiffness: Vec<f32>,
    pub outline: CutOutline,
}

/// Sewn multi-panel garment topology (`Sewn` in `panelMesh.ts:23-31`).
#[derive(Debug, Clone)]
pub struct Sewn {
    pub points: Vec<DVec3>,
    pub curves: HashMap<String, Vec<u32>>,
    pub panels: Vec<PanelMesh>,
    pub folds: Vec<Fold>,
    pub pinned: HashSet<u32>,
    pub cuff: HashSet<u32>,
}

/// 2D triangulation result (`Triangulation` in `panelMesh.ts:201-204`).
#[derive(Debug, Clone)]
pub struct Triangulation {
    /// Interleaved `[u0, v0, u1, v1, ...]` coordinates in `f64`.
    pub uv: Vec<f64>,
    /// Counter-clockwise triangle vertex indices (`len % 3 == 0`).
    pub triangles: Vec<u32>,
}

/// Barycentric point binding on a 2D triangulation (`bindPoint` return value in `panelMesh.ts:255`).
#[derive(Debug, Clone, Copy)]
pub struct BaryHit {
    pub a: usize,
    pub b: usize,
    pub c: usize,
    pub wa: f64,
    pub wb: f64,
    pub wc: f64,
}

/// 1:1 `sew` (`panelMesh.ts:34-68`): samples every seam curve equidistantly at step `h`,
/// welds shared seam vertices across panels, meshes & flattens (or harmonically places) each panel.
pub fn sew(
    nodes: &[(String, DVec3)],
    curves: &[(String, DraftCurve)],
    panels: &[DraftPanel],
    paper_fn: Option<&(dyn Fn(Measure<'_>) -> HashMap<String, Paper> + Send + Sync)>,
    h: f64,
) -> Sewn {
    let mut points: Vec<DVec3> = Vec::new();
    let mut node_ids: HashMap<String, u32> = HashMap::new();
    for (name, p) in nodes {
        let id = points.len() as u32;
        node_ids.insert(name.clone(), id);
        points.push(*p);
    }

    let mut curve_map: HashMap<String, DraftCurve> = HashMap::with_capacity(curves.len());
    let mut curve_ids: HashMap<String, Vec<u32>> = HashMap::with_capacity(curves.len());
    let mut folds: Vec<Fold> = Vec::new();

    for (name, curve) in curves {
        let line = sample_curve(curve, &node_ids, &mut points, h);
        if let Some(ref fold_fn) = curve.fold {
            for k in 1..line.len() {
                let b0 = curve.chart.coords(points[line[k - 1] as usize])[1];
                let b1 = curve.chart.coords(points[line[k] as usize])[1];
                let angle = fold_fn(0.5 * (b0 + b1)) as f32;
                folds.push(Fold {
                    a: line[k - 1],
                    b: line[k],
                    angle,
                });
            }
        }
        curve_ids.insert(name.clone(), line);
        curve_map.insert(name.clone(), curve.clone());
    }

    // Precompute cumulative 3D arc lengths along sampled seam curves.
    let mut lengths: HashMap<String, Vec<f64>> = HashMap::with_capacity(curves.len());
    for (name, line) in &curve_ids {
        let mut arc = Vec::with_capacity(line.len());
        arc.push(0.0);
        for i in 1..line.len() {
            let d = points[line[i] as usize].distance(points[line[i - 1] as usize]);
            arc.push(arc[i - 1] + d);
        }
        lengths.insert(name.clone(), arc);
    }

    let pieces = paper_fn.map(|build| {
        build(&|name: &str| -> f64 {
            *lengths
                .get(name)
                .and_then(|arc| arc.last())
                .unwrap_or_else(|| panic!("missing curve length for `{name}`"))
        })
    });

    let mut meshes = Vec::with_capacity(panels.len());
    for panel in panels {
        let boundary = pieces
            .as_ref()
            .and_then(|map| map.get(&panel.name))
            .map(|piece| paper_outline(piece, panel, &lengths));
        meshes.push(mesh_panel(
            panel,
            &curve_map,
            &curve_ids,
            &mut points,
            h,
            boundary.as_deref(),
        ));
    }

    let mut pinned = HashSet::new();
    let mut cuff = HashSet::new();
    for (i, mesh) in meshes.iter().enumerate() {
        if panels[i].pinned {
            pinned.extend(mesh.vertices.iter().copied());
        }
        if panels[i].cuff {
            cuff.extend(mesh.vertices.iter().copied());
        }
    }

    Sewn {
        points,
        curves: curve_ids,
        panels: meshes,
        folds,
        pinned,
        cuff,
    }
}

/// 1:1 `sampleCurve` (`panelMesh.ts:74-97`).
pub fn sample_curve(
    curve: &DraftCurve,
    node_ids: &HashMap<String, u32>,
    points: &mut Vec<DVec3>,
    h: f64,
) -> Vec<u32> {
    let from_id = *node_ids
        .get(&curve.from)
        .unwrap_or_else(|| panic!("missing curve start node `{}`", curve.from));
    let to_id = *node_ids
        .get(&curve.to)
        .unwrap_or_else(|| panic!("missing curve end node `{}`", curve.to));

    let mut dense: Vec<DVec3> = curve
        .path
        .iter()
        .map(|&[a, b]| curve.chart.point(a, b))
        .collect();
    dense[0] = points[from_id as usize];
    let last_idx = dense.len() - 1;
    dense[last_idx] = points[to_id as usize];

    let mut cumulative = Vec::with_capacity(dense.len());
    cumulative.push(0.0);
    for k in 1..dense.len() {
        cumulative.push(cumulative[k - 1] + dense[k].distance(dense[k - 1]));
    }
    let length = *cumulative.last().unwrap();
    let closed = curve.from == curve.to;
    let min_segs = if closed { 3 } else { 1 };
    let segments = ((length / h).round() as usize).max(min_segs);

    let mut ids = Vec::with_capacity(segments + 1);
    ids.push(from_id);
    let mut j = 0usize;
    for k in 1..segments {
        let target = (length * k as f64) / segments as f64;
        while j + 1 < cumulative.len() - 1 && cumulative[j + 1] < target {
            j += 1;
        }
        let span = (cumulative[j + 1] - cumulative[j]).max(1e-12);
        let w = ((target - cumulative[j]) / span).clamp(0.0, 1.0);
        let a = curve.path[j][0] + (curve.path[j + 1][0] - curve.path[j][0]) * w;
        let b = curve.path[j][1] + (curve.path[j + 1][1] - curve.path[j][1]) * w;
        let vid = points.len() as u32;
        points.push(curve.chart.point(a, b));
        ids.push(vid);
    }
    ids.push(to_id);
    ids
}

fn paper_outline(
    piece: &Paper,
    panel: &DraftPanel,
    lengths: &HashMap<String, Vec<f64>>,
) -> Vec<f64> {
    let mut boundary = Vec::new();
    for seg in &panel.outline {
        let arc = lengths
            .get(&seg.curve)
            .unwrap_or_else(|| panic!("missing curve `{}` in paper_outline", seg.curve));
        let last = arc.len() - 1;
        let total = arc[last].max(1e-12);
        let line_fn = piece.get(&seg.curve).unwrap_or_else(|| {
            panic!(
                "missing paper curve `{}` on panel `{}`",
                seg.curve, panel.name
            )
        });
        for i in 0..last {
            let idx = if seg.reverse { last - i } else { i };
            let [u, v] = line_fn(arc[idx] / total, seg.reverse);
            boundary.push(u);
            boundary.push(v);
        }
    }
    boundary
}

fn outline_ring(
    panel: &DraftPanel,
    curves: &HashMap<String, DraftCurve>,
    curve_ids: &HashMap<String, Vec<u32>>,
) -> (Vec<u32>, Vec<CutRun>) {
    let mut ring: Vec<u32> = Vec::new();
    let mut runs: Vec<CutRun> = Vec::new();
    for seg in &panel.outline {
        let raw = curve_ids.get(&seg.curve).unwrap_or_else(|| {
            panic!(
                "panel `{}` references unknown curve `{}`",
                panel.name, seg.curve
            )
        });
        let ids: Vec<u32> = if seg.reverse {
            raw.iter().copied().rev().collect()
        } else {
            raw.clone()
        };
        if let Some(last) = ring.pop() {
            assert_eq!(
                last, ids[0],
                "panel `{}`: curve `{}` does not connect to previous curve",
                panel.name, seg.curve
            );
        }
        let c = curves.get(&seg.curve).unwrap();
        runs.push(CutRun {
            start: ring.len(),
            segments: ids.len() - 1,
            stitched: c.stitch.as_deref() == Some(panel.name.as_str()),
            lapped: c.lapped,
            fold: c.fold.is_some(),
            dart: c.dart,
        });
        ring.extend_from_slice(&ids);
    }
    let closing = ring.pop();
    assert_eq!(
        closing,
        ring.first().copied(),
        "panel `{}`: outline is not closed",
        panel.name
    );
    (ring, runs)
}

#[inline]
fn unwrap_angle(a: f64, reference: f64) -> f64 {
    a + TAU * ((reference - a) / TAU).round()
}

fn mesh_panel(
    panel: &DraftPanel,
    curves: &HashMap<String, DraftCurve>,
    curve_ids: &HashMap<String, Vec<u32>>,
    points: &mut Vec<DVec3>,
    h: f64,
    paper: Option<&[f64]>,
) -> PanelMesh {
    let (ring, runs) = outline_ring(panel, curves, curve_ids);
    let m = ring.len();
    let outline_pts: Vec<DVec3> = ring.iter().map(|&v| points[v as usize]).collect();

    let mut params: Vec<f64> = Vec::with_capacity(m * 2);
    for &p in &outline_pts {
        let [mut a, b] = panel.chart.coords(p);
        if !params.is_empty() {
            a = unwrap_angle(a, params[params.len() - 2]);
        }
        params.push(a);
        params.push(b);
    }
    let mut min_a = f64::INFINITY;
    let mut max_a = f64::NEG_INFINITY;
    for i in (0..params.len()).step_by(2) {
        min_a = min_a.min(params[i]);
        max_a = max_a.max(params[i]);
    }
    let center = 0.5 * (min_a + max_a);

    let mut coarse_params = params.clone();
    let drape = if paper.is_some() {
        None
    } else {
        Some(flatten_surface(
            panel,
            &outline_pts,
            center,
            &mut coarse_params,
            h,
        ))
    };

    let mut boundary: Vec<f64> = match (&drape, paper) {
        (Some((_, cut)), _) => cut[..m * 2].to_vec(),
        (None, Some(p)) => p.to_vec(),
        (None, None) => unreachable!(),
    };

    let mut inside: Vec<DVec3> = Vec::new();
    let mut button_rows: Vec<ButtonRow> = Vec::new();
    let fine: Triangulation;

    if panel.name == "placket-L" || panel.name == "placket-R" {
        let minus = curve_ids
            .get(if panel.name == "placket-R" {
                "front-edge-R"
            } else {
                "free-L"
            })
            .unwrap();
        let plus = curve_ids
            .get(if panel.name == "placket-L" {
                "front-edge-L"
            } else {
                "free-R"
            })
            .unwrap();
        let hem_curve = curve_ids.get(&format!("hem-{}", panel.name)).unwrap();
        button_rows.push(ButtonRow {
            center: hem_curve[1],
            minus: minus[0],
            plus: plus[0],
        });
        for i in 1..minus.len() - 1 {
            let l = ring.iter().position(|&v| v == minus[i]).unwrap();
            let r = ring.iter().position(|&v| v == plus[i]).unwrap();
            boundary.push(0.5 * (boundary[2 * l] + boundary[2 * r]));
            boundary.push(0.5 * (boundary[2 * l + 1] + boundary[2 * r + 1]));
            let center_id = (points.len() + inside.len()) as u32;
            button_rows.push(ButtonRow {
                center: center_id,
                minus: minus[i],
                plus: plus[i],
            });
            inside.push(panel.chart.point(0.0, params[2 * l + 1]));
        }
        let tab_curve = curve_ids
            .get(if panel.name == "placket-L" {
                "tab-L"
            } else {
                "tab-R"
            })
            .unwrap();
        let last_row = minus.len() - 1;
        button_rows.push(ButtonRow {
            center: tab_curve[0],
            minus: minus[last_row],
            plus: plus[last_row],
        });
        fine = triangulate_points(&boundary, m, &panel.name, 0);
    } else {
        let crease_run = runs.iter().find(|r| r.fold).copied();
        fine = triangulate(&boundary, h, &panel.name, crease_run.as_ref());
        if drape.is_none() {
            place_pattern(&fine, &mut params);
        }
        for i in (m * 2..fine.uv.len()).step_by(2) {
            let [a, b] = if let Some((ref coarse_tris, ref coarse_cut)) = drape {
                interpolate_2d(
                    coarse_tris,
                    coarse_cut,
                    &coarse_params,
                    fine.uv[i],
                    fine.uv[i + 1],
                )
            } else {
                [params[i], params[i + 1]]
            };
            inside.push(panel.chart.point(a, b));
        }
    }

    let base_pt = points.len() as u32;
    let mut vertices = ring.clone();
    for i in 0..inside.len() {
        vertices.push(base_pt + i as u32);
    }
    points.extend_from_slice(&inside);

    let mut plane_f64: Vec<f64> = if paper.is_some() {
        fine.uv.clone()
    } else {
        let mut all_surface = outline_pts;
        all_surface.extend_from_slice(&inside);
        flatten(&fine, &all_surface)
    };

    let at_coords: Vec<[f64; 2]> = vertices
        .iter()
        .map(|&v| panel.chart.coords(points[v as usize]))
        .collect();

    if let Some(ref shift_fn) = panel.shift {
        for (i, &[a, b]) in at_coords.iter().enumerate() {
            let [du, dv] = shift_fn(a, b, points[vertices[i] as usize]);
            plane_f64[i * 2] += du;
            plane_f64[i * 2 + 1] += dv;
        }
    }

    let mut chart_plane = Vec::with_capacity(vertices.len() * 2);
    for (i, &[a, b]) in at_coords.iter().enumerate() {
        let ua = if i < m {
            params[2 * i]
        } else {
            unwrap_angle(a, center)
        };
        chart_plane.push(ua);
        chart_plane.push(b);
    }

    let marks: Vec<Mark> = panel
        .marks
        .iter()
        .map(|mark| {
            let pts: Vec<[f32; 2]> = mark
                .path
                .iter()
                .map(|&[a, b]| {
                    let [u, v] = interpolate_2d(
                        &fine.triangles,
                        &chart_plane,
                        &plane_f64,
                        unwrap_angle(a, center),
                        b,
                    );
                    [u as f32, v as f32]
                })
                .collect();
            Mark {
                points: pts,
                groove: mark.groove,
                stitched: mark.stitched,
            }
        })
        .collect();

    let uv: Vec<[f32; 2]> = plane_f64
        .chunks_exact(2)
        .map(|c| [c[0] as f32, c[1] as f32])
        .collect();
    let outline_points = uv[..m].to_vec();

    let gather: Vec<f32> = at_coords
        .iter()
        .map(|&[_, b]| panel.gather.as_ref().map(|g| g(b) as f32).unwrap_or(1.0))
        .collect();

    let stiffness: Vec<f32> = at_coords
        .iter()
        .enumerate()
        .map(|(i, &[a, b])| {
            panel
                .stiffness
                .as_ref()
                .map(|s| s(a, b, points[vertices[i] as usize]) as f32)
                .unwrap_or(1.0)
        })
        .collect();

    PanelMesh {
        vertices,
        button_rows,
        triangles: fine.triangles,
        uv,
        gather,
        stiffness,
        outline: CutOutline {
            points: outline_points,
            runs,
            quilt: if panel.quilted { Some(0.0) } else { None },
            holes: None,
            marks,
        },
    }
}

/// 1:1 `triangulate` (`panelMesh.ts:207-235`): populates uniform staggered (or crease-aligned)
/// interior grid points and performs Constrained Delaunay Triangulation.
pub fn triangulate(outline: &[f64], h: f64, name: &str, crease: Option<&CutRun>) -> Triangulation {
    let m = outline.len() / 2;
    let mut uv = outline.to_vec();
    let mut min_u = f64::INFINITY;
    let mut max_u = f64::NEG_INFINITY;
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for i in 0..m {
        min_u = min_u.min(uv[i * 2]);
        max_u = max_u.max(uv[i * 2]);
        min_v = min_v.min(uv[i * 2 + 1]);
        max_v = max_v.max(uv[i * 2 + 1]);
    }

    let mut add_row = |start: f64, v: f64| {
        let mut u = start;
        while u < max_u {
            if inside_polygon(&uv, m, u, v) && !near_outline(&uv, m, u, v, h) {
                uv.push(u);
                uv.push(v);
            }
            u += h;
        }
    };

    if let Some(cr) = crease {
        for k in 0..=cr.segments {
            let idx = (2 * (cr.start + k)) % outline.len();
            let u = outline[idx];
            let v = outline[idx + 1];
            add_row(u - ((u - min_u) / h).floor() * h, v);
        }
    } else {
        let row_height = 0.5 * h * 3.0_f64.sqrt();
        let mut k = 0usize;
        let mut v = min_v + 0.5 * row_height;
        while v < max_v {
            let offset = if k % 2 == 1 { 0.5 * h } else { 0.0 };
            add_row(min_u + offset, v);
            k += 1;
            v += row_height;
        }
    }

    triangulate_points(&uv, m, name, 0)
}

/// 1:1 `triangulatePoints` (`panelMesh.ts:238-252`) powered by `spade::ConstrainedDelaunayTriangulation`.
///
/// First `m` points form the outer polygon boundary; last `hole` points (if `hole > 0`) form a convex inner hole;
/// points in `[m, n - hole)` are interior sample vertices.
pub fn triangulate_points(uv: &[f64], m: usize, name: &str, hole: usize) -> Triangulation {
    let n = uv.len() / 2;
    assert!(
        m >= 3 && n >= m + hole,
        "invalid vertex counts for `{name}`"
    );

    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::new();
    let mut handles = Vec::with_capacity(n);
    let mut handle_to_idx: HashMap<usize, usize> = HashMap::with_capacity(n);

    for i in 0..n {
        let pt = Point2::new(uv[i * 2], uv[i * 2 + 1]);
        let vh = cdt
            .insert(pt)
            .unwrap_or_else(|e| panic!("CDT insert failed on `{name}` vertex {i}: {e:?}"));
        handles.push(vh);
        handle_to_idx.insert(vh.index(), i);
    }

    let rim = n - hole;
    let mut constraint_edges: Vec<(usize, usize)> = Vec::with_capacity(m + hole);
    let mut constraint_set: HashSet<(usize, usize)> = HashSet::with_capacity(m + hole);
    let edge_pair = |a: usize, b: usize| -> (usize, usize) { if a < b { (a, b) } else { (b, a) } };
    for i in 0..m {
        let b = (i + 1) % m;
        constraint_edges.push((i, b));
        constraint_set.insert(edge_pair(i, b));
    }
    for i in 0..hole {
        let a = rim + i;
        let b = rim + (i + 1) % hole;
        constraint_edges.push((a, b));
        constraint_set.insert(edge_pair(a, b));
    }

    for &(a, b) in &constraint_edges {
        let ha = handles[a];
        let hb = handles[b];
        if ha != hb && cdt.can_add_constraint(ha, hb) {
            cdt.add_constraint(ha, hb);
        }
    }

    let mut raw_faces: Vec<[usize; 3]> = Vec::new();
    let mut edge_to_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for face in cdt.inner_faces() {
        let verts = face.vertices();
        let (Some(&i), Some(&j), Some(&k)) = (
            handle_to_idx.get(&verts[0].fix().index()),
            handle_to_idx.get(&verts[1].fix().index()),
            handle_to_idx.get(&verts[2].fix().index()),
        ) else {
            continue;
        };
        let f_idx = raw_faces.len();
        raw_faces.push([i, j, k]);
        for (a, b) in [(i, j), (j, k), (k, i)] {
            edge_to_faces
                .entry(edge_pair(a, b))
                .or_default()
                .push(f_idx);
        }
    }

    // Exact Jordan-curve topological exterior (& inner-hole) peeling across non-constraint CDT edges:
    // eliminates both true concavities and 1-ULP collinear convex-hull boundary slivers.
    let mut excluded = vec![false; raw_faces.len()];
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();

    for (&e, faces) in &edge_to_faces {
        if faces.len() == 1 && !constraint_set.contains(&e) {
            let f = faces[0];
            if !excluded[f] {
                excluded[f] = true;
                queue.push_back(f);
            }
        }
    }
    if hole > 0 {
        let hole_uv = &uv[rim * 2..];
        for (f_idx, &[i, j, k]) in raw_faces.iter().enumerate() {
            if excluded[f_idx] {
                continue;
            }
            let all_rim = i >= rim && j >= rim && k >= rim;
            let cu = (uv[i * 2] + uv[j * 2] + uv[k * 2]) / 3.0;
            let cv = (uv[i * 2 + 1] + uv[j * 2 + 1] + uv[k * 2 + 1]) / 3.0;
            if all_rim || inside_polygon(hole_uv, hole, cu, cv) {
                excluded[f_idx] = true;
                queue.push_back(f_idx);
            }
        }
    }

    while let Some(f_idx) = queue.pop_front() {
        let [i, j, k] = raw_faces[f_idx];
        for (a, b) in [(i, j), (j, k), (k, i)] {
            let e = edge_pair(a, b);
            if constraint_set.contains(&e) {
                continue;
            }
            if let Some(adj) = edge_to_faces.get(&e) {
                for &nf in adj {
                    if !excluded[nf] {
                        excluded[nf] = true;
                        queue.push_back(nf);
                    }
                }
            }
        }
    }

    let mut triangles: Vec<u32> = Vec::with_capacity(raw_faces.len() * 3);
    let mut used = vec![false; n];

    for (f_idx, &[i, j, k]) in raw_faces.iter().enumerate() {
        if excluded[f_idx] {
            continue;
        }
        // Ensure strict CCW orientation in 2D (u, v).
        let cross = (uv[j * 2] - uv[i * 2]) * (uv[k * 2 + 1] - uv[i * 2 + 1])
            - (uv[j * 2 + 1] - uv[i * 2 + 1]) * (uv[k * 2] - uv[i * 2]);
        if cross >= 0.0 {
            triangles.extend_from_slice(&[i as u32, j as u32, k as u32]);
        } else {
            triangles.extend_from_slice(&[i as u32, k as u32, j as u32]);
        }
        used[i] = true;
        used[j] = true;
        used[k] = true;
    }

    debug_assert!(
        used.iter().all(|&u| u),
        "panel `{name}`: orphan vertex not referenced by any kept triangle"
    );

    Triangulation {
        uv: uv.to_vec(),
        triangles,
    }
}

/// 1:1 `bindPoint` (`panelMesh.ts:255-274`).
pub fn bind_point(triangles: &[u32], plane: &[f64], u: f64, v: f64) -> BaryHit {
    let mut best = f64::NEG_INFINITY;
    let mut hit: Option<BaryHit> = None;
    for tri in triangles.chunks_exact(3) {
        let i = tri[0] as usize * 2;
        let j = tri[1] as usize * 2;
        let k = tri[2] as usize * 2;
        let x1 = plane[j] - plane[i];
        let y1 = plane[j + 1] - plane[i + 1];
        let x2 = plane[k] - plane[i];
        let y2 = plane[k + 1] - plane[i + 1];
        let det = x1 * y2 - y1 * x2;
        if det.abs() < 1e-18 {
            continue;
        }
        let wj = ((u - plane[i]) * y2 - (v - plane[i + 1]) * x2) / det;
        let wk = (x1 * (v - plane[i + 1]) - y1 * (u - plane[i])) / det;
        let wi = 1.0 - wj - wk;
        let inside = wi.min(wj).min(wk);
        if inside <= best {
            continue;
        }
        best = inside;
        hit = Some(BaryHit {
            a: tri[0] as usize,
            b: tri[1] as usize,
            c: tri[2] as usize,
            wa: wi,
            wb: wj,
            wc: wk,
        });
        if inside >= 0.0 {
            break;
        }
    }
    hit.expect("bind_point called on empty triangulation")
}

fn interpolate_2d(triangles: &[u32], plane: &[f64], values: &[f64], u: f64, v: f64) -> [f64; 2] {
    let hit = bind_point(triangles, plane, u, v);
    let at = |k: usize| {
        hit.wa * values[2 * hit.a + k]
            + hit.wb * values[2 * hit.b + k]
            + hit.wc * values[2 * hit.c + k]
    };
    [at(0), at(1)]
}

/// Even-odd polygon containment test (`insidePolygon` in `panelMesh.ts:283-290`).
pub fn inside_polygon(uv: &[f64], m: usize, u: f64, v: f64) -> bool {
    let mut inside = false;
    let mut j = m - 1;
    for i in 0..m {
        let ui = uv[i * 2];
        let vi = uv[i * 2 + 1];
        let uj = uv[j * 2];
        let vj = uv[j * 2 + 1];
        if (vi > v) != (vj > v) && u < ((uj - ui) * (v - vi)) / (vj - vi) + ui {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Diametral-circle & clearance filter (`nearOutline` in `panelMesh.ts:296-309`).
fn near_outline(uv: &[f64], m: usize, u: f64, v: f64, h: f64) -> bool {
    for i in 0..m {
        let j = (i + 1) % m;
        let ax = uv[i * 2];
        let ay = uv[i * 2 + 1];
        let bx = uv[j * 2];
        let by = uv[j * 2 + 1];
        let ex = bx - ax;
        let ey = by - ay;
        let len2 = ex * ex + ey * ey;
        if len2 <= 1e-18 {
            continue;
        }
        let mx = 0.5 * (ax + bx) - u;
        let my = 0.5 * (ay + by) - v;
        if mx * mx + my * my < 0.36 * len2 {
            return true;
        }
        let t = (((u - ax) * ex + (v - ay) * ey) / len2).clamp(0.0, 1.0);
        let dx = ax + ex * t - u;
        let dy = ay + ey * t - v;
        if dx * dx + dy * dy < 0.3 * h * h {
            return true;
        }
    }
    false
}

/// 1:1 `flatten` (`panelMesh.ts:321-359`): 400-iteration ARAP rigid triangle flattening.
pub fn flatten(tri: &Triangulation, surface: &[DVec3]) -> Vec<f64> {
    let mut plane = tri.uv.clone();
    let mut shape = vec![0.0f64; tri.triangles.len() * 2];
    for (t_idx, tri_v) in tri.triangles.chunks_exact(3).enumerate() {
        let t = t_idx * 3;
        let p0 = surface[tri_v[0] as usize];
        let ab = surface[tri_v[1] as usize] - p0;
        let ac = surface[tri_v[2] as usize] - p0;
        let len = ab.length().max(1e-12);
        let x = ab.dot(ac) / len;
        let y = ab.cross(ac).length() / len;
        let cx = (len + x) / 3.0;
        let cy = y / 3.0;
        let base = t * 2;
        shape[base] = -cx;
        shape[base + 1] = -cy;
        shape[base + 2] = len - cx;
        shape[base + 3] = -cy;
        shape[base + 4] = x - cx;
        shape[base + 5] = y - cy;
    }

    let corners: Vec<usize> = tri.triangles.iter().map(|&v| v as usize * 2).collect();
    for _ in 0..FLATTEN_ITERATIONS {
        for t in (0..corners.len()).step_by(3) {
            let i = corners[t];
            let j = corners[t + 1];
            let k = corners[t + 2];
            let cx = (plane[i] + plane[j] + plane[k]) / 3.0;
            let cy = (plane[i + 1] + plane[j + 1] + plane[k + 1]) / 3.0;
            let mut dot = 0.0;
            let mut cross = 0.0;
            for c in t..t + 3 {
                let sx = shape[c * 2];
                let sy = shape[c * 2 + 1];
                let px = plane[corners[c]] - cx;
                let py = plane[corners[c] + 1] - cy;
                dot += sx * px + sy * py;
                cross += sx * py - sy * px;
            }
            let len = dot.hypot(cross);
            let (cos_a, sin_a) = if len > 1e-15 {
                (dot / len, cross / len)
            } else {
                (1.0, 0.0)
            };
            for c in t..t + 3 {
                let sx = shape[c * 2];
                let sy = shape[c * 2 + 1];
                let v = corners[c];
                plane[v] += (cx + cos_a * sx - sin_a * sy - plane[v]) * FLATTEN_STEP;
                plane[v + 1] += (cy + sin_a * sx + cos_a * sy - plane[v + 1]) * FLATTEN_STEP;
            }
        }
    }
    plane
}

fn flatten_surface(
    panel: &DraftPanel,
    outline: &[DVec3],
    center: f64,
    params: &mut Vec<f64>,
    h: f64,
) -> (Vec<u32>, Vec<f64>) {
    let m = outline.len();
    let mut uv = Vec::with_capacity(params.len());
    for i in (0..params.len()).step_by(2) {
        let a = params[i];
        let b = params[i + 1];
        uv.push((a - center) * panel.chart.radius(b));
        uv.push(b);
    }
    let coarse = triangulate(&uv, h * COARSE, &panel.name, None);
    let mut surface = outline.to_vec();
    for i in (m * 2..coarse.uv.len()).step_by(2) {
        let b = coarse.uv[i + 1];
        let r = panel.chart.radius(b).max(1e-6);
        let a = center + coarse.uv[i] / r;
        params.push(a);
        params.push(b);
        surface.push(panel.chart.point(a, b));
    }
    let cut = flatten(&coarse, &surface);
    (coarse.triangles, cut)
}

/// 1:1 `placePattern` (`panelMesh.ts:382-416`): solves the cotangent-Laplacian harmonic Dirichlet
/// boundary-value problem $L_{II} x_I = -L_{IB} x_B$ for interior chart coordinates `(a, b)`
/// using Jacobi-preconditioned Conjugate Gradient in `f64` (with SOR warm-start & fallback).
pub fn place_pattern(tri: &Triangulation, params: &mut Vec<f64>) {
    let first = params.len() / 2;
    let total = tri.uv.len() / 2;
    let n_int = total.saturating_sub(first);
    if n_int == 0 {
        return;
    }

    let mut neighbors: Vec<HashMap<usize, f64>> = vec![HashMap::new(); n_int];
    for t in tri.triangles.chunks_exact(3) {
        let vs = [t[0] as usize, t[1] as usize, t[2] as usize];
        for k in 0..3 {
            let a = vs[k];
            let b = vs[(k + 1) % 3];
            let c = vs[(k + 2) % 3];
            let ux = tri.uv[2 * a] - tri.uv[2 * c];
            let uy = tri.uv[2 * a + 1] - tri.uv[2 * c + 1];
            let vx = tri.uv[2 * b] - tri.uv[2 * c];
            let vy = tri.uv[2 * b + 1] - tri.uv[2 * c + 1];
            let area2 = (ux * vy - uy * vx).abs().max(1e-15);
            let cot = (ux * vx + uy * vy) / area2;
            if a >= first {
                *neighbors[a - first].entry(b).or_insert(0.0) += cot;
            }
            if b >= first {
                *neighbors[b - first].entry(a).or_insert(0.0) += cot;
            }
        }
    }

    // Build symmetric CSR-like interior matrix A and RHS b_a, b_b:
    // diag[i] * x[i] - sum_{j in int} w_ij * x[j] = sum_{b in bnd} w_ib * params[b]
    let mut diag = vec![0.0f64; n_int];
    let mut int_adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n_int];
    let mut rhs_a = vec![0.0f64; n_int];
    let mut rhs_b = vec![0.0f64; n_int];
    let mut normalized_rows: Vec<Vec<(usize, f64)>> = Vec::with_capacity(n_int);

    for (i, row) in neighbors.iter().enumerate() {
        let sum: f64 = row.values().sum();
        let safe_diag = if sum.abs() > 1e-12 { sum } else { 1.0 };
        diag[i] = safe_diag;
        let mut norm_row = Vec::with_capacity(row.len());
        for (&nbr, &w) in row {
            norm_row.push((nbr * 2, w / safe_diag));
            if nbr >= first {
                int_adj[i].push((nbr - first, w));
            } else {
                rhs_a[i] += w * params[2 * nbr];
                rhs_b[i] += w * params[2 * nbr + 1];
            }
        }
        normalized_rows.push(norm_row);
    }

    // Initialize interior vertices with boundary mean and run 16 SOR warm-start passes.
    let mut mean_a = 0.0;
    let mut mean_b = 0.0;
    for i in 0..first {
        mean_a += params[2 * i];
        mean_b += params[2 * i + 1];
    }
    mean_a /= first.max(1) as f64;
    mean_b /= first.max(1) as f64;
    for _ in 0..n_int {
        params.push(mean_a);
        params.push(mean_b);
    }

    for _ in 0..16 {
        for j in 0..n_int {
            let mut a = 0.0;
            let mut b = 0.0;
            for &(offset, weight) in &normalized_rows[j] {
                a += params[offset] * weight;
                b += params[offset + 1] * weight;
            }
            let idx = 2 * (first + j);
            params[idx] += 1.65 * (a - params[idx]);
            params[idx + 1] += 1.65 * (b - params[idx + 1]);
        }
    }

    // Preconditioned Conjugate Gradient solve for exact harmonic coordinates (tol = 1e-11).
    let apply_a = |x: &[f64], out: &mut [f64]| {
        for i in 0..n_int {
            let mut acc = diag[i] * x[i];
            for &(j, w) in &int_adj[i] {
                acc -= w * x[j];
            }
            out[i] = acc;
        }
    };

    let solve_pcg = |x0: Vec<f64>, rhs: &[f64]| -> Option<Vec<f64>> {
        if diag.iter().any(|&d| d <= 1e-12) {
            return None;
        }
        let mut x = x0;
        let mut ax = vec![0.0f64; n_int];
        apply_a(&x, &mut ax);
        let mut r: Vec<f64> = (0..n_int).map(|i| rhs[i] - ax[i]).collect();
        let mut z: Vec<f64> = (0..n_int).map(|i| r[i] / diag[i]).collect();
        let mut p = z.clone();
        let mut rz_old: f64 = r.iter().zip(&z).map(|(ri, zi)| ri * zi).sum();
        if rz_old.abs() < 1e-24 {
            return Some(x);
        }
        let mut ap = vec![0.0f64; n_int];
        for _ in 0..(n_int * 4).max(256) {
            let max_r = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            if max_r < 1e-11 {
                return Some(x);
            }
            apply_a(&p, &mut ap);
            let p_ap: f64 = p.iter().zip(&ap).map(|(pi, api)| pi * api).sum();
            if p_ap <= 1e-24 || !p_ap.is_finite() {
                return None;
            }
            let alpha = rz_old / p_ap;
            for i in 0..n_int {
                x[i] += alpha * p[i];
                r[i] -= alpha * ap[i];
                z[i] = r[i] / diag[i];
            }
            let rz_new: f64 = r.iter().zip(&z).map(|(ri, zi)| ri * zi).sum();
            if rz_new < 1e-24 {
                return Some(x);
            }
            let beta = rz_new / rz_old;
            for i in 0..n_int {
                p[i] = z[i] + beta * p[i];
            }
            rz_old = rz_new;
        }
        Some(x)
    };

    let init_a: Vec<f64> = (0..n_int).map(|j| params[2 * (first + j)]).collect();
    let init_b: Vec<f64> = (0..n_int).map(|j| params[2 * (first + j) + 1]).collect();

    if let (Some(sol_a), Some(sol_b)) = (solve_pcg(init_a, &rhs_a), solve_pcg(init_b, &rhs_b)) {
        for j in 0..n_int {
            let idx = 2 * (first + j);
            params[idx] = sol_a[j];
            params[idx + 1] = sol_b[j];
        }
    } else {
        // Fallback SOR to convergence (< 1e-8) if an obtuse boundary edge made A slightly indefinite.
        for _ in 0..300 {
            let mut err = 0.0f64;
            for j in 0..n_int {
                let mut a = 0.0;
                let mut b = 0.0;
                for &(offset, weight) in &normalized_rows[j] {
                    a += params[offset] * weight;
                    b += params[offset + 1] * weight;
                }
                let idx = 2 * (first + j);
                let da = a - params[idx];
                let db = b - params[idx + 1];
                params[idx] += 1.65 * da;
                params[idx + 1] += 1.65 * db;
                err = err.max(da.abs()).max(db.abs());
            }
            if err < 1e-8 {
                break;
            }
        }
    }
}
