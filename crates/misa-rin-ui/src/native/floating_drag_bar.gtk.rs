// Co-located GTK 4 native Floating Card Drag Bar (`id: floating_drag_bar`).
// Tracks pointer motion in top-level surface / root coordinates so moving the parent
// floating card never causes local-coordinate feedback jitter.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, gdk, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    static DRAG_BAR_CSS_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

fn ensure_drag_bar_css() {
    DRAG_BAR_CSS_INSTALLED.with(|installed| {
        if installed.get() {
            return;
        }
        if let Some(display) = gdk::Display::default() {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(
                ".misarin-floating-drag-grip {\
                    opacity: 0.45;\
                    font-size: 11px;\
                    letter-spacing: -1px;\
                }\
                .misarin-floating-drag-title {\
                    font-size: 12px;\
                    font-weight: 600;\
                }",
            );
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
            installed.set(true);
        }
    });
}

struct DragBarState {
    card_id: String,
    dragging: bool,
    start_local_x: f64,
    start_local_y: f64,
    last_root_x: f64,
    last_root_y: f64,
}

impl DragBarState {
    fn new() -> Self {
        Self {
            card_id: String::new(),
            dragging: false,
            start_local_x: 0.0,
            start_local_y: 0.0,
            last_root_x: 0.0,
            last_root_y: 0.0,
        }
    }
}

/// Resolve pointer coordinates in top-level surface / root window space (immune to card movement).
fn resolve_root_pos(
    gesture: &gtk::GestureDrag,
    widget: &gtk::Widget,
    local_x: f64,
    local_y: f64,
) -> (f64, f64) {
    if let Some(ev) = gesture.current_event() {
        if let Some((sx, sy)) = ev.position() {
            if sx.is_finite() && sy.is_finite() {
                return (sx, sy);
            }
        }
    }
    if let Some(root) = widget.root() {
        let root_widget: gtk::Widget = root.upcast();
        if let Some(pt) = widget.compute_point(
            &root_widget,
            &gtk::graphene::Point::new(local_x as f32, local_y as f32),
        ) {
            return (pt.x() as f64, pt.y() as f64);
        }
    }
    (local_x, local_y)
}

pub fn build(props: Props, actions: Actions, theme: Theme) -> impl IsA<gtk::Widget> {
    ensure_drag_bar_css();

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_hexpand(true);
    bar.set_vexpand(true);
    bar.set_margin_start(8);
    bar.set_margin_end(6);
    bar.set_valign(gtk::Align::Fill);
    bar.set_cursor(gdk::Cursor::from_name("grab", None).as_ref());

    let grip = gtk::Label::new(Some("⋮⋮"));
    grip.set_valign(gtk::Align::Center);
    grip.set_can_target(false);
    grip.add_css_class("misarin-floating-drag-grip");
    bar.append(&grip);

    let title_label = gtk::Label::new(None);
    title_label.set_hexpand(true);
    title_label.set_xalign(0.0);
    title_label.set_valign(gtk::Align::Center);
    title_label.set_single_line_mode(true);
    title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_label.set_can_target(false);
    title_label.add_css_class("misarin-floating-drag-title");
    bar.append(&title_label);

    let state = Rc::new(RefCell::new(DragBarState::new()));

    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    {
        let state = state.clone();
        let bar_c = bar.clone();
        let on_focus = actions.focus_card.clone();
        drag.connect_drag_begin(move |g, sx, sy| {
            let (rx, ry) = resolve_root_pos(g, bar_c.upcast_ref(), sx, sy);
            let card_id = {
                let mut st = state.borrow_mut();
                st.dragging = true;
                st.start_local_x = sx;
                st.start_local_y = sy;
                st.last_root_x = rx;
                st.last_root_y = ry;
                st.card_id.clone()
            };
            bar_c.set_cursor(gdk::Cursor::from_name("grabbing", None).as_ref());
            if !card_id.is_empty() {
                let _ = native_bridge::dispatch_card_focus(&card_id);
            }
            (on_focus)();
        });
    }
    {
        let state = state.clone();
        let bar_c = bar.clone();
        drag.connect_drag_update(move |g, ox, oy| {
            let (card_id, dx, dy) = {
                let mut st = state.borrow_mut();
                if !st.dragging || st.card_id.is_empty() {
                    return;
                }
                let local_x = st.start_local_x + ox;
                let local_y = st.start_local_y + oy;
                let (rx, ry) = resolve_root_pos(g, bar_c.upcast_ref(), local_x, local_y);
                let dx = rx - st.last_root_x;
                let dy = ry - st.last_root_y;
                st.last_root_x = rx;
                st.last_root_y = ry;
                (st.card_id.clone(), dx, dy)
            };
            if dx.is_finite() && dy.is_finite() && (dx.abs() > 1e-4 || dy.abs() > 1e-4) {
                let _ = native_bridge::dispatch_card_drag(&card_id, dx, dy);
            }
        });
    }
    {
        let state = state.clone();
        let bar_c = bar.clone();
        drag.connect_drag_end(move |_, _, _| {
            state.borrow_mut().dragging = false;
            bar_c.set_cursor(gdk::Cursor::from_name("grab", None).as_ref());
        });
    }
    bar.add_controller(drag);

    {
        let state = state.clone();
        let title_c = title_label.clone();
        bern_gtk::reactive::effect(move || {
            let _ = theme.is_dark();
            let next_card_id = (props.card_id)();
            let next_title = (props.title)();
            state.borrow_mut().card_id = next_card_id;
            title_c.set_text(&next_title);
        });
    }

    bar
}
