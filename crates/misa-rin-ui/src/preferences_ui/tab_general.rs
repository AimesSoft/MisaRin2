//! Preferences Tab 1: General (language, theme, dark tone, HUD, plugins, optional features, exit confirm).

use super::{pref_scrub_track, pref_scrub_track_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self,
    AppThemeMode,
    DarkThemeTone,
    DialogKind,
    ExitConfirmMode,
    PreferenceItemId,
};

// =============================================================================
// Reusable Concrete Setting Rows — Tab 1: General
// =============================================================================

#[component]
pub fn pref_ctrl_language() -> impl View {
    ui! {
        LanguagePicker(
            id: pref_sys_lang,
            label: tr! {
                "zh-Hans" => "界面语言",
                "zh-Hant" => "介面語言",
                "en" => "Interface Language",
                "ja" => "表示言語",
                "ko" => "표시 언어"
            },
            label_hidden: true,
        )
    }
}

#[component]
pub fn pref_row_language(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::InterfaceLanguage {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "界面语言", "zh-Hant" => "介面語言", "en" => "Interface Language", "ja" => "表示言語", "ko" => "표시 언어" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "界面语言", "zh-Hant" => "介面語言", "en" => "Interface Language", "ja" => "表示言語", "ko" => "표시 언어" },
                        )
                    }
                }
                pref_ctrl_language()
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::InterfaceLanguage {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "界面语言", "zh-Hant" => "介面語言", "en" => "Interface Language", "ja" => "表示言語", "ko" => "표시 언어" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "界面语言", "zh-Hant" => "介面語言", "en" => "Interface Language", "ja" => "表示言語", "ko" => "표시 언어" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_language()
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_seg_theme_mode(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.theme == AppThemeMode::System {
                    Button(
                        id: pref_theme_sys_on,
                        label: tr! { "zh-Hans" => "跟随系统", "zh-Hant" => "跟隨系統", "en" => "System", "ja" => "システム", "ko" => "시스템" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_theme_mode(AppThemeMode::System)
                } else {
                    Button(
                        id: pref_theme_sys_off,
                        label: tr! { "zh-Hans" => "跟随系统", "zh-Hant" => "跟隨系統", "en" => "System", "ja" => "システム", "ko" => "시스템" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_theme_mode(AppThemeMode::System)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.theme == AppThemeMode::Light {
                    Button(
                        id: pref_theme_light_on,
                        label: tr! { "zh-Hans" => "浅色", "zh-Hant" => "淺色", "en" => "Light", "ja" => "ライト", "ko" => "라이트" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_theme_mode(AppThemeMode::Light)
                } else {
                    Button(
                        id: pref_theme_light_off,
                        label: tr! { "zh-Hans" => "浅色", "zh-Hant" => "淺色", "en" => "Light", "ja" => "ライト", "ko" => "라이트" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_theme_mode(AppThemeMode::Light)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.theme == AppThemeMode::Dark {
                    Button(
                        id: pref_theme_dark_on,
                        label: tr! { "zh-Hans" => "深色", "zh-Hant" => "深色", "en" => "Dark", "ja" => "ダーク", "ko" => "다크" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_theme_mode(AppThemeMode::Dark)
                } else {
                    Button(
                        id: pref_theme_dark_off,
                        label: tr! { "zh-Hans" => "深色", "zh-Hant" => "深色", "en" => "Dark", "ja" => "ダーク", "ko" => "다크" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_theme_mode(AppThemeMode::Dark)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_theme_mode(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ThemeMode {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "主题模式", "zh-Hant" => "主題模式", "en" => "Theme Mode", "ja" => "テーマモード", "ko" => "테마 모드" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "主题模式", "zh-Hant" => "主題模式", "en" => "Theme Mode", "ja" => "テーマモード", "ko" => "테마 모드" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_theme_mode(app: app)
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::ThemeMode {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "主题模式", "zh-Hant" => "主題模式", "en" => "Theme Mode", "ja" => "テーマモード", "ko" => "테마 모드" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "主题模式", "zh-Hant" => "主題模式", "en" => "Theme Mode", "ja" => "テーマモード", "ko" => "테마 모드" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_seg_theme_mode(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_system_dynamic_color(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_system_dynamic_color,
            label: tr! {
                "zh-Hans" => "系统动态配色",
                "zh-Hant" => "系統動態配色",
                "en" => "System Dynamic Color",
                "ja" => "システム動的配色",
                "ko" => "시스템 동적 색상"
            },
            label_hidden: true,
            checked: app.preferences.use_system_dynamic_color,
        ) => app.set_use_system_dynamic_color(app.preferences.use_system_dynamic_color)
    }
}

#[component]
pub fn pref_row_system_dynamic_color(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::SystemDynamicColor {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! {
                                "zh-Hans" => "系统动态配色",
                                "zh-Hant" => "系統動態配色",
                                "en" => "System Dynamic Color",
                                "ja" => "システム動的配色",
                                "ko" => "시스템 동적 색상"
                            },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! {
                                "zh-Hans" => "系统动态配色",
                                "zh-Hant" => "系統動態配色",
                                "en" => "System Dynamic Color",
                                "ja" => "システム動的配色",
                                "ko" => "시스템 동적 색상"
                            },
                        )
                    }
                }
                Spacer
                pref_ctrl_system_dynamic_color(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::SystemDynamicColor {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! {
                                    "zh-Hans" => "系统动态配色",
                                    "zh-Hant" => "系統動態配色",
                                    "en" => "System Dynamic Color",
                                    "ja" => "システム動的配色",
                                    "ko" => "시스템 동적 색상"
                                },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "系统动态配色",
                                    "zh-Hant" => "系統動態配色",
                                    "en" => "System Dynamic Color",
                                    "ja" => "システム動的配色",
                                    "ko" => "시스템 동적 색상"
                                },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_system_dynamic_color(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_seg_dark_tone(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.dark_tone == DarkThemeTone::DeepGraphite {
                    Button(
                        id: pref_tone_deep_on,
                        label: tr! { "zh-Hans" => "深石墨", "zh-Hant" => "深石墨", "en" => "Deep Graphite", "ja" => "深黒", "ko" => "딥 그라파이트" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_tone_deep, width: 10, height: 10) {}
                            Text(content: tr! { "zh-Hans" => "深石墨", "zh-Hant" => "深石墨", "en" => "Deep Graphite", "ja" => "深黒", "ko" => "딥 그라파이트" }, lines: 1)
                        }
                    } => app.set_dark_theme_tone(DarkThemeTone::DeepGraphite)
                } else {
                    Button(
                        id: pref_tone_deep_off,
                        label: tr! { "zh-Hans" => "深石墨", "zh-Hant" => "深石墨", "en" => "Deep Graphite", "ja" => "深黒", "ko" => "딥 그라파이트" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_tone_deep, width: 10, height: 10) {}
                            Text(content: tr! { "zh-Hans" => "深石墨", "zh-Hant" => "深石墨", "en" => "Deep Graphite", "ja" => "深黒", "ko" => "딥 그라파이트" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_dark_theme_tone(DarkThemeTone::DeepGraphite)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.dark_tone == DarkThemeTone::BalancedGray {
                    Button(
                        id: pref_tone_bal_on,
                        label: tr! { "zh-Hans" => "均衡灰", "zh-Hant" => "均衡灰", "en" => "Balanced Gray", "ja" => "標準灰", "ko" => "균형 그레이" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_tone_bal, width: 10, height: 10) {}
                            Text(content: tr! { "zh-Hans" => "均衡灰", "zh-Hant" => "均衡灰", "en" => "Balanced Gray", "ja" => "標準灰", "ko" => "균형 그레이" }, lines: 1)
                        }
                    } => app.set_dark_theme_tone(DarkThemeTone::BalancedGray)
                } else {
                    Button(
                        id: pref_tone_bal_off,
                        label: tr! { "zh-Hans" => "均衡灰", "zh-Hant" => "均衡灰", "en" => "Balanced Gray", "ja" => "標準灰", "ko" => "균형 그레이" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_tone_bal, width: 10, height: 10) {}
                            Text(content: tr! { "zh-Hans" => "均衡灰", "zh-Hant" => "均衡灰", "en" => "Balanced Gray", "ja" => "標準灰", "ko" => "균형 그레이" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_dark_theme_tone(DarkThemeTone::BalancedGray)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.dark_tone == DarkThemeTone::SoftNeutral {
                    Button(
                        id: pref_tone_soft_on,
                        label: tr! { "zh-Hans" => "柔光灰", "zh-Hant" => "柔光灰", "en" => "Soft Neutral", "ja" => "柔光灰", "ko" => "소프트 그레이" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_tone_soft, width: 10, height: 10) {}
                            Text(content: tr! { "zh-Hans" => "柔光灰", "zh-Hant" => "柔光灰", "en" => "Soft Neutral", "ja" => "柔光灰", "ko" => "소프트 그레이" }, lines: 1)
                        }
                    } => app.set_dark_theme_tone(DarkThemeTone::SoftNeutral)
                } else {
                    Button(
                        id: pref_tone_soft_off,
                        label: tr! { "zh-Hans" => "柔光灰", "zh-Hant" => "柔光灰", "en" => "Soft Neutral", "ja" => "柔光灰", "ko" => "소프트 그레이" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_tone_soft, width: 10, height: 10) {}
                            Text(content: tr! { "zh-Hans" => "柔光灰", "zh-Hant" => "柔光灰", "en" => "Soft Neutral", "ja" => "柔光灰", "ko" => "소프트 그레이" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_dark_theme_tone(DarkThemeTone::SoftNeutral)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_dark_tone(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DarkThemeTone {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "深色明度预设", "zh-Hant" => "深色明度預設", "en" => "Dark Preset", "ja" => "ダーク明度", "ko" => "다크 명도 프리셋" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "深色明度预设", "zh-Hant" => "深色明度預設", "en" => "Dark Preset", "ja" => "ダーク明度", "ko" => "다크 명도 프리셋" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_dark_tone(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DarkThemeTone {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "深色明度预设", "zh-Hant" => "深色明度預設", "en" => "Dark Preset", "ja" => "ダーク明度", "ko" => "다크 명도 프리셋" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "深色明度预设", "zh-Hant" => "深色明度預設", "en" => "Dark Preset", "ja" => "ダーク明度", "ko" => "다크 명도 프리셋" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_dark_tone(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_dark_brightness(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_brightness_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_scrub_brightness,
                label: tr! {
                    "zh-Hans" => "深色界面亮度",
                    "zh-Hant" => "深色介面亮度",
                    "en" => "Dark Brightness",
                    "ja" => "ダーク UI 明度",
                    "ko" => "다크 UI 밝기"
                },
                value: draft.pref_brightness_draft,
                min: 0.0,
                max: 1.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_brightness_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: app.preferences.dark_brightness_track_pos, height: 20) {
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
                                    v: app.preferences.dark_brightness
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: app.preferences.dark_brightness_track_pos)
                    }
                }
            } => app.set_dark_brightness(draft.pref_brightness_draft)
        }
    }
}

#[component]
pub fn pref_row_dark_brightness(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DarkBrightness {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "深色界面亮度", "zh-Hant" => "深色介面亮度", "en" => "Dark Brightness", "ja" => "ダーク UI 明度", "ko" => "다크 UI 밝기" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "深色界面亮度", "zh-Hant" => "深色介面亮度", "en" => "Dark Brightness", "ja" => "ダーク UI 明度", "ko" => "다크 UI 밝기" },
                        )
                    }
                }
                pref_ctrl_dark_brightness(app: app)
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DarkBrightness {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "深色界面亮度", "zh-Hant" => "深色介面亮度", "en" => "Dark Brightness", "ja" => "ダーク UI 明度", "ko" => "다크 UI 밝기" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "深色界面亮度", "zh-Hant" => "深色介面亮度", "en" => "Dark Brightness", "ja" => "ダーク UI 明度", "ko" => "다크 UI 밝기" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_ctrl_dark_brightness(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_perf_hud(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_perf_hud,
            label: tr! {
                "zh-Hans" => "性能与笔迹延迟浮层",
                "zh-Hant" => "效能與筆跡延遲浮層",
                "en" => "Performance & Latency HUD",
                "ja" => "パフォーマンス表示",
                "ko" => "성능 및 지연 오버레이"
            },
            label_hidden: true,
            checked: app.canvas_controls.perf_overlay_enabled,
        ) => app.set_perf_overlay(app.canvas_controls.perf_overlay_enabled)
    }
}

#[component]
pub fn pref_row_perf_hud(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::PerfOverlay {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "性能与笔迹延迟浮层", "zh-Hant" => "效能與筆跡延遲浮層", "en" => "Performance & Latency HUD", "ja" => "パフォーマンス表示", "ko" => "성능 및 지연 오버레이" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "性能与笔迹延迟浮层", "zh-Hant" => "效能與筆跡延遲浮層", "en" => "Performance & Latency HUD", "ja" => "パフォーマンス表示", "ko" => "성능 및 지연 오버레이" },
                        )
                    }
                }
                Spacer
                pref_ctrl_perf_hud(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::PerfOverlay {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "性能与笔迹延迟浮层", "zh-Hant" => "效能與筆跡延遲浮層", "en" => "Performance & Latency HUD", "ja" => "パフォーマンス表示", "ko" => "성능 및 지연 오버레이" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "性能与笔迹延迟浮层", "zh-Hant" => "效能與筆跡延遲浮層", "en" => "Performance & Latency HUD", "ja" => "パフォーマンス表示", "ko" => "성능 및 지연 오버레이" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_perf_hud(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_plugins(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_open_plugins,
            label: tr! {
                "zh-Hans" => "打开插件管理",
                "zh-Hant" => "開啟外掛管理",
                "en" => "Open Plugin Manager",
                "ja" => "プラグイン管理を開く",
                "ko" => "플러그인 관리 열기"
            },
            icon: "assets/icons/plugin.svg",
            variant: sharp_btn,
        ) => app.open_dialog(DialogKind::PluginManager)
    }
}

#[component]
pub fn pref_row_plugins(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::PluginManager {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "扩展插件", "zh-Hant" => "擴充外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "扩展插件", "zh-Hant" => "擴充外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" },
                        )
                    }
                }
                pref_ctrl_plugins(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::PluginManager {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "扩展插件", "zh-Hant" => "擴充外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "扩展插件", "zh-Hant" => "擴充外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_plugins(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_onboarding(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_reopen_onboarding,
            label: tr! {
                "zh-Hans" => "重新打开引导",
                "zh-Hant" => "重新開啟引導",
                "en" => "Reopen Onboarding",
                "ja" => "ガイドを再度開く",
                "ko" => "안내 다시 열기"
            },
            variant: sharp_btn,
        ) => app.open_onboarding()
    }
}

#[component]
pub fn pref_row_onboarding(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Text(
                    content: tr! {
                        "zh-Hans" => "首次引导",
                        "zh-Hant" => "首次引導",
                        "en" => "Onboarding",
                        "ja" => "初回ガイド",
                        "ko" => "초기 안내"
                    },
                )
                pref_ctrl_onboarding(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "首次引导",
                            "zh-Hant" => "首次引導",
                            "en" => "Onboarding",
                            "ja" => "初回ガイド",
                            "ko" => "초기 안내"
                        },
                        lines: 1,
                    )
                }
                pref_ctrl_onboarding(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_ctrl_show_tooltips(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_show_tooltips,
            label: tr! {
                "zh-Hans" => "显示悬停提示",
                "zh-Hant" => "顯示懸停提示",
                "en" => "Show Hover Tooltips",
                "ja" => "ホバーツールチップを表示",
                "ko" => "호버 툴팁 표시"
            },
            label_hidden: true,
            checked: app.preferences.show_tooltips,
        ) => app.set_show_tooltips(app.preferences.show_tooltips)
    }
}

#[component]
pub fn pref_row_show_tooltips(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Row(gap: 10, padding_y: 8, align: center) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ShowTooltips {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! {
                                "zh-Hans" => "显示悬停提示",
                                "zh-Hant" => "顯示懸停提示",
                                "en" => "Show Hover Tooltips",
                                "ja" => "ホバーツールチップを表示",
                                "ko" => "호버 툴팁 표시"
                            },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! {
                                "zh-Hans" => "显示悬停提示",
                                "zh-Hant" => "顯示懸停提示",
                                "en" => "Show Hover Tooltips",
                                "ja" => "ホバーツールチップを表示",
                                "ko" => "호버 툴팁 표시"
                            },
                        )
                    }
                }
                Spacer
                pref_ctrl_show_tooltips(app: app)
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::ShowTooltips {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! {
                                    "zh-Hans" => "显示悬停提示",
                                    "zh-Hant" => "顯示懸停提示",
                                    "en" => "Show Hover Tooltips",
                                    "ja" => "ホバーツールチップを表示",
                                    "ko" => "호버 툴팁 표시"
                                },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "显示悬停提示",
                                    "zh-Hant" => "顯示懸停提示",
                                    "en" => "Show Hover Tooltips",
                                    "ja" => "ホバーツールチップを表示",
                                    "ko" => "호버 툴팁 표시"
                                },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_ctrl_show_tooltips(app: app)
                Spacer
            }
        }
    }
}

#[component]
pub fn pref_seg_optional_features(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if !app.features.streamline
                    && !app.features.virtual_pressure
                    && !app.features.palette_area
                    && !app.features.favorite_brushes_area
                    && !app.features.plugins
                {
                    Button(
                        id: pref_feat_minimal_on,
                        label: tr! { "zh-Hans" => "极简纯净", "zh-Hant" => "極簡純淨", "en" => "Minimal", "ja" => "ミニマル", "ko" => "미니멀" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.apply_optional_features_preset("minimal")
                } else {
                    Button(
                        id: pref_feat_minimal_off,
                        label: tr! { "zh-Hans" => "极简纯净", "zh-Hant" => "極簡純淨", "en" => "Minimal", "ja" => "ミニマル", "ko" => "미니멀" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.apply_optional_features_preset("minimal")
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.features.streamline
                    && !app.features.virtual_pressure
                    && app.features.palette_area
                    && app.features.favorite_brushes_area
                    && !app.features.plugins
                {
                    Button(
                        id: pref_feat_standard_on,
                        label: tr! { "zh-Hans" => "常规插画", "zh-Hant" => "常規插畫", "en" => "Standard", "ja" => "標準イラスト", "ko" => "표준 일러스트" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.apply_optional_features_preset("standard")
                } else {
                    Button(
                        id: pref_feat_standard_off,
                        label: tr! { "zh-Hans" => "常规插画", "zh-Hant" => "常規插畫", "en" => "Standard", "ja" => "標準イラスト", "ko" => "표준 일러스트" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.apply_optional_features_preset("standard")
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.features.streamline
                    && app.features.virtual_pressure
                    && app.features.palette_area
                    && app.features.favorite_brushes_area
                    && app.features.plugins
                {
                    Button(
                        id: pref_feat_all_on,
                        label: tr! { "zh-Hans" => "全部启用", "zh-Hant" => "全部啟用", "en" => "All Enabled", "ja" => "すべて有効", "ko" => "모두 켜기" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.apply_optional_features_preset("all")
                } else {
                    Button(
                        id: pref_feat_all_off,
                        label: tr! { "zh-Hans" => "全部启用", "zh-Hant" => "全部啟用", "en" => "All Enabled", "ja" => "すべて有効", "ko" => "모두 켜기" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.apply_optional_features_preset("all")
                }
            }
        }
    }
}

#[component]
pub fn pref_ctrl_feat_streamline(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_feat_streamline,
            label: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線補正", "ko" => "스트림라인" },
            label_hidden: true,
            checked: app.features.streamline,
        ) => app.set_optional_feature("streamline", app.features.streamline)
    }
}

#[component]
pub fn pref_ctrl_feat_virtual_pressure(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_feat_virtual_pressure,
            label: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
            label_hidden: true,
            checked: app.features.virtual_pressure,
        ) => app.set_optional_feature("virtual_pressure", app.features.virtual_pressure)
    }
}

#[component]
pub fn pref_ctrl_feat_palette_area(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_feat_palette_area,
            label: tr! { "zh-Hans" => "调色板区域", "zh-Hant" => "調色盤區域", "en" => "Palette Area", "ja" => "パレット領域", "ko" => "팔레트 영역" },
            label_hidden: true,
            checked: app.features.palette_area,
        ) => app.set_optional_feature("palette_area", app.features.palette_area)
    }
}

#[component]
pub fn pref_ctrl_feat_favorite_brushes(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_feat_favorite_brushes,
            label: tr! { "zh-Hans" => "常用笔刷区域", "zh-Hant" => "常用筆刷區域", "en" => "Favorite Brushes", "ja" => "常用ブラシ領域", "ko" => "자주 쓰는 브러시 영역" },
            label_hidden: true,
            checked: app.features.favorite_brushes_area,
        ) => app.set_optional_feature("favorite_brushes_area", app.features.favorite_brushes_area)
    }
}

#[component]
pub fn pref_ctrl_feat_plugins(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_feat_plugins,
            label: tr! { "zh-Hans" => "插件功能", "zh-Hant" => "外掛功能", "en" => "Plugins", "ja" => "プラグイン機能", "ko" => "플러그인 기능" },
            label_hidden: true,
            checked: app.features.plugins,
        ) => app.set_optional_feature("plugins", app.features.plugins)
    }
}

#[component]
pub fn pref_optional_feature_switches(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            if compact {
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線補正", "ko" => "스트림라인" },
                    )
                    Spacer
                    pref_ctrl_feat_streamline(app: app)
                }
                Divider
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                    )
                    Spacer
                    pref_ctrl_feat_virtual_pressure(app: app)
                }
                Divider
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "调色板区域", "zh-Hant" => "調色盤區域", "en" => "Palette Area", "ja" => "パレット領域", "ko" => "팔레트 영역" },
                    )
                    Spacer
                    pref_ctrl_feat_palette_area(app: app)
                }
                Divider
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "常用笔刷区域", "zh-Hant" => "常用筆刷區域", "en" => "Favorite Brushes", "ja" => "常用ブラシ領域", "ko" => "자주 쓰는 브러시 영역" },
                    )
                    Spacer
                    pref_ctrl_feat_favorite_brushes(app: app)
                }
                Divider
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "插件功能", "zh-Hant" => "外掛功能", "en" => "Plugins", "ja" => "プラグイン機能", "ko" => "플러그인 기능" },
                    )
                    Spacer
                    pref_ctrl_feat_plugins(app: app)
                }
            } else {
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線補正", "ko" => "스트림라인" },
                            lines: 1,
                        )
                    }
                    pref_ctrl_feat_streamline(app: app)
                    Spacer
                }
                Divider
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                            lines: 1,
                        )
                    }
                    pref_ctrl_feat_virtual_pressure(app: app)
                    Spacer
                }
                Divider
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! { "zh-Hans" => "调色板区域", "zh-Hant" => "調色盤區域", "en" => "Palette Area", "ja" => "パレット領域", "ko" => "팔레트 영역" },
                            lines: 1,
                        )
                    }
                    pref_ctrl_feat_palette_area(app: app)
                    Spacer
                }
                Divider
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! { "zh-Hans" => "常用笔刷区域", "zh-Hant" => "常用筆刷區域", "en" => "Favorite Brushes", "ja" => "常用ブラシ領域", "ko" => "자주 쓰는 브러시 영역" },
                            lines: 1,
                        )
                    }
                    pref_ctrl_feat_favorite_brushes(app: app)
                    Spacer
                }
                Divider
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! { "zh-Hans" => "插件功能", "zh-Hant" => "外掛功能", "en" => "Plugins", "ja" => "プラグイン機能", "ko" => "플러그인 기능" },
                            lines: 1,
                        )
                    }
                    pref_ctrl_feat_plugins(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn pref_section_optional_features(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "可选功能",
                        "zh-Hant" => "可選功能",
                        "en" => "Optional Features",
                        "ja" => "オプション機能",
                        "ko" => "선택 기능"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider

            // 3-tier quick presets (`极简纯净` / `常规插画` / `全部启用`)
            if compact {
                Column(gap: 6, padding_y: 8) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "快选方案",
                            "zh-Hant" => "快選方案",
                            "en" => "Quick Presets",
                            "ja" => "プリセット",
                            "ko" => "빠른 프리셋"
                        },
                    )
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        pref_seg_optional_features(app: app)
                    }
                }
            } else {
                Column(gap: 0, padding_y: 8) {
                    Flow(gap: 16) {
                        Stack(width: 156, align: leading) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "快选方案",
                                    "zh-Hant" => "快選方案",
                                    "en" => "Quick Presets",
                                    "ja" => "プリセット",
                                    "ko" => "빠른 프리셋"
                                },
                                lines: 1,
                            )
                        }
                        pref_seg_optional_features(app: app)
                        Spacer
                    }
                }
            }
            Divider

            pref_optional_feature_switches(app: app, compact: compact)
        }
    }
}

#[component]
pub fn pref_seg_exit_confirm_mode(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.exit_confirm_mode == ExitConfirmMode::Never {
                    Button(
                        id: pref_exit_confirm_never_on,
                        label: tr! { "zh-Hans" => "不询问", "zh-Hant" => "不詢問", "en" => "Never", "ja" => "確認しない", "ko" => "묻지 않음" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_exit_confirm_mode(ExitConfirmMode::Never)
                } else {
                    Button(
                        id: pref_exit_confirm_never_off,
                        label: tr! { "zh-Hans" => "不询问", "zh-Hant" => "不詢問", "en" => "Never", "ja" => "確認しない", "ko" => "묻지 않음" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_exit_confirm_mode(ExitConfirmMode::Never)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.exit_confirm_mode == ExitConfirmMode::CurrentCanvas {
                    Button(
                        id: pref_exit_confirm_cur_on,
                        label: tr! { "zh-Hans" => "当前画布未保存时", "zh-Hant" => "目前畫布未儲存時", "en" => "Current Canvas", "ja" => "現在のキャンバス", "ko" => "현재 캔버스" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
                } else {
                    Button(
                        id: pref_exit_confirm_cur_off,
                        label: tr! { "zh-Hans" => "当前画布未保存时", "zh-Hant" => "目前畫布未儲存時", "en" => "Current Canvas", "ja" => "現在のキャンバス", "ko" => "현재 캔버스" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.exit_confirm_mode == ExitConfirmMode::AllCanvases {
                    Button(
                        id: pref_exit_confirm_all_on,
                        label: tr! { "zh-Hans" => "所有画布未保存时", "zh-Hant" => "所有畫布未儲存時", "en" => "All Canvases", "ja" => "すべてのキャンバス", "ko" => "모든 캔버스" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_exit_confirm_mode(ExitConfirmMode::AllCanvases)
                } else {
                    Button(
                        id: pref_exit_confirm_all_off,
                        label: tr! { "zh-Hans" => "所有画布未保存时", "zh-Hant" => "所有畫布未儲存時", "en" => "All Canvases", "ja" => "すべてのキャンバス", "ko" => "모든 캔버스" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_exit_confirm_mode(ExitConfirmMode::AllCanvases)
                }
            }
        }
    }
}

/// Tab 1: General (Language, Theme Mode, Dark Luminance Preset, Dark Brightness Scrub, Exit Confirm, Optional Features, Onboarding, Perf HUD, Plugins).
#[component]
pub fn pref_row_exit_confirm_mode(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ExitConfirmMode {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! {
                                "zh-Hans" => "退出时未保存询问",
                                "zh-Hant" => "退出時未儲存詢問",
                                "en" => "Unsaved Exit Prompt",
                                "ja" => "終了時の未保存確認",
                                "ko" => "종료 시 미저장 확인"
                            },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! {
                                "zh-Hans" => "退出时未保存询问",
                                "zh-Hant" => "退出時未儲存詢問",
                                "en" => "Unsaved Exit Prompt",
                                "ja" => "終了時の未保存確認",
                                "ko" => "종료 시 미저장 확인"
                            },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_exit_confirm_mode(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::ExitConfirmMode {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "退出时未保存询问",
                                        "zh-Hant" => "退出時未儲存詢問",
                                        "en" => "Unsaved Exit Prompt",
                                        "ja" => "終了時の未保存確認",
                                        "ko" => "종료 시 미저장 확인"
                                    },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "退出时未保存询问",
                                        "zh-Hant" => "退出時未儲存詢問",
                                        "en" => "Unsaved Exit Prompt",
                                        "ja" => "終了時の未保存確認",
                                        "ko" => "종료 시 미저장 확인"
                                    },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_exit_confirm_mode(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
pub fn preferences_general_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "语言与外观",
                        "zh-Hant" => "語言與外觀",
                        "en" => "Language & Appearance",
                        "ja" => "言語と外観",
                        "ko" => "언어 및 외관"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_language(app: app, compact: compact)
            Divider
            pref_row_theme_mode(app: app, compact: compact)
            Divider
            pref_row_system_dynamic_color(app: app, compact: compact)
            if !app.preferences.use_system_dynamic_color {
                Divider
                pref_row_dark_tone(app: app, compact: compact)
                Divider
                pref_row_dark_brightness(app: app, compact: compact)
            }

            Stack(height: 10) {}
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "应用行为",
                        "zh-Hant" => "應用行為",
                        "en" => "App Behavior",
                        "ja" => "アプリ動作",
                        "ko" => "앱 동작"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_exit_confirm_mode(app: app, compact: compact)
            Divider
            pref_row_show_tooltips(app: app, compact: compact)

            Stack(height: 10) {}
            pref_section_optional_features(app: app, compact: compact)

            Stack(height: 10) {}
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "性能与扩展",
                        "zh-Hant" => "效能與擴充",
                        "en" => "Performance & Extensions",
                        "ja" => "パフォーマンスと拡張",
                        "ko" => "성능 및 확장"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_perf_hud(app: app, compact: compact)
            Divider
            pref_row_onboarding(app: app, compact: compact)
            if app.features.plugins {
                Divider
                pref_row_plugins(app: app, compact: compact)
            }
        }
    }
}
