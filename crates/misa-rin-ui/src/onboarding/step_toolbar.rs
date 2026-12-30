//! Onboarding Step 3: Left Toolbar visibility checklist + live miniature workspace preview.

use super::{onboarding_mini_workspace, onboarding_mini_workspace_props};
use crate::tool_bar::{
    tool_glyph_icon_16, tool_glyph_icon_16_props, tool_name_text, tool_name_text_props,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, ToolbarToolItem};

#[component]
pub fn onboarding_toolbar_preset_badge(preset: String) -> impl View {
    ui! {
        if preset == "minimal" {
            Text(
                content: tr! {
                    "zh-Hans" => "精简方案",
                    "zh-Hant" => "精簡方案",
                    "en" => "Minimal",
                    "ja" => "ミニマル",
                    "ko" => "간소화"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else if preset == "standard" {
            Text(
                content: tr! {
                    "zh-Hans" => "常规方案",
                    "zh-Hant" => "常規方案",
                    "en" => "Standard",
                    "ja" => "標準",
                    "ko" => "표준"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else if preset == "all" {
            Text(
                content: tr! {
                    "zh-Hans" => "全部工具",
                    "zh-Hant" => "全部工具",
                    "en" => "All Tools",
                    "ja" => "すべて表示",
                    "ko" => "전체 표시"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        } else {
            Text(
                content: tr! {
                    "zh-Hans" => "自定义",
                    "zh-Hant" => "自訂",
                    "en" => "Custom",
                    "ja" => "カスタム",
                    "ko" => "사용자 지정"
                },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
        }
    }
}

#[component]
pub fn onboarding_toolbar_tool_card(app: misarin::Client, item: ToolbarToolItem) -> impl View {
    ui! {
        if item.visible {
            Stack(variant: pref_seg_frame, width: 214, height: 34) {
                Row(gap: 0, width: 212, height: 32, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 32) {}
                    Button(
                        id: onb_tb_tool_on,
                        label: item.id,
                        width: fill,
                        height: 32,
                        enabled: item.can_hide,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 8, padding_x: 8, padding_y: 0, width: 210, height: 32, align: center) {
                            tool_glyph_icon_16(tool: item.tool, muted: false)
                            tool_name_text(tool: item.tool, muted: false)
                            Spacer
                            Label(
                                title: tr! {
                                    "zh-Hans" => "已显示",
                                    "zh-Hant" => "已顯示",
                                    "en" => "Shown",
                                    "ja" => "表示",
                                    "ko" => "표시"
                                },
                                icon: "checkmark",
                                font_size: 11,
                                color: accent,
                                display: icon,
                            )
                        }
                    } => app.set_toolbar_tool_visible(item.id, false)
                }
            }
        } else {
            Stack(variant: pref_table_frame, width: 214, height: 34) {
                Button(
                    id: onb_tb_tool_off,
                    label: item.id,
                    width: fill,
                    height: 32,
                    variant: pref_nav_btn_idle,
                ) {
                    Row(gap: 8, padding_x: 10, padding_y: 0, width: 212, height: 32, align: center) {
                        tool_glyph_icon_16(tool: item.tool, muted: true)
                        tool_name_text(tool: item.tool, muted: true)
                        Spacer
                    }
                } => app.set_toolbar_tool_visible(item.id, true)
            }
        }
    }
}

/// Step 3: Choose which tools appear in the left toolbar (reordering lives in Preferences > Toolbar).
#[component]
pub fn onboarding_step_toolbar(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Preset Bar + 2-Column Tool Checklist
            Column(gap: 0, padding_x: 28, padding_y: 22, width: 495, height: 559, align: leading) {
                Row(gap: 10, width: 439, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "左侧工具栏",
                            "zh-Hant" => "左側工具列",
                            "en" => "Left Toolbar",
                            "ja" => "左ツールバー",
                            "ko" => "왼쪽 도구 모음"
                        },
                        style: title3,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Text(
                        content: tr! {
                            "zh-Hans" => "{v} / {t}",
                            "zh-Hant" => "{v} / {t}",
                            "en" => "{v} / {t}",
                            "ja" => "{v} / {t}",
                            "ko" => "{v} / {t}";
                            v: app.toolbar.visible_count,
                            t: app.toolbar.total_count
                        },
                        style: code,
                        emphasis: secondary,
                        lines: 1,
                    )
                }

                Stack(height: 14) {}

                // 3-segment preset bar (Minimal | Standard | All)
                Stack(variant: pref_seg_frame, width: 439, height: 34) {
                    Row(gap: 0, width: 437, height: 32, align: center) {
                        if app.toolbar.active_preset == "minimal" {
                            Button(
                                id: onb_tb_preset_minimal_on,
                                label: tr! { "zh-Hans" => "精简", "zh-Hant" => "精簡", "en" => "Minimal", "ja" => "ミニマル", "ko" => "간소화" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_active,
                            ) => app.apply_toolbar_preset("minimal")
                        } else {
                            Button(
                                id: onb_tb_preset_minimal_off,
                                label: tr! { "zh-Hans" => "精简", "zh-Hant" => "精簡", "en" => "Minimal", "ja" => "ミニマル", "ko" => "간소화" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_idle,
                            ) => app.apply_toolbar_preset("minimal")
                        }

                        Stack(variant: pref_rule_line, width: 1, height: 32) {}

                        if app.toolbar.active_preset == "standard" {
                            Button(
                                id: onb_tb_preset_standard_on,
                                label: tr! { "zh-Hans" => "常规", "zh-Hant" => "常規", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_active,
                            ) => app.apply_toolbar_preset("standard")
                        } else {
                            Button(
                                id: onb_tb_preset_standard_off,
                                label: tr! { "zh-Hans" => "常规", "zh-Hant" => "常規", "en" => "Standard", "ja" => "標準", "ko" => "표준" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_idle,
                            ) => app.apply_toolbar_preset("standard")
                        }

                        Stack(variant: pref_rule_line, width: 1, height: 32) {}

                        if app.toolbar.active_preset == "all" {
                            Button(
                                id: onb_tb_preset_all_on,
                                label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_active,
                            ) => app.apply_toolbar_preset("all")
                        } else {
                            Button(
                                id: onb_tb_preset_all_off,
                                label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                width: fill,
                                height: 32,
                                variant: pref_seg_idle,
                            ) => app.apply_toolbar_preset("all")
                        }
                    }
                }

                Stack(height: 12) {}

                Stack(height: 436) {
                    ScrollView(indicators: hidden) {
                        Flow(gap: 6) {
                            ForEach(items: app.toolbar.items, key: id) |item| {
                                onboarding_toolbar_tool_card(app: app, item: item)
                            }
                        }
                    }
                }
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Live Miniature Preview + Active Toolbar Summary
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 14, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer
                    onboarding_mini_workspace(app: app)

                    Stack(variant: pref_table_frame, width: 420, height: 42) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 418, height: 40, align: center) {
                            onboarding_toolbar_preset_badge(preset: app.toolbar.active_preset)
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "已显示 {v} / {t} 个工具",
                                    "zh-Hant" => "已顯示 {v} / {t} 個工具",
                                    "en" => "{v} / {t} tools visible",
                                    "ja" => "{v} / {t} ツール表示",
                                    "ko" => "{v} / {t}개 도구 표시";
                                    v: app.toolbar.visible_count,
                                    t: app.toolbar.total_count
                                },
                                style: caption,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                    Spacer
                }
            }
        }
    }
}
