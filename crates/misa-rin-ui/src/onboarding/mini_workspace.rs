//! Living 420x344 miniature workspace preview reacting to all 3 layouts and 5 feature toggles.

use bern::prelude::*;
use misa_rin_protocol::misarin::{self, WorkspaceLayout};

// =============================================================================
// Living Miniature Workspace Preview (420×344, True 3-Layout + 5-Feature Live)
// =============================================================================

#[component]
pub fn mini_tool_rail() -> impl View {
    ui! {
        Stack(variant: dock_panel, width: 24, height: 315) {
            Canvas(width: 24, height: 315) {
                Shape(kind: rect, fill: surface.panel)
                // Active Pen tool slot with 2px left white accent bar
                Shape(kind: rect, x: 3, y: 10, width: 18, height: 18, fill: selection.background)
                Shape(kind: rect, x: 3, y: 10, width: 2, height: 18, fill: accent)
                Shape(kind: rect, x: 9, y: 16, width: 7, height: 6, fill: accent, opacity: 0.90)
                // Secondary tool slots
                Shape(kind: rect, x: 7, y: 36, width: 10, height: 10, fill: text.secondary, opacity: 0.45)
                Shape(kind: rect, x: 7, y: 54, width: 10, height: 10, fill: text.secondary, opacity: 0.45)
                Shape(kind: rect, x: 7, y: 72, width: 10, height: 10, fill: text.secondary, opacity: 0.45)
                Shape(kind: rect, x: 5, y: 90, width: 14, height: 1, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 7, y: 99, width: 10, height: 10, fill: text.secondary, opacity: 0.40)
                Shape(kind: rect, x: 7, y: 117, width: 10, height: 10, fill: text.secondary, opacity: 0.40)
                Shape(kind: rect, x: 7, y: 135, width: 10, height: 10, fill: text.secondary, opacity: 0.40)
                // Bottom foreground/background monochrome color chips
                Shape(kind: rect, x: 9, y: 289, width: 10, height: 10, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 5, y: 285, width: 10, height: 10, fill: accent, stroke: control.border, stroke_width: 1)
            }
        }
    }
}

#[component]
pub fn mini_canvas_well(w: f64) -> impl View {
    ui! {
        Stack(variant: darkroom_root, width: w, height: 315, align: center) {
            Canvas(width: 164, height: 124) {
                // Monochrome paper sheet with subtle frame
                Shape(kind: rect, x: 0, y: 0, width: 164, height: 124, fill: accent, stroke: control.border, stroke_width: 1, opacity: 0.92)
                // Subtle architectural sketch lines on paper
                Shape(kind: ellipse, x: 52, y: 26, width: 58, height: 58, stroke: on_accent, stroke_width: 1.5, opacity: 0.45)
                Shape(kind: rect, x: 24, y: 92, width: 116, height: 1, fill: on_accent, opacity: 0.30)
                Shape(kind: rect, x: 34, y: 74, width: 42, height: 18, stroke: on_accent, stroke_width: 1, opacity: 0.35)
                Shape(kind: ellipse, x: 84, y: 40, width: 16, height: 16, fill: on_accent, opacity: 0.20)
            }
        }
    }
}

#[component]
pub fn mini_color_wheel_widget() -> impl View {
    ui! {
        Canvas(width: 68, height: 64) {
            Shape(kind: ellipse, x: 10, y: 8, width: 48, height: 48, stroke: control.border, stroke_width: 7, opacity: 0.90)
            Shape(kind: rect, x: 22, y: 20, width: 24, height: 24, fill: fill.strong, stroke: control.border, stroke_width: 1)
            Shape(kind: rect, x: 23, y: 21, width: 12, height: 12, fill: accent, opacity: 0.70)
            Shape(kind: ellipse, x: 31, y: 25, width: 5, height: 5, stroke: accent, stroke_width: 1)
        }
    }
}

#[component]
pub fn mini_palette_block(w: f64) -> impl View {
    ui! {
        Column(gap: 4, padding_x: 6, padding_y: 5, width: w, align: leading) {
            Text(
                content: tr! { "zh-Hans" => "调色板", "zh-Hant" => "調色盤", "en" => "Palette", "ja" => "パレット", "ko" => "팔레트" },
                style: caption2,
                emphasis: secondary,
                lines: 1,
            )
            Canvas(width: 72, height: 22) {
                Shape(kind: rect, x: 0, y: 0, width: 16, height: 9, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 18, y: 0, width: 16, height: 9, fill: fill.subtle, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 36, y: 0, width: 16, height: 9, fill: fill.strong, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 54, y: 0, width: 16, height: 9, fill: accent, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 0, y: 12, width: 16, height: 9, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 18, y: 12, width: 16, height: 9, fill: control.border, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 36, y: 12, width: 16, height: 9, fill: text.secondary, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 54, y: 12, width: 16, height: 9, fill: text.primary, stroke: control.border, stroke_width: 1)
            }
        }
    }
}

#[component]
pub fn mini_fav_brushes_block(w: f64) -> impl View {
    ui! {
        Column(gap: 4, padding_x: 6, padding_y: 5, width: w, align: leading) {
            Text(
                content: tr! { "zh-Hans" => "常用笔刷", "zh-Hant" => "常用筆刷", "en" => "Brushes", "ja" => "ブラシ", "ko" => "브러시" },
                style: caption2,
                emphasis: secondary,
                lines: 1,
            )
            Canvas(width: 72, height: 42) {
                // Active brush row with 2px left accent line
                Shape(kind: rect, x: 0, y: 0, width: 72, height: 12, fill: selection.background)
                Shape(kind: rect, x: 0, y: 0, width: 2, height: 12, fill: accent)
                Shape(kind: rect, x: 7, y: 5, width: 42, height: 2, fill: accent)
                // Idle brush rows
                Shape(kind: rect, x: 0, y: 15, width: 72, height: 12, fill: surface.raised)
                Shape(kind: rect, x: 7, y: 20, width: 34, height: 2, fill: text.secondary, opacity: 0.70)
                Shape(kind: rect, x: 0, y: 30, width: 72, height: 12, fill: surface.raised)
                Shape(kind: rect, x: 7, y: 35, width: 46, height: 2, fill: text.secondary, opacity: 0.60)
            }
        }
    }
}

#[component]
pub fn mini_sai2_compact_tools_block(w: f64) -> impl View {
    ui! {
        Column(gap: 4, padding_x: 6, padding_y: 5, width: w, align: leading) {
            Text(
                content: tr! { "zh-Hans" => "工具格", "zh-Hant" => "工具格", "en" => "Tools", "ja" => "ツール", "ko" => "도구" },
                style: caption2,
                emphasis: secondary,
                lines: 1,
            )
            Canvas(width: 84, height: 34) {
                Shape(kind: rect, x: 0, y: 0, width: 19, height: 15, fill: selection.background, stroke: accent, stroke_width: 1)
                Shape(kind: rect, x: 21, y: 0, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 42, y: 0, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 63, y: 0, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 0, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 21, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 42, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
                Shape(kind: rect, x: 63, y: 18, width: 19, height: 15, fill: surface.raised, stroke: control.border, stroke_width: 1)
            }
        }
    }
}

#[component]
pub fn mini_studio_col(app: misarin::Client, show_compact_tools: bool, w: f64) -> impl View {
    ui! {
        Stack(variant: dock_panel, width: w, height: 315) {
            Column(gap: 0, width: w, height: 315, align: leading) {
                Row(padding_x: 6, padding_y: 0, width: w, height: 20, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                        style: caption2,
                        bold: true,
                        lines: 1,
                    )
                }
                Divider
                Row(width: w, height: 68, align: center) {
                    Spacer
                    mini_color_wheel_widget()
                    Spacer
                }
                Divider
                if app.features.palette_area {
                    mini_palette_block(w: w)
                    Divider
                }
                if show_compact_tools {
                    mini_sai2_compact_tools_block(w: w)
                    Divider
                }
                if app.features.favorite_brushes_area {
                    mini_fav_brushes_block(w: w)
                }
                Spacer
            }
        }
    }
}

#[component]
pub fn mini_csp_left_col(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: dock_panel, width: 90, height: 315) {
            Column(gap: 0, width: 90, height: 315, align: leading) {
                Row(padding_x: 6, padding_y: 0, width: 90, height: 20, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "子工具 · 属性", "zh-Hant" => "子工具 · 屬性", "en" => "SubTool · Prop", "ja" => "サブツール・属性", "ko" => "보조도구·속성" },
                        style: caption2,
                        bold: true,
                        lines: 1,
                    )
                }
                Divider
                if app.features.favorite_brushes_area {
                    mini_fav_brushes_block(w: 90.0)
                    Divider
                }
                Row(width: 90, height: 68, align: center) {
                    Spacer
                    mini_color_wheel_widget()
                    Spacer
                }
                if app.features.palette_area {
                    Divider
                    mini_palette_block(w: 90.0)
                }
                Spacer
            }
        }
    }
}

#[component]
pub fn mini_layers_col(show_navigator: bool, w: f64) -> impl View {
    ui! {
        Stack(variant: dock_panel, width: w, height: 315) {
            Column(gap: 0, width: w, height: 315, align: leading) {
                if show_navigator {
                    Row(padding_x: 6, padding_y: 0, width: w, height: 20, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                            style: caption2,
                            bold: true,
                            lines: 1,
                        )
                    }
                    Divider
                    Row(padding_x: 6, padding_y: 6, width: w, height: 64, align: center) {
                        Spacer
                        Canvas(width: 68, height: 50) {
                            Shape(kind: rect, x: 0, y: 0, width: 68, height: 50, fill: surface.canvas, stroke: control.border, stroke_width: 1)
                            Shape(kind: rect, x: 14, y: 8, width: 40, height: 34, fill: accent, opacity: 0.85)
                            Shape(kind: rect, x: 20, y: 13, width: 28, height: 22, stroke: accent, stroke_width: 1)
                        }
                        Spacer
                    }
                    Divider
                }

                Row(padding_x: 6, padding_y: 0, width: w, height: 20, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                        style: caption2,
                        bold: true,
                        lines: 1,
                    )
                }
                Divider

                Column(gap: 4, padding_x: 5, padding_y: 6, width: w) {
                    Canvas(width: 74, height: 112) {
                        // Active top layer card with 2px left bright white accent bar
                        Shape(kind: rect, x: 0, y: 0, width: 74, height: 24, fill: selection.background, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 0, y: 0, width: 2, height: 24, fill: accent)
                        Shape(kind: rect, x: 7, y: 5, width: 16, height: 14, fill: accent, opacity: 0.88)
                        Shape(kind: rect, x: 28, y: 10, width: 38, height: 3, fill: accent)

                        // Layer 2
                        Shape(kind: rect, x: 0, y: 28, width: 74, height: 24, fill: surface.raised, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 7, y: 33, width: 16, height: 14, fill: accent, opacity: 0.65)
                        Shape(kind: rect, x: 28, y: 38, width: 32, height: 3, fill: text.secondary, opacity: 0.70)

                        // Layer 3
                        Shape(kind: rect, x: 0, y: 56, width: 74, height: 24, fill: surface.raised, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 7, y: 61, width: 16, height: 14, fill: accent, opacity: 0.50)
                        Shape(kind: rect, x: 28, y: 66, width: 36, height: 3, fill: text.secondary, opacity: 0.60)

                        // Paper background layer
                        Shape(kind: rect, x: 0, y: 84, width: 74, height: 24, fill: surface.raised, stroke: control.border, stroke_width: 1)
                        Shape(kind: rect, x: 7, y: 89, width: 16, height: 14, fill: accent, opacity: 0.90)
                        Shape(kind: rect, x: 28, y: 94, width: 28, height: 3, fill: text.secondary, opacity: 0.55)
                    }
                }
                Spacer
            }
        }
    }
}

#[component]
pub fn onboarding_mini_workspace(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame, width: 420, height: 344) {
            Column(gap: 0, width: 418, height: 342) {
                // Miniature top options bar reacting live to features & brush params
                Stack(variant: dock_panel, width: 418, height: 26) {
                    Row(gap: 5, padding_x: 8, padding_y: 0, width: 418, height: 26, align: center) {
                        Label(
                            title: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                            icon: "assets/icons/brand_mark.svg",
                            font_size: 11,
                            color: accent,
                            display: icon,
                        )
                        if app.features.plugins {
                            Stack(variant: sharp_tag, height: 18) {
                                Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                    Text(content: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }, style: caption2, emphasis: secondary, lines: 1)
                                }
                            }
                        }
                        Spacer
                        Stack(variant: sharp_tag, height: 18) {
                            Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "{sz} px",
                                        "zh-Hant" => "{sz} px",
                                        "en" => "{sz} px",
                                        "ja" => "{sz} px",
                                        "ko" => "{sz} px";
                                        sz: app.tools.pen_size_label
                                    },
                                    style: caption2,
                                    lines: 1,
                                )
                            }
                        }
                        Stack(variant: sharp_tag, height: 18) {
                            Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.stabilizer_pct },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                        if app.features.streamline {
                            if app.brush_options.streamline_enabled {
                                Stack(variant: topbar_ctrl_box_active, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Stream", "ja" => "流線", "ko" => "유선" }, style: caption2, bold: true, lines: 1)
                                    }
                                }
                            } else {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Stream", "ja" => "流線", "ko" => "유선" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                        }
                        if app.features.virtual_pressure {
                            if app.brush_options.simulate_pressure {
                                Stack(variant: topbar_ctrl_box_active, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "筆壓", "en" => "Press", "ja" => "筆圧", "ko" => "필압" }, style: caption2, bold: true, lines: 1)
                                    }
                                }
                            } else {
                                Stack(variant: sharp_tag, height: 18) {
                                    Row(padding_x: 5, padding_y: 0, height: 18, align: center) {
                                        Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "筆壓", "en" => "Press", "ja" => "筆圧", "ko" => "필압" }, style: caption2, emphasis: secondary, lines: 1)
                                    }
                                }
                            }
                        }
                    }
                }

                Divider

                // Miniature workspace body accurately reflecting all 3 refactored layouts
                match app.panels.layout {
                    WorkspaceLayout::Floating => {
                        // MisaRin2: Far-left tool rail + Center canvas + Right dual columns (Studio + Layers)
                        Row(gap: 0, width: 418, height: 315, align: top) {
                            mini_tool_rail()
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_canvas_well(w: 221.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_studio_col(app: app, show_compact_tools: false, w: 85.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_layers_col(show_navigator: false, w: 85.0)
                        }
                    }
                    WorkspaceLayout::Sai2 => {
                        // SAI2: Far-left Col 1 (Navigator + Layers) + Inner-left Col 2 (Color/Palette + Compact Tools + Fav Brushes) + Right full-width canvas (ZERO right panels)
                        Row(gap: 0, width: 418, height: 315, align: top) {
                            mini_layers_col(show_navigator: true, w: 84.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_studio_col(app: app, show_compact_tools: true, w: 98.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_canvas_well(w: 234.0)
                        }
                    }
                    WorkspaceLayout::Csp => {
                        // CSP: Far-left tool rail + Inner-left Col (Fav Brushes + Color/Palette) + Center canvas + Far-right single Col (Navigator + Large Layers)
                        Row(gap: 0, width: 418, height: 315, align: top) {
                            mini_tool_rail()
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_csp_left_col(app: app)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_canvas_well(w: 210.0)
                            Stack(variant: pref_rule_line, width: 1, height: 315) {}
                            mini_layers_col(show_navigator: true, w: 91.0)
                        }
                    }
                }
            }
        }
    }
}
