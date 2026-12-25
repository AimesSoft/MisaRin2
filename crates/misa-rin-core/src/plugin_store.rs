//! Official MisaRin2 plugin store client backed by the shared `aimes-plugin-mirror-client`
//! crate, with dual-node multi-tenant mirrors, Ed25519 signature verification, single-request
//! `v1/bootstrap.json`, trusted file hash table, sticky healthy origin memory, shared HTTP
//! connection pooling, and stale-while-revalidate disk caching.
//!
//! Architecture & security design:
//! - Dual accelerated official multi-tenant origins (`AppMirrorSpec::misarin2()`):
//!   - Mainland China HTTP mirror (desktop/mobile): `http://43.142.85.190/plugins/misarin2/`
//!     (mandatory Ed25519 signature verification on `/plugins.json` and `/v1/bootstrap.json`)
//!   - Japan HTTPS mirror (all 6 platforms incl. Web): `https://plugins.aimes-soft.com/misarin2/`
//!     (Ed25519 signature verification when `X-Plugin-Signature` / `X-MisaRin-Signature` is present)
//!   - Public HTTPS fallbacks: jsDelivr CDN, GitHub raw, ghfast.top, gh-proxy.com, ghproxy.net.
//! - Sticky mirror memory (`aimes_plugin_mirror_client` keyed by `"misarin2"`): remembers the last
//!   healthy origin so icons, READMEs, screenshots/GIFs, and `.msr` downloads hit the fastest node first.
//! - Single-request `v1/bootstrap.json` + `ETag`/`If-None-Match` (`304 Not Modified`):
//!   fetches full catalog + inline base64 icons + signed `files` SHA-256 table in 1 round-trip;
//!   falls back gracefully to `plugins.json` + non-blocking concurrent icon fetching.
//! - Anti-hijack validation: reject HTML error pages, enforce size caps, verify Ed25519
//!   signatures on plaintext HTTP (and signed HTTPS), and verify `.msr`/icon SHA-256 + magic headers.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};

use aimes_plugin_mirror_client as mirror;
pub use aimes_plugin_mirror_client::{
    BootstrapFileEntry, BootstrapIconEntry, BootstrapPayload, StoreOrigin, TrustedFileHashes,
};
#[cfg(target_family = "wasm")]
use base64::Engine as _;
use bern::media::MediaSource;
use serde::{Deserialize, Serialize};

use crate::mem_images;
use crate::native_bridge;

const MISARIN_APP_ID: &str = "misarin2";

/// Default official plugin store index URL (kept for backwards compatibility and GitHub URL derivation).
pub const DEFAULT_STORE_INDEX_URL: &str =
    "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json";

/// Mainland China accelerated HTTP origin (desktop/mobile only; Ed25519 signature mandatory).
pub const CN_MIRROR_ORIGIN: &str = "http://43.142.85.190/plugins/misarin2/";
/// Japan accelerated HTTPS origin (all 6 platforms including Web WASM).
pub const JP_MIRROR_ORIGIN: &str = "https://plugins.aimes-soft.com/misarin2/";
/// Legacy Japan root origin (accepted for smooth migration of cached base URLs).
const LEGACY_JP_MIRROR_ORIGIN: &str = "https://plugins.aimes-soft.com/";
/// jsDelivr public CDN mirror origin.
pub const JSDELIVR_ORIGIN: &str = "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/";
/// Official GitHub raw main branch origin.
pub const GITHUB_RAW_ORIGIN: &str =
    "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/";
/// ghfast.top public HTTPS fallback origin.
pub const GHFAST_ORIGIN: &str =
    "https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/";

/// Built-in Ed25519 verifying key (32-byte lowercase hex) for official plugin mirror signatures.
pub const STORE_VERIFYING_KEY_HEX: &str = mirror::DEFAULT_VERIFYING_KEY_HEX;

/// Official repository raw prefix allowed to use mirrors.
const OFFICIAL_RAW_PREFIX: &str = "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/";

#[cfg(target_family = "wasm")]
const MAX_INDEX_BYTES: usize = 1024 * 1024; // 1 MiB
#[cfg(not(target_family = "wasm"))]
const MAX_INDEX_BYTES: usize = 1024 * 1024; // 1 MiB
#[cfg(target_family = "wasm")]
const MAX_BOOTSTRAP_BYTES: usize = 4 * 1024 * 1024; // 4 MiB (catalog + inline icons)
const MAX_PACKAGE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB
const MAX_ICON_BYTES: usize = 512 * 1024; // 512 KiB
#[cfg(not(target_family = "wasm"))]
const ICON_FETCH_CONCURRENCY: usize = 6;

/// Shared multi-tenant mirror specification for MisaRin2.
pub fn mirror_spec() -> mirror::AppMirrorSpec {
    mirror::AppMirrorSpec::misarin2()
}

/// Normalize an origin base URL so it always ends with `/`.
pub fn normalize_origin(origin: &str) -> String {
    let trimmed = origin.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

/// Return the currently remembered healthy origin (ending with `/`), if any.
pub fn preferred_origin() -> Option<String> {
    mirror::preferred_origin(MISARIN_APP_ID)
}

/// Explicitly set or clear the remembered healthy origin.
pub fn set_preferred_origin(origin: Option<String>) {
    mirror::set_preferred_origin(MISARIN_APP_ID, origin);
}

fn record_preferred_origin(origin: &str) {
    let norm = normalize_origin(origin);
    if !norm.is_empty() {
        set_preferred_origin(Some(norm));
    }
}

fn record_preferred_origin_for_url(url: &str, origins: &[StoreOrigin]) {
    mirror::record_preferred_origin(MISARIN_APP_ID, url, origins);
}

/// Default ordered candidate origins for desktop & mobile platforms.
pub fn default_desktop_origins() -> Vec<StoreOrigin> {
    mirror_spec().default_desktop_origins()
}

/// Default ordered candidate origins for Web (`wasm32`) platforms (excludes plaintext HTTP).
pub fn default_web_origins(same_origin: Option<&str>) -> Vec<StoreOrigin> {
    let mut out = mirror_spec().default_web_origins();
    if let Some(so) = same_origin.map(normalize_origin).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o.base_url == so) {
            let insert_idx = usize::from(!out.is_empty());
            out.insert(insert_idx, StoreOrigin::new(so, false));
        }
    }
    out
}

/// Reorder `origins` so the sticky preferred origin (if present in `origins`) is tried first.
pub fn ordered_origins(origins: Vec<StoreOrigin>) -> Vec<StoreOrigin> {
    mirror::ordered_origins(MISARIN_APP_ID, &origins)
}

/// Resolve the active Ed25519 verifying key hex (supports env override `MISARIN_PLUGIN_VERIFYING_KEY`).
pub fn resolve_verifying_key_hex(override_hex: Option<&str>) -> String {
    if let Some(k) = override_hex.map(str::trim).filter(|s| !s.is_empty()) {
        return k.to_string();
    }
    #[cfg(not(target_family = "wasm"))]
    if let Ok(val) = std::env::var("MISARIN_PLUGIN_VERIFYING_KEY") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    STORE_VERIFYING_KEY_HEX.to_string()
}

fn allowed_http_prefixes() -> Vec<String> {
    #[allow(unused_mut)]
    let mut prefixes = mirror_spec().allowed_http_prefixes();
    #[cfg(not(target_family = "wasm"))]
    if let Some(custom) = resolved_index_url_override() {
        if custom.len() >= 7 && custom[..7].eq_ignore_ascii_case("http://") {
            let custom_base = base_url_from_index(&custom);
            if !custom_base.is_empty() && !prefixes.contains(&custom_base) {
                prefixes.push(custom_base);
            }
        }
    }
    prefixes
}

/// Strictly verify an Ed25519 signature against raw body bytes via `aimes-plugin-mirror-client`.
pub fn verify_ed25519_signature(
    body: &[u8],
    signature: &str,
    pubkey_hex: &str,
) -> Result<(), String> {
    mirror::verify_ed25519_signature(body, signature, pubkey_hex)
}

/// Enforce transport + signature security policy for `/plugins.json` and `/v1/bootstrap.json`:
/// - Rejects empty or HTML responses.
/// - Plaintext `http://` MUST be allowlisted and carry a valid `X-Plugin-Signature` /
///   `X-MisaRin-Signature` verified by `pubkey_hex`.
/// - `https://` MUST verify the signature whenever the header is present;
///   third-party HTTPS mirrors without that header pass under TLS trust.
pub fn verify_index_response_security(
    url: &str,
    body: &[u8],
    signature_header: Option<&str>,
    pubkey_hex: &str,
) -> Result<(), String> {
    let prefixes = allowed_http_prefixes();
    mirror::verify_index_response_security(url, None, body, signature_header, pubkey_hex, &prefixes)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoreIndex {
    #[serde(default = "default_index_version")]
    pub version: u32,
    #[serde(default)]
    pub plugins: Vec<StoreListing>,
}

fn default_index_version() -> u32 {
    1
}

/// Combined catalog + inline icons + trusted file hashes payload returned by `/v1/bootstrap.json`.
pub type StoreBootstrapPayload = BootstrapPayload<StoreIndex>;

/// Persisted disk/storage cache for stale-while-revalidate instant store opening.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoreIndexCache {
    #[serde(default = "default_index_version")]
    pub version: u32,
    #[serde(default)]
    pub cache_key: String,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub base_url: String,
    pub index: StoreIndex,
    /// `plugin_id` -> original icon filename (e.g. `icon.svg`) for rasterizer dispatch.
    #[serde(default)]
    pub icon_names: BTreeMap<String, String>,
    /// Web-only inline icon cache (`plugin_id` -> base64 bytes) for 0ms localStorage restore.
    #[serde(default)]
    pub inline_icons_b64: BTreeMap<String, String>,
    /// Trusted file SHA-256 table from a verified `/v1/bootstrap.json` response.
    #[serde(default)]
    pub files: TrustedFileHashes,
}

/// Media entry (screenshot or animated GIF) declared in `pack.json` / `plugins.json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct PluginMediaManifest {
    pub src: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub alt: String,
}

impl PluginMediaManifest {
    pub fn display_caption(&self) -> &str {
        if !self.caption.trim().is_empty() {
            self.caption.trim()
        } else {
            self.alt.trim()
        }
    }

    pub fn looks_like_gif(&self) -> bool {
        self.kind.trim().eq_ignore_ascii_case("gif")
            || self.src.trim().to_ascii_lowercase().ends_with(".gif")
    }
}

/// Localized metadata overrides for a specific UI locale (`zh-Hans`, `zh-Hant`, `en`, `ja`, `ko`).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct LocalizedPluginMeta {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub readme: Option<String>,
    #[serde(default)]
    pub menus: BTreeMap<String, String>,
    #[serde(default)]
    pub media: BTreeMap<String, String>,
    #[serde(default)]
    pub models: BTreeMap<String, String>,
}

pub fn parse_plugin_locale(raw: &str) -> Option<&'static str> {
    let norm = raw.replace('-', "_").trim().to_ascii_lowercase();
    if norm.is_empty() {
        return None;
    }
    if norm.starts_with("zh_hant")
        || norm.starts_with("zh_tw")
        || norm.starts_with("zh_hk")
        || norm.starts_with("zh_mo")
    {
        Some("zh-Hant")
    } else if norm == "zh" || norm.starts_with("zh_") {
        Some("zh-Hans")
    } else if norm == "ja" || norm.starts_with("ja_") {
        Some("ja")
    } else if norm == "ko" || norm.starts_with("ko_") {
        Some("ko")
    } else if norm == "en" || norm.starts_with("en_") {
        Some("en")
    } else {
        None
    }
}

pub fn canonical_plugin_locale(locale_tag: &str) -> &'static str {
    parse_plugin_locale(locale_tag).unwrap_or("zh-Hans")
}

pub(crate) fn plugin_locale_fallback_chain(locale: &str) -> &'static [&'static str] {
    match canonical_plugin_locale(locale) {
        "zh-Hant" => &["zh-Hant", "zh-Hans"],
        "zh-Hans" => &["zh-Hans"],
        "ja" => &["ja", "en"],
        "ko" => &["ko", "en"],
        _ => &["en"],
    }
}

fn find_meta_for_canonical<'a>(
    i18n: &'a BTreeMap<String, LocalizedPluginMeta>,
    canonical: &str,
) -> Option<&'a LocalizedPluginMeta> {
    if let Some(m) = i18n.get(canonical) {
        return Some(m);
    }
    for (k, v) in i18n {
        if parse_plugin_locale(k) == Some(canonical) {
            return Some(v);
        }
    }
    None
}

pub(crate) fn find_localized_meta<'a>(
    i18n: &'a BTreeMap<String, LocalizedPluginMeta>,
    locale: &str,
) -> Option<&'a LocalizedPluginMeta> {
    if i18n.is_empty() {
        return None;
    }
    for cand in plugin_locale_fallback_chain(locale) {
        if let Some(m) = find_meta_for_canonical(i18n, cand) {
            return Some(m);
        }
    }
    None
}

pub(crate) fn find_localized_field<'a, F>(
    i18n: &'a BTreeMap<String, LocalizedPluginMeta>,
    locale: &str,
    extract: F,
) -> Option<&'a str>
where
    F: Fn(&'a LocalizedPluginMeta) -> Option<&'a str>,
{
    if i18n.is_empty() {
        return None;
    }
    for cand in plugin_locale_fallback_chain(locale) {
        if let Some(meta) = find_meta_for_canonical(i18n, cand) {
            if let Some(val) = extract(meta).map(str::trim).filter(|s| !s.is_empty()) {
                return Some(val);
            }
        }
    }
    None
}

pub(crate) fn lookup_media_caption_in_meta<'a>(
    meta: &'a LocalizedPluginMeta,
    src: &str,
) -> Option<&'a str> {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(v) = meta.media.get(trimmed) {
        let t = v.trim();
        if !t.is_empty() {
            return Some(t);
        }
    }
    let clean = trimmed.trim_start_matches("./");
    if clean != trimmed {
        if let Some(v) = meta.media.get(clean) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }
    None
}

/// Menu declaration stored in `plugins.json` / `pack.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoreMenuManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub submenu: Option<String>,
    #[serde(default, alias = "target_menu", alias = "slot")]
    pub menu: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoreListing {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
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
    pub permissions: Vec<String>,
    #[serde(default)]
    pub menus: Vec<StoreMenuManifest>,
    #[serde(default)]
    pub i18n: BTreeMap<String, LocalizedPluginMeta>,
    #[serde(default)]
    pub brush_i18n: Option<String>,
    #[serde(default)]
    pub palette_i18n: Option<String>,
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
}

impl StoreListing {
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

    pub fn is_palette_package(&self) -> bool {
        let k = self.kind.trim().to_ascii_lowercase();
        if matches!(
            k.as_str(),
            "palette_pack" | "palette" | "palette_json" | "palette_gpl" | "palette_ase"
        ) {
            return true;
        }
        if self.category.trim().eq_ignore_ascii_case("palette") {
            return true;
        }
        let pkg = self.package.trim().to_ascii_lowercase();
        pkg.ends_with(".gpl") || pkg.ends_with(".ase") || pkg.ends_with(".aseprite")
    }

    pub fn is_brush_package(&self) -> bool {
        let k = self.kind.trim().to_ascii_lowercase();
        if matches!(
            k.as_str(),
            "brush_pack" | "brush_mrb" | "brush_kpp" | "brush_bundle" | "brush_myb"
        ) {
            return true;
        }
        if self.category.trim().eq_ignore_ascii_case("brush") {
            return true;
        }
        let pkg = self.package.trim().to_ascii_lowercase();
        pkg.ends_with(".mrb")
            || pkg.ends_with(".kpp")
            || pkg.ends_with(".bundle")
            || pkg.ends_with(".myb")
    }
}

#[derive(Clone, Debug)]
pub struct StoreIconPayload {
    pub plugin_id: String,
    pub rel_name: String,
    pub bytes: Vec<u8>,
}

pub enum StoreJobEvent {
    IndexLoaded {
        listings: Vec<StoreListing>,
        base_url: String,
        icons: Vec<StoreIconPayload>,
        trusted_files: TrustedFileHashes,
        etag: Option<String>,
        revision: Option<String>,
        icons_pending: bool,
    },
    IconsLoaded {
        icons: Vec<StoreIconPayload>,
    },
    IndexNotModified {
        base_url: String,
    },
    IndexFailed {
        error: String,
        silent: bool,
    },
    PackageDownloaded {
        listing: StoreListing,
        bytes: Vec<u8>,
    },
    PackageFailed {
        plugin_id: String,
        error: String,
    },
    #[cfg(target_family = "wasm")]
    RestoredPackages {
        packages: Vec<(String, Vec<u8>)>,
    },
}

pub struct PluginStoreClient {
    pub listings: Vec<StoreListing>,
    pub base_url: String,
    pub loading: bool,
    pub loaded: bool,
    pub error: String,
    pub installing_id: Option<String>,
    pub item_errors: HashMap<String, String>,
    pub icon_urls: HashMap<String, MediaSource>,
    pub trusted_files: TrustedFileHashes,
    pub cached_etag: Option<String>,
    pub cached_revision: Option<String>,
    cache_dir: Option<PathBuf>,
    origins_override: Option<Vec<StoreOrigin>>,
    verifying_key_hex: Option<String>,
    tx: Sender<StoreJobEvent>,
    rx: Receiver<StoreJobEvent>,
}

impl Default for PluginStoreClient {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginStoreClient {
    pub fn new() -> Self {
        Self::create(None)
    }

    pub fn with_cache_dir(cache_dir: PathBuf) -> Self {
        Self::create(Some(cache_dir))
    }

    fn create(cache_dir: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let initial_base = if let Some(custom) = resolved_index_url_override() {
            base_url_from_index(&custom)
        } else {
            preferred_origin().unwrap_or_else(|| {
                #[cfg(target_family = "wasm")]
                {
                    JP_MIRROR_ORIGIN.to_string()
                }
                #[cfg(not(target_family = "wasm"))]
                {
                    CN_MIRROR_ORIGIN.to_string()
                }
            })
        };
        Self {
            listings: Vec::new(),
            base_url: initial_base,
            loading: false,
            loaded: false,
            error: String::new(),
            installing_id: None,
            item_errors: HashMap::new(),
            icon_urls: HashMap::new(),
            trusted_files: TrustedFileHashes::new(),
            cached_etag: None,
            cached_revision: None,
            cache_dir,
            origins_override: None,
            verifying_key_hex: None,
            tx,
            rx,
        }
    }

    pub fn cache_dir(&self) -> Option<&Path> {
        self.cache_dir.as_deref()
    }

    pub fn set_origins_override(&mut self, origins: Option<Vec<StoreOrigin>>) {
        self.origins_override = origins;
    }

    pub fn set_verifying_key_hex(&mut self, key_hex: Option<String>) {
        self.verifying_key_hex = key_hex;
    }

    pub fn has_active_jobs(&self) -> bool {
        self.loading || self.installing_id.is_some()
    }

    fn active_cache_key(&self) -> String {
        if self.origins_override.is_some() {
            return "custom_origins".to_string();
        }
        if let Some(custom) = resolved_index_url_override() {
            if !is_official_default_index(&custom) {
                return format!("custom:{custom}");
            }
        }
        "default".to_string()
    }

    /// Synchronously hydrate catalog listings & cached icons from local disk/browser cache
    /// (Stale-While-Revalidate). Does zero network I/O. Returns decoded icon payloads ready
    /// for rasterization into `icon_urls`.
    pub fn hydrate_from_disk_cache(&mut self) -> Vec<StoreIconPayload> {
        if !self.listings.is_empty() {
            return Vec::new();
        }
        let expected_key = self.active_cache_key();

        #[cfg(not(target_family = "wasm"))]
        {
            let Some(ref dir) = self.cache_dir else {
                return Vec::new();
            };
            let Some(cache) = load_disk_index_cache(dir, &expected_key) else {
                return Vec::new();
            };
            if cache.index.plugins.is_empty() {
                return Vec::new();
            }
            self.listings = cache.index.plugins;
            if !cache.base_url.trim().is_empty() {
                self.base_url = normalize_origin(&cache.base_url);
            }
            self.cached_etag = cache.etag;
            self.cached_revision = cache.revision;
            self.trusted_files = cache.files;
            if !cache.origin.trim().is_empty() && preferred_origin().is_none() {
                record_preferred_origin(&cache.origin);
            }
            load_disk_cached_icons(dir, &cache.icon_names)
        }

        #[cfg(target_family = "wasm")]
        {
            let Some(raw) = crate::web_plugin_bridge::store_cache_get() else {
                return Vec::new();
            };
            let Ok(cache) = serde_json::from_str::<StoreIndexCache>(&raw) else {
                return Vec::new();
            };
            if cache.cache_key != expected_key || cache.index.plugins.is_empty() {
                return Vec::new();
            }
            self.listings = cache.index.plugins;
            if !cache.base_url.trim().is_empty() {
                self.base_url = normalize_origin(&cache.base_url);
            }
            self.cached_etag = cache.etag;
            self.cached_revision = cache.revision;
            self.trusted_files = cache.files;
            if !cache.origin.trim().is_empty() && preferred_origin().is_none() {
                record_preferred_origin(&cache.origin);
            }
            let mut icons = Vec::new();
            for (plugin_id, b64) in &cache.inline_icons_b64 {
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                    if !bytes.is_empty() && bytes.len() <= MAX_ICON_BYTES {
                        let rel_name = cache
                            .icon_names
                            .get(plugin_id)
                            .cloned()
                            .unwrap_or_else(|| "icon.png".to_string());
                        icons.push(StoreIconPayload {
                            plugin_id: plugin_id.clone(),
                            rel_name,
                            bytes,
                        });
                    }
                }
            }
            icons
        }
    }

    pub fn start_restore_persisted(&mut self) {
        #[cfg(target_family = "wasm")]
        {
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            crate::web_plugin_bridge::idb_load_all(move |packages| {
                if packages.is_empty() {
                    return;
                }
                let _ = tx.send(StoreJobEvent::RestoredPackages { packages });
                if let Some(w) = wake {
                    w.wake();
                }
                native_bridge::wake_ui();
            });
        }
    }

    pub fn start_refresh(&mut self) {
        self.start_refresh_ex(false);
    }

    pub fn start_refresh_silent(&mut self) {
        self.start_refresh_ex(true);
    }

    fn start_refresh_ex(&mut self, silent: bool) {
        if self.loading {
            return;
        }
        self.loading = true;
        if !silent || self.listings.is_empty() {
            self.error.clear();
        }

        let if_none_match = if !self.listings.is_empty() {
            self.cached_etag.clone()
        } else {
            None
        };
        let has_cached_listings = !self.listings.is_empty();
        let cache_key = self.active_cache_key();
        let pubkey_hex = resolve_verifying_key_hex(self.verifying_key_hex.as_deref());

        #[cfg(target_family = "wasm")]
        {
            let same_origin = crate::web_plugin_bridge::same_origin_store_base();
            let origins = ordered_origins(
                self.origins_override
                    .clone()
                    .unwrap_or_else(|| default_web_origins(same_origin.as_deref())),
            );
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            wasm_fetch_origins_chain(
                0,
                origins,
                if_none_match,
                has_cached_listings,
                cache_key,
                pubkey_hex,
                silent,
                Vec::new(),
                tx,
                wake,
            );
        }

        #[cfg(not(target_family = "wasm"))]
        {
            let cache_dir = self.cache_dir.clone();
            let origins_override = self.origins_override.clone();
            let env_index_override = if origins_override.is_some() {
                None
            } else {
                resolved_index_url_override()
            };
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            std::thread::Builder::new()
                .name("misarin-plugin-store-index".into())
                .spawn(move || {
                    run_native_store_refresh(
                        origins_override,
                        env_index_override,
                        cache_dir,
                        cache_key,
                        if_none_match,
                        has_cached_listings,
                        pubkey_hex,
                        silent,
                        tx,
                        wake,
                    );
                })
                .ok();
        }
    }

    pub fn start_install(&mut self, plugin_id: &str) -> Result<(), String> {
        if let Some(ref active) = self.installing_id {
            return Err(format!("正在安装插件 {active}，请稍候"));
        }
        let listing = self
            .listings
            .iter()
            .find(|item| item.id == plugin_id)
            .cloned()
            .ok_or_else(|| format!("插件商店中未找到: {plugin_id}"))?;
        if let Some(ref min_ver) = listing.min_host_version {
            if !host_meets_min_version(env!("CARGO_PKG_VERSION"), min_ver) {
                return Err(format!(
                    "插件 {} 需要 MisaRin2 v{} 及以上版本",
                    listing.display_title(),
                    min_ver
                ));
            }
        }
        let package_url = resolve_relative_url(&self.base_url, &listing.package)
            .ok_or_else(|| format!("插件包地址无效: {}", listing.package))?;
        let trusted_sha256 = resolve_effective_sha256(
            &listing.sha256,
            &listing.package,
            &package_url,
            &self.trusted_files,
        );

        #[cfg(target_family = "wasm")]
        {
            let has_sha256 = trusted_sha256.is_some();
            let mut candidates = Vec::new();
            for u in mirror_candidates_for_package(&package_url, has_sha256) {
                if !u.starts_with("http://") && !candidates.contains(&u) {
                    candidates.push(u);
                }
            }
            let official_base = base_url_from_index(DEFAULT_STORE_INDEX_URL);
            if let Some(official_pkg) = resolve_relative_url(&official_base, &listing.package) {
                for u in mirror_candidates_for_package(&official_pkg, has_sha256) {
                    if !u.starts_with("http://") && !candidates.contains(&u) {
                        candidates.push(u);
                    }
                }
            }

            self.installing_id = Some(listing.id.clone());
            self.item_errors.remove(&listing.id);
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            let web_origins =
                default_web_origins(crate::web_plugin_bridge::same_origin_store_base().as_deref());
            crate::web_plugin_bridge::fetch_first_ok(
                &candidates,
                MAX_PACKAGE_BYTES,
                120_000,
                move |res| {
                    let event = match res {
                        Err(error) => StoreJobEvent::PackageFailed {
                            plugin_id: listing.id,
                            error,
                        },
                        Ok((bytes, matched_url)) => {
                            record_preferred_origin_for_url(&matched_url, &web_origins);
                            match validate_package_bytes_with_sha256(
                                &bytes,
                                &listing,
                                trusted_sha256.as_deref(),
                            ) {
                                Ok(()) => StoreJobEvent::PackageDownloaded { listing, bytes },
                                Err(error) => StoreJobEvent::PackageFailed {
                                    plugin_id: listing.id,
                                    error,
                                },
                            }
                        }
                    };
                    let _ = tx.send(event);
                    if let Some(w) = wake {
                        w.wake();
                    }
                    native_bridge::wake_ui();
                },
            );
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.installing_id = Some(listing.id.clone());
            self.item_errors.remove(&listing.id);
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            std::thread::Builder::new()
                .name("misarin-plugin-store-dl".into())
                .spawn(move || {
                    let event = match fetch_verified_package(
                        &package_url,
                        &listing,
                        trusted_sha256.as_deref(),
                    ) {
                        Ok(bytes) => StoreJobEvent::PackageDownloaded { listing, bytes },
                        Err(error) => StoreJobEvent::PackageFailed {
                            plugin_id: listing.id,
                            error,
                        },
                    };
                    let _ = tx.send(event);
                    if let Some(w) = wake {
                        w.wake();
                    }
                    native_bridge::wake_ui();
                })
                .map_err(|e| format!("无法启动插件下载线程: {e}"))?;
            Ok(())
        }
    }

    /// Drain all completed background store events.
    pub fn drain_events(&mut self) -> Vec<StoreJobEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn icon_url_for(&self, plugin_id: &str) -> MediaSource {
        self.icon_urls
            .get(plugin_id)
            .cloned()
            .unwrap_or_else(mem_images::blank_placeholder)
    }
}

pub fn format_size_label(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0))
    } else {
        format!("{bytes} B")
    }
}

fn resolved_index_url_override() -> Option<String> {
    std::env::var("MISARIN_PLUGIN_INDEX")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_official_default_index(url: &str) -> bool {
    if url == DEFAULT_STORE_INDEX_URL
        || url == format!("{LEGACY_JP_MIRROR_ORIGIN}plugins.json")
        || url == format!("{LEGACY_JP_MIRROR_ORIGIN}v1/bootstrap.json")
        || url == format!("{}plugins.json", mirror::LEGACY_MISARIN_CN_ORIGIN)
        || url == format!("{}v1/bootstrap.json", mirror::LEGACY_MISARIN_CN_ORIGIN)
    {
        return true;
    }
    default_desktop_origins().into_iter().any(|origin| {
        url == format!("{}plugins.json", origin.base_url)
            || url == format!("{}v1/bootstrap.json", origin.base_url)
    })
}

pub fn resolved_index_url() -> String {
    resolved_index_url_override().unwrap_or_else(|| DEFAULT_STORE_INDEX_URL.to_string())
}

pub fn base_url_from_index(index_url: &str) -> String {
    if let Some((base, _)) = index_url.rsplit_once('/') {
        // Handle `/v1/bootstrap.json` -> strip trailing `/v1` to get origin root.
        let root = base.strip_suffix("/v1").unwrap_or(base);
        format!("{root}/")
    } else if let Some((base, _)) = index_url.rsplit_once('\\') {
        format!("{base}/")
    } else {
        String::new()
    }
}

/// Derive a browsable GitHub `tree/<branch>/<plugin_path>` URL from a store base URL
/// (official mirrors or raw GitHub URLs).
pub fn derive_github_tree_url(base_url: &str, plugin_path: &str) -> Option<String> {
    let norm = normalize_origin(base_url);
    let is_official_origin = norm == LEGACY_JP_MIRROR_ORIGIN
        || norm == mirror::LEGACY_MISARIN_CN_ORIGIN
        || default_desktop_origins()
            .iter()
            .any(|origin| origin.base_url == norm);
    if is_official_origin {
        let clean_path = plugin_path.trim().trim_matches('/');
        return if clean_path.is_empty() {
            Some("https://github.com/AimesSoft/misarin2_plugin".to_string())
        } else {
            Some(format!(
                "https://github.com/AimesSoft/misarin2_plugin/tree/main/{clean_path}"
            ))
        };
    }

    let rest = base_url.strip_prefix("https://raw.githubusercontent.com/")?;
    let mut parts = rest.trim_matches('/').splitn(3, '/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    let branch = parts.next().unwrap_or("main").trim();
    if owner.is_empty() || repo.is_empty() || branch.is_empty() {
        return None;
    }
    let clean_path = plugin_path.trim().trim_matches('/');
    if clean_path.is_empty() {
        Some(format!("https://github.com/{owner}/{repo}"))
    } else {
        Some(format!(
            "https://github.com/{owner}/{repo}/tree/{branch}/{clean_path}"
        ))
    }
}

/// Resolve an asset path relative to a plugin's directory inside the store repo (or an absolute `https://` URL).
pub fn resolve_plugin_asset_url(
    base_url: &str,
    plugin_path: &str,
    rel_or_url: &str,
) -> Option<String> {
    let trimmed = rel_or_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with('/') || trimmed.contains("..") {
        return None;
    }
    let clean_rel = trimmed.trim_start_matches("./");
    if clean_rel.is_empty() {
        return None;
    }
    let combined = if plugin_path.trim().is_empty() {
        clean_rel.to_string()
    } else {
        format!("{}/{}", plugin_path.trim().trim_matches('/'), clean_rel)
    };
    resolve_relative_url(base_url, &combined)
}

#[cfg(not(target_family = "wasm"))]
fn local_path_from_url_or_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://") {
        return Some(PathBuf::from(rest));
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        Some(p.to_path_buf())
    } else {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
fn read_local_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("无法读取本地文件 {}: {e}", path.display()))?;
    if meta.len() as usize > max_bytes {
        return Err(format!("文件超出上限 ({max_bytes} bytes)"));
    }
    std::fs::read(path).map_err(|e| format!("读取本地文件失败 {}: {e}", path.display()))
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn fetch_store_asset_bytes(
    url: &str,
    timeout_secs: u64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(local) = local_path_from_url_or_path(url) {
        return read_local_bounded(&local, max_bytes);
    }
    let candidates = mirror_candidates(url);
    fetch_candidates_with_fallback(&candidates, timeout_secs, max_bytes, |bytes| {
        if bytes.is_empty() {
            return Err("响应内容为空".to_string());
        }
        Ok(())
    })
}

pub fn resolve_relative_url(base_url: &str, rel: &str) -> Option<String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with('/') || trimmed.contains("..") {
        return None;
    }
    let clean = trimmed.trim_start_matches("./");
    if clean.is_empty() {
        return None;
    }
    let base = if base_url.ends_with('/') || base_url.ends_with('\\') || base_url.is_empty() {
        base_url.to_string()
    } else {
        format!("{base_url}/")
    };
    Some(format!("{base}{clean}"))
}

fn is_safe_relative_repo_path(rest: &str) -> bool {
    if rest.is_empty()
        || rest.contains('%')
        || rest.contains('\\')
        || rest.contains('?')
        || rest.contains('#')
        || rest.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return false;
    }
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
    }
    true
}

/// Extract the official repo relative path (under `main/`) if `url` belongs to any known official
/// `AimesSoft/misarin2_plugin` origin (including multi-tenant and legacy CN/JP mirror prefixes).
fn extract_official_main_rel_path(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if !trimmed.contains("://") {
        return None;
    }
    if let Some(rel) = mirror_spec().resolve_relative_path(trimmed) {
        if is_safe_relative_repo_path(&rel) {
            return Some(rel);
        }
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix(LEGACY_JP_MIRROR_ORIGIN) {
        if is_safe_relative_repo_path(rest) {
            return Some(rest.to_string());
        }
    }
    None
}

/// Resolve the effective trusted SHA-256 digest for a package or asset:
/// prefers the explicit listing `sha256`, falling back to the Ed25519-verified
/// bootstrap `TrustedFileHashes` table.
pub fn resolve_effective_sha256(
    explicit_sha256: &str,
    rel_path: &str,
    resolved_url: &str,
    trusted_files: &TrustedFileHashes,
) -> Option<String> {
    let explicit = explicit_sha256.trim().to_ascii_lowercase();
    if !explicit.is_empty() {
        return Some(explicit);
    }
    if let Some(hash) = trusted_files.lookup_sha256(rel_path) {
        return Some(hash.to_ascii_lowercase());
    }
    if let Some(rel) = extract_official_main_rel_path(resolved_url) {
        if let Some(hash) = trusted_files.lookup_sha256(&rel) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Strictly validate whether a URL is an official `AimesSoft/misarin2_plugin` URL
/// eligible to use the official mirror fallback chain.
pub fn is_mirror_eligible(url: &str) -> bool {
    if extract_official_main_rel_path(url).is_some() {
        return true;
    }
    let Some(rest) = url.strip_prefix(OFFICIAL_RAW_PREFIX) else {
        return false;
    };
    is_safe_relative_repo_path(rest)
}

/// Build the ordered candidate URL list for a given asset URL, honoring the sticky preferred origin.
/// Non-official URLs never use third-party mirrors.
pub fn mirror_candidates(url: &str) -> Vec<String> {
    if let Some(rel) = extract_official_main_rel_path(url) {
        #[cfg(target_family = "wasm")]
        let (origins, allow_http) = (
            default_web_origins(crate::web_plugin_bridge::same_origin_store_base().as_deref()),
            false,
        );
        #[cfg(not(target_family = "wasm"))]
        let (origins, allow_http) = (default_desktop_origins(), true);

        return mirror_spec().asset_candidates_for_origins(&origins, &rel, allow_http);
    }

    if !is_mirror_eligible(url) {
        return vec![url.to_string()];
    }

    // Official repo on a non-main branch: direct raw URL + ghfast fallback.
    vec![url.to_string(), format!("https://ghfast.top/{url}")]
}

/// Candidate URLs for `.msr`/brush package downloads.
/// When a package lacks a `sha256` digest, plaintext `http://` mirrors are skipped for safety.
pub fn mirror_candidates_for_package(url: &str, has_sha256: bool) -> Vec<String> {
    if let Some(rel) = extract_official_main_rel_path(url) {
        #[cfg(target_family = "wasm")]
        let (origins, allow_http) = (
            default_web_origins(crate::web_plugin_bridge::same_origin_store_base().as_deref()),
            false,
        );
        #[cfg(not(target_family = "wasm"))]
        let (origins, allow_http) = (default_desktop_origins(), has_sha256);

        let candidates = mirror_spec().asset_candidates_for_origins(&origins, &rel, allow_http);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    let all = mirror_candidates(url);
    if has_sha256 {
        return all;
    }
    let https_only: Vec<String> = all
        .into_iter()
        .filter(|u| !u.starts_with("http://") || is_loopback_http(u))
        .collect();
    if https_only.is_empty() {
        vec![url.to_string()]
    } else {
        https_only
    }
}

fn is_loopback_http(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://127.0.0.1/")
        || url.starts_with("http://localhost:")
        || url.starts_with("http://localhost/")
        || url.starts_with("http://[::1]:")
}

/// Decide whether a URL is allowed to use plaintext HTTP on a per-request basis.
/// Prevents arbitrary `http://` URLs or HTTPS->HTTP downgrade redirects.
#[cfg(not(target_family = "wasm"))]
fn is_allowed_http_url(url: &str) -> bool {
    if is_loopback_http(url) {
        return true;
    }
    let prefixes = allowed_http_prefixes();
    mirror::is_allowed_http_url(url, &prefixes)
}

pub fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn host_meets_min_version(host_ver: &str, min_ver: &str) -> bool {
    match (parse_semver(host_ver), parse_semver(min_ver)) {
        (Some(h), Some(m)) => h >= m,
        _ => true,
    }
}

pub fn is_newer_version(remote: &str, installed: &str) -> bool {
    match (parse_semver(remote), parse_semver(installed)) {
        (Some(r), Some(i)) => r > i,
        _ => remote.trim() != installed.trim(),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    mirror::sha256_hex(bytes)
}

fn infer_icon_rel_name(listing: Option<&StoreListing>, path: &str, mime: &str) -> String {
    if let Some(fname) = path
        .trim()
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && s.contains('.'))
    {
        return fname.to_string();
    }
    if let Some(icon) = listing
        .and_then(|l| l.icon.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return icon.to_string();
    }
    let mime = mime.trim().to_ascii_lowercase();
    if mime.contains("svg") {
        "icon.svg".to_string()
    } else if mime.contains("webp") {
        "icon.webp".to_string()
    } else if mime.contains("jpeg") || mime.contains("jpg") {
        "icon.jpg".to_string()
    } else {
        "icon.png".to_string()
    }
}

fn decode_bootstrap_icons_map(
    listings: &[StoreListing],
    icons_map: &BTreeMap<String, BootstrapIconEntry>,
) -> Vec<StoreIconPayload> {
    let listing_map: HashMap<&str, &StoreListing> =
        listings.iter().map(|l| (l.id.as_str(), l)).collect();
    let decoded = mirror::decode_inline_icons(icons_map, MAX_ICON_BYTES);
    let mut icons = Vec::with_capacity(decoded.len());
    for (plugin_id, entry) in decoded {
        let rel_name = infer_icon_rel_name(
            listing_map.get(plugin_id.as_str()).copied(),
            &entry.path,
            &entry.mime,
        );
        icons.push(StoreIconPayload {
            plugin_id,
            rel_name,
            bytes: entry.bytes,
        });
    }
    icons
}

#[cfg(not(target_family = "wasm"))]
fn sanitize_cache_filename(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        "item".to_string()
    } else {
        trimmed.to_string()
    }
}

// ---------------------------------------------------------------------------
// Native (desktop / mobile) HTTP client, disk cache, and bootstrap runner
// ---------------------------------------------------------------------------

#[cfg(not(target_family = "wasm"))]
static SHARED_HTTP_AGENT: OnceLock<ureq::Agent> = OnceLock::new();

#[cfg(not(target_family = "wasm"))]
const PROXY_ENV_PRIORITY: &[&str] = &[
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
];

#[cfg(not(target_family = "wasm"))]
fn env_proxy_value<F>(lookup: &F, names: &[&str]) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    names.iter().find_map(|name| {
        lookup(name)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

#[cfg(not(target_family = "wasm"))]
fn build_proxy(raw: &str, no_proxy: Option<&str>) -> Option<ureq::Proxy> {
    let parsed = ureq::Proxy::new(raw.trim()).ok()?;
    let mut builder = ureq::Proxy::builder(parsed.protocol())
        .host(parsed.host())
        .port(parsed.port())
        .resolve_target(parsed.resolve_target());
    if let Some(username) = parsed.username() {
        builder = builder.username(username);
    }
    if let Some(password) = parsed.password() {
        builder = builder.password(password);
    }
    if let Some(entries) = no_proxy {
        for entry in entries.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            builder = builder.no_proxy(entry);
        }
    }
    builder.build().ok()
}

#[cfg(not(target_family = "wasm"))]
fn proxy_from_env_vars<F>(lookup: F) -> Option<ureq::Proxy>
where
    F: Fn(&str) -> Option<String>,
{
    // Prefer HTTP(S) CONNECT proxies over ALL_PROXY (ureq's default env lookup gives
    // ALL_PROXY top priority), while preserving native SOCKS4/SOCKS5/SOCKS5H support and
    // falling back to lower-priority proxy vars when a higher-priority value is malformed.
    let no_proxy = env_proxy_value(&lookup, &["NO_PROXY", "no_proxy"]);
    PROXY_ENV_PRIORITY.iter().find_map(|key| {
        let val = lookup(key)?;
        let trimmed = val.trim();
        if trimmed.is_empty() {
            return None;
        }
        build_proxy(trimmed, no_proxy.as_deref())
    })
}

#[cfg(not(target_family = "wasm"))]
fn proxy_from_env() -> Option<ureq::Proxy> {
    proxy_from_env_vars(|name| std::env::var(name).ok())
}

#[cfg(not(target_family = "wasm"))]
fn select_http_proxy() -> Option<ureq::Proxy> {
    if let Some(proxy) = proxy_from_env() {
        return Some(proxy);
    }
    // Keep the Windows registry system-proxy fallback when no proxy env is configured.
    #[cfg(windows)]
    {
        ureq::Proxy::try_from_env()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn shared_http_agent() -> &'static ureq::Agent {
    SHARED_HTTP_AGENT.get_or_init(|| {
        let mut builder = ureq::Agent::config_builder()
            .timeout_connect(Some(std::time::Duration::from_millis(2500)))
            .timeout_global(Some(std::time::Duration::from_secs(20)))
            .http_status_as_error(false)
            .https_only(false)
            .proxy(select_http_proxy());
        #[cfg(not(target_os = "android"))]
        {
            builder = builder.tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            );
        }
        builder.build().into()
    })
}

#[cfg(not(target_family = "wasm"))]
fn fetch_http_bytes(url: &str, timeout_secs: u64, max_bytes: usize) -> Result<Vec<u8>, String> {
    let allow_http = is_allowed_http_url(url);
    if url.starts_with("http://") && !allow_http {
        return Err("已禁止未授权的明文 HTTP 请求".to_string());
    }

    let agent = shared_http_agent();
    let req = agent.get(url).header(
        "User-Agent",
        concat!("MisaRin2/", env!("CARGO_PKG_VERSION")),
    );

    let mut cfg = req
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(timeout_secs)))
        .http_status_as_error(false)
        .https_only(!allow_http);
    if timeout_secs >= 60 {
        cfg = cfg
            .timeout_connect(Some(std::time::Duration::from_secs(6)))
            .timeout_recv_response(Some(std::time::Duration::from_secs(15)));
    }
    let mut response = cfg.build().call().map_err(|e| format!("请求失败: {e}"))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }

    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ct) = content_type {
        if mirror::is_html_content_type(Some(&ct)) {
            return Err(format!("返回了非预期页面 ({ct})"));
        }
    }

    let bytes = response
        .body_mut()
        .with_config()
        .limit((max_bytes + 1) as u64)
        .read_to_vec()
        .map_err(|e| format!("读取响应失败: {e}"))?;
    if bytes.len() > max_bytes {
        return Err(format!("文件超出上限 ({max_bytes} bytes)"));
    }

    Ok(bytes)
}

#[cfg(not(target_family = "wasm"))]
fn extract_host_from_url(url: &str) -> &str {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    rest.split('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(url)
}

#[cfg(not(target_family = "wasm"))]
fn summarize_candidate_failures(candidates_len: usize, errors: &[(String, String)]) -> String {
    if errors.is_empty() {
        return format!("所有下载节点均失败（共尝试 {candidates_len} 个）: 网络不可用");
    }
    let summary = errors
        .iter()
        .map(|(url, reason)| format!("{}: {}", extract_host_from_url(url), reason))
        .collect::<Vec<_>>()
        .join("；");
    format!("所有下载节点均失败（共尝试 {candidates_len} 个）: {summary}")
}

#[cfg(not(target_family = "wasm"))]
fn fetch_candidates_with_fallback<F>(
    candidates: &[String],
    timeout_secs: u64,
    max_bytes: usize,
    validate: F,
) -> Result<Vec<u8>, String>
where
    F: Fn(&[u8]) -> Result<(), String>,
{
    let default_origins = default_desktop_origins();
    let mut errors: Vec<(String, String)> = Vec::new();
    for candidate in candidates {
        match fetch_http_bytes(candidate, timeout_secs, max_bytes) {
            Ok(bytes) => match validate(&bytes) {
                Ok(()) => {
                    record_preferred_origin_for_url(candidate, &default_origins);
                    return Ok(bytes);
                }
                Err(reason) => errors.push((candidate.clone(), reason)),
            },
            Err(reason) => errors.push((candidate.clone(), reason)),
        }
    }

    Err(summarize_candidate_failures(candidates.len(), &errors))
}

#[cfg(not(target_family = "wasm"))]
fn disk_index_cache_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("index_cache.json")
}

#[cfg(not(target_family = "wasm"))]
fn disk_icon_cache_path(cache_dir: &Path, plugin_id: &str, rel_name: &str) -> PathBuf {
    let ext = Path::new(rel_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(sanitize_cache_filename)
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "bin".to_string());
    let safe_id = sanitize_cache_filename(plugin_id);
    cache_dir.join("icons").join(format!("{safe_id}.{ext}"))
}

#[cfg(not(target_family = "wasm"))]
fn atomic_write_bytes(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if std::fs::write(&tmp, bytes).is_ok() {
        if std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::write(path, bytes);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn load_disk_index_cache(cache_dir: &Path, expected_key: &str) -> Option<StoreIndexCache> {
    let raw = std::fs::read(disk_index_cache_path(cache_dir)).ok()?;
    let cache: StoreIndexCache = serde_json::from_slice(&raw).ok()?;
    if cache.cache_key != expected_key {
        return None;
    }
    Some(cache)
}

#[cfg(not(target_family = "wasm"))]
fn load_disk_cached_icons(
    cache_dir: &Path,
    icon_names: &BTreeMap<String, String>,
) -> Vec<StoreIconPayload> {
    let mut out = Vec::new();
    for (plugin_id, rel_name) in icon_names {
        let p = disk_icon_cache_path(cache_dir, plugin_id, rel_name);
        if let Ok(bytes) = read_local_bounded(&p, MAX_ICON_BYTES) {
            if !bytes.is_empty() {
                out.push(StoreIconPayload {
                    plugin_id: plugin_id.clone(),
                    rel_name: rel_name.clone(),
                    bytes,
                });
            }
        }
    }
    out
}

#[cfg(not(target_family = "wasm"))]
#[allow(clippy::too_many_arguments)]
fn save_disk_index_and_icons(
    cache_dir: &Path,
    cache_key: &str,
    etag: Option<String>,
    revision: Option<String>,
    origin: &str,
    base_url: &str,
    index: &StoreIndex,
    icons: &[StoreIconPayload],
    files: &TrustedFileHashes,
) {
    let mut icon_names = load_disk_index_cache(cache_dir, cache_key)
        .map(|c| c.icon_names)
        .unwrap_or_default();
    for icon in icons {
        let p = disk_icon_cache_path(cache_dir, &icon.plugin_id, &icon.rel_name);
        atomic_write_bytes(&p, &icon.bytes);
        icon_names.insert(icon.plugin_id.clone(), icon.rel_name.clone());
    }
    let cache = StoreIndexCache {
        version: 1,
        cache_key: cache_key.to_string(),
        etag,
        revision,
        origin: normalize_origin(origin),
        base_url: normalize_origin(base_url),
        index: index.clone(),
        icon_names,
        inline_icons_b64: BTreeMap::new(),
        files: files.clone(),
    };
    if let Ok(raw) = serde_json::to_vec(&cache) {
        atomic_write_bytes(&disk_index_cache_path(cache_dir), &raw);
    }
}

#[cfg(not(target_family = "wasm"))]
fn save_disk_extra_icons(cache_dir: &Path, cache_key: &str, icons: &[StoreIconPayload]) {
    if icons.is_empty() {
        return;
    }
    for icon in icons {
        let p = disk_icon_cache_path(cache_dir, &icon.plugin_id, &icon.rel_name);
        atomic_write_bytes(&p, &icon.bytes);
    }
    if let Some(mut cache) = load_disk_index_cache(cache_dir, cache_key) {
        for icon in icons {
            cache
                .icon_names
                .insert(icon.plugin_id.clone(), icon.rel_name.clone());
        }
        if let Ok(raw) = serde_json::to_vec(&cache) {
            atomic_write_bytes(&disk_index_cache_path(cache_dir), &raw);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn notify_wake(wake: &Option<bern::wake::Waker>) {
    if let Some(w) = wake {
        w.wake();
    }
    native_bridge::wake_ui();
}

#[cfg(not(target_family = "wasm"))]
struct MissingIconJob {
    plugin_id: String,
    rel_name: String,
    candidates: Vec<String>,
    expected_sha256: Option<String>,
}

#[cfg(not(target_family = "wasm"))]
fn collect_missing_icon_jobs(
    listings: &[StoreListing],
    have_icons: &[StoreIconPayload],
    base_url: &str,
    trusted_files: &TrustedFileHashes,
) -> Vec<MissingIconJob> {
    let have_ids: std::collections::HashSet<&str> =
        have_icons.iter().map(|i| i.plugin_id.as_str()).collect();
    let mut jobs = Vec::new();
    for item in listings {
        if have_ids.contains(item.id.as_str()) {
            continue;
        }
        let Some(ref icon_rel) = item.icon else {
            continue;
        };
        let rel = if item.path.is_empty() {
            icon_rel.clone()
        } else {
            format!("{}/{}", item.path.trim_end_matches('/'), icon_rel)
        };
        let Some(icon_url) = resolve_relative_url(base_url, &rel) else {
            continue;
        };
        let expected_sha256 = resolve_effective_sha256("", &rel, &icon_url, trusted_files);
        let candidates = mirror_candidates_for_package(&icon_url, expected_sha256.is_some());
        jobs.push(MissingIconJob {
            plugin_id: item.id.clone(),
            rel_name: icon_rel.clone(),
            candidates,
            expected_sha256,
        });
    }
    jobs
}

#[cfg(not(target_family = "wasm"))]
fn fetch_icons_concurrently(jobs: Vec<MissingIconJob>) -> Vec<StoreIconPayload> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    if jobs.is_empty() {
        return Vec::new();
    }
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<StoreIconPayload>> = Mutex::new(Vec::new());
    let worker_count = jobs.len().min(ICON_FETCH_CONCURRENCY);

    std::thread::scope(|s| {
        for _ in 0..worker_count {
            let jobs_ref = &jobs;
            let next_ref = &next;
            let res_ref = &results;
            s.spawn(move || {
                loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs_ref.get(idx) else {
                        break;
                    };
                    let expected_sha = job.expected_sha256.as_deref();
                    if let Ok(bytes) =
                        fetch_candidates_with_fallback(&job.candidates, 6, MAX_ICON_BYTES, |b| {
                            if b.is_empty() {
                                return Err("图标为空".to_string());
                            }
                            if mirror::looks_like_html(b) {
                                return Err("图标响应为 HTML 页面".to_string());
                            }
                            if let Some(expected) = expected_sha {
                                mirror::verify_sha256(b, expected)?;
                            }
                            Ok(())
                        })
                    {
                        if let Ok(mut guard) = res_ref.lock() {
                            guard.push(StoreIconPayload {
                                plugin_id: job.plugin_id.clone(),
                                rel_name: job.rel_name.clone(),
                                bytes,
                            });
                        }
                    }
                }
            });
        }
    });

    results.into_inner().unwrap_or_default()
}

#[cfg(not(target_family = "wasm"))]
#[allow(clippy::too_many_arguments)]
fn run_native_store_refresh(
    origins_override: Option<Vec<StoreOrigin>>,
    env_index_override: Option<String>,
    cache_dir: Option<PathBuf>,
    cache_key: String,
    if_none_match: Option<String>,
    has_cached_listings: bool,
    pubkey_hex: String,
    silent: bool,
    tx: Sender<StoreJobEvent>,
    wake: Option<bern::wake::Waker>,
) {
    // 1. Handle local file path override (used by local integration tests and offline bundles).
    if let Some(ref custom_url) = env_index_override {
        if let Some(local_path) = local_path_from_url_or_path(custom_url) {
            let base_url = base_url_from_index(custom_url);
            match read_local_bounded(&local_path, MAX_INDEX_BYTES).and_then(|raw| {
                let index: StoreIndex = serde_json::from_slice(&raw)
                    .map_err(|e| format!("解析插件商店索引失败: {e}"))?;
                let mut icons = Vec::new();
                for item in &index.plugins {
                    let Some(ref icon_rel) = item.icon else {
                        continue;
                    };
                    let rel = if item.path.is_empty() {
                        icon_rel.clone()
                    } else {
                        format!("{}/{}", item.path.trim_end_matches('/'), icon_rel)
                    };
                    if let Some(icon_url) = resolve_relative_url(&base_url, &rel) {
                        if let Some(lp) = local_path_from_url_or_path(&icon_url) {
                            if let Ok(bytes) = read_local_bounded(&lp, MAX_ICON_BYTES) {
                                icons.push(StoreIconPayload {
                                    plugin_id: item.id.clone(),
                                    rel_name: icon_rel.clone(),
                                    bytes,
                                });
                            }
                        }
                    }
                }
                Ok((index.plugins, icons))
            }) {
                Ok((listings, icons)) => {
                    let _ = tx.send(StoreJobEvent::IndexLoaded {
                        listings,
                        base_url,
                        icons,
                        trusted_files: TrustedFileHashes::new(),
                        etag: None,
                        revision: None,
                        icons_pending: false,
                    });
                }
                Err(error) => {
                    let _ = tx.send(StoreJobEvent::IndexFailed { error, silent });
                }
            }
            notify_wake(&wake);
            return;
        }
    }

    // 2. Delegate multi-origin bootstrap / fallback / Ed25519 / 304 fetching to `UreqMirrorClient`.
    let mut spec = mirror_spec();
    spec.verifying_key_hex = pubkey_hex;

    let (origins, explicit_single_url) = if let Some(custom_origins) = origins_override {
        (custom_origins, None)
    } else if let Some(ref custom_url) = env_index_override {
        if is_official_default_index(custom_url) {
            (default_desktop_origins(), None)
        } else {
            if custom_url.len() >= 7 && custom_url[..7].eq_ignore_ascii_case("http://") {
                let custom_base = base_url_from_index(custom_url);
                if !custom_base.is_empty() {
                    spec.jp_mirror_root = Some(custom_base);
                }
            }
            (Vec::new(), Some(custom_url.clone()))
        }
    } else {
        (default_desktop_origins(), None)
    };

    let client = mirror::UreqMirrorClient::with_agent(spec, shared_http_agent().clone());
    let cached_etag = if has_cached_listings {
        if_none_match.as_deref()
    } else {
        None
    };

    let fetch_res = if let Some(ref custom_url) = explicit_single_url {
        client.fetch_url_with_fallback(Some(custom_url), &[], cached_etag)
    } else {
        client.fetch_index(&origins, cached_etag)
    };

    match fetch_res {
        Ok(mirror::IndexFetchResult::NotModified { base_url, .. }) => {
            let _ = tx.send(StoreJobEvent::IndexNotModified { base_url });
            notify_wake(&wake);
        }
        Ok(mirror::IndexFetchResult::Loaded(loaded)) => {
            let parsed_val: Result<serde_json::Value, _> = serde_json::from_str(&loaded.index_json);
            if !matches!(
                parsed_val,
                Ok(ref v) if v.get("plugins").is_some_and(|p| p.is_array())
            ) {
                let _ = tx.send(StoreJobEvent::IndexFailed {
                    error: format!("{}: 索引缺少 plugins 数组", loaded.base_url),
                    silent,
                });
                notify_wake(&wake);
                return;
            }
            let index: StoreIndex = match serde_json::from_str(&loaded.index_json) {
                Ok(idx) => idx,
                Err(e) => {
                    let _ = tx.send(StoreJobEvent::IndexFailed {
                        error: format!("{}: 解析插件商店索引失败: {e}", loaded.base_url),
                        silent,
                    });
                    notify_wake(&wake);
                    return;
                }
            };

            let base_url = normalize_origin(&loaded.base_url);
            let trusted_files = loaded.files;

            let icons = if loaded.from_bootstrap {
                let decoded = decode_bootstrap_icons_map(&index.plugins, &loaded.icons);
                if let Some(ref dir) = cache_dir {
                    save_disk_index_and_icons(
                        dir,
                        &cache_key,
                        loaded.etag.clone(),
                        loaded.revision.clone(),
                        &base_url,
                        &base_url,
                        &index,
                        &decoded,
                        &trusted_files,
                    );
                }
                decoded
            } else {
                // Reuse any icons already cached on disk so listings render immediately with icons.
                let cached_icons = cache_dir
                    .as_deref()
                    .and_then(|dir| load_disk_index_cache(dir, &cache_key))
                    .map(|c| load_disk_cached_icons(cache_dir.as_deref().unwrap(), &c.icon_names))
                    .unwrap_or_default();
                if let Some(ref dir) = cache_dir {
                    save_disk_index_and_icons(
                        dir,
                        &cache_key,
                        loaded.etag.clone(),
                        loaded.revision.clone(),
                        &base_url,
                        &base_url,
                        &index,
                        &[],
                        &trusted_files,
                    );
                }
                cached_icons
            };

            let missing_jobs =
                collect_missing_icon_jobs(&index.plugins, &icons, &base_url, &trusted_files);
            let icons_pending = !missing_jobs.is_empty();

            // Emit catalog immediately without blocking on missing icon downloads.
            let _ = tx.send(StoreJobEvent::IndexLoaded {
                listings: index.plugins,
                base_url,
                icons,
                trusted_files,
                etag: loaded.etag,
                revision: loaded.revision,
                icons_pending,
            });
            notify_wake(&wake);

            if icons_pending {
                let extra_icons = fetch_icons_concurrently(missing_jobs);
                if !extra_icons.is_empty() {
                    if let Some(ref dir) = cache_dir {
                        save_disk_extra_icons(dir, &cache_key, &extra_icons);
                    }
                    let _ = tx.send(StoreJobEvent::IconsLoaded { icons: extra_icons });
                    notify_wake(&wake);
                }
            }
        }
        Err(err) => {
            let _ = tx.send(StoreJobEvent::IndexFailed { error: err, silent });
            notify_wake(&wake);
        }
    }
}

// ---------------------------------------------------------------------------
// Web (WASM) async bootstrap / fallback chain with Ed25519 + 304 + localStorage cache
// ---------------------------------------------------------------------------

#[cfg(target_family = "wasm")]
#[allow(clippy::too_many_arguments)]
fn wasm_save_store_cache(
    cache_key: &str,
    etag: Option<String>,
    revision: Option<String>,
    origin: &str,
    base_url: &str,
    index: &StoreIndex,
    icons: &[StoreIconPayload],
    files: &TrustedFileHashes,
) {
    let mut icon_names = BTreeMap::new();
    let mut inline_icons_b64 = BTreeMap::new();
    for icon in icons {
        icon_names.insert(icon.plugin_id.clone(), icon.rel_name.clone());
        // Keep localStorage payload compact: only inline icons <= 64 KiB each.
        if icon.bytes.len() <= 64 * 1024 {
            inline_icons_b64.insert(
                icon.plugin_id.clone(),
                base64::engine::general_purpose::STANDARD.encode(&icon.bytes),
            );
        }
    }
    let cache = StoreIndexCache {
        version: 1,
        cache_key: cache_key.to_string(),
        etag,
        revision,
        origin: normalize_origin(origin),
        base_url: normalize_origin(base_url),
        index: index.clone(),
        icon_names,
        inline_icons_b64,
        files: files.clone(),
    };
    if let Ok(json) = serde_json::to_string(&cache) {
        crate::web_plugin_bridge::store_cache_set(&json);
    }
}

#[cfg(target_family = "wasm")]
#[allow(clippy::too_many_arguments)]
fn wasm_fetch_origins_chain(
    idx: usize,
    origins: Vec<StoreOrigin>,
    if_none_match: Option<String>,
    has_cached_listings: bool,
    cache_key: String,
    pubkey_hex: String,
    silent: bool,
    mut errors: Vec<String>,
    tx: Sender<StoreJobEvent>,
    wake: Option<bern::wake::Waker>,
) {
    if idx >= origins.len() {
        let summary = format!(
            "所有下载节点均失败（共尝试 {} 个）: {}",
            origins.len(),
            errors
                .last()
                .cloned()
                .unwrap_or_else(|| "网络不可用".to_string())
        );
        let _ = tx.send(StoreJobEvent::IndexFailed {
            error: summary,
            silent,
        });
        if let Some(w) = wake {
            w.wake();
        }
        native_bridge::wake_ui();
        return;
    }

    let origin = origins[idx].clone();
    let use_bootstrap = origin.supports_bootstrap;
    let url = if use_bootstrap {
        format!("{}v1/bootstrap.json", origin.base_url)
    } else {
        format!("{}plugins.json", origin.base_url)
    };
    let max_bytes = if use_bootstrap {
        MAX_BOOTSTRAP_BYTES
    } else {
        MAX_INDEX_BYTES
    };
    let timeout_ms = if use_bootstrap { 8_000 } else { 10_000 };

    let url_clone = url.clone();
    let if_none_match_clone = if_none_match.clone();
    crate::web_plugin_bridge::fetch_one_with_meta(
        &url,
        if_none_match.as_deref(),
        max_bytes,
        timeout_ms,
        move |res| match res {
            Ok(resp) if resp.status == 304 && has_cached_listings => {
                record_preferred_origin(&origin.base_url);
                let _ = tx.send(StoreJobEvent::IndexNotModified {
                    base_url: origin.base_url,
                });
                if let Some(w) = wake {
                    w.wake();
                }
                native_bridge::wake_ui();
            }
            Ok(resp) => {
                let raw = resp.bytes.unwrap_or_default();
                if let Err(sec_err) = verify_index_response_security(
                    &url_clone,
                    &raw,
                    resp.signature.as_deref(),
                    &pubkey_hex,
                ) {
                    errors.push(format!("{url_clone}: {sec_err}"));
                    wasm_fetch_origins_chain(
                        idx + 1,
                        origins,
                        if_none_match_clone,
                        has_cached_listings,
                        cache_key,
                        pubkey_hex,
                        silent,
                        errors,
                        tx,
                        wake,
                    );
                    return;
                }

                let parsed: Result<
                    (
                        StoreIndex,
                        Vec<StoreIconPayload>,
                        TrustedFileHashes,
                        Option<String>,
                    ),
                    String,
                > = if use_bootstrap {
                    serde_json::from_slice::<StoreBootstrapPayload>(&raw)
                        .map_err(|e| format!("解析 bootstrap JSON 失败: {e}"))
                        .and_then(|p| {
                            if let Some(ref payload_app) = p.app {
                                let trimmed = payload_app.trim();
                                if !trimmed.is_empty() && trimmed != MISARIN_APP_ID {
                                    return Err(format!(
                                        "bootstrap app 字段不匹配: 期望 '{MISARIN_APP_ID}'，实际 '{trimmed}'"
                                    ));
                                }
                            }
                            let icons = decode_bootstrap_icons_map(&p.index.plugins, &p.icons);
                            let trusted_files = TrustedFileHashes::from_map(p.files);
                            let rev = resp.revision.clone().or_else(|| {
                                let r = p.revision.trim();
                                (!r.is_empty()).then(|| r.to_string())
                            });
                            Ok((p.index, icons, trusted_files, rev))
                        })
                } else {
                    let parsed_val: Result<serde_json::Value, _> = serde_json::from_slice(&raw);
                    if !matches!(
                        parsed_val,
                        Ok(ref v) if v.get("plugins").is_some_and(|p| p.is_array())
                    ) {
                        Err("插件商店索引格式无效".to_string())
                    } else {
                        serde_json::from_slice::<StoreIndex>(&raw)
                            .map(|idx| {
                                (
                                    idx,
                                    Vec::new(),
                                    TrustedFileHashes::new(),
                                    resp.revision.clone(),
                                )
                            })
                            .map_err(|e| format!("解析插件商店索引失败: {e}"))
                    }
                };

                match parsed {
                    Ok((index, icons, trusted_files, revision)) => {
                        record_preferred_origin(&origin.base_url);
                        wasm_save_store_cache(
                            &cache_key,
                            resp.etag.clone(),
                            revision.clone(),
                            &origin.base_url,
                            &origin.base_url,
                            &index,
                            &icons,
                            &trusted_files,
                        );

                        let have_ids: std::collections::HashSet<&str> =
                            icons.iter().map(|i| i.plugin_id.as_str()).collect();
                        let official_base = base_url_from_index(DEFAULT_STORE_INDEX_URL);
                        let mut icon_jobs: Vec<(String, String, Vec<String>)> = Vec::new();
                        let mut icon_expected_sha: HashMap<String, String> = HashMap::new();
                        for item in &index.plugins {
                            if have_ids.contains(item.id.as_str()) {
                                continue;
                            }
                            let Some(ref icon_rel) = item.icon else {
                                continue;
                            };
                            let rel = if item.path.is_empty() {
                                icon_rel.clone()
                            } else {
                                format!("{}/{}", item.path.trim_end_matches('/'), icon_rel)
                            };
                            if let Some(sha) = trusted_files.lookup_sha256(&rel) {
                                icon_expected_sha.insert(item.id.clone(), sha.to_ascii_lowercase());
                            }
                            let mut urls = Vec::new();
                            if let Some(primary) = resolve_relative_url(&origin.base_url, &rel) {
                                for u in mirror_candidates(&primary) {
                                    if !u.starts_with("http://") && !urls.contains(&u) {
                                        urls.push(u);
                                    }
                                }
                            }
                            if let Some(official) = resolve_relative_url(&official_base, &rel) {
                                for u in mirror_candidates(&official) {
                                    if !u.starts_with("http://") && !urls.contains(&u) {
                                        urls.push(u);
                                    }
                                }
                            }
                            if !urls.is_empty() {
                                icon_jobs.push((item.id.clone(), icon_rel.clone(), urls));
                            }
                        }

                        let icons_pending = !icon_jobs.is_empty();
                        // Emit catalog immediately without blocking on missing icons!
                        let _ = tx.send(StoreJobEvent::IndexLoaded {
                            listings: index.plugins,
                            base_url: origin.base_url,
                            icons,
                            trusted_files,
                            etag: resp.etag,
                            revision,
                            icons_pending,
                        });
                        if let Some(ref w) = wake {
                            w.wake();
                        }
                        native_bridge::wake_ui();

                        if icons_pending {
                            crate::web_plugin_bridge::fetch_icons(
                                &icon_jobs,
                                MAX_ICON_BYTES,
                                8_000,
                                move |fetched| {
                                    let extra: Vec<StoreIconPayload> = fetched
                                        .into_iter()
                                        .filter(|(plugin_id, _, bytes)| {
                                            if bytes.is_empty() || mirror::looks_like_html(bytes) {
                                                return false;
                                            }
                                            if let Some(expected) = icon_expected_sha.get(plugin_id)
                                            {
                                                mirror::verify_sha256(bytes, expected).is_ok()
                                            } else {
                                                true
                                            }
                                        })
                                        .map(|(plugin_id, rel_name, bytes)| StoreIconPayload {
                                            plugin_id,
                                            rel_name,
                                            bytes,
                                        })
                                        .collect();
                                    if !extra.is_empty() {
                                        let _ =
                                            tx.send(StoreJobEvent::IconsLoaded { icons: extra });
                                        if let Some(w) = wake {
                                            w.wake();
                                        }
                                        native_bridge::wake_ui();
                                    }
                                },
                            );
                        }
                    }
                    Err(err) => {
                        errors.push(format!("{url_clone}: {err}"));
                        wasm_fetch_origins_chain(
                            idx + 1,
                            origins,
                            if_none_match_clone,
                            has_cached_listings,
                            cache_key,
                            pubkey_hex,
                            silent,
                            errors,
                            tx,
                            wake,
                        );
                    }
                }
            }
            Err(err) => {
                errors.push(format!("{url_clone}: {err}"));
                wasm_fetch_origins_chain(
                    idx + 1,
                    origins,
                    if_none_match_clone,
                    has_cached_listings,
                    cache_key,
                    pubkey_hex,
                    silent,
                    errors,
                    tx,
                    wake,
                );
            }
        },
    );
}

/// Validate downloaded package bytes against magic header expectations and optional SHA-256.
pub fn validate_package_bytes(bytes: &[u8], listing: &StoreListing) -> Result<(), String> {
    validate_package_bytes_with_sha256(bytes, listing, None)
}

/// Validate downloaded package bytes against magic header expectations and an optional fallback
/// trusted SHA-256 digest (e.g. from a signed `/v1/bootstrap.json` `files` table).
pub fn validate_package_bytes_with_sha256(
    bytes: &[u8],
    listing: &StoreListing,
    fallback_sha256: Option<&str>,
) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("下载的安装包为空".to_string());
    }
    if mirror::looks_like_html(bytes) {
        return Err("返回了非预期 HTML 页面，已拦截安装".to_string());
    }

    let pkg_lower = listing.package.trim().to_ascii_lowercase();
    let kind_lower = listing.kind.trim().to_ascii_lowercase();

    let trimmed_bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    if pkg_lower.ends_with(".mrb") || kind_lower == "brush_mrb" {
        let is_zip = bytes.len() >= 4 && &bytes[..2] == b"PK";
        let is_mrb_text = trimmed_bom.starts_with(b"MRB-TEXT");
        if !is_zip && !is_mrb_text {
            return Err("不是有效的 .mrb 笔刷文件".to_string());
        }
    } else if pkg_lower.ends_with(".kpp") || kind_lower == "brush_kpp" {
        if bytes.len() < 8 || &bytes[..4] != b"\x89PNG" {
            return Err("不是有效的 .kpp 笔刷文件".to_string());
        }
    } else if pkg_lower.ends_with(".myb") || kind_lower == "brush_myb" {
        let first_non_ws = trimmed_bom
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace());
        if first_non_ws != Some(b'{') {
            return Err("不是有效的 MyPaint .myb 笔刷文件".to_string());
        }
    } else if pkg_lower.ends_with(".gpl") || kind_lower == "palette_gpl" {
        let head = String::from_utf8_lossy(&trimmed_bom[..trimmed_bom.len().min(64)]);
        if !head
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("gimp palette")
        {
            return Err("不是有效的 GIMP .gpl 调色板文件".to_string());
        }
    } else if pkg_lower.ends_with(".ase")
        || pkg_lower.ends_with(".aseprite")
        || kind_lower == "palette_ase"
    {
        if bytes.len() < 128 || u16::from_le_bytes([bytes[4], bytes[5]]) != 0xA5E0 {
            return Err("不是有效的 Aseprite .ase 调色板文件".to_string());
        }
    } else if kind_lower == "palette_json"
        || (pkg_lower.ends_with(".json") && listing.is_palette_package())
    {
        let first_non_ws = trimmed_bom
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace());
        if first_non_ws != Some(b'{') {
            return Err("不是有效的 JSON 调色板文件".to_string());
        }
    } else if bytes.len() < 4 || &bytes[..2] != b"PK" {
        return Err("不是有效的 .msr / .bundle 插件包".to_string());
    }

    let expected_sha = {
        let direct = listing.sha256.trim();
        if !direct.is_empty() {
            Some(direct)
        } else {
            fallback_sha256.map(str::trim).filter(|s| !s.is_empty())
        }
    };
    if let Some(expected) = expected_sha {
        mirror::verify_sha256(bytes, expected).map_err(|_| {
            let actual = sha256_hex(bytes);
            format!(
                "SHA-256 校验失败 (期望 {}，实际 {actual})",
                expected.to_ascii_lowercase()
            )
        })?;
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn fetch_verified_package(
    package_url: &str,
    listing: &StoreListing,
    trusted_sha256: Option<&str>,
) -> Result<Vec<u8>, String> {
    if let Some(local) = local_path_from_url_or_path(package_url) {
        let bytes = read_local_bounded(&local, MAX_PACKAGE_BYTES)?;
        validate_package_bytes_with_sha256(&bytes, listing, trusted_sha256)?;
        return Ok(bytes);
    }
    let has_sha256 = !listing.sha256.trim().is_empty() || trusted_sha256.is_some();
    let candidates = mirror_candidates_for_package(package_url, has_sha256);
    fetch_candidates_with_fallback(&candidates, 120, MAX_PACKAGE_BYTES, |bytes| {
        validate_package_bytes_with_sha256(bytes, listing, trusted_sha256)
    })
}

/// Upload a packaged brush pack JSON payload (with base64 `.msr` bytes) to an HTTP/HTTPS endpoint.
#[cfg(not(target_family = "wasm"))]
pub fn post_brush_pack_upload(url: &str, payload: &serde_json::Value) -> Result<String, String> {
    let agent = shared_http_agent();
    let body = serde_json::to_vec(payload).map_err(|e| format!("序列化上传载荷失败: {e}"))?;
    let mut response = agent
        .post(url)
        .header(
            "User-Agent",
            concat!("MisaRin2/", env!("CARGO_PKG_VERSION")),
        )
        .header("Content-Type", "application/json")
        .config()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .http_status_as_error(false)
        .https_only(false)
        .build()
        .send(body.as_slice())
        .map_err(|e| format!("上传请求失败: {e}"))?;
    let status = response.status().as_u16();
    let resp_text = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(format!("上传接口返回 HTTP {status}: {}", resp_text.trim()));
    }
    Ok(resp_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use ed25519_dalek::{Signer, SigningKey};
    use std::sync::Mutex;

    static TEST_ORIGIN_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn mirror_candidates_prioritize_cn_jp_and_sticky_origin() {
        let _guard = TEST_ORIGIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_preferred_origin(None);
        let official =
            "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json";
        let cands = mirror_candidates(official);
        assert_eq!(cands.len(), 7);
        assert_eq!(cands[0], format!("{CN_MIRROR_ORIGIN}plugins.json"));
        assert_eq!(cands[1], format!("{JP_MIRROR_ORIGIN}plugins.json"));
        assert_eq!(cands[2], format!("{JSDELIVR_ORIGIN}plugins.json"));
        assert_eq!(cands[3], format!("{GITHUB_RAW_ORIGIN}plugins.json"));
        assert_eq!(cands[4], format!("{GHFAST_ORIGIN}plugins.json"));
        assert_eq!(
            cands[5],
            "https://gh-proxy.com/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json"
        );
        assert_eq!(
            cands[6],
            "https://ghproxy.net/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json"
        );

        // Sticky healthy origin moves to position 0
        set_preferred_origin(Some(JP_MIRROR_ORIGIN.to_string()));
        let sticky_cands = mirror_candidates(official);
        assert_eq!(sticky_cands[0], format!("{JP_MIRROR_ORIGIN}plugins.json"));
        assert_eq!(sticky_cands[1], format!("{CN_MIRROR_ORIGIN}plugins.json"));
        set_preferred_origin(None);

        // Web origins exclude plaintext HTTP and prioritize JP HTTPS multi-tenant origin
        let web = default_web_origins(Some("https://app.example.com/plugin-store/"));
        assert!(web.iter().all(|o| !o.base_url.starts_with("http://")));
        assert_eq!(web[0].base_url, JP_MIRROR_ORIGIN);
        assert_eq!(web[1].base_url, "https://app.example.com/plugin-store/");

        let custom = "https://example.com/plugins.json";
        assert_eq!(mirror_candidates(custom), vec![custom.to_string()]);

        let traversal =
            "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/../secret";
        assert!(!is_mirror_eligible(traversal));
        assert_eq!(mirror_candidates(traversal), vec![traversal.to_string()]);
    }

    #[test]
    fn ed25519_signature_verification_and_http_policy() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk_hex: String = sk
            .verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let body = br#"{"version":1,"plugins":[]}"#;
        let sig = sk.sign(body);
        let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

        // Plaintext HTTP: missing signature -> rejected
        assert!(
            verify_index_response_security(
                "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
                body,
                None,
                &pk_hex
            )
            .is_err()
        );

        // Plaintext HTTP: invalid signature -> rejected
        assert!(
            verify_index_response_security(
                "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
                body,
                Some("AAAA"),
                &pk_hex
            )
            .is_err()
        );

        // Plaintext HTTP: tampered body -> rejected
        assert!(
            verify_index_response_security(
                "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
                br#"{"version":1,"plugins":[{"id":"evil"}]}"#,
                Some(&sig_b64),
                &pk_hex
            )
            .is_err()
        );

        // Plaintext HTTP: valid signature -> accepted
        assert!(
            verify_index_response_security(
                "http://43.142.85.190/plugins/misarin2/v1/bootstrap.json",
                body,
                Some(&sig_b64),
                &pk_hex
            )
            .is_ok()
        );

        // HTTPS: no signature header (e.g. jsDelivr/GitHub) -> accepted
        assert!(
            verify_index_response_security(
                "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/plugins.json",
                body,
                None,
                &pk_hex
            )
            .is_ok()
        );

        // HTTPS: bad signature header -> rejected
        assert!(
            verify_index_response_security(
                "https://plugins.aimes-soft.com/misarin2/v1/bootstrap.json",
                body,
                Some("AAAA"),
                &pk_hex
            )
            .is_err()
        );
    }

    #[test]
    fn trusted_files_table_supplies_sha256_for_packages_and_icons() {
        let _guard = TEST_ORIGIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_preferred_origin(None);
        let payload = b"PK\x03\x04fake-msr-zip-bytes";
        let digest = sha256_hex(payload);

        let mut files_map = BTreeMap::new();
        files_map.insert(
            "dist/demo.msr".to_string(),
            BootstrapFileEntry {
                size: payload.len() as u64,
                sha256: digest.clone(),
            },
        );
        let trusted = TrustedFileHashes::from_map(files_map);

        let pkg_url = format!("{CN_MIRROR_ORIGIN}dist/demo.msr");
        let resolved = resolve_effective_sha256("", "dist/demo.msr", &pkg_url, &trusted);
        assert_eq!(resolved.as_deref(), Some(digest.as_str()));

        let listing: StoreListing = serde_json::from_value(serde_json::json!({
            "id": "demo",
            "title": "Demo",
            "version": "1.0.0",
            "package": "dist/demo.msr"
        }))
        .unwrap();
        assert!(listing.sha256.is_empty());

        // With trusted SHA-256 fallback, CN HTTP is allowed and hash is enforced
        let cands = mirror_candidates_for_package(&pkg_url, resolved.is_some());
        assert_eq!(cands[0], pkg_url);
        validate_package_bytes_with_sha256(payload, &listing, resolved.as_deref()).unwrap();
        assert!(
            validate_package_bytes_with_sha256(
                b"PK\x03\x04tampered-bytes",
                &listing,
                resolved.as_deref()
            )
            .is_err()
        );
    }

    #[test]
    fn package_candidates_skip_plaintext_http_when_sha256_missing() {
        let _guard = TEST_ORIGIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_preferred_origin(None);
        let pkg_url = format!("{CN_MIRROR_ORIGIN}dist/demo.msr");
        let with_sha = mirror_candidates_for_package(&pkg_url, true);
        assert!(with_sha[0].starts_with("http://43.142.85.190/plugins/misarin2/"));

        let without_sha = mirror_candidates_for_package(&pkg_url, false);
        assert!(without_sha.iter().all(|u| u.starts_with("https://")));
        assert_eq!(without_sha[0], format!("{JP_MIRROR_ORIGIN}dist/demo.msr"));
    }

    #[test]
    fn semver_comparisons_work() {
        assert!(host_meets_min_version("0.5.0", "0.5.0"));
        assert!(host_meets_min_version("0.6.0", "0.5.0"));
        assert!(!host_meets_min_version("0.4.9", "0.5.0"));
        assert!(is_newer_version("1.1.0", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
    }

    #[test]
    fn store_listing_i18n_resolves_five_locales_and_fallback_chain() {
        let json = serde_json::json!({
            "id": "demo-pack",
            "title": "默认标题",
            "description": "默认说明",
            "version": "1.0.0",
            "readme": "README.md",
            "brush_i18n": "brush_lang.json",
            "menus": [{"id": "open", "label": "打开"}],
            "media": [{"src": "media/demo.gif", "kind": "gif", "caption": "默认图注"}],
            "i18n": {
                "zh-Hans": {
                    "title": "简体标题",
                    "description": "简体说明",
                    "readme": "README.md",
                    "menus": {"open": "打开面板"},
                    "media": {"media/demo.gif": "简体动图"}
                },
                "zh-Hant": {
                    "title": "繁體標題"
                },
                "en": {
                    "title": "English Title",
                    "description": "English Desc",
                    "readme": "README.en.md",
                    "menus": {"open": "Open Panel"},
                    "media": {"media/demo.gif": "English GIF"}
                },
                "ja": {
                    "title": "日本語タイトル",
                    "readme": "README.ja.md"
                }
            }
        });
        let listing: StoreListing = serde_json::from_value(json).expect("parse store listing");
        assert_eq!(listing.brush_i18n.as_deref(), Some("brush_lang.json"));

        // Exact matches
        assert_eq!(listing.localized_title("zh-Hans"), "简体标题");
        assert_eq!(listing.localized_title("zh_CN"), "简体标题");
        assert_eq!(listing.localized_title("en-US"), "English Title");
        assert_eq!(listing.localized_description("en"), "English Desc");
        assert_eq!(listing.localized_readme("en"), Some("README.en.md"));
        assert_eq!(
            listing.localized_menu_label("open", "打开", "en"),
            "Open Panel"
        );
        assert_eq!(
            listing.localized_media_caption("media/demo.gif", "默认图注", "en"),
            "English GIF"
        );

        // zh-Hant -> zh-Hans fallback for missing fields
        assert_eq!(listing.localized_title("zh-TW"), "繁體標題");
        assert_eq!(listing.localized_description("zh-Hant"), "简体说明");
        assert_eq!(
            listing.localized_menu_label("open", "打开", "zh-Hant"),
            "打开面板"
        );

        // ja partial & ko missing -> fallback to en
        assert_eq!(listing.localized_title("ja"), "日本語タイトル");
        assert_eq!(listing.localized_readme("ja"), Some("README.ja.md"));
        assert_eq!(listing.localized_description("ja"), "English Desc");
        assert_eq!(listing.localized_title("ko"), "English Title");
        assert_eq!(listing.localized_readme("ko"), Some("README.en.md"));
        assert_eq!(
            listing.localized_media_caption("media/demo.gif", "默认图注", "ko"),
            "English GIF"
        );
    }

    #[test]
    fn summarize_candidate_failures_preserves_all_nodes() {
        let errors = vec![
            (
                "http://43.142.85.190/misarin-plugins/v1/dist/demo.msr".to_string(),
                "读取响应失败: timed out".to_string(),
            ),
            (
                "https://plugins.aimes-soft.com/v1/dist/demo.msr".to_string(),
                "HTTP 504".to_string(),
            ),
            (
                "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/dist/demo.msr"
                    .to_string(),
                "HTTP 403".to_string(),
            ),
            (
                "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/dist/demo.msr"
                    .to_string(),
                "请求失败: connection reset".to_string(),
            ),
            (
                "https://ghfast.top/https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/dist/demo.msr"
                    .to_string(),
                "HTTP 502".to_string(),
            ),
        ];
        let msg = summarize_candidate_failures(errors.len(), &errors);
        assert!(msg.contains("共尝试 5 个"), "msg={msg}");
        assert!(
            msg.contains("43.142.85.190: 读取响应失败: timed out"),
            "msg={msg}"
        );
        assert!(
            msg.contains("plugins.aimes-soft.com: HTTP 504"),
            "msg={msg}"
        );
        assert!(msg.contains("cdn.jsdelivr.net: HTTP 403"), "msg={msg}");
        assert!(
            msg.contains("raw.githubusercontent.com: 请求失败: connection reset"),
            "msg={msg}"
        );
        assert!(msg.contains("ghfast.top: HTTP 502"), "msg={msg}");
        assert_eq!(
            msg.matches('；').count(),
            4,
            "5 个节点应以 4 个中文分号拼接: {msg}"
        );
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn proxy_env_prefers_http_proxy_over_socks_all_proxy() {
        let proxy = proxy_from_env_vars(|name| match name {
            "http_proxy" | "https_proxy" => Some("http://127.0.0.1:7890".to_string()),
            "all_proxy" => Some("socks5h://127.0.0.1:7890".to_string()),
            _ => None,
        })
        .expect("should select HTTP proxy");
        assert_eq!(proxy.protocol(), ureq::ProxyProtocol::Http);
        assert_eq!(proxy.host(), "127.0.0.1");
        assert_eq!(proxy.port(), 7890);
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn proxy_env_preserves_socks5h_vs_socks5_dns_resolution() {
        let socks5h = proxy_from_env_vars(|name| match name {
            "all_proxy" => Some("socks5h://user:pass@127.0.0.1:7891".to_string()),
            _ => None,
        })
        .expect("should parse socks5h proxy");
        assert_eq!(socks5h.protocol(), ureq::ProxyProtocol::Socks5h);
        assert!(!socks5h.resolve_target());
        assert_eq!(socks5h.host(), "127.0.0.1");
        assert_eq!(socks5h.port(), 7891);
        assert_eq!(socks5h.username(), Some("user"));
        assert_eq!(socks5h.password(), Some("pass"));

        let socks5h_upper = proxy_from_env_vars(|name| match name {
            "ALL_PROXY" => Some("SOCKS5H://127.0.0.1:7891".to_string()),
            _ => None,
        })
        .expect("should parse uppercase SOCKS5H proxy");
        assert_eq!(socks5h_upper.protocol(), ureq::ProxyProtocol::Socks5h);
        assert!(!socks5h_upper.resolve_target());

        let socks5 = proxy_from_env_vars(|name| match name {
            "all_proxy" => Some("socks5://127.0.0.1:7891".to_string()),
            _ => None,
        })
        .expect("should parse socks5 proxy");
        assert_eq!(socks5.protocol(), ureq::ProxyProtocol::Socks5);
        assert!(socks5.resolve_target());
        assert_eq!(socks5.host(), "127.0.0.1");
        assert_eq!(socks5.port(), 7891);
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn proxy_env_falls_back_when_higher_priority_var_is_malformed() {
        let http_fallback = proxy_from_env_vars(|name| match name {
            "HTTPS_PROXY" => Some("://bad-url".to_string()),
            "HTTP_PROXY" => Some("http://127.0.0.1:7890".to_string()),
            "ALL_PROXY" => Some("socks5h://127.0.0.1:7891".to_string()),
            _ => None,
        })
        .expect("should fall back from malformed HTTPS_PROXY to valid HTTP_PROXY");
        assert_eq!(http_fallback.protocol(), ureq::ProxyProtocol::Http);
        assert_eq!(http_fallback.host(), "127.0.0.1");
        assert_eq!(http_fallback.port(), 7890);

        let socks_fallback = proxy_from_env_vars(|name| match name {
            "HTTPS_PROXY" => Some("://bad-url".to_string()),
            "http_proxy" => Some("not a proxy".to_string()),
            "ALL_PROXY" => Some("socks5h://127.0.0.1:7891".to_string()),
            _ => None,
        })
        .expect("should fall back from malformed HTTP(S)_PROXY to valid ALL_PROXY");
        assert_eq!(socks_fallback.protocol(), ureq::ProxyProtocol::Socks5h);
        assert!(!socks_fallback.resolve_target());
        assert_eq!(socks_fallback.port(), 7891);
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn socks5h_agent_connect_returns_error_without_missing_connector_panic() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().expect("read local addr").port();
        drop(listener);

        let proxy = build_proxy(&format!("socks5h://127.0.0.1:{port}"), None)
            .expect("build socks5h proxy for closed port");
        assert_eq!(proxy.protocol(), ureq::ProxyProtocol::Socks5h);
        assert!(!proxy.resolve_target());

        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(std::time::Duration::from_millis(500)))
            .timeout_global(Some(std::time::Duration::from_secs(2)))
            .http_status_as_error(false)
            .https_only(false)
            .proxy(Some(proxy))
            .build()
            .into();

        let err = agent
            .get("http://example.invalid/")
            .call()
            .expect_err("closed local SOCKS5H port must return connection error");
        let msg = err.to_string();
        assert!(
            !msg.contains("socks-proxy"),
            "unexpected missing socks-proxy feature error: {msg}"
        );
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn proxy_env_is_none_without_valid_proxy() {
        assert!(proxy_from_env_vars(|_| None).is_none());
        assert!(
            proxy_from_env_vars(|name| match name {
                "https_proxy" => Some("  ".to_string()),
                "http_proxy" => Some("not a proxy".to_string()),
                _ => None,
            })
            .is_none()
        );
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn proxy_env_preserves_no_proxy_bypass() {
        let proxy = proxy_from_env_vars(|name| match name {
            "https_proxy" => Some("http://127.0.0.1:7890".to_string()),
            "no_proxy" => Some("localhost, 127.0.0.1, *.local".to_string()),
            _ => None,
        })
        .expect("should select HTTP proxy with NO_PROXY entries");

        let local: ureq::http::Uri = "http://localhost:8080/".parse().unwrap();
        let lan: ureq::http::Uri = "https://studio.local/health".parse().unwrap();
        let remote: ureq::http::Uri = "https://plugins.aimes-soft.com/misarin2/v1/bootstrap.json"
            .parse()
            .unwrap();
        assert!(proxy.is_no_proxy(&local));
        assert!(proxy.is_no_proxy(&lan));
        assert!(!proxy.is_no_proxy(&remote));
    }
}
