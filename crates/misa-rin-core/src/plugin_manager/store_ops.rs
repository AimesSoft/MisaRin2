use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context as TaskContext, Poll};

use misa_rin_protocol::misarin::{
    FloatingCardState, PluginInfoState, PluginMenuEntryState, PluginModalState, PluginSource,
    PluginStoreItemState, PluginsState,
};

use crate::plugin_detail::{DetailFetchRequest, resolve_repository_url};
use crate::plugin_store::{StoreJobEvent, format_size_label, is_newer_version};

use super::loader::load_icon_bytes_to_slot;
#[cfg(target_family = "wasm")]
use super::loader::load_plugin_from_zip_bytes;
use super::manifest::{
    ANIME_HEAD_PLUGIN_ID, CLASSIC_HEAD_ACTION, normalize_target_menu, visible_head_menu,
};
use super::{PluginManager, PluginPollResult, make_plugin_std_waker};

impl PluginManager {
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

    pub(super) fn build_detail_fetch_request(&self, plugin_id: &str) -> DetailFetchRequest {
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
