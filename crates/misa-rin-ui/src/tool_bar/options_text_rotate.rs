//! Inline tool options and popovers for Rotate View and Text tools.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, DialogKind};

/// Rotate View inline precision scrub control (-180°..=180°, zero snapback) + 0° reset.
#[component]
pub fn rotate_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_view_rotation_active {
                Watch(value: app.view.rotation_deg) => draft.scrub_view_rotation.set(app.view.rotation_deg)
            }

            Row(gap: 8, align: center) {
                Stack(width: 112, height: 28) {
                    if draft.scrub_view_rotation_active {
                        Stack(variant: scrub_box_active, width: 112, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 112, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "视图旋转角度",
                            "zh-Hant" => "檢視旋轉角度",
                            "en" => "View Rotation Angle",
                            "ja" => "表示回転角度",
                            "ko" => "보기 회전 각도",
                        },
                        detail: tr! {
                            "zh-Hans" => "左右拖拽在 -180° 至 180° 间平滑旋转画布预览角度，不修改像素。",
                            "zh-Hant" => "左右拖曳在 -180° 至 180° 間平滑旋轉畫布預覽角度，不修改像素。",
                            "en" => "Drag horizontally to smoothly rotate the canvas view between -180° and 180° non-destructively.",
                            "ja" => "左右ドラッグでキャンバスの表示角度を -180° から 180° の間で滑らかに回転します。",
                            "ko" => "좌우 드래그로 -180°에서 180° 사이에서 캔버스 표시 각도를 부드럽게 회전합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_rot_deg,
                            label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                            value: draft.scrub_view_rotation,
                            min: -180,
                            max: 180,
                            axis: horizontal,
                            distance: 180,
                            continuous: true,
                            active: draft.scrub_view_rotation_active,
                        ) {
                            Row(gap: 4, padding_x: 8, padding_y: 0, width: 112, height: 26, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.view.rotation_deg_int },
                                    style: code,
                                    lines: 1,
                                )
                            }
                        } => app.set_view_rotation(draft.scrub_view_rotation)
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "重置旋转为 0°",
                        "zh-Hant" => "重設旋轉為 0°",
                        "en" => "Reset Rotation to 0°",
                        "ja" => "回転を 0° にリセット",
                        "ko" => "회전 각도 0° 초기화",
                    },
                    detail: tr! {
                        "zh-Hans" => "将画布视图旋转角度一键归零，恢复水平正向显示。",
                        "zh-Hant" => "將畫布檢視旋轉角度一鍵歸零，恢復水平正向顯示。",
                        "en" => "Reset the canvas view rotation back to upright 0° immediately.",
                        "ja" => "キャンバスの表示回転角度を 0° に戻し、水平表示へ復帰します。",
                        "ko" => "캔버스 보기 회전 각도를 즉시 0°로 되돌려 정방향으로 표시합니다.",
                    },
                ) {
                    Button(
                        id: rot_reset,
                        label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                        height: 26,
                        variant: sharp_btn,
                    ) => app.set_view_rotation(0.0)
                }
            }
        }
    }
}

/// Text tool Photoshop-grade inline typography bar:
/// Font selector, B/I/U/S style toggles, Font Size (6..=1000 + 8 presets),
/// Line Height (0.5..=3.0), Letter Spacing (-100..=200), Text Color swatch,
/// Alignment (Left/Center/Right), Orientation (Horizontal/Vertical), Antialias,
/// Stroke toggle + Stroke Color + Stroke Width (0.5..=20.0), Rotation Angle (-180..=180 + 0° reset),
/// and Cube 3D Art Text launcher.
#[component]
pub fn text_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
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

            Row(gap: 6, align: center) {
                // 1. Font Family Picker trigger
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选择字体",
                        "zh-Hant" => "選擇字體",
                        "en" => "Choose Font",
                        "ja" => "フォントを選択",
                        "ko" => "글꼴 선택",
                    },
                    detail: tr! {
                        "zh-Hans" => "打开字体选择器切换当前文本工具所使用的系统字族与样式。",
                        "zh-Hant" => "開啟字體選擇器切換目前文字工具所使用的系統字族與樣式。",
                        "en" => "Open the font picker to select any installed system typeface for the Text tool.",
                        "ja" => "フォントピッカーを開いてテキストツールで使用する書体を切り替えます。",
                        "ko" => "글꼴 선택기를 열어 텍스트 도구에서 사용할 시스템 서체를 변경합니다.",
                    },
                ) {
                    Button(
                        id: txt_font_btn,
                        label: app.text_tool.font_family,
                        icon: "assets/icons/tool_text.svg",
                        height: 26,
                        variant: sharp_btn,
                    ) => app.open_dialog(DialogKind::FontPicker)
                }

                // 2. Character style toggles (B / I / U / S)
                Stack(variant: topbar_ctrl_box, height: 28) {
                    Row(gap: 0, padding_x: 0, padding_y: 0, height: 26, align: center) {
                        if app.text_tool.bold {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "粗体",
                                    "zh-Hant" => "粗體",
                                    "en" => "Bold",
                                    "ja" => "太字",
                                    "ko" => "굵게",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换加粗字重（或仿粗体）。",
                                    "zh-Hant" => "切換加粗字重（或仿粗體）。",
                                    "en" => "Toggle bold weight (or faux bold).",
                                    "ja" => "太字（または擬似ボールド）を切り替えます。",
                                    "ko" => "굵게 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_bold_on,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    false,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "粗体",
                                    "zh-Hant" => "粗體",
                                    "en" => "Bold",
                                    "ja" => "太字",
                                    "ko" => "굵게",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换加粗字重（或仿粗体）。",
                                    "zh-Hant" => "切換加粗字重（或仿粗體）。",
                                    "en" => "Toggle bold weight (or faux bold).",
                                    "ja" => "太字（または擬似ボールド）を切り替えます。",
                                    "ko" => "굵게 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_bold_off,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    true,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        }
                        Divider
                        if app.text_tool.italic {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "斜体",
                                    "zh-Hant" => "斜體",
                                    "en" => "Italic",
                                    "ja" => "斜体",
                                    "ko" => "기울임꼴",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换斜体字形（或仿斜体）。",
                                    "zh-Hant" => "切換斜體字形（或仿斜體）。",
                                    "en" => "Toggle italic style (or faux italic).",
                                    "ja" => "斜体（または擬似イタリック）を切り替えます。",
                                    "ko" => "기울임꼴 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_italic_on,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    false,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "斜体",
                                    "zh-Hant" => "斜體",
                                    "en" => "Italic",
                                    "ja" => "斜体",
                                    "ko" => "기울임꼴",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换斜体字形（或仿斜体）。",
                                    "zh-Hant" => "切換斜體字形（或仿斜體）。",
                                    "en" => "Toggle italic style (or faux italic).",
                                    "ja" => "斜体（または擬似イタリック）を切り替えます。",
                                    "ko" => "기울임꼴 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_italic_off,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    true,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        }
                        Divider
                        if app.text_tool.underline {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "下划线",
                                    "zh-Hant" => "底線",
                                    "en" => "Underline",
                                    "ja" => "下線",
                                    "ko" => "밑줄",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消下划线。",
                                    "zh-Hant" => "為文字加入或取消底線。",
                                    "en" => "Toggle underline decoration on the text.",
                                    "ja" => "テキストの下線を切り替えます。",
                                    "ko" => "텍스트 밑줄을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_underline_on,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    false,
                                    app.text_tool.strikethrough,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "下划线",
                                    "zh-Hant" => "底線",
                                    "en" => "Underline",
                                    "ja" => "下線",
                                    "ko" => "밑줄",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消下划线。",
                                    "zh-Hant" => "為文字加入或取消底線。",
                                    "en" => "Toggle underline decoration on the text.",
                                    "ja" => "テキストの下線を切り替えます。",
                                    "ko" => "텍스트 밑줄을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_underline_off,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    true,
                                    app.text_tool.strikethrough,
                                )
                            }
                        }
                        Divider
                        if app.text_tool.strikethrough {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "删除线",
                                    "zh-Hant" => "刪除線",
                                    "en" => "Strikethrough",
                                    "ja" => "取り消し線",
                                    "ko" => "취소선",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消删除线。",
                                    "zh-Hant" => "為文字加入或取消刪除線。",
                                    "en" => "Toggle strikethrough decoration on the text.",
                                    "ja" => "テキストの取り消し線を切り替えます。",
                                    "ko" => "텍스트 취소선을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_strike_on,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    false,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "删除线",
                                    "zh-Hant" => "刪除線",
                                    "en" => "Strikethrough",
                                    "ja" => "取り消し線",
                                    "ko" => "취소선",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消删除线。",
                                    "zh-Hant" => "為文字加入或取消刪除線。",
                                    "en" => "Toggle strikethrough decoration on the text.",
                                    "ja" => "テキストの取り消し線を切り替えます。",
                                    "ko" => "텍스트 취소선을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_strike_off,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    true,
                                )
                            }
                        }
                    }
                }

                // 3. Font Size (6..=1000): scrubbable label + exact NumberInput + presets popover
                Stack(variant: topbar_ctrl_box, height: 28) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "字号大小",
                                "zh-Hant" => "字號大小",
                                "en" => "Font Size",
                                "ja" => "フォントサイズ",
                                "ko" => "글자 크기",
                            },
                            detail: tr! {
                                "zh-Hans" => "设置文字像素高度（6–1000），左右拖拽标签或输入精确数值调节。",
                                "zh-Hant" => "設定文字像素高度（6–1000），左右拖曳標籤或輸入精確數值調節。",
                                "en" => "Set text height in pixels (6–1000). Drag the label horizontally or enter an exact value.",
                                "ja" => "文字サイズを 6–1000 px で設定します。ラベルの左右ドラッグや直接入力で調整できます。",
                                "ko" => "텍스트 크기를 6–1000px로 설정합니다. 레이블을 좌우 드래그하거나 직접 입력하세요.",
                            },
                        ) {
                            Swipe(
                                id: scrub_txt_size,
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
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "字号数值",
                                "zh-Hant" => "字號數值",
                                "en" => "Font Size Value",
                                "ja" => "フォントサイズ数値",
                                "ko" => "글자 크기 수치",
                            },
                            detail: tr! {
                                "zh-Hans" => "直接输入或步进调整字号（6–1000 px），实时更新画布文字预览。",
                                "zh-Hant" => "直接輸入或步進調整字號（6–1000 px），即時更新畫布文字預覽。",
                                "en" => "Type or step the exact font size (6–1000 px) with live canvas preview.",
                                "ja" => "フォントサイズ（6–1000 px）を数値入力または増減ボタンで正確に指定します。",
                                "ko" => "글자 크기(6–1000 px)를 직접 입력하거나 증감 버튼으로 정확히 조절합니다.",
                            },
                        ) {
                            NumberInput(
                                id: top_txt_size,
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
                        }
                        Divider
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "常用字号预设",
                                "zh-Hant" => "常用字號預設",
                                "en" => "Font Size Presets",
                                "ja" => "定番サイズプリセット",
                                "ko" => "글자 크기 프리셋",
                            },
                            detail: tr! {
                                "zh-Hans" => "展开常用漫画对白与标题字号快捷预设，一键切换尺寸。",
                                "zh-Hant" => "展開常用漫畫對白與標題字號快捷預設，一鍵切換尺寸。",
                                "en" => "Open quick font size presets for dialogue and titles.",
                                "ja" => "漫画のセリフや見出しによく使うフォントサイズを素早く選択します。",
                                "ko" => "만화 대사와 제목에 자주 쓰는 글자 크기 프리셋을 엽니다.",
                            },
                        ) {
                            PopoverButton(
                                id: txt_size_pop_btn,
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
                }

                // 4. Text Fill Color swatch (synced with primary color)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "文字颜色",
                        "zh-Hant" => "文字顏色",
                        "en" => "Text Color",
                        "ja" => "文字色",
                        "ko" => "텍스트 색상",
                    },
                    detail: tr! {
                        "zh-Hans" => "直接选择文字填充色，实时同步当前前景色与画布文字预览。",
                        "zh-Hant" => "直接選擇文字填色，即時同步目前前景色與畫布文字預覽。",
                        "en" => "Pick the text fill color directly, synced live with the foreground color and canvas preview.",
                        "ja" => "文字の塗り色を設定し、描画色とキャンバスプレビューへリアルタイム反映します。",
                        "ko" => "텍스트 채우기 색상을 직접 선택해 전경색 및 캔버스 미리보기와 실시간 동기화합니다.",
                    },
                ) {
                    ColorPicker(
                        id: top_txt_color,
                        label: tr! { "zh-Hans" => "文字颜色", "zh-Hant" => "文字顏色", "en" => "Text Color", "ja" => "文字色", "ko" => "텍스트 색상" },
                        label_hidden: true,
                        width: 22,
                        height: 22,
                        corner: 1,
                        current: app.color.primary_argb,
                    ) => app.set_text_tool_color(app.color.primary_argb)
                }

                Divider

                // 5. Text Alignment (Left / Center / Right)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "文本对齐",
                        "zh-Hant" => "文字對齊",
                        "en" => "Text Alignment",
                        "ja" => "テキスト揃え",
                        "ko" => "텍스트 정렬",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换左对齐、居中或右对齐，控制多行对白与标题的版式重心。",
                        "zh-Hant" => "切換靠左、置中或靠右對齊，控制多行對白與標題的版式重心。",
                        "en" => "Switch between left, center, and right alignment for multi-line dialogue and titles.",
                        "ja" => "左揃え・中央揃え・右揃えを切り替え、複数行のレイアウトを整えます。",
                        "ko" => "왼쪽, 가운데, 오른쪽 정렬을 전환해 여러 줄 대사와 제목의 배치를 맞춥니다.",
                    },
                ) {
                    Picker(
                        id: top_txt_align,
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
                }

                // 6. Writing Orientation (Horizontal / Vertical)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "排版方向",
                        "zh-Hant" => "排版方向",
                        "en" => "Writing Direction",
                        "ja" => "文字方向",
                        "ko" => "글자 방향",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换横排与日式漫画竖排排版，适配不同漫画分镜对话框。",
                        "zh-Hant" => "切換橫排與日式漫畫豎排排版，適配不同漫畫分鏡對話框。",
                        "en" => "Switch between horizontal layout and traditional vertical manga lettering.",
                        "ja" => "横書きと漫画のフキダシに適した縦書き組版を切り替えます。",
                        "ko" => "가로쓰기와 만화 말풍선에 맞는 세로쓰기 조판 방향을 전환합니다.",
                    },
                ) {
                    Picker(
                        id: top_txt_orient,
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

                Divider

                // 7. Character & Paragraph Typography Popover (Line Height, Tracking, Rotation, AA, Stroke, 3D Text)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "排版与描边",
                        "zh-Hant" => "排版與描邊",
                        "en" => "Typography & Stroke",
                        "ja" => "文字組み・縁取り",
                        "ko" => "조판 및 외곽선",
                    },
                    detail: tr! {
                        "zh-Hans" => "展开调节行高、字距、旋转角度、抗锯齿、文字描边与 3D 艺术字。",
                        "zh-Hant" => "展開調節行高、字距、旋轉角度、抗鋸齒、文字描邊與 3D 藝術字。",
                        "en" => "Adjust line height, tracking, rotation, antialiasing, stroke, and 3D text.",
                        "ja" => "行間・字間・回転・アンチエイリアス・縁取り・3D テキストを設定します。",
                        "ko" => "줄 간격, 자간, 회전, 안티앨리어싱, 외곽선 및 3D 아트를 조절합니다.",
                    },
                ) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: txt_typo_pop_btn,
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
                                    id: txt_typo_badge_stroke,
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
                                    id: txt_typo_badge_rot,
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

                if app.features.plugins && app.plugins.has_menu_text {
                    ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                        if item.target_menu == "text" {
                            Button(
                                id: txt_plg_action,
                                label: item.label,
                                icon: "assets/icons/plugin.svg",
                                height: 26,
                                variant: sharp_btn,
                            ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                        }
                    }
                }
            }
        }
    }
}

/// Photoshop-style Character & Paragraph popover: Line Height, Tracking, Rotation, Antialias, Stroke, and Cube 3D Text.
#[component]
pub fn text_typography_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10, padding: 12, width: 272) {
            // Line Height (0.5..=3.0)
            Row(gap: 8, align: center) {
                Swipe(
                    id: scrub_txt_lh,
                    label: tr! { "zh-Hans" => "行高", "zh-Hant" => "行高", "en" => "Line Height", "ja" => "行間", "ko" => "줄 간격" },
                    value: draft.scrub_text_line_height,
                    min: 0.5,
                    max: 3,
                    axis: horizontal,
                    distance: 120,
                    continuous: true,
                    active: draft.scrub_text_line_height_active,
                ) {
                    OnCommit => app.commit_text_tool_style(
                        app.text_tool.font_size,
                        draft.scrub_text_line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "行高", "zh-Hant" => "行高", "en" => "Line Height", "ja" => "行間", "ko" => "줄 간격" },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                } => app.preview_text_tool_style(
                    app.text_tool.font_size,
                    draft.scrub_text_line_height,
                    app.text_tool.letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
                Spacer
                NumberInput(
                    id: top_txt_lh,
                    label: tr! { "zh-Hans" => "行高", "zh-Hant" => "行高", "en" => "Line Height", "ja" => "行間", "ko" => "줄 간격" },
                    label_hidden: true,
                    value: draft.scrub_text_line_height,
                    min: 0.5,
                    max: 3,
                    step: 0.05,
                    precision: 2,
                ) => app.set_text_tool_style(
                    app.text_tool.font_size,
                    draft.scrub_text_line_height,
                    app.text_tool.letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
            }

            // Letter Spacing (-100..=200)
            Row(gap: 8, align: center) {
                Swipe(
                    id: scrub_txt_ls,
                    label: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Tracking", "ja" => "字間", "ko" => "자간" },
                    value: draft.scrub_text_letter_spacing,
                    min: -100,
                    max: 200,
                    axis: horizontal,
                    distance: 160,
                    continuous: true,
                    active: draft.scrub_text_letter_spacing_active,
                ) {
                    OnCommit => app.commit_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        draft.scrub_text_letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Tracking", "ja" => "字間", "ko" => "자간" },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                } => app.preview_text_tool_style(
                    app.text_tool.font_size,
                    app.text_tool.line_height,
                    draft.scrub_text_letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
                Spacer
                NumberInput(
                    id: top_txt_ls,
                    label: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Tracking", "ja" => "字間", "ko" => "자간" },
                    label_hidden: true,
                    value: draft.scrub_text_letter_spacing,
                    min: -100,
                    max: 200,
                    step: 1,
                    precision: 0,
                ) => app.set_text_tool_style(
                    app.text_tool.font_size,
                    app.text_tool.line_height,
                    draft.scrub_text_letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
            }

            // Rotation Angle (-180..=180) + 0° reset
            Row(gap: 6, align: center) {
                Swipe(
                    id: scrub_txt_rot,
                    label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" },
                    value: draft.scrub_text_rotation,
                    min: -180,
                    max: 180,
                    axis: horizontal,
                    distance: 180,
                    continuous: true,
                    active: draft.scrub_text_rotation_active,
                ) {
                    OnCommit => app.commit_text_tool_rotation(draft.scrub_text_rotation)
                    Text(
                        content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                } => app.preview_text_tool_rotation(draft.scrub_text_rotation)
                Spacer
                NumberInput(
                    id: top_txt_rot,
                    label: tr! { "zh-Hans" => "旋转°", "zh-Hant" => "旋轉°", "en" => "Rot°", "ja" => "回転°", "ko" => "회전°" },
                    label_hidden: true,
                    value: draft.scrub_text_rotation,
                    min: -180,
                    max: 180,
                    step: 1,
                    precision: 1,
                ) => app.set_text_tool_rotation(draft.scrub_text_rotation)
                if app.text_tool.rotation_deg > 0.05 || app.text_tool.rotation_deg < -0.05 {
                    Button(
                        id: top_txt_rot_reset,
                        label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                        height: 24,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_text_tool_rotation(0.0)
                }
            }

            Divider

            // Antialias & Stroke toggles
            Row(gap: 12, align: center) {
                Switch(
                    id: top_txt_aa,
                    label: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" },
                    checked: app.text_tool.antialias,
                    style: checkbox,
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
                Spacer
                Switch(
                    id: top_txt_stroke,
                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁取り", "ko" => "외곽선" },
                    checked: app.text_tool.stroke_enabled,
                    style: checkbox,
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

            if app.text_tool.stroke_enabled {
                Row(gap: 8, align: center) {
                    ColorPicker(
                        id: top_txt_stroke_color,
                        label: tr! { "zh-Hans" => "描边色", "zh-Hant" => "描邊色", "en" => "Stroke Color", "ja" => "縁色", "ko" => "외곽선 색" },
                        label_hidden: true,
                        width: 24,
                        height: 24,
                        corner: 2,
                        current: app.text_tool.stroke_color_argb,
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
                    Swipe(
                        id: scrub_txt_sw,
                        label: tr! { "zh-Hans" => "描边宽", "zh-Hant" => "描邊寬", "en" => "Width", "ja" => "縁幅", "ko" => "두께" },
                        value: draft.scrub_text_stroke_width,
                        min: 0.5,
                        max: 20,
                        axis: horizontal,
                        distance: 120,
                        continuous: true,
                        active: draft.scrub_text_stroke_width_active,
                    ) {
                        OnCommit => app.commit_text_tool_style(
                            app.text_tool.font_size,
                            app.text_tool.line_height,
                            app.text_tool.letter_spacing,
                            app.text_tool.align,
                            app.text_tool.orientation,
                            app.text_tool.antialias,
                            app.text_tool.stroke_enabled,
                            app.text_tool.stroke_color_argb,
                            draft.scrub_text_stroke_width,
                        )
                        Text(
                            content: tr! { "zh-Hans" => "描边宽", "zh-Hant" => "描邊寬", "en" => "Width", "ja" => "縁幅", "ko" => "두께" },
                            style: caption,
                            emphasis: secondary,
                            lines: 1,
                        )
                    } => app.preview_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        draft.scrub_text_stroke_width,
                    )
                    Spacer
                    NumberInput(
                        id: top_txt_stroke_w,
                        label: tr! { "zh-Hans" => "描边宽", "zh-Hant" => "描邊寬", "en" => "Width", "ja" => "縁幅", "ko" => "두께" },
                        label_hidden: true,
                        value: draft.scrub_text_stroke_width,
                        min: 0.5,
                        max: 20,
                        step: 0.5,
                        precision: 1,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        draft.scrub_text_stroke_width,
                    )
                }
            }
        }
    }
}

/// Text font size numeric entry and quick manga lettering presets.
#[component]
pub fn text_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: txt_sz_exact,
                label: tr! { "zh-Hans" => "字号 (px)", "zh-Hant" => "字號 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.text_size_input,
                min: 6,
                max: 1000,
                step: 1,
                precision: 0,
            ) => app.set_text_tool_style(
                draft.text_size_input,
                app.text_tool.line_height,
                app.text_tool.letter_spacing,
                app.text_tool.align,
                app.text_tool.orientation,
                app.text_tool.antialias,
                app.text_tool.stroke_enabled,
                app.text_tool.stroke_color_argb,
                app.text_tool.stroke_width,
            )

            Row(gap: 4, align: center) {
                Button(id: txt_pre_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(12.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_18, label: tr! { "zh-Hans" => "18", "zh-Hant" => "18", "en" => "18", "ja" => "18", "ko" => "18" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "18", "zh-Hant" => "18", "en" => "18", "ja" => "18", "ko" => "18" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(18.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(24.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_36, label: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(36.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
            }
            Row(gap: 4, align: center) {
                Button(id: txt_pre_48, label: tr! { "zh-Hans" => "48", "zh-Hant" => "48", "en" => "48", "ja" => "48", "ko" => "48" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "48", "zh-Hant" => "48", "en" => "48", "ja" => "48", "ko" => "48" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(48.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_72, label: tr! { "zh-Hans" => "72", "zh-Hant" => "72", "en" => "72", "ja" => "72", "ko" => "72" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "72", "zh-Hant" => "72", "en" => "72", "ja" => "72", "ko" => "72" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(72.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(120.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_200, label: tr! { "zh-Hans" => "200", "zh-Hant" => "200", "en" => "200", "ja" => "200", "ko" => "200" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "200", "zh-Hant" => "200", "en" => "200", "ja" => "200", "ko" => "200" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(200.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
            }
        }
    }
}
