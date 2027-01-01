use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, prelude::*};

fn rename(anchor: &gtk::Widget, props: &Props, actions: &Actions) {
    let pop = gtk::Popover::new();
    pop.set_parent(anchor);
    pop.set_position(gtk::PositionType::Bottom);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let label = gtk::Label::new(Some(&(props.tab_title_label)()));
    label.set_xalign(0.0);
    let input = gtk::Entry::new();
    let current = (props.tab_title)();
    input.set_text(&current);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(&(props.cancel_text)());
    let save = gtk::Button::with_label(&(props.save_text)());
    save.add_css_class("suggested-action");
    save.set_sensitive(!current.trim().is_empty());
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
    let commit = actions.set_tab_title.clone();
    let field = input.clone();
    save.connect_clicked(move |_| {
        let value = field.text();
        let title = value.trim();
        if !title.is_empty() {
            if title != current {
                commit(title.to_string());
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
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if !(props.active)() {
                (actions.select_tab)();
            }
            if count == 2 {
                if let Some(widget) = gesture.widget() {
                    rename(&widget, &props, &actions);
                }
            }
        });
    }
    area.add_controller(click);

    let target = area.clone();
    bern_gtk::reactive::effect(move || {
        let _ = (props.tab_id)();
        let _ = (props.active)();
        bern_gtk::set_tooltip_text_gated(
            &target,
            Some(&format!("{}\n{}", (props.tab_title)(), (props.hint)())),
        );
    });
    area
}
