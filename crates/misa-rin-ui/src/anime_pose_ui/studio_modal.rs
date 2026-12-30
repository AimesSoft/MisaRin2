//! 二次元人偶与打光参考工作台主弹窗壳层（`DialogKind::AnimePoseStudio`）。

use super::{
    anime_pose_body_panel, anime_pose_body_panel_props, anime_pose_hands_panel,
    anime_pose_hands_panel_props, anime_pose_pose_camera_panel, anime_pose_pose_camera_panel_props,
};
use crate::plugin_ui::{viewport_3d_host, viewport_3d_host_props};
use crate::state::{AnimePoseTab, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePoseRenderMode, TouchActionBarMode,
};

#[component]
pub fn anime_pose_studio_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 1020, height: 680) {
            Stack(variant: modal_surface) {
                if let Some(src) = draft.anime_pose_photo_file {
                    Watch(value: draft.anime_pose_photo_pick_trigger) => app.host3d_anime_pose_fit_photo_path(src.url)
                }
                if let Some(src) = draft.anime_pose_model_file {
                    Watch(value: draft.anime_pose_model_pick_trigger) => app.host3d_anime_pose_import_pose_model(src.url)
                }

                Column(gap: 10, padding: 14) {
                    // 1. 顶栏
                    Row(gap: 6, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "二次元人偶与打光参考",
                                "zh-Hant" => "二次元人偶與打光參考",
                                "en" => "Anime Pose & Lighting",
                                "ja" => "アニメポーズ＆ライティング",
                                "ko" => "애니 포즈 및 조명"
                            },
                            style: headline,
                            lines: 1,
                        )
                        Stack(variant: sharp_tag_accent) {
                            Row(padding_x: 6, padding_y: 2, align: center) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "{pose}",
                                        "zh-Hant" => "{pose}",
                                        "en" => "{pose}",
                                        "ja" => "{pose}",
                                        "ko" => "{pose}";
                                        pose: app.anime_pose.pose_label
                                    },
                                    style: caption2,
                                    lines: 1,
                                )
                            }
                        }
                        Spacer
                        if app.anime_pose.show_gizmo {
                            Button(
                                id: ap_gizmo_on,
                                label: tr! { "zh-Hans" => "骨骼控制", "zh-Hant" => "骨骼控制", "en" => "Rig Gizmo", "ja" => "ボーン操作", "ko" => "본 조작" },
                                variant: sharp_toggle_on,
                            ) {
                                Text(content: tr! { "zh-Hans" => "骨骼控制", "zh-Hant" => "骨骼控制", "en" => "Rig Gizmo", "ja" => "ボーン操作", "ko" => "본 조작" }, font_size: 12, lines: 1)
                            } => app.host3d_anime_pose_set_gizmo_options(false, app.anime_pose.pin_feet, app.anime_pose.symmetry_mode)
                        } else {
                            Button(
                                id: ap_gizmo_off,
                                label: tr! { "zh-Hans" => "骨骼控制", "zh-Hant" => "骨骼控制", "en" => "Rig Gizmo", "ja" => "ボーン操作", "ko" => "본 조작" },
                                variant: sharp_toggle_off,
                            ) {
                                Text(content: tr! { "zh-Hans" => "骨骼控制", "zh-Hant" => "骨骼控制", "en" => "Rig Gizmo", "ja" => "ボーン操作", "ko" => "본 조작" }, font_size: 12, lines: 1)
                            } => app.host3d_anime_pose_set_gizmo_options(true, app.anime_pose.pin_feet, app.anime_pose.symmetry_mode)
                        }
                        if app.anime_pose.camera_pan_mode {
                            Button(
                                id: ap_pan_on,
                                label: tr! { "zh-Hans" => "平移视角", "zh-Hant" => "平移視角", "en" => "Pan View", "ja" => "視点移動", "ko" => "시점 이동" },
                                variant: sharp_toggle_on,
                            ) {
                                Text(content: tr! { "zh-Hans" => "平移视角", "zh-Hant" => "平移視角", "en" => "Pan View", "ja" => "視点移動", "ko" => "시점 이동" }, font_size: 12, lines: 1)
                            } => app.host3d_anime_pose_set_camera_pan_mode(false)
                        } else {
                            Button(
                                id: ap_pan_off,
                                label: tr! { "zh-Hans" => "平移视角", "zh-Hant" => "平移視角", "en" => "Pan View", "ja" => "視点移動", "ko" => "시점 이동" },
                                variant: sharp_toggle_off,
                            ) {
                                Text(content: tr! { "zh-Hans" => "平移视角", "zh-Hant" => "平移視角", "en" => "Pan View", "ja" => "視点移動", "ko" => "시점 이동" }, font_size: 12, lines: 1)
                            } => app.host3d_anime_pose_set_camera_pan_mode(true)
                        }
                        Button(
                            id: ap_undo_pose,
                            label: tr! { "zh-Hans" => "撤销", "zh-Hant" => "復原", "en" => "Undo", "ja" => "元に戻す", "ko" => "실행 취소" },
                            enabled: app.anime_pose.can_undo_pose,
                            repeat: window.touch || app.touch_assist.bar_mode == TouchActionBarMode::Always,
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "撤销", "zh-Hant" => "復原", "en" => "Undo", "ja" => "元に戻す", "ko" => "실행 취소" }, font_size: 12, lines: 1)
                        } => app.host3d_anime_pose_undo()
                        Button(
                            id: ap_redo_pose,
                            label: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直し", "ko" => "다시 실행" },
                            enabled: app.anime_pose.can_redo_pose,
                            repeat: window.touch || app.touch_assist.bar_mode == TouchActionBarMode::Always,
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直し", "ko" => "다시 실행" }, font_size: 12, lines: 1)
                        } => app.host3d_anime_pose_redo()
                        Button(
                            id: ap_open_card,
                            label: tr! { "zh-Hans" => "悬浮预览卡", "zh-Hant" => "懸浮預覽卡", "en" => "Floating Card", "ja" => "フローティング", "ko" => "플로팅 카드" },
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "悬浮预览卡", "zh-Hant" => "懸浮預覽卡", "en" => "Floating Card", "ja" => "フローティング", "ko" => "플로팅 카드" }, font_size: 12, lines: 1)
                        } => app.host3d_open_anime_pose_card()
                        Button(
                            id: ap_reset_cam,
                            label: tr! { "zh-Hans" => "复位视角", "zh-Hant" => "重設視角", "en" => "Reset View", "ja" => "視点リセット", "ko" => "시점 초기화" },
                            variant: sharp_btn,
                        ) {
                            Text(content: tr! { "zh-Hans" => "复位视角", "zh-Hant" => "重設視角", "en" => "Reset View", "ja" => "視点リセット", "ko" => "시점 초기화" }, font_size: 12, lines: 1)
                        } => app.host3d_viewport_reset("anime_pose:studio")
                    }

                    Divider

                    // 2. 主内容区：左 3D 预览 + 摄影机角度预设 | 右参数工作台
                    Row(gap: 12) {
                        // 左侧：视口 + 7 组摄影机角度
                        Column(gap: 8) {
                            Stack(height: 486) {
                                viewport_3d_host(
                                    app: app,
                                    vp_id: "anime_pose:studio",
                                    vp_revision: app.anime_pose.studio_viewport_revision,
                                    is_six_view: false,
                                    fallback: app.anime_pose.studio_viewport_url,
                                )
                            }

                            // 摄影机角度预设条（两行紧凑按钮）
                            Row(gap: 4, align: center) {
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::FrontFull {
                                    Button(id: ap_cam_full_on, label: tr! { "zh-Hans" => "正面全身", "zh-Hant" => "正面全身", "en" => "Full Front", "ja" => "正面全身", "ko" => "정면 전신" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "正面全身", "zh-Hant" => "正面全身", "en" => "Full Front", "ja" => "正面全身", "ko" => "정면 전신" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::FrontFull)
                                } else {
                                    Button(id: ap_cam_full_off, label: tr! { "zh-Hans" => "正面全身", "zh-Hant" => "正面全身", "en" => "Full Front", "ja" => "正面全身", "ko" => "정면 전신" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "正面全身", "zh-Hant" => "正面全身", "en" => "Full Front", "ja" => "正面全身", "ko" => "정면 전신" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::FrontFull)
                                }
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::FaceFront {
                                    Button(id: ap_cam_ff_on, label: tr! { "zh-Hans" => "正面特写", "zh-Hant" => "正面特寫", "en" => "Face", "ja" => "正面アップ", "ko" => "정면 클로즈업" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "正面特写", "zh-Hant" => "正面特寫", "en" => "Face", "ja" => "正面アップ", "ko" => "정면 클로즈업" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::FaceFront)
                                } else {
                                    Button(id: ap_cam_ff_off, label: tr! { "zh-Hans" => "正面特写", "zh-Hant" => "正面特寫", "en" => "Face", "ja" => "正面アップ", "ko" => "정면 클로즈업" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "正面特写", "zh-Hant" => "正面特寫", "en" => "Face", "ja" => "正面アップ", "ko" => "정면 클로즈업" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::FaceFront)
                                }
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::Face34 {
                                    Button(id: ap_cam_34_on, label: tr! { "zh-Hans" => "3/4 侧脸", "zh-Hant" => "3/4 側臉", "en" => "3/4 Face", "ja" => "斜め顔", "ko" => "3/4 측면" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "3/4 侧脸", "zh-Hant" => "3/4 側臉", "en" => "3/4 Face", "ja" => "斜め顔", "ko" => "3/4 측면" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::Face34)
                                } else {
                                    Button(id: ap_cam_34_off, label: tr! { "zh-Hans" => "3/4 侧脸", "zh-Hant" => "3/4 側臉", "en" => "3/4 Face", "ja" => "斜め顔", "ko" => "3/4 측면" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "3/4 侧脸", "zh-Hant" => "3/4 側臉", "en" => "3/4 Face", "ja" => "斜め顔", "ko" => "3/4 측면" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::Face34)
                                }
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::FaceProfile {
                                    Button(id: ap_cam_prof_on, label: tr! { "zh-Hans" => "90° 侧颜", "zh-Hant" => "90° 側顏", "en" => "Profile", "ja" => "横顔", "ko" => "옆모습" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "90° 侧颜", "zh-Hant" => "90° 側顏", "en" => "Profile", "ja" => "横顔", "ko" => "옆모습" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::FaceProfile)
                                } else {
                                    Button(id: ap_cam_prof_off, label: tr! { "zh-Hans" => "90° 侧颜", "zh-Hant" => "90° 側顏", "en" => "Profile", "ja" => "横顔", "ko" => "옆모습" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "90° 侧颜", "zh-Hant" => "90° 側顏", "en" => "Profile", "ja" => "横顔", "ko" => "옆모습" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::FaceProfile)
                                }
                            }
                            Row(gap: 4, align: center) {
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::LowAngle {
                                    Button(id: ap_cam_low_on, label: tr! { "zh-Hans" => "大仰视", "zh-Hant" => "大仰視", "en" => "Low Angle", "ja" => "煽り", "ko" => "로우 앵글" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "大仰视", "zh-Hant" => "大仰視", "en" => "Low Angle", "ja" => "煽り", "ko" => "로우 앵글" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::LowAngle)
                                } else {
                                    Button(id: ap_cam_low_off, label: tr! { "zh-Hans" => "大仰视", "zh-Hant" => "大仰視", "en" => "Low Angle", "ja" => "煽り", "ko" => "로우 앵글" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "大仰视", "zh-Hant" => "大仰視", "en" => "Low Angle", "ja" => "煽り", "ko" => "로우 앵글" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::LowAngle)
                                }
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::HighAngle {
                                    Button(id: ap_cam_hi_on, label: tr! { "zh-Hans" => "大俯视", "zh-Hant" => "大俯視", "en" => "High Angle", "ja" => "俯瞰", "ko" => "하이 앵글" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "大俯视", "zh-Hant" => "大俯視", "en" => "High Angle", "ja" => "俯瞰", "ko" => "하이 앵글" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::HighAngle)
                                } else {
                                    Button(id: ap_cam_hi_off, label: tr! { "zh-Hans" => "大俯视", "zh-Hant" => "大俯視", "en" => "High Angle", "ja" => "俯瞰", "ko" => "하이 앵글" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "大俯视", "zh-Hant" => "大俯視", "en" => "High Angle", "ja" => "俯瞰", "ko" => "하이 앵글" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::HighAngle)
                                }
                                if app.anime_pose.camera_preset == AnimePoseCameraPreset::WideAction {
                                    Button(id: ap_cam_wide_on, label: tr! { "zh-Hans" => "广角冲击", "zh-Hant" => "廣角衝擊", "en" => "Wide", "ja" => "広角パース", "ko" => "광각 액션" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "广角冲击", "zh-Hant" => "廣角衝擊", "en" => "Wide", "ja" => "広角パース", "ko" => "광각 액션" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::WideAction)
                                } else {
                                    Button(id: ap_cam_wide_off, label: tr! { "zh-Hans" => "广角冲击", "zh-Hant" => "廣角衝擊", "en" => "Wide", "ja" => "広角パース", "ko" => "광각 액션" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "广角冲击", "zh-Hant" => "廣角衝擊", "en" => "Wide", "ja" => "広角パース", "ko" => "광각 액션" }, font_size: 12, lines: 1) }
                                        => app.host3d_anime_pose_set_camera_preset(AnimePoseCameraPreset::WideAction)
                                }
                            }
                        }

                        Divider

                        // 右侧：5 页签参数面板（姿势 / 体型 / 手部 / 打光 / 烘焙）
                        Stack(width: 356, height: 556) {
                            Column(gap: 10) {
                                // 页签切换
                                Row(gap: 4, align: center) {
                                    if draft.anime_pose_tab == AnimePoseTab::PoseCamera {
                                        Button(id: ap_tab_pose_on, label: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::PoseCamera)
                                    } else {
                                        Button(id: ap_tab_pose_off, label: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "姿势", "zh-Hant" => "姿勢", "en" => "Pose", "ja" => "ポーズ", "ko" => "포즈" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::PoseCamera)
                                    }
                                    if draft.anime_pose_tab == AnimePoseTab::Body {
                                        Button(id: ap_tab_body_on, label: tr! { "zh-Hans" => "体型", "zh-Hant" => "體型", "en" => "Body", "ja" => "体型", "ko" => "체형" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "体型", "zh-Hant" => "體型", "en" => "Body", "ja" => "体型", "ko" => "체형" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Body)
                                    } else {
                                        Button(id: ap_tab_body_off, label: tr! { "zh-Hans" => "体型", "zh-Hant" => "體型", "en" => "Body", "ja" => "体型", "ko" => "체형" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "体型", "zh-Hant" => "體型", "en" => "Body", "ja" => "体型", "ko" => "체형" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Body)
                                    }
                                    if draft.anime_pose_tab == AnimePoseTab::Hands {
                                        Button(id: ap_tab_hands_on, label: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手・指", "ko" => "손" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手・指", "ko" => "손" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Hands)
                                    } else {
                                        Button(id: ap_tab_hands_off, label: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手・指", "ko" => "손" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "手部", "zh-Hant" => "手部", "en" => "Hands", "ja" => "手・指", "ko" => "손" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Hands)
                                    }
                                    if draft.anime_pose_tab == AnimePoseTab::Lighting {
                                        Button(id: ap_tab_light_on, label: tr! { "zh-Hans" => "打光", "zh-Hant" => "打光", "en" => "Light", "ja" => "照明", "ko" => "조명" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "打光", "zh-Hant" => "打光", "en" => "Light", "ja" => "照明", "ko" => "조명" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Lighting)
                                    } else {
                                        Button(id: ap_tab_light_off, label: tr! { "zh-Hans" => "打光", "zh-Hant" => "打光", "en" => "Light", "ja" => "照明", "ko" => "조명" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "打光", "zh-Hant" => "打光", "en" => "Light", "ja" => "照明", "ko" => "조명" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Lighting)
                                    }
                                    if draft.anime_pose_tab == AnimePoseTab::Bake {
                                        Button(id: ap_tab_bake_on, label: tr! { "zh-Hans" => "烘焙", "zh-Hant" => "烘焙", "en" => "Bake", "ja" => "出力", "ko" => "베이크" }, width: fill, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "烘焙", "zh-Hant" => "烘焙", "en" => "Bake", "ja" => "出力", "ko" => "베이크" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Bake)
                                    } else {
                                        Button(id: ap_tab_bake_off, label: tr! { "zh-Hans" => "烘焙", "zh-Hant" => "烘焙", "en" => "Bake", "ja" => "出力", "ko" => "베이크" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "烘焙", "zh-Hant" => "烘焙", "en" => "Bake", "ja" => "出力", "ko" => "베이크" }, font_size: 12, lines: 1) }
                                            => draft.anime_pose_tab.set(AnimePoseTab::Bake)
                                    }
                                }

                                ScrollView {
                                    match draft.anime_pose_tab {
                                        AnimePoseTab::PoseCamera => {
                                            anime_pose_pose_camera_panel(app: app)
                                        }
                                        AnimePoseTab::Body => {
                                            anime_pose_body_panel(app: app)
                                        }
                                        AnimePoseTab::Hands => {
                                            anime_pose_hands_panel(app: app)
                                        }
                                        AnimePoseTab::Lighting => {
                                            Column(gap: 10) {
                                                // 渲染风格
                                                Text(content: tr! { "zh-Hans" => "渲染模式", "zh-Hant" => "渲染模式", "en" => "Render Mode", "ja" => "描画モード", "ko" => "렌더 모드" }, style: caption, emphasis: secondary)
                                                Column(gap: 4) {
                                                    Row(gap: 4, align: center) {
                                                        if app.anime_pose.render_mode == AnimePoseRenderMode::Cel {
                                                            Button(id: ap_rm_cel_on, label: tr! { "zh-Hans" => "赛璐珞", "zh-Hant" => "賽璐珞", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "赛璐珞", "zh-Hant" => "賽璐珞", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Cel)
                                                        } else {
                                                            Button(id: ap_rm_cel_off, label: tr! { "zh-Hans" => "赛璐珞", "zh-Hant" => "賽璐珞", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "赛璐珞", "zh-Hant" => "賽璐珞", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Cel)
                                                        }
                                                        if app.anime_pose.render_mode == AnimePoseRenderMode::Sketch {
                                                            Button(id: ap_rm_sk_on, label: tr! { "zh-Hans" => "起稿线稿", "zh-Hant" => "起稿線稿", "en" => "Sketch", "ja" => "下描き", "ko" => "스케치" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "起稿线稿", "zh-Hant" => "起稿線稿", "en" => "Sketch", "ja" => "下描き", "ko" => "스케치" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Sketch)
                                                        } else {
                                                            Button(id: ap_rm_sk_off, label: tr! { "zh-Hans" => "起稿线稿", "zh-Hant" => "起稿線稿", "en" => "Sketch", "ja" => "下描き", "ko" => "스케치" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "起稿线稿", "zh-Hant" => "起稿線稿", "en" => "Sketch", "ja" => "下描き", "ko" => "스케치" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Sketch)
                                                        }
                                                        if app.anime_pose.render_mode == AnimePoseRenderMode::Sculpt {
                                                            Button(id: ap_rm_sc_on, label: tr! { "zh-Hans" => "素描体积", "zh-Hant" => "素描體積", "en" => "Sculpt", "ja" => "立体灰模", "ko" => "조소" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "素描体积", "zh-Hant" => "素描體積", "en" => "Sculpt", "ja" => "立体灰模", "ko" => "조소" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Sculpt)
                                                        } else {
                                                            Button(id: ap_rm_sc_off, label: tr! { "zh-Hans" => "素描体积", "zh-Hant" => "素描體積", "en" => "Sculpt", "ja" => "立体灰模", "ko" => "조소" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "素描体积", "zh-Hant" => "素描體積", "en" => "Sculpt", "ja" => "立体灰模", "ko" => "조소" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Sculpt)
                                                        }
                                                    }
                                                    Row(gap: 4, align: center) {
                                                        if app.anime_pose.render_mode == AnimePoseRenderMode::Notan {
                                                            Button(id: ap_rm_notan_on, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Notan)
                                                        } else {
                                                            Button(id: ap_rm_notan_off, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::Notan)
                                                        }
                                                        if app.anime_pose.render_mode == AnimePoseRenderMode::LineArt {
                                                            Button(id: ap_rm_line_on, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::LineArt)
                                                        } else {
                                                            Button(id: ap_rm_line_off, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 12, lines: 1) }
                                                                => app.host3d_anime_pose_set_render_mode(AnimePoseRenderMode::LineArt)
                                                        }
                                                    }
                                                }

                                                if app.anime_pose.render_mode == AnimePoseRenderMode::Notan {
                                                    Column(gap: 2) {
                                                        Text(content: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" }, style: caption)
                                                        Row(gap: 6, align: center) {
                                                            Text(content: tr! { "zh-Hans" => "暗少", "zh-Hant" => "暗少", "en" => "Less", "ja" => "影少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                                                            Slider(
                                                                id: ap_notan_th,
                                                                label: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" },
                                                                label_hidden: true,
                                                                current: app.anime_pose.notan_threshold,
                                                                continuous: true,
                                                                min: 0.05,
                                                                max: 0.95,
                                                                step: 0.01,
                                                            ) => app.host3d_anime_pose_set_stylized_params(
                                                                app.anime_pose.notan_threshold,
                                                                app.anime_pose.line_width,
                                                                app.anime_pose.line_threshold_deg,
                                                                app.anime_pose.line_shade,
                                                                app.anime_pose.toon_steps,
                                                            )
                                                            Text(content: tr! { "zh-Hans" => "暗多", "zh-Hant" => "暗多", "en" => "More", "ja" => "影多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                                                        }
                                                    }
                                                }

                                                if app.anime_pose.render_mode == AnimePoseRenderMode::LineArt {
                                                    Column(gap: 2) {
                                                        Text(content: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" }, style: caption)
                                                        Row(gap: 6, align: center) {
                                                            Text(content: tr! { "zh-Hans" => "细", "zh-Hant" => "細", "en" => "Thin", "ja" => "細", "ko" => "세" }, style: caption2, emphasis: secondary)
                                                            Slider(
                                                                id: ap_line_w,
                                                                label: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" },
                                                                label_hidden: true,
                                                                current: app.anime_pose.line_width,
                                                                continuous: true,
                                                                min: 0.5,
                                                                max: 4.0,
                                                                step: 0.1,
                                                            ) => app.host3d_anime_pose_set_stylized_params(
                                                                app.anime_pose.notan_threshold,
                                                                app.anime_pose.line_width,
                                                                app.anime_pose.line_threshold_deg,
                                                                app.anime_pose.line_shade,
                                                                app.anime_pose.toon_steps,
                                                            )
                                                            Text(content: tr! { "zh-Hans" => "粗", "zh-Hant" => "粗", "en" => "Bold", "ja" => "太", "ko" => "태" }, style: caption2, emphasis: secondary)
                                                        }
                                                    }

                                                    Column(gap: 2) {
                                                        Text(content: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" }, style: caption)
                                                        Row(gap: 6, align: center) {
                                                            Text(content: tr! { "zh-Hans" => "线多", "zh-Hant" => "線多", "en" => "More", "ja" => "多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                                                            Slider(
                                                                id: ap_line_ang,
                                                                label: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" },
                                                                label_hidden: true,
                                                                current: app.anime_pose.line_threshold_deg,
                                                                continuous: true,
                                                                min: 2.0,
                                                                max: 45.0,
                                                                step: 1.0,
                                                            ) => app.host3d_anime_pose_set_stylized_params(
                                                                app.anime_pose.notan_threshold,
                                                                app.anime_pose.line_width,
                                                                app.anime_pose.line_threshold_deg,
                                                                app.anime_pose.line_shade,
                                                                app.anime_pose.toon_steps,
                                                            )
                                                            Text(content: tr! { "zh-Hans" => "线少", "zh-Hant" => "線少", "en" => "Fewer", "ja" => "少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                                                        }
                                                    }

                                                    Row(gap: 6, align: center) {
                                                        Switch(
                                                            id: ap_line_shade,
                                                            label: tr! { "zh-Hans" => "叠加明暗", "zh-Hant" => "疊加明暗", "en" => "Shade Under Lines", "ja" => "影を重ねる", "ko" => "음영 중첩" },
                                                            checked: app.anime_pose.line_shade,
                                                            style: checkbox,
                                                        ) => app.host3d_anime_pose_set_stylized_params(
                                                            app.anime_pose.notan_threshold,
                                                            app.anime_pose.line_width,
                                                            app.anime_pose.line_threshold_deg,
                                                            app.anime_pose.line_shade,
                                                            app.anime_pose.toon_steps,
                                                        )

                                                        Spacer

                                                        if app.anime_pose.line_shade {
                                                            Stack(variant: pref_seg_frame) {
                                                                Row(gap: 0, align: center) {
                                                                    if app.anime_pose.toon_steps <= 2 {
                                                                        Button(id: ap_ls_2_on, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                                                            => app.host3d_anime_pose_set_stylized_params(
                                                                                app.anime_pose.notan_threshold,
                                                                                app.anime_pose.line_width,
                                                                                app.anime_pose.line_threshold_deg,
                                                                                app.anime_pose.line_shade,
                                                                                2,
                                                                            )
                                                                    } else {
                                                                        Button(id: ap_ls_2_off, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                                                            => app.host3d_anime_pose_set_stylized_params(
                                                                                app.anime_pose.notan_threshold,
                                                                                app.anime_pose.line_width,
                                                                                app.anime_pose.line_threshold_deg,
                                                                                app.anime_pose.line_shade,
                                                                                2,
                                                                            )
                                                                    }
                                                                    Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                                                    if app.anime_pose.toon_steps >= 3 {
                                                                        Button(id: ap_ls_3_on, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                                                            => app.host3d_anime_pose_set_stylized_params(
                                                                                app.anime_pose.notan_threshold,
                                                                                app.anime_pose.line_width,
                                                                                app.anime_pose.line_threshold_deg,
                                                                                app.anime_pose.line_shade,
                                                                                3,
                                                                            )
                                                                    } else {
                                                                        Button(id: ap_ls_3_off, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                                                            => app.host3d_anime_pose_set_stylized_params(
                                                                                app.anime_pose.notan_threshold,
                                                                                app.anime_pose.line_width,
                                                                                app.anime_pose.line_threshold_deg,
                                                                                app.anime_pose.line_shade,
                                                                                3,
                                                                            )
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }

                                                Divider

                                                // 6 套预设打光类型
                                                Text(content: tr! { "zh-Hans" => "打光预设", "zh-Hant" => "打光預設", "en" => "Lighting Preset", "ja" => "照明プリセット", "ko" => "조명 프리셋" }, style: caption, emphasis: secondary)
                                                Row(gap: 4, align: center) {
                                                    if app.anime_pose.lighting_preset == AnimePoseLightingPreset::Sun {
                                                        Button(id: ap_lp_sun_on, label: tr! { "zh-Hans" => "太阳自然光", "zh-Hant" => "太陽自然光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "太阳自然光", "zh-Hant" => "太陽自然光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Sun)
                                                    } else {
                                                        Button(id: ap_lp_sun_off, label: tr! { "zh-Hans" => "太阳自然光", "zh-Hant" => "太陽自然光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "太阳自然光", "zh-Hant" => "太陽自然光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Sun)
                                                    }
                                                    if app.anime_pose.lighting_preset == AnimePoseLightingPreset::Studio {
                                                        Button(id: ap_lp_st_on, label: tr! { "zh-Hans" => "棚拍柔光", "zh-Hant" => "棚拍柔光", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "棚拍柔光", "zh-Hant" => "棚拍柔光", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Studio)
                                                    } else {
                                                        Button(id: ap_lp_st_off, label: tr! { "zh-Hans" => "棚拍柔光", "zh-Hant" => "棚拍柔光", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "棚拍柔光", "zh-Hant" => "棚拍柔光", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Studio)
                                                    }
                                                    if app.anime_pose.lighting_preset == AnimePoseLightingPreset::Backlight {
                                                        Button(id: ap_lp_bk_on, label: tr! { "zh-Hans" => "动漫逆光", "zh-Hant" => "動漫逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "动漫逆光", "zh-Hant" => "動漫逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Backlight)
                                                    } else {
                                                        Button(id: ap_lp_bk_off, label: tr! { "zh-Hans" => "动漫逆光", "zh-Hant" => "動漫逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "动漫逆光", "zh-Hant" => "動漫逆光", "en" => "Backlight", "ja" => "逆光", "ko" => "역광" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Backlight)
                                                    }
                                                }
                                                Row(gap: 4, align: center) {
                                                    if app.anime_pose.lighting_preset == AnimePoseLightingPreset::TopDrama {
                                                        Button(id: ap_lp_top_on, label: tr! { "zh-Hans" => "戏剧顶光", "zh-Hant" => "戲劇頂光", "en" => "Top Drama", "ja" => "トップライト", "ko" => "탑 라이트" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "戏剧顶光", "zh-Hant" => "戲劇頂光", "en" => "Top Drama", "ja" => "トップライト", "ko" => "탑 라이트" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::TopDrama)
                                                    } else {
                                                        Button(id: ap_lp_top_off, label: tr! { "zh-Hans" => "戏剧顶光", "zh-Hant" => "戲劇頂光", "en" => "Top Drama", "ja" => "トップライト", "ko" => "탑 라이트" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "戏剧顶光", "zh-Hant" => "戲劇頂光", "en" => "Top Drama", "ja" => "トップライト", "ko" => "탑 라이트" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::TopDrama)
                                                    }
                                                    if app.anime_pose.lighting_preset == AnimePoseLightingPreset::Moonlight {
                                                        Button(id: ap_lp_moon_on, label: tr! { "zh-Hans" => "月夜冷光", "zh-Hant" => "月夜冷光", "en" => "Moonlight", "ja" => "月明かり", "ko" => "달빛" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "月夜冷光", "zh-Hant" => "月夜冷光", "en" => "Moonlight", "ja" => "月明かり", "ko" => "달빛" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Moonlight)
                                                    } else {
                                                        Button(id: ap_lp_moon_off, label: tr! { "zh-Hans" => "月夜冷光", "zh-Hant" => "月夜冷光", "en" => "Moonlight", "ja" => "月明かり", "ko" => "달빛" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "月夜冷光", "zh-Hant" => "月夜冷光", "en" => "Moonlight", "ja" => "月明かり", "ko" => "달빛" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::Moonlight)
                                                    }
                                                    if app.anime_pose.lighting_preset == AnimePoseLightingPreset::NeonDual {
                                                        Button(id: ap_lp_neon_on, label: tr! { "zh-Hans" => "双色霓虹", "zh-Hant" => "雙色霓虹", "en" => "Neon Dual", "ja" => "ネオン二色", "ko" => "네온 듀얼" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "双色霓虹", "zh-Hant" => "雙色霓虹", "en" => "Neon Dual", "ja" => "ネオン二色", "ko" => "네온 듀얼" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::NeonDual)
                                                    } else {
                                                        Button(id: ap_lp_neon_off, label: tr! { "zh-Hans" => "双色霓虹", "zh-Hant" => "雙色霓虹", "en" => "Neon Dual", "ja" => "ネオン二色", "ko" => "네온 듀얼" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "双色霓虹", "zh-Hant" => "雙色霓虹", "en" => "Neon Dual", "ja" => "ネオン二色", "ko" => "네온 듀얼" }, font_size: 12, lines: 1) }
                                                            => app.host3d_anime_pose_set_lighting_preset(AnimePoseLightingPreset::NeonDual)
                                                    }
                                                }

                                                Divider

                                                // 按打光类型显示环境参数
                                                if app.anime_pose.lighting_preset == AnimePoseLightingPreset::Sun {
                                                    Row(align: center) {
                                                        Text(content: tr! { "zh-Hans" => "太阳时间", "zh-Hant" => "太陽時間", "en" => "Sun Time", "ja" => "太陽時刻", "ko" => "태양 시각" }, style: caption)
                                                        Spacer
                                                        Stack(variant: sharp_tag_accent) {
                                                            Row(padding_x: 6, padding_y: 2, align: center) {
                                                                Text(
                                                                    content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: app.anime_pose.sun_time_label },
                                                                    style: caption2,
                                                                    lines: 1,
                                                                )
                                                            }
                                                        }
                                                    }
                                                    Slider(
                                                        id: ap_sun_time_sl,
                                                        label: tr! { "zh-Hans" => "太阳时间", "zh-Hant" => "太陽時間", "en" => "Sun Time", "ja" => "太陽時刻", "ko" => "태양 시각" },
                                                        label_hidden: true,
                                                        current: app.anime_pose.sun_time_hours,
                                                        continuous: true,
                                                        min: 5.0,
                                                        max: 20.0,
                                                        step: 0.25,
                                                    ) => app.host3d_anime_pose_set_studio_params(
                                                        app.anime_pose.sun_time_hours,
                                                        app.anime_pose.sun_azimuth_offset_deg,
                                                        app.anime_pose.light_azimuth_deg,
                                                        app.anime_pose.light_elevation_deg,
                                                        app.anime_pose.follow_camera_light,
                                                        app.anime_pose.ambient_strength,
                                                        app.anime_pose.rim_strength,
                                                        app.anime_pose.cel_threshold,
                                                        app.anime_pose.fov_deg,
                                                    )
                                                    // 快捷时段按钮
                                                    Row(gap: 4, align: center) {
                                                        Button(id: ap_sun_dawn, label: tr! { "zh-Hans" => "晨曦", "zh-Hant" => "晨曦", "en" => "Dawn", "ja" => "朝焼け", "ko" => "새벽" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "晨曦", "zh-Hant" => "晨曦", "en" => "Dawn", "ja" => "朝焼け", "ko" => "새벽" }, font_size: 11, lines: 1) }
                                                            => app.host3d_anime_pose_set_studio_params(6.5, app.anime_pose.sun_azimuth_offset_deg, app.anime_pose.light_azimuth_deg, app.anime_pose.light_elevation_deg, app.anime_pose.follow_camera_light, app.anime_pose.ambient_strength, app.anime_pose.rim_strength, app.anime_pose.cel_threshold, app.anime_pose.fov_deg)
                                                        Button(id: ap_sun_morn, label: tr! { "zh-Hans" => "上午", "zh-Hant" => "上午", "en" => "Morning", "ja" => "午前", "ko" => "오전" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "上午", "zh-Hant" => "上午", "en" => "Morning", "ja" => "午前", "ko" => "오전" }, font_size: 11, lines: 1) }
                                                            => app.host3d_anime_pose_set_studio_params(10.0, app.anime_pose.sun_azimuth_offset_deg, app.anime_pose.light_azimuth_deg, app.anime_pose.light_elevation_deg, app.anime_pose.follow_camera_light, app.anime_pose.ambient_strength, app.anime_pose.rim_strength, app.anime_pose.cel_threshold, app.anime_pose.fov_deg)
                                                        Button(id: ap_sun_noon, label: tr! { "zh-Hans" => "正午", "zh-Hant" => "正午", "en" => "Noon", "ja" => "正午", "ko" => "정오" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "正午", "zh-Hant" => "正午", "en" => "Noon", "ja" => "正午", "ko" => "정오" }, font_size: 11, lines: 1) }
                                                            => app.host3d_anime_pose_set_studio_params(12.5, app.anime_pose.sun_azimuth_offset_deg, app.anime_pose.light_azimuth_deg, app.anime_pose.light_elevation_deg, app.anime_pose.follow_camera_light, app.anime_pose.ambient_strength, app.anime_pose.rim_strength, app.anime_pose.cel_threshold, app.anime_pose.fov_deg)
                                                        Button(id: ap_sun_sunset, label: tr! { "zh-Hans" => "日落", "zh-Hant" => "日落", "en" => "Sunset", "ja" => "夕暮れ", "ko" => "노을" }, width: fill, variant: sharp_btn) { Text(content: tr! { "zh-Hans" => "日落", "zh-Hant" => "日落", "en" => "Sunset", "ja" => "夕暮れ", "ko" => "노을" }, font_size: 11, lines: 1) }
                                                            => app.host3d_anime_pose_set_studio_params(17.75, app.anime_pose.sun_azimuth_offset_deg, app.anime_pose.light_azimuth_deg, app.anime_pose.light_elevation_deg, app.anime_pose.follow_camera_light, app.anime_pose.ambient_strength, app.anime_pose.rim_strength, app.anime_pose.cel_threshold, app.anime_pose.fov_deg)
                                                    }

                                                    Row(align: center) {
                                                        Text(content: tr! { "zh-Hans" => "太阳朝向偏移", "zh-Hant" => "太陽朝向偏移", "en" => "Sun Direction", "ja" => "太陽方位", "ko" => "태양 방위" }, style: caption)
                                                        Spacer
                                                        Text(
                                                            content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.anime_pose.sun_azimuth_offset_deg },
                                                            style: code,
                                                            emphasis: secondary,
                                                        )
                                                    }
                                                    Slider(
                                                        id: ap_sun_az_sl,
                                                        label: tr! { "zh-Hans" => "太阳朝向", "zh-Hant" => "太陽朝向", "en" => "Sun Direction", "ja" => "太陽方位", "ko" => "태양 방위" },
                                                        label_hidden: true,
                                                        current: app.anime_pose.sun_azimuth_offset_deg,
                                                        continuous: true,
                                                        min: -180.0,
                                                        max: 180.0,
                                                        step: 2.0,
                                                    ) => app.host3d_anime_pose_set_studio_params(
                                                        app.anime_pose.sun_time_hours,
                                                        app.anime_pose.sun_azimuth_offset_deg,
                                                        app.anime_pose.light_azimuth_deg,
                                                        app.anime_pose.light_elevation_deg,
                                                        app.anime_pose.follow_camera_light,
                                                        app.anime_pose.ambient_strength,
                                                        app.anime_pose.rim_strength,
                                                        app.anime_pose.cel_threshold,
                                                        app.anime_pose.fov_deg,
                                                    )
                                                } else {
                                                    Row(align: center) {
                                                        Text(content: tr! { "zh-Hans" => "主光方位", "zh-Hant" => "主光方位", "en" => "Light Azimuth", "ja" => "主光方位", "ko" => "주광 방위" }, style: caption)
                                                        Spacer
                                                        Text(
                                                            content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.anime_pose.light_azimuth_deg },
                                                            style: code,
                                                            emphasis: secondary,
                                                        )
                                                    }
                                                    Slider(
                                                        id: ap_laz_sl,
                                                        label: tr! { "zh-Hans" => "主光方位", "zh-Hant" => "主光方位", "en" => "Light Azimuth", "ja" => "主光方位", "ko" => "주광 방위" },
                                                        label_hidden: true,
                                                        current: app.anime_pose.light_azimuth_deg,
                                                        continuous: true,
                                                        min: -180.0,
                                                        max: 180.0,
                                                        step: 2.0,
                                                    ) => app.host3d_anime_pose_set_studio_params(
                                                        app.anime_pose.sun_time_hours,
                                                        app.anime_pose.sun_azimuth_offset_deg,
                                                        app.anime_pose.light_azimuth_deg,
                                                        app.anime_pose.light_elevation_deg,
                                                        app.anime_pose.follow_camera_light,
                                                        app.anime_pose.ambient_strength,
                                                        app.anime_pose.rim_strength,
                                                        app.anime_pose.cel_threshold,
                                                        app.anime_pose.fov_deg,
                                                    )

                                                    Row(align: center) {
                                                        Text(content: tr! { "zh-Hans" => "主光仰角", "zh-Hant" => "主光仰角", "en" => "Light Elevation", "ja" => "主光仰角", "ko" => "주광 고도" }, style: caption)
                                                        Spacer
                                                        Text(
                                                            content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.anime_pose.light_elevation_deg },
                                                            style: code,
                                                            emphasis: secondary,
                                                        )
                                                    }
                                                    Slider(
                                                        id: ap_lel_sl,
                                                        label: tr! { "zh-Hans" => "主光仰角", "zh-Hant" => "主光仰角", "en" => "Light Elevation", "ja" => "主光仰角", "ko" => "주광 고도" },
                                                        label_hidden: true,
                                                        current: app.anime_pose.light_elevation_deg,
                                                        continuous: true,
                                                        min: -35.0,
                                                        max: 85.0,
                                                        step: 1.0,
                                                    ) => app.host3d_anime_pose_set_studio_params(
                                                        app.anime_pose.sun_time_hours,
                                                        app.anime_pose.sun_azimuth_offset_deg,
                                                        app.anime_pose.light_azimuth_deg,
                                                        app.anime_pose.light_elevation_deg,
                                                        app.anime_pose.follow_camera_light,
                                                        app.anime_pose.ambient_strength,
                                                        app.anime_pose.rim_strength,
                                                        app.anime_pose.cel_threshold,
                                                        app.anime_pose.fov_deg,
                                                    )

                                                    Switch(
                                                        id: ap_sw_follow_cam,
                                                        label: tr! { "zh-Hans" => "光照跟随镜头", "zh-Hant" => "光照跟隨鏡頭", "en" => "Follow Camera", "ja" => "カメラ追従光", "ko" => "카메라 조명 추종" },
                                                        checked: app.anime_pose.follow_camera_light,
                                                        style: checkbox,
                                                    ) => app.host3d_anime_pose_set_studio_params(
                                                        app.anime_pose.sun_time_hours,
                                                        app.anime_pose.sun_azimuth_offset_deg,
                                                        app.anime_pose.light_azimuth_deg,
                                                        app.anime_pose.light_elevation_deg,
                                                        app.anime_pose.follow_camera_light,
                                                        app.anime_pose.ambient_strength,
                                                        app.anime_pose.rim_strength,
                                                        app.anime_pose.cel_threshold,
                                                        app.anime_pose.fov_deg,
                                                    )
                                                }

                                                // 通用光影参数：环境光 / 轮廓光 / 明暗阈值
                                                Row(align: center) {
                                                    Text(content: tr! { "zh-Hans" => "环境光", "zh-Hant" => "環境光", "en" => "Ambient", "ja" => "環境光", "ko" => "환경광" }, style: caption)
                                                    Spacer
                                                    Text(
                                                        content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.ambient_strength },
                                                        style: code,
                                                        emphasis: secondary,
                                                    )
                                                }
                                                Slider(
                                                    id: ap_amb_sl,
                                                    label: tr! { "zh-Hans" => "环境光", "zh-Hant" => "環境光", "en" => "Ambient", "ja" => "環境光", "ko" => "환경광" },
                                                    label_hidden: true,
                                                    current: app.anime_pose.ambient_strength,
                                                    continuous: true,
                                                    min: 0.0,
                                                    max: 1.0,
                                                    step: 0.02,
                                                ) => app.host3d_anime_pose_set_studio_params(
                                                    app.anime_pose.sun_time_hours,
                                                    app.anime_pose.sun_azimuth_offset_deg,
                                                    app.anime_pose.light_azimuth_deg,
                                                    app.anime_pose.light_elevation_deg,
                                                    app.anime_pose.follow_camera_light,
                                                    app.anime_pose.ambient_strength,
                                                    app.anime_pose.rim_strength,
                                                    app.anime_pose.cel_threshold,
                                                    app.anime_pose.fov_deg,
                                                )

                                                Row(align: center) {
                                                    Text(content: tr! { "zh-Hans" => "轮廓光", "zh-Hant" => "輪廓光", "en" => "Rim Light", "ja" => "リムライト", "ko" => "림 라이트" }, style: caption)
                                                    Spacer
                                                    Text(
                                                        content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.rim_strength },
                                                        style: code,
                                                        emphasis: secondary,
                                                    )
                                                }
                                                Slider(
                                                    id: ap_rim_sl,
                                                    label: tr! { "zh-Hans" => "轮廓光", "zh-Hant" => "輪廓光", "en" => "Rim Light", "ja" => "リムライト", "ko" => "림 라이트" },
                                                    label_hidden: true,
                                                    current: app.anime_pose.rim_strength,
                                                    continuous: true,
                                                    min: 0.0,
                                                    max: 1.4,
                                                    step: 0.02,
                                                ) => app.host3d_anime_pose_set_studio_params(
                                                    app.anime_pose.sun_time_hours,
                                                    app.anime_pose.sun_azimuth_offset_deg,
                                                    app.anime_pose.light_azimuth_deg,
                                                    app.anime_pose.light_elevation_deg,
                                                    app.anime_pose.follow_camera_light,
                                                    app.anime_pose.ambient_strength,
                                                    app.anime_pose.rim_strength,
                                                    app.anime_pose.cel_threshold,
                                                    app.anime_pose.fov_deg,
                                                )
                                            }
                                        }
                                        AnimePoseTab::Bake => {
                                            Column(gap: 12) {
                                                Switch(
                                                    id: ap_sw_trans_bg,
                                                    label: tr! { "zh-Hans" => "透明背景", "zh-Hant" => "透明背景", "en" => "Transparent Background", "ja" => "透過背景", "ko" => "투명 배경" },
                                                    checked: app.anime_pose.bake_transparent_bg,
                                                    style: checkbox,
                                                ) => app.host3d_anime_pose_set_bake_options(app.anime_pose.bake_transparent_bg, app.anime_pose.bake_resolution)

                                                Text(content: tr! { "zh-Hans" => "烘焙分辨率", "zh-Hant" => "烘焙解析度", "en" => "Bake Resolution", "ja" => "ベイク解像度", "ko" => "베이크 해상도" }, style: caption, emphasis: secondary)
                                                Picker(
                                                    id: ap_bake_res,
                                                    label: tr! { "zh-Hans" => "烘焙分辨率", "zh-Hant" => "烘焙解析度", "en" => "Bake Resolution", "ja" => "ベイク解像度", "ko" => "베이크 해상도" },
                                                    label_hidden: true,
                                                    selected: app.anime_pose.bake_resolution,
                                                    style: menu,
                                                ) => app.host3d_anime_pose_set_bake_options(app.anime_pose.bake_transparent_bg, app.anime_pose.bake_resolution)

                                                if app.anime_pose.bake_status != "" {
                                                    Stack(variant: sharp_tag_success) {
                                                        Row(padding_x: 6, padding_y: 2, align: center) {
                                                            Text(
                                                                content: tr! { "zh-Hans" => "{st}", "zh-Hant" => "{st}", "en" => "{st}", "ja" => "{st}", "ko" => "{st}"; st: app.anime_pose.bake_status },
                                                                style: caption2,
                                                                color: status.success,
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
                    }

                    Divider

                    // 3. 底栏：状态 + 关闭 + 导出 PNG + 烘焙到画布图层
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "{light} · {res}", "zh-Hant" => "{light} · {res}", "en" => "{light} · {res}", "ja" => "{light} · {res}", "ko" => "{light} · {res}";
                                light: app.anime_pose.lighting_preset,
                                res: app.anime_pose.bake_resolution
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Button(
                            id: ap_close,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: ap_export_png,
                            label: tr! { "zh-Hans" => "导出 PNG…", "zh-Hant" => "匯出 PNG…", "en" => "Export PNG…", "ja" => "PNG 書出…", "ko" => "PNG 내보내기…" },
                            save: draft.export_anime_pose_path,
                            suggested_name: tr! { "zh-Hans" => "anime_pose_ref.png", "zh-Hant" => "anime_pose_ref.png", "en" => "anime_pose_ref.png", "ja" => "anime_pose_ref.png", "ko" => "anime_pose_ref.png" },
                            variant: sharp_btn,
                        ) => app.host3d_anime_pose_export_png(draft.export_anime_pose_path)
                        Button(
                            id: ap_bake_canvas,
                            label: tr! { "zh-Hans" => "烘焙到画布图层", "zh-Hant" => "烘焙到畫布圖層", "en" => "Bake to Canvas Layer", "ja" => "キャンバスレイヤーにベイク", "ko" => "캔버스 레이어에 베이크" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.host3d_anime_pose_bake_insert_to_canvas()
                    }
                }
            }
        } => app.close_dialog()
    }
}
