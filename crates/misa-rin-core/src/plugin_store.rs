//! Official MisaRin2 plugin store client with GitHub China mirror fallback.
//!
//! Mirror & security design aligned with Enji / Erika:
//! - Strict URL allowlist: only official `AimesSoft/misarin2_plugin` raw URLs may use mirrors.
//! - 5-tier serial fallback: origin -> jsDelivr CDN -> gh-proxy.com -> ghfast.top -> ghproxy.net.
//! - Anti-hijack validation: reject HTML error pages, enforce size caps, validate index JSON
//!   structure, and verify `.msr` SHA-256 + ZIP integrity before installation.
//! - Uses lightweight `ureq` with OS native TLS (zero heavy rustls/aws-lc/tokio bloat).

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{self, Receiver, Sender};

use bern::media::MediaSource;
use serde::{Deserialize, Serialize};

use crate::mem_images;
use crate::native_bridge;

/// Default official plugin store index URL.
pub const DEFAULT_STORE_INDEX_URL: &str =
    "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json";

/// Official repository raw prefix allowed to fall back through China mirrors.
const OFFICIAL_RAW_PREFIX: &str =
    "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/";
const OFFICIAL_RAW_MAIN_PREFIX: &str =
    "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/";
const OFFICIAL_JSDELIVR_MAIN_PREFIX: &str =
    "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/";

const CHINA_MIRRORS: &[&str] = &[
    "https://gh-proxy.com/",
    "https://ghfast.top/",
    "https://ghproxy.net/",
];

const MAX_INDEX_BYTES: usize = 1024 * 1024; // 1 MiB
const MAX_PACKAGE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB
const MAX_ICON_BYTES: usize = 512 * 1024; // 512 KiB

#[derive(Clone, Debug, Deserialize)]
pub struct StoreIndex {
    #[serde(default = "default_index_version")]
    pub version: u32,
    #[serde(default)]
    pub plugins: Vec<StoreListing>,
}

fn default_index_version() -> u32 {
    1
}

/// Media entry (screenshot or animated GIF) declared in `pack.json` / `plugins.json`.
#[derive(Clone, Debug, Default, Deserialize)]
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
#[derive(Clone, Debug, Deserialize)]
pub struct StoreMenuManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub submenu: Option<String>,
    #[serde(default, alias = "target_menu", alias = "slot")]
    pub menu: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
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
        self.localized_i18n_readme(locale)
            .or_else(|| self.readme.as_deref().map(str::trim).filter(|s| !s.is_empty()))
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
            if self.is_brush_package() {
                "brush_pack"
            } else {
                "plugin"
            }
        } else {
            trimmed
        }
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
    },
    IndexFailed {
        error: String,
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
        let (tx, rx) = mpsc::channel();
        Self {
            listings: Vec::new(),
            base_url: base_url_from_index(&resolved_index_url()),
            loading: false,
            loaded: false,
            error: String::new(),
            installing_id: None,
            item_errors: HashMap::new(),
            icon_urls: HashMap::new(),
            tx,
            rx,
        }
    }

    pub fn has_active_jobs(&self) -> bool {
        self.loading || self.installing_id.is_some()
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
        if self.loading {
            return;
        }
        #[cfg(target_family = "wasm")]
        {
            self.loading = true;
            self.error.clear();
            let mut candidates = Vec::new();
            if let Some(same_origin) = crate::web_plugin_bridge::same_origin_store_base() {
                candidates.push(format!("{same_origin}plugins.json"));
            }
            for url in mirror_candidates(DEFAULT_STORE_INDEX_URL) {
                if !candidates.contains(&url) {
                    candidates.push(url);
                }
            }
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            crate::web_plugin_bridge::fetch_first_ok(
                &candidates,
                MAX_INDEX_BYTES,
                10_000,
                move |res| match res {
                    Err(error) => {
                        let _ = tx.send(StoreJobEvent::IndexFailed { error });
                        if let Some(w) = wake {
                            w.wake();
                        }
                        native_bridge::wake_ui();
                    }
                    Ok((raw, matched_url)) => {
                        let parsed_val: Result<serde_json::Value, _> = serde_json::from_slice(&raw);
                        let is_valid = matches!(
                            parsed_val,
                            Ok(ref v) if v.get("plugins").is_some_and(|p| p.is_array())
                        );
                        if !is_valid {
                            let _ = tx.send(StoreJobEvent::IndexFailed {
                                error: "插件商店索引格式无效".to_string(),
                            });
                            if let Some(w) = wake {
                                w.wake();
                            }
                            native_bridge::wake_ui();
                            return;
                        }
                        let index: StoreIndex = match serde_json::from_slice(&raw) {
                            Ok(idx) => idx,
                            Err(e) => {
                                let _ = tx.send(StoreJobEvent::IndexFailed {
                                    error: format!("解析插件商店索引失败: {e}"),
                                });
                                if let Some(w) = wake {
                                    w.wake();
                                }
                                native_bridge::wake_ui();
                                return;
                            }
                        };
                        let base_url = base_url_from_index(&matched_url);
                        let official_base = base_url_from_index(DEFAULT_STORE_INDEX_URL);
                        let mut icon_jobs: Vec<(String, String, Vec<String>)> = Vec::new();
                        for item in &index.plugins {
                            let Some(ref icon_rel) = item.icon else {
                                continue;
                            };
                            let rel = if item.path.is_empty() {
                                icon_rel.clone()
                            } else {
                                format!("{}/{}", item.path.trim_end_matches('/'), icon_rel)
                            };
                            let mut urls = Vec::new();
                            if let Some(primary) = resolve_relative_url(&base_url, &rel) {
                                for u in mirror_candidates(&primary) {
                                    if !urls.contains(&u) {
                                        urls.push(u);
                                    }
                                }
                            }
                            if let Some(official) = resolve_relative_url(&official_base, &rel) {
                                for u in mirror_candidates(&official) {
                                    if !urls.contains(&u) {
                                        urls.push(u);
                                    }
                                }
                            }
                            if !urls.is_empty() {
                                icon_jobs.push((item.id.clone(), icon_rel.clone(), urls));
                            }
                        }
                        let listings = index.plugins;
                        if icon_jobs.is_empty() {
                            let _ = tx.send(StoreJobEvent::IndexLoaded {
                                listings,
                                base_url,
                                icons: Vec::new(),
                            });
                            if let Some(w) = wake {
                                w.wake();
                            }
                            native_bridge::wake_ui();
                        } else {
                            crate::web_plugin_bridge::fetch_icons(
                                &icon_jobs,
                                MAX_ICON_BYTES,
                                8_000,
                                move |fetched| {
                                    let icons = fetched
                                        .into_iter()
                                        .map(|(plugin_id, rel_name, bytes)| StoreIconPayload {
                                            plugin_id,
                                            rel_name,
                                            bytes,
                                        })
                                        .collect();
                                    let _ = tx.send(StoreJobEvent::IndexLoaded {
                                        listings,
                                        base_url,
                                        icons,
                                    });
                                    if let Some(w) = wake {
                                        w.wake();
                                    }
                                    native_bridge::wake_ui();
                                },
                            );
                        }
                    }
                },
            );
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.loading = true;
            self.error.clear();
            let index_url = resolved_index_url();
            let base_url = base_url_from_index(&index_url);
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            std::thread::Builder::new()
                .name("misarin-plugin-store-index".into())
                .spawn(move || {
                    let event = match fetch_index_and_icons(&index_url, &base_url) {
                        Ok((listings, icons)) => StoreJobEvent::IndexLoaded {
                            listings,
                            base_url,
                            icons,
                        },
                        Err(error) => StoreJobEvent::IndexFailed { error },
                    };
                    let _ = tx.send(event);
                    if let Some(w) = wake {
                        w.wake();
                    }
                    native_bridge::wake_ui();
                })
                .ok();
        }
    }

    pub fn start_install(&mut self, plugin_id: &str) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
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
            let mut candidates = Vec::new();
            for u in mirror_candidates(&package_url) {
                if !candidates.contains(&u) {
                    candidates.push(u);
                }
            }
            let official_base = base_url_from_index(DEFAULT_STORE_INDEX_URL);
            if let Some(official_pkg) = resolve_relative_url(&official_base, &listing.package) {
                for u in mirror_candidates(&official_pkg) {
                    if !candidates.contains(&u) {
                        candidates.push(u);
                    }
                }
            }

            self.installing_id = Some(listing.id.clone());
            self.item_errors.remove(&listing.id);
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            crate::web_plugin_bridge::fetch_first_ok(
                &candidates,
                MAX_PACKAGE_BYTES,
                45_000,
                move |res| {
                    let event = match res {
                        Err(error) => StoreJobEvent::PackageFailed {
                            plugin_id: listing.id,
                            error,
                        },
                        Ok((bytes, _matched_url)) => {
                            match validate_package_bytes(&bytes, &listing) {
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

            self.installing_id = Some(listing.id.clone());
            self.item_errors.remove(&listing.id);
            let tx = self.tx.clone();
            let wake = bern::wake::waker();
            std::thread::Builder::new()
                .name("misarin-plugin-store-dl".into())
                .spawn(move || {
                    let event = match fetch_verified_package(&package_url, &listing) {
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

pub fn resolved_index_url() -> String {
    std::env::var("MISARIN_PLUGIN_INDEX")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_STORE_INDEX_URL.to_string())
}

pub fn base_url_from_index(index_url: &str) -> String {
    if let Some((base, _)) = index_url.rsplit_once('/') {
        format!("{base}/")
    } else if let Some((base, _)) = index_url.rsplit_once('\\') {
        format!("{base}/")
    } else {
        String::new()
    }
}

/// Derive a browsable GitHub `tree/<branch>/<plugin_path>` URL from a raw GitHub base URL
/// (e.g. `https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/`).
pub fn derive_github_tree_url(base_url: &str, plugin_path: &str) -> Option<String> {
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
        Some(format!("https://github.com/{owner}/{repo}/tree/{branch}/{clean_path}"))
    }
}

/// Resolve an asset path relative to a plugin's directory inside the store repo (or an absolute `https://` URL).
pub fn resolve_plugin_asset_url(base_url: &str, plugin_path: &str, rel_or_url: &str) -> Option<String> {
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
fn local_path_from_url_or_path(raw: &str) -> Option<std::path::PathBuf> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://") {
        return Some(std::path::PathBuf::from(rest));
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return None;
    }
    let p = std::path::Path::new(trimmed);
    if p.is_absolute() {
        Some(p.to_path_buf())
    } else {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
fn read_local_bounded(path: &std::path::Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("无法读取本地文件 {}: {e}", path.display()))?;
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
    fetch_with_fallback(url, timeout_secs, max_bytes, |bytes| {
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
    Some(format!("{base_url}{clean}"))
}

/// Strictly validate whether a URL is an official `AimesSoft/misarin2_plugin` raw URL
/// eligible to use the China mirror fallback chain.
pub fn is_mirror_eligible(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(OFFICIAL_RAW_PREFIX) else {
        return false;
    };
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

/// Build the ordered candidate URL list for a given asset URL.
/// Non-official URLs never use third-party mirrors.
pub fn mirror_candidates(url: &str) -> Vec<String> {
    let mut out = vec![url.to_string()];
    if !is_mirror_eligible(url) {
        return out;
    }
    if let Some(rest) = url.strip_prefix(OFFICIAL_RAW_MAIN_PREFIX) {
        out.push(format!("{OFFICIAL_JSDELIVR_MAIN_PREFIX}{rest}"));
    }
    for mirror in CHINA_MIRRORS {
        out.push(format!("{mirror}{url}"));
    }
    out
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
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(not(target_family = "wasm"))]
fn build_agent(timeout_secs: u64) -> ureq::Agent {
    let mut builder = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(5)))
        .timeout_global(Some(std::time::Duration::from_secs(timeout_secs)))
        .https_only(true);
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
}

#[cfg(not(target_family = "wasm"))]
fn fetch_with_fallback<F>(
    url: &str,
    timeout_secs: u64,
    max_bytes: usize,
    validate: F,
) -> Result<Vec<u8>, String>
where
    F: Fn(&[u8]) -> Result<(), String>,
{
    let candidates = mirror_candidates(url);
    let agent = build_agent(timeout_secs);
    let mut errors = Vec::new();

    for candidate in &candidates {
        match fetch_once(&agent, candidate, max_bytes) {
            Ok(bytes) => match validate(&bytes) {
                Ok(()) => return Ok(bytes),
                Err(reason) => errors.push(format!("{candidate}: {reason}")),
            },
            Err(reason) => errors.push(format!("{candidate}: {reason}")),
        }
    }

    Err(format!(
        "所有下载节点均失败（共尝试 {} 个）: {}",
        candidates.len(),
        errors
            .last()
            .cloned()
            .unwrap_or_else(|| "网络不可用".to_string())
    ))
}

#[cfg(not(target_family = "wasm"))]
fn fetch_once(agent: &ureq::Agent, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut response = agent
        .get(url)
        .header("User-Agent", concat!("MisaRin2/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("请求失败: {e}"))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }

    if let Some(ct) = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
    {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("text/html") || lower.contains("application/xhtml+xml") {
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
        return Err(format!("文件超出上限 ({} bytes)", max_bytes));
    }
    Ok(bytes)
}

#[cfg(not(target_family = "wasm"))]
fn fetch_index_and_icons(
    index_url: &str,
    base_url: &str,
) -> Result<(Vec<StoreListing>, Vec<StoreIconPayload>), String> {
    let raw = if let Some(local) = local_path_from_url_or_path(index_url) {
        read_local_bounded(&local, MAX_INDEX_BYTES)?
    } else {
        fetch_with_fallback(index_url, 10, MAX_INDEX_BYTES, |bytes| {
            let parsed: serde_json::Value =
                serde_json::from_slice(bytes).map_err(|e| format!("索引 JSON 解析失败: {e}"))?;
            if !parsed.get("plugins").is_some_and(|v| v.is_array()) {
                return Err("索引缺少 plugins 数组".to_string());
            }
            Ok(())
        })?
    };

    let index: StoreIndex =
        serde_json::from_slice(&raw).map_err(|e| format!("解析插件商店索引失败: {e}"))?;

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
        let Some(icon_url) = resolve_relative_url(base_url, &rel) else {
            continue;
        };
        let fetched = if let Some(local) = local_path_from_url_or_path(&icon_url) {
            read_local_bounded(&local, MAX_ICON_BYTES)
        } else {
            fetch_with_fallback(&icon_url, 8, MAX_ICON_BYTES, |b| {
                if b.is_empty() {
                    return Err("图标为空".to_string());
                }
                Ok(())
            })
        };
        if let Ok(bytes) = fetched {
            icons.push(StoreIconPayload {
                plugin_id: item.id.clone(),
                rel_name: icon_rel.clone(),
                bytes,
            });
        }
    }

    Ok((index.plugins, icons))
}

fn looks_like_html_page(bytes: &[u8]) -> bool {
    let prefix_len = bytes.len().min(256);
    let prefix = String::from_utf8_lossy(&bytes[..prefix_len]);
    let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("<!doctype html") || lower.starts_with("<html") || lower.starts_with("<head")
}

/// Validate downloaded package bytes against magic header expectations and optional SHA-256.
pub fn validate_package_bytes(bytes: &[u8], listing: &StoreListing) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("下载的安装包为空".to_string());
    }
    if looks_like_html_page(bytes) {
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
    } else if bytes.len() < 4 || &bytes[..2] != b"PK" {
        return Err("不是有效的 .msr / .bundle 插件包".to_string());
    }

    let expected_sha = listing.sha256.trim().to_ascii_lowercase();
    if !expected_sha.is_empty() {
        let actual = sha256_hex(bytes);
        if actual != expected_sha {
            return Err(format!(
                "SHA-256 校验失败 (期望 {expected_sha}，实际 {actual})"
            ));
        }
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn fetch_verified_package(package_url: &str, listing: &StoreListing) -> Result<Vec<u8>, String> {
    if let Some(local) = local_path_from_url_or_path(package_url) {
        let bytes = read_local_bounded(&local, MAX_PACKAGE_BYTES)?;
        validate_package_bytes(&bytes, listing)?;
        return Ok(bytes);
    }
    fetch_with_fallback(package_url, 45, MAX_PACKAGE_BYTES, |bytes| {
        validate_package_bytes(bytes, listing)
    })
}

/// Upload a packaged brush pack JSON payload (with base64 `.msr` bytes) to an HTTP/HTTPS endpoint.
#[cfg(not(target_family = "wasm"))]
pub fn post_brush_pack_upload(
    url: &str,
    payload: &serde_json::Value,
) -> Result<String, String> {
    let mut builder = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .https_only(false);
    #[cfg(not(target_os = "android"))]
    {
        builder = builder.tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        );
    }
    let agent: ureq::Agent = builder.build().into();
    let body = serde_json::to_vec(payload).map_err(|e| format!("序列化上传载荷失败: {e}"))?;
    let mut response = agent
        .post(url)
        .header("User-Agent", concat!("MisaRin2/", env!("CARGO_PKG_VERSION")))
        .header("Content-Type", "application/json")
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

    #[test]
    fn mirror_candidates_only_apply_to_official_repo() {
        let official =
            "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/plugins.json";
        let cands = mirror_candidates(official);
        assert_eq!(cands.len(), 5);
        assert_eq!(cands[0], official);
        assert_eq!(
            cands[1],
            "https://cdn.jsdelivr.net/gh/AimesSoft/misarin2_plugin@main/plugins.json"
        );
        assert!(cands[2].starts_with("https://gh-proxy.com/"));
        assert!(cands[3].starts_with("https://ghfast.top/"));
        assert!(cands[4].starts_with("https://ghproxy.net/"));

        let custom = "https://example.com/plugins.json";
        assert_eq!(mirror_candidates(custom), vec![custom.to_string()]);

        let traversal = "https://raw.githubusercontent.com/AimesSoft/misarin2_plugin/main/../secret";
        assert!(!is_mirror_eligible(traversal));
        assert_eq!(mirror_candidates(traversal), vec![traversal.to_string()]);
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
        assert_eq!(listing.localized_menu_label("open", "打开", "en"), "Open Panel");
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
}
