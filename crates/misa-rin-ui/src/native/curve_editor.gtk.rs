// Co-located GTK 4 native interactive Natural Cubic Spline Brush Curve Editor (`id: curve_editor`).
// Calls `misa_rin_core::native_bridge::set_brush_curve` directly in-process and triggers `actions.curve_committed`.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, gdk, prelude::*};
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

fn dark_surface_rgb(dark_brightness: f64) -> (f64, f64, f64) {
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
    let v = (anchors[i0] + (anchors[i0 + 1] - anchors[i0]) * t) / 255.0;
    (v, v, (v + 0.012).min(1.0))
}

fn rounded_rect_path(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let pi = std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -pi * 0.5, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi * 0.5);
    cr.arc(x + r, y + h - r, r, pi * 0.5, pi);
    cr.arc(x + r, y + r, r, pi, pi * 1.5);
    cr.close_path();
}

struct CurveEditorState {
    channel: String,
    points: Vec<CurveControlPoint>,
    is_dark: bool,
    dark_brightness: f64,
    panel_bg_rgb: (f64, f64, f64),

    selected_index: Option<usize>,
    hover_index: Option<usize>,
    dragging_index: Option<usize>,
    drag_start_x: f64,
    drag_start_y: f64,

    last_synced_curve: String,
    last_dispatched_curve: String,
    last_dispatch_time: Option<Instant>,

    last_tap_time: Option<Instant>,
    last_tap_pos: (f64, f64),
    last_tap_index: Option<usize>,
}

impl CurveEditorState {
    fn new() -> Self {
        Self {
            channel: String::new(),
            points: default_points(),
            is_dark: true,
            dark_brightness: 0.50,
            panel_bg_rgb: (58.0 / 255.0, 58.0 / 255.0, 58.0 / 255.0),
            selected_index: None,
            hover_index: None,
            dragging_index: None,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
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
            let (px, py) = Self::norm_to_view(cp, w, h);
            let d = (vx - px).hypot(vy - py);
            if d <= best_d {
                best_d = d;
                best = Some(i);
            }
        }
        best
    }

    /// Prepares a `(channel, curve)` dispatch payload if due (respecting throttle when `force == false`).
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
            let is_double = self.last_tap_index == Some(idx)
                && self
                    .last_tap_time
                    .is_some_and(|t| now.duration_since(t) <= DOUBLE_CLICK_DURATION)
                && (x - self.last_tap_pos.0).hypot(y - self.last_tap_pos.1)
                    <= DOUBLE_CLICK_MAX_DIST;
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

    fn draw(&self, cr: &cairo::Context, width: i32, height: i32) {
        let w = width.max(1) as f64;
        let h = height.max(1) as f64;

        // 0. Clear with parent panel surface color so rounded corners integrate seamlessly
        let (pbr, pbg, pbb) = self.panel_bg_rgb;
        cr.set_source_rgb(pbr, pbg, pbb);
        let _ = cr.paint();

        // 1. Rounded recessed card backdrop + hairline border
        rounded_rect_path(cr, 0.5, 0.5, (w - 1.0).max(1.0), (h - 1.0).max(1.0), 8.0);
        if self.is_dark {
            let (r, g, b) = dark_surface_rgb(self.dark_brightness);
            cr.set_source_rgb(r, g, b);
        } else {
            cr.set_source_rgb(0.945, 0.950, 0.965);
        }
        let _ = cr.fill_preserve();
        if self.is_dark {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.11);
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.12);
        }
        cr.set_line_width(1.0);
        let _ = cr.stroke();

        let (pl, pt, pw, ph) = Self::plot_rect(w, h);
        let pr = pl + pw;
        let pb = pt + ph;
        let grid_rgb = if self.is_dark { 1.0 } else { 0.0 };

        // 2. 4x4 fine grid lines & 0..1 plot boundary
        cr.set_line_width(1.0);
        for step in 1..=3 {
            let frac = step as f64 / 4.0;
            let alpha = if self.is_dark {
                if step == 2 { 0.16 } else { 0.08 }
            } else if step == 2 {
                0.14
            } else {
                0.07
            };
            cr.set_source_rgba(grid_rgb, grid_rgb, grid_rgb, alpha);
            let gx = (pl + frac * pw).floor() + 0.5;
            let gy = (pt + frac * ph).floor() + 0.5;
            cr.move_to(gx, pt);
            cr.line_to(gx, pb);
            cr.move_to(pl, gy);
            cr.line_to(pr, gy);
            let _ = cr.stroke();
        }

        cr.set_source_rgba(
            grid_rgb,
            grid_rgb,
            grid_rgb,
            if self.is_dark { 0.18 } else { 0.16 },
        );
        cr.rectangle(pl + 0.5, pt + 0.5, (pw - 1.0).max(1.0), (ph - 1.0).max(1.0));
        let _ = cr.stroke();

        // 3. Dashed diagonal y = x reference line
        cr.set_source_rgba(
            grid_rgb,
            grid_rgb,
            grid_rgb,
            if self.is_dark { 0.22 } else { 0.18 },
        );
        cr.set_dash(&[4.0, 4.0], 0.0);
        cr.move_to(pl, pb);
        cr.line_to(pr, pt);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);

        // 4. Natural cubic spline curve + subtle vertical gradient fill beneath curve
        let samples = sample_curve(&self.points, 112);
        let (ar, ag, ab) = if self.is_dark {
            (0.39, 0.71, 1.00)
        } else {
            (0.11, 0.45, 0.92)
        };
        if samples.len() >= 2 {
            let first_x = pl + samples[0].0 * pw;
            let first_y = pb - samples[0].1 * ph;

            cr.move_to(first_x, pb);
            cr.line_to(first_x, first_y);
            for &(sx, sy) in &samples[1..] {
                cr.line_to(pl + sx * pw, pb - sy * ph);
            }
            if let Some(&(lx, _)) = samples.last() {
                cr.line_to(pl + lx * pw, pb);
            }
            cr.close_path();

            let grad = cairo::LinearGradient::new(pl, pt, pl, pb);
            grad.add_color_stop_rgba(0.0, ar, ag, ab, if self.is_dark { 0.24 } else { 0.18 });
            grad.add_color_stop_rgba(1.0, ar, ag, ab, 0.02);
            let _ = cr.set_source(&grad);
            let _ = cr.fill();

            cr.move_to(first_x, first_y);
            for &(sx, sy) in &samples[1..] {
                cr.line_to(pl + sx * pw, pb - sy * ph);
            }
            cr.set_source_rgba(ar, ag, ab, 0.98);
            cr.set_line_width(2.2);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            let _ = cr.stroke();
        }

        // 5. Control points (circle for smooth spline, diamond for `@` corner)
        for (i, &cp) in self.points.iter().enumerate() {
            let (cx, cy) = Self::norm_to_view(cp, w, h);
            let active = self.dragging_index == Some(i) || self.selected_index == Some(i);
            let hovered = self.hover_index == Some(i);
            let emphasized = active || hovered;

            if emphasized {
                let halo_r = if cp.corner { 10.0 } else { 9.5 };
                cr.arc(cx, cy, halo_r, 0.0, std::f64::consts::TAU);
                if cp.corner {
                    cr.set_source_rgba(1.0, 0.66, 0.25, if active { 0.28 } else { 0.18 });
                } else {
                    cr.set_source_rgba(ar, ag, ab, if active { 0.28 } else { 0.18 });
                }
                let _ = cr.fill();
            }

            if cp.corner {
                let r = if emphasized { 6.8 } else { 5.8 };
                cr.move_to(cx, cy - r);
                cr.line_to(cx + r, cy);
                cr.line_to(cx, cy + r);
                cr.line_to(cx - r, cy);
                cr.close_path();

                cr.set_source_rgb(1.0, 0.65, 0.22);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.05, 0.05, 0.08, 0.85);
                cr.set_line_width(2.6);
                let _ = cr.stroke_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
                cr.set_line_width(1.3);
                let _ = cr.stroke();
            } else {
                let r = if emphasized { 5.8 } else { 4.8 };
                cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
                if active {
                    cr.set_source_rgb(ar, ag, ab);
                } else if self.is_dark {
                    cr.set_source_rgb(0.14, 0.16, 0.20);
                } else {
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                }
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.05, 0.05, 0.08, if self.is_dark { 0.82 } else { 0.32 });
                cr.set_line_width(2.6);
                let _ = cr.stroke_preserve();
                if self.is_dark {
                    cr.set_source_rgba(0.95, 0.97, 1.0, 0.96);
                } else {
                    cr.set_source_rgba(ar, ag, ab, 0.96);
                }
                cr.set_line_width(1.5);
                let _ = cr.stroke();
            }
        }

        // 6. Lightweight corner coordinate readout only while dragging
        if let Some(idx) = self.dragging_index {
            if let Some(&cp) = self.points.get(idx) {
                let label = format!(
                    "{:.2}, {:.2}{}",
                    cp.x,
                    cp.y,
                    if cp.corner { " @" } else { "" }
                );
                cr.select_font_face(
                    "monospace",
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Normal,
                );
                cr.set_font_size(10.5);
                if let Ok(ext) = cr.text_extents(&label) {
                    let pad_x = 6.0;
                    let pad_y = 3.0;
                    let bw = ext.width() + pad_x * 2.0;
                    let bh = ext.height() + pad_y * 2.0;
                    let avoid_top_left = cp.x < 0.42 && cp.y > 0.62;
                    let bx = if avoid_top_left {
                        pr - bw - 6.0
                    } else {
                        pl + 6.0
                    };
                    let by = if avoid_top_left {
                        pb - bh - 6.0
                    } else {
                        pt + 6.0
                    };

                    rounded_rect_path(cr, bx, by, bw, bh, 4.5);
                    if self.is_dark {
                        cr.set_source_rgba(0.08, 0.09, 0.12, 0.84);
                    } else {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.88);
                    }
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(
                        grid_rgb,
                        grid_rgb,
                        grid_rgb,
                        if self.is_dark { 0.16 } else { 0.12 },
                    );
                    cr.set_line_width(0.75);
                    let _ = cr.stroke();

                    if self.is_dark {
                        cr.set_source_rgba(0.95, 0.96, 0.98, 0.96);
                    } else {
                        cr.set_source_rgba(0.10, 0.11, 0.13, 0.92);
                    }
                    cr.move_to(bx + pad_x - ext.x_bearing(), by + pad_y - ext.y_bearing());
                    let _ = cr.show_text(&label);
                }
            }
        }
    }
}

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_content_width(220);
    area.set_content_height(180);

    let state = Rc::new(RefCell::new(CurveEditorState::new()));

    {
        let state = state.clone();
        area.set_draw_func(move |_da, cr, w, h| {
            state.borrow().draw(cr, w, h);
        });
    }

    // Primary button drag / insert / double-click delete / Shift+click corner toggle
    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    {
        let state = state.clone();
        let area_c = area.clone();
        let on_committed = actions.curve_committed.clone();
        drag.connect_drag_begin(move |g, sx, sy| {
            let shift = g
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            let dispatch = {
                let mut st = state.borrow_mut();
                st.drag_start_x = sx;
                st.drag_start_y = sy;
                st.begin_primary(sx, sy, area_c.width() as f64, area_c.height() as f64, shift)
            };
            if let Some((ch, cv)) = dispatch {
                let _ = native_bridge::set_brush_curve(&ch, &cv);
                (on_committed)();
            }
            if state.borrow().dragging_index.is_some() {
                area_c.set_cursor(gdk::Cursor::from_name("grabbing", None).as_ref());
            }
            area_c.queue_draw();
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        let on_committed = actions.curve_committed.clone();
        drag.connect_drag_update(move |_, ox, oy| {
            let dispatch = {
                let mut st = state.borrow_mut();
                let x = st.drag_start_x + ox;
                let y = st.drag_start_y + oy;
                st.update_drag(x, y, area_c.width() as f64, area_c.height() as f64)
            };
            if let Some((ch, cv)) = dispatch {
                let _ = native_bridge::set_brush_curve(&ch, &cv);
                (on_committed)();
            }
            area_c.queue_draw();
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        let on_committed = actions.curve_committed.clone();
        drag.connect_drag_end(move |_, _, _| {
            let dispatch = state.borrow_mut().end_drag();
            if let Some((ch, cv)) = dispatch {
                let _ = native_bridge::set_brush_curve(&ch, &cv);
                (on_committed)();
            }
            area_c.set_cursor(gdk::Cursor::from_name("crosshair", None).as_ref());
            area_c.queue_draw();
        });
    }
    area.add_controller(drag);

    // Secondary (right) click toggles `@` corner on interior control points
    let right_click = gtk::GestureClick::new();
    right_click.set_button(3);
    {
        let state = state.clone();
        let area_c = area.clone();
        let on_committed = actions.curve_committed.clone();
        right_click.connect_pressed(move |_, _n_press, x, y| {
            let dispatch = {
                let mut st = state.borrow_mut();
                if let Some(idx) = st.hit_test(x, y, area_c.width() as f64, area_c.height() as f64)
                {
                    st.toggle_corner(idx)
                } else {
                    None
                }
            };
            if let Some((ch, cv)) = dispatch {
                let _ = native_bridge::set_brush_curve(&ch, &cv);
                (on_committed)();
                area_c.queue_draw();
            }
        });
    }
    area.add_controller(right_click);

    // Hover highlight & contextual cursor feedback
    let motion = gtk::EventControllerMotion::new();
    {
        let state = state.clone();
        let area_c = area.clone();
        motion.connect_motion(move |_, x, y| {
            let (changed, over_point, is_dragging) = {
                let mut st = state.borrow_mut();
                let next_hover = st.hit_test(x, y, area_c.width() as f64, area_c.height() as f64);
                let changed = next_hover != st.hover_index;
                st.hover_index = next_hover;
                (changed, next_hover.is_some(), st.dragging_index.is_some())
            };
            if !is_dragging {
                let cursor_name = if over_point { "grab" } else { "crosshair" };
                area_c.set_cursor(gdk::Cursor::from_name(cursor_name, None).as_ref());
            }
            if changed {
                area_c.queue_draw();
            }
        });
    }
    {
        let state = state.clone();
        let area_c = area.clone();
        motion.connect_leave(move |_| {
            let changed = {
                let mut st = state.borrow_mut();
                let prev = st.hover_index.take();
                prev.is_some()
            };
            if changed {
                area_c.queue_draw();
            }
        });
    }
    area.add_controller(motion);

    // Reactive synchronization with Bern props and theme
    {
        let state = state.clone();
        let area_c = area.clone();
        bern_gtk::reactive::effect(move || {
            let is_dark = theme.is_dark();
            let next_channel = (props.channel)();
            let next_curve = (props.curve)();
            let next_brightness = (props.dark_brightness)();

            let raised = theme.role("surface.raised", area_c.upcast_ref());
            let panel_bg = if raised.alpha() > 0.01 {
                (
                    raised.red() as f64,
                    raised.green() as f64,
                    raised.blue() as f64,
                )
            } else if is_dark {
                let rv = ((misa_rin_core::native_bridge::dark_ruler_bg_rgb() & 0xFF) as f64 + 8.0)
                    .min(255.0)
                    / 255.0;
                (rv, rv, rv)
            } else {
                (244.0 / 255.0, 244.0 / 255.0, 246.0 / 255.0)
            };

            let mut st = state.borrow_mut();
            st.is_dark = is_dark;
            st.dark_brightness = next_brightness;
            st.panel_bg_rgb = panel_bg;

            let channel_changed = next_channel != st.channel;
            if channel_changed {
                st.channel = next_channel;
                st.dragging_index = None;
                st.selected_index = None;
                st.hover_index = None;
                st.last_synced_curve.clear();
                st.last_dispatched_curve.clear();
            }
            if st.dragging_index.is_none() || channel_changed {
                if next_curve != st.last_synced_curve {
                    st.last_synced_curve = next_curve.clone();
                    st.points = parse_curve(&next_curve);
                    if st.selected_index.is_some_and(|i| i >= st.points.len()) {
                        st.selected_index = None;
                    }
                }
            }
            drop(st);
            area_c.queue_draw();
        });
    }

    area
}
