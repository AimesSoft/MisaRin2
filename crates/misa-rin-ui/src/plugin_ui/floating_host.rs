//! Multi-instance borderless 3D floating utility window body and card header action button.

use super::{viewport_3d_host, viewport_3d_host_props};
use crate::AppWindows;
use crate::state::Floating3dWindowDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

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
