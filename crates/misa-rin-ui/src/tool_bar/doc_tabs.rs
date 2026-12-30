//! Precision scrub tick tracks and desktop/tablet multi-document tab strips.

use super::{
    view_inspection_bay, view_inspection_bay_compact, view_inspection_bay_compact_props,
    view_inspection_bay_props,
};
use crate::AppWindows;
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{self, DialogKind, TouchActionBarMode, WorkspaceLayout};

/// Pure-Bern precision scale track (102×6) for normalized `f64` position (`0.0..=100.0`).
/// Zero arithmetic: `pos` maps directly to fill width (`width: pos`) and 2px needle (`x: pos`).
#[component]
pub fn scrub_tick_track(pos: f64) -> impl View {
    ui! {
        Stack(width: 102, height: 6) {
            Canvas(width: 102, height: 6) {
                Shape(kind: rect, fill: surface.canvas)
                Shape(kind: rect, x: 0, y: 0, width: 102, height: 1, fill: control.border, opacity: 0.45)
                Shape(kind: rect, x: 10, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
                Shape(kind: rect, x: 20, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 30, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
                Shape(kind: rect, x: 40, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 50, y: 1, width: 1, height: 5, fill: text.secondary, opacity: 0.9)
                Shape(kind: rect, x: 60, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 70, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
                Shape(kind: rect, x: 80, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 90, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
            }
            Positioned(x: 0, y: 1, width: pos, height: 5) {
                Canvas {
                    Shape(kind: rect, fill: text.secondary, fade: left)
                }
            }
            Positioned(x: pos, y: 0, width: 2, height: 6) {
                Canvas {
                    Shape(kind: rect, fill: accent)
                }
            }
        }
    }
}

/// Pure-Bern precision scale track (102×6) for integer percentage position (`0..=100`).
#[component]
pub fn scrub_tick_track_int(pos: i64) -> impl View {
    ui! {
        Stack(width: 102, height: 6) {
            Canvas(width: 102, height: 6) {
                Shape(kind: rect, fill: surface.canvas)
                Shape(kind: rect, x: 0, y: 0, width: 102, height: 1, fill: control.border, opacity: 0.45)
                Shape(kind: rect, x: 10, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
                Shape(kind: rect, x: 20, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 30, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
                Shape(kind: rect, x: 40, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 50, y: 1, width: 1, height: 5, fill: text.secondary, opacity: 0.9)
                Shape(kind: rect, x: 60, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 70, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
                Shape(kind: rect, x: 80, y: 2, width: 1, height: 4, fill: control.border, opacity: 0.85)
                Shape(kind: rect, x: 90, y: 3, width: 1, height: 3, fill: control.border, opacity: 0.65)
            }
            Positioned(x: 0, y: 1, width: pos, height: 5) {
                Canvas {
                    Shape(kind: rect, fill: text.secondary, fade: left)
                }
            }
            Positioned(x: pos, y: 0, width: 2, height: 6) {
                Canvas {
                    Shape(kind: rect, fill: accent)
                }
            }
        }
    }
}

/// Shared document tab items (`{name}  {z}%` + dirty dot + `×`) and trailing `+` button.
#[component]
pub fn document_tab_items(app: misarin::Client, tab_height: f64) -> impl View {
    ui! {
        Row(gap: 0, height: tab_height, align: center) {
            ForEach(items: app.tabs, key: id) |tab| {
                if tab.active {
                    Stack(variant: doc_tab_active, height: tab_height) {
                        Row(gap: 4, padding_x: 10, padding_y: 0, height: tab_height, align: center) {
                            if tab.dirty {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "当前文档（未保存）",
                                        "zh-Hant" => "目前文件（未儲存）",
                                        "en" => "Active Document (Unsaved)",
                                        "ja" => "現在のドキュメント（未保存）",
                                        "ko" => "현재 문서(저장 안 됨)",
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "正在编辑此画布并显示当前缩放比例，圆点表示存在未保存的修改。",
                                        "zh-Hant" => "正在編輯此畫布並顯示目前縮放比例，圓點表示尚有未儲存的修改。",
                                        "en" => "Currently editing this canvas with zoom readout; the dot marks unsaved changes.",
                                        "ja" => "編集中のキャンバスと表示倍率を示します。丸印は未保存の変更がある状態です。",
                                        "ko" => "편집 중인 캔버스와 확대 배율을 표시하며, 점은 저장되지 않은 변경을 뜻합니다.",
                                    },
                                ) {
                                    Button(
                                        id: tab_select_active_dirty,
                                        label: tr! {
                                            "zh-Hans" => "• {name}  {z}%",
                                            "zh-Hant" => "• {name}  {z}%",
                                            "en" => "• {name}  {z}%",
                                            "ja" => "• {name}  {z}%",
                                            "ko" => "• {name}  {z}%";
                                            name: tab.title,
                                            z: app.view.zoom_pct
                                        },
                                        height: 24,
                                        variant: sharp_tab_active,
                                    ) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "• {name}  {z}%",
                                                "zh-Hant" => "• {name}  {z}%",
                                                "en" => "• {name}  {z}%",
                                                "ja" => "• {name}  {z}%",
                                                "ko" => "• {name}  {z}%";
                                                name: tab.title,
                                                z: app.view.zoom_pct
                                            },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => app.switch_tab(tab.id)
                                }
                            } else {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "当前文档",
                                        "zh-Hant" => "目前文件",
                                        "en" => "Active Document",
                                        "ja" => "現在のドキュメント",
                                        "ko" => "현재 문서",
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "正在编辑此画布，显示文档名称与当前视图缩放比例。",
                                        "zh-Hant" => "正在編輯此畫布，顯示文件名稱與目前檢視縮放比例。",
                                        "en" => "Currently editing this canvas, showing its title and current view zoom.",
                                        "ja" => "現在編集中のキャンバスです。ドキュメント名と表示倍率を確認できます。",
                                        "ko" => "현재 편집 중인 캔버스이며 문서 이름과 현재 보기 배율을 표시합니다.",
                                    },
                                ) {
                                    Button(
                                        id: tab_select_active_clean,
                                        label: tr! {
                                            "zh-Hans" => "{name}  {z}%",
                                            "zh-Hant" => "{name}  {z}%",
                                            "en" => "{name}  {z}%",
                                            "ja" => "{name}  {z}%",
                                            "ko" => "{name}  {z}%";
                                            name: tab.title,
                                            z: app.view.zoom_pct
                                        },
                                        height: 24,
                                        variant: sharp_tab_active,
                                    ) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{name}  {z}%",
                                                "zh-Hant" => "{name}  {z}%",
                                                "en" => "{name}  {z}%",
                                                "ja" => "{name}  {z}%",
                                                "ko" => "{name}  {z}%";
                                                name: tab.title,
                                                z: app.view.zoom_pct
                                            },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => app.switch_tab(tab.id)
                                }
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "关闭标签",
                                    "zh-Hant" => "關閉分頁",
                                    "en" => "Close Tab",
                                    "ja" => "タブを閉じる",
                                    "ko" => "탭 닫기",
                                },
                                keys: app.keymap.mb_close_tab,
                                detail: tr! {
                                    "zh-Hans" => "关闭当前画布文档，若有未保存修改将先提示确认。",
                                    "zh-Hant" => "關閉目前畫布文件，若有未儲存修改將先提示確認。",
                                    "en" => "Close the active canvas document; prompts first if there are unsaved changes.",
                                    "ja" => "現在のキャンバスを閉じます。未保存の変更がある場合は確認が表示されます。",
                                    "ko" => "현재 캔버스 문서를 닫습니다. 저장되지 않은 변경이 있으면 먼저 확인합니다.",
                                },
                            ) {
                                IconButton(
                                    id: tab_close_active,
                                    icon: "xmark",
                                    font_size: 10,
                                    height: 20,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! {
                                        "zh-Hans" => "关闭标签",
                                        "zh-Hant" => "關閉分頁",
                                        "en" => "Close Tab",
                                        "ja" => "タブを閉じる",
                                        "ko" => "탭 닫기"
                                    },
                                ) => app.close_tab(tab.id)
                            }
                        }
                    }
                } else {
                    Stack(variant: doc_tab_idle, height: tab_height) {
                        Row(gap: 4, padding_x: 10, padding_y: 0, height: tab_height, align: center) {
                            if tab.dirty {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "切换文档（未保存）",
                                        "zh-Hant" => "切換文件（未儲存）",
                                        "en" => "Switch Document (Unsaved)",
                                        "ja" => "ドキュメントを切替（未保存）",
                                        "ko" => "문서 전환(저장 안 됨)",
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "点击切换到此画布继续编辑，圆点表示存在未保存的修改。",
                                        "zh-Hant" => "點擊切換到此畫布繼續編輯，圓點表示尚有未儲存的修改。",
                                        "en" => "Click to switch to this canvas; the dot indicates unsaved changes.",
                                        "ja" => "クリックでこのキャンバスへ切り替えます。丸印は未保存の変更がある状態です。",
                                        "ko" => "클릭하여 이 캔버스로 전환합니다. 점은 저장되지 않은 변경을 뜻합니다.",
                                    },
                                ) {
                                    Button(
                                        id: tab_select_idle_dirty,
                                        label: tr! {
                                            "zh-Hans" => "• {name}",
                                            "zh-Hant" => "• {name}",
                                            "en" => "• {name}",
                                            "ja" => "• {name}",
                                            "ko" => "• {name}";
                                            name: tab.title
                                        },
                                        height: 24,
                                        variant: sharp_tab,
                                    ) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "• {name}",
                                                "zh-Hant" => "• {name}",
                                                "en" => "• {name}",
                                                "ja" => "• {name}",
                                                "ko" => "• {name}";
                                                name: tab.title
                                            },
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => app.switch_tab(tab.id)
                                }
                            } else {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "切换文档",
                                        "zh-Hant" => "切換文件",
                                        "en" => "Switch Document",
                                        "ja" => "ドキュメントを切替",
                                        "ko" => "문서 전환",
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "点击切换到此画布继续编辑，支持多文档并行创作。",
                                        "zh-Hant" => "點擊切換到此畫布繼續編輯，支援多文件並行創作。",
                                        "en" => "Click to switch to this canvas for editing across multiple open documents.",
                                        "ja" => "クリックでこのキャンバスに切り替えて編集を続けます。",
                                        "ko" => "클릭하여 이 캔버스로 전환하고 여러 문서를 오가며 작업합니다.",
                                    },
                                ) {
                                    Button(
                                        id: tab_select_idle_clean,
                                        label: tab.title,
                                        height: 24,
                                        variant: sharp_tab,
                                    ) {
                                        Text(
                                            content: tab.title,
                                            font_size: 12,
                                            lines: 1,
                                        )
                                    } => app.switch_tab(tab.id)
                                }
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "关闭标签",
                                    "zh-Hant" => "關閉分頁",
                                    "en" => "Close Tab",
                                    "ja" => "タブを閉じる",
                                    "ko" => "탭 닫기",
                                },
                                detail: tr! {
                                    "zh-Hans" => "关闭此画布标签页，若有未保存修改将先提示确认。",
                                    "zh-Hant" => "關閉此畫布分頁，若有未儲存修改將先提示確認。",
                                    "en" => "Close this canvas tab; prompts first if there are unsaved changes.",
                                    "ja" => "このキャンバスタブを閉じます。未保存の変更がある場合は確認が表示されます。",
                                    "ko" => "이 캔버스 탭을 닫습니다. 저장되지 않은 변경이 있으면 먼저 확인합니다.",
                                },
                            ) {
                                IconButton(
                                    id: tab_close_idle,
                                    icon: "xmark",
                                    font_size: 10,
                                    height: 20,
                                    prominence: plain,
                                    variant: sharp_tool,
                                    label: tr! {
                                        "zh-Hans" => "关闭标签",
                                        "zh-Hant" => "關閉分頁",
                                        "en" => "Close Tab",
                                        "ja" => "タブを閉じる",
                                        "ko" => "탭 닫기"
                                    },
                                ) => app.close_tab(tab.id)
                            }
                        }
                    }
                }
                Divider
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "新建画布",
                    "zh-Hant" => "新建畫布",
                    "en" => "New Canvas",
                    "ja" => "新規キャンバス",
                    "ko" => "새 캔버스",
                },
                keys: app.keymap.mb_new,
                detail: tr! {
                    "zh-Hans" => "打开新建画布设置，自定义尺寸、背景色与工作预设。",
                    "zh-Hant" => "開啟新建畫布設定，自訂尺寸、背景色與工作預設。",
                    "en" => "Open canvas creation settings to customize size, background, and presets.",
                    "ja" => "サイズ・背景色・プリセットを指定して新しいキャンバスを作成します。",
                    "ko" => "크기, 배경색, 작업 프리셋을 지정해 새 캔버스를 만듭니다.",
                },
            ) {
                IconButton(
                    id: tab_new_canvas,
                    icon: "plus",
                    font_size: 12,
                    height: 24,
                    prominence: plain,
                    variant: sharp_tool,
                    label: tr! {
                        "zh-Hans" => "新建画布",
                        "zh-Hant" => "新建畫布",
                        "en" => "New Canvas",
                        "ja" => "新規キャンバス",
                        "ko" => "새 캔버스"
                    },
                ) => app.open_dialog(DialogKind::NewCanvas)
            }
        }
    }
}

/// Shared right-side document-level global actions: Undo / Redo | Save | Export.
#[component]
pub fn document_global_actions(app: misarin::Client, bar_height: f64) -> impl View {
    ui! {
        Row(gap: 4, padding_x: 10, padding_y: 0, height: bar_height, align: center) {
            Tooltip(
                content: tr! {
                    "zh-Hans" => "撤销",
                    "zh-Hant" => "還原",
                    "en" => "Undo",
                    "ja" => "取り消す",
                    "ko" => "실행 취소",
                },
                keys: "cmd+z",
                detail: tr! {
                    "zh-Hans" => "撤销上一步画布绘制、填充或图层修改操作。",
                    "zh-Hant" => "還原上一步畫布繪製、填色或圖層修改操作。",
                    "en" => "Revert the most recent stroke, fill, or layer edit on the canvas.",
                    "ja" => "直前の描画・塗りつぶし・レイヤー操作を一段階元に戻します。",
                    "ko" => "직전의 그리기, 채우기 또는 레이어 편집 작업을 되돌립니다.",
                },
            ) {
                Button(
                    id: doc_undo,
                    label: tr! { "zh-Hans" => "撤销", "zh-Hant" => "還原", "en" => "Undo", "ja" => "取り消す", "ko" => "실행 취소" },
                    height: 24,
                    enabled: app.can_undo,
                    repeat: window.touch || app.touch_assist.bar_mode == TouchActionBarMode::Always,
                    variant: topbar_doc_action,
                ) {
                    Label(
                        title: tr! { "zh-Hans" => "撤销", "zh-Hant" => "還原", "en" => "Undo", "ja" => "取り消す", "ko" => "실행 취소" },
                        icon: "assets/icons/undo.svg",
                        font_size: 12,
                    )
                } => app.undo()
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "重做",
                    "zh-Hant" => "重做",
                    "en" => "Redo",
                    "ja" => "やり直す",
                    "ko" => "다시 실행",
                },
                keys: "cmd+shift+z",
                detail: tr! {
                    "zh-Hans" => "恢复刚刚撤销的操作，前进到下一步历史记录。",
                    "zh-Hant" => "恢復剛剛還原的操作，前進到下一步歷史紀錄。",
                    "en" => "Reapply the previously undone edit and step forward in history.",
                    "ja" => "直前に取り消した操作をやり直し、履歴を一段階進めます。",
                    "ko" => "방금 취소한 작업을 다시 적용하여 기록을 한 단계 진행합니다.",
                },
            ) {
                Button(
                    id: doc_redo,
                    label: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直す", "ko" => "다시 실행" },
                    height: 24,
                    enabled: app.can_redo,
                    repeat: window.touch || app.touch_assist.bar_mode == TouchActionBarMode::Always,
                    variant: topbar_doc_action,
                ) {
                    Label(
                        title: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直す", "ko" => "다시 실행" },
                        icon: "assets/icons/redo.svg",
                        font_size: 12,
                    )
                } => app.redo()
            }
            if app.features.plugins {
                Divider
                Button(
                    id: doc_plugins,
                    label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" },
                    height: 24,
                    variant: topbar_doc_action,
                ) {
                    Label(
                        title: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" },
                        icon: "assets/icons/plugin.svg",
                        font_size: 12,
                    )
                } => app.open_dialog(DialogKind::PluginManager)
            }
            Divider
            Tooltip(
                content: tr! {
                    "zh-Hans" => "保存工程 (.rin)",
                    "zh-Hant" => "儲存專案 (.rin)",
                    "en" => "Save Project (.rin)",
                    "ja" => "プロジェクトを保存 (.rin)",
                    "ko" => "프로젝트 저장 (.rin)",
                },
                keys: app.keymap.mb_save,
                detail: tr! {
                    "zh-Hans" => "将当前画布与完整图层结构保存为 .rin 工程文件。",
                    "zh-Hant" => "將目前畫布與完整圖層結構儲存為 .rin 專案檔。",
                    "en" => "Save the current canvas and full layer stack to a .rin project file.",
                    "ja" => "現在のキャンバスとレイヤー構造を .rin プロジェクトファイルに保存します。",
                    "ko" => "현재 캔버스와 전체 레이어 구조를 .rin 프로젝트 파일로 저장합니다.",
                },
            ) {
                Button(
                    id: doc_save,
                    label: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                    height: 24,
                    variant: topbar_doc_action,
                ) {
                    Label(
                        title: tr! { "zh-Hans" => "保存", "zh-Hant" => "儲存", "en" => "Save", "ja" => "保存", "ko" => "저장" },
                        icon: "assets/icons/save_disk.svg",
                        font_size: 12,
                    )
                } => app.save_project()
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "导出作品",
                    "zh-Hant" => "匯出作品",
                    "en" => "Export Artwork",
                    "ja" => "作品を書き出す",
                    "ko" => "작품 내보내기",
                },
                keys: app.keymap.mb_export,
                detail: tr! {
                    "zh-Hans" => "打开导出设置，输出 PNG、WebP 位图或矢量 SVG 成品。",
                    "zh-Hant" => "開啟匯出設定，輸出 PNG、WebP 點陣圖或向量 SVG 成品。",
                    "en" => "Open export settings to save PNG, WebP raster images, or vector SVG.",
                    "ja" => "書き出し設定を開き、PNG・WebP 画像またはベクター SVG として出力します。",
                    "ko" => "내보내기 설정을 열어 PNG, WebP 비트맵 또는 벡터 SVG로 출력합니다.",
                },
            ) {
                Button(
                    id: tab_export,
                    label: tr! {
                        "zh-Hans" => "导出",
                        "zh-Hant" => "匯出",
                        "en" => "Export",
                        "ja" => "書き出し",
                        "ko" => "내보내기"
                    },
                    height: 24,
                    variant: export_sharp,
                ) {
                    Label(
                        title: tr! {
                            "zh-Hans" => "导出",
                            "zh-Hant" => "匯出",
                            "en" => "Export",
                            "ja" => "書き出し",
                            "ko" => "내보내기"
                        },
                        icon: "assets/icons/export.svg",
                        font_size: 12,
                    )
                } => app.open_dialog(DialogKind::Export)
            }
        }
    }
}

/// A unified Windows menu is inside the title bar and disappears in fullscreen.
/// Keep the way back in the document strip, reachable with just the pen.
#[component]
pub fn exit_fullscreen_button(windows: AppWindows) -> impl View {
    ui! {
        Button(
            id: exit_fullscreen,
            label: tr! {
                "zh-Hans" => "退出全屏",
                "zh-Hant" => "退出全螢幕",
                "en" => "Exit Fullscreen",
                "ja" => "フルスクリーンを終了",
                "ko" => "전체 화면 종료"
            },
            height: 24,
            prominence: plain,
            variant: topbar_doc_action,
        ) => windows.main.toggle_fullscreen()
    }
}

/// Touch-friendly top-right command search & right-inspector fold actions shown on
/// expanded/landscape touch workspaces (matching the portrait tablet top bar).
#[component]
pub fn desktop_touch_top_actions(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 6, padding_x: 8, padding_y: 0, height: 42, align: center) {
            Tooltip(
                content: tr! {
                    "zh-Hans" => "命令搜索面板",
                    "zh-Hant" => "命令搜尋面板",
                    "en" => "Command Palette",
                    "ja" => "コマンド検索パネル",
                    "ko" => "명령 검색 패널"
                },
                keys: app.keymap.mb_cmd_pal,
                detail: tr! {
                    "zh-Hans" => "快速检索并执行绘图工具、滤镜、图层与视图等各项命令。",
                    "zh-Hant" => "快速檢索並執行繪圖工具、濾鏡、圖層與檢視等各項命令。",
                    "en" => "Quickly search and run tools, filters, layer actions, and view commands.",
                    "ja" => "ツール・フィルター・レイヤー操作・表示コマンドを素早く検索して実行します。",
                    "ko" => "그리기 도구, 필터, 레이어 작업 및 보기 명령을 빠르게 검색해 실행합니다."
                },
            ) {
                IconButton(
                    id: desktop_touch_cmd_search,
                    icon: "assets/icons/search.svg",
                    font_size: 18,
                    height: 38,
                    prominence: plain,
                    variant: touch_top_tool,
                    label: tr! { "zh-Hans" => "命令搜索", "zh-Hant" => "命令搜尋", "en" => "Commands", "ja" => "コマンド", "ko" => "명령 검색" },
                ) => draft.command_palette_open.set(true)
            }
            if app.panels.right_panel_open {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "隐藏右侧检查器",
                        "zh-Hant" => "隱藏右側檢查器",
                        "en" => "Hide Right Inspector",
                        "ja" => "右インスペクタを隠す",
                        "ko" => "오른쪽 패널 숨기기"
                    },
                    detail: tr! {
                        "zh-Hans" => "收起右侧停靠的图层、色轮与参考面板，扩大画布绘画区域。",
                        "zh-Hant" => "收合右側停靠的圖層、色輪與參考面板，擴大畫布繪畫區域。",
                        "en" => "Collapse the docked layers, color, and reference panel to maximize canvas space.",
                        "ja" => "右側のレイヤー・カラー・資料ドックを折りたたんでキャンバス領域を広げます。",
                        "ko" => "오른쪽 레이어·색상·레퍼런스 패널을 접어 캔버스 작업 공간을 넓힙니다."
                    },
                ) {
                    IconButton(
                        id: desktop_touch_toggle_inspector_on,
                        icon: "assets/icons/sidebar_right.svg",
                        font_size: 18,
                        height: 38,
                        variant: touch_top_tool_active,
                        label: tr! { "zh-Hans" => "隐藏侧栏", "zh-Hant" => "隱藏側欄", "en" => "Hide Inspector", "ja" => "インスペクタを隠す", "ko" => "패널 숨기기" },
                    ) => app.toggle_panel("right")
                }
            } else {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "显示右侧检查器",
                        "zh-Hant" => "顯示右側檢查器",
                        "en" => "Show Right Inspector",
                        "ja" => "右インスペクタを表示",
                        "ko" => "오른쪽 패널 표시"
                    },
                    detail: tr! {
                        "zh-Hans" => "展开右侧停靠的图层、色轮、常用笔刷与 3D 参考面板。",
                        "zh-Hant" => "展開右側停靠的圖層、色輪、常用筆刷與 3D 參考面板。",
                        "en" => "Expand the docked layers, color wheel, quick brushes, and 3D reference panel.",
                        "ja" => "右側のレイヤー・色輪・ブラシ・3D 資料パネルを展開します。",
                        "ko" => "오른쪽 레이어, 색상환, 브러시 및 3D 레퍼런스 패널을 펼칩니다."
                    },
                ) {
                    IconButton(
                        id: desktop_touch_toggle_inspector_off,
                        icon: "assets/icons/sidebar_right.svg",
                        font_size: 18,
                        height: 38,
                        prominence: plain,
                        variant: touch_top_tool,
                        label: tr! { "zh-Hans" => "显示侧栏", "zh-Hant" => "顯示側欄", "en" => "Show Inspector", "ja" => "インスペクタを表示", "ko" => "패널 표시" },
                    ) => app.toggle_panel("right")
                }
            }
        }
    }
}

/// Desktop document tab & global action strip:
/// - Touch landscape (`window.touch`): 42px strip with enlarged search & right-dock fold buttons
/// - macOS: lifted into the system traffic-light bar (`WindowButtons(edge: leading)` inset)
/// - Windows / Linux: compact 30px strip directly beneath the native horizontal `MenuBar`
/// - Left: flush flat document tabs (`{name}  {z}%` + dirty dot + `×`) and trailing `+`
/// - Middle: clean empty `Spacer` window drag region
/// - Right: document-level actions (`撤销`, `重做`, `Divider`, `保存`, sharp outlined `导出`)
#[component]
pub fn document_tab_bar(app: misarin::Client, windows: AppWindows) -> impl View {
    ui! {
        if window.touch {
            document_tab_bar_row(app: app, windows: windows, bar_height: 42.0)
        } else if app.is_macos {
            document_tab_bar_row(app: app, windows: windows, bar_height: 32.0)
        } else {
            document_tab_bar_row(app: app, windows: windows, bar_height: 30.0)
        }
    }
}

#[component(cached)]
pub fn document_tab_bar_row(
    app: misarin::Client,
    windows: AppWindows,
    bar_height: f64,
) -> impl View {
    ui! {
        Stack(variant: tab_strip, height: bar_height) {
            Row(gap: 0, padding_x: 0, padding_y: 0, height: bar_height, align: center) {
                if !window.fullscreen {
                    WindowButtons(edge: leading)
                } else if window.menu_bar && !app.is_macos {
                    exit_fullscreen_button(windows: windows)
                }

                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 0, height: bar_height, align: center) {
                        document_tab_items(app: app, tab_height: bar_height)
                    }
                }

                if app.panels.layout != WorkspaceLayout::Floating {
                    view_inspection_bay(app: app)
                }

                Divider

                document_global_actions(app: app, bar_height: bar_height)

                if window.touch {
                    Divider
                    desktop_touch_top_actions(app: app)
                }
            }
        }
    }
}

/// Tablet (`medium`) inline document tab strip (sits inside `tablet_workspace`'s top row,
/// which already renders its own `!window.menu_bar` compact menu and right utility buttons).
#[component(cached)]
pub fn tablet_document_tab_bar(app: misarin::Client, bar_height: f64) -> impl View {
    ui! {
        Stack(variant: tab_strip, height: bar_height) {
            Row(gap: 0, padding_x: 0, padding_y: 0, height: bar_height, align: center) {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 6, height: bar_height, align: center) {
                        document_tab_items(app: app, tab_height: bar_height)
                        if app.panels.layout != WorkspaceLayout::Floating {
                            view_inspection_bay_compact(app: app)
                        }
                    }
                }

                Divider

                document_global_actions(app: app, bar_height: bar_height)
            }
        }
    }
}
