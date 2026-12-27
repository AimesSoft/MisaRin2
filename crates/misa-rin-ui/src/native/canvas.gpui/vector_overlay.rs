use super::overlay_model::OverlayData;
use super::{CanvasChrome, CanvasState, RULER_SIZE, ResolvedCursor, VectorCursorKind};
use bern_gpui::gpui::{
    self, Bounds, ContentMask, Corners, FillOptions, FillRule, Hsla, LineCap, LineJoin,
    PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions, Window, fill, point, px, size,
};
use std::sync::Arc;

#[inline]
fn rgba(r: f32, g: f32, b: f32, a: f32) -> Hsla {
    Rgba { r, g, b, a }.into()
}

#[inline]
fn win_pt(origin: Point<Pixels>, vx: f64, vy: f64) -> Point<Pixels> {
    point(origin.x + px(vx as f32), origin.y + px(vy as f32))
}

#[inline]
fn fill_rect(
    window: &mut Window,
    origin: Point<Pixels>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    color: Hsla,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    window.paint_quad(fill(
        Bounds::new(win_pt(origin, x, y), size(px(w as f32), px(h as f32))),
        color,
    ));
}

fn stroke_opts(width: f32, cap: LineCap, join: LineJoin) -> PathStyle {
    PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: cap,
        line_join: join,
        ..Default::default()
    })
}

fn stroke_line(
    window: &mut Window,
    origin: Point<Pixels>,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    width: f32,
    cap: LineCap,
    color: Hsla,
) {
    let mut b = PathBuilder::stroke(px(width)).with_style(stroke_opts(width, cap, LineJoin::Miter));
    b.move_to(win_pt(origin, x0, y0));
    b.line_to(win_pt(origin, x1, y1));
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn stroke_polyline(
    window: &mut Window,
    origin: Point<Pixels>,
    pts: &[(f64, f64)],
    closed: bool,
    width: f32,
    cap: LineCap,
    join: LineJoin,
    color: Hsla,
) {
    if pts.len() < 2 {
        return;
    }
    let mut b = PathBuilder::stroke(px(width)).with_style(stroke_opts(width, cap, join));
    b.move_to(win_pt(origin, pts[0].0, pts[0].1));
    for &(x, y) in &pts[1..] {
        b.line_to(win_pt(origin, x, y));
    }
    if closed {
        b.close();
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

/// Phase-accurate dashed polyline stroker so marching ants and dashed guides
/// animate smoothly in GPUI (where `PathBuilder::dash_array` has no phase arg).
#[allow(clippy::too_many_arguments)]
fn stroke_dashed_polyline(
    window: &mut Window,
    origin: Point<Pixels>,
    pts: &[(f64, f64)],
    closed: bool,
    dash: f64,
    gap: f64,
    phase: f64,
    width: f32,
    cap: LineCap,
    color: Hsla,
) {
    if pts.len() < 2 || dash <= 0.0 || gap <= 0.0 {
        return;
    }
    let period = dash + gap;
    let mut offset = phase.rem_euclid(period);
    let mut b = PathBuilder::stroke(px(width)).with_style(stroke_opts(width, cap, LineJoin::Miter));
    let mut has_segment = false;

    let seg_count = if closed { pts.len() } else { pts.len() - 1 };
    for i in 0..seg_count {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        if len < 1e-4 {
            continue;
        }
        let inv_len = 1.0 / len;
        let ux = dx * inv_len;
        let uy = dy * inv_len;

        let mut dist = 0.0;
        while dist < len - 1e-4 {
            let rem = len - dist;
            if offset < dash {
                let draw_len = (dash - offset).min(rem);
                let sx = x0 + ux * dist;
                let sy = y0 + uy * dist;
                let ex = x0 + ux * (dist + draw_len);
                let ey = y0 + uy * (dist + draw_len);
                b.move_to(win_pt(origin, sx, sy));
                b.line_to(win_pt(origin, ex, ey));
                has_segment = true;
                dist += draw_len;
                offset = (offset + draw_len) % period;
            } else {
                let skip_len = (period - offset).min(rem);
                dist += skip_len;
                offset = (offset + skip_len) % period;
            }
        }
    }

    if has_segment && let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn fill_polygon(window: &mut Window, origin: Point<Pixels>, pts: &[(f64, f64)], color: Hsla) {
    if pts.len() < 3 {
        return;
    }
    let mut b = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
        fill_rule: FillRule::EvenOdd,
    }));
    b.move_to(win_pt(origin, pts[0].0, pts[0].1));
    for &(x, y) in &pts[1..] {
        b.line_to(win_pt(origin, x, y));
    }
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn add_circle(b: &mut PathBuilder, origin: Point<Pixels>, cx: f64, cy: f64, r: f64) {
    if r <= 0.05 {
        return;
    }
    let rx = px(r as f32);
    let ry = px(r as f32);
    let left = win_pt(origin, cx - r, cy);
    let right = win_pt(origin, cx + r, cy);
    b.move_to(left);
    b.arc_to(point(rx, ry), px(0.0), false, true, right);
    b.arc_to(point(rx, ry), px(0.0), false, true, left);
    b.close();
}

fn fill_circle(window: &mut Window, origin: Point<Pixels>, cx: f64, cy: f64, r: f64, color: Hsla) {
    let mut b = PathBuilder::fill();
    add_circle(&mut b, origin, cx, cy, r);
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn stroke_circle(
    window: &mut Window,
    origin: Point<Pixels>,
    cx: f64,
    cy: f64,
    r: f64,
    width: f32,
    color: Hsla,
) {
    let mut b = PathBuilder::stroke(px(width));
    add_circle(&mut b, origin, cx, cy, r);
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn fill_and_stroke_square(
    window: &mut Window,
    origin: Point<Pixels>,
    cx: f64,
    cy: f64,
    half: f64,
    fill_color: Hsla,
    stroke_color: Hsla,
    stroke_w: f32,
) {
    let x0 = cx - half;
    let y0 = cy - half;
    let d = half * 2.0;
    fill_rect(window, origin, x0, y0, d, d, fill_color);
    let pts = [(x0, y0), (x0 + d, y0), (x0 + d, y0 + d), (x0, y0 + d)];
    stroke_polyline(
        window,
        origin,
        &pts,
        true,
        stroke_w,
        LineCap::Butt,
        LineJoin::Miter,
        stroke_color,
    );
}

// =============================================================================
// Vector Overlays & Self-Drawn Canvas Cursor (clipped to paintable area)
// =============================================================================

pub(super) fn paint_vector_overlays_and_cursor(
    st: &CanvasState,
    cursor: ResolvedCursor,
    bounds: Bounds<Pixels>,
    vw: f64,
    vh: f64,
    window: &mut Window,
) {
    let paint_w = (vw - RULER_SIZE).max(1.0);
    let paint_h = (vh - RULER_SIZE).max(1.0);
    let origin = bounds.origin;
    let paint_bounds = Bounds::new(
        win_pt(origin, RULER_SIZE, RULER_SIZE),
        size(px(paint_w as f32), px(paint_h as f32)),
    );

    window.with_content_mask(
        Some(ContentMask {
            bounds: paint_bounds,
        }),
        |window| {
            if let Some(ref ov) = st.overlay {
                paint_overlay_layers(st, ov, origin, vw, vh, window);
            }
            if let ResolvedCursor::Vector {
                kind,
                pos: (vx, vy),
                diameter,
            } = cursor
            {
                paint_canvas_cursor(kind, vx, vy, diameter, origin, window);
            }
        },
    );
}

fn paint_overlay_layers(
    st: &CanvasState,
    ov: &OverlayData,
    origin: Point<Pixels>,
    vw: f64,
    vh: f64,
    window: &mut Window,
) {
    let z = st.zoom.max(0.05);

    // 1. Perspective guide lines & VP handles
    if ov.perspective_visible {
        for &(x0, y0, x1, y1, is_horizon) in &ov.perspective_lines {
            let (vx0, vy0) = st.canvas_to_view(x0, y0, vw, vh);
            let (vx1, vy1) = st.canvas_to_view(x1, y1, vw, vh);
            if is_horizon {
                stroke_line(
                    window,
                    origin,
                    vx0,
                    vy0,
                    vx1,
                    vy1,
                    1.5,
                    LineCap::Butt,
                    rgba(1.0, 0.68, 0.22, 0.85),
                );
            } else {
                stroke_line(
                    window,
                    origin,
                    vx0,
                    vy0,
                    vx1,
                    vy1,
                    1.0,
                    LineCap::Butt,
                    rgba(0.26, 0.78, 1.0, 0.45),
                );
            }
        }
        for &(hx, hy) in &ov.perspective_handles {
            let (vx, vy) = st.canvas_to_view(hx, hy, vw, vh);
            fill_circle(window, origin, vx, vy, 7.0, rgba(0.14, 0.66, 1.0, 0.92));
            stroke_circle(window, origin, vx, vy, 7.0, 1.5, rgba(1.0, 1.0, 1.0, 0.95));
        }
    }

    // 2. Symmetry axis guide lines & center reticle
    if ov.symmetry_visible && !ov.symmetry_lines.is_empty() {
        for &(x0, y0, x1, y1) in &ov.symmetry_lines {
            let (vx0, vy0) = st.canvas_to_view(x0, y0, vw, vh);
            let (vx1, vy1) = st.canvas_to_view(x1, y1, vw, vh);
            let seg = [(vx0, vy0), (vx1, vy1)];
            stroke_dashed_polyline(
                window,
                origin,
                &seg,
                false,
                6.0,
                4.0,
                0.0,
                2.4,
                LineCap::Butt,
                rgba(0.04, 0.06, 0.09, 0.25),
            );
            stroke_dashed_polyline(
                window,
                origin,
                &seg,
                false,
                6.0,
                4.0,
                0.0,
                1.4,
                LineCap::Butt,
                rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.78),
            );
        }
        if let Some((ax, ay)) = ov.symmetry_axis {
            let (vx, vy) = st.canvas_to_view(ax, ay, vw, vh);
            stroke_circle(
                window,
                origin,
                vx,
                vy,
                5.0,
                2.6,
                rgba(0.04, 0.06, 0.09, 0.35),
            );
            stroke_circle(
                window,
                origin,
                vx,
                vy,
                5.0,
                1.5,
                rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.92),
            );
            let cyan = rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.92);
            stroke_line(
                window,
                origin,
                vx - 3.0,
                vy,
                vx + 3.0,
                vy,
                1.25,
                LineCap::Butt,
                cyan,
            );
            stroke_line(
                window,
                origin,
                vx,
                vy - 3.0,
                vx,
                vy + 3.0,
                1.25,
                LineCap::Butt,
                cyan,
            );
        }
    }

    // 3. Animated marching ants selection polygons
    if !ov.selection_polygons.is_empty() {
        let mut view_polys: Vec<Vec<(f64, f64)>> = Vec::with_capacity(ov.selection_polygons.len());
        for poly in &ov.selection_polygons {
            if poly.len() < 2 {
                continue;
            }
            view_polys.push(
                poly.iter()
                    .map(|&(px, py)| st.canvas_to_view(px, py, vw, vh))
                    .collect(),
            );
        }
        if ov.selection_fill_alpha > 0.0 && !view_polys.is_empty() {
            let mut b = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
                fill_rule: FillRule::EvenOdd,
            }));
            for pts in &view_polys {
                if pts.len() < 3 {
                    continue;
                }
                b.move_to(win_pt(origin, pts[0].0, pts[0].1));
                for &(vx, vy) in &pts[1..] {
                    b.line_to(win_pt(origin, vx, vy));
                }
                b.close();
            }
            if let Ok(path) = b.build() {
                window.paint_path(
                    path,
                    rgba(
                        138.0 / 255.0,
                        43.0 / 255.0,
                        226.0 / 255.0,
                        ov.selection_fill_alpha as f32,
                    ),
                );
            }
        }
        for pts in &view_polys {
            stroke_polyline(
                window,
                origin,
                pts,
                true,
                1.25,
                LineCap::Butt,
                LineJoin::Miter,
                rgba(1.0, 1.0, 1.0, 0.95),
            );
            stroke_dashed_polyline(
                window,
                origin,
                pts,
                true,
                6.0,
                6.0,
                st.marching_phase,
                1.25,
                LineCap::Butt,
                rgba(0.05, 0.05, 0.08, 0.95),
            );
        }
    }

    // 4. Live selection preview (rectangle / ellipse / polygon / freehand lasso)
    if let Some(ref sp) = ov.selection_preview {
        let mut canvas_pts = sp.points.clone();
        if canvas_pts.len() < 2 && sp.shape != "lasso" {
            let [min_x, min_y, max_x, max_y] = sp.bounds;
            if (max_x - min_x).abs() > 0.01 || (max_y - min_y).abs() > 0.01 {
                if sp.shape == "ellipse" {
                    let cx = (min_x + max_x) * 0.5;
                    let cy = (min_y + max_y) * 0.5;
                    let rx = (max_x - min_x).abs() * 0.5;
                    let ry = (max_y - min_y).abs() * 0.5;
                    for i in 0..48 {
                        let a = (i as f64 / 48.0) * std::f64::consts::TAU;
                        canvas_pts.push((cx + rx * a.cos(), cy + ry * a.sin()));
                    }
                } else {
                    canvas_pts = vec![
                        (min_x, min_y),
                        (max_x, min_y),
                        (max_x, max_y),
                        (min_x, max_y),
                    ];
                }
            }
        }
        if canvas_pts.len() >= 2 {
            let view_pts: Vec<(f64, f64)> = canvas_pts
                .iter()
                .map(|&(px, py)| st.canvas_to_view(px, py, vw, vh))
                .collect();
            if sp.fill && view_pts.len() >= 3 {
                fill_polygon(
                    window,
                    origin,
                    &view_pts,
                    rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 85.0 / 255.0),
                );
            }
            let is_lasso = sp.shape == "lasso" || !sp.fill;
            let (stroke_w, dash_len, base_col, dash_col) = if is_lasso {
                (
                    1.25,
                    6.0,
                    rgba(1.0, 1.0, 1.0, 0.95),
                    rgba(0.05, 0.05, 0.08, 0.95),
                )
            } else {
                (
                    1.4,
                    5.0,
                    rgba(1.0, 1.0, 1.0, 0.92),
                    rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 0.98),
                )
            };
            stroke_polyline(
                window,
                origin,
                &view_pts,
                sp.closed,
                stroke_w,
                LineCap::Butt,
                LineJoin::Miter,
                base_col,
            );
            stroke_dashed_polyline(
                window,
                origin,
                &view_pts,
                sp.closed,
                dash_len,
                dash_len,
                st.marching_phase,
                stroke_w,
                LineCap::Butt,
                dash_col,
            );
            if sp.shape == "polygon" && !sp.closed {
                let vertex_count = if sp.hover.is_some() {
                    view_pts.len().saturating_sub(1)
                } else {
                    view_pts.len()
                };
                for (idx, &(vx, vy)) in view_pts.iter().take(vertex_count).enumerate() {
                    let r = if idx == 0 { 4.5 } else { 3.2 };
                    fill_circle(window, origin, vx, vy, r, rgba(1.0, 1.0, 1.0, 1.0));
                    stroke_circle(
                        window,
                        origin,
                        vx,
                        vy,
                        r,
                        1.3,
                        rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 1.0),
                    );
                }
            }
        }
    }

    // 5. Live shape tool preview (rectangle / ellipse / triangle / line)
    if let Some(ref shp) = ov.shape_preview {
        let mut canvas_pts = shp.points.clone();
        if canvas_pts.len() < 2 {
            canvas_pts = vec![shp.start, shp.end];
        }
        let view_pts: Vec<(f64, f64)> = canvas_pts
            .iter()
            .map(|&(px, py)| st.canvas_to_view(px, py, vw, vh))
            .collect();
        if view_pts.len() >= 2 {
            let a = (((shp.color_argb >> 24) & 0xFF) as f32 / 255.0).max(0.45);
            let r = ((shp.color_argb >> 16) & 0xFF) as f32 / 255.0;
            let g = ((shp.color_argb >> 8) & 0xFF) as f32 / 255.0;
            let b = (shp.color_argb & 0xFF) as f32 / 255.0;
            let is_line = shp.variant == "line";

            if !is_line && shp.filled && view_pts.len() >= 3 {
                fill_polygon(
                    window,
                    origin,
                    &view_pts,
                    rgba(r, g, b, (a * 0.72).clamp(0.18, 0.85)),
                );
            }
            let stroke_w = (shp.stroke_width * z).clamp(1.25, 256.0) as f32;
            stroke_polyline(
                window,
                origin,
                &view_pts,
                !is_line,
                stroke_w,
                LineCap::Round,
                LineJoin::Round,
                rgba(r, g, b, a * 0.85),
            );
            stroke_dashed_polyline(
                window,
                origin,
                &view_pts,
                !is_line,
                4.0,
                4.0,
                0.0,
                1.0,
                LineCap::Butt,
                rgba(0.24, 0.68, 1.0, 0.90),
            );
        }
    }

    // 6. Perspective pen live alignment preview
    if let Some(ref pp) = ov.perspective_pen_preview {
        let (ax, ay) = st.canvas_to_view(pp.anchor.0, pp.anchor.1, vw, vh);
        let (tx, ty) = st.canvas_to_view(pp.target.0, pp.target.1, vw, vh);
        let (sx, sy) = st.canvas_to_view(pp.snapped.0, pp.snapped.1, vw, vh);
        let (lr, lg, lb) = if pp.valid {
            (0.18_f32, 0.84_f32, 0.42_f32)
        } else {
            (0.96_f32, 0.28_f32, 0.28_f32)
        };

        if (tx - sx).hypot(ty - sy) > 2.0 {
            stroke_dashed_polyline(
                window,
                origin,
                &[(ax, ay), (tx, ty)],
                false,
                4.0,
                4.0,
                0.0,
                1.0,
                LineCap::Butt,
                rgba(lr, lg, lb, 0.42),
            );
        }
        stroke_line(
            window,
            origin,
            ax,
            ay,
            sx,
            sy,
            3.2,
            LineCap::Round,
            rgba(0.0, 0.0, 0.0, 0.55),
        );
        stroke_line(
            window,
            origin,
            ax,
            ay,
            sx,
            sy,
            1.8,
            LineCap::Round,
            rgba(lr, lg, lb, 0.96),
        );

        fill_circle(window, origin, ax, ay, 4.5, rgba(1.0, 1.0, 1.0, 1.0));
        stroke_circle(window, origin, ax, ay, 4.5, 1.6, rgba(lr, lg, lb, 1.0));

        fill_circle(window, origin, sx, sy, 4.0, rgba(lr, lg, lb, 0.95));
        stroke_circle(window, origin, sx, sy, 4.0, 1.3, rgba(1.0, 1.0, 1.0, 0.95));
    }

    // 7. Free transform quad & 9 handles
    if let Some(corners) = ov.free_transform_corners {
        let pts: Vec<(f64, f64)> = corners
            .iter()
            .map(|&(x, y)| st.canvas_to_view(x, y, vw, vh))
            .collect();
        stroke_polyline(
            window,
            origin,
            &pts,
            true,
            1.5,
            LineCap::Butt,
            LineJoin::Miter,
            rgba(0.25, 0.62, 1.0, 0.95),
        );
        for &(hx, hy, is_rot) in &ov.free_transform_handles {
            let (vx, vy) = st.canvas_to_view(hx, hy, vw, vh);
            if is_rot {
                fill_circle(window, origin, vx, vy, 6.0, rgba(1.0, 1.0, 1.0, 1.0));
                stroke_circle(
                    window,
                    origin,
                    vx,
                    vy,
                    6.0,
                    1.5,
                    rgba(0.16, 0.52, 0.98, 1.0),
                );
            } else {
                fill_and_stroke_square(
                    window,
                    origin,
                    vx,
                    vy,
                    4.5,
                    rgba(1.0, 1.0, 1.0, 1.0),
                    rgba(0.16, 0.52, 0.98, 1.0),
                    1.5,
                );
            }
        }
    }

    // 8. 3D Layer Gizmo (X=#FF4D5A, Y=#38D97A, Z=#4DA3FF)
    if let Some(ref gz) = ov.scene3d_gizmo {
        let (cx, cy) = st.canvas_to_view(gz.center.0, gz.center.1, vw, vh);
        let (xx, xy) = st.canvas_to_view(gz.axis_x.0, gz.axis_x.1, vw, vh);
        let (yx, yy) = st.canvas_to_view(gz.axis_y.0, gz.axis_y.1, vw, vh);
        let (zx, zy) = st.canvas_to_view(gz.axis_z.0, gz.axis_z.1, vw, vh);
        let is_scale = gz.mode == "scale";
        let is_translate = gz.mode == "translate";
        let is_rotate = !is_scale && !is_translate;

        if is_rotate {
            let rx = (xx - cx).hypot(xy - cy);
            let ry = (yx - cx).hypot(yy - cy);
            let rz = (zx - cx).hypot(zy - cy);
            let ring_r = 24.0_f64.max(rx.max(ry.max(rz)));
            stroke_circle(
                window,
                origin,
                cx,
                cy,
                ring_r,
                2.8,
                rgba(0.04, 0.04, 0.06, 0.45),
            );
            stroke_circle(
                window,
                origin,
                cx,
                cy,
                ring_r,
                1.25,
                rgba(1.0, 1.0, 1.0, 0.35),
            );
        }

        let axes = [
            ("x", (xx, xy), (1.0_f32, 77.0 / 255.0, 90.0 / 255.0)),
            ("y", (yx, yy), (56.0 / 255.0, 217.0 / 255.0, 122.0 / 255.0)),
            ("z", (zx, zy), (77.0 / 255.0, 163.0 / 255.0, 1.0_f32)),
        ];
        for &(key, (ex, ey), (r, g, b)) in &axes {
            let is_active = gz.active_axis.as_deref() == Some(key);
            let line_w = if is_active { 3.8_f32 } else { 2.2_f32 };
            let alpha = if is_active { 1.0_f32 } else { 0.90_f32 };

            stroke_line(
                window,
                origin,
                cx,
                cy,
                ex,
                ey,
                line_w + 2.0,
                LineCap::Round,
                rgba(0.04, 0.04, 0.06, 0.72),
            );
            stroke_line(
                window,
                origin,
                cx,
                cy,
                ex,
                ey,
                line_w,
                LineCap::Round,
                rgba(r, g, b, alpha),
            );

            let dx = ex - cx;
            let dy = ey - cy;
            let len = dx.hypot(dy);
            let (ux, uy) = if len > 1e-3 {
                (dx / len, dy / len)
            } else {
                (1.0, 0.0)
            };
            let (nx, ny) = (-uy, ux);

            if is_scale {
                let hs = if is_active { 6.0 } else { 4.5 };
                let border_c = if is_active {
                    rgba(1.0, 1.0, 1.0, 1.0)
                } else {
                    rgba(0.05, 0.05, 0.08, 0.95)
                };
                fill_and_stroke_square(
                    window,
                    origin,
                    ex,
                    ey,
                    hs,
                    rgba(r, g, b, alpha),
                    border_c,
                    1.4,
                );
            } else if is_translate {
                let ah_len = if is_active { 13.0 } else { 10.5 };
                let ah_hw = if is_active { 5.8 } else { 4.6 };
                let tip = (ex + ux * (ah_len * 0.45), ey + uy * (ah_len * 0.45));
                let base_l = (
                    ex - ux * (ah_len * 0.55) + nx * ah_hw,
                    ey - uy * (ah_len * 0.55) + ny * ah_hw,
                );
                let base_r = (
                    ex - ux * (ah_len * 0.55) - nx * ah_hw,
                    ey - uy * (ah_len * 0.55) - ny * ah_hw,
                );
                let tri = [tip, base_l, base_r];
                fill_polygon(window, origin, &tri, rgba(r, g, b, alpha));
                let border_c = if is_active {
                    rgba(1.0, 1.0, 1.0, 1.0)
                } else {
                    rgba(0.05, 0.05, 0.08, 0.90)
                };
                stroke_polyline(
                    window,
                    origin,
                    &tri,
                    true,
                    1.25,
                    LineCap::Round,
                    LineJoin::Round,
                    border_c,
                );
            } else {
                let hr = if is_active { 6.8 } else { 5.2 };
                fill_circle(window, origin, ex, ey, hr, rgba(0.06, 0.06, 0.09, 0.85));
                stroke_circle(
                    window,
                    origin,
                    ex,
                    ey,
                    hr,
                    if is_active { 2.8 } else { 2.1 },
                    rgba(r, g, b, alpha),
                );
                let dr = if is_active { 2.4 } else { 1.8 };
                let dot_c = if is_active {
                    rgba(1.0, 1.0, 1.0, 1.0)
                } else {
                    rgba(r, g, b, alpha)
                };
                fill_circle(window, origin, ex, ey, dr, dot_c);
            }
        }

        fill_circle(window, origin, cx, cy, 5.5, rgba(0.05, 0.05, 0.08, 0.82));
        stroke_circle(window, origin, cx, cy, 5.5, 2.0, rgba(1.0, 1.0, 1.0, 0.98));
        fill_circle(window, origin, cx, cy, 1.8, rgba(1.0, 1.0, 1.0, 0.98));
    }

    // 9. Curve pen committed nodes & interactive smooth Bezier/quadratic preview
    if !ov.curve_points.is_empty() {
        let pts: Vec<(f64, f64)> = ov
            .curve_points
            .iter()
            .map(|&(x, y)| st.canvas_to_view(x, y, vw, vh))
            .collect();
        stroke_polyline(
            window,
            origin,
            &pts,
            false,
            1.35,
            LineCap::Round,
            LineJoin::Round,
            rgba(0.98, 0.48, 0.18, 0.72),
        );
        for &(vx, vy) in &pts {
            fill_circle(window, origin, vx, vy, 3.8, rgba(1.0, 1.0, 1.0, 1.0));
            stroke_circle(
                window,
                origin,
                vx,
                vy,
                3.8,
                1.4,
                rgba(0.98, 0.48, 0.18, 1.0),
            );
        }
    }
    if ov.curve_pen.active || ov.curve_pen.placing || !ov.curve_pen.preview_points.is_empty() {
        let smooth_pts: Vec<(f64, f64)> = ov
            .curve_pen
            .preview_points
            .iter()
            .map(|&(x, y)| st.canvas_to_view(x, y, vw, vh))
            .collect();
        if smooth_pts.len() >= 2 {
            stroke_polyline(
                window,
                origin,
                &smooth_pts,
                false,
                3.0,
                LineCap::Round,
                LineJoin::Round,
                rgba(0.0, 0.0, 0.0, 0.45),
            );
            stroke_polyline(
                window,
                origin,
                &smooth_pts,
                false,
                1.8,
                LineCap::Round,
                LineJoin::Round,
                rgba(0.98, 0.48, 0.18, 0.96),
            );
        }
        let anchor_v = ov
            .curve_pen
            .anchor
            .map(|(x, y)| st.canvas_to_view(x, y, vw, vh));
        let end_v = ov
            .curve_pen
            .end
            .map(|(x, y)| st.canvas_to_view(x, y, vw, vh));
        let ctrl_v = ov
            .curve_pen
            .control
            .map(|(x, y)| st.canvas_to_view(x, y, vw, vh));
        if let Some((cx, cy)) = ctrl_v {
            if let Some((ax, ay)) = anchor_v {
                stroke_dashed_polyline(
                    window,
                    origin,
                    &[(ax, ay), (cx, cy)],
                    false,
                    4.0,
                    4.0,
                    0.0,
                    1.1,
                    LineCap::Butt,
                    rgba(0.28, 0.74, 1.0, 0.85),
                );
            }
            if let Some((ex, ey)) = end_v {
                stroke_dashed_polyline(
                    window,
                    origin,
                    &[(ex, ey), (cx, cy)],
                    false,
                    4.0,
                    4.0,
                    0.0,
                    1.1,
                    LineCap::Butt,
                    rgba(0.28, 0.74, 1.0, 0.85),
                );
            }
            fill_circle(window, origin, cx, cy, 4.2, rgba(0.24, 0.72, 1.0, 0.95));
            stroke_circle(window, origin, cx, cy, 4.2, 1.4, rgba(1.0, 1.0, 1.0, 0.98));
        }
        for pt in [anchor_v, end_v].into_iter().flatten() {
            fill_circle(window, origin, pt.0, pt.1, 4.5, rgba(1.0, 1.0, 1.0, 1.0));
            stroke_circle(
                window,
                origin,
                pt.0,
                pt.1,
                4.5,
                1.6,
                rgba(0.98, 0.48, 0.18, 1.0),
            );
        }
    }

    // 10. Vector pen path, Bezier handles, anchors & hover feedback
    if ov.vector_pen.active {
        let ps_r = 30.0 / 255.0;
        let ps_g = 136.0 / 255.0;
        let ps_b = 229.0 / 255.0;

        let curve_pts: Vec<(f64, f64)> = ov
            .vector_pen
            .curve_points
            .iter()
            .map(|&(x, y)| st.canvas_to_view(x, y, vw, vh))
            .collect();
        if curve_pts.len() >= 2 {
            stroke_polyline(
                window,
                origin,
                &curve_pts,
                false,
                2.6,
                LineCap::Round,
                LineJoin::Round,
                rgba(1.0, 1.0, 1.0, 0.55),
            );
            stroke_polyline(
                window,
                origin,
                &curve_pts,
                false,
                1.5,
                LineCap::Round,
                LineJoin::Round,
                rgba(ps_r, ps_g, ps_b, 1.0),
            );
        }

        let rubber_pts: Vec<(f64, f64)> = ov
            .vector_pen
            .rubber_points
            .iter()
            .map(|&(x, y)| st.canvas_to_view(x, y, vw, vh))
            .collect();
        if rubber_pts.len() >= 2 {
            stroke_dashed_polyline(
                window,
                origin,
                &rubber_pts,
                false,
                5.0,
                4.0,
                0.0,
                1.3,
                LineCap::Round,
                rgba(ps_r, ps_g, ps_b, 0.78),
            );
        }

        for anc in &ov.vector_pen.anchors {
            let (ax, ay) = st.canvas_to_view(anc.pos.0, anc.pos.1, vw, vh);
            for handle in [anc.handle_in, anc.handle_out].into_iter().flatten() {
                let (hx, hy) = st.canvas_to_view(handle.0, handle.1, vw, vh);
                stroke_line(
                    window,
                    origin,
                    ax,
                    ay,
                    hx,
                    hy,
                    1.0,
                    LineCap::Butt,
                    rgba(ps_r, ps_g, ps_b, 0.85),
                );
                fill_circle(window, origin, hx, hy, 3.2, rgba(1.0, 1.0, 1.0, 1.0));
                stroke_circle(
                    window,
                    origin,
                    hx,
                    hy,
                    3.2,
                    1.3,
                    rgba(ps_r, ps_g, ps_b, 1.0),
                );
            }
        }

        for anc in &ov.vector_pen.anchors {
            let (ax, ay) = st.canvas_to_view(anc.pos.0, anc.pos.1, vw, vh);
            if anc.selected {
                fill_and_stroke_square(
                    window,
                    origin,
                    ax,
                    ay,
                    3.0,
                    rgba(ps_r, ps_g, ps_b, 1.0),
                    rgba(1.0, 1.0, 1.0, 1.0),
                    1.2,
                );
            } else {
                fill_and_stroke_square(
                    window,
                    origin,
                    ax,
                    ay,
                    3.0,
                    rgba(1.0, 1.0, 1.0, 1.0),
                    rgba(ps_r, ps_g, ps_b, 1.0),
                    1.4,
                );
            }
        }

        if let Some((hcx, hcy)) = ov.vector_pen.hover_point {
            let (hx, hy) = st.canvas_to_view(hcx, hcy, vw, vh);
            match ov.vector_pen.hover_kind.as_str() {
                "close" => {
                    stroke_circle(
                        window,
                        origin,
                        hx,
                        hy,
                        7.5,
                        1.8,
                        rgba(ps_r, ps_g, ps_b, 1.0),
                    );
                }
                "add" => {
                    fill_circle(window, origin, hx, hy, 4.5, rgba(1.0, 1.0, 1.0, 1.0));
                    stroke_circle(
                        window,
                        origin,
                        hx,
                        hy,
                        4.5,
                        1.3,
                        rgba(ps_r, ps_g, ps_b, 1.0),
                    );
                    let blue = rgba(ps_r, ps_g, ps_b, 1.0);
                    stroke_line(
                        window,
                        origin,
                        hx - 2.2,
                        hy,
                        hx + 2.2,
                        hy,
                        1.2,
                        LineCap::Round,
                        blue,
                    );
                    stroke_line(
                        window,
                        origin,
                        hx,
                        hy - 2.2,
                        hx,
                        hy + 2.2,
                        1.2,
                        LineCap::Round,
                        blue,
                    );
                }
                "delete" => {
                    stroke_circle(
                        window,
                        origin,
                        hx,
                        hy,
                        7.0,
                        1.8,
                        rgba(229.0 / 255.0, 57.0 / 255.0, 53.0 / 255.0, 1.0),
                    );
                }
                "convert" => {
                    stroke_circle(
                        window,
                        origin,
                        hx,
                        hy,
                        7.0,
                        1.8,
                        rgba(251.0 / 255.0, 140.0 / 255.0, 0.0, 1.0),
                    );
                }
                "select" => {
                    fill_circle(window, origin, hx, hy, 6.5, rgba(ps_r, ps_g, ps_b, 0.28));
                    stroke_circle(
                        window,
                        origin,
                        hx,
                        hy,
                        6.5,
                        1.2,
                        rgba(ps_r, ps_g, ps_b, 0.85),
                    );
                }
                _ => {}
            }
        }
    }

    // 11. Text hover highlight border
    if let Some(ref th) = ov.text_hover {
        let corners = match th.corners {
            Some([p0, p1, p2, p3]) => [
                st.canvas_to_view(p0.0, p0.1, vw, vh),
                st.canvas_to_view(p1.0, p1.1, vw, vh),
                st.canvas_to_view(p2.0, p2.1, vw, vh),
                st.canvas_to_view(p3.0, p3.1, vw, vh),
            ],
            None => {
                let [hl, ht, hr, hb] = th.bounds;
                [
                    st.canvas_to_view(hl, ht, vw, vh),
                    st.canvas_to_view(hr, ht, vw, vh),
                    st.canvas_to_view(hr, hb, vw, vh),
                    st.canvas_to_view(hl, hb, vw, vh),
                ]
            }
        };
        stroke_polyline(
            window,
            origin,
            &corners,
            true,
            2.2,
            LineCap::Butt,
            LineJoin::Miter,
            rgba(1.0, 1.0, 1.0, 0.72),
        );
        stroke_polyline(
            window,
            origin,
            &corners,
            true,
            1.0,
            LineCap::Butt,
            LineJoin::Miter,
            rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.96),
        );
    }

    // 12. Active text session overlay (creating_box, selection_quads, frame, IME underlines, 8+1 handles, caret)
    if let Some(ref tp) = ov.text_preview
        && tp.active
    {
        if let Some([cx0, cy0, cx1, cy1]) = tp.creating_box {
            let c_pts = [
                st.canvas_to_view(cx0, cy0, vw, vh),
                st.canvas_to_view(cx1, cy0, vw, vh),
                st.canvas_to_view(cx1, cy1, vw, vh),
                st.canvas_to_view(cx0, cy1, vw, vh),
            ];
            fill_polygon(
                window,
                origin,
                &c_pts,
                rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.10),
            );
            stroke_polyline(
                window,
                origin,
                &c_pts,
                true,
                2.0,
                LineCap::Butt,
                LineJoin::Miter,
                rgba(1.0, 1.0, 1.0, 0.88),
            );
            stroke_dashed_polyline(
                window,
                origin,
                &c_pts,
                true,
                5.0,
                4.0,
                0.0,
                1.25,
                LineCap::Butt,
                rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.98),
            );
        }

        let view_corners = match tp.corners {
            Some([p0, p1, p2, p3]) => [
                st.canvas_to_view(p0.0, p0.1, vw, vh),
                st.canvas_to_view(p1.0, p1.1, vw, vh),
                st.canvas_to_view(p2.0, p2.1, vw, vh),
                st.canvas_to_view(p3.0, p3.1, vw, vh),
            ],
            None => {
                let [l, t, r, b] = tp.bounds;
                [
                    st.canvas_to_view(l, t, vw, vh),
                    st.canvas_to_view(r, t, vw, vh),
                    st.canvas_to_view(r, b, vw, vh),
                    st.canvas_to_view(l, b, vw, vh),
                ]
            }
        };

        // Selection highlight quads
        if !tp.selection_quads.is_empty() {
            let sel_color = rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.28);
            for quad in &tp.selection_quads {
                let q = [
                    st.canvas_to_view(quad[0].0, quad[0].1, vw, vh),
                    st.canvas_to_view(quad[1].0, quad[1].1, vw, vh),
                    st.canvas_to_view(quad[2].0, quad[2].1, vw, vh),
                    st.canvas_to_view(quad[3].0, quad[3].1, vw, vh),
                ];
                fill_polygon(window, origin, &q, sel_color);
            }
        }

        // Text frame
        if tp.is_box_mode {
            fill_polygon(
                window,
                origin,
                &view_corners,
                rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.03),
            );
        }
        stroke_polyline(
            window,
            origin,
            &view_corners,
            true,
            if tp.is_box_mode { 2.0 } else { 1.6 },
            LineCap::Butt,
            LineJoin::Miter,
            rgba(1.0, 1.0, 1.0, if tp.is_box_mode { 0.88 } else { 0.80 }),
        );
        if tp.is_box_mode {
            stroke_dashed_polyline(
                window,
                origin,
                &view_corners,
                true,
                6.0,
                3.0,
                0.0,
                1.2,
                LineCap::Butt,
                rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.96),
            );
        } else {
            stroke_dashed_polyline(
                window,
                origin,
                &view_corners,
                true,
                4.0,
                4.0,
                0.0,
                1.0,
                LineCap::Butt,
                rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.88),
            );
        }

        // IME preedit underlines
        for seg in &tp.preedit_underlines {
            let u0 = st.canvas_to_view(seg[0].0, seg[0].1, vw, vh);
            let u1 = st.canvas_to_view(seg[1].0, seg[1].1, vw, vh);
            stroke_line(
                window,
                origin,
                u0.0,
                u0.1,
                u1.0,
                u1.1,
                3.2,
                LineCap::Round,
                rgba(1.0, 1.0, 1.0, 0.86),
            );
            stroke_line(
                window,
                origin,
                u0.0,
                u0.1,
                u1.0,
                u1.1,
                2.0,
                LineCap::Round,
                rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.98),
            );
        }

        // 8+1 transform handles
        let blue = rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
        if !tp.handles.is_empty() {
            let top_mid = (
                (view_corners[0].0 + view_corners[1].0) * 0.5,
                (view_corners[0].1 + view_corners[1].1) * 0.5,
            );
            if let Some(rot_h) = tp.handles.iter().find(|h| h.kind == "rotate") {
                let rp = st.canvas_to_view(rot_h.pos.0, rot_h.pos.1, vw, vh);
                stroke_line(
                    window,
                    origin,
                    top_mid.0,
                    top_mid.1,
                    rp.0,
                    rp.1,
                    2.4,
                    LineCap::Butt,
                    rgba(1.0, 1.0, 1.0, 0.84),
                );
                stroke_line(
                    window,
                    origin,
                    top_mid.0,
                    top_mid.1,
                    rp.0,
                    rp.1,
                    1.1,
                    LineCap::Butt,
                    rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.94),
                );
            }
            for handle in &tp.handles {
                let (hx, hy) = st.canvas_to_view(handle.pos.0, handle.pos.1, vw, vh);
                if handle.kind == "rotate" {
                    fill_circle(window, origin, hx, hy, 4.5, rgba(1.0, 1.0, 1.0, 1.0));
                    stroke_circle(window, origin, hx, hy, 4.5, 1.4, blue);
                    fill_circle(window, origin, hx, hy, 1.4, blue);
                } else {
                    fill_and_stroke_square(
                        window,
                        origin,
                        hx,
                        hy,
                        3.5,
                        rgba(1.0, 1.0, 1.0, 1.0),
                        blue,
                        1.3,
                    );
                }
            }
        } else {
            for &(hx, hy) in &view_corners {
                fill_and_stroke_square(
                    window,
                    origin,
                    hx,
                    hy,
                    3.5,
                    rgba(1.0, 1.0, 1.0, 1.0),
                    blue,
                    1.3,
                );
            }
        }

        // Blinking vector caret
        if (!tp.has_selection || tp.has_preedit)
            && st.caret_visible
            && let Some([(x0, y0), (x1, y1)]) = tp.caret
        {
            let p0 = st.canvas_to_view(x0, y0, vw, vh);
            let p1 = st.canvas_to_view(x1, y1, vw, vh);
            stroke_line(
                window,
                origin,
                p0.0,
                p0.1,
                p1.0,
                p1.1,
                3.2,
                LineCap::Round,
                rgba(1.0, 1.0, 1.0, 0.90),
            );
            stroke_line(
                window,
                origin,
                p0.0,
                p0.1,
                p1.0,
                p1.1,
                1.8,
                LineCap::Round,
                rgba(24.0 / 255.0, 92.0 / 255.0, 232.0 / 255.0, 1.0),
            );
        }
    }
}

fn paint_canvas_cursor(
    kind: VectorCursorKind,
    vx: f64,
    vy: f64,
    diameter: f64,
    origin: Point<Pixels>,
    window: &mut Window,
) {
    match kind {
        VectorCursorKind::Brush => {
            let screen_diam = if diameter.is_finite() && diameter > 0.0 {
                diameter
            } else {
                1.0
            };
            let r = (screen_diam * 0.5).max(0.5);
            let outer_r = r + 1.0;
            let inner_r = (r - 1.0).max(0.0);

            stroke_circle(
                window,
                origin,
                vx,
                vy,
                outer_r,
                1.0,
                rgba(1.0, 1.0, 1.0, 0.96),
            );
            stroke_circle(window, origin, vx, vy, r, 1.0, rgba(0.0, 0.0, 0.0, 0.96));
            if inner_r > 0.5 {
                stroke_circle(
                    window,
                    origin,
                    vx,
                    vy,
                    inner_r,
                    1.0,
                    rgba(1.0, 1.0, 1.0, 0.96),
                );
            } else {
                fill_rect(
                    window,
                    origin,
                    vx - 0.5,
                    vy - 0.5,
                    1.0,
                    1.0,
                    rgba(1.0, 1.0, 1.0, 0.96),
                );
            }
        }
        VectorCursorKind::Crosshair => {
            let gap = 3.0;
            let arm = 10.0;
            for (color, w) in [
                (rgba(0.0, 0.0, 0.0, 0.78), 2.5_f32),
                (rgba(1.0, 1.0, 1.0, 0.96), 1.1_f32),
            ] {
                stroke_line(
                    window,
                    origin,
                    vx - arm,
                    vy,
                    vx - gap,
                    vy,
                    w,
                    LineCap::Butt,
                    color,
                );
                stroke_line(
                    window,
                    origin,
                    vx + gap,
                    vy,
                    vx + arm,
                    vy,
                    w,
                    LineCap::Butt,
                    color,
                );
                stroke_line(
                    window,
                    origin,
                    vx,
                    vy - arm,
                    vx,
                    vy - gap,
                    w,
                    LineCap::Butt,
                    color,
                );
                stroke_line(
                    window,
                    origin,
                    vx,
                    vy + gap,
                    vx,
                    vy + arm,
                    w,
                    LineCap::Butt,
                    color,
                );
            }
            fill_circle(window, origin, vx, vy, 1.25, rgba(1.0, 1.0, 1.0, 0.96));
        }
    }
}

// =============================================================================
// Top & Left 18px Studio Rulers + Corner Box + Cursor Indicator Lines
// =============================================================================

fn select_ruler_step(zoom: f64) -> f64 {
    const STEPS: [f64; 16] = [
        1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 400.0, 500.0, 800.0, 1000.0, 2000.0,
        4000.0, 8000.0,
    ];
    let z = zoom.max(0.05);
    for step in STEPS {
        if step * z >= 72.0 {
            return step;
        }
    }
    8000.0
}

/// 3x5 pixel glyphs for the rotated left-ruler numerals.
fn micro_glyph_3x5(ch: u8) -> [u8; 5] {
    match ch {
        b'0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        b'1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        b'2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        b'3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        b'4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        b'5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        b'6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        b'7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        b'8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        b'9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        b'-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        _ => [0; 5],
    }
}

/// 5x7 pixel glyphs for the horizontal top-ruler numerals and corner label.
fn ruler_glyph_5x7(ch: u8) -> [u8; 7] {
    match ch {
        b'0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        b'1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        b'2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        b'3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        b'4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        b'5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        b'6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        b'7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        b'8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        b'9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        b'-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        b'p' => [
            0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000,
        ],
        b'x' => [
            0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001,
        ],
        _ => [0; 7],
    }
}

fn bgra_ruler_color(rgb: [f32; 3]) -> [u8; 4] {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    [b, g, r, 255]
}

const TOP_GLYPH_CHARS: &[u8] = b"0123456789-px";
const LEFT_GLYPH_CHARS: &[u8] = b"0123456789-";
const TOP_GLYPH_W: u32 = 5;
const TOP_GLYPH_H: u32 = 7;
const LEFT_GLYPH_W: u32 = 5;
const LEFT_GLYPH_H: u32 = 3;

fn glyph_index(chars: &[u8], ch: u8) -> Option<usize> {
    chars.iter().position(|&c| c == ch)
}

fn glyph_bgra_buffer(
    width: u32,
    height: u32,
    color: [u8; 4],
    lit: impl Fn(u32, u32) -> bool,
) -> Vec<u8> {
    let mut buf = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height {
        for x in 0..width {
            if lit(x, y) {
                let idx = ((y * width + x) * 4) as usize;
                buf[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }
    buf
}

fn top_glyph_buffer(ch: u8, color: [u8; 4]) -> Vec<u8> {
    let rows = ruler_glyph_5x7(ch);
    glyph_bgra_buffer(TOP_GLYPH_W, TOP_GLYPH_H, color, |x, y| {
        rows[y as usize] & (1u8 << (4 - x as u8)) != 0
    })
}

/// Rotate a 3x5 left-ruler glyph into a 5x3 image. Columns follow the old
/// rasterizer's row-major placement (`x = row`, `y = bit`).
fn left_glyph_buffer(ch: u8, color: [u8; 4]) -> Vec<u8> {
    let rows = micro_glyph_3x5(ch);
    glyph_bgra_buffer(LEFT_GLYPH_W, LEFT_GLYPH_H, color, |x, y| {
        rows[x as usize] & (1u8 << y as u8) != 0
    })
}

/// Identifies the only property that changes the raster content of ruler glyph
/// sprites: the text color. Pan, zoom, viewport size and DPR are intentionally
/// absent because the tiny source glyphs are sampled nearest-neighbor at draw
/// time and never need re-rasterizing for geometry changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RulerGlyphCacheKey {
    text_bgra: [u8; 4],
}

impl RulerGlyphCacheKey {
    fn from_text_rgb(rgb: [f32; 3]) -> Self {
        Self {
            text_bgra: bgra_ruler_color(rgb),
        }
    }
}

/// Tiny cached text-colored glyph sprites for the rulers. Rebuilt only when
/// `key` changes; pan/zoom never touches these textures.
pub(super) struct RulerGlyphCache {
    key: RulerGlyphCacheKey,
    top: Vec<Arc<gpui::RenderImage>>,
    left: Vec<Arc<gpui::RenderImage>>,
}

impl RulerGlyphCache {
    fn new(key: RulerGlyphCacheKey) -> Self {
        let text_bgra = key.text_bgra;
        let top = TOP_GLYPH_CHARS
            .iter()
            .map(|&ch| {
                bern_gpui::bgra_render_image(
                    TOP_GLYPH_W,
                    TOP_GLYPH_H,
                    top_glyph_buffer(ch, text_bgra),
                )
                .expect("ruler glyph image is non-empty")
            })
            .collect();
        let left = LEFT_GLYPH_CHARS
            .iter()
            .map(|&ch| {
                bern_gpui::bgra_render_image(
                    LEFT_GLYPH_W,
                    LEFT_GLYPH_H,
                    left_glyph_buffer(ch, text_bgra),
                )
                .expect("ruler glyph image is non-empty")
            })
            .collect();
        Self { key, top, left }
    }

    fn images(&self) -> impl Iterator<Item = Arc<gpui::RenderImage>> + '_ {
        self.top.iter().chain(self.left.iter()).cloned()
    }
}

/// Rebuild the glyph cache only when `key` changes. Returns `true` when a new
/// cache was built and every previously cached image was passed to `drop_image`.
fn sync_ruler_glyph_cache(
    cache: &mut Option<RulerGlyphCache>,
    key: RulerGlyphCacheKey,
    mut drop_image: impl FnMut(Arc<gpui::RenderImage>),
) -> bool {
    if cache.as_ref().is_some_and(|cache| cache.key == key) {
        return false;
    }
    let old = cache.replace(RulerGlyphCache::new(key));
    if let Some(old) = old {
        for image in old.images() {
            drop_image(image);
        }
    }
    true
}

fn ensure_ruler_glyph_cache(st: &mut CanvasState, key: RulerGlyphCacheKey, window: &mut Window) {
    let _ = sync_ruler_glyph_cache(&mut st.ruler_glyphs, key, |image| {
        let _ = window.drop_image(image);
    });
}

fn hsla_ruler_color(rgb: [f32; 3]) -> Hsla {
    let bgra = bgra_ruler_color(rgb);
    rgba(
        bgra[2] as f32 / 255.0,
        bgra[1] as f32 / 255.0,
        bgra[0] as f32 / 255.0,
        1.0,
    )
}

/// Match the old CPU rasterizer's logical-to-device pixel snapping for 1px
/// ticks and borders, returning strip-local logical rectangles.
fn logical_rect_to_device(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    offset_y: f64,
) -> (f64, f64, f64, f64) {
    let x0 = (x * scale).round();
    let y0 = ((y - offset_y) * scale).round();
    let x1 = ((x + w) * scale).round();
    let y1 = ((y + h - offset_y) * scale).round();
    (
        x0 / scale,
        y0 / scale,
        (x1 - x0).max(1.0) / scale,
        (y1 - y0).max(1.0) / scale,
    )
}

fn paint_logical_rect(
    window: &mut Window,
    origin: Point<Pixels>,
    scale: f64,
    offset_y: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    color: Hsla,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x0, y0, w0, h0) = logical_rect_to_device(x, y, w, h, scale, offset_y);
    fill_rect(window, origin, x0, y0, w0, h0, color);
}

fn paint_physical_glyph(
    window: &mut Window,
    origin: Point<Pixels>,
    image: &Arc<gpui::RenderImage>,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    scale: f64,
) {
    if w_px <= 0 || h_px <= 0 {
        return;
    }
    let inv_scale = 1.0 / scale;
    let bounds = Bounds::new(
        win_pt(origin, x_px as f64 * inv_scale, y_px as f64 * inv_scale),
        size(
            px(w_px as f32 * inv_scale as f32),
            px(h_px as f32 * inv_scale as f32),
        ),
    );
    let _ = window.paint_image_nearest(
        bounds,
        bounds,
        Corners::default(),
        Arc::clone(image),
        0,
        false,
    );
}

fn paint_top_ruler_text(
    window: &mut Window,
    origin: Point<Pixels>,
    glyphs: &RulerGlyphCache,
    text: &str,
    x_px: i32,
    y_px: i32,
    font: i32,
    scale: f64,
) {
    let mut cursor_x = x_px;
    for byte in text.bytes() {
        if let Some(index) = glyph_index(TOP_GLYPH_CHARS, byte) {
            paint_physical_glyph(
                window,
                origin,
                &glyphs.top[index],
                cursor_x,
                y_px,
                5 * font,
                7 * font,
                scale,
            );
        }
        cursor_x += 6 * font;
    }
}

fn paint_left_ruler_text(
    window: &mut Window,
    origin: Point<Pixels>,
    glyphs: &RulerGlyphCache,
    text: &str,
    mut cursor_y: f64,
    scale: f64,
) {
    let x0 = (4.0 * scale).round() as i32;
    let x1 = (9.0 * scale).round() as i32;
    for byte in text.bytes() {
        if let Some(index) = glyph_index(LEFT_GLYPH_CHARS, byte) {
            let top = (cursor_y - RULER_SIZE - 2.0) * scale;
            let y0 = top.round() as i32;
            let y1 = (top + 3.0 * scale).round() as i32;
            paint_physical_glyph(
                window,
                origin,
                &glyphs.left[index],
                x0,
                y0,
                (x1 - x0).max(1),
                (y1 - y0).max(1),
                scale,
            );
        }
        cursor_y -= 4.0;
    }
}

fn ruler_glyph_scale(scale: f64) -> i32 {
    scale.floor().max(1.0) as i32
}

fn sub_ruler_tick_count(step: f64) -> usize {
    if step >= 4.0 {
        if (step as i64) % 4 == 0 { 4 } else { 5 }
    } else {
        1
    }
}

/// Tick coordinates along one ruler axis: `(canvas_coordinate, snapped_view_coordinate, subdivision_index)`.
fn ruler_axis_ticks(
    origin: f64,
    viewport_min: f64,
    viewport_max: f64,
    z: f64,
    step: f64,
    sub_count: usize,
) -> Vec<(f64, f64, usize)> {
    let min_val = (viewport_min - origin) / z;
    let max_val = (viewport_max - origin) / z;
    let sub_step = step / sub_count as f64;
    let mut val = (min_val / step).floor() * step - step;
    let end = (max_val / step).ceil() * step + step;
    let mut ticks = Vec::new();
    while val <= end {
        for s in 0..sub_count {
            let tc = val + s as f64 * sub_step;
            let coord = (origin + tc * z).round();
            if coord < viewport_min - 1.0 || coord > viewport_max + 1.0 {
                continue;
            }
            ticks.push((tc, coord, s));
        }
        val += step;
    }
    ticks
}

fn ruler_tick_label(tc: f64, mirror: bool, canvas_width: u32) -> String {
    let display_val = if mirror { canvas_width as f64 - tc } else { tc };
    format!("{}", display_val.round() as i64)
}

pub(super) fn paint_rulers(
    st: &mut CanvasState,
    bounds: Bounds<Pixels>,
    vw: f64,
    vh: f64,
    window: &mut Window,
) {
    if vw <= RULER_SIZE || vh <= RULER_SIZE {
        return;
    }
    let origin = bounds.origin;
    let paint_w = (vw - RULER_SIZE).max(1.0);
    let paint_h = (vh - RULER_SIZE).max(1.0);
    let scale = (f64::from(window.scale_factor())).max(1.0);
    let (bg_rgb, bd_rgb, mj_rgb, mn_rgb, tx_rgb) = st.ruler_colors();
    ensure_ruler_glyph_cache(st, RulerGlyphCacheKey::from_text_rgb(tx_rgb), window);
    let bg = hsla_ruler_color(bg_rgb);
    let bd = hsla_ruler_color(bd_rgb);
    let mj = hsla_ruler_color(mj_rgb);
    let mn = hsla_ruler_color(mn_rgb);

    let st = &*st;
    let glyphs = st
        .ruler_glyphs
        .as_ref()
        .expect("ruler glyph cache was ensured above");
    let z = st.zoom.max(0.05);
    let step = select_ruler_step(z);
    let sub_count = sub_ruler_tick_count(step);
    let top_glyph_s = ruler_glyph_scale(scale);

    // Top strip (including the 18x18 corner box).
    let top_bounds = Bounds::new(origin, size(px(vw as f32), px(RULER_SIZE as f32)));
    window.with_content_mask(Some(ContentMask { bounds: top_bounds }), |window| {
        fill_rect(window, origin, 0.0, 0.0, vw, RULER_SIZE, bg);
        let origin_x = RULER_SIZE + paint_w * 0.5 + st.pan_x - st.canvas_width as f64 * 0.5 * z;
        for (tc, sx, s) in ruler_axis_ticks(origin_x, RULER_SIZE, vw, z, step, sub_count) {
            let is_major = s == 0;
            let is_mid = !is_major && sub_count == 4 && s == 2;
            let tick_h = if is_major {
                7.0
            } else if is_mid {
                5.0
            } else {
                3.0
            };
            paint_logical_rect(
                window,
                origin,
                scale,
                0.0,
                sx,
                RULER_SIZE - tick_h,
                1.0,
                tick_h,
                if is_major { mj } else { mn },
            );
            if is_major {
                let label = ruler_tick_label(tc, st.mirror_preview, st.canvas_width);
                let label_px = (((origin_x + tc * z).round() + 3.0) * scale).round() as i32;
                paint_top_ruler_text(
                    window,
                    origin,
                    glyphs,
                    &label,
                    label_px,
                    top_glyph_s,
                    top_glyph_s,
                    scale,
                );
            }
        }
        paint_logical_rect(
            window,
            origin,
            scale,
            0.0,
            RULER_SIZE - 1.0,
            0.0,
            1.0,
            RULER_SIZE,
            bd,
        );
        paint_logical_rect(
            window,
            origin,
            scale,
            0.0,
            0.0,
            RULER_SIZE - 1.0,
            vw,
            1.0,
            bd,
        );
        let corner_inner = ((RULER_SIZE - 1.0) * scale).round() as i32;
        let px_w = 11 * top_glyph_s;
        let px_h = 7 * top_glyph_s;
        if px_w <= corner_inner && px_h <= corner_inner {
            let px_x = ((corner_inner - px_w) / 2).max(0);
            let px_y = ((corner_inner - px_h) / 2 - top_glyph_s).max(0);
            paint_top_ruler_text(
                window,
                origin,
                glyphs,
                "px", // bern-ignore-l10n
                px_x,
                px_y,
                top_glyph_s,
                scale,
            );
        }
    });

    // Left strip (below the corner box).
    let left_origin = win_pt(origin, 0.0, RULER_SIZE);
    let left_bounds = Bounds::new(left_origin, size(px(RULER_SIZE as f32), px(paint_h as f32)));
    window.with_content_mask(
        Some(ContentMask {
            bounds: left_bounds,
        }),
        |window| {
            fill_rect(window, left_origin, 0.0, 0.0, RULER_SIZE, paint_h, bg);
            let origin_y =
                RULER_SIZE + paint_h * 0.5 + st.pan_y - st.canvas_height as f64 * 0.5 * z;
            for (tc, sy, s) in ruler_axis_ticks(origin_y, RULER_SIZE, vh, z, step, sub_count) {
                let is_major = s == 0;
                let is_mid = !is_major && sub_count == 4 && s == 2;
                let tick_w = if is_major {
                    7.0
                } else if is_mid {
                    5.0
                } else {
                    3.0
                };
                paint_logical_rect(
                    window,
                    left_origin,
                    scale,
                    RULER_SIZE,
                    RULER_SIZE - tick_w,
                    sy,
                    tick_w,
                    1.0,
                    if is_major { mj } else { mn },
                );
                if is_major {
                    let label = ruler_tick_label(tc, false, 0);
                    paint_left_ruler_text(window, left_origin, glyphs, &label, sy - 4.0, scale);
                }
            }
            paint_logical_rect(
                window,
                left_origin,
                scale,
                RULER_SIZE,
                RULER_SIZE - 1.0,
                RULER_SIZE,
                1.0,
                paint_h,
                bd,
            );
        },
    );

    let indicator_c = if st.is_dark {
        rgba(1.0, 1.0, 1.0, 0.94)
    } else {
        rgba(17.0 / 255.0, 17.0 / 255.0, 21.0 / 255.0, 0.92)
    };
    if let Some((hx, hy)) = st.ruler_indicator_view_pos(vw, vh) {
        if hx >= RULER_SIZE && hx <= vw {
            let ix = hx.round().clamp(RULER_SIZE, (vw - 1.0).max(RULER_SIZE));
            fill_rect(window, origin, ix, 0.0, 1.0, RULER_SIZE, indicator_c);
        }
        if hy >= RULER_SIZE && hy <= vh {
            let iy = hy.round().clamp(RULER_SIZE, (vh - 1.0).max(RULER_SIZE));
            fill_rect(window, origin, 0.0, iy, RULER_SIZE, 1.0, indicator_c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruler_glyph_images_are_transparent_outside_ink() {
        let color = [10u8, 20, 30, 255];
        let pixel = |buf: &[u8], width: u32, x: u32, y: u32| -> [u8; 4] {
            let idx = ((y * width + x) * 4) as usize;
            buf[idx..idx + 4].try_into().expect("4-byte pixel")
        };

        let top = top_glyph_buffer(b'1', color);
        assert_eq!(top.len(), (TOP_GLYPH_W * TOP_GLYPH_H * 4) as usize);
        let top_rows = ruler_glyph_5x7(b'1');
        for y in 0..TOP_GLYPH_H {
            for x in 0..TOP_GLYPH_W {
                let lit = top_rows[y as usize] & (1u8 << (4 - x as u8)) != 0;
                let expected = if lit { color } else { [0, 0, 0, 0] };
                assert_eq!(pixel(&top, TOP_GLYPH_W, x, y), expected);
            }
        }

        let left = left_glyph_buffer(b'1', color);
        assert_eq!(left.len(), (LEFT_GLYPH_W * LEFT_GLYPH_H * 4) as usize);
        let left_rows = micro_glyph_3x5(b'1');
        for y in 0..LEFT_GLYPH_H {
            for x in 0..LEFT_GLYPH_W {
                let lit = left_rows[x as usize] & (1u8 << y as u8) != 0;
                let expected = if lit { color } else { [0, 0, 0, 0] };
                assert_eq!(pixel(&left, LEFT_GLYPH_W, x, y), expected);
            }
        }
    }

    #[test]
    fn ruler_glyph_cache_contains_every_supported_character() {
        let cache = RulerGlyphCache::new(RulerGlyphCacheKey {
            text_bgra: [1, 2, 3, 255],
        });
        assert_eq!(cache.top.len(), TOP_GLYPH_CHARS.len());
        assert_eq!(cache.left.len(), LEFT_GLYPH_CHARS.len());
        assert_eq!(
            cache.images().count(),
            TOP_GLYPH_CHARS.len() + LEFT_GLYPH_CHARS.len()
        );
        for ch in b"0123456789-px" {
            assert!(glyph_index(TOP_GLYPH_CHARS, *ch).is_some());
        }
        for ch in b"0123456789-" {
            assert!(glyph_index(LEFT_GLYPH_CHARS, *ch).is_some());
        }
        assert!(glyph_index(LEFT_GLYPH_CHARS, b'p').is_none());
    }

    #[test]
    fn ruler_glyph_cache_reuses_images_for_same_color_and_ignores_view_geometry() {
        let mut st = CanvasState::new();
        let key = RulerGlyphCacheKey::from_text_rgb(st.ruler_colors().4);
        let mut cache = None;
        let mut drops = 0usize;
        assert!(sync_ruler_glyph_cache(&mut cache, key, |_| drops += 1));
        assert_eq!(drops, 0);
        let initial_top = Arc::clone(&cache.as_ref().expect("cache built").top[0]);
        let initial_left = Arc::clone(&cache.as_ref().expect("cache built").left[0]);

        // Same color: no rebuild, no dropped sprites, identical GPU images.
        assert!(!sync_ruler_glyph_cache(&mut cache, key, |_| drops += 1));
        assert_eq!(drops, 0);
        let cached = cache.as_ref().expect("cache retained");
        assert!(Arc::ptr_eq(&initial_top, &cached.top[0]));
        assert!(Arc::ptr_eq(&initial_left, &cached.left[0]));

        // Pan, zoom and canvas dimensions do not participate in the glyph key.
        st.zoom = 7.5;
        st.pan_x = -320.0;
        st.pan_y = 840.0;
        st.canvas_width = 4096;
        st.canvas_height = 2048;
        let after_view_change = RulerGlyphCacheKey::from_text_rgb(st.ruler_colors().4);
        assert_eq!(after_view_change, key);
        assert!(!sync_ruler_glyph_cache(
            &mut cache,
            after_view_change,
            |_| { drops += 1 }
        ));
        assert_eq!(drops, 0);
        let cached = cache.as_ref().expect("cache retained");
        assert!(Arc::ptr_eq(&initial_top, &cached.top[0]));
        assert!(Arc::ptr_eq(&initial_left, &cached.left[0]));
    }

    #[test]
    fn ruler_glyph_cache_rebuilds_and_drops_all_old_images_when_color_changes() {
        let key_a = RulerGlyphCacheKey::from_text_rgb([0.2, 0.3, 0.4]);
        let key_b = RulerGlyphCacheKey::from_text_rgb([0.9, 0.8, 0.7]);
        assert_ne!(key_a, key_b);

        let mut cache = None;
        assert!(sync_ruler_glyph_cache(&mut cache, key_a, |_| {}));
        let expected_images = cache.as_ref().expect("initial cache").images().count();
        assert_eq!(
            expected_images,
            TOP_GLYPH_CHARS.len() + LEFT_GLYPH_CHARS.len()
        );
        let old_top = Arc::clone(&cache.as_ref().expect("initial cache").top[0]);
        let old_left = Arc::clone(&cache.as_ref().expect("initial cache").left[0]);

        let mut dropped = 0usize;
        assert!(sync_ruler_glyph_cache(&mut cache, key_b, |_| {
            dropped += 1
        }));
        assert_eq!(dropped, expected_images);
        let rebuilt = cache.as_ref().expect("rebuilt cache");
        assert_eq!(rebuilt.key, key_b);
        assert!(!Arc::ptr_eq(&old_top, &rebuilt.top[0]));
        assert!(!Arc::ptr_eq(&old_left, &rebuilt.left[0]));

        // Repeating the new color again is a no-op.
        assert!(!sync_ruler_glyph_cache(&mut cache, key_b, |_| {
            dropped += 1
        }));
        assert_eq!(dropped, expected_images);
    }

    #[test]
    fn ruler_axis_ticks_follow_zoom_pan_and_subdivisions() {
        assert_eq!(sub_ruler_tick_count(2.0), 1);
        assert_eq!(sub_ruler_tick_count(4.0), 4);
        assert_eq!(sub_ruler_tick_count(25.0), 5);

        let ticks = ruler_axis_ticks(100.0, RULER_SIZE, 300.0, 1.0, 40.0, 4);
        assert_eq!(ticks.len(), 29);
        assert_eq!(ticks.first().copied(), Some((-80.0, 20.0, 0)));
        assert_eq!(ticks.last().copied(), Some((200.0, 300.0, 0)));
        let majors: Vec<_> = ticks.iter().filter(|tick| tick.2 == 0).collect();
        assert_eq!(majors.len(), 8);
        for major in majors {
            assert!((100.0 + major.0).fract().abs() < 1e-9);
        }
        assert_eq!(
            ruler_axis_ticks(100.0, RULER_SIZE, 300.0, 1.0, 40.0, 5).len(),
            36
        );
    }

    #[test]
    fn ruler_tick_labels_mirror_with_canvas_width() {
        assert_eq!(ruler_tick_label(120.0, false, 1000), "120");
        assert_eq!(ruler_tick_label(120.0, true, 1000), "880");
        assert_eq!(ruler_tick_label(120.4, true, 1000), "880");
        assert_eq!(ruler_tick_label(-7.0, false, 1000), "-7");
    }

    #[test]
    fn logical_ruler_rects_snap_to_device_pixels() {
        let (x, y, w, h) = logical_rect_to_device(3.0, 20.0, 1.0, 1.0, 2.0, 18.0);
        assert_eq!((x, y, w, h), (3.0, 2.0, 1.0, 1.0));

        let (x, y, w, h) = logical_rect_to_device(1.0, 1.0, 0.25, 0.25, 1.25, 0.0);
        for (actual, expected) in [(x, 0.8), (y, 0.8), (w, 0.8), (h, 0.8)] {
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }

        // Degenerate logical spans still produce a one-device-pixel stroke.
        let (_, _, w, h) = logical_rect_to_device(0.0, 0.0, 0.0, 0.0, 1.5, 0.0);
        assert!((w - 1.0 / 1.5).abs() < 1e-9);
        assert!((h - 1.0 / 1.5).abs() < 1e-9);
    }

    #[test]
    fn ruler_glyph_scale_keeps_corner_label_inside_box_at_fractional_hidpi() {
        assert_eq!(ruler_glyph_scale(1.0), 1);
        assert_eq!(ruler_glyph_scale(1.5), 1);
        assert_eq!(ruler_glyph_scale(1.99), 1);
        assert_eq!(ruler_glyph_scale(2.0), 2);

        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let s = ruler_glyph_scale(scale);
            let corner_inner = ((RULER_SIZE - 1.0) * scale).round() as i32;
            let px_w = 11 * s;
            let px_h = 7 * s;
            assert!(px_w <= corner_inner, "px width overflow at scale {scale}");
            assert!(px_h <= corner_inner, "px height overflow at scale {scale}");
        }
    }
}
