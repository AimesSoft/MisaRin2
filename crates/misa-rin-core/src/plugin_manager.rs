//! External plugin package manager & sandboxed JS runtime (`bern::script`).
//!
//! Responsibilities:
//! - Dual-source discovery: bundled plugins (`plugins/`) + user plugins (`<user_data_dir>/plugins/`)
//! - SVG/PNG plugin icon rasterization into `mem_images` (`plugin/icon/<id>`)
//! - Independent state persistence (`<user_data_dir>/plugins_state.json`, never touching `.rinconfig`)
//! - Safe installation from directories or `.zip`/`.mrplugin` archives (with path-traversal guards)
//!   and uninstallation of `PluginSource::User` plugins
//! - Isolated per-plugin `bern::script::Context` with permission-mapped `CliPolicy` allowlists
//!   and non-blocking `EngineWakeAdapter` async hook execution (`onMenuAction`, `onCardAction`, `onModalAction`)

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Wake, Waker as StdWaker};

use bern::media::MediaSource;
use bern::resources::Resources;
use misa_rin_formats::export::{decode_bitmap_image, encode_png_rgba, rasterize_svg};
use misa_rin_protocol::misarin::{
    FloatingCardState, PluginInfoState, PluginMenuEntryState, PluginModalState, PluginSource,
    PluginStoreItemState, PluginsState,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::plugin_detail::{DetailFetchRequest, PluginDetailLoader, resolve_repository_url};
use crate::plugin_store::{
    LocalizedPluginMeta, PluginMediaManifest, PluginStoreClient, StoreJobEvent, StoreListing,
    canonical_plugin_locale, find_localized_field, find_localized_meta, format_size_label,
    host_meets_min_version, is_newer_version, lookup_media_caption_in_meta,
};
use crate::{file_io, mem_images, native_bridge};

#[cfg(target_family = "wasm")]
const WASM_PLUGINS_STATE_KEY: &str = "plugins_state.json";

#[derive(Clone, Debug, Deserialize)]
pub struct PluginMenuManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub submenu: Option<String>,
    #[serde(default, alias = "target_menu", alias = "slot")]
    pub menu: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PluginModelManifest {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub asset_rel_path: String,
    #[serde(default)]
    pub meta_rel_path: String,
    #[serde(default)]
    pub default: bool,
}

#[derive(Clone, Debug)]
pub struct PluginScene3dModelOption {
    pub id: String,
    pub label: String,
    pub asset_rel_path: String,
    pub meta_rel_path: String,
}

pub(crate) const ANIME_HEAD_PLUGIN_ID: &str = "anime-head-3d";
pub(crate) const ANIME_HEAD_MODEL: &str = "anime_female_head.glb";
const CLASSIC_HEAD_ACTION: &str = "insert_classic_head_layer";

// 只限制官方人头插件的新建与切换入口。旧工程仍可按保存的路径读取原模型。
pub(crate) fn supports_scene3d_model(plugin_id: &str, path: &str) -> bool {
    plugin_id != ANIME_HEAD_PLUGIN_ID || normalize_plugin_asset_rel(path) == ANIME_HEAD_MODEL
}

fn visible_head_menu(action: &str, legacy: bool) -> bool {
    let layer_action = if legacy {
        CLASSIC_HEAD_ACTION
    } else {
        "insert_head_layer"
    };
    matches!(action, "insert_head_reference" | "insert_female_head") || action == layer_action
}

/// Normalize a plugin-relative asset path for comparison (forward slashes, no leading `./` or `assets/`).
pub fn normalize_plugin_asset_rel(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    if let Some(rest) = s.strip_prefix("assets/") {
        rest.to_string()
    } else {
        s
    }
}

pub fn normalize_target_menu(raw: Option<&str>) -> &'static str {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("file") => "file",
        Some("edit") => "edit",
        Some("image") => "image",
        Some("layer") => "layer",
        Some("select") | Some("selection") => "select",
        Some("filter") | Some("filters") => "filter",
        Some("tools") | Some("tool") => "tools",
        Some("text") => "text",
        Some("palette") => "palette",
        Some("reference") | Some("references") | Some("ref") => "reference",
        Some("view") => "view",
        Some("workspace") => "workspace",
        Some("window") => "window",
        // Plugins always register into native host menus to blend seamlessly with the app,
        // never into the top-level "Plugins" manager menu.
        _ => "tools",
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct PluginManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub brush_format: String,
    #[serde(default)]
    pub brush_count: u32,
    #[serde(default)]
    pub palette_format: String,
    #[serde(default)]
    pub color_count: u32,
    #[serde(default, alias = "minHostVersion")]
    pub min_host_version: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default, alias = "repo")]
    pub repository: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub readme: Option<String>,
    #[serde(default)]
    pub media: Vec<PluginMediaManifest>,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub main: String,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub menus: Vec<PluginMenuManifest>,
    #[serde(default)]
    pub models: Vec<PluginModelManifest>,
    #[serde(default)]
    pub i18n: BTreeMap<String, LocalizedPluginMeta>,
    #[serde(default)]
    pub brush_i18n: Option<String>,
    #[serde(default)]
    pub palette_i18n: Option<String>,
}

impl PluginManifest {
    pub fn display_title(&self) -> &str {
        if !self.title.trim().is_empty() {
            self.title.trim()
        } else if !self.name.trim().is_empty() {
            self.name.trim()
        } else {
            self.id.trim()
        }
    }

    pub fn localized_meta(&self, locale: &str) -> Option<&LocalizedPluginMeta> {
        find_localized_meta(&self.i18n, locale)
    }

    pub(crate) fn localized_i18n_title(&self, locale: &str) -> Option<&str> {
        find_localized_field(&self.i18n, locale, |m| {
            m.title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| m.name.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        })
    }

    pub(crate) fn localized_i18n_description(&self, locale: &str) -> Option<&str> {
        find_localized_field(&self.i18n, locale, |m| m.description.as_deref())
    }

    pub(crate) fn localized_i18n_readme(&self, locale: &str) -> Option<&str> {
        find_localized_field(&self.i18n, locale, |m| m.readme.as_deref())
    }

    pub(crate) fn localized_i18n_menu_label(&self, action_id: &str, locale: &str) -> Option<&str> {
        find_localized_field(&self.i18n, locale, |m| {
            m.menus.get(action_id).map(String::as_str)
        })
    }

    pub(crate) fn localized_i18n_media_caption(&self, src: &str, locale: &str) -> Option<&str> {
        find_localized_field(&self.i18n, locale, |m| lookup_media_caption_in_meta(m, src))
    }

    pub(crate) fn localized_i18n_model_label(&self, model_id: &str, locale: &str) -> Option<&str> {
        find_localized_field(&self.i18n, locale, |m| {
            m.models.get(model_id).map(String::as_str)
        })
    }

    pub fn localized_title(&self, locale: &str) -> &str {
        self.localized_i18n_title(locale)
            .unwrap_or_else(|| self.display_title())
    }

    pub fn localized_description(&self, locale: &str) -> &str {
        self.localized_i18n_description(locale)
            .unwrap_or(self.description.as_str())
    }

    pub fn localized_readme(&self, locale: &str) -> Option<&str> {
        self.localized_i18n_readme(locale).or_else(|| {
            self.readme
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
    }

    pub fn localized_menu_label<'a>(
        &'a self,
        action_id: &str,
        fallback: &'a str,
        locale: &str,
    ) -> &'a str {
        self.localized_i18n_menu_label(action_id, locale)
            .unwrap_or(fallback)
    }

    pub fn localized_media_caption<'a>(
        &'a self,
        src: &str,
        fallback: &'a str,
        locale: &str,
    ) -> &'a str {
        self.localized_i18n_media_caption(src, locale)
            .unwrap_or(fallback)
    }
    pub fn is_palette_package(&self) -> bool {
        let k = self.kind.trim().to_ascii_lowercase();
        if matches!(
            k.as_str(),
            "palette_pack" | "palette" | "palette_json" | "palette_gpl" | "palette_ase"
        ) {
            return true;
        }
        self.category.trim().eq_ignore_ascii_case("palette")
            && self.main.trim().is_empty()
            && self.entry.trim().is_empty()
    }

    pub fn is_brush_package(&self) -> bool {
        let k = self.kind.trim().to_ascii_lowercase();
        if matches!(
            k.as_str(),
            "brush_pack" | "brush_mrb" | "brush_kpp" | "brush_bundle" | "brush_myb"
        ) {
            return true;
        }
        self.category.trim().eq_ignore_ascii_case("brush")
            && self.main.trim().is_empty()
            && self.entry.trim().is_empty()
    }

    pub fn is_asset_only_package(&self) -> bool {
        self.is_brush_package() || self.is_palette_package()
    }

    pub fn resolved_kind(&self) -> &str {
        let trimmed = self.kind.trim();
        if trimmed.is_empty() {
            if self.is_palette_package() {
                "palette_pack"
            } else if self.is_brush_package() {
                "brush_pack"
            } else {
                "plugin"
            }
        } else {
            trimmed
        }
    }

    fn normalize(&mut self) {
        if self.id == ANIME_HEAD_PLUGIN_ID {
            // 2.0 的少女模型在独立的经典人头菜单下，默认图层菜单指向旧模型。
            let legacy = self.menus.iter().any(|m| m.id == CLASSIC_HEAD_ACTION);
            self.menus.retain(|m| visible_head_menu(&m.id, legacy));
        }
        if self.title.trim().is_empty() {
            if !self.name.trim().is_empty() {
                self.title = self.name.trim().to_string();
            } else {
                self.title = self.id.clone();
            }
        }
        if self.name.trim().is_empty() {
            self.name = self.title.clone();
        }
        if self.is_palette_package() {
            if self.kind.trim().is_empty() {
                self.kind = "palette_pack".to_string();
            }
            if self.category.trim().is_empty() {
                self.category = "palette".to_string();
            }
            if self.entry.trim().is_empty() && !self.main.trim().is_empty() {
                self.entry = self.main.trim().to_string();
            }
        } else if self.is_brush_package() {
            if self.kind.trim().is_empty() {
                self.kind = "brush_pack".to_string();
            }
            if self.entry.trim().is_empty() && !self.main.trim().is_empty() {
                self.entry = self.main.trim().to_string();
            }
        } else if self.entry.trim().is_empty() {
            if !self.main.trim().is_empty() {
                self.entry = self.main.trim().to_string();
            } else {
                self.entry = default_entry();
            }
        }
    }
}

fn default_schema_version() -> u32 {
    1
}

fn default_version() -> String {
    "1.0.0".to_string()
}

fn default_entry() -> String {
    "main.js".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PersistedPluginsState {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    enabled: BTreeMap<String, bool>,
}

impl Default for PersistedPluginsState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            enabled: BTreeMap::new(),
        }
    }
}

struct PluginJsRuntime {
    ctx: bern::script::Context,
    entry_loaded: bool,
}

struct LoadedPlugin {
    manifest: PluginManifest,
    source: PluginSource,
    root_dir: Option<PathBuf>,
    assets_vfs: Option<Arc<HashMap<String, Vec<u8>>>>,
    scene3d_models: Vec<PluginModelManifest>,
    brush_lang_json: Option<Vec<u8>>,
    palette_lang_table: Option<misa_rin_formats::palette::PackPaletteLocalizationTable>,
    entry_source: String,
    icon_url: MediaSource,
    enabled: bool,
    has_error: bool,
    error_message: String,
    runtime: Mutex<Option<PluginJsRuntime>>,
}

struct PendingPluginEval {
    plugin_id: String,
    hook_name: String,
    eval: bern::script::Evaluation,
}

struct PluginWakeAdapter {
    waker: Option<bern::wake::Waker>,
}

impl Wake for PluginWakeAdapter {
    fn wake(self: Arc<Self>) {
        if let Some(ref w) = self.waker {
            w.wake();
        }
        native_bridge::wake_ui();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        if let Some(ref w) = self.waker {
            w.wake();
        }
        native_bridge::wake_ui();
    }
}

fn make_plugin_std_waker() -> StdWaker {
    StdWaker::from(Arc::new(PluginWakeAdapter {
        waker: bern::wake::waker(),
    }))
}

/// Discover the bundled external `plugins/` directory across packaged bundles and dev workspaces.
pub fn discover_bundled_plugins_dir() -> PathBuf {
    #[cfg(not(target_family = "wasm"))]
    {
        if let Some(root) = Resources::host().root() {
            let candidate = root.join("plugins");
            if candidate.is_dir() {
                return candidate;
            }
        }
        let manifest_plugins = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("plugins"));
        if let Some(ref p) = manifest_plugins {
            if p.is_dir() {
                return p.clone();
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for rel in ["plugins", "../Resources/plugins", "../../plugins"] {
                    let candidate = dir.join(rel);
                    if candidate.is_dir() {
                        return candidate;
                    }
                }
            }
        }
    }
    PathBuf::from("plugins")
}

/// Validate that a plugin id is safe for directory names and slot keys.
pub fn is_valid_plugin_id(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 96 {
        return false;
    }
    trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.')
        && !trimmed.starts_with('.')
        && !trimmed.contains("..")
}

/// Map a plugin's manifest permissions onto a strict `bern::script::CliPolicy` allowlist.
pub fn build_plugin_cli_policy(plugin_id: &str, permissions: &[String]) -> bern::script::CliPolicy {
    let mut policy = bern::script::CliPolicy::deny_all()
        .with_timeout_ms(30_000)
        .with_label(plugin_id);

    // Allow reading lightweight app state & plugin lifecycle readbacks.
    policy = policy.allow("state");

    for perm in permissions {
        match perm.trim() {
            "host3d" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_bedrock_card",
                    "misarin.host3d_bedrock_card_refresh_texture",
                    "misarin.host3d_bedrock_card_reset_camera",
                    "misarin.host3d_bedrock_card_toggle_six_view",
                    "misarin.host3d_bedrock_card_open_actions",
                    "misarin.host3d_bedrock_actions_set_filter",
                    "misarin.host3d_bedrock_actions_select",
                    "misarin.host3d_bedrock_card_open_bake",
                    "misarin.host3d_bedrock_bake_step_time",
                    "misarin.host3d_bedrock_bake_insert_to_canvas",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                    "misarin.select_bedrock_model",
                    "misarin.import_bedrock_model_json",
                    "misarin.select_bedrock_animation",
                    "misarin.set_bedrock_playback",
                    "misarin.step_bedrock_animation",
                    "misarin.set_bedrock_camera",
                    "misarin.set_bedrock_view_mode",
                    "misarin.update_bedrock_bake_options",
                    "misarin.set_bedrock_bake_params",
                    "misarin.render_bedrock_bake_preview",
                    "misarin.export_bedrock_bake_png",
                    "misarin.apply_bedrock_bake_atmosphere",
                    "misarin.set_bedrock_bake_studio_params",
                ]);
            }
            "host3d.text" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_cube3d_modal",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                    "misarin.cube3d_add_object",
                    "misarin.cube3d_remove_object",
                    "misarin.cube3d_select_object",
                    "misarin.cube3d_update_object",
                    "misarin.cube3d_update_material_face",
                    "misarin.cube3d_set_active_text_font",
                    "misarin.cube3d_set_active_geometry",
                    "misarin.cube3d_set_active_transform",
                    "misarin.cube3d_select_material_face",
                    "misarin.cube3d_set_active_face_material",
                    "misarin.cube3d_set_active_face_texture_uv",
                    "misarin.cube3d_set_active_face_texture_path",
                    "misarin.cube3d_apply_material_preset",
                    "misarin.cube3d_set_camera",
                    "misarin.cube3d_set_export_flags",
                    "misarin.cube3d_set_output_size",
                    "misarin.cube3d_set_fov",
                    "misarin.cube3d_set_export_format",
                    "misarin.cube3d_convert_ttf_font",
                    "misarin.cube3d_render_preview",
                    "misarin.cube3d_insert_to_canvas_layer",
                    "misarin.cube3d_export_file",
                    "misarin.cube3d_export_workspace_json",
                    "misarin.cube3d_import_workspace_json",
                    "misarin.cube3d_export_material_json",
                    "misarin.cube3d_import_material_json",
                ]);
            }
            "host3d.anime_pose" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_anime_pose_card",
                    "misarin.host3d_open_anime_pose_studio",
                    "misarin.host3d_anime_pose_card_open_studio",
                    "misarin.host3d_anime_pose_card_next_pose",
                    "misarin.host3d_anime_pose_card_reset_camera",
                    "misarin.host3d_anime_pose_set_pose",
                    "misarin.host3d_anime_pose_set_hand_preset",
                    "misarin.host3d_anime_pose_set_hand_fingers",
                    "misarin.host3d_anime_pose_set_bust_preset",
                    "misarin.host3d_anime_pose_set_bust_params",
                    "misarin.host3d_anime_pose_set_body_morph",
                    "misarin.host3d_anime_pose_reset_body_shape",
                    "misarin.host3d_anime_pose_set_camera_preset",
                    "misarin.host3d_anime_pose_set_lighting_preset",
                    "misarin.host3d_anime_pose_set_render_mode",
                    "misarin.host3d_anime_pose_set_stylized_params",
                    "misarin.host3d_anime_pose_set_studio_params",
                    "misarin.host3d_anime_pose_set_display_flags",
                    "misarin.host3d_anime_pose_set_bake_options",
                    "misarin.host3d_anime_pose_bake_insert_to_canvas",
                    "misarin.host3d_anime_pose_export_png",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                ]);
            }
            "host3d.handref" => {
                policy = policy.allow_many([
                    "misarin.host3d_open_handref_studio",
                    "misarin.host3d_open_handref_card",
                    "misarin.host3d_handref_open_studio",
                    "misarin.host3d_handref_open_card",
                    "misarin.host3d_handref_select_torso_joint",
                    "misarin.host3d_handref_set_torso_dof",
                    "misarin.host3d_handref_card_cycle_shading",
                    "misarin.host3d_handref_card_open_studio",
                    "misarin.host3d_handref_card_bake_to_canvas",
                    "misarin.host3d_handref_set_subject",
                    "misarin.host3d_handref_set_viewport_tool",
                    "misarin.host3d_handref_set_camera_view_preset",
                    "misarin.host3d_handref_set_camera_fov",
                    "misarin.host3d_handref_set_hands_mode",
                    "misarin.host3d_handref_set_single_side",
                    "misarin.host3d_handref_set_edit_side",
                    "misarin.host3d_handref_set_hand_style",
                    "misarin.host3d_handref_set_boniness",
                    "misarin.host3d_handref_apply_hand_preset",
                    "misarin.host3d_handref_set_hand_dof",
                    "misarin.host3d_handref_reset_hand_pose",
                    "misarin.host3d_handref_mirror_hand_pose",
                    "misarin.host3d_handref_refresh_models",
                    "misarin.host3d_handref_download_task_model",
                    "misarin.host3d_handref_open_models_dir",
                    "misarin.host3d_handref_import_model_file",
                    "misarin.host3d_handref_fit_photo_path",
                    "misarin.host3d_handref_fit_photo_clipboard",
                    "misarin.host3d_handref_set_upper_figure",
                    "misarin.host3d_handref_set_garment_kind",
                    "misarin.host3d_handref_set_shirt_options",
                    "misarin.host3d_handref_toggle_shirt_button",
                    "misarin.host3d_handref_set_shirt_unbuttoned_mask",
                    "misarin.host3d_handref_set_pleated_length",
                    "misarin.host3d_handref_set_fabric_tuning",
                    "misarin.host3d_handref_set_fabric_stiffness_log2",
                    "misarin.host3d_handref_set_wind",
                    "misarin.host3d_handref_apply_torso_preset",
                    "misarin.host3d_handref_redrape_cloth",
                    "misarin.host3d_handref_set_cloth_sim_running",
                    "misarin.host3d_handref_step_cloth",
                    "misarin.host3d_handref_save_cloth_archive",
                    "misarin.host3d_handref_load_cloth_archive",
                    "misarin.host3d_handref_delete_cloth_archive",
                    "misarin.host3d_handref_set_shading_mode",
                    "misarin.host3d_handref_set_shading_params",
                    "misarin.host3d_handref_apply_light_preset",
                    "misarin.host3d_handref_set_light_params",
                    "misarin.host3d_handref_set_bake_options",
                    "misarin.host3d_handref_bake_to_canvas",
                    "misarin.host3d_handref_add_as_reference",
                    "misarin.host3d_handref_export_png",
                    "misarin.host3d_viewport_orbit",
                    "misarin.host3d_viewport_pan",
                    "misarin.host3d_viewport_roll",
                    "misarin.host3d_viewport_zoom",
                    "misarin.host3d_viewport_reset",
                ]);
            }
            "ui.floating_card" => {
                policy = policy.allow_many([
                    "misarin.plugin_open_floating_card",
                    "misarin.plugin_update_floating_card",
                    "misarin.plugin_close_floating_card",
                    "misarin.plugin_focus_floating_card",
                    "misarin.plugin_move_floating_card",
                    "misarin.plugin_set_floating_card_zoom",
                ]);
            }
            "ui.modal" => {
                policy = policy.allow_many([
                    "misarin.plugin_open_modal",
                    "misarin.plugin_modal_set_field",
                    "misarin.plugin_modal_action",
                    "misarin.open_dialog",
                    "misarin.close_dialog",
                ]);
            }
            "canvas.scene3d" => {
                policy = policy.allow("misarin.scene3d_insert_layer_from_plugin");
            }
            "canvas.read_texture" => {
                policy = policy.allow("misarin.host3d_bedrock_card_refresh_texture");
            }
            "canvas.insert_layer" => {
                policy = policy.allow_many([
                    "misarin.host3d_bedrock_bake_insert_to_canvas",
                    "misarin.host3d_anime_pose_bake_insert_to_canvas",
                    "misarin.host3d_handref_bake_to_canvas",
                    "misarin.host3d_handref_card_bake_to_canvas",
                    "misarin.host3d_handref_add_as_reference",
                    "misarin.cube3d_insert_to_canvas_layer",
                    "misarin.add_layer",
                    "misarin.import_clipboard_image",
                ]);
            }
            "file.pick" | "file.save" => {
                policy = policy.allow_many([
                    "misarin.import_bedrock_model_json",
                    "misarin.host3d_anime_pose_export_png",
                    "misarin.host3d_handref_export_png",
                    "misarin.host3d_handref_import_model_file",
                    "misarin.host3d_handref_fit_photo_path",
                    "misarin.host3d_handref_open_models_dir",
                    "misarin.export_bedrock_bake_png",
                    "misarin.cube3d_export_file",
                    "misarin.cube3d_export_workspace_json",
                    "misarin.cube3d_import_workspace_json",
                    "misarin.cube3d_export_material_json",
                    "misarin.cube3d_import_material_json",
                    "misarin.cube3d_convert_ttf_font",
                    "misarin.cube3d_set_active_face_texture_path",
                ]);
            }
            other => {
                // Allow explicit `misarin.*` command permissions declared by third-party plugins.
                if other.starts_with("misarin.") {
                    policy = policy.allow(other);
                }
            }
        }
    }

    policy
}

pub fn default_plugin_modal_state() -> PluginModalState {
    PluginModalState {
        active: false,
        plugin_id: String::new(),
        modal_id: String::new(),
        title: String::new(),
        description: String::new(),
        viewport_id: String::new(),
        viewport_revision: 0,
        viewport_url: mem_images::blank_placeholder(),
        fields: Vec::new(),
        primary_action_id: String::new(),
        primary_action_label: String::new(),
    }
}

/// Metadata summary of an installed brush pack plugin managed by `PluginManager`.
#[derive(Clone, Debug)]
pub struct InstalledBrushPackInfo {
    pub plugin_id: String,
    pub title: String,
    pub enabled: bool,
}

/// Extracted brush payload from an installed brush pack or single brush file,
/// ready for `CoreState` to import into `brush_library` & `pattern_library`.
#[derive(Clone, Debug)]
pub struct PendingBrushPackageImport {
    pub plugin_id: String,
    pub title: String,
    pub brush_files: Vec<(String, Vec<u8>)>,
    pub external_brushes: Vec<(String, Vec<u8>)>,
    pub external_patterns: Vec<(String, Vec<u8>)>,
}

/// Metadata summary of an installed palette pack plugin managed by `PluginManager`.
#[derive(Clone, Debug)]
pub struct InstalledPalettePackInfo {
    pub plugin_id: String,
    pub title: String,
    pub enabled: bool,
}

/// Extracted palette payload from an installed palette pack or single palette file,
/// ready for `CoreState` to mount into `palette_cards`.
#[derive(Clone, Debug)]
pub struct PendingPalettePackageImport {
    pub plugin_id: String,
    pub title: String,
    pub palette_files: Vec<(String, Vec<u8>)>,
}

pub struct PluginPollResult {
    pub state_changed: bool,
    pub installed_plugins_changed: bool,
    pub pending_brush_imports: Vec<PendingBrushPackageImport>,
    pub pending_palette_imports: Vec<PendingPalettePackageImport>,
}

pub struct PluginManager {
    bundled_dir: PathBuf,
    user_plugins_dir: PathBuf,
    store_cache_dir: PathBuf,
    state_file_path: PathBuf,
    persisted: PersistedPluginsState,
    plugins: Vec<LoadedPlugin>,
    #[cfg(target_family = "wasm")]
    wasm_packages: BTreeMap<String, Vec<u8>>,
    pending_evals: Vec<PendingPluginEval>,
    pending_brush_imports: Vec<PendingBrushPackageImport>,
    pending_palette_imports: Vec<PendingPalettePackageImport>,
    locale: String,
    pub store: PluginStoreClient,
    pub detail: PluginDetailLoader,
    pub last_notice: String,
    pub brush_upload_busy: bool,
    pub brush_upload_status: String,
    pub brush_upload_error: String,
    pub brush_upload_output_path: String,
}

impl PluginManager {
    pub fn initialize(user_data_dir: &Path) -> Self {
        let bundled_dir = discover_bundled_plugins_dir();
        let user_plugins_dir = user_data_dir.join("plugins");
        let store_cache_dir = user_data_dir.join("store_cache");
        let state_file_path = user_data_dir.join("plugins_state.json");
        #[cfg(not(target_family = "wasm"))]
        let _ = std::fs::create_dir_all(&user_plugins_dir);

        let persisted = load_persisted_state(&state_file_path);
        let mut mgr = Self {
            bundled_dir,
            user_plugins_dir,
            store_cache_dir: store_cache_dir.clone(),
            state_file_path,
            persisted,
            plugins: Vec::new(),
            #[cfg(target_family = "wasm")]
            wasm_packages: BTreeMap::new(),
            pending_evals: Vec::new(),
            pending_brush_imports: Vec::new(),
            pending_palette_imports: Vec::new(),
            locale: "zh-Hans".to_string(),
            store: PluginStoreClient::with_cache_dir(store_cache_dir),
            detail: PluginDetailLoader::new(),
            last_notice: String::new(),
            brush_upload_busy: false,
            brush_upload_status: String::new(),
            brush_upload_error: String::new(),
            brush_upload_output_path: String::new(),
        };
        mgr.refresh();
        mgr.store.start_restore_persisted();
        mgr
    }

    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Update active UI locale used by plugin manager, store items, and detail window.
    /// If a plugin detail view is active, automatically reloads localized README and media captions.
    pub fn set_locale(&mut self, locale_tag: &str) {
        let canonical = canonical_plugin_locale(locale_tag);
        if self.locale == canonical {
            return;
        }
        self.locale = canonical.to_string();
        if !self.detail.active_plugin_id.is_empty() {
            let id = self.detail.active_plugin_id.clone();
            let req = self.build_detail_fetch_request(&id);
            self.detail.reload_with_request(req);
        }
    }

    /// Resolve localized brush pack title by `pack_id` (checks installed plugins first, then store index).
    pub fn localized_pack_title(&self, pack_id: &str, locale_tag: &str) -> Option<String> {
        let trimmed = pack_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        let installed = self.plugins.iter().find(|p| p.manifest.id == trimmed);
        let listing = self.store.listings.iter().find(|l| l.id == trimmed);

        if let Some(p) = installed {
            if let Some(t) = p.manifest.localized_i18n_title(locale_tag) {
                return Some(t.to_string());
            }
            if let Some(t) = listing.and_then(|l| l.localized_i18n_title(locale_tag)) {
                return Some(t.to_string());
            }
            let fallback = p.manifest.display_title().trim();
            if !fallback.is_empty() {
                return Some(fallback.to_string());
            }
        }
        if let Some(l) = listing {
            let title = l.localized_title(locale_tag).trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
        None
    }

    /// Collect parsed pack-level 5-language brush localization tables (`brush_lang.json`)
    /// from all installed plugins/brush packs.
    pub fn collect_pack_brush_localizations(
        &self,
    ) -> Vec<(
        String,
        misa_rin_formats::brush_library::PackBrushLocalizationTable,
    )> {
        let mut out = Vec::new();
        for p in &self.plugins {
            if let Some(ref raw) = p.brush_lang_json {
                if let Ok(table) =
                    misa_rin_formats::brush_library::PackBrushLocalizationTable::from_json_bytes(
                        raw,
                    )
                {
                    if !table.is_empty() {
                        out.push((p.manifest.id.clone(), table));
                    }
                }
            }
        }
        out
    }

    pub fn take_pending_brush_imports(&mut self) -> Vec<PendingBrushPackageImport> {
        std::mem::take(&mut self.pending_brush_imports)
    }

    pub fn take_pending_palette_imports(&mut self) -> Vec<PendingPalettePackageImport> {
        std::mem::take(&mut self.pending_palette_imports)
    }

    pub fn localized_pack_palette_title(
        &self,
        pack_id: &str,
        sub_key: &str,
        locale_tag: &str,
    ) -> Option<String> {
        let trimmed = pack_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(p) = self.plugins.iter().find(|p| p.manifest.id == trimmed) {
            if let Some(ref table) = p.palette_lang_table {
                if let Some(t) = table.localized_title(sub_key, locale_tag) {
                    return Some(t.to_string());
                }
            }
        }
        if sub_key.is_empty() || sub_key == "default" {
            return self.localized_pack_title(trimmed, locale_tag);
        }
        None
    }

    pub(crate) fn palette_localizations(
        &self,
        pack_id: &str,
    ) -> Option<&misa_rin_formats::palette::PackPaletteLocalizationTable> {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == pack_id.trim())?
            .palette_lang_table
            .as_ref()
    }

    pub fn localized_pack_palette_swatch_name(
        &self,
        pack_id: &str,
        sub_key: &str,
        index: usize,
        hex: &str,
        locale_tag: &str,
    ) -> Option<String> {
        self.palette_localizations(pack_id)?
            .localized_swatch_name(sub_key, index, hex, locale_tag)
            .map(ToString::to_string)
    }

    pub fn hydrate_store_from_cache(&mut self) {
        let icons = self.store.hydrate_from_disk_cache();
        for icon in icons {
            let url = load_icon_bytes_to_slot(
                &format!("plugin/store-icon/{}", icon.plugin_id),
                &icon.rel_name,
                &icon.bytes,
            );
            self.store.icon_urls.insert(icon.plugin_id, url);
        }
    }

    pub fn refresh_store(&mut self) {
        self.hydrate_store_from_cache();
        self.store.start_refresh();
    }

    pub fn refresh_store_silent(&mut self) {
        self.hydrate_store_from_cache();
        self.store.start_refresh_silent();
    }

    fn build_detail_fetch_request(&self, plugin_id: &str) -> DetailFetchRequest {
        let installed = self.plugins.iter().find(|p| p.manifest.id == plugin_id);
        let listing = self.store.listings.iter().find(|l| l.id == plugin_id);
        let locale = self.locale.as_str();

        let plugin_path = listing
            .map(|l| l.path.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_default();

        let readme_rel = listing
            .and_then(|l| l.localized_i18n_readme(locale))
            .or_else(|| installed.and_then(|p| p.manifest.localized_i18n_readme(locale)))
            .or_else(|| {
                listing
                    .and_then(|l| l.readme.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                installed
                    .and_then(|p| p.manifest.readme.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("README.md")
            .to_string();

        let media = if let Some(l) = listing.filter(|l| !l.media.is_empty()) {
            l.media
                .iter()
                .map(|m| {
                    let mut cloned = m.clone();
                    let fallback = m.display_caption();
                    let cap = l
                        .localized_i18n_media_caption(&m.src, locale)
                        .or_else(|| {
                            installed.and_then(|p| {
                                p.manifest.localized_i18n_media_caption(&m.src, locale)
                            })
                        })
                        .unwrap_or(fallback);
                    cloned.caption = cap.to_string();
                    cloned
                })
                .collect()
        } else if let Some(p) = installed {
            p.manifest
                .media
                .iter()
                .map(|m| {
                    let mut cloned = m.clone();
                    let cap =
                        p.manifest
                            .localized_media_caption(&m.src, m.display_caption(), locale);
                    cloned.caption = cap.to_string();
                    cloned
                })
                .collect()
        } else {
            Vec::new()
        };

        let local_dir = installed.and_then(|p| p.root_dir.clone());
        let base_url = if listing.is_some() {
            self.store.base_url.clone()
        } else {
            String::new()
        };
        let version = listing
            .map(|l| l.version.clone())
            .filter(|v| !v.trim().is_empty())
            .or_else(|| installed.map(|p| p.manifest.version.clone()))
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "latest".to_string());

        DetailFetchRequest {
            plugin_id: plugin_id.to_string(),
            version,
            base_url,
            plugin_path,
            readme_rel,
            local_dir,
            cache_dir: Some(self.store_cache_dir.join("detail")),
            bypass_cache: false,
            media,
        }
    }

    pub fn open_detail(&mut self, plugin_id: &str) -> Result<(), String> {
        let trimmed = plugin_id.trim();
        if trimmed.is_empty() {
            return Err("插件 ID 不能为空".to_string());
        }
        if self.store.listings.is_empty() {
            self.hydrate_store_from_cache();
        }
        let exists_installed = self.plugins.iter().any(|p| p.manifest.id == trimmed);
        let exists_store = self.store.listings.iter().any(|l| l.id == trimmed);
        if !exists_installed && !exists_store {
            return Err(format!("未找到插件: {trimmed}"));
        }
        if !exists_store && !self.store.loaded && !self.store.loading {
            self.store.start_refresh_silent();
        }
        let req = self.build_detail_fetch_request(trimmed);
        self.detail.open_plugin(req, false);
        Ok(())
    }

    pub fn refresh_detail(&mut self) {
        if self.detail.active_plugin_id.is_empty() {
            return;
        }
        let id = self.detail.active_plugin_id.clone();
        let mut req = self.build_detail_fetch_request(&id);
        req.bypass_cache = true;
        self.detail.open_plugin(req, true);
    }

    pub fn select_detail_media(&mut self, index: i64) -> bool {
        if index < 0 {
            return false;
        }
        self.detail.select_media(index as usize)
    }

    pub fn toggle_detail_gif_playing(&mut self) -> bool {
        self.detail.toggle_gif_playing()
    }

    pub fn tick_detail_gif(&mut self, dt_ms: i64) -> bool {
        if dt_ms <= 0 {
            return false;
        }
        self.detail.tick_gif((dt_ms as u32).min(500))
    }

    pub fn install_store_plugin(&mut self, plugin_id: &str) -> Result<(), String> {
        self.store.start_install(plugin_id)?;
        let title = self
            .store
            .listings
            .iter()
            .find(|item| item.id == plugin_id)
            .map(|item| item.display_title().to_string())
            .unwrap_or_else(|| plugin_id.to_string());
        self.last_notice = format!("正在下载插件: {title}…");
        Ok(())
    }

    pub fn bundled_plugins_dir(&self) -> &Path {
        &self.bundled_dir
    }

    pub fn user_plugins_dir(&self) -> &Path {
        &self.user_plugins_dir
    }

    pub fn plugin_assets_dir(&self, plugin_id: &str) -> Option<PathBuf> {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id)
            .and_then(|p| p.root_dir.as_ref().map(|d| d.join("assets")))
            .filter(|d| d.is_dir())
    }

    pub fn plugin_assets_vfs(&self, plugin_id: &str) -> Option<Arc<HashMap<String, Vec<u8>>>> {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id)
            .and_then(|p| p.assets_vfs.clone())
    }

    /// 安全读取指定插件 `assets/` 下相对路径的文件字节（兼容桌面目录与 WASM/ZIP 内存 VFS）。
    /// 自动剔除可选前缀 `assets/` 并阻止路径穿越（`..` 或绝对路径）。
    pub fn read_plugin_asset_bytes(&self, plugin_id: &str, rel_path: &str) -> Option<Vec<u8>> {
        let normalized = rel_path.trim().replace('\\', "/");
        if normalized.is_empty() || normalized.starts_with('/') {
            return None;
        }
        let trimmed = normalized
            .strip_prefix("assets/")
            .unwrap_or(normalized.as_str());
        if trimmed.is_empty()
            || trimmed
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return None;
        }

        // 1. 优先查内存 VFS（ZIP / Web 插件包）
        if let Some(vfs) = self.plugin_assets_vfs(plugin_id) {
            if let Some(bytes) = vfs
                .get(trimmed)
                .or_else(|| vfs.get(&format!("assets/{trimmed}")))
            {
                return Some(bytes.clone());
            }
        }

        // 2. 查桌面插件目录下的 `assets/`
        #[cfg(not(target_family = "wasm"))]
        if let Some(assets_dir) = self.plugin_assets_dir(plugin_id) {
            let candidate = assets_dir.join(trimmed);
            if candidate.is_file() {
                if let Ok(bytes) = std::fs::read(&candidate) {
                    return Some(bytes);
                }
            }
        }
        None
    }

    /// Return cached switchable 3D models exposed by a plugin (manifest `models` or auto-discovered `.glb` files),
    /// with labels localized for `locale` and zero per-frame disk I/O.
    pub fn list_scene3d_models(
        &self,
        plugin_id: &str,
        locale: &str,
    ) -> Vec<PluginScene3dModelOption> {
        let Some(plugin) = self.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
            return Vec::new();
        };
        plugin
            .scene3d_models
            .iter()
            .map(|m| {
                let label = plugin
                    .manifest
                    .localized_i18n_model_label(&m.id, locale)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .or_else(|| {
                        let trimmed = m.label.trim();
                        (!trimmed.is_empty()).then(|| trimmed.to_string())
                    })
                    .unwrap_or_else(|| m.id.clone());
                PluginScene3dModelOption {
                    id: m.id.clone(),
                    label,
                    asset_rel_path: m.asset_rel_path.clone(),
                    meta_rel_path: m.meta_rel_path.clone(),
                }
            })
            .collect()
    }

    pub fn is_enabled(&self, plugin_id: &str) -> bool {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id)
            .is_some_and(|p| p.enabled)
    }

    pub fn has_plugin(&self, plugin_id: &str) -> bool {
        self.plugins.iter().any(|p| p.manifest.id == plugin_id)
    }

    /// Return all installed brush pack plugins with their display title and enabled state.
    pub fn installed_brush_packs(&self) -> Vec<InstalledBrushPackInfo> {
        self.plugins
            .iter()
            .filter(|p| p.manifest.is_brush_package())
            .map(|p| InstalledBrushPackInfo {
                plugin_id: p.manifest.id.clone(),
                title: self
                    .localized_pack_title(&p.manifest.id, &self.locale)
                    .unwrap_or_else(|| p.manifest.localized_title(&self.locale).to_string()),
                enabled: p.enabled,
            })
            .collect()
    }

    /// Scan an installed brush pack plugin (from its extracted directory on desktop or
    /// stored `.msr` ZIP bytes on WASM) and build a `PendingBrushPackageImport` ready to
    /// mount into `BrushLibrary`.
    pub fn load_brush_package_import(&self, plugin_id: &str) -> Option<PendingBrushPackageImport> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id && p.manifest.is_brush_package())?;

        #[cfg(not(target_family = "wasm"))]
        {
            let root = plugin.root_dir.as_ref()?;
            if !root.is_dir() {
                return None;
            }
            let mut files = Vec::new();
            collect_dir_files_recursive(root, root, &mut files);
            let (pending, _, _) = extract_brush_import_from_files(
                &plugin.manifest.id,
                &plugin.manifest.title,
                &files,
            );
            (!pending.brush_files.is_empty()).then_some(pending)
        }
        #[cfg(target_family = "wasm")]
        {
            let bytes = self.wasm_packages.get(plugin_id)?;
            let (_, extracted_files) =
                load_plugin_and_files_from_zip_bytes(bytes, None, &self.persisted).ok()?;
            let (pending, _, _) = extract_brush_import_from_files(
                &plugin.manifest.id,
                &plugin.manifest.title,
                &extracted_files,
            );
            (!pending.brush_files.is_empty()).then_some(pending)
        }
    }

    /// Return all installed palette pack plugins with their display title and enabled state.
    pub fn installed_palette_packs(&self) -> Vec<InstalledPalettePackInfo> {
        self.plugins
            .iter()
            .filter(|p| p.manifest.is_palette_package())
            .map(|p| InstalledPalettePackInfo {
                plugin_id: p.manifest.id.clone(),
                title: self
                    .localized_pack_title(&p.manifest.id, &self.locale)
                    .unwrap_or_else(|| p.manifest.localized_title(&self.locale).to_string()),
                enabled: p.enabled,
            })
            .collect()
    }

    /// Scan an installed palette pack plugin and build a `PendingPalettePackageImport`
    /// ready to mount into `CoreState::palette_cards`.
    pub fn load_palette_package_import(
        &self,
        plugin_id: &str,
    ) -> Option<PendingPalettePackageImport> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id && p.manifest.is_palette_package())?;

        #[cfg(not(target_family = "wasm"))]
        {
            let root = plugin.root_dir.as_ref()?;
            if !root.is_dir() {
                return None;
            }
            let mut files = Vec::new();
            collect_dir_files_recursive(root, root, &mut files);
            let (pending, _, _) = extract_palette_import_from_files(
                &plugin.manifest.id,
                &plugin.manifest.title,
                &files,
            );
            (!pending.palette_files.is_empty()).then_some(pending)
        }
        #[cfg(target_family = "wasm")]
        {
            let bytes = self.wasm_packages.get(plugin_id)?;
            let (_, extracted_files) =
                load_plugin_and_files_from_zip_bytes(bytes, None, &self.persisted).ok()?;
            let (pending, _, _) = extract_palette_import_from_files(
                &plugin.manifest.id,
                &plugin.manifest.title,
                &extracted_files,
            );
            (!pending.palette_files.is_empty()).then_some(pending)
        }
    }

    /// Rescan bundled and user plugin directories, rasterizing icons into `mem_images`.
    pub fn refresh(&mut self) {
        // Preserve already-initialized JS runtimes for enabled plugins whose source has not changed.
        let mut prev_runtimes: HashMap<String, (String, Mutex<Option<PluginJsRuntime>>)> =
            HashMap::new();
        for p in self.plugins.drain(..) {
            if p.enabled {
                prev_runtimes.insert(p.manifest.id, (p.entry_source, p.runtime));
            }
        }

        let mut discovered: BTreeMap<String, LoadedPlugin> = BTreeMap::new();

        // 1. Scan optional local bundled plugins directory (e.g. dev overrides or custom builds).
        #[cfg(not(target_family = "wasm"))]
        {
            if self.bundled_dir.is_dir() {
                for plugin in
                    scan_plugin_dir(&self.bundled_dir, PluginSource::Bundled, &self.persisted)
                {
                    discovered.insert(plugin.manifest.id.clone(), plugin);
                }
            }
        }

        // 2. Scan user plugins directory (overrides bundled if same id).
        #[cfg(not(target_family = "wasm"))]
        {
            if self.user_plugins_dir.is_dir() {
                for plugin in
                    scan_plugin_dir(&self.user_plugins_dir, PluginSource::User, &self.persisted)
                {
                    discovered.insert(plugin.manifest.id.clone(), plugin);
                }
            }
        }

        // 3. On Web (`wasm32`), reconstruct installed user plugins from in-memory `.msr` packages.
        #[cfg(target_family = "wasm")]
        {
            for bytes in self.wasm_packages.values() {
                if let Ok(plugin) = load_plugin_from_zip_bytes(bytes, None, &self.persisted) {
                    discovered.insert(plugin.manifest.id.clone(), plugin);
                }
            }
        }

        // Keep stable order: Bundled official plugins first, then user plugins sorted by id.
        let mut plugins: Vec<LoadedPlugin> = discovered.into_values().collect();
        plugins.sort_by(|a, b| {
            let rank = |p: &LoadedPlugin| match (p.source.clone(), p.manifest.id.as_str()) {
                (PluginSource::Bundled, "minecraft-bedrock-3d") => (0u8, String::new()),
                (PluginSource::Bundled, "cube-3d-text") => (1u8, String::new()),
                (PluginSource::Bundled, id) => (2u8, id.to_string()),
                (PluginSource::User, id) => (3u8, id.to_string()),
            };
            rank(a).cmp(&rank(b))
        });

        for p in &mut plugins {
            if p.enabled {
                if let Some((old_src, rt)) = prev_runtimes.remove(&p.manifest.id) {
                    if old_src == p.entry_source {
                        p.runtime = rt;
                    }
                }
            }
        }

        self.plugins = plugins;
    }

    /// Enable or disable a plugin and persist `plugins_state.json`.
    /// Returns `true` if the plugin was disabled (caller should close its floating cards/modals/3D scenes).
    pub fn set_enabled(&mut self, plugin_id: &str, enabled: bool) -> Result<bool, String> {
        let Some(plugin) = self.plugins.iter_mut().find(|p| p.manifest.id == plugin_id) else {
            return Err(format!("未找到插件: {plugin_id}"));
        };
        let was_enabled = plugin.enabled;
        plugin.enabled = enabled;
        if !enabled {
            // Immediately destroy JS context and cancel pending evals for this plugin.
            if let Ok(mut rt) = plugin.runtime.lock() {
                *rt = None;
            }
            plugin.has_error = false;
            plugin.error_message.clear();
            self.pending_evals.retain(|e| e.plugin_id != plugin_id);
        }
        self.persisted
            .enabled
            .insert(plugin_id.to_string(), enabled);
        save_persisted_state(&self.state_file_path, &self.persisted);
        self.last_notice = if enabled {
            format!("已启用插件: {}", plugin.manifest.title)
        } else {
            format!("已禁用插件: {}", plugin.manifest.title)
        };
        Ok(was_enabled && !enabled)
    }

    /// Install an external plugin or brush pack from a local directory (containing `pack.json`/`plugin.json`),
    /// a `.msr`/`.zip`/`.mrplugin` archive, or a single `.mrb`/`.kpp`/`.bundle`/`.myb` brush file.
    pub fn install_from_path(&mut self, raw_path: &str) -> Result<String, String> {
        #[cfg(target_family = "wasm")]
        {
            let trimmed = raw_path.trim();
            if trimmed.is_empty() {
                return Err("插件路径为空".to_string());
            }
            let file_name = file_io::display_name(trimmed);
            let bytes =
                file_io::read_bytes(trimmed).map_err(|e| format!("读取本地插件包失败: {e}"))?;
            return self.install_from_package_bytes(&bytes, Some(&file_name), None);
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let trimmed = raw_path.trim();
            if trimmed.is_empty() {
                return Err("插件路径为空".to_string());
            }
            let resolved = if file_io::is_url_target(trimmed) {
                bern::files::file_path(trimmed)
                    .ok_or_else(|| "无法解析插件本地文件路径".to_string())?
            } else {
                PathBuf::from(trimmed)
            };

            if resolved.is_dir() {
                let manifest_path = find_manifest_in_dir(&resolved)
                    .ok_or_else(|| "目录中未找到 pack.json 或 plugin.json".to_string())?;
                let manifest_text = std::fs::read_to_string(&manifest_path)
                    .map_err(|e| format!("读取插件清单失败: {e}"))?;
                let mut manifest: PluginManifest = serde_json::from_str(&manifest_text)
                    .map_err(|e| format!("解析插件清单失败: {e}"))?;
                manifest.normalize();
                validate_plugin_manifest(&manifest, None)?;
                let dest_dir = self.user_plugins_dir.join(&manifest.id);
                if dest_dir.exists() {
                    std::fs::remove_dir_all(&dest_dir)
                        .map_err(|e| format!("清理旧插件目录失败: {e}"))?;
                }
                copy_dir_recursive(&resolved, &dest_dir)?;
                let is_brush = manifest.is_brush_package();
                let is_palette = manifest.is_palette_package();
                if is_brush {
                    let mut collected = Vec::new();
                    collect_dir_files_recursive(&dest_dir, &dest_dir, &mut collected);
                    let (pending, _, _) =
                        extract_brush_import_from_files(&manifest.id, &manifest.title, &collected);
                    if !pending.brush_files.is_empty() {
                        self.pending_brush_imports.push(pending);
                    }
                } else if is_palette {
                    let mut collected = Vec::new();
                    collect_dir_files_recursive(&dest_dir, &dest_dir, &mut collected);
                    let (pending, _, _) = extract_palette_import_from_files(
                        &manifest.id,
                        &manifest.title,
                        &collected,
                    );
                    if !pending.palette_files.is_empty() {
                        self.pending_palette_imports.push(pending);
                    }
                }
                self.persisted
                    .enabled
                    .insert(manifest.id.clone(), manifest.default_enabled);
                save_persisted_state(&self.state_file_path, &self.persisted);
                let title = manifest.title.clone();
                let id = manifest.id.clone();
                self.refresh();
                self.last_notice = if is_palette {
                    format!("已安装调色板: {title}")
                } else if is_brush {
                    format!("已安装笔刷包: {title}")
                } else {
                    format!("已安装插件: {title}")
                };
                return Ok(id);
            }

            if resolved.is_file() {
                let file_name = resolved
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(ToString::to_string);
                let bytes =
                    std::fs::read(&resolved).map_err(|e| format!("读取插件安装包失败: {e}"))?;
                let id = self.install_from_package_bytes(&bytes, file_name.as_deref(), None)?;
                return Ok(id);
            }

            Err(format!("插件路径不存在: {}", resolved.display()))
        }
    }

    pub fn install_from_zip_bytes(
        &mut self,
        bytes: &[u8],
        expected_store: Option<&StoreListing>,
    ) -> Result<String, String> {
        let hint_name = expected_store.map(|s| s.package.as_str());
        self.install_from_package_bytes(bytes, hint_name, expected_store)
    }

    pub fn install_from_package_bytes(
        &mut self,
        bytes: &[u8],
        source_file_name: Option<&str>,
        expected_store: Option<&StoreListing>,
    ) -> Result<String, String> {
        // Check whether `bytes` is a single-file palette (.gpl / .ase / .aseprite / palette .json) without pack.json.
        if let Some(single_pal_ext) =
            detect_single_palette_payload(bytes, source_file_name, expected_store)
        {
            return self.install_single_palette_bytes(
                bytes,
                single_pal_ext,
                source_file_name,
                expected_store,
            );
        }

        // Check whether `bytes` is a single-file brush (.mrb / .kpp / .bundle / .myb) without pack.json/plugin.json.
        if let Some(single_ext) =
            detect_single_brush_payload(bytes, source_file_name, expected_store)
        {
            return self.install_single_brush_bytes(
                bytes,
                single_ext,
                source_file_name,
                expected_store,
            );
        }

        #[cfg(target_family = "wasm")]
        {
            let (plugin, extracted_files) =
                load_plugin_and_files_from_zip_bytes(bytes, expected_store, &self.persisted)?;
            let id = plugin.manifest.id.clone();
            let title = plugin.manifest.title.clone();
            let default_enabled = plugin.manifest.default_enabled;
            let is_palette = plugin.manifest.is_palette_package()
                || expected_store.is_some_and(StoreListing::is_palette_package);
            let is_brush = !is_palette
                && (plugin.manifest.is_brush_package()
                    || expected_store.is_some_and(StoreListing::is_brush_package));
            if is_palette {
                let (pending, _, _) =
                    extract_palette_import_from_files(&id, &title, &extracted_files);
                if !pending.palette_files.is_empty() {
                    self.pending_palette_imports.push(pending);
                }
            } else if is_brush {
                let (pending, _, _) =
                    extract_brush_import_from_files(&id, &title, &extracted_files);
                if !pending.brush_files.is_empty() {
                    self.pending_brush_imports.push(pending);
                }
            }
            self.wasm_packages.insert(id.clone(), bytes.to_vec());
            crate::web_plugin_bridge::idb_put_plugin(&id, bytes);
            self.persisted.enabled.insert(id.clone(), default_enabled);
            save_persisted_state(&self.state_file_path, &self.persisted);
            self.refresh();
            self.last_notice = if is_palette {
                format!("已安装调色板: {title}")
            } else if is_brush {
                format!("已安装笔刷包: {title}")
            } else {
                format!("已安装插件: {title}")
            };
            return Ok(id);
        }

        #[cfg(not(target_family = "wasm"))]
        {
            use std::io::{Cursor, Read};

            const MAX_FILES: usize = 2048;
            const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

            let cursor = Cursor::new(bytes);
            let mut archive = zip::ZipArchive::new(cursor)
                .map_err(|e| format!("不是有效的 .msr / .zip / .mrplugin 插件包: {e}"))?;
            if archive.len() > MAX_FILES {
                return Err(format!("插件压缩包文件数过多（超过 {MAX_FILES}）"));
            }

            // First pass: validate all entry paths against traversal and locate `pack.json` or `plugin.json`.
            let mut entry_paths: Vec<(usize, PathBuf, bool)> = Vec::with_capacity(archive.len());
            let mut manifest_idx_and_prefix: Option<(usize, Option<PathBuf>, bool)> = None;
            let mut total_uncompressed: u64 = 0;

            for i in 0..archive.len() {
                let file = archive
                    .by_index(i)
                    .map_err(|e| format!("读取压缩包条目失败: {e}"))?;
                let rel = sanitize_archive_rel_path(file.name())?;
                if rel.as_os_str().is_empty() {
                    continue;
                }
                if !file.is_dir() {
                    total_uncompressed = total_uncompressed.saturating_add(file.size());
                    if total_uncompressed > MAX_TOTAL_BYTES {
                        return Err("插件压缩包解压体积超过 64MB 上限".to_string());
                    }
                    let fname = rel.file_name().and_then(|s| s.to_str());
                    let is_pack_json = fname == Some("pack.json");
                    let is_plugin_json = fname == Some("plugin.json");
                    if is_pack_json || is_plugin_json {
                        let comps: Vec<_> = rel.components().collect();
                        let candidate = if comps.len() == 1 {
                            Some((i, None, is_pack_json))
                        } else if comps.len() == 2 {
                            let prefix = PathBuf::from(comps[0].as_os_str());
                            Some((i, Some(prefix), is_pack_json))
                        } else {
                            None
                        };
                        if let Some(cand) = candidate {
                            let replace = match &manifest_idx_and_prefix {
                                None => true,
                                Some((_, _, existing_is_pack)) => !existing_is_pack && cand.2,
                            };
                            if replace {
                                manifest_idx_and_prefix = Some(cand);
                            }
                        }
                    }
                }
                entry_paths.push((i, rel, file.is_dir()));
            }

            let Some((manifest_idx, strip_prefix, _)) = manifest_idx_and_prefix else {
                return Err("插件压缩包内未找到 pack.json 或 plugin.json".to_string());
            };

            let mut manifest: PluginManifest = {
                let mut mf = archive
                    .by_index(manifest_idx)
                    .map_err(|e| format!("读取压缩包内插件清单失败: {e}"))?;
                let mut txt = String::new();
                mf.read_to_string(&mut txt)
                    .map_err(|e| format!("解码插件清单 UTF-8 失败: {e}"))?;
                serde_json::from_str(&txt).map_err(|e| format!("解析插件清单失败: {e}"))?
            };
            manifest.normalize();
            validate_plugin_manifest(&manifest, expected_store)?;

            let is_palette = manifest.is_palette_package()
                || expected_store.is_some_and(StoreListing::is_palette_package);
            let is_brush = !is_palette
                && (manifest.is_brush_package()
                    || expected_store.is_some_and(StoreListing::is_brush_package));

            std::fs::create_dir_all(&self.user_plugins_dir)
                .map_err(|e| format!("创建用户插件目录失败: {e}"))?;
            let dest_dir = self.user_plugins_dir.join(&manifest.id);
            let staging_dir = self.user_plugins_dir.join(format!(
                ".staging_{}_{}",
                manifest.id,
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&staging_dir);
            std::fs::create_dir_all(&staging_dir)
                .map_err(|e| format!("创建插件解压临时目录失败: {e}"))?;

            let mut extracted_files: Vec<(String, Vec<u8>)> = Vec::new();
            for (i, rel, is_dir) in entry_paths {
                let stripped = if let Some(ref prefix) = strip_prefix {
                    match rel.strip_prefix(prefix) {
                        Ok(p) => p.to_path_buf(),
                        Err(_) => continue,
                    }
                } else {
                    rel
                };
                if stripped.as_os_str().is_empty() {
                    continue;
                }
                let out_path = staging_dir.join(&stripped);
                if is_dir {
                    std::fs::create_dir_all(&out_path)
                        .map_err(|e| format!("创建插件子目录失败: {e}"))?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建插件父目录失败: {e}"))?;
                    }
                    let mut entry = archive
                        .by_index(i)
                        .map_err(|e| format!("解压插件文件失败: {e}"))?;
                    let mut buf = Vec::with_capacity(entry.size().min(1024 * 1024) as usize);
                    entry
                        .read_to_end(&mut buf)
                        .map_err(|e| format!("读取插件文件失败: {e}"))?;
                    if is_brush || is_palette {
                        let key = stripped
                            .to_string_lossy()
                            .replace('\\', "/")
                            .trim_start_matches("./")
                            .to_string();
                        extracted_files.push((key, buf.clone()));
                    }
                    std::fs::write(&out_path, buf).map_err(|e| format!("写入插件文件失败: {e}"))?;
                }
            }

            if is_palette {
                let (pending, _, _) = extract_palette_import_from_files(
                    &manifest.id,
                    &manifest.title,
                    &extracted_files,
                );
                if !pending.palette_files.is_empty() {
                    self.pending_palette_imports.push(pending);
                }
            } else if is_brush {
                let (pending, _, _) = extract_brush_import_from_files(
                    &manifest.id,
                    &manifest.title,
                    &extracted_files,
                );
                if !pending.brush_files.is_empty() {
                    self.pending_brush_imports.push(pending);
                }
            }

            if dest_dir.exists() {
                std::fs::remove_dir_all(&dest_dir)
                    .map_err(|e| format!("替换旧插件目录失败: {e}"))?;
            }
            std::fs::rename(&staging_dir, &dest_dir)
                .map_err(|e| format!("安装插件目录失败: {e}"))?;

            self.persisted
                .enabled
                .insert(manifest.id.clone(), manifest.default_enabled);
            save_persisted_state(&self.state_file_path, &self.persisted);
            let title = manifest.title.clone();
            let id = manifest.id.clone();
            self.refresh();
            self.last_notice = if is_palette {
                format!("已安装调色板: {title}")
            } else if is_brush {
                format!("已安装笔刷包: {title}")
            } else {
                format!("已安装插件: {title}")
            };
            Ok(id)
        }
    }

    fn install_single_brush_bytes(
        &mut self,
        bytes: &[u8],
        ext: &str,
        source_file_name: Option<&str>,
        expected_store: Option<&StoreListing>,
    ) -> Result<String, String> {
        let base_file_name = source_file_name
            .and_then(|s| s.rsplit(['/', '\\']).next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("brush.{ext}"));
        let stem = Path::new(&base_file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("brush");

        let id = expected_store
            .map(|s| s.id.trim().to_string())
            .filter(|s| is_valid_plugin_id(s))
            .unwrap_or_else(|| sanitize_brush_pack_id(stem));
        let title = expected_store
            .map(|s| s.display_title().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| stem.to_string());
        let version = expected_store
            .map(|s| s.version.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "1.0.0".to_string());
        let author = expected_store
            .map(|s| s.author.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "MisaRin User".to_string());
        let description = expected_store
            .map(|s| s.description.clone())
            .unwrap_or_default();

        let brush_format = if ext == "mrb" {
            "mrb".to_string()
        } else {
            "kpp".to_string()
        };
        let brush_count = if ext == "bundle" {
            count_brushes_in_bundle_zip(bytes).max(1)
        } else {
            1
        };

        let icon_bytes: Option<Vec<u8>> = if ext == "kpp" && bytes.starts_with(b"\x89PNG") {
            Some(bytes.to_vec())
        } else if ext == "bundle" {
            extract_first_kpp_from_bundle_zip(bytes)
        } else {
            None
        };

        let mut pack_json = serde_json::json!({
            "schema_version": 1,
            "id": id,
            "name": title,
            "title": title,
            "description": description,
            "version": version,
            "author": author,
            "kind": "brush_pack",
            "category": "brush",
            "brush_format": brush_format,
            "brush_count": brush_count,
            "minHostVersion": "0.7.0",
            "icon": icon_bytes.as_ref().map(|_| "icon.png"),
        });
        if let Some(store_i18n) = expected_store
            .filter(|s| !s.i18n.is_empty())
            .map(|s| &s.i18n)
        {
            if let Ok(val) = serde_json::to_value(store_i18n) {
                pack_json["i18n"] = val;
            }
        }
        let pack_json_bytes = serde_json::to_vec_pretty(&pack_json)
            .map_err(|e| format!("序列化笔刷包清单失败: {e}"))?;

        #[cfg(not(target_family = "wasm"))]
        {
            std::fs::create_dir_all(&self.user_plugins_dir)
                .map_err(|e| format!("创建用户插件目录失败: {e}"))?;
            let dest_dir = self.user_plugins_dir.join(&id);
            if dest_dir.exists() {
                std::fs::remove_dir_all(&dest_dir)
                    .map_err(|e| format!("清理旧笔刷包目录失败: {e}"))?;
            }
            std::fs::create_dir_all(&dest_dir).map_err(|e| format!("创建笔刷包目录失败: {e}"))?;
            std::fs::write(dest_dir.join("pack.json"), &pack_json_bytes)
                .map_err(|e| format!("写入笔刷包清单失败: {e}"))?;
            std::fs::write(dest_dir.join(&base_file_name), bytes)
                .map_err(|e| format!("写入笔刷文件失败: {e}"))?;
            if let Some(ref png) = icon_bytes {
                let _ = std::fs::write(dest_dir.join("icon.png"), png);
            }
        }

        #[cfg(target_family = "wasm")]
        {
            use std::io::Write;
            let mut cursor = std::io::Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default();
                let _ = zw.start_file("pack.json", opts);
                let _ = zw.write_all(&pack_json_bytes);
                let _ = zw.start_file(&base_file_name, opts);
                let _ = zw.write_all(bytes);
                if let Some(ref png) = icon_bytes {
                    let _ = zw.start_file("icon.png", opts);
                    let _ = zw.write_all(png);
                }
                let _ = zw.finish();
            }
            let wrapped = cursor.into_inner();
            self.wasm_packages.insert(id.clone(), wrapped.clone());
            crate::web_plugin_bridge::idb_put_plugin(&id, &wrapped);
        }

        self.pending_brush_imports.push(PendingBrushPackageImport {
            plugin_id: id.clone(),
            title: title.clone(),
            brush_files: vec![(base_file_name, bytes.to_vec())],
            external_brushes: Vec::new(),
            external_patterns: Vec::new(),
        });

        self.persisted.enabled.insert(id.clone(), true);
        save_persisted_state(&self.state_file_path, &self.persisted);
        self.refresh();
        self.last_notice = format!("已安装笔刷包: {title}");
        Ok(id)
    }

    fn install_single_palette_bytes(
        &mut self,
        bytes: &[u8],
        ext: &str,
        source_file_name: Option<&str>,
        expected_store: Option<&StoreListing>,
    ) -> Result<String, String> {
        let base_file_name = source_file_name
            .and_then(|s| s.rsplit(['/', '\\']).next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("palette.{ext}"));
        let stem = Path::new(&base_file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("palette");

        let parsed = misa_rin_formats::palette::import_palette(bytes, ext, Some(stem))
            .map_err(|e| format!("解析调色板文件失败: {e}"))?;

        let id = expected_store
            .map(|s| s.id.trim().to_string())
            .filter(|s| is_valid_plugin_id(s))
            .unwrap_or_else(|| sanitize_brush_pack_id(stem));
        let title = expected_store
            .map(|s| s.display_title().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if !parsed.name.trim().is_empty() {
                    parsed.name.trim().to_string()
                } else {
                    stem.to_string()
                }
            });
        let version = expected_store
            .map(|s| s.version.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "1.0.0".to_string());
        let author = expected_store
            .map(|s| s.author.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "MisaRin User".to_string());
        let description = expected_store
            .map(|s| s.description.clone())
            .unwrap_or_default();

        let palette_format = match ext {
            "gpl" => "gpl",
            "ase" | "aseprite" => "ase",
            _ => "json",
        };
        let color_count = parsed.colors.len() as u32;
        let icon_rgba = render_procedural_palette_icon_rgba(&parsed.colors, 256, 256);
        let icon_bytes = misa_rin_formats::export::encode_png_rgba(&icon_rgba, 256, 256).ok();

        let mut pack_json = serde_json::json!({
            "schema_version": 1,
            "id": id,
            "name": title,
            "title": title,
            "description": description,
            "version": version,
            "author": author,
            "kind": "palette_pack",
            "category": "palette",
            "palette_format": palette_format,
            "color_count": color_count,
            "minHostVersion": "0.7.6",
            "icon": icon_bytes.as_ref().map(|_| "icon.png"),
        });
        if let Some(store_i18n) = expected_store
            .filter(|s| !s.i18n.is_empty())
            .map(|s| &s.i18n)
        {
            if let Ok(val) = serde_json::to_value(store_i18n) {
                pack_json["i18n"] = val;
            }
        }
        let pack_json_bytes = serde_json::to_vec_pretty(&pack_json)
            .map_err(|e| format!("序列化调色板清单失败: {e}"))?;
        let rel_palette_path = format!("palettes/{base_file_name}");

        #[cfg(not(target_family = "wasm"))]
        {
            std::fs::create_dir_all(&self.user_plugins_dir)
                .map_err(|e| format!("创建用户插件目录失败: {e}"))?;
            let dest_dir = self.user_plugins_dir.join(&id);
            if dest_dir.exists() {
                std::fs::remove_dir_all(&dest_dir)
                    .map_err(|e| format!("清理旧调色板包目录失败: {e}"))?;
            }
            std::fs::create_dir_all(dest_dir.join("palettes"))
                .map_err(|e| format!("创建调色板包目录失败: {e}"))?;
            std::fs::write(dest_dir.join("pack.json"), &pack_json_bytes)
                .map_err(|e| format!("写入调色板清单失败: {e}"))?;
            std::fs::write(dest_dir.join(&rel_palette_path), bytes)
                .map_err(|e| format!("写入调色板文件失败: {e}"))?;
            if let Some(ref png) = icon_bytes {
                let _ = std::fs::write(dest_dir.join("icon.png"), png);
            }
        }

        #[cfg(target_family = "wasm")]
        {
            use std::io::Write;
            let mut cursor = std::io::Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default();
                let _ = zw.start_file("pack.json", opts);
                let _ = zw.write_all(&pack_json_bytes);
                let _ = zw.start_file(&rel_palette_path, opts);
                let _ = zw.write_all(bytes);
                if let Some(ref png) = icon_bytes {
                    let _ = zw.start_file("icon.png", opts);
                    let _ = zw.write_all(png);
                }
                let _ = zw.finish();
            }
            let wrapped = cursor.into_inner();
            self.wasm_packages.insert(id.clone(), wrapped.clone());
            crate::web_plugin_bridge::idb_put_plugin(&id, &wrapped);
        }

        self.pending_palette_imports
            .push(PendingPalettePackageImport {
                plugin_id: id.clone(),
                title: title.clone(),
                palette_files: vec![(rel_palette_path, bytes.to_vec())],
            });

        self.persisted.enabled.insert(id.clone(), true);
        save_persisted_state(&self.state_file_path, &self.persisted);
        self.refresh();
        self.last_notice = format!("已安装调色板: {title}");
        Ok(id)
    }

    /// Uninstall a `PluginSource::User` plugin by id.
    pub fn uninstall(&mut self, plugin_id: &str) -> Result<(), String> {
        let Some(plugin) = self.plugins.iter().find(|p| p.manifest.id == plugin_id) else {
            return Err(format!("未找到插件: {plugin_id}"));
        };
        if plugin.source != PluginSource::User {
            return Err("预装插件不可卸载，可在插件管理中禁用".to_string());
        }
        let title = plugin.manifest.title.clone();
        let root_dir = plugin.root_dir.clone();

        // Destroy runtime & pending evals first.
        let _ = self.set_enabled(plugin_id, false);
        self.persisted.enabled.remove(plugin_id);
        save_persisted_state(&self.state_file_path, &self.persisted);

        #[cfg(not(target_family = "wasm"))]
        if let Some(dir) = root_dir {
            if dir.starts_with(&self.user_plugins_dir) && dir.is_dir() {
                std::fs::remove_dir_all(&dir).map_err(|e| format!("删除插件目录失败: {e}"))?;
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = root_dir;
            self.wasm_packages.remove(plugin_id);
            crate::web_plugin_bridge::idb_delete_plugin(plugin_id);
        }

        mem_images::remove_slot(&format!("plugin/icon/{plugin_id}"));
        self.refresh();
        self.last_notice = format!("已卸载插件: {title}");
        Ok(())
    }

    /// Invoke a plugin's exported async hook (`onMenuAction`, `onCardAction`, `onModalAction`)
    /// inside its isolated `bern::script::Context` without blocking the UI thread.
    pub fn invoke_hook(
        &mut self,
        plugin_id: &str,
        hook_name: &str,
        mut args: Vec<Value>,
    ) -> Result<(), String> {
        let idx = self
            .plugins
            .iter()
            .position(|p| p.manifest.id == plugin_id)
            .ok_or_else(|| format!("未找到插件: {plugin_id}"))?;
        if !self.plugins[idx].enabled {
            return Err(format!("插件未启用: {}", self.plugins[idx].manifest.title));
        }
        if plugin_id == ANIME_HEAD_PLUGIN_ID && hook_name == "onMenuAction" {
            let menus = &self.plugins[idx].manifest.menus;
            let action = args.first().and_then(Value::as_str).unwrap_or_default();
            let legacy = menus.iter().any(|m| m.id == CLASSIC_HEAD_ACTION);
            if legacy && matches!(action, "insert_head_layer" | "insert_head_reference") {
                // 旧脚本的参考菜单也走默认分支，需显式选择少女模型。
                args[0] = Value::String(CLASSIC_HEAD_ACTION.into());
            } else if !visible_head_menu(action, legacy) {
                return Err("此人头模型入口已停用".into());
            }
        }

        let eval = {
            let plugin = &mut self.plugins[idx];
            if plugin.entry_source.trim().is_empty() {
                plugin.has_error = true;
                plugin.error_message = "插件入口脚本为空".to_string();
                return Err(plugin.error_message.clone());
            }

            let mut rt_guard = plugin
                .runtime
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if rt_guard.is_none() {
                let policy =
                    build_plugin_cli_policy(&plugin.manifest.id, &plugin.manifest.permissions);
                let ctx = bern::script::Context::with_policy(policy)
                    .map_err(|e| format!("无法初始化插件 JS 运行时 ({plugin_id}): {e}"))?;
                *rt_guard = Some(PluginJsRuntime {
                    ctx,
                    entry_loaded: false,
                });
            }
            let rt = rt_guard.as_mut().expect("plugin JS runtime initialized");

            let pid_json =
                serde_json::to_string(&plugin.manifest.id).unwrap_or_else(|_| "\"\"".into());
            let hook_json = serde_json::to_string(hook_name).unwrap_or_else(|_| "\"\"".into());
            let args_json = serde_json::to_string(&args).unwrap_or_else(|_| "[]".into());

            let bootstrap = if !rt.entry_loaded {
                rt.entry_loaded = true;
                format!("{}\n", plugin.entry_source)
            } else {
                String::new()
            };

            let code = format!(
                "{bootstrap}(async () => {{\n\
                  const __reg = (globalThis.__misarinPlugins && globalThis.__misarinPlugins[{pid_json}]) || null;\n\
                  const __fn = (__reg && typeof __reg[{hook_json}] === 'function') ? __reg[{hook_json}] : (typeof globalThis[{hook_json}] === 'function' ? globalThis[{hook_json}] : null);\n\
                  if (!__fn) {{ throw new Error('Plugin hook not found: ' + {hook_json}); }}\n\
                  const __args = {args_json};\n\
                  return await __fn(...__args);\n\
                }})()"
            );

            rt.ctx.eval(code)
        };

        let mut eval = eval;
        let waker = make_plugin_std_waker();
        let mut cx = TaskContext::from_waker(&waker);
        match Pin::new(&mut eval).poll(&mut cx) {
            Poll::Ready(Ok(_)) => {
                self.plugins[idx].has_error = false;
                self.plugins[idx].error_message.clear();
                Ok(())
            }
            Poll::Ready(Err(err)) => {
                let msg = format!("插件 {plugin_id} 执行 {hook_name} 失败: {err}");
                self.plugins[idx].has_error = true;
                self.plugins[idx].error_message = msg.clone();
                self.last_notice = msg.clone();
                Err(msg)
            }
            Poll::Pending => {
                self.pending_evals.push(PendingPluginEval {
                    plugin_id: plugin_id.to_string(),
                    hook_name: hook_name.to_string(),
                    eval,
                });
                Ok(())
            }
        }
    }

    /// Drain completed background plugin JS hook evaluations and store download jobs.
    pub fn poll_background_work(&mut self) -> PluginPollResult {
        let mut state_changed = self.poll_pending_evals();
        let mut installed_plugins_changed = false;

        for event in self.store.drain_events() {
            state_changed = true;
            match event {
                StoreJobEvent::IndexLoaded {
                    listings,
                    base_url,
                    icons,
                    trusted_files,
                    etag,
                    revision,
                    icons_pending: _,
                } => {
                    self.store.listings = listings;
                    self.store.base_url = base_url;
                    self.store.trusted_files = trusted_files;
                    self.store.cached_etag = etag;
                    self.store.cached_revision = revision;
                    self.store.loading = false;
                    self.store.loaded = true;
                    self.store.error.clear();
                    for icon in icons {
                        let url = load_icon_bytes_to_slot(
                            &format!("plugin/store-icon/{}", icon.plugin_id),
                            &icon.rel_name,
                            &icon.bytes,
                        );
                        self.store.icon_urls.insert(icon.plugin_id, url);
                    }
                    if !self.detail.active_plugin_id.is_empty()
                        && self
                            .store
                            .listings
                            .iter()
                            .any(|l| l.id == self.detail.active_plugin_id)
                    {
                        let id = self.detail.active_plugin_id.clone();
                        let req = self.build_detail_fetch_request(&id);
                        self.detail.open_plugin(req, true);
                    }
                }
                StoreJobEvent::IconsLoaded { icons } => {
                    for icon in icons {
                        let url = load_icon_bytes_to_slot(
                            &format!("plugin/store-icon/{}", icon.plugin_id),
                            &icon.rel_name,
                            &icon.bytes,
                        );
                        self.store.icon_urls.insert(icon.plugin_id, url);
                    }
                }
                StoreJobEvent::IndexNotModified { base_url } => {
                    if !base_url.trim().is_empty() {
                        self.store.base_url = base_url;
                    }
                    self.store.loading = false;
                    self.store.loaded = true;
                    self.store.error.clear();
                }
                StoreJobEvent::IndexFailed { error, silent } => {
                    self.store.loading = false;
                    if silent && !self.store.listings.is_empty() {
                        log::warn!("插件商店后台校验失败（沿用本地缓存）: {error}");
                    } else {
                        self.store.error = error.clone();
                        self.last_notice = format!("获取插件商店列表失败: {error}");
                    }
                }
                StoreJobEvent::PackageDownloaded { listing, bytes } => {
                    self.store.installing_id = None;
                    match self.install_from_zip_bytes(&bytes, Some(&listing)) {
                        Ok(_) => {
                            self.store.item_errors.remove(&listing.id);
                            installed_plugins_changed = true;
                        }
                        Err(err) => {
                            self.store
                                .item_errors
                                .insert(listing.id.clone(), err.clone());
                            self.last_notice = format!("安装插件失败: {err}");
                        }
                    }
                }
                #[cfg(target_family = "wasm")]
                StoreJobEvent::RestoredPackages { packages } => {
                    let mut restored_any = false;
                    for (id, bytes) in packages {
                        if !self.wasm_packages.contains_key(&id)
                            && load_plugin_from_zip_bytes(&bytes, None, &self.persisted).is_ok()
                        {
                            self.wasm_packages.insert(id, bytes);
                            restored_any = true;
                        }
                    }
                    if restored_any {
                        self.refresh();
                        installed_plugins_changed = true;
                    }
                }
                StoreJobEvent::PackageFailed { plugin_id, error } => {
                    self.store.installing_id = None;
                    self.store.item_errors.insert(plugin_id, error.clone());
                    self.last_notice = format!("下载插件失败: {error}");
                }
            }
        }

        if self.detail.drain_events() {
            state_changed = true;
        }

        let pending_brush_imports = self.take_pending_brush_imports();
        let pending_palette_imports = self.take_pending_palette_imports();
        if !pending_brush_imports.is_empty() || !pending_palette_imports.is_empty() {
            state_changed = true;
        }

        PluginPollResult {
            state_changed,
            installed_plugins_changed,
            pending_brush_imports,
            pending_palette_imports,
        }
    }

    /// Drain completed background plugin JS hook evaluations (called from `MisaRinEngine::wake()`).
    pub fn poll_pending_evals(&mut self) -> bool {
        if self.pending_evals.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut remaining = Vec::with_capacity(self.pending_evals.len());
        let waker = make_plugin_std_waker();
        let mut cx = TaskContext::from_waker(&waker);

        for mut item in self.pending_evals.drain(..) {
            match Pin::new(&mut item.eval).poll(&mut cx) {
                Poll::Pending => remaining.push(item),
                Poll::Ready(Ok(_)) => {
                    if let Some(p) = self
                        .plugins
                        .iter_mut()
                        .find(|p| p.manifest.id == item.plugin_id)
                    {
                        if p.has_error {
                            p.has_error = false;
                            p.error_message.clear();
                            changed = true;
                        }
                    }
                }
                Poll::Ready(Err(err)) => {
                    let msg = format!(
                        "插件 {} 执行 {} 失败: {err}",
                        item.plugin_id, item.hook_name
                    );
                    if let Some(p) = self
                        .plugins
                        .iter_mut()
                        .find(|p| p.manifest.id == item.plugin_id)
                    {
                        p.has_error = true;
                        p.error_message = msg.clone();
                    }
                    self.last_notice = msg;
                    changed = true;
                }
            }
        }
        self.pending_evals = remaining;
        changed
    }

    pub fn has_pending_evals(&self) -> bool {
        !self.pending_evals.is_empty()
            || self.store.has_active_jobs()
            || self.detail.has_active_jobs()
    }

    /// Build the protocol `PluginsState` snapshot for UI consumption.
    pub fn build_protocol_state(
        &self,
        floating_cards: &[FloatingCardState],
        active_modal: &PluginModalState,
    ) -> PluginsState {
        let mut items = Vec::with_capacity(self.plugins.len());
        let mut enabled_menus = Vec::new();
        let locale = self.locale.as_str();

        for p in &self.plugins {
            let store_match = self.store.listings.iter().find(|l| l.id == p.manifest.id);

            let menus: Vec<PluginMenuEntryState> = p
                .manifest
                .menus
                .iter()
                .map(|m| {
                    let label = p
                        .manifest
                        .localized_i18n_menu_label(&m.id, locale)
                        .or_else(|| {
                            store_match.and_then(|l| l.localized_i18n_menu_label(&m.id, locale))
                        })
                        .unwrap_or(m.label.as_str())
                        .to_string();
                    PluginMenuEntryState {
                        id: format!("{}:{}", p.manifest.id, m.id),
                        plugin_id: p.manifest.id.clone(),
                        action_id: m.id.clone(),
                        label,
                        submenu: m.submenu.clone().unwrap_or_default(),
                        target_menu: normalize_target_menu(m.menu.as_deref()).to_string(),
                    }
                })
                .collect();
            if p.enabled {
                enabled_menus.extend(menus.iter().cloned());
            }
            let title = p
                .manifest
                .localized_i18n_title(locale)
                .or_else(|| store_match.and_then(|l| l.localized_i18n_title(locale)))
                .unwrap_or_else(|| p.manifest.display_title())
                .to_string();
            let description = p
                .manifest
                .localized_i18n_description(locale)
                .or_else(|| store_match.and_then(|l| l.localized_i18n_description(locale)))
                .unwrap_or(p.manifest.description.as_str())
                .to_string();
            items.push(PluginInfoState {
                id: p.manifest.id.clone(),
                title,
                description,
                version: p.manifest.version.clone(),
                author: p.manifest.author.clone(),
                icon_url: p.icon_url.clone(),
                enabled: p.enabled,
                source: p.source.clone(),
                permissions: p.manifest.permissions.clone(),
                menus,
                has_error: p.has_error,
                error_message: p.error_message.clone(),
                kind: p.manifest.resolved_kind().to_string(),
                brush_format: p.manifest.brush_format.clone(),
                brush_count: p.manifest.brush_count as i64,
                palette_format: p.manifest.palette_format.clone(),
                color_count: p.manifest.color_count as i64,
                license: p.manifest.license.clone().unwrap_or_default(),
                min_host_version: p.manifest.min_host_version.clone().unwrap_or_default(),
                repository_url: resolve_repository_url(
                    p.manifest
                        .repository
                        .as_deref()
                        .or_else(|| store_match.and_then(|l| l.repository.as_deref())),
                    &self.store.base_url,
                    store_match.map(|l| l.path.as_str()).unwrap_or(""),
                ),
            });
        }

        let mut cards = floating_cards.to_vec();
        cards.sort_by_key(|c| c.z_order);

        let installed_versions: HashMap<&str, &str> = self
            .plugins
            .iter()
            .map(|p| (p.manifest.id.as_str(), p.manifest.version.as_str()))
            .collect();

        let store_items: Vec<PluginStoreItemState> = self
            .store
            .listings
            .iter()
            .map(|listing| {
                let installed_ver = installed_versions
                    .get(listing.id.as_str())
                    .copied()
                    .unwrap_or("");
                let installed = !installed_ver.is_empty();
                let update_available =
                    installed && is_newer_version(&listing.version, installed_ver);
                let installing = self.store.installing_id.as_deref() == Some(listing.id.as_str());
                let error_message = self
                    .store
                    .item_errors
                    .get(&listing.id)
                    .cloned()
                    .unwrap_or_default();
                let icon_url = self
                    .plugins
                    .iter()
                    .find(|p| p.manifest.id == listing.id)
                    .map(|p| p.icon_url.clone())
                    .unwrap_or_else(|| self.store.icon_url_for(&listing.id));

                PluginStoreItemState {
                    id: listing.id.clone(),
                    title: listing.localized_title(locale).to_string(),
                    description: listing.localized_description(locale).to_string(),
                    version: listing.version.clone(),
                    author: listing.author.clone(),
                    category: listing.category.clone(),
                    size_bytes: listing.size as i64,
                    size_label: format_size_label(listing.size),
                    icon_url,
                    installed,
                    installed_version: installed_ver.to_string(),
                    update_available,
                    installing,
                    error_message,
                    kind: listing.resolved_kind().to_string(),
                    brush_format: listing.brush_format.clone(),
                    brush_count: listing.brush_count as i64,
                    palette_format: listing.palette_format.clone(),
                    color_count: listing.color_count as i64,
                    license: listing.license.clone().unwrap_or_default(),
                    min_host_version: listing.min_host_version.clone().unwrap_or_default(),
                    repository_url: resolve_repository_url(
                        listing.repository.as_deref(),
                        &self.store.base_url,
                        &listing.path,
                    ),
                    permissions: listing.permissions.clone(),
                }
            })
            .collect();

        let detail = self.build_detail_protocol_state();
        let has_slot = |slot: &str| enabled_menus.iter().any(|m| m.target_menu == slot);
        let has_installed_plugins = !items.is_empty();
        let has_store_items = !store_items.is_empty();

        PluginsState {
            items,
            has_menu_file: has_slot("file"),
            has_menu_edit: has_slot("edit"),
            has_menu_image: has_slot("image"),
            has_menu_layer: has_slot("layer"),
            has_menu_select: has_slot("select"),
            has_menu_filter: has_slot("filter"),
            has_menu_tools: has_slot("tools"),
            has_menu_text: has_slot("text"),
            has_menu_palette: has_slot("palette"),
            has_menu_reference: has_slot("reference"),
            has_menu_view: has_slot("view"),
            has_menu_workspace: has_slot("workspace"),
            has_menu_window: has_slot("window"),
            enabled_menus,
            has_installed_plugins,
            has_store_items,
            floating_cards: cards,
            active_modal: active_modal.clone(),
            last_notice: self.last_notice.clone(),
            store_items,
            store_loading: self.store.loading,
            store_loaded: self.store.loaded,
            store_error: self.store.error.clone(),
            brush_upload_busy: self.brush_upload_busy,
            brush_upload_status: self.brush_upload_status.clone(),
            brush_upload_error: self.brush_upload_error.clone(),
            brush_upload_output_path: self.brush_upload_output_path.clone(),
            detail_open_revision: self.detail.open_revision,
            detail,
        }
    }

    fn build_detail_protocol_state(&self) -> misa_rin_protocol::misarin::PluginDetailState {
        let active_id = self.detail.active_plugin_id.as_str();
        let installed = self.plugins.iter().find(|p| p.manifest.id == active_id);
        let listing = self.store.listings.iter().find(|l| l.id == active_id);
        let locale = self.locale.as_str();

        let title = listing
            .and_then(|l| l.localized_i18n_title(locale))
            .or_else(|| installed.and_then(|p| p.manifest.localized_i18n_title(locale)))
            .or_else(|| listing.map(|l| l.display_title()))
            .or_else(|| installed.map(|p| p.manifest.display_title()))
            .unwrap_or_default()
            .to_string();
        let version = listing
            .map(|l| l.version.clone())
            .or_else(|| installed.map(|p| p.manifest.version.clone()))
            .unwrap_or_default();
        let installed_version = installed
            .map(|p| p.manifest.version.clone())
            .unwrap_or_default();
        let author = listing
            .map(|l| l.author.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| installed.map(|p| p.manifest.author.clone()))
            .unwrap_or_default();
        let description = listing
            .and_then(|l| l.localized_i18n_description(locale))
            .or_else(|| installed.and_then(|p| p.manifest.localized_i18n_description(locale)))
            .or_else(|| {
                listing
                    .map(|l| l.description.as_str())
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| installed.map(|p| p.manifest.description.as_str()))
            .unwrap_or_default()
            .to_string();
        let kind = listing
            .map(|l| l.resolved_kind().to_string())
            .or_else(|| installed.map(|p| p.manifest.resolved_kind().to_string()))
            .unwrap_or_default();
        let category = listing
            .map(|l| l.category.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| installed.map(|p| p.manifest.category.clone()))
            .unwrap_or_default();
        let brush_format = listing
            .map(|l| l.brush_format.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| installed.map(|p| p.manifest.brush_format.clone()))
            .unwrap_or_default();
        let brush_count = listing
            .map(|l| l.brush_count as i64)
            .filter(|&c| c > 0)
            .or_else(|| installed.map(|p| p.manifest.brush_count as i64))
            .unwrap_or(0);
        let palette_format = listing
            .map(|l| l.palette_format.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| installed.map(|p| p.manifest.palette_format.clone()))
            .unwrap_or_default();
        let color_count = listing
            .map(|l| l.color_count as i64)
            .filter(|&c| c > 0)
            .or_else(|| installed.map(|p| p.manifest.color_count as i64))
            .unwrap_or(0);
        let license = listing
            .and_then(|l| l.license.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| installed.and_then(|p| p.manifest.license.clone()))
            .unwrap_or_default();
        let min_host_version = listing
            .and_then(|l| l.min_host_version.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| installed.and_then(|p| p.manifest.min_host_version.clone()))
            .unwrap_or_default();
        let size_bytes = listing.map(|l| l.size as i64).unwrap_or(0);
        let sha256 = listing.map(|l| l.sha256.clone()).unwrap_or_default();
        let platforms = listing
            .map(|l| l.platforms.clone())
            .filter(|v| !v.is_empty())
            .or_else(|| installed.map(|p| p.manifest.platforms.clone()))
            .unwrap_or_default();
        let permissions = installed
            .map(|p| p.manifest.permissions.clone())
            .filter(|v| !v.is_empty())
            .or_else(|| listing.map(|l| l.permissions.clone()))
            .unwrap_or_default();
        let repository_url = resolve_repository_url(
            listing
                .and_then(|l| l.repository.as_deref())
                .or_else(|| installed.and_then(|p| p.manifest.repository.as_deref())),
            &self.store.base_url,
            listing.map(|l| l.path.as_str()).unwrap_or(""),
        );
        let homepage_url = listing
            .and_then(|l| l.homepage.clone())
            .or_else(|| installed.and_then(|p| p.manifest.homepage.clone()))
            .filter(|s| s.trim().starts_with("https://"))
            .unwrap_or_default();

        let is_installed = installed.is_some();
        let enabled = installed.is_some_and(|p| p.enabled);
        let installing = self.store.installing_id.as_deref() == Some(active_id);
        let update_available = is_installed
            && listing.is_some_and(|l| is_newer_version(&l.version, &installed_version));
        let source = installed
            .map(|p| p.source.clone())
            .unwrap_or(PluginSource::User);
        let error_message = installed
            .filter(|p| p.has_error)
            .map(|p| p.error_message.clone())
            .or_else(|| self.store.item_errors.get(active_id).cloned())
            .unwrap_or_default();

        let menus: Vec<PluginMenuEntryState> = if let Some(p) = installed {
            p.manifest
                .menus
                .iter()
                .map(|m| {
                    let label = p
                        .manifest
                        .localized_i18n_menu_label(&m.id, locale)
                        .or_else(|| {
                            listing.and_then(|l| l.localized_i18n_menu_label(&m.id, locale))
                        })
                        .unwrap_or(m.label.as_str())
                        .to_string();
                    PluginMenuEntryState {
                        id: format!("{}:{}", p.manifest.id, m.id),
                        plugin_id: p.manifest.id.clone(),
                        action_id: m.id.clone(),
                        label,
                        submenu: m.submenu.clone().unwrap_or_default(),
                        target_menu: normalize_target_menu(m.menu.as_deref()).to_string(),
                    }
                })
                .collect()
        } else if let Some(l) = listing {
            let legacy = l.menus.iter().any(|m| m.id == CLASSIC_HEAD_ACTION);
            l.menus
                .iter()
                .filter(|m| l.id != ANIME_HEAD_PLUGIN_ID || visible_head_menu(&m.id, legacy))
                .map(|m| PluginMenuEntryState {
                    id: format!("{}:{}", l.id, m.id),
                    plugin_id: l.id.clone(),
                    action_id: m.id.clone(),
                    label: l.localized_menu_label(&m.id, &m.label, locale).to_string(),
                    submenu: m.submenu.clone().unwrap_or_default(),
                    target_menu: normalize_target_menu(m.menu.as_deref()).to_string(),
                })
                .collect()
        } else {
            Vec::new()
        };

        let icon_url = installed
            .map(|p| p.icon_url.clone())
            .unwrap_or_else(|| self.store.icon_url_for(active_id));

        self.detail.build_state(
            title,
            version,
            installed_version,
            author,
            description,
            kind,
            category,
            brush_format,
            brush_count,
            palette_format,
            color_count,
            license,
            min_host_version,
            size_bytes,
            sha256,
            platforms,
            permissions,
            repository_url,
            homepage_url,
            is_installed,
            enabled,
            installing,
            update_available,
            source,
            listing.is_some(),
            error_message,
            menus,
            icon_url,
        )
    }
}

fn load_persisted_state(path: &Path) -> PersistedPluginsState {
    #[cfg(not(target_family = "wasm"))]
    {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|txt| serde_json::from_str(&txt).ok())
            .unwrap_or_default()
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = path;
        bern::storage::Store::host()
            .read(WASM_PLUGINS_STATE_KEY)
            .ok()
            .flatten()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

fn save_persisted_state(path: &Path, state: &PersistedPluginsState) {
    let Ok(bytes) = serde_json::to_vec_pretty(state) else {
        return;
    };
    #[cfg(not(target_family = "wasm"))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, bytes);
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = path;
        let _ = bern::storage::Store::host().write(WASM_PLUGINS_STATE_KEY, &bytes);
    }
}

fn load_icon_bytes_to_media_source(plugin_id: &str, rel_name: &str, bytes: &[u8]) -> MediaSource {
    load_icon_bytes_to_slot(&format!("plugin/icon/{plugin_id}"), rel_name, bytes)
}

fn load_icon_bytes_to_slot(slot: &str, rel_name: &str, bytes: &[u8]) -> MediaSource {
    let lower = rel_name.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        if let Ok(decoded) = rasterize_svg(bytes, Some(64)) {
            if let Ok(png) = encode_png_rgba(&decoded.rgba, decoded.width, decoded.height) {
                return mem_images::put_png(slot, png);
            }
        }
        return mem_images::blank_placeholder();
    }
    if lower.ends_with(".png") && bytes.starts_with(b"\x89PNG") {
        return mem_images::put_png(slot, bytes.to_vec());
    }
    if let Ok(decoded) = decode_bitmap_image(bytes) {
        if let Ok(png) = encode_png_rgba(&decoded.rgba, decoded.width, decoded.height) {
            return mem_images::put_png(slot, png);
        }
    }
    mem_images::blank_placeholder()
}

#[cfg(not(target_family = "wasm"))]
fn find_manifest_in_dir(dir: &Path) -> Option<PathBuf> {
    for name in ["pack.json", "plugin.json"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(not(target_family = "wasm"))]
fn scan_plugin_dir(
    root: &Path,
    source: PluginSource,
    persisted: &PersistedPluginsState,
) -> Vec<LoadedPlugin> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut out = Vec::new();
    for dir in dirs {
        let Some(manifest_path) = find_manifest_in_dir(&dir) else {
            continue;
        };
        let Ok(manifest_text) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(mut manifest) = serde_json::from_str::<PluginManifest>(&manifest_text) else {
            continue;
        };
        manifest.normalize();
        if !is_valid_plugin_id(&manifest.id) {
            continue;
        }

        let enabled = persisted
            .enabled
            .get(&manifest.id)
            .copied()
            .unwrap_or(manifest.default_enabled);

        let icon_url = manifest
            .icon
            .as_deref()
            .and_then(|rel| safe_join(&dir, rel))
            .and_then(|p| {
                let bytes = std::fs::read(&p).ok()?;
                Some(load_icon_bytes_to_media_source(
                    &manifest.id,
                    manifest.icon.as_deref().unwrap_or(""),
                    &bytes,
                ))
            })
            .unwrap_or_else(mem_images::blank_placeholder);

        let (entry_source, has_error, error_message) =
            if manifest.is_asset_only_package() && manifest.entry.trim().is_empty() {
                (String::new(), false, String::new())
            } else {
                match safe_join(&dir, &manifest.entry) {
                    Some(entry_path) if entry_path.is_file() => {
                        match std::fs::read_to_string(&entry_path) {
                            Ok(src) => (src, false, String::new()),
                            Err(e) => (String::new(), true, format!("读取插件脚本失败: {e}")),
                        }
                    }
                    _ => (
                        String::new(),
                        true,
                        format!("插件入口文件不存在: {}", manifest.entry),
                    ),
                }
            };

        let brush_lang_json = manifest
            .brush_i18n
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|rel| safe_join(&dir, rel))
            .filter(|p| p.is_file())
            .or_else(|| {
                let default_path = dir.join("brush_lang.json");
                default_path.is_file().then_some(default_path)
            })
            .and_then(|p| std::fs::read(&p).ok());

        let palette_lang_table = manifest
            .palette_i18n
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|rel| safe_join(&dir, rel))
            .filter(|p| p.is_file())
            .or_else(|| {
                let default_path = dir.join("palette_lang.json");
                default_path.is_file().then_some(default_path)
            })
            .and_then(|p| std::fs::read(&p).ok())
            .and_then(|raw| {
                misa_rin_formats::palette::PackPaletteLocalizationTable::from_json_bytes(&raw).ok()
            })
            .filter(|t| !t.is_empty());

        let scene3d_models = discover_plugin_scene3d_models(&manifest, Some(&dir), None);

        out.push(LoadedPlugin {
            manifest,
            source: source.clone(),
            root_dir: Some(dir),
            assets_vfs: None,
            scene3d_models,
            brush_lang_json,
            palette_lang_table,
            entry_source,
            icon_url,
            enabled,
            has_error,
            error_message,
            runtime: Mutex::new(None),
        });
    }
    out
}

#[cfg(not(target_family = "wasm"))]
fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let clean = sanitize_archive_rel_path(rel).ok()?;
    if clean.as_os_str().is_empty() {
        return None;
    }
    Some(root.join(clean))
}

fn validate_plugin_manifest(
    manifest: &PluginManifest,
    expected_store: Option<&StoreListing>,
) -> Result<(), String> {
    if !is_valid_plugin_id(&manifest.id) {
        return Err(format!("插件 id 非法: {}", manifest.id));
    }
    if let Some(ref min_ver) = manifest.min_host_version {
        if !host_meets_min_version(env!("CARGO_PKG_VERSION"), min_ver) {
            return Err(format!(
                "插件 {} 需要 MisaRin2 v{} 及以上版本",
                manifest.title, min_ver
            ));
        }
    }
    if let Some(expected) = expected_store {
        if manifest.id != expected.id {
            return Err(format!(
                "插件包 id ({}) 与商店索引 ({}) 不一致",
                manifest.id, expected.id
            ));
        }
        if manifest.version != expected.version {
            return Err(format!(
                "插件包版本 ({}) 与商店索引 ({}) 不一致",
                manifest.version, expected.version
            ));
        }
        let expected_perms: BTreeSet<&str> =
            expected.permissions.iter().map(String::as_str).collect();
        let actual_perms: BTreeSet<&str> =
            manifest.permissions.iter().map(String::as_str).collect();
        if expected_perms != actual_perms {
            return Err("插件包权限声明与商店索引不一致，已中止安装".to_string());
        }
    }
    Ok(())
}

#[cfg(any(target_family = "wasm", test))]
fn load_plugin_from_zip_bytes(
    bytes: &[u8],
    expected_store: Option<&StoreListing>,
    persisted: &PersistedPluginsState,
) -> Result<LoadedPlugin, String> {
    load_plugin_and_files_from_zip_bytes(bytes, expected_store, persisted).map(|(p, _)| p)
}

#[cfg(any(target_family = "wasm", test))]
fn load_plugin_and_files_from_zip_bytes(
    bytes: &[u8],
    expected_store: Option<&StoreListing>,
    persisted: &PersistedPluginsState,
) -> Result<(LoadedPlugin, Vec<(String, Vec<u8>)>), String> {
    use std::io::{Cursor, Read};

    const MAX_FILES: usize = 2048;
    const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| format!("不是有效的 .msr / .zip / .mrplugin 插件包: {e}"))?;
    if archive.len() > MAX_FILES {
        return Err(format!("插件压缩包文件数过多（超过 {MAX_FILES}）"));
    }

    let mut entry_paths: Vec<(usize, PathBuf, bool)> = Vec::with_capacity(archive.len());
    let mut manifest_idx_and_prefix: Option<(usize, Option<PathBuf>, bool)> = None;
    let mut total_uncompressed: u64 = 0;

    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|e| format!("读取压缩包条目失败: {e}"))?;
        let rel = sanitize_archive_rel_path(file.name())?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        if !file.is_dir() {
            total_uncompressed = total_uncompressed.saturating_add(file.size());
            if total_uncompressed > MAX_TOTAL_BYTES {
                return Err("插件压缩包解压体积超过 64MB 上限".to_string());
            }
            let fname = rel.file_name().and_then(|s| s.to_str());
            let is_pack_json = fname == Some("pack.json");
            let is_plugin_json = fname == Some("plugin.json");
            if is_pack_json || is_plugin_json {
                let comps: Vec<_> = rel.components().collect();
                let candidate = if comps.len() == 1 {
                    Some((i, None, is_pack_json))
                } else if comps.len() == 2 {
                    let prefix = PathBuf::from(comps[0].as_os_str());
                    Some((i, Some(prefix), is_pack_json))
                } else {
                    None
                };
                if let Some(cand) = candidate {
                    let replace = match &manifest_idx_and_prefix {
                        None => true,
                        Some((_, _, existing_is_pack)) => !existing_is_pack && cand.2,
                    };
                    if replace {
                        manifest_idx_and_prefix = Some(cand);
                    }
                }
            }
        }
        entry_paths.push((i, rel, file.is_dir()));
    }

    let Some((manifest_idx, strip_prefix, _)) = manifest_idx_and_prefix else {
        return Err("插件压缩包内未找到 pack.json 或 plugin.json".to_string());
    };

    let mut manifest: PluginManifest = {
        let mut mf = archive
            .by_index(manifest_idx)
            .map_err(|e| format!("读取压缩包内插件清单失败: {e}"))?;
        let mut txt = String::new();
        mf.read_to_string(&mut txt)
            .map_err(|e| format!("解码插件清单 UTF-8 失败: {e}"))?;
        serde_json::from_str(&txt).map_err(|e| format!("解析插件清单失败: {e}"))?
    };
    manifest.normalize();
    validate_plugin_manifest(&manifest, expected_store)?;

    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for (i, rel, is_dir) in entry_paths {
        if is_dir {
            continue;
        }
        let stripped = if let Some(ref prefix) = strip_prefix {
            match rel.strip_prefix(prefix) {
                Ok(p) => p.to_path_buf(),
                Err(_) => continue,
            }
        } else {
            rel
        };
        let key = stripped
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("./")
            .to_string();
        if key.is_empty() {
            continue;
        }
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("解压插件文件失败: {e}"))?;
        let mut buf = Vec::with_capacity(entry.size().min(1024 * 1024) as usize);
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取插件文件失败: {e}"))?;
        files.insert(key, buf);
    }

    let enabled = persisted
        .enabled
        .get(&manifest.id)
        .copied()
        .unwrap_or(manifest.default_enabled);

    let icon_url = manifest
        .icon
        .as_deref()
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = files.get(&norm)?;
            Some(load_icon_bytes_to_media_source(&manifest.id, rel, bytes))
        })
        .unwrap_or_else(mem_images::blank_placeholder);

    let (entry_source, has_error, error_message) =
        if manifest.is_asset_only_package() && manifest.entry.trim().is_empty() {
            (String::new(), false, String::new())
        } else {
            let entry_key = sanitize_archive_rel_path(&manifest.entry)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"));
            match entry_key.as_deref().and_then(|k| files.get(k)) {
                Some(raw) => match String::from_utf8(raw.clone()) {
                    Ok(src) => (src, false, String::new()),
                    Err(e) => (String::new(), true, format!("解码插件脚本 UTF-8 失败: {e}")),
                },
                None => (
                    String::new(),
                    true,
                    format!("插件入口文件不存在: {}", manifest.entry),
                ),
            }
        };

    let brush_lang_json = manifest
        .brush_i18n
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            files.get(&norm).cloned()
        })
        .or_else(|| files.get("brush_lang.json").cloned());

    let palette_lang_table = manifest
        .palette_i18n
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            files.get(&norm).cloned()
        })
        .or_else(|| files.get("palette_lang.json").cloned())
        .and_then(|raw| {
            misa_rin_formats::palette::PackPaletteLocalizationTable::from_json_bytes(&raw).ok()
        })
        .filter(|t| !t.is_empty());

    let extracted_files: Vec<(String, Vec<u8>)> =
        files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

    let mut assets_map: HashMap<String, Vec<u8>> = HashMap::new();
    for (k, v) in files {
        if let Some(rest) = k.strip_prefix("assets/") {
            if !rest.is_empty() {
                assets_map.insert(rest.to_string(), v);
            }
        }
    }
    let assets_vfs = if assets_map.is_empty() {
        None
    } else {
        Some(Arc::new(assets_map))
    };

    let scene3d_models = discover_plugin_scene3d_models(&manifest, None, assets_vfs.as_deref());

    Ok((
        LoadedPlugin {
            manifest,
            source: PluginSource::User,
            root_dir: None,
            assets_vfs,
            scene3d_models,
            brush_lang_json,
            palette_lang_table,
            entry_source,
            icon_url,
            enabled,
            has_error,
            error_message,
            runtime: Mutex::new(None),
        },
        extracted_files,
    ))
}

fn read_meta_display_name(bytes: &[u8]) -> Option<String> {
    let val: Value = serde_json::from_slice(bytes).ok()?;
    val.get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg(not(target_family = "wasm"))]
fn collect_glb_rel_paths_in_dir(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_glb_rel_paths_in_dir(base, &path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
        {
            if let Ok(rel) = path.strip_prefix(base) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if !rel_str.is_empty() {
                    out.push(rel_str);
                }
            }
        }
    }
}

fn discover_plugin_scene3d_models(
    manifest: &PluginManifest,
    root_dir: Option<&Path>,
    assets_vfs: Option<&HashMap<String, Vec<u8>>>,
) -> Vec<PluginModelManifest> {
    let has_asset = |rel: &str| -> bool {
        let trimmed = normalize_plugin_asset_rel(rel);
        if trimmed.is_empty()
            || trimmed
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return false;
        }
        if let Some(vfs) = assets_vfs {
            if vfs.contains_key(&trimmed) || vfs.contains_key(&format!("assets/{trimmed}")) {
                return true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(dir) = root_dir {
            if dir.join("assets").join(&trimmed).is_file() {
                return true;
            }
        }
        false
    };

    let read_small_asset = |rel: &str| -> Option<Vec<u8>> {
        let trimmed = normalize_plugin_asset_rel(rel);
        if trimmed.is_empty()
            || trimmed
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return None;
        }
        if let Some(vfs) = assets_vfs {
            if let Some(b) = vfs
                .get(&trimmed)
                .or_else(|| vfs.get(&format!("assets/{trimmed}")))
            {
                return Some(b.clone());
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(dir) = root_dir {
            let candidate = dir.join("assets").join(&trimmed);
            if candidate.is_file() {
                return std::fs::read(candidate).ok();
            }
        }
        None
    };

    // 1. Prefer explicit `models` declared in `pack.json`.
    if !manifest.models.is_empty() {
        let mut out = Vec::new();
        for m in &manifest.models {
            if !supports_scene3d_model(&manifest.id, &m.asset_rel_path)
                || !has_asset(&m.asset_rel_path)
            {
                continue;
            }
            let asset_norm = normalize_plugin_asset_rel(&m.asset_rel_path);
            let meta_rel = if !m.meta_rel_path.trim().is_empty() {
                let norm = normalize_plugin_asset_rel(&m.meta_rel_path);
                if has_asset(&norm) {
                    format!("assets/{norm}")
                } else {
                    String::new()
                }
            } else {
                let stem = asset_norm.strip_suffix(".glb").unwrap_or(&asset_norm);
                let guess = format!("{stem}_meta.json");
                if has_asset(&guess) {
                    format!("assets/{guess}")
                } else {
                    String::new()
                }
            };
            let id = if !m.id.trim().is_empty() {
                m.id.trim().to_string()
            } else {
                Path::new(&asset_norm)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("model")
                    .to_string()
            };
            let label = if !m.label.trim().is_empty() {
                m.label.trim().to_string()
            } else if !meta_rel.is_empty() {
                read_small_asset(&meta_rel)
                    .as_deref()
                    .and_then(read_meta_display_name)
                    .unwrap_or_else(|| id.clone())
            } else {
                id.clone()
            };
            out.push(PluginModelManifest {
                id,
                label,
                asset_rel_path: format!("assets/{asset_norm}"),
                meta_rel_path: meta_rel,
                default: m.default,
            });
        }
        if !out.is_empty() {
            return out;
        }
    }

    // 2. Fallback: auto-discover `.glb` files in `assets/` (works for existing v2.0.0 packs too).
    let mut glbs = Vec::new();
    if let Some(vfs) = assets_vfs {
        for key in vfs.keys() {
            let norm = normalize_plugin_asset_rel(key);
            if norm.to_ascii_lowercase().ends_with(".glb") && !glbs.contains(&norm) {
                glbs.push(norm);
            }
        }
    }
    #[cfg(not(target_family = "wasm"))]
    if let Some(dir) = root_dir {
        let assets_dir = dir.join("assets");
        if assets_dir.is_dir() {
            let mut disk_glbs = Vec::new();
            collect_glb_rel_paths_in_dir(&assets_dir, &assets_dir, &mut disk_glbs);
            for rel in disk_glbs {
                if !glbs.contains(&rel) {
                    glbs.push(rel);
                }
            }
        }
    }

    glbs.retain(|path| supports_scene3d_model(&manifest.id, path));
    // Put classic anime head first when present so default ordering stays intuitive.
    glbs.sort_by(|a, b| {
        let a_pri = if a.to_ascii_lowercase().contains("anime_female_head") {
            0u8
        } else {
            1u8
        };
        let b_pri = if b.to_ascii_lowercase().contains("anime_female_head") {
            0u8
        } else {
            1u8
        };
        a_pri.cmp(&b_pri).then_with(|| a.cmp(b))
    });

    glbs.into_iter()
        .enumerate()
        .map(|(idx, rel)| {
            let stem = rel.strip_suffix(".glb").unwrap_or(&rel);
            let id = Path::new(&rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("model")
                .to_string();
            let guess_meta = format!("{stem}_meta.json");
            let meta_rel = if has_asset(&guess_meta) {
                format!("assets/{guess_meta}")
            } else {
                String::new()
            };
            let label = if !meta_rel.is_empty() {
                read_small_asset(&meta_rel)
                    .as_deref()
                    .and_then(read_meta_display_name)
                    .unwrap_or_else(|| id.clone())
            } else {
                id.clone()
            };
            PluginModelManifest {
                id,
                label,
                asset_rel_path: format!("assets/{rel}"),
                meta_rel_path: meta_rel,
                default: idx == 0,
            }
        })
        .collect()
}

pub fn sanitize_brush_pack_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_sep = false;
        } else if (lower == '-' || lower == '_') && !prev_sep && !out.is_empty() {
            out.push(lower);
            prev_sep = true;
        } else if (lower.is_whitespace() || lower == '.') && !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '_' || c == '-').to_string();
    if trimmed.is_empty() {
        "brush_pack".to_string()
    } else if trimmed.len() > 64 {
        trimmed[..64]
            .trim_matches(|c| c == '_' || c == '-')
            .to_string()
    } else {
        trimmed
    }
}

pub fn count_brushes_in_bundle_zip(bytes: &[u8]) -> u32 {
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return 0;
    };
    let mut count = 0u32;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let lower = entry.name().replace('\\', "/").to_ascii_lowercase();
            if lower.ends_with(".kpp") || lower.ends_with(".myb") {
                count = count.saturating_add(1);
            }
        }
    }
    count
}

pub fn extract_first_kpp_from_bundle_zip(bytes: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut kpp_names: Vec<(String, usize)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if !entry.is_dir() {
                let name = entry.name().replace('\\', "/");
                if name.to_ascii_lowercase().ends_with(".kpp") {
                    kpp_names.push((name, i));
                }
            }
        }
    }
    kpp_names.sort_by(|a, b| a.0.cmp(&b.0));
    let idx = kpp_names.first()?.1;
    let mut entry = archive.by_index(idx).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    buf.starts_with(b"\x89PNG").then_some(buf)
}

fn zip_has_plugin_manifest(bytes: &[u8]) -> bool {
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return false;
    };
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if entry.is_dir() {
                continue;
            }
            let Ok(rel) = sanitize_archive_rel_path(entry.name()) else {
                continue;
            };
            let comps: Vec<_> = rel.components().collect();
            if comps.len() <= 2 {
                let fname = rel.file_name().and_then(|s| s.to_str());
                if fname == Some("pack.json") || fname == Some("plugin.json") {
                    return true;
                }
            }
        }
    }
    false
}

fn detect_single_brush_payload(
    bytes: &[u8],
    source_file_name: Option<&str>,
    expected_store: Option<&StoreListing>,
) -> Option<&'static str> {
    if bytes.is_empty() {
        return None;
    }
    let ext_hint = source_file_name
        .and_then(|s| s.rsplit('.').next())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let kind_hint = expected_store
        .map(|s| s.kind.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let trimmed_bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    if trimmed_bom.starts_with(b"MRB-TEXT") {
        return Some("mrb");
    }
    if bytes.len() >= 8 && &bytes[..4] == b"\x89PNG" {
        if ext_hint == "kpp"
            || kind_hint == "brush_kpp"
            || expected_store.is_some_and(StoreListing::is_brush_package)
        {
            return Some("kpp");
        }
        return Some("kpp");
    }
    if bytes.len() >= 4 && &bytes[..2] == b"PK" {
        if zip_has_plugin_manifest(bytes) {
            return None;
        }
        if ext_hint == "bundle"
            || kind_hint == "brush_bundle"
            || count_brushes_in_bundle_zip(bytes) > 0
        {
            return Some("bundle");
        }
        if ext_hint == "mrb" || kind_hint == "brush_mrb" {
            return Some("mrb");
        }
        if misa_rin_formats::brush_library::BrushPackageCodec::decode(bytes).is_ok() {
            return Some("mrb");
        }
        return None;
    }
    let first_non_ws = trimmed_bom
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace());
    if first_non_ws == Some(b'{') && (ext_hint == "myb" || kind_hint == "brush_myb") {
        return Some("myb");
    }
    None
}

fn detect_single_palette_payload(
    bytes: &[u8],
    source_file_name: Option<&str>,
    expected_store: Option<&StoreListing>,
) -> Option<&'static str> {
    if bytes.is_empty() {
        return None;
    }
    let ext_hint = source_file_name
        .and_then(|s| s.rsplit('.').next())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let kind_hint = expected_store
        .map(|s| s.kind.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let trimmed_bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    // Never hijack ZIP archives here; `.msr` / `.zip` archives go through standard manifest extraction.
    if bytes.len() >= 4 && &bytes[..2] == b"PK" {
        return None;
    }

    let head = String::from_utf8_lossy(&trimmed_bom[..trimmed_bom.len().min(64)]);
    if ext_hint == "gpl"
        || kind_hint == "palette_gpl"
        || head
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("gimp palette")
    {
        if misa_rin_formats::palette::import_palette(bytes, "gpl", None).is_ok() {
            return Some("gpl");
        }
    }

    if ext_hint == "ase"
        || ext_hint == "aseprite"
        || kind_hint == "palette_ase"
        || (bytes.len() >= 128 && u16::from_le_bytes([bytes[4], bytes[5]]) == 0xA5E0)
    {
        if misa_rin_formats::palette::import_palette(bytes, "ase", None).is_ok() {
            return Some("ase");
        }
    }

    let first_non_ws = trimmed_bom
        .iter()
        .copied()
        .find(|b| !b.is_ascii_whitespace());
    if first_non_ws == Some(b'{')
        && (ext_hint == "json"
            || kind_hint == "palette_json"
            || expected_store.is_some_and(StoreListing::is_palette_package))
        && misa_rin_formats::palette::import_palette(bytes, "json", None).is_ok()
    {
        return Some("json");
    }

    None
}

pub(crate) fn is_reserved_non_palette_json_name(lower_path: &str) -> bool {
    let fname = lower_path.rsplit(['/', '\\']).next().unwrap_or(lower_path);
    matches!(
        fname,
        "pack.json"
            | "plugin.json"
            | "plugins.json"
            | "plugins_entry.json"
            | "brush_lang.json"
            | "palette_lang.json"
    ) || fname.ends_with("_meta.json")
        || fname.ends_with("_lang.json")
}

pub(crate) fn extract_palette_import_from_files(
    plugin_id: &str,
    title: &str,
    files: &[(String, Vec<u8>)],
) -> (PendingPalettePackageImport, String, u32) {
    let mut palette_files = Vec::new();
    let mut has_json = false;
    let mut has_gpl = false;
    let mut has_ase = false;
    let mut total_colors = 0u32;

    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, data) in sorted {
        let norm = path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if lower.starts_with("media/") || lower.starts_with("screenshots/") {
            continue;
        }
        if lower.ends_with(".gpl") {
            if let Ok(pal) = misa_rin_formats::palette::import_palette(data, "gpl", None) {
                has_gpl = true;
                total_colors = total_colors.saturating_add(pal.colors.len() as u32);
                palette_files.push((norm, data.clone()));
            }
        } else if lower.ends_with(".ase") || lower.ends_with(".aseprite") {
            if let Ok(pal) = misa_rin_formats::palette::import_palette(data, "ase", None) {
                has_ase = true;
                total_colors = total_colors.saturating_add(pal.colors.len() as u32);
                palette_files.push((norm, data.clone()));
            }
        } else if lower.ends_with(".json") && !is_reserved_non_palette_json_name(&lower) {
            if let Ok(pal) = misa_rin_formats::palette::import_palette(data, "json", None) {
                has_json = true;
                total_colors = total_colors.saturating_add(pal.colors.len() as u32);
                palette_files.push((norm, data.clone()));
            }
        }
    }

    let kind_cnt = (has_json as u8) + (has_gpl as u8) + (has_ase as u8);
    let palette_format = if kind_cnt > 1 {
        "mixed"
    } else if has_gpl {
        "gpl"
    } else if has_ase {
        "ase"
    } else {
        "json"
    }
    .to_string();

    (
        PendingPalettePackageImport {
            plugin_id: plugin_id.to_string(),
            title: title.to_string(),
            palette_files,
        },
        palette_format,
        total_colors,
    )
}

/// Render an anti-aliased `width × height` RGBA8888 procedural bento/grid swatch icon for a palette.
pub fn render_procedural_palette_icon_rgba(
    colors: &[misa_rin_formats::palette::PaletteColor],
    width: u32,
    height: u32,
) -> Vec<u8> {
    let w = width.max(32) as usize;
    let h = height.max(32) as usize;
    let mut out = vec![0u8; w * h * 4];

    let fallback = [
        misa_rin_formats::palette::PaletteColor::from_rgb(0x5E, 0x57, 0x58),
        misa_rin_formats::palette::PaletteColor::from_rgb(0xFD, 0xF2, 0xEB),
        misa_rin_formats::palette::PaletteColor::from_rgb(0xF7, 0xB2, 0xB0),
        misa_rin_formats::palette::PaletteColor::from_rgb(0xC7, 0xE4, 0xFA),
    ];
    let list: &[misa_rin_formats::palette::PaletteColor] =
        if colors.is_empty() { &fallback } else { colors };

    let sdf_round_rect = |px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| -> f32 {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = ((x1 - x0) * 0.5 - r).max(0.0);
        let hy = ((y1 - y0) * 0.5 - r).max(0.0);
        let dx = (px - cx).abs() - hx;
        let dy = (py - cy).abs() - hy;
        let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
        let inside = dx.max(dy).min(0.0);
        outside + inside - r
    };

    let blend_over = |dst: &mut [u8], sr: u8, sg: u8, sb: u8, sa_f: f32| {
        let sa = sa_f.clamp(0.0, 1.0);
        if sa <= 0.001 {
            return;
        }
        let da = dst[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.001 {
            return;
        }
        let sr_f = sr as f32 / 255.0;
        let sg_f = sg as f32 / 255.0;
        let sb_f = sb as f32 / 255.0;
        let dr_f = dst[0] as f32 / 255.0;
        let dg_f = dst[1] as f32 / 255.0;
        let db_f = dst[2] as f32 / 255.0;
        let r = (sr_f * sa + dr_f * da * (1.0 - sa)) / out_a;
        let g = (sg_f * sa + dg_f * da * (1.0 - sa)) / out_a;
        let b = (sb_f * sa + db_f * da * (1.0 - sa)) / out_a;
        dst[0] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
        dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    };

    let wf = w as f32;
    let hf = h as f32;
    let pad_outer = wf * 0.045;
    let card_r = wf * 0.19;

    // Outer dark studio container with soft radial glow + crisp hairline border.
    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let d = sdf_round_rect(
                px,
                py,
                pad_outer,
                pad_outer,
                wf - pad_outer,
                hf - pad_outer,
                card_r,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let u = px / wf;
                let v = py / hf;
                let glow =
                    (1.0 - ((u - 0.28).powi(2) + (v - 0.22).powi(2)).sqrt() * 1.15).clamp(0.0, 1.0);
                let bg_r = (26.0 + glow * 14.0).round() as u8;
                let bg_g = (28.0 + glow * 15.0).round() as u8;
                let bg_b = (35.0 + glow * 18.0).round() as u8;
                let idx = (y * w + x) * 4;
                blend_over(&mut out[idx..idx + 4], bg_r, bg_g, bg_b, cov);

                let border_cov = (1.1 - (d + 0.8).abs()).clamp(0.0, 1.0) * cov;
                if border_cov > 0.0 {
                    blend_over(&mut out[idx..idx + 4], 96, 104, 124, border_cov * 0.45);
                }
            }
        }
    }

    // Determine clean grid dimensions for up to 25 swatches inside the studio container.
    let shown = list.len().min(25);
    let cols = (shown as f32).sqrt().ceil().max(2.0) as usize;
    let rows = shown.div_ceil(cols).max(1);
    let inner_pad = wf * 0.145;
    let avail_w = wf - inner_pad * 2.0;
    let avail_h = hf - inner_pad * 2.0;
    let gap = (wf * 0.028).max(2.0);
    let cell_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(4.0);
    let cell_h = ((avail_h - gap * (rows.saturating_sub(1) as f32)) / rows as f32).max(4.0);
    let tile_r = (cell_w.min(cell_h) * 0.26).clamp(2.0, wf * 0.06);

    for i in 0..shown {
        let r_idx = i / cols;
        let c_idx = i % cols;
        let row_items = if r_idx + 1 == rows {
            shown - r_idx * cols
        } else {
            cols
        };
        let row_total_w = row_items as f32 * cell_w + (row_items.saturating_sub(1) as f32) * gap;
        let row_x0 = inner_pad + (avail_w - row_total_w) * 0.5;
        let x0 = row_x0 + c_idx as f32 * (cell_w + gap);
        let y0 = inner_pad + r_idx as f32 * (cell_h + gap);
        let x1 = x0 + cell_w;
        let y1 = y0 + cell_h;
        let col = list[i];

        let min_x = (x0 - 3.0).floor().max(0.0) as usize;
        let max_x = (x1 + 3.0).ceil().min(wf) as usize;
        let min_y = (y0 - 3.0).floor().max(0.0) as usize;
        let max_y = (y1 + 5.0).ceil().min(hf) as usize;

        for y in min_y..max_y {
            let py = y as f32 + 0.5;
            for x in min_x..max_x {
                let px = x as f32 + 0.5;
                let idx = (y * w + x) * 4;
                // Subtle drop shadow
                let sd = sdf_round_rect(px, py - 1.5, x0, y0, x1, y1, tile_r);
                let scov = ((2.2 - sd) / 2.6).clamp(0.0, 1.0);
                if scov > 0.0 {
                    blend_over(&mut out[idx..idx + 4], 8, 9, 12, scov * 0.28);
                }
                // Swatch fill
                let td = sdf_round_rect(px, py, x0, y0, x1, y1, tile_r);
                let tcov = (0.5 - td).clamp(0.0, 1.0);
                if tcov > 0.0 {
                    let alpha = (col.a as f32 / 255.0) * tcov;
                    blend_over(&mut out[idx..idx + 4], col.r, col.g, col.b, alpha);
                    // Crisp inner highlight rim so very dark or very light tiles stay legible
                    let rim = (1.0 - (td + 0.55).abs()).clamp(0.0, 1.0) * tcov;
                    if rim > 0.0 {
                        blend_over(&mut out[idx..idx + 4], 255, 255, 255, rim * 0.16);
                    }
                }
            }
        }
    }

    out
}

fn extract_brush_import_from_files(
    plugin_id: &str,
    title: &str,
    files: &[(String, Vec<u8>)],
) -> (PendingBrushPackageImport, String, u32) {
    let mut brush_files = Vec::new();
    let mut external_brushes = Vec::new();
    let mut external_patterns = Vec::new();
    let mut has_mrb = false;
    let mut has_kpp = false;
    let mut brush_count = 0u32;

    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, data) in sorted {
        let norm = path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if lower.starts_with("brushes/") || lower.starts_with("tips/") {
            if lower.ends_with(".gbr")
                || lower.ends_with(".gih")
                || lower.ends_with(".png")
                || lower.ends_with(".svg")
            {
                external_brushes.push((norm, data.clone()));
                continue;
            }
        }
        if lower.starts_with("patterns/") {
            if lower.ends_with(".pat")
                || lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".bmp")
                || lower.ends_with(".webp")
            {
                external_patterns.push((norm, data.clone()));
                continue;
            }
        }
        if lower.ends_with(".mrb") {
            has_mrb = true;
            brush_count = brush_count.saturating_add(1);
            brush_files.push((norm, data.clone()));
        } else if lower.ends_with(".kpp") || lower.ends_with(".myb") {
            has_kpp = true;
            brush_count = brush_count.saturating_add(1);
            brush_files.push((norm, data.clone()));
        } else if lower.ends_with(".bundle") {
            has_kpp = true;
            brush_count = brush_count.saturating_add(count_brushes_in_bundle_zip(data).max(1));
            brush_files.push((norm, data.clone()));
        }
    }

    let brush_format = match (has_mrb, has_kpp) {
        (true, true) => "mixed",
        (false, true) => "kpp",
        _ => "mrb",
    }
    .to_string();

    (
        PendingBrushPackageImport {
            plugin_id: plugin_id.to_string(),
            title: title.to_string(),
            brush_files,
            external_brushes,
            external_patterns,
        },
        brush_format,
        brush_count,
    )
}

#[cfg(not(target_family = "wasm"))]
fn collect_dir_files_recursive(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_dir_files_recursive(root, &path, out);
        } else if path.is_file() {
            if let (Ok(rel), Ok(bytes)) = (path.strip_prefix(root), std::fs::read(&path)) {
                out.push((rel.to_string_lossy().replace('\\', "/"), bytes));
            }
        }
    }
}

fn sanitize_archive_rel_path(raw: &str) -> Result<PathBuf, String> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(format!("插件包包含非法绝对路径: {raw}"));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("插件包包含非法路径穿越: {raw}"));
            }
        }
    }
    Ok(out)
}

#[cfg(not(target_family = "wasm"))]
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("创建目标目录失败: {e}"))?;
    let entries = std::fs::read_dir(src).map_err(|e| format!("读取源目录失败: {e}"))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        let file_name = entry.file_name();
        let dst_path = dst.join(file_name);
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            std::fs::copy(&src_path, &dst_path).map_err(|e| format!("复制插件文件失败: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod vfs_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn in_memory_msr_zip_loads_manifest_icon_and_vfs_assets() {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("pack.json", opts).unwrap();
            zw.write_all(
                br#"{
                  "id": "demo-vfs-plugin",
                  "title": "Demo VFS",
                  "version": "1.0.0",
                  "entry": "main.js",
                  "icon": "icon.svg",
                  "permissions": ["host3d"],
                  "menus": [{"id": "open", "label": "Open", "menu": "reference"}]
                }"#,
            )
            .unwrap();
            zw.start_file("main.js", opts).unwrap();
            zw.write_all(b"globalThis.onMenuAction = async () => {};")
                .unwrap();
            zw.start_file("icon.svg", opts).unwrap();
            zw.write_all(b"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'></svg>")
                .unwrap();
            zw.start_file("assets/materials/index.json", opts).unwrap();
            zw.write_all(br#"["default"]"#).unwrap();
            zw.start_file("assets/font/Demo_Font.json", opts).unwrap();
            zw.write_all(br#"{"glyphs":{}}"#).unwrap();
            zw.finish().unwrap();
        }
        let zip_bytes = cursor.into_inner();
        let persisted = PersistedPluginsState::default();
        let loaded = load_plugin_from_zip_bytes(&zip_bytes, None, &persisted).unwrap();
        assert_eq!(loaded.manifest.id, "demo-vfs-plugin");
        assert!(!loaded.has_error);
        let vfs = loaded.assets_vfs.expect("assets_vfs populated");
        assert!(vfs.contains_key("materials/index.json"));
        assert!(vfs.contains_key("font/Demo_Font.json"));

        let cube_host = crate::cube3d_host::Cube3dHost::load_with_plugin_assets(
            Path::new("/nonexistent"),
            None,
            Some(vfs),
            false,
        );
        assert!(cube_host.available_fonts().iter().any(|f| f == "Demo_Font"));
    }

    #[test]
    fn plugin_manager_locale_switch_and_pack_brush_localization_collection() {
        let base = std::env::temp_dir().join(format!(
            "misarin_plugin_mgr_i18n_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let pack_dir = base.join("plugins/demo-brush-pack");
        std::fs::create_dir_all(&pack_dir).unwrap();
        std::fs::write(
            pack_dir.join("pack.json"),
            r#"{
              "schema_version": 1,
              "id": "demo-brush-pack",
              "title": "默认笔刷包",
              "description": "默认描述",
              "version": "1.0.0",
              "kind": "brush_pack",
              "category": "brush",
              "readme": "README.md",
              "brush_i18n": "brush_lang.json",
              "media": [{"src": "media/demo.png", "kind": "image", "caption": "默认图注"}],
              "menus": [{"id": "open", "label": "默认菜单", "menu": "tools"}],
              "i18n": {
                "zh-Hans": {
                  "title": "经典笔刷包",
                  "description": "简体描述",
                  "readme": "README.md",
                  "menus": {"open": "打开笔刷包"},
                  "media": {"media/demo.png": "简体预览"}
                },
                "en": {
                  "title": "Classic Brush Pack",
                  "description": "English description",
                  "readme": "README.en.md",
                  "menus": {"open": "Open Brush Pack"},
                  "media": {"media/demo.png": "English preview"}
                },
                "ja": {
                  "title": "クラシックブラシパック",
                  "readme": "README.ja.md"
                }
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            pack_dir.join("brush_lang.json"),
            r#"{
              "schema_version": 1,
              "brushes": {
                "a)_Eraser_Circle": {
                  "zh-Hans": "圆形橡皮擦",
                  "en": "Circle Eraser",
                  "ja": "円形消しゴム"
                }
              }
            }"#,
        )
        .unwrap();
        std::fs::write(pack_dir.join("README.md"), "# 简体说明").unwrap();
        std::fs::write(pack_dir.join("README.en.md"), "# English Readme").unwrap();

        let mut mgr = PluginManager::initialize(&base);

        // Verify brush_lang.json collection
        let tables = mgr.collect_pack_brush_localizations();
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].0, "demo-brush-pack");
        assert_eq!(
            tables[0].1.resolve("a__Eraser_Circle", "ja"),
            Some("円形消しゴム")
        );

        // Verify localized_pack_title
        assert_eq!(
            mgr.localized_pack_title("demo-brush-pack", "zh-Hans")
                .as_deref(),
            Some("经典笔刷包")
        );
        assert_eq!(
            mgr.localized_pack_title("demo-brush-pack", "en").as_deref(),
            Some("Classic Brush Pack")
        );
        assert_eq!(
            mgr.localized_pack_title("demo-brush-pack", "ja").as_deref(),
            Some("クラシックブラシパック")
        );

        // Open detail in zh-Hans, verify protocol state
        mgr.open_detail("demo-brush-pack").unwrap();
        let rev_after_open = mgr.detail.open_revision;
        let wait_readme = |m: &mut PluginManager| {
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(3) {
                m.poll_background_work();
                if !m.detail.has_active_jobs() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        };
        wait_readme(&mut mgr);

        let modal = default_plugin_modal_state();
        let state_zh = mgr.build_protocol_state(&[], &modal);
        let item_zh = state_zh
            .items
            .iter()
            .find(|i| i.id == "demo-brush-pack")
            .unwrap();
        assert_eq!(item_zh.title, "经典笔刷包");
        assert_eq!(item_zh.description, "简体描述");
        assert_eq!(item_zh.menus[0].label, "打开笔刷包");
        assert_eq!(state_zh.detail.title, "经典笔刷包");
        assert_eq!(state_zh.detail.selected_media_caption, "简体预览");
        assert_eq!(state_zh.detail.blocks[0].text, "简体说明");

        // Switch locale to English -> reloads README.en.md & media caption WITHOUT bumping open_revision
        mgr.set_locale("en-US");
        assert_eq!(mgr.detail.open_revision, rev_after_open);
        wait_readme(&mut mgr);
        let state_en = mgr.build_protocol_state(&[], &modal);
        let item_en = state_en
            .items
            .iter()
            .find(|i| i.id == "demo-brush-pack")
            .unwrap();
        assert_eq!(item_en.title, "Classic Brush Pack");
        assert_eq!(item_en.description, "English description");
        assert_eq!(item_en.menus[0].label, "Open Brush Pack");
        assert_eq!(state_en.detail.title, "Classic Brush Pack");
        assert_eq!(state_en.detail.selected_media_caption, "English preview");
        assert_eq!(state_en.detail.readme_path, "README.en.md");
        assert_eq!(state_en.detail.blocks[0].text, "English Readme");

        // Switch locale to Japanese (README.ja.md does NOT exist) -> falls back to README.md without error!
        mgr.set_locale("ja");
        wait_readme(&mut mgr);
        let state_ja = mgr.build_protocol_state(&[], &modal);
        assert_eq!(state_ja.detail.title, "クラシックブラシパック");
        assert_eq!(state_ja.detail.description, "English description");
        assert_eq!(state_ja.detail.readme_path, "README.md");
        assert!(state_ja.detail.readme_error.is_empty());
        assert_eq!(state_ja.detail.blocks[0].text, "简体说明");

        let _ = std::fs::remove_dir_all(&base);
    }
}
