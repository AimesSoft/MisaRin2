//! Preferences Tab 5: Storage, Timelapse & Diagnostics (history, autosave, stylus/render diagnostics).

use super::{pref_scrub_track, pref_scrub_track_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, PreferenceItemId, TimelapseResolution};

// =============================================================================
// Reusable Concrete Setting Rows — Tab 5: Storage & Diagnostics
// =============================================================================

#[component]
pub fn pref_ctrl_history_limit(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Flow(gap: 8) {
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
                                if app.preferences.history_limit == 0 {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "自动",
                                            "zh-Hant" => "自動",
                                            "en" => "Auto",
                                            "ja" => "自動",
                                            "ko" => "자동"
                                        },
                                        style: code,
                                        lines: 1,
                                    )
                                } else {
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
                            }
                            pref_scrub_track(pos: draft.pref_history_draft)
                        }
                    }
                } => app.set_history_limit_track_pos(draft.pref_history_draft)
            }
            Stack(variant: pref_seg_frame, height: 28) {
                Row(gap: 0, height: 26, align: center) {
                    if app.preferences.history_limit == 0 {
                        Button(
                            id: pref_hist_auto_on,
                            label: tr! {
                                "zh-Hans" => "自动",
                                "zh-Hant" => "自動",
                                "en" => "Auto",
                                "ja" => "自動",
                                "ko" => "자동"
                            },
                            height: 26,
                            variant: pref_seg_active,
                        ) => app.set_history_limit(0)
                    } else {
                        Button(
                            id: pref_hist_auto_off,
                            label: tr! {
                                "zh-Hans" => "自动",
                                "zh-Hant" => "自動",
                                "en" => "Auto",
                                "ja" => "自動",
                                "ko" => "자동"
                            },
                            height: 26,
                            prominence: plain,
                            variant: pref_seg_idle,
                        ) => app.set_history_limit(0)
                    }
                }
            }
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
pub fn pref_ctrl_autosave_threshold(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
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
pub fn pref_ctrl_cleanup_now(app: misarin::Client) -> impl View {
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
pub fn pref_render_diag_items_compact(app: misarin::Client) -> impl View {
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
pub fn pref_render_diag_items_wide(app: misarin::Client) -> impl View {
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
pub fn pref_seg_tl_resolution(app: misarin::Client) -> impl View {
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
pub fn pref_ctrl_tl_auto_record(app: misarin::Client) -> impl View {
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
pub fn pref_ctrl_tl_embed_rin(app: misarin::Client) -> impl View {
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
pub fn pref_section_timelapse(app: misarin::Client, compact: bool) -> impl View {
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
