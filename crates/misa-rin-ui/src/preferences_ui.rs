//! Preferences modal (Darkroom Blueprint):
//! - Left 196px directory sidebar with live item-level search across all 23 setting items + 45 shortcuts
//! - Right 743px form stream: renders live interactive matched controls during search, or the active tab
//! - Reusable concrete setting row components with focus highlighting when revealed from search.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, AppThemeMode, BrushDragBinding, CanvasFilterMode, DarkThemeTone, DialogKind,
    ExitConfirmMode, PreferenceItemId, PreferencesTab, RuntimeLogLevel, ShortcutPreset,
    TimelapseResolution, TouchActionBarMode, WorkspaceLayout,
};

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
fn pref_btn_reset_def(app: misarin::Client) -> impl View {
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
fn pref_btn_cancel(app: misarin::Client) -> impl View {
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
fn pref_btn_done(app: misarin::Client) -> impl View {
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
fn preferences_body_stream(app: misarin::Client, compact: bool) -> impl View {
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
fn preferences_expanded_body(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 0, align: top) {
            preferences_sidebar(app: app)

            Divider

            Stack(variant: pref_content_bg) {
                if !app.preferences.search_active
                    && app.preferences.active_tab == PreferencesTab::RuntimeLogs
                {
                    preferences_runtime_logs_tab(app: app, compact: false)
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
fn preferences_compact_body(app: misarin::Client) -> impl View {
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
fn preferences_compact_top_nav(app: misarin::Client) -> impl View {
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
fn pref_compact_tab_general(app: misarin::Client) -> impl View {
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
fn pref_compact_tab_canvas(app: misarin::Client) -> impl View {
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
fn pref_compact_tab_brush(app: misarin::Client) -> impl View {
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
fn pref_compact_tab_shortcuts(app: misarin::Client) -> impl View {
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
fn pref_compact_tab_storage(app: misarin::Client) -> impl View {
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
fn pref_compact_tab_logs(app: misarin::Client) -> impl View {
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
                            "zh-Hans" => "MisaRin2 0.7.4",
                            "zh-Hant" => "MisaRin2 0.7.4",
                            "en" => "MisaRin2 0.7.4",
                            "ja" => "MisaRin2 0.7.4",
                            "ko" => "MisaRin2 0.7.4"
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
fn preferences_sidebar_search_list(app: misarin::Client) -> impl View {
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
fn preferences_sidebar_nav_list(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, padding_y: 6, width: 196) {
            pref_nav_tab_general(app: app)
            pref_nav_tab_canvas(app: app)
            pref_nav_tab_brush(app: app)
            pref_nav_tab_shortcuts(app: app)
            pref_nav_tab_storage(app: app)
            pref_nav_tab_logs(app: app)
        }
    }
}

#[component]
fn pref_nav_tab_general(app: misarin::Client) -> impl View {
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
fn pref_nav_tab_canvas(app: misarin::Client) -> impl View {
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
fn pref_nav_tab_brush(app: misarin::Client) -> impl View {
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
fn pref_nav_tab_shortcuts(app: misarin::Client) -> impl View {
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
fn pref_nav_tab_storage(app: misarin::Client) -> impl View {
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
fn pref_nav_tab_logs(app: misarin::Client) -> impl View {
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

/// Live right-pane search results: renders actual interactive controls for matched concrete setting items
/// and directly editable shortcut rows.
#[component]
pub fn preferences_search_results(
    app: misarin::Client,
    compact: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 0) {
            if app.preferences.search_hit_count == 0 {
                Column(gap: 12, padding_y: 72, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "未找到与 “{q}” 匹配的设置项",
                            "zh-Hant" => "找不到與「{q}」相符的設定項",
                            "en" => "No settings matching \"{q}\"",
                            "ja" => "「{q}」に一致する設定項目はありません",
                            "ko" => "\"{q}\"와 일치하는 설정 항목이 없습니다";
                            q: app.preferences.search_query
                        },
                        emphasis: secondary,
                    )
                    Button(
                        id: pref_search_empty_clear,
                        label: tr! {
                            "zh-Hans" => "清除搜索",
                            "zh-Hant" => "清除搜尋",
                            "en" => "Clear Search",
                            "ja" => "検索をクリア",
                            "ko" => "검색 지우기"
                        },
                        variant: sharp_btn,
                    ) => app.set_preferences_search_query("")
                }
            } else {
                Row(gap: 10, padding_y: 6, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "搜索结果 · {n} 项",
                            "zh-Hant" => "搜尋結果 · {n} 項",
                            "en" => "Search Results · {n}",
                            "ja" => "検索結果 · {n} 件",
                            "ko" => "검색 결과 · {n}개";
                            n: app.preferences.search_hit_count
                        },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: pref_search_right_clear,
                        label: tr! {
                            "zh-Hans" => "清除搜索",
                            "zh-Hant" => "清除搜尋",
                            "en" => "Clear",
                            "ja" => "クリア",
                            "ko" => "지우기"
                        },
                        height: 24,
                        variant: sharp_micro,
                    ) => app.set_preferences_search_query("")
                }
                Divider

                ForEach(items: app.preferences.search_setting_hits, key: id) |hit| {
                    Column(gap: 0) {
                        if hit.show_section_header {
                            Row(gap: 8, padding_y: 4, align: center) {
                                Text(
                                    content: hit.category_label,
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Button(
                                    id: pref_search_locate,
                                    label: tr! {
                                        "zh-Hans" => "定位",
                                        "zh-Hant" => "定位",
                                        "en" => "Locate",
                                        "ja" => "場所を表示",
                                        "ko" => "위치 보기"
                                    },
                                    height: 22,
                                    prominence: plain,
                                    variant: pref_search_locate_btn,
                                ) => app.reveal_preference_item(hit.id)
                            }
                        }

                        match hit.item {
                            PreferenceItemId::InterfaceLanguage => { pref_row_language(app: app, compact: compact) }
                            PreferenceItemId::ThemeMode => { pref_row_theme_mode(app: app, compact: compact) }
                            PreferenceItemId::SystemDynamicColor => {
                                pref_row_system_dynamic_color(app: app, compact: compact)
                            }
                            PreferenceItemId::DarkThemeTone => {
                                if !app.preferences.use_system_dynamic_color {
                                    pref_row_dark_tone(app: app, compact: compact)
                                }
                            }
                            PreferenceItemId::DarkBrightness => {
                                if !app.preferences.use_system_dynamic_color {
                                    pref_row_dark_brightness(app: app, compact: compact)
                                }
                            }
                            PreferenceItemId::ExitConfirmMode => { pref_row_exit_confirm_mode(app: app, compact: compact) }
                            PreferenceItemId::ShowTooltips => { pref_row_show_tooltips(app: app, compact: compact) }
                            PreferenceItemId::PerfOverlay => { pref_row_perf_hud(app: app, compact: compact) }
                            PreferenceItemId::PluginManager => {
                                if app.features.plugins {
                                    pref_row_plugins(app: app, compact: compact)
                                }
                            }
                            PreferenceItemId::CanvasPresets => { pref_row_canvas_presets(app: app, compact: compact) }
                            PreferenceItemId::DefaultCanvasWidth => { pref_row_canvas_width(app: app, compact: compact) }
                            PreferenceItemId::DefaultCanvasHeight => { pref_row_canvas_height(app: app, compact: compact) }
                            PreferenceItemId::DefaultCanvasBackground => { pref_row_canvas_bg(app: app, compact: compact) }
                            PreferenceItemId::CanvasFilterMode => { pref_row_canvas_filter(app: app, compact: compact) }
                            PreferenceItemId::PressureLab => { pref_row_pressure_lab(app: app) }
                            PreferenceItemId::PressureCurveGamma => { pref_row_pressure_gamma(app: app, compact: compact) }
                            PreferenceItemId::EnablePressure => { pref_row_enable_pressure(app: app, compact: compact) }
                            PreferenceItemId::BrushCursorFollowsPressure => { pref_row_brush_cursor_follows_pressure(app: app, compact: compact) }
                            PreferenceItemId::FingerTouchDrawing => { pref_row_touch_drawing(app: app, compact: compact) }
                            PreferenceItemId::BlockUiTouchWhileDrawing => { pref_row_block_ui_touch_while_drawing(app: app, compact: compact) }
                            PreferenceItemId::TouchActionBar => { pref_row_touch_action_bar(app: app, compact: compact) }
                            PreferenceItemId::SimulatePressure => { pref_row_simulate_pressure(app: app, compact: compact) }
                            PreferenceItemId::CustomBrushTip => { pref_row_custom_tip(app: app, compact: compact) }
                            PreferenceItemId::BrushDragResize => { pref_row_brush_drag(app: app, compact: compact) }
                            PreferenceItemId::ShortcutProfileActions => { pref_row_shortcut_profile_actions(app: app, compact: compact) }
                            PreferenceItemId::UndoHistoryLimit => { pref_row_history_limit(app: app, compact: compact) }
                            PreferenceItemId::AutosaveCleanupThreshold => { pref_row_autosave_threshold(app: app, compact: compact) }
                            PreferenceItemId::AutosaveStorageUsage => { pref_row_autosave_usage(app: app, compact: compact) }
                            PreferenceItemId::StylusDiagnostics => { pref_row_stylus_diagnostics(app: app, compact: compact) }
                            PreferenceItemId::RenderDiagnostics => { pref_row_render_diagnostics(app: app, compact: compact) }
                            PreferenceItemId::RuntimeLogs => { pref_row_runtime_logs_entry(app: app, compact: compact) }
                            PreferenceItemId::None => {}
                            PreferenceItemId::ShortcutCommand => {}
                        }
                        Divider
                    }
                }

                if app.preferences.search_shortcut_count > 0 {
                    Stack(height: 10) {}
                    Row(gap: 8, padding_y: 6, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "快捷键",
                                "zh-Hant" => "快捷鍵",
                                "en" => "Shortcuts",
                                "ja" => "ショートカット",
                                "ko" => "단축키"
                            },
                            style: caption,
                            bold: true,
                            lines: 1,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "{n} 项",
                                "zh-Hant" => "{n} 項",
                                "en" => "{n}",
                                "ja" => "{n} 件",
                                "ko" => "{n}개";
                                n: app.preferences.search_shortcut_count
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Button(
                            id: pref_search_open_shortcuts,
                            label: tr! {
                                "zh-Hans" => "打开全部快捷键",
                                "zh-Hant" => "開啟全部快捷鍵",
                                "en" => "All Shortcuts",
                                "ja" => "すべて表示",
                                "ko" => "전체 단축키"
                            },
                            height: 22,
                            prominence: plain,
                            variant: pref_search_locate_btn,
                        ) => app.set_preferences_tab(PreferencesTab::Shortcuts)
                    }

                    if app.preferences.shortcut_conflict != "" {
                        pref_shortcut_conflict_banner(app: app, compact: compact)
                        Stack(height: 8) {}
                    }

                    if compact {
                        pref_search_shortcuts_table_compact(app: app)
                    } else {
                        pref_search_shortcuts_table_wide(app: app)
                    }
                }
            }
        }
    }
}

#[component]
fn pref_search_shortcuts_table_compact(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame) {
            Column(gap: 0) {
                ForEach(items: app.preferences.search_shortcut_entries, key: id) |entry| {
                    Column(gap: 6, padding_x: 10, padding_y: 7) {
                        Text(content: entry.label)
                        Row(gap: 6, align: center) {
                            Spacer
                            ShortcutInput(
                                id: pref_search_key_entry,
                                label: entry.label,
                                label_hidden: true,
                                current: entry.keys,
                                prompt: tr! {
                                    "zh-Hans" => "按下组合键…",
                                    "zh-Hant" => "按下組合鍵…",
                                    "en" => "Press keys…",
                                    "ja" => "キーを入力…",
                                    "ko" => "단축키 입력…"
                                },
                                empty: tr! {
                                    "zh-Hans" => "未分配",
                                    "zh-Hant" => "未指派",
                                    "en" => "Unassigned",
                                    "ja" => "未割り当て",
                                    "ko" => "미할당"
                                },
                            ) => app.set_shortcut(entry.id, entry.keys)
                            if entry.modified {
                                Button(
                                    id: pref_search_restore_key,
                                    label: tr! {
                                        "zh-Hans" => "还原",
                                        "zh-Hant" => "還原",
                                        "en" => "Reset",
                                        "ja" => "戻す",
                                        "ko" => "복원"
                                    },
                                    height: 24,
                                    variant: sharp_micro,
                                ) => app.set_shortcut(entry.id, entry.default_keys)
                            }
                        }
                    }
                    Divider
                }
            }
        }
    }
}

#[component]
fn pref_search_shortcuts_table_wide(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame) {
            Column(gap: 0) {
                ForEach(items: app.preferences.search_shortcut_entries, key: id) |entry| {
                    Row(gap: 8, padding_x: 10, padding_y: 5, align: center) {
                        Text(content: entry.label, lines: 1)
                        Spacer
                        ShortcutInput(
                            id: pref_search_key_entry,
                            label: entry.label,
                            label_hidden: true,
                            current: entry.keys,
                            prompt: tr! {
                                "zh-Hans" => "按下组合键…",
                                "zh-Hant" => "按下組合鍵…",
                                "en" => "Press keys…",
                                "ja" => "キーを入力…",
                                "ko" => "단축키 입력…"
                            },
                            empty: tr! {
                                "zh-Hans" => "未分配",
                                "zh-Hant" => "未指派",
                                "en" => "Unassigned",
                                "ja" => "未割り当て",
                                "ko" => "미할당"
                            },
                        ) => app.set_shortcut(entry.id, entry.keys)
                        if entry.modified {
                            Button(
                                id: pref_search_restore_key,
                                label: tr! {
                                    "zh-Hans" => "还原",
                                    "zh-Hant" => "還原",
                                    "en" => "Reset",
                                    "ja" => "戻す",
                                    "ko" => "복원"
                                },
                                height: 24,
                                variant: sharp_micro,
                            ) => app.set_shortcut(entry.id, entry.default_keys)
                        }
                    }
                    Divider
                }
            }
        }
    }
}

// =============================================================================
// Reusable Concrete Setting Rows — Tab 1: General
// =============================================================================

#[component]
fn pref_ctrl_language() -> impl View {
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
fn pref_seg_theme_mode(app: misarin::Client) -> impl View {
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
fn pref_ctrl_system_dynamic_color(app: misarin::Client) -> impl View {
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
fn pref_seg_dark_tone(app: misarin::Client) -> impl View {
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
fn pref_ctrl_dark_brightness(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
fn pref_ctrl_perf_hud(app: misarin::Client) -> impl View {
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
fn pref_ctrl_plugins(app: misarin::Client) -> impl View {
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
fn pref_ctrl_onboarding(app: misarin::Client) -> impl View {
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
fn pref_ctrl_show_tooltips(app: misarin::Client) -> impl View {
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
fn pref_seg_optional_features(app: misarin::Client) -> impl View {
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
fn pref_ctrl_feat_streamline(app: misarin::Client) -> impl View {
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
fn pref_ctrl_feat_virtual_pressure(app: misarin::Client) -> impl View {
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
fn pref_ctrl_feat_palette_area(app: misarin::Client) -> impl View {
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
fn pref_ctrl_feat_favorite_brushes(app: misarin::Client) -> impl View {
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
fn pref_ctrl_feat_plugins(app: misarin::Client) -> impl View {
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
fn pref_optional_feature_switches(app: misarin::Client, compact: bool) -> impl View {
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
fn pref_seg_exit_confirm_mode(app: misarin::Client) -> impl View {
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

// =============================================================================
// Reusable Concrete Setting Rows — Tab 2: Canvas
// =============================================================================

#[component]
fn pref_seg_canvas_presets(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.default_new_width == 1920 && app.preferences.default_new_height == 1080 {
                    Button(
                        id: pref_cvs_1080_on,
                        label: tr! { "zh-Hans" => "1920×1080", "zh-Hant" => "1920×1080", "en" => "1920×1080", "ja" => "1920×1080", "ko" => "1920×1080" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(1920, 1080, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_1080_off,
                        label: tr! { "zh-Hans" => "1920×1080", "zh-Hant" => "1920×1080", "en" => "1920×1080", "ja" => "1920×1080", "ko" => "1920×1080" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(1920, 1080, app.preferences.default_new_bg_argb)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.default_new_width == 2480 && app.preferences.default_new_height == 3508 {
                    Button(
                        id: pref_cvs_a4_on,
                        label: tr! { "zh-Hans" => "2480×3508", "zh-Hant" => "2480×3508", "en" => "2480×3508", "ja" => "2480×3508", "ko" => "2480×3508" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(2480, 3508, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_a4_off,
                        label: tr! { "zh-Hans" => "2480×3508", "zh-Hant" => "2480×3508", "en" => "2480×3508", "ja" => "2480×3508", "ko" => "2480×3508" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(2480, 3508, app.preferences.default_new_bg_argb)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.default_new_width == 2048 && app.preferences.default_new_height == 2048 {
                    Button(
                        id: pref_cvs_sq_on,
                        label: tr! { "zh-Hans" => "2048×2048", "zh-Hant" => "2048×2048", "en" => "2048×2048", "ja" => "2048×2048", "ko" => "2048×2048" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(2048, 2048, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_sq_off,
                        label: tr! { "zh-Hans" => "2048×2048", "zh-Hant" => "2048×2048", "en" => "2048×2048", "ja" => "2048×2048", "ko" => "2048×2048" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(2048, 2048, app.preferences.default_new_bg_argb)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.default_new_width == 3840 && app.preferences.default_new_height == 2160 {
                    Button(
                        id: pref_cvs_4k_on,
                        label: tr! { "zh-Hans" => "3840×2160", "zh-Hant" => "3840×2160", "en" => "3840×2160", "ja" => "3840×2160", "ko" => "3840×2160" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_default_new_canvas(3840, 2160, app.preferences.default_new_bg_argb)
                } else {
                    Button(
                        id: pref_cvs_4k_off,
                        label: tr! { "zh-Hans" => "3840×2160", "zh-Hant" => "3840×2160", "en" => "3840×2160", "ja" => "3840×2160", "ko" => "3840×2160" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_default_new_canvas(3840, 2160, app.preferences.default_new_bg_argb)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_canvas_presets(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::CanvasPresets {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_canvas_presets(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::CanvasPresets {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "常用画幅", "zh-Hant" => "常用畫幅", "en" => "Common Presets", "ja" => "定番サイズ", "ko" => "자주 쓰는 규격" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_canvas_presets(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_canvas_width_track(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_width_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_def_w_track,
                label: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                value: draft.pref_width_draft,
                min: 0.0,
                max: 254.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_width_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: draft.pref_width_draft, height: 20) {
                        Canvas {
                            Shape(kind: rect, fill: accent, opacity: 0.14)
                        }
                    }
                    Column(gap: 0, width: 258, height: 26, align: center) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, width: 258, height: 18, align: center) {
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{v} px",
                                    "zh-Hant" => "{v} px",
                                    "en" => "{v} px",
                                    "ja" => "{v} px",
                                    "ko" => "{v} px";
                                    v: app.preferences.default_new_width
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: draft.pref_width_draft)
                    }
                }
            } => app.set_default_new_width_track_pos(draft.pref_width_draft)
        }
    }
}

#[component]
fn pref_ctrl_canvas_width_input(app: misarin::Client) -> impl View {
    ui! {
        NumberInput(
            id: pref_def_w,
            label: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
            label_hidden: true,
            current: app.preferences.default_new_width,
            min: 1,
            max: 16000,
            step: 64,
            precision: 0,
        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
    }
}

#[component]
pub fn pref_row_canvas_width(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasWidth {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                        )
                    }
                }
                Flow(gap: 8) {
                    pref_ctrl_canvas_width_track(app: app)
                    pref_ctrl_canvas_width_input(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasWidth {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    Row(gap: 16, align: center) {
                        pref_ctrl_canvas_width_track(app: app)
                        pref_ctrl_canvas_width_input(app: app)
                    }
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_canvas_height_track(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_height_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_def_h_track,
                label: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                value: draft.pref_height_draft,
                min: 0.0,
                max: 254.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_height_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: draft.pref_height_draft, height: 20) {
                        Canvas {
                            Shape(kind: rect, fill: accent, opacity: 0.14)
                        }
                    }
                    Column(gap: 0, width: 258, height: 26, align: center) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, width: 258, height: 18, align: center) {
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{v} px",
                                    "zh-Hant" => "{v} px",
                                    "en" => "{v} px",
                                    "ja" => "{v} px",
                                    "ko" => "{v} px";
                                    v: app.preferences.default_new_height
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: draft.pref_height_draft)
                    }
                }
            } => app.set_default_new_height_track_pos(draft.pref_height_draft)
        }
    }
}

#[component]
fn pref_ctrl_canvas_height_input(app: misarin::Client) -> impl View {
    ui! {
        NumberInput(
            id: pref_def_h,
            label: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
            label_hidden: true,
            current: app.preferences.default_new_height,
            min: 1,
            max: 16000,
            step: 64,
            precision: 0,
        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
    }
}

#[component]
pub fn pref_row_canvas_height(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasHeight {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                        )
                    }
                }
                Flow(gap: 8) {
                    pref_ctrl_canvas_height_track(app: app)
                    pref_ctrl_canvas_height_input(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasHeight {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    Row(gap: 16, align: center) {
                        pref_ctrl_canvas_height_track(app: app)
                        pref_ctrl_canvas_height_input(app: app)
                    }
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_seg_canvas_bg(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.default_new_bg_argb == 4294967295 {
                    Button(
                        id: pref_bg_white_on,
                        label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_white, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4294967295)
                } else {
                    Button(
                        id: pref_bg_white_off,
                        label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_white, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4294967295)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}

                if app.preferences.default_new_bg_argb == 0 {
                    Button(
                        id: pref_bg_trans_on,
                        label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            pref_checker_swatch()
                            Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 0)
                } else {
                    Button(
                        id: pref_bg_trans_off,
                        label: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            pref_checker_swatch()
                            Text(content: tr! { "zh-Hans" => "透明", "zh-Hant" => "透明", "en" => "Transparent", "ja" => "透明", "ko" => "투명" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 0)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}

                if app.preferences.default_new_bg_argb == 4286611584
                    || app.preferences.default_new_bg_argb == 4292401368
                {
                    Button(
                        id: pref_bg_gray_on,
                        label: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_gray, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4286611584)
                } else {
                    Button(
                        id: pref_bg_gray_off,
                        label: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_gray, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Gray", "ja" => "グレー", "ko" => "회색" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4286611584)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}

                if app.preferences.default_new_bg_argb == 4280821800 {
                    Button(
                        id: pref_bg_dark_on,
                        label: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" },
                        height: 26,
                        variant: pref_seg_active,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_dark, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" }, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4280821800)
                } else {
                    Button(
                        id: pref_bg_dark_off,
                        label: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" },
                        height: 26,
                        variant: pref_seg_idle,
                    ) {
                        Row(gap: 6, padding_x: 10, height: 26, align: center) {
                            Stack(variant: pref_swatch_dark, width: 12, height: 12) {}
                            Text(content: tr! { "zh-Hans" => "暗灰", "zh-Hant" => "暗灰", "en" => "Dark Gray", "ja" => "濃灰", "ko" => "어두운 회색" }, emphasis: secondary, lines: 1)
                        }
                    } => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, 4280821800)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_canvas_bg(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasBackground {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_canvas_bg(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::DefaultCanvasBackground {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "默认背景", "zh-Hant" => "預設背景", "en" => "Default Background", "ja" => "既定の背景", "ko" => "기본 배경" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_canvas_bg(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_seg_canvas_filter(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.canvas_filter_mode == CanvasFilterMode::Smart {
                    Button(
                        id: pref_filter_smart_on,
                        label: tr! { "zh-Hans" => "智能", "zh-Hant" => "智慧", "en" => "Smart", "ja" => "スマート", "ko" => "스마트" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smart)
                } else {
                    Button(
                        id: pref_filter_smart_off,
                        label: tr! { "zh-Hans" => "智能", "zh-Hant" => "智慧", "en" => "Smart", "ja" => "スマート", "ko" => "스마트" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smart)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.canvas_filter_mode == CanvasFilterMode::Smooth {
                    Button(
                        id: pref_filter_smooth_on,
                        label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "부드럽게" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smooth)
                } else {
                    Button(
                        id: pref_filter_smooth_off,
                        label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "부드럽게" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Smooth)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.canvas_filter_mode == CanvasFilterMode::Nearest {
                    Button(
                        id: pref_filter_nearest_on,
                        label: tr! { "zh-Hans" => "最邻近", "zh-Hant" => "最鄰近", "en" => "Nearest", "ja" => "ニアレスト", "ko" => "최근접" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Nearest)
                } else {
                    Button(
                        id: pref_filter_nearest_off,
                        label: tr! { "zh-Hans" => "最邻近", "zh-Hant" => "最鄰近", "en" => "Nearest", "ja" => "ニアレスト", "ko" => "최근접" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_canvas_filter_mode(CanvasFilterMode::Nearest)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_canvas_filter(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::CanvasFilterMode {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_canvas_filter(app: app)
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::CanvasFilterMode {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間モード", "ko" => "스케일링 필터" },
                                lines: 1,
                            )
                        }
                    }
                }
                pref_seg_canvas_filter(app: app)
                Spacer
            }
        }
    }
}

/// Tab 2: Canvas (4 quick presets, Width/Height scrub tracks + exact NumberInput, 4 background swatches, scaling filter).
#[component]
pub fn preferences_canvas_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "默认新建画布",
                        "zh-Hant" => "預設新建畫布",
                        "en" => "Default New Canvas",
                        "ja" => "新規キャンバス既定値",
                        "ko" => "기본 새 캔버스"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_canvas_presets(app: app, compact: compact)
            Divider
            pref_row_canvas_width(app: app, compact: compact)
            Divider
            pref_row_canvas_height(app: app, compact: compact)

            Stack(height: 10) {}
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "画布与渲染",
                        "zh-Hant" => "畫布與渲染",
                        "en" => "Canvas & Rendering",
                        "ja" => "キャンバスと描画",
                        "ko" => "캔버스 및 렌더링"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_canvas_bg(app: app, compact: compact)
            Divider
            pref_row_canvas_filter(app: app, compact: compact)
        }
    }
}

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
                    swiftui: "native/pressure_lab.swiftui.swift",
                    winui3: "native/pressure_lab.winui3.cpp",
                    compose: "native/pressure_lab.compose.kt",
                    gtk: "native/pressure_lab.gtk.rs",
                    gpui: "native/pressure_lab.gpui.rs",
                    qt: "native/pressure_lab.qt.cpp",
                    web: "native/pressure_lab.web.js",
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
fn pref_ctrl_pressure_gamma(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
fn pref_ctrl_enable_pressure(app: misarin::Client) -> impl View {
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
fn pref_ctrl_brush_cursor_follows_pressure(app: misarin::Client) -> impl View {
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
fn pref_ctrl_touch_drawing(app: misarin::Client) -> impl View {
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
fn pref_ctrl_block_ui_touch_while_drawing(app: misarin::Client) -> impl View {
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
fn pref_seg_touch_action_bar(app: misarin::Client) -> impl View {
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
fn pref_ctrl_sim_pressure(app: misarin::Client) -> impl View {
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
fn pref_ctrl_enable_vpress_mod(app: misarin::Client) -> impl View {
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
fn pref_ctrl_custom_tip(#[session] draft: StudioDraft) -> impl View {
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

// =============================================================================
// Reusable Concrete Setting Rows — Tab 4: Shortcuts
// =============================================================================

#[component]
fn pref_seg_brush_drag(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.brush_drag == BrushDragBinding::PrimaryAlt {
                    Button(
                        id: pref_drag_prim_on,
                        label: app.preferences.brush_drag_primary_label,
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_brush_drag(BrushDragBinding::PrimaryAlt)
                } else {
                    Button(
                        id: pref_drag_prim_off,
                        label: app.preferences.brush_drag_primary_label,
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_brush_drag(BrushDragBinding::PrimaryAlt)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.brush_drag == BrushDragBinding::ShiftAlt {
                    Button(
                        id: pref_drag_shift_on,
                        label: app.preferences.brush_drag_shift_label,
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_brush_drag(BrushDragBinding::ShiftAlt)
                } else {
                    Button(
                        id: pref_drag_shift_off,
                        label: app.preferences.brush_drag_shift_label,
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_brush_drag(BrushDragBinding::ShiftAlt)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.brush_drag == BrushDragBinding::Disabled {
                    Button(
                        id: pref_drag_dis_on,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_brush_drag(BrushDragBinding::Disabled)
                } else {
                    Button(
                        id: pref_drag_dis_off,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_brush_drag(BrushDragBinding::Disabled)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_brush_drag(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::BrushDragResize {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                        )
                    }
                }
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_brush_drag(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::BrushDragResize {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "画布拖动调笔刷", "zh-Hant" => "畫布拖曳調筆刷", "en" => "Canvas Brush Resize", "ja" => "ドラッグでブラシサイズ", "ko" => "캔버스 드래그 브러시 조절" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_seg_brush_drag(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_keys_import_row(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_import_row,
            label: tr! { "zh-Hans" => "导入方案", "zh-Hant" => "匯入配置", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
            pick: draft.import_shortcut_profile,
            files: ".json",
            variant: sharp_btn,
        ) => draft.shortcut_import_trigger.add(1)
    }
}

#[component]
fn pref_ctrl_keys_export_row(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_export_row,
            label: tr! { "zh-Hans" => "导出方案", "zh-Hant" => "匯出配置", "en" => "Export", "ja" => "書出", "ko" => "내보내기" },
            save: draft.shortcut_profile_path,
            suggested_name: tr! {
                "zh-Hans" => "MisaRin2-keymap.json",
                "zh-Hant" => "MisaRin2-keymap.json",
                "en" => "MisaRin2-keymap.json",
                "ja" => "MisaRin2-keymap.json",
                "ko" => "MisaRin2-keymap.json"
            },
            variant: sharp_btn,
        ) => app.export_shortcuts(draft.shortcut_profile_path)
    }
}

#[component]
fn pref_ctrl_keys_reset_row(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_keys_reset_row,
            label: tr! { "zh-Hans" => "恢复默认", "zh-Hant" => "恢復預設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" },
            variant: pref_danger_btn,
        ) => app.reset_shortcuts()
    }
}

#[component]
pub fn pref_row_shortcut_profile_actions(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                        )
                    }
                }
                Flow(gap: 6) {
                    pref_ctrl_keys_import_row()
                    pref_ctrl_keys_export_row(app: app)
                    pref_ctrl_keys_reset_row(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "快捷键方案", "zh-Hant" => "快捷鍵配置", "en" => "Shortcut Profile", "ja" => "ショートカット設定", "ko" => "단축키 프로필" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    Row(gap: 8, align: center) {
                        pref_ctrl_keys_import_row()
                        pref_ctrl_keys_export_row(app: app)
                        pref_ctrl_keys_reset_row(app: app)
                    }
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_key_reassign(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_key_reassign,
            label: tr! {
                "zh-Hans" => "改分配给当前命令",
                "zh-Hant" => "改指派給目前命令",
                "en" => "Reassign",
                "ja" => "再割り当て",
                "ko" => "다시 할당"
            },
            variant: sharp_btn,
        ) => app.reassign_shortcut()
    }
}

#[component]
pub fn pref_shortcut_conflict_banner(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Stack(variant: pref_conflict_banner) {
            if compact {
                Column(gap: 6, padding_x: 10, padding_y: 8, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "快捷键已占用：{v}",
                            "zh-Hant" => "快捷鍵已佔用：{v}",
                            "en" => "Shortcut in use: {v}",
                            "ja" => "使用中のキー：{v}",
                            "ko" => "이미 사용 중: {v}";
                            v: app.preferences.shortcut_conflict
                        },
                        color: status.error,
                    )
                    if app.preferences.can_reassign_shortcut {
                        pref_ctrl_key_reassign(app: app)
                    }
                }
            } else {
                Row(gap: 8, padding_x: 10, padding_y: 6, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "快捷键已占用：{v}",
                            "zh-Hant" => "快捷鍵已佔用：{v}",
                            "en" => "Shortcut in use: {v}",
                            "ja" => "使用中のキー：{v}",
                            "ko" => "이미 사용 중: {v}";
                            v: app.preferences.shortcut_conflict
                        },
                        color: status.error,
                    )
                    Spacer
                    if app.preferences.can_reassign_shortcut {
                        pref_ctrl_key_reassign(app: app)
                    }
                }
            }
        }
    }
}

#[component]
fn pref_seg_workspace_layout(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.panels.layout == WorkspaceLayout::Floating {
                    Button(
                        id: pref_ws_flt_on,
                        label: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_workspace_layout(WorkspaceLayout::Floating)
                } else {
                    Button(
                        id: pref_ws_flt_off,
                        label: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_workspace_layout(WorkspaceLayout::Floating)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.panels.layout == WorkspaceLayout::Sai2 {
                    Button(
                        id: pref_ws_sai2_on,
                        label: tr! { "zh-Hans" => "SAI2", "zh-Hant" => "SAI2", "en" => "SAI2", "ja" => "SAI2", "ko" => "SAI2" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                } else {
                    Button(
                        id: pref_ws_sai2_off,
                        label: tr! { "zh-Hans" => "SAI2", "zh-Hant" => "SAI2", "en" => "SAI2", "ja" => "SAI2", "ko" => "SAI2" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.panels.layout == WorkspaceLayout::Csp {
                    Button(
                        id: pref_ws_csp_on,
                        label: tr! { "zh-Hans" => "CSP", "zh-Hant" => "CSP", "en" => "CSP", "ja" => "CSP", "ko" => "CSP" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_workspace_layout(WorkspaceLayout::Csp)
                } else {
                    Button(
                        id: pref_ws_csp_off,
                        label: tr! { "zh-Hans" => "CSP", "zh-Hant" => "CSP", "en" => "CSP", "ja" => "CSP", "ko" => "CSP" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_workspace_layout(WorkspaceLayout::Csp)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_workspace_layout(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Text(
                    content: tr! {
                        "zh-Hans" => "工作区布局",
                        "zh-Hant" => "工作區版面",
                        "en" => "Workspace Layout",
                        "ja" => "ワークスペース",
                        "ko" => "작업 영역 레이아웃"
                    },
                )
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_workspace_layout(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "工作区布局",
                                "zh-Hant" => "工作區版面",
                                "en" => "Workspace Layout",
                                "ja" => "ワークスペース",
                                "ko" => "작업 영역 레이아웃"
                            },
                            lines: 1,
                        )
                    }
                    pref_seg_workspace_layout(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_seg_shortcut_preset(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.shortcut_preset == ShortcutPreset::Photoshop {
                    Button(
                        id: pref_ksp_ps_on,
                        label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                } else {
                    Button(
                        id: pref_ksp_ps_off,
                        label: tr! { "zh-Hans" => "Photoshop", "zh-Hant" => "Photoshop", "en" => "Photoshop", "ja" => "Photoshop", "ko" => "Photoshop" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::Photoshop)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.shortcut_preset == ShortcutPreset::ClipStudioPaint {
                    Button(
                        id: pref_ksp_csp_on,
                        label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                } else {
                    Button(
                        id: pref_ksp_csp_off,
                        label: tr! { "zh-Hans" => "Clip Studio Paint", "zh-Hant" => "Clip Studio Paint", "en" => "Clip Studio Paint", "ja" => "Clip Studio Paint", "ko" => "Clip Studio Paint" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.shortcut_preset == ShortcutPreset::Sai2 {
                    Button(
                        id: pref_ksp_sai2_on,
                        label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::Sai2)
                } else {
                    Button(
                        id: pref_ksp_sai2_off,
                        label: tr! { "zh-Hans" => "PaintTool SAI 2", "zh-Hant" => "PaintTool SAI 2", "en" => "PaintTool SAI 2", "ja" => "PaintTool SAI 2", "ko" => "PaintTool SAI 2" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::Sai2)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.shortcut_preset == ShortcutPreset::Krita {
                    Button(
                        id: pref_ksp_krita_on,
                        label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_shortcut_preset(ShortcutPreset::Krita)
                } else {
                    Button(
                        id: pref_ksp_krita_off,
                        label: tr! { "zh-Hans" => "Krita", "zh-Hant" => "Krita", "en" => "Krita", "ja" => "Krita", "ko" => "Krita" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_shortcut_preset(ShortcutPreset::Krita)
                }
            }
        }
    }
}

#[component]
pub fn pref_row_shortcut_preset(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Text(
                    content: tr! {
                        "zh-Hans" => "快捷键方案",
                        "zh-Hant" => "快捷鍵方案",
                        "en" => "Shortcut Scheme",
                        "ja" => "ショートカット方式",
                        "ko" => "단축키 프리셋"
                    },
                )
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    pref_seg_shortcut_preset(app: app)
                }
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "快捷键方案",
                                "zh-Hant" => "快捷鍵方案",
                                "en" => "Shortcut Scheme",
                                "ja" => "ショートカット方式",
                                "ko" => "단축키 프리셋"
                            },
                            lines: 1,
                        )
                    }
                    pref_seg_shortcut_preset(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_key_search(app: misarin::Client) -> impl View {
    ui! {
        TextInput(
            id: pref_key_search,
            label: tr! {
                "zh-Hans" => "搜索命令",
                "zh-Hant" => "搜尋命令",
                "en" => "Search Commands",
                "ja" => "コマンドを検索",
                "ko" => "명령 검색"
            },
            label_hidden: true,
            current: app.preferences.shortcut_query,
            prompt: tr! {
                "zh-Hans" => "过滤命令或按键…",
                "zh-Hant" => "過濾命令或按鍵…",
                "en" => "Filter commands or keys…",
                "ja" => "コマンドやキーを絞り込み…",
                "ko" => "명령 또는 키 필터링…"
            },
        ) => app.set_shortcut_query(app.preferences.shortcut_query)
    }
}

#[component]
fn pref_ctrl_keys_import(#[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_import,
            label: tr! {
                "zh-Hans" => "导入方案",
                "zh-Hant" => "匯入配置",
                "en" => "Import",
                "ja" => "読込",
                "ko" => "가져오기"
            },
            pick: draft.import_shortcut_profile,
            files: ".json",
            variant: sharp_btn,
        ) => draft.shortcut_import_trigger.add(1)
    }
}

#[component]
fn pref_ctrl_keys_export(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Button(
            id: pref_keys_export,
            label: tr! {
                "zh-Hans" => "导出方案",
                "zh-Hant" => "匯出配置",
                "en" => "Export",
                "ja" => "書出",
                "ko" => "내보내기"
            },
            save: draft.shortcut_profile_path,
            suggested_name: tr! {
                "zh-Hans" => "MisaRin2-keymap.json",
                "zh-Hant" => "MisaRin2-keymap.json",
                "en" => "MisaRin2-keymap.json",
                "ja" => "MisaRin2-keymap.json",
                "ko" => "MisaRin2-keymap.json"
            },
            variant: sharp_btn,
        ) => app.export_shortcuts(draft.shortcut_profile_path)
    }
}

#[component]
fn pref_ctrl_keys_reset(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_keys_reset,
            label: tr! {
                "zh-Hans" => "恢复默认",
                "zh-Hant" => "恢復預設",
                "en" => "Reset",
                "ja" => "初期化",
                "ko" => "초기화"
            },
            variant: pref_danger_btn,
        ) => app.reset_shortcuts()
    }
}

#[component]
fn pref_shortcuts_table_compact(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame) {
            Column(gap: 0) {
                ForEach(items: app.preferences.shortcut_entries, key: id) |entry| {
                    Column(gap: 6, padding_x: 10, padding_y: 7) {
                        Row(gap: 6, align: center) {
                            if entry.id == app.preferences.highlighted_shortcut_id {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(content: entry.label, bold: true, color: accent)
                            } else {
                                Text(content: entry.label)
                            }
                        }
                        Row(gap: 6, align: center) {
                            Spacer
                            ShortcutInput(
                                id: pref_key_entry,
                                label: entry.label,
                                label_hidden: true,
                                current: entry.keys,
                                prompt: tr! {
                                    "zh-Hans" => "按下组合键…",
                                    "zh-Hant" => "按下組合鍵…",
                                    "en" => "Press keys…",
                                    "ja" => "キーを入力…",
                                    "ko" => "단축키 입력…"
                                },
                                empty: tr! {
                                    "zh-Hans" => "未分配",
                                    "zh-Hant" => "未指派",
                                    "en" => "Unassigned",
                                    "ja" => "未割り当て",
                                    "ko" => "미할당"
                                },
                            ) => app.set_shortcut(entry.id, entry.keys)
                            if entry.modified {
                                Button(
                                    id: pref_restore_key,
                                    label: tr! {
                                        "zh-Hans" => "还原",
                                        "zh-Hant" => "還原",
                                        "en" => "Reset",
                                        "ja" => "戻す",
                                        "ko" => "복원"
                                    },
                                    height: 24,
                                    variant: sharp_micro,
                                ) => app.set_shortcut(entry.id, entry.default_keys)
                            }
                        }
                    }
                    Divider
                }
            }
        }
    }
}

#[component]
fn pref_shortcuts_table_wide(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_table_frame) {
            Column(gap: 0) {
                ForEach(items: app.preferences.shortcut_entries, key: id) |entry| {
                    Row(gap: 8, padding_x: 10, padding_y: 5, align: center) {
                        if entry.id == app.preferences.highlighted_shortcut_id {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(content: entry.label, bold: true, color: accent, lines: 1)
                        } else {
                            Text(content: entry.label, lines: 1)
                        }
                        Spacer
                        ShortcutInput(
                            id: pref_key_entry,
                            label: entry.label,
                            label_hidden: true,
                            current: entry.keys,
                            prompt: tr! {
                                "zh-Hans" => "按下组合键…",
                                "zh-Hant" => "按下組合鍵…",
                                "en" => "Press keys…",
                                "ja" => "キーを入力…",
                                "ko" => "단축키 입력…"
                            },
                            empty: tr! {
                                "zh-Hans" => "未分配",
                                "zh-Hant" => "未指派",
                                "en" => "Unassigned",
                                "ja" => "未割り当て",
                                "ko" => "미할당"
                            },
                        ) => app.set_shortcut(entry.id, entry.keys)
                        if entry.modified {
                            Button(
                                id: pref_restore_key,
                                label: tr! {
                                    "zh-Hans" => "还原",
                                    "zh-Hant" => "還原",
                                    "en" => "Reset",
                                    "ja" => "戻す",
                                    "ko" => "복원"
                                },
                                height: 24,
                                variant: sharp_micro,
                            ) => app.set_shortcut(entry.id, entry.default_keys)
                        }
                    }
                    Divider
                }
            }
        }
    }
}

/// Tab 4: Shortcuts (Brush Drag modifier, Shortcut Scheme 4-preset bar, search + profile actions, conflict banner, compact table).
#[component]
pub fn preferences_shortcuts_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            pref_row_brush_drag(app: app, compact: compact)
            Divider
            pref_row_workspace_layout(app: app, compact: compact)
            Divider
            pref_row_shortcut_preset(app: app, compact: compact)
            Divider

            // Toolbar: Command search + Import / Export / Reset Keymap
            if compact {
                Column(gap: 8, padding_y: 8) {
                    Row(gap: 6, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                            Stack(variant: active_accent_line, width: 3, height: 22) {}
                        }
                        pref_ctrl_key_search(app: app)
                    }
                    Flow(gap: 6) {
                        pref_ctrl_keys_import()
                        pref_ctrl_keys_export(app: app)
                        pref_ctrl_keys_reset(app: app)
                    }
                }
            } else {
                Row(gap: 8, padding_y: 10, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::ShortcutProfileActions {
                        Stack(variant: active_accent_line, width: 3, height: 22) {}
                    }
                    pref_ctrl_key_search(app: app)
                    pref_ctrl_keys_import()
                    pref_ctrl_keys_export(app: app)
                    pref_ctrl_keys_reset(app: app)
                }
            }

            if app.preferences.shortcut_conflict != "" {
                pref_shortcut_conflict_banner(app: app, compact: compact)
                Stack(height: 8) {}
            }

            if compact {
                pref_shortcuts_table_compact(app: app)
            } else {
                pref_shortcuts_table_wide(app: app)
            }
        }
    }
}

// =============================================================================
// Reusable Concrete Setting Rows — Tab 5: Storage & Diagnostics
// =============================================================================

#[component]
fn pref_ctrl_history_limit(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_history_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_hist_limit,
                label: tr! { "zh-Hans" => "撤销上限", "zh-Hant" => "還原上限", "en" => "Undo Limit", "ja" => "取り消し上限", "ko" => "실행 취소 한도" },
                value: draft.pref_history_draft,
                min: 0.0,
                max: 254.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_history_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: draft.pref_history_draft, height: 20) {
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
                                    v: app.preferences.history_limit
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: draft.pref_history_draft)
                    }
                }
            } => app.set_history_limit_track_pos(draft.pref_history_draft)
        }
    }
}

#[component]
pub fn pref_row_history_limit(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::UndoHistoryLimit {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "撤销上限", "zh-Hant" => "還原上限", "en" => "Undo Limit", "ja" => "取り消し上限", "ko" => "실행 취소 한도" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "撤销上限", "zh-Hant" => "還原上限", "en" => "Undo Limit", "ja" => "取り消し上限", "ko" => "실행 취소 한도" },
                        )
                    }
                }
                pref_ctrl_history_limit(app: app)
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::UndoHistoryLimit {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "撤销上限", "zh-Hant" => "還原上限", "en" => "Undo Limit", "ja" => "取り消し上限", "ko" => "실행 취소 한도" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "撤销上限", "zh-Hant" => "還原上限", "en" => "Undo Limit", "ja" => "取り消し上限", "ko" => "실행 취소 한도" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_ctrl_history_limit(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_autosave_threshold(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 260, height: 28) {
            if draft.pref_autosave_active {
                Stack(variant: scrub_box_active, width: 260, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 260, height: 28) {}
            }
            Swipe(
                id: pref_autosave_mb,
                label: tr! { "zh-Hans" => "自动保存清理阈值", "zh-Hant" => "自動儲存清理門檻", "en" => "Autosave Threshold", "ja" => "自動保存しきい値", "ko" => "자동 저장 정리 기준" },
                value: draft.pref_autosave_draft,
                min: 0.0,
                max: 254.0,
                axis: horizontal,
                track: true,
                continuous: true,
                active: draft.pref_autosave_active,
            ) {
                Stack(width: 260, height: 28) {
                    Positioned(x: 2, y: 1, width: draft.pref_autosave_draft, height: 20) {
                        Canvas {
                            Shape(kind: rect, fill: accent, opacity: 0.14)
                        }
                    }
                    Column(gap: 0, width: 258, height: 26, align: center) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, width: 258, height: 18, align: center) {
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{v} MB",
                                    "zh-Hant" => "{v} MB",
                                    "en" => "{v} MB",
                                    "ja" => "{v} MB",
                                    "ko" => "{v} MB";
                                    v: app.preferences.autosave_cleanup_threshold_mb
                                },
                                style: code,
                                lines: 1,
                            )
                        }
                        pref_scrub_track(pos: draft.pref_autosave_draft)
                    }
                }
            } => app.set_autosave_cleanup_threshold_track_pos(draft.pref_autosave_draft)
        }
    }
}

#[component]
pub fn pref_row_autosave_threshold(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::AutosaveCleanupThreshold {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "自动保存清理阈值", "zh-Hant" => "自動儲存清理門檻", "en" => "Autosave Threshold", "ja" => "自動保存しきい値", "ko" => "자동 저장 정리 기준" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "自动保存清理阈值", "zh-Hant" => "自動儲存清理門檻", "en" => "Autosave Threshold", "ja" => "自動保存しきい値", "ko" => "자동 저장 정리 기준" },
                        )
                    }
                }
                pref_ctrl_autosave_threshold(app: app)
            }
        } else {
            Column(gap: 0, padding_y: 8) {
                Flow(gap: 16) {
                    Stack(width: 156, align: leading) {
                        Row(gap: 8, align: center) {
                            if app.preferences.highlighted_item == PreferenceItemId::AutosaveCleanupThreshold {
                                Stack(variant: active_accent_line, width: 3, height: 18) {}
                                Text(
                                    content: tr! { "zh-Hans" => "自动保存清理阈值", "zh-Hant" => "自動儲存清理門檻", "en" => "Autosave Threshold", "ja" => "自動保存しきい値", "ko" => "자동 저장 정리 기준" },
                                    bold: true,
                                    color: accent,
                                    lines: 1,
                                )
                            } else {
                                Text(
                                    content: tr! { "zh-Hans" => "自动保存清理阈值", "zh-Hant" => "自動儲存清理門檻", "en" => "Autosave Threshold", "ja" => "自動保存しきい値", "ko" => "자동 저장 정리 기준" },
                                    lines: 1,
                                )
                            }
                        }
                    }
                    pref_ctrl_autosave_threshold(app: app)
                    Spacer
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_cleanup_now(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_cleanup_now,
            label: tr! {
                "zh-Hans" => "立即清理",
                "zh-Hant" => "立即清理",
                "en" => "Clean Up",
                "ja" => "今すぐ整理",
                "ko" => "지금 정리"
            },
            variant: pref_danger_btn,
        ) => app.cleanup_autosaves()
    }
}

#[component]
pub fn pref_row_autosave_usage(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                Row(gap: 8, align: center) {
                    if app.preferences.highlighted_item == PreferenceItemId::AutosaveStorageUsage {
                        Stack(variant: active_accent_line, width: 3, height: 18) {}
                        Text(
                            content: tr! { "zh-Hans" => "自动保存占用", "zh-Hant" => "自動儲存佔用", "en" => "Autosave Usage", "ja" => "自動保存使用量", "ko" => "자동 저장 용량" },
                            bold: true,
                            color: accent,
                        )
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "自动保存占用", "zh-Hant" => "自動儲存佔用", "en" => "Autosave Usage", "ja" => "自動保存使用量", "ko" => "자동 저장 용량" },
                        )
                    }
                }
                Row(gap: 8, align: center) {
                    Text(
                        content: app.preferences.autosave_usage_label,
                        style: code,
                    )
                    Spacer
                    pref_ctrl_cleanup_now(app: app)
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Row(gap: 8, align: center) {
                        if app.preferences.highlighted_item == PreferenceItemId::AutosaveStorageUsage {
                            Stack(variant: active_accent_line, width: 3, height: 18) {}
                            Text(
                                content: tr! { "zh-Hans" => "自动保存占用", "zh-Hant" => "自動儲存佔用", "en" => "Autosave Usage", "ja" => "自動保存使用量", "ko" => "자동 저장 용량" },
                                bold: true,
                                color: accent,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! { "zh-Hans" => "自动保存占用", "zh-Hant" => "自動儲存佔用", "en" => "Autosave Usage", "ja" => "自動保存使用量", "ko" => "자동 저장 용량" },
                                lines: 1,
                            )
                        }
                    }
                }
                Text(
                    content: app.preferences.autosave_usage_label,
                    style: code,
                    lines: 1,
                )
                Spacer
                pref_ctrl_cleanup_now(app: app)
            }
        }
    }
}

#[component]
pub fn pref_row_stylus_diagnostics(
    app: misarin::Client,
    compact: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                if app.preferences.highlighted_item == PreferenceItemId::StylusDiagnostics {
                    Stack(variant: active_accent_line, width: 3, height: 16) {}
                    Text(
                        content: tr! { "zh-Hans" => "手写板诊断", "zh-Hant" => "手寫板診斷", "en" => "Stylus Diagnostics", "ja" => "ペンタブレット診断", "ko" => "태블릿 진단" },
                        style: caption,
                        bold: true,
                        color: accent,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "手写板诊断", "zh-Hant" => "手寫板診斷", "en" => "Stylus Diagnostics", "ja" => "ペンタブレット診断", "ko" => "태블릿 진단" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "{n} 条",
                        "zh-Hant" => "{n} 筆",
                        "en" => "{n}",
                        "ja" => "{n} 件",
                        "ko" => "{n}건";
                        n: app.preferences.stylus_diagnostics_count
                    },
                    style: code,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Button(
                    id: pref_diag_clear,
                    label: tr! {
                        "zh-Hans" => "清空日志",
                        "zh-Hant" => "清空日誌",
                        "en" => "Clear Log",
                        "ja" => "ログ消去",
                        "ko" => "로그 지우기"
                    },
                    height: 24,
                    variant: pref_danger_btn,
                    clears: draft.pref_diag_entry,
                ) => app.clear_stylus_diagnostics()
            }

            Stack(variant: pref_diag_terminal, height: if compact { 180 } else { 210 }) {
                ScrollView {
                    Column(gap: 4, padding: 10) {
                        if app.preferences.stylus_diagnostics_count == 0 {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "暂无手写板事件",
                                    "zh-Hant" => "尚無手寫板事件",
                                    "en" => "No stylus events yet",
                                    "ja" => "スタイラスイベントはありません",
                                    "ko" => "스타일러스 이벤트가 없습니다"
                                },
                                style: code,
                                emphasis: secondary,
                            )
                        } else {
                            ForEach(items: app.preferences.stylus_diagnostics_rows, key: id) |row| {
                                if compact {
                                    Text(
                                        content: row.text,
                                        style: code,
                                        selectable: true,
                                    )
                                } else {
                                    Text(
                                        content: row.text,
                                        style: code,
                                        selectable: true,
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

#[component]
fn pref_render_diag_items_compact(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            Column(gap: 2, padding_y: 5, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "平台",
                        "zh-Hant" => "平台",
                        "en" => "Platform",
                        "ja" => "プラットフォーム",
                        "ko" => "플랫폼"
                    },
                )
                Text(
                    content: app.render_diag.platform,
                    style: code,
                    emphasis: secondary,
                    selectable: true,
                )
            }
            Divider

            Column(gap: 2, padding_y: 5, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "呈现后端",
                        "zh-Hant" => "呈現後端",
                        "en" => "Presentation",
                        "ja" => "描画バックエンド",
                        "ko" => "표시 백엔드"
                    },
                )
                if app.render_diag.backend != "" {
                    Text(
                        content: app.render_diag.backend,
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "—",
                            "zh-Hant" => "—",
                            "en" => "—",
                            "ja" => "—",
                            "ko" => "—"
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                }
            }
            Divider

            Column(gap: 2, padding_y: 5, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "画布与缩放",
                        "zh-Hant" => "畫布與縮放",
                        "en" => "Canvas & Zoom",
                        "ja" => "キャンバスと倍率",
                        "ko" => "캔버스 및 배율"
                    },
                )
                Text(
                    content: tr! {
                        "zh-Hans" => "{w} × {h} px · {z}%",
                        "zh-Hant" => "{w} × {h} px · {z}%",
                        "en" => "{w} × {h} px · {z}%",
                        "ja" => "{w} × {h} px · {z}%",
                        "ko" => "{w} × {h} px · {z}%";
                        w: app.canvas_width,
                        h: app.canvas_height,
                        z: app.view.zoom_pct
                    },
                    style: code,
                    emphasis: secondary,
                    selectable: true,
                )
            }
            Divider

            Column(gap: 2, padding_y: 5, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "帧率与帧间隔",
                        "zh-Hant" => "幀率與幀間隔",
                        "en" => "Frame Rate",
                        "ja" => "フレームレート",
                        "ko" => "프레임 속도"
                    },
                )
                if app.perf.fps > 0.0 && app.perf.presented_fps > 0.0 && app.perf.display_refresh_hz > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms · 呈现 {presented} · 屏幕 {display}",
                            "zh-Hant" => "渲染 {fps} · {ms} ms · 呈現 {presented} · 螢幕 {display}",
                            "en" => "Render {fps} · {ms} ms · Presented {presented} · Display {display}",
                            "ja" => "描画 {fps} · {ms} ms · 表示 {presented} · 画面 {display}",
                            "ko" => "렌더 {fps} · {ms} ms · 표시 {presented} · 화면 {display}";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms,
                            presented: app.perf.presented_fps_label,
                            display: app.perf.display_refresh_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else if app.perf.fps > 0.0 && app.perf.presented_fps > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms · 呈现 {presented}",
                            "zh-Hant" => "渲染 {fps} · {ms} ms · 呈現 {presented}",
                            "en" => "Render {fps} · {ms} ms · Presented {presented}",
                            "ja" => "描画 {fps} · {ms} ms · 表示 {presented}",
                            "ko" => "렌더 {fps} · {ms} ms · 표시 {presented}";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms,
                            presented: app.perf.presented_fps_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else if app.perf.fps > 0.0 && app.perf.display_refresh_hz > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms · 屏幕 {display}",
                            "zh-Hant" => "渲染 {fps} · {ms} ms · 螢幕 {display}",
                            "en" => "Render {fps} · {ms} ms · Display {display}",
                            "ja" => "描画 {fps} · {ms} ms · 画面 {display}",
                            "ko" => "렌더 {fps} · {ms} ms · 화면 {display}";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms,
                            display: app.perf.display_refresh_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else if app.perf.fps > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms",
                            "zh-Hant" => "渲染 {fps} · {ms} ms",
                            "en" => "Render {fps} · {ms} ms",
                            "ja" => "描画 {fps} · {ms} ms",
                            "ko" => "렌더 {fps} · {ms} ms";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else if app.perf.display_refresh_hz > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "屏幕 {display}",
                            "zh-Hant" => "螢幕 {display}",
                            "en" => "Display {display}",
                            "ja" => "画面 {display}",
                            "ko" => "화면 {display}";
                            display: app.perf.display_refresh_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "—",
                            "zh-Hant" => "—",
                            "en" => "—",
                            "ja" => "—",
                            "ko" => "—"
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                }
            }
            Divider

            Column(gap: 2, padding_y: 5, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "CPU 占用",
                        "zh-Hant" => "CPU 佔用",
                        "en" => "CPU Usage",
                        "ja" => "CPU 使用率",
                        "ko" => "CPU 사용률"
                    },
                )
                if app.perf.cpu_machine_percent > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "整机 {cpu}",
                            "zh-Hant" => "整機 {cpu}",
                            "en" => "Whole-machine {cpu}",
                            "ja" => "全体 {cpu}",
                            "ko" => "전체 {cpu}";
                            cpu: app.perf.cpu_machine_percent_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "—",
                            "zh-Hant" => "—",
                            "en" => "—",
                            "ja" => "—",
                            "ko" => "—"
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                    )
                }
            }
            Divider

            Column(gap: 2, padding_y: 5, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "笔迹延迟与画布修订",
                        "zh-Hant" => "筆跡延遲與畫布修訂",
                        "en" => "Latency & Revision",
                        "ja" => "描画遅延・リビジョン",
                        "ko" => "획 지연 및 리비전"
                    },
                )
                Text(
                    content: tr! {
                        "zh-Hans" => "{lat} · Rev {rev}",
                        "zh-Hant" => "{lat} · Rev {rev}",
                        "en" => "{lat} · Rev {rev}",
                        "ja" => "{lat} · Rev {rev}",
                        "ko" => "{lat} · Rev {rev}";
                        lat: app.perf.stroke_latency_label,
                        rev: app.perf.canvas_revision
                    },
                    style: code,
                    emphasis: secondary,
                    selectable: true,
                )
            }
        }
    }
}

#[component]
fn pref_render_diag_items_wide(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "平台",
                            "zh-Hant" => "平台",
                            "en" => "Platform",
                            "ja" => "プラットフォーム",
                            "ko" => "플랫폼"
                        },
                        lines: 1,
                    )
                }
                Text(
                    content: app.render_diag.platform,
                    style: code,
                    emphasis: secondary,
                    selectable: true,
                    lines: 1,
                )
                Spacer
            }
            Divider

            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "呈现后端",
                            "zh-Hant" => "呈現後端",
                            "en" => "Presentation",
                            "ja" => "描画バックエンド",
                            "ko" => "표시 백엔드"
                        },
                        lines: 1,
                    )
                }
                if app.render_diag.backend != "" {
                    Text(
                        content: app.render_diag.backend,
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "—",
                            "zh-Hant" => "—",
                            "en" => "—",
                            "ja" => "—",
                            "ko" => "—"
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                }
                Spacer
            }
            Divider

            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "画布与缩放",
                            "zh-Hant" => "畫布與縮放",
                            "en" => "Canvas & Zoom",
                            "ja" => "キャンバスと倍率",
                            "ko" => "캔버스 및 배율"
                        },
                        lines: 1,
                    )
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "{w} × {h} px · {z}%",
                        "zh-Hant" => "{w} × {h} px · {z}%",
                        "en" => "{w} × {h} px · {z}%",
                        "ja" => "{w} × {h} px · {z}%",
                        "ko" => "{w} × {h} px · {z}%";
                        w: app.canvas_width,
                        h: app.canvas_height,
                        z: app.view.zoom_pct
                    },
                    style: code,
                    emphasis: secondary,
                    selectable: true,
                    lines: 1,
                )
                Spacer
            }
            Divider

            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "帧率与帧间隔",
                            "zh-Hant" => "幀率與幀間隔",
                            "en" => "Frame Rate",
                            "ja" => "フレームレート",
                            "ko" => "프레임 속도"
                        },
                        lines: 1,
                    )
                }
                if app.perf.fps > 0.0 && app.perf.presented_fps > 0.0 && app.perf.display_refresh_hz > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms · 呈现 {presented} · 屏幕 {display}",
                            "zh-Hant" => "渲染 {fps} · {ms} ms · 呈現 {presented} · 螢幕 {display}",
                            "en" => "Render {fps} · {ms} ms · Presented {presented} · Display {display}",
                            "ja" => "描画 {fps} · {ms} ms · 表示 {presented} · 画面 {display}",
                            "ko" => "렌더 {fps} · {ms} ms · 표시 {presented} · 화면 {display}";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms,
                            presented: app.perf.presented_fps_label,
                            display: app.perf.display_refresh_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else if app.perf.fps > 0.0 && app.perf.presented_fps > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms · 呈现 {presented}",
                            "zh-Hant" => "渲染 {fps} · {ms} ms · 呈現 {presented}",
                            "en" => "Render {fps} · {ms} ms · Presented {presented}",
                            "ja" => "描画 {fps} · {ms} ms · 表示 {presented}",
                            "ko" => "렌더 {fps} · {ms} ms · 표시 {presented}";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms,
                            presented: app.perf.presented_fps_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else if app.perf.fps > 0.0 && app.perf.display_refresh_hz > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms · 屏幕 {display}",
                            "zh-Hant" => "渲染 {fps} · {ms} ms · 螢幕 {display}",
                            "en" => "Render {fps} · {ms} ms · Display {display}",
                            "ja" => "描画 {fps} · {ms} ms · 画面 {display}",
                            "ko" => "렌더 {fps} · {ms} ms · 화면 {display}";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms,
                            display: app.perf.display_refresh_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else if app.perf.fps > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染 {fps} · {ms} ms",
                            "zh-Hant" => "渲染 {fps} · {ms} ms",
                            "en" => "Render {fps} · {ms} ms",
                            "ja" => "描画 {fps} · {ms} ms",
                            "ko" => "렌더 {fps} · {ms} ms";
                            fps: app.perf.render_fps_label,
                            ms: app.perf.frame_interval_ms
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else if app.perf.display_refresh_hz > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "屏幕 {display}",
                            "zh-Hant" => "螢幕 {display}",
                            "en" => "Display {display}",
                            "ja" => "画面 {display}",
                            "ko" => "화면 {display}";
                            display: app.perf.display_refresh_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "—",
                            "zh-Hant" => "—",
                            "en" => "—",
                            "ja" => "—",
                            "ko" => "—"
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                }
                Spacer
            }
            Divider

            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "CPU 占用",
                            "zh-Hant" => "CPU 佔用",
                            "en" => "CPU Usage",
                            "ja" => "CPU 使用率",
                            "ko" => "CPU 사용률"
                        },
                        lines: 1,
                    )
                }
                if app.perf.cpu_machine_percent > 0.0 {
                    Text(
                        content: tr! {
                            "zh-Hans" => "整机 {cpu}",
                            "zh-Hant" => "整機 {cpu}",
                            "en" => "Whole-machine {cpu}",
                            "ja" => "全体 {cpu}",
                            "ko" => "전체 {cpu}";
                            cpu: app.perf.cpu_machine_percent_label
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "—",
                            "zh-Hant" => "—",
                            "en" => "—",
                            "ja" => "—",
                            "ko" => "—"
                        },
                        style: code,
                        emphasis: secondary,
                        selectable: true,
                        lines: 1,
                    )
                }
                Spacer
            }
            Divider

            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "笔迹延迟与画布修订",
                            "zh-Hant" => "筆跡延遲與畫布修訂",
                            "en" => "Latency & Revision",
                            "ja" => "描画遅延・リビジョン",
                            "ko" => "획 지연 및 리비전"
                        },
                        lines: 1,
                    )
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "{lat} · Rev {rev}",
                        "zh-Hant" => "{lat} · Rev {rev}",
                        "en" => "{lat} · Rev {rev}",
                        "ja" => "{lat} · Rev {rev}",
                        "ko" => "{lat} · Rev {rev}";
                        lat: app.perf.stroke_latency_label,
                        rev: app.perf.canvas_revision
                    },
                    style: code,
                    emphasis: secondary,
                    selectable: true,
                    lines: 1,
                )
                Spacer
            }
        }
    }
}

/// Rendering diagnostics section embedded in Tab 5: Storage & Diagnostics
/// (and reusable inside live preference search results).
#[component]
pub fn pref_row_render_diagnostics(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                if app.preferences.highlighted_item == PreferenceItemId::RenderDiagnostics {
                    Stack(variant: active_accent_line, width: 3, height: 16) {}
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染诊断",
                            "zh-Hant" => "渲染診斷",
                            "en" => "Rendering Diagnostics",
                            "ja" => "レンダリング診断",
                            "ko" => "렌더링 진단"
                        },
                        style: caption,
                        bold: true,
                        color: accent,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! {
                            "zh-Hans" => "渲染诊断",
                            "zh-Hant" => "渲染診斷",
                            "en" => "Rendering Diagnostics",
                            "ja" => "レンダリング診断",
                            "ko" => "렌더링 진단"
                        },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                }
                Spacer
                Button(
                    id: pref_render_diag_copy,
                    label: tr! {
                        "zh-Hans" => "复制诊断信息",
                        "zh-Hant" => "複製診斷資訊",
                        "en" => "Copy Diagnostics",
                        "ja" => "診断情報をコピー",
                        "ko" => "진단 정보 복사"
                    },
                    height: 24,
                    variant: sharp_micro,
                ) => app.copy_render_diagnostics()
            }
            Divider

            if compact {
                pref_render_diag_items_compact(app: app)
            } else {
                pref_render_diag_items_wide(app: app)
            }
        }
    }
}

#[component]
fn pref_seg_tl_resolution(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.preferences.timelapse_default_resolution == TimelapseResolution::P720 {
                    Button(
                        id: pref_tl_res_720_on,
                        label: tr! { "zh-Hans" => "720p", "zh-Hant" => "720p", "en" => "720p", "ja" => "720p", "ko" => "720p" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_pref_timelapse_default_resolution(TimelapseResolution::P720)
                } else {
                    Button(
                        id: pref_tl_res_720_off,
                        label: tr! { "zh-Hans" => "720p", "zh-Hant" => "720p", "en" => "720p", "ja" => "720p", "ko" => "720p" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_pref_timelapse_default_resolution(TimelapseResolution::P720)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.timelapse_default_resolution == TimelapseResolution::P1080 {
                    Button(
                        id: pref_tl_res_1080_on,
                        label: tr! { "zh-Hans" => "1080p", "zh-Hant" => "1080p", "en" => "1080p", "ja" => "1080p", "ko" => "1080p" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_pref_timelapse_default_resolution(TimelapseResolution::P1080)
                } else {
                    Button(
                        id: pref_tl_res_1080_off,
                        label: tr! { "zh-Hans" => "1080p", "zh-Hant" => "1080p", "en" => "1080p", "ja" => "1080p", "ko" => "1080p" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_pref_timelapse_default_resolution(TimelapseResolution::P1080)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.preferences.timelapse_default_resolution == TimelapseResolution::K2 {
                    Button(
                        id: pref_tl_res_2k_on,
                        label: tr! { "zh-Hans" => "2K", "zh-Hant" => "2K", "en" => "2K", "ja" => "2K", "ko" => "2K" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_pref_timelapse_default_resolution(TimelapseResolution::K2)
                } else {
                    Button(
                        id: pref_tl_res_2k_off,
                        label: tr! { "zh-Hans" => "2K", "zh-Hant" => "2K", "en" => "2K", "ja" => "2K", "ko" => "2K" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_pref_timelapse_default_resolution(TimelapseResolution::K2)
                }
            }
        }
    }
}

#[component]
fn pref_ctrl_tl_auto_record(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_tl_auto_record,
            label: tr! {
                "zh-Hans" => "新建画布自动录制",
                "zh-Hant" => "新建畫布自動錄製",
                "en" => "Auto-Record New Canvas",
                "ja" => "新規キャンバス自動録画",
                "ko" => "새 캔버스 자동 녹화"
            },
            label_hidden: true,
            checked: app.preferences.timelapse_auto_record,
        ) => app.set_pref_timelapse_auto_record(app.preferences.timelapse_auto_record)
    }
}

#[component]
fn pref_ctrl_tl_embed_rin(app: misarin::Client) -> impl View {
    ui! {
        Switch(
            id: pref_tl_embed_rin,
            label: tr! {
                "zh-Hans" => "默认内嵌到 .rin 工程",
                "zh-Hant" => "預設內嵌到 .rin 專案",
                "en" => "Embed in .rin by Default",
                "ja" => "既定で .rin に埋め込む",
                "ko" => "기본으로 .rin에 포함"
            },
            label_hidden: true,
            checked: app.preferences.timelapse_embed_in_rin,
        ) => app.set_pref_timelapse_embed_in_rin(app.preferences.timelapse_embed_in_rin)
    }
}

#[component]
fn pref_section_timelapse(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "作画过程录制",
                        "zh-Hant" => "作畫過程錄製",
                        "en" => "Timelapse Recording",
                        "ja" => "タイムラプス録画",
                        "ko" => "타임랩스 녹화"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            if compact {
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "新建画布自动录制",
                            "zh-Hant" => "新建畫布自動錄製",
                            "en" => "Auto-Record New Canvas",
                            "ja" => "新規キャンバス自動録画",
                            "ko" => "새 캔버스 자동 녹화"
                        },
                    )
                    Spacer
                    pref_ctrl_tl_auto_record(app: app)
                }
                Divider
                Column(gap: 6, padding_y: 8) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "默认录制分辨率",
                            "zh-Hant" => "預設錄製解析度",
                            "en" => "Default Resolution",
                            "ja" => "既定の録画解像度",
                            "ko" => "기본 녹화 해상도"
                        },
                    )
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        pref_seg_tl_resolution(app: app)
                    }
                }
                Divider
                Row(gap: 10, padding_y: 8, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "默认内嵌到 .rin 工程",
                            "zh-Hant" => "預設內嵌到 .rin 專案",
                            "en" => "Embed in .rin by Default",
                            "ja" => "既定で .rin に埋め込む",
                            "ko" => "기본으로 .rin에 포함"
                        },
                    )
                    Spacer
                    pref_ctrl_tl_embed_rin(app: app)
                }
            } else {
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "新建画布自动录制",
                                "zh-Hant" => "新建畫布自動錄製",
                                "en" => "Auto-Record New Canvas",
                                "ja" => "新規キャンバス自動録画",
                                "ko" => "새 캔버스 자동 녹화"
                            },
                            lines: 1,
                        )
                    }
                    pref_ctrl_tl_auto_record(app: app)
                    Spacer
                }
                Divider
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "默认录制分辨率",
                                "zh-Hant" => "預設錄製解析度",
                                "en" => "Default Resolution",
                                "ja" => "既定の録画解像度",
                                "ko" => "기본 녹화 해상도"
                            },
                            lines: 1,
                        )
                    }
                    pref_seg_tl_resolution(app: app)
                    Spacer
                }
                Divider
                Row(gap: 16, padding_y: 8, align: center) {
                    Stack(width: 156, align: leading) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "默认内嵌到 .rin 工程",
                                "zh-Hant" => "預設內嵌到 .rin 專案",
                                "en" => "Embed in .rin by Default",
                                "ja" => "既定で .rin に埋め込む",
                                "ko" => "기본으로 .rin에 포함"
                            },
                            lines: 1,
                        )
                    }
                    pref_ctrl_tl_embed_rin(app: app)
                    Spacer
                }
            }
        }
    }
}

/// Tab 5: Storage & Diagnostics (Undo limit track, Autosave cleanup track, usage + Clean Up, Stylus diagnostics terminal, Rendering diagnostics).
#[component]
pub fn preferences_storage_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! {
                        "zh-Hans" => "历史与自动保存",
                        "zh-Hant" => "歷史與自動儲存",
                        "en" => "History & Autosave",
                        "ja" => "履歴と自動保存",
                        "ko" => "기록 및 자동 저장"
                    },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
            }
            Divider
            pref_row_history_limit(app: app, compact: compact)
            Divider
            pref_row_autosave_threshold(app: app, compact: compact)
            Divider
            pref_row_autosave_usage(app: app, compact: compact)

            Stack(height: 12) {}
            pref_section_timelapse(app: app, compact: compact)

            Stack(height: 12) {}
            pref_row_stylus_diagnostics(app: app, compact: compact)

            Stack(height: 12) {}
            pref_row_render_diagnostics(app: app, compact: compact)
        }
    }
}

#[component]
fn pref_ctrl_search_open_logs(app: misarin::Client) -> impl View {
    ui! {
        Button(
            id: pref_search_open_logs,
            label: tr! {
                "zh-Hans" => "打开",
                "zh-Hant" => "開啟",
                "en" => "Open",
                "ja" => "開く",
                "ko" => "열기"
            },
            height: 26,
            variant: sharp_btn,
        ) => app.set_preferences_tab(PreferencesTab::RuntimeLogs)
    }
}

/// Compact search-result row that opens the Runtime Logs tab.
#[component]
pub fn pref_row_runtime_logs_entry(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            Column(gap: 6, padding_y: 8) {
                if app.preferences.highlighted_item == PreferenceItemId::RuntimeLogs {
                    Row(gap: 6, align: center) {
                        Stack(variant: active_accent_line, width: 3, height: 16) {}
                        Text(
                            content: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                            color: accent,
                            bold: true,
                        )
                    }
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                    )
                }
                Row(gap: 8, align: center) {
                    match app.runtime_log_level {
                        RuntimeLogLevel::Error => {
                            Badge(
                                content: tr! { "zh-Hans" => "ERROR", "zh-Hant" => "ERROR", "en" => "ERROR", "ja" => "ERROR", "ko" => "ERROR" },
                                tone: error,
                            )
                        }
                        RuntimeLogLevel::Warn => {
                            Badge(
                                content: tr! { "zh-Hans" => "WARN", "zh-Hant" => "WARN", "en" => "WARN", "ja" => "WARN", "ko" => "WARN" },
                                tone: warning,
                            )
                        }
                        RuntimeLogLevel::Info => {
                            Badge(
                                content: tr! { "zh-Hans" => "INFO", "zh-Hant" => "INFO", "en" => "INFO", "ja" => "INFO", "ko" => "INFO" },
                                tone: accent,
                            )
                        }
                        RuntimeLogLevel::Debug => {
                            Badge(
                                content: tr! { "zh-Hans" => "DEBUG", "zh-Hant" => "DEBUG", "en" => "DEBUG", "ja" => "DEBUG", "ko" => "DEBUG" },
                                tone: neutral,
                            )
                        }
                        RuntimeLogLevel::Trace => {
                            Badge(
                                content: tr! { "zh-Hans" => "TRACE", "zh-Hant" => "TRACE", "en" => "TRACE", "ja" => "TRACE", "ko" => "TRACE" },
                                tone: neutral,
                            )
                        }
                    }
                    Spacer
                    pref_ctrl_search_open_logs(app: app)
                }
            }
        } else {
            Row(gap: 16, padding_y: 8, align: center) {
                Stack(width: 156, align: leading) {
                    if app.preferences.highlighted_item == PreferenceItemId::RuntimeLogs {
                        Row(gap: 6, align: center) {
                            Stack(variant: active_accent_line, width: 3, height: 16) {}
                            Text(
                                content: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                                color: accent,
                                bold: true,
                                lines: 1,
                            )
                        }
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "运行日志", "zh-Hant" => "執行日誌", "en" => "Runtime Logs", "ja" => "実行ログ", "ko" => "실행 로그" },
                            lines: 1,
                        )
                    }
                }
                match app.runtime_log_level {
                    RuntimeLogLevel::Error => {
                        Badge(
                            content: tr! { "zh-Hans" => "ERROR", "zh-Hant" => "ERROR", "en" => "ERROR", "ja" => "ERROR", "ko" => "ERROR" },
                            tone: error,
                        )
                    }
                    RuntimeLogLevel::Warn => {
                        Badge(
                            content: tr! { "zh-Hans" => "WARN", "zh-Hant" => "WARN", "en" => "WARN", "ja" => "WARN", "ko" => "WARN" },
                            tone: warning,
                        )
                    }
                    RuntimeLogLevel::Info => {
                        Badge(
                            content: tr! { "zh-Hans" => "INFO", "zh-Hant" => "INFO", "en" => "INFO", "ja" => "INFO", "ko" => "INFO" },
                            tone: accent,
                        )
                    }
                    RuntimeLogLevel::Debug => {
                        Badge(
                            content: tr! { "zh-Hans" => "DEBUG", "zh-Hant" => "DEBUG", "en" => "DEBUG", "ja" => "DEBUG", "ko" => "DEBUG" },
                            tone: neutral,
                        )
                    }
                    RuntimeLogLevel::Trace => {
                        Badge(
                            content: tr! { "zh-Hans" => "TRACE", "zh-Hant" => "TRACE", "en" => "TRACE", "ja" => "TRACE", "ko" => "TRACE" },
                            tone: neutral,
                        )
                    }
                }
                Spacer
                pref_ctrl_search_open_logs(app: app)
            }
        }
    }
}

#[component]
fn pref_seg_runtime_log_level(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: pref_seg_frame, height: 28) {
            Row(gap: 0, height: 26, align: center) {
                if app.runtime_log_level == RuntimeLogLevel::Trace {
                    Button(
                        id: pref_log_lvl_trace_on,
                        label: tr! { "zh-Hans" => "Trace", "zh-Hant" => "Trace", "en" => "Trace", "ja" => "Trace", "ko" => "Trace" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Trace)
                } else {
                    Button(
                        id: pref_log_lvl_trace_off,
                        label: tr! { "zh-Hans" => "Trace", "zh-Hant" => "Trace", "en" => "Trace", "ja" => "Trace", "ko" => "Trace" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Trace)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.runtime_log_level == RuntimeLogLevel::Debug {
                    Button(
                        id: pref_log_lvl_debug_on,
                        label: tr! { "zh-Hans" => "Debug", "zh-Hant" => "Debug", "en" => "Debug", "ja" => "Debug", "ko" => "Debug" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Debug)
                } else {
                    Button(
                        id: pref_log_lvl_debug_off,
                        label: tr! { "zh-Hans" => "Debug", "zh-Hant" => "Debug", "en" => "Debug", "ja" => "Debug", "ko" => "Debug" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Debug)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.runtime_log_level == RuntimeLogLevel::Info {
                    Button(
                        id: pref_log_lvl_info_on,
                        label: tr! { "zh-Hans" => "Info", "zh-Hant" => "Info", "en" => "Info", "ja" => "Info", "ko" => "Info" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Info)
                } else {
                    Button(
                        id: pref_log_lvl_info_off,
                        label: tr! { "zh-Hans" => "Info", "zh-Hant" => "Info", "en" => "Info", "ja" => "Info", "ko" => "Info" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Info)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.runtime_log_level == RuntimeLogLevel::Warn {
                    Button(
                        id: pref_log_lvl_warn_on,
                        label: tr! { "zh-Hans" => "Warn", "zh-Hant" => "Warn", "en" => "Warn", "ja" => "Warn", "ko" => "Warn" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Warn)
                } else {
                    Button(
                        id: pref_log_lvl_warn_off,
                        label: tr! { "zh-Hans" => "Warn", "zh-Hant" => "Warn", "en" => "Warn", "ja" => "Warn", "ko" => "Warn" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Warn)
                }
                Stack(variant: pref_rule_line, width: 1, height: 26) {}
                if app.runtime_log_level == RuntimeLogLevel::Error {
                    Button(
                        id: pref_log_lvl_error_on,
                        label: tr! { "zh-Hans" => "Error", "zh-Hant" => "Error", "en" => "Error", "ja" => "Error", "ko" => "Error" },
                        height: 26,
                        variant: pref_seg_active,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Error)
                } else {
                    Button(
                        id: pref_log_lvl_error_off,
                        label: tr! { "zh-Hans" => "Error", "zh-Hant" => "Error", "en" => "Error", "ja" => "Error", "ko" => "Error" },
                        height: 26,
                        prominence: plain,
                        variant: pref_seg_idle,
                    ) => app.set_runtime_log_level(RuntimeLogLevel::Error)
                }
            }
        }
    }
}

#[component]
fn pref_runtime_logs_compact(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10, padding_x: 0, padding_y: 0) {
            // Row 1: Horizontally scrollable 5-level segmented bar
            ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                pref_seg_runtime_log_level(app: app)
            }

            // Row 2: Copy / Export / Clear actions
            Flow(gap: 6) {
                Button(
                    id: pref_log_copy_all,
                    label: tr! {
                        "zh-Hans" => "复制",
                        "zh-Hant" => "複製",
                        "en" => "Copy",
                        "ja" => "コピー",
                        "ko" => "복사"
                    },
                    icon: "square.on.square",
                    height: 28,
                    variant: sharp_btn,
                ) => app.copy_runtime_logs(app.runtime_log_level, draft.log_search_keyword, 0)

                if !window.tv && !window.watch {
                    Button(
                        id: pref_log_export_file,
                        label: tr! {
                            "zh-Hans" => "导出",
                            "zh-Hant" => "匯出",
                            "en" => "Export",
                            "ja" => "書き出し",
                            "ko" => "내보내기"
                        },
                        icon: "square.and.arrow.up",
                        save: draft.log_export_path,
                        suggested_name: tr! {
                            "zh-Hans" => "MisaRin2-runtime.log",
                            "zh-Hant" => "MisaRin2-runtime.log",
                            "en" => "MisaRin2-runtime.log",
                            "ja" => "MisaRin2-runtime.log",
                            "ko" => "MisaRin2-runtime.log"
                        },
                        files: ".log .txt",
                        height: 28,
                        variant: sharp_btn,
                    ) => app.export_runtime_logs(
                        draft.log_export_path,
                        app.runtime_log_level,
                        draft.log_search_keyword,
                        0,
                    )
                }

                Button(
                    id: pref_log_clear_all,
                    label: tr! {
                        "zh-Hans" => "清空",
                        "zh-Hant" => "清空",
                        "en" => "Clear",
                        "ja" => "消去",
                        "ko" => "지우기"
                    },
                    icon: "trash",
                    role: destructive,
                    height: 28,
                    variant: pref_danger_btn,
                ) => app.clear_runtime_logs()
            }

            // Row 3: Full-width keyword filter + Auto-scroll toggle
            Column(gap: 6) {
                TextInput(
                    id: pref_log_keyword,
                    label: tr! {
                        "zh-Hans" => "过滤日志",
                        "zh-Hant" => "篩選日誌",
                        "en" => "Filter Logs",
                        "ja" => "ログを検索",
                        "ko" => "로그 필터"
                    },
                    label_hidden: true,
                    value: draft.log_search_keyword,
                    prompt: tr! {
                        "zh-Hans" => "过滤模块或内容…",
                        "zh-Hant" => "篩選模組或內容…",
                        "en" => "Filter target or message…",
                        "ja" => "モジュールや内容を絞り込み…",
                        "ko" => "모듈 또는 내용 필터…"
                    },
                )
                Row(gap: 8, align: center) {
                    Spacer
                    Switch(
                        id: pref_log_auto_scroll,
                        label: tr! {
                            "zh-Hans" => "自动滚动",
                            "zh-Hant" => "自動捲動",
                            "en" => "Auto-Scroll",
                            "ja" => "自動スクロール",
                            "ko" => "자동 스크롤"
                        },
                        value: draft.log_auto_scroll,
                    )
                }
            }

            // Live query-backed log stream
            Query(
                id: pref_runtime_logs_query,
                query: app.runtime_logs(app.runtime_log_level, draft.log_search_keyword, 500),
                loading: tr! {
                    "zh-Hans" => "正在读取日志…",
                    "zh-Hant" => "正在讀取日誌…",
                    "en" => "Loading logs…",
                    "ja" => "ログを読み込み中…",
                    "ko" => "로그 불러오는 중…"
                },
                failed: tr! {
                    "zh-Hans" => "日志读取失败",
                    "zh-Hant" => "日誌讀取失敗",
                    "en" => "Failed to load logs",
                    "ja" => "ログの読み込みに失敗しました",
                    "ko" => "로그 불러오기 실패"
                },
            ) |snapshot| {
                Column(gap: 8) {
                    Stack(variant: pref_diag_terminal, height: 280) {
                        if snapshot.count == 0 {
                            Column(gap: 0, padding_y: 100, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "暂无日志",
                                        "zh-Hant" => "尚無日誌",
                                        "en" => "No logs",
                                        "ja" => "ログはありません",
                                        "ko" => "로그가 없습니다"
                                    },
                                    style: code,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        } else {
                            ScrollView(
                                open_at: 1,
                                scroll_to: snapshot.latest_seq,
                                scroll_key: if draft.log_auto_scroll { snapshot.latest_seq } else { 0 },
                                anchor: 1,
                            ) {
                                Column(gap: 2, padding: 8) {
                                    ForEach(items: snapshot.entries, key: seq) |entry| {
                                        Column(gap: 3, padding_x: 6, padding_y: 5) {
                                            Row(gap: 6, align: center) {
                                                Text(
                                                    content: entry.time,
                                                    style: code,
                                                    emphasis: secondary,
                                                    selectable: true,
                                                    lines: 1,
                                                )
                                                match entry.level {
                                                    RuntimeLogLevel::Error => {
                                                        Badge(content: entry.level_label, tone: error)
                                                    }
                                                    RuntimeLogLevel::Warn => {
                                                        Badge(content: entry.level_label, tone: warning)
                                                    }
                                                    RuntimeLogLevel::Info => {
                                                        Badge(content: entry.level_label, tone: accent)
                                                    }
                                                    RuntimeLogLevel::Debug => {
                                                        Badge(content: entry.level_label, tone: neutral)
                                                    }
                                                    RuntimeLogLevel::Trace => {
                                                        Badge(content: entry.level_label, tone: neutral)
                                                    }
                                                }
                                                Spacer
                                                IconButton(
                                                    id: pref_log_copy_line,
                                                    icon: "square.on.square",
                                                    font_size: 12,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: sharp_tool,
                                                    label: tr! {
                                                        "zh-Hans" => "复制该条日志",
                                                        "zh-Hant" => "複製該筆日誌",
                                                        "en" => "Copy Entry",
                                                        "ja" => "この行をコピー",
                                                        "ko" => "이 로그 복사"
                                                    },
                                                ) => app.copy_runtime_log_line(entry.raw_line)
                                            }
                                            Column(gap: 1, align: leading) {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "[{src}] {tgt}",
                                                        "zh-Hant" => "[{src}] {tgt}",
                                                        "en" => "[{src}] {tgt}",
                                                        "ja" => "[{src}] {tgt}",
                                                        "ko" => "[{src}] {tgt}";
                                                        src: entry.source,
                                                        tgt: entry.target
                                                    },
                                                    style: code,
                                                    emphasis: secondary,
                                                    selectable: true,
                                                )
                                                match entry.level {
                                                    RuntimeLogLevel::Error => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            color: status.error,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Warn => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            color: status.warning,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Info => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            emphasis: primary,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Debug => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            emphasis: secondary,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Trace => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            emphasis: secondary,
                                                            selectable: true,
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

                    // Minimal status footer (counts + transient action feedback)
                    Row(gap: 10, align: center) {
                        if snapshot.dropped > 0 {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{n} 条 · 已覆盖 {d} 条",
                                    "zh-Hant" => "{n} 筆 · 已覆寫 {d} 筆",
                                    "en" => "{n} entries · {d} evicted",
                                    "ja" => "{n} 件・{d} 件破棄",
                                    "ko" => "{n}건 · {d}건 덮어씀";
                                    n: snapshot.count,
                                    d: snapshot.dropped
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{n} 条",
                                    "zh-Hant" => "{n} 筆",
                                    "en" => "{n} entries",
                                    "ja" => "{n} 件",
                                    "ko" => "{n}건";
                                    n: snapshot.count
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Spacer
                        if app.runtime_log_notice != "" {
                            Text(
                                content: app.runtime_log_notice,
                                style: caption,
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

#[component]
fn pref_runtime_logs_wide(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10, padding_x: 24, padding_y: 16) {
            // Row 1: Level segmented bar + Copy / Export / Clear actions
            Flow(gap: 8) {
                pref_seg_runtime_log_level(app: app)

                Spacer

                Row(gap: 8, align: center) {
                    Button(
                        id: pref_log_copy_all,
                        label: tr! {
                            "zh-Hans" => "复制",
                            "zh-Hant" => "複製",
                            "en" => "Copy",
                            "ja" => "コピー",
                            "ko" => "복사"
                        },
                        icon: "square.on.square",
                        height: 28,
                        variant: sharp_btn,
                    ) => app.copy_runtime_logs(app.runtime_log_level, draft.log_search_keyword, 0)

                    if !window.tv && !window.watch {
                        Button(
                            id: pref_log_export_file,
                            label: tr! {
                                "zh-Hans" => "导出",
                                "zh-Hant" => "匯出",
                                "en" => "Export",
                                "ja" => "書き出し",
                                "ko" => "내보내기"
                            },
                            icon: "square.and.arrow.up",
                            save: draft.log_export_path,
                            suggested_name: tr! {
                                "zh-Hans" => "MisaRin2-runtime.log",
                                "zh-Hant" => "MisaRin2-runtime.log",
                                "en" => "MisaRin2-runtime.log",
                                "ja" => "MisaRin2-runtime.log",
                                "ko" => "MisaRin2-runtime.log"
                            },
                            files: ".log .txt",
                            height: 28,
                            variant: sharp_btn,
                        ) => app.export_runtime_logs(
                            draft.log_export_path,
                            app.runtime_log_level,
                            draft.log_search_keyword,
                            0,
                        )
                    }

                    Button(
                        id: pref_log_clear_all,
                        label: tr! {
                            "zh-Hans" => "清空",
                            "zh-Hant" => "清空",
                            "en" => "Clear",
                            "ja" => "消去",
                            "ko" => "지우기"
                        },
                        icon: "trash",
                        role: destructive,
                        height: 28,
                        variant: pref_danger_btn,
                    ) => app.clear_runtime_logs()
                }
            }

            // Row 2: Keyword filter + Auto-scroll toggle
            Row(gap: 12, align: center) {
                TextInput(
                    id: pref_log_keyword,
                    label: tr! {
                        "zh-Hans" => "过滤日志",
                        "zh-Hant" => "篩選日誌",
                        "en" => "Filter Logs",
                        "ja" => "ログを検索",
                        "ko" => "로그 필터"
                    },
                    label_hidden: true,
                    value: draft.log_search_keyword,
                    prompt: tr! {
                        "zh-Hans" => "过滤模块或内容…",
                        "zh-Hant" => "篩選模組或內容…",
                        "en" => "Filter target or message…",
                        "ja" => "モジュールや内容を絞り込み…",
                        "ko" => "모듈 또는 내용 필터…"
                    },
                )
                Switch(
                    id: pref_log_auto_scroll,
                    label: tr! {
                        "zh-Hans" => "自动滚动",
                        "zh-Hant" => "自動捲動",
                        "en" => "Auto-Scroll",
                        "ja" => "自動スクロール",
                        "ko" => "자동 스크롤"
                    },
                    value: draft.log_auto_scroll,
                )
            }

            // Live query-backed log stream
            Query(
                id: pref_runtime_logs_query,
                query: app.runtime_logs(app.runtime_log_level, draft.log_search_keyword, 500),
                loading: tr! {
                    "zh-Hans" => "正在读取日志…",
                    "zh-Hant" => "正在讀取日誌…",
                    "en" => "Loading logs…",
                    "ja" => "ログを読み込み中…",
                    "ko" => "로그 불러오는 중…"
                },
                failed: tr! {
                    "zh-Hans" => "日志读取失败",
                    "zh-Hant" => "日誌讀取失敗",
                    "en" => "Failed to load logs",
                    "ja" => "ログの読み込みに失敗しました",
                    "ko" => "로그 불러오기 실패"
                },
            ) |snapshot| {
                Column(gap: 8) {
                    Stack(variant: pref_diag_terminal, height: if window.medium { 384 } else { 432 }) {
                        if snapshot.count == 0 {
                            Column(gap: 0, padding_y: 180, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "暂无日志",
                                        "zh-Hant" => "尚無日誌",
                                        "en" => "No logs",
                                        "ja" => "ログはありません",
                                        "ko" => "로그가 없습니다"
                                    },
                                    style: code,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        } else {
                            ScrollView(
                                open_at: 1,
                                scroll_to: snapshot.latest_seq,
                                scroll_key: if draft.log_auto_scroll { snapshot.latest_seq } else { 0 },
                                anchor: 1,
                            ) {
                                Column(gap: 2, padding: 8) {
                                    ForEach(items: snapshot.entries, key: seq) |entry| {
                                        Row(gap: 8, padding_x: 6, padding_y: 3, align: top) {
                                            Text(
                                                content: entry.time,
                                                style: code,
                                                emphasis: secondary,
                                                selectable: true,
                                                lines: 1,
                                            )
                                            match entry.level {
                                                RuntimeLogLevel::Error => {
                                                    Badge(content: entry.level_label, tone: error)
                                                }
                                                RuntimeLogLevel::Warn => {
                                                    Badge(content: entry.level_label, tone: warning)
                                                }
                                                RuntimeLogLevel::Info => {
                                                    Badge(content: entry.level_label, tone: accent)
                                                }
                                                RuntimeLogLevel::Debug => {
                                                    Badge(content: entry.level_label, tone: neutral)
                                                }
                                                RuntimeLogLevel::Trace => {
                                                    Badge(content: entry.level_label, tone: neutral)
                                                }
                                            }
                                            Column(gap: 1, align: leading) {
                                                Text(
                                                    content: tr! {
                                                        "zh-Hans" => "[{src}] {tgt}",
                                                        "zh-Hant" => "[{src}] {tgt}",
                                                        "en" => "[{src}] {tgt}",
                                                        "ja" => "[{src}] {tgt}",
                                                        "ko" => "[{src}] {tgt}";
                                                        src: entry.source,
                                                        tgt: entry.target
                                                    },
                                                    style: code,
                                                    emphasis: secondary,
                                                    selectable: true,
                                                    lines: 1,
                                                )
                                                match entry.level {
                                                    RuntimeLogLevel::Error => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            color: status.error,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Warn => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            color: status.warning,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Info => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            emphasis: primary,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Debug => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            emphasis: secondary,
                                                            selectable: true,
                                                        )
                                                    }
                                                    RuntimeLogLevel::Trace => {
                                                        Text(
                                                            content: entry.message,
                                                            style: code,
                                                            emphasis: secondary,
                                                            selectable: true,
                                                        )
                                                    }
                                                }
                                            }
                                            Spacer
                                            IconButton(
                                                id: pref_log_copy_line,
                                                icon: "square.on.square",
                                                font_size: 12,
                                                height: 22,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! {
                                                    "zh-Hans" => "复制该条日志",
                                                    "zh-Hant" => "複製該筆日誌",
                                                    "en" => "Copy Entry",
                                                    "ja" => "この行をコピー",
                                                    "ko" => "이 로그 복사"
                                                },
                                            ) => app.copy_runtime_log_line(entry.raw_line)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Minimal status footer (counts + transient action feedback)
                    Row(gap: 10, align: center) {
                        if snapshot.dropped > 0 {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{n} 条 · 已覆盖 {d} 条",
                                    "zh-Hant" => "{n} 筆 · 已覆寫 {d} 筆",
                                    "en" => "{n} entries · {d} evicted",
                                    "ja" => "{n} 件・{d} 件破棄",
                                    "ko" => "{n}건 · {d}건 덮어씀";
                                    n: snapshot.count,
                                    d: snapshot.dropped
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{n} 条",
                                    "zh-Hant" => "{n} 筆",
                                    "en" => "{n} entries",
                                    "ja" => "{n} 件",
                                    "ko" => "{n}건";
                                    n: snapshot.count
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Spacer
                        if app.runtime_log_notice != "" {
                            Text(
                                content: app.runtime_log_notice,
                                style: caption,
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

/// Tab 6: Runtime Logs (`bern::logs` live release log viewer with level switch, keyword filter,
/// auto-scroll, per-line & batch clipboard copy, and cross-platform file export).
#[component]
pub fn preferences_runtime_logs_tab(app: misarin::Client, compact: bool) -> impl View {
    ui! {
        if compact {
            pref_runtime_logs_compact(app: app)
        } else {
            pref_runtime_logs_wide(app: app)
        }
    }
}
