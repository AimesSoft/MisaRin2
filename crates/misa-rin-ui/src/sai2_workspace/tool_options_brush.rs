//! Docked tool options router and brush/shape/smudge/selection-pen panels for SAI2 & CSP.

use super::{
    sai2_bucket_options_panel, sai2_bucket_options_panel_props, sai2_text_options_panel,
    sai2_text_options_panel_props, sai2_vector_pen_options_panel,
    sai2_vector_pen_options_panel_props,
};
use crate::enclose_fill::{enclose_options_docked, enclose_options_docked_props};
use crate::spray_scatter::{
    scatter_options_docked, scatter_options_docked_props, spray_options_docked,
    spray_options_docked_props,
};
use crate::state::StudioDraft;
use crate::tool_bar::{
    brush_size_background, brush_size_background_props, brush_size_readout,
    brush_size_readout_props, bucket_pattern_density_control, bucket_pattern_density_control_props,
    bucket_pattern_size_control, bucket_pattern_size_control_props, bucket_texture_picker_trigger,
    bucket_texture_picker_trigger_props, crop_options_docked, crop_options_docked_props,
    eraser_size_control, eraser_size_control_props, grab_size_control, grab_size_control_props,
    lasso_mask_switch, lasso_mask_switch_props, lasso_shortcut_button, lasso_shortcut_button_props,
    liquify_options_docked, liquify_options_docked_props, pen_size_popover, pen_size_popover_props,
    rotate_options_inline, rotate_options_inline_props, scrub_tick_track_int,
    scrub_tick_track_int_props, selection_pen_pressure_switch, selection_pen_pressure_switch_props,
    streamline_switch, streamline_switch_props, wand_options_inline, wand_options_inline_props,
};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, BucketTexture, CanvasTool};

/// Complete dynamic docked tool options panel shared by SAI2 and CSP workspaces.
/// 100% reuses MisaRin2's precision `Swipe` scale tracks, `streamline_switch`, and native popovers.
#[component]
pub fn docked_tool_options_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6, padding_x: 8, padding_y: 6) {
            match app.canvas_controls.active_tool {
                CanvasTool::Pen => {
                    sai2_pen_options_panel(app: app)
                }
                CanvasTool::PerspectivePen => {
                    sai2_pen_options_panel(app: app)
                }
                CanvasTool::CurvePen => {
                    sai2_pen_options_panel(app: app)
                }
                CanvasTool::Eraser => {
                    eraser_size_control(app: app)
                }
                CanvasTool::IntersectEraser => {
                    eraser_size_control(app: app)
                }
                CanvasTool::Spray => {
                    spray_options_docked(app: app)
                }
                CanvasTool::Scatter => {
                    scatter_options_docked(app: app)
                }
                CanvasTool::Smudge => {
                    sai2_smudge_options_panel(app: app)
                }
                CanvasTool::Grab => {
                    grab_size_control(app: app)
                }
                CanvasTool::Liquify => {
                    liquify_options_docked(app: app)
                }
                CanvasTool::VectorPen => {
                    sai2_vector_pen_options_panel(app: app)
                }
                CanvasTool::Shape => {
                    sai2_shape_options_panel(app: app)
                }
                CanvasTool::Bucket => {
                    sai2_bucket_options_panel(app: app)
                }
                CanvasTool::EncloseFill => {
                    enclose_options_docked(app: app)
                }
                CanvasTool::MagicWand => {
                    wand_options_inline(app: app)
                }
                CanvasTool::Selection => {
                    Column(gap: 6) {
                        Picker(
                            id: sai2_opt_sel_shape,
                            label: tr! { "zh-Hans" => "选区形状", "zh-Hant" => "選區形狀", "en" => "Selection Shape", "ja" => "選択形状", "ko" => "선택 모양" },
                            selected: app.brush_options.selection_shape,
                            style: segmented,
                            label_hidden: true,
                        ) => app.set_selection_params(
                            app.brush_options.selection_shape,
                            app.brush_options.selection_additive,
                            app.tools.selection_pen_size,
                        )
                        Row(gap: 8, align: center) {
                            Switch(
                                id: sai2_opt_sel_add,
                                label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                                checked: app.brush_options.selection_additive,
                                style: checkbox,
                            ) => app.set_selection_params(
                                app.brush_options.selection_shape,
                                app.brush_options.selection_additive,
                                app.tools.selection_pen_size,
                            )
                            Spacer
                            Button(
                                id: sai2_opt_sel_desel,
                                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                height: 26,
                                enabled: app.selection.has_selection,
                                variant: sharp_btn,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.deselect()
                        }
                    }
                }
                CanvasTool::Lasso => {
                    Column(gap: 6) {
                        lasso_mask_switch(app: app)
                        lasso_shortcut_button(app: app)
                        Row(gap: 8, align: center) {
                            Switch(
                                id: sai2_opt_lasso_add,
                                label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                                checked: app.brush_options.selection_additive,
                                style: checkbox,
                            ) => app.set_selection_params(
                                app.brush_options.selection_shape,
                                app.brush_options.selection_additive,
                                app.tools.selection_pen_size,
                            )
                            Spacer
                            Button(
                                id: sai2_opt_lasso_desel,
                                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                height: 26,
                                enabled: app.selection.has_selection,
                                variant: sharp_btn,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => app.deselect()
                        }
                    }
                }
                CanvasTool::SelectionPen => {
                    sai2_selection_pen_options_panel(app: app)
                }
                CanvasTool::Crop => {
                    crop_options_docked(app: app)
                }
                CanvasTool::LayerAdjust => {
                    Column(gap: 6) {
                        Switch(
                            id: sai2_opt_la_crop,
                            label: tr! { "zh-Hans" => "裁剪超界", "zh-Hant" => "裁剪超界", "en" => "Crop Outside", "ja" => "キャンバス外切抜", "ko" => "밖 자르기" },
                            checked: app.tools.layer_adjust_crop_outside,
                            style: checkbox,
                        ) => app.set_layer_adjust_crop_outside(app.tools.layer_adjust_crop_outside)
                        Button(
                            id: sai2_opt_la_ft,
                            label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                            width: fill,
                            height: 26,
                            variant: sharp_btn,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.begin_free_transform()
                    }
                }
                CanvasTool::Rotate => {
                    rotate_options_inline(app: app)
                }
                CanvasTool::Text => {
                    sai2_text_options_panel(app: app)
                }
                CanvasTool::Eyedropper => {
                    Column(gap: 6) {
                        Row(gap: 8, align: center) {
                            ColorPicker(
                                id: sai2_opt_eye_fg,
                                label: tr! { "zh-Hans" => "前景色", "zh-Hant" => "前景色", "en" => "Foreground", "ja" => "描画色", "ko" => "전경색" },
                                label_hidden: true,
                                width: 24,
                                height: 24,
                                corner: 1,
                                current: app.color.primary_argb,
                            ) => app.set_primary_color_argb(app.color.primary_argb)
                            Text(content: app.color.primary_hex, style: code, lines: 1)
                            Spacer
                        }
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
                                id: sai2_opt_eye_ignore_fx,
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
                    Button(
                        id: sai2_opt_hand_reset,
                        label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" },
                        width: fill,
                        height: 26,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.reset_view()
                }
            }
        }
    }
}

/// Docked Shape tool precision options panel (SAI2 & CSP):
/// shape variant, solid fill toggle, brush size scrub track, and virtual pressure toggle.
#[component]
pub fn sai2_shape_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_shape_var,
                label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                selected: app.tools.shape_variant,
                style: segmented,
                label_hidden: true,
            ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            Flow(gap: 6) {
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
                        id: sai2_opt_shape_origin,
                        label: tr! { "zh-Hans" => "绘制起点", "zh-Hant" => "繪製起點", "en" => "Draw Origin", "ja" => "描画基準点", "ko" => "그리기 기준점" },
                        selected: app.tools.shape_origin,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_shape_origin(app.tools.shape_origin)
                }
                Switch(
                    id: sai2_opt_shape_fill,
                    label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Filled", "ja" => "塗りつぶし", "ko" => "채우기" },
                    checked: app.tools.shape_filled,
                    style: checkbox,
                ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            }
            Flow(gap: 6) {
                Stack(width: 126, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Pen)
                    Row(gap: 0, width: 126, height: 28, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "画笔尺寸",
                                "zh-Hant" => "畫筆尺寸",
                                "en" => "Brush Size",
                                "ja" => "ブラシサイズ",
                                "ko" => "브러시 크기"
                            },
                            detail: tr! {
                                "zh-Hans" => "设置形状描边的像素直径，左右拖拽或滚动滚轮精细调节。",
                                "zh-Hant" => "設定形狀描邊的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                "en" => "Set the pixel diameter of shape strokes. Drag horizontally or scroll to adjust.",
                                "ja" => "図形の輪郭線のピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                "ko" => "도형 윤곽선의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요."
                            },
                        ) {
                            Swipe(
                                id: sai2_shape_scrub_pen_sz,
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
                                    "ko" => "크기 프리셋 및 범위"
                                },
                            ) {
                                PopoverButton(
                                    id: sai2_shape_pen_size_pop_btn,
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
                            "ko" => "켜면 도형 윤곽선 양끝에 가상 필압과 브러시 다이내믹스를 적용하며, 끄면 균일한 선 굵기를 유지합니다."
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.simulate_pressure {
                                Button(
                                    id: sai2_shape_vpress_on,
                                    label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: sai2_shape_vpress_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Pen / PerspectivePen / CurvePen precision options panel:
/// - Row 1 (`126 + 6 + 106 = 238px`): Size precision scrub track + `pen_size_popover` & Stabilizer precision scrub track
/// - Row 2 (`242×28`): native `streamline_switch(app: app)` (or single-feature `view_group_frame` switch)
/// - CurvePen extra: native `End Curve` anchor disconnect button
#[component]
pub fn sai2_pen_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_stabilizer_active {
                Watch(value: app.brush_options.stabilizer_strength) => draft.scrub_stabilizer.set(app.brush_options.stabilizer_strength)
            }

            Column(gap: 6) {
                // Row 1: Size precision scrub track + popover (126×28) & Stabilizer precision scrub track (106×28)
                Flow(gap: 6) {
                    Stack(width: 126, height: 28) {
                        brush_size_background(app: app, tool: CanvasTool::Pen)
                        Row(gap: 0, width: 126, height: 28, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "画笔尺寸",
                                    "zh-Hant" => "畫筆尺寸",
                                    "en" => "Brush Size",
                                    "ja" => "ブラシサイズ",
                                    "ko" => "브러시 크기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "设置当前笔刷的像素直径，左右拖拽或滚动滚轮精细调节。",
                                    "zh-Hant" => "設定目前筆刷的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                    "en" => "Set the pixel diameter of the active brush. Drag horizontally or scroll to adjust.",
                                    "ja" => "現在のブラシのピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                    "ko" => "현재 브러시의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요."
                                },
                            ) {
                                Swipe(
                                    id: sai2_scrub_pen_sz,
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
                                        "ko" => "크기 프리셋 및 범위"
                                    },
                                ) {
                                    PopoverButton(
                                        id: sai2_pen_size_pop_btn,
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
                                "ko" => "손떨림 보정"
                            },
                            detail: tr! {
                                "zh-Hans" => "平滑笔迹，减轻手抖。左右拖动微调，滚轮每格调整 4 个百分点。",
                                "zh-Hant" => "平滑筆跡，減輕手震。左右拖曳微調，滾輪每格調整 4 個百分點。",
                                "en" => "Steady your lines. Drag to fine-tune or scroll by 4 percentage points per step.",
                                "ja" => "手ブレを補正します。左右にドラッグして微調整するか、ホイールで 4% ずつ調整できます。",
                                "ko" => "손떨림을 줄입니다. 좌우로 끌어 미세 조절하거나 휠을 한 칸씩 돌려 4%p씩 조절하세요."
                            },
                        ) {
                            Swipe(
                                id: sai2_scrub_pen_stab,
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
                }

                // Row 2: Native streamline_switch (242×28) or single-feature view_group_frame switch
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
                            "ko" => "획을 실시간으로 부드럽게 합니다. 그리는 동안 펜 끝 위치를 예측하고 멈추면 예측을 거둡니다."
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.streamline_enabled {
                                Button(
                                    id: sai2_pen_streamline_only_on,
                                    label: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Flow On", "ja" => "流線 入", "ko" => "유선 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Flow On", "ja" => "流線 入", "ko" => "유선 켬" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_streamline_enabled(false)
                            } else {
                                Button(
                                    id: sai2_pen_streamline_only_off,
                                    label: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_streamline_enabled(true)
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
                            "ko" => "마우스나 손가락의 이동 속도와 머무는 시간으로 필압을 추정합니다. 오래 멈출수록 필압이 강해집니다. 펜은 자체 필압을 사용합니다."
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.simulate_pressure {
                                Button(
                                    id: sai2_pen_vpress_only_on,
                                    label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: sai2_pen_vpress_only_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    variant: view_toggle_idle,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }

                // CurvePen anchor disconnect button
                if app.canvas_controls.active_tool == CanvasTool::CurvePen {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "断开锚点",
                            "zh-Hant" => "斷開錨點",
                            "en" => "End Curve",
                            "ja" => "アンカー解除",
                            "ko" => "앵커 해제"
                        },
                        detail: tr! {
                            "zh-Hans" => "断开当前曲线笔锚点以重新起笔（也可双击、按 Esc 或 Cmd/Ctrl+点击）。",
                            "zh-Hant" => "斷開目前曲線筆錨點以重新起筆（也可雙擊、按 Esc 或 Cmd/Ctrl+點擊）。",
                            "en" => "Disconnect the current curve brush anchor to start a new curve (or double-click / press Esc / Cmd+Click).",
                            "ja" => "現在の曲線ブラシアンカーを解除して新しく描き始めます（ダブルクリック・Esc・Cmd/Ctrl+クリックでも可）。",
                            "ko" => "현재 곡선 브러시 앵커를 해제하고 새로 시작합니다(더블클릭, Esc 또는 Cmd/Ctrl+클릭 가능)."
                        },
                    ) {
                        Button(
                            id: sai2_curve_clear,
                            label: tr! { "zh-Hans" => "断开锚点", "zh-Hant" => "斷開錨點", "en" => "End Curve", "ja" => "アンカー解除", "ko" => "앵커 해제" },
                            width: fill,
                            height: 26,
                            enabled: app.canvas_controls.curve_point_count > 0,
                            variant: sharp_btn,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "断开锚点", "zh-Hant" => "斷開錨點", "en" => "End Curve", "ja" => "アンカー解除", "ko" => "앵커 해제" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => app.curve_pen_clear()
                    }
                }
            }
        }
    }
}

/// Smudge precision scale tracks (106×28 Size / Strength / Softness) in 2 clean rows.
#[component]
pub fn sai2_smudge_options_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_smudge_str_active {
                Watch(value: app.brush_options.smudge_strength) => draft.scrub_smudge_str.set(app.brush_options.smudge_strength)
            }
            if !draft.scrub_smudge_soft_active {
                Watch(value: app.brush_options.smudge_softness) => draft.scrub_smudge_soft.set(app.brush_options.smudge_softness)
            }

            Column(gap: 6) {
                bucket_texture_picker_trigger(app: app)

                if app.tools.bucket_texture == BucketTexture::Screentone
                    || app.tools.bucket_texture == BucketTexture::MangaGrid
                {
                    Flow(gap: 6) {
                        bucket_pattern_size_control(app: app)
                        bucket_pattern_density_control(app: app)
                    }
                }

                Flow(gap: 6) {
                    Stack(width: 106, height: 28) {
                        brush_size_background(app: app, tool: CanvasTool::Smudge)
                        Tooltip(
                            content: tr! { "zh-Hans" => "涂抹尺寸", "zh-Hant" => "塗抹尺寸", "en" => "Smudge Size", "ja" => "指先サイズ", "ko" => "문지르기 크기" },
                        ) {
                            Swipe(
                                id: sai2_scrub_sm_sz,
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
                            content: tr! { "zh-Hans" => "涂抹强度", "zh-Hant" => "塗抹強度", "en" => "Smudge Strength", "ja" => "指先の強さ", "ko" => "문지르기 강도" },
                        ) {
                            Swipe(
                                id: sai2_scrub_sm_str,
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
                            content: tr! { "zh-Hans" => "涂抹柔边", "zh-Hant" => "塗抹柔邊", "en" => "Smudge Softness", "ja" => "指先のぼかし", "ko" => "문지르기 부드러움" },
                        ) {
                            Swipe(
                                id: sai2_scrub_sm_soft,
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
}

/// SelectionPen options: segmented mode picker + 106×28 size scrub track & 124×28 pressure switch + Deselect button.
#[component]
pub fn sai2_selection_pen_options_panel(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Column(gap: 6) {
            Picker(
                id: sai2_opt_selpen_mode,
                label: tr! { "zh-Hans" => "选区笔模式", "zh-Hant" => "選區筆模式", "en" => "Selection Pen Mode", "ja" => "選択ペンモード", "ko" => "선택 펜 모드" },
                selected: app.brush_options.selection_pen_mode,
                style: segmented,
                label_hidden: true,
            ) => app.set_selection_pen_mode(app.brush_options.selection_pen_mode)

            Flow(gap: 6) {
                Stack(width: 106, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::SelectionPen)
                    Tooltip(
                        content: tr! { "zh-Hans" => "选区笔尺寸", "zh-Hant" => "選區筆尺寸", "en" => "Selection Pen Size", "ja" => "選択ペンサイズ", "ko" => "선택 펜 크기" },
                    ) {
                        Swipe(
                            id: sai2_scrub_sel_sz,
                            label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            value: draft.scrub_sel_pen_size,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_sel_pen_size_active,
                        ) {
                            OnCommit => app.set_selection_pen_size_pos(draft.scrub_sel_pen_size)
                            brush_size_readout(app: app)
                        } => app.preview_brush_size_pos(CanvasTool::SelectionPen, draft.scrub_sel_pen_size)
                    }
                }

                selection_pen_pressure_switch(app: app)
            }

            Button(
                id: sai2_opt_selpen_desel,
                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                width: fill,
                height: 26,
                enabled: app.selection.has_selection,
                variant: sharp_btn,
            ) {
                Text(
                    content: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                    font_size: 12,
                    lines: 1,
                )
            } => app.deselect()
        }
    }
}
