//! Third-party declarative plugin modal (`DialogKind::PluginModal`)
//! and Bedrock 3D Pose & Animation selector modal (`DialogKind::BedrockActions`).

use super::{viewport_3d_host, viewport_3d_host_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PluginModalFieldKind};

/// Generic declarative modal dialog for third-party JS plugins (`DialogKind::PluginModal`).
#[component]
pub fn plugin_generic_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 560, height: 520) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Text(content: app.plugins.active_modal.title, style: headline)
                    if app.plugins.active_modal.description != "" {
                        Text(
                            content: app.plugins.active_modal.description,
                            style: caption,
                            emphasis: secondary,
                            lines: 3,
                        )
                    }
                    Divider

                    if app.plugins.active_modal.viewport_id != "" {
                        Stack(height: 220) {
                            viewport_3d_host(
                                app: app,
                                vp_id: app.plugins.active_modal.viewport_id,
                                vp_revision: app.plugins.active_modal.viewport_revision,
                                is_six_view: false,
                                fallback: app.plugins.active_modal.viewport_url,
                            )
                        }
                        Divider
                    }

                    ScrollView {
                        Column(gap: 8) {
                            ForEach(items: app.plugins.active_modal.fields, key: id) |field| {
                                match field.kind {
                                    PluginModalFieldKind::Heading => {
                                        Text(
                                            content: field.label,
                                            style: caption,
                                            bold: true,
                                            lines: 1,
                                        )
                                    }
                                    PluginModalFieldKind::Text => {
                                        TextInput(
                                            id: pgm_text,
                                            label: field.label,
                                            current: field.value_text,
                                        ) => app.plugin_modal_set_field(
                                            field.id,
                                            field.value_text,
                                            field.value_num,
                                            field.value_bool,
                                        )
                                    }
                                    PluginModalFieldKind::Slider => {
                                        Slider(
                                            id: pgm_slider,
                                            label: field.label,
                                            current: field.value_num,
                                            continuous: true,
                                            min: 0.0,
                                            max: 100.0,
                                            step: 1.0,
                                        ) => app.plugin_modal_set_field(
                                            field.id,
                                            field.value_text,
                                            field.value_num,
                                            field.value_bool,
                                        )
                                    }
                                    PluginModalFieldKind::Toggle => {
                                        Switch(
                                            id: pgm_toggle,
                                            label: field.label,
                                            checked: field.value_bool,
                                        ) => app.plugin_modal_set_field(
                                            field.id,
                                            field.value_text,
                                            field.value_num,
                                            field.value_bool,
                                        )
                                    }
                                    PluginModalFieldKind::Select => {
                                        TextInput(
                                            id: pgm_select,
                                            label: field.label,
                                            current: field.value_text,
                                        ) => app.plugin_modal_set_field(
                                            field.id,
                                            field.value_text,
                                            field.value_num,
                                            field.value_bool,
                                        )
                                    }
                                    PluginModalFieldKind::Button => {
                                        Button(
                                            id: pgm_btn,
                                            label: field.label,
                                            variant: sharp_btn,
                                        ) => app.plugin_modal_action(field.id)
                                    }
                                }
                            }
                        }
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        Spacer
                        Button(
                            id: pgm_close,
                            label: tr! {
                                "zh-Hans" => "关闭",
                                "zh-Hant" => "關閉",
                                "en" => "Close",
                                "ja" => "閉じる",
                                "ko" => "닫기"
                            },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        if app.plugins.active_modal.primary_action_id != "" {
                            Button(
                                id: pgm_primary,
                                label: app.plugins.active_modal.primary_action_label,
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.plugin_modal_action(app.plugins.active_modal.primary_action_id)
                        }
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// Bedrock 3D Pose & Animation selector modal (`DialogKind::BedrockActions`, 1:1 MisaRin1 layout).
/// Wide split view: left search + category filter + list, right large draggable 3D live preview.
#[component]
pub fn bedrock_actions_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 760, height: 520) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "切换动作",
                                "zh-Hant" => "切換動作",
                                "en" => "Bedrock Actions",
                                "ja" => "アクション切替",
                                "ko" => "동작 전환"
                            },
                            style: headline,
                        )
                        Spacer
                        Button(
                            id: ba_close_top,
                            label: tr! {
                                "zh-Hans" => "完成",
                                "zh-Hant" => "完成",
                                "en" => "Done",
                                "ja" => "完了",
                                "ko" => "완료"
                            },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.close_dialog()
                    }
                    Divider

                    Row(gap: 12, align: top) {
                        // Left column (~270px): search + category switcher + animation list
                        Stack(width: 270) {
                            Column(gap: 8) {
                                TextInput(
                                    id: ba_search,
                                    label: tr! {
                                        "zh-Hans" => "搜索动作",
                                        "zh-Hant" => "搜尋動作",
                                        "en" => "Search Actions",
                                        "ja" => "アクションを検索",
                                        "ko" => "동작 검색"
                                    },
                                    label_hidden: true,
                                    current: app.bedrock_actions.search,
                                    prompt: tr! {
                                        "zh-Hans" => "搜索姿势或动画…",
                                        "zh-Hant" => "搜尋姿勢或動畫…",
                                        "en" => "Filter poses & animations…",
                                        "ja" => "ポーズ・アニメを検索…",
                                        "ko" => "포즈 또는 애니메이션 검색…"
                                    },
                                ) => app.host3d_bedrock_actions_set_filter(
                                    app.bedrock_actions.search,
                                    app.bedrock_actions.category,
                                )

                                // Category segmented buttons: 全部 / 姿势 / 动画
                                Row(gap: 4, align: center) {
                                    if app.bedrock_actions.category == "all" || app.bedrock_actions.category == "" {
                                        Button(
                                            id: ba_cat_all_on,
                                            label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => app.host3d_bedrock_actions_set_filter(app.bedrock_actions.search, "all")
                                    } else {
                                        Button(
                                            id: ba_cat_all_off,
                                            label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => app.host3d_bedrock_actions_set_filter(app.bedrock_actions.search, "all")
                                    }

                                    if app.bedrock_actions.category == "static" {
                                        Button(
                                            id: ba_cat_static_on,
                                            label: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Poses", "ja" => "ポーズ", "ko" => "포즈" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => app.host3d_bedrock_actions_set_filter(app.bedrock_actions.search, "static")
                                    } else {
                                        Button(
                                            id: ba_cat_static_off,
                                            label: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Poses", "ja" => "ポーズ", "ko" => "포즈" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => app.host3d_bedrock_actions_set_filter(app.bedrock_actions.search, "static")
                                    }

                                    if app.bedrock_actions.category == "dynamic" {
                                        Button(
                                            id: ba_cat_dyn_on,
                                            label: tr! { "zh-Hans" => "动画", "zh-Hant" => "動畫", "en" => "Loops", "ja" => "アニメ", "ko" => "애니" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) => app.host3d_bedrock_actions_set_filter(app.bedrock_actions.search, "dynamic")
                                    } else {
                                        Button(
                                            id: ba_cat_dyn_off,
                                            label: tr! { "zh-Hans" => "动画", "zh-Hant" => "動畫", "en" => "Loops", "ja" => "アニメ", "ko" => "애니" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) => app.host3d_bedrock_actions_set_filter(app.bedrock_actions.search, "dynamic")
                                    }
                                }

                                // Pinned default stand pose
                                if app.bedrock_actions.selected_animation == "" {
                                    Stack(variant: layer_row_active) {
                                        Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                                            Button(
                                                id: ba_none_active,
                                                label: tr! {
                                                    "zh-Hans" => "无（默认站姿）",
                                                    "zh-Hant" => "無（預設站姿）",
                                                    "en" => "None (Default Pose)",
                                                    "ja" => "なし（標準立ち）",
                                                    "ko" => "없음 (기본 자세)"
                                                },
                                                width: fill,
                                                prominence: plain,
                                                variant: layer_name_active,
                                            ) => app.host3d_bedrock_actions_select("")
                                        }
                                    }
                                } else {
                                    Stack(variant: layer_row) {
                                        Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                                            Button(
                                                id: ba_none_idle,
                                                label: tr! {
                                                    "zh-Hans" => "无（默认站姿）",
                                                    "zh-Hant" => "無（預設站姿）",
                                                    "en" => "None (Default Pose)",
                                                    "ja" => "なし（標準立ち）",
                                                    "ko" => "없음 (기본 자세)"
                                                },
                                                width: fill,
                                                prominence: plain,
                                                variant: layer_name_idle,
                                            ) => app.host3d_bedrock_actions_select("")
                                        }
                                    }
                                }

                                Divider

                                // Scrollable filtered pose/animation list
                                ScrollView {
                                    Column(gap: 2) {
                                        ForEach(items: app.bedrock_actions.filtered_animations, key: name) |anim| {
                                            if app.bedrock_actions.selected_animation == anim.name {
                                                Stack(variant: layer_row_active) {
                                                    Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                                                        Button(
                                                            id: ba_item_active,
                                                            label: anim.display_name,
                                                            width: fill,
                                                            prominence: plain,
                                                            variant: layer_name_active,
                                                        ) => app.host3d_bedrock_actions_select(anim.name)
                                                        if anim.is_dynamic {
                                                            Stack(variant: sharp_tag_accent) {
                                                                Row(padding_x: 5, padding_y: 1, align: center) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "动画", "zh-Hant" => "動畫", "en" => "Anim", "ja" => "動", "ko" => "애니" },
                                                                        style: caption2,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        } else {
                                                            Stack(variant: sharp_tag) {
                                                                Row(padding_x: 5, padding_y: 1, align: center) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "姿", "ko" => "포즈" },
                                                                        style: caption2,
                                                                        emphasis: secondary,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            } else {
                                                Stack(variant: layer_row) {
                                                    Row(gap: 6, padding_x: 8, padding_y: 5, align: center) {
                                                        Button(
                                                            id: ba_item_idle,
                                                            label: anim.display_name,
                                                            width: fill,
                                                            prominence: plain,
                                                            variant: layer_name_idle,
                                                        ) => app.host3d_bedrock_actions_select(anim.name)
                                                        if anim.is_dynamic {
                                                            Stack(variant: sharp_tag_accent) {
                                                                Row(padding_x: 5, padding_y: 1, align: center) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "动画", "zh-Hant" => "動畫", "en" => "Anim", "ja" => "動", "ko" => "애니" },
                                                                        style: caption2,
                                                                        lines: 1,
                                                                    )
                                                                }
                                                            }
                                                        } else {
                                                            Stack(variant: sharp_tag) {
                                                                Row(padding_x: 5, padding_y: 1, align: center) {
                                                                    Text(
                                                                        content: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "姿", "ko" => "포즈" },
                                                                        style: caption2,
                                                                        emphasis: secondary,
                                                                        lines: 1,
                                                                    )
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

                        Divider

                        // Right column: large draggable 3D preview viewport
                        Stack {
                            viewport_3d_host(
                                app: app,
                                vp_id: app.bedrock_actions.viewport_id,
                                vp_revision: app.bedrock_actions.viewport_revision,
                                is_six_view: false,
                                fallback: app.bedrock_actions.preview_url,
                            )
                        }
                    }
                }
            }
        } => app.close_dialog()
    }
}
