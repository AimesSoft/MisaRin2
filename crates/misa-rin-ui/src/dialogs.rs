//! Core application modals routed from `app.active_dialog`:
//! About, NewCanvas (4 layouts + 11 resolution presets + 4 backgrounds),
//! CanvasSize (9-grid anchor), ImageSize, Export (Bitmap + Vector SVG + PSD/SAI2),
//! Preferences (4 tabs + Stylus Diagnostics), BrushLibrary, BrushEditor (23 attrs),
//! FontPicker, Filter (12 real-time filters including ColorRange 1–256 quantization),
//! and Floating Palette Manager.

use crate::actions_dialogs::*;
use crate::AppWindows;
use crate::dialogs_3d::*;
use crate::dialogs_project::*;
use crate::plugin_ui::*;
use crate::state::{NewCanvasBg, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, AppThemeMode, BitmapExportFormat, CanvasAnchor, DialogKind, ExportModeKind, FilterKind,
    PaletteExportFormat, PreferencesTab, WorkspaceLayout,
};

/// Central modal router mounted once at the workspace root.
#[component]
pub fn dialog_host(app: misarin::Client) -> impl View {
    ui! {
        match app.active_dialog {
            DialogKind::None => {}
            DialogKind::About => { about_modal(app: app) }
            DialogKind::NewCanvas => { new_canvas_modal(app: app) }
            DialogKind::CanvasSize => { canvas_size_modal(app: app) }
            DialogKind::ImageSize => { image_size_modal(app: app) }
            DialogKind::Export => { export_modal(app: app) }
            DialogKind::Preferences => { preferences_modal(app: app) }
            DialogKind::BrushLibrary => { brush_library_modal(app: app) }
            DialogKind::BrushEditor => { brush_editor_modal(app: app) }
            DialogKind::FontPicker => { font_picker_modal(app: app) }
            DialogKind::Cube3dText => { cube3d_text_modal(app: app) }
            DialogKind::AutosaveManager => { autosave_manager_modal(app: app) }
            DialogKind::RecentProjects => { recent_projects_modal(app: app) }
            DialogKind::SvgRasterSize => { svg_raster_size_modal(app: app) }
            // Filter editing uses the non-modal floating HUD panel in `canvas_view::filter_floating_panel`
            // so the user can zoom/pan and compare live preview without obstructing the canvas center.
            DialogKind::Filter => {}
            DialogKind::BedrockBake => { bedrock_bake_modal(app: app) }
            DialogKind::NewActionSet => { new_action_set_modal(app: app) }
            DialogKind::NewAction => { new_action_modal(app: app) }
            DialogKind::ActionOptions => { action_options_modal(app: app) }
            DialogKind::ActionPlaybackOptions => { action_playback_options_modal(app: app) }
            DialogKind::InsertActionStop => { insert_action_stop_modal(app: app) }
            DialogKind::InsertActionMenuItem => { insert_action_menu_item_modal(app: app) }
            DialogKind::InsertActionScript => { insert_action_script_modal(app: app) }
            DialogKind::ActionStopPrompt => { action_stop_prompt_modal(app: app) }
            DialogKind::BatchProcess => { batch_process_modal(app: app) }
            DialogKind::PluginManager => { plugin_manager_modal(app: app) }
            DialogKind::PluginModal => { plugin_generic_modal(app: app) }
            DialogKind::BedrockActions => { bedrock_actions_modal(app: app) }
        }
    }
}

/// 1. About MisaRin2 modal.
#[component]
pub fn about_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 440, cover: compact) {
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
                        Text(
                            content: tr! {
                                "zh-Hans" => "开源致谢：cube-3d-text · Krita · Aseprite · Blockbench",
                                "zh-Hant" => "開源致謝：cube-3d-text · Krita · Aseprite · Blockbench",
                                "en" => "Credits: cube-3d-text · Krita · Aseprite · Blockbench",
                                "ja" => "謝辞：cube-3d-text · Krita · Aseprite · Blockbench",
                                "ko" => "오픈소스 감사: cube-3d-text · Krita · Aseprite · Blockbench"
                            },
                            style: caption,
                            emphasis: secondary,
                        )
                    }
                    Spacer
                }
                Divider
                Row(gap: 8, align: center) {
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

/// 2. New Canvas modal: title, 4 workspace presets, 11 resolution presets, custom 1–16000 + swap, 4 backgrounds.
#[component]
pub fn new_canvas_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 580, height: 540, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Text(
                    content: tr! { "zh-Hans" => "新建画布", "zh-Hant" => "新建畫布", "en" => "New Canvas", "ja" => "新規キャンバス", "ko" => "새 캔버스" },
                    style: headline,
                )
                Divider

                ScrollView {
                    Column(gap: 12) {
                        Row(gap: 8, align: center) {
                            Text(content: tr! { "zh-Hans" => "项目名", "zh-Hant" => "專案名", "en" => "Title", "ja" => "タイトル", "ko" => "제목" }, style: caption)
                            TextInput(
                                id: nc_title,
                                label: tr! { "zh-Hans" => "项目名", "zh-Hant" => "專案名", "en" => "Title", "ja" => "タイトル", "ko" => "제목" },
                                label_hidden: true,
                                value: draft.new_title,
                            )
                        }

                        // 4 Workspace presets (Floating / SAI2 / CSP / Minimal Canvas)
                        Section(title: tr! { "zh-Hans" => "工作区预设", "zh-Hant" => "工作區預設", "en" => "Workspace Preset", "ja" => "ワークスペースプリセット", "ko" => "작업 공간 프리셋" }) {
                            Flow(gap: 6) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "浮动工作区",
                                        "zh-Hant" => "浮動工作區",
                                        "en" => "Floating Workspace",
                                        "ja" => "フローティング配置",
                                        "ko" => "플로팅 작업 공간"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "采用自由悬浮面板布局，灵活分配画布视野与工具位置。",
                                        "zh-Hant" => "採用自由懸浮面板版面，靈活分配畫布視野與工具位置。",
                                        "en" => "Use free-floating tool palettes so you can arrange panels around an open canvas.",
                                        "ja" => "自由配置のフローティングパネルでキャンバスとツールを柔軟に並べます。",
                                        "ko" => "자유롭게 배치하는 플로팅 패널 구성으로 캔버스와 도구 위치를 유연하게 정리합니다."
                                    },
                                ) {
                                    Button(id: nc_ws_flt, label: tr! { "zh-Hans" => "浮动工作区", "zh-Hant" => "浮動工作區", "en" => "Floating", "ja" => "フローティング", "ko" => "플로팅" }, variant: sharp_btn) => app.set_workspace_layout(WorkspaceLayout::Floating)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "SAI2 布局",
                                        "zh-Hant" => "SAI2 版面",
                                        "en" => "SAI2 Layout",
                                        "ja" => "SAI2 レイアウト",
                                        "ko" => "SAI2 레이아웃"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "还原 PaintTool SAI2 经典左侧面板排版，适合线稿与赛璐璐上色。",
                                        "zh-Hant" => "還原 PaintTool SAI2 經典左側面板排版，適合線稿與賽璐璐上色。",
                                        "en" => "Classic left-docked panel layout inspired by PaintTool SAI2 for line art and cel shading.",
                                        "ja" => "PaintTool SAI2 風の左側集約配置で、線画やアニメ塗りに適しています。",
                                        "ko" => "PaintTool SAI2 스타일의 좌측 패널 배치로 선화와 셀 채색 작업에 최적화됩니다."
                                    },
                                ) {
                                    Button(id: nc_ws_sai, label: tr! { "zh-Hans" => "SAI2 布局", "zh-Hant" => "SAI2 版面", "en" => "SAI2", "ja" => "SAI2", "ko" => "SAI2" }, variant: sharp_btn) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "CSP 布局",
                                        "zh-Hant" => "CSP 版面",
                                        "en" => "CSP Layout",
                                        "ja" => "CSP レイアウト",
                                        "ko" => "CSP 레이아웃"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "采用双侧停靠专业工作区，集中呈现色轮、笔刷与图层管理。",
                                        "zh-Hant" => "採用雙側停靠專業工作區，集中呈現色輪、筆刷與圖層管理。",
                                        "en" => "Dual-docked professional studio layout grouping color wheel, brushes, and layers.",
                                        "ja" => "左右ドッキング型の本格配置で、色輪・ブラシ・レイヤーを一目で管理できます。",
                                        "ko" => "양쪽 도킹형 전문가 작업 공간으로 색상환, 브러시, 레이어를 한눈에 배치합니다."
                                    },
                                ) {
                                    Button(id: nc_ws_csp, label: tr! { "zh-Hans" => "CSP 布局", "zh-Hant" => "CSP 版面", "en" => "CSP", "ja" => "CSP", "ko" => "CSP" }, variant: sharp_btn) => app.set_workspace_layout(WorkspaceLayout::Csp)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "专注画布",
                                        "zh-Hant" => "專注畫布",
                                        "en" => "Focused Canvas",
                                        "ja" => "集中キャンバス",
                                        "ko" => "집중 캔버스"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "折叠右侧辅助面板以最大化绘图区域，减少创作时的视觉干扰。",
                                        "zh-Hant" => "收合右側輔助面板以最大化繪圖區域，減少創作時的視覺干擾。",
                                        "en" => "Collapse the right side panels to maximize drawing space and minimize visual clutter.",
                                        "ja" => "右側の補助パネルを閉じて描画領域を最大化し、作画に集中します。",
                                        "ko" => "오른쪽 보조 패널을 접어 드로잉 영역을 최대화하고 시각적 방해를 줄입니다."
                                    },
                                ) {
                                    Button(id: nc_ws_min, label: tr! { "zh-Hans" => "专注画布", "zh-Hant" => "專注畫布", "en" => "Focused", "ja" => "集中キャンバス", "ko" => "집중 캔버스" }, variant: sharp_btn) => app.toggle_panel("right")
                                }
                            }
                        }

                        // 11 Resolution presets (1:1 parity with MisaRin)
                        Section(title: tr! { "zh-Hans" => "分辨率预设", "zh-Hant" => "解析度預設", "en" => "Resolution Presets", "ja" => "サイズプリセット", "ko" => "해상도 프리셋" }) {
                            Flow(gap: 6) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "方形画布 (1024×1024)",
                                        "zh-Hant" => "方形畫布 (1024×1024)",
                                        "en" => "Square (1024×1024)",
                                        "ja" => "正方形 (1024×1024)",
                                        "ko" => "정사각형 (1024×1024)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "轻量正方形尺寸，适合头像、图标、贴图与日常速写练习。",
                                        "zh-Hant" => "輕量正方形尺寸，適合頭像、圖示、貼圖與日常速寫練習。",
                                        "en" => "Lightweight square canvas ideal for avatars, icons, textures, and daily sketches.",
                                        "ja" => "軽量な正方形キャンバス。アイコン・スタンプ・普段の落書きに最適です。",
                                        "ko" => "가벼운 정사각형 크기로 아바타, 아이콘, 텍스처 및 일상 스케치에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p1, label: tr! { "zh-Hans" => "1024×1024", "zh-Hant" => "1024×1024", "en" => "1024×1024", "ja" => "1024×1024", "ko" => "1024×1024" }, variant: sharp_btn) => app.new_canvas(1024, 1024)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "高清方形 (2048×2048)",
                                        "zh-Hant" => "高畫質方形 (2048×2048)",
                                        "en" => "HD Square (2048×2048)",
                                        "ja" => "高精細正方形 (2048×2048)",
                                        "ko" => "고화질 정사각형 (2048×2048)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "兼顾细节与性能的通用方图分辨率，适合社交媒体插画发布。",
                                        "zh-Hant" => "兼顧細節與效能的通用方圖解析度，適合社群媒體插畫發布。",
                                        "en" => "Balanced square resolution for crisp social media illustrations and general artwork.",
                                        "ja" => "描画負荷と解像感のバランスが良く、SNS 投稿用イラストに適しています。",
                                        "ko" => "디테일과 성능의 균형이 좋아 SNS 일러스트 및 범용 작업에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p2, label: tr! { "zh-Hans" => "2048×2048", "zh-Hant" => "2048×2048", "en" => "2048×2048", "ja" => "2048×2048", "ko" => "2048×2048" }, variant: sharp_btn) => app.new_canvas(2048, 2048)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "超清方形 (4096×4096)",
                                        "zh-Hant" => "超清方形 (4096×4096)",
                                        "en" => "4K Square (4096×4096)",
                                        "ja" => "4K 正方形 (4096×4096)",
                                        "ko" => "4K 정사각형 (4096×4096)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "高精度 4K 方形画布，适合精细厚涂、大幅展示与高清材质绘制。",
                                        "zh-Hant" => "高精度 4K 方形畫布，適合精細厚塗、大幅展示與高畫質材質繪製。",
                                        "en" => "High-precision square canvas for detailed painting, prints, and crisp textures.",
                                        "ja" => "高精細な厚塗り・展示作品・高解像度テクスチャ制作向けの大判サイズです。",
                                        "ko" => "정밀한 두꺼운 채색, 대형 전시 및 고해상도 텍스처 제작에 적합한 캔버스입니다."
                                    },
                                ) {
                                    Button(id: nc_p3, label: tr! { "zh-Hans" => "4096×4096", "zh-Hant" => "4096×4096", "en" => "4096×4096", "ja" => "4096×4096", "ko" => "4096×4096" }, variant: sharp_btn) => app.new_canvas(4096, 4096)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "全高清横屏 (16:9)",
                                        "zh-Hant" => "全高畫質橫屏 (16:9)",
                                        "en" => "Full HD Widescreen (16:9)",
                                        "ja" => "フル HD 横長 (16:9)",
                                        "ko" => "풀 HD 와이드 (16:9)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "标准 1080p 屏幕比例，适合壁纸、视频封面与分镜草稿。",
                                        "zh-Hant" => "標準 1080p 螢幕比例，適合桌布、影片封面與分鏡草稿。",
                                        "en" => "Standard 1080p frame for wallpapers, video thumbnails, and storyboards.",
                                        "ja" => "標準 1080p 比率。壁紙・動画サムネイル・絵コンテ制作に適しています。",
                                        "ko" => "표준 1080p 비율로 배경화면, 영상 썸네일 및 스토리보드에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p4, label: tr! { "zh-Hans" => "1920×1080 (FHD)", "zh-Hant" => "1920×1080 (FHD)", "en" => "1920×1080 (FHD)", "ja" => "1920×1080 (FHD)", "ko" => "1920×1080 (FHD)" }, variant: sharp_btn) => app.new_canvas(1920, 1080)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "2K 横屏 (16:9)",
                                        "zh-Hant" => "2K 橫屏 (16:9)",
                                        "en" => "QHD Widescreen (16:9)",
                                        "ja" => "QHD 横長 (16:9)",
                                        "ko" => "QHD 와이드 (16:9)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "更高密度的宽屏插画尺寸，适合桌面壁纸与场景概念设计。",
                                        "zh-Hant" => "更高密度的寬螢幕插畫尺寸，適合桌面桌布與場景概念設計。",
                                        "en" => "Higher-density 2K widescreen canvas suited for desktop wallpapers and concept art.",
                                        "ja" => "高密度な 2K ワイドサイズ。デスクトップ壁紙や背景コンセプトアート向きです。",
                                        "ko" => "고밀도 2K 와이드 비율로 데스크톱 배경화면과 콘셉트 아트에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p5, label: tr! { "zh-Hans" => "2560×1440 (QHD)", "zh-Hant" => "2560×1440 (QHD)", "en" => "2560×1440 (QHD)", "ja" => "2560×1440 (QHD)", "ko" => "2560×1440 (QHD)" }, variant: sharp_btn) => app.new_canvas(2560, 1440)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "4K 超清横屏 (16:9)",
                                        "zh-Hant" => "4K 超清橫屏 (16:9)",
                                        "en" => "4K UHD Widescreen (16:9)",
                                        "ja" => "4K UHD 横長 (16:9)",
                                        "ko" => "4K UHD 와이드 (16:9)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "超高清影视级宽幅画布，适合大幅横版插画与精细背景绘制。",
                                        "zh-Hant" => "超高畫質影視級寬幅畫布，適合大幅橫版插畫與精細背景繪製。",
                                        "en" => "Ultra-HD cinema aspect canvas for large landscape illustrations and detailed scenes.",
                                        "ja" => "超高精細な映像比率キャンバス。大判横長イラストや精密な背景描画に最適です。",
                                        "ko" => "초고해상도 영상 비율로 대형 가로 일러스트와 정밀한 배경 작업에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p6, label: tr! { "zh-Hans" => "3840×2160 (4K)", "zh-Hant" => "3840×2160 (4K)", "en" => "3840×2160 (4K)", "ja" => "3840×2160 (4K)", "ko" => "3840×2160 (4K)" }, variant: sharp_btn) => app.new_canvas(3840, 2160)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "A4 印刷预设 (300 DPI)",
                                        "zh-Hant" => "A4 印刷預設 (300 DPI)",
                                        "en" => "A4 Print (300 DPI)",
                                        "ja" => "A4 印刷 (300 DPI)",
                                        "ko" => "A4 인쇄용 (300 DPI)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "对应 210×297 mm 300 DPI 标准，适合海报与同人本插页印刷。",
                                        "zh-Hant" => "對應 210×297 mm 300 DPI 標準，適合海報與同人誌插頁印刷。",
                                        "en" => "Matches 210×297 mm at 300 DPI for print-ready posters, artbooks, and doujinshi.",
                                        "ja" => "210×297 mm・300 DPI 準拠。ポスターや同人誌・画集の印刷原稿に最適です。",
                                        "ko" => "210×297 mm 300 DPI 표준 규격으로 포스터, 회지 및 일러스트 인쇄에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p7, label: tr! { "zh-Hans" => "A4 300dpi (2480×3508)", "zh-Hant" => "A4 300dpi (2480×3508)", "en" => "A4 300dpi (2480×3508)", "ja" => "A4 300dpi (2480×3508)", "ko" => "A4 300dpi (2480×3508)" }, variant: sharp_btn) => app.new_canvas(2480, 3508)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "A5 印刷预设 (300 DPI)",
                                        "zh-Hant" => "A5 印刷預設 (300 DPI)",
                                        "en" => "A5 Print (300 DPI)",
                                        "ja" => "A5 印刷 (300 DPI)",
                                        "ko" => "A5 인쇄용 (300 DPI)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "对应 148×210 mm 300 DPI 标准，适合轻小说插图与小开本印刷。",
                                        "zh-Hant" => "對應 148×210 mm 300 DPI 標準，適合輕小說插圖與小開本印刷。",
                                        "en" => "Matches 148×210 mm at 300 DPI for light-novel illustrations and compact booklets.",
                                        "ja" => "148×210 mm・300 DPI 準拠。A5 同人誌や小冊子・挿絵の印刷に適しています。",
                                        "ko" => "148×210 mm 300 DPI 표준 규격으로 소책자, 엽서 및 삽화 인쇄에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p8, label: tr! { "zh-Hans" => "A5 300dpi (1748×2480)", "zh-Hant" => "A5 300dpi (1748×2480)", "en" => "A5 300dpi (1748×2480)", "ja" => "A5 300dpi (1748×2480)", "ko" => "A5 300dpi (1748×2480)" }, variant: sharp_btn) => app.new_canvas(1748, 2480)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "B5 漫画原稿 (300 DPI)",
                                        "zh-Hant" => "B5 漫畫原稿 (300 DPI)",
                                        "en" => "B5 Manga Page (300 DPI)",
                                        "ja" => "B5 漫画原稿 (300 DPI)",
                                        "ko" => "B5 만화 원고 (300 DPI)"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "常用同人志与黑白漫画开本尺寸，兼顾网点纸与细线稿清晰度。",
                                        "zh-Hant" => "常用同人誌與黑白漫畫開本尺寸，兼顧網點紙與細線稿清晰度。",
                                        "en" => "Classic B5 doujinshi and manga page format balancing fine ink lines and screentones.",
                                        "ja" => "同人誌や漫画制作で定番の B5 規格。細い線画やトーンの再現に適しています。",
                                        "ko" => "만화 및 동인지 표준 B5 규격으로 세밀한 선화와 스크린톤 표현에 알맞습니다."
                                    },
                                ) {
                                    Button(id: nc_p9, label: tr! { "zh-Hans" => "B5 漫画 (2150×3035)", "zh-Hant" => "B5 漫畫 (2150×3035)", "en" => "B5 Manga (2150×3035)", "ja" => "B5 漫画 (2150×3035)", "ko" => "B5 만화 (2150×3035)" }, variant: sharp_btn) => app.new_canvas(2150, 3035)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Minecraft 标准皮肤",
                                        "zh-Hant" => "Minecraft 標準皮膚",
                                        "en" => "Minecraft Standard Skin",
                                        "ja" => "Minecraft 標準スキン",
                                        "ko" => "Minecraft 기본 스킨"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "原生 64×64 像素基岩/Java 皮肤画布，可配合 3D 模型实时预览。",
                                        "zh-Hant" => "原生 64×64 像素基岩/Java 皮膚畫布，可配合 3D 模型即時預覽。",
                                        "en" => "Native 64×64 pixel skin canvas compatible with live Bedrock 3D model preview.",
                                        "ja" => "64×64 ピクセルの標準スキン用キャンバス。3D モデルのリアルタイム確認に対応します。",
                                        "ko" => "64×64 픽셀 표준 스킨 캔버스로 Bedrock 3D 모델 실시간 미리보기와 연동됩니다."
                                    },
                                ) {
                                    Button(id: nc_p10, label: tr! { "zh-Hans" => "64×64 (MC 皮肤)", "zh-Hant" => "64×64 (MC 皮膚)", "en" => "64×64 (MC Skin)", "ja" => "64×64 (MC スキン)", "ko" => "64×64 (MC 스킨)" }, variant: sharp_btn) => app.new_canvas(64, 64)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "Minecraft 高清皮肤",
                                        "zh-Hant" => "Minecraft 高畫質皮膚",
                                        "en" => "Minecraft HD Skin",
                                        "ja" => "Minecraft HD スキン",
                                        "ko" => "Minecraft HD 스킨"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "2 倍精度 128×128 像素高清皮肤画布，适合绘制更细腻的二次元纹理。",
                                        "zh-Hant" => "2 倍精度 128×128 像素高畫質皮膚畫布，適合繪製更細膩的二次元紋理。",
                                        "en" => "Double-density 128×128 skin canvas for finer facial and clothing pixel details.",
                                        "ja" => "2 倍密度の 128×128 高精細スキン用キャンバス。細かい表情や衣装の描き込みに最適です。",
                                        "ko" => "2배 밀도의 128×128 고해상도 스킨 캔버스로 섬세한 표정과 의상 묘사에 적합합니다."
                                    },
                                ) {
                                    Button(id: nc_p11, label: tr! { "zh-Hans" => "128×128 (高清皮肤)", "zh-Hant" => "128×128 (高清皮膚)", "en" => "128×128 (HD Skin)", "ja" => "128×128 (HD スキン)", "ko" => "128×128 (HD 스킨)" }, variant: sharp_btn) => app.new_canvas(128, 128)
                                }
                            }
                        }

                        // Custom dimensions 1–16000 + swap + 4 background colors
                        Section(title: tr! { "zh-Hans" => "自定义尺寸", "zh-Hant" => "自訂尺寸", "en" => "Custom Dimensions", "ja" => "カスタムサイズ", "ko" => "사용자 지정 크기" }) {
                            Row(gap: 8, align: center) {
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "画布宽度",
                                        "zh-Hant" => "畫布寬度",
                                        "en" => "Canvas Width",
                                        "ja" => "キャンバスの幅",
                                        "ko" => "캔버스 너비"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "输入新建画布的横向像素数（1–16000 px）。",
                                        "zh-Hant" => "輸入新建畫布的橫向像素數（1–16000 px）。",
                                        "en" => "Specify the horizontal width in pixels for the new canvas (1–16000 px).",
                                        "ja" => "新規キャンバスの横幅ピクセル数（1〜16000 px）を指定します。",
                                        "ko" => "새 캔버스의 가로 픽셀 크기(1~16000 px)를 입력합니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: nc_w,
                                        label: tr! { "zh-Hans" => "宽 (px)", "zh-Hant" => "寬 (px)", "en" => "Width (px)", "ja" => "幅 (px)", "ko" => "너비 (px)" },
                                        value: draft.new_width,
                                        min: 1,
                                        max: 16000,
                                        step: 64,
                                        precision: 0,
                                    )
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "交换宽高",
                                        "zh-Hant" => "交換寬高",
                                        "en" => "Swap Width & Height",
                                        "ja" => "幅と高さを入れ替え",
                                        "ko" => "가로/세로 바꾸기"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "快速互换画布宽度与高度数值，方便横竖构图一键切换。",
                                        "zh-Hant" => "快速互換畫布寬度與高度數值，方便橫豎構圖一鍵切換。",
                                        "en" => "Quickly flip canvas width and height to switch between landscape and portrait.",
                                        "ja" => "キャンバスの縦横数値を素早く入れ替え、横長・縦長を切り替えます。",
                                        "ko" => "캔버스의 너비와 높이를 빠르게 맞바꿔 가로/세로 구도를 전환합니다."
                                    },
                                ) {
                                    IconButton(
                                        id: nc_swap,
                                        icon: "assets/icons/swap.svg",
                                        prominence: plain,
                                        label: tr! { "zh-Hans" => "交换宽高", "zh-Hant" => "交換寬高", "en" => "Swap Dimensions", "ja" => "幅と高さを入替", "ko" => "가로/세로 바꾸기" },
                                    ) => draft.new_width.set(draft.new_height)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "画布高度",
                                        "zh-Hant" => "畫布高度",
                                        "en" => "Canvas Height",
                                        "ja" => "キャンバスの高さ",
                                        "ko" => "캔버스 높이"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "输入新建画布的纵向像素数（1–16000 px）。",
                                        "zh-Hant" => "輸入新建畫布的縱向像素數（1–16000 px）。",
                                        "en" => "Specify the vertical height in pixels for the new canvas (1–16000 px).",
                                        "ja" => "新規キャンバスの縦幅ピクセル数（1〜16000 px）を指定します。",
                                        "ko" => "새 캔버스의 세로 픽셀 크기(1~16000 px)를 입력합니다."
                                    },
                                ) {
                                    NumberInput(
                                        id: nc_h,
                                        label: tr! { "zh-Hans" => "高 (px)", "zh-Hant" => "高 (px)", "en" => "Height (px)", "ja" => "高さ (px)", "ko" => "높이 (px)" },
                                        value: draft.new_height,
                                        min: 1,
                                        max: 16000,
                                        step: 64,
                                        precision: 0,
                                    )
                                }
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "初始背景色",
                                    "zh-Hant" => "初始背景色",
                                    "en" => "Initial Background",
                                    "ja" => "初期背景色",
                                    "ko" => "초기 배경색"
                                },
                                detail: tr! {
                                    "zh-Hans" => "选择新建底层的初始填充：透明、纯白、纯黑或中性灰。",
                                    "zh-Hant" => "選擇新建底層的初始填滿：透明、純白、純黑或中性灰。",
                                    "en" => "Choose the starting paper fill for the base layer: transparent, white, black, or neutral gray.",
                                    "ja" => "新規作成時の下地を透明・白・黒・グレーから選択します。",
                                    "ko" => "새 캔버스 배경을 투명, 흰색, 검정 또는 중립 회색 중에서 선택합니다."
                                },
                            ) {
                                Picker(
                                    id: nc_bg,
                                    label: tr! { "zh-Hans" => "背景色", "zh-Hant" => "背景色", "en" => "Background", "ja" => "背景色", "ko" => "배경색" },
                                    value: draft.new_bg,
                                    style: segmented,
                                )
                            }
                        }
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(
                        id: nc_cancel,
                        label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                        role: cancel,
                        variant: sharp_btn,
                    ) => app.close_dialog()
                    match draft.new_bg {
                        NewCanvasBg::Transparent => {
                            Button(
                                id: nc_create_t,
                                label: tr! { "zh-Hans" => "创建画布", "zh-Hant" => "建立畫布", "en" => "Create", "ja" => "作成", "ko" => "만들기" },
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.new_canvas_with_options(draft.new_title, app.preferences.default_new_width, app.preferences.default_new_height, 0)
                        }
                        NewCanvasBg::White => {
                            Button(
                                id: nc_create_w,
                                label: tr! { "zh-Hans" => "创建画布", "zh-Hant" => "建立畫布", "en" => "Create", "ja" => "作成", "ko" => "만들기" },
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.new_canvas_with_options(draft.new_title, app.preferences.default_new_width, app.preferences.default_new_height, 4294967295)
                        }
                        NewCanvasBg::Black => {
                            Button(
                                id: nc_create_b,
                                label: tr! { "zh-Hans" => "创建画布", "zh-Hant" => "建立畫布", "en" => "Create", "ja" => "作成", "ko" => "만들기" },
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.new_canvas_with_options(draft.new_title, app.preferences.default_new_width, app.preferences.default_new_height, 4278190080)
                        }
                        NewCanvasBg::Gray => {
                            Button(
                                id: nc_create_g,
                                label: tr! { "zh-Hans" => "创建画布", "zh-Hant" => "建立畫布", "en" => "Create", "ja" => "作成", "ko" => "만들기" },
                                prominence: prominent,
                                variant: sharp_primary,
                            ) => app.new_canvas_with_options(draft.new_title, app.preferences.default_new_width, app.preferences.default_new_height, 4286611584)
                        }
                    }
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 3. Canvas Size modal with 9-grid anchor selector.
#[component]
pub fn canvas_size_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 440, cover: compact) {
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
        Modal(width: 440, cover: compact) {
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
        Modal(width: 560, height: 520, cover: compact) {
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
                                    suggested_name: tr! { "zh-Hans" => "artwork.psd", "zh-Hant" => "artwork.psd", "en" => "artwork.psd", "ja" => "artwork.psd", "ko" => "artwork.psd" },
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
                                    suggested_name: tr! { "zh-Hans" => "artwork.sai2", "zh-Hant" => "artwork.sai2", "en" => "artwork.sai2", "ja" => "artwork.sai2", "ko" => "artwork.sai2" },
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
                    Button(
                        id: exp_save,
                        label: tr! { "zh-Hans" => "导出文件…", "zh-Hant" => "匯出檔案…", "en" => "Export File…", "ja" => "ファイルを書き出し…", "ko" => "파일 내보내기…" },
                        prominence: prominent,
                        save: draft.export_artwork_path,
                        suggested_name: tr! { "zh-Hans" => "artwork.png", "zh-Hant" => "artwork.png", "en" => "artwork.png", "ja" => "artwork.png", "ko" => "artwork.png" },
                        variant: sharp_primary,
                    ) => app.export_artwork(draft.export_artwork_path)
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 6. Preferences (v45) modal with 4 tabs + Stylus Diagnostics log + Reset Defaults.
#[component]
pub fn preferences_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 640, height: 520, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Text(
                    content: tr! { "zh-Hans" => "偏好设置", "zh-Hant" => "偏好設定", "en" => "Preferences", "ja" => "環境設定", "ko" => "환경설정" },
                    style: headline,
                )
                Picker(
                    id: pref_tab,
                    label: tr! { "zh-Hans" => "分类", "zh-Hant" => "分類", "en" => "Section", "ja" => "項目", "ko" => "섹션" },
                    selected: app.preferences.active_tab,
                    style: segmented,
                    label_hidden: true,
                ) => app.set_preferences_tab(app.preferences.active_tab)
                Divider

                ScrollView {
                    Form {
                        match app.preferences.active_tab {
                            PreferencesTab::General => {
                                Section(title: tr! { "zh-Hans" => "外观与语言", "zh-Hant" => "外觀與語言", "en" => "Appearance & Language", "ja" => "外観と言語", "ko" => "외관 및 언어" }) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "界面语言",
                                            "zh-Hant" => "介面語言",
                                            "en" => "Interface Language",
                                            "ja" => "表示言語",
                                            "ko" => "표시 언어"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "切换软件菜单与面板的显示语言，支持跟随系统或手动指定 5 种语言。",
                                            "zh-Hant" => "切換軟體選單與面板的顯示語言，支援跟隨系統或手動指定 5 種語言。",
                                            "en" => "Switch UI display language between System Default or any of the 5 supported locales.",
                                            "ja" => "メニューやパネルの表示言語をシステム追従または 5 言語から選択します。",
                                            "ko" => "메뉴와 패널의 표시 언어를 시스템 설정 또는 5개 지원 언어 중 선택합니다."
                                        },
                                    ) {
                                        LanguagePicker(
                                            id: pref_sys_lang,
                                            label: tr! { "zh-Hans" => "界面语言", "zh-Hant" => "介面語言", "en" => "Interface Language", "ja" => "表示言語", "ko" => "표시 언어" },
                                        )
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "界面主题模式",
                                            "zh-Hant" => "介面主題模式",
                                            "en" => "Interface Theme Mode",
                                            "ja" => "テーマモード",
                                            "ko" => "테마 모드"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "在跟随系统、浅色与深色暗房外观之间切换整体工作区色调。",
                                            "zh-Hant" => "在跟隨系統、淺色與深色暗房外觀之間切換整體工作區色調。",
                                            "en" => "Switch overall workspace appearance between System, Light, and Dark studio themes.",
                                            "ja" => "ワークスペース外観をシステム追従・ライト・ダークの間で切り替えます。",
                                            "ko" => "작업 공간 외관을 시스템 따름, 라이트, 다크 테마 사이에서 전환합니다."
                                        },
                                    ) {
                                        Picker(
                                            id: pref_theme,
                                            label: tr! { "zh-Hans" => "主题模式", "zh-Hant" => "主題模式", "en" => "Theme Mode", "ja" => "テーマ", "ko" => "테마 모드" },
                                            selected: app.preferences.theme,
                                            style: segmented,
                                        ) => app.set_theme_mode(app.preferences.theme)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "深色明度预设",
                                            "zh-Hant" => "深色明度預設",
                                            "en" => "Dark Luminance Preset",
                                            "ja" => "ダーク明度プリセット",
                                            "ko" => "다크 명도 프리셋"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "快速选择不同灰阶深度的暗房界面预设，减少长时间绘图视觉疲劳。",
                                            "zh-Hant" => "快速選擇不同灰階深度的暗房介面預設，減少長時間繪圖視覺疲勞。",
                                            "en" => "Pick a neutral dark-room gray preset to reduce eye strain during long drawing sessions.",
                                            "ja" => "長時間の作画でも目が疲れにくい暗室グレーの明度プリセットを切り替えます。",
                                            "ko" => "장시간 작업 시 눈의 피로를 줄이는 다양한 암실 회색 톤 프리셋을 선택합니다."
                                        },
                                    ) {
                                        Picker(
                                            id: pref_dark_tone,
                                            label: tr! { "zh-Hans" => "深色明度预设", "zh-Hant" => "深色明度預設", "en" => "Dark Luminance Preset", "ja" => "ダーク明度プリセット", "ko" => "다크 명도 프리셋" },
                                            selected: app.preferences.dark_tone,
                                            style: segmented,
                                        ) => app.set_dark_theme_tone(app.preferences.dark_tone)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "深色界面亮度",
                                            "zh-Hant" => "深色介面亮度",
                                            "en" => "Dark UI Brightness",
                                            "ja" => "ダーク UI 明度",
                                            "ko" => "다크 UI 밝기"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "精细微调暗房工作区的整体明度（0–1），数值越高界面越柔和明亮。",
                                            "zh-Hant" => "精細微調暗房工作區的整體明度（0–1），數值越高介面越柔和明亮。",
                                            "en" => "Fine-tune dark theme surface luminance (0–1); higher values lift panels toward mid-gray.",
                                            "ja" => "ダークテーマ全体の明るさ（0〜1）を微調整します。高いほど柔らかいグレーになります。",
                                            "ko" => "다크 테마 작업 공간의 전체 명도(0~1)를 미세 조정합니다. 높을수록 부드럽게 밝아집니다."
                                        },
                                    ) {
                                        Slider(
                                            id: pref_dark_brightness,
                                            label: tr! { "zh-Hans" => "深色界面亮度", "zh-Hant" => "深色介面亮度", "en" => "Dark UI Brightness", "ja" => "ダークUI明度", "ko" => "다크 UI 밝기" },
                                            current: app.preferences.dark_brightness,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.02,
                                        ) => app.set_dark_brightness(app.preferences.dark_brightness)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "性能与延迟浮层",
                                            "zh-Hant" => "效能與延遲浮層",
                                            "en" => "Performance & Latency HUD",
                                            "ja" => "パフォーマンス表示",
                                            "ko" => "성능 및 지연 오버레이"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "在画布角落实时显示帧率 FPS、内存占用与笔迹输入延迟诊断信息。",
                                            "zh-Hant" => "在畫布角落即時顯示幀率 FPS、記憶體佔用與筆跡輸入延遲診斷資訊。",
                                            "en" => "Show a live corner overlay with FPS, memory usage, and brush stroke input latency.",
                                            "ja" => "キャンバスの隅に FPS・メモリ使用量・描画入力遅延をリアルタイム表示します。",
                                            "ko" => "캔버스 모서리에 FPS, 메모리 사용량, 브러시 입력 지연 진단을 실시간 표시합니다."
                                        },
                                    ) {
                                        Switch(
                                            id: pref_perf_hud,
                                            label: tr! { "zh-Hans" => "性能与笔迹延迟浮层", "zh-Hant" => "效能與筆跡延遲浮層", "en" => "Performance & Latency HUD", "ja" => "パフォーマンス表示", "ko" => "성능 및 지연 오버레이" },
                                            checked: app.perf.enabled,
                                        ) => app.set_perf_overlay(app.perf.enabled)
                                    }
                                }
                                Section(title: tr! { "zh-Hans" => "扩展插件", "zh-Hant" => "擴充外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }) {
                                    Button(
                                        id: pref_open_plugins,
                                        label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" },
                                        variant: sharp_btn,
                                    ) => app.open_dialog(DialogKind::PluginManager)
                                }
                            }
                            PreferencesTab::Canvas => {
                                Section(title: tr! { "zh-Hans" => "默认新建画布", "zh-Hant" => "預設新建畫布", "en" => "Default New Canvas", "ja" => "新規キャンバス既定値", "ko" => "기본 새 캔버스" }) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "默认画布宽度",
                                            "zh-Hant" => "預設畫布寬度",
                                            "en" => "Default Canvas Width",
                                            "ja" => "既定キャンバス幅",
                                            "ko" => "기본 캔버스 너비"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "设置新建空白画布时的初始默认宽度像素值。",
                                            "zh-Hant" => "設定新建空白畫布時的初始預設寬度像素值。",
                                            "en" => "Set the initial width in pixels prefilled when creating a new blank canvas.",
                                            "ja" => "新規キャンバス作成時に初期入力される横幅ピクセル数を設定します。",
                                            "ko" => "새 빈 캔버스를 만들 때 기본으로 채워지는 가로 픽셀 크기입니다."
                                        },
                                    ) {
                                        NumberInput(
                                            id: pref_def_w,
                                            label: tr! { "zh-Hans" => "默认宽度", "zh-Hant" => "預設寬度", "en" => "Default Width", "ja" => "既定幅", "ko" => "기본 너비" },
                                            current: app.preferences.default_new_width,
                                            min: 1,
                                            max: 16000,
                                            step: 64,
                                            precision: 0,
                                        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "默认画布高度",
                                            "zh-Hant" => "預設畫布高度",
                                            "en" => "Default Canvas Height",
                                            "ja" => "既定キャンバス高さ",
                                            "ko" => "기본 캔버스 높이"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "设置新建空白画布时的初始默认高度像素值。",
                                            "zh-Hant" => "設定新建空白畫布時的初始預設高度像素值。",
                                            "en" => "Set the initial height in pixels prefilled when creating a new blank canvas.",
                                            "ja" => "新規キャンバス作成時に初期入力される縦幅ピクセル数を設定します。",
                                            "ko" => "새 빈 캔버스를 만들 때 기본으로 채워지는 세로 픽셀 크기입니다."
                                        },
                                    ) {
                                        NumberInput(
                                            id: pref_def_h,
                                            label: tr! { "zh-Hans" => "默认高度", "zh-Hant" => "預設高度", "en" => "Default Height", "ja" => "既定高さ", "ko" => "기본 높이" },
                                            current: app.preferences.default_new_height,
                                            min: 1,
                                            max: 16000,
                                            step: 64,
                                            precision: 0,
                                        ) => app.set_default_new_canvas(app.preferences.default_new_width, app.preferences.default_new_height, app.preferences.default_new_bg_argb)
                                    }
                                }
                            }
                            PreferencesTab::BrushStylus => {
                                Section(title: tr! { "zh-Hans" => "数位板与手写笔", "zh-Hant" => "數位板與手寫筆", "en" => "Stylus & Pressure", "ja" => "ペンタブレット・筆圧", "ko" => "스타일러스 및 필압" }) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "启用数位笔压感",
                                            "zh-Hant" => "啟用數位筆筆壓",
                                            "en" => "Enable Stylus Pressure",
                                            "ja" => "筆圧を有効化",
                                            "ko" => "스타일러스 필압 사용"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "让手写笔硬件压力实时驱动笔触粗细与不透明度，关闭则忽略压感。",
                                            "zh-Hant" => "讓手寫筆硬體壓力即時驅動筆觸粗細與不透明度，關閉則忽略筆壓。",
                                            "en" => "Use hardware pen pressure to control stroke size and opacity; disable for uniform strokes.",
                                            "ja" => "スタイラスの筆圧を線の太さや不透明度に反映します。オフで均一線になります。",
                                            "ko" => "펜 압력으로 선 굵기와 불투명도를 실시간 제어하며, 끄면 필압을 무시합니다."
                                        },
                                    ) {
                                        Switch(
                                            id: pref_stylus_on,
                                            label: tr! { "zh-Hans" => "启用压感", "zh-Hant" => "啟用筆壓", "en" => "Enable Pressure", "ja" => "筆圧を有効化", "ko" => "필압 사용" },
                                            checked: app.tools.stylus_pressure_enabled,
                                        ) => app.set_stylus_pressure(app.tools.stylus_pressure_enabled, app.tools.stylus_pressure_curve)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "压感响应曲线",
                                            "zh-Hant" => "筆壓響應曲線",
                                            "en" => "Pressure Response Curve",
                                            "ja" => "筆圧カーブ",
                                            "ko" => "필압 응답 커브"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "调节笔压到笔触粗细的映射斜率（0.25–3.2），低值偏软易出粗线，高值偏硬。",
                                            "zh-Hant" => "調節筆壓到筆觸粗細的映射斜率（0.25–3.2），低值偏軟易出粗線，高值偏硬。",
                                            "en" => "Tune pressure-to-width gamma (0.25–3.2); lower feels softer, higher requires firmer pressure.",
                                            "ja" => "筆圧と線幅の応答カーブ（0.25〜3.2）を調整します。低いほど軽く太く、高いほど硬めになります。",
                                            "ko" => "필압과 선 굵기 반응 곡선(0.25~3.2)을 조절합니다. 낮으면 부드럽고 높으면 단단해집니다."
                                        },
                                    ) {
                                        Slider(
                                            id: pref_stylus_curve,
                                            label: tr! { "zh-Hans" => "压感曲线 (0.25–3.2)", "zh-Hant" => "筆壓曲線 (0.25–3.2)", "en" => "Pressure Curve (0.25–3.2)", "ja" => "筆圧カーブ (0.25–3.2)", "ko" => "필압 커브 (0.25–3.2)" },
                                            current: app.tools.stylus_pressure_curve,
                                            continuous: true,
                                            min: 0.25,
                                            max: 3.2,
                                            step: 0.05,
                                        ) => app.set_stylus_pressure(app.tools.stylus_pressure_enabled, app.tools.stylus_pressure_curve)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "手指触控绘制",
                                            "zh-Hant" => "手指觸控繪製",
                                            "en" => "Finger Touch Drawing",
                                            "ja" => "指での描画を許可",
                                            "ko" => "손가락 터치 그리기"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "开启后允许手指直接在画布落笔；关闭则仅响应数位笔以防误触。",
                                            "zh-Hant" => "開啟後允許手指直接在畫布落筆；關閉則僅響應數位筆以防誤觸。",
                                            "en" => "Allow drawing directly with finger touch; disable for palm rejection with stylus-only input.",
                                            "ja" => "オンで指タッチ描画を許可し、オフでスタイラス専用にして誤タッチを防ぎます。",
                                            "ko" => "켜면 손가락으로 직접 그릴 수 있고, 끄면 펜 입력만 허용해 손바닥 오작동을 방지합니다."
                                        },
                                    ) {
                                        Switch(
                                            id: pref_touch_draw,
                                            label: tr! { "zh-Hans" => "允许手指触控绘制", "zh-Hant" => "允許手指觸控繪製", "en" => "Finger Touch Drawing", "ja" => "指での描画を許可", "ko" => "손가락 터치 그리기" },
                                            checked: app.tools.touch_drawing_enabled,
                                        ) => app.set_touch_drawing(app.tools.touch_drawing_enabled)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "导入自定义笔尖",
                                            "zh-Hant" => "匯入自訂筆尖",
                                            "en" => "Import Custom Brush Tip",
                                            "ja" => "カスタムブラシ先端読込",
                                            "ko" => "사용자 지정 브러시 팁 가져오기"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "从本地导入 .svg 或 .png 图像作为笔刷笔尖素材供编辑器选用。",
                                            "zh-Hant" => "從本機匯入 .svg 或 .png 圖像作為筆刷筆尖素材供編輯器選用。",
                                            "en" => "Add a local .svg or .png texture to the brush tip library for use in the Brush Editor.",
                                            "ja" => "ローカルの .svg または .png 画像をブラシ先端素材として登録します。",
                                            "ko" => "로컬 .svg 또는 .png 이미지를 브러시 편집기용 팁 에셋으로 추가합니다."
                                        },
                                    ) {
                                        Button(
                                            id: pref_import_tip,
                                            label: tr! { "zh-Hans" => "导入自定义笔尖 (.svg/.png)…", "zh-Hant" => "匯入自訂筆尖 (.svg/.png)…", "en" => "Import Brush Tip (.svg/.png)…", "ja" => "ブラシ先端を読込 (.svg/.png)…", "ko" => "브러시 팁 가져오기 (.svg/.png)…" },
                                            pick: draft.brush_shape_file,
                                            files: "picture .svg",
                                            variant: sharp_btn,
                                        ) => draft.brush_shape_pick_trigger.add(1)
                                    }
                                }
                            }
                            PreferencesTab::StorageDiagnostics => {
                                Section(title: tr! { "zh-Hans" => "历史与自动保存", "zh-Hant" => "歷史與自動儲存", "en" => "History & Autosave", "ja" => "履歴と自動保存", "ko" => "기록 및 자동 저장" }) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "撤销步数上限",
                                            "zh-Hant" => "還原步數上限",
                                            "en" => "Undo History Limit",
                                            "ja" => "取り消し履歴の上限",
                                            "ko" => "실행 취소 단계 한도"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "限制画布可保存的历史操作步数（5–200），步数越多内存占用越高。",
                                            "zh-Hant" => "限制畫布可儲存的歷史操作步數（5–200），步數越多記憶體佔用越高。",
                                            "en" => "Set maximum undo/redo steps retained per document (5–200); higher limits use more RAM.",
                                            "ja" => "保持する Undo/Redo ステップ数（5〜200）を設定します。多いほどメモリを使用します。",
                                            "ko" => "문서당 유지할 최대 실행 취소 횟수(5~200)를 설정합니다. 높을수록 메모리를 더 사용합니다."
                                        },
                                    ) {
                                        Slider(
                                            id: pref_hist_limit,
                                            label: tr! { "zh-Hans" => "撤销上限 (5–200)", "zh-Hant" => "還原上限 (5–200)", "en" => "Undo Limit (5–200)", "ja" => "取り消し上限 (5–200)", "ko" => "실행 취소 한도 (5–200)" },
                                            current: app.preferences.history_limit,
                                            continuous: true,
                                            min: 5,
                                            max: 200,
                                            step: 5,
                                        ) => app.set_history_limit(app.preferences.history_limit)
                                    }
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "自动保存清理阈值",
                                            "zh-Hant" => "自動儲存清理門檻",
                                            "en" => "Autosave Cleanup Threshold",
                                            "ja" => "自動保存の整理しきい値",
                                            "ko" => "자동 저장 정리 기준 용량"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "当自动保存目录总容量超过设定 MB 上限时，提示或执行旧备份清理。",
                                            "zh-Hant" => "當自動儲存目錄總容量超過設定 MB 上限時，提示或執行舊備份清理。",
                                            "en" => "Trigger cleanup prompts or pruning once the autosave folder exceeds this MB limit.",
                                            "ja" => "自動保存フォルダの合計容量が設定 MB を超えた際、古い履歴を整理する基準です。",
                                            "ko" => "자동 저장 폴더 용량이 설정한 MB를 초과하면 오래된 백업을 정리하도록 안내합니다."
                                        },
                                    ) {
                                        Slider(
                                            id: pref_autosave_mb,
                                            label: tr! { "zh-Hans" => "自动保存清理阈值 (MB)", "zh-Hant" => "自動儲存清理門檻 (MB)", "en" => "Autosave Cleanup (MB)", "ja" => "自動保存クリーンアップ (MB)", "ko" => "자동 저장 정리 기준 (MB)" },
                                            current: app.preferences.autosave_cleanup_threshold_mb,
                                            continuous: true,
                                            min: 100,
                                            max: 5000,
                                            step: 50,
                                        ) => app.set_autosave_cleanup_threshold(app.preferences.autosave_cleanup_threshold_mb)
                                    }
                                    Row(gap: 8, align: center) {
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "自动保存占用：{b} B",
                                                "zh-Hant" => "自動儲存佔用：{b} B",
                                                "en" => "Autosave Usage: {b} B",
                                                "ja" => "自動保存使用量：{b} B",
                                                "ko" => "자동 저장 용량: {b} B";
                                                b: app.preferences.autosave_total_bytes
                                            },
                                            style: code,
                                            emphasis: secondary,
                                        )
                                        Spacer
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "立即清理自动保存",
                                                "zh-Hant" => "立即清理自動儲存",
                                                "en" => "Clean Up Autosaves Now",
                                                "ja" => "今すぐ自動保存を整理",
                                                "ko" => "지금 자동 저장 정리"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "按当前容量阈值清理较早的自动保存快照，释放本地磁盘空间。",
                                                "zh-Hant" => "按目前容量門檻清理較早的自動儲存快照，釋放本機磁碟空間。",
                                                "en" => "Immediately prune older autosave snapshots down to your configured storage threshold.",
                                                "ja" => "現在のしきい値に従って古い自動保存スナップショットを削除し容量を空けます。",
                                                "ko" => "현재 기준 용량에 따라 오래된 자동 저장 스냅샷을 즉시 정리해 디스크 공간을 확보합니다."
                                            },
                                        ) {
                                            Button(
                                                id: pref_cleanup_now,
                                                label: tr! { "zh-Hans" => "立即清理", "zh-Hant" => "立即清理", "en" => "Clean Up", "ja" => "今すぐ整理", "ko" => "지금 정리" },
                                                variant: sharp_btn,
                                            ) => app.cleanup_autosaves()
                                        }
                                    }
                                }
                                Section(title: tr! { "zh-Hans" => "手写板诊断", "zh-Hant" => "手寫板診斷", "en" => "Tablet Diagnostics", "ja" => "ペンタブレット診断", "ko" => "태블릿 진단" }) {
                                    Row(gap: 8, align: center) {
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "清空数位板诊断日志",
                                                "zh-Hant" => "清空數位板診斷日誌",
                                                "en" => "Clear Diagnostics Log",
                                                "ja" => "診断ログを消去",
                                                "ko" => "진단 로그 지우기"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "清除已记录的手写笔压力、倾角与采样率测试日志以便重新排查。",
                                                "zh-Hant" => "清除已記錄的手寫筆壓力、傾角與取樣率測試日誌以便重新排查。",
                                                "en" => "Reset recorded stylus pressure, tilt, and sample-rate events for a fresh test.",
                                                "ja" => "記録された筆圧・傾き・サンプリング周波数の診断ログをリセットします。",
                                                "ko" => "기록된 필압, 기울기 및 샘플링 속도 진단 로그를 초기화해 새로 점검합니다."
                                            },
                                        ) {
                                            Button(
                                                id: pref_diag_clear,
                                                label: tr! { "zh-Hans" => "清空诊断日志", "zh-Hant" => "清空診斷日誌", "en" => "Clear Diagnostics Log", "ja" => "診断ログを消去", "ko" => "진단 로그 지우기" },
                                                variant: sharp_btn,
                                            ) => app.clear_stylus_diagnostics()
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "恢复默认设置",
                            "zh-Hant" => "恢復預設設定",
                            "en" => "Reset All Preferences",
                            "ja" => "初期設定に戻す",
                            "ko" => "기본값으로 재설정"
                        },
                        detail: tr! {
                            "zh-Hans" => "将主题、新建画布、压感曲线与存储阈值全部重置为出厂默认值。",
                            "zh-Hant" => "將主題、新建畫布、筆壓曲線與儲存門檻全部重設為出廠預設值。",
                            "en" => "Restore theme, default canvas, pressure curve, and storage thresholds to factory defaults.",
                            "ja" => "テーマ・新規キャンバス・筆圧カーブ・自動保存しきい値をすべて初期値へ戻します。",
                            "ko" => "테마, 기본 캔버스, 필압 커브 및 저장 기준을 모두 공장 초기값으로 되돌립니다."
                        },
                    ) {
                        Button(
                            id: pref_reset_def,
                            label: tr! { "zh-Hans" => "恢复默认设置", "zh-Hant" => "恢復預設設定", "en" => "Reset Defaults", "ja" => "初期設定に戻す", "ko" => "기본값으로 재설정" },
                            role: destructive,
                            variant: sharp_btn,
                        ) => app.reset_preferences_to_default()
                    }
                    Spacer
                    Button(
                        id: pref_done,
                        label: tr! { "zh-Hans" => "完成", "zh-Hant" => "完成", "en" => "Done", "ja" => "完了", "ko" => "완료" },
                        prominence: prominent,
                        variant: sharp_primary,
                    ) => app.close_dialog()
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 7a. Brush Library modal: 10 built-in + custom presets, duplicate, delete, `.mrb`/`.abr` import & `.mrb` export.
#[component]
pub fn brush_library_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 620, height: 540, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "笔刷库管理", "zh-Hant" => "筆刷庫管理", "en" => "Brush Library", "ja" => "ブラシライブラリ", "ko" => "브러시 라이브러리" },
                        style: headline,
                    )
                    Spacer
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "导入笔刷包",
                            "zh-Hant" => "匯入筆刷包",
                            "en" => "Import Brush Pack",
                            "ja" => "ブラシパック読込",
                            "ko" => "브러시 팩 가져오기"
                        },
                        detail: tr! {
                            "zh-Hans" => "从本地导入 .mrb 或 Photoshop .abr 笔刷预设到笔刷库。",
                            "zh-Hant" => "從本機匯入 .mrb 或 Photoshop .abr 筆刷預設到筆刷庫。",
                            "en" => "Import MisaRin .mrb or Photoshop .abr brush presets from disk into your library.",
                            "ja" => "ローカルの MisaRin .mrb または Photoshop .abr ブラシをライブラリに追加します。",
                            "ko" => "로컬의 MisaRin .mrb 또는 Photoshop .abr 브러시 프리셋을 라이브러리에 추가합니다."
                        },
                    ) {
                        Button(
                            id: bl_import,
                            label: tr! { "zh-Hans" => "导入 .mrb/.abr…", "zh-Hant" => "匯入 .mrb/.abr…", "en" => "Import .mrb/.abr…", "ja" => ".mrb/.abr 読込…", "ko" => ".mrb/.abr 가져오기…" },
                            pick: draft.brush_import_file,
                            files: ".mrb .abr",
                            variant: sharp_btn,
                        ) => draft.brush_import_pick_trigger.add(1)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "导出当前笔刷",
                            "zh-Hant" => "匯出目前筆刷",
                            "en" => "Export Selected Brush",
                            "ja" => "選択ブラシを書出",
                            "ko" => "선택한 브러시 내보내기"
                        },
                        detail: tr! {
                            "zh-Hans" => "将当前选中的笔刷参数与自定义笔尖打包导出为 .mrb 文件分享。",
                            "zh-Hant" => "將目前選中的筆刷參數與自訂筆尖打包匯出為 .mrb 檔案分享。",
                            "en" => "Package the selected brush settings and custom tip into a shareable .mrb file.",
                            "ja" => "現在選択中のブラシ設定とカスタム先端を .mrb ファイルとして書き出します。",
                            "ko" => "현재 선택한 브러시 설정과 커스텀 팁을 공유 가능한 .mrb 파일로 저장합니다."
                        },
                    ) {
                        Button(
                            id: bl_export,
                            label: tr! { "zh-Hans" => "导出 .mrb…", "zh-Hant" => "匯出 .mrb…", "en" => "Export .mrb…", "ja" => ".mrb 書出…", "ko" => ".mrb 내보내기…" },
                            save: draft.export_brush_path,
                            suggested_name: tr! { "zh-Hans" => "brush.mrb", "zh-Hant" => "brush.mrb", "en" => "brush.mrb", "ja" => "brush.mrb", "ko" => "brush.mrb" },
                            variant: sharp_btn,
                        ) => app.export_brush_file(app.selected_brush_id, draft.export_brush_path)
                    }
                }
                Divider

                ScrollView {
                    Column(gap: 6) {
                        ForEach(items: app.brushes, key: id) |brush| {
                            Stack(variant: layer_row) {
                            Row(gap: 8, padding_x: 8, padding_y: 6, align: center) {
                                Button(
                                    id: bl_pick,
                                    label: brush.name,
                                    prominence: plain,
                                    variant: sharp_btn,
                                ) => app.select_brush(brush.id)
                                if brush.is_builtin {
                                    Badge(content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" }, tone: neutral)
                                }
                                Spacer
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "编辑笔刷参数",
                                        "zh-Hant" => "編輯筆刷參數",
                                        "en" => "Edit Brush Preset",
                                        "ja" => "ブラシ設定を編集",
                                        "ko" => "브러시 프리셋 편집"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "打开笔刷编辑器，调整该预设的笔尖形状、间距、中空描边与网点等属性。",
                                        "zh-Hant" => "開啟筆刷編輯器，調整該預設的筆尖形狀、間距、中空描邊與網點等屬性。",
                                        "en" => "Open the Brush Editor to tune tip shape, spacing, hollow stroke, and screentone.",
                                        "ja" => "ブラシエディターを開き、先端・間隔・中抜き・トーンなどの詳細を調整します。",
                                        "ko" => "브러시 편집기를 열어 팁 모양, 간격, 속빈 선, 스크린톤 등 세부 속성을 조정합니다."
                                    },
                                ) {
                                    Button(
                                        id: bl_edit,
                                        label: tr! { "zh-Hans" => "编辑", "zh-Hant" => "編輯", "en" => "Edit", "ja" => "編集", "ko" => "편집" },
                                        variant: sharp_btn,
                                    ) => app.begin_edit_brush(brush.id)
                                }
                                Tooltip(
                                    content: tr! {
                                        "zh-Hans" => "复制笔刷预设",
                                        "zh-Hant" => "複製筆刷預設",
                                        "en" => "Duplicate Brush Preset",
                                        "ja" => "ブラシを複製",
                                        "ko" => "브러시 프리셋 복제"
                                    },
                                    detail: tr! {
                                        "zh-Hans" => "基于当前笔刷创建可自由修改的独立副本，避免改动内置预设。",
                                        "zh-Hant" => "基於目前筆刷建立可自由修改的獨立副本，避免改動內建預設。",
                                        "en" => "Create an editable copy of this brush so you can customize it without altering the original.",
                                        "ja" => "このブラシから独立した複製を作成し、内蔵プリセットを保ったまま調整します。",
                                        "ko" => "원본을 유지한 채 자유롭게 수정할 수 있는 독립 브러시 사본을 만듭니다."
                                    },
                                ) {
                                    Button(
                                        id: bl_dup,
                                        label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" },
                                        variant: sharp_btn,
                                    ) => app.duplicate_brush(brush.id)
                                }
                                if !brush.is_builtin {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "删除自定义笔刷",
                                            "zh-Hant" => "刪除自訂筆刷",
                                            "en" => "Delete Custom Brush",
                                            "ja" => "カスタムブラシを削除",
                                            "ko" => "사용자 브러시 삭제"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "从笔刷库中永久移除该自定义预设（内置笔刷不可删除）。",
                                            "zh-Hant" => "從筆刷庫中永久移除該自訂預設（內建筆刷不可刪除）。",
                                            "en" => "Permanently remove this custom preset from the library (built-in brushes are protected).",
                                            "ja" => "このカスタムプリセットをライブラリから完全に削除します。",
                                            "ko" => "이 사용자 지정 프리셋을 라이브러리에서 영구 삭제합니다(기본 브러시는 보호됨)."
                                        },
                                    ) {
                                        IconButton(
                                            id: bl_del,
                                            icon: "assets/icons/trash.svg",
                                            font_size: 12,
                                            prominence: plain,
                                            label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                        ) => app.delete_brush(brush.id)
                                    }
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
                        id: bl_close,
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

/// 7b. Brush Editor modal: all 23 brush preset attributes + tip shapes list.
#[component]
pub fn brush_editor_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 600, height: 580, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Text(
                    content: tr! {
                        "zh-Hans" => "笔刷编辑器 · {name}",
                        "zh-Hant" => "筆刷編輯器 · {name}",
                        "en" => "Brush Editor · {name}",
                        "ja" => "ブラシエディター · {name}",
                        "ko" => "브러시 편집기 · {name}";
                        name: app.brush_editor_draft.name
                    },
                    style: headline,
                )
                Divider

                ScrollView {
                    Form {
                        Section(title: tr! { "zh-Hans" => "笔尖与基础属性", "zh-Hant" => "筆尖與基礎屬性", "en" => "Tip & Stroke", "ja" => "先端と基本設定", "ko" => "팁 및 기본 속성" }) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔刷预设名称",
                                    "zh-Hant" => "筆刷預設名稱",
                                    "en" => "Brush Preset Name",
                                    "ja" => "ブラシプリセット名",
                                    "ko" => "브러시 프리셋 이름"
                                },
                                detail: tr! {
                                    "zh-Hans" => "自定义该笔刷在笔刷库与快捷栏中显示的识别名称。",
                                    "zh-Hant" => "自訂該筆刷在筆刷庫與快捷列中顯示的識別名稱。",
                                    "en" => "Set the display name shown in the Brush Library and quick-access palette.",
                                    "ja" => "ブラシライブラリやパレットに表示される識別名を設定します。",
                                    "ko" => "브러시 라이브러리와 빠른 팔레트에 표시되는 브러시 이름을 설정합니다."
                                },
                            ) {
                                TextInput(
                                    id: be_name,
                                    label: tr! { "zh-Hans" => "名称", "zh-Hant" => "名稱", "en" => "Name", "ja" => "名前", "ko" => "이름" },
                                    current: app.brush_editor_draft.name,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔刷作者",
                                    "zh-Hant" => "筆刷作者",
                                    "en" => "Brush Author",
                                    "ja" => "ブラシ作者",
                                    "ko" => "브러시 작성자"
                                },
                                detail: tr! {
                                    "zh-Hans" => "记录制作者署名信息，导出 .mrb 笔刷文件时一并保留。",
                                    "zh-Hant" => "記錄製作者署名資訊，匯出 .mrb 筆刷檔案時一併保留。",
                                    "en" => "Store creator credit metadata that travels with exported .mrb brush files.",
                                    "ja" => "制作者の署名メタデータを記録し、.mrb 書出時に保持します。",
                                    "ko" => "제작자 정보를 기록하며 .mrb 브러시 내보내기 시 함께 저장됩니다."
                                },
                            ) {
                                TextInput(
                                    id: be_author,
                                    label: tr! { "zh-Hans" => "作者", "zh-Hant" => "作者", "en" => "Author", "ja" => "作者", "ko" => "작성자" },
                                    current: app.brush_editor_draft.author,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔刷版本",
                                    "zh-Hant" => "筆刷版本",
                                    "en" => "Brush Version",
                                    "ja" => "ブラシバージョン",
                                    "ko" => "브러시 버전"
                                },
                                detail: tr! {
                                    "zh-Hans" => "标记笔刷预设的版本号，便于更新迭代与团队资产管理。",
                                    "zh-Hant" => "標記筆刷預設的版本號，便於更新迭代與團隊資產管理。",
                                    "en" => "Tag a version number on the preset to track updates when sharing brushes.",
                                    "ja" => "プリセットの版数を記録し、更新管理や共有時に識別しやすくします。",
                                    "ko" => "프리셋 버전 번호를 기록해 업데이트 및 공유 시 버전을 구분합니다."
                                },
                            ) {
                                TextInput(
                                    id: be_version,
                                    label: tr! { "zh-Hans" => "版本", "zh-Hant" => "版本", "en" => "Version", "ja" => "バージョン", "ko" => "버전" },
                                    current: app.brush_editor_draft.version,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "基础笔尖形状",
                                    "zh-Hant" => "基礎筆尖形狀",
                                    "en" => "Base Tip Shape",
                                    "ja" => "基本先端形状",
                                    "ko" => "기본 팁 모양"
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换圆形、方形、三角形、五角星等内置几何笔尖，决定基础笔触轮廓。",
                                    "zh-Hant" => "切換圓形、方形、三角形、五角星等內建幾何筆尖，決定基礎筆觸輪廓。",
                                    "en" => "Choose built-in geometric tips (Circle, Square, Triangle, Star) that define stroke silhouette.",
                                    "ja" => "円形・正方形・三角形・星形などの内蔵ジオメトリ先端を切り替えます。",
                                    "ko" => "원형, 사각형, 삼각형, 별 등 기본 기하학 팁 모양을 선택해 필선 윤곽을 결정합니다."
                                },
                            ) {
                                Picker(
                                    id: be_shape,
                                    label: tr! { "zh-Hans" => "基础笔尖", "zh-Hant" => "基礎筆尖", "en" => "Tip Shape", "ja" => "先端形状", "ko" => "팁 모양" },
                                    selected: app.brush_editor_draft.shape,
                                    style: segmented,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "自定义笔尖素材",
                                    "zh-Hant" => "自訂筆尖素材",
                                    "en" => "Custom Tip Asset",
                                    "ja" => "カスタム先端アセット",
                                    "ko" => "커스텀 팁 에셋"
                                },
                                detail: tr! {
                                    "zh-Hans" => "选用已导入的 .svg/.png 纹理笔尖，塑造铅笔、炭笔或装饰笔触质感。",
                                    "zh-Hant" => "選用已匯入的 .svg/.png 紋理筆尖，塑造鉛筆、炭筆或裝飾筆觸質感。",
                                    "en" => "Bind an imported .svg or .png texture stamp for pencil, charcoal, or decorative brushes.",
                                    "ja" => "取り込んだ .svg/.png テクスチャ先端を割り当て、鉛筆や木炭などの質感を作ります。",
                                    "ko" => "가져온 .svg/.png 텍스처 팁을 적용해 연필, 목탄 또는 장식 질감을 표현합니다."
                                },
                            ) {
                                Picker(
                                    id: be_shape_id,
                                    label: tr! { "zh-Hans" => "笔尖素材", "zh-Hant" => "筆尖素材", "en" => "Tip Asset", "ja" => "先端アセット", "ko" => "팁 에셋" },
                                    selected: app.brush_editor_draft.shape_id,
                                    items: app.brush_shapes,
                                    key: id,
                                    item_label: name,
                                    style: menu,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔尖间距",
                                    "zh-Hant" => "筆尖間距",
                                    "en" => "Stamp Spacing",
                                    "ja" => "ブラシ間隔",
                                    "ko" => "브러시 간격"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制连续笔尖印章的间隔比例；数值越低线条越连贯，越高呈点状排列。",
                                    "zh-Hant" => "控制連續筆尖印章的間隔比例；數值越低線條越連貫，越高呈點狀排列。",
                                    "en" => "Distance ratio between consecutive tip stamps; lower makes smooth lines, higher separates dots.",
                                    "ja" => "スタンプ同士の間隔比率です。低いほど滑らかな線、高いほど点線状になります。",
                                    "ko" => "연속 스탬프 사이의 간격 비율입니다. 낮을수록 매끄럽고 높을수록 점선처럼 찍힙니다."
                                },
                            ) {
                                Slider(
                                    id: be_spacing,
                                    label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" },
                                    current: app.brush_editor_draft.spacing,
                                    continuous: true,
                                    min: 0.02,
                                    max: 2.5,
                                    step: 0.01,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔尖硬度",
                                    "zh-Hant" => "筆尖硬度",
                                    "en" => "Tip Hardness",
                                    "ja" => "先端の硬さ",
                                    "ko" => "팁 경도"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制笔触边缘的锐利度（0–1）；数值越高越硬朗，越低边缘羽化越柔和。",
                                    "zh-Hant" => "控制筆觸邊緣的銳利度（0–1）；數值越高越硬朗，越低邊緣羽化越柔和。",
                                    "en" => "Control edge falloff sharpness (0–1); higher gives crisp hard strokes, lower creates soft airbrushing.",
                                    "ja" => "筆跡エッジの鮮明さ（0〜1）を調整します。高いほど硬く、低いほど柔らかくぼけます。",
                                    "ko" => "브러시 가장자리의 선명도(0~1)를 조절합니다. 높을수록 또렷하고 낮을수록 부드럽게 번집니다."
                                },
                            ) {
                                Slider(
                                    id: be_hardness,
                                    label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                                    current: app.brush_editor_draft.hardness,
                                    continuous: true,
                                    min: 0,
                                    max: 1,
                                    step: 0.01,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "颜料流量",
                                    "zh-Hant" => "顏料流量",
                                    "en" => "Ink Flow",
                                    "ja" => "インク流量",
                                    "ko" => "잉크 흐름"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制单次印章叠加的颜料浓度；数值越低越适合轻柔叠色与水彩过渡。",
                                    "zh-Hant" => "控制單次印章疊加的顏料濃度；數值越低越適合輕柔疊色與水彩過渡。",
                                    "en" => "Amount of pigment deposited per stamp; lower values allow gradual glazing and smooth shading.",
                                    "ja" => "1 スタンプごとの着色量を調整します。低いほど重ね塗りや滑らかなグラデーションに適します。",
                                    "ko" => "스탬프당 채색 농도를 조절합니다. 낮을수록 부드러운 덧칠과 수채화 같은 명암 표현에 좋습니다."
                                },
                            ) {
                                Slider(
                                    id: be_flow,
                                    label: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" },
                                    current: app.brush_editor_draft.flow,
                                    continuous: true,
                                    min: 0.01,
                                    max: 1,
                                    step: 0.01,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔触散布",
                                    "zh-Hant" => "筆觸散布",
                                    "en" => "Stroke Scatter",
                                    "ja" => "散布",
                                    "ko" => "브러시 분산"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制印章沿笔迹法线方向的随机偏移幅度，数值越高颗粒散布越开阔。",
                                    "zh-Hant" => "控制印章沿筆跡法線方向的隨機偏移幅度，數值越高顆粒散布越開闊。",
                                    "en" => "Randomly offset stamps perpendicular to the stroke path; higher values disperse particles wider.",
                                    "ja" => "ストロークに対して垂直方向へスタンプをランダム拡散させます。高いほど広く散ります。",
                                    "ko" => "획 경로 수직 방향으로 스탬프를 무작위 분산시킵니다. 높을수록 입자가 넓게 퍼집니다."
                                },
                            ) {
                                Slider(
                                    id: be_scatter,
                                    label: tr! { "zh-Hans" => "散布", "zh-Hant" => "散布", "en" => "Scatter", "ja" => "散布", "ko" => "분산" },
                                    current: app.brush_editor_draft.scatter,
                                    continuous: true,
                                    min: 0,
                                    max: 1,
                                    step: 0.02,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "抗锯齿等级",
                                    "zh-Hant" => "抗鋸齒等級",
                                    "en" => "Antialias Level",
                                    "ja" => "アンチエイリアス強度",
                                    "ko" => "안티앨리어싱 강도"
                                },
                                detail: tr! {
                                    "zh-Hans" => "为笔触边缘增加多重采样平滑（0–9）；0 级保留像素硬边，越高越平滑。",
                                    "zh-Hant" => "為筆觸邊緣增加多重取樣平滑（0–9）；0 級保留像素硬邊，越高越平滑。",
                                    "en" => "Apply edge multisampling (0–9); 0 keeps crisp binary pixels while higher levels smooth edges.",
                                    "ja" => "筆跡の縁を滑らかにします（0〜9）。0 はドット絵風の硬い線、高いほど滑らかになります。",
                                    "ko" => "브러시 경계를 부드럽게 보정합니다(0~9). 0은 픽셀 경계를 유지하며 높을수록 매끄러워집니다."
                                },
                            ) {
                                Slider(
                                    id: be_aa,
                                    label: tr! { "zh-Hans" => "抗锯齿 (0–9)", "zh-Hant" => "抗鋸齒 (0–9)", "en" => "Antialias (0–9)", "ja" => "アンチエイリアス (0–9)", "ko" => "안티앨리어싱 (0–9)" },
                                    current: app.brush_editor_draft.antialias_level,
                                    continuous: true,
                                    min: 0,
                                    max: 9,
                                    step: 1,
                                ) => app.set_brush_draft_basic(
                                    app.brush_editor_draft.name,
                                    app.brush_editor_draft.shape,
                                    app.brush_editor_draft.shape_id,
                                    app.brush_editor_draft.author,
                                    app.brush_editor_draft.version,
                                    app.brush_editor_draft.spacing,
                                    app.brush_editor_draft.hardness,
                                    app.brush_editor_draft.flow,
                                    app.brush_editor_draft.scatter,
                                    app.brush_editor_draft.antialias_level,
                                )
                            }
                        }
                        Section(title: tr! { "zh-Hans" => "旋转与笔锋", "zh-Hant" => "旋轉與筆鋒", "en" => "Rotation & Taper", "ja" => "回転と入り抜き", "ko" => "회전 및 테이퍼" }) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "随机旋转",
                                    "zh-Hant" => "隨機旋轉",
                                    "en" => "Random Rotation",
                                    "ja" => "ランダム回転",
                                    "ko" => "랜덤 회전"
                                },
                                detail: tr! {
                                    "zh-Hans" => "开启后每个笔尖印章均随机旋转角度，适合方形、星形与肌理笔刷。",
                                    "zh-Hant" => "開啟後每個筆尖印章均隨機旋轉角度，適合方形、星形與肌理筆刷。",
                                    "en" => "Randomly rotate each tip stamp along the stroke for organic texture, square, or star tips.",
                                    "ja" => "スタンプごとに先端角度をランダム回転させ、四角・星形や質感ブラシを自然に演出します。",
                                    "ko" => "획의 각 스탬프를 무작위 각도로 회전해 사각형, 별, 질감 브러시를 자연스럽게 표현합니다."
                                },
                            ) {
                                Switch(
                                    id: be_rand_rot,
                                    label: tr! { "zh-Hans" => "随机旋转", "zh-Hant" => "隨機旋轉", "en" => "Random Rotation", "ja" => "ランダム回転", "ko" => "랜덤 회전" },
                                    checked: app.brush_editor_draft.random_rotation,
                                ) => app.set_brush_draft_rotation(
                                    app.brush_editor_draft.random_rotation,
                                    app.brush_editor_draft.smooth_rotation,
                                    app.brush_editor_draft.rotation_jitter,
                                    app.brush_editor_draft.auto_sharp_taper,
                                    app.brush_editor_draft.snap_to_pixel,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "平滑跟随方向",
                                    "zh-Hant" => "平滑跟隨方向",
                                    "en" => "Smooth Follow Direction",
                                    "ja" => "進行方向への追従",
                                    "ko" => "진행 방향 부드러운 추적"
                                },
                                detail: tr! {
                                    "zh-Hans" => "让非圆形笔尖随运笔切线方向平滑转向，模拟扁头马克笔或书法笔锋。",
                                    "zh-Hant" => "讓非圓形筆尖隨運筆切線方向平滑轉向，模擬扁頭馬克筆或書法筆鋒。",
                                    "en" => "Align non-circular tips smoothly along the stroke tangent like a chisel marker or flat brush.",
                                    "ja" => "非円形ブラシ先端を運筆方向へ滑らかに追従させ、平筆やカリグラフィ表現にします。",
                                    "ko" => "비원형 팁이 획의 진행 방향을 부드럽게 따라가 납작 붓이나 마커 느낌을 냅니다."
                                },
                            ) {
                                Switch(
                                    id: be_smooth_rot,
                                    label: tr! { "zh-Hans" => "平滑跟随方向", "zh-Hant" => "平滑跟隨方向", "en" => "Smooth Rotation", "ja" => "方向追従", "ko" => "부드러운 회전" },
                                    checked: app.brush_editor_draft.smooth_rotation,
                                ) => app.set_brush_draft_rotation(
                                    app.brush_editor_draft.random_rotation,
                                    app.brush_editor_draft.smooth_rotation,
                                    app.brush_editor_draft.rotation_jitter,
                                    app.brush_editor_draft.auto_sharp_taper,
                                    app.brush_editor_draft.snap_to_pixel,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "旋转抖动",
                                    "zh-Hant" => "旋轉抖動",
                                    "en" => "Rotation Jitter",
                                    "ja" => "回転ジッター",
                                    "ko" => "회전 지터"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制笔尖角度的随机偏转幅度（0–1），数值越高笔触纹理越自然多变。",
                                    "zh-Hant" => "控制筆尖角度的隨機偏轉幅度（0–1），數值越高筆觸紋理越自然多變。",
                                    "en" => "Set random angle variance per stamp (0–1); higher values create livelier textured strokes.",
                                    "ja" => "先端角度のランダムな揺らぎ幅（0〜1）です。高いほど自然な質感変化が出ます。",
                                    "ko" => "스탬프마다 적용되는 무작위 각도 변동폭(0~1)입니다. 높을수록 질감이 다채로워집니다."
                                },
                            ) {
                                Slider(
                                    id: be_rot_jit,
                                    label: tr! { "zh-Hans" => "旋转抖动", "zh-Hant" => "旋轉抖動", "en" => "Rotation Jitter", "ja" => "回転ジッター", "ko" => "회전 지터" },
                                    current: app.brush_editor_draft.rotation_jitter,
                                    continuous: true,
                                    min: 0,
                                    max: 1,
                                    step: 0.01,
                                ) => app.set_brush_draft_rotation(
                                    app.brush_editor_draft.random_rotation,
                                    app.brush_editor_draft.smooth_rotation,
                                    app.brush_editor_draft.rotation_jitter,
                                    app.brush_editor_draft.auto_sharp_taper,
                                    app.brush_editor_draft.snap_to_pixel,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "自动锐尖收笔",
                                    "zh-Hant" => "自動銳尖收筆",
                                    "en" => "Auto Sharp Taper",
                                    "ja" => "自動シャープ入り抜き",
                                    "ko" => "자동 뾰족한 시작/끝"
                                },
                                detail: tr! {
                                    "zh-Hans" => "自动收窄笔划起笔与收笔末端，无需重压即可画出赛璐璐利落尖峰。",
                                    "zh-Hant" => "自動收窄筆劃起筆與收筆末端，無需重壓即可畫出賽璐璐俐落尖峰。",
                                    "en" => "Automatically taper stroke entry and exit into crisp cel-style pointed ends.",
                                    "ja" => "ストロークの入りと抜きを自動で細く尖らせ、アニメ線画らしいキレを出します。",
                                    "ko" => "획의 시작과 끝을 자동으로 날카롭게 가늘어지게 해 깔끔한 셀 선화를 그립니다."
                                },
                            ) {
                                Switch(
                                    id: be_taper,
                                    label: tr! { "zh-Hans" => "自动锐尖收笔", "zh-Hant" => "自動銳尖收筆", "en" => "Auto Sharp Taper", "ja" => "自動シャープ抜き", "ko" => "자동 뾰족한 끝" },
                                    checked: app.brush_editor_draft.auto_sharp_taper,
                                ) => app.set_brush_draft_rotation(
                                    app.brush_editor_draft.random_rotation,
                                    app.brush_editor_draft.smooth_rotation,
                                    app.brush_editor_draft.rotation_jitter,
                                    app.brush_editor_draft.auto_sharp_taper,
                                    app.brush_editor_draft.snap_to_pixel,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "对齐像素网格",
                                    "zh-Hant" => "對齊像素網格",
                                    "en" => "Snap to Pixel Grid",
                                    "ja" => "ピクセルグリッド吸着",
                                    "ko" => "픽셀 격자 스냅"
                                },
                                detail: tr! {
                                    "zh-Hans" => "将落笔坐标吸附至整数像素格，配合 0 级抗锯齿用于精准像素画绘制。",
                                    "zh-Hant" => "將落筆座標吸附至整數像素格，配合 0 級抗鋸齒用於精準像素畫繪製。",
                                    "en" => "Lock stamp coordinates to integer pixels; pair with level-0 antialiasing for crisp pixel art.",
                                    "ja" => "描画座標を整数ピクセルへ揃え、アンチエイリアス 0 と合わせて精密なドット絵を描きます。",
                                    "ko" => "좌표를 정수 픽셀에 맞춰 안티앨리어싱 0과 함께 정밀한 픽셀 아트를 그립니다."
                                },
                            ) {
                                Switch(
                                    id: be_snap,
                                    label: tr! { "zh-Hans" => "对齐像素网格", "zh-Hant" => "對齊像素網格", "en" => "Snap to Pixel", "ja" => "ピクセルスナップ", "ko" => "픽셀 스냅" },
                                    checked: app.brush_editor_draft.snap_to_pixel,
                                ) => app.set_brush_draft_rotation(
                                    app.brush_editor_draft.random_rotation,
                                    app.brush_editor_draft.smooth_rotation,
                                    app.brush_editor_draft.rotation_jitter,
                                    app.brush_editor_draft.auto_sharp_taper,
                                    app.brush_editor_draft.snap_to_pixel,
                                )
                            }
                        }
                        Section(title: tr! { "zh-Hans" => "中空描边", "zh-Hant" => "中空描邊", "en" => "Hollow Stroke", "ja" => "中抜き線", "ko" => "속빈 선" }) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "启用中空描边",
                                    "zh-Hant" => "啟用中空描邊",
                                    "en" => "Hollow Stroke",
                                    "ja" => "中抜き描線を有効化",
                                    "ko" => "속빈 선 사용"
                                },
                                detail: tr! {
                                    "zh-Hans" => "将笔划中心挖空仅保留外圈轮廓，适合空心字、发丝轮廓或双线装饰。",
                                    "zh-Hant" => "將筆劃中心挖空僅保留外圈輪廓，適合空心字、髮絲輪廓或雙線裝飾。",
                                    "en" => "Carve out the stroke interior to draw outlined hollow ribbons, hair strands, or double lines.",
                                    "ja" => "ストロークの内側を抜き、外周の輪郭線のみを描画します。飾り線や髪束に便利です。",
                                    "ko" => "획의 내부를 비우고 외곽 윤곽만 그려 속빈 글씨, 머리카락 다발, 이중선 표현에 유용합니다."
                                },
                            ) {
                                Switch(
                                    id: be_hollow,
                                    label: tr! { "zh-Hans" => "启用中空", "zh-Hant" => "啟用中空", "en" => "Hollow Enabled", "ja" => "中抜き有効", "ko" => "속빈 선 사용" },
                                    checked: app.brush_editor_draft.hollow_enabled,
                                ) => app.set_brush_draft_hollow(
                                    app.brush_editor_draft.hollow_enabled,
                                    app.brush_editor_draft.hollow_ratio,
                                    app.brush_editor_draft.hollow_erase_occluded_parts,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "中空描边比率",
                                    "zh-Hant" => "中空描邊比率",
                                    "en" => "Hollow Stroke Ratio",
                                    "ja" => "中抜き比率",
                                    "ko" => "속빈 선 비율"
                                },
                                detail: tr! {
                                    "zh-Hans" => "调整空心内径占比（0.05–0.95），数值越高内部空心越大、外描边越细。",
                                    "zh-Hant" => "調整空心內徑佔比（0.05–0.95），數值越高內部空心越大、外描邊越細。",
                                    "en" => "Control inner cutout ratio (0.05–0.95); higher values widen the hollow core and thin the outline.",
                                    "ja" => "内側の抜き幅割合（0.05〜0.95）です。高いほど中空が広く外枠が細くなります。",
                                    "ko" => "내부 빈 영역의 비율(0.05~0.95)입니다. 값이 높을수록 속이 넓어지고 외곽선이 얇아집니다."
                                },
                            ) {
                                Slider(
                                    id: be_hollow_r,
                                    label: tr! { "zh-Hans" => "中空比例", "zh-Hant" => "中空比例", "en" => "Hollow Ratio", "ja" => "中抜き比率", "ko" => "속빈 비율" },
                                    current: app.brush_editor_draft.hollow_ratio,
                                    continuous: true,
                                    min: 0.05,
                                    max: 0.95,
                                    step: 0.01,
                                ) => app.set_brush_draft_hollow(
                                    app.brush_editor_draft.hollow_enabled,
                                    app.brush_editor_draft.hollow_ratio,
                                    app.brush_editor_draft.hollow_erase_occluded_parts,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "擦除重叠内部（吃掉重合）",
                                    "zh-Hant" => "擦除重疊內部（吃掉重合）",
                                    "en" => "Erase Occluded Parts",
                                    "ja" => "重なり内部を消去",
                                    "ko" => "겹친 내부 지우기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "开启后同图层后画的中空线条会吃掉与下方线条重合的内部，保持清晰遮挡。",
                                    "zh-Hant" => "開啟後同圖層後畫的中空線條會吃掉與下方線條重合的內部，保持清晰遮擋。",
                                    "en" => "Let newer hollow strokes punch through overlapping lines on the same layer for clean overlaps.",
                                    "ja" => "同一レイヤーで後から描いた中抜き線が、下にある線の重なり部分を綺麗に隠します。",
                                    "ko" => "같은 레이어에서 나중에 그린 속빈 선이 아래 선의 겹치는 내부를 깔끔하게 가립니다."
                                },
                            ) {
                                Switch(
                                    id: be_hollow_er,
                                    label: tr! { "zh-Hans" => "擦除重叠内部", "zh-Hant" => "擦除重疊內部", "en" => "Erase Occluded Parts", "ja" => "重なり内部を消去", "ko" => "겹친 내부 지우기" },
                                    checked: app.brush_editor_draft.hollow_erase_occluded_parts,
                                ) => app.set_brush_draft_hollow(
                                    app.brush_editor_draft.hollow_enabled,
                                    app.brush_editor_draft.hollow_ratio,
                                    app.brush_editor_draft.hollow_erase_occluded_parts,
                                )
                            }
                        }
                        Section(title: tr! { "zh-Hans" => "网点纸 (Screentone)", "zh-Hant" => "網點紙 (Screentone)", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }) {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "启用网点纸",
                                    "zh-Hant" => "啟用網點紙",
                                    "en" => "Enable Screentone",
                                    "ja" => "スクリーントーン有効",
                                    "ko" => "스크린톤 사용"
                                },
                                detail: tr! {
                                    "zh-Hans" => "在笔触覆盖区域按固定网屏铺设漫画网点，快速绘制日系黑白网点阴影。",
                                    "zh-Hant" => "在筆觸覆蓋區域按固定網屏鋪設漫畫網點，快速繪製日系黑白網點陰影。",
                                    "en" => "Fill strokes with a screen-aligned halftone pattern for manga shading and retro print textures.",
                                    "ja" => "描いた範囲に固定グリッドの漫画網点パターンを貼り込み、陰影を素早く表現します。",
                                    "ko" => "브러시 영역에 고정 망점 패턴을 채워 만화 톤 명암을 빠르게 표현합니다."
                                },
                            ) {
                                Switch(
                                    id: be_tone_on,
                                    label: tr! { "zh-Hans" => "启用网点", "zh-Hant" => "啟用網點", "en" => "Screentone Enabled", "ja" => "トーン有効", "ko" => "스크린톤 사용" },
                                    checked: app.brush_editor_draft.screentone_enabled,
                                ) => app.set_brush_draft_screentone(
                                    app.brush_editor_draft.screentone_enabled,
                                    app.brush_editor_draft.screentone_shape,
                                    app.brush_editor_draft.screentone_spacing,
                                    app.brush_editor_draft.screentone_dot_size,
                                    app.brush_editor_draft.screentone_rotation,
                                    app.brush_editor_draft.screentone_softness,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "网点形状",
                                    "zh-Hant" => "網點形狀",
                                    "en" => "Screentone Dot Shape",
                                    "ja" => "網点形状",
                                    "ko" => "망점 모양"
                                },
                                detail: tr! {
                                    "zh-Hans" => "切换圆形、方形或线条等半调网点几何样式，匹配不同漫画氛围。",
                                    "zh-Hant" => "切換圓形、方形或線條等半調網點幾何樣式，匹配不同漫畫氛圍。",
                                    "en" => "Choose the halftone cell geometry (dot, square, line) to suit your manga style.",
                                    "ja" => "丸・四角・線などのトーン形状を切り替え、作品トーンに合わせます。",
                                    "ko" => "원형, 사각형, 선 등 하프톤 도트 형태를 전환해 만화 분위기에 맞춥니다."
                                },
                            ) {
                                Picker(
                                    id: be_tone_shape,
                                    label: tr! { "zh-Hans" => "网点形状", "zh-Hant" => "網點形狀", "en" => "Dot Shape", "ja" => "網点形状", "ko" => "도트 모양" },
                                    selected: app.brush_editor_draft.screentone_shape,
                                    style: segmented,
                                ) => app.set_brush_draft_screentone(
                                    app.brush_editor_draft.screentone_enabled,
                                    app.brush_editor_draft.screentone_shape,
                                    app.brush_editor_draft.screentone_spacing,
                                    app.brush_editor_draft.screentone_dot_size,
                                    app.brush_editor_draft.screentone_rotation,
                                    app.brush_editor_draft.screentone_softness,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "网点间距",
                                    "zh-Hant" => "網點間距",
                                    "en" => "Screentone Spacing",
                                    "ja" => "網点間隔",
                                    "ko" => "망점 간격"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制相邻网点中心的像素距离（2–64 px），数值越小网屏线数越细腻。",
                                    "zh-Hant" => "控制相鄰網點中心的像素距離（2–64 px），數值越小網屏線數越細膩。",
                                    "en" => "Distance in pixels between halftone cells (2–64 px); smaller values produce finer screen rulings.",
                                    "ja" => "隣接する網点中心の距離（2〜64 px）です。小さいほど線数が高く繊細になります。",
                                    "ko" => "인접한 도트 중심 간 픽셀 거리(2~64 px)입니다. 작을수록 촘촘한 고선수가 됩니다."
                                },
                            ) {
                                Slider(
                                    id: be_tone_sp,
                                    label: tr! { "zh-Hans" => "网点间距", "zh-Hant" => "網點間距", "en" => "Tone Spacing", "ja" => "線数間隔", "ko" => "톤 간격" },
                                    current: app.brush_editor_draft.screentone_spacing,
                                    continuous: true,
                                    min: 2,
                                    max: 64,
                                    step: 1,
                                ) => app.set_brush_draft_screentone(
                                    app.brush_editor_draft.screentone_enabled,
                                    app.brush_editor_draft.screentone_shape,
                                    app.brush_editor_draft.screentone_spacing,
                                    app.brush_editor_draft.screentone_dot_size,
                                    app.brush_editor_draft.screentone_rotation,
                                    app.brush_editor_draft.screentone_softness,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "网点大小",
                                    "zh-Hant" => "網點大小",
                                    "en" => "Screentone Dot Size",
                                    "ja" => "網点サイズ",
                                    "ko" => "도트 크기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制单个网点占网格的面积比例（0.05–1），数值越高网点灰度越深。",
                                    "zh-Hant" => "控制單個網點佔網格的面積比例（0.05–1），數值越高網點灰度越深。",
                                    "en" => "Control dot coverage within each cell (0.05–1); higher values create darker tonal density.",
                                    "ja" => "1 マスに対する網点の占有率（0.05〜1）です。高いほど濃度が暗くなります。",
                                    "ko" => "셀 안에서 망점이 차지하는 비율(0.05~1)입니다. 값이 높을수록 톤 농도가 짙어집니다."
                                },
                            ) {
                                Slider(
                                    id: be_tone_dot,
                                    label: tr! { "zh-Hans" => "网点大小", "zh-Hant" => "網點大小", "en" => "Dot Size", "ja" => "網点サイズ", "ko" => "도트 크기" },
                                    current: app.brush_editor_draft.screentone_dot_size,
                                    continuous: true,
                                    min: 0.05,
                                    max: 1,
                                    step: 0.01,
                                ) => app.set_brush_draft_screentone(
                                    app.brush_editor_draft.screentone_enabled,
                                    app.brush_editor_draft.screentone_shape,
                                    app.brush_editor_draft.screentone_spacing,
                                    app.brush_editor_draft.screentone_dot_size,
                                    app.brush_editor_draft.screentone_rotation,
                                    app.brush_editor_draft.screentone_softness,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "网点角度",
                                    "zh-Hant" => "網點角度",
                                    "en" => "Screentone Angle",
                                    "ja" => "網点角度",
                                    "ko" => "스크린톤 각도"
                                },
                                detail: tr! {
                                    "zh-Hans" => "旋转网点排列倾角（0°–180°），常用 45° 可减少视觉网格感与摩尔纹。",
                                    "zh-Hant" => "旋轉網點排列傾角（0°–180°），常用 45° 可減少視覺網格感與摩爾紋。",
                                    "en" => "Rotate the halftone screen grid (0°–180°); 45° is standard to avoid harsh grid moiré.",
                                    "ja" => "トーン格子の回転角（0°〜180°）を設定します。45° が定番でモアレを抑えます。",
                                    "ko" => "망점 격자의 회전 각도(0°~180°)를 조절합니다. 45°가 격자감과 모아레를 줄이는 표준입니다."
                                },
                            ) {
                                Slider(
                                    id: be_tone_rot,
                                    label: tr! { "zh-Hans" => "网点角度", "zh-Hant" => "網點角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                                    current: app.brush_editor_draft.screentone_rotation,
                                    continuous: true,
                                    min: 0,
                                    max: 180,
                                    step: 1,
                                ) => app.set_brush_draft_screentone(
                                    app.brush_editor_draft.screentone_enabled,
                                    app.brush_editor_draft.screentone_shape,
                                    app.brush_editor_draft.screentone_spacing,
                                    app.brush_editor_draft.screentone_dot_size,
                                    app.brush_editor_draft.screentone_rotation,
                                    app.brush_editor_draft.screentone_softness,
                                )
                            }
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "网点柔边",
                                    "zh-Hant" => "網點柔邊",
                                    "en" => "Screentone Softness",
                                    "ja" => "網点のぼかし",
                                    "ko" => "망점 부드러움"
                                },
                                detail: tr! {
                                    "zh-Hans" => "控制网点边缘的羽化程度（0–1）；设为 0 保留印刷级二值锐利网点。",
                                    "zh-Hant" => "控制網點邊緣的羽化程度（0–1）；設為 0 保留印刷級二值銳利網點。",
                                    "en" => "Feather halftone dot edges (0–1); set to 0 for crisp print-ready binary dots.",
                                    "ja" => "網点輪郭の柔らかさ（0〜1）です。0 にすると印刷向けのクッキリした二値網点になります。",
                                    "ko" => "도트 가장자리의 번짐 정도(0~1)입니다. 0이면 인쇄용 선명한 이진 망점을 유지합니다."
                                },
                            ) {
                                Slider(
                                    id: be_tone_soft,
                                    label: tr! { "zh-Hans" => "网点柔边", "zh-Hant" => "網點柔邊", "en" => "Softness", "ja" => "ぼかし", "ko" => "부드러움" },
                                    current: app.brush_editor_draft.screentone_softness,
                                    continuous: true,
                                    min: 0,
                                    max: 1,
                                    step: 0.01,
                                ) => app.set_brush_draft_screentone(
                                    app.brush_editor_draft.screentone_enabled,
                                    app.brush_editor_draft.screentone_shape,
                                    app.brush_editor_draft.screentone_spacing,
                                    app.brush_editor_draft.screentone_dot_size,
                                    app.brush_editor_draft.screentone_rotation,
                                    app.brush_editor_draft.screentone_softness,
                                )
                            }
                        }
                    }
                }

                Divider
                Row(gap: 8, align: center) {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "导入笔尖素材",
                            "zh-Hant" => "匯入筆尖素材",
                            "en" => "Import Tip Asset",
                            "ja" => "先端素材を読み込み",
                            "ko" => "팁 에셋 가져오기"
                        },
                        detail: tr! {
                            "zh-Hans" => "从本地导入 .svg 或 .png 图案并立即加入当前笔尖素材列表。",
                            "zh-Hant" => "從本機匯入 .svg 或 .png 圖案並立即加入目前筆尖素材清單。",
                            "en" => "Load a local .svg or .png shape and add it to the brush tip picker immediately.",
                            "ja" => "ローカルの .svg/.png 画像を取り込み、先端アセット一覧へ追加します。",
                            "ko" => "로컬 .svg/.png 모양을 불러와 즉시 팁 에셋 목록에 추가합니다."
                        },
                    ) {
                        Button(
                            id: be_import_shape,
                            label: tr! { "zh-Hans" => "导入笔尖…", "zh-Hant" => "匯入筆尖…", "en" => "Import Tip…", "ja" => "先端読込…", "ko" => "팁 가져오기…" },
                            pick: draft.brush_shape_file,
                            files: "picture .svg",
                            variant: sharp_btn,
                        ) => draft.brush_shape_pick_trigger.add(1)
                    }
                    Spacer
                    Button(id: be_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.close_dialog()
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "保存笔刷修改",
                            "zh-Hant" => "儲存筆刷修改",
                            "en" => "Save Brush Changes",
                            "ja" => "ブラシ変更を保存",
                            "ko" => "브러시 변경 사항 저장"
                        },
                        detail: tr! {
                            "zh-Hans" => "将当前编辑的所有笔尖、旋转、中空与网点参数写回该笔刷预设。",
                            "zh-Hant" => "將目前編輯的所有筆尖、旋轉、中空與網點參數寫回該筆刷預設。",
                            "en" => "Commit all edited tip, rotation, hollow stroke, and screentone attributes to this preset.",
                            "ja" => "編集中の先端・回転・中抜き・トーン設定をこのプリセットへ保存します。",
                            "ko" => "편집한 팁, 회전, 속빈 선 및 스크린톤 속성을 이 브러시 프리셋에 저장합니다."
                        },
                    ) {
                        Button(id: be_save, label: tr! { "zh-Hans" => "保存笔刷", "zh-Hant" => "儲存筆刷", "en" => "Save Brush", "ja" => "保存", "ko" => "저장" }, prominence: prominent, variant: sharp_primary) => app.save_brush_draft()
                    }
                }
            }
            }
        } => app.close_dialog()
    }
}

/// 8. System Font Picker modal with real-time search, native lazy list & 3D text linkage.
#[component]
pub fn font_picker_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 520, height: 480, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! { "zh-Hans" => "系统字体选择", "zh-Hant" => "系統字體選擇", "en" => "System Fonts", "ja" => "システムフォント", "ko" => "시스템 글꼴" },
                        style: headline,
                    )
                    Spacer
                    Text(
                        content: tr! {
                            "zh-Hans" => "当前字体：{f}",
                            "zh-Hant" => "目前字體：{f}",
                            "en" => "Active Font: {f}",
                            "ja" => "現在のフォント：{f}",
                            "ko" => "현재 글꼴: {f}";
                            f: app.text_tool.font_family
                        },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
                Row(gap: 8, align: center) {
                    TextInput(
                        id: fp_search,
                        label: tr! { "zh-Hans" => "搜索字体", "zh-Hant" => "搜尋字體", "en" => "Search Fonts", "ja" => "フォント検索", "ko" => "글꼴 검색" },
                        label_hidden: true,
                        value: draft.font_search_query,
                        prompt: tr! { "zh-Hans" => "输入关键词筛选全部系统字体…", "zh-Hant" => "輸入關鍵字篩選全部系統字體…", "en" => "Filter all system fonts…", "ja" => "キーワードで全フォントを絞り込み…", "ko" => "키워드로 전체 글꼴 검색…" },
                    )
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "预览字号",
                            "zh-Hant" => "預覽字號",
                            "en" => "Preview Font Size",
                            "ja" => "プレビューサイズ",
                            "ko" => "미리보기 글꼴 크기"
                        },
                        detail: tr! {
                            "zh-Hans" => "调整字体列表预览显示的字号大小，便于对比字形细节。",
                            "zh-Hant" => "調整字體清單預覽顯示的字號大小，便於對比字形細節。",
                            "en" => "Adjust the preview point size in the font browser to inspect glyph shapes clearly.",
                            "ja" => "フォント一覧のプレビュー文字サイズを変更し、字形の細部を比較します。",
                            "ko" => "글꼴 목록의 미리보기 크기를 조절해 글자 모양을 자세히 비교합니다."
                        },
                    ) {
                        NumberInput(
                            id: fp_preview_sz,
                            label: tr! { "zh-Hans" => "预览字号", "zh-Hant" => "預覽字號", "en" => "Preview", "ja" => "プレビュー", "ko" => "미리보기" },
                            value: draft.font_preview_size,
                            min: 10,
                            max: 96,
                            step: 2,
                            precision: 0,
                        )
                    }
                }
                ScrollView {
                    Query(
                        id: fp_font_query,
                        query: app.search_fonts(draft.font_search_query),
                        loading: tr! { "zh-Hans" => "正在筛选字体…", "zh-Hant" => "正在篩選字體…", "en" => "Filtering fonts…", "ja" => "フォントを検索中…", "ko" => "글꼴 검색 중…" },
                        empty: tr! { "zh-Hans" => "未找到匹配的系统字体", "zh-Hant" => "找不到相符的系統字體", "en" => "No matching system fonts", "ja" => "一致するフォントがありません", "ko" => "일치하는 시스템 글꼴이 없습니다" },
                        failed: tr! { "zh-Hans" => "字体列表加载失败", "zh-Hant" => "字體清單載入失敗", "en" => "Failed to load fonts", "ja" => "フォント読み込み失敗", "ko" => "글꼴 목록 로드 실패" },
                        icon: "assets/icons/tool_text.svg",
                    ) |fonts| {
                        Column(gap: 4) {
                            ForEach(items: fonts, key: name) |font| {
                                if font.name == app.text_tool.font_family {
                                    Button(
                                        id: fp_font_active,
                                        label: font.name,
                                        width: fill,
                                        prominence: prominent,
                                        variant: sharp_primary,
                                    ) => app.set_text_tool_font(font.name)
                                } else {
                                    Button(
                                        id: fp_font_item,
                                        label: font.name,
                                        width: fill,
                                        variant: sharp_btn,
                                    ) => app.set_text_tool_font(font.name)
                                }
                            }
                        }
                    }
                }
                if draft.font_search_query == "" {
                    Text(
                        content: tr! {
                            "zh-Hans" => "默认展示前 80 项，输入关键词可实时搜索全部系统字体",
                            "zh-Hant" => "預設顯示前 80 項，輸入關鍵字可即時搜尋全部系統字體",
                            "en" => "Showing first 80 fonts; type to search all installed fonts",
                            "ja" => "先頭 80 件を表示中。入力して全システムフォントを検索",
                            "ko" => "상위 80개 글꼴 표시 중, 키워드로 전체 글꼴 검색 가능"
                        },
                        style: caption,
                        emphasis: secondary,
                        lines: 1,
                    )
                }
                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: fp_ok, label: tr! { "zh-Hans" => "完成", "zh-Hant" => "完成", "en" => "Done", "ja" => "完了", "ko" => "완료" }, prominence: prominent, variant: sharp_primary) => app.close_dialog()
                }
            }
            }
        } => app.close_dialog()
    }
}

/// Shared real-time filter parameter controls (all 12 filters, 100% `continuous: true`).
/// Reused by the non-modal floating HUD panel in `canvas_view::filter_floating_panel`
/// and the fallback `filter_modal`.
#[component]
pub fn filter_params_controls(app: misarin::Client) -> impl View {
    ui! {
        Column(gap: 8) {
            match app.filter_session.kind {
                FilterKind::EdgeSoftening => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "边缘柔化等级",
                            "zh-Hant" => "邊緣柔化等級",
                            "en" => "Edge Softening Level",
                            "ja" => "エッジ滑らか化強度",
                            "ko" => "가장자리 부드럽게 강도"
                        },
                        detail: tr! {
                            "zh-Hans" => "平滑线稿与色块锯齿同时保持线条密度（0–9），0 级关闭，越高越柔和。",
                            "zh-Hant" => "平滑線稿與色塊鋸齒同時保持線條密度（0–9），0 級關閉，越高越柔和。",
                            "en" => "Smooth aliased edges while keeping Retas-like line density (0–9); 0 disables softening.",
                            "ja" => "線密度を保ちつつジャギーを滑らかにします（0〜9）。0 は無効、高いほど柔らかくなります。",
                            "ko" => "선 밀도를 유지하면서 계단 현상을 완화합니다(0~9). 0은 끄기, 높을수록 부드러워집니다."
                        },
                    ) {
                        Slider(
                            id: flt_es,
                            label: tr! { "zh-Hans" => "柔化等级", "zh-Hant" => "柔化等級", "en" => "Level", "ja" => "強度", "ko" => "강도" },
                            current: app.filter_session.edge_softening_level,
                            continuous: true,
                            min: 0,
                            max: 9,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.edge_softening_level)
                    }
                }
                FilterKind::LineNarrow => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "线条收窄像素",
                            "zh-Hant" => "線條收窄像素",
                            "en" => "Line Narrow Radius",
                            "ja" => "線の細らせ幅",
                            "ko" => "선 가늘게 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "对线稿图层执行形态学腐蚀收细（0–20 px），数值越大线条收窄越明显。",
                            "zh-Hant" => "對線稿圖層執行形態學腐蝕收細（0–20 px），數值越大線條收窄越明顯。",
                            "en" => "Erode line art thickness by 0–20 px; higher values thin strokes more aggressively.",
                            "ja" => "線画レイヤーを収縮して細くします（0〜20 px）。値が大きいほど線が細くなります。",
                            "ko" => "선화 레이어를 0~20 px 만큼 침식시켜 가늘게 만듭니다. 값이 클수록 선이 얇아집니다."
                        },
                    ) {
                        Slider(
                            id: flt_ln,
                            label: tr! { "zh-Hans" => "收窄 (px)", "zh-Hant" => "收窄 (px)", "en" => "Narrow (px)", "ja" => "細くする (px)", "ko" => "가늘게 (px)" },
                            current: app.filter_session.line_narrow_px,
                            continuous: true,
                            min: 0,
                            max: 20,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.line_narrow_px)
                    }
                }
                FilterKind::FillExpand => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "填色扩展像素",
                            "zh-Hant" => "填色擴展像素",
                            "en" => "Fill Expand Radius",
                            "ja" => "塗り拡張幅",
                            "ko" => "채색 확장 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "向外扩张色块边缘像素（0–20 px），用于消除平涂色块与线稿间的白缝。",
                            "zh-Hant" => "向外擴張色塊邊緣像素（0–20 px），用於消除平塗色塊與線稿間的白縫。",
                            "en" => "Dilate color fill edges outward (0–20 px) to eliminate white gaps along line art.",
                            "ja" => "塗りつぶし領域を外側へ拡張します（0〜20 px）。線画との隙間や白抜けを埋めます。",
                            "ko" => "채색 영역을 바깥쪽으로 0~20 px 확장해 선화와 채색 사이의 흰 틈을 없앱니다."
                        },
                    ) {
                        Slider(
                            id: flt_fe,
                            label: tr! { "zh-Hans" => "扩展 (px)", "zh-Hant" => "擴展 (px)", "en" => "Expand (px)", "ja" => "拡張 (px)", "ko" => "확장 (px)" },
                            current: app.filter_session.fill_expand_px,
                            continuous: true,
                            min: 0,
                            max: 20,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.fill_expand_px)
                    }
                }
                FilterKind::GaussianBlur => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "高斯模糊半径",
                            "zh-Hant" => "高斯模糊半徑",
                            "en" => "Gaussian Blur Radius",
                            "ja" => "ガウスぼかし半径",
                            "ko" => "가우시안 블러 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "控制高斯卷积模糊范围（0–1000 px），数值越大虚化与景深感越强。",
                            "zh-Hant" => "控制高斯捲積模糊範圍（0–1000 px），數值越大虛化與景深感越強。",
                            "en" => "Control Gaussian blur spread (0–1000 px); higher values create stronger soft focus and depth.",
                            "ja" => "ぼかし範囲（0〜1000 px）を調整します。大きいほど強いボケ味や被写界深度が出ます。",
                            "ko" => "블러 확산 범위(0~1000 px)를 조절합니다. 값이 클수록 흐림과 심도 효과가 강해집니다."
                        },
                    ) {
                        Slider(
                            id: flt_gb,
                            label: tr! { "zh-Hans" => "半径 (px)", "zh-Hant" => "半徑 (px)", "en" => "Radius (px)", "ja" => "半径 (px)", "ko" => "반경 (px)" },
                            current: app.filter_session.gaussian_blur_radius,
                            continuous: true,
                            min: 0,
                            max: 1000,
                            step: 0.5,
                        ) => app.set_filter_params(app.filter_session.gaussian_blur_radius, 0.0, 0.0, 0)
                    }
                }
                FilterKind::LeakRemoval => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "去除漏色半径",
                            "zh-Hant" => "去除漏色半徑",
                            "en" => "Leak Removal Radius",
                            "ja" => "塗り残し除去幅",
                            "ko" => "색 번짐/빈틈 제거 반경"
                        },
                        detail: tr! {
                            "zh-Hans" => "自动填补色块边缘针眼与漏色（0–20 px），数值越大修复范围越广。",
                            "zh-Hant" => "自動填補色塊邊緣針眼與漏色（0–20 px），數值越大修復範圍越廣。",
                            "en" => "Detect and fill tiny unpainted pinholes and cel gaps (0–20 px); higher values bridge wider gaps.",
                            "ja" => "線際の細かな塗り残し・ピンホールを自動修復します（0〜20 px）。高いほど広い隙間に対応します。",
                            "ko" => "채색 경계의 미세한 빈틈과 핀홀을 자동 메웁니다(0~20 px). 클수록 넓은 틈을 복구합니다."
                        },
                    ) {
                        Slider(
                            id: flt_lr,
                            label: tr! { "zh-Hans" => "针眼填补 (px)", "zh-Hant" => "針眼填補 (px)", "en" => "Radius (px)", "ja" => "除去幅 (px)", "ko" => "제거 반경 (px)" },
                            current: app.filter_session.leak_removal_px,
                            continuous: true,
                            min: 0,
                            max: 20,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.leak_removal_px)
                    }
                }
                FilterKind::HueSaturation => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "色相偏移",
                            "zh-Hant" => "色相偏移",
                            "en" => "Hue Shift",
                            "ja" => "色相シフト",
                            "ko" => "색조 이동"
                        },
                        detail: tr! {
                            "zh-Hans" => "沿色相环旋转图层整体色调（-180° 至 180°），快速改变配色倾向。",
                            "zh-Hant" => "沿色相環旋轉圖層整體色調（-180° 至 180°），快速改變配色傾向。",
                            "en" => "Rotate all layer hues around the color wheel (-180° to 180°) to recolor palettes quickly.",
                            "ja" => "色相環に沿ってレイヤー全体の色味を回転（-180°〜180°）し、配色を素早く変更します。",
                            "ko" => "색상환을 따라 레이어 전체 색조를 회전(-180°~180°)해 배색을 빠르게 변경합니다."
                        },
                    ) {
                        Slider(
                            id: flt_h,
                            label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" },
                            current: app.filter_session.hue,
                            continuous: true,
                            min: -180,
                            max: 180,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.hue, app.filter_session.saturation, app.filter_session.lightness, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "饱和度调整",
                            "zh-Hant" => "飽和度調整",
                            "en" => "Saturation",
                            "ja" => "彩度調整",
                            "ko" => "채도 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "增减色彩鲜艳程度（-100 至 100），正值更艳丽，负值趋向低饱和灰调。",
                            "zh-Hant" => "增減色彩鮮豔程度（-100 至 100），正值更豔麗，負值趨向低飽和灰調。",
                            "en" => "Boost or mute color vividness (-100 to 100); negative values desaturate toward grayscale.",
                            "ja" => "色の鮮やかさを増減（-100〜100）します。プラスで鮮やか、マイナスで無彩色に近づきます。",
                            "ko" => "색상의 선명도를 증감(-100~100)합니다. 양수는 선명하게, 음수는 무채색에 가깝게 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_s,
                            label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" },
                            current: app.filter_session.saturation,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.hue, app.filter_session.saturation, app.filter_session.lightness, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "明度调整",
                            "zh-Hant" => "明度調整",
                            "en" => "Lightness",
                            "ja" => "明度調整",
                            "ko" => "명도 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "整体提亮或压暗当前图层亮度（-100 至 100），正值偏白，负值偏暗。",
                            "zh-Hant" => "整體提亮或壓暗目前圖層亮度（-100 至 100），正值偏白，負值偏暗。",
                            "en" => "Shift overall layer lightness (-100 to 100); positive lightens toward white, negative darkens.",
                            "ja" => "レイヤー全体の明度を上下（-100〜100）します。プラスで白く、マイナスで暗くなります。",
                            "ko" => "현재 레이어의 전체 밝기를 조절(-100~100)합니다. 양수는 밝게, 음수는 어둡게 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_l,
                            label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Lightness", "ja" => "明度", "ko" => "명도" },
                            current: app.filter_session.lightness,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.hue, app.filter_session.saturation, app.filter_session.lightness, 0)
                    }
                }
                FilterKind::BrightnessContrast => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "亮度调整",
                            "zh-Hant" => "亮度調整",
                            "en" => "Brightness",
                            "ja" => "明るさ調整",
                            "ko" => "밝기 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "线性提升或降低画面整体曝光明暗（-100 至 100）。",
                            "zh-Hant" => "線性提升或降低畫面整體曝光明暗（-100 至 100）。",
                            "en" => "Linearly raise or lower overall layer exposure (-100 to 100).",
                            "ja" => "レイヤー全体の露出を線形に明るくまたは暗く調整（-100〜100）します。",
                            "ko" => "레이어 전체의 노출 밝기를 선형으로 높이거나 낮춥니다(-100~100)."
                        },
                    ) {
                        Slider(
                            id: flt_br,
                            label: tr! { "zh-Hans" => "亮度", "zh-Hant" => "亮度", "en" => "Brightness", "ja" => "明るさ", "ko" => "밝기" },
                            current: app.filter_session.brightness,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.brightness, app.filter_session.contrast, 0.0, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "对比度调整",
                            "zh-Hant" => "對比度調整",
                            "en" => "Contrast",
                            "ja" => "コントラスト調整",
                            "ko" => "대비 조절"
                        },
                        detail: tr! {
                            "zh-Hans" => "拉伸或压缩明暗反差（-100 至 100），正值层次更锐利，负值更柔和偏灰。",
                            "zh-Hant" => "拉伸或壓縮明暗反差（-100 至 100），正值層次更銳利，負值更柔和偏灰。",
                            "en" => "Expand or compress tonal separation (-100 to 100); positive adds punch, negative softens.",
                            "ja" => "明暗のメリハリを調整（-100〜100）します。プラスでくっきり、マイナスで柔らかく平坦になります。",
                            "ko" => "명암 격차를 늘리거나 줄입니다(-100~100). 양수는 선명하게, 음수는 부드럽게 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_ct,
                            label: tr! { "zh-Hans" => "对比度", "zh-Hant" => "對比度", "en" => "Contrast", "ja" => "コントラスト", "ko" => "대비" },
                            current: app.filter_session.contrast,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.brightness, app.filter_session.contrast, 0.0, 0)
                    }
                }
                FilterKind::ColorRange => {
                    Row(gap: 6, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "色数", "zh-Hant" => "色數", "en" => "Colors", "ja" => "色数", "ko" => "색상 수" },
                            style: caption2,
                            emphasis: secondary,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{cur} → {tgt}",
                                "zh-Hant" => "{cur} → {tgt}",
                                "en" => "{cur} → {tgt}",
                                "ja" => "{cur} → {tgt}",
                                "ko" => "{cur} → {tgt}";
                                cur: app.filter_session.color_range_current_colors,
                                tgt: app.filter_session.color_range_target_colors
                            },
                            style: code,
                        )
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "色彩范围目标色数",
                            "zh-Hant" => "色彩範圍目標色數",
                            "en" => "Target Color Count",
                            "ja" => "目標色数",
                            "ko" => "목표 색상 수"
                        },
                        detail: tr! {
                            "zh-Hans" => "将当前图层颜色量化合并为指定色数（1–256），适合赛璐璐减色与像素化。",
                            "zh-Hant" => "將目前圖層顏色量化合併為指定色數（1–256），適合賽璐璐減色與像素化。",
                            "en" => "Quantize layer colors down to 1–256 distinct shades for cel simplification or pixel palettes.",
                            "ja" => "レイヤーの色を指定色数（1〜256）へ減色量子化します。アニメ塗り整理やドット化に最適です。",
                            "ko" => "레이어의 색상을 지정한 수(1~256)로 양자화해 셀 채색 정리나 픽셀 팔레트화에 활용합니다."
                        },
                    ) {
                        Slider(
                            id: flt_cr,
                            label: tr! { "zh-Hans" => "目标色数", "zh-Hant" => "目標色數", "en" => "Target", "ja" => "目標色数", "ko" => "목표 색상" },
                            current: app.filter_session.color_range_target_colors,
                            continuous: true,
                            min: 1,
                            max: 256,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.color_range_target_colors)
                    }
                }
                FilterKind::BlackWhite => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "黑场阈值",
                            "zh-Hant" => "黑場門檻",
                            "en" => "Black Point",
                            "ja" => "黒レベル",
                            "ko" => "블랙 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定转为纯黑的暗部起点（0–100），数值越高画面暗部黑影面积越大。",
                            "zh-Hant" => "設定轉為純黑的暗部起點（0–100），數值越高畫面暗部黑影面積越大。",
                            "en" => "Set the shadow cutoff clipped to pure black (0–100); higher values expand deep black areas.",
                            "ja" => "純黒へ落とす暗部のしきい値（0〜100）です。高いほど黒ベタ領域が広がります。",
                            "ko" => "순수 검정으로 클리핑할 암부 기준(0~100)입니다. 값이 높을수록 어두운 검정 영역이 넓어집니다."
                        },
                    ) {
                        Slider(
                            id: flt_bwb,
                            label: tr! { "zh-Hans" => "黑场", "zh-Hant" => "黑場", "en" => "Black", "ja" => "黒レベル", "ko" => "블랙" },
                            current: app.filter_session.bw_black,
                            continuous: true,
                            min: 0,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "白场阈值",
                            "zh-Hant" => "白場門檻",
                            "en" => "White Point",
                            "ja" => "白レベル",
                            "ko" => "화이트 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定转为纯白的亮部终点（0–100），数值越低高光提纯为纯白的范围越大。",
                            "zh-Hant" => "設定轉為純白的亮部終點（0–100），數值越低高光提純為純白的範圍越大。",
                            "en" => "Set the highlight cutoff clipped to pure white (0–100); lower values brighten more highlights to white.",
                            "ja" => "純白へ飛ばす明部のしきい値（0〜100）です。低いほどハイライトが白く抜けます。",
                            "ko" => "순수 흰색으로 클리핑할 명부 기준(0~100)입니다. 값이 낮을수록 밝은 영역이 흰색으로 넓어집니다."
                        },
                    ) {
                        Slider(
                            id: flt_bww,
                            label: tr! { "zh-Hans" => "白场", "zh-Hant" => "白場", "en" => "White", "ja" => "白レベル", "ko" => "화이트" },
                            current: app.filter_session.bw_white,
                            continuous: true,
                            min: 0,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "黑白中间调",
                            "zh-Hant" => "黑白中間調",
                            "en" => "Midtone Balance",
                            "ja" => "中間調バランス",
                            "ko" => "중간톤 균형"
                        },
                        detail: tr! {
                            "zh-Hans" => "调节灰阶过渡重心（-100 至 100），平衡线稿提取时的灰部明暗分布。",
                            "zh-Hant" => "調節灰階過渡重心（-100 至 100），平衡線稿擷取時的灰部明暗分佈。",
                            "en" => "Shift grayscale midtone gamma (-100 to 100) to balance gray tones when converting to monochrome.",
                            "ja" => "グレースケールの中間階調（-100〜100）を調整し、線画や陰影の濃淡を整えます。",
                            "ko" => "회색조 중간 명암 비중(-100~100)을 조절해 흑백 변환 시 톤 분포를 맞춥니다."
                        },
                    ) {
                        Slider(
                            id: flt_bwm,
                            label: tr! { "zh-Hans" => "中间调", "zh-Hant" => "中間調", "en" => "Midtone", "ja" => "中間調", "ko" => "중간톤" },
                            current: app.filter_session.bw_midtone,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
                }
                FilterKind::Binarize => {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "Alpha 二值化阈值",
                            "zh-Hant" => "Alpha 二值化門檻",
                            "en" => "Alpha Binarize Threshold",
                            "ja" => "アルファ二値化閾値",
                            "ko" => "알파 이진화 임계값"
                        },
                        detail: tr! {
                            "zh-Hans" => "按透明度阈值（0–255）硬切半透明像素，消除抗锯齿灰边还原硬朗像素线。",
                            "zh-Hant" => "按透明度門檻（0–255）硬切半透明像素，消除抗鋸齒灰邊還原硬朗像素線。",
                            "en" => "Hard-cut semi-transparent pixels at alpha 0–255 to strip anti-aliased fringes into crisp cel lines.",
                            "ja" => "不透明度の閾値（0〜255）で半透明ピクセルを切り分け、ジャギーの無い硬い二値線へ変換します。",
                            "ko" => "투명도 기준(0~255)으로 반투명 픽셀을 단절해 안티앨리어싱 잔상을 없애고 선명한 선을 만듭니다."
                        },
                    ) {
                        Slider(
                            id: flt_bin,
                            label: tr! { "zh-Hans" => "Alpha 阈值", "zh-Hant" => "Alpha 門檻", "en" => "Alpha Threshold", "ja" => "閾値", "ko" => "임계값" },
                            current: app.filter_session.binarize_threshold,
                            continuous: true,
                            min: 0,
                            max: 255,
                            step: 1,
                        ) => app.set_filter_params(0.0, 0.0, 0.0, app.filter_session.binarize_threshold)
                    }
                }
                FilterKind::ScanPaperDrawing => {
                    Text(
                        content: tr! {
                            "zh-Hans" => "白纸去背（保留黑/红/蓝/绿线稿）",
                            "zh-Hant" => "白紙去背（保留黑/紅/藍/綠線稿）",
                            "en" => "Paper to alpha (preserves line art)",
                            "ja" => "白紙透過（線画を保持）",
                            "ko" => "흰 종이 투명화 (선화 유지)"
                        },
                        style: caption,
                        emphasis: secondary,
                    )
                }
                FilterKind::Invert => {
                    Text(
                        content: tr! {
                            "zh-Hans" => "颜色反相",
                            "zh-Hant" => "顏色反相",
                            "en" => "Invert layer colors",
                            "ja" => "階調を反転",
                            "ko" => "레이어 색상 반전"
                        },
                        style: caption,
                        emphasis: secondary,
                    )
                }
            }
        }
    }
}

/// 11. Fallback Real-time Filter & Color Range Quantization modal (reuses `filter_params_controls`).
#[component]
pub fn filter_modal(app: misarin::Client) -> impl View {
    ui! {
        Modal(width: 440, cover: compact) {
            Stack(variant: modal_surface) {
            Column(gap: 12, padding: 18) {
                Row(gap: 8, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "{kind}",
                            "zh-Hant" => "{kind}",
                            "en" => "{kind}",
                            "ja" => "{kind}",
                            "ko" => "{kind}";
                            kind: app.filter_session.kind
                        },
                        style: headline,
                    )
                    Spacer
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "切换滤镜类型",
                            "zh-Hant" => "切換濾鏡類型",
                            "en" => "Switch Filter",
                            "ja" => "フィルター切替",
                            "ko" => "필터 전환"
                        },
                        detail: tr! {
                            "zh-Hans" => "在 12 种实时图层滤镜与赛璐璐处理算法之间快速切换预览。",
                            "zh-Hant" => "在 12 種即時圖層濾鏡與賽璐璐處理演算法之間快速切換預覽。",
                            "en" => "Quickly switch between all 12 real-time layer filters and cel-shading algorithms.",
                            "ja" => "12 種類のリアルタイムフィルターおよびアニメ塗り処理を素早く切り替えます。",
                            "ko" => "12종의 실시간 레이어 필터와 셀 채색 처리 알고리즘 간에 빠르게 전환합니다."
                        },
                    ) {
                        Picker(
                            id: flt_switch_kind,
                            label: tr! { "zh-Hans" => "切换滤镜", "zh-Hant" => "切換濾鏡", "en" => "Filter", "ja" => "フィルター", "ko" => "필터" },
                            selected: app.filter_session.kind,
                            style: menu,
                            label_hidden: true,
                        ) => app.begin_filter(app.filter_session.kind)
                    }
                }
                Divider
                filter_params_controls(app: app)
                Divider
                Row(gap: 8, align: center) {
                    Spacer
                    Button(id: flt_cancel, label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" }, role: cancel, variant: sharp_btn) => app.cancel_filter()
                    Button(id: flt_apply, label: tr! { "zh-Hans" => "应用", "zh-Hant" => "套用", "en" => "Apply", "ja" => "適用", "ko" => "적용" }, prominence: prominent, variant: sharp_primary) => app.commit_filter()
                }
            }
            }
        } => app.cancel_filter()
    }
}

/// 12. Floating Palette Manager modal: canvas color extraction (2–32), new/rename palette,
/// gradient palette, `.gpl`/`.ase`/`.aseprite`/`.json` import & format-accurate export,
/// and interactive dynamic swatch grids.
#[component]
pub fn palette_manager_modal(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 600, height: 560, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 18) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "调色盘管理", "zh-Hant" => "調色盤管理", "en" => "Palette Manager", "ja" => "パレット管理", "ko" => "팔레트 관리" },
                            style: headline,
                        )
                        Spacer
                        Button(
                            id: pm_open_float,
                            label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                            icon: "assets/icons/palette.svg",
                            variant: sharp_btn,
                        ) => windows.palette_window.open()
                    }
                    Divider

                    // Canvas extraction row: 4 / 8 / 12 / 16 / 32 presets + custom 2..=32
                    Row(gap: 6, align: center) {
                        Button(id: pm_ex_4, label: tr! { "zh-Hans" => "提色 4", "zh-Hant" => "提色 4", "en" => "Extract 4", "ja" => "4色", "ko" => "4색" }, variant: sharp_btn) => app.extract_palette_from_canvas(4)
                        Button(id: pm_ex_8, label: tr! { "zh-Hans" => "提色 8", "zh-Hant" => "提色 8", "en" => "Extract 8", "ja" => "8色", "ko" => "8색" }, variant: sharp_btn) => app.extract_palette_from_canvas(8)
                        Button(id: pm_ex_12, label: tr! { "zh-Hans" => "提色 12", "zh-Hant" => "提色 12", "en" => "Extract 12", "ja" => "12色", "ko" => "12색" }, variant: sharp_btn) => app.extract_palette_from_canvas(12)
                        Button(id: pm_ex_16, label: tr! { "zh-Hans" => "提色 16", "zh-Hant" => "提色 16", "en" => "Extract 16", "ja" => "16色", "ko" => "16색" }, variant: sharp_btn) => app.extract_palette_from_canvas(16)
                        Button(id: pm_ex_32, label: tr! { "zh-Hans" => "提色 32", "zh-Hant" => "提色 32", "en" => "Extract 32", "ja" => "32色", "ko" => "32색" }, variant: sharp_btn) => app.extract_palette_from_canvas(32)
                        Spacer
                        NumberInput(
                            id: pm_ex_custom_num,
                            label: tr! { "zh-Hans" => "色数", "zh-Hant" => "色數", "en" => "Colors", "ja" => "色数", "ko" => "색상 수" },
                            label_hidden: true,
                            current: app.color.palette_extract_count,
                            min: 2,
                            max: 32,
                            step: 1,
                            precision: 0,
                        ) => app.set_palette_extract_count(app.color.palette_extract_count)
                        Button(
                            id: pm_ex_custom_go,
                            label: tr! { "zh-Hans" => "提色", "zh-Hant" => "提色", "en" => "Extract", "ja" => "抽出", "ko" => "추출" },
                            variant: sharp_btn,
                        ) => app.extract_palette_from_canvas(app.color.palette_extract_count)
                    }

                    // Create new / Gradient / Import / Export Format row
                    Row(gap: 6, align: center) {
                        TextInput(
                            id: pm_new_name,
                            label: tr! { "zh-Hans" => "新建色板名称", "zh-Hant" => "新建色板名稱", "en" => "New Palette Name", "ja" => "新規パレット名", "ko" => "새 팔레트 이름" },
                            label_hidden: true,
                            value: draft.palette_new_name,
                            prompt: tr! { "zh-Hans" => "新色板名称…", "zh-Hant" => "新色板名稱…", "en" => "New palette name…", "ja" => "新規パレット名…", "ko" => "새 팔레트 이름…" },
                        )
                        Button(
                            id: pm_create,
                            label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "신규" },
                            variant: sharp_btn,
                        ) => app.create_palette_card(draft.palette_new_name)
                        Button(
                            id: pm_grad,
                            label: tr! { "zh-Hans" => "主色渐变", "zh-Hant" => "主色漸層", "en" => "Gradient", "ja" => "グラデーション", "ko" => "그라데이션" },
                            variant: sharp_btn,
                        ) => app.generate_gradient_palette()
                        Button(
                            id: pm_import,
                            label: tr! { "zh-Hans" => "导入…", "zh-Hant" => "匯入…", "en" => "Import…", "ja" => "読込…", "ko" => "가져오기…" },
                            pick: draft.palette_import_file,
                            files: ".gpl .ase .aseprite .json",
                            variant: sharp_btn,
                        ) => draft.palette_pick_trigger.add(1)
                        Picker(
                            id: pm_exp_fmt,
                            label: tr! { "zh-Hans" => "导出格式", "zh-Hant" => "匯出格式", "en" => "Export Format", "ja" => "書き出し形式", "ko" => "내보내기 형식" },
                            value: draft.palette_export_format,
                            style: menu,
                            label_hidden: true,
                        )
                    }

                    Divider

                    // Scrollable list of palette cards with full clickable swatch grids
                    ScrollView {
                        Column(gap: 8) {
                            ForEach(items: app.color.palette_cards, key: id) |card| {
                                if card.id == app.color.active_palette_id {
                                    Stack(variant: layer_row_active) {
                                        Column(gap: 6, padding: 8) {
                                            Row(gap: 6, align: center) {
                                                Button(
                                                    id: pm_sel_active,
                                                    label: card.name,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: layer_name_active,
                                                ) => app.select_palette_card(card.id)
                                                Text(
                                                    content: tr! { "zh-Hans" => "{n} 色", "zh-Hant" => "{n} 色", "en" => "{n}", "ja" => "{n}色", "ko" => "{n}색"; n: card.color_count },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                                Spacer
                                                Tooltip(content: tr! { "zh-Hans" => "存入当前前景色", "zh-Hant" => "存入目前前景色", "en" => "Add Current Foreground", "ja" => "描画色を追加", "ko" => "현재 전경색 추가" }) {
                                                    IconButton(
                                                        id: pm_add_fg_active,
                                                        icon: "plus",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "存入前景色", "zh-Hant" => "存入前景色", "en" => "Add Foreground", "ja" => "描画色追加", "ko" => "전경색 추가" },
                                                    ) => app.add_primary_color_to_palette(card.id)
                                                }
                                                Button(
                                                    id: pm_open_win_active,
                                                    label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                                    height: 22,
                                                    variant: sharp_micro,
                                                ) => app.open_palette_card(card.id)
                                                Tooltip(content: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" }) {
                                                    IconButton(
                                                        id: pm_rename_active,
                                                        icon: "assets/icons/layer_rename.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" },
                                                    ) => draft.palette_rename_card_id.set(card.id)
                                                }
                                                match draft.palette_export_format {
                                                    PaletteExportFormat::Gpl => {
                                                        Button(
                                                            id: pm_exp_gpl_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.gpl", "zh-Hant" => "palette.gpl", "en" => "palette.gpl", "ja" => "palette.gpl", "ko" => "palette.gpl" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Ase => {
                                                        Button(
                                                            id: pm_exp_ase_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.ase", "zh-Hant" => "palette.ase", "en" => "palette.ase", "ja" => "palette.ase", "ko" => "palette.ase" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Aseprite => {
                                                        Button(
                                                            id: pm_exp_aseprite_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.aseprite", "zh-Hant" => "palette.aseprite", "en" => "palette.aseprite", "ja" => "palette.aseprite", "ko" => "palette.aseprite" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Json => {
                                                        Button(
                                                            id: pm_exp_json_a,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.json", "zh-Hant" => "palette.json", "en" => "palette.json", "ja" => "palette.json", "ko" => "palette.json" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                }
                                                IconButton(
                                                    id: pm_del_active,
                                                    icon: "assets/icons/trash.svg",
                                                    font_size: 11,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: sharp_tool,
                                                    label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                ) => app.remove_palette_card(card.id)
                                            }

                                            if draft.palette_rename_card_id == card.id {
                                                Row(gap: 6, align: center) {
                                                    TextInput(
                                                        id: pm_ren_in_a,
                                                        label: tr! { "zh-Hans" => "新名称", "zh-Hant" => "新名稱", "en" => "New Name", "ja" => "新しい名前", "ko" => "새 이름" },
                                                        label_hidden: true,
                                                        value: draft.palette_rename_text,
                                                        prompt: tr! { "zh-Hans" => "输入新名称…", "zh-Hant" => "輸入新名稱…", "en" => "Enter new name…", "ja" => "新しい名前を入力…", "ko" => "새 이름 입력…" },
                                                    )
                                                    Button(
                                                        id: pm_ren_ok_a,
                                                        label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                                        height: 22,
                                                        variant: sharp_primary,
                                                    ) => app.rename_palette_card(card.id, draft.palette_rename_text)
                                                    Button(
                                                        id: pm_ren_cancel_a,
                                                        label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                                        height: 22,
                                                        variant: sharp_micro,
                                                    ) => draft.palette_rename_card_id.set("")
                                                }
                                            }

                                            Flow(gap: 4) {
                                                ForEach(items: card.swatches, key: id) |swatch| {
                                                    Stack(variant: swatch_cell, width: 20, height: 20) {
                                                        Tooltip(
                                                            content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip },
                                                        ) {
                                                            Button(
                                                                id: pm_sw_a,
                                                                label: swatch.hex,
                                                                variant: swatch_btn,
                                                            ) {
                                                                Image(
                                                                    source: swatch.image_url,
                                                                    width: 20,
                                                                    height: 20,
                                                                    fit: fill,
                                                                    label: swatch.hex,
                                                                )
                                                            } => app.set_primary_color_argb(swatch.argb)
                                                        }
                                                        ContextMenu {
                                                            MenuItem(
                                                                id: pm_cm_fg_a,
                                                                label: tr! { "zh-Hans" => "设为前景色", "zh-Hant" => "設為前景色", "en" => "Set as Foreground", "ja" => "描画色に設定", "ko" => "전경색으로 설정" },
                                                            ) => app.set_primary_color_argb(swatch.argb)
                                                            MenuItem(
                                                                id: pm_cm_bg_a,
                                                                label: tr! { "zh-Hans" => "设为背景色", "zh-Hant" => "設為背景色", "en" => "Set as Background", "ja" => "背景色に設定", "ko" => "배경색으로 설정" },
                                                            ) => app.set_secondary_color_argb(swatch.argb)
                                                            Divider
                                                            MenuItem(
                                                                id: pm_cm_del_a,
                                                                label: tr! { "zh-Hans" => "从调色板移除", "zh-Hant" => "從調色盤移除", "en" => "Remove from Palette", "ja" => "パレットから削除", "ko" => "팔레트에서 제거" },
                                                                role: destructive,
                                                            ) => app.remove_color_from_palette(card.id, swatch.index)
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    Stack(variant: layer_row) {
                                        Column(gap: 6, padding: 8) {
                                            Row(gap: 6, align: center) {
                                                Button(
                                                    id: pm_sel_idle,
                                                    label: card.name,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: layer_name_idle,
                                                ) => app.select_palette_card(card.id)
                                                Text(
                                                    content: tr! { "zh-Hans" => "{n} 色", "zh-Hant" => "{n} 色", "en" => "{n}", "ja" => "{n}色", "ko" => "{n}색"; n: card.color_count },
                                                    style: code,
                                                    emphasis: secondary,
                                                    lines: 1,
                                                )
                                                Spacer
                                                Tooltip(content: tr! { "zh-Hans" => "存入当前前景色", "zh-Hant" => "存入目前前景色", "en" => "Add Current Foreground", "ja" => "描画色を追加", "ko" => "현재 전경색 추가" }) {
                                                    IconButton(
                                                        id: pm_add_fg_idle,
                                                        icon: "plus",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "存入前景色", "zh-Hant" => "存入前景色", "en" => "Add Foreground", "ja" => "描画色追加", "ko" => "전경색 추가" },
                                                    ) => app.add_primary_color_to_palette(card.id)
                                                }
                                                Button(
                                                    id: pm_open_win_idle,
                                                    label: tr! { "zh-Hans" => "浮窗", "zh-Hant" => "浮窗", "en" => "Float", "ja" => "浮動", "ko" => "플로팅" },
                                                    height: 22,
                                                    variant: sharp_micro,
                                                ) => app.open_palette_card(card.id)
                                                Tooltip(content: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" }) {
                                                    IconButton(
                                                        id: pm_rename_idle,
                                                        icon: "assets/icons/layer_rename.svg",
                                                        font_size: 11,
                                                        height: 22,
                                                        prominence: plain,
                                                        variant: sharp_tool,
                                                        label: tr! { "zh-Hans" => "重命名", "zh-Hant" => "重新命名", "en" => "Rename", "ja" => "名前変更", "ko" => "이름 변경" },
                                                    ) => draft.palette_rename_card_id.set(card.id)
                                                }
                                                match draft.palette_export_format {
                                                    PaletteExportFormat::Gpl => {
                                                        Button(
                                                            id: pm_exp_gpl_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.gpl", "zh-Hant" => "palette.gpl", "en" => "palette.gpl", "ja" => "palette.gpl", "ko" => "palette.gpl" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Ase => {
                                                        Button(
                                                            id: pm_exp_ase_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.ase", "zh-Hant" => "palette.ase", "en" => "palette.ase", "ja" => "palette.ase", "ko" => "palette.ase" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Aseprite => {
                                                        Button(
                                                            id: pm_exp_aseprite_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.aseprite", "zh-Hant" => "palette.aseprite", "en" => "palette.aseprite", "ja" => "palette.aseprite", "ko" => "palette.aseprite" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                    PaletteExportFormat::Json => {
                                                        Button(
                                                            id: pm_exp_json_i,
                                                            label: tr! { "zh-Hans" => "导出…", "zh-Hant" => "匯出…", "en" => "Export…", "ja" => "書出…", "ko" => "내보내기…" },
                                                            height: 22,
                                                            save: draft.export_palette_path,
                                                            suggested_name: tr! { "zh-Hans" => "palette.json", "zh-Hant" => "palette.json", "en" => "palette.json", "ja" => "palette.json", "ko" => "palette.json" },
                                                            variant: sharp_micro,
                                                        ) => app.export_palette_file(card.id, draft.palette_export_format, draft.export_palette_path)
                                                    }
                                                }
                                                IconButton(
                                                    id: pm_del_idle,
                                                    icon: "assets/icons/trash.svg",
                                                    font_size: 11,
                                                    height: 22,
                                                    prominence: plain,
                                                    variant: sharp_tool,
                                                    label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                ) => app.remove_palette_card(card.id)
                                            }

                                            if draft.palette_rename_card_id == card.id {
                                                Row(gap: 6, align: center) {
                                                    TextInput(
                                                        id: pm_ren_in_i,
                                                        label: tr! { "zh-Hans" => "新名称", "zh-Hant" => "新名稱", "en" => "New Name", "ja" => "新しい名前", "ko" => "새 이름" },
                                                        label_hidden: true,
                                                        value: draft.palette_rename_text,
                                                        prompt: tr! { "zh-Hans" => "输入新名称…", "zh-Hant" => "輸入新名稱…", "en" => "Enter new name…", "ja" => "新しい名前を入力…", "ko" => "새 이름 입력…" },
                                                    )
                                                    Button(
                                                        id: pm_ren_ok_i,
                                                        label: tr! { "zh-Hans" => "确定", "zh-Hant" => "確定", "en" => "Apply", "ja" => "適用", "ko" => "적용" },
                                                        height: 22,
                                                        variant: sharp_primary,
                                                    ) => app.rename_palette_card(card.id, draft.palette_rename_text)
                                                    Button(
                                                        id: pm_ren_cancel_i,
                                                        label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                                                        height: 22,
                                                        variant: sharp_micro,
                                                    ) => draft.palette_rename_card_id.set("")
                                                }
                                            }

                                            Flow(gap: 4) {
                                                ForEach(items: card.swatches, key: id) |swatch| {
                                                    Stack(variant: swatch_cell, width: 20, height: 20) {
                                                        Tooltip(
                                                            content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: swatch.tooltip },
                                                        ) {
                                                            Button(
                                                                id: pm_sw_i,
                                                                label: swatch.hex,
                                                                variant: swatch_btn,
                                                            ) {
                                                                Image(
                                                                    source: swatch.image_url,
                                                                    width: 20,
                                                                    height: 20,
                                                                    fit: fill,
                                                                    label: swatch.hex,
                                                                )
                                                            } => app.set_primary_color_argb(swatch.argb)
                                                        }
                                                        ContextMenu {
                                                            MenuItem(
                                                                id: pm_cm_fg_i,
                                                                label: tr! { "zh-Hans" => "设为前景色", "zh-Hant" => "設為前景色", "en" => "Set as Foreground", "ja" => "描画色に設定", "ko" => "전경색으로 설정" },
                                                            ) => app.set_primary_color_argb(swatch.argb)
                                                            MenuItem(
                                                                id: pm_cm_bg_i,
                                                                label: tr! { "zh-Hans" => "设为背景色", "zh-Hant" => "設為背景色", "en" => "Set as Background", "ja" => "背景色に設定", "ko" => "배경색으로 설정" },
                                                            ) => app.set_secondary_color_argb(swatch.argb)
                                                            Divider
                                                            MenuItem(
                                                                id: pm_cm_del_i,
                                                                label: tr! { "zh-Hans" => "从调色板移除", "zh-Hant" => "從調色盤移除", "en" => "Remove from Palette", "ja" => "パレットから削除", "ko" => "팔레트에서 제거" },
                                                                role: destructive,
                                                            ) => app.remove_color_from_palette(card.id, swatch.index)
                                                        }
                                                    }
                                                }
                                            }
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
                            id: pm_close,
                            label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => draft.palette_dialog_open.set(false)
                    }
                }
            }
        } => draft.palette_dialog_open.set(false)
    }
}
