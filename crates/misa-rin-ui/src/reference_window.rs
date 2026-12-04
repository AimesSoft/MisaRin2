//! Floating Reference Image utility window (`Window(id: reference_window)`).
//!
//! Layout follows `let-layout-explain`: compact top bar for switching cards & actions,
//! full-bleed `NativeView(id: reference_viewer)` canvas below, and a minimal two-button
//! empty state when no reference image is loaded.

use crate::state::ReferenceWindowDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, CanvasTool};

#[component]
pub fn reference_window_body(
    app: misarin::Client,
    #[session] ref_draft: ReferenceWindowDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            if let Some(src) = ref_draft.ref_image_file {
                Watch(value: ref_draft.ref_pick_trigger) => app.import_reference_image(src.url)
            }

            Column(gap: 0) {
                // Compact top action bar (matches floating palette_window visual language)
                Stack(variant: tab_strip, height: 32) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, height: 32, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "创建画布快照",
                                "zh-Hant" => "建立畫布快照",
                                "en" => "Canvas Snapshot",
                                "ja" => "キャンバススナップ",
                                "ko" => "캔버스 스냅샷"
                            },
                        ) {
                            IconButton(
                                id: ref_win_snap,
                                icon: "assets/icons/camera.svg",
                                font_size: 12,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "画布快照",
                                    "zh-Hant" => "畫布快照",
                                    "en" => "Canvas Snapshot",
                                    "ja" => "スナップ",
                                    "ko" => "스냅샷"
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
                                font_size: 12,
                                height: 24,
                                pick: ref_draft.ref_image_file,
                                files: "picture",
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! {
                                    "zh-Hans" => "导入",
                                    "zh-Hant" => "匯入",
                                    "en" => "Import",
                                    "ja" => "読込",
                                    "ko" => "가져오기"
                                },
                            ) => ref_draft.ref_pick_trigger.add(1)
                        }

                        if ref_draft.eyedropper_active || app.tools.active_tool == CanvasTool::Eyedropper {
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
                                    id: ref_win_eyedrop_on,
                                    icon: "assets/icons/tool_eyedropper.svg",
                                    font_size: 12,
                                    height: 24,
                                    variant: sharp_tool_active,
                                    enabled: app.active_reference_id != "",
                                    label: tr! {
                                        "zh-Hans" => "吸管取色",
                                        "zh-Hant" => "吸管取色",
                                        "en" => "Eyedropper",
                                        "ja" => "スポイト",
                                        "ko" => "스포이드"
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
                                    font_size: 12,
                                    height: 24,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    enabled: app.active_reference_id != "",
                                    label: tr! {
                                        "zh-Hans" => "吸管取色",
                                        "zh-Hant" => "吸管取色",
                                        "en" => "Eyedropper",
                                        "ja" => "スポイト",
                                        "ko" => "스포이드"
                                    },
                                ) => ref_draft.eyedropper_active.toggle()
                            }
                        }

                        Spacer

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
                                font_size: 12,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.active_reference_id != "",
                                label: tr! {
                                    "zh-Hans" => "复位",
                                    "zh-Hant" => "重設",
                                    "en" => "Reset",
                                    "ja" => "リセット",
                                    "ko" => "초기화"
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
                                font_size: 12,
                                height: 24,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.active_reference_id != "",
                                label: tr! {
                                    "zh-Hans" => "删除",
                                    "zh-Hant" => "刪除",
                                    "en" => "Delete",
                                    "ja" => "削除",
                                    "ko" => "삭제"
                                },
                            ) => app.close_reference_card(app.active_reference_id)
                        }
                    }
                }

                Divider

                // Dedicated full-width reference card switcher strip
                if app.active_reference_id != "" {
                    Stack(variant: dock_panel, height: 28) {
                        ScrollView(axis: horizontal, indicators: hidden) {
                            Row(gap: 2, padding_x: 6, padding_y: 2, height: 28, align: center) {
                                ForEach(items: app.reference_cards, key: id) |card| {
                                    if card.id == app.active_reference_id {
                                        Stack(variant: doc_tab_active, height: 22) {
                                            Row(gap: 2, padding_x: 6, align: center) {
                                                Button(
                                                    id: ref_tab_sel_active,
                                                    label: card.title,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: bare_tab_active,
                                                ) => app.select_reference_card(card.id)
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
                                        Stack(variant: doc_tab_idle, height: 22) {
                                            Row(gap: 2, padding_x: 6, align: center) {
                                                Button(
                                                    id: ref_tab_sel_idle,
                                                    label: card.title,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: bare_tab_idle,
                                                ) => app.select_reference_card(card.id)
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
                                value: ref_draft.eyedropper_active || app.tools.active_tool == CanvasTool::Eyedropper,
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
