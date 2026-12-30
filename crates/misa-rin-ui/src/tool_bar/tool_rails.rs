//! Desktop left tool rail, FG/BG/transparent swatch cluster, tablet rail, and compact phone rail.

use super::{tool_rail_cell, tool_rail_cell_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool};

/// Compact single-column left tool rail for PC (`expanded`), 52px wide:
/// - Tools grouped vertically in crisp 32×32 cells (pure white `#F2F2F5` + black `#0D0D0F` active square)
/// - Bottom-anchored overlapping FG/BG color pickers, swap arrow `⇅`, reset D, and checkerboard transparent bar
#[component(cached)]
pub fn left_tool_rail(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: tool_rail, width: 52) {
            Column(gap: 4, padding_x: 4, padding_y: 6, align: center) {
                ScrollView(indicators: hidden) {
                    Column(gap: 2, align: center) {
                        tool_rail_cell(app: app, tool: CanvasTool::Selection)
                        tool_rail_cell(app: app, tool: CanvasTool::Lasso)
                        tool_rail_cell(app: app, tool: CanvasTool::MagicWand)
                        tool_rail_cell(app: app, tool: CanvasTool::SelectionPen)
                        tool_rail_cell(app: app, tool: CanvasTool::LayerAdjust)
                        Divider
                        tool_rail_cell(app: app, tool: CanvasTool::Pen)
                        tool_rail_cell(app: app, tool: CanvasTool::PerspectivePen)
                        tool_rail_cell(app: app, tool: CanvasTool::Spray)
                        tool_rail_cell(app: app, tool: CanvasTool::Scatter)
                        tool_rail_cell(app: app, tool: CanvasTool::Smudge)
                        tool_rail_cell(app: app, tool: CanvasTool::Grab)
                        tool_rail_cell(app: app, tool: CanvasTool::Liquify)
                        tool_rail_cell(app: app, tool: CanvasTool::Eraser)
                        tool_rail_cell(app: app, tool: CanvasTool::IntersectEraser)
                        Divider
                        tool_rail_cell(app: app, tool: CanvasTool::Bucket)
                        tool_rail_cell(app: app, tool: CanvasTool::EncloseFill)
                        tool_rail_cell(app: app, tool: CanvasTool::Eyedropper)
                        Divider
                        tool_rail_cell(app: app, tool: CanvasTool::CurvePen)
                        tool_rail_cell(app: app, tool: CanvasTool::VectorPen)
                        tool_rail_cell(app: app, tool: CanvasTool::Shape)
                        tool_rail_cell(app: app, tool: CanvasTool::Text)
                        Divider
                        tool_rail_cell(app: app, tool: CanvasTool::Hand)
                        tool_rail_cell(app: app, tool: CanvasTool::Rotate)
                    }
                }

                Divider

                // Bottom-left classic overlapping FG/BG swatch pair + swap + reset + checkerboard transparent bar
                fg_bg_transparent_swatch_cluster(app: app)
            }
        }
    }
}

/// Reusable classic overlapping FG/BG swatch pair + swap arrow + reset black/white + checkerboard transparent brush bar.
/// Used at the bottom of `left_tool_rail` (Floating / CSP) and beneath the color wheel in SAI2 workspace.
#[component]
pub fn fg_bg_transparent_swatch_cluster(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6, padding_y: 4, align: center) {
                    Stack(width: 40, height: 38) {
                        Positioned(x: 19, y: 18, width: 19, height: 19) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "背景色",
                                    "zh-Hant" => "背景色",
                                    "en" => "Background Color",
                                    "ja" => "背景色",
                                    "ko" => "배경색",
                                },
                                detail: tr! {
                                    "zh-Hans" => "点击打开取色器调整辅助背景色，可与前景色快速切换使用。",
                                    "zh-Hant" => "點擊開啟取色器調整輔助背景色，可與前景色快速切換使用。",
                                    "en" => "Click to pick the secondary background color for quick swapping and stroke accents.",
                                    "ja" => "クリックしてカラーピッカーを開き、補助色となる背景色を設定します。",
                                    "ko" => "클릭하여 색상 선택기를 열고 보조 배경색을 설정합니다.",
                                },
                            ) {
                                ColorPicker(
                                    id: rail_bg_color,
                                    label: tr! { "zh-Hans" => "背景色", "zh-Hant" => "背景色", "en" => "Background", "ja" => "背景色", "ko" => "배경색" },
                                    label_hidden: true,
                                    width: 19,
                                    height: 19,
                                    corner: 1,
                                    current: app.color.secondary_argb,
                                ) => app.set_secondary_color_argb(app.color.secondary_argb)
                            }
                        }
                        Positioned(x: 1, y: 2, width: 20, height: 20) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "前景色",
                                    "zh-Hant" => "前景色",
                                    "en" => "Foreground Color",
                                    "ja" => "描画色",
                                    "ko" => "전경색",
                                },
                                detail: tr! {
                                    "zh-Hans" => "点击打开取色器调整当前主绘制颜色，用于画笔、填充与文本。",
                                    "zh-Hant" => "點擊開啟取色器調整目前主繪製顏色，用於畫筆、填色與文字。",
                                    "en" => "Click to pick the active primary color used by brushes, fills, and text.",
                                    "ja" => "クリックしてカラーピッカーを開き、ブラシや塗りつぶしに使う描画色を選びます。",
                                    "ko" => "클릭하여 색상 선택기를 열고 브러시·채우기·텍스트의 주 색상을 설정합니다.",
                                },
                            ) {
                                ColorPicker(
                                    id: rail_fg_color,
                                    label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                    label_hidden: true,
                                    width: 20,
                                    height: 20,
                                    corner: 1,
                                    current: app.color.primary_argb,
                                ) => app.set_primary_color_argb(app.color.primary_argb)
                            }
                        }
                        Positioned(x: 22, y: 0, width: 18, height: 18) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "交换前背景色",
                                    "zh-Hant" => "交換前背景色",
                                    "en" => "Swap Foreground & Background",
                                    "ja" => "描画色と背景色を切替",
                                    "ko" => "전경색/배경색 전환",
                                },
                                keys: app.keymap.swap_colors,
                                detail: tr! {
                                    "zh-Hans" => "一键互换当前前景色与背景色，方便双色交替上色与修补。",
                                    "zh-Hant" => "一鍵互換目前前景色與背景色，方便雙色交替上色與修補。",
                                    "en" => "Swap the primary and secondary colors instantly for rapid two-tone painting.",
                                    "ja" => "現在の描画色と背景色を入れ替え、2 色を素早く使い分けます。",
                                    "ko" => "현재 전경색과 배경색을 즉시 맞바꿔 두 색상을 빠르게 번갈아 사용합니다.",
                                },
                            ) {
                                IconButton(
                                    id: rail_swap_color,
                                    icon: "assets/icons/swap.svg",
                                    font_size: 12,
                                    height: 18,
                                    prominence: plain,
                                    variant: swatch_micro_icon,
                                    label: tr! { "zh-Hans" => "交换颜色", "zh-Hant" => "交換顏色", "en" => "Swap Colors", "ja" => "色切替", "ko" => "색상 전환" },
                                ) => app.swap_primary_secondary_colors()
                            }
                        }
                        Positioned(x: 0, y: 25, width: 13, height: 13) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "恢复默认黑白",
                                    "zh-Hant" => "恢復預設黑白",
                                    "en" => "Reset Default Colors",
                                    "ja" => "初期色（黒/白）に戻す",
                                    "ko" => "기본 흑백 복원",
                                },
                                keys: app.keymap.reset_colors,
                                detail: tr! {
                                    "zh-Hans" => "将前景色重置为纯黑、背景色重置为纯白，快速回到默认配色。",
                                    "zh-Hant" => "將前景色重設為純黑、背景色重設為純白，快速回到預設配色。",
                                    "en" => "Reset foreground to pure black and background to pure white immediately.",
                                    "ja" => "描画色を黒、背景色を白にリセットして標準配色へ戻します。",
                                    "ko" => "전경색을 검정, 배경색을 흰색으로 되돌려 기본 색상 조합으로 초기화합니다.",
                                },
                            ) {
                                Button(
                                    id: rail_reset_color,
                                    label: tr! { "zh-Hans" => "默认黑白", "zh-Hant" => "預設黑白", "en" => "Default Colors", "ja" => "初期色", "ko" => "기본 색상" },
                                ) {
                                    Stack(width: 11, height: 11) {
                                        Positioned(x: 5, y: 5, width: 6, height: 6) {
                                            Stack(variant: swatch_reset_bg, width: 6, height: 6) {}
                                        }
                                        Positioned(x: 0, y: 0, width: 6, height: 6) {
                                            Stack(variant: swatch_reset_fg, width: 6, height: 6) {}
                                        }
                                    }
                                } => app.reset_default_colors()
                            }
                        }
                    }

                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "透明画笔（擦除模式）",
                            "zh-Hant" => "透明畫筆（擦除模式）",
                            "en" => "Transparent Brush (Erase Mode)",
                            "ja" => "透明色ブラシ（消しゴムモード）",
                            "ko" => "투명 브러시(지우개 모드)",
                        },
                        detail: tr! {
                            "zh-Hans" => "以当前笔刷的纹理与笔形直接擦除像素，再次点击恢复正常上色。",
                            "zh-Hant" => "以目前筆刷的紋理與筆形直接擦除像素，再次點擊恢復正常上色。",
                            "en" => "Erase pixels using the active brush's exact texture and shape; click again to paint.",
                            "ja" => "現在のブラシ質感のまま透明色で消去します。再クリックで通常描画に戻ります。",
                            "ko" => "현재 브러시의 질감 그대로 픽셀을 지웁니다. 다시 클릭하면 일반 그리기로 복귀합니다.",
                        },
                    ) {
                        Button(
                            id: rail_trans_toggle,
                            label: tr! { "zh-Hans" => "透明画笔", "zh-Hant" => "透明畫筆", "en" => "Transparent Brush", "ja" => "透明色", "ko" => "투명" },
                        ) {
                            Stack(width: 34, height: 14) {
                                if app.brush_options.global_eraser_mode {
                                    Stack(variant: trans_swatch_active, width: 34, height: 14) {
                                        Positioned(x: 1, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 9, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 17, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 25, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 5, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 13, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 21, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 29, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 1, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 9, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 17, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 25, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                    }
                                } else {
                                    Stack(variant: trans_swatch_idle, width: 34, height: 14) {
                                        Positioned(x: 1, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 9, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 17, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 25, y: 1, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 5, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 13, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 21, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 29, y: 5, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 1, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 9, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 17, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                        Positioned(x: 25, y: 9, width: 4, height: 4) { Stack(variant: trans_checker_cell, width: 4, height: 4) {} }
                                    }
                                }
                            }
                        } => app.set_global_eraser_mode(!app.brush_options.global_eraser_mode)
                    }
                }
    }
}

/// Homologous 50px single-column vertical tool rail for iPad (`medium`).
#[component(cached)]
pub fn tablet_tool_rail(app: misarin::Client) -> impl View {
    ui! {
        Stack(variant: tool_rail, width: 50) {
            Column(gap: 2, padding_x: 3, padding_y: 4, align: center) {
                ScrollView(indicators: hidden) {
                    Column(gap: 2, align: center) {
                        tool_rail_cell(app: app, tool: CanvasTool::Selection)
                        tool_rail_cell(app: app, tool: CanvasTool::Lasso)
                        tool_rail_cell(app: app, tool: CanvasTool::MagicWand)
                        tool_rail_cell(app: app, tool: CanvasTool::LayerAdjust)
                        tool_rail_cell(app: app, tool: CanvasTool::Pen)
                        tool_rail_cell(app: app, tool: CanvasTool::PerspectivePen)
                        tool_rail_cell(app: app, tool: CanvasTool::Spray)
                        tool_rail_cell(app: app, tool: CanvasTool::Scatter)
                        tool_rail_cell(app: app, tool: CanvasTool::Smudge)
                        tool_rail_cell(app: app, tool: CanvasTool::Grab)
                        tool_rail_cell(app: app, tool: CanvasTool::Liquify)
                        tool_rail_cell(app: app, tool: CanvasTool::CurvePen)
                        tool_rail_cell(app: app, tool: CanvasTool::VectorPen)
                        tool_rail_cell(app: app, tool: CanvasTool::Eraser)
                        tool_rail_cell(app: app, tool: CanvasTool::IntersectEraser)
                        tool_rail_cell(app: app, tool: CanvasTool::Bucket)
                        tool_rail_cell(app: app, tool: CanvasTool::EncloseFill)
                        tool_rail_cell(app: app, tool: CanvasTool::Eyedropper)
                        tool_rail_cell(app: app, tool: CanvasTool::Shape)
                        tool_rail_cell(app: app, tool: CanvasTool::SelectionPen)
                        tool_rail_cell(app: app, tool: CanvasTool::Text)
                        tool_rail_cell(app: app, tool: CanvasTool::Hand)
                        tool_rail_cell(app: app, tool: CanvasTool::Rotate)
                    }
                }
                Divider
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "前景色",
                        "zh-Hant" => "前景色",
                        "en" => "Foreground Color",
                        "ja" => "描画色",
                        "ko" => "전경색",
                    },
                    detail: tr! {
                        "zh-Hans" => "点击打开取色器调整当前主绘制颜色，用于画笔、填充与文本。",
                        "zh-Hant" => "點擊開啟取色器調整目前主繪製顏色，用於畫筆、填色與文字。",
                        "en" => "Click to pick the active primary color used by brushes, fills, and text.",
                        "ja" => "クリックしてカラーピッカーを開き、ブラシや塗りつぶしに使う描画色を選びます。",
                        "ko" => "클릭하여 색상 선택기를 열고 브러시·채우기·텍스트의 주 색상을 설정합니다.",
                    },
                ) {
                    ColorPicker(
                        id: tab_rail_fg,
                        label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                        label_hidden: true,
                        width: 24,
                        height: 24,
                        corner: 1,
                        current: app.color.primary_argb,
                    ) => app.set_primary_color_argb(app.color.primary_argb)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "交换前背景色",
                        "zh-Hant" => "交換前背景色",
                        "en" => "Swap Foreground & Background",
                        "ja" => "描画色と背景色を切替",
                        "ko" => "전경색/배경색 전환",
                    },
                    keys: app.keymap.swap_colors,
                    detail: tr! {
                        "zh-Hans" => "一键互换当前前景色与背景色，方便双色交替上色与修补。",
                        "zh-Hant" => "一鍵互換目前前景色與背景色，方便雙色交替上色與修補。",
                        "en" => "Swap the primary and secondary colors instantly for rapid two-tone painting.",
                        "ja" => "現在の描画色と背景色を入れ替え、2 色を素早く使い分けます。",
                        "ko" => "현재 전경색과 배경색을 즉시 맞바꿔 두 색상을 빠르게 번갈아 사용합니다.",
                    },
                ) {
                    IconButton(
                        id: tab_rail_swap,
                        icon: "assets/icons/swap.svg",
                        font_size: 14,
                        height: 26,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "交换颜色", "zh-Hant" => "交換顏色", "en" => "Swap Colors", "ja" => "色切替", "ko" => "색상 전환" },
                    ) => app.swap_primary_secondary_colors()
                }
            }
        }
    }
}

/// Compact 46px phone left rail with daily tools, expandable full toolbox popover, and color swatch.
#[component]
pub fn compact_tool_rail(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: tool_rail, width: 46) {
            Column(gap: 2, padding_x: 3, padding_y: 4, align: center) {
                ScrollView(indicators: hidden) {
                    Column(gap: 2, align: center) {
                        tool_rail_cell(app: app, tool: CanvasTool::Selection)
                        tool_rail_cell(app: app, tool: CanvasTool::Pen)
                        tool_rail_cell(app: app, tool: CanvasTool::Spray)
                        tool_rail_cell(app: app, tool: CanvasTool::Scatter)
                        tool_rail_cell(app: app, tool: CanvasTool::Smudge)
                        tool_rail_cell(app: app, tool: CanvasTool::Grab)
                        tool_rail_cell(app: app, tool: CanvasTool::Eraser)
                        tool_rail_cell(app: app, tool: CanvasTool::Bucket)
                        tool_rail_cell(app: app, tool: CanvasTool::EncloseFill)
                        tool_rail_cell(app: app, tool: CanvasTool::Eyedropper)
                        tool_rail_cell(app: app, tool: CanvasTool::Hand)
                    }
                }
                Divider
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "展开全部 23 种工具",
                        "zh-Hant" => "展開全部 23 種工具",
                        "en" => "Show All 23 Tools",
                        "ja" => "全 23 ツールを表示",
                        "ko" => "전체 23개 도구 보기",
                    },
                    detail: tr! {
                        "zh-Hans" => "打开完整工具箱弹层，快速切换到任意绘画、选区与视图工具。",
                        "zh-Hant" => "開啟完整工具箱彈層，快速切換到任意繪畫、選區與檢視工具。",
                        "en" => "Open the full toolbox popover to switch to any painting, selection, or view tool.",
                        "ja" => "完全なツールボックスを開き、描画・選択・表示ツールを素早く切り替えます。",
                        "ko" => "전체 도구함 팝오버를 열어 모든 그리기·선택·보기 도구로 빠르게 전환합니다.",
                    },
                ) {
                    PopoverButton(
                        id: compact_more_tools,
                        icon: "ellipsis",
                        label: tr! { "zh-Hans" => "全部 23 工具", "zh-Hant" => "全部 23 工具", "en" => "All 23 Tools", "ja" => "全 23 ツール", "ko" => "전체 23개 도구" },
                        prominence: plain,
                        presented: draft.compact_all_tools_open,
                    ) {
                        Column(gap: 6, padding: 10, width: 220) {
                            Text(
                                content: tr! { "zh-Hans" => "工具箱", "zh-Hant" => "工具箱", "en" => "Tools", "ja" => "ツール", "ko" => "도구" },
                                style: caption,
                                bold: true,
                            )
                            Flow(gap: 4) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "图层移动",
                                        "zh-Hant" => "圖層移動",
                                        "en" => "Layer Adjust",
                                        "ja" => "レイヤー移動",
                                        "ko" => "레이어 이동",
                                    },
                                    keys: app.keymap.tool_layer_adjust,
                                    detail: tr! {
                                        "zh-Hans" => "有选区时，拖动当前图层的选中内容和选框。无选区时，移动所选图层。",
                                        "zh-Hant" => "有選區時，拖曳目前圖層的選取內容和選框。無選區時，移動所選圖層。",
                                        "en" => "Drag to move the selected pixels and outline on the active layer. With no selection, drag to move the selected layers.",
                                        "ja" => "選択範囲があるときは、現在のレイヤーの選択部分を枠ごとドラッグして移動します。選択範囲がないときは、選択中のレイヤーを移動します。",
                                        "ko" => "선택 영역이 있으면 현재 레이어의 선택한 픽셀과 테두리를 함께 드래그해 이동합니다. 선택 영역이 없으면 선택한 레이어를 이동합니다.",
                                    },
                                ) {
                                    Button(id: ct_v, label: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Move", "ja" => "移動", "ko" => "이동" }, variant: sharp_btn) => app.select_tool(CanvasTool::LayerAdjust)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "画笔",
                                        "zh-Hant" => "畫筆",
                                        "en" => "Pen",
                                        "ja" => "ペン",
                                        "ko" => "펜",
                                    },
                                    keys: app.keymap.tool_pen,
                                    detail: tr! {
                                        "zh-Hans" => "使用当前笔刷绘制连续笔触，支持压感、防抖与流线控制。",
                                        "zh-Hant" => "使用目前筆刷繪製連續筆觸，支援筆壓、防手震與流線控制。",
                                        "en" => "Paint continuous strokes with the active brush, supporting pressure, stabilizer, and streamline.",
                                        "ja" => "現在のブラシで滑らかな描線を描画します。筆圧・手ブレ補正・流線に対応します。",
                                        "ko" => "현재 브러시로 연속 필선을 그립니다. 필압, 손떨림 보정, 스트림라인을 지원합니다.",
                                    },
                                ) {
                                    Button(id: ct_b, label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }, variant: sharp_btn) => app.select_tool(CanvasTool::Pen)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "透视笔",
                                        "zh-Hant" => "透視筆",
                                        "en" => "Perspective Pen",
                                        "ja" => "パースペン",
                                        "ko" => "투시 펜",
                                    },
                                    keys: app.keymap.tool_perspective_pen,
                                    detail: tr! {
                                        "zh-Hans" => "沿透视尺辅助线绘制直线，先预览再落笔，确保精准对齐消失点。",
                                        "zh-Hant" => "沿透視尺輔助線繪製直線，先預覽再落筆，確保精準對齊消失點。",
                                        "en" => "Draw straight lines snapped to active perspective guides with live alignment preview.",
                                        "ja" => "パース補助線に沿って直線をプレビュー描画し、消失点へ正確に揃えます。",
                                        "ko" => "투시 안내선에 맞춰 직선을 미리 보며 소실점에 정확히 정렬해 그립니다.",
                                    },
                                ) {
                                    Button(id: ct_y, label: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Persp Pen", "ja" => "パースペン", "ko" => "투시 펜" }, variant: sharp_btn) => app.select_tool(CanvasTool::PerspectivePen)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "喷枪",
                                        "zh-Hant" => "噴槍",
                                        "en" => "Spray",
                                        "ja" => "エアブラシ",
                                        "ko" => "에어브러시",
                                    },
                                    keys: app.keymap.tool_spray,
                                    detail: tr! {
                                        "zh-Hans" => "喷洒柔和渐变或网点纸渐变，支持纯色与网点纸纹理。",
                                        "zh-Hant" => "噴灑柔和漸層或網點紙漸層，支援純色與網點紙紋理。",
                                        "en" => "Airbrush soft color gradients or variable-dot halftone screentones.",
                                        "ja" => "柔らかなグラデーションや網点トーンをエアブラシ描画します。",
                                        "ko" => "부드러운 그라데이션이나 망점 스크린톤을 분사합니다.",
                                    },
                                ) {
                                    Button(id: ct_j, label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, variant: sharp_btn) => app.select_tool(CanvasTool::Spray)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "散布",
                                        "zh-Hant" => "散布",
                                        "en" => "Scatter",
                                        "ja" => "散布",
                                        "ko" => "분산",
                                    },
                                    keys: app.keymap.tool_scatter,
                                    detail: tr! {
                                        "zh-Hans" => "散布圆形颗粒或树叶，快速绘制树叶、草丛与杂色质感。",
                                        "zh-Hant" => "散布圓形顆粒或樹葉，快速繪製樹葉、草叢與雜色質感。",
                                        "en" => "Scatter circles or botanical leaves to paint foliage, grass, and speckle noise.",
                                        "ja" => "円形や葉を散布し、葉・草むら・ノイズ質感を素早く描きます。",
                                        "ko" => "원형 입자나 나뭇잎을 분산해 잎, 풀, 노이즈 질감을 빠르게 그립니다.",
                                    },
                                ) {
                                    Button(id: ct_sc, label: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, variant: sharp_btn) => app.select_tool(CanvasTool::Scatter)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "涂抹",
                                        "zh-Hant" => "塗抹",
                                        "en" => "Smudge",
                                        "ja" => "指先",
                                        "ko" => "문지르기",
                                    },
                                    keys: app.keymap.tool_smudge,
                                    detail: tr! {
                                        "zh-Hans" => "模拟湿润马克笔实时混色：沿色块交界拖动即可混合两侧颜色，横穿时笔尖短暂带色，反复涂抹可拓宽柔和过渡。",
                                        "zh-Hant" => "模擬濕潤馬克筆即時混色：沿色塊交界拖曳即可混合兩側顏色，橫穿時筆尖短暫帶色，反覆塗抹可拓寬柔和過渡。",
                                        "en" => "Live wet-marker blending: drag along color edges to mix both sides, carry a touch of ink across boundaries, and widen soft transitions with repeated strokes.",
                                        "ja" => "湿ったマーカーのようにリアルタイム混色。色面の境界に沿ってなぞると両側が馴染み、横切るとペン先が一時的に色を運び、重ね塗りで柔らかな移行幅を広げられます。",
                                        "ko" => "젖은 마커처럼 실시간 혼색합니다. 색 경계를 따라 문지르면 양쪽 색이 섞이고, 가로지르면 펜촉이 잠시 색을 끌고 가며 반복할수록 부드러운 전환 폭이 넓어집니다.",
                                    },
                                ) {
                                    Button(id: ct_u, label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }, variant: sharp_btn) => app.select_tool(CanvasTool::Smudge)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "拖拽",
                                        "zh-Hant" => "拖曳",
                                        "en" => "Grab Warp",
                                        "ja" => "引き伸ばし",
                                        "ko" => "당기기",
                                    },
                                    keys: app.keymap.tool_grab,
                                    detail: tr! {
                                        "zh-Hans" => "按住一个点，拖动周围的画面。松手前可随时调整方向，拖回起点即可复原。",
                                        "zh-Hant" => "按住一個點，拖曳周圍的畫面。放開前可隨時調整方向，拖回起點即可復原。",
                                        "en" => "Drag one point to stretch nearby pixels. Return to the starting point to reset, or release to apply.",
                                        "ja" => "押した点をつかんで周囲を引き伸ばします。開始点に戻すと元に戻り、離すと確定します。",
                                        "ko" => "한 지점을 누른 채 주변을 당깁니다. 시작점으로 돌아가면 원래대로 돌아오고, 놓으면 적용됩니다.",
                                    },
                                ) {
                                    Button(id: ct_grab, label: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, variant: sharp_btn) => app.select_tool(CanvasTool::Grab)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "液化",
                                        "zh-Hant" => "液化",
                                        "en" => "Liquify",
                                        "ja" => "ゆがみ",
                                        "ko" => "유동화",
                                    },
                                    keys: app.keymap.tool_liquify,
                                    detail: tr! {
                                        "zh-Hans" => "支持推移、膨胀、收缩、旋转与局部恢复；连续液化全程从原图采样，切换工具前可随时刷回原状并逐笔撤销。",
                                        "zh-Hant" => "支援推移、膨脹、收縮、旋轉與局部恢復；連續液化全程從原圖取樣，切換工具前可隨時刷回原狀並逐筆復原。",
                                        "en" => "Push, expand, pinch, twirl, or locally restore pixels. Consecutive strokes sample from the original layer, undo stroke by stroke, and can be brushed back before switching tools.",
                                        "ja" => "移動・膨張・収縮・回転・部分復元に対応。連続変形時も元画像から直接サンプリングし、ツールを切り替える前なら部分復元や一筆ごとの取り消しができます。",
                                        "ko" => "밀기·팽창·수축·회전·부분 복원을 지원합니다. 연속 변형 시에도 원본 레이어에서 직접 샘플링하며, 도구를 바꾸기 전까지 부분 복원과 획별 실행 취소가 가능합니다.",
                                    },
                                ) {
                                    Button(id: ct_l, label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, variant: sharp_btn) => app.select_tool(CanvasTool::Liquify)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "曲线笔",
                                        "zh-Hant" => "曲線筆",
                                        "en" => "Curve Brush",
                                        "ja" => "曲線ブラシ",
                                        "ko" => "곡선 브러시",
                                    },
                                    keys: app.keymap.tool_curve_pen,
                                    detail: tr! {
                                        "zh-Hans" => "专为鼠标绘制平滑线稿设计：依次点击铺设弧线、拖动弯曲弧度，快速双击或按 Esc 结束落笔。",
                                        "zh-Hant" => "專為滑鼠繪製平滑線稿設計：依序點擊鋪設弧線、拖曳彎曲弧度，快速雙擊或按 Esc 結束落筆。",
                                        "en" => "Designed for smooth mouse line art: click to lay arcs, drag to bend curves, and double-click or press Esc to finish.",
                                        "ja" => "マウスで滑らかな線画を描くためのツール：順にクリックして弧を引き、ドラッグで曲率を調整、ダブルクリックまたは Esc で確定します。",
                                        "ko" => "마우스로 매끄러운 선화를 그리기 위한 도구: 차례로 클릭해 호를 잇고 드래그해 곡률을 조절하며, 더블클릭 또는 Esc로 마무리합니다.",
                                    },
                                ) {
                                    Button(id: ct_c, label: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }, variant: sharp_btn) => app.select_tool(CanvasTool::CurvePen)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "钢笔",
                                        "zh-Hant" => "鋼筆",
                                        "en" => "Pen Tool",
                                        "ja" => "ペン",
                                        "ko" => "펜 도구",
                                    },
                                    keys: app.keymap.tool_vector_pen,
                                    detail: tr! {
                                        "zh-Hans" => "Photoshop 风格贝塞尔钢笔：点击建尖角、拖拽拉手柄、Alt 断柄/转换、Cmd/Ctrl 调锚点，Cmd/Ctrl+Enter 转选区。",
                                        "zh-Hant" => "Photoshop 風格貝茲鋼筆：點擊建尖角、拖曳拉控制柄、Alt 斷柄/轉換、Cmd/Ctrl 調錨點，Cmd/Ctrl+Enter 轉選區。",
                                        "en" => "Photoshop-style Bézier pen: click for corners, drag for handles, Alt to break/convert handles, Cmd/Ctrl to move anchors, Cmd/Ctrl+Enter to make a selection.",
                                        "ja" => "Photoshop 風ベジェペン：クリックで角、ドラッグでハンドル作成、Alt で片側解除・変換、Cmd/Ctrl でアンカー移動、Cmd/Ctrl+Enter で選択範囲化。",
                                        "ko" => "Photoshop 스타일 베지어 펜: 클릭으로 각진 점, 드래그로 핸들 생성, Alt로 핸들 분리/전환, Cmd/Ctrl로 앵커 이동, Cmd/Ctrl+Enter로 선택 영역 변환.",
                                    },
                                ) {
                                    Button(id: ct_p, label: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }, variant: sharp_btn) => app.select_tool(CanvasTool::VectorPen)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "形状",
                                        "zh-Hant" => "形狀",
                                        "en" => "Shape",
                                        "ja" => "図形",
                                        "ko" => "도형",
                                    },
                                    keys: app.keymap.tool_shape,
                                    detail: tr! {
                                        "zh-Hans" => "绘制矩形、椭圆、三角形或直线段，可自由切换描边轮廓与实心填充。",
                                        "zh-Hant" => "繪製矩形、橢圓、三角形或直線段，可自由切換描邊輪廓與實心填滿。",
                                        "en" => "Draw rectangles, ellipses, triangles, or straight lines as outlines or solid fills.",
                                        "ja" => "矩形・楕円・三角形・直線を描画し、輪郭線と塗りつぶしを切り替えられます。",
                                        "ko" => "사각형, 타원, 삼각형, 직선을 윤곽선 또는 단색 채우기 형태로 그립니다.",
                                    },
                                ) {
                                    Button(id: ct_r, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }, variant: sharp_btn) => app.select_tool(CanvasTool::Shape)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "橡皮擦",
                                        "zh-Hant" => "橡皮擦",
                                        "en" => "Eraser",
                                        "ja" => "消しゴム",
                                        "ko" => "지우개",
                                    },
                                    keys: app.keymap.tool_eraser,
                                    detail: tr! {
                                        "zh-Hans" => "擦除当前图层像素内容，支持精密刻度与多档量程调节尺寸。",
                                        "zh-Hant" => "擦除目前圖層像素內容，支援精密刻度與多檔量程調節尺寸。",
                                        "en" => "Erase pixels on the active layer with adjustable size presets and slider ranges.",
                                        "ja" => "現在のレイヤーのピクセルを消去します。サイズや範囲を自在に調整できます。",
                                        "ko" => "현재 레이어의 픽셀을 지우며 크기 프리셋과 슬라이더 범위를 조절할 수 있습니다.",
                                    },
                                ) {
                                    Button(id: ct_e, label: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }, variant: sharp_btn) => app.select_tool(CanvasTool::Eraser)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "交叉线橡皮",
                                        "zh-Hant" => "交叉線橡皮",
                                        "en" => "Intersect Eraser",
                                        "ja" => "交差線消しゴム",
                                        "ko" => "교차선 지우개",
                                    },
                                    keys: app.keymap.tool_intersect_eraser,
                                    detail: tr! {
                                        "zh-Hans" => "松手后自动擦除碰到的整段线条，并精准止步于与其他线条的交叉点（自动处理抗锯齿）。",
                                        "zh-Hant" => "鬆手後自動擦除碰到的整段線條，並精準止步於與其他線條的交叉點（自動處理抗鋸齒）。",
                                        "en" => "On release, erases touched line segments cleanly up to their intersections with other lines, preserving antialiasing.",
                                        "ja" => "離したときに触れた線を他線との交点まで自動で消去し、アンチエイリアスも滑らかに保ちます。",
                                        "ko" => "손을 떼면 닿은 선을 다른 선과의 교차점까지 자동으로 지우며 안티앨리어싱을 자연스럽게 유지합니다.",
                                    },
                                ) {
                                    Button(id: ct_ie, label: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }, variant: sharp_btn) => app.select_tool(CanvasTool::IntersectEraser)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "油漆桶",
                                        "zh-Hant" => "油漆桶",
                                        "en" => "Bucket",
                                        "ja" => "塗りつぶし",
                                        "ko" => "채우기",
                                    },
                                    keys: app.keymap.tool_bucket,
                                    detail: tr! {
                                        "zh-Hans" => "在闭合区域内填充当前前景色，支持容差、闭合间隙与吞并色线。",
                                        "zh-Hant" => "在閉合區域內填充目前前景色，支援容差、閉合間隙與吞併色線。",
                                        "en" => "Fill enclosed areas with the foreground color, with tolerance, gap closing, and color-line swallow.",
                                        "ja" => "閉じた領域を描画色で塗りつぶします。許容値・隙間閉じ・色線塗りに対応します。",
                                        "ko" => "닫힌 영역을 전경색으로 채우며 허용치·틈새 닫기·색선 포함 채우기를 지원합니다.",
                                    },
                                ) {
                                    Button(id: ct_g, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "バケツ", "ko" => "채우기" }, variant: sharp_btn) => app.select_tool(CanvasTool::Bucket)
                                }
                                Tooltip(
                                    content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" },
                                    keys: app.keymap.tool_enclose_fill,
                                    detail: tr! { "zh-Hans" => "围住涂抹铺底色，穿线涂抹填充划过的区域。落笔时按住 Shift 可临时切换模式。", "zh-Hant" => "圍住塗抹鋪底色，穿線塗抹填滿劃過的區域。落筆時按住 Shift 可暫時切換模式。", "en" => "Enclose areas to lay down a base color or cross them to recolor them. Hold Shift when starting a stroke to switch modes temporarily.", "ja" => "囲って下塗りするか、なぞって複数の領域を塗ります。Shift を押しながら描き始めると一時的にモードが切り替わります。", "ko" => "선화를 둘러 밑색을 칠하거나 가로지른 영역을 채웁니다. Shift를 누른 채 그리기 시작하면 모드가 일시적으로 전환됩니다." },
                                ) {
                                    Button(id: ct_ef, label: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }, variant: sharp_btn) => app.select_tool(CanvasTool::EncloseFill)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "魔棒",
                                        "zh-Hant" => "魔棒",
                                        "en" => "Magic Wand",
                                        "ja" => "自動選択",
                                        "ko" => "자동 선택",
                                    },
                                    keys: app.keymap.tool_magic_wand,
                                    detail: tr! {
                                        "zh-Hans" => "根据点击位置的颜色相似度自动生成选区，可调节容差范围。",
                                        "zh-Hant" => "根據點擊位置的顏色相似度自動產生選區，可調節容差範圍。",
                                        "en" => "Automatically create a selection from similarly colored pixels based on tolerance.",
                                        "ja" => "クリックした色との近似度に応じて選択範囲を自動作成します。",
                                        "ko" => "클릭한 위치의 색상 유사도와 허용치에 따라 선택 영역을 자동 생성합니다.",
                                    },
                                ) {
                                    Button(id: ct_w, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Wand", "ja" => "自動選択", "ko" => "자동 선택" }, variant: sharp_btn) => app.select_tool(CanvasTool::MagicWand)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "吸管",
                                        "zh-Hant" => "吸管",
                                        "en" => "Eyedropper",
                                        "ja" => "スポイト",
                                        "ko" => "스포이드",
                                    },
                                    keys: app.keymap.tool_eyedropper,
                                    detail: tr! {
                                        "zh-Hans" => "拾取画布任意位置的颜色并立即设置为当前前景色。",
                                        "zh-Hant" => "拾取畫布任意位置的顏色並立即設為目前前景色。",
                                        "en" => "Sample any pixel color from the canvas and set it as the active foreground color.",
                                        "ja" => "キャンバス上の任意の色を吸い取り、現在の描画色として設定します。",
                                        "ko" => "캔버스의 원하는 위치에서 색상을 추출해 즉시 현재 전경색으로 설정합니다.",
                                    },
                                ) {
                                    Button(id: ct_i, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedrop", "ja" => "スポイト", "ko" => "스포이드" }, variant: sharp_btn) => app.select_tool(CanvasTool::Eyedropper)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "选区",
                                        "zh-Hant" => "選區",
                                        "en" => "Selection",
                                        "ja" => "選択範囲",
                                        "ko" => "선택 영역",
                                    },
                                    keys: app.keymap.tool_selection,
                                    detail: tr! {
                                        "zh-Hans" => "创建矩形、椭圆或多边形套索选区，用于局部绘制、移动或裁剪。",
                                        "zh-Hant" => "建立矩形、橢圓或多邊形套索選區，用於局部繪製、移動或裁剪。",
                                        "en" => "Create rectangular, elliptical, or polygon lasso selections to isolate edits.",
                                        "ja" => "矩形・楕円・多角形投げ縄で選択範囲を作成し、部分編集や移動に活用します。",
                                        "ko" => "사각형·타원·다각형 올가미 선택 영역을 만들어 부분 편집이나 이동에 활용합니다.",
                                    },
                                ) {
                                    Button(id: ct_m, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Select", "ja" => "選択", "ko" => "선택" }, variant: sharp_btn) => app.select_tool(CanvasTool::Selection)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "套索",
                                        "zh-Hant" => "套索",
                                        "en" => "Lasso",
                                        "ja" => "投げ縄",
                                        "ko" => "올가미",
                                    },
                                    keys: app.keymap.tool_lasso,
                                    detail: tr! {
                                        "zh-Hans" => "手绘自由圈选任意轮廓选区，松手即自动闭合生成蚂蚁线选区。",
                                        "zh-Hant" => "手繪自由圈選任意輪廓選區，放開即自動閉合產生螞蟻線選區。",
                                        "en" => "Draw a freehand selection loop that closes automatically into marching ants on release.",
                                        "ja" => "フリーハンドで自由に囲んで選択範囲を作成し、離すと自動で閉じて選択します。",
                                        "ko" => "자유롭게 그려 원하는 윤곽을 선택하며, 손을 떼면 자동으로 닫혀 선택 영역이 생성됩니다.",
                                    },
                                ) {
                                    Button(id: ct_lasso, label: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }, variant: sharp_btn) => app.select_tool(CanvasTool::Lasso)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "选区笔",
                                        "zh-Hant" => "選區筆",
                                        "en" => "Selection Pen",
                                        "ja" => "選択ペン",
                                        "ko" => "선택 펜",
                                    },
                                    keys: app.keymap.tool_selection_pen,
                                    detail: tr! {
                                        "zh-Hans" => "像画笔一样涂抹增加或擦除选区，可调尺寸，按住 Alt/Option 可临时切换擦除。",
                                        "zh-Hant" => "像畫筆一樣塗抹增加或擦除選區，可調尺寸，按住 Alt/Option 可臨時切換擦除。",
                                        "en" => "Paint like a brush to add or erase selections with adjustable size; hold Alt/Option to temporarily toggle erase.",
                                        "ja" => "ブラシのように塗って選択範囲を追加・消去できます。サイズ調整が可能で、Alt/Option キーを押している間は一時的に消去へ切り替わります。",
                                        "ko" => "브러시처럼 칠해 선택 영역을 추가하거나 지우며 크기를 조절할 수 있습니다. Alt/Option 키를 누르면 임시로 지우기로 전환됩니다.",
                                    },
                                ) {
                                    Button(id: ct_s, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Sel Pen", "ja" => "選択ペン", "ko" => "선택 펜" }, variant: sharp_btn) => app.select_tool(CanvasTool::SelectionPen)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "文本",
                                        "zh-Hant" => "文字",
                                        "en" => "Text",
                                        "ja" => "テキスト",
                                        "ko" => "텍스트",
                                    },
                                    keys: app.keymap.tool_text,
                                    detail: tr! {
                                        "zh-Hans" => "在画布上插入可编辑文本并切换字体样式，支持打开 3D 艺术字工坊。",
                                        "zh-Hant" => "在畫布上插入可編輯文字並切換字體樣式，支援開啟 3D 藝術字工坊。",
                                        "en" => "Insert text onto the canvas with custom fonts, or launch the 3D Art Text generator.",
                                        "ja" => "キャンバスに文字を挿入してフォントを設定し、3D テキスト工房も開けます。",
                                        "ko" => "캔버스에 텍스트를 삽입하고 글꼴을 변경하거나 3D 아트 텍스트 생성기를 엽니다.",
                                    },
                                ) {
                                    Button(id: ct_t, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }, variant: sharp_btn) => app.select_tool(CanvasTool::Text)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "抓手",
                                        "zh-Hant" => "抓手",
                                        "en" => "Hand",
                                        "ja" => "手のひら",
                                        "ko" => "손바닥",
                                    },
                                    keys: app.keymap.tool_hand,
                                    detail: tr! {
                                        "zh-Hans" => "按住拖拽画布平移视图，快速浏览大尺寸画布的不同局部区域。",
                                        "zh-Hant" => "按住拖曳畫布平移檢視，快速瀏覽大尺寸畫布的不同局部區域。",
                                        "en" => "Drag to pan the canvas viewport smoothly without affecting any layer content.",
                                        "ja" => "キャンバスをドラッグして表示位置を移動し、細部を自在に確認します。",
                                        "ko" => "캔버스를 드래그해 화면을 부드럽게 이동하며 원하는 영역을 살펴봅니다.",
                                    },
                                ) {
                                    Button(id: ct_h, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }, variant: sharp_btn) => app.select_tool(CanvasTool::Hand)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "旋转视图",
                                        "zh-Hant" => "旋轉檢視",
                                        "en" => "Rotate View",
                                        "ja" => "回転表示",
                                        "ko" => "화면 회전",
                                    },
                                    keys: app.keymap.tool_rotate,
                                    detail: tr! {
                                        "zh-Hans" => "自由旋转画布预览角度以配合顺手运笔方向，不会修改原图像素。",
                                        "zh-Hant" => "自由旋轉畫布預覽角度以配合順手運筆方向，不會修改原圖像素。",
                                        "en" => "Rotate the canvas view for ergonomic sketching angles without altering pixels.",
                                        "ja" => "描きやすい角度へキャンバス表示を自由に回転します。元画像は変化しません。",
                                        "ko" => "원본 픽셀을 바꾸지 않고 그리기 편한 각도로 캔버스 표시만 자유롭게 회전합니다.",
                                    },
                                ) {
                                    Button(id: ct_o, label: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate", "ja" => "回転", "ko" => "회전" }, variant: sharp_btn) => app.select_tool(CanvasTool::Rotate)
                                }
                            }
                        }
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "前景色",
                        "zh-Hant" => "前景色",
                        "en" => "Foreground Color",
                        "ja" => "描画色",
                        "ko" => "전경색",
                    },
                    detail: tr! {
                        "zh-Hans" => "点击打开取色器调整当前主绘制颜色，用于画笔、填充与文本。",
                        "zh-Hant" => "點擊開啟取色器調整目前主繪製顏色，用於畫筆、填色與文字。",
                        "en" => "Click to pick the active primary color used by brushes, fills, and text.",
                        "ja" => "クリックしてカラーピッカーを開き、ブラシや塗りつぶしに使う描画色を選びます。",
                        "ko" => "클릭하여 색상 선택기를 열고 브러시·채우기·텍스트의 주 색상을 설정합니다.",
                    },
                ) {
                    ColorPicker(
                        id: ph_rail_fg,
                        label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                        label_hidden: true,
                        width: 24,
                        height: 24,
                        corner: 1,
                        current: app.color.primary_argb,
                    ) => app.set_primary_color_argb(app.color.primary_argb)
                }
            }
        }
    }
}
