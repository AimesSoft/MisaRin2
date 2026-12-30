use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context as TaskContext, Poll};

use misa_rin_protocol::misarin::PluginSource;
use serde_json::Value;

use crate::plugin_store::StoreListing;
use crate::{file_io, mem_images};

#[cfg(target_family = "wasm")]
use super::WASM_PLUGINS_STATE_KEY;
use super::cli_policy::build_plugin_cli_policy;
#[cfg(not(target_family = "wasm"))]
use super::loader::{
    collect_dir_files_recursive, copy_dir_recursive, find_manifest_in_dir,
    sanitize_archive_rel_path, scan_plugin_dir,
};
#[cfg(target_family = "wasm")]
use super::loader::{load_plugin_and_files_from_zip_bytes, load_plugin_from_zip_bytes};
use super::manifest::{
    ANIME_HEAD_PLUGIN_ID, CLASSIC_HEAD_ACTION, PluginManifest, validate_plugin_manifest,
    visible_head_menu,
};
use super::packages::{
    count_brushes_in_bundle_zip, detect_single_brush_payload, detect_single_palette_payload,
    extract_brush_import_from_files, extract_first_kpp_from_bundle_zip,
    extract_palette_import_from_files, render_procedural_palette_icon_rgba, sanitize_brush_pack_id,
};
use super::{
    LoadedPlugin, PendingBrushPackageImport, PendingPalettePackageImport, PendingPluginEval,
    PersistedPluginsState, PluginJsRuntime, PluginManager, is_valid_plugin_id,
    make_plugin_std_waker,
};

impl PluginManager {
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
}

pub(super) fn load_persisted_state(path: &Path) -> PersistedPluginsState {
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

pub(super) fn save_persisted_state(path: &Path, state: &PersistedPluginsState) {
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
