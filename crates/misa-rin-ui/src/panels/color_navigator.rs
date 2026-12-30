//! Navigator thumbnail, native HSV color wheel, swatches, sliders, and palettes.

use crate::AppWindows;
use crate::palette_grid::{active_palette_grid, active_palette_grid_props};
use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, ColorPickerMode};

/// Section 1: Compact Navigator (title + zoom readout + 96px thumbnail + `- [slider] +`).
#[component(cached)]
pub fn navigator_section(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Column(gap: 6, padding_x: 10, padding_y: 8) {
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "复位画布视图",
                        "zh-Hant" => "重設畫布檢視",
                        "en" => "Reset Canvas View",
                        "ja" => "キャンバス表示をリセット",
                        "ko" => "캔버스 보기 초기화"
                    },
                    keys: "cmd+0",
                    detail: tr! {
                        "zh-Hans" => "将画布缩放、旋转与偏移恢复为适应窗口的默认视角。",
                        "zh-Hant" => "將畫布縮放、旋轉與偏移恢復為符合視窗的預設視角。",
                        "en" => "Restore canvas zoom, rotation, and pan to the default fit-to-window view.",
                        "ja" => "拡大率・回転・位置をウィンドウに収まる初期状態へ戻します。",
                        "ko" => "캔버스 확대, 회전 및 위치를 창에 맞는 기본 시점으로 되돌립니다."
                    },
                ) {
                    Button(
                        id: nav_reset_zoom,
                        label: tr! { "zh-Hans" => "{z}×", "zh-Hant" => "{z}×", "en" => "{z}×", "ja" => "{z}×", "ko" => "{z}×"; z: app.view.zoom },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "{z}×", "zh-Hant" => "{z}×", "en" => "{z}×", "ja" => "{z}×", "ko" => "{z}×"; z: app.view.zoom },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.reset_view()
                }
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "画布导航缩略图",
                    "zh-Hant" => "畫布導覽縮圖",
                    "en" => "Navigator Thumbnail",
                    "ja" => "ナビゲーターサムネイル",
                    "ko" => "내비게이터 썸네일"
                },
                detail: tr! {
                    "zh-Hans" => "实时预览整张画布的构图全貌，便于局部细化时把握整体画面。",
                    "zh-Hant" => "即時預覽整張畫布的構圖全貌，便於局部細化時把握整體畫面。",
                    "en" => "Live full-canvas overview to monitor composition while working on details.",
                    "ja" => "細部を描き込みながらキャンバス全体の構図バランスをリアルタイム確認できます。",
                    "ko" => "세부를 그리는 동안 캔버스 전체 구도를 실시간으로 확인할 수 있습니다."
                },
            ) {
                Stack(height: 96) {
                    pixel_image_view(
                        source: app.view.navigator_thumbnail_url,
                        checker: true,
                        checker_cell: 6,
                    )
                }
            }
            Row(gap: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "缩小视图",
                        "zh-Hant" => "縮小檢視",
                        "en" => "Zoom Out",
                        "ja" => "キャンバスを縮小",
                        "ko" => "캔버스 축소"
                    },
                    detail: tr! {
                        "zh-Hans" => "按预设档位逐级缩小画布显示比例，便于检查整体构图与留白。",
                        "zh-Hant" => "依預設檔位逐級縮小畫布顯示比例，便於檢查整體構圖與留白。",
                        "en" => "Step down the canvas zoom level to inspect overall composition and framing.",
                        "ja" => "プリセット段階で表示倍率を下げ、全体の構図や余白を確認します。",
                        "ko" => "단계별로 캔버스 배율을 줄여 전체 구도와 여백을 확인합니다."
                    },
                ) {
                    IconButton(
                        id: nav_zoom_out,
                        icon: "minus",
                        font_size: 12,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "缩小", "zh-Hant" => "縮小", "en" => "Zoom Out", "ja" => "縮小", "ko" => "축소" },
                    ) => app.set_view_zoom(
                        if app.view.zoom > 4.0 {
                            2.0
                        } else {
                            if app.view.zoom > 1.5 {
                                1.0
                            } else {
                                if app.view.zoom > 0.6 {
                                    0.5
                                } else {
                                    0.25
                                }
                            }
                        }
                    )
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "画布缩放倍率",
                        "zh-Hant" => "畫布縮放倍率",
                        "en" => "Canvas Zoom Slider",
                        "ja" => "キャンバス拡大率スライダー",
                        "ko" => "캔버스 확대 배율 슬라이더"
                    },
                    detail: tr! {
                        "zh-Hans" => "拖动滑块在 5% 至 3200% 间无级调节画布的显示缩放比例。",
                        "zh-Hant" => "拖曳滑桿在 5% 至 3200% 間無段調節畫布的顯示縮放比例。",
                        "en" => "Drag to smoothly adjust canvas magnification between 5% and 3200%.",
                        "ja" => "5%〜3200% の範囲でキャンバス表示倍率を滑らかに調整します。",
                        "ko" => "드래그하여 5%에서 3200% 사이로 캔버스 배율을 세밀하게 조절합니다."
                    },
                ) {
                    Slider(
                        id: nav_zoom,
                        label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "拡大率", "ko" => "확대" },
                        label_hidden: true,
                        current: app.view.zoom_pos,
                        continuous: true,
                        min: 0,
                        max: 1,
                        step: 0.005,
                    ) => app.set_view_zoom_pos(app.view.zoom_pos)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "放大视图",
                        "zh-Hant" => "放大檢視",
                        "en" => "Zoom In",
                        "ja" => "キャンバスを拡大",
                        "ko" => "캔버스 확대"
                    },
                    detail: tr! {
                        "zh-Hans" => "按预设档位逐级放大画布显示比例，便于精细勾线与像素修边。",
                        "zh-Hant" => "依預設檔位逐級放大畫布顯示比例，便於精細勾線與像素修邊。",
                        "en" => "Step up the canvas zoom level for crisp linework and pixel-level touch-ups.",
                        "ja" => "プリセット段階で表示倍率を上げ、細かな線画やエッジ修正を行います。",
                        "ko" => "단계별로 캔버스 배율을 높여 섬세한 선화와 픽셀 보정을 진행합니다."
                    },
                ) {
                    IconButton(
                        id: nav_zoom_in,
                        icon: "plus",
                        font_size: 12,
                        height: 22,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "放大", "zh-Hant" => "放大", "en" => "Zoom In", "ja" => "拡大", "ko" => "확대" },
                    ) => app.set_view_zoom(
                        if app.view.zoom < 0.5 {
                            0.5
                        } else {
                            if app.view.zoom < 1.0 {
                                1.0
                            } else {
                                if app.view.zoom < 2.0 {
                                    2.0
                                } else {
                                    4.0
                                }
                            }
                        }
                    )
                }
            }
            }
        }
    }
}

/// Shared 4-platform NativeView HSV Color Wheel host (single `NativeView(id: color_wheel)` definition).
#[component]
pub fn color_wheel_native_view(app: misarin::Client, wheel_height: f64) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "HSV 色轮",
                "zh-Hant" => "HSV 色輪",
                "en" => "HSV Color Wheel",
                "ja" => "HSV カラーホイール",
                "ko" => "HSV 색상환"
            },
            detail: tr! {
                "zh-Hans" => "外环选择色相、内区调节饱和度与明度，直观拾取当前前景色。",
                "zh-Hant" => "外環選擇色相、內區調節飽和度與明度，直觀拾取目前前景色。",
                "en" => "Drag the outer ring for hue and inner field for saturation and value.",
                "ja" => "外周リングで色相、内側の領域で彩度と明度を直感的に選びます。",
                "ko" => "바깥 고리에서 색조를, 안쪽 영역에서 채도와 명도를 직관적으로 고릅니다."
            },
        ) {
            Stack(height: wheel_height) {
                NativeView(
                    id: color_wheel,
                    label: tr! { "zh-Hans" => "HSV 色环", "zh-Hant" => "HSV 色環", "en" => "HSV Color Wheel", "ja" => "HSV カラーホイール", "ko" => "HSV 색상환" },
                    swiftui: "../native/color_wheel.swiftui.swift",
                    winui3: "../native/color_wheel.winui3.cpp",
                    compose: "../native/color_wheel.compose.kt",
                    gtk: "../native/color_wheel.gtk.rs",
                    gpui: "../native/color_wheel.gpui.rs",
                    qt: "../native/color_wheel.qt.cpp",
                    web: "../native/color_wheel.web.js",
                ) {
                    NativeValue(name: hue, value: app.color.primary_h)
                    NativeValue(name: saturation, value: app.color.primary_s)
                    NativeValue(name: value, value: app.color.primary_v)
                    NativeValue(name: primary_rgb, value: app.color.primary_argb)
                    NativeValue(name: secondary_rgb, value: app.color.secondary_argb)
                    NativeValue(name: dark_brightness, value: app.preferences.dark_brightness)
                    NativeNumber(
                        id: hue_num,
                        label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" },
                        current: app.color.primary_h,
                        min: 0,
                        max: 360,
                        step: 1,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                    NativeAction(
                        id: swap_colors,
                        label: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap Colors", "ja" => "描画色/背景色切替", "ko" => "전경/배경색 전환" },
                    ) => app.swap_primary_secondary_colors()
                    Fallback {
                        ColorPicker(
                            id: cw_fallback_pick,
                            label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Primary", "ja" => "描画色", "ko" => "전경색" },
                            current: app.color.primary_argb,
                        ) => app.set_primary_color_argb(app.color.primary_argb)
                    }
                }
            }
        }
    }
}

/// Section 2: True Native 4-Platform HSV Color Wheel (`NativeView(id: color_wheel)` in 184px square),
/// 8-swatch studio/cel row, recent colors strip, active palette dynamic swatch grid,
/// and dedicated `ColorPickerMode::Swatches` full swatch view.
#[component]
pub fn color_wheel_section(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 6, padding_x: 10, padding_y: 8) {
            Row(gap: 6, align: center) {
                if app.features.palette_area && app.color.picker_mode == ColorPickerMode::Swatches {
                    Text(
                        content: tr! { "zh-Hans" => "色卡", "zh-Hant" => "色卡", "en" => "Swatches", "ja" => "スウォッチ", "ko" => "견본" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                } else {
                    Text(
                        content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color Wheel", "ja" => "カラーホイール", "ko" => "색상환" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                }
                Spacer
                Text(
                    content: app.color.primary_hex,
                    style: code,
                    font_size: 11,
                    emphasis: secondary,
                    lines: 1,
                )
            }

            if !app.features.palette_area || app.color.picker_mode != ColorPickerMode::Swatches {
                // Shared 4-platform NativeView HSV Color Wheel contract (exact square height: 184)
                color_wheel_native_view(app: app, wheel_height: 184.0)

                // Compact studio quick swatches row (fits cleanly in 184px min width)
                if app.features.palette_area {
                    color_quick_swatches_row(app: app)
                }
            }

            // Compact micro action row (`滑块 / 管理 / 浮窗 / 交换`)
            Row(gap: 4, align: center) {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 4, align: center) {
                        if draft.color_sliders_open {
                            Button(
                                id: cw_sliders_on,
                                label: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                height: 24,
                                variant: sharp_toggle_on,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                    icon: "assets/icons/sliders.svg",
                                    font_size: 12,
                                )
                            } => draft.color_sliders_open.toggle()
                        } else {
                            Button(
                                id: cw_sliders_off,
                                label: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                height: 24,
                                variant: sharp_toggle_off,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                                    icon: "assets/icons/sliders.svg",
                                    font_size: 12,
                                )
                            } => draft.color_sliders_open.toggle()
                        }
                        if app.features.palette_area {
                            Button(
                                id: color_open_palette,
                                label: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Manage", "ja" => "管理", "ko" => "관리" },
                                height: 24,
                                variant: sharp_toggle_off,
                            ) {
                                Label(
                                    title: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Manage", "ja" => "管理", "ko" => "관리" },
                                    icon: "assets/icons/palette.svg",
                                    font_size: 12,
                                )
                            } => draft.palette_dialog_open.set(true)
                        }
                    }
                }
                if app.features.palette_area {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "弹出浮动调色盘",
                            "zh-Hant" => "彈出浮動調色盤",
                            "en" => "Open Floating Palette",
                            "ja" => "フローティングパレットを開く",
                            "ko" => "플로팅 팔레트 열기"
                        },
                    ) {
                        IconButton(
                            id: cw_pop_palette_win,
                            icon: "assets/icons/palette.svg",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                        ) => windows.palette_window.open()
                    }
                }
                Tooltip(
                    content: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap Foreground & Background", "ja" => "描画色と背景色を切替", "ko" => "전경색과 배경색 전환" },
                    keys: app.keymap.swap_colors,
                ) {
                    IconButton(
                        id: cw_swap_inline,
                        icon: "assets/icons/swap.svg",
                        font_size: 14,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap", "ja" => "切替", "ko" => "전환" },
                    ) => app.swap_primary_secondary_colors()
                }
            }

            // Expandable precise HSV/RGB/Hex & 4-mode controls
            if draft.color_sliders_open {
                color_sliders_panel(app: app)
            }

            // Extra quick-create row, active palette selector strip + swatch grid, and recent colors
            if app.features.palette_area {
                color_palettes_and_recent_section(app: app)
            }
        }
    }
}

/// Reusable 5-swatch studio quick color row (`墨黑 / 肤色 / 阴影紫 / 炭灰 / 纯白`).
#[component]
pub fn color_quick_swatches_row(app: misarin::Client) -> impl View {
    ui! {
        Flow(gap: 4) {
            Tooltip(
                content: tr! { "zh-Hans" => "墨黑线稿", "zh-Hant" => "墨黑線稿", "en" => "Line Ink", "ja" => "線画黒", "ko" => "선화 흑색" },
            ) {
                Button(
                    id: sw_ink,
                    label: tr! { "zh-Hans" => "墨黑", "zh-Hant" => "墨黑", "en" => "Ink", "ja" => "墨", "ko" => "먹색" },
                ) {
                    Stack(variant: swatch_ink, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4280032292)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "暖肤色", "zh-Hant" => "暖膚色", "en" => "Warm Skin", "ja" => "暖色肌", "ko" => "따뜻한 피부색" },
            ) {
                Button(
                    id: sw_skin,
                    label: tr! { "zh-Hans" => "肤色", "zh-Hant" => "膚色", "en" => "Skin", "ja" => "肌", "ko" => "피부" },
                ) {
                    Stack(variant: swatch_skin, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4294169528)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "阴影紫", "zh-Hant" => "陰影紫", "en" => "Shadow Violet", "ja" => "影紫", "ko" => "그림자 보라" },
            ) {
                Button(
                    id: sw_violet,
                    label: tr! { "zh-Hans" => "阴影紫", "zh-Hant" => "陰影紫", "en" => "Violet", "ja" => "紫", "ko" => "보라" },
                ) {
                    Stack(variant: swatch_violet, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4286343912)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "炭灰", "zh-Hant" => "炭灰", "en" => "Charcoal", "ja" => "チャコール", "ko" => "차콜" },
            ) {
                Button(
                    id: sw_charcoal,
                    label: tr! { "zh-Hans" => "炭灰", "zh-Hant" => "炭灰", "en" => "Charcoal", "ja" => "灰", "ko" => "회색" },
                ) {
                    Stack(variant: swatch_charcoal, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4281348152)
            }
            Tooltip(
                content: tr! { "zh-Hans" => "高光白", "zh-Hant" => "高光白", "en" => "Paper White", "ja" => "ハイライト白", "ko" => "하이라이트 흰색" },
            ) {
                Button(
                    id: sw_white,
                    label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                ) {
                    Stack(variant: swatch_white, width: 16, height: 16) {}
                } => app.set_primary_color_argb(4294243574)
            }
        }
    }
}

/// Reusable expandable precise HSV/RGB/Hex & picker-mode controls.
#[component]
pub fn color_sliders_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 5, padding_y: 2) {
            Picker(
                id: color_mode_pick,
                label: tr! { "zh-Hans" => "取色模式", "zh-Hant" => "取色模式", "en" => "Picker Mode", "ja" => "ピッカー形式", "ko" => "선택 모드" },
                selected: app.color.picker_mode,
                style: menu,
                label_hidden: true,
            ) => app.set_color_picker_mode(app.color.picker_mode)

            Row(gap: 6, align: center) {
                ColorPicker(
                    id: primary_color_pick,
                    label: tr! { "zh-Hans" => "前景", "zh-Hant" => "前景", "en" => "FG", "ja" => "描画", "ko" => "전경" },
                    label_hidden: true,
                    current: app.color.primary_argb,
                ) => app.set_primary_color_argb(app.color.primary_argb)
                ColorPicker(
                    id: secondary_color_pick,
                    label: tr! { "zh-Hans" => "背景", "zh-Hant" => "背景", "en" => "BG", "ja" => "背景", "ko" => "배경" },
                    label_hidden: true,
                    current: app.color.secondary_argb,
                ) => app.set_secondary_color_argb(app.color.secondary_argb)
                TextInput(
                    id: color_hex_field,
                    label: tr! { "zh-Hans" => "Hex", "zh-Hant" => "Hex", "en" => "Hex", "ja" => "Hex", "ko" => "Hex" },
                    label_hidden: true,
                    current: app.color.primary_hex,
                    prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                ) => app.set_primary_color_hex(app.color.primary_hex)
            }

            if !app.features.palette_area || app.color.picker_mode != ColorPickerMode::Swatches {
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "H", "zh-Hant" => "H", "en" => "H", "ja" => "H", "ko" => "H" }, style: code, emphasis: secondary)
                    Slider(
                        id: hsv_h,
                        label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" },
                        label_hidden: true,
                        current: app.color.primary_h,
                        continuous: true,
                        min: 0,
                        max: 360,
                        step: 1,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" }, style: code, emphasis: secondary)
                    Slider(
                        id: hsv_s,
                        label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" },
                        label_hidden: true,
                        current: app.color.primary_s,
                        continuous: true,
                        min: 0,
                        max: 1,
                        step: 0.01,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "V", "zh-Hant" => "V", "en" => "V", "ja" => "V", "ko" => "V" }, style: code, emphasis: secondary)
                    Slider(
                        id: hsv_v,
                        label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" },
                        label_hidden: true,
                        current: app.color.primary_v,
                        continuous: true,
                        min: 0,
                        max: 1,
                        step: 0.01,
                    ) => app.set_primary_color_hsv(app.color.primary_h, app.color.primary_s, app.color.primary_v, app.color.primary_a)
                }
                Text(
                    content: tr! {
                        "zh-Hans" => "RGB ({r}, {g}, {b}) · A {a}",
                        "zh-Hant" => "RGB ({r}, {g}, {b}) · A {a}",
                        "en" => "RGB ({r}, {g}, {b}) · A {a}",
                        "ja" => "RGB ({r}, {g}, {b}) · A {a}",
                        "ko" => "RGB ({r}, {g}, {b}) · A {a}";
                        r: app.color.primary_r,
                        g: app.color.primary_g,
                        b: app.color.primary_b,
                        a: app.color.primary_a
                    },
                    style: code,
                    emphasis: secondary,
                )
            }
        }
    }
}

/// Reusable active palette selector strip + dynamic swatch grid (with ContextMenu) + recent colors strip.
#[component]
pub fn color_palettes_and_recent_section(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 4) {
            if app.color.picker_mode == ColorPickerMode::Swatches {
                Row(gap: 4, align: center) {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 4, align: center) {
                            Button(
                                id: sw_mode_extract,
                                label: tr! { "zh-Hans" => "提色", "zh-Hant" => "提色", "en" => "Extract", "ja" => "抽出", "ko" => "추출" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "提色", "zh-Hant" => "提色", "en" => "Extract", "ja" => "抽出", "ko" => "추출" },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.extract_palette_from_canvas(8)
                            Button(
                                id: sw_mode_gradient,
                                label: tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデ", "ko" => "그라데" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "渐变", "zh-Hant" => "漸層", "en" => "Gradient", "ja" => "グラデ", "ko" => "그라데" },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.generate_gradient_palette()
                            Button(
                                id: sw_mode_new,
                                label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "신규" },
                                height: 24,
                                variant: sharp_micro,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "신규" },
                                    font_size: 11,
                                    lines: 1,
                                )
                            } => app.create_palette_card("")
                        }
                    }
                    Button(
                        id: cw_back_wheel,
                        label: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                        height: 24,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Wheel", "ja" => "色環", "ko" => "색상환" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.set_color_picker_mode(ColorPickerMode::Wheel)
                }
            }

            // Active palette selector strip + real clickable dynamic swatch grid
            Column(gap: 4, padding_y: 2) {
                if app.color.active_palette_id != "" {
                    ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                        Row(gap: 2, align: center) {
                            ForEach(items: app.color.palette_cards, key: id) |card| {
                                if card.id == app.color.active_palette_id {
                                    Stack(variant: doc_tab_active, height: 24) {
                                        Button(
                                            id: pal_dock_tab_on,
                                            label: card.name,
                                            height: 24,
                                            variant: bare_tab_active,
                                        ) {
                                            Row(padding_x: 4, align: center) {
                                                Text(content: card.name, font_size: 11, lines: 1)
                                            }
                                        } => app.select_palette_card(card.id)
                                    }
                                } else {
                                    Stack(variant: doc_tab_idle, height: 24) {
                                        Button(
                                            id: pal_dock_tab_off,
                                            label: card.name,
                                            height: 24,
                                            variant: bare_tab_idle,
                                        ) {
                                            Row(padding_x: 4, align: center) {
                                                Text(content: card.name, font_size: 11, emphasis: secondary, lines: 1)
                                            }
                                        } => app.select_palette_card(card.id)
                                    }
                                }
                            }
                        }
                    }

                    Row(gap: 4, align: center) {
                        Text(
                            content: app.color.active_palette_name,
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Text(
                            content: tr! { "zh-Hans" => "{n}", "zh-Hant" => "{n}", "en" => "{n}", "ja" => "{n}", "ko" => "{n}"; n: app.color.active_palette_color_count },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                        Tooltip(
                            content: tr! { "zh-Hans" => "将前景色存入当前色板", "zh-Hant" => "將前景色存入目前色板", "en" => "Add Foreground to Palette", "ja" => "描画色をパレットに追加", "ko" => "전경색을 팔레트에 추가" },
                        ) {
                            IconButton(
                                id: pal_dock_add_fg,
                                icon: "plus",
                                font_size: 10,
                                height: 20,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "存入当前色", "zh-Hant" => "存入目前色", "en" => "Add Color", "ja" => "色を追加", "ko" => "색상 추가" },
                            ) => app.add_primary_color_to_palette(app.color.active_palette_id)
                        }
                    }

                    if app.color.picker_mode == ColorPickerMode::Swatches {
                        active_palette_grid(app: app, size: 24.0)
                    } else {
                        active_palette_grid(app: app, size: 20.0)
                    }
                }
            }

            // Recent colors real clickable swatch strip
            Column(gap: 3, padding_y: 2) {
                Text(
                    content: tr! { "zh-Hans" => "近期颜色", "zh-Hant" => "近期顏色", "en" => "Recent", "ja" => "最近使った色", "ko" => "최근 색상" },
                    style: caption2,
                    emphasis: secondary,
                    lines: 1,
                )
                Flow(gap: 4) {
                    ForEach(items: app.color.recent_swatches, key: id) |swatch| {
                        Stack(variant: swatch_cell, width: 18, height: 18) {
                            Tooltip(
                                content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip },
                            ) {
                                Button(
                                    id: pal_dock_recent_sw,
                                    label: swatch.hex,
                                    variant: swatch_btn,
                                ) {
                                    Image(
                                        source: swatch.image_url,
                                        width: 18,
                                        height: 18,
                                        fit: fill,
                                        label: swatch.hex,
                                    )
                                } => app.set_primary_color_argb(swatch.argb)
                            }
                            ContextMenu {
                                MenuItem(
                                    id: pal_dock_rec_fg,
                                    label: tr! { "zh-Hans" => "设为前景色", "zh-Hant" => "設為前景色", "en" => "Set as Foreground", "ja" => "描画色に設定", "ko" => "전경색으로 설정" },
                                ) => app.set_primary_color_argb(swatch.argb)
                                MenuItem(
                                    id: pal_dock_rec_bg,
                                    label: tr! { "zh-Hans" => "设为背景色", "zh-Hant" => "設為背景色", "en" => "Set as Background", "ja" => "背景色に設定", "ko" => "배경색으로 설정" },
                                ) => app.set_secondary_color_argb(swatch.argb)
                                Divider
                                MenuItem(
                                    id: pal_dock_rec_add,
                                    label: tr! { "zh-Hans" => "加入当前调色板", "zh-Hant" => "加入目前調色盤", "en" => "Add to Active Palette", "ja" => "現在のパレットに追加", "ko" => "현재 팔레트에 추가" },
                                ) => app.add_color_to_palette(app.color.active_palette_id, swatch.argb)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Combined Navigator + Color Wheel panel reused in phone BottomSheet & SAI2 layout.
#[component]
pub fn navigator_and_color_panel(app: misarin::Client, windows: AppWindows) -> impl View {
    ui! {
        Column(gap: 0) {
            if app.panels.navigator_open {
                navigator_section(app: app)
                Divider
            }
            color_wheel_section(app: app, windows: windows)
        }
    }
}
