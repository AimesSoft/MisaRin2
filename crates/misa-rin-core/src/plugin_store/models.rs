use std::collections::BTreeMap;

use aimes_plugin_mirror_client::{BootstrapPayload, TrustedFileHashes};
use serde::{Deserialize, Serialize};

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
