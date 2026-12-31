//! Preferences modal shell, shared scrub/swatch widgets, compact top nav, and directory sidebar.

use super::{
    preferences_brush_stylus_tab, preferences_brush_stylus_tab_props, preferences_canvas_tab,
    preferences_canvas_tab_props, preferences_general_tab, preferences_general_tab_props,
    preferences_runtime_logs_tab, preferences_runtime_logs_tab_props, preferences_search_results,
    preferences_search_results_props, preferences_shortcuts_tab, preferences_shortcuts_tab_props,
    preferences_storage_tab, preferences_storage_tab_props, preferences_toolbar_tab,
    preferences_toolbar_tab_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, AppThemeMode, PreferencesTab};

/// Pure-Bern darkroom precision scale track (`256×6`) for normalized `f64` position (`0.0..=254.0`).
/// Zero native controls nested inside: `pos` maps directly to fill width and 2px accent needle.
#[component]
pub fn pref_scrub_track(pos: f64) -> impl View {
    ui! {
        Stack(width: 256, height: 6) {
            Canvas(width: 256, height: 6) {
                Shape(kind: rect, fill: surface.canvas)
                Shape(kind: rect, x: 0, y: 0, width: 256, height: 1, fill: control.border, opacity: 0.45)
                Shape(kind: rect, x: 16, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 32, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 48, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 64, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 80, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 96, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 112, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 128, y: 1, width: 1, height: 5, fill: text.secondary, opacity: 0.90)
                Shape(kind: rect, x: 144, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 160, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 176, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 192, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 208, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 224, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
                Shape(kind: rect, x: 240, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.55)
            }
            Positioned(x: 0, y: 1, width: pos, height: 5) {
                Canvas {
                    Shape(kind: rect, fill: text.secondary, fade: left)
                }
            }
            Positioned(x: pos, y: 0, width: 2, height: 6) {
                Canvas {
                    Shape(kind: rect, fill: accent)
                }
            }
        }
    }
}

/// 2×2 checkerboard swatch representing transparent canvas background (`12×12`).
#[component]
pub fn pref_checker_swatch() -> impl View {
    ui! {
        Stack(variant: pref_checker_frame, width: 12, height: 12) {
            Column(gap: 0, width: 10, height: 10) {
                Row(gap: 0, width: 10, height: 5) {
                    Stack(variant: pref_checker_dark, width: 5, height: 5) {}
                    Stack(width: 5, height: 5) {}
                }
                Row(gap: 0, width: 10, height: 5) {
                    Stack(width: 5, height: 5) {}
                    Stack(variant: pref_checker_dark, width: 5, height: 5) {}
                }
            }
        }
    }
}

/// Preferences modal (Direction 1: Darkroom Blueprint — left directory + right engineering form,
/// live item-level global search, embedded 50/50 dual pressure workbench, no top-right close X button).
#[component]
pub fn preferences_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 940, height: 660) {
            Stack(variant: pref_modal_shell) {
                // Keep precision scrub drafts synchronized with live engine state while idle.
                if !draft.pref_brightness_active {
                    Watch(value: app.preferences.dark_brightness) => draft.pref_brightness_draft.set(app.preferences.dark_brightness)
                }
                if !draft.pref_gamma_active {
                    Watch(value: app.tools.stylus_pressure_curve) => draft.pref_gamma_draft.set(app.tools.stylus_pressure_curve)
                }
                if !draft.pref_width_active {
                    Watch(value: app.preferences.default_new_width_track_pos) => draft.pref_width_draft.set(app.preferences.default_new_width_track_pos)
                }
                if !draft.pref_height_active {
                    Watch(value: app.preferences.default_new_height_track_pos) => draft.pref_height_draft.set(app.preferences.default_new_height_track_pos)
                }
                if !draft.pref_history_active {
                    Watch(value: app.preferences.history_limit_track_pos) => draft.pref_history_draft.set(app.preferences.history_limit_track_pos)
                }
                if !draft.pref_autosave_active {
                    Watch(value: app.preferences.autosave_threshold_track_pos) => draft.pref_autosave_draft.set(app.preferences.autosave_threshold_track_pos)
                }

                Column(gap: 0) {
                    // 38px Top Title Bar (no top-right close X button; quick dark/light toggle only)
                    Stack(variant: pref_header_bar, height: 38) {
                        Row(gap: 8, padding_x: 14, padding_y: 0, height: 38, align: center) {
                            Label(
                                title: tr! {
                                    "zh-Hans" => "偏好设置",
                                    "zh-Hant" => "偏好設定",
                                    "en" => "Preferences",
                                    "ja" => "環境設定",
                                    "ko" => "환경설정"
                                },
                                icon: "assets/icons/brand_mark.svg",
                                style: headline,
                            )
                            Spacer
                            match app.preferences.theme {
                                AppThemeMode::Light => {
                                    IconButton(
                                        id: pref_quick_theme_dark,
                                        icon: "assets/icons/moon.svg",
                                        font_size: 14,
                                        height: 26,
                                        prominence: plain,
                                        variant: sharp_tool,
                                        label: tr! {
                                            "zh-Hans" => "切换深色模式",
                                            "zh-Hant" => "切換深色模式",
                                            "en" => "Switch to Dark Mode",
                                            "ja" => "ダークモードに切替",
                                            "ko" => "다크 모드로 전환"
                                        },
                                    ) => app.set_theme_mode(AppThemeMode::Dark)
                                }
                                AppThemeMode::Dark => {
                                    IconButton(
                                        id: pref_quick_theme_light,
                                        icon: "assets/icons/sun.svg",
                                        font_size: 14,
                                        height: 26,
                                        prominence: plain,
                                        variant: sharp_tool,
                                        label: tr! {
                                            "zh-Hans" => "切换浅色模式",
                                            "zh-Hant" => "切換淺色模式",
                                            "en" => "Switch to Light Mode",
                                            "ja" => "ライトモードに切替",
                                            "ko" => "라이트 모드로 전환"
                                        },
                                    ) => app.set_theme_mode(AppThemeMode::Light)
                                }
                                AppThemeMode::System => {
                                    IconButton(
                                        id: pref_quick_theme_sys_light,
                                        icon: "assets/icons/sun.svg",
                                        font_size: 14,
                                        height: 26,
                                        prominence: plain,
                                        variant: sharp_tool,
                                        label: tr! {
                                            "zh-Hans" => "切换浅色模式",
                                            "zh-Hant" => "切換淺色模式",
                                            "en" => "Switch to Light Mode",
                                            "ja" => "ライトモードに切替",
                                            "ko" => "라이트 모드로 전환"
                                        },
                                    ) => app.set_theme_mode(AppThemeMode::Light)
                                }
                            }
                        }
                    }

                    Divider

                    // Middle Body: Adaptive expanded (left 196px sidebar + right form) vs compact (top search/tabs + single-column form)
                    Adaptive(id: pref_layout) {
                        Layout(size: expanded) {
                            preferences_expanded_body(app: app)
                        }
                        Layout(size: compact) {
                            preferences_compact_body(app: app)
                        }
                    }

                    Divider

                    // 44px Fixed Footer Action Bar
                    Stack(variant: pref_footer_bar, height: 44) {
                        if window.compact {
                            Row(gap: 6, padding_x: 10, padding_y: 0, height: 44, align: center) {
                                pref_btn_reset_def(app: app)
                                Spacer
                                pref_btn_cancel(app: app)
                                pref_btn_done(app: app)
                            }
                        } else {
                            Row(gap: 8, padding_x: 14, padding_y: 0, height: 44, align: center) {
                                pref_btn_reset_def(app: app)
                                Spacer
                                pref_btn_cancel(app: app)
                                pref_btn_done(app: app)
                            }
                        }
                    }
                }
            }
        } => app.cancel_preferences()
    }
}

#[component]
pub fn pref_btn_reset_def(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_reset_def,
            label: tr! {
                "zh-Hans" => "恢复默认设置",
                "zh-Hant" => "恢復預設設定",
                "en" => "Reset Defaults",
                "ja" => "初期設定に戻す",
                "ko" => "기본값으로 재설정"
            },
            role: destructive,
            variant: pref_danger_btn,
        ) => app.reset_preferences_to_default()
    }
}

#[component]
pub fn pref_btn_cancel(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_cancel,
            label: tr! {
                "zh-Hans" => "取消",
                "zh-Hant" => "取消",
                "en" => "Cancel",
                "ja" => "キャンセル",
                "ko" => "취소"
            },
            role: cancel,
            variant: sharp_btn,
        ) => app.cancel_preferences()
    }
}

#[component]
pub fn pref_btn_done(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_done,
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
}

#[component]
pub fn preferences_body_stream(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if app.preferences.search_active {
            preferences_search_results(app: app, compact: compact)
        } else {
            match app.preferences.active_tab {
                PreferencesTab::General => {
                    preferences_general_tab(app: app, compact: compact)
                }
                PreferencesTab::Canvas => {
                    preferences_canvas_tab(app: app, compact: compact)
                }
                PreferencesTab::BrushStylus => {
                    preferences_brush_stylus_tab(app: app, compact: compact)
                }
                PreferencesTab::Toolbar => {
                    if compact {
                        preferences_toolbar_tab(app: app, compact: true)
                    }
                }
                PreferencesTab::Shortcuts => {
                    preferences_shortcuts_tab(app: app, compact: compact)
                }
                PreferencesTab::StorageDiagnostics => {
                    preferences_storage_tab(app: app, compact: compact)
                }
                PreferencesTab::RuntimeLogs => {
                    if compact {
                        preferences_runtime_logs_tab(app: app, compact: true)
                    }
                }
            }
        }
    }
}

#[component]
pub fn preferences_expanded_body(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, align: top) {
            preferences_sidebar(app: app)

            Divider

            Stack(variant: pref_content_bg) {
                if !app.preferences.search_active
                    && app.preferences.active_tab == PreferencesTab::RuntimeLogs
                {
                    preferences_runtime_logs_tab(app: app, compact: false)
                } else if !app.preferences.search_active
                    && app.preferences.active_tab == PreferencesTab::Toolbar
                {
                    preferences_toolbar_tab(app: app, compact: false)
                } else {
                    ScrollView {
                        if window.medium {
                            Column(gap: 0, padding_x: 16, padding_y: 14) {
                                preferences_body_stream(app: app, compact: false)
                            }
                        } else {
                            Column(gap: 0, padding_x: 24, padding_y: 18) {
                                preferences_body_stream(app: app, compact: false)
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn preferences_compact_body(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            preferences_compact_top_nav(app: app)

            Divider

            Stack(variant: pref_content_bg) {
                ScrollView {
                    Column(gap: 0, padding_x: 14, padding_y: 12) {
                        preferences_body_stream(app: app, compact: true)
                    }
                }
            }
        }
    }
}

/// Compact portrait top navigation: full-width search bar + horizontally scrollable 6-tab strip.
/// Split into independent child `#[component]`s to avoid SwiftUI deep generic nesting on iPadOS.
#[component]
pub fn preferences_compact_top_nav(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_sidebar_bg) {
            Column(gap: 0) {
                Row(gap: 6, padding_x: 10, padding_y: 8, align: center) {
                    TextInput(
                        id: pref_global_search,
                        label: tr! {
                            "zh-Hans" => "搜索设置",
                            "zh-Hant" => "搜尋設定",
                            "en" => "Search Settings",
                            "ja" => "設定を検索",
                            "ko" => "설정 검색"
                        },
                        label_hidden: true,
                        current: app.preferences.search_query,
                        prompt: tr! {
                            "zh-Hans" => "搜索设置项或快捷键…",
                            "zh-Hant" => "搜尋設定項或快捷鍵…",
                            "en" => "Search settings or keys…",
                            "ja" => "設定項目・キーを検索…",
                            "ko" => "설정 항목 또는 키 검색…"
                        },
                    ) => app.set_preferences_search_query(app.preferences.search_query)
                    if app.preferences.search_active {
                        Button(
                            id: pref_search_clear,
                            label: tr! {
                                "zh-Hans" => "清除",
                                "zh-Hant" => "清除",
                                "en" => "Clear",
                                "ja" => "クリア",
                                "ko" => "지우기"
                            },
                            height: 26,
                            variant: sharp_micro,
                        ) => app.set_preferences_search_query("")
                    }
                }
                if !app.preferences.search_active {
                    Divider
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 2, padding_x: 8, padding_y: 4, align: center) {
                            pref_compact_tab_general(app: app)
                            pref_compact_tab_canvas(app: app)
                            pref_compact_tab_brush(app: app)
                            pref_compact_tab_toolbar(app: app)
                            pref_compact_tab_shortcuts(app: app)
                            pref_compact_tab_storage(app: app)
                            pref_compact_tab_logs(app: app)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_general(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::General {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_general_on,
                        label: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                                icon: "assets/icons/sliders.svg",
                                color: selection.foreground,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::General)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_general_off,
                        label: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                                icon: "assets/icons/sliders.svg",
                                color: text.secondary,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::General)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_canvas(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::Canvas {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_canvas_on,
                        label: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                                icon: "assets/icons/pixel_grid.svg",
                                color: selection.foreground,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::Canvas)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_canvas_off,
                        label: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                                icon: "assets/icons/pixel_grid.svg",
                                color: text.secondary,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::Canvas)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_brush(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::BrushStylus {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_brush_on,
                        label: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                                icon: "assets/icons/tool_pen.svg",
                                color: selection.foreground,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::BrushStylus)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_brush_off,
                        label: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                                icon: "assets/icons/tool_pen.svg",
                                color: text.secondary,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::BrushStylus)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_toolbar(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::Toolbar {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_toolbar_on,
                        label: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                                icon: "assets/icons/sidebar_right.svg",
                                color: selection.foreground,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::Toolbar)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_toolbar_off,
                        label: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                                icon: "assets/icons/sidebar_right.svg",
                                color: text.secondary,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::Toolbar)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_shortcuts(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::Shortcuts {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_shortcuts_on,
                        label: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                                icon: "assets/icons/keyboard.svg",
                                color: selection.foreground,
                            )
                            if app.preferences.shortcut_conflict != "" {
                                Stack(variant: action_rec_dot, width: 6, height: 6) {}
                            }
                        }
                    } => app.set_preferences_tab(PreferencesTab::Shortcuts)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_shortcuts_off,
                        label: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                                icon: "assets/icons/keyboard.svg",
                                color: text.secondary,
                            )
                            if app.preferences.shortcut_conflict != "" {
                                Stack(variant: action_rec_dot, width: 6, height: 6) {}
                            }
                        }
                    } => app.set_preferences_tab(PreferencesTab::Shortcuts)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_storage(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::StorageDiagnostics {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_storage_on,
                        label: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                                icon: "assets/icons/archive.svg",
                                color: selection.foreground,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::StorageDiagnostics)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_storage_off,
                        label: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                                icon: "assets/icons/archive.svg",
                                color: text.secondary,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::StorageDiagnostics)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

#[component]
pub fn pref_compact_tab_logs(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::RuntimeLogs {
            Stack(variant: pref_nav_row_active, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_logs_on,
                        label: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                        height: 30,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                                icon: "list.bullet.rectangle",
                                color: selection.foreground,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::RuntimeLogs)
                    Stack(variant: active_accent_line, width: 28, height: 2) {}
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, height: 32) {
                Column(gap: 0, align: center) {
                    Button(
                        id: pref_nav_logs_off,
                        label: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                        height: 30,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, padding_y: 0, height: 30, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                                icon: "list.bullet.rectangle",
                                color: text.secondary,
                            )
                        }
                    } => app.set_preferences_tab(PreferencesTab::RuntimeLogs)
                    Stack(width: 28, height: 2) {}
                }
            }
        }
    }
}

/// Left 196px directory sidebar with live global item search, 6 ordered categories, and version badge.
/// Each nav item and the search list are split into child `#[component]`s so SwiftUI does not build
/// a single deeply nested generic view type that overflows iPadOS's 1 MB main-thread stack.
#[component]
pub fn preferences_sidebar(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_sidebar_bg, width: 196) {
            Column(gap: 0, width: 196) {
                // Global settings search field (live engine-backed multi-token search)
                Row(gap: 6, padding: 10, width: 196, align: center) {
                    TextInput(
                        id: pref_global_search,
                        label: tr! {
                            "zh-Hans" => "搜索设置",
                            "zh-Hant" => "搜尋設定",
                            "en" => "Search Settings",
                            "ja" => "設定を検索",
                            "ko" => "설정 검색"
                        },
                        label_hidden: true,
                        current: app.preferences.search_query,
                        prompt: tr! {
                            "zh-Hans" => "搜索设置项或快捷键…",
                            "zh-Hant" => "搜尋設定項或快捷鍵…",
                            "en" => "Search settings or keys…",
                            "ja" => "設定項目・キーを検索…",
                            "ko" => "설정 항목 또는 키 검색…"
                        },
                    ) => app.set_preferences_search_query(app.preferences.search_query)
                }

                Divider

                if app.preferences.search_active {
                    preferences_sidebar_search_list(app: app)
                } else {
                    preferences_sidebar_nav_list(app: app)
                }

                Spacer
                Divider

                // Subtle monochrome version badge
                Row(padding_x: 14, padding_y: 8, width: 196, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "MisaRin2 0.8.0",
                            "zh-Hant" => "MisaRin2 0.8.0",
                            "en" => "MisaRin2 0.8.0",
                            "ja" => "MisaRin2 0.8.0",
                            "ko" => "MisaRin2 0.8.0"
                        },
                        style: code,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
            }
        }
    }
}

#[component]
pub fn preferences_sidebar_search_list(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 196) {
            Row(gap: 4, padding_x: 10, padding_y: 5, width: 196, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "{n} 项匹配",
                        "zh-Hant" => "{n} 項相符",
                        "en" => "{n} matches",
                        "ja" => "{n} 件一致",
                        "ko" => "{n}개 일치";
                        n: app.preferences.search_hit_count
                    },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Button(
                    id: pref_search_clear,
                    label: tr! {
                        "zh-Hans" => "清除",
                        "zh-Hant" => "清除",
                        "en" => "Clear",
                        "ja" => "クリア",
                        "ko" => "지우기"
                    },
                    height: 22,
                    prominence: plain,
                    variant: bare_tab_idle,
                ) => app.set_preferences_search_query("")
            }

            Stack(width: 196) {
                ScrollView(indicators: hidden) {
                    Column(gap: 2, padding_x: 6, padding_y: 4, width: 196) {
                        ForEach(items: app.preferences.search_hits, key: id) |hit| {
                            Button(
                                id: pref_search_hit,
                                label: hit.title,
                                width: fill,
                                variant: pref_search_hit_btn,
                            ) {
                                Column(gap: 1, padding_x: 8, padding_y: 5, width: 184, align: leading) {
                                    Text(content: hit.title, lines: 1)
                                    Text(
                                        content: hit.category_label,
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            } => app.reveal_preference_item(hit.id)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn preferences_sidebar_nav_list(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, padding_y: 6, width: 196) {
            pref_nav_tab_general(app: app)
            pref_nav_tab_canvas(app: app)
            pref_nav_tab_brush(app: app)
            pref_nav_tab_toolbar(app: app)
            pref_nav_tab_shortcuts(app: app)
            pref_nav_tab_storage(app: app)
            pref_nav_tab_logs(app: app)
        }
    }
}

#[component]
pub fn pref_nav_tab_general(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::General {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_general_on,
                        label: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                                icon: "assets/icons/sliders.svg",
                                color: selection.foreground,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::General)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_general_off,
                        label: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "常规", "zh-Hant" => "一般", "en" => "General", "ja" => "一般", "ko" => "일반" },
                                icon: "assets/icons/sliders.svg",
                                color: text.secondary,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::General)
                }
            }
        }
    }
}

#[component]
pub fn pref_nav_tab_canvas(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::Canvas {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_canvas_on,
                        label: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                                icon: "assets/icons/pixel_grid.svg",
                                color: selection.foreground,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::Canvas)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_canvas_off,
                        label: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                                icon: "assets/icons/pixel_grid.svg",
                                color: text.secondary,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::Canvas)
                }
            }
        }
    }
}

#[component]
pub fn pref_nav_tab_brush(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::BrushStylus {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_brush_on,
                        label: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                                icon: "assets/icons/tool_pen.svg",
                                color: selection.foreground,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::BrushStylus)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_brush_off,
                        label: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "笔刷与压感", "zh-Hant" => "筆刷與壓感", "en" => "Brush & Stylus", "ja" => "ブラシ・筆圧", "ko" => "브러시 및 필압" },
                                icon: "assets/icons/tool_pen.svg",
                                color: text.secondary,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::BrushStylus)
                }
            }
        }
    }
}

#[component]
pub fn pref_nav_tab_toolbar(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::Toolbar {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_toolbar_on,
                        label: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                                icon: "assets/icons/sidebar_right.svg",
                                color: selection.foreground,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::Toolbar)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_toolbar_off,
                        label: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "工具栏", "zh-Hant" => "工具列", "en" => "Toolbar", "ja" => "ツールバー", "ko" => "도구 모음" },
                                icon: "assets/icons/sidebar_right.svg",
                                color: text.secondary,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::Toolbar)
                }
            }
        }
    }
}

#[component]
pub fn pref_nav_tab_shortcuts(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::Shortcuts {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_shortcuts_on,
                        label: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                                icon: "assets/icons/keyboard.svg",
                                color: selection.foreground,
                            )
                            Spacer
                            if app.preferences.shortcut_conflict != "" {
                                Stack(variant: action_rec_dot, width: 6, height: 6) {}
                            }
                        }
                    } => app.set_preferences_tab(PreferencesTab::Shortcuts)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_shortcuts_off,
                        label: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "快捷键", "zh-Hant" => "快捷鍵", "en" => "Shortcuts", "ja" => "ショートカット", "ko" => "단축키" },
                                icon: "assets/icons/keyboard.svg",
                                color: text.secondary,
                            )
                            Spacer
                            if app.preferences.shortcut_conflict != "" {
                                Stack(variant: action_rec_dot, width: 6, height: 6) {}
                            }
                        }
                    } => app.set_preferences_tab(PreferencesTab::Shortcuts)
                }
            }
        }
    }
}

#[component]
pub fn pref_nav_tab_storage(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::StorageDiagnostics {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_storage_on,
                        label: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                                icon: "assets/icons/archive.svg",
                                color: selection.foreground,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::StorageDiagnostics)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_storage_off,
                        label: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "存储与诊断", "zh-Hant" => "儲存與診斷", "en" => "Storage & Diagnostics", "ja" => "ストレージ・診断", "ko" => "저장소 및 진단" },
                                icon: "assets/icons/archive.svg",
                                color: text.secondary,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::StorageDiagnostics)
                }
            }
        }
    }
}

#[component]
pub fn pref_nav_tab_logs(app: misarin::Client) -> impl View {
    ui! {
        if app.preferences.active_tab == PreferencesTab::RuntimeLogs {
            Stack(variant: pref_nav_row_active, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(variant: active_accent_line, width: 2, height: 34) {}
                    Button(
                        id: pref_nav_logs_on,
                        label: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_active,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                                icon: "list.bullet.rectangle",
                                color: selection.foreground,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::RuntimeLogs)
                }
            }
        } else {
            Stack(variant: pref_nav_row_idle, width: 196, height: 34) {
                Row(gap: 0, width: 196, height: 34, align: center) {
                    Stack(width: 2, height: 34) {}
                    Button(
                        id: pref_nav_logs_off,
                        label: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                        width: fill,
                        height: 34,
                        variant: pref_nav_btn_idle,
                    ) {
                        Row(gap: 10, padding_x: 12, padding_y: 0, width: 194, height: 34, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                                icon: "list.bullet.rectangle",
                                color: text.secondary,
                            )
                            Spacer
                        }
                    } => app.set_preferences_tab(PreferencesTab::RuntimeLogs)
                }
            }
        }
    }
}
