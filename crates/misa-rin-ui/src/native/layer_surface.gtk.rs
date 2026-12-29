use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, gdk, prelude::*};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct PointerState {
    modifier_down: bool,
    pending_collapse: bool,
    dragged: bool,
    double_click: bool,
}

fn rename(anchor: &gtk::Widget, props: &Props, actions: &Actions) {
    let pop = gtk::Popover::new();
    pop.set_parent(anchor);
    pop.set_position(gtk::PositionType::Bottom);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let label = gtk::Label::new(Some(&(props.layer_name_label)()));
    label.set_xalign(0.0);
    let input = gtk::Entry::new();
    input.set_text(&(props.layer_name)());
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(&(props.cancel_text)());
    let save = gtk::Button::with_label(&(props.save_text)());
    save.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&save);
    content.append(&label);
    content.append(&input);
    content.append(&buttons);
    pop.set_child(Some(&content));

    let weak = pop.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(pop) = weak.upgrade() {
            pop.popdown();
        }
    });
    let button = save.downgrade();
    input.connect_changed(move |input| {
        if let Some(button) = button.upgrade() {
            button.set_sensitive(!input.text().trim().is_empty());
        }
    });
    let button = save.downgrade();
    input.connect_activate(move |_| {
        if let Some(button) = button.upgrade() {
            button.emit_clicked();
        }
    });
    let weak = pop.downgrade();
    let commit = actions.set_layer_name.clone();
    let current = (props.layer_name)();
    let field = input.clone();
    save.connect_clicked(move |_| {
        let value = field.text();
        let name = value.trim();
        if !name.is_empty() {
            if name != current {
                commit(name.to_string());
            }
            if let Some(pop) = weak.upgrade() {
                pop.popdown();
            }
        }
    });
    let editing = actions.set_rename_open.clone();
    pop.connect_closed(move |pop| {
        editing(false);
        pop.unparent();
    });
    (actions.set_rename_open)(true);
    pop.popup();
    input.grab_focus();
    input.select_region(0, -1);
}

pub fn build(props: Props, actions: Actions, _theme: Theme) -> impl IsA<gtk::Widget> {
    let area = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_focusable(true);
    area.set_cursor_from_name(Some("pointer"));
    let state = Rc::new(RefCell::new(PointerState::default()));

    let click = gtk::GestureClick::new();
    click.set_button(1);
    {
        let props = props.clone();
        let actions = actions.clone();
        let state = state.clone();
        click.connect_pressed(move |gesture, count, _, _| {
            let mods = gesture.current_event_state();
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            #[cfg(target_os = "macos")]
            let primary = mods.contains(gdk::ModifierType::META_MASK)
                || mods.contains(gdk::ModifierType::SUPER_MASK);
            #[cfg(not(target_os = "macos"))]
            let primary = mods.contains(gdk::ModifierType::CONTROL_MASK);

            {
                let mut st = state.borrow_mut();
                st.modifier_down = shift || primary;
                st.pending_collapse = false;
                st.dragged = false;
                st.double_click = count >= 2 && !shift && !primary;
            }

            if shift {
                (actions.range_select_row)();
                return;
            }
            if primary {
                (actions.toggle_select_row)();
                return;
            }

            if !(props.selected)() {
                (actions.select_row)();
            } else if (props.multi_selected)() && count < 2 {
                state.borrow_mut().pending_collapse = true;
            }

            if count == 2 {
                if let Some(widget) = gesture.widget() {
                    rename(&widget, &props, &actions);
                }
            }
        });
    }
    {
        let actions = actions.clone();
        let state = state.clone();
        click.connect_released(move |_, count, _, _| {
            let should_collapse = {
                let mut st = state.borrow_mut();
                let collapse = st.pending_collapse && !st.dragged && !st.double_click && count < 2;
                st.pending_collapse = false;
                collapse
            };
            if should_collapse {
                (actions.select_row)();
            }
        });
    }
    area.add_controller(click);

    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    {
        let props = props.clone();
        let actions = actions.clone();
        let state = state.clone();
        drag.connect_drag_update(move |gesture, _, dy| {
            let Some(widget) = gesture.widget() else {
                return;
            };
            let starting = {
                let mut st = state.borrow_mut();
                if st.modifier_down || (!st.dragged && dy.abs() < 4.0) {
                    return;
                }
                st.pending_collapse = false;
                !std::mem::replace(&mut st.dragged, true)
            };
            let row = (props.row_index)();
            let position = (row as f64 + dy / widget.height().max(1) as f64)
                .clamp(0.0, ((props.row_count)() - 1).max(0) as f64);
            let target = (position + 0.5).floor() as i64;
            let next = if target == row { -1 } else { target };
            (actions.set_move_position)(position * (props.row_height)());
            if starting {
                (actions.set_move_from)(row);
            }
            if next != (props.move_to)() {
                (actions.set_move_to)(next);
            }
        });
    }
    let finish_drag = {
        let props = props.clone();
        move |commit: bool| {
            {
                let mut st = state.borrow_mut();
                if !commit {
                    st.pending_collapse = false;
                    st.modifier_down = false;
                }
                if !std::mem::take(&mut st.dragged) {
                    return;
                }
            }
            let row = (props.row_index)();
            let target = (props.move_to)();
            if commit
                && (props.move_from)() == row
                && (0..(props.row_count)()).contains(&target)
                && target != row
            {
                (actions.reorder)();
            }
            (actions.set_move_from)(-1);
            (actions.set_move_to)(-1);
        }
    };
    let end = finish_drag.clone();
    let cancel = finish_drag.clone();
    drag.connect_drag_end(move |_, _, _| end(true));
    drag.connect_cancel(move |_, _| cancel(false));
    area.connect_unmap(move |_| finish_drag(false));
    area.add_controller(drag);
    let target = area.clone();
    bern_gtk::reactive::effect(move || {
        bern_gtk::set_tooltip_text_gated(
            &target,
            Some(&format!("{}\n{}", (props.layer_name)(), (props.hint)())),
        );
    });
    area
}
