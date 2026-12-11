//! Core application modals routed from `app.active_dialog`:
//! About, NewCanvas (4 layouts + 11 resolution presets + 4 backgrounds),
//! CanvasSize (9-grid anchor), ImageSize, Export (Bitmap + Vector SVG + PSD/SAI2),
//! Preferences (4 tabs + Stylus Diagnostics), BrushLibrary, BrushEditor (23 attrs),
//! FontPicker, Filter (12 real-time filters including ColorRange 1–256 quantization),
//! and Floating Palette Manager.

use crate::actions_dialogs::*;
use crate::anime_pose_ui::*;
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
            DialogKind::BrushLibrary => { brush_studio_modal(app: app) }
            DialogKind::BrushEditor => { brush_studio_modal(app: app) }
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
            DialogKind::AnimePoseStudio => { anime_pose_studio_modal(app: app) }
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
                                "zh-Hans" => "开源致谢：cube-3d-text · Aseprite · Blockbench",
                                "zh-Hant" => "開源致謝：cube-3d-text · Aseprite · Blockbench",
                                "en" => "Credits: cube-3d-text · Aseprite · Blockbench",
                                "ja" => "謝辞：cube-3d-text · Aseprite · Blockbench",
                                "ko" => "오픈소스 감사: cube-3d-text · Aseprite · Blockbench"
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
                                Section(title: tr! { "zh-Hans" => "画布显示", "zh-Hant" => "畫布顯示", "en" => "Canvas Display", "ja" => "キャンバス表示", "ko" => "캔버스 표시" }) {
                                    Tooltip(
                                        content: tr! {
                                            "zh-Hans" => "画布缩放过滤",
                                            "zh-Hant" => "畫布縮放過濾",
                                            "en" => "Canvas Scaling Filter",
                                            "ja" => "キャンバス補間モード",
                                            "ko" => "캔버스 스케일링 필터"
                                        },
                                        detail: tr! {
                                            "zh-Hans" => "智能：缩小三线性、200% 及 100% 最邻近、≤512 像素画全程最邻近；平滑：200% 以下平滑；最邻近：全程锐利像素。",
                                            "zh-Hant" => "智慧：縮小三線性、200% 與 100% 最鄰近、≤512 像素畫全程最鄰近；平滑：200% 以下平滑；最鄰近：全程銳利像素。",
                                            "en" => "Smart: trilinear minification, nearest at 100% and ≥200% (and ≤512px pixel art); Smooth: smooth below 200%; Nearest: crisp pixels at all scales.",
                                            "ja" => "スマート：縮小時はトライリニア、100% と 200% 以上・512px 以下はニアレスト；スムーズ：200% 未満を補間；ニアレスト：常に補間なし。",
                                            "ko" => "스마트: 축소 시 삼선형, 100%·200% 이상 및 ≤512px 픽셀아트는 최근접; 부드럽게: 200% 미만 보간; 최근접: 항상 보간 없음."
                                        },
                                    ) {
                                        Picker(
                                            id: pref_canvas_filter_mode,
                                            label: tr! { "zh-Hans" => "缩放过滤模式", "zh-Hant" => "縮放過濾模式", "en" => "Scaling Filter", "ja" => "表示補間", "ko" => "스케일링 필터" },
                                            selected: app.preferences.canvas_filter_mode,
                                            style: segmented,
                                        ) => app.set_canvas_filter_mode(app.preferences.canvas_filter_mode)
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
                            PreferencesTab::Shortcuts => {
                                Section(title: tr! { "zh-Hans" => "画布拖动", "zh-Hant" => "畫布拖曳", "en" => "Canvas Drag", "ja" => "キャンバスドラッグ", "ko" => "캔버스 드래그" }) {
                                    Picker(id: pref_brush_drag, label: tr! { "zh-Hans" => "调节笔刷大小", "zh-Hant" => "調整筆刷大小", "en" => "Resize Brush", "ja" => "ブラシサイズ変更", "ko" => "브러시 크기 조절" }, selected: app.preferences.brush_drag) => app.set_brush_drag(app.preferences.brush_drag)
                                }
                                Section(title: tr! { "zh-Hans" => "命令快捷键", "zh-Hant" => "命令快捷鍵", "en" => "Command Shortcuts", "ja" => "コマンドのショートカット", "ko" => "명령 단축키" }) {
                                    TextInput(id: pref_key_search, label: tr! { "zh-Hans" => "搜索命令或按键", "zh-Hant" => "搜尋命令或按鍵", "en" => "Find Command or Key", "ja" => "コマンド・キーを検索", "ko" => "명령 또는 키 검색" }, current: app.preferences.shortcut_query) => app.set_shortcut_query(app.preferences.shortcut_query)
                                    if app.preferences.shortcut_conflict != "" {
                                        Text(content: tr! { "zh-Hans" => "快捷键已占用　{v}", "zh-Hant" => "快捷鍵已佔用　{v}", "en" => "Shortcut in use　{v}", "ja" => "使用中のキー　{v}", "ko" => "이미 사용 중　{v}"; v: app.preferences.shortcut_conflict })
                                    }
                                    if app.preferences.can_reassign_shortcut {
                                        Button(id: pref_key_reassign, label: tr! { "zh-Hans" => "改分配给当前命令", "zh-Hant" => "改指派給目前命令", "en" => "Reassign to This Command", "ja" => "このコマンドに再割り当て", "ko" => "이 명령에 다시 할당" }, variant: sharp_btn) => app.reassign_shortcut()
                                    }
                                    ForEach(items: app.preferences.shortcut_entries, key: id) |entry| {
                                        Row(gap: 8, align: center) {
                                            ShortcutInput(id: pref_key_entry, label: entry.label, current: entry.keys,
                                            prompt: tr! { "zh-Hans" => "按下组合键…", "zh-Hant" => "按下組合鍵…", "en" => "Press shortcut…", "ja" => "キーを入力…", "ko" => "단축키 입력…" },
                                            empty: tr! { "zh-Hans" => "未分配", "zh-Hant" => "未指派", "en" => "Unassigned", "ja" => "未割り当て", "ko" => "미할당" },
                                            ) => app.set_shortcut(entry.id, entry.keys)
                                            if entry.modified {
                                                Button(id: pref_restore_key, label: tr! { "zh-Hans" => "还原", "zh-Hant" => "還原", "en" => "Restore", "ja" => "戻す", "ko" => "복원" }, variant: sharp_btn) => app.set_shortcut(entry.id, entry.default_keys)
                                            }
                                        }
                                    }
                                    Button(id: pref_keys_import, label: tr! { "zh-Hans" => "导入键位方案…", "zh-Hant" => "匯入按鍵配置…", "en" => "Import Keymap…", "ja" => "キー設定を読み込む…", "ko" => "키 설정 가져오기…" }, pick: draft.import_shortcut_profile, files: ".json", variant: sharp_btn) => draft.shortcut_import_trigger.add(1)
                                    Button(id: pref_keys_export, label: tr! { "zh-Hans" => "导出键位方案…", "zh-Hant" => "匯出按鍵配置…", "en" => "Export Keymap…", "ja" => "キー設定を書き出す…", "ko" => "키 설정 내보내기…" }, save: draft.shortcut_profile_path, suggested_name: tr! { "zh-Hans" => "MisaRin2-keymap.json", "zh-Hant" => "MisaRin2-keymap.json", "en" => "MisaRin2-keymap.json", "ja" => "MisaRin2-keymap.json", "ko" => "MisaRin2-keymap.json" }, variant: sharp_btn) => app.export_shortcuts(draft.shortcut_profile_path)
                                    Button(id: pref_keys_reset, label: tr! { "zh-Hans" => "恢复默认快捷键", "zh-Hant" => "恢復預設快捷鍵", "en" => "Restore Default Shortcuts", "ja" => "キー設定を初期化", "ko" => "기본 단축키 복원" }, variant: sharp_btn) => app.reset_shortcuts()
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

/// 7. Unified Brush Studio modal: left brush library with live stroke previews + right studio editor.
#[component]
pub fn brush_studio_modal(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Modal(width: 860, height: 620, cover: compact) {
            Stack(variant: modal_surface) {
                Column(gap: 10, padding: 16) {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "笔刷工作室",
                                "zh-Hant" => "筆刷工作室",
                                "en" => "Brush Studio",
                                "ja" => "ブラシスタジオ",
                                "ko" => "브러시 스튜디오"
                            },
                            style: headline,
                        )
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "新建自定义笔刷",
                                "zh-Hant" => "建立自訂筆刷",
                                "en" => "New Custom Brush",
                                "ja" => "新規カスタムブラシ",
                                "ko" => "새 사용자 브러시"
                            },
                        ) {
                            Button(
                                id: bs_new,
                                label: tr! { "zh-Hans" => "新建", "zh-Hant" => "新建", "en" => "New", "ja" => "新規", "ko" => "새로 만들기" },
                                variant: sharp_btn,
                            ) => app.create_new_brush()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导入 .mrb / .abr / .kpp / .bundle / .myb 笔刷",
                                "zh-Hant" => "匯入 .mrb / .abr / .kpp / .bundle / .myb 筆刷",
                                "en" => "Import .mrb / .abr / .kpp / .bundle / .myb Brush",
                                "ja" => ".mrb / .abr / .kpp / .bundle / .myb ブラシを読み込み",
                                "ko" => ".mrb / .abr / .kpp / .bundle / .myb 브러시 가져오기"
                            },
                        ) {
                            Button(
                                id: bs_import,
                                label: tr! { "zh-Hans" => "导入笔刷…", "zh-Hant" => "匯入筆刷…", "en" => "Import Brush…", "ja" => "ブラシ読込…", "ko" => "브러시 가져오기…" },
                                pick: draft.brush_import_file,
                                files: ".mrb .abr .kpp .bundle .myb",
                                variant: sharp_btn,
                            ) => draft.brush_import_pick_trigger.add(1)
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导出当前笔刷为 .mrb",
                                "zh-Hant" => "匯出目前筆刷為 .mrb",
                                "en" => "Export Brush as .mrb",
                                "ja" => "選択ブラシを .mrb 書出",
                                "ko" => "브러시를 .mrb로 내보내기"
                            },
                        ) {
                            Button(
                                id: bs_export,
                                label: tr! { "zh-Hans" => "导出 .mrb…", "zh-Hant" => "匯出 .mrb…", "en" => "Export .mrb…", "ja" => ".mrb 書出…", "ko" => ".mrb 내보내기…" },
                                save: draft.export_brush_path,
                                suggested_name: tr! { "zh-Hans" => "brush.mrb", "zh-Hant" => "brush.mrb", "en" => "brush.mrb", "ja" => "brush.mrb", "ko" => "brush.mrb" },
                                variant: sharp_btn,
                            ) => app.export_brush_file(app.brush_editor_draft.id, draft.export_brush_path)
                        }
                    }
                    Divider

                    Row(gap: 12, align: top) {
                        // Left pane: preset list with live stroke previews
                        Column(width: 268, gap: 6) {
                            Flow(gap: 4) {
                                if draft.brush_list_filter == "all" || draft.brush_list_filter == "" {
                                    Button(
                                        id: bs_flt_all_on,
                                        label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                        height: 22,
                                        variant: sharp_primary,
                                    ) => draft.brush_list_filter.set("all")
                                } else {
                                    Button(
                                        id: bs_flt_all_off,
                                        label: tr! { "zh-Hans" => "全部", "zh-Hant" => "全部", "en" => "All", "ja" => "すべて", "ko" => "전체" },
                                        height: 22,
                                        variant: sharp_micro,
                                    ) => draft.brush_list_filter.set("all")
                                }
                                if draft.brush_list_filter == "builtin" {
                                    Button(
                                        id: bs_flt_builtin_on,
                                        label: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                        height: 22,
                                        variant: sharp_primary,
                                    ) => draft.brush_list_filter.set("builtin")
                                } else {
                                    Button(
                                        id: bs_flt_builtin_off,
                                        label: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                        height: 22,
                                        variant: sharp_micro,
                                    ) => draft.brush_list_filter.set("builtin")
                                }
                                if draft.brush_list_filter == "pack" {
                                    Button(
                                        id: bs_flt_pack_on,
                                        label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                                        height: 22,
                                        variant: sharp_primary,
                                    ) => draft.brush_list_filter.set("pack")
                                } else {
                                    Button(
                                        id: bs_flt_pack_off,
                                        label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Packs", "ja" => "パック", "ko" => "팩" },
                                        height: 22,
                                        variant: sharp_micro,
                                    ) => draft.brush_list_filter.set("pack")
                                }
                                if draft.brush_list_filter == "eraser" {
                                    Button(
                                        id: bs_flt_eraser_on,
                                        label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                        height: 22,
                                        variant: sharp_primary,
                                    ) => draft.brush_list_filter.set("eraser")
                                } else {
                                    Button(
                                        id: bs_flt_eraser_off,
                                        label: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                        height: 22,
                                        variant: sharp_micro,
                                    ) => draft.brush_list_filter.set("eraser")
                                }
                                if draft.brush_list_filter == "smudge" {
                                    Button(
                                        id: bs_flt_smudge_on,
                                        label: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                        height: 22,
                                        variant: sharp_primary,
                                    ) => draft.brush_list_filter.set("smudge")
                                } else {
                                    Button(
                                        id: bs_flt_smudge_off,
                                        label: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                        height: 22,
                                        variant: sharp_micro,
                                    ) => draft.brush_list_filter.set("smudge")
                                }
                            }
                            ScrollView {
                                Column(gap: 4) {
                                    ForEach(items: app.brushes, key: id) |brush| {
                                        if draft.brush_list_filter == "all"
                                            || draft.brush_list_filter == ""
                                            || (draft.brush_list_filter == "builtin" && brush.is_builtin)
                                            || (draft.brush_list_filter == "pack" && (!brush.is_builtin || brush.pack_name != "" || brush.pack_id != ""))
                                            || (draft.brush_list_filter == "eraser" && brush.is_eraser)
                                            || (draft.brush_list_filter == "smudge" && !brush.is_eraser && brush.smudge_enabled)
                                        {
                                            if brush.id == app.brush_editor_draft.id {
                                                Stack(variant: layer_row_active) {
                                                    Row(gap: 2, padding_x: 2, padding_y: 0, align: center) {
                                                        Button(
                                                            id: bs_card_active,
                                                            label: brush.name,
                                                            width: fill,
                                                            variant: layer_row_body,
                                                        ) {
                                                            Column(gap: 3, padding_x: 6, padding_y: 6) {
                                                                Row(gap: 4, align: center) {
                                                                    Text(content: brush.name, style: caption, bold: true, lines: 1)
                                                                    if brush.is_eraser {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                            tone: warning,
                                                                        )
                                                                    } else if brush.smudge_enabled {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                            tone: accent,
                                                                        )
                                                                    }
                                                                    if brush.is_builtin {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                                                            tone: neutral,
                                                                        )
                                                                    }
                                                                    if brush.is_modified {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "已改", "zh-Hant" => "已改", "en" => "Mod", "ja" => "変更", "ko" => "수정" },
                                                                            tone: accent,
                                                                        )
                                                                    }
                                                                    Spacer
                                                                }
                                                                if brush.pack_name != "" {
                                                                    Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                                }
                                                                Image(
                                                                    source: brush.preview_url,
                                                                    width: 204,
                                                                    height: 24,
                                                                    fit: contain,
                                                                    rendering: template,
                                                                    label: brush.name,
                                                                )
                                                            }
                                                        } => app.select_brush_for_editing(brush.id)
                                                        Column(gap: 2, align: center) {
                                                            Tooltip(
                                                                content: tr! { "zh-Hans" => "复制笔刷", "zh-Hant" => "複製筆刷", "en" => "Duplicate Brush", "ja" => "複製", "ko" => "복제" },
                                                            ) {
                                                                IconButton(
                                                                    id: bs_dup_active,
                                                                    icon: "assets/icons/layer_duplicate.svg",
                                                                    font_size: 11,
                                                                    height: 22,
                                                                    prominence: plain,
                                                                    label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" },
                                                                ) => app.duplicate_brush(brush.id)
                                                            }
                                                            if !brush.is_builtin {
                                                                Tooltip(
                                                                    content: tr! { "zh-Hans" => "删除自定义笔刷", "zh-Hant" => "刪除自訂筆刷", "en" => "Delete Custom Brush", "ja" => "削除", "ko" => "삭제" },
                                                                ) {
                                                                    IconButton(
                                                                        id: bs_del_active,
                                                                        icon: "assets/icons/trash.svg",
                                                                        font_size: 11,
                                                                        height: 22,
                                                                        prominence: plain,
                                                                        label: tr! { "zh-Hans" => "删除", "zh-Hant" => "刪除", "en" => "Delete", "ja" => "削除", "ko" => "삭제" },
                                                                    ) => app.delete_brush(brush.id)
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            } else {
                                                Stack(variant: layer_row) {
                                                    Row(gap: 2, padding_x: 2, padding_y: 0, align: center) {
                                                        Button(
                                                            id: bs_card_idle,
                                                            label: brush.name,
                                                            width: fill,
                                                            variant: layer_row_body,
                                                        ) {
                                                            Column(gap: 3, padding_x: 6, padding_y: 6) {
                                                                Row(gap: 4, align: center) {
                                                                    Text(content: brush.name, style: caption, emphasis: secondary, lines: 1)
                                                                    if brush.is_eraser {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                                                            tone: warning,
                                                                        )
                                                                    } else if brush.smudge_enabled {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                                                            tone: accent,
                                                                        )
                                                                    }
                                                                    if brush.is_builtin {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                                                            tone: neutral,
                                                                        )
                                                                    }
                                                                    if brush.is_modified {
                                                                        Badge(
                                                                            content: tr! { "zh-Hans" => "已改", "zh-Hant" => "已改", "en" => "Mod", "ja" => "変更", "ko" => "수정" },
                                                                            tone: accent,
                                                                        )
                                                                    }
                                                                    Spacer
                                                                }
                                                                if brush.pack_name != "" {
                                                                    Text(content: brush.pack_name, style: caption2, emphasis: secondary, lines: 1)
                                                                }
                                                                Image(
                                                                    source: brush.preview_url,
                                                                    width: 204,
                                                                    height: 24,
                                                                    fit: contain,
                                                                    rendering: template,
                                                                    label: brush.name,
                                                                )
                                                            }
                                                        } => app.select_brush_for_editing(brush.id)
                                                        Column(gap: 2, align: center) {
                                                            Tooltip(
                                                                content: tr! { "zh-Hans" => "复制笔刷", "zh-Hant" => "複製筆刷", "en" => "Duplicate Brush", "ja" => "複製", "ko" => "복제" },
                                                            ) {
                                                                IconButton(
                                                                    id: bs_dup_idle,
                                                                    icon: "assets/icons/layer_duplicate.svg",
                                                                    font_size: 11,
                                                                    height: 22,
                                                                    prominence: plain,
                                                                    label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Duplicate", "ja" => "複製", "ko" => "복제" },
                                                                ) => app.duplicate_brush(brush.id)
                                                            }
                                                            if !brush.is_builtin {
                                                                Tooltip(
                                                                    content: tr! { "zh-Hans" => "删除自定义笔刷", "zh-Hant" => "刪除自訂筆刷", "en" => "Delete Custom Brush", "ja" => "削除", "ko" => "삭제" },
                                                                ) {
                                                                    IconButton(
                                                                        id: bs_del_idle,
                                                                        icon: "assets/icons/trash.svg",
                                                                        font_size: 11,
                                                                        height: 22,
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
                                    }
                                }
                            }
                        }

                        // Right pane: live stroke preview stage + full 23-attr editor
                        Column(gap: 8) {
                            Stack(height: 108, variant: brush_preview_stage) {
                                if app.brush_editor_draft.snap_to_pixel {
                                    pixel_image_view(
                                        source: app.brush_editor_draft.preview_url,
                                        checker: false,
                                        checker_cell: 4,
                                    )
                                } else {
                                    Image(
                                        source: app.brush_editor_draft.preview_url,
                                        height: 104,
                                        fit: contain,
                                        rendering: template,
                                        label: app.brush_editor_draft.name,
                                    )
                                }
                            }

                            Row(gap: 6, align: center) {
                                Text(content: app.brush_editor_draft.name, style: headline, lines: 1)
                                if app.brush_editor_draft.is_eraser {
                                    Badge(
                                        content: tr! { "zh-Hans" => "橡皮", "zh-Hant" => "橡皮", "en" => "Eraser", "ja" => "消しゴム", "ko" => "지우개" },
                                        tone: warning,
                                    )
                                } else if app.brush_editor_draft.smudge_enabled {
                                    Badge(
                                        content: tr! { "zh-Hans" => "混色", "zh-Hant" => "混色", "en" => "Smudge", "ja" => "ぼかし", "ko" => "스머지" },
                                        tone: accent,
                                    )
                                }
                                if app.brush_editor_draft.is_modified {
                                    Badge(
                                        content: tr! { "zh-Hans" => "已修改", "zh-Hant" => "已修改", "en" => "Modified", "ja" => "変更済み", "ko" => "수정됨" },
                                        tone: accent,
                                    )
                                }
                                Spacer
                                if app.brush_editor_draft.pack_name != "" {
                                    Badge(
                                        content: app.brush_editor_draft.pack_name,
                                        tone: neutral,
                                    )
                                }
                                if app.brush_editor_draft.is_builtin {
                                    Badge(
                                        content: tr! { "zh-Hans" => "内置", "zh-Hant" => "內建", "en" => "Built-in", "ja" => "内蔵", "ko" => "기본" },
                                        tone: neutral,
                                    )
                                }
                            }

                            ScrollView {
                                Form {
                                    Section(title: tr! { "zh-Hans" => "基本信息", "zh-Hant" => "基本資訊", "en" => "Identity", "ja" => "基本情報", "ko" => "기본 정보" }) {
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

                                    Section(title: tr! { "zh-Hans" => "笔尖与图案", "zh-Hant" => "筆尖與圖案", "en" => "Tip & Pattern", "ja" => "先端とパターン", "ko" => "팁 및 패턴" }) {
                                        Row(gap: 6, align: center) {
                                            if app.brush_editor_draft.shape_id == "circle" {
                                                Button(id: be_geo_circle_on, label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("circle")
                                            } else {
                                                Button(id: be_geo_circle_off, label: tr! { "zh-Hans" => "圆形", "zh-Hant" => "圓形", "en" => "Circle", "ja" => "円形", "ko" => "원형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("circle")
                                            }
                                            if app.brush_editor_draft.shape_id == "triangle" {
                                                Button(id: be_geo_tri_on, label: tr! { "zh-Hans" => "三角形", "zh-Hant" => "三角形", "en" => "Triangle", "ja" => "三角形", "ko" => "삼각형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("triangle")
                                            } else {
                                                Button(id: be_geo_tri_off, label: tr! { "zh-Hans" => "三角形", "zh-Hant" => "三角形", "en" => "Triangle", "ja" => "三角形", "ko" => "삼각형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("triangle")
                                            }
                                            if app.brush_editor_draft.shape_id == "square" {
                                                Button(id: be_geo_sq_on, label: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "四角形", "ko" => "사각형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("square")
                                            } else {
                                                Button(id: be_geo_sq_off, label: tr! { "zh-Hans" => "方形", "zh-Hant" => "方形", "en" => "Square", "ja" => "四角形", "ko" => "사각형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("square")
                                            }
                                            if app.brush_editor_draft.shape_id == "star" {
                                                Button(id: be_geo_star_on, label: tr! { "zh-Hans" => "星形", "zh-Hant" => "星形", "en" => "Star", "ja" => "星形", "ko" => "별형" }, height: 24, variant: sharp_toggle_on) => app.select_brush_draft_shape("star")
                                            } else {
                                                Button(id: be_geo_star_off, label: tr! { "zh-Hans" => "星形", "zh-Hant" => "星形", "en" => "Star", "ja" => "星形", "ko" => "별형" }, height: 24, variant: sharp_toggle_off) => app.select_brush_draft_shape("star")
                                            }
                                            Spacer
                                            Button(
                                                id: be_import_shape,
                                                label: tr! { "zh-Hans" => "导入笔尖…", "zh-Hant" => "匯入筆尖…", "en" => "Import Tip…", "ja" => "先端読込…", "ko" => "팁 가져오기…" },
                                                pick: draft.brush_shape_file,
                                                files: "picture .svg",
                                                height: 24,
                                                variant: sharp_btn,
                                            ) => draft.brush_shape_pick_trigger.add(1)
                                        }
                                        Picker(
                                            id: be_shape_id,
                                            label: tr! { "zh-Hans" => "笔尖素材", "zh-Hant" => "筆尖素材", "en" => "Tip Asset", "ja" => "先端アセット", "ko" => "팁 에셋" },
                                            selected: app.brush_editor_draft.shape_id,
                                            items: app.brush_shapes,
                                            key: id,
                                            item_label: name,
                                            style: menu,
                                        ) => app.select_brush_draft_shape(app.brush_editor_draft.shape_id)
                                        Flow(gap: 4) {
                                            ForEach(items: app.brush_shapes, key: id) |sh| {
                                                if app.brush_editor_draft.shape_id == sh.id {
                                                    Stack(variant: layer_row_active, width: 32, height: 32) {
                                                        Tooltip(
                                                            content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                                        ) {
                                                            Button(
                                                                id: be_tip_thumb_on,
                                                                label: sh.name,
                                                                variant: swatch_btn,
                                                            ) {
                                                                Image(
                                                                    source: sh.tip_preview_url,
                                                                    width: 28,
                                                                    height: 28,
                                                                    fit: contain,
                                                                    rendering: template,
                                                                    label: sh.name,
                                                                )
                                                            } => app.select_brush_draft_shape(sh.id)
                                                        }
                                                    }
                                                } else {
                                                    Stack(variant: layer_row, width: 32, height: 32) {
                                                        Tooltip(
                                                            content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                                        ) {
                                                            Button(
                                                                id: be_tip_thumb_off,
                                                                label: sh.name,
                                                                variant: swatch_btn,
                                                            ) {
                                                                Image(
                                                                    source: sh.tip_preview_url,
                                                                    width: 28,
                                                                    height: 28,
                                                                    fit: contain,
                                                                    rendering: template,
                                                                    label: sh.name,
                                                                )
                                                            } => app.select_brush_draft_shape(sh.id)
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "笔触与手感", "zh-Hant" => "筆觸與手感", "en" => "Stroke & Feel", "ja" => "ストローク", "ko" => "획 및 감도" }) {
                                        Tooltip(
                                            content: tr! { "zh-Hans" => "笔尖间距", "zh-Hant" => "筆尖間距", "en" => "Stamp Spacing", "ja" => "ブラシ間隔", "ko" => "스탬프 간격" },
                                            detail: tr! {
                                                "zh-Hans" => "调节笔尖印章沿路径的步进比例（0.02–2.5）。",
                                                "zh-Hant" => "調節筆尖印章沿路徑的步進比例（0.02–2.5）。",
                                                "en" => "Step ratio between tip stamps along the stroke (0.02–2.5).",
                                                "ja" => "ストローク上のスタンプ間隔比率（0.02〜2.5）を調整します。",
                                                "ko" => "획을 따라 찍히는 팁 스탬프 간격 비율(0.02~2.5)입니다."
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
                                            content: tr! { "zh-Hans" => "笔尖硬度", "zh-Hant" => "筆尖硬度", "en" => "Tip Hardness", "ja" => "先端の硬さ", "ko" => "팁 경도" },
                                            detail: tr! {
                                                "zh-Hans" => "控制笔触边缘锐利度（0–1）。",
                                                "zh-Hant" => "控制筆觸邊緣銳利度（0–1）。",
                                                "en" => "Control edge falloff sharpness (0–1).",
                                                "ja" => "筆跡エッジの鮮明さ（0〜1）を調整します。",
                                                "ko" => "브러시 가장자리 선명도(0~1)를 조절합니다."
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
                                            content: tr! { "zh-Hans" => "颜料流量", "zh-Hant" => "顏料流量", "en" => "Ink Flow", "ja" => "インク流量", "ko" => "잉크 흐름" },
                                            detail: tr! {
                                                "zh-Hans" => "控制单次印章叠加的颜料浓度（0.01–1）。",
                                                "zh-Hant" => "控制單次印章疊加的顏料濃度（0.01–1）。",
                                                "en" => "Amount of pigment deposited per stamp (0.01–1).",
                                                "ja" => "1 スタンプごとの着色量（0.01〜1）を調整します。",
                                                "ko" => "스탬프당 채색 농도(0.01~1)를 조절합니다."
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
                                            content: tr! { "zh-Hans" => "笔触散布", "zh-Hant" => "筆觸散布", "en" => "Stroke Scatter", "ja" => "散布", "ko" => "브러시 분산" },
                                            detail: tr! {
                                                "zh-Hans" => "控制印章沿笔迹法线方向的随机偏移幅度。",
                                                "zh-Hant" => "控制印章沿筆跡法線方向的隨機偏移幅度。",
                                                "en" => "Randomly offset stamps perpendicular to the stroke path.",
                                                "ja" => "ストロークの垂直方向へスタンプをランダム拡散させます。",
                                                "ko" => "획의 수직 방향으로 스탬프를 무작위 분산시킵니다."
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
                                            content: tr! { "zh-Hans" => "抗锯齿等级", "zh-Hant" => "抗鋸齒等級", "en" => "Antialias Level", "ja" => "アンチエイリアス強度", "ko" => "안티앨리어싱 강도" },
                                            detail: tr! {
                                                "zh-Hans" => "0 级保留像素硬边，1–9 级逐步平滑边缘。",
                                                "zh-Hant" => "0 級保留像素硬邊，1–9 級逐步平滑邊緣。",
                                                "en" => "0 keeps crisp pixels; 1–9 progressively smooth edges.",
                                                "ja" => "0 でドット絵風の硬い線、1〜9 で滑らかになります。",
                                                "ko" => "0은 픽셀 경계 유지, 1~9는 가장자리를 부드럽게 보정합니다."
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

                                    Section(title: tr! { "zh-Hans" => "笔尖光学与混合", "zh-Hant" => "筆尖光學與混合", "en" => "Tip Optics & Blending", "ja" => "ペン先とブレンド", "ko" => "브러시 팁 및 블렌딩" }) {
                                        Picker(
                                            id: be_blend_mode,
                                            label: tr! { "zh-Hans" => "笔刷混合模式", "zh-Hant" => "筆刷混合模式", "en" => "Brush Blend Mode", "ja" => "ブラシ合成モード", "ko" => "브러시 블렌드 모드" },
                                            selected: app.brush_editor_draft.blend_mode,
                                            style: menu,
                                        ) => app.set_brush_draft_blend_mode(app.brush_editor_draft.blend_mode)
                                        Switch(
                                            id: be_is_eraser,
                                            label: tr! { "zh-Hans" => "作为橡皮擦预设", "zh-Hant" => "作為橡皮擦預設", "en" => "Eraser Preset", "ja" => "消しゴムプリセット", "ko" => "지우개 프리셋" },
                                            checked: app.brush_editor_draft.is_eraser,
                                        ) => app.set_brush_draft_eraser(app.brush_editor_draft.is_eraser)
                                        Switch(
                                            id: be_auto_sp,
                                            label: tr! { "zh-Hans" => "自动间距 (Auto Spacing)", "zh-Hant" => "自動間距 (Auto Spacing)", "en" => "Auto Spacing", "ja" => "自動間隔", "ko" => "자동 간격" },
                                            checked: app.brush_editor_draft.use_auto_spacing,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        if app.brush_editor_draft.use_auto_spacing {
                                            Slider(
                                                id: be_auto_sp_c,
                                                label: tr! { "zh-Hans" => "自动间距系数", "zh-Hant" => "自動間距係數", "en" => "Auto Spacing Coeff", "ja" => "自動間隔係数", "ko" => "자동 간격 계수" },
                                                current: app.brush_editor_draft.auto_spacing_coeff,
                                                continuous: true,
                                                min: 0.1,
                                                max: 3.0,
                                                step: 0.05,
                                            ) => app.set_brush_draft_tip_optics(
                                                app.brush_editor_draft.ratio,
                                                app.brush_editor_draft.hfade,
                                                app.brush_editor_draft.vfade,
                                                app.brush_editor_draft.spikes,
                                                app.brush_editor_draft.density,
                                                app.brush_editor_draft.randomness,
                                                app.brush_editor_draft.use_auto_spacing,
                                                app.brush_editor_draft.auto_spacing_coeff,
                                                app.brush_editor_draft.isotropic_spacing,
                                                app.brush_editor_draft.paint_mode,
                                                app.brush_editor_draft.creamy_alpha_darken,
                                                app.brush_editor_draft.opacity,
                                            )
                                        }
                                        Row(gap: 6, align: center) {
                                            Button(
                                                id: be_mode_wash,
                                                label: tr! { "zh-Hans" => "冲洗 (Wash)", "zh-Hant" => "沖洗 (Wash)", "en" => "Wash", "ja" => "ウォッシュ", "ko" => "워시" },
                                                prominence: standard,
                                            ) => app.set_brush_draft_tip_optics(
                                                app.brush_editor_draft.ratio,
                                                app.brush_editor_draft.hfade,
                                                app.brush_editor_draft.vfade,
                                                app.brush_editor_draft.spikes,
                                                app.brush_editor_draft.density,
                                                app.brush_editor_draft.randomness,
                                                app.brush_editor_draft.use_auto_spacing,
                                                app.brush_editor_draft.auto_spacing_coeff,
                                                app.brush_editor_draft.isotropic_spacing,
                                                0,
                                                app.brush_editor_draft.creamy_alpha_darken,
                                                app.brush_editor_draft.opacity,
                                            )
                                            Button(
                                                id: be_mode_build,
                                                label: tr! { "zh-Hans" => "叠加 (Build Up)", "zh-Hant" => "疊加 (Build Up)", "en" => "Build Up", "ja" => "ビルドアップ", "ko" => "빌드업" },
                                                prominence: standard,
                                            ) => app.set_brush_draft_tip_optics(
                                                app.brush_editor_draft.ratio,
                                                app.brush_editor_draft.hfade,
                                                app.brush_editor_draft.vfade,
                                                app.brush_editor_draft.spikes,
                                                app.brush_editor_draft.density,
                                                app.brush_editor_draft.randomness,
                                                app.brush_editor_draft.use_auto_spacing,
                                                app.brush_editor_draft.auto_spacing_coeff,
                                                app.brush_editor_draft.isotropic_spacing,
                                                1,
                                                app.brush_editor_draft.creamy_alpha_darken,
                                                app.brush_editor_draft.opacity,
                                            )
                                        }
                                        Slider(
                                            id: be_k_opacity,
                                            label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                            current: app.brush_editor_draft.opacity,
                                            continuous: true,
                                            min: 0.01,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_ratio,
                                            label: tr! { "zh-Hans" => "宽高比 (Ratio)", "zh-Hant" => "寬高比 (Ratio)", "en" => "Aspect Ratio", "ja" => "比率", "ko" => "비율" },
                                            current: app.brush_editor_draft.ratio,
                                            continuous: true,
                                            min: 0.05,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_hfade,
                                            label: tr! { "zh-Hans" => "水平硬度", "zh-Hant" => "水平硬度", "en" => "Horizontal Fade", "ja" => "水平フェード", "ko" => "가로 페이드" },
                                            current: app.brush_editor_draft.hfade,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_vfade,
                                            label: tr! { "zh-Hans" => "垂直硬度", "zh-Hant" => "垂直硬度", "en" => "Vertical Fade", "ja" => "垂直フェード", "ko" => "세로 페이드" },
                                            current: app.brush_editor_draft.vfade,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_spikes,
                                            label: tr! { "zh-Hans" => "尖峰数", "zh-Hant" => "尖峰數", "en" => "Spikes", "ja" => "スパイク", "ko" => "스파이크" },
                                            current: app.brush_editor_draft.spikes,
                                            continuous: true,
                                            min: 2,
                                            max: 20,
                                            step: 1,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_density,
                                            label: tr! { "zh-Hans" => "密度", "zh-Hant" => "密度", "en" => "Density", "ja" => "密度", "ko" => "밀도" },
                                            current: app.brush_editor_draft.density,
                                            continuous: true,
                                            min: 0.05,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                        Slider(
                                            id: be_k_rand,
                                            label: tr! { "zh-Hans" => "随机度", "zh-Hant" => "隨機度", "en" => "Randomness", "ja" => "ランダム性", "ko" => "무작위성" },
                                            current: app.brush_editor_draft.randomness,
                                            continuous: true,
                                            min: 0.0,
                                            max: 1.0,
                                            step: 0.01,
                                        ) => app.set_brush_draft_tip_optics(
                                            app.brush_editor_draft.ratio,
                                            app.brush_editor_draft.hfade,
                                            app.brush_editor_draft.vfade,
                                            app.brush_editor_draft.spikes,
                                            app.brush_editor_draft.density,
                                            app.brush_editor_draft.randomness,
                                            app.brush_editor_draft.use_auto_spacing,
                                            app.brush_editor_draft.auto_spacing_coeff,
                                            app.brush_editor_draft.isotropic_spacing,
                                            app.brush_editor_draft.paint_mode,
                                            app.brush_editor_draft.creamy_alpha_darken,
                                            app.brush_editor_draft.opacity,
                                        )
                                    }

                                    Section(title: tr! { "zh-Hans" => "混色与涂抹 (Color Smudge)", "zh-Hant" => "混色與塗抹 (Color Smudge)", "en" => "Color Smudge", "ja" => "混色・スマッジ (Color Smudge)", "ko" => "혼색 및 문지르기 (Color Smudge)" }) {
                                        Switch(
                                            id: be_smudge_on,
                                            label: tr! { "zh-Hans" => "启用混色涂抹", "zh-Hant" => "啟用混色塗抹", "en" => "Enable Color Smudge", "ja" => "混色スマッジ有効", "ko" => "혼색 문지르기 사용" },
                                            checked: app.brush_editor_draft.smudge_enabled,
                                        ) => app.set_brush_draft_smudge(
                                            app.brush_editor_draft.smudge_enabled,
                                            app.brush_editor_draft.smudge_rate,
                                            app.brush_editor_draft.color_rate,
                                            app.brush_editor_draft.smudge_dulling,
                                            app.brush_editor_draft.smudge_overlay,
                                        )
                                        if app.brush_editor_draft.smudge_enabled {
                                            Slider(
                                                id: be_smudge_rate,
                                                label: tr! { "zh-Hans" => "涂抹强度", "zh-Hant" => "塗抹強度", "en" => "Smudge Rate", "ja" => "混色強度", "ko" => "문지르기 강도" },
                                                current: app.brush_editor_draft.smudge_rate,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                            Slider(
                                                id: be_smudge_color_rate,
                                                label: tr! { "zh-Hans" => "颜料占比", "zh-Hant" => "顏料佔比", "en" => "Color Rate", "ja" => "着色率", "ko" => "안료 비율" },
                                                current: app.brush_editor_draft.color_rate,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                            Switch(
                                                id: be_smudge_dulling,
                                                label: tr! { "zh-Hans" => "失色保形模式", "zh-Hant" => "失色保形模式", "en" => "Dulling Mode", "ja" => "ダリングモード", "ko" => "덜링 모드" },
                                                checked: app.brush_editor_draft.smudge_dulling,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                            Switch(
                                                id: be_smudge_overlay,
                                                label: tr! { "zh-Hans" => "跨图层采色", "zh-Hant" => "跨圖層採色", "en" => "Overlay Mode", "ja" => "レイヤー横断サンプリング", "ko" => "레이어 교차 샘플링" },
                                                checked: app.brush_editor_draft.smudge_overlay,
                                            ) => app.set_brush_draft_smudge(
                                                app.brush_editor_draft.smudge_enabled,
                                                app.brush_editor_draft.smudge_rate,
                                                app.brush_editor_draft.color_rate,
                                                app.brush_editor_draft.smudge_dulling,
                                                app.brush_editor_draft.smudge_overlay,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "动力学与传感器曲线", "zh-Hant" => "動力學與感測器曲線", "en" => "Dynamics & Sensor Curves", "ja" => "ダイナミクスとセンサーカーブ", "ko" => "다이나믹 및 센서 커브" }) {
                                        brush_dynamics_editor(app: app)
                                    }

                                    Section(title: tr! { "zh-Hans" => "双笔尖遮罩", "zh-Hant" => "雙筆尖遮罩", "en" => "Masked Brush", "ja" => "マスクブラシ", "ko" => "마스크 브러시" }) {
                                        Switch(
                                            id: be_mask_on,
                                            label: tr! { "zh-Hans" => "启用双笔尖遮罩", "zh-Hant" => "啟用雙筆尖遮罩", "en" => "Enable Masked Brush", "ja" => "マスクブラシ有効", "ko" => "마스크 브러시 사용" },
                                            checked: app.brush_editor_draft.masked_brush_enabled,
                                        ) => app.set_brush_draft_masked_brush(
                                            app.brush_editor_draft.masked_brush_enabled,
                                            app.brush_editor_draft.masked_brush_shape,
                                            app.brush_editor_draft.masked_brush_shape_id,
                                            app.brush_editor_draft.masked_brush_size_scale,
                                            app.brush_editor_draft.masked_brush_hardness,
                                            app.brush_editor_draft.masked_brush_ratio,
                                            app.brush_editor_draft.masked_brush_rotation,
                                            app.brush_editor_draft.masked_brush_rotation_jitter,
                                            app.brush_editor_draft.masked_brush_scatter,
                                            app.brush_editor_draft.masked_brush_blend_mode,
                                            app.brush_editor_draft.masked_brush_opacity,
                                        )
                                        if app.brush_editor_draft.masked_brush_enabled {
                                            Picker(
                                                id: be_mask_shape_id,
                                                label: tr! { "zh-Hans" => "次笔尖素材", "zh-Hant" => "次筆尖素材", "en" => "Mask Tip", "ja" => "マスク先端", "ko" => "마스크 팁" },
                                                selected: app.brush_editor_draft.masked_brush_shape_id,
                                                items: app.brush_shapes,
                                                key: id,
                                                item_label: name,
                                                style: menu,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                if app.brush_editor_draft.masked_brush_shape_id == "triangle" { 1 }
                                                else if app.brush_editor_draft.masked_brush_shape_id == "square" { 2 }
                                                else if app.brush_editor_draft.masked_brush_shape_id == "star" { 3 }
                                                else { 0 },
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Flow(gap: 4) {
                                                ForEach(items: app.brush_shapes, key: id) |sh| {
                                                    if app.brush_editor_draft.masked_brush_shape_id == sh.id {
                                                        Stack(variant: layer_row_active, width: 32, height: 32) {
                                                            Tooltip(
                                                                content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                                            ) {
                                                                Button(
                                                                    id: be_mask_tip_on,
                                                                    label: sh.name,
                                                                    variant: swatch_btn,
                                                                ) {
                                                                    Image(
                                                                        source: sh.tip_preview_url,
                                                                        width: 28,
                                                                        height: 28,
                                                                        fit: contain,
                                                                        rendering: template,
                                                                        label: sh.name,
                                                                    )
                                                                } => app.set_brush_draft_masked_brush(
                                                                    app.brush_editor_draft.masked_brush_enabled,
                                                                    if sh.id == "triangle" { 1 }
                                                                    else if sh.id == "square" { 2 }
                                                                    else if sh.id == "star" { 3 }
                                                                    else { 0 },
                                                                    sh.id,
                                                                    app.brush_editor_draft.masked_brush_size_scale,
                                                                    app.brush_editor_draft.masked_brush_hardness,
                                                                    app.brush_editor_draft.masked_brush_ratio,
                                                                    app.brush_editor_draft.masked_brush_rotation,
                                                                    app.brush_editor_draft.masked_brush_rotation_jitter,
                                                                    app.brush_editor_draft.masked_brush_scatter,
                                                                    app.brush_editor_draft.masked_brush_blend_mode,
                                                                    app.brush_editor_draft.masked_brush_opacity,
                                                                )
                                                            }
                                                        }
                                                    } else {
                                                        Stack(variant: layer_row, width: 32, height: 32) {
                                                            Tooltip(
                                                                content: tr! { "zh-Hans" => "{t}", "zh-Hant" => "{t}", "en" => "{t}", "ja" => "{t}", "ko" => "{t}"; t: sh.name },
                                                            ) {
                                                                Button(
                                                                    id: be_mask_tip_off,
                                                                    label: sh.name,
                                                                    variant: swatch_btn,
                                                                ) {
                                                                    Image(
                                                                        source: sh.tip_preview_url,
                                                                        width: 28,
                                                                        height: 28,
                                                                        fit: contain,
                                                                        rendering: template,
                                                                        label: sh.name,
                                                                    )
                                                                } => app.set_brush_draft_masked_brush(
                                                                    app.brush_editor_draft.masked_brush_enabled,
                                                                    if sh.id == "triangle" { 1 }
                                                                    else if sh.id == "square" { 2 }
                                                                    else if sh.id == "star" { 3 }
                                                                    else { 0 },
                                                                    sh.id,
                                                                    app.brush_editor_draft.masked_brush_size_scale,
                                                                    app.brush_editor_draft.masked_brush_hardness,
                                                                    app.brush_editor_draft.masked_brush_ratio,
                                                                    app.brush_editor_draft.masked_brush_rotation,
                                                                    app.brush_editor_draft.masked_brush_rotation_jitter,
                                                                    app.brush_editor_draft.masked_brush_scatter,
                                                                    app.brush_editor_draft.masked_brush_blend_mode,
                                                                    app.brush_editor_draft.masked_brush_opacity,
                                                                )
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            Row(gap: 4, align: center) {
                                                Text(
                                                    content: tr! { "zh-Hans" => "遮罩混合", "zh-Hant" => "遮罩混合", "en" => "Mask Blend", "ja" => "マスク合成", "ko" => "마스크 혼합" },
                                                    style: caption,
                                                    emphasis: secondary,
                                                )
                                                Spacer
                                                if app.brush_editor_draft.masked_brush_blend_mode == 0 {
                                                    Button(id: be_mb_mul_on, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 0, app.brush_editor_draft.masked_brush_opacity)
                                                } else {
                                                    Button(id: be_mb_mul_off, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 0, app.brush_editor_draft.masked_brush_opacity)
                                                }
                                                if app.brush_editor_draft.masked_brush_blend_mode == 1 {
                                                    Button(id: be_mb_sub_on, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 1, app.brush_editor_draft.masked_brush_opacity)
                                                } else {
                                                    Button(id: be_mb_sub_off, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 1, app.brush_editor_draft.masked_brush_opacity)
                                                }
                                                if app.brush_editor_draft.masked_brush_blend_mode == 2 {
                                                    Button(id: be_mb_drk_on, label: tr! { "zh-Hans" => "变暗", "zh-Hant" => "變暗", "en" => "Darken", "ja" => "比較(暗)", "ko" => "어둡게" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 2, app.brush_editor_draft.masked_brush_opacity)
                                                } else {
                                                    Button(id: be_mb_drk_off, label: tr! { "zh-Hans" => "变暗", "zh-Hant" => "變暗", "en" => "Darken", "ja" => "比較(暗)", "ko" => "어둡게" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 2, app.brush_editor_draft.masked_brush_opacity)
                                                }
                                                if app.brush_editor_draft.masked_brush_blend_mode == 3 {
                                                    Button(id: be_mb_ad_on, label: tr! { "zh-Hans" => "透明变暗", "zh-Hant" => "透明變暗", "en" => "AlphaDarken", "ja" => "透過暗化", "ko" => "알파 어둡게" }, height: 24, variant: sharp_primary) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 3, app.brush_editor_draft.masked_brush_opacity)
                                                } else {
                                                    Button(id: be_mb_ad_off, label: tr! { "zh-Hans" => "透明变暗", "zh-Hant" => "透明變暗", "en" => "AlphaDarken", "ja" => "透過暗化", "ko" => "알파 어둡게" }, height: 24, variant: sharp_btn) => app.set_brush_draft_masked_brush(app.brush_editor_draft.masked_brush_enabled, app.brush_editor_draft.masked_brush_shape, app.brush_editor_draft.masked_brush_shape_id, app.brush_editor_draft.masked_brush_size_scale, app.brush_editor_draft.masked_brush_hardness, app.brush_editor_draft.masked_brush_ratio, app.brush_editor_draft.masked_brush_rotation, app.brush_editor_draft.masked_brush_rotation_jitter, app.brush_editor_draft.masked_brush_scatter, 3, app.brush_editor_draft.masked_brush_opacity)
                                                }
                                            }
                                            Slider(
                                                id: be_mb_scale,
                                                label: tr! { "zh-Hans" => "缩放比例", "zh-Hant" => "縮放比例", "en" => "Size Scale", "ja" => "サイズ倍率", "ko" => "크기 비율" },
                                                current: app.brush_editor_draft.masked_brush_size_scale,
                                                continuous: true,
                                                min: 0.05,
                                                max: 4.0,
                                                step: 0.05,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Slider(
                                                id: be_mb_opacity,
                                                label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" },
                                                current: app.brush_editor_draft.masked_brush_opacity,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Slider(
                                                id: be_mb_hard,
                                                label: tr! { "zh-Hans" => "硬度", "zh-Hant" => "硬度", "en" => "Hardness", "ja" => "硬さ", "ko" => "경도" },
                                                current: app.brush_editor_draft.masked_brush_hardness,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Slider(
                                                id: be_mb_ratio,
                                                label: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" },
                                                current: app.brush_editor_draft.masked_brush_ratio,
                                                continuous: true,
                                                min: 0.01,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Slider(
                                                id: be_mb_rot,
                                                label: tr! { "zh-Hans" => "基础旋转", "zh-Hant" => "基礎旋轉", "en" => "Rotation", "ja" => "基本回転", "ko" => "기본 회전" },
                                                current: app.brush_editor_draft.masked_brush_rotation,
                                                continuous: true,
                                                min: -180.0,
                                                max: 180.0,
                                                step: 1.0,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Slider(
                                                id: be_mb_rot_jit,
                                                label: tr! { "zh-Hans" => "旋转抖动", "zh-Hant" => "旋轉抖動", "en" => "Rotation Jitter", "ja" => "回転ジッター", "ko" => "회전 지터" },
                                                current: app.brush_editor_draft.masked_brush_rotation_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                            Slider(
                                                id: be_mb_scatter,
                                                label: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" },
                                                current: app.brush_editor_draft.masked_brush_scatter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 2.0,
                                                step: 0.02,
                                            ) => app.set_brush_draft_masked_brush(
                                                app.brush_editor_draft.masked_brush_enabled,
                                                app.brush_editor_draft.masked_brush_shape,
                                                app.brush_editor_draft.masked_brush_shape_id,
                                                app.brush_editor_draft.masked_brush_size_scale,
                                                app.brush_editor_draft.masked_brush_hardness,
                                                app.brush_editor_draft.masked_brush_ratio,
                                                app.brush_editor_draft.masked_brush_rotation,
                                                app.brush_editor_draft.masked_brush_rotation_jitter,
                                                app.brush_editor_draft.masked_brush_scatter,
                                                app.brush_editor_draft.masked_brush_blend_mode,
                                                app.brush_editor_draft.masked_brush_opacity,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "纸张纹理", "zh-Hant" => "紙張紋理", "en" => "Pattern Texture", "ja" => "テクスチャ", "ko" => "패턴 텍스처" }) {
                                        Switch(
                                            id: be_pat_on,
                                            label: tr! { "zh-Hans" => "启用纸张纹理", "zh-Hant" => "啟用紙張紋理", "en" => "Enable Pattern", "ja" => "テクスチャ有効", "ko" => "패턴 사용" },
                                            checked: app.brush_editor_draft.pattern_enabled,
                                        ) => app.set_brush_draft_pattern(
                                            app.brush_editor_draft.pattern_enabled,
                                            app.brush_editor_draft.pattern_id,
                                            app.brush_editor_draft.pattern_scale,
                                            app.brush_editor_draft.pattern_strength,
                                            app.brush_editor_draft.pattern_mode,
                                            app.brush_editor_draft.pattern_invert,
                                        )
                                        if app.brush_editor_draft.pattern_enabled {
                                            Row(gap: 6, align: center) {
                                                Picker(
                                                    id: be_pat_pick,
                                                    label: tr! { "zh-Hans" => "纹理预设", "zh-Hant" => "紋理預設", "en" => "Pattern", "ja" => "パターン", "ko" => "패턴" },
                                                    selected: app.brush_editor_draft.pattern_id,
                                                    items: app.brush_patterns,
                                                    key: id,
                                                    item_label: name,
                                                    style: menu,
                                                ) => app.set_brush_draft_pattern(
                                                    app.brush_editor_draft.pattern_enabled,
                                                    app.brush_editor_draft.pattern_id,
                                                    app.brush_editor_draft.pattern_scale,
                                                    app.brush_editor_draft.pattern_strength,
                                                    app.brush_editor_draft.pattern_mode,
                                                    app.brush_editor_draft.pattern_invert,
                                                )
                                                Spacer
                                                Button(
                                                    id: be_pat_import,
                                                    label: tr! { "zh-Hans" => "导入纹理…", "zh-Hant" => "匯入紋理…", "en" => "Import Pattern…", "ja" => "画像読込…", "ko" => "텍스처 가져오기…" },
                                                    pick: draft.brush_pattern_file,
                                                    files: "picture",
                                                    height: 24,
                                                    variant: sharp_btn,
                                                ) => draft.brush_pattern_pick_trigger.add(1)
                                            }
                                            Flow(gap: 4) {
                                                ForEach(items: app.brush_patterns, key: id) |pat| {
                                                    if app.brush_editor_draft.pattern_id == pat.id {
                                                        Stack(variant: layer_row_active) {
                                                            Button(
                                                                id: be_pat_thumb_on,
                                                                label: pat.name,
                                                                variant: layer_row_body,
                                                            ) {
                                                                Row(gap: 4, padding_x: 4, padding_y: 2, align: center) {
                                                                    Image(
                                                                        source: pat.preview_url,
                                                                        width: 24,
                                                                        height: 24,
                                                                        fit: cover,
                                                                        label: pat.name,
                                                                    )
                                                                    Text(content: pat.name, style: caption2, bold: true, lines: 1)
                                                                }
                                                            } => app.set_brush_draft_pattern(
                                                                app.brush_editor_draft.pattern_enabled,
                                                                pat.id,
                                                                app.brush_editor_draft.pattern_scale,
                                                                app.brush_editor_draft.pattern_strength,
                                                                app.brush_editor_draft.pattern_mode,
                                                                app.brush_editor_draft.pattern_invert,
                                                            )
                                                        }
                                                    } else {
                                                        Stack(variant: layer_row) {
                                                            Button(
                                                                id: be_pat_thumb_off,
                                                                label: pat.name,
                                                                variant: layer_row_body,
                                                            ) {
                                                                Row(gap: 4, padding_x: 4, padding_y: 2, align: center) {
                                                                    Image(
                                                                        source: pat.preview_url,
                                                                        width: 24,
                                                                        height: 24,
                                                                        fit: cover,
                                                                        label: pat.name,
                                                                    )
                                                                    Text(content: pat.name, style: caption2, emphasis: secondary, lines: 1)
                                                                }
                                                            } => app.set_brush_draft_pattern(
                                                                app.brush_editor_draft.pattern_enabled,
                                                                pat.id,
                                                                app.brush_editor_draft.pattern_scale,
                                                                app.brush_editor_draft.pattern_strength,
                                                                app.brush_editor_draft.pattern_mode,
                                                                app.brush_editor_draft.pattern_invert,
                                                            )
                                                        }
                                                    }
                                                }
                                            }
                                            Row(gap: 4, align: center) {
                                                Text(
                                                    content: tr! { "zh-Hans" => "纹理混合", "zh-Hant" => "紋理混合", "en" => "Mode", "ja" => "合成", "ko" => "모드" },
                                                    style: caption,
                                                    emphasis: secondary,
                                                )
                                                Spacer
                                                if app.brush_editor_draft.pattern_mode == 0 {
                                                    Button(id: be_pat_mul_on, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 0, app.brush_editor_draft.pattern_invert)
                                                } else {
                                                    Button(id: be_pat_mul_off, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 0, app.brush_editor_draft.pattern_invert)
                                                }
                                                if app.brush_editor_draft.pattern_mode == 1 {
                                                    Button(id: be_pat_sub_on, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_primary) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 1, app.brush_editor_draft.pattern_invert)
                                                } else {
                                                    Button(id: be_pat_sub_off, label: tr! { "zh-Hans" => "相减", "zh-Hant" => "相減", "en" => "Subtract", "ja" => "減算", "ko" => "빼기" }, height: 24, variant: sharp_btn) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 1, app.brush_editor_draft.pattern_invert)
                                                }
                                                if app.brush_editor_draft.pattern_mode == 2 {
                                                    Button(id: be_pat_cut_on, label: tr! { "zh-Hans" => "硬截断", "zh-Hant" => "硬截斷", "en" => "Cutoff", "ja" => "カットオフ", "ko" => "컷오프" }, height: 24, variant: sharp_primary) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 2, app.brush_editor_draft.pattern_invert)
                                                } else {
                                                    Button(id: be_pat_cut_off, label: tr! { "zh-Hans" => "硬截断", "zh-Hant" => "硬截斷", "en" => "Cutoff", "ja" => "カットオフ", "ko" => "컷오프" }, height: 24, variant: sharp_btn) => app.set_brush_draft_pattern(app.brush_editor_draft.pattern_enabled, app.brush_editor_draft.pattern_id, app.brush_editor_draft.pattern_scale, app.brush_editor_draft.pattern_strength, 2, app.brush_editor_draft.pattern_invert)
                                                }
                                            }
                                            Slider(
                                                id: be_pat_scale,
                                                label: tr! { "zh-Hans" => "缩放", "zh-Hant" => "縮放", "en" => "Scale", "ja" => "拡大率", "ko" => "크기" },
                                                current: app.brush_editor_draft.pattern_scale,
                                                continuous: true,
                                                min: 0.1,
                                                max: 10.0,
                                                step: 0.05,
                                            ) => app.set_brush_draft_pattern(
                                                app.brush_editor_draft.pattern_enabled,
                                                app.brush_editor_draft.pattern_id,
                                                app.brush_editor_draft.pattern_scale,
                                                app.brush_editor_draft.pattern_strength,
                                                app.brush_editor_draft.pattern_mode,
                                                app.brush_editor_draft.pattern_invert,
                                            )
                                            Slider(
                                                id: be_pat_str,
                                                label: tr! { "zh-Hans" => "强度", "zh-Hant" => "強度", "en" => "Strength", "ja" => "強さ", "ko" => "강도" },
                                                current: app.brush_editor_draft.pattern_strength,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_pattern(
                                                app.brush_editor_draft.pattern_enabled,
                                                app.brush_editor_draft.pattern_id,
                                                app.brush_editor_draft.pattern_scale,
                                                app.brush_editor_draft.pattern_strength,
                                                app.brush_editor_draft.pattern_mode,
                                                app.brush_editor_draft.pattern_invert,
                                            )
                                            Switch(
                                                id: be_pat_inv,
                                                label: tr! { "zh-Hans" => "反相", "zh-Hant" => "反相", "en" => "Invert", "ja" => "反転", "ko" => "반전" },
                                                checked: app.brush_editor_draft.pattern_invert,
                                            ) => app.set_brush_draft_pattern(
                                                app.brush_editor_draft.pattern_enabled,
                                                app.brush_editor_draft.pattern_id,
                                                app.brush_editor_draft.pattern_scale,
                                                app.brush_editor_draft.pattern_strength,
                                                app.brush_editor_draft.pattern_mode,
                                                app.brush_editor_draft.pattern_invert,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "色彩抖动", "zh-Hant" => "色彩抖動", "en" => "Color Jitter", "ja" => "カラー揺らぎ", "ko" => "색상 지터" }) {
                                        Switch(
                                            id: be_cj_on,
                                            label: tr! { "zh-Hans" => "启用色彩抖动", "zh-Hant" => "啟用色彩抖動", "en" => "Enable Color Jitter", "ja" => "カラー揺らぎ有効", "ko" => "색상 지터 사용" },
                                            checked: app.brush_editor_draft.color_dynamics_enabled,
                                        ) => app.set_brush_draft_color_jitter(
                                            app.brush_editor_draft.color_dynamics_enabled,
                                            app.brush_editor_draft.hue_jitter,
                                            app.brush_editor_draft.saturation_jitter,
                                            app.brush_editor_draft.value_jitter,
                                        )
                                        if app.brush_editor_draft.color_dynamics_enabled {
                                            Slider(
                                                id: be_cj_hue,
                                                label: tr! { "zh-Hans" => "色相抖动", "zh-Hant" => "色相抖動", "en" => "Hue Jitter", "ja" => "色相揺らぎ", "ko" => "색조 지터" },
                                                current: app.brush_editor_draft.hue_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_color_jitter(
                                                app.brush_editor_draft.color_dynamics_enabled,
                                                app.brush_editor_draft.hue_jitter,
                                                app.brush_editor_draft.saturation_jitter,
                                                app.brush_editor_draft.value_jitter,
                                            )
                                            Slider(
                                                id: be_cj_sat,
                                                label: tr! { "zh-Hans" => "饱和度抖动", "zh-Hant" => "飽和度抖動", "en" => "Saturation Jitter", "ja" => "彩度揺らぎ", "ko" => "채도 지터" },
                                                current: app.brush_editor_draft.saturation_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_color_jitter(
                                                app.brush_editor_draft.color_dynamics_enabled,
                                                app.brush_editor_draft.hue_jitter,
                                                app.brush_editor_draft.saturation_jitter,
                                                app.brush_editor_draft.value_jitter,
                                            )
                                            Slider(
                                                id: be_cj_val,
                                                label: tr! { "zh-Hans" => "明度抖动", "zh-Hant" => "明度抖動", "en" => "Value Jitter", "ja" => "明度揺らぎ", "ko" => "명도 지터" },
                                                current: app.brush_editor_draft.value_jitter,
                                                continuous: true,
                                                min: 0.0,
                                                max: 1.0,
                                                step: 0.01,
                                            ) => app.set_brush_draft_color_jitter(
                                                app.brush_editor_draft.color_dynamics_enabled,
                                                app.brush_editor_draft.hue_jitter,
                                                app.brush_editor_draft.saturation_jitter,
                                                app.brush_editor_draft.value_jitter,
                                            )
                                        }
                                    }

                                    Section(title: tr! { "zh-Hans" => "中空描边", "zh-Hant" => "中空描邊", "en" => "Hollow Stroke", "ja" => "中抜き線", "ko" => "속빈 선" }) {
                                        Switch(
                                            id: be_hollow,
                                            label: tr! { "zh-Hans" => "启用中空", "zh-Hant" => "啟用中空", "en" => "Hollow Enabled", "ja" => "中抜き有効", "ko" => "속빈 선 사용" },
                                            checked: app.brush_editor_draft.hollow_enabled,
                                        ) => app.set_brush_draft_hollow(
                                            app.brush_editor_draft.hollow_enabled,
                                            app.brush_editor_draft.hollow_ratio,
                                            app.brush_editor_draft.hollow_erase_occluded_parts,
                                        )
                                        if app.brush_editor_draft.hollow_enabled {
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
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "擦除重叠内部", "zh-Hant" => "擦除重疊內部", "en" => "Erase Occluded Parts", "ja" => "重なり内部を消去", "ko" => "겹친 내부 지우기" },
                                                detail: tr! {
                                                    "zh-Hans" => "开启后同图层后画的中空线条会吃掉与下方线条重合的内部，保持清晰遮挡。",
                                                    "zh-Hant" => "開啟後同圖層後畫的中空線條會吃掉與下方線條重合的內部，保持清晰遮擋。",
                                                    "en" => "Let newer hollow strokes punch through overlapping lines on the same layer.",
                                                    "ja" => "同一レイヤーで後から描いた中抜き線が下層の重なりを隠します。",
                                                    "ko" => "같은 레이어에서 나중에 그린 속빈 선이 아래 선의 겹친 내부를 지웁니다."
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
                                    }

                                    Section(title: tr! { "zh-Hans" => "网点纸 (Screentone)", "zh-Hant" => "網點紙 (Screentone)", "en" => "Screentone", "ja" => "スクリーントーン", "ko" => "스크린톤" }) {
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
                                        if app.brush_editor_draft.screentone_enabled {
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
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "网点间距", "zh-Hant" => "網點間距", "en" => "Screentone Spacing", "ja" => "網点間隔", "ko" => "망점 간격" },
                                                detail: tr! {
                                                    "zh-Hans" => "控制相邻网点中心的像素距离（2–200 px），数值越小网屏越细腻。",
                                                    "zh-Hant" => "控制相鄰網點中心的像素距離（2–200 px），數值越小網屏越細膩。",
                                                    "en" => "Distance in pixels between halftone cells (2–200 px).",
                                                    "ja" => "隣接する網点中心の距離（2〜200 px）です。",
                                                    "ko" => "인접한 도트 중심 간 픽셀 거리(2~200 px)입니다."
                                                },
                                            ) {
                                                Slider(
                                                    id: be_tone_sp,
                                                    label: tr! { "zh-Hans" => "网点间距", "zh-Hant" => "網點間距", "en" => "Tone Spacing", "ja" => "線数間隔", "ko" => "톤 간격" },
                                                    current: app.brush_editor_draft.screentone_spacing,
                                                    continuous: true,
                                                    min: 2,
                                                    max: 200,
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
                                            Tooltip(
                                                content: tr! { "zh-Hans" => "网点角度", "zh-Hant" => "網點角度", "en" => "Screentone Angle", "ja" => "網点角度", "ko" => "스크린톤 각도" },
                                                detail: tr! {
                                                    "zh-Hans" => "旋转网点排列倾角（-90°–90°），常用 45° 可减少摩尔纹。",
                                                    "zh-Hant" => "旋轉網點排列傾角（-90°–90°），常用 45° 可減少摩爾紋。",
                                                    "en" => "Rotate the halftone screen grid (-90°–90°); 45° minimizes moiré.",
                                                    "ja" => "トーン格子の回転角（-90°〜90°）です。45° が定番です。",
                                                    "ko" => "망점 격자의 회전 각도(-90°~90°)입니다."
                                                },
                                            ) {
                                                Slider(
                                                    id: be_tone_rot,
                                                    label: tr! { "zh-Hans" => "网点角度", "zh-Hant" => "網點角度", "en" => "Angle", "ja" => "角度", "ko" => "각도" },
                                                    current: app.brush_editor_draft.screentone_rotation,
                                                    continuous: true,
                                                    min: -90,
                                                    max: 90,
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
                        }
                    }

                    Divider
                    Row(gap: 8, align: center) {
                        if app.brush_editor_draft.is_builtin {
                            Button(
                                id: bs_reset,
                                label: tr! { "zh-Hans" => "恢复默认", "zh-Hant" => "恢復預設", "en" => "Reset Default", "ja" => "初期設定に戻す", "ko" => "기본값 복원" },
                                variant: sharp_btn,
                            ) => app.reset_brush_preset(app.brush_editor_draft.id)
                        }
                        Spacer
                        Button(
                            id: bs_close,
                            label: tr! { "zh-Hans" => "取消", "zh-Hant" => "取消", "en" => "Cancel", "ja" => "キャンセル", "ko" => "취소" },
                            role: cancel,
                            variant: sharp_btn,
                        ) => app.close_dialog()
                        Button(
                            id: bs_save,
                            label: tr! { "zh-Hans" => "保存笔刷", "zh-Hant" => "儲存筆刷", "en" => "Save Brush", "ja" => "保存", "ko" => "저장" },
                            prominence: prominent,
                            variant: sharp_primary,
                        ) => app.save_brush_draft()
                    }
                }
            }
        } => app.close_dialog()
    }
}

/// Full 11-channel Brush Studio dynamics panel with graphical spline curve editor (`NativeView(id: curve_editor)`).
#[component]
pub fn brush_dynamics_editor(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Column(gap: 8) {
            // 11-channel switcher bar
            Flow(gap: 4) {
                // 1. Size
                if app.brush_editor_curve_channel == "size" || app.brush_editor_curve_channel == "" {
                    Button(id: be_ch_size_on, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("size")
                } else {
                    Button(id: be_ch_size_off, label: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.size_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "大小", "zh-Hant" => "大小", "en" => "Size", "ja" => "サイズ", "ko" => "크기" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("size")
                }
                // 2. Opacity
                if app.brush_editor_curve_channel == "opacity" {
                    Button(id: be_ch_op_on, label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("opacity")
                } else {
                    Button(id: be_ch_op_off, label: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.opacity_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "不透明度", "zh-Hant" => "不透明度", "en" => "Opacity", "ja" => "不透明度", "ko" => "불투명도" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("opacity")
                }
                // 3. Flow
                if app.brush_editor_curve_channel == "flow" {
                    Button(id: be_ch_flow_on, label: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("flow")
                } else {
                    Button(id: be_ch_flow_off, label: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.flow_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "流量", "zh-Hant" => "流量", "en" => "Flow", "ja" => "流量", "ko" => "흐름" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("flow")
                }
                // 4. Softness
                if app.brush_editor_curve_channel == "softness" {
                    Button(id: be_ch_soft_on, label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "柔らかさ", "ko" => "부드러움" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("softness")
                } else {
                    Button(id: be_ch_soft_off, label: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "柔らかさ", "ko" => "부드러움" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.softness_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "柔边", "zh-Hant" => "柔邊", "en" => "Softness", "ja" => "柔らかさ", "ko" => "부드러움" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("softness")
                }
                // 5. Rotation
                if app.brush_editor_curve_channel == "rotation" {
                    Button(id: be_ch_rot_on, label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("rotation")
                } else {
                    Button(id: be_ch_rot_off, label: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.rotation_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "旋转", "zh-Hant" => "旋轉", "en" => "Rotation", "ja" => "回転", "ko" => "회전" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("rotation")
                }
                // 6. Ratio
                if app.brush_editor_curve_channel == "ratio" {
                    Button(id: be_ch_ratio_on, label: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("ratio")
                } else {
                    Button(id: be_ch_ratio_off, label: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.ratio_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "圆度", "zh-Hant" => "圓度", "en" => "Ratio", "ja" => "比率", "ko" => "비율" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("ratio")
                }
                // 7. Spacing
                if app.brush_editor_curve_channel == "spacing" {
                    Button(id: be_ch_sp_on, label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("spacing")
                } else {
                    Button(id: be_ch_sp_off, label: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.spacing_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "间距", "zh-Hant" => "間距", "en" => "Spacing", "ja" => "間隔", "ko" => "간격" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("spacing")
                }
                // 8. Scatter
                if app.brush_editor_curve_channel == "scatter" {
                    Button(id: be_ch_sc_on, label: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("scatter")
                } else {
                    Button(id: be_ch_sc_off, label: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.scatter_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "散射", "zh-Hant" => "散射", "en" => "Scatter", "ja" => "散布", "ko" => "분산" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("scatter")
                }
                // 9. Hue
                if app.brush_editor_curve_channel == "hue" {
                    Button(id: be_ch_hue_on, label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("hue")
                } else {
                    Button(id: be_ch_hue_off, label: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.hue_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "色相", "zh-Hant" => "色相", "en" => "Hue", "ja" => "色相", "ko" => "색조" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("hue")
                }
                // 10. Saturation
                if app.brush_editor_curve_channel == "saturation" {
                    Button(id: be_ch_sat_on, label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("saturation")
                } else {
                    Button(id: be_ch_sat_off, label: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.saturation_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "饱和度", "zh-Hant" => "飽和度", "en" => "Saturation", "ja" => "彩度", "ko" => "채도" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("saturation")
                }
                // 11. Value
                if app.brush_editor_curve_channel == "value" {
                    Button(id: be_ch_val_on, label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" }, height: 24, variant: sharp_primary) => app.set_brush_editor_curve_channel("value")
                } else {
                    Button(id: be_ch_val_off, label: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" }, height: 24, variant: sharp_btn) {
                        Row(gap: 4, align: center) {
                            if app.brush_editor_draft.value_dynamics_enabled {
                                Stack(variant: filter_pending_dot, width: 5, height: 5) {}
                            }
                            Text(content: tr! { "zh-Hans" => "明度", "zh-Hant" => "明度", "en" => "Value", "ja" => "明度", "ko" => "명도" }, style: caption, lines: 1)
                        }
                    } => app.set_brush_editor_curve_channel("value")
                }
            }

            // Active channel enable switch + sensor & combine mode selectors
            if app.brush_editor_curve_channel == "opacity" {
                Switch(
                    id: be_dyn_op,
                    label: tr! { "zh-Hans" => "启用不透明度动态", "zh-Hant" => "啟用不透明度動態", "en" => "Enable Opacity Dynamics", "ja" => "不透明度動的制御を有効", "ko" => "불투명도 다이나믹 사용" },
                    checked: app.brush_editor_draft.opacity_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("opacity", app.brush_editor_draft.opacity_dynamics_enabled, app.brush_editor_draft.opacity_curve, app.brush_editor_draft.opacity_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "opacity", enabled: app.brush_editor_draft.opacity_dynamics_enabled, curve: app.brush_editor_draft.opacity_curve, sensor: app.brush_editor_draft.opacity_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "flow" {
                Switch(
                    id: be_dyn_flow,
                    label: tr! { "zh-Hans" => "启用流量动态", "zh-Hant" => "啟用流量動態", "en" => "Enable Flow Dynamics", "ja" => "流量動的制御を有効", "ko" => "흐름 다이나믹 사용" },
                    checked: app.brush_editor_draft.flow_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("flow", app.brush_editor_draft.flow_dynamics_enabled, app.brush_editor_draft.flow_curve, app.brush_editor_draft.flow_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "flow", enabled: app.brush_editor_draft.flow_dynamics_enabled, curve: app.brush_editor_draft.flow_curve, sensor: app.brush_editor_draft.flow_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "softness" {
                Switch(
                    id: be_dyn_soft,
                    label: tr! { "zh-Hans" => "启用柔边动态", "zh-Hant" => "啟用柔邊動態", "en" => "Enable Softness Dynamics", "ja" => "柔らかさ動的制御を有効", "ko" => "부드러움 다이나믹 사용" },
                    checked: app.brush_editor_draft.softness_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("softness", app.brush_editor_draft.softness_dynamics_enabled, app.brush_editor_draft.softness_curve, app.brush_editor_draft.softness_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "softness", enabled: app.brush_editor_draft.softness_dynamics_enabled, curve: app.brush_editor_draft.softness_curve, sensor: app.brush_editor_draft.softness_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "rotation" {
                Switch(
                    id: be_dyn_rot,
                    label: tr! { "zh-Hans" => "启用旋转动态", "zh-Hant" => "啟用旋轉動態", "en" => "Enable Rotation Dynamics", "ja" => "回転動的制御を有効", "ko" => "회전 다이나믹 사용" },
                    checked: app.brush_editor_draft.rotation_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("rotation", app.brush_editor_draft.rotation_dynamics_enabled, app.brush_editor_draft.rotation_curve, app.brush_editor_draft.rotation_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "rotation", enabled: app.brush_editor_draft.rotation_dynamics_enabled, curve: app.brush_editor_draft.rotation_curve, sensor: app.brush_editor_draft.rotation_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "ratio" {
                Switch(
                    id: be_dyn_ratio,
                    label: tr! { "zh-Hans" => "启用圆度动态", "zh-Hant" => "啟用圓度動態", "en" => "Enable Ratio Dynamics", "ja" => "比率動的制御を有効", "ko" => "비율 다이나믹 사용" },
                    checked: app.brush_editor_draft.ratio_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("ratio", app.brush_editor_draft.ratio_dynamics_enabled, app.brush_editor_draft.ratio_curve, app.brush_editor_draft.ratio_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "ratio", enabled: app.brush_editor_draft.ratio_dynamics_enabled, curve: app.brush_editor_draft.ratio_curve, sensor: app.brush_editor_draft.ratio_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "spacing" {
                Switch(
                    id: be_dyn_sp,
                    label: tr! { "zh-Hans" => "启用间距动态", "zh-Hant" => "啟用間距動態", "en" => "Enable Spacing Dynamics", "ja" => "間隔動的制御を有効", "ko" => "간격 다이나믹 사용" },
                    checked: app.brush_editor_draft.spacing_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("spacing", app.brush_editor_draft.spacing_dynamics_enabled, app.brush_editor_draft.spacing_curve, app.brush_editor_draft.spacing_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "spacing", enabled: app.brush_editor_draft.spacing_dynamics_enabled, curve: app.brush_editor_draft.spacing_curve, sensor: app.brush_editor_draft.spacing_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "scatter" {
                Switch(
                    id: be_dyn_sc,
                    label: tr! { "zh-Hans" => "启用散射动态", "zh-Hant" => "啟用散射動態", "en" => "Enable Scatter Dynamics", "ja" => "散布動的制御を有効", "ko" => "분산 다이나믹 사용" },
                    checked: app.brush_editor_draft.scatter_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("scatter", app.brush_editor_draft.scatter_dynamics_enabled, app.brush_editor_draft.scatter_curve, app.brush_editor_draft.scatter_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "scatter", enabled: app.brush_editor_draft.scatter_dynamics_enabled, curve: app.brush_editor_draft.scatter_curve, sensor: app.brush_editor_draft.scatter_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "hue" {
                Switch(
                    id: be_dyn_hue,
                    label: tr! { "zh-Hans" => "启用色相动态", "zh-Hant" => "啟用色相動態", "en" => "Enable Hue Dynamics", "ja" => "色相動的制御を有効", "ko" => "색조 다이나믹 사용" },
                    checked: app.brush_editor_draft.hue_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("hue", app.brush_editor_draft.hue_dynamics_enabled, app.brush_editor_draft.hue_curve, app.brush_editor_draft.hue_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "hue", enabled: app.brush_editor_draft.hue_dynamics_enabled, curve: app.brush_editor_draft.hue_curve, sensor: app.brush_editor_draft.hue_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "saturation" {
                Switch(
                    id: be_dyn_sat,
                    label: tr! { "zh-Hans" => "启用饱和度动态", "zh-Hant" => "啟用飽和度動態", "en" => "Enable Saturation Dynamics", "ja" => "彩度動的制御を有効", "ko" => "채도 다이나믹 사용" },
                    checked: app.brush_editor_draft.saturation_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("saturation", app.brush_editor_draft.saturation_dynamics_enabled, app.brush_editor_draft.saturation_curve, app.brush_editor_draft.saturation_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "saturation", enabled: app.brush_editor_draft.saturation_dynamics_enabled, curve: app.brush_editor_draft.saturation_curve, sensor: app.brush_editor_draft.saturation_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else if app.brush_editor_curve_channel == "value" {
                Switch(
                    id: be_dyn_val,
                    label: tr! { "zh-Hans" => "启用明度动态", "zh-Hant" => "啟用明度動態", "en" => "Enable Value Dynamics", "ja" => "明度動的制御を有効", "ko" => "명도 다이나믹 사용" },
                    checked: app.brush_editor_draft.value_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("value", app.brush_editor_draft.value_dynamics_enabled, app.brush_editor_draft.value_curve, app.brush_editor_draft.value_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "value", enabled: app.brush_editor_draft.value_dynamics_enabled, curve: app.brush_editor_draft.value_curve, sensor: app.brush_editor_draft.value_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            } else {
                Switch(
                    id: be_dyn_size,
                    label: tr! { "zh-Hans" => "启用大小动态", "zh-Hant" => "啟用大小動態", "en" => "Enable Size Dynamics", "ja" => "サイズ動的制御を有効", "ko" => "크기 다이나믹 사용" },
                    checked: app.brush_editor_draft.size_dynamics_enabled,
                ) => app.set_brush_draft_dynamics_channel("size", app.brush_editor_draft.size_dynamics_enabled, app.brush_editor_draft.size_curve, app.brush_editor_draft.size_sensor, app.brush_editor_draft.curve_combine_mode)
                brush_curve_sensor_bar(app: app, channel_id: "size", enabled: app.brush_editor_draft.size_dynamics_enabled, curve: app.brush_editor_draft.size_curve, sensor: app.brush_editor_draft.size_sensor, combine_mode: app.brush_editor_draft.curve_combine_mode)
            }

            // Interactive 5-backend graphical spline curve editor
            Stack(height: 180) {
                NativeView(
                    id: curve_editor,
                    label: tr! { "zh-Hans" => "动力学曲线编辑器", "zh-Hant" => "動力學曲線編輯器", "en" => "Dynamics Curve Editor", "ja" => "ダイナミクスカーブ", "ko" => "다이나믹 커브 편집기" },
                    swiftui: "native/curve_editor.swiftui.swift",
                    winui3: "native/curve_editor.winui3.cpp",
                    compose: "native/curve_editor.compose.kt",
                    gtk: "native/curve_editor.gtk.rs",
                    web: "native/curve_editor.web.js",
                ) {
                    NativeValue(
                        name: channel,
                        value: if app.brush_editor_curve_channel == "" { "size" } else { app.brush_editor_curve_channel },
                    )
                    NativeValue(
                        name: curve,
                        value: if app.brush_editor_curve_channel == "opacity" {
                            app.brush_editor_draft.opacity_curve
                        } else if app.brush_editor_curve_channel == "flow" {
                            app.brush_editor_draft.flow_curve
                        } else if app.brush_editor_curve_channel == "softness" {
                            app.brush_editor_draft.softness_curve
                        } else if app.brush_editor_curve_channel == "rotation" {
                            app.brush_editor_draft.rotation_curve
                        } else if app.brush_editor_curve_channel == "ratio" {
                            app.brush_editor_draft.ratio_curve
                        } else if app.brush_editor_curve_channel == "spacing" {
                            app.brush_editor_draft.spacing_curve
                        } else if app.brush_editor_curve_channel == "scatter" {
                            app.brush_editor_draft.scatter_curve
                        } else if app.brush_editor_curve_channel == "hue" {
                            app.brush_editor_draft.hue_curve
                        } else if app.brush_editor_curve_channel == "saturation" {
                            app.brush_editor_draft.saturation_curve
                        } else if app.brush_editor_curve_channel == "value" {
                            app.brush_editor_draft.value_curve
                        } else {
                            app.brush_editor_draft.size_curve
                        },
                    )
                    NativeValue(name: dark_brightness, value: app.preferences.dark_brightness)
                    NativeAction(
                        id: curve_committed,
                        label: tr! { "zh-Hans" => "同步曲线", "zh-Hant" => "同步曲線", "en" => "Sync Curve", "ja" => "カーブ同期", "ko" => "커브 동기화" },
                    ) => app.set_brush_editor_curve_channel(
                        if app.brush_editor_curve_channel == "" { "size" } else { app.brush_editor_curve_channel }
                    )
                    Fallback {
                        brush_curve_text_input(app: app)
                    }
                }
            }

            // Compact action strip: reset to linear + collapsible numeric curve input
            Row(gap: 6, align: center) {
                if app.brush_editor_curve_channel == "opacity" {
                    Button(id: be_curve_rst_op, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("opacity", app.brush_editor_draft.opacity_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.opacity_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "flow" {
                    Button(id: be_curve_rst_flow, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("flow", app.brush_editor_draft.flow_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.flow_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "softness" {
                    Button(id: be_curve_rst_soft, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("softness", app.brush_editor_draft.softness_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.softness_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "rotation" {
                    Button(id: be_curve_rst_rot, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("rotation", app.brush_editor_draft.rotation_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.rotation_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "ratio" {
                    Button(id: be_curve_rst_ratio, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("ratio", app.brush_editor_draft.ratio_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.ratio_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "spacing" {
                    Button(id: be_curve_rst_sp, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("spacing", app.brush_editor_draft.spacing_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.spacing_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "scatter" {
                    Button(id: be_curve_rst_sc, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("scatter", app.brush_editor_draft.scatter_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.scatter_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "hue" {
                    Button(id: be_curve_rst_hue, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("hue", app.brush_editor_draft.hue_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.hue_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "saturation" {
                    Button(id: be_curve_rst_sat, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("saturation", app.brush_editor_draft.saturation_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.saturation_sensor, app.brush_editor_draft.curve_combine_mode)
                } else if app.brush_editor_curve_channel == "value" {
                    Button(id: be_curve_rst_val, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("value", app.brush_editor_draft.value_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.value_sensor, app.brush_editor_draft.curve_combine_mode)
                } else {
                    Button(id: be_curve_rst_size, label: tr! { "zh-Hans" => "重置直线", "zh-Hant" => "重設直線", "en" => "Reset Linear", "ja" => "直線に戻す", "ko" => "직선 초기화" }, height: 24, variant: sharp_btn) => app.set_brush_draft_dynamics_channel("size", app.brush_editor_draft.size_dynamics_enabled, "0,0;1,1;", app.brush_editor_draft.size_sensor, app.brush_editor_draft.curve_combine_mode)
                }
                Spacer
                if draft.brush_curve_text_open {
                    Button(id: be_curve_txt_on, label: tr! { "zh-Hans" => "曲线数值", "zh-Hant" => "曲線數值", "en" => "Curve Text", "ja" => "数値入力", "ko" => "커브 수치" }, height: 24, variant: sharp_toggle_on) => draft.brush_curve_text_open.toggle()
                } else {
                    Button(id: be_curve_txt_off, label: tr! { "zh-Hans" => "曲线数值", "zh-Hant" => "曲線數值", "en" => "Curve Text", "ja" => "数値入力", "ko" => "커브 수치" }, height: 24, variant: sharp_toggle_off) => draft.brush_curve_text_open.toggle()
                }
            }
            if draft.brush_curve_text_open {
                brush_curve_text_input(app: app)
            }
        }
    }
}

/// Reusable 10-sensor & 5-combine-mode dropdown row for the active dynamics channel.
#[component]
fn brush_curve_sensor_bar(
    app: misarin::Client,
    channel_id: String,
    enabled: bool,
    curve: String,
    sensor: String,
    combine_mode: i64,
) -> impl View {
    ui! {
        Row(gap: 6, align: center) {
            Text(
                content: tr! { "zh-Hans" => "传感器", "zh-Hant" => "感測器", "en" => "Sensor", "ja" => "センサー", "ko" => "센서" },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
            if sensor == "speed" {
                Text(content: tr! { "zh-Hans" => "速度", "zh-Hant" => "速度", "en" => "Speed", "ja" => "速度", "ko" => "속도" }, style: caption, bold: true, lines: 1)
            } else if sensor == "tiltElevation" {
                Text(content: tr! { "zh-Hans" => "倾角", "zh-Hant" => "傾角", "en" => "Tilt Elevation", "ja" => "傾き", "ko" => "기울기" }, style: caption, bold: true, lines: 1)
            } else if sensor == "tiltDirection" {
                Text(content: tr! { "zh-Hans" => "倾斜方向", "zh-Hant" => "傾斜方向", "en" => "Tilt Direction", "ja" => "傾き方向", "ko" => "기울기 방향" }, style: caption, bold: true, lines: 1)
            } else if sensor == "drawingAngle" {
                Text(content: tr! { "zh-Hans" => "运笔角度", "zh-Hant" => "運筆角度", "en" => "Drawing Angle", "ja" => "描画角度", "ko" => "그리기 각도" }, style: caption, bold: true, lines: 1)
            } else if sensor == "rotation" {
                Text(content: tr! { "zh-Hans" => "笔杆旋转", "zh-Hant" => "筆桿旋轉", "en" => "Barrel Rotation", "ja" => "回転", "ko" => "회전" }, style: caption, bold: true, lines: 1)
            } else if sensor == "distance" {
                Text(content: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" }, style: caption, bold: true, lines: 1)
            } else if sensor == "fade" {
                Text(content: tr! { "zh-Hans" => "渐隐", "zh-Hant" => "漸隱", "en" => "Fade", "ja" => "フェード", "ko" => "페이드" }, style: caption, bold: true, lines: 1)
            } else if sensor == "fuzzyDab" {
                Text(content: tr! { "zh-Hans" => "单印章随机", "zh-Hant" => "單印章隨機", "en" => "Fuzzy Dab", "ja" => "ランダム(スタンプ)", "ko" => "랜덤(스탬프)" }, style: caption, bold: true, lines: 1)
            } else if sensor == "fuzzyStroke" {
                Text(content: tr! { "zh-Hans" => "单笔触随机", "zh-Hant" => "單筆觸隨機", "en" => "Fuzzy Stroke", "ja" => "ランダム(ストローク)", "ko" => "랜덤(스트로크)" }, style: caption, bold: true, lines: 1)
            } else {
                Text(content: tr! { "zh-Hans" => "压感", "zh-Hant" => "壓感", "en" => "Pressure", "ja" => "筆圧", "ko" => "필압" }, style: caption, bold: true, lines: 1)
            }
            Menu(
                id: be_sensor_menu,
                label: tr! { "zh-Hans" => "选择传感器", "zh-Hant" => "選擇感測器", "en" => "Sensor", "ja" => "センサー選択", "ko" => "센서 선택" },
            ) {
                MenuItem(id: be_s_pressure, label: tr! { "zh-Hans" => "压感", "zh-Hant" => "壓感", "en" => "Pressure", "ja" => "筆圧", "ko" => "필압" }, checked: sensor == "pressure" || sensor == "") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "pressure", combine_mode)
                MenuItem(id: be_s_speed, label: tr! { "zh-Hans" => "速度", "zh-Hant" => "速度", "en" => "Speed", "ja" => "速度", "ko" => "속도" }, checked: sensor == "speed") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "speed", combine_mode)
                MenuItem(id: be_s_tilt_el, label: tr! { "zh-Hans" => "倾角", "zh-Hant" => "傾角", "en" => "Tilt Elevation", "ja" => "傾き", "ko" => "기울기" }, checked: sensor == "tiltElevation") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "tiltElevation", combine_mode)
                MenuItem(id: be_s_tilt_dir, label: tr! { "zh-Hans" => "倾斜方向", "zh-Hant" => "傾斜方向", "en" => "Tilt Direction", "ja" => "傾き方向", "ko" => "기울기 방향" }, checked: sensor == "tiltDirection") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "tiltDirection", combine_mode)
                MenuItem(id: be_s_draw_ang, label: tr! { "zh-Hans" => "运笔角度", "zh-Hant" => "運筆角度", "en" => "Drawing Angle", "ja" => "描画角度", "ko" => "그리기 각도" }, checked: sensor == "drawingAngle") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "drawingAngle", combine_mode)
                MenuItem(id: be_s_rot, label: tr! { "zh-Hans" => "笔杆旋转", "zh-Hant" => "筆桿旋轉", "en" => "Barrel Rotation", "ja" => "回転", "ko" => "회전" }, checked: sensor == "rotation") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "rotation", combine_mode)
                MenuItem(id: be_s_dist, label: tr! { "zh-Hans" => "距离", "zh-Hant" => "距離", "en" => "Distance", "ja" => "距離", "ko" => "거리" }, checked: sensor == "distance") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "distance", combine_mode)
                MenuItem(id: be_s_fade, label: tr! { "zh-Hans" => "渐隐", "zh-Hant" => "漸隱", "en" => "Fade", "ja" => "フェード", "ko" => "페이드" }, checked: sensor == "fade") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "fade", combine_mode)
                MenuItem(id: be_s_fdab, label: tr! { "zh-Hans" => "单印章随机", "zh-Hant" => "單印章隨機", "en" => "Fuzzy Dab", "ja" => "ランダム(スタンプ)", "ko" => "랜덤(스탬프)" }, checked: sensor == "fuzzyDab") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "fuzzyDab", combine_mode)
                MenuItem(id: be_s_fstr, label: tr! { "zh-Hans" => "单笔触随机", "zh-Hant" => "單筆觸隨機", "en" => "Fuzzy Stroke", "ja" => "ランダム(ストローク)", "ko" => "랜덤(스트로크)" }, checked: sensor == "fuzzyStroke") => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, "fuzzyStroke", combine_mode)
            }
            Spacer
            Text(
                content: tr! { "zh-Hans" => "组合", "zh-Hant" => "組合", "en" => "Combine", "ja" => "合成", "ko" => "결합" },
                style: caption,
                emphasis: secondary,
                lines: 1,
            )
            if combine_mode == 1 {
                Text(content: tr! { "zh-Hans" => "相加", "zh-Hant" => "相加", "en" => "Add", "ja" => "加算", "ko" => "더하기" }, style: caption, bold: true, lines: 1)
            } else if combine_mode == 2 {
                Text(content: tr! { "zh-Hans" => "最大", "zh-Hant" => "最大", "en" => "Max", "ja" => "最大", "ko" => "최대" }, style: caption, bold: true, lines: 1)
            } else if combine_mode == 3 {
                Text(content: tr! { "zh-Hans" => "最小", "zh-Hant" => "最小", "en" => "Min", "ja" => "最小", "ko" => "최소" }, style: caption, bold: true, lines: 1)
            } else if combine_mode == 4 {
                Text(content: tr! { "zh-Hans" => "差值", "zh-Hant" => "差值", "en" => "Diff", "ja" => "差", "ko" => "차이" }, style: caption, bold: true, lines: 1)
            } else {
                Text(content: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, style: caption, bold: true, lines: 1)
            }
            Menu(
                id: be_combine_menu,
                label: tr! { "zh-Hans" => "组合模式", "zh-Hant" => "組合模式", "en" => "Combine Mode", "ja" => "合成モード", "ko" => "결합 모드" },
            ) {
                MenuItem(id: be_cm_mul, label: tr! { "zh-Hans" => "相乘", "zh-Hant" => "相乘", "en" => "Multiply", "ja" => "乗算", "ko" => "곱하기" }, checked: combine_mode == 0) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 0)
                MenuItem(id: be_cm_add, label: tr! { "zh-Hans" => "相加", "zh-Hant" => "相加", "en" => "Add", "ja" => "加算", "ko" => "더하기" }, checked: combine_mode == 1) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 1)
                MenuItem(id: be_cm_max, label: tr! { "zh-Hans" => "最大", "zh-Hant" => "最大", "en" => "Max", "ja" => "最大", "ko" => "최대" }, checked: combine_mode == 2) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 2)
                MenuItem(id: be_cm_min, label: tr! { "zh-Hans" => "最小", "zh-Hant" => "最小", "en" => "Min", "ja" => "最小", "ko" => "최소" }, checked: combine_mode == 3) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 3)
                MenuItem(id: be_cm_diff, label: tr! { "zh-Hans" => "差值", "zh-Hant" => "差值", "en" => "Difference", "ja" => "差の絶対値", "ko" => "차이" }, checked: combine_mode == 4) => app.set_brush_draft_dynamics_channel(channel_id, enabled, curve, sensor, 4)
            }
        }
    }
}

/// Active channel numeric curve text input (used both as collapsible precision editor and NativeView fallback).
#[component]
fn brush_curve_text_input(app: misarin::Client) -> impl View {
    ui! {
        if app.brush_editor_curve_channel == "opacity" {
            TextInput(id: be_ct_op, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.opacity_curve) => app.set_brush_draft_dynamics_channel("opacity", app.brush_editor_draft.opacity_dynamics_enabled, app.brush_editor_draft.opacity_curve, app.brush_editor_draft.opacity_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "flow" {
            TextInput(id: be_ct_flow, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.flow_curve) => app.set_brush_draft_dynamics_channel("flow", app.brush_editor_draft.flow_dynamics_enabled, app.brush_editor_draft.flow_curve, app.brush_editor_draft.flow_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "softness" {
            TextInput(id: be_ct_soft, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.softness_curve) => app.set_brush_draft_dynamics_channel("softness", app.brush_editor_draft.softness_dynamics_enabled, app.brush_editor_draft.softness_curve, app.brush_editor_draft.softness_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "rotation" {
            TextInput(id: be_ct_rot, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.rotation_curve) => app.set_brush_draft_dynamics_channel("rotation", app.brush_editor_draft.rotation_dynamics_enabled, app.brush_editor_draft.rotation_curve, app.brush_editor_draft.rotation_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "ratio" {
            TextInput(id: be_ct_ratio, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.ratio_curve) => app.set_brush_draft_dynamics_channel("ratio", app.brush_editor_draft.ratio_dynamics_enabled, app.brush_editor_draft.ratio_curve, app.brush_editor_draft.ratio_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "spacing" {
            TextInput(id: be_ct_sp, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.spacing_curve) => app.set_brush_draft_dynamics_channel("spacing", app.brush_editor_draft.spacing_dynamics_enabled, app.brush_editor_draft.spacing_curve, app.brush_editor_draft.spacing_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "scatter" {
            TextInput(id: be_ct_sc, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.scatter_curve) => app.set_brush_draft_dynamics_channel("scatter", app.brush_editor_draft.scatter_dynamics_enabled, app.brush_editor_draft.scatter_curve, app.brush_editor_draft.scatter_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "hue" {
            TextInput(id: be_ct_hue, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.hue_curve) => app.set_brush_draft_dynamics_channel("hue", app.brush_editor_draft.hue_dynamics_enabled, app.brush_editor_draft.hue_curve, app.brush_editor_draft.hue_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "saturation" {
            TextInput(id: be_ct_sat, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.saturation_curve) => app.set_brush_draft_dynamics_channel("saturation", app.brush_editor_draft.saturation_dynamics_enabled, app.brush_editor_draft.saturation_curve, app.brush_editor_draft.saturation_sensor, app.brush_editor_draft.curve_combine_mode)
        } else if app.brush_editor_curve_channel == "value" {
            TextInput(id: be_ct_val, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.value_curve) => app.set_brush_draft_dynamics_channel("value", app.brush_editor_draft.value_dynamics_enabled, app.brush_editor_draft.value_curve, app.brush_editor_draft.value_sensor, app.brush_editor_draft.curve_combine_mode)
        } else {
            TextInput(id: be_ct_size, label: tr! { "zh-Hans" => "曲线", "zh-Hant" => "曲線", "en" => "Curve", "ja" => "カーブ", "ko" => "커브" }, current: app.brush_editor_draft.size_curve) => app.set_brush_draft_dynamics_channel("size", app.brush_editor_draft.size_dynamics_enabled, app.brush_editor_draft.size_curve, app.brush_editor_draft.size_sensor, app.brush_editor_draft.curve_combine_mode)
        }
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
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "黑场阈值",
                            "zh-Hant" => "黑場門檻",
                            "en" => "Black Point",
                            "ja" => "黒レベル",
                            "ko" => "블랙 레벨"
                        },
                        detail: tr! {
                            "zh-Hans" => "设定转为纯黑的暗部起点（0–100），收紧较浅铅笔灰线。",
                            "zh-Hant" => "設定轉為純黑的暗部起點（0–100），收緊較淺鉛筆灰線。",
                            "en" => "Set the shadow cutoff clipped to opaque line art (0–100).",
                            "ja" => "線画として不透明に固定する暗部レベル（0〜100）を設定します。",
                            "ko" => "선화로 불투명하게 고정할 암부 기준(0~100)을 설정합니다."
                        },
                    ) {
                        Slider(
                            id: flt_scan_bwb,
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
                            "zh-Hans" => "设定透为全透明白纸的亮部终点（0–100），清除纸张底噪同时保留彩色线稿。",
                            "zh-Hant" => "設定透為全透明白紙的亮部終點（0–100），清除紙張底噪同時保留彩色線稿。",
                            "en" => "Set the paper highlight cutoff keyed to transparent (0–100) while preserving colored ink.",
                            "ja" => "白紙背景として透過させる明部しきい値（0〜100）です。色線画は保持されます。",
                            "ko" => "종이 배경을 투명하게 제거할 명부 기준(0~100)이며 컬러 선화는 유지됩니다."
                        },
                    ) {
                        Slider(
                            id: flt_scan_bww,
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
                            "zh-Hans" => "中间调",
                            "zh-Hant" => "中間調",
                            "en" => "Midtone",
                            "ja" => "中間調",
                            "ko" => "중간톤"
                        },
                        detail: tr! {
                            "zh-Hans" => "调节灰阶过渡重心（-100 至 100），控制细线抗锯齿浓淡。",
                            "zh-Hant" => "調節灰階過渡重心（-100 至 100），控制細線抗鋸齒濃淡。",
                            "en" => "Shift grayscale midtone gamma (-100 to 100) to tune fine line density.",
                            "ja" => "中間階調（-100〜100）を調整し、細線の濃淡を整えます。",
                            "ko" => "중간 명암 비중(-100~100)을 조절해 가는 선의 농도를 맞춥니다."
                        },
                    ) {
                        Slider(
                            id: flt_scan_bwm,
                            label: tr! { "zh-Hans" => "中间调", "zh-Hant" => "中間調", "en" => "Midtone", "ja" => "中間調", "ko" => "중간톤" },
                            current: app.filter_session.bw_midtone,
                            continuous: true,
                            min: -100,
                            max: 100,
                            step: 1,
                        ) => app.set_filter_params(app.filter_session.bw_black, app.filter_session.bw_white, app.filter_session.bw_midtone, 0)
                    }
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
                                                if !card.is_builtin {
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
                                                if !card.is_builtin {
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
