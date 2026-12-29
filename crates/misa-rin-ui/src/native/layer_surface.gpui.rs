// Co-located GPUI native Layer Row Interactive Surface (`id: layer_surface`).
// Transparent click / vertical drag-reorder / double-click rename overlay.
// Multiple layer rows are mounted concurrently, so every interaction and element ID
// is keyed by `props.row_index`.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use std::cell::RefCell;
use std::rc::Rc;

const DRAG_THRESHOLD_PX: f64 = 3.0;

struct DragState {
    window_id: gpui::WindowId,
    row_index: i64,
    start_win_y: f64,
    row_height: f64,
    moved: bool,
    pending_collapse: bool,
    last_move_to: i64,
}

struct RenameState {
    row_index: i64,
    original_name: String,
    draft_text: String,
    selected_all: bool,
    focus_handle: gpui::FocusHandle,
    needs_focus: bool,
    anchor_bounds: gpui::Bounds<gpui::Pixels>,
}

#[derive(Default)]
struct LayerSurfaceManager {
    drag: Option<DragState>,
    rename: Option<RenameState>,
}

thread_local! {
    static MANAGER: RefCell<LayerSurfaceManager> = RefCell::new(LayerSurfaceManager::default());
}

fn clear_preview(actions: &Actions, window: &mut gpui::Window) {
    (actions.set_move_from)(-1);
    (actions.set_move_to)(-1);
    window.refresh();
}

fn cancel_drag(actions: &Actions, window: &mut gpui::Window) {
    let window_id = window.window_handle().window_id();
    let finished = MANAGER.with(|m| m.borrow_mut().drag.take_if(|d| d.window_id == window_id));
    if finished.is_some_and(|d| d.moved) {
        clear_preview(actions, window);
    }
}

struct LayerTooltipView {
    title: String,
    hint: String,
    theme: Theme,
}

impl gpui::Render for LayerTooltipView {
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
    set_layer_name: &Rc<dyn Fn(String)>,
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
        let changed = trimmed != rename.original_name;
        mgr.rename.take();
        Some((trimmed, changed))
    });
    if let Some((name, changed)) = maybe_commit {
        if changed {
            set_layer_name(name);
        }
        set_rename_open(false);
        window.blur(cx);
        window.refresh();
    }
}

struct LayerSurfaceView {
    props: Props,
    actions: Actions,
    theme: Theme,
}

impl gpui::RenderOnce for LayerSurfaceView {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl gpui::IntoElement {
        let row_index = self.props.row_index;
        let row_count = self.props.row_count;
        let selected = self.props.selected;
        let multi_selected = self.props.multi_selected;
        let logical_row_height = self.props.row_height;
        let window_id = window.window_handle().window_id();
        let layer_name = self.props.layer_name.clone();
        let layer_name_label = self.props.layer_name_label.clone();
        let hint = self.props.hint.clone();
        let cancel_text = self.props.cancel_text.clone();
        let save_text = self.props.save_text.clone();
        let theme = self.theme;

        let select_row = self.actions.select_row.clone();
        let toggle_select_row = self.actions.toggle_select_row.clone();
        let range_select_row = self.actions.range_select_row.clone();
        let set_rename_open = self.actions.set_rename_open.clone();
        let set_layer_name = self.actions.set_layer_name.clone();

        // Focus the rename editor if it was just opened on this row
        let active_rename = MANAGER.with(|m| {
            let mut mgr = m.borrow_mut();
            if let Some(rename) = mgr.rename.as_mut()
                && rename.row_index == row_index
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

        // Transparent interactive canvas overlay for click, double-click rename, and drag reorder
        let layer_name_for_open = layer_name.clone();
        let select_row_for_down = select_row.clone();
        let select_row_for_up = select_row.clone();
        let set_rename_open_for_down = set_rename_open.clone();
        let actions = Rc::new(self.actions);
        if !window.is_window_active() {
            cancel_drag(&actions, window);
        }

        let interaction_layer = gpui::canvas(
            move |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let hb_down = hitbox.clone();
                let select_row_down = select_row_for_down.clone();
                let toggle_select_row = toggle_select_row.clone();
                let range_select_row = range_select_row.clone();
                let layer_name_for_open = layer_name_for_open.clone();
                let set_rename_open_down = set_rename_open_for_down.clone();
                let actions_down = actions.clone();

                window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Bubble || !hb_down.is_hovered(window) {
                        return;
                    }

                    if ev.button == gpui::MouseButton::Right {
                        return;
                    }

                    if ev.button != gpui::MouseButton::Left {
                        return;
                    }

                    cancel_drag(&actions_down, window);
                    let shift = ev.modifiers.shift;
                    #[cfg(target_os = "macos")]
                    let primary = ev.modifiers.platform;
                    #[cfg(not(target_os = "macos"))]
                    let primary = ev.modifiers.control;

                    if shift {
                        cx.stop_propagation();
                        (range_select_row)();
                        return;
                    }
                    if primary {
                        cx.stop_propagation();
                        (toggle_select_row)();
                        return;
                    }

                    if ev.click_count >= 2 {
                        if !selected {
                            (select_row_down)();
                        }
                        cx.stop_propagation();
                        MANAGER.with(|m| {
                            let mut mgr = m.borrow_mut();
                            let handle = cx.focus_handle();
                            mgr.rename = Some(RenameState {
                                row_index,
                                original_name: layer_name_for_open.clone(),
                                draft_text: layer_name_for_open.clone(),
                                selected_all: true,
                                focus_handle: handle.clone(),
                                needs_focus: true,
                                anchor_bounds: bounds,
                            });
                            window.focus(&handle, cx);
                        });
                        (set_rename_open_down)(true);
                        window.refresh();
                        return;
                    }

                    let mut pending_collapse = false;
                    if !selected {
                        (select_row_down)();
                    } else if multi_selected {
                        pending_collapse = true;
                    }

                    // Single left press: arm vertical reorder drag
                    let start_win_y = f32::from(ev.position.y) as f64;
                    let row_height = (f32::from(bounds.size.height) as f64).max(1.0);
                    MANAGER.with(|m| {
                        let mut mgr = m.borrow_mut();
                        mgr.drag = Some(DragState {
                            window_id,
                            row_index,
                            start_win_y,
                            row_height,
                            moved: false,
                            pending_collapse,
                            last_move_to: -1,
                        });
                    });
                });

                let actions_move = actions.clone();
                window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, window, _| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    enum MoveAction {
                        None,
                        Update {
                            position: f64,
                            starting: bool,
                            target: Option<i64>,
                        },
                        Cancel,
                    }
                    let action = MANAGER.with(|m| {
                        let mut mgr = m.borrow_mut();
                        let Some(drag) = mgr.drag.as_mut() else {
                            return MoveAction::None;
                        };
                        if drag.window_id != window_id || drag.row_index != row_index {
                            return MoveAction::None;
                        }
                        if ev.pressed_button != Some(gpui::MouseButton::Left) {
                            let had = drag.moved;
                            mgr.drag.take();
                            return if had {
                                MoveAction::Cancel
                            } else {
                                MoveAction::None
                            };
                        }
                        let cur_y = f32::from(ev.position.y) as f64;
                        let dy = cur_y - drag.start_win_y;
                        if !drag.moved && dy.abs() < DRAG_THRESHOLD_PX {
                            return MoveAction::None;
                        }
                        let starting = !drag.moved;
                        drag.moved = true;
                        drag.pending_collapse = false;
                        let position = (row_index as f64 + dy / drag.row_height)
                            .clamp(0.0, (row_count - 1).max(0) as f64);
                        let target = (position + 0.5).floor() as i64;
                        let next_move_to = if target == row_index { -1 } else { target };
                        let changed = next_move_to != drag.last_move_to;
                        drag.last_move_to = next_move_to;
                        MoveAction::Update {
                            position,
                            starting,
                            target: changed.then_some(next_move_to),
                        }
                    });
                    match action {
                        MoveAction::None => {}
                        MoveAction::Update {
                            position,
                            starting,
                            target,
                        } => {
                            (actions_move.set_move_position)(position * logical_row_height);
                            if starting {
                                (actions_move.set_move_from)(row_index);
                            }
                            if let Some(target) = target {
                                (actions_move.set_move_to)(target);
                            }
                            window.refresh();
                        }
                        MoveAction::Cancel => clear_preview(&actions_move, window),
                    }
                });

                let actions_exit = actions.clone();
                window.on_mouse_event(move |ev: &gpui::MouseExitEvent, phase, window, _| {
                    if phase == gpui::DispatchPhase::Capture
                        && ev.pressed_button != Some(gpui::MouseButton::Left)
                    {
                        cancel_drag(&actions_exit, window);
                    }
                });

                let actions_up = actions.clone();
                let select_row_up = select_row_for_up.clone();
                window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, window, _| {
                    if phase != gpui::DispatchPhase::Capture || ev.button != gpui::MouseButton::Left
                    {
                        return;
                    }
                    let finished = MANAGER.with(|m| {
                        let mut mgr = m.borrow_mut();
                        mgr.drag
                            .take_if(|d| d.window_id == window_id && d.row_index == row_index)
                    });
                    if let Some(drag) = finished {
                        if drag.moved {
                            if (0..row_count).contains(&drag.last_move_to) {
                                (actions_up.reorder)();
                            }
                            clear_preview(&actions_up, window);
                        } else if drag.pending_collapse {
                            (select_row_up)();
                            window.refresh();
                        }
                    }
                });
            },
        )
        .size_full();

        // Build floating rename popover when this row is actively being renamed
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

                let set_layer_name_key = set_layer_name.clone();
                let set_rename_open_key = set_rename_open.clone();
                let set_rename_open_out = set_rename_open.clone();
                let set_rename_open_cancel = set_rename_open.clone();
                let set_layer_name_save = set_layer_name.clone();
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
                        format!("layer-rename-popover-{row_index}").into(),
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
                                    &set_layer_name_key,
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
                            .child(layer_name_label),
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
                                        format!("layer-rename-cancel-{row_index}").into(),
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
                                        format!("layer-rename-save-{row_index}").into(),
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
                                            &set_layer_name_save,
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
            .id(gpui::ElementId::Name(
                format!("layer-surface-row-{row_index}").into(),
            ))
            .size_full()
            .cursor_pointer()
            .when(bern_gpui::tooltips_enabled(), move |el| {
                el.tooltip(move |_, cx| {
                    let title = layer_name.clone();
                    let hint = hint.clone();
                    cx.new(move |_| LayerTooltipView { title, hint, theme })
                        .into()
                })
            })
            .child(interaction_layer)
            .children(rename_popover)
    }
}

pub fn render(props: Props, actions: Actions, theme: Theme) -> impl gpui::IntoElement {
    gpui::ViewElement::new(LayerSurfaceView {
        props,
        actions,
        theme,
    })
}
