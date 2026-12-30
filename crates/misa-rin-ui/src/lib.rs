//! MisaRin2 Bern declarative UI root:
//! - Sharp-geometry `style!` (2px crisp geometry) supporting both default monochrome darkroom
//!   runtime palettes and opt-in system dynamic color (`[theme].dynamic_color = true`)
//! - `WindowSet` with runtime appearance/palette/dynamic_color binding and complete 11-group native `MenuBar`
//!   (App / File / Edit / Image / Layer / Selection / Filter / Tools / View / Workspace / Window)
//! - Unified PC (`expanded`) / iPad (`medium`) / iPhone (`compact`) workspace shell.

pub mod actions_dialogs;
pub mod actions_panel;
pub mod anime_pose_ui;
pub mod canvas_chrome;
pub mod canvas_view;
pub mod color_range_panel;
pub mod dialogs;
pub mod dialogs_3d;
pub mod dialogs_project;
pub mod enclose_fill;
pub mod handref_ui;
pub mod menu;
pub mod new_canvas_dialog;
pub mod onboarding;
pub mod palette_grid;
pub mod palette_window;
pub mod panels;
pub mod plugin_detail_window;
pub mod plugin_ui;
pub mod preferences_ui;
pub mod pressure_lab_palette;
pub mod reference_window;
pub mod sai2_workspace;
pub mod scene3d_ui;
pub mod spray_scatter;
pub mod state;
pub mod theme_styles;
pub mod timelapse_dialog;
pub mod tool_bar;
pub mod touch_canvas_bar;
pub mod workspace;

use crate::palette_window::*;
use crate::plugin_detail_window::*;
use crate::plugin_ui::{floating_3d_window_body, floating_3d_window_body_props};
use crate::reference_window::*;
use crate::state::{
    DesktopInnerTab, Floating3dWindowDraft, PaletteWindowDraft, ReferenceWindowDraft, StudioDraft,
};
use crate::workspace::*;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, CanvasFilterMode, CanvasTool, DialogKind, FilterKind, PerspectiveMode, WorkspaceLayout,
};

#[component]
pub fn app(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
    #[session] ref_draft: ReferenceWindowDraft,
    #[session] pal_draft: PaletteWindowDraft,
    #[session] card_draft: Floating3dWindowDraft,
) -> impl View {
    ui! {
        WindowSet(
            handle: AppWindows,
            primary: main,
            appearance: app.preferences.theme,
            palette: app.preferences.runtime_palette_json,
            dynamic_color: app.preferences.use_system_dynamic_color,
        ) {
            Window(
                id: main,
                title: tr! {
                    "zh-Hans" => "MisaRin2 绘画工作室",
                    "zh-Hant" => "MisaRin2 繪畫工作室",
                    "en" => "MisaRin2 Studio",
                    "ja" => "MisaRin2 スタジオ",
                    "ko" => "MisaRin2 스튜디오"
                },
                initial: open,
                chrome: unified,
                width: 1440,
                height: 900,
                min_width: 360,
                min_height: 520,
                confirm_close: app.should_confirm_exit,
                close_message: tr! {
                    "zh-Hans" => "{msg}",
                    "zh-Hant" => "{msg}",
                    "en" => "{msg}",
                    "ja" => "{msg}",
                    "ko" => "{msg}";
                    msg: app.exit_confirm_message
                },
            ) {
                studio_workspace(app: app, windows: windows)
            } => app.save_before_exit()

            Window(
                id: reference_window,
                title: tr! {
                    "zh-Hans" => "参考图像",
                    "zh-Hant" => "參考圖像",
                    "en" => "Reference Images",
                    "ja" => "参照画像",
                    "ko" => "레퍼런스 이미지"
                },
                role: utility,
                chrome: borderless,
                no_activate: true,
                always_on_top: ref_draft.pinned,
                hide_on_deactivate: !ref_draft.pinned,
                persist_frame: true,
                initial: closed,
                width: 380,
                height: 360,
                min_width: 280,
                min_height: 220,
            ) {
                reference_window_body(app: app, windows: windows)
            }

            Window(
                id: palette_window,
                title: tr! {
                    "zh-Hans" => "浮动调色盘",
                    "zh-Hant" => "浮動調色盤",
                    "en" => "Floating Palette",
                    "ja" => "フローティングパレット",
                    "ko" => "플로팅 팔레트"
                },
                role: utility,
                chrome: borderless,
                no_activate: true,
                always_on_top: pal_draft.pinned,
                hide_on_deactivate: !pal_draft.pinned,
                persist_frame: true,
                initial: closed,
                width: 280,
                height: 400,
                min_width: 220,
                min_height: 240,
            ) {
                palette_window_body(app: app, windows: windows)
            }

            Window(
                id: floating_3d_window,
                title: tr! {
                    "zh-Hans" => "3D 参考",
                    "zh-Hant" => "3D 參考",
                    "en" => "3D Reference",
                    "ja" => "3D リファレンス",
                    "ko" => "3D 레퍼런스"
                },
                role: utility,
                chrome: borderless,
                no_activate: true,
                multi: true,
                always_on_top: card_draft.pinned,
                hide_on_deactivate: !card_draft.pinned,
                initial: closed,
                width: 340,
                height: 400,
                min_width: 240,
                min_height: 240,
            ) {
                floating_3d_window_body(app: app, windows: windows)
            }

            Window(
                id: plugin_detail_window,
                title: tr! {
                    "zh-Hans" => "插件详情",
                    "zh-Hant" => "外掛詳情",
                    "en" => "Plugin Details",
                    "ja" => "プラグイン詳細",
                    "ko" => "플러그인 상세"
                },
                initial: closed,
                width: 900,
                height: 700,
                min_width: 620,
                min_height: 480,
            ) {
                plugin_detail_window_body(app: app)
            }

            // Complete 11-group cross-platform native MenuBar:
            // macOS top bar, iPadOS 26 top bar, Windows WinUI 3 MenuBar, Linux GTK 4 PopoverMenuBar.
            MenuBar {
                // 1. App menu
                CommandMenu(role: app) {
                    CommandItem(
                        id: mb_prefs,
                        label: tr! { "zh-Hans" => "偏好设置…", "zh-Hant" => "偏好設定…", "en" => "Preferences…", "ja" => "環境設定…", "ko" => "환경설정…" },
                        shortcut: app.keymap.mb_prefs,
                    ) => app.open_dialog(DialogKind::Preferences)
                }

                // 2. File menu
                CommandMenu(role: file) {
                    CommandItem(
                        id: mb_new,
                        label: tr! { "zh-Hans" => "新建画布…", "zh-Hant" => "新建畫布…", "en" => "New Canvas…", "ja" => "新規キャンバス…", "ko" => "새 캔버스…" },
                        shortcut: app.keymap.mb_new,
                    ) => app.open_dialog(DialogKind::NewCanvas)
                    CommandItem(
                        id: mb_new_from_clipboard,
                        label: tr! { "zh-Hans" => "从剪贴板新建画布", "zh-Hant" => "從剪貼簿新建畫布", "en" => "New Canvas from Clipboard", "ja" => "クリップボードから新規作成", "ko" => "클립보드에서 새 캔버스" },
                    ) => app.new_canvas_from_clipboard()
                    CommandItem(
                        id: mb_open,
                        label: tr! { "zh-Hans" => "打开文件…", "zh-Hant" => "開啟檔案…", "en" => "Open…", "ja" => "開く…", "ko" => "열기…" },
                        shortcut: app.keymap.mb_open,
                        pick: draft.open_file,
                        files: ".rin .psd .sai2 picture .svg .gpl .ase .aseprite",
                    ) => draft.open_pick_trigger.add(1)
                    if app.features.photos_export {
                        CommandItem(
                            id: mb_open_photo,
                            label: tr! { "zh-Hans" => "从相册打开…", "zh-Hant" => "從相簿開啟…", "en" => "Open from Photos…", "ja" => "写真から開く…", "ko" => "사진에서 열기…" },
                            pick: draft.open_file,
                            files: "photo",
                        ) => draft.open_pick_trigger.add(1)
                    }
                    CommandItem(
                        id: mb_recent,
                        label: tr! { "zh-Hans" => "最近项目…", "zh-Hant" => "最近專案…", "en" => "Recent Projects…", "ja" => "最近使った項目…", "ko" => "최근 프로젝트…" },
                    ) => app.open_dialog(DialogKind::RecentProjects)
                    CommandItem(
                        id: mb_autosave_mgr,
                        label: tr! { "zh-Hans" => "自动保存项目管理器…", "zh-Hant" => "自動儲存專案管理…", "en" => "Autosave Manager…", "ja" => "自動保存管理…", "ko" => "자동 저장 관리…" },
                    ) => app.open_dialog(DialogKind::AutosaveManager)
                    Divider
                    CommandItem(
                        id: mb_save,
                        label: tr! { "zh-Hans" => "保存工程 (.rin)", "zh-Hant" => "儲存專案 (.rin)", "en" => "Save (.rin)", "ja" => "保存 (.rin)", "ko" => "저장 (.rin)" },
                        shortcut: app.keymap.mb_save,
                    ) => app.save_project()
                    CommandItem(
                        id: mb_save_as,
                        label: tr! { "zh-Hans" => "另存为 (.rin)…", "zh-Hant" => "另存新檔 (.rin)…", "en" => "Save As (.rin)…", "ja" => "別名で保存 (.rin)…", "ko" => "다른 이름으로 저장 (.rin)…" },
                        shortcut: app.keymap.mb_save_as,
                        save: draft.save_project_path,
                        suggested_name: app.suggested_save_rin_name,
                    ) => app.save_project_as(draft.save_project_path)
                    CommandItem(
                        id: mb_export,
                        label: tr! { "zh-Hans" => "导出作品…", "zh-Hant" => "匯出作品…", "en" => "Export…", "ja" => "書き出し…", "ko" => "내보내기…" },
                        shortcut: app.keymap.mb_export,
                    ) => app.open_dialog(DialogKind::Export)
                    CommandItem(
                        id: mb_timelapse,
                        label: tr! { "zh-Hans" => "作画过程…", "zh-Hant" => "作畫過程…", "en" => "Timelapse…", "ja" => "タイムラプス…", "ko" => "타임랩스…" },
                    ) => app.open_timelapse_dialog()
                    CommandItem(
                        id: mb_export_psd,
                        label: tr! { "zh-Hans" => "导出 PSD…", "zh-Hant" => "匯出 PSD…", "en" => "Export PSD…", "ja" => "PSD 書き出し…", "ko" => "PSD 내보내기…" },
                        save: draft.export_psd_path,
                        suggested_name: app.suggested_export_psd_name,
                    ) => app.export_psd(draft.export_psd_path)
                    CommandItem(
                        id: mb_export_sai2,
                        label: tr! { "zh-Hans" => "导出 SAI2…", "zh-Hant" => "匯出 SAI2…", "en" => "Export SAI2…", "ja" => "SAI2 書き出し…", "ko" => "SAI2 내보내기…" },
                        save: draft.export_sai2_path,
                        suggested_name: app.suggested_export_sai2_name,
                    ) => app.export_sai2(draft.export_sai2_path)
                    Divider
                    CommandMenu(label: tr! { "zh-Hans" => "自动", "zh-Hant" => "自動", "en" => "Automate", "ja" => "自動処理", "ko" => "자동화" }) {
                        CommandItem(
                            id: mb_batch_process,
                            label: tr! { "zh-Hans" => "批处理…", "zh-Hant" => "批次處理…", "en" => "Batch…", "ja" => "バッチ…", "ko" => "일괄 처리…" },
                        ) => app.open_dialog(DialogKind::BatchProcess)
                    }
                    Divider
                    CommandItem(
                        id: mb_close_tab,
                        label: tr! { "zh-Hans" => "关闭当前标签", "zh-Hant" => "關閉目前分頁", "en" => "Close Tab", "ja" => "タブを閉じる", "ko" => "탭 닫기" },
                        shortcut: app.keymap.mb_close_tab,
                    ) => app.close_tab(app.active_tab_id)
                    if app.plugins.has_menu_file {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "file" {
                                CommandItem(
                                    id: mb_plg_file_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 3. Edit menu
                CommandMenu(role: edit) {
                    // SwiftUI already supplies undo: and redo: in Edit. The canvas
                    // responds to that pair. Other backends own their commands.
                    if app.render_diag.platform != "macOS" {
                        CommandItem(
                            id: mb_undo,
                            label: tr! { "zh-Hans" => "撤销", "zh-Hant" => "還原", "en" => "Undo", "ja" => "取り消す", "ko" => "실행 취소" },
                            shortcut: "cmd+z",
                            enabled: app.can_undo,
                        ) => app.undo()
                        CommandItem(
                            id: mb_redo,
                            label: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直す", "ko" => "다시 실행" },
                            shortcut: "cmd+shift+z",
                            enabled: app.can_redo,
                        ) => app.redo()
                        Divider
                    }
                    CommandItem(
                        id: mb_cut,
                        label: tr! { "zh-Hans" => "剪切", "zh-Hant" => "剪下", "en" => "Cut", "ja" => "切り取り", "ko" => "잘라내기" },
                        shortcut: app.keymap.mb_cut,
                        enabled: !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.cut_selection()
                    CommandItem(
                        id: mb_copy,
                        label: tr! { "zh-Hans" => "复制", "zh-Hant" => "複製", "en" => "Copy", "ja" => "コピー", "ko" => "복사" },
                        shortcut: app.keymap.mb_copy,
                        enabled: !app.text_tool.session_active,
                    ) => app.copy_selection()
                    CommandItem(
                        id: mb_paste,
                        label: tr! { "zh-Hans" => "粘贴为新图层", "zh-Hant" => "貼上為新圖層", "en" => "Paste as New Layer", "ja" => "新規レイヤーに貼り付け", "ko" => "새 레이어로 붙여넣기" },
                        shortcut: app.keymap.mb_paste,
                        enabled: !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.paste_as_new_layer()
                    CommandItem(
                        id: mb_del_sel,
                        label: tr! { "zh-Hans" => "删除选区像素", "zh-Hant" => "刪除選區像素", "en" => "Delete Selection Pixels", "ja" => "選択範囲を削除", "ko" => "선택 영역 삭제" },
                        enabled: app.selection.has_selection && !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.delete_selection_pixels()
                    Divider
                    CommandItem(
                        id: mb_free_transform,
                        label: tr! { "zh-Hans" => "自由变换", "zh-Hant" => "自由變形", "en" => "Free Transform", "ja" => "自由変形", "ko" => "자유 변형" },
                        shortcut: app.keymap.mb_free_transform,
                        enabled: !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.begin_free_transform()
                    if app.plugins.has_menu_edit {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "edit" {
                                CommandItem(
                                    id: mb_plg_edit_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 4. Image menu
                CommandMenu(label: tr! { "zh-Hans" => "图像", "zh-Hant" => "圖像", "en" => "Image", "ja" => "画像", "ko" => "이미지" }) {
                    CommandItem(
                        id: mb_img_size,
                        label: tr! { "zh-Hans" => "图像大小…", "zh-Hant" => "圖像大小…", "en" => "Image Size…", "ja" => "画像解像度…", "ko" => "이미지 크기…" },
                    ) => app.open_dialog(DialogKind::ImageSize)
                    CommandItem(
                        id: mb_cvs_size,
                        label: tr! { "zh-Hans" => "画布大小…", "zh-Hant" => "畫布大小…", "en" => "Canvas Size…", "ja" => "キャンバスサイズ…", "ko" => "캔버스 크기…" },
                    ) => app.open_dialog(DialogKind::CanvasSize)
                    Divider
                    CommandItem(
                        id: mb_rot_90_cw,
                        label: tr! { "zh-Hans" => "顺时针旋转 90°", "zh-Hant" => "順時針旋轉 90°", "en" => "Rotate 90° CW", "ja" => "時計回りに 90° 回転", "ko" => "시계 방향 90° 회전" },
                    ) => app.rotate_canvas_90_cw()
                    CommandItem(
                        id: mb_rot_90_ccw,
                        label: tr! { "zh-Hans" => "逆时针旋转 90°", "zh-Hant" => "逆時針旋轉 90°", "en" => "Rotate 90° CCW", "ja" => "反時計回りに 90° 回転", "ko" => "반시계 방향 90° 회전" },
                    ) => app.rotate_canvas_90_ccw()
                    CommandItem(
                        id: mb_rot_180,
                        label: tr! { "zh-Hans" => "旋转 180°", "zh-Hant" => "旋轉 180°", "en" => "Rotate 180°", "ja" => "180° 回転", "ko" => "180° 회전" },
                    ) => app.rotate_canvas_180()
                    Divider
                    CommandItem(
                        id: mb_flip_h,
                        label: tr! { "zh-Hans" => "水平翻转画布", "zh-Hant" => "水平翻轉畫布", "en" => "Flip Canvas Horizontal", "ja" => "キャンバスを左右反転", "ko" => "캔버스 가로 뒤집기" },
                    ) => app.flip_canvas_horizontal()
                    CommandItem(
                        id: mb_flip_v,
                        label: tr! { "zh-Hans" => "垂直翻转画布", "zh-Hant" => "垂直翻轉畫布", "en" => "Flip Canvas Vertical", "ja" => "キャンバスを上下反転", "ko" => "캔버스 세로 뒤집기" },
                    ) => app.flip_canvas_vertical()
                    if app.plugins.has_menu_image {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "image" {
                                CommandItem(
                                    id: mb_plg_image_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 5. Layer menu
                CommandMenu(label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layer", "ja" => "レイヤー", "ko" => "레이어" }) {
                    CommandItem(
                        id: mb_add_layer,
                        label: tr! { "zh-Hans" => "新建图层", "zh-Hant" => "新建圖層", "en" => "New Layer", "ja" => "新規レイヤー", "ko" => "새 레이어" },
                        shortcut: app.keymap.mb_add_layer,
                    ) => app.add_layer()
                    CommandItem(
                        id: mb_add_layer_group,
                        label: tr! { "zh-Hans" => "新建图层组", "zh-Hant" => "新建圖層群組", "en" => "New Layer Group", "ja" => "新規レイヤーグループ", "ko" => "새 레이어 그룹" },
                    ) => app.add_layer_group()
                    CommandItem(
                        id: mb_group_layers,
                        label: tr! { "zh-Hans" => "图层编组", "zh-Hant" => "圖層編組", "en" => "Group Layers", "ja" => "レイヤーをグループ化", "ko" => "레이어 그룹화" },
                        shortcut: app.keymap.mb_group_layers,
                        enabled: app.can_group_selected_layers,
                    ) => app.group_selected_layers()
                    CommandItem(
                        id: mb_ungroup_layers,
                        label: tr! { "zh-Hans" => "取消图层编组", "zh-Hant" => "取消圖層編組", "en" => "Ungroup Layers", "ja" => "グループを解除", "ko" => "레이어 그룹 해제" },
                        shortcut: app.keymap.mb_ungroup_layers,
                        enabled: app.can_ungroup_active_layer,
                    ) => app.ungroup_selected_layers()
                    CommandItem(
                        id: mb_dup_layer,
                        label: tr! { "zh-Hans" => "复制图层", "zh-Hant" => "複製圖層", "en" => "Duplicate Layer", "ja" => "レイヤー複製", "ko" => "레이어 복제" },
                        shortcut: app.keymap.mb_dup_layer,
                    ) => app.duplicate_selected_layers()
                    CommandItem(
                        id: mb_merge_down,
                        label: tr! { "zh-Hans" => "合并图层", "zh-Hant" => "合併圖層", "en" => "Merge Layers", "ja" => "レイヤーを結合", "ko" => "레이어 병합" },
                        shortcut: app.keymap.mb_merge_down,
                        enabled: app.can_merge_selected_layers,
                    ) => app.merge_selected_layers()
                    CommandItem(
                        id: mb_rast_txt,
                        label: tr! { "zh-Hans" => "栅格化文本图层", "zh-Hant" => "柵格化文字圖層", "en" => "Rasterize Text Layer", "ja" => "テキストレイヤーをラスタライズ", "ko" => "텍스트 레이어 래스터화" },
                    ) => app.rasterize_text_layer(app.selected_layer_id)
                    Divider
                    CommandItem(
                        id: mb_select_all_layers,
                        label: tr! { "zh-Hans" => "全选图层", "zh-Hant" => "全選圖層", "en" => "Select All Layers", "ja" => "すべてのレイヤーを選択", "ko" => "모든 레이어 선택" },
                        shortcut: app.keymap.mb_select_all_layers,
                        enabled: app.layer_count > 1 && app.selected_layer_count < app.layer_count,
                    ) => app.select_all_layers()
                    CommandItem(
                        id: mb_deselect_layers,
                        label: tr! { "zh-Hans" => "取消多选图层", "zh-Hant" => "取消多選圖層", "en" => "Deselect Multi-Selection", "ja" => "レイヤー複数選択を解除", "ko" => "레이어 다중 선택 해제" },
                        shortcut: app.keymap.mb_deselect_layers,
                        enabled: app.has_multi_layer_selection,
                    ) => app.deselect_multi_layers()
                    CommandItem(
                        id: mb_layer_select_up,
                        label: tr! { "zh-Hans" => "选择上一图层", "zh-Hant" => "選取上一圖層", "en" => "Select Layer Above", "ja" => "上のレイヤーを選択", "ko" => "위 레이어 선택" },
                        shortcut: app.keymap.mb_layer_select_up,
                        enabled: app.layer_count > 1,
                    ) => app.select_layer_step(1, false)
                    CommandItem(
                        id: mb_layer_select_down,
                        label: tr! { "zh-Hans" => "选择下一图层", "zh-Hant" => "選取下一圖層", "en" => "Select Layer Below", "ja" => "下のレイヤーを選択", "ko" => "아래 레이어 선택" },
                        shortcut: app.keymap.mb_layer_select_down,
                        enabled: app.layer_count > 1,
                    ) => app.select_layer_step(-1, false)
                    CommandItem(
                        id: mb_layer_extend_up,
                        label: tr! { "zh-Hans" => "向上扩展选择图层", "zh-Hant" => "向上擴展選取圖層", "en" => "Extend Selection Up", "ja" => "上のレイヤーを追加選択", "ko" => "위 레이어 추가 선택" },
                        shortcut: app.keymap.mb_layer_extend_up,
                        enabled: app.layer_count > 1,
                    ) => app.select_layer_step(1, true)
                    CommandItem(
                        id: mb_layer_extend_down,
                        label: tr! { "zh-Hans" => "向下扩展选择图层", "zh-Hant" => "向下擴展選取圖層", "en" => "Extend Selection Down", "ja" => "下のレイヤーを追加選択", "ko" => "아래 레이어 추가 선택" },
                        shortcut: app.keymap.mb_layer_extend_down,
                        enabled: app.layer_count > 1,
                    ) => app.select_layer_step(-1, true)
                    Divider
                    CommandItem(
                        id: mb_import_3d_glb,
                        label: tr! { "zh-Hans" => "导入 3D 模型 (.glb)…", "zh-Hant" => "匯入 3D 模型 (.glb)…", "en" => "Import 3D Model (.glb)…", "ja" => "3Dモデルを読み込み (.glb)…", "ko" => "3D 모델 가져오기 (.glb)…" },
                        pick: draft.scene3d_glb_file,
                        files: ".glb",
                    ) => draft.scene3d_glb_pick_trigger.add(1)
                    CommandItem(
                        id: mb_scene3d_persp,
                        label: tr! { "zh-Hans" => "从 3D 图层生成透视尺", "zh-Hant" => "從 3D 圖層產生透視尺", "en" => "Perspective Ruler from 3D Layer", "ja" => "3Dレイヤーからパース定規を作成", "ko" => "3D 레이어에서 투시 자 생성" },
                        enabled: app.active_layer_is_3d && !app.active_scene3d.missing_asset,
                    ) => app.scene3d_sync_perspective_guide()
                    CommandItem(
                        id: mb_scene3d_rast,
                        label: tr! { "zh-Hans" => "栅格化 3D 图层", "zh-Hant" => "柵格化 3D 圖層", "en" => "Rasterize 3D Layer", "ja" => "3Dレイヤーをラスタライズ", "ko" => "3D 레이어 래스터화" },
                        enabled: app.active_layer_is_3d,
                    ) => app.scene3d_rasterize_layer(app.selected_layer_id)
                    Divider
                    CommandItem(
                        id: mb_fill_layer,
                        label: tr! { "zh-Hans" => "用前景色填充", "zh-Hant" => "以前景色填滿", "en" => "Fill with Primary Color", "ja" => "描画色で塗りつぶし", "ko" => "전경색으로 채우기" },
                    ) => app.fill_selected_layers()
                    CommandItem(
                        id: mb_clear_layer,
                        label: tr! { "zh-Hans" => "清空图层", "zh-Hant" => "清空圖層", "en" => "Clear Layer", "ja" => "レイヤーを消去", "ko" => "레이어 지우기" },
                    ) => app.clear_selected_layers()
                    CommandItem(
                        id: mb_del_layer,
                        label: tr! { "zh-Hans" => "删除图层", "zh-Hant" => "刪除圖層", "en" => "Delete Layer", "ja" => "レイヤーを削除", "ko" => "레이어 삭제" },
                        shortcut: app.keymap.mb_del_layer,
                        enabled: app.can_delete_selected_layers,
                    ) => app.delete_selected_layers()
                    if app.plugins.has_menu_layer {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "layer" {
                                CommandItem(
                                    id: mb_plg_layer_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 6. Selection menu
                CommandMenu(label: tr! { "zh-Hans" => "选择", "zh-Hant" => "選擇", "en" => "Select", "ja" => "選択範囲", "ko" => "선택" }) {
                    CommandItem(
                        id: mb_sel_all,
                        label: tr! { "zh-Hans" => "全选", "zh-Hant" => "全選", "en" => "Select All", "ja" => "すべて選択", "ko" => "모두 선택" },
                        shortcut: app.keymap.mb_sel_all,
                        enabled: !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.select_all()
                    CommandItem(
                        id: mb_desel,
                        label: tr! { "zh-Hans" => "取消选区", "zh-Hant" => "取消選區", "en" => "Deselect", "ja" => "選択を解除", "ko" => "선택 해제" },
                        shortcut: app.keymap.mb_desel,
                        enabled: app.selection.has_selection && !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.deselect()
                    CommandItem(
                        id: mb_inv_sel,
                        label: tr! { "zh-Hans" => "反选", "zh-Hant" => "反選", "en" => "Invert Selection", "ja" => "選択範囲を反転", "ko" => "선택 반전" },
                        shortcut: app.keymap.mb_inv_sel,
                        enabled: app.selection.has_selection && !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.invert_selection()
                    Divider
                    CommandItem(
                        id: mb_sel_color_range,
                        label: tr! { "zh-Hans" => "色彩范围…", "zh-Hant" => "色彩範圍…", "en" => "Color Range…", "ja" => "色域指定…", "ko" => "색상 범위…" },
                        enabled: !app.text_tool.session_active && !app.free_transform.active,
                    ) => app.begin_color_range_selection()
                    if app.plugins.has_menu_select {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "select" {
                                CommandItem(
                                    id: mb_plg_select_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 7. Filter menu (all 12 layer filters & cel algorithms)
                CommandMenu(label: tr! { "zh-Hans" => "滤镜", "zh-Hant" => "濾鏡", "en" => "Filter", "ja" => "フィルター", "ko" => "필터" }) {
                    CommandItem(id: mb_f_soften, label: tr! { "zh-Hans" => "边缘柔化…", "zh-Hant" => "邊緣柔化…", "en" => "Edge Softening…", "ja" => "エッジの滑らか化…", "ko" => "가장자리 부드럽게…" }) => app.begin_filter(FilterKind::EdgeSoftening)
                    CommandItem(id: mb_f_narrow, label: tr! { "zh-Hans" => "线条收窄…", "zh-Hant" => "線條收窄…", "en" => "Line Narrow…", "ja" => "線幅修正(細く)…", "ko" => "선 가늘게…" }) => app.begin_filter(FilterKind::LineNarrow)
                    CommandItem(id: mb_f_expand, label: tr! { "zh-Hans" => "填色扩展…", "zh-Hant" => "填色擴展…", "en" => "Fill Expand…", "ja" => "塗り拡張…", "ko" => "채우기 확장…" }) => app.begin_filter(FilterKind::FillExpand)
                    CommandItem(id: mb_f_leak, label: tr! { "zh-Hans" => "去除漏色…", "zh-Hant" => "去除漏色…", "en" => "Leak Removal…", "ja" => "塗り残し除去…", "ko" => "빈틈 채우기…" }) => app.begin_filter(FilterKind::LeakRemoval)
                    CommandItem(id: mb_f_blur, label: tr! { "zh-Hans" => "高斯模糊…", "zh-Hant" => "高斯模糊…", "en" => "Gaussian Blur…", "ja" => "ガウスぼかし…", "ko" => "가우시안 블러…" }) => app.begin_filter(FilterKind::GaussianBlur)
                    Divider
                    CommandItem(id: mb_f_hsl, label: tr! { "zh-Hans" => "色相/饱和度…", "zh-Hant" => "色相/飽和度…", "en" => "Hue / Saturation…", "ja" => "色相・彩度…", "ko" => "색조/채도…" }) => app.begin_filter(FilterKind::HueSaturation)
                    CommandItem(id: mb_f_bc, label: tr! { "zh-Hans" => "亮度/对比度…", "zh-Hant" => "亮度/對比度…", "en" => "Brightness / Contrast…", "ja" => "明るさ・コントラスト…", "ko" => "밝기/대비…" }) => app.begin_filter(FilterKind::BrightnessContrast)
                    CommandItem(id: mb_f_cr, label: tr! { "zh-Hans" => "色彩范围减色…", "zh-Hant" => "色彩範圍減色…", "en" => "Color Range…", "ja" => "減色…", "ko" => "색상 범위 축소…" }) => app.begin_filter(FilterKind::ColorRange)
                    CommandItem(id: mb_f_bw, label: tr! { "zh-Hans" => "黑白调整…", "zh-Hant" => "黑白調整…", "en" => "Black & White…", "ja" => "白黒調整…", "ko" => "흑백 조정…" }) => app.begin_filter(FilterKind::BlackWhite)
                    CommandItem(id: mb_f_bin, label: tr! { "zh-Hans" => "二值化…", "zh-Hant" => "二值化…", "en" => "Binarize…", "ja" => "二値化…", "ko" => "이진화…" }) => app.begin_filter(FilterKind::Binarize)
                    CommandItem(id: mb_f_scan, label: tr! { "zh-Hans" => "提取线稿（扫描纸绘）…", "zh-Hant" => "擷取線稿（掃描紙繪）…", "en" => "Extract Line Art (Scan Paper)…", "ja" => "線画抽出（紙スキャン）…", "ko" => "선화 추출 (스캔 종이)…" }, shortcut: app.keymap.mb_f_scan) => app.begin_filter(FilterKind::ScanPaperDrawing)
                    CommandItem(id: mb_f_inv, label: tr! { "zh-Hans" => "颜色反相", "zh-Hant" => "顏色反相", "en" => "Invert Colors", "ja" => "階調の反転", "ko" => "색상 반전" }) => app.apply_invert_immediately()
                    if app.plugins.has_menu_filter {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "filter" {
                                CommandItem(
                                    id: mb_plg_filter_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 8. Tools & 3D Studios menu
                CommandMenu(label: tr! { "zh-Hans" => "工具", "zh-Hant" => "工具", "en" => "Tools", "ja" => "ツール", "ko" => "도구" }) {
                    CommandMenu(label: tr! { "zh-Hans" => "全部 24 种工具", "zh-Hant" => "全部 24 種工具", "en" => "All 24 Tools", "ja" => "全 24 ツール", "ko" => "전체 24개 도구" }) {
                        CommandItem(id: mb_t_crop, label: tr! { "zh-Hans" => "裁剪画布", "zh-Hant" => "裁剪畫布", "en" => "Crop", "ja" => "切り抜き", "ko" => "캔버스 자르기" }, checked: app.canvas_controls.active_tool == CanvasTool::Crop) => app.select_tool(CanvasTool::Crop)
                        CommandItem(id: mb_t_v, label: tr! { "zh-Hans" => "图层移动 (V)", "zh-Hant" => "圖層移動 (V)", "en" => "Layer Adjust (V)", "ja" => "レイヤー移動 (V)", "ko" => "레이어 이동 (V)" }, checked: app.canvas_controls.active_tool == CanvasTool::LayerAdjust) => app.select_tool(CanvasTool::LayerAdjust)
                        CommandItem(id: mb_t_b, label: tr! { "zh-Hans" => "画笔 (B)", "zh-Hant" => "畫筆 (B)", "en" => "Pen (B)", "ja" => "ペン (B)", "ko" => "펜 (B)" }, checked: app.canvas_controls.active_tool == CanvasTool::Pen) => app.select_tool(CanvasTool::Pen)
                        CommandItem(id: mb_t_y, label: tr! { "zh-Hans" => "透视笔 (Y)", "zh-Hant" => "透視筆 (Y)", "en" => "Perspective Pen (Y)", "ja" => "パースペン (Y)", "ko" => "투시 펜 (Y)" }, checked: app.canvas_controls.active_tool == CanvasTool::PerspectivePen) => app.select_tool(CanvasTool::PerspectivePen)
                        CommandItem(id: mb_t_j, label: tr! { "zh-Hans" => "喷枪 (A)", "zh-Hant" => "噴槍 (A)", "en" => "Spray (A)", "ja" => "エアブラシ (A)", "ko" => "에어브러시 (A)" }, checked: app.canvas_controls.active_tool == CanvasTool::Spray) => app.select_tool(CanvasTool::Spray)
                        CommandItem(id: mb_t_sc, label: tr! { "zh-Hans" => "散布 (Shift+A)", "zh-Hant" => "散布 (Shift+A)", "en" => "Scatter (Shift+A)", "ja" => "散布 (Shift+A)", "ko" => "분산 (Shift+A)" }, checked: app.canvas_controls.active_tool == CanvasTool::Scatter) => app.select_tool(CanvasTool::Scatter)
                        CommandItem(id: mb_t_u, label: tr! { "zh-Hans" => "涂抹 (J)", "zh-Hant" => "塗抹 (J)", "en" => "Smudge (J)", "ja" => "指先 (J)", "ko" => "문지르기 (J)" }, checked: app.canvas_controls.active_tool == CanvasTool::Smudge) => app.select_tool(CanvasTool::Smudge)
                        CommandItem(id: mb_t_grab, label: tr! { "zh-Hans" => "拖拽", "zh-Hant" => "拖曳", "en" => "Grab Warp", "ja" => "引き伸ばし", "ko" => "당기기" }, checked: app.canvas_controls.active_tool == CanvasTool::Grab) => app.select_tool(CanvasTool::Grab)
                        CommandItem(id: mb_t_l, label: tr! { "zh-Hans" => "液化", "zh-Hant" => "液化", "en" => "Liquify", "ja" => "ゆがみ", "ko" => "유동화" }, checked: app.canvas_controls.active_tool == CanvasTool::Liquify) => app.select_tool(CanvasTool::Liquify)
                        CommandItem(id: mb_t_c, label: tr! { "zh-Hans" => "曲线笔 (Shift+C)", "zh-Hant" => "曲線筆 (Shift+C)", "en" => "Curve Brush (Shift+C)", "ja" => "曲線ブラシ (Shift+C)", "ko" => "곡선 브러시 (Shift+C)" }, checked: app.canvas_controls.active_tool == CanvasTool::CurvePen) => app.select_tool(CanvasTool::CurvePen)
                        CommandItem(id: mb_t_p, label: tr! { "zh-Hans" => "钢笔 (P)", "zh-Hant" => "鋼筆 (P)", "en" => "Pen Tool (P)", "ja" => "ペン (P)", "ko" => "펜 도구 (P)" }, checked: app.canvas_controls.active_tool == CanvasTool::VectorPen) => app.select_tool(CanvasTool::VectorPen)
                        CommandItem(id: mb_t_r, label: tr! { "zh-Hans" => "形状 (U)", "zh-Hant" => "形狀 (U)", "en" => "Shape (U)", "ja" => "図形 (U)", "ko" => "도형 (U)" }, checked: app.canvas_controls.active_tool == CanvasTool::Shape) => app.select_tool(CanvasTool::Shape)
                        CommandItem(id: mb_t_e, label: tr! { "zh-Hans" => "橡皮擦 (E)", "zh-Hant" => "橡皮擦 (E)", "en" => "Eraser (E)", "ja" => "消しゴム (E)", "ko" => "지우개 (E)" }, checked: app.canvas_controls.active_tool == CanvasTool::Eraser) => app.select_tool(CanvasTool::Eraser)
                        CommandItem(id: mb_t_ie, label: tr! { "zh-Hans" => "交叉线橡皮 (Shift+E)", "zh-Hant" => "交叉線橡皮 (Shift+E)", "en" => "Intersect Eraser (Shift+E)", "ja" => "交差線消しゴム (Shift+E)", "ko" => "교차선 지우개 (Shift+E)" }, checked: app.canvas_controls.active_tool == CanvasTool::IntersectEraser) => app.select_tool(CanvasTool::IntersectEraser)
                        CommandItem(id: mb_t_g, label: tr! { "zh-Hans" => "油漆桶 (G)", "zh-Hant" => "油漆桶 (G)", "en" => "Bucket (G)", "ja" => "塗りつぶし (G)", "ko" => "채우기 (G)" }, checked: app.canvas_controls.active_tool == CanvasTool::Bucket) => app.select_tool(CanvasTool::Bucket)
                        CommandItem(id: mb_t_ef, label: tr! { "zh-Hans" => "围住涂抹 (Shift+G)", "zh-Hant" => "圍住塗抹 (Shift+G)", "en" => "Enclose and Fill (Shift+G)", "ja" => "囲って塗る (Shift+G)", "ko" => "에워싸고 칠하기 (Shift+G)" }, checked: app.canvas_controls.active_tool == CanvasTool::EncloseFill) => app.select_tool(CanvasTool::EncloseFill)
                        CommandItem(id: mb_t_w, label: tr! { "zh-Hans" => "魔棒 (W)", "zh-Hant" => "魔棒 (W)", "en" => "Magic Wand (W)", "ja" => "自動選択 (W)", "ko" => "자동 선택 (W)" }, checked: app.canvas_controls.active_tool == CanvasTool::MagicWand) => app.select_tool(CanvasTool::MagicWand)
                        CommandItem(id: mb_t_i, label: tr! { "zh-Hans" => "吸管 (I)", "zh-Hant" => "吸管 (I)", "en" => "Eyedropper (I)", "ja" => "スポイト (I)", "ko" => "스포이드 (I)" }, checked: app.canvas_controls.active_tool == CanvasTool::Eyedropper) => app.select_tool(CanvasTool::Eyedropper)
                        CommandItem(id: mb_t_m, label: tr! { "zh-Hans" => "选区 (M)", "zh-Hant" => "選區 (M)", "en" => "Selection (M)", "ja" => "選択範囲 (M)", "ko" => "선택 영역 (M)" }, checked: app.canvas_controls.active_tool == CanvasTool::Selection) => app.select_tool(CanvasTool::Selection)
                        CommandItem(id: mb_t_lasso, label: tr! { "zh-Hans" => "套索 (L)", "zh-Hant" => "套索 (L)", "en" => "Lasso (L)", "ja" => "投げ縄 (L)", "ko" => "올가미 (L)" }, checked: app.canvas_controls.active_tool == CanvasTool::Lasso) => app.select_tool(CanvasTool::Lasso)
                        CommandItem(id: mb_t_s, label: tr! { "zh-Hans" => "选区笔 (S)", "zh-Hant" => "選區筆 (S)", "en" => "Selection Pen (S)", "ja" => "選択ペン (S)", "ko" => "선택 펜 (S)" }, checked: app.canvas_controls.active_tool == CanvasTool::SelectionPen) => app.select_tool(CanvasTool::SelectionPen)
                        CommandItem(id: mb_t_t, label: tr! { "zh-Hans" => "文本 (T)", "zh-Hant" => "文字 (T)", "en" => "Text (T)", "ja" => "テキスト (T)", "ko" => "텍스트 (T)" }, checked: app.canvas_controls.active_tool == CanvasTool::Text) => app.select_tool(CanvasTool::Text)
                        CommandItem(id: mb_t_h, label: tr! { "zh-Hans" => "抓手 (H)", "zh-Hant" => "抓手 (H)", "en" => "Hand (H)", "ja" => "手のひら (H)", "ko" => "손바닥 (H)" }, checked: app.canvas_controls.active_tool == CanvasTool::Hand) => app.select_tool(CanvasTool::Hand)
                        CommandItem(id: mb_t_o, label: tr! { "zh-Hans" => "旋转视图 (R)", "zh-Hant" => "旋轉檢視 (R)", "en" => "Rotate View (R)", "ja" => "回転 (R)", "ko" => "화면 회전 (R)" }, checked: app.canvas_controls.active_tool == CanvasTool::Rotate) => app.select_tool(CanvasTool::Rotate)
                    }
                    Divider
                    CommandItem(id: mb_brush_lib, label: tr! { "zh-Hans" => "笔刷库管理…", "zh-Hant" => "筆刷庫管理…", "en" => "Brush Library…", "ja" => "ブラシライブラリ…", "ko" => "브러시 라이브러리…" }) => app.open_dialog(DialogKind::BrushLibrary)
                    CommandItem(id: mb_brush_ed, label: tr! { "zh-Hans" => "笔刷编辑器…", "zh-Hant" => "筆刷編輯器…", "en" => "Brush Editor…", "ja" => "ブラシエディター…", "ko" => "브러시 편집기…" }) => app.begin_edit_brush(app.selected_brush_id)
                    CommandItem(id: mb_font_pick, label: tr! { "zh-Hans" => "系统字体选择…", "zh-Hant" => "系統字體選擇…", "en" => "Font Picker…", "ja" => "フォント選択…", "ko" => "글꼴 선택…" }) => app.open_dialog(DialogKind::FontPicker)
                    if app.plugins.has_menu_text {
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "text" {
                                CommandItem(
                                    id: mb_plg_text_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                    if app.features.palette_area {
                        CommandMenu(label: tr! { "zh-Hans" => "调色盘", "zh-Hant" => "調色盤", "en" => "Palette", "ja" => "パレット", "ko" => "팔레트" }) {
                            CommandItem(
                                id: mb_pal_win,
                                label: tr! { "zh-Hans" => "浮动调色盘", "zh-Hant" => "浮動調色盤", "en" => "Floating Palette", "ja" => "フローティングパレット", "ko" => "플로팅 팔레트" },
                            ) => windows.palette_window.open()
                            Divider
                            CommandItem(
                                id: mb_pal_extract,
                                label: tr! { "zh-Hans" => "取色当前画布生成调色盘…", "zh-Hant" => "取色目前畫布產生調色盤…", "en" => "Extract Palette from Canvas…", "ja" => "キャンバスからパレットを抽出…", "ko" => "현재 캔버스에서 팔레트 추출…" },
                            ) => app.extract_palette_from_canvas(8)
                            CommandItem(
                                id: mb_pal_gradient,
                                label: tr! { "zh-Hans" => "使用当前颜色生成渐变调色盘", "zh-Hant" => "使用目前顏色產生漸層調色盤", "en" => "Generate Gradient Palette", "ja" => "描画色からグラデーションパレットを生成", "ko" => "현재 색상으로 그라데이션 팔레트 생성" },
                            ) => app.generate_gradient_palette()
                            CommandItem(
                                id: mb_pal_import,
                                label: tr! { "zh-Hans" => "导入调色盘…", "zh-Hant" => "匯入調色盤…", "en" => "Import Palette…", "ja" => "パレットを読み込み…", "ko" => "팔레트 가져오기…" },
                                pick: draft.palette_import_file,
                                files: ".gpl .ase .aseprite .json",
                            ) => draft.palette_pick_trigger.add(1)
                            Divider
                            CommandItem(
                                id: mb_palette_mgr,
                                label: tr! { "zh-Hans" => "调色盘管理…", "zh-Hant" => "調色盤管理…", "en" => "Palette Manager…", "ja" => "パレット管理…", "ko" => "팔레트 관리…" },
                            ) => draft.palette_dialog_open.set(true)
                            if app.plugins.has_menu_palette {
                                Divider
                                ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                    if item.target_menu == "palette" {
                                        CommandItem(
                                            id: mb_plg_palette_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }
                    CommandMenu(label: tr! { "zh-Hans" => "参考图像", "zh-Hant" => "參考圖像", "en" => "Reference Images", "ja" => "参照画像", "ko" => "레퍼런스 이미지" }) {
                        CommandItem(
                            id: mb_ref_snap,
                            label: tr! { "zh-Hans" => "创建参考图像", "zh-Hant" => "建立參考圖像", "en" => "Create Reference Image", "ja" => "参照画像を作成", "ko" => "레퍼런스 이미지 만들기" },
                            shortcut: app.keymap.mb_ref_snap,
                        ) => app.add_reference_from_canvas()
                        CommandItem(
                            id: mb_ref_file,
                            label: tr! { "zh-Hans" => "导入参考图像…", "zh-Hant" => "匯入參考圖像…", "en" => "Import Reference Image…", "ja" => "参照画像を読み込み…", "ko" => "레퍼런스 이미지 가져오기…" },
                            shortcut: app.keymap.mb_ref_file,
                            pick: draft.ref_image_file,
                            files: "picture",
                        ) => draft.ref_pick_trigger.add(1)
                        Divider
                        CommandItem(
                            id: mb_ref_open_win,
                            label: tr! { "zh-Hans" => "打开参考图像浮窗", "zh-Hant" => "開啟參考圖像浮動視窗", "en" => "Open Reference Window", "ja" => "参照画像ウィンドウを開く", "ko" => "레퍼런스 창 열기" },
                        ) => windows.reference_window.open()
                        if app.plugins.has_menu_reference {
                            Divider
                            ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                                if item.target_menu == "reference" {
                                    if item.plugin_id == "minecraft-bedrock-3d" && item.action_id == "import_model" {
                                        CommandItem(
                                            id: mb_plugin_import_bedrock,
                                            label: item.label,
                                            pick: draft.plugin_bedrock_import_file,
                                            files: ".json",
                                        ) => draft.plugin_bedrock_import_trigger.add(1)
                                    } else {
                                        CommandItem(
                                            id: mb_plg_ref_item,
                                            label: item.label,
                                        ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                                    }
                                }
                            }
                        }
                    }
                    if app.plugins.has_menu_tools {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "tools" {
                                CommandItem(
                                    id: mb_plg_tools_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 9. Plugins menu (manager only — plugin actions register into native host menus)
                CommandMenu(label: tr! { "zh-Hans" => "插件", "zh-Hant" => "外掛", "en" => "Plugins", "ja" => "プラグイン", "ko" => "플러그인" }) {
                    CommandItem(
                        id: mb_plugin_manager,
                        label: tr! { "zh-Hans" => "插件管理…", "zh-Hant" => "外掛管理…", "en" => "Plugin Manager…", "ja" => "プラグイン管理…", "ko" => "플러그인 관리…" },
                        enabled: app.features.plugins,
                    ) => app.open_dialog(DialogKind::PluginManager)
                }

                // 10. View menu
                CommandMenu(role: view) {
                    CommandItem(
                        id: mb_reset_view,
                        label: tr! { "zh-Hans" => "复位视图", "zh-Hant" => "重設檢視", "en" => "Reset View", "ja" => "表示をリセット", "ko" => "보기 초기화" },
                        shortcut: "cmd+0",
                    ) => app.reset_view()
                    Divider
                    CommandItem(
                        id: mb_pixel_grid,
                        label: tr! { "zh-Hans" => "像素网格", "zh-Hant" => "像素網格", "en" => "Pixel Grid", "ja" => "ピクセルグリッド", "ko" => "픽셀 격자" },
                        checked: app.view.pixel_grid_visible,
                    ) => app.toggle_pixel_grid()
                    CommandItem(
                        id: mb_bw_proof,
                        label: tr! { "zh-Hans" => "黑白校色预览", "zh-Hant" => "黑白校色預覽", "en" => "Black & White Proof", "ja" => "グレースケール校正", "ko" => "흑백 교정" },
                        checked: app.view.black_white_preview,
                    ) => app.toggle_black_white_preview()
                    CommandItem(
                        id: mb_mirror,
                        label: tr! { "zh-Hans" => "水平镜像预览", "zh-Hant" => "水平鏡像預覽", "en" => "Mirror Preview", "ja" => "左右反転表示", "ko" => "좌우 반전 보기" },
                        checked: app.view.mirror_preview,
                    ) => app.toggle_mirror_preview()
                    CommandItem(
                        id: mb_tile,
                        label: tr! { "zh-Hans" => "无缝平铺预览", "zh-Hant" => "無縫平鋪預覽", "en" => "Tile Preview", "ja" => "タイリング表示", "ko" => "타일 미리보기" },
                        checked: app.view.tile_preview,
                    ) => app.toggle_tile_preview()
                    CommandMenu(label: tr! { "zh-Hans" => "画布缩放过滤", "zh-Hant" => "畫布縮放過濾", "en" => "Canvas Scaling Filter", "ja" => "キャンバス補間", "ko" => "캔버스 스케일링 필터" }) {
                        CommandItem(
                            id: mb_filter_smart,
                            label: tr! { "zh-Hans" => "智能（推荐）", "zh-Hant" => "智慧（推薦）", "en" => "Smart (Recommended)", "ja" => "スマート（推奨）", "ko" => "스마트 (권장)" },
                            checked: app.preferences.canvas_filter_mode == CanvasFilterMode::Smart,
                        ) => app.set_canvas_filter_mode(CanvasFilterMode::Smart)
                        CommandItem(
                            id: mb_filter_smooth,
                            label: tr! { "zh-Hans" => "平滑", "zh-Hant" => "平滑", "en" => "Smooth", "ja" => "スムーズ", "ko" => "부드럽게" },
                            checked: app.preferences.canvas_filter_mode == CanvasFilterMode::Smooth,
                        ) => app.set_canvas_filter_mode(CanvasFilterMode::Smooth)
                        CommandItem(
                            id: mb_filter_nearest,
                            label: tr! { "zh-Hans" => "最邻近", "zh-Hant" => "最鄰近", "en" => "Nearest", "ja" => "ニアレスト", "ko" => "최근접" },
                            checked: app.preferences.canvas_filter_mode == CanvasFilterMode::Nearest,
                        ) => app.set_canvas_filter_mode(CanvasFilterMode::Nearest)
                    }
                    Divider
                    CommandMenu(label: tr! { "zh-Hans" => "透视辅助线", "zh-Hant" => "透視輔助線", "en" => "Perspective Ruler", "ja" => "パース定規", "ko" => "투시 자" }) {
                        CommandItem(id: mb_p_off, label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끄기" }, checked: app.perspective.mode == PerspectiveMode::Off) => app.set_perspective_mode(PerspectiveMode::Off)
                        CommandItem(id: mb_p_1, label: tr! { "zh-Hans" => "一点透视", "zh-Hant" => "一點透視", "en" => "1-Point", "ja" => "1点透視", "ko" => "1점 투시" }, checked: app.perspective.mode == PerspectiveMode::OnePoint) => app.set_perspective_mode(PerspectiveMode::OnePoint)
                        CommandItem(id: mb_p_2, label: tr! { "zh-Hans" => "两点透视", "zh-Hant" => "兩點透視", "en" => "2-Point", "ja" => "2点透視", "ko" => "2점 투시" }, checked: app.perspective.mode == PerspectiveMode::TwoPoint) => app.set_perspective_mode(PerspectiveMode::TwoPoint)
                        CommandItem(id: mb_p_3, label: tr! { "zh-Hans" => "三点透视", "zh-Hant" => "三點透視", "en" => "3-Point", "ja" => "3点透視", "ko" => "3점 투시" }, checked: app.perspective.mode == PerspectiveMode::ThreePoint) => app.set_perspective_mode(PerspectiveMode::ThreePoint)
                    }
                    Divider
                    CommandItem(
                        id: mb_perf_hud,
                        label: tr! { "zh-Hans" => "性能与延迟浮层", "zh-Hant" => "效能與延遲浮層", "en" => "Performance HUD", "ja" => "パフォーマンス表示", "ko" => "성능 오버레이" },
                        checked: app.canvas_controls.perf_overlay_enabled,
                    ) => app.set_perf_overlay(!app.canvas_controls.perf_overlay_enabled)
                    if app.plugins.has_menu_view {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "view" {
                                CommandItem(
                                    id: mb_plg_view_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 10. Workspace menu
                CommandMenu(label: tr! { "zh-Hans" => "工作区", "zh-Hant" => "工作區", "en" => "Workspace", "ja" => "ワークスペース", "ko" => "작업 공간" }) {
                    CommandItem(
                        id: mb_ws_flt,
                        label: tr! { "zh-Hans" => "MisaRin2 工作区", "zh-Hant" => "MisaRin2 工作區", "en" => "MisaRin2 Workspace", "ja" => "MisaRin2 ワークスペース", "ko" => "MisaRin2 작업 영역" },
                        checked: app.panels.layout == WorkspaceLayout::Floating,
                    ) => app.set_workspace_layout(WorkspaceLayout::Floating)
                    CommandItem(
                        id: mb_ws_sai,
                        label: tr! { "zh-Hans" => "SAI2 布局", "zh-Hant" => "SAI2 版面", "en" => "SAI2 Layout", "ja" => "SAI2 レイアウト", "ko" => "SAI2 레이아웃" },
                        checked: app.panels.layout == WorkspaceLayout::Sai2,
                    ) => app.set_workspace_layout(WorkspaceLayout::Sai2)
                    CommandItem(
                        id: mb_ws_csp,
                        label: tr! { "zh-Hans" => "CSP 布局", "zh-Hant" => "CSP 版面", "en" => "CSP Layout", "ja" => "CSP レイアウト", "ko" => "CSP 레이아웃" },
                        checked: app.panels.layout == WorkspaceLayout::Csp,
                    ) => app.set_workspace_layout(WorkspaceLayout::Csp)
                    Divider
                    CommandItem(
                        id: mb_p_left,
                        label: tr! { "zh-Hans" => "左侧工具栏", "zh-Hant" => "左側工具列", "en" => "Left Tool Rail", "ja" => "左ツールバー", "ko" => "왼쪽 도구 모음" },
                        checked: app.panels.left_panel_open,
                    ) => app.toggle_panel("left")
                    CommandItem(
                        id: mb_p_right,
                        label: tr! { "zh-Hans" => "右侧停靠面板", "zh-Hant" => "右側停靠面板", "en" => "Right Inspector Dock", "ja" => "右インスペクタ", "ko" => "오른쪽 패널" },
                        checked: app.panels.right_panel_open,
                    ) => app.toggle_panel("right")
                    CommandItem(
                        id: mb_p_nav,
                        label: tr! { "zh-Hans" => "导航器", "zh-Hant" => "導覽器", "en" => "Navigator", "ja" => "ナビゲーター", "ko" => "내비게이터" },
                        checked: app.panels.navigator_open,
                    ) => app.toggle_panel("navigator")
                    CommandItem(
                        id: mb_cmd_pal,
                        label: tr! { "zh-Hans" => "命令面板…", "zh-Hant" => "命令面板…", "en" => "Command Palette…", "ja" => "コマンドパレット…", "ko" => "명령 팔레트…" },
                        shortcut: app.keymap.mb_cmd_pal,
                        enabled: !app.text_tool.session_active,
                    ) => draft.command_palette_open.toggle()
                    Divider
                    CommandItem(
                        id: mb_open_onboarding,
                        label: tr! { "zh-Hans" => "首次引导…", "zh-Hant" => "首次引導…", "en" => "Setup Guide…", "ja" => "初期セットアップ…", "ko" => "초기 설정 안내…" },
                    ) => app.open_onboarding()
                    if app.plugins.has_menu_workspace {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "workspace" {
                                CommandItem(
                                    id: mb_plg_workspace_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                // 11. Window menu
                // Note: macOS SwiftUI automatically adds every `Window(...)` scene in `WindowSet`
                // (`参考图像`, `浮动调色盘`) into the system Window menu, so we must NOT duplicate
                // them here; Tools menu & sidebar entries remain available on all platforms.
                CommandMenu(role: window) {
                    CommandItem(
                        id: mb_win_actions,
                        label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                        checked: draft.desktop_inner_tab == DesktopInnerTab::Actions,
                    ) => app.open_actions_panel()
                    Divider
                    CommandItem(
                        id: mb_fullscreen,
                        label: tr! { "zh-Hans" => "切换全屏", "zh-Hant" => "切換全螢幕", "en" => "Toggle Fullscreen", "ja" => "フルスクリーン切替", "ko" => "전체 화면 전환" },
                    ) => windows.main.toggle_fullscreen()
                    if app.plugins.has_menu_window {
                        Divider
                        ForEach(items: app.plugins.enabled_menus, key: id) |item| {
                            if item.target_menu == "window" {
                                CommandItem(
                                    id: mb_plg_window_item,
                                    label: item.label,
                                ) => app.invoke_plugin_menu(item.plugin_id, item.action_id, "{}")
                            }
                        }
                    }
                }

                CommandMenu(role: about) {
                    CommandItem(
                        id: mb_about,
                        label: tr! {
                            "zh-Hans" => "关于 MisaRin2",
                            "zh-Hant" => "關於 MisaRin2",
                            "en" => "About MisaRin2",
                            "ja" => "MisaRin2 について",
                            "ko" => "MisaRin2 정보"
                        },
                    ) => app.open_dialog(DialogKind::About)
                }
            }
        }
    }
}
