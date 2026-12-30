//! Preferences Tab: Customizable Left Toolbar visibility, ordering, presets, and live preview rail.

use crate::state::StudioDraft;
use crate::tool_bar::{
    tool_glyph_icon_16, tool_glyph_icon_16_props, tool_name_text, tool_name_text_props,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PreferenceItemId, PreferencesTab, ToolbarToolItem};

/// Search-result entry row that jumps directly to the Toolbar tab.
#[component]
pub fn pref_row_toolbar_customize_entry(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                if app.preferences.highlighted_item == PreferenceItemId::ToolbarCustomize {
                    Row(gap: 6, align: center) {
                        Stack(variant: active_accent_line, width: 3, height: 16) {}
                        Text(
                            content: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                            color: accent,
                            bold: true,
                        )
                    }
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                    )
                }
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "已显示 {v} / {t}",
                            "zh-Hant" => "已顯示 {v} / {t}",
                            "en" => "{v} / {t} shown",
                            "ja" => "{v} / {t} 表示",
                            "ko" => "{v} / {t} 표시";
                            v: app.toolbar.visible_count,
                            t: app.toolbar.total_count
                        },
                        style: code,
                        emphasis: secondary,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: pref_search_open_toolbar,
                        label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Customize", "ja" => "編集", "ko" => "편집" },
                        height: 26,
                        variant: sharp_btn,
                    ) => app.set_preferences_tab(PreferencesTab::Toolbar)
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    if app.preferences.highlighted_item == PreferenceItemId::ToolbarCustomize {
                        Row(gap: 6, align: center) {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                                color: accent,
                                bold: true,
                                lines: 1,
                            )
                        }
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Toolbar", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                            lines: 1,
                        )
                    }
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "已显示 {v} / {t}",
                        "zh-Hant" => "已顯示 {v} / {t}",
                        "en" => "{v} / {t} shown",
                        "ja" => "{v} / {t} 表示",
                        "ko" => "{v} / {t} 표시";
                        v: app.toolbar.visible_count,
                        t: app.toolbar.total_count
                    },
                    style: code,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Button(
                    id: pref_search_open_toolbar_wide,
                    label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Customize", "ja" => "編集", "ko" => "편집" },
                    height: 26,
                    variant: sharp_btn,
                ) => app.set_preferences_tab(PreferencesTab::Toolbar)
            }
        }
    }
}

/// Top 3-segment preset bar (`Minimal | Standard | All`).
#[component]
pub fn pref_toolbar_preset_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.toolbar.active_preset == "minimal" {
                    Button(
                        id: pref_tb_preset_minimal_on,
                        label: tr! { "zh-Hans" => "精简", "zh-Hant" => "精簡", "en" => "Minimal", "ja" => "ミニマル", "ko" => "간소화" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.apply_toolbar_preset("minimal")
                } else {
                    Button(
                        id: pref_tb_preset_minimal_off,
                        label: tr! { "zh-Hans" => "精简", "zh-Hant" => "精簡", "en" => "Minimal", "ja" => "ミニマル", "ko" => "간소화" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.apply_toolbar_preset("minimal")
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.toolbar.active_preset == "standard" {
                    Button(
                        id: pref_tb_preset_standard_on,
                        label: tr! { "zh-Hans" => "常规", "zh-Hant" => "常規", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.apply_toolbar_preset("standard")
                } else {
                    Button(
                        id: pref_tb_preset_standard_off,
                        label: tr! { "zh-Hans" => "常规", "zh-Hant" => "常規", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.apply_toolbar_preset("standard")
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.toolbar.active_preset == "all" {
                    Button(
                        id: pref_tb_preset_all_on,
                        label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.apply_toolbar_preset("all")
                } else {
                    Button(
                        id: pref_tb_preset_all_off,
                        label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.apply_toolbar_preset("all")
                }
            }
        }
    }
}

/// Single reorderable row: `[icon] [tool name] <Spacer> [↑] [↓] [Switch]`.
#[component]
pub fn pref_toolbar_item_row(app: misarin::Client, item: ToolbarToolItem) -> impl View {
    ui! {
        Row(gap: 10, padding_x: 10, padding_y: 4, height: 36, align: center) {
            Stack(width: 22, height: 22, align: center) {
                tool_glyph_icon_16(tool: item.tool, muted: !item.visible)
            }
            tool_name_text(tool: item.tool, muted: !item.visible)
            Spacer
            Row(gap: 2, align: center) {
                IconButton(
                    id: pref_tb_move_up,
                    icon: "chevron.up",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: !item.is_first,
                    variant: sharp_tool,
                    label: tr! { "zh-Hans" => "上移", "zh-Hant" => "上移", "en" => "Move Up", "ja" => "上へ移動", "ko" => "위로 이동" },
                ) => app.reorder_toolbar_tool(item.index, item.prev_index)
                IconButton(
                    id: pref_tb_move_down,
                    icon: "chevron.down",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: !item.is_last,
                    variant: sharp_tool,
                    label: tr! { "zh-Hans" => "下移", "zh-Hant" => "下移", "en" => "Move Down", "ja" => "下へ移動", "ko" => "아래로 이동" },
                ) => app.reorder_toolbar_tool(item.index, item.next_index)
            }
            Switch(
                id: pref_tb_visible_toggle,
                label: item.id,
                label_hidden: true,
                checked: item.visible,
            ) => app.set_toolbar_tool_visible(item.id, item.visible)
        }
    }
}

/// Live right-side miniature rail reflecting exact visible tools, order, and default group dividers.
#[component]
pub fn pref_toolbar_live_preview(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame, width: 64) {
            Column(gap: 4, padding_x: 4, padding_y: 8, width: 62, align: center) {
                ScrollView(indicators: hidden) {
                    Column(gap: 2, align: center) {
                        ForEach(items: app.toolbar.visible_items, key: id) |item| {
                            Column(gap: 2, align: center) {
                                Stack(width: 28, height: 28, align: center) {
                                    tool_glyph_icon_16(tool: item.tool, muted: false)
                                }
                                if item.divider_after {
                                    Stack(variant: pref_rule_line, width: 32, height: 1) {}
                                }
                            }
                        }
                    }
                }
                Divider
                Canvas(width: 34, height: 32) {
                    Shape(kind: rect, x: 14, y: 12, width: 15, height: 15, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                    Shape(kind: rect, x: 5, y: 4, width: 16, height: 16, fill: accent, stroke: control.border, stroke_width: 1)
                }
            }
        }
    }
}

/// Wide expanded layout: fixed top controls + independently scrolling reorderable list + pinned live rail preview.
#[component]
pub fn pref_toolbar_wide(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10, padding_x: 24, padding_y: 16) {
            // Section header
            Row(gap: 8, align: center) {
                if app.preferences.highlighted_item == PreferenceItemId::ToolbarCustomize {
                    Stack(variant: active_accent_line, width: 3, height: 14) {}
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "左侧工具栏",
                        "zh-Hant" => "左側工具列",
                        "en" => "Left Toolbar",
                        "ja" => "左ツールバー",
                        "ko" => "왼쪽 도구 모음"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
            }

            // Single-row action bar: presets + count + reset
            Row(gap: 10, align: center) {
                pref_toolbar_preset_bar(app: app)
                Spacer
                Text(
                    content: tr! {
                        "zh-Hans" => "已显示 {v} / {t}",
                        "zh-Hant" => "已顯示 {v} / {t}",
                        "en" => "{v} / {t} shown",
                        "ja" => "{v} / {t} 表示",
                        "ko" => "{v} / {t} 표시";
                        v: app.toolbar.visible_count,
                        t: app.toolbar.total_count
                    },
                    style: code,
                    emphasis: secondary,
                    lines: 1,
                )
                Button(
                    id: pref_tb_reset,
                    label: tr! {
                        "zh-Hans" => "恢复默认",
                        "zh-Hant" => "恢復預設",
                        "en" => "Reset",
                        "ja" => "初期化",
                        "ko" => "초기화"
                    },
                    height: 26,
                    variant: sharp_micro,
                ) => app.reset_toolbar_config()
            }

            Divider

            // Left reorderable list + Right live rail preview
            Row(gap: 14, align: top) {
                Stack(variant: pref_table_frame) {
                    ScrollView {
                        Reorderable(
                            id: pref_toolbar_reorder,
                            label: tr! {
                                "zh-Hans" => "左侧工具栏顺序",
                                "zh-Hant" => "左側工具列順序",
                                "en" => "Left Toolbar Order",
                                "ja" => "左ツールバーの並び順",
                                "ko" => "왼쪽 도구 모음 순서"
                            },
                            items: app.toolbar.items,
                            key: id,
                            move_from: draft.toolbar_move_from,
                            move_to: draft.toolbar_move_to,
                            move_buttons: false,
                        ) |item| {
                            pref_toolbar_item_row(app: app, item: item)
                        } => app.reorder_toolbar_tool(draft.toolbar_move_from, draft.toolbar_move_to)
                    }
                }

                pref_toolbar_live_preview(app: app)
            }
        }
    }
}

/// Compact portrait layout: preset bar + count/reset + full reorderable list (no side preview).
#[component]
pub fn pref_toolbar_compact(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            Row(gap: 8, align: center) {
                pref_toolbar_preset_bar(app: app)
                Spacer
            }
            Row(gap: 8, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "已显示 {v} / {t}",
                        "zh-Hant" => "已顯示 {v} / {t}",
                        "en" => "{v} / {t} shown",
                        "ja" => "{v} / {t} 表示",
                        "ko" => "{v} / {t} 표시";
                        v: app.toolbar.visible_count,
                        t: app.toolbar.total_count
                    },
                    style: code,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Button(
                    id: pref_tb_reset_compact,
                    label: tr! {
                        "zh-Hans" => "恢复默认",
                        "zh-Hant" => "恢復預設",
                        "en" => "Reset",
                        "ja" => "初期化",
                        "ko" => "초기화"
                    },
                    height: 26,
                    variant: sharp_micro,
                ) => app.reset_toolbar_config()
            }

            Divider

            Stack(variant: pref_table_frame) {
                Reorderable(
                    id: pref_toolbar_reorder_compact,
                    label: tr! {
                        "zh-Hans" => "左侧工具栏顺序",
                        "zh-Hant" => "左側工具列順序",
                        "en" => "Left Toolbar Order",
                        "ja" => "左ツールバーの並び順",
                        "ko" => "왼쪽 도구 모음 순서"
                    },
                    items: app.toolbar.items,
                    key: id,
                    move_from: draft.toolbar_move_from,
                    move_to: draft.toolbar_move_to,
                    move_buttons: false,
                ) |item| {
                    pref_toolbar_item_row(app: app, item: item)
                } => app.reorder_toolbar_tool(draft.toolbar_move_from, draft.toolbar_move_to)
            }
        }
    }
}

/// Tab: Toolbar customization.
#[component]
pub fn preferences_toolbar_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            pref_toolbar_compact(app: app)
        } else {
            pref_toolbar_wide(app: app)
        }
    }
}
