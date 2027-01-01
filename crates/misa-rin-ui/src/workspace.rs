//! Unified 3-tier Studio Graphite Native responsive darkroom workspace shell:
//! - Desktop (`expanded` / `large`): compact 2-row top bar on macOS (tab strip lifted into traffic-light
//!   bar) and native horizontal `MenuBar` + 28px tab strip on Windows/Linux, 34px tool options bar,
//!   52px single-column tool rail (32×32 cells), GPU canvas, side-by-side 2-column right dock
//!   (212px Navigator/ColorWheel/Brushes + 1px divider + 236px permanent Layers), and 24px micro status bar.
//! - Tablet / iPad (`medium`): 1:1 r3/ipad.png homologous docked workspace with top-left cascading menu,
//!   50px tool rail, collapsible 244px right inspector, and 24px micro status bar.
//! - Phone / iPhone (`compact`): 1:1 r3/iphone.png single-hand folded workspace with compact top bar,
//!   info strip, 46px tool rail, quick size strip, and 4-tab bottom bar driving native `BottomSheet`s.

use crate::AppWindows;
use crate::actions_panel::*;
use crate::canvas_view::*;
use crate::dialogs::*;
use crate::menu::*;
use crate::panels::*;
use crate::sai2_workspace::*;
use crate::state::{
    CompactSheet, CspLeftTab, CspTabletTab, DesktopInnerTab, InspectorTab, Sai2StudioTab,
    Sai2TabletTab, StudioDraft,
};
use crate::tool_bar::*;
use bern::prelude::*;
use misa_rin_protocol::misarin::{
    self, BedrockModelKind, CanvasTool, DialogKind, TouchActionBarMode, WorkspaceLayout,
};

#[component]
pub fn studio_workspace(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack {
            Drop(
                id: canvas_file_drop,
                label: tr! {
                    "zh-Hans" => "拖入工程或图像文件",
                    "zh-Hant" => "拖入專案或圖像檔案",
                    "en" => "Drop Project or Image File",
                    "ja" => "プロジェクトや画像をドロップ",
                    "ko" => "프로젝트 또는 이미지 파일 놓기"
                },
                value: draft.drop_file,
                files: ".rin .psd .sai2 picture .svg .gpl .ase .aseprite",
                over: draft.drop_hover,
                opens: true,
            ) {
                Adaptive(id: studio_shell) {
                    Layout(size: expanded) {
                        desktop_workspace(app: app, windows: windows)
                    }
                    Layout(size: medium) {
                        tablet_workspace(app: app, windows: windows)
                    }
                    Layout(size: compact) {
                        phone_workspace(app: app, windows: windows)
                    }
                }
            } => draft.drop_pick_trigger.add(1)

            // Reactive file-pick & drag-drop dispatchers (monotonic triggers ensure re-picking the same path always fires)
            if let Some(src) = draft.open_file {
                Watch(value: draft.open_pick_trigger) => app.open_file(src.url)
            }
            if let Some(src) = draft.drop_file {
                Watch(value: draft.drop_pick_trigger) => app.open_file(src.url)
            }
            if let Some(src) = draft.ref_image_file {
                Watch(value: draft.ref_pick_trigger) => app.import_reference_image(src.url)
            }
            if app.panels.reference_open_revision > 0 {
                Watch(value: app.panels.reference_open_revision) => windows.reference_window.open()
            }
            if app.panels.palette_open_revision > 0 {
                Watch(value: app.panels.palette_open_revision) => windows.palette_window.open()
            }
            if app.plugins.detail_open_revision > 0 {
                Watch(value: app.plugins.detail_open_revision) => windows.plugin_detail_window.open()
            }
            if let Some(src) = draft.brush_import_file {
                Watch(value: draft.brush_import_pick_trigger) => app.import_brush_file(src.url)
            }
            if let Some(src) = draft.brush_shape_file {
                Watch(value: draft.brush_shape_pick_trigger) => app.import_brush_shape_file(src.url)
            }
            if let Some(src) = draft.brush_pattern_file {
                Watch(value: draft.brush_pattern_pick_trigger) => app.import_brush_pattern_file(src.url)
            }
            if let Some(src) = draft.palette_import_file {
                Watch(value: draft.palette_pick_trigger) => app.import_palette_file(src.url)
            }
            if let Some(src) = draft.bedrock_json_file {
                Watch(value: draft.bedrock_pick_trigger) => app.import_bedrock_model_json(src.url)
            }
            if let Some(src) = draft.plugin_install_file {
                Watch(value: draft.plugin_install_pick_trigger) => app.install_plugin_from_path(src.url)
            }
            if let Some(src) = draft.brush_upload_source_file {
                Watch(value: draft.brush_upload_source_pick_trigger) => draft.brush_upload_source_path.set(src.url)
            }
            if let Some(src) = draft.palette_upload_source_file {
                Watch(value: draft.palette_upload_source_pick_trigger) => draft.palette_upload_source_path.set(src.url)
            }
            if let Some(src) = draft.plugin_bedrock_import_file {
                Watch(value: draft.plugin_bedrock_import_trigger) => app.host3d_open_bedrock_card(BedrockModelKind::Custom, src.url)
            }
            if let Some(src) = draft.cube3d_ttf_file {
                Watch(value: draft.cube3d_ttf_pick_trigger) => app.cube3d_convert_ttf_font(src.url)
            }
            if let Some(src) = draft.cube3d_json_in {
                Watch(value: draft.cube3d_ws_pick_trigger) => app.cube3d_import_workspace_json(src.url)
            }
            if let Some(src) = draft.cube3d_mat_json_in {
                Watch(value: draft.cube3d_mat_pick_trigger) => app.cube3d_import_material_json(src.url)
            }
            if let Some(src) = draft.cube3d_texture_file {
                Watch(value: draft.cube3d_texture_pick_trigger) => app.cube3d_set_active_face_texture_path(src.url)
            }
            if let Some(src) = draft.import_shortcut_profile {
                Watch(value: draft.shortcut_import_trigger) => app.import_shortcuts(src.url)
            }
            if let Some(src) = draft.import_actions_file {
                Watch(value: draft.actions_import_pick_trigger) => app.import_actions_file(src.url)
            }
            if let Some(src) = draft.scene3d_glb_file {
                Watch(value: draft.scene3d_glb_pick_trigger) => app.import_glb_as_3d_layer(src.url)
            }
            if let Some(src) = draft.scene3d_sublayer_png_file {
                Watch(value: draft.scene3d_sublayer_png_pick_trigger) => app.scene3d_import_paint_sublayer_png(src.url)
            }
            if let Some(src) = draft.scene3d_attach_glb_file {
                Watch(value: draft.scene3d_attach_glb_pick_trigger) => app.scene3d_add_attachment_glb(src.url, "", draft.scene3d_attach_anchor)
            }

            // Actions panel reveal & modal prefill draft synchronization
            if app.actions.panel_open_revision > 0 {
                Watch(value: app.actions.panel_open_revision) => draft.desktop_inner_tab.set(DesktopInnerTab::Actions)
                Watch(value: app.actions.panel_open_revision) => draft.sai2_studio_tab.set(Sai2StudioTab::Actions)
                Watch(value: app.actions.panel_open_revision) => draft.csp_left_tab.set(CspLeftTab::Actions)
                Watch(value: app.actions.panel_open_revision) => draft.inspector_tab.set(InspectorTab::Actions)
                Watch(value: app.actions.panel_open_revision) => draft.sai2_tablet_tab.set(Sai2TabletTab::Actions)
                Watch(value: app.actions.panel_open_revision) => draft.csp_tablet_tab.set(CspTabletTab::Actions)
                Watch(value: app.actions.panel_open_revision) => draft.ipad_inspector_open.set(true)
            }
            if app.actions.modal_prefill.active {
                Watch(value: app.actions.modal_prefill.revision) => draft.new_title.set(app.actions.modal_prefill.title)
                Watch(value: app.actions.modal_prefill.revision) => draft.resize_anchor.set(app.actions.modal_prefill.anchor)
                Watch(value: app.actions.modal_prefill.revision) => draft.resize_resample.set(app.actions.modal_prefill.resample)
            }

            // Dismiss any open floating popover whenever a modal dialog opens or closes
            // so macOS NSPopover child windows never float above and block `dialog_host`.
            Watch(value: app.active_dialog) => draft.brush_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.pen_size_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.eraser_size_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.spray_size_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.text_size_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.text_typo_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.bkt_aa_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.bucket_texture_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.bucket_plaid_preset_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.bucket_plaid_tile_size_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.bucket_plaid_angle_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.enclose_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.persp_pop_open.set(false)
            Watch(value: app.active_dialog) => draft.symmetry_pop_open.set(false)

            // Auto-close Command Palette after executing commands, opening dialogs, or picking files,
            // and reset the search query whenever the palette closes.
            // Keep file-pick `Watch`ers permanently mounted outside `if draft.command_palette_open`:
            // Bern's `Watch` fires immediately on mount/appear, so mounting them conditionally inside
            // `if draft.command_palette_open` closes the palette on the same frame it opens.
            if app.panels.command_palette_close_revision > 0 {
                Watch(value: app.panels.command_palette_close_revision) => draft.command_palette_open.set(false)
            }
            if app.active_dialog != DialogKind::None {
                Watch(value: app.active_dialog) => draft.command_palette_open.set(false)
            }
            if draft.palette_dialog_open {
                Watch(value: draft.palette_dialog_open) => draft.command_palette_open.set(false)
            }
            Watch(value: draft.scene3d_glb_pick_trigger) => draft.command_palette_open.set(false)
            Watch(value: draft.palette_pick_trigger) => draft.command_palette_open.set(false)
            Watch(value: draft.ref_pick_trigger) => draft.command_palette_open.set(false)
            Watch(value: draft.plugin_bedrock_import_trigger) => draft.command_palette_open.set(false)
            if !draft.command_palette_open {
                Watch(value: draft.command_palette_open) => draft.command_query.set("")
            }

            // Permanently mounted global shortcuts (toggled via `enabled:` to avoid teardown/rebuild on modal toggle)
            workspace_shortcuts(app: app)

            // All 14+ application modals routed from engine state
            dialog_host(app: app)

            // Floating Palette Manager modal
            if app.features.palette_area && draft.palette_dialog_open {
                palette_manager_modal(app: app, windows: windows)
            }

            // Phone / Tablet Command Palette modal
            if draft.command_palette_open {
                command_palette_modal(app: app)
            }
        }
    }
}

/// Permanently mounted global tool, view-proof, color, and escape shortcuts.
/// Keeping all shortcuts mounted and toggling `enabled:` avoids destroying/rebuilding
/// 23+ shortcut views and invalidating the root `studio_workspace` tree on modal open/close.
#[component(cached)]
pub fn workspace_shortcuts(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack {
            // Global single-key tool shortcuts (all 19 tools) + 3 view proof keys + colors + command palette
            Shortcut(key: app.keymap.brush_smaller, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active && !app.free_transform.active) => app.step_brush_preset(false)
            Shortcut(key: app.keymap.brush_larger, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active && !app.free_transform.active) => app.step_brush_preset(true)
            Shortcut(key: app.keymap.tool_layer_adjust, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::LayerAdjust)
            Shortcut(key: app.keymap.tool_pen, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Pen)
            Shortcut(key: app.keymap.tool_perspective_pen, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::PerspectivePen)
            Shortcut(key: app.keymap.tool_spray, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Spray)
            Shortcut(key: app.keymap.tool_scatter, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Scatter)
            Shortcut(key: app.keymap.tool_smudge, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Smudge)
            Shortcut(key: app.keymap.tool_grab, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Grab)
            Shortcut(key: app.keymap.tool_liquify, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Liquify)
            Shortcut(key: app.keymap.tool_crop, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Crop)
            Shortcut(key: app.keymap.tool_curve_pen, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::CurvePen)
            Shortcut(key: app.keymap.tool_vector_pen, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::VectorPen)
            Shortcut(key: app.keymap.tool_shape, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Shape)
            Shortcut(key: app.keymap.tool_eraser, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Eraser)
            Shortcut(key: app.keymap.tool_intersect_eraser, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::IntersectEraser)
            Shortcut(key: app.keymap.tool_bucket, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Bucket)
            Shortcut(key: app.keymap.tool_enclose_fill, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::EncloseFill)
            Shortcut(key: app.keymap.tool_magic_wand, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::MagicWand)
            Shortcut(key: app.keymap.tool_eyedropper, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Eyedropper)
            Shortcut(key: app.keymap.tool_selection, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Selection)
            Shortcut(key: app.keymap.tool_lasso, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Lasso)
            Shortcut(key: app.keymap.tool_selection_pen, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::SelectionPen)
            Shortcut(key: app.keymap.tool_text, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Text)
            Shortcut(key: app.keymap.tool_hand, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Hand)
            Shortcut(key: app.keymap.tool_rotate, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.select_tool(CanvasTool::Rotate)
            Shortcut(key: app.keymap.pixel_grid, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.toggle_pixel_grid()
            Shortcut(key: app.keymap.grayscale, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.toggle_black_white_preview()
            Shortcut(key: app.keymap.mirror, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.toggle_mirror_preview()
            Shortcut(key: app.keymap.swap_colors, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.swap_primary_secondary_colors()
            Shortcut(key: app.keymap.reset_colors, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.reset_default_colors()
            Shortcut(key: app.keymap.mb_desel, enabled: app.selection.has_selection && !app.free_transform.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.deselect()
            if !window.menu_bar {
                Shortcut(key: app.keymap.mb_free_transform, enabled: !app.free_transform.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.begin_free_transform()
                Shortcut(key: app.keymap.mb_cut, enabled: !app.free_transform.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.cut_selection()
                Shortcut(key: app.keymap.mb_copy, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.copy_selection()
                Shortcut(key: app.keymap.mb_paste, enabled: !app.free_transform.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.paste_as_new_layer()
            }
            Shortcut(key: app.keymap.mb_select_all_layers, enabled: app.layer_count > 1 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.select_all_layers()
            Shortcut(key: app.keymap.mb_deselect_layers, enabled: app.has_multi_layer_selection && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.deselect_multi_layers()
            Shortcut(key: app.keymap.mb_layer_select_up, enabled: app.layer_count > 1 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.select_layer_step(1, false)
            Shortcut(key: app.keymap.mb_layer_select_down, enabled: app.layer_count > 1 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.select_layer_step(-1, false)
            Shortcut(key: app.keymap.mb_layer_extend_up, enabled: app.layer_count > 1 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.select_layer_step(1, true)
            Shortcut(key: app.keymap.mb_layer_extend_down, enabled: app.layer_count > 1 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.select_layer_step(-1, true)
            Shortcut(key: app.keymap.mb_del_layer, enabled: !app.crop.active && app.can_delete_selected_layers && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.free_transform.active && !app.text_tool.session_active) => app.delete_selected_layers()
            Shortcut(key: app.keymap.mb_group_layers, enabled: app.can_group_selected_layers && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.group_selected_layers()
            Shortcut(key: app.keymap.mb_ungroup_layers, enabled: app.can_ungroup_active_layer && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.ungroup_selected_layers()
            Shortcut(key: app.keymap.mb_cmd_pal, enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => draft.command_palette_open.toggle()

            Shortcut(key: "return", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.apply_crop()
            Shortcut(key: "escape", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.cancel_crop()
            Shortcut(key: "left", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(-1, 0)
            Shortcut(key: "right", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(1, 0)
            Shortcut(key: "up", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(0, -1)
            Shortcut(key: "down", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(0, 1)
            Shortcut(key: "shift+left", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(-10, 0)
            Shortcut(key: "shift+right", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(10, 0)
            Shortcut(key: "shift+up", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(0, -10)
            Shortcut(key: "shift+down", enabled: app.crop.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active) => app.nudge_crop(0, 10)
            Shortcut(key: "return", enabled: app.free_transform.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.apply_free_transform()
            Shortcut(key: "return", enabled: app.color_range_session.active && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active) => app.commit_color_range_selection()
            Shortcut(key: "escape", enabled: app.tools.bucket_drag_active) => app.cancel_bucket_drag()
            Shortcut(key: "escape", enabled: app.active_dialog != DialogKind::None && app.active_dialog != DialogKind::Filter) => app.close_dialog()
            Shortcut(key: "escape", enabled: draft.palette_dialog_open && app.active_dialog == DialogKind::None) => draft.palette_dialog_open.set(false)
            Shortcut(key: "escape", enabled: app.free_transform.active && app.active_dialog == DialogKind::None) => app.cancel_free_transform()
            Shortcut(key: "escape", enabled: app.filter_session.active && (app.active_dialog == DialogKind::None || app.active_dialog == DialogKind::Filter)) => app.cancel_filter()
            Shortcut(key: "escape", enabled: app.color_range_session.active && app.active_dialog == DialogKind::None) => app.cancel_color_range_selection()
            Shortcut(key: "escape", enabled: app.canvas_controls.active_tool == CanvasTool::Grab && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active && !app.free_transform.active && !app.filter_session.active && !app.color_range_session.active) => app.cancel_grab()
            Shortcut(key: "escape", enabled: app.canvas_controls.active_tool == CanvasTool::Text && app.text_tool.session_active && !app.text_tool.has_preedit && app.active_dialog == DialogKind::None && !draft.command_palette_open) => app.cancel_text_session()
            Shortcut(key: "cmd+return", enabled: app.canvas_controls.active_tool == CanvasTool::Text && app.text_tool.session_active && app.active_dialog == DialogKind::None && !draft.command_palette_open) => app.commit_text_session()
            Shortcut(key: "escape", enabled: app.canvas_controls.active_tool == CanvasTool::CurvePen && app.canvas_controls.curve_point_count > 0 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !app.free_transform.active && !app.filter_session.active) => app.curve_pen_clear()
            Shortcut(key: "cmd+return", enabled: app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active && !app.free_transform.active && !app.filter_session.active) => app.vector_pen_make_selection(false)
            Shortcut(key: "cmd+shift+return", enabled: app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active && !app.free_transform.active && !app.filter_session.active) => app.vector_pen_make_selection(true)
            Shortcut(key: "return", enabled: app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active && !app.free_transform.active && !app.filter_session.active) => app.vector_pen_commit()
            Shortcut(key: "delete", enabled: app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.text_tool.session_active && !app.free_transform.active && !app.filter_session.active) => app.vector_pen_delete_anchor()
            Shortcut(key: "escape", enabled: app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0 && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active && !app.free_transform.active && !app.filter_session.active) => app.vector_pen_clear()
            Shortcut(key: "delete", enabled: !app.crop.active && app.selection.has_selection && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.free_transform.active && !app.text_tool.session_active && !(app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0)) => app.delete_selection_pixels()
            Shortcut(key: "delete", enabled: !app.crop.active && !app.selection.has_selection && app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !draft.layer_rename_open && !draft.tab_rename_open && !app.free_transform.active && app.canvas_controls.active_tool != CanvasTool::Text && !app.text_tool.session_active && !(app.canvas_controls.active_tool == CanvasTool::VectorPen && app.tools.vector_pen_anchor_count > 0)) => app.clear_selected_layers()

            // Dynamic user-bound Action shortcuts
            ForEach(items: app.actions.shortcut_slots, key: action_id) |slot| {
                Shortcut(
                    key: slot.shortcut,
                    enabled: app.active_dialog == DialogKind::None && !draft.command_palette_open && !draft.palette_dialog_open && !app.text_tool.session_active,
                ) => app.play_action(slot.action_id)
            }
        }
    }
}

/// Desktop (`expanded` / `large`) darkroom workspace matching r3/pc.png:
/// - macOS: wraps the body in `Stack(under_bars: true)` to lift `document_tab_bar` into the traffic-light bar.
/// - Windows / Linux: omits `under_bars` so the native horizontal `MenuBar` stays visible in the title bar.
#[component]
pub fn desktop_workspace(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        if app.is_macos {
            Stack(under_bars: true) {
                desktop_workspace_body(app: app, windows: windows)
            }
        } else {
            desktop_workspace_body(app: app, windows: windows)
        }
    }
}

/// Shared desktop workspace body with 3 genuinely distinct studio layouts:
/// - `Floating` (MisaRin2 Workspace): left `52px` tool rail + center canvas + right 2-column dock.
/// - `Sai2`: left 2-column dock (Navigator/Layers + ColorWheel/ToolGrid/Brushes) + full right canvas.
/// - `Csp`: left tool rail + left SubTool/ColorWheel column + center canvas + right Navigator/Ref/Layers column.
#[component]
pub fn desktop_workspace_body(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            Column(gap: 0) {
                if !window.menu_bar {
                    in_app_menu_bar(app: app, windows: windows)
                    Divider
                }
                document_tab_bar(app: app, windows: windows)
                Divider
                if app.panels.layout == WorkspaceLayout::Floating {
                    tool_options_bar(app: app)
                    Divider
                }

                match app.panels.layout {
                    WorkspaceLayout::Floating => {
                        if app.panels.right_panel_open {
                            SplitPane(
                                id: main_dock_split,
                                axis: horizontal,
                                ratio: draft.main_split_ratio,
                                min_first: 480,
                                min_second: 436,
                            ) {
                                Row(gap: 0) {
                                    if app.panels.left_panel_open {
                                        left_tool_rail(app: app)
                                        Divider
                                    }
                                    canvas_stage(app: app)
                                }
                                right_desktop_dock(app: app, windows: windows)
                            }
                        } else {
                            Row(gap: 0) {
                                if app.panels.left_panel_open {
                                    left_tool_rail(app: app)
                                    Divider
                                }
                                canvas_stage(app: app)
                            }
                        }
                    }
                    WorkspaceLayout::Sai2 => {
                        if app.panels.left_panel_open && app.panels.right_panel_open {
                            SplitPane(
                                id: sai2_outer_split,
                                axis: horizontal,
                                ratio: draft.sai2_outer_split_ratio,
                                min_first: 472,
                                min_second: 480,
                            ) {
                                SplitPane(
                                    id: sai2_cols_split,
                                    axis: horizontal,
                                    ratio: draft.sai2_cols_split_ratio,
                                    min_first: 204,
                                    min_second: 260,
                                ) {
                                    sai2_nav_layers_column(app: app)
                                    sai2_studio_column(app: app, windows: windows)
                                }
                                canvas_stage(app: app)
                            }
                        } else if app.panels.left_panel_open {
                            SplitPane(
                                id: sai2_single_split,
                                axis: horizontal,
                                ratio: draft.sai2_left_split_ratio,
                                min_first: 260,
                                min_second: 480,
                            ) {
                                sai2_studio_column(app: app, windows: windows)
                                canvas_stage(app: app)
                            }
                        } else {
                            canvas_stage(app: app)
                        }
                    }
                    WorkspaceLayout::Csp => {
                        if app.panels.left_panel_open && app.panels.right_panel_open {
                            SplitPane(
                                id: csp_right_split,
                                axis: horizontal,
                                ratio: draft.csp_right_split_ratio,
                                min_first: 560,
                                min_second: 220,
                            ) {
                                Row(gap: 0) {
                                    left_tool_rail(app: app)
                                    Divider
                                    SplitPane(
                                        id: csp_left_split,
                                        axis: horizontal,
                                        ratio: draft.csp_left_split_ratio,
                                        min_first: 220,
                                        min_second: 280,
                                    ) {
                                        csp_left_dock_column(app: app, windows: windows)
                                        canvas_stage(app: app)
                                    }
                                }
                                csp_right_dock_column(app: app, windows: windows)
                            }
                        } else if app.panels.left_panel_open {
                            Row(gap: 0) {
                                left_tool_rail(app: app)
                                Divider
                                SplitPane(
                                    id: csp_left_only_split,
                                    axis: horizontal,
                                    ratio: draft.csp_left_split_ratio,
                                    min_first: 260,
                                    min_second: 480,
                                ) {
                                    csp_left_dock_column(app: app, windows: windows)
                                    canvas_stage(app: app)
                                }
                            }
                        } else if app.panels.right_panel_open {
                            SplitPane(
                                id: csp_right_only_split,
                                axis: horizontal,
                                ratio: draft.csp_right_split_ratio,
                                min_first: 480,
                                min_second: 220,
                            ) {
                                canvas_stage(app: app)
                                csp_right_dock_column(app: app, windows: windows)
                            }
                        } else {
                            canvas_stage(app: app)
                        }
                    }
                }

                Divider
                micro_status_bar(app: app)
            }
        }
    }
}

/// iPad (`medium`) homologous docked workspace matching r3/ipad.png:
/// top merged bar + tool options + 50px tool rail + canvas + collapsible 244px right dock + micro status bar.
#[component]
pub fn tablet_workspace(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            Column(gap: 0) {
                if !window.menu_bar {
                    in_app_menu_bar(app: app, windows: windows)
                    Divider
                }
                if window.touch {
                    Stack(variant: tab_strip, height: 42) {
                        Row(gap: 6, padding_x: 8, padding_y: 0, height: 42, align: center) {
                            if !window.fullscreen {
                                WindowButtons(edge: leading)
                            } else if window.menu_bar && !app.is_macos {
                                exit_fullscreen_button(windows: windows)
                            }
                            tablet_document_tab_bar(app: app, bar_height: 42.0)
                            Divider
                            tablet_top_utility_actions(app: app, is_touch: true)
                        }
                    }
                } else {
                    Stack(variant: tab_strip, height: 32) {
                        Row(gap: 4, padding_x: 6, padding_y: 0, height: 32, align: center) {
                            if !window.fullscreen {
                                WindowButtons(edge: leading)
                            } else if window.menu_bar && !app.is_macos {
                                exit_fullscreen_button(windows: windows)
                            }
                            tablet_document_tab_bar(app: app, bar_height: 32.0)
                            tablet_top_utility_actions(app: app, is_touch: false)
                        }
                    }
                }
                Divider
                if app.panels.layout == WorkspaceLayout::Floating {
                    tool_options_bar_compact(app: app)
                    Divider
                }

                match app.panels.layout {
                    WorkspaceLayout::Floating => {
                        if draft.ipad_inspector_open {
                            SplitPane(
                                id: ipad_dock_split,
                                axis: horizontal,
                                ratio: draft.ipad_split_ratio,
                                min_first: 340,
                                min_second: 244,
                            ) {
                                Row(gap: 0) {
                                    tablet_tool_rail(app: app)
                                    Divider
                                    canvas_stage(app: app)
                                }
                                right_inspector_dock(app: app, windows: windows)
                            }
                        } else {
                            Row(gap: 0) {
                                tablet_tool_rail(app: app)
                                Divider
                                canvas_stage(app: app)
                            }
                        }
                    }
                    WorkspaceLayout::Sai2 => {
                        if draft.ipad_inspector_open {
                            SplitPane(
                                id: ipad_sai2_split,
                                axis: horizontal,
                                ratio: draft.ipad_sai2_split_ratio,
                                min_first: 268,
                                min_second: 340,
                            ) {
                                sai2_tablet_left_dock(app: app, windows: windows)
                                canvas_stage(app: app)
                            }
                        } else {
                            canvas_stage(app: app)
                        }
                    }
                    WorkspaceLayout::Csp => {
                        if draft.ipad_inspector_open {
                            Row(gap: 0) {
                                tablet_tool_rail(app: app)
                                Divider
                                SplitPane(
                                    id: ipad_csp_split,
                                    axis: horizontal,
                                    ratio: draft.ipad_csp_split_ratio,
                                    min_first: 260,
                                    min_second: 340,
                                ) {
                                    csp_tablet_left_dock(app: app, windows: windows)
                                    canvas_stage(app: app)
                                }
                            }
                        } else {
                            Row(gap: 0) {
                                tablet_tool_rail(app: app)
                                Divider
                                canvas_stage(app: app)
                            }
                        }
                    }
                }

                Divider
                micro_status_bar(app: app)
            }
        }
    }
}

/// Top-right search & inspector-fold actions for the tablet (`medium`) workspace.
/// Enlarged to a 38×38 touch target (`font_size: 18`) on touch devices.
#[component]
fn tablet_top_utility_actions(
    app: misarin::Client,
    is_touch: bool,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        if is_touch {
            Row(gap: 6, padding_x: 2, padding_y: 0, height: 42, align: center) {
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
                        id: ipad_cmd_search,
                        icon: "assets/icons/search.svg",
                        font_size: 18,
                        height: 38,
                        prominence: plain,
                        variant: touch_top_tool,
                        label: tr! { "zh-Hans" => "命令搜索", "zh-Hant" => "命令搜尋", "en" => "Commands", "ja" => "コマンド", "ko" => "명령 검색" },
                    ) => draft.command_palette_open.set(true)
                }
                if draft.ipad_inspector_open {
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
                            id: ipad_toggle_inspector_on,
                            icon: "assets/icons/sidebar_right.svg",
                            font_size: 18,
                            height: 38,
                            variant: touch_top_tool_active,
                            label: tr! { "zh-Hans" => "隐藏侧栏", "zh-Hant" => "隱藏側欄", "en" => "Hide Inspector", "ja" => "インスペクタを隠す", "ko" => "패널 숨기기" },
                        ) => draft.ipad_inspector_open.toggle()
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
                            id: ipad_toggle_inspector_off,
                            icon: "assets/icons/sidebar_right.svg",
                            font_size: 18,
                            height: 38,
                            prominence: plain,
                            variant: touch_top_tool,
                            label: tr! { "zh-Hans" => "显示侧栏", "zh-Hant" => "顯示側欄", "en" => "Show Inspector", "ja" => "インスペクタを表示", "ko" => "패널 표시" },
                        ) => draft.ipad_inspector_open.toggle()
                    }
                }
            }
        } else {
            Row(gap: 4, padding_x: 0, padding_y: 0, height: 32, align: center) {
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
                        id: ipad_cmd_search_compact,
                        icon: "assets/icons/search.svg",
                        font_size: 14,
                        height: 26,
                        prominence: plain,
                        variant: sharp_tool,
                        label: tr! { "zh-Hans" => "命令搜索", "zh-Hant" => "命令搜尋", "en" => "Commands", "ja" => "コマンド", "ko" => "명령 검색" },
                    ) => draft.command_palette_open.set(true)
                }
                if draft.ipad_inspector_open {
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
                            id: ipad_toggle_inspector_on_compact,
                            icon: "assets/icons/sidebar_right.svg",
                            font_size: 14,
                            height: 26,
                            variant: sharp_tool_active,
                            label: tr! { "zh-Hans" => "隐藏侧栏", "zh-Hant" => "隱藏側欄", "en" => "Hide Inspector", "ja" => "インスペクタを隠す", "ko" => "패널 숨기기" },
                        ) => draft.ipad_inspector_open.toggle()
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
                            id: ipad_toggle_inspector_off_compact,
                            icon: "assets/icons/sidebar_right.svg",
                            font_size: 14,
                            height: 26,
                            prominence: plain,
                            variant: sharp_tool,
                            label: tr! { "zh-Hans" => "显示侧栏", "zh-Hant" => "顯示側欄", "en" => "Show Inspector", "ja" => "インスペクタを表示", "ko" => "패널 표시" },
                        ) => draft.ipad_inspector_open.toggle()
                    }
                }
            }
        }
    }
}

/// iPhone (`compact`) single-hand folded darkroom workspace matching r3/iphone.png.
#[component]
pub fn phone_workspace(
    app: misarin::Client,
    windows: AppWindows,
    #[session] draft: StudioDraft,
) -> impl View {
    ui! {
        Stack(variant: darkroom_root) {
            if app.actions.panel_open_revision > 0 {
                Watch(value: app.actions.panel_open_revision) => draft.compact_sheet.set(CompactSheet::Actions)
            }
            Column(gap: 0) {
                // Compact top bar
                Stack(variant: tab_strip, height: 40) {
                    Row(gap: 4, padding_x: 8, padding_y: 0, height: 40, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "主菜单",
                                "zh-Hant" => "主選單",
                                "en" => "Main Menu",
                                "ja" => "メインメニュー",
                                "ko" => "메인 메뉴"
                            },
                            detail: tr! {
                                "zh-Hans" => "打开文件、编辑、图像、图层、滤镜与视图等完整应用菜单。",
                                "zh-Hant" => "開啟檔案、編輯、圖像、圖層、濾鏡與檢視等完整應用選單。",
                                "en" => "Open the full application menu for File, Edit, Image, Layer, Filter, and View.",
                                "ja" => "ファイル・編集・画像・レイヤー・フィルター・表示の全メニューを開きます。",
                                "ko" => "파일, 편집, 이미지, 레이어, 필터 및 보기 등 전체 앱 메뉴를 엽니다."
                            },
                        ) {
                            compact_main_menu(app: app, windows: windows)
                        }
                        if window.fullscreen && window.menu_bar && !app.is_macos {
                            exit_fullscreen_button(windows: windows)
                        } else {
                            Text(content: app.document_title, style: caption, bold: true, lines: 1)
                        }
                        Spacer
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "撤销",
                                "zh-Hant" => "還原",
                                "en" => "Undo",
                                "ja" => "取り消す",
                                "ko" => "실행 취소"
                            },
                            keys: "cmd+z",
                            detail: tr! {
                                "zh-Hans" => "回退上一步画布绘制、变换或图层修改操作，支持多步连续撤销。",
                                "zh-Hant" => "回退上一步畫布繪製、變形或圖層修改操作，支援多步連續還原。",
                                "en" => "Revert the most recent stroke, transform, or layer change in history.",
                                "ja" => "直前の描画・変形・レイヤー変更を履歴に沿って一段階戻します。",
                                "ko" => "방금 실행한 그리기, 변형 또는 레이어 수정 작업을 이전 단계로 되돌립니다."
                            },
                        ) {
                            IconButton(
                                id: ph_undo,
                                icon: "assets/icons/undo.svg",
                                font_size: 13,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.can_undo,
                                repeat: window.touch || app.touch_assist.bar_mode == TouchActionBarMode::Always,
                                label: tr! { "zh-Hans" => "撤销", "zh-Hant" => "還原", "en" => "Undo", "ja" => "取り消す", "ko" => "실행 취소" },
                            ) => app.undo()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "重做",
                                "zh-Hant" => "重做",
                                "en" => "Redo",
                                "ja" => "やり直す",
                                "ko" => "다시 실행"
                            },
                            keys: "cmd+shift+z",
                            detail: tr! {
                                "zh-Hans" => "恢复刚刚撤销的绘制或编辑步骤，重新应用历史记录中的改动。",
                                "zh-Hant" => "恢復剛剛還原的繪製或編輯步驟，重新套用歷史記錄中的改動。",
                                "en" => "Reapply the most recently undone drawing or editing action.",
                                "ja" => "直前に取り消した描画や編集操作を履歴から再び適用します。",
                                "ko" => "방금 취소한 그리기 또는 편집 단계를 기록에서 다시 적용합니다."
                            },
                        ) {
                            IconButton(
                                id: ph_redo,
                                icon: "assets/icons/redo.svg",
                                font_size: 13,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                enabled: app.can_redo,
                                repeat: window.touch || app.touch_assist.bar_mode == TouchActionBarMode::Always,
                                label: tr! { "zh-Hans" => "重做", "zh-Hant" => "重做", "en" => "Redo", "ja" => "やり直す", "ko" => "다시 실행" },
                            ) => app.redo()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "水平镜像预览",
                                "zh-Hant" => "水平鏡像預覽",
                                "en" => "Horizontal Mirror Preview",
                                "ja" => "左右反転プレビュー",
                                "ko" => "좌우 반전 미리보기"
                            },
                            keys: app.keymap.mirror,
                            detail: tr! {
                                "zh-Hans" => "左右翻转画布显示用于检查构图与人体比例，不改变实际像素。",
                                "zh-Hant" => "左右翻轉畫布顯示用於檢查構圖與人體比例，不改變實際像素。",
                                "en" => "Flip the canvas display horizontally to check balance and anatomy without altering pixels.",
                                "ja" => "ピクセルを変更せず表示だけ左右反転し、構図やデッサンの崩れを確認します。",
                                "ko" => "실제 픽셀을 바꾸지 않고 화면만 좌우 반전해 구도와 인체 균형을 점검합니다."
                            },
                        ) {
                            IconButton(
                                id: ph_mirror,
                                icon: "assets/icons/mirror_h.svg",
                                font_size: 13,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "水平镜像", "zh-Hant" => "水平鏡像", "en" => "Mirror", "ja" => "左右反転", "ko" => "좌우반전" },
                            ) => app.toggle_mirror_preview()
                        }
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "导出作品",
                                "zh-Hant" => "匯出作品",
                                "en" => "Export Artwork",
                                "ja" => "作品を書き出す",
                                "ko" => "작품 내보내기"
                            },
                            keys: app.keymap.mb_export,
                            detail: tr! {
                                "zh-Hans" => "打开导出设置，将当前画布导出为 PNG、WebP 或矢量 SVG 成品图。",
                                "zh-Hant" => "開啟匯出設定，將目前畫布匯出為 PNG、WebP 或向量 SVG 成品圖。",
                                "en" => "Open export settings to save the canvas as PNG, WebP, or vector SVG.",
                                "ja" => "書き出し設定を開き、PNG・WebP・ベクター SVG 形式で出力します。",
                                "ko" => "내보내기 설정을 열어 현재 캔버스를 PNG, WebP 또는 SVG 이미지로 저장합니다."
                            },
                        ) {
                            IconButton(
                                id: ph_export,
                                icon: "assets/icons/export.svg",
                                font_size: 13,
                                height: 26,
                                prominence: plain,
                                variant: sharp_tool,
                                label: tr! { "zh-Hans" => "导出", "zh-Hant" => "匯出", "en" => "Export", "ja" => "書き出し", "ko" => "내보내기" },
                            ) => app.open_dialog(DialogKind::Export)
                        }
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
                                id: ph_cmd,
                                icon: "assets/icons/search.svg",
                                font_size: 17,
                                height: 34,
                                prominence: plain,
                                variant: touch_top_tool,
                                label: tr! { "zh-Hans" => "命令搜索", "zh-Hant" => "命令搜尋", "en" => "Search", "ja" => "検索", "ko" => "검색" },
                            ) => draft.command_palette_open.set(true)
                        }
                    }
                }
                Divider

                // Compact sub-info strip (zoom · resolution | FPS · stroke latency | tool)
                Stack(variant: status_strip, height: 22) {
                    Row(gap: 6, padding_x: 8, padding_y: 0, height: 22, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "{z}× · {w}×{h}",
                                "zh-Hant" => "{z}× · {w}×{h}",
                                "en" => "{z}× · {w}×{h}",
                                "ja" => "{z}× · {w}×{h}",
                                "ko" => "{z}× · {w}×{h}";
                                z: app.view.zoom,
                                w: app.canvas_width,
                                h: app.canvas_height
                            },
                            style: code,
                            emphasis: secondary,
                            lines: 1,
                        )
                        Divider
                        phone_performance_text(app: app)
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{t}",
                                "zh-Hant" => "{t}",
                                "en" => "{t}",
                                "ja" => "{t}",
                                "ko" => "{t}";
                                t: app.canvas_controls.active_tool
                            },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                    }
                }
                Divider

                Row(gap: 0) {
                    compact_tool_rail(app: app)
                    Divider
                    canvas_stage(app: app)
                }

                Divider

                // Compact inline brush size slider strip matching r3/iphone.png
                Stack(variant: tool_strip, height: 28) {
                    Row(gap: 8, padding_x: 10, padding_y: 0, height: 28, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "尺寸", "zh-Hant" => "尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                            style: caption2,
                            emphasis: secondary,
                            lines: 1,
                        )
                        if app.canvas_controls.active_tool == CanvasTool::Grab {
                            Slider(
                                id: ph_grab_sz,
                                label: tr! { "zh-Hans" => "拖拽尺寸", "zh-Hant" => "拖曳尺寸", "en" => "Grab Size", "ja" => "引き伸ばしサイズ", "ko" => "당기기 크기" },
                                label_hidden: true,
                                current: app.tools.grab_size_pos,
                                continuous: true,
                                min: 0,
                                max: 100,
                                step: 0.1,
                            ) => app.set_grab_size_pos(app.tools.grab_size_pos)
                            Text(
                                content: tr! { "zh-Hans" => "{v}px", "zh-Hant" => "{v}px", "en" => "{v}px", "ja" => "{v}px", "ko" => "{v}px"; v: app.brush_size_display.label },
                                style: code,
                                lines: 1,
                            )
                        } else {
                            Tooltip(
                                content: tr! {
                                    "zh-Hans" => "笔刷尺寸",
                                    "zh-Hant" => "筆刷尺寸",
                                    "en" => "Brush Size",
                                    "ja" => "ブラシサイズ",
                                    "ko" => "브러시 크기"
                                },
                                detail: tr! {
                                    "zh-Hans" => "拖动调节当前画笔直径像素大小，方便单手绘画时快速改变线宽。",
                                    "zh-Hant" => "拖曳調節目前畫筆直徑像素大小，方便單手繪畫時快速改變線寬。",
                                    "en" => "Drag to adjust the active brush diameter in pixels for fast single-hand stroke width control.",
                                    "ja" => "ドラッグで現在のブラシ径（px）を調整し、片手操作でも素早く線幅を変えます。",
                                    "ko" => "드래그하여 현재 브러시 픽셀 직경을 조절하고 한 손 작업 중 빠르게 선 굵기를 바꿉니다."
                                },
                            ) {
                                Slider(
                                    id: ph_pen_sz,
                                    label: tr! { "zh-Hans" => "笔刷尺寸", "zh-Hant" => "筆刷尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                                    label_hidden: true,
                                    current: app.tools.pen_size,
                                    continuous: true,
                                    min: 1,
                                    max: 200,
                                    step: 1,
                                ) => app.set_pen_size(app.tools.pen_size)
                            }
                            Text(
                                content: tr! { "zh-Hans" => "{v}px", "zh-Hant" => "{v}px", "en" => "{v}px", "ja" => "{v}px", "ko" => "{v}px"; v: app.tools.pen_size },
                                style: code,
                                lines: 1,
                            )
                        }
                    }
                }
                Divider

                // 4-tab homologous bottom dock bar driving native BottomSheets
                Stack(variant: status_strip, height: 38) {
                    Row(gap: 0, padding_x: 4, padding_y: 0, height: 38, align: center) {
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "笔刷与参数面板",
                                "zh-Hant" => "筆刷與參數面板",
                                "en" => "Brushes & Tool Options",
                                "ja" => "ブラシ・ツール設定",
                                "ko" => "브러시 및 도구 설정"
                            },
                            detail: tr! {
                                "zh-Hans" => "展开底部抽屉，调节当前工具参数并切换常用笔刷预设。",
                                "zh-Hant" => "展開底部抽屜，調節目前工具參數並切換常用筆刷預設。",
                                "en" => "Open the bottom sheet to adjust active tool parameters and switch brush presets.",
                                "ja" => "ボトムシートを開き、現在のツール設定や常用ブラシプリセットを切り替えます。",
                                "ko" => "하단 시트를 열어 현재 도구 매개변수를 조절하고 브러시 프리셋을 전환합니다."
                            },
                        ) {
                            Button(
                                id: ph_sheet_tool,
                                label: tr! { "zh-Hans" => "笔刷", "zh-Hant" => "筆刷", "en" => "Brush", "ja" => "ブラシ", "ko" => "브러시" },
                                width: fill,
                                height: 32,
                                variant: bare_tab_active,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "笔刷", "zh-Hant" => "筆刷", "en" => "Brush", "ja" => "ブラシ", "ko" => "브러시" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => draft.compact_sheet.set(CompactSheet::ToolParams)
                        }
                        Divider
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "色轮与取色面板",
                                "zh-Hant" => "色輪與取色面板",
                                "en" => "Color Wheel & Swatches",
                                "ja" => "カラーホイール・色選択",
                                "ko" => "색상환 및 색상 패널"
                            },
                            detail: tr! {
                                "zh-Hans" => "展开底部抽屉，使用 HSV 色轮、赛璐璐快捷色块与调色滑块选色。",
                                "zh-Hant" => "展開底部抽屜，使用 HSV 色輪、賽璐璐快捷色塊與調色滑桿選色。",
                                "en" => "Open the bottom sheet to pick colors with the HSV wheel, cel swatches, and sliders.",
                                "ja" => "ボトムシートを開き、HSV 色輪・トレース線色見本・スライダーで色を選びます。",
                                "ko" => "하단 시트를 열어 HSV 색상환, 셀 색상칩 및 슬라이더로 색상을 선택합니다."
                            },
                        ) {
                            Button(
                                id: ph_sheet_color,
                                label: tr! { "zh-Hans" => "颜色", "zh-Hant" => "顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                width: fill,
                                height: 32,
                                variant: bare_tab_active,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "颜色", "zh-Hant" => "顏色", "en" => "Color", "ja" => "カラー", "ko" => "색상" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => draft.compact_sheet.set(CompactSheet::Color)
                        }
                        Divider
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "图层管理面板",
                                "zh-Hant" => "圖層管理面板",
                                "en" => "Layers Panel",
                                "ja" => "レイヤー管理パネル",
                                "ko" => "레이어 관리 패널"
                            },
                            detail: tr! {
                                "zh-Hans" => "展开底部抽屉，管理图层显隐、混合模式、不透明度与层级排序。",
                                "zh-Hant" => "展開底部抽屜，管理圖層顯隱、混合模式、不透明度與層級排序。",
                                "en" => "Open the bottom sheet to manage layer visibility, blend modes, opacity, and stacking order.",
                                "ja" => "ボトムシートを開き、レイヤーの表示・合成モード・不透明度・順序を管理します。",
                                "ko" => "하단 시트를 열어 레이어 표시, 블렌드 모드, 불투명도 및 순서를 관리합니다."
                            },
                        ) {
                            Button(
                                id: ph_sheet_layers,
                                label: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                width: fill,
                                height: 32,
                                variant: bare_tab_active,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "图层", "zh-Hant" => "圖層", "en" => "Layers", "ja" => "レイヤー", "ko" => "레이어" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => draft.compact_sheet.set(CompactSheet::Layers)
                        }
                        Divider
                        Tooltip(
                            content: tr! {
                                "zh-Hans" => "参考与导航面板",
                                "zh-Hant" => "參考與導覽面板",
                                "en" => "Reference & Navigator",
                                "ja" => "資料・ナビゲーター",
                                "ko" => "참고 및 내비게이터"
                            },
                            detail: tr! {
                                "zh-Hans" => "展开底部抽屉，查看导航器、参考图卡片与透视尺设置。",
                                "zh-Hant" => "展開底部抽屜，檢視導覽器、參考圖卡片與透視尺設定。",
                                "en" => "Open the bottom sheet for the navigator, reference cards, and perspective ruler.",
                                "ja" => "ボトムシートを開き、ナビゲーター・参照画像・パース定規を操作します。",
                                "ko" => "하단 시트를 열어 내비게이터, 참고 이미지 및 투시 자를 조작합니다."
                            },
                        ) {
                            Button(
                                id: ph_sheet_3d,
                                label: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                                width: fill,
                                height: 32,
                                variant: bare_tab_active,
                            ) {
                                Text(
                                    content: tr! { "zh-Hans" => "画布", "zh-Hant" => "畫布", "en" => "Canvas", "ja" => "キャンバス", "ko" => "캔버스" },
                                    font_size: 12,
                                    lines: 1,
                                )
                            } => draft.compact_sheet.set(CompactSheet::Canvas3d)
                        }
                        Divider
                        Button(
                            id: ph_sheet_actions,
                            label: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                            width: fill,
                            height: 32,
                            variant: bare_tab_active,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "动作", "zh-Hant" => "動作", "en" => "Actions", "ja" => "アクション", "ko" => "액션" },
                                font_size: 12,
                                lines: 1,
                            )
                        } => draft.compact_sheet.set(CompactSheet::Actions)
                    }
                }

                if draft.compact_sheet != CompactSheet::None {
                    BottomSheet(detents: both, drag_indicator: true) {
                        Column(gap: 0) {
                            Stack(variant: dock_panel) {
                                Column(gap: 8, padding: 12) {
                                    Row(gap: 8, align: center) {
                                        Text(
                                            content: tr! { "zh-Hans" => "{s}", "zh-Hant" => "{s}", "en" => "{s}", "ja" => "{s}", "ko" => "{s}"; s: draft.compact_sheet },
                                            style: headline,
                                        )
                                        Spacer
                                        Tooltip(
                                            content: tr! {
                                                "zh-Hans" => "关闭面板",
                                                "zh-Hant" => "關閉面板",
                                                "en" => "Close Panel",
                                                "ja" => "パネルを閉じる",
                                                "ko" => "패널 닫기"
                                            },
                                            detail: tr! {
                                                "zh-Hans" => "收起当前底部功能抽屉，返回全屏画布绘画视野。",
                                                "zh-Hant" => "收合目前底部功能抽屜，返回全螢幕畫布繪畫視野。",
                                                "en" => "Dismiss the active bottom sheet and return to the full canvas workspace.",
                                                "ja" => "現在開いているボトムシートを閉じてキャンバス表示へ戻ります。",
                                                "ko" => "현재 열린 하단 시트를 닫고 전체 캔버스 작업 화면으로 돌아갑니다."
                                            },
                                        ) {
                                            IconButton(
                                                id: ph_sheet_close,
                                                icon: "xmark",
                                                prominence: plain,
                                                variant: sharp_tool,
                                                label: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Close", "ja" => "閉じる", "ko" => "닫기" },
                                            ) => draft.compact_sheet.set(CompactSheet::None)
                                        }
                                    }
                                    Divider
                                    // The layer stack and brush panel each own their vertical scroller.
                                    // Give them a bounded viewport instead of nesting scrollers.
                                    if draft.compact_sheet == CompactSheet::Layers {
                                        Column(gap: 0, height: 358) {
                                            layers_panel(app: app)
                                        }
                                    } else if draft.compact_sheet == CompactSheet::ToolParams {
                                        Column(gap: 0, height: 358) {
                                            tool_options_bar_compact(app: app)
                                            if app.features.favorite_brushes_area {
                                                Divider
                                                brush_quick_panel(app: app)
                                            }
                                        }
                                    } else {
                                        ScrollView(indicators: hidden) {
                                            Column(gap: 8) {
                                                match draft.compact_sheet {
                                                    CompactSheet::None => {}
                                                    CompactSheet::ToolParams => {}
                                                    CompactSheet::Color => {
                                                        color_wheel_section(app: app, windows: windows)
                                                    }
                                                    CompactSheet::Layers => {}
                                                    CompactSheet::Canvas3d => {
                                                        navigator_section(app: app)
                                                        Divider
                                                        reference_and_3d_panel(app: app, windows: windows)
                                                    }
                                                    CompactSheet::Actions => {
                                                        actions_panel(app: app)
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } => draft.compact_sheet.set(CompactSheet::None)
                }
            }
        }
    }
}

/// Bottom 26px micro status bar matching r3/pc.png & r3/ipad.png:
/// `{zoom}× · {w} × {h} px · {deg}°` | `历史 {u}/{r}` | FPS · frame interval · stroke latency | status notice | right bare `色卡` `双栏`.
#[component(cached)]
pub fn micro_status_bar(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Stack(variant: status_strip, height: 26) {
            Row(gap: 10, padding_x: 10, padding_y: 0, height: 26, align: center) {
                ScrollView(axis: horizontal, indicators: hidden, wheel: cross, drag_scroll: true, clip: true) {
                    Row(gap: 10, height: 26, align: center) {
                        if app.crop.active {
                            Text(content: app.crop.size_label, style: code, font_size: 11, lines: 1)
                        } else {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "{z}× · {w} × {h} px · {deg}°",
                                    "zh-Hant" => "{z}× · {w} × {h} px · {deg}°",
                                    "en" => "{z}× · {w} × {h} px · {deg}°",
                                    "ja" => "{z}× · {w} × {h} px · {deg}°",
                                    "ko" => "{z}× · {w} × {h} px · {deg}°";
                                    z: app.view.zoom,
                                    w: app.canvas_width,
                                    h: app.canvas_height,
                                    deg: app.view.rotation_deg
                                },
                                style: code,
                                font_size: 11,
                                emphasis: secondary,
                                lines: 1,
                            )
                        }
                        Divider
                        history_status(app: app)
                        Divider
                        performance_status(app: app)
                        if app.status_notice != "" {
                            Text(content: app.status_notice, style: caption2, emphasis: secondary, lines: 1)
                        }
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "作画过程录制 ({f} 帧 · {sz})",
                        "zh-Hant" => "作畫過程錄製 ({f} 幀 · {sz})",
                        "en" => "Timelapse Recording ({f} frames · {sz})",
                        "ja" => "タイムラプス録画 ({f} 枚 · {sz})",
                        "ko" => "타임랩스 녹화 ({f} 프레임 · {sz})";
                        f: app.timelapse.filtered_frames,
                        sz: app.timelapse.storage_label
                    },
                ) {
                    if app.timelapse.recording_enabled {
                        Button(
                            id: status_timelapse_rec,
                            label: tr! {
                                "zh-Hans" => "● 过程",
                                "zh-Hant" => "● 過程",
                                "en" => "● REC",
                                "ja" => "● 録画",
                                "ko" => "● 녹화"
                            },
                            height: 22,
                            variant: sharp_toggle_on,
                        ) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "● 过程",
                                    "zh-Hant" => "● 過程",
                                    "en" => "● REC",
                                    "ja" => "● 録画",
                                    "ko" => "● 녹화"
                                },
                                font_size: 11,
                                lines: 1,
                            )
                        } => app.open_timelapse_dialog()
                    } else {
                        Button(
                            id: status_timelapse_idle,
                            label: tr! {
                                "zh-Hans" => "过程",
                                "zh-Hant" => "過程",
                                "en" => "Timelapse",
                                "ja" => "録画",
                                "ko" => "녹화"
                            },
                            height: 22,
                            variant: sharp_toggle_off,
                        ) {
                            Text(
                                content: tr! {
                                    "zh-Hans" => "过程",
                                    "zh-Hant" => "過程",
                                    "en" => "Timelapse",
                                    "ja" => "録画",
                                    "ko" => "녹화"
                                },
                                font_size: 11,
                                lines: 1,
                            )
                        } => app.open_timelapse_dialog()
                    }
                }
                if app.features.palette_area {
                    Tooltip(
                        content: tr! {
                            "zh-Hans" => "浮动调色卡管理",
                            "zh-Hant" => "浮動調色卡管理",
                            "en" => "Floating Palette Manager",
                            "ja" => "フローティング色見本管理",
                            "ko" => "플로팅 색상 카드 관리"
                        },
                        detail: tr! {
                            "zh-Hans" => "打开调色板管理器，导入色卡、从画布提色或管理浮动调色卡。",
                            "zh-Hant" => "開啟調色盤管理器，匯入色卡、從畫布提色或管理浮動調色卡。",
                            "en" => "Open the palette manager to import palettes, sample canvas colors, or manage swatch cards.",
                            "ja" => "パレット管理を開き、色見本の読み込みやキャンバスからの配色抽出を行います。",
                            "ko" => "팔레트 관리자를 열어 팔레트 가져오기, 캔버스 색 추출 및 색상 카드를 관리합니다."
                        },
                    ) {
                        Button(
                            id: status_palette,
                            label: tr! { "zh-Hans" => "色卡", "zh-Hant" => "色卡", "en" => "Palettes", "ja" => "パレット", "ko" => "팔레트" },
                            height: 22,
                            variant: sharp_toggle_off,
                        ) {
                            Text(
                                content: tr! { "zh-Hans" => "色卡", "zh-Hant" => "色卡", "en" => "Palettes", "ja" => "パレット", "ko" => "팔레트" },
                                font_size: 11,
                                lines: 1,
                            )
                        } => draft.palette_dialog_open.set(true)
                    }
                }
                Tooltip(
                    content: tr! {
                        "zh-Hans" => "右侧双栏停靠栏",
                        "zh-Hant" => "右側雙欄停靠欄",
                        "en" => "Right Dual-Column Dock",
                        "ja" => "右サイド2カラムドック",
                        "ko" => "오른쪽 이중 도크 패널"
                    },
                    detail: tr! {
                        "zh-Hans" => "展开或折叠右侧画室与图层双栏停靠面板，灵活平衡工具区与画布空间。",
                        "zh-Hant" => "展開或收合右側畫室與圖層雙欄停靠面板，靈活平衡工具區與畫布空間。",
                        "en" => "Expand or collapse the right Studio and Layers dock to balance tool access and canvas area.",
                        "ja" => "右側のアトリエ＆レイヤードックを開閉し、作業領域とパネル表示を切り替えます。",
                        "ko" => "오른쪽 스튜디오 및 레이어 도크를 펼치거나 접어 도구 접근성과 캔버스 공간을 조절합니다."
                    },
                ) {
                    Button(
                        id: status_right_toggle,
                        label: tr! { "zh-Hans" => "双栏", "zh-Hant" => "雙欄", "en" => "Dock", "ja" => "ドック", "ko" => "도크" },
                        height: 22,
                        variant: sharp_toggle_off,
                    ) {
                        Text(
                            content: tr! { "zh-Hans" => "双栏", "zh-Hant" => "雙欄", "en" => "Dock", "ja" => "ドック", "ko" => "도크" },
                            font_size: 11,
                            lines: 1,
                        )
                    } => app.toggle_panel("right")
                }
            }
        }
    }
}

#[component]
pub fn phone_performance_text(app: misarin::Client) -> impl View {
    ui! {
        if app.perf.fps > 0.0 {
            Text(
                content: tr! {
                    "zh-Hans" => "{fps} · {lat}",
                    "zh-Hant" => "{fps} · {lat}",
                    "en" => "{fps} · {lat}",
                    "ja" => "{fps} · {lat}",
                    "ko" => "{fps} · {lat}";
                    fps: app.perf.render_fps_label,
                    lat: app.perf.stroke_latency_label
                },
                style: code,
                emphasis: secondary,
                lines: 1,
            )
        }
    }
}

/// Undo counts change after each stroke. Only invalidate the counter text.
#[component]
pub fn history_status(app: misarin::Client) -> impl View {
    ui! {
        Text(
            content: tr! {
                "zh-Hans" => "历史 {u}/{r}",
                "zh-Hant" => "歷史 {u}/{r}",
                "en" => "History {u}/{r}",
                "ja" => "履歴 {u}/{r}",
                "ko" => "기록 {u}/{r}";
                u: app.undo_count,
                r: app.redo_count
            },
            style: code,
            font_size: 11,
            emphasis: secondary,
            lines: 1,
        )
    }
}

#[component]
pub fn performance_status(app: misarin::Client) -> impl View {
    ui! {
        Tooltip(
            content: tr! {
                "zh-Hans" => "帧率与笔触延迟", "zh-Hant" => "幀率與筆觸延遲",
                "en" => "Frame Rate and Stroke Latency", "ja" => "フレームレートと描画遅延", "ko" => "프레임 속도 및 획 지연"
            },
            detail: tr! {
                "zh-Hans" => "渲染帧率和帧间隔按最近半秒的画布绘制回调计算；屏幕显示当前输出刷新率。笔触延迟是引擎处理最近一次绘画输入的耗时，不含屏幕显示时间。",
                "zh-Hant" => "渲染幀率與幀間隔依最近半秒的畫布繪製回呼計算；螢幕顯示目前輸出更新率。筆觸延遲是引擎處理最近一次繪畫輸入的耗時，不含螢幕顯示時間。",
                "en" => "Render FPS and interval use the last half second of canvas paint callbacks; display shows the current output refresh rate. Stroke latency measures the last paint input processed by the engine, excluding display time.",
                "ja" => "描画フレームレートと間隔は直近0.5秒のキャンバス描画コールバックから算出し、画面は現在の出力リフレッシュレートを表示します。描画遅延は最後の描画入力の処理時間で、画面表示時間は含みません。",
                "ko" => "렌더 프레임 속도와 간격은 최근 0.5초의 캔버스 그리기 콜백을 기준으로 계산하며, 화면은 현재 출력 주사율을 표시합니다. 획 지연은 화면 표시 시간을 제외한 마지막 그리기 입력 처리 시간입니다."
            },
        ) {
            Row(gap: 0, align: center) {
                performance_values(app: app)
            }
        }
    }
}

/// Keep the tooltip and its layout outside the frequently changing text.
#[component]
pub fn performance_values(app: misarin::Client) -> impl View {
    ui! {
        if app.perf.fps > 0.0 && app.perf.display_refresh_hz > 0.0 {
            Text(
                content: tr! {
                    "zh-Hans" => "渲染 {fps} · {frame} ms/帧 · 屏幕 {display} · 笔触延迟 {lat}",
                    "zh-Hant" => "渲染 {fps} · {frame} ms/幀 · 螢幕 {display} · 筆觸延遲 {lat}",
                    "en" => "Render {fps} · {frame} ms/frame · Display {display} · Stroke latency {lat}",
                    "ja" => "描画 {fps} · {frame} ms/フレーム · 画面 {display} · 描画遅延 {lat}",
                    "ko" => "렌더 {fps} · {frame} ms/프레임 · 화면 {display} · 획 지연 {lat}";
                    fps: app.perf.render_fps_label,
                    frame: app.perf.frame_interval_ms,
                    display: app.perf.display_refresh_label,
                    lat: app.perf.stroke_latency_label
                },
                style: code,
                font_size: 11,
                emphasis: secondary,
                lines: 1,
            )
        } else if app.perf.fps > 0.0 {
            Text(
                content: tr! {
                    "zh-Hans" => "渲染 {fps} · {frame} ms/帧 · 笔触延迟 {lat}",
                    "zh-Hant" => "渲染 {fps} · {frame} ms/幀 · 筆觸延遲 {lat}",
                    "en" => "Render {fps} · {frame} ms/frame · Stroke latency {lat}",
                    "ja" => "描画 {fps} · {frame} ms/フレーム · 描画遅延 {lat}",
                    "ko" => "렌더 {fps} · {frame} ms/프레임 · 획 지연 {lat}";
                    fps: app.perf.render_fps_label,
                    frame: app.perf.frame_interval_ms,
                    lat: app.perf.stroke_latency_label
                },
                style: code,
                font_size: 11,
                emphasis: secondary,
                lines: 1,
            )
        } else {
            Text(
                content: tr! { "zh-Hans" => "— FPS", "zh-Hant" => "— FPS", "en" => "— FPS", "ja" => "— FPS", "ko" => "— FPS" },
                style: code, font_size: 11, emphasis: secondary, lines: 1,
            )
        }
    }
}
