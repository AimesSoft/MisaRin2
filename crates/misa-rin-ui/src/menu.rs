//! In-app horizontal menu bar for iPad fullscreen (`!window.menu_bar`),
//! cascading top-left main menu for phone (`compact`), and the Command Palette modal.

use crate::AppWindows;
use crate::state::{CommandCategory, StudioDraft};
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, CommandPaletteEntry, DialogKind, FilterKind, PerspectiveMode, WorkspaceLayout,
};

#[component]
fn iamb_tools_menu(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Menu(
            id: iamb_tools,
            label: tr! {
                "zh-Hans" => "工具",
                "zh-Hant" => "工具",
                "en" => "Tools",
                "ja" => "ツール",
                "ko" => "도구"
            },
            style: icon,
            height: 24,
        ) {
            MenuItem(
                id: iamb_brush_lib,
                label: tr! { "zh-Hans" => "笔刷库…", "zh-Hant" => "筆刷庫…", "en" => "Brush Library…", "ja" => "ブラシライブラリ…", "ko" => "브러시 라이브러리…" },
                icon: "assets/icons/tool_pen.svg",
            ) => app.open_dialog(DialogKind::BrushLibrary)
            MenuItem(
                id: iamb_brush_ed,
                label: tr! { "zh-Hans" => "笔刷编辑器…", "zh-Hant" => "筆刷編輯器…", "en" => "Brush Editor…", "ja" => "ブラシエディター…", "ko" => "브러시 편집기…" },
            ) => app.begin_edit_brush(app.selected_brush_id)
            MenuItem(
                id: iamb_font_pick,
                label: tr! { "zh-Hans" => "系统字体选择…", "zh-Hant" => "系統字體選擇…", "en" => "Font Picker…", "ja" => "フォント選択…", "ko" => "글꼴 선택…" },
            ) => app.open_dialog(DialogKind::FontPicker)
            if app.plugins.has_menu_text {
                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                    if item.target_menu == "text" {
                        MenuItem(
                            id: iamb_plg_text_item,
                            label: item.label,
                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                    }
                }
            }
            Divider
            MenuItem(
                id: iamb_actions_panel,
                label: tr! { "zh-Hans" => "动作面板", "zh-Hant" => "動作面板", "en" => "Actions Panel", "ja" => "アクションパネル", "ko" => "액션 패널" },
                icon: "assets/icons/sliders.svg",
            ) => app.open_actions_panel()
            MenuItem(
                id: iamb_plugin_mgr,
                label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" },
                icon: "assets/icons/plugin.svg",
                enabled: app.features.plugins,
            ) => app.open_dialog(DialogKind::PluginManager)
            Divider
            MenuItem(
                id: iamb_ref_open,
                label: tr! { "zh-Hans" => "参考图像浮窗", "zh-Hant" => "參考圖像浮動視窗", "en" => "Reference Window", "ja" => "参照画像ウィンドウ", "ko" => "레퍼런스 창" },
            ) => windows.reference_window.open()
            MenuItem(
                id: iamb_ref_snap,
                label: tr! { "zh-Hans" => "创建参考图像", "zh-Hant" => "建立參考圖像", "en" => "Create Reference Image", "ja" => "参照画像を作成", "ko" => "레퍼런스 이미지 만들기" },
                icon: "assets/icons/camera.svg",
            ) => app.add_reference_from_canvas()
            MenuItem(
                id: iamb_ref_import,
                label: tr! { "zh-Hans" => "导入参考图像…", "zh-Hant" => "匯入參考圖像…", "en" => "Import Reference Image…", "ja" => "参照画像を読み込み…", "ko" => "레퍼런스 이미지 가져오기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.ref_image_file,
                files: "picture",
            ) => draft.ref_pick_trigger.add(1)
            if app.plugins.has_menu_reference {
                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                    if item.target_menu == "reference" {
                        if item.plugin_id == "minecraft-bedrock-3d" && item.action_id == "import_model" {
                            MenuItem(
                                id: iamb_plg_ref_import_bedrock,
                                label: item.label,
                                pick: draft.plugin_bedrock_import_file,
                                files: ".json",
                            ) => draft.plugin_bedrock_import_trigger.add(1)
                        } else {
                            MenuItem(
                                id: iamb_plg_ref_item,
                                label: item.label,
                            ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                        }
                    }
                }
            }
            Divider
            MenuItem(
                id: iamb_pal_win,
                label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                icon: "assets/icons/palette.svg",
                enabled: app.features.palette_area,
            ) => windows.palette_window.open()
            MenuItem(
                id: iamb_pal_extract,
                label: tr! { "zh-Hans" => "取色当前画布生成调色盘…", "zh-Hant" => "取色目前畫布產生調色盤…", "en" => "Extract Palette from Canvas…", "ja" => "キャンバスからパレットを抽出…", "ko" => "현재 캔버스에서 팔레트 추출…" },
                icon: "assets/icons/tool_eyedropper.svg",
                enabled: app.features.palette_area,
            ) => app.extract_palette_from_canvas(8)
            MenuItem(
                id: iamb_pal_gradient,
                label: tr! { "zh-Hans" => "主色渐变调色盘", "zh-Hant" => "主色漸層調色盤", "en" => "Gradient Palette", "ja" => "グラデーションパレット", "ko" => "그라데이션 팔레트" },
                icon: "assets/icons/sparkles.svg",
                enabled: app.features.palette_area,
            ) => app.generate_gradient_palette()
            MenuItem(
                id: iamb_pal_import,
                label: tr! { "zh-Hans" => "导入调色盘…", "zh-Hant" => "匯入調色盤…", "en" => "Import Palette…", "ja" => "パレットを読み込み…", "ko" => "팔레트 가져오기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.palette_import_file,
                files: ".gpl .ase .aseprite .json",
                enabled: app.features.palette_area,
            ) => draft.palette_pick_trigger.add(1)
            MenuItem(
                id: iamb_pal_mgr,
                label: tr! { "zh-Hans" => "调色盘管理…", "zh-Hant" => "調色盤管理…", "en" => "Palette Manager…", "ja" => "パレット管理…", "ko" => "팔레트 관리…" },
                enabled: app.features.palette_area,
            ) => draft.palette_dialog_open.set(true)
            if app.plugins.has_menu_palette {
                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                    if item.target_menu == "palette" {
                        MenuItem(
                            id: iamb_plg_palette_item,
                            label: item.label,
                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                    }
                }
            }
            Divider
            MenuItem(
                id: iamb_cmd_pal,
                label: tr! { "zh-Hans" => "命令搜索…", "zh-Hant" => "命令搜尋…", "en" => "Command Search…", "ja" => "コマンド検索…", "ko" => "명령 검색…" },
                icon: "assets/icons/search.svg",
            ) => draft.command_palette_open.set(true)
            if app.plugins.has_menu_tools {
                Divider
                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                    if item.target_menu == "tools" {
                        MenuItem(
                            id: iamb_plg_tools_item,
                            label: item.label,
                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                    }
                }
            }
        }
    }
}

/// Top-left cascading main menu shown on phone (`compact`).
/// Mirrors the desktop `MenuBar` structure cleanly with native `Menu` controls.
#[component]
pub fn compact_main_menu_body(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Menu(
            id: touch_main_menu,
            label: tr! {
                "zh-Hans" => "菜单",
                "zh-Hant" => "選單",
                "en" => "Menu",
                "ja" => "メニュー",
                "ko" => "메뉴"
            },
            icon: "assets/icons/menu.svg",
            style: icon,
        ) {
            MenuItem(
                id: tm_new,
                label: tr! { "zh-Hans" => "新建画布…", "zh-Hant" => "新建畫布…", "en" => "New Canvas…", "ja" => "新規キャンバス…", "ko" => "새 캔버스…" },
                icon: "assets/icons/layer_new.svg",
            ) => app.open_dialog(DialogKind::NewCanvas)
            MenuItem(
                id: tm_new_from_clipboard,
                label: tr! { "zh-Hans" => "从剪贴板新建画布", "zh-Hant" => "從剪貼簿新建畫布", "en" => "New Canvas from Clipboard", "ja" => "クリップボードから新規作成", "ko" => "클립보드에서 새 캔버스" },
                icon: "assets/icons/paste.svg",
            ) => app.new_canvas_from_clipboard()
            MenuItem(
                id: tm_open,
                label: tr! { "zh-Hans" => "打开文件…", "zh-Hant" => "開啟檔案…", "en" => "Open File…", "ja" => "ファイルを開く…", "ko" => "파일 열기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.open_file,
                files: ".rin .psd .sai2 picture .svg .gpl .ase .aseprite",
            ) => draft.open_pick_trigger.add(1)
            MenuItem(
                id: tm_open_photo,
                label: tr! { "zh-Hans" => "从相册打开…", "zh-Hant" => "從相簿開啟…", "en" => "Open from Photos…", "ja" => "写真から開く…", "ko" => "사진에서 열기…" },
                icon: "assets/icons/camera.svg",
                pick: draft.open_file,
                files: "photo",
            ) => draft.open_pick_trigger.add(1)
            MenuItem(
                id: tm_recent,
                label: tr! { "zh-Hans" => "最近项目…", "zh-Hant" => "最近專案…", "en" => "Recent Projects…", "ja" => "最近使った項目…", "ko" => "최근 프로젝트…" },
                icon: "assets/icons/clock_history.svg",
            ) => app.open_dialog(DialogKind::RecentProjects)
            MenuItem(
                id: tm_autosave,
                label: tr! { "zh-Hans" => "自动保存管理…", "zh-Hant" => "自動儲存管理…", "en" => "Autosave Manager…", "ja" => "自動保存管理…", "ko" => "자동 저장 관리…" },
                icon: "assets/icons/archive.svg",
            ) => app.open_dialog(DialogKind::AutosaveManager)
            MenuItem(
                id: tm_save,
                label: tr! { "zh-Hans" => "保存工程 (.rin)", "zh-Hant" => "儲存專案 (.rin)", "en" => "Save Project (.rin)", "ja" => "プロジェクトを保存 (.rin)", "ko" => "프로젝트 저장 (.rin)" },
                icon: "assets/icons/save_disk.svg",
            ) => app.save_project()
            MenuItem(
                id: tm_export,
                label: tr! { "zh-Hans" => "导出作品…", "zh-Hant" => "匯出作品…", "en" => "Export Artwork…", "ja" => "書き出し…", "ko" => "내보내기…" },
                icon: "assets/icons/export.svg",
            ) => app.open_dialog(DialogKind::Export)
            MenuItem(
                id: tm_timelapse,
                label: tr! { "zh-Hans" => "作画过程…", "zh-Hant" => "作畫過程…", "en" => "Timelapse…", "ja" => "タイムラプス…", "ko" => "타임랩스…" },
                icon: "assets/icons/camera.svg",
            ) => app.open_timelapse_dialog()
            MenuItem(
                id: tm_batch,
                label: tr! { "zh-Hans" => "批处理…", "zh-Hant" => "批次處理…", "en" => "Batch…", "ja" => "バッチ…", "ko" => "일괄 처리…" },
                icon: "assets/icons/play.svg",
            ) => app.open_dialog(DialogKind::BatchProcess)
            MenuItem(
                id: tm_actions_panel,
                label: tr! { "zh-Hans" => "动作面板", "zh-Hant" => "動作面板", "en" => "Actions Panel", "ja" => "アクションパネル", "ko" => "액션 패널" },
                icon: "assets/icons/sliders.svg",
            ) => app.open_actions_panel()
            Divider
            MenuItem(
                id: tm_cut,
                enabled: !app.free_transform.active && !app.text_tool.session_active,
                label: tr! { "zh-Hans" => "剪切", "zh-Hant" => "剪下", "en" => "Cut", "ja" => "切り取り", "ko" => "잘라내기" },
                icon: "assets/icons/scissors.svg",
            ) => app.cut_selection()
            MenuItem(
                id: tm_copy,
                label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Copy", "ja" => "コピー", "ko" => "복사" },
                icon: "assets/icons/layer_duplicate.svg",
            ) => app.copy_selection()
            MenuItem(
                id: tm_paste,
                enabled: !app.free_transform.active && !app.text_tool.session_active,
                label: tr! { "zh-Hans" => "粘贴为新图层", "zh-Hant" => "貼上為新圖層", "en" => "Paste as New Layer", "ja" => "新規レイヤーに貼り付け", "ko" => "새 레이어로 붙여넣기" },
                icon: "assets/icons/paste.svg",
            ) => app.paste_as_new_layer()
            MenuItem(
                id: tm_transform,
                enabled: !app.free_transform.active && !app.text_tool.session_active,
                label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
            ) => app.begin_free_transform()
            MenuItem(
                id: tm_select_all,
                enabled: !app.free_transform.active && !app.text_tool.session_active,
                label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" },
            ) => app.select_all()
            MenuItem(
                id: tm_deselect,
                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" },
                enabled: !app.free_transform.active && app.selection.has_selection,
            ) => app.deselect()
            MenuItem(
                id: tm_invert_sel,
                label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択範囲を反転", "ko" => "선택 반전" },
                enabled: !app.free_transform.active && app.selection.has_selection,
            ) => app.invert_selection()
            MenuItem(
                id: tm_color_range_sel,
                label: tr! { "zh-Hans" => "色彩范围…", "zh-Hant" => "色彩範圍…", "en" => "Color Range…", "ja" => "色域指定…", "ko" => "색상 범위…" },
                enabled: !app.free_transform.active && !app.text_tool.session_active,
            ) => app.begin_color_range_selection()
            Divider
            MenuItem(
                id: tm_import_3d_glb,
                label: tr! { "zh-Hans" => "导入 3D 模型 (.glb)…", "zh-Hant" => "匯入 3D 模型 (.glb)…", "en" => "Import 3D Model (.glb)…", "ja" => "3Dモデルを読み込み (.glb)…", "ko" => "3D 모델 가져오기 (.glb)…" },
                icon: "assets/icons/folder.svg",
                pick: draft.scene3d_glb_file,
                files: ".glb",
            ) => draft.scene3d_glb_pick_trigger.add(1)
            MenuItem(
                id: tm_scene3d_persp,
                label: tr! { "zh-Hans" => "从 3D 图层生成透视尺", "zh-Hant" => "從 3D 圖層產生透視尺", "en" => "Perspective Ruler from 3D Layer", "ja" => "3Dレイヤーからパース定規を作成", "ko" => "3D 레이어에서 투시 자 생성" },
                icon: "assets/icons/perspective.svg",
                enabled: app.active_layer_is_3d && !app.active_scene3d.missing_asset,
            ) => app.scene3d_sync_perspective_guide()
            MenuItem(
                id: tm_scene3d_rast,
                label: tr! { "zh-Hans" => "栅格化 3D 图层", "zh-Hant" => "柵格化 3D 圖層", "en" => "Rasterize 3D Layer", "ja" => "3Dレイヤーをラスタライズ", "ko" => "3D 레이어 래스터화" },
                icon: "assets/icons/layer_rasterize.svg",
                enabled: app.active_layer_is_3d,
            ) => app.scene3d_rasterize_layer(app.selected_layer_id)
            Divider
            MenuItem(
                id: tm_image_size,
                label: tr! { "zh-Hans" => "图像大小…", "zh-Hant" => "圖像大小…", "en" => "Image Size…", "ja" => "画像解像度…", "ko" => "이미지 크기…" },
            ) => app.open_dialog(DialogKind::ImageSize)
            MenuItem(
                id: tm_canvas_size,
                label: tr! { "zh-Hans" => "画布大小…", "zh-Hant" => "畫布大小…", "en" => "Canvas Size…", "ja" => "キャンバスサイズ…", "ko" => "캔버스 크기…" },
            ) => app.open_dialog(DialogKind::CanvasSize)
            MenuItem(
                id: tm_flip_h,
                label: tr! { "zh-Hans" => "水平翻转画布", "zh-Hant" => "水平翻轉畫布", "en" => "Flip Horizontal", "ja" => "左右反転", "ko" => "가로 뒤집기" },
            ) => app.flip_canvas_horizontal()
            MenuItem(
                id: tm_rot_90,
                label: tr! { "zh-Hans" => "顺时针旋转 90°", "zh-Hant" => "順時針旋轉 90°", "en" => "Rotate 90° CW", "ja" => "時計回りに 90° 回転", "ko" => "시계 방향 90° 회전" },
            ) => app.rotate_canvas_90_cw()
            Divider
            MenuItem(
                id: tm_filters,
                label: tr! { "zh-Hans" => "滤镜与调色…", "zh-Hant" => "濾鏡與調色…", "en" => "Filters & Adjustments…", "ja" => "フィルター・色調補正…", "ko" => "필터 및 보정…" },
                icon: "assets/icons/sparkles.svg",
            ) => app.begin_filter(FilterKind::HueSaturation)
            MenuItem(
                id: tm_plugin_manager,
                label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" },
                icon: "assets/icons/plugin.svg",
                enabled: app.features.plugins,
            ) => app.open_dialog(DialogKind::PluginManager)
            MenuItem(
                id: tm_brush_lib,
                label: tr! { "zh-Hans" => "笔刷库管理…", "zh-Hant" => "筆刷庫管理…", "en" => "Brush Library…", "ja" => "ブラシライブラリ…", "ko" => "브러시 라이브러리…" },
                icon: "assets/icons/tool_pen.svg",
            ) => app.open_dialog(DialogKind::BrushLibrary)
            if app.plugins.has_menu_file || app.plugins.has_menu_edit || app.plugins.has_menu_image || app.plugins.has_menu_layer || app.plugins.has_menu_select || app.plugins.has_menu_filter || app.plugins.has_menu_text || app.plugins.has_menu_palette || app.plugins.has_menu_reference || app.plugins.has_menu_tools || app.plugins.has_menu_view || app.plugins.has_menu_workspace || app.plugins.has_menu_window {
                Divider
                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                    if item.plugin_id == "minecraft-bedrock-3d" && item.action_id == "import_model" {
                        MenuItem(
                            id: tm_plg_import_bedrock,
                            label: item.label,
                            pick: draft.plugin_bedrock_import_file,
                            files: ".json",
                        ) => draft.plugin_bedrock_import_trigger.add(1)
                    } else {
                        MenuItem(
                            id: tm_plg_menu_item,
                            label: item.label,
                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                    }
                }
            }
            Divider
            MenuItem(
                id: tm_pal_win,
                label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                icon: "assets/icons/palette.svg",
                enabled: app.features.palette_area,
            ) => windows.palette_window.open()
            MenuItem(
                id: tm_pal_extract,
                label: tr! { "zh-Hans" => "取色当前画布生成调色盘", "zh-Hant" => "取色目前畫布產生調色盤", "en" => "Extract Palette from Canvas", "ja" => "キャンバスからパレットを抽出", "ko" => "현재 캔버스에서 팔레트 추출" },
                icon: "assets/icons/tool_eyedropper.svg",
                enabled: app.features.palette_area,
            ) => app.extract_palette_from_canvas(8)
            MenuItem(
                id: tm_pal_gradient,
                label: tr! { "zh-Hans" => "主色渐变调色盘", "zh-Hant" => "主色漸層調色盤", "en" => "Gradient Palette", "ja" => "グラデーションパレット", "ko" => "그라데이션 팔레트" },
                icon: "assets/icons/sparkles.svg",
                enabled: app.features.palette_area,
            ) => app.generate_gradient_palette()
            MenuItem(
                id: tm_pal_import,
                label: tr! { "zh-Hans" => "导入调色盘…", "zh-Hant" => "匯入調色盤…", "en" => "Import Palette…", "ja" => "パレットを読み込み…", "ko" => "팔레트 가져오기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.palette_import_file,
                files: ".gpl .ase .aseprite .json",
                enabled: app.features.palette_area,
            ) => draft.palette_pick_trigger.add(1)
            MenuItem(
                id: tm_pal_mgr,
                label: tr! { "zh-Hans" => "调色盘管理…", "zh-Hant" => "調色盤管理…", "en" => "Palette Manager…", "ja" => "パレット管理…", "ko" => "팔레트 관리…" },
                enabled: app.features.palette_area,
            ) => draft.palette_dialog_open.set(true)
            Divider
            MenuItem(
                id: tm_ref_snap,
                label: tr! { "zh-Hans" => "创建参考图像", "zh-Hant" => "建立參考圖像", "en" => "Create Reference Image", "ja" => "参照画像を作成", "ko" => "레퍼런스 이미지 만들기" },
                icon: "assets/icons/camera.svg",
            ) => app.add_reference_from_canvas()
            MenuItem(
                id: tm_ref_import,
                label: tr! { "zh-Hans" => "导入参考图像…", "zh-Hant" => "匯入參考圖像…", "en" => "Import Reference Image…", "ja" => "参照画像を読み込み…", "ko" => "레퍼런스 이미지 가져오기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.ref_image_file,
                files: "picture",
            ) => draft.ref_pick_trigger.add(1)
            MenuItem(
                id: tm_ref_open,
                label: tr! { "zh-Hans" => "打开参考图像浮窗", "zh-Hant" => "開啟參考圖像浮動視窗", "en" => "Open Reference Window", "ja" => "参照画像ウィンドウを開く", "ko" => "레퍼런스 창 열기" },
            ) => windows.reference_window.open()
            Divider
            MenuItem(
                id: tm_cmd_palette,
                label: tr! { "zh-Hans" => "命令搜索…", "zh-Hant" => "命令搜尋…", "en" => "Command Search…", "ja" => "コマンド検索…", "ko" => "명령 검색…" },
                icon: "assets/icons/search.svg",
            ) => draft.command_palette_open.set(true)
            MenuItem(
                id: tm_prefs,
                label: tr! { "zh-Hans" => "偏好设置…", "zh-Hant" => "偏好設定…", "en" => "Preferences…", "ja" => "環境設定…", "ko" => "환경설정…" },
                icon: "assets/icons/settings.svg",
            ) => app.open_dialog(DialogKind::Preferences)
            MenuItem(
                id: tm_about,
                label: tr! { "zh-Hans" => "关于 MisaRin2", "zh-Hant" => "關於 MisaRin2", "en" => "About MisaRin2", "ja" => "MisaRin2 について", "ko" => "MisaRin2 정보" },
                icon: "assets/icons/info.svg",
            ) => app.open_dialog(DialogKind::About)
        }
    }
}

/// Full horizontal in-app menu bar rendered on iPad when no system menu bar is active (`!window.menu_bar`).
/// Automatically hides when entering iPadOS multi-window mode (`window.menu_bar == true`).
/// Uses native `Menu` controls (`style: icon` without an icon -> flat borderless text trigger)
/// aligned with MisaRin2's sharp monochrome darkroom aesthetic.
#[component(cached)]
pub fn in_app_menu_bar(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: tab_strip, height: 28) {
            ScrollView(axis: horizontal, indicators: hidden) {
                Row(gap: 2, padding_x: 6, padding_y: 0, height: 28, align: center) {
                    // 1. File
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_file,
                            label: tr! {
                                "zh-Hans" => "文件",
                                "zh-Hant" => "檔案",
                                "en" => "File",
                                "ja" => "ファイル",
                                "ko" => "파일"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_new,
                                label: tr! { "zh-Hans" => "新建画布…", "zh-Hant" => "新建畫布…", "en" => "New Canvas…", "ja" => "新規キャンバス…", "ko" => "새 캔버스…" },
                                icon: "assets/icons/layer_new.svg",
                            ) => app.open_dialog(DialogKind::NewCanvas)
                            MenuItem(
                                id: iamb_new_from_clipboard,
                                label: tr! { "zh-Hans" => "从剪贴板新建画布", "zh-Hant" => "從剪貼簿新建畫布", "en" => "New Canvas from Clipboard", "ja" => "クリップボードから新規作成", "ko" => "클립보드에서 새 캔버스" },
                                icon: "assets/icons/paste.svg",
                            ) => app.new_canvas_from_clipboard()
                            MenuItem(
                                id: iamb_open,
                                label: tr! { "zh-Hans" => "打开文件…", "zh-Hant" => "開啟檔案…", "en" => "Open File…", "ja" => "ファイルを開く…", "ko" => "파일 열기…" },
                                icon: "assets/icons/folder.svg",
                                pick: draft.open_file,
                                files: ".rin .psd .sai2 picture .svg .gpl .ase .aseprite",
                            ) => draft.open_pick_trigger.add(1)
                            MenuItem(
                                id: iamb_open_photo,
                                label: tr! { "zh-Hans" => "从相册打开…", "zh-Hant" => "從相簿開啟…", "en" => "Open from Photos…", "ja" => "写真から開く…", "ko" => "사진에서 열기…" },
                                icon: "assets/icons/camera.svg",
                                pick: draft.open_file,
                                files: "photo",
                            ) => draft.open_pick_trigger.add(1)
                            MenuItem(
                                id: iamb_recent,
                                label: tr! { "zh-Hans" => "最近项目…", "zh-Hant" => "最近專案…", "en" => "Recent Projects…", "ja" => "最近使った項目…", "ko" => "최근 프로젝트…" },
                                icon: "assets/icons/clock_history.svg",
                            ) => app.open_dialog(DialogKind::RecentProjects)
                            MenuItem(
                                id: iamb_autosave,
                                label: tr! { "zh-Hans" => "自动保存管理器…", "zh-Hant" => "自動儲存管理…", "en" => "Autosave Manager…", "ja" => "自動保存管理…", "ko" => "자동 저장 관리…" },
                                icon: "assets/icons/archive.svg",
                            ) => app.open_dialog(DialogKind::AutosaveManager)
                            Divider
                            MenuItem(
                                id: iamb_save,
                                label: tr! { "zh-Hans" => "保存工程 (.rin)", "zh-Hant" => "儲存專案 (.rin)", "en" => "Save (.rin)", "ja" => "保存 (.rin)", "ko" => "저장 (.rin)" },
                                icon: "assets/icons/save_disk.svg",
                            ) => app.save_project()
                            MenuItem(
                                id: iamb_save_as,
                                label: tr! { "zh-Hans" => "另存为 (.rin)…", "zh-Hant" => "另存新檔 (.rin)…", "en" => "Save As (.rin)…", "ja" => "別名で保存 (.rin)…", "ko" => "다른 이름으로 저장 (.rin)…" },
                                save: draft.save_project_path,
                                suggested_name: app.suggested_save_rin_name,
                            ) => app.save_project_as(draft.save_project_path)
                            MenuItem(
                                id: iamb_export,
                                label: tr! { "zh-Hans" => "导出作品…", "zh-Hant" => "匯出作品…", "en" => "Export Artwork…", "ja" => "書き出し…", "ko" => "내보내기…" },
                                icon: "assets/icons/export.svg",
                            ) => app.open_dialog(DialogKind::Export)
                            MenuItem(
                                id: iamb_timelapse,
                                label: tr! { "zh-Hans" => "作画过程…", "zh-Hant" => "作畫過程…", "en" => "Timelapse…", "ja" => "タイムラプス…", "ko" => "타임랩스…" },
                                icon: "assets/icons/camera.svg",
                            ) => app.open_timelapse_dialog()
                            MenuItem(
                                id: iamb_export_psd,
                                label: tr! { "zh-Hans" => "导出 PSD…", "zh-Hant" => "匯出 PSD…", "en" => "Export PSD…", "ja" => "PSD 書き出し…", "ko" => "PSD 내보내기…" },
                                save: draft.export_psd_path,
                                suggested_name: app.suggested_export_psd_name,
                            ) => app.export_psd(draft.export_psd_path)
                            MenuItem(
                                id: iamb_export_sai2,
                                label: tr! { "zh-Hans" => "导出 SAI2…", "zh-Hant" => "匯出 SAI2…", "en" => "Export SAI2…", "ja" => "SAI2 書き出し…", "ko" => "SAI2 내보내기…" },
                                save: draft.export_sai2_path,
                                suggested_name: app.suggested_export_sai2_name,
                            ) => app.export_sai2(draft.export_sai2_path)
                            Divider
                            MenuItem(
                                id: iamb_batch,
                                label: tr! { "zh-Hans" => "批处理…", "zh-Hant" => "批次處理…", "en" => "Batch…", "ja" => "バッチ…", "ko" => "일괄 처리…" },
                                icon: "assets/icons/play.svg",
                            ) => app.open_dialog(DialogKind::BatchProcess)
                            Divider
                            MenuItem(
                                id: iamb_close_tab,
                                label: tr! { "zh-Hans" => "关闭当前标签", "zh-Hant" => "關閉目前分頁", "en" => "Close Tab", "ja" => "タブを閉じる", "ko" => "탭 닫기" },
                            ) => app.close_tab(app.active_tab_id)
                            if app.plugins.has_menu_file {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "file" {
                                        MenuItem(
                                            id: iamb_plg_file_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 2. Edit
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_edit,
                            label: tr! {
                                "zh-Hans" => "编辑",
                                "zh-Hant" => "編輯",
                                "en" => "Edit",
                                "ja" => "編集",
                                "ko" => "편집"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_undo,
                                label: tr! { "zh-Hans" => "撤销", "zh-Hant" => "還原", "en" => "Undo", "ja" => "取り消す", "ko" => "실행 취소" },
                                icon: "assets/icons/undo.svg",
                                enabled: app.can_undo,
                            ) => app.undo()
                            MenuItem(
                                id: iamb_redo,
                                label: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直す", "ko" => "다시 실행" },
                                icon: "assets/icons/redo.svg",
                                enabled: app.can_redo,
                            ) => app.redo()
                            Divider
                            MenuItem(
                                id: iamb_cut,
                                label: tr! { "zh-Hans" => "剪切", "zh-Hant" => "剪下", "en" => "Cut", "ja" => "切り取り", "ko" => "잘라내기" },
                                icon: "assets/icons/scissors.svg",
                                enabled: !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.cut_selection()
                            MenuItem(
                                id: iamb_copy,
                                label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Copy", "ja" => "コピー", "ko" => "복사" },
                                icon: "assets/icons/layer_duplicate.svg",
                                enabled: !app.text_tool.session_active,
                            ) => app.copy_selection()
                            MenuItem(
                                id: iamb_paste,
                                label: tr! { "zh-Hans" => "粘贴为新图层", "zh-Hant" => "貼上為新圖層", "en" => "Paste as New Layer", "ja" => "新規レイヤーに貼り付け", "ko" => "새 레이어로 붙여넣기" },
                                icon: "assets/icons/paste.svg",
                                enabled: !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.paste_as_new_layer()
                            MenuItem(
                                id: iamb_del_sel,
                                label: tr! { "zh-Hans" => "删除选区像素", "zh-Hant" => "刪除選區像素", "en" => "Delete Selection Pixels", "ja" => "選択範囲を削除", "ko" => "선택 영역 삭제" },
                                enabled: app.selection.has_selection && !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.delete_selection_pixels()
                            Divider
                            MenuItem(
                                id: iamb_free_transform,
                                label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                                enabled: !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.begin_free_transform()
                            Divider
                            MenuItem(
                                id: iamb_edit_prefs,
                                label: tr! { "zh-Hans" => "偏好设置…", "zh-Hant" => "偏好設定…", "en" => "Preferences…", "ja" => "環境設定…", "ko" => "환경설정…" },
                                icon: "assets/icons/settings.svg",
                            ) => app.open_dialog(DialogKind::Preferences)
                            if app.plugins.has_menu_edit {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "edit" {
                                        MenuItem(
                                            id: iamb_plg_edit_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 3. Image
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_image,
                            label: tr! {
                                "zh-Hans" => "图像",
                                "zh-Hant" => "圖像",
                                "en" => "Image",
                                "ja" => "画像",
                                "ko" => "이미지"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_cvs_size,
                                label: tr! { "zh-Hans" => "画布大小…", "zh-Hant" => "畫布大小…", "en" => "Canvas Size…", "ja" => "キャンバスサイズ…", "ko" => "캔버스 크기…" },
                            ) => app.open_dialog(DialogKind::CanvasSize)
                            MenuItem(
                                id: iamb_img_size,
                                label: tr! { "zh-Hans" => "图像大小…", "zh-Hant" => "圖像大小…", "en" => "Image Size…", "ja" => "画像解像度…", "ko" => "이미지 크기…" },
                            ) => app.open_dialog(DialogKind::ImageSize)
                            Divider
                            MenuItem(
                                id: iamb_rot_90_cw,
                                label: tr! { "zh-Hans" => "顺时针旋转 90°", "zh-Hant" => "順時針旋轉 90°", "en" => "Rotate 90° CW", "ja" => "時計回りに 90° 回転", "ko" => "시계 방향 90° 회전" },
                            ) => app.rotate_canvas_90_cw()
                            MenuItem(
                                id: iamb_rot_90_ccw,
                                label: tr! { "zh-Hans" => "逆时针旋转 90°", "zh-Hant" => "逆時針旋轉 90°", "en" => "Rotate 90° CCW", "ja" => "反時計回りに 90° 回転", "ko" => "반시계 방향 90° 회전" },
                            ) => app.rotate_canvas_90_ccw()
                            MenuItem(
                                id: iamb_rot_180,
                                label: tr! { "zh-Hans" => "旋转 180°", "zh-Hant" => "旋轉 180°", "en" => "Rotate 180°", "ja" => "180° 回転", "ko" => "180° 회전" },
                            ) => app.rotate_canvas_180()
                            Divider
                            MenuItem(
                                id: iamb_flip_h,
                                label: tr! { "zh-Hans" => "水平翻转画布", "zh-Hant" => "水平翻轉畫布", "en" => "Flip Canvas Horizontal", "ja" => "キャンバスを左右反転", "ko" => "캔버스 가로 뒤집기" },
                            ) => app.flip_canvas_horizontal()
                            MenuItem(
                                id: iamb_flip_v,
                                label: tr! { "zh-Hans" => "垂直翻转画布", "zh-Hant" => "垂直翻轉畫布", "en" => "Flip Canvas Vertical", "ja" => "キャンバスを上下反転", "ko" => "캔버스 세로 뒤집기" },
                            ) => app.flip_canvas_vertical()
                            if app.plugins.has_menu_image {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "image" {
                                        MenuItem(
                                            id: iamb_plg_image_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 4. Layer
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_layer,
                            label: tr! {
                                "zh-Hans" => "图层",
                                "zh-Hant" => "圖層",
                                "en" => "Layer",
                                "ja" => "レイヤー",
                                "ko" => "레이어"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_add_layer,
                                label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" },
                                icon: "assets/icons/layer_new.svg",
                            ) => app.add_layer()
                            MenuItem(
                                id: iamb_dup_layer,
                                label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" },
                                icon: "assets/icons/layer_duplicate.svg",
                            ) => app.duplicate_selected_layers()
                            MenuItem(
                                id: iamb_merge_down,
                                label: tr! { "zh-Hans" => "合并图层", "zh-Hant" => "合併圖層", "en" => "Merge Layers", "ja" => "レイヤーを結合", "ko" => "레이어 병합" },
                                enabled: app.can_merge_selected_layers,
                            ) => app.merge_selected_layers()
                            MenuItem(
                                id: iamb_rast_txt,
                                label: tr! { "zh-Hans" => "栅格化文本图层", "zh-Hant" => "柵格化文字圖層", "en" => "Rasterize Text Layer", "ja" => "テキストレイヤーをラスタライズ", "ko" => "텍스트 레이어 래스터화" },
                            ) => app.rasterize_text_layer(app.selected_layer_id)
                            Divider
                            MenuItem(
                                id: iamb_select_all_layers,
                                label: tr! { "zh-Hans" => "全选图层", "zh-Hant" => "全選圖層", "en" => "Select All Layers", "ja" => "すべてのレイヤーを選択", "ko" => "모든 레이어 선택" },
                                enabled: app.layer_count > 1 && app.selected_layer_count < app.layer_count,
                            ) => app.select_all_layers()
                            MenuItem(
                                id: iamb_deselect_layers,
                                label: tr! { "zh-Hans" => "取消多选图层", "zh-Hant" => "取消多選圖層", "en" => "Deselect Multi-Selection", "ja" => "レイヤー複数選択を解除", "ko" => "레이어 다중 선택 해제" },
                                enabled: app.has_multi_layer_selection,
                            ) => app.deselect_multi_layers()
                            Divider
                            MenuItem(
                                id: iamb_import_3d_glb,
                                label: tr! { "zh-Hans" => "导入 3D 模型 (.glb)…", "zh-Hant" => "匯入 3D 模型 (.glb)…", "en" => "Import 3D Model (.glb)…", "ja" => "3Dモデルを読み込み (.glb)…", "ko" => "3D 모델 가져오기 (.glb)…" },
                                icon: "assets/icons/folder.svg",
                                pick: draft.scene3d_glb_file,
                                files: ".glb",
                            ) => draft.scene3d_glb_pick_trigger.add(1)
                            MenuItem(
                                id: iamb_scene3d_persp,
                                label: tr! { "zh-Hans" => "从 3D 图层生成透视尺", "zh-Hant" => "從 3D 圖層產生透視尺", "en" => "Perspective Ruler from 3D Layer", "ja" => "3Dレイヤーからパース定規を作成", "ko" => "3D 레이어에서 투시 자 생성" },
                                icon: "assets/icons/perspective.svg",
                                enabled: app.active_layer_is_3d && !app.active_scene3d.missing_asset,
                            ) => app.scene3d_sync_perspective_guide()
                            MenuItem(
                                id: iamb_scene3d_rast,
                                label: tr! { "zh-Hans" => "栅格化 3D 图层", "zh-Hant" => "柵格化 3D 圖層", "en" => "Rasterize 3D Layer", "ja" => "3Dレイヤーをラスタライズ", "ko" => "3D 레이어 래스터화" },
                                icon: "assets/icons/layer_rasterize.svg",
                                enabled: app.active_layer_is_3d,
                            ) => app.scene3d_rasterize_layer(app.selected_layer_id)
                            Divider
                            MenuItem(
                                id: iamb_fill_layer,
                                label: tr! { "zh-Hans" => "用前景色填充", "zh-Hant" => "以前景色填滿", "en" => "Fill with Primary Color", "ja" => "描画色で塗りつぶし", "ko" => "전경색으로 채우기" },
                            ) => app.fill_selected_layers()
                            MenuItem(
                                id: iamb_clear_layer,
                                label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "レイヤーを消去", "ko" => "레이어 지우기" },
                            ) => app.clear_selected_layers()
                            MenuItem(
                                id: iamb_del_layer,
                                label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "レイヤーを削除", "ko" => "레이어 삭제" },
                                enabled: app.can_delete_selected_layers,
                                role: destructive,
                            ) => app.delete_selected_layers()
                            Divider
                            MenuItem(
                                id: iamb_layer_clip,
                                label: tr! { "zh-Hans" => "剪贴蒙版", "zh-Hant" => "剪裁遮色片", "en" => "Clipping Mask", "ja" => "クリッピング", "ko" => "클리핑 마스크" },
                                checked: app.active_layer_clipping_mask,
                                enabled: app.has_active_layer,
                            ) => app.set_layer_clipping_mask(app.active_layer_id, !app.active_layer_clipping_mask)
                            MenuItem(
                                id: iamb_layer_alpha_lock,
                                label: tr! { "zh-Hans" => "透明锁定", "zh-Hant" => "透明像素鎖定", "en" => "Alpha Lock", "ja" => "透明ピクセルをロック", "ko" => "투명 픽셀 잠금" },
                                checked: app.active_layer_alpha_lock,
                                enabled: app.has_active_layer,
                            ) => app.set_layer_alpha_lock(app.active_layer_id, !app.active_layer_alpha_lock)
                            MenuItem(
                                id: iamb_layer_lock,
                                label: tr! { "zh-Hans" => "锁定图层", "zh-Hant" => "鎖定圖層", "en" => "Lock Layer", "ja" => "レイヤーをロック", "ko" => "레이어 잠금" },
                                checked: app.active_layer_locked,
                                enabled: app.has_active_layer,
                            ) => app.set_layer_locked(app.active_layer_id, !app.active_layer_locked)
                            if app.plugins.has_menu_layer {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "layer" {
                                        MenuItem(
                                            id: iamb_plg_layer_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 5. Select
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_select,
                            label: tr! {
                                "zh-Hans" => "选区",
                                "zh-Hant" => "選區",
                                "en" => "Select",
                                "ja" => "選択範囲",
                                "ko" => "선택"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_sel_all,
                                label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" },
                                enabled: !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.select_all()
                            MenuItem(
                                id: iamb_desel,
                                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択を解除", "ko" => "선택 해제" },
                                enabled: app.selection.has_selection && !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.deselect()
                            MenuItem(
                                id: iamb_inv_sel,
                                label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択範囲を反転", "ko" => "선택 반전" },
                                enabled: app.selection.has_selection && !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.invert_selection()
                            MenuItem(
                                id: iamb_sel_color_range,
                                label: tr! { "zh-Hans" => "色彩范围…", "zh-Hant" => "色彩範圍…", "en" => "Color Range…", "ja" => "色域指定…", "ko" => "색상 범위…" },
                                enabled: !app.text_tool.session_active && !app.free_transform.active,
                            ) => app.begin_color_range_selection()
                            Divider
                            MenuItem(
                                id: iamb_sel_del,
                                label: tr! { "zh-Hans" => "删除选区像素", "zh-Hant" => "刪除選區像素", "en" => "Delete Selection Pixels", "ja" => "選択範囲を削除", "ko" => "선택 영역 삭제" },
                                enabled: !app.free_transform.active && app.selection.has_selection && !app.text_tool.session_active,
                            ) => app.delete_selection_pixels()
                            if app.plugins.has_menu_select {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "select" {
                                        MenuItem(
                                            id: iamb_plg_select_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 6. Filter
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_filter,
                            label: tr! {
                                "zh-Hans" => "滤镜",
                                "zh-Hant" => "濾鏡",
                                "en" => "Filter",
                                "ja" => "フィルター",
                                "ko" => "필터"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(id: iamb_f_soften, label: tr! { "zh-Hans" => "边缘柔化…", "zh-Hant" => "邊緣柔化…", "en" => "Edge Softening…", "ja" => "エッジの滑らか化…", "ko" => "가장자리 부드럽게…" }) => app.begin_filter(FilterKind::EdgeSoftening)
                            MenuItem(id: iamb_f_narrow, label: tr! { "zh-Hans" => "线条收窄…", "zh-Hant" => "線條收窄…", "en" => "Line Narrow…", "ja" => "線幅修正(細く)…", "ko" => "선 가늘게…" }) => app.begin_filter(FilterKind::LineNarrow)
                            MenuItem(id: iamb_f_expand, label: tr! { "zh-Hans" => "填色扩展…", "zh-Hant" => "填色擴展…", "en" => "Fill Expand…", "ja" => "塗り拡張…", "ko" => "채우기 확장…" }) => app.begin_filter(FilterKind::FillExpand)
                            MenuItem(id: iamb_f_leak, label: tr! { "zh-Hans" => "去除漏色…", "zh-Hant" => "去除漏色…", "en" => "Leak Removal…", "ja" => "塗り残し除去…", "ko" => "빈틈 채우기…" }) => app.begin_filter(FilterKind::LeakRemoval)
                            MenuItem(id: iamb_f_blur, label: tr! { "zh-Hans" => "高斯模糊…", "zh-Hant" => "高斯模糊…", "en" => "Gaussian Blur…", "ja" => "ガウスぼかし…", "ko" => "가우시안 블러…" }) => app.begin_filter(FilterKind::GaussianBlur)
                            Divider
                            MenuItem(id: iamb_f_hsl, label: tr! { "zh-Hans" => "色相/饱和度…", "zh-Hant" => "色相/飽和度…", "en" => "Hue / Saturation…", "ja" => "色相・彩度…", "ko" => "색조/채도…" }) => app.begin_filter(FilterKind::HueSaturation)
                            MenuItem(id: iamb_f_bc, label: tr! { "zh-Hans" => "亮度/对比度…", "zh-Hant" => "亮度/對比度…", "en" => "Brightness / Contrast…", "ja" => "明るさ・コントラスト…", "ko" => "밝기/대비…" }) => app.begin_filter(FilterKind::BrightnessContrast)
                            MenuItem(id: iamb_f_cr, label: tr! { "zh-Hans" => "色彩范围减色…", "zh-Hant" => "色彩範圍減色…", "en" => "Color Range…", "ja" => "減色…", "ko" => "색상 범위 축소…" }) => app.begin_filter(FilterKind::ColorRange)
                            MenuItem(id: iamb_f_bw, label: tr! { "zh-Hans" => "黑白调整…", "zh-Hant" => "黑白調整…", "en" => "Black & White…", "ja" => "白黒調整…", "ko" => "흑백 조정…" }) => app.begin_filter(FilterKind::BlackWhite)
                            MenuItem(id: iamb_f_bin, label: tr! { "zh-Hans" => "二值化…", "zh-Hant" => "二值化…", "en" => "Binarize…", "ja" => "二値化…", "ko" => "이진화…" }) => app.begin_filter(FilterKind::Binarize)
                            MenuItem(id: iamb_f_scan, label: tr! { "zh-Hans" => "提取线稿（扫描纸绘）…", "zh-Hant" => "擷取線稿（掃描紙繪）…", "en" => "Extract Line Art (Scan Paper)…", "ja" => "線画抽出（紙スキャン）…", "ko" => "선화 추출 (스캔 종이)…" }) => app.begin_filter(FilterKind::ScanPaperDrawing)
                            MenuItem(id: iamb_f_inv, label: tr! { "zh-Hans" => "颜色反相", "zh-Hant" => "顏色反相", "en" => "Invert Colors", "ja" => "階調の反転", "ko" => "색상 반전" }) => app.apply_invert_immediately()
                            if app.plugins.has_menu_filter {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "filter" {
                                        MenuItem(
                                            id: iamb_plg_filter_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 7. Tools
                    Row(padding_x: 6, height: 24, align: center) {
                        iamb_tools_menu(app: app, windows: windows)
                    }

                    // 8. Plugins (matches desktop MenuBar top-level Plugins menu)
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_plugins,
                            label: tr! {
                                "zh-Hans" => "插件",
                                "zh-Hant" => "外掛",
                                "en" => "Plugins",
                                "ja" => "プラグイン",
                                "ko" => "플러그인"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_plugins_mgr,
                                label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" },
                                enabled: app.features.plugins,
                            ) => app.open_dialog(DialogKind::PluginManager)
                        }
                    }

                    // 9. View
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_view,
                            label: tr! {
                                "zh-Hans" => "视图",
                                "zh-Hant" => "檢視",
                                "en" => "View",
                                "ja" => "表示",
                                "ko" => "보기"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_zoom_in,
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
                            MenuItem(
                                id: iamb_zoom_out,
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
                            MenuItem(
                                id: iamb_actual_px,
                                label: tr! { "zh-Hans" => "实际像素 (100%)", "zh-Hant" => "實際像素 (100%)", "en" => "Actual Pixels (100%)", "ja" => "ピクセル等倍 (100%)", "ko" => "실제 픽셀 (100%)" },
                            ) => app.set_view_zoom(1.0)
                            MenuItem(
                                id: iamb_reset_view,
                                label: tr! { "zh-Hans" => "重置视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示をリセット", "ko" => "보기 초기화" },
                            ) => app.reset_view()
                            Divider
                            MenuItem(
                                id: iamb_pixel_grid,
                                label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Pixel Grid", "ja" => "ピクセルグリッド", "ko" => "픽셀 격자" },
                                checked: app.view.pixel_grid_visible,
                            ) => app.toggle_pixel_grid()
                            MenuItem(
                                id: iamb_mirror,
                                label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror Preview", "ja" => "左右反転表示", "ko" => "좌우 반전 보기" },
                                checked: app.view.mirror_preview,
                            ) => app.toggle_mirror_preview()
                            MenuItem(
                                id: iamb_bw_proof,
                                label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "Black & White Proof", "ja" => "グレースケール校正", "ko" => "흑백 교정" },
                                checked: app.view.black_white_preview,
                            ) => app.toggle_black_white_preview()
                            MenuItem(
                                id: iamb_tile,
                                label: tr! { "zh-Hans" => "无缝平铺预览", "zh-Hant" => "無縫平鋪預覽", "en" => "Tile Preview", "ja" => "タイリング表示", "ko" => "타일 미리보기" },
                                checked: app.view.tile_preview,
                            ) => app.toggle_tile_preview()
                            Divider
                            MenuItem(
                                id: iamb_p_off,
                                label: tr! { "zh-Hans" => "透视辅助线：关闭", "zh-Hant" => "透視輔助線：關閉", "en" => "Perspective Ruler: Off", "ja" => "パース定規：オフ", "ko" => "투시 자: 끄기" },
                                checked: app.perspective.mode == PerspectiveMode::Off,
                            ) => app.set_perspective_mode(PerspectiveMode::Off)
                            MenuItem(
                                id: iamb_p_1,
                                label: tr! { "zh-Hans" => "透视辅助线：一点透视", "zh-Hant" => "透視輔助線：一點透視", "en" => "Perspective Ruler: 1-Point", "ja" => "パース定規：1点透視", "ko" => "투시 자: 1점 투시" },
                                checked: app.perspective.mode == PerspectiveMode::OnePoint,
                            ) => app.set_perspective_mode(PerspectiveMode::OnePoint)
                            MenuItem(
                                id: iamb_p_2,
                                label: tr! { "zh-Hans" => "透视辅助线：两点透视", "zh-Hant" => "透視輔助線：兩點透視", "en" => "Perspective Ruler: 2-Point", "ja" => "パース定規：2点透視", "ko" => "투시 자: 2점 투시" },
                                checked: app.perspective.mode == PerspectiveMode::TwoPoint,
                            ) => app.set_perspective_mode(PerspectiveMode::TwoPoint)
                            MenuItem(
                                id: iamb_p_3,
                                label: tr! { "zh-Hans" => "透视辅助线：三点透视", "zh-Hant" => "透視輔助線：三點透視", "en" => "Perspective Ruler: 3-Point", "ja" => "パース定規：3点透視", "ko" => "투시 자: 3점 투시" },
                                checked: app.perspective.mode == PerspectiveMode::ThreePoint,
                            ) => app.set_perspective_mode(PerspectiveMode::ThreePoint)
                            Divider
                            MenuItem(
                                id: iamb_perf_hud,
                                label: tr! { "zh-Hans" => "性能与延迟浮层", "zh-Hant" => "效能與延遲浮層", "en" => "Performance HUD", "ja" => "パフォーマンス表示", "ko" => "성능 오버레이" },
                                checked: app.canvas_controls.perf_overlay_enabled,
                            ) => app.set_perf_overlay(!app.canvas_controls.perf_overlay_enabled)
                            if app.plugins.has_menu_view {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "view" {
                                        MenuItem(
                                            id: iamb_plg_view_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 9. Workspace
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_workspace,
                            label: tr! {
                                "zh-Hans" => "工作区",
                                "zh-Hant" => "工作區",
                                "en" => "Workspace",
                                "ja" => "ワークスペース",
                                "ko" => "작업 공간"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_ws_flt,
                                label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                                checked: app.panels.layout == WorkspaceLayout::Floating,
                            ) => app.set_workspace_layout(WorkspaceLayout::Floating)
                            MenuItem(
                                id: iamb_ws_sai,
                                label: tr! { "zh-Hans" => "SAI2 布局", "zh-Hant" => "SAI2 版面", "en" => "SAI2 Layout", "ja" => "SAI2 レイアウト", "ko" => "SAI2 레이아웃" },
                                checked: app.panels.layout == WorkspaceLayout::Sai2,
                            ) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                            MenuItem(
                                id: iamb_ws_csp,
                                label: tr! { "zh-Hans" => "CSP 布局", "zh-Hant" => "CSP 版面", "en" => "CSP Layout", "ja" => "CSP レイアウト", "ko" => "CSP 레이아웃" },
                                checked: app.panels.layout == WorkspaceLayout::Csp,
                            ) => app.set_workspace_layout(WorkspaceLayout::Csp)
                            Divider
                            MenuItem(
                                id: iamb_p_left,
                                label: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Tool Rail", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                                checked: app.panels.left_panel_open,
                            ) => app.toggle_panel("left")
                            MenuItem(
                                id: iamb_p_right,
                                label: tr! { "zh-Hans" => "右侧面板", "zh-Hant" => "右側面板", "en" => "Right Inspector Dock", "ja" => "右インスペクタ", "ko" => "오른쪽 패널" },
                                checked: app.panels.right_panel_open,
                            ) => app.toggle_panel("right")
                            MenuItem(
                                id: iamb_p_nav,
                                label: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                                checked: app.panels.navigator_open,
                            ) => app.toggle_panel("navigator")
                            if app.plugins.has_menu_workspace || app.plugins.has_menu_window {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "workspace" || item.target_menu == "window" {
                                        MenuItem(
                                            id: iamb_plg_workspace_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }

                    // 10. Help / About
                    Row(padding_x: 6, height: 24, align: center) {
                        Menu(
                            id: iamb_help,
                            label: tr! {
                                "zh-Hans" => "帮助",
                                "zh-Hant" => "說明",
                                "en" => "Help",
                                "ja" => "ヘルプ",
                                "ko" => "도움말"
                            },
                            style: icon,
                            height: 24,
                        ) {
                            MenuItem(
                                id: iamb_help_prefs,
                                label: tr! { "zh-Hans" => "偏好设置…", "zh-Hant" => "偏好設定…", "en" => "Preferences…", "ja" => "環境設定…", "ko" => "환경설정…" },
                                icon: "assets/icons/settings.svg",
                            ) => app.open_dialog(DialogKind::Preferences)
                            Divider
                            MenuItem(
                                id: iamb_about,
                                label: tr! { "zh-Hans" => "关于 MisaRin2", "zh-Hant" => "關於 MisaRin2", "en" => "About MisaRin2", "ja" => "MisaRin2 について", "ko" => "MisaRin2 정보" },
                                icon: "assets/icons/info.svg",
                            ) => app.open_dialog(DialogKind::About)
                        }
                    }
                }
            }
        }
    }
}

/// Top-left cascading main menu shown on phone (`compact`).
/// Mirrors the desktop `MenuBar` structure cleanly with native `Menu` controls.
#[component]
pub fn compact_main_menu(app: misarin::Client, windows: AppWindows) -> impl View {
    ui! {
        compact_main_menu_body(app: app, windows: windows)
    }
}

/// Single search-result row inside the Command Palette modal.
#[component]
fn command_palette_result_content(item: CommandPaletteEntry) -> impl View {
    ui! {
        Row(gap: 8, padding_x: 6, align: center) {
            Text(content: item.title, style: body, lines: 1)
            Spacer
            if item.shortcut != "" {
                Text(content: item.shortcut, style: code, emphasis: secondary, lines: 1)
            }
            Text(content: item.category, style: caption, emphasis: secondary, lines: 1)
        }
    }
}

#[component]
fn command_palette_result_row(
    app: misarin::Client,
    item: CommandPaletteEntry,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        if item.special_kind == "pick_3d_glb" {
            Button(
                id: cp_sr_pick_3d,
                label: item.title,
                width: fill,
                height: 36,
                pick: draft.scene3d_glb_file,
                files: ".glb",
                variant: sharp_btn,
            ) {
                command_palette_result_content(item: item)
            } => draft.scene3d_glb_pick_trigger.add(1)
        } else if item.special_kind == "pick_palette" {
            Button(
                id: cp_sr_pick_pal,
                label: item.title,
                width: fill,
                height: 36,
                pick: draft.palette_import_file,
                files: ".gpl .ase .aseprite .json",
                variant: sharp_btn,
            ) {
                command_palette_result_content(item: item)
            } => draft.palette_pick_trigger.add(1)
        } else if item.special_kind == "pick_ref_image" {
            Button(
                id: cp_sr_pick_ref,
                label: item.title,
                width: fill,
                height: 36,
                pick: draft.ref_image_file,
                files: "picture",
                variant: sharp_btn,
            ) {
                command_palette_result_content(item: item)
            } => draft.ref_pick_trigger.add(1)
        } else if item.special_kind == "pick_plugin_bedrock" {
            Button(
                id: cp_sr_pick_bedrock,
                label: item.title,
                width: fill,
                height: 36,
                pick: draft.plugin_bedrock_import_file,
                files: ".json",
                variant: sharp_btn,
            ) {
                command_palette_result_content(item: item)
            } => draft.plugin_bedrock_import_trigger.add(1)
        } else if item.special_kind == "open_palette_manager" {
            Button(
                id: cp_sr_open_pal_mgr,
                label: item.title,
                width: fill,
                height: 36,
                variant: sharp_btn,
            ) {
                command_palette_result_content(item: item)
            } => draft.palette_dialog_open.set(true)
        } else {
            Button(
                id: cp_sr_exec,
                label: item.title,
                width: fill,
                height: 36,
                enabled: item.enabled,
                variant: sharp_btn,
            ) {
                command_palette_result_content(item: item)
            } => app.execute_command_palette_item(item.id)
        }
    }
}

/// Phone & tablet Command Palette modal exposing every major menu command,
/// filter, geometry transform, workspace layout, and 3D studio.
#[component]
pub fn command_palette_modal(
    app: misarin::Client,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 520, height: 540) {
            Stack(variant: modal_surface) {
            Column(gap: 10, padding: 16) {
                Text(
                    content: tr! {
                        "zh-Hans" => "命令面板",
                        "zh-Hant" => "命令面板",
                        "en" => "Command Palette",
                        "ja" => "コマンドパレット",
                        "ko" => "명령 팔레트"
                    },
                    style: headline,
                )

                Row(gap: 6, align: center) {
                    TextInput(
                        id: cp_query,
                        label: tr! { "zh-Hans" => "搜索命令", "zh-Hant" => "搜尋命令", "en" => "Search commands", "ja" => "コマンドを検索", "ko" => "명령 검색" },
                        label_hidden: true,
                        value: draft.command_query,
                        prompt: tr! {
                            "zh-Hans" => "搜索命令、滤镜、工具或快捷键…",
                            "zh-Hant" => "搜尋命令、濾鏡、工具或快捷鍵…",
                            "en" => "Search commands, filters, tools, or shortcuts…",
                            "ja" => "コマンド・フィルター・ツール・ショートカットを検索…",
                            "ko" => "명령, 필터, 도구 또는 단축키 검색…"
                        },
                    )
                    if draft.command_query != "" {
                        Button(
                            id: cp_query_clear,
                            label: tr! {
                                "zh-Hans" => "清除",
                                "zh-Hant" => "清除",
                                "en" => "Clear",
                                "ja" => "クリア",
                                "ko" => "지우기"
                            },
                            height: 28,
                            variant: sharp_micro,
                        ) => draft.command_query.set("")
                    }
                }

                if draft.command_query == "" {
                    Picker(
                        id: cp_cat,
                        label: tr! { "zh-Hans" => "分类", "zh-Hant" => "分類", "en" => "Category", "ja" => "カテゴリ", "ko" => "카테고리" },
                        value: draft.command_category,
                        style: segmented,
                        label_hidden: true,
                    )
                }

                Divider

                ScrollView {
                    if draft.command_query != "" {
                        Query(
                            id: cp_search_results,
                            query: app.search_commands(draft.command_query),
                            loading: tr! { "zh-Hans" => "正在搜索命令…", "zh-Hant" => "正在搜尋命令…", "en" => "Searching commands…", "ja" => "コマンドを検索中…", "ko" => "명령 검색 중…" },
                            empty: tr! { "zh-Hans" => "未找到匹配的命令", "zh-Hant" => "找不到相符的命令", "en" => "No matching commands", "ja" => "一致するコマンドがありません", "ko" => "일치하는 명령이 없습니다" },
                            failed: tr! { "zh-Hans" => "命令搜索失败", "zh-Hant" => "命令搜尋失敗", "en" => "Command search failed", "ja" => "コマンド検索に失敗しました", "ko" => "명령 검색 실패" },
                            icon: "assets/icons/search.svg",
                        ) |items| {
                            Column(gap: 6) {
                                ForEach(items: items, key: id) |item| {
                                    command_palette_result_row(app: app, item: item)
                                }
                            }
                        }
                    } else {
                    Column(gap: 6) {
                        if draft.command_category == CommandCategory::All || draft.command_category == CommandCategory::FileImage {
                            Section(title: tr! { "zh-Hans" => "文件与图像", "zh-Hant" => "檔案與圖像", "en" => "File & Image", "ja" => "ファイル・画像", "ko" => "파일 및 이미지" }) {
                                Flow(gap: 6) {
                                    Button(id: cp_new, label: tr! { "zh-Hans" => "新建画布", "zh-Hant" => "新建畫布", "en" => "New Canvas", "ja" => "新規キャンバス", "ko" => "새 캔버스" }, variant: sharp_btn) => app.execute_command_palette_item("file.new_canvas")
                                    Button(id: cp_new_from_clipboard, label: tr! { "zh-Hans" => "从剪贴板新建画布", "zh-Hant" => "從剪貼簿新建畫布", "en" => "New from Clipboard", "ja" => "クリップボードから新規作成", "ko" => "클립보드에서 새 캔버스" }, variant: sharp_btn) => app.execute_command_palette_item("file.new_from_clipboard")
                                    Button(id: cp_save, label: tr! { "zh-Hans" => "保存 .rin", "zh-Hant" => "儲存 .rin", "en" => "Save .rin", "ja" => ".rin 保存", "ko" => ".rin 저장" }, variant: sharp_btn) => app.execute_command_palette_item("file.save")
                                    Button(id: cp_export, label: tr! { "zh-Hans" => "导出作品", "zh-Hant" => "匯出作品", "en" => "Export", "ja" => "書き出し", "ko" => "내보내기" }, variant: sharp_btn) => app.execute_command_palette_item("file.export")
                                    Button(id: cp_actions, label: tr! { "zh-Hans" => "动作面板", "zh-Hant" => "動作面板", "en" => "Actions Panel", "ja" => "アクションパネル", "ko" => "액션 패널" }, variant: sharp_btn) => app.execute_command_palette_item("file.actions_panel")
                                    Button(id: cp_batch, label: tr! { "zh-Hans" => "批处理…", "zh-Hant" => "批次處理…", "en" => "Batch…", "ja" => "バッチ…", "ko" => "일괄 처리…" }, variant: sharp_btn) => app.execute_command_palette_item("file.batch_process")
                                    Button(id: cp_img_size, label: tr! { "zh-Hans" => "图像大小", "zh-Hant" => "圖像大小", "en" => "Image Size", "ja" => "画像解像度", "ko" => "이미지 크기" }, variant: sharp_btn) => app.execute_command_palette_item("image.size")
                                    Button(id: cp_cvs_size, label: tr! { "zh-Hans" => "画布大小", "zh-Hant" => "畫布大小", "en" => "Canvas Size", "ja" => "キャンバスサイズ", "ko" => "캔버스 크기" }, variant: sharp_btn) => app.execute_command_palette_item("image.canvas_size")
                                    Button(id: cp_rot_cw, label: tr! { "zh-Hans" => "旋转 90° CW", "zh-Hant" => "旋轉 90° CW", "en" => "Rotate 90° CW", "ja" => "90° 右回転", "ko" => "90° 시계 회전" }, variant: sharp_btn) => app.execute_command_palette_item("image.rotate_cw")
                                    Button(id: cp_rot_ccw, label: tr! { "zh-Hans" => "旋转 90° CCW", "zh-Hant" => "旋轉 90° CCW", "en" => "Rotate 90° CCW", "ja" => "90° 左回転", "ko" => "90° 반시계 회전" }, variant: sharp_btn) => app.execute_command_palette_item("image.rotate_ccw")
                                    Button(id: cp_rot_180, label: tr! { "zh-Hans" => "旋转 180°", "zh-Hant" => "旋轉 180°", "en" => "Rotate 180°", "ja" => "180° 回転", "ko" => "180° 회전" }, variant: sharp_btn) => app.execute_command_palette_item("image.rotate_180")
                                    Button(id: cp_flip_h, label: tr! { "zh-Hans" => "水平翻转", "zh-Hant" => "水平翻轉", "en" => "Flip H", "ja" => "左右反転", "ko" => "가로 뒤집기" }, variant: sharp_btn) => app.execute_command_palette_item("image.flip_h")
                                    Button(id: cp_flip_v, label: tr! { "zh-Hans" => "垂直翻转", "zh-Hant" => "垂直翻轉", "en" => "Flip V", "ja" => "上下反転", "ko" => "세로 뒤집기" }, variant: sharp_btn) => app.execute_command_palette_item("image.flip_v")
                                    if app.features.plugins && (app.plugins.has_menu_file || app.plugins.has_menu_image) {
                                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                            if item.target_menu == "file" || item.target_menu == "image" {
                                                Button(
                                                    id: cp_plg_file_item,
                                                    label: item.label,
                                                    variant: sharp_btn,
                                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if draft.command_category == CommandCategory::All || draft.command_category == CommandCategory::LayerSelect {
                            Section(title: tr! { "zh-Hans" => "图层与选区", "zh-Hant" => "圖層與選區", "en" => "Layer & Selection", "ja" => "レイヤー・選択", "ko" => "레이어 및 선택" }) {
                                Flow(gap: 6) {
                                    Button(id: cp_add_layer, label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" }, variant: sharp_btn) => app.execute_command_palette_item("layer.add")
                                    Button(id: cp_dup_layer, label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" }, variant: sharp_btn) => app.execute_command_palette_item("layer.duplicate")
                                    Button(id: cp_merge_down, label: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, variant: sharp_btn) => app.execute_command_palette_item("layer.merge_down")
                                    Button(id: cp_fill_layer, label: tr! { "zh-Hans" => "前景色填充", "zh-Hant" => "前景色填滿", "en" => "Fill Primary", "ja" => "描画色で塗る", "ko" => "전경색 채우기" }, variant: sharp_btn) => app.execute_command_palette_item("layer.fill")
                                    Button(id: cp_clear_layer, label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "レイヤー消去", "ko" => "레이어 지우기" }, variant: sharp_btn) => app.execute_command_palette_item("layer.clear")
                                    Button(id: cp_import_3d_glb, label: tr! { "zh-Hans" => "导入 3D 模型 (.glb)…", "zh-Hant" => "匯入 3D 模型 (.glb)…", "en" => "Import 3D Model (.glb)…", "ja" => "3Dモデル読込 (.glb)…", "ko" => "3D 모델 가져오기 (.glb)…" }, pick: draft.scene3d_glb_file, files: ".glb", variant: sharp_btn) => draft.scene3d_glb_pick_trigger.add(1)
                                    Button(id: cp_scene3d_persp, label: tr! { "zh-Hans" => "从 3D 图层生成透视尺", "zh-Hant" => "從 3D 圖層產生透視尺", "en" => "Perspective from 3D", "ja" => "3Dからパース定規", "ko" => "3D에서 투시 자 생성" }, enabled: app.active_layer_is_3d && !app.active_scene3d.missing_asset, variant: sharp_btn) => app.execute_command_palette_item("layer.scene3d_persp")
                                    Button(id: cp_scene3d_rast, label: tr! { "zh-Hans" => "栅格化 3D 图层", "zh-Hant" => "柵格化 3D 圖層", "en" => "Rasterize 3D Layer", "ja" => "3Dレイヤーをラスタライズ", "ko" => "3D 레이어 래스터화" }, enabled: app.active_layer_is_3d, variant: sharp_btn) => app.execute_command_palette_item("layer.scene3d_rasterize")
                                    Button(id: cp_ft, label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" }, variant: sharp_btn) => app.execute_command_palette_item("edit.free_transform")
                                    Button(id: cp_sel_all, label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" }, variant: sharp_btn) => app.execute_command_palette_item("select.all")
                                    Button(id: cp_desel, label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" }, variant: sharp_btn) => app.execute_command_palette_item("select.deselect")
                                    Button(id: cp_inv_sel, label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択反転", "ko" => "선택 반전" }, variant: sharp_btn) => app.execute_command_palette_item("select.invert")
                                    Button(id: cp_color_range_sel, label: tr! { "zh-Hans" => "色彩范围…", "zh-Hant" => "色彩範圍…", "en" => "Color Range…", "ja" => "色域指定…", "ko" => "색상 범위…" }, variant: sharp_btn) => app.execute_command_palette_item("select.color_range")
                                    Button(id: cp_del_sel, label: tr! { "zh-Hans" => "删除选区像素", "zh-Hant" => "刪除選區像素", "en" => "Delete Selection", "ja" => "選択範囲を削除", "ko" => "선택 삭제" }, variant: sharp_btn) => app.execute_command_palette_item("select.delete_pixels")
                                    if app.features.plugins && (app.plugins.has_menu_edit || app.plugins.has_menu_layer || app.plugins.has_menu_select || app.plugins.has_menu_text) {
                                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                            if item.target_menu == "edit" || item.target_menu == "layer" || item.target_menu == "select" || item.target_menu == "text" {
                                                Button(
                                                    id: cp_plg_layer_item,
                                                    label: item.label,
                                                    variant: sharp_btn,
                                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if draft.command_category == CommandCategory::All || draft.command_category == CommandCategory::Filters {
                            Section(title: tr! { "zh-Hans" => "滤镜与赛璐璐算法", "zh-Hant" => "濾鏡與賽璐璐演算法", "en" => "Filters & Cel Algorithms", "ja" => "フィルター・セル処理", "ko" => "필터 및 셀 알고리즘" }) {
                                Flow(gap: 6) {
                                    Button(id: cp_f_soften, label: tr! { "zh-Hans" => "边缘柔化", "zh-Hant" => "邊緣柔化", "en" => "Edge Softening", "ja" => "エッジの滑らか化", "ko" => "가장자리 부드럽게" }, variant: sharp_btn) => app.execute_command_palette_item("filter.edge_softening")
                                    Button(id: cp_f_narrow, label: tr! { "zh-Hans" => "线条收窄", "zh-Hant" => "線條收窄", "en" => "Line Narrow", "ja" => "線幅修正(細く)", "ko" => "선 가늘게" }, variant: sharp_btn) => app.execute_command_palette_item("filter.line_narrow")
                                    Button(id: cp_f_expand, label: tr! { "zh-Hans" => "填色扩展", "zh-Hant" => "填色擴展", "en" => "Fill Expand", "ja" => "塗り拡張", "ko" => "채우기 확장" }, variant: sharp_btn) => app.execute_command_palette_item("filter.fill_expand")
                                    Button(id: cp_f_blur, label: tr! { "zh-Hans" => "高斯模糊", "zh-Hant" => "高斯模糊", "en" => "Gaussian Blur", "ja" => "ガウスぼかし", "ko" => "가우시안 블러" }, variant: sharp_btn) => app.execute_command_palette_item("filter.gaussian_blur")
                                    Button(id: cp_f_leak, label: tr! { "zh-Hans" => "去除漏色", "zh-Hant" => "去除漏色", "en" => "Leak Removal", "ja" => "塗り残し除去", "ko" => "빈틈 채우기" }, variant: sharp_btn) => app.execute_command_palette_item("filter.leak_removal")
                                    Button(id: cp_f_hsl, label: tr! { "zh-Hans" => "色相/饱和度", "zh-Hant" => "色相/飽和度", "en" => "Hue / Saturation", "ja" => "色相・彩度", "ko" => "색조/채도" }, variant: sharp_btn) => app.execute_command_palette_item("filter.hue_saturation")
                                    Button(id: cp_f_bc, label: tr! { "zh-Hans" => "亮度/对比度", "zh-Hant" => "亮度/對比度", "en" => "Brightness / Contrast", "ja" => "明るさ・コントラスト", "ko" => "밝기/대비" }, variant: sharp_btn) => app.execute_command_palette_item("filter.brightness_contrast")
                                    Button(id: cp_f_cr, label: tr! { "zh-Hans" => "色彩范围减色", "zh-Hant" => "色彩範圍減色", "en" => "Color Range", "ja" => "減色", "ko" => "색상 범위 축소" }, variant: sharp_btn) => app.execute_command_palette_item("filter.color_range")
                                    Button(id: cp_f_bw, label: tr! { "zh-Hans" => "黑白调整", "zh-Hant" => "黑白調整", "en" => "Black & White", "ja" => "白黒調整", "ko" => "흑백 조정" }, variant: sharp_btn) => app.execute_command_palette_item("filter.black_white")
                                    Button(id: cp_f_bin, label: tr! { "zh-Hans" => "二值化", "zh-Hant" => "二值化", "en" => "Binarize", "ja" => "二値化", "ko" => "이진화" }, variant: sharp_btn) => app.execute_command_palette_item("filter.binarize")
                                    Button(id: cp_f_scan, label: tr! { "zh-Hans" => "提取线稿（扫描纸绘）", "zh-Hant" => "擷取線稿（掃描紙繪）", "en" => "Extract Line Art (Scan Paper)", "ja" => "線画抽出（紙スキャン）", "ko" => "선화 추출 (스캔 종이)" }, variant: sharp_btn) => app.execute_command_palette_item("filter.scan_paper_drawing")
                                    Button(id: cp_f_inv, label: tr! { "zh-Hans" => "颜色反相", "zh-Hant" => "顏色反相", "en" => "Invert Colors", "ja" => "階調の反転", "ko" => "색상 반전" }, variant: sharp_btn) => app.execute_command_palette_item("filter.invert")
                                    if app.features.plugins && app.plugins.has_menu_filter {
                                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                            if item.target_menu == "filter" {
                                                Button(
                                                    id: cp_plg_filter_item,
                                                    label: item.label,
                                                    variant: sharp_btn,
                                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if draft.command_category == CommandCategory::All || draft.command_category == CommandCategory::View3d {
                            Section(title: tr! { "zh-Hans" => "视图与工作区", "zh-Hant" => "檢視與工作區", "en" => "View & Workspace", "ja" => "表示・ワークスペース", "ko" => "보기 및 작업공간" }) {
                                Flow(gap: 6) {
                                    Button(id: cp_reset_v, label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" }, variant: sharp_btn) => app.execute_command_palette_item("view.reset")
                                    Button(id: cp_grid, label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Pixel Grid", "ja" => "ピクセルグリッド", "ko" => "픽셀 격자" }, variant: sharp_btn) => app.execute_command_palette_item("view.pixel_grid")
                                    Button(id: cp_bw, label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "B&W Proof", "ja" => "グレースケール校正", "ko" => "흑백 교정" }, variant: sharp_btn) => app.execute_command_palette_item("view.bw_proof")
                                    Button(id: cp_mirror, label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror View", "ja" => "左右反転表示", "ko" => "좌우 반전 보기" }, variant: sharp_btn) => app.execute_command_palette_item("view.mirror")
                                    Button(id: cp_tile, label: tr! { "zh-Hans" => "平铺预览", "zh-Hant" => "平鋪預覽", "en" => "Tile Preview", "ja" => "タイリング表示", "ko" => "타일 미리보기" }, variant: sharp_btn) => app.execute_command_palette_item("view.tile_preview")
                                    Button(id: cp_persp_1, label: tr! { "zh-Hans" => "一点透视", "zh-Hant" => "一點透視", "en" => "1-Point Perspective", "ja" => "1点透視", "ko" => "1점 투시" }, variant: sharp_btn) => app.execute_command_palette_item("view.perspective_1")
                                    Button(id: cp_persp_2, label: tr! { "zh-Hans" => "两点透视", "zh-Hant" => "兩點透視", "en" => "2-Point Perspective", "ja" => "2点透視", "ko" => "2점 투시" }, variant: sharp_btn) => app.execute_command_palette_item("view.perspective_2")
                                    Button(id: cp_persp_3, label: tr! { "zh-Hans" => "三点透视", "zh-Hant" => "三點透視", "en" => "3-Point Perspective", "ja" => "3点透視", "ko" => "3점 투시" }, variant: sharp_btn) => app.execute_command_palette_item("view.perspective_3")
                                    if app.features.palette_area {
                                        Button(id: cp_pal_win, label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" }, variant: sharp_btn) => app.execute_command_palette_item("palette.window")
                                        Button(id: cp_pal_ext, label: tr! { "zh-Hans" => "画布提色生成调色盘", "zh-Hant" => "畫布提色產生調色盤", "en" => "Extract Palette", "ja" => "キャンバスから抽出", "ko" => "캔버스 팔레트 추출" }, variant: sharp_btn) => app.execute_command_palette_item("palette.extract")
                                        Button(id: cp_pal_grad, label: tr! { "zh-Hans" => "主色渐变调色盘", "zh-Hant" => "主色漸層調色盤", "en" => "Gradient Palette", "ja" => "グラデーションパレット", "ko" => "그라데이션 팔레트" }, variant: sharp_btn) => app.execute_command_palette_item("palette.gradient")
                                        Button(id: cp_pal_imp, label: tr! { "zh-Hans" => "导入调色盘…", "zh-Hant" => "匯入調色盤…", "en" => "Import Palette…", "ja" => "パレット読込…", "ko" => "팔레트 가져오기…" }, pick: draft.palette_import_file, files: ".gpl .ase .aseprite .json", variant: sharp_btn) => draft.palette_pick_trigger.add(1)
                                        Button(id: cp_pal_mgr, label: tr! { "zh-Hans" => "调色盘管理…", "zh-Hant" => "調色盤管理…", "en" => "Palette Manager…", "ja" => "パレット管理…", "ko" => "팔레트 관리…" }, variant: sharp_btn) => draft.palette_dialog_open.set(true)
                                    }
                                    Button(id: cp_ref_snap, label: tr! { "zh-Hans" => "创建参考图像", "zh-Hant" => "建立參考圖像", "en" => "Create Reference Image", "ja" => "参照画像を作成", "ko" => "레퍼런스 이미지 만들기" }, variant: sharp_btn) => app.execute_command_palette_item("reference.snapshot")
                                    Button(id: cp_ref_import, label: tr! { "zh-Hans" => "导入参考图像…", "zh-Hant" => "匯入參考圖像…", "en" => "Import Reference Image…", "ja" => "参照画像を読み込み…", "ko" => "레퍼런스 이미지 가져오기…" }, pick: draft.ref_image_file, files: "picture", variant: sharp_btn) => draft.ref_pick_trigger.add(1)
                                    Button(id: cp_ref_win, label: tr! { "zh-Hans" => "打开参考图像浮窗", "zh-Hant" => "開啟參考圖像浮動視窗", "en" => "Open Reference Window", "ja" => "参照画像ウィンドウ", "ko" => "레퍼런스 창 열기" }, variant: sharp_btn) => app.execute_command_palette_item("reference.window")
                                    Button(id: cp_layout_sai, label: tr! { "zh-Hans" => "SAI2 布局", "zh-Hant" => "SAI2 版面", "en" => "SAI2 Layout", "ja" => "SAI2 レイアウト", "ko" => "SAI2 레이아웃" }, variant: sharp_btn) => app.execute_command_palette_item("workspace.layout_sai2")
                                    Button(id: cp_layout_csp, label: tr! { "zh-Hans" => "CSP 布局", "zh-Hant" => "CSP 版面", "en" => "CSP Layout", "ja" => "CSP レイアウト", "ko" => "CSP 레이아웃" }, variant: sharp_btn) => app.execute_command_palette_item("workspace.layout_csp")
                                    Button(id: cp_layout_flt, label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" }, variant: sharp_btn) => app.execute_command_palette_item("workspace.layout_floating")
                                    if app.features.plugins && (app.plugins.has_menu_reference || app.plugins.has_menu_palette || app.plugins.has_menu_tools || app.plugins.has_menu_view || app.plugins.has_menu_workspace || app.plugins.has_menu_window) {
                                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                            if item.target_menu == "reference" || item.target_menu == "palette" || item.target_menu == "tools" || item.target_menu == "view" || item.target_menu == "workspace" || item.target_menu == "window" {
                                                if item.plugin_id == "minecraft-bedrock-3d" && item.action_id == "import_model" {
                                                    Button(
                                                        id: cp_plugin_import_bedrock,
                                                        label: item.label,
                                                        pick: draft.plugin_bedrock_import_file,
                                                        files: ".json",
                                                        variant: sharp_btn,
                                                    ) => draft.plugin_bedrock_import_trigger.add(1)
                                                } else {
                                                    Button(
                                                        id: cp_plg_view_item,
                                                        label: item.label,
                                                        variant: sharp_btn,
                                                    ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if app.features.plugins {
                                Section(title: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }) {
                                    Flow(gap: 6) {
                                        Button(id: cp_plugin_mgr, label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" }, variant: sharp_btn) => app.execute_command_palette_item("plugins.manager")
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
                        id: cp_close,
                        label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                        role: cancel,
                        variant: sharp_btn,
                    ) => draft.command_palette_open.set(false)
                }
            }
            }
        } => draft.command_palette_open.set(false)
    }
}
