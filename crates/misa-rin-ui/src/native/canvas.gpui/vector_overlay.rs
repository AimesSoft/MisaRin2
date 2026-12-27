use super::overlay_model::OverlayData;
use super::{CanvasChrome, CanvasState, RULER_SIZE, ResolvedCursor, VectorCursorKind};
use bern_gpui::gpui::{
    self, Bounds, ContentMask, Corners, FillOptions, FillRule, Hsla, LineCap, LineJoin,
    PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions, Window, fill, point, px, size,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

    // 4. Live selection preview (rectangle / ellipse / polygon rubber-band)
    if let Some(ref sp) = ov.selection_preview {
        let mut canvas_pts = sp.points.clone();
        if canvas_pts.len() < 2 {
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
            if view_pts.len() >= 3 {
                fill_polygon(
                    window,
                    origin,
                    &view_pts,
                    rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 85.0 / 255.0),
                );
            }
            stroke_polyline(
                window,
                origin,
                &view_pts,
                sp.closed,
                1.4,
                LineCap::Butt,
                LineJoin::Miter,
                rgba(1.0, 1.0, 1.0, 0.92),
            );
            stroke_dashed_polyline(
                window,
                origin,
                &view_pts,
                sp.closed,
                5.0,
                5.0,
                st.marching_phase,
                1.4,
                LineCap::Butt,
                rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 0.98),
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

/// Maximum pixel dimension along either axis for cached ruler strip bitmaps.
const MAX_RULER_DIM: u32 = 4096;

/// Compute bounded pixel dimensions and effective render scale for a ruler strip.
fn ruler_strip_layout(logical_w: f64, logical_h: f64, scale: f64) -> (u32, u32, f64) {
    let max_dim = MAX_RULER_DIM as f64;
    let raw_w = (logical_w * scale).max(1.0);
    let raw_h = (logical_h * scale).max(1.0);
    let max_axis = raw_w.max(raw_h);
    let eff_scale = if max_axis > max_dim {
        scale * (max_dim / max_axis)
    } else {
        scale
    };
    let w = (logical_w * eff_scale).round().clamp(1.0, max_dim) as u32;
    let h = (logical_h * eff_scale).round().clamp(1.0, max_dim) as u32;
    (w, h, eff_scale)
}

fn ruler_glyph_scale(scale: f64) -> i32 {
    scale.floor().max(1.0) as i32
}

struct RasterRgb {
    width: u32,
    height: u32,
    buf: Vec<u8>,
}

impl RasterRgb {
    fn new(width: u32, height: u32, bg: [u8; 4]) -> Self {
        let mut buf = vec![0u8; width as usize * height as usize * 4];
        for px in buf.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
        Self { width, height, buf }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.clamp(0, self.width as i32);
        let y0 = y.clamp(0, self.height as i32);
        let x1 = (x + w).clamp(0, self.width as i32);
        let y1 = (y + h).clamp(0, self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let row_bytes = self.width as usize * 4;
        for row in y0 as usize..y1 as usize {
            let start = row * row_bytes + x0 as usize * 4;
            let end = row * row_bytes + x1 as usize * 4;
            for px in self.buf[start..end].chunks_exact_mut(4) {
                px.copy_from_slice(&color);
            }
        }
    }

    fn fill_logical(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: [u8; 4],
        scale: f64,
        offset_y: f64,
    ) {
        let x0 = (x * scale).round() as i32;
        let y0 = ((y - offset_y) * scale).round() as i32;
        let x1 = ((x + w) * scale).round() as i32;
        let y1 = ((y + h - offset_y) * scale).round() as i32;
        self.fill_rect(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1), color);
    }

    fn draw_text(&mut self, x: i32, y: i32, text: &str, color: [u8; 4], scale: f64) {
        let s = ruler_glyph_scale(scale);
        let mut cursor_x = x;
        for byte in text.bytes() {
            let rows = ruler_glyph_5x7(byte);
            for (ry, bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if bits & (1 << (4 - rx)) != 0 {
                        self.fill_rect(cursor_x + rx * s, y + ry as i32 * s, s, s, color);
                    }
                }
            }
            cursor_x += 6 * s;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RulerCacheKey {
    top_w: u32,
    top_h: u32,
    left_w: u32,
    left_h: u32,
    scale_bits: u64,
    vw_bits: u64,
    vh_bits: u64,
    zoom_bits: u64,
    pan_x_bits: u64,
    pan_y_bits: u64,
    canvas_w: u32,
    canvas_h: u32,
    chrome: CanvasChrome,
    is_dark: bool,
    mirror_preview: bool,
}

impl RulerCacheKey {
    fn same_static(&self, other: &Self) -> bool {
        self.top_w == other.top_w
            && self.top_h == other.top_h
            && self.left_w == other.left_w
            && self.left_h == other.left_h
            && self.scale_bits == other.scale_bits
            && self.vw_bits == other.vw_bits
            && self.vh_bits == other.vh_bits
            && self.canvas_w == other.canvas_w
            && self.canvas_h == other.canvas_h
            && self.chrome == other.chrome
            && self.is_dark == other.is_dark
            && self.mirror_preview == other.mirror_preview
    }
}

/// During continuous zoom/pan the ruler strips are rebuilt at most this often;
/// intermediate frames keep the previous strip and request another frame so
/// the final ruler catches up promptly after the gesture ends.
const RULER_REBUILD_MIN_INTERVAL: Duration = Duration::from_millis(50);

fn build_ruler_images(
    st: &CanvasState,
    vw: f64,
    vh: f64,
    scale: f64,
) -> (Arc<gpui::RenderImage>, Arc<gpui::RenderImage>) {
    let paint_w = (vw - RULER_SIZE).max(1.0);
    let paint_h = (vh - RULER_SIZE).max(1.0);
    let z = st.zoom.max(0.05);
    let (top_w, top_h, top_scale) = ruler_strip_layout(vw, RULER_SIZE, scale);
    let (left_w, left_h, left_scale) = ruler_strip_layout(RULER_SIZE, paint_h, scale);
    let (bg, bd, mj, mn, tx) = st.ruler_colors();
    let bg = bgra_ruler_color(bg);
    let bd = bgra_ruler_color(bd);
    let mj = bgra_ruler_color(mj);
    let mn = bgra_ruler_color(mn);
    let tx = bgra_ruler_color(tx);

    let step = select_ruler_step(z);
    let sub_count: usize = if step >= 4.0 {
        if (step as i64) % 4 == 0 { 4 } else { 5 }
    } else {
        1
    };
    let sub_step = step / sub_count as f64;

    // Top strip (including the 18x18 corner box).
    let mut top = RasterRgb::new(top_w, top_h, bg);
    let top_glyph_s = ruler_glyph_scale(top_scale);
    top.fill_logical(RULER_SIZE, 0.0, paint_w, RULER_SIZE, bg, top_scale, 0.0);
    let origin_x = RULER_SIZE + paint_w * 0.5 + st.pan_x - st.canvas_width as f64 * 0.5 * z;
    let min_cx = (RULER_SIZE - origin_x) / z;
    let max_cx = (vw - origin_x) / z;
    let mut cx_val = (min_cx / step).floor() * step - step;
    let end_cx = (max_cx / step).ceil() * step + step;
    while cx_val <= end_cx {
        for s in 0..sub_count {
            let tc = cx_val + s as f64 * sub_step;
            let sx = (origin_x + tc * z).round();
            if sx < RULER_SIZE - 1.0 || sx > vw + 1.0 {
                continue;
            }
            let is_major = s == 0;
            let is_mid = !is_major && sub_count == 4 && s == 2;
            let tick_h = if is_major {
                7.0
            } else if is_mid {
                5.0
            } else {
                3.0
            };
            top.fill_logical(
                sx,
                RULER_SIZE - tick_h,
                1.0,
                tick_h,
                if is_major { mj } else { mn },
                top_scale,
                0.0,
            );
            if is_major {
                let display_val = if st.mirror_preview {
                    st.canvas_width as f64 - tc
                } else {
                    tc
                };
                let label = format!("{}", display_val.round() as i64);
                let label_px = (((origin_x + tc * z).round() + 3.0) * top_scale).round() as i32;
                top.draw_text(label_px, top_glyph_s, &label, tx, top_scale);
            }
        }
        cx_val += step;
    }
    top.fill_logical(RULER_SIZE - 1.0, 0.0, 1.0, RULER_SIZE, bd, top_scale, 0.0);
    top.fill_logical(0.0, RULER_SIZE - 1.0, vw, 1.0, bd, top_scale, 0.0);
    let corner_inner = ((RULER_SIZE - 1.0) * top_scale).round() as i32;
    let px_w = 11 * top_glyph_s;
    let px_h = 7 * top_glyph_s;
    if px_w <= corner_inner && px_h <= corner_inner {
        let px_x = ((corner_inner - px_w) / 2).max(0);
        let px_y = ((corner_inner - px_h) / 2 - top_glyph_s).max(0);
        top.draw_text(
            px_x, px_y, "px", // bern-ignore-l10n
            tx, top_scale,
        );
    }

    // Left strip (below the corner box).
    let mut left = RasterRgb::new(left_w, left_h, bg);
    let origin_y = RULER_SIZE + paint_h * 0.5 + st.pan_y - st.canvas_height as f64 * 0.5 * z;
    let min_cy = (RULER_SIZE - origin_y) / z;
    let max_cy = (vh - origin_y) / z;
    let mut cy_val = (min_cy / step).floor() * step - step;
    let end_cy = (max_cy / step).ceil() * step + step;
    while cy_val <= end_cy {
        for s in 0..sub_count {
            let tc = cy_val + s as f64 * sub_step;
            let sy = (origin_y + tc * z).round();
            if sy < RULER_SIZE - 1.0 || sy > vh + 1.0 {
                continue;
            }
            let is_major = s == 0;
            let is_mid = !is_major && sub_count == 4 && s == 2;
            let tick_w = if is_major {
                7.0
            } else if is_mid {
                5.0
            } else {
                3.0
            };
            left.fill_logical(
                RULER_SIZE - tick_w,
                sy,
                tick_w,
                1.0,
                if is_major { mj } else { mn },
                left_scale,
                RULER_SIZE,
            );
            if is_major {
                let label = format!("{}", tc.round() as i64);
                let mut cursor_y = sy - 4.0;
                for byte in label.bytes() {
                    let rows = micro_glyph_3x5(byte);
                    for (ry, bits) in rows.iter().enumerate() {
                        for rx in 0..3 {
                            if bits & (1 << (2 - rx)) != 0 {
                                left.fill_logical(
                                    4.0 + ry as f64,
                                    cursor_y - rx as f64,
                                    1.0,
                                    1.0,
                                    tx,
                                    left_scale,
                                    RULER_SIZE,
                                );
                            }
                        }
                    }
                    cursor_y -= 4.0;
                }
            }
        }
        cy_val += step;
    }
    left.fill_logical(
        RULER_SIZE - 1.0,
        RULER_SIZE,
        1.0,
        paint_h,
        bd,
        left_scale,
        RULER_SIZE,
    );

    let top_image =
        bern_gpui::bgra_render_image(top_w, top_h, top.buf).expect("top ruler strip is non-empty");
    let left_image = bern_gpui::bgra_render_image(left_w, left_h, left.buf)
        .expect("left ruler strip is non-empty");
    (top_image, left_image)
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
    let paint_h = (vh - RULER_SIZE).max(1.0);
    let scale = (f64::from(window.scale_factor())).max(1.0);
    let (top_w, top_h, _) = ruler_strip_layout(vw, RULER_SIZE, scale);
    let (left_w, left_h, _) = ruler_strip_layout(RULER_SIZE, paint_h, scale);
    let key = RulerCacheKey {
        top_w,
        top_h,
        left_w,
        left_h,
        scale_bits: scale.to_bits(),
        vw_bits: vw.to_bits(),
        vh_bits: vh.to_bits(),
        zoom_bits: st.zoom.to_bits(),
        pan_x_bits: st.pan_x.to_bits(),
        pan_y_bits: st.pan_y.to_bits(),
        canvas_w: st.canvas_width,
        canvas_h: st.canvas_height,
        chrome: st.chrome,
        is_dark: st.is_dark,
        mirror_preview: st.mirror_preview,
    };
    let images_missing = st.ruler_top_image.is_none() || st.ruler_left_image.is_none();
    if st.ruler_cache_key != Some(key) || images_missing {
        let static_changed = match st.ruler_cache_key {
            Some(prev) => !prev.same_static(&key),
            None => true,
        };
        let now = Instant::now();
        let throttled = !images_missing
            && !static_changed
            && st
                .ruler_last_build
                .is_some_and(|last| now.duration_since(last) < RULER_REBUILD_MIN_INTERVAL);
        if throttled {
            st.request_tracked_animation_frame(window);
        } else {
            let (top_image, left_image) = build_ruler_images(st, vw, vh, scale);
            if let Some(old) = st.ruler_top_image.replace(top_image) {
                let _ = window.drop_image(old);
            }
            if let Some(old) = st.ruler_left_image.replace(left_image) {
                let _ = window.drop_image(old);
            }
            st.ruler_cache_key = Some(key);
            st.ruler_last_build = Some(now);
        }
    }

    let top_bounds = Bounds::new(origin, size(px(vw as f32), px(RULER_SIZE as f32)));
    if let Some(image) = st.ruler_top_image.as_ref().map(Arc::clone) {
        let _ = window.paint_image(top_bounds, top_bounds, Corners::default(), image, 0, false);
    }
    let left_bounds = Bounds::new(
        win_pt(origin, 0.0, RULER_SIZE),
        size(px(RULER_SIZE as f32), px(paint_h as f32)),
    );
    if let Some(image) = st.ruler_left_image.as_ref().map(Arc::clone) {
        let _ = window.paint_image(
            left_bounds,
            left_bounds,
            Corners::default(),
            image,
            0,
            false,
        );
    }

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
    fn ruler_strip_layout_caps_dimensions_and_scales_proportionally() {
        let (w, h, s) = ruler_strip_layout(1200.0, RULER_SIZE, 2.0);
        assert_eq!((w, h), (2400, 36));
        assert!((s - 2.0).abs() < 1e-9);

        let (cw, ch, cs) = ruler_strip_layout(3000.0, RULER_SIZE, 2.0);
        assert_eq!(cw, MAX_RULER_DIM);
        assert!(ch <= MAX_RULER_DIM && ch >= 1);
        assert!((cs - (2.0 * MAX_RULER_DIM as f64 / 6000.0)).abs() < 1e-9);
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
