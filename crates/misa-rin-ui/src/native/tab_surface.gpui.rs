// Co-located GPUI native Document Tab Interactive Surface (`id: tab_surface`).
// Transparent click / double-click rename overlay over each document tab title.
// Multiple document tabs are mounted concurrently, so every interaction and
// element ID is keyed by `props.tab_id`.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use std::cell::RefCell;
use std::rc::Rc;

struct RenameState {
    tab_id: String,
    original_title: String,
    draft_text: String,
    selected_all: bool,
    focus_handle: gpui::FocusHandle,
    needs_focus: bool,
    anchor_bounds: gpui::Bounds<gpui::Pixels>,
}

#[derive(Default)]
struct TabSurfaceManager {
    rename: Option<RenameState>,
}

thread_local! {
    static MANAGER: RefCell<TabSurfaceManager> = RefCell::new(TabSurfaceManager::default());
}

struct TabTooltipView {
    title: String,
    hint: String,
    theme: Theme,
}

impl gpui::Render for TabTooltipView {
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

fn close_rename(set_rename_open: &Rc<dyn Fn(bool)>, window: &mut gpui::Window, cx: &mut gpui::App) {
    let was_open = MANAGER.with(|m| m.borrow_mut().rename.take().is_some());
    if was_open {
        set_rename_open(false);
        window.blur(cx);
        window.refresh();
    }
}

fn commit_rename(
    set_tab_title: &Rc<dyn Fn(String)>,
    set_rename_open: &Rc<dyn Fn(bool)>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    let maybe_commit = MANAGER.with(|m| {
        let mut mgr = m.borrow_mut();
        let rename = mgr.rename.as_ref()?;
        let trimmed = rename.draft_text.trim().to_string();
        if trimmed.is_empty() {
            return None;
        }
        let changed = trimmed != rename.original_title;
        mgr.rename.take();
        Some((trimmed, changed))
    });
    if let Some((title, changed)) = maybe_commit {
        if changed {
            set_tab_title(title);
        }
        set_rename_open(false);
        window.blur(cx);
        window.refresh();
    }
}

struct TabSurfaceView {
    props: Props,
    actions: Actions,
    theme: Theme,
}

impl gpui::RenderOnce for TabSurfaceView {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl gpui::IntoElement {
        let tab_id = self.props.tab_id.clone();
        let active = self.props.active;
        let tab_title = self.props.tab_title.clone();
        let tab_title_label = self.props.tab_title_label.clone();
        let hint = self.props.hint.clone();
        let cancel_text = self.props.cancel_text.clone();
        let save_text = self.props.save_text.clone();
        let theme = self.theme;

        let select_tab = self.actions.select_tab.clone();
        let set_rename_open = self.actions.set_rename_open.clone();
        let set_tab_title = self.actions.set_tab_title.clone();

        let active_rename = MANAGER.with(|m| {
            let mut mgr = m.borrow_mut();
            if let Some(rename) = mgr.rename.as_mut()
                && rename.tab_id == tab_id
            {
                let needs_focus = std::mem::replace(&mut rename.needs_focus, false);
                Some((
                    rename.draft_text.clone(),
                    rename.selected_all,
                    rename.focus_handle.clone(),
                    needs_focus,
                    rename.anchor_bounds,
                ))
            } else {
                None
            }
        });

        if let Some((_, _, ref handle, needs_focus, _)) = active_rename
            && needs_focus
        {
            window.focus(handle, cx);
        }

        let tab_id_for_open = tab_id.clone();
        let tab_title_for_open = tab_title.clone();
        let select_tab_for_down = select_tab.clone();
        let set_rename_open_for_down = set_rename_open.clone();

        let interaction_layer = gpui::canvas(
            move |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let hb_down = hitbox.clone();
                let tab_id_open = tab_id_for_open.clone();
                let tab_title_open = tab_title_for_open.clone();
                let select_tab_down = select_tab_for_down.clone();
                let set_rename_open_down = set_rename_open_for_down.clone();

                window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Bubble || !hb_down.is_hovered(window) {
                        return;
                    }
                    if ev.button != gpui::MouseButton::Left {
                        return;
                    }

                    // Consume single and double left clicks so enclosing titlebars
                    // never interpret them as window drag or double-click zoom.
                    cx.stop_propagation();

                    if !active {
                        (select_tab_down)();
                    }

                    if ev.click_count >= 2 {
                        MANAGER.with(|m| {
                            let mut mgr = m.borrow_mut();
                            let handle = cx.focus_handle();
                            mgr.rename = Some(RenameState {
                                tab_id: tab_id_open.clone(),
                                original_title: tab_title_open.clone(),
                                draft_text: tab_title_open.clone(),
                                selected_all: true,
                                focus_handle: handle.clone(),
                                needs_focus: true,
                                anchor_bounds: bounds,
                            });
                            window.focus(&handle, cx);
                        });
                        (set_rename_open_down)(true);
                        window.refresh();
                    }
                });
            },
        )
        .size_full();

        let tab_id_for_pop = tab_id.clone();
        let rename_popover = active_rename.map(
            |(draft_text, selected_all, focus_handle, _, anchor_bounds)| {
                let can_save = !draft_text.trim().is_empty();
                let panel_bg = if theme.dark {
                    gpui::rgba(0x28282eff)
                } else {
                    gpui::rgba(0xffffffff)
                };
                let input_bg = if theme.dark {
                    gpui::rgba(0x1b1b20ff)
                } else {
                    gpui::rgba(0xf4f4f7ff)
                };
                let sel_bg = gpui::Rgba {
                    r: theme.accent.r,
                    g: theme.accent.g,
                    b: theme.accent.b,
                    a: 0.32,
                };
                let cancel_bg = if theme.dark {
                    gpui::rgba(0x3a3a42ff)
                } else {
                    gpui::rgba(0xe8e8edff)
                };
                let save_bg = if can_save {
                    theme.accent
                } else if theme.dark {
                    gpui::rgba(0x35353cff)
                } else {
                    gpui::rgba(0xdcdce2ff)
                };
                let save_fg = if can_save {
                    gpui::rgba(0xffffffff)
                } else {
                    theme.text_secondary
                };

                let set_tab_title_key = set_tab_title.clone();
                let set_rename_open_key = set_rename_open.clone();
                let set_rename_open_out = set_rename_open.clone();
                let set_rename_open_cancel = set_rename_open.clone();
                let set_tab_title_save = set_tab_title.clone();
                let set_rename_open_save = set_rename_open.clone();

                let input_content = if draft_text.is_empty() {
                    gpui::div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(gpui::px(18.0))
                        .child(
                            gpui::div()
                                .w(gpui::px(1.5))
                                .h(gpui::px(14.0))
                                .bg(theme.accent),
                        )
                } else if selected_all {
                    gpui::div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(gpui::px(18.0))
                        .child(
                            gpui::div()
                                .px(gpui::px(2.0))
                                .rounded(gpui::px(2.0))
                                .bg(sel_bg)
                                .text_size(gpui::px(12.0))
                                .text_color(theme.text_primary)
                                .whitespace_nowrap()
                                .child(draft_text.clone()),
                        )
                } else {
                    gpui::div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(gpui::px(18.0))
                        .child(
                            gpui::div()
                                .text_size(gpui::px(12.0))
                                .text_color(theme.text_primary)
                                .whitespace_nowrap()
                                .child(draft_text.clone()),
                        )
                        .child(
                            gpui::div()
                                .w(gpui::px(1.5))
                                .h(gpui::px(14.0))
                                .ml(gpui::px(1.0))
                                .bg(theme.accent),
                        )
                };

                let popup_card = gpui::div()
                    .id(gpui::ElementId::Name(
                        format!("tab-rename-popover-{tab_id_for_pop}").into(),
                    ))
                    .track_focus(&focus_handle)
                    .flex()
                    .flex_col()
                    .gap(gpui::px(8.0))
                    .w(gpui::px(220.0))
                    .p(gpui::px(10.0))
                    .rounded(gpui::px(8.0))
                    .bg(panel_bg)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down_out(move |_, window, cx| {
                        close_rename(&set_rename_open_out, window, cx);
                    })
                    .on_key_down(move |ev: &gpui::KeyDownEvent, window, cx| {
                        cx.stop_propagation();
                        let ks = &ev.keystroke;
                        let key = ks.key.as_str();
                        let cmd_or_ctrl = ks.modifiers.platform || ks.modifiers.control;

                        match key {
                            "escape" => {
                                close_rename(&set_rename_open_key, window, cx);
                                return;
                            }
                            "enter" => {
                                commit_rename(
                                    &set_tab_title_key,
                                    &set_rename_open_key,
                                    window,
                                    cx,
                                );
                                return;
                            }
                            "backspace" => {
                                MANAGER.with(|m| {
                                    if let Some(rename) = m.borrow_mut().rename.as_mut() {
                                        if rename.selected_all {
                                            rename.draft_text.clear();
                                            rename.selected_all = false;
                                        } else {
                                            rename.draft_text.pop();
                                        }
                                    }
                                });
                                window.refresh();
                                return;
                            }
                            "delete" => {
                                MANAGER.with(|m| {
                                    if let Some(rename) = m.borrow_mut().rename.as_mut()
                                        && rename.selected_all
                                    {
                                        rename.draft_text.clear();
                                        rename.selected_all = false;
                                    }
                                });
                                window.refresh();
                                return;
                            }
                            "left" | "right" | "home" | "end" => {
                                MANAGER.with(|m| {
                                    if let Some(rename) = m.borrow_mut().rename.as_mut() {
                                        rename.selected_all = false;
                                    }
                                });
                                window.refresh();
                                return;
                            }
                            "a" if cmd_or_ctrl => {
                                MANAGER.with(|m| {
                                    if let Some(rename) = m.borrow_mut().rename.as_mut() {
                                        rename.selected_all = true;
                                    }
                                });
                                window.refresh();
                                return;
                            }
                            "c" if cmd_or_ctrl => {
                                let text = MANAGER.with(|m| {
                                    m.borrow().rename.as_ref().map(|r| r.draft_text.clone())
                                });
                                if let Some(text) = text {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                                }
                                return;
                            }
                            "v" if cmd_or_ctrl => {
                                if let Some(pasted) =
                                    cx.read_from_clipboard().and_then(|item| item.text())
                                {
                                    let clean: String = pasted
                                        .chars()
                                        .filter(|c| *c != '\r' && *c != '\n')
                                        .collect();
                                    if !clean.is_empty() {
                                        MANAGER.with(|m| {
                                            if let Some(rename) = m.borrow_mut().rename.as_mut() {
                                                if rename.selected_all {
                                                    rename.draft_text.clear();
                                                    rename.selected_all = false;
                                                }
                                                rename.draft_text.push_str(&clean);
                                            }
                                        });
                                        window.refresh();
                                    }
                                }
                                return;
                            }
                            _ => {}
                        }

                        if !cmd_or_ctrl {
                            let text_piece: Option<&str> = ks
                                .key_char
                                .as_deref()
                                .or_else(|| (key == "space").then_some(" "));
                            if let Some(piece) = text_piece {
                                let printable: String =
                                    piece.chars().filter(|c| !c.is_control()).collect();
                                if !printable.is_empty() {
                                    MANAGER.with(|m| {
                                        if let Some(rename) = m.borrow_mut().rename.as_mut() {
                                            if rename.selected_all {
                                                rename.draft_text.clear();
                                                rename.selected_all = false;
                                            }
                                            rename.draft_text.push_str(&printable);
                                        }
                                    });
                                    window.refresh();
                                }
                            }
                        }
                    })
                    .child(
                        gpui::div()
                            .text_size(gpui::px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(tab_title_label),
                    )
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .w_full()
                            .h(gpui::px(28.0))
                            .px(gpui::px(8.0))
                            .rounded(gpui::px(5.0))
                            .bg(input_bg)
                            .border_1()
                            .border_color(theme.accent)
                            .overflow_hidden()
                            .cursor_text()
                            .child(input_content),
                    )
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(gpui::px(6.0))
                            .child(
                                gpui::div()
                                    .id(gpui::ElementId::Name(
                                        format!("tab-rename-cancel-{tab_id_for_pop}").into(),
                                    ))
                                    .px(gpui::px(10.0))
                                    .py(gpui::px(4.0))
                                    .rounded(gpui::px(5.0))
                                    .bg(cancel_bg)
                                    .text_size(gpui::px(12.0))
                                    .text_color(theme.text_primary)
                                    .cursor_pointer()
                                    .on_click(move |_, window, cx| {
                                        close_rename(&set_rename_open_cancel, window, cx);
                                    })
                                    .child(cancel_text),
                            )
                            .child(
                                gpui::div()
                                    .id(gpui::ElementId::Name(
                                        format!("tab-rename-save-{tab_id_for_pop}").into(),
                                    ))
                                    .px(gpui::px(10.0))
                                    .py(gpui::px(4.0))
                                    .rounded(gpui::px(5.0))
                                    .bg(save_bg)
                                    .text_size(gpui::px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(save_fg)
                                    .when(can_save, |el| el.cursor_pointer())
                                    .on_click(move |_, window, cx| {
                                        commit_rename(
                                            &set_tab_title_save,
                                            &set_rename_open_save,
                                            window,
                                            cx,
                                        );
                                    })
                                    .child(save_text),
                            ),
                    );

                let anchor_pos = gpui::point(
                    anchor_bounds.origin.x,
                    anchor_bounds.origin.y + anchor_bounds.size.height + gpui::px(4.0),
                );
                gpui::deferred(
                    gpui::anchored()
                        .position_mode(gpui::AnchoredPositionMode::Window)
                        .anchor(gpui::Anchor::TopLeft)
                        .position(anchor_pos)
                        .snap_to_window_with_margin(gpui::px(8.0))
                        .child(popup_card),
                )
                .with_priority(3)
            },
        );

        gpui::div()
            .id(gpui::ElementId::Name(format!("tab-surface-{tab_id}").into()))
            .size_full()
            .cursor_pointer()
            .when(bern_gpui::tooltips_enabled(), move |el| {
                el.tooltip(move |_, cx| {
                    let title = tab_title.clone();
                    let hint = hint.clone();
                    cx.new(move |_| TabTooltipView { title, hint, theme })
                        .into()
                })
            })
            .child(interaction_layer)
            .children(rename_popover)
    }
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl gpui::IntoElement {
    gpui::ViewElement::new(TabSurfaceView {
        props,
        actions,
        theme,
    })
}
