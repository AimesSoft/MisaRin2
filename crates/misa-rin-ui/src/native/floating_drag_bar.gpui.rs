// Co-located GPUI native Floating Card Drag Bar (`id: floating_drag_bar`).
// Tracks pointer motion in GPUI window-root coordinates (`ev.position`) per `card_id`
// so moving the parent floating card never causes local-coordinate feedback jitter.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::collections::HashMap;

struct CardDragState {
    dragging: bool,
    last_x: f64,
    last_y: f64,
}

thread_local! {
    static DRAG_STATES: RefCell<HashMap<String, CardDragState>> = RefCell::new(HashMap::new());
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl gpui::IntoElement {
    let card_id = props.card_id;
    let title = props.title;
    let focus_card = actions.focus_card;

    let is_dragging = DRAG_STATES.with(|map| {
        map.borrow()
            .get(&card_id)
            .is_some_and(|st| st.dragging)
    });

    let grip_color = gpui::Rgba {
        r: theme.text_primary.r,
        g: theme.text_primary.g,
        b: theme.text_primary.b,
        a: theme.text_primary.a * 0.45,
    };

    let card_id_down = card_id.clone();
    let card_id_move = card_id.clone();
    let card_id_up = card_id.clone();
    let card_id_cursor = card_id.clone();
    let focus_down = focus_card.clone();

    let drag_overlay = gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_bounds, hitbox, window, _| {
            let dragging_now = DRAG_STATES.with(|map| {
                map.borrow()
                    .get(&card_id_cursor)
                    .is_some_and(|st| st.dragging)
            });
            window.set_cursor_style(
                if dragging_now {
                    gpui::CursorStyle::ClosedHand
                } else {
                    gpui::CursorStyle::OpenHand
                },
                &hitbox,
            );

            let hb_down = hitbox.clone();
            let card_id_down = card_id_down.clone();
            let focus_down = focus_down.clone();
            window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble
                    || ev.button != gpui::MouseButton::Left
                    || !hb_down.is_hovered(window)
                {
                    return;
                }
                cx.stop_propagation();
                let rx = f32::from(ev.position.x) as f64;
                let ry = f32::from(ev.position.y) as f64;
                DRAG_STATES.with(|map| {
                    let mut states = map.borrow_mut();
                    // Clear any stale drag on other cards and start this card's drag
                    for st in states.values_mut() {
                        st.dragging = false;
                    }
                    states.insert(
                        card_id_down.clone(),
                        CardDragState {
                            dragging: true,
                            last_x: rx,
                            last_y: ry,
                        },
                    );
                });
                if !card_id_down.is_empty() {
                    let _ = native_bridge::dispatch_card_focus(&card_id_down);
                }
                (focus_down)();
                window.refresh();
            });

            let card_id_move = card_id_move.clone();
            window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, window, _| {
                if phase != gpui::DispatchPhase::Capture {
                    return;
                }
                let delta = DRAG_STATES.with(|map| {
                    let mut states = map.borrow_mut();
                    let st = states.get_mut(&card_id_move)?;
                    if !st.dragging {
                        return None;
                    }
                    if ev.pressed_button != Some(gpui::MouseButton::Left) {
                        st.dragging = false;
                        return Some((0.0, 0.0, true));
                    }
                    let rx = f32::from(ev.position.x) as f64;
                    let ry = f32::from(ev.position.y) as f64;
                    let dx = rx - st.last_x;
                    let dy = ry - st.last_y;
                    st.last_x = rx;
                    st.last_y = ry;
                    Some((dx, dy, false))
                });
                if let Some((dx, dy, ended)) = delta {
                    if ended {
                        window.refresh();
                    } else if !card_id_move.is_empty()
                        && dx.is_finite()
                        && dy.is_finite()
                        && (dx.abs() > 1e-4 || dy.abs() > 1e-4)
                    {
                        let _ = native_bridge::dispatch_card_drag(&card_id_move, dx, dy);
                    }
                }
            });

            let card_id_up = card_id_up.clone();
            window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, window, _| {
                if phase != gpui::DispatchPhase::Capture || ev.button != gpui::MouseButton::Left {
                    return;
                }
                let ended = DRAG_STATES.with(|map| {
                    let mut states = map.borrow_mut();
                    states
                        .get_mut(&card_id_up)
                        .is_some_and(|st| std::mem::replace(&mut st.dragging, false))
                });
                if ended {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full();

    gpui::div()
        .id(gpui::ElementId::Name(
            format!("floating-drag-bar-{card_id}").into(),
        ))
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(gpui::px(6.0))
        .size_full()
        .pl(gpui::px(8.0))
        .pr(gpui::px(6.0))
        .overflow_hidden()
        .when(!is_dragging, |el| el.cursor_grab())
        .child(
            gpui::div()
                .flex_none()
                .text_size(gpui::px(11.0))
                .text_color(grip_color)
                .whitespace_nowrap()
                .child("⋮⋮"),
        )
        .child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(gpui::px(12.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title),
        )
        .child(drag_overlay)
}
