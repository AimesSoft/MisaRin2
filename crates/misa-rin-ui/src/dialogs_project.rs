//! Project management & SVG import modals:
//! 13a. Autosave Project Manager (thumbnails, multi-select batch delete, cleanup, open)
//! 13b. Recent Projects (thumbnails, dimensions, open)
//! 14. SVG Rasterization Size (longest-edge pixels, default 1024 px, quick presets)

use crate::plugin_ui::{pixel_image_view, pixel_image_view_props};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// 13a. Autosave Project Manager modal with native multi-select `Table`.
#[component]
pub fn autosave_manager_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 680, height: 520, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "自动保存项目管理", "zh-Hant" => "自動儲存專案管理", "en" => "Autosave Project Manager", "ja" => "自動保存プロジェクト管理", "ko" => "자동 저장 프로젝트 관리" },
                        style: headline,
                    )
                    Spacer
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "刷新自动保存列表",
                            "zh-Hant" => "重新整理自動儲存清單",
                            "en" => "Refresh Autosave List",
                            "ja" => "自動保存一覧を更新",
                            "ko" => "자동 저장 목록 새로고침"
                        },
                        detail: tr! {
                            "zh-Hans" => "重新扫描自动保存目录，更新快照缩略图与画布尺寸。",
                            "zh-Hant" => "重新掃描自動儲存目錄，更新快照縮圖與畫布尺寸。",
                            "en" => "Rescan the autosave directory to update snapshot thumbnails and canvas sizes.",
                            "ja" => "自動保存フォルダを再スキャンし、サムネイルとサイズを更新します。",
                            "ko" => "자동 저장 폴더를 다시 스캔해 썸네일과 캔버스 크기를 갱신합니다."
                        },
                    ) {
                        Button(
                            id: am_refresh,
                            label: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Refresh", "ja" => "更新", "ko" => "새로고침" },
                            variant: sharp_btn,
                        ) => app.refresh_projects()
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "立即自动保存",
                            "zh-Hant" => "立即自動儲存",
                            "en" => "Autosave Snapshot Now",
                            "ja" => "今すぐ自動保存",
                            "ko" => "지금 자동 저장"
                        },
                        detail: tr! {
                            "zh-Hans" => "立刻为当前画布创建一份自动保存快照，防止意外丢失进度。",
                            "zh-Hant" => "立刻為目前畫布建立一份自動儲存快照，防止意外遺失進度。",
                            "en" => "Immediately capture an autosave backup of the current canvas to prevent data loss.",
                            "ja" => "現在のキャンバスの自動保存スナップショットを即座に作成します。",
                            "ko" => "현재 캔버스의 자동 저장 스냅샷을 즉시 생성해 작업 손실을 방지합니다."
                        },
                    ) {
                        Button(
                            id: am_save_now,
                            label: tr! { "zh-Hans" => "立即备份", "zh-Hant" => "立即備份", "en" => "Autosave Now", "ja" => "今すぐ自動保存", "ko" => "지금 자동 저장" },
                            variant: sharp_btn,
                        ) => app.trigger_autosave()
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "按阈值清理旧备份",
                            "zh-Hant" => "依門檻清理舊備份",
                            "en" => "Clean Up by Threshold",
                            "ja" => "しきい値で自動整理",
                            "ko" => "기준 용량 초과 정리"
                        },
                        detail: tr! {
                            "zh-Hans" => "依据偏好设置中的容量上限自动清理较早的自动保存副本。",
                            "zh-Hant" => "依據偏好設定中的容量上限自動清理較早的自動儲存副本。",
                            "en" => "Automatically purge older autosave snapshots to stay under your storage limit.",
                            "ja" => "環境設定の容量上限を超えた古い自動保存ファイルを自動削除します。",
                            "ko" => "환경설정의 용량 한도를 초과한 오래된 자동 저장 사본을 자동 정리합니다."
                        },
                    ) {
                        Button(
                            id: am_cleanup,
                            label: tr! { "zh-Hans" => "按阈值清理", "zh-Hant" => "依門檻清理", "en" => "Run Cleanup", "ja" => "整理実行", "ko" => "정리 실행" },
                            variant: sharp_btn,
                        ) => app.cleanup_autosaves()
                    }
                }
                Divider

                Table(
                    id: am_table,
                    label: tr! { "zh-Hans" => "自动保存列表", "zh-Hant" => "自動儲存清單", "en" => "Autosave List", "ja" => "自動保存一覧", "ko" => "자동 저장 목록" },
                    items: app.autosave_projects,
                    key: path,
                    selection: draft.selected_autosaves,
                ) |proj| {
                    TableColumn(title: tr! { "zh-Hans" => "预览", "zh-Hant" => "預覽", "en" => "Preview", "ja" => "プレビュー", "ko" => "미리보기" }, width: 64) {
                        Stack(width: 40, height: 40) {
                            pixel_image_view(
                                source: proj.preview_url,
                                checker: true,
                                checker_cell: 4,
                            )
                        }
                    }
                    TableColumn(title: tr! { "zh-Hans" => "工程名称", "zh-Hant" => "專案名稱", "en" => "Project", "ja" => "プロジェクト名", "ko" => "프로젝트" }, width: 220) {
                        Text(content: proj.name, lines: 1)
                    }
                    TableColumn(title: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, width: 120) {
                        Text(
                            content: tr! { "zh-Hans" => "{w}×{h}", "zh-Hant" => "{w}×{h}", "en" => "{w}×{h}", "ja" => "{w}×{h}", "ko" => "{w}×{h}"; w: proj.width, h: proj.height },
                            style: code,
                        )
                    }
                    TableColumn(title: tr! { "zh-Hans" => "操作", "zh-Hant" => "操作", "en" => "Action", "ja" => "操作", "ko" => "작업" }, width: 168) {
                        Row(gap: 4, align: center) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "恢复自动保存快照",
                                    "zh-Hant" => "還原自動儲存快照",
                                    "en" => "Restore Autosave Snapshot",
                                    "ja" => "スナップショットを復元",
                                    "ko" => "자동 저장 스냅샷 복원"
                                },
                                detail: tr! {
                                    "zh-Hans" => "在编辑器中载入该自动保存备份，继续编辑对应进度。",
                                    "zh-Hant" => "在編輯器中載入該自動儲存備份，繼續編輯對應進度。",
                                    "en" => "Load this autosaved backup into the workspace to resume editing.",
                                    "ja" => "この自動保存バックアップを開き、保存時点の状態から作業を再開します。",
                                    "ko" => "이 자동 저장 백업을 작업 공간에 불러와 해당 시점부터 이어서 편집합니다."
                                },
                            ) {
                                Button(id: am_open_row, label: tr! { "zh-Hans" => "打开", "zh-Hant" => "開啟", "en" => "Open", "ja" => "開く", "ko" => "열기" }, variant: sharp_micro) => app.open_file(proj.path)
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "定位备份文件",
                                    "zh-Hant" => "定位備份檔案",
                                    "en" => "Reveal Backup File",
                                    "ja" => "ファイルの場所を開く",
                                    "ko" => "백업 파일 위치 열기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "在系统文件管理器中打开该自动保存文件所在目录。",
                                    "zh-Hant" => "在系統檔案管理員中開啟該自動儲存檔案所在目錄。",
                                    "en" => "Show this autosave file's folder in the system file manager.",
                                    "ja" => "この自動保存ファイルがあるフォルダをファイルマネージャーで表示します。",
                                    "ko" => "시스템 파일 탐색기에서 이 자동 저장 파일이 있는 폴더를 엽니다."
                                },
                            ) {
                                Button(id: am_reveal_row, label: tr! { "zh-Hans" => "定位", "zh-Hant" => "定位", "en" => "Reveal", "ja" => "表示", "ko" => "위치" }, variant: sharp_micro) => app.reveal_project(proj.path)
                            }
                        }
                    }
                    TableMenu {
                        MenuItem(id: am_tm_del, label: tr! { "zh-Hans" => "删除选中项", "zh-Hant" => "刪除選取項", "en" => "Delete Selected", "ja" => "選択を削除", "ko" => "선택 항목 삭제" }, role: destructive) => app.delete_autosave_projects(draft.selected_autosaves)
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "批量删除选中备份",
                            "zh-Hant" => "批次刪除選取備份",
                            "en" => "Delete Selected Backups",
                            "ja" => "選択した自動保存を削除",
                            "ko" => "선택한 자동 저장 삭제"
                        },
                        detail: tr! {
                            "zh-Hans" => "永久移除列表中勾选的自动保存项目，释放本地磁盘空间。",
                            "zh-Hant" => "永久移除清單中勾選的自動儲存專案，釋放本機磁碟空間。",
                            "en" => "Permanently remove the selected autosave snapshots to free disk space.",
                            "ja" => "選択中の自動保存プロジェクトを完全に削除し、ディスク容量を解放します。",
                            "ko" => "목록에서 선택한 자동 저장 항목을 영구 삭제해 디스크 공간을 확보합니다."
                        },
                    ) {
                        Button(
                            id: am_del_sel,
                            label: tr! { "zh-Hans" => "删除选中项", "zh-Hant" => "刪除選取項", "en" => "Delete Selected", "ja" => "選択項目を削除", "ko" => "선택 항목 삭제" },
                            role: destructive,
                            variant: sharp_btn,
                        ) => app.delete_autosave_projects(draft.selected_autosaves)
                    }
                    Spacer
                    Button(id: am_done, label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" }, prominence: prominent, variant: sharp_primary) => app.close_dialog()
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 13b. Recent Projects modal.
#[component]
pub fn recent_projects_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 620, height: 520, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "最近项目", "zh-Hant" => "最近專案", "en" => "Recent Projects", "ja" => "最近使った項目", "ko" => "최근 프로젝트" },
                        style: headline,
                    )
                    Spacer
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "刷新最近项目",
                            "zh-Hant" => "重新整理最近專案",
                            "en" => "Refresh Recent Projects",
                            "ja" => "最近使った項目を更新",
                            "ko" => "최근 프로젝트 새로고침"
                        },
                        detail: tr! {
                            "zh-Hans" => "重新读取最近打开的工程记录与预览缩略图。",
                            "zh-Hant" => "重新讀取最近開啟的專案記錄與預覽縮圖。",
                            "en" => "Reload the recent projects list and update their preview thumbnails.",
                            "ja" => "最近開いたプロジェクト履歴とプレビューサムネイルを再読み込みします。",
                            "ko" => "최근에 연 프로젝트 목록과 미리보기 썸네일을 다시 불러옵니다."
                        },
                    ) {
                        Button(id: rp_refresh, label: tr! { "zh-Hans" => "刷新", "zh-Hant" => "重新整理", "en" => "Refresh", "ja" => "更新", "ko" => "새로고침" }, variant: sharp_btn) => app.refresh_projects()
                    }
                }
                Divider
                ScrollView {
                    Column(gap: 6) {
                        ForEach(items: app.recent_projects, key: id) |proj| {
                            Stack(variant: layer_row) {
                            Row(gap: 8, padding_x: 8, padding_y: 6, align: center) {
                                Stack(width: 42, height: 42) {
                                    pixel_image_view(
                                        source: proj.preview_url,
                                        checker: true,
                                        checker_cell: 4,
                                    )
                                }
                                Column(gap: 2) {
                                    Text(content: proj.name, style: body, lines: 1)
                                    Text(
                                        content: tr! { "zh-Hans" => "{w} × {h} px · {p}", "zh-Hant" => "{w} × {h} px · {p}", "en" => "{w} × {h} px · {p}", "ja" => "{w} × {h} px · {p}", "ko" => "{w} × {h} px · {p}"; w: proj.width, h: proj.height, p: proj.path },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                                Spacer
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "定位工程文件",
                                        "zh-Hant" => "定位專案檔案",
                                        "en" => "Reveal Project File",
                                        "ja" => "プロジェクトの場所を表示",
                                        "ko" => "프로젝트 위치 열기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "在系统文件管理器中打开该项目文件所在的文件夹。",
                                        "zh-Hant" => "在系統檔案管理員中開啟該專案檔案所在的資料夾。",
                                        "en" => "Open the containing folder of this project in the system file manager.",
                                        "ja" => "このプロジェクトファイルが保存されているフォルダを開きます。",
                                        "ko" => "시스템 파일 탐색기에서 이 프로젝트 파일이 있는 폴더를 엽니다."
                                    },
                                ) {
                                    Button(
                                        id: rp_reveal,
                                        label: tr! { "zh-Hans" => "定位", "zh-Hant" => "定位", "en" => "Reveal", "ja" => "表示", "ko" => "위치" },
                                        variant: sharp_btn,
                                    ) => app.reveal_project(proj.path)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "打开工程",
                                        "zh-Hant" => "開啟專案",
                                        "en" => "Open Project",
                                        "ja" => "プロジェクトを開く",
                                        "ko" => "프로젝트 열기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "载入该历史项目文件并恢复其图层与画布状态。",
                                        "zh-Hant" => "載入該歷史專案檔案並還原其圖層與畫布狀態。",
                                        "en" => "Load this project file and restore its layers and canvas state.",
                                        "ja" => "このプロジェクトを読み込み、レイヤーとキャンバスの状態を復元します。",
                                        "ko" => "이 프로젝트 파일을 불러와 레이어와 캔버스 상태를 복원합니다."
                                    },
                                ) {
                                    Button(
                                        id: rp_open,
                                        label: tr! { "zh-Hans" => "打开", "zh-Hant" => "開啟", "en" => "Open", "ja" => "開く", "ko" => "열기" },
                                        variant: sharp_btn,
                                    ) => app.open_file(proj.path)
                                }
                            }
                            }
                        }
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(
                        id: rp_close,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                        role: cancel,
                        variant: sharp_btn,
                    ) => app.close_dialog()
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 14. SVG Rasterization Size modal (default 1024 px longest edge).
#[component]
pub fn svg_raster_size_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 420, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Text(
                    content: tr! { "zh-Hans" => "SVG 栅格化尺寸", "zh-Hant" => "SVG 柵格化尺寸", "en" => "SVG Rasterization Size", "ja" => "SVG ラスタライズサイズ", "ko" => "SVG 래스터화 크기" },
                    style: headline,
                )
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "SVG 栅格化尺寸",
                        "zh-Hant" => "SVG 柵格化尺寸",
                        "en" => "SVG Rasterization Size",
                        "ja" => "SVG ラスタライズサイズ",
                        "ko" => "SVG 래스터화 크기"
                    },
                    detail: tr! {
                        "zh-Hans" => "设定导入矢量图后的最长边像素尺寸，数值越高细节越清晰。",
                        "zh-Hant" => "設定匯入向量圖後的最長邊像素尺寸，數值越高細節越清晰。",
                        "en" => "Set the longest-edge pixel size when rasterizing the SVG; higher values keep sharper detail.",
                        "ja" => "読み込み時の長辺ピクセル数を指定します。高いほど細部が鮮明になります。",
                        "ko" => "SVG를 불러올 때의 긴 변 픽셀 크기를 지정합니다. 높을수록 디테일이 선명합니다."
                    },
                ) {
                    NumberInput(
                        id: svg_px,
                        label: tr! { "zh-Hans" => "最长边 (px)", "zh-Hant" => "最長邊 (px)", "en" => "Longest Edge (px)", "ja" => "長辺 (px)", "ko" => "긴 변 (px)" },
                        current: app.svg_raster_size_px,
                        min: 64,
                        max: 8192,
                        step: 64,
                        precision: 0,
                    ) => app.confirm_svg_raster_import(app.svg_raster_size_px)
                }
                Flow(gap: 6) {
                    Button(id: svg_512, label: tr! { "zh-Hans" => "512 px", "zh-Hant" => "512 px", "en" => "512 px", "ja" => "512 px", "ko" => "512 px" }, variant: sharp_btn) => app.confirm_svg_raster_import(512)
                    Button(id: svg_1024, label: tr! { "zh-Hans" => "1024 px", "zh-Hant" => "1024 px", "en" => "1024 px", "ja" => "1024 px", "ko" => "1024 px" }, variant: sharp_btn) => app.confirm_svg_raster_import(1024)
                    Button(id: svg_2048, label: tr! { "zh-Hans" => "2048 px", "zh-Hant" => "2048 px", "en" => "2048 px", "ja" => "2048 px", "ko" => "2048 px" }, variant: sharp_btn) => app.confirm_svg_raster_import(2048)
                    Button(id: svg_4096, label: tr! { "zh-Hans" => "4096 px", "zh-Hant" => "4096 px", "en" => "4096 px", "ja" => "4096 px", "ko" => "4096 px" }, variant: sharp_btn) => app.confirm_svg_raster_import(4096)
                }
                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: svg_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.close_dialog()
                    Button(id: svg_ok, label: tr! { "zh-Hans" => "导入", "zh-Hant" => "匯入", "en" => "Import", "ja" => "インポート", "ko" => "가져오기" }, prominence: prominent, variant: sharp_primary) => app.confirm_svg_raster_import(app.svg_raster_size_px)
                }
            }
            }
        } => app.close_dialog()
    }
}
