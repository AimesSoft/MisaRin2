//! External Plugin UI layer & shared 3D interactive host components:
//! - `viewport_3d_host`: cross-platform 5-backend interactive 3D viewport (`NativeView(id: viewport_3d)`)
//! - `floating_drag_bar_host`: jitter-free 2D card drag handle (`NativeView(id: floating_drag_bar)`)
//! - `plugin_floating_cards_overlay`: canvas-embedded multi-instance draggable floating cards
//! - `plugin_manager_modal`: install / enable / disable / uninstall / quick-launch plugins
//! - `plugin_generic_modal`: declarative modal UI driven by third-party external JS plugins
//! - `bedrock_actions_modal`: 1:1 MisaRin1 split pose & animation browser with live 3D preview

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PluginModalFieldKind, PluginSource};

/// Shared interactive 3D viewport wrapper backed by all 5 platform-native `viewport_3d` views.
#[component]
pub fn viewport_3d_host(
    app: misarin::Client,
    vp_id: String,
    vp_revision: i64,
    is_six_view: bool,
    fallback: MediaSource,
) -> impl View {
    ui! {
        NativeView(
            id: viewport_3d,
            label: tr! {
                "zh-Hans" => "3D 交互视口",
                "zh-Hant" => "3D 互動檢視埠",
                "en" => "3D Viewport",
                "ja" => "3D ビューポート",
                "ko" => "3D 뷰포트"
            },
            swiftui: "native/viewport_3d.swiftui.swift",
            winui3: "native/viewport_3d.winui3.cpp",
            compose: "native/viewport_3d.compose.kt",
            gtk: "native/viewport_3d.gtk.rs",
            web: "native/viewport_3d.web.js",
        ) {
            NativeValue(name: viewport_id, value: vp_id)
            NativeValue(name: revision, value: vp_revision)
            NativeValue(name: six_view, value: is_six_view)

            NativeAction(
                id: reset_camera,
                label: tr! {
                    "zh-Hans" => "复位视角",
                    "zh-Hant" => "重設視角",
                    "en" => "Reset Camera",
                    "ja" => "カメラリセット",
                    "ko" => "카메라 초기화"
                },
            ) => app.host3d_viewport_reset(vp_id)

            Fallback {
                Image(
                    source: fallback,
                    width: 280,
                    height: 240,
                    fit: contain,
                    label: tr! {
                        "zh-Hans" => "3D 预览",
                        "zh-Hant" => "3D 預覽",
                        "en" => "3D Preview",
                        "ja" => "3D プレビュー",
                        "ko" => "3D 미리보기"
                    },
                )
            }
        }
    }
}

/// Shared floating card header drag handle backed by all 5 platform-native `floating_drag_bar` views.
#[component]
pub fn floating_drag_bar_host(
    app: misarin::Client,
    target_card_id: String,
    #[content] card_title: String,
) -> impl View {
    ui! {
        NativeView(
            id: floating_drag_bar,
            label: tr! {
                "zh-Hans" => "悬浮卡片拖拽栏",
                "zh-Hant" => "懸浮卡片拖曳列",
                "en" => "Floating Card Drag Bar",
                "ja" => "フローティングカードドラッグバー",
                "ko" => "플로팅 카드 드래그 바"
            },
            swiftui: "native/floating_drag_bar.swiftui.swift",
            winui3: "native/floating_drag_bar.winui3.cpp",
            compose: "native/floating_drag_bar.compose.kt",
            gtk: "native/floating_drag_bar.gtk.rs",
            web: "native/floating_drag_bar.web.js",
        ) {
            NativeValue(name: card_id, value: target_card_id)
            NativeValue(name: title, value: card_title)

            NativeAction(
                id: focus_card,
                label: tr! {
                    "zh-Hans" => "置顶卡片",
                    "zh-Hant" => "置頂卡片",
                    "en" => "Focus Card",
                    "ja" => "前面へ移動",
                    "ko" => "앞으로 가져오기"
                },
            ) => app.plugin_focus_floating_card(target_card_id)

            Fallback {
                Text(content: card_title, style: caption, bold: true, lines: 1)
            }
        }
    }
}

/// Zero-bilinear physical-pixel nearest-neighbor thumbnail view backed by all 5 platform-native `pixel_image` views.
#[component]
pub fn pixel_image_view(
    source: MediaSource,
    checker: bool,
    checker_cell: i64,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        NativeView(
            id: pixel_image,
            label: tr! {
                "zh-Hans" => "像素缩略图",
                "zh-Hant" => "像素縮圖",
                "en" => "Pixel Thumbnail",
                "ja" => "ピクセルサムネイル",
                "ko" => "픽셀 썸네일"
            },
            swiftui: "native/pixel_image.swiftui.swift",
            winui3: "native/pixel_image.winui3.cpp",
            compose: "native/pixel_image.compose.kt",
            gtk: "native/pixel_image.gtk.rs",
            web: "native/pixel_image.web.js",
        ) {
            NativeValue(name: src, value: source.url)
            NativeValue(name: checker, value: checker)
            NativeValue(name: checker_cell, value: checker_cell)

            NativeAction(
                id: refresh,
                label: tr! {
                    "zh-Hans" => "刷新缩略图",
                    "zh-Hant" => "重新整理縮圖",
                    "en" => "Refresh Thumbnail",
                    "ja" => "サムネイルを更新",
                    "ko" => "썸네일 새로고침"
                },
            ) => draft.pixel_image_refresh_tick.add(1)

            Fallback {
                Image(
                    source: source,
                    height: 64,
                    fit: contain,
                    label: tr! {
                        "zh-Hans" => "像素缩略图",
                        "zh-Hant" => "像素縮圖",
                        "en" => "Pixel Thumbnail",
                        "ja" => "ピクセルサムネイル",
                        "ko" => "픽셀 썸네일"
                    },
                )
            }
        }
    }
}

/// Compact header action button inside a floating plugin card (active/idle styling + cross-platform icons).
#[component]
pub fn floating_card_action_button(
    app: misarin::Client,
    card_id: String,
    act_id: String,
    #[content] act_label: String,
    act_active: bool,
    act_enabled: bool,
) -> impl View {
    ui! {
        Tooltip(content: act_label) {
            if act_id == "close" {
                IconButton(
                    id: fc_btn_close,
                    icon: "xmark",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: act_enabled,
                    variant: floating_card_close,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else if act_id == "actions" {
                if act_active {
                    IconButton(
                        id: fc_btn_actions_on,
                        icon: "assets/icons/play.svg",
                        font_size: 11,
                        height: 24,
                        enabled: act_enabled,
                        variant: sharp_tool_active,
                        label: act_label,
                    ) => app.plugin_card_action(card_id, act_id)
                } else {
                    IconButton(
                        id: fc_btn_actions_off,
                        icon: "assets/icons/play.svg",
                        font_size: 11,
                        height: 24,
                        prominence: plain,
                        enabled: act_enabled,
                        variant: sharp_tool,
                        label: act_label,
                    ) => app.plugin_card_action(card_id, act_id)
                }
            } else if act_id == "refresh_texture" {
                IconButton(
                    id: fc_btn_refresh,
                    icon: "assets/icons/swap.svg",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: act_enabled,
                    variant: sharp_tool,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else if act_id == "reset_camera" {
                IconButton(
                    id: fc_btn_reset,
                    icon: "assets/icons/reset_view.svg",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: act_enabled,
                    variant: sharp_tool,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else if act_id == "bake" {
                IconButton(
                    id: fc_btn_bake,
                    icon: "assets/icons/camera.svg",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: act_enabled,
                    variant: sharp_tool,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else if act_id == "toggle_six_view" {
                if act_active {
                    IconButton(
                        id: fc_btn_six_on,
                        icon: "assets/icons/pixel_grid.svg",
                        font_size: 11,
                        height: 24,
                        enabled: act_enabled,
                        variant: sharp_tool_active,
                        label: act_label,
                    ) => app.plugin_card_action(card_id, act_id)
                } else {
                    IconButton(
                        id: fc_btn_six_off,
                        icon: "assets/icons/pixel_grid.svg",
                        font_size: 11,
                        height: 24,
                        prominence: plain,
                        enabled: act_enabled,
                        variant: sharp_tool,
                        label: act_label,
                    ) => app.plugin_card_action(card_id, act_id)
                }
            } else if act_active {
                IconButton(
                    id: fc_btn_custom_on,
                    icon: "assets/icons/sparkles.svg",
                    font_size: 11,
                    height: 24,
                    enabled: act_enabled,
                    variant: sharp_tool_active,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else {
                IconButton(
                    id: fc_btn_custom_off,
                    icon: "assets/icons/sparkles.svg",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: act_enabled,
                    variant: sharp_tool,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            }
        }
    }
}

/// Canvas-embedded multi-instance draggable floating plugin cards overlay (1:1 MisaRin1 parity).
/// Mounted inside `canvas_stage`'s top-level `Stack` above the drawing canvas surface.
#[component]
pub fn plugin_floating_cards_overlay(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            ForEach(items: app.plugins.floating_cards, key: id) |card| {
                Positioned(x: card.x, y: card.y, width: card.width, height: card.height) {
                    Stack(variant: floating_card_shell) {
                        Column(gap: 0) {
                            // 32px draggable header bar + compact right-aligned action buttons
                            Stack(variant: floating_card_header, height: 32) {
                                Row(gap: 2, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                    floating_drag_bar_host(
                                        app: app,
                                        target_card_id: card.id,
                                        card_title: card.title,
                                    )
                                    ForEach(items: card.actions, key: id) |act| {
                                        floating_card_action_button(
                                            app: app,
                                            card_id: card.id,
                                            act_id: act.id,
                                            act_label: act.label,
                                            act_active: act.active,
                                            act_enabled: act.enabled,
                                        )
                                    }
                                }
                            }
                            Divider

                            // Interactive 3D viewport body filling remaining height
                            Stack {
                                viewport_3d_host(
                                    app: app,
                                    vp_id: card.viewport_id,
                                    vp_revision: card.viewport_revision,
                                    is_six_view: card.show_six_view_labels,
                                    fallback: card.viewport_url,
                                )
                            }

                            // Optional compact bottom zoom strip
                            if card.show_zoom_slider {
                                Divider
                                Stack(variant: floating_card_footer, height: 28) {
                                    Row(gap: 6, padding_x: 8, padding_y: 0, height: 28, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "缩放",
                                                "zh-Hant" => "縮放",
                                                "en" => "Zoom",
                                                "ja" => "ズーム",
                                                "ko" => "확대"
                                            },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Slider(
                                            id: fc_zoom_slider,
                                            label: tr! {
                                                "zh-Hans" => "缩放",
                                                "zh-Hant" => "縮放",
                                                "en" => "Zoom",
                                                "ja" => "ズーム",
                                                "ko" => "확대"
                                            },
                                            label_hidden: true,
                                            current: card.zoom,
                                            continuous: true,
                                            min: 0.35,
                                            max: 4.0,
                                            step: 0.05,
                                        ) => app.plugin_set_floating_card_zoom(card.id, card.zoom)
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

/// Plugin Manager modal (`DialogKind::PluginManager`).
#[component]
pub fn plugin_manager_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 680, height: 440, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "插件管理",
                                "zh-Hant" => "外掛管理",
                                "en" => "Plugin Manager",
                                "ja" => "プラグイン管理",
                                "ko" => "플러그인 관리"
                            },
                            style: headline,
                        )
                        Spacer
                        Button(
                            id: pm_install_btn,
                            label: tr! {
                                "zh-Hans" => "安装插件…",
                                "zh-Hant" => "安裝外掛…",
                                "en" => "Install Plugin…",
                                "ja" => "プラグインをインストール…",
                                "ko" => "플러그인 설치…"
                            },
                            pick: draft.plugin_install_file,
                            files: ".zip .mrplugin .json",
                            variant: sharp_primary,
                        ) => draft.plugin_install_pick_trigger.add(1)
                        Button(
                            id: pm_refresh_btn,
                            label: tr! {
                                "zh-Hans" => "刷新",
                                "zh-Hant" => "重新整理",
                                "en" => "Refresh",
                                "ja" => "更新",
                                "ko" => "새로고침"
                            },
                            variant: sharp_btn,
                        ) => app.refresh_plugins()
                        Button(
                            id: pm_close_btn,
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
                    }

                    if app.plugins.last_notice != "" {
                        Stack(variant: plugin_notice_bar) {
                            Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                                Text(
                                    content: app.plugins.last_notice,
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 2,
                                )
                                Spacer
                            }
                        }
                    }

                    Divider

                    ScrollView {
                        Column(gap: 8) {
                            ForEach(items: app.plugins.items, key: id) |p| {
                                Stack(variant: plugin_card_row) {
                                    Column(gap: 8, padding: 12) {
                                        Row(gap: 12, align: top) {
                                            Image(
                                                source: p.icon_url,
                                                width: 44,
                                                height: 44,
                                                fit: contain,
                                                label: p.title,
                                            )
                                            Column(gap: 4) {
                                                Row(gap: 6, align: center) {
                                                    Text(
                                                        content: p.title,
                                                        style: subheadline,
                                                        bold: true,
                                                        lines: 1,
                                                    )
                                                    Text(
                                                        content: tr! {
                                                            "zh-Hans" => "v{ver} · {author}",
                                                            "zh-Hant" => "v{ver} · {author}",
                                                            "en" => "v{ver} · {author}",
                                                            "ja" => "v{ver} · {author}",
                                                            "ko" => "v{ver} · {author}";
                                                            ver: p.version,
                                                            author: p.author
                                                        },
                                                        style: code,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                    if p.source == PluginSource::Bundled {
                                                        Badge(
                                                            content: tr! {
                                                                "zh-Hans" => "预装",
                                                                "zh-Hant" => "預裝",
                                                                "en" => "Bundled",
                                                                "ja" => "標準",
                                                                "ko" => "기본"
                                                            },
                                                        )
                                                    } else {
                                                        Badge(
                                                            content: tr! {
                                                                "zh-Hans" => "外部",
                                                                "zh-Hant" => "外部",
                                                                "en" => "External",
                                                                "ja" => "外部",
                                                                "ko" => "외부"
                                                            },
                                                            tone: accent,
                                                        )
                                                    }
                                                }
                                                if p.description != "" {
                                                    Text(
                                                        content: p.description,
                                                        style: caption,
                                                        emphasis: secondary,
                                                        lines: 2,
                                                    )
                                                }
                                                if p.has_error {
                                                    Label(
                                                        title: p.error_message,
                                                        icon: "exclamationmark.triangle",
                                                        style: caption2,
                                                        color: status.error,
                                                    )
                                                }
                                            }
                                            Spacer
                                            Row(gap: 8, align: center) {
                                                Switch(
                                                    id: pm_toggle,
                                                    label: p.title,
                                                    label_hidden: true,
                                                    checked: p.enabled,
                                                ) => app.set_plugin_enabled(p.id, p.enabled)
                                                if p.source == PluginSource::User {
                                                    Button(
                                                        id: pm_uninstall,
                                                        label: tr! {
                                                            "zh-Hans" => "卸载",
                                                            "zh-Hant" => "解除安裝",
                                                            "en" => "Uninstall",
                                                            "ja" => "削除",
                                                            "ko" => "제거"
                                                        },
                                                        role: destructive,
                                                        variant: sharp_btn,
                                                    ) => app.uninstall_plugin(p.id)
                                                }
                                            }
                                        }

                                        if p.enabled {
                                            Flow(gap: 6) {
                                                ForEach(items: p.menus, key: id) |m| {
                                                    if m.plugin_id == "minecraft-bedrock-3d" && m.action_id == "import_model" {
                                                        Button(
                                                            id: pm_menu_import_bedrock,
                                                            label: m.label,
                                                            pick: draft.plugin_bedrock_import_file,
                                                            files: ".json",
                                                            variant: sharp_micro,
                                                        ) => draft.plugin_bedrock_import_trigger.add(1)
                                                    } else {
                                                        Button(
                                                            id: pm_menu_launch,
                                                            label: m.label,
                                                            variant: sharp_micro,
                                                        ) => app.invoke_plugin_menu(m.plugin_id, m.action_id, "{}")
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
        } => app.close_dialog()
    }
}

/// Generic declarative modal dialog for third-party JS plugins (`DialogKind::PluginModal`).
#[component]
pub fn plugin_generic_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 560, height: 520, cover: compact) {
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
        Modal(width: 760, height: 520, cover: compact) {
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
                                                            Badge(
                                                                content: tr! { "zh-Hans" => "动画", "zh-Hant" => "動畫", "en" => "Anim", "ja" => "動", "ko" => "애니" },
                                                                tone: accent,
                                                            )
                                                        } else {
                                                            Badge(
                                                                content: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "姿", "ko" => "포즈" },
                                                            )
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
                                                            Badge(
                                                                content: tr! { "zh-Hans" => "动画", "zh-Hant" => "動畫", "en" => "Anim", "ja" => "動", "ko" => "애니" },
                                                                tone: accent,
                                                            )
                                                        } else {
                                                            Badge(
                                                                content: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "姿", "ko" => "포즈" },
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
