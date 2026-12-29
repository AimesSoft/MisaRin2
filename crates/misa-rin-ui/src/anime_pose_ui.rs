//! 二次元人偶与打光参考工作台（`DialogKind::AnimePoseStudio`）。
//!
//! 极简画师向界面（无 6×7 特训网格与手雕干扰）：
//! - 左侧：实时零拷贝 3D 视口（拖拽旋转、滚轮缩放、双击复位）+ 常用摄影机角度切换条；
//! - 右侧：三栏工作台（姿势与镜头 / 打光环境（含太阳时间等环境参数）/ 烘焙输出）；
//! - 底部：导出 PNG 与一键烘焙至画布图层。

use crate::plugin_ui::*;
use crate::state::{AnimePoseHandTarget, AnimePoseTab, StudioDraft};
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

#[component]
fn anime_pose_pose_camera_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // 1. 参考图识姿
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "参考图识姿", "zh-Hant" => "參考圖識姿", "en" => "Photo Pose", "ja" => "画像からポーズ", "ko" => "참고 이미지 포즈" },
                    style: caption,
                    emphasis: secondary,
                )

                if !app.anime_pose.has_pose_model {
                    Row(gap: 4, align: center) {
                        if app.anime_pose.downloading_pose_model {
                            Button(
                                id: ap_dl_pose_busy,
                                label: tr! {
                                    "zh-Hans" => "下载中 {pct}%",
                                    "zh-Hant" => "下載中 {pct}%",
                                    "en" => "Downloading {pct}%",
                                    "ja" => "取得中 {pct}%",
                                    "ko" => "다운로드 {pct}%";
                                    pct: app.anime_pose.download_pose_progress_pct
                                },
                                enabled: false,
                                width: fill,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "下载中 {pct}%",
                                        "zh-Hant" => "下載中 {pct}%",
                                        "en" => "Downloading {pct}%",
                                        "ja" => "取得中 {pct}%",
                                        "ko" => "다운로드 {pct}%";
                                        pct: app.anime_pose.download_pose_progress_pct
                                    },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.host3d_anime_pose_download_pose_model()
                        } else {
                            Button(
                                id: ap_dl_pose_idle,
                                label: tr! { "zh-Hans" => "下载识姿模型", "zh-Hant" => "下載識姿模型", "en" => "Download Model", "ja" => "モデル取得", "ko" => "모델 다운로드" },
                                width: fill,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "下载识姿模型", "zh-Hant" => "下載識姿模型", "en" => "Download Model", "ja" => "モデル取得", "ko" => "모델 다운로드" }, font_size: 11, lines: 1)
                            } => app.host3d_anime_pose_download_pose_model()
                        }
                        Button(
                            id: ap_import_pose_model,
                            label: tr! { "zh-Hans" => "导入模型", "zh-Hant" => "匯入模型", "en" => "Import Model", "ja" => "モデル読込", "ko" => "모델 가져오기" },
                            pick: draft.anime_pose_model_file,
                            files: ".task .gzip",
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "导入模型", "zh-Hant" => "匯入模型", "en" => "Import Model", "ja" => "モデル読込", "ko" => "모델 가져오기" }, font_size: 11, lines: 1)
                        } => draft.anime_pose_model_pick_trigger.add(1)
                    }
                }

                Row(gap: 4, align: center) {
                    Button(
                        id: ap_pick_photo,
                        label: tr! { "zh-Hans" => "选择参考图", "zh-Hant" => "選擇參考圖", "en" => "Choose Photo", "ja" => "画像を選択", "ko" => "참고 이미지" },
                        pick: draft.anime_pose_photo_file,
                        files: ".png .jpg .jpeg .webp",
                        enabled: !app.anime_pose.photo_fitting,
                        width: fill,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "选择参考图", "zh-Hant" => "選擇參考圖", "en" => "Choose Photo", "ja" => "画像を選択", "ko" => "참고 이미지" }, font_size: 12, lines: 1)
                    } => draft.anime_pose_photo_pick_trigger.add(1)
                    Button(
                        id: ap_clip_photo,
                        label: tr! { "zh-Hans" => "剪贴板识姿", "zh-Hant" => "剪貼簿識姿", "en" => "From Clipboard", "ja" => "クリップボード", "ko" => "클립보드" },
                        enabled: !app.anime_pose.photo_fitting,
                        width: fill,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "剪贴板识姿", "zh-Hant" => "剪貼簿識姿", "en" => "From Clipboard", "ja" => "クリップボード", "ko" => "클립보드" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_fit_photo_clipboard()
                }

                if app.anime_pose.photo_fitting {
                    Progress(style: bar)
                }

                Switch(
                    id: ap_sw_align_cam,
                    label: tr! { "zh-Hans" => "对齐参考图镜头", "zh-Hant" => "對齊參考圖鏡頭", "en" => "Align Camera", "ja" => "カメラを合わせる", "ko" => "카메라 맞춤" },
                    checked: app.anime_pose.photo_align_camera,
                    style: checkbox,
                ) => app.host3d_anime_pose_set_photo_options(
                    app.anime_pose.photo_align_camera,
                    app.anime_pose.show_ref_overlay,
                    app.anime_pose.ref_overlay_opacity,
                )

                if app.anime_pose.has_ref_image {
                    Row(gap: 6, align: center) {
                        Switch(
                            id: ap_sw_ref_ov,
                            label: tr! { "zh-Hans" => "参考叠影", "zh-Hant" => "參考疊影", "en" => "Ref Overlay", "ja" => "下絵重ね表示", "ko" => "참고 오버레이" },
                            checked: app.anime_pose.show_ref_overlay,
                            style: checkbox,
                        ) => app.host3d_anime_pose_set_photo_options(
                            app.anime_pose.photo_align_camera,
                            app.anime_pose.show_ref_overlay,
                            app.anime_pose.ref_overlay_opacity,
                        )
                        Spacer
                        Button(
                            id: ap_clear_ref,
                            label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                            variant: sharp_micro,
                        ) {
                            Text(content: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "消去", "ko" => "지우기" }, font_size: 11, lines: 1)
                        } => app.host3d_anime_pose_clear_ref_image()
                    }
                    Slider(
                        id: ap_ref_op_sl,
                        label: tr! { "zh-Hans" => "叠影不透明度", "zh-Hant" => "疊影不透明度", "en" => "Overlay Opacity", "ja" => "重ね不透明度", "ko" => "오버레이 불투명도" },
                        label_hidden: true,
                        current: app.anime_pose.ref_overlay_opacity,
                        continuous: true,
                        min: 0.05,
                        max: 0.85,
                        step: 0.05,
                    ) => app.host3d_anime_pose_set_photo_options(
                        app.anime_pose.photo_align_camera,
                        app.anime_pose.show_ref_overlay,
                        app.anime_pose.ref_overlay_opacity,
                    )
                }

                if app.anime_pose.photo_status != "" {
                    Text(
                        content: app.anime_pose.photo_status,
                        style: caption2,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
            }

            Divider

            // 2. 自由调姿
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "自由调姿", "zh-Hant" => "自由調姿", "en" => "Pose Controls", "ja" => "ポーズ調整", "ko" => "포즈 조절" },
                    style: caption,
                    emphasis: secondary,
                )

                Row(gap: 4, align: center) {
                    Button(
                        id: ap_look_cam,
                        label: tr! { "zh-Hans" => "看向镜头", "zh-Hant" => "看向鏡頭", "en" => "Look Camera", "ja" => "カメラ目線", "ko" => "카메라 응시" },
                        width: fill,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "看向镜头", "zh-Hant" => "看向鏡頭", "en" => "Look Camera", "ja" => "カメラ目線", "ko" => "카메라 응시" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_look_at_camera()
                    Button(
                        id: ap_flip_h,
                        label: tr! { "zh-Hans" => "左右翻转", "zh-Hant" => "左右翻轉", "en" => "Flip L/R", "ja" => "左右反転", "ko" => "좌우 반전" },
                        width: fill,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "左右翻转", "zh-Hant" => "左右翻轉", "en" => "Flip L/R", "ja" => "左右反転", "ko" => "좌우 반전" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_flip_horizontal()
                    if app.anime_pose.symmetry_mode {
                        Button(
                            id: ap_sym_on,
                            label: tr! { "zh-Hans" => "对称同步", "zh-Hant" => "對稱同步", "en" => "Symmetry", "ja" => "左右対称", "ko" => "대칭 동기" },
                            width: fill,
                            variant: sharp_toggle_on,
                        ) {
                            Text(content: tr! { "zh-Hans" => "对称同步", "zh-Hant" => "對稱同步", "en" => "Symmetry", "ja" => "左右対称", "ko" => "대칭 동기" }, font_size: 12, lines: 1)
                        } => app.host3d_anime_pose_set_gizmo_options(app.anime_pose.show_gizmo, app.anime_pose.pin_feet, false)
                    } else {
                        Button(
                            id: ap_sym_off,
                            label: tr! { "zh-Hans" => "对称同步", "zh-Hant" => "對稱同步", "en" => "Symmetry", "ja" => "左右対称", "ko" => "대칭 동기" },
                            width: fill,
                            variant: sharp_toggle_off,
                        ) {
                            Text(content: tr! { "zh-Hans" => "对称同步", "zh-Hant" => "對稱同步", "en" => "Symmetry", "ja" => "左右対称", "ko" => "대칭 동기" }, font_size: 12, lines: 1)
                        } => app.host3d_anime_pose_set_gizmo_options(app.anime_pose.show_gizmo, app.anime_pose.pin_feet, true)
                    }
                }

                Row(gap: 4, align: center) {
                    Button(
                        id: ap_mir_l2r,
                        label: tr! { "zh-Hans" => "左→右", "zh-Hant" => "左→右", "en" => "L → R", "ja" => "左→右", "ko" => "좌→우" },
                        width: fill,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "左→右", "zh-Hant" => "左→右", "en" => "L → R", "ja" => "左→右", "ko" => "좌→우" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_mirror_side(true)
                    Button(
                        id: ap_mir_r2l,
                        label: tr! { "zh-Hans" => "右→左", "zh-Hant" => "右→左", "en" => "R → L", "ja" => "右→左", "ko" => "우→좌" },
                        width: fill,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "右→左", "zh-Hant" => "右→左", "en" => "R → L", "ja" => "右→左", "ko" => "우→좌" }, font_size: 12, lines: 1)
                    } => app.host3d_anime_pose_mirror_side(false)
                    if app.anime_pose.pin_feet {
                        Button(
                            id: ap_pin_on,
                            label: tr! { "zh-Hans" => "贴地锁定", "zh-Hant" => "貼地鎖定", "en" => "Pin Feet", "ja" => "足接地", "ko" => "발 고정" },
                            width: fill,
                            variant: sharp_toggle_on,
                        ) {
                            Text(content: tr! { "zh-Hans" => "贴地锁定", "zh-Hant" => "貼地鎖定", "en" => "Pin Feet", "ja" => "足接地", "ko" => "발 고정" }, font_size: 12, lines: 1)
                        } => app.host3d_anime_pose_set_gizmo_options(app.anime_pose.show_gizmo, false, app.anime_pose.symmetry_mode)
                    } else {
                        Button(
                            id: ap_pin_off,
                            label: tr! { "zh-Hans" => "贴地锁定", "zh-Hant" => "貼地鎖定", "en" => "Pin Feet", "ja" => "足接地", "ko" => "발 고정" },
                            width: fill,
                            variant: sharp_toggle_off,
                        ) {
                            Text(content: tr! { "zh-Hans" => "贴地锁定", "zh-Hant" => "貼地鎖定", "en" => "Pin Feet", "ja" => "足接地", "ko" => "발 고정" }, font_size: 12, lines: 1)
                        } => app.host3d_anime_pose_set_gizmo_options(app.anime_pose.show_gizmo, true, app.anime_pose.symmetry_mode)
                    }
                }

                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "重心偏移", "zh-Hant" => "重心偏移", "en" => "Weight Shift", "ja" => "重心移動", "ko" => "무게 중심" }, style: caption)
                    Spacer
                    Text(
                        content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.macro_contrapposto },
                        style: code,
                        emphasis: secondary,
                    )
                }
                Slider(
                    id: ap_macro_contra,
                    label: tr! { "zh-Hans" => "重心偏移", "zh-Hant" => "重心偏移", "en" => "Weight Shift", "ja" => "重心移動", "ko" => "무게 중심" },
                    label_hidden: true,
                    current: app.anime_pose.macro_contrapposto,
                    continuous: true,
                    min: -100.0,
                    max: 100.0,
                    step: 1.0,
                ) => app.host3d_anime_pose_set_macro_contrapposto(app.anime_pose.macro_contrapposto)

                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "挺胸含胸", "zh-Hant" => "挺胸含胸", "en" => "Torso Arch", "ja" => "胸反り・丸め", "ko" => "상체 아치" }, style: caption)
                    Spacer
                    Text(
                        content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.macro_torso_arch },
                        style: code,
                        emphasis: secondary,
                    )
                }
                Slider(
                    id: ap_macro_arch,
                    label: tr! { "zh-Hans" => "挺胸含胸", "zh-Hant" => "挺胸含胸", "en" => "Torso Arch", "ja" => "胸反り・丸め", "ko" => "상체 아치" },
                    label_hidden: true,
                    current: app.anime_pose.macro_torso_arch,
                    continuous: true,
                    min: -100.0,
                    max: 100.0,
                    step: 1.0,
                ) => app.host3d_anime_pose_set_macro_torso_arch(app.anime_pose.macro_torso_arch)

                if app.anime_pose.selected_bone_index >= 0 {
                    Stack(variant: sharp_tag) {
                        Column(gap: 6, padding: 8) {
                            Row(gap: 4, align: center) {
                                Text(
                                    content: app.anime_pose.selected_bone_label,
                                    style: caption,
                                    bold: true,
                                    lines: 1,
                                )
                                Spacer
                                Button(
                                    id: ap_reset_sel_bone,
                                    label: tr! { "zh-Hans" => "复位关节", "zh-Hant" => "重設關節", "en" => "Reset Joint", "ja" => "関節リセット", "ko" => "관절 초기화" },
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "复位关节", "zh-Hant" => "重設關節", "en" => "Reset Joint", "ja" => "関節リセット", "ko" => "관절 초기화" }, font_size: 11, lines: 1)
                                } => app.host3d_anime_pose_reset_part("selected")
                                Button(
                                    id: ap_reset_all_bones,
                                    label: tr! { "zh-Hans" => "全部复位", "zh-Hant" => "全部重設", "en" => "Reset All", "ja" => "全リセット", "ko" => "전체 초기화" },
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "全部复位", "zh-Hant" => "全部重設", "en" => "Reset All", "ja" => "全リセット", "ko" => "전체 초기화" }, font_size: 11, lines: 1)
                                } => app.host3d_anime_pose_reset_part("all")
                            }

                            if app.anime_pose.selected_bone_has_x {
                                anime_pose_bone_axis_slider(
                                    app: app,
                                    bone_idx: app.anime_pose.selected_bone_index,
                                    axis: 0,
                                    axis_label: app.anime_pose.selected_bone_x_label,
                                    val_deg: app.anime_pose.selected_bone_x_deg,
                                )
                            }
                            if app.anime_pose.selected_bone_has_y {
                                anime_pose_bone_axis_slider(
                                    app: app,
                                    bone_idx: app.anime_pose.selected_bone_index,
                                    axis: 1,
                                    axis_label: app.anime_pose.selected_bone_y_label,
                                    val_deg: app.anime_pose.selected_bone_y_deg,
                                )
                            }
                            if app.anime_pose.selected_bone_has_z {
                                anime_pose_bone_axis_slider(
                                    app: app,
                                    bone_idx: app.anime_pose.selected_bone_index,
                                    axis: 2,
                                    axis_label: app.anime_pose.selected_bone_z_label,
                                    val_deg: app.anime_pose.selected_bone_z_deg,
                                )
                            }
                            if app.anime_pose.selected_limb_has_pole {
                                Column(gap: 2) {
                                    Row(align: center) {
                                        Text(
                                            content: app.anime_pose.selected_limb_pole_label,
                                            style: caption,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.anime_pose.selected_limb_pole_deg },
                                            style: code,
                                            emphasis: secondary,
                                        )
                                    }
                                    Slider(
                                        id: ap_limb_pole_sl,
                                        label: app.anime_pose.selected_limb_pole_label,
                                        label_hidden: true,
                                        current: app.anime_pose.selected_limb_pole_deg,
                                        continuous: true,
                                        min: -120.0,
                                        max: 120.0,
                                        step: 1.0,
                                    ) => app.host3d_anime_pose_set_selected_limb_pole(app.anime_pose.selected_limb_pole_deg)
                                }
                            }
                        }
                    }
                }

                Button(
                    id: ap_sync_scene3d,
                    label: tr! { "zh-Hans" => "同步到 3D 图层", "zh-Hant" => "同步到 3D 圖層", "en" => "Sync to 3D Layer", "ja" => "3Dレイヤーへ同期", "ko" => "3D 레이어에 동기화" },
                    width: fill,
                    variant: sharp_primary,
                ) => app.host3d_anime_pose_apply_to_scene3d()
            }

            Divider

            // 3. 姿势库
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "姿势库", "zh-Hant" => "姿勢庫", "en" => "Pose Library", "ja" => "ポーズライブラリ", "ko" => "포즈 라이브러리" },
                    style: caption,
                    emphasis: secondary,
                )

                Row(gap: 4, align: center) {
                    TextInput(
                        id: ap_custom_pose_name,
                        label: tr! { "zh-Hans" => "自定义姿势名", "zh-Hant" => "自訂姿勢名稱", "en" => "Custom Pose Name", "ja" => "カスタムポーズ名", "ko" => "사용자 포즈 이름" },
                        label_hidden: true,
                        prompt: tr! { "zh-Hans" => "自定义姿势名", "zh-Hant" => "自訂姿勢名稱", "en" => "Custom pose name", "ja" => "カスタムポーズ名", "ko" => "사용자 포즈 이름" },
                        value: draft.anime_pose_save_name,
                    ) => app.host3d_anime_pose_save_custom_pose(draft.anime_pose_save_name)
                    Button(
                        id: ap_custom_pose_save,
                        label: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                        variant: sharp_btn,
                    ) => app.host3d_anime_pose_save_custom_pose(draft.anime_pose_save_name)
                }

                Column(gap: 4) {
                    ForEach(items: app.anime_pose.custom_poses, key: id) |cp| {
                        Row(gap: 4, align: center) {
                            if cp.id == app.anime_pose.pose_id {
                                Button(
                                    id: ap_cpose_sel,
                                    label: cp.label,
                                    width: fill,
                                    variant: sharp_toggle_on,
                                ) => app.host3d_anime_pose_apply_custom_pose(cp.id)
                            } else {
                                Button(
                                    id: ap_cpose_item,
                                    label: cp.label,
                                    width: fill,
                                    variant: sharp_toggle_off,
                                ) => app.host3d_anime_pose_apply_custom_pose(cp.id)
                            }
                            Button(
                                id: ap_cpose_del,
                                label: tr! { "zh-Hans" => "×", "zh-Hant" => "×", "en" => "×", "ja" => "×", "ko" => "×" },
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "×", "zh-Hant" => "×", "en" => "×", "ja" => "×", "ko" => "×" }, font_size: 11, lines: 1)
                            } => app.host3d_anime_pose_delete_custom_pose(cp.id)
                        }
                    }
                }

                Column(gap: 4) {
                    ForEach(items: app.anime_pose.poses, key: id) |p| {
                        if p.id == app.anime_pose.pose_id {
                            Button(
                                id: ap_pose_sel,
                                label: tr! { "zh-Hans" => "{name}", "zh-Hant" => "{name}", "en" => "{name}", "ja" => "{name}", "ko" => "{name}"; name: p.label },
                                width: fill,
                                variant: sharp_toggle_on,
                            ) => app.host3d_anime_pose_set_pose(p.id)
                        } else {
                            Button(
                                id: ap_pose_item,
                                label: tr! { "zh-Hans" => "{name}", "zh-Hant" => "{name}", "en" => "{name}", "ja" => "{name}", "ko" => "{name}"; name: p.label },
                                width: fill,
                                variant: sharp_toggle_off,
                            ) => app.host3d_anime_pose_set_pose(p.id)
                        }
                    }
                }
            }

            Divider

            // 镜头焦距 FOV
            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "镜头焦距 (FOV)", "zh-Hant" => "鏡頭焦距 (FOV)", "en" => "FOV", "ja" => "画角 (FOV)", "ko" => "화각 (FOV)" }, style: caption)
                Spacer
                Text(
                    content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.anime_pose.fov_deg },
                    style: code,
                    emphasis: secondary,
                )
            }
            Slider(
                id: ap_fov_sl,
                label: tr! { "zh-Hans" => "FOV", "zh-Hant" => "FOV", "en" => "FOV", "ja" => "FOV", "ko" => "FOV" },
                label_hidden: true,
                current: app.anime_pose.fov_deg,
                continuous: true,
                min: 18.0,
                max: 80.0,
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

            // 镜头旋转 (Roll)
            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "镜头旋转", "zh-Hant" => "鏡頭旋轉", "en" => "Camera Roll", "ja" => "カメラ回転", "ko" => "카메라 회전" }, style: caption)
                Spacer
                Text(
                    content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.anime_pose.roll_deg },
                    style: code,
                    emphasis: secondary,
                )
            }
            Slider(
                id: ap_roll_sl,
                label: tr! { "zh-Hans" => "镜头旋转", "zh-Hant" => "鏡頭旋轉", "en" => "Camera Roll", "ja" => "カメラ回転", "ko" => "카메라 회전" },
                label_hidden: true,
                current: app.anime_pose.roll_deg,
                continuous: true,
                min: -180.0,
                max: 180.0,
                step: 1.0,
            ) => app.host3d_anime_pose_set_camera_roll(app.anime_pose.roll_deg)

            Divider

            // 三渲二矫正与显示开关
            Switch(
                id: ap_sw_correct,
                label: tr! { "zh-Hans" => "三渲二视角矫正", "zh-Hant" => "三渲二視角矯正", "en" => "Anime View Correction", "ja" => "アニメ視点補正", "ko" => "애니 시점 보정" },
                checked: app.anime_pose.anime_correct_enabled,
                style: checkbox,
            ) => app.host3d_anime_pose_set_display_flags(
                app.anime_pose.anime_correct_enabled,
                app.anime_pose.anime_correct_strength,
                app.anime_pose.show_outline,
                app.anime_pose.outline_width,
                app.anime_pose.show_face_guides,
                app.anime_pose.show_body_guides,
                app.anime_pose.show_texture,
            )

            if app.anime_pose.anime_correct_enabled {
                Row(align: center) {
                    Text(content: tr! { "zh-Hans" => "矫正强度", "zh-Hant" => "矯正強度", "en" => "Correction Strength", "ja" => "補正の強さ", "ko" => "보정 강도" }, style: caption)
                    Spacer
                    Text(
                        content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.anime_correct_strength },
                        style: code,
                        emphasis: secondary,
                    )
                }
                Slider(
                    id: ap_correct_strength,
                    label: tr! { "zh-Hans" => "矫正强度", "zh-Hant" => "矯正強度", "en" => "Correction Strength", "ja" => "補正の強さ", "ko" => "보정 강도" },
                    label_hidden: true,
                    current: app.anime_pose.anime_correct_strength,
                    continuous: true,
                    min: 0.0,
                    max: 1.5,
                    step: 0.05,
                ) => app.host3d_anime_pose_set_display_flags(
                    app.anime_pose.anime_correct_enabled,
                    app.anime_pose.anime_correct_strength,
                    app.anime_pose.show_outline,
                    app.anime_pose.outline_width,
                    app.anime_pose.show_face_guides,
                    app.anime_pose.show_body_guides,
                    app.anime_pose.show_texture,
                )
            }

            if app.anime_pose.render_mode != AnimePoseRenderMode::Notan
                && app.anime_pose.render_mode != AnimePoseRenderMode::LineArt
            {
                Switch(
                    id: ap_sw_outline,
                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Outline", "ja" => "輪郭線", "ko" => "외곽선" },
                    checked: app.anime_pose.show_outline,
                    style: checkbox,
                ) => app.host3d_anime_pose_set_display_flags(
                    app.anime_pose.anime_correct_enabled,
                    app.anime_pose.anime_correct_strength,
                    app.anime_pose.show_outline,
                    app.anime_pose.outline_width,
                    app.anime_pose.show_face_guides,
                    app.anime_pose.show_body_guides,
                    app.anime_pose.show_texture,
                )

                if app.anime_pose.show_outline {
                    Row(align: center) {
                        Text(content: tr! { "zh-Hans" => "描边粗细", "zh-Hant" => "描邊粗細", "en" => "Outline Width", "ja" => "輪郭線の太さ", "ko" => "외곽선 두께" }, style: caption)
                        Spacer
                        Text(
                            content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.outline_width },
                            style: code,
                            emphasis: secondary,
                        )
                    }
                    Slider(
                        id: ap_outline_w,
                        label: tr! { "zh-Hans" => "描边粗细", "zh-Hant" => "描邊粗細", "en" => "Outline Width", "ja" => "輪郭線の太さ", "ko" => "외곽선 두께" },
                        label_hidden: true,
                        current: app.anime_pose.outline_width,
                        continuous: true,
                        min: 0.4,
                        max: 3.5,
                        step: 0.1,
                    ) => app.host3d_anime_pose_set_display_flags(
                        app.anime_pose.anime_correct_enabled,
                        app.anime_pose.anime_correct_strength,
                        app.anime_pose.show_outline,
                        app.anime_pose.outline_width,
                        app.anime_pose.show_face_guides,
                        app.anime_pose.show_body_guides,
                        app.anime_pose.show_texture,
                    )
                }
            }

            Row(gap: 10, align: center) {
                Switch(
                    id: ap_sw_face_guides,
                    label: tr! { "zh-Hans" => "五官辅助线", "zh-Hant" => "五官輔助線", "en" => "Face Guides", "ja" => "顔ガイド線", "ko" => "얼굴 보조선" },
                    checked: app.anime_pose.show_face_guides,
                    style: checkbox,
                ) => app.host3d_anime_pose_set_display_flags(
                    app.anime_pose.anime_correct_enabled,
                    app.anime_pose.anime_correct_strength,
                    app.anime_pose.show_outline,
                    app.anime_pose.outline_width,
                    app.anime_pose.show_face_guides,
                    app.anime_pose.show_body_guides,
                    app.anime_pose.show_texture,
                )
                Switch(
                    id: ap_sw_body_guides,
                    label: tr! { "zh-Hans" => "身体辅助线", "zh-Hant" => "身體輔助線", "en" => "Body Guides", "ja" => "体ガイド線", "ko" => "신체 보조선" },
                    checked: app.anime_pose.show_body_guides,
                    style: checkbox,
                ) => app.host3d_anime_pose_set_display_flags(
                    app.anime_pose.anime_correct_enabled,
                    app.anime_pose.anime_correct_strength,
                    app.anime_pose.show_outline,
                    app.anime_pose.outline_width,
                    app.anime_pose.show_face_guides,
                    app.anime_pose.show_body_guides,
                    app.anime_pose.show_texture,
                )
            }
        }
    }
}

#[component]
fn anime_pose_bone_axis_slider(
    app: misarin::Client,
    bone_idx: i64,
    axis: i64,
    #[content] axis_label: String,
    val_deg: f64,
) -> impl View {
    ui! {
        Column(gap: 2) {
            Row(align: center) {
                Text(content: axis_label, style: caption, lines: 1)
                Spacer
                Text(
                    content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: val_deg },
                    style: code,
                    emphasis: secondary,
                )
            }
            if axis == 0 {
                if bone_idx == 0 {
                    Slider(id: ap_bx_0, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -85.0, max: 85.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 1 || bone_idx == 2 {
                    Slider(id: ap_bx_12, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 45.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 3 {
                    Slider(id: ap_bx_3, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 35.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 4 {
                    Slider(id: ap_bx_4, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -40.0, max: 40.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 5 || bone_idx == 9 {
                    Slider(id: ap_bx_59, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -20.0, max: 20.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 6 || bone_idx == 10 {
                    Slider(id: ap_bx_610, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -170.0, max: 70.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 7 || bone_idx == 11 {
                    Slider(id: ap_bx_711, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -145.0, max: 0.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 8 || bone_idx == 12 {
                    Slider(id: ap_bx_812, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -75.0, max: 75.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 13 || bone_idx == 16 {
                    Slider(id: ap_bx_1316, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -130.0, max: 45.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else if bone_idx == 14 || bone_idx == 17 {
                    Slider(id: ap_bx_1417, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: 0.0, max: 145.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                } else {
                    Slider(id: ap_bx_foot, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -45.0, max: 65.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(0, val_deg)
                }
            } else if axis == 1 {
                if bone_idx == 0 {
                    Slider(id: ap_by_0, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -180.0, max: 180.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else if bone_idx == 1 || bone_idx == 2 || bone_idx == 3 {
                    Slider(id: ap_by_123, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -45.0, max: 45.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else if bone_idx == 4 {
                    Slider(id: ap_by_4, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -65.0, max: 65.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else if bone_idx == 6 || bone_idx == 10 {
                    Slider(id: ap_by_610, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -105.0, max: 105.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else if bone_idx == 7 || bone_idx == 11 {
                    Slider(id: ap_by_711, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -85.0, max: 85.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else if bone_idx == 8 || bone_idx == 12 {
                    Slider(id: ap_by_812, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -30.0, max: 30.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else if bone_idx == 13 || bone_idx == 16 {
                    Slider(id: ap_by_1316, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -55.0, max: 55.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                } else {
                    Slider(id: ap_by_25, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -25.0, max: 25.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(1, val_deg)
                }
            } else {
                if bone_idx == 0 {
                    Slider(id: ap_bz_0, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -65.0, max: 65.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 1 || bone_idx == 2 {
                    Slider(id: ap_bz_12, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -30.0, max: 30.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 4 {
                    Slider(id: ap_bz_4, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 35.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 5 {
                    Slider(id: ap_bz_5, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -12.0, max: 32.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 9 {
                    Slider(id: ap_bz_9, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -32.0, max: 12.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 6 {
                    Slider(id: ap_bz_6, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -35.0, max: 165.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 10 {
                    Slider(id: ap_bz_10, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -165.0, max: 35.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 8 || bone_idx == 12 {
                    Slider(id: ap_bz_812, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -45.0, max: 45.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 13 {
                    Slider(id: ap_bz_13, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -25.0, max: 75.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else if bone_idx == 16 {
                    Slider(id: ap_bz_16, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -75.0, max: 25.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                } else {
                    Slider(id: ap_bz_25, label: axis_label, label_hidden: true, current: val_deg, continuous: true, min: -25.0, max: 25.0, step: 1.0)
                        => app.host3d_anime_pose_set_selected_bone_axis(2, val_deg)
                }
            }
        }
    }
}

#[component]
fn anime_pose_body_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 10) {
            Text(content: tr! { "zh-Hans" => "胸围预设", "zh-Hant" => "胸圍預設", "en" => "Bust Presets", "ja" => "バストプリセット", "ko" => "가슴 프리셋" }, style: caption, emphasis: secondary)
            Column(gap: 4) {
                Row(gap: 4, align: center) {
                    if app.anime_pose.bust_preset == "flat" {
                        Button(id: ap_bp_flat_on, label: tr! { "zh-Hans" => "平胸", "zh-Hant" => "平胸", "en" => "Flat", "ja" => "フラット", "ko" => "슬림" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "平胸", "zh-Hant" => "平胸", "en" => "Flat", "ja" => "フラット", "ko" => "슬림" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("flat")
                    } else {
                        Button(id: ap_bp_flat_off, label: tr! { "zh-Hans" => "平胸", "zh-Hant" => "平胸", "en" => "Flat", "ja" => "フラット", "ko" => "슬림" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "平胸", "zh-Hant" => "平胸", "en" => "Flat", "ja" => "フラット", "ko" => "슬림" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("flat")
                    }
                    if app.anime_pose.bust_preset == "petite" {
                        Button(id: ap_bp_petite_on, label: tr! { "zh-Hans" => "纤细", "zh-Hant" => "纖細", "en" => "Petite", "ja" => "控えめ", "ko" => "아담" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "纤细", "zh-Hant" => "纖細", "en" => "Petite", "ja" => "控えめ", "ko" => "아담" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("petite")
                    } else {
                        Button(id: ap_bp_petite_off, label: tr! { "zh-Hans" => "纤细", "zh-Hant" => "纖細", "en" => "Petite", "ja" => "控えめ", "ko" => "아담" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "纤细", "zh-Hant" => "纖細", "en" => "Petite", "ja" => "控えめ", "ko" => "아담" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("petite")
                    }
                    if app.anime_pose.bust_preset == "standard" {
                        Button(id: ap_bp_std_on, label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("standard")
                    } else {
                        Button(id: ap_bp_std_off, label: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "标准", "zh-Hant" => "標準", "en" => "Standard", "ja" => "標準", "ko" => "표준" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("standard")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.bust_preset == "full" {
                        Button(id: ap_bp_full_on, label: tr! { "zh-Hans" => "丰满", "zh-Hant" => "豐滿", "en" => "Full", "ja" => "豊満", "ko" => "풍만" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "丰满", "zh-Hant" => "豐滿", "en" => "Full", "ja" => "豊満", "ko" => "풍만" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("full")
                    } else {
                        Button(id: ap_bp_full_off, label: tr! { "zh-Hans" => "丰满", "zh-Hant" => "豐滿", "en" => "Full", "ja" => "豊満", "ko" => "풍만" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "丰满", "zh-Hant" => "豐滿", "en" => "Full", "ja" => "豊満", "ko" => "풍만" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("full")
                    }
                    if app.anime_pose.bust_preset == "voluptuous" {
                        Button(id: ap_bp_vol_on, label: tr! { "zh-Hans" => "夸张巨乳", "zh-Hant" => "誇張巨乳", "en" => "Voluptuous", "ja" => "グラマー", "ko" => "글래머" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "夸张巨乳", "zh-Hant" => "誇張巨乳", "en" => "Voluptuous", "ja" => "グラマー", "ko" => "글래머" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("voluptuous")
                    } else {
                        Button(id: ap_bp_vol_off, label: tr! { "zh-Hans" => "夸张巨乳", "zh-Hant" => "誇張巨乳", "en" => "Voluptuous", "ja" => "グラマー", "ko" => "글래머" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "夸张巨乳", "zh-Hant" => "誇張巨乳", "en" => "Voluptuous", "ja" => "グラマー", "ko" => "글래머" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("voluptuous")
                    }
                    if app.anime_pose.bust_preset == "exaggerated" {
                        Button(id: ap_bp_exaggerated_on, label: tr! { "zh-Hans" => "超乳", "zh-Hant" => "超乳", "en" => "Exaggerated", "ja" => "超乳", "ko" => "초거유" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "超乳", "zh-Hant" => "超乳", "en" => "Exaggerated", "ja" => "超乳", "ko" => "초거유" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("exaggerated")
                    } else {
                        Button(id: ap_bp_exaggerated_off, label: tr! { "zh-Hans" => "超乳", "zh-Hant" => "超乳", "en" => "Exaggerated", "ja" => "超乳", "ko" => "초거유" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "超乳", "zh-Hant" => "超乳", "en" => "Exaggerated", "ja" => "超乳", "ko" => "초거유" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_bust_preset("exaggerated")
                    }
                }
            }

            Divider

            Text(content: tr! { "zh-Hans" => "胸型与重力", "zh-Hant" => "胸型與重力", "en" => "Bust & Gravity", "ja" => "バスト・重力", "ko" => "가슴 및 중력" }, style: caption, emphasis: secondary)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "胸围", "zh-Hant" => "胸圍", "en" => "Bust Size", "ja" => "バストサイズ", "ko" => "가슴 크기" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.bust_size }, style: code, emphasis: secondary)
            }
            Slider(id: ap_body_bust_size, label: tr! { "zh-Hans" => "胸围", "zh-Hant" => "胸圍", "en" => "Bust Size", "ja" => "バストサイズ", "ko" => "가슴 크기" }, label_hidden: true, current: app.anime_pose.bust_size, continuous: true, min: -1.0, max: 2.0, step: 0.02)
                => app.host3d_anime_pose_set_bust_params(app.anime_pose.bust_size, app.anime_pose.bust_gravity, app.anime_pose.bust_cleavage)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "重力 / 托举感", "zh-Hant" => "重力 / 托舉感", "en" => "Gravity / Support", "ja" => "重力・垂れ感", "ko" => "중력 / 지지감" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.bust_gravity }, style: code, emphasis: secondary)
            }
            Slider(id: ap_body_bust_grav, label: tr! { "zh-Hans" => "重力 / 托举感", "zh-Hant" => "重力 / 托舉感", "en" => "Gravity / Support", "ja" => "重力・垂れ感", "ko" => "중력 / 지지감" }, label_hidden: true, current: app.anime_pose.bust_gravity, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_bust_params(app.anime_pose.bust_size, app.anime_pose.bust_gravity, app.anime_pose.bust_cleavage)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "聚拢 / 外扩", "zh-Hant" => "聚攏 / 外擴", "en" => "Gather / Spread", "ja" => "寄せ・広がり", "ko" => "모임 / 퍼짐" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.bust_cleavage }, style: code, emphasis: secondary)
            }
            Slider(id: ap_body_bust_cleave, label: tr! { "zh-Hans" => "聚拢 / 外扩", "zh-Hant" => "聚攏 / 外擴", "en" => "Gather / Spread", "ja" => "寄せ・広がり", "ko" => "모임 / 퍼짐" }, label_hidden: true, current: app.anime_pose.bust_cleavage, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_bust_params(app.anime_pose.bust_size, app.anime_pose.bust_gravity, app.anime_pose.bust_cleavage)

            if app.anime_pose.has_extra_body_morphs {
                Divider
                Text(content: tr! { "zh-Hans" => "躯干与体型", "zh-Hant" => "軀幹與體型", "en" => "Torso & Body", "ja" => "胴体・体型", "ko" => "몸통 및 체형" }, style: caption, emphasis: secondary)
                ForEach(items: app.anime_pose.body_morphs, key: id) |m| {
                    Column(gap: 4) {
                        Row(align: center) {
                            Text(content: m.label, style: caption)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: m.value }, style: code, emphasis: secondary)
                        }
                        if m.min < 0.0 {
                            Slider(id: ap_body_morph_bi, label: m.label, label_hidden: true, current: m.value, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                                => app.host3d_anime_pose_set_body_morph(m.id, m.value)
                        } else {
                            Slider(id: ap_body_morph_uni, label: m.label, label_hidden: true, current: m.value, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                                => app.host3d_anime_pose_set_body_morph(m.id, m.value)
                        }
                    }
                }
            }

            Divider
            Button(id: ap_body_reset, label: tr! { "zh-Hans" => "重置体型", "zh-Hant" => "重置體型", "en" => "Reset Body", "ja" => "体型をリセット", "ko" => "체형 초기화" }, width: fill, variant: sharp_btn)
                => app.host3d_anime_pose_reset_body_shape()
        }
    }
}

#[component]
fn anime_pose_hands_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // 左右手控制目标切换
            Row(gap: 4, align: center) {
                if draft.anime_pose_hand_target == AnimePoseHandTarget::Both {
                    Button(id: ap_ht_both_on, label: tr! { "zh-Hans" => "同步双手", "zh-Hant" => "同步雙手", "en" => "Both", "ja" => "両手同期", "ko" => "양손" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "同步双手", "zh-Hant" => "同步雙手", "en" => "Both", "ja" => "両手同期", "ko" => "양손" }, font_size: 12, lines: 1) }
                        => draft.anime_pose_hand_target.set(AnimePoseHandTarget::Both)
                } else {
                    Button(id: ap_ht_both_off, label: tr! { "zh-Hans" => "同步双手", "zh-Hant" => "同步雙手", "en" => "Both", "ja" => "両手同期", "ko" => "양손" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "同步双手", "zh-Hant" => "同步雙手", "en" => "Both", "ja" => "両手同期", "ko" => "양손" }, font_size: 12, lines: 1) }
                        => draft.anime_pose_hand_target.set(AnimePoseHandTarget::Both)
                }
                if draft.anime_pose_hand_target == AnimePoseHandTarget::Left {
                    Button(id: ap_ht_l_on, label: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, font_size: 12, lines: 1) }
                        => draft.anime_pose_hand_target.set(AnimePoseHandTarget::Left)
                } else {
                    Button(id: ap_ht_l_off, label: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "左手", "zh-Hant" => "左手", "en" => "Left", "ja" => "左手", "ko" => "왼손" }, font_size: 12, lines: 1) }
                        => draft.anime_pose_hand_target.set(AnimePoseHandTarget::Left)
                }
                if draft.anime_pose_hand_target == AnimePoseHandTarget::Right {
                    Button(id: ap_ht_r_on, label: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, font_size: 12, lines: 1) }
                        => draft.anime_pose_hand_target.set(AnimePoseHandTarget::Right)
                } else {
                    Button(id: ap_ht_r_off, label: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "右手", "zh-Hant" => "右手", "en" => "Right", "ja" => "右手", "ko" => "오른손" }, font_size: 12, lines: 1) }
                        => draft.anime_pose_hand_target.set(AnimePoseHandTarget::Right)
                }
            }

            match draft.anime_pose_hand_target {
                AnimePoseHandTarget::Both => { anime_pose_hand_controls_both(app: app) }
                AnimePoseHandTarget::Left => { anime_pose_hand_controls_left(app: app) }
                AnimePoseHandTarget::Right => { anime_pose_hand_controls_right(app: app) }
            }
        }
    }
}

#[component]
fn anime_pose_hand_controls_both(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 10) {
            Text(content: tr! { "zh-Hans" => "常用手势预设", "zh-Hant" => "常用手勢預設", "en" => "Hand Presets", "ja" => "ハンドプリセット", "ko" => "손 프리셋" }, style: caption, emphasis: secondary)
            Column(gap: 4) {
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "relax" && app.anime_pose.right_hand.preset_id == "relax" {
                        Button(id: ap_hpb_relax_on, label: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "relax")
                    } else {
                        Button(id: ap_hpb_relax_off, label: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "relax")
                    }
                    if app.anime_pose.left_hand.preset_id == "open" && app.anime_pose.right_hand.preset_id == "open" {
                        Button(id: ap_hpb_open_on, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "open")
                    } else {
                        Button(id: ap_hpb_open_off, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "open")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "fist" && app.anime_pose.right_hand.preset_id == "fist" {
                        Button(id: ap_hpb_fist_on, label: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "fist")
                    } else {
                        Button(id: ap_hpb_fist_off, label: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "fist")
                    }
                    if app.anime_pose.left_hand.preset_id == "peace" && app.anime_pose.right_hand.preset_id == "peace" {
                        Button(id: ap_hpb_peace_on, label: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "peace")
                    } else {
                        Button(id: ap_hpb_peace_off, label: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "peace")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "point" && app.anime_pose.right_hand.preset_id == "point" {
                        Button(id: ap_hpb_point_on, label: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "point")
                    } else {
                        Button(id: ap_hpb_point_off, label: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "point")
                    }
                    if app.anime_pose.left_hand.preset_id == "hold" && app.anime_pose.right_hand.preset_id == "hold" {
                        Button(id: ap_hpb_hold_on, label: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "hold")
                    } else {
                        Button(id: ap_hpb_hold_off, label: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "hold")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "ok" && app.anime_pose.right_hand.preset_id == "ok" {
                        Button(id: ap_hpb_ok_on, label: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "ok")
                    } else {
                        Button(id: ap_hpb_ok_off, label: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "ok")
                    }
                    if app.anime_pose.left_hand.preset_id == "thumbs_up" && app.anime_pose.right_hand.preset_id == "thumbs_up" {
                        Button(id: ap_hpb_tu_on, label: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "thumbs_up")
                    } else {
                        Button(id: ap_hpb_tu_off, label: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "thumbs_up")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "flat" && app.anime_pose.right_hand.preset_id == "flat" {
                        Button(id: ap_hpb_flat_on, label: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "flat")
                    } else {
                        Button(id: ap_hpb_flat_off, label: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "flat")
                    }
                    if app.anime_pose.left_hand.preset_id == "cute_paw" && app.anime_pose.right_hand.preset_id == "cute_paw" {
                        Button(id: ap_hpb_paw_on, label: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "cute_paw")
                    } else {
                        Button(id: ap_hpb_paw_off, label: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("both", "cute_paw")
                    }
                }
            }

            Divider

            Text(content: tr! { "zh-Hans" => "五指微调", "zh-Hant" => "五指微調", "en" => "Finger Controls", "ja" => "指の調整", "ko" => "손가락 조절" }, style: caption, emphasis: secondary)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "大拇指", "zh-Hant" => "大拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.thumb_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_thumb, label: tr! { "zh-Hans" => "大拇指", "zh-Hant" => "大拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, label_hidden: true, current: app.anime_pose.left_hand.thumb_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差し指", "ko" => "검지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.index_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_index, label: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差し指", "ko" => "검지" }, label_hidden: true, current: app.anime_pose.left_hand.index_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.middle_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_middle, label: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" }, label_hidden: true, current: app.anime_pose.left_hand.middle_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.ring_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_ring, label: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, label_hidden: true, current: app.anime_pose.left_hand.ring_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.pinky_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_pinky, label: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, label_hidden: true, current: app.anime_pose.left_hand.pinky_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Spread", "ja" => "開き", "ko" => "벌림" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.spread }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_spread, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Spread", "ja" => "開き", "ko" => "벌림" }, label_hidden: true, current: app.anime_pose.left_hand.spread, continuous: true, min: -0.5, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "拇指对掌", "zh-Hant" => "拇指對掌", "en" => "Thumb Oppose", "ja" => "親指内転", "ko" => "엄지 맞섬" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.thumb_oppose }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hb_opp, label: tr! { "zh-Hans" => "拇指对掌", "zh-Hant" => "拇指對掌", "en" => "Thumb Oppose", "ja" => "親指内転", "ko" => "엄지 맞섬" }, label_hidden: true, current: app.anime_pose.left_hand.thumb_oppose, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("both", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)
        }
    }
}

#[component]
fn anime_pose_hand_controls_left(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 10) {
            Text(content: tr! { "zh-Hans" => "常用手势预设", "zh-Hant" => "常用手勢預設", "en" => "Hand Presets", "ja" => "ハンドプリセット", "ko" => "손 프리셋" }, style: caption, emphasis: secondary)
            Column(gap: 4) {
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "relax" {
                        Button(id: ap_hpl_relax_on, label: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "relax")
                    } else {
                        Button(id: ap_hpl_relax_off, label: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "relax")
                    }
                    if app.anime_pose.left_hand.preset_id == "open" {
                        Button(id: ap_hpl_open_on, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "open")
                    } else {
                        Button(id: ap_hpl_open_off, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "open")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "fist" {
                        Button(id: ap_hpl_fist_on, label: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "fist")
                    } else {
                        Button(id: ap_hpl_fist_off, label: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "fist")
                    }
                    if app.anime_pose.left_hand.preset_id == "peace" {
                        Button(id: ap_hpl_peace_on, label: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "peace")
                    } else {
                        Button(id: ap_hpl_peace_off, label: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "peace")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "point" {
                        Button(id: ap_hpl_point_on, label: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "point")
                    } else {
                        Button(id: ap_hpl_point_off, label: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "point")
                    }
                    if app.anime_pose.left_hand.preset_id == "hold" {
                        Button(id: ap_hpl_hold_on, label: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "hold")
                    } else {
                        Button(id: ap_hpl_hold_off, label: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "hold")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "ok" {
                        Button(id: ap_hpl_ok_on, label: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "ok")
                    } else {
                        Button(id: ap_hpl_ok_off, label: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "ok")
                    }
                    if app.anime_pose.left_hand.preset_id == "thumbs_up" {
                        Button(id: ap_hpl_tu_on, label: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "thumbs_up")
                    } else {
                        Button(id: ap_hpl_tu_off, label: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "thumbs_up")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.left_hand.preset_id == "flat" {
                        Button(id: ap_hpl_flat_on, label: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "flat")
                    } else {
                        Button(id: ap_hpl_flat_off, label: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "flat")
                    }
                    if app.anime_pose.left_hand.preset_id == "cute_paw" {
                        Button(id: ap_hpl_paw_on, label: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "cute_paw")
                    } else {
                        Button(id: ap_hpl_paw_off, label: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("left", "cute_paw")
                    }
                }
            }

            Divider

            Text(content: tr! { "zh-Hans" => "五指微调", "zh-Hant" => "五指微調", "en" => "Finger Controls", "ja" => "指の調整", "ko" => "손가락 조절" }, style: caption, emphasis: secondary)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "大拇指", "zh-Hant" => "大拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.thumb_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_thumb, label: tr! { "zh-Hans" => "大拇指", "zh-Hant" => "大拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, label_hidden: true, current: app.anime_pose.left_hand.thumb_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差し指", "ko" => "검지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.index_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_index, label: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差し指", "ko" => "검지" }, label_hidden: true, current: app.anime_pose.left_hand.index_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.middle_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_middle, label: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" }, label_hidden: true, current: app.anime_pose.left_hand.middle_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.ring_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_ring, label: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, label_hidden: true, current: app.anime_pose.left_hand.ring_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.pinky_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_pinky, label: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, label_hidden: true, current: app.anime_pose.left_hand.pinky_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Spread", "ja" => "開き", "ko" => "벌림" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.spread }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_spread, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Spread", "ja" => "開き", "ko" => "벌림" }, label_hidden: true, current: app.anime_pose.left_hand.spread, continuous: true, min: -0.5, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "拇指对掌", "zh-Hant" => "拇指對掌", "en" => "Thumb Oppose", "ja" => "親指内転", "ko" => "엄지 맞섬" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.left_hand.thumb_oppose }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hl_opp, label: tr! { "zh-Hans" => "拇指对掌", "zh-Hant" => "拇指對掌", "en" => "Thumb Oppose", "ja" => "親指内転", "ko" => "엄지 맞섬" }, label_hidden: true, current: app.anime_pose.left_hand.thumb_oppose, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("left", app.anime_pose.left_hand.thumb_curl, app.anime_pose.left_hand.index_curl, app.anime_pose.left_hand.middle_curl, app.anime_pose.left_hand.ring_curl, app.anime_pose.left_hand.pinky_curl, app.anime_pose.left_hand.spread, app.anime_pose.left_hand.thumb_oppose)
        }
    }
}

#[component]
fn anime_pose_hand_controls_right(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 10) {
            Text(content: tr! { "zh-Hans" => "常用手势预设", "zh-Hant" => "常用手勢預設", "en" => "Hand Presets", "ja" => "ハンドプリセット", "ko" => "손 프리셋" }, style: caption, emphasis: secondary)
            Column(gap: 4) {
                Row(gap: 4, align: center) {
                    if app.anime_pose.right_hand.preset_id == "relax" {
                        Button(id: ap_hpr_relax_on, label: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "relax")
                    } else {
                        Button(id: ap_hpr_relax_off, label: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "自然放松", "zh-Hant" => "自然放鬆", "en" => "Relaxed", "ja" => "リラックス", "ko" => "자연스럽게" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "relax")
                    }
                    if app.anime_pose.right_hand.preset_id == "open" {
                        Button(id: ap_hpr_open_on, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "open")
                    } else {
                        Button(id: ap_hpr_open_off, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Open", "ja" => "パー", "ko" => "활짝 펴기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "open")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.right_hand.preset_id == "fist" {
                        Button(id: ap_hpr_fist_on, label: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "fist")
                    } else {
                        Button(id: ap_hpr_fist_off, label: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "紧握拳头", "zh-Hant" => "緊握拳頭", "en" => "Fist", "ja" => "グー", "ko" => "주먹" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "fist")
                    }
                    if app.anime_pose.right_hand.preset_id == "peace" {
                        Button(id: ap_hpr_peace_on, label: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "peace")
                    } else {
                        Button(id: ap_hpr_peace_off, label: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "剪刀手", "zh-Hant" => "剪刀手", "en" => "Peace", "ja" => "ピース", "ko" => "브이" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "peace")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.right_hand.preset_id == "point" {
                        Button(id: ap_hpr_point_on, label: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "point")
                    } else {
                        Button(id: ap_hpr_point_off, label: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "食指指向", "zh-Hant" => "食指指向", "en" => "Point", "ja" => "指差し", "ko" => "가리키기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "point")
                    }
                    if app.anime_pose.right_hand.preset_id == "hold" {
                        Button(id: ap_hpr_hold_on, label: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "hold")
                    } else {
                        Button(id: ap_hpr_hold_off, label: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "轻握道具", "zh-Hant" => "輕握道具", "en" => "Hold", "ja" => "持ち手", "ko" => "쥐기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "hold")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.right_hand.preset_id == "ok" {
                        Button(id: ap_hpr_ok_on, label: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "ok")
                    } else {
                        Button(id: ap_hpr_ok_off, label: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "OK 捏持", "zh-Hant" => "OK 捏持", "en" => "OK", "ja" => "OK", "ko" => "OK" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "ok")
                    }
                    if app.anime_pose.right_hand.preset_id == "thumbs_up" {
                        Button(id: ap_hpr_tu_on, label: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "thumbs_up")
                    } else {
                        Button(id: ap_hpr_tu_off, label: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "竖大拇指", "zh-Hant" => "豎大拇指", "en" => "Thumbs Up", "ja" => "いいね", "ko" => "엄지척" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "thumbs_up")
                    }
                }
                Row(gap: 4, align: center) {
                    if app.anime_pose.right_hand.preset_id == "flat" {
                        Button(id: ap_hpr_flat_on, label: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "flat")
                    } else {
                        Button(id: ap_hpr_flat_off, label: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "并拢手刀", "zh-Hant" => "併攏手刀", "en" => "Flat", "ja" => "手刀", "ko" => "모으기" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "flat")
                    }
                    if app.anime_pose.right_hand.preset_id == "cute_paw" {
                        Button(id: ap_hpr_paw_on, label: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, width: fill, variant: sharp_toggle_on) { Text(content: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "cute_paw")
                    } else {
                        Button(id: ap_hpr_paw_off, label: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, width: fill, variant: sharp_toggle_off) { Text(content: tr! { "zh-Hans" => "轻勾手势", "zh-Hant" => "輕勾手勢", "en" => "Soft Curl", "ja" => "軽カール", "ko" => "살짝 굽힘" }, font_size: 12, lines: 1) }
                            => app.host3d_anime_pose_set_hand_preset("right", "cute_paw")
                    }
                }
            }

            Divider

            Text(content: tr! { "zh-Hans" => "五指微调", "zh-Hant" => "五指微調", "en" => "Finger Controls", "ja" => "指の調整", "ko" => "손가락 조절" }, style: caption, emphasis: secondary)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "大拇指", "zh-Hant" => "大拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.thumb_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_thumb, label: tr! { "zh-Hans" => "大拇指", "zh-Hant" => "大拇指", "en" => "Thumb", "ja" => "親指", "ko" => "엄지" }, label_hidden: true, current: app.anime_pose.right_hand.thumb_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差し指", "ko" => "검지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.index_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_index, label: tr! { "zh-Hans" => "食指", "zh-Hant" => "食指", "en" => "Index", "ja" => "人差し指", "ko" => "검지" }, label_hidden: true, current: app.anime_pose.right_hand.index_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.middle_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_middle, label: tr! { "zh-Hans" => "中指", "zh-Hant" => "中指", "en" => "Middle", "ja" => "中指", "ko" => "중지" }, label_hidden: true, current: app.anime_pose.right_hand.middle_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.ring_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_ring, label: tr! { "zh-Hans" => "无名指", "zh-Hant" => "無名指", "en" => "Ring", "ja" => "薬指", "ko" => "약지" }, label_hidden: true, current: app.anime_pose.right_hand.ring_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.pinky_curl }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_pinky, label: tr! { "zh-Hans" => "小指", "zh-Hant" => "小指", "en" => "Pinky", "ja" => "小指", "ko" => "새끼" }, label_hidden: true, current: app.anime_pose.right_hand.pinky_curl, continuous: true, min: -0.25, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Spread", "ja" => "開き", "ko" => "벌림" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.spread }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_spread, label: tr! { "zh-Hans" => "五指张开", "zh-Hant" => "五指張開", "en" => "Spread", "ja" => "開き", "ko" => "벌림" }, label_hidden: true, current: app.anime_pose.right_hand.spread, continuous: true, min: -0.5, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)

            Row(align: center) {
                Text(content: tr! { "zh-Hans" => "拇指对掌", "zh-Hant" => "拇指對掌", "en" => "Thumb Oppose", "ja" => "親指内転", "ko" => "엄지 맞섬" }, style: caption)
                Spacer
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.anime_pose.right_hand.thumb_oppose }, style: code, emphasis: secondary)
            }
            Slider(id: ap_hr_opp, label: tr! { "zh-Hans" => "拇指对掌", "zh-Hant" => "拇指對掌", "en" => "Thumb Oppose", "ja" => "親指内転", "ko" => "엄지 맞섬" }, label_hidden: true, current: app.anime_pose.right_hand.thumb_oppose, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                => app.host3d_anime_pose_set_hand_fingers("right", app.anime_pose.right_hand.thumb_curl, app.anime_pose.right_hand.index_curl, app.anime_pose.right_hand.middle_curl, app.anime_pose.right_hand.ring_curl, app.anime_pose.right_hand.pinky_curl, app.anime_pose.right_hand.spread, app.anime_pose.right_hand.thumb_oppose)
        }
    }
}
