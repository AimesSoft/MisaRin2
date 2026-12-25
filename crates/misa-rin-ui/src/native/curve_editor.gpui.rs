// Co-located GPUI native interactive Natural Cubic Spline Brush Curve Editor (`id: curve_editor`).
// Calls `misa_rin_core::native_bridge::set_brush_curve` directly in-process and triggers
// `actions.curve_committed`.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, BorderStyle, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Edges,
    HitboxBehavior, Hsla, IntoElement, LineCap, LineJoin, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, PathStyle, Rgba, SharedString,
    StrokeOptions, Styled, TextAlign, TextRun, Window, canvas, div, fill, font, linear_color_stop,
    linear_gradient, outline, point, px, quad, size,
};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const PLOT_PAD: f64 = 12.0;
const HIT_RADIUS: f64 = 11.0;
const MIN_POINTS: usize = 2;
const MAX_POINTS: usize = 16;
const MIN_X_GAP: f64 = 0.008;
const ENDPOINT_SNAP_EPS: f64 = 0.015;
const THROTTLE_DURATION: Duration = Duration::from_millis(33);
const DOUBLE_CLICK_DURATION: Duration = Duration::from_millis(320);
const DOUBLE_CLICK_MAX_DIST: f64 = 12.0;

#[cfg(target_os = "macos")]
const MONOSPACE_FONT: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONOSPACE_FONT: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONOSPACE_FONT: &str = "monospace";

#[derive(Clone, Copy, Debug, PartialEq)]
struct CurveControlPoint {
    x: f64,
    y: f64,
    corner: bool,
}

fn clamp01(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn rgba_f(r: f32, g: f32, b: f32, a: f32) -> Rgba {
    Rgba { r, g, b, a }
}

fn default_points() -> Vec<CurveControlPoint> {
    vec![
        CurveControlPoint {
            x: 0.0,
            y: 0.0,
            corner: false,
        },
        CurveControlPoint {
            x: 1.0,
            y: 1.0,
            corner: false,
        },
    ]
}

fn parse_curve(raw: &str) -> Vec<CurveControlPoint> {
    let mut pts = Vec::new();
    for piece in raw.split(';') {
        let mut token = piece.trim();
        if token.is_empty() {
            continue;
        }
        let mut corner = false;
        if let Some(stripped) = token.strip_suffix('@') {
            corner = true;
            token = stripped.trim();
        }
        let Some((xs, ys)) = token.split_once(',') else {
            continue;
        };
        let Ok(x) = xs.trim().parse::<f64>() else {
            continue;
        };
        let Ok(y) = ys.trim().parse::<f64>() else {
            continue;
        };
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        pts.push(CurveControlPoint {
            x: clamp01(x),
            y: clamp01(y),
            corner,
        });
    }

    if pts.len() < MIN_POINTS {
        return default_points();
    }

    pts.sort_by(|a, b| a.x.total_cmp(&b.x));
    if pts.len() > MAX_POINTS {
        let last = pts[pts.len() - 1];
        pts.truncate(MAX_POINTS - 1);
        pts.push(last);
    }
    for i in 1..pts.len() {
        if pts[i].x <= pts[i - 1].x + 1e-5 {
            pts[i].x = (pts[i - 1].x + 1e-4).min(1.0);
        }
    }
    pts
}

fn serialize_curve(points: &[CurveControlPoint]) -> String {
    let mut sorted = if points.len() >= MIN_POINTS {
        points.to_vec()
    } else {
        default_points()
    };
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x));

    let mut out = String::with_capacity(sorted.len() * 14);
    for p in &sorted {
        use std::fmt::Write;
        let _ = write!(
            out,
            "{:.3},{:.3}{};",
            clamp01(p.x),
            clamp01(p.y),
            if p.corner { "@" } else { "" }
        );
    }
    out
}

fn second_derivatives(seg: &[CurveControlPoint]) -> Vec<f64> {
    let m = seg.len();
    let mut m_vals = vec![0.0; m];
    if m <= 2 {
        return m_vals;
    }

    let mut h = vec![0.0; m - 1];
    for i in 0..(m - 1) {
        h[i] = (seg[i + 1].x - seg[i].x).max(1e-6);
    }

    let k = m - 2;
    let mut lower = vec![0.0; k];
    let mut diag = vec![0.0; k];
    let mut upper = vec![0.0; k];
    let mut rhs = vec![0.0; k];

    for i in 0..k {
        let idx = i + 1;
        let h_prev = h[idx - 1];
        let h_next = h[idx];
        lower[i] = h_prev;
        diag[i] = 2.0 * (h_prev + h_next);
        upper[i] = h_next;
        let slope_next = (seg[idx + 1].y - seg[idx].y) / h_next;
        let slope_prev = (seg[idx].y - seg[idx - 1].y) / h_prev;
        rhs[i] = 6.0 * (slope_next - slope_prev);
    }

    for i in 1..k {
        let factor = lower[i] / diag[i - 1].max(1e-12);
        diag[i] -= factor * upper[i - 1];
        rhs[i] -= factor * rhs[i - 1];
    }

    m_vals[k] = rhs[k - 1] / diag[k - 1].max(1e-12);
    for i in (0..k.saturating_sub(1)).rev() {
        m_vals[i + 1] = (rhs[i] - upper[i] * m_vals[i + 2]) / diag[i].max(1e-12);
    }
    m_vals
}

fn sample_curve(points: &[CurveControlPoint], total_segments: usize) -> Vec<(f64, f64)> {
    let mut pts = if points.len() >= MIN_POINTS {
        points.to_vec()
    } else {
        default_points()
    };
    pts.sort_by(|a, b| a.x.total_cmp(&b.x));

    let mut out = Vec::with_capacity(total_segments + pts.len() + 4);
    if pts[0].x > 1e-6 {
        out.push((0.0, clamp01(pts[0].y)));
    }

    let mut seg_start = 0;
    while seg_start + 1 < pts.len() {
        let mut seg_end = seg_start + 1;
        while seg_end + 1 < pts.len() && !pts[seg_end].corner {
            seg_end += 1;
        }
        let seg = &pts[seg_start..=seg_end];
        let m_vals = second_derivatives(seg);

        for i in 0..(seg.len() - 1) {
            let p0 = seg[i];
            let p1 = seg[i + 1];
            let h = (p1.x - p0.x).max(1e-6);
            let steps = ((h * total_segments as f64).round() as usize).max(2);
            let start_step = if out.is_empty() { 0 } else { 1 };
            for s in start_step..=steps {
                let t = s as f64 / steps as f64;
                let x = p0.x + h * t;
                let y = if seg.len() == 2 {
                    p0.y + (p1.y - p0.y) * t
                } else {
                    let dx = x - p0.x;
                    let u = p1.x - x;
                    let m0 = m_vals[i];
                    let m1 = m_vals[i + 1];
                    (m0 * u * u * u + m1 * dx * dx * dx) / (6.0 * h)
                        + (p0.y / h - m0 * h / 6.0) * u
                        + (p1.y / h - m1 * h / 6.0) * dx
                };
                out.push((clamp01(x), clamp01(y)));
            }
        }
        seg_start = seg_end;
    }

    if let Some(last) = pts.last() {
        if last.x < 1.0 - 1e-6 {
            out.push((1.0, clamp01(last.y)));
        }
    }
    out
}

fn dark_surface_rgb(dark_brightness: f64) -> (f32, f32, f32) {
    let b = clamp01(dark_brightness);
    let knots = [0.0, 0.25, 0.50, 0.80, 1.0];
    let anchors = [24.0, 32.0, 42.0, 52.0, 62.0];
    let i0 = if b <= knots[1] {
        0
    } else if b <= knots[2] {
        1
    } else if b <= knots[3] {
        2
    } else {
        3
    };
    let t = clamp01((b - knots[i0]) / (knots[i0 + 1] - knots[i0]));
    let v = ((anchors[i0] + (anchors[i0 + 1] - anchors[i0]) * t) / 255.0) as f32;
    (v, v, (v + 0.012).min(1.0))
}

fn paint_circle(
    window: &mut Window,
    cx: f32,
    cy: f32,
    r: f32,
    fill_color: Rgba,
    border_w: f32,
    border_color: Rgba,
) {
    let d = r * 2.0;
    window.paint_quad(quad(
        Bounds::new(point(px(cx - r), px(cy - r)), size(px(d), px(d))),
        Corners::all(px(r)),
        fill_color,
        Edges::all(px(border_w)),
        border_color,
        BorderStyle::Solid,
    ));
}

fn paint_diamond_path(cx: f32, cy: f32, r: f32, builder: &mut PathBuilder) {
    builder.move_to(point(px(cx), px(cy - r)));
    builder.line_to(point(px(cx + r), px(cy)));
    builder.line_to(point(px(cx), px(cy + r)));
    builder.line_to(point(px(cx - r), px(cy)));
    builder.close();
}

struct CurveEditorState {
    channel: String,
    points: Vec<CurveControlPoint>,
    is_dark: bool,
    dark_brightness: f64,
    panel_bg: Rgba,

    selected_index: Option<usize>,
    hover_index: Option<usize>,
    dragging_index: Option<usize>,

    last_synced_curve: String,
    last_dispatched_curve: String,
    last_dispatch_time: Option<Instant>,

    last_tap_time: Option<Instant>,
    last_tap_pos: (f64, f64),
    last_tap_index: Option<usize>,
}

thread_local! {
    static STATE: RefCell<Rc<RefCell<CurveEditorState>>> =
        RefCell::new(Rc::new(RefCell::new(CurveEditorState::new())));
}

fn shared_state() -> Rc<RefCell<CurveEditorState>> {
    STATE.with(|s| Rc::clone(&s.borrow()))
}

impl CurveEditorState {
    fn new() -> Self {
        Self {
            channel: String::new(),
            points: default_points(),
            is_dark: true,
            dark_brightness: 0.50,
            panel_bg: rgba_f(58.0 / 255.0, 58.0 / 255.0, 58.0 / 255.0, 1.0),
            selected_index: None,
            hover_index: None,
            dragging_index: None,
            last_synced_curve: String::new(),
            last_dispatched_curve: String::new(),
            last_dispatch_time: None,
            last_tap_time: None,
            last_tap_pos: (0.0, 0.0),
            last_tap_index: None,
        }
    }

    fn plot_rect(w: f64, h: f64) -> (f64, f64, f64, f64) {
        let pw = (w - PLOT_PAD * 2.0).max(16.0);
        let ph = (h - PLOT_PAD * 2.0).max(16.0);
        (PLOT_PAD, PLOT_PAD, pw, ph)
    }

    fn norm_to_view(pt: CurveControlPoint, w: f64, h: f64) -> (f64, f64) {
        let (pl, pt_y, pw, ph) = Self::plot_rect(w, h);
        (pl + pt.x * pw, pt_y + (1.0 - pt.y) * ph)
    }

    fn view_to_norm(vx: f64, vy: f64, w: f64, h: f64) -> (f64, f64) {
        let (pl, pt_y, pw, ph) = Self::plot_rect(w, h);
        (clamp01((vx - pl) / pw), clamp01(1.0 - (vy - pt_y) / ph))
    }

    fn hit_test(&self, vx: f64, vy: f64, w: f64, h: f64) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut best_d = HIT_RADIUS;
        for (i, &cp) in self.points.iter().enumerate() {
            let (px_x, px_y) = Self::norm_to_view(cp, w, h);
            let d = (vx - px_x).hypot(vy - px_y);
            if d <= best_d {
                best_d = d;
                best = Some(i);
            }
        }
        best
    }

    /// Prepares a `(channel, curve)` dispatch payload if due (respecting 33ms throttle unless `force`).
    /// Callers must drop the `RefMut` borrow before invoking `native_bridge::set_brush_curve` and `on_committed`.
    fn prepare_dispatch(&mut self, force: bool) -> Option<(String, String)> {
        let serialized = serialize_curve(&self.points);
        let now = Instant::now();
        if !force {
            if serialized == self.last_dispatched_curve {
                return None;
            }
            if let Some(prev) = self.last_dispatch_time {
                if now.duration_since(prev) < THROTTLE_DURATION {
                    return None;
                }
            }
        }
        self.last_dispatched_curve = serialized.clone();
        self.last_synced_curve = serialized.clone();
        self.last_dispatch_time = Some(now);
        Some((self.channel.clone(), serialized))
    }

    fn toggle_corner(&mut self, idx: usize) -> Option<(String, String)> {
        if idx == 0 || idx + 1 >= self.points.len() {
            return None;
        }
        self.points[idx].corner = !self.points[idx].corner;
        self.selected_index = Some(idx);
        self.prepare_dispatch(true)
    }

    fn delete_point(&mut self, idx: usize) -> Option<(String, String)> {
        if self.points.len() <= MIN_POINTS || idx == 0 || idx + 1 >= self.points.len() {
            return None;
        }
        self.points.remove(idx);
        self.selected_index = None;
        self.dragging_index = None;
        self.hover_index = None;
        self.prepare_dispatch(true)
    }

    fn begin_primary(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        shift: bool,
        click_count: usize,
    ) -> Option<(String, String)> {
        let now = Instant::now();
        let hit = self.hit_test(x, y, w, h);

        if let Some(idx) = hit {
            if shift {
                self.last_tap_time = None;
                self.last_tap_index = None;
                self.dragging_index = None;
                return self.toggle_corner(idx);
            }
            let manual_double = self.last_tap_index == Some(idx)
                && self
                    .last_tap_time
                    .is_some_and(|t| now.duration_since(t) <= DOUBLE_CLICK_DURATION)
                && (x - self.last_tap_pos.0).hypot(y - self.last_tap_pos.1)
                    <= DOUBLE_CLICK_MAX_DIST;
            let is_double = click_count >= 2 || manual_double;
            if is_double && idx > 0 && idx + 1 < self.points.len() && self.points.len() > MIN_POINTS
            {
                self.last_tap_time = None;
                self.last_tap_index = None;
                return self.delete_point(idx);
            }
            self.last_tap_time = Some(now);
            self.last_tap_pos = (x, y);
            self.last_tap_index = Some(idx);
            self.selected_index = Some(idx);
            self.dragging_index = Some(idx);
            return None;
        }

        self.last_tap_time = None;
        self.last_tap_index = None;
        if self.points.len() >= MAX_POINTS {
            self.selected_index = None;
            self.dragging_index = None;
            return None;
        }

        let (raw_nx, ny) = Self::view_to_norm(x, y, w, h);
        let mut insert_idx = self.points.len();
        for (i, p) in self.points.iter().enumerate() {
            if raw_nx < p.x {
                insert_idx = i;
                break;
            }
        }
        let min_x = if insert_idx > 0 {
            self.points[insert_idx - 1].x + MIN_X_GAP
        } else {
            0.0
        };
        let max_x = if insert_idx < self.points.len() {
            self.points[insert_idx].x - MIN_X_GAP
        } else {
            1.0
        };
        if min_x > max_x {
            let fallback = insert_idx.saturating_sub(1).min(self.points.len() - 1);
            self.selected_index = Some(fallback);
            self.dragging_index = Some(fallback);
            return None;
        }
        let nx = raw_nx.clamp(min_x, max_x);
        self.points.insert(
            insert_idx,
            CurveControlPoint {
                x: nx,
                y: ny,
                corner: false,
            },
        );
        self.selected_index = Some(insert_idx);
        self.dragging_index = Some(insert_idx);
        self.prepare_dispatch(false)
    }

    fn update_drag(&mut self, x: f64, y: f64, w: f64, h: f64) -> Option<(String, String)> {
        let idx = self.dragging_index?;
        if idx >= self.points.len() {
            return None;
        }
        let (raw_x, raw_y) = Self::view_to_norm(x, y, w, h);
        let next_x = if idx == 0 {
            let max_x = (self.points[1].x - MIN_X_GAP).max(0.0);
            let clamped = raw_x.clamp(0.0, max_x);
            if clamped <= ENDPOINT_SNAP_EPS {
                0.0
            } else {
                clamped
            }
        } else if idx + 1 == self.points.len() {
            let min_x = (self.points[idx - 1].x + MIN_X_GAP).min(1.0);
            let clamped = raw_x.clamp(min_x, 1.0);
            if clamped >= 1.0 - ENDPOINT_SNAP_EPS {
                1.0
            } else {
                clamped
            }
        } else {
            let min_x = self.points[idx - 1].x + MIN_X_GAP;
            let max_x = self.points[idx + 1].x - MIN_X_GAP;
            raw_x.clamp(min_x, max_x)
        };
        self.points[idx].x = clamp01(next_x);
        self.points[idx].y = clamp01(raw_y);
        self.prepare_dispatch(false)
    }

    fn end_drag(&mut self) -> Option<(String, String)> {
        self.dragging_index?;
        self.dragging_index = None;
        self.prepare_dispatch(true)
    }

    fn paint_into(&self, bounds: Bounds<gpui::Pixels>, window: &mut Window, cx: &mut gpui::App) {
        let ox = f32::from(bounds.origin.x);
        let oy = f32::from(bounds.origin.y);
        let w = f32::from(bounds.size.width).max(1.0) as f64;
        let h = f32::from(bounds.size.height).max(1.0) as f64;

        // 0. Clear with parent surface so rounded card corners blend cleanly
        window.paint_quad(fill(bounds, self.panel_bg));

        // 1. Rounded recessed card backdrop + hairline border
        let card_bg = if self.is_dark {
            let (r, g, b) = dark_surface_rgb(self.dark_brightness);
            rgba_f(r, g, b, 1.0)
        } else {
            rgba_f(0.945, 0.950, 0.965, 1.0)
        };
        let card_border = if self.is_dark {
            rgba_f(1.0, 1.0, 1.0, 0.11)
        } else {
            rgba_f(0.0, 0.0, 0.0, 0.12)
        };
        window.paint_quad(quad(
            bounds,
            Corners::all(px(8.0)),
            card_bg,
            Edges::all(px(1.0)),
            card_border,
            BorderStyle::Solid,
        ));

        let (pl, pt, pw, ph) = Self::plot_rect(w, h);
        let pr = pl + pw;
        let pb = pt + ph;
        let grid_rgb: f32 = if self.is_dark { 1.0 } else { 0.0 };

        // 2. 4x4 fine grid lines & 0..1 plot boundary
        for step in 1..=3 {
            let frac = step as f64 / 4.0;
            let alpha: f32 = if self.is_dark {
                if step == 2 { 0.16 } else { 0.08 }
            } else if step == 2 {
                0.14
            } else {
                0.07
            };
            let line_col = rgba_f(grid_rgb, grid_rgb, grid_rgb, alpha);
            let gx = (pl + frac * pw).floor() as f32;
            let gy = (pt + frac * ph).floor() as f32;
            window.paint_quad(fill(
                Bounds::new(
                    point(px(ox + gx), px(oy + pt as f32)),
                    size(px(1.0), px(ph as f32)),
                ),
                line_col,
            ));
            window.paint_quad(fill(
                Bounds::new(
                    point(px(ox + pl as f32), px(oy + gy)),
                    size(px(pw as f32), px(1.0)),
                ),
                line_col,
            ));
        }

        window.paint_quad(outline(
            Bounds::new(
                point(px(ox + pl as f32), px(oy + pt as f32)),
                size(px(pw.max(1.0) as f32), px(ph.max(1.0) as f32)),
            ),
            rgba_f(
                grid_rgb,
                grid_rgb,
                grid_rgb,
                if self.is_dark { 0.18 } else { 0.16 },
            ),
            BorderStyle::Solid,
        ));

        // 3. Dashed diagonal y = x reference line
        {
            let mut diag = PathBuilder::stroke(px(1.0)).dash_array(&[px(4.0), px(4.0)]);
            diag.move_to(point(px(ox + pl as f32), px(oy + pb as f32)));
            diag.line_to(point(px(ox + pr as f32), px(oy + pt as f32)));
            if let Ok(path) = diag.build() {
                window.paint_path(
                    path,
                    rgba_f(
                        grid_rgb,
                        grid_rgb,
                        grid_rgb,
                        if self.is_dark { 0.22 } else { 0.18 },
                    ),
                );
            }
        }

        // 4. Natural cubic spline curve + vertical gradient fill beneath curve
        let samples = sample_curve(&self.points, 112);
        let (ar, ag, ab): (f32, f32, f32) = if self.is_dark {
            (0.39, 0.71, 1.00)
        } else {
            (0.11, 0.45, 0.92)
        };
        if samples.len() >= 2 {
            let first_x = ox + (pl + samples[0].0 * pw) as f32;
            let first_y = oy + (pb - samples[0].1 * ph) as f32;
            let bottom_y = oy + pb as f32;

            // Area fill
            let mut area_b = PathBuilder::fill();
            area_b.move_to(point(px(first_x), px(bottom_y)));
            area_b.line_to(point(px(first_x), px(first_y)));
            for &(sx, sy) in &samples[1..] {
                area_b.line_to(point(
                    px(ox + (pl + sx * pw) as f32),
                    px(oy + (pb - sy * ph) as f32),
                ));
            }
            if let Some(&(lx, _)) = samples.last() {
                area_b.line_to(point(px(ox + (pl + lx * pw) as f32), px(bottom_y)));
            }
            area_b.close();
            if let Ok(path) = area_b.build() {
                let top_col: Hsla =
                    rgba_f(ar, ag, ab, if self.is_dark { 0.24 } else { 0.18 }).into();
                let bot_col: Hsla = rgba_f(ar, ag, ab, 0.02).into();
                window.paint_path(
                    path,
                    linear_gradient(
                        180.0,
                        linear_color_stop(top_col, 0.0),
                        linear_color_stop(bot_col, 1.0),
                    ),
                );
            }

            // Highlighted curve stroke
            let mut stroke_b =
                PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: 2.2,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                }));
            stroke_b.move_to(point(px(first_x), px(first_y)));
            for &(sx, sy) in &samples[1..] {
                stroke_b.line_to(point(
                    px(ox + (pl + sx * pw) as f32),
                    px(oy + (pb - sy * ph) as f32),
                ));
            }
            if let Ok(path) = stroke_b.build() {
                window.paint_path(path, rgba_f(ar, ag, ab, 0.98));
            }
        }

        // 5. Control points (circle for smooth spline, orange diamond for `@` corner)
        for (i, &cp) in self.points.iter().enumerate() {
            let (vx, vy) = Self::norm_to_view(cp, w, h);
            let cx_p = ox + vx as f32;
            let cy_p = oy + vy as f32;
            let active = self.dragging_index == Some(i) || self.selected_index == Some(i);
            let hovered = self.hover_index == Some(i);
            let emphasized = active || hovered;

            if emphasized {
                let halo_r = if cp.corner { 10.0 } else { 9.5 };
                let halo_col = if cp.corner {
                    rgba_f(1.0, 0.66, 0.25, if active { 0.28 } else { 0.18 })
                } else {
                    rgba_f(ar, ag, ab, if active { 0.28 } else { 0.18 })
                };
                paint_circle(
                    window,
                    cx_p,
                    cy_p,
                    halo_r,
                    halo_col,
                    0.0,
                    rgba_f(0.0, 0.0, 0.0, 0.0),
                );
            }

            if cp.corner {
                let r = if emphasized { 6.8 } else { 5.8 };
                let mut fill_d = PathBuilder::fill();
                paint_diamond_path(cx_p, cy_p, r, &mut fill_d);
                if let Ok(path) = fill_d.build() {
                    window.paint_path(path, rgba_f(1.0, 0.65, 0.22, 1.0));
                }
                let mut outer_d = PathBuilder::stroke(px(2.6));
                paint_diamond_path(cx_p, cy_p, r, &mut outer_d);
                if let Ok(path) = outer_d.build() {
                    window.paint_path(path, rgba_f(0.05, 0.05, 0.08, 0.85));
                }
                let mut inner_d = PathBuilder::stroke(px(1.3));
                paint_diamond_path(cx_p, cy_p, r, &mut inner_d);
                if let Ok(path) = inner_d.build() {
                    window.paint_path(path, rgba_f(1.0, 1.0, 1.0, 0.96));
                }
            } else {
                let r = if emphasized { 5.8 } else { 4.8 };
                let inner_fill = if active {
                    rgba_f(ar, ag, ab, 1.0)
                } else if self.is_dark {
                    rgba_f(0.14, 0.16, 0.20, 1.0)
                } else {
                    rgba_f(1.0, 1.0, 1.0, 1.0)
                };
                let dark_ring = rgba_f(0.05, 0.05, 0.08, if self.is_dark { 0.82 } else { 0.32 });
                let light_ring = if self.is_dark {
                    rgba_f(0.95, 0.97, 1.0, 0.96)
                } else {
                    rgba_f(ar, ag, ab, 0.96)
                };
                // Outer dark outline
                paint_circle(window, cx_p, cy_p, r + 1.3, inner_fill, 2.6, dark_ring);
                // Crisp inner ring
                paint_circle(window, cx_p, cy_p, r + 0.75, inner_fill, 1.5, light_ring);
            }
        }

        // 6. Lightweight corner coordinate readout pill while dragging
        if let Some(idx) = self.dragging_index {
            if let Some(&cp) = self.points.get(idx) {
                let label = format!(
                    "{:.2}, {:.2}{}",
                    cp.x,
                    cp.y,
                    if cp.corner { " @" } else { "" }
                );
                let text_col: Hsla = if self.is_dark {
                    rgba_f(0.95, 0.96, 0.98, 0.96).into()
                } else {
                    rgba_f(0.10, 0.11, 0.13, 0.92).into()
                };
                let font_size = px(10.5);
                let run = TextRun {
                    len: label.len(),
                    font: font(MONOSPACE_FONT),
                    color: text_col,
                    ..Default::default()
                };
                let shaped = window.text_system().shape_line(
                    SharedString::from(label),
                    font_size,
                    &[run],
                    None,
                );
                let pad_x: f32 = 6.0;
                let pad_y: f32 = 3.0;
                let line_h: f32 = 13.0;
                let bw = f32::from(shaped.width()) + pad_x * 2.0;
                let bh = line_h + pad_y * 2.0;
                let avoid_top_left = cp.x < 0.42 && cp.y > 0.62;
                let bx = if avoid_top_left {
                    ox + pr as f32 - bw - 6.0
                } else {
                    ox + pl as f32 + 6.0
                };
                let by = if avoid_top_left {
                    oy + pb as f32 - bh - 6.0
                } else {
                    oy + pt as f32 + 6.0
                };

                let pill_bg = if self.is_dark {
                    rgba_f(0.08, 0.09, 0.12, 0.84)
                } else {
                    rgba_f(1.0, 1.0, 1.0, 0.88)
                };
                let pill_border = rgba_f(
                    grid_rgb,
                    grid_rgb,
                    grid_rgb,
                    if self.is_dark { 0.16 } else { 0.12 },
                );
                window.paint_quad(quad(
                    Bounds::new(point(px(bx), px(by)), size(px(bw), px(bh))),
                    Corners::all(px(4.5)),
                    pill_bg,
                    Edges::all(px(0.75)),
                    pill_border,
                    BorderStyle::Solid,
                ));
                let _ = shaped.paint(
                    point(px(bx + pad_x), px(by + pad_y)),
                    px(line_h),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
    }
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl IntoElement {
    let state = shared_state();
    {
        let mut st = state.borrow_mut();
        st.is_dark = theme.dark;
        st.dark_brightness = if props.dark_brightness.is_finite() {
            props.dark_brightness.clamp(0.0, 1.0)
        } else {
            0.50
        };
        st.panel_bg = if theme.surface.a > 0.01 {
            theme.surface
        } else if theme.dark {
            let rv =
                (((native_bridge::dark_ruler_bg_rgb() & 0xFF) as f32) + 8.0).min(255.0) / 255.0;
            rgba_f(rv, rv, rv, 1.0)
        } else {
            rgba_f(244.0 / 255.0, 244.0 / 255.0, 246.0 / 255.0, 1.0)
        };

        let channel_changed = props.channel != st.channel;
        if channel_changed {
            st.channel = props.channel;
            st.dragging_index = None;
            st.selected_index = None;
            st.hover_index = None;
            st.last_synced_curve.clear();
            st.last_dispatched_curve.clear();
        }
        if st.dragging_index.is_none() || channel_changed {
            if props.curve != st.last_synced_curve {
                st.last_synced_curve = props.curve.clone();
                st.points = parse_curve(&props.curve);
                if st.selected_index.is_some_and(|i| i >= st.points.len()) {
                    st.selected_index = None;
                }
            }
        }
    }

    let state_paint = Rc::clone(&state);
    let on_committed = Rc::clone(&actions.curve_committed);

    div().size_full().min_h(px(180.0)).overflow_hidden().child(
        canvas(
            move |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let vw = f32::from(bounds.size.width).max(1.0) as f64;
                let vh = f32::from(bounds.size.height).max(1.0) as f64;
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);

                // Cursor feedback
                {
                    let st = state_paint.borrow();
                    let cursor = if st.dragging_index.is_some() {
                        CursorStyle::ClosedHand
                    } else if st.hover_index.is_some() {
                        CursorStyle::OpenHand
                    } else {
                        CursorStyle::Crosshair
                    };
                    window.set_cursor_style(cursor, &hitbox);
                    if st.dragging_index.is_some() {
                        window.set_window_cursor_style(CursorStyle::ClosedHand);
                    }
                }

                // Paint clipped curve surface
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    state_paint.borrow().paint_into(bounds, window, cx);
                });

                // Mouse down: left click insert/drag/double-click-delete/Shift-corner; right click toggle corner
                {
                    let state_down = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    let committed_cb = Rc::clone(&on_committed);
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;

                        let dispatch = match event.button {
                            MouseButton::Left => state_down.borrow_mut().begin_primary(
                                x,
                                y,
                                vw,
                                vh,
                                event.modifiers.shift,
                                event.click_count,
                            ),
                            MouseButton::Right => {
                                let mut st = state_down.borrow_mut();
                                if let Some(idx) = st.hit_test(x, y, vw, vh) {
                                    st.toggle_corner(idx)
                                } else {
                                    None
                                }
                            }
                            _ => return,
                        };

                        if let Some((ch, cv)) = dispatch {
                            let _ = native_bridge::set_brush_curve(&ch, &cv);
                            (committed_cb)();
                        }
                        cx.stop_propagation();
                        window.refresh();
                    });
                }

                // Global mouse move: drag control point or update hover highlight
                {
                    let state_move = Rc::clone(&state_paint);
                    let hb = hitbox.clone();
                    let committed_cb = Rc::clone(&on_committed);
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let x = (f32::from(event.position.x) - ox) as f64;
                        let y = (f32::from(event.position.y) - oy) as f64;

                        let is_dragging = state_move.borrow().dragging_index.is_some();
                        if is_dragging {
                            let dispatch = state_move.borrow_mut().update_drag(x, y, vw, vh);
                            if let Some((ch, cv)) = dispatch {
                                let _ = native_bridge::set_brush_curve(&ch, &cv);
                                (committed_cb)();
                            }
                            cx.stop_propagation();
                            window.refresh();
                            return;
                        }

                        if hb.is_hovered(window) {
                            let changed = {
                                let mut st = state_move.borrow_mut();
                                let next_hover = st.hit_test(x, y, vw, vh);
                                let diff = next_hover != st.hover_index;
                                st.hover_index = next_hover;
                                diff
                            };
                            if changed {
                                window.refresh();
                            }
                        } else {
                            let changed = state_move.borrow_mut().hover_index.take().is_some();
                            if changed {
                                window.refresh();
                            }
                        }
                    });
                }

                // Global left mouse up: force commit dragged curve
                {
                    let state_up = Rc::clone(&state_paint);
                    let committed_cb = Rc::clone(&on_committed);
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                            return;
                        }
                        let dispatch = state_up.borrow_mut().end_drag();
                        if let Some((ch, cv)) = dispatch {
                            let _ = native_bridge::set_brush_curve(&ch, &cv);
                            (committed_cb)();
                            cx.stop_propagation();
                            window.refresh();
                        }
                    });
                }
            },
        )
        .size_full(),
    )
}
