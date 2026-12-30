//! Inline tool options and popovers for Shape, Pen, Eraser, Spray, Smudge, and Liquify tools.

use super::{
    scrub_tick_track, scrub_tick_track_int, scrub_tick_track_int_props, scrub_tick_track_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool, StrokeSliderRange};

/// Keep the existing streamline CLI path. The two switches share a face but bind independently.
#[component]
pub fn streamline_switch(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 242, height: 28) {
            NativeView(
                id: streamline_button,
                label: tr! { "zh-Hans" => "流线与虚拟压感", "zh-Hant" => "流線與虛擬筆壓", "en" => "Streamline and Virtual Pressure", "ja" => "流線補正と仮想筆圧", "ko" => "스트림라인 및 가상 필압" },
                gtk: "../native/streamline_button.gtk.rs",
                gpui: "../native/streamline_button.gpui.rs",
                qt: "../native/streamline_button.qt.cpp",
                web: "../native/streamline_button.web.js",
                swiftui: "../native/streamline_button.swiftui.swift",
                winui3: "../native/streamline_button.winui3.cpp",
                compose: "../native/streamline_button.compose.kt",
            ) {
                NativeBool(
                    id: pen_streamline,
                    label: tr! { "zh-Hans" => "笔触流线", "zh-Hant" => "筆觸流線", "en" => "Stroke Streamline", "ja" => "ストロークの流線補正", "ko" => "획 스트림라인" },
                    checked: app.brush_options.streamline_enabled,
                ) => app.set_streamline_enabled(app.brush_options.streamline_enabled)
                NativeBool(
                    id: virtual_pressure,
                    label: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                    checked: app.brush_options.simulate_pressure,
                ) => app.set_simulate_pressure(app.brush_options.simulate_pressure)
                NativeText(name: pressure_caption, content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" })
                NativeText(name: pressure_hint, content: tr! {
                    "zh-Hans" => "用鼠标或手指绘画时，根据移动速度和停留时间估算笔压。停留越久笔压越重。数位笔仍使用自身压感。",
                    "zh-Hant" => "用滑鼠或手指繪畫時，依移動速度和停留時間估算筆壓。停留越久筆壓越重。數位筆仍使用自身筆壓。",
                    "en" => "Estimate pressure from mouse or finger speed and contact time. Pause to press harder. A stylus keeps its own pressure.",
                    "ja" => "マウスや指の移動速度と停止時間から筆圧を推定します。長く止めるほど筆圧が強くなります。ペンでは実際の筆圧を使います。",
                    "ko" => "마우스나 손가락의 이동 속도와 머무는 시간으로 필압을 추정합니다. 오래 멈출수록 필압이 강해집니다. 펜은 자체 필압을 사용합니다.",
                })
                NativeText(name: caption, content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Flow", "ja" => "流線", "ko" => "유선" })
                NativeText(name: on_text, content: tr! { "zh-Hans" => "开", "zh-Hant" => "開", "en" => "On", "ja" => "入", "ko" => "켬" })
                NativeText(name: off_text, content: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "切", "ko" => "끔" })
                NativeText(name: hint, content: tr! {
                    "zh-Hans" => "实时平滑笔迹。运笔时预测笔尖位置，停笔时预测收回。",
                    "zh-Hant" => "即時平滑筆跡。運筆時預測筆尖位置，停筆時收回預測。",
                    "en" => "Smooths strokes in real time. Predicts the pen tip as you draw and retracts the prediction when you stop.",
                    "ja" => "筆跡をリアルタイムで滑らかにします。描画中はペン先を予測し、止めると予測を引き戻します。",
                    "ko" => "획을 실시간으로 부드럽게 합니다. 그리는 동안 펜 끝 위치를 예측하고 멈추면 예측을 거둡니다.",
                })
            }
        }
    }
}

/// Single tapered-stroke pressure switch for SelectionPen, matching `streamline_switch`'s face.
#[component]
pub fn selection_pen_pressure_switch(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 124, height: 28) {
            NativeView(
                id: pressure_toggle_button,
                label: tr! {
                    "zh-Hans" => "选区笔压感",
                    "zh-Hant" => "選區筆筆壓",
                    "en" => "Selection Pen Pressure",
                    "ja" => "選択ペン筆圧",
                    "ko" => "선택 펜 필압",
                },
                gtk: "../native/pressure_toggle_button.gtk.rs",
                gpui: "../native/pressure_toggle_button.gpui.rs",
                qt: "../native/pressure_toggle_button.qt.cpp",
                web: "../native/pressure_toggle_button.web.js",
                swiftui: "../native/pressure_toggle_button.swiftui.swift",
                winui3: "../native/pressure_toggle_button.winui3.cpp",
                compose: "../native/pressure_toggle_button.compose.kt",
            ) {
                NativeBool(
                    id: pressure_enabled,
                    label: tr! {
                        "zh-Hans" => "选区笔压感",
                        "zh-Hant" => "選區筆筆壓",
                        "en" => "Selection Pen Pressure",
                        "ja" => "選択ペン筆圧",
                        "ko" => "선택 펜 필압",
                    },
                    checked: app.brush_options.selection_pen_pressure_enabled,
                ) => app.set_selection_pen_pressure_enabled(app.brush_options.selection_pen_pressure_enabled)
                NativeText(
                    name: caption,
                    content: tr! {
                        "zh-Hans" => "压感",
                        "zh-Hant" => "筆壓",
                        "en" => "Pressure",
                        "ja" => "筆圧",
                        "ko" => "필압",
                    },
                )
                NativeText(
                    name: on_text,
                    content: tr! {
                        "zh-Hans" => "开",
                        "zh-Hant" => "開",
                        "en" => "On",
                        "ja" => "入",
                        "ko" => "켬",
                    },
                )
                NativeText(
                    name: off_text,
                    content: tr! {
                        "zh-Hans" => "关",
                        "zh-Hant" => "關",
                        "en" => "Off",
                        "ja" => "切",
                        "ko" => "끔",
                    },
                )
                NativeText(
                    name: hint,
                    content: tr! {
                        "zh-Hans" => "开启后按压感动态调节选区笔粗细；关闭后保持固定尺寸。",
                        "zh-Hant" => "開啟後依筆壓動態調節選區筆粗細；關閉後保持固定尺寸。",
                        "en" => "Dynamically adjust Selection Pen diameter by pen pressure; turn off for a fixed size.",
                        "ja" => "オンにすると筆圧に応じて選択ペンの太さを変化させます。オフでは固定サイズになります。",
                        "ko" => "켜면 필압에 따라 선택 펜 굵기를 동적으로 조절하며, 끄면 고정 크기를 유지합니다.",
                    },
                )
            }
        }
    }
}

/// Single translucent selection mask switch for Lasso, matching `streamline_switch`'s face.
#[component]
pub fn lasso_mask_switch(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 112, height: 28) {
            NativeView(
                id: lasso_mask_button,
                label: tr! {
                    "zh-Hans" => "套索遮罩",
                    "zh-Hant" => "套索遮罩",
                    "en" => "Lasso Mask",
                    "ja" => "投げ縄マスク",
                    "ko" => "올가미 마스크",
                },
                gtk: "../native/lasso_mask_button.gtk.rs",
                gpui: "../native/lasso_mask_button.gpui.rs",
                qt: "../native/lasso_mask_button.qt.cpp",
                web: "../native/lasso_mask_button.web.js",
                swiftui: "../native/lasso_mask_button.swiftui.swift",
                winui3: "../native/lasso_mask_button.winui3.cpp",
                compose: "../native/lasso_mask_button.compose.kt",
            ) {
                NativeBool(
                    id: mask_enabled,
                    label: tr! {
                        "zh-Hans" => "套索遮罩",
                        "zh-Hant" => "套索遮罩",
                        "en" => "Lasso Mask",
                        "ja" => "投げ縄マスク",
                        "ko" => "올가미 마스크",
                    },
                    checked: app.brush_options.lasso_mask_enabled,
                ) => app.set_lasso_mask_enabled(app.brush_options.lasso_mask_enabled)
                NativeText(
                    name: caption,
                    content: tr! {
                        "zh-Hans" => "遮罩",
                        "zh-Hant" => "遮罩",
                        "en" => "Mask",
                        "ja" => "マスク",
                        "ko" => "마스크",
                    },
                )
                NativeText(
                    name: on_text,
                    content: tr! {
                        "zh-Hans" => "开",
                        "zh-Hant" => "開",
                        "en" => "On",
                        "ja" => "入",
                        "ko" => "켬",
                    },
                )
                NativeText(
                    name: off_text,
                    content: tr! {
                        "zh-Hans" => "关",
                        "zh-Hant" => "關",
                        "en" => "Off",
                        "ja" => "切",
                        "ko" => "끔",
                    },
                )
                NativeText(
                    name: hint,
                    content: tr! {
                        "zh-Hans" => "开启后套索选区显示半透明紫色遮罩；关闭后仅显示蚂蚁线。",
                        "zh-Hant" => "開啟後套索選區顯示半透明紫色遮罩；關閉後僅顯示螞蟻線。",
                        "en" => "Show a translucent purple mask overlay for Lasso selections; turn off for marching ants only.",
                        "ja" => "オンにすると投げ縄選択に半透明の紫マスクを表示します。オフでは点線のみ表示します。",
                        "ko" => "켜면 올가미 선택 영역에 반투명 보라색 마스크를 표시하고, 끄면 점선만 표시합니다.",
                    },
                )
            }
        }
    }
}

/// The active highlight and draft synchronization are local to the slider.
/// Keep pointer down/up from invalidating the surrounding tool options.
#[component]
pub fn brush_size_background(
    app: misarin::Client,
    tool: CanvasTool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack {
            if tool == CanvasTool::Pen {
                if draft.scrub_pen_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_pen_size.set(app.brush_size_display.pos)
                }
                if !draft.pen_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.pen_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Eraser || tool == CanvasTool::IntersectEraser {
                if draft.scrub_eraser_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_eraser_size.set(app.brush_size_display.pos)
                }
                if !draft.eraser_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.eraser_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Spray {
                if draft.scrub_spray_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_spray_size.set(app.brush_size_display.pos)
                }
                if !draft.spray_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.spray_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Scatter {
                if draft.scrub_scatter_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_scatter_size.set(app.brush_size_display.pos)
                }
                if !draft.scatter_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.scatter_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Smudge {
                if draft.scrub_smudge_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_smudge_size.set(app.brush_size_display.pos)
                }
            } else if tool == CanvasTool::Grab {
                if draft.scrub_grab_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_grab_size.set(app.brush_size_display.pos)
                }
            } else if tool == CanvasTool::Liquify {
                if draft.scrub_liquify_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_liquify_size.set(app.brush_size_display.pos)
                }
            } else if tool == CanvasTool::SelectionPen {
                if draft.scrub_sel_pen_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_sel_pen_size.set(app.brush_size_display.pos)
                }
            }
        }
    }
}

/// The displayed label and needle always come from the same frame.
#[component]
pub fn brush_size_readout(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 106, height: 26, align: center) {
            Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Text(
                    content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.brush_size_display.label },
                    style: code,
                    lines: 1,
                )
            }
            scrub_tick_track(pos: app.brush_size_display.pos)
        }
    }
}

/// Shape tool inline controls: shape variant, solid fill toggle, brush size scrub track,
/// and virtual pressure toggle (when enabled in feature settings).
#[component]
pub fn shape_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 8, align: center) {
            Tooltip(
                content: tr! {
                    "zh-Hans" => "形状类型",
                    "zh-Hant" => "形狀類型",
                    "en" => "Shape Type",
                    "ja" => "図形タイプ",
                    "ko" => "도형 유형",
                },
                detail: tr! {
                    "zh-Hans" => "选择要绘制的几何图形，支持矩形、椭圆、三角形与直线段。",
                    "zh-Hant" => "選擇要繪製的幾何圖形，支援矩形、橢圓、三角形與直線段。",
                    "en" => "Choose the geometric shape to draw: rectangle, ellipse, triangle, or line.",
                    "ja" => "描画する図形を矩形・楕円・三角形・直線から選択します。",
                    "ko" => "사각형, 타원, 삼각형, 직선 중 그릴 기하 도형을 선택합니다.",
                },
            ) {
                Picker(
                    id: shape_var,
                    label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                    selected: app.tools.shape_variant,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            }

            Tooltip(
                content: tr! {
                    "zh-Hans" => "绘制起点",
                    "zh-Hant" => "繪製起點",
                    "en" => "Draw Origin",
                    "ja" => "描画基準点",
                    "ko" => "그리기 기준점",
                },
                detail: tr! {
                    "zh-Hans" => "选择拖拽起始锚点：从左上角拉出，或以落笔处为中心向四周展开。",
                    "zh-Hant" => "選擇拖曳起始錨點：從左上角拉出，或以落筆處為中心向四周展開。",
                    "en" => "Choose where dragging anchors the shape: from the top-left corner or outward from the center.",
                    "ja" => "ドラッグ開始位置を左上基準にするか、中心から広げるかを選択します。",
                    "ko" => "드래그 시작점을 왼쪽 위 모서리로 할지 중심에서 펼칠지 선택합니다.",
                },
            ) {
                Picker(
                    id: shape_origin,
                    label: tr! { "zh-Hans" => "绘制起点", "zh-Hant" => "繪製起點", "en" => "Draw Origin", "ja" => "描画基準点", "ko" => "그리기 기준점" },
                    selected: app.tools.shape_origin,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_shape_origin(app.tools.shape_origin)
            }

            Tooltip(
                content: tr! {
                    "zh-Hans" => "实心填充",
                    "zh-Hant" => "實心填滿",
                    "en" => "Solid Fill",
                    "ja" => "塗りつぶし",
                    "ko" => "단색 채우기",
                },
                detail: tr! {
                    "zh-Hans" => "开启后直接绘制实心填充色块，关闭则仅绘制空心几何轮廓。",
                    "zh-Hant" => "開啟後直接繪製實心填滿色塊，關閉則僅繪製空心幾何輪廓。",
                    "en" => "Draw a solid filled shape when enabled, or a hollow outline when disabled.",
                    "ja" => "オンで塗りつぶした図形を描画し、オフで輪郭線のみ描画します。",
                    "ko" => "켜면 내부가 채워진 도형을 그리고, 끄면 윤곽선만 그립니다.",
                },
            ) {
                Switch(
                    id: shape_fill,
                    label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Filled", "ja" => "塗りつぶし", "ko" => "채우기" },
                    checked: app.tools.shape_filled,
                    style: checkbox,
                ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            }

            // Brush size precision scrub track + numeric/preset popover
            Stack(width: 126, height: 28) {
                brush_size_background(app: app, tool: CanvasTool::Pen)
                Row(gap: 0, width: 126, height: 28, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "画笔尺寸",
                            "zh-Hant" => "畫筆尺寸",
                            "en" => "Brush Size",
                            "ja" => "ブラシサイズ",
                            "ko" => "브러시 크기",
                        },
                        detail: tr! {
                            "zh-Hans" => "设置形状描边的像素直径，左右拖拽或滚动滚轮精细调节。",
                            "zh-Hant" => "設定形狀描邊的像素直徑，左右拖曳或滾動滾輪精細調節。",
                            "en" => "Set the pixel diameter of shape strokes. Drag horizontally or scroll to adjust.",
                            "ja" => "図形の輪郭線のピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                            "ko" => "도형 윤곽선의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: shape_scrub_pen_sz,
                            label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            value: draft.scrub_pen_size,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_pen_size_active,
                        ) {
                            OnCommit => app.set_pen_size_pos(draft.scrub_pen_size)
                            Stack(width: 106, height: 28) {
                                WheelUp => app.step_pen_size(1.0)
                                WheelDown => app.step_pen_size(-1.0)
                                brush_size_readout(app: app)
                            }
                        } => app.preview_brush_size_pos(CanvasTool::Pen, draft.scrub_pen_size)
                    }
                    Divider
                    Stack(width: 19, height: 26, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "尺寸预设与量程",
                                "zh-Hant" => "尺寸預設與量程",
                                "en" => "Size Presets & Range",
                                "ja" => "サイズプリセットと範囲",
                                "ko" => "크기 프리셋 및 범위",
                            },
                            detail: tr! {
                                "zh-Hans" => "展开精确数值输入、常用笔刷尺寸预设与 4 档滑块量程切换。",
                                "zh-Hant" => "展開精確數值輸入、常用筆刷尺寸預設與 4 檔滑桿量程切換。",
                                "en" => "Open exact numeric entry, quick brush size presets, and 4 slider range tiers.",
                                "ja" => "数値直接入力・定番サイズプリセット・4 段階のスライダー範囲を切り替えます。",
                                "ko" => "정확한 수치 입력, 자주 쓰는 크기 프리셋, 4단계 슬라이더 범위를 엽니다.",
                            },
                        ) {
                            PopoverButton(
                                id: shape_pen_size_pop_btn,
                                icon: "chevron.down",
                                font_size: 9,
                                label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                height: 19,
                                prominence: plain,
                                placement: below,
                                presented: draft.pen_size_pop_open,
                            ) {
                                pen_size_popover(app: app)
                            }
                        }
                    }
                }
            }

            if app.features.virtual_pressure {
                Tooltip(
                    content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                    detail: tr! {
                        "zh-Hans" => "开启后形状描边起止两端自动收尖并应用笔刷压感动力学；关闭则保持均匀线宽。",
                        "zh-Hant" => "開啟後形狀描邊起止兩端自動收尖並套用筆刷筆壓動力學；關閉則保持均勻線寬。",
                        "en" => "Taper shape stroke ends with virtual pressure and brush dynamics; turn off for uniform stroke width.",
                        "ja" => "オンにすると図形輪郭の両端に仮想筆圧とブラシダイナミクスを適用します。オフでは均一な線幅になります。",
                        "ko" => "켜면 도형 윤곽선 양끝에 가상 필압과 브러시 다이내믹스를 적용하며, 끄면 균일한 선 굵기를 유지합니다.",
                    },
                ) {
                    Stack(variant: view_group_frame, height: 28) {
                        if app.brush_options.simulate_pressure {
                            Button(
                                id: shape_vpress_on,
                                label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                height: 26,
                                variant: view_toggle_active,
                            ) => app.set_simulate_pressure(false)
                        } else {
                            Button(
                                id: shape_vpress_off,
                                label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                height: 26,
                                prominence: plain,
                                variant: view_toggle_idle,
                            ) => app.set_simulate_pressure(true)
                        }
                    }
                }
            }
        }
    }
}

/// Pen / PerspectivePen / CurvePen inline precision controls.
#[component]
pub fn pen_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_stabilizer_active {
                Watch(value: app.brush_options.stabilizer_strength) => draft.scrub_stabilizer.set(app.brush_options.stabilizer_strength)
            }

            Row(gap: 6, align: center) {
                // 1. Pen Size precision scrub track + unified range/numeric popover trigger
                Stack(width: 126, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Pen)
                    Row(gap: 0, width: 126, height: 28, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "画笔尺寸",
                                "zh-Hant" => "畫筆尺寸",
                                "en" => "Brush Size",
                                "ja" => "ブラシサイズ",
                                "ko" => "브러시 크기",
                            },
                            detail: tr! {
                                "zh-Hans" => "设置当前笔刷的像素直径，左右拖拽或滚动滚轮精细调节。",
                                "zh-Hant" => "設定目前筆刷的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                "en" => "Set the pixel diameter of the active brush. Drag horizontally or scroll to adjust.",
                                "ja" => "現在のブラシのピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                "ko" => "현재 브러시의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                            },
                        ) {
                            Swipe(
                                id: scrub_pen_sz,
                                label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_pen_size,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_pen_size_active,
                            ) {
                                OnCommit => app.set_pen_size_pos(draft.scrub_pen_size)
                                Stack(width: 106, height: 28) {
                                    WheelUp => app.step_pen_size(1.0)
                                    WheelDown => app.step_pen_size(-1.0)
                                    brush_size_readout(app: app)
                                }
                            } => app.preview_brush_size_pos(CanvasTool::Pen, draft.scrub_pen_size)
                        }
                        Divider
                        Stack(width: 19, height: 26, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "尺寸预设与量程",
                                    "zh-Hant" => "尺寸預設與量程",
                                    "en" => "Size Presets & Range",
                                    "ja" => "サイズプリセットと範囲",
                                    "ko" => "크기 프리셋 및 범위",
                                },
                                detail: tr! {
                                    "zh-Hans" => "展开精确数值输入、常用笔刷尺寸预设与 4 档滑块量程切换。",
                                    "zh-Hant" => "展開精確數值輸入、常用筆刷尺寸預設與 4 檔滑桿量程切換。",
                                    "en" => "Open exact numeric entry, quick brush size presets, and 4 slider range tiers.",
                                    "ja" => "数値直接入力・定番サイズプリセット・4 段階のスライダー範囲を切り替えます。",
                                    "ko" => "정확한 수치 입력, 자주 쓰는 크기 프리셋, 4단계 슬라이더 범위를 엽니다.",
                                },
                            ) {
                                PopoverButton(
                                    id: pen_size_pop_btn,
                                    icon: "chevron.down",
                                    font_size: 9,
                                    label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                    height: 19,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.pen_size_pop_open,
                                ) {
                                    pen_size_popover(app: app)
                                }
                            }
                        }
                    }
                }

                // 2. Drag in integer percentages. 25 wheel steps span 0–100%.
                Stack(width: 106, height: 28) {
                    if draft.scrub_stabilizer_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "手抖修正（防抖）",
                            "zh-Hant" => "手抖修正（防手震）",
                            "en" => "Stabilizer",
                            "ja" => "手ブレ補正",
                            "ko" => "손떨림 보정",
                        },
                        detail: tr! {
                            "zh-Hans" => "平滑笔迹，减轻手抖。左右拖动微调，滚轮每格调整 4 个百分点。",
                            "zh-Hant" => "平滑筆跡，減輕手震。左右拖曳微調，滾輪每格調整 4 個百分點。",
                            "en" => "Steady your lines. Drag to fine-tune or scroll by 4 percentage points per step.",
                            "ja" => "手ブレを補正します。左右にドラッグして微調整するか、ホイールで 4% ずつ調整できます。",
                            "ko" => "손떨림을 줄입니다. 좌우로 끌어 미세 조절하거나 휠을 한 칸씩 돌려 4%p씩 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: scrub_pen_stab,
                            label: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stab", "ja" => "手ブレ", "ko" => "보정" },
                            value: draft.scrub_stabilizer,
                            min: 0,
                            max: 1,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_stabilizer_active,
                        ) {
                            Stack(width: 106, height: 28) {
                                WheelUp => app.step_stabilizer(4.0)
                                WheelDown => app.step_stabilizer(-4.0)
                                Column(gap: 0, width: 106, height: 26, align: center) {
                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                        Text(
                                            content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stab", "ja" => "手ブレ", "ko" => "보정" },
                                            style: caption,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.stabilizer_pct },
                                            style: code,
                                            lines: 1,
                                        )
                                    }
                                    scrub_tick_track_int(pos: app.brush_options.stabilizer_pct)
                                }
                            }
                        } => app.set_stabilizer_strength(draft.scrub_stabilizer)
                    }
                }

                if app.features.streamline && app.features.virtual_pressure {
                    streamline_switch(app: app)
                } else if app.features.streamline {
                    Tooltip(
                        content: tr! { "zh-Hans" => "笔触流线", "zh-Hant" => "筆觸流線", "en" => "Stroke Streamline", "ja" => "ストロークの流線補正", "ko" => "획 스트림라인" },
                        detail: tr! {
                            "zh-Hans" => "实时平滑笔迹。运笔时预测笔尖位置，停笔时预测收回。",
                            "zh-Hant" => "即時平滑筆跡。運筆時預測筆尖位置，停筆時收回預測。",
                            "en" => "Smooths strokes in real time. Predicts the pen tip as you draw and retracts the prediction when you stop.",
                            "ja" => "筆跡をリアルタイムで滑らかにします。描画中はペン先を予測し、止めると予測を引き戻します。",
                            "ko" => "획을 실시간으로 부드럽게 합니다. 그리는 동안 펜 끝 위치를 예측하고 멈추면 예측을 거둡니다.",
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.streamline_enabled {
                                Button(
                                    id: pen_streamline_only_on,
                                    label: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Flow On", "ja" => "流線 入", "ko" => "유선 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_streamline_enabled(false)
                            } else {
                                Button(
                                    id: pen_streamline_only_off,
                                    label: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_streamline_enabled(true)
                            }
                        }
                    }
                } else if app.features.virtual_pressure {
                    Tooltip(
                        content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                        detail: tr! {
                            "zh-Hans" => "用鼠标或手指绘画时，根据移动速度和停留时间估算笔压。停留越久笔压越重。数位笔仍使用自身压感。",
                            "zh-Hant" => "用滑鼠或手指繪畫時，依移動速度和停留時間估算筆壓。停留越久筆壓越重。數位筆仍使用自身筆壓。",
                            "en" => "Estimate pressure from mouse or finger speed and contact time. Pause to press harder. A stylus keeps its own pressure.",
                            "ja" => "マウスや指の移動速度と停止時間から筆圧を推定します。長く止めるほど筆圧が強くなります。ペンでは実際の筆圧を使います。",
                            "ko" => "마우스나 손가락의 이동 속도와 머무는 시간으로 필압을 추정합니다. 오래 멈출수록 필압이 강해집니다. 펜은 자체 필압을 사용합니다.",
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.simulate_pressure {
                                Button(
                                    id: pen_vpress_only_on,
                                    label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: pen_vpress_only_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }

                // Curve Brush anchor disconnect action (segments commit immediately on pointer-up)
                if app.canvas_controls.active_tool == CanvasTool::CurvePen {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "断开锚点",
                            "zh-Hant" => "斷開錨點",
                            "en" => "End Curve",
                            "ja" => "アンカー解除",
                            "ko" => "앵커 해제",
                        },
                        detail: tr! {
                            "zh-Hans" => "断开当前曲线笔锚点以重新起笔（也可双击、按 Esc 或 Cmd/Ctrl+点击）。",
                            "zh-Hant" => "斷開目前曲線筆錨點以重新起筆（也可雙擊、按 Esc 或 Cmd/Ctrl+點擊）。",
                            "en" => "Disconnect the current curve brush anchor to start a new curve (or double-click / press Esc / Cmd+Click).",
                            "ja" => "現在の曲線ブラシアンカーを解除して新しく描き始めます（ダブルクリック・Esc・Cmd/Ctrl+クリックでも可）。",
                            "ko" => "현재 곡선 브러시 앵커를 해제하고 새로 시작합니다(더블클릭, Esc 또는 Cmd/Ctrl+클릭 가능).",
                        },
                    ) {
                        Button(
                            id: curve_clear,
                            label: tr! { "zh-Hans" => "断开锚点", "zh-Hant" => "斷開錨點", "en" => "End Curve", "ja" => "アンカー解除", "ko" => "앵커 해제" },
                            height: 26,
                            enabled: app.canvas_controls.curve_point_count > 0,
                            variant: sharp_btn,
                        ) => app.curve_pen_clear()
                    }
                }
            }
        }
    }
}

/// Pen size numeric entry, quick presets (2/5/12/24/60 px), and 4 range tiers.
#[component]
pub fn pen_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: pen_sz_exact,
                label: tr! { "zh-Hans" => "尺寸 (px)", "zh-Hant" => "尺寸 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.pen_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_pen_size(draft.pen_size_input)

            Row(gap: 4, align: center) {
                Button(id: pen_pre_2, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, font_size: 12, lines: 1)
                } => app.set_pen_size(2.0)
                Button(id: pen_pre_5, label: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, font_size: 12, lines: 1)
                } => app.set_pen_size(5.0)
                Button(id: pen_pre_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                } => app.set_pen_size(12.0)
                Button(id: pen_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_pen_size(24.0)
                Button(id: pen_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_pen_size(60.0)
            }

            Divider

            Column(gap: 2) {
                if app.tools.pen_slider_range == StrokeSliderRange::Compact {
                    Button(id: pen_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Compact)
                } else {
                    Button(id: pen_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Compact)
                }
                if app.tools.pen_slider_range == StrokeSliderRange::Medium {
                    Button(id: pen_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Medium)
                } else {
                    Button(id: pen_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Medium)
                }
                if app.tools.pen_slider_range == StrokeSliderRange::Full {
                    Button(id: pen_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Full)
                } else {
                    Button(id: pen_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Full)
                }
                if app.tools.pen_slider_range == StrokeSliderRange::Huge {
                    Button(id: pen_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Huge)
                } else {
                    Button(id: pen_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Huge)
                }
            }
        }
    }
}

/// Eraser precision size scale track + size/range popover (reused by top bar and docked panel).
#[component]
pub fn eraser_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Eraser)
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "橡皮尺寸",
                        "zh-Hant" => "橡皮尺寸",
                        "en" => "Eraser Size",
                        "ja" => "消しゴムサイズ",
                        "ko" => "지우개 크기",
                    },
                    detail: tr! {
                        "zh-Hans" => "设置橡皮擦的像素直径，左右拖拽或滚动滚轮精细调节。",
                        "zh-Hant" => "設定橡皮擦的像素直徑，左右拖曳或滾動滾輪精細調節。",
                        "en" => "Set the pixel diameter of the eraser. Drag horizontally or scroll to adjust.",
                        "ja" => "消しゴムのピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                        "ko" => "지우개의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                    },
                ) {
                    Swipe(
                        id: scrub_eraser_sz,
                        label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                        value: draft.scrub_eraser_size,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_eraser_size_active,
                    ) {
                        OnCommit => app.set_eraser_size_pos(draft.scrub_eraser_size)
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_eraser_size(1.0)
                            WheelDown => app.step_eraser_size(-1.0)
                            brush_size_readout(app: app)
                        }
                    } => app.preview_brush_size_pos(CanvasTool::Eraser, draft.scrub_eraser_size)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "尺寸预设与量程",
                            "zh-Hant" => "尺寸預設與量程",
                            "en" => "Size Presets & Range",
                            "ja" => "サイズプリセットと範囲",
                            "ko" => "크기 프리셋 및 범위",
                        },
                        detail: tr! {
                            "zh-Hans" => "展开精确数值输入、常用橡皮尺寸预设与 4 档滑块量程切换。",
                            "zh-Hant" => "展開精確數值輸入、常用橡皮尺寸預設與 4 檔滑桿量程切換。",
                            "en" => "Open exact numeric entry, quick eraser size presets, and 4 slider range tiers.",
                            "ja" => "数値入力・定番消しゴムサイズ・4 段階のスライダー範囲を切り替えます。",
                            "ko" => "정확한 수치 입력, 자주 쓰는 지우개 크기 프리셋, 4단계 범위를 엽니다.",
                        },
                    ) {
                        PopoverButton(
                            id: eraser_size_pop_btn,
                            icon: "chevron.down",
                            font_size: 9,
                            label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                            height: 19,
                            prominence: plain,
                            placement: below,
                            presented: draft.eraser_size_pop_open,
                        ) {
                            eraser_size_popover(app: app)
                        }
                    }
                }
            }
        }
    }
}

/// Eraser / Intersect Eraser inline precision scale track + size/range popover.
#[component]
pub fn eraser_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            eraser_size_control(app: app)
        }
    }
}

/// Eraser size numeric entry, quick presets, and 4 range tiers.
#[component]
pub fn eraser_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: er_sz_exact,
                label: tr! { "zh-Hans" => "尺寸 (px)", "zh-Hant" => "尺寸 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.eraser_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_eraser_size(draft.eraser_size_input)

            Row(gap: 4, align: center) {
                Button(id: er_pre_4, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(4.0)
                Button(id: er_pre_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(12.0)
                Button(id: er_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(24.0)
                Button(id: er_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(60.0)
                Button(id: er_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(120.0)
            }

            Divider

            Column(gap: 2) {
                if app.tools.eraser_slider_range == StrokeSliderRange::Compact {
                    Button(id: er_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Compact)
                } else {
                    Button(id: er_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Compact)
                }
                if app.tools.eraser_slider_range == StrokeSliderRange::Medium {
                    Button(id: er_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Medium)
                } else {
                    Button(id: er_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Medium)
                }
                if app.tools.eraser_slider_range == StrokeSliderRange::Full {
                    Button(id: er_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Full)
                } else {
                    Button(id: er_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Full)
                }
                if app.tools.eraser_slider_range == StrokeSliderRange::Huge {
                    Button(id: er_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Huge)
                } else {
                    Button(id: er_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Huge)
                }
            }
        }
    }
}

/// Spray size numeric entry, quick presets, and 4 range tiers.
#[component]
pub fn spray_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: sp_sz_exact,
                label: tr! { "zh-Hans" => "尺寸 (px)", "zh-Hant" => "尺寸 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.spray_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_spray_params(draft.spray_size_input, app.tools.spray_slider_range, app.brush_options.spray_mode)

            Row(gap: 4, align: center) {
                Button(id: sp_pre_8, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, font_size: 12, lines: 1)
                } => app.set_spray_params(8.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_spray_params(24.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_spray_params(60.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_spray_params(120.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_240, label: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, font_size: 12, lines: 1)
                } => app.set_spray_params(240.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
            }

            Divider

            Column(gap: 2) {
                if app.tools.spray_slider_range == StrokeSliderRange::Compact {
                    Button(id: sp_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Compact, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Compact, app.brush_options.spray_mode)
                }
                if app.tools.spray_slider_range == StrokeSliderRange::Medium {
                    Button(id: sp_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Medium, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Medium, app.brush_options.spray_mode)
                }
                if app.tools.spray_slider_range == StrokeSliderRange::Full {
                    Button(id: sp_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Full, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Full, app.brush_options.spray_mode)
                }
                if app.tools.spray_slider_range == StrokeSliderRange::Huge {
                    Button(id: sp_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Huge, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Huge, app.brush_options.spray_mode)
                }
            }
        }
    }
}

/// Smudge inline precision scale tracks (Size / Strength / Softness).
#[component]
pub fn smudge_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_smudge_str_active {
                Watch(value: app.brush_options.smudge_strength) => draft.scrub_smudge_str.set(app.brush_options.smudge_strength)
            }
            if !draft.scrub_smudge_soft_active {
                Watch(value: app.brush_options.smudge_softness) => draft.scrub_smudge_soft.set(app.brush_options.smudge_softness)
            }

            Row(gap: 6, align: center) {
                Stack(width: 106, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Smudge)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "涂抹尺寸",
                            "zh-Hant" => "塗抹尺寸",
                            "en" => "Smudge Size",
                            "ja" => "指先サイズ",
                            "ko" => "문지르기 크기",
                        },
                        detail: tr! {
                            "zh-Hans" => "设置涂抹笔刷的像素直径，左右拖拽刻度条精细调节。",
                            "zh-Hant" => "設定塗抹筆刷的像素直徑，左右拖曳刻度條精細調節。",
                            "en" => "Set the pixel diameter of the smudge brush. Drag horizontally to adjust.",
                            "ja" => "指先ツールのピクセル径を設定します。左右ドラッグで調整できます。",
                            "ko" => "문지르기 브러시의 픽셀 지름을 설정합니다. 좌우 드래그로 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sm_sz,
                            label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            value: draft.scrub_smudge_size,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_smudge_size_active,
                        ) {
                            OnCommit => app.set_smudge_size_pos(draft.scrub_smudge_size)
                            brush_size_readout(app: app)
                        } => app.preview_brush_size_pos(CanvasTool::Smudge, draft.scrub_smudge_size)
                    }
                }

                Stack(width: 106, height: 28) {
                    if draft.scrub_smudge_str_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "涂抹强度",
                            "zh-Hant" => "塗抹強度",
                            "en" => "Smudge Strength",
                            "ja" => "指先の強さ",
                            "ko" => "문지르기 강도",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制马克笔笔尖吃色与混色晕染的力度，左右拖拽刻度条调节百分比。",
                            "zh-Hant" => "控制馬克筆筆尖吃色與混色暈染的力度，左右拖曳刻度條調節百分比。",
                            "en" => "Control how strongly the wet nib picks up and blends colors. Drag horizontally to adjust.",
                            "ja" => "ペン先の色拾いと混色の強さを左右ドラッグで調整します。",
                            "ko" => "펜촉이 색을 머금고 섞는 세기를 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sm_str,
                            label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                            value: draft.scrub_smudge_str,
                            min: 0,
                            max: 1,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_smudge_str_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.smudge_strength_pct }, style: code, lines: 1)
                                }
                                scrub_tick_track_int(pos: app.brush_options.smudge_strength_pct)
                            }
                        } => app.set_smudge_params(app.tools.smudge_size, draft.scrub_smudge_str, app.brush_options.smudge_softness)
                    }
                }

                Stack(width: 106, height: 28) {
                    if draft.scrub_smudge_soft_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "涂抹柔边",
                            "zh-Hant" => "塗抹柔邊",
                            "en" => "Smudge Softness",
                            "ja" => "指先のぼかし",
                            "ko" => "문지르기 부드러움",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制涂抹笔刷边缘的羽化柔和度，左右拖拽刻度条精细调节。",
                            "zh-Hant" => "控制塗抹筆刷邊緣的羽化柔和度，左右拖曳刻度條精細調節。",
                            "en" => "Control edge feathering for smoother color blending. Drag horizontally to adjust.",
                            "ja" => "ブラシ輪郭の柔らかさと境界の馴染み具合を左右ドラッグで調整します。",
                            "ko" => "브러시 가장자리의 페더링과 경계 풀림 정도를 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sm_soft,
                            label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" },
                            value: draft.scrub_smudge_soft,
                            min: 0,
                            max: 1,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_smudge_soft_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Soft", "ja" => "ぼかし", "ko" => "부드러움" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.smudge_softness_pct }, style: code, lines: 1)
                                }
                                scrub_tick_track_int(pos: app.brush_options.smudge_softness_pct)
                            }
                        } => app.set_smudge_params(app.tools.smudge_size, app.brush_options.smudge_strength, draft.scrub_smudge_soft)
                    }
                }
            }
        }
    }
}

/// Floating and docked workspaces share the same native mode and pressure controls.
#[component]
pub fn liquify_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            liquify_mode_picker(app: app)
            liquify_size_control(app: app)
            liquify_strength_control(app: app)
            liquify_hardness_control(app: app)
            liquify_pressure_controls(app: app)
        }
    }
}

#[component]
pub fn liquify_options_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Flow(gap: 6) {
                liquify_mode_picker(app: app)
                liquify_size_control(app: app)
                liquify_strength_control(app: app)
                liquify_hardness_control(app: app)
            }
            liquify_pressure_controls(app: app)
        }
    }
}

#[component]
pub fn liquify_mode_picker(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! { "zh-Hans" => "液化模式", "zh-Hant" => "液化模式", "en" => "Liquify Mode", "ja" => "ゆがみモード", "ko" => "유동화 모드" },
            detail: tr! {
                "zh-Hans" => "拖动推移轮廓，点按或拖动可缩放和旋转。切换工具前，可用局部恢复刷回原来的形状。",
                "zh-Hant" => "拖曳推移輪廓，點按或拖曳可縮放和旋轉。切換工具前，可用局部恢復刷回原來的形狀。",
                "en" => "Drag to push. Tap or drag to scale or twirl. Before switching tools, brush with Restore to bring back the original shape.",
                "ja" => "ドラッグで移動、タップまたはドラッグで拡縮・回転します。ツールを切り替える前なら、部分復元で元の形に戻せます。",
                "ko" => "드래그하여 밀고, 탭하거나 드래그하여 크기를 바꾸거나 회전합니다. 도구를 전환하기 전에 부분 복원으로 원래 모양을 되찾을 수 있습니다.",
            },
        ) {
            Picker(
                id: liquify_mode,
                label: tr! { "zh-Hans" => "液化模式", "zh-Hant" => "液化模式", "en" => "Liquify Mode", "ja" => "ゆがみモード", "ko" => "유동화 모드" },
                selected: app.brush_options.liquify_mode,
                style: menu,
                label_hidden: true,
            ) => app.set_liquify_mode(app.brush_options.liquify_mode)
        }
    }
}

#[component]
pub fn liquify_pressure_controls(app: misarin::Client) -> impl View {
    ui! {
        Flow(gap: 8) {
            Switch(
                id: liquify_size_pressure,
                label: tr! { "zh-Hans" => "尺寸压感", "zh-Hant" => "尺寸筆壓", "en" => "Size Pressure", "ja" => "サイズ筆圧", "ko" => "크기 필압" },
                checked: app.brush_options.liquify_size_pressure,
                style: checkbox,
            ) => app.set_liquify_pressure(app.brush_options.liquify_size_pressure, app.brush_options.liquify_strength_pressure)
            Switch(
                id: liquify_strength_pressure,
                label: tr! { "zh-Hans" => "强度压感", "zh-Hant" => "強度筆壓", "en" => "Strength Pressure", "ja" => "強さ筆圧", "ko" => "강도 필압" },
                checked: app.brush_options.liquify_strength_pressure,
                style: checkbox,
            ) => app.set_liquify_pressure(app.brush_options.liquify_size_pressure, app.brush_options.liquify_strength_pressure)
        }
    }
}

#[component]
pub fn grab_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Grab)
            Tooltip(
                content: tr! {
                    "zh-Hans" => "拖拽尺寸",
                    "zh-Hant" => "拖曳尺寸",
                    "en" => "Grab Size",
                    "ja" => "引き伸ばしサイズ",
                    "ko" => "당기기 크기",
                },
                detail: tr! {
                    "zh-Hans" => "调整抓取范围的直径。尺寸越大，跟随指尖移动的区域越大。",
                    "zh-Hant" => "調整抓取範圍的直徑。尺寸越大，跟隨指尖移動的區域越大。",
                    "en" => "Set the grab diameter. Larger sizes pull more of the surrounding pixels.",
                    "ja" => "引き伸ばす範囲の直径を調整します。大きくすると、より広い範囲が指先に追従します。",
                    "ko" => "당길 영역의 지름을 조절합니다. 커질수록 더 넓은 영역이 손끝을 따라 움직입니다.",
                },
            ) {
                Swipe(
                    id: scrub_grab_sz,
                    label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                    value: draft.scrub_grab_size,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_grab_size_active,
                ) {
                    OnCommit => app.set_grab_size_pos(draft.scrub_grab_size)
                    brush_size_readout(app: app)
                } => app.preview_brush_size_pos(CanvasTool::Grab, draft.scrub_grab_size)
            }
        }
    }
}

#[component]
pub fn liquify_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Liquify)
            Tooltip(
                content: tr! {
                    "zh-Hans" => "液化尺寸",
                    "zh-Hant" => "液化尺寸",
                    "en" => "Liquify Size",
                    "ja" => "ゆがみサイズ",
                    "ko" => "유동화 크기",
                },
                detail: tr! {
                    "zh-Hans" => "设置液化变形作用区域的像素直径，左右拖拽刻度条精细调节。",
                    "zh-Hant" => "設定液化變形作用區域的像素直徑，左右拖曳刻度條精細調節。",
                    "en" => "Set the pixel diameter of the liquify warp area. Drag horizontally to adjust.",
                    "ja" => "ゆがみで変形させる範囲のピクセル径を左右ドラッグで調整します。",
                    "ko" => "유동화로 변형할 영역의 픽셀 지름을 좌우 드래그로 조절합니다.",
                },
            ) {
                Swipe(
                    id: scrub_lq_sz,
                    label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                    value: draft.scrub_liquify_size,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_liquify_size_active,
                ) {
                    OnCommit => app.set_liquify_size_pos(draft.scrub_liquify_size)
                    brush_size_readout(app: app)
                } => app.preview_brush_size_pos(CanvasTool::Liquify, draft.scrub_liquify_size)
            }
        }
    }
}

#[component]
pub fn liquify_strength_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if !draft.scrub_liquify_str_active {
                Watch(value: app.brush_options.liquify_strength) => draft.scrub_liquify_str.set(app.brush_options.liquify_strength)
            }
            if draft.scrub_liquify_str_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "液化强度",
                    "zh-Hant" => "液化強度",
                    "en" => "Liquify Strength",
                    "ja" => "ゆがみの強さ",
                    "ko" => "유동화 강도",
                },
                detail: tr! {
                    "zh-Hans" => "控制液化变形的局部幅度与速率，左右拖拽刻度条调节百分比。",
                    "zh-Hant" => "控制液化變形的局部幅度與速率，左右拖曳刻度條調節百分比。",
                    "en" => "Control the intensity of pixel deformation. Drag horizontally to adjust.",
                    "ja" => "ゆがみによる変形量と効きの強さを左右ドラッグで調整します。",
                    "ko" => "유동화로 픽셀이 변형되는 세기를 좌우 드래그로 조절합니다.",
                },
            ) {
                Swipe(
                    id: scrub_lq_str,
                    label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                    value: draft.scrub_liquify_str,
                    min: 0,
                    max: 1,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_liquify_str_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_strength_pct }, style: code, lines: 1)
                        }
                        scrub_tick_track_int(pos: app.brush_options.liquify_strength_pct)
                    }
                } => app.set_liquify_params(app.tools.liquify_size, draft.scrub_liquify_str, app.brush_options.liquify_softness, 0.0)
            }
        }
    }
}

#[component]
pub fn liquify_hardness_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if !draft.scrub_liquify_hard_active {
                Watch(value: app.brush_options.liquify_hardness) => draft.scrub_liquify_hard.set(app.brush_options.liquify_hardness)
            }
            if draft.scrub_liquify_hard_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "液化硬度",
                    "zh-Hant" => "液化硬度",
                    "en" => "Liquify Hardness",
                    "ja" => "ゆがみの硬さ",
                    "ko" => "유동화 경도",
                },
                detail: tr! {
                    "zh-Hans" => "硬度越高，靠近笔尖边缘的像素跟随变形的幅度越大。",
                    "zh-Hant" => "硬度越高，靠近筆尖邊緣的像素跟隨變形的幅度越大。",
                    "en" => "Higher hardness carries the deformation farther toward the edge of the brush.",
                    "ja" => "硬さを上げると、ブラシの端まで強く変形します。",
                    "ko" => "경도가 높을수록 브러시 가장자리까지 더 강하게 변형됩니다.",
                },
            ) {
                Swipe(
                    id: scrub_lq_hard,
                    label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                    value: draft.scrub_liquify_hard,
                    min: 0,
                    max: 1,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_liquify_hard_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_hardness_pct }, style: code, lines: 1)
                        }
                        scrub_tick_track_int(pos: app.brush_options.liquify_hardness_pct)
                    }
                } => app.set_liquify_hardness(draft.scrub_liquify_hard)
            }
        }
    }
}
