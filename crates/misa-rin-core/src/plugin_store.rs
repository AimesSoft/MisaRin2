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

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use aimes_plugin_mirror_client as mirror;
pub use aimes_plugin_mirror_client::{
    BootstrapFileEntry, BootstrapIconEntry, BootstrapPayload, StoreOrigin, TrustedFileHashes,
};
#[cfg(target_family = "wasm")]
use base64::Engine as _;
use bern::media::MediaSource;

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


mod models;
mod origins;
mod transport;
#[cfg(target_family = "wasm")]
mod wasm_transport;
#[cfg(test)]
mod tests;

pub use models::{
    LocalizedPluginMeta, PluginMediaManifest, StoreBootstrapPayload, StoreIndex, StoreIndexCache,
    StoreListing, StoreMenuManifest, canonical_plugin_locale, parse_plugin_locale,
};
pub(crate) use models::{
    find_localized_field, find_localized_meta, lookup_media_caption_in_meta,
};
pub use origins::{
    base_url_from_index, default_desktop_origins, default_web_origins, derive_github_tree_url,
    format_size_label, host_meets_min_version, is_mirror_eligible, is_newer_version,
    mirror_candidates, mirror_candidates_for_package, mirror_spec, normalize_origin,
    ordered_origins, parse_semver, preferred_origin, resolve_effective_sha256,
    resolve_plugin_asset_url, resolve_relative_url, resolve_verifying_key_hex, resolved_index_url,
    set_preferred_origin, sha256_hex, verify_ed25519_signature, verify_index_response_security,
};
#[cfg(not(target_family = "wasm"))]
pub(crate) use origins::fetch_store_asset_bytes;
pub use transport::{validate_package_bytes, validate_package_bytes_with_sha256};
#[cfg(not(target_family = "wasm"))]
pub use transport::post_brush_pack_upload;
#[cfg(not(target_family = "wasm"))]
pub(crate) use transport::shared_http_agent;

use origins::{is_official_default_index, record_preferred_origin, resolved_index_url_override};
#[cfg(not(target_family = "wasm"))]
use transport::{
    fetch_verified_package, load_disk_cached_icons, load_disk_index_cache,
    run_native_store_refresh,
};
#[cfg(target_family = "wasm")]
use wasm_transport::wasm_fetch_origins_chain;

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

