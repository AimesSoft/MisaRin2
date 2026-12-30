//! HandRef 手部姿态面板与单自由度滑块行。

use crate::state::{HandRefFingerFilter, HandRefFingerJointFilter, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, HandRefHandSide, HandRefHandStyle, HandRefHandsMode};

// =============================================================================
// 1. 手部姿态面板（对齐 Panel.ts:81-115, 272-391）
// =============================================================================

#[component]
pub fn handref_hands_pose_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
pub fn handref_dof_slider_row(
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
