//! Canvas drawing process timelapse preview, HUD configuration, and MP4 export modal.
//! Follows `let-layout-explain`: concise labels, icon-only media transport controls,
//! and grouped darkroom layout without redundant helper text.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, DialogKind, TimelapseExportStage, TimelapseLayerHudPosition,
};

/// Two-column timelapse preview & export modal:
/// - Left: large darkroom preview stage + integrated scrubber & icon-only transport deck + recording controls
/// - Right: recording toggles, export presets, layer HUD controls, action HUD controls
#[component]
pub fn timelapse_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 960, height: 636) {
            Stack(variant: modal_surface, width: 960, height: 636) {
                // Dedicated ~30fps playback clock driven only while the modal is open and playing
                Timer(
                    interval: 0.033,
                    enabled: app.active_dialog == DialogKind::Timelapse && app.timelapse.preview_playing,
                ) => app.timelapse_preview_tick()

                Column(gap: 0, width: 960, height: 636) {
                    // Header + Body: dimmed and locked while video export is in progress
                    Stack(
                        width: 960,
                        enabled: !app.timelapse.exporting,
                        opacity: if app.timelapse.exporting { 0.44 } else { 1.0 },
                    ) {
                        Column(gap: 0, width: 960) {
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
                    Row(gap: 0, width: 960, height: 534, align: top) {
                        // Left: Darkroom Preview Stage + Integrated Icon Transport Deck
                        Column(gap: 10, padding: 16, width: 564, height: 534) {
                            // 1. Large crisp preview viewport
                            Stack(variant: tl_preview_stage, width: 532, height: 378, align: center) {
                                if app.timelapse.filtered_frames > 0 {
                                    Image(
                                        source: app.timelapse.preview_url,
                                        width: 530,
                                        height: 376,
                                        fit: contain,
                                        label: tr! {
                                            "zh-Hans" => "作画过程实时预览",
                                            "zh-Hant" => "作畫過程即時預覽",
                                            "en" => "Timelapse Preview",
                                            "ja" => "タイムラプスプレビュー",
                                            "ko" => "타임랩스 미리보기"
                                        },
                                    )
                                } else {
                                    Label(
                                        title: tr! {
                                            "zh-Hans" => "暂无可预览的过程帧",
                                            "zh-Hant" => "暫無可預覽的過程幀",
                                            "en" => "No recorded frames yet",
                                            "ja" => "プレビュー可能なフレームがありません",
                                            "ko" => "미리볼 녹화 프레임이 없습니다"
                                        },
                                        icon: "film",
                                        style: caption,
                                    )
                                }
                            }

                            // 2. Integrated timeline scrubber & pure-icon media transport deck
                            Stack(variant: tl_transport_deck, width: 532) {
                                Column(gap: 6, padding_x: 12, padding_y: 8) {
                                    // Full-width precision timeline scrubber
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
                                        step: 0.002,
                                    ) => app.timelapse_preview_seek(app.timelapse.preview_progress)

                                    // Transport controls row: timecode/frame | icon-only transport | speed
                                    Row(gap: 6, align: center) {
                                        Text(
                                            content: app.timelapse.preview_time_label,
                                            style: code,
                                            lines: 1,
                                        )
                                        Text(
                                            content: app.timelapse.preview_frame_label,
                                            style: code,
                                            emphasis: secondary,
                                            lines: 1,
                                        )

                                        Spacer

                                        // Center pure-icon transport group
                                        Row(gap: 4, align: center) {
                                            IconButton(
                                                id: tl_jump_start,
                                                icon: "backward.end.fill",
                                                font_size: 11,
                                                height: 26,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                enabled: app.timelapse.preview_can_step_prev,
                                                label: tr! {
                                                    "zh-Hans" => "跳到开头",
                                                    "zh-Hant" => "跳到開頭",
                                                    "en" => "Jump to Start",
                                                    "ja" => "先頭へ移動",
                                                    "ko" => "처음으로 이동"
                                                },
                                            ) => app.timelapse_preview_seek(0.0)

                                            IconButton(
                                                id: tl_step_prev,
                                                icon: "chevron.left",
                                                font_size: 12,
                                                height: 26,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                enabled: app.timelapse.preview_can_step_prev,
                                                label: tr! {
                                                    "zh-Hans" => "上一帧",
                                                    "zh-Hant" => "上一幀",
                                                    "en" => "Previous Frame",
                                                    "ja" => "前のフレーム",
                                                    "ko" => "이전 프레임"
                                                },
                                            ) => app.timelapse_preview_step(-1)

                                            if app.timelapse.preview_playing {
                                                IconButton(
                                                    id: tl_play_pause_on,
                                                    icon: "pause.fill",
                                                    font_size: 13,
                                                    height: 28,
                                                    prominence: plain,
                                                    variant: tl_play_btn,
                                                    enabled: app.timelapse.filtered_frames > 0,
                                                    label: tr! {
                                                        "zh-Hans" => "暂停",
                                                        "zh-Hant" => "暫停",
                                                        "en" => "Pause",
                                                        "ja" => "一時停止",
                                                        "ko" => "일시정지"
                                                    },
                                                ) => app.timelapse_preview_toggle_play()
                                            } else {
                                                IconButton(
                                                    id: tl_play_pause_off,
                                                    icon: "play.fill",
                                                    font_size: 13,
                                                    height: 28,
                                                    prominence: plain,
                                                    variant: tl_play_btn,
                                                    enabled: app.timelapse.filtered_frames > 0,
                                                    label: tr! {
                                                        "zh-Hans" => "播放",
                                                        "zh-Hant" => "播放",
                                                        "en" => "Play",
                                                        "ja" => "再生",
                                                        "ko" => "재생"
                                                    },
                                                ) => app.timelapse_preview_toggle_play()
                                            }

                                            IconButton(
                                                id: tl_step_next,
                                                icon: "chevron.right",
                                                font_size: 12,
                                                height: 26,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                enabled: app.timelapse.preview_can_step_next,
                                                label: tr! {
                                                    "zh-Hans" => "下一帧",
                                                    "zh-Hant" => "下一幀",
                                                    "en" => "Next Frame",
                                                    "ja" => "次のフレーム",
                                                    "ko" => "다음 프레임"
                                                },
                                            ) => app.timelapse_preview_step(1)

                                            IconButton(
                                                id: tl_jump_end,
                                                icon: "forward.end.fill",
                                                font_size: 11,
                                                height: 26,
                                                prominence: plain,
                                                variant: sharp_tool,
                                                enabled: app.timelapse.preview_can_step_next,
                                                label: tr! {
                                                    "zh-Hans" => "跳到结尾",
                                                    "zh-Hant" => "跳到結尾",
                                                    "en" => "Jump to End",
                                                    "ja" => "末尾へ移動",
                                                    "ko" => "끝으로 이동"
                                                },
                                            ) => app.timelapse_preview_seek(1.0)
                                        }

                                        Spacer

                                        // Compact playback speed toggle
                                        Button(
                                            id: tl_speed_btn,
                                            label: app.timelapse.preview_speed_label,
                                            height: 24,
                                            variant: sharp_micro,
                                            enabled: app.timelapse.filtered_frames > 1,
                                        ) => app.timelapse_preview_cycle_speed()
                                    }
                                }
                            }

                            Spacer

                            // 3. Quick canvas recording controls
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
                        Stack(variant: pref_rule_line, width: 1, height: 534) {}

                        // Right: Export & HUD Settings
                        ScrollView {
                            Column(gap: 10, padding: 16, width: 395) {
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
                                            content: app.timelapse.layer_hud_opacity_label,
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
                        }
                    }

                    // Footer: inline razor progress rail + phase/frames/percent during export;
                    // standard Close & Export buttons when idle.
                    if app.timelapse.exporting {
                        Stack(width: 960, height: 3) {
                            Positioned(x: 0, y: 0, width: 960, height: 3) {
                                Stack(variant: tl_export_rail_track, width: 960, height: 3) {}
                            }
                            if app.timelapse.export_rail_width > 0.0 {
                                Positioned(
                                    x: 0,
                                    y: 0,
                                    width: app.timelapse.export_rail_width,
                                    height: 3,
                                ) {
                                    Stack(
                                        variant: tl_export_rail_fill,
                                        width: app.timelapse.export_rail_width,
                                        height: 3,
                                    ) {}
                                }
                            }
                        }
                        Stack(variant: tl_export_footer, width: 960, height: 47) {
                            Row(gap: 12, padding_x: 16, width: 960, height: 47, align: center) {
                                if app.timelapse.export_stage == TimelapseExportStage::Preparing {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "读取帧流",
                                            "zh-Hant" => "讀取影格串流",
                                            "en" => "Preparing frames",
                                            "ja" => "フレーム読み込み中",
                                            "ko" => "프레임 읽는 중"
                                        },
                                        style: callout,
                                        lines: 1,
                                    )
                                } else if app.timelapse.export_stage == TimelapseExportStage::Muxing
                                {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "封装 MP4",
                                            "zh-Hant" => "封裝 MP4",
                                            "en" => "Finalizing MP4",
                                            "ja" => "MP4 を書き出し中",
                                            "ko" => "MP4 마무리 중"
                                        },
                                        style: callout,
                                        lines: 1,
                                    )
                                } else if app.timelapse.export_stage
                                    == TimelapseExportStage::SavingPhotos
                                {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "保存到相册",
                                            "zh-Hant" => "儲存至相簿",
                                            "en" => "Saving to Photos",
                                            "ja" => "写真に保存中",
                                            "ko" => "사진에 저장 중"
                                        },
                                        style: callout,
                                        lines: 1,
                                    )
                                } else {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "编码视频",
                                            "zh-Hant" => "編碼影片",
                                            "en" => "Encoding video",
                                            "ja" => "動画をエンコード中",
                                            "ko" => "비디오 인코딩 중"
                                        },
                                        style: callout,
                                        lines: 1,
                                    )
                                }

                                if app.timelapse.export_total_frames > 0 {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{cur} / {tot} 帧",
                                            "zh-Hant" => "{cur} / {tot} 幀",
                                            "en" => "{cur} / {tot} frames",
                                            "ja" => "{cur} / {tot} 枚",
                                            "ko" => "{cur} / {tot} 프레임";
                                            cur: app.timelapse.export_current_frame,
                                            tot: app.timelapse.export_total_frames
                                        },
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }

                                Spacer

                                Text(
                                    content: tr! {
                                        "zh-Hans" => "{p}%",
                                        "zh-Hant" => "{p}%",
                                        "en" => "{p}%",
                                        "ja" => "{p}%",
                                        "ko" => "{p}%";
                                        p: app.timelapse.export_percent
                                    },
                                    style: code,
                                    bold: true,
                                    lines: 1,
                                )
                            }
                        }
                    } else {
                        Divider

                        // Footer
                        Row(gap: 8, padding_x: 16, padding_y: 10, align: center) {
                            if app.timelapse.last_error != "" {
                                Text(
                                    content: app.timelapse.last_error,
                                    style: caption,
                                    lines: 1,
                                )
                            } else if app.timelapse.export_status != "" {
                                Text(
                                    content: app.timelapse.export_status,
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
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
                            if app.features.photos_export {
                                Button(
                                    id: tl_export_photos,
                                    label: tr! {
                                        "zh-Hans" => "保存到相册",
                                        "zh-Hant" => "儲存至相簿",
                                        "en" => "Save to Photos",
                                        "ja" => "写真に保存",
                                        "ko" => "사진에 저장"
                                    },
                                    variant: sharp_btn,
                                    enabled: app.timelapse.filtered_frames > 0,
                                ) => app.export_timelapse_to_photos()
                            }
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
                                enabled: app.timelapse.filtered_frames > 0,
                            ) => app.export_timelapse_video(draft.export_timelapse_path)
                        }
                    }
                }
            }
        } => app.close_dialog()
    }
}
