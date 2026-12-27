//! Floating Reference Image utility window (`Window(id: reference_window)`).
//!
//! Layout follows `let-layout-explain`: compact 30px borderless custom header bar with
//! `WindowDragArea`, flat icon actions, always-on-top pin toggle & close button;
//! multi-card switcher strip appears only when `reference_card_count > 1`;
//! full-bleed `NativeView(id: reference_viewer)` fills the entire canvas below, and a minimal
//! two-button empty state shows when no reference image is loaded.

use crate::AppWindows;
use crate::state::ReferenceWindowDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool};

#[component]
pub fn reference_window_body(
    app: misarin::Client,
    windows: AppWindows,
    #[session] ref_draft: ReferenceWindowDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            if let Some(src) = ref_draft.ref_image_file {
                Watch(value: ref_draft.ref_pick_trigger) => app.import_reference_image(src.url)
            }

            Column(gap: 0) {
                // Compact 30px borderless header bar: drag handle + flat tools + pin + close
                Stack(variant: floating_card_header, height: 30) {
                    Row(gap: 2, padding_x: 4, padding_y: 0, height: 30, align: center) {
                        WindowDragArea {
                            Row(gap: 5, padding_x: 4, height: 30, align: center) {
                                Label(
                                    title: tr! {
                                        "zh-Hans" => "拖拽移动窗口",
                                        "zh-Hant" => "拖曳移動視窗",
                                        "en" => "Drag Window",
                                        "ja" => "ウィンドウを移動",
                                        "ko" => "창 이동"
                                    },
                                    icon: "assets/icons/grip.svg",
                                    font_size: 12,
                                    color: icon.secondary,
                                    display: icon,
                                )
                                Text(
                                    content: tr! {
                                        "zh-Hans" => "参考图像",
                                        "zh-Hant" => "參考圖像",
                                        "en" => "Reference",
                                        "ja" => "参照画像",
                                        "ko" => "레퍼런스"
                                    },
                                    style: caption,
                                    bold: true,
                                    lines: 1,
                                )
                                Spacer
                            }
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "创建实时画布参考",
                                "zh-Hant" => "建立即時畫布參考",
                                "en" => "Live Canvas Reference",
                                "ja" => "キャンバス参照を作成",
                                "ko" => "실시간 캔버스 레퍼런스"
                            },
                        ) {
                            IconButton(
                                id: ref_win_snap,
                                icon: "assets/icons/camera.svg",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "创建实时画布参考",
                                    "zh-Hant" => "建立即時畫布參考",
                                    "en" => "Live Canvas Reference",
                                    "ja" => "キャンバス参照を作成",
                                    "ko" => "실시간 캔버스 레퍼런스"
                                },
                            ) => app.add_reference_from_canvas()
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导入参考图像…",
                                "zh-Hant" => "匯入參考圖像…",
                                "en" => "Import Reference Image…",
                                "ja" => "参照画像を読み込み…",
                                "ko" => "레퍼런스 이미지 가져오기…"
                            },
                        ) {
                            IconButton(
                                id: ref_win_import,
                                icon: "assets/icons/folder.svg",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                pick: ref_draft.ref_image_file,
                                files: "picture",
                                label: tr! {
                                    "zh-Hans" => "导入参考图像…",
                                    "zh-Hant" => "匯入參考圖像…",
                                    "en" => "Import Reference Image…",
                                    "ja" => "参照画像を読み込み…",
                                    "ko" => "레퍼런스 이미지 가져오기…"
                                },
                            ) => ref_draft.ref_pick_trigger.add(1)
                        }

                        if ref_draft.eyedropper_active || app.canvas_controls.active_tool == CanvasTool::Eyedropper {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "退出吸管取色",
                                    "zh-Hant" => "退出吸管取色",
                                    "en" => "Exit Eyedropper",
                                    "ja" => "スポイト終了",
                                    "ko" => "스포이드 종료"
                                },
                            ) {
                                IconButton(
                                    id: ref_win_eyedrop_on,
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 11,
                                    height: 24,
                                    variant: sharp_tool_active,
                                    enabled: app.active_reference_id != "",
                                    label: tr! {
                                        "zh-Hans" => "退出吸管取色",
                                        "zh-Hant" => "退出吸管取色",
                                        "en" => "Exit Eyedropper",
                                        "ja" => "スポイト終了",
                                        "ko" => "스포이드 종료"
                                    },
                                ) => ref_draft.eyedropper_active.toggle()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "吸管取色（按住 Alt 临时取色）",
                                    "zh-Hant" => "吸管取色（按住 Alt 暫時取色）",
                                    "en" => "Eyedropper (Hold Alt to sample)",
                                    "ja" => "スポイト（Alt キーで一時取色）",
                                    "ko" => "스포이드 (Alt 키로 임시 추출)"
                                },
                            ) {
                                IconButton(
                                    id: ref_win_eyedrop_off,
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 11,
                                    height: 24,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    enabled: app.active_reference_id != "",
                                    label: tr! {
                                        "zh-Hans" => "吸管取色（按住 Alt 临时取色）",
                                        "zh-Hant" => "吸管取色（按住 Alt 暫時取色）",
                                        "en" => "Eyedropper (Hold Alt to sample)",
                                        "ja" => "スポイト（Alt キーで一時取色）",
                                        "ko" => "스포이드 (Alt 키로 임시 추출)"
                                    },
                                ) => ref_draft.eyedropper_active.toggle()
                            }
                        }

                        Stack(variant: pref_rule_line, width: 1, height: 14) {}

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "缩小",
                                "zh-Hant" => "縮小",
                                "en" => "Zoom Out",
                                "ja" => "縮小",
                                "ko" => "축소"
                            },
                        ) {
                            IconButton(
                                id: ref_win_zoom_out,
                                icon: "minus",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.active_reference_id != "",
                                label: tr! {
                                    "zh-Hans" => "缩小",
                                    "zh-Hant" => "縮小",
                                    "en" => "Zoom Out",
                                    "ja" => "縮小",
                                    "ko" => "축소"
                                },
                            ) => app.zoom_reference_card(app.active_reference_id, 0.9)
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "放大",
                                "zh-Hant" => "放大",
                                "en" => "Zoom In",
                                "ja" => "拡大",
                                "ko" => "확대"
                            },
                        ) {
                            IconButton(
                                id: ref_win_zoom_in,
                                icon: "plus",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.active_reference_id != "",
                                label: tr! {
                                    "zh-Hans" => "放大",
                                    "zh-Hant" => "放大",
                                    "en" => "Zoom In",
                                    "ja" => "拡大",
                                    "ko" => "확대"
                                },
                            ) => app.zoom_reference_card(app.active_reference_id, 1.1)
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "复位视图",
                                "zh-Hant" => "重設檢視",
                                "en" => "Reset View",
                                "ja" => "表示リセット",
                                "ko" => "보기 초기화"
                            },
                        ) {
                            IconButton(
                                id: ref_win_reset,
                                icon: "assets/icons/reset_view.svg",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.active_reference_id != "",
                                label: tr! {
                                    "zh-Hans" => "复位视图",
                                    "zh-Hant" => "重設檢視",
                                    "en" => "Reset View",
                                    "ja" => "表示リセット",
                                    "ko" => "보기 초기화"
                                },
                            ) => app.reset_reference_card_view(app.active_reference_id)
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "删除当前参考图",
                                "zh-Hant" => "刪除目前參考圖",
                                "en" => "Delete Reference",
                                "ja" => "参照画像を削除",
                                "ko" => "현재 레퍼런스 삭제"
                            },
                        ) {
                            IconButton(
                                id: ref_win_delete,
                                icon: "assets/icons/trash.svg",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.active_reference_id != "",
                                label: tr! {
                                    "zh-Hans" => "删除当前参考图",
                                    "zh-Hant" => "刪除目前參考圖",
                                    "en" => "Delete Reference",
                                    "ja" => "参照画像を削除",
                                    "ko" => "현재 레퍼런스 삭제"
                                },
                            ) => app.close_reference_card(app.active_reference_id)
                        }

                        Stack(variant: pref_rule_line, width: 1, height: 14) {}

                        if ref_draft.pinned {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "取消全局置顶",
                                    "zh-Hant" => "取消全域置頂",
                                    "en" => "Unpin from All Apps",
                                    "ja" => "最前面表示を解除",
                                    "ko" => "항상 위 고정 해제"
                                },
                            ) {
                                IconButton(
                                    id: ref_win_pin_on,
                                    icon: "assets/icons/pin.svg",
                                    font_size: 11,
                                    height: 24,
                                    variant: sharp_tool_active,
                                    label: tr! {
                                        "zh-Hans" => "取消全局置顶",
                                        "zh-Hant" => "取消全域置頂",
                                        "en" => "Unpin from All Apps",
                                        "ja" => "最前面表示を解除",
                                        "ko" => "항상 위 고정 해제"
                                    },
                                ) => ref_draft.pinned.toggle()
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "全局置顶",
                                    "zh-Hant" => "全域置頂",
                                    "en" => "Pin Above All Apps",
                                    "ja" => "常に最前面に表示",
                                    "ko" => "항상 위에 고정"
                                },
                            ) {
                                IconButton(
                                    id: ref_win_pin_off,
                                    icon: "assets/icons/pin.svg",
                                    font_size: 11,
                                    height: 24,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! {
                                        "zh-Hans" => "全局置顶",
                                        "zh-Hant" => "全域置頂",
                                        "en" => "Pin Above All Apps",
                                        "ja" => "常に最前面に表示",
                                        "ko" => "항상 위에 고정"
                                    },
                                ) => ref_draft.pinned.toggle()
                            }
                        }

                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "关闭",
                                "zh-Hant" => "關閉",
                                "en" => "Close",
                                "ja" => "閉じる",
                                "ko" => "닫기"
                            },
                        ) {
                            IconButton(
                                id: ref_win_close,
                                icon: "xmark",
                                font_size: 11,
                                height: 24,
                                prominence: plain,
                                variant: floating_card_close,
                                label: tr! {
                                    "zh-Hans" => "关闭",
                                    "zh-Hant" => "關閉",
                                    "en" => "Close",
                                    "ja" => "閉じる",
                                    "ko" => "닫기"
                                },
                            ) => windows.reference_window.close()
                        }
                    }
                }
                Divider
                // Dedicated reference card switcher strip: shown ONLY when 2+ cards exist
                if app.reference_card_count > 1 {
                    Stack(variant: dock_panel, height: 28) {
                        ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                            Row(gap: 2, padding_x: 6, padding_y: 2, height: 28, align: center) {
                                ForEach(items: app.reference_cards, key: id) |card| {
                                    if card.id == app.active_reference_id {
                                        Stack(variant: doc_tab_active, height: 24) {
                                            Row(gap: 2, padding_x: 6, align: center) {
                                                Button(
                                                    id: ref_tab_sel_active,
                                                    label: card.title,
                                                    height: 24,
                                                    variant: bare_tab_active,
                                                ) {
                                                    Text(
                                                        content: card.title,
                                                        font_size: 11,
                                                        lines: 1,
                                                    )
                                                } => app.select_reference_card(card.id)
                                                IconButton(
                                                    id: ref_tab_close_active,
                                                    icon: "xmark",
                                                    font_size: 9,
                                                    prominence: plain,
                                                    variant: sharp_tool,
                                                    label: tr! {
                                                        "zh-Hans" => "关闭",
                                                        "zh-Hant" => "關閉",
                                                        "en" => "Close",
                                                        "ja" => "閉じる",
                                                        "ko" => "닫기"
                                                    },
                                                ) => app.close_reference_card(card.id)
                                            }
                                        }
                                    } else {
                                        Stack(variant: doc_tab_idle, height: 24) {
                                            Row(gap: 2, padding_x: 6, align: center) {
                                                Button(
                                                    id: ref_tab_sel_idle,
                                                    label: card.title,
                                                    height: 24,
                                                    variant: bare_tab_idle,
                                                ) {
                                                    Text(
                                                        content: card.title,
                                                        font_size: 11,
                                                        lines: 1,
                                                    )
                                                } => app.select_reference_card(card.id)
                                                IconButton(
                                                    id: ref_tab_close_idle,
                                                    icon: "xmark",
                                                    font_size: 9,
                                                    prominence: plain,
                                                    variant: sharp_tool,
                                                    label: tr! {
                                                        "zh-Hans" => "关闭",
                                                        "zh-Hant" => "關閉",
                                                        "en" => "Close",
                                                        "ja" => "閉じる",
                                                        "ko" => "닫기"
                                                    },
                                                ) => app.close_reference_card(card.id)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Divider
                }

                // Main viewer area or minimal two-button empty state
                if app.active_reference_id != "" {
                    Stack {
                        NativeView(
                            id: reference_viewer,
                            label: tr! {
                                "zh-Hans" => "参考图像视图",
                                "zh-Hant" => "參考圖像檢視",
                                "en" => "Reference Image Viewer",
                                "ja" => "参照画像ビュー",
                                "ko" => "레퍼런스 이미지 뷰어"
                            },
                            swiftui: "native/reference_viewer.swiftui.swift",
                            winui3: "native/reference_viewer.winui3.cpp",
                            compose: "native/reference_viewer.compose.kt",
                            gtk: "native/reference_viewer.gtk.rs",
                            gpui: "native/reference_viewer.gpui.rs",
                            qt: "native/reference_viewer.qt.cpp",
                            web: "native/reference_viewer.web.js",
                        ) {
                            NativeValue(name: card_id, value: app.active_reference_id)
                            NativeValue(name: zoom, value: app.active_reference_zoom)
                            NativeValue(name: pan_x, value: app.active_reference_pan_x)
                            NativeValue(name: pan_y, value: app.active_reference_pan_y)
                            NativeValue(name: revision, value: app.active_reference_revision)
                            NativeValue(name: img_width, value: app.active_reference_width)
                            NativeValue(name: img_height, value: app.active_reference_height)
                            NativeValue(
                                name: eyedropper_active,
                                value: ref_draft.eyedropper_active || app.canvas_controls.active_tool == CanvasTool::Eyedropper,
                            )
                            NativeValue(name: dark_brightness, value: app.preferences.dark_brightness)

                            NativeAction(
                                id: zoom_in,
                                label: tr! {
                                    "zh-Hans" => "放大参考图",
                                    "zh-Hant" => "放大參考圖",
                                    "en" => "Zoom In Reference",
                                    "ja" => "参照画像を拡大",
                                    "ko" => "레퍼런스 확대"
                                },
                            ) => app.zoom_reference_card(app.active_reference_id, 1.1)
                            NativeAction(
                                id: zoom_out,
                                label: tr! {
                                    "zh-Hans" => "缩小参考图",
                                    "zh-Hant" => "縮小參考圖",
                                    "en" => "Zoom Out Reference",
                                    "ja" => "参照画像を縮小",
                                    "ko" => "레퍼런스 축소"
                                },
                            ) => app.zoom_reference_card(app.active_reference_id, 0.9)
                            NativeAction(
                                id: reset_view,
                                label: tr! {
                                    "zh-Hans" => "复位参考图视图",
                                    "zh-Hant" => "重設參考圖檢視",
                                    "en" => "Reset Reference View",
                                    "ja" => "参照表示をリセット",
                                    "ko" => "레퍼런스 보기 초기화"
                                },
                            ) => app.reset_reference_card_view(app.active_reference_id)
                            NativeAction(
                                id: sample_center,
                                label: tr! {
                                    "zh-Hans" => "采样中心像素",
                                    "zh-Hant" => "取樣中心像素",
                                    "en" => "Sample Center Pixel",
                                    "ja" => "中央ピクセルをサンプリング",
                                    "ko" => "중앙 픽셀 추출"
                                },
                            ) => app.eyedrop_reference_card(app.active_reference_id, 0.5, 0.5)

                            Fallback {
                                Image(
                                    source: app.active_reference_image_url,
                                    width: 320,
                                    height: 240,
                                    fit: contain,
                                    label: tr! {
                                        "zh-Hans" => "参考图像",
                                        "zh-Hant" => "參考圖像",
                                        "en" => "Reference Image",
                                        "ja" => "参照画像",
                                        "ko" => "레퍼런스 이미지"
                                    },
                                )
                            }
                        }
                    }
                } else {
                    Stack {
                        Row(align: center) {
                            Spacer
                            Column(gap: 10, padding: 20, align: center) {
                                Spacer
                                Button(
                                    id: ref_empty_snap,
                                    label: tr! {
                                        "zh-Hans" => "创建画布快照",
                                        "zh-Hant" => "建立畫布快照",
                                        "en" => "Create Canvas Snapshot",
                                        "ja" => "キャンバススナップを作成",
                                        "ko" => "캔버스 스냅샷 만들기"
                                    },
                                    prominence: prominent,
                                    variant: sharp_primary,
                                ) => app.add_reference_from_canvas()
                                Button(
                                    id: ref_empty_import,
                                    label: tr! {
                                        "zh-Hans" => "导入参考图像…",
                                        "zh-Hant" => "匯入參考圖像…",
                                        "en" => "Import Reference Image…",
                                        "ja" => "参照画像を読み込み…",
                                        "ko" => "레퍼런스 이미지 가져오기…"
                                    },
                                    pick: ref_draft.ref_image_file,
                                    files: "picture",
                                    variant: sharp_btn,
                                ) => ref_draft.ref_pick_trigger.add(1)
                                Spacer
                            }
                            Spacer
                        }
                    }
                }
            }
        }
    }
}
