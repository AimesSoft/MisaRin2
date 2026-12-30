//! Palette pack plugin sync and one-click upload of user palettes/brushes to the plugin repository.

use super::*;

impl CoreState {

    /// Import newly extracted palette pack payloads into `self.palette_cards`.
    pub fn import_pending_plugin_palettes(
        &mut self,
        pending: Vec<crate::plugin_manager::PendingPalettePackageImport>,
        activate_new: bool,
    ) -> usize {
        if pending.is_empty() {
            return 0;
        }
        let mut total_cards = 0usize;
        let mut total_colors = 0usize;
        let mut last_card_id: Option<String> = None;
        let mut last_pack_title = String::new();

        for pkg in pending {
            // Remove any existing cards belonging to this pack before mounting fresh ones.
            self.palette_cards
                .retain(|c| c.is_builtin || c.pack_id != pkg.plugin_id);

            let multi = pkg.palette_files.len() > 1;
            last_pack_title = pkg.title.clone();

            for (file_idx, (rel_path, data)) in pkg.palette_files.iter().enumerate() {
                let lower = rel_path.to_ascii_lowercase();
                let fname = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
                let stem = Path::new(fname)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("palette")
                    .trim();
                let ext = if lower.ends_with(".gpl") {
                    "gpl"
                } else if lower.ends_with(".ase") || lower.ends_with(".aseprite") {
                    "ase"
                } else {
                    "json"
                };
                let Ok(parsed) = misa_rin_formats::palette::import_palette(data, ext, Some(stem))
                else {
                    continue;
                };
                let entries = parsed.entries();
                if entries.is_empty() {
                    continue;
                }
                let card_id = if multi {
                    let clean_sub = sanitize_brush_pack_id(stem);
                    let sub = if clean_sub.is_empty() {
                        format!("p{}", file_idx + 1)
                    } else {
                        clean_sub
                    };
                    format!("pack:{}:{sub}", pkg.plugin_id)
                } else {
                    format!("pack:{}", pkg.plugin_id)
                };
                let card_name = if !multi && !pkg.title.trim().is_empty() {
                    pkg.title.trim().to_string()
                } else if !parsed.name.trim().is_empty() {
                    parsed.name.trim().to_string()
                } else {
                    pkg.title.trim().to_string()
                };
                let count_existing = self.palette_cards.len();
                let mut card = create_palette_card_with_entries_and_pack(
                    card_id.clone(),
                    card_name,
                    false,
                    pkg.plugin_id.clone(),
                    &entries,
                    32.0 + (count_existing as f64 * 24.0),
                    80.0 + (count_existing as f64 * 24.0),
                );
                crate::palette_groups::apply(&mut card, &parsed.groupings);
                total_colors += entries.len();
                total_cards += 1;
                last_card_id = Some(card_id);
                self.palette_cards.push(card);
            }
        }

        if let Some(new_active) = last_card_id {
            if activate_new || self.active_palette_id.trim().is_empty() {
                self.active_palette_id = new_active;
            }
            self.ensure_valid_active_palette();
            self.save_palette_library();
            if activate_new {
                self.bump_palette_open_revision();
                self.status_notice = format!(
                    "已从调色板包「{}」导入 {} 色",
                    last_pack_title, total_colors
                );
            }
        }
        total_cards
    }

    /// Synchronize `palette_cards` with installed & enabled palette pack plugins:
    /// - Removes cards belonging to disabled or uninstalled `pack_id`s (preserving built-in & user palettes).
    /// - Mounts newly-installed enabled palette packs and any enabled palette pack not yet present in `palette_cards`.
    pub fn sync_palette_pack_plugins(&mut self) -> usize {
        let pending = self.plugins.take_pending_palette_imports();
        let has_fresh_install = !pending.is_empty();
        let pending_ids: std::collections::HashSet<String> =
            pending.iter().map(|p| p.plugin_id.clone()).collect();

        let installed_packs = self.plugins.installed_palette_packs();
        let enabled_pack_ids: std::collections::HashSet<String> = installed_packs
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.plugin_id.clone())
            .collect();

        // 1. Remove palette cards belonging to disabled, uninstalled, or re-installed packs.
        let before_len = self.palette_cards.len();
        self.palette_cards.retain(|c| {
            c.is_builtin
                || c.pack_id.trim().is_empty()
                || (enabled_pack_ids.contains(c.pack_id.trim())
                    && !pending_ids.contains(c.pack_id.trim()))
        });
        let removed_any = self.palette_cards.len() != before_len;

        // 2. Collect palette packs to mount.
        let mut to_import = Vec::new();
        for pkg in pending {
            if enabled_pack_ids.contains(&pkg.plugin_id) {
                to_import.push(pkg);
            }
        }

        let mounted_pack_ids: std::collections::HashSet<String> = self
            .palette_cards
            .iter()
            .filter(|c| !c.pack_id.trim().is_empty())
            .map(|c| c.pack_id.trim().to_string())
            .collect();

        for pack in &installed_packs {
            if !pack.enabled || pending_ids.contains(&pack.plugin_id) {
                continue;
            }
            if mounted_pack_ids.contains(&pack.plugin_id) {
                continue;
            }
            if let Some(payload) = self.plugins.load_palette_package_import(&pack.plugin_id) {
                to_import.push(payload);
            }
        }

        let imported = self.import_pending_plugin_palettes(to_import, has_fresh_install);
        if removed_any && imported == 0 {
            self.ensure_valid_active_palette();
            self.save_palette_library();
        }
        imported
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upload_palette_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_active_palette: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.plugins.brush_upload_busy = true;
        self.plugins.brush_upload_error.clear();
        self.plugins.brush_upload_status = "正在打包调色板资源…".to_string();
        self.plugins.brush_upload_output_path.clear();

        let result = self.upload_palette_to_plugin_repo_inner(
            id,
            name,
            author,
            version,
            description,
            source_path,
            use_active_palette,
            repo_or_output_dir,
        );
        self.plugins.brush_upload_busy = false;
        match result {
            Ok((status, out_path)) => {
                self.plugins.brush_upload_status = status.clone();
                self.plugins.brush_upload_output_path = out_path;
                self.plugins.brush_upload_error.clear();
                self.status_notice = status;
                Ok(())
            }
            Err(err) => {
                self.plugins.brush_upload_error = err.clone();
                self.plugins.brush_upload_status.clear();
                self.status_notice = format!("上传调色板失败: {err}");
                Err(CommandError::new("palette_upload_failed", err))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn upload_palette_to_plugin_repo_inner(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_active_palette: bool,
        repo_or_output_dir: String,
    ) -> Result<(String, String), String> {
        let localized_cards = self.localized_palette_cards();
        let active_card = localized_cards
            .iter()
            .find(|c| c.id == self.active_palette_id)
            .or_else(|| localized_cards.first())
            .cloned();

        let trimmed_source = source_path.trim();
        let source_stem = if !trimmed_source.is_empty() {
            let disp = file_io::display_name(trimmed_source);
            Path::new(&disp)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let resolved_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else if use_active_palette {
            active_card
                .as_ref()
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "Custom Palette".to_string())
        } else if !source_stem.is_empty() {
            source_stem.clone()
        } else {
            "Custom Palette".to_string()
        };

        let raw_id = if !id.trim().is_empty() {
            id.trim().to_string()
        } else if !resolved_name.trim().is_empty() {
            resolved_name.clone()
        } else {
            "custom_palette".to_string()
        };
        let clean_id = sanitize_brush_pack_id(&raw_id);
        if !is_valid_plugin_id(&clean_id) {
            return Err(format!("调色板包 ID 非法: {clean_id}"));
        }

        let resolved_version = if version.trim().is_empty() {
            "1.0.0".to_string()
        } else {
            version.trim().to_string()
        };
        let resolved_author = if author.trim().is_empty() {
            "MisaRin User".to_string()
        } else {
            author.trim().to_string()
        };
        let resolved_desc = description.trim().to_string();

        let mut pack_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut icon_colors: Vec<PaletteColor> = Vec::new();
        let mut has_json = false;
        let mut has_gpl = false;
        let mut has_ase = false;
        let mut color_count = 0u32;

        if use_active_palette {
            let Some(ref card) = active_card else {
                return Err("当前没有可用的激活调色板".to_string());
            };
            if card.swatches.is_empty() {
                return Err("当前激活调色板为空".to_string());
            }
            let json_bytes = crate::palette_groups::encode_json(card, &resolved_name)
                .map_err(|e| format!("序列化当前调色板失败: {e}"))?;
            icon_colors.extend(
                card.swatches
                    .iter()
                    .map(|sw| PaletteColor::from_argb32(sw.argb as u32)),
            );
            color_count = color_count.saturating_add(card.swatches.len() as u32);
            has_json = true;
            pack_files.insert(format!("palettes/{clean_id}.json"), json_bytes);
        }

        if !trimmed_source.is_empty() {
            #[cfg(not(target_family = "wasm"))]
            let resolved_src = if file_io::is_url_target(trimmed_source) {
                bern::files::file_path(trimmed_source)
                    .ok_or_else(|| "无法解析源调色板文件路径".to_string())?
            } else {
                PathBuf::from(trimmed_source)
            };

            #[cfg(not(target_family = "wasm"))]
            {
                if resolved_src.is_file() {
                    let fname = resolved_src
                        .file_name()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| "源调色板文件名无效".to_string())?
                        .to_string();
                    let ext = resolved_src
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let bytes = std::fs::read(&resolved_src)
                        .map_err(|e| format!("读取源调色板文件失败: {e}"))?;
                    let parsed =
                        misa_rin_formats::palette::import_palette(&bytes, &ext, Some(&fname))
                            .map_err(|e| format!("解析调色板文件失败 ({fname}): {e}"))?;
                    match ext.as_str() {
                        "gpl" => has_gpl = true,
                        "ase" | "aseprite" => has_ase = true,
                        "json" => has_json = true,
                        _ => {
                            return Err(format!(
                                "不支持的调色板文件类型: {fname}（仅支持 .json/.gpl/.ase/.aseprite）"
                            ));
                        }
                    }
                    color_count = color_count.saturating_add(parsed.colors.len() as u32);
                    icon_colors.extend(parsed.colors);
                    pack_files.insert(format!("palettes/{fname}"), bytes);
                } else if resolved_src.is_dir() {
                    let mut dir_entries = Vec::new();
                    collect_upload_dir_files(&resolved_src, &resolved_src, &mut dir_entries);
                    for (rel, bytes) in dir_entries {
                        let lower = rel.to_ascii_lowercase();
                        if crate::plugin_manager::is_reserved_non_palette_json_name(&lower) {
                            continue;
                        }
                        let ext = if lower.ends_with(".gpl") {
                            "gpl"
                        } else if lower.ends_with(".ase") || lower.ends_with(".aseprite") {
                            "ase"
                        } else if lower.ends_with(".json") {
                            "json"
                        } else {
                            continue;
                        };
                        if let Ok(parsed) =
                            misa_rin_formats::palette::import_palette(&bytes, ext, None)
                        {
                            match ext {
                                "gpl" => has_gpl = true,
                                "ase" => has_ase = true,
                                _ => has_json = true,
                            }
                            color_count = color_count.saturating_add(parsed.colors.len() as u32);
                            icon_colors.extend(parsed.colors);
                            let dest_rel = if lower.starts_with("palettes/") {
                                rel
                            } else {
                                format!("palettes/{rel}")
                            };
                            pack_files.insert(dest_rel, bytes);
                        }
                    }
                } else {
                    return Err(format!("源调色板路径不存在: {}", resolved_src.display()));
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let fname = file_io::display_name(trimmed_source);
                let ext = file_io::extension_lower(trimmed_source);
                let bytes = file_io::read_bytes(trimmed_source)
                    .map_err(|e| format!("读取源调色板文件失败: {e}"))?;
                let parsed = misa_rin_formats::palette::import_palette(&bytes, &ext, Some(&fname))
                    .map_err(|e| format!("解析调色板文件失败 ({fname}): {e}"))?;
                match ext.as_str() {
                    "gpl" => has_gpl = true,
                    "ase" | "aseprite" => has_ase = true,
                    "json" => has_json = true,
                    _ => return Err(format!("不支持的调色板文件类型: {fname}")),
                }
                color_count = color_count.saturating_add(parsed.colors.len() as u32);
                icon_colors.extend(parsed.colors);
                pack_files.insert(format!("palettes/{fname}"), bytes);
            }
        }

        if color_count == 0 {
            return Err(
                "未提供可打包的调色板（请勾选当前激活调色板或选择 .json/.gpl/.ase 路径）"
                    .to_string(),
            );
        }

        let fmt_cnt = (has_json as u8) + (has_gpl as u8) + (has_ase as u8);
        let palette_format = if fmt_cnt > 1 {
            "mixed"
        } else if has_gpl {
            "gpl"
        } else if has_ase {
            "ase"
        } else {
            "json"
        }
        .to_string();

        let icon_rgba =
            crate::plugin_manager::render_procedural_palette_icon_rgba(&icon_colors, 256, 256);
        let icon_png = encode_png_rgba(&icon_rgba, 256, 256)
            .map_err(|e| format!("编码调色板图标 PNG 失败: {e}"))?;

        let pack_json_val = json!({
            "schema_version": 1,
            "id": clean_id,
            "name": resolved_name,
            "title": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "palette_pack",
            "category": "palette",
            "palette_format": palette_format,
            "color_count": color_count,
            "minHostVersion": "0.7.6",
            "icon": "icon.png",
        });
        let pack_json_bytes = serde_json::to_vec_pretty(&pack_json_val)
            .map_err(|e| format!("序列化 pack.json 失败: {e}"))?;

        pack_files.insert("pack.json".to_string(), pack_json_bytes);
        pack_files.insert("icon.png".to_string(), icon_png);

        let msr_bytes = {
            use std::io::Write;
            let mut cursor = std::io::Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .last_modified_time(zip::DateTime::default());
                for (rel_path, data) in &pack_files {
                    zw.start_file(rel_path, opts)
                        .map_err(|e| format!("写入 .msr ZIP 条目失败 ({rel_path}): {e}"))?;
                    zw.write_all(data)
                        .map_err(|e| format!("写入 .msr ZIP 数据失败 ({rel_path}): {e}"))?;
                }
                zw.finish()
                    .map_err(|e| format!("完成 .msr ZIP 打包失败: {e}"))?;
            }
            cursor.into_inner()
        };

        let sha256 = sha256_hex(&msr_bytes);
        let size = msr_bytes.len() as u64;
        let msr_filename = format!("{clean_id}-{resolved_version}.msr");

        let plugins_entry = json!({
            "id": clean_id,
            "title": resolved_name,
            "name": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "palette_pack",
            "category": "palette",
            "palette_format": palette_format,
            "color_count": color_count,
            "minHostVersion": "0.7.6",
            "icon": "icon.png",
            "permissions": [],
            "package": format!("dist/{msr_filename}"),
            "path": format!("palettes/{clean_id}"),
            "sha256": sha256,
            "size": size,
        });

        let target_raw = repo_or_output_dir.trim();
        let env_upload_url = std::env::var("MISARIN_PLUGIN_UPLOAD_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let http_target: Option<String> =
            if target_raw.starts_with("http://") || target_raw.starts_with("https://") {
                Some(target_raw.to_string())
            } else if target_raw.is_empty() {
                env_upload_url
            } else {
                None
            };

        if let Some(url) = http_target {
            #[cfg(not(target_family = "wasm"))]
            {
                let payload = json!({
                    "id": clean_id,
                    "name": resolved_name,
                    "author": resolved_author,
                    "version": resolved_version,
                    "description": resolved_desc,
                    "kind": "palette_pack",
                    "category": "palette",
                    "palette_format": palette_format,
                    "color_count": color_count,
                    "sha256": sha256,
                    "size": size,
                    "package_filename": msr_filename,
                    "package_base64": encode_base64_standard(&msr_bytes),
                    "pack_json": pack_json_val,
                    "plugins_entry": plugins_entry,
                });
                let resp = crate::plugin_store::post_brush_pack_upload(&url, &payload)?;
                let msg = if resp.trim().is_empty() {
                    format!(
                        "已上传调色板「{}」({} 色) 至 {}",
                        resolved_name, color_count, url
                    )
                } else {
                    format!("已上传调色板「{}」: {}", resolved_name, resp.trim())
                };
                return Ok((msg, url));
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = url;
                return Err("Web 端暂不支持直接 HTTP 上传调色板，请使用桌面端".to_string());
            }
        }

        #[cfg(target_family = "wasm")]
        {
            return Err("Web 端暂不支持写入本地插件仓库目录".to_string());
        }

        #[cfg(not(target_family = "wasm"))]
        {
            let target_dir = if target_raw.is_empty() {
                self.user_data_dir.join("palette_uploads").join(&clean_id)
            } else if file_io::is_url_target(target_raw) {
                bern::files::file_path(target_raw)
                    .ok_or_else(|| "无法解析目标目录路径".to_string())?
            } else {
                PathBuf::from(target_raw)
            };

            let is_plugin_repo = target_dir.join("plugins.json").is_file()
                || target_dir.join("tools/pack.py").is_file();

            if is_plugin_repo {
                let pal_dir = target_dir.join("palettes").join(&clean_id);
                if pal_dir.exists() {
                    std::fs::remove_dir_all(&pal_dir)
                        .map_err(|e| format!("清理旧仓库调色板目录失败: {e}"))?;
                }
                for (rel_path, data) in &pack_files {
                    let out_file = pal_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建仓库子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入仓库调色板文件失败: {e}"))?;
                }

                let dist_dir = target_dir.join("dist");
                std::fs::create_dir_all(&dist_dir)
                    .map_err(|e| format!("创建 dist 目录失败: {e}"))?;
                let msr_path = dist_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 dist/.msr 失败: {e}"))?;

                let index_path = target_dir.join("plugins.json");
                let mut root_val: Value = if index_path.is_file() {
                    let txt = std::fs::read_to_string(&index_path)
                        .map_err(|e| format!("读取 plugins.json 失败: {e}"))?;
                    serde_json::from_str(&txt)
                        .map_err(|e| format!("解析 plugins.json 失败: {e}"))?
                } else {
                    json!({ "version": 1, "plugins": [] })
                };
                if root_val.get("plugins").and_then(|v| v.as_array()).is_none() {
                    if let Some(obj) = root_val.as_object_mut() {
                        obj.insert("plugins".to_string(), Value::Array(Vec::new()));
                    } else {
                        root_val = json!({ "version": 1, "plugins": [] });
                    }
                }
                if let Some(arr) = root_val.get_mut("plugins").and_then(|v| v.as_array_mut()) {
                    if let Some(existing) = arr.iter_mut().find(|item| {
                        item.get("id").and_then(|v| v.as_str()) == Some(clean_id.as_str())
                    }) {
                        *existing = plugins_entry;
                    } else {
                        arr.push(plugins_entry);
                    }
                }
                let updated_index = serde_json::to_vec_pretty(&root_val)
                    .map_err(|e| format!("序列化 plugins.json 失败: {e}"))?;
                let tmp_index =
                    target_dir.join(format!(".plugins.json.tmp.{}", std::process::id()));
                std::fs::write(&tmp_index, &updated_index)
                    .map_err(|e| format!("写入临时 plugins.json 失败: {e}"))?;
                std::fs::rename(&tmp_index, &index_path)
                    .map_err(|e| format!("原子替换 plugins.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已写入插件仓库并更新 plugins.json：{}（{} 色，{}）",
                    resolved_name,
                    color_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            } else {
                std::fs::create_dir_all(&target_dir)
                    .map_err(|e| format!("创建输出目录失败: {e}"))?;
                let pal_dir = target_dir.join("palettes").join(&clean_id);
                if pal_dir.exists() {
                    let _ = std::fs::remove_dir_all(&pal_dir);
                }
                for (rel_path, data) in &pack_files {
                    let out_file = pal_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建输出子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入输出调色板文件失败: {e}"))?;
                }
                let msr_path = target_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 .msr 调色板包失败: {e}"))?;
                let entry_bytes = serde_json::to_vec_pretty(&plugins_entry)
                    .map_err(|e| format!("序列化 plugins_entry.json 失败: {e}"))?;
                std::fs::write(target_dir.join("plugins_entry.json"), &entry_bytes)
                    .map_err(|e| format!("写入 plugins_entry.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已生成调色板发布包：{}（{} 色，{}）",
                    resolved_name,
                    color_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upload_brush_to_plugin_repo(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_selected_brush: bool,
        repo_or_output_dir: String,
    ) -> Result<(), CommandError> {
        self.plugins.brush_upload_busy = true;
        self.plugins.brush_upload_error.clear();
        self.plugins.brush_upload_status = "正在打包笔刷资源…".to_string();
        self.plugins.brush_upload_output_path.clear();

        let result = self.upload_brush_to_plugin_repo_inner(
            id,
            name,
            author,
            version,
            description,
            source_path,
            use_selected_brush,
            repo_or_output_dir,
        );
        self.plugins.brush_upload_busy = false;
        match result {
            Ok((status, out_path)) => {
                self.plugins.brush_upload_status = status.clone();
                self.plugins.brush_upload_output_path = out_path;
                self.plugins.brush_upload_error.clear();
                self.status_notice = status;
                Ok(())
            }
            Err(err) => {
                self.plugins.brush_upload_error = err.clone();
                self.plugins.brush_upload_status.clear();
                self.status_notice = format!("上传笔刷包失败: {err}");
                Err(CommandError::new("brush_upload_failed", err))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn upload_brush_to_plugin_repo_inner(
        &mut self,
        id: String,
        name: String,
        author: String,
        version: String,
        description: String,
        source_path: String,
        use_selected_brush: bool,
        repo_or_output_dir: String,
    ) -> Result<(String, String), String> {
        let selected_preset = self.active_brush_preset();
        let trimmed_source = source_path.trim();
        let source_stem = if !trimmed_source.is_empty() {
            let disp = file_io::display_name(trimmed_source);
            Path::new(&disp)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let resolved_name = if !name.trim().is_empty() {
            name.trim().to_string()
        } else if use_selected_brush {
            selected_preset.name.clone()
        } else if !source_stem.is_empty() {
            source_stem.clone()
        } else {
            "Custom Brush Pack".to_string()
        };

        let raw_id = if !id.trim().is_empty() {
            id.trim().to_string()
        } else if !resolved_name.trim().is_empty() {
            resolved_name.clone()
        } else if use_selected_brush {
            selected_preset.id.clone()
        } else {
            "custom_brush_pack".to_string()
        };
        let clean_id = sanitize_brush_pack_id(&raw_id);
        if !is_valid_plugin_id(&clean_id) {
            return Err(format!("笔刷包 ID 非法: {clean_id}"));
        }

        let resolved_version = if version.trim().is_empty() {
            "1.0.0".to_string()
        } else {
            version.trim().to_string()
        };
        let resolved_author = if author.trim().is_empty() {
            "MisaRin User".to_string()
        } else {
            author.trim().to_string()
        };
        let resolved_desc = description.trim().to_string();

        let mut pack_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut has_mrb = false;
        let mut has_kpp = false;
        let mut brush_count = 0u32;
        let mut first_kpp_bytes: Option<Vec<u8>> = None;

        if use_selected_brush {
            let shape_id = selected_preset.resolved_shape_id();
            let (shape_bytes, shape_file_name, shape_type) =
                if let Some(def) = self.brush_library.shape_library().resolve(&shape_id) {
                    let bytes = self
                        .brush_library
                        .shape_library()
                        .load_shape_bytes(&def.id)
                        .ok();
                    let file_name = def
                        .file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                    (bytes, Some(file_name), Some(def.file_type))
                } else {
                    (None, None, None)
                };
            let (masked_bytes, masked_file_name, masked_type) =
                if let Some(ref m_id) = selected_preset.masked_brush_shape_id {
                    if let Some(def) = self.brush_library.shape_library().resolve(m_id) {
                        let bytes = self
                            .brush_library
                            .shape_library()
                            .load_shape_bytes(&def.id)
                            .ok();
                        let file_name = def
                            .file_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| format!("{}.{}", def.id, def.file_type.as_str()));
                        (bytes, Some(file_name), Some(def.file_type))
                    } else {
                        (None, None, None)
                    }
                } else {
                    (None, None, None)
                };
            let mrb_bytes = BrushPackageCodec::encode_with_masked_shape(
                &selected_preset,
                shape_bytes.as_deref(),
                shape_file_name.as_deref(),
                shape_type,
                masked_bytes.as_deref(),
                masked_file_name.as_deref(),
                masked_type,
                None,
                None,
                true,
            )
            .map_err(|e| format!("导出当前笔刷失败: {e}"))?;
            let fname = format!("{}.mrb", sanitize_brush_pack_id(&selected_preset.id));
            pack_files.insert(fname, mrb_bytes);
            has_mrb = true;
            brush_count = brush_count.saturating_add(1);
        }

        if !trimmed_source.is_empty() {
            #[cfg(not(target_family = "wasm"))]
            let resolved_src = if file_io::is_url_target(trimmed_source) {
                bern::files::file_path(trimmed_source)
                    .ok_or_else(|| "无法解析源笔刷文件路径".to_string())?
            } else {
                PathBuf::from(trimmed_source)
            };

            #[cfg(not(target_family = "wasm"))]
            {
                if resolved_src.is_file() {
                    let fname = resolved_src
                        .file_name()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| "源笔刷文件名无效".to_string())?
                        .to_string();
                    let lower = fname.to_ascii_lowercase();
                    let bytes = std::fs::read(&resolved_src)
                        .map_err(|e| format!("读取源笔刷文件失败: {e}"))?;
                    if lower.ends_with(".mrb") {
                        has_mrb = true;
                        brush_count = brush_count.saturating_add(1);
                        pack_files.insert(fname, bytes);
                    } else if lower.ends_with(".kpp") {
                        has_kpp = true;
                        brush_count = brush_count.saturating_add(1);
                        if first_kpp_bytes.is_none() && bytes.starts_with(b"\x89PNG") {
                            first_kpp_bytes = Some(bytes.clone());
                        }
                        // Include companion brushes/ and patterns/ from sibling directory when present (capped safely).
                        if let Some(parent) = resolved_src.parent() {
                            collect_companion_brush_resources(parent, &bytes, &mut pack_files);
                        }
                        pack_files.insert(fname, bytes);
                    } else if lower.ends_with(".bundle") {
                        has_kpp = true;
                        let cnt = count_brushes_in_bundle_zip(&bytes).max(1);
                        brush_count = brush_count.saturating_add(cnt);
                        if first_kpp_bytes.is_none() {
                            first_kpp_bytes = extract_first_kpp_from_bundle_zip(&bytes);
                        }
                        pack_files.insert(fname, bytes);
                    } else if lower.ends_with(".myb") {
                        has_kpp = true;
                        brush_count = brush_count.saturating_add(1);
                        pack_files.insert(fname, bytes);
                    } else {
                        return Err(format!(
                            "不支持的笔刷文件类型: {fname}（仅支持 .mrb/.kpp/.bundle/.myb）"
                        ));
                    }
                } else if resolved_src.is_dir() {
                    let mut dir_entries = Vec::new();
                    collect_upload_dir_files(&resolved_src, &resolved_src, &mut dir_entries);
                    for (rel, bytes) in dir_entries {
                        let lower = rel.to_ascii_lowercase();
                        if lower.ends_with(".mrb") {
                            has_mrb = true;
                            brush_count = brush_count.saturating_add(1);
                            pack_files.insert(rel, bytes);
                        } else if lower.ends_with(".kpp") {
                            has_kpp = true;
                            brush_count = brush_count.saturating_add(1);
                            if first_kpp_bytes.is_none() && bytes.starts_with(b"\x89PNG") {
                                first_kpp_bytes = Some(bytes.clone());
                            }
                            pack_files.insert(rel, bytes);
                        } else if lower.ends_with(".bundle") {
                            has_kpp = true;
                            brush_count = brush_count
                                .saturating_add(count_brushes_in_bundle_zip(&bytes).max(1));
                            if first_kpp_bytes.is_none() {
                                first_kpp_bytes = extract_first_kpp_from_bundle_zip(&bytes);
                            }
                            pack_files.insert(rel, bytes);
                        } else if lower.ends_with(".myb") {
                            has_kpp = true;
                            brush_count = brush_count.saturating_add(1);
                            pack_files.insert(rel, bytes);
                        } else if (lower.starts_with("brushes/") || lower.starts_with("tips/"))
                            && (lower.ends_with(".gbr")
                                || lower.ends_with(".gih")
                                || lower.ends_with(".png")
                                || lower.ends_with(".svg"))
                        {
                            pack_files.insert(rel, bytes);
                        } else if lower.starts_with("patterns/")
                            && (lower.ends_with(".pat")
                                || lower.ends_with(".png")
                                || lower.ends_with(".jpg")
                                || lower.ends_with(".jpeg")
                                || lower.ends_with(".bmp")
                                || lower.ends_with(".webp"))
                        {
                            pack_files.insert(rel, bytes);
                        }
                    }
                } else {
                    return Err(format!("源笔刷路径不存在: {}", resolved_src.display()));
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let fname = file_io::display_name(trimmed_source);
                let lower = fname.to_ascii_lowercase();
                let bytes = file_io::read_bytes(trimmed_source)
                    .map_err(|e| format!("读取源笔刷文件失败: {e}"))?;
                if lower.ends_with(".mrb") {
                    has_mrb = true;
                    brush_count = brush_count.saturating_add(1);
                } else if lower.ends_with(".kpp") {
                    has_kpp = true;
                    brush_count = brush_count.saturating_add(1);
                    if first_kpp_bytes.is_none() && bytes.starts_with(b"\x89PNG") {
                        first_kpp_bytes = Some(bytes.clone());
                    }
                } else if lower.ends_with(".bundle") {
                    has_kpp = true;
                    brush_count =
                        brush_count.saturating_add(count_brushes_in_bundle_zip(&bytes).max(1));
                    if first_kpp_bytes.is_none() {
                        first_kpp_bytes = extract_first_kpp_from_bundle_zip(&bytes);
                    }
                } else if lower.ends_with(".myb") {
                    has_kpp = true;
                    brush_count = brush_count.saturating_add(1);
                } else {
                    return Err(format!("不支持的笔刷文件类型: {fname}"));
                }
                pack_files.insert(fname, bytes);
            }
        }

        if brush_count == 0 {
            return Err(
                "未提供可打包的笔刷（请勾选当前笔刷或选择 .mrb/.kpp/.bundle/.myb 路径）"
                    .to_string(),
            );
        }

        let brush_format = match (has_mrb, has_kpp) {
            (true, true) => "mixed",
            (false, true) => "kpp",
            _ => "mrb",
        }
        .to_string();

        // Generate icon.png (prefer embedded .kpp thumbnail PNG; fallback to rendered stroke preview).
        let icon_png = if let Some(kpp_png) = first_kpp_bytes {
            kpp_png
        } else {
            let rgba = crate::brush_preview::render_brush_stroke_preview_rgba(
                &selected_preset,
                self.brush_library.shape_library_mut(),
                &self.pattern_library,
                128,
                128,
                0xFF2B_59C3,
            );
            encode_png_rgba(&rgba, 128, 128).map_err(|e| format!("编码笔刷图标 PNG 失败: {e}"))?
        };

        let pack_json_val = json!({
            "schema_version": 1,
            "id": clean_id,
            "name": resolved_name,
            "title": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "brush_pack",
            "category": "brush",
            "brush_format": brush_format,
            "brush_count": brush_count,
            "minHostVersion": "0.7.0",
            "icon": "icon.png",
        });
        let pack_json_bytes = serde_json::to_vec_pretty(&pack_json_val)
            .map_err(|e| format!("序列化 pack.json 失败: {e}"))?;

        pack_files.insert("pack.json".to_string(), pack_json_bytes.clone());
        pack_files.insert("icon.png".to_string(), icon_png.clone());

        // Build deterministic `.msr` ZIP archive.
        let msr_bytes = {
            use std::io::Write;
            let mut cursor = std::io::Cursor::new(Vec::new());
            {
                let mut zw = zip::ZipWriter::new(&mut cursor);
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .last_modified_time(zip::DateTime::default());
                for (rel_path, data) in &pack_files {
                    zw.start_file(rel_path, opts)
                        .map_err(|e| format!("写入 .msr ZIP 条目失败 ({rel_path}): {e}"))?;
                    zw.write_all(data)
                        .map_err(|e| format!("写入 .msr ZIP 数据失败 ({rel_path}): {e}"))?;
                }
                zw.finish()
                    .map_err(|e| format!("完成 .msr ZIP 打包失败: {e}"))?;
            }
            cursor.into_inner()
        };

        let sha256 = sha256_hex(&msr_bytes);
        let size = msr_bytes.len() as u64;
        let msr_filename = format!("{clean_id}-{resolved_version}.msr");

        let plugins_entry = json!({
            "id": clean_id,
            "title": resolved_name,
            "name": resolved_name,
            "description": resolved_desc,
            "version": resolved_version,
            "author": resolved_author,
            "kind": "brush_pack",
            "category": "brush",
            "brush_format": brush_format,
            "brush_count": brush_count,
            "minHostVersion": "0.7.0",
            "icon": "icon.png",
            "permissions": [],
            "package": format!("dist/{msr_filename}"),
            "path": format!("brushes/{clean_id}"),
            "sha256": sha256,
            "size": size,
        });

        let target_raw = repo_or_output_dir.trim();
        let env_upload_url = std::env::var("MISARIN_PLUGIN_UPLOAD_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let http_target: Option<String> =
            if target_raw.starts_with("http://") || target_raw.starts_with("https://") {
                Some(target_raw.to_string())
            } else if target_raw.is_empty() {
                env_upload_url
            } else {
                None
            };

        if let Some(url) = http_target {
            #[cfg(not(target_family = "wasm"))]
            {
                let payload = json!({
                    "id": clean_id,
                    "name": resolved_name,
                    "author": resolved_author,
                    "version": resolved_version,
                    "description": resolved_desc,
                    "kind": "brush_pack",
                    "category": "brush",
                    "brush_format": brush_format,
                    "brush_count": brush_count,
                    "sha256": sha256,
                    "size": size,
                    "package_filename": msr_filename,
                    "package_base64": encode_base64_standard(&msr_bytes),
                    "pack_json": pack_json_val,
                    "plugins_entry": plugins_entry,
                });
                let resp = crate::plugin_store::post_brush_pack_upload(&url, &payload)?;
                let msg = if resp.trim().is_empty() {
                    format!(
                        "已上传笔刷包「{}」({} 个笔刷) 至 {}",
                        resolved_name, brush_count, url
                    )
                } else {
                    format!("已上传笔刷包「{}」: {}", resolved_name, resp.trim())
                };
                return Ok((msg, url));
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = url;
                return Err("Web 端暂不支持直接 HTTP 上传笔刷包，请使用桌面端".to_string());
            }
        }

        #[cfg(target_family = "wasm")]
        {
            return Err("Web 端暂不支持写入本地插件仓库目录".to_string());
        }

        #[cfg(not(target_family = "wasm"))]
        {
            let target_dir = if target_raw.is_empty() {
                self.user_data_dir.join("brush_uploads").join(&clean_id)
            } else if file_io::is_url_target(target_raw) {
                bern::files::file_path(target_raw)
                    .ok_or_else(|| "无法解析目标目录路径".to_string())?
            } else {
                PathBuf::from(target_raw)
            };

            let is_plugin_repo = target_dir.join("plugins.json").is_file()
                || target_dir.join("tools/pack.py").is_file();

            if is_plugin_repo {
                let brush_dir = target_dir.join("brushes").join(&clean_id);
                if brush_dir.exists() {
                    std::fs::remove_dir_all(&brush_dir)
                        .map_err(|e| format!("清理旧仓库笔刷目录失败: {e}"))?;
                }
                for (rel_path, data) in &pack_files {
                    let out_file = brush_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建仓库子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入仓库笔刷文件失败: {e}"))?;
                }

                let dist_dir = target_dir.join("dist");
                std::fs::create_dir_all(&dist_dir)
                    .map_err(|e| format!("创建 dist 目录失败: {e}"))?;
                let msr_path = dist_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 dist/.msr 失败: {e}"))?;

                // Atomically update root `plugins.json`.
                let index_path = target_dir.join("plugins.json");
                let mut root_val: Value = if index_path.is_file() {
                    let txt = std::fs::read_to_string(&index_path)
                        .map_err(|e| format!("读取 plugins.json 失败: {e}"))?;
                    serde_json::from_str(&txt)
                        .map_err(|e| format!("解析 plugins.json 失败: {e}"))?
                } else {
                    json!({ "version": 1, "plugins": [] })
                };
                if root_val.get("plugins").and_then(|v| v.as_array()).is_none() {
                    if let Some(obj) = root_val.as_object_mut() {
                        obj.insert("plugins".to_string(), Value::Array(Vec::new()));
                    } else {
                        root_val = json!({ "version": 1, "plugins": [] });
                    }
                }
                if let Some(arr) = root_val.get_mut("plugins").and_then(|v| v.as_array_mut()) {
                    if let Some(existing) = arr.iter_mut().find(|item| {
                        item.get("id").and_then(|v| v.as_str()) == Some(clean_id.as_str())
                    }) {
                        *existing = plugins_entry;
                    } else {
                        arr.push(plugins_entry);
                    }
                }
                let updated_index = serde_json::to_vec_pretty(&root_val)
                    .map_err(|e| format!("序列化 plugins.json 失败: {e}"))?;
                let tmp_index =
                    target_dir.join(format!(".plugins.json.tmp.{}", std::process::id()));
                std::fs::write(&tmp_index, &updated_index)
                    .map_err(|e| format!("写入临时 plugins.json 失败: {e}"))?;
                std::fs::rename(&tmp_index, &index_path)
                    .map_err(|e| format!("原子替换 plugins.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已写入插件仓库并更新 plugins.json：{}（{} 个笔刷，{}）",
                    resolved_name,
                    brush_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            } else {
                std::fs::create_dir_all(&target_dir)
                    .map_err(|e| format!("创建输出目录失败: {e}"))?;
                let brush_dir = target_dir.join("brushes").join(&clean_id);
                if brush_dir.exists() {
                    let _ = std::fs::remove_dir_all(&brush_dir);
                }
                for (rel_path, data) in &pack_files {
                    let out_file = brush_dir.join(rel_path);
                    if let Some(parent) = out_file.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建输出子目录失败: {e}"))?;
                    }
                    std::fs::write(&out_file, data)
                        .map_err(|e| format!("写入输出笔刷文件失败: {e}"))?;
                }
                let msr_path = target_dir.join(&msr_filename);
                std::fs::write(&msr_path, &msr_bytes)
                    .map_err(|e| format!("写入 .msr 笔刷包失败: {e}"))?;
                let entry_bytes = serde_json::to_vec_pretty(&plugins_entry)
                    .map_err(|e| format!("序列化 plugins_entry.json 失败: {e}"))?;
                std::fs::write(target_dir.join("plugins_entry.json"), &entry_bytes)
                    .map_err(|e| format!("写入 plugins_entry.json 失败: {e}"))?;

                let out_str = msr_path.to_string_lossy().into_owned();
                let msg = format!(
                    "已生成笔刷发布包：{}（{} 个笔刷，{}）",
                    resolved_name,
                    brush_count,
                    crate::plugin_store::format_size_label(size)
                );
                Ok((msg, out_str))
            }
        }
    }

    // -------------------------------------------------------------------------

}
