use super::{CanvasState, RULER_SIZE, ResolvedCursor, VectorCursorKind};
use bern_gpui::gpui::{
    Bounds, ContentMask, FillOptions, FillRule, Hsla, LineCap, LineJoin, PathBuilder, PathStyle,
    Pixels, Point, Rgba, StrokeOptions, Window, fill, point, px, size,
};

#[path = "vector_overlay/layers.rs"]
mod layers;
#[path = "vector_overlay/pen_text.rs"]
mod pen_text;
#[path = "vector_overlay/rulers.rs"]
mod rulers;

pub(super) use rulers::{RulerGlyphCache, RulerGlyphCacheKey, paint_rulers};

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
                layers::paint_overlay_layers(st, ov, origin, vw, vh, window);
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

