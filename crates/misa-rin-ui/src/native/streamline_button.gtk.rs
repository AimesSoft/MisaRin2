use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, gdk, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

fn source(cr: &cairo::Context, color: gdk::RGBA, opacity: f64) {
    cr.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()) * opacity,
    );
}

fn stroke(cr: &cairo::Context, t: f64, pressure: bool, width: f64) {
    let mut lower = [(0.0, 0.0); 57];
    cr.new_path();
    for (i, bottom) in lower.iter_mut().enumerate() {
        let u = i as f64 / 56.0;
        let env = (PI * u).sin();
        let x = width - 67.0 + 38.0 * u;
        let (y, r) = if pressure {
            (17.0 - 6.0 * u, 1.5 * (1.0 - t) + 3.5 * t * env)
        } else {
            (
                14.0 - 3.9 * (2.0 * PI * u).sin() + 2.55 * (1.0 - t) * env * (9.0 * PI * u).sin(),
                0.5 + 1.1 * env * (0.65 + 0.35 * t),
            )
        };
        if i == 0 {
            cr.move_to(x, y - r);
        } else {
            cr.line_to(x, y - r);
        }
        *bottom = (x, y + r);
    }
    for (x, y) in lower.into_iter().rev() {
        cr.line_to(x, y);
    }
    cr.close_path();
    let _ = cr.fill();
}

thread_local! { static STYLED: Cell<bool> = const { Cell::new(false) }; }

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    STYLED.with(|installed| {
        if installed.get() { return; }
        if let Some(display) = gdk::Display::default() {
            let css = gtk::CssProvider::new();
            css.load_from_string(
                "button.misa-streamline, button.misa-streamline:checked { min-width:0; min-height:0; padding:0; margin:0; border:1px solid @bern_palette_control_border; border-radius:2px; background:@bern_palette_fill_subtle; box-shadow:none; transition:none; }
                 button.misa-streamline:hover { border-color:@bern_palette_text_secondary; background:@bern_palette_fill_strong; }
                 button.misa-streamline:active { border-color:@bern_palette_text_primary; background:@bern_palette_selection_background; }
                 button.misa-streamline:focus-visible { outline:2px solid @bern_palette_focus_indicator; }
                 button.misa-streamline label { font-size:12px; font-weight:400; color:@bern_palette_text_primary; }
                 button.misa-streamline:not(:checked) label.state { opacity:0.8; }",
            );
            gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 10);
            installed.set(true);
        }
    });
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&stroke_switch(
        props.clone(),
        actions.clone(),
        theme.clone(),
        false,
    ));
    row.append(&stroke_switch(props, actions, theme, true));
    row
}

fn stroke_switch(
    props: Props,
    actions: Actions,
    theme: Theme,
    pressure: bool,
) -> gtk::ToggleButton {
    let (width, checked, label, text, hint, set) = if pressure {
        (
            130,
            props.virtual_pressure,
            props.virtual_pressure_label,
            props.pressure_caption,
            props.pressure_hint,
            actions.set_virtual_pressure,
        )
    } else {
        (
            106,
            props.pen_streamline,
            props.pen_streamline_label,
            props.caption,
            props.hint,
            actions.set_pen_streamline,
        )
    };
    let button = gtk::ToggleButton::new();
    button.add_css_class("misa-streamline");
    // Keep drawing shortcuts active after a pen/mouse click. Tab still focuses
    // the switch for explicit keyboard activation.
    button.set_focus_on_click(false);
    button.set_focusable(true);
    button.set_cursor_from_name(Some("pointer"));
    button.set_size_request(width, 28);
    let area = gtk::DrawingArea::new();
    area.set_can_target(false);
    let face = gtk::Overlay::new();
    face.set_child(Some(&area));
    let caption = gtk::Label::new(None);
    caption.set_margin_start(5);
    caption.set_halign(gtk::Align::Start);
    let status = gtk::Label::new(None);
    status.add_css_class("state");
    status.set_width_request(22);
    status.set_halign(gtk::Align::End);
    for label in [&caption, &status] {
        label.set_valign(gtk::Align::Center);
        label.set_can_target(false);
        face.add_overlay(label);
    }
    button.set_child(Some(&face));

    // GTK's hover tooltip is unavailable to a touchscreen. Claim the long press
    // before GtkButton activates and show the same localized help in a popover.
    let hold = gtk::GestureLongPress::new();
    hold.set_touch_only(true);
    hold.set_propagation_phase(gtk::PropagationPhase::Capture);
    hold.connect_pressed(move |gesture, _, _| {
        if !bern_gtk::tooltips_enabled() {
            return;
        }
        let Some(widget) = gesture.widget() else {
            return;
        };
        let Some(markup) = widget.tooltip_markup() else {
            return;
        };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let help = gtk::Label::new(None);
        help.set_markup(&markup);
        help.set_wrap(true);
        help.set_max_width_chars(34);
        let popover = gtk::Popover::new();
        popover.set_position(gtk::PositionType::Bottom);
        popover.set_child(Some(&help));
        popover.set_parent(&widget);
        popover.connect_closed(|p| p.unparent());
        popover.popup();
    });
    button.add_controller(hold);

    let target = Rc::new(Cell::new(None::<bool>));
    let progress = Rc::new(Cell::new(0.0_f64));
    {
        let progress = progress.clone();
        let width = f64::from(width);
        let theme = theme.clone();
        area.set_draw_func(move |view, cr, w, height| {
            // The button owns the one-pixel border.
            cr.translate((w as f64 - width) / 2.0, (height as f64 - 28.0) / 2.0);
            source(
                cr,
                theme.text_primary(view.upcast_ref()),
                0.68 + 0.32 * progress.get(),
            );
            stroke(cr, progress.get(), pressure, width);
            source(cr, theme.border(view.upcast_ref()), 1.0);
            cr.rectangle(width - 24.0, 5.0, 1.0, 18.0);
            let _ = cr.fill();
        });
    }
    // Only suppress the signal emitted by a model write. Two real clicks can
    // both arrive before the first command's state has been published.
    let applying_model = Rc::new(Cell::new(false));
    {
        let applying_model = applying_model.clone();
        button.connect_toggled(move |b| {
            if !applying_model.get() {
                set(b.is_active());
            }
        });
    }
    // Keep one frame callback throughout an interrupted animation.
    let transition = Rc::new(RefCell::new(None::<(Option<i64>, f64, f64)>));
    let weak_button = button.downgrade();
    bern_gtk::reactive::effect(move || {
        let Some(button) = weak_button.upgrade() else {
            return;
        };
        // The named GTK colors update with the palette. Redraw the Cairo ink as well.
        let _ = theme.is_dark();
        let on = checked();
        let title = label();
        let hint = hint();
        let on_text = (props.on_text)();
        let off_text = (props.off_text)();
        caption.set_text(&text());
        status.set_text(if on { &on_text } else { &off_text });
        button.update_property(&[
            gtk::accessible::Property::Label(&title),
            gtk::accessible::Property::Description(&hint),
        ]);
        bern_gtk::set_tooltip_markup_gated(
            &button,
            Some(&format!(
                "<b>{}</b>\n{}",
                glib::markup_escape_text(&title),
                glib::markup_escape_text(&hint)
            )),
        );
        let previous = target.replace(Some(on));
        applying_model.set(true);
        button.set_active(on);
        applying_model.set(false);
        let end = if on { 1.0 } else { 0.0 };
        if previous != Some(on) {
            if previous.is_none() || !button.settings().is_gtk_enable_animations() {
                transition.borrow_mut().take();
                progress.set(end);
            } else {
                // A tool-state refresh can take a frame. Anchor the 115 ms to
                // the first drawable frame, using the same GDK clock throughout.
                let next = (None, progress.get(), end);
                let running = transition.borrow_mut().replace(next).is_some();
                if !running {
                    let transition = transition.clone();
                    let progress = progress.clone();
                    area.add_tick_callback(move |area, clock| {
                        let mut current = transition.borrow_mut();
                        let Some((start, from, end)) = current.as_mut() else {
                            return glib::ControlFlow::Break;
                        };
                        let now = clock.frame_time();
                        let start = *start.get_or_insert(now);
                        let u = ((now - start) as f64 / 115_000.0).clamp(0.0, 1.0);
                        progress.set(*from + (*end - *from) * (1.0 - (1.0 - u).powi(3)));
                        area.queue_draw();
                        if u < 1.0 {
                            return glib::ControlFlow::Continue;
                        }
                        current.take();
                        glib::ControlFlow::Break
                    });
                }
            }
        }
        area.queue_draw();
    });
    button
}
