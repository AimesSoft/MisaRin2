//! Layers panel (docked & sheet), blend modes, opacity scrub, and drag-reorder rows.

use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::state::StudioDraft;
use crate::tool_bar::{scrub_tick_track, scrub_tick_track_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, LayerSummary};

/// Pure-Bern exact `i64` (0..=100) -> `f64` (0.0..=100.0) sync watch for the active layer's
/// opacity scrub track (zero arithmetic, zero `i64`/`f64` macro mismatch).
#[component]
pub fn sync_layer_opacity_watch(opacity_pct: i64, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Watch(value: opacity_pct) => draft.scrub_layer_opacity.set(
            if opacity_pct < 10 {
                if opacity_pct <= 0 { 0.0 }
                else if opacity_pct == 1 { 1.0 }
                else if opacity_pct == 2 { 2.0 }
                else if opacity_pct == 3 { 3.0 }
                else if opacity_pct == 4 { 4.0 }
                else if opacity_pct == 5 { 5.0 }
                else if opacity_pct == 6 { 6.0 }
                else if opacity_pct == 7 { 7.0 }
                else if opacity_pct == 8 { 8.0 }
                else { 9.0 }
            } else if opacity_pct < 20 {
                if opacity_pct == 10 { 10.0 }
                else if opacity_pct == 11 { 11.0 }
                else if opacity_pct == 12 { 12.0 }
                else if opacity_pct == 13 { 13.0 }
                else if opacity_pct == 14 { 14.0 }
                else if opacity_pct == 15 { 15.0 }
                else if opacity_pct == 16 { 16.0 }
                else if opacity_pct == 17 { 17.0 }
                else if opacity_pct == 18 { 18.0 }
                else { 19.0 }
            } else if opacity_pct < 30 {
                if opacity_pct == 20 { 20.0 }
                else if opacity_pct == 21 { 21.0 }
                else if opacity_pct == 22 { 22.0 }
                else if opacity_pct == 23 { 23.0 }
                else if opacity_pct == 24 { 24.0 }
                else if opacity_pct == 25 { 25.0 }
                else if opacity_pct == 26 { 26.0 }
                else if opacity_pct == 27 { 27.0 }
                else if opacity_pct == 28 { 28.0 }
                else { 29.0 }
            } else if opacity_pct < 40 {
                if opacity_pct == 30 { 30.0 }
                else if opacity_pct == 31 { 31.0 }
                else if opacity_pct == 32 { 32.0 }
                else if opacity_pct == 33 { 33.0 }
                else if opacity_pct == 34 { 34.0 }
                else if opacity_pct == 35 { 35.0 }
                else if opacity_pct == 36 { 36.0 }
                else if opacity_pct == 37 { 37.0 }
                else if opacity_pct == 38 { 38.0 }
                else { 39.0 }
            } else if opacity_pct < 50 {
                if opacity_pct == 40 { 40.0 }
                else if opacity_pct == 41 { 41.0 }
                else if opacity_pct == 42 { 42.0 }
                else if opacity_pct == 43 { 43.0 }
                else if opacity_pct == 44 { 44.0 }
                else if opacity_pct == 45 { 45.0 }
                else if opacity_pct == 46 { 46.0 }
                else if opacity_pct == 47 { 47.0 }
                else if opacity_pct == 48 { 48.0 }
                else { 49.0 }
            } else if opacity_pct < 60 {
                if opacity_pct == 50 { 50.0 }
                else if opacity_pct == 51 { 51.0 }
                else if opacity_pct == 52 { 52.0 }
                else if opacity_pct == 53 { 53.0 }
                else if opacity_pct == 54 { 54.0 }
                else if opacity_pct == 55 { 55.0 }
                else if opacity_pct == 56 { 56.0 }
                else if opacity_pct == 57 { 57.0 }
                else if opacity_pct == 58 { 58.0 }
                else { 59.0 }
            } else if opacity_pct < 70 {
                if opacity_pct == 60 { 60.0 }
                else if opacity_pct == 61 { 61.0 }
                else if opacity_pct == 62 { 62.0 }
                else if opacity_pct == 63 { 63.0 }
                else if opacity_pct == 64 { 64.0 }
                else if opacity_pct == 65 { 65.0 }
                else if opacity_pct == 66 { 66.0 }
                else if opacity_pct == 67 { 67.0 }
                else if opacity_pct == 68 { 68.0 }
                else { 69.0 }
            } else if opacity_pct < 80 {
                if opacity_pct == 70 { 70.0 }
                else if opacity_pct == 71 { 71.0 }
                else if opacity_pct == 72 { 72.0 }
                else if opacity_pct == 73 { 73.0 }
                else if opacity_pct == 74 { 74.0 }
                else if opacity_pct == 75 { 75.0 }
                else if opacity_pct == 76 { 76.0 }
                else if opacity_pct == 77 { 77.0 }
                else if opacity_pct == 78 { 78.0 }
                else { 79.0 }
            } else if opacity_pct < 90 {
                if opacity_pct == 80 { 80.0 }
                else if opacity_pct == 81 { 81.0 }
                else if opacity_pct == 82 { 82.0 }
                else if opacity_pct == 83 { 83.0 }
                else if opacity_pct == 84 { 84.0 }
                else if opacity_pct == 85 { 85.0 }
                else if opacity_pct == 86 { 86.0 }
                else if opacity_pct == 87 { 87.0 }
                else if opacity_pct == 88 { 88.0 }
                else { 89.0 }
            } else {
                if opacity_pct == 90 { 90.0 }
                else if opacity_pct == 91 { 91.0 }
                else if opacity_pct == 92 { 92.0 }
                else if opacity_pct == 93 { 93.0 }
                else if opacity_pct == 94 { 94.0 }
                else if opacity_pct == 95 { 95.0 }
                else if opacity_pct == 96 { 96.0 }
                else if opacity_pct == 97 { 97.0 }
                else if opacity_pct == 98 { 98.0 }
                else if opacity_pct == 99 { 99.0 }
                else { 100.0 }
            }
        )
    }
}

/// Full docked Layer Stack column (PC outer 236px permanent column & iPad Layers tab):
/// - Top header (`图层`)
/// - Blend mode (all 27 modes) + clip / alpha lock / lock toggles + precision scrub opacity track
/// - Independent scrollable full-width draggable layer stack (34×26 thumbnails)
/// - Fixed 28px bottom bare-icon CRUD bar (`+` / `复制` / `向下合并` / `填充` / `清空` / `栅格化` ... `🗑`)
#[component(cached)]
pub fn layers_panel_docked(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: dock_column) {
            Column(gap: 0) {
                // Header
                Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                        style: caption,
                        bold: true,
                        lines: 1,
                    )
                    Spacer
                    if app.has_active_layer {
                        Text(
                            content: tr! {
                                "zh-Hans" => "{mode}",
                                "zh-Hant" => "{mode}",
                                "en" => "{mode}",
                                "ja" => "{mode}",
                                "ko" => "{mode}";
                                mode: app.active_layer_blend_mode
                            },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                }

                // Active layer 3-row controls: (1) blend mode, (2) zero-snapback precision opacity scrub track, (3) clip/alpha lock/lock
                if app.has_active_layer {
                    Stack {
                        if !draft.scrub_layer_opacity_active {
                            sync_layer_opacity_watch(opacity_pct: app.active_layer_opacity_pct)
                        }
                        Column(gap: 6, padding_x: 10, padding_y: 6) {
                            Row(gap: 6, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "图层混合模式",
                                        "zh-Hant" => "圖層混合模式",
                                        "en" => "Layer Blend Mode",
                                        "ja" => "レイヤー合成モード",
                                        "ko" => "레이어 블렌드 모드"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "决定当前图层与下方图层的颜色合成方式，如正片叠底、滤色或叠加。",
                                        "zh-Hant" => "決定目前圖層與下方圖層的顏色合成方式，如色彩增值、濾色或覆蓋。",
                                        "en" => "Controls how this layer's colors composite with layers below (e.g. Multiply, Screen, Overlay).",
                                        "ja" => "乗算・スクリーン・オーバーレイなど、下位レイヤーとの色の合成方法を選びます。",
                                        "ko" => "곱하기, 스크린, 오버레이 등 아래 레이어와 색상이 합성되는 방식을 결정합니다."
                                    },
                                ) {
                                    Picker(
                                        id: active_layer_blend,
                                        label: tr! { "zh-Hans" => "混合模式", "zh-Hant" => "混合模式", "en" => "Blend Mode", "ja" => "合成モード", "ko" => "블렌드 모드" },
                                        selected: app.active_layer_blend_mode,
                                        style: menu,
                                        label_hidden: true,
                                    ) => app.set_layer_blend_mode(app.active_layer_id, app.active_layer_blend_mode)
                                }
                                Spacer
                            }
                            Row(gap: 6, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Stack(width: 106, height: 28) {
                                    if draft.scrub_layer_opacity_active {
                                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                                    } else {
                                        Stack(variant: scrub_box, width: 106, height: 28) {}
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "图层不透明度",
                                            "zh-Hant" => "圖層不透明度",
                                            "en" => "Layer Opacity",
                                            "ja" => "レイヤー不透明度",
                                            "ko" => "레이어 불투명도"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "左右拖拽或滚动滚轮微调当前图层的整体透叠程度（0% 透明至 100% 不透明）。",
                                            "zh-Hant" => "左右拖曳或滾動滾輪微調目前圖層的整體透疊程度（0% 透明至 100% 不透明）。",
                                            "en" => "Drag horizontally or scroll to adjust active layer transparency from 0% invisible to 100% solid.",
                                            "ja" => "左右ドラッグまたはホイール操作で現在レイヤーの不透明度（0%〜100%）を調整します。",
                                            "ko" => "좌우 드래그 또는 마우스 휠로 현재 레이어의 불투명도(0%~100%)를 조절합니다."
                                        },
                                    ) {
                                        Swipe(
                                            id: active_layer_opacity,
                                            label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                            value: draft.scrub_layer_opacity,
                                            min: 0,
                                            max: 100,
                                            axis: horizontal,
                                            track: true,
                                            continuous: true,
                                            active: draft.scrub_layer_opacity_active,
                                        ) {
                                            OnCommit => app.commit_layer_opacity_pct(app.active_layer_id, draft.scrub_layer_opacity)
                                            Stack(width: 106, height: 28) {
                                                WheelUp => app.set_layer_opacity_pct(
                                                    app.active_layer_id,
                                                    if app.active_layer_opacity_pct < 5 { 5.0 }
                                                    else if app.active_layer_opacity_pct < 10 { 10.0 }
                                                    else if app.active_layer_opacity_pct < 15 { 15.0 }
                                                    else if app.active_layer_opacity_pct < 20 { 20.0 }
                                                    else if app.active_layer_opacity_pct < 25 { 25.0 }
                                                    else if app.active_layer_opacity_pct < 30 { 30.0 }
                                                    else if app.active_layer_opacity_pct < 35 { 35.0 }
                                                    else if app.active_layer_opacity_pct < 40 { 40.0 }
                                                    else if app.active_layer_opacity_pct < 45 { 45.0 }
                                                    else if app.active_layer_opacity_pct < 50 { 50.0 }
                                                    else if app.active_layer_opacity_pct < 55 { 55.0 }
                                                    else if app.active_layer_opacity_pct < 60 { 60.0 }
                                                    else if app.active_layer_opacity_pct < 65 { 65.0 }
                                                    else if app.active_layer_opacity_pct < 70 { 70.0 }
                                                    else if app.active_layer_opacity_pct < 75 { 75.0 }
                                                    else if app.active_layer_opacity_pct < 80 { 80.0 }
                                                    else if app.active_layer_opacity_pct < 85 { 85.0 }
                                                    else if app.active_layer_opacity_pct < 90 { 90.0 }
                                                    else if app.active_layer_opacity_pct < 95 { 95.0 }
                                                    else { 100.0 }
                                                )
                                                WheelDown => app.set_layer_opacity_pct(
                                                    app.active_layer_id,
                                                    if app.active_layer_opacity_pct > 95 { 95.0 }
                                                    else if app.active_layer_opacity_pct > 90 { 90.0 }
                                                    else if app.active_layer_opacity_pct > 85 { 85.0 }
                                                    else if app.active_layer_opacity_pct > 80 { 80.0 }
                                                    else if app.active_layer_opacity_pct > 75 { 75.0 }
                                                    else if app.active_layer_opacity_pct > 70 { 70.0 }
                                                    else if app.active_layer_opacity_pct > 65 { 65.0 }
                                                    else if app.active_layer_opacity_pct > 60 { 60.0 }
                                                    else if app.active_layer_opacity_pct > 55 { 55.0 }
                                                    else if app.active_layer_opacity_pct > 50 { 50.0 }
                                                    else if app.active_layer_opacity_pct > 45 { 45.0 }
                                                    else if app.active_layer_opacity_pct > 40 { 40.0 }
                                                    else if app.active_layer_opacity_pct > 35 { 35.0 }
                                                    else if app.active_layer_opacity_pct > 30 { 30.0 }
                                                    else if app.active_layer_opacity_pct > 25 { 25.0 }
                                                    else if app.active_layer_opacity_pct > 20 { 20.0 }
                                                    else if app.active_layer_opacity_pct > 15 { 15.0 }
                                                    else if app.active_layer_opacity_pct > 10 { 10.0 }
                                                    else if app.active_layer_opacity_pct > 5 { 5.0 }
                                                    else { 0.0 }
                                                )
                                                Column(gap: 0, width: 106, height: 26, align: center) {
                                                    Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                                        Spacer
                                                        Text(
                                                            content: tr! {
                                                                "zh-Hans" => "{op}%",
                                                                "zh-Hant" => "{op}%",
                                                                "en" => "{op}%",
                                                                "ja" => "{op}%",
                                                                "ko" => "{op}%";
                                                                op: app.active_layer_opacity_pct
                                                            },
                                                            style: code,
                                                            lines: 1,
                                                        )
                                                    }
                                                    scrub_tick_track(pos: draft.scrub_layer_opacity)
                                                }
                                            }
                                        } => app.preview_layer_opacity_pct(app.active_layer_id, draft.scrub_layer_opacity)
                                    }
                                }
                            }
                            Row(gap: 4, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "保护", "zh-Hant" => "保護", "en" => "Protect", "ja" => "保護", "ko" => "보호" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                if app.active_layer_clipping_mask {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "取消剪贴蒙版",
                                            "zh-Hant" => "取消剪裁遮色片",
                                            "en" => "Release Clipping Mask",
                                            "ja" => "クリッピングを解除",
                                            "ko" => "클리핑 마스크 해제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "解除与下方图层的剪贴绑定，恢复为普通图层并显示全部像素。",
                                            "zh-Hant" => "解除與下方圖層的剪裁綁定，恢復為一般圖層並顯示全部像素。",
                                            "en" => "Unclip from the layer below and display all pixels on this layer normally.",
                                            "ja" => "下のレイヤーへのクリッピングを解除し、通常レイヤーとして全ピクセルを表示します。",
                                            "ko" => "아래 레이어와의 클리핑을 해제해 일반 레이어로 전체 픽셀을 표시합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_clip_on,
                                            icon: "assets/icons/layer_clip.svg",
                                            font_size: 14,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" },
                                        ) => app.set_layer_clipping_mask(app.active_layer_id, false)
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "剪贴蒙版",
                                            "zh-Hant" => "剪裁遮色片",
                                            "en" => "Clipping Mask",
                                            "ja" => "クリッピング",
                                            "ko" => "클리핑 마스크"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "将当前图层绑定到下方图层，仅显示落在下层不透明区域内的内容。",
                                            "zh-Hant" => "將目前圖層綁定到下方圖層，僅顯示落在下層不透明區域內的內容。",
                                            "en" => "Clip this layer to the layer below so only pixels inside its opaque area are visible.",
                                            "ja" => "下のレイヤーの不透明範囲内だけに描画内容が表示されるよう制限します。",
                                            "ko" => "아래 레이어의 불투명 영역 안에만 현재 레이어 내용이 보이도록 제한합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_clip_off,
                                            icon: "assets/icons/layer_clip.svg",
                                            font_size: 14,
                                            height: 26,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" },
                                        ) => app.set_layer_clipping_mask(app.active_layer_id, true)
                                    }
                                }
                                if app.active_layer_alpha_lock {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "取消锁定透明像素",
                                            "zh-Hant" => "取消鎖定透明像素",
                                            "en" => "Unlock Transparent Pixels",
                                            "ja" => "透明ピクセル保護を解除",
                                            "ko" => "투명 픽셀 잠금 해제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "恢复对透明区域的绘制和擦除。",
                                            "zh-Hant" => "恢復在透明區域繪製及擦除的功能。",
                                            "en" => "Allow painting and erasing in transparent areas again.",
                                            "ja" => "透明部分にも描画や消去ができるようにします。",
                                            "ko" => "투명 영역에 다시 그리거나 지울 수 있습니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_alpha_lock_on,
                                            icon: "assets/icons/pixel_grid.svg",
                                            font_size: 14,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "锁定透明像素", "zh-Hant" => "鎖定透明像素", "en" => "Alpha Lock", "ja" => "透明保護", "ko" => "투명 잠금" },
                                        ) => app.set_layer_alpha_lock(app.active_layer_id, false)
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "锁定透明像素",
                                            "zh-Hant" => "鎖定透明像素",
                                            "en" => "Lock Transparent Pixels",
                                            "ja" => "透明ピクセルを保護",
                                            "ko" => "투명 픽셀 잠금"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "保留每个像素的透明度，只修改已有内容的颜色。",
                                            "zh-Hant" => "保留每個像素的透明度，只修改已有內容的顏色。",
                                            "en" => "Preserve pixel opacity while recoloring existing marks.",
                                            "ja" => "各ピクセルの透明度を保ったまま色を変更します。",
                                            "ko" => "각 픽셀의 투명도를 유지하면서 기존 색상만 변경합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_alpha_lock_off,
                                            icon: "assets/icons/pixel_grid.svg",
                                            font_size: 14,
                                            height: 26,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "锁定透明像素", "zh-Hant" => "鎖定透明像素", "en" => "Alpha Lock", "ja" => "透明保護", "ko" => "투명 잠금" },
                                        ) => app.set_layer_alpha_lock(app.active_layer_id, true)
                                    }
                                }
                                if app.active_layer_locked {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "解锁图层",
                                            "zh-Hant" => "解鎖圖層",
                                            "en" => "Unlock Layer",
                                            "ja" => "レイヤーのロックを解除",
                                            "ko" => "레이어 잠금 해제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "解除当前图层的编辑保护，恢复绘制、移动与滤镜修改操作。",
                                            "zh-Hant" => "解除目前圖層的編輯保護，恢復繪製、移動與濾鏡修改操作。",
                                            "en" => "Remove edit protection on this layer to allow drawing, transforms, and filters again.",
                                            "ja" => "編集保護を解除し、描画・移動・フィルター適用を再び行えるようにします。",
                                            "ko" => "현재 레이어의 편집 보호를 풀어 그리기, 이동 및 필터 적용을 다시 허용합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_lock_on,
                                            icon: "assets/icons/lock.svg",
                                            font_size: 14,
                                            height: 26,
                                            variant: sharp_tool_active,
                                            label: tr! { "zh-Hans" => "锁定", "zh-Hant" => "鎖定", "en" => "Lock", "ja" => "ロック", "ko" => "잠금" },
                                        ) => app.set_layer_locked(app.active_layer_id, false)
                                    }
                                } else {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "锁定图层",
                                            "zh-Hant" => "鎖定圖層",
                                            "en" => "Lock Layer",
                                            "ja" => "レイヤーをロック",
                                            "ko" => "레이어 잠금"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "锁定后不可绘制、移动或修改该图层像素，防止误操作破坏画稿。",
                                            "zh-Hant" => "鎖定後不可繪製、移動或修改該圖層像素，防止誤操作破壞畫稿。",
                                            "en" => "Prevent accidental drawing, moving, or pixel edits on this layer.",
                                            "ja" => "描画・移動・ピクセル編集をロックして誤操作による破損を防ぎます。",
                                            "ko" => "그리기, 이동 및 픽셀 수정이 불가능하도록 잠가 실수로 인한 손상을 방지합니다."
                                        },
                                    ) {
                                        IconButton(
                                            id: active_layer_lock_off,
                                            icon: "assets/icons/lock.svg",
                                            font_size: 14,
                                            height: 26,
                                            prominence: plain,
                                            variant: sharp_tool,
                                            label: tr! { "zh-Hans" => "锁定", "zh-Hant" => "鎖定", "en" => "Lock", "ja" => "ロック", "ko" => "잠금" },
                                        ) => app.set_layer_locked(app.active_layer_id, true)
                                    }
                                }
                                Spacer
                            }
                        }
                    }
                }

                Divider

                // One top-aligned scroll layout owns both the rows and their drag preview.
                // Expanding a group must resize the list in the same pass as its children.
                ScrollView(indicators: hidden, clip: true) {
                    Stack(align: top_leading) {
                        Column(gap: 0) {
                            ForEach(items: app.layers, key: id) |layer| {
                                // Keep a single stable outer Stack and hover overlay wrapping
                                // `layer_row_content` so toggling `layer.selected` never unmounts
                                // `NativeView(layer_surface)` or `ContextMenu` mid-drag/right-click.
                                Stack(
                                    variant: layer_tree_row,
                                    height: 44,
                                    opacity: if draft.layer_move_from == layer.stack_index { 0.22 } else { 1.0 },
                                ) {
                                    Canvas(opacity: if layer.selected { 1.0 } else { 0.0 }) {
                                        Shape(kind: rounded, corner: 2, fill: selection.container)
                                    }
                                    Stack(variant: layer_tree_row_hover, height: 44) {
                                        Row(gap: 0, height: 44, align: center) {
                                            if layer.selected {
                                                Canvas(
                                                    width: 2,
                                                    height: 34,
                                                    opacity: if !app.has_multi_layer_selection || layer.id == app.selected_layer_id { 1.0 } else { 0.65 },
                                                ) {
                                                    Shape(kind: rounded, corner: 1, fill: accent)
                                                }
                                            }
                                            Spacer
                                        }
                                        layer_row_content(app: app, layer: layer)
                                    }
                                }
                            }
                        }
                        if draft.layer_move_from >= 0 && draft.layer_move_from < app.layer_count {
                            layer_drag_preview(app: app)
                        }
                    }
                }

                Divider

                // Fixed 30px bottom bare-icon CRUD bar matching r3/pc.png & r3/ipad.png
                Stack(variant: status_strip, height: 30) {
                    Row(gap: 2, padding_x: 4, padding_y: 0, height: 30, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建图层",
                                "zh-Hant" => "新建圖層",
                                "en" => "New Layer",
                                "ja" => "新規レイヤー",
                                "ko" => "새 레이어"
                            },
                            keys: app.keymap.mb_add_layer,
                            detail: tr! {
                                "zh-Hans" => "在当前图层上方插入一个空白透明图层，用于分步绘制线稿或上色。",
                                "zh-Hant" => "在目前圖層上方插入一個空白透明圖層，用於分步繪製線稿或上色。",
                                "en" => "Insert a blank transparent layer above the active layer for clean linework or coloring.",
                                "ja" => "現在のレイヤーの上に透明な新規レイヤーを追加します。",
                                "ko" => "현재 레이어 위에 빈 투명 레이어를 추가해 선화나 채색을 분리합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_add_btn,
                                icon: "assets/icons/layer_new.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" },
                            ) => app.add_layer()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建图层组",
                                "zh-Hant" => "新建圖層群組",
                                "en" => "New Layer Group",
                                "ja" => "新規レイヤーグループ",
                                "ko" => "새 레이어 그룹"
                            },
                            keys: app.keymap.mb_group_layers,
                            detail: tr! {
                                "zh-Hans" => "创建用于整理图层的文件夹分组；选中多个图层时按快捷键可直接编组。",
                                "zh-Hant" => "建立用於整理圖層的資料夾群組；選取多個圖層時按快速鍵可直接編組。",
                                "en" => "Create a folder group to organize layers, or press the shortcut to group selected layers.",
                                "ja" => "レイヤーを整理するフォルダーグループを作成します。",
                                "ko" => "레이어를 정리하는 폴더 그룹을 만듭니다."
                            },
                        ) {
                            IconButton(
                                id: layer_add_group_btn,
                                icon: "assets/icons/folder.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "新建图层组", "zh-Hant" => "新建圖層群組", "en" => "New Group", "ja" => "新規グループ", "ko" => "새 그룹" },
                            ) => app.add_layer_group()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "复制图层",
                                "zh-Hant" => "複製圖層",
                                "en" => "Duplicate Layer",
                                "ja" => "レイヤーを複製",
                                "ko" => "레이어 복제"
                            },
                            keys: app.keymap.mb_dup_layer,
                            detail: tr! {
                                "zh-Hans" => "完整复制当前图层内容与混合设置，新副本会创建在原图层上方。",
                                "zh-Hant" => "完整複製目前圖層內容與混合設定，新副本會建立在原圖層上方。",
                                "en" => "Clone the active layer's pixels and blend settings into a new copy directly above it.",
                                "ja" => "現在のレイヤー内容と合成設定を丸ごと複製し、すぐ上に配置します。",
                                "ko" => "현재 레이어 내용과 블렌드 설정을 그대로 복제해 바로 위에 새 사본을 만듭니다."
                            },
                        ) {
                            IconButton(
                                id: layer_dup_btn,
                                icon: "assets/icons/layer_duplicate.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" },
                            ) => app.duplicate_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "合并图层",
                                "zh-Hant" => "合併圖層",
                                "en" => "Merge Layers",
                                "ja" => "レイヤーを結合",
                                "ko" => "레이어 병합"
                            },
                            keys: app.keymap.mb_merge_down,
                            detail: tr! {
                                "zh-Hans" => "单选时向下合并到下方图层；多选时将所有选中图层合并为一层。",
                                "zh-Hant" => "單選時向下合併到下方圖層；多選時將所有選取圖層合併為一層。",
                                "en" => "Merge down when one layer is selected, or merge all selected layers into one.",
                                "ja" => "単一選択時は下のレイヤーと結合、複数選択時は選択レイヤーを統合します。",
                                "ko" => "단일 선택 시 아래 레이어와 병합하고, 다중 선택 시 선택한 레이어를 하나로 병합합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_merge_btn,
                                icon: "assets/icons/layer_merge_down.svg",
                                font_size: 14,
                                height: 24,
                                enabled: app.can_merge_selected_layers,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "合并图层", "zh-Hant" => "合併圖層", "en" => "Merge Layers", "ja" => "結合", "ko" => "병합" },
                            ) => app.merge_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "前景色填充图层",
                                "zh-Hant" => "前景色填滿圖層",
                                "en" => "Fill Layer with Foreground",
                                "ja" => "描画色でレイヤーを塗りつぶし",
                                "ko" => "전경색으로 레이어 채우기"
                            },
                            detail: tr! {
                                "zh-Hans" => "用当前前景色填满选区或所选图层，便于快速铺设背景与底色。",
                                "zh-Hant" => "以目前前景色填滿選取範圍或所選圖層，便於快速鋪設背景與底色。",
                                "en" => "Fill the active selection or selected layers with the foreground color for fast flat base fills.",
                                "ja" => "選択範囲または選択レイヤーを現在の描画色で一括塗りつぶしします。",
                                "ko" => "선택 영역 또는 선택한 레이어를 현재 전경색으로 채워 배경과 밑색을 빠르게 깝니다."
                            },
                        ) {
                            IconButton(
                                id: layer_fill_btn,
                                icon: "assets/icons/tool_bucket.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗る", "ko" => "채우기" },
                            ) => app.fill_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "清空图层内容",
                                "zh-Hant" => "清空圖層內容",
                                "en" => "Clear Layer Pixels",
                                "ja" => "レイヤー内容を消去",
                                "ko" => "레이어 내용 지우기"
                            },
                            detail: tr! {
                                "zh-Hans" => "清除所选图层或选区内的全部像素，同时保留图层与混合设置。",
                                "zh-Hant" => "清除所選圖層或選取範圍內的全部像素，同時保留圖層與混合設定。",
                                "en" => "Erase all pixels in the selection or selected layers while keeping layer settings intact.",
                                "ja" => "レイヤーや合成設定は残したまま、選択範囲または選択レイヤー内のピクセルを消去します。",
                                "ko" => "레이어와 설정은 유지한 채 선택 영역 또는 선택한 레이어의 픽셀을 지웁니다."
                            },
                        ) {
                            IconButton(
                                id: layer_clear_btn,
                                icon: "assets/icons/layer_clear.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "清空", "zh-Hant" => "清空", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                            ) => app.clear_selected_layers()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "栅格化文本图层",
                                "zh-Hant" => "柵格化文字圖層",
                                "en" => "Rasterize Text Layer",
                                "ja" => "テキストレイヤーをラスタライズ",
                                "ko" => "텍스트 레이어 래스터화"
                            },
                            detail: tr! {
                                "zh-Hans" => "将可编辑文本图层转为普通像素图层，以便使用笔刷、液化或滤镜。",
                                "zh-Hant" => "將可編輯文字圖層轉為一般像素圖層，以便使用筆刷、液化或濾鏡。",
                                "en" => "Convert an editable text layer into normal pixels so you can paint, liquify, or apply filters.",
                                "ja" => "テキスト層を通常の画像レイヤーへ変換し、ブラシ描画やフィルター適用を可能にします。",
                                "ko" => "편집 가능한 텍스트 레이어를 일반 픽셀 레이어로 변환해 브러시·유동화·필터를 적용합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_rast_btn,
                                icon: "assets/icons/layer_rasterize.svg",
                                font_size: 14,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "栅格化", "zh-Hant" => "柵格化", "en" => "Rasterize", "ja" => "ラスタライズ", "ko" => "래스터화" },
                            ) => app.rasterize_text_layer(app.selected_layer_id)
                        }
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "删除图层",
                                "zh-Hant" => "刪除圖層",
                                "en" => "Delete Layer",
                                "ja" => "レイヤーを削除",
                                "ko" => "레이어 삭제"
                            },
                            keys: app.keymap.mb_del_layer,
                            detail: tr! {
                                "zh-Hans" => "移除当前选中的一个或多个图层；若误删可立即通过撤销操作恢复原状。",
                                "zh-Hant" => "移除目前選中的一個或多個圖層；若誤刪可立即透過還原操作恢復原狀。",
                                "en" => "Remove the selected layer(s) from the stack; accidental deletions can be undone immediately.",
                                "ja" => "選択中のレイヤーを削除します。誤って消しても取り消し操作ですぐ復元できます。",
                                "ko" => "선택한 레이어를 제거합니다. 실수로 지워도 실행 취소로 즉시 복구할 수 있습니다."
                            },
                        ) {
                            IconButton(
                                id: layer_del_btn,
                                icon: "assets/icons/trash.svg",
                                font_size: 14,
                                height: 24,
                                enabled: app.can_delete_selected_layers,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "レイヤー削除", "ko" => "레이어 삭제" },
                            ) => app.delete_selected_layers()
                        }
                    }
                }
            }
        }
    }
}

/// Alias used by phone BottomSheet (`layers_panel`).
#[component]
pub fn layers_panel(app: misarin::Client) -> impl View {
    ui! {
        layers_panel_docked(app: app)
    }
}

/// The eye has its own space. Everything from the thumbnail through the trailing
/// edge belongs to a single gesture surface, independent of the text's intrinsic width.
#[component]
pub fn layer_row_content(
    app: misarin::Client,
    layer: LayerSummary,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        // Single stable Stack + unified ContextMenu so toggling multi-selection NEVER
        // unmounts `NativeView(layer_surface)` or cancels an open gesture/context menu.
        Stack(height: 44) {
            layer_row_interactive(app: app, layer: layer)
            ContextMenu {
                MenuItem(id: cm_sel_add, label: tr! { "zh-Hans" => "选择", "zh-Hant" => "選擇", "en" => "Select", "ja" => "選択", "ko" => "선택" }, enabled: !layer.selected) => app.select_layer_add(layer.id)
                MenuItem(id: cm_sel_first, label: tr! { "zh-Hans" => "选择为第一个", "zh-Hant" => "選擇為第一個", "en" => "Select as First", "ja" => "先頭として選択", "ko" => "첫 번째로 선택" }) => app.select_layer_as_first(layer.id)
                MenuItem(id: cm_sel_last, label: tr! { "zh-Hans" => "选择为最后一个", "zh-Hant" => "選擇為最後一個", "en" => "Select as Last", "ja" => "末尾として選択", "ko" => "마지막으로 선택" }, enabled: app.layer_count > 1) => app.select_layer_as_last(layer.id)
                MenuItem(id: cm_desel_one, label: tr! { "zh-Hans" => "取消选择", "zh-Hant" => "取消選擇", "en" => "Deselect", "ja" => "選択を解除", "ko" => "선택 해제" }, enabled: layer.selected && app.has_multi_layer_selection) => app.deselect_layer(layer.id)
                MenuItem(id: cm_sel_all, label: tr! { "zh-Hans" => "全选图层", "zh-Hant" => "全選圖層", "en" => "Select All Layers", "ja" => "すべてのレイヤーを選択", "ko" => "모든 레이어 선택" }, enabled: app.selected_layer_count < app.layer_count) => app.select_all_layers()
                MenuItem(id: cm_desel_all, label: tr! { "zh-Hans" => "取消多选", "zh-Hant" => "取消多選", "en" => "Clear Multi-Selection", "ja" => "複数選択を解除", "ko" => "다중 선택 해제" }, enabled: app.has_multi_layer_selection) => app.deselect_multi_layers()
                Divider
                MenuItem(id: cm_new_grp, label: tr! { "zh-Hans" => "新建图层组", "zh-Hant" => "新建圖層群組", "en" => "New Layer Group", "ja" => "新規レイヤーグループ", "ko" => "새 레이어 그룹" }) => app.add_layer_group()
                MenuItem(id: cm_group, label: tr! { "zh-Hans" => "图层编组", "zh-Hant" => "圖層編組", "en" => "Group Layers", "ja" => "レイヤーをグループ化", "ko" => "레이어 그룹화" }) => app.context_group_layers(layer.id)
                MenuItem(id: cm_ungroup, label: tr! { "zh-Hans" => "取消编组", "zh-Hant" => "取消編組", "en" => "Ungroup", "ja" => "グループを解除", "ko" => "그룹 해제" }, enabled: layer.is_group || layer.depth > 0 || app.can_ungroup_active_layer) => app.context_ungroup_layer(layer.id)
                MenuItem(id: cm_move_out_grp, label: tr! { "zh-Hans" => "移出分组", "zh-Hant" => "移出群組", "en" => "Move Out of Group", "ja" => "グループから出す", "ko" => "그룹에서 꺼내기" }, enabled: layer.depth > 0) => app.move_layer_out_of_group(layer.id)
                Divider
                MenuItem(id: cm_dup, label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" }) => app.context_duplicate_layer(layer.id)
                MenuItem(id: cm_merge, label: tr! { "zh-Hans" => "合并图层", "zh-Hant" => "合併圖層", "en" => "Merge", "ja" => "結合", "ko" => "병합" }, enabled: app.can_merge_selected_layers || layer.is_group || app.layer_count > 1) => app.context_merge_layer(layer.id)
                MenuItem(id: cm_edit_txt, label: tr! { "zh-Hans" => "编辑文本", "zh-Hant" => "編輯文字", "en" => "Edit Text", "ja" => "テキスト編集", "ko" => "텍스트 편집" }, enabled: layer.is_text) => app.edit_text_layer(layer.id)
                MenuItem(id: cm_rast, label: tr! { "zh-Hans" => "栅格化文本", "zh-Hant" => "柵格化文字", "en" => "Rasterize Text", "ja" => "ラスタライズ", "ko" => "래스터화" }, enabled: layer.is_text) => app.rasterize_text_layer(layer.id)
                MenuItem(id: cm_scene3d_persp, label: tr! { "zh-Hans" => "从 3D 生成透视尺", "zh-Hant" => "從 3D 產生透視尺", "en" => "Perspective Ruler from 3D", "ja" => "3Dからパース定規を作成", "ko" => "3D에서 투시 자 생성" }, enabled: layer.is_3d && !layer.scene3d_missing_asset) => app.scene3d_sync_perspective_guide()
                MenuItem(id: cm_scene3d_rast, label: tr! { "zh-Hans" => "栅格化 3D 图层", "zh-Hant" => "柵格化 3D 圖層", "en" => "Rasterize 3D Layer", "ja" => "3Dレイヤーをラスタライズ", "ko" => "3D 레이어 래스터화" }, enabled: layer.is_3d) => app.scene3d_rasterize_layer(layer.id)
                Divider
                MenuItem(id: cm_vis, label: tr! { "zh-Hans" => "显示图层", "zh-Hant" => "顯示圖層", "en" => "Visible", "ja" => "表示", "ko" => "표시" }, checked: layer.visible) => app.context_set_layer_visibility(layer.id, !layer.visible)
                MenuItem(id: cm_lock, label: tr! { "zh-Hans" => "锁定图层", "zh-Hant" => "鎖定圖層", "en" => "Lock Layer", "ja" => "レイヤーをロック", "ko" => "레이어 잠금" }, checked: layer.locked) => app.context_set_layer_locked(layer.id, !layer.locked)
                MenuItem(id: cm_alpha_lock, label: tr! { "zh-Hans" => "锁定透明像素", "zh-Hant" => "鎖定透明像素", "en" => "Alpha Lock", "ja" => "透明ピクセルをロック", "ko" => "투명 픽셀 잠금" }, checked: layer.alpha_lock, enabled: !layer.is_group) => app.context_set_layer_alpha_lock(layer.id, !layer.alpha_lock)
                MenuItem(id: cm_clip, label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clipping Mask", "ja" => "クリッピング", "ko" => "클리핑 마스크" }, checked: layer.clipping_mask) => app.context_set_layer_clipping_mask(layer.id, !layer.clipping_mask)
                Divider
                MenuItem(id: cm_fill, label: tr! { "zh-Hans" => "填充前景色", "zh-Hant" => "填滿前景色", "en" => "Fill Primary", "ja" => "描画色で塗る", "ko" => "전경색 채우기" }, enabled: !layer.is_group) => app.context_fill_layer(layer.id)
                MenuItem(id: cm_clear, label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "消去", "ko" => "지우기" }, enabled: !layer.is_group) => app.context_clear_layer(layer.id)
                Divider
                MenuItem(id: cm_del, label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "削除", "ko" => "삭제" }, enabled: app.can_delete_selected_layers || !layer.selected, role: destructive) => app.context_delete_layer(layer.id)
            }
        }
    }
}

#[component]
pub fn layer_row_interactive(
    app: misarin::Client,
    layer: LayerSummary,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Row(gap: 0, height: 44, align: center) {
            Stack(width: 32, height: 44) {
                if layer.visible {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "隐藏图层",
                            "zh-Hant" => "隱藏圖層",
                            "en" => "Hide Layer",
                            "ja" => "レイヤーを非表示",
                            "ko" => "레이어 숨기기"
                        },
                        detail: tr! {
                            "zh-Hans" => "暂时隐藏该图层的画面显示，不删除内容且随时可再次点亮。",
                            "zh-Hant" => "暫時隱藏該圖層的畫面顯示，不刪除內容且隨時可再次點亮。",
                            "en" => "Temporarily hide this layer on the canvas without deleting any pixels.",
                            "ja" => "内容を削除せず、キャンバス上の表示だけを一時的にオフにします。",
                            "ko" => "내용을 삭제하지 않고 캔버스에서 이 레이어 표시만 잠시 끕니다."
                        },
                    ) {
                        IconButton(
                            id: layer_vis_on,
                            icon: "assets/icons/eye.svg",
                            font_size: 14,
                            height: 24,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Visible", "ja" => "表示", "ko" => "표시" },
                        ) => app.set_layer_visibility(layer.id, false)
                    }
                } else {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "显示图层",
                            "zh-Hant" => "顯示圖層",
                            "en" => "Show Layer",
                            "ja" => "レイヤーを表示",
                            "ko" => "레이어 표시"
                        },
                        detail: tr! {
                            "zh-Hans" => "重新显示已隐藏的图层，使其像素内容参与画布合成与导出。",
                            "zh-Hant" => "重新顯示已隱藏的圖層，使其像素內容參與畫布合成與匯出。",
                            "en" => "Make this hidden layer visible again in canvas compositing and exports.",
                            "ja" => "非表示のレイヤーを再表示し、キャンバス合成と書き出しに含めます。",
                            "ko" => "숨겨진 레이어를 다시 표시하여 캔버스 합성과 내보내기에 포함합니다."
                        },
                    ) {
                        IconButton(
                            id: layer_vis_off,
                            icon: "assets/icons/eye_off.svg",
                            font_size: 14,
                            height: 24,
                            prominence: plain,
                            variant: layer_vis_off,
                            label: tr! { "zh-Hans" => "已隐藏", "zh-Hant" => "已隱藏", "en" => "Hidden", "ja" => "非表示", "ko" => "숨김" },
                        ) => app.set_layer_visibility(layer.id, true)
                    }
                }
            }
            if layer.depth >= 1 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 2 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 3 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 4 {
                Stack(width: 12, height: 44) {}
            }
            if layer.is_group {
                Stack(width: 20, height: 44) {
                    if layer.expanded {
                        IconButton(
                            id: layer_grp_collapse,
                            icon: "chevron.down",
                            font_size: 10,
                            height: 22,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "折叠组", "zh-Hant" => "收合群組", "en" => "Collapse Group", "ja" => "グループを折りたたむ", "ko" => "그룹 접기" },
                        ) => app.toggle_layer_group_expanded(layer.id)
                    } else {
                        IconButton(
                            id: layer_grp_expand,
                            icon: "chevron.right",
                            font_size: 10,
                            height: 22,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "展开组", "zh-Hant" => "展開群組", "en" => "Expand Group", "ja" => "グループを展開", "ko" => "그룹 펼치기" },
                        ) => app.toggle_layer_group_expanded(layer.id)
                    }
                }
            }
            Stack(height: 44) {
                layer_row_face(layer: layer)
                NativeView(
                    id: layer_surface,
                    label: layer.name,
                    swiftui: "../native/layer_surface.swiftui.swift",
                    winui3: "../native/layer_surface.winui3.cpp",
                    compose: "../native/layer_surface.compose.kt",
                    gtk: "../native/layer_surface.gtk.rs",
                    gpui: "../native/layer_surface.gpui.rs",
                    qt: "../native/layer_surface.qt.cpp",
                    web: "../native/layer_surface.web.js",
                ) {
                    NativeValue(name: row_index, value: layer.stack_index)
                    NativeValue(name: row_count, value: app.layer_count)
                    NativeValue(name: row_height, value: 44.0)
                    NativeValue(name: selected, value: layer.selected)
                    NativeValue(name: multi_selected, value: app.has_multi_layer_selection)
                    NativeDraft(name: move_from, value: draft.layer_move_from)
                    NativeDraft(name: move_position, value: draft.layer_move_position)
                    NativeDraft(name: move_to, value: draft.layer_move_to)
                    NativeDraft(name: rename_open, value: draft.layer_rename_open)
                    NativeText(name: hint, content: tr! {
                        "zh-Hans" => "单击选择，Cmd/Ctrl 多选，Shift 连选，双击重命名，拖动调整顺序。",
                        "zh-Hant" => "按一下選取，Cmd/Ctrl 多選，Shift 連選，按兩下重新命名，拖曳調整順序。",
                        "en" => "Click to select, Cmd/Ctrl to toggle, Shift for range, double-click to rename, drag to reorder.",
                        "ja" => "クリックで選択、Cmd/Ctrlで複数選択、Shiftで範囲選択、ダブルクリックで名前変更、ドラッグで並べ替え。",
                        "ko" => "클릭 선택, Cmd/Ctrl 다중 선택, Shift 범위 선택, 더블클릭 이름 변경, 드래그 순서 변경."
                    })
                    NativeText(name: cancel_text, content: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" })
                    NativeText(name: save_text, content: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" })
                    NativeAction(id: select_row, label: layer.name) => app.select_layer(layer.id)
                    NativeAction(id: toggle_select_row, label: tr! { "zh-Hans" => "切换多选图层", "zh-Hant" => "切換多選圖層", "en" => "Toggle Layer Selection", "ja" => "レイヤー複数選択を切替", "ko" => "레이어 다중 선택 전환" }) => app.select_layer_toggle(layer.id)
                    NativeAction(id: range_select_row, label: tr! { "zh-Hans" => "连续范围选择图层", "zh-Hant" => "連續範圍選取圖層", "en" => "Select Layer Range", "ja" => "レイヤー範囲選択", "ko" => "레이어 범위 선택" }) => app.select_layer_range(layer.id)
                    NativeAction(id: context_select_row, label: tr! { "zh-Hans" => "准备图层右键菜单", "zh-Hant" => "準備圖層右鍵選單", "en" => "Focus Layer for Context Menu", "ja" => "メニュー対象レイヤーを選択", "ko" => "메뉴 대상 레이어 선택" }) => app.select_layer_for_context(layer.id)
                    NativeAction(id: reorder, label: tr! { "zh-Hans" => "调整图层顺序", "zh-Hant" => "調整圖層順序", "en" => "Reorder Layer", "ja" => "レイヤーを並べ替え", "ko" => "레이어 순서 변경" }) => app.reorder_layer(layer.stack_index, draft.layer_move_to)
                    NativeInput(
                        id: layer_name,
                        label: tr! { "zh-Hans" => "重命名图层", "zh-Hant" => "重新命名圖層", "en" => "Rename Layer", "ja" => "レイヤー名を変更", "ko" => "레이어 이름 변경" },
                        current: layer.name,
                    ) => app.rename_layer(layer.id, layer.name)
                }
            }
        }
    }
}

#[component]
pub fn layer_row_face(layer: LayerSummary) -> impl View {
    ui! {
        Row(gap: 6, padding_x: 4, height: 44, align: center) {
            if layer.is_group {
                Stack(width: 26, height: 26) {
                    Label(
                        title: layer.name,
                        icon: "assets/icons/folder.svg",
                        style: body,
                        display: icon,
                    )
                }
            } else {
                Stack(width: 34, height: 26) {
                    pixel_image_view(source: layer.thumbnail_url, checker: true, checker_cell: 4)
                }
            }
            layer_row_body(layer: layer)
        }
    }
}

/// Keep every pointer target fixed. Only paint the neighbors that give way,
/// with an empty slot at the destination and the picked row above them.
#[component]
pub fn layer_drag_preview(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(align: top_leading) {
            if draft.layer_move_to >= 0 && draft.layer_move_to < app.layer_count {
                Column(gap: 0) {
                    ForEach(items: app.layers, key: id) |layer| {
                        if layer.stack_index < draft.layer_move_from && layer.stack_index < draft.layer_move_to {
                            Stack(width: 1, height: 44) {}
                        }
                        if layer.stack_index == draft.layer_move_to && draft.layer_move_to < draft.layer_move_from {
                            layer_drop_slot()
                        }
                        if (layer.stack_index > draft.layer_move_from && layer.stack_index <= draft.layer_move_to)
                            || (layer.stack_index < draft.layer_move_from && layer.stack_index >= draft.layer_move_to) {
                            Stack(variant: layer_tree_row, height: 44) {
                                layer_drag_row(layer: layer)
                            }
                        }
                        if layer.stack_index == draft.layer_move_to && draft.layer_move_to > draft.layer_move_from {
                            layer_drop_slot()
                        }
                    }
                }
            }
            Column(gap: 0, padding_x: 4) {
                Stack(width: 1, height: draft.layer_move_position) {}
                Stack(variant: layer_drag_card, height: 44) {
                    ForEach(items: app.layers, key: id) |layer| {
                        if layer.stack_index == draft.layer_move_from {
                            layer_drag_row(layer: layer)
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn layer_drop_slot() -> impl View {
    ui! {
        Stack(variant: dock_panel, height: 44) {
            Column(gap: 0, padding_x: 4) {
                Canvas(height: 44) {
                    Shape(kind: rounded, corner: 8, fill: accent, opacity: 0.12)
                    Shape(kind: rounded, corner: 8, stroke: accent, stroke_width: 1, opacity: 0.55)
                }
            }
        }
    }
}

/// A read-only copy of the row, without a second gesture surface or menu.
#[component]
pub fn layer_drag_row(layer: LayerSummary) -> impl View {
    ui! {
        Row(gap: 0, height: 44, align: center) {
            Stack(width: 32, height: 44) {
                if layer.visible {
                    Label(title: layer.name, icon: "assets/icons/eye.svg", font_size: 14, color: icon.secondary, display: icon)
                } else {
                    Label(title: layer.name, icon: "assets/icons/eye_off.svg", font_size: 14, color: icon.secondary, display: icon)
                }
            }
            if layer.depth >= 1 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 2 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 3 {
                Stack(width: 12, height: 44) {}
            }
            if layer.depth >= 4 {
                Stack(width: 12, height: 44) {}
            }
            if layer.is_group {
                Stack(width: 20, height: 44) {
                    if layer.expanded {
                        Label(title: layer.name, icon: "chevron.down", font_size: 10, color: icon.secondary, display: icon)
                    } else {
                        Label(title: layer.name, icon: "chevron.right", font_size: 10, color: icon.secondary, display: icon)
                    }
                }
            }
            layer_row_face(layer: layer)
        }
    }
}

/// Non-interactive metadata underneath the row gesture surface.
#[component]
pub fn layer_row_body(layer: LayerSummary) -> impl View {
    ui! {
        Row(gap: 0, align: center) {
            Column(gap: 1) {
                if layer.selected {
                    Stack(variant: layer_tree_row_selected_fg) {
                        Text(
                            content: layer.name,
                            style: body,
                            lines: 1,
                        )
                    }
                } else {
                    Text(
                        content: layer.name,
                        style: body,
                        lines: 1,
                    )
                }
                Row(gap: 4, align: center) {
                    if layer.selected {
                        Stack(variant: layer_tree_row_selected_fg) {
                            Text(
                                content: tr! { "zh-Hans" => "{mode}", "zh-Hant" => "{mode}", "en" => "{mode}", "ja" => "{mode}", "ko" => "{mode}"; mode: layer.blend_mode },
                                style: caption2,
                                lines: 1,
                            )
                        }
                    } else {
                        Text(
                            content: tr! { "zh-Hans" => "{mode}", "zh-Hant" => "{mode}", "en" => "{mode}", "ja" => "{mode}", "ko" => "{mode}"; mode: layer.blend_mode },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                    if layer.clipping_mask {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "剪贴", "zh-Hant" => "剪裁", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.alpha_lock {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "锁透", "zh-Hant" => "鎖透", "en" => "Alpha", "ja" => "透明保護", "ko" => "투명 잠금" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.locked {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "锁", "zh-Hant" => "鎖", "en" => "Lock", "ja" => "鍵", "ko" => "잠금" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.is_text {
                        Stack(variant: sharp_tag) {
                            Row(padding_x: 4, padding_y: 1, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "T", "zh-Hant" => "T", "en" => "T", "ja" => "T", "ko" => "T" },
                                    style: caption2,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            }
                        }
                    }
                    if layer.is_3d {
                        if layer.scene3d_missing_asset {
                            Stack(variant: sharp_tag_warning) {
                                Row(padding_x: 4, padding_y: 1, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "3D!", "zh-Hant" => "3D!", "en" => "3D!", "ja" => "3D!", "ko" => "3D!" },
                                        style: caption2,
                                        bold: true,
                                        lines: 1,
                                    )
                                }
                            }
                        } else {
                            Stack(variant: sharp_tag) {
                                Row(padding_x: 4, padding_y: 1, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "3D", "zh-Hant" => "3D", "en" => "3D", "ja" => "3D", "ko" => "3D" },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                        }
                    }
                }
            }

            Spacer
        }
    }
}
