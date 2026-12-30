//! Photoshop-faithful Actions panel (`actions_panel`):
//! - 30px header bar with minimal live status badge (hidden when idle) and complete PS panel menu
//! - Dual body mode: Button Mode (8-color full-width action buttons) & 4-level collapsible tree
//!   (Set -> Action -> Reorderable Steps -> Parameter details) with PS dual-column check & modal gutter
//! - 30px 6-icon bottom control bar in strict Photoshop order:
//!   Stop / Record / Play / New Set / New Action / Delete.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, ActionExecutionStatus, ActionItemSummary, ActionLabelColor, ActionSetSummary,
    ActionStepSummary, DialogKind,
};

/// Main Photoshop-style Actions panel (shared by desktop dock, iPad inspector, and phone sheet).
#[component(cached)]
pub fn actions_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                actions_panel_header(app: app)
                Divider

                if app.actions.button_mode {
                    actions_button_mode_list(app: app)
                } else {
                    actions_tree_list(app: app)
                }

                if app.actions.last_error != "" || app.actions.status_message != "" {
                    Divider
                    Stack(variant: status_strip, height: 22) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, height: 22, align: center) {
                            if app.actions.last_error != "" {
                                Label(
                                    title: app.actions.last_error,
                                    icon: "exclamationmark.triangle",
                                    style: caption2,
                                    color: status.error,
                                )
                            } else {
                                Text(
                                    content: app.actions.status_message,
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            Spacer
                        }
                    }
                }

                Divider
                actions_panel_footer(app: app)
            }
        }
    }
}

/// 30px top bar: Actions title, non-idle status indicator, and full Photoshop panel hamburger menu.
#[component]
pub fn actions_panel_header(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: tab_strip, height: 30) {
            Row(gap: 6, padding_x: 8, padding_y: 0, height: 30, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "动作",
                        "zh-Hant" => "動作",
                        "en" => "Actions",
                        "ja" => "アクション",
                        "ko" => "액션"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )

                if app.actions.status == ActionExecutionStatus::Recording {
                    Stack(variant: action_rec_dot, width: 7, height: 7) {}
                    Stack(variant: sharp_tag_error) {
                        Row(padding_x: 5, padding_y: 1, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{s}",
                                    "zh-Hant" => "{s}",
                                    "en" => "{s}",
                                    "ja" => "{s}",
                                    "ko" => "{s}";
                                    s: app.actions.status
                                },
                                style: caption2,
                                color: status.error,
                                lines: 1,
                            )
                        }
                    }
                } else if app.actions.status != ActionExecutionStatus::Idle {
                    Stack(variant: sharp_tag_accent) {
                        Row(padding_x: 5, padding_y: 1, align: center) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{s}",
                                    "zh-Hant" => "{s}",
                                    "en" => "{s}",
                                    "ja" => "{s}",
                                    "ko" => "{s}";
                                    s: app.actions.status
                                },
                                style: caption2,
                                lines: 1,
                            )
                        }
                    }
                }

                Spacer

                Menu(
                    id: actions_panel_menu,
                    label: tr! {
                        "zh-Hans" => "动作面板菜单",
                        "zh-Hant" => "動作面板選單",
                        "en" => "Actions Panel Menu",
                        "ja" => "アクションパネルメニュー",
                        "ko" => "액션 패널 메뉴"
                    },
                    icon: "ellipsis",
                    style: icon,
                ) {
                    MenuItem(
                        id: act_menu_btn_mode,
                        label: tr! {
                            "zh-Hans" => "按钮模式",
                            "zh-Hant" => "按鈕模式",
                            "en" => "Button Mode",
                            "ja" => "ボタンモード",
                            "ko" => "버튼 모드"
                        },
                        checked: app.actions.button_mode,
                    ) => app.set_actions_button_mode(!app.actions.button_mode)
                    MenuItem(
                        id: act_menu_tool_rec,
                        label: tr! {
                            "zh-Hans" => "允许录制画布作画",
                            "zh-Hant" => "允許錄製畫布作畫",
                            "en" => "Allow Tool Recording",
                            "ja" => "ツールの記録を許可",
                            "ko" => "도구 기록 허용"
                        },
                        checked: app.actions.allow_tool_recording,
                    ) => app.set_allow_tool_recording(!app.actions.allow_tool_recording)

                    Divider

                    MenuItem(
                        id: act_menu_new_action,
                        label: tr! {
                            "zh-Hans" => "新建动作…",
                            "zh-Hant" => "新增動作…",
                            "en" => "New Action…",
                            "ja" => "新規アクション…",
                            "ko" => "새 액션…"
                        },
                    ) => app.open_dialog(DialogKind::NewAction)
                    MenuItem(
                        id: act_menu_new_set,
                        label: tr! {
                            "zh-Hans" => "新建动作组…",
                            "zh-Hant" => "新增動作組…",
                            "en" => "New Set…",
                            "ja" => "新規セット…",
                            "ko" => "새 세트…"
                        },
                    ) => app.open_dialog(DialogKind::NewActionSet)
                    MenuItem(
                        id: act_menu_options,
                        label: tr! {
                            "zh-Hans" => "动作选项…",
                            "zh-Hant" => "動作選項…",
                            "en" => "Action Options…",
                            "ja" => "アクションオプション…",
                            "ko" => "액션 옵션…"
                        },
                        enabled: app.actions.selected_action_id != "",
                    ) => app.open_dialog(DialogKind::ActionOptions)
                    MenuItem(
                        id: act_menu_dup_action,
                        label: tr! {
                            "zh-Hans" => "复制动作",
                            "zh-Hant" => "複製動作",
                            "en" => "Duplicate Action",
                            "ja" => "アクションを複製",
                            "ko" => "액션 복제"
                        },
                        enabled: app.actions.selected_action_id != "",
                    ) => app.duplicate_action(app.actions.selected_action_id)
                    MenuItem(
                        id: act_menu_dup_set,
                        label: tr! {
                            "zh-Hans" => "复制动作组",
                            "zh-Hant" => "複製動作組",
                            "en" => "Duplicate Set",
                            "ja" => "セットを複製",
                            "ko" => "세트 복제"
                        },
                        enabled: app.actions.selected_set_id != "",
                    ) => app.duplicate_action_set(app.actions.selected_set_id)
                    MenuItem(
                        id: act_menu_del_step,
                        label: tr! {
                            "zh-Hans" => "删除步骤",
                            "zh-Hant" => "刪除步驟",
                            "en" => "Delete Step",
                            "ja" => "手順を削除",
                            "ko" => "단계 삭제"
                        },
                        role: destructive,
                        enabled: app.actions.selected_step_id != "" && app.actions.selected_action_id != "",
                    ) => app.delete_action_step(app.actions.selected_action_id, app.actions.selected_step_id)
                    MenuItem(
                        id: act_menu_del_action,
                        label: tr! {
                            "zh-Hans" => "删除动作",
                            "zh-Hant" => "刪除動作",
                            "en" => "Delete Action",
                            "ja" => "アクションを削除",
                            "ko" => "액션 삭제"
                        },
                        role: destructive,
                        enabled: app.actions.selected_action_id != "",
                    ) => app.delete_action(app.actions.selected_action_id)
                    MenuItem(
                        id: act_menu_del_set,
                        label: tr! {
                            "zh-Hans" => "删除动作组",
                            "zh-Hant" => "刪除動作組",
                            "en" => "Delete Set",
                            "ja" => "セットを削除",
                            "ko" => "세트 삭제"
                        },
                        role: destructive,
                        enabled: app.actions.selected_set_id != "",
                    ) => app.delete_action_set(app.actions.selected_set_id)

                    Divider

                    MenuItem(
                        id: act_menu_start_rec,
                        label: tr! {
                            "zh-Hans" => "开始录制",
                            "zh-Hant" => "開始錄製",
                            "en" => "Start Recording",
                            "ja" => "記録を開始",
                            "ko" => "기록 시작"
                        },
                        enabled: app.actions.selected_action_id != "" && app.actions.status != ActionExecutionStatus::Recording,
                    ) => app.start_action_recording(app.actions.selected_action_id)
                    MenuItem(
                        id: act_menu_stop_rec,
                        label: tr! {
                            "zh-Hans" => "停止录制",
                            "zh-Hant" => "停止錄製",
                            "en" => "Stop Recording",
                            "ja" => "記録を中止",
                            "ko" => "기록 정지"
                        },
                        enabled: app.actions.status == ActionExecutionStatus::Recording,
                    ) => app.stop_action_recording()
                    MenuItem(
                        id: act_menu_play,
                        label: tr! {
                            "zh-Hans" => "播放选定项",
                            "zh-Hant" => "播放選取項目",
                            "en" => "Play Selection",
                            "ja" => "選択項目を再生",
                            "ko" => "선택 항목 재생"
                        },
                        enabled: app.actions.selected_action_id != "" && app.actions.status != ActionExecutionStatus::Recording,
                    ) => app.play_selected_action()
                    MenuItem(
                        id: act_menu_playback_opts,
                        label: tr! {
                            "zh-Hans" => "播放选项…",
                            "zh-Hant" => "播放選項…",
                            "en" => "Playback Options…",
                            "ja" => "再生オプション…",
                            "ko" => "재생 옵션…"
                        },
                    ) => app.open_dialog(DialogKind::ActionPlaybackOptions)

                    Divider

                    MenuItem(
                        id: act_menu_ins_menu,
                        label: tr! {
                            "zh-Hans" => "插入菜单项目…",
                            "zh-Hant" => "插入選單項目…",
                            "en" => "Insert Menu Item…",
                            "ja" => "メニュー項目を挿入…",
                            "ko" => "메뉴 항목 삽입…"
                        },
                        enabled: app.actions.selected_action_id != "",
                    ) => app.open_dialog(DialogKind::InsertActionMenuItem)
                    MenuItem(
                        id: act_menu_ins_stop,
                        label: tr! {
                            "zh-Hans" => "插入停止…",
                            "zh-Hant" => "插入停止…",
                            "en" => "Insert Stop…",
                            "ja" => "中止を挿入…",
                            "ko" => "정지 삽입…"
                        },
                        enabled: app.actions.selected_action_id != "",
                    ) => app.open_dialog(DialogKind::InsertActionStop)
                    MenuItem(
                        id: act_menu_ins_script,
                        label: tr! {
                            "zh-Hans" => "插入脚本（bern.cli）…",
                            "zh-Hant" => "插入指令碼（bern.cli）…",
                            "en" => "Insert Script (bern.cli)…",
                            "ja" => "スクリプトを挿入 (bern.cli)…",
                            "ko" => "스크립트 삽입 (bern.cli)…"
                        },
                        enabled: app.actions.selected_action_id != "",
                    ) => app.open_dialog(DialogKind::InsertActionScript)

                    Divider

                    MenuItem(
                        id: act_menu_load,
                        label: tr! {
                            "zh-Hans" => "载入动作（.mra / .atn）…",
                            "zh-Hant" => "載入動作（.mra / .atn）…",
                            "en" => "Load Actions (.mra / .atn)…",
                            "ja" => "アクションを読み込み (.mra / .atn)…",
                            "ko" => "액션 불러오기 (.mra / .atn)…"
                        },
                        pick: draft.import_actions_file,
                        files: ".mra .atn .json",
                    ) => draft.actions_import_pick_trigger.add(1)
                    MenuItem(
                        id: act_menu_save,
                        label: tr! {
                            "zh-Hans" => "存储动作组（.mra）…",
                            "zh-Hant" => "儲存動作組（.mra）…",
                            "en" => "Save Actions (.mra)…",
                            "ja" => "アクションを保存 (.mra)…",
                            "ko" => "액션 저장 (.mra)…"
                        },
                        save: draft.export_action_set_path,
                        suggested_name: tr! {
                            "zh-Hans" => "actions.mra",
                            "zh-Hant" => "actions.mra",
                            "en" => "actions.mra",
                            "ja" => "actions.mra",
                            "ko" => "actions.mra"
                        },
                        enabled: app.actions.selected_set_id != "",
                    ) => app.export_action_set(app.actions.selected_set_id, draft.export_action_set_path)
                    MenuItem(
                        id: act_menu_reset,
                        label: tr! {
                            "zh-Hans" => "复位默认动作",
                            "zh-Hant" => "重設預設動作",
                            "en" => "Reset Actions",
                            "ja" => "アクションを初期化",
                            "ko" => "액션 재설정"
                        },
                    ) => app.reset_default_actions()
                    MenuItem(
                        id: act_menu_clear_all,
                        label: tr! {
                            "zh-Hans" => "清除所有动作",
                            "zh-Hant" => "清除所有動作",
                            "en" => "Clear All Actions",
                            "ja" => "すべてのアクションを消去",
                            "ko" => "모든 액션 지우기"
                        },
                        role: destructive,
                    ) => app.clear_all_actions()
                }
            }
        }
    }
}

/// Mode A: Photoshop Button Mode — single-click color-coded action buttons.
#[component]
pub fn actions_button_mode_list(app: misarin::Client) -> impl View {
    ui! {
        ScrollView(indicators: hidden) {
            Column(gap: 6, padding: 6) {
                ForEach(items: app.actions.sets, key: id) |set| {
                    Column(gap: 6) {
                        ForEach(items: set.actions, key: id) |action| {
                            actions_button_mode_item(app: app, action: action)
                        }
                    }
                }
            }
        }
    }
}

/// Single colored button in Button Mode matching PS 8-color action label tags.
#[component]
pub fn actions_button_mode_item(app: misarin::Client, action: ActionItemSummary) -> impl View {
    ui! {
        match action.color {
            ActionLabelColor::None => {
                Button(id: act_btn_none, label: action.name, width: fill, height: 26, variant: action_btn_none) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Red => {
                Button(id: act_btn_red, label: action.name, width: fill, height: 26, variant: action_btn_red) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Orange => {
                Button(id: act_btn_orange, label: action.name, width: fill, height: 26, variant: action_btn_orange) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Yellow => {
                Button(id: act_btn_yellow, label: action.name, width: fill, height: 26, variant: action_btn_yellow) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Green => {
                Button(id: act_btn_green, label: action.name, width: fill, height: 26, variant: action_btn_green) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Blue => {
                Button(id: act_btn_blue, label: action.name, width: fill, height: 26, variant: action_btn_blue) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Purple => {
                Button(id: act_btn_purple, label: action.name, width: fill, height: 26, variant: action_btn_purple) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
            ActionLabelColor::Gray => {
                Button(id: act_btn_gray, label: action.name, width: fill, height: 26, variant: action_btn_gray) {
                    actions_button_mode_label(action: action)
                } => app.play_action(action.id)
            }
        }
    }
}

#[component]
pub fn actions_button_mode_label(action: ActionItemSummary) -> impl View {
    ui! {
        Row(gap: 6, padding_x: 4, align: center) {
            Text(content: action.name, style: caption, lines: 1)
            Spacer
            if action.shortcut != "" {
                Text(content: action.shortcut, style: code, lines: 1)
            }
        }
    }
}

/// Mode B: Classic Photoshop 4-level collapsible tree (Set -> Action -> Reorderable Steps -> Details).
#[component]
pub fn actions_tree_list(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        ScrollView(indicators: hidden) {
            Column(gap: 0) {
                ForEach(items: app.actions.sets, key: id) |set| {
                    Column(gap: 0) {
                        action_set_row(app: app, set: set)
                        if set.expanded {
                            Column(gap: 0) {
                                ForEach(items: set.actions, key: id) |action| {
                                    Column(gap: 0) {
                                        action_item_row(app: app, action: action)
                                        if action.expanded {
                                            if action.step_count <= 120 {
                                                Reorderable(
                                                    id: action_steps_reorder,
                                                    label: tr! {
                                                        "zh-Hans" => "动作步骤",
                                                        "zh-Hant" => "動作步驟",
                                                        "en" => "Action Steps",
                                                        "ja" => "アクション手順",
                                                        "ko" => "액션 단계"
                                                    },
                                                    items: action.steps,
                                                    key: id,
                                                    move_from: draft.action_step_move_from,
                                                    move_to: draft.action_step_move_to,
                                                ) |step| {
                                                    action_step_row(app: app, action: action, step: step)
                                                } => app.reorder_action_step(action.id, draft.action_step_move_from, draft.action_step_move_to)
                                            } else {
                                                // Large actions (>120 steps): render via lazy virtualized Column/ForEach
                                                // so SwiftUI/WinUI never blocks the main thread constructing eager VStack rows.
                                                Column(gap: 0) {
                                                    ForEach(items: action.steps, key: id) |step| {
                                                        action_step_row(app: app, action: action, step: step)
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Level 1: Action Set row with disclosure triangle, folder icon, name, and ContextMenu.
#[component]
pub fn action_set_row(app: misarin::Client, set: ActionSetSummary) -> impl View {
    ui! {
        if app.actions.selected_set_id == set.id && app.actions.selected_action_id == "" {
            Stack(variant: action_set_row_selected) {
                action_set_row_inner(app: app, set: set)
            }
        } else {
            Stack(variant: action_set_row) {
                action_set_row_inner(app: app, set: set)
            }
        }
    }
}

#[component]
pub fn action_set_row_inner(app: misarin::Client, set: ActionSetSummary) -> impl View {
    ui! {
        Row(gap: 2, padding_x: 4, padding_y: 2, height: 24, align: center) {
            // Align with the dual 16px PS left gutter
            Stack(width: 34, height: 16) {}

            if set.expanded {
                IconButton(
                    id: act_set_collapse,
                    icon: "chevron.down",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_twisty,
                    label: tr! { "zh-Hans" => "折叠组", "zh-Hant" => "收合組", "en" => "Collapse Set", "ja" => "セットを折りたたむ", "ko" => "세트 접기" },
                ) => app.toggle_action_set_expanded(set.id)
            } else {
                IconButton(
                    id: act_set_expand,
                    icon: "chevron.right",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_twisty,
                    label: tr! { "zh-Hans" => "展开组", "zh-Hant" => "展開組", "en" => "Expand Set", "ja" => "セットを展開", "ko" => "세트 펼치기" },
                ) => app.toggle_action_set_expanded(set.id)
            }

            Label(
                title: set.name,
                icon: "folder",
                style: caption,
                display: icon,
            )

            Button(
                id: act_set_select,
                label: set.name,
                width: fill,
                height: 22,
                variant: layer_name_active,
            ) {
                Row(gap: 4, align: center) {
                    Text(content: set.name, style: caption, bold: true, lines: 1)
                    Spacer
                }
            } => app.select_action_set(set.id)

            ContextMenu {
                MenuItem(
                    id: cm_set_new_act,
                    label: tr! { "zh-Hans" => "新建动作…", "zh-Hant" => "新增動作…", "en" => "New Action…", "ja" => "新規アクション…", "ko" => "새 액션…" },
                ) => app.open_dialog(DialogKind::NewAction)
                MenuItem(
                    id: cm_set_dup,
                    label: tr! { "zh-Hans" => "复制动作组", "zh-Hant" => "複製動作組", "en" => "Duplicate Set", "ja" => "セットを複製", "ko" => "세트 복제" },
                ) => app.duplicate_action_set(set.id)
                Divider
                MenuItem(
                    id: cm_set_del,
                    label: tr! { "zh-Hans" => "删除动作组", "zh-Hant" => "刪除動作組", "en" => "Delete Set", "ja" => "セットを削除", "ko" => "세트 삭제" },
                    role: destructive,
                ) => app.delete_action_set(set.id)
            }
        }
    }
}

/// Level 2: Action row with PS dual-column check + modal control, disclosure triangle, color dot, name, shortcut.
#[component]
pub fn action_item_row(app: misarin::Client, action: ActionItemSummary) -> impl View {
    ui! {
        if action.is_playing {
            Stack(variant: action_row_playing) {
                action_item_row_inner(app: app, action: action)
            }
        } else if app.actions.selected_action_id == action.id && app.actions.selected_step_id == "" {
            Stack(variant: action_row_selected) {
                action_item_row_inner(app: app, action: action)
            }
        } else {
            Stack(variant: action_row) {
                action_item_row_inner(app: app, action: action)
            }
        }
    }
}

#[component]
pub fn action_item_row_inner(app: misarin::Client, action: ActionItemSummary) -> impl View {
    ui! {
        Row(gap: 2, padding_x: 4, padding_y: 2, height: 24, align: center) {
            // PS Column 1: Enable/Disable item checkmark
            if action.enabled {
                IconButton(
                    id: act_chk_on,
                    icon: "checkmark",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_check_on,
                    label: tr! { "zh-Hans" => "切换动作启用", "zh-Hant" => "切換動作啟用", "en" => "Toggle Action Enabled", "ja" => "アクション有効切替", "ko" => "액션 사용 전환" },
                ) => app.toggle_action_enabled(action.id)
            } else {
                IconButton(
                    id: act_chk_off,
                    icon: "checkmark",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_check_off,
                    label: tr! { "zh-Hans" => "切换动作启用", "zh-Hant" => "切換動作啟用", "en" => "Toggle Action Enabled", "ja" => "アクション有効切替", "ko" => "액션 사용 전환" },
                ) => app.toggle_action_enabled(action.id)
            }

            // PS Column 2: Modal dialog control (0 = off, 1 = partial red, 2 = on)
            if action.modal_state == 2 {
                IconButton(
                    id: act_modal_on,
                    icon: "slider.horizontal.3",
                    font_size: 9,
                    height: 16,
                    variant: action_modal_on,
                    label: tr! { "zh-Hans" => "切换对话开/关", "zh-Hant" => "切換對話開/關", "en" => "Toggle Dialog On/Off", "ja" => "ダイアログ切替", "ko" => "대화 상자 전환" },
                ) => app.toggle_action_modal_control(action.id)
            } else if action.modal_state == 1 {
                IconButton(
                    id: act_modal_partial,
                    icon: "slider.horizontal.3",
                    font_size: 9,
                    height: 16,
                    variant: action_modal_partial,
                    label: tr! { "zh-Hans" => "切换对话开/关", "zh-Hant" => "切換對話開/關", "en" => "Toggle Dialog On/Off", "ja" => "ダイアログ切替", "ko" => "대화 상자 전환" },
                ) => app.toggle_action_modal_control(action.id)
            } else {
                IconButton(
                    id: act_modal_off,
                    icon: "slider.horizontal.3",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_modal_off,
                    label: tr! { "zh-Hans" => "切换对话开/关", "zh-Hant" => "切換對話開/關", "en" => "Toggle Dialog On/Off", "ja" => "ダイアログ切替", "ko" => "대화 상자 전환" },
                ) => app.toggle_action_modal_control(action.id)
            }

            // Compact indent + disclosure triangle
            Stack(width: 2, height: 16) {}
            if action.expanded {
                IconButton(
                    id: act_collapse,
                    icon: "chevron.down",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_twisty,
                    label: tr! { "zh-Hans" => "折叠动作", "zh-Hant" => "收合動作", "en" => "Collapse Action", "ja" => "アクションを折りたたむ", "ko" => "액션 접기" },
                ) => app.toggle_action_expanded(action.id)
            } else {
                IconButton(
                    id: act_expand,
                    icon: "chevron.right",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_twisty,
                    label: tr! { "zh-Hans" => "展开动作", "zh-Hant" => "展開動作", "en" => "Expand Action", "ja" => "アクションを展開", "ko" => "액션 펼치기" },
                ) => app.toggle_action_expanded(action.id)
            }

            action_color_dot(color: action.color)

            if action.is_recording {
                Stack(variant: action_rec_dot, width: 6, height: 6) {}
            }

            Button(
                id: act_select,
                label: action.name,
                width: fill,
                height: 22,
                variant: layer_name_active,
            ) {
                Row(gap: 4, align: center) {
                    Text(content: action.name, style: caption, lines: 1)
                    Spacer
                    if action.shortcut != "" {
                        Text(content: action.shortcut, style: code, emphasis: secondary, lines: 1)
                    }
                }
            } => app.select_action(action.id)

            ContextMenu {
                MenuItem(
                    id: cm_act_play,
                    label: tr! { "zh-Hans" => "播放", "zh-Hant" => "播放", "en" => "Play", "ja" => "再生", "ko" => "재생" },
                ) => app.play_action(action.id)
                MenuItem(
                    id: cm_act_opts,
                    label: tr! { "zh-Hans" => "动作选项…", "zh-Hant" => "動作選項…", "en" => "Action Options…", "ja" => "アクションオプション…", "ko" => "액션 옵션…" },
                ) => app.open_dialog(DialogKind::ActionOptions)
                MenuItem(
                    id: cm_act_dup,
                    label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" },
                ) => app.duplicate_action(action.id)
                Divider
                MenuItem(
                    id: cm_act_del,
                    label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                    role: destructive,
                ) => app.delete_action(action.id)
            }
        }
    }
}

/// Level 3 & 4: Action step row (reorderable) + expandable parameter details.
#[component]
pub fn action_step_row(
    app: misarin::Client,
    action: ActionItemSummary,
    step: ActionStepSummary,
) -> impl View {
    ui! {
        Column(gap: 0) {
            if step.is_playing {
                Stack(variant: action_row_playing) {
                    action_step_row_inner(app: app, action: action, step: step)
                }
            } else if app.actions.selected_action_id == action.id && app.actions.selected_step_id == step.id {
                Stack(variant: action_row_selected) {
                    action_step_row_inner(app: app, action: action, step: step)
                }
            } else {
                Stack(variant: action_row) {
                    action_step_row_inner(app: app, action: action, step: step)
                }
            }

            if step.expanded && (step.summary != "" || step.details != "") {
                Stack(variant: action_set_row) {
                    Column(gap: 2, padding_x: 8, padding_y: 4) {
                        if step.summary != "" {
                            Text(content: step.summary, style: caption2, emphasis: secondary)
                        }
                        if step.details != "" {
                            Text(content: step.details, style: code, emphasis: secondary)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn action_step_row_inner(
    app: misarin::Client,
    action: ActionItemSummary,
    step: ActionStepSummary,
) -> impl View {
    ui! {
        Row(gap: 1, padding_x: 2, padding_y: 1, height: 22, align: center) {
            // PS Column 1: Step enable checkmark
            if step.enabled {
                IconButton(
                    id: step_chk_on,
                    icon: "checkmark",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_check_on,
                    label: tr! { "zh-Hans" => "切换步骤启用", "zh-Hant" => "切換步驟啟用", "en" => "Toggle Step Enabled", "ja" => "手順有効切替", "ko" => "단계 사용 전환" },
                ) => app.toggle_action_step_enabled(action.id, step.id)
            } else {
                IconButton(
                    id: step_chk_off,
                    icon: "checkmark",
                    font_size: 9,
                    height: 16,
                    prominence: plain,
                    variant: action_check_off,
                    label: tr! { "zh-Hans" => "切换步骤启用", "zh-Hant" => "切換步驟啟用", "en" => "Toggle Step Enabled", "ja" => "手順有効切替", "ko" => "단계 사용 전환" },
                ) => app.toggle_action_step_enabled(action.id, step.id)
            }

            // PS Column 2: Step modal dialog control (only when step.has_dialog, otherwise aligned placeholder)
            if step.has_dialog {
                if step.modal_control {
                    IconButton(
                        id: step_modal_on,
                        icon: "slider.horizontal.3",
                        font_size: 9,
                        height: 16,
                        variant: action_modal_on,
                        label: tr! { "zh-Hans" => "切换步骤对话框", "zh-Hant" => "切換步驟對話方塊", "en" => "Toggle Step Dialog", "ja" => "手順ダイアログ切替", "ko" => "단계 대화 상자 전환" },
                    ) => app.toggle_action_step_modal_control(action.id, step.id)
                } else {
                    IconButton(
                        id: step_modal_off,
                        icon: "slider.horizontal.3",
                        font_size: 9,
                        height: 16,
                        prominence: plain,
                        variant: action_modal_off,
                        label: tr! { "zh-Hans" => "切换步骤对话框", "zh-Hant" => "切換步驟對話方塊", "en" => "Toggle Step Dialog", "ja" => "手順ダイアログ切替", "ko" => "단계 대화 상자 전환" },
                    ) => app.toggle_action_step_modal_control(action.id, step.id)
                }
            } else {
                Stack(width: 16, height: 16) {}
            }

            // Step parameter disclosure triangle (Reorderable leading grip already provides step indentation)
            if step.summary != "" || step.details != "" {
                if step.expanded {
                    IconButton(
                        id: step_collapse,
                        icon: "chevron.down",
                        font_size: 8,
                        height: 16,
                        prominence: plain,
                        variant: action_twisty,
                        label: tr! { "zh-Hans" => "折叠参数", "zh-Hant" => "收合參數", "en" => "Collapse Details", "ja" => "詳細を折りたたむ", "ko" => "세부 정보 접기" },
                    ) => app.toggle_action_step_expanded(action.id, step.id)
                } else {
                    IconButton(
                        id: step_expand,
                        icon: "chevron.right",
                        font_size: 8,
                        height: 16,
                        prominence: plain,
                        variant: action_twisty,
                        label: tr! { "zh-Hans" => "展开参数", "zh-Hant" => "展開參數", "en" => "Expand Details", "ja" => "詳細を展開", "ko" => "세부 정보 펼치기" },
                    ) => app.toggle_action_step_expanded(action.id, step.id)
                }
            } else {
                Stack(width: 14, height: 16) {}
            }

            Button(
                id: step_select,
                label: step.name,
                width: fill,
                height: 20,
                variant: layer_name_idle,
            ) {
                Row(gap: 0, align: center) {
                    Text(content: step.name, style: caption2, lines: 1)
                    Spacer
                }
            } => app.select_action_step(action.id, step.id)

            ContextMenu {
                MenuItem(
                    id: cm_step_play_from,
                    label: tr! { "zh-Hans" => "从此步骤开始播放", "zh-Hant" => "從此步驟開始播放", "en" => "Play From Here", "ja" => "ここから再生", "ko" => "여기서부터 재생" },
                ) => app.play_action_from_step(action.id, step.id)
                MenuItem(
                    id: cm_step_dup,
                    label: tr! { "zh-Hans" => "复制步骤", "zh-Hant" => "複製步驟", "en" => "Duplicate Step", "ja" => "手順を複製", "ko" => "단계 복제" },
                ) => app.duplicate_action_step(action.id, step.id)
                Divider
                MenuItem(
                    id: cm_step_del,
                    label: tr! { "zh-Hans" => "删除步骤", "zh-Hant" => "刪除步驟", "en" => "Delete Step", "ja" => "手順を削除", "ko" => "단계 삭제" },
                    role: destructive,
                ) => app.delete_action_step(action.id, step.id)
            }
        }
    }
}

/// Small 6x6 color tag dot matching Photoshop's 8 action label colors.
#[component]
pub fn action_color_dot(color: ActionLabelColor) -> impl View {
    ui! {
        match color {
            ActionLabelColor::None => {}
            ActionLabelColor::Red => { Stack(variant: action_dot_red, width: 6, height: 6) {} }
            ActionLabelColor::Orange => { Stack(variant: action_dot_orange, width: 6, height: 6) {} }
            ActionLabelColor::Yellow => { Stack(variant: action_dot_yellow, width: 6, height: 6) {} }
            ActionLabelColor::Green => { Stack(variant: action_dot_green, width: 6, height: 6) {} }
            ActionLabelColor::Blue => { Stack(variant: action_dot_blue, width: 6, height: 6) {} }
            ActionLabelColor::Purple => { Stack(variant: action_dot_purple, width: 6, height: 6) {} }
            ActionLabelColor::Gray => { Stack(variant: action_dot_gray, width: 6, height: 6) {} }
        }
    }
}

/// 30px bottom control bar in strict Photoshop left-to-right order:
/// 1. Stop  2. Record  3. Play  4. New Set  5. New Action  6. Delete
#[component]
pub fn actions_panel_footer(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: status_strip, height: 30) {
            Row(gap: 2, padding_x: 6, padding_y: 0, height: 30, align: center) {
                // 1. Stop playing / recording
                if app.actions.status == ActionExecutionStatus::Recording {
                    Tooltip(
                        content: tr! { "zh-Hans" => "停止录制", "zh-Hant" => "停止錄製", "en" => "Stop Recording", "ja" => "記録を中止", "ko" => "기록 정지" },
                    ) {
                        IconButton(
                            id: act_foot_stop_rec,
                            icon: "square",
                            font_size: 12,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "停止", "zh-Hant" => "停止", "en" => "Stop", "ja" => "中止", "ko" => "정지" },
                        ) => app.stop_action_recording()
                    }
                } else {
                    Tooltip(
                        content: tr! { "zh-Hans" => "停止播放", "zh-Hant" => "停止播放", "en" => "Stop Playback", "ja" => "再生を中止", "ko" => "재생 정지" },
                    ) {
                        IconButton(
                            id: act_foot_stop_play,
                            icon: "square",
                            font_size: 12,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            enabled: app.actions.status != ActionExecutionStatus::Idle,
                            label: tr! { "zh-Hans" => "停止", "zh-Hant" => "停止", "en" => "Stop", "ja" => "中止", "ko" => "정지" },
                        ) => app.stop_action_playback()
                    }
                }

                // 2. Record
                if app.actions.status == ActionExecutionStatus::Recording {
                    Tooltip(
                        content: tr! { "zh-Hans" => "正在录制（点击停止）", "zh-Hant" => "正在錄製（點擊停止）", "en" => "Recording (Click to Stop)", "ja" => "記録中（クリックで中止）", "ko" => "기록 중 (클릭하여 정지)" },
                    ) {
                        IconButton(
                            id: act_foot_rec_on,
                            icon: "circle.fill",
                            font_size: 12,
                            height: 24,
                            prominence: plain,
                            variant: action_rec_on,
                            label: tr! { "zh-Hans" => "录制中", "zh-Hant" => "錄製中", "en" => "Recording", "ja" => "記録中", "ko" => "기록 중" },
                        ) => app.stop_action_recording()
                    }
                } else {
                    Tooltip(
                        content: tr! { "zh-Hans" => "开始录制", "zh-Hant" => "開始錄製", "en" => "Begin Recording", "ja" => "記録開始", "ko" => "기록 시작" },
                    ) {
                        IconButton(
                            id: act_foot_rec_off,
                            icon: "circle.fill",
                            font_size: 12,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            enabled: app.actions.selected_action_id != "",
                            label: tr! { "zh-Hans" => "开始录制", "zh-Hant" => "開始錄製", "en" => "Record", "ja" => "記録", "ko" => "기록" },
                        ) => app.start_action_recording(app.actions.selected_action_id)
                    }
                }

                // 3. Play selection
                Tooltip(
                    content: tr! { "zh-Hans" => "播放选定项", "zh-Hant" => "播放選取項目", "en" => "Play Selection", "ja" => "選択項目を再生", "ko" => "선택 항목 재생" },
                ) {
                    IconButton(
                        id: act_foot_play,
                        icon: "play.fill",
                        font_size: 12,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        enabled: app.actions.selected_action_id != "" && app.actions.status != ActionExecutionStatus::Recording,
                        label: tr! { "zh-Hans" => "播放", "zh-Hant" => "播放", "en" => "Play", "ja" => "再生", "ko" => "재생" },
                    ) => app.play_selected_action()
                }

                Spacer

                // 4. Create new set
                Tooltip(
                    content: tr! { "zh-Hans" => "创建新组", "zh-Hant" => "建立新組", "en" => "Create New Set", "ja" => "新規セットを作成", "ko" => "새 세트 만들기" },
                ) {
                    IconButton(
                        id: act_foot_new_set,
                        icon: "folder",
                        font_size: 13,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "新建动作组", "zh-Hant" => "新增動作組", "en" => "New Set", "ja" => "新規セット", "ko" => "새 세트" },
                    ) => app.open_dialog(DialogKind::NewActionSet)
                }

                // 5. Create new action
                Tooltip(
                    content: tr! { "zh-Hans" => "创建新动作", "zh-Hant" => "建立新動作", "en" => "Create New Action", "ja" => "新規アクションを作成", "ko" => "새 액션 만들기" },
                ) {
                    IconButton(
                        id: act_foot_new_act,
                        icon: "plus",
                        font_size: 13,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "新建动作", "zh-Hant" => "新增動作", "en" => "New Action", "ja" => "新規アクション", "ko" => "새 액션" },
                    ) => app.open_dialog(DialogKind::NewAction)
                }

                // 6. Delete selection
                if app.actions.selected_step_id != "" && app.actions.selected_action_id != "" {
                    Tooltip(
                        content: tr! { "zh-Hans" => "删除步骤", "zh-Hant" => "刪除步驟", "en" => "Delete Step", "ja" => "手順を削除", "ko" => "단계 삭제" },
                    ) {
                        IconButton(
                            id: act_foot_del_step,
                            icon: "trash",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                        ) => app.delete_action_step(app.actions.selected_action_id, app.actions.selected_step_id)
                    }
                } else if app.actions.selected_action_id != "" {
                    Tooltip(
                        content: tr! { "zh-Hans" => "删除动作", "zh-Hant" => "刪除動作", "en" => "Delete Action", "ja" => "アクションを削除", "ko" => "액션 삭제" },
                    ) {
                        IconButton(
                            id: act_foot_del_act,
                            icon: "trash",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                        ) => app.delete_action(app.actions.selected_action_id)
                    }
                } else {
                    Tooltip(
                        content: tr! { "zh-Hans" => "删除动作组", "zh-Hant" => "刪除動作組", "en" => "Delete Set", "ja" => "セットを削除", "ko" => "세트 삭제" },
                    ) {
                        IconButton(
                            id: act_foot_del_set,
                            icon: "trash",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            enabled: app.actions.selected_set_id != "",
                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                        ) => app.delete_action_set(app.actions.selected_set_id)
                    }
                }
            }
        }
    }
}
