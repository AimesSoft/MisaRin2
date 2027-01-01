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

mod cli_policy;
mod install;
mod loader;
mod manifest;
mod packages;
mod store_ops;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::task::{Wake, Waker as StdWaker};

use bern::media::MediaSource;
use bern::resources::Resources;
use misa_rin_protocol::misarin::{PluginModalState, PluginSource};
use serde::{Deserialize, Serialize};

use crate::mem_images;
use crate::native_bridge;
use crate::plugin_detail::PluginDetailLoader;
use crate::plugin_store::{PluginStoreClient, canonical_plugin_locale};

pub use cli_policy::build_plugin_cli_policy;
pub(crate) use manifest::{ANIME_HEAD_MODEL, ANIME_HEAD_PLUGIN_ID, supports_scene3d_model};
pub use manifest::{
    PluginManifest, PluginMenuManifest, PluginModelManifest, PluginScene3dModelOption,
    normalize_plugin_asset_rel, normalize_target_menu,
};
pub use packages::{
    count_brushes_in_bundle_zip, extract_first_kpp_from_bundle_zip,
    render_procedural_palette_icon_rgba, sanitize_brush_pack_id,
};
pub(crate) use packages::{extract_palette_import_from_files, is_reserved_non_palette_json_name};

use install::load_persisted_state;
#[cfg(not(target_family = "wasm"))]
use loader::collect_dir_files_recursive;
#[cfg(target_family = "wasm")]
use loader::load_plugin_and_files_from_zip_bytes;
use manifest::default_schema_version;
use packages::extract_brush_import_from_files;

#[cfg(target_family = "wasm")]
const WASM_PLUGINS_STATE_KEY: &str = "plugins_state.json";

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
    bucket_textures: Vec<misa_rin_formats::bucket_plaid::BucketPlaidPreset>,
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

    /// Collect all bucket texture (plaid) presets contributed by currently enabled plugins.
    pub fn collect_enabled_bucket_textures(
        &self,
    ) -> Vec<misa_rin_formats::bucket_plaid::BucketPlaidPreset> {
        let mut out = Vec::new();
        for plugin in &self.plugins {
            if plugin.enabled && !plugin.bucket_textures.is_empty() {
                out.extend(plugin.bucket_textures.iter().cloned());
            }
        }
        out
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
}
