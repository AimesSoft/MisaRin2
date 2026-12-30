//! Preferences Tab 6: Runtime Logs viewer (compact and wide layouts).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PreferenceItemId, PreferencesTab, RuntimeLogLevel};

#[component]
pub fn pref_ctrl_search_open_logs(app: misarin::Client) -> impl View {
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
pub fn pref_seg_runtime_log_level(app: misarin::Client) -> impl View {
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
pub fn pref_runtime_logs_compact(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
pub fn pref_runtime_logs_wide(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
