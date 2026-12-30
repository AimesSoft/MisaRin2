//! Onboarding Step 0 (Welcome) and Step 1 (Workspace & Shortcuts) with layout glyphs.

use super::{
    onboarding_feature_count_text, onboarding_feature_count_text_props, onboarding_layout_name,
    onboarding_layout_name_props, onboarding_mini_workspace, onboarding_mini_workspace_props,
    onboarding_shortcut_name, onboarding_shortcut_name_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, ShortcutPreset, WorkspaceLayout};

// =============================================================================
// Step 0: Welcome (Left 432px Darkroom Coordinate Stage + Right 527px Overview)
// =============================================================================

#[component]
pub fn onboarding_step_welcome(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 432×559 architectural darkroom coordinate grid stage
            Stack(variant: pref_sidebar_bg, width: 432, height: 559, align: center) {
                Canvas(width: 432, height: 559) {
                    Shape(kind: rect, fill: surface.canvas)

                    // Subtle coordinate grid verticals (36px pitch)
                    Shape(kind: rect, x: 36, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 72, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 108, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.22)
                    Shape(kind: rect, x: 144, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 180, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 216, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.24)
                    Shape(kind: rect, x: 252, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 288, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 324, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.22)
                    Shape(kind: rect, x: 360, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 396, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.16)

                    // Subtle coordinate grid horizontals (36px pitch)
                    Shape(kind: rect, x: 14, y: 50, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 86, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 122, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 158, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 194, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 230, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 279, width: 418, height: 1, fill: control.border, opacity: 0.24)
                    Shape(kind: rect, x: 14, y: 315, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 351, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 387, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 423, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 459, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 495, width: 418, height: 1, fill: control.border, opacity: 0.16)
                    Shape(kind: rect, x: 14, y: 531, width: 418, height: 1, fill: control.border, opacity: 0.16)

                    // Top edge precision ruler (14px)
                    Shape(kind: rect, x: 0, y: 0, width: 432, height: 14, fill: surface.panel, opacity: 0.65)
                    Shape(kind: rect, x: 0, y: 13, width: 432, height: 1, fill: control.border, opacity: 0.55)
                    Shape(kind: rect, x: 36, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 72, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 108, y: 4, width: 1, height: 9, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 144, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 180, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 216, y: 3, width: 1, height: 10, fill: accent, opacity: 0.85)
                    Shape(kind: rect, x: 252, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 288, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 324, y: 4, width: 1, height: 9, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 360, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 396, y: 6, width: 1, height: 7, fill: control.border, opacity: 0.75)
                    // Top minor ticks
                    Shape(kind: rect, x: 54, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 90, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 126, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 162, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 198, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 234, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 270, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 306, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 342, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)
                    Shape(kind: rect, x: 378, y: 9, width: 1, height: 4, fill: control.border, opacity: 0.45)

                    // Left edge precision ruler (14px)
                    Shape(kind: rect, x: 0, y: 14, width: 14, height: 545, fill: surface.panel, opacity: 0.65)
                    Shape(kind: rect, x: 13, y: 14, width: 1, height: 545, fill: control.border, opacity: 0.55)
                    Shape(kind: rect, x: 6, y: 50, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 86, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 122, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 4, y: 158, width: 9, height: 1, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 6, y: 194, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 230, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 3, y: 279, width: 10, height: 1, fill: accent, opacity: 0.85)
                    Shape(kind: rect, x: 6, y: 315, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 351, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 4, y: 387, width: 9, height: 1, fill: text.secondary, opacity: 0.80)
                    Shape(kind: rect, x: 6, y: 423, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 459, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 495, width: 7, height: 1, fill: control.border, opacity: 0.75)
                    Shape(kind: rect, x: 6, y: 531, width: 7, height: 1, fill: control.border, opacity: 0.75)

                    // Center 216×216 registration frame (x=108, y=171)
                    Shape(kind: rect, x: 108, y: 171, width: 216, height: 216, fill: surface.canvas, stroke: control.border, stroke_width: 1, opacity: 0.88)

                    // 4 outer corner L-bracket registration marks (7px outside frame)
                    // Top-left
                    Shape(kind: rect, x: 101, y: 164, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 101, y: 164, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                    // Top-right
                    Shape(kind: rect, x: 321, y: 164, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 330, y: 164, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                    // Bottom-left
                    Shape(kind: rect, x: 101, y: 393, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 101, y: 384, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                    // Bottom-right
                    Shape(kind: rect, x: 321, y: 393, width: 10, height: 1, fill: text.secondary, opacity: 0.85)
                    Shape(kind: rect, x: 330, y: 384, width: 1, height: 10, fill: text.secondary, opacity: 0.85)
                }

                // Official three-diagonal-stripe brand mark centered inside registration frame
                Svg(
                    source: "assets/icons/brand_mark_onboarding.svg",
                    width: 132,
                    height: 132,
                    label: tr! {
                        "zh-Hans" => "MisaRin2",
                        "zh-Hant" => "MisaRin2",
                        "en" => "MisaRin2",
                        "ja" => "MisaRin2",
                        "ko" => "MisaRin2"
                    },
                )
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 527×559 welcome summary & direct step jumpers
            Column(gap: 0, padding_x: 48, padding_y: 44, width: 527, height: 559, align: leading) {
                Spacer

                Text(
                    content: tr! {
                        "zh-Hans" => "MisaRin2",
                        "zh-Hant" => "MisaRin2",
                        "en" => "MisaRin2",
                        "ja" => "MisaRin2",
                        "ko" => "MisaRin2"
                    },
                    style: large_title,
                    bold: true,
                    lines: 1,
                )

                Stack(height: 10) {}

                Text(
                    content: tr! {
                        "zh-Hans" => "按你的绘图习惯完成工作区、快捷键与默认笔触装配。",
                        "zh-Hant" => "依你的繪圖習慣完成工作區、快捷鍵與預設筆觸裝配。",
                        "en" => "Configure your workspace, shortcut scheme, and default brush feel.",
                        "ja" => "作画スタイルに合わせてワークスペース・ショートカット・既定のブラシを設定します。",
                        "ko" => "작업 습관에 맞춰 작업 영역, 단축키, 기본 브러시 감각을 구성합니다."
                    },
                    style: body,
                    emphasis: secondary,
                    lines: 2,
                )

                Stack(height: 30) {}
                Divider

                // Row 1: Workspace Layout -> Jump to Step 1
                Button(
                    id: onb_ov_layout,
                    label: tr! {
                        "zh-Hans" => "工作区布局",
                        "zh-Hant" => "工作區版面",
                        "en" => "Workspace Layout",
                        "ja" => "ワークスペース",
                        "ko" => "작업 영역"
                    },
                    width: fill,
                    height: 50,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 50, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "工作区布局",
                                "zh-Hant" => "工作區版面",
                                "en" => "Workspace Layout",
                                "ja" => "ワークスペース",
                                "ko" => "작업 영역"
                            },
                            icon: "assets/icons/sidebar_right.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "工作区布局",
                                "zh-Hant" => "工作區版面",
                                "en" => "Workspace Layout",
                                "ja" => "ワークスペース",
                                "ko" => "작업 영역"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        onboarding_layout_name(app: app, secondary_emphasis: true)
                    }
                } => draft.onboarding_step.set(1)
                Divider

                // Row 2: Shortcut Scheme -> Jump to Step 1
                Button(
                    id: onb_ov_shortcut,
                    label: tr! {
                        "zh-Hans" => "快捷键方案",
                        "zh-Hant" => "快捷鍵方案",
                        "en" => "Shortcut Scheme",
                        "ja" => "ショートカット",
                        "ko" => "단축키 구성"
                    },
                    width: fill,
                    height: 50,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 50, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "快捷键方案",
                                "zh-Hant" => "快捷鍵方案",
                                "en" => "Shortcut Scheme",
                                "ja" => "ショートカット",
                                "ko" => "단축키 구성"
                            },
                            icon: "assets/icons/keyboard.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "快捷键方案",
                                "zh-Hant" => "快捷鍵方案",
                                "en" => "Shortcut Scheme",
                                "ja" => "ショートカット",
                                "ko" => "단축키 구성"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        onboarding_shortcut_name(app: app, secondary_emphasis: true)
                    }
                } => draft.onboarding_step.set(1)
                Divider

                // Row 3: Optional Features -> Jump to Step 2
                Button(
                    id: onb_ov_features,
                    label: tr! {
                        "zh-Hans" => "可选功能",
                        "zh-Hant" => "可選功能",
                        "en" => "Optional Features",
                        "ja" => "オプション機能",
                        "ko" => "선택 기능"
                    },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 46, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "可选功能",
                                "zh-Hant" => "可選功能",
                                "en" => "Optional Features",
                                "ja" => "オプション機能",
                                "ko" => "선택 기능"
                            },
                            icon: "assets/icons/plugin.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "可选功能",
                                "zh-Hant" => "可選功能",
                                "en" => "Optional Features",
                                "ja" => "オプション機能",
                                "ko" => "선택 기능"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        onboarding_feature_count_text(app: app, compact: true)
                    }
                } => draft.onboarding_step.set(2)
                Divider

                // Row 4: Left Toolbar -> Jump to Step 3
                Button(
                    id: onb_ov_toolbar,
                    label: tr! {
                        "zh-Hans" => "左侧工具栏",
                        "zh-Hant" => "左側工具列",
                        "en" => "Left Toolbar",
                        "ja" => "左ツールバー",
                        "ko" => "왼쪽 도구 모음"
                    },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 46, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "左侧工具栏",
                                "zh-Hant" => "左側工具列",
                                "en" => "Left Toolbar",
                                "ja" => "左ツールバー",
                                "ko" => "왼쪽 도구 모음"
                            },
                            icon: "assets/icons/sliders.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "左侧工具栏",
                                "zh-Hant" => "左側工具列",
                                "en" => "Left Toolbar",
                                "ja" => "左ツールバー",
                                "ko" => "왼쪽 도구 모음"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{v} / {t} 显示",
                                "zh-Hant" => "{v} / {t} 顯示",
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
                    }
                } => draft.onboarding_step.set(3)
                Divider

                // Row 5: Default Brush -> Jump to Step 4
                Button(
                    id: onb_ov_brush,
                    label: tr! {
                        "zh-Hans" => "默认笔触",
                        "zh-Hant" => "預設筆觸",
                        "en" => "Default Brush",
                        "ja" => "既定のブラシ",
                        "ko" => "기본 브러시"
                    },
                    width: fill,
                    height: 46,
                    variant: pref_search_hit_btn,
                ) {
                    Row(gap: 12, padding_x: 8, padding_y: 0, width: 431, height: 46, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "默认笔触",
                                "zh-Hant" => "預設筆觸",
                                "en" => "Default Brush",
                                "ja" => "既定のブラシ",
                                "ko" => "기본 브러시"
                            },
                            icon: "assets/icons/tool_pen.svg",
                            font_size: 15,
                            color: text.secondary,
                            display: icon,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "默认笔触",
                                "zh-Hant" => "預設筆觸",
                                "en" => "Default Brush",
                                "ja" => "既定のブラシ",
                                "ko" => "기본 브러시"
                            },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{sz} px · 防抖 {st}%",
                                "zh-Hant" => "{sz} px · 防手震 {st}%",
                                "en" => "{sz} px · Stab {st}%",
                                "ja" => "{sz} px · 手ブレ {st}%",
                                "ko" => "{sz} px · 보정 {st}%";
                                sz: app.tools.pen_size_label,
                                st: app.brush_options.stabilizer_pct
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                } => draft.onboarding_step.set(4)
                Divider

                Spacer
            }
        }
    }
}

// =============================================================================
// Step 1: Workspace Layout & Shortcut Scheme (Left 495px / Right 464px Cabin)
// =============================================================================

#[component]
pub fn onboarding_layout_glyph_floating() -> impl View {
    ui! {
        Canvas(width: 28, height: 18) {
            Shape(kind: rect, x: 0, y: 0, width: 28, height: 18, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 1, y: 1, width: 3, height: 16, fill: text.secondary, opacity: 0.75)
            Shape(kind: rect, x: 17, y: 2, width: 4, height: 14, fill: accent, opacity: 0.85)
            Shape(kind: rect, x: 22, y: 2, width: 5, height: 14, fill: accent, opacity: 0.65)
        }
    }
}

#[component]
pub fn onboarding_layout_glyph_sai2() -> impl View {
    ui! {
        Canvas(width: 28, height: 18) {
            Shape(kind: rect, x: 0, y: 0, width: 28, height: 18, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 1, y: 1, width: 5, height: 16, fill: accent, opacity: 0.70)
            Shape(kind: rect, x: 7, y: 1, width: 6, height: 16, fill: accent, opacity: 0.90)
            Shape(kind: rect, x: 14, y: 1, width: 13, height: 16, fill: surface.canvas, opacity: 0.40)
        }
    }
}

#[component]
pub fn onboarding_layout_glyph_csp() -> impl View {
    ui! {
        Canvas(width: 28, height: 18) {
            Shape(kind: rect, x: 0, y: 0, width: 28, height: 18, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 1, y: 1, width: 3, height: 16, fill: text.secondary, opacity: 0.75)
            Shape(kind: rect, x: 5, y: 1, width: 5, height: 16, fill: accent, opacity: 0.85)
            Shape(kind: rect, x: 22, y: 1, width: 5, height: 16, fill: accent, opacity: 0.75)
        }
    }
}

#[component]
pub fn onboarding_step_workspace_shortcuts(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Controls Column
            Column(gap: 0, padding_x: 28, padding_y: 20, width: 495, height: 559, align: leading) {
                // Section 1: Workspace Layout
                Text(
                    content: tr! {
                        "zh-Hans" => "工作区",
                        "zh-Hant" => "工作區",
                        "en" => "Workspace",
                        "ja" => "ワークスペース",
                        "ko" => "작업 영역"
                    },
                    style: headline,
                    bold: true,
                    lines: 1,
                )
                Stack(height: 10) {}

                Column(gap: 6, width: 439) {
                    // Option 1: MisaRin2 Workspace (Floating)
                    if app.panels.layout == WorkspaceLayout::Floating {
                        Stack(variant: topbar_ctrl_box_active, width: 439, height: 42) {
                            Row(gap: 0, width: 437, height: 40, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 40) {}
                                Button(
                                    id: onb_layout_floating_on,
                                    label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                    width: fill,
                                    height: 40,
                                    variant: pref_nav_btn_active,
                                ) {
                                    Row(gap: 10, padding_x: 12, padding_y: 0, width: 435, height: 40, align: center) {
                                        onboarding_layout_glyph_floating()
                                        Text(
                                            content: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                            style: body,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "左工具 · 右双栏", "zh-Hant" => "左工具 · 右雙欄", "en" => "Left tools · Dual right", "ja" => "左ツール・右2列", "ko" => "좌측 도구 · 우측 2열" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                } => app.set_workspace_layout(WorkspaceLayout::Floating)
                            }
                        }
                    } else {
                        Stack(variant: hud_panel, width: 439, height: 42) {
                            Button(
                                id: onb_layout_floating_off,
                                label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                width: fill,
                                height: 40,
                                variant: pref_nav_btn_idle,
                            ) {
                                Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 40, align: center) {
                                    onboarding_layout_glyph_floating()
                                    Text(
                                        content: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                        style: body,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "左工具 · 右双栏", "zh-Hant" => "左工具 · 右雙欄", "en" => "Left tools · Dual right", "ja" => "左ツール・右2列", "ko" => "좌측 도구 · 우측 2열" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.set_workspace_layout(WorkspaceLayout::Floating)
                        }
                    }

                    // Option 2: SAI2 Workspace
                    if app.panels.layout == WorkspaceLayout::Sai2 {
                        Stack(variant: topbar_ctrl_box_active, width: 439, height: 42) {
                            Row(gap: 0, width: 437, height: 40, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 40) {}
                                Button(
                                    id: onb_layout_sai2_on,
                                    label: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                    width: fill,
                                    height: 40,
                                    variant: pref_nav_btn_active,
                                ) {
                                    Row(gap: 10, padding_x: 12, padding_y: 0, width: 435, height: 40, align: center) {
                                        onboarding_layout_glyph_sai2()
                                        Text(
                                            content: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                            style: body,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "左双栏 · 右全幅画布", "zh-Hant" => "左雙欄 · 右全幅畫布", "en" => "Dual left · Open right", "ja" => "左2列・右フルキャンバス", "ko" => "좌측 2열 · 우측 전체 캔버스" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                } => app.set_workspace_layout(WorkspaceLayout::Sai2)
                            }
                        }
                    } else {
                        Stack(variant: hud_panel, width: 439, height: 42) {
                            Button(
                                id: onb_layout_sai2_off,
                                label: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                width: fill,
                                height: 40,
                                variant: pref_nav_btn_idle,
                            ) {
                                Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 40, align: center) {
                                    onboarding_layout_glyph_sai2()
                                    Text(
                                        content: tr! { "zh-Hans" => "SAI2 工作区", "zh-Hant" => "SAI2 工作區", "en" => "SAI2 Workspace", "ja" => "SAI2 ワークスペース", "ko" => "SAI2 작업 영역" },
                                        style: body,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "左双栏 · 右全幅画布", "zh-Hant" => "左雙欄 · 右全幅畫布", "en" => "Dual left · Open right", "ja" => "左2列・右フルキャンバス", "ko" => "좌측 2열 · 우측 전체 캔버스" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.set_workspace_layout(WorkspaceLayout::Sai2)
                        }
                    }

                    // Option 3: CSP Workspace
                    if app.panels.layout == WorkspaceLayout::Csp {
                        Stack(variant: topbar_ctrl_box_active, width: 439, height: 42) {
                            Row(gap: 0, width: 437, height: 40, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 40) {}
                                Button(
                                    id: onb_layout_csp_on,
                                    label: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                    width: fill,
                                    height: 40,
                                    variant: pref_nav_btn_active,
                                ) {
                                    Row(gap: 10, padding_x: 12, padding_y: 0, width: 435, height: 40, align: center) {
                                        onboarding_layout_glyph_csp()
                                        Text(
                                            content: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                            style: body,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "左子工具属性色轮 · 右图层", "zh-Hant" => "左子工具屬性色輪 · 右圖層", "en" => "Left subtool·prop · Right layers", "ja" => "左サブツール属性・右レイヤー", "ko" => "좌측 도구속성·색상 · 우측 레이어" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                } => app.set_workspace_layout(WorkspaceLayout::Csp)
                            }
                        }
                    } else {
                        Stack(variant: hud_panel, width: 439, height: 42) {
                            Button(
                                id: onb_layout_csp_off,
                                label: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                width: fill,
                                height: 40,
                                variant: pref_nav_btn_idle,
                            ) {
                                Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 40, align: center) {
                                    onboarding_layout_glyph_csp()
                                    Text(
                                        content: tr! { "zh-Hans" => "CSP 工作区", "zh-Hant" => "CSP 工作區", "en" => "CSP Workspace", "ja" => "CSP ワークスペース", "ko" => "CSP 작업 영역" },
                                        style: body,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "左子工具属性色轮 · 右图层", "zh-Hant" => "左子工具屬性色輪 · 右圖層", "en" => "Left subtool·prop · Right layers", "ja" => "左サブツール属性・右レイヤー", "ko" => "좌측 도구속성·색상 · 우측 레이어" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.set_workspace_layout(WorkspaceLayout::Csp)
                        }
                    }
                }

                Stack(height: 14) {}
                Divider
                Stack(height: 14) {}

                // Section 2: Shortcut Preset 2×2 Grid
                Text(
                    content: tr! {
                        "zh-Hans" => "快捷键方案",
                        "zh-Hant" => "快捷鍵方案",
                        "en" => "Shortcut Scheme",
                        "ja" => "ショートカット",
                        "ko" => "단축키 구성"
                    },
                    style: headline,
                    bold: true,
                    lines: 1,
                )
                Stack(height: 10) {}

                Column(gap: 6, width: 439) {
                    // Row A: Photoshop | Clip Studio Paint
                    Row(gap: 7, width: 439, height: 36, align: center) {
                        if app.shortcut_preset == ShortcutPreset::Photoshop {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_ps_on,
                                        label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_ps_off,
                                    label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                            }
                        }

                        if app.shortcut_preset == ShortcutPreset::ClipStudioPaint {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_csp_on,
                                        label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_csp_off,
                                    label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                            }
                        }
                    }

                    // Row B: PaintTool SAI 2 | Krita
                    Row(gap: 7, width: 439, height: 36, align: center) {
                        if app.shortcut_preset == ShortcutPreset::Sai2 {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_sai2_on,
                                        label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::Sai2)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_sai2_off,
                                    label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::Sai2)
                            }
                        }

                        if app.shortcut_preset == ShortcutPreset::Krita {
                            Stack(variant: topbar_ctrl_box_active, width: 216, height: 36) {
                                Row(gap: 0, width: 214, height: 34, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                                    Button(
                                        id: onb_key_krita_on,
                                        label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                                        width: fill,
                                        height: 34,
                                        variant: pref_nav_btn_active,
                                    ) {
                                        Row(padding_x: 12, padding_y: 0, width: 212, height: 34, align: center) {
                                            Text(content: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" }, style: callout, bold: true, lines: 1)
                                            Spacer
                                        }
                                    } => app.set_shortcut_preset(ShortcutPreset::Krita)
                                }
                            }
                        } else {
                            Stack(variant: hud_panel, width: 216, height: 36) {
                                Button(
                                    id: onb_key_krita_off,
                                    label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                                    width: fill,
                                    height: 34,
                                    variant: pref_nav_btn_idle,
                                ) {
                                    Row(padding_x: 14, padding_y: 0, width: 214, height: 34, align: center) {
                                        Text(content: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" }, style: callout, lines: 1)
                                        Spacer
                                    }
                                } => app.set_shortcut_preset(ShortcutPreset::Krita)
                            }
                        }
                    }
                }

                Stack(height: 12) {}

                // Live 10-key comparison matrix reading directly from `app.keymap.*`
                Stack(variant: pref_table_frame, width: 439) {
                    Column(gap: 6, padding_x: 12, padding_y: 10, width: 437) {
                        Row(gap: 8, width: 413, align: center) {
                            if app.shortcut_preset == ShortcutPreset::Photoshop {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "核心键位",
                                        "zh-Hant" => "核心鍵位",
                                        "en" => "Core Bindings",
                                        "ja" => "主要ショートカット",
                                        "ko" => "핵심 단축키"
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "核心键位 · 差异高亮",
                                        "zh-Hant" => "核心鍵位 · 差異高亮",
                                        "en" => "Core Bindings · Diffs Highlighted",
                                        "ja" => "主要キー・差分ハイライト",
                                        "ko" => "핵심 단축키 · 차이 강조"
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            Spacer
                            onboarding_shortcut_name(app: app, secondary_emphasis: true)
                        }
                        Divider
                        // Row 1: Pen | Eraser
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_pen != "b" {
                                    Text(content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_pen, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_pen, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_eraser != "e" {
                                    Text(content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eraser, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eraser, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 2: Eyedropper | Bucket
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_eyedropper != "i" {
                                    Text(content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eyedropper, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_eyedropper, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_bucket != "g" {
                                    Text(content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_bucket, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_bucket, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 3: Move | Shape
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_layer_adjust != "v" {
                                    Text(content: tr! { "zh-Hans" => "移动", "zh-Hant" => "移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_layer_adjust, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "移动", "zh-Hant" => "移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_layer_adjust, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_shape != "u" {
                                    Text(content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_shape, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_shape, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 4: Rotate View | Horizontal Mirror
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.tool_rotate != "r" {
                                    Text(content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_rotate, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.tool_rotate, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.mirror != "f" {
                                    Text(content: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Flip View", "ja" => "左右反転", "ko" => "좌우 반전" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mirror, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Flip View", "ja" => "左右反転", "ko" => "좌우 반전" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mirror, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                        // Row 5: Merge Down | Deselect
                        Row(gap: 20, width: 413, align: center) {
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.mb_merge_down != "cmd+e" {
                                    Text(content: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_merge_down, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_merge_down, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                            Row(gap: 6, width: 196, height: 22, align: center) {
                                if app.keymap.mb_desel != "cmd+d" {
                                    Text(content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" }, style: caption, bold: true, lines: 1)
                                    Spacer
                                    Stack(variant: onb_key_diff, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_desel, style: code, bold: true, lines: 1)
                                        }
                                    }
                                } else {
                                    Text(content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Stack(variant: sharp_tag, height: 19) {
                                        Row(padding_x: 6, padding_y: 0, height: 19, align: center) {
                                            Text(content: app.keymap.mb_desel, style: code, lines: 1)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Live Preview Cabin
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 14, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer
                    onboarding_mini_workspace(app: app)

                    // Compact live status strip
                    Stack(variant: pref_table_frame, width: 420, height: 42) {
                        Row(gap: 8, padding_x: 12, padding_y: 0, width: 418, height: 40, align: center) {
                            onboarding_layout_name(app: app, secondary_emphasis: false)
                            Spacer
                            Stack(variant: sharp_tag, height: 22) {
                                Row(padding_x: 8, padding_y: 0, height: 22, align: center) {
                                    onboarding_shortcut_name(app: app, secondary_emphasis: true)
                                }
                            }
                        }
                    }
                    Spacer
                }
            }
        }
    }
}
