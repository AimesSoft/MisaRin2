//! External Plugin UI layer & shared 3D interactive host components:
//! - `viewport_3d_host`: cross-platform 5-backend interactive 3D viewport (`NativeView(id: viewport_3d)`)
//! - `floating_drag_bar_host`: jitter-free 2D card drag handle (`NativeView(id: floating_drag_bar)`)
//! - `plugin_floating_cards_overlay`: canvas-embedded multi-instance draggable floating cards
//! - `plugin_manager_modal`: install / enable / disable / uninstall / quick-launch plugins
//! - `plugin_generic_modal`: declarative modal UI driven by third-party external JS plugins
//! - `bedrock_actions_modal`: 1:1 MisaRin1 split pose & animation browser with live 3D preview

use crate::AppWindows;
use crate::state::{Floating3dWindowDraft, PluginManagerTab, StudioDraft};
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
            gpui: "native/viewport_3d.gpui.rs",
            qt: "native/viewport_3d.qt.cpp",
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
            gpui: "native/floating_drag_bar.gpui.rs",
            qt: "native/floating_drag_bar.qt.cpp",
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
            gpui: "native/pixel_image.gpui.rs",
            qt: "native/pixel_image.qt.cpp",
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
            } else if act_id == "cycle_shading" {
                IconButton(
                    id: fc_btn_shading,
                    icon: "assets/icons/bw_proof.svg",
                    font_size: 11,
                    height: 24,
                    prominence: plain,
                    enabled: act_enabled,
                    variant: sharp_tool,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else if act_id == "open_studio" {
                IconButton(
                    id: fc_btn_studio,
                    icon: "assets/icons/sliders.svg",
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
                    icon: "assets/icons/plugin.svg",
                    font_size: 11,
                    height: 24,
                    enabled: act_enabled,
                    variant: sharp_tool_active,
                    label: act_label,
                ) => app.plugin_card_action(card_id, act_id)
            } else {
                IconButton(
                    id: fc_btn_custom_off,
                    icon: "assets/icons/plugin.svg",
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

/// Multi-instance borderless OS utility window body for 3D / external plugin floating cards
/// (`Window(id: floating_3d_window, multi: true)`).
#[component]
pub fn floating_3d_window_body(
    app: misarin::Client,
    windows: AppWindows,
    #[session] card_draft: Floating3dWindowDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            ForEach(items: app.plugins.floating_cards, key: id) |card| {
                if card.id == window.key {
                    Column(gap: 0) {
                        // 30px compact borderless header bar: drag handle + card actions + pin + close
                        Stack(variant: floating_card_header, height: 30) {
                            Row(gap: 2, padding_x: 4, padding_y: 0, height: 30, align: center) {
                                WindowDragArea {
                                    Row(gap: 5, padding_x: 4, height: 30, align: center) {
                                        Label(
                                            title: tr! {
                                                "zh-Hans" => "拖拽移动窗口",
                                                "zh-Hant" => "拖曳移動視窗",
                                                "en" => "Drag Window",
                                                "ja" => "ウィンドウを移動",
                                                "ko" => "창 이동"
                                            },
                                            icon: "assets/icons/grip.svg",
                                            font_size: 12,
                                            color: icon.secondary,
                                            display: icon,
                                        )
                                        Text(content: card.title, style: caption, bold: true, lines: 1)
                                        Spacer
                                    }
                                }
                                ForEach(items: card.actions, key: id) |act| {
                                    if act.id != "close" {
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
                                Stack(variant: pref_rule_line, width: 1, height: 14) {}
                                if card_draft.pinned {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "取消全局置顶",
                                            "zh-Hant" => "取消全域置頂",
                                            "en" => "Unpin from All Apps",
                                            "ja" => "最前面表示を解除",
                                            "ko" => "항상 위 고정 해제"
                                        },
                                    ) {
                                        IconButton(
                                            id: f3d_win_pin_on,
                                            icon: "assets/icons/pin.svg",
                                            font_size: 11,
                                            height: 24,
                                            variant: sharp_tool_active,
                                            label: tr! {
                                                "zh-Hans" => "取消全局置顶",
                                                "zh-Hant" => "取消全域置頂",
                                                "en" => "Unpin from All Apps",
                                                "ja" => "最前面表示を解除",
                                                "ko" => "항상 위 고정 해제"
                                            },
                                        ) => card_draft.pinned.toggle()
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "全局置顶",
                                            "zh-Hant" => "全域置頂",
                                            "en" => "Pin Above All Apps",
                                            "ja" => "常に最前面に表示",
                                            "ko" => "항상 위에 고정"
                                        },
                                    ) {
                                        IconButton(
                                            id: f3d_win_pin_off,
                                            icon: "assets/icons/pin.svg",
                                            font_size: 11,
                                            height: 24,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! {
                                                "zh-Hans" => "全局置顶",
                                                "zh-Hant" => "全域置頂",
                                                "en" => "Pin Above All Apps",
                                                "ja" => "常に最前面に表示",
                                                "ko" => "항상 위에 고정"
                                            },
                                        ) => card_draft.pinned.toggle()
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "关闭",
                                        "zh-Hant" => "關閉",
                                        "en" => "Close",
                                        "ja" => "閉じる",
                                        "ko" => "닫기"
                                    },
                                ) {
                                    IconButton(
                                        id: f3d_win_close,
                                        icon: "xmark",
                                        font_size: 11,
                                        height: 24,
                                        prominence: plain,
                                        variant: floating_card_close,
                                        label: tr! {
                                            "zh-Hans" => "关闭",
                                            "zh-Hant" => "關閉",
                                            "en" => "Close",
                                            "ja" => "閉じる",
                                            "ko" => "닫기"
                                        },
                                    ) => app.plugin_card_action(card.id, "close")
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

                        // Optional compact bottom strip: active shading mode chip + zoom slider + 1× reset
                        if card.show_zoom_slider {
                            Divider
                            Stack(variant: floating_card_footer, height: 28) {
                                Row(gap: 6, padding_x: 8, padding_y: 0, height: 28, align: center) {
                                    if card.plugin_id == "handref-3d" && card.subtitle != "" {
                                        Button(
                                            id: f3d_win_hr_shade,
                                            label: card.subtitle,
                                            height: 20,
                                            variant: sharp_micro,
                                        ) => app.host3d_handref_card_cycle_shading(card.id)
                                    } else if card.subtitle != "" {
                                        Stack(variant: sharp_tag) {
                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                Text(
                                                    content: card.subtitle,
                                                    style: caption2,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            }
                                        }
                                    }
                                    Slider(
                                        id: f3d_win_zoom_slider,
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
                                        min: 0.4,
                                        max: 4.0,
                                        step: 0.05,
                                    ) => app.plugin_set_floating_card_zoom(card.id, card.zoom)
                                    Button(
                                        id: f3d_win_zoom_1x,
                                        label: tr! {
                                            "zh-Hans" => "1×",
                                            "zh-Hant" => "1×",
                                            "en" => "1×",
                                            "ja" => "1×",
                                            "ko" => "1×"
                                        },
                                        height: 20,
                                        variant: sharp_micro,
                                    ) => app.plugin_set_floating_card_zoom(card.id, 1.0)
                                }
                            }
                        }
                    }
                }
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

                            // Optional compact bottom strip: active shading mode chip + zoom slider + 1× reset
                            if card.show_zoom_slider {
                                Divider
                                Stack(variant: floating_card_footer, height: 28) {
                                    Row(gap: 6, padding_x: 8, padding_y: 0, height: 28, align: center) {
                                        if card.plugin_id == "handref-3d" && card.subtitle != "" {
                                            Button(
                                                id: fc_hr_shade,
                                                label: card.subtitle,
                                                height: 20,
                                                variant: sharp_micro,
                                            ) => app.host3d_handref_card_cycle_shading(card.id)
                                        } else if card.subtitle != "" {
                                            Stack(variant: sharp_tag) {
                                                Row(padding_x: 5, padding_y: 1, align: center) {
                                                    Text(
                                                        content: card.subtitle,
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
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
                                            min: 0.4,
                                            max: 4.0,
                                            step: 0.05,
                                        ) => app.plugin_set_floating_card_zoom(card.id, card.zoom)
                                        Button(
                                            id: fc_zoom_1x,
                                            label: tr! {
                                                "zh-Hans" => "1×",
                                                "zh-Hant" => "1×",
                                                "en" => "1×",
                                                "ja" => "1×",
                                                "ko" => "1×"
                                            },
                                            height: 20,
                                            variant: sharp_micro,
                                        ) => app.plugin_set_floating_card_zoom(card.id, 1.0)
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

/// Plugin Manager & Store modal (`DialogKind::PluginManager`).
#[component]
pub fn plugin_manager_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 700, height: 480, cover: compact) {
            Stack(variant: modal_surface, align: top_leading) {
                Column(gap: 10, padding: 16) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "插件管理",
                                "zh-Hant" => "外掛管理",
                                "en" => "Plugins",
                                "ja" => "プラグイン",
                                "ko" => "플러그인"
                            },
                            style: headline,
                        )
                        Picker(
                            id: pm_tab,
                            label: tr! {
                                "zh-Hans" => "视图",
                                "zh-Hant" => "檢視",
                                "en" => "Tab",
                                "ja" => "タブ",
                                "ko" => "탭"
                            },
                            value: draft.plugin_manager_tab,
                            style: segmented,
                            label_hidden: true,
                        )
                        Spacer
                        Button(
                            id: pm_install_btn,
                            label: tr! {
                                "zh-Hans" => "本地安装…",
                                "zh-Hant" => "本機安裝…",
                                "en" => "Install File…",
                                "ja" => "ファイルから追加…",
                                "ko" => "파일에서 설치…"
                            },
                            pick: draft.plugin_install_file,
                            files: ".msr .zip .mrplugin .json .mrb .kpp .bundle .myb .gpl .ase .aseprite",
                            variant: sharp_btn,
                        ) => draft.plugin_install_pick_trigger.add(1)
                        if draft.plugin_manager_tab == PluginManagerTab::Store {
                            Button(
                                id: pm_store_refresh_btn,
                                label: tr! {
                                    "zh-Hans" => "刷新",
                                    "zh-Hant" => "重新整理",
                                    "en" => "Refresh",
                                    "ja" => "更新",
                                    "ko" => "새로고침"
                                },
                                enabled: !app.plugins.store_loading,
                                variant: sharp_btn,
                            ) => app.refresh_plugin_store()
                        } else if draft.plugin_manager_tab == PluginManagerTab::Installed {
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
                        }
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

                    Divider

                    if draft.plugin_manager_tab == PluginManagerTab::Installed {
                        if !app.plugins.has_installed_plugins {
                            Spacer
                            Row(align: center) {
                                Spacer
                                Column(gap: 10, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "尚未安装插件",
                                            "zh-Hant" => "尚未安裝外掛",
                                            "en" => "No plugins installed",
                                            "ja" => "プラグインは未インストールです",
                                            "ko" => "설치된 플러그인이 없습니다"
                                        },
                                        style: subheadline,
                                        emphasis: secondary,
                                    )
                                    Button(
                                        id: pm_open_store_empty,
                                        label: tr! {
                                            "zh-Hans" => "前往插件商店",
                                            "zh-Hant" => "前往外掛商店",
                                            "en" => "Browse Store",
                                            "ja" => "ストアを見る",
                                            "ko" => "스토어 보기"
                                        },
                                        variant: sharp_primary,
                                    ) => draft.plugin_manager_tab.set(PluginManagerTab::Store)
                                }
                                Spacer
                            }
                            Spacer
                        } else {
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
                                                            if p.source == PluginSource::Bundled {
                                                                Stack(variant: sharp_tag) {
                                                                    Row(padding_x: 5, padding_y: 1, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "预装",
                                                                                "zh-Hant" => "預裝",
                                                                                "en" => "Bundled",
                                                                                "ja" => "標準",
                                                                                "ko" => "기본"
                                                                            },
                                                                            style: caption2,
                                                                            emphasis: secondary,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            }
                                                            if p.kind == "palette_pack" || p.kind == "palette" {
                                                                Stack(variant: sharp_tag_accent) {
                                                                    Row(padding_x: 5, padding_y: 1, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "调色板",
                                                                                "zh-Hant" => "調色板",
                                                                                "en" => "Palette",
                                                                                "ja" => "パレット",
                                                                                "ko" => "팔레트"
                                                                            },
                                                                            style: caption2,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                                if p.color_count > 0 {
                                                                    Stack(variant: sharp_tag) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "{n} 色",
                                                                                    "zh-Hant" => "{n} 色",
                                                                                    "en" => "{n} colors",
                                                                                    "ja" => "{n} 色",
                                                                                    "ko" => "{n}색";
                                                                                    n: p.color_count
                                                                                },
                                                                                style: caption2,
                                                                                emphasis: secondary,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                }
                                                            } else if p.kind != "plugin" {
                                                                if p.brush_format == "mrb" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "MisaRin 笔刷",
                                                                                    "zh-Hant" => "MisaRin 筆刷",
                                                                                    "en" => "MisaRin Brushes",
                                                                                    "ja" => "MisaRin ブラシ",
                                                                                    "ko" => "MisaRin 브러시"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                } else if p.brush_format == "mixed" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "混合笔刷",
                                                                                    "zh-Hant" => "混合筆刷",
                                                                                    "en" => "Mixed Brushes",
                                                                                    "ja" => "混合ブラシ",
                                                                                    "ko" => "혼합 브러시"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                } else if p.brush_format != "" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "KPP 笔刷包",
                                                                                    "zh-Hant" => "KPP 筆刷包",
                                                                                    "en" => "KPP Brushes",
                                                                                    "ja" => "KPP ブラシ",
                                                                                    "ko" => "KPP 브러시"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                } else if p.kind != "" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "笔刷包",
                                                                                    "zh-Hant" => "筆刷包",
                                                                                    "en" => "Brush Pack",
                                                                                    "ja" => "ブラシパック",
                                                                                    "ko" => "브러시 팩"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                }
                                                                if p.brush_count > 0 {
                                                                    Stack(variant: sharp_tag) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "{n} 支",
                                                                                    "zh-Hant" => "{n} 支",
                                                                                    "en" => "{n} brushes",
                                                                                    "ja" => "{n} 本",
                                                                                    "ko" => "{n}개";
                                                                                    n: p.brush_count
                                                                                },
                                                                                style: caption2,
                                                                                emphasis: secondary,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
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
                                                            style: caption2,
                                                            emphasis: secondary,
                                                            lines: 1,
                                                        )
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
                                                        Tooltip(
                                                            content: tr! {
                                                                "zh-Hans" => "了解详情",
                                                                "zh-Hant" => "了解詳情",
                                                                "en" => "Details",
                                                                "ja" => "詳細",
                                                                "ko" => "자세히"
                                                            },
                                                        ) {
                                                            IconButton(
                                                                id: pm_installed_detail,
                                                                icon: "assets/icons/info.svg",
                                                                font_size: 14,
                                                                height: 26,
                                                                prominence: plain,
                                                                variant: sharp_tool,
                                                                label: tr! {
                                                                    "zh-Hans" => "了解详情",
                                                                    "zh-Hant" => "了解詳情",
                                                                    "en" => "Details",
                                                                    "ja" => "詳細",
                                                                    "ko" => "자세히"
                                                                },
                                                            ) => app.open_plugin_detail(p.id)
                                                        }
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
                    } else if draft.plugin_manager_tab == PluginManagerTab::Store {
                        Row(gap: 6, align: center) {
                            if draft.plugin_store_filter == "all" {
                                Button(
                                    id: pm_filter_all_on,
                                    label: tr! {
                                        "zh-Hans" => "全部",
                                        "zh-Hant" => "全部",
                                        "en" => "All",
                                        "ja" => "すべて",
                                        "ko" => "전체"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("all")
                            } else {
                                Button(
                                    id: pm_filter_all_off,
                                    label: tr! {
                                        "zh-Hans" => "全部",
                                        "zh-Hant" => "全部",
                                        "en" => "All",
                                        "ja" => "すべて",
                                        "ko" => "전체"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("all")
                            }
                            if draft.plugin_store_filter == "plugin" {
                                Button(
                                    id: pm_filter_plugin_on,
                                    label: tr! {
                                        "zh-Hans" => "脚本插件",
                                        "zh-Hant" => "指令碼外掛",
                                        "en" => "Script Plugins",
                                        "ja" => "スクリプトプラグイン",
                                        "ko" => "스크립트 플러그인"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("plugin")
                            } else {
                                Button(
                                    id: pm_filter_plugin_off,
                                    label: tr! {
                                        "zh-Hans" => "脚本插件",
                                        "zh-Hant" => "指令碼外掛",
                                        "en" => "Script Plugins",
                                        "ja" => "スクリプトプラグイン",
                                        "ko" => "스크립트 플러그인"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("plugin")
                            }
                            if draft.plugin_store_filter == "brush" {
                                Button(
                                    id: pm_filter_brush_on,
                                    label: tr! {
                                        "zh-Hans" => "笔刷包",
                                        "zh-Hant" => "筆刷包",
                                        "en" => "Brush Packs",
                                        "ja" => "ブラシパック",
                                        "ko" => "브러시 팩"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("brush")
                            } else {
                                Button(
                                    id: pm_filter_brush_off,
                                    label: tr! {
                                        "zh-Hans" => "笔刷包",
                                        "zh-Hant" => "筆刷包",
                                        "en" => "Brush Packs",
                                        "ja" => "ブラシパック",
                                        "ko" => "브러시 팩"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("brush")
                            }
                            if draft.plugin_store_filter == "palette" {
                                Button(
                                    id: pm_filter_palette_on,
                                    label: tr! {
                                        "zh-Hans" => "调色板",
                                        "zh-Hant" => "調色板",
                                        "en" => "Palettes",
                                        "ja" => "パレット",
                                        "ko" => "팔레트"
                                    },
                                    height: 24,
                                    variant: sharp_primary,
                                ) => draft.plugin_store_filter.set("palette")
                            } else {
                                Button(
                                    id: pm_filter_palette_off,
                                    label: tr! {
                                        "zh-Hans" => "调色板",
                                        "zh-Hant" => "調色板",
                                        "en" => "Palettes",
                                        "ja" => "パレット",
                                        "ko" => "팔레트"
                                    },
                                    height: 24,
                                    variant: sharp_btn,
                                ) => draft.plugin_store_filter.set("palette")
                            }
                            Spacer
                        }

                        if app.plugins.store_error != "" {
                            Stack(variant: plugin_notice_bar) {
                                Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                                    Label(
                                        title: app.plugins.store_error,
                                        icon: "exclamationmark.triangle",
                                        style: caption,
                                        color: status.error,
                                    )
                                    Spacer
                                    Button(
                                        id: pm_store_retry,
                                        label: tr! {
                                            "zh-Hans" => "重试",
                                            "zh-Hant" => "重試",
                                            "en" => "Retry",
                                            "ja" => "再試行",
                                            "ko" => "다시 시도"
                                        },
                                        variant: sharp_micro,
                                    ) => app.refresh_plugin_store()
                                }
                            }
                        }

                        if app.plugins.store_loading && !app.plugins.has_store_items {
                            Spacer
                            Row(align: center) {
                                Spacer
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "正在加载插件目录…",
                                        "zh-Hant" => "正在載入外掛目錄…",
                                        "en" => "Loading plugins…",
                                        "ja" => "読み込み中…",
                                        "ko" => "불러오는 중…"
                                    },
                                    style: subheadline,
                                    emphasis: secondary,
                                )
                                Spacer
                            }
                            Spacer
                        } else if !app.plugins.has_store_items {
                            Spacer
                            Row(align: center) {
                                Spacer
                                Column(gap: 10, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "暂无可用插件",
                                            "zh-Hant" => "尚無可用外掛",
                                            "en" => "No plugins available",
                                            "ja" => "利用可能なプラグインはありません",
                                            "ko" => "사용 가능한 플러그인이 없습니다"
                                        },
                                        style: subheadline,
                                        emphasis: secondary,
                                    )
                                    Button(
                                        id: pm_store_load_btn,
                                        label: tr! {
                                            "zh-Hans" => "刷新商店",
                                            "zh-Hant" => "重新整理商店",
                                            "en" => "Refresh Store",
                                            "ja" => "ストアを更新",
                                            "ko" => "스토어 새로고침"
                                        },
                                        variant: sharp_primary,
                                    ) => app.refresh_plugin_store()
                                }
                                Spacer
                            }
                            Spacer
                        } else {
                            ScrollView {
                                Column(gap: 8) {
                                    ForEach(items: app.plugins.store_items, key: id) |item| {
                                        if draft.plugin_store_filter == "all"
                                            || (draft.plugin_store_filter == "plugin" && (item.kind == "plugin" || item.kind == ""))
                                            || (draft.plugin_store_filter == "palette" && (item.kind == "palette_pack" || item.kind == "palette" || item.category == "palette"))
                                            || (draft.plugin_store_filter == "brush" && item.kind != "plugin" && item.kind != "" && item.kind != "palette_pack" && item.kind != "palette" && item.category != "palette")
                                        {
                                            Stack(variant: plugin_card_row) {
                                                Column(gap: 6, padding: 12) {
                                                    Row(gap: 12, align: top) {
                                                        Image(
                                                            source: item.icon_url,
                                                            width: 44,
                                                            height: 44,
                                                            fit: contain,
                                                            label: item.title,
                                                        )
                                                        Column(gap: 4) {
                                                            Row(gap: 6, align: center) {
                                                                Text(
                                                                    content: item.title,
                                                                    style: subheadline,
                                                                    bold: true,
                                                                    lines: 1,
                                                                )
                                                                if item.kind == "palette_pack" || item.kind == "palette" || item.category == "palette" {
                                                                    Stack(variant: sharp_tag_accent) {
                                                                        Row(padding_x: 5, padding_y: 1, align: center) {
                                                                            Text(
                                                                                content: tr! {
                                                                                    "zh-Hans" => "调色板",
                                                                                    "zh-Hant" => "調色板",
                                                                                    "en" => "Palette",
                                                                                    "ja" => "パレット",
                                                                                    "ko" => "팔레트"
                                                                                },
                                                                                style: caption2,
                                                                                lines: 1,
                                                                            )
                                                                        }
                                                                    }
                                                                    if item.color_count > 0 {
                                                                        Stack(variant: sharp_tag) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "{n} 色",
                                                                                        "zh-Hant" => "{n} 色",
                                                                                        "en" => "{n} colors",
                                                                                        "ja" => "{n} 色",
                                                                                        "ko" => "{n}색";
                                                                                        n: item.color_count
                                                                                    },
                                                                                    style: caption2,
                                                                                    emphasis: secondary,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                } else if item.kind != "plugin" {
                                                                    if item.brush_format == "mrb" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "MisaRin 笔刷",
                                                                                        "zh-Hant" => "MisaRin 筆刷",
                                                                                        "en" => "MisaRin Brushes",
                                                                                        "ja" => "MisaRin ブラシ",
                                                                                        "ko" => "MisaRin 브러시"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    } else if item.brush_format == "mixed" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "混合笔刷",
                                                                                        "zh-Hant" => "混合筆刷",
                                                                                        "en" => "Mixed Brushes",
                                                                                        "ja" => "混合ブラシ",
                                                                                        "ko" => "혼합 브러시"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    } else if item.brush_format != "" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "KPP 笔刷包",
                                                                                        "zh-Hant" => "KPP 筆刷包",
                                                                                        "en" => "KPP Brushes",
                                                                                        "ja" => "KPP ブラシ",
                                                                                        "ko" => "KPP 브러시"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    } else if item.kind != "" {
                                                                        Stack(variant: sharp_tag_accent) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "笔刷包",
                                                                                        "zh-Hant" => "筆刷包",
                                                                                        "en" => "Brush Pack",
                                                                                        "ja" => "ブラシパック",
                                                                                        "ko" => "브러시 팩"
                                                                                    },
                                                                                    style: caption2,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                    if item.brush_count > 0 {
                                                                        Stack(variant: sharp_tag) {
                                                                            Row(padding_x: 5, padding_y: 1, align: center) {
                                                                                Text(
                                                                                    content: tr! {
                                                                                        "zh-Hans" => "{n} 支",
                                                                                        "zh-Hant" => "{n} 支",
                                                                                        "en" => "{n} brushes",
                                                                                        "ja" => "{n} 本",
                                                                                        "ko" => "{n}개";
                                                                                        n: item.brush_count
                                                                                    },
                                                                                    style: caption2,
                                                                                    emphasis: secondary,
                                                                                    lines: 1,
                                                                                )
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                            Text(
                                                                content: tr! {
                                                                    "zh-Hans" => "v{ver} · {author} · {size}",
                                                                    "zh-Hant" => "v{ver} · {author} · {size}",
                                                                    "en" => "v{ver} · {author} · {size}",
                                                                    "ja" => "v{ver} · {author} · {size}",
                                                                    "ko" => "v{ver} · {author} · {size}";
                                                                    ver: item.version,
                                                                    author: item.author,
                                                                    size: item.size_label
                                                                },
                                                                style: caption2,
                                                                emphasis: secondary,
                                                                lines: 1,
                                                            )
                                                            if item.description != "" {
                                                                Text(
                                                                    content: item.description,
                                                                    style: caption,
                                                                    emphasis: secondary,
                                                                    lines: 2,
                                                                )
                                                            }
                                                            if item.error_message != "" {
                                                                Label(
                                                                    title: item.error_message,
                                                                    icon: "exclamationmark.triangle",
                                                                    style: caption2,
                                                                    color: status.error,
                                                                )
                                                            }
                                                        }
                                                        Spacer
                                                        Row(gap: 6, align: center) {
                                                            Tooltip(
                                                                content: tr! {
                                                                    "zh-Hans" => "了解详情",
                                                                    "zh-Hant" => "了解詳情",
                                                                    "en" => "Details",
                                                                    "ja" => "詳細",
                                                                    "ko" => "자세히"
                                                                },
                                                            ) {
                                                                IconButton(
                                                                    id: pm_store_detail,
                                                                    icon: "assets/icons/info.svg",
                                                                    font_size: 14,
                                                                    height: 26,
                                                                    prominence: plain,
                                                                    variant: sharp_tool,
                                                                    label: tr! {
                                                                        "zh-Hans" => "了解详情",
                                                                        "zh-Hant" => "了解詳情",
                                                                        "en" => "Details",
                                                                        "ja" => "詳細",
                                                                        "ko" => "자세히"
                                                                    },
                                                                ) => app.open_plugin_detail(item.id)
                                                            }
                                                            if item.installing {
                                                                Button(
                                                                    id: pm_store_installing,
                                                                    label: tr! {
                                                                        "zh-Hans" => "安装中…",
                                                                        "zh-Hant" => "安裝中…",
                                                                        "en" => "Installing…",
                                                                        "ja" => "インストール中…",
                                                                        "ko" => "설치 중…"
                                                                    },
                                                                    enabled: false,
                                                                    variant: sharp_btn,
                                                                ) => app.refresh_plugin_store()
                                                            } else if item.update_available {
                                                                Button(
                                                                    id: pm_store_update,
                                                                    label: tr! {
                                                                        "zh-Hans" => "更新",
                                                                        "zh-Hant" => "更新",
                                                                        "en" => "Update",
                                                                        "ja" => "更新",
                                                                        "ko" => "업데이트"
                                                                    },
                                                                    variant: sharp_primary,
                                                                ) => app.install_store_plugin(item.id)
                                                            } else if item.installed {
                                                                Stack(variant: sharp_tag_success) {
                                                                    Row(padding_x: 7, padding_y: 3, align: center) {
                                                                        Text(
                                                                            content: tr! {
                                                                                "zh-Hans" => "已安装",
                                                                                "zh-Hant" => "已安裝",
                                                                                "en" => "Installed",
                                                                                "ja" => "導入済み",
                                                                                "ko" => "설치됨"
                                                                            },
                                                                            style: caption2,
                                                                            color: status.success,
                                                                            lines: 1,
                                                                        )
                                                                    }
                                                                }
                                                            } else {
                                                                Button(
                                                                    id: pm_store_install,
                                                                    label: tr! {
                                                                        "zh-Hans" => "安装",
                                                                        "zh-Hant" => "安裝",
                                                                        "en" => "Install",
                                                                        "ja" => "インストール",
                                                                        "ko" => "설치"
                                                                    },
                                                                    variant: sharp_primary,
                                                                ) => app.install_store_plugin(item.id)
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
                    } else {
                        ScrollView {
                            Column(gap: 10) {
                                Row(gap: 6, align: center) {
                                    if draft.plugin_upload_kind == "palette" {
                                        Button(
                                            id: pm_up_kind_brush_off,
                                            label: tr! {
                                                "zh-Hans" => "笔刷包",
                                                "zh-Hant" => "筆刷包",
                                                "en" => "Brush Pack",
                                                "ja" => "ブラシパック",
                                                "ko" => "브러시 팩"
                                            },
                                            height: 26,
                                            variant: sharp_btn,
                                        ) => draft.plugin_upload_kind.set("brush")
                                        Button(
                                            id: pm_up_kind_palette_on,
                                            label: tr! {
                                                "zh-Hans" => "调色板",
                                                "zh-Hant" => "調色板",
                                                "en" => "Palette",
                                                "ja" => "パレット",
                                                "ko" => "팔레트"
                                            },
                                            height: 26,
                                            variant: sharp_primary,
                                        ) => draft.plugin_upload_kind.set("palette")
                                    } else {
                                        Button(
                                            id: pm_up_kind_brush_on,
                                            label: tr! {
                                                "zh-Hans" => "笔刷包",
                                                "zh-Hant" => "筆刷包",
                                                "en" => "Brush Pack",
                                                "ja" => "ブラシパック",
                                                "ko" => "브러시 팩"
                                            },
                                            height: 26,
                                            variant: sharp_primary,
                                        ) => draft.plugin_upload_kind.set("brush")
                                        Button(
                                            id: pm_up_kind_palette_off,
                                            label: tr! {
                                                "zh-Hans" => "调色板",
                                                "zh-Hant" => "調色板",
                                                "en" => "Palette",
                                                "ja" => "パレット",
                                                "ko" => "팔레트"
                                            },
                                            height: 26,
                                            variant: sharp_btn,
                                        ) => draft.plugin_upload_kind.set("palette")
                                    }
                                    Spacer
                                }

                                if draft.plugin_upload_kind == "palette" {
                                    Row(gap: 6, align: center) {
                                        if draft.palette_upload_use_active {
                                            Button(
                                                id: pm_up_pal_act_on,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前激活调色板",
                                                    "zh-Hant" => "使用目前啟用調色板",
                                                    "en" => "Active Palette",
                                                    "ja" => "現在のパレット",
                                                    "ko" => "현재 활성 팔레트"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.palette_upload_use_active.set(true)
                                            Button(
                                                id: pm_up_pal_file_off,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地色板文件",
                                                    "zh-Hant" => "選擇本機色板檔案",
                                                    "en" => "Local Palette File",
                                                    "ja" => "ローカルパレット",
                                                    "ko" => "로컬 팔레트 파일"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.palette_upload_use_active.set(false)
                                        } else {
                                            Button(
                                                id: pm_up_pal_act_off,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前激活调色板",
                                                    "zh-Hant" => "使用目前啟用調色板",
                                                    "en" => "Active Palette",
                                                    "ja" => "現在のパレット",
                                                    "ko" => "현재 활성 팔레트"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.palette_upload_use_active.set(true)
                                            Button(
                                                id: pm_up_pal_file_on,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地色板文件",
                                                    "zh-Hant" => "選擇本機色板檔案",
                                                    "en" => "Local Palette File",
                                                    "ja" => "ローカルパレット",
                                                    "ko" => "로컬 팔레트 파일"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.palette_upload_use_active.set(false)
                                        }
                                        Spacer
                                        if draft.palette_upload_use_active && app.color.active_palette_name != "" {
                                            Stack(variant: sharp_tag) {
                                                Row(padding_x: 6, padding_y: 2, align: center) {
                                                    Text(
                                                        content: app.color.active_palette_name,
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                    }

                                    if !draft.palette_upload_use_active {
                                        Row(gap: 8, align: center) {
                                            Button(
                                                id: pm_up_pick_pal_file,
                                                label: tr! {
                                                    "zh-Hans" => "选择色板文件…",
                                                    "zh-Hant" => "選擇色板檔案…",
                                                    "en" => "Choose File…",
                                                    "ja" => "ファイルを選択…",
                                                    "ko" => "파일 선택…"
                                                },
                                                pick: draft.palette_upload_source_file,
                                                files: ".json .gpl .ase .aseprite",
                                                variant: sharp_btn,
                                            ) => draft.palette_upload_source_pick_trigger.add(1)
                                            if draft.palette_upload_source_path != "" {
                                                Text(
                                                    content: draft.palette_upload_source_path,
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            } else {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => ".json / .gpl / .ase",
                                                        "zh-Hant" => ".json / .gpl / .ase",
                                                        "en" => ".json / .gpl / .ase",
                                                        "ja" => ".json / .gpl / .ase",
                                                        "ko" => ".json / .gpl / .ase"
                                                    },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            }
                                            Spacer
                                        }
                                    }
                                } else {
                                    Row(gap: 6, align: center) {
                                        if draft.brush_upload_use_selected {
                                            Button(
                                                id: pm_up_src_sel_on,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前选中笔刷 (.mrb)",
                                                    "zh-Hant" => "使用目前選取筆刷 (.mrb)",
                                                    "en" => "Selected Brush (.mrb)",
                                                    "ja" => "選択中のブラシ (.mrb)",
                                                    "ko" => "선택한 브러시 (.mrb)"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.brush_upload_use_selected.set(true)
                                            Button(
                                                id: pm_up_src_file_off,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地笔刷文件",
                                                    "zh-Hant" => "選擇本機筆刷檔案",
                                                    "en" => "Local Brush File",
                                                    "ja" => "ローカルブラシファイル",
                                                    "ko" => "로컬 브러시 파일"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.brush_upload_use_selected.set(false)
                                        } else {
                                            Button(
                                                id: pm_up_src_sel_off,
                                                label: tr! {
                                                    "zh-Hans" => "使用当前选中笔刷 (.mrb)",
                                                    "zh-Hant" => "使用目前選取筆刷 (.mrb)",
                                                    "en" => "Selected Brush (.mrb)",
                                                    "ja" => "選択中のブラシ (.mrb)",
                                                    "ko" => "선택한 브러시 (.mrb)"
                                                },
                                                height: 26,
                                                variant: sharp_btn,
                                            ) => draft.brush_upload_use_selected.set(true)
                                            Button(
                                                id: pm_up_src_file_on,
                                                label: tr! {
                                                    "zh-Hans" => "选择本地笔刷文件",
                                                    "zh-Hant" => "選擇本機筆刷檔案",
                                                    "en" => "Local Brush File",
                                                    "ja" => "ローカルブラシファイル",
                                                    "ko" => "로컬 브러시 파일"
                                                },
                                                height: 26,
                                                variant: sharp_primary,
                                            ) => draft.brush_upload_use_selected.set(false)
                                        }
                                        Spacer
                                        if draft.brush_upload_use_selected && app.selected_brush_name != "" {
                                            Stack(variant: sharp_tag) {
                                                Row(padding_x: 6, padding_y: 2, align: center) {
                                                    Text(
                                                        content: app.selected_brush_name,
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                    }

                                    if !draft.brush_upload_use_selected {
                                        Row(gap: 8, align: center) {
                                            Button(
                                                id: pm_up_pick_file,
                                                label: tr! {
                                                    "zh-Hans" => "选择笔刷文件…",
                                                    "zh-Hant" => "選擇筆刷檔案…",
                                                    "en" => "Choose File…",
                                                    "ja" => "ファイルを選択…",
                                                    "ko" => "파일 선택…"
                                                },
                                                pick: draft.brush_upload_source_file,
                                                files: ".mrb .kpp .bundle .myb",
                                                variant: sharp_btn,
                                            ) => draft.brush_upload_source_pick_trigger.add(1)
                                            if draft.brush_upload_source_path != "" {
                                                Text(
                                                    content: draft.brush_upload_source_path,
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            } else {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => ".mrb / .kpp / .bundle / .myb",
                                                        "zh-Hant" => ".mrb / .kpp / .bundle / .myb",
                                                        "en" => ".mrb / .kpp / .bundle / .myb",
                                                        "ja" => ".mrb / .kpp / .bundle / .myb",
                                                        "ko" => ".mrb / .kpp / .bundle / .myb"
                                                    },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                            }
                                            Spacer
                                        }
                                    }
                                }

                                Row(gap: 8, align: center) {
                                    TextInput(
                                        id: pm_up_id,
                                        label: tr! {
                                            "zh-Hans" => "ID",
                                            "zh-Hant" => "ID",
                                            "en" => "ID",
                                            "ja" => "ID",
                                            "ko" => "ID"
                                        },
                                        value: draft.brush_upload_id,
                                        prompt: tr! {
                                            "zh-Hans" => "my-brush-pack",
                                            "zh-Hant" => "my-brush-pack",
                                            "en" => "my-brush-pack",
                                            "ja" => "my-brush-pack",
                                            "ko" => "my-brush-pack"
                                        },
                                    )
                                    TextInput(
                                        id: pm_up_name,
                                        label: tr! {
                                            "zh-Hans" => "名称",
                                            "zh-Hant" => "名稱",
                                            "en" => "Name",
                                            "ja" => "名前",
                                            "ko" => "이름"
                                        },
                                        value: draft.brush_upload_name,
                                        prompt: tr! {
                                            "zh-Hans" => "笔刷包名称",
                                            "zh-Hant" => "筆刷包名稱",
                                            "en" => "Brush pack name",
                                            "ja" => "ブラシパック名",
                                            "ko" => "브러시 팩 이름"
                                        },
                                    )
                                }

                                Row(gap: 8, align: center) {
                                    TextInput(
                                        id: pm_up_author,
                                        label: tr! {
                                            "zh-Hans" => "作者",
                                            "zh-Hant" => "作者",
                                            "en" => "Author",
                                            "ja" => "作者",
                                            "ko" => "작성자"
                                        },
                                        value: draft.brush_upload_author,
                                    )
                                    TextInput(
                                        id: pm_up_version,
                                        label: tr! {
                                            "zh-Hans" => "版本",
                                            "zh-Hant" => "版本",
                                            "en" => "Version",
                                            "ja" => "バージョン",
                                            "ko" => "버전"
                                        },
                                        value: draft.brush_upload_version,
                                        prompt: tr! {
                                            "zh-Hans" => "1.0.0",
                                            "zh-Hant" => "1.0.0",
                                            "en" => "1.0.0",
                                            "ja" => "1.0.0",
                                            "ko" => "1.0.0"
                                        },
                                    )
                                }

                                TextInput(
                                    id: pm_up_desc,
                                    label: tr! {
                                        "zh-Hans" => "简介",
                                        "zh-Hant" => "簡介",
                                        "en" => "Description",
                                        "ja" => "説明",
                                        "ko" => "설명"
                                    },
                                    value: draft.brush_upload_description,
                                )

                                TextInput(
                                    id: pm_up_target,
                                    label: tr! {
                                        "zh-Hans" => "目标仓库或上传地址",
                                        "zh-Hant" => "目標倉庫或上傳位址",
                                        "en" => "Repository Path or Upload URL",
                                        "ja" => "リポジトリパスまたは送信先 URL",
                                        "ko" => "저장소 경로 또는 업로드 URL"
                                    },
                                    value: draft.brush_upload_target_dir,
                                    prompt: tr! {
                                        "zh-Hans" => "本地 misarin2_plugin 路径 / 上传 URL（留空导出 .msr）",
                                        "zh-Hant" => "本機 misarin2_plugin 路徑 / 上傳 URL（留空匯出 .msr）",
                                        "en" => "Local misarin2_plugin path or upload URL (empty exports .msr)",
                                        "ja" => "misarin2_plugin パスまたは URL（空欄で .msr 書出）",
                                        "ko" => "로컬 misarin2_plugin 경로 또는 URL (비우면 .msr 내보내기)"
                                    },
                                )

                                Row(gap: 8, align: center) {
                                    Spacer
                                    if app.plugins.brush_upload_busy {
                                        Button(
                                            id: pm_up_submit_busy,
                                            label: tr! {
                                                "zh-Hans" => "处理中…",
                                                "zh-Hant" => "處理中…",
                                                "en" => "Uploading…",
                                                "ja" => "処理中…",
                                                "ko" => "처리 중…"
                                            },
                                            enabled: false,
                                            variant: sharp_primary,
                                        ) => app.refresh_plugins()
                                    } else if draft.plugin_upload_kind == "palette" {
                                        Button(
                                            id: pm_up_submit_pal,
                                            label: tr! {
                                                "zh-Hans" => "打包并上传",
                                                "zh-Hant" => "打包並上傳",
                                                "en" => "Package & Upload",
                                                "ja" => "パッケージして投稿",
                                                "ko" => "패키지 및 업로드"
                                            },
                                            variant: sharp_primary,
                                        ) => app.upload_palette_to_plugin_repo(
                                            draft.brush_upload_id,
                                            draft.brush_upload_name,
                                            draft.brush_upload_author,
                                            draft.brush_upload_version,
                                            draft.brush_upload_description,
                                            draft.palette_upload_source_path,
                                            draft.palette_upload_use_active,
                                            draft.brush_upload_target_dir,
                                        )
                                    } else {
                                        Button(
                                            id: pm_up_submit,
                                            label: tr! {
                                                "zh-Hans" => "打包并上传",
                                                "zh-Hant" => "打包並上傳",
                                                "en" => "Package & Upload",
                                                "ja" => "パッケージして投稿",
                                                "ko" => "패키지 및 업로드"
                                            },
                                            variant: sharp_primary,
                                        ) => app.upload_brush_to_plugin_repo(
                                            draft.brush_upload_id,
                                            draft.brush_upload_name,
                                            draft.brush_upload_author,
                                            draft.brush_upload_version,
                                            draft.brush_upload_description,
                                            draft.brush_upload_source_path,
                                            draft.brush_upload_use_selected,
                                            draft.brush_upload_target_dir,
                                        )
                                    }
                                }

                                if app.plugins.brush_upload_error != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                                            Label(
                                                title: app.plugins.brush_upload_error,
                                                icon: "exclamationmark.triangle",
                                                style: caption,
                                                color: status.error,
                                            )
                                            Spacer
                                        }
                                    }
                                }

                                if app.plugins.brush_upload_status != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Column(gap: 4, padding_x: 10, padding_y: 6) {
                                            Text(
                                                content: app.plugins.brush_upload_status,
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 2,
                                            )
                                            if app.plugins.brush_upload_output_path != "" {
                                                Text(
                                                    content: app.plugins.brush_upload_output_path,
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 2,
                                                )
                                            }
                                        }
                                    }
                                } else if app.plugins.brush_upload_output_path != "" {
                                    Stack(variant: plugin_notice_bar) {
                                        Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                                            Text(
                                                content: app.plugins.brush_upload_output_path,
                                                style: code,
                                                emphasis: secondary,
                                                lines: 2,
                                            )
                                            Spacer
                                        }
                                    }
                                }
                            }
                        }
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
