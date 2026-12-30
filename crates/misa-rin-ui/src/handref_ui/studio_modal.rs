//! HandRef 3D 参考工作台主弹窗壳层（视口工具栏、视图标签与底部操作栏）。

use super::{
    handref_garment_pose_panel, handref_garment_pose_panel_props, handref_hands_pose_panel,
    handref_hands_pose_panel_props, handref_shading_lighting_panel,
    handref_shading_lighting_panel_props,
};
use crate::plugin_ui::{viewport_3d_host, viewport_3d_host_props};
use crate::state::{HandRefLowerPart, HandRefTab, HandRefUpperPart, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, HandRefBakeResolution, HandRefSubject, HandRefViewportTool,
};

#[component]
pub fn handref_studio_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 1060, height: 700) {
            Stack(variant: modal_surface) {
                if let Some(src) = draft.handref_photo_file {
                    Watch(value: draft.handref_photo_pick_trigger) => app.host3d_handref_fit_photo_path(src.url)
                }
                if let Some(src) = draft.handref_model_file {
                    Watch(value: draft.handref_model_pick_trigger) => app.host3d_handref_import_model_file(src.url)
                }

                // 3D 视口「调关节」工具与关节弧线点选自动联动右侧分层关节面板
                if app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                    Watch(value: app.handref.viewport_tool) => draft.handref_torso_joints_open.set(true)
                }
                if app.handref.selected_torso_joint == 1 || app.handref.selected_torso_joint == 2 {
                    Watch(value: app.handref.selected_torso_joint) => draft.handref_upper_part.set(HandRefUpperPart::Trunk)
                } else if app.handref.selected_torso_joint >= 6 && app.handref.selected_torso_joint <= 8 {
                    Watch(value: app.handref.selected_torso_joint) => draft.handref_upper_part.set(HandRefUpperPart::ArmLeft)
                } else if app.handref.selected_torso_joint >= 3 && app.handref.selected_torso_joint <= 5 {
                    Watch(value: app.handref.selected_torso_joint) => draft.handref_upper_part.set(HandRefUpperPart::ArmRight)
                } else if app.handref.selected_torso_joint == 0 {
                    Watch(value: app.handref.selected_torso_joint) => draft.handref_lower_part.set(HandRefLowerPart::Pelvis)
                } else if app.handref.selected_torso_joint >= 13 && app.handref.selected_torso_joint <= 16 {
                    Watch(value: app.handref.selected_torso_joint) => draft.handref_lower_part.set(HandRefLowerPart::LegLeft)
                } else if app.handref.selected_torso_joint >= 9 && app.handref.selected_torso_joint <= 12 {
                    Watch(value: app.handref.selected_torso_joint) => draft.handref_lower_part.set(HandRefLowerPart::LegRight)
                }

                Column(gap: 10, padding: 14) {
                    // 1. 顶栏
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "HandRef 3D",
                                "zh-Hant" => "HandRef 3D",
                                "en" => "HandRef 3D",
                                "ja" => "HandRef 3D",
                                "ko" => "HandRef 3D"
                            },
                            style: headline,
                            lines: 1,
                        )

                        // 主体三段切：手部 | 服装·上 | 服装·下
                        Stack(variant: pref_seg_frame) {
                            Row(gap: 0, align: center) {
                                if app.handref.subject == HandRefSubject::Hands {
                                    Button(
                                        id: hr_subj_hands_on,
                                        label: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手", "ko" => "손" },
                                        height: 24,
                                        variant: pref_seg_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手", "ko" => "손" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_subject(HandRefSubject::Hands)
                                } else {
                                    Button(
                                        id: hr_subj_hands_off,
                                        label: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手", "ko" => "손" },
                                        height: 24,
                                        variant: pref_seg_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手", "ko" => "손" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_subject(HandRefSubject::Hands)
                                }
                                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                if app.handref.subject == HandRefSubject::Upper {
                                    Button(
                                        id: hr_subj_upper_on,
                                        label: tr! { "zh-Hans" => "服装·上", "zh-Hant" => "服裝·上", "en" => "Tops", "ja" => "トップス", "ko" => "상의" },
                                        height: 24,
                                        variant: pref_seg_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "服装·上", "zh-Hant" => "服裝·上", "en" => "Tops", "ja" => "トップス", "ko" => "상의" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_subject(HandRefSubject::Upper)
                                } else {
                                    Button(
                                        id: hr_subj_upper_off,
                                        label: tr! { "zh-Hans" => "服装·上", "zh-Hant" => "服裝·上", "en" => "Tops", "ja" => "トップス", "ko" => "상의" },
                                        height: 24,
                                        variant: pref_seg_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "服装·上", "zh-Hant" => "服裝·上", "en" => "Tops", "ja" => "トップス", "ko" => "상의" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_subject(HandRefSubject::Upper)
                                }
                                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                if app.handref.subject == HandRefSubject::Lower {
                                    Button(
                                        id: hr_subj_lower_on,
                                        label: tr! { "zh-Hans" => "服装·下", "zh-Hant" => "服裝·下", "en" => "Bottoms", "ja" => "ボトムス", "ko" => "하의" },
                                        height: 24,
                                        variant: pref_seg_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "服装·下", "zh-Hant" => "服裝·下", "en" => "Bottoms", "ja" => "ボトムス", "ko" => "하의" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_subject(HandRefSubject::Lower)
                                } else {
                                    Button(
                                        id: hr_subj_lower_off,
                                        label: tr! { "zh-Hans" => "服装·下", "zh-Hant" => "服裝·下", "en" => "Bottoms", "ja" => "ボトムス", "ko" => "하의" },
                                        height: 24,
                                        variant: pref_seg_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "服装·下", "zh-Hant" => "服裝·下", "en" => "Bottoms", "ja" => "ボトムス", "ko" => "하의" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_subject(HandRefSubject::Lower)
                                }
                            }
                        }

                        if app.handref.subject != HandRefSubject::Hands && app.handref.active_cloth_backend != "" {
                            Stack(variant: sharp_tag_accent) {
                                Row(padding_x: 6, padding_y: 2, align: center) {
                                    Text(
                                        content: app.handref.active_cloth_backend,
                                        style: code,
                                        lines: 1,
                                    )
                                }
                            }
                        }

                        Spacer

                        Button(
                            id: hr_open_card,
                            label: tr! { "zh-Hans" => "悬浮小窗", "zh-Hant" => "懸浮小窗", "en" => "Float", "ja" => "小窓", "ko" => "플로팅" },
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "悬浮小窗", "zh-Hant" => "懸浮小窗", "en" => "Float", "ja" => "小窓", "ko" => "플로팅" }, font_size: 12, lines: 1)
                        } => app.host3d_handref_open_card("")
                        Button(
                            id: hr_reset_cam,
                            label: tr! { "zh-Hans" => "复位视角", "zh-Hant" => "重設視角", "en" => "Reset View", "ja" => "視点リセット", "ko" => "시점 초기화" },
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "复位视角", "zh-Hant" => "重設視角", "en" => "Reset View", "ja" => "視点リセット", "ko" => "시점 초기화" }, font_size: 12, lines: 1)
                        } => app.host3d_viewport_reset("handref:studio")
                        Button(
                            id: hr_close_top,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" }, font_size: 12, lines: 1)
                        } => app.close_dialog()
                    }

                    if app.handref.error_message != "" {
                        Stack(variant: sharp_tag_error) {
                            Row(padding_x: 8, padding_y: 4, align: center) {
                                Text(
                                    content: app.handref.error_message,
                                    style: caption,
                                    color: status.error,
                                    lines: 1,
                                )
                            }
                        }
                    }

                    Divider

                    // 2. 主内容区：左 3D 视口 + 快捷操作条 | 右参数工作台
                    Row(gap: 12) {
                        // 左侧视口与快捷操作条
                        Column(gap: 8) {
                            if app.handref.subject == HandRefSubject::Hands {
                                Row(gap: 6, align: center) {
                                    Button(
                                        id: hr_fit_photo_file,
                                        label: tr! { "zh-Hans" => "照片识手", "zh-Hant" => "照片識手", "en" => "Fit Photo", "ja" => "写真から認識", "ko" => "사진 인식" },
                                        pick: draft.handref_photo_file,
                                        files: ".png .jpg .jpeg .webp",
                                        enabled: !app.handref.photo_fitting,
                                        variant: sharp_btn,
                                    ) => draft.handref_photo_pick_trigger.add(1)
                                    Button(
                                        id: hr_fit_photo_clip,
                                        label: tr! { "zh-Hans" => "剪贴板识手", "zh-Hant" => "剪貼簿識手", "en" => "Paste Photo", "ja" => "クリップボード", "ko" => "클립보드" },
                                        enabled: !app.handref.photo_fitting,
                                        variant: sharp_btn,
                                    ) => app.host3d_handref_fit_photo_clipboard()
                                    if app.handref.photo_fitting {
                                        Progress(style: bar)
                                    }
                                    Spacer
                                    if !app.handref.has_task_model && !app.handref.downloading_model {
                                        Button(
                                            id: hr_dl_task_quick,
                                            label: tr! { "zh-Hans" => "下载识手模型", "zh-Hant" => "下載識手模型", "en" => "Get Model", "ja" => "認識モデル取得", "ko" => "모델 다운로드" },
                                            variant: sharp_micro,
                                        ) {
                                            Text(content: tr! { "zh-Hans" => "下载识手模型", "zh-Hant" => "下載識手模型", "en" => "Get Model", "ja" => "認識モデル取得", "ko" => "모델 다운로드" }, font_size: 11, lines: 1)
                                        } => app.host3d_handref_download_task_model()
                                    }
                                }
                            } else {
                                Row(gap: 6, align: center) {
                                    Stack(variant: pref_seg_frame) {
                                        Row(gap: 0, align: center) {
                                            if app.handref.viewport_tool == HandRefViewportTool::Orbit {
                                                Button(
                                                    id: hr_tool_orbit_on,
                                                    label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" },
                                                    height: 24,
                                                    variant: pref_seg_active,
                                                ) {
                                                    Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" }, font_size: 12, lines: 1)
                                                } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::Orbit)
                                            } else {
                                                Button(
                                                    id: hr_tool_orbit_off,
                                                    label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" },
                                                    height: 24,
                                                    variant: pref_seg_idle,
                                                ) {
                                                    Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Orbit", "ja" => "回転", "ko" => "회전" }, font_size: 12, lines: 1)
                                                } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::Orbit)
                                            }
                                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                            if app.handref.viewport_tool == HandRefViewportTool::PullCloth {
                                                Button(
                                                    id: hr_tool_pull_on,
                                                    label: tr! { "zh-Hans" => "拽布", "zh-Hant" => "拽布", "en" => "Pull Cloth", "ja" => "布を引く", "ko" => "천 당기기" },
                                                    height: 24,
                                                    variant: pref_seg_active,
                                                ) {
                                                    Text(content: tr! { "zh-Hans" => "拽布", "zh-Hant" => "拽布", "en" => "Pull Cloth", "ja" => "布を引く", "ko" => "천 당기기" }, font_size: 12, lines: 1)
                                                } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::PullCloth)
                                            } else {
                                                Button(
                                                    id: hr_tool_pull_off,
                                                    label: tr! { "zh-Hans" => "拽布", "zh-Hant" => "拽布", "en" => "Pull Cloth", "ja" => "布を引く", "ko" => "천 당기기" },
                                                    height: 24,
                                                    variant: pref_seg_idle,
                                                ) {
                                                    Text(content: tr! { "zh-Hans" => "拽布", "zh-Hant" => "拽布", "en" => "Pull Cloth", "ja" => "布を引く", "ko" => "천 당기기" }, font_size: 12, lines: 1)
                                                } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::PullCloth)
                                            }
                                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                            if app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                                                Button(
                                                    id: hr_tool_joint_on,
                                                    label: tr! { "zh-Hans" => "调关节", "zh-Hant" => "調關節", "en" => "Joints", "ja" => "関節", "ko" => "관절" },
                                                    height: 24,
                                                    variant: pref_seg_active,
                                                ) {
                                                    Text(content: tr! { "zh-Hans" => "调关节", "zh-Hant" => "調關節", "en" => "Joints", "ja" => "関節", "ko" => "관절" }, font_size: 12, lines: 1)
                                                } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::FineTuneJoints)
                                            } else {
                                                Button(
                                                    id: hr_tool_joint_off,
                                                    label: tr! { "zh-Hans" => "调关节", "zh-Hant" => "調關節", "en" => "Joints", "ja" => "関節", "ko" => "관절" },
                                                    height: 24,
                                                    variant: pref_seg_idle,
                                                ) {
                                                    Text(content: tr! { "zh-Hans" => "调关节", "zh-Hant" => "調關節", "en" => "Joints", "ja" => "関節", "ko" => "관절" }, font_size: 12, lines: 1)
                                                } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::FineTuneJoints)
                                            }
                                        }
                                    }
                                    Spacer
                                    Button(
                                        id: hr_redrape,
                                        label: tr! { "zh-Hans" => "重铺", "zh-Hant" => "重鋪", "en" => "Redrape", "ja" => "掛け直す", "ko" => "재배치" },
                                        variant: sharp_btn,
                                    ) => app.host3d_handref_redrape_cloth()
                                    if app.handref.cloth_sim_running {
                                        Button(
                                            id: hr_sim_pause,
                                            label: tr! { "zh-Hans" => "暂停", "zh-Hant" => "暫停", "en" => "Pause", "ja" => "一時停止", "ko" => "일시정지" },
                                            variant: sharp_btn,
                                        ) => app.host3d_handref_set_cloth_sim_running(false)
                                    } else {
                                        Button(
                                            id: hr_sim_resume,
                                            label: tr! { "zh-Hans" => "继续", "zh-Hant" => "繼續", "en" => "Resume", "ja" => "再開", "ko" => "재개" },
                                            variant: sharp_primary,
                                        ) => app.host3d_handref_set_cloth_sim_running(true)
                                    }
                                }
                            }

                            // 中间零拷贝 3D 视口
                            Stack(height: 490) {
                                viewport_3d_host(
                                    app: app,
                                    vp_id: "handref:studio",
                                    vp_revision: app.handref.studio_viewport_revision,
                                    is_six_view: false,
                                    fallback: app.handref.studio_viewport_url,
                                )
                            }

                            // 视口底部方向快捷栏（对齐 Toolbar.ts）
                            if app.handref.subject == HandRefSubject::Hands {
                                Row(gap: 4, align: center) {
                                    Button(
                                        id: hr_cam_palm,
                                        label: tr! { "zh-Hans" => "掌心", "zh-Hant" => "掌心", "en" => "Palm", "ja" => "手のひら", "ko" => "손바닥" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "掌心", "zh-Hant" => "掌心", "en" => "Palm", "ja" => "手のひら", "ko" => "손바닥" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("palm")
                                    Button(
                                        id: hr_cam_back,
                                        label: tr! { "zh-Hans" => "手背", "zh-Hant" => "手背", "en" => "Back", "ja" => "手の甲", "ko" => "손등" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "手背", "zh-Hant" => "手背", "en" => "Back", "ja" => "手の甲", "ko" => "손등" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("back")
                                    Button(
                                        id: hr_cam_thumb,
                                        label: tr! { "zh-Hans" => "拇指侧", "zh-Hant" => "拇指側", "en" => "Thumb", "ja" => "親指側", "ko" => "엄지측" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "拇指侧", "zh-Hant" => "拇指側", "en" => "Thumb", "ja" => "親指側", "ko" => "엄지측" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("thumb")
                                    Button(
                                        id: hr_cam_pinky,
                                        label: tr! { "zh-Hans" => "小指侧", "zh-Hant" => "小指側", "en" => "Pinky", "ja" => "小指側", "ko" => "소지측" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "小指侧", "zh-Hant" => "小指側", "en" => "Pinky", "ja" => "小指側", "ko" => "소지측" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("pinky")
                                    Button(
                                        id: hr_cam_back34,
                                        label: tr! { "zh-Hans" => "3/4", "zh-Hant" => "3/4", "en" => "3/4", "ja" => "3/4", "ko" => "3/4" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "3/4", "zh-Hant" => "3/4", "en" => "3/4", "ja" => "3/4", "ko" => "3/4" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("back-34")
                                    Button(
                                        id: hr_cam_front,
                                        label: tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "正面", "ko" => "정면" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "正面", "ko" => "정면" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("front")
                                }
                            } else {
                                Row(gap: 4, align: center) {
                                    Button(
                                        id: hr_gcam_front,
                                        label: tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "正面", "ko" => "정면" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "正面", "zh-Hant" => "正面", "en" => "Front", "ja" => "正面", "ko" => "정면" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("front")
                                    Button(
                                        id: hr_gcam_back,
                                        label: tr! { "zh-Hans" => "背面", "zh-Hant" => "背面", "en" => "Back", "ja" => "背面", "ko" => "뒷면" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "背面", "zh-Hant" => "背面", "en" => "Back", "ja" => "背面", "ko" => "뒷면" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("back")
                                    Button(
                                        id: hr_gcam_left,
                                        label: tr! { "zh-Hans" => "左侧", "zh-Hant" => "左側", "en" => "Left", "ja" => "左側", "ko" => "좌측" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "左侧", "zh-Hant" => "左側", "en" => "Left", "ja" => "左側", "ko" => "좌측" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("thumb")
                                    Button(
                                        id: hr_gcam_right,
                                        label: tr! { "zh-Hans" => "右侧", "zh-Hant" => "右側", "en" => "Right", "ja" => "右側", "ko" => "우측" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "右侧", "zh-Hant" => "右側", "en" => "Right", "ja" => "右側", "ko" => "우측" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("pinky")
                                    Button(
                                        id: hr_gcam_34,
                                        label: tr! { "zh-Hans" => "3/4", "zh-Hant" => "3/4", "en" => "3/4", "ja" => "3/4", "ko" => "3/4" },
                                        width: fill,
                                        variant: sharp_micro,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "3/4", "zh-Hant" => "3/4", "en" => "3/4", "ja" => "3/4", "ko" => "3/4" }, font_size: 11, lines: 1)
                                    } => app.host3d_handref_set_camera_view_preset("palm")
                                }
                            }
                        }

                        Divider

                        // 右侧参数工作台
                        Stack(width: 376, height: 556) {
                            Column(gap: 10) {
                                Row(gap: 4, align: center) {
                                    if draft.handref_tab == HandRefTab::Pose {
                                        Button(
                                            id: hr_tab_pose_on,
                                            label: tr! { "zh-Hans" => "姿态", "zh-Hant" => "姿態", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) {
                                            Text(content: tr! { "zh-Hans" => "姿态", "zh-Hant" => "姿態", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" }, font_size: 12, lines: 1)
                                        } => draft.handref_tab.set(HandRefTab::Pose)
                                    } else {
                                        Button(
                                            id: hr_tab_pose_off,
                                            label: tr! { "zh-Hans" => "姿态", "zh-Hant" => "姿態", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) {
                                            Text(content: tr! { "zh-Hans" => "姿态", "zh-Hant" => "姿態", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" }, font_size: 12, lines: 1)
                                        } => draft.handref_tab.set(HandRefTab::Pose)
                                    }
                                    if draft.handref_tab == HandRefTab::ShadingLighting {
                                        Button(
                                            id: hr_tab_shade_on,
                                            label: tr! { "zh-Hans" => "着色与打光", "zh-Hant" => "著色與打光", "en" => "Shading & Light", "ja" => "陰影・照明", "ko" => "음영·조명" },
                                            width: fill,
                                            variant: view_toggle_active,
                                        ) {
                                            Text(content: tr! { "zh-Hans" => "着色与打光", "zh-Hant" => "著色與打光", "en" => "Shading & Light", "ja" => "陰影・照明", "ko" => "음영·조명" }, font_size: 12, lines: 1)
                                        } => draft.handref_tab.set(HandRefTab::ShadingLighting)
                                    } else {
                                        Button(
                                            id: hr_tab_shade_off,
                                            label: tr! { "zh-Hans" => "着色与打光", "zh-Hant" => "著色與打光", "en" => "Shading & Light", "ja" => "陰影・照明", "ko" => "음영·조명" },
                                            width: fill,
                                            variant: sharp_btn,
                                        ) {
                                            Text(content: tr! { "zh-Hans" => "着色与打光", "zh-Hant" => "著色與打光", "en" => "Shading & Light", "ja" => "陰影・照明", "ko" => "음영·조명" }, font_size: 12, lines: 1)
                                        } => draft.handref_tab.set(HandRefTab::ShadingLighting)
                                    }
                                }

                                ScrollView {
                                    match draft.handref_tab {
                                        HandRefTab::Pose => {
                                            if app.handref.subject == HandRefSubject::Hands {
                                                handref_hands_pose_panel(app: app)
                                            } else {
                                                handref_garment_pose_panel(app: app)
                                            }
                                        }
                                        HandRefTab::ShadingLighting => {
                                            handref_shading_lighting_panel(app: app)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Divider

                    // 3. 底栏（烘焙与输出常驻条）
                    Row(gap: 8, align: center) {
                        Stack(variant: pref_seg_frame) {
                            Row(gap: 0, align: center) {
                                if app.handref.bake_resolution == HandRefBakeResolution::R512 {
                                    Button(
                                        id: hr_res_512_on,
                                        label: tr! { "zh-Hans" => "512", "zh-Hant" => "512", "en" => "512", "ja" => "512", "ko" => "512" },
                                        height: 24,
                                        variant: pref_seg_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "512", "zh-Hant" => "512", "en" => "512", "ja" => "512", "ko" => "512" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_bake_options(HandRefBakeResolution::R512, app.handref.bake_include_bg)
                                } else {
                                    Button(
                                        id: hr_res_512_off,
                                        label: tr! { "zh-Hans" => "512", "zh-Hant" => "512", "en" => "512", "ja" => "512", "ko" => "512" },
                                        height: 24,
                                        variant: pref_seg_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "512", "zh-Hant" => "512", "en" => "512", "ja" => "512", "ko" => "512" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_bake_options(HandRefBakeResolution::R512, app.handref.bake_include_bg)
                                }
                                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                if app.handref.bake_resolution == HandRefBakeResolution::R1024 {
                                    Button(
                                        id: hr_res_1024_on,
                                        label: tr! { "zh-Hans" => "1024", "zh-Hant" => "1024", "en" => "1024", "ja" => "1024", "ko" => "1024" },
                                        height: 24,
                                        variant: pref_seg_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "1024", "zh-Hant" => "1024", "en" => "1024", "ja" => "1024", "ko" => "1024" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_bake_options(HandRefBakeResolution::R1024, app.handref.bake_include_bg)
                                } else {
                                    Button(
                                        id: hr_res_1024_off,
                                        label: tr! { "zh-Hans" => "1024", "zh-Hant" => "1024", "en" => "1024", "ja" => "1024", "ko" => "1024" },
                                        height: 24,
                                        variant: pref_seg_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "1024", "zh-Hant" => "1024", "en" => "1024", "ja" => "1024", "ko" => "1024" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_bake_options(HandRefBakeResolution::R1024, app.handref.bake_include_bg)
                                }
                                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                if app.handref.bake_resolution == HandRefBakeResolution::R2048 {
                                    Button(
                                        id: hr_res_2048_on,
                                        label: tr! { "zh-Hans" => "2048", "zh-Hant" => "2048", "en" => "2048", "ja" => "2048", "ko" => "2048" },
                                        height: 24,
                                        variant: pref_seg_active,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "2048", "zh-Hant" => "2048", "en" => "2048", "ja" => "2048", "ko" => "2048" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_bake_options(HandRefBakeResolution::R2048, app.handref.bake_include_bg)
                                } else {
                                    Button(
                                        id: hr_res_2048_off,
                                        label: tr! { "zh-Hans" => "2048", "zh-Hant" => "2048", "en" => "2048", "ja" => "2048", "ko" => "2048" },
                                        height: 24,
                                        variant: pref_seg_idle,
                                    ) {
                                        Text(content: tr! { "zh-Hans" => "2048", "zh-Hant" => "2048", "en" => "2048", "ja" => "2048", "ko" => "2048" }, font_size: 12, lines: 1)
                                    } => app.host3d_handref_set_bake_options(HandRefBakeResolution::R2048, app.handref.bake_include_bg)
                                }
                            }
                        }

                        Switch(
                            id: hr_bake_bg,
                            label: tr! { "zh-Hans" => "带背景", "zh-Hant" => "帶背景", "en" => "Background", "ja" => "背景を含める", "ko" => "배경 포함" },
                            checked: app.handref.bake_include_bg,
                            style: checkbox,
                        ) => app.host3d_handref_set_bake_options(app.handref.bake_resolution, app.handref.bake_include_bg)

                        if app.handref.busy_status != "" {
                            Stack(variant: sharp_tag_success) {
                                Row(padding_x: 6, padding_y: 2, align: center) {
                                    Text(
                                        content: app.handref.busy_status,
                                        style: caption2,
                                        color: status.success,
                                        lines: 1,
                                    )
                                }
                            }
                        }

                        Spacer

                        Button(
                            id: hr_export_png,
                            label: tr! { "zh-Hans" => "导出 PNG", "zh-Hant" => "匯出 PNG", "en" => "Export PNG", "ja" => "PNG 書出", "ko" => "PNG 내보내기" },
                            save: draft.export_handref_path,
                            suggested_name: tr! { "zh-Hans" => "handref_ref.png", "zh-Hant" => "handref_ref.png", "en" => "handref_ref.png", "ja" => "handref_ref.png", "ko" => "handref_ref.png" },
                            variant: sharp_btn,
                        ) => app.host3d_handref_export_png(draft.export_handref_path)

                        Button(
                            id: hr_add_ref,
                            label: tr! { "zh-Hans" => "设为参考图", "zh-Hant" => "設為參考圖", "en" => "To Reference", "ja" => "資料に追加", "ko" => "레퍼런스 추가" },
                            variant: sharp_btn,
                        ) => app.host3d_handref_add_as_reference()

                        Button(
                            id: hr_bake_canvas,
                            label: tr! { "zh-Hans" => "烘焙到画布", "zh-Hant" => "烘焙到畫布", "en" => "Bake to Canvas", "ja" => "キャンバスへ", "ko" => "캔버스에 베이크" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.host3d_handref_bake_to_canvas()
                    }
                }
            }
        } => app.close_dialog()
    }
}
