// Co-located GPUI native Streamline & Virtual Pressure Dual Switch (`id: streamline_button`).
// Side-by-side 106px + 6px + 130px × 28px switches with parametric GPUI `PathBuilder`
// stroke previews and 115ms cubic ease-out animation.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Instant;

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

#[derive(Default)]
struct DualAnimState {
    streamline: SwitchAnim,
    pressure: SwitchAnim,
}

thread_local! {
    static ANIM_STATE: RefCell<DualAnimState> = RefCell::new(DualAnimState::default());
}

fn gray(v: u8) -> gpui::Rgba {
    let f = f32::from(v) / 255.0;
    gpui::Rgba {
        r: f,
        g: f,
        b: f,
        a: 1.0,
    }
}

struct SwitchTooltipView {
    title: String,
    hint: String,
    theme: Theme,
}

impl gpui::Render for SwitchTooltipView {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        let bg = if self.theme.dark {
            gpui::rgba(0x2b2b_2fff)
        } else {
            gpui::rgba(0xf8f8_faff)
        };
        gpui::div()
            .occlude()
            .flex()
            .flex_col()
            .gap(gpui::px(4.0))
            .w(gpui::px(268.0))
            .px(gpui::px(10.0))
            .py(gpui::px(8.0))
            .rounded(gpui::px(8.0))
            .bg(bg)
            .border_1()
            .border_color(self.theme.border)
            .shadow_md()
            .child(
                gpui::div()
                    .w_full()
                    .min_w(gpui::px(0.0))
                    .text_size(gpui::px(12.0))
                    .line_height(gpui::px(16.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(self.theme.text_primary)
                    .child(self.title.clone()),
            )
            .child(
                gpui::div()
                    .w_full()
                    .min_w(gpui::px(0.0))
                    .text_size(gpui::px(11.5))
                    .line_height(gpui::px(16.0))
                    .text_color(self.theme.text_secondary)
                    .child(self.hint.clone()),
            )
    }
}

fn paint_stroke_preview(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    t: f64,
    pressure: bool,
    width: f64,
    dark: bool,
) {
    let bw = f32::from(bounds.size.width) as f64;
    let bh = f32::from(bounds.size.height) as f64;
    let ox = f32::from(bounds.origin.x) as f64 + (bw - width) * 0.5;
    let oy = f32::from(bounds.origin.y) as f64 + (bh - 28.0) * 0.5;

    let mut lower = [(0.0_f32, 0.0_f32); 57];
    let mut builder = gpui::PathBuilder::fill();
    for (i, bottom) in lower.iter_mut().enumerate() {
        let u = i as f64 / 56.0;
        let env = (PI * u).sin();
        let x = ox + width - 67.0 + 38.0 * u;
        let (y, r) = if pressure {
            (17.0 - 6.0 * u, 1.5 * (1.0 - t) + 3.5 * t * env)
        } else {
            (
                14.0 - 3.9 * (2.0 * PI * u).sin()
                    + 2.55 * (1.0 - t) * env * (9.0 * PI * u).sin(),
                0.5 + 1.1 * env * (0.65 + 0.35 * t),
            )
        };
        let top_pt = gpui::point(gpui::px(x as f32), gpui::px((oy + y - r) as f32));
        if i == 0 {
            builder.move_to(top_pt);
        } else {
            builder.line_to(top_pt);
        }
        *bottom = (x as f32, (oy + y + r) as f32);
    }
    for (x, y) in lower.into_iter().rev() {
        builder.line_to(gpui::point(gpui::px(x), gpui::px(y)));
    }
    builder.close();
    if let Ok(path) = builder.build() {
        let tone = if dark {
            (150.0 + 82.0 * t).round().clamp(0.0, 255.0) as u8
        } else {
            (120.0 - 82.0 * t).round().clamp(0.0, 255.0) as u8
        };
        window.paint_path(path, gray(tone));
    }

    // Vertical divider before the On/Off status column
    let div_bounds = gpui::Bounds {
        origin: gpui::point(
            gpui::px((ox + width - 24.0) as f32),
            gpui::px((oy + 5.0) as f32),
        ),
        size: gpui::size(gpui::px(1.0), gpui::px(18.0)),
    };
    window.paint_quad(gpui::fill(div_bounds, if dark { gray(0x52) } else { gray(0xc4) }));
}

#[allow(clippy::too_many_arguments)]
fn stroke_switch(
    id: &'static str,
    width: f32,
    pressure: bool,
    on: bool,
    title: String,
    caption: String,
    hint: String,
    on_text: String,
    off_text: String,
    set: Rc<dyn Fn(bool)>,
    theme: Theme,
) -> impl gpui::IntoElement {
    ANIM_STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        if pressure {
            st.pressure.sync(on);
        } else {
            st.streamline.sync(on);
        }
    });

    let width_f64 = f64::from(width);
    let dark = theme.dark;
    let preview_canvas = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (t, running) = ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                if pressure {
                    st.pressure.sample()
                } else {
                    st.streamline.sample()
                }
            });
            paint_stroke_preview(window, bounds, t, pressure, width_f64, dark);
            if running {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full();

    let status_text = if on { on_text } else { off_text };
    let (bg, border, hover_bg, hover_border, active_bg, active_border, caption_color, status_color) =
        if dark {
            (
                gray(0x28),
                gray(0x56),
                gray(0x30),
                gray(0x8c),
                gray(0x39),
                gray(0xec),
                gray(0xbc),
                if on { gray(0xec) } else { gray(0xbc) },
            )
        } else {
            (
                gray(0xf0),
                gray(0xc2),
                gray(0xe5),
                gray(0x96),
                gray(0xd9),
                gray(0x4a),
                gray(0x48),
                if on { gray(0x18) } else { gray(0x5c) },
            )
        };

    gpui::div()
        .id(id)
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w(gpui::px(width))
        .h(gpui::px(28.0))
        .rounded(gpui::px(2.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .active(move |s| s.bg(active_bg).border_color(active_border))
        .on_click(move |_, _, _| {
            (set)(!on);
        })
        .tooltip(move |_, cx| {
            let title = title.clone();
            let hint = hint.clone();
            cx.new(move |_| SwitchTooltipView { title, hint, theme }).into()
        })
        .child(preview_canvas)
        .child(
            gpui::div()
                .pl(gpui::px(5.0))
                .text_size(gpui::px(12.0))
                .text_color(caption_color)
                .whitespace_nowrap()
                .child(caption),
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

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl gpui::IntoElement {
    gpui::div()
        .flex()
        .flex_row()
        .items_center()
        .gap(gpui::px(6.0))
        .w(gpui::px(242.0))
        .h(gpui::px(28.0))
        .child(stroke_switch(
            "misa-streamline-switch",
            106.0,
            false,
            props.pen_streamline,
            props.pen_streamline_label,
            props.caption,
            props.hint,
            props.on_text.clone(),
            props.off_text.clone(),
            actions.set_pen_streamline,
            theme,
        ))
        .child(stroke_switch(
            "misa-virtual-pressure-switch",
            130.0,
            true,
            props.virtual_pressure,
            props.virtual_pressure_label,
            props.pressure_caption,
            props.pressure_hint,
            props.on_text,
            props.off_text,
            actions.set_virtual_pressure,
            theme,
        ))
}
