//! About, Canvas Size, Image Size, and Export modals.

use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self,
    AppThemeMode,
    BitmapExportFormat,
    CanvasAnchor,
    ExportModeKind,
};

/// 1. About MisaRin2 modal.
#[component]
pub fn about_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 440) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 20) {
                Row(align: center) {
                    Spacer
                    Column(gap: 8, align: center) {
                        match app.preferences.theme {
                            AppThemeMode::Light => {
                                Image(
                                    source: "assets/app_icon.png",
                                    width: 64,
                                    height: 64,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "MisaRin2 图标", "zh-Hant" => "MisaRin2 圖示", "en" => "MisaRin2 Icon", "ja" => "MisaRin2 アイコン", "ko" => "MisaRin2 아이콘" },
                                )
                            }
                            AppThemeMode::Dark => {
                                Image(
                                    source: "assets/app_icon_dark.png",
                                    width: 64,
                                    height: 64,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "MisaRin2 图标", "zh-Hant" => "MisaRin2 圖示", "en" => "MisaRin2 Icon", "ja" => "MisaRin2 アイコン", "ko" => "MisaRin2 아이콘" },
                                )
                            }
                            AppThemeMode::System => {
                                Image(
                                    source: "assets/app_icon_dark.png",
                                    width: 64,
                                    height: 64,
                                    fit: contain,
                                    label: tr! { "zh-Hans" => "MisaRin2 图标", "zh-Hant" => "MisaRin2 圖示", "en" => "MisaRin2 Icon", "ja" => "MisaRin2 アイコン", "ko" => "MisaRin2 아이콘" },
                                )
                            }
                        }
                        Text(
                            content: tr! { "zh-Hans" => "MisaRin2", "zh-Hant" => "MisaRin2", "en" => "MisaRin2", "ja" => "MisaRin2", "ko" => "MisaRin2" },
                            style: title2,
                        )
                        Text(
                            content: tr! {
                                "zh-Hans" => "版本 {v} · com.misarin.studio",
                                "zh-Hant" => "版本 {v} · com.misarin.studio",
                                "en" => "Version {v} · com.misarin.studio",
                                "ja" => "バージョン {v} · com.misarin.studio",
                                "ko" => "버전 {v} · com.misarin.studio";
                                v: window.app_version
                            },
                            style: code,
                            emphasis: secondary,
                        )
                    }
                    Spacer
                }
                if app.external_ai_copy_notice != "" {
                    Row(align: center) {
                        Spacer
                        Text(
                            content: app.external_ai_copy_notice,
                            style: caption,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Spacer
                    }
                }
                Divider
                Row(gap: 8, align: center) {
                    if app.external_ai_available {
                        Button(
                            id: about_copy_external_ai,
                            label: tr! {
                                "zh-Hans" => "对接外部 AI",
                                "zh-Hant" => "對接外部 AI",
                                "en" => "Connect External AI",
                                "ja" => "外部 AI 連携",
                                "ko" => "외부 AI 연동"
                            },
                            icon: "assets/icons/layer_duplicate.svg",
                            variant: sharp_btn,
                        ) => app.copy_external_ai_prompt()
                    }
                    Spacer
                    Button(
                        id: about_ok,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                        prominence: prominent,
                        default_focus: true,
                        variant: sharp_primary,
                    ) => app.close_dialog()
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 2. New Canvas modal is implemented in `crate::new_canvas_dialog::new_canvas_modal`.

/// 3. Canvas Size modal with 9-grid anchor selector.
#[component]
pub fn canvas_size_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 440) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Text(
                    content: tr! { "zh-Hans" => "画布大小", "zh-Hant" => "畫布大小", "en" => "Canvas Size", "ja" => "キャンバスサイズ", "ko" => "캔버스 크기" },
                    style: headline,
                )
                Text(
                    content: tr! {
                        "zh-Hans" => "当前：{w} × {h} px",
                        "zh-Hant" => "目前：{w} × {h} px",
                        "en" => "Current: {w} × {h} px",
                        "ja" => "現在：{w} × {h} px",
                        "ko" => "현재: {w} × {h} px";
                        w: app.canvas_width,
                        h: app.canvas_height
                    },
                    style: code,
                    emphasis: secondary,
                )
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "目标画布宽度",
                            "zh-Hant" => "目標畫布寬度",
                            "en" => "Target Canvas Width",
                            "ja" => "変更後のキャンバス幅",
                            "ko" => "대상 캔버스 너비"
                        },
                        detail: tr! {
                            "zh-Hans" => "修改画布横向像素边界，仅裁剪或扩展边缘而不缩放原有像素。",
                            "zh-Hant" => "修改畫布橫向像素邊界，僅裁剪或擴展邊緣而不縮放原有像素。",
                            "en" => "Change the horizontal canvas boundary by cropping or extending without scaling artwork.",
                            "ja" => "元のピクセルを拡縮せず、横方向の端を拡張またはトリミングします。",
                            "ko" => "기존 픽셀을 확대/축소하지 않고 가로 경계만 확장하거나 자릅니다."
                        },
                    ) {
                        NumberInput(
                            id: cs_w,
                            label: tr! { "zh-Hans" => "宽", "zh-Hant" => "寬", "en" => "Width", "ja" => "幅", "ko" => "너비" },
                            current: app.preferences.default_new_width,
                            min: 1,
                            max: 16000,
                            step: 16,
                            precision: 0,
                        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "目标画布高度",
                            "zh-Hant" => "目標畫布高度",
                            "en" => "Target Canvas Height",
                            "ja" => "変更後のキャンバス高さ",
                            "ko" => "대상 캔버스 높이"
                        },
                        detail: tr! {
                            "zh-Hans" => "修改画布纵向像素边界，仅裁剪或扩展边缘而不缩放原有像素。",
                            "zh-Hant" => "修改畫布縱向像素邊界，僅裁剪或擴展邊緣而不縮放原有像素。",
                            "en" => "Change the vertical canvas boundary by cropping or extending without scaling artwork.",
                            "ja" => "元のピクセルを拡縮せず、縦方向の端を拡張またはトリミングします。",
                            "ko" => "기존 픽셀을 확대/축소하지 않고 세로 경계만 확장하거나 자릅니다."
                        },
                    ) {
                        NumberInput(
                            id: cs_h,
                            label: tr! { "zh-Hans" => "高", "zh-Hant" => "高", "en" => "Height", "ja" => "高さ", "ko" => "높이" },
                            current: app.preferences.default_new_height,
                            min: 1,
                            max: 16000,
                            step: 16,
                            precision: 0,
                        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
                    }
                }

                // 9-grid anchor selector
                Section(title: tr! { "zh-Hans" => "定位锚点", "zh-Hant" => "定位錨點", "en" => "Anchor", "ja" => "基準位置", "ko" => "기준점" }) {
                    Column(gap: 4) {
                        Row(gap: 4) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "左上锚点",
                                    "zh-Hant" => "左上錨點",
                                    "en" => "Top-Left Anchor",
                                    "ja" => "左上基準",
                                    "ko" => "좌측 상단 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图左上角不动，向右和向下扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "固定原圖左上角不動，向右和向下擴展或裁剪畫布尺寸。",
                                    "en" => "Pin existing artwork to the top-left corner and expand or crop rightward and downward.",
                                    "ja" => "元の絵を左上に固定し、右と下方向へキャンバスを拡張または切り抜きます。",
                                    "ko" => "기존 그림을 왼쪽 위에 고정하고 오른쪽과 아래쪽으로 캔버스를 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_tl, label: tr! { "zh-Hans" => "↖", "zh-Hant" => "↖", "en" => "↖", "ja" => "↖", "ko" => "↖" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::TopLeft)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "顶部居中锚点",
                                    "zh-Hant" => "頂部置中錨點",
                                    "en" => "Top-Center Anchor",
                                    "ja" => "上中央基準",
                                    "ko" => "상단 중앙 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图顶边居中，向左右及下方均匀扩展或裁剪画布。",
                                    "zh-Hant" => "固定原圖頂邊置中，向左右及下方均勻擴展或裁剪畫布。",
                                    "en" => "Pin artwork to the top edge and expand or crop evenly left, right, and downward.",
                                    "ja" => "元の絵を上端中央に固定し、左右と下方向へ拡張または切り抜きます。",
                                    "ko" => "기존 그림을 위쪽 중앙에 고정하고 좌우와 아래쪽으로 균등하게 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_tc, label: tr! { "zh-Hans" => "↑", "zh-Hant" => "↑", "en" => "↑", "ja" => "↑", "ko" => "↑" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::TopCenter)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "右上锚点",
                                    "zh-Hant" => "右上錨點",
                                    "en" => "Top-Right Anchor",
                                    "ja" => "右上基準",
                                    "ko" => "우측 상단 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图右上角不动，向左和向下扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "固定原圖右上角不動，向左和向下擴展或裁剪畫布尺寸。",
                                    "en" => "Pin existing artwork to the top-right corner and expand or crop leftward and downward.",
                                    "ja" => "元の絵を右上に固定し、左と下方向へキャンバスを拡張または切り抜きます。",
                                    "ko" => "기존 그림을 오른쪽 위에 고정하고 왼쪽과 아래쪽으로 캔버스를 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_tr, label: tr! { "zh-Hans" => "↗", "zh-Hant" => "↗", "en" => "↗", "ja" => "↗", "ko" => "↗" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::TopRight)
                            }
                        }
                        Row(gap: 4) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "左侧居中锚点",
                                    "zh-Hant" => "左側置中錨點",
                                    "en" => "Middle-Left Anchor",
                                    "ja" => "左中央基準",
                                    "ko" => "좌측 중앙 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图左边居中，向上下及右侧扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "固定原圖左邊置中，向上下及右側擴展或裁剪畫布尺寸。",
                                    "en" => "Pin artwork to the left edge and expand or crop vertically and rightward.",
                                    "ja" => "元の絵を左端中央に固定し、上下と右方向へ拡張または切り抜きます。",
                                    "ko" => "기존 그림을 왼쪽 중앙에 고정하고 상하와 오른쪽으로 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_ml, label: tr! { "zh-Hans" => "←", "zh-Hant" => "←", "en" => "←", "ja" => "←", "ko" => "←" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::MiddleLeft)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "中心锚点",
                                    "zh-Hant" => "中心錨點",
                                    "en" => "Center Anchor",
                                    "ja" => "中央基準",
                                    "ko" => "중앙 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "保持原画面居中不变，向四周均匀扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "保持原畫面置中不變，向四周均勻擴展或裁剪畫布尺寸。",
                                    "en" => "Keep existing artwork centered and expand or crop evenly on all four sides.",
                                    "ja" => "元の絵を中央に保ったまま、上下左右へ均等にキャンバスを拡張または切り抜きます。",
                                    "ko" => "기존 그림을 가운데에 유지한 채 사방으로 균등하게 캔버스를 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_c, label: tr! { "zh-Hans" => "●", "zh-Hant" => "●", "en" => "●", "ja" => "●", "ko" => "●" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::Center)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "右侧居中锚点",
                                    "zh-Hant" => "右側置中錨點",
                                    "en" => "Middle-Right Anchor",
                                    "ja" => "右中央基準",
                                    "ko" => "우측 중앙 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图右边居中，向上下及左侧扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "固定原圖右邊置中，向上下及左側擴展或裁剪畫布尺寸。",
                                    "en" => "Pin artwork to the right edge and expand or crop vertically and leftward.",
                                    "ja" => "元の絵を右端中央に固定し、上下と左方向へ拡張または切り抜きます。",
                                    "ko" => "기존 그림을 오른쪽 중앙에 고정하고 상하와 왼쪽으로 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_mr, label: tr! { "zh-Hans" => "→", "zh-Hant" => "→", "en" => "→", "ja" => "→", "ko" => "→" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::MiddleRight)
                            }
                        }
                        Row(gap: 4) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "左下锚点",
                                    "zh-Hant" => "左下錨點",
                                    "en" => "Bottom-Left Anchor",
                                    "ja" => "左下基準",
                                    "ko" => "좌측 하단 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图左下角不动，向右和向上扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "固定原圖左下角不動，向右和向上擴展或裁剪畫布尺寸。",
                                    "en" => "Pin existing artwork to the bottom-left corner and expand or crop rightward and upward.",
                                    "ja" => "元の絵を左下に固定し、右と上方向へキャンバスを拡張または切り抜きます。",
                                    "ko" => "기존 그림을 왼쪽 아래에 고정하고 오른쪽과 위쪽으로 캔버스를 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_bl, label: tr! { "zh-Hans" => "↙", "zh-Hant" => "↙", "en" => "↙", "ja" => "↙", "ko" => "↙" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::BottomLeft)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "底部居中锚点",
                                    "zh-Hant" => "底部置中錨點",
                                    "en" => "Bottom-Center Anchor",
                                    "ja" => "下中央基準",
                                    "ko" => "하단 중앙 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图底边居中，向左右及上方均匀扩展或裁剪画布。",
                                    "zh-Hant" => "固定原圖底邊置中，向左右及上方均勻擴展或裁剪畫布。",
                                    "en" => "Pin artwork to the bottom edge and expand or crop evenly left, right, and upward.",
                                    "ja" => "元の絵を下端中央に固定し、左右と上方向へ拡張または切り抜きます。",
                                    "ko" => "기존 그림을 아래쪽 중앙에 고정하고 좌우와 위쪽으로 균등하게 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_bc, label: tr! { "zh-Hans" => "↓", "zh-Hant" => "↓", "en" => "↓", "ja" => "↓", "ko" => "↓" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::BottomCenter)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "右下锚点",
                                    "zh-Hant" => "右下錨點",
                                    "en" => "Bottom-Right Anchor",
                                    "ja" => "右下基準",
                                    "ko" => "우측 하단 기준점"
                                },
                                detail: tr! {
                                    "zh-Hans" => "固定原图右下角不动，向左和向上扩展或裁剪画布尺寸。",
                                    "zh-Hant" => "固定原圖右下角不動，向左和向上擴展或裁剪畫布尺寸。",
                                    "en" => "Pin existing artwork to the bottom-right corner and expand or crop leftward and upward.",
                                    "ja" => "元の絵を右下に固定し、左と上方向へキャンバスを拡張または切り抜きます。",
                                    "ko" => "기존 그림을 오른쪽 아래에 고정하고 왼쪽과 위쪽으로 캔버스를 확장/자릅니다."
                                },
                            ) {
                                Button(id: anc_br, label: tr! { "zh-Hans" => "↘", "zh-Hant" => "↘", "en" => "↘", "ja" => "↘", "ko" => "↘" }, variant: sharp_btn) => draft.resize_anchor.set(CanvasAnchor::BottomRight)
                            }
                        }
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "定位锚点",
                            "zh-Hant" => "定位錨點",
                            "en" => "Resize Anchor",
                            "ja" => "基準位置の選択",
                            "ko" => "기준점 선택"
                        },
                        detail: tr! {
                            "zh-Hans" => "根据所选基准点固定现有画面位置，并向其余方向扩展或裁剪画布。",
                            "zh-Hant" => "根據所選基準點固定現有畫面位置，並向其餘方向擴展或裁剪畫布。",
                            "en" => "Lock current artwork to the chosen reference point while expanding or cropping remaining edges.",
                            "ja" => "指定した基準点に元の絵を固定し、それ以外の方向からサイズを調整します。",
                            "ko" => "선택한 기준점에 기존 그림을 고정하고 나머지 방향으로 캔버스를 확장하거나 자릅니다."
                        },
                    ) {
                        Picker(
                            id: cs_anchor_pick,
                            label: tr! { "zh-Hans" => "锚点", "zh-Hant" => "錨點", "en" => "Anchor", "ja" => "基準位置", "ko" => "기준점" },
                            value: draft.resize_anchor,
                            style: menu,
                        )
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: cs_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.close_dialog()
                    Button(id: cs_apply, label: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" }, prominence: prominent, variant: sharp_primary) => app.resize_canvas(app.preferences.default_new_width, app.preferences.default_new_height, draft.resize_anchor)
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 4. Image Size modal with aspect ratio lock & Nearest / Bilinear resampling.
#[component]
pub fn image_size_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 440) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Text(
                    content: tr! { "zh-Hans" => "图像大小", "zh-Hant" => "圖像大小", "en" => "Image Size", "ja" => "画像解像度", "ko" => "이미지 크기" },
                    style: headline,
                )
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "目标图像宽度",
                            "zh-Hant" => "目標圖像寬度",
                            "en" => "Target Image Width",
                            "ja" => "変更後の画像幅",
                            "ko" => "대상 이미지 너비"
                        },
                        detail: tr! {
                            "zh-Hans" => "按选定重采样算法整体缩放所有图层的横向像素分辨率。",
                            "zh-Hant" => "按選定重取樣演算法整體縮放所有圖層的橫向像素解析度。",
                            "en" => "Scale all layers horizontally to this pixel width using the selected resampling method.",
                            "ja" => "選択した補間方法で全レイヤーの横解像度をリサイズします。",
                            "ko" => "선택한 리샘플링 방식으로 모든 레이어의 가로 해상도를 조절합니다."
                        },
                    ) {
                        NumberInput(
                            id: is_w,
                            label: tr! { "zh-Hans" => "宽", "zh-Hant" => "寬", "en" => "Width", "ja" => "幅", "ko" => "너비" },
                            current: app.preferences.default_new_width,
                            min: 1,
                            max: 16000,
                            step: 16,
                            precision: 0,
                        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "目标图像高度",
                            "zh-Hant" => "目標圖像高度",
                            "en" => "Target Image Height",
                            "ja" => "変更後の画像高さ",
                            "ko" => "대상 이미지 높이"
                        },
                        detail: tr! {
                            "zh-Hans" => "按选定重采样算法整体缩放所有图层的纵向像素分辨率。",
                            "zh-Hant" => "按選定重取樣演算法整體縮放所有圖層的縱向像素解析度。",
                            "en" => "Scale all layers vertically to this pixel height using the selected resampling method.",
                            "ja" => "選択した補間方法で全レイヤーの縦解像度をリサイズします。",
                            "ko" => "선택한 리샘플링 방식으로 모든 레이어의 세로 해상도를 조절합니다."
                        },
                    ) {
                        NumberInput(
                            id: is_h,
                            label: tr! { "zh-Hans" => "高", "zh-Hant" => "高", "en" => "Height", "ja" => "高さ", "ko" => "높이" },
                            current: app.preferences.default_new_height,
                            min: 1,
                            max: 16000,
                            step: 16,
                            precision: 0,
                        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "锁定纵横比",
                        "zh-Hant" => "鎖定長寬比",
                        "en" => "Lock Aspect Ratio",
                        "ja" => "縦横比を固定",
                        "ko" => "가로세로 비율 잠금"
                    },
                    detail: tr! {
                        "zh-Hans" => "保持当前宽高比例联动调整，防止缩放图像时发生拉伸变形。",
                        "zh-Hant" => "保持目前寬高比例聯動調整，防止縮放圖像時發生拉伸變形。",
                        "en" => "Keep width and height proportional while resizing to prevent stretching distortion.",
                        "ja" => "現在の縦横比を保ったままリサイズし、画像の引き伸ばしや歪みを防ぎます。",
                        "ko" => "크기 변경 시 현재 비율을 연동해 이미지가 늘어나거나 왜곡되는 것을 방지합니다."
                    },
                ) {
                    Switch(
                        id: is_lock,
                        label: tr! { "zh-Hans" => "锁定纵横比", "zh-Hant" => "鎖定長寬比", "en" => "Lock Aspect Ratio", "ja" => "縦横比を固定", "ko" => "가로세로 비율 잠금" },
                        value: draft.resize_lock_aspect,
                        style: checkbox,
                    )
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "重采样算法",
                        "zh-Hant" => "重取樣演算法",
                        "en" => "Resampling Algorithm",
                        "ja" => "補間アルゴリズム",
                        "ko" => "리샘플링 알고리즘"
                    },
                    detail: tr! {
                        "zh-Hans" => "最邻近保留硬朗像素边缘适合像素画；双线性平滑插值适合插画缩放。",
                        "zh-Hant" => "最鄰近保留硬朗像素邊緣適合像素畫；雙線性平滑插值適合插畫縮放。",
                        "en" => "Nearest preserves crisp pixel edges for pixel art; Bilinear smoothly interpolates illustrations.",
                        "ja" => "ニアレストはドット絵の硬い輪郭を保持し、バイリニアはイラストを滑らかに補間します。",
                        "ko" => "최근접은 픽셀 아트의 선명한 경계를 유지하고, 이중선형은 일러스트를 부드럽게 보간합니다."
                    },
                ) {
                    Picker(
                        id: is_resample,
                        label: tr! { "zh-Hans" => "重采样算法", "zh-Hant" => "重取樣演算法", "en" => "Resampling", "ja" => "補間方法", "ko" => "리샘플링" },
                        value: draft.resize_resample,
                        style: segmented,
                    )
                }
                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: is_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.close_dialog()
                    Button(id: is_apply, label: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" }, prominence: prominent, variant: sharp_primary) => app.resize_image(app.preferences.default_new_width, app.preferences.default_new_height, draft.resize_resample)
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 5. Export Artwork modal: Bitmap (PNG / WebP lossy & lossless / quality 1–100 / scale /
/// 0–9 edge softening) + Vector SVG (2–16 colors / Douglas-Peucker ε 0.5–4.0) + PSD / SAI2.
#[component]
pub fn export_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 560, height: 520) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "导出作品", "zh-Hant" => "匯出作品", "en" => "Export Artwork", "ja" => "作品を書き出し", "ko" => "작품 내보내기" },
                        style: headline,
                    )
                    Spacer
                    Text(
                        content: tr! {
                            "zh-Hans" => "{w} × {h} px",
                            "zh-Hant" => "{w} × {h} px",
                            "en" => "{w} × {h} px",
                            "ja" => "{w} × {h} px",
                            "ko" => "{w} × {h} px";
                            w: app.export_options.width,
                            h: app.export_options.height
                        },
                        style: code,
                        emphasis: secondary,
                    )
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "导出类型",
                        "zh-Hant" => "匯出類型",
                        "en" => "Export Mode",
                        "ja" => "書き出しモード",
                        "ko" => "내보내기 모드"
                    },
                    detail: tr! {
                        "zh-Hans" => "位图适合常规栅格出图；矢量模式可将色块画面转为可编辑 SVG 路径。",
                        "zh-Hant" => "點陣圖適合常規柵格出圖；向量模式可將色塊畫面轉為可編輯 SVG 路徑。",
                        "en" => "Bitmap exports raster images with scaling and softening; Vector traces flat regions into editable SVG paths.",
                        "ja" => "ビットマップは通常のラスタ出力、ベクターは面を SVG パスへ自動トレースします。",
                        "ko" => "비트맵은 일반 래스터 이미지로, 벡터 모드는 영역을 편집 가능한 SVG 경로로 변환합니다."
                    },
                ) {
                    Picker(
                        id: exp_mode,
                        label: tr! { "zh-Hans" => "导出类型", "zh-Hant" => "匯出類型", "en" => "Export Mode", "ja" => "書き出し形式", "ko" => "내보내기 형식" },
                        selected: app.export_options.mode,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_export_params(
                        app.export_options.mode,
                        app.export_options.bitmap_format,
                        app.export_options.scale,
                        app.export_options.resample,
                        app.export_options.webp_lossless,
                        app.export_options.webp_quality,
                        app.export_options.edge_softening_enabled,
                        app.export_options.edge_softening_level,
                        app.export_options.vector_max_colors,
                        app.export_options.vector_simplify_epsilon,
                    )
                }
                Divider

                ScrollView {
                    Column(gap: 10) {
                        match app.export_options.mode {
                            ExportModeKind::Bitmap => {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "位图图像格式",
                                        "zh-Hant" => "點陣圖圖像格式",
                                        "en" => "Bitmap Format",
                                        "ja" => "ビットマップ形式",
                                        "ko" => "비트맵 포맷"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "PNG 无损保留透明通道；WebP 体积更小且支持有损或无损压缩。",
                                        "zh-Hant" => "PNG 無損保留透明色版；WebP 體積更小且支援有損或無損壓縮。",
                                        "en" => "PNG preserves lossless pixels with alpha; WebP creates smaller files with lossy or lossless options.",
                                        "ja" => "PNG は透過付き可逆保存、WebP は軽量で可逆・非可逆圧縮を選べます。",
                                        "ko" => "PNG는 투명 채널을 무손실로 유지하며, WebP는 더 작은 용량에 손실/무손실 압축을 지원합니다."
                                    },
                                ) {
                                    Picker(
                                        id: exp_bmp_fmt,
                                        label: tr! { "zh-Hans" => "图像格式", "zh-Hant" => "圖像格式", "en" => "Format", "ja" => "フォーマット", "ko" => "포맷" },
                                        selected: app.export_options.bitmap_format,
                                        style: segmented,
                                    ) => app.set_export_params(
                                        app.export_options.mode,
                                        app.export_options.bitmap_format,
                                        app.export_options.scale,
                                        app.export_options.resample,
                                        app.export_options.webp_lossless,
                                        app.export_options.webp_quality,
                                        app.export_options.edge_softening_enabled,
                                        app.export_options.edge_softening_level,
                                        app.export_options.vector_max_colors,
                                        app.export_options.vector_simplify_epsilon,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导出缩放倍率",
                                        "zh-Hant" => "匯出縮放倍率",
                                        "en" => "Export Scale",
                                        "ja" => "書き出し倍率",
                                        "ko" => "내보내기 배율"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "按 0.25×–4× 倍率缩放输出分辨率，不影响当前工程原画布尺寸。",
                                        "zh-Hant" => "按 0.25×–4× 倍率縮放輸出解析度，不影響目前專案原畫布尺寸。",
                                        "en" => "Scale exported output from 0.25× to 4× without modifying your original canvas dimensions.",
                                        "ja" => "元キャンバスを変えずに 0.25×〜4× の倍率で出力解像度を拡縮します。",
                                        "ko" => "원본 캔버스 크기를 변경하지 않고 출력 해상도를 0.25×~4×로 조절합니다."
                                    },
                                ) {
                                    Row(gap: 8, align: center) {
                                        Text(content: tr! { "zh-Hans" => "缩放倍率", "zh-Hant" => "縮放倍率", "en" => "Scale", "ja" => "倍率", "ko" => "배율" }, style: caption)
                                        Slider(
                                            id: exp_scale,
                                            label: tr! { "zh-Hans" => "缩放倍率", "zh-Hant" => "縮放倍率", "en" => "Scale", "ja" => "倍率", "ko" => "배율" },
                                            label_hidden: true,
                                            current: app.export_options.scale,
                                            continuous: true,
                                            min: 0.25,
                                            max: 4,
                                            step: 0.25,
                                        ) => app.set_export_params(
                                            app.export_options.mode,
                                            app.export_options.bitmap_format,
                                            app.export_options.scale,
                                            app.export_options.resample,
                                            app.export_options.webp_lossless,
                                            app.export_options.webp_quality,
                                            app.export_options.edge_softening_enabled,
                                            app.export_options.edge_softening_level,
                                            app.export_options.vector_max_colors,
                                            app.export_options.vector_simplify_epsilon,
                                        )
                                        Text(content: tr! { "zh-Hans" => "{s}×", "zh-Hant" => "{s}×", "en" => "{s}×", "ja" => "{s}×", "ko" => "{s}×"; s: app.export_options.scale }, style: code)
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "缩放重采样",
                                        "zh-Hant" => "縮放重取樣",
                                        "en" => "Export Resampling",
                                        "ja" => "書き出し補間",
                                        "ko" => "내보내기 보간"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "控制倍率导出时的像素插值方式：最邻近保硬边，双线性更平滑。",
                                        "zh-Hant" => "控制倍率匯出時的像素插值方式：最鄰近保硬邊，雙線性更平滑。",
                                        "en" => "Choose Nearest to keep crisp pixel-art edges or Bilinear for smooth scaled output.",
                                        "ja" => "倍率変更時の補間方式を選択します。ニアレストは硬質、バイリニアは滑らかです。",
                                        "ko" => "배율 출력 시 최근접은 선명한 픽셀 경계를, 이중선형은 부드러운 전환을 유지합니다."
                                    },
                                ) {
                                    Picker(
                                        id: exp_resample,
                                        label: tr! { "zh-Hans" => "重采样", "zh-Hant" => "重取樣", "en" => "Resample", "ja" => "補間", "ko" => "보간" },
                                        selected: app.export_options.resample,
                                        style: segmented,
                                    ) => app.set_export_params(
                                        app.export_options.mode,
                                        app.export_options.bitmap_format,
                                        app.export_options.scale,
                                        app.export_options.resample,
                                        app.export_options.webp_lossless,
                                        app.export_options.webp_quality,
                                        app.export_options.edge_softening_enabled,
                                        app.export_options.edge_softening_level,
                                        app.export_options.vector_max_colors,
                                        app.export_options.vector_simplify_epsilon,
                                    )
                                }
                                if app.export_options.bitmap_format == BitmapExportFormat::Webp {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "WebP 无损压缩",
                                            "zh-Hant" => "WebP 無損壓縮",
                                            "en" => "WebP Lossless Compression",
                                            "ja" => "WebP 可逆圧縮",
                                            "ko" => "WebP 무손실 압축"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "开启后完全保留原始像素细节与透明边缘，关闭则启用高压缩率有损模式。",
                                            "zh-Hant" => "開啟後完全保留原始像素細節與透明邊緣，關閉則啟用高壓縮率有損模式。",
                                            "en" => "Preserve exact pixels and alpha edges; disable for smaller lossy WebP files.",
                                            "ja" => "オンで元のピクセルと透過端を無劣化保持、オフで高圧縮な非可逆保存になります。",
                                            "ko" => "켜면 원본 픽셀과 투명 경계를 손실 없이 보존하고, 끄면 더 작은 손실 압축을 사용합니다."
                                        },
                                    ) {
                                        Switch(
                                            id: exp_webp_ll,
                                            label: tr! { "zh-Hans" => "WebP 无损压缩", "zh-Hant" => "WebP 無損壓縮", "en" => "WebP Lossless", "ja" => "WebP 可逆圧縮", "ko" => "WebP 무손실" },
                                            checked: app.export_options.webp_lossless,
                                        ) => app.set_export_params(
                                            app.export_options.mode,
                                            app.export_options.bitmap_format,
                                            app.export_options.scale,
                                            app.export_options.resample,
                                            app.export_options.webp_lossless,
                                            app.export_options.webp_quality,
                                            app.export_options.edge_softening_enabled,
                                            app.export_options.edge_softening_level,
                                            app.export_options.vector_max_colors,
                                            app.export_options.vector_simplify_epsilon,
                                        )
                                    }
                                    if !app.export_options.webp_lossless {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "WebP 压缩质量",
                                                "zh-Hant" => "WebP 壓縮品質",
                                                "en" => "WebP Quality",
                                                "ja" => "WebP 品質",
                                                "ko" => "WebP 압축 품질"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "控制有损 WebP 的画质（1%–100%），数值越高细节越清晰、文件越大。",
                                                "zh-Hant" => "控制有損 WebP 的畫質（1%–100%），數值越高細節越清晰、檔案越大。",
                                                "en" => "Adjust lossy WebP fidelity (1%–100%); higher values retain sharper detail with larger file size.",
                                                "ja" => "非可逆 WebP の画質（1%〜100%）を調整します。高いほど高精細ですが容量が増えます。",
                                                "ko" => "손실 WebP 화질(1%~100%)을 조절합니다. 값이 높을수록 선명하지만 파일 크기가 커집니다."
                                            },
                                        ) {
                                            Row(gap: 8, align: center) {
                                                Text(content: tr! { "zh-Hans" => "质量", "zh-Hant" => "品質", "en" => "Quality", "ja" => "品質", "ko" => "품질" }, style: caption)
                                                Slider(
                                                    id: exp_webp_q,
                                                    label: tr! { "zh-Hans" => "质量", "zh-Hant" => "品質", "en" => "Quality", "ja" => "品質", "ko" => "품질" },
                                                    label_hidden: true,
                                                    current: app.export_options.webp_quality,
                                                    continuous: true,
                                                    min: 1,
                                                    max: 100,
                                                    step: 1,
                                                ) => app.set_export_params(
                                                    app.export_options.mode,
                                                    app.export_options.bitmap_format,
                                                    app.export_options.scale,
                                                    app.export_options.resample,
                                                    app.export_options.webp_lossless,
                                                    app.export_options.webp_quality,
                                                    app.export_options.edge_softening_enabled,
                                                    app.export_options.edge_softening_level,
                                                    app.export_options.vector_max_colors,
                                                    app.export_options.vector_simplify_epsilon,
                                                )
                                                Text(content: tr! { "zh-Hans" => "{q}%", "zh-Hant" => "{q}%", "en" => "{q}%", "ja" => "{q}%", "ko" => "{q}%"; q: app.export_options.webp_quality }, style: code)
                                            }
                                        }
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "导出前边缘二次柔化",
                                        "zh-Hant" => "匯出前邊緣二次柔化",
                                        "en" => "Edge Softening Before Export",
                                        "ja" => "書き出し前エッジ滑らか化",
                                        "ko" => "내보내기 전 가장자리 부드럽게"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在导出成图前对线稿与色块边缘执行柔化平滑，呈现 Retas 动画线条质感。",
                                        "zh-Hant" => "在匯出成圖前對線稿與色塊邊緣執行柔化平滑，呈現 Retas 動畫線條質感。",
                                        "en" => "Smooth jagged line and cel edges before saving while keeping Retas-style line density.",
                                        "ja" => "出力前に線画と塗りのジャギーを滑らかに整え、Retas 風の質感に仕上げます。",
                                        "ko" => "저장 전 선화와 면 경계의 계단 현상을 부드럽게 다듬어 Retas 스타일 선 밀도를 유지합니다."
                                    },
                                ) {
                                    Switch(
                                        id: exp_soften,
                                        label: tr! { "zh-Hans" => "导出前边缘二次柔化", "zh-Hant" => "匯出前邊緣二次柔化", "en" => "Edge Softening Before Export", "ja" => "書き出し前エッジ滑らか化", "ko" => "내보내기 전 가장자리 부드럽게" },
                                        checked: app.export_options.edge_softening_enabled,
                                    ) => app.set_export_params(
                                        app.export_options.mode,
                                        app.export_options.bitmap_format,
                                        app.export_options.scale,
                                        app.export_options.resample,
                                        app.export_options.webp_lossless,
                                        app.export_options.webp_quality,
                                        app.export_options.edge_softening_enabled,
                                        app.export_options.edge_softening_level,
                                        app.export_options.vector_max_colors,
                                        app.export_options.vector_simplify_epsilon,
                                    )
                                }
                                if app.export_options.edge_softening_enabled {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "边缘柔化等级",
                                            "zh-Hant" => "邊緣柔化等級",
                                            "en" => "Edge Softening Level",
                                            "ja" => "エッジ滑らか化強度",
                                            "ko" => "가장자리 부드러움 강도"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "控制导出柔化强度（0–9），0 级保持像素硬边，数值越高过渡越柔和。",
                                            "zh-Hant" => "控制匯出柔化強度（0–9），0 級保持像素硬邊，數值越高過渡越柔和。",
                                            "en" => "Set softening strength (0–9); 0 keeps crisp hard pixels while higher levels blend edges more.",
                                            "ja" => "柔化の強さ（0〜9）を調整します。0 は硬い輪郭を保ち、高いほど滑らかになります。",
                                            "ko" => "내보내기 전 부드러움 강도(0~9)를 조절합니다. 0은 픽셀 경계를 유지하며 높을수록 부드러워집니다."
                                        },
                                    ) {
                                        Row(gap: 8, align: center) {
                                            Text(content: tr! { "zh-Hans" => "柔化等级 (0–9)", "zh-Hant" => "柔化等級 (0–9)", "en" => "Level (0–9)", "ja" => "強度 (0–9)", "ko" => "강도 (0–9)" }, style: caption)
                                            Slider(
                                                id: exp_soften_lvl,
                                                label: tr! { "zh-Hans" => "柔化等级", "zh-Hant" => "柔化等級", "en" => "Level", "ja" => "強度", "ko" => "강도" },
                                                label_hidden: true,
                                                current: app.export_options.edge_softening_level,
                                                continuous: true,
                                                min: 0,
                                                max: 9,
                                                step: 1,
                                            ) => app.set_export_params(
                                                app.export_options.mode,
                                                app.export_options.bitmap_format,
                                                app.export_options.scale,
                                                app.export_options.resample,
                                                app.export_options.webp_lossless,
                                                app.export_options.webp_quality,
                                                app.export_options.edge_softening_enabled,
                                                app.export_options.edge_softening_level,
                                                app.export_options.vector_max_colors,
                                                app.export_options.vector_simplify_epsilon,
                                            )
                                            Text(content: tr! { "zh-Hans" => "{lvl}", "zh-Hant" => "{lvl}", "en" => "{lvl}", "ja" => "{lvl}", "ko" => "{lvl}"; lvl: app.export_options.edge_softening_level }, style: code)
                                        }
                                    }
                                }
                            }
                            ExportModeKind::Vector => {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "矢量最大色数",
                                        "zh-Hant" => "向量最大色數",
                                        "en" => "Vector Max Colors",
                                        "ja" => "ベクター最大色数",
                                        "ko" => "벡터 최대 색상 수"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "限制 SVG 矢量化提取的颜色上限（2–16 色），色数越少路径越简洁。",
                                        "zh-Hant" => "限制 SVG 向量化擷取的顏色上限（2–16 色），色數越少路徑越簡潔。",
                                        "en" => "Cap the number of traced SVG colors (2–16); fewer colors yield cleaner vector layers.",
                                        "ja" => "SVG トレース時の最大色数（2〜16 色）を指定します。少ないほどパスが簡潔になります。",
                                        "ko" => "SVG 벡터화 시 추출할 최대 색상 수(2~16)를 제한합니다. 적을수록 경로가 간결해집니다."
                                    },
                                ) {
                                    Row(gap: 8, align: center) {
                                        Text(content: tr! { "zh-Hans" => "最大色数 (2–16)", "zh-Hant" => "最大色數 (2–16)", "en" => "Max Colors (2–16)", "ja" => "最大色数 (2–16)", "ko" => "최대 색상 수 (2–16)" }, style: caption)
                                        Slider(
                                            id: exp_vec_c,
                                            label: tr! { "zh-Hans" => "最大色数", "zh-Hant" => "最大色數", "en" => "Max Colors", "ja" => "最大色数", "ko" => "최대 색상" },
                                            label_hidden: true,
                                            current: app.export_options.vector_max_colors,
                                            continuous: true,
                                            min: 2,
                                            max: 16,
                                            step: 1,
                                        ) => app.set_export_params(
                                            app.export_options.mode,
                                            app.export_options.bitmap_format,
                                            app.export_options.scale,
                                            app.export_options.resample,
                                            app.export_options.webp_lossless,
                                            app.export_options.webp_quality,
                                            app.export_options.edge_softening_enabled,
                                            app.export_options.edge_softening_level,
                                            app.export_options.vector_max_colors,
                                            app.export_options.vector_simplify_epsilon,
                                        )
                                        Text(content: tr! { "zh-Hans" => "{n}", "zh-Hant" => "{n}", "en" => "{n}", "ja" => "{n}", "ko" => "{n}"; n: app.export_options.vector_max_colors }, style: code)
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "SVG 路径简化值 ε",
                                        "zh-Hant" => "SVG 路徑簡化值 ε",
                                        "en" => "SVG Path Simplify (ε)",
                                        "ja" => "SVG パス簡略化 ε",
                                        "ko" => "SVG 경로 단순화 ε"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "控制矢量轮廓简化强度，数值越高节点越少、SVG 文件越精简。",
                                        "zh-Hant" => "控制向量輪廓簡化強度，數值越高節點越少、SVG 檔案越精簡。",
                                        "en" => "Control Douglas-Peucker path simplification; higher values reduce nodes and shrink SVG size.",
                                        "ja" => "Douglas-Peucker 法の簡略化強度です。高いほど頂点が減り SVG が軽量になります。",
                                        "ko" => "Douglas-Peucker 윤곽 단순화 강도입니다. 높을수록 노드가 줄고 SVG가 가벼워집니다."
                                    },
                                ) {
                                    Row(gap: 8, align: center) {
                                        Text(content: tr! { "zh-Hans" => "路径简化 ε", "zh-Hant" => "路徑簡化 ε", "en" => "Simplify ε", "ja" => "パス簡略化 ε", "ko" => "경로 단순화 ε" }, style: caption)
                                        Slider(
                                            id: exp_vec_eps,
                                            label: tr! { "zh-Hans" => "路径简化", "zh-Hant" => "路徑簡化", "en" => "Simplify", "ja" => "簡略化", "ko" => "단순화" },
                                            label_hidden: true,
                                            current: app.export_options.vector_simplify_epsilon,
                                            continuous: true,
                                            min: 0.5,
                                            max: 4,
                                            step: 0.1,
                                        ) => app.set_export_params(
                                            app.export_options.mode,
                                            app.export_options.bitmap_format,
                                            app.export_options.scale,
                                            app.export_options.resample,
                                            app.export_options.webp_lossless,
                                            app.export_options.webp_quality,
                                            app.export_options.edge_softening_enabled,
                                            app.export_options.edge_softening_level,
                                            app.export_options.vector_max_colors,
                                            app.export_options.vector_simplify_epsilon,
                                        )
                                        Text(content: tr! { "zh-Hans" => "{e}", "zh-Hant" => "{e}", "en" => "{e}", "ja" => "{e}", "ko" => "{e}"; e: app.export_options.vector_simplify_epsilon }, style: code)
                                    }
                                }
                            }
                        }

                        Divider
                        Row(gap: 8, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "导出 PSD 工程",
                                    "zh-Hant" => "匯出 PSD 專案",
                                    "en" => "Export PSD Document",
                                    "ja" => "PSD 形式で書き出し",
                                    "ko" => "PSD 파일로 내보내기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "保留图层结构与混合模式导出为 Photoshop .psd 文件。",
                                    "zh-Hant" => "保留圖層結構與混合模式匯出為 Photoshop .psd 檔案。",
                                    "en" => "Save the artwork as a layered Photoshop .psd file preserving blend modes.",
                                    "ja" => "レイヤー構成や合成モードを保持したまま Photoshop .psd として保存します。",
                                    "ko" => "레이어 구조와 블렌딩 모드를 유지한 Photoshop .psd 파일로 저장합니다."
                                },
                            ) {
                                Button(
                                    id: exp_psd_btn,
                                    label: tr! { "zh-Hans" => "导出 .psd…", "zh-Hant" => "匯出 .psd…", "en" => "Export .psd…", "ja" => ".psd 書き出し…", "ko" => ".psd 내보내기…" },
                                    save: draft.export_psd_path,
                                    suggested_name: app.suggested_export_psd_name,
                                    variant: sharp_btn,
                                ) => app.export_psd(draft.export_psd_path)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "导出 SAI2 工程",
                                    "zh-Hant" => "匯出 SAI2 專案",
                                    "en" => "Export SAI2 Document",
                                    "ja" => "SAI2 形式で書き出し",
                                    "ko" => "SAI2 파일로 내보내기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "将当前作品保存为 PaintTool SAI2 兼容的 .sai2 分层文件。",
                                    "zh-Hant" => "將目前作品儲存為 PaintTool SAI2 相容的 .sai2 分層檔案。",
                                    "en" => "Save the current layered artwork in PaintTool SAI2 compatible .sai2 format.",
                                    "ja" => "現在の作品を PaintTool SAI2 互換の .sai2 レイヤーファイルとして保存します。",
                                    "ko" => "현재 작품을 PaintTool SAI2 호환 .sai2 레이어 파일로 저장합니다."
                                },
                            ) {
                                Button(
                                    id: exp_sai2_btn,
                                    label: tr! { "zh-Hans" => "导出 .sai2…", "zh-Hant" => "匯出 .sai2…", "en" => "Export .sai2…", "ja" => ".sai2 書き出し…", "ko" => ".sai2 내보내기…" },
                                    save: draft.export_sai2_path,
                                    suggested_name: app.suggested_export_sai2_name,
                                    variant: sharp_btn,
                                ) => app.export_sai2(draft.export_sai2_path)
                            }
                        }
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: exp_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.close_dialog()
                    if app.features.photos_export && app.export_options.mode == ExportModeKind::Bitmap {
                        Button(
                            id: exp_save_photos,
                            label: tr! { "zh-Hans" => "保存到相册", "zh-Hant" => "儲存至相簿", "en" => "Save to Photos", "ja" => "写真に保存", "ko" => "사진에 저장" },
                            variant: sharp_btn,
                        ) => app.export_artwork_to_photos()
                    }
                    Button(
                        id: exp_save,
                        label: tr! { "zh-Hans" => "导出文件…", "zh-Hant" => "匯出檔案…", "en" => "Export File…", "ja" => "ファイルを書き出し…", "ko" => "파일 내보내기…" },
                        prominence: prominent,
                        save: draft.export_artwork_path,
                        suggested_name: app.suggested_export_artwork_name,
                        variant: sharp_primary,
                    ) => app.export_artwork(draft.export_artwork_path)
                }
            }
            }
        } => app.close_dialog()
    }
}
