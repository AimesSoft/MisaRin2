//! Live right-pane search results across setting items and editable shortcut rows.

use super::{
    pref_row_autosave_threshold,
    pref_row_autosave_threshold_props,
    pref_row_autosave_usage,
    pref_row_autosave_usage_props,
    pref_row_block_ui_touch_while_drawing,
    pref_row_block_ui_touch_while_drawing_props,
    pref_row_brush_cursor_follows_pressure,
    pref_row_brush_cursor_follows_pressure_props,
    pref_row_brush_drag,
    pref_row_brush_drag_props,
    pref_row_canvas_bg,
    pref_row_canvas_bg_props,
    pref_row_canvas_filter,
    pref_row_canvas_filter_props,
    pref_row_canvas_height,
    pref_row_canvas_height_props,
    pref_row_canvas_presets,
    pref_row_canvas_presets_props,
    pref_row_canvas_width,
    pref_row_canvas_width_props,
    pref_row_custom_tip,
    pref_row_custom_tip_props,
    pref_row_dark_brightness,
    pref_row_dark_brightness_props,
    pref_row_dark_tone,
    pref_row_dark_tone_props,
    pref_row_enable_pressure,
    pref_row_enable_pressure_props,
    pref_row_exit_confirm_mode,
    pref_row_exit_confirm_mode_props,
    pref_row_history_limit,
    pref_row_history_limit_props,
    pref_row_language,
    pref_row_language_props,
    pref_row_perf_hud,
    pref_row_perf_hud_props,
    pref_row_plugins,
    pref_row_plugins_props,
    pref_row_pressure_gamma,
    pref_row_pressure_gamma_props,
    pref_row_pressure_lab,
    pref_row_pressure_lab_props,
    pref_row_render_diagnostics,
    pref_row_render_diagnostics_props,
    pref_row_runtime_logs_entry,
    pref_row_runtime_logs_entry_props,
    pref_row_shortcut_profile_actions,
    pref_row_shortcut_profile_actions_props,
    pref_row_show_tooltips,
    pref_row_show_tooltips_props,
    pref_row_simulate_pressure,
    pref_row_simulate_pressure_props,
    pref_row_stylus_diagnostics,
    pref_row_stylus_diagnostics_props,
    pref_row_system_dynamic_color,
    pref_row_system_dynamic_color_props,
    pref_row_theme_mode,
    pref_row_theme_mode_props,
    pref_row_touch_action_bar,
    pref_row_touch_action_bar_props,
    pref_row_touch_drawing,
    pref_row_touch_drawing_props,
    pref_shortcut_conflict_banner,
    pref_shortcut_conflict_banner_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self,
    PreferenceItemId,
    PreferencesTab,
};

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
pub fn pref_search_shortcuts_table_compact(app: misarin::Client) -> impl View {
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
pub fn pref_search_shortcuts_table_wide(app: misarin::Client) -> impl View {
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
