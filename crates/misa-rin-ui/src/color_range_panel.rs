//! Photoshop-aligned non-modal Color Range selection floating panel.
//! Docked to the top-right edge of the canvas stage so the artwork remains completely
//! unobstructed for direct live eyedropper sampling (click / Shift+click / Alt+click)
//! and pan/zoom inspection.

use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, ColorRangeEyedropperMode, ColorRangeSelectMode};

#[component]
pub fn color_range_floating_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Row(gap: 0, align: top) {
            Spacer
            Stack(variant: hud_panel, width: 348) {
                Column(gap: 8, padding_x: 10, padding_y: 8) {
                    // Header bar: title + collapse + Reset / Cancel / OK
                    Row(gap: 6, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "色彩范围",
                                "zh-Hant" => "色彩範圍",
                                "en" => "Color Range",
                                "ja" => "色域指定",
                                "ko" => "색상 범위"
                            },
                            style: caption,
                            bold: true,
                            lines: 1,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "{pct}%",
                                "zh-Hant" => "{pct}%",
                                "en" => "{pct}%",
                                "ja" => "{pct}%",
                                "ko" => "{pct}%";
                                pct: app.color_range_session.selected_percent
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        if draft.color_range_panel_collapsed {
                            IconButton(
                                id: cr_hud_expand,
                                icon: "chevron.down",
                                font_size: 10,
                                height: 22,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "展开", "zh-Hant" => "展開", "en" => "Expand", "ja" => "展開", "ko" => "펼치기" },
                            ) => draft.color_range_panel_collapsed.set(false)
                        } else {
                            IconButton(
                                id: cr_hud_collapse,
                                icon: "chevron.up",
                                font_size: 10,
                                height: 22,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "折叠", "zh-Hant" => "摺疊", "en" => "Collapse", "ja" => "折りたたむ", "ko" => "접기" },
                            ) => draft.color_range_panel_collapsed.set(true)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "复位",
                                "zh-Hant" => "重設",
                                "en" => "Reset",
                                "ja" => "リセット",
                                "ko" => "초기화"
                            },
                            detail: tr! {
                                "zh-Hans" => "恢复默认色彩范围参数与初始取样颜色。",
                                "zh-Hant" => "恢復預設色彩範圍參數與初始取樣顏色。",
                                "en" => "Restore default Color Range parameters and initial color sample.",
                                "ja" => "色域指定の設定とサンプル色を既定値に戻します。",
                                "ko" => "색상 범위 매개변수와 초기 샘플 색상을 기본값으로 되돌립니다."
                            },
                        ) {
                            Button(
                                id: cr_hud_reset,
                                label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                                height: 24,
                                variant: sharp_btn,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.reset_color_range_selection()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "取消",
                                "zh-Hant" => "取消",
                                "en" => "Cancel",
                                "ja" => "キャンセル",
                                "ko" => "취소"
                            },
                            keys: "escape",
                            detail: tr! {
                                "zh-Hans" => "关闭色彩范围并保持原有选区不变。",
                                "zh-Hant" => "關閉色彩範圍並保持原有選區不變。",
                                "en" => "Close Color Range and keep the previous selection unchanged.",
                                "ja" => "色域指定をキャンセルして元の選択範囲を維持します。",
                                "ko" => "색상 범위를 취소하고 기존 선택 영역을 유지합니다."
                            },
                        ) {
                            Button(
                                id: cr_hud_cancel,
                                label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                height: 24,
                                role: cancel,
                                variant: sharp_btn,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.cancel_color_range_selection()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "确定",
                                "zh-Hant" => "確定",
                                "en" => "OK",
                                "ja" => "OK",
                                "ko" => "확인"
                            },
                            keys: "return",
                            detail: tr! {
                                "zh-Hans" => "将当前色彩范围生成为画布选区。",
                                "zh-Hant" => "將目前色彩範圍產生為畫布選區。",
                                "en" => "Commit the previewed Color Range as the active selection.",
                                "ja" => "現在の色域指定プレビューを選択範囲として確定します。",
                                "ko" => "현재 색상 범위 미리보기를 선택 영역으로 확정합니다."
                            },
                        ) {
                            Button(
                                id: cr_hud_apply,
                                label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "OK", "ja" => "OK", "ko" => "확인" },
                                height: 24,
                                variant: sharp_primary,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "OK", "ja" => "OK", "ko" => "확인" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.commit_color_range_selection()
                        }
                    }

                    if !draft.color_range_panel_collapsed {
                        Divider

                        // 1. Select mode dropdown (Sampled Colors / Reds / ... / Highlights / Midtones / Shadows / Skin Tones)
                        Picker(
                            id: cr_select_mode,
                            label: tr! { "zh-Hans" => "选择", "zh-Hant" => "選擇", "en" => "Select", "ja" => "選択", "ko" => "선택" },
                            selected: app.color_range_session.select_mode,
                            style: menu,
                        ) => app.update_color_range_selection(
                            app.color_range_session.select_mode,
                            app.color_range_session.eyedropper_mode,
                            app.color_range_session.fuzziness,
                            app.color_range_session.localized_clusters,
                            app.color_range_session.localized_range,
                            app.color_range_session.range_min,
                            app.color_range_session.range_max,
                            app.color_range_session.invert,
                            app.color_range_session.preview_mode,
                            app.color_range_session.thumb_view,
                        )

                        // 2. Eyedropper toolbar + Localized Color Clusters (Sampled Colors mode)
                        if app.color_range_session.select_mode == ColorRangeSelectMode::SampledColors {
                            Row(gap: 6, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "取样吸管",
                                        "zh-Hant" => "取樣滴管",
                                        "en" => "Eyedropper",
                                        "ja" => "スポイト",
                                        "ko" => "스포이드"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在画布上点击或拖拽以重新取样目标颜色。",
                                        "zh-Hant" => "在畫布上點擊或拖曳以重新取樣目標顏色。",
                                        "en" => "Click or drag on the canvas to sample a new target color.",
                                        "ja" => "キャンバスをクリックまたはドラッグして対象の色を取り直します。",
                                        "ko" => "캔버스를 클릭하거나 드래그해 새 대상 색상을 샘플링합니다."
                                    },
                                ) {
                                    if app.color_range_session.eyedropper_mode == ColorRangeEyedropperMode::Sample {
                                        IconButton(
                                            id: cr_eye_sample_active,
                                            icon: "assets/icons/tool_eyedropper.svg",
                                            font_size: 15,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "取样吸管", "zh-Hant" => "取樣滴管", "en" => "Sample", "ja" => "スポイト", "ko" => "샘플" },
                                        ) => app.update_color_range_selection(
                                            app.color_range_session.select_mode,
                                            ColorRangeEyedropperMode::Sample,
                                            app.color_range_session.fuzziness,
                                            app.color_range_session.localized_clusters,
                                            app.color_range_session.localized_range,
                                            app.color_range_session.range_min,
                                            app.color_range_session.range_max,
                                            app.color_range_session.invert,
                                            app.color_range_session.preview_mode,
                                            app.color_range_session.thumb_view,
                                        )
                                    } else {
                                        IconButton(
                                            id: cr_eye_sample,
                                            icon: "assets/icons/tool_eyedropper.svg",
                                            font_size: 15,
                                            height: 26,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "取样吸管", "zh-Hant" => "取樣滴管", "en" => "Sample", "ja" => "スポイト", "ko" => "샘플" },
                                        ) => app.update_color_range_selection(
                                            app.color_range_session.select_mode,
                                            ColorRangeEyedropperMode::Sample,
                                            app.color_range_session.fuzziness,
                                            app.color_range_session.localized_clusters,
                                            app.color_range_session.localized_range,
                                            app.color_range_session.range_min,
                                            app.color_range_session.range_max,
                                            app.color_range_session.invert,
                                            app.color_range_session.preview_mode,
                                            app.color_range_session.thumb_view,
                                        )
                                    }
                                }

                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "添加到取样 (+)",
                                        "zh-Hant" => "加入取樣 (+)",
                                        "en" => "Add to Sample (+)",
                                        "ja" => "色を追加 (+)",
                                        "ko" => "샘플에 추가 (+)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在画布上点击或拖拽追加更多目标颜色（也可按住 Shift 直接点选画布）。",
                                        "zh-Hant" => "在畫布上點擊或拖曳追加更多目標顏色（也可按住 Shift 直接點選畫布）。",
                                        "en" => "Click or drag on the canvas to add colors (or hold Shift while clicking).",
                                        "ja" => "キャンバスをクリック/ドラッグして色を追加します（Shift 押下でも可）。",
                                        "ko" => "캔버스를 클릭하거나 드래그해 색상을 추가합니다(Shift+클릭 가능)."
                                    },
                                ) {
                                    if app.color_range_session.eyedropper_mode == ColorRangeEyedropperMode::Add {
                                        Button(
                                            id: cr_eye_add_active,
                                            label: tr! { "zh-Hans" => "+", "zh-Hant" => "+", "en" => "+", "ja" => "+", "ko" => "+" },
                                            height: 26,
                                            variant: sharp_toggle_on,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "+", "zh-Hant" => "+", "en" => "+", "ja" => "+", "ko" => "+" },
                                                font_size: 13,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } => app.update_color_range_selection(
                                            app.color_range_session.select_mode,
                                            ColorRangeEyedropperMode::Add,
                                            app.color_range_session.fuzziness,
                                            app.color_range_session.localized_clusters,
                                            app.color_range_session.localized_range,
                                            app.color_range_session.range_min,
                                            app.color_range_session.range_max,
                                            app.color_range_session.invert,
                                            app.color_range_session.preview_mode,
                                            app.color_range_session.thumb_view,
                                        )
                                    } else {
                                        Button(
                                            id: cr_eye_add,
                                            label: tr! { "zh-Hans" => "+", "zh-Hant" => "+", "en" => "+", "ja" => "+", "ko" => "+" },
                                            height: 26,
                                            variant: sharp_toggle_off,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "+", "zh-Hant" => "+", "en" => "+", "ja" => "+", "ko" => "+" },
                                                font_size: 13,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } => app.update_color_range_selection(
                                            app.color_range_session.select_mode,
                                            ColorRangeEyedropperMode::Add,
                                            app.color_range_session.fuzziness,
                                            app.color_range_session.localized_clusters,
                                            app.color_range_session.localized_range,
                                            app.color_range_session.range_min,
                                            app.color_range_session.range_max,
                                            app.color_range_session.invert,
                                            app.color_range_session.preview_mode,
                                            app.color_range_session.thumb_view,
                                        )
                                    }
                                }

                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "从取样中减去 (−)",
                                        "zh-Hant" => "從取樣中減去 (−)",
                                        "en" => "Subtract from Sample (−)",
                                        "ja" => "色を削除 (−)",
                                        "ko" => "샘플에서 빼기 (−)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在画布上点击或拖拽排除不需要的颜色（也可按住 Alt 直接点选画布）。",
                                        "zh-Hant" => "在畫布上點擊或拖曳排除不需要的顏色（也可按住 Alt 直接點選畫布）。",
                                        "en" => "Click or drag on the canvas to exclude colors (or hold Alt while clicking).",
                                        "ja" => "キャンバスをクリック/ドラッグして色を除外します（Alt 押下でも可）。",
                                        "ko" => "캔버스를 클릭하거나 드래그해 색상을 제외합니다(Alt+클릭 가능)."
                                    },
                                ) {
                                    if app.color_range_session.eyedropper_mode == ColorRangeEyedropperMode::Subtract {
                                        Button(
                                            id: cr_eye_sub_active,
                                            label: tr! { "zh-Hans" => "−", "zh-Hant" => "−", "en" => "−", "ja" => "−", "ko" => "−" },
                                            height: 26,
                                            variant: sharp_toggle_on,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "−", "zh-Hant" => "−", "en" => "−", "ja" => "−", "ko" => "−" },
                                                font_size: 13,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } => app.update_color_range_selection(
                                            app.color_range_session.select_mode,
                                            ColorRangeEyedropperMode::Subtract,
                                            app.color_range_session.fuzziness,
                                            app.color_range_session.localized_clusters,
                                            app.color_range_session.localized_range,
                                            app.color_range_session.range_min,
                                            app.color_range_session.range_max,
                                            app.color_range_session.invert,
                                            app.color_range_session.preview_mode,
                                            app.color_range_session.thumb_view,
                                        )
                                    } else {
                                        Button(
                                            id: cr_eye_sub,
                                            label: tr! { "zh-Hans" => "−", "zh-Hant" => "−", "en" => "−", "ja" => "−", "ko" => "−" },
                                            height: 26,
                                            variant: sharp_toggle_off,
                                        ) {
                                            Text(
                                                content: tr! { "zh-Hans" => "−", "zh-Hant" => "−", "en" => "−", "ja" => "−", "ko" => "−" },
                                                font_size: 13,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } => app.update_color_range_selection(
                                            app.color_range_session.select_mode,
                                            ColorRangeEyedropperMode::Subtract,
                                            app.color_range_session.fuzziness,
                                            app.color_range_session.localized_clusters,
                                            app.color_range_session.localized_range,
                                            app.color_range_session.range_min,
                                            app.color_range_session.range_max,
                                            app.color_range_session.invert,
                                            app.color_range_session.preview_mode,
                                            app.color_range_session.thumb_view,
                                        )
                                    }
                                }

                                Spacer
                                if app.color_range_session.active_sample_hex != "" {
                                    Text(
                                        content: app.color_range_session.active_sample_hex,
                                        style: code,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }

                            Switch(
                                id: cr_localized,
                                label: tr! {
                                    "zh-Hans" => "本地化颜色簇",
                                    "zh-Hant" => "本地化顏色叢集",
                                    "en" => "Localized Color Clusters",
                                    "ja" => "局所的な色クラスター",
                                    "ko" => "지역화된 색상 클러스터"
                                },
                                checked: app.color_range_session.localized_clusters,
                                style: checkbox,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )

                            if app.color_range_session.localized_clusters {
                                Slider(
                                    id: cr_loc_range,
                                    label: tr! { "zh-Hans" => "范围 (%)", "zh-Hant" => "範圍 (%)", "en" => "Range (%)", "ja" => "範囲 (%)", "ko" => "범위 (%)" },
                                    current: app.color_range_session.localized_range,
                                    continuous: true,
                                    min: 1,
                                    max: 100,
                                    step: 1,
                                ) => app.update_color_range_selection(
                                    app.color_range_session.select_mode,
                                    app.color_range_session.eyedropper_mode,
                                    app.color_range_session.fuzziness,
                                    app.color_range_session.localized_clusters,
                                    app.color_range_session.localized_range,
                                    app.color_range_session.range_min,
                                    app.color_range_session.range_max,
                                    app.color_range_session.invert,
                                    app.color_range_session.preview_mode,
                                    app.color_range_session.thumb_view,
                                )
                            }
                        }

                        // 3. Fuzziness & Tone Range sliders
                        if app.color_range_session.select_mode == ColorRangeSelectMode::SampledColors
                            || app.color_range_session.select_mode == ColorRangeSelectMode::SkinTones
                        {
                            Slider(
                                id: cr_fuzz_200,
                                label: tr! { "zh-Hans" => "颜色容差", "zh-Hant" => "顏色容差", "en" => "Fuzziness", "ja" => "許容量", "ko" => "허용량" },
                                current: app.color_range_session.fuzziness,
                                continuous: true,
                                min: 0,
                                max: 200,
                                step: 1,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                        }

                        if app.color_range_session.select_mode == ColorRangeSelectMode::Highlights
                            || app.color_range_session.select_mode == ColorRangeSelectMode::Midtones
                            || app.color_range_session.select_mode == ColorRangeSelectMode::Shadows
                        {
                            Slider(
                                id: cr_fuzz_100,
                                label: tr! { "zh-Hans" => "颜色容差", "zh-Hant" => "顏色容差", "en" => "Fuzziness", "ja" => "許容量", "ko" => "허용량" },
                                current: app.color_range_session.fuzziness,
                                continuous: true,
                                min: 0,
                                max: 100,
                                step: 1,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                        }

                        if app.color_range_session.select_mode == ColorRangeSelectMode::Highlights {
                            Slider(
                                id: cr_hi_range,
                                label: tr! { "zh-Hans" => "范围", "zh-Hant" => "範圍", "en" => "Range", "ja" => "範囲", "ko" => "범위" },
                                current: app.color_range_session.range_min,
                                continuous: true,
                                min: 0,
                                max: 255,
                                step: 1,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                        }

                        if app.color_range_session.select_mode == ColorRangeSelectMode::Shadows {
                            Slider(
                                id: cr_sh_range,
                                label: tr! { "zh-Hans" => "范围", "zh-Hant" => "範圍", "en" => "Range", "ja" => "範囲", "ko" => "범위" },
                                current: app.color_range_session.range_max,
                                continuous: true,
                                min: 0,
                                max: 255,
                                step: 1,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                        }

                        if app.color_range_session.select_mode == ColorRangeSelectMode::Midtones {
                            Slider(
                                id: cr_mid_min,
                                label: tr! { "zh-Hans" => "下限", "zh-Hant" => "下限", "en" => "Low", "ja" => "下限", "ko" => "하한" },
                                current: app.color_range_session.range_min,
                                continuous: true,
                                min: 0,
                                max: 255,
                                step: 1,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                            Slider(
                                id: cr_mid_max,
                                label: tr! { "zh-Hans" => "上限", "zh-Hant" => "上限", "en" => "High", "ja" => "上限", "ko" => "상한" },
                                current: app.color_range_session.range_max,
                                continuous: true,
                                min: 0,
                                max: 255,
                                step: 1,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                        }

                        // 4. Live grayscale / image thumbnail preview
                        Stack(height: 152, variant: brush_preview_stage) {
                            pixel_image_view(
                                source: app.color_range_session.preview_url,
                                checker: false,
                                checker_cell: 6,
                            )
                        }

                        // 5. Thumbnail view switch + Invert
                        Row(gap: 8, align: center) {
                            Picker(
                                id: cr_thumb_view,
                                label: tr! { "zh-Hans" => "预览图", "zh-Hant" => "預覽圖", "en" => "Preview", "ja" => "プレビュー", "ko" => "미리보기" },
                                selected: app.color_range_session.thumb_view,
                                style: segmented,
                                label_hidden: true,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                            Spacer
                            Switch(
                                id: cr_invert,
                                label: tr! { "zh-Hans" => "反相", "zh-Hant" => "反相", "en" => "Invert", "ja" => "反転", "ko" => "반전" },
                                checked: app.color_range_session.invert,
                                style: checkbox,
                            ) => app.update_color_range_selection(
                                app.color_range_session.select_mode,
                                app.color_range_session.eyedropper_mode,
                                app.color_range_session.fuzziness,
                                app.color_range_session.localized_clusters,
                                app.color_range_session.localized_range,
                                app.color_range_session.range_min,
                                app.color_range_session.range_max,
                                app.color_range_session.invert,
                                app.color_range_session.preview_mode,
                                app.color_range_session.thumb_view,
                            )
                        }

                        // 6. Canvas Selection Preview mode (None / Grayscale / Black Matte / White Matte / Quick Mask)
                        Picker(
                            id: cr_preview_mode,
                            label: tr! { "zh-Hans" => "选区预览", "zh-Hant" => "選區預覽", "en" => "Selection Preview", "ja" => "選択範囲のプレビュー", "ko" => "선택 영역 미리보기" },
                            selected: app.color_range_session.preview_mode,
                            style: menu,
                        ) => app.update_color_range_selection(
                            app.color_range_session.select_mode,
                            app.color_range_session.eyedropper_mode,
                            app.color_range_session.fuzziness,
                            app.color_range_session.localized_clusters,
                            app.color_range_session.localized_range,
                            app.color_range_session.range_min,
                            app.color_range_session.range_max,
                            app.color_range_session.invert,
                            app.color_range_session.preview_mode,
                            app.color_range_session.thumb_view,
                        )
                    }
                }
            }
        }
    }
}
