//! Preferences Tab 3: Brush & Stylus (pressure lab, gamma, touch, virtual pressure, custom tip).

use super::{pref_scrub_track, pref_scrub_track_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PreferenceItemId, TouchActionBarMode};

// =============================================================================
// Reusable Concrete Setting Rows — Tab 3: Brush & Stylus
// =============================================================================

#[component]
pub fn pref_row_pressure_lab(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 0) {
            if app.preferences.highlighted_item == PreferenceItemId::PressureLab {
                Row(gap: 8, padding_y: 4, align: center) {
                    Stack(variant: active_accent_line, width: 3, height: 16) {}
                    Text(
                        content: tr! {
                            "zh-Hans" => "双联压感校准台",
                            "zh-Hant" => "雙聯筆壓校準台",
                            "en" => "Dual Pressure Workbench",
                            "ja" => "筆圧キャリブレーション台",
                            "ko" => "듀얼 필압 보정 작업대"
                        },
                        style: caption,
                        bold: true,
                        color: accent,
                        lines: 1,
                    )
                    Spacer
                }
            }
            Stack {
                NativeView(
                    id: pressure_lab,
                    label: tr! {
                        "zh-Hans" => "双联压感校准台",
                        "zh-Hant" => "雙聯筆壓校準台",
                        "en" => "Dual Pressure Workbench",
                        "ja" => "筆圧キャリブレーション台",
                        "ko" => "듀얼 필압 보정 작업대"
                    },
                    swiftui: "../native/pressure_lab.swiftui.swift",
                    winui3: "../native/pressure_lab.winui3.cpp",
                    compose: "../native/pressure_lab.compose.kt",
                    gtk: "../native/pressure_lab.gtk.rs",
                    gpui: "../native/pressure_lab.gpui.rs",
                    qt: "../native/pressure_lab.qt.cpp",
                    web: "../native/pressure_lab.web.js",
                ) {
                    NativeValue(name: pressure_enabled, value: app.tools.stylus_pressure_enabled)
                    NativeValue(name: simulate_pressure, value: app.tools.simulate_pressure)
                    NativeNumber(
                        id: curve_gamma,
                        label: tr! {
                            "zh-Hans" => "压感曲线 Gamma",
                            "zh-Hant" => "筆壓曲線 Gamma",
                            "en" => "Pressure Curve Gamma",
                            "ja" => "筆圧カーブ Gamma",
                            "ko" => "필압 커브 Gamma"
                        },
                        current: app.tools.stylus_pressure_curve,
                        min: 0.25,
                        max: 3.20,
                        step: 0.01,
                    ) => app.set_stylus_pressure(app.tools.stylus_pressure_enabled, app.tools.stylus_pressure_curve)
                    NativeInput(
                        id: diag_entry,
                        label: tr! {
                            "zh-Hans" => "手写板诊断事件",
                            "zh-Hant" => "手寫板診斷事件",
                            "en" => "Stylus Diagnostic Event",
                            "ja" => "ペン診断イベント",
                            "ko" => "스타일러스 진단 이벤트"
                        },
                        current: draft.pref_diag_entry,
                    ) => app.append_stylus_diagnostic(draft.pref_diag_entry)

                    NativeText(name: title_curve, content: tr! { "zh-Hans" => "压感曲线", "zh-Hant" => "筆壓曲線", "en" => "Pressure Curve", "ja" => "筆圧カーブ", "ko" => "필압 커브" })
                    NativeText(name: brush_pencil, content: tr! { "zh-Hans" => "铅笔", "zh-Hant" => "鉛筆", "en" => "Pencil", "ja" => "鉛筆", "ko" => "연필" })
                    NativeText(name: brush_cel, content: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐珞", "en" => "Cel", "ja" => "セル", "ko" => "셀" })
                    NativeText(name: brush_ink, content: tr! { "zh-Hans" => "水墨", "zh-Hant" => "水墨", "en" => "Ink", "ja" => "墨", "ko" => "수묵" })
                    NativeText(name: btn_redraw, content: tr! { "zh-Hans" => "重绘", "zh-Hant" => "重繪", "en" => "Redraw", "ja" => "再描画", "ko" => "다시 그리기" })
                    NativeText(name: btn_clear, content: tr! { "zh-Hans" => "清空", "zh-Hant" => "清空", "en" => "Clear", "ja" => "消去", "ko" => "지우기" })
                    NativeText(name: preset_light, content: tr! { "zh-Hans" => "轻手", "zh-Hant" => "輕手", "en" => "Light", "ja" => "弱め", "ko" => "가볍게" })
                    NativeText(name: preset_linear, content: tr! { "zh-Hans" => "线性", "zh-Hant" => "線性", "en" => "Linear", "ja" => "リニア", "ko" => "선형" })
                    NativeText(name: preset_heavy, content: tr! { "zh-Hans" => "重手", "zh-Hant" => "重手", "en" => "Heavy", "ja" => "強め", "ko" => "무겁게" })
                    NativeText(name: preset_hard, content: tr! { "zh-Hans" => "硬笔", "zh-Hant" => "硬筆", "en" => "Firm", "ja" => "硬筆", "ko" => "단단하게" })
                    NativeText(name: lbl_raw, content: tr! { "zh-Hans" => "原始", "zh-Hant" => "原始", "en" => "Raw", "ja" => "入力", "ko" => "입력" })
                    NativeText(name: lbl_mapped, content: tr! { "zh-Hans" => "映射", "zh-Hant" => "映射", "en" => "Out", "ja" => "出力", "ko" => "출력" })
                    NativeText(name: lbl_width, content: tr! { "zh-Hans" => "笔宽", "zh-Hant" => "筆寬", "en" => "Width", "ja" => "太さ", "ko" => "굵기" })
                    NativeText(name: lbl_tilt, content: tr! { "zh-Hans" => "倾角", "zh-Hant" => "傾角", "en" => "Tilt", "ja" => "傾き", "ko" => "기울기" })

                    Fallback {
                        Column(gap: 8, padding: 14) {
                            Slider(
                                id: pref_pressure_lab_fallback,
                                label: tr! { "zh-Hans" => "压感曲线 Gamma", "zh-Hant" => "筆壓曲線 Gamma", "en" => "Pressure Curve Gamma", "ja" => "筆圧カーブ Gamma", "ko" => "필압 커브 Gamma" },
                                current: app.tools.stylus_pressure_curve,
                                continuous: true,
                                min: 0.25,
                                max: 3.20,
                                step: 0.01,
                            ) => app.set_stylus_pressure(app.tools.stylus_pressure_enabled, app.tools.stylus_pressure_curve)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_pressure_gamma(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_gamma_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_scrub_gamma,
                label: tr! {
                    "zh-Hans" => "压感曲线 Gamma",
                    "zh-Hant" => "筆壓曲線 Gamma",
                    "en" => "Pressure Curve Gamma",
                    "ja" => "筆圧カーブ Gamma",
                    "ko" => "필압 커브 Gamma"
                },
                value: draft.pref_gamma_draft,
                min: 0.25,
                max: 3.20,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_gamma_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: app.preferences.pressure_gamma_track_pos, height: 20) {
                        Canvas {
                            Shape(kind: rect, fill: accent, opacity: 0.14)
                        }
                    }
                    Column(gap: 0, width: 258, height: 26, align: center) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, width: 258, height: 18, align: center) {
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{v}",
                                    "zh-Hant" => "{v}",
                                    "en" => "{v}",
                                    "ja" => "{v}",
                                    "ko" => "{v}";
                                    v: app.tools.stylus_pressure_curve
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: app.preferences.pressure_gamma_track_pos)
                    }
                }
            } => app.set_stylus_pressure(app.tools.stylus_pressure_enabled, draft.pref_gamma_draft)
        }
    }
}

#[component]
pub fn pref_row_pressure_gamma(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::PressureCurveGamma {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "压感曲线 Gamma", "zh-Hant" => "筆壓曲線 Gamma", "en" => "Pressure Curve Gamma", "ja" => "筆圧カーブ Gamma", "ko" => "필압 커브 Gamma" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "压感曲线 Gamma", "zh-Hant" => "筆壓曲線 Gamma", "en" => "Pressure Curve Gamma", "ja" => "筆圧カーブ Gamma", "ko" => "필압 커브 Gamma" },
                        )
                    }
                }
                pref_ctrl_pressure_gamma(app: app)
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::PressureCurveGamma {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "压感曲线 Gamma", "zh-Hant" => "筆壓曲線 Gamma", "en" => "Pressure Curve Gamma", "ja" => "筆圧カーブ Gamma", "ko" => "필압 커브 Gamma" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "压感曲线 Gamma", "zh-Hant" => "筆壓曲線 Gamma", "en" => "Pressure Curve Gamma", "ja" => "筆圧カーブ Gamma", "ko" => "필압 커브 Gamma" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_ctrl_pressure_gamma(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_enable_pressure(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_stylus_on,
            label: tr! {
                "zh-Hans" => "启用压感",
                "zh-Hant" => "啟用筆壓",
                "en" => "Enable Pressure",
                "ja" => "筆圧を有効化",
                "ko" => "필압 사용"
            },
            label_hidden: true,
            checked: app.tools.stylus_pressure_enabled,
        ) => app.set_stylus_pressure(app.tools.stylus_pressure_enabled, app.tools.stylus_pressure_curve)
    }
}

#[component]
pub fn pref_row_enable_pressure(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::EnablePressure {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "启用压感", "zh-Hant" => "啟用筆壓", "en" => "Enable Pressure", "ja" => "筆圧を有効化", "ko" => "필압 사용" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "启用压感", "zh-Hant" => "啟用筆壓", "en" => "Enable Pressure", "ja" => "筆圧を有効化", "ko" => "필압 사용" },
                        )
                    }
                }
                Spacer
                pref_ctrl_enable_pressure(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::EnablePressure {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "启用压感", "zh-Hant" => "啟用筆壓", "en" => "Enable Pressure", "ja" => "筆圧を有効化", "ko" => "필압 사용" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "启用压感", "zh-Hant" => "啟用筆壓", "en" => "Enable Pressure", "ja" => "筆圧を有効化", "ko" => "필압 사용" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_enable_pressure(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_brush_cursor_follows_pressure(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_cursor_follows_pressure,
            label: tr! {
                "zh-Hans" => "画笔光标跟随压感",
                "zh-Hant" => "畫筆游標跟隨筆壓",
                "en" => "Brush Cursor Follows Pressure",
                "ja" => "ブラシカーソルが筆圧に追従",
                "ko" => "브러시 커서 필압 추종"
            },
            label_hidden: true,
            checked: app.tools.brush_cursor_follows_pressure,
        ) => app.set_brush_cursor_follows_pressure(app.tools.brush_cursor_follows_pressure)
    }
}

#[component]
pub fn pref_row_brush_cursor_follows_pressure(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::BrushCursorFollowsPressure {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "画笔光标跟随压感", "zh-Hant" => "畫筆游標跟隨筆壓", "en" => "Brush Cursor Follows Pressure", "ja" => "ブラシカーソルが筆圧に追従", "ko" => "브러시 커서 필압 추종" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "画笔光标跟随压感", "zh-Hant" => "畫筆游標跟隨筆壓", "en" => "Brush Cursor Follows Pressure", "ja" => "ブラシカーソルが筆圧に追従", "ko" => "브러시 커서 필압 추종" },
                        )
                    }
                }
                Spacer
                pref_ctrl_brush_cursor_follows_pressure(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::BrushCursorFollowsPressure {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "画笔光标跟随压感", "zh-Hant" => "畫筆游標跟隨筆壓", "en" => "Brush Cursor Follows Pressure", "ja" => "ブラシカーソルが筆圧に追従", "ko" => "브러시 커서 필압 추종" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "画笔光标跟随压感", "zh-Hant" => "畫筆游標跟隨筆壓", "en" => "Brush Cursor Follows Pressure", "ja" => "ブラシカーソルが筆圧に追従", "ko" => "브러시 커서 필압 추종" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_brush_cursor_follows_pressure(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_touch_drawing(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_touch_draw,
            label: tr! {
                "zh-Hans" => "允许手指触控绘制",
                "zh-Hant" => "允許手指觸控繪製",
                "en" => "Finger Touch Drawing",
                "ja" => "指での描画を許可",
                "ko" => "손가락 터치 그리기"
            },
            label_hidden: true,
            checked: app.tools.touch_drawing_enabled,
        ) => app.set_touch_drawing(app.tools.touch_drawing_enabled)
    }
}

#[component]
pub fn pref_row_touch_drawing(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::FingerTouchDrawing {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "允许手指触控绘制", "zh-Hant" => "允許手指觸控繪製", "en" => "Finger Touch Drawing", "ja" => "指での描画を許可", "ko" => "손가락 터치 그리기" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "允许手指触控绘制", "zh-Hant" => "允許手指觸控繪製", "en" => "Finger Touch Drawing", "ja" => "指での描画を許可", "ko" => "손가락 터치 그리기" },
                        )
                    }
                }
                Spacer
                pref_ctrl_touch_drawing(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::FingerTouchDrawing {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "允许手指触控绘制", "zh-Hant" => "允許手指觸控繪製", "en" => "Finger Touch Drawing", "ja" => "指での描画を許可", "ko" => "손가락 터치 그리기" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "允许手指触控绘制", "zh-Hant" => "允許手指觸控繪製", "en" => "Finger Touch Drawing", "ja" => "指での描画を許可", "ko" => "손가락 터치 그리기" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_touch_drawing(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_block_ui_touch_while_drawing(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_block_ui_touch_while_drawing,
            label: tr! {
                "zh-Hans" => "作画时屏蔽界面触控",
                "zh-Hant" => "作畫時屏蔽介面觸控",
                "en" => "Block UI Touch While Drawing",
                "ja" => "描画中UIタッチ無効",
                "ko" => "그리기 중 UI 터치 차단"
            },
            label_hidden: true,
            checked: app.tools.block_ui_touch_while_drawing,
        ) => app.set_block_ui_touch_while_drawing(app.tools.block_ui_touch_while_drawing)
    }
}

#[component]
pub fn pref_row_block_ui_touch_while_drawing(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::BlockUiTouchWhileDrawing {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "作画时屏蔽界面触控", "zh-Hant" => "作畫時屏蔽介面觸控", "en" => "Block UI Touch", "ja" => "描画中UIタッチ無効", "ko" => "그리기 중 UI 터치 차단" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "作画时屏蔽界面触控", "zh-Hant" => "作畫時屏蔽介面觸控", "en" => "Block UI Touch", "ja" => "描画中UIタッチ無効", "ko" => "그리기 중 UI 터치 차단" },
                        )
                    }
                }
                Spacer
                pref_ctrl_block_ui_touch_while_drawing(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::BlockUiTouchWhileDrawing {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "作画时屏蔽界面触控", "zh-Hant" => "作畫時屏蔽介面觸控", "en" => "Block UI Touch", "ja" => "描画中UIタッチ無効", "ko" => "그리기 중 UI 터치 차단" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "作画时屏蔽界面触控", "zh-Hant" => "作畫時屏蔽介面觸控", "en" => "Block UI Touch", "ja" => "描画中UIタッチ無効", "ko" => "그리기 중 UI 터치 차단" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_block_ui_touch_while_drawing(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_seg_touch_action_bar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.touch_assist.bar_mode == TouchActionBarMode::Auto {
                    Button(
                        id: pref_touch_bar_auto_on,
                        label: tr! { "zh-Hans" => "自动（触屏）", "zh-Hant" => "自動（觸控）", "en" => "Auto (Touch)", "ja" => "自動（タッチ）", "ko" => "자동(터치)" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_touch_action_bar_mode(TouchActionBarMode::Auto)
                } else {
                    Button(
                        id: pref_touch_bar_auto_off,
                        label: tr! { "zh-Hans" => "自动（触屏）", "zh-Hant" => "自動（觸控）", "en" => "Auto (Touch)", "ja" => "自動（タッチ）", "ko" => "자동(터치)" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_touch_action_bar_mode(TouchActionBarMode::Auto)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.touch_assist.bar_mode == TouchActionBarMode::Always {
                    Button(
                        id: pref_touch_bar_always_on,
                        label: tr! { "zh-Hans" => "始终显示", "zh-Hant" => "始終顯示", "en" => "Always", "ja" => "常に表示", "ko" => "항상 표시" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_touch_action_bar_mode(TouchActionBarMode::Always)
                } else {
                    Button(
                        id: pref_touch_bar_always_off,
                        label: tr! { "zh-Hans" => "始终显示", "zh-Hant" => "始終顯示", "en" => "Always", "ja" => "常に表示", "ko" => "항상 표시" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_touch_action_bar_mode(TouchActionBarMode::Always)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.touch_assist.bar_mode == TouchActionBarMode::Off {
                    Button(
                        id: pref_touch_bar_off_on,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_touch_action_bar_mode(TouchActionBarMode::Off)
                } else {
                    Button(
                        id: pref_touch_bar_off_off,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_touch_action_bar_mode(TouchActionBarMode::Off)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_touch_action_bar(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::TouchActionBar {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "触屏快捷浮钮", "zh-Hant" => "觸控快捷浮鈕", "en" => "Touch Quick Actions", "ja" => "タッチ操作ボタン", "ko" => "터치 빠른 버튼" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "触屏快捷浮钮", "zh-Hant" => "觸控快捷浮鈕", "en" => "Touch Quick Actions", "ja" => "タッチ操作ボタン", "ko" => "터치 빠른 버튼" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_touch_action_bar(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::TouchActionBar {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "触屏快捷浮钮", "zh-Hant" => "觸控快捷浮鈕", "en" => "Touch Quick Actions", "ja" => "タッチ操作ボタン", "ko" => "터치 빠른 버튼" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "触屏快捷浮钮", "zh-Hant" => "觸控快捷浮鈕", "en" => "Touch Quick Actions", "ja" => "タッチ操作ボタン", "ko" => "터치 빠른 버튼" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_touch_action_bar(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_sim_pressure(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_sim_pressure,
            label: tr! {
                "zh-Hans" => "模拟压感",
                "zh-Hant" => "模擬筆壓",
                "en" => "Simulate Pressure",
                "ja" => "疑似筆圧",
                "ko" => "가상 필압"
            },
            label_hidden: true,
            checked: app.tools.simulate_pressure,
        ) => app.set_simulate_pressure(app.tools.simulate_pressure)
    }
}

#[component]
pub fn pref_ctrl_enable_vpress_mod(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_enable_vpress_mod,
            label: tr! {
                "zh-Hans" => "启用虚拟压感",
                "zh-Hant" => "啟用虛擬筆壓",
                "en" => "Enable Module",
                "ja" => "仮想筆圧を有効化",
                "ko" => "가상 필압 켜기"
            },
            height: 26,
            variant: sharp_micro,
        ) => app.set_optional_feature("virtual_pressure", true)
    }
}

#[component]
pub fn pref_row_simulate_pressure(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            if app.features.virtual_pressure {
                Row(gap: 10, padding_y: 8, align: center) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::SimulatePressure {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                                bold: true,
                                color: accent,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                            )
                        }
                    }
                    Spacer
                    pref_ctrl_sim_pressure(app: app)
                }
            } else {
                Column(gap: 6, padding_y: 8) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::SimulatePressure {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                                bold: true,
                                color: accent,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                                emphasis: secondary,
                            )
                        }
                    }
                    Flow(gap: 8) {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 6, padding_y: 2, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "模块已关闭",
                                        "zh-Hant" => "模組已關閉",
                                        "en" => "Module Off",
                                        "ja" => "機能オフ",
                                        "ko" => "모듈 꺼짐"
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                        pref_ctrl_enable_vpress_mod(app: app)
                    }
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::SimulatePressure {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else if app.features.virtual_pressure {
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "模拟压感", "zh-Hant" => "模擬筆壓", "en" => "Simulate Pressure", "ja" => "疑似筆圧", "ko" => "가상 필압" },
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                }
                if app.features.virtual_pressure {
                    pref_ctrl_sim_pressure(app: app)
                } else {
                    Row(gap: 8, align: center) {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 6, padding_y: 2, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "模块已关闭",
                                        "zh-Hant" => "模組已關閉",
                                        "en" => "Module Off",
                                        "ja" => "機能オフ",
                                        "ko" => "모듈 꺼짐"
                                    },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                        pref_ctrl_enable_vpress_mod(app: app)
                    }
                }
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_custom_tip(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_import_tip,
            label: tr! {
                "zh-Hans" => "导入自定义笔尖 (.svg / .png)",
                "zh-Hant" => "匯入自訂筆尖 (.svg / .png)",
                "en" => "Import Custom Tip (.svg / .png)",
                "ja" => "カスタム筆先を読込 (.svg / .png)",
                "ko" => "사용자 브러시 팁 가져오기 (.svg / .png)"
            },
            pick: draft.brush_shape_file,
            files: "picture .svg",
            variant: sharp_btn,
        ) => draft.brush_shape_pick_trigger.add(1)
    }
}

#[component]
pub fn pref_row_custom_tip(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::CustomBrushTip {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "自定义笔尖", "zh-Hant" => "自訂筆尖", "en" => "Custom Brush Tip", "ja" => "カスタム筆先", "ko" => "사용자 지정 브러시 팁" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "自定义笔尖", "zh-Hant" => "自訂筆尖", "en" => "Custom Brush Tip", "ja" => "カスタム筆先", "ko" => "사용자 지정 브러시 팁" },
                        )
                    }
                }
                pref_ctrl_custom_tip()
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::CustomBrushTip {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "自定义笔尖", "zh-Hant" => "自訂筆尖", "en" => "Custom Brush Tip", "ja" => "カスタム筆先", "ko" => "사용자 지정 브러시 팁" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "自定义笔尖", "zh-Hant" => "自訂筆尖", "en" => "Custom Brush Tip", "ja" => "カスタム筆先", "ko" => "사용자 지정 브러시 팁" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_custom_tip()
                Spacer
            }
        }
    }
}

/// Tab 3 (Default Landing): Brush & Stylus with embedded 50/50 dual pressure workbench + 5 aligned rows.
#[component]
pub fn preferences_brush_stylus_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            pref_row_pressure_lab(app: app)
            Stack(height: 12) {}
            pref_row_pressure_gamma(app: app, compact: compact)
            Divider
            pref_row_enable_pressure(app: app, compact: compact)
            Divider
            pref_row_brush_cursor_follows_pressure(app: app, compact: compact)
            Divider
            pref_row_touch_drawing(app: app, compact: compact)
            Divider
            pref_row_block_ui_touch_while_drawing(app: app, compact: compact)
            Divider
            pref_row_touch_action_bar(app: app, compact: compact)
            Divider
            pref_row_simulate_pressure(app: app, compact: compact)
            Divider
            pref_row_custom_tip(app: app, compact: compact)
        }
    }
}
