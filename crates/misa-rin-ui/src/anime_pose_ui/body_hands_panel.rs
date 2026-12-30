//! 二次元人偶工作台体型与双手姿态控制面板。

use crate::state::{AnimePoseHandTarget, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin;

#[component]
pub fn anime_pose_body_panel(app: misarin::Client) -> impl View {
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
pub fn anime_pose_hands_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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
pub fn anime_pose_hand_controls_both(app: misarin::Client) -> impl View {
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
pub fn anime_pose_hand_controls_left(app: misarin::Client) -> impl View {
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
pub fn anime_pose_hand_controls_right(app: misarin::Client) -> impl View {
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
