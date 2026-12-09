//! Cascading top-left main menu for tablet/phone (`!window.menu_bar` & touch)
//! plus the phone/tablet Command Palette search modal.

use crate::state::{CommandCategory, StudioDraft};
use crate::AppWindows;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, DialogKind, FilterKind, PerspectiveMode, WorkspaceLayout,
};

/// Top-left cascading main menu shown on iPad / iPhone (and whenever no OS menu bar is present).
/// Mirrors the 11-group desktop `MenuBar` structure cleanly with native `Menu` controls.
#[component]
pub fn compact_main_menu(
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
            // File
            MenuItem(
                id: tm_new,
                label: tr! { "zh-Hans" => "新建画布…", "zh-Hant" => "新建畫布…", "en" => "New Canvas…", "ja" => "新規キャンバス…", "ko" => "새 캔버스…" },
                icon: "assets/icons/layer_new.svg",
            ) => app.open_dialog(DialogKind::NewCanvas)
            MenuItem(
                id: tm_open,
                label: tr! { "zh-Hans" => "打开文件…", "zh-Hant" => "開啟檔案…", "en" => "Open File…", "ja" => "ファイルを開く…", "ko" => "파일 열기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.open_file,
                files: ".rin .psd .sai2 picture .svg .gpl .ase .aseprite",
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
            // Edit & Selection
            MenuItem(
                id: tm_cut,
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
                label: tr! { "zh-Hans" => "粘贴为新图层", "zh-Hant" => "貼上為新圖層", "en" => "Paste as New Layer", "ja" => "新規レイヤーに貼り付け", "ko" => "새 레이어로 붙여넣기" },
            ) => app.paste_as_new_layer()
            MenuItem(
                id: tm_transform,
                label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
            ) => app.begin_free_transform()
            MenuItem(
                id: tm_select_all,
                label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" },
            ) => app.select_all()
            MenuItem(
                id: tm_deselect,
                label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" },
                enabled: app.selection.has_selection,
            ) => app.deselect()
            MenuItem(
                id: tm_invert_sel,
                label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択範囲を反転", "ko" => "선택 반전" },
                enabled: app.selection.has_selection,
            ) => app.invert_selection()
            Divider
            // Image & Canvas Geometry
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
            // Filters & Plugins
            MenuItem(
                id: tm_filters,
                label: tr! { "zh-Hans" => "滤镜与调色…", "zh-Hant" => "濾鏡與調色…", "en" => "Filters & Adjustments…", "ja" => "フィルター・色調補正…", "ko" => "필터 및 보정…" },
                icon: "assets/icons/sparkles.svg",
            ) => app.begin_filter(FilterKind::HueSaturation)
            MenuItem(
                id: tm_plugin_manager,
                label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" },
                icon: "assets/icons/sliders.svg",
            ) => app.open_dialog(DialogKind::PluginManager)
            MenuItem(
                id: tm_brush_lib,
                label: tr! { "zh-Hans" => "笔刷库管理…", "zh-Hant" => "筆刷庫管理…", "en" => "Brush Library…", "ja" => "ブラシライブラリ…", "ko" => "브러시 라이브러리…" },
                icon: "assets/icons/tool_pen.svg",
            ) => app.open_dialog(DialogKind::BrushLibrary)
            Divider
            // Palette
            MenuItem(
                id: tm_pal_win,
                label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                icon: "assets/icons/palette.svg",
            ) => windows.palette_window.open()
            MenuItem(
                id: tm_pal_extract,
                label: tr! { "zh-Hans" => "取色当前画布生成调色盘", "zh-Hant" => "取色目前畫布產生調色盤", "en" => "Extract Palette from Canvas", "ja" => "キャンバスからパレットを抽出", "ko" => "현재 캔버스에서 팔레트 추출" },
                icon: "assets/icons/tool_eyedropper.svg",
            ) => app.extract_palette_from_canvas(8)
            MenuItem(
                id: tm_pal_gradient,
                label: tr! { "zh-Hans" => "主色渐变调色盘", "zh-Hant" => "主色漸層調色盤", "en" => "Gradient Palette", "ja" => "グラデーションパレット", "ko" => "그라데이션 팔레트" },
                icon: "assets/icons/sparkles.svg",
            ) => app.generate_gradient_palette()
            MenuItem(
                id: tm_pal_import,
                label: tr! { "zh-Hans" => "导入调色盘…", "zh-Hant" => "匯入調色盤…", "en" => "Import Palette…", "ja" => "パレットを読み込み…", "ko" => "팔레트 가져오기…" },
                icon: "assets/icons/folder.svg",
                pick: draft.palette_import_file,
                files: ".gpl .ase .aseprite .json",
            ) => draft.palette_pick_trigger.add(1)
            MenuItem(
                id: tm_pal_mgr,
                label: tr! { "zh-Hans" => "调色盘管理…", "zh-Hant" => "調色盤管理…", "en" => "Palette Manager…", "ja" => "パレット管理…", "ko" => "팔레트 관리…" },
            ) => draft.palette_dialog_open.set(true)
            Divider
            // Reference Images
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
            // View & Settings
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

/// Phone & tablet Command Palette modal exposing every major menu command,
/// filter, geometry transform, workspace layout, and 3D studio.
#[component]
pub fn command_palette_modal(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Modal(width: 520, height: 540, cover: compact) {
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

                TextInput(
                    id: cp_query,
                    label: tr! { "zh-Hans" => "搜索命令", "zh-Hant" => "搜尋命令", "en" => "Search commands", "ja" => "コマンドを検索", "ko" => "명령 검색" },
                    label_hidden: true,
                    value: draft.command_query,
                    prompt: tr! { "zh-Hans" => "按分类浏览全部命令与滤镜…", "zh-Hant" => "依分類瀏覽全部命令與濾鏡…", "en" => "Browse commands & filters…", "ja" => "コマンド・フィルターを選択…", "ko" => "명령 및 필터 찾아보기…" },
                )

                Picker(
                    id: cp_cat,
                    label: tr! { "zh-Hans" => "分类", "zh-Hant" => "分類", "en" => "Category", "ja" => "カテゴリ", "ko" => "카테고리" },
                    value: draft.command_category,
                    style: segmented,
                    label_hidden: true,
                )

                Divider

                ScrollView {
                    Column(gap: 6) {
                        if draft.command_category == CommandCategory::All || draft.command_category == CommandCategory::FileImage {
                            Section(title: tr! { "zh-Hans" => "文件与图像", "zh-Hant" => "檔案與圖像", "en" => "File & Image", "ja" => "ファイル・画像", "ko" => "파일 및 이미지" }) {
                                Flow(gap: 6) {
                                    Button(id: cp_new, label: tr! { "zh-Hans" => "新建画布", "zh-Hant" => "新建畫布", "en" => "New Canvas", "ja" => "新規キャンバス", "ko" => "새 캔버스" }, variant: sharp_btn) => app.open_dialog(DialogKind::NewCanvas)
                                    Button(id: cp_save, label: tr! { "zh-Hans" => "保存 .rin", "zh-Hant" => "儲存 .rin", "en" => "Save .rin", "ja" => ".rin 保存", "ko" => ".rin 저장" }, variant: sharp_btn) => app.save_project()
                                    Button(id: cp_export, label: tr! { "zh-Hans" => "导出作品", "zh-Hant" => "匯出作品", "en" => "Export", "ja" => "書き出し", "ko" => "내보내기" }, variant: sharp_btn) => app.open_dialog(DialogKind::Export)
                                    Button(id: cp_actions, label: tr! { "zh-Hans" => "动作面板", "zh-Hant" => "動作面板", "en" => "Actions Panel", "ja" => "アクションパネル", "ko" => "액션 패널" }, variant: sharp_btn) => app.open_actions_panel()
                                    Button(id: cp_batch, label: tr! { "zh-Hans" => "批处理…", "zh-Hant" => "批次處理…", "en" => "Batch…", "ja" => "バッチ…", "ko" => "일괄 처리…" }, variant: sharp_btn) => app.open_dialog(DialogKind::BatchProcess)
                                    Button(id: cp_img_size, label: tr! { "zh-Hans" => "图像大小", "zh-Hant" => "圖像大小", "en" => "Image Size", "ja" => "画像解像度", "ko" => "이미지 크기" }, variant: sharp_btn) => app.open_dialog(DialogKind::ImageSize)
                                    Button(id: cp_cvs_size, label: tr! { "zh-Hans" => "画布大小", "zh-Hant" => "畫布大小", "en" => "Canvas Size", "ja" => "キャンバスサイズ", "ko" => "캔버스 크기" }, variant: sharp_btn) => app.open_dialog(DialogKind::CanvasSize)
                                    Button(id: cp_rot_cw, label: tr! { "zh-Hans" => "旋转 90° CW", "zh-Hant" => "旋轉 90° CW", "en" => "Rotate 90° CW", "ja" => "90° 右回転", "ko" => "90° 시계 회전" }, variant: sharp_btn) => app.rotate_canvas_90_cw()
                                    Button(id: cp_rot_ccw, label: tr! { "zh-Hans" => "旋转 90° CCW", "zh-Hant" => "旋轉 90° CCW", "en" => "Rotate 90° CCW", "ja" => "90° 左回転", "ko" => "90° 반시계 회전" }, variant: sharp_btn) => app.rotate_canvas_90_ccw()
                                    Button(id: cp_rot_180, label: tr! { "zh-Hans" => "旋转 180°", "zh-Hant" => "旋轉 180°", "en" => "Rotate 180°", "ja" => "180° 回転", "ko" => "180° 회전" }, variant: sharp_btn) => app.rotate_canvas_180()
                                    Button(id: cp_flip_h, label: tr! { "zh-Hans" => "水平翻转", "zh-Hant" => "水平翻轉", "en" => "Flip H", "ja" => "左右反転", "ko" => "가로 뒤집기" }, variant: sharp_btn) => app.flip_canvas_horizontal()
                                    Button(id: cp_flip_v, label: tr! { "zh-Hans" => "垂直翻转", "zh-Hant" => "垂直翻轉", "en" => "Flip V", "ja" => "上下反転", "ko" => "세로 뒤집기" }, variant: sharp_btn) => app.flip_canvas_vertical()
                                    if app.plugins.has_menu_file || app.plugins.has_menu_image {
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
                                    Button(id: cp_add_layer, label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" }, variant: sharp_btn) => app.add_layer()
                                    Button(id: cp_dup_layer, label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" }, variant: sharp_btn) => app.duplicate_layer(app.selected_layer_id)
                                    Button(id: cp_merge_down, label: tr! { "zh-Hans" => "向下合并", "zh-Hant" => "向下合併", "en" => "Merge Down", "ja" => "下のレイヤーと結合", "ko" => "아래로 병합" }, variant: sharp_btn) => app.merge_layer_down(app.selected_layer_id)
                                    Button(id: cp_fill_layer, label: tr! { "zh-Hans" => "前景色填充", "zh-Hant" => "前景色填滿", "en" => "Fill Primary", "ja" => "描画色で塗る", "ko" => "전경색 채우기" }, variant: sharp_btn) => app.fill_layer(app.selected_layer_id)
                                    Button(id: cp_clear_layer, label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "レイヤー消去", "ko" => "레이어 지우기" }, variant: sharp_btn) => app.clear_layer(app.selected_layer_id)
                                    Button(id: cp_ft, label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" }, variant: sharp_btn) => app.begin_free_transform()
                                    Button(id: cp_sel_all, label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" }, variant: sharp_btn) => app.select_all()
                                    Button(id: cp_desel, label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択解除", "ko" => "선택 해제" }, variant: sharp_btn) => app.deselect()
                                    Button(id: cp_inv_sel, label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択反転", "ko" => "선택 반전" }, variant: sharp_btn) => app.invert_selection()
                                    Button(id: cp_del_sel, label: tr! { "zh-Hans" => "删除选区像素", "zh-Hant" => "刪除選區像素", "en" => "Delete Selection", "ja" => "選択範囲を削除", "ko" => "선택 삭제" }, variant: sharp_btn) => app.delete_selection_pixels()
                                    if app.plugins.has_menu_edit || app.plugins.has_menu_layer || app.plugins.has_menu_select || app.plugins.has_menu_text {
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
                                    Button(id: cp_f_soften, label: tr! { "zh-Hans" => "边缘柔化", "zh-Hant" => "邊緣柔化", "en" => "Edge Softening", "ja" => "エッジの滑らか化", "ko" => "가장자리 부드럽게" }, variant: sharp_btn) => app.begin_filter(FilterKind::EdgeSoftening)
                                    Button(id: cp_f_narrow, label: tr! { "zh-Hans" => "线条收窄", "zh-Hant" => "線條收窄", "en" => "Line Narrow", "ja" => "線幅修正(細く)", "ko" => "선 가늘게" }, variant: sharp_btn) => app.begin_filter(FilterKind::LineNarrow)
                                    Button(id: cp_f_expand, label: tr! { "zh-Hans" => "填色扩展", "zh-Hant" => "填色擴展", "en" => "Fill Expand", "ja" => "塗り拡張", "ko" => "채우기 확장" }, variant: sharp_btn) => app.begin_filter(FilterKind::FillExpand)
                                    Button(id: cp_f_blur, label: tr! { "zh-Hans" => "高斯模糊", "zh-Hant" => "高斯模糊", "en" => "Gaussian Blur", "ja" => "ガウスぼかし", "ko" => "가우시안 블러" }, variant: sharp_btn) => app.begin_filter(FilterKind::GaussianBlur)
                                    Button(id: cp_f_leak, label: tr! { "zh-Hans" => "去除漏色", "zh-Hant" => "去除漏色", "en" => "Leak Removal", "ja" => "塗り残し除去", "ko" => "빈틈 채우기" }, variant: sharp_btn) => app.begin_filter(FilterKind::LeakRemoval)
                                    Button(id: cp_f_hsl, label: tr! { "zh-Hans" => "色相/饱和度", "zh-Hant" => "色相/飽和度", "en" => "Hue / Saturation", "ja" => "色相・彩度", "ko" => "색조/채도" }, variant: sharp_btn) => app.begin_filter(FilterKind::HueSaturation)
                                    Button(id: cp_f_bc, label: tr! { "zh-Hans" => "亮度/对比度", "zh-Hant" => "亮度/對比度", "en" => "Brightness / Contrast", "ja" => "明るさ・コントラスト", "ko" => "밝기/대비" }, variant: sharp_btn) => app.begin_filter(FilterKind::BrightnessContrast)
                                    Button(id: cp_f_cr, label: tr! { "zh-Hans" => "色彩范围减色", "zh-Hant" => "色彩範圍減色", "en" => "Color Range", "ja" => "減色", "ko" => "색상 범위 축소" }, variant: sharp_btn) => app.begin_filter(FilterKind::ColorRange)
                                    Button(id: cp_f_bw, label: tr! { "zh-Hans" => "黑白调整", "zh-Hant" => "黑白調整", "en" => "Black & White", "ja" => "白黒調整", "ko" => "흑백 조정" }, variant: sharp_btn) => app.begin_filter(FilterKind::BlackWhite)
                                    Button(id: cp_f_bin, label: tr! { "zh-Hans" => "二值化", "zh-Hant" => "二值化", "en" => "Binarize", "ja" => "二値化", "ko" => "이진화" }, variant: sharp_btn) => app.begin_filter(FilterKind::Binarize)
                                    Button(id: cp_f_scan, label: tr! { "zh-Hans" => "提取线稿（扫描纸绘）", "zh-Hant" => "擷取線稿（掃描紙繪）", "en" => "Extract Line Art (Scan Paper)", "ja" => "線画抽出（紙スキャン）", "ko" => "선화 추출 (스캔 종이)" }, variant: sharp_btn) => app.begin_filter(FilterKind::ScanPaperDrawing)
                                    Button(id: cp_f_inv, label: tr! { "zh-Hans" => "颜色反相", "zh-Hant" => "顏色反相", "en" => "Invert Colors", "ja" => "階調の反転", "ko" => "색상 반전" }, variant: sharp_btn) => app.apply_invert_immediately()
                                    if app.plugins.has_menu_filter {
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
                                    Button(id: cp_reset_v, label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示リセット", "ko" => "보기 초기화" }, variant: sharp_btn) => app.reset_view()
                                    Button(id: cp_grid, label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Pixel Grid", "ja" => "ピクセルグリッド", "ko" => "픽셀 격자" }, variant: sharp_btn) => app.toggle_pixel_grid()
                                    Button(id: cp_bw, label: tr! { "zh-Hans" => "黑白校色", "zh-Hant" => "黑白校色", "en" => "B&W Proof", "ja" => "グレースケール校正", "ko" => "흑백 교정" }, variant: sharp_btn) => app.toggle_black_white_preview()
                                    Button(id: cp_mirror, label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror View", "ja" => "左右反転表示", "ko" => "좌우 반전 보기" }, variant: sharp_btn) => app.toggle_mirror_preview()
                                    Button(id: cp_tile, label: tr! { "zh-Hans" => "平铺预览", "zh-Hant" => "平鋪預覽", "en" => "Tile Preview", "ja" => "タイリング表示", "ko" => "타일 미리보기" }, variant: sharp_btn) => app.toggle_tile_preview()
                                    Button(id: cp_persp_1, label: tr! { "zh-Hans" => "一点透视", "zh-Hant" => "一點透視", "en" => "1-Point Perspective", "ja" => "1点透視", "ko" => "1점 투시" }, variant: sharp_btn) => app.set_perspective_mode(PerspectiveMode::OnePoint)
                                    Button(id: cp_persp_2, label: tr! { "zh-Hans" => "两点透视", "zh-Hant" => "兩點透視", "en" => "2-Point Perspective", "ja" => "2点透視", "ko" => "2점 투시" }, variant: sharp_btn) => app.set_perspective_mode(PerspectiveMode::TwoPoint)
                                    Button(id: cp_persp_3, label: tr! { "zh-Hans" => "三点透视", "zh-Hant" => "三點透視", "en" => "3-Point Perspective", "ja" => "3点透視", "ko" => "3점 투시" }, variant: sharp_btn) => app.set_perspective_mode(PerspectiveMode::ThreePoint)
                                    Button(id: cp_pal_win, label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" }, variant: sharp_btn) => windows.palette_window.open()
                                    Button(id: cp_pal_ext, label: tr! { "zh-Hans" => "画布提色生成调色盘", "zh-Hant" => "畫布提色產生調色盤", "en" => "Extract Palette", "ja" => "キャンバスから抽出", "ko" => "캔버스 팔레트 추출" }, variant: sharp_btn) => app.extract_palette_from_canvas(8)
                                    Button(id: cp_pal_grad, label: tr! { "zh-Hans" => "主色渐变调色盘", "zh-Hant" => "主色漸層調色盤", "en" => "Gradient Palette", "ja" => "グラデーションパレット", "ko" => "그라데이션 팔레트" }, variant: sharp_btn) => app.generate_gradient_palette()
                                    Button(id: cp_pal_imp, label: tr! { "zh-Hans" => "导入调色盘…", "zh-Hant" => "匯入調色盤…", "en" => "Import Palette…", "ja" => "パレット読込…", "ko" => "팔레트 가져오기…" }, pick: draft.palette_import_file, files: ".gpl .ase .aseprite .json", variant: sharp_btn) => draft.palette_pick_trigger.add(1)
                                    Button(id: cp_pal_mgr, label: tr! { "zh-Hans" => "调色盘管理…", "zh-Hant" => "調色盤管理…", "en" => "Palette Manager…", "ja" => "パレット管理…", "ko" => "팔레트 관리…" }, variant: sharp_btn) => draft.palette_dialog_open.set(true)
                                    Button(id: cp_ref_snap, label: tr! { "zh-Hans" => "创建参考图像", "zh-Hant" => "建立參考圖像", "en" => "Create Reference Image", "ja" => "参照画像を作成", "ko" => "레퍼런스 이미지 만들기" }, variant: sharp_btn) => app.add_reference_from_canvas()
                                    Button(id: cp_ref_import, label: tr! { "zh-Hans" => "导入参考图像…", "zh-Hant" => "匯入參考圖像…", "en" => "Import Reference Image…", "ja" => "参照画像を読み込み…", "ko" => "레퍼런스 이미지 가져오기…" }, pick: draft.ref_image_file, files: "picture", variant: sharp_btn) => draft.ref_pick_trigger.add(1)
                                    Button(id: cp_ref_win, label: tr! { "zh-Hans" => "打开参考图像浮窗", "zh-Hant" => "開啟參考圖像浮動視窗", "en" => "Open Reference Window", "ja" => "参照画像ウィンドウ", "ko" => "레퍼런스 창 열기" }, variant: sharp_btn) => windows.reference_window.open()
                                    Button(id: cp_layout_sai, label: tr! { "zh-Hans" => "SAI2 布局", "zh-Hant" => "SAI2 版面", "en" => "SAI2 Layout", "ja" => "SAI2 レイアウト", "ko" => "SAI2 레이아웃" }, variant: sharp_btn) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                                    Button(id: cp_layout_csp, label: tr! { "zh-Hans" => "CSP 布局", "zh-Hant" => "CSP 版面", "en" => "CSP Layout", "ja" => "CSP レイアウト", "ko" => "CSP 레이아웃" }, variant: sharp_btn) => app.set_workspace_layout(WorkspaceLayout::Csp)
                                    Button(id: cp_layout_flt, label: tr! { "zh-Hans" => "浮动布局", "zh-Hant" => "浮動版面", "en" => "Floating Layout", "ja" => "フローティング", "ko" => "플로팅 레이아웃" }, variant: sharp_btn) => app.set_workspace_layout(WorkspaceLayout::Floating)
                                    if app.plugins.has_menu_reference || app.plugins.has_menu_palette || app.plugins.has_menu_tools || app.plugins.has_menu_view || app.plugins.has_menu_workspace || app.plugins.has_menu_window {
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
                            Section(title: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }) {
                                Flow(gap: 6) {
                                    Button(id: cp_plugin_mgr, label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" }, variant: sharp_btn) => app.open_dialog(DialogKind::PluginManager)
                                    if app.plugins.has_menu_plugins {
                                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                            if item.target_menu == "plugins" {
                                                Button(
                                                    id: cp_plugin_item,
                                                    label: item.label,
                                                    variant: sharp_btn,
                                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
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
