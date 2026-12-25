// Co-located GPUI native 50/50 Dual Pressure Curve + Live Stylus Test Pad (`id: pressure_lab`).
// Fixed 266px height split evenly between left gamma calibration curve workbench and right
// interactive test paper with velocity-simulated pressure, live curve tracking dot, dual-bar
// telemetry meter, and diagnostic event reporting via `actions.set_diag_entry`.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{
    self, BorderStyle, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Edges, FontWeight,
    HitboxBehavior, Hsla, InteractiveElement, IntoElement, LineCap, LineJoin, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, PathStyle, Rgba,
    ScrollDelta, ScrollEvent, SharedString, StrokeOptions, Styled, TextAlign, TextRun, Window,
    canvas, div, fill, font, outline, point, px, quad, size,
};
use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant};

const GAMMA_MIN: f64 = 0.25;
const GAMMA_MAX: f64 = 3.20;
const PRESETS: [f64; 4] = [0.65, 1.00, 1.55, 2.20];
const PAD_L: f64 = 26.0;
const PAD_R: f64 = 14.0;
const PAD_T: f64 = 14.0;
const PAD_B: f64 = 22.0;
const GAMMA_THROTTLE: Duration = Duration::from_millis(25);

#[cfg(target_os = "macos")]
const MONOSPACE_FONT: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONOSPACE_FONT: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONOSPACE_FONT: &str = "monospace";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Nib {
    Pencil = 0,
    Cel = 1,
    Ink = 2,
}

impl Nib {
    fn width_range(self) -> (f64, f64) {
        match self {
            Nib::Pencil => (0.6, 6.2),
            Nib::Cel => (0.6, 14.5),
            Nib::Ink => (0.6, 20.0),
        }
    }
}

#[derive(Clone, Copy)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

impl Rgb {
    const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    fn gray(v: f64) -> Self {
        let c = v.round().clamp(0.0, 255.0) as u8;
        Self { r: c, g: c, b: c }
    }

    fn rgba(self, a: f32) -> Rgba {
        Rgba {
            r: f32::from(self.r) / 255.0,
            g: f32::from(self.g) / 255.0,
            b: f32::from(self.b) / 255.0,
            a,
        }
    }

    fn solid(self) -> Rgba {
        self.rgba(1.0)
    }
}

#[derive(Clone, Copy)]
struct Palette {
    surface_canvas: Rgb,
    surface_panel: Rgb,
    surface_raised: Rgb,
    selection_bg: Rgb,
    control_border: Rgb,
    divider: Rgb,
    accent: Rgb,
    on_accent: Rgb,
    text_primary: Rgb,
    text_secondary: Rgb,
    text_muted: Rgb,
}

impl Palette {
    fn resolve(is_dark: bool, dark_brightness: f64) -> Self {
        if !is_dark {
            return Self {
                surface_canvas: Rgb::new(236, 236, 239),
                surface_panel: Rgb::new(229, 229, 233),
                surface_raised: Rgb::new(244, 244, 246),
                selection_bg: Rgb::new(214, 214, 223),
                control_border: Rgb::new(188, 188, 198),
                divider: Rgb::new(208, 208, 216),
                accent: Rgb::new(24, 24, 28),
                on_accent: Rgb::new(248, 248, 250),
                text_primary: Rgb::new(20, 20, 24),
                text_secondary: Rgb::new(82, 82, 92),
                text_muted: Rgb::new(138, 138, 148),
            };
        }

        #[derive(Clone, Copy)]
        struct Anchor {
            b: f64,
            canvas: f64,
            panel: f64,
            raised: f64,
            sel: f64,
            border: f64,
            divider: f64,
            accent: f64,
            on_accent: f64,
            t1: f64,
            t2: f64,
            t3: f64,
        }
        const ANCHORS: [Anchor; 5] = [
            Anchor {
                b: 0.00,
                canvas: 16.0,
                panel: 24.0,
                raised: 30.0,
                sel: 52.0,
                border: 60.0,
                divider: 44.0,
                accent: 230.0,
                on_accent: 16.0,
                t1: 232.0,
                t2: 170.0,
                t3: 102.0,
            },
            Anchor {
                b: 0.25,
                canvas: 30.0,
                panel: 39.0,
                raised: 46.0,
                sel: 66.0,
                border: 74.0,
                divider: 56.0,
                accent: 232.0,
                on_accent: 24.0,
                t1: 234.0,
                t2: 180.0,
                t3: 112.0,
            },
            Anchor {
                b: 0.50,
                canvas: 40.0,
                panel: 50.0,
                raised: 58.0,
                sel: 78.0,
                border: 86.0,
                divider: 66.0,
                accent: 234.0,
                on_accent: 30.0,
                t1: 236.0,
                t2: 188.0,
                t3: 126.0,
            },
            Anchor {
                b: 0.80,
                canvas: 52.0,
                panel: 63.0,
                raised: 71.0,
                sel: 93.0,
                border: 102.0,
                divider: 80.0,
                accent: 239.0,
                on_accent: 34.0,
                t1: 240.0,
                t2: 200.0,
                t3: 142.0,
            },
            Anchor {
                b: 1.00,
                canvas: 62.0,
                panel: 73.0,
                raised: 82.0,
                sel: 105.0,
                border: 114.0,
                divider: 92.0,
                accent: 244.0,
                on_accent: 36.0,
                t1: 245.0,
                t2: 210.0,
                t3: 154.0,
            },
        ];
        let b = if dark_brightness.is_finite() {
            dark_brightness.clamp(0.0, 1.0)
        } else {
            0.50
        };
        let i0 = if b <= ANCHORS[1].b {
            0
        } else if b <= ANCHORS[2].b {
            1
        } else if b <= ANCHORS[3].b {
            2
        } else {
            3
        };
        let a = ANCHORS[i0];
        let z = ANCHORS[i0 + 1];
        let span = z.b - a.b;
        let t = if span > 1e-9 { (b - a.b) / span } else { 0.0 };
        let lerp = |u: f64, v: f64| Rgb::gray(u + (v - u) * t);
        Self {
            surface_canvas: lerp(a.canvas, z.canvas),
            surface_panel: lerp(a.panel, z.panel),
            surface_raised: lerp(a.raised, z.raised),
            selection_bg: lerp(a.sel, z.sel),
            control_border: lerp(a.border, z.border),
            divider: lerp(a.divider, z.divider),
            accent: lerp(a.accent, z.accent),
            on_accent: lerp(a.on_accent, z.on_accent),
            text_primary: lerp(a.t1, z.t1),
            text_secondary: lerp(a.t2, z.t2),
            text_muted: lerp(a.t3, z.t3),
        }
    }
}

fn clamp01(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn snap_gamma(v: f64) -> f64 {
    let c = if v.is_finite() {
        v.clamp(GAMMA_MIN, GAMMA_MAX)
    } else {
        1.0
    };
    (c * 100.0).round() / 100.0
}

fn map_pressure(raw: f64, gamma: f64, enabled: bool) -> f64 {
    let r = clamp01(raw);
    if !enabled {
        return 1.0;
    }
    r.powf(gamma.clamp(GAMMA_MIN, GAMMA_MAX))
}

fn width_for(mapped: f64, nib: Nib) -> f64 {
    let (lo, hi) = nib.width_range();
    lo + (hi - lo) * clamp01(mapped)
}

fn rgba_f(r: f32, g: f32, b: f32, a: f32) -> Rgba {
    Rgba { r, g, b, a }
}

fn paint_disc(window: &mut Window, cx: f32, cy: f32, r: f32, color: Rgba) {
    if r <= 0.05 {
        return;
    }
    let d = r * 2.0;
    window.paint_quad(quad(
        Bounds::new(point(px(cx - r), px(cy - r)), size(px(d), px(d))),
        Corners::all(px(r)),
        color,
        Edges::all(px(0.0)),
        rgba_f(0.0, 0.0, 0.0, 0.0),
        BorderStyle::Solid,
    ));
}

#[derive(Clone, Copy)]
struct StrokePoint {
    nx: f64,
    ny: f64,
    raw: f64,
    #[allow(dead_code)]
    tilt_deg: f64,
}

struct Stroke {
    nib: Nib,
    is_demo: bool,
    points: Vec<StrokePoint>,
}

fn make_demo_stroke(nib: Nib) -> Stroke {
    let n = 110;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let nx = 0.10 + 0.80 * t;
        let ny = 0.53 - 0.25 * (t * PI * 1.92).sin() + 0.03 * (t * PI * 3.0).cos();
        let env = (t * PI).sin().max(0.0).powf(1.35);
        let swell = 0.62 + 0.38 * (t * PI * 2.15 - 0.25).sin();
        let raw = (env * swell * 1.18).clamp(0.015, 0.99);
        pts.push(StrokePoint {
            nx,
            ny,
            raw,
            tilt_deg: 0.0,
        });
    }
    Stroke {
        nib,
        is_demo: true,
        points: pts,
    }
}

struct LabState {
    is_dark: bool,
    dark_brightness: f64,
    pressure_enabled: bool,
    simulate_pressure: bool,
    gamma: f64,
    selected_nib: Nib,
    pal: Palette,

    dragging_curve: bool,
    hovering_curve: bool,
    last_gamma_dispatch: Option<Instant>,
    last_dispatched_gamma: f64,

    live_tracking: Option<(f64, f64)>,
    strokes: Vec<Stroke>,
    active_stroke: Option<usize>,
    mouse_active: bool,
    sim_smooth_pressure: f64,
    stroke_start: Option<Instant>,
    last_point_time: Option<Instant>,
    last_paper_pos: (f64, f64),
    peak_raw: f64,
    peak_tilt_deg: f64,

    tel_raw: f64,
    tel_mapped: f64,
    tel_width: f64,
    tel_tilt_deg: f64,
    lbl_raw: String,
    lbl_mapped: String,
    lbl_width: String,
    lbl_tilt: String,
}

thread_local! {
    static STATE: RefCell<Rc<RefCell<LabState>>> =
        RefCell::new(Rc::new(RefCell::new(LabState::new())));
}

fn shared_state() -> Rc<RefCell<LabState>> {
    STATE.with(|s| Rc::clone(&s.borrow()))
}

impl LabState {
    fn new() -> Self {
        let pal = Palette::resolve(true, 0.50);
        let mut st = Self {
            is_dark: true,
            dark_brightness: 0.50,
            pressure_enabled: true,
            simulate_pressure: false,
            gamma: 1.00,
            selected_nib: Nib::Cel,
            pal,
            dragging_curve: false,
            hovering_curve: false,
            last_gamma_dispatch: None,
            last_dispatched_gamma: -1.0,
            live_tracking: None,
            strokes: vec![make_demo_stroke(Nib::Cel)],
            active_stroke: None,
            mouse_active: false,
            sim_smooth_pressure: 0.16,
            stroke_start: None,
            last_point_time: None,
            last_paper_pos: (0.0, 0.0),
            peak_raw: 0.0,
            peak_tilt_deg: 0.0,
            tel_raw: 0.62,
            tel_mapped: 0.62,
            tel_width: width_for(0.62, Nib::Cel),
            tel_tilt_deg: 0.0,
            lbl_raw: "Raw".to_string(),
            lbl_mapped: "Mapped".to_string(),
            lbl_width: "Width".to_string(),
            lbl_tilt: "Tilt".to_string(),
        };
        st.recompute_telemetry(0.62, 0.0);
        st
    }

    fn recompute_telemetry(&mut self, raw: f64, tilt_deg: f64) {
        let r = clamp01(raw);
        let m = if r > 0.0 {
            map_pressure(r, self.gamma, self.pressure_enabled)
        } else {
            0.0
        };
        let w = if r > 0.0 {
            width_for(m, self.selected_nib)
        } else {
            0.0
        };
        self.tel_raw = r;
        self.tel_mapped = m;
        self.tel_width = w;
        self.tel_tilt_deg = if tilt_deg.is_finite() { tilt_deg } else { 0.0 };
    }

    fn telemetry_left_str(&self) -> String {
        format!(
            "{} {:.2} → {} {:.2}",
            self.lbl_raw, self.tel_raw, self.lbl_mapped, self.tel_mapped
        )
    }

    fn telemetry_right_str(&self) -> String {
        format!(
            "{} {:.1}px · {} {}°",
            self.lbl_width,
            self.tel_width,
            self.lbl_tilt,
            self.tel_tilt_deg.round() as i32
        )
    }

    fn prepare_gamma_dispatch(&mut self, value: f64, force: bool) -> Option<f64> {
        let next = snap_gamma(value);
        self.gamma = next;
        self.recompute_telemetry(self.tel_raw, self.tel_tilt_deg);
        let now = Instant::now();
        if !force {
            if (next - self.last_dispatched_gamma).abs() <= 1e-5 {
                return None;
            }
            if let Some(prev) = self.last_gamma_dispatch {
                if now.duration_since(prev) < GAMMA_THROTTLE {
                    return None;
                }
            }
        }
        self.last_dispatched_gamma = next;
        self.last_gamma_dispatch = Some(now);
        Some(next)
    }

    fn gamma_from_point(x: f64, y: f64, w: f64, h: f64) -> f64 {
        let pw = (w - PAD_L - PAD_R).max(24.0);
        let ph = (h - PAD_T - PAD_B).max(24.0);
        let nx = ((x - PAD_L) / pw).clamp(0.12, 0.88);
        let ny = (1.0 - (y - PAD_T) / ph).clamp(0.03, 0.97);
        snap_gamma(ny.ln() / nx.ln())
    }

    fn diag_string(kind: &str, x: f64, y: f64, raw: f64, mapped: f64, tilt_deg: f64) -> String {
        format!(
            "STYLUS {} ({:.1},{:.1}) p={:.2}->{:.2} tilt={}°",
            kind,
            x,
            y,
            clamp01(raw),
            clamp01(mapped),
            tilt_deg.round() as i32
        )
    }

    fn paint_curve(&self, bounds: Bounds<gpui::Pixels>, window: &mut Window, cx: &mut gpui::App) {
        let ox = f32::from(bounds.origin.x);
        let oy = f32::from(bounds.origin.y);
        let w = f32::from(bounds.size.width).max(1.0) as f64;
        let h = f32::from(bounds.size.height).max(1.0) as f64;
        let pal = self.pal;

        window.paint_quad(fill(bounds, pal.surface_canvas.solid()));

        let pl = PAD_L;
        let pt = PAD_T;
        let pw = (w - PAD_L - PAD_R).max(24.0);
        let ph = (h - PAD_T - PAD_B).max(24.0);
        let pr = pl + pw;
        let pb = pt + ph;

        // 4x4 interior grid
        let div_col = pal.divider.solid();
        for step in 1..=3 {
            let f = step as f64 / 4.0;
            let gx = (pl + f * pw).floor() as f32;
            let gy = (pt + f * ph).floor() as f32;
            window.paint_quad(fill(
                Bounds::new(
                    point(px(ox + gx), px(oy + pt as f32)),
                    size(px(1.0), px(ph as f32)),
                ),
                div_col,
            ));
            window.paint_quad(fill(
                Bounds::new(
                    point(px(ox + pl as f32), px(oy + gy)),
                    size(px(pw as f32), px(1.0)),
                ),
                div_col,
            ));
        }

        // Plot frame
        window.paint_quad(outline(
            Bounds::new(
                point(px(ox + pl.floor() as f32), px(oy + pt.floor() as f32)),
                size(
                    px(pw.floor().max(1.0) as f32),
                    px(ph.floor().max(1.0) as f32),
                ),
            ),
            pal.control_border.solid(),
            BorderStyle::Solid,
        ));

        // Diagonal y = x dashed line
        {
            let mut diag = PathBuilder::stroke(px(1.0)).dash_array(&[px(4.0), px(4.0)]);
            diag.move_to(point(px(ox + pl as f32), px(oy + pb as f32)));
            diag.line_to(point(px(ox + pr as f32), px(oy + pt as f32)));
            if let Ok(path) = diag.build() {
                window.paint_path(path, pal.text_muted.rgba(0.65));
            }
        }

        // y = x^gamma area fill + 2px stroke
        let steps = 64usize;
        {
            let mut area_b = PathBuilder::fill();
            area_b.move_to(point(px(ox + pl as f32), px(oy + pb as f32)));
            for i in 1..=steps {
                let x = i as f64 / steps as f64;
                let y = x.powf(self.gamma);
                area_b.line_to(point(
                    px(ox + (pl + x * pw) as f32),
                    px(oy + (pb - y * ph) as f32),
                ));
            }
            area_b.line_to(point(px(ox + pr as f32), px(oy + pb as f32)));
            area_b.close();
            if let Ok(path) = area_b.build() {
                window.paint_path(path, pal.accent.rgba(0.09));
            }
        }
        {
            let mut curve_b = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: 2.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }));
            curve_b.move_to(point(px(ox + pl as f32), px(oy + pb as f32)));
            for i in 1..=steps {
                let x = i as f64 / steps as f64;
                let y = x.powf(self.gamma);
                curve_b.line_to(point(
                    px(ox + (pl + x * pw) as f32),
                    px(oy + (pb - y * ph) as f32),
                ));
            }
            if let Ok(path) = curve_b.build() {
                window.paint_path(path, pal.accent.solid());
            }
        }

        // Control handle at x = 0.5
        let hx = ox + (pl + 0.5 * pw) as f32;
        let hy = oy + (pb - 0.5_f64.powf(self.gamma) * ph) as f32;
        {
            let mut cross = PathBuilder::stroke(px(1.0)).dash_array(&[px(2.0), px(3.0)]);
            cross.move_to(point(px(hx), px(oy + pt as f32)));
            cross.line_to(point(px(hx), px(oy + pb as f32)));
            cross.move_to(point(px(ox + pl as f32), px(hy)));
            cross.line_to(point(px(ox + pr as f32), px(hy)));
            if let Ok(path) = cross.build() {
                window.paint_path(path, pal.text_muted.rgba(0.50));
            }
        }
        if self.dragging_curve || self.hovering_curve {
            let halo_r = if self.dragging_curve { 11.0 } else { 9.5 };
            paint_disc(
                window,
                hx,
                hy,
                halo_r,
                pal.accent
                    .rgba(if self.dragging_curve { 0.18 } else { 0.11 }),
            );
        }
        let handle_r: f32 = 6.5;
        let handle_d = (handle_r + 1.0) * 2.0;
        window.paint_quad(quad(
            Bounds::new(
                point(px(hx - handle_r - 1.0), px(hy - handle_r - 1.0)),
                size(px(handle_d), px(handle_d)),
            ),
            Corners::all(px(handle_r + 1.0)),
            pal.surface_canvas.solid(),
            Edges::all(px(2.0)),
            pal.accent.solid(),
            BorderStyle::Solid,
        ));
        paint_disc(window, hx, hy, 2.2, pal.accent.solid());

        // Live tracking dot synchronized with right test paper
        if let Some((raw, mapped)) = self.live_tracking {
            let tx = ox + (pl + clamp01(raw) * pw) as f32;
            let ty = oy + (pb - clamp01(mapped) * ph) as f32;
            let mut proj = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(2.0)]);
            proj.move_to(point(px(tx), px(ty)));
            proj.line_to(point(px(tx), px(oy + pb as f32)));
            proj.move_to(point(px(ox + pl as f32), px(ty)));
            proj.line_to(point(px(tx), px(ty)));
            if let Ok(path) = proj.build() {
                window.paint_path(path, pal.accent.rgba(0.60));
            }
            paint_disc(window, tx, ty, 8.0, pal.accent.rgba(0.22));
            paint_disc(window, tx, ty, 3.5, pal.accent.solid());
        }

        // Minimal ASCII monospace axis ticks
        let tick_color: Hsla = pal.text_muted.solid().into();
        let draw_tick =
            |window: &mut Window, cx: &mut gpui::App, label: &str, x: f32, y: f32, align: u8| {
                let run = TextRun {
                    len: label.len(),
                    font: font(MONOSPACE_FONT),
                    color: tick_color,
                    ..Default::default()
                };
                let shaped = window.text_system().shape_line(
                    SharedString::from(label.to_string()),
                    px(10.0),
                    &[run],
                    None,
                );
                let tw = f32::from(shaped.width());
                let dx = match align {
                    2 => x - tw,
                    1 => x - tw * 0.5,
                    _ => x,
                };
                let _ = shaped.paint(
                    point(px(dx), px(y - 6.0)),
                    px(12.0),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            };
        draw_tick(window, cx, "0", ox + (pl - 5.0) as f32, oy + pb as f32, 2);
        draw_tick(
            window,
            cx,
            ".5",
            ox + (pl - 5.0) as f32,
            oy + (pt + ph * 0.5) as f32,
            2,
        );
        draw_tick(
            window,
            cx,
            "1",
            ox + (pl - 5.0) as f32,
            oy + (pt + 3.0) as f32,
            2,
        );
        let by = oy + (h - 9.0).min(pb + 12.0) as f32;
        draw_tick(window, cx, "0.0", ox + pl as f32, by, 0);
        draw_tick(window, cx, "0.5", ox + (pl + pw * 0.5) as f32, by, 1);
        draw_tick(window, cx, "1.0", ox + pr as f32, by, 2);
    }

    fn paint_stroke_segment(
        &self,
        window: &mut Window,
        ox: f32,
        oy: f32,
        p0: StrokePoint,
        p1: StrokePoint,
        w: f64,
        h: f64,
        nib: Nib,
    ) {
        let x0 = p0.nx * w;
        let y0 = p0.ny * h;
        let x1 = p1.nx * w;
        let y1 = p1.ny * h;
        let m0 = map_pressure(p0.raw, self.gamma, self.pressure_enabled);
        let m1 = map_pressure(p1.raw, self.gamma, self.pressure_enabled);
        let w0 = width_for(m0, nib);
        let w1 = width_for(m1, nib);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = dx.hypot(dy);
        let steps = ((dist / 1.4).ceil() as usize).max(1);
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let x = x0 + dx * t;
            let y = y0 + dy * t;
            let bw = (w0 + (w1 - w0) * t) as f32;
            let m = (m0 + (m1 - m0) * t) as f32;
            let sx = ox + x as f32;
            let sy = oy + y as f32;
            match nib {
                Nib::Pencil => {
                    let a = 0.20 + m * 0.72;
                    paint_disc(
                        window,
                        sx,
                        sy,
                        bw * 0.5,
                        rgba_f(26.0 / 255.0, 26.0 / 255.0, 28.0 / 255.0, a),
                    );
                    let raw_g = (x * 12.9898 + y * 78.233).sin() * 43758.5453;
                    let grain = (raw_g - raw_g.trunc()) as f32;
                    if grain.abs() > 0.35 {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(sx + grain * bw * 0.6), px(sy - grain * bw * 0.5)),
                                size(px(1.1), px(1.1)),
                            ),
                            rgba_f(40.0 / 255.0, 40.0 / 255.0, 44.0 / 255.0, a * 0.45),
                        ));
                    }
                }
                Nib::Ink => {
                    paint_disc(
                        window,
                        sx,
                        sy,
                        bw * 0.58,
                        rgba_f(12.0 / 255.0, 12.0 / 255.0, 14.0 / 255.0, 0.12),
                    );
                    paint_disc(
                        window,
                        sx,
                        sy,
                        bw * 0.48,
                        rgba_f(13.0 / 255.0, 13.0 / 255.0, 15.0 / 255.0, 1.0),
                    );
                }
                Nib::Cel => {
                    paint_disc(
                        window,
                        sx,
                        sy,
                        bw * 0.5,
                        rgba_f(17.0 / 255.0, 17.0 / 255.0, 19.0 / 255.0, 1.0),
                    );
                }
            }
        }
    }

    fn paint_paper(&self, bounds: Bounds<gpui::Pixels>, window: &mut Window) {
        let ox = f32::from(bounds.origin.x);
        let oy = f32::from(bounds.origin.y);
        let w = f32::from(bounds.size.width).max(1.0) as f64;
        let h = f32::from(bounds.size.height).max(1.0) as f64;

        // Crisp white test paper
        window.paint_quad(fill(bounds, rgba_f(1.0, 1.0, 1.0, 1.0)));

        // Subtle centered crosshair guide
        let guide = rgba_f(0.0, 0.0, 0.0, 0.055);
        let mx = (w * 0.5).floor() as f32;
        let my = (h * 0.5).floor() as f32;
        window.paint_quad(fill(
            Bounds::new(point(px(ox), px(oy + my)), size(px(w as f32), px(1.0))),
            guide,
        ));
        window.paint_quad(fill(
            Bounds::new(point(px(ox + mx), px(oy)), size(px(1.0), px(h as f32))),
            guide,
        ));

        for s in &self.strokes {
            if s.points.is_empty() {
                continue;
            }
            if s.points.len() == 1 {
                self.paint_stroke_segment(window, ox, oy, s.points[0], s.points[0], w, h, s.nib);
            } else {
                for i in 1..s.points.len() {
                    self.paint_stroke_segment(
                        window,
                        ox,
                        oy,
                        s.points[i - 1],
                        s.points[i],
                        w,
                        h,
                        s.nib,
                    );
                }
            }
        }
    }

    fn paint_meter(&self, bounds: Bounds<gpui::Pixels>, window: &mut Window) {
        let ox = f32::from(bounds.origin.x);
        let oy = f32::from(bounds.origin.y);
        let w = f32::from(bounds.size.width).max(1.0);
        let h = f32::from(bounds.size.height).max(1.0);
        let pal = self.pal;

        window.paint_quad(fill(bounds, pal.surface_canvas.solid()));
        window.paint_quad(outline(
            bounds,
            pal.control_border.solid(),
            BorderStyle::Solid,
        ));

        let inner_w = (w - 4.0).max(1.0);
        let raw_w = inner_w * clamp01(self.tel_raw) as f32;
        let map_w = inner_w * clamp01(self.tel_mapped) as f32;

        if raw_w > 0.1 {
            window.paint_quad(fill(
                Bounds::new(point(px(ox + 2.0), px(oy + 2.0)), size(px(raw_w), px(3.0))),
                pal.text_muted.solid(),
            ));
        }
        if map_w > 0.1 {
            window.paint_quad(fill(
                Bounds::new(point(px(ox + 2.0), px(oy + 7.0)), size(px(map_w), px(3.0))),
                pal.accent.solid(),
            ));
        }

        let mid = (w * 0.5).floor();
        window.paint_quad(fill(
            Bounds::new(
                point(px(ox + mid), px(oy + 1.0)),
                size(px(1.0), px((h - 2.0).max(1.0))),
            ),
            pal.divider.solid(),
        ));
    }
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl IntoElement {
    let state = shared_state();
    let (pal, gamma, selected_nib, tel_left_str, tel_right_str, pressure_enabled) = {
        let mut st = state.borrow_mut();
        let brightness = if props.dark_brightness.is_finite() {
            props.dark_brightness.clamp(0.0, 1.0)
        } else {
            0.50
        };
        let incoming_gamma = snap_gamma(props.curve_gamma);
        let pal = Palette::resolve(theme.dark, brightness);

        st.is_dark = theme.dark;
        st.dark_brightness = brightness;
        st.pressure_enabled = props.pressure_enabled;
        st.simulate_pressure = props.simulate_pressure;
        st.pal = pal;
        st.lbl_raw = props.lbl_raw;
        st.lbl_mapped = props.lbl_mapped;
        st.lbl_width = props.lbl_width;
        st.lbl_tilt = props.lbl_tilt;

        if !st.dragging_curve && (incoming_gamma - st.gamma).abs() > 1e-4 {
            st.gamma = incoming_gamma;
            st.last_dispatched_gamma = incoming_gamma;
        }
        let raw = st.tel_raw;
        let tilt = st.tel_tilt_deg;
        st.recompute_telemetry(raw, tilt);

        (
            pal,
            st.gamma,
            st.selected_nib,
            st.telemetry_left_str(),
            st.telemetry_right_str(),
            st.pressure_enabled,
        )
    };

    let border_col = pal.control_border.solid();
    let canvas_bg = pal.surface_canvas.solid();
    let panel_bg = pal.surface_panel.solid();
    let raised_bg = pal.surface_raised.solid();
    let sel_bg = pal.selection_bg.solid();
    let accent_col = pal.accent.solid();
    let on_accent_col = pal.on_accent.solid();
    let t1_col = pal.text_primary.solid();
    let t2_col = pal.text_secondary.solid();

    // --- LEFT HEADER ---
    let reset_btn = {
        let st_reset = Rc::clone(&state);
        let set_gamma = Rc::clone(&actions.set_curve_gamma);
        div()
            .w(px(22.0))
            .h(px(22.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(2.0))
            .border_1()
            .border_color(rgba_f(0.0, 0.0, 0.0, 0.0))
            .text_color(t2_col)
            .text_size(px(12.0))
            .cursor_pointer()
            .hover(move |s| s.bg(raised_bg).border_color(border_col).text_color(t1_col))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let dispatch = st_reset.borrow_mut().prepare_gamma_dispatch(1.00, true);
                if let Some(g) = dispatch {
                    (set_gamma)(g);
                }
                cx.stop_propagation();
                window.refresh();
            })
            .child("↺")
    };

    let left_head = div()
        .h(px(30.0))
        .bg(panel_bg)
        .px(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t1_col)
                .child(props.title_curve),
        )
        .child(
            div()
                .h(px(20.0))
                .px(px(6.0))
                .flex()
                .items_center()
                .rounded(px(2.0))
                .bg(raised_bg)
                .border_1()
                .border_color(border_col)
                .font_family(MONOSPACE_FONT)
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t1_col)
                .whitespace_nowrap()
                .child(format!("γ {:.2}", gamma)),
        )
        .child(reset_btn);

    // --- LEFT CURVE CANVAS ---
    let curve_canvas = {
        let st_curve = Rc::clone(&state);
        let set_gamma = Rc::clone(&actions.set_curve_gamma);
        div()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .overflow_hidden()
            .child(
                canvas(
                    move |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |bounds, hitbox, window, cx| {
                        let vw = f32::from(bounds.size.width).max(1.0) as f64;
                        let vh = f32::from(bounds.size.height).max(1.0) as f64;
                        let ox = f32::from(bounds.origin.x);
                        let oy = f32::from(bounds.origin.y);

                        let dragging = st_curve.borrow().dragging_curve;
                        let cursor = if dragging {
                            CursorStyle::ClosedHand
                        } else {
                            CursorStyle::Crosshair
                        };
                        window.set_cursor_style(cursor, &hitbox);
                        if dragging {
                            window.set_window_cursor_style(CursorStyle::ClosedHand);
                        }

                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            st_curve.borrow().paint_curve(bounds, window, cx);
                        });

                        // Left press on curve plot -> start gamma drag
                        {
                            let st_down = Rc::clone(&st_curve);
                            let hb = hitbox.clone();
                            let set_g = Rc::clone(&set_gamma);
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble
                                        || event.button != MouseButton::Left
                                        || !hb.is_hovered(window)
                                    {
                                        return;
                                    }
                                    let sx = (f32::from(event.position.x) - ox) as f64;
                                    let sy = (f32::from(event.position.y) - oy) as f64;
                                    let dispatch = {
                                        let mut st = st_down.borrow_mut();
                                        st.dragging_curve = true;
                                        let g = LabState::gamma_from_point(sx, sy, vw, vh);
                                        st.prepare_gamma_dispatch(g, false)
                                    };
                                    if let Some(g) = dispatch {
                                        (set_g)(g);
                                    }
                                    cx.stop_propagation();
                                    window.refresh();
                                },
                            );
                        }

                        // Global move: drag curve gamma or update hover halo
                        {
                            let st_move = Rc::clone(&st_curve);
                            let hb = hitbox.clone();
                            let set_g = Rc::clone(&set_gamma);
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble {
                                        return;
                                    }
                                    let dragging = st_move.borrow().dragging_curve;
                                    if dragging {
                                        let x = (f32::from(event.position.x) - ox) as f64;
                                        let y = (f32::from(event.position.y) - oy) as f64;
                                        let dispatch = {
                                            let mut st = st_move.borrow_mut();
                                            let g = LabState::gamma_from_point(x, y, vw, vh);
                                            st.prepare_gamma_dispatch(g, false)
                                        };
                                        if let Some(g) = dispatch {
                                            (set_g)(g);
                                        }
                                        cx.stop_propagation();
                                        window.refresh();
                                        return;
                                    }
                                    let hovered = hb.is_hovered(window);
                                    let changed = {
                                        let mut st = st_move.borrow_mut();
                                        let diff = st.hovering_curve != hovered;
                                        st.hovering_curve = hovered;
                                        diff
                                    };
                                    if changed {
                                        window.refresh();
                                    }
                                },
                            );
                        }

                        // Global mouse up: force commit final gamma
                        {
                            let st_up = Rc::clone(&st_curve);
                            let set_g = Rc::clone(&set_gamma);
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble
                                        || event.button != MouseButton::Left
                                    {
                                        return;
                                    }
                                    let dispatch = {
                                        let mut st = st_up.borrow_mut();
                                        if !st.dragging_curve {
                                            return;
                                        }
                                        st.dragging_curve = false;
                                        let x = (f32::from(event.position.x) - ox) as f64;
                                        let y = (f32::from(event.position.y) - oy) as f64;
                                        let g = LabState::gamma_from_point(x, y, vw, vh);
                                        st.prepare_gamma_dispatch(g, true)
                                    };
                                    if let Some(g) = dispatch {
                                        (set_g)(g);
                                    }
                                    cx.stop_propagation();
                                    window.refresh();
                                },
                            );
                        }

                        // Scroll wheel fine-tunes gamma by +/- 0.05
                        {
                            let st_scroll = Rc::clone(&st_curve);
                            let hb = hitbox.clone();
                            let set_g = Rc::clone(&set_gamma);
                            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                                if phase != DispatchPhase::Bubble
                                    || !hb.should_handle_scroll(window)
                                {
                                    return;
                                }
                                let scroll_y = match event.delta {
                                    ScrollDelta::Lines(delta) => delta.y as f64,
                                    ScrollDelta::Pixels(delta) => f32::from(delta.y) as f64 / 24.0,
                                };
                                if !scroll_y.is_finite() || scroll_y.abs() <= 1e-6 {
                                    return;
                                }
                                let step = if scroll_y > 0.0 { -0.05 } else { 0.05 };
                                let dispatch = {
                                    let mut st = st_scroll.borrow_mut();
                                    let next = st.gamma + step;
                                    st.prepare_gamma_dispatch(next, true)
                                };
                                if let Some(g) = dispatch {
                                    (set_g)(g);
                                }
                                cx.stop_propagation();
                                window.refresh();
                            });
                        }
                    },
                )
                .size_full(),
            )
    };

    // --- LEFT FOOTER PRESET BAR ---
    let preset_labels = [
        format!("{} 0.65", props.preset_light),
        format!("{} 1.00", props.preset_linear),
        format!("{} 1.55", props.preset_heavy),
        format!("{} 2.20", props.preset_hard),
    ];
    let mut preset_bar = div()
        .h(px(34.0))
        .bg(panel_bg)
        .flex()
        .flex_row()
        .items_stretch();
    for (i, label) in preset_labels.into_iter().enumerate() {
        let pg = PRESETS[i];
        let active = (gamma - pg).abs() < 0.03;
        let st_p = Rc::clone(&state);
        let set_g = Rc::clone(&actions.set_curve_gamma);
        let mut btn = div()
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .px(px(2.0))
            .text_size(px(11.0))
            .whitespace_nowrap()
            .overflow_hidden()
            .cursor_pointer();
        if active {
            btn = btn
                .bg(sel_bg)
                .text_color(t1_col)
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .right(px(0.0))
                        .h(px(2.0))
                        .bg(accent_col),
                );
        } else {
            btn = btn
                .text_color(t2_col)
                .font_weight(FontWeight::NORMAL)
                .hover(move |s| s.bg(raised_bg).text_color(t1_col));
        }
        btn = btn
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let dispatch = st_p.borrow_mut().prepare_gamma_dispatch(pg, true);
                if let Some(g) = dispatch {
                    (set_g)(g);
                }
                cx.stop_propagation();
                window.refresh();
            })
            .child(label);
        preset_bar = preset_bar.child(btn);
        if i < 3 {
            preset_bar = preset_bar.child(div().w(px(1.0)).h_full().bg(border_col));
        }
    }

    let mut left_pane = div()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex()
        .flex_col()
        .child(left_head)
        .child(div().h(px(1.0)).w_full().bg(border_col))
        .child(curve_canvas)
        .child(div().h(px(1.0)).w_full().bg(border_col))
        .child(preset_bar);
    if !pressure_enabled {
        left_pane = left_pane.opacity(0.45);
    }

    // --- RIGHT HEADER (3 NIBS + REDRAW + CLEAR) ---
    let nib_items = [
        (Nib::Pencil, props.brush_pencil),
        (Nib::Cel, props.brush_cel),
        (Nib::Ink, props.brush_ink),
    ];
    let mut nib_seg = div()
        .flex()
        .flex_row()
        .items_center()
        .bg(canvas_bg)
        .border_1()
        .border_color(border_col)
        .rounded(px(2.0))
        .overflow_hidden();
    for (i, (nib, label)) in nib_items.into_iter().enumerate() {
        let active = selected_nib == nib;
        let st_n = Rc::clone(&state);
        let mut btn = div()
            .h(px(20.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.5))
            .whitespace_nowrap()
            .cursor_pointer();
        if active {
            btn = btn
                .bg(accent_col)
                .text_color(on_accent_col)
                .font_weight(FontWeight::SEMIBOLD);
        } else {
            btn = btn
                .text_color(t2_col)
                .font_weight(FontWeight::NORMAL)
                .hover(move |s| s.bg(raised_bg).text_color(t1_col));
        }
        btn = btn
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                {
                    let mut st = st_n.borrow_mut();
                    st.selected_nib = nib;
                    if st.strokes.len() == 1 && st.strokes[0].is_demo {
                        st.strokes[0].nib = nib;
                    }
                    let raw = st.tel_raw;
                    let tilt = st.tel_tilt_deg;
                    st.recompute_telemetry(raw, tilt);
                }
                cx.stop_propagation();
                window.refresh();
            })
            .child(label);
        nib_seg = nib_seg.child(btn);
        if i < 2 {
            nib_seg = nib_seg.child(div().w(px(1.0)).h(px(20.0)).bg(border_col));
        }
    }

    let redraw_btn = {
        let st_r = Rc::clone(&state);
        div()
            .h(px(22.0))
            .px(px(7.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(raised_bg)
            .border_1()
            .border_color(border_col)
            .rounded(px(2.0))
            .text_size(px(11.5))
            .text_color(t1_col)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |s| s.bg(sel_bg).border_color(t2_col))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                {
                    let mut st = st_r.borrow_mut();
                    let nib = st.selected_nib;
                    if st.strokes.is_empty() {
                        st.strokes.push(make_demo_stroke(nib));
                        st.recompute_telemetry(0.62, 0.0);
                    } else {
                        for s in &mut st.strokes {
                            if s.is_demo {
                                s.nib = nib;
                            }
                        }
                    }
                }
                cx.stop_propagation();
                window.refresh();
            })
            .child(props.btn_redraw)
    };

    let clear_btn = {
        let st_c = Rc::clone(&state);
        div()
            .h(px(22.0))
            .px(px(7.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(raised_bg)
            .border_1()
            .border_color(border_col)
            .rounded(px(2.0))
            .text_size(px(11.5))
            .text_color(t1_col)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |s| s.bg(sel_bg).border_color(t2_col))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                {
                    let mut st = st_c.borrow_mut();
                    st.strokes.clear();
                    st.active_stroke = None;
                    st.live_tracking = None;
                    st.recompute_telemetry(0.0, 0.0);
                }
                cx.stop_propagation();
                window.refresh();
            })
            .child(props.btn_clear)
    };

    let right_head = div()
        .h(px(30.0))
        .bg(panel_bg)
        .px(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(nib_seg)
        .child(div().flex_1())
        .child(redraw_btn)
        .child(clear_btn);

    // --- RIGHT INTERACTIVE TEST PAPER ---
    let paper_canvas = {
        let st_paper = Rc::clone(&state);
        let set_diag = Rc::clone(&actions.set_diag_entry);
        div()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .overflow_hidden()
            .child(
                canvas(
                    move |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |bounds, hitbox, window, _cx| {
                        let vw = f32::from(bounds.size.width).max(1.0) as f64;
                        let vh = f32::from(bounds.size.height).max(1.0) as f64;
                        let ox = f32::from(bounds.origin.x);
                        let oy = f32::from(bounds.origin.y);

                        window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
                        if st_paper.borrow().mouse_active {
                            window.set_window_cursor_style(CursorStyle::Crosshair);
                        }

                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            st_paper.borrow().paint_paper(bounds, window);
                        });

                        // Mouse down: begin test stroke & emit diagnostic DOWN entry
                        {
                            let st_down = Rc::clone(&st_paper);
                            let hb = hitbox.clone();
                            let diag_cb = Rc::clone(&set_diag);
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble
                                        || event.button != MouseButton::Left
                                        || !hb.is_hovered(window)
                                    {
                                        return;
                                    }
                                    let sx = (f32::from(event.position.x) - ox) as f64;
                                    let sy = (f32::from(event.position.y) - oy) as f64;
                                    let diag = {
                                        let mut st = st_down.borrow_mut();
                                        let now = Instant::now();
                                        st.mouse_active = true;
                                        st.stroke_start = Some(now);
                                        st.last_point_time = Some(now);
                                        st.last_paper_pos = (sx, sy);
                                        st.sim_smooth_pressure = 0.16;
                                        let raw = if !st.pressure_enabled && !st.simulate_pressure {
                                            1.0
                                        } else {
                                            0.18
                                        };
                                        let tilt_deg = 0.0;
                                        let mapped =
                                            map_pressure(raw, st.gamma, st.pressure_enabled);
                                        let nib = st.selected_nib;
                                        st.strokes.push(Stroke {
                                            nib,
                                            is_demo: false,
                                            points: vec![StrokePoint {
                                                nx: (sx / vw).clamp(0.0, 1.0),
                                                ny: (sy / vh).clamp(0.0, 1.0),
                                                raw,
                                                tilt_deg,
                                            }],
                                        });
                                        st.active_stroke = Some(st.strokes.len() - 1);
                                        st.peak_raw = raw;
                                        st.peak_tilt_deg = tilt_deg;
                                        st.live_tracking = Some((raw, mapped));
                                        st.recompute_telemetry(raw, tilt_deg);
                                        LabState::diag_string("DOWN", sx, sy, raw, mapped, tilt_deg)
                                    };
                                    (diag_cb)(diag);
                                    cx.stop_propagation();
                                    window.refresh();
                                },
                            );
                        }

                        // Global mouse move: compute velocity-simulated pressure & link live curve dot
                        {
                            let st_move = Rc::clone(&st_paper);
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble {
                                        return;
                                    }
                                    let updated = {
                                        let mut st = st_move.borrow_mut();
                                        if !st.mouse_active {
                                            false
                                        } else if let Some(idx) = st.active_stroke {
                                            let x = (f32::from(event.position.x) - ox) as f64;
                                            let y = (f32::from(event.position.y) - oy) as f64;
                                            let dist = (x - st.last_paper_pos.0)
                                                .hypot(y - st.last_paper_pos.1);
                                            if dist < 1.2 {
                                                false
                                            } else {
                                                let now = Instant::now();
                                                let dt_ms = st
                                                    .last_point_time
                                                    .map(|t| {
                                                        now.duration_since(t).as_secs_f64() * 1000.0
                                                    })
                                                    .unwrap_or(8.0);
                                                let tilt_deg = 0.0;
                                                let raw = if !st.pressure_enabled
                                                    && !st.simulate_pressure
                                                {
                                                    1.0
                                                } else {
                                                    let speed = dist / dt_ms.max(8.0);
                                                    let elapsed_ms = st
                                                        .stroke_start
                                                        .map(|t| {
                                                            now.duration_since(t).as_secs_f64()
                                                                * 1000.0
                                                        })
                                                        .unwrap_or(16.0);
                                                    let ramp_in = (elapsed_ms / 110.0).min(1.0);
                                                    let k = if st.simulate_pressure {
                                                        1.55
                                                    } else {
                                                        1.05
                                                    };
                                                    let speed_factor = (-speed * k).exp();
                                                    let target = ((0.18 + 0.78 * speed_factor)
                                                        * (0.35 + 0.65 * ramp_in))
                                                        .clamp(0.08, 0.96);
                                                    st.sim_smooth_pressure = st.sim_smooth_pressure
                                                        * 0.65
                                                        + target * 0.35;
                                                    st.sim_smooth_pressure
                                                };
                                                let mapped = map_pressure(
                                                    raw,
                                                    st.gamma,
                                                    st.pressure_enabled,
                                                );
                                                if let Some(stroke) = st.strokes.get_mut(idx) {
                                                    stroke.points.push(StrokePoint {
                                                        nx: (x / vw).clamp(0.0, 1.0),
                                                        ny: (y / vh).clamp(0.0, 1.0),
                                                        raw,
                                                        tilt_deg,
                                                    });
                                                }
                                                if raw > st.peak_raw {
                                                    st.peak_raw = raw;
                                                    st.peak_tilt_deg = tilt_deg;
                                                }
                                                st.last_paper_pos = (x, y);
                                                st.last_point_time = Some(now);
                                                st.live_tracking = Some((raw, mapped));
                                                st.recompute_telemetry(raw, tilt_deg);
                                                true
                                            }
                                        } else {
                                            false
                                        }
                                    };
                                    if updated {
                                        cx.stop_propagation();
                                        window.refresh();
                                    }
                                },
                            );
                        }

                        // Global mouse up: finish stroke & emit diagnostic UP entry
                        {
                            let st_up = Rc::clone(&st_paper);
                            let diag_cb = Rc::clone(&set_diag);
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble
                                        || event.button != MouseButton::Left
                                    {
                                        return;
                                    }
                                    let diag = {
                                        let mut st = st_up.borrow_mut();
                                        if !st.mouse_active {
                                            None
                                        } else {
                                            let x = (f32::from(event.position.x) - ox) as f64;
                                            let y = (f32::from(event.position.y) - oy) as f64;
                                            st.mouse_active = false;
                                            st.active_stroke = None;
                                            st.live_tracking = None;
                                            let peak_m = map_pressure(
                                                st.peak_raw,
                                                st.gamma,
                                                st.pressure_enabled,
                                            );
                                            let pr = st.peak_raw;
                                            let pt = st.peak_tilt_deg;
                                            st.recompute_telemetry(pr, pt);
                                            Some(LabState::diag_string("UP", x, y, pr, peak_m, pt))
                                        }
                                    };
                                    if let Some(d) = diag {
                                        (diag_cb)(d);
                                        cx.stop_propagation();
                                        window.refresh();
                                    }
                                },
                            );
                        }
                    },
                )
                .size_full(),
            )
    };

    // --- RIGHT BOTTOM TELEMETRY BAR (DUAL-BAR METER + TELEMETRY TEXT) ---
    let meter_canvas = {
        let st_meter = Rc::clone(&state);
        div().w(px(36.0)).h(px(12.0)).flex_shrink_0().child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    st_meter.borrow().paint_meter(bounds, window);
                },
            )
            .size_full(),
        )
    };

    let tel_bar = div()
        .h(px(34.0))
        .bg(panel_bg)
        .px(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(meter_canvas)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(MONOSPACE_FONT)
                .text_size(px(10.5))
                .text_color(t2_col)
                .child(tel_left_str),
        )
        .child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .font_family(MONOSPACE_FONT)
                .text_size(px(10.5))
                .text_color(t2_col)
                .child(tel_right_str),
        );

    let right_pane = div()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex()
        .flex_col()
        .child(right_head)
        .child(div().h(px(1.0)).w_full().bg(border_col))
        .child(paper_canvas)
        .child(div().h(px(1.0)).w_full().bg(border_col))
        .child(tel_bar);

    // Outer fixed 266px height 50/50 container
    div()
        .w_full()
        .h(px(266.0))
        .bg(canvas_bg)
        .border_1()
        .border_color(border_col)
        .rounded(px(2.0))
        .overflow_hidden()
        .flex()
        .flex_row()
        .child(left_pane)
        .child(div().w(px(1.0)).h_full().bg(border_col))
        .child(right_pane)
}
