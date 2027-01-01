use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::plugin_store::{
    LocalizedPluginMeta, PluginMediaManifest, StoreListing, find_localized_field,
    find_localized_meta, host_meets_min_version, lookup_media_caption_in_meta,
};

use super::is_valid_plugin_id;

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
pub(super) const CLASSIC_HEAD_ACTION: &str = "insert_classic_head_layer";

// 只限制官方人头插件的新建与切换入口。旧工程仍可按保存的路径读取原模型。
pub(crate) fn supports_scene3d_model(plugin_id: &str, path: &str) -> bool {
    plugin_id != ANIME_HEAD_PLUGIN_ID || normalize_plugin_asset_rel(path) == ANIME_HEAD_MODEL
}

pub(super) fn visible_head_menu(action: &str, legacy: bool) -> bool {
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
    #[serde(default, alias = "bucketTextures")]
    pub bucket_textures: Option<String>,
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

    pub(super) fn normalize(&mut self) {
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

pub(super) fn default_schema_version() -> u32 {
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

pub(super) fn validate_plugin_manifest(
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
