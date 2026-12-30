use crate::core_state::CoreState;
use crate::engine::MisaRinEngine;
use bern::CommandError;
use misa_rin_protocol::misarin::{
    self, CanvasCommands as _, CanvasTool, CommandPaletteEntry, CreativeCommands as _, DialogKind,
    FilterKind, PerspectiveMode, ShortcutKeys, SystemCommands as _, WorkspaceCommands as _,
    WorkspaceLayout,
};

mod catalog_document;
mod catalog_workspace;

#[derive(Clone, Copy)]
enum PaletteCategory {
    FileImage,
    LayerSelect,
    Filters,
    Tools,
    ViewWorkspace,
    Plugins,
}

impl PaletteCategory {
    fn label(self, lang: usize) -> &'static str {
        let labels = match self {
            Self::FileImage => [
                "文件与图像",
                "檔案與圖像",
                "File & Image",
                "ファイル・画像",
                "파일 및 이미지",
            ],
            Self::LayerSelect => [
                "图层与选区",
                "圖層與選區",
                "Layer & Selection",
                "レイヤー・選択",
                "레이어 및 선택",
            ],
            Self::Filters => [
                "滤镜与赛璐璐算法",
                "濾鏡與賽璐璐演算法",
                "Filters & Cel Algorithms",
                "フィルター・セル処理",
                "필터 및 셀 알고리즘",
            ],
            Self::Tools => ["绘图工具", "繪圖工具", "Tools", "ツール", "그리기 도구"],
            Self::ViewWorkspace => [
                "视图与工作区",
                "檢視與工作區",
                "View & Workspace",
                "表示・ワークスペース",
                "보기 및 작업공간",
            ],
            Self::Plugins => ["插件", "外掛", "Plugins", "プラグイン", "플러그인"],
        };
        labels[lang]
    }
}

#[derive(Clone, Copy)]
enum Availability {
    Always,
    CanUndo,
    CanRedo,
    PaletteArea,
    PluginsFeature,
    ActiveLayer3d,
    ActiveLayer3dWithAsset,
    HasSelection,
    CanGroupLayers,
    CanUngroupLayers,
}

struct CommandCatalogEntry {
    id: &'static str,
    category: PaletteCategory,
    /// Order: `[zh-Hans, zh-Hant, en, ja, ko]`
    titles: [&'static str; 5],
    /// Cross-language synonyms, pinyin hints, and aliases.
    keywords: &'static str,
    shortcut: fn(&ShortcutKeys) -> &str,
    availability: Availability,
    special_kind: &'static str,
}

fn no_shortcut(_: &ShortcutKeys) -> &str {
    ""
}

fn locale_index(locale: &str) -> usize {
    let tag = locale.trim().to_ascii_lowercase();
    if tag.starts_with("zh-hant")
        || tag.starts_with("zh-tw")
        || tag.starts_with("zh-hk")
        || tag.starts_with("zh-mo")
    {
        1
    } else if tag.starts_with("zh") {
        0
    } else if tag.starts_with("ja") {
        3
    } else if tag.starts_with("ko") {
        4
    } else {
        2
    }
}

fn split_tokens(query: &str) -> Vec<String> {
    query
        .replace('\u{3000}', " ")
        .split_whitespace()
        .map(|part| part.to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

fn score_match(
    tokens: &[String],
    title_lower: &str,
    all_titles_lower: &[String],
    category_lower: &str,
    shortcut_lower: &str,
    keywords_lower: &str,
) -> Option<u32> {
    if tokens.is_empty() {
        return Some(1);
    }

    let mut total_score: u32 = 0;
    for tok in tokens {
        let token_score = if title_lower == tok {
            1000
        } else if title_lower.starts_with(tok.as_str()) {
            700
        } else if title_lower.contains(tok.as_str()) {
            500
        } else if !shortcut_lower.is_empty() && shortcut_lower == tok {
            450
        } else if all_titles_lower.iter().any(|t| t == tok) {
            420
        } else if all_titles_lower.iter().any(|t| t.contains(tok.as_str())) {
            340
        } else if !shortcut_lower.is_empty() && shortcut_lower.contains(tok.as_str()) {
            280
        } else if category_lower.contains(tok.as_str()) {
            200
        } else if keywords_lower.contains(tok.as_str()) {
            160
        } else {
            return None;
        };
        total_score = total_score.saturating_add(token_score);
    }

    Some(total_score)
}

pub(crate) fn search_commands(core: &CoreState, query: &str) -> Vec<CommandPaletteEntry> {
    let lang = locale_index(core.effective_locale_tag());
    let tokens = split_tokens(query);
    let keymap = core.shortcut_profile.keys();

    let doc = core.active_doc();
    let can_undo = !doc.undo_stack.is_empty();
    let can_redo = !doc.redo_stack.is_empty();
    let has_selection = doc.selection_state().has_selection;
    let active_layer_is_3d = doc
        .selected_layer()
        .is_some_and(|layer| layer.scene_3d.is_some());
    let active_3d_has_asset = doc
        .selected_layer()
        .and_then(|layer| layer.scene_3d.as_deref())
        .is_some_and(|s| !s.missing_asset);
    let can_group = !doc.layers.is_empty();
    let can_ungroup = doc.effective_selected_layer_ids().iter().any(|id| {
        doc.layer_index(id)
            .is_some_and(|i| doc.layers[i].is_group || doc.layers[i].parent_id.is_some())
    });

    let mut ranked: Vec<(u32, usize, CommandPaletteEntry)> = Vec::new();
    let mut seq: usize = 0;

    for entry in catalog_document::CATALOG_DOCUMENT
        .iter()
        .chain(catalog_workspace::CATALOG_WORKSPACE.iter())
    {
        let (visible, enabled) = match entry.availability {
            Availability::Always => (true, true),
            Availability::CanUndo => (true, can_undo),
            Availability::CanRedo => (true, can_redo),
            Availability::PaletteArea => (core.appearance_tuning.feature_palette_area, true),
            Availability::PluginsFeature => (core.appearance_tuning.feature_plugins, true),
            Availability::ActiveLayer3d => (true, active_layer_is_3d),
            Availability::ActiveLayer3dWithAsset => {
                (true, active_layer_is_3d && active_3d_has_asset)
            }
            Availability::HasSelection => (true, has_selection),
            Availability::CanGroupLayers => (true, can_group),
            Availability::CanUngroupLayers => (true, can_ungroup),
        };
        if !visible {
            continue;
        }

        let title = entry.titles[lang];
        let category = entry.category.label(lang);
        let shortcut = (entry.shortcut)(&keymap);
        let title_lower = title.to_lowercase();
        let all_titles_lower: Vec<String> = entry.titles.iter().map(|t| t.to_lowercase()).collect();
        let category_lower = category.to_lowercase();
        let shortcut_lower = shortcut.to_lowercase();
        let keywords_lower = entry.keywords.to_lowercase();

        if let Some(score) = score_match(
            &tokens,
            &title_lower,
            &all_titles_lower,
            &category_lower,
            &shortcut_lower,
            &keywords_lower,
        ) {
            ranked.push((
                score,
                seq,
                CommandPaletteEntry {
                    id: entry.id.to_string(),
                    title: title.to_string(),
                    category: category.to_string(),
                    shortcut: shortcut.to_string(),
                    enabled,
                    special_kind: entry.special_kind.to_string(),
                },
            ));
            seq += 1;
        }
    }

    // Also include all enabled external plugin menu commands.
    if core.appearance_tuning.feature_plugins {
        let plugins_state = core
            .plugins
            .build_protocol_state(&core.floating_cards, &core.plugin_modal);
        let plugin_cat = PaletteCategory::Plugins.label(lang);
        let plugin_cat_lower = plugin_cat.to_lowercase();

        for menu in &plugins_state.enabled_menus {
            let title_lower = menu.label.to_lowercase();
            let extra_kw = format!(
                "plugin 插件 {} {} {}",
                menu.plugin_id.to_lowercase(),
                menu.action_id.to_lowercase(),
                menu.target_menu.to_lowercase()
            );
            if let Some(score) =
                score_match(&tokens, &title_lower, &[], &plugin_cat_lower, "", &extra_kw)
            {
                let special_kind = if menu.plugin_id == "minecraft-bedrock-3d"
                    && menu.action_id == "import_model"
                {
                    "pick_plugin_bedrock"
                } else {
                    ""
                };
                ranked.push((
                    score,
                    seq,
                    CommandPaletteEntry {
                        id: format!("plugin::{}::{}", menu.plugin_id, menu.action_id),
                        title: menu.label.clone(),
                        category: plugin_cat.to_string(),
                        shortcut: String::new(),
                        enabled: true,
                        special_kind: special_kind.to_string(),
                    },
                ));
                seq += 1;
            }
        }
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked.into_iter().map(|(_, _, item)| item).collect()
}

pub(crate) fn execute_command_palette_item(
    engine: &mut MisaRinEngine,
    command_id: &str,
) -> Result<(), CommandError> {
    let id = command_id.trim();
    if let Some(rest) = id.strip_prefix("plugin::") {
        if let Some((plugin_id, action_id)) = rest.split_once("::") {
            engine.invoke_plugin_menu(
                plugin_id.to_string(),
                action_id.to_string(),
                "{}".to_string(),
            )?;
            engine.bump_command_palette_close_revision();
            return Ok(());
        }
    }

    let (selected_layer_id, selected_brush_id) = engine.active_ids_for_command_palette();

    let result = match id {
        // File & Image
        "file.new_canvas" => engine.open_dialog(DialogKind::NewCanvas),
        "file.new_from_clipboard" => engine.new_canvas_from_clipboard(),
        "file.recent_projects" => engine.open_dialog(DialogKind::RecentProjects),
        "file.autosave_manager" => engine.open_dialog(DialogKind::AutosaveManager),
        "file.save" => engine.save_project(),
        "file.export" => engine.open_dialog(DialogKind::Export),
        "file.timelapse" => engine.open_timelapse_dialog(),
        "file.actions_panel" => engine.open_actions_panel(),
        "file.batch_process" => engine.open_dialog(DialogKind::BatchProcess),
        "file.undo" => engine.undo(),
        "file.redo" => engine.redo(),
        "image.size" => engine.open_dialog(DialogKind::ImageSize),
        "image.canvas_size" => engine.open_dialog(DialogKind::CanvasSize),
        "image.rotate_cw" => engine.rotate_canvas_90_cw(),
        "image.rotate_ccw" => engine.rotate_canvas_90_ccw(),
        "image.rotate_180" => engine.rotate_canvas_180(),
        "image.flip_h" => engine.flip_canvas_horizontal(),
        "image.flip_v" => engine.flip_canvas_vertical(),
        "file.preferences" => engine.open_dialog(DialogKind::Preferences),

        // Layer & Selection
        "layer.add" => engine.add_layer(),
        "layer.duplicate" => engine.duplicate_layer(selected_layer_id),
        "layer.merge_down" => engine.merge_layer_down(selected_layer_id),
        "layer.group" => engine.group_selected_layers(),
        "layer.ungroup" => engine.ungroup_selected_layers(),
        "layer.fill" => engine.fill_layer(selected_layer_id),
        "layer.clear" => engine.clear_layer(selected_layer_id),
        "layer.scene3d_persp" => engine.scene3d_sync_perspective_guide(),
        "layer.scene3d_rasterize" => engine.scene3d_rasterize_layer(selected_layer_id),
        "edit.cut" => engine.cut_selection(),
        "edit.copy" => engine.copy_selection(),
        "edit.paste" => engine.paste_as_new_layer(),
        "edit.free_transform" => engine.begin_free_transform(),
        "select.all" => engine.select_all(),
        "select.deselect" => engine.deselect(),
        "select.invert" => engine.invert_selection(),
        "select.color_range" => engine.begin_color_range_selection(),
        "select.delete_pixels" => engine.delete_selection_pixels(),

        // Filters
        "filter.edge_softening" => engine.begin_filter(FilterKind::EdgeSoftening),
        "filter.line_narrow" => engine.begin_filter(FilterKind::LineNarrow),
        "filter.fill_expand" => engine.begin_filter(FilterKind::FillExpand),
        "filter.gaussian_blur" => engine.begin_filter(FilterKind::GaussianBlur),
        "filter.leak_removal" => engine.begin_filter(FilterKind::LeakRemoval),
        "filter.hue_saturation" => engine.begin_filter(FilterKind::HueSaturation),
        "filter.brightness_contrast" => engine.begin_filter(FilterKind::BrightnessContrast),
        "filter.color_range" => engine.begin_filter(FilterKind::ColorRange),
        "filter.black_white" => engine.begin_filter(FilterKind::BlackWhite),
        "filter.binarize" => engine.begin_filter(FilterKind::Binarize),
        "filter.scan_paper_drawing" => engine.begin_filter(FilterKind::ScanPaperDrawing),
        "filter.invert" => engine.apply_invert_immediately(),

        // Tools
        "tool.pen" => engine.select_tool(CanvasTool::Pen),
        "tool.eraser" => engine.select_tool(CanvasTool::Eraser),
        "tool.intersect_eraser" => engine.select_tool(CanvasTool::IntersectEraser),
        "tool.perspective_pen" => engine.select_tool(CanvasTool::PerspectivePen),
        "tool.spray" => engine.select_tool(CanvasTool::Spray),
        "tool.smudge" => engine.select_tool(CanvasTool::Smudge),
        "tool.grab" => engine.select_tool(CanvasTool::Grab),
        "tool.liquify" => engine.select_tool(CanvasTool::Liquify),
        "tool.crop" => engine.select_tool(CanvasTool::Crop),
        "tool.curve_pen" => engine.select_tool(CanvasTool::CurvePen),
        "tool.vector_pen" => engine.select_tool(CanvasTool::VectorPen),
        "tool.shape" => engine.select_tool(CanvasTool::Shape),
        "tool.bucket" => engine.select_tool(CanvasTool::Bucket),
        "tool.enclose_fill" => engine.select_tool(CanvasTool::EncloseFill),
        "tool.magic_wand" => engine.select_tool(CanvasTool::MagicWand),
        "tool.eyedropper" => engine.select_tool(CanvasTool::Eyedropper),
        "tool.selection" => engine.select_tool(CanvasTool::Selection),
        "tool.lasso" => engine.select_tool(CanvasTool::Lasso),
        "tool.selection_pen" => engine.select_tool(CanvasTool::SelectionPen),
        "tool.text" => engine.select_tool(CanvasTool::Text),
        "tool.layer_adjust" => engine.select_tool(CanvasTool::LayerAdjust),
        "tool.hand" => engine.select_tool(CanvasTool::Hand),
        "tool.rotate" => engine.select_tool(CanvasTool::Rotate),
        "tool.brush_library" => engine.open_dialog(DialogKind::BrushLibrary),
        "tool.brush_editor" => engine.begin_edit_brush(selected_brush_id),
        "tool.font_picker" => engine.open_dialog(DialogKind::FontPicker),
        "color.swap" => engine.swap_primary_secondary_colors(),
        "color.reset" => engine.reset_default_colors(),

        // View & Workspace
        "view.reset" => engine.reset_view(),
        "view.pixel_grid" => engine.toggle_pixel_grid(),
        "view.bw_proof" => engine.toggle_black_white_preview(),
        "view.mirror" => engine.toggle_mirror_preview(),
        "view.tile_preview" => engine.toggle_tile_preview(),
        "view.perspective_1" => engine.set_perspective_mode(PerspectiveMode::OnePoint),
        "view.perspective_2" => engine.set_perspective_mode(PerspectiveMode::TwoPoint),
        "view.perspective_3" => engine.set_perspective_mode(PerspectiveMode::ThreePoint),
        "palette.window" => engine.open_palette_window_from_command_palette(),
        "palette.extract" => engine.extract_palette_from_canvas(8),
        "palette.gradient" => engine.generate_gradient_palette(),
        "reference.snapshot" => engine.add_reference_from_canvas(),
        "reference.window" => engine.open_reference_window_from_command_palette(),
        "workspace.layout_sai2" => engine.set_workspace_layout(WorkspaceLayout::Sai2),
        "workspace.layout_csp" => engine.set_workspace_layout(WorkspaceLayout::Csp),
        "workspace.layout_floating" => engine.set_workspace_layout(WorkspaceLayout::Floating),
        "workspace.toggle_left_panel" => engine.toggle_panel("left".to_string()),
        "workspace.toggle_right_panel" => engine.toggle_panel("right".to_string()),
        "workspace.toggle_navigator" => engine.toggle_panel("navigator".to_string()),

        // Plugins
        "plugins.manager" => engine.open_dialog(DialogKind::PluginManager),

        _ => Err(CommandError::invalid_params(format!(
            "unknown command palette item: {id}"
        ))),
    };

    if result.is_ok() {
        engine.bump_command_palette_close_revision();
    }
    result
}

#[allow(dead_code)]
fn _assert_protocol_types_linked(_: &misarin::CommandPaletteEntry) {}

#[cfg(test)]
mod tests {
    use super::*;
    use misa_rin_protocol::misarin::{AppLocale, Engine as _};
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "misarin2-cmd-palette-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn search_matches_chinese_english_aliases_multi_token_and_shortcuts() {
        let dir = temp_dir("search");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.set_locale(AppLocale::ZhHans).unwrap();

        // Chinese exact/substring title match ranks first.
        let blur_hits = engine.search_command_palette("高斯模糊");
        assert!(!blur_hits.is_empty());
        assert_eq!(blur_hits[0].id, "filter.gaussian_blur");
        assert_eq!(blur_hits[0].title, "高斯模糊");

        // English & alias matching works even under zh-Hans UI locale.
        let eraser_hits = engine.search_command_palette("eraser");
        assert!(eraser_hits.iter().any(|h| h.id == "tool.eraser"));

        for query in ["拖拽", "grab warp", "shift+j"] {
            let hits = engine.search_command_palette(query);
            assert!(hits.iter().any(|h| h.id == "tool.grab"), "{query}");
        }

        let hsl_hits = engine.search_command_palette("hsl");
        assert!(hsl_hits.iter().any(|h| h.id == "filter.hue_saturation"));

        // Multi-token AND search with whitespace.
        let merge_hits = engine.search_command_palette("图层 合并");
        assert!(merge_hits.iter().any(|h| h.id == "layer.merge_down"));

        // Shortcut matching.
        let save_key = engine.state().keymap.mb_save.clone();
        if !save_key.is_empty() {
            let key_hits = engine.search_command_palette(&save_key);
            assert!(key_hits.iter().any(|h| h.id == "file.save"));
        }

        // Unmatched query yields empty results; whitespace-only yields catalog.
        assert!(
            engine
                .search_command_palette("xyz_nonexistent_cmd_999")
                .is_empty()
        );
        assert!(!engine.search_command_palette("   ").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn execute_command_palette_item_runs_action_and_bumps_close_revision() {
        let dir = temp_dir("execute");
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let rev0 = engine.state().panels.command_palette_close_revision;

        // Switch tool via command palette item.
        engine
            .execute_command_palette_item("tool.eraser".to_string())
            .unwrap();
        assert_eq!(
            engine.state().canvas_controls.active_tool,
            CanvasTool::Eraser
        );
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 1
        );

        // Toggle right inspector panel (also used by touch landscape top-right button).
        let open_before = engine.state().panels.right_panel_open;
        engine
            .execute_command_palette_item("workspace.toggle_right_panel".to_string())
            .unwrap();
        assert_eq!(engine.state().panels.right_panel_open, !open_before);
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 2
        );

        // Open dialog via command palette item.
        engine
            .execute_command_palette_item("file.export".to_string())
            .unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::Export);
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 3
        );

        // Unknown command fails without bumping revision.
        assert!(
            engine
                .execute_command_palette_item("unknown.invalid".to_string())
                .is_err()
        );
        assert_eq!(
            engine.state().panels.command_palette_close_revision,
            rev0 + 3
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
