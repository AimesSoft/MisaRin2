//! Quick brush preset list and floating reference / 3D / perspective panel.

use crate::AppWindows;
use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, DialogKind, PerspectiveMode};

/// Section 3: Frameless full-bleed Quick Brush Preset List + bare `管理 / 编辑` triggers.
#[component(cached)]
pub fn brush_quick_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            Column(gap: 0) {
            Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "常用笔刷", "zh-Hant" => "常用筆刷", "en" => "Brushes", "ja" => "常用ブラシ", "ko" => "자주 쓰는 브러시" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "笔刷库管理",
                        "zh-Hant" => "筆刷庫管理",
                        "en" => "Brush Library Manager",
                        "ja" => "ブラシライブラリ管理",
                        "ko" => "브러시 라이브러리 관리"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开笔刷库窗口，导入外部笔刷、新建预设或分组整理笔刷。",
                        "zh-Hant" => "開啟筆刷庫視窗，匯入外部筆刷、新建預設或分組整理筆刷。",
                        "en" => "Open the brush library to import external brushes, create presets, or organize groups.",
                        "ja" => "ブラシライブラリを開き、外部ブラシの読み込みやプリセットの作成・整理を行います。",
                        "ko" => "브러시 라이브러리를 열어 외부 브러시 가져오기, 새 프리셋 생성 및 정리를 수행합니다."
                    },
                ) {
                    Button(
                        id: brush_open_lib,
                        label: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Library", "ja" => "管理", "ko" => "관리" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Library", "ja" => "管理", "ko" => "관리" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.open_dialog(DialogKind::BrushLibrary)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "编辑当前笔刷",
                        "zh-Hant" => "編輯目前筆刷",
                        "en" => "Edit Active Brush",
                        "ja" => "選択中のブラシを編集",
                        "ko" => "선택한 브러시 편집"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开笔刷编辑器，微调当前选中笔刷的笔尖形状、压感与纹理参数。",
                        "zh-Hant" => "開啟筆刷編輯器，微調目前選中筆刷的筆尖形狀、壓感與紋理參數。",
                        "en" => "Open the brush editor to fine-tune tip shape, pressure response, and texture settings.",
                        "ja" => "ブラシエディタを開き、先端形状・筆圧応答・テクスチャ設定を細かく調整します。",
                        "ko" => "브러시 편집기를 열어 팁 모양, 필압 반응 및 텍스처 세부 값을 조정합니다."
                    },
                ) {
                    Button(
                        id: brush_open_ed,
                        label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.begin_edit_brush(app.selected_brush_id)
                }
            }

            Column(gap: 0, padding_x: 8, padding_y: 4) {
                Flow(gap: 4) {
                    if draft.brush_list_filter == "all" || draft.brush_list_filter == "" {
                        Button(
                            id: brush_flt_all_on,
                            label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("all")
                    } else {
                        Button(
                            id: brush_flt_all_off,
                            label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("all")
                    }
                    if draft.brush_list_filter == "builtin" {
                        Button(
                            id: brush_flt_builtin_on,
                            label: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("builtin")
                    } else {
                        Button(
                            id: brush_flt_builtin_off,
                            label: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("builtin")
                    }
                    if draft.brush_list_filter == "pack" {
                        Button(
                            id: brush_flt_pack_on,
                            label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("pack")
                    } else {
                        Button(
                            id: brush_flt_pack_off,
                            label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("pack")
                    }
                    if draft.brush_list_filter == "eraser" {
                        Button(
                            id: brush_flt_eraser_on,
                            label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("eraser")
                    } else {
                        Button(
                            id: brush_flt_eraser_off,
                            label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("eraser")
                    }
                    if draft.brush_list_filter == "smudge" {
                        Button(
                            id: brush_flt_smudge_on,
                            label: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                            height: 24,
                            variant: sharp_primary,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("smudge")
                    } else {
                        Button(
                            id: brush_flt_smudge_off,
                            label: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.brush_list_filter.set("smudge")
                    }
                }
            }
            Divider

            ScrollView(indicators: hidden) {
            Column(gap: 2, padding_y: 2) {
                ForEach(items: app.brushes, key: id) |brush| {
                    if draft.brush_list_filter == "all"
                        || draft.brush_list_filter == ""
                        || (draft.brush_list_filter == "builtin" && brush.is_builtin)
                        || (draft.brush_list_filter == "pack" && (!brush.is_builtin || brush.pack_name != "" || brush.pack_id != ""))
                        || (draft.brush_list_filter == "eraser" && brush.is_eraser)
                        || (draft.brush_list_filter == "smudge" && !brush.is_eraser && brush.smudge_enabled)
                    {
                        if brush.id == app.selected_brush_id {
                            Stack(variant: layer_row_active, height: 36) {
                                Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 32) {}
                                    Button(
                                        id: brush_sel_on,
                                        label: brush.name,
                                        width: fill,
                                        height: 34,
                                        variant: layer_name_active,
                                    ) {
                                        Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                            if brush.pack_name == "" && !brush.is_eraser && !brush.smudge_enabled {
                                                Text(content: brush.name, style: caption, bold: true, lines: 1)
                                            } else {
                                                Column(gap: 1) {
                                                    if brush.is_eraser {
                                                        Row(gap: 4, align: center) {
                                                            Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                            Stack(variant: sharp_tag_warning) {
                                                                Column(padding_x: 5, padding_y: 1) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                        style: caption2,
                                                                        color: status.warning,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        }
                                                    } else if brush.smudge_enabled {
                                                        Row(gap: 4, align: center) {
                                                            Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                            Stack(variant: sharp_tag_accent) {
                                                                Column(padding_x: 5, padding_y: 1) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                        style: caption2,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                    }
                                                    if brush.pack_name != "" {
                                                        Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                    }
                                                }
                                            }
                                            Spacer
                                            Image(
                                                source: brush.preview_url,
                                                width: 80,
                                                height: 22,
                                                fit: contain,
                                                rendering: template,
                                                label: brush.name,
                                            )
                                        }
                                    } => app.select_brush(brush.id)
                                }
                            }
                        } else {
                            Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                                Button(
                                    id: brush_sel_off,
                                    label: brush.name,
                                    width: fill,
                                    height: 34,
                                    variant: layer_name_idle,
                                ) {
                                    Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                                        if brush.pack_name == "" && !brush.is_eraser && !brush.smudge_enabled {
                                            Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                        } else {
                                            Column(gap: 1) {
                                                if brush.is_eraser {
                                                    Row(gap: 4, align: center) {
                                                        Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                        Stack(variant: sharp_tag_warning) {
                                                            Column(padding_x: 5, padding_y: 1) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                    style: caption2,
                                                                    color: status.warning,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                } else if brush.smudge_enabled {
                                                    Row(gap: 4, align: center) {
                                                        Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                        Stack(variant: sharp_tag_accent) {
                                                            Column(padding_x: 5, padding_y: 1) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                } else {
                                                    Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                }
                                                if brush.pack_name != "" {
                                                    Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                }
                                            }
                                        }
                                        Spacer
                                        Image(
                                            source: brush.preview_url,
                                            width: 80,
                                            height: 22,
                                            fit: contain,
                                            rendering: template,
                                            label: brush.name,
                                        )
                                    }
                                } => app.select_brush(brush.id)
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

/// Floating Reference Image Cards + Minecraft Bedrock 3D Reference Model (42 animations) +
/// Cube 3D Art Text launcher + 1/2/3-Point Perspective Ruler controls.
#[component]
pub fn reference_and_3d_panel(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 10) {
            if !draft.scrub_perspective_horizon_active {
                Watch(value: app.perspective.horizon_y) => draft.scrub_perspective_horizon.set(app.perspective.horizon_y)
            }
            // 1. Reference Image Manager (opens floating reference window)
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "参考图", "zh-Hant" => "參考圖", "en" => "Reference", "ja" => "資料", "ko" => "레퍼런스" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "画布快照",
                        "zh-Hant" => "畫布快照",
                        "en" => "Canvas Snapshot",
                        "ja" => "キャンバススナップ",
                        "ko" => "캔버스 스냅샷"
                    },
                    keys: app.keymap.mb_ref_snap,
                ) {
                    Button(
                        id: ref_snap_btn,
                        label: tr! { "zh-Hans" => "快照", "zh-Hant" => "快照", "en" => "Snap", "ja" => "スナップ", "ko" => "스냅" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "快照", "zh-Hant" => "快照", "en" => "Snap", "ja" => "スナップ", "ko" => "스냅" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.add_reference_from_canvas()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "导入参考图",
                        "zh-Hant" => "匯入參考圖",
                        "en" => "Import Reference Image",
                        "ja" => "参照画像を読み込む",
                        "ko" => "레퍼런스 이미지 가져오기"
                    },
                    keys: app.keymap.mb_ref_file,
                ) {
                    Button(
                        id: ref_import_btn,
                        label: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
                        height: 24,
                        pick: draft.ref_image_file,
                        files: "picture",
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => draft.ref_pick_trigger.add(1)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "打开参考图像浮窗",
                        "zh-Hant" => "開啟參考圖像浮動視窗",
                        "en" => "Open Reference Window",
                        "ja" => "参照画像ウィンドウを開く",
                        "ko" => "레퍼런스 창 열기"
                    },
                ) {
                    Button(
                        id: ref_open_win_btn,
                        label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "창" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "창" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => windows.reference_window.open()
                }
            }

            ForEach(items: app.reference_cards, key: id) |card| {
                if card.id == app.active_reference_id {
                    Stack(variant: layer_row_active) {
                        Column(gap: 4, padding: 6) {
                            Row(gap: 4, align: center) {
                                Button(
                                    id: ref_card_sel_active,
                                    label: card.title,
                                    height: 24,
                                    variant: layer_name_active,
                                ) {
                                    Text(
                                        content: card.title,
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.select_reference_card(card.id)
                                Spacer
                                IconButton(
                                    id: ref_close_active,
                                    icon: "xmark",
                                    font_size: 10,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! { "zh-Hans" => "关闭参考图", "zh-Hant" => "關閉參考圖", "en" => "Close Reference", "ja" => "閉じる", "ko" => "닫기" },
                                ) => app.close_reference_card(card.id)
                            }
                            Stack(height: 84) {
                                pixel_image_view(
                                    source: card.image_url,
                                    checker: true,
                                    checker_cell: 6,
                                )
                            }
                        }
                    }
                } else {
                    Stack(variant: layer_row) {
                        Column(gap: 4, padding: 6) {
                            Row(gap: 4, align: center) {
                                Button(
                                    id: ref_card_sel_idle,
                                    label: card.title,
                                    height: 24,
                                    variant: layer_name_idle,
                                ) {
                                    Text(
                                        content: card.title,
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.select_reference_card(card.id)
                                Spacer
                                IconButton(
                                    id: ref_close_idle,
                                    icon: "xmark",
                                    font_size: 10,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! { "zh-Hans" => "关闭参考图", "zh-Hant" => "關閉參考圖", "en" => "Close Reference", "ja" => "閉じる", "ko" => "닫기" },
                                ) => app.close_reference_card(card.id)
                            }
                            Stack(height: 84) {
                                pixel_image_view(
                                    source: card.image_url,
                                    checker: true,
                                    checker_cell: 6,
                                )
                            }
                        }
                    }
                }
            }

            if app.features.plugins && app.plugins.has_menu_reference {
                Divider
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "3D 参考", "zh-Hant" => "3D 參考", "en" => "3D Reference", "ja" => "3D 資料", "ko" => "3D 레퍼런스" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                }
                Flow(gap: 4) {
                    ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                        if item.target_menu == "reference" {
                            if item.plugin_id == "minecraft-bedrock-3d" && item.action_id == "import_model" {
                                Button(
                                    id: ref_plg_import_bedrock,
                                    label: item.label,
                                    height: 24,
                                    pick: draft.plugin_bedrock_import_file,
                                    files: ".json",
                                    variant: sharp_micro,
                                ) {
                                    Text(
                                        content: item.label,
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.plugin_bedrock_import_trigger.add(1)
                            } else {
                                Button(
                                    id: ref_plg_item,
                                    label: item.label,
                                    height: 24,
                                    variant: sharp_micro,
                                ) {
                                    Text(
                                        content: item.label,
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }
            }

            Divider

            // 2. 1/2/3-Point Perspective Ruler Controls
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Perspective", "ja" => "パース定規", "ko" => "투시 자" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "显示透视辅助线",
                        "zh-Hant" => "顯示透視輔助線",
                        "en" => "Show Perspective Guides",
                        "ja" => "パース補助線を表示",
                        "ko" => "투시 안내선 표시"
                    },
                    detail: tr! {
                        "zh-Hans" => "在画布上开启或隐藏透视网格线，配合透视画笔可自动吸附绘制。",
                        "zh-Hant" => "在畫布上開啟或隱藏透視格線，配合透視畫筆可自動吸附繪製。",
                        "en" => "Toggle perspective guide lines on the canvas for snapping strokes with the Perspective Pen.",
                        "ja" => "キャンバス上のパースガイド線を切り替え、パースペンでの自動スナップ描画に使います。",
                        "ko" => "캔버스에 투시 안내선을 표시하거나 숨기며, 투시 펜과 함께 자동 스냅 드로잉에 사용합니다."
                    },
                ) {
                    Switch(
                        id: persp_vis,
                        label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Show", "ja" => "表示", "ko" => "표시" },
                        checked: app.perspective.visible,
                        style: checkbox,
                    ) => app.toggle_perspective_visible()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "复位透视尺",
                        "zh-Hant" => "重設透視尺",
                        "en" => "Reset Perspective Ruler",
                        "ja" => "パース定規をリセット",
                        "ko" => "투시 자 초기화"
                    },
                    detail: tr! {
                        "zh-Hans" => "将透视尺的所有灭点与地平线位置恢复为默认居中布局。",
                        "zh-Hant" => "將透視尺的所有滅點與地平線位置恢復為預設置中佈局。",
                        "en" => "Restore all vanishing points and the horizon line back to their default centered positions.",
                        "ja" => "すべての消失点と地平線の位置を初期の中央配置へ戻します。",
                        "ko" => "모든 소실점과 지평선 위치를 기본 중앙 배치로 되돌립니다."
                    },
                ) {
                    Button(
                        id: persp_rst,
                        label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.reset_perspective()
                }
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "透视尺模式",
                    "zh-Hant" => "透視尺模式",
                    "en" => "Perspective Mode",
                    "ja" => "パース定規モード",
                    "ko" => "투시 자 모드"
                },
                detail: tr! {
                    "zh-Hans" => "切换关闭、一点、两点或三点透视辅助线，辅助建筑与场景构图。",
                    "zh-Hant" => "切換關閉、一點、兩點或三點透視輔助線，輔助建築與場景構圖。",
                    "en" => "Switch between Off, 1-point, 2-point, and 3-point perspective guides for scene layout.",
                    "ja" => "オフ・1点・2点・3点透視を切り替えて背景や建築の構図を補助します。",
                    "ko" => "끄기, 1점, 2점, 3점 투시 안내선을 전환해 건축과 배경 구도를 보조합니다."
                },
            ) {
                Picker(
                    id: persp_mode_panel,
                    label: tr! { "zh-Hans" => "透视模式", "zh-Hant" => "透視模式", "en" => "Mode", "ja" => "モード", "ko" => "모드" },
                    selected: app.perspective.mode,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_perspective_mode(app.perspective.mode)
            }
            if app.perspective.mode != PerspectiveMode::Off {
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "地平线", "zh-Hant" => "地平線", "en" => "Horizon", "ja" => "地平線", "ko" => "지평선" }, style: caption2, emphasis: secondary)
                    Spacer
                    Stack(width: 112, height: 26) {
                        if draft.scrub_perspective_horizon_active {
                            Stack(variant: scrub_box_active, width: 112, height: 26) {}
                        } else {
                            Stack(variant: scrub_box, width: 112, height: 26) {}
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "地平线高度",
                                "zh-Hant" => "地平線高度",
                                "en" => "Horizon Line Height",
                                "ja" => "地平線の高さ",
                                "ko" => "지평선 높이"
                            },
                            detail: tr! {
                                "zh-Hans" => "上下移动透视尺的视平线位置，快速调整场景的平视、俯视或仰视视角。",
                                "zh-Hant" => "上下移動透視尺的視平線位置，快速調整場景的平視、俯視或仰視視角。",
                                "en" => "Raise or lower the eye-level horizon line to adjust flat, high-angle, or low-angle perspective.",
                                "ja" => "アイレベル（地平線）を上下に移動し、平視・俯瞰・アオリの視点を調整します。",
                                "ko" => "투시 자의 눈높이 지평선을 위아래로 이동해 평시·부감·앙각 시점을 조절합니다."
                            },
                        ) {
                            Swipe(
                                id: persp_horizon,
                                label: tr! { "zh-Hans" => "地平线", "zh-Hant" => "地平線", "en" => "Horizon", "ja" => "地平線", "ko" => "지평선" },
                                value: draft.scrub_perspective_horizon,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_perspective_horizon_active,
                            ) {
                                OnCommit => app.commit_perspective_horizon(draft.scrub_perspective_horizon)
                                Row(gap: 4, padding_x: 8, padding_y: 0, width: 112, height: 26, align: center) {
                                    Progress(value: draft.scrub_perspective_horizon)
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{v}",
                                            "zh-Hant" => "{v}",
                                            "en" => "{v}",
                                            "ja" => "{v}",
                                            "ko" => "{v}";
                                            v: app.perspective.horizon_y
                                        },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                            } => app.preview_perspective_horizon(draft.scrub_perspective_horizon)
                        }
                    }
                }
            }
        }
    }
}
