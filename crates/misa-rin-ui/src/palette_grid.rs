//! One swatch browser for the dock, floating palette and palette manager.
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PaletteCardInfo, PaletteSwatchInfo};

#[component]
pub fn active_palette_grid(app: misarin::Client, size: f64) -> impl View {
    ui! {
        ForEach(items: app.color.palette_cards, key: id) |card| {
            if card.id == app.color.active_palette_id {
                palette_card_grid(app: app, card: card, size: size)
            }
        }
    }
}

#[component]
pub fn palette_card_grid(app: misarin::Client, card: PaletteCardInfo, size: f64) -> impl View {
    ui! {
        Column(gap: 5) {
            if let Some(edit) = card.editing_swatch {
                palette_group_editor(app: app, card_id: card.id, swatch: edit)
            } else {
                if card.has_groups {
                    // Allow all categories to wrap, including on narrow docks.
                    Flow(gap: 3) {
                        ForEach(items: card.categories, key: id) |category| {
                            if category.id == card.selected_category {
                                Button(
                                    id: palette_category_on,
                                    label: category.name,
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: category.name,
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => app.select_palette_category(card.id, category.id)
                            } else {
                                Button(
                                    id: palette_category_off,
                                    label: category.name,
                                    height: 24,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: category.name,
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => app.select_palette_category(card.id, category.id)
                            }
                        }
                    }
                    if card.show_tone_header {
                        Row(gap: 3, align: center) {
                            Spacer
                            Stack(width: 42) {
                                Text(content: tr! { "zh-Hans" => "亮部", "zh-Hant" => "亮部", "en" => "Light", "ja" => "明部", "ko" => "밝은색" }, style: caption2, emphasis: secondary, lines: 1)
                            }
                            Stack(width: 42) {
                                Text(content: tr! { "zh-Hans" => "中间色", "zh-Hant" => "中間色", "en" => "Mid", "ja" => "中間色", "ko" => "중간색" }, style: caption2, emphasis: secondary, lines: 1)
                            }
                            Stack(width: 42) {
                                Text(content: tr! { "zh-Hans" => "暗部", "zh-Hant" => "暗部", "en" => "Shade", "ja" => "暗部", "ko" => "어두운색" }, style: caption2, emphasis: secondary, lines: 1)
                            }
                        }
                    }
                    ForEach(items: card.groups, key: id) |bundle| {
                        if card.show_tone_header {
                            Row(gap: 3, align: center) {
                                Text(content: bundle.name, style: caption2, lines: 2)
                                Spacer
                                ForEach(items: bundle.swatches, key: id) |swatch| {
                                    palette_swatch_button(app: app, card_id: card.id, swatch: swatch, cell_width: 42.0, cell_height: 22.0)
                                }
                            }
                        } else {
                            // Free-form and partial sets carry their labels per swatch.
                            Column(gap: 3) {
                                if bundle.name != "" {
                                    Text(content: bundle.name, style: caption2, bold: true, lines: 2)
                                }
                                Flow(gap: 4) {
                                    ForEach(items: bundle.swatches, key: id) |swatch| {
                                        if swatch.tone_label != "" {
                                            Column(gap: 2, align: center) {
                                                palette_swatch_button(app: app, card_id: card.id, swatch: swatch, cell_width: 42.0, cell_height: 22.0)
                                                Text(content: swatch.tone_label, style: caption2, emphasis: secondary, lines: 1)
                                            }
                                        } else {
                                            palette_swatch_button(app: app, card_id: card.id, swatch: swatch, cell_width: size, cell_height: size)
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    Flow(gap: 4) {
                        ForEach(items: card.swatches, key: id) |swatch| {
                            palette_swatch_button(app: app, card_id: card.id, swatch: swatch, cell_width: size, cell_height: size)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn palette_fill(
    app: misarin::Client,
    swatch: PaletteSwatchInfo,
    cell_width: f64,
    cell_height: f64,
) -> impl View {
    ui! {
        Stack(width: cell_width, height: cell_height) {
            NativeView(
                id: palette_fill,
                label: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip },
                swiftui: "native/palette_fill.swiftui.swift",
            ) {
                NativeValue(name: argb, value: swatch.argb)
                NativeValue(name: tooltip, value: swatch.tooltip)
                NativeAction(
                    id: set_foreground,
                    label: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip },
                ) => app.set_primary_color_argb(swatch.argb)
                Fallback {
                    Button(id: palette_color, label: swatch.tooltip, variant: swatch_btn) {
                        Image(source: swatch.image_url, width: cell_width, height: cell_height, fit: fill, label: swatch.tooltip)
                    } => app.set_primary_color_argb(swatch.argb)
                }
            }
        }
    }
}

#[component]
pub fn palette_swatch_button(
    app: misarin::Client,
    card_id: String,
    swatch: PaletteSwatchInfo,
    cell_width: f64,
    cell_height: f64,
) -> impl View {
    ui! {
        Stack(variant: swatch_cell, width: cell_width, height: cell_height) {
            Tooltip(content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip }) {
                palette_fill(app: app, swatch: swatch, cell_width: cell_width, cell_height: cell_height)
            }
            ContextMenu {
                MenuItem(
                    id: palette_color_fg,
                    label: tr! { "zh-Hans" => "设为前景色", "zh-Hant" => "設為前景色", "en" => "Set as Foreground", "ja" => "描画色に設定", "ko" => "전경색으로 설정" },
                ) => app.set_primary_color_argb(swatch.argb)
                MenuItem(
                    id: palette_color_bg,
                    label: tr! { "zh-Hans" => "设为背景色", "zh-Hant" => "設為背景色", "en" => "Set as Background", "ja" => "背景色に設定", "ko" => "배경색으로 설정" },
                ) => app.set_secondary_color_argb(swatch.argb)
                Divider
                MenuItem(
                    id: palette_color_group,
                    label: tr! { "zh-Hans" => "编辑分组…", "zh-Hant" => "編輯分組…", "en" => "Edit Group…", "ja" => "グループを編集…", "ko" => "그룹 편집…" },
                ) => app.edit_palette_swatch(card_id, swatch.id)
                MenuItem(
                    id: palette_color_remove,
                    label: tr! { "zh-Hans" => "从调色板移除", "zh-Hant" => "從調色盤移除", "en" => "Remove from Palette", "ja" => "パレットから削除", "ko" => "팔레트에서 제거" },
                    role: destructive,
                ) => app.remove_color_from_palette(card_id, swatch.index)
            }
        }
    }
}

#[component]
pub fn palette_group_editor(
    app: misarin::Client,
    card_id: String,
    swatch: PaletteSwatchInfo,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 5, padding_y: 4) {
            Watch(value: swatch.id) => draft.swatch_category.set(swatch.category)
            Watch(value: swatch.id) => draft.swatch_group.set(swatch.group)
            Watch(value: swatch.id) => draft.swatch_tone.set(swatch.tone)
            Row(gap: 6, align: center) {
                Image(source: swatch.image_url, width: 30, height: 20, fit: fill, label: swatch.hex)
                Text(content: swatch.hex, style: code, lines: 1)
                Spacer
            }
            Row(gap: 6, align: center) {
                Text(content: tr! { "zh-Hans" => "用途", "zh-Hant" => "用途", "en" => "Category", "ja" => "用途", "ko" => "용도" }, style: caption, lines: 1)
                TextInput(
                    id: palette_edit_category,
                    label: tr! { "zh-Hans" => "用途", "zh-Hant" => "用途", "en" => "Category", "ja" => "用途", "ko" => "용도" },
                    value: draft.swatch_category,
                    prompt: tr! { "zh-Hans" => "如头发", "zh-Hant" => "如頭髮", "en" => "Hair", "ja" => "髪", "ko" => "머리카락" },
                )
            }
            Row(gap: 6, align: center) {
                Text(content: tr! { "zh-Hans" => "色组", "zh-Hant" => "色組", "en" => "Set", "ja" => "色セット", "ko" => "색상 세트" }, style: caption, lines: 1)
                TextInput(
                    id: palette_edit_group,
                    label: tr! { "zh-Hans" => "色组", "zh-Hant" => "色組", "en" => "Set", "ja" => "色セット", "ko" => "색상 세트" },
                    value: draft.swatch_group,
                    prompt: tr! { "zh-Hans" => "如冰蓝", "zh-Hant" => "如冰藍", "en" => "Ice Blue", "ja" => "アイスブルー", "ko" => "아이스 블루" },
                )
            }
            Picker(
                id: palette_edit_tone,
                label: tr! { "zh-Hans" => "明暗", "zh-Hant" => "明暗", "en" => "Tone", "ja" => "明暗", "ko" => "명암" },
                value: draft.swatch_tone,
                items: app.color.palette_tones,
                key: id,
                item_label: name,
            )
            Row(gap: 6, align: center) {
                Spacer
                Button(
                    id: palette_edit_cancel,
                    label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                    variant: sharp_btn,
                ) => app.edit_palette_swatch(card_id, "")
                Button(
                    id: palette_edit_save,
                    label: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                    variant: sharp_primary,
                ) => app.set_palette_swatch_group(card_id, swatch.id, draft.swatch_category, draft.swatch_group, draft.swatch_tone)
            }
        }
    }
}
