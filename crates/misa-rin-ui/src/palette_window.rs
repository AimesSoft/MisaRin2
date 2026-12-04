//! Floating Palette utility window (`Window(id: palette_window)`).
//!
//! Layout follows `let-layout-explain`: compact top bar for canvas extraction, gradient,
//! import & new palette creation, horizontal palette tab strip, active palette action row,
//! clickable dynamic swatch grid with right-click context menu, and bottom recent-color strip.

use crate::state::PaletteWindowDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

#[component]
pub fn palette_window_body(
    app: misarin::Client,
    #[session] pal_draft: PaletteWindowDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            if let Some(src) = pal_draft.palette_import_file {
                Watch(value: pal_draft.palette_pick_trigger) => app.import_palette_file(src.url)
            }

            Column(gap: 0) {
                // Top action bar: extract from canvas, gradient, import, new palette
                Stack(variant: tab_strip, height: 32) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, height: 32, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "从画布提色 (8 色)",
                                "zh-Hant" => "從畫布提色 (8 色)",
                                "en" => "Extract from Canvas (8)",
                                "ja" => "キャンバスから抽出 (8色)",
                                "ko" => "캔버스에서 추출 (8색)"
                            },
                        ) {
                            IconButton(
                                id: pal_win_extract,
                                icon: "assets/icons/tool_eyedropper.svg",
                                font_size: 12,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "画布提色",
                                    "zh-Hant" => "畫布提色",
                                    "en" => "Extract",
                                    "ja" => "抽出",
                                    "ko" => "추출"
                                },
                            ) => app.extract_palette_from_canvas(8)
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "主色渐变调色盘",
                                "zh-Hant" => "主色漸層調色盤",
                                "en" => "Gradient from Primary",
                                "ja" => "描画色グラデーション",
                                "ko" => "전경색 그라데이션"
                            },
                        ) {
                            IconButton(
                                id: pal_win_gradient,
                                icon: "assets/icons/sparkles.svg",
                                font_size: 12,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "主色渐变",
                                    "zh-Hant" => "主色漸層",
                                    "en" => "Gradient",
                                    "ja" => "グラデーション",
                                    "ko" => "그라데이션"
                                },
                            ) => app.generate_gradient_palette()
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导入调色盘…",
                                "zh-Hant" => "匯入調色盤…",
                                "en" => "Import Palette…",
                                "ja" => "パレットを読み込み…",
                                "ko" => "팔레트 가져오기…"
                            },
                        ) {
                            IconButton(
                                id: pal_win_import,
                                icon: "assets/icons/folder.svg",
                                font_size: 12,
                                height: 24,
                                pick: pal_draft.palette_import_file,
                                files: ".gpl .ase .aseprite .json",
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "导入",
                                    "zh-Hant" => "匯入",
                                    "en" => "Import",
                                    "ja" => "読込",
                                    "ko" => "가져오기"
                                },
                            ) => pal_draft.palette_pick_trigger.add(1)
                        }

                        Spacer

                        if pal_draft.new_palette_open {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "新建调色盘",
                                    "zh-Hant" => "新建調色盤",
                                    "en" => "New Palette",
                                    "ja" => "新規パレット",
                                    "ko" => "새 팔레트"
                                },
                            ) {
                                IconButton(
                                    id: pal_win_new_on,
                                    icon: "plus",
                                    font_size: 11,
                                    height: 24,
                                    variant: sharp_tool_active,
                                    label: tr! {
                                        "zh-Hans" => "新建",
                                        "zh-Hant" => "新建",
                                        "en" => "New",
                                        "ja" => "新規",
                                        "ko" => "신규"
                                    },
                                ) => pal_draft.new_palette_open.toggle()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "新建调色盘",
                                    "zh-Hant" => "新建調色盤",
                                    "en" => "New Palette",
                                    "ja" => "新規パレット",
                                    "ko" => "새 팔레트"
                                },
                            ) {
                                IconButton(
                                    id: pal_win_new_off,
                                    icon: "plus",
                                    font_size: 11,
                                    height: 24,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! {
                                        "zh-Hans" => "新建",
                                        "zh-Hant" => "新建",
                                        "en" => "New",
                                        "ja" => "新規",
                                        "ko" => "신규"
                                    },
                                ) => pal_draft.new_palette_open.toggle()
                            }
                        }
                    }
                }

                // Inline new-palette creator row
                if pal_draft.new_palette_open {
                    Divider
                    Stack(variant: dock_panel) {
                        Row(gap: 6, padding_x: 8, padding_y: 6, align: center) {
                            TextInput(
                                id: pal_win_new_input,
                                label: tr! {
                                    "zh-Hans" => "色板名称",
                                    "zh-Hant" => "色板名稱",
                                    "en" => "Palette Name",
                                    "ja" => "パレット名",
                                    "ko" => "팔레트 이름"
                                },
                                label_hidden: true,
                                value: pal_draft.new_palette_name,
                                prompt: tr! {
                                    "zh-Hans" => "新色板名称…",
                                    "zh-Hant" => "新色板名稱…",
                                    "en" => "New palette name…",
                                    "ja" => "新規パレット名…",
                                    "ko" => "새 팔레트 이름…"
                                },
                            )
                            Button(
                                id: pal_win_new_ok,
                                label: tr! {
                                    "zh-Hans" => "创建",
                                    "zh-Hant" => "建立",
                                    "en" => "Create",
                                    "ja" => "作成",
                                    "ko" => "만들기"
                                },
                                height: 24,
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.create_palette_card(pal_draft.new_palette_name)
                        }
                    }
                }

                Divider

                // Palette switcher strip
                if app.color.active_palette_id != "" {
                    Stack(variant: dock_panel, height: 28) {
                        ScrollView(axis: horizontal, indicators: hidden) {
                            Row(gap: 2, padding_x: 6, padding_y: 2, height: 28, align: center) {
                                ForEach(items: app.color.palette_cards, key: id) |card| {
                                    if card.id == app.color.active_palette_id {
                                        Stack(variant: doc_tab_active, height: 22) {
                                            Button(
                                                id: pal_win_tab_on,
                                                label: card.name,
                                                height: 22,
                                                prominence: plain,
                                                variant: bare_tab_active,
                                            ) => app.select_palette_card(card.id)
                                        }
                                    } else {
                                        Stack(variant: doc_tab_idle, height: 22) {
                                            Button(
                                                id: pal_win_tab_off,
                                                label: card.name,
                                                height: 22,
                                                prominence: plain,
                                                variant: bare_tab_idle,
                                            ) => app.select_palette_card(card.id)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Divider

                    // Active palette action header: title + count + add primary + delete
                    Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                        Text(
                            content: app.color.active_palette_name,
                            style: caption,
                            bold: true,
                            lines: 1,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "{n}",
                                "zh-Hant" => "{n}",
                                "en" => "{n}",
                                "ja" => "{n}",
                                "ko" => "{n}";
                                n: app.color.active_palette_color_count
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "添加当前前景色",
                                "zh-Hant" => "加入目前前景色",
                                "en" => "Add Current Foreground Color",
                                "ja" => "現在の描画色を追加",
                                "ko" => "현재 전경색 추가"
                            },
                        ) {
                            IconButton(
                                id: pal_win_add_fg,
                                icon: "plus",
                                font_size: 11,
                                height: 22,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "添加前景色",
                                    "zh-Hant" => "加入前景色",
                                    "en" => "Add Color",
                                    "ja" => "色を追加",
                                    "ko" => "색상 추가"
                                },
                            ) => app.add_primary_color_to_palette(app.color.active_palette_id)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "删除当前色板",
                                "zh-Hant" => "刪除目前色板",
                                "en" => "Delete Palette",
                                "ja" => "パレットを削除",
                                "ko" => "팔레트 삭제"
                            },
                        ) {
                            IconButton(
                                id: pal_win_del_card,
                                icon: "assets/icons/trash.svg",
                                font_size: 11,
                                height: 22,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "删除",
                                    "zh-Hant" => "刪除",
                                    "en" => "Delete",
                                    "ja" => "削除",
                                    "ko" => "삭제"
                                },
                            ) => app.remove_palette_card(app.color.active_palette_id)
                        }
                    }

                    // Active palette dynamic clickable swatch grid
                    ScrollView {
                        Column(gap: 8, padding_x: 8, padding_y: 4) {
                            if app.color.active_palette_color_count > 0 {
                                Flow(gap: 4) {
                                    ForEach(items: app.color.active_palette_swatches, key: id) |swatch| {
                                        Stack(variant: swatch_cell, width: 24, height: 24) {
                                            Tooltip(
                                                content: tr! {
                                                    "zh-Hans" => "{t}",
                                                    "zh-Hant" => "{t}",
                                                    "en" => "{t}",
                                                    "ja" => "{t}",
                                                    "ko" => "{t}";
                                                    t: swatch.tooltip
                                                },
                                            ) {
                                                Button(
                                                    id: pal_win_sw,
                                                    label: swatch.hex,
                                                    variant: swatch_btn,
                                                ) {
                                                    Image(
                                                        source: swatch.image_url,
                                                        width: 24,
                                                        height: 24,
                                                        fit: fill,
                                                        label: swatch.hex,
                                                    )
                                                } => app.set_primary_color_argb(swatch.argb)
                                            }
                                            ContextMenu {
                                                MenuItem(
                                                    id: pal_win_cm_fg,
                                                    label: tr! {
                                                        "zh-Hans" => "设为前景色",
                                                        "zh-Hant" => "設為前景色",
                                                        "en" => "Set as Foreground",
                                                        "ja" => "描画色に設定",
                                                        "ko" => "전경색으로 설정"
                                                    },
                                                ) => app.set_primary_color_argb(swatch.argb)
                                                MenuItem(
                                                    id: pal_win_cm_bg,
                                                    label: tr! {
                                                        "zh-Hans" => "设为背景色",
                                                        "zh-Hant" => "設為背景色",
                                                        "en" => "Set as Background",
                                                        "ja" => "背景色に設定",
                                                        "ko" => "배경색으로 설정"
                                                    },
                                                ) => app.set_secondary_color_argb(swatch.argb)
                                                Divider
                                                MenuItem(
                                                    id: pal_win_cm_del,
                                                    label: tr! {
                                                        "zh-Hans" => "从调色板移除",
                                                        "zh-Hant" => "從調色盤移除",
                                                        "en" => "Remove from Palette",
                                                        "ja" => "パレットから削除",
                                                        "ko" => "팔레트에서 제거"
                                                    },
                                                    role: destructive,
                                                ) => app.remove_color_from_palette(app.color.active_palette_id, swatch.index)
                                            }
                                        }
                                    }
                                }
                            } else {
                                Column(gap: 8, padding_y: 16, align: center) {
                                    Button(
                                        id: pal_win_empty_add_fg,
                                        label: tr! {
                                            "zh-Hans" => "添加当前前景色",
                                            "zh-Hant" => "加入目前前景色",
                                            "en" => "Add Current Foreground",
                                            "ja" => "現在の描画色を追加",
                                            "ko" => "현재 전경색 추가"
                                        },
                                        variant: sharp_btn,
                                    ) => app.add_primary_color_to_palette(app.color.active_palette_id)
                                }
                            }
                        }
                    }
                } else {
                    Stack {
                        Row(align: center) {
                            Spacer
                            Column(gap: 8, padding: 16, align: center) {
                                Spacer
                                Button(
                                    id: pal_win_no_card_create,
                                    label: tr! {
                                        "zh-Hans" => "新建调色盘",
                                        "zh-Hant" => "新建調色盤",
                                        "en" => "New Palette",
                                        "ja" => "新規パレット",
                                        "ko" => "새 팔레트"
                                    },
                                    prominence: prominent,
                                    variant: sharp_primary,
                                ) => app.create_palette_card("")
                                Button(
                                    id: pal_win_no_card_import,
                                    label: tr! {
                                        "zh-Hans" => "导入调色盘…",
                                        "zh-Hant" => "匯入調色盤…",
                                        "en" => "Import Palette…",
                                        "ja" => "パレットを読み込み…",
                                        "ko" => "팔레트 가져오기…"
                                    },
                                    pick: pal_draft.palette_import_file,
                                    files: ".gpl .ase .aseprite .json",
                                    variant: sharp_btn,
                                ) => pal_draft.palette_pick_trigger.add(1)
                                Spacer
                            }
                            Spacer
                        }
                    }
                }

                Divider

                // Bottom recent colors compact strip
                Stack(variant: dock_panel) {
                    Column(gap: 4, padding_x: 8, padding_y: 6) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "近期颜色",
                                "zh-Hant" => "近期顏色",
                                "en" => "Recent",
                                "ja" => "最近使った色",
                                "ko" => "최근 색상"
                            },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Flow(gap: 4) {
                            ForEach(items: app.color.recent_swatches, key: id) |swatch| {
                                Stack(variant: swatch_cell, width: 18, height: 18) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "{t}",
                                            "zh-Hant" => "{t}",
                                            "en" => "{t}",
                                            "ja" => "{t}",
                                            "ko" => "{t}";
                                            t: swatch.tooltip
                                        },
                                    ) {
                                        Button(
                                            id: pal_win_recent_sw,
                                            label: swatch.hex,
                                            variant: swatch_btn,
                                        ) {
                                            Image(
                                                source: swatch.image_url,
                                                width: 18,
                                                height: 18,
                                                fit: fill,
                                                label: swatch.hex,
                                            )
                                        } => app.set_primary_color_argb(swatch.argb)
                                    }
                                    ContextMenu {
                                        MenuItem(
                                            id: pal_win_rec_fg,
                                            label: tr! {
                                                "zh-Hans" => "设为前景色",
                                                "zh-Hant" => "設為前景色",
                                                "en" => "Set as Foreground",
                                                "ja" => "描画色に設定",
                                                "ko" => "전경색으로 설정"
                                            },
                                        ) => app.set_primary_color_argb(swatch.argb)
                                        MenuItem(
                                            id: pal_win_rec_bg,
                                            label: tr! {
                                                "zh-Hans" => "设为背景色",
                                                "zh-Hant" => "設為背景色",
                                                "en" => "Set as Background",
                                                "ja" => "背景色に設定",
                                                "ko" => "배경색으로 설정"
                                            },
                                        ) => app.set_secondary_color_argb(swatch.argb)
                                        Divider
                                        MenuItem(
                                            id: pal_win_rec_add,
                                            label: tr! {
                                                "zh-Hans" => "加入当前调色板",
                                                "zh-Hant" => "加入目前調色盤",
                                                "en" => "Add to Active Palette",
                                                "ja" => "現在のパレットに追加",
                                                "ko" => "현재 팔레트에 추가"
                                            },
                                        ) => app.add_color_to_palette(app.color.active_palette_id, swatch.argb)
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
