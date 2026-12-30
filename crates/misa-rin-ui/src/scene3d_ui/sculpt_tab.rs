//! 3D Layer V2 Tab 1: Sculpt & Mix (9-Style Face Mixer, 7-Part Facial Features, Templates).

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

// ============================================================================
// Tab 1: Sculpt & Mix (9-Style Face Mixer + 7-Part Facial Features + Templates)
// ============================================================================

#[component]
pub fn scene3d_tab_sculpt(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            // 1. Face Mixer 3x3 grid
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "面型混合", "zh-Hant" => "面型混合", "en" => "Face Mixer", "ja" => "顔ブレンド", "ko" => "얼굴 믹서" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Switch(
                        id: s3d_mix_limit_sw,
                        label: tr! { "zh-Hans" => "限制混合", "zh-Hant" => "限制混合", "en" => "Limit", "ja" => "制限", "ko" => "제한" },
                        checked: app.active_scene3d.limit_face_mixer,
                        style: checkbox,
                    ) => app.scene3d_set_face_mixer(
                        app.active_scene3d.mix_realistic,
                        app.active_scene3d.mix_manga_soft,
                        app.active_scene3d.mix_manga_hard,
                        app.active_scene3d.mix_anime_soft,
                        app.active_scene3d.mix_anime_hard,
                        app.active_scene3d.mix_toon_soft,
                        app.active_scene3d.mix_tough,
                        app.active_scene3d.mix_chibi,
                        app.active_scene3d.limit_face_mixer,
                        true,
                    )
                    Button(
                        id: s3d_mix_reset,
                        label: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "重置", "zh-Hant" => "重設", "en" => "Reset", "ja" => "初期化", "ko" => "초기화" }, font_size: 11, lines: 1)
                    } => app.scene3d_reset_face_mixer()
                }

                // 3x3 Responsive Flow Grid (Basic, Realistic, Manga Soft, Manga Hard, Anime Soft, Anime Hard, Toon, Tough, Chibi)
                Flow(gap: 4) {
                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Button(
                                id: s3d_mix_basic_btn,
                                label: tr! { "zh-Hans" => "基础", "zh-Hant" => "基礎", "en" => "Basic", "ja" => "基本", "ko" => "기본" },
                                width: fill,
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(content: tr! { "zh-Hans" => "基础", "zh-Hant" => "基礎", "en" => "Basic", "ja" => "基本", "ko" => "기본" }, font_size: 11, lines: 1)
                            } => app.scene3d_apply_style_preset("basic")
                            Row(gap: 0, align: center) {
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "基准", "zh-Hant" => "基準", "en" => "Base", "ja" => "基準", "ko" => "기준" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_real_btn,
                                    label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Real", "ja" => "リアル", "ko" => "실사" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Real", "ja" => "リアル", "ko" => "실사" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("realistic")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_realistic },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_real_sl_lim,
                                    label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Realistic", "ja" => "リアル", "ko" => "실사" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_realistic,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_real_sl_free,
                                    label: tr! { "zh-Hans" => "写实", "zh-Hant" => "寫實", "en" => "Realistic", "ja" => "リアル", "ko" => "실사" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_realistic,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_ms_btn,
                                    label: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga S", "ja" => "柔漫画", "ko" => "만화(유)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga S", "ja" => "柔漫画", "ko" => "만화(유)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("manga_soft")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_manga_soft },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_ms_sl_lim,
                                    label: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga Soft", "ja" => "柔漫画", "ko" => "만화(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_ms_sl_free,
                                    label: tr! { "zh-Hans" => "柔漫", "zh-Hant" => "柔漫", "en" => "Manga Soft", "ja" => "柔漫画", "ko" => "만화(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_mh_btn,
                                    label: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga H", "ja" => "硬漫画", "ko" => "만화(강)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga H", "ja" => "硬漫画", "ko" => "만화(강)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("manga_hard")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_manga_hard },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_mh_sl_lim,
                                    label: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga Hard", "ja" => "硬漫画", "ko" => "만화(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_mh_sl_free,
                                    label: tr! { "zh-Hans" => "硬漫", "zh-Hant" => "硬漫", "en" => "Manga Hard", "ja" => "硬漫画", "ko" => "만화(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_manga_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_as_btn,
                                    label: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime S", "ja" => "柔アニメ", "ko" => "애니(유)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime S", "ja" => "柔アニメ", "ko" => "애니(유)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("anime_soft")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_anime_soft },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_as_sl_lim,
                                    label: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime Soft", "ja" => "柔アニメ", "ko" => "애니(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_as_sl_free,
                                    label: tr! { "zh-Hans" => "柔动", "zh-Hant" => "柔動", "en" => "Anime Soft", "ja" => "柔アニメ", "ko" => "애니(유)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_ah_btn,
                                    label: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime H", "ja" => "硬アニメ", "ko" => "애니(강)" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime H", "ja" => "硬アニメ", "ko" => "애니(강)" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("anime_hard")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_anime_hard },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_ah_sl_lim,
                                    label: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime Hard", "ja" => "硬アニメ", "ko" => "애니(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_ah_sl_free,
                                    label: tr! { "zh-Hans" => "硬动", "zh-Hant" => "硬動", "en" => "Anime Hard", "ja" => "硬アニメ", "ko" => "애니(강)" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_anime_hard,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_ts_btn,
                                    label: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("toon_soft")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_toon_soft },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_ts_sl_lim,
                                    label: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_toon_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_ts_sl_free,
                                    label: tr! { "zh-Hans" => "卡通", "zh-Hant" => "卡通", "en" => "Toon", "ja" => "トゥーン", "ko" => "카툰" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_toon_soft,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_tg_btn,
                                    label: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("tough")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_tough },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_tg_sl_lim,
                                    label: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_tough,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_tg_sl_free,
                                    label: tr! { "zh-Hans" => "硬派", "zh-Hant" => "硬派", "en" => "Tough", "ja" => "劇画", "ko" => "터프" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_tough,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }

                    Stack(variant: scrub_box, width: 100) {
                        Column(gap: 2, padding: 4) {
                            Row(gap: 2, align: center) {
                                Button(
                                    id: s3d_mix_cb_btn,
                                    label: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" },
                                    height: 22,
                                    variant: bare_tab_active,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" }, font_size: 11, lines: 1)
                                } => app.scene3d_apply_style_preset("chibi")
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.mix_chibi },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                            if app.active_scene3d.limit_face_mixer {
                                Slider(
                                    id: s3d_mix_cb_sl_lim,
                                    label: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_chibi,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.0,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            } else {
                                Slider(
                                    id: s3d_mix_cb_sl_free,
                                    label: tr! { "zh-Hans" => "Q版", "zh-Hant" => "Q版", "en" => "Chibi", "ja" => "ちび", "ko" => "SD" },
                                    label_hidden: true,
                                    current: app.active_scene3d.mix_chibi,
                                    continuous: true,
                                    min: 0.0,
                                    max: 1.5,
                                    step: 0.02,
                                ) => app.scene3d_set_face_mixer(
                                    app.active_scene3d.mix_realistic, app.active_scene3d.mix_manga_soft, app.active_scene3d.mix_manga_hard,
                                    app.active_scene3d.mix_anime_soft, app.active_scene3d.mix_anime_hard, app.active_scene3d.mix_toon_soft,
                                    app.active_scene3d.mix_tough, app.active_scene3d.mix_chibi, app.active_scene3d.limit_face_mixer, true,
                                )
                            }
                        }
                    }
                }
            }

            Divider

            // 2. 7-Part Facial Features & Head Direction
            scene3d_facial_features_section(app: app)

            Divider

            // 3. Character Template Library
            Column(gap: 6) {
                Row(gap: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "角色模板", "zh-Hant" => "角色範本", "en" => "Templates", "ja" => "テンプレート", "ko" => "템플릿" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    Button(
                        id: s3d_tpl_refresh,
                        label: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Reload", "ja" => "更新", "ko" => "새로고침" },
                        height: 22,
                        variant: sharp_micro,
                    ) {
                        Text(content: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Reload", "ja" => "更新", "ko" => "새로고침" }, font_size: 11, lines: 1)
                    } => app.scene3d_list_templates()
                }

                Row(gap: 4, align: center) {
                    TextInput(
                        id: s3d_tpl_name_in,
                        label: tr! { "zh-Hans" => "模板名称", "zh-Hant" => "範本名稱", "en" => "Template Name", "ja" => "テンプレート名", "ko" => "템플릿 이름" },
                        label_hidden: true,
                        value: draft.scene3d_template_name,
                        prompt: tr! { "zh-Hans" => "模板名称", "zh-Hant" => "範本名稱", "en" => "Template name", "ja" => "テンプレート名", "ko" => "템플릿 이름" },
                    )
                    Button(
                        id: s3d_tpl_save,
                        label: tr! { "zh-Hans" => "存为模板", "zh-Hant" => "存為範本", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                        height: 24,
                        variant: sharp_btn,
                    ) {
                        Text(content: tr! { "zh-Hans" => "存为模板", "zh-Hant" => "存為範本", "en" => "Save", "ja" => "保存", "ko" => "저장" }, font_size: 11, lines: 1)
                    } => app.scene3d_save_template(draft.scene3d_template_name)
                }

                Column(gap: 3) {
                    ForEach(items: app.active_scene3d.templates, key: id) |tpl| {
                        Stack(variant: layer_row) {
                            Row(gap: 6, padding_x: 6, padding_y: 4, align: center) {
                                Image(
                                    source: tpl.thumb_url,
                                    width: 28,
                                    height: 28,
                                    fit: cover,
                                    label: tpl.name,
                                )
                                Text(
                                    content: tpl.name,
                                    style: caption,
                                    lines: 1,
                                )
                                Spacer
                                Button(
                                    id: s3d_tpl_apply,
                                    label: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" }, font_size: 11, lines: 1)
                                } => app.scene3d_load_template(tpl.id, false)
                                Button(
                                    id: s3d_tpl_new,
                                    label: tr! { "zh-Hans" => "新层", "zh-Hant" => "新層", "en" => "New", "ja" => "新層", "ko" => "새층" },
                                    height: 22,
                                    variant: sharp_micro,
                                ) {
                                    Text(content: tr! { "zh-Hans" => "新层", "zh-Hant" => "新層", "en" => "New", "ja" => "新層", "ko" => "새층" }, font_size: 11, lines: 1)
                                } => app.scene3d_load_template(tpl.id, true)
                                IconButton(
                                    id: s3d_tpl_del,
                                    icon: "assets/icons/trash.svg",
                                    font_size: 11,
                                    height: 20,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                ) => app.scene3d_delete_template(tpl.id)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 7-part facial feature + head/neck direction editor inside the Sculpt tab.
#[component]
pub fn scene3d_facial_features_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "五官与头颈", "zh-Hant" => "五官與頭頸", "en" => "Features", "ja" => "パーツ調整", "ko" => "이목구비" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Button(
                    id: s3d_feat_reset_part,
                    label: tr! { "zh-Hans" => "重置部位", "zh-Hant" => "重設部位", "en" => "Reset Part", "ja" => "部位初期化", "ko" => "부위 초기화" },
                    height: 22,
                    variant: sharp_micro,
                ) {
                    Text(content: tr! { "zh-Hans" => "重置部位", "zh-Hant" => "重設部位", "en" => "Reset Part", "ja" => "部位初期化", "ko" => "부위 초기화" }, font_size: 11, lines: 1)
                } => app.scene3d_reset_facial_feature(
                    app.active_scene3d.selected_feature_part,
                    app.active_scene3d.selected_feature_side,
                )
                Button(
                    id: s3d_feat_reset_all,
                    label: tr! { "zh-Hans" => "全部重置", "zh-Hant" => "全部重設", "en" => "Reset All", "ja" => "全初期化", "ko" => "전체 초기화" },
                    height: 22,
                    variant: sharp_micro,
                ) {
                    Text(content: tr! { "zh-Hans" => "全部重置", "zh-Hant" => "全部重設", "en" => "Reset All", "ja" => "全初期化", "ko" => "전체 초기화" }, font_size: 11, lines: 1)
                } => app.scene3d_reset_facial_feature("all", "both")
            }

            // 2x4 part selector grid
            Row(gap: 3) {
                if app.active_scene3d.selected_feature_part == "head" || app.active_scene3d.selected_feature_part == "" {
                    Button(id: s3d_pt_head_on, label: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("head", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_head_off, label: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "头部", "zh-Hant" => "頭部", "en" => "Head", "ja" => "頭部", "ko" => "머리" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("head", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "direction" {
                    Button(id: s3d_pt_dir_on, label: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("direction", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_dir_off, label: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "朝向", "zh-Hant" => "朝向", "en" => "Dir", "ja" => "向き", "ko" => "방향" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("direction", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "eyebrows" {
                    Button(id: s3d_pt_brow_on, label: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyebrows", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_brow_off, label: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "眉毛", "zh-Hant" => "眉毛", "en" => "Brows", "ja" => "眉", "ko" => "눈썹" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyebrows", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "eyes" {
                    Button(id: s3d_pt_eyes_on, label: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyes", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_eyes_off, label: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "眼睛", "zh-Hant" => "眼睛", "en" => "Eyes", "ja" => "目", "ko" => "눈" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("eyes", app.active_scene3d.selected_feature_side)
                }
            }
            Row(gap: 3) {
                if app.active_scene3d.selected_feature_part == "nose" {
                    Button(id: s3d_pt_nose_on, label: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("nose", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_nose_off, label: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "鼻子", "zh-Hant" => "鼻子", "en" => "Nose", "ja" => "鼻", "ko" => "코" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("nose", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "mouth" {
                    Button(id: s3d_pt_mouth_on, label: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("mouth", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_mouth_off, label: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "嘴巴", "zh-Hant" => "嘴巴", "en" => "Mouth", "ja" => "口", "ko" => "입" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("mouth", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "ears" {
                    Button(id: s3d_pt_ears_on, label: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("ears", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_ears_off, label: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "耳朵", "zh-Hant" => "耳朵", "en" => "Ears", "ja" => "耳", "ko" => "귀" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("ears", app.active_scene3d.selected_feature_side)
                }
                if app.active_scene3d.selected_feature_part == "neck" {
                    Button(id: s3d_pt_neck_on, label: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, width: fill, height: 24, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("neck", app.active_scene3d.selected_feature_side)
                } else {
                    Button(id: s3d_pt_neck_off, label: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, width: fill, height: 24, variant: sharp_micro) { Text(content: tr! { "zh-Hans" => "脖子", "zh-Hant" => "脖子", "en" => "Neck", "ja" => "首", "ko" => "목" }, font_size: 11, lines: 1) }
                        => app.scene3d_select_feature_part("neck", app.active_scene3d.selected_feature_side)
                }
            }

            // Side toggle for paired parts (eyebrows / eyes / ears)
            if app.active_scene3d.selected_feature_part == "eyebrows"
                || app.active_scene3d.selected_feature_part == "eyes"
                || app.active_scene3d.selected_feature_part == "ears"
            {
                Stack(variant: view_group_frame) {
                    Row(gap: 0, align: center) {
                        if app.active_scene3d.selected_feature_side == "both" || app.active_scene3d.selected_feature_side == "" {
                            Button(id: s3d_side_both_on, label: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, width: fill, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "both")
                        } else {
                            Button(id: s3d_side_both_off, label: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, width: fill, height: 22, variant: view_toggle_idle) { Text(content: tr! { "zh-Hans" => "双侧", "zh-Hant" => "雙側", "en" => "Both", "ja" => "両側", "ko" => "양쪽" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "both")
                        }
                        if app.active_scene3d.selected_feature_side == "left" {
                            Button(id: s3d_side_l_on, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "left")
                        } else {
                            Button(id: s3d_side_l_off, label: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, width: fill, height: 22, variant: view_toggle_idle) { Text(content: tr! { "zh-Hans" => "左", "zh-Hant" => "左", "en" => "Left", "ja" => "左", "ko" => "좌" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "left")
                        }
                        if app.active_scene3d.selected_feature_side == "right" {
                            Button(id: s3d_side_r_on, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 22, variant: view_toggle_active) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "right")
                        } else {
                            Button(id: s3d_side_r_off, label: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, width: fill, height: 22, variant: view_toggle_idle) { Text(content: tr! { "zh-Hans" => "右", "zh-Hant" => "右", "en" => "Right", "ja" => "右", "ko" => "우" }, font_size: 11, lines: 1) }
                                => app.scene3d_select_feature_part(app.active_scene3d.selected_feature_part, "right")
                        }
                    }
                }
            }

            // Per-part parameter sliders
            if app.active_scene3d.selected_feature_part == "direction" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Tilt", "ja" => "上下", "ko" => "상하" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.head_dir_tilt_deg }, style: code, lines: 1)
                    }
                    Slider(
                        id: s3d_dir_tilt_sl,
                        label: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Tilt", "ja" => "上下", "ko" => "상하" },
                        label_hidden: true,
                        current: app.active_scene3d.head_dir_tilt_deg,
                        continuous: true,
                        min: -45.0,
                        max: 45.0,
                        step: 1.0,
                    ) => app.scene3d_set_head_direction(app.active_scene3d.head_dir_tilt_deg, app.active_scene3d.head_dir_angle_deg, app.active_scene3d.head_dir_side_tilt_deg, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "转向", "zh-Hant" => "轉向", "en" => "Turn", "ja" => "左右", "ko" => "좌우" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.head_dir_angle_deg }, style: code, lines: 1)
                    }
                    Slider(
                        id: s3d_dir_yaw_sl,
                        label: tr! { "zh-Hans" => "转向", "zh-Hant" => "轉向", "en" => "Turn", "ja" => "左右", "ko" => "좌우" },
                        label_hidden: true,
                        current: app.active_scene3d.head_dir_angle_deg,
                        continuous: true,
                        min: -70.0,
                        max: 70.0,
                        step: 1.0,
                    ) => app.scene3d_set_head_direction(app.active_scene3d.head_dir_tilt_deg, app.active_scene3d.head_dir_angle_deg, app.active_scene3d.head_dir_side_tilt_deg, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "歪头", "zh-Hant" => "歪頭", "en" => "Roll", "ja" => "傾き", "ko" => "기울기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}°", "zh-Hant" => "{v}°", "en" => "{v}°", "ja" => "{v}°", "ko" => "{v}°"; v: app.active_scene3d.head_dir_side_tilt_deg }, style: code, lines: 1)
                    }
                    Slider(
                        id: s3d_dir_roll_sl,
                        label: tr! { "zh-Hans" => "歪头", "zh-Hant" => "歪頭", "en" => "Roll", "ja" => "傾き", "ko" => "기울기" },
                        label_hidden: true,
                        current: app.active_scene3d.head_dir_side_tilt_deg,
                        continuous: true,
                        min: -40.0,
                        max: 40.0,
                        step: 1.0,
                    ) => app.scene3d_set_head_direction(app.active_scene3d.head_dir_tilt_deg, app.active_scene3d.head_dir_angle_deg, app.active_scene3d.head_dir_side_tilt_deg, true)
                }
            } else if app.active_scene3d.selected_feature_part == "eyebrows" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v1, label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "pos_x", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v2, label: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "pos_z", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v3, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "size", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v4, label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "angle", app.active_scene3d.feat_v4, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "弯度", "zh-Hant" => "彎度", "en" => "Curve", "ja" => "カーブ", "ko" => "곡률" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v5 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_br_v5, label: tr! { "zh-Hans" => "弯度", "zh-Hant" => "彎度", "en" => "Curve", "ja" => "カーブ", "ko" => "곡률" }, label_hidden: true, current: app.active_scene3d.feat_v5, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyebrows", app.active_scene3d.selected_feature_side, "curve", app.active_scene3d.feat_v5, true)
                }
            } else if app.active_scene3d.selected_feature_part == "eyes" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "眼距", "zh-Hant" => "眼距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v1, label: tr! { "zh-Hans" => "眼距", "zh-Hant" => "眼距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "pos_x", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v2, label: tr! { "zh-Hans" => "深度", "zh-Hant" => "深度", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "pos_z", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v3, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "size", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v4, label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "angle", app.active_scene3d.feat_v4, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "睁合", "zh-Hant" => "睜合", "en" => "Open", "ja" => "開閉", "ko" => "개폐" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v5 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ey_v5, label: tr! { "zh-Hans" => "睁合", "zh-Hant" => "睜合", "en" => "Open", "ja" => "開閉", "ko" => "개폐" }, label_hidden: true, current: app.active_scene3d.feat_v5, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("eyes", app.active_scene3d.selected_feature_side, "openness", app.active_scene3d.feat_v5, true)
                }
            } else if app.active_scene3d.selected_feature_part == "nose" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v1, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "size", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Bridge", "ja" => "鼻筋", "ko" => "콧대" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v2, label: tr! { "zh-Hans" => "鼻梁", "zh-Hant" => "鼻樑", "en" => "Bridge", "ja" => "鼻筋", "ko" => "콧대" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "bridge_height", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "鼻翼", "zh-Hant" => "鼻翼", "en" => "Width", "ja" => "幅", "ko" => "너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v3, label: tr! { "zh-Hans" => "鼻翼", "zh-Hant" => "鼻翼", "en" => "Width", "ja" => "幅", "ko" => "너비" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "width", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "鼻尖", "zh-Hant" => "鼻尖", "en" => "Tip", "ja" => "鼻先", "ko" => "코끝" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ns_v4, label: tr! { "zh-Hans" => "鼻尖", "zh-Hant" => "鼻尖", "en" => "Tip", "ja" => "鼻先", "ko" => "코끝" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("nose", "both", "tip_angle", app.active_scene3d.feat_v4, true)
                }
            } else if app.active_scene3d.selected_feature_part == "mouth" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "宽度", "zh-Hant" => "寬度", "en" => "Width", "ja" => "幅", "ko" => "너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v1, label: tr! { "zh-Hans" => "宽度", "zh-Hant" => "寬度", "en" => "Width", "ja" => "幅", "ko" => "너비" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "width", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "唇厚", "zh-Hant" => "唇厚", "en" => "Lips", "ja" => "厚み", "ko" => "두께" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v2, label: tr! { "zh-Hans" => "唇厚", "zh-Hant" => "唇厚", "en" => "Lips", "ja" => "厚み", "ko" => "두께" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "lip_thickness", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "前后", "zh-Hant" => "前後", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v3, label: tr! { "zh-Hans" => "前后", "zh-Hant" => "前後", "en" => "Depth", "ja" => "前後", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "depth", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "嘴角", "zh-Hant" => "嘴角", "en" => "Corners", "ja" => "口角", "ko" => "입꼬리" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_mo_v4, label: tr! { "zh-Hans" => "嘴角", "zh-Hant" => "嘴角", "en" => "Corners", "ja" => "口角", "ko" => "입꼬리" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("mouth", "both", "corner_angle", app.active_scene3d.feat_v4, true)
                }
            } else if app.active_scene3d.selected_feature_part == "ears" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v0, label: tr! { "zh-Hans" => "上下", "zh-Hant" => "上下", "en" => "Height", "ja" => "高さ", "ko" => "높이" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "pos_y", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v1, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "大きさ", "ko" => "크기" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "size", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v2, label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "angle", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "张开", "zh-Hant" => "張開", "en" => "Flare", "ja" => "開き", "ko" => "벌어짐" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_ea_v3, label: tr! { "zh-Hans" => "张开", "zh-Hant" => "張開", "en" => "Flare", "ja" => "開き", "ko" => "벌어짐" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("ears", app.active_scene3d.selected_feature_side, "flare", app.active_scene3d.feat_v3, true)
                }
            } else if app.active_scene3d.selected_feature_part == "neck" {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "粗细", "zh-Hant" => "粗細", "en" => "Width", "ja" => "太さ", "ko" => "굵기" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_nk_v0, label: tr! { "zh-Hans" => "粗细", "zh-Hant" => "粗細", "en" => "Width", "ja" => "太さ", "ko" => "굵기" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("neck", "both", "thickness", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "长度", "zh-Hant" => "長度", "en" => "Length", "ja" => "長さ", "ko" => "길이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_nk_v1, label: tr! { "zh-Hans" => "长度", "zh-Hant" => "長度", "en" => "Length", "ja" => "長さ", "ko" => "길이" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("neck", "both", "length", app.active_scene3d.feat_v1, true)
                }
            } else {
                // Head shape + XYZ non-uniform scale
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "颅顶", "zh-Hant" => "顱頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v0 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v0, label: tr! { "zh-Hans" => "颅顶", "zh-Hant" => "顱頂", "en" => "Crown", "ja" => "頭頂", "ko" => "정수리" }, label_hidden: true, current: app.active_scene3d.feat_v0, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "crown_height", app.active_scene3d.feat_v0, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "头宽", "zh-Hant" => "頭寬", "en" => "Width", "ja" => "頭幅", "ko" => "머리 너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v1 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v1, label: tr! { "zh-Hans" => "头宽", "zh-Hant" => "頭寬", "en" => "Width", "ja" => "頭幅", "ko" => "머리 너비" }, label_hidden: true, current: app.active_scene3d.feat_v1, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "head_width", app.active_scene3d.feat_v1, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "头深", "zh-Hant" => "頭深", "en" => "Depth", "ja" => "奥行", "ko" => "깊이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v2 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v2, label: tr! { "zh-Hans" => "头深", "zh-Hant" => "頭深", "en" => "Depth", "ja" => "奥行", "ko" => "깊이" }, label_hidden: true, current: app.active_scene3d.feat_v2, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "head_depth", app.active_scene3d.feat_v2, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "下颌", "zh-Hant" => "下頜", "en" => "Jaw", "ja" => "顎幅", "ko" => "턱 너비" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v3 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v3, label: tr! { "zh-Hans" => "下颌", "zh-Hant" => "下頜", "en" => "Jaw", "ja" => "顎幅", "ko" => "턱 너비" }, label_hidden: true, current: app.active_scene3d.feat_v3, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "jaw_width", app.active_scene3d.feat_v3, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "下巴", "zh-Hant" => "下巴", "en" => "Chin", "ja" => "顎先", "ko" => "턱 길이" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v4 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v4, label: tr! { "zh-Hans" => "下巴", "zh-Hant" => "下巴", "en" => "Chin", "ja" => "顎先", "ko" => "턱 길이" }, label_hidden: true, current: app.active_scene3d.feat_v4, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "chin_length", app.active_scene3d.feat_v4, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "脸颊", "zh-Hant" => "臉頰", "en" => "Cheek", "ja" => "頬", "ko" => "볼" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.feat_v5 }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_v5, label: tr! { "zh-Hans" => "脸颊", "zh-Hant" => "臉頰", "en" => "Cheek", "ja" => "頬", "ko" => "볼" }, label_hidden: true, current: app.active_scene3d.feat_v5, continuous: true, min: -1.0, max: 1.0, step: 0.02)
                        => app.scene3d_set_facial_feature("head", "both", "cheek_fullness", app.active_scene3d.feat_v5, true)

                    // Non-uniform XYZ scale
                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "缩放 X", "zh-Hant" => "縮放 X", "en" => "Scale X", "ja" => "拡大 X", "ko" => "크기 X" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.head_scale_x }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_sx, label: tr! { "zh-Hans" => "缩放 X", "zh-Hant" => "縮放 X", "en" => "Scale X", "ja" => "拡大 X", "ko" => "크기 X" }, label_hidden: true, current: app.active_scene3d.head_scale_x, continuous: true, min: 0.4, max: 2.2, step: 0.02)
                        => app.scene3d_set_head_scale_xyz(app.active_scene3d.head_scale_x, app.active_scene3d.head_scale_y, app.active_scene3d.head_scale_z, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "缩放 Y", "zh-Hant" => "縮放 Y", "en" => "Scale Y", "ja" => "拡大 Y", "ko" => "크기 Y" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.head_scale_y }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_sy, label: tr! { "zh-Hans" => "缩放 Y", "zh-Hant" => "縮放 Y", "en" => "Scale Y", "ja" => "拡大 Y", "ko" => "크기 Y" }, label_hidden: true, current: app.active_scene3d.head_scale_y, continuous: true, min: 0.4, max: 2.2, step: 0.02)
                        => app.scene3d_set_head_scale_xyz(app.active_scene3d.head_scale_x, app.active_scene3d.head_scale_y, app.active_scene3d.head_scale_z, true)

                    Row(gap: 6, align: center) {
                        Text(content: tr! { "zh-Hans" => "缩放 Z", "zh-Hant" => "縮放 Z", "en" => "Scale Z", "ja" => "拡大 Z", "ko" => "크기 Z" }, style: caption, emphasis: secondary, lines: 1)
                        Spacer
                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.active_scene3d.head_scale_z }, style: code, lines: 1)
                    }
                    Slider(id: s3d_hd_sz, label: tr! { "zh-Hans" => "缩放 Z", "zh-Hant" => "縮放 Z", "en" => "Scale Z", "ja" => "拡大 Z", "ko" => "크기 Z" }, label_hidden: true, current: app.active_scene3d.head_scale_z, continuous: true, min: 0.4, max: 2.2, step: 0.02)
                        => app.scene3d_set_head_scale_xyz(app.active_scene3d.head_scale_x, app.active_scene3d.head_scale_y, app.active_scene3d.head_scale_z, true)
                }
            }
        }
    }
}
