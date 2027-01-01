use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
#[cfg(any(target_family = "wasm", test))]
use std::sync::Arc;
use std::sync::Mutex;

use bern::media::MediaSource;
use misa_rin_formats::bucket_plaid::{BucketPlaidPreset, BucketTexturesFile};
use misa_rin_formats::export::{decode_bitmap_image, encode_png_rgba, rasterize_svg};
use misa_rin_protocol::misarin::PluginSource;
use serde_json::Value;

fn parse_plugin_bucket_textures(raw: &str, plugin_id: &str) -> Vec<BucketPlaidPreset> {
    let Ok(mut file) = BucketTexturesFile::from_json_str(raw) else {
        return Vec::new();
    };
    file.sanitize();
    for preset in &mut file.presets {
        preset.plugin_id = Some(plugin_id.to_string());
        preset.is_custom = false;
    }
    file.presets
}

use crate::mem_images;
#[cfg(any(target_family = "wasm", test))]
use crate::plugin_store::StoreListing;

#[cfg(any(target_family = "wasm", test))]
use super::manifest::validate_plugin_manifest;
use super::manifest::{
    PluginManifest, PluginModelManifest, normalize_plugin_asset_rel, supports_scene3d_model,
};
use super::{LoadedPlugin, PersistedPluginsState, is_valid_plugin_id};

fn load_icon_bytes_to_media_source(plugin_id: &str, rel_name: &str, bytes: &[u8]) -> MediaSource {
    load_icon_bytes_to_slot(&format!("plugin/icon/{plugin_id}"), rel_name, bytes)
}

pub(super) fn load_icon_bytes_to_slot(slot: &str, rel_name: &str, bytes: &[u8]) -> MediaSource {
    let lower = rel_name.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        if let Ok(decoded) = rasterize_svg(bytes, Some(64)) {
            if let Ok(png) = encode_png_rgba(&decoded.rgba, decoded.width, decoded.height) {
                return mem_images::put_png(slot, png);
            }
        }
        return mem_images::blank_placeholder();
    }
    if lower.ends_with(".png") && bytes.starts_with(b"\x89PNG") {
        return mem_images::put_png(slot, bytes.to_vec());
    }
    if let Ok(decoded) = decode_bitmap_image(bytes) {
        if let Ok(png) = encode_png_rgba(&decoded.rgba, decoded.width, decoded.height) {
            return mem_images::put_png(slot, png);
        }
    }
    mem_images::blank_placeholder()
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn find_manifest_in_dir(dir: &Path) -> Option<PathBuf> {
    for name in ["pack.json", "plugin.json"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn scan_plugin_dir(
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
        let Some(manifest_path) = find_manifest_in_dir(&dir) else {
            continue;
        };
        let Ok(manifest_text) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(mut manifest) = serde_json::from_str::<PluginManifest>(&manifest_text) else {
            continue;
        };
        manifest.normalize();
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

        let bucket_textures = manifest
            .bucket_textures
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|rel| safe_join(&dir, rel))
            .filter(|p| p.is_file())
            .and_then(|p| std::fs::read_to_string(&p).ok())
            .map(|raw| parse_plugin_bucket_textures(&raw, &manifest.id))
            .unwrap_or_default();

        let (entry_source, has_error, error_message) =
            if manifest.is_asset_only_package() && manifest.entry.trim().is_empty() {
                (String::new(), false, String::new())
            } else {
                match safe_join(&dir, &manifest.entry) {
                    Some(entry_path) if entry_path.is_file() => {
                        match std::fs::read_to_string(&entry_path) {
                            Ok(src) => (src, false, String::new()),
                            Err(e) => (String::new(), true, format!("读取插件脚本失败: {e}")),
                        }
                    }
                    _ if !bucket_textures.is_empty() && manifest.main.trim().is_empty() => {
                        (String::new(), false, String::new())
                    }
                    _ => (
                        String::new(),
                        true,
                        format!("插件入口文件不存在: {}", manifest.entry),
                    ),
                }
            };

        let brush_lang_json = manifest
            .brush_i18n
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|rel| safe_join(&dir, rel))
            .filter(|p| p.is_file())
            .or_else(|| {
                let default_path = dir.join("brush_lang.json");
                default_path.is_file().then_some(default_path)
            })
            .and_then(|p| std::fs::read(&p).ok());

        let palette_lang_table = manifest
            .palette_i18n
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|rel| safe_join(&dir, rel))
            .filter(|p| p.is_file())
            .or_else(|| {
                let default_path = dir.join("palette_lang.json");
                default_path.is_file().then_some(default_path)
            })
            .and_then(|p| std::fs::read(&p).ok())
            .and_then(|raw| {
                misa_rin_formats::palette::PackPaletteLocalizationTable::from_json_bytes(&raw).ok()
            })
            .filter(|t| !t.is_empty());

        let scene3d_models = discover_plugin_scene3d_models(&manifest, Some(&dir), None);

        out.push(LoadedPlugin {
            manifest,
            source: source.clone(),
            root_dir: Some(dir),
            assets_vfs: None,
            scene3d_models,
            bucket_textures,
            brush_lang_json,
            palette_lang_table,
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
pub(super) fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let clean = sanitize_archive_rel_path(rel).ok()?;
    if clean.as_os_str().is_empty() {
        return None;
    }
    Some(root.join(clean))
}

#[cfg(any(target_family = "wasm", test))]
pub(super) fn load_plugin_from_zip_bytes(
    bytes: &[u8],
    expected_store: Option<&StoreListing>,
    persisted: &PersistedPluginsState,
) -> Result<LoadedPlugin, String> {
    load_plugin_and_files_from_zip_bytes(bytes, expected_store, persisted).map(|(p, _)| p)
}

#[cfg(any(target_family = "wasm", test))]
pub(super) fn load_plugin_and_files_from_zip_bytes(
    bytes: &[u8],
    expected_store: Option<&StoreListing>,
    persisted: &PersistedPluginsState,
) -> Result<(LoadedPlugin, Vec<(String, Vec<u8>)>), String> {
    use std::io::{Cursor, Read};

    const MAX_FILES: usize = 2048;
    const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| format!("不是有效的 .msr / .zip / .mrplugin 插件包: {e}"))?;
    if archive.len() > MAX_FILES {
        return Err(format!("插件压缩包文件数过多（超过 {MAX_FILES}）"));
    }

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

    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for (i, rel, is_dir) in entry_paths {
        if is_dir {
            continue;
        }
        let stripped = if let Some(ref prefix) = strip_prefix {
            match rel.strip_prefix(prefix) {
                Ok(p) => p.to_path_buf(),
                Err(_) => continue,
            }
        } else {
            rel
        };
        let key = stripped
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("./")
            .to_string();
        if key.is_empty() {
            continue;
        }
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("解压插件文件失败: {e}"))?;
        let mut buf = Vec::with_capacity(entry.size().min(1024 * 1024) as usize);
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取插件文件失败: {e}"))?;
        files.insert(key, buf);
    }

    let enabled = persisted
        .enabled
        .get(&manifest.id)
        .copied()
        .unwrap_or(manifest.default_enabled);

    let icon_url = manifest
        .icon
        .as_deref()
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = files.get(&norm)?;
            Some(load_icon_bytes_to_media_source(&manifest.id, rel, bytes))
        })
        .unwrap_or_else(mem_images::blank_placeholder);

    let bucket_textures = manifest
        .bucket_textures
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let raw = files.get(&norm)?;
            let text = std::str::from_utf8(raw).ok()?;
            Some(parse_plugin_bucket_textures(text, &manifest.id))
        })
        .unwrap_or_default();

    let (entry_source, has_error, error_message) =
        if manifest.is_asset_only_package() && manifest.entry.trim().is_empty() {
            (String::new(), false, String::new())
        } else {
            let entry_key = sanitize_archive_rel_path(&manifest.entry)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"));
            match entry_key.as_deref().and_then(|k| files.get(k)) {
                Some(raw) => match String::from_utf8(raw.clone()) {
                    Ok(src) => (src, false, String::new()),
                    Err(e) => (String::new(), true, format!("解码插件脚本 UTF-8 失败: {e}")),
                },
                None if !bucket_textures.is_empty() && manifest.main.trim().is_empty() => {
                    (String::new(), false, String::new())
                }
                None => (
                    String::new(),
                    true,
                    format!("插件入口文件不存在: {}", manifest.entry),
                ),
            }
        };

    let brush_lang_json = manifest
        .brush_i18n
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            files.get(&norm).cloned()
        })
        .or_else(|| files.get("brush_lang.json").cloned());

    let palette_lang_table = manifest
        .palette_i18n
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|rel| {
            let norm = sanitize_archive_rel_path(rel)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            files.get(&norm).cloned()
        })
        .or_else(|| files.get("palette_lang.json").cloned())
        .and_then(|raw| {
            misa_rin_formats::palette::PackPaletteLocalizationTable::from_json_bytes(&raw).ok()
        })
        .filter(|t| !t.is_empty());

    let extracted_files: Vec<(String, Vec<u8>)> =
        files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

    let mut assets_map: HashMap<String, Vec<u8>> = HashMap::new();
    for (k, v) in files {
        if let Some(rest) = k.strip_prefix("assets/") {
            if !rest.is_empty() {
                assets_map.insert(rest.to_string(), v);
            }
        }
    }
    let assets_vfs = if assets_map.is_empty() {
        None
    } else {
        Some(Arc::new(assets_map))
    };

    let scene3d_models = discover_plugin_scene3d_models(&manifest, None, assets_vfs.as_deref());

    Ok((
        LoadedPlugin {
            manifest,
            source: PluginSource::User,
            root_dir: None,
            assets_vfs,
            scene3d_models,
            bucket_textures,
            brush_lang_json,
            palette_lang_table,
            entry_source,
            icon_url,
            enabled,
            has_error,
            error_message,
            runtime: Mutex::new(None),
        },
        extracted_files,
    ))
}

fn read_meta_display_name(bytes: &[u8]) -> Option<String> {
    let val: Value = serde_json::from_slice(bytes).ok()?;
    val.get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg(not(target_family = "wasm"))]
fn collect_glb_rel_paths_in_dir(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_glb_rel_paths_in_dir(base, &path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
        {
            if let Ok(rel) = path.strip_prefix(base) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if !rel_str.is_empty() {
                    out.push(rel_str);
                }
            }
        }
    }
}

fn discover_plugin_scene3d_models(
    manifest: &PluginManifest,
    root_dir: Option<&Path>,
    assets_vfs: Option<&HashMap<String, Vec<u8>>>,
) -> Vec<PluginModelManifest> {
    let has_asset = |rel: &str| -> bool {
        let trimmed = normalize_plugin_asset_rel(rel);
        if trimmed.is_empty()
            || trimmed
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return false;
        }
        if let Some(vfs) = assets_vfs {
            if vfs.contains_key(&trimmed) || vfs.contains_key(&format!("assets/{trimmed}")) {
                return true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(dir) = root_dir {
            if dir.join("assets").join(&trimmed).is_file() {
                return true;
            }
        }
        false
    };

    let read_small_asset = |rel: &str| -> Option<Vec<u8>> {
        let trimmed = normalize_plugin_asset_rel(rel);
        if trimmed.is_empty()
            || trimmed
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return None;
        }
        if let Some(vfs) = assets_vfs {
            if let Some(b) = vfs
                .get(&trimmed)
                .or_else(|| vfs.get(&format!("assets/{trimmed}")))
            {
                return Some(b.clone());
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(dir) = root_dir {
            let candidate = dir.join("assets").join(&trimmed);
            if candidate.is_file() {
                return std::fs::read(candidate).ok();
            }
        }
        None
    };

    // 1. Prefer explicit `models` declared in `pack.json`.
    if !manifest.models.is_empty() {
        let mut out = Vec::new();
        for m in &manifest.models {
            if !supports_scene3d_model(&manifest.id, &m.asset_rel_path)
                || !has_asset(&m.asset_rel_path)
            {
                continue;
            }
            let asset_norm = normalize_plugin_asset_rel(&m.asset_rel_path);
            let meta_rel = if !m.meta_rel_path.trim().is_empty() {
                let norm = normalize_plugin_asset_rel(&m.meta_rel_path);
                if has_asset(&norm) {
                    format!("assets/{norm}")
                } else {
                    String::new()
                }
            } else {
                let stem = asset_norm.strip_suffix(".glb").unwrap_or(&asset_norm);
                let guess = format!("{stem}_meta.json");
                if has_asset(&guess) {
                    format!("assets/{guess}")
                } else {
                    String::new()
                }
            };
            let id = if !m.id.trim().is_empty() {
                m.id.trim().to_string()
            } else {
                Path::new(&asset_norm)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("model")
                    .to_string()
            };
            let label = if !m.label.trim().is_empty() {
                m.label.trim().to_string()
            } else if !meta_rel.is_empty() {
                read_small_asset(&meta_rel)
                    .as_deref()
                    .and_then(read_meta_display_name)
                    .unwrap_or_else(|| id.clone())
            } else {
                id.clone()
            };
            out.push(PluginModelManifest {
                id,
                label,
                asset_rel_path: format!("assets/{asset_norm}"),
                meta_rel_path: meta_rel,
                default: m.default,
            });
        }
        if !out.is_empty() {
            return out;
        }
    }

    // 2. Fallback: auto-discover `.glb` files in `assets/` (works for existing v2.0.0 packs too).
    let mut glbs = Vec::new();
    if let Some(vfs) = assets_vfs {
        for key in vfs.keys() {
            let norm = normalize_plugin_asset_rel(key);
            if norm.to_ascii_lowercase().ends_with(".glb") && !glbs.contains(&norm) {
                glbs.push(norm);
            }
        }
    }
    #[cfg(not(target_family = "wasm"))]
    if let Some(dir) = root_dir {
        let assets_dir = dir.join("assets");
        if assets_dir.is_dir() {
            let mut disk_glbs = Vec::new();
            collect_glb_rel_paths_in_dir(&assets_dir, &assets_dir, &mut disk_glbs);
            for rel in disk_glbs {
                if !glbs.contains(&rel) {
                    glbs.push(rel);
                }
            }
        }
    }

    glbs.retain(|path| supports_scene3d_model(&manifest.id, path));
    // Put classic anime head first when present so default ordering stays intuitive.
    glbs.sort_by(|a, b| {
        let a_pri = if a.to_ascii_lowercase().contains("anime_female_head") {
            0u8
        } else {
            1u8
        };
        let b_pri = if b.to_ascii_lowercase().contains("anime_female_head") {
            0u8
        } else {
            1u8
        };
        a_pri.cmp(&b_pri).then_with(|| a.cmp(b))
    });

    glbs.into_iter()
        .enumerate()
        .map(|(idx, rel)| {
            let stem = rel.strip_suffix(".glb").unwrap_or(&rel);
            let id = Path::new(&rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("model")
                .to_string();
            let guess_meta = format!("{stem}_meta.json");
            let meta_rel = if has_asset(&guess_meta) {
                format!("assets/{guess_meta}")
            } else {
                String::new()
            };
            let label = if !meta_rel.is_empty() {
                read_small_asset(&meta_rel)
                    .as_deref()
                    .and_then(read_meta_display_name)
                    .unwrap_or_else(|| id.clone())
            } else {
                id.clone()
            };
            PluginModelManifest {
                id,
                label,
                asset_rel_path: format!("assets/{rel}"),
                meta_rel_path: meta_rel,
                default: idx == 0,
            }
        })
        .collect()
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn collect_dir_files_recursive(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, Vec<u8>)>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_dir_files_recursive(root, &path, out);
        } else if path.is_file() {
            if let (Ok(rel), Ok(bytes)) = (path.strip_prefix(root), std::fs::read(&path)) {
                out.push((rel.to_string_lossy().replace('\\', "/"), bytes));
            }
        }
    }
}

pub(super) fn sanitize_archive_rel_path(raw: &str) -> Result<PathBuf, String> {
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
pub(super) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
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
