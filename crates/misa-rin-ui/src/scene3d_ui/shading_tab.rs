//! 3D Layer V2 Tab 3: Shading & Lens (7 Shaders, Camera/Manga Persp, Dual Lights, PBR).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

// ============================================================================
// Tab 3: Shading & Lens (7 Shaders + Camera/Manga Persp + Dual Lights + PBR)
// ============================================================================

#[component]
pub fn scene3d_tab_shading(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            if !draft.scrub_scene3d_fov_active {
                Watch(value: app.active_scene3d.fov_deg) => draft.scrub_scene3d_fov.set(app.active_scene3d.fov_deg)
            }
            if !draft.scrub_scene3d_dist_active {
                Watch(value: app.active_scene3d.distance) => draft.scrub_scene3d_dist.set(app.active_scene3d.distance)
            }

            // 1. 9 Shaders + Stylized params / Surface toggles
            Column(gap: 6) {
                Text(
                    content: tr! { "zh-Hans" => "着色器", "zh-Hant" => "著色器", "en" => "Shader", "ja" => "シェーダー", "ko" => "셰이더" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )

                Flow(gap: 4) {
                    if app.active_scene3d.shading_mode_name == "cel" {
                        Button(id: s3d_sh_cel_on, label: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("cel")
                    } else {
                        Button(id: s3d_sh_cel_off, label: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "赛璐璐", "zh-Hant" => "賽璐璐", "en" => "Cel", "ja" => "セル", "ko" => "셀" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("cel")
                    }
                    if app.active_scene3d.shading_mode_name == "gouraud" {
                        Button(id: s3d_sh_gou_on, label: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("gouraud")
                    } else {
                        Button(id: s3d_sh_gou_off, label: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "极速 Gouraud", "zh-Hant" => "極速 Gouraud", "en" => "Gouraud", "ja" => "Gouraud", "ko" => "Gouraud" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("gouraud")
                    }
                    if app.active_scene3d.shading_mode_name == "phong" {
                        Button(id: s3d_sh_pho_on, label: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("phong")
                    } else {
                        Button(id: s3d_sh_pho_off, label: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "柔和 Phong", "zh-Hant" => "柔和 Phong", "en" => "Phong", "ja" => "Phong", "ko" => "Phong" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("phong")
                    }
                    if app.active_scene3d.shading_mode_name == "realistic" {
                        Button(id: s3d_sh_pbr_on, label: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("realistic")
                    } else {
                        Button(id: s3d_sh_pbr_off, label: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "PBR 写实", "zh-Hant" => "PBR 寫實", "en" => "PBR", "ja" => "PBR", "ko" => "PBR" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("realistic")
                    }
                    if app.active_scene3d.shading_mode_name == "sketch" {
                        Button(id: s3d_sh_sk_on, label: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sketch")
                    } else {
                        Button(id: s3d_sh_sk_off, label: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "素描", "zh-Hant" => "素描", "en" => "Sketch", "ja" => "スケッチ", "ko" => "스케치" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sketch")
                    }
                    if app.active_scene3d.shading_mode_name == "sculpt" {
                        Button(id: s3d_sh_sc_on, label: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sculpt")
                    } else {
                        Button(id: s3d_sh_sc_off, label: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "灰模", "zh-Hant" => "灰模", "en" => "Sculpt", "ja" => "粘土", "ko" => "조각" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("sculpt")
                    }
                    if app.active_scene3d.shading_mode_name == "shaded" {
                        Button(id: s3d_sh_sd_on, label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("shaded")
                    } else {
                        Button(id: s3d_sh_sd_off, label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "스무스" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("shaded")
                    }
                    if app.active_scene3d.shading_mode_name == "notan" {
                        Button(id: s3d_sh_notan_on, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("notan")
                    } else {
                        Button(id: s3d_sh_notan_off, label: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "二分", "zh-Hant" => "二分", "en" => "Notan", "ja" => "二階調", "ko" => "이분명암" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("notan")
                    }
                    if app.active_scene3d.shading_mode_name == "lineart" {
                        Button(id: s3d_sh_line_on, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("lineart")
                    } else {
                        Button(id: s3d_sh_line_off, label: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "线稿", "zh-Hant" => "線稿", "en" => "Line Art", "ja" => "線画", "ko" => "선화" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_shading_mode_name("lineart")
                    }
                }

                if app.active_scene3d.shading_mode_name == "notan" {
                    Column(gap: 2) {
                        Text(content: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" }, style: caption)
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "暗少", "zh-Hant" => "暗少", "en" => "Less", "ja" => "影少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: s3d_notan_th,
                                label: tr! { "zh-Hans" => "明暗阈值", "zh-Hant" => "明暗門檻", "en" => "Shadow Threshold", "ja" => "明暗の境界", "ko" => "음영 임계값" },
                                label_hidden: true,
                                current: app.active_scene3d.notan_threshold,
                                continuous: true,
                                min: 0.05,
                                max: 0.95,
                                step: 0.01,
                            ) => app.scene3d_set_stylized_params(
                                app.active_scene3d.notan_threshold,
                                app.active_scene3d.line_width,
                                app.active_scene3d.line_threshold_deg,
                                app.active_scene3d.line_shade,
                                app.active_scene3d.toon_steps,
                                true,
                            )
                            Text(content: tr! { "zh-Hans" => "暗多", "zh-Hant" => "暗多", "en" => "More", "ja" => "影多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                        }
                    }
                }

                if app.active_scene3d.shading_mode_name == "lineart" {
                    Column(gap: 2) {
                        Text(content: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" }, style: caption)
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "细", "zh-Hant" => "細", "en" => "Thin", "ja" => "細", "ko" => "세" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: s3d_line_w,
                                label: tr! { "zh-Hans" => "线宽", "zh-Hant" => "線寬", "en" => "Line Width", "ja" => "線幅", "ko" => "선 굵기" },
                                label_hidden: true,
                                current: app.active_scene3d.line_width,
                                continuous: true,
                                min: 0.5,
                                max: 4.0,
                                step: 0.1,
                            ) => app.scene3d_set_stylized_params(
                                app.active_scene3d.notan_threshold,
                                app.active_scene3d.line_width,
                                app.active_scene3d.line_threshold_deg,
                                app.active_scene3d.line_shade,
                                app.active_scene3d.toon_steps,
                                true,
                            )
                            Text(content: tr! { "zh-Hans" => "粗", "zh-Hant" => "粗", "en" => "Bold", "ja" => "太", "ko" => "태" }, style: caption2, emphasis: secondary)
                        }
                    }

                    Column(gap: 2) {
                        Text(content: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" }, style: caption)
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "线多", "zh-Hant" => "線多", "en" => "More", "ja" => "多", "ko" => "많음" }, style: caption2, emphasis: secondary)
                            Slider(
                                id: s3d_line_ang,
                                label: tr! { "zh-Hans" => "线稿阈值", "zh-Hant" => "線稿門檻", "en" => "Line Threshold", "ja" => "線のしきい値", "ko" => "선 임계값" },
                                label_hidden: true,
                                current: app.active_scene3d.line_threshold_deg,
                                continuous: true,
                                min: 2.0,
                                max: 45.0,
                                step: 1.0,
                            ) => app.scene3d_set_stylized_params(
                                app.active_scene3d.notan_threshold,
                                app.active_scene3d.line_width,
                                app.active_scene3d.line_threshold_deg,
                                app.active_scene3d.line_shade,
                                app.active_scene3d.toon_steps,
                                true,
                            )
                            Text(content: tr! { "zh-Hans" => "线少", "zh-Hant" => "線少", "en" => "Fewer", "ja" => "少", "ko" => "적음" }, style: caption2, emphasis: secondary)
                        }
                    }

                    Row(gap: 6, align: center) {
                        Switch(
                            id: s3d_line_shade,
                            label: tr! { "zh-Hans" => "叠加明暗", "zh-Hant" => "疊加明暗", "en" => "Shade Under Lines", "ja" => "影を重ねる", "ko" => "음영 중첩" },
                            checked: app.active_scene3d.line_shade,
                            style: checkbox,
                        ) => app.scene3d_set_stylized_params(
                            app.active_scene3d.notan_threshold,
                            app.active_scene3d.line_width,
                            app.active_scene3d.line_threshold_deg,
                            app.active_scene3d.line_shade,
                            app.active_scene3d.toon_steps,
                            true,
                        )

                        Spacer

                        if app.active_scene3d.line_shade {
                            Stack(variant: pref_seg_frame) {
                                Row(gap: 0, align: center) {
                                    if app.active_scene3d.toon_steps <= 2 {
                                        Button(id: s3d_ls_2_on, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                2,
                                                true,
                                            )
                                    } else {
                                        Button(id: s3d_ls_2_off, label: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "2 阶", "zh-Hant" => "2 階", "en" => "2 Tones", "ja" => "2階調", "ko" => "2단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                2,
                                                true,
                                            )
                                    }
                                    Stack(variant: pref_rule_line, width: 1, height: 24) {}
                                    if app.active_scene3d.toon_steps >= 3 {
                                        Button(id: s3d_ls_3_on, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_active) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                3,
                                                true,
                                            )
                                    } else {
                                        Button(id: s3d_ls_3_off, label: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, height: 24, variant: pref_seg_idle) { Text(content: tr! { "zh-Hans" => "3 阶", "zh-Hant" => "3 階", "en" => "3 Tones", "ja" => "3階調", "ko" => "3단계" }, font_size: 11, lines: 1) }
                                            => app.scene3d_set_stylized_params(
                                                app.active_scene3d.notan_threshold,
                                                app.active_scene3d.line_width,
                                                app.active_scene3d.line_threshold_deg,
                                                app.active_scene3d.line_shade,
                                                3,
                                                true,
                                            )
                                    }
                                }
                            }
                        }
                    }
                }

                if app.active_scene3d.shading_mode_name != "notan" && app.active_scene3d.shading_mode_name != "lineart" {
                    Flow(gap: 8) {
                        Switch(
                            id: s3d_base_tex_sw,
                            label: tr! { "zh-Hans" => "底模贴图", "zh-Hant" => "底模貼圖", "en" => "Base Texture", "ja" => "ベース質感", "ko" => "기본 텍스처" },
                            checked: app.active_scene3d.show_base_texture,
                            style: checkbox,
                        ) => app.scene3d_set_base_texture(app.active_scene3d.show_base_texture)

                        Switch(
                            id: s3d_shading_sw,
                            label: tr! { "zh-Hans" => "阴影着色", "zh-Hant" => "陰影著色", "en" => "Shading", "ja" => "陰影", "ko" => "음영" },
                            checked: app.active_scene3d.show_shading,
                            style: checkbox,
                        ) => app.scene3d_set_shading(app.active_scene3d.show_shading)

                        Switch(
                            id: s3d_outline_sw,
                            label: tr! { "zh-Hans" => "轮廓线", "zh-Hant" => "輪廓線", "en" => "Outline", "ja" => "輪郭線", "ko" => "외곽선" },
                            checked: app.active_scene3d.show_outline,
                            style: checkbox,
                        ) => app.scene3d_set_outline(app.active_scene3d.show_outline, app.active_scene3d.outline_width)
                    }

                    if app.active_scene3d.show_outline {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "轮廓粗细", "zh-Hant" => "輪廓粗細", "en" => "Outline Width", "ja" => "輪郭幅", "ko" => "외곽선 굵기" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.outline_width }, style: code, lines: 1)
                        }
                        Slider(
                            id: s3d_outline_w_sl,
                            label: tr! { "zh-Hans" => "轮廓粗细", "zh-Hant" => "輪廓粗細", "en" => "Outline Width", "ja" => "輪郭幅", "ko" => "외곽선 굵기" },
                            label_hidden: true,
                            current: app.active_scene3d.outline_width,
                            continuous: true,
                            min: 0.2,
                            max: 5.0,
                            step: 0.1,
                        ) => app.scene3d_set_outline(app.active_scene3d.show_outline, app.active_scene3d.outline_width)
                    }
                }

                if app.active_scene3d.has_view_morphs {
                    Row(gap: 6, align: center) {
                        Switch(
                            id: s3d_view_morph_sw,
                            label: tr! { "zh-Hans" => "视角形变", "zh-Hant" => "視角形變", "en" => "View Morph", "ja" => "視点モーフ", "ko" => "시점 모프" },
                            checked: app.active_scene3d.view_morph_enabled,
                            style: checkbox,
                        ) => app.scene3d_set_view_morph(app.active_scene3d.view_morph_enabled, app.active_scene3d.view_morph_strength)
                        Spacer
                        if app.active_scene3d.view_morph_enabled {
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.view_morph_strength }, style: code, emphasis: secondary, lines: 1)
                        }
                    }
                    if app.active_scene3d.view_morph_enabled {
                        Slider(
                            id: s3d_view_morph_sl,
                            label: tr! { "zh-Hans" => "视角形变强度", "zh-Hant" => "視角形變強度", "en" => "View Morph", "ja" => "視点モーフ強度", "ko" => "시점 모프 강도" },
                            label_hidden: true,
                            current: app.active_scene3d.view_morph_strength,
                            continuous: true,
                            min: 0.0,
                            max: 1.5,
                            step: 0.05,
                        ) => app.scene3d_set_view_morph(app.active_scene3d.view_morph_enabled, app.active_scene3d.view_morph_strength)
                    }
                }
            }

            Divider

            // 2. Lens & Camera Presets + Manga Perspective
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "镜头与透视", "zh-Hant" => "鏡頭與透視", "en" => "Camera & Lens", "ja" => "カメラ・パース", "ko" => "카메라" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: s3d_cam_reset_btn,
                        label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" }, font_size: 11, lines: 1)
                    } => app.scene3d_apply_camera_preset("reset")
                }

                Flow(gap: 3) {
                    ForEach(items: app.active_scene3d.camera_presets, key: id) |preset| {
                        Button(
                            id: s3d_cam_preset_btn,
                            label: preset.label,
                            height: 24,
                            variant: sharp_micro,
                        ) {
                            Text(content: preset.label, font_size: 11, lines: 1)
                        } => app.scene3d_apply_camera_preset(preset.id)
                    }
                }

                // FOV
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "焦距 FOV", "zh-Hant" => "焦距 FOV", "en" => "FOV", "ja" => "画角", "ko" => "화각" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.fov_deg }, style: code, lines: 1)
                }
                Stack(width: 308, height: 22) {
                    if draft.scrub_scene3d_fov_active {
                        Stack(variant: scrub_box_active, width: 308, height: 22) {}
                    } else {
                        Stack(variant: scrub_box, width: 308, height: 22) {}
                    }
                    Swipe(
                        id: s3d_fov_swipe,
                        label: tr! { "zh-Hans" => "焦距 FOV", "zh-Hant" => "焦距 FOV", "en" => "FOV", "ja" => "画角 FOV", "ko" => "화각 FOV" },
                        value: draft.scrub_scene3d_fov,
                        min: 15.0,
                        max: 85.0,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_scene3d_fov_active,
                    ) {
                        OnCommit => app.scene3d_commit_camera(
                            app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                            draft.scrub_scene3d_fov, app.active_scene3d.distance, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                        )
                        Row(gap: 6, padding_x: 8, height: 22, align: center) {
                            Progress(value: draft.scrub_scene3d_fov, total: 85.0, style: bar)
                        }
                    } => app.scene3d_preview_camera(
                        app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                        draft.scrub_scene3d_fov, app.active_scene3d.distance, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                    )
                }

                // Distance
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.distance }, style: code, lines: 1)
                }
                Stack(width: 308, height: 22) {
                    if draft.scrub_scene3d_dist_active {
                        Stack(variant: scrub_box_active, width: 308, height: 22) {}
                    } else {
                        Stack(variant: scrub_box, width: 308, height: 22) {}
                    }
                    Swipe(
                        id: s3d_dist_swipe,
                        label: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" },
                        value: draft.scrub_scene3d_dist,
                        min: 0.5,
                        max: 12.0,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_scene3d_dist_active,
                    ) {
                        OnCommit => app.scene3d_commit_camera(
                            app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                            app.active_scene3d.fov_deg, draft.scrub_scene3d_dist, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                        )
                        Row(gap: 6, padding_x: 8, height: 22, align: center) {
                            Progress(value: draft.scrub_scene3d_dist, total: 12.0, style: bar)
                        }
                    } => app.scene3d_preview_camera(
                        app.active_scene3d.yaw_deg, app.active_scene3d.pitch_deg, app.active_scene3d.roll_deg,
                        app.active_scene3d.fov_deg, draft.scrub_scene3d_dist, app.active_scene3d.pan_x, app.active_scene3d.pan_y,
                    )
                }

                // Manga Perspective
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "漫画透视", "zh-Hant" => "漫畫透視", "en" => "Manga Persp", "ja" => "漫画パース", "ko" => "만화 투시" }, style: caption, emphasis: secondary, lines: 1)
                    Spacer
                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.manga_perspective }, style: code, lines: 1)
                }
                Slider(
                    id: s3d_manga_persp_sl,
                    label: tr! { "zh-Hans" => "漫画透视", "zh-Hant" => "漫畫透視", "en" => "Manga Perspective", "ja" => "漫画パース", "ko" => "만화 투시" },
                    label_hidden: true,
                    current: app.active_scene3d.manga_perspective,
                    continuous: true,
                    min: 0.0,
                    max: 1.0,
                    step: 0.02,
                ) => app.scene3d_set_manga_perspective(app.active_scene3d.manga_perspective, true)
            }

            Divider

            // 3. Dual Directional Lights & Self-Shadows
            scene3d_lighting_section(app: app)

            Divider

            // 4. PBR Material Panel (auto-visible in PBR Realistic mode, or toggleable)
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "PBR 材质", "zh-Hant" => "PBR 材質", "en" => "PBR Material", "ja" => "PBRマテリアル", "ko" => "PBR 재질" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    if app.active_scene3d.shading_mode_name != "realistic" {
                        if draft.scene3d_pbr_open {
                            Button(id: s3d_pbr_hide, label: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "收起", "zh-Hant" => "收起", "en" => "Hide", "ja" => "閉じる", "ko" => "접기" }, font_size: 11, lines: 1) }
                                => draft.scene3d_pbr_open.set(false)
                        } else {
                            Button(id: s3d_pbr_show, label: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Show", "ja" => "開く", "ko" => "펼치기" }, font_size: 11, lines: 1) }
                                => draft.scene3d_pbr_open.set(true)
                        }
                    }
                }

                if app.active_scene3d.shading_mode_name == "realistic" || draft.scene3d_pbr_open {
                    Column(gap: 4) {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_opacity }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_op, label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, label_hidden: true, current: app.active_scene3d.mat_opacity, continuous: true, min: 0.05, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "粗糙度", "zh-Hant" => "粗糙度", "en" => "Roughness", "ja" => "粗さ", "ko" => "거칠기" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_roughness }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_rough, label: tr! { "zh-Hans" => "粗糙度", "zh-Hant" => "粗糙度", "en" => "Roughness", "ja" => "粗さ", "ko" => "거칠기" }, label_hidden: true, current: app.active_scene3d.mat_roughness, continuous: true, min: 0.04, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "金属度", "zh-Hant" => "金屬度", "en" => "Metallic", "ja" => "金属度", "ko" => "금속성" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_metallic }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_metal, label: tr! { "zh-Hans" => "金属度", "zh-Hant" => "金屬度", "en" => "Metallic", "ja" => "金属度", "ko" => "금속성" }, label_hidden: true, current: app.active_scene3d.mat_metallic, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "自发光", "zh-Hant" => "自發光", "en" => "Glow", "ja" => "発光", "ko" => "자체 발광" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_glow_strength }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_glow, label: tr! { "zh-Hans" => "自发光", "zh-Hant" => "自發光", "en" => "Glow", "ja" => "発光", "ko" => "자체 발광" }, label_hidden: true, current: app.active_scene3d.mat_glow_strength, continuous: true, min: 0.0, max: 2.0, step: 0.04)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "AO 强度", "zh-Hant" => "AO 強度", "en" => "AO", "ja" => "AO強度", "ko" => "AO 강도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_ao_strength }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_ao, label: tr! { "zh-Hans" => "AO 强度", "zh-Hant" => "AO 強度", "en" => "AO", "ja" => "AO強度", "ko" => "AO 강도" }, label_hidden: true, current: app.active_scene3d.mat_ao_strength, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)

                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "法线强度", "zh-Hant" => "法線強度", "en" => "Normal", "ja" => "法線強度", "ko" => "노멀 강도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mat_normal_strength }, style: code, lines: 1)
                        }
                        Slider(id: s3d_mat_nrm, label: tr! { "zh-Hans" => "法线强度", "zh-Hant" => "法線強度", "en" => "Normal", "ja" => "法線強度", "ko" => "노멀 강도" }, label_hidden: true, current: app.active_scene3d.mat_normal_strength, continuous: true, min: 0.0, max: 2.0, step: 0.04)
                            => app.scene3d_set_material(app.active_scene3d.mat_base_color, app.active_scene3d.mat_opacity, app.active_scene3d.mat_roughness, app.active_scene3d.mat_metallic, app.active_scene3d.mat_glow_color, app.active_scene3d.mat_glow_strength, app.active_scene3d.mat_ao_strength, app.active_scene3d.mat_normal_strength, true)
                    }
                }
            }
        }
    }
}

/// Dual directional lights + lighting presets + self-shadows section inside Shading tab.
#[component]
pub fn scene3d_lighting_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Text(
                content: tr! { "zh-Hans" => "双光源与自阴影", "zh-Hant" => "雙光源與自陰影", "en" => "Lighting & Shadows", "ja" => "ライト・影", "ko" => "조명 및 그림자" },
                style: caption,
                bold: true,
                lines: 1,
            )

            // 6 Lighting presets
            Flow(gap: 3) {
                if app.active_scene3d.light_preset == 0 {
                    Button(id: s3d_lp_0_on, label: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(0)
                } else {
                    Button(id: s3d_lp_0_off, label: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "日光", "zh-Hant" => "日光", "en" => "Sun", "ja" => "太陽光", "ko" => "태양광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(0)
                }
                if app.active_scene3d.light_preset == 1 {
                    Button(id: s3d_lp_1_on, label: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(1)
                } else {
                    Button(id: s3d_lp_1_off, label: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "棚拍", "zh-Hant" => "棚拍", "en" => "Studio", "ja" => "スタジオ", "ko" => "스튜디오" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(1)
                }
                if app.active_scene3d.light_preset == 2 {
                    Button(id: s3d_lp_2_on, label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(2)
                } else {
                    Button(id: s3d_lp_2_off, label: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "逆光", "zh-Hant" => "逆光", "en" => "Rim", "ja" => "逆光", "ko" => "역광" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(2)
                }
                if app.active_scene3d.light_preset == 3 {
                    Button(id: s3d_lp_3_on, label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(3)
                } else {
                    Button(id: s3d_lp_3_off, label: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "顶光", "zh-Hant" => "頂光", "en" => "Top", "ja" => "トップ", "ko" => "탑" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(3)
                }
                if app.active_scene3d.light_preset == 4 {
                    Button(id: s3d_lp_4_on, label: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(4)
                } else {
                    Button(id: s3d_lp_4_off, label: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "月光", "zh-Hant" => "月光", "en" => "Moon", "ja" => "月光", "ko" => "달빛" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(4)
                }
                if app.active_scene3d.light_preset == 5 {
                    Button(id: s3d_lp_5_on, label: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(5)
                } else {
                    Button(id: s3d_lp_5_off, label: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "霓虹", "zh-Hant" => "霓虹", "en" => "Neon", "ja" => "ネオン", "ko" => "네온" }, font_size: 11, lines: 1) } => app.scene3d_set_light_preset(5)
                }
            }

            // Key light
            Row(gap: 6, align: center) {
                Switch(
                    id: s3d_key_en_sw,
                    label: tr! { "zh-Hans" => "主光", "zh-Hant" => "主光", "en" => "Key Light", "ja" => "メイン光", "ko" => "주 조명" },
                    checked: app.active_scene3d.key_light_enabled,
                    style: checkbox,
                ) => app.scene3d_set_key_light(app.active_scene3d.key_light_enabled, app.active_scene3d.key_light_color, app.active_scene3d.key_light_intensity, true)
                Spacer
                if app.active_scene3d.key_light_enabled {
                    Row(gap: 3, align: center) {
                        Button(id: s3d_key_c_warm, label: tr! { "zh-Hans" => "暖", "zh-Hant" => "暖", "en" => "W", "ja" => "暖", "ko" => "난" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "暖", "zh-Hant" => "暖", "en" => "W", "ja" => "暖", "ko" => "난" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#FFF2DF", app.active_scene3d.key_light_intensity, true)
                        Button(id: s3d_key_c_white, label: tr! { "zh-Hans" => "白", "zh-Hant" => "白", "en" => "N", "ja" => "白", "ko" => "백" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "白", "zh-Hant" => "白", "en" => "N", "ja" => "白", "ko" => "백" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#FFFFFF", app.active_scene3d.key_light_intensity, true)
                        Button(id: s3d_key_c_cool, label: tr! { "zh-Hans" => "冷", "zh-Hant" => "冷", "en" => "C", "ja" => "冷", "ko" => "한" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "冷", "zh-Hant" => "冷", "en" => "C", "ja" => "冷", "ko" => "한" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#D6E8FF", app.active_scene3d.key_light_intensity, true)
                        Button(id: s3d_key_c_sunset, label: tr! { "zh-Hans" => "夕", "zh-Hant" => "夕", "en" => "S", "ja" => "夕", "ko" => "석" }, height: 22, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "夕", "zh-Hant" => "夕", "en" => "S", "ja" => "夕", "ko" => "석" }, font_size: 11, lines: 1) }
                            => app.scene3d_set_key_light(true, "#FFB47A", app.active_scene3d.key_light_intensity, true)
                    }
                }
            }
            if app.active_scene3d.key_light_enabled {
                Column(gap: 3) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "方位", "zh-Hant" => "方位", "en" => "Azimuth", "ja" => "方位", "ko" => "방위각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.light_azimuth_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_key_az, label: tr! { "zh-Hans" => "主光方位", "zh-Hant" => "主光方位", "en" => "Key Azimuth", "ja" => "メイン光方位", "ko" => "주 조명 방위" }, label_hidden: true, current: app.active_scene3d.light_azimuth_deg, continuous: true, min: -180.0, max: 180.0, step: 2.0)
                        => app.scene3d_set_light_angles(app.active_scene3d.light_azimuth_deg, app.active_scene3d.light_elevation_deg)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "仰角", "zh-Hant" => "仰角", "en" => "Elevation", "ja" => "仰角", "ko" => "고도각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.light_elevation_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_key_el, label: tr! { "zh-Hans" => "主光仰角", "zh-Hant" => "主光仰角", "en" => "Key Elevation", "ja" => "メイン光仰角", "ko" => "주 조명 고도" }, label_hidden: true, current: app.active_scene3d.light_elevation_deg, continuous: true, min: -85.0, max: 85.0, step: 2.0)
                        => app.scene3d_set_light_angles(app.active_scene3d.light_azimuth_deg, app.active_scene3d.light_elevation_deg)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Intensity", "ja" => "強度", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.key_light_intensity }, style: code, lines: 1)
                    }
                    Slider(id: s3d_key_int, label: tr! { "zh-Hans" => "主光强度", "zh-Hant" => "主光強度", "en" => "Key Intensity", "ja" => "メイン光強度", "ko" => "주 조명 강도" }, label_hidden: true, current: app.active_scene3d.key_light_intensity, continuous: true, min: 0.0, max: 3.0, step: 0.05)
                        => app.scene3d_set_key_light(true, app.active_scene3d.key_light_color, app.active_scene3d.key_light_intensity, true)
                }
            }

            // Fill light
            Switch(
                id: s3d_fill_en_sw,
                label: tr! { "zh-Hans" => "副光", "zh-Hant" => "副光", "en" => "Fill Light", "ja" => "補助光", "ko" => "보조 조명" },
                checked: app.active_scene3d.fill_light_enabled,
                style: checkbox,
            ) => app.scene3d_set_fill_light(
                app.active_scene3d.fill_light_enabled,
                app.active_scene3d.fill_light_azimuth_deg,
                app.active_scene3d.fill_light_elevation_deg,
                app.active_scene3d.fill_light_color,
                app.active_scene3d.fill_light_intensity,
                true,
            )
            if app.active_scene3d.fill_light_enabled {
                Column(gap: 3) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "方位", "zh-Hant" => "方位", "en" => "Azimuth", "ja" => "方位", "ko" => "방위각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.fill_light_azimuth_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_fill_az, label: tr! { "zh-Hans" => "副光方位", "zh-Hant" => "副光方位", "en" => "Fill Azimuth", "ja" => "補助光方位", "ko" => "보조 조명 방위" }, label_hidden: true, current: app.active_scene3d.fill_light_azimuth_deg, continuous: true, min: -180.0, max: 180.0, step: 2.0)
                        => app.scene3d_set_fill_light(true, app.active_scene3d.fill_light_azimuth_deg, app.active_scene3d.fill_light_elevation_deg, app.active_scene3d.fill_light_color, app.active_scene3d.fill_light_intensity, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "仰角", "zh-Hant" => "仰角", "en" => "Elevation", "ja" => "仰角", "ko" => "고도각" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.fill_light_elevation_deg }, style: code, lines: 1)
                    }
                    Slider(id: s3d_fill_el, label: tr! { "zh-Hans" => "副光仰角", "zh-Hant" => "副光仰角", "en" => "Fill Elevation", "ja" => "補助光仰角", "ko" => "보조 조명 고도" }, label_hidden: true, current: app.active_scene3d.fill_light_elevation_deg, continuous: true, min: -85.0, max: 85.0, step: 2.0)
                        => app.scene3d_set_fill_light(true, app.active_scene3d.fill_light_azimuth_deg, app.active_scene3d.fill_light_elevation_deg, app.active_scene3d.fill_light_color, app.active_scene3d.fill_light_intensity, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Intensity", "ja" => "強度", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.fill_light_intensity }, style: code, lines: 1)
                    }
                    Slider(id: s3d_fill_int, label: tr! { "zh-Hans" => "副光强度", "zh-Hant" => "副光強度", "en" => "Fill Intensity", "ja" => "補助光強度", "ko" => "보조 조명 강도" }, label_hidden: true, current: app.active_scene3d.fill_light_intensity, continuous: true, min: 0.0, max: 3.0, step: 0.05)
                        => app.scene3d_set_fill_light(true, app.active_scene3d.fill_light_azimuth_deg, app.active_scene3d.fill_light_elevation_deg, app.active_scene3d.fill_light_color, app.active_scene3d.fill_light_intensity, true)
                }
            }

            // Self-shadows
            Switch(
                id: s3d_shadow_sw,
                label: tr! { "zh-Hans" => "自阴影", "zh-Hant" => "自陰影", "en" => "Self-Shadows", "ja" => "セルフシャドウ", "ko" => "자체 그림자" },
                checked: app.active_scene3d.cast_shadows,
                style: checkbox,
            ) => app.scene3d_set_shadows(app.active_scene3d.cast_shadows, app.active_scene3d.shadow_softness, app.active_scene3d.shadow_strength, true)
            if app.active_scene3d.cast_shadows {
                Column(gap: 3) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "ぼかし", "ko" => "부드러움" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.shadow_softness }, style: code, lines: 1)
                    }
                    Slider(id: s3d_sh_soft, label: tr! { "zh-Hans" => "阴影柔边", "zh-Hant" => "陰影柔邊", "en" => "Shadow Softness", "ja" => "影のぼかし", "ko" => "그림자 부드러움" }, label_hidden: true, current: app.active_scene3d.shadow_softness, continuous: true, min: 0.0, max: 3.0, step: 0.05)
                        => app.scene3d_set_shadows(true, app.active_scene3d.shadow_softness, app.active_scene3d.shadow_strength, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "濃さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.shadow_strength }, style: code, lines: 1)
                    }
                    Slider(id: s3d_sh_str, label: tr! { "zh-Hans" => "阴影强度", "zh-Hant" => "陰影強度", "en" => "Shadow Strength", "ja" => "影の濃さ", "ko" => "그림자 강도" }, label_hidden: true, current: app.active_scene3d.shadow_strength, continuous: true, min: 0.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_shadows(true, app.active_scene3d.shadow_softness, app.active_scene3d.shadow_strength, true)
                }
            }
        }
    }
}
