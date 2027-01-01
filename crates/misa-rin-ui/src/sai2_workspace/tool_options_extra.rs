//! Docked tool options panels for VectorPen, Bucket, and Text tools.

use crate::state::StudioDraft;
use crate::tool_bar::{
    bucket_aa_popover, bucket_aa_popover_props, bucket_pattern_density_control,
    bucket_pattern_density_control_props, bucket_pattern_size_control,
    bucket_pattern_size_control_props, bucket_plaid_angle_control,
    bucket_plaid_angle_control_props, bucket_plaid_mode_controls_docked,
    bucket_plaid_mode_controls_docked_props, bucket_plaid_preset_control,
    bucket_plaid_preset_control_props, bucket_plaid_tile_size_control,
    bucket_plaid_tile_size_control_props, bucket_texture_picker_trigger,
    bucket_texture_picker_trigger_props, scrub_tick_track, scrub_tick_track_props,
    text_size_popover, text_size_popover_props, text_typography_popover,
    text_typography_popover_props,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, BucketTexture, DialogKind};

/// VectorPen options: mode picker + Rubber Band / Auto Add-Delete checkboxes + 2×2 action grid.
#[component]
pub fn sai2_vector_pen_options_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_vpen_mode,
                label: tr! { "zh-Hans" => "钢笔模式", "zh-Hant" => "鋼筆模式", "en" => "Pen Mode", "ja" => "ペンモード", "ko" => "펜 모드" },
                selected: app.brush_options.vector_pen_mode,
                style: segmented,
                label_hidden: true,
            ) => app.set_vector_pen_params(
                app.brush_options.vector_pen_mode,
                app.brush_options.vector_pen_rubber_band,
                app.brush_options.vector_pen_auto_add_delete,
            )

            Flow(gap: 8) {
                Switch(
                    id: sai2_opt_vpen_rubber,
                    label: tr! { "zh-Hans" => "橡皮筋", "zh-Hant" => "橡皮筋", "en" => "Rubber Band", "ja" => "ラバーバンド", "ko" => "고무 밴드" },
                    checked: app.brush_options.vector_pen_rubber_band,
                    style: checkbox,
                ) => app.set_vector_pen_params(
                    app.brush_options.vector_pen_mode,
                    app.brush_options.vector_pen_rubber_band,
                    app.brush_options.vector_pen_auto_add_delete,
                )
                Switch(
                    id: sai2_opt_vpen_auto,
                    label: tr! { "zh-Hans" => "自动增删", "zh-Hant" => "自動增刪", "en" => "Auto Add/Delete", "ja" => "自動追加/削除", "ko" => "자동 추가/삭제" },
                    checked: app.brush_options.vector_pen_auto_add_delete,
                    style: checkbox,
                ) => app.set_vector_pen_params(
                    app.brush_options.vector_pen_mode,
                    app.brush_options.vector_pen_rubber_band,
                    app.brush_options.vector_pen_auto_add_delete,
                )
            }

            Column(gap: 3) {
                Row(gap: 3, align: center) {
                    Button(
                        id: sai2_opt_vpen_sel,
                        label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_make_selection(false)
                    Button(
                        id: sai2_opt_vpen_stroke,
                        label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 2,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_stroke_path()
                }
                Row(gap: 3, align: center) {
                    Button(
                        id: sai2_opt_vpen_fill,
                        label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_fill_path()
                    Button(
                        id: sai2_opt_vpen_clear,
                        label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                        width: fill,
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count > 0,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.vector_pen_clear()
                }
            }
        }
    }
}

/// Bucket fill options: 106×28 Tolerance & Close Gap precision scrub tracks + native `bucket_aa_popover`
/// + All Layers / Contiguous / Swallow checkboxes + Swallow mode picker.
#[component]
pub fn sai2_bucket_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_bucket_tol_active {
                Watch(value: app.tools.bucket_tolerance_pos) => draft.scrub_bucket_tol.set(app.tools.bucket_tolerance_pos)
            }
            if !draft.scrub_bucket_gap_active {
                Watch(value: app.tools.bucket_gap_pos) => draft.scrub_bucket_gap.set(app.tools.bucket_gap_pos)
            }

            Column(gap: 6) {
                bucket_texture_picker_trigger(app: app)

                if app.tools.bucket_texture == BucketTexture::Plaid
                    && app.tools.bucket_plaid_available
                {
                    bucket_plaid_preset_control(app: app)
                    Flow(gap: 6) {
                        bucket_plaid_tile_size_control(app: app)
                        bucket_plaid_angle_control(app: app)
                    }
                    bucket_plaid_mode_controls_docked(app: app)
                } else if app.tools.bucket_texture == BucketTexture::Screentone
                    || app.tools.bucket_texture == BucketTexture::MangaGrid
                {
                    Flow(gap: 6) {
                        bucket_pattern_size_control(app: app)
                        bucket_pattern_density_control(app: app)
                    }
                }

                Flow(gap: 6) {
                    Stack(width: 106, height: 28) {
                        if draft.scrub_bucket_tol_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "油漆桶容差", "zh-Hant" => "油漆桶容差", "en" => "Fill Tolerance", "ja" => "塗りつぶし許容値", "ko" => "채우기 허용치" },
                        ) {
                            Swipe(
                                id: sai2_scrub_bkt_tol,
                                label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                                value: draft.scrub_bucket_tol,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_bucket_tol_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.bucket_tolerance }, style: code, lines: 1)
                                    }
                                    scrub_tick_track(pos: draft.scrub_bucket_tol)
                                }
                            } => app.set_bucket_tolerance_pos(draft.scrub_bucket_tol)
                        }
                    }

                    Stack(width: 106, height: 28) {
                        if draft.scrub_bucket_gap_active {
                            Stack(variant: scrub_box_active, width: 106, height: 28) {}
                        } else {
                            Stack(variant: scrub_box, width: 106, height: 28) {}
                        }
                        Tooltip(
                            content: tr! { "zh-Hans" => "闭合间隙", "zh-Hant" => "閉合間隙", "en" => "Close Gap", "ja" => "隙間閉じ", "ko" => "틈새 닫기" },
                            detail: tr! {
                                "zh-Hans" => "填色时沿线头方向补齐缺口，不改动线稿。数值为最大连接距离（0–64 像素），设为 0 关闭。",
                                "zh-Hant" => "填色時沿線頭方向補齊缺口，不改動線稿。數值為最大連接距離（0–64 像素），設為 0 關閉。",
                                "en" => "Follow the direction of line ends to bridge gaps during filling without changing the line art. Set the maximum distance (0–64 px), or use 0 to turn this off.",
                                "ja" => "塗りつぶすときだけ線の端の向きに沿って隙間を閉じます。元の線画は変わりません。接続する最大距離（0～64 px）を指定し、0 で無効にします。",
                                "ko" => "채울 때 선 끝의 방향을 따라 틈을 메우며 원본 선화는 바꾸지 않습니다. 최대 연결 거리(0~64 px)를 지정하세요. 0으로 설정하면 꺼집니다.",
                            },
                        ) {
                            Swipe(
                                id: sai2_scrub_bkt_gap,
                                label: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" },
                                value: draft.scrub_bucket_gap,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_bucket_gap_active,
                            ) {
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(content: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" }, style: caption, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_fill_gap }, style: code, lines: 1)
                                    }
                                    scrub_tick_track(pos: draft.scrub_bucket_gap)
                                }
                            } => app.set_bucket_gap_pos(draft.scrub_bucket_gap)
                        }
                    }
                }

                // Native bucket_aa_popover trigger
                Tooltip(
                    content: tr! { "zh-Hans" => "填充抗锯齿", "zh-Hant" => "填充抗鋸齒", "en" => "Fill Antialiasing", "ja" => "塗りつぶしアンチエイリアス", "ko" => "채우기 안티앨리어싱" },
                ) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 0, padding_x: 5, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: sai2_bkt_aa_pop,
                                icon: "assets/icons/antialias.svg",
                                label: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" },
                                height: 24,
                                prominence: plain,
                                placement: below,
                                presented: draft.bkt_aa_pop_open,
                            ) {
                                bucket_aa_popover(app: app)
                            }
                            if app.tools.bucket_antialias_level == 0 {
                                Button(
                                    id: sai2_bkt_aa_0,
                                    label: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 3 {
                                Button(
                                    id: sai2_bkt_aa_std,
                                    label: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 6 {
                                Button(
                                    id: sai2_bkt_aa_sm,
                                    label: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else {
                                Button(
                                    id: sai2_bkt_aa_sf,
                                    label: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            }
                        }
                    }
                }

                Flow(gap: 8) {
                    Switch(
                        id: sai2_opt_bkt_all,
                        label: tr! { "zh-Hans" => "跨层", "zh-Hant" => "跨層", "en" => "All", "ja" => "全層", "ko" => "전체" },
                        checked: app.tools.bucket_sample_all_layers,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                    Switch(
                        id: sai2_opt_bkt_contig,
                        label: tr! { "zh-Hans" => "连续", "zh-Hant" => "連續", "en" => "Contig", "ja" => "隣接", "ko" => "인접" },
                        checked: app.tools.bucket_contiguous,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                    Switch(
                        id: sai2_opt_bkt_swallow,
                        label: tr! { "zh-Hans" => "吞色线", "zh-Hant" => "吞色線", "en" => "Swallow", "ja" => "色線", "ko" => "색선" },
                        checked: app.tools.bucket_swallow_color_line,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                if app.tools.bucket_swallow_color_line {
                    Picker(
                        id: sai2_opt_bkt_swallow_mode,
                        label: tr! { "zh-Hans" => "色线模式", "zh-Hant" => "色線模式", "en" => "Line Mode", "ja" => "色線モード", "ko" => "색선 모드" },
                        selected: app.tools.bucket_swallow_mode,
                        style: menu,
                        label_hidden: true,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }
            }
        }
    }
}

/// Text tool options: 100% reuses MisaRin2's Font Picker button, B/I/U/S control group,
/// scrubbable Font Size + `NumberInput` + `text_size_popover`, Text Color picker,
/// `text_typography_popover` (Line Height, Tracking, Rotation, Antialias, Stroke),
/// Alignment & Orientation pickers, and Text plugin actions.
#[component]
pub fn sai2_text_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_text_font_size_active {
                Watch(value: app.text_tool.font_size) => draft.scrub_text_font_size.set(app.text_tool.font_size)
            }
            if !draft.text_size_pop_open {
                Watch(value: app.text_tool.font_size) => draft.text_size_input.set(app.text_tool.font_size)
            }
            if !draft.scrub_text_line_height_active {
                Watch(value: app.text_tool.line_height) => draft.scrub_text_line_height.set(app.text_tool.line_height)
            }
            if !draft.scrub_text_letter_spacing_active {
                Watch(value: app.text_tool.letter_spacing) => draft.scrub_text_letter_spacing.set(app.text_tool.letter_spacing)
            }
            if !draft.scrub_text_stroke_width_active {
                Watch(value: app.text_tool.stroke_width) => draft.scrub_text_stroke_width.set(app.text_tool.stroke_width)
            }
            if !draft.scrub_text_rotation_active {
                Watch(value: app.text_tool.rotation_deg) => draft.scrub_text_rotation.set(app.text_tool.rotation_deg)
            }

            Column(gap: 6) {
                // 1. Font Family Picker
                Button(
                    id: sai2_opt_txt_font,
                    label: app.text_tool.font_family,
                    width: fill,
                    height: 26,
                    variant: sharp_btn,
                ) {
                    Label(
                        title: app.text_tool.font_family,
                        icon: "assets/icons/tool_text.svg",
                        font_size: 12,
                    )
                } => app.open_dialog(DialogKind::FontPicker)

                // 2. B / I / U / S toggles + Text Fill Color
                Row(gap: 6, align: center) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 0, padding_x: 0, padding_y: 0, height: 26, align: center) {
                            if app.text_tool.bold {
                                Button(
                                    id: sai2_opt_txt_b_on,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(false, app.text_tool.italic, app.text_tool.underline, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_b_off,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(true, app.text_tool.italic, app.text_tool.underline, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.italic {
                                Button(
                                    id: sai2_opt_txt_i_on,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, false, app.text_tool.underline, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_i_off,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, true, app.text_tool.underline, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.underline {
                                Button(
                                    id: sai2_opt_txt_u_on,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, false, app.text_tool.strikethrough)
                            } else {
                                Button(
                                    id: sai2_opt_txt_u_off,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, true, app.text_tool.strikethrough)
                            }
                            Divider
                            if app.text_tool.strikethrough {
                                Button(
                                    id: sai2_opt_txt_s_on,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, app.text_tool.underline, false)
                            } else {
                                Button(
                                    id: sai2_opt_txt_s_off,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_text_tool_decorations(app.text_tool.bold, app.text_tool.italic, app.text_tool.underline, true)
                            }
                        }
                    }

                    Spacer

                    Tooltip(
                        content: tr! { "zh-Hans" => "文字颜色", "zh-Hant" => "文字顏色", "en" => "Text Color", "ja" => "文字色", "ko" => "텍스트 색상" },
                    ) {
                        ColorPicker(
                            id: sai2_opt_txt_color,
                            label: tr! { "zh-Hans" => "文字颜色", "zh-Hant" => "文字顏色", "en" => "Text Color", "ja" => "文字色", "ko" => "텍스트 색상" },
                            label_hidden: true,
                            width: 24,
                            height: 24,
                            corner: 1,
                            current: app.color.primary_argb,
                        ) => app.set_text_tool_color(app.color.primary_argb)
                    }
                }

                // 3. Scrubbable Font Size + NumberInput + text_size_popover & text_typography_popover
                Flow(gap: 6) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                            Swipe(
                                id: sai2_scrub_txt_size,
                                label: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_text_font_size,
                                min: 6,
                                max: 1000,
                                axis: horizontal,
                                distance: 160,
                                continuous: true,
                                active: draft.scrub_text_font_size_active,
                            ) {
                                OnCommit => app.commit_text_tool_style(
                                    draft.scrub_text_font_size,
                                    app.text_tool.line_height,
                                    app.text_tool.letter_spacing,
                                    app.text_tool.align,
                                    app.text_tool.orientation,
                                    app.text_tool.antialias,
                                    app.text_tool.stroke_enabled,
                                    app.text_tool.stroke_color_argb,
                                    app.text_tool.stroke_width,
                                )
                                Text(
                                    content: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            } => app.preview_text_tool_style(
                                draft.scrub_text_font_size,
                                app.text_tool.line_height,
                                app.text_tool.letter_spacing,
                                app.text_tool.align,
                                app.text_tool.orientation,
                                app.text_tool.antialias,
                                app.text_tool.stroke_enabled,
                                app.text_tool.stroke_color_argb,
                                app.text_tool.stroke_width,
                            )
                            NumberInput(
                                id: sai2_opt_txt_size,
                                label: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                label_hidden: true,
                                value: draft.scrub_text_font_size,
                                min: 6,
                                max: 1000,
                                step: 1,
                                precision: 0,
                            ) => app.set_text_tool_style(
                                draft.scrub_text_font_size,
                                app.text_tool.line_height,
                                app.text_tool.letter_spacing,
                                app.text_tool.align,
                                app.text_tool.orientation,
                                app.text_tool.antialias,
                                app.text_tool.stroke_enabled,
                                app.text_tool.stroke_color_argb,
                                app.text_tool.stroke_width,
                            )
                            Divider
                            PopoverButton(
                                id: sai2_txt_size_pop_btn,
                                icon: "chevron.down",
                                font_size: 9,
                                label: tr! { "zh-Hans" => "字号预设", "zh-Hant" => "字號預設", "en" => "Size Presets", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                height: 19,
                                prominence: plain,
                                placement: below,
                                presented: draft.text_size_pop_open,
                            ) {
                                text_size_popover(app: app)
                            }
                        }
                    }

                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: sai2_txt_typo_pop_btn,
                                label: tr! { "zh-Hans" => "排版", "zh-Hant" => "排版", "en" => "Type", "ja" => "文字組み", "ko" => "조판" },
                                icon: "chevron.down",
                                height: 26,
                                prominence: plain,
                                placement: below,
                                presented: draft.text_typo_pop_open,
                            ) {
                                text_typography_popover(app: app)
                            }
                            if app.text_tool.stroke_enabled {
                                Button(
                                    id: sai2_txt_typo_badge_stroke,
                                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁", "ko" => "외곽선" },
                                    height: 24,
                                    variant: sharp_toggle_on,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁", "ko" => "외곽선" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.text_typo_pop_open.toggle()
                            }
                            if app.text_tool.rotation_deg > 0.05 || app.text_tool.rotation_deg < -0.05 {
                                Button(
                                    id: sai2_txt_typo_badge_rot,
                                    label: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                    height: 24,
                                    variant: sharp_toggle_on,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.text_typo_pop_open.toggle()
                            }
                        }
                    }
                }

                // 4. Alignment & Writing Orientation
                Flow(gap: 6) {
                    Picker(
                        id: sai2_opt_txt_align,
                        label: tr! { "zh-Hans" => "对齐", "zh-Hant" => "對齊", "en" => "Align", "ja" => "揃え", "ko" => "정렬" },
                        selected: app.text_tool.align,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )

                    Picker(
                        id: sai2_opt_txt_orient,
                        label: tr! { "zh-Hans" => "方向", "zh-Hant" => "方向", "en" => "Direction", "ja" => "向き", "ko" => "방향" },
                        selected: app.text_tool.orientation,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                }

                if app.features.plugins && app.plugins.has_menu_text {
                    Flow(gap: 4) {
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "text" {
                                Button(
                                    id: sai2_txt_plg_action,
                                    label: item.label,
                                    height: 26,
                                    variant: sharp_btn,
                                ) {
                                    Label(
                                        title: item.label,
                                        icon: "assets/icons/plugin.svg",
                                        font_size: 12,
                                    )
                                } => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }
            }
        }
    }
}
