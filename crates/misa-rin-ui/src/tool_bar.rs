//! Top multi-document tab strip (lifted into macOS traffic-light bar; compact 28px on Windows/Linux),
//! Direction-1 precision scale track & view inspection bar (34px, tools with scrubbable scale
//! tracks, stroke switches, range/perspective popovers, and right-aligned view inspection bay),
//! crisp single-column left tool rail (52px, 32×32 cells) with foreground/background color controls,
//! plus homologous iPad (50px) and iPhone (46px) tool rails.

use crate::AppWindows;
use crate::enclose_fill::{enclose_options_inline, enclose_options_inline_props};
use crate::panels::{brush_quick_panel, brush_quick_panel_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, BucketTexture, CanvasTool, DialogKind, PerspectiveMode, SelectionShape, ShapeVariant,
    StrokeSliderRange, SymmetryMode, TouchActionBarMode, WorkspaceLayout,
};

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
                if compact_bay {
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

/// Keep the existing streamline CLI path. The two switches share a face but bind independently.
#[component]
pub fn streamline_switch(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 242, height: 28) {
            NativeView(
                id: streamline_button,
                label: tr! { "zh-Hans" => "流线与虚拟压感", "zh-Hant" => "流線與虛擬筆壓", "en" => "Streamline and Virtual Pressure", "ja" => "流線補正と仮想筆圧", "ko" => "스트림라인 및 가상 필압" },
                gtk: "native/streamline_button.gtk.rs",
                gpui: "native/streamline_button.gpui.rs",
                qt: "native/streamline_button.qt.cpp",
                web: "native/streamline_button.web.js",
                swiftui: "native/streamline_button.swiftui.swift",
                winui3: "native/streamline_button.winui3.cpp",
                compose: "native/streamline_button.compose.kt",
            ) {
                NativeBool(
                    id: pen_streamline,
                    label: tr! { "zh-Hans" => "笔触流线", "zh-Hant" => "筆觸流線", "en" => "Stroke Streamline", "ja" => "ストロークの流線補正", "ko" => "획 스트림라인" },
                    checked: app.brush_options.streamline_enabled,
                ) => app.set_streamline_enabled(app.brush_options.streamline_enabled)
                NativeBool(
                    id: virtual_pressure,
                    label: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Virtual Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                    checked: app.brush_options.simulate_pressure,
                ) => app.set_simulate_pressure(app.brush_options.simulate_pressure)
                NativeText(name: pressure_caption, content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" })
                NativeText(name: pressure_hint, content: tr! {
                    "zh-Hans" => "用鼠标或手指绘画时，根据移动速度和停留时间估算笔压。停留越久笔压越重。数位笔仍使用自身压感。",
                    "zh-Hant" => "用滑鼠或手指繪畫時，依移動速度和停留時間估算筆壓。停留越久筆壓越重。數位筆仍使用自身筆壓。",
                    "en" => "Estimate pressure from mouse or finger speed and contact time. Pause to press harder. A stylus keeps its own pressure.",
                    "ja" => "マウスや指の移動速度と停止時間から筆圧を推定します。長く止めるほど筆圧が強くなります。ペンでは実際の筆圧を使います。",
                    "ko" => "마우스나 손가락의 이동 속도와 머무는 시간으로 필압을 추정합니다. 오래 멈출수록 필압이 강해집니다. 펜은 자체 필압을 사용합니다.",
                })
                NativeText(name: caption, content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Flow", "ja" => "流線", "ko" => "유선" })
                NativeText(name: on_text, content: tr! { "zh-Hans" => "开", "zh-Hant" => "開", "en" => "On", "ja" => "入", "ko" => "켬" })
                NativeText(name: off_text, content: tr! { "zh-Hans" => "关", "zh-Hant" => "關", "en" => "Off", "ja" => "切", "ko" => "끔" })
                NativeText(name: hint, content: tr! {
                    "zh-Hans" => "实时平滑笔迹。运笔时预测笔尖位置，停笔时预测收回。",
                    "zh-Hant" => "即時平滑筆跡。運筆時預測筆尖位置，停筆時收回預測。",
                    "en" => "Smooths strokes in real time. Predicts the pen tip as you draw and retracts the prediction when you stop.",
                    "ja" => "筆跡をリアルタイムで滑らかにします。描画中はペン先を予測し、止めると予測を引き戻します。",
                    "ko" => "획을 실시간으로 부드럽게 합니다. 그리는 동안 펜 끝 위치를 예측하고 멈추면 예측을 거둡니다.",
                })
            }
        }
    }
}

/// Single tapered-stroke pressure switch for SelectionPen, matching `streamline_switch`'s face.
#[component]
pub fn selection_pen_pressure_switch(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 124, height: 28) {
            NativeView(
                id: pressure_toggle_button,
                label: tr! {
                    "zh-Hans" => "选区笔压感",
                    "zh-Hant" => "選區筆筆壓",
                    "en" => "Selection Pen Pressure",
                    "ja" => "選択ペン筆圧",
                    "ko" => "선택 펜 필압",
                },
                gtk: "native/pressure_toggle_button.gtk.rs",
                gpui: "native/pressure_toggle_button.gpui.rs",
                qt: "native/pressure_toggle_button.qt.cpp",
                web: "native/pressure_toggle_button.web.js",
                swiftui: "native/pressure_toggle_button.swiftui.swift",
                winui3: "native/pressure_toggle_button.winui3.cpp",
                compose: "native/pressure_toggle_button.compose.kt",
            ) {
                NativeBool(
                    id: pressure_enabled,
                    label: tr! {
                        "zh-Hans" => "选区笔压感",
                        "zh-Hant" => "選區筆筆壓",
                        "en" => "Selection Pen Pressure",
                        "ja" => "選択ペン筆圧",
                        "ko" => "선택 펜 필압",
                    },
                    checked: app.brush_options.selection_pen_pressure_enabled,
                ) => app.set_selection_pen_pressure_enabled(app.brush_options.selection_pen_pressure_enabled)
                NativeText(
                    name: caption,
                    content: tr! {
                        "zh-Hans" => "压感",
                        "zh-Hant" => "筆壓",
                        "en" => "Pressure",
                        "ja" => "筆圧",
                        "ko" => "필압",
                    },
                )
                NativeText(
                    name: on_text,
                    content: tr! {
                        "zh-Hans" => "开",
                        "zh-Hant" => "開",
                        "en" => "On",
                        "ja" => "入",
                        "ko" => "켬",
                    },
                )
                NativeText(
                    name: off_text,
                    content: tr! {
                        "zh-Hans" => "关",
                        "zh-Hant" => "關",
                        "en" => "Off",
                        "ja" => "切",
                        "ko" => "끔",
                    },
                )
                NativeText(
                    name: hint,
                    content: tr! {
                        "zh-Hans" => "开启后按压感动态调节选区笔粗细；关闭后保持固定尺寸。",
                        "zh-Hant" => "開啟後依筆壓動態調節選區筆粗細；關閉後保持固定尺寸。",
                        "en" => "Dynamically adjust Selection Pen diameter by pen pressure; turn off for a fixed size.",
                        "ja" => "オンにすると筆圧に応じて選択ペンの太さを変化させます。オフでは固定サイズになります。",
                        "ko" => "켜면 필압에 따라 선택 펜 굵기를 동적으로 조절하며, 끄면 고정 크기를 유지합니다.",
                    },
                )
            }
        }
    }
}

/// Single translucent selection mask switch for Lasso, matching `streamline_switch`'s face.
#[component]
pub fn lasso_mask_switch(app: misarin::Client) -> impl View {
    ui! {
        Stack(width: 112, height: 28) {
            NativeView(
                id: lasso_mask_button,
                label: tr! {
                    "zh-Hans" => "套索遮罩",
                    "zh-Hant" => "套索遮罩",
                    "en" => "Lasso Mask",
                    "ja" => "投げ縄マスク",
                    "ko" => "올가미 마스크",
                },
                gtk: "native/lasso_mask_button.gtk.rs",
                gpui: "native/lasso_mask_button.gpui.rs",
                qt: "native/lasso_mask_button.qt.cpp",
                web: "native/lasso_mask_button.web.js",
                swiftui: "native/lasso_mask_button.swiftui.swift",
                winui3: "native/lasso_mask_button.winui3.cpp",
                compose: "native/lasso_mask_button.compose.kt",
            ) {
                NativeBool(
                    id: mask_enabled,
                    label: tr! {
                        "zh-Hans" => "套索遮罩",
                        "zh-Hant" => "套索遮罩",
                        "en" => "Lasso Mask",
                        "ja" => "投げ縄マスク",
                        "ko" => "올가미 마스크",
                    },
                    checked: app.brush_options.lasso_mask_enabled,
                ) => app.set_lasso_mask_enabled(app.brush_options.lasso_mask_enabled)
                NativeText(
                    name: caption,
                    content: tr! {
                        "zh-Hans" => "遮罩",
                        "zh-Hant" => "遮罩",
                        "en" => "Mask",
                        "ja" => "マスク",
                        "ko" => "마스크",
                    },
                )
                NativeText(
                    name: on_text,
                    content: tr! {
                        "zh-Hans" => "开",
                        "zh-Hant" => "開",
                        "en" => "On",
                        "ja" => "入",
                        "ko" => "켬",
                    },
                )
                NativeText(
                    name: off_text,
                    content: tr! {
                        "zh-Hans" => "关",
                        "zh-Hant" => "關",
                        "en" => "Off",
                        "ja" => "切",
                        "ko" => "끔",
                    },
                )
                NativeText(
                    name: hint,
                    content: tr! {
                        "zh-Hans" => "开启后套索选区显示半透明紫色遮罩；关闭后仅显示蚂蚁线。",
                        "zh-Hant" => "開啟後套索選區顯示半透明紫色遮罩；關閉後僅顯示螞蟻線。",
                        "en" => "Show a translucent purple mask overlay for Lasso selections; turn off for marching ants only.",
                        "ja" => "オンにすると投げ縄選択に半透明の紫マスクを表示します。オフでは点線のみ表示します。",
                        "ko" => "켜면 올가미 선택 영역에 반투명 보라색 마스크를 표시하고, 끄면 점선만 표시합니다.",
                    },
                )
            }
        }
    }
}

/// The active highlight and draft synchronization are local to the slider.
/// Keep pointer down/up from invalidating the surrounding tool options.
#[component]
pub fn brush_size_background(
    app: misarin::Client,
    tool: CanvasTool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack {
            if tool == CanvasTool::Pen {
                if draft.scrub_pen_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_pen_size.set(app.brush_size_display.pos)
                }
                if !draft.pen_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.pen_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Eraser || tool == CanvasTool::IntersectEraser {
                if draft.scrub_eraser_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_eraser_size.set(app.brush_size_display.pos)
                }
                if !draft.eraser_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.eraser_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Spray {
                if draft.scrub_spray_size_active {
                    Stack(variant: scrub_box_active, width: 126, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 126, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_spray_size.set(app.brush_size_display.pos)
                }
                if !draft.spray_size_pop_open {
                    Watch(value: app.brush_size_display.size) => draft.spray_size_input.set(app.brush_size_display.size)
                }
            } else if tool == CanvasTool::Smudge {
                if draft.scrub_smudge_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_smudge_size.set(app.brush_size_display.pos)
                }
            } else if tool == CanvasTool::Grab {
                if draft.scrub_grab_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_grab_size.set(app.brush_size_display.pos)
                }
            } else if tool == CanvasTool::Liquify {
                if draft.scrub_liquify_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_liquify_size.set(app.brush_size_display.pos)
                }
            } else if tool == CanvasTool::SelectionPen {
                if draft.scrub_sel_pen_size_active {
                    Stack(variant: scrub_box_active, width: 106, height: 28) {}
                } else {
                    Stack(variant: scrub_box, width: 106, height: 28) {}
                    Watch(value: app.brush_size_display.pos) => draft.scrub_sel_pen_size.set(app.brush_size_display.pos)
                }
            }
        }
    }
}

/// The displayed label and needle always come from the same frame.
#[component]
pub fn brush_size_readout(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 0, width: 106, height: 26, align: center) {
            Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                Text(
                    content: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                    style: caption,
                    emphasis: secondary,
                    lines: 1,
                )
                Spacer
                Text(
                    content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.brush_size_display.label },
                    style: code,
                    lines: 1,
                )
            }
            scrub_tick_track(pos: app.brush_size_display.pos)
        }
    }
}

/// Shape tool inline controls: shape variant, solid fill toggle, brush size scrub track,
/// and virtual pressure toggle (when enabled in feature settings).
#[component]
pub fn shape_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 8, align: center) {
            Tooltip(
                content: tr! {
                    "zh-Hans" => "形状类型",
                    "zh-Hant" => "形狀類型",
                    "en" => "Shape Type",
                    "ja" => "図形タイプ",
                    "ko" => "도형 유형",
                },
                detail: tr! {
                    "zh-Hans" => "选择要绘制的几何图形，支持矩形、椭圆、三角形与直线段。",
                    "zh-Hant" => "選擇要繪製的幾何圖形，支援矩形、橢圓、三角形與直線段。",
                    "en" => "Choose the geometric shape to draw: rectangle, ellipse, triangle, or line.",
                    "ja" => "描画する図形を矩形・楕円・三角形・直線から選択します。",
                    "ko" => "사각형, 타원, 삼각형, 직선 중 그릴 기하 도형을 선택합니다.",
                },
            ) {
                Picker(
                    id: shape_var,
                    label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" },
                    selected: app.tools.shape_variant,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            }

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
                    id: shape_origin,
                    label: tr! { "zh-Hans" => "绘制起点", "zh-Hant" => "繪製起點", "en" => "Draw Origin", "ja" => "描画基準点", "ko" => "그리기 기준점" },
                    selected: app.tools.shape_origin,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_shape_origin(app.tools.shape_origin)
            }

            Tooltip(
                content: tr! {
                    "zh-Hans" => "实心填充",
                    "zh-Hant" => "實心填滿",
                    "en" => "Solid Fill",
                    "ja" => "塗りつぶし",
                    "ko" => "단색 채우기",
                },
                detail: tr! {
                    "zh-Hans" => "开启后直接绘制实心填充色块，关闭则仅绘制空心几何轮廓。",
                    "zh-Hant" => "開啟後直接繪製實心填滿色塊，關閉則僅繪製空心幾何輪廓。",
                    "en" => "Draw a solid filled shape when enabled, or a hollow outline when disabled.",
                    "ja" => "オンで塗りつぶした図形を描画し、オフで輪郭線のみ描画します。",
                    "ko" => "켜면 내부가 채워진 도형을 그리고, 끄면 윤곽선만 그립니다.",
                },
            ) {
                Switch(
                    id: shape_fill,
                    label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Filled", "ja" => "塗りつぶし", "ko" => "채우기" },
                    checked: app.tools.shape_filled,
                    style: checkbox,
                ) => app.set_shape_params(app.tools.shape_variant, app.tools.shape_filled)
            }

            // Brush size precision scrub track + numeric/preset popover
            Stack(width: 126, height: 28) {
                brush_size_background(app: app, tool: CanvasTool::Pen)
                Row(gap: 0, width: 126, height: 28, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "画笔尺寸",
                            "zh-Hant" => "畫筆尺寸",
                            "en" => "Brush Size",
                            "ja" => "ブラシサイズ",
                            "ko" => "브러시 크기",
                        },
                        detail: tr! {
                            "zh-Hans" => "设置形状描边的像素直径，左右拖拽或滚动滚轮精细调节。",
                            "zh-Hant" => "設定形狀描邊的像素直徑，左右拖曳或滾動滾輪精細調節。",
                            "en" => "Set the pixel diameter of shape strokes. Drag horizontally or scroll to adjust.",
                            "ja" => "図形の輪郭線のピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                            "ko" => "도형 윤곽선의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: shape_scrub_pen_sz,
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
                                "ko" => "크기 프리셋 및 범위",
                            },
                            detail: tr! {
                                "zh-Hans" => "展开精确数值输入、常用笔刷尺寸预设与 4 档滑块量程切换。",
                                "zh-Hant" => "展開精確數值輸入、常用筆刷尺寸預設與 4 檔滑桿量程切換。",
                                "en" => "Open exact numeric entry, quick brush size presets, and 4 slider range tiers.",
                                "ja" => "数値直接入力・定番サイズプリセット・4 段階のスライダー範囲を切り替えます。",
                                "ko" => "정확한 수치 입력, 자주 쓰는 크기 프리셋, 4단계 슬라이더 범위를 엽니다.",
                            },
                        ) {
                            PopoverButton(
                                id: shape_pen_size_pop_btn,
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
                        "ko" => "켜면 도형 윤곽선 양끝에 가상 필압과 브러시 다이내믹스를 적용하며, 끄면 균일한 선 굵기를 유지합니다.",
                    },
                ) {
                    Stack(variant: view_group_frame, height: 28) {
                        if app.brush_options.simulate_pressure {
                            Button(
                                id: shape_vpress_on,
                                label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                height: 26,
                                variant: view_toggle_active,
                            ) => app.set_simulate_pressure(false)
                        } else {
                            Button(
                                id: shape_vpress_off,
                                label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                height: 26,
                                prominence: plain,
                                variant: view_toggle_idle,
                            ) => app.set_simulate_pressure(true)
                        }
                    }
                }
            }
        }
    }
}

/// Pen / PerspectivePen / CurvePen inline precision controls.
#[component]
pub fn pen_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_stabilizer_active {
                Watch(value: app.brush_options.stabilizer_strength) => draft.scrub_stabilizer.set(app.brush_options.stabilizer_strength)
            }

            Row(gap: 6, align: center) {
                // 1. Pen Size precision scrub track + unified range/numeric popover trigger
                Stack(width: 126, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Pen)
                    Row(gap: 0, width: 126, height: 28, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "画笔尺寸",
                                "zh-Hant" => "畫筆尺寸",
                                "en" => "Brush Size",
                                "ja" => "ブラシサイズ",
                                "ko" => "브러시 크기",
                            },
                            detail: tr! {
                                "zh-Hans" => "设置当前笔刷的像素直径，左右拖拽或滚动滚轮精细调节。",
                                "zh-Hant" => "設定目前筆刷的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                "en" => "Set the pixel diameter of the active brush. Drag horizontally or scroll to adjust.",
                                "ja" => "現在のブラシのピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                "ko" => "현재 브러시의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                            },
                        ) {
                            Swipe(
                                id: scrub_pen_sz,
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
                                    "ko" => "크기 프리셋 및 범위",
                                },
                                detail: tr! {
                                    "zh-Hans" => "展开精确数值输入、常用笔刷尺寸预设与 4 档滑块量程切换。",
                                    "zh-Hant" => "展開精確數值輸入、常用筆刷尺寸預設與 4 檔滑桿量程切換。",
                                    "en" => "Open exact numeric entry, quick brush size presets, and 4 slider range tiers.",
                                    "ja" => "数値直接入力・定番サイズプリセット・4 段階のスライダー範囲を切り替えます。",
                                    "ko" => "정확한 수치 입력, 자주 쓰는 크기 프리셋, 4단계 슬라이더 범위를 엽니다.",
                                },
                            ) {
                                PopoverButton(
                                    id: pen_size_pop_btn,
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

                // 2. Drag in integer percentages. 25 wheel steps span 0–100%.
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
                            "ko" => "손떨림 보정",
                        },
                        detail: tr! {
                            "zh-Hans" => "平滑笔迹，减轻手抖。左右拖动微调，滚轮每格调整 4 个百分点。",
                            "zh-Hant" => "平滑筆跡，減輕手震。左右拖曳微調，滾輪每格調整 4 個百分點。",
                            "en" => "Steady your lines. Drag to fine-tune or scroll by 4 percentage points per step.",
                            "ja" => "手ブレを補正します。左右にドラッグして微調整するか、ホイールで 4% ずつ調整できます。",
                            "ko" => "손떨림을 줄입니다. 좌우로 끌어 미세 조절하거나 휠을 한 칸씩 돌려 4%p씩 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: scrub_pen_stab,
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
                            "ko" => "획을 실시간으로 부드럽게 합니다. 그리는 동안 펜 끝 위치를 예측하고 멈추면 예측을 거둡니다.",
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.streamline_enabled {
                                Button(
                                    id: pen_streamline_only_on,
                                    label: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Flow On", "ja" => "流線 入", "ko" => "유선 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_streamline_enabled(false)
                            } else {
                                Button(
                                    id: pen_streamline_only_off,
                                    label: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Flow Off", "ja" => "流線 切", "ko" => "유선 끔" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_streamline_enabled(true)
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
                            "ko" => "마우스나 손가락의 이동 속도와 머무는 시간으로 필압을 추정합니다. 오래 멈출수록 필압이 강해집니다. 펜은 자체 필압을 사용합니다.",
                        },
                    ) {
                        Stack(variant: view_group_frame, height: 28) {
                            if app.brush_options.simulate_pressure {
                                Button(
                                    id: pen_vpress_only_on,
                                    label: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Pressure On", "ja" => "仮想筆圧 入", "ko" => "가상 필압 켬" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_simulate_pressure(false)
                            } else {
                                Button(
                                    id: pen_vpress_only_off,
                                    label: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Pressure Off", "ja" => "仮想筆圧 切", "ko" => "가상 필압 끔" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_simulate_pressure(true)
                            }
                        }
                    }
                }

                // Curve Brush anchor disconnect action (segments commit immediately on pointer-up)
                if app.canvas_controls.active_tool == CanvasTool::CurvePen {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "断开锚点",
                            "zh-Hant" => "斷開錨點",
                            "en" => "End Curve",
                            "ja" => "アンカー解除",
                            "ko" => "앵커 해제",
                        },
                        detail: tr! {
                            "zh-Hans" => "断开当前曲线笔锚点以重新起笔（也可双击、按 Esc 或 Cmd/Ctrl+点击）。",
                            "zh-Hant" => "斷開目前曲線筆錨點以重新起筆（也可雙擊、按 Esc 或 Cmd/Ctrl+點擊）。",
                            "en" => "Disconnect the current curve brush anchor to start a new curve (or double-click / press Esc / Cmd+Click).",
                            "ja" => "現在の曲線ブラシアンカーを解除して新しく描き始めます（ダブルクリック・Esc・Cmd/Ctrl+クリックでも可）。",
                            "ko" => "현재 곡선 브러시 앵커를 해제하고 새로 시작합니다(더블클릭, Esc 또는 Cmd/Ctrl+클릭 가능).",
                        },
                    ) {
                        Button(
                            id: curve_clear,
                            label: tr! { "zh-Hans" => "断开锚点", "zh-Hant" => "斷開錨點", "en" => "End Curve", "ja" => "アンカー解除", "ko" => "앵커 해제" },
                            height: 26,
                            enabled: app.canvas_controls.curve_point_count > 0,
                            variant: sharp_btn,
                        ) => app.curve_pen_clear()
                    }
                }
            }
        }
    }
}

/// Pen size numeric entry, quick presets (2/5/12/24/60 px), and 4 range tiers.
#[component]
pub fn pen_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: pen_sz_exact,
                label: tr! { "zh-Hans" => "尺寸 (px)", "zh-Hant" => "尺寸 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.pen_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_pen_size(draft.pen_size_input)

            Row(gap: 4, align: center) {
                Button(id: pen_pre_2, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, font_size: 12, lines: 1)
                } => app.set_pen_size(2.0)
                Button(id: pen_pre_5, label: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "5", "zh-Hant" => "5", "en" => "5", "ja" => "5", "ko" => "5" }, font_size: 12, lines: 1)
                } => app.set_pen_size(5.0)
                Button(id: pen_pre_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                } => app.set_pen_size(12.0)
                Button(id: pen_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_pen_size(24.0)
                Button(id: pen_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_pen_size(60.0)
            }

            Divider

            Column(gap: 2) {
                if app.tools.pen_slider_range == StrokeSliderRange::Compact {
                    Button(id: pen_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Compact)
                } else {
                    Button(id: pen_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Compact)
                }
                if app.tools.pen_slider_range == StrokeSliderRange::Medium {
                    Button(id: pen_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Medium)
                } else {
                    Button(id: pen_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Medium)
                }
                if app.tools.pen_slider_range == StrokeSliderRange::Full {
                    Button(id: pen_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Full)
                } else {
                    Button(id: pen_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Full)
                }
                if app.tools.pen_slider_range == StrokeSliderRange::Huge {
                    Button(id: pen_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_pen_slider_range(StrokeSliderRange::Huge)
                } else {
                    Button(id: pen_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_pen_slider_range(StrokeSliderRange::Huge)
                }
            }
        }
    }
}

/// Eraser precision size scale track + size/range popover (reused by top bar and docked panel).
#[component]
pub fn eraser_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Eraser)
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "橡皮尺寸",
                        "zh-Hant" => "橡皮尺寸",
                        "en" => "Eraser Size",
                        "ja" => "消しゴムサイズ",
                        "ko" => "지우개 크기",
                    },
                    detail: tr! {
                        "zh-Hans" => "设置橡皮擦的像素直径，左右拖拽或滚动滚轮精细调节。",
                        "zh-Hant" => "設定橡皮擦的像素直徑，左右拖曳或滾動滾輪精細調節。",
                        "en" => "Set the pixel diameter of the eraser. Drag horizontally or scroll to adjust.",
                        "ja" => "消しゴムのピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                        "ko" => "지우개의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                    },
                ) {
                    Swipe(
                        id: scrub_eraser_sz,
                        label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                        value: draft.scrub_eraser_size,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_eraser_size_active,
                    ) {
                        OnCommit => app.set_eraser_size_pos(draft.scrub_eraser_size)
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_eraser_size(1.0)
                            WheelDown => app.step_eraser_size(-1.0)
                            brush_size_readout(app: app)
                        }
                    } => app.preview_brush_size_pos(CanvasTool::Eraser, draft.scrub_eraser_size)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "尺寸预设与量程",
                            "zh-Hant" => "尺寸預設與量程",
                            "en" => "Size Presets & Range",
                            "ja" => "サイズプリセットと範囲",
                            "ko" => "크기 프리셋 및 범위",
                        },
                        detail: tr! {
                            "zh-Hans" => "展开精确数值输入、常用橡皮尺寸预设与 4 档滑块量程切换。",
                            "zh-Hant" => "展開精確數值輸入、常用橡皮尺寸預設與 4 檔滑桿量程切換。",
                            "en" => "Open exact numeric entry, quick eraser size presets, and 4 slider range tiers.",
                            "ja" => "数値入力・定番消しゴムサイズ・4 段階のスライダー範囲を切り替えます。",
                            "ko" => "정확한 수치 입력, 자주 쓰는 지우개 크기 프리셋, 4단계 범위를 엽니다.",
                        },
                    ) {
                        PopoverButton(
                            id: eraser_size_pop_btn,
                            icon: "chevron.down",
                            font_size: 9,
                            label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                            height: 19,
                            prominence: plain,
                            placement: below,
                            presented: draft.eraser_size_pop_open,
                        ) {
                            eraser_size_popover(app: app)
                        }
                    }
                }
            }
        }
    }
}

/// Eraser / Intersect Eraser inline precision scale track + size/range popover.
#[component]
pub fn eraser_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            eraser_size_control(app: app)
        }
    }
}

/// Eraser size numeric entry, quick presets, and 4 range tiers.
#[component]
pub fn eraser_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: er_sz_exact,
                label: tr! { "zh-Hans" => "尺寸 (px)", "zh-Hant" => "尺寸 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.eraser_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_eraser_size(draft.eraser_size_input)

            Row(gap: 4, align: center) {
                Button(id: er_pre_4, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(4.0)
                Button(id: er_pre_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(12.0)
                Button(id: er_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(24.0)
                Button(id: er_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(60.0)
                Button(id: er_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_eraser_size(120.0)
            }

            Divider

            Column(gap: 2) {
                if app.tools.eraser_slider_range == StrokeSliderRange::Compact {
                    Button(id: er_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Compact)
                } else {
                    Button(id: er_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Compact)
                }
                if app.tools.eraser_slider_range == StrokeSliderRange::Medium {
                    Button(id: er_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Medium)
                } else {
                    Button(id: er_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Medium)
                }
                if app.tools.eraser_slider_range == StrokeSliderRange::Full {
                    Button(id: er_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Full)
                } else {
                    Button(id: er_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Full)
                }
                if app.tools.eraser_slider_range == StrokeSliderRange::Huge {
                    Button(id: er_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_eraser_slider_range(StrokeSliderRange::Huge)
                } else {
                    Button(id: er_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_eraser_slider_range(StrokeSliderRange::Huge)
                }
            }
        }
    }
}

/// Spray inline controls: mode picker + precision scale track + range/size popover.
#[component]
pub fn spray_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "喷枪模式",
                        "zh-Hant" => "噴槍模式",
                        "en" => "Spray Mode",
                        "ja" => "エアブラシモード",
                        "ko" => "에어브러시 모드",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换柔和雾状渐变与颗粒喷溅效果，按素材质感选择散布方式。",
                        "zh-Hant" => "切換柔和霧狀漸層與顆粒噴濺效果，依素材質感選擇散布方式。",
                        "en" => "Switch between soft airbrush mist and granular splatter scatter patterns.",
                        "ja" => "滑らかな霧状グラデーションと粒子状の飛沫スプラッターを切り替えます。",
                        "ko" => "부드러운 안개 그라데이션과 입자감 있는 흩뿌리기 효과를 전환합니다.",
                    },
                ) {
                    Picker(
                        id: spray_mode,
                        label: tr! { "zh-Hans" => "喷枪模式", "zh-Hant" => "噴槍模式", "en" => "Spray Mode", "ja" => "モード", "ko" => "모드" },
                        selected: app.brush_options.spray_mode,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_spray_params(app.tools.spray_size, app.tools.spray_slider_range, app.brush_options.spray_mode)
                }

                Stack(width: 126, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Spray)
                    Row(gap: 0, width: 126, height: 28, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "喷枪尺寸",
                                "zh-Hant" => "噴槍尺寸",
                                "en" => "Spray Size",
                                "ja" => "エアブラシサイズ",
                                "ko" => "에어브러시 크기",
                            },
                            detail: tr! {
                                "zh-Hans" => "设置喷枪喷洒覆盖区域的像素直径，左右拖拽或滚动滚轮精细调节。",
                                "zh-Hant" => "設定噴槍噴灑覆蓋區域的像素直徑，左右拖曳或滾動滾輪精細調節。",
                                "en" => "Set the pixel diameter of the spray area. Drag horizontally or scroll to adjust.",
                                "ja" => "噴霧範囲のピクセル径を設定します。左右ドラッグまたはホイールで調整できます。",
                                "ko" => "분사 범위의 픽셀 지름을 설정합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                            },
                        ) {
                            Swipe(
                                id: scrub_spray_sz,
                                label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_spray_size,
                                min: 0,
                                max: 100,
                                axis: horizontal,
                                track: true,
                                continuous: true,
                                active: draft.scrub_spray_size_active,
                            ) {
                                OnCommit => app.set_spray_size_pos(draft.scrub_spray_size)
                                Stack(width: 106, height: 28) {
                                    WheelUp => app.step_spray_size(1.0)
                                    WheelDown => app.step_spray_size(-1.0)
                                    brush_size_readout(app: app)
                                }
                            } => app.preview_brush_size_pos(CanvasTool::Spray, draft.scrub_spray_size)
                        }
                        Divider
                        Stack(width: 19, height: 26, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "尺寸预设与量程",
                                    "zh-Hant" => "尺寸預設與量程",
                                    "en" => "Size Presets & Range",
                                    "ja" => "サイズプリセットと範囲",
                                    "ko" => "크기 프리셋 및 범위",
                                },
                                detail: tr! {
                                    "zh-Hans" => "展开精确数值输入、常用喷枪尺寸预设与 4 档滑块量程切换。",
                                    "zh-Hant" => "展開精確數值輸入、常用噴槍尺寸預設與 4 檔滑桿量程切換。",
                                    "en" => "Open exact numeric entry, quick spray size presets, and 4 slider range tiers.",
                                    "ja" => "数値入力・定番エアブラシサイズ・4 段階のスライダー範囲を切り替えます。",
                                    "ko" => "정확한 수치 입력, 자주 쓰는 에어브러시 크기 프리셋, 4단계 범위를 엽니다.",
                                },
                            ) {
                                PopoverButton(
                                    id: spray_size_pop_btn,
                                    icon: "chevron.down",
                                    font_size: 9,
                                    label: tr! { "zh-Hans" => "尺寸预设与量程", "zh-Hant" => "尺寸預設與量程", "en" => "Size Presets & Range", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                    height: 19,
                                    prominence: plain,
                                    placement: below,
                                    presented: draft.spray_size_pop_open,
                                ) {
                                    spray_size_popover(app: app)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Spray size numeric entry, quick presets, and 4 range tiers.
#[component]
pub fn spray_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: sp_sz_exact,
                label: tr! { "zh-Hans" => "尺寸 (px)", "zh-Hant" => "尺寸 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.spray_size_input,
                min: 1,
                max: 5000,
                step: 1,
                precision: 1,
            ) => app.set_spray_params(draft.spray_size_input, app.tools.spray_slider_range, app.brush_options.spray_mode)

            Row(gap: 4, align: center) {
                Button(id: sp_pre_8, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, font_size: 12, lines: 1)
                } => app.set_spray_params(8.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_spray_params(24.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_60, label: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "60", "zh-Hant" => "60", "en" => "60", "ja" => "60", "ko" => "60" }, font_size: 12, lines: 1)
                } => app.set_spray_params(60.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_spray_params(120.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
                Button(id: sp_pre_240, label: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "240", "zh-Hant" => "240", "en" => "240", "ja" => "240", "ko" => "240" }, font_size: 12, lines: 1)
                } => app.set_spray_params(240.0, app.tools.spray_slider_range, app.brush_options.spray_mode)
            }

            Divider

            Column(gap: 2) {
                if app.tools.spray_slider_range == StrokeSliderRange::Compact {
                    Button(id: sp_rng_c_on, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Compact, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_c_off, label: tr! { "zh-Hans" => "1–60 px", "zh-Hant" => "1–60 px", "en" => "1–60 px", "ja" => "1–60 px", "ko" => "1–60 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Compact, app.brush_options.spray_mode)
                }
                if app.tools.spray_slider_range == StrokeSliderRange::Medium {
                    Button(id: sp_rng_m_on, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Medium, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_m_off, label: tr! { "zh-Hans" => "1–500 px", "zh-Hant" => "1–500 px", "en" => "1–500 px", "ja" => "1–500 px", "ko" => "1–500 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Medium, app.brush_options.spray_mode)
                }
                if app.tools.spray_slider_range == StrokeSliderRange::Full {
                    Button(id: sp_rng_f_on, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Full, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_f_off, label: tr! { "zh-Hans" => "1–1000 px", "zh-Hant" => "1–1000 px", "en" => "1–1000 px", "ja" => "1–1000 px", "ko" => "1–1000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Full, app.brush_options.spray_mode)
                }
                if app.tools.spray_slider_range == StrokeSliderRange::Huge {
                    Button(id: sp_rng_h_on, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, variant: popover_item_active) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Huge, app.brush_options.spray_mode)
                } else {
                    Button(id: sp_rng_h_off, label: tr! { "zh-Hans" => "1–5000 px", "zh-Hant" => "1–5000 px", "en" => "1–5000 px", "ja" => "1–5000 px", "ko" => "1–5000 px" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_spray_params(app.tools.spray_size, StrokeSliderRange::Huge, app.brush_options.spray_mode)
                }
            }
        }
    }
}

/// Smudge inline precision scale tracks (Size / Strength / Softness).
#[component]
pub fn smudge_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_smudge_str_active {
                Watch(value: app.brush_options.smudge_strength) => draft.scrub_smudge_str.set(app.brush_options.smudge_strength)
            }
            if !draft.scrub_smudge_soft_active {
                Watch(value: app.brush_options.smudge_softness) => draft.scrub_smudge_soft.set(app.brush_options.smudge_softness)
            }

            Row(gap: 6, align: center) {
                Stack(width: 106, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::Smudge)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "涂抹尺寸",
                            "zh-Hant" => "塗抹尺寸",
                            "en" => "Smudge Size",
                            "ja" => "指先サイズ",
                            "ko" => "문지르기 크기",
                        },
                        detail: tr! {
                            "zh-Hans" => "设置涂抹笔刷的像素直径，左右拖拽刻度条精细调节。",
                            "zh-Hant" => "設定塗抹筆刷的像素直徑，左右拖曳刻度條精細調節。",
                            "en" => "Set the pixel diameter of the smudge brush. Drag horizontally to adjust.",
                            "ja" => "指先ツールのピクセル径を設定します。左右ドラッグで調整できます。",
                            "ko" => "문지르기 브러시의 픽셀 지름을 설정합니다. 좌우 드래그로 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sm_sz,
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
                        content: tr! {
                            "zh-Hans" => "涂抹强度",
                            "zh-Hant" => "塗抹強度",
                            "en" => "Smudge Strength",
                            "ja" => "指先の強さ",
                            "ko" => "문지르기 강도",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制马克笔笔尖吃色与混色晕染的力度，左右拖拽刻度条调节百分比。",
                            "zh-Hant" => "控制馬克筆筆尖吃色與混色暈染的力度，左右拖曳刻度條調節百分比。",
                            "en" => "Control how strongly the wet nib picks up and blends colors. Drag horizontally to adjust.",
                            "ja" => "ペン先の色拾いと混色の強さを左右ドラッグで調整します。",
                            "ko" => "펜촉이 색을 머금고 섞는 세기를 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sm_str,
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
                        content: tr! {
                            "zh-Hans" => "涂抹柔边",
                            "zh-Hant" => "塗抹柔邊",
                            "en" => "Smudge Softness",
                            "ja" => "指先のぼかし",
                            "ko" => "문지르기 부드러움",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制涂抹笔刷边缘的羽化柔和度，左右拖拽刻度条精细调节。",
                            "zh-Hant" => "控制塗抹筆刷邊緣的羽化柔和度，左右拖曳刻度條精細調節。",
                            "en" => "Control edge feathering for smoother color blending. Drag horizontally to adjust.",
                            "ja" => "ブラシ輪郭の柔らかさと境界の馴染み具合を左右ドラッグで調整します。",
                            "ko" => "브러시 가장자리의 페더링과 경계 풀림 정도를 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sm_soft,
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

/// Floating and docked workspaces share the same native mode and pressure controls.
#[component]
pub fn liquify_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            liquify_mode_picker(app: app)
            liquify_size_control(app: app)
            liquify_strength_control(app: app)
            liquify_hardness_control(app: app)
            liquify_pressure_controls(app: app)
        }
    }
}

#[component]
pub fn liquify_options_docked(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 6) {
            Flow(gap: 6) {
                liquify_mode_picker(app: app)
                liquify_size_control(app: app)
                liquify_strength_control(app: app)
                liquify_hardness_control(app: app)
            }
            liquify_pressure_controls(app: app)
        }
    }
}

#[component]
fn liquify_mode_picker(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! { "zh-Hans" => "液化模式", "zh-Hant" => "液化模式", "en" => "Liquify Mode", "ja" => "ゆがみモード", "ko" => "유동화 모드" },
            detail: tr! {
                "zh-Hans" => "拖动推移轮廓，点按或拖动可缩放和旋转。切换工具前，可用局部恢复刷回原来的形状。",
                "zh-Hant" => "拖曳推移輪廓，點按或拖曳可縮放和旋轉。切換工具前，可用局部恢復刷回原來的形狀。",
                "en" => "Drag to push. Tap or drag to scale or twirl. Before switching tools, brush with Restore to bring back the original shape.",
                "ja" => "ドラッグで移動、タップまたはドラッグで拡縮・回転します。ツールを切り替える前なら、部分復元で元の形に戻せます。",
                "ko" => "드래그하여 밀고, 탭하거나 드래그하여 크기를 바꾸거나 회전합니다. 도구를 전환하기 전에 부분 복원으로 원래 모양을 되찾을 수 있습니다.",
            },
        ) {
            Picker(
                id: liquify_mode,
                label: tr! { "zh-Hans" => "液化模式", "zh-Hant" => "液化模式", "en" => "Liquify Mode", "ja" => "ゆがみモード", "ko" => "유동화 모드" },
                selected: app.brush_options.liquify_mode,
                style: menu,
                label_hidden: true,
            ) => app.set_liquify_mode(app.brush_options.liquify_mode)
        }
    }
}

#[component]
fn liquify_pressure_controls(app: misarin::Client) -> impl View {
    ui! {
        Flow(gap: 8) {
            Switch(
                id: liquify_size_pressure,
                label: tr! { "zh-Hans" => "尺寸压感", "zh-Hant" => "尺寸筆壓", "en" => "Size Pressure", "ja" => "サイズ筆圧", "ko" => "크기 필압" },
                checked: app.brush_options.liquify_size_pressure,
                style: checkbox,
            ) => app.set_liquify_pressure(app.brush_options.liquify_size_pressure, app.brush_options.liquify_strength_pressure)
            Switch(
                id: liquify_strength_pressure,
                label: tr! { "zh-Hans" => "强度压感", "zh-Hant" => "強度筆壓", "en" => "Strength Pressure", "ja" => "強さ筆圧", "ko" => "강도 필압" },
                checked: app.brush_options.liquify_strength_pressure,
                style: checkbox,
            ) => app.set_liquify_pressure(app.brush_options.liquify_size_pressure, app.brush_options.liquify_strength_pressure)
        }
    }
}

#[component]
pub fn grab_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Grab)
            Tooltip(
                content: tr! {
                    "zh-Hans" => "拖拽尺寸",
                    "zh-Hant" => "拖曳尺寸",
                    "en" => "Grab Size",
                    "ja" => "引き伸ばしサイズ",
                    "ko" => "당기기 크기",
                },
                detail: tr! {
                    "zh-Hans" => "调整抓取范围的直径。尺寸越大，跟随指尖移动的区域越大。",
                    "zh-Hant" => "調整抓取範圍的直徑。尺寸越大，跟隨指尖移動的區域越大。",
                    "en" => "Set the grab diameter. Larger sizes pull more of the surrounding pixels.",
                    "ja" => "引き伸ばす範囲の直径を調整します。大きくすると、より広い範囲が指先に追従します。",
                    "ko" => "당길 영역의 지름을 조절합니다. 커질수록 더 넓은 영역이 손끝을 따라 움직입니다.",
                },
            ) {
                Swipe(
                    id: scrub_grab_sz,
                    label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                    value: draft.scrub_grab_size,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_grab_size_active,
                ) {
                    OnCommit => app.set_grab_size_pos(draft.scrub_grab_size)
                    brush_size_readout(app: app)
                } => app.preview_brush_size_pos(CanvasTool::Grab, draft.scrub_grab_size)
            }
        }
    }
}

#[component]
fn liquify_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            brush_size_background(app: app, tool: CanvasTool::Liquify)
            Tooltip(
                content: tr! {
                    "zh-Hans" => "液化尺寸",
                    "zh-Hant" => "液化尺寸",
                    "en" => "Liquify Size",
                    "ja" => "ゆがみサイズ",
                    "ko" => "유동화 크기",
                },
                detail: tr! {
                    "zh-Hans" => "设置液化变形作用区域的像素直径，左右拖拽刻度条精细调节。",
                    "zh-Hant" => "設定液化變形作用區域的像素直徑，左右拖曳刻度條精細調節。",
                    "en" => "Set the pixel diameter of the liquify warp area. Drag horizontally to adjust.",
                    "ja" => "ゆがみで変形させる範囲のピクセル径を左右ドラッグで調整します。",
                    "ko" => "유동화로 변형할 영역의 픽셀 지름을 좌우 드래그로 조절합니다.",
                },
            ) {
                Swipe(
                    id: scrub_lq_sz,
                    label: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                    value: draft.scrub_liquify_size,
                    min: 0,
                    max: 100,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_liquify_size_active,
                ) {
                    OnCommit => app.set_liquify_size_pos(draft.scrub_liquify_size)
                    brush_size_readout(app: app)
                } => app.preview_brush_size_pos(CanvasTool::Liquify, draft.scrub_liquify_size)
            }
        }
    }
}

#[component]
fn liquify_strength_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if !draft.scrub_liquify_str_active {
                Watch(value: app.brush_options.liquify_strength) => draft.scrub_liquify_str.set(app.brush_options.liquify_strength)
            }
            if draft.scrub_liquify_str_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "液化强度",
                    "zh-Hant" => "液化強度",
                    "en" => "Liquify Strength",
                    "ja" => "ゆがみの強さ",
                    "ko" => "유동화 강도",
                },
                detail: tr! {
                    "zh-Hans" => "控制液化变形的局部幅度与速率，左右拖拽刻度条调节百分比。",
                    "zh-Hant" => "控制液化變形的局部幅度與速率，左右拖曳刻度條調節百分比。",
                    "en" => "Control the intensity of pixel deformation. Drag horizontally to adjust.",
                    "ja" => "ゆがみによる変形量と効きの強さを左右ドラッグで調整します。",
                    "ko" => "유동화로 픽셀이 변형되는 세기를 좌우 드래그로 조절합니다.",
                },
            ) {
                Swipe(
                    id: scrub_lq_str,
                    label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                    value: draft.scrub_liquify_str,
                    min: 0,
                    max: 1,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_liquify_str_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_strength_pct }, style: code, lines: 1)
                        }
                        scrub_tick_track_int(pos: app.brush_options.liquify_strength_pct)
                    }
                } => app.set_liquify_params(app.tools.liquify_size, draft.scrub_liquify_str, app.brush_options.liquify_softness, 0.0)
            }
        }
    }
}

#[component]
fn liquify_hardness_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 106, height: 28) {
            if !draft.scrub_liquify_hard_active {
                Watch(value: app.brush_options.liquify_hardness) => draft.scrub_liquify_hard.set(app.brush_options.liquify_hardness)
            }
            if draft.scrub_liquify_hard_active {
                Stack(variant: scrub_box_active, width: 106, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 106, height: 28) {}
            }
            Tooltip(
                content: tr! {
                    "zh-Hans" => "液化硬度",
                    "zh-Hant" => "液化硬度",
                    "en" => "Liquify Hardness",
                    "ja" => "ゆがみの硬さ",
                    "ko" => "유동화 경도",
                },
                detail: tr! {
                    "zh-Hans" => "硬度越高，靠近笔尖边缘的像素跟随变形的幅度越大。",
                    "zh-Hant" => "硬度越高，靠近筆尖邊緣的像素跟隨變形的幅度越大。",
                    "en" => "Higher hardness carries the deformation farther toward the edge of the brush.",
                    "ja" => "硬さを上げると、ブラシの端まで強く変形します。",
                    "ko" => "경도가 높을수록 브러시 가장자리까지 더 강하게 변형됩니다.",
                },
            ) {
                Swipe(
                    id: scrub_lq_hard,
                    label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                    value: draft.scrub_liquify_hard,
                    min: 0,
                    max: 1,
                    axis: horizontal,
                    track: true,
                    continuous: true,
                    active: draft.scrub_liquify_hard_active,
                ) {
                    Column(gap: 0, width: 106, height: 26, align: center) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                            Text(content: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Text(content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.brush_options.liquify_hardness_pct }, style: code, lines: 1)
                        }
                        scrub_tick_track_int(pos: app.brush_options.liquify_hardness_pct)
                    }
                } => app.set_liquify_hardness(draft.scrub_liquify_hard)
            }
        }
    }
}

/// Magic Wand inline precision scale track (Tolerance 0..255).
#[component]
pub fn wand_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_wand_tol_active {
                Watch(value: app.tools.wand_tolerance_pos) => draft.scrub_wand_tol.set(app.tools.wand_tolerance_pos)
            }

            Row(gap: 8, align: center) {
                Stack(width: 106, height: 28) {
                    if draft.scrub_wand_tol_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "魔棒容差",
                            "zh-Hant" => "魔棒容差",
                            "en" => "Magic Wand Tolerance",
                            "ja" => "自動選択の許容値",
                            "ko" => "자동 선택 허용치",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制魔棒判定颜色相似的阈值（0–255），左右拖拽刻度条精细调节。",
                            "zh-Hant" => "控制魔棒判定顏色相似的閾值（0–255），左右拖曳刻度條精細調節。",
                            "en" => "Set the color-similarity threshold (0–255) for selection. Drag horizontally to adjust.",
                            "ja" => "近似色の判定範囲（0–255）を設定します。左右ドラッグで調整できます。",
                            "ko" => "유사 색상 판별 임계값(0–255)을 설정합니다. 좌우 드래그로 조절하세요.",
                        },
                    ) {
                        Swipe(
                            id: scrub_wand_t,
                            label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                            value: draft.scrub_wand_tol,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_wand_tol_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.magic_wand_tolerance }, style: code, lines: 1)
                                }
                                scrub_tick_track(pos: draft.scrub_wand_tol)
                            }
                        } => app.set_wand_tolerance_pos(draft.scrub_wand_tol)
                    }
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选取同色（含毛边）",
                        "zh-Hant" => "選取同色（含毛邊）",
                        "en" => "Select Same Color (with Fringe)",
                        "ja" => "同色を一括選択（フリンジ含む）",
                        "ko" => "같은 색상 모두 선택(가장자리 포함)",
                    },
                    detail: tr! {
                        "zh-Hans" => "选中画布中所有与当前选区相同的颜色区域，并自动包含抗锯齿毛边。",
                        "zh-Hant" => "選中畫布中所有與目前選區相同的顏色區域，並自動包含抗鋸齒毛邊。",
                        "en" => "Select all canvas areas matching the current selection's color and automatically include anti-aliased fringes.",
                        "ja" => "現在の選択範囲と同じ色をキャンバス全体から選択し、アンチエイリアスのフリンジも自動で含めます。",
                        "ko" => "현재 선택 영역과 같은 색상을 캔버스 전체에서 선택하고 안티앨리어싱 가장자리를 자동으로 포함합니다.",
                    },
                ) {
                    Button(
                        id: wand_select_same_color,
                        label: tr! {
                            "zh-Hans" => "选取同色",
                            "zh-Hant" => "選取同色",
                            "en" => "Same Color",
                            "ja" => "同色選択",
                            "ko" => "동일 색상",
                        },
                        height: 26,
                        variant: sharp_btn,
                        enabled: app.selection.has_selection,
                    ) {
                        Label(
                            title: tr! {
                                "zh-Hans" => "选取同色",
                                "zh-Hant" => "選取同色",
                                "en" => "Same Color",
                                "ja" => "同色選択",
                                "ko" => "동일 색상",
                            },
                            icon: "assets/icons/sparkles.svg",
                            font_size: 12,
                        )
                    } => app.select_similar_color_with_fringe()
                }
            }
        }
    }
}

/// Selection inline controls.
#[component]
pub fn selection_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区形状",
                        "zh-Hant" => "選區形狀",
                        "en" => "Selection Shape",
                        "ja" => "選択範囲の形状",
                        "ko" => "선택 영역 모양",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换矩形、椭圆或多边形套索选区，快速框选规则或复杂区域。",
                        "zh-Hant" => "切換矩形、橢圓或多邊形套索選區，快速框選規則或複雜區域。",
                        "en" => "Switch between rectangle, ellipse, and polygon lasso selection modes.",
                        "ja" => "矩形・楕円・多角形投げ縄の選択モードを切り替えます。",
                        "ko" => "사각형, 타원, 다각형 올가미 선택 모드를 전환합니다.",
                    },
                ) {
                    Picker(
                        id: sel_shape,
                        label: tr! { "zh-Hans" => "选区形状", "zh-Hant" => "選區形狀", "en" => "Selection Shape", "ja" => "選択形状", "ko" => "선택 모양" },
                        selected: app.brush_options.selection_shape,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_selection_params(app.brush_options.selection_shape, app.brush_options.selection_additive, app.tools.selection_pen_size)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "叠加选区",
                        "zh-Hant" => "疊加選區",
                        "en" => "Additive Selection",
                        "ja" => "選択範囲を追加",
                        "ko" => "선택 영역 추가",
                    },
                    detail: tr! {
                        "zh-Hans" => "开启后无需按住 Shift 也可多次框选，并自动合并到现有选区。",
                        "zh-Hant" => "開啟後無需按住 Shift 也可多次框選，並自動合併到現有選區。",
                        "en" => "Add new selections to the existing selection automatically without holding Shift.",
                        "ja" => "Shift キーを押さずに複数回の選択を既存範囲へ追加・結合します。",
                        "ko" => "Shift 키를 누르지 않고도 새 선택 영역을 기존 선택에 계속 합칩니다.",
                    },
                ) {
                    Switch(
                        id: sel_add,
                        label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                        checked: app.brush_options.selection_additive,
                        style: checkbox,
                    ) => app.set_selection_params(app.brush_options.selection_shape, app.brush_options.selection_additive, app.tools.selection_pen_size)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消选区",
                        "zh-Hant" => "取消選區",
                        "en" => "Deselect",
                        "ja" => "選択を解除",
                        "ko" => "선택 해제",
                    },
                    keys: app.keymap.mb_desel,
                    detail: tr! {
                        "zh-Hans" => "清除当前画布上的全部选区范围，恢复全图自由编辑。",
                        "zh-Hant" => "清除目前畫布上的全部選區範圍，恢復全圖自由編輯。",
                        "en" => "Clear the active selection on the canvas to resume editing the full layer.",
                        "ja" => "現在の選択範囲をすべて解除し、キャンバス全体を描画可能に戻します。",
                        "ko" => "현재 캔버스의 선택 영역을 모두 해제하고 전체 편집 상태로 돌아갑니다.",
                    },
                ) {
                    Button(
                        id: sel_desel_btn,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                        height: 26,
                        enabled: app.selection.has_selection && !app.free_transform.active,
                        variant: sharp_btn,
                    ) => app.deselect()
                }
            }
        }
    }
}

/// Freehand Lasso inline controls (Mask toggle + Additive toggle + Deselect).
#[component]
pub fn lasso_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                lasso_mask_switch(app: app)

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "叠加选区",
                        "zh-Hant" => "疊加選區",
                        "en" => "Additive Selection",
                        "ja" => "選択範囲を追加",
                        "ko" => "선택 영역 추가",
                    },
                    detail: tr! {
                        "zh-Hans" => "开启后无需按住 Shift 也可多次圈选，并自动合并到现有选区。",
                        "zh-Hant" => "開啟後無需按住 Shift 也可多次圈選，並自動合併到現有選區。",
                        "en" => "Add new freehand selections to the existing selection automatically without holding Shift.",
                        "ja" => "Shift キーを押さずに複数回の投げ縄選択を既存範囲へ追加・結合します。",
                        "ko" => "Shift 키를 누르지 않고도 새 올가미 선택 영역을 기존 선택에 계속 합칩니다.",
                    },
                ) {
                    Switch(
                        id: lasso_add,
                        label: tr! { "zh-Hans" => "叠加", "zh-Hant" => "疊加", "en" => "Add", "ja" => "追加", "ko" => "추가" },
                        checked: app.brush_options.selection_additive,
                        style: checkbox,
                    ) => app.set_selection_params(app.brush_options.selection_shape, app.brush_options.selection_additive, app.tools.selection_pen_size)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消选区",
                        "zh-Hant" => "取消選區",
                        "en" => "Deselect",
                        "ja" => "選択を解除",
                        "ko" => "선택 해제",
                    },
                    keys: app.keymap.mb_desel,
                    detail: tr! {
                        "zh-Hans" => "清除当前画布上的全部选区范围，恢复全图自由编辑。",
                        "zh-Hant" => "清除目前畫布上的全部選區範圍，恢復全圖自由編輯。",
                        "en" => "Clear the active selection on the canvas to resume editing the full layer.",
                        "ja" => "現在の選択範囲をすべて解除し、キャンバス全体を描画可能に戻します。",
                        "ko" => "현재 캔버스의 선택 영역을 모두 해제하고 전체 편집 상태로 돌아갑니다.",
                    },
                ) {
                    Button(
                        id: lasso_desel_btn,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                        height: 26,
                        enabled: app.selection.has_selection && !app.free_transform.active,
                        variant: sharp_btn,
                    ) => app.deselect()
                }
            }
        }
    }
}

/// SelectionPen dedicated inline controls (Add/Erase mode, scrubbable size track, Deselect).
#[component]
pub fn selection_pen_options_inline(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选区笔模式",
                        "zh-Hant" => "選區筆模式",
                        "en" => "Selection Pen Mode",
                        "ja" => "選択ペンモード",
                        "ko" => "선택 펜 모드",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换涂抹增加选区或擦除选区；绘制时按住 Alt/Option 可临时反切增加/擦除。",
                        "zh-Hant" => "切換塗抹增加選區或擦除選區；繪製時按住 Alt/Option 可臨時反切增加/擦除。",
                        "en" => "Switch between painting to add or erasing from the selection; hold Alt/Option while painting to temporarily toggle.",
                        "ja" => "選択範囲の追加と消去を切り替えます。描画中に Alt/Option キーを押すと一時的に反転します。",
                        "ko" => "선택 영역 추가와 지우기를 전환합니다. 그리는 중 Alt/Option 키를 누르면 임시로 반전됩니다.",
                    },
                ) {
                    Picker(
                        id: sel_pen_mode,
                        label: tr! { "zh-Hans" => "选区笔模式", "zh-Hant" => "選區筆模式", "en" => "Selection Pen Mode", "ja" => "選択ペンモード", "ko" => "선택 펜 모드" },
                        selected: app.brush_options.selection_pen_mode,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_selection_pen_mode(app.brush_options.selection_pen_mode)
                }

                Stack(width: 106, height: 28) {
                    brush_size_background(app: app, tool: CanvasTool::SelectionPen)
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "选区笔尺寸",
                            "zh-Hant" => "選區筆尺寸",
                            "en" => "Selection Pen Size",
                            "ja" => "選択ペンサイズ",
                            "ko" => "선택 펜 크기",
                        },
                        detail: tr! {
                            "zh-Hans" => "设置涂抹增加或擦除选区的笔刷像素直径，左右拖拽刻度条精细调节。",
                            "zh-Hant" => "設定塗抹增加或擦除選區的筆刷像素直徑，左右拖曳刻度條精細調節。",
                            "en" => "Set the brush diameter for painting or erasing selections. Drag horizontally to adjust.",
                            "ja" => "選択範囲の追加・消去に使うペンのピクセル径を左右ドラッグで調整します。",
                            "ko" => "선택 영역을 칠하거나 지우는 펜의 픽셀 지름을 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_sel_sz,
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

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "取消选区",
                        "zh-Hant" => "取消選區",
                        "en" => "Deselect",
                        "ja" => "選択を解除",
                        "ko" => "선택 해제",
                    },
                    keys: app.keymap.mb_desel,
                    detail: tr! {
                        "zh-Hans" => "清除当前画布上的全部选区范围，恢复全图自由编辑。",
                        "zh-Hant" => "清除目前畫布上的全部選區範圍，恢復全圖自由編輯。",
                        "en" => "Clear the active selection on the canvas to resume editing the full layer.",
                        "ja" => "現在の選択範囲をすべて解除し、キャンバス全体を描画可能に戻します。",
                        "ko" => "현재 캔버스의 선택 영역을 모두 해제하고 전체 편집 상태로 돌아갑니다.",
                    },
                ) {
                    Button(
                        id: sel_pen_desel_btn,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "解除", "ko" => "해제" },
                        height: 26,
                        enabled: app.selection.has_selection && !app.free_transform.active,
                        variant: sharp_btn,
                    ) => app.deselect()
                }
            }
        }
    }
}

/// Photoshop-style Bézier VectorPen inline controls.
#[component]
pub fn vector_pen_options_inline(app: misarin::Client) -> impl View {
    ui! {
        Stack {
            Row(gap: 8, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "钢笔模式",
                        "zh-Hant" => "鋼筆模式",
                        "en" => "Pen Mode",
                        "ja" => "ペンモード",
                        "ko" => "펜 모드",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换「路径」（辅助编辑，可转选区/描边/填充）或「形状」（按 Enter 或闭合后直接栅格化填充）。",
                        "zh-Hant" => "切換「路徑」（輔助編輯，可轉選區/描邊/填滿）或「形狀」（按 Enter 或閉合後直接點陣化填滿）。",
                        "en" => "Switch between Path (editable guide for selection, stroke, or fill) and Shape (direct rasterized fill on close or Enter).",
                        "ja" => "「パス」（選択範囲化・境界線・塗りつぶし用）と「シェイプ」（閉じた時や Enter で直接塗りつぶし）を切り替えます。",
                        "ko" => "「패스」(선택 영역·획·채우기용 편집 경로)와 「모양」(닫거나 Enter 시 바로 채우기)을 전환합니다.",
                    },
                ) {
                    Picker(
                        id: vpen_mode,
                        label: tr! { "zh-Hans" => "钢笔模式", "zh-Hant" => "鋼筆模式", "en" => "Pen Mode", "ja" => "ペンモード", "ko" => "펜 모드" },
                        selected: app.brush_options.vector_pen_mode,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_vector_pen_params(
                        app.brush_options.vector_pen_mode,
                        app.brush_options.vector_pen_rubber_band,
                        app.brush_options.vector_pen_auto_add_delete,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "橡皮筋预览",
                        "zh-Hant" => "橡皮筋預覽",
                        "en" => "Rubber Band Preview",
                        "ja" => "ラバーバンド表示",
                        "ko" => "고무 밴드 미리보기",
                    },
                    detail: tr! {
                        "zh-Hans" => "移动光标时实时预览从最后一个锚点延伸至鼠标位置的贝塞尔曲线段。",
                        "zh-Hant" => "移動游標時即時預覽從最後一個錨點延伸至滑鼠位置的貝茲曲線段。",
                        "en" => "Preview the next Bézier curve segment live from the last anchor to the cursor.",
                        "ja" => "最後のアンカーからカーソル位置までのベジェ曲線セグメントをリアルタイム表示します。",
                        "ko" => "마지막 앵커에서 커서 위치까지의 베지어 곡선 구간을 실시간으로 미리 봅니다.",
                    },
                ) {
                    Switch(
                        id: vpen_rubber,
                        label: tr! { "zh-Hans" => "橡皮筋", "zh-Hant" => "橡皮筋", "en" => "Rubber Band", "ja" => "ラバーバンド", "ko" => "고무 밴드" },
                        checked: app.brush_options.vector_pen_rubber_band,
                        style: checkbox,
                    ) => app.set_vector_pen_params(
                        app.brush_options.vector_pen_mode,
                        app.brush_options.vector_pen_rubber_band,
                        app.brush_options.vector_pen_auto_add_delete,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "自动添加/删除锚点",
                        "zh-Hant" => "自動新增/刪除錨點",
                        "en" => "Auto Add/Delete",
                        "ja" => "自動的に追加・削除",
                        "ko" => "자동 추가/삭제",
                    },
                    detail: tr! {
                        "zh-Hans" => "点击已有路径线段自动插入锚点，点击已有锚点自动删除锚点。",
                        "zh-Hant" => "點擊已有路徑線段自動插入錨點，點擊已有錨點自動刪除錨點。",
                        "en" => "Click on an existing path segment to insert an anchor, or click an existing anchor to delete it.",
                        "ja" => "既存パス上をクリックしてアンカーを追加し、既存アンカーをクリックして削除します。",
                        "ko" => "기존 패스 선분을 클릭해 앵커를 추가하고, 기존 앵커를 클릭해 삭제합니다.",
                    },
                ) {
                    Switch(
                        id: vpen_auto_ad,
                        label: tr! { "zh-Hans" => "自动增删", "zh-Hant" => "自動增刪", "en" => "Auto Add/Delete", "ja" => "自動追加/削除", "ko" => "자동 추가/삭제" },
                        checked: app.brush_options.vector_pen_auto_add_delete,
                        style: checkbox,
                    ) => app.set_vector_pen_params(
                        app.brush_options.vector_pen_mode,
                        app.brush_options.vector_pen_rubber_band,
                        app.brush_options.vector_pen_auto_add_delete,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "建立选区",
                        "zh-Hant" => "建立選區",
                        "en" => "Make Selection",
                        "ja" => "選択範囲を作成",
                        "ko" => "선택 영역 만들기",
                    },
                    keys: "cmd+return",
                    detail: tr! {
                        "zh-Hans" => "将当前钢笔路径转换为画布选区（Cmd/Ctrl + Enter；按住 Shift 可叠加到现有选区）。",
                        "zh-Hant" => "將目前鋼筆路徑轉換為畫布選區（Cmd/Ctrl + Enter；按住 Shift 可疊加到現有選區）。",
                        "en" => "Convert the active pen path into a canvas selection (Cmd/Ctrl + Enter; hold Shift to add to the current selection).",
                        "ja" => "現在のペンパスを選択範囲に変換します（Cmd/Ctrl + Enter、Shift 併用で既存選択に追加）。",
                        "ko" => "현재 펜 패스를 캔버스 선택 영역으로 변환합니다(Cmd/Ctrl + Enter, Shift 함께 누르면 기존 선택에 추가).",
                    },
                ) {
                    Button(
                        id: vpen_sel_btn,
                        label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) => app.vector_pen_make_selection(false)
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "描边路径",
                        "zh-Hant" => "描邊路徑",
                        "en" => "Stroke Path",
                        "ja" => "パスの境界線を描く",
                        "ko" => "패스 획",
                    },
                    detail: tr! {
                        "zh-Hans" => "使用当前画笔预设与前景色沿钢笔路径进行描边。",
                        "zh-Hant" => "使用目前畫筆預設與前景色沿鋼筆路徑進行描邊。",
                        "en" => "Stroke along the pen path using the active brush preset and foreground color.",
                        "ja" => "現在のブラシプリセットと描画色を使ってペンパスに境界線を描画します。",
                        "ko" => "현재 브러시 프리셋과 전경색으로 펜 패스를 따라 획을 그립니다.",
                    },
                ) {
                    Button(
                        id: vpen_stroke_btn,
                        label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "描線", "ko" => "획" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 2,
                        variant: sharp_btn,
                    ) => app.vector_pen_stroke_path()
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "填充路径",
                        "zh-Hant" => "填滿路徑",
                        "en" => "Fill Path",
                        "ja" => "パスを塗りつぶす",
                        "ko" => "패스 채우기",
                    },
                    detail: tr! {
                        "zh-Hans" => "使用当前前景色实心填充当前钢笔路径围成的区域。",
                        "zh-Hant" => "使用目前前景色實心填滿目前鋼筆路徑圍成的區域。",
                        "en" => "Fill the interior of the active pen path with the foreground color.",
                        "ja" => "現在のペンパスで囲まれた領域を描画色で塗りつぶします。",
                        "ko" => "현재 펜 패스로 둘러싸인 영역을 전경색으로 채웁니다.",
                    },
                ) {
                    Button(
                        id: vpen_fill_btn,
                        label: tr! { "zh-Hans" => "填充", "zh-Hant" => "填滿", "en" => "Fill", "ja" => "塗り", "ko" => "채우기" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count >= 3,
                        variant: sharp_btn,
                    ) => app.vector_pen_fill_path()
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "清除路径",
                        "zh-Hant" => "清除路徑",
                        "en" => "Clear Path",
                        "ja" => "パスをクリア",
                        "ko" => "패스 지우기",
                    },
                    keys: "escape",
                    detail: tr! {
                        "zh-Hans" => "放弃并清除当前未落笔的钢笔路径与全部锚点（也可按 Esc）。",
                        "zh-Hant" => "放棄並清除目前未落筆的鋼筆路徑與全部錨點（也可按 Esc）。",
                        "en" => "Discard the active pen path and clear all anchor points (or press Esc).",
                        "ja" => "現在のペンパスとすべてのアンカーを破棄してクリアします（Esc でも可）。",
                        "ko" => "현재 펜 패스와 모든 앵커를 취소하고 지웁니다(Esc로도 가능).",
                    },
                ) {
                    Button(
                        id: vpen_clear_btn,
                        label: tr! { "zh-Hans" => "清除", "zh-Hant" => "清除", "en" => "Clear", "ja" => "クリア", "ko" => "지우기" },
                        height: 26,
                        enabled: app.tools.vector_pen_anchor_count > 0,
                        variant: sharp_btn,
                    ) => app.vector_pen_clear()
                }
            }
        }
    }
}

/// Bucket texture dropdown trigger matching the brush preset dropdown in the top bar & docked panels.
#[component]
pub fn bucket_texture_picker_trigger(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "填充纹理",
                "zh-Hant" => "填充紋理",
                "en" => "Fill Texture",
                "ja" => "塗りつぶしテクスチャ",
                "ko" => "채우기 텍스처",
            },
            detail: tr! {
                "zh-Hans" => "切换油漆桶纹理：纯色、网点纸或漫画网格。",
                "zh-Hant" => "切換油漆桶紋理：純色、網點紙或漫畫網格。",
                "en" => "Switch bucket fill texture between Solid, Screentone, and Manga Grid.",
                "ja" => "塗りつぶしのテクスチャを単色・スクリーントーン・漫画グリッドから切り替えます。",
                "ko" => "채우기 텍스처를 단색, 스크린톤, 만화 그리드 중에서 전환합니다.",
            },
        ) {
            Stack(variant: topbar_ctrl_box, height: 28) {
                Row(gap: 0, padding_x: 2, padding_y: 0, height: 26, align: center) {
                    Button(
                        id: top_bucket_tex_preview_btn,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.bucket_texture
                        },
                        height: 24,
                        variant: swatch_btn,
                    ) {
                        Row(gap: 0, padding_x: 4, padding_y: 0, height: 24, align: center) {
                            Image(
                                source: app.tools.bucket_texture_preview_url,
                                width: 68,
                                height: 18,
                                fit: contain,
                                rendering: template,
                                label: tr! {
                                    "zh-Hans" => "{t}",
                                    "zh-Hant" => "{t}",
                                    "en" => "{t}",
                                    "ja" => "{t}",
                                    "ko" => "{t}";
                                    t: app.tools.bucket_texture
                                },
                            )
                        }
                    } => draft.bucket_texture_pop_open.toggle()
                    PopoverButton(
                        id: top_bucket_tex_picker,
                        label: tr! {
                            "zh-Hans" => "{t}",
                            "zh-Hant" => "{t}",
                            "en" => "{t}",
                            "ja" => "{t}",
                            "ko" => "{t}";
                            t: app.tools.bucket_texture
                        },
                        height: 26,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_texture_pop_open,
                    ) {
                        bucket_texture_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket texture selector popover modeled after `brush_quick_panel` rows (accent bar + template preview).
#[component]
pub fn bucket_texture_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 2, padding: 6, width: 224) {
            // 1. Solid
            if app.tools.bucket_texture == BucketTexture::Solid {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: bkt_tex_solid_on,
                            label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_solid_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::Solid)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: bkt_tex_solid_off,
                        label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.bucket_solid_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "纯色", "zh-Hant" => "純色", "en" => "Solid", "ja" => "単色", "ko" => "단색" },
                            )
                        }
                    } => app.set_bucket_texture(BucketTexture::Solid)
                }
            }

            // 2. Screentone
            if app.tools.bucket_texture == BucketTexture::Screentone {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: bkt_tex_tone_on,
                            label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_screentone_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::Screentone)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: bkt_tex_tone_off,
                        label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.bucket_screentone_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "网点纸", "zh-Hant" => "網點紙", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" },
                            )
                        }
                    } => app.set_bucket_texture(BucketTexture::Screentone)
                }
            }

            // 3. Manga Grid
            if app.tools.bucket_texture == BucketTexture::MangaGrid {
                Stack(variant: layer_row_active, height: 36) {
                    Row(gap: 6, padding_x: 0, padding_y: 0, height: 36, align: center) {
                        Stack(variant: active_accent_line, width: 2, height: 32) {}
                        Button(
                            id: bkt_tex_grid_on,
                            label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                            width: fill,
                            height: 34,
                            variant: layer_name_active,
                        ) {
                            Row(gap: 6, padding_x: 4, padding_y: 0, height: 32, align: center) {
                                Text(content: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" }, style: caption, bold: true, lines: 1)
                                Spacer
                                Image(
                                    source: app.tools.bucket_manga_grid_preview_url,
                                    width: 80,
                                    height: 22,
                                    fit: contain,
                                    rendering: template,
                                    label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                                )
                            }
                        } => app.set_bucket_texture(BucketTexture::MangaGrid)
                    }
                }
            } else {
                Column(gap: 0, padding_x: 6, padding_y: 1, height: 36) {
                    Button(
                        id: bkt_tex_grid_off,
                        label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                        width: fill,
                        height: 34,
                        variant: layer_name_idle,
                    ) {
                        Row(gap: 6, padding_x: 2, padding_y: 0, height: 32, align: center) {
                            Text(content: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" }, style: caption, emphasis: secondary, lines: 1)
                            Spacer
                            Image(
                                source: app.tools.bucket_manga_grid_preview_url,
                                width: 80,
                                height: 22,
                                fit: contain,
                                rendering: template,
                                label: tr! { "zh-Hans" => "漫画网格", "zh-Hant" => "漫畫網格", "en" => "Manga Grid", "ja" => "漫画グリッド", "ko" => "만화 그리드" },
                            )
                        }
                    } => app.set_bucket_texture(BucketTexture::MangaGrid)
                }
            }
        }
    }
}

/// Bucket pattern element-size precision scrub track + exact numeric & preset popover (brush-size style).
#[component]
pub fn bucket_pattern_size_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_bucket_pat_size_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.bucket_pattern_size_pos) => draft.scrub_bucket_pat_size.set(app.tools.bucket_pattern_size_pos)
            }
            if !draft.bucket_pat_size_pop_open {
                Watch(value: app.tools.bucket_pattern_size) => draft.bucket_pat_size_input.set(app.tools.bucket_pattern_size)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "单元素大小",
                        "zh-Hant" => "單元素大小",
                        "en" => "Element Size",
                        "ja" => "要素サイズ",
                        "ko" => "요소 크기",
                    },
                    detail: tr! {
                        "zh-Hans" => "调节单个网点直径或网格线宽（1–128 px），左右拖拽或滚动滚轮微调。",
                        "zh-Hant" => "調節單個網點直徑或網格線寬（1–128 px），左右拖曳或滾動滾輪微調。",
                        "en" => "Set the dot diameter or grid line width (1–128 px). Drag horizontally or scroll to adjust.",
                        "ja" => "ドットの直径またはグリッド線の太さ（1–128 px）を調整します。左右ドラッグまたはホイールで微調整できます。",
                        "ko" => "점 지름 또는 그리드 선 두께(1–128 px)를 조절합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                    },
                ) {
                    Swipe(
                        id: scrub_bkt_pat_sz,
                        label: tr! { "zh-Hans" => "元素", "zh-Hant" => "元素", "en" => "Size", "ja" => "要素", "ko" => "크기" },
                        value: draft.scrub_bucket_pat_size,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_bucket_pat_size_active,
                    ) {
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_bucket_pattern_size(1.0)
                            WheelDown => app.step_bucket_pattern_size(-1.0)
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "元素", "zh-Hant" => "元素", "en" => "Elem", "ja" => "要素", "ko" => "요소" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_pattern_size_label },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_pat_size)
                            }
                        }
                    } => app.set_bucket_pattern_size_pos(draft.scrub_bucket_pat_size)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: bkt_pat_sz_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "单元素大小预设", "zh-Hant" => "單元素大小預設", "en" => "Element Size Presets", "ja" => "要素サイズプリセット", "ko" => "요소 크기 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_pat_size_pop_open,
                    ) {
                        bucket_pattern_size_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket pattern element-size exact numeric input and quick presets.
#[component]
pub fn bucket_pattern_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 224) {
            NumberInput(
                id: bkt_pat_sz_exact,
                label: tr! { "zh-Hans" => "单元素大小 (px)", "zh-Hant" => "單元素大小 (px)", "en" => "Element Size (px)", "ja" => "要素サイズ (px)", "ko" => "요소 크기 (px)" },
                value: draft.bucket_pat_size_input,
                min: 1,
                max: 128,
                step: 1,
                precision: 1,
            ) => app.set_bucket_pattern_size(draft.bucket_pat_size_input)

            Row(gap: 4, align: center) {
                Button(id: bkt_pat_sz_2, label: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "2", "zh-Hant" => "2", "en" => "2", "ja" => "2", "ko" => "2" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(2.0)
                Button(id: bkt_pat_sz_4, label: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "4", "zh-Hant" => "4", "en" => "4", "ja" => "4", "ko" => "4" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(4.0)
                Button(id: bkt_pat_sz_8, label: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "8", "zh-Hant" => "8", "en" => "8", "ja" => "8", "ko" => "8" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(8.0)
                Button(id: bkt_pat_sz_16, label: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "16", "zh-Hant" => "16", "en" => "16", "ja" => "16", "ko" => "16" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(16.0)
                Button(id: bkt_pat_sz_32, label: tr! { "zh-Hans" => "32", "zh-Hant" => "32", "en" => "32", "ja" => "32", "ko" => "32" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "32", "zh-Hant" => "32", "en" => "32", "ja" => "32", "ko" => "32" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_size(32.0)
            }
        }
    }
}

/// Bucket pattern density precision scrub track + exact numeric & preset popover (brush-size style).
#[component]
pub fn bucket_pattern_density_control(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(width: 126, height: 28) {
            if draft.scrub_bucket_pat_density_active {
                Stack(variant: scrub_box_active, width: 126, height: 28) {}
            } else {
                Stack(variant: scrub_box, width: 126, height: 28) {}
                Watch(value: app.tools.bucket_pattern_density_pos) => draft.scrub_bucket_pat_density.set(app.tools.bucket_pattern_density_pos)
            }
            if !draft.bucket_pat_density_pop_open {
                Watch(value: app.tools.bucket_pattern_density_value) => draft.bucket_pat_density_input.set(app.tools.bucket_pattern_density_value)
            }
            Row(gap: 0, width: 126, height: 28, align: center) {
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "疏密程度",
                        "zh-Hant" => "疏密程度",
                        "en" => "Density",
                        "ja" => "密度",
                        "ko" => "밀도",
                    },
                    detail: tr! {
                        "zh-Hans" => "调节网点或网格的疏密占比（5%–95%），左右拖拽或滚动滚轮微调。",
                        "zh-Hant" => "調節網點或網格的疏密佔比（5%–95%），左右拖曳或滾動滾輪微調。",
                        "en" => "Adjust pattern density coverage (5%–95%). Drag horizontally or scroll to adjust.",
                        "ja" => "ドットやグリッドの密度（5%–95%）を調整します。左右ドラッグまたはホイールで微調整できます。",
                        "ko" => "점 또는 그리드의 밀도(5%–95%)를 조절합니다. 좌우 드래그 또는 휠로 미세 조절하세요.",
                    },
                ) {
                    Swipe(
                        id: scrub_bkt_pat_dens,
                        label: tr! { "zh-Hans" => "疏密", "zh-Hant" => "疏密", "en" => "Dens", "ja" => "密度", "ko" => "밀도" },
                        value: draft.scrub_bucket_pat_density,
                        min: 0,
                        max: 100,
                        axis: horizontal,
                        track: true,
                        continuous: true,
                        active: draft.scrub_bucket_pat_density_active,
                    ) {
                        Stack(width: 106, height: 28) {
                            WheelUp => app.step_bucket_pattern_density(5.0)
                            WheelDown => app.step_bucket_pattern_density(-5.0)
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "疏密", "zh-Hant" => "疏密", "en" => "Dens", "ja" => "密度", "ko" => "밀도" },
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                    Spacer
                                    Text(
                                        content: tr! { "zh-Hans" => "{v}%", "zh-Hant" => "{v}%", "en" => "{v}%", "ja" => "{v}%", "ko" => "{v}%"; v: app.tools.bucket_pattern_density },
                                        style: code,
                                        lines: 1,
                                    )
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_pat_density)
                            }
                        }
                    } => app.set_bucket_pattern_density_pos(draft.scrub_bucket_pat_density)
                }
                Divider
                Stack(width: 19, height: 26, align: center) {
                    PopoverButton(
                        id: bkt_pat_dens_pop_btn,
                        icon: "chevron.down",
                        font_size: 9,
                        label: tr! { "zh-Hans" => "疏密程度预设", "zh-Hant" => "疏密程度預設", "en" => "Density Presets", "ja" => "密度プリセット", "ko" => "밀도 프리셋" },
                        height: 19,
                        prominence: plain,
                        placement: below,
                        presented: draft.bucket_pat_density_pop_open,
                    ) {
                        bucket_pattern_density_popover(app: app)
                    }
                }
            }
        }
    }
}

/// Bucket pattern density exact numeric input and quick presets.
#[component]
pub fn bucket_pattern_density_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 224) {
            NumberInput(
                id: bkt_pat_dens_exact,
                label: tr! { "zh-Hans" => "疏密程度 (%)", "zh-Hant" => "疏密程度 (%)", "en" => "Density (%)", "ja" => "密度 (%)", "ko" => "밀도 (%)" },
                value: draft.bucket_pat_density_input,
                min: 5,
                max: 95,
                step: 5,
                precision: 0,
            ) => app.set_bucket_pattern_density(draft.bucket_pat_density_input)

            Row(gap: 4, align: center) {
                Button(id: bkt_pat_dn_15, label: tr! { "zh-Hans" => "15%", "zh-Hant" => "15%", "en" => "15%", "ja" => "15%", "ko" => "15%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "15", "zh-Hant" => "15", "en" => "15", "ja" => "15", "ko" => "15" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(15.0)
                Button(id: bkt_pat_dn_30, label: tr! { "zh-Hans" => "30%", "zh-Hant" => "30%", "en" => "30%", "ja" => "30%", "ko" => "30%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "30", "zh-Hant" => "30", "en" => "30", "ja" => "30", "ko" => "30" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(30.0)
                Button(id: bkt_pat_dn_50, label: tr! { "zh-Hans" => "50%", "zh-Hant" => "50%", "en" => "50%", "ja" => "50%", "ko" => "50%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "50", "zh-Hant" => "50", "en" => "50", "ja" => "50", "ko" => "50" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(50.0)
                Button(id: bkt_pat_dn_70, label: tr! { "zh-Hans" => "70%", "zh-Hant" => "70%", "en" => "70%", "ja" => "70%", "ko" => "70%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "70", "zh-Hant" => "70", "en" => "70", "ja" => "70", "ko" => "70" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(70.0)
                Button(id: bkt_pat_dn_85, label: tr! { "zh-Hans" => "85%", "zh-Hant" => "85%", "en" => "85%", "ja" => "85%", "ko" => "85%" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "85", "zh-Hant" => "85", "en" => "85", "ja" => "85", "ko" => "85" }, font_size: 12, lines: 1)
                } => app.set_bucket_pattern_density(85.0)
            }
        }
    }
}

/// Bucket fill inline precision controls (Pattern Element Size & Density when textured, Tolerance, Gap, AA popover, All Layers, Contiguous, Swallow Color Line).
#[component]
pub fn bucket_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_bucket_tol_active {
                Watch(value: app.tools.bucket_tolerance_pos) => draft.scrub_bucket_tol.set(app.tools.bucket_tolerance_pos)
            }
            if !draft.scrub_bucket_gap_active {
                Watch(value: app.tools.bucket_gap_pos) => draft.scrub_bucket_gap.set(app.tools.bucket_gap_pos)
            }

            Row(gap: 6, align: center) {
                if app.tools.bucket_texture != BucketTexture::Solid {
                    bucket_pattern_size_control(app: app)
                    bucket_pattern_density_control(app: app)
                    Divider
                }

                Stack(width: 106, height: 28) {
                    if draft.scrub_bucket_tol_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "油漆桶容差",
                            "zh-Hant" => "油漆桶容差",
                            "en" => "Fill Tolerance",
                            "ja" => "塗りつぶし許容値",
                            "ko" => "채우기 허용치",
                        },
                        detail: tr! {
                            "zh-Hans" => "控制油漆桶判定颜色相似的阈值（0–255），左右拖拽刻度条精细调节。",
                            "zh-Hant" => "控制油漆桶判定顏色相似的閾值（0–255），左右拖曳刻度條精細調節。",
                            "en" => "Set the color-similarity threshold (0–255) for bucket fill. Drag horizontally to adjust.",
                            "ja" => "近似色とみなして塗りつぶす閾値（0–255）を左右ドラッグで調整します。",
                            "ko" => "비슷한 색상으로 판별해 채울 임계값(0–255)을 좌우 드래그로 조절합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_bkt_tol,
                            label: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" },
                            value: draft.scrub_bucket_tol,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_bucket_tol_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "容差", "zh-Hant" => "容差", "en" => "Tol", "ja" => "許容", "ko" => "허용" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.bucket_tolerance }, style: code, lines: 1)
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_tol)
                            }
                        } => app.set_bucket_tolerance_pos(draft.scrub_bucket_tol)
                    }
                }

                Stack(width: 106, height: 28) {
                    if draft.scrub_bucket_gap_active {
                        Stack(variant: scrub_box_active, width: 106, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 106, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "闭合间隙",
                            "zh-Hant" => "閉合間隙",
                            "en" => "Close Gap",
                            "ja" => "隙間閉じ",
                            "ko" => "틈새 닫기",
                        },
                        detail: tr! {
                            "zh-Hans" => "填色时沿线头方向补齐缺口，不改动线稿。数值为最大连接距离（0–64 像素），设为 0 关闭。",
                            "zh-Hant" => "填色時沿線頭方向補齊缺口，不改動線稿。數值為最大連接距離（0–64 像素），設為 0 關閉。",
                            "en" => "Follow the direction of line ends to bridge gaps during filling without changing the line art. Set the maximum distance (0–64 px), or use 0 to turn this off.",
                            "ja" => "塗りつぶすときだけ線の端の向きに沿って隙間を閉じます。元の線画は変わりません。接続する最大距離（0～64 px）を指定し、0 で無効にします。",
                            "ko" => "채울 때 선 끝의 방향을 따라 틈을 메우며 원본 선화는 바꾸지 않습니다. 최대 연결 거리(0~64 px)를 지정하세요. 0으로 설정하면 꺼집니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_bkt_gap,
                            label: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" },
                            value: draft.scrub_bucket_gap,
                            min: 0,
                            max: 100,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.scrub_bucket_gap_active,
                        ) {
                            Column(gap: 0, width: 106, height: 26, align: center) {
                                Row(gap: 4, padding_x: 6, padding_y: 0, width: 106, height: 20, align: center) {
                                    Text(content: tr! { "zh-Hans" => "间隙", "zh-Hant" => "間隙", "en" => "Gap", "ja" => "隙間", "ko" => "틈새" }, style: caption, emphasis: secondary, lines: 1)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "{v} px", "zh-Hant" => "{v} px", "en" => "{v} px", "ja" => "{v} px", "ko" => "{v} px"; v: app.tools.bucket_fill_gap }, style: code, lines: 1)
                                }
                                scrub_tick_track(pos: draft.scrub_bucket_gap)
                            }
                        } => app.set_bucket_gap_pos(draft.scrub_bucket_gap)
                    }
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "填充抗锯齿",
                        "zh-Hant" => "填充抗鋸齒",
                        "en" => "Fill Antialiasing",
                        "ja" => "塗りつぶしアンチエイリアス",
                        "ko" => "채우기 안티앨리어싱",
                    },
                    detail: tr! {
                        "zh-Hans" => "设置填充色块边缘的柔化等级（0–9），0 级保留锐利像素边缘。",
                        "zh-Hant" => "設定填充色塊邊緣的柔化等級（0–9），0 級保留銳利像素邊緣。",
                        "en" => "Adjust edge smoothing (0–9) for filled regions; 0 keeps hard pixel boundaries.",
                        "ja" => "塗りつぶし境界の滑らかさ（0–9）を設定します。0 は硬いピクセル境界を保ちます。",
                        "ko" => "채워진 영역 가장자리의 부드러움(0–9)을 설정합니다. 0은 픽셀 경계를 유지합니다.",
                    },
                ) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 0, padding_x: 5, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: bkt_aa_pop,
                                icon: "assets/icons/antialias.svg",
                                label: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" },
                                height: 24,
                                prominence: plain,
                                placement: below,
                                presented: draft.bkt_aa_pop_open,
                            ) {
                                bucket_aa_popover(app: app)
                            }
                            if app.tools.bucket_antialias_level == 0 {
                                Button(
                                    id: bkt_aa_0,
                                    label: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 关闭", "zh-Hant" => "抗鋸齒: 關閉", "en" => "AA: Off", "ja" => "AA: 切", "ko" => "AA: 끔" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 3 {
                                Button(
                                    id: bkt_aa_std,
                                    label: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 标准", "zh-Hant" => "抗鋸齒: 標準", "en" => "AA: Std", "ja" => "AA: 標準", "ko" => "AA: 표준" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else if app.tools.bucket_antialias_level <= 6 {
                                Button(
                                    id: bkt_aa_sm,
                                    label: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 平滑", "zh-Hant" => "抗鋸齒: 平滑", "en" => "AA: Smooth", "ja" => "AA: 滑らか", "ko" => "AA: 부드럽게" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            } else {
                                Button(
                                    id: bkt_aa_sf,
                                    label: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                    height: 24,
                                    variant: bare_tab_active,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "抗锯齿: 柔和", "zh-Hant" => "抗鋸齒: 柔和", "en" => "AA: Soft", "ja" => "AA: ソフト", "ko" => "AA: 소프트" },
                                        font_size: 12,
                                        lines: 1,
                                    )
                                } => draft.bkt_aa_pop_open.toggle()
                            }
                        }
                    }
                }

                Divider

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "跨层采样",
                        "zh-Hant" => "跨層採樣",
                        "en" => "Sample All Layers",
                        "ja" => "他レイヤーを参照",
                        "ko" => "모든 레이어 참조",
                    },
                    detail: tr! {
                        "zh-Hans" => "参考所有可见图层的线条边界进行填色，关闭则仅检测当前图层。",
                        "zh-Hant" => "參考所有可見圖層的線條邊界進行填色，關閉則僅偵測目前圖層。",
                        "en" => "Refer to all visible layers for fill boundaries; disable to sample only the active layer.",
                        "ja" => "すべての表示レイヤーを境界として塗りつぶします。オフでは現在のレイヤーのみ参照します。",
                        "ko" => "표시된 모든 레이어의 선 경계를 참조해 채웁니다. 끄면 현재 레이어만 감지합니다.",
                    },
                ) {
                    Switch(
                        id: bkt_all_layers,
                        label: tr! { "zh-Hans" => "跨层", "zh-Hant" => "跨層", "en" => "All", "ja" => "全層", "ko" => "전체" },
                        checked: app.tools.bucket_sample_all_layers,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "连续填充",
                        "zh-Hant" => "連續填充",
                        "en" => "Contiguous Fill",
                        "ja" => "隣接ピクセルのみ",
                        "ko" => "인접 영역만 채우기",
                    },
                    detail: tr! {
                        "zh-Hans" => "仅在相邻像素间扩散填充，关闭后会一次性匹配并替换整幅画布相近色。",
                        "zh-Hant" => "僅在相鄰像素間擴散填充，關閉後會一次匹配並取代整幅畫布相近色。",
                        "en" => "Limit fill to adjacent connected pixels; disable to replace matching colors across the canvas.",
                        "ja" => "連続した隣接領域だけを塗りつぶします。オフではキャンバス全体の近似色を置換します。",
                        "ko" => "연결된 인접 픽셀만 채웁니다. 끄면 캔버스 전체의 유사 색상을 한 번에 바꿉니다.",
                    },
                ) {
                    Switch(
                        id: bkt_contig,
                        label: tr! { "zh-Hans" => "连续", "zh-Hant" => "連續", "en" => "Contig", "ja" => "隣接", "ko" => "인접" },
                        checked: app.tools.bucket_contiguous,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                Tooltip(
                    content: tr! {
                        "zh-Hans" => "吞并色线",
                        "zh-Hant" => "吞併色線",
                        "en" => "Swallow Color Line",
                        "ja" => "色線を塗りつぶす",
                        "ko" => "색선 포함 채우기",
                    },
                    detail: tr! {
                        "zh-Hans" => "填色时自动吞并指定色线并消除描线白边，专为赛璐璐色线流程打造。",
                        "zh-Hant" => "填色時自動吞併指定色線並消除描線白邊，專為賽璐璐色線流程打造。",
                        "en" => "Absorb designated color guide lines while filling to eliminate white fringes in cel shading.",
                        "ja" => "指定の色トレース線を自動で取り込んで塗り、セル画の塗り残しや白縁を防ぎます。",
                        "ko" => "채우기 시 지정된 색선을 함께 덮어 셀 채색 경계의 흰 틈을 없앱니다.",
                    },
                ) {
                    Switch(
                        id: bkt_swallow,
                        label: tr! { "zh-Hans" => "吞色线", "zh-Hant" => "吞色線", "en" => "Swallow", "ja" => "色線", "ko" => "색선" },
                        checked: app.tools.bucket_swallow_color_line,
                        style: checkbox,
                    ) => app.set_bucket_params(
                        app.tools.bucket_tolerance,
                        app.tools.bucket_fill_gap,
                        app.tools.bucket_antialias_level,
                        app.tools.bucket_sample_all_layers,
                        app.tools.bucket_contiguous,
                        app.tools.bucket_swallow_color_line,
                        app.tools.bucket_swallow_mode,
                    )
                }

                if app.tools.bucket_swallow_color_line {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "色线模式",
                            "zh-Hant" => "色線模式",
                            "en" => "Color Line Mode",
                            "ja" => "色線モード",
                            "ko" => "색선 모드",
                        },
                        detail: tr! {
                            "zh-Hans" => "指定填色时自动吞并的色线类型，可选择蓝色、绿色、红色或全部色线。",
                            "zh-Hant" => "指定填色時自動吞併的色線類型，可選擇藍色、綠色、紅色或全部色線。",
                            "en" => "Choose which color trace lines to absorb during fill: blue, green, red, or all.",
                            "ja" => "塗りつぶし時に取り込む色線の色（青・緑・赤・すべて）を選択します。",
                            "ko" => "채우기 시 함께 덮을 색선 색상(파랑·초록·빨강·전체)을 선택합니다.",
                        },
                    ) {
                        Picker(
                            id: bkt_swallow_mode,
                            label: tr! { "zh-Hans" => "色线模式", "zh-Hant" => "色線模式", "en" => "Line Mode", "ja" => "色線モード", "ko" => "색선 모드" },
                            selected: app.tools.bucket_swallow_mode,
                            style: menu,
                            label_hidden: true,
                        ) => app.set_bucket_params(
                            app.tools.bucket_tolerance,
                            app.tools.bucket_fill_gap,
                            app.tools.bucket_antialias_level,
                            app.tools.bucket_sample_all_layers,
                            app.tools.bucket_contiguous,
                            app.tools.bucket_swallow_color_line,
                            app.tools.bucket_swallow_mode,
                        )
                    }
                }
            }
        }
    }
}

/// Bucket antialias popover: 4 quick tiers + full 0..=9 fine slider.
#[component]
pub fn bucket_aa_popover(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 4, padding: 10, width: 224) {
            if app.tools.bucket_antialias_level == 0 {
                Button(id: bkt_aa_opt_0_on, label: tr! { "zh-Hans" => "无抗锯齿 (二值 · 0)", "zh-Hant" => "無抗鋸齒 (二值 · 0)", "en" => "Off (Binary · 0)", "ja" => "なし (二値 · 0)", "ko" => "끄기 (이진 · 0)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 0, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_0_off, label: tr! { "zh-Hans" => "无抗锯齿 (二值 · 0)", "zh-Hant" => "無抗鋸齒 (二值 · 0)", "en" => "Off (Binary · 0)", "ja" => "なし (二値 · 0)", "ko" => "끄기 (이진 · 0)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 0, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }
            if app.tools.bucket_antialias_level >= 1 && app.tools.bucket_antialias_level <= 3 {
                Button(id: bkt_aa_opt_2_on, label: tr! { "zh-Hans" => "标准 (2)", "zh-Hant" => "標準 (2)", "en" => "Standard (2)", "ja" => "標準 (2)", "ko" => "표준 (2)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 2, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_2_off, label: tr! { "zh-Hans" => "标准 (2)", "zh-Hant" => "標準 (2)", "en" => "Standard (2)", "ja" => "標準 (2)", "ko" => "표준 (2)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 2, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }
            if app.tools.bucket_antialias_level >= 4 && app.tools.bucket_antialias_level <= 6 {
                Button(id: bkt_aa_opt_5_on, label: tr! { "zh-Hans" => "平滑 (5)", "zh-Hant" => "平滑 (5)", "en" => "Smooth (5)", "ja" => "滑らか (5)", "ko" => "부드럽게 (5)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 5, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_5_off, label: tr! { "zh-Hans" => "平滑 (5)", "zh-Hant" => "平滑 (5)", "en" => "Smooth (5)", "ja" => "滑らか (5)", "ko" => "부드럽게 (5)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 5, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }
            if app.tools.bucket_antialias_level >= 7 {
                Button(id: bkt_aa_opt_9_on, label: tr! { "zh-Hans" => "柔和 (9)", "zh-Hant" => "柔和 (9)", "en" => "Soft (9)", "ja" => "ソフト (9)", "ko" => "소프트 (9)" }, width: fill, height: 26, variant: popover_item_active) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 9, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            } else {
                Button(id: bkt_aa_opt_9_off, label: tr! { "zh-Hans" => "柔和 (9)", "zh-Hant" => "柔和 (9)", "en" => "Soft (9)", "ja" => "ソフト (9)", "ko" => "소프트 (9)" }, width: fill, height: 26, prominence: plain, variant: popover_item_idle) => app.set_bucket_params(app.tools.bucket_tolerance, app.tools.bucket_fill_gap, 9, app.tools.bucket_sample_all_layers, app.tools.bucket_contiguous, app.tools.bucket_swallow_color_line, app.tools.bucket_swallow_mode)
            }

            Divider

            Row(gap: 6, align: center) {
                Text(content: tr! { "zh-Hans" => "级别", "zh-Hant" => "級別", "en" => "Level", "ja" => "レベル", "ko" => "단계" }, style: caption, emphasis: secondary, lines: 1)
                Slider(
                    id: bkt_aa_fine,
                    label: tr! { "zh-Hans" => "抗锯齿级别", "zh-Hant" => "抗鋸齒級別", "en" => "Antialias Level", "ja" => "アンチエイリアス強度", "ko" => "안티앨리어싱 단계" },
                    label_hidden: true,
                    current: app.tools.bucket_antialias_level,
                    continuous: true,
                    min: 0,
                    max: 9,
                    step: 1,
                ) => app.set_bucket_params(
                    app.tools.bucket_tolerance,
                    app.tools.bucket_fill_gap,
                    app.tools.bucket_antialias_level,
                    app.tools.bucket_sample_all_layers,
                    app.tools.bucket_contiguous,
                    app.tools.bucket_swallow_color_line,
                    app.tools.bucket_swallow_mode,
                )
                Text(content: tr! { "zh-Hans" => "{v}", "zh-Hant" => "{v}", "en" => "{v}", "ja" => "{v}", "ko" => "{v}"; v: app.tools.bucket_antialias_level }, style: code, lines: 1)
            }
        }
    }
}

/// Rotate View inline precision scrub control (-180°..=180°, zero snapback) + 0° reset.
#[component]
pub fn rotate_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_view_rotation_active {
                Watch(value: app.view.rotation_deg) => draft.scrub_view_rotation.set(app.view.rotation_deg)
            }

            Row(gap: 8, align: center) {
                Stack(width: 112, height: 28) {
                    if draft.scrub_view_rotation_active {
                        Stack(variant: scrub_box_active, width: 112, height: 28) {}
                    } else {
                        Stack(variant: scrub_box, width: 112, height: 28) {}
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "视图旋转角度",
                            "zh-Hant" => "檢視旋轉角度",
                            "en" => "View Rotation Angle",
                            "ja" => "表示回転角度",
                            "ko" => "보기 회전 각도",
                        },
                        detail: tr! {
                            "zh-Hans" => "左右拖拽在 -180° 至 180° 间平滑旋转画布预览角度，不修改像素。",
                            "zh-Hant" => "左右拖曳在 -180° 至 180° 間平滑旋轉畫布預覽角度，不修改像素。",
                            "en" => "Drag horizontally to smoothly rotate the canvas view between -180° and 180° non-destructively.",
                            "ja" => "左右ドラッグでキャンバスの表示角度を -180° から 180° の間で滑らかに回転します。",
                            "ko" => "좌우 드래그로 -180°에서 180° 사이에서 캔버스 표시 각도를 부드럽게 회전합니다.",
                        },
                    ) {
                        Swipe(
                            id: scrub_rot_deg,
                            label: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                            value: draft.scrub_view_rotation,
                            min: -180,
                            max: 180,
                            axis: horizontal,
                            distance: 180,
                            continuous: true,
                            active: draft.scrub_view_rotation_active,
                        ) {
                            Row(gap: 4, padding_x: 8, padding_y: 0, width: 112, height: 26, align: center) {
                                Text(
                                    content: tr! { "zh-Hans" => "角度", "zh-Hant" => "角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                                Spacer
                                Text(
                                    content: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.view.rotation_deg_int },
                                    style: code,
                                    lines: 1,
                                )
                            }
                        } => app.set_view_rotation(draft.scrub_view_rotation)
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "重置旋转为 0°",
                        "zh-Hant" => "重設旋轉為 0°",
                        "en" => "Reset Rotation to 0°",
                        "ja" => "回転を 0° にリセット",
                        "ko" => "회전 각도 0° 초기화",
                    },
                    detail: tr! {
                        "zh-Hans" => "将画布视图旋转角度一键归零，恢复水平正向显示。",
                        "zh-Hant" => "將畫布檢視旋轉角度一鍵歸零，恢復水平正向顯示。",
                        "en" => "Reset the canvas view rotation back to upright 0° immediately.",
                        "ja" => "キャンバスの表示回転角度を 0° に戻し、水平表示へ復帰します。",
                        "ko" => "캔버스 보기 회전 각도를 즉시 0°로 되돌려 정방향으로 표시합니다.",
                    },
                ) {
                    Button(
                        id: rot_reset,
                        label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                        height: 26,
                        variant: sharp_btn,
                    ) => app.set_view_rotation(0.0)
                }
            }
        }
    }
}

/// Text tool Photoshop-grade inline typography bar:
/// Font selector, B/I/U/S style toggles, Font Size (6..=1000 + 8 presets),
/// Line Height (0.5..=3.0), Letter Spacing (-100..=200), Text Color swatch,
/// Alignment (Left/Center/Right), Orientation (Horizontal/Vertical), Antialias,
/// Stroke toggle + Stroke Color + Stroke Width (0.5..=20.0), Rotation Angle (-180..=180 + 0° reset),
/// and Cube 3D Art Text launcher.
#[component]
pub fn text_options_inline(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            if !draft.scrub_text_font_size_active {
                Watch(value: app.text_tool.font_size) => draft.scrub_text_font_size.set(app.text_tool.font_size)
            }
            if !draft.text_size_pop_open {
                Watch(value: app.text_tool.font_size) => draft.text_size_input.set(app.text_tool.font_size)
            }
            if !draft.scrub_text_line_height_active {
                Watch(value: app.text_tool.line_height) => draft.scrub_text_line_height.set(app.text_tool.line_height)
            }
            if !draft.scrub_text_letter_spacing_active {
                Watch(value: app.text_tool.letter_spacing) => draft.scrub_text_letter_spacing.set(app.text_tool.letter_spacing)
            }
            if !draft.scrub_text_stroke_width_active {
                Watch(value: app.text_tool.stroke_width) => draft.scrub_text_stroke_width.set(app.text_tool.stroke_width)
            }
            if !draft.scrub_text_rotation_active {
                Watch(value: app.text_tool.rotation_deg) => draft.scrub_text_rotation.set(app.text_tool.rotation_deg)
            }

            Row(gap: 6, align: center) {
                // 1. Font Family Picker trigger
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "选择字体",
                        "zh-Hant" => "選擇字體",
                        "en" => "Choose Font",
                        "ja" => "フォントを選択",
                        "ko" => "글꼴 선택",
                    },
                    detail: tr! {
                        "zh-Hans" => "打开字体选择器切换当前文本工具所使用的系统字族与样式。",
                        "zh-Hant" => "開啟字體選擇器切換目前文字工具所使用的系統字族與樣式。",
                        "en" => "Open the font picker to select any installed system typeface for the Text tool.",
                        "ja" => "フォントピッカーを開いてテキストツールで使用する書体を切り替えます。",
                        "ko" => "글꼴 선택기를 열어 텍스트 도구에서 사용할 시스템 서체를 변경합니다.",
                    },
                ) {
                    Button(
                        id: txt_font_btn,
                        label: app.text_tool.font_family,
                        icon: "assets/icons/tool_text.svg",
                        height: 26,
                        variant: sharp_btn,
                    ) => app.open_dialog(DialogKind::FontPicker)
                }

                // 2. Character style toggles (B / I / U / S)
                Stack(variant: topbar_ctrl_box, height: 28) {
                    Row(gap: 0, padding_x: 0, padding_y: 0, height: 26, align: center) {
                        if app.text_tool.bold {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "粗体",
                                    "zh-Hant" => "粗體",
                                    "en" => "Bold",
                                    "ja" => "太字",
                                    "ko" => "굵게",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换加粗字重（或仿粗体）。",
                                    "zh-Hant" => "切換加粗字重（或仿粗體）。",
                                    "en" => "Toggle bold weight (or faux bold).",
                                    "ja" => "太字（または擬似ボールド）を切り替えます。",
                                    "ko" => "굵게 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_bold_on,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    false,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "粗体",
                                    "zh-Hant" => "粗體",
                                    "en" => "Bold",
                                    "ja" => "太字",
                                    "ko" => "굵게",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换加粗字重（或仿粗体）。",
                                    "zh-Hant" => "切換加粗字重（或仿粗體）。",
                                    "en" => "Toggle bold weight (or faux bold).",
                                    "ja" => "太字（または擬似ボールド）を切り替えます。",
                                    "ko" => "굵게 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_bold_off,
                                    label: tr! { "zh-Hans" => "B", "zh-Hant" => "B", "en" => "B", "ja" => "B", "ko" => "B" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    true,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        }
                        Divider
                        if app.text_tool.italic {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "斜体",
                                    "zh-Hant" => "斜體",
                                    "en" => "Italic",
                                    "ja" => "斜体",
                                    "ko" => "기울임꼴",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换斜体字形（或仿斜体）。",
                                    "zh-Hant" => "切換斜體字形（或仿斜體）。",
                                    "en" => "Toggle italic style (or faux italic).",
                                    "ja" => "斜体（または擬似イタリック）を切り替えます。",
                                    "ko" => "기울임꼴 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_italic_on,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    false,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "斜体",
                                    "zh-Hant" => "斜體",
                                    "en" => "Italic",
                                    "ja" => "斜体",
                                    "ko" => "기울임꼴",
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换斜体字形（或仿斜体）。",
                                    "zh-Hant" => "切換斜體字形（或仿斜體）。",
                                    "en" => "Toggle italic style (or faux italic).",
                                    "ja" => "斜体（または擬似イタリック）を切り替えます。",
                                    "ko" => "기울임꼴 스타일을 전환합니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_italic_off,
                                    label: tr! { "zh-Hans" => "I", "zh-Hant" => "I", "en" => "I", "ja" => "I", "ko" => "I" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    true,
                                    app.text_tool.underline,
                                    app.text_tool.strikethrough,
                                )
                            }
                        }
                        Divider
                        if app.text_tool.underline {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "下划线",
                                    "zh-Hant" => "底線",
                                    "en" => "Underline",
                                    "ja" => "下線",
                                    "ko" => "밑줄",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消下划线。",
                                    "zh-Hant" => "為文字加入或取消底線。",
                                    "en" => "Toggle underline decoration on the text.",
                                    "ja" => "テキストの下線を切り替えます。",
                                    "ko" => "텍스트 밑줄을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_underline_on,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    false,
                                    app.text_tool.strikethrough,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "下划线",
                                    "zh-Hant" => "底線",
                                    "en" => "Underline",
                                    "ja" => "下線",
                                    "ko" => "밑줄",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消下划线。",
                                    "zh-Hant" => "為文字加入或取消底線。",
                                    "en" => "Toggle underline decoration on the text.",
                                    "ja" => "テキストの下線を切り替えます。",
                                    "ko" => "텍스트 밑줄을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_underline_off,
                                    label: tr! { "zh-Hans" => "U", "zh-Hant" => "U", "en" => "U", "ja" => "U", "ko" => "U" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    true,
                                    app.text_tool.strikethrough,
                                )
                            }
                        }
                        Divider
                        if app.text_tool.strikethrough {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "删除线",
                                    "zh-Hant" => "刪除線",
                                    "en" => "Strikethrough",
                                    "ja" => "取り消し線",
                                    "ko" => "취소선",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消删除线。",
                                    "zh-Hant" => "為文字加入或取消刪除線。",
                                    "en" => "Toggle strikethrough decoration on the text.",
                                    "ja" => "テキストの取り消し線を切り替えます。",
                                    "ko" => "텍스트 취소선을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_strike_on,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    variant: view_toggle_active,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    false,
                                )
                            }
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "删除线",
                                    "zh-Hant" => "刪除線",
                                    "en" => "Strikethrough",
                                    "ja" => "取り消し線",
                                    "ko" => "취소선",
                                },
                                detail: tr! {
                                    "zh-Hans" => "为文本添加或取消删除线。",
                                    "zh-Hant" => "為文字加入或取消刪除線。",
                                    "en" => "Toggle strikethrough decoration on the text.",
                                    "ja" => "テキストの取り消し線を切り替えます。",
                                    "ko" => "텍스트 취소선을 켜거나 끕니다.",
                                },
                            ) {
                                Button(
                                    id: top_txt_strike_off,
                                    label: tr! { "zh-Hans" => "S", "zh-Hant" => "S", "en" => "S", "ja" => "S", "ko" => "S" },
                                    height: 26,
                                    prominence: plain,
                                    variant: view_toggle_idle,
                                ) => app.set_text_tool_decorations(
                                    app.text_tool.bold,
                                    app.text_tool.italic,
                                    app.text_tool.underline,
                                    true,
                                )
                            }
                        }
                    }
                }

                // 3. Font Size (6..=1000): scrubbable label + exact NumberInput + presets popover
                Stack(variant: topbar_ctrl_box, height: 28) {
                    Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "字号大小",
                                "zh-Hant" => "字號大小",
                                "en" => "Font Size",
                                "ja" => "フォントサイズ",
                                "ko" => "글자 크기",
                            },
                            detail: tr! {
                                "zh-Hans" => "设置文字像素高度（6–1000），左右拖拽标签或输入精确数值调节。",
                                "zh-Hant" => "設定文字像素高度（6–1000），左右拖曳標籤或輸入精確數值調節。",
                                "en" => "Set text height in pixels (6–1000). Drag the label horizontally or enter an exact value.",
                                "ja" => "文字サイズを 6–1000 px で設定します。ラベルの左右ドラッグや直接入力で調整できます。",
                                "ko" => "텍스트 크기를 6–1000px로 설정합니다. 레이블을 좌우 드래그하거나 직접 입력하세요.",
                            },
                        ) {
                            Swipe(
                                id: scrub_txt_size,
                                label: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                value: draft.scrub_text_font_size,
                                min: 6,
                                max: 1000,
                                axis: horizontal,
                                distance: 160,
                                continuous: true,
                                active: draft.scrub_text_font_size_active,
                            ) {
                                OnCommit => app.commit_text_tool_style(
                                    draft.scrub_text_font_size,
                                    app.text_tool.line_height,
                                    app.text_tool.letter_spacing,
                                    app.text_tool.align,
                                    app.text_tool.orientation,
                                    app.text_tool.antialias,
                                    app.text_tool.stroke_enabled,
                                    app.text_tool.stroke_color_argb,
                                    app.text_tool.stroke_width,
                                )
                                Text(
                                    content: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                    style: caption,
                                    emphasis: secondary,
                                    lines: 1,
                                )
                            } => app.preview_text_tool_style(
                                draft.scrub_text_font_size,
                                app.text_tool.line_height,
                                app.text_tool.letter_spacing,
                                app.text_tool.align,
                                app.text_tool.orientation,
                                app.text_tool.antialias,
                                app.text_tool.stroke_enabled,
                                app.text_tool.stroke_color_argb,
                                app.text_tool.stroke_width,
                            )
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "字号数值",
                                "zh-Hant" => "字號數值",
                                "en" => "Font Size Value",
                                "ja" => "フォントサイズ数値",
                                "ko" => "글자 크기 수치",
                            },
                            detail: tr! {
                                "zh-Hans" => "直接输入或步进调整字号（6–1000 px），实时更新画布文字预览。",
                                "zh-Hant" => "直接輸入或步進調整字號（6–1000 px），即時更新畫布文字預覽。",
                                "en" => "Type or step the exact font size (6–1000 px) with live canvas preview.",
                                "ja" => "フォントサイズ（6–1000 px）を数値入力または増減ボタンで正確に指定します。",
                                "ko" => "글자 크기(6–1000 px)를 직접 입력하거나 증감 버튼으로 정확히 조절합니다.",
                            },
                        ) {
                            NumberInput(
                                id: top_txt_size,
                                label: tr! { "zh-Hans" => "字号", "zh-Hant" => "字號", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                label_hidden: true,
                                value: draft.scrub_text_font_size,
                                min: 6,
                                max: 1000,
                                step: 1,
                                precision: 0,
                            ) => app.set_text_tool_style(
                                draft.scrub_text_font_size,
                                app.text_tool.line_height,
                                app.text_tool.letter_spacing,
                                app.text_tool.align,
                                app.text_tool.orientation,
                                app.text_tool.antialias,
                                app.text_tool.stroke_enabled,
                                app.text_tool.stroke_color_argb,
                                app.text_tool.stroke_width,
                            )
                        }
                        Divider
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "常用字号预设",
                                "zh-Hant" => "常用字號預設",
                                "en" => "Font Size Presets",
                                "ja" => "定番サイズプリセット",
                                "ko" => "글자 크기 프리셋",
                            },
                            detail: tr! {
                                "zh-Hans" => "展开常用漫画对白与标题字号快捷预设，一键切换尺寸。",
                                "zh-Hant" => "展開常用漫畫對白與標題字號快捷預設，一鍵切換尺寸。",
                                "en" => "Open quick font size presets for dialogue and titles.",
                                "ja" => "漫画のセリフや見出しによく使うフォントサイズを素早く選択します。",
                                "ko" => "만화 대사와 제목에 자주 쓰는 글자 크기 프리셋을 엽니다.",
                            },
                        ) {
                            PopoverButton(
                                id: txt_size_pop_btn,
                                icon: "chevron.down",
                                font_size: 9,
                                label: tr! { "zh-Hans" => "字号预设", "zh-Hant" => "字號預設", "en" => "Size Presets", "ja" => "サイズプリセット", "ko" => "크기 프리셋" },
                                height: 19,
                                prominence: plain,
                                placement: below,
                                presented: draft.text_size_pop_open,
                            ) {
                                text_size_popover(app: app)
                            }
                        }
                    }
                }

                // 4. Text Fill Color swatch (synced with primary color)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "文字颜色",
                        "zh-Hant" => "文字顏色",
                        "en" => "Text Color",
                        "ja" => "文字色",
                        "ko" => "텍스트 색상",
                    },
                    detail: tr! {
                        "zh-Hans" => "直接选择文字填充色，实时同步当前前景色与画布文字预览。",
                        "zh-Hant" => "直接選擇文字填色，即時同步目前前景色與畫布文字預覽。",
                        "en" => "Pick the text fill color directly, synced live with the foreground color and canvas preview.",
                        "ja" => "文字の塗り色を設定し、描画色とキャンバスプレビューへリアルタイム反映します。",
                        "ko" => "텍스트 채우기 색상을 직접 선택해 전경색 및 캔버스 미리보기와 실시간 동기화합니다.",
                    },
                ) {
                    ColorPicker(
                        id: top_txt_color,
                        label: tr! { "zh-Hans" => "文字颜色", "zh-Hant" => "文字顏色", "en" => "Text Color", "ja" => "文字色", "ko" => "텍스트 색상" },
                        label_hidden: true,
                        width: 22,
                        height: 22,
                        corner: 1,
                        current: app.color.primary_argb,
                    ) => app.set_text_tool_color(app.color.primary_argb)
                }

                Divider

                // 5. Text Alignment (Left / Center / Right)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "文本对齐",
                        "zh-Hant" => "文字對齊",
                        "en" => "Text Alignment",
                        "ja" => "テキスト揃え",
                        "ko" => "텍스트 정렬",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换左对齐、居中或右对齐，控制多行对白与标题的版式重心。",
                        "zh-Hant" => "切換靠左、置中或靠右對齊，控制多行對白與標題的版式重心。",
                        "en" => "Switch between left, center, and right alignment for multi-line dialogue and titles.",
                        "ja" => "左揃え・中央揃え・右揃えを切り替え、複数行のレイアウトを整えます。",
                        "ko" => "왼쪽, 가운데, 오른쪽 정렬을 전환해 여러 줄 대사와 제목의 배치를 맞춥니다.",
                    },
                ) {
                    Picker(
                        id: top_txt_align,
                        label: tr! { "zh-Hans" => "对齐", "zh-Hant" => "對齊", "en" => "Align", "ja" => "揃え", "ko" => "정렬" },
                        selected: app.text_tool.align,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                }

                // 6. Writing Orientation (Horizontal / Vertical)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "排版方向",
                        "zh-Hant" => "排版方向",
                        "en" => "Writing Direction",
                        "ja" => "文字方向",
                        "ko" => "글자 방향",
                    },
                    detail: tr! {
                        "zh-Hans" => "切换横排与日式漫画竖排排版，适配不同漫画分镜对话框。",
                        "zh-Hant" => "切換橫排與日式漫畫豎排排版，適配不同漫畫分鏡對話框。",
                        "en" => "Switch between horizontal layout and traditional vertical manga lettering.",
                        "ja" => "横書きと漫画のフキダシに適した縦書き組版を切り替えます。",
                        "ko" => "가로쓰기와 만화 말풍선에 맞는 세로쓰기 조판 방향을 전환합니다.",
                    },
                ) {
                    Picker(
                        id: top_txt_orient,
                        label: tr! { "zh-Hans" => "方向", "zh-Hant" => "方向", "en" => "Direction", "ja" => "向き", "ko" => "방향" },
                        selected: app.text_tool.orientation,
                        style: segmented,
                        label_hidden: true,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                }

                Divider

                // 7. Character & Paragraph Typography Popover (Line Height, Tracking, Rotation, AA, Stroke, 3D Text)
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "排版与描边",
                        "zh-Hant" => "排版與描邊",
                        "en" => "Typography & Stroke",
                        "ja" => "文字組み・縁取り",
                        "ko" => "조판 및 외곽선",
                    },
                    detail: tr! {
                        "zh-Hans" => "展开调节行高、字距、旋转角度、抗锯齿、文字描边与 3D 艺术字。",
                        "zh-Hant" => "展開調節行高、字距、旋轉角度、抗鋸齒、文字描邊與 3D 藝術字。",
                        "en" => "Adjust line height, tracking, rotation, antialiasing, stroke, and 3D text.",
                        "ja" => "行間・字間・回転・アンチエイリアス・縁取り・3D テキストを設定します。",
                        "ko" => "줄 간격, 자간, 회전, 안티앨리어싱, 외곽선 및 3D 아트를 조절합니다.",
                    },
                ) {
                    Stack(variant: topbar_ctrl_box, height: 28) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 26, align: center) {
                            PopoverButton(
                                id: txt_typo_pop_btn,
                                label: tr! { "zh-Hans" => "排版", "zh-Hant" => "排版", "en" => "Type", "ja" => "文字組み", "ko" => "조판" },
                                icon: "chevron.down",
                                height: 26,
                                prominence: plain,
                                placement: below,
                                presented: draft.text_typo_pop_open,
                            ) {
                                text_typography_popover(app: app)
                            }
                            if app.text_tool.stroke_enabled {
                                Button(
                                    id: txt_typo_badge_stroke,
                                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁", "ko" => "외곽선" },
                                    height: 24,
                                    variant: sharp_toggle_on,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁", "ko" => "외곽선" },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.text_typo_pop_open.toggle()
                            }
                            if app.text_tool.rotation_deg > 0.05 || app.text_tool.rotation_deg < -0.05 {
                                Button(
                                    id: txt_typo_badge_rot,
                                    label: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                    height: 24,
                                    variant: sharp_toggle_on,
                                ) {
                                    Text(
                                        content: tr! { "zh-Hans" => "{deg}°", "zh-Hant" => "{deg}°", "en" => "{deg}°", "ja" => "{deg}°", "ko" => "{deg}°"; deg: app.text_tool.rotation_deg },
                                        font_size: 11,
                                        lines: 1,
                                    )
                                } => draft.text_typo_pop_open.toggle()
                            }
                        }
                    }
                }

                if app.features.plugins && app.plugins.has_menu_text {
                    ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                        if item.target_menu == "text" {
                            Button(
                                id: txt_plg_action,
                                label: item.label,
                                icon: "assets/icons/plugin.svg",
                                height: 26,
                                variant: sharp_btn,
                            ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                        }
                    }
                }
            }
        }
    }
}

/// Photoshop-style Character & Paragraph popover: Line Height, Tracking, Rotation, Antialias, Stroke, and Cube 3D Text.
#[component]
pub fn text_typography_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 10, padding: 12, width: 272) {
            // Line Height (0.5..=3.0)
            Row(gap: 8, align: center) {
                Swipe(
                    id: scrub_txt_lh,
                    label: tr! { "zh-Hans" => "行高", "zh-Hant" => "行高", "en" => "Line Height", "ja" => "行間", "ko" => "줄 간격" },
                    value: draft.scrub_text_line_height,
                    min: 0.5,
                    max: 3,
                    axis: horizontal,
                    distance: 120,
                    continuous: true,
                    active: draft.scrub_text_line_height_active,
                ) {
                    OnCommit => app.commit_text_tool_style(
                        app.text_tool.font_size,
                        draft.scrub_text_line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "行高", "zh-Hant" => "行高", "en" => "Line Height", "ja" => "行間", "ko" => "줄 간격" },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                } => app.preview_text_tool_style(
                    app.text_tool.font_size,
                    draft.scrub_text_line_height,
                    app.text_tool.letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
                Spacer
                NumberInput(
                    id: top_txt_lh,
                    label: tr! { "zh-Hans" => "行高", "zh-Hant" => "行高", "en" => "Line Height", "ja" => "行間", "ko" => "줄 간격" },
                    label_hidden: true,
                    value: draft.scrub_text_line_height,
                    min: 0.5,
                    max: 3,
                    step: 0.05,
                    precision: 2,
                ) => app.set_text_tool_style(
                    app.text_tool.font_size,
                    draft.scrub_text_line_height,
                    app.text_tool.letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
            }

            // Letter Spacing (-100..=200)
            Row(gap: 8, align: center) {
                Swipe(
                    id: scrub_txt_ls,
                    label: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Tracking", "ja" => "字間", "ko" => "자간" },
                    value: draft.scrub_text_letter_spacing,
                    min: -100,
                    max: 200,
                    axis: horizontal,
                    distance: 160,
                    continuous: true,
                    active: draft.scrub_text_letter_spacing_active,
                ) {
                    OnCommit => app.commit_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        draft.scrub_text_letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                    Text(
                        content: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Tracking", "ja" => "字間", "ko" => "자간" },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                } => app.preview_text_tool_style(
                    app.text_tool.font_size,
                    app.text_tool.line_height,
                    draft.scrub_text_letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
                Spacer
                NumberInput(
                    id: top_txt_ls,
                    label: tr! { "zh-Hans" => "字距", "zh-Hant" => "字距", "en" => "Tracking", "ja" => "字間", "ko" => "자간" },
                    label_hidden: true,
                    value: draft.scrub_text_letter_spacing,
                    min: -100,
                    max: 200,
                    step: 1,
                    precision: 0,
                ) => app.set_text_tool_style(
                    app.text_tool.font_size,
                    app.text_tool.line_height,
                    draft.scrub_text_letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
            }

            // Rotation Angle (-180..=180) + 0° reset
            Row(gap: 6, align: center) {
                Swipe(
                    id: scrub_txt_rot,
                    label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" },
                    value: draft.scrub_text_rotation,
                    min: -180,
                    max: 180,
                    axis: horizontal,
                    distance: 180,
                    continuous: true,
                    active: draft.scrub_text_rotation_active,
                ) {
                    OnCommit => app.commit_text_tool_rotation(draft.scrub_text_rotation)
                    Text(
                        content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                } => app.preview_text_tool_rotation(draft.scrub_text_rotation)
                Spacer
                NumberInput(
                    id: top_txt_rot,
                    label: tr! { "zh-Hans" => "旋转°", "zh-Hant" => "旋轉°", "en" => "Rot°", "ja" => "回転°", "ko" => "회전°" },
                    label_hidden: true,
                    value: draft.scrub_text_rotation,
                    min: -180,
                    max: 180,
                    step: 1,
                    precision: 1,
                ) => app.set_text_tool_rotation(draft.scrub_text_rotation)
                if app.text_tool.rotation_deg > 0.05 || app.text_tool.rotation_deg < -0.05 {
                    Button(
                        id: top_txt_rot_reset,
                        label: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                        height: 24,
                        variant: sharp_btn,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "0°", "zh-Hant" => "0°", "en" => "0°", "ja" => "0°", "ko" => "0°" },
                            font_size: 12,
                            lines: 1,
                        )
                    } => app.set_text_tool_rotation(0.0)
                }
            }

            Divider

            // Antialias & Stroke toggles
            Row(gap: 12, align: center) {
                Switch(
                    id: top_txt_aa,
                    label: tr! { "zh-Hans" => "抗锯齿", "zh-Hant" => "抗鋸齒", "en" => "Antialias", "ja" => "アンチエイリアス", "ko" => "안티앨리어싱" },
                    checked: app.text_tool.antialias,
                    style: checkbox,
                ) => app.set_text_tool_style(
                    app.text_tool.font_size,
                    app.text_tool.line_height,
                    app.text_tool.letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
                Spacer
                Switch(
                    id: top_txt_stroke,
                    label: tr! { "zh-Hans" => "描边", "zh-Hant" => "描邊", "en" => "Stroke", "ja" => "縁取り", "ko" => "외곽선" },
                    checked: app.text_tool.stroke_enabled,
                    style: checkbox,
                ) => app.set_text_tool_style(
                    app.text_tool.font_size,
                    app.text_tool.line_height,
                    app.text_tool.letter_spacing,
                    app.text_tool.align,
                    app.text_tool.orientation,
                    app.text_tool.antialias,
                    app.text_tool.stroke_enabled,
                    app.text_tool.stroke_color_argb,
                    app.text_tool.stroke_width,
                )
            }

            if app.text_tool.stroke_enabled {
                Row(gap: 8, align: center) {
                    ColorPicker(
                        id: top_txt_stroke_color,
                        label: tr! { "zh-Hans" => "描边色", "zh-Hant" => "描邊色", "en" => "Stroke Color", "ja" => "縁色", "ko" => "외곽선 색" },
                        label_hidden: true,
                        width: 24,
                        height: 24,
                        corner: 2,
                        current: app.text_tool.stroke_color_argb,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        app.text_tool.stroke_width,
                    )
                    Swipe(
                        id: scrub_txt_sw,
                        label: tr! { "zh-Hans" => "描边宽", "zh-Hant" => "描邊寬", "en" => "Width", "ja" => "縁幅", "ko" => "두께" },
                        value: draft.scrub_text_stroke_width,
                        min: 0.5,
                        max: 20,
                        axis: horizontal,
                        distance: 120,
                        continuous: true,
                        active: draft.scrub_text_stroke_width_active,
                    ) {
                        OnCommit => app.commit_text_tool_style(
                            app.text_tool.font_size,
                            app.text_tool.line_height,
                            app.text_tool.letter_spacing,
                            app.text_tool.align,
                            app.text_tool.orientation,
                            app.text_tool.antialias,
                            app.text_tool.stroke_enabled,
                            app.text_tool.stroke_color_argb,
                            draft.scrub_text_stroke_width,
                        )
                        Text(
                            content: tr! { "zh-Hans" => "描边宽", "zh-Hant" => "描邊寬", "en" => "Width", "ja" => "縁幅", "ko" => "두께" },
                            style: caption,
                            emphasis: secondary,
                            lines: 1,
                        )
                    } => app.preview_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        draft.scrub_text_stroke_width,
                    )
                    Spacer
                    NumberInput(
                        id: top_txt_stroke_w,
                        label: tr! { "zh-Hans" => "描边宽", "zh-Hant" => "描邊寬", "en" => "Width", "ja" => "縁幅", "ko" => "두께" },
                        label_hidden: true,
                        value: draft.scrub_text_stroke_width,
                        min: 0.5,
                        max: 20,
                        step: 0.5,
                        precision: 1,
                    ) => app.set_text_tool_style(
                        app.text_tool.font_size,
                        app.text_tool.line_height,
                        app.text_tool.letter_spacing,
                        app.text_tool.align,
                        app.text_tool.orientation,
                        app.text_tool.antialias,
                        app.text_tool.stroke_enabled,
                        app.text_tool.stroke_color_argb,
                        draft.scrub_text_stroke_width,
                    )
                }
            }
        }
    }
}

/// Text font size numeric entry and quick manga lettering presets.
#[component]
pub fn text_size_popover(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8, padding: 10, width: 244) {
            NumberInput(
                id: txt_sz_exact,
                label: tr! { "zh-Hans" => "字号 (px)", "zh-Hant" => "字號 (px)", "en" => "Size (px)", "ja" => "サイズ (px)", "ko" => "크기 (px)" },
                value: draft.text_size_input,
                min: 6,
                max: 1000,
                step: 1,
                precision: 0,
            ) => app.set_text_tool_style(
                draft.text_size_input,
                app.text_tool.line_height,
                app.text_tool.letter_spacing,
                app.text_tool.align,
                app.text_tool.orientation,
                app.text_tool.antialias,
                app.text_tool.stroke_enabled,
                app.text_tool.stroke_color_argb,
                app.text_tool.stroke_width,
            )

            Row(gap: 4, align: center) {
                Button(id: txt_pre_12, label: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "12", "zh-Hant" => "12", "en" => "12", "ja" => "12", "ko" => "12" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(12.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_18, label: tr! { "zh-Hans" => "18", "zh-Hant" => "18", "en" => "18", "ja" => "18", "ko" => "18" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "18", "zh-Hant" => "18", "en" => "18", "ja" => "18", "ko" => "18" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(18.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_24, label: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "24", "zh-Hant" => "24", "en" => "24", "ja" => "24", "ko" => "24" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(24.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_36, label: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "36", "zh-Hant" => "36", "en" => "36", "ja" => "36", "ko" => "36" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(36.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
            }
            Row(gap: 4, align: center) {
                Button(id: txt_pre_48, label: tr! { "zh-Hans" => "48", "zh-Hant" => "48", "en" => "48", "ja" => "48", "ko" => "48" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "48", "zh-Hant" => "48", "en" => "48", "ja" => "48", "ko" => "48" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(48.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_72, label: tr! { "zh-Hans" => "72", "zh-Hant" => "72", "en" => "72", "ja" => "72", "ko" => "72" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "72", "zh-Hant" => "72", "en" => "72", "ja" => "72", "ko" => "72" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(72.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_120, label: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "120", "zh-Hant" => "120", "en" => "120", "ja" => "120", "ko" => "120" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(120.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
                Button(id: txt_pre_200, label: tr! { "zh-Hans" => "200", "zh-Hant" => "200", "en" => "200", "ja" => "200", "ko" => "200" }, width: fill, height: 24, variant: sharp_btn) {
                    Text(content: tr! { "zh-Hans" => "200", "zh-Hant" => "200", "en" => "200", "ja" => "200", "ko" => "200" }, font_size: 12, lines: 1)
                } => app.set_text_tool_style(200.0, app.text_tool.line_height, app.text_tool.letter_spacing, app.text_tool.align, app.text_tool.orientation, app.text_tool.antialias, app.text_tool.stroke_enabled, app.text_tool.stroke_color_argb, app.text_tool.stroke_width)
            }
        }
    }
}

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
                        "zh-Hans" => "展开全部 22 种工具",
                        "zh-Hant" => "展開全部 22 種工具",
                        "en" => "Show All 22 Tools",
                        "ja" => "全 22 ツールを表示",
                        "ko" => "전체 22개 도구 보기",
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
                        label: tr! { "zh-Hans" => "全部 22 工具", "zh-Hant" => "全部 22 工具", "en" => "All 22 Tools", "ja" => "全 22 ツール", "ko" => "전체 22개 도구" },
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
                                        "zh-Hans" => "喷洒柔和雾状渐变或颗粒喷溅色点，适合大面积铺色与质感叠加。",
                                        "zh-Hant" => "噴灑柔和霧狀漸層或顆粒噴濺色點，適合大面積鋪色與質感疊加。",
                                        "en" => "Spray soft airbrush gradients or granular splatter particles for shading and texture.",
                                        "ja" => "霧状の柔らかなグラデーションや粒子飛沫を噴霧し、陰影や質感を加えます。",
                                        "ko" => "부드러운 안개 그라데이션이나 입자 흩뿌리기로 채색과 질감을 표현합니다.",
                                    },
                                ) {
                                    Button(id: ct_j, label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }, variant: sharp_btn) => app.select_tool(CanvasTool::Spray)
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

/// Crisp 32×32 tool cell inside the left rail.
#[component]
pub fn tool_rail_cell(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        Stack(width: 32, height: 32, align: center) {
            if app.canvas_controls.active_tool == tool {
                tool_icon_button_active(app: app, tool: tool)
            } else {
                tool_icon_button_idle(app: app, tool: tool)
            }
        }
    }
}

#[component]
pub fn tool_icon_button_active(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::LayerAdjust => {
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
                    IconButton(id: ta_v, icon: "assets/icons/tool_move.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }) => app.select_tool(CanvasTool::LayerAdjust)
                }
            }
            CanvasTool::Pen => {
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
                    IconButton(id: ta_b, icon: "assets/icons/tool_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }) => app.select_tool(CanvasTool::Pen)
                }
            }
            CanvasTool::PerspectivePen => {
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
                    IconButton(id: ta_y, icon: "assets/icons/tool_perspective_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }) => app.select_tool(CanvasTool::PerspectivePen)
                }
            }
            CanvasTool::Spray => {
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
                        "zh-Hans" => "喷洒柔和雾状渐变或颗粒喷溅色点，适合大面积铺色与质感叠加。",
                        "zh-Hant" => "噴灑柔和霧狀漸層或顆粒噴濺色點，適合大面積鋪色與質感疊加。",
                        "en" => "Spray soft airbrush gradients or granular splatter particles for shading and texture.",
                        "ja" => "霧状の柔らかなグラデーションや粒子飛沫を噴霧し、陰影や質感を加えます。",
                        "ko" => "부드러운 안개 그라데이션이나 입자 흩뿌리기로 채색과 질감을 표현합니다.",
                    },
                ) {
                    IconButton(id: ta_j, icon: "assets/icons/tool_spray.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }) => app.select_tool(CanvasTool::Spray)
                }
            }
            CanvasTool::Smudge => {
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
                    IconButton(id: ta_u, icon: "assets/icons/tool_smudge.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }) => app.select_tool(CanvasTool::Smudge)
                }
            }
            CanvasTool::Grab => {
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
                    IconButton(id: ta_grab, icon: "assets/icons/tool_grab.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }) => app.select_tool(CanvasTool::Grab)
                }
            }
            CanvasTool::Liquify => {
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
                    IconButton(id: ta_l, icon: "assets/icons/tool_liquify.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }) => app.select_tool(CanvasTool::Liquify)
                }
            }
            CanvasTool::CurvePen => {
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
                    IconButton(id: ta_p, icon: "assets/icons/tool_curve_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }) => app.select_tool(CanvasTool::CurvePen)
                }
            }
            CanvasTool::VectorPen => {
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
                    IconButton(id: ta_vp, icon: "assets/icons/tool_vector_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }) => app.select_tool(CanvasTool::VectorPen)
                }
            }
            CanvasTool::Shape => {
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
                    match app.tools.shape_variant {
                        ShapeVariant::Rectangle => {
                            IconButton(id: ta_r_rect, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Ellipse => {
                            IconButton(id: ta_r_ellipse, icon: "assets/icons/tool_shape_ellipse.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Triangle => {
                            IconButton(id: ta_r_tri, icon: "assets/icons/tool_shape_triangle.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Line => {
                            IconButton(id: ta_r_line, icon: "assets/icons/tool_shape_line.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                    }
                }
            }
            CanvasTool::Eraser => {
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
                    IconButton(id: ta_e, icon: "assets/icons/tool_eraser.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }) => app.select_tool(CanvasTool::Eraser)
                }
            }
            CanvasTool::IntersectEraser => {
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
                    IconButton(id: ta_ie, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }) => app.select_tool(CanvasTool::IntersectEraser)
                }
            }
            CanvasTool::Bucket => {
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
                    IconButton(id: ta_g, icon: "assets/icons/tool_bucket.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }) => app.select_tool(CanvasTool::Bucket)
                }
            }
            CanvasTool::EncloseFill => {
                Tooltip(
                    content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" },
                    keys: app.keymap.tool_enclose_fill,
                    detail: tr! { "zh-Hans" => "围住涂抹铺底色，穿线涂抹填充划过的区域。落笔时按住 Shift 可临时切换模式。", "zh-Hant" => "圍住塗抹鋪底色，穿線塗抹填滿劃過的區域。落筆時按住 Shift 可暫時切換模式。", "en" => "Enclose areas to lay down a base color or cross them to recolor them. Hold Shift when starting a stroke to switch modes temporarily.", "ja" => "囲って下塗りするか、なぞって複数の領域を塗ります。Shift を押しながら描き始めると一時的にモードが切り替わります。", "ko" => "선화를 둘러 밑색을 칠하거나 가로지른 영역을 채웁니다. Shift를 누른 채 그리기 시작하면 모드가 일시적으로 전환됩니다." },
                ) {
                    IconButton(id: ta_ef, icon: "assets/icons/tool_enclose_fill.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }) => app.select_tool(CanvasTool::EncloseFill)
                }
            }
            CanvasTool::MagicWand => {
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
                    IconButton(id: ta_w, icon: "assets/icons/tool_magic_wand.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }) => app.select_tool(CanvasTool::MagicWand)
                }
            }
            CanvasTool::Eyedropper => {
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
                    IconButton(id: ta_i, icon: "assets/icons/tool_eyedropper.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }) => app.select_tool(CanvasTool::Eyedropper)
                }
            }
            CanvasTool::Selection => {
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
                    match app.brush_options.selection_shape {
                        SelectionShape::Rectangle => {
                            IconButton(id: ta_m_rect, icon: "assets/icons/tool_selection.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Ellipse => {
                            IconButton(id: ta_m_ellipse, icon: "assets/icons/tool_selection_ellipse.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Polygon => {
                            IconButton(id: ta_m_poly, icon: "assets/icons/tool_selection_polygon.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                    }
                }
            }
            CanvasTool::Lasso => {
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
                    IconButton(id: ta_lasso, icon: "assets/icons/tool_lasso.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }) => app.select_tool(CanvasTool::Lasso)
                }
            }
            CanvasTool::SelectionPen => {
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
                    IconButton(id: ta_s, icon: "assets/icons/tool_selection_pen.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }) => app.select_tool(CanvasTool::SelectionPen)
                }
            }
            CanvasTool::Text => {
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
                    IconButton(id: ta_t, icon: "assets/icons/tool_text.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }) => app.select_tool(CanvasTool::Text)
                }
            }
            CanvasTool::Hand => {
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
                    IconButton(id: ta_h, icon: "assets/icons/tool_hand.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }) => app.select_tool(CanvasTool::Hand)
                }
            }
            CanvasTool::Rotate => {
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
                    IconButton(id: ta_o, icon: "assets/icons/tool_rotate.svg", font_size: 19, height: 32, variant: sharp_tool_active, label: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }) => app.select_tool(CanvasTool::Rotate)
                }
            }
        }
    }
}

#[component]
pub fn tool_icon_button_idle(app: misarin::Client, tool: CanvasTool) -> impl View {
    ui! {
        match tool {
            CanvasTool::LayerAdjust => {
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
                    IconButton(id: ti_v, icon: "assets/icons/tool_move.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "图层移动", "zh-Hant" => "圖層移動", "en" => "Layer Adjust", "ja" => "レイヤー移動", "ko" => "레이어 이동" }) => app.select_tool(CanvasTool::LayerAdjust)
                }
            }
            CanvasTool::Pen => {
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
                    IconButton(id: ti_b, icon: "assets/icons/tool_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "画笔", "zh-Hant" => "畫筆", "en" => "Pen", "ja" => "ペン", "ko" => "펜" }) => app.select_tool(CanvasTool::Pen)
                }
            }
            CanvasTool::PerspectivePen => {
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
                    IconButton(id: ti_y, icon: "assets/icons/tool_perspective_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "透视笔", "zh-Hant" => "透視筆", "en" => "Perspective Pen", "ja" => "パースペン", "ko" => "투시 펜" }) => app.select_tool(CanvasTool::PerspectivePen)
                }
            }
            CanvasTool::Spray => {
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
                        "zh-Hans" => "喷洒柔和雾状渐变或颗粒喷溅色点，适合大面积铺色与质感叠加。",
                        "zh-Hant" => "噴灑柔和霧狀漸層或顆粒噴濺色點，適合大面積鋪色與質感疊加。",
                        "en" => "Spray soft airbrush gradients or granular splatter particles for shading and texture.",
                        "ja" => "霧状の柔らかなグラデーションや粒子飛沫を噴霧し、陰影や質感を加えます。",
                        "ko" => "부드러운 안개 그라데이션이나 입자 흩뿌리기로 채색과 질감을 표현합니다.",
                    },
                ) {
                    IconButton(id: ti_j, icon: "assets/icons/tool_spray.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "喷枪", "zh-Hant" => "噴槍", "en" => "Spray", "ja" => "エアブラシ", "ko" => "에어브러시" }) => app.select_tool(CanvasTool::Spray)
                }
            }
            CanvasTool::Smudge => {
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
                    IconButton(id: ti_u, icon: "assets/icons/tool_smudge.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "涂抹", "zh-Hant" => "塗抹", "en" => "Smudge", "ja" => "指先", "ko" => "문지르기" }) => app.select_tool(CanvasTool::Smudge)
                }
            }
            CanvasTool::Grab => {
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
                    IconButton(id: ti_grab, icon: "assets/icons/tool_grab.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }) => app.select_tool(CanvasTool::Grab)
                }
            }
            CanvasTool::Liquify => {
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
                    IconButton(id: ti_l, icon: "assets/icons/tool_liquify.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }) => app.select_tool(CanvasTool::Liquify)
                }
            }
            CanvasTool::CurvePen => {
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
                    IconButton(id: ti_p, icon: "assets/icons/tool_curve_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "曲线笔", "zh-Hant" => "曲線筆", "en" => "Curve Brush", "ja" => "曲線ブラシ", "ko" => "곡선 브러시" }) => app.select_tool(CanvasTool::CurvePen)
                }
            }
            CanvasTool::VectorPen => {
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
                    IconButton(id: ti_vp, icon: "assets/icons/tool_vector_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "钢笔", "zh-Hant" => "鋼筆", "en" => "Pen Tool", "ja" => "ペン", "ko" => "펜 도구" }) => app.select_tool(CanvasTool::VectorPen)
                }
            }
            CanvasTool::Shape => {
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
                    match app.tools.shape_variant {
                        ShapeVariant::Rectangle => {
                            IconButton(id: ti_r_rect, icon: "assets/icons/tool_shape_rectangle.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Ellipse => {
                            IconButton(id: ti_r_ellipse, icon: "assets/icons/tool_shape_ellipse.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Triangle => {
                            IconButton(id: ti_r_tri, icon: "assets/icons/tool_shape_triangle.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                        ShapeVariant::Line => {
                            IconButton(id: ti_r_line, icon: "assets/icons/tool_shape_line.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "形状", "zh-Hant" => "形狀", "en" => "Shape", "ja" => "図形", "ko" => "도형" }) => app.select_tool(CanvasTool::Shape)
                        }
                    }
                }
            }
            CanvasTool::Eraser => {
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
                    IconButton(id: ti_e, icon: "assets/icons/tool_eraser.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "橡皮擦", "zh-Hant" => "橡皮擦", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" }) => app.select_tool(CanvasTool::Eraser)
                }
            }
            CanvasTool::IntersectEraser => {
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
                    IconButton(id: ti_ie, icon: "assets/icons/tool_intersect_eraser.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "交叉线橡皮", "zh-Hant" => "交叉線橡皮", "en" => "Intersect Eraser", "ja" => "交差線消しゴム", "ko" => "교차선 지우개" }) => app.select_tool(CanvasTool::IntersectEraser)
                }
            }
            CanvasTool::Bucket => {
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
                    IconButton(id: ti_g, icon: "assets/icons/tool_bucket.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "油漆桶", "zh-Hant" => "油漆桶", "en" => "Bucket", "ja" => "塗りつぶし", "ko" => "채우기" }) => app.select_tool(CanvasTool::Bucket)
                }
            }
            CanvasTool::EncloseFill => {
                Tooltip(
                    content: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" },
                    keys: app.keymap.tool_enclose_fill,
                    detail: tr! { "zh-Hans" => "围住涂抹铺底色，穿线涂抹填充划过的区域。落笔时按住 Shift 可临时切换模式。", "zh-Hant" => "圍住塗抹鋪底色，穿線塗抹填滿劃過的區域。落筆時按住 Shift 可暫時切換模式。", "en" => "Enclose areas to lay down a base color or cross them to recolor them. Hold Shift when starting a stroke to switch modes temporarily.", "ja" => "囲って下塗りするか、なぞって複数の領域を塗ります。Shift を押しながら描き始めると一時的にモードが切り替わります。", "ko" => "선화를 둘러 밑색을 칠하거나 가로지른 영역을 채웁니다. Shift를 누른 채 그리기 시작하면 모드가 일시적으로 전환됩니다." },
                ) {
                    IconButton(id: ti_ef, icon: "assets/icons/tool_enclose_fill.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "围住涂抹", "zh-Hant" => "圍住塗抹", "en" => "Enclose and Fill", "ja" => "囲って塗る", "ko" => "에워싸고 칠하기" }) => app.select_tool(CanvasTool::EncloseFill)
                }
            }
            CanvasTool::MagicWand => {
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
                    IconButton(id: ti_w, icon: "assets/icons/tool_magic_wand.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "魔棒", "zh-Hant" => "魔棒", "en" => "Magic Wand", "ja" => "自動選択", "ko" => "자동 선택" }) => app.select_tool(CanvasTool::MagicWand)
                }
            }
            CanvasTool::Eyedropper => {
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
                    IconButton(id: ti_i, icon: "assets/icons/tool_eyedropper.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "吸管", "zh-Hant" => "吸管", "en" => "Eyedropper", "ja" => "スポイト", "ko" => "스포이드" }) => app.select_tool(CanvasTool::Eyedropper)
                }
            }
            CanvasTool::Selection => {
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
                    match app.brush_options.selection_shape {
                        SelectionShape::Rectangle => {
                            IconButton(id: ti_m_rect, icon: "assets/icons/tool_selection.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Ellipse => {
                            IconButton(id: ti_m_ellipse, icon: "assets/icons/tool_selection_ellipse.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                        SelectionShape::Polygon => {
                            IconButton(id: ti_m_poly, icon: "assets/icons/tool_selection_polygon.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区", "zh-Hant" => "選區", "en" => "Selection", "ja" => "選択範囲", "ko" => "선택 영역" }) => app.select_tool(CanvasTool::Selection)
                        }
                    }
                }
            }
            CanvasTool::Lasso => {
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
                    IconButton(id: ti_lasso, icon: "assets/icons/tool_lasso.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "套索", "zh-Hant" => "套索", "en" => "Lasso", "ja" => "投げ縄", "ko" => "올가미" }) => app.select_tool(CanvasTool::Lasso)
                }
            }
            CanvasTool::SelectionPen => {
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
                    IconButton(id: ti_s, icon: "assets/icons/tool_selection_pen.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "选区笔", "zh-Hant" => "選區筆", "en" => "Selection Pen", "ja" => "選択ペン", "ko" => "선택 펜" }) => app.select_tool(CanvasTool::SelectionPen)
                }
            }
            CanvasTool::Text => {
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
                    IconButton(id: ti_t, icon: "assets/icons/tool_text.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "文本", "zh-Hant" => "文字", "en" => "Text", "ja" => "テキスト", "ko" => "텍스트" }) => app.select_tool(CanvasTool::Text)
                }
            }
            CanvasTool::Hand => {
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
                    IconButton(id: ti_h, icon: "assets/icons/tool_hand.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "抓手", "zh-Hant" => "抓手", "en" => "Hand", "ja" => "手のひら", "ko" => "손바닥" }) => app.select_tool(CanvasTool::Hand)
                }
            }
            CanvasTool::Rotate => {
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
                    IconButton(id: ti_o, icon: "assets/icons/tool_rotate.svg", font_size: 19, height: 32, prominence: plain, variant: sharp_tool, label: tr! { "zh-Hans" => "旋转视图", "zh-Hant" => "旋轉檢視", "en" => "Rotate View", "ja" => "回転", "ko" => "화면 회전" }) => app.select_tool(CanvasTool::Rotate)
                }
            }
        }
    }
}
