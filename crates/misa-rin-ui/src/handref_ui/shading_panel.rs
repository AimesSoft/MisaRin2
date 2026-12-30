//! HandRef 着色、背景、打光与镜头面板。

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, HandRefHandStyle, HandRefShadingMode, HandRefSubject};

// =============================================================================
// 3. 着色、背景、打光与镜头面板（对齐 Panel.ts:450-553）
// =============================================================================

#[component]
pub fn handref_shading_lighting_panel(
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
