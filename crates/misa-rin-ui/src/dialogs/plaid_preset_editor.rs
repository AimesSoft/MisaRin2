//! Custom bucket plaid preset editor modal (`DialogKind::PlaidPresetEditor`).

use bern::prelude::*;
use misa_rin_protocol::misarin;

/// Custom plaid preset editor: live full-color preview, name, weave structure templates,
/// 4 color slots with live native ColorPicker swatch + hex input + foreground eyedropper,
/// tile size, twill weave toggle, and save / save-as-new / delete actions.
#[component]
pub fn plaid_preset_editor_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 500) {
            Stack(variant: modal_surface) {
                Column(gap: 12, padding: 18) {
                    // Title
                    Text(
                        content: tr! {
                            "zh-Hans" => "自定义格纹",
                            "zh-Hant" => "自訂格紋",
                            "en" => "Custom Plaid",
                            "ja" => "カスタムチェック柄",
                            "ko" => "사용자 체크 무늬",
                        },
                        style: headline,
                    )

                    // Live full-color preview (true RGBA, never `rendering: template`)
                    Stack(variant: plaid_preview_frame, height: 156, align: center) {
                        Image(
                            source: app.plaid_editor.preview_image,
                            width: 460,
                            height: 152,
                            fit: cover,
                            label: tr! {
                                "zh-Hans" => "格纹预览",
                                "zh-Hant" => "格紋預覽",
                                "en" => "Plaid Preview",
                                "ja" => "チェック柄プレビュー",
                                "ko" => "체크 무늬 미리보기",
                            },
                        )
                    }

                    // Name row
                    Row(gap: 8, align: center) {
                        Stack(width: 52, align: leading) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "名称",
                                    "zh-Hant" => "名稱",
                                    "en" => "Name",
                                    "ja" => "名前",
                                    "ko" => "이름",
                                },
                                style: caption,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        TextInput(
                            id: plaid_ed_name,
                            label: tr! {
                                "zh-Hans" => "预设名称",
                                "zh-Hant" => "預設名稱",
                                "en" => "Preset Name",
                                "ja" => "プリセット名",
                                "ko" => "프리셋 이름",
                            },
                            label_hidden: true,
                            current: app.plaid_editor.name,
                            prompt: tr! {
                                "zh-Hans" => "自定义格纹",
                                "zh-Hant" => "自訂格紋",
                                "en" => "Custom Plaid",
                                "ja" => "カスタムチェック柄",
                                "ko" => "사용자 체크 무늬",
                            },
                        ) => app.update_bucket_plaid_editor(
                            app.plaid_editor.name,
                            app.plaid_editor.structure_id,
                            app.plaid_editor.base_hex,
                            app.plaid_editor.primary_hex,
                            app.plaid_editor.secondary_hex,
                            app.plaid_editor.accent_hex,
                            app.plaid_editor.tile_size,
                            app.plaid_editor.twill,
                        )
                    }

                    // Weave structure templates (derived dynamically from built-in presets)
                    Column(gap: 6) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "织纹结构",
                                "zh-Hant" => "織紋結構",
                                "en" => "Weave Structure",
                                "ja" => "織り構造",
                                "ko" => "직조 구조",
                            },
                            style: caption,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Flow(gap: 4) {
                            ForEach(items: app.tools.bucket_plaid_presets, key: id) |item| {
                                if !item.is_custom {
                                    if app.plaid_editor.structure_id == item.structure_id
                                        || app.plaid_editor.structure_id == item.id
                                    {
                                        Button(
                                            id: plaid_ed_struct_on,
                                            label: item.name,
                                            height: 24,
                                            variant: touch_hud_active,
                                        ) {
                                            Text(content: item.name, font_size: 11, lines: 1)
                                        } => app.update_bucket_plaid_editor(
                                            app.plaid_editor.name,
                                            item.structure_id,
                                            app.plaid_editor.base_hex,
                                            app.plaid_editor.primary_hex,
                                            app.plaid_editor.secondary_hex,
                                            app.plaid_editor.accent_hex,
                                            app.plaid_editor.tile_size,
                                            app.plaid_editor.twill,
                                        )
                                    } else {
                                        Button(
                                            id: plaid_ed_struct_off,
                                            label: item.name,
                                            height: 24,
                                            variant: sharp_btn,
                                        ) {
                                            Text(content: item.name, font_size: 11, lines: 1)
                                        } => app.update_bucket_plaid_editor(
                                            app.plaid_editor.name,
                                            item.structure_id,
                                            app.plaid_editor.base_hex,
                                            app.plaid_editor.primary_hex,
                                            app.plaid_editor.secondary_hex,
                                            app.plaid_editor.accent_hex,
                                            app.plaid_editor.tile_size,
                                            app.plaid_editor.twill,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    Divider

                    // 4 Color slots: Base / Primary / Secondary / Accent
                    Column(gap: 6) {
                        // 1. Base color
                        Row(gap: 8, align: center) {
                            Stack(width: 52, align: leading) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "底色",
                                        "zh-Hant" => "底色",
                                        "en" => "Base",
                                        "ja" => "ベース",
                                        "ko" => "바탕색",
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            ColorPicker(
                                id: plaid_ed_col_base,
                                label: tr! { "zh-Hans" => "底色", "zh-Hant" => "底色", "en" => "Base", "ja" => "ベース", "ko" => "바탕색" },
                                label_hidden: true,
                                width: 26,
                                height: 26,
                                corner: 2,
                                current: app.plaid_editor.base_argb,
                            ) => app.set_bucket_plaid_editor_slot_argb("base", app.plaid_editor.base_argb)
                            TextInput(
                                id: plaid_ed_hex_base,
                                label: tr! { "zh-Hans" => "底色 Hex", "zh-Hant" => "底色 Hex", "en" => "Base Hex", "ja" => "ベース Hex", "ko" => "바탕색 Hex" },
                                label_hidden: true,
                                current: app.plaid_editor.base_hex,
                                prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                            ) => app.update_bucket_plaid_editor(
                                app.plaid_editor.name,
                                app.plaid_editor.structure_id,
                                app.plaid_editor.base_hex,
                                app.plaid_editor.primary_hex,
                                app.plaid_editor.secondary_hex,
                                app.plaid_editor.accent_hex,
                                app.plaid_editor.tile_size,
                                app.plaid_editor.twill,
                            )
                            Button(
                                id: plaid_ed_pick_base,
                                label: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                height: 26,
                                variant: sharp_btn,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" },
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 11,
                                )
                            } => app.pick_foreground_for_plaid_slot("base")
                        }

                        // 2. Primary band color
                        Row(gap: 8, align: center) {
                            Stack(width: 52, align: leading) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "主带",
                                        "zh-Hant" => "主帶",
                                        "en" => "Primary",
                                        "ja" => "主ライン",
                                        "ko" => "주 띠",
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            ColorPicker(
                                id: plaid_ed_col_pri,
                                label: tr! { "zh-Hans" => "主带", "zh-Hant" => "主帶", "en" => "Primary", "ja" => "主ライン", "ko" => "주 띠" },
                                label_hidden: true,
                                width: 26,
                                height: 26,
                                corner: 2,
                                current: app.plaid_editor.primary_argb,
                            ) => app.set_bucket_plaid_editor_slot_argb("primary", app.plaid_editor.primary_argb)
                            TextInput(
                                id: plaid_ed_hex_pri,
                                label: tr! { "zh-Hans" => "主带 Hex", "zh-Hant" => "主帶 Hex", "en" => "Primary Hex", "ja" => "主ライン Hex", "ko" => "주 띠 Hex" },
                                label_hidden: true,
                                current: app.plaid_editor.primary_hex,
                                prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                            ) => app.update_bucket_plaid_editor(
                                app.plaid_editor.name,
                                app.plaid_editor.structure_id,
                                app.plaid_editor.base_hex,
                                app.plaid_editor.primary_hex,
                                app.plaid_editor.secondary_hex,
                                app.plaid_editor.accent_hex,
                                app.plaid_editor.tile_size,
                                app.plaid_editor.twill,
                            )
                            Button(
                                id: plaid_ed_pick_pri,
                                label: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                height: 26,
                                variant: sharp_btn,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" },
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 11,
                                )
                            } => app.pick_foreground_for_plaid_slot("primary")
                        }

                        // 3. Secondary band color
                        Row(gap: 8, align: center) {
                            Stack(width: 52, align: leading) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "辅带",
                                        "zh-Hant" => "輔帶",
                                        "en" => "Secondary",
                                        "ja" => "副ライン",
                                        "ko" => "보조 띠",
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            ColorPicker(
                                id: plaid_ed_col_sec,
                                label: tr! { "zh-Hans" => "辅带", "zh-Hant" => "輔帶", "en" => "Secondary", "ja" => "副ライン", "ko" => "보조 띠" },
                                label_hidden: true,
                                width: 26,
                                height: 26,
                                corner: 2,
                                current: app.plaid_editor.secondary_argb,
                            ) => app.set_bucket_plaid_editor_slot_argb("secondary", app.plaid_editor.secondary_argb)
                            TextInput(
                                id: plaid_ed_hex_sec,
                                label: tr! { "zh-Hans" => "辅带 Hex", "zh-Hant" => "輔帶 Hex", "en" => "Secondary Hex", "ja" => "副ライン Hex", "ko" => "보조 띠 Hex" },
                                label_hidden: true,
                                current: app.plaid_editor.secondary_hex,
                                prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                            ) => app.update_bucket_plaid_editor(
                                app.plaid_editor.name,
                                app.plaid_editor.structure_id,
                                app.plaid_editor.base_hex,
                                app.plaid_editor.primary_hex,
                                app.plaid_editor.secondary_hex,
                                app.plaid_editor.accent_hex,
                                app.plaid_editor.tile_size,
                                app.plaid_editor.twill,
                            )
                            Button(
                                id: plaid_ed_pick_sec,
                                label: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                height: 26,
                                variant: sharp_btn,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" },
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 11,
                                )
                            } => app.pick_foreground_for_plaid_slot("secondary")
                        }

                        // 4. Accent line color
                        Row(gap: 8, align: center) {
                            Stack(width: 52, align: leading) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "细线",
                                        "zh-Hant" => "細線",
                                        "en" => "Accent",
                                        "ja" => "細線",
                                        "ko" => "강조선",
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            ColorPicker(
                                id: plaid_ed_col_acc,
                                label: tr! { "zh-Hans" => "细线", "zh-Hant" => "細線", "en" => "Accent", "ja" => "細線", "ko" => "강조선" },
                                label_hidden: true,
                                width: 26,
                                height: 26,
                                corner: 2,
                                current: app.plaid_editor.accent_argb,
                            ) => app.set_bucket_plaid_editor_slot_argb("accent", app.plaid_editor.accent_argb)
                            TextInput(
                                id: plaid_ed_hex_acc,
                                label: tr! { "zh-Hans" => "细线 Hex", "zh-Hant" => "細線 Hex", "en" => "Accent Hex", "ja" => "細線 Hex", "ko" => "강조선 Hex" },
                                label_hidden: true,
                                current: app.plaid_editor.accent_hex,
                                prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                            ) => app.update_bucket_plaid_editor(
                                app.plaid_editor.name,
                                app.plaid_editor.structure_id,
                                app.plaid_editor.base_hex,
                                app.plaid_editor.primary_hex,
                                app.plaid_editor.secondary_hex,
                                app.plaid_editor.accent_hex,
                                app.plaid_editor.tile_size,
                                app.plaid_editor.twill,
                            )
                            Button(
                                id: plaid_ed_pick_acc,
                                label: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                height: 26,
                                variant: sharp_btn,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "取前景色", "zh-Hant" => "取前景色", "en" => "FG", "ja" => "描画色", "ko" => "전경색" },
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 11,
                                )
                            } => app.pick_foreground_for_plaid_slot("accent")
                        }
                    }

                    // Tile size + twill weave
                    Row(gap: 10, align: center) {
                        Stack(width: 52, align: leading) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "格距",
                                    "zh-Hant" => "格距",
                                    "en" => "Tile",
                                    "ja" => "柄幅",
                                    "ko" => "간격",
                                },
                                style: caption,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Slider(
                            id: plaid_ed_tile_slider,
                            label: tr! { "zh-Hans" => "格距", "zh-Hant" => "格距", "en" => "Tile Size", "ja" => "柄幅", "ko" => "간격" },
                            label_hidden: true,
                            current: app.plaid_editor.tile_size,
                            continuous: true,
                            min: 16.0,
                            max: 512.0,
                            step: 4.0,
                        ) => app.update_bucket_plaid_editor(
                            app.plaid_editor.name,
                            app.plaid_editor.structure_id,
                            app.plaid_editor.base_hex,
                            app.plaid_editor.primary_hex,
                            app.plaid_editor.secondary_hex,
                            app.plaid_editor.accent_hex,
                            app.plaid_editor.tile_size,
                            app.plaid_editor.twill,
                        )
                        Stack(width: 132) {
                            NumberInput(
                                id: plaid_ed_tile_num,
                                label: tr! { "zh-Hans" => "格距 (px)", "zh-Hant" => "格距 (px)", "en" => "Tile (px)", "ja" => "柄幅 (px)", "ko" => "간격 (px)" },
                                label_hidden: true,
                                current: app.plaid_editor.tile_size,
                                min: 16,
                                max: 512,
                                step: 4,
                                precision: 0,
                            ) => app.update_bucket_plaid_editor(
                                app.plaid_editor.name,
                                app.plaid_editor.structure_id,
                                app.plaid_editor.base_hex,
                                app.plaid_editor.primary_hex,
                                app.plaid_editor.secondary_hex,
                                app.plaid_editor.accent_hex,
                                app.plaid_editor.tile_size,
                                app.plaid_editor.twill,
                            )
                        }
                        Switch(
                            id: plaid_ed_twill,
                            label: tr! {
                                "zh-Hans" => "织物斜纹",
                                "zh-Hant" => "織物斜紋",
                                "en" => "Twill",
                                "ja" => "ツイル",
                                "ko" => "능직",
                            },
                            checked: app.plaid_editor.twill,
                            style: checkbox,
                        ) => app.update_bucket_plaid_editor(
                            app.plaid_editor.name,
                            app.plaid_editor.structure_id,
                            app.plaid_editor.base_hex,
                            app.plaid_editor.primary_hex,
                            app.plaid_editor.secondary_hex,
                            app.plaid_editor.accent_hex,
                            app.plaid_editor.tile_size,
                            app.plaid_editor.twill,
                        )
                    }

                    // Conditional validation error message
                    if app.plaid_editor.error_message != "" {
                        Stack(variant: sharp_tag_error) {
                            Row(padding_x: 10, padding_y: 6, align: center) {
                                Text(
                                    content: app.plaid_editor.error_message,
                                    style: caption,
                                    lines: 2,
                                )
                            }
                        }
                    }

                    Divider

                    // Footer buttons
                    Row(gap: 8, align: center) {
                        if app.plaid_editor.editing_is_custom {
                            Button(
                                id: plaid_ed_delete,
                                label: tr! {
                                    "zh-Hans" => "删除",
                                    "zh-Hant" => "刪除",
                                    "en" => "Delete",
                                    "ja" => "削除",
                                    "ko" => "삭제",
                                },
                                role: destructive,
                                variant: pref_danger_btn,
                            ) => app.delete_bucket_plaid_custom_preset(app.plaid_editor.editing_preset_id)
                        }
                        Spacer
                        Button(
                            id: plaid_ed_cancel,
                            label: tr! {
                                "zh-Hans" => "取消",
                                "zh-Hant" => "取消",
                                "en" => "Cancel",
                                "ja" => "キャンセル",
                                "ko" => "취소",
                            },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_bucket_plaid_editor()

                        if app.plaid_editor.editing_is_custom {
                            Button(
                                id: plaid_ed_save_as,
                                label: tr! {
                                    "zh-Hans" => "另存为新预设",
                                    "zh-Hant" => "另存為新預設",
                                    "en" => "Save as New",
                                    "ja" => "新規保存",
                                    "ko" => "새 프리셋으로 저장",
                                },
                                variant: sharp_btn,
                            ) => app.save_bucket_plaid_custom_preset(true)
                            Button(
                                id: plaid_ed_save_cur,
                                label: tr! {
                                    "zh-Hans" => "保存更改",
                                    "zh-Hant" => "儲存變更",
                                    "en" => "Save Changes",
                                    "ja" => "変更を保存",
                                    "ko" => "변경 저장",
                                },
                                prominence: prominent,
                                default_focus: true,
                                variant: sharp_primary,
                            ) => app.save_bucket_plaid_custom_preset(false)
                        } else {
                            Button(
                                id: plaid_ed_save_new,
                                label: tr! {
                                    "zh-Hans" => "另存为新预设",
                                    "zh-Hant" => "另存為新預設",
                                    "en" => "Save as New",
                                    "ja" => "新規保存",
                                    "ko" => "새 프리셋으로 저장",
                                },
                                prominence: prominent,
                                default_focus: true,
                                variant: sharp_primary,
                            ) => app.save_bucket_plaid_custom_preset(true)
                        }
                    }
                }
            }
        } => app.close_bucket_plaid_editor()
    }
}
