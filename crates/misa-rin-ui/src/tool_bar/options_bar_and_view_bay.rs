//! Top 34px tool options bar shell, view inspection bay, and brush/perspective/symmetry popovers.

use super::{
    bucket_options_inline, bucket_options_inline_props, bucket_texture_picker_trigger,
    bucket_texture_picker_trigger_props, crop_actions, crop_actions_props, crop_options_inline,
    crop_options_inline_props, eraser_options_inline, eraser_options_inline_props,
    grab_size_control, grab_size_control_props, lasso_options_inline, lasso_options_inline_props,
    liquify_options_inline, liquify_options_inline_props, pen_options_inline,
    pen_options_inline_props, rotate_options_inline, rotate_options_inline_props,
    selection_options_inline, selection_options_inline_props, selection_pen_options_inline,
    selection_pen_options_inline_props, shape_options_inline, shape_options_inline_props,
    smudge_options_inline, smudge_options_inline_props, text_options_inline,
    text_options_inline_props, vector_pen_options_inline, vector_pen_options_inline_props,
    wand_options_inline, wand_options_inline_props,
};
use crate::enclose_fill::{enclose_options_inline, enclose_options_inline_props};
use crate::panels::{brush_quick_panel, brush_quick_panel_props};
use crate::spray_scatter::{
    scatter_options_inline, scatter_options_inline_props, scatter_texture_picker_trigger,
    scatter_texture_picker_trigger_props, spray_options_inline, spray_options_inline_props,
    spray_texture_picker_trigger, spray_texture_picker_trigger_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool, PerspectiveMode, SymmetryMode};

/// Direction-1 34px precision scale track & view inspection bar:
/// - Left: active brush selector popover (Pen / PerspectivePen / CurvePen / SelectionPen / Shape) or tool title
/// - Center: horizontal scrollable precision scale tracks & tool options for the active tool
/// - Right: hard-bordered view inspection bay (`透视尺` | `水平镜像` | `像素网格` | `黑白校色`)
#[component]
pub fn tool_options_bar(app: misarin::Client) -> impl View {
    ui! {
        tool_options_bar_inner(app: app, compact_bay: false)
    }
}

/// Compact/medium half-screen variant of `tool_options_bar`: keeps 100% of the
/// center tool parameter scrub boxes visible by switching the right-hand View
/// Inspection Bay to compact icon toggles with active badges (~148px vs ~470px).
#[component]
pub fn tool_options_bar_compact(app: misarin::Client) -> impl View {
    ui! {
        tool_options_bar_inner(app: app, compact_bay: true)
    }
}

#[component(cached)]
pub fn tool_options_bar_inner(
    app: misarin::Client,
    compact_bay: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: tool_strip, height: 34) {
            Row(gap: 8, padding_x: 10, padding_y: 0, height: 34, align: center) {
                // Left zone: brush preset selector or current tool label
                if app.canvas_controls.active_tool == CanvasTool::Pen
                    || app.canvas_controls.active_tool == CanvasTool::PerspectivePen
                    || app.canvas_controls.active_tool == CanvasTool::CurvePen
                    || app.canvas_controls.active_tool == CanvasTool::SelectionPen
                    || app.canvas_controls.active_tool == CanvasTool::Shape
                {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "笔刷预设",
                            "zh-Hant" => "筆刷預設",
                            "en" => "Brush Preset",
                            "ja" => "ブラシプリセット",
                            "ko" => "브러시 프리셋",
                        },
                        detail: tr! {
                            "zh-Hans" => "点击快速切换当前笔刷，或打开笔刷库调整间距、流量与形状。",
                            "zh-Hant" => "點擊快速切換目前筆刷，或開啟筆刷庫調整間距、流量與形狀。",
                            "en" => "Click to switch active brush presets or open the brush library to edit parameters.",
                            "ja" => "クリックして現在のブラシを切り替え、ブラシライブラリで設定を編集します。",
                            "ko" => "클릭하여 현재 브러시를 전환하거나 브러시 라이브러리에서 세부 속성을 편집합니다.",
                        },
                    ) {
                        Stack(variant: topbar_ctrl_box, height: 28) {
                            Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                                Button(
                                    id: top_brush_preview_btn,
                                    label: app.selected_brush_name,
                                    height: 24,
                                    variant: swatch_btn,
                                ) {
                                    Row(gap: 0, padding_x: 4, padding_y: 0, height: 24, align: center) {
                                        Image(
                                            source: app.selected_brush_preview_url,
                                            width: 68,
                                            height: 18,
                                            fit: contain,
                                            rendering: template,
                                            label: app.selected_brush_name,
                                        )
                                    }
                                } => draft.brush_pop_open.toggle()
                                PopoverButton(
                                    id: top_brush_picker,
                                    label: app.selected_brush_name,
                                    height: 26,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.brush_pop_open,
                                ) {
                                    brush_picker_popover(app: app)
                                }
                            }
                        }
                    }
                } else if app.canvas_controls.active_tool == CanvasTool::Bucket {
                    bucket_texture_picker_trigger(app: app)
                } else if app.canvas_controls.active_tool == CanvasTool::Spray {
                    spray_texture_picker_trigger(app: app)
                } else if app.canvas_controls.active_tool == CanvasTool::Scatter {
                    scatter_texture_picker_trigger(app: app)
                } else if app.canvas_controls.active_tool != CanvasTool::EncloseFill {
                    Text(
                        content: tr! {
                            "zh-Hans" => "{tool}",
                            "zh-Hant" => "{tool}",
                            "en" => "{tool}",
                            "ja" => "{tool}",
                            "ko" => "{tool}";
                            tool: app.canvas_controls.active_tool
                        },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                }

                // Freehand fill starts with a mode picker that already names the tool.
                if app.canvas_controls.active_tool != CanvasTool::EncloseFill {
                    Divider
                }

                // Center zone: tool-specific precision controls
                ScrollView(axis: horizontal, indicators: mouse, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 8, height: 34, align: center) {
                        match app.canvas_controls.active_tool {
                            CanvasTool::Pen => {
                                pen_options_inline(app: app)
                            }
                            CanvasTool::PerspectivePen => {
                                pen_options_inline(app: app)
                            }
                            CanvasTool::CurvePen => {
                                pen_options_inline(app: app)
                            }
                            CanvasTool::VectorPen => {
                                vector_pen_options_inline(app: app)
                            }
                            CanvasTool::Eraser => {
                                eraser_options_inline(app: app)
                            }
                            CanvasTool::IntersectEraser => {
                                eraser_options_inline(app: app)
                            }
                            CanvasTool::Spray => {
                                spray_options_inline(app: app)
                            }
                            CanvasTool::Scatter => {
                                scatter_options_inline(app: app)
                            }
                            CanvasTool::Smudge => {
                                smudge_options_inline(app: app)
                            }
                            CanvasTool::Grab => {
                                grab_size_control(app: app)
                            }
                            CanvasTool::Liquify => {
                                liquify_options_inline(app: app)
                            }
                            CanvasTool::Shape => {
                                shape_options_inline(app: app)
                            }
                            CanvasTool::Bucket => {
                                bucket_options_inline(app: app)
                            }
                            CanvasTool::EncloseFill => {
                                enclose_options_inline(app: app)
                            }
                            CanvasTool::MagicWand => {
                                wand_options_inline(app: app)
                            }
                            CanvasTool::Selection => {
                                selection_options_inline(app: app)
                            }
                            CanvasTool::Lasso => {
                                lasso_options_inline(app: app)
                            }
                            CanvasTool::SelectionPen => {
                                selection_pen_options_inline(app: app)
                            }
                            CanvasTool::Crop => {
                                crop_options_inline(app: app)
                            }
                            CanvasTool::LayerAdjust => {
                                Row(gap: 8, align: center) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "裁剪超界画面",
                                            "zh-Hant" => "裁剪超界畫面",
                                            "en" => "Crop Outside Canvas",
                                            "ja" => "キャンバス外を切り抜く",
                                            "ko" => "캔버스 밖 자르기",
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "松手时裁掉移出画布的部分。有选区时只裁选中的内容，关闭则保留画外内容。",
                                            "zh-Hant" => "放開時裁掉移出畫布的部分。有選區時只裁選取的內容，關閉則保留畫布外的內容。",
                                            "en" => "On release, crop pixels moved outside the canvas. An active selection limits cropping to the selected content. Turn off to keep off-canvas pixels.",
                                            "ja" => "ドラッグ終了時にキャンバス外に移動した部分を切り取ります。選択範囲がある場合は選択内容だけが対象です。オフにすると範囲外の内容も保持します。",
                                            "ko" => "드래그를 마치면 캔버스 밖으로 옮긴 부분을 잘라냅니다. 선택 영역이 있으면 선택한 내용만 자릅니다. 끄면 캔버스 밖의 내용도 유지합니다.",
                                        },
                                    ) {
                                        Switch(
                                            id: la_crop,
                                            label: tr! { "zh-Hans" => "裁剪超界", "zh-Hant" => "裁剪超界", "en" => "Crop Outside", "ja" => "キャンバス外切抜", "ko" => "밖 자르기" },
                                            checked: app.tools.layer_adjust_crop_outside,
                                            style: checkbox,
                                        ) => app.set_layer_adjust_crop_outside(app.tools.layer_adjust_crop_outside)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "自由变换",
                                            "zh-Hant" => "自由變形",
                                            "en" => "Free Transform",
                                            "ja" => "自由変形",
                                            "ko" => "자유 변형",
                                        },
                                        keys: app.keymap.mb_free_transform,
                                        detail: tr! {
                                            "zh-Hans" => "进入自由变换模式，对当前图层或选区进行缩放、旋转与移动。",
                                            "zh-Hant" => "進入自由變形模式，對目前圖層或選區進行縮放、旋轉與移動。",
                                            "en" => "Enter free transform mode to scale, rotate, and reposition the layer or selection.",
                                            "ja" => "自由変形モードに入り、現在のレイヤーや選択範囲を拡大縮小・回転・移動します。",
                                            "ko" => "자유 변형 모드로 진입해 현재 레이어나 선택 영역을 크기 조절·회전·이동합니다.",
                                        },
                                    ) {
                                        Button(
                                            id: la_ft_btn,
                                            label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                                            height: 26,
                                            variant: sharp_btn,
                                        ) => app.begin_free_transform()
                                    }
                                }
                            }
                            CanvasTool::Rotate => {
                                rotate_options_inline(app: app)
                            }
                            CanvasTool::Text => {
                                text_options_inline(app: app)
                            }
                            CanvasTool::Eyedropper => {
                                Row(gap: 8, align: center) {
                                    Text(content: app.color.primary_hex, style: code, lines: 1)
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "无视图层效果",
                                            "zh-Hant" => "無視圖層效果",
                                            "en" => "Ignore Layer Effects",
                                            "ja" => "レイヤー効果を無視",
                                            "ko" => "레이어 효과 무시",
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "开启后直接吸取图层原始颜色，忽略正片叠底等混合模式、不透明度与剪贴蒙版叠加效果。",
                                            "zh-Hant" => "開啟後直接吸取圖層原始顏色，忽略色彩增值等混合模式、不透明度與剪裁遮色片疊加效果。",
                                            "en" => "Sample raw layer pixels directly, ignoring blend modes (such as Multiply), layer opacity, and clipping masks.",
                                            "ja" => "オンにすると乗算などの合成モード・不透明度・クリッピングマスクを無視してレイヤー本来の色を採取します。",
                                            "ko" => "켜면 곱하기 등의 혼합 모드, 불투명도, 클리핑 마스크를 무시하고 레이어의 원본 색상을 추출합니다.",
                                        },
                                    ) {
                                        Switch(
                                            id: eye_ignore_fx,
                                            label: tr! {
                                                "zh-Hans" => "无视图层效果",
                                                "zh-Hant" => "無視圖層效果",
                                                "en" => "Ignore Layer Effects",
                                                "ja" => "レイヤー効果を無視",
                                                "ko" => "레이어 효과 무시",
                                            },
                                            checked: app.tools.eyedropper_ignore_layer_effects,
                                            style: checkbox,
                                        ) => app.set_eyedropper_ignore_layer_effects(app.tools.eyedropper_ignore_layer_effects)
                                    }
                                }
                            }
                            CanvasTool::Hand => {
                                Row(gap: 8, align: center) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "复位视图",
                                            "zh-Hant" => "重設檢視",
                                            "en" => "Reset View",
                                            "ja" => "表示をリセット",
                                            "ko" => "보기 초기화",
                                        },
                                        keys: "cmd+0",
                                        detail: tr! {
                                            "zh-Hans" => "将画布缩放比例、位置与旋转角度一键恢复为默认居中视图。",
                                            "zh-Hant" => "將畫布縮放比例、位置與旋轉角度一鍵恢復為預設置中檢視。",
                                            "en" => "Restore canvas zoom, pan position, and rotation to the centered default view.",
                                            "ja" => "キャンバスの拡大率・位置・回転角度を初期の中央表示へ戻します。",
                                            "ko" => "캔버스의 배율, 위치, 회전 각도를 기본 중앙 보기로 되돌립니다.",
                                        },
                                    ) {
                                        Button(
                                            id: view_reset_inline,
                                            label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" },
                                            height: 26,
                                            variant: sharp_btn,
                                        ) => app.reset_view()
                                    }
                                }
                            }
                        }
                    }
                }

                Divider

                // Right zone: 1px hard-bordered View Inspection Bay
                if app.crop.active {
                    crop_actions(app: app)
                } else if compact_bay {
                    view_inspection_bay_compact(app: app)
                } else {
                    view_inspection_bay(app: app)
                }
            }
        }
    }
}

/// Compact icon-focused View Inspection Bay for `medium` / `compact` half-screen widths:
/// preserves all 5 view proof controls, tooltips, shortcut hints, and active mode badges
/// while saving ~320px so center tool parameter boxes are never squeezed out.
#[component]
pub fn view_inspection_bay_compact(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: view_group_frame, height: 28) {
            Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "透视尺",
                        "zh-Hant" => "透視尺",
                        "en" => "Perspective Ruler",
                        "ja" => "パース定規",
                        "ko" => "투시 자",
                    },
                    detail: tr! {
                        "zh-Hans" => "开启或切换一点、两点、三点透视辅助线，配合透视笔精准构图。",
                        "zh-Hant" => "開啟或切換一點、兩點、三點透視輔助線，配合透視筆精準構圖。",
                        "en" => "Toggle or switch 1-point, 2-point, and 3-point perspective guides for aligned strokes.",
                        "ja" => "1点・2点・3点透視ガイドを切り替え、パースペンと合わせて正確に作図します。",
                        "ko" => "1점·2점·3점 투시 안내선을 켜거나 전환해 투시 펜과 함께 정밀하게 그립니다.",
                    },
                ) {
                    Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                        PopoverButton(
                            id: view_persp_pop_c,
                            icon: "assets/icons/perspective.svg",
                            label: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                            height: 24,
                            prominence: plain,
                            placement: below,
                            presented: draft.persp_pop_open,
                        ) {
                            perspective_popover(app: app)
                        }
                        match app.perspective.mode {
                            PerspectiveMode::Off => {}
                            PerspectiveMode::OnePoint => {
                                Button(
                                    id: persp_badge_1p_c,
                                    label: tr! { "zh-Hans" => "1点", "zh-Hant" => "1點", "en" => "1P", "ja" => "1点", "ko" => "1점" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "1点", "zh-Hant" => "1點", "en" => "1P", "ja" => "1点", "ko" => "1점" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.persp_pop_open.toggle()
                            }
                            PerspectiveMode::TwoPoint => {
                                Button(
                                    id: persp_badge_2p_c,
                                    label: tr! { "zh-Hans" => "2点", "zh-Hant" => "2點", "en" => "2P", "ja" => "2点", "ko" => "2점" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "2点", "zh-Hant" => "2點", "en" => "2P", "ja" => "2点", "ko" => "2점" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.persp_pop_open.toggle()
                            }
                            PerspectiveMode::ThreePoint => {
                                Button(
                                    id: persp_badge_3p_c,
                                    label: tr! { "zh-Hans" => "3点", "zh-Hant" => "3點", "en" => "3P", "ja" => "3点", "ko" => "3점" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "3点", "zh-Hant" => "3點", "en" => "3P", "ja" => "3点", "ko" => "3점" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.persp_pop_open.toggle()
                            }
                        }
                    }
                }

                Divider

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "对称绘画",
                        "zh-Hant" => "對稱繪畫",
                        "en" => "Symmetry Painting",
                        "ja" => "対称描画",
                        "ko" => "대칭 그리기",
                    },
                    detail: tr! {
                        "zh-Hans" => "点击选择对称模式，让每一笔沿对称轴镜像或绕中心重复绘制。",
                        "zh-Hant" => "點選對稱模式，讓每一筆沿對稱軸鏡射或繞中心重複繪製。",
                        "en" => "Choose a mode to mirror each stroke across an axis or repeat it around a center point.",
                        "ja" => "モードを選ぶと、描いた線が軸を挟んで反転したり、中心の周りに繰り返し描かれたりします。",
                        "ko" => "모드를 선택하면 각 획을 대칭축에 맞춰 반사하거나 중심점 주위에 반복해서 그립니다.",
                    },
                ) {
                    Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                        PopoverButton(
                            id: view_sym_pop_c,
                            icon: "assets/icons/mirror_h.svg",
                            label: tr! { "zh-Hans" => "对称绘画", "zh-Hant" => "對稱繪畫", "en" => "Symmetry Painting", "ja" => "対称描画", "ko" => "대칭 그리기" },
                            height: 24,
                            prominence: plain,
                            placement: below,
                            presented: draft.symmetry_pop_open,
                        ) {
                            symmetry_popover(app: app)
                        }
                        match app.symmetry.mode {
                            SymmetryMode::Off => {}
                            SymmetryMode::Vertical => {
                                Button(
                                    id: sym_badge_v_c,
                                    label: tr! { "zh-Hans" => "V", "zh-Hant" => "V", "en" => "V", "ja" => "V", "ko" => "V" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "V", "zh-Hant" => "V", "en" => "V", "ja" => "V", "ko" => "V" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.symmetry_pop_open.toggle()
                            }
                            SymmetryMode::Horizontal => {
                                Button(
                                    id: sym_badge_h_c,
                                    label: tr! { "zh-Hans" => "H", "zh-Hant" => "H", "en" => "H", "ja" => "H", "ko" => "H" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "H", "zh-Hant" => "H", "en" => "H", "ja" => "H", "ko" => "H" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.symmetry_pop_open.toggle()
                            }
                            SymmetryMode::Both => {
                                Button(
                                    id: sym_badge_both_c,
                                    label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.symmetry_pop_open.toggle()
                            }
                            SymmetryMode::Radial => {
                                Button(
                                    id: sym_badge_rad_c,
                                    label: tr! {
                                        "zh-Hans" => "{n}×",
                                        "zh-Hant" => "{n}×",
                                        "en" => "{n}×",
                                        "ja" => "{n}×",
                                        "ko" => "{n}×";
                                        n: app.symmetry.radial_count
                                    },
                                    height: 24,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{n}×",
                                            "zh-Hant" => "{n}×",
                                            "en" => "{n}×",
                                            "ja" => "{n}×",
                                            "ko" => "{n}×";
                                            n: app.symmetry.radial_count
                                        },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.symmetry_pop_open.toggle()
                            }
                        }
                    }
                }

                Divider

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "水平镜像",
                        "zh-Hant" => "水平鏡像",
                        "en" => "Horizontal Mirror",
                        "ja" => "左右反転表示",
                        "ko" => "좌우 반전 보기",
                    },
                    keys: app.keymap.mirror,
                ) {
                    if app.view.mirror_preview {
                        IconButton(
                            id: f_mirror_on_c,
                            icon: "assets/icons/mirror_h.svg",
                            font_size: 13,
                            height: 24,
                            variant: sharp_tool_active,
                            label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror", "ja" => "左右反転", "ko" => "좌우반전" },
                        ) => app.toggle_mirror_preview()
                    } else {
                        IconButton(
                            id: f_mirror_off_c,
                            icon: "assets/icons/mirror_h.svg",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror", "ja" => "左右反転", "ko" => "좌우반전" },
                        ) => app.toggle_mirror_preview()
                    }
                }

                Divider

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "像素网格",
                        "zh-Hant" => "像素網格",
                        "en" => "Pixel Grid",
                        "ja" => "ピクセルグリッド",
                        "ko" => "픽셀 격자",
                    },
                    keys: app.keymap.pixel_grid,
                ) {
                    if app.view.pixel_grid_visible {
                        IconButton(
                            id: q_grid_on_c,
                            icon: "assets/icons/pixel_grid.svg",
                            font_size: 13,
                            height: 24,
                            variant: sharp_tool_active,
                            label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" },
                        ) => app.toggle_pixel_grid()
                    } else {
                        IconButton(
                            id: q_grid_off_c,
                            icon: "assets/icons/pixel_grid.svg",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" },
                        ) => app.toggle_pixel_grid()
                    }
                }

                Divider

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "黑白校色",
                        "zh-Hant" => "黑白校色",
                        "en" => "B&W Proof",
                        "ja" => "白黒校正",
                        "ko" => "흑백 교정",
                    },
                    keys: app.keymap.grayscale,
                ) {
                    if app.view.black_white_preview {
                        IconButton(
                            id: k_bw_on_c,
                            icon: "assets/icons/bw_proof.svg",
                            font_size: 13,
                            height: 24,
                            variant: sharp_tool_active,
                            label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "B&W", "ja" => "白黒校正", "ko" => "흑백교정" },
                        ) => app.toggle_black_white_preview()
                    } else {
                        IconButton(
                            id: k_bw_off_c,
                            icon: "assets/icons/bw_proof.svg",
                            font_size: 13,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "B&W", "ja" => "白黒校正", "ko" => "흑백교정" },
                        ) => app.toggle_black_white_preview()
                    }
                }
            }
        }
    }
}

/// Shared 1px hard-bordered View Inspection Bay (`透视尺 | 对称绘画 | 水平镜像 | 像素网格 | 黑白校色`),
/// used on the right of `tool_options_bar` (Floating / CSP) and merged into `document_tab_bar` (SAI2).
#[component]
pub fn view_inspection_bay(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: view_group_frame, height: 28) {
                    Row(gap: 0, padding_x: 0, padding_y: 0, height: 26, align: center) {
                        // 1. Perspective Ruler Popover
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "透视尺",
                                "zh-Hant" => "透視尺",
                                "en" => "Perspective Ruler",
                                "ja" => "パース定規",
                                "ko" => "투시 자",
                            },
                            detail: tr! {
                                "zh-Hans" => "开启或切换一点、两点、三点透视辅助线，配合透视笔精准构图。",
                                "zh-Hant" => "開啟或切換一點、兩點、三點透視輔助線，配合透視筆精準構圖。",
                                "en" => "Toggle or switch 1-point, 2-point, and 3-point perspective guides for aligned strokes.",
                                "ja" => "1点・2点・3点透視ガイドを切り替え、パースペンと合わせて正確に作図します。",
                                "ko" => "1점·2점·3점 투시 안내선을 켜거나 전환해 투시 펜과 함께 정밀하게 그립니다.",
                            },
                        ) {
                            Row(gap: 0, padding_x: 4, padding_y: 0, height: 26, align: center) {
                                PopoverButton(
                                    id: view_persp_pop,
                                    icon: "assets/icons/perspective.svg",
                                    label: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Persp", "ja" => "パース", "ko" => "투시" },
                                    height: 24,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.persp_pop_open,
                                ) {
                                    perspective_popover(app: app)
                                }
                                match app.perspective.mode {
                                    PerspectiveMode::Off => {
                                        Button(
                                            id: persp_badge_off,
                                            label: tr! { "zh-Hans" => "透视尺: 关", "zh-Hant" => "透視尺: 關", "en" => "Persp: Off", "ja" => "パース: 切", "ko" => "투시: 끔" },
                                            height: 26,
                                            prominence: plain,
                                            variant: bare_tab_idle,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                    PerspectiveMode::OnePoint => {
                                        Button(
                                            id: persp_badge_1p,
                                            label: tr! { "zh-Hans" => "透视尺: 1点", "zh-Hant" => "透視尺: 1點", "en" => "Persp: 1P", "ja" => "パース: 1点", "ko" => "투시: 1점" },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                    PerspectiveMode::TwoPoint => {
                                        Button(
                                            id: persp_badge_2p,
                                            label: tr! { "zh-Hans" => "透视尺: 2点", "zh-Hant" => "透視尺: 2點", "en" => "Persp: 2P", "ja" => "パース: 2点", "ko" => "투시: 2점" },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                    PerspectiveMode::ThreePoint => {
                                        Button(
                                            id: persp_badge_3p,
                                            label: tr! { "zh-Hans" => "透视尺: 3点", "zh-Hant" => "透視尺: 3點", "en" => "Persp: 3P", "ja" => "パース: 3点", "ko" => "투시: 3점" },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.persp_pop_open.toggle()
                                    }
                                }
                            }
                        }

                        Divider

                        // 1b. Symmetry Painting Popover
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "对称绘画",
                                "zh-Hant" => "對稱繪畫",
                                "en" => "Symmetry Painting",
                                "ja" => "対称描画",
                                "ko" => "대칭 그리기",
                            },
                            detail: tr! {
                                "zh-Hans" => "点击选择对称模式，让每一笔沿对称轴镜像或绕中心重复绘制。",
                                "zh-Hant" => "點選對稱模式，讓每一筆沿對稱軸鏡射或繞中心重複繪製。",
                                "en" => "Choose a mode to mirror each stroke across an axis or repeat it around a center point.",
                                "ja" => "モードを選ぶと、描いた線が軸を挟んで反転したり、中心の周りに繰り返し描かれたりします。",
                                "ko" => "모드를 선택하면 각 획을 대칭축에 맞춰 반사하거나 중심점 주위에 반복해서 그립니다.",
                            },
                        ) {
                            Row(gap: 0, padding_x: 4, padding_y: 0, height: 26, align: center) {
                                PopoverButton(
                                    id: view_sym_pop,
                                    icon: "assets/icons/mirror_h.svg",
                                    label: tr! { "zh-Hans" => "对称绘画", "zh-Hant" => "對稱繪畫", "en" => "Symmetry Painting", "ja" => "対称描画", "ko" => "대칭 그리기" },
                                    height: 24,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.symmetry_pop_open,
                                ) {
                                    symmetry_popover(app: app)
                                }
                                match app.symmetry.mode {
                                    SymmetryMode::Off => {
                                        Button(
                                            id: sym_badge_off,
                                            label: tr! { "zh-Hans" => "对称: 关", "zh-Hant" => "對稱: 關", "en" => "Sym: Off", "ja" => "対称: 切", "ko" => "대칭: 끔" },
                                            height: 26,
                                            prominence: plain,
                                            variant: bare_tab_idle,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Vertical => {
                                        Button(
                                            id: sym_badge_v,
                                            label: tr! { "zh-Hans" => "对称: 垂直", "zh-Hant" => "對稱: 垂直", "en" => "Sym: V", "ja" => "対称: 左右", "ko" => "대칭: 수직" },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Horizontal => {
                                        Button(
                                            id: sym_badge_h,
                                            label: tr! { "zh-Hans" => "对称: 水平", "zh-Hant" => "對稱: 水平", "en" => "Sym: H", "ja" => "対称: 上下", "ko" => "대칭: 수평" },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Both => {
                                        Button(
                                            id: sym_badge_both,
                                            label: tr! { "zh-Hans" => "对称: 四象限", "zh-Hant" => "對稱: 四象限", "en" => "Sym: Quad", "ja" => "対称: 四象限", "ko" => "대칭: 사분면" },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                    SymmetryMode::Radial => {
                                        Button(
                                            id: sym_badge_rad,
                                            label: tr! {
                                                "zh-Hans" => "对称: {n}折",
                                                "zh-Hant" => "對稱: {n}折",
                                                "en" => "Sym: {n}x",
                                                "ja" => "対称: {n}軸",
                                                "ko" => "대칭: {n}축";
                                                n: app.symmetry.radial_count
                                            },
                                            height: 26,
                                            variant: view_toggle_active,
                                        ) => draft.symmetry_pop_open.toggle()
                                    }
                                }
                            }
                        }

                        Divider

                        // 2. Horizontal Mirror Preview (F)
                        if app.view.mirror_preview {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "水平镜像",
                                    "zh-Hant" => "水平鏡像",
                                    "en" => "Horizontal Mirror",
                                    "ja" => "左右反転表示",
                                    "ko" => "좌우 반전 보기",
                                },
                                keys: app.keymap.mirror,
                                detail: tr! {
                                    "zh-Hans" => "左右翻转画布视图以检查构图与人体比例，不修改原图像素。",
                                    "zh-Hant" => "左右翻轉畫布檢視以檢查構圖與人體比例，不修改原圖像素。",
                                    "en" => "Flip the canvas view horizontally to check proportions and balance without altering pixels.",
                                    "ja" => "構図やバランス確認のため表示のみ左右反転します。元の画像は変更されません。",
                                    "ko" => "구도와 비율을 확인하기 위해 화면만 좌우 반전합니다. 원본 픽셀은 바뀌지 않습니다.",
                                },
                            ) {
                                Button(
                                    id: f_mirror_on,
                                    label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror", "ja" => "左右反転", "ko" => "좌우반전" },
                                    icon: "assets/icons/mirror_h.svg",
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.toggle_mirror_preview()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "水平镜像",
                                    "zh-Hant" => "水平鏡像",
                                    "en" => "Horizontal Mirror",
                                    "ja" => "左右反転表示",
                                    "ko" => "좌우 반전 보기",
                                },
                                keys: app.keymap.mirror,
                                detail: tr! {
                                    "zh-Hans" => "左右翻转画布视图以检查构图与人体比例，不修改原图像素。",
                                    "zh-Hant" => "左右翻轉畫布檢視以檢查構圖與人體比例，不修改原圖像素。",
                                    "en" => "Flip the canvas view horizontally to check proportions and balance without altering pixels.",
                                    "ja" => "構図やバランス確認のため表示のみ左右反転します。元の画像は変更されません。",
                                    "ko" => "구도와 비율을 확인하기 위해 화면만 좌우 반전합니다. 원본 픽셀은 바뀌지 않습니다.",
                                },
                            ) {
                                Button(
                                    id: f_mirror_off,
                                    label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror", "ja" => "左右反転", "ko" => "좌우반전" },
                                    icon: "assets/icons/mirror_h.svg",
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.toggle_mirror_preview()
                            }
                        }

                        Divider

                        // 3. Pixel Grid (Q)
                        if app.view.pixel_grid_visible {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "像素网格",
                                    "zh-Hant" => "像素網格",
                                    "en" => "Pixel Grid",
                                    "ja" => "ピクセルグリッド",
                                    "ko" => "픽셀 격자",
                                },
                                keys: app.keymap.pixel_grid,
                                detail: tr! {
                                    "zh-Hans" => "放大画布时显示单像素辅助网格线，便于像素画绘制与精细对齐。",
                                    "zh-Hant" => "放大畫布時顯示單像素輔助網格線，便於像素畫繪製與精細對齊。",
                                    "en" => "Display a 1px grid overlay when zoomed in for pixel art and precise alignment.",
                                    "ja" => "拡大表示時に 1 ピクセル単位の格子線を表示し、ドット絵や精密な位置合わせに役立ちます。",
                                    "ko" => "캔버스를 확대할 때 1px 격자선을 표시하여 도트 작업과 정밀 정렬을 돕습니다.",
                                },
                            ) {
                                Button(
                                    id: q_grid_on,
                                    label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" },
                                    icon: "assets/icons/pixel_grid.svg",
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.toggle_pixel_grid()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "像素网格",
                                    "zh-Hant" => "像素網格",
                                    "en" => "Pixel Grid",
                                    "ja" => "ピクセルグリッド",
                                    "ko" => "픽셀 격자",
                                },
                                keys: app.keymap.pixel_grid,
                                detail: tr! {
                                    "zh-Hans" => "放大画布时显示单像素辅助网格线，便于像素画绘制与精细对齐。",
                                    "zh-Hant" => "放大畫布時顯示單像素輔助網格線，便於像素畫繪製與精細對齊。",
                                    "en" => "Display a 1px grid overlay when zoomed in for pixel art and precise alignment.",
                                    "ja" => "拡大表示時に 1 ピクセル単位の格子線を表示し、ドット絵や精密な位置合わせに役立ちます。",
                                    "ko" => "캔버스를 확대할 때 1px 격자선을 표시하여 도트 작업과 정밀 정렬을 돕습니다.",
                                },
                            ) {
                                Button(
                                    id: q_grid_off,
                                    label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Grid", "ja" => "グリッド", "ko" => "격자" },
                                    icon: "assets/icons/pixel_grid.svg",
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.toggle_pixel_grid()
                            }
                        }

                        Divider

                        // 4. Black & White Luminance Proof (K)
                        if app.view.black_white_preview {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "黑白校色",
                                    "zh-Hant" => "黑白校色",
                                    "en" => "B&W Proof",
                                    "ja" => "白黒校正",
                                    "ko" => "흑백 교정",
                                },
                                keys: app.keymap.grayscale,
                                detail: tr! {
                                    "zh-Hans" => "以灰度视图预览画面明暗对比与素描关系，不改变图层颜色。",
                                    "zh-Hant" => "以灰階檢視預覽畫面明暗對比與素描關係，不改變圖層顏色。",
                                    "en" => "Preview the canvas in grayscale to check value contrast without modifying layer colors.",
                                    "ja" => "明暗バランスやコントラスト確認のためグレースケールでプレビューします。",
                                    "ko" => "레이어 색상을 바꾸지 않고 흑백으로 미리 보며 명암 대비와 톤을 점검합니다.",
                                },
                            ) {
                                Button(
                                    id: k_bw_on,
                                    label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "B&W", "ja" => "白黒校正", "ko" => "흑백교정" },
                                    icon: "assets/icons/bw_proof.svg",
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.toggle_black_white_preview()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "黑白校色",
                                    "zh-Hant" => "黑白校色",
                                    "en" => "B&W Proof",
                                    "ja" => "白黒校正",
                                    "ko" => "흑백 교정",
                                },
                                keys: app.keymap.grayscale,
                                detail: tr! {
                                    "zh-Hans" => "以灰度视图预览画面明暗对比与素描关系，不改变图层颜色。",
                                    "zh-Hant" => "以灰階檢視預覽畫面明暗對比與素描關係，不改變圖層顏色。",
                                    "en" => "Preview the canvas in grayscale to check value contrast without modifying layer colors.",
                                    "ja" => "明暗バランスやコントラスト確認のためグレースケールでプレビューします。",
                                    "ko" => "레이어 색상을 바꾸지 않고 흑백으로 미리 보며 명암 대비와 톤을 점검합니다.",
                                },
                            ) {
                                Button(
                                    id: k_bw_off,
                                    label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "B&W", "ja" => "白黒校正", "ko" => "흑백교정" },
                                    icon: "assets/icons/bw_proof.svg",
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.toggle_black_white_preview()
                            }
                        }
                    }
                }
    }
}

/// Brush preset quick-switcher popover: directly embeds the full `brush_quick_panel`
/// (filters, pack badges, stroke previews, Library & Edit actions).
#[component]
pub fn brush_picker_popover(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 280, height: 380) {
            brush_quick_panel(app: app)
        }
    }
}

/// Perspective ruler popover (Off / 1-Point / 2-Point / 3-Point).
#[component]
pub fn perspective_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 3, padding: 8, width: 176) {
            if app.perspective.mode == PerspectiveMode::Off {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "关闭透视尺",
                        "zh-Hant" => "關閉透視尺",
                        "en" => "Disable Perspective Ruler",
                        "ja" => "パース定規をオフ",
                        "ko" => "투시 자 끄기",
                    },
                    detail: tr! {
                        "zh-Hans" => "隐藏画布上的透视辅助线，并停用透视笔的方向吸附。",
                        "zh-Hant" => "隱藏畫布上的透視輔助線，並停用透視筆的方向吸附。",
                        "en" => "Hide perspective guide lines on the canvas and turn off perspective snapping.",
                        "ja" => "キャンバス上のパース補助線を非表示にし、パース吸着を無効にします。",
                        "ko" => "캔버스의 투시 안내선을 숨기고 투시 펜의 방향 스냅을 해제합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_off_on,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        width: fill,
                        height: 26,
                        variant: popover_item_active,
                    ) => app.set_perspective_mode(PerspectiveMode::Off)
                }
            } else {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "关闭透视尺",
                        "zh-Hant" => "關閉透視尺",
                        "en" => "Disable Perspective Ruler",
                        "ja" => "パース定規をオフ",
                        "ko" => "투시 자 끄기",
                    },
                    detail: tr! {
                        "zh-Hans" => "隐藏画布上的透视辅助线，并停用透视笔的方向吸附。",
                        "zh-Hant" => "隱藏畫布上的透視輔助線，並停用透視筆的方向吸附。",
                        "en" => "Hide perspective guide lines on the canvas and turn off perspective snapping.",
                        "ja" => "キャンバス上のパース補助線を非表示にし、パース吸着を無効にします。",
                        "ko" => "캔버스의 투시 안내선을 숨기고 투시 펜의 방향 스냅을 해제합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_off_idle,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                        width: fill,
                        height: 26,
                        prominence: plain,
                        variant: popover_item_idle,
                    ) => app.set_perspective_mode(PerspectiveMode::Off)
                }
            }
            if app.perspective.mode == PerspectiveMode::OnePoint {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "一点透视",
                        "zh-Hant" => "一點透視",
                        "en" => "1-Point Perspective",
                        "ja" => "1点透視",
                        "ko" => "1점 투시",
                    },
                    detail: tr! {
                        "zh-Hans" => "以单个消失点生成透视辅助线，适合正面走廊与室内纵深构图。",
                        "zh-Hant" => "以單個消失點產生透視輔助線，適合正面走廊與室內縱深構圖。",
                        "en" => "Display a single vanishing point guide, ideal for frontal rooms and corridors.",
                        "ja" => "1 つの消失点から補助線を生成し、正面の室内や通路構図に適しています。",
                        "ko" => "단일 소실점 안내선을 생성해 정면 실내나 복도 구도에 적합합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_1p_on,
                        label: tr! { "zh-Hans" => "一点透视", "zh-Hant" => "一點透視", "en" => "1-Point", "ja" => "1点透視", "ko" => "1점 투시" },
                        width: fill,
                        height: 26,
                        variant: popover_item_active,
                    ) => app.set_perspective_mode(PerspectiveMode::OnePoint)
                }
            } else {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "一点透视",
                        "zh-Hant" => "一點透視",
                        "en" => "1-Point Perspective",
                        "ja" => "1点透視",
                        "ko" => "1점 투시",
                    },
                    detail: tr! {
                        "zh-Hans" => "以单个消失点生成透视辅助线，适合正面走廊与室内纵深构图。",
                        "zh-Hant" => "以單個消失點產生透視輔助線，適合正面走廊與室內縱深構圖。",
                        "en" => "Display a single vanishing point guide, ideal for frontal rooms and corridors.",
                        "ja" => "1 つの消失点から補助線を生成し、正面の室内や通路構図に適しています。",
                        "ko" => "단일 소실점 안내선을 생성해 정면 실내나 복도 구도에 적합합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_1p_idle,
                        label: tr! { "zh-Hans" => "一点透视", "zh-Hant" => "一點透視", "en" => "1-Point", "ja" => "1点透視", "ko" => "1점 투시" },
                        width: fill,
                        height: 26,
                        prominence: plain,
                        variant: popover_item_idle,
                    ) => app.set_perspective_mode(PerspectiveMode::OnePoint)
                }
            }
            if app.perspective.mode == PerspectiveMode::TwoPoint {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "两点透视",
                        "zh-Hant" => "兩點透視",
                        "en" => "2-Point Perspective",
                        "ja" => "2点透視",
                        "ko" => "2점 투시",
                    },
                    detail: tr! {
                        "zh-Hans" => "以左右两个消失点生成透视辅助线，适合建筑街景与斜角立方体。",
                        "zh-Hant" => "以左右兩個消失點產生透視輔助線，適合建築街景與斜角立方體。",
                        "en" => "Display left and right vanishing point guides, ideal for buildings and street corners.",
                        "ja" => "左右 2 つの消失点から補助線を生成し、建築外観や街角構図に適しています。",
                        "ko" => "좌우 2개의 소실점 안내선을 생성해 건축 외관과 거리 구도에 적합합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_2p_on,
                        label: tr! { "zh-Hans" => "两点透视", "zh-Hant" => "兩點透視", "en" => "2-Point", "ja" => "2点透視", "ko" => "2점 투시" },
                        width: fill,
                        height: 26,
                        variant: popover_item_active,
                    ) => app.set_perspective_mode(PerspectiveMode::TwoPoint)
                }
            } else {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "两点透视",
                        "zh-Hant" => "兩點透視",
                        "en" => "2-Point Perspective",
                        "ja" => "2点透視",
                        "ko" => "2점 투시",
                    },
                    detail: tr! {
                        "zh-Hans" => "以左右两个消失点生成透视辅助线，适合建筑街景与斜角立方体。",
                        "zh-Hant" => "以左右兩個消失點產生透視輔助線，適合建築街景與斜角立方體。",
                        "en" => "Display left and right vanishing point guides, ideal for buildings and street corners.",
                        "ja" => "左右 2 つの消失点から補助線を生成し、建築外観や街角構図に適しています。",
                        "ko" => "좌우 2개의 소실점 안내선을 생성해 건축 외관과 거리 구도에 적합합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_2p_idle,
                        label: tr! { "zh-Hans" => "两点透视", "zh-Hant" => "兩點透視", "en" => "2-Point", "ja" => "2点透視", "ko" => "2점 투시" },
                        width: fill,
                        height: 26,
                        prominence: plain,
                        variant: popover_item_idle,
                    ) => app.set_perspective_mode(PerspectiveMode::TwoPoint)
                }
            }
            if app.perspective.mode == PerspectiveMode::ThreePoint {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "三点透视",
                        "zh-Hant" => "三點透視",
                        "en" => "3-Point Perspective",
                        "ja" => "3点透視",
                        "ko" => "3점 투시",
                    },
                    detail: tr! {
                        "zh-Hans" => "增加垂直方向的第三消失点，适合俯视与仰视等强纵深广角构图。",
                        "zh-Hant" => "增加垂直方向的第三消失點，適合俯視與仰視等強縱深廣角構圖。",
                        "en" => "Add a vertical third vanishing point for dramatic bird's-eye or worm's-eye views.",
                        "ja" => "上下方向の 3 つ目の消失点を加え、俯瞰やアオリの迫力ある構図に適しています。",
                        "ko" => "수직 방향의 세 번째 소실점을 추가해 부감이나 앙각의 강렬한 구도에 적합합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_3p_on,
                        label: tr! { "zh-Hans" => "三点透视", "zh-Hant" => "三點透視", "en" => "3-Point", "ja" => "3点透視", "ko" => "3점 투시" },
                        width: fill,
                        height: 26,
                        variant: popover_item_active,
                    ) => app.set_perspective_mode(PerspectiveMode::ThreePoint)
                }
            } else {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "三点透视",
                        "zh-Hant" => "三點透視",
                        "en" => "3-Point Perspective",
                        "ja" => "3点透視",
                        "ko" => "3점 투시",
                    },
                    detail: tr! {
                        "zh-Hans" => "增加垂直方向的第三消失点，适合俯视与仰视等强纵深广角构图。",
                        "zh-Hant" => "增加垂直方向的第三消失點，適合俯視與仰視等強縱深廣角構圖。",
                        "en" => "Add a vertical third vanishing point for dramatic bird's-eye or worm's-eye views.",
                        "ja" => "上下方向の 3 つ目の消失点を加え、俯瞰やアオリの迫力ある構図に適しています。",
                        "ko" => "수직 방향의 세 번째 소실점을 추가해 부감이나 앙각의 강렬한 구도에 적합합니다.",
                    },
                ) {
                    Button(
                        id: pop_persp_3p_idle,
                        label: tr! { "zh-Hans" => "三点透视", "zh-Hant" => "三點透視", "en" => "3-Point", "ja" => "3点透視", "ko" => "3점 투시" },
                        width: fill,
                        height: 26,
                        prominence: plain,
                        variant: popover_item_idle,
                    ) => app.set_perspective_mode(PerspectiveMode::ThreePoint)
                }
            }
        }
    }
}

/// Symmetry painting popover (Off / Vertical / Horizontal / Both / Radial + fold count, guide toggle, reset).
#[component]
pub fn symmetry_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 4, padding: 8, width: 196) {
            if app.symmetry.mode == SymmetryMode::Off {
                Button(
                    id: pop_sym_off_on,
                    label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                    width: fill,
                    height: 26,
                    variant: popover_item_active,
                ) => app.set_symmetry_mode(SymmetryMode::Off)
            } else {
                Button(
                    id: pop_sym_off_idle,
                    label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" },
                    width: fill,
                    height: 26,
                    prominence: plain,
                    variant: popover_item_idle,
                ) => app.set_symmetry_mode(SymmetryMode::Off)
            }
            if app.symmetry.mode == SymmetryMode::Vertical {
                Button(
                    id: pop_sym_v_on,
                    label: tr! { "zh-Hans" => "垂直对称", "zh-Hant" => "垂直對稱", "en" => "Vertical", "ja" => "左右対称", "ko" => "수직 대칭" },
                    width: fill,
                    height: 26,
                    variant: popover_item_active,
                ) => app.set_symmetry_mode(SymmetryMode::Vertical)
            } else {
                Button(
                    id: pop_sym_v_idle,
                    label: tr! { "zh-Hans" => "垂直对称", "zh-Hant" => "垂直對稱", "en" => "Vertical", "ja" => "左右対称", "ko" => "수직 대칭" },
                    width: fill,
                    height: 26,
                    prominence: plain,
                    variant: popover_item_idle,
                ) => app.set_symmetry_mode(SymmetryMode::Vertical)
            }
            if app.symmetry.mode == SymmetryMode::Horizontal {
                Button(
                    id: pop_sym_h_on,
                    label: tr! { "zh-Hans" => "水平对称", "zh-Hant" => "水平對稱", "en" => "Horizontal", "ja" => "上下対称", "ko" => "수평 대칭" },
                    width: fill,
                    height: 26,
                    variant: popover_item_active,
                ) => app.set_symmetry_mode(SymmetryMode::Horizontal)
            } else {
                Button(
                    id: pop_sym_h_idle,
                    label: tr! { "zh-Hans" => "水平对称", "zh-Hant" => "水平對稱", "en" => "Horizontal", "ja" => "上下対称", "ko" => "수평 대칭" },
                    width: fill,
                    height: 26,
                    prominence: plain,
                    variant: popover_item_idle,
                ) => app.set_symmetry_mode(SymmetryMode::Horizontal)
            }
            if app.symmetry.mode == SymmetryMode::Both {
                Button(
                    id: pop_sym_both_on,
                    label: tr! { "zh-Hans" => "四象限对称", "zh-Hant" => "四象限對稱", "en" => "Both Axes", "ja" => "上下左右対称", "ko" => "상하좌우 대칭" },
                    width: fill,
                    height: 26,
                    variant: popover_item_active,
                ) => app.set_symmetry_mode(SymmetryMode::Both)
            } else {
                Button(
                    id: pop_sym_both_idle,
                    label: tr! { "zh-Hans" => "四象限对称", "zh-Hant" => "四象限對稱", "en" => "Both Axes", "ja" => "上下左右対称", "ko" => "상하좌우 대칭" },
                    width: fill,
                    height: 26,
                    prominence: plain,
                    variant: popover_item_idle,
                ) => app.set_symmetry_mode(SymmetryMode::Both)
            }
            if app.symmetry.mode == SymmetryMode::Radial {
                Button(
                    id: pop_sym_rad_on,
                    label: tr! { "zh-Hans" => "辐射对称", "zh-Hant" => "輻射對稱", "en" => "Radial", "ja" => "放射対称", "ko" => "방사형 대칭" },
                    width: fill,
                    height: 26,
                    variant: popover_item_active,
                ) => app.set_symmetry_mode(SymmetryMode::Radial)
            } else {
                Button(
                    id: pop_sym_rad_idle,
                    label: tr! { "zh-Hans" => "辐射对称", "zh-Hant" => "輻射對稱", "en" => "Radial", "ja" => "放射対称", "ko" => "방사형 대칭" },
                    width: fill,
                    height: 26,
                    prominence: plain,
                    variant: popover_item_idle,
                ) => app.set_symmetry_mode(SymmetryMode::Radial)
            }
            if app.symmetry.mode == SymmetryMode::Radial {
                Divider
                Slider(
                    id: pop_sym_radial_count,
                    label: tr! {
                        "zh-Hans" => "折数 ({n})",
                        "zh-Hant" => "折數 ({n})",
                        "en" => "Folds ({n})",
                        "ja" => "分割数 ({n})",
                        "ko" => "분할 수 ({n})";
                        n: app.symmetry.radial_count
                    },
                    current: app.symmetry.radial_count,
                    continuous: true,
                    min: 3,
                    max: 16,
                    step: 1,
                ) => app.set_symmetry_radial_count(app.symmetry.radial_count)
            }
            Divider
            Switch(
                id: pop_sym_visible,
                label: tr! { "zh-Hans" => "显示参考线", "zh-Hant" => "顯示參考線", "en" => "Show Guides", "ja" => "ガイドを表示", "ko" => "안내선 표시" },
                checked: app.symmetry.visible,
                style: checkbox,
            ) => app.toggle_symmetry_visible()
            Button(
                id: pop_sym_reset,
                label: tr! { "zh-Hans" => "重置中心轴", "zh-Hant" => "重設中心軸", "en" => "Reset Axis", "ja" => "中心軸をリセット", "ko" => "중심축 초기화" },
                width: fill,
                height: 26,
                variant: sharp_btn,
            ) => app.reset_symmetry()
        }
    }
}
