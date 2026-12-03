//! Studio Graphite Native darkroom dock panels shared across PC (`expanded`),
//! iPad (`medium`), and iPhone (`compact` `BottomSheet`):
//! - PC Side-by-Side 2-Column Dock (`right_desktop_dock`):
//!   - Inner Column (212px): subtle `画室 | 3D·参考` switcher, defaulting to `画室`
//!     with 3 straight-cut 1px-divided sections: Navigator (96px thumb) | True Native HSV Color Wheel (176px) + 8 Swatches | Frameless Quick Brushes
//!   - Outer Column (~236px): Permanent full Layers panel (27 blend modes, clip/lock/rename,
//!     opacity slider, full-bleed frameless `Reorderable` list with 34×26 thumbnails & ContextMenu,
//!     and fixed 28px bottom bare-icon CRUD bar)
//! - iPad Collapsible Dock (`right_inspector_dock`): reuses the exact same panels in a 244px dock.

use crate::state::{DesktopInnerTab, InspectorTab, StudioDraft};
use crate::tool_bar::{scrub_tick_track, scrub_tick_track_props};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, ColorPickerMode, DialogKind, LayerSummary, PerspectiveMode,
};

/// PC (`expanded`) side-by-side 2-column professional darkroom dock (~448px = 212px + 1px + 236px).
#[component]
pub fn right_desktop_dock(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            Row(gap: 0) {
                // Inner column (212px): 画室 (Navigator + Color Wheel + Brushes) | 3D·参考
                Stack(variant: dock_column, width: 212) {
                    Column(gap: 0) {
                        // Ultra-light 2-word micro switcher (defaults to 画室)
                        Stack(variant: tab_strip, height: 30) {
                            Row(gap: 10, padding_x: 10, padding_y: 0, height: 30, align: center) {
                                Column(gap: 1, align: center) {
                                    if draft.desktop_inner_tab == DesktopInnerTab::Studio {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "画室面板",
                                                "zh-Hant" => "畫室面板",
                                                "en" => "Studio Panel",
                                                "ja" => "アトリエパネル",
                                                "ko" => "스튜디오 패널"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "集中显示导航器、HSV 色轮与常用笔刷，适合日常绘画流程。",
                                                "zh-Hant" => "集中顯示導覽器、HSV 色輪與常用筆刷，適合日常繪畫流程。",
                                                "en" => "Shows the navigator, HSV color wheel, and quick brushes for daily drawing.",
                                                "ja" => "ナビゲーター・HSV カラーホイール・常用ブラシをまとめて表示します。",
                                                "ko" => "내비게이터, HSV 색상환, 자주 쓰는 브러시를 한눈에 표시합니다."
                                            },
                                        ) {
                                            Button(
                                                id: inner_tab_studio_on,
                                                label: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                                                height: 24,
                                                prominence: plain,
                                                variant: bare_tab_active,
                                            ) => draft.desktop_inner_tab.set(DesktopInnerTab::Studio)
                                        }
                                        Stack(variant: active_accent_line, width: 28, height: 2) {}
                                    } else {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "画室面板",
                                                "zh-Hant" => "畫室面板",
                                                "en" => "Studio Panel",
                                                "ja" => "アトリエパネル",
                                                "ko" => "스튜디오 패널"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "集中显示导航器、HSV 色轮与常用笔刷，适合日常绘画流程。",
                                                "zh-Hant" => "集中顯示導覽器、HSV 色輪與常用筆刷，適合日常繪畫流程。",
                                                "en" => "Shows the navigator, HSV color wheel, and quick brushes for daily drawing.",
                                                "ja" => "ナビゲーター・HSV カラーホイール・常用ブラシをまとめて表示します。",
                                                "ko" => "내비게이터, HSV 색상환, 자주 쓰는 브러시를 한눈에 표시합니다."
                                            },
                                        ) {
                                            Button(
                                                id: inner_tab_studio_off,
                                                label: tr! { "zh-Hans" => "画室", "zh-Hant" => "畫室", "en" => "Studio", "ja" => "アトリエ", "ko" => "스튜디오" },
                                                height: 24,
                                                prominence: plain,
                                                variant: bare_tab_idle,
                                            ) => draft.desktop_inner_tab.set(DesktopInnerTab::Studio)
                                        }
                                    }
                                }
                                Column(gap: 1, align: center) {
                                    if draft.desktop_inner_tab == DesktopInnerTab::Reference3d {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "3D 与参考面板",
                                                "zh-Hant" => "3D 與參考面板",
                                                "en" => "3D & Reference Panel",
                                                "ja" => "3D・資料パネル",
                                                "ko" => "3D 및 레퍼런스 패널"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "管理参考图卡片、Bedrock 3D 参考模型与多点透视尺辅助线。",
                                                "zh-Hant" => "管理參考圖卡片、Bedrock 3D 參考模型與多點透視尺輔助線。",
                                                "en" => "Manage reference cards, Bedrock 3D pose models, and perspective rulers.",
                                                "ja" => "参照画像カード、Bedrock 3D モデル、多点パース定規を管理します。",
                                                "ko" => "참고 이미지 카드, Bedrock 3D 모델과 투시 자 안내선을 관리합니다."
                                            },
                                        ) {
                                            Button(
                                                id: inner_tab_ref3d_on,
                                                label: tr! { "zh-Hans" => "3D·参考", "zh-Hant" => "3D·參考", "en" => "3D & Ref", "ja" => "3D・資料", "ko" => "3D/참고" },
                                                height: 24,
                                                prominence: plain,
                                                variant: bare_tab_active,
                                            ) => draft.desktop_inner_tab.set(DesktopInnerTab::Reference3d)
                                        }
                                        Stack(variant: active_accent_line, width: 42, height: 2) {}
                                    } else {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "3D 与参考面板",
                                                "zh-Hant" => "3D 與參考面板",
                                                "en" => "3D & Reference Panel",
                                                "ja" => "3D・資料パネル",
                                                "ko" => "3D 및 레퍼런스 패널"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "管理参考图卡片、Bedrock 3D 参考模型与多点透视尺辅助线。",
                                                "zh-Hant" => "管理參考圖卡片、Bedrock 3D 參考模型與多點透視尺輔助線。",
                                                "en" => "Manage reference cards, Bedrock 3D pose models, and perspective rulers.",
                                                "ja" => "参照画像カード、Bedrock 3D モデル、多点パース定規を管理します。",
                                                "ko" => "참고 이미지 카드, Bedrock 3D 모델과 투시 자 안내선을 관리합니다."
                                            },
                                        ) {
                                            Button(
                                                id: inner_tab_ref3d_off,
                                                label: tr! { "zh-Hans" => "3D·参考", "zh-Hant" => "3D·參考", "en" => "3D & Ref", "ja" => "3D・資料", "ko" => "3D/참고" },
                                                height: 24,
                                                prominence: plain,
                                                variant: bare_tab_idle,
                                            ) => draft.desktop_inner_tab.set(DesktopInnerTab::Reference3d)
                                        }
                                    }
                                }
                                Spacer
                            }
                        }
                        Divider

                        match draft.desktop_inner_tab {
                            DesktopInnerTab::Studio => {
                                ScrollView(indicators: hidden) {
                                    Column(gap: 0) {
                                        if app.panels.navigator_open {
                                            navigator_section(app: app)
                                            Divider
                                        }
                                        color_wheel_section(app: app)
                                        Divider
                                        brush_quick_panel(app: app)
                                    }
                                }
                            }
                            DesktopInnerTab::Reference3d => {
                                ScrollView(indicators: hidden) {
                                    Column(gap: 8, padding: 8) {
                                        reference_and_3d_panel(app: app)
                                    }
                                }
                            }
                        }
                    }
                }

                Divider

                // Outer column (~236px): Permanent full professional Layers panel
                layers_panel_docked(app: app)
            }
        }
    }
}

/// iPad (`medium`) collapsible 244px right inspector dock reusing the exact same panels.
#[component]
pub fn right_inspector_dock(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: dock_panel) {
            Column(gap: 0) {
                // Bare 3-tab darkroom header matching r3/ipad.png
                Stack(variant: tab_strip, height: 30) {
                    Row(gap: 6, padding_x: 8, padding_y: 0, height: 30, align: center) {
                        Column(gap: 1, align: center) {
                            if draft.inspector_tab == InspectorTab::Layers {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "图层与导航器",
                                        "zh-Hant" => "圖層與導覽器",
                                        "en" => "Layers & Navigator",
                                        "ja" => "レイヤー・ナビゲーター",
                                        "ko" => "레이어 및 내비게이터"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "查看画布缩略图并管理图层顺序、混合模式、不透明度与保护状态。",
                                        "zh-Hant" => "檢視畫布縮圖並管理圖層順序、混合模式、不透明度與保護狀態。",
                                        "en" => "Preview the full canvas and manage layer order, blend modes, and opacity.",
                                        "ja" => "全体サムネイルの確認とレイヤーの順序・合成モード・不透明度を管理します。",
                                        "ko" => "캔버스 썸네일을 확인하고 레이어 순서, 블렌드 모드, 불투명도를 관리합니다."
                                    },
                                ) {
                                    Button(
                                        id: ipad_tab_layers_on,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.inspector_tab.set(InspectorTab::Layers)
                                }
                                Stack(variant: active_accent_line, width: 32, height: 2) {}
                            } else {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "图层与导航器",
                                        "zh-Hant" => "圖層與導覽器",
                                        "en" => "Layers & Navigator",
                                        "ja" => "レイヤー・ナビゲーター",
                                        "ko" => "레이어 및 내비게이터"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "查看画布缩略图并管理图层顺序、混合模式、不透明度与保护状态。",
                                        "zh-Hant" => "檢視畫布縮圖並管理圖層順序、混合模式、不透明度與保護狀態。",
                                        "en" => "Preview the full canvas and manage layer order, blend modes, and opacity.",
                                        "ja" => "全体サムネイルの確認とレイヤーの順序・合成モード・不透明度を管理します。",
                                        "ko" => "캔버스 썸네일을 확인하고 레이어 순서, 블렌드 모드, 불투명도를 관리합니다."
                                    },
                                ) {
                                    Button(
                                        id: ipad_tab_layers_off,
                                        label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.inspector_tab.set(InspectorTab::Layers)
                                }
                            }
                        }
                        Column(gap: 1, align: center) {
                            if draft.inspector_tab == InspectorTab::ColorBrush {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "色轮与笔刷",
                                        "zh-Hant" => "色輪與筆刷",
                                        "en" => "Color & Brushes",
                                        "ja" => "色輪・ブラシ",
                                        "ko" => "색상환 및 브러시"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "快速调节前景色、选用赛璐璐快捷色块并切换常用笔刷预设。",
                                        "zh-Hant" => "快速調節前景色、選用賽璐璐快捷色塊並切換常用筆刷預設。",
                                        "en" => "Adjust colors on the wheel, pick cel swatches, and switch quick brushes.",
                                        "ja" => "カラーホイールでの色選び、トレース線色見本、常用ブラシを切り替えます。",
                                        "ko" => "색상환으로 색을 고르고 셀 색상칩과 자주 쓰는 브러시를 전환합니다."
                                    },
                                ) {
                                    Button(
                                        id: ipad_tab_cb_on,
                                        label: tr! { "zh-Hans" => "色轮与笔刷", "zh-Hant" => "色輪與筆刷", "en" => "Color & Brush", "ja" => "色・ブラシ", "ko" => "색상/브러시" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.inspector_tab.set(InspectorTab::ColorBrush)
                                }
                                Stack(variant: active_accent_line, width: 56, height: 2) {}
                            } else {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "色轮与笔刷",
                                        "zh-Hant" => "色輪與筆刷",
                                        "en" => "Color & Brushes",
                                        "ja" => "色輪・ブラシ",
                                        "ko" => "색상환 및 브러시"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "快速调节前景色、选用赛璐璐快捷色块并切换常用笔刷预设。",
                                        "zh-Hant" => "快速調節前景色、選用賽璐璐快捷色塊並切換常用筆刷預設。",
                                        "en" => "Adjust colors on the wheel, pick cel swatches, and switch quick brushes.",
                                        "ja" => "カラーホイールでの色選び、トレース線色見本、常用ブラシを切り替えます。",
                                        "ko" => "색상환으로 색을 고르고 셀 색상칩과 자주 쓰는 브러시를 전환합니다."
                                    },
                                ) {
                                    Button(
                                        id: ipad_tab_cb_off,
                                        label: tr! { "zh-Hans" => "色轮与笔刷", "zh-Hant" => "色輪與筆刷", "en" => "Color & Brush", "ja" => "色・ブラシ", "ko" => "색상/브러시" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.inspector_tab.set(InspectorTab::ColorBrush)
                                }
                            }
                        }
                        Column(gap: 1, align: center) {
                            if draft.inspector_tab == InspectorTab::Reference3d {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "参考与 3D 面板",
                                        "zh-Hant" => "參考與 3D 面板",
                                        "en" => "Reference & 3D Panel",
                                        "ja" => "資料・3D パネル",
                                        "ko" => "참고 및 3D 패널"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "管理参考图卡片、Bedrock 3D 参考模型与多点透视尺辅助线。",
                                        "zh-Hant" => "管理參考圖卡片、Bedrock 3D 參考模型與多點透視尺輔助線。",
                                        "en" => "Manage reference cards, Bedrock 3D pose models, and perspective rulers.",
                                        "ja" => "参照画像カード、Bedrock 3D モデル、多点パース定規を管理します。",
                                        "ko" => "참고 이미지 카드, Bedrock 3D 모델과 투시 자 안내선을 관리합니다."
                                    },
                                ) {
                                    Button(
                                        id: ipad_tab_ref_on,
                                        label: tr! { "zh-Hans" => "参考与 3D", "zh-Hant" => "參考與 3D", "en" => "Ref & 3D", "ja" => "資料・3D", "ko" => "참고/3D" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_active,
                                    ) => draft.inspector_tab.set(InspectorTab::Reference3d)
                                }
                                Stack(variant: active_accent_line, width: 48, height: 2) {}
                            } else {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "参考与 3D 面板",
                                        "zh-Hant" => "參考與 3D 面板",
                                        "en" => "Reference & 3D Panel",
                                        "ja" => "資料・3D パネル",
                                        "ko" => "참고 및 3D 패널"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "管理参考图卡片、Bedrock 3D 参考模型与多点透视尺辅助线。",
                                        "zh-Hant" => "管理參考圖卡片、Bedrock 3D 參考模型與多點透視尺輔助線。",
                                        "en" => "Manage reference cards, Bedrock 3D pose models, and perspective rulers.",
                                        "ja" => "参照画像カード、Bedrock 3D モデル、多点パース定規を管理します。",
                                        "ko" => "참고 이미지 카드, Bedrock 3D 모델과 투시 자 안내선을 관리합니다."
                                    },
                                ) {
                                    Button(
                                        id: ipad_tab_ref_off,
                                        label: tr! { "zh-Hans" => "参考与 3D", "zh-Hant" => "參考與 3D", "en" => "Ref & 3D", "ja" => "資料・3D", "ko" => "참고/3D" },
                                        height: 24,
                                        prominence: plain,
                                        variant: bare_tab_idle,
                                    ) => draft.inspector_tab.set(InspectorTab::Reference3d)
                                }
                            }
                        }
                        Spacer
                    }
                }
                Divider

                match draft.inspector_tab {
                    InspectorTab::Layers => {
                        Column(gap: 0) {
                            if app.panels.navigator_open {
                                navigator_section(app: app)
                                Divider
                            }
                            layers_panel_docked(app: app)
                        }
                    }
                    InspectorTab::ColorBrush => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 0) {
                                color_wheel_section(app: app)
                                Divider
                                brush_quick_panel(app: app)
                            }
                        }
                    }
                    InspectorTab::Reference3d => {
                        ScrollView(indicators: hidden) {
                            Column(gap: 8, padding: 8) {
                                reference_and_3d_panel(app: app)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Section 1: Compact Navigator (title + zoom readout + 96px thumbnail + `- [slider] +`).
#[component]
pub fn navigator_section(app: misarin::Client) -> impl View {
    ui! {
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
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.reset_view()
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
                Image(
                    source: app.view.navigator_thumbnail_url,
                    height: 96,
                    fit: contain,
                    label: tr! { "zh-Hans" => "导航器缩略图", "zh-Hant" => "導覽器縮圖", "en" => "Navigator Thumbnail", "ja" => "ナビゲーター", "ko" => "내비게이터 썸네일" },
                )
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

/// Section 2: True Native 4-Platform HSV Color Wheel (`NativeView(id: color_wheel)` in 176px square),
/// 8-swatch studio/cel row, and light `滑块 / 色卡` toggle for full HSV/RGB/Hex/Palette controls.
#[component]
pub fn color_wheel_section(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 6, padding_x: 10, padding_y: 8) {
            Row(gap: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "色轮", "zh-Hant" => "色輪", "en" => "Color Wheel", "ja" => "カラーホイール", "ko" => "색상환" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Text(
                    content: app.color.primary_hex,
                    style: code,
                    emphasis: secondary,
                    lines: 1,
                )
            }

            // Shared 4-platform NativeView HSV Color Wheel contract (exact square height: 184)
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
                Stack(height: 184) {
                    NativeView(
                        id: color_wheel,
                        label: tr! { "zh-Hans" => "HSV 色环", "zh-Hant" => "HSV 色環", "en" => "HSV Color Wheel", "ja" => "HSV カラーホイール", "ko" => "HSV 색상환" },
                        swiftui: "native/color_wheel.swiftui.swift",
                        winui3: "native/color_wheel.winui3.cpp",
                        compose: "native/color_wheel.compose.kt",
                        gtk: "native/color_wheel.gtk.rs",
                        web: "native/color_wheel.web.js",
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

            // Compact 8-cell cel/studio quick swatches row matching r3/pc.png
            Row(gap: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "赛璐璐红线",
                        "zh-Hant" => "賽璐璐紅線",
                        "en" => "Cel Red Line",
                        "ja" => "赤色トレース線",
                        "ko" => "셀 적색선"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至动画高光与阴影分界常用的纯红色线，配合填色可自动吞并色线。",
                        "zh-Hant" => "切換至動畫高光與陰影分界常用的純紅色線，配合填色可自動吞併色線。",
                        "en" => "Pure red trace line for cel highlights and shading boundaries; supports auto-swallow fill.",
                        "ja" => "ハイライトや影指定に使う純赤トレス線色へ切り替え、塗りつぶし時の色線飲み込みに対応します。",
                        "ko" => "애니메이션 하이라이트·명암 구분용 순적색 트레이스선으로 전환하며 채우기 색선 흡수에 대응합니다."
                    },
                ) {
                    Button(
                        id: sw_cel_red,
                        label: tr! { "zh-Hans" => "红线", "zh-Hant" => "紅線", "en" => "Red", "ja" => "赤", "ko" => "적" },
                    ) {
                        Stack(variant: swatch_rose, width: 18, height: 18) {}
                    } => app.select_cel_color_line(0)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "墨黑线稿",
                        "zh-Hant" => "墨黑線稿",
                        "en" => "Line Ink",
                        "ja" => "線画黒",
                        "ko" => "선화 흑색"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至深墨黑色，适合绘制清晰锐利的主线稿与漫画描线。",
                        "zh-Hant" => "切換至深墨黑色，適合繪製清晰銳利的主線稿與漫畫描線。",
                        "en" => "Switch to deep ink black for crisp primary linework and manga inking.",
                        "ja" => "くっきりとした主線や漫画のペン入れに適した深い墨黒へ切り替えます。",
                        "ko" => "선명한 주선과 만화 펜 터치에 적합한 짙은 먹색으로 전환합니다."
                    },
                ) {
                    Button(
                        id: sw_ink,
                        label: tr! { "zh-Hans" => "墨黑", "zh-Hant" => "墨黑", "en" => "Ink", "ja" => "墨", "ko" => "먹색" },
                    ) {
                        Stack(variant: swatch_ink, width: 18, height: 18) {}
                    } => app.set_primary_color_argb(4280032292)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "暖肤色",
                        "zh-Hant" => "暖膚色",
                        "en" => "Warm Skin",
                        "ja" => "暖色肌",
                        "ko" => "따뜻한 피부색"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至柔和暖调人物基础肤色，便于快速铺设角色皮肤底色。",
                        "zh-Hant" => "切換至柔和暖調人物基礎膚色，便於快速鋪設角色皮膚底色。",
                        "en" => "Switch to a soft warm base skin tone for laying down character flats.",
                        "ja" => "キャラクターの肌ベース下塗りに使いやすい柔らかな暖色系肌色へ切り替えます。",
                        "ko" => "캐릭터 피부 밑색을 빠르게 칠하기 좋은 부드러운 웜톤 피부색으로 전환합니다."
                    },
                ) {
                    Button(
                        id: sw_skin,
                        label: tr! { "zh-Hans" => "肤色", "zh-Hant" => "膚色", "en" => "Skin", "ja" => "肌", "ko" => "피부" },
                    ) {
                        Stack(variant: swatch_skin, width: 18, height: 18) {}
                    } => app.set_primary_color_argb(4294169528)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "赛璐璐蓝线",
                        "zh-Hant" => "賽璐璐藍線",
                        "en" => "Cel Blue Line",
                        "ja" => "青色トレース線",
                        "ko" => "셀 청색선"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至动画暗部与阴影分界常用的纯蓝色线，配合填色可自动吞并色线。",
                        "zh-Hant" => "切換至動畫暗部與陰影分界常用的純藍色線，配合填色可自動吞併色線。",
                        "en" => "Pure blue trace line for cel shadow divisions; supports auto-swallow fill.",
                        "ja" => "影領域の区切りに使う純青トレス線色へ切り替え、塗りつぶし時の色線飲み込みに対応します。",
                        "ko" => "애니메이션 그림자 경계 지정용 순청색 트레이스선으로 전환하며 채우기 색선 흡수에 대응합니다."
                    },
                ) {
                    Button(
                        id: sw_cel_blue,
                        label: tr! { "zh-Hans" => "蓝线", "zh-Hant" => "藍線", "en" => "Blue", "ja" => "青", "ko" => "청" },
                    ) {
                        Stack(variant: swatch_sky, width: 18, height: 18) {}
                    } => app.select_cel_color_line(1)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "赛璐璐绿线",
                        "zh-Hant" => "賽璐璐綠線",
                        "en" => "Cel Green Line",
                        "ja" => "緑色トレース線",
                        "ko" => "셀 녹색선"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至动画反光或特殊色区分界常用的纯绿色线，配合填色可自动吞并色线。",
                        "zh-Hant" => "切換至動畫反光或特殊色區分界常用的純綠色線，配合填色可自動吞併色線。",
                        "en" => "Pure green trace line for cel reflections or special zones; supports auto-swallow fill.",
                        "ja" => "反射光や特殊色指定に使う純緑トレス線色へ切り替え、塗りつぶし時の色線飲み込みに対応します。",
                        "ko" => "반사광이나 특수 색구분 지정용 순녹색 트레이스선으로 전환하며 채우기 색선 흡수에 대응합니다."
                    },
                ) {
                    Button(
                        id: sw_cel_green,
                        label: tr! { "zh-Hans" => "绿线", "zh-Hant" => "綠線", "en" => "Green", "ja" => "緑", "ko" => "녹" },
                    ) {
                        Stack(variant: swatch_green, width: 18, height: 18) {}
                    } => app.select_cel_color_line(2)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "阴影紫",
                        "zh-Hant" => "陰影紫",
                        "en" => "Shadow Violet",
                        "ja" => "影紫",
                        "ko" => "그림자 보라"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至偏冷调的阴影紫色，常用于赛璐璐正片叠底阴影上色。",
                        "zh-Hant" => "切換至偏冷調的陰影紫色，常用於賽璐璐色彩增值陰影上色。",
                        "en" => "Cool violet tone ideal for painting multiply cel shadows.",
                        "ja" => "乗算レイヤーでのセル影塗りに適した寒色寄りの紫へ切り替えます。",
                        "ko" => "곱하기 레이어 셀 그림자 채색에 잘 어울리는 쿨톤 보라색으로 전환합니다."
                    },
                ) {
                    Button(
                        id: sw_violet,
                        label: tr! { "zh-Hans" => "阴影紫", "zh-Hant" => "陰影紫", "en" => "Violet", "ja" => "紫", "ko" => "보라" },
                    ) {
                        Stack(variant: swatch_violet, width: 18, height: 18) {}
                    } => app.set_primary_color_argb(4286343912)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "炭灰",
                        "zh-Hant" => "炭灰",
                        "en" => "Charcoal",
                        "ja" => "チャコール",
                        "ko" => "차콜"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至低饱和深炭灰色，适合草稿起型、柔边勾线或中性暗部。",
                        "zh-Hant" => "切換至低飽和深炭灰色，適合草稿起型、柔邊勾線或中性暗部。",
                        "en" => "Switch to low-saturation dark charcoal for sketching, soft lines, or neutral shadows.",
                        "ja" => "ラフの下描きや柔らかい線画、無彩色寄りの暗部に適した濃い炭灰へ切り替えます。",
                        "ko" => "러프 스케치, 부드러운 선화, 중성 암부 표현에 적합한 저채도 차콜색으로 전환합니다."
                    },
                ) {
                    Button(
                        id: sw_charcoal,
                        label: tr! { "zh-Hans" => "炭灰", "zh-Hant" => "炭灰", "en" => "Charcoal", "ja" => "灰", "ko" => "회색" },
                    ) {
                        Stack(variant: swatch_charcoal, width: 18, height: 18) {}
                    } => app.set_primary_color_argb(4281348152)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "高光白",
                        "zh-Hant" => "高光白",
                        "en" => "Paper White",
                        "ja" => "ハイライト白",
                        "ko" => "하이라이트 흰색"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换至柔和纸白色，适合点缀眼神高光、头发反光与画面留白。",
                        "zh-Hant" => "切換至柔和紙白色，適合點綴眼神高光、頭髮反光與畫面留白。",
                        "en" => "Switch to crisp off-white for eye catchlights, hair highlights, and clean accents.",
                        "ja" => "瞳のキャッチライトや髪の艶、明るいアクセントに適した白へ切り替えます。",
                        "ko" => "눈동자 하이라이트, 머리카락 광택, 밝은 포인트 표현에 적합한 흰색으로 전환합니다."
                    },
                ) {
                    Button(
                        id: sw_white,
                        label: tr! { "zh-Hans" => "纯白", "zh-Hant" => "純白", "en" => "White", "ja" => "白", "ko" => "흰색" },
                    ) {
                        Stack(variant: swatch_white, width: 18, height: 18) {}
                    } => app.set_primary_color_argb(4294243574)
                }
            }

            // Ultra-light `滑块 / 色卡` micro action row
            Row(gap: 6, align: center) {
                if draft.color_sliders_open {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "收起颜色滑块",
                            "zh-Hant" => "收合顏色滑桿",
                            "en" => "Hide Color Sliders",
                            "ja" => "カラースライダーを閉じる",
                            "ko" => "색상 슬라이더 접기"
                        },
                        detail: tr! {
                            "zh-Hans" => "隐藏下方的取色模式、Hex 色值与 HSV 滑块，保持色轮面板紧凑。",
                            "zh-Hant" => "隱藏下方的取色模式、Hex 色值與 HSV 滑桿，保持色輪面板精簡。",
                            "en" => "Collapse the picker mode, Hex field, and HSV sliders to keep the panel compact.",
                            "ja" => "ピッカー形式・Hex 入力・HSV スライダーを折りたたんで省スペース表示にします。",
                            "ko" => "선택 모드, Hex 입력, HSV 슬라이더를 숨겨 색상환 패널을 간결하게 유지합니다."
                        },
                    ) {
                        Button(
                            id: cw_sliders_on,
                            label: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                            icon: "assets/icons/sliders.svg",
                            height: 24,
                            prominence: plain,
                            variant: sharp_toggle_on,
                        ) => draft.color_sliders_open.toggle()
                    }
                } else {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "展开颜色滑块",
                            "zh-Hant" => "展開顏色滑桿",
                            "en" => "Show Color Sliders",
                            "ja" => "カラースライダーを開く",
                            "ko" => "색상 슬라이더 펼치기"
                        },
                        detail: tr! {
                            "zh-Hans" => "展开取色模式切换、十六进制 Hex 输入与 HSV 精确数值滑块。",
                            "zh-Hant" => "展開取色模式切換、十六進位 Hex 輸入與 HSV 精確數值滑桿。",
                            "en" => "Expand picker mode switching, Hex color input, and precise HSV sliders.",
                            "ja" => "ピッカー形式切替、Hex 値入力、詳細な HSV スライダーを展開します。",
                            "ko" => "선택 모드 전환, Hex 색상 입력 및 정밀 HSV 슬라이더를 펼칩니다."
                        },
                    ) {
                        Button(
                            id: cw_sliders_off,
                            label: tr! { "zh-Hans" => "滑块", "zh-Hant" => "滑桿", "en" => "Sliders", "ja" => "スライダー", "ko" => "슬라이더" },
                            icon: "assets/icons/sliders.svg",
                            height: 24,
                            prominence: plain,
                            variant: sharp_toggle_off,
                        ) => draft.color_sliders_open.toggle()
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "调色板与浮动色卡",
                        "zh-Hant" => "調色盤與浮動色卡",
                        "en" => "Palettes & Floating Cards",
                        "ja" => "パレットとフローティング色見本",
                        "ko" => "팔레트 및 플로팅 색상 카드"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开色卡管理器，导入调色板、从画布取色或添加浮动色卡。",
                        "zh-Hant" => "開啟色卡管理器，匯入調色盤、從畫布取色或新增浮動色卡。",
                        "en" => "Open the palette manager to import palettes, extract canvas colors, or pin swatch cards.",
                        "ja" => "パレット管理を開き、読み込み・キャンバスからの色抽出・色見本カード追加を行います。",
                        "ko" => "팔레트 관리자를 열어 가져오기, 캔버스 색 추출, 플로팅 색상 카드 추가를 수행합니다."
                    },
                ) {
                    Button(
                        id: color_open_palette,
                        label: tr! { "zh-Hans" => "色卡", "zh-Hant" => "色卡", "en" => "Palettes", "ja" => "パレット", "ko" => "팔레트" },
                        icon: "assets/icons/palette.svg",
                        height: 24,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => draft.palette_dialog_open.set(true)
                }
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "交换前景色与背景色",
                        "zh-Hant" => "交換前景色與背景色",
                        "en" => "Swap Foreground & Background",
                        "ja" => "描画色と背景色を切替",
                        "ko" => "전경색과 배경색 전환"
                    },
                    keys: "x",
                    detail: tr! {
                        "zh-Hans" => "一键对调当前前景色与背景色，便于双色交替勾线或修补。",
                        "zh-Hant" => "一鍵對調目前前景色與背景色，便於雙色交替勾線或修補。",
                        "en" => "Exchange the active foreground and background colors for rapid two-tone work.",
                        "ja" => "現在の描画色と背景色をワンクリックで入れ替えます。",
                        "ko" => "현재 전경색과 배경색을 즉시 맞바꿔 두 가지 색을 번갈아 사용합니다."
                    },
                ) {
                    IconButton(
                        id: cw_swap_inline,
                        icon: "assets/icons/swap.svg",
                        font_size: 15,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "交换前背景色", "zh-Hant" => "交換前背景色", "en" => "Swap", "ja" => "切替", "ko" => "전환" },
                    ) => app.swap_primary_secondary_colors()
                }
            }

            // Expandable precise HSV/RGB/Hex & 4-mode controls (100% preserved)
            if draft.color_sliders_open {
                Column(gap: 5, padding_y: 2) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "取色模式切换",
                            "zh-Hant" => "取色模式切換",
                            "en" => "Color Picker Mode",
                            "ja" => "カラーピッカー形式",
                            "ko" => "색상 선택 모드"
                        },
                        detail: tr! {
                            "zh-Hans" => "在色环、滑块与色卡等不同取色界面间切换，适配个人配色习惯。",
                            "zh-Hant" => "在色環、滑桿與色卡等不同取色介面間切換，適配個人配色習慣。",
                            "en" => "Switch between ring, slider, and swatch views to match your coloring workflow.",
                            "ja" => "リング・スライダー・色見本などの表示方式を切り替えます。",
                            "ko" => "색상환, 슬라이더, 색상칩 등 원하는 색상 선택 방식으로 전환합니다."
                        },
                    ) {
                        Picker(
                            id: color_mode_pick,
                            label: tr! { "zh-Hans" => "取色模式", "zh-Hant" => "取色模式", "en" => "Picker Mode", "ja" => "ピッカー形式", "ko" => "선택 모드" },
                            selected: app.color.picker_mode,
                            style: segmented,
                            label_hidden: true,
                        ) => app.set_color_picker_mode(app.color.picker_mode)
                    }

                    Row(gap: 6, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "前景色",
                                "zh-Hant" => "前景色",
                                "en" => "Foreground Color",
                                "ja" => "描画色",
                                "ko" => "전경색"
                            },
                            detail: tr! {
                                "zh-Hans" => "点击调出系统拾色器设定画笔与填充使用的当前主要绘图颜色。",
                                "zh-Hant" => "點擊開啟系統拾色器設定畫筆與填滿使用的目前主要繪圖顏色。",
                                "en" => "Click to open the system color picker for the primary drawing and fill color.",
                                "ja" => "クリックしてシステムカラーピッカーからメインの描画・塗り色を設定します。",
                                "ko" => "클릭하여 시스템 색상 선택기로 기본 브러시 및 채우기 색상을 지정합니다."
                            },
                        ) {
                            ColorPicker(
                                id: primary_color_pick,
                                label: tr! { "zh-Hans" => "前景", "zh-Hant" => "前景", "en" => "FG", "ja" => "描画", "ko" => "전경" },
                                label_hidden: true,
                                current: app.color.primary_argb,
                            ) => app.set_primary_color_argb(app.color.primary_argb)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "背景色",
                                "zh-Hant" => "背景色",
                                "en" => "Background Color",
                                "ja" => "背景色",
                                "ko" => "배경색"
                            },
                            detail: tr! {
                                "zh-Hans" => "点击调出系统拾色器设定辅助背景色，可按 X 键与前景色快速互换。",
                                "zh-Hant" => "點擊開啟系統拾色器設定輔助背景色，可按 X 鍵與前景色快速互換。",
                                "en" => "Click to set the secondary color; press X anytime to swap with foreground.",
                                "ja" => "クリックして補助となる背景色を設定します。X キーで描画色と素早く切替できます。",
                                "ko" => "클릭하여 보조 배경색을 지정하며, X 키로 전경색과 빠르게 맞바꿀 수 있습니다."
                            },
                        ) {
                            ColorPicker(
                                id: secondary_color_pick,
                                label: tr! { "zh-Hans" => "背景", "zh-Hant" => "背景", "en" => "BG", "ja" => "背景", "ko" => "배경" },
                                label_hidden: true,
                                current: app.color.secondary_argb,
                            ) => app.set_secondary_color_argb(app.color.secondary_argb)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "十六进制色值 (Hex)",
                                "zh-Hant" => "十六進位色值 (Hex)",
                                "en" => "Hex Color Code",
                                "ja" => "16進カラーコード (Hex)",
                                "ko" => "16진 색상 코드 (Hex)"
                            },
                            detail: tr! {
                                "zh-Hans" => "直接输入或粘贴 #RRGGBB 格式色码，精确指定当前前景色。",
                                "zh-Hant" => "直接輸入或貼上 #RRGGBB 格式色碼，精確指定目前前景色。",
                                "en" => "Type or paste a #RRGGBB hex code to set the exact foreground color.",
                                "ja" => "#RRGGBB 形式のカラーコードを直接入力・貼り付けして描画色を正確指定します。",
                                "ko" => "#RRGGBB 형식 코드를 직접 입력하거나 붙여넣어 전경색을 정확히 지정합니다."
                            },
                        ) {
                            TextInput(
                                id: color_hex_field,
                                label: tr! { "zh-Hans" => "Hex", "zh-Hant" => "Hex", "en" => "Hex", "ja" => "Hex", "ko" => "Hex" },
                                label_hidden: true,
                                current: app.color.primary_hex,
                                prompt: tr! { "zh-Hans" => "#RRGGBB", "zh-Hant" => "#RRGGBB", "en" => "#RRGGBB", "ja" => "#RRGGBB", "ko" => "#RRGGBB" },
                            ) => app.set_primary_color_hex(app.color.primary_hex)
                        }
                    }

                    if app.color.picker_mode != ColorPickerMode::Swatches {
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "H", "zh-Hant" => "H", "en" => "H", "ja" => "H", "ko" => "H" }, style: code, emphasis: secondary)
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "色相 (H)",
                                    "zh-Hant" => "色相 (H)",
                                    "en" => "Hue (H)",
                                    "ja" => "色相 (H)",
                                    "ko" => "색조 (H)"
                                },
                                detail: tr! {
                                    "zh-Hans" => "在 0° 至 360° 色环范围内调节当前前景色的基本色相倾向。",
                                    "zh-Hant" => "在 0° 至 360° 色環範圍內調節目前前景色的基本色相傾向。",
                                    "en" => "Adjust the base color angle around the 0° to 360° spectrum.",
                                    "ja" => "0°〜360° の色相環に沿って現在の描画色の基本色味を調整します。",
                                    "ko" => "0°~360° 색상환 범위에서 현재 전경색의 기본 색조를 조절합니다."
                                },
                            ) {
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
                        }
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" }, style: code, emphasis: secondary)
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "饱和度 (S)",
                                    "zh-Hant" => "飽和度 (S)",
                                    "en" => "Saturation (S)",
                                    "ja" => "彩度 (S)",
                                    "ko" => "채도 (S)"
                                },
                                detail: tr! {
                                    "zh-Hans" => "调节颜色的鲜艳纯度，向左趋近中性灰，向右颜色更浓郁鲜明。",
                                    "zh-Hant" => "調節顏色的鮮豔純度，向左趨近中性灰，向右顏色更濃郁鮮明。",
                                    "en" => "Control color vividness from muted neutral gray on the left to pure chroma on the right.",
                                    "ja" => "色の鮮やかさを調整します。左ほど無彩色に近く、右ほど鮮明になります。",
                                    "ko" => "색상의 선명도를 조절합니다. 왼쪽은 무채색에 가깝고 오른쪽은 더 선명해집니다."
                                },
                            ) {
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
                        }
                        Row(gap: 6, align: center) {
                            Text(content: tr! { "zh-Hans" => "V", "zh-Hant" => "V", "en" => "V", "ja" => "V", "ko" => "V" }, style: code, emphasis: secondary)
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "明度 (V)",
                                    "zh-Hant" => "明度 (V)",
                                    "en" => "Value / Brightness (V)",
                                    "ja" => "明度 (V)",
                                    "ko" => "명도 (V)"
                                },
                                detail: tr! {
                                    "zh-Hans" => "调节颜色的明暗亮度，向左趋近纯黑，向右提升色彩明亮程度。",
                                    "zh-Hant" => "調節顏色的明暗亮度，向左趨近純黑，向右提升色彩明亮程度。",
                                    "en" => "Control color brightness from deep black on the left to full luminance on the right.",
                                    "ja" => "色の明るさを調整します。左ほど黒に近く、右ほど明るく鮮やかになります。",
                                    "ko" => "색상의 밝기를 조절합니다. 왼쪽은 검은색에 가깝고 오른쪽은 더 밝아집니다."
                                },
                            ) {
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

            // Active floating palette cards preview (when any exist)
            ForEach(items: app.color.palette_cards, key: id) |card| {
                Row(gap: 6, align: center) {
                    Text(content: card.name, style: caption2, lines: 1)
                    Spacer
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "关闭浮动色卡",
                            "zh-Hant" => "關閉浮動色卡",
                            "en" => "Remove Floating Palette Card",
                            "ja" => "フローティング色見本を閉じる",
                            "ko" => "플로팅 색상 카드 닫기"
                        },
                        detail: tr! {
                            "zh-Hans" => "从当前面板移除这张浮动色卡，不会删除已保存的调色板文件。",
                            "zh-Hant" => "從目前面板移除這張浮動色卡，不會刪除已儲存的調色盤檔案。",
                            "en" => "Remove this pinned palette card from the panel without deleting saved files.",
                            "ja" => "保存済みパレットを削除せず、この色見本カードをパネルから閉じます。",
                            "ko" => "저장된 팔레트 파일은 유지한 채 이 색상 카드만 패널에서 제거합니다."
                        },
                    ) {
                        IconButton(
                            id: pal_card_del,
                            icon: "xmark",
                            font_size: 10,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "关闭色卡", "zh-Hant" => "關閉色卡", "en" => "Remove Palette", "ja" => "パレット削除", "ko" => "팔레트 제거" },
                        ) => app.remove_palette_card(card.id)
                    }
                }
            }
        }
    }
}

/// Combined Navigator + Color Wheel panel reused in phone BottomSheet & SAI2 layout.
#[component]
pub fn navigator_and_color_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            if app.panels.navigator_open {
                navigator_section(app: app)
                Divider
            }
            color_wheel_section(app: app)
        }
    }
}

/// Section 3: Frameless full-bleed Quick Brush Preset List + bare `管理 / 编辑` triggers.
#[component]
pub fn brush_quick_panel(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 6, padding_x: 10, padding_y: 6, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "常用笔刷", "zh-Hant" => "常用筆刷", "en" => "Brushes", "ja" => "常用ブラシ", "ko" => "자주 쓰는 브러시" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "笔刷库管理",
                        "zh-Hant" => "筆刷庫管理",
                        "en" => "Brush Library Manager",
                        "ja" => "ブラシライブラリ管理",
                        "ko" => "브러시 라이브러리 관리"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开笔刷库窗口，导入外部笔刷、新建预设或分组整理笔刷。",
                        "zh-Hant" => "開啟筆刷庫視窗，匯入外部筆刷、新建預設或分組整理筆刷。",
                        "en" => "Open the brush library to import external brushes, create presets, or organize groups.",
                        "ja" => "ブラシライブラリを開き、外部ブラシの読み込みやプリセットの作成・整理を行います。",
                        "ko" => "브러시 라이브러리를 열어 외부 브러시 가져오기, 새 프리셋 생성 및 정리를 수행합니다."
                    },
                ) {
                    Button(
                        id: brush_open_lib,
                        label: tr! { "zh-Hans" => "管理", "zh-Hant" => "管理", "en" => "Library", "ja" => "管理", "ko" => "관리" },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.open_dialog(DialogKind::BrushLibrary)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "编辑当前笔刷",
                        "zh-Hant" => "編輯目前筆刷",
                        "en" => "Edit Active Brush",
                        "ja" => "選択中のブラシを編集",
                        "ko" => "선택한 브러시 편집"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开笔刷编辑器，微调当前选中笔刷的笔尖形状、压感与纹理参数。",
                        "zh-Hant" => "開啟筆刷編輯器，微調目前選中筆刷的筆尖形狀、壓感與紋理參數。",
                        "en" => "Open the brush editor to fine-tune tip shape, pressure response, and texture settings.",
                        "ja" => "ブラシエディタを開き、先端形状・筆圧応答・テクスチャ設定を細かく調整します。",
                        "ko" => "브러시 편집기를 열어 팁 모양, 필압 반응 및 텍스처 세부 값을 조정합니다."
                    },
                ) {
                    Button(
                        id: brush_open_ed,
                        label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.begin_edit_brush(app.selected_brush_id)
                }
            }

            Column(gap: 0) {
                ForEach(items: app.brushes, key: id) |brush| {
                    if brush.id == app.selected_brush_id {
                        Stack(variant: layer_row_active) {
                            Row(gap: 6, padding_x: 0, padding_y: 0, height: 28, align: center) {
                                Stack(variant: active_accent_line, width: 2, height: 28) {}
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "{name}（当前笔刷）",
                                        "zh-Hant" => "{name}（目前筆刷）",
                                        "en" => "{name} (Active)",
                                        "ja" => "{name}（使用中）",
                                        "ko" => "{name} (사용 중)";
                                        name: brush.name
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "当前正在使用的笔刷预设，可点击上方“编辑”进一步调整笔刷参数。",
                                        "zh-Hant" => "目前正在使用的筆刷預設，可點擊上方「編輯」進一步調整筆刷參數。",
                                        "en" => "Currently active brush preset; click Edit above to fine-tune its parameters.",
                                        "ja" => "現在選択中のブラシプリセットです。上の「編集」から詳細パラメータを調整できます。",
                                        "ko" => "현재 사용 중인 브러시 프리셋입니다. 위쪽 편집 버튼으로 세부 설정을 조정할 수 있습니다."
                                    },
                                ) {
                                    Button(
                                        id: brush_sel_on,
                                        label: brush.name,
                                        width: fill,
                                        height: 26,
                                        prominence: plain,
                                        variant: layer_name_active,
                                    ) => app.select_brush(brush.id)
                                }
                            }
                        }
                    } else {
                        Stack(variant: layer_row) {
                            Row(gap: 6, padding_x: 8, padding_y: 0, height: 26, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "{name}",
                                        "zh-Hant" => "{name}",
                                        "en" => "{name}",
                                        "ja" => "{name}",
                                        "ko" => "{name}";
                                        name: brush.name
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "点击切换为该笔刷预设，立即应用其笔尖形状、硬度与压感设定。",
                                        "zh-Hant" => "點擊切換為該筆刷預設，立即套用其筆尖形狀、硬度與壓感設定。",
                                        "en" => "Click to switch to this brush preset and apply its tip shape, hardness, and dynamics.",
                                        "ja" => "クリックしてこのブラシプリセットへ切り替え、先端形状や筆圧設定を即時反映します。",
                                        "ko" => "클릭하여 이 브러시 프리셋으로 전환하고 팁 모양, 경도 및 필압 설정을 즉시 적용합니다."
                                    },
                                ) {
                                    Button(
                                        id: brush_sel_off,
                                        label: brush.name,
                                        width: fill,
                                        height: 24,
                                        prominence: plain,
                                        variant: layer_name_idle,
                                    ) => app.select_brush(brush.id)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Pure-Bern exact `i64` (0..=100) -> `f64` (0.0..=100.0) sync watch for the active layer's
/// opacity scrub track (zero arithmetic, zero `i64`/`f64` macro mismatch).
#[component]
fn sync_layer_opacity_watch(opacity_pct: i64, #[session] draft: StudioDraft) -> impl View {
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
/// - Blend mode (all 27 modes) + bare clip / lock / rename toggles + precision scrub opacity track
/// - Independent scrollable full-bleed frameless `Reorderable` layer stack (34×26 thumbnails)
/// - Fixed 28px bottom bare-icon CRUD bar (`+` / `复制` / `向下合并` / `填充` / `清空` / `栅格化` ... `🗑`)
#[component]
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
                    ForEach(items: app.layers, key: id) |active_layer| {
                        if active_layer.id == app.selected_layer_id {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{mode}",
                                    "zh-Hant" => "{mode}",
                                    "en" => "{mode}",
                                    "ja" => "{mode}",
                                    "ko" => "{mode}";
                                    mode: active_layer.blend_mode
                                },
                                style: caption2,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                    }
                }

                // Active layer 3-row controls: (1) blend mode, (2) zero-snapback precision opacity scrub track, (3) protect/clip/lock/rename
                ForEach(items: app.layers, key: id) |active_layer| {
                    if active_layer.id == app.selected_layer_id {
                        Stack {
                            if !draft.scrub_layer_opacity_active {
                                sync_layer_opacity_watch(opacity_pct: active_layer.opacity_pct)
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
                                            selected: active_layer.blend_mode,
                                            style: menu,
                                            label_hidden: true,
                                        ) => app.set_layer_blend_mode(active_layer.id, active_layer.blend_mode)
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
                                                OnCommit => app.commit_layer_opacity_pct(active_layer.id, draft.scrub_layer_opacity)
                                                Stack(width: 106, height: 28) {
                                                    WheelUp => app.set_layer_opacity_pct(
                                                        active_layer.id,
                                                        if active_layer.opacity_pct < 5 { 5.0 }
                                                        else if active_layer.opacity_pct < 10 { 10.0 }
                                                        else if active_layer.opacity_pct < 15 { 15.0 }
                                                        else if active_layer.opacity_pct < 20 { 20.0 }
                                                        else if active_layer.opacity_pct < 25 { 25.0 }
                                                        else if active_layer.opacity_pct < 30 { 30.0 }
                                                        else if active_layer.opacity_pct < 35 { 35.0 }
                                                        else if active_layer.opacity_pct < 40 { 40.0 }
                                                        else if active_layer.opacity_pct < 45 { 45.0 }
                                                        else if active_layer.opacity_pct < 50 { 50.0 }
                                                        else if active_layer.opacity_pct < 55 { 55.0 }
                                                        else if active_layer.opacity_pct < 60 { 60.0 }
                                                        else if active_layer.opacity_pct < 65 { 65.0 }
                                                        else if active_layer.opacity_pct < 70 { 70.0 }
                                                        else if active_layer.opacity_pct < 75 { 75.0 }
                                                        else if active_layer.opacity_pct < 80 { 80.0 }
                                                        else if active_layer.opacity_pct < 85 { 85.0 }
                                                        else if active_layer.opacity_pct < 90 { 90.0 }
                                                        else if active_layer.opacity_pct < 95 { 95.0 }
                                                        else { 100.0 }
                                                    )
                                                    WheelDown => app.set_layer_opacity_pct(
                                                        active_layer.id,
                                                        if active_layer.opacity_pct > 95 { 95.0 }
                                                        else if active_layer.opacity_pct > 90 { 90.0 }
                                                        else if active_layer.opacity_pct > 85 { 85.0 }
                                                        else if active_layer.opacity_pct > 80 { 80.0 }
                                                        else if active_layer.opacity_pct > 75 { 75.0 }
                                                        else if active_layer.opacity_pct > 70 { 70.0 }
                                                        else if active_layer.opacity_pct > 65 { 65.0 }
                                                        else if active_layer.opacity_pct > 60 { 60.0 }
                                                        else if active_layer.opacity_pct > 55 { 55.0 }
                                                        else if active_layer.opacity_pct > 50 { 50.0 }
                                                        else if active_layer.opacity_pct > 45 { 45.0 }
                                                        else if active_layer.opacity_pct > 40 { 40.0 }
                                                        else if active_layer.opacity_pct > 35 { 35.0 }
                                                        else if active_layer.opacity_pct > 30 { 30.0 }
                                                        else if active_layer.opacity_pct > 25 { 25.0 }
                                                        else if active_layer.opacity_pct > 20 { 20.0 }
                                                        else if active_layer.opacity_pct > 15 { 15.0 }
                                                        else if active_layer.opacity_pct > 10 { 10.0 }
                                                        else if active_layer.opacity_pct > 5 { 5.0 }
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
                                                                    op: active_layer.opacity_pct
                                                                },
                                                                style: code,
                                                                lines: 1,
                                                            )
                                                        }
                                                        scrub_tick_track(pos: draft.scrub_layer_opacity)
                                                    }
                                                }
                                            } => app.preview_layer_opacity_pct(active_layer.id, draft.scrub_layer_opacity)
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
                                if active_layer.clipping_mask {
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
                                        ) => app.set_layer_clipping_mask(active_layer.id, false)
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
                                        ) => app.set_layer_clipping_mask(active_layer.id, true)
                                    }
                                }
                                if active_layer.locked {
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
                                        ) => app.set_layer_locked(active_layer.id, false)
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
                                        ) => app.set_layer_locked(active_layer.id, true)
                                    }
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "重命名图层",
                                        "zh-Hant" => "重新命名圖層",
                                        "en" => "Rename Layer",
                                        "ja" => "レイヤー名を変更",
                                        "ko" => "레이어 이름 변경"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "展开或收起名称输入框，为当前选中图层修改易于识别的名称。",
                                        "zh-Hant" => "展開或收合名稱輸入框，為目前選中圖層修改易於辨識的名稱。",
                                        "en" => "Toggle the inline name field to give the active layer a clear custom title.",
                                        "ja" => "レイヤー名の入力欄を開閉し、分かりやすい名称へ変更します。",
                                        "ko" => "이름 입력란을 열거나 닫아 현재 레이어에 알아보기 쉬운 이름을 지정합니다."
                                    },
                                ) {
                                    IconButton(
                                        id: layer_rename_toggle,
                                        icon: "assets/icons/layer_rename.svg",
                                        font_size: 14,
                                        height: 26,
                                        prominence: plain,
                                        variant: sharp_tool,
                                        label: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" },
                                    ) => draft.layer_rename_open.toggle()
                                }
                                Spacer
                            }
                            if draft.layer_rename_open {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "图层名称",
                                        "zh-Hant" => "圖層名稱",
                                        "en" => "Layer Name",
                                        "ja" => "レイヤー名",
                                        "ko" => "레이어 이름"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "输入新的图层名称并确认，便于在复杂工程中区分各层用途。",
                                        "zh-Hant" => "輸入新的圖層名稱並確認，便於在複雜專案中區分各層用途。",
                                        "en" => "Enter a new name for this layer to keep complex multi-layer projects organized.",
                                        "ja" => "新しいレイヤー名を入力して確定し、複雑な構成でも役割を把握しやすくします。",
                                        "ko" => "새 레이어 이름을 입력해 복잡한 작업에서도 각 레이어 역할을 쉽게 구분합니다."
                                    },
                                ) {
                                    TextInput(
                                        id: active_layer_rename,
                                        label: tr! { "zh-Hans" => "重命名图层", "zh-Hant" => "重新命名圖層", "en" => "Rename Layer", "ja" => "レイヤー名", "ko" => "레이어 이름" },
                                        label_hidden: true,
                                        current: active_layer.name,
                                    ) => app.rename_layer(active_layer.id, active_layer.name)
                                }
                            }
                            }
                        }
                    }
                }

                Divider

                // Independent scrollable full-bleed frameless Reorderable layer list
                ScrollView(indicators: hidden) {
                    Reorderable(
                        id: layer_stack_list,
                        label: tr! { "zh-Hans" => "图层列表", "zh-Hant" => "圖層清單", "en" => "Layer Stack", "ja" => "レイヤー一覧", "ko" => "레이어 목록" },
                        items: app.layers,
                        key: id,
                        move_from: draft.layer_move_from,
                        move_to: draft.layer_move_to,
                    ) |layer| {
                        if layer.id == app.selected_layer_id {
                            Stack(variant: layer_row_active) {
                                Row(gap: 0, align: center) {
                                    Stack(variant: active_accent_line, width: 2, height: 38) {}
                                    layer_row_content(app: app, layer: layer, active: true)
                                }
                            }
                        } else {
                            Stack(variant: layer_row) {
                                layer_row_content(app: app, layer: layer, active: false)
                            }
                        }
                    } => app.reorder_layer(draft.layer_move_from, draft.layer_move_to)
                }

                Divider

                // Fixed 30px bottom bare-icon CRUD bar matching r3/pc.png & r3/ipad.png
                Stack(variant: status_strip, height: 30) {
                    Row(gap: 2, padding_x: 6, padding_y: 0, height: 30, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建图层",
                                "zh-Hant" => "新建圖層",
                                "en" => "New Layer",
                                "ja" => "新規レイヤー",
                                "ko" => "새 레이어"
                            },
                            keys: "cmd+shift+n",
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
                                font_size: 15,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" },
                            ) => app.add_layer()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "复制图层",
                                "zh-Hant" => "複製圖層",
                                "en" => "Duplicate Layer",
                                "ja" => "レイヤーを複製",
                                "ko" => "레이어 복제"
                            },
                            keys: "cmd+j",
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
                                font_size: 15,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" },
                            ) => app.duplicate_layer(app.selected_layer_id)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "向下合并图层",
                                "zh-Hant" => "向下合併圖層",
                                "en" => "Merge Down",
                                "ja" => "下のレイヤーと結合",
                                "ko" => "아래 레이어와 병합"
                            },
                            keys: "cmd+shift+e",
                            detail: tr! {
                                "zh-Hans" => "将当前图层与紧邻的下方图层合并为一层，并保留合成后的像素结果。",
                                "zh-Hant" => "將目前圖層與緊鄰的下方圖層合併為一層，並保留合成後的像素結果。",
                                "en" => "Combine the active layer into the layer directly beneath it while preserving composited pixels.",
                                "ja" => "現在のレイヤーを直下のレイヤーへ統合し、合成結果のピクセルを保持します。",
                                "ko" => "현재 레이어를 바로 아래 레이어와 하나로 합치고 합성된 픽셀 결과를 유지합니다."
                            },
                        ) {
                            IconButton(
                                id: layer_merge_btn,
                                icon: "assets/icons/layer_merge_down.svg",
                                font_size: 15,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下に結合", "ko" => "아래로 병합" },
                            ) => app.merge_layer_down(app.selected_layer_id)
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
                                "zh-Hans" => "用当前前景色填满选区或整张图层，便于快速铺设背景与底色。",
                                "zh-Hant" => "以目前前景色填滿選取範圍或整張圖層，便於快速鋪設背景與底色。",
                                "en" => "Fill the active selection or entire layer with the foreground color for fast flat base fills.",
                                "ja" => "選択範囲またはレイヤー全体を現在の描画色で一括塗りつぶしします。",
                                "ko" => "선택 영역 또는 전체 레이어를 현재 전경색으로 채워 배경과 밑색을 빠르게 깝니다."
                            },
                        ) {
                            IconButton(
                                id: layer_fill_btn,
                                icon: "assets/icons/tool_bucket.svg",
                                font_size: 15,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗る", "ko" => "채우기" },
                            ) => app.fill_layer(app.selected_layer_id)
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
                                "zh-Hans" => "清除当前图层或选区内的全部像素，同时保留该图层与混合设置。",
                                "zh-Hant" => "清除目前圖層或選取範圍內的全部像素，同時保留該圖層與混合設定。",
                                "en" => "Erase all pixels in the selection or layer while keeping the layer and its settings intact.",
                                "ja" => "レイヤー自体や合成設定は残したまま、選択範囲またはレイヤー内のピクセルを消去します。",
                                "ko" => "레이어와 설정은 유지한 채 선택 영역 또는 레이어 안의 모든 픽셀을 지웁니다."
                            },
                        ) {
                            IconButton(
                                id: layer_clear_btn,
                                icon: "assets/icons/layer_clear.svg",
                                font_size: 15,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "清空", "zh-Hant" => "清空", "en" => "Clear", "ja" => "消去", "ko" => "지우기" },
                            ) => app.clear_layer(app.selected_layer_id)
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
                                font_size: 15,
                                height: 26,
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
                            detail: tr! {
                                "zh-Hans" => "移除当前选中的图层；若误删可立即通过撤销操作恢复原状。",
                                "zh-Hant" => "移除目前選中的圖層；若誤刪可立即透過還原操作恢復原狀。",
                                "en" => "Remove the active layer from the stack; accidental deletions can be undone immediately.",
                                "ja" => "選択中のレイヤーを削除します。誤って消しても取り消し操作ですぐ復元できます。",
                                "ko" => "현재 선택한 레이어를 제거합니다. 실수로 지워도 실행 취소로 즉시 복구할 수 있습니다."
                            },
                        ) {
                            IconButton(
                                id: layer_del_btn,
                                icon: "assets/icons/trash.svg",
                                font_size: 15,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "レイヤー削除", "ko" => "레이어 삭제" },
                            ) => app.delete_layer(app.selected_layer_id)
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

/// Single layer row interior: bare visibility icon button, 34×26 thumbnail, frameless plain name trigger,
/// blend mode / clip / lock / text badges, and full context menu.
#[component]
pub fn layer_row_content(app: misarin::Client, layer: LayerSummary, active: bool) -> impl View {
    ui! {
        Row(gap: 6, padding_x: 6, padding_y: 4, align: center) {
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

            Image(
                source: layer.thumbnail_url,
                width: 34,
                height: 26,
                fit: contain,
                corner: 1,
                label: layer.name,
            )

            Column(gap: 1) {
                if active {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "{name}（当前图层）",
                            "zh-Hant" => "{name}（目前圖層）",
                            "en" => "{name} (Active Layer)",
                            "ja" => "{name}（編集中のレイヤー）",
                            "ko" => "{name} (현재 레이어)";
                            name: layer.name
                        },
                        detail: tr! {
                            "zh-Hans" => "当前正在编辑的活动图层；可上下拖动调整层级或右键打开更多操作。",
                            "zh-Hant" => "目前正在編輯的活動圖層；可上下拖曳調整層級或右鍵開啟更多操作。",
                            "en" => "Currently active editing layer; drag to reorder or right-click for layer actions.",
                            "ja" => "現在編集対象のレイヤーです。ドラッグで順序変更、右クリックでメニューを開けます。",
                            "ko" => "현재 편집 중인 레이어입니다. 드래그로 순서를 바꾸거나 우클릭해 추가 메뉴를 엽니다."
                        },
                    ) {
                        Button(
                            id: layer_row_sel_on,
                            label: layer.name,
                            prominence: plain,
                            variant: layer_name_active,
                        ) => app.select_layer(layer.id)
                    }
                } else {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "{name}",
                            "zh-Hant" => "{name}",
                            "en" => "{name}",
                            "ja" => "{name}",
                            "ko" => "{name}";
                            name: layer.name
                        },
                        detail: tr! {
                            "zh-Hans" => "点击切换为当前编辑图层；可上下拖动调整顺序或右键打开图层菜单。",
                            "zh-Hant" => "點擊切換為目前編輯圖層；可上下拖曳調整順序或右鍵開啟圖層選單。",
                            "en" => "Click to select as the active layer; drag to reorder or right-click for layer options.",
                            "ja" => "クリックして編集対象に切り替え、ドラッグで並び替えや右クリックメニューを利用できます。",
                            "ko" => "클릭하여 편집할 레이어로 선택하고, 드래그로 순서 변경이나 우클릭 메뉴를 사용할 수 있습니다."
                        },
                    ) {
                        Button(
                            id: layer_row_sel_off,
                            label: layer.name,
                            prominence: plain,
                            variant: layer_name_idle,
                        ) => app.select_layer(layer.id)
                    }
                }
                Row(gap: 4, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "{mode}", "zh-Hant" => "{mode}", "en" => "{mode}", "ja" => "{mode}", "ko" => "{mode}"; mode: layer.blend_mode },
                        style: caption2,
                        emphasis: secondary,
                        lines: 1,
                    )
                    if layer.clipping_mask {
                        Badge(content: tr! { "zh-Hans" => "剪贴", "zh-Hant" => "剪裁", "en" => "Clip", "ja" => "クリップ", "ko" => "클립" }, tone: neutral)
                    }
                    if layer.locked {
                        Badge(content: tr! { "zh-Hans" => "锁", "zh-Hant" => "鎖", "en" => "Lock", "ja" => "鍵", "ko" => "잠금" }, tone: neutral)
                    }
                    if layer.is_text {
                        Badge(content: tr! { "zh-Hans" => "T", "zh-Hant" => "T", "en" => "T", "ja" => "T", "ko" => "T" }, tone: neutral)
                    }
                }
            }

            Spacer

            ContextMenu {
                MenuItem(id: cm_dup, label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" }) => app.duplicate_layer(layer.id)
                MenuItem(id: cm_merge, label: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下に結合", "ko" => "아래로 병합" }) => app.merge_layer_down(layer.id)
                MenuItem(id: cm_edit_txt, label: tr! { "zh-Hans" => "编辑文本", "zh-Hant" => "編輯文字", "en" => "Edit Text", "ja" => "テキスト編集", "ko" => "텍스트 편집" }, enabled: layer.is_text) => app.edit_text_layer(layer.id)
                MenuItem(id: cm_rast, label: tr! { "zh-Hans" => "栅格化文本", "zh-Hant" => "柵格化文字", "en" => "Rasterize Text", "ja" => "ラスタライズ", "ko" => "래스터화" }, enabled: layer.is_text) => app.rasterize_text_layer(layer.id)
                Divider
                MenuItem(id: cm_fill, label: tr! { "zh-Hans" => "填充前景色", "zh-Hant" => "填滿前景色", "en" => "Fill Primary", "ja" => "描画色で塗る", "ko" => "전경색 채우기" }) => app.fill_layer(layer.id)
                MenuItem(id: cm_clear, label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "消去", "ko" => "지우기" }) => app.clear_layer(layer.id)
                Divider
                MenuItem(id: cm_del, label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "削除", "ko" => "삭제" }, role: destructive) => app.delete_layer(layer.id)
            }
        }
    }
}

/// Floating Reference Image Cards + Minecraft Bedrock 3D Reference Model (42 animations) +
/// Cube 3D Art Text launcher + 1/2/3-Point Perspective Ruler controls.
#[component]
pub fn reference_and_3d_panel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10) {
            if !draft.scrub_perspective_horizon_active {
                Watch(value: app.perspective.horizon_y) => draft.scrub_perspective_horizon.set(app.perspective.horizon_y)
            }
            // 1. Floating Reference Cards
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "参考图", "zh-Hant" => "參考圖", "en" => "Reference", "ja" => "資料", "ko" => "레퍼런스" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "截取画布参考快照",
                        "zh-Hant" => "截取畫布參考快照",
                        "en" => "Capture Canvas Snapshot",
                        "ja" => "キャンバスから参考スナップを作成",
                        "ko" => "캔버스 레퍼런스 스냅샷"
                    },
                    keys: "cmd+shift+r",
                    detail: tr! {
                        "zh-Hans" => "将当前画布画面截取为一张参考图卡片，便于实时对比构图与色调。",
                        "zh-Hant" => "將目前畫布畫面截取為一張參考圖卡片，便於即時對比構圖與色調。",
                        "en" => "Snapshot the current canvas as a reference card to compare framing and color balance.",
                        "ja" => "現在のキャンバス表示を参照カードとして保存し、構図や色味の比較に使えます。",
                        "ko" => "현재 캔버스 화면을 참고 카드로 캡처해 구도와 색감을 실시간으로 비교합니다."
                    },
                ) {
                    Button(
                        id: ref_snap_btn,
                        label: tr! { "zh-Hans" => "快照", "zh-Hant" => "快照", "en" => "Snap", "ja" => "スナップ", "ko" => "스냅" },
                        height: 24,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.add_reference_from_canvas()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "导入参考图",
                        "zh-Hant" => "匯入參考圖",
                        "en" => "Import Reference Image",
                        "ja" => "参照画像を読み込む",
                        "ko" => "레퍼런스 이미지 가져오기"
                    },
                    keys: "cmd+alt+r",
                    detail: tr! {
                        "zh-Hans" => "从本地选择图片添加为参考卡片，用于临摹、配色或造型对照。",
                        "zh-Hant" => "從本機選擇圖片加入為參考卡片，用於臨摹、配色或造型對照。",
                        "en" => "Load a local image as a reference card for color sampling, study, or pose comparison.",
                        "ja" => "ローカルから画像を参照カードとして追加し、配色や構図の確認に活用します。",
                        "ko" => "로컬 이미지를 참고 카드로 불러와 모작, 배색 및 형태 비교에 활용합니다."
                    },
                ) {
                    Button(
                        id: ref_import_btn,
                        label: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "読込", "ko" => "가져오기" },
                        height: 24,
                        pick: draft.ref_image_file,
                        files: "picture",
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => draft.pick_trigger.toggle()
                }
            }

            ForEach(items: app.reference_cards, key: id) |card| {
                Column(gap: 4) {
                    Row(gap: 6, align: center) {
                        Text(content: card.title, style: caption2, lines: 1)
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "参考图取色",
                                "zh-Hant" => "參考圖取色",
                                "en" => "Sample Color from Reference",
                                "ja" => "参照画像からスポイト取色",
                                "ko" => "레퍼런스에서 색 추출"
                            },
                            detail: tr! {
                                "zh-Hans" => "从当前参考卡片采样颜色并设为前景色，方便快速提取参考配色。",
                                "zh-Hant" => "從目前參考卡片取樣顏色並設為前景色，方便快速提取參考配色。",
                                "en" => "Pick a color from this reference card and set it as the active foreground color.",
                                "ja" => "この参照カードから色を採取して描画色へ設定し、配色を素早く取り込みます。",
                                "ko" => "현재 참고 카드에서 색상을 추출해 전경색으로 바로 설정합니다."
                            },
                        ) {
                            Button(
                                id: ref_eyedrop,
                                label: tr! { "zh-Hans" => "取色", "zh-Hant" => "取色", "en" => "Pick", "ja" => "取得", "ko" => "추출" },
                                height: 22,
                                prominence: plain,
                                variant: sharp_toggle_off,
                            ) => app.eyedrop_reference_card(card.id, 0.5, 0.5)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "移除参考图",
                                "zh-Hant" => "移除參考圖",
                                "en" => "Remove Reference Card",
                                "ja" => "参照画像を閉じる",
                                "ko" => "레퍼런스 카드 제거"
                            },
                            detail: tr! {
                                "zh-Hans" => "关闭并移除这张参考图卡片，不会影响磁盘上的原始图片文件。",
                                "zh-Hant" => "關閉並移除這張參考圖卡片，不會影響磁碟上的原始圖片檔案。",
                                "en" => "Close and clear this reference card without modifying the original file on disk.",
                                "ja" => "この参照カードを一覧から取り除きます。元の画像ファイルは削除されません。",
                                "ko" => "디스크의 원본 파일은 유지한 채 이 참고 카드만 목록에서 닫습니다."
                            },
                        ) {
                            IconButton(
                                id: ref_close,
                                icon: "xmark",
                                font_size: 10,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "关闭参考图", "zh-Hant" => "關閉參考圖", "en" => "Close Reference", "ja" => "閉じる", "ko" => "닫기" },
                            ) => app.close_reference_card(card.id)
                        }
                    }
                    Image(
                        source: card.image_url,
                        height: 112,
                        fit: contain,
                        label: card.title,
                    )
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "参考图缩放",
                            "zh-Hant" => "參考圖縮放",
                            "en" => "Reference Card Zoom",
                            "ja" => "参照画像の拡大率",
                            "ko" => "레퍼런스 확대 배율"
                        },
                        detail: tr! {
                            "zh-Hans" => "调节此参考图卡片的预览缩放倍率，便于局部观察细节或全局对照。",
                            "zh-Hant" => "調節此參考圖卡片的預覽縮放倍率，便於局部觀察細節或全局對照。",
                            "en" => "Scale the preview magnification of this reference image for detail or full-view study.",
                            "ja" => "この参照カードのプレビュー倍率を調整し、細部観察と全体確認を切り替えます。",
                            "ko" => "이 참고 이미지 카드의 미리보기 배율을 조절해 세부 묘사나 전체를 비교합니다."
                        },
                    ) {
                        Slider(
                            id: ref_zoom,
                            label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "拡大", "ko" => "확대" },
                            label_hidden: true,
                            current: card.zoom,
                            continuous: true,
                            min: 0.25,
                            max: 8,
                            step: 0.05,
                        ) => app.update_reference_card(card.id, card.pos_x, card.pos_y, card.width, card.height, card.zoom, card.pan_x, card.pan_y)
                    }
                }
            }

            Divider

            // 2. Minecraft Bedrock 3D Reference Model live card
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "Bedrock 3D", "zh-Hant" => "Bedrock 3D", "en" => "Bedrock 3D", "ja" => "Bedrock 3D", "ko" => "Bedrock 3D" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "Bedrock 3D 离线烘焙",
                        "zh-Hant" => "Bedrock 3D 離線烘焙",
                        "en" => "Bedrock 3D Offline Bake",
                        "ja" => "Bedrock 3D オフラインベイク",
                        "ko" => "Bedrock 3D 오프라인 베이크"
                    },
                    detail: tr! {
                        "zh-Hans" => "打开离线烘焙设置，将 3D 参考模型按多视角渲染为参考图或贴图。",
                        "zh-Hant" => "開啟離線烘焙設定，將 3D 參考模型依多視角算繪為參考圖或貼圖。",
                        "en" => "Open offline baking options to render the 3D model into reference views or textures.",
                        "ja" => "3D 参考モデルを複数アングルで書き出すオフラインベイク設定を開きます。",
                        "ko" => "오프라인 베이크 설정을 열어 3D 모델을 다각도 레퍼런스나 텍스처로 렌더링합니다."
                    },
                ) {
                    Button(
                        id: br_open_bake,
                        label: tr! { "zh-Hans" => "烘焙…", "zh-Hant" => "烘焙…", "en" => "Bake…", "ja" => "ベイク…", "ko" => "베이크…" },
                        height: 24,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.open_dialog(DialogKind::BedrockBake)
                }
            }

            Image(
                source: app.bedrock.preview_url,
                height: 136,
                fit: contain,
                label: app.bedrock.model_name,
            )

            Row(gap: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "3D 参考模型",
                        "zh-Hant" => "3D 參考模型",
                        "en" => "3D Reference Model",
                        "ja" => "3D 参考モデル選択",
                        "ko" => "3D 참고 모델 선택"
                    },
                    detail: tr! {
                        "zh-Hans" => "切换内置 Steve、Alex、方块或已导入的 Bedrock 3D 模型。",
                        "zh-Hant" => "切換內建 Steve、Alex、方塊或已匯入的 Bedrock 3D 模型。",
                        "en" => "Switch between built-in Steve, Alex, Cube, or custom imported Bedrock 3D models.",
                        "ja" => "内蔵の Steve・Alex・ブロックモデルや読み込み済み Bedrock モデルを切り替えます。",
                        "ko" => "내장 Steve, Alex, 큐브 모델 또는 가져온 사용자 지정 Bedrock 3D 모델로 전환합니다."
                    },
                ) {
                    Picker(
                        id: br_model_kind,
                        label: tr! { "zh-Hans" => "模型", "zh-Hant" => "模型", "en" => "Model", "ja" => "モデル", "ko" => "모델" },
                        selected: app.bedrock.model_kind,
                        style: menu,
                        label_hidden: true,
                    ) => app.select_bedrock_model(app.bedrock.model_kind)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "3D 视图模式",
                        "zh-Hant" => "3D 檢視模式",
                        "en" => "3D View Mode",
                        "ja" => "3D ビュー形式",
                        "ko" => "3D 보기 모드"
                    },
                    detail: tr! {
                        "zh-Hans" => "在自由单视图与六视图等观察模式间切换，方便对照多角度结构。",
                        "zh-Hant" => "在自由單檢視與六檢視等觀察模式間切換，方便對照多角度結構。",
                        "en" => "Switch between single turntable view and multi-angle orthographic inspection views.",
                        "ja" => "自由回転の単一ビューと六面図などの表示モードを切り替えて立体構造を確認します。",
                        "ko" => "자유 회전 단일 뷰와 6면도 등 다각도 보기 모드를 전환해 구조를 확인합니다."
                    },
                ) {
                    Picker(
                        id: br_view_mode,
                        label: tr! { "zh-Hans" => "视图", "zh-Hant" => "檢視", "en" => "View", "ja" => "ビュー", "ko" => "뷰" },
                        selected: app.bedrock.view_mode,
                        style: menu,
                        label_hidden: true,
                    ) => app.set_bedrock_view_mode(app.bedrock.view_mode)
                }
            }

            Row(gap: 4, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "模型姿态与动画",
                        "zh-Hant" => "模型姿態與動畫",
                        "en" => "Model Pose & Animation",
                        "ja" => "ポーズ・アニメーション",
                        "ko" => "모델 포즈 및 애니메이션"
                    },
                    detail: tr! {
                        "zh-Hans" => "选择预设角色动作或静态姿态，为人物透视与动态构图提供参考。",
                        "zh-Hant" => "選擇預設角色動作或靜態姿態，為人物透視與動態構圖提供參考。",
                        "en" => "Choose a preset pose or motion cycle to guide character perspective and action framing.",
                        "ja" => "プリセットのキャラクター動作やポーズを選び、動きやパースの資料にします。",
                        "ko" => "프리셋 캐릭터 동작이나 정지 포즈를 선택해 투시와 동세 구도에 참고합니다."
                    },
                ) {
                    Picker(
                        id: br_anim_pick,
                        label: tr! { "zh-Hans" => "姿态/动画", "zh-Hant" => "姿態/動畫", "en" => "Pose / Anim", "ja" => "ポーズ/アニメ", "ko" => "포즈/애니" },
                        selected: app.bedrock.active_animation,
                        items: app.bedrock.animations,
                        key: name,
                        item_label: name,
                        style: menu,
                        label_hidden: true,
                    ) => app.select_bedrock_animation(app.bedrock.active_animation)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "播放 / 暂停动画",
                        "zh-Hant" => "播放 / 暫停動畫",
                        "en" => "Play / Pause Animation",
                        "ja" => "アニメーション再生 / 一時停止",
                        "ko" => "애니메이션 재생 / 일시정지"
                    },
                    detail: tr! {
                        "zh-Hans" => "控制当前 3D 模型姿态动画的播放与暂停，便于定格所需动态帧。",
                        "zh-Hant" => "控制目前 3D 模型姿態動畫的播放與暫停，便於定格所需動態影格。",
                        "en" => "Toggle playback of the active 3D animation to freeze the exact pose frame you need.",
                        "ja" => "3D モデルのモーション再生を切り替え、描きたい瞬間で一時停止できます。",
                        "ko" => "현재 3D 모델 애니메이션을 재생하거나 멈춰 원하는 동작 프레임을 고정합니다."
                    },
                ) {
                    IconButton(
                        id: br_play_toggle,
                        icon: "assets/icons/play.svg",
                        font_size: 11,
                        height: 24,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "播放/暂停", "zh-Hant" => "播放/暫停", "en" => "Play / Pause", "ja" => "再生/一時停止", "ko" => "재생/일시정지" },
                    ) => app.set_bedrock_playback(!app.bedrock.playing, app.bedrock.anim_time_sec)
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "导入 Bedrock 模型",
                        "zh-Hant" => "匯入 Bedrock 模型",
                        "en" => "Import Bedrock JSON Model",
                        "ja" => "Bedrock JSON モデルを読込",
                        "ko" => "Bedrock JSON 모델 가져오기"
                    },
                    detail: tr! {
                        "zh-Hans" => "从本地加载自定义 Bedrock JSON 几何模型，用于角色或道具绘画参考。",
                        "zh-Hant" => "從本機載入自訂 Bedrock JSON 幾何模型，用於角色或道具繪畫參考。",
                        "en" => "Load a local Bedrock JSON geometry file as a live 3D reference for characters or props.",
                        "ja" => "ローカルの Bedrock JSON ジオメトリを読み込み、キャラや小物の立体資料にします。",
                        "ko" => "로컬 Bedrock JSON 지오메트리 모델을 불러와 캐릭터·소품 드로잉에 참고합니다."
                    },
                ) {
                    IconButton(
                        id: br_import_json,
                        icon: "assets/icons/folder.svg",
                        font_size: 11,
                        height: 24,
                        pick: draft.bedrock_json_file,
                        files: ".json",
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "导入 JSON", "zh-Hant" => "匯入 JSON", "en" => "Import JSON", "ja" => "JSON 読込", "ko" => "JSON 가져오기" },
                    ) => draft.pick_trigger.toggle()
                }
            }

            if app.bedrock.playing {
                Timer(interval: 0.05, enabled: app.bedrock.playing) => app.step_bedrock_animation(0.05)
            }

            Column(gap: 4) {
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "偏航", "zh-Hant" => "偏航", "en" => "Yaw", "ja" => "Yaw", "ko" => "Yaw" }, style: caption2, emphasis: secondary)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "模型水平偏航 (Yaw)",
                            "zh-Hant" => "模型水平偏航 (Yaw)",
                            "en" => "Model Horizontal Yaw",
                            "ja" => "モデル水平回転 (Yaw)",
                            "ko" => "모델 수평 회전 (Yaw)"
                        },
                        detail: tr! {
                            "zh-Hans" => "在 -180° 至 180° 间水平旋转 3D 参考模型视角，观察各侧面轮廓。",
                            "zh-Hant" => "在 -180° 至 180° 間水平旋轉 3D 參考模型視角，觀察各側面輪廓。",
                            "en" => "Rotate the 3D reference camera horizontally from -180° to 180° to inspect every side.",
                            "ja" => "-180°〜180° の範囲で 3D モデルの水平アングルを回転して側面を確認します。",
                            "ko" => "-180°에서 180°까지 3D 참고 모델 시점을 수평 회전해 각 측면 윤곽을 봅니다."
                        },
                    ) {
                        Slider(
                            id: br_yaw,
                            label: tr! { "zh-Hans" => "偏航", "zh-Hant" => "偏航", "en" => "Yaw", "ja" => "Yaw", "ko" => "Yaw" },
                            label_hidden: true,
                            current: app.bedrock.yaw_deg,
                            continuous: true,
                            min: -180,
                            max: 180,
                            step: 1,
                        ) => app.set_bedrock_camera(app.bedrock.yaw_deg, app.bedrock.pitch_deg, app.bedrock.zoom)
                    }
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Pitch", "ja" => "Pitch", "ko" => "Pitch" }, style: caption2, emphasis: secondary)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "模型俯仰角度 (Pitch)",
                            "zh-Hant" => "模型俯仰角度 (Pitch)",
                            "en" => "Model Camera Pitch",
                            "ja" => "モデル俯仰角 (Pitch)",
                            "ko" => "모델 상하 각도 (Pitch)"
                        },
                        detail: tr! {
                            "zh-Hans" => "在 -89° 至 89° 间上下倾斜视角，模拟仰视或俯视透视构图。",
                            "zh-Hant" => "在 -89° 至 89° 間上下傾斜視角，模擬仰視或俯視透視構圖。",
                            "en" => "Tilt the 3D camera between -89° and 89° to preview low-angle or bird's-eye views.",
                            "ja" => "-89°〜89° で視点を上下に傾け、アオリや俯瞰の構図を確認します。",
                            "ko" => "-89°에서 89° 사이로 시점을 기울여 로우 앵글이나 하이 앵글 투시를 확인합니다."
                        },
                    ) {
                        Slider(
                            id: br_pitch,
                            label: tr! { "zh-Hans" => "俯仰", "zh-Hant" => "俯仰", "en" => "Pitch", "ja" => "Pitch", "ko" => "Pitch" },
                            label_hidden: true,
                            current: app.bedrock.pitch_deg,
                            continuous: true,
                            min: -89,
                            max: 89,
                            step: 1,
                        ) => app.set_bedrock_camera(app.bedrock.yaw_deg, app.bedrock.pitch_deg, app.bedrock.zoom)
                    }
                }
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "Zoom", "ko" => "Zoom" }, style: caption2, emphasis: secondary)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "模型视图缩放",
                            "zh-Hant" => "模型檢視縮放",
                            "en" => "Model Camera Zoom",
                            "ja" => "モデル表示拡大率",
                            "ko" => "모델 시점 확대"
                        },
                        detail: tr! {
                            "zh-Hans" => "拉近或推远 3D 参考模型镜头距离，便于查看整体比例或局部细节。",
                            "zh-Hant" => "拉近或推遠 3D 參考模型鏡頭距離，便於檢視整體比例或局部細節。",
                            "en" => "Move the 3D reference camera closer or farther to inspect full proportions or details.",
                            "ja" => "3D 参考モデルのカメラ距離を調整し、全体バランスや細部を確認します。",
                            "ko" => "3D 참고 모델 카메라 거리를 조절해 전체 비율이나 세부 구조를 살펴봅니다."
                        },
                    ) {
                        Slider(
                            id: br_zoom,
                            label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Zoom", "ja" => "Zoom", "ko" => "Zoom" },
                            label_hidden: true,
                            current: app.bedrock.zoom,
                            continuous: true,
                            min: 0.3,
                            max: 4,
                            step: 0.05,
                        ) => app.set_bedrock_camera(app.bedrock.yaw_deg, app.bedrock.pitch_deg, app.bedrock.zoom)
                    }
                }
            }

            Tooltip(
                content: tr! {
                    "zh-Hans" => "立体 3D 艺术字生成器",
                    "zh-Hant" => "立體 3D 藝術字產生器",
                    "en" => "Cube 3D Art Text Generator",
                    "ja" => "立体 3D アートテキスト生成",
                    "ko" => "입체 3D 아트 텍스트 생성기"
                },
                detail: tr! {
                    "zh-Hans" => "打开立体方块字编辑器，生成带透视与光影的 3D 艺术字图层。",
                    "zh-Hant" => "開啟立體方塊字編輯器，產生帶透視與光影的 3D 藝術字圖層。",
                    "en" => "Open the 3D block lettering workshop to render perspective shaded title layers.",
                    "ja" => "立体ブロック文字エディタを開き、パースと陰影付きの 3D タイトル層を作成します。",
                    "ko" => "입체 블록 글자 편집기를 열어 투시와 음영이 적용된 3D 타이틀 레이어를 만듭니다."
                },
            ) {
                Button(
                    id: br_open_cube3d,
                    label: tr! { "zh-Hans" => "3D 艺术字生成器…", "zh-Hant" => "3D 藝術字產生器…", "en" => "Cube 3D Text…", "ja" => "3D テキスト…", "ko" => "3D 아트 텍스트…" },
                    width: fill,
                    variant: sharp_btn,
                ) => app.open_dialog(DialogKind::Cube3dText)
            }

            Divider

            // 3. 1/2/3-Point Perspective Ruler Controls
            Row(gap: 4, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "透视尺", "zh-Hant" => "透視尺", "en" => "Perspective", "ja" => "パース定規", "ko" => "투시 자" },
                    style: caption,
                    bold: true,
                    lines: 1,
                )
                Spacer
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "显示透视辅助线",
                        "zh-Hant" => "顯示透視輔助線",
                        "en" => "Show Perspective Guides",
                        "ja" => "パース補助線を表示",
                        "ko" => "투시 안내선 표시"
                    },
                    detail: tr! {
                        "zh-Hans" => "在画布上开启或隐藏透视网格线，配合透视画笔可自动吸附绘制。",
                        "zh-Hant" => "在畫布上開啟或隱藏透視格線，配合透視畫筆可自動吸附繪製。",
                        "en" => "Toggle perspective guide lines on the canvas for snapping strokes with the Perspective Pen.",
                        "ja" => "キャンバス上のパースガイド線を切り替え、パースペンでの自動スナップ描画に使います。",
                        "ko" => "캔버스에 투시 안내선을 표시하거나 숨기며, 투시 펜과 함께 자동 스냅 드로잉에 사용합니다."
                    },
                ) {
                    Switch(
                        id: persp_vis,
                        label: tr! { "zh-Hans" => "显示", "zh-Hant" => "顯示", "en" => "Show", "ja" => "表示", "ko" => "표시" },
                        checked: app.perspective.visible,
                        style: checkbox,
                    ) => app.toggle_perspective_visible()
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "复位透视尺",
                        "zh-Hant" => "重設透視尺",
                        "en" => "Reset Perspective Ruler",
                        "ja" => "パース定規をリセット",
                        "ko" => "투시 자 초기화"
                    },
                    detail: tr! {
                        "zh-Hans" => "将透视尺的所有灭点与地平线位置恢复为默认居中布局。",
                        "zh-Hant" => "將透視尺的所有滅點與地平線位置恢復為預設置中佈局。",
                        "en" => "Restore all vanishing points and the horizon line back to their default centered positions.",
                        "ja" => "すべての消失点と地平線の位置を初期の中央配置へ戻します。",
                        "ko" => "모든 소실점과 지평선 위치를 기본 중앙 배치로 되돌립니다."
                    },
                ) {
                    Button(
                        id: persp_rst,
                        label: tr! { "zh-Hans" => "复位", "zh-Hant" => "重設", "en" => "Reset", "ja" => "リセット", "ko" => "초기화" },
                        height: 22,
                        prominence: plain,
                        variant: sharp_toggle_off,
                    ) => app.reset_perspective()
                }
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "透视尺模式",
                    "zh-Hant" => "透視尺模式",
                    "en" => "Perspective Mode",
                    "ja" => "パース定規モード",
                    "ko" => "투시 자 모드"
                },
                detail: tr! {
                    "zh-Hans" => "切换关闭、一点、两点或三点透视辅助线，辅助建筑与场景构图。",
                    "zh-Hant" => "切換關閉、一點、兩點或三點透視輔助線，輔助建築與場景構圖。",
                    "en" => "Switch between Off, 1-point, 2-point, and 3-point perspective guides for scene layout.",
                    "ja" => "オフ・1点・2点・3点透視を切り替えて背景や建築の構図を補助します。",
                    "ko" => "끄기, 1점, 2점, 3점 투시 안내선을 전환해 건축과 배경 구도를 보조합니다."
                },
            ) {
                Picker(
                    id: persp_mode_panel,
                    label: tr! { "zh-Hans" => "透视模式", "zh-Hant" => "透視模式", "en" => "Mode", "ja" => "モード", "ko" => "모드" },
                    selected: app.perspective.mode,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_perspective_mode(app.perspective.mode)
            }
            if app.perspective.mode != PerspectiveMode::Off {
                Row(gap: 6, align: center) {
                    Text(content: tr! { "zh-Hans" => "地平线", "zh-Hant" => "地平線", "en" => "Horizon", "ja" => "地平線", "ko" => "지평선" }, style: caption2, emphasis: secondary)
                    Spacer
                    Stack(width: 112, height: 26) {
                        if draft.scrub_perspective_horizon_active {
                            Stack(variant: scrub_box_active, width: 112, height: 26) {}
                        } else {
                            Stack(variant: scrub_box, width: 112, height: 26) {}
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "地平线高度",
                                "zh-Hant" => "地平線高度",
                                "en" => "Horizon Line Height",
                                "ja" => "地平線の高さ",
                                "ko" => "지평선 높이"
                            },
                            detail: tr! {
                                "zh-Hans" => "上下移动透视尺的视平线位置，快速调整场景的平视、俯视或仰视视角。",
                                "zh-Hant" => "上下移動透視尺的視平線位置，快速調整場景的平視、俯視或仰視視角。",
                                "en" => "Raise or lower the eye-level horizon line to adjust flat, high-angle, or low-angle perspective.",
                                "ja" => "アイレベル（地平線）を上下に移動し、平視・俯瞰・アオリの視点を調整します。",
                                "ko" => "투시 자의 눈높이 지평선을 위아래로 이동해 평시·부감·앙각 시점을 조절합니다."
                            },
                        ) {
                            Swipe(
                                id: persp_horizon,
                                label: tr! { "zh-Hans" => "地平线", "zh-Hant" => "地平線", "en" => "Horizon", "ja" => "地平線", "ko" => "지평선" },
                                value: draft.scrub_perspective_horizon,
                                min: 0,
                                max: 1,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_perspective_horizon_active,
                            ) {
                                OnCommit => app.commit_perspective_horizon(draft.scrub_perspective_horizon)
                                Row(gap: 4, padding_x: 8, padding_y: 0, width: 112, height: 26, align: center) {
                                    Progress(value: draft.scrub_perspective_horizon)
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "{v}",
                                            "zh-Hant" => "{v}",
                                            "en" => "{v}",
                                            "ja" => "{v}",
                                            "ko" => "{v}";
                                            v: app.perspective.horizon_y
                                        },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                            } => app.preview_perspective_horizon(draft.scrub_perspective_horizon)
                        }
                    }
                }
            }
        }
    }
}
