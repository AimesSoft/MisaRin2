//! HandRef 3D 参考工作台弹窗（`DialogKind::HandRefStudio`）。
//!
//! 严格对齐 HandRef Web (`Panel.ts` / `TopBar.ts` / `Toolbar.ts` / `ClothArchiveDialog.ts`)
//! 并遵循 `let-layout-explain` 原则：零冗余说明文字、零裸浮点数输出、由分组与布局直接表达层级。

use crate::plugin_ui::*;
use crate::state::{
    HandRefFingerFilter, HandRefFingerJointFilter, HandRefLowerPart, HandRefTab, HandRefUpperPart,
    StudioDraft,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, HandRefBakeResolution, HandRefGarmentKind, HandRefHandSide, HandRefHandStyle,
    HandRefHandsMode, HandRefShadingMode, HandRefShirtFit, HandRefShirtSleeve, HandRefSubject,
    HandRefUpperFigure, HandRefViewportTool,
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

// =============================================================================
// 1. 手部姿态面板（对齐 Panel.ts:81-115, 272-391）
// =============================================================================

#[component]
fn handref_hands_pose_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // 单手 / 双手 & 左右手
            Row(gap: 6, align: center) {
                Stack(variant: pref_seg_frame) {
                    Row(gap: 0, align: center) {
                        if app.handref.hands_mode == HandRefHandsMode::Single {
                            Button(
                                id: hr_hm_single_on,
                                label: tr! { "zh-Hans" => "单手", "zh-Hant" => "單手", "en" => "One Hand", "ja" => "片手", "ko" => "한 손" },
                                height: 24,
                                variant: pref_seg_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "单手", "zh-Hant" => "單手", "en" => "One Hand", "ja" => "片手", "ko" => "한 손" }, font_size: 12, lines: 1)
                            } => app.host3d_handref_set_hands_mode(HandRefHandsMode::Single)
                        } else {
                            Button(
                                id: hr_hm_single_off,
                                label: tr! { "zh-Hans" => "单手", "zh-Hant" => "單手", "en" => "One Hand", "ja" => "片手", "ko" => "한 손" },
                                height: 24,
                                variant: pref_seg_idle,
                            ) {
                                Text(content: tr! { "zh-Hans" => "单手", "zh-Hant" => "單手", "en" => "One Hand", "ja" => "片手", "ko" => "한 손" }, font_size: 12, lines: 1)
                            } => app.host3d_handref_set_hands_mode(HandRefHandsMode::Single)
                        }
                        Stack(variant: pref_rule_line, width: 1, height: 24) {}
                        if app.handref.hands_mode == HandRefHandsMode::Both {
                            Button(
                                id: hr_hm_both_on,
                                label: tr! { "zh-Hans" => "双手", "zh-Hant" => "雙手", "en" => "Both", "ja" => "両手", "ko" => "양손" },
                                height: 24,
                                variant: pref_seg_active,
                            ) {
                                Text(content: tr! { "zh-Hans" => "双手", "zh-Hant" => "雙手", "en" => "Both", "ja" => "両手", "ko" => "양손" }, font_size: 12, lines: 1)
                            } => app.host3d_handref_set_hands_mode(HandRefHandsMode::Both)
                        } else {
                            Button(
                                id: hr_hm_both_off,
                                label: tr! { "zh-Hans" => "双手", "zh-Hant" => "雙手", "en" => "Both", "ja" => "両手", "ko" => "양손" },
                                height: 24,
                                variant: pref_seg_idle,
                            ) {
                                Text(content: tr! { "zh-Hans" => "双手", "zh-Hant" => "雙手", "en" => "Both", "ja" => "両手", "ko" => "양손" }, font_size: 12, lines: 1)
                            } => app.host3d_handref_set_hands_mode(HandRefHandsMode::Both)
                        }
                    }
                }

                Spacer

                if app.handref.hands_mode == HandRefHandsMode::Single {
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if app.handref.single_side == HandRefHandSide::Left {
                                Button(
                                    id: hr_ss_left_on,
                                    label: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" },
                                    height: 24,
                                    variant: pref_seg_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_single_side(HandRefHandSide::Left)
                            } else {
                                Button(
                                    id: hr_ss_left_off,
                                    label: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" },
                                    height: 24,
                                    variant: pref_seg_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_single_side(HandRefHandSide::Left)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if app.handref.single_side == HandRefHandSide::Right {
                                Button(
                                    id: hr_ss_right_on,
                                    label: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" },
                                    height: 24,
                                    variant: pref_seg_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_single_side(HandRefHandSide::Right)
                            } else {
                                Button(
                                    id: hr_ss_right_off,
                                    label: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" },
                                    height: 24,
                                    variant: pref_seg_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_single_side(HandRefHandSide::Right)
                            }
                        }
                    }
                } else {
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if app.handref.edit_side == HandRefHandSide::Left {
                                Button(
                                    id: hr_es_left_on,
                                    label: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" },
                                    height: 24,
                                    variant: pref_seg_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_edit_side(HandRefHandSide::Left)
                            } else {
                                Button(
                                    id: hr_es_left_off,
                                    label: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" },
                                    height: 24,
                                    variant: pref_seg_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_edit_side(HandRefHandSide::Left)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if app.handref.edit_side == HandRefHandSide::Right {
                                Button(
                                    id: hr_es_right_on,
                                    label: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" },
                                    height: 24,
                                    variant: pref_seg_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_edit_side(HandRefHandSide::Right)
                            } else {
                                Button(
                                    id: hr_es_right_off,
                                    label: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" },
                                    height: 24,
                                    variant: pref_seg_idle,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, font_size: 12, lines: 1)
                                } => app.host3d_handref_set_edit_side(HandRefHandSide::Right)
                            }
                        }
                    }
                }
            }

            // 手模类型：真人 / BJD / 块面
            Row(gap: 4, align: center) {
                if app.handref.hand_style == HandRefHandStyle::Realistic {
                    Button(
                        id: hr_style_real_on,
                        label: tr! { "zh-Hans" => "真人", "zh-Hant" => "真人", "en" => "Realistic", "ja" => "リアル", "ko" => "사실적" },
                        width: fill,
                        variant: view_toggle_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "真人", "zh-Hant" => "真人", "en" => "Realistic", "ja" => "リアル", "ko" => "사실적" }, font_size: 12, lines: 1)
                    } => app.host3d_handref_set_hand_style(HandRefHandStyle::Realistic)
                } else {
                    Button(
                        id: hr_style_real_off,
                        label: tr! { "zh-Hans" => "真人", "zh-Hant" => "真人", "en" => "Realistic", "ja" => "リアル", "ko" => "사실적" },
                        width: fill,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "真人", "zh-Hant" => "真人", "en" => "Realistic", "ja" => "リアル", "ko" => "사실적" }, font_size: 12, lines: 1)
                    } => app.host3d_handref_set_hand_style(HandRefHandStyle::Realistic)
                }
                if app.handref.hand_style == HandRefHandStyle::Doll {
                    Button(
                        id: hr_style_doll_on,
                        label: tr! { "zh-Hans" => "BJD", "zh-Hant" => "BJD", "en" => "BJD", "ja" => "BJD", "ko" => "BJD" },
                        width: fill,
                        variant: view_toggle_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "BJD", "zh-Hant" => "BJD", "en" => "BJD", "ja" => "BJD", "ko" => "BJD" }, font_size: 12, lines: 1)
                    } => app.host3d_handref_set_hand_style(HandRefHandStyle::Doll)
                } else {
                    Button(
                        id: hr_style_doll_off,
                        label: tr! { "zh-Hans" => "BJD", "zh-Hant" => "BJD", "en" => "BJD", "ja" => "BJD", "ko" => "BJD" },
                        width: fill,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "BJD", "zh-Hant" => "BJD", "en" => "BJD", "ja" => "BJD", "ko" => "BJD" }, font_size: 12, lines: 1)
                    } => app.host3d_handref_set_hand_style(HandRefHandStyle::Doll)
                }
                if app.handref.hand_style == HandRefHandStyle::Planar {
                    Button(
                        id: hr_style_planar_on,
                        label: tr! { "zh-Hans" => "块面", "zh-Hant" => "塊面", "en" => "Planar", "ja" => "面構成", "ko" => "평면 블록" },
                        width: fill,
                        variant: view_toggle_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "块面", "zh-Hant" => "塊面", "en" => "Planar", "ja" => "面構成", "ko" => "평면 블록" }, font_size: 12, lines: 1)
                    } => app.host3d_handref_set_hand_style(HandRefHandStyle::Planar)
                } else {
                    Button(
                        id: hr_style_planar_off,
                        label: tr! { "zh-Hans" => "块面", "zh-Hant" => "塊面", "en" => "Planar", "ja" => "面構成", "ko" => "평면 블록" },
                        width: fill,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "块面", "zh-Hant" => "塊面", "en" => "Planar", "ja" => "面構成", "ko" => "평면 블록" }, font_size: 12, lines: 1)
                    } => app.host3d_handref_set_hand_style(HandRefHandStyle::Planar)
                }
            }

            // 骨感仅在真人手模下显示（不暴露裸 f64）
            if app.handref.hand_style == HandRefHandStyle::Realistic {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "骨感", "zh-Hant" => "骨感", "en" => "Boniness", "ja" => "骨格", "ko" => "골격감" },
                        style: caption,
                        lines: 1,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "柔", "zh-Hant" => "柔", "en" => "Soft", "ja" => "柔", "ko" => "유" },
                        style: caption2,
                        emphasis: secondary,
                        lines: 1,
                    )
                    Slider(
                        id: hr_boniness_sl,
                        label: tr! { "zh-Hans" => "骨感", "zh-Hant" => "骨感", "en" => "Boniness", "ja" => "骨格", "ko" => "골격감" },
                        label_hidden: true,
                        current: app.handref.boniness,
                        continuous: true,
                        min: 0.0,
                        max: 1.0,
                        step: 0.02,
                    ) => app.host3d_handref_set_boniness(app.handref.boniness)
                    Text(
                        content: tr! { "zh-Hans" => "骨", "zh-Hant" => "骨", "en" => "Bony", "ja" => "骨", "ko" => "골" },
                        style: caption2,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
            }

            Divider

            // 16 种手势预设 + 镜像 / 重置
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "手型", "zh-Hant" => "手型", "en" => "Presets", "ja" => "手の形", "ko" => "손 모양" },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Button(
                    id: hr_hand_mirror,
                    label: tr! { "zh-Hans" => "镜像", "zh-Hant" => "鏡像", "en" => "Mirror", "ja" => "反転", "ko" => "대칭" },
                    height: 24,
                    variant: sharp_micro,
                ) {
                    Text(content: tr! { "zh-Hans" => "镜像", "zh-Hant" => "鏡像", "en" => "Mirror", "ja" => "反転", "ko" => "대칭" }, font_size: 11, lines: 1)
                } => app.host3d_handref_mirror_hand_pose()
                Button(
                    id: hr_hand_reset,
                    label: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                    height: 24,
                    variant: sharp_micro,
                ) {
                    Text(content: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" }, font_size: 11, lines: 1)
                } => app.host3d_handref_reset_hand_pose()
            }

            Flow(gap: 4) {
                ForEach(items: app.handref.hand_presets, key: id) |p| {
                    if p.id == app.handref.active_hand_preset_id {
                        Button(
                            id: hr_hp_on,
                            label: p.label,
                            variant: view_toggle_active,
                        ) {
                            Text(content: p.label, font_size: 11, lines: 1)
                        } => app.host3d_handref_apply_hand_preset(p.id)
                    } else {
                        Button(
                            id: hr_hp_off,
                            label: p.label,
                            variant: sharp_micro,
                        ) {
                            Text(content: p.label, font_size: 11, lines: 1)
                        } => app.host3d_handref_apply_hand_preset(p.id)
                    }
                }
            }

            Divider

            // 可折叠手部关节微调：第一级五指 -> 第二级指节 -> 整数度滑块
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "关节微调", "zh-Hant" => "關節微調", "en" => "Fine-tune Joints", "ja" => "関節微調整", "ko" => "관절 미세조정" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                if draft.handref_hand_joints_open {
                    Button(
                        id: hr_hj_fold_close,
                        label: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, font_size: 11, lines: 1)
                    } => draft.handref_hand_joints_open.set(false)
                } else {
                    Button(
                        id: hr_hj_fold_open,
                        label: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" }, font_size: 11, lines: 1)
                    } => draft.handref_hand_joints_open.set(true)
                }
            }

            if draft.handref_hand_joints_open {
                Column(gap: 8) {
                    // 第一级：五指选择
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if draft.handref_finger == HandRefFingerFilter::Thumb {
                                Button(id: hr_fg_thumb_on, label: tr! { "zh-Hans" => "拇指", "zh-Hant" => "拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "拇指", "zh-Hant" => "拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Thumb)
                            } else {
                                Button(id: hr_fg_thumb_off, label: tr! { "zh-Hans" => "拇指", "zh-Hant" => "拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "拇指", "zh-Hant" => "拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Thumb)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_finger == HandRefFingerFilter::Index {
                                Button(id: hr_fg_index_on, label: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差", "ko" => "검지" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差", "ko" => "검지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Index)
                            } else {
                                Button(id: hr_fg_index_off, label: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差", "ko" => "검지" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差", "ko" => "검지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Index)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_finger == HandRefFingerFilter::Middle {
                                Button(id: hr_fg_mid_on, label: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Mid", "ja" => "中指", "ko" => "중지" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Mid", "ja" => "中指", "ko" => "중지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Middle)
                            } else {
                                Button(id: hr_fg_mid_off, label: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Mid", "ja" => "中指", "ko" => "중지" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Mid", "ja" => "中指", "ko" => "중지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Middle)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_finger == HandRefFingerFilter::Ring {
                                Button(id: hr_fg_ring_on, label: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Ring)
                            } else {
                                Button(id: hr_fg_ring_off, label: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Ring)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_finger == HandRefFingerFilter::Pinky {
                                Button(id: hr_fg_pinky_on, label: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Pinky)
                            } else {
                                Button(id: hr_fg_pinky_off, label: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger.set(HandRefFingerFilter::Pinky)
                            }
                        }
                    }

                    // 第二级：当前手指的指节筛选
                    Row(gap: 4, align: center) {
                        if draft.handref_finger_joint == HandRefFingerJointFilter::All
                            || ((draft.handref_finger == HandRefFingerFilter::Index || draft.handref_finger == HandRefFingerFilter::Middle) && draft.handref_finger_joint == HandRefFingerJointFilter::Cmc)
                            || (draft.handref_finger == HandRefFingerFilter::Thumb && draft.handref_finger_joint == HandRefFingerJointFilter::Dip)
                        {
                            Button(id: hr_fj_all_on, label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" }, font_size: 11, lines: 1) }
                                => draft.handref_finger_joint.set(HandRefFingerJointFilter::All)
                        } else {
                            Button(id: hr_fj_all_off, label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "全て", "ko" => "전체" }, font_size: 11, lines: 1) }
                                => draft.handref_finger_joint.set(HandRefFingerJointFilter::All)
                        }

                        if draft.handref_finger == HandRefFingerFilter::Thumb
                            || draft.handref_finger == HandRefFingerFilter::Ring
                            || draft.handref_finger == HandRefFingerFilter::Pinky
                        {
                            if draft.handref_finger_joint == HandRefFingerJointFilter::Cmc {
                                Button(id: hr_fj_cmc_on, label: tr! { "zh-Hans" => "腕掌", "zh-Hant" => "腕掌", "en" => "CMC", "ja" => "CM", "ko" => "CMC" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "腕掌", "zh-Hant" => "腕掌", "en" => "CMC", "ja" => "CM", "ko" => "CMC" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Cmc)
                            } else {
                                Button(id: hr_fj_cmc_off, label: tr! { "zh-Hans" => "腕掌", "zh-Hant" => "腕掌", "en" => "CMC", "ja" => "CM", "ko" => "CMC" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "腕掌", "zh-Hant" => "腕掌", "en" => "CMC", "ja" => "CM", "ko" => "CMC" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Cmc)
                            }
                        }

                        if draft.handref_finger_joint == HandRefFingerJointFilter::Mcp {
                            Button(id: hr_fj_mcp_on, label: tr! { "zh-Hans" => "掌指", "zh-Hant" => "掌指", "en" => "MCP", "ja" => "MP", "ko" => "MCP" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "掌指", "zh-Hant" => "掌指", "en" => "MCP", "ja" => "MP", "ko" => "MCP" }, font_size: 11, lines: 1) }
                                => draft.handref_finger_joint.set(HandRefFingerJointFilter::Mcp)
                        } else {
                            Button(id: hr_fj_mcp_off, label: tr! { "zh-Hans" => "掌指", "zh-Hant" => "掌指", "en" => "MCP", "ja" => "MP", "ko" => "MCP" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "掌指", "zh-Hant" => "掌指", "en" => "MCP", "ja" => "MP", "ko" => "MCP" }, font_size: 11, lines: 1) }
                                => draft.handref_finger_joint.set(HandRefFingerJointFilter::Mcp)
                        }

                        if draft.handref_finger == HandRefFingerFilter::Thumb {
                            if draft.handref_finger_joint == HandRefFingerJointFilter::Pip {
                                Button(id: hr_fj_ip_on, label: tr! { "zh-Hans" => "指间", "zh-Hant" => "指間", "en" => "IP", "ja" => "IP", "ko" => "IP" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "指间", "zh-Hant" => "指間", "en" => "IP", "ja" => "IP", "ko" => "IP" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Pip)
                            } else {
                                Button(id: hr_fj_ip_off, label: tr! { "zh-Hans" => "指间", "zh-Hant" => "指間", "en" => "IP", "ja" => "IP", "ko" => "IP" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "指间", "zh-Hant" => "指間", "en" => "IP", "ja" => "IP", "ko" => "IP" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Pip)
                            }
                        } else {
                            if draft.handref_finger_joint == HandRefFingerJointFilter::Pip {
                                Button(id: hr_fj_pip_on, label: tr! { "zh-Hans" => "近节", "zh-Hant" => "近節", "en" => "PIP", "ja" => "第2", "ko" => "PIP" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "近节", "zh-Hant" => "近節", "en" => "PIP", "ja" => "第2", "ko" => "PIP" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Pip)
                            } else {
                                Button(id: hr_fj_pip_off, label: tr! { "zh-Hans" => "近节", "zh-Hant" => "近節", "en" => "PIP", "ja" => "第2", "ko" => "PIP" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "近节", "zh-Hant" => "近節", "en" => "PIP", "ja" => "第2", "ko" => "PIP" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Pip)
                            }
                            if draft.handref_finger_joint == HandRefFingerJointFilter::Dip {
                                Button(id: hr_fj_dip_on, label: tr! { "zh-Hans" => "远节", "zh-Hant" => "遠節", "en" => "DIP", "ja" => "第1", "ko" => "DIP" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "远节", "zh-Hant" => "遠節", "en" => "DIP", "ja" => "第1", "ko" => "DIP" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Dip)
                            } else {
                                Button(id: hr_fj_dip_off, label: tr! { "zh-Hans" => "远节", "zh-Hant" => "遠節", "en" => "DIP", "ja" => "第1", "ko" => "DIP" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "远节", "zh-Hant" => "遠節", "en" => "DIP", "ja" => "第1", "ko" => "DIP" }, font_size: 11, lines: 1) }
                                    => draft.handref_finger_joint.set(HandRefFingerJointFilter::Dip)
                            }
                        }
                    }

                    // 自由度滑块列表（右侧严格显示整数 value_deg_int）
                    Column(gap: 6) {
                        ForEach(items: app.handref.hand_dof_sliders, key: index) |s| {
                            match draft.handref_finger {
                                HandRefFingerFilter::Thumb => {
                                    if s.index >= 0 && s.index <= 4 {
                                        if draft.handref_finger_joint == HandRefFingerJointFilter::All || draft.handref_finger_joint == HandRefFingerJointFilter::Dip {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: true,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        } else if (draft.handref_finger_joint == HandRefFingerJointFilter::Cmc && s.joint_id == "cmc")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Mcp && s.joint_id == "mcp")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Pip && s.joint_id == "ip")
                                        {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: false,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        }
                                    }
                                }
                                HandRefFingerFilter::Index => {
                                    if s.index >= 5 && s.index <= 8 {
                                        if draft.handref_finger_joint == HandRefFingerJointFilter::All || draft.handref_finger_joint == HandRefFingerJointFilter::Cmc {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: true,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        } else if (draft.handref_finger_joint == HandRefFingerJointFilter::Mcp && s.joint_id == "mcp")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Pip && s.joint_id == "pip")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Dip && s.joint_id == "dip")
                                        {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: false,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        }
                                    }
                                }
                                HandRefFingerFilter::Middle => {
                                    if s.index >= 9 && s.index <= 12 {
                                        if draft.handref_finger_joint == HandRefFingerJointFilter::All || draft.handref_finger_joint == HandRefFingerJointFilter::Cmc {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: true,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        } else if (draft.handref_finger_joint == HandRefFingerJointFilter::Mcp && s.joint_id == "mcp")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Pip && s.joint_id == "pip")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Dip && s.joint_id == "dip")
                                        {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: false,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        }
                                    }
                                }
                                HandRefFingerFilter::Ring => {
                                    if s.index >= 13 && s.index <= 17 {
                                        if draft.handref_finger_joint == HandRefFingerJointFilter::All {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: true,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        } else if (draft.handref_finger_joint == HandRefFingerJointFilter::Cmc && s.joint_id == "cmc")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Mcp && s.joint_id == "mcp")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Pip && s.joint_id == "pip")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Dip && s.joint_id == "dip")
                                        {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: false,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        }
                                    }
                                }
                                HandRefFingerFilter::Pinky => {
                                    if s.index >= 18 && s.index <= 22 {
                                        if draft.handref_finger_joint == HandRefFingerJointFilter::All {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: true,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        } else if (draft.handref_finger_joint == HandRefFingerJointFilter::Cmc && s.joint_id == "cmc")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Mcp && s.joint_id == "mcp")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Pip && s.joint_id == "pip")
                                            || (draft.handref_finger_joint == HandRefFingerJointFilter::Dip && s.joint_id == "dip")
                                        {
                                            handref_dof_slider_row(
                                                app: app,
                                                idx: s.index,
                                                joint_label: s.joint_label,
                                                dof_label: s.dof_label,
                                                show_joint_prefix: false,
                                                val_deg: s.value_deg,
                                                val_deg_int: s.value_deg_int,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Divider

            // 照片识手外置模型紧凑管理区（未安装模型或下载中自动展开，就绪后可收起保持版面干净）
            Row(gap: 4, align: center) {
                if app.handref.has_task_model {
                    Stack(variant: sharp_tag_success) {
                        Row(padding_x: 5, padding_y: 2, align: center) {
                            Text(
                                content: tr! { "zh-Hans" => "基础 ✓", "zh-Hant" => "基礎 ✓", "en" => "Base ✓", "ja" => "基本 ✓", "ko" => "기본 ✓" },
                                style: caption2,
                                color: status.success,
                                lines: 1,
                            )
                        }
                    }
                } else {
                    Stack(variant: sharp_tag) {
                        Row(padding_x: 5, padding_y: 2, align: center) {
                            Text(
                                content: tr! { "zh-Hans" => "基础", "zh-Hant" => "基礎", "en" => "Base", "ja" => "基本", "ko" => "기본" },
                                style: caption2,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                }
                if app.handref.has_pose_prior {
                    Stack(variant: sharp_tag_success) {
                        Row(padding_x: 5, padding_y: 2, align: center) {
                            Text(
                                content: tr! { "zh-Hans" => "先验 ✓", "zh-Hant" => "先驗 ✓", "en" => "Prior ✓", "ja" => "事前 ✓", "ko" => "사전 ✓" },
                                style: caption2,
                                color: status.success,
                                lines: 1,
                            )
                        }
                    }
                } else {
                    Stack(variant: sharp_tag) {
                        Row(padding_x: 5, padding_y: 2, align: center) {
                            Text(
                                content: tr! { "zh-Hans" => "先验", "zh-Hant" => "先驗", "en" => "Prior", "ja" => "事前", "ko" => "사전" },
                                style: caption2,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                }
                if app.handref.has_order_model {
                    Stack(variant: sharp_tag_success) {
                        Row(padding_x: 5, padding_y: 2, align: center) {
                            Text(
                                content: tr! { "zh-Hans" => "遮挡 ✓", "zh-Hant" => "遮擋 ✓", "en" => "Order ✓", "ja" => "前後 ✓", "ko" => "가림 ✓" },
                                style: caption2,
                                color: status.success,
                                lines: 1,
                            )
                        }
                    }
                } else {
                    Stack(variant: sharp_tag) {
                        Row(padding_x: 5, padding_y: 2, align: center) {
                            Text(
                                content: tr! { "zh-Hans" => "遮挡", "zh-Hant" => "遮擋", "en" => "Order", "ja" => "前後", "ko" => "가림" },
                                style: caption2,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                }

                Spacer

                if app.handref.has_task_model && !app.handref.downloading_model {
                    if draft.handref_photo_models_open {
                        Button(
                            id: hr_pm_hide,
                            label: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, font_size: 11, lines: 1)
                        } => draft.handref_photo_models_open.set(false)
                    } else {
                        Button(
                            id: hr_pm_show,
                            label: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Models", "ja" => "モデル", "ko" => "모델" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Models", "ja" => "モデル", "ko" => "모델" }, font_size: 11, lines: 1)
                        } => draft.handref_photo_models_open.set(true)
                    }
                }
            }

            if app.handref.downloading_model {
                Progress(value: app.handref.download_progress, total: 1.0, style: bar)
            }

            if !app.handref.has_task_model || app.handref.downloading_model || draft.handref_photo_models_open {
                Row(gap: 4, align: center) {
                    Button(
                        id: hr_dl_task,
                        label: tr! { "zh-Hans" => "下载基础模型", "zh-Hant" => "下載基礎模型", "en" => "Download Base", "ja" => "基本モデル取得", "ko" => "기본 모델 받기" },
                        enabled: !app.handref.downloading_model,
                        width: fill,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "下载基础模型", "zh-Hant" => "下載基礎模型", "en" => "Download Base", "ja" => "基本モデル取得", "ko" => "기본 모델 받기" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_download_task_model()
                    Button(
                        id: hr_import_model,
                        label: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
                        pick: draft.handref_model_file,
                        files: ".task .gzip .json",
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" }, font_size: 11, lines: 1)
                    } => draft.handref_model_pick_trigger.add(1)
                    Button(
                        id: hr_open_models_dir,
                        label: tr! { "zh-Hans" => "目录", "zh-Hant" => "目錄", "en" => "Folder", "ja" => "フォルダ", "ko" => "폴더" },
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "目录", "zh-Hant" => "目錄", "en" => "Folder", "ja" => "フォルダ", "ko" => "폴더" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_open_models_dir()
                }
            }

            if app.handref.photo_status != "" {
                Text(
                    content: app.handref.photo_status,
                    style: caption2,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        }
    }
}

/// 单个手部自由度滑块行：绑定解剖角度上下限，右侧严格使用 `val_deg_int` 整数显示 `{d}°`。
#[component]
fn handref_dof_slider_row(
    app: misarin::Client,
    idx: i64,
    #[content] joint_label: String,
    #[content] dof_label: String,
    show_joint_prefix: bool,
    val_deg: f64,
    val_deg_int: i64,
) -> impl View {
    ui! {
        Column(gap: 2) {
            Row(align: center) {
                if show_joint_prefix {
                    Text(
                        content: tr! {
                            "zh-Hans" => "{j} · {d}",
                            "zh-Hant" => "{j} · {d}",
                            "en" => "{j} · {d}",
                            "ja" => "{j} · {d}",
                            "ko" => "{j} · {d}";
                            j: joint_label,
                            d: dof_label
                        },
                        style: caption,
                        lines: 1,
                    )
                } else {
                    Text(content: dof_label, style: caption, lines: 1)
                }
                Spacer
                Text(
                    content: tr! {
                        "zh-Hans" => "{d}°",
                        "zh-Hant" => "{d}°",
                        "en" => "{d}°",
                        "ja" => "{d}°",
                        "ko" => "{d}°";
                        d: val_deg_int
                    },
                    style: code,
                    emphasis: secondary,
                )
            }
            if idx == 0 {
                Slider(id: hr_dof_0, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -30.0, max: 70.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 1 {
                Slider(id: hr_dof_1, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 70.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 2 || idx == 6 || idx == 10 || idx == 15 || idx == 20 {
                Slider(id: hr_dof_spread, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -30.0, max: 30.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 3 {
                Slider(id: hr_dof_3, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -25.0, max: 105.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 4 {
                Slider(id: hr_dof_4, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 90.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 5 || idx == 9 || idx == 14 || idx == 19 {
                Slider(id: hr_dof_mcp, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 100.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 7 || idx == 11 || idx == 16 || idx == 21 {
                Slider(id: hr_dof_pip, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -8.0, max: 115.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 13 {
                Slider(id: hr_dof_13, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -3.0, max: 15.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else if idx == 18 {
                Slider(id: hr_dof_18, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -3.0, max: 25.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            } else {
                Slider(id: hr_dof_dip, label: dof_label, label_hidden: true, current: val_deg, continuous: true, min: -20.0, max: 90.0, step: 1.0)
                    => app.host3d_handref_set_hand_dof(idx, val_deg)
            }
        }
    }
}

// =============================================================================
// 2. 服装与人台姿态面板（对齐 Panel.ts:118-266）
// =============================================================================

#[component]
fn handref_garment_pose_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // A. 人台姿势预设 + 分层关节微调（置顶，与视口「调关节」零滚动直连）
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "人台姿势", "zh-Hant" => "人台姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                if app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                    Button(
                        id: hr_tj_gizmo_on,
                        label: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" },
                        height: 22,
                        variant: view_toggle_active,
                    ) {
                        Text(content: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::Orbit)
                } else {
                    Button(
                        id: hr_tj_gizmo_off,
                        label: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "3D 轴", "zh-Hant" => "3D 軸", "en" => "3D Gizmo", "ja" => "3D軸", "ko" => "3D 축" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_set_viewport_tool(HandRefViewportTool::FineTuneJoints)
                }
                if draft.handref_torso_joints_open || app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                    if app.handref.viewport_tool != HandRefViewportTool::FineTuneJoints {
                        Button(
                            id: hr_tj_fold_close,
                            label: tr! { "zh-Hans" => "收起微调", "zh-Hant" => "收起微調", "en" => "Hide Joints", "ja" => "関節を閉じる", "ko" => "관절 접기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "收起微调", "zh-Hant" => "收起微調", "en" => "Hide Joints", "ja" => "関節を閉じる", "ko" => "관절 접기" }, font_size: 11, lines: 1)
                        } => draft.handref_torso_joints_open.set(false)
                    }
                } else {
                    Button(
                        id: hr_tj_fold_open,
                        label: tr! { "zh-Hans" => "关节微调", "zh-Hant" => "關節微調", "en" => "Joints", "ja" => "関節調整", "ko" => "관절 조정" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "关节微调", "zh-Hant" => "關節微調", "en" => "Joints", "ja" => "関節調整", "ko" => "관절 조정" }, font_size: 11, lines: 1)
                    } => draft.handref_torso_joints_open.set(true)
                }
            }

            Flow(gap: 4) {
                ForEach(items: app.handref.torso_presets, key: id) |p| {
                    if p.id == app.handref.active_torso_preset_id {
                        Button(
                            id: hr_tp_on,
                            label: p.label,
                            variant: view_toggle_active,
                        ) {
                            Text(content: p.label, font_size: 11, lines: 1)
                        } => app.host3d_handref_apply_torso_preset(p.id)
                    } else {
                        Button(
                            id: hr_tp_off,
                            label: p.label,
                            variant: sharp_micro,
                        ) {
                            Text(content: p.label, font_size: 11, lines: 1)
                        } => app.host3d_handref_apply_torso_preset(p.id)
                    }
                }
            }

            if draft.handref_torso_joints_open || app.handref.viewport_tool == HandRefViewportTool::FineTuneJoints {
                handref_torso_joints_editor(app: app)
            }

            Divider

            // B. 服装款式、版型、纽扣/裙长与面料调校
            if app.handref.subject == HandRefSubject::Upper {
                // 上装款式：衬衫 / 大衣 / 羽绒服
                Row(gap: 4, align: center) {
                    if app.handref.upper_kind == HandRefGarmentKind::Shirt {
                        Button(id: hr_uk_shirt_on, label: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Shirt)
                    } else {
                        Button(id: hr_uk_shirt_off, label: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "衬衫", "zh-Hant" => "襯衫", "en" => "Shirt", "ja" => "シャツ", "ko" => "셔츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Shirt)
                    }
                    if app.handref.upper_kind == HandRefGarmentKind::Coat {
                        Button(id: hr_uk_coat_on, label: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Coat)
                    } else {
                        Button(id: hr_uk_coat_off, label: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "大衣", "zh-Hant" => "大衣", "en" => "Coat", "ja" => "コート", "ko" => "코트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Coat)
                    }
                    if app.handref.upper_kind == HandRefGarmentKind::Down {
                        Button(id: hr_uk_down_on, label: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Down)
                    } else {
                        Button(id: hr_uk_down_off, label: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "羽绒服", "zh-Hant" => "羽絨服", "en" => "Down", "ja" => "ダウン", "ko" => "패딩" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Down)
                    }
                }

                // 男款 / 女款
                Row(gap: 4, align: center) {
                    if app.handref.upper_figure == HandRefUpperFigure::Male {
                        Button(id: hr_fig_m_on, label: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Male)
                    } else {
                        Button(id: hr_fig_m_off, label: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "男款", "zh-Hant" => "男款", "en" => "Men's", "ja" => "メンズ", "ko" => "남성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Male)
                    }
                    if app.handref.upper_figure == HandRefUpperFigure::Female {
                        Button(id: hr_fig_f_on, label: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Female)
                    } else {
                        Button(id: hr_fig_f_off, label: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "女款", "zh-Hant" => "女款", "en" => "Women's", "ja" => "レディース", "ko" => "여성" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_upper_figure(HandRefUpperFigure::Female)
                    }
                }

                // 衬衫专属：版型 + 袖长 + 1–7 纽扣
                if app.handref.upper_kind == HandRefGarmentKind::Shirt {
                    Row(gap: 4, align: center) {
                        if app.handref.shirt_fit == HandRefShirtFit::Slim {
                            Button(id: hr_sf_slim_on, label: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Slim, app.handref.shirt_sleeve)
                        } else {
                            Button(id: hr_sf_slim_off, label: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "修身", "zh-Hant" => "修身", "en" => "Slim", "ja" => "スリム", "ko" => "슬림" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Slim, app.handref.shirt_sleeve)
                        }
                        if app.handref.shirt_fit == HandRefShirtFit::Regular {
                            Button(id: hr_sf_reg_on, label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Regular, app.handref.shirt_sleeve)
                        } else {
                            Button(id: hr_sf_reg_off, label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Regular", "ja" => "標準", "ko" => "표준" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Regular, app.handref.shirt_sleeve)
                        }
                        if app.handref.shirt_fit == HandRefShirtFit::Loose {
                            Button(id: hr_sf_loose_on, label: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Loose, app.handref.shirt_sleeve)
                        } else {
                            Button(id: hr_sf_loose_off, label: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "宽松", "zh-Hant" => "寬鬆", "en" => "Loose", "ja" => "ゆったり", "ko" => "루즈" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(HandRefShirtFit::Loose, app.handref.shirt_sleeve)
                        }
                    }

                    Row(gap: 4, align: center) {
                        if app.handref.shirt_sleeve == HandRefShirtSleeve::Long {
                            Button(id: hr_sl_long_on, label: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Long)
                        } else {
                            Button(id: hr_sl_long_off, label: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "长袖", "zh-Hant" => "長袖", "en" => "Long Sleeve", "ja" => "長袖", "ko" => "긴팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Long)
                        }
                        if app.handref.shirt_sleeve == HandRefShirtSleeve::Short {
                            Button(id: hr_sl_short_on, label: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Short)
                        } else {
                            Button(id: hr_sl_short_off, label: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "短袖", "zh-Hant" => "短袖", "en" => "Short Sleeve", "ja" => "半袖", "ko" => "반팔" }, font_size: 12, lines: 1) }
                                => app.host3d_handref_set_shirt_options(app.handref.shirt_fit, HandRefShirtSleeve::Short)
                        }
                    }

                    Row(gap: 4, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "纽扣", "zh-Hant" => "鈕扣", "en" => "Buttons", "ja" => "ボタン", "ko" => "단추" },
                            style: caption,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Button(
                            id: hr_sb_all_close,
                            label: tr! { "zh-Hans" => "全扣", "zh-Hant" => "全扣", "en" => "All On", "ja" => "全留め", "ko" => "모두 잠금" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "全扣", "zh-Hant" => "全扣", "en" => "All On", "ja" => "全留め", "ko" => "모두 잠금" }, font_size: 11, lines: 1)
                        } => app.host3d_handref_set_shirt_unbuttoned_mask(0)
                        Button(
                            id: hr_sb_open_collar,
                            label: tr! { "zh-Hans" => "解领口", "zh-Hant" => "解領口", "en" => "Collar", "ja" => "襟開け", "ko" => "깃 풀기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "解领口", "zh-Hant" => "解領口", "en" => "Collar", "ja" => "襟開け", "ko" => "깃 풀기" }, font_size: 11, lines: 1)
                        } => app.host3d_handref_set_shirt_unbuttoned_mask(3)
                        Button(
                            id: hr_sb_all_open,
                            label: tr! { "zh-Hans" => "全解", "zh-Hant" => "全解", "en" => "Open", "ja" => "全開", "ko" => "모두 풀기" },
                            height: 22,
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "全解", "zh-Hant" => "全解", "en" => "Open", "ja" => "全開", "ko" => "모두 풀기" }, font_size: 11, lines: 1)
                        } => app.host3d_handref_set_shirt_unbuttoned_mask(127)
                    }
                    handref_shirt_buttons_row(app: app, mask: app.handref.shirt_unbuttoned_mask)
                }
            } else {
                // 下装款式：百褶裙 / 长裙 / 西裤
                Row(gap: 4, align: center) {
                    if app.handref.lower_kind == HandRefGarmentKind::Pleated {
                        Button(id: hr_lk_pl_on, label: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
                    } else {
                        Button(id: hr_lk_pl_off, label: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "百褶裙", "zh-Hant" => "百褶裙", "en" => "Pleated", "ja" => "プリーツ", "ko" => "플리츠" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Pleated)
                    }
                    if app.handref.lower_kind == HandRefGarmentKind::Skirt {
                        Button(id: hr_lk_sk_on, label: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Skirt)
                    } else {
                        Button(id: hr_lk_sk_off, label: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "长裙", "zh-Hant" => "長裙", "en" => "Long Skirt", "ja" => "ロング", "ko" => "롱스커트" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Skirt)
                    }
                    if app.handref.lower_kind == HandRefGarmentKind::Trousers {
                        Button(id: hr_lk_tr_on, label: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Trousers)
                    } else {
                        Button(id: hr_lk_tr_off, label: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "西裤", "zh-Hant" => "西褲", "en" => "Trousers", "ja" => "スラックス", "ko" => "슬랙스" }, font_size: 12, lines: 1) }
                            => app.host3d_handref_set_garment_kind(HandRefGarmentKind::Trousers)
                    }
                }

                // 百褶裙裙长：绑定整数 pleated_length_int
                if app.handref.lower_kind == HandRefGarmentKind::Pleated {
                    Column(gap: 2) {
                        Row(align: center) {
                            Text(content: tr! { "zh-Hans" => "裙长", "zh-Hant" => "裙長", "en" => "Length", "ja" => "丈", "ko" => "기장" }, style: caption)
                            Spacer
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{cm} cm",
                                    "zh-Hant" => "{cm} cm",
                                    "en" => "{cm} cm",
                                    "ja" => "{cm} cm",
                                    "ko" => "{cm} cm";
                                    cm: app.handref.pleated_length_int
                                },
                                style: code,
                                emphasis: secondary,
                            )
                        }
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "短", "zh-Hant" => "短", "en" => "Short", "ja" => "短", "ko" => "단" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: hr_pleated_len,
                                label: tr! { "zh-Hans" => "裙长", "zh-Hant" => "裙長", "en" => "Length", "ja" => "丈", "ko" => "기장" },
                                label_hidden: true,
                                current: app.handref.pleated_length_cm,
                                continuous: true,
                                min: 30.0,
                                max: 85.0,
                                step: 1.0,
                            ) => app.host3d_handref_set_pleated_length(app.handref.pleated_length_cm)
                            Text(content: tr! { "zh-Hans" => "长", "zh-Hant" => "長", "en" => "Long", "ja" => "長", "ko" => "장" }, style: caption2, emphasis: secondary)
                        }
                    }
                }
            }

            // 面料软硬（对数 log2 -2.0..=2.0，右侧显示 fabric_stiffness_label 如 ×1.00，两端 软/硬）
            Column(gap: 2) {
                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "面料软硬", "zh-Hant" => "布料軟硬", "en" => "Stiffness", "ja" => "生地の硬さ", "ko" => "원단 강도" }, style: caption)
                    Spacer
                    Text(
                        content: app.handref.fabric_stiffness_label,
                        style: code,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "软", "zh-Hant" => "軟", "en" => "Soft", "ja" => "柔", "ko" => "연" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_fab_stiff_log2,
                        label: tr! { "zh-Hans" => "面料软硬", "zh-Hant" => "布料軟硬", "en" => "Stiffness", "ja" => "生地の硬さ", "ko" => "원단 강도" },
                        label_hidden: true,
                        current: app.handref.fabric_stiffness_log2,
                        continuous: true,
                        min: -2.0,
                        max: 2.0,
                        step: 0.05,
                    ) => app.host3d_handref_set_fabric_stiffness_log2(app.handref.fabric_stiffness_log2)
                    Text(content: tr! { "zh-Hans" => "硬", "zh-Hant" => "硬", "en" => "Crisp", "ja" => "硬", "ko" => "경" }, style: caption2, emphasis: secondary)
                }
            }

            // 折痕锐度（右侧显示整数百分比 fabric_sharpness_pct，两端 圆/利）
            Column(gap: 2) {
                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "折痕锐度", "zh-Hant" => "摺痕銳度", "en" => "Creases", "ja" => "折り目", "ko" => "주름 예리도" }, style: caption)
                    Spacer
                    Text(
                        content: tr! {
                            "zh-Hans" => "{p}%",
                            "zh-Hant" => "{p}%",
                            "en" => "{p}%",
                            "ja" => "{p}%",
                            "ko" => "{p}%";
                            p: app.handref.fabric_sharpness_pct
                        },
                        style: code,
                        emphasis: secondary,
                    )
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "圆", "zh-Hant" => "圓", "en" => "Round", "ja" => "丸", "ko" => "원" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_fab_sharp,
                        label: tr! { "zh-Hans" => "折痕锐度", "zh-Hant" => "摺痕銳度", "en" => "Creases", "ja" => "折り目", "ko" => "주름 예리도" },
                        label_hidden: true,
                        current: app.handref.fabric_sharpness,
                        continuous: true,
                        min: 0.0,
                        max: 1.0,
                        step: 0.02,
                    ) => app.host3d_handref_set_fabric_tuning(app.handref.fabric_stiffness, app.handref.fabric_sharpness)
                    Text(content: tr! { "zh-Hans" => "利", "zh-Hant" => "利", "en" => "Sharp", "ja" => "鋭", "ko" => "예" }, style: caption2, emphasis: secondary)
                }
            }

            // C. 下装风力（wind_speed <= 0.01 时自动隐藏风向与风中定格）
            if app.handref.subject == HandRefSubject::Lower {
                Divider

                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "风速", "zh-Hant" => "風速", "en" => "Wind", "ja" => "風速", "ko" => "풍속" }, style: caption)
                    Text(content: tr! { "zh-Hans" => "无风", "zh-Hant" => "無風", "en" => "Calm", "ja" => "無風", "ko" => "무풍" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_wind_speed,
                        label: tr! { "zh-Hans" => "风速", "zh-Hant" => "風速", "en" => "Wind", "ja" => "風速", "ko" => "풍속" },
                        label_hidden: true,
                        current: app.handref.wind_speed,
                        continuous: true,
                        min: 0.0,
                        max: 6.0,
                        step: 0.1,
                    ) => app.host3d_handref_set_wind(app.handref.wind_speed, app.handref.wind_azimuth_deg, app.handref.wind_held)
                    Text(content: tr! { "zh-Hans" => "强风", "zh-Hant" => "強風", "en" => "Strong", "ja" => "強風", "ko" => "강풍" }, style: caption2, emphasis: secondary)
                }

                if app.handref.wind_speed > 0.01 {
                    Row(gap: 4, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "风向", "zh-Hant" => "風向", "en" => "From", "ja" => "風向", "ko" => "풍향" },
                            style: caption,
                            emphasis: secondary,
                        )
                        if app.handref.wind_azimuth_deg >= -45.0 && app.handref.wind_azimuth_deg < 45.0 {
                            Button(id: hr_wd_f_on, label: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 0.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_f_off, label: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "前", "zh-Hant" => "前", "en" => "Front", "ja" => "前", "ko" => "앞" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 0.0, app.handref.wind_held)
                        }
                        if app.handref.wind_azimuth_deg >= 45.0 && app.handref.wind_azimuth_deg < 135.0 {
                            Button(id: hr_wd_l_on, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 90.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_l_off, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 90.0, app.handref.wind_held)
                        }
                        if app.handref.wind_azimuth_deg >= 135.0 && app.handref.wind_azimuth_deg < 225.0 {
                            Button(id: hr_wd_b_on, label: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 180.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_b_off, label: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "Back", "ja" => "後", "ko" => "뒤" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 180.0, app.handref.wind_held)
                        }
                        if app.handref.wind_azimuth_deg >= 225.0 || app.handref.wind_azimuth_deg < -45.0 {
                            Button(id: hr_wd_r_on, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 270.0, app.handref.wind_held)
                        } else {
                            Button(id: hr_wd_r_off, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.host3d_handref_set_wind(app.handref.wind_speed, 270.0, app.handref.wind_held)
                        }
                    }

                    Slider(
                        id: hr_wind_az,
                        label: tr! { "zh-Hans" => "风向角度", "zh-Hant" => "風向角度", "en" => "Wind Angle", "ja" => "風向角", "ko" => "풍향 각도" },
                        label_hidden: true,
                        current: app.handref.wind_azimuth_deg,
                        continuous: true,
                        min: 0.0,
                        max: 360.0,
                        step: 5.0,
                    ) => app.host3d_handref_set_wind(app.handref.wind_speed, app.handref.wind_azimuth_deg, app.handref.wind_held)

                    Switch(
                        id: hr_wind_held,
                        label: tr! { "zh-Hans" => "风中定格", "zh-Hant" => "風中定格", "en" => "Freeze in Wind", "ja" => "風で静止", "ko" => "바람 고정" },
                        checked: app.handref.wind_held,
                        style: checkbox,
                    ) => app.host3d_handref_set_wind(app.handref.wind_speed, app.handref.wind_azimuth_deg, app.handref.wind_held)
                }
            }

            Divider

            // D. 布形存档（placeholder 显示 suggested_archive_name，留空也可一键保存，保存后自动清空输入框刷新下一建议名）
            Watch(value: app.handref.suggested_archive_name) => draft.handref_archive_name.set("")
            Text(
                content: tr! { "zh-Hans" => "布形存档", "zh-Hant" => "布形存檔", "en" => "Folds Archive", "ja" => "褶の保存", "ko" => "주름 저장" },
                style: caption,
                emphasis: secondary,
            )
            Row(gap: 4, align: center) {
                TextInput(
                    id: hr_arch_name,
                    label: tr! { "zh-Hans" => "存档名称", "zh-Hant" => "存檔名稱", "en" => "Save Name", "ja" => "保存名", "ko" => "저장 이름" },
                    label_hidden: true,
                    prompt: tr! {
                        "zh-Hans" => "{s}",
                        "zh-Hant" => "{s}",
                        "en" => "{s}",
                        "ja" => "{s}",
                        "ko" => "{s}";
                        s: app.handref.suggested_archive_name
                    },
                    value: draft.handref_archive_name,
                ) => app.host3d_handref_save_cloth_archive(draft.handref_archive_name)
                Button(
                    id: hr_arch_save,
                    label: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                    variant: sharp_btn,
                ) => app.host3d_handref_save_cloth_archive(draft.handref_archive_name)
            }
            ForEach(items: app.handref.cloth_archives, key: id) |item| {
                Row(gap: 4, align: center) {
                    Button(
                        id: hr_arch_item_load,
                        label: item.label,
                        width: fill,
                        variant: sharp_micro,
                    ) {
                        Text(content: item.label, font_size: 11, lines: 1)
                    } => app.host3d_handref_load_cloth_archive(item.id)
                    Button(
                        id: hr_arch_item_del,
                        label: tr! { "zh-Hans" => "×", "zh-Hant" => "×", "en" => "×", "ja" => "×", "ko" => "×" },
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "×", "zh-Hant" => "×", "en" => "×", "ja" => "×", "ko" => "×" }, font_size: 11, lines: 1)
                    } => app.host3d_handref_delete_cloth_archive(item.id)
                }
            }
            if app.handref.cloth_archive_status != "" {
                Text(
                    content: app.handref.cloth_archive_status,
                    style: caption2,
                    emphasis: secondary,
                    lines: 1,
                )
            }
        }
    }
}

/// 人台分层关节微调面板（上装：躯干 | 左臂 | 右臂；下装：骨盆 | 左腿 | 右腿），双向联动 3D 视口关节弧线 Gizmo。
#[component]
fn handref_torso_joints_editor(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: sharp_tag) {
            Column(gap: 8, padding: 8) {
                if app.handref.subject == HandRefSubject::Upper {
                    // 第一层：躯干 | 左臂 | 右臂
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if draft.handref_upper_part == HandRefUpperPart::Trunk {
                                Button(id: hr_up_trunk_on, label: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::Trunk)
                            } else {
                                Button(id: hr_up_trunk_off, label: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "躯干", "zh-Hant" => "軀幹", "en" => "Torso", "ja" => "胴体", "ko" => "몸통" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::Trunk)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_upper_part == HandRefUpperPart::ArmLeft {
                                Button(id: hr_up_arml_on, label: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmLeft)
                            } else {
                                Button(id: hr_up_arml_off, label: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "左臂", "zh-Hant" => "左臂", "en" => "L Arm", "ja" => "左腕", "ko" => "왼팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmLeft)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_upper_part == HandRefUpperPart::ArmRight {
                                Button(id: hr_up_armr_on, label: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmRight)
                            } else {
                                Button(id: hr_up_armr_off, label: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "右臂", "zh-Hant" => "右臂", "en" => "R Arm", "ja" => "右腕", "ko" => "오른팔" }, font_size: 12, lines: 1) }
                                    => draft.handref_upper_part.set(HandRefUpperPart::ArmRight)
                            }
                        }
                    }

                    // 第二层：具体关节选择芯片 + 对应自由度滑块
                    match draft.handref_upper_part {
                        HandRefUpperPart::Trunk => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 1, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 2, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.part_id == "trunk" {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefUpperPart::ArmLeft => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 6, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 6 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 7, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 8, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 7 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefUpperPart::ArmRight => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 3, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 3 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 4, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 5, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 4 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                    }
                } else {
                    // 下装第一层：骨盆 | 左腿 | 右腿
                    Stack(variant: pref_seg_frame) {
                        Row(gap: 0, align: center) {
                            if draft.handref_lower_part == HandRefLowerPart::Pelvis {
                                Button(id: hr_lo_pelv_on, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::Pelvis)
                            } else {
                                Button(id: hr_lo_pelv_off, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::Pelvis)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_lower_part == HandRefLowerPart::LegLeft {
                                Button(id: hr_lo_legl_on, label: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegLeft)
                            } else {
                                Button(id: hr_lo_legl_off, label: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "左腿", "zh-Hant" => "左腿", "en" => "L Leg", "ja" => "左脚", "ko" => "왼다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegLeft)
                            }
                            Stack(variant: pref_rule_line, width: 1, height: 24) {}
                            if draft.handref_lower_part == HandRefLowerPart::LegRight {
                                Button(id: hr_lo_legr_on, label: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, width: fill, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegRight)
                            } else {
                                Button(id: hr_lo_legr_off, label: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, width: fill, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "右腿", "zh-Hant" => "右腿", "en" => "R Leg", "ja" => "右脚", "ko" => "오른다리" }, font_size: 12, lines: 1) }
                                    => draft.handref_lower_part.set(HandRefLowerPart::LegRight)
                            }
                        }
                    }

                    // 下装第二层：骨盆 / 髋 / 膝 / 踝
                    match draft.handref_lower_part {
                        HandRefLowerPart::Pelvis => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 0, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 0 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefLowerPart::LegLeft => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 13, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 13 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 14, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 14 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 15, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 16, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 15 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                        HandRefLowerPart::LegRight => {
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 9, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 9 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 10, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 10 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                            Divider
                            Row(gap: 4, align: center) {
                                handref_joint_select_chip(app: app, joint_idx: 11, active_joint: app.handref.selected_torso_joint)
                                handref_joint_select_chip(app: app, joint_idx: 12, active_joint: app.handref.selected_torso_joint)
                                Spacer
                            }
                            Column(gap: 6) {
                                ForEach(items: app.handref.torso_dof_sliders, key: index) |s| {
                                    if s.joint_index == 11 {
                                        handref_torso_dof_slider_row(app: app, idx: s.index, val_deg: s.value_deg, val_deg_int: s.value_deg_int)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 可点击的人台关节定位标签：点击即选中对应 3D 视口弧线 Gizmo，再次点击取消选中。
#[component]
fn handref_joint_select_chip(app: misarin::Client, joint_idx: i64, active_joint: i64) -> impl View {
    ui! {
        if joint_idx == 0 {
            if active_joint == 0 {
                Button(id: hr_tjc_0_on, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_0_off, label: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "骨盆", "zh-Hant" => "骨盆", "en" => "Pelvis", "ja" => "骨盤", "ko" => "골반" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(0)
            }
        } else if joint_idx == 1 {
            if active_joint == 1 {
                Button(id: hr_tjc_1_on, label: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_1_off, label: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "胸椎", "zh-Hant" => "胸椎", "en" => "Chest", "ja" => "胸椎", "ko" => "흉추" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(1)
            }
        } else if joint_idx == 2 {
            if active_joint == 2 {
                Button(id: hr_tjc_2_on, label: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_2_off, label: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "颈部", "zh-Hant" => "頸部", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(2)
            }
        } else if joint_idx == 3 {
            if active_joint == 3 {
                Button(id: hr_tjc_3_on, label: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_3_off, label: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右肩", "zh-Hant" => "右肩", "en" => "Shoulder", "ja" => "右肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(3)
            }
        } else if joint_idx == 4 {
            if active_joint == 4 {
                Button(id: hr_tjc_4_on, label: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_4_off, label: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右肘", "zh-Hant" => "右肘", "en" => "Elbow", "ja" => "右肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(4)
            }
        } else if joint_idx == 5 {
            if active_joint == 5 {
                Button(id: hr_tjc_5_on, label: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_5_off, label: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右腕", "zh-Hant" => "右腕", "en" => "Wrist", "ja" => "右手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(5)
            }
        } else if joint_idx == 6 {
            if active_joint == 6 {
                Button(id: hr_tjc_6_on, label: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_6_off, label: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左肩", "zh-Hant" => "左肩", "en" => "Shoulder", "ja" => "左肩", "ko" => "어깨" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(6)
            }
        } else if joint_idx == 7 {
            if active_joint == 7 {
                Button(id: hr_tjc_7_on, label: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_7_off, label: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左肘", "zh-Hant" => "左肘", "en" => "Elbow", "ja" => "左肘", "ko" => "팔꿈치" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(7)
            }
        } else if joint_idx == 8 {
            if active_joint == 8 {
                Button(id: hr_tjc_8_on, label: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_8_off, label: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左腕", "zh-Hant" => "左腕", "en" => "Wrist", "ja" => "左手首", "ko" => "손목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(8)
            }
        } else if joint_idx == 9 {
            if active_joint == 9 {
                Button(id: hr_tjc_9_on, label: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_9_off, label: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右髋", "zh-Hant" => "右髖", "en" => "Hip", "ja" => "右股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(9)
            }
        } else if joint_idx == 10 {
            if active_joint == 10 {
                Button(id: hr_tjc_10_on, label: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_10_off, label: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右膝", "zh-Hant" => "右膝", "en" => "Knee", "ja" => "右膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(10)
            }
        } else if joint_idx == 11 {
            if active_joint == 11 {
                Button(id: hr_tjc_11_on, label: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_11_off, label: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右踝", "zh-Hant" => "右踝", "en" => "Ankle", "ja" => "右足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(11)
            }
        } else if joint_idx == 13 {
            if active_joint == 13 {
                Button(id: hr_tjc_13_on, label: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_13_off, label: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左髋", "zh-Hant" => "左髖", "en" => "Hip", "ja" => "左股関節", "ko" => "고관절" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(13)
            }
        } else if joint_idx == 14 {
            if active_joint == 14 {
                Button(id: hr_tjc_14_on, label: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_14_off, label: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左膝", "zh-Hant" => "左膝", "en" => "Knee", "ja" => "左膝", "ko" => "무릎" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(14)
            }
        } else if joint_idx == 15 {
            if active_joint == 15 {
                Button(id: hr_tjc_15_on, label: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_15_off, label: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左踝", "zh-Hant" => "左踝", "en" => "Ankle", "ja" => "左足首", "ko" => "발목" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(15)
            }
        } else {
            if active_joint == joint_idx {
                Button(id: hr_tjc_toe_on, label: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(-1)
            } else {
                Button(id: hr_tjc_toe_off, label: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "脚尖", "zh-Hant" => "腳尖", "en" => "Toe", "ja" => "つま先", "ko" => "발끝" }, font_size: 11, lines: 1) }
                    => app.host3d_handref_select_torso_joint(joint_idx)
            }
        }
    }
}

/// 单个人台关节自由度滑块行（覆盖全部 27 DOF 精确解剖范围与 5 语言文案，右侧绑定 `val_deg_int` 整数 `{d}°`）。
#[component]
fn handref_torso_dof_slider_row(
    app: misarin::Client,
    idx: i64,
    val_deg: f64,
    val_deg_int: i64,
) -> impl View {
    ui! {
        Column(gap: 2) {
            Row(align: center) {
                if idx == 0 || idx == 2 || idx == 8 || idx == 13 || idx == 18 || idx == 24 {
                    Text(
                        content: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 1 || idx == 3 {
                    Text(
                        content: tr! { "zh-Hans" => "侧弯", "zh-Hant" => "側彎", "en" => "Side Bend", "ja" => "横曲げ", "ko" => "옆굽힘" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 4 {
                    Text(
                        content: tr! { "zh-Hans" => "扭转", "zh-Hant" => "扭轉", "en" => "Twist", "ja" => "ひねり", "ko" => "비틀기" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 5 || idx == 10 || idx == 15 || idx == 21 {
                    Text(
                        content: tr! { "zh-Hans" => "前抬", "zh-Hant" => "前抬", "en" => "Raise Front", "ja" => "前に上げる", "ko" => "앞으로 들기" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 6 || idx == 11 || idx == 16 || idx == 22 {
                    Text(
                        content: tr! { "zh-Hans" => "侧抬", "zh-Hant" => "側抬", "en" => "Raise Side", "ja" => "横に上げる", "ko" => "옆으로 들기" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 7 || idx == 12 || idx == 17 || idx == 20 || idx == 23 || idx == 26 {
                    Text(
                        content: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" },
                        style: caption,
                        lines: 1,
                    )
                } else if idx == 9 || idx == 14 {
                    Text(
                        content: tr! { "zh-Hans" => "旋前", "zh-Hant" => "旋前", "en" => "Pronation", "ja" => "回内", "ko" => "회내" },
                        style: caption,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "勾脚", "zh-Hant" => "勾腳", "en" => "Toes Up", "ja" => "つま先上げ", "ko" => "발끝 들기" },
                        style: caption,
                        lines: 1,
                    )
                }
                Spacer
                Text(
                    content: tr! {
                        "zh-Hans" => "{d}°",
                        "zh-Hant" => "{d}°",
                        "en" => "{d}°",
                        "ja" => "{d}°",
                        "ko" => "{d}°";
                        d: val_deg_int
                    },
                    style: code,
                    emphasis: secondary,
                )
            }

            if idx == 0 {
                Slider(id: hr_td_0, label: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 40.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 1 {
                Slider(id: hr_td_1, label: tr! { "zh-Hans" => "侧弯", "zh-Hant" => "側彎", "en" => "Side Bend", "ja" => "横曲げ", "ko" => "옆굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -25.0, max: 25.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 2 {
                Slider(id: hr_td_2, label: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -45.0, max: 75.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 3 {
                Slider(id: hr_td_3, label: tr! { "zh-Hans" => "侧弯", "zh-Hant" => "側彎", "en" => "Side Bend", "ja" => "横曲げ", "ko" => "옆굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 40.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 4 {
                Slider(id: hr_td_4, label: tr! { "zh-Hans" => "扭转", "zh-Hant" => "扭轉", "en" => "Twist", "ja" => "ひねり", "ko" => "비틀기" }, label_hidden: true, current: val_deg, continuous: true, min: -60.0, max: 60.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 5 || idx == 10 {
                Slider(id: hr_td_sh_f, label: tr! { "zh-Hans" => "前抬", "zh-Hant" => "前抬", "en" => "Raise Front", "ja" => "前に上げる", "ko" => "앞으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -50.0, max: 180.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 6 || idx == 11 {
                Slider(id: hr_td_sh_s, label: tr! { "zh-Hans" => "侧抬", "zh-Hant" => "側抬", "en" => "Raise Side", "ja" => "横に上げる", "ko" => "옆으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -20.0, max: 180.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 7 || idx == 12 {
                Slider(id: hr_td_sh_r, label: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" }, label_hidden: true, current: val_deg, continuous: true, min: -80.0, max: 80.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 8 || idx == 13 || idx == 18 || idx == 24 {
                Slider(id: hr_td_hinge, label: tr! { "zh-Hans" => "弯曲", "zh-Hant" => "彎曲", "en" => "Bend", "ja" => "曲げ", "ko" => "굽힘" }, label_hidden: true, current: val_deg, continuous: true, min: 0.0, max: 150.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 9 || idx == 14 {
                Slider(id: hr_td_pron, label: tr! { "zh-Hans" => "旋前", "zh-Hant" => "旋前", "en" => "Pronation", "ja" => "回内", "ko" => "회내" }, label_hidden: true, current: val_deg, continuous: true, min: -80.0, max: 90.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 15 || idx == 21 {
                Slider(id: hr_td_hip_f, label: tr! { "zh-Hans" => "前抬", "zh-Hant" => "前抬", "en" => "Raise Front", "ja" => "前に上げる", "ko" => "앞으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 125.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 16 || idx == 22 {
                Slider(id: hr_td_hip_s, label: tr! { "zh-Hans" => "侧抬", "zh-Hant" => "側抬", "en" => "Raise Side", "ja" => "横に上げる", "ko" => "옆으로 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -30.0, max: 70.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 17 || idx == 23 {
                Slider(id: hr_td_hip_r, label: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" }, label_hidden: true, current: val_deg, continuous: true, min: -60.0, max: 55.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else if idx == 19 || idx == 25 {
                Slider(id: hr_td_ank_d, label: tr! { "zh-Hans" => "勾脚", "zh-Hant" => "勾腳", "en" => "Toes Up", "ja" => "つま先上げ", "ko" => "발끝 들기" }, label_hidden: true, current: val_deg, continuous: true, min: -60.0, max: 35.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            } else {
                Slider(id: hr_td_ank_r, label: tr! { "zh-Hans" => "内旋", "zh-Hant" => "內旋", "en" => "Inward Turn", "ja" => "内旋", "ko" => "내회전" }, label_hidden: true, current: val_deg, continuous: true, min: -15.0, max: 15.0, step: 1.0)
                    => app.host3d_handref_set_torso_dof(idx, val_deg)
            }
        }
    }
}

/// 单颗衬衫纽扣状态芯片（扣上 = 实心高亮 `view_toggle_active`，解开 = 描边态 `sharp_micro`）。
#[component]
fn handref_shirt_button_chip(
    app: misarin::Client,
    btn_idx: i64,
    btn_num: i64,
    unbuttoned: bool,
) -> impl View {
    ui! {
        if unbuttoned {
            Button(
                id: hr_sb_chip_open,
                label: tr! {
                    "zh-Hans" => "{n}",
                    "zh-Hant" => "{n}",
                    "en" => "{n}",
                    "ja" => "{n}",
                    "ko" => "{n}";
                    n: btn_num
                },
                width: fill,
                variant: sharp_micro,
            ) {
                Text(
                    content: tr! {
                        "zh-Hans" => "{n}",
                        "zh-Hant" => "{n}",
                        "en" => "{n}",
                        "ja" => "{n}",
                        "ko" => "{n}";
                        n: btn_num
                    },
                    font_size: 11,
                    lines: 1,
                )
            } => app.host3d_handref_toggle_shirt_button(btn_idx)
        } else {
            Button(
                id: hr_sb_chip_closed,
                label: tr! {
                    "zh-Hans" => "{n}",
                    "zh-Hant" => "{n}",
                    "en" => "{n}",
                    "ja" => "{n}",
                    "ko" => "{n}";
                    n: btn_num
                },
                width: fill,
                variant: view_toggle_active,
            ) {
                Text(
                    content: tr! {
                        "zh-Hans" => "{n}",
                        "zh-Hant" => "{n}",
                        "en" => "{n}",
                        "ja" => "{n}",
                        "ko" => "{n}";
                        n: btn_num
                    },
                    font_size: 11,
                    lines: 1,
                )
            } => app.host3d_handref_toggle_shirt_button(btn_idx)
        }
    }
}

/// 衬衫 1–7 纽扣一排紧凑状态芯片，复用 `handref_shirt_button_chip` 内联组件。
#[component]
fn handref_shirt_buttons_row(app: misarin::Client, mask: i64) -> impl View {
    ui! {
        Row(gap: 4, align: center) {
            handref_shirt_button_chip(
                app: app,
                btn_idx: 0,
                btn_num: 1,
                unbuttoned: mask == 1 || mask == 3 || mask == 5 || mask == 7 || mask == 9 || mask == 11 || mask == 13 || mask == 15
                    || mask == 17 || mask == 19 || mask == 21 || mask == 23 || mask == 25 || mask == 27 || mask == 29 || mask == 31
                    || mask == 33 || mask == 35 || mask == 37 || mask == 39 || mask == 41 || mask == 43 || mask == 45 || mask == 47
                    || mask == 49 || mask == 51 || mask == 53 || mask == 55 || mask == 57 || mask == 59 || mask == 61 || mask == 63
                    || mask == 65 || mask == 67 || mask == 69 || mask == 71 || mask == 73 || mask == 75 || mask == 77 || mask == 79
                    || mask == 81 || mask == 83 || mask == 85 || mask == 87 || mask == 89 || mask == 91 || mask == 93 || mask == 95
                    || mask == 97 || mask == 99 || mask == 101 || mask == 103 || mask == 105 || mask == 107 || mask == 109 || mask == 111
                    || mask == 113 || mask == 115 || mask == 117 || mask == 119 || mask == 121 || mask == 123 || mask == 125 || mask == 127,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 1,
                btn_num: 2,
                unbuttoned: (mask >= 2 && mask < 4) || (mask >= 6 && mask < 8) || (mask >= 10 && mask < 12) || (mask >= 14 && mask < 16)
                    || (mask >= 18 && mask < 20) || (mask >= 22 && mask < 24) || (mask >= 26 && mask < 28) || (mask >= 30 && mask < 32)
                    || (mask >= 34 && mask < 36) || (mask >= 38 && mask < 40) || (mask >= 42 && mask < 44) || (mask >= 46 && mask < 48)
                    || (mask >= 50 && mask < 52) || (mask >= 54 && mask < 56) || (mask >= 58 && mask < 60) || (mask >= 62 && mask < 64)
                    || (mask >= 66 && mask < 68) || (mask >= 70 && mask < 72) || (mask >= 74 && mask < 76) || (mask >= 78 && mask < 80)
                    || (mask >= 82 && mask < 84) || (mask >= 86 && mask < 88) || (mask >= 90 && mask < 92) || (mask >= 94 && mask < 96)
                    || (mask >= 98 && mask < 100) || (mask >= 102 && mask < 104) || (mask >= 106 && mask < 108) || (mask >= 110 && mask < 112)
                    || (mask >= 114 && mask < 116) || (mask >= 118 && mask < 120) || (mask >= 122 && mask < 124) || mask >= 126,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 2,
                btn_num: 3,
                unbuttoned: (mask >= 4 && mask < 8) || (mask >= 12 && mask < 16) || (mask >= 20 && mask < 24) || (mask >= 28 && mask < 32)
                    || (mask >= 36 && mask < 40) || (mask >= 44 && mask < 48) || (mask >= 52 && mask < 56) || (mask >= 60 && mask < 64)
                    || (mask >= 68 && mask < 72) || (mask >= 76 && mask < 80) || (mask >= 84 && mask < 88) || (mask >= 92 && mask < 96)
                    || (mask >= 100 && mask < 104) || (mask >= 108 && mask < 112) || (mask >= 116 && mask < 120) || mask >= 124,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 3,
                btn_num: 4,
                unbuttoned: (mask >= 8 && mask < 16) || (mask >= 24 && mask < 32) || (mask >= 40 && mask < 48) || (mask >= 56 && mask < 64)
                    || (mask >= 72 && mask < 80) || (mask >= 88 && mask < 96) || (mask >= 104 && mask < 112) || mask >= 120,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 4,
                btn_num: 5,
                unbuttoned: (mask >= 16 && mask < 32) || (mask >= 48 && mask < 64) || (mask >= 80 && mask < 96) || mask >= 112,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 5,
                btn_num: 6,
                unbuttoned: (mask >= 32 && mask < 64) || mask >= 96,
            )
            handref_shirt_button_chip(
                app: app,
                btn_idx: 6,
                btn_num: 7,
                unbuttoned: mask >= 64,
            )
        }
    }
}

// =============================================================================
// 3. 着色、背景、打光与镜头面板（对齐 Panel.ts:450-553）
// =============================================================================

#[component]
fn handref_shading_lighting_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 10) {
            // 着色三段切：写实 | 二分 | 线稿
            Row(gap: 4, align: center) {
                if app.handref.shading_mode == HandRefShadingMode::Skin {
                    Button(id: hr_sm_skin_on, label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Default", "ja" => "標準", "ko" => "기본" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Default", "ja" => "標準", "ko" => "기본" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_set_shading_mode(HandRefShadingMode::Skin)
                } else {
                    Button(id: hr_sm_skin_off, label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Default", "ja" => "標準", "ko" => "기본" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Default", "ja" => "標準", "ko" => "기본" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_set_shading_mode(HandRefShadingMode::Skin)
                }
                if app.handref.shading_mode == HandRefShadingMode::Notan {
                    Button(id: hr_sm_notan_on, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "明暗", "ko" => "이분" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "明暗", "ko" => "이분" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_set_shading_mode(HandRefShadingMode::Notan)
                } else {
                    Button(id: hr_sm_notan_off, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "明暗", "ko" => "이분" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "明暗", "ko" => "이분" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_set_shading_mode(HandRefShadingMode::Notan)
                }
                if app.handref.shading_mode == HandRefShadingMode::LineArt {
                    Button(id: hr_sm_line_on, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_set_shading_mode(HandRefShadingMode::LineArt)
                } else {
                    Button(id: hr_sm_line_off, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_set_shading_mode(HandRefShadingMode::LineArt)
                }
            }

            // 肤色 4 色块：仅在 手部 + 写实着色 + 非块面手模 时显示（对齐 Panel.ts:474）
            if app.handref.subject == HandRefSubject::Hands
                && app.handref.shading_mode == HandRefShadingMode::Skin
                && app.handref.hand_style != HandRefHandStyle::Planar
            {
                Row(gap: 8, align: center) {
                    Text(content: tr! { "zh-Hans" => "肤色", "zh-Hant" => "膚色", "en" => "Skin", "ja" => "肌色", "ko" => "피부색" }, style: caption)
                    Spacer
                    if app.handref.skin_tone_index == 0 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_0_on, label: tr! { "zh-Hans" => "浅肤", "zh-Hant" => "淺膚", "en" => "Light", "ja" => "明", "ko" => "밝음" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_0, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(0, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_0_off, label: tr! { "zh-Hans" => "浅肤", "zh-Hant" => "淺膚", "en" => "Light", "ja" => "明", "ko" => "밝음" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_0, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(0, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                    if app.handref.skin_tone_index == 1 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_1_on, label: tr! { "zh-Hans" => "自然", "zh-Hant" => "自然", "en" => "Medium", "ja" => "標準", "ko" => "중간" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_1, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(1, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_1_off, label: tr! { "zh-Hans" => "自然", "zh-Hant" => "自然", "en" => "Medium", "ja" => "標準", "ko" => "중간" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_1, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(1, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                    if app.handref.skin_tone_index == 2 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_2_on, label: tr! { "zh-Hans" => "小麦", "zh-Hant" => "小麥", "en" => "Tan", "ja" => "小麦", "ko" => "구릿빛" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_2, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(2, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_2_off, label: tr! { "zh-Hans" => "小麦", "zh-Hant" => "小麥", "en" => "Tan", "ja" => "小麦", "ko" => "구릿빛" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_2, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(2, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                    if app.handref.skin_tone_index == 3 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_3_on, label: tr! { "zh-Hans" => "深肤", "zh-Hant" => "深膚", "en" => "Deep", "ja" => "濃", "ko" => "어두움" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_3, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(3, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_skin_3_off, label: tr! { "zh-Hans" => "深肤", "zh-Hant" => "深膚", "en" => "Deep", "ja" => "濃", "ko" => "어두움" }, variant: swatch_btn) {
                                    Stack(variant: handref_skin_3, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(3, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                }
            }

            // 二分模式：仅明暗阈值（无多余 2阶/3阶 按钮，对齐 Panel.ts:477-484）
            if app.handref.shading_mode == HandRefShadingMode::Notan {
                Column(gap: 2) {
                    Text(content: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" }, style: caption)
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "暗少", "zh-Hant" => "暗少", "en" => "Less", "ja" => "影少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                        Slider(
                            id: hr_notan_th,
                            label: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" },
                            label_hidden: true,
                            current: app.handref.notan_threshold,
                            continuous: true,
                            min: 0.05,
                            max: 0.95,
                            step: 0.01,
                        ) => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                        Text(content: tr! { "zh-Hans" => "暗多", "zh-Hant" => "暗多", "en" => "More", "ja" => "影多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                    }
                }
            }

            // 线稿模式：线宽、结构线阈值、叠加明暗（勾选后才显示 2 阶 / 3 阶，对齐 Panel.ts:485-504）
            if app.handref.shading_mode == HandRefShadingMode::LineArt {
                Column(gap: 2) {
                    Text(content: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" }, style: caption)
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "细", "zh-Hant" => "細", "en" => "Thin", "ja" => "細", "ko" => "세" }, style: caption2, emphasis: secondary)
                        Slider(
                            id: hr_line_w,
                            label: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" },
                            label_hidden: true,
                            current: app.handref.line_width,
                            continuous: true,
                            min: 0.5,
                            max: 4.0,
                            step: 0.1,
                        ) => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                        Text(content: tr! { "zh-Hans" => "粗", "zh-Hant" => "粗", "en" => "Bold", "ja" => "太", "ko" => "태" }, style: caption2, emphasis: secondary)
                    }
                }

                Column(gap: 2) {
                    Text(content: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" }, style: caption)
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "线多", "zh-Hant" => "線多", "en" => "More", "ja" => "多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                        Slider(
                            id: hr_line_ang,
                            label: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" },
                            label_hidden: true,
                            current: app.handref.line_threshold_deg,
                            continuous: true,
                            min: 2.0,
                            max: 45.0,
                            step: 1.0,
                        ) => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                        Text(content: tr! { "zh-Hans" => "线少", "zh-Hant" => "線少", "en" => "Fewer", "ja" => "少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                    }
                }

                Row(gap: 6, align: center) {
                    Switch(
                        id: hr_line_shade,
                        label: tr! { "zh-Hans" => "叠加明暗", "zh-Hant" => "疊加明暗", "en" => "Shade Under Lines", "ja" => "影を重ねる", "ko" => "음영 중첩" },
                        checked: app.handref.line_shade,
                        style: checkbox,
                    ) => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)

                    Spacer

                    if app.handref.line_shade {
                        Stack(variant: pref_seg_frame) {
                            Row(gap: 0, align: center) {
                                if app.handref.toon_steps <= 2 {
                                    Button(id: hr_ls_2_on, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                        => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, 2, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                                } else {
                                    Button(id: hr_ls_2_off, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                        => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, 2, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                                }
                                Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                if app.handref.toon_steps >= 3 {
                                    Button(id: hr_ls_3_on, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                        => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, 3, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                                } else {
                                    Button(id: hr_ls_3_off, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                        => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, app.handref.bg_index, app.handref.notan_threshold, 3, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                                }
                            }
                        }
                    }
                }
            }

            // 背景 4 色块：Skin 与 Notan 均显示（仅 LineArt 使用固定纸色背景隐藏）
            if app.handref.shading_mode != HandRefShadingMode::LineArt {
                Row(gap: 8, align: center) {
                    Text(content: tr! { "zh-Hans" => "背景", "zh-Hant" => "背景", "en" => "Background", "ja" => "背景", "ko" => "배경" }, style: caption)
                    Spacer
                    if app.handref.bg_index == 0 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_0_on, label: tr! { "zh-Hans" => "浅灰", "zh-Hant" => "淺灰", "en" => "Light", "ja" => "明灰", "ko" => "밝은 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_0, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 0, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_0_off, label: tr! { "zh-Hans" => "浅灰", "zh-Hant" => "淺灰", "en" => "Light", "ja" => "明灰", "ko" => "밝은 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_0, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 0, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                    if app.handref.bg_index == 1 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_1_on, label: tr! { "zh-Hans" => "暖灰", "zh-Hant" => "暖灰", "en" => "Warm", "ja" => "暖灰", "ko" => "따뜻한 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_1, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 1, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_1_off, label: tr! { "zh-Hans" => "暖灰", "zh-Hant" => "暖灰", "en" => "Warm", "ja" => "暖灰", "ko" => "따뜻한 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_1, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 1, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                    if app.handref.bg_index == 2 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_2_on, label: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Mid", "ja" => "中灰", "ko" => "중간 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_2, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 2, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_2_off, label: tr! { "zh-Hans" => "中灰", "zh-Hant" => "中灰", "en" => "Mid", "ja" => "中灰", "ko" => "중간 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_2, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 2, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                    if app.handref.bg_index == 3 {
                        Stack(variant: trans_swatch_active) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_3_on, label: tr! { "zh-Hans" => "深灰", "zh-Hant" => "深灰", "en" => "Dark", "ja" => "暗灰", "ko" => "어두운 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_3, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 3, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    } else {
                        Stack(variant: trans_swatch_idle) {
                            Row(padding: 2, align: center) {
                                Button(id: hr_bg_3_off, label: tr! { "zh-Hans" => "深灰", "zh-Hant" => "深灰", "en" => "Dark", "ja" => "暗灰", "ko" => "어두운 회색" }, variant: swatch_btn) {
                                    Stack(variant: handref_bg_3, width: 22, height: 18) {}
                                } => app.host3d_handref_set_shading_params(app.handref.skin_tone_index, 3, app.handref.notan_threshold, app.handref.toon_steps, app.handref.line_width, app.handref.line_threshold_deg, app.handref.line_shade)
                            }
                        }
                    }
                }
            }

            Divider

            // 6 大经典布光预设矩阵 + 直观方位角/高度角 + 可折叠强度组
            Text(
                content: tr! { "zh-Hans" => "打光", "zh-Hant" => "打光", "en" => "Lighting", "ja" => "照明", "ko" => "조명" },
                style: caption,
                emphasis: secondary,
            )
            Row(gap: 4, align: center) {
                if app.handref.light_preset_id == "rembrandt" {
                    Button(id: hr_lp_rem_on, label: tr! { "zh-Hans" => "伦勃朗", "zh-Hant" => "倫勃朗", "en" => "Rembrandt", "ja" => "レンブラント", "ko" => "렘브란트" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "伦勃朗", "zh-Hant" => "倫勃朗", "en" => "Rembrandt", "ja" => "レンブラント", "ko" => "렘브란트" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("rembrandt")
                } else {
                    Button(id: hr_lp_rem_off, label: tr! { "zh-Hans" => "伦勃朗", "zh-Hant" => "倫勃朗", "en" => "Rembrandt", "ja" => "レンブラント", "ko" => "렘브란트" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "伦勃朗", "zh-Hant" => "倫勃朗", "en" => "Rembrandt", "ja" => "レンブラント", "ko" => "렘브란트" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("rembrandt")
                }
                if app.handref.light_preset_id == "side" {
                    Button(id: hr_lp_side_on, label: tr! { "zh-Hans" => "侧光", "zh-Hant" => "側光", "en" => "Side", "ja" => "側面光", "ko" => "측광" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "侧光", "zh-Hant" => "側光", "en" => "Side", "ja" => "側面光", "ko" => "측광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("side")
                } else {
                    Button(id: hr_lp_side_off, label: tr! { "zh-Hans" => "侧光", "zh-Hant" => "側光", "en" => "Side", "ja" => "側面光", "ko" => "측광" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "侧光", "zh-Hant" => "側光", "en" => "Side", "ja" => "側面光", "ko" => "측광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("side")
                }
                if app.handref.light_preset_id == "front" {
                    Button(id: hr_lp_front_on, label: tr! { "zh-Hans" => "顺光", "zh-Hant" => "順光", "en" => "Front", "ja" => "順光", "ko" => "순광" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "顺光", "zh-Hant" => "順光", "en" => "Front", "ja" => "順光", "ko" => "순광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("front")
                } else {
                    Button(id: hr_lp_front_off, label: tr! { "zh-Hans" => "顺光", "zh-Hant" => "順光", "en" => "Front", "ja" => "順光", "ko" => "순광" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "顺光", "zh-Hant" => "順光", "en" => "Front", "ja" => "順光", "ko" => "순광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("front")
                }
            }
            Row(gap: 4, align: center) {
                if app.handref.light_preset_id == "top" {
                    Button(id: hr_lp_top_on, label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑광" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("top")
                } else {
                    Button(id: hr_lp_top_off, label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑광" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("top")
                }
                if app.handref.light_preset_id == "under" {
                    Button(id: hr_lp_under_on, label: tr! { "zh-Hans" => "底光", "zh-Hant" => "底光", "en" => "Under", "ja" => "アンダー", "ko" => "하부광" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "底光", "zh-Hant" => "底光", "en" => "Under", "ja" => "アンダー", "ko" => "하부광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("under")
                } else {
                    Button(id: hr_lp_under_off, label: tr! { "zh-Hans" => "底光", "zh-Hant" => "底光", "en" => "Under", "ja" => "アンダー", "ko" => "하부광" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "底光", "zh-Hant" => "底光", "en" => "Under", "ja" => "アンダー", "ko" => "하부광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("under")
                }
                if app.handref.light_preset_id == "back" {
                    Button(id: hr_lp_back_on, label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("back")
                } else {
                    Button(id: hr_lp_back_off, label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, width: fill, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, font_size: 12, lines: 1) }
                        => app.host3d_handref_apply_light_preset("back")
                }
            }

            // 主光方位角（-180°..180° + 快捷 左/正/右/后）
            Column(gap: 2) {
                Row(gap: 4, align: center) {
                    Text(content: tr! { "zh-Hans" => "方位角", "zh-Hant" => "方位角", "en" => "Azimuth", "ja" => "方位角", "ko" => "방위각" }, style: caption)
                    Spacer
                    if app.handref.light_azimuth_deg <= -88.0 && app.handref.light_azimuth_deg >= -92.0 {
                        Button(id: hr_az_l_on, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "L", "ja" => "左", "ko" => "좌" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "L", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(-90.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_az_l_off, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "L", "ja" => "左", "ko" => "좌" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "L", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(-90.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                    if app.handref.light_azimuth_deg >= -2.0 && app.handref.light_azimuth_deg <= 2.0 {
                        Button(id: hr_az_c_on, label: tr! { "zh-Hans" => "正", "zh-Hant" => "正", "en" => "F", "ja" => "正", "ko" => "정" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "正", "zh-Hant" => "正", "en" => "F", "ja" => "正", "ko" => "정" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(0.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_az_c_off, label: tr! { "zh-Hans" => "正", "zh-Hant" => "正", "en" => "F", "ja" => "正", "ko" => "정" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "正", "zh-Hant" => "正", "en" => "F", "ja" => "正", "ko" => "정" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(0.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                    if app.handref.light_azimuth_deg >= 88.0 && app.handref.light_azimuth_deg <= 92.0 {
                        Button(id: hr_az_r_on, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "R", "ja" => "右", "ko" => "우" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "R", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(90.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_az_r_off, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "R", "ja" => "右", "ko" => "우" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "R", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(90.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                    if app.handref.light_azimuth_deg >= 176.0 || app.handref.light_azimuth_deg <= -176.0 {
                        Button(id: hr_az_b_on, label: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "B", "ja" => "後", "ko" => "후" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "B", "ja" => "後", "ko" => "후" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(180.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_az_b_off, label: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "B", "ja" => "後", "ko" => "후" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "后", "zh-Hant" => "後", "en" => "B", "ja" => "後", "ko" => "후" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(180.0, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "L", "ja" => "左", "ko" => "좌" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_lt_az,
                        label: tr! { "zh-Hans" => "方位角", "zh-Hant" => "方位角", "en" => "Azimuth", "ja" => "方位角", "ko" => "방위각" },
                        label_hidden: true,
                        current: app.handref.light_azimuth_deg,
                        continuous: true,
                        min: -180.0,
                        max: 180.0,
                        step: 1.0,
                    ) => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "R", "ja" => "右", "ko" => "우" }, style: caption2, emphasis: secondary)
                }
            }

            // 主光高度角（-85°..85° + 快捷 底/平/斜/顶）
            Column(gap: 2) {
                Row(gap: 4, align: center) {
                    Text(content: tr! { "zh-Hans" => "高度角", "zh-Hant" => "高度角", "en" => "Elevation", "ja" => "仰角", "ko" => "고도각" }, style: caption)
                    Spacer
                    if app.handref.light_elevation_deg <= -50.0 {
                        Button(id: hr_el_u_on, label: tr! { "zh-Hans" => "底", "zh-Hant" => "底", "en" => "Low", "ja" => "下", "ko" => "하" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "底", "zh-Hant" => "底", "en" => "Low", "ja" => "下", "ko" => "하" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, -55.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_el_u_off, label: tr! { "zh-Hans" => "底", "zh-Hant" => "底", "en" => "Low", "ja" => "下", "ko" => "하" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "底", "zh-Hant" => "底", "en" => "Low", "ja" => "下", "ko" => "하" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, -55.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                    if app.handref.light_elevation_deg >= 12.0 && app.handref.light_elevation_deg <= 18.0 {
                        Button(id: hr_el_f_on, label: tr! { "zh-Hans" => "平", "zh-Hant" => "平", "en" => "Eye", "ja" => "平", "ko" => "평" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "平", "zh-Hant" => "平", "en" => "Eye", "ja" => "平", "ko" => "평" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, 15.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_el_f_off, label: tr! { "zh-Hans" => "平", "zh-Hant" => "平", "en" => "Eye", "ja" => "平", "ko" => "평" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "平", "zh-Hant" => "平", "en" => "Eye", "ja" => "平", "ko" => "평" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, 15.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                    if app.handref.light_elevation_deg >= 38.0 && app.handref.light_elevation_deg <= 42.0 {
                        Button(id: hr_el_d_on, label: tr! { "zh-Hans" => "斜", "zh-Hant" => "斜", "en" => "40°", "ja" => "斜", "ko" => "사" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "斜", "zh-Hant" => "斜", "en" => "40°", "ja" => "斜", "ko" => "사" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, 40.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_el_d_off, label: tr! { "zh-Hans" => "斜", "zh-Hant" => "斜", "en" => "40°", "ja" => "斜", "ko" => "사" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "斜", "zh-Hant" => "斜", "en" => "40°", "ja" => "斜", "ko" => "사" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, 40.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                    if app.handref.light_elevation_deg >= 76.0 {
                        Button(id: hr_el_t_on, label: tr! { "zh-Hans" => "顶", "zh-Hant" => "頂", "en" => "Top", "ja" => "上", "ko" => "상" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "顶", "zh-Hant" => "頂", "en" => "Top", "ja" => "上", "ko" => "상" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, 80.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    } else {
                        Button(id: hr_el_t_off, label: tr! { "zh-Hans" => "顶", "zh-Hant" => "頂", "en" => "Top", "ja" => "上", "ko" => "상" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "顶", "zh-Hant" => "頂", "en" => "Top", "ja" => "上", "ko" => "상" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, 80.0, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    }
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "低", "zh-Hant" => "低", "en" => "Low", "ja" => "低", "ko" => "저" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_lt_el,
                        label: tr! { "zh-Hans" => "高度角", "zh-Hant" => "高度角", "en" => "Elevation", "ja" => "仰角", "ko" => "고도각" },
                        label_hidden: true,
                        current: app.handref.light_elevation_deg,
                        continuous: true,
                        min: -85.0,
                        max: 85.0,
                        step: 1.0,
                    ) => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                    Text(content: tr! { "zh-Hans" => "高", "zh-Hant" => "高", "en" => "High", "ja" => "高", "ko" => "고" }, style: caption2, emphasis: secondary)
                }
            }

            // 强度折叠组（默认收起，对齐 Panel.ts:514）
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Intensity", "ja" => "光の強さ", "ko" => "조명 강도" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                if draft.handref_light_strength_open {
                    Button(
                        id: hr_ls_fold_close,
                        label: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, font_size: 11, lines: 1)
                    } => draft.handref_light_strength_open.set(false)
                } else {
                    Button(
                        id: hr_ls_fold_open,
                        label: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" }, font_size: 11, lines: 1)
                    } => draft.handref_light_strength_open.set(true)
                }
            }

            if draft.handref_light_strength_open {
                Stack(variant: sharp_tag) {
                    Column(gap: 6, padding: 8) {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "主光", "zh-Hant" => "主光", "en" => "Key", "ja" => "主光", "ko" => "주광" }, style: caption)
                            Slider(
                                id: hr_lt_key,
                                label: tr! { "zh-Hans" => "主光", "zh-Hant" => "主光", "en" => "Key", "ja" => "主光", "ko" => "주광" },
                                label_hidden: true,
                                current: app.handref.light_intensity,
                                continuous: true,
                                min: 0.2,
                                max: 6.0,
                                step: 0.1,
                            ) => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                        }
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "环境", "zh-Hant" => "環境", "en" => "Ambient", "ja" => "環境", "ko" => "환경" }, style: caption)
                            Slider(
                                id: hr_lt_amb,
                                label: tr! { "zh-Hans" => "环境", "zh-Hant" => "環境", "en" => "Ambient", "ja" => "環境", "ko" => "환경" },
                                label_hidden: true,
                                current: app.handref.light_ambient,
                                continuous: true,
                                min: 0.0,
                                max: 2.0,
                                step: 0.05,
                            ) => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                        }
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "轮廓", "zh-Hant" => "輪廓", "en" => "Rim", "ja" => "リム", "ko" => "림" }, style: caption)
                            Slider(
                                id: hr_lt_rim,
                                label: tr! { "zh-Hans" => "轮廓", "zh-Hant" => "輪廓", "en" => "Rim", "ja" => "リム", "ko" => "림" },
                                label_hidden: true,
                                current: app.handref.light_rim,
                                continuous: true,
                                min: 0.0,
                                max: 2.5,
                                step: 0.05,
                            ) => app.host3d_handref_set_light_params(app.handref.light_azimuth_deg, app.handref.light_elevation_deg, app.handref.light_intensity, app.handref.light_ambient, app.handref.light_rim)
                        }
                    }
                }
            }

            Divider

            // 镜头透视焦距 FOV（希区柯克变焦，左右端标出 长焦 — 广角）
            Column(gap: 4) {
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "镜头焦距", "zh-Hant" => "鏡頭焦距", "en" => "Perspective", "ja" => "遠近感", "ko" => "원근감" },
                        style: caption,
                    )
                    Spacer
                    if app.handref.camera_fov_deg >= 16.0 && app.handref.camera_fov_deg <= 20.0 {
                        Button(id: hr_fov_tele_on, label: tr! { "zh-Hans" => "18°", "zh-Hant" => "18°", "en" => "18°", "ja" => "18°", "ko" => "18°" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "18°", "zh-Hant" => "18°", "en" => "18°", "ja" => "18°", "ko" => "18°" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_camera_fov(18.0)
                    } else {
                        Button(id: hr_fov_tele_off, label: tr! { "zh-Hans" => "18°", "zh-Hant" => "18°", "en" => "18°", "ja" => "18°", "ko" => "18°" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "18°", "zh-Hant" => "18°", "en" => "18°", "ja" => "18°", "ko" => "18°" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_camera_fov(18.0)
                    }
                    if app.handref.camera_fov_deg >= 34.0 && app.handref.camera_fov_deg <= 36.0 {
                        Button(id: hr_fov_std_on, label: tr! { "zh-Hans" => "35°", "zh-Hant" => "35°", "en" => "35°", "ja" => "35°", "ko" => "35°" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "35°", "zh-Hant" => "35°", "en" => "35°", "ja" => "35°", "ko" => "35°" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_camera_fov(35.0)
                    } else {
                        Button(id: hr_fov_std_off, label: tr! { "zh-Hans" => "35°", "zh-Hant" => "35°", "en" => "35°", "ja" => "35°", "ko" => "35°" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "35°", "zh-Hant" => "35°", "en" => "35°", "ja" => "35°", "ko" => "35°" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_camera_fov(35.0)
                    }
                    if app.handref.camera_fov_deg >= 63.0 && app.handref.camera_fov_deg <= 67.0 {
                        Button(id: hr_fov_wide_on, label: tr! { "zh-Hans" => "65°", "zh-Hant" => "65°", "en" => "65°", "ja" => "65°", "ko" => "65°" }, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "65°", "zh-Hant" => "65°", "en" => "65°", "ja" => "65°", "ko" => "65°" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_camera_fov(65.0)
                    } else {
                        Button(id: hr_fov_wide_off, label: tr! { "zh-Hans" => "65°", "zh-Hant" => "65°", "en" => "65°", "ja" => "65°", "ko" => "65°" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "65°", "zh-Hant" => "65°", "en" => "65°", "ja" => "65°", "ko" => "65°" }, font_size: 11, lines: 1) }
                            => app.host3d_handref_set_camera_fov(65.0)
                    }
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "长焦", "zh-Hant" => "長焦", "en" => "Tele", "ja" => "望遠", "ko" => "망원" }, style: caption2, emphasis: secondary)
                    Slider(
                        id: hr_cam_fov,
                        label: tr! { "zh-Hans" => "镜头焦距", "zh-Hant" => "鏡頭焦距", "en" => "Perspective", "ja" => "遠近感", "ko" => "원근감" },
                        label_hidden: true,
                        current: app.handref.camera_fov_deg,
                        continuous: true,
                        min: 8.0,
                        max: 100.0,
                        step: 1.0,
                    ) => app.host3d_handref_set_camera_fov(app.handref.camera_fov_deg)
                    Text(content: tr! { "zh-Hans" => "广角", "zh-Hant" => "廣角", "en" => "Wide", "ja" => "広角", "ko" => "광각" }, style: caption2, emphasis: secondary)
                }
            }
        }
    }
}
