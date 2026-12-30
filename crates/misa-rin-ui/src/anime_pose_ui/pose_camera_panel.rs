//! 二次元人偶工作台姿势、骨骼轴滑块与镜头面板。

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, AnimePoseRenderMode};

#[component]
pub fn anime_pose_pose_camera_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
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
pub fn anime_pose_bone_axis_slider(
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
