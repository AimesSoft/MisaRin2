// Co-located GTK 4 native 50/50 Dual Pressure Curve + Live Stylus Test Pad (`id: pressure_lab`).
// Use tablet axes both with GtkGestureStylus and with tool-less XI2 drags.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, gdk, glib, prelude::*};
use misa_rin_core::{core_state::DEVICE_STYLUS, native_bridge::gtk_input::DragInput};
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

    fn css(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    fn set_cairo(self, cr: &cairo::Context, alpha: f64) {
        cr.set_source_rgba(
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
            alpha,
        );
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

thread_local! {
    static PLAB_CSS: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

fn install_or_update_css(pal: Palette) {
    let css_text = format!(
        ".misa-plab {{ border:1px solid {border}; border-radius:2px; background:{canvas}; }}
         .misa-plab-sep {{ background:{border}; min-width:1px; min-height:1px; }}
         .misa-plab-head {{ background:{panel}; min-height:30px; padding:0 8px; }}
         .misa-plab-foot {{ background:{panel}; min-height:34px; }}
         .misa-plab-title {{ font-size:12.5px; font-weight:600; color:{t1}; }}
         .misa-plab-badge {{ font-family:monospace; font-size:11.5px; font-weight:500; color:{t1}; background:{raised}; border:1px solid {border}; border-radius:2px; padding:1px 6px; min-height:20px; }}
         button.misa-plab-icon {{ min-width:22px; min-height:22px; padding:0; margin:0; border:1px solid transparent; border-radius:2px; background:transparent; color:{t2}; box-shadow:none; }}
         button.misa-plab-icon:hover {{ background:{raised}; border-color:{border}; color:{t1}; }}
         button.misa-plab-btn {{ min-width:0; min-height:22px; padding:0 7px; margin:0; border:1px solid {border}; border-radius:2px; background:{raised}; color:{t1}; font-size:11.5px; font-weight:400; box-shadow:none; }}
         button.misa-plab-btn:hover {{ background:{sel}; border-color:{t2}; }}
         .misa-plab-seg {{ border:1px solid {border}; border-radius:2px; background:{canvas}; }}
         button.misa-plab-nib {{ min-width:0; min-height:20px; padding:0 8px; margin:0; border:none; border-radius:0; background:transparent; color:{t2}; font-size:11.5px; font-weight:400; box-shadow:none; }}
         button.misa-plab-nib.active {{ background:{accent}; color:{on_accent}; font-weight:600; }}
         button.misa-plab-preset {{ min-width:0; min-height:34px; padding:0 2px; margin:0; border:none; border-radius:0; background:transparent; color:{t2}; font-size:11px; font-weight:400; box-shadow:none; }}
         button.misa-plab-preset:hover {{ background:{raised}; color:{t1}; }}
         button.misa-plab-preset.active {{ background:{sel}; color:{t1}; font-weight:600; box-shadow:inset 0 2px 0 {accent}; }}
         .misa-plab-tel {{ font-family:monospace; font-size:10.5px; color:{t2}; }}
         .misa-plab-dim {{ opacity:0.45; }}",
        border = pal.control_border.css(),
        canvas = pal.surface_canvas.css(),
        panel = pal.surface_panel.css(),
        raised = pal.surface_raised.css(),
        sel = pal.selection_bg.css(),
        accent = pal.accent.css(),
        on_accent = pal.on_accent.css(),
        t1 = pal.text_primary.css(),
        t2 = pal.text_secondary.css(),
    );

    PLAB_CSS.with(|cell| {
        let mut opt = cell.borrow_mut();
        if let Some(provider) = opt.as_ref() {
            provider.load_from_string(&css_text);
        } else if let Some(display) = gdk::Display::default() {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(&css_text);
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 12,
            );
            *opt = Some(provider);
        }
    });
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

#[derive(Clone, Copy)]
struct StrokePoint {
    nx: f64,
    ny: f64,
    raw: f64,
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
    curve_drag_start: (f64, f64),
    last_gamma_dispatch: Option<Instant>,
    last_dispatched_gamma: f64,

    live_tracking: Option<(f64, f64)>,
    strokes: Vec<Stroke>,
    active_stroke: Option<usize>,
    stylus_active: bool,
    mouse_active: bool,
    drag_input: DragInput,
    mouse_drag_start: (f64, f64),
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
            curve_drag_start: (0.0, 0.0),
            last_gamma_dispatch: None,
            last_dispatched_gamma: -1.0,
            live_tracking: None,
            strokes: vec![make_demo_stroke(Nib::Cel)],
            active_stroke: None,
            stylus_active: false,
            mouse_active: false,
            drag_input: DragInput::default(),
            mouse_drag_start: (0.0, 0.0),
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

    fn drag_axes(&mut self, g: &gtk::GestureDrag) -> Option<(f64, f64)> {
        let event = g.current_event()?;
        let (device, raw) = self
            .drag_input
            .sample(event.axis(gdk::AxisUse::Pressure), false);
        if device != DEVICE_STYLUS {
            return None;
        }
        let tilt = |axis| event.axis(axis).unwrap_or(0.0).clamp(-1.0, 1.0) * 60.0;
        Some((
            raw,
            tilt(gdk::AxisUse::Xtilt).hypot(tilt(gdk::AxisUse::Ytilt)),
        ))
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

    fn draw_curve(&self, cr: &cairo::Context, width: i32, height: i32) {
        let w = width.max(1) as f64;
        let h = height.max(1) as f64;
        let pal = self.pal;

        pal.surface_canvas.set_cairo(cr, 1.0);
        let _ = cr.paint();

        let pl = PAD_L;
        let pt = PAD_T;
        let pw = (w - PAD_L - PAD_R).max(24.0);
        let ph = (h - PAD_T - PAD_B).max(24.0);
        let pr = pl + pw;
        let pb = pt + ph;

        // 4x4 interior grid
        pal.divider.set_cairo(cr, 1.0);
        cr.set_line_width(1.0);
        for step in 1..=3 {
            let f = step as f64 / 4.0;
            let gx = (pl + f * pw).floor() + 0.5;
            let gy = (pt + f * ph).floor() + 0.5;
            cr.move_to(gx, pt);
            cr.line_to(gx, pb);
            cr.move_to(pl, gy);
            cr.line_to(pr, gy);
            let _ = cr.stroke();
        }

        // Plot frame
        pal.control_border.set_cairo(cr, 1.0);
        cr.rectangle(pl.floor() + 0.5, pt.floor() + 0.5, pw.floor(), ph.floor());
        let _ = cr.stroke();

        // Diagonal y = x dashed line
        pal.text_muted.set_cairo(cr, 0.65);
        cr.set_dash(&[4.0, 4.0], 0.0);
        cr.move_to(pl, pb);
        cr.line_to(pr, pt);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);

        // Curve area fill + 2px stroke
        let steps = 64;
        cr.move_to(pl, pb);
        for i in 1..=steps {
            let x = i as f64 / steps as f64;
            let y = x.powf(self.gamma);
            cr.line_to(pl + x * pw, pb - y * ph);
        }
        cr.line_to(pr, pb);
        cr.close_path();
        pal.accent.set_cairo(cr, 0.09);
        let _ = cr.fill();

        cr.move_to(pl, pb);
        for i in 1..=steps {
            let x = i as f64 / steps as f64;
            let y = x.powf(self.gamma);
            cr.line_to(pl + x * pw, pb - y * ph);
        }
        pal.accent.set_cairo(cr, 1.0);
        cr.set_line_width(2.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        let _ = cr.stroke();

        // Handle at x = 0.5
        let hx = pl + 0.5 * pw;
        let hy = pb - 0.5_f64.powf(self.gamma) * ph;
        pal.text_muted.set_cairo(cr, 0.50);
        cr.set_line_width(1.0);
        cr.set_dash(&[2.0, 3.0], 0.0);
        cr.move_to(hx, pt);
        cr.line_to(hx, pb);
        cr.move_to(pl, hy);
        cr.line_to(pr, hy);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);

        if self.dragging_curve || self.hovering_curve {
            let halo_r = if self.dragging_curve { 11.0 } else { 9.5 };
            cr.arc(hx, hy, halo_r, 0.0, std::f64::consts::TAU);
            pal.accent
                .set_cairo(cr, if self.dragging_curve { 0.18 } else { 0.11 });
            let _ = cr.fill();
        }
        cr.arc(hx, hy, 6.5, 0.0, std::f64::consts::TAU);
        pal.surface_canvas.set_cairo(cr, 1.0);
        let _ = cr.fill_preserve();
        pal.accent.set_cairo(cr, 1.0);
        cr.set_line_width(2.0);
        let _ = cr.stroke();
        cr.arc(hx, hy, 2.2, 0.0, std::f64::consts::TAU);
        pal.accent.set_cairo(cr, 1.0);
        let _ = cr.fill();

        // Live stylus tracking dot
        if let Some((raw, mapped)) = self.live_tracking {
            let tx = pl + clamp01(raw) * pw;
            let ty = pb - clamp01(mapped) * ph;
            pal.accent.set_cairo(cr, 0.60);
            cr.set_line_width(1.0);
            cr.set_dash(&[3.0, 2.0], 0.0);
            cr.move_to(tx, ty);
            cr.line_to(tx, pb);
            cr.move_to(pl, ty);
            cr.line_to(tx, ty);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);

            cr.arc(tx, ty, 8.0, 0.0, std::f64::consts::TAU);
            pal.accent.set_cairo(cr, 0.22);
            let _ = cr.fill();
            cr.arc(tx, ty, 3.5, 0.0, std::f64::consts::TAU);
            pal.accent.set_cairo(cr, 1.0);
            let _ = cr.fill();
        }

        // Minimal ASCII monospace axis ticks
        cr.select_font_face(
            "monospace",
            cairo::FontSlant::Normal,
            cairo::FontWeight::Normal,
        );
        cr.set_font_size(10.0);
        pal.text_muted.set_cairo(cr, 1.0);
        let draw_tick = |text: &str, x: f64, y: f64, align: u8| {
            if let Ok(ext) = cr.text_extents(text) {
                let dx = match align {
                    2 => x - ext.width() - ext.x_bearing(),
                    1 => x - ext.width() * 0.5 - ext.x_bearing(),
                    _ => x - ext.x_bearing(),
                };
                let dy = y + ext.height() * 0.5;
                cr.move_to(dx, dy);
                let _ = cr.show_text(text);
            }
        };
        draw_tick("0", pl - 5.0, pb, 2);
        draw_tick(".5", pl - 5.0, pt + ph * 0.5, 2);
        draw_tick("1", pl - 5.0, pt + 3.0, 2);
        let by = (h - 9.0).min(pb + 12.0);
        draw_tick("0.0", pl, by, 0);
        draw_tick("0.5", pl + pw * 0.5, by, 1);
        draw_tick("1.0", pr, by, 2);
    }

    fn draw_stroke_segment(
        &self,
        cr: &cairo::Context,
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
            let bw = w0 + (w1 - w0) * t;
            let m = m0 + (m1 - m0) * t;
            match nib {
                Nib::Pencil => {
                    let a = 0.20 + m * 0.72;
                    cr.set_source_rgba(26.0 / 255.0, 26.0 / 255.0, 28.0 / 255.0, a);
                    cr.arc(x, y, bw * 0.5, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                    let raw_g = (x * 12.9898 + y * 78.233).sin() * 43758.5453;
                    let grain = raw_g - raw_g.trunc();
                    if grain.abs() > 0.35 {
                        cr.set_source_rgba(40.0 / 255.0, 40.0 / 255.0, 44.0 / 255.0, a * 0.45);
                        cr.rectangle(x + grain * bw * 0.6, y - grain * bw * 0.5, 1.1, 1.1);
                        let _ = cr.fill();
                    }
                }
                Nib::Ink => {
                    cr.set_source_rgba(12.0 / 255.0, 12.0 / 255.0, 14.0 / 255.0, 0.12);
                    cr.arc(x, y, bw * 0.58, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                    cr.set_source_rgb(13.0 / 255.0, 13.0 / 255.0, 15.0 / 255.0);
                    cr.arc(x, y, bw * 0.48, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
                Nib::Cel => {
                    cr.set_source_rgb(17.0 / 255.0, 17.0 / 255.0, 19.0 / 255.0);
                    cr.arc(x, y, bw * 0.5, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            }
        }
    }

    fn draw_paper(&self, cr: &cairo::Context, width: i32, height: i32) {
        let w = width.max(1) as f64;
        let h = height.max(1) as f64;

        // Pure crisp white paper surface
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let _ = cr.paint();

        // Extremely faint crosshair guide
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.055);
        cr.set_line_width(1.0);
        let mx = (w * 0.5).floor() + 0.5;
        let my = (h * 0.5).floor() + 0.5;
        cr.move_to(0.0, my);
        cr.line_to(w, my);
        cr.move_to(mx, 0.0);
        cr.line_to(mx, h);
        let _ = cr.stroke();

        for s in &self.strokes {
            if s.points.is_empty() {
                continue;
            }
            if s.points.len() == 1 {
                self.draw_stroke_segment(cr, s.points[0], s.points[0], w, h, s.nib);
            } else {
                for i in 1..s.points.len() {
                    self.draw_stroke_segment(cr, s.points[i - 1], s.points[i], w, h, s.nib);
                }
            }
        }
    }

    fn draw_meter(&self, cr: &cairo::Context, width: i32, height: i32) {
        let w = width.max(1) as f64;
        let h = height.max(1) as f64;
        let pal = self.pal;
        pal.surface_canvas.set_cairo(cr, 1.0);
        let _ = cr.paint();
        pal.control_border.set_cairo(cr, 1.0);
        cr.set_line_width(1.0);
        cr.rectangle(0.5, 0.5, (w - 1.0).max(1.0), (h - 1.0).max(1.0));
        let _ = cr.stroke();

        let inner_w = (w - 4.0).max(1.0);
        pal.text_muted.set_cairo(cr, 1.0);
        cr.rectangle(2.0, 2.0, inner_w * clamp01(self.tel_raw), 3.0);
        let _ = cr.fill();

        pal.accent.set_cairo(cr, 1.0);
        cr.rectangle(2.0, 7.0, inner_w * clamp01(self.tel_mapped), 3.0);
        let _ = cr.fill();

        pal.divider.set_cairo(cr, 1.0);
        let mid = (w * 0.5).floor() + 0.5;
        cr.move_to(mid, 1.0);
        cr.line_to(mid, h - 1.0);
        let _ = cr.stroke();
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
}

fn controller_event_is_stylus(ctrl: &impl IsA<gtk::EventController>) -> bool {
    ctrl.current_event()
        .is_some_and(|ev| ev.device_tool().is_some())
}

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    let state = Rc::new(RefCell::new(LabState::new()));
    install_or_update_css(state.borrow().pal);

    // Outer 50/50 horizontal container (fixed height 266)
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("misa-plab");
    root.set_hexpand(true);
    root.set_size_request(-1, 266);

    let left_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left_pane.set_hexpand(true);
    let right_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right_pane.set_hexpand(true);

    // Keep exact 50/50 width using SizeGroup
    let half_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    half_group.add_widget(&left_pane);
    half_group.add_widget(&right_pane);

    let center_sep = gtk::Box::new(gtk::Orientation::Vertical, 0);
    center_sep.add_css_class("misa-plab-sep");

    root.append(&left_pane);
    root.append(&center_sep);
    root.append(&right_pane);

    // --- LEFT PANE ---
    let left_head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    left_head.add_css_class("misa-plab-head");
    let title_curve = gtk::Label::new(None);
    title_curve.add_css_class("misa-plab-title");
    title_curve.set_halign(gtk::Align::Start);
    title_curve.set_hexpand(true);
    let gamma_badge = gtk::Label::new(Some("γ 1.00")); // bern-ignore-l10n
    gamma_badge.add_css_class("misa-plab-badge");
    gamma_badge.set_valign(gtk::Align::Center);
    let reset_btn = gtk::Button::with_label("↺");
    reset_btn.add_css_class("misa-plab-icon");
    reset_btn.set_focus_on_click(false);
    reset_btn.set_valign(gtk::Align::Center);
    left_head.append(&title_curve);
    left_head.append(&gamma_badge);
    left_head.append(&reset_btn);

    let left_sep_top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    left_sep_top.add_css_class("misa-plab-sep");

    let curve_area = gtk::DrawingArea::new();
    curve_area.set_hexpand(true);
    curve_area.set_vexpand(true);
    curve_area.set_content_height(200);
    curve_area.set_cursor_from_name(Some("crosshair"));

    let left_sep_bot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    left_sep_bot.add_css_class("misa-plab-sep");

    let preset_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    preset_bar.add_css_class("misa-plab-foot");
    preset_bar.set_homogeneous(false);
    let preset_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let mut preset_btns = Vec::with_capacity(4);
    for i in 0..4 {
        let btn = gtk::Button::new();
        btn.add_css_class("misa-plab-preset");
        btn.set_hexpand(true);
        btn.set_focus_on_click(false);
        preset_group.add_widget(&btn);
        preset_bar.append(&btn);
        preset_btns.push(btn);
        if i < 3 {
            let sep = gtk::Box::new(gtk::Orientation::Vertical, 0);
            sep.add_css_class("misa-plab-sep");
            preset_bar.append(&sep);
        }
    }

    left_pane.append(&left_head);
    left_pane.append(&left_sep_top);
    left_pane.append(&curve_area);
    left_pane.append(&left_sep_bot);
    left_pane.append(&preset_bar);

    // --- RIGHT PANE ---
    let right_head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    right_head.add_css_class("misa-plab-head");
    let nib_seg = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    nib_seg.add_css_class("misa-plab-seg");
    nib_seg.set_valign(gtk::Align::Center);
    let mut nib_btns = Vec::with_capacity(3);
    for i in 0..3 {
        let btn = gtk::Button::new();
        btn.add_css_class("misa-plab-nib");
        btn.set_focus_on_click(false);
        nib_seg.append(&btn);
        nib_btns.push(btn);
        if i < 2 {
            let sep = gtk::Box::new(gtk::Orientation::Vertical, 0);
            sep.add_css_class("misa-plab-sep");
            nib_seg.append(&sep);
        }
    }
    let right_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    right_spacer.set_hexpand(true);
    let redraw_btn = gtk::Button::new();
    redraw_btn.add_css_class("misa-plab-btn");
    redraw_btn.set_focus_on_click(false);
    redraw_btn.set_valign(gtk::Align::Center);
    let clear_btn = gtk::Button::new();
    clear_btn.add_css_class("misa-plab-btn");
    clear_btn.set_focus_on_click(false);
    clear_btn.set_valign(gtk::Align::Center);
    right_head.append(&nib_seg);
    right_head.append(&right_spacer);
    right_head.append(&redraw_btn);
    right_head.append(&clear_btn);

    let right_sep_top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    right_sep_top.add_css_class("misa-plab-sep");

    let paper_area = gtk::DrawingArea::new();
    paper_area.set_hexpand(true);
    paper_area.set_vexpand(true);
    paper_area.set_content_height(200);
    paper_area.set_cursor_from_name(Some("crosshair"));

    let right_sep_bot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    right_sep_bot.add_css_class("misa-plab-sep");

    let tel_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tel_bar.add_css_class("misa-plab-foot");
    tel_bar.set_margin_start(0);
    let meter_area = gtk::DrawingArea::new();
    meter_area.set_content_width(36);
    meter_area.set_content_height(12);
    meter_area.set_valign(gtk::Align::Center);
    meter_area.set_margin_start(8);
    let tel_left = gtk::Label::new(None);
    tel_left.add_css_class("misa-plab-tel");
    tel_left.set_halign(gtk::Align::Start);
    tel_left.set_hexpand(true);
    tel_left.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let tel_right = gtk::Label::new(None);
    tel_right.add_css_class("misa-plab-tel");
    tel_right.set_halign(gtk::Align::End);
    tel_right.set_margin_end(8);
    tel_bar.append(&meter_area);
    tel_bar.append(&tel_left);
    tel_bar.append(&tel_right);

    right_pane.append(&right_head);
    right_pane.append(&right_sep_top);
    right_pane.append(&paper_area);
    right_pane.append(&right_sep_bot);
    right_pane.append(&tel_bar);

    // Helper closure to refresh labels, preset highlights, meter & drawings
    let refresh_ui: Rc<dyn Fn()> = {
        let state = state.clone();
        let gamma_badge = gamma_badge.clone();
        let preset_btns = preset_btns.clone();
        let nib_btns = nib_btns.clone();
        let tel_left = tel_left.clone();
        let tel_right = tel_right.clone();
        let meter_area = meter_area.clone();
        let curve_area = curve_area.clone();
        let paper_area = paper_area.clone();
        Rc::new(move || {
            let st = state.borrow();
            gamma_badge.set_text(&format!("γ {:.2}", st.gamma));
            for (i, btn) in preset_btns.iter().enumerate() {
                if (st.gamma - PRESETS[i]).abs() < 0.03 {
                    btn.add_css_class("active");
                } else {
                    btn.remove_css_class("active");
                }
            }
            for (i, btn) in nib_btns.iter().enumerate() {
                if st.selected_nib as usize == i {
                    btn.add_css_class("active");
                } else {
                    btn.remove_css_class("active");
                }
            }
            tel_left.set_text(&st.telemetry_left_str());
            tel_right.set_text(&st.telemetry_right_str());
            drop(st);
            meter_area.queue_draw();
            curve_area.queue_draw();
            paper_area.queue_draw();
        })
    };

    // Draw callbacks
    {
        let state = state.clone();
        curve_area.set_draw_func(move |_, cr, w, h| state.borrow().draw_curve(cr, w, h));
    }
    {
        let state = state.clone();
        paper_area.set_draw_func(move |_, cr, w, h| state.borrow().draw_paper(cr, w, h));
    }
    {
        let state = state.clone();
        meter_area.set_draw_func(move |_, cr, w, h| state.borrow().draw_meter(cr, w, h));
    }

    // Reset button
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let set_gamma = actions.set_curve_gamma.clone();
        reset_btn.connect_clicked(move |_| {
            let dispatch = state.borrow_mut().prepare_gamma_dispatch(1.00, true);
            if let Some(g) = dispatch {
                (set_gamma)(g);
            }
            refresh();
        });
    }

    // Preset buttons
    for (i, btn) in preset_btns.iter().enumerate() {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let set_gamma = actions.set_curve_gamma.clone();
        let pg = PRESETS[i];
        btn.connect_clicked(move |_| {
            let dispatch = state.borrow_mut().prepare_gamma_dispatch(pg, true);
            if let Some(g) = dispatch {
                (set_gamma)(g);
            }
            refresh();
        });
    }

    // Nib buttons
    for (i, btn) in nib_btns.iter().enumerate() {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let nib = match i {
            0 => Nib::Pencil,
            1 => Nib::Cel,
            _ => Nib::Ink,
        };
        btn.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
                st.selected_nib = nib;
                if st.strokes.len() == 1 && st.strokes[0].is_demo {
                    st.strokes[0].nib = nib;
                }
                let raw = st.tel_raw;
                let tilt = st.tel_tilt_deg;
                st.recompute_telemetry(raw, tilt);
            }
            refresh();
        });
    }

    // Redraw & Clear buttons
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        redraw_btn.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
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
            refresh();
        });
    }
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        clear_btn.connect_clicked(move |_| {
            {
                let mut st = state.borrow_mut();
                st.strokes.clear();
                st.active_stroke = None;
                st.live_tracking = None;
                st.recompute_telemetry(0.0, 0.0);
            }
            refresh();
        });
    }

    // Curve drag & scroll & hover
    let curve_drag = gtk::GestureDrag::new();
    curve_drag.set_button(1);
    {
        let state = state.clone();
        let area_c = curve_area.clone();
        let refresh = refresh_ui.clone();
        let set_gamma = actions.set_curve_gamma.clone();
        curve_drag.connect_drag_begin(move |_, sx, sy| {
            let dispatch = {
                let mut st = state.borrow_mut();
                st.dragging_curve = true;
                st.curve_drag_start = (sx, sy);
                let g = LabState::gamma_from_point(
                    sx,
                    sy,
                    area_c.width() as f64,
                    area_c.height() as f64,
                );
                st.prepare_gamma_dispatch(g, false)
            };
            if let Some(g) = dispatch {
                (set_gamma)(g);
            }
            refresh();
        });
    }
    {
        let state = state.clone();
        let area_c = curve_area.clone();
        let refresh = refresh_ui.clone();
        let set_gamma = actions.set_curve_gamma.clone();
        curve_drag.connect_drag_update(move |_, ox, oy| {
            let dispatch = {
                let mut st = state.borrow_mut();
                let (sx, sy) = st.curve_drag_start;
                let g = LabState::gamma_from_point(
                    sx + ox,
                    sy + oy,
                    area_c.width() as f64,
                    area_c.height() as f64,
                );
                st.prepare_gamma_dispatch(g, false)
            };
            if let Some(g) = dispatch {
                (set_gamma)(g);
            }
            refresh();
        });
    }
    {
        let state = state.clone();
        let area_c = curve_area.clone();
        let refresh = refresh_ui.clone();
        let set_gamma = actions.set_curve_gamma.clone();
        curve_drag.connect_drag_end(move |_, ox, oy| {
            let dispatch = {
                let mut st = state.borrow_mut();
                st.dragging_curve = false;
                let (sx, sy) = st.curve_drag_start;
                let g = LabState::gamma_from_point(
                    sx + ox,
                    sy + oy,
                    area_c.width() as f64,
                    area_c.height() as f64,
                );
                st.prepare_gamma_dispatch(g, true)
            };
            if let Some(g) = dispatch {
                (set_gamma)(g);
            }
            refresh();
        });
    }
    curve_area.add_controller(curve_drag);

    let curve_scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let set_gamma = actions.set_curve_gamma.clone();
        curve_scroll.connect_scroll(move |_, _dx, dy| {
            let step = if dy < 0.0 { -0.05 } else { 0.05 };
            let dispatch = {
                let mut st = state.borrow_mut();
                let next = st.gamma + step;
                st.prepare_gamma_dispatch(next, true)
            };
            if let Some(g) = dispatch {
                (set_gamma)(g);
            }
            refresh();
            glib::Propagation::Stop
        });
    }
    curve_area.add_controller(curve_scroll);

    let curve_motion = gtk::EventControllerMotion::new();
    {
        let state = state.clone();
        let area_c = curve_area.clone();
        curve_motion.connect_enter(move |_, _, _| {
            state.borrow_mut().hovering_curve = true;
            area_c.queue_draw();
        });
    }
    {
        let state = state.clone();
        let area_c = curve_area.clone();
        curve_motion.connect_leave(move |_| {
            state.borrow_mut().hovering_curve = false;
            area_c.queue_draw();
        });
    }
    curve_area.add_controller(curve_motion);

    // Paper hardware stylus controller (`GestureStylus`)
    let stylus = gtk::GestureStylus::new();
    {
        let state = state.clone();
        let paper_c = paper_area.clone();
        let refresh = refresh_ui.clone();
        let set_diag = actions.set_diag_entry.clone();
        stylus.connect_down(move |g, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            let diag = {
                let mut st = state.borrow_mut();
                st.stylus_active = true;
                let w = (paper_c.width() as f64).max(1.0);
                let h = (paper_c.height() as f64).max(1.0);
                let raw = g
                    .axis(gdk::AxisUse::Pressure)
                    .unwrap_or(0.25)
                    .clamp(0.01, 1.0);
                let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0) * 60.0;
                let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0) * 60.0;
                let tilt_deg = tx.hypot(ty).clamp(0.0, 90.0);
                let mapped = map_pressure(raw, st.gamma, st.pressure_enabled);
                let nib = st.selected_nib;
                st.strokes.push(Stroke {
                    nib,
                    is_demo: false,
                    points: vec![StrokePoint {
                        nx: (x / w).clamp(0.0, 1.0),
                        ny: (y / h).clamp(0.0, 1.0),
                        raw,
                        tilt_deg,
                    }],
                });
                st.active_stroke = Some(st.strokes.len() - 1);
                st.last_paper_pos = (x, y);
                st.peak_raw = raw;
                st.peak_tilt_deg = tilt_deg;
                st.live_tracking = Some((raw, mapped));
                st.recompute_telemetry(raw, tilt_deg);
                LabState::diag_string("DOWN", x, y, raw, mapped, tilt_deg)
            };
            (set_diag)(diag);
            refresh();
        });
    }
    {
        let state = state.clone();
        let paper_c = paper_area.clone();
        let refresh = refresh_ui.clone();
        stylus.connect_motion(move |g, x, y| {
            let updated = {
                let mut st = state.borrow_mut();
                if !st.stylus_active {
                    false
                } else if let Some(idx) = st.active_stroke {
                    let dist = (x - st.last_paper_pos.0).hypot(y - st.last_paper_pos.1);
                    let raw = g
                        .axis(gdk::AxisUse::Pressure)
                        .filter(|p| p.is_finite())
                        .unwrap_or(st.tel_raw)
                        .clamp(0.0, 1.0);
                    if dist < 1.2 && raw == st.tel_raw {
                        false
                    } else {
                        let w = (paper_c.width() as f64).max(1.0);
                        let h = (paper_c.height() as f64).max(1.0);
                        let tx = g.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0).clamp(-1.0, 1.0) * 60.0;
                        let ty = g.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0).clamp(-1.0, 1.0) * 60.0;
                        let tilt_deg = tx.hypot(ty).clamp(0.0, 90.0);
                        let mapped = map_pressure(raw, st.gamma, st.pressure_enabled);
                        if let Some(stroke) = st.strokes.get_mut(idx) {
                            stroke.points.push(StrokePoint {
                                nx: (x / w).clamp(0.0, 1.0),
                                ny: (y / h).clamp(0.0, 1.0),
                                raw,
                                tilt_deg,
                            });
                        }
                        if raw > st.peak_raw {
                            st.peak_raw = raw;
                            st.peak_tilt_deg = tilt_deg;
                        }
                        st.last_paper_pos = (x, y);
                        st.live_tracking = Some((raw, mapped));
                        st.recompute_telemetry(raw, tilt_deg);
                        true
                    }
                } else {
                    false
                }
            };
            if updated {
                refresh();
            }
        });
    }
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let set_diag = actions.set_diag_entry.clone();
        stylus.connect_up(move |_, x, y| {
            let diag = {
                let mut st = state.borrow_mut();
                if !st.stylus_active {
                    None
                } else {
                    st.stylus_active = false;
                    st.active_stroke = None;
                    st.live_tracking = None;
                    let peak_m = map_pressure(st.peak_raw, st.gamma, st.pressure_enabled);
                    let d =
                        LabState::diag_string("UP", x, y, st.peak_raw, peak_m, st.peak_tilt_deg);
                    let pr = st.peak_raw;
                    let pt = st.peak_tilt_deg;
                    st.recompute_telemetry(pr, pt);
                    Some(d)
                }
            };
            if let Some(d) = diag {
                (set_diag)(d);
                refresh();
            }
        });
    }
    paper_area.add_controller(stylus);

    // Paper mouse / trackpad controller (`GestureDrag`, mutually exclusive with stylus)
    let paper_drag = gtk::GestureDrag::new();
    paper_drag.set_button(1);
    {
        let state = state.clone();
        let paper_c = paper_area.clone();
        let refresh = refresh_ui.clone();
        let set_diag = actions.set_diag_entry.clone();
        paper_drag.connect_drag_begin(move |g, sx, sy| {
            if controller_event_is_stylus(g) {
                return;
            }
            let diag = {
                let mut st = state.borrow_mut();
                if st.stylus_active {
                    None
                } else {
                    let now = Instant::now();
                    st.mouse_active = true;
                    st.mouse_drag_start = (sx, sy);
                    st.stroke_start = Some(now);
                    st.last_point_time = Some(now);
                    st.last_paper_pos = (sx, sy);
                    st.sim_smooth_pressure = 0.16;
                    let source = g.current_event_device().map(|d| d.source());
                    let touch = source == Some(gdk::InputSource::Touchscreen)
                        || g.current_event()
                            .is_some_and(|ev| ev.event_type() == gdk::EventType::TouchBegin);
                    st.drag_input
                        .begin(touch, source == Some(gdk::InputSource::Pen));
                    let initial = if !st.pressure_enabled && !st.simulate_pressure {
                        1.0
                    } else {
                        0.18
                    };
                    let (raw, tilt_deg) = st.drag_axes(g).unwrap_or((initial, 0.0));
                    let mapped = map_pressure(raw, st.gamma, st.pressure_enabled);
                    let w = (paper_c.width() as f64).max(1.0);
                    let h = (paper_c.height() as f64).max(1.0);
                    let nib = st.selected_nib;
                    st.strokes.push(Stroke {
                        nib,
                        is_demo: false,
                        points: vec![StrokePoint {
                            nx: (sx / w).clamp(0.0, 1.0),
                            ny: (sy / h).clamp(0.0, 1.0),
                            raw,
                            tilt_deg,
                        }],
                    });
                    st.active_stroke = Some(st.strokes.len() - 1);
                    st.peak_raw = raw;
                    st.peak_tilt_deg = tilt_deg;
                    st.live_tracking = Some((raw, mapped));
                    st.recompute_telemetry(raw, tilt_deg);
                    Some(LabState::diag_string("DOWN", sx, sy, raw, mapped, tilt_deg))
                }
            };
            if let Some(d) = diag {
                (set_diag)(d);
                refresh();
            }
        });
    }
    {
        let state = state.clone();
        let paper_c = paper_area.clone();
        let refresh = refresh_ui.clone();
        paper_drag.connect_drag_update(move |g, ox, oy| {
            let updated = {
                let mut st = state.borrow_mut();
                if !st.mouse_active {
                    false
                } else if let Some(idx) = st.active_stroke {
                    let x = st.mouse_drag_start.0 + ox;
                    let y = st.mouse_drag_start.1 + oy;
                    let dist = (x - st.last_paper_pos.0).hypot(y - st.last_paper_pos.1);
                    let axes = st.drag_axes(g);
                    if dist < 1.2 && axes.is_none_or(|(raw, _)| raw == st.tel_raw) {
                        false
                    } else {
                        let now = Instant::now();
                        let dt_ms = st
                            .last_point_time
                            .map(|t| now.duration_since(t).as_secs_f64() * 1000.0)
                            .unwrap_or(8.0);
                        let tilt_deg = axes.map_or(0.0, |(_, tilt)| tilt);
                        let raw = if let Some((raw, _)) = axes {
                            raw
                        } else if !st.pressure_enabled && !st.simulate_pressure {
                            1.0
                        } else {
                            let speed = dist / dt_ms.max(8.0);
                            let elapsed_ms = st
                                .stroke_start
                                .map(|t| now.duration_since(t).as_secs_f64() * 1000.0)
                                .unwrap_or(16.0);
                            let ramp_in = (elapsed_ms / 110.0).min(1.0);
                            let k = if st.simulate_pressure { 1.55 } else { 1.05 };
                            let speed_factor = (-speed * k).exp();
                            let target = ((0.18 + 0.78 * speed_factor) * (0.35 + 0.65 * ramp_in))
                                .clamp(0.08, 0.96);
                            st.sim_smooth_pressure = st.sim_smooth_pressure * 0.65 + target * 0.35;
                            st.sim_smooth_pressure
                        };
                        let mapped = map_pressure(raw, st.gamma, st.pressure_enabled);
                        let w = (paper_c.width() as f64).max(1.0);
                        let h = (paper_c.height() as f64).max(1.0);
                        if let Some(stroke) = st.strokes.get_mut(idx) {
                            stroke.points.push(StrokePoint {
                                nx: (x / w).clamp(0.0, 1.0),
                                ny: (y / h).clamp(0.0, 1.0),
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
                refresh();
            }
        });
    }
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let set_diag = actions.set_diag_entry.clone();
        paper_drag.connect_drag_end(move |_, ox, oy| {
            let diag = {
                let mut st = state.borrow_mut();
                if !st.mouse_active {
                    None
                } else {
                    let x = st.mouse_drag_start.0 + ox;
                    let y = st.mouse_drag_start.1 + oy;
                    st.mouse_active = false;
                    st.active_stroke = None;
                    st.live_tracking = None;
                    let peak_m = map_pressure(st.peak_raw, st.gamma, st.pressure_enabled);
                    let tilt_deg = st.peak_tilt_deg;
                    let d = LabState::diag_string("UP", x, y, st.peak_raw, peak_m, tilt_deg);
                    let pr = st.peak_raw;
                    st.recompute_telemetry(pr, tilt_deg);
                    Some(d)
                }
            };
            if let Some(d) = diag {
                (set_diag)(d);
                refresh();
            }
        });
    }
    paper_area.add_controller(paper_drag);

    // Reactive synchronization with Bern props & theme
    {
        let state = state.clone();
        let refresh = refresh_ui.clone();
        let left_pane = left_pane.clone();
        let title_curve = title_curve.clone();
        let preset_btns = preset_btns.clone();
        let nib_btns = nib_btns.clone();
        let redraw_btn = redraw_btn.clone();
        let clear_btn = clear_btn.clone();
        bern_gtk::reactive::effect(move || {
            let is_dark = theme.is_dark();
            let p_enabled = (props.pressure_enabled)();
            let sim_p = (props.simulate_pressure)();
            let brightness = (props.dark_brightness)();
            let incoming_gamma = snap_gamma((props.curve_gamma)());

            let t_curve = (props.title_curve)();
            let t_pencil = (props.brush_pencil)();
            let t_cel = (props.brush_cel)();
            let t_ink = (props.brush_ink)();
            let t_redraw = (props.btn_redraw)();
            let t_clear = (props.btn_clear)();
            let t_plight = (props.preset_light)();
            let t_plin = (props.preset_linear)();
            let t_pheavy = (props.preset_heavy)();
            let t_phard = (props.preset_hard)();
            let t_raw = (props.lbl_raw)();
            let t_mapped = (props.lbl_mapped)();
            let t_width = (props.lbl_width)();
            let t_tilt = (props.lbl_tilt)();

            let pal = Palette::resolve(is_dark, brightness);
            install_or_update_css(pal);

            if p_enabled {
                left_pane.remove_css_class("misa-plab-dim");
            } else {
                left_pane.add_css_class("misa-plab-dim");
            }

            title_curve.set_text(&t_curve);
            nib_btns[0].set_label(&t_pencil);
            nib_btns[1].set_label(&t_cel);
            nib_btns[2].set_label(&t_ink);
            redraw_btn.set_label(&t_redraw);
            clear_btn.set_label(&t_clear);
            preset_btns[0].set_label(&format!("{} 0.65", t_plight));
            preset_btns[1].set_label(&format!("{} 1.00", t_plin));
            preset_btns[2].set_label(&format!("{} 1.55", t_pheavy));
            preset_btns[3].set_label(&format!("{} 2.20", t_phard));

            {
                let mut st = state.borrow_mut();
                st.is_dark = is_dark;
                st.dark_brightness = brightness;
                st.pressure_enabled = p_enabled;
                st.simulate_pressure = sim_p;
                st.pal = pal;
                st.lbl_raw = t_raw;
                st.lbl_mapped = t_mapped;
                st.lbl_width = t_width;
                st.lbl_tilt = t_tilt;
                if !st.dragging_curve && (incoming_gamma - st.gamma).abs() > 1e-4 {
                    st.gamma = incoming_gamma;
                    st.last_dispatched_gamma = incoming_gamma;
                }
                let raw = st.tel_raw;
                let tilt = st.tel_tilt_deg;
                st.recompute_telemetry(raw, tilt);
            }
            refresh();
        });
    }

    root
}
