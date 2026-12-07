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

use std::collections::{BTreeMap, HashMap};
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
    PluginsState,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{file_io, mem_images, native_bridge};

#[cfg(target_family = "wasm")]
const WASM_PLUGINS_STATE_KEY: &str = "plugins_state.json";

const EMBEDDED_BEDROCK_MANIFEST: &str =
    include_str!("../../../plugins/minecraft-bedrock-3d/plugin.json");
const EMBEDDED_BEDROCK_ICON_SVG: &[u8] =
    include_bytes!("../../../plugins/minecraft-bedrock-3d/icon.svg");
const EMBEDDED_BEDROCK_MAIN_JS: &str =
    include_str!("../../../plugins/minecraft-bedrock-3d/main.js");

const EMBEDDED_CUBE3D_MANIFEST: &str =
    include_str!("../../../plugins/cube-3d-text/plugin.json");
const EMBEDDED_CUBE3D_ICON_SVG: &[u8] =
    include_bytes!("../../../plugins/cube-3d-text/icon.svg");
const EMBEDDED_CUBE3D_MAIN_JS: &str =
    include_str!("../../../plugins/cube-3d-text/main.js");

#[derive(Clone, Debug, Deserialize)]
pub struct PluginMenuManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub submenu: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PluginManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub menus: Vec<PluginMenuManifest>,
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
            "canvas.read_texture" => {
                policy = policy.allow("misarin.host3d_bedrock_card_refresh_texture");
            }
            "canvas.insert_layer" => {
                policy = policy.allow_many([
                    "misarin.host3d_bedrock_bake_insert_to_canvas",
                    "misarin.cube3d_insert_to_canvas_layer",
                    "misarin.add_layer",
                    "misarin.import_clipboard_image",
                ]);
            }
            "file.pick" | "file.save" => {
                policy = policy.allow_many([
                    "misarin.import_bedrock_model_json",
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

pub struct PluginManager {
    bundled_dir: PathBuf,
    user_plugins_dir: PathBuf,
    state_file_path: PathBuf,
    persisted: PersistedPluginsState,
    plugins: Vec<LoadedPlugin>,
    pending_evals: Vec<PendingPluginEval>,
    pub last_notice: String,
}

impl PluginManager {
    pub fn initialize(user_data_dir: &Path) -> Self {
        let bundled_dir = discover_bundled_plugins_dir();
        let user_plugins_dir = user_data_dir.join("plugins");
        let state_file_path = user_data_dir.join("plugins_state.json");
        #[cfg(not(target_family = "wasm"))]
        let _ = std::fs::create_dir_all(&user_plugins_dir);

        let persisted = load_persisted_state(&state_file_path);
        let mut mgr = Self {
            bundled_dir,
            user_plugins_dir,
            state_file_path,
            persisted,
            plugins: Vec::new(),
            pending_evals: Vec::new(),
            last_notice: String::new(),
        };
        mgr.refresh();
        mgr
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

    pub fn is_enabled(&self, plugin_id: &str) -> bool {
        self.plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id)
            .is_some_and(|p| p.enabled)
    }

    pub fn has_plugin(&self, plugin_id: &str) -> bool {
        self.plugins.iter().any(|p| p.manifest.id == plugin_id)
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

        // 1. Scan bundled plugins directory (Native) or embedded fallbacks (WASM / headless).
        let mut found_bundled = 0usize;
        #[cfg(not(target_family = "wasm"))]
        {
            if self.bundled_dir.is_dir() {
                for plugin in scan_plugin_dir(&self.bundled_dir, PluginSource::Bundled, &self.persisted)
                {
                    found_bundled += 1;
                    discovered.insert(plugin.manifest.id.clone(), plugin);
                }
            }
        }
        if found_bundled == 0 {
            for plugin in load_embedded_bundled_plugins(&self.persisted) {
                discovered.insert(plugin.manifest.id.clone(), plugin);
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
        self.persisted.enabled.insert(plugin_id.to_string(), enabled);
        save_persisted_state(&self.state_file_path, &self.persisted);
        self.last_notice = if enabled {
            format!("已启用插件: {}", plugin.manifest.title)
        } else {
            format!("已禁用插件: {}", plugin.manifest.title)
        };
        Ok(was_enabled && !enabled)
    }

    /// Install an external plugin from a local directory (containing `plugin.json`) or `.zip`/`.mrplugin` archive.
    pub fn install_from_path(&mut self, raw_path: &str) -> Result<String, String> {
        #[cfg(target_family = "wasm")]
        {
            let _ = raw_path;
            return Err("Web 端暂不支持本地文件系统插件安装".to_string());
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
                let manifest_path = resolved.join("plugin.json");
                let manifest_text = std::fs::read_to_string(&manifest_path)
                    .map_err(|e| format!("读取 plugin.json 失败: {e}"))?;
                let manifest: PluginManifest = serde_json::from_str(&manifest_text)
                    .map_err(|e| format!("解析 plugin.json 失败: {e}"))?;
                if !is_valid_plugin_id(&manifest.id) {
                    return Err(format!("插件 id 非法: {}", manifest.id));
                }
                let dest_dir = self.user_plugins_dir.join(&manifest.id);
                if dest_dir.exists() {
                    std::fs::remove_dir_all(&dest_dir)
                        .map_err(|e| format!("清理旧插件目录失败: {e}"))?;
                }
                copy_dir_recursive(&resolved, &dest_dir)?;
                self.persisted
                    .enabled
                    .insert(manifest.id.clone(), manifest.default_enabled);
                save_persisted_state(&self.state_file_path, &self.persisted);
                let title = manifest.title.clone();
                let id = manifest.id.clone();
                self.refresh();
                self.last_notice = format!("已安装插件: {title}");
                return Ok(id);
            }

            if resolved.is_file() {
                let bytes = std::fs::read(&resolved)
                    .map_err(|e| format!("读取插件压缩包失败: {e}"))?;
                let id = self.install_from_zip_bytes(&bytes)?;
                return Ok(id);
            }

            Err(format!("插件路径不存在: {}", resolved.display()))
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn install_from_zip_bytes(&mut self, bytes: &[u8]) -> Result<String, String> {
        use std::io::{Cursor, Read};

        const MAX_FILES: usize = 2048;
        const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

        let cursor = Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(cursor)
            .map_err(|e| format!("不是有效的 .zip / .mrplugin 插件包: {e}"))?;
        if archive.len() > MAX_FILES {
            return Err(format!("插件压缩包文件数过多（超过 {MAX_FILES}）"));
        }

        // First pass: validate all entry paths against traversal and locate `plugin.json`.
        let mut entry_paths: Vec<(usize, PathBuf, bool)> = Vec::with_capacity(archive.len());
        let mut manifest_idx_and_prefix: Option<(usize, Option<PathBuf>)> = None;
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
                let comps: Vec<_> = rel.components().collect();
                if comps.len() == 1 && rel.file_name().and_then(|s| s.to_str()) == Some("plugin.json")
                {
                    manifest_idx_and_prefix = Some((i, None));
                } else if comps.len() == 2
                    && rel.file_name().and_then(|s| s.to_str()) == Some("plugin.json")
                    && manifest_idx_and_prefix.is_none()
                {
                    let prefix = PathBuf::from(comps[0].as_os_str());
                    manifest_idx_and_prefix = Some((i, Some(prefix)));
                }
            }
            entry_paths.push((i, rel, file.is_dir()));
        }

        let Some((manifest_idx, strip_prefix)) = manifest_idx_and_prefix else {
            return Err("插件压缩包内未找到 plugin.json".to_string());
        };

        let manifest: PluginManifest = {
            let mut mf = archive
                .by_index(manifest_idx)
                .map_err(|e| format!("读取压缩包内 plugin.json 失败: {e}"))?;
            let mut txt = String::new();
            mf.read_to_string(&mut txt)
                .map_err(|e| format!("解码 plugin.json UTF-8 失败: {e}"))?;
            serde_json::from_str(&txt).map_err(|e| format!("解析 plugin.json 失败: {e}"))?
        };
        if !is_valid_plugin_id(&manifest.id) {
            return Err(format!("插件 id 非法: {}", manifest.id));
        }

        std::fs::create_dir_all(&self.user_plugins_dir)
            .map_err(|e| format!("创建用户插件目录失败: {e}"))?;
        let dest_dir = self.user_plugins_dir.join(&manifest.id);
        let staging_dir = self
            .user_plugins_dir
            .join(format!(".staging_{}_{}", manifest.id, std::process::id()));
        let _ = std::fs::remove_dir_all(&staging_dir);
        std::fs::create_dir_all(&staging_dir)
            .map_err(|e| format!("创建插件解压临时目录失败: {e}"))?;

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
                std::fs::write(&out_path, buf)
                    .map_err(|e| format!("写入插件文件失败: {e}"))?;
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
        self.last_notice = format!("已安装插件: {title}");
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
                std::fs::remove_dir_all(&dir)
                    .map_err(|e| format!("删除插件目录失败: {e}"))?;
            }
        }
        #[cfg(target_family = "wasm")]
        let _ = root_dir;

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
        args: Vec<Value>,
    ) -> Result<(), String> {
        let idx = self
            .plugins
            .iter()
            .position(|p| p.manifest.id == plugin_id)
            .ok_or_else(|| format!("未找到插件: {plugin_id}"))?;
        if !self.plugins[idx].enabled {
            return Err(format!("插件未启用: {}", self.plugins[idx].manifest.title));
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
                let policy = build_plugin_cli_policy(&plugin.manifest.id, &plugin.manifest.permissions);
                let ctx = bern::script::Context::with_policy(policy)
                    .map_err(|e| format!("无法初始化插件 JS 运行时 ({plugin_id}): {e}"))?;
                *rt_guard = Some(PluginJsRuntime {
                    ctx,
                    entry_loaded: false,
                });
            }
            let rt = rt_guard.as_mut().expect("plugin JS runtime initialized");

            let pid_json = serde_json::to_string(&plugin.manifest.id).unwrap_or_else(|_| "\"\"".into());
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
                    if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == item.plugin_id)
                    {
                        if p.has_error {
                            p.has_error = false;
                            p.error_message.clear();
                            changed = true;
                        }
                    }
                }
                Poll::Ready(Err(err)) => {
                    let msg = format!("插件 {} 执行 {} 失败: {err}", item.plugin_id, item.hook_name);
                    if let Some(p) = self.plugins.iter_mut().find(|p| p.manifest.id == item.plugin_id)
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
    }

    /// Build the protocol `PluginsState` snapshot for UI consumption.
    pub fn build_protocol_state(
        &self,
        floating_cards: &[FloatingCardState],
        active_modal: &PluginModalState,
    ) -> PluginsState {
        let mut items = Vec::with_capacity(self.plugins.len());
        let mut enabled_menus = Vec::new();

        for p in &self.plugins {
            let menus: Vec<PluginMenuEntryState> = p
                .manifest
                .menus
                .iter()
                .map(|m| PluginMenuEntryState {
                    id: format!("{}:{}", p.manifest.id, m.id),
                    plugin_id: p.manifest.id.clone(),
                    action_id: m.id.clone(),
                    label: m.label.clone(),
                    submenu: m.submenu.clone().unwrap_or_default(),
                })
                .collect();
            if p.enabled {
                enabled_menus.extend(menus.iter().cloned());
            }
            items.push(PluginInfoState {
                id: p.manifest.id.clone(),
                title: p.manifest.title.clone(),
                description: p.manifest.description.clone(),
                version: p.manifest.version.clone(),
                author: p.manifest.author.clone(),
                icon_url: p.icon_url.clone(),
                enabled: p.enabled,
                source: p.source.clone(),
                permissions: p.manifest.permissions.clone(),
                menus,
                has_error: p.has_error,
                error_message: p.error_message.clone(),
            });
        }

        let mut cards = floating_cards.to_vec();
        cards.sort_by_key(|c| c.z_order);

        PluginsState {
            items,
            enabled_menus,
            floating_cards: cards,
            active_modal: active_modal.clone(),
            last_notice: self.last_notice.clone(),
        }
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
    let slot = format!("plugin/icon/{plugin_id}");
    let lower = rel_name.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        if let Ok(decoded) = rasterize_svg(bytes, Some(64)) {
            if let Ok(png) = encode_png_rgba(&decoded.rgba, decoded.width, decoded.height) {
                return mem_images::put_png(&slot, png);
            }
        }
        return mem_images::blank_placeholder();
    }
    if lower.ends_with(".png") && bytes.starts_with(b"\x89PNG") {
        return mem_images::put_png(&slot, bytes.to_vec());
    }
    if let Ok(decoded) = decode_bitmap_image(bytes) {
        if let Ok(png) = encode_png_rgba(&decoded.rgba, decoded.width, decoded.height) {
            return mem_images::put_png(&slot, png);
        }
    }
    mem_images::blank_placeholder()
}

fn load_embedded_bundled_plugins(persisted: &PersistedPluginsState) -> Vec<LoadedPlugin> {
    let specs = [
        (
            EMBEDDED_BEDROCK_MANIFEST,
            EMBEDDED_BEDROCK_ICON_SVG,
            EMBEDDED_BEDROCK_MAIN_JS,
        ),
        (
            EMBEDDED_CUBE3D_MANIFEST,
            EMBEDDED_CUBE3D_ICON_SVG,
            EMBEDDED_CUBE3D_MAIN_JS,
        ),
    ];
    let mut out = Vec::new();
    for (manifest_str, icon_bytes, main_js) in specs {
        let Ok(manifest) = serde_json::from_str::<PluginManifest>(manifest_str) else {
            continue;
        };
        if !is_valid_plugin_id(&manifest.id) {
            continue;
        }
        let enabled = persisted
            .enabled
            .get(&manifest.id)
            .copied()
            .unwrap_or(manifest.default_enabled);
        let icon_name = manifest.icon.as_deref().unwrap_or("icon.svg");
        let icon_url = load_icon_bytes_to_media_source(&manifest.id, icon_name, icon_bytes);
        out.push(LoadedPlugin {
            manifest,
            source: PluginSource::Bundled,
            root_dir: None,
            entry_source: main_js.to_string(),
            icon_url,
            enabled,
            has_error: false,
            error_message: String::new(),
            runtime: Mutex::new(None),
        });
    }
    out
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
        let manifest_path = dir.join("plugin.json");
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(manifest_text) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<PluginManifest>(&manifest_text) else {
            continue;
        };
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

        let (entry_source, has_error, error_message) = match safe_join(&dir, &manifest.entry) {
            Some(entry_path) if entry_path.is_file() => match std::fs::read_to_string(&entry_path) {
                Ok(src) => (src, false, String::new()),
                Err(e) => (String::new(), true, format!("读取插件脚本失败: {e}")),
            },
            _ => (
                String::new(),
                true,
                format!("插件入口文件不存在: {}", manifest.entry),
            ),
        };

        out.push(LoadedPlugin {
            manifest,
            source: source.clone(),
            root_dir: Some(dir),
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

#[cfg(not(target_family = "wasm"))]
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
