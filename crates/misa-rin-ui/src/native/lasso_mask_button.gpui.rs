// Co-located GPUI native single Lasso Mask Toggle Switch (`id: lasso_mask_button`).
// Single 112×28 switch matching `streamline_button`'s face with an animated freehand lasso loop
// whose translucent purple mask fill fades in/out over 115ms cubic ease-out.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use std::cell::RefCell;
use std::f64::consts::TAU;
use std::time::Instant;

const WIDTH: f32 = 112.0;
const ANIM_DURATION_SECS: f64 = 0.115;

#[derive(Default)]
struct SwitchAnim {
    target: Option<bool>,
    from: f64,
    to: f64,
    progress: f64,
    start: Option<Instant>,
}

impl SwitchAnim {
    fn sync(&mut self, on: bool) {
        let end = if on { 1.0 } else { 0.0 };
        match self.target {
            None => {
                self.target = Some(on);
                self.from = end;
                self.to = end;
                self.progress = end;
                self.start = None;
            }
            Some(prev) if prev != on => {
                self.target = Some(on);
                self.from = self.progress;
                self.to = end;
                self.start = Some(Instant::now());
            }
            Some(_) => {}
        }
    }

    fn sample(&mut self) -> (f64, bool) {
        let Some(start) = self.start else {
            return (self.progress, false);
        };
        let u = (start.elapsed().as_secs_f64() / ANIM_DURATION_SECS).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - u).powi(3);
        self.progress = self.from + (self.to - self.from) * eased;
        if u >= 1.0 {
            self.progress = self.to;
            self.start = None;
            (self.progress, false)
        } else {
            (self.progress, true)
        }
    }
}

thread_local! {
    static ANIM_STATE: RefCell<SwitchAnim> = RefCell::new(SwitchAnim::default());
}

fn mix(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    gpui::Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

struct SwitchTooltipView {
    title: String,
    hint: String,
    theme: Theme,
}

impl gpui::Render for SwitchTooltipView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        bern_gpui::native_tooltip_card(
            self.title.clone(),
            self.hint.clone(),
            self.theme.popup_surface,
            self.theme.popup_border,
            self.theme.text_primary,
            self.theme.text_secondary,
        )
    }
}

fn paint_mask_preview(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    t: f64,
    width: f64,
    theme: Theme,
) {
    let bw = f32::from(bounds.size.width) as f64;
    let bh = f32::from(bounds.size.height) as f64;
    let ox = f32::from(bounds.origin.x) as f64 + (bw - width) * 0.5;
    let oy = f32::from(bounds.origin.y) as f64 + (bh - 28.0) * 0.5;

    let cx = ox + width - 48.0;
    let cy = oy + 14.0;
    let mut pts = [(0.0_f64, 0.0_f64); 32];
    for (i, slot) in pts.iter_mut().enumerate() {
        let a = (i as f64 / 32.0) * TAU;
        let wobble = 1.0 + 0.10 * (2.0 * a + 0.6).sin() - 0.08 * (3.0 * a - 0.4).cos();
        *slot = (cx + 14.5 * wobble * a.cos(), cy + 7.4 * wobble * a.sin());
    }

    if t > 0.01 {
        let mut fill_builder = gpui::PathBuilder::fill();
        for (i, &(x, y)) in pts.iter().enumerate() {
            let p = gpui::point(gpui::px(x as f32), gpui::px(y as f32));
            if i == 0 {
                fill_builder.move_to(p);
            } else {
                fill_builder.line_to(p);
            }
        }
        fill_builder.close();
        if let Ok(path) = fill_builder.build() {
            window.paint_path(
                path,
                gpui::Rgba {
                    r: 138.0 / 255.0,
                    g: 43.0 / 255.0,
                    b: 226.0 / 255.0,
                    a: (0.48 * t) as f32,
                },
            );
        }
    }

    // Dashed marching-ants loop around the freehand contour.
    let dash_on = 3.0_f64;
    let dash_off = 2.5_f64;
    let period = dash_on + dash_off;
    let mut stroke_builder = gpui::PathBuilder::stroke(gpui::px(1.25));
    let mut dist = 0.0_f64;
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        let seg_len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        if seg_len < 1e-6 {
            continue;
        }
        let mut pos = 0.0_f64;
        while pos < seg_len {
            let phase = (dist + pos) % period;
            if phase < dash_on {
                let rem = (dash_on - phase).min(seg_len - pos);
                let u0 = pos / seg_len;
                let u1 = (pos + rem) / seg_len;
                stroke_builder.move_to(gpui::point(
                    gpui::px((x0 + (x1 - x0) * u0) as f32),
                    gpui::px((y0 + (y1 - y0) * u0) as f32),
                ));
                stroke_builder.line_to(gpui::point(
                    gpui::px((x0 + (x1 - x0) * u1) as f32),
                    gpui::px((y0 + (y1 - y0) * u1) as f32),
                ));
                pos += rem + 1e-4;
            } else {
                pos += (period - phase).min(seg_len - pos) + 1e-4;
            }
        }
        dist += seg_len;
    }
    if let Ok(path) = stroke_builder.build() {
        let mut ink = theme.text_primary;
        ink.a *= 0.72 + 0.28 * t as f32;
        window.paint_path(path, ink);
    }

    // Vertical divider before the On/Off status column
    let div_bounds = gpui::Bounds {
        origin: gpui::point(
            gpui::px((ox + width - 24.0) as f32),
            gpui::px((oy + 5.0) as f32),
        ),
        size: gpui::size(gpui::px(1.0), gpui::px(18.0)),
    };
    window.paint_quad(gpui::fill(div_bounds, theme.border));
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl gpui::IntoElement {
    let on = props.mask_enabled;
    ANIM_STATE.with(|cell| cell.borrow_mut().sync(on));

    let width_f64 = f64::from(WIDTH);
    let preview_canvas = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (t, running) = ANIM_STATE.with(|cell| cell.borrow_mut().sample());
            paint_mask_preview(window, bounds, t, width_f64, theme);
            if running {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full();

    let status_text = if on { props.on_text } else { props.off_text };
    let title = props.mask_enabled_label;
    let hint = props.hint;
    let set = actions.set_mask_enabled;
    let bg = mix(theme.surface, theme.border, 0.24);
    let hover_bg = mix(theme.surface, theme.border, 0.46);
    let active_bg = mix(theme.surface, theme.border, 0.60);
    let mut status_color = theme.text_primary;
    if !on {
        status_color.a *= 0.8;
    }

    gpui::div()
        .id("misa-lasso-mask-toggle-switch")
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w(gpui::px(WIDTH))
        .h(gpui::px(28.0))
        .rounded(gpui::px(2.0))
        .bg(bg)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(theme.text_secondary))
        .active(move |s| s.bg(active_bg).border_color(theme.text_primary))
        .on_click(move |_, _, _| {
            (set)(!on);
        })
        .when(bern_gpui::tooltips_enabled(), move |el| {
            el.tooltip(move |_, cx| {
                let title = title.clone();
                let hint = hint.clone();
                cx.new(move |_| SwitchTooltipView { title, hint, theme })
                    .into()
            })
        })
        .child(preview_canvas)
        .child(
            gpui::div()
                .pl(gpui::px(5.0))
                .text_size(gpui::px(12.0))
                .text_color(theme.text_primary)
                .whitespace_nowrap()
                .child(props.caption),
        )
        .child(
            gpui::div()
                .flex()
                .items_center()
                .justify_center()
                .w(gpui::px(22.0))
                .h_full()
                .text_size(gpui::px(12.0))
                .text_color(status_color)
                .whitespace_nowrap()
                .child(status_text),
        )
}
