use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, prelude::*};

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
    let click = gtk::GestureClick::new();
    click.set_button(1);
    {
        let props = props.clone();
        let actions = actions.clone();
        click.connect_pressed(move |gesture, count, _, _| {
            if !(props.selected)() {
                (actions.select_row)();
            }
            if count == 2 {
                if let Some(widget) = gesture.widget() {
                    rename(&widget, &props, &actions);
                }
            }
        });
    }
    area.add_controller(click);

    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    {
        let props = props.clone();
        let actions = actions.clone();
        drag.connect_drag_update(move |gesture, _, dy| {
            let Some((_, y)) = gesture.start_point() else {
                return;
            };
            let Some(widget) = gesture.widget() else {
                return;
            };
            let offset = ((y + dy) / widget.height().max(1) as f64).floor() as i64;
            let row = (props.row_index)();
            let target = (row + offset).clamp(0, ((props.row_count)() - 1).max(0));
            (actions.set_move_to)(if target == row { -1 } else { target });
        });
    }
    {
        let props = props.clone();
        let actions = actions.clone();
        drag.connect_drag_end(move |_, _, _| {
            if (props.move_to)() >= 0 {
                (actions.reorder)();
                (actions.set_move_to)(-1);
            }
        });
    }
    drag.connect_cancel(move |_, _| (actions.set_move_to)(-1));
    area.add_controller(drag);
    let target = area.clone();
    bern_gtk::reactive::effect(move || {
        target.set_tooltip_text(Some(&format!(
            "{}\n{}",
            (props.layer_name)(),
            (props.hint)()
        )));
    });
    area
}
