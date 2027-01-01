use super::super::CanvasState;
use super::super::overlay_model::OverlayData;
use super::{
    fill_and_stroke_square, fill_circle, fill_polygon, fill_rect, rgba, stroke_circle,
    stroke_dashed_polyline, stroke_line, stroke_polyline, win_pt,
};
use bern_gpui::gpui::{
    FillOptions, FillRule, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, Window,
};

pub(super) fn paint_overlay_layers(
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
                let fill_col = if sp.subtract {
                    rgba(235.0 / 255.0, 68.0 / 255.0, 90.0 / 255.0, 72.0 / 255.0)
                } else {
                    rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 85.0 / 255.0)
                };
                fill_polygon(window, origin, &view_pts, fill_col);
            }
            let is_lasso = sp.shape == "lasso" || !sp.fill;
            let (stroke_w, dash_len, base_col, dash_col) = if sp.subtract {
                (
                    1.35,
                    6.0,
                    rgba(1.0, 1.0, 1.0, 0.95),
                    rgba(235.0 / 255.0, 68.0 / 255.0, 90.0 / 255.0, 0.98),
                )
            } else if is_lasso {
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

    for &[x0, y0, x1, y1, width, alpha] in &ov.crop {
        let (a, b) = st.canvas_to_view(x0, y0, vw, vh);
        let (c, d) = st.canvas_to_view(x1, y1, vw, vh);
        let v = if alpha < 0.0 { 0.0 } else { 1.0 };
        let color = rgba(v, v, v, alpha.abs() as f32);
        if width == 0.0 {
            fill_rect(window, origin, a, b, c - a, d - b, color);
        } else {
            stroke_line(
                window,
                origin,
                a,
                b,
                c,
                d,
                width as f32,
                LineCap::Butt,
                color,
            );
        }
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

    // 9. Bucket Plaid interactive drag preview guide (Plan B)
    if let Some(ref bp) = ov.bucket_plaid_drag_preview {
        let (ox, oy) = st.canvas_to_view(bp.origin.0, bp.origin.1, vw, vh);
        let (cx, cy) = st.canvas_to_view(bp.current.0, bp.current.1, vw, vh);
        let dark_halo = rgba(0.04, 0.04, 0.06, 0.78);
        let accent = rgba(0.24, 0.68, 1.0, 0.96);
        let crisp_white = rgba(1.0, 1.0, 1.0, 0.96);

        if bp.dragged {
            // Single-cycle tile period reference axes along `angle_deg` and `angle_deg + 90°`.
            let rad = bp.angle_deg.to_radians();
            let (ux, uy) = (rad.cos(), rad.sin());
            let (vx, vy) = (-uy, ux);
            let tile = bp.tile_size.max(4.0);
            let (u_end_x, u_end_y) =
                st.canvas_to_view(bp.origin.0 + ux * tile, bp.origin.1 + uy * tile, vw, vh);
            let (v_end_x, v_end_y) =
                st.canvas_to_view(bp.origin.0 + vx * tile, bp.origin.1 + vy * tile, vw, vh);
            let (uv_end_x, uv_end_y) = st.canvas_to_view(
                bp.origin.0 + (ux + vx) * tile,
                bp.origin.1 + (uy + vy) * tile,
                vw,
                vh,
            );

            // Subtle dashed opposite edges to frame one exact repeat cell.
            let cell_far = [(u_end_x, u_end_y), (uv_end_x, uv_end_y), (v_end_x, v_end_y)];
            stroke_dashed_polyline(
                window,
                origin,
                &cell_far,
                false,
                4.0,
                4.0,
                0.0,
                2.0,
                LineCap::Butt,
                rgba(0.04, 0.04, 0.06, 0.42),
            );
            stroke_dashed_polyline(
                window,
                origin,
                &cell_far,
                false,
                4.0,
                4.0,
                0.0,
                1.0,
                LineCap::Butt,
                rgba(1.0, 1.0, 1.0, 0.62),
            );

            // Primary warp/weft unit period bars from origin.
            for (ex, ey) in [(u_end_x, u_end_y), (v_end_x, v_end_y)] {
                stroke_line(
                    window,
                    origin,
                    ox,
                    oy,
                    ex,
                    ey,
                    2.6,
                    LineCap::Round,
                    rgba(0.04, 0.04, 0.06, 0.62),
                );
                stroke_line(
                    window,
                    origin,
                    ox,
                    oy,
                    ex,
                    ey,
                    1.3,
                    LineCap::Round,
                    rgba(1.0, 1.0, 1.0, 0.88),
                );
            }

            // Direction guide line from origin to current cursor.
            stroke_line(
                window,
                origin,
                ox,
                oy,
                cx,
                cy,
                3.0,
                LineCap::Round,
                rgba(0.04, 0.04, 0.06, 0.68),
            );
            stroke_line(
                window,
                origin,
                ox,
                oy,
                cx,
                cy,
                1.6,
                LineCap::Round,
                accent,
            );

            // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
            if bp.scale_unlocked {
                stroke_circle(window, origin, cx, cy, 6.2, 2.0, dark_halo);
                fill_circle(window, origin, cx, cy, 5.0, accent);
                stroke_circle(window, origin, cx, cy, 5.0, 1.4, crisp_white);
            } else {
                stroke_circle(window, origin, cx, cy, 5.2, 2.6, dark_halo);
                stroke_circle(window, origin, cx, cy, 5.2, 1.5, crisp_white);
            }
        }

        // Origin dual-contrast anchor ring (visible on both dark and light artwork).
        stroke_circle(window, origin, ox, oy, 6.0, 2.8, dark_halo);
        stroke_circle(window, origin, ox, oy, 6.0, 1.5, crisp_white);
        fill_circle(window, origin, ox, oy, 2.0, accent);
    }

    super::pen_text::paint_pen_and_text_overlays(st, ov, origin, vw, vh, z, window);
}
