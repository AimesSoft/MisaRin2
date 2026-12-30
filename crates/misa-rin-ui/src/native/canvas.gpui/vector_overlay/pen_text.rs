use super::super::CanvasState;
use super::super::overlay_model::OverlayData;
use super::{
    fill_and_stroke_square, fill_circle, fill_polygon, fill_rect, rgba, stroke_circle,
    stroke_dashed_polyline, stroke_line, stroke_polyline,
};
use bern_gpui::gpui::{LineCap, LineJoin, Pixels, Point, Window};

pub(super) fn paint_pen_and_text_overlays(
    st: &CanvasState,
    ov: &OverlayData,
    origin: Point<Pixels>,
    vw: f64,
    vh: f64,
    z: f64,
    window: &mut Window,
) {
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
