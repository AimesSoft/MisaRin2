//! Canvas drawing process timelapse preview, HUD configuration, and MP4 export modal.
//! Follows `let-layout-explain`: concise labels and grouped layout without redundant copy.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, TimelapseLayerHudPosition};

/// Two-column timelapse preview & export modal:
/// - Left: live HUD preview frame, play/pause + timeline scrubber, frame/storage counters, status/error
/// - Right: recording toggles, export presets, layer HUD controls, action HUD controls
#[component]
pub fn timelapse_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 860, height: 610, cover: compact) {
            Stack(variant: modal_surface, width: 860, height: 610) {
                Column(gap: 0, width: 860, height: 610) {
                    // Header
                    Row(gap: 8, padding_x: 16, padding_y: 12, align: center) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "作画过程录制与导出",
                                "zh-Hant" => "作畫過程錄製與匯出",
                                "en" => "Timelapse Recording & Export",
                                "ja" => "タイムラプス録画・書き出し",
                                "ko" => "타임랩스 녹화 및 내보내기"
                            },
                            icon: "assets/icons/camera.svg",
                            style: headline,
                        )
                        Spacer
                        if app.timelapse.recording_enabled {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "● REC · {f}/{t} 帧 · {sz}",
                                    "zh-Hant" => "● REC · {f}/{t} 幀 · {sz}",
                                    "en" => "● REC · {f}/{t} frames · {sz}",
                                    "ja" => "● REC · {f}/{t} 枚 · {sz}",
                                    "ko" => "● REC · {f}/{t} 프레임 · {sz}";
                                    f: app.timelapse.filtered_frames,
                                    t: app.timelapse.total_frames,
                                    sz: app.timelapse.storage_label
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "已暂停 · {f}/{t} 帧 · {sz}",
                                    "zh-Hant" => "已暫停 · {f}/{t} 幀 · {sz}",
                                    "en" => "Paused · {f}/{t} frames · {sz}",
                                    "ja" => "停止中 · {f}/{t} 枚 · {sz}",
                                    "ko" => "일시정지 · {f}/{t} 프레임 · {sz}";
                                    f: app.timelapse.filtered_frames,
                                    t: app.timelapse.total_frames,
                                    sz: app.timelapse.storage_label
                                },
                                style: code,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }

                    Divider

                    // Main two-column body
                    Row(gap: 0, width: 860, height: 506, align: top) {
                        // Left: Live HUD Preview + Scrubbing
                        Column(gap: 10, padding: 16, width: 472, height: 506) {
                            Stack(variant: darkroom_root, width: 440, height: 348, align: center) {
                                Image(
                                    source: app.timelapse.preview_url,
                                    width: 440,
                                    height: 348,
                                    fit: contain,
                                    label: tr! {
                                        "zh-Hans" => "作画过程实时预览",
                                        "zh-Hant" => "作畫過程即時預覽",
                                        "en" => "Timelapse Preview",
                                        "ja" => "タイムラプスプレビュー",
                                        "ko" => "타임랩스 미리보기"
                                    },
                                )
                            }

                            // Playback + Scrubber
                            Row(gap: 8, align: center) {
                                if app.timelapse.preview_playing {
                                    Button(
                                        id: tl_play_pause_on,
                                        label: tr! {
                                            "zh-Hans" => "暂停",
                                            "zh-Hant" => "暫停",
                                            "en" => "Pause",
                                            "ja" => "一時停止",
                                            "ko" => "일시정지"
                                        },
                                        height: 26,
                                        variant: sharp_btn,
                                        enabled: app.timelapse.filtered_frames > 0,
                                    ) => app.timelapse_preview_toggle_play()
                                } else {
                                    Button(
                                        id: tl_play_pause_off,
                                        label: tr! {
                                            "zh-Hans" => "播放",
                                            "zh-Hant" => "播放",
                                            "en" => "Play",
                                            "ja" => "再生",
                                            "ko" => "재생"
                                        },
                                        height: 26,
                                        variant: sharp_btn,
                                        enabled: app.timelapse.filtered_frames > 0,
                                    ) => app.timelapse_preview_toggle_play()
                                }
                                Slider(
                                    id: tl_preview_seek,
                                    label: tr! {
                                        "zh-Hans" => "预览进度",
                                        "zh-Hant" => "預覽進度",
                                        "en" => "Preview Scrubber",
                                        "ja" => "再生位置",
                                        "ko" => "미리보기 탐색"
                                    },
                                    label_hidden: true,
                                    current: app.timelapse.preview_progress,
                                    continuous: true,
                                    min: 0,
                                    max: 1,
                                    step: 0.005,
                                ) => app.timelapse_preview_seek(app.timelapse.preview_progress)
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "#{p}/{n}",
                                        "zh-Hant" => "#{p}/{n}",
                                        "en" => "#{p}/{n}",
                                        "ja" => "#{p}/{n}",
                                        "ko" => "#{p}/{n}";
                                        p: app.timelapse.preview_frame_pos,
                                        n: app.timelapse.filtered_frames
                                    },
                                    style: code,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }

                            // Status / Error feedback line
                            if app.timelapse.last_error != "" {
                                Text(
                                    content: app.timelapse.last_error,
                                    style: caption,
                                    lines: 2,
                                )
                            } else if app.timelapse.export_status != "" {
                                Text(
                                    content: app.timelapse.export_status,
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 2,
                                )
                            }

                            Spacer

                            // Quick recording controls under preview
                            Row(gap: 8, align: center) {
                                Switch(
                                    id: tl_doc_rec,
                                    label: tr! {
                                        "zh-Hans" => "录制当前画布",
                                        "zh-Hant" => "錄製目前畫布",
                                        "en" => "Record Canvas",
                                        "ja" => "このキャンバスを録画",
                                        "ko" => "현재 캔버스 녹화"
                                    },
                                    checked: app.timelapse.recording_enabled,
                                ) => app.set_timelapse_recording(app.timelapse.recording_enabled)
                                Spacer
                                Button(
                                    id: tl_clear_btn,
                                    label: tr! {
                                        "zh-Hans" => "清空记录",
                                        "zh-Hant" => "清除記錄",
                                        "en" => "Clear",
                                        "ja" => "記録を消去",
                                        "ko" => "기록 지우기"
                                    },
                                    role: destructive,
                                    height: 26,
                                    variant: sharp_btn,
                                    enabled: app.timelapse.total_frames > 0,
                                ) => app.clear_timelapse()
                            }
                        }

                        // Vertical separator
                        Stack(variant: pref_rule_line, width: 1, height: 506) {}

                        // Right: Export & HUD Settings
                        ScrollView {
                            Column(gap: 12, padding: 16, width: 386) {
                                // Section 1: Recording & Project Storage
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "录制与存储",
                                        "zh-Hant" => "錄製與儲存",
                                        "en" => "Recording & Storage",
                                        "ja" => "録画と保存",
                                        "ko" => "녹화 및 저장"
                                    },
                                    style: caption,
                                    bold: true,
                                    lines: 1,
                                )
                                Picker(
                                    id: tl_rec_res,
                                    label: tr! {
                                        "zh-Hans" => "录制分辨率",
                                        "zh-Hant" => "錄製解析度",
                                        "en" => "Record Resolution",
                                        "ja" => "録画解像度",
                                        "ko" => "녹화 해상도"
                                    },
                                    selected: app.timelapse.record_resolution,
                                    style: segmented,
                                ) => app.set_timelapse_record_resolution(app.timelapse.record_resolution)
                                Switch(
                                    id: tl_embed_rin,
                                    label: tr! {
                                        "zh-Hans" => "保存 .rin 时内嵌作画过程",
                                        "zh-Hant" => "儲存 .rin 時內嵌作畫過程",
                                        "en" => "Embed Timelapse in .rin",
                                        "ja" => ".rin 保存時に録画を埋め込む",
                                        "ko" => ".rin 저장 시 타임랩스 포함"
                                    },
                                    checked: app.timelapse.embed_in_rin,
                                ) => app.set_timelapse_embed_in_rin(app.timelapse.embed_in_rin)

                                Divider

                                // Section 2: Video Output
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "视频输出",
                                        "zh-Hant" => "影片輸出",
                                        "en" => "Video Output",
                                        "ja" => "動画出力",
                                        "ko" => "비디오 출력"
                                    },
                                    style: caption,
                                    bold: true,
                                    lines: 1,
                                )
                                Picker(
                                    id: tl_duration,
                                    label: tr! {
                                        "zh-Hans" => "目标时长",
                                        "zh-Hant" => "目標時長",
                                        "en" => "Duration",
                                        "ja" => "再生時間",
                                        "ko" => "목표 길이"
                                    },
                                    selected: app.timelapse.duration_preset,
                                    style: segmented,
                                ) => app.set_timelapse_duration(app.timelapse.duration_preset)
                                Picker(
                                    id: tl_exp_res,
                                    label: tr! {
                                        "zh-Hans" => "导出分辨率",
                                        "zh-Hant" => "匯出解析度",
                                        "en" => "Resolution",
                                        "ja" => "出力解像度",
                                        "ko" => "출력 해상도"
                                    },
                                    selected: app.timelapse.export_resolution,
                                    style: segmented,
                                ) => app.set_timelapse_export_resolution(app.timelapse.export_resolution)
                                Picker(
                                    id: tl_aspect,
                                    label: tr! {
                                        "zh-Hans" => "画面比例",
                                        "zh-Hant" => "畫面比例",
                                        "en" => "Aspect Ratio",
                                        "ja" => "アスペクト比",
                                        "ko" => "화면 비율"
                                    },
                                    selected: app.timelapse.aspect_ratio,
                                    style: segmented,
                                ) => app.set_timelapse_aspect_ratio(app.timelapse.aspect_ratio)
                                Switch(
                                    id: tl_filter_undo,
                                    label: tr! {
                                        "zh-Hans" => "过滤已撤销步骤",
                                        "zh-Hant" => "過濾已還原步驟",
                                        "en" => "Filter Undone Steps",
                                        "ja" => "取り消した操作を除外",
                                        "ko" => "실행 취소 단계 제외"
                                    },
                                    checked: app.timelapse.filter_undo,
                                ) => app.set_timelapse_filter_undo(app.timelapse.filter_undo)

                                Divider

                                // Section 3: Minimal Layer List HUD
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "图层列表 HUD",
                                        "zh-Hant" => "圖層清單 HUD",
                                        "en" => "Layer List HUD",
                                        "ja" => "レイヤー一覧 HUD",
                                        "ko" => "레이어 목록 HUD"
                                    },
                                    style: caption,
                                    bold: true,
                                    lines: 1,
                                )
                                Picker(
                                    id: tl_layer_hud_pos,
                                    label: tr! {
                                        "zh-Hans" => "位置",
                                        "zh-Hant" => "位置",
                                        "en" => "Position",
                                        "ja" => "配置",
                                        "ko" => "위치"
                                    },
                                    selected: app.timelapse.layer_hud_position,
                                    style: menu,
                                ) => app.set_timelapse_layer_hud(
                                    app.timelapse.layer_hud_position,
                                    app.timelapse.layer_hud_layout,
                                    app.timelapse.layer_hud_scope,
                                    app.timelapse.layer_hud_opacity,
                                )
                                if app.timelapse.layer_hud_position != TimelapseLayerHudPosition::Off {
                                    Picker(
                                        id: tl_layer_hud_layout,
                                        label: tr! {
                                            "zh-Hans" => "布局",
                                            "zh-Hant" => "版面",
                                            "en" => "Layout",
                                            "ja" => "レイアウト",
                                            "ko" => "레이아웃"
                                        },
                                        selected: app.timelapse.layer_hud_layout,
                                        style: segmented,
                                    ) => app.set_timelapse_layer_hud(
                                        app.timelapse.layer_hud_position,
                                        app.timelapse.layer_hud_layout,
                                        app.timelapse.layer_hud_scope,
                                        app.timelapse.layer_hud_opacity,
                                    )
                                    Picker(
                                        id: tl_layer_hud_scope,
                                        label: tr! {
                                            "zh-Hans" => "显示范围",
                                            "zh-Hant" => "顯示範圍",
                                            "en" => "Scope",
                                            "ja" => "表示範囲",
                                            "ko" => "표시 범위"
                                        },
                                        selected: app.timelapse.layer_hud_scope,
                                        style: segmented,
                                    ) => app.set_timelapse_layer_hud(
                                        app.timelapse.layer_hud_position,
                                        app.timelapse.layer_hud_layout,
                                        app.timelapse.layer_hud_scope,
                                        app.timelapse.layer_hud_opacity,
                                    )
                                    Row(gap: 8, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "不透明度",
                                                "zh-Hant" => "不透明度",
                                                "en" => "Opacity",
                                                "ja" => "不透明度",
                                                "ko" => "불투명도"
                                            },
                                            style: caption,
                                            lines: 1,
                                        )
                                        Slider(
                                            id: tl_layer_hud_opacity,
                                            label: tr! {
                                                "zh-Hans" => "图层 HUD 不透明度",
                                                "zh-Hant" => "圖層 HUD 不透明度",
                                                "en" => "Layer HUD Opacity",
                                                "ja" => "レイヤー HUD 不透明度",
                                                "ko" => "레이어 HUD 불투명도"
                                            },
                                            label_hidden: true,
                                            current: app.timelapse.layer_hud_opacity,
                                            continuous: true,
                                            min: 0.2,
                                            max: 1.0,
                                            step: 0.05,
                                        ) => app.set_timelapse_layer_hud(
                                            app.timelapse.layer_hud_position,
                                            app.timelapse.layer_hud_layout,
                                            app.timelapse.layer_hud_scope,
                                            app.timelapse.layer_hud_opacity,
                                        )
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{v}",
                                                "zh-Hant" => "{v}",
                                                "en" => "{v}",
                                                "ja" => "{v}",
                                                "ko" => "{v}";
                                                v: app.timelapse.layer_hud_opacity
                                            },
                                            style: code,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                    }
                                }

                                Divider

                                // Section 4: Corner Action Feed HUD
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "角落操作提示 HUD",
                                        "zh-Hant" => "角落操作提示 HUD",
                                        "en" => "Action Feed HUD",
                                        "ja" => "操作通知 HUD",
                                        "ko" => "작업 알림 HUD"
                                    },
                                    style: caption,
                                    bold: true,
                                    lines: 1,
                                )
                                Picker(
                                    id: tl_action_hud_pos,
                                    label: tr! {
                                        "zh-Hans" => "位置",
                                        "zh-Hant" => "位置",
                                        "en" => "Position",
                                        "ja" => "配置",
                                        "ko" => "위치"
                                    },
                                    selected: app.timelapse.action_hud_position,
                                    style: menu,
                                ) => app.set_timelapse_action_hud(app.timelapse.action_hud_position)
                            }
                        }
                    }

                    Divider

                    // Footer
                    Row(gap: 8, padding_x: 16, padding_y: 10, align: center) {
                        Spacer
                        Button(
                            id: tl_close,
                            label: tr! {
                                "zh-Hans" => "关闭",
                                "zh-Hant" => "關閉",
                                "en" => "Close",
                                "ja" => "閉じる",
                                "ko" => "닫기"
                            },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: tl_export_mp4,
                            label: tr! {
                                "zh-Hans" => "导出视频 (.mp4)…",
                                "zh-Hant" => "匯出影片 (.mp4)…",
                                "en" => "Export Video (.mp4)…",
                                "ja" => "動画を書き出し (.mp4)…",
                                "ko" => "비디오 내보내기 (.mp4)…"
                            },
                            prominence: prominent,
                            save: draft.export_timelapse_path,
                            suggested_name: tr! {
                                "zh-Hans" => "timelapse.mp4",
                                "zh-Hant" => "timelapse.mp4",
                                "en" => "timelapse.mp4",
                                "ja" => "timelapse.mp4",
                                "ko" => "timelapse.mp4"
                            },
                            variant: sharp_primary,
                            enabled: app.timelapse.filtered_frames > 0 && !app.timelapse.exporting,
                        ) => app.export_timelapse_video(draft.export_timelapse_path)
                    }
                }
            }
        } => app.close_dialog()
    }
}
