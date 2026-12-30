//! Brush tip/pattern resolution, KPP/MYB/MRB/bundle import, brush pack plugin sync, and preset conversion.

use super::*;

impl CoreState {
    pub(super) fn resolve_active_brush_tip(&mut self) -> Option<ResolvedBrushTip> {
        let sel = self.brush_library.selected_id();
        let shape_id_owned = {
            let preset = self.brush_library.presets().iter().find(|p| p.id == sel);
            let shape_id = preset
                .and_then(|p| p.shape_id.as_deref())
                .or_else(|| preset.map(|p| p.shape.as_id()))
                .unwrap_or("circle");
            if matches!(shape_id, "circle" | "triangle" | "square" | "star") {
                return None;
            }
            shape_id.to_string()
        };
        let raster = self
            .brush_library
            .shape_library_mut()
            .load_raster(&shape_id_owned, Some(128))
            .ok()?;
        let packed0 = raster.packed_mask();
        let mut extra_masks = Vec::new();
        if !raster.extra_frames.is_empty() {
            extra_masks.push((raster.width, raster.height, packed0.clone()));
            for (fw, fh, fa, fs) in &raster.extra_frames {
                let n = fa.len().min(fs.len());
                let mut packed = Vec::with_capacity(n * 2);
                for i in 0..n {
                    packed.push(fa[i]);
                    packed.push(fs[i]);
                }
                extra_masks.push((*fw, *fh, packed));
            }
        }
        let rgba_tip = raster
            .rgba
            .as_ref()
            .map(|px| (raster.width, raster.height, px.clone()));
        Some(ResolvedBrushTip {
            custom_mask: (raster.width, raster.height, packed0),
            rgba_tip,
            extra_masks,
            frame_selection_mode: raster.frame_selection_mode,
        })
    }

    pub(super) fn resolve_active_custom_brush_mask(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        self.resolve_active_brush_tip().map(|tip| tip.custom_mask)
    }

    pub(super) fn resolve_active_masked_brush_mask(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let sel = self.brush_library.selected_id();
        let shape_id_owned = {
            let preset = self.brush_library.presets().iter().find(|p| p.id == sel)?;
            if !preset.masked_brush_enabled {
                return None;
            }
            let shape_id = preset.masked_brush_shape_id.as_deref()?;
            if matches!(shape_id, "" | "circle" | "triangle" | "square" | "star") {
                return None;
            }
            shape_id.to_string()
        };
        let raster = self
            .brush_library
            .shape_library_mut()
            .load_raster(&shape_id_owned, Some(128))
            .ok()?;
        Some((raster.width, raster.height, raster.packed_mask()))
    }

    pub(super) fn resolve_active_pattern_raster(&self) -> Option<(u32, u32, Vec<u8>)> {
        let sel = self.brush_library.selected_id();
        let preset = self.brush_library.presets().iter().find(|p| p.id == sel)?;
        if !preset.pattern_enabled {
            return None;
        }
        let pid = preset.pattern_id.as_deref().unwrap_or("paper_fine");
        let raster = self
            .pattern_library
            .get_raster(pid)
            .or_else(|| self.pattern_library.get_raster("paper_fine"))?;
        Some((raster.width, raster.height, raster.gray.clone()))
    }

    pub(super) fn import_mrb_bytes_with_pack(
        &mut self,
        bytes: &[u8],
        pack_tag: Option<(&str, &str)>,
    ) -> Result<BrushPreset, String> {
        if let Some((pack_id, pack_name)) = pack_tag {
            let mut pkg = BrushPackageCodec::decode(bytes).map_err(|e| e.to_string())?;
            pkg.preset.pack_id = Some(pack_id.to_string());
            pkg.preset.pack_name = Some(pack_name.to_string());
            let tagged_bytes = BrushPackageCodec::encode_with_masked_shape(
                &pkg.preset,
                pkg.shape_bytes.as_deref(),
                pkg.shape_file_name.as_deref(),
                pkg.shape_type,
                pkg.masked_shape_bytes.as_deref(),
                pkg.masked_shape_file_name.as_deref(),
                pkg.masked_shape_type,
                pkg.localizations.as_ref(),
                pkg.localization_file_name.as_deref(),
                true,
            )
            .map_err(|e| e.to_string())?;
            return self
                .brush_library
                .import_mrb_bytes(&tagged_bytes)
                .map_err(|e| e.to_string());
        }
        self.brush_library
            .import_mrb_bytes(bytes)
            .map_err(|e| e.to_string())
    }

    pub fn import_kpp_bytes_into_library(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
    ) -> Result<(BrushPreset, Vec<String>), String> {
        self.import_kpp_bytes_into_library_with_pack(bytes, file_name, extra_resources, None)
    }

    pub(super) fn import_kpp_bytes_into_library_with_pack(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
        pack_tag: Option<(&str, &str)>,
    ) -> Result<(BrushPreset, Vec<String>), String> {
        let mut used_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let mut used_names: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let res = convert_kpp_bytes_to_mrb_with_resources(
            bytes,
            file_name,
            extra_resources,
            &mut used_ids,
            &mut used_names,
        )?;
        let mut preset = self.import_mrb_bytes_with_pack(&res.package_bytes, pack_tag)?;
        if let Some((pat_name, pat_bytes)) = res.embedded_pattern_png {
            if let Ok(pat_def) = self
                .pattern_library
                .import_pattern_bytes(&pat_name, &pat_bytes)
            {
                preset.pattern_id = Some(pat_def.id);
                if let Ok(updated) = self.brush_library.save_preset(preset.clone()) {
                    preset = updated;
                }
            }
        }
        Ok((preset, res.warnings))
    }

    pub fn import_myb_bytes_into_library(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
    ) -> Result<BrushPreset, String> {
        self.import_myb_bytes_into_library_with_pack(bytes, file_name, None)
    }

    pub(super) fn import_myb_bytes_into_library_with_pack(
        &mut self,
        bytes: &[u8],
        file_name: Option<&str>,
        pack_tag: Option<(&str, &str)>,
    ) -> Result<BrushPreset, String> {
        let mut used_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let mut used_names: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let res = convert_myb_bytes_to_mrb(bytes, file_name, &mut used_ids, &mut used_names)?;
        self.import_mrb_bytes_with_pack(&res.package_bytes, pack_tag)
    }

    pub fn import_kpp_bundle_bytes_into_library(
        &mut self,
        bytes: &[u8],
        bundle_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
    ) -> Result<(Vec<BrushPreset>, usize, Vec<String>), String> {
        self.import_kpp_bundle_bytes_into_library_with_pack(
            bytes,
            bundle_name,
            extra_resources,
            None,
        )
    }

    pub(super) fn import_kpp_bundle_bytes_into_library_with_pack(
        &mut self,
        bytes: &[u8],
        bundle_name: Option<&str>,
        extra_resources: Option<&PresetExternalResources>,
        pack_tag: Option<(&str, &str)>,
    ) -> Result<(Vec<BrushPreset>, usize, Vec<String>), String> {
        let mut used_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.id.clone())
            .collect();
        let mut used_names: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let res = import_kpp_bundle_bytes(
            bytes,
            bundle_name,
            extra_resources,
            &mut used_ids,
            &mut used_names,
        )?;
        let mut patterns_imported = 0usize;
        let mut pattern_name_map: HashMap<String, String> = HashMap::new();
        for (pat_name, pat_bytes) in &res.patterns {
            if let Ok(pat_def) = self
                .pattern_library
                .import_pattern_bytes(pat_name, pat_bytes)
            {
                patterns_imported += 1;
                pattern_name_map.insert(pat_name.to_ascii_lowercase(), pat_def.id.clone());
                if let Some(stem) = Path::new(pat_name).file_stem().and_then(|s| s.to_str()) {
                    pattern_name_map.insert(stem.to_ascii_lowercase(), pat_def.id);
                }
            }
        }
        let mut imported = Vec::with_capacity(res.presets.len());
        for item in res.presets {
            let Ok(mut preset) = self.import_mrb_bytes_with_pack(&item.package_bytes, pack_tag)
            else {
                continue;
            };
            if let Some((pat_name, pat_bytes)) = item.embedded_pattern_png {
                let lower = pat_name.to_ascii_lowercase();
                let stem = Path::new(&pat_name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let resolved_pid = pattern_name_map
                    .get(&lower)
                    .or_else(|| pattern_name_map.get(&stem))
                    .cloned()
                    .or_else(|| {
                        self.pattern_library
                            .import_pattern_bytes(&pat_name, &pat_bytes)
                            .ok()
                            .map(|d| {
                                patterns_imported += 1;
                                pattern_name_map.insert(lower, d.id.clone());
                                if !stem.is_empty() {
                                    pattern_name_map.insert(stem, d.id.clone());
                                }
                                d.id
                            })
                    });
                if let Some(pid) = resolved_pid {
                    preset.pattern_id = Some(pid);
                    if let Ok(updated) = self.brush_library.save_preset(preset.clone()) {
                        preset = updated;
                    }
                }
            }
            imported.push(preset);
        }
        Ok((imported, patterns_imported, res.warnings))
    }

    pub fn import_pending_plugin_brushes(
        &mut self,
        pending: Vec<PendingBrushPackageImport>,
    ) -> usize {
        if pending.is_empty() {
            return 0;
        }
        let mut total_imported = 0usize;
        let mut any_patterns = false;
        let mut last_imported_id: Option<String> = None;
        let mut last_pack_title = String::new();

        for pkg in pending {
            let pack_tag = Some((pkg.plugin_id.as_str(), pkg.title.as_str()));
            // Replace any previously mounted presets from this same pack id before importing.
            let stale_ids: Vec<String> = self
                .brush_library
                .presets()
                .iter()
                .filter(|p| {
                    p.pack_id.as_deref() == Some(pkg.plugin_id.as_str())
                        && !self.brush_library.is_built_in(&p.id)
                })
                .map(|p| p.id.clone())
                .collect();
            for stale_id in stale_ids {
                let _ = self.brush_library.remove_preset(&stale_id);
            }

            last_pack_title = pkg.title.clone();
            let mut resources = PresetExternalResources::new();
            for (name, data) in &pkg.external_brushes {
                resources.insert_brush(name, data.clone());
            }
            for (name, data) in &pkg.external_patterns {
                resources.insert_pattern(name, data.clone());
                if self
                    .pattern_library
                    .import_pattern_bytes(name, data)
                    .is_ok()
                {
                    any_patterns = true;
                }
            }
            #[cfg(not(target_family = "wasm"))]
            resources.merge_from(env_external_brush_resources());

            for (rel_path, data) in &pkg.brush_files {
                let lower = rel_path.to_ascii_lowercase();
                let fname = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
                if lower.ends_with(".mrb") {
                    if let Ok(preset) = self.import_mrb_bytes_with_pack(data, pack_tag) {
                        last_imported_id = Some(preset.id);
                        total_imported += 1;
                    }
                } else if lower.ends_with(".kpp") {
                    if let Ok((preset, _)) = self.import_kpp_bytes_into_library_with_pack(
                        data,
                        Some(fname),
                        Some(&resources),
                        pack_tag,
                    ) {
                        if preset.pattern_enabled {
                            any_patterns = true;
                        }
                        last_imported_id = Some(preset.id);
                        total_imported += 1;
                    }
                } else if lower.ends_with(".bundle") {
                    if let Ok((presets, pat_cnt, _)) = self
                        .import_kpp_bundle_bytes_into_library_with_pack(
                            data,
                            Some(fname),
                            Some(&resources),
                            pack_tag,
                        )
                    {
                        if pat_cnt > 0 {
                            any_patterns = true;
                        }
                        if let Some(last) = presets.last() {
                            last_imported_id = Some(last.id.clone());
                        }
                        total_imported += presets.len();
                    }
                } else if lower.ends_with(".myb") {
                    if let Ok(preset) =
                        self.import_myb_bytes_into_library_with_pack(data, Some(fname), pack_tag)
                    {
                        last_imported_id = Some(preset.id);
                        total_imported += 1;
                    }
                }
            }
        }

        if any_patterns {
            self.refresh_brush_pattern_previews();
        }
        if let Some(sel_id) = last_imported_id {
            self.brush_library.select_preset(&sel_id);
            let preset = self.active_brush_preset();
            self.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            self.sync_brush_editor_draft_from_id(&sel_id);
            self.save_brush_library_state_wasm_if_needed();
            self.status_notice = format!(
                "已从笔刷包「{}」导入 {} 个笔刷",
                last_pack_title, total_imported
            );
        }
        total_imported
    }

    /// Synchronize `brush_library` with installed & enabled brush pack plugins:
    /// - Removes presets belonging to disabled or uninstalled `pack_id`s (preserving built-in & user brushes).
    /// - Imports pending newly-installed brush packs and mounts any enabled brush pack whose presets
    ///   are not yet present in `brush_library` (skipping already-mounted enabled packs for fast startup).
    /// Returns the number of newly mounted presets.
    pub fn sync_brush_pack_plugins(&mut self) -> usize {
        self.sync_pack_brush_localizations();
        let pending = self.plugins.take_pending_brush_imports();
        let pending_ids: std::collections::HashSet<String> =
            pending.iter().map(|p| p.plugin_id.clone()).collect();

        let installed_packs = self.plugins.installed_brush_packs();
        let enabled_pack_ids: std::collections::HashSet<String> = installed_packs
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.plugin_id.clone())
            .collect();

        // 1. Remove presets belonging to disabled, uninstalled, or re-installed packs.
        let remove_ids: Vec<String> = self
            .brush_library
            .presets()
            .iter()
            .filter(|p| {
                !self.brush_library.is_built_in(&p.id)
                    && p.pack_id.as_deref().is_some_and(|pid| {
                        !enabled_pack_ids.contains(pid) || pending_ids.contains(pid)
                    })
            })
            .map(|p| p.id.clone())
            .collect();

        let mut removed_any = false;
        for id in remove_ids {
            if self.brush_library.remove_preset(&id).unwrap_or(false) {
                removed_any = true;
            }
        }

        // 2. Collect brush packs to mount: newly-installed enabled packs + any enabled pack
        //    not yet mounted in `brush_library` (skip already-mounted enabled packs for instant boot).
        let mut to_import: Vec<PendingBrushPackageImport> = Vec::new();
        for pkg in pending {
            if enabled_pack_ids.contains(&pkg.plugin_id) {
                to_import.push(pkg);
            }
        }

        let mounted_pack_ids: std::collections::HashSet<String> = self
            .brush_library
            .presets()
            .iter()
            .filter_map(|p| p.pack_id.clone())
            .collect();

        for pack in &installed_packs {
            if !pack.enabled || pending_ids.contains(&pack.plugin_id) {
                continue;
            }
            if mounted_pack_ids.contains(&pack.plugin_id) {
                continue;
            }
            if let Some(import_payload) = self.plugins.load_brush_package_import(&pack.plugin_id) {
                to_import.push(import_payload);
            }
        }

        let imported = self.import_pending_plugin_brushes(to_import);
        if removed_any && imported == 0 {
            let sel_id = self.brush_library.selected_id().to_string();
            let preset = self.active_brush_preset();
            self.prefs.pen_antialias_level = preset.antialias_level.clamp(0, 9) as u8;
            self.sync_brush_editor_draft_from_id(&sel_id);
            self.save_brush_library_state_wasm_if_needed();
        }
        imported
    }

    pub fn drain_and_import_pending_plugin_brushes(&mut self) -> usize {
        self.sync_brush_pack_plugins()
    }
}

pub(super) fn encode_base64_standard(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn scan_external_brush_dir_resources(
    dir: &Path,
    resources: &mut PresetExternalResources,
) {
    let brushes_dir = dir.join("brushes");
    if let Ok(entries) = std::fs::read_dir(&brushes_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), std::fs::read(&p))
                {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".gbr")
                        || lower.ends_with(".gih")
                        || lower.ends_with(".png")
                        || lower.ends_with(".svg")
                    {
                        resources.insert_brush(name, bytes);
                    }
                }
            }
        }
    }
    let patterns_dir = dir.join("patterns");
    if let Ok(entries) = std::fs::read_dir(&patterns_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), std::fs::read(&p))
                {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".pat")
                        || lower.ends_with(".png")
                        || lower.ends_with(".jpg")
                        || lower.ends_with(".jpeg")
                        || lower.ends_with(".bmp")
                        || lower.ends_with(".webp")
                    {
                        resources.insert_pattern(name, bytes);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn scan_external_bundle_resources(
    bundle_path: &Path,
    resources: &mut PresetExternalResources,
) {
    use std::io::Read;
    let Ok(bytes) = std::fs::read(bundle_path) else {
        return;
    };
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(&bytes)) else {
        return;
    };
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let lower = name.to_ascii_lowercase();
        let is_brush = lower.starts_with("brushes/")
            && (lower.ends_with(".gbr")
                || lower.ends_with(".gih")
                || lower.ends_with(".png")
                || lower.ends_with(".svg"));
        let is_pat = lower.starts_with("patterns/")
            && (lower.ends_with(".pat")
                || lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".bmp")
                || lower.ends_with(".webp"));
        if !is_brush && !is_pat {
            continue;
        }
        let mut data = Vec::new();
        if entry.read_to_end(&mut data).is_ok() {
            if is_brush {
                resources.insert_brush(&name, data);
            } else {
                resources.insert_pattern(&name, data);
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn env_external_brush_resources() -> &'static PresetExternalResources {
    static ENV_BRUSH_RES: OnceLock<PresetExternalResources> = OnceLock::new();
    ENV_BRUSH_RES.get_or_init(|| {
        let mut res = PresetExternalResources::new();
        if let Ok(raw_root) = std::env::var("MISARIN_EXTERNAL_BRUSH_PACKS_DIR") {
            let trimmed = raw_root.trim();
            if !trimmed.is_empty() {
                let root = Path::new(trimmed);
                if root.is_dir() {
                    scan_external_brush_dir_resources(root, &mut res);
                    let bundles_dir = root.join("bundles");
                    if let Ok(entries) = std::fs::read_dir(&bundles_dir) {
                        let mut paths: Vec<PathBuf> = entries
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| {
                                p.is_file()
                                    && p.extension()
                                        .and_then(|e| e.to_str())
                                        .is_some_and(|e| e.eq_ignore_ascii_case("bundle"))
                            })
                            .collect();
                        paths.sort();
                        for bp in paths {
                            scan_external_bundle_resources(&bp, &mut res);
                        }
                    }
                }
            }
        }
        res
    })
}

/// Collect external brush tips (`brushes/`) and patterns (`patterns/`) around `source_path`
/// (same directory, parent directory, and optional `MISARIN_EXTERNAL_BRUSH_PACKS_DIR`).
pub fn collect_external_brush_resources_for_path(
    source_path: Option<&Path>,
) -> PresetExternalResources {
    let mut res = PresetExternalResources::new();
    #[cfg(not(target_family = "wasm"))]
    {
        if let Some(p) = source_path {
            let base_dir = if p.is_dir() {
                p
            } else {
                p.parent().unwrap_or(p)
            };
            scan_external_brush_dir_resources(base_dir, &mut res);
            if let Some(parent) = base_dir.parent() {
                scan_external_brush_dir_resources(parent, &mut res);
            }
        }
        res.merge_from(env_external_brush_resources());
    }
    #[cfg(target_family = "wasm")]
    let _ = source_path;
    res
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn collect_upload_dir_files(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_upload_dir_files(root, &path, out);
        } else if path.is_file() {
            if let (Ok(rel), Ok(bytes)) = (path.strip_prefix(root), std::fs::read(&path)) {
                out.push((rel.to_string_lossy().replace('\\', "/"), bytes));
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn collect_companion_brush_resources(
    parent_dir: &Path,
    kpp_bytes: &[u8],
    pack_files: &mut BTreeMap<String, Vec<u8>>,
) {
    let mut dirs_to_check = vec![parent_dir.to_path_buf()];
    if let Some(gp) = parent_dir.parent() {
        dirs_to_check.push(gp.to_path_buf());
    }
    let kpp_text = String::from_utf8_lossy(kpp_bytes);
    for base in dirs_to_check {
        for (sub, exts) in [
            ("brushes", &[".gbr", ".gih", ".png", ".svg"][..]),
            (
                "patterns",
                &[".pat", ".png", ".jpg", ".jpeg", ".bmp", ".webp"][..],
            ),
        ] {
            let dir = base.join(sub);
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            let include_all = files.len() <= 16;
            for p in files {
                let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if !exts.iter().any(|e| lower.ends_with(e)) {
                    continue;
                }
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if !include_all
                    && !kpp_text.contains(name)
                    && (stem.is_empty() || !kpp_text.contains(stem))
                {
                    continue;
                }
                let key = format!("{sub}/{name}");
                if !pack_files.contains_key(&key) {
                    if let Ok(data) = std::fs::read(&p) {
                        pack_files.insert(key, data);
                    }
                }
            }
        }
    }
}

pub fn brush_shape_to_proto(s: BrushShape) -> BrushShapeKind {
    match s {
        BrushShape::Circle => BrushShapeKind::Circle,
        BrushShape::Triangle => BrushShapeKind::Triangle,
        BrushShape::Square => BrushShapeKind::Square,
        BrushShape::Star => BrushShapeKind::Star,
    }
}

pub fn brush_shape_from_proto(s: BrushShapeKind) -> BrushShape {
    match s {
        BrushShapeKind::Circle => BrushShape::Circle,
        BrushShapeKind::Triangle => BrushShape::Triangle,
        BrushShapeKind::Square => BrushShape::Square,
        BrushShapeKind::Star => BrushShape::Star,
    }
}

pub fn brush_preset_to_info(p: &BrushPreset, is_builtin: bool) -> BrushPresetInfo {
    BrushPresetInfo {
        id: p.id.clone(),
        name: p.name.clone(),
        is_builtin,
        shape: brush_shape_to_proto(p.shape),
        shape_id: p.resolved_shape_id(),
        author: p.author.clone().unwrap_or_default(),
        version: p.version.clone().unwrap_or_default(),
        spacing: p.spacing,
        hardness: p.hardness,
        flow: p.flow,
        scatter: p.scatter,
        random_rotation: p.random_rotation,
        smooth_rotation: p.smooth_rotation,
        rotation_jitter: p.rotation_jitter,
        antialias_level: p.antialias_level as i64,
        hollow_enabled: p.hollow_enabled,
        hollow_ratio: p.hollow_ratio,
        hollow_erase_occluded_parts: p.hollow_erase_occluded_parts,
        auto_sharp_taper: p.auto_sharp_taper,
        snap_to_pixel: p.snap_to_pixel,
        screentone_enabled: p.screentone_enabled,
        screentone_spacing: p.screentone_spacing,
        screentone_dot_size: p.screentone_dot_size,
        screentone_rotation: p.screentone_rotation,
        screentone_softness: p.screentone_softness,
        screentone_shape: brush_shape_to_proto(p.screentone_shape),
        ratio: p.ratio,
        hfade: p.hfade,
        vfade: p.vfade,
        spikes: p.spikes as i64,
        density: p.density,
        randomness: p.randomness,
        use_auto_spacing: p.use_auto_spacing,
        auto_spacing_coeff: p.auto_spacing_coeff,
        isotropic_spacing: p.isotropic_spacing,
        paint_mode: p.paint_mode as i64,
        creamy_alpha_darken: p.creamy_alpha_darken,
        opacity: p.opacity,
        size_dynamics_enabled: p.size_dynamics_enabled,
        size_curve: p.size_curve.clone(),
        size_sensor: p.size_sensor.clone(),
        opacity_dynamics_enabled: p.opacity_dynamics_enabled,
        opacity_curve: p.opacity_curve.clone(),
        opacity_sensor: p.opacity_sensor.clone(),
        flow_dynamics_enabled: p.flow_dynamics_enabled,
        flow_curve: p.flow_curve.clone(),
        flow_sensor: p.flow_sensor.clone(),
        softness_dynamics_enabled: p.softness_dynamics_enabled,
        softness_curve: p.softness_curve.clone(),
        softness_sensor: p.softness_sensor.clone(),
        rotation_dynamics_enabled: p.rotation_dynamics_enabled,
        rotation_curve: p.rotation_curve.clone(),
        rotation_sensor: p.rotation_sensor.clone(),
        ratio_dynamics_enabled: p.ratio_dynamics_enabled,
        ratio_curve: p.ratio_curve.clone(),
        ratio_sensor: p.ratio_sensor.clone(),
        curve_combine_mode: p.curve_combine_mode as i64,
        blend_mode: blend_from_rin(p.blend_mode),
        masked_brush_enabled: p.masked_brush_enabled,
        masked_brush_shape: p.masked_brush_shape as i64,
        masked_brush_shape_id: p.masked_brush_shape_id.clone().unwrap_or_default(),
        masked_brush_size_scale: p.masked_brush_size_scale,
        masked_brush_hardness: p.masked_brush_hardness,
        masked_brush_ratio: p.masked_brush_ratio,
        masked_brush_rotation: p.masked_brush_rotation,
        masked_brush_rotation_jitter: p.masked_brush_rotation_jitter,
        masked_brush_scatter: p.masked_brush_scatter,
        masked_brush_blend_mode: p.masked_brush_blend_mode as i64,
        masked_brush_opacity: p.masked_brush_opacity,
        pattern_enabled: p.pattern_enabled,
        pattern_id: p.pattern_id.clone().unwrap_or_default(),
        pattern_scale: p.pattern_scale,
        pattern_strength: p.pattern_strength,
        pattern_mode: p.pattern_mode as i64,
        pattern_invert: p.pattern_invert,
        spacing_dynamics_enabled: p.spacing_dynamics_enabled,
        spacing_curve: p.spacing_curve.clone(),
        spacing_sensor: p.spacing_sensor.clone(),
        scatter_dynamics_enabled: p.scatter_dynamics_enabled,
        scatter_curve: p.scatter_curve.clone(),
        scatter_sensor: p.scatter_sensor.clone(),
        color_dynamics_enabled: p.color_dynamics_enabled,
        hue_jitter: p.hue_jitter,
        saturation_jitter: p.saturation_jitter,
        value_jitter: p.value_jitter,
        hue_dynamics_enabled: p.hue_dynamics_enabled,
        hue_curve: p.hue_curve.clone(),
        hue_sensor: p.hue_sensor.clone(),
        saturation_dynamics_enabled: p.saturation_dynamics_enabled,
        saturation_curve: p.saturation_curve.clone(),
        saturation_sensor: p.saturation_sensor.clone(),
        value_dynamics_enabled: p.value_dynamics_enabled,
        value_curve: p.value_curve.clone(),
        value_sensor: p.value_sensor.clone(),
        preview_url: mem_images::blank_placeholder(),
        active_preview_url: mem_images::blank_placeholder(),
        is_modified: false,
        is_eraser: p.is_eraser,
        smudge_enabled: p.smudge_enabled,
        smudge_rate: p.smudge_rate,
        color_rate: p.color_rate,
        smudge_dulling: p.smudge_dulling,
        smudge_overlay: p.smudge_overlay,
        source_engine: p.source_engine.clone().unwrap_or_default(),
        pack_id: p.pack_id.clone().unwrap_or_default(),
        pack_name: p.pack_name.clone().unwrap_or_default(),
    }
}

pub fn brush_preset_from_info(info: &BrushPresetInfo) -> BrushPreset {
    BrushPreset {
        id: info.id.clone(),
        name: info.name.clone(),
        shape: brush_shape_from_proto(info.shape.clone()),
        shape_id: if info.shape_id.is_empty() {
            None
        } else {
            Some(info.shape_id.clone())
        },
        author: if info.author.is_empty() {
            None
        } else {
            Some(info.author.clone())
        },
        version: if info.version.is_empty() {
            None
        } else {
            Some(info.version.clone())
        },
        spacing: info.spacing,
        hardness: info.hardness,
        flow: info.flow,
        scatter: info.scatter,
        random_rotation: info.random_rotation,
        smooth_rotation: info.smooth_rotation,
        rotation_jitter: info.rotation_jitter,
        antialias_level: info.antialias_level.clamp(0, 9) as i32,
        hollow_enabled: info.hollow_enabled,
        hollow_ratio: info.hollow_ratio,
        hollow_erase_occluded_parts: info.hollow_erase_occluded_parts,
        auto_sharp_taper: info.auto_sharp_taper,
        snap_to_pixel: info.snap_to_pixel,
        screentone_enabled: info.screentone_enabled,
        screentone_spacing: info.screentone_spacing,
        screentone_dot_size: info.screentone_dot_size,
        screentone_rotation: info.screentone_rotation,
        screentone_softness: info.screentone_softness,
        screentone_shape: brush_shape_from_proto(info.screentone_shape.clone()),
        ratio: info.ratio,
        hfade: info.hfade,
        vfade: info.vfade,
        spikes: info.spikes.clamp(2, 20) as u32,
        density: info.density,
        randomness: info.randomness,
        use_auto_spacing: info.use_auto_spacing,
        auto_spacing_coeff: info.auto_spacing_coeff,
        isotropic_spacing: info.isotropic_spacing,
        paint_mode: info.paint_mode.clamp(0, 1) as u32,
        creamy_alpha_darken: info.creamy_alpha_darken,
        opacity: info.opacity,
        size_dynamics_enabled: info.size_dynamics_enabled,
        size_curve: info.size_curve.clone(),
        size_sensor: info.size_sensor.clone(),
        opacity_dynamics_enabled: info.opacity_dynamics_enabled,
        opacity_curve: info.opacity_curve.clone(),
        opacity_sensor: info.opacity_sensor.clone(),
        flow_dynamics_enabled: info.flow_dynamics_enabled,
        flow_curve: info.flow_curve.clone(),
        flow_sensor: info.flow_sensor.clone(),
        softness_dynamics_enabled: info.softness_dynamics_enabled,
        softness_curve: info.softness_curve.clone(),
        softness_sensor: info.softness_sensor.clone(),
        rotation_dynamics_enabled: info.rotation_dynamics_enabled,
        rotation_curve: info.rotation_curve.clone(),
        rotation_sensor: info.rotation_sensor.clone(),
        ratio_dynamics_enabled: info.ratio_dynamics_enabled,
        ratio_curve: info.ratio_curve.clone(),
        ratio_sensor: info.ratio_sensor.clone(),
        curve_combine_mode: info.curve_combine_mode.clamp(0, 4) as u32,
        blend_mode: blend_to_rin(info.blend_mode.clone()),
        masked_brush_enabled: info.masked_brush_enabled,
        masked_brush_shape: BrushShape::from_u8(info.masked_brush_shape.clamp(0, 3) as u8),
        masked_brush_shape_id: if info.masked_brush_shape_id.trim().is_empty() {
            None
        } else {
            Some(info.masked_brush_shape_id.clone())
        },
        masked_brush_size_scale: info.masked_brush_size_scale,
        masked_brush_hardness: info.masked_brush_hardness,
        masked_brush_ratio: info.masked_brush_ratio,
        masked_brush_rotation: info.masked_brush_rotation,
        masked_brush_rotation_jitter: info.masked_brush_rotation_jitter,
        masked_brush_scatter: info.masked_brush_scatter,
        masked_brush_blend_mode: info.masked_brush_blend_mode.clamp(0, 3) as u32,
        masked_brush_opacity: info.masked_brush_opacity,
        pattern_enabled: info.pattern_enabled,
        pattern_id: if info.pattern_id.trim().is_empty() {
            None
        } else {
            Some(info.pattern_id.clone())
        },
        pattern_scale: info.pattern_scale,
        pattern_strength: info.pattern_strength,
        pattern_mode: info.pattern_mode.clamp(0, 2) as u32,
        pattern_invert: info.pattern_invert,
        spacing_dynamics_enabled: info.spacing_dynamics_enabled,
        spacing_curve: info.spacing_curve.clone(),
        spacing_sensor: info.spacing_sensor.clone(),
        scatter_dynamics_enabled: info.scatter_dynamics_enabled,
        scatter_curve: info.scatter_curve.clone(),
        scatter_sensor: info.scatter_sensor.clone(),
        color_dynamics_enabled: info.color_dynamics_enabled,
        hue_jitter: info.hue_jitter,
        saturation_jitter: info.saturation_jitter,
        value_jitter: info.value_jitter,
        hue_dynamics_enabled: info.hue_dynamics_enabled,
        hue_curve: info.hue_curve.clone(),
        hue_sensor: info.hue_sensor.clone(),
        saturation_dynamics_enabled: info.saturation_dynamics_enabled,
        saturation_curve: info.saturation_curve.clone(),
        saturation_sensor: info.saturation_sensor.clone(),
        value_dynamics_enabled: info.value_dynamics_enabled,
        value_curve: info.value_curve.clone(),
        value_sensor: info.value_sensor.clone(),
        is_eraser: info.is_eraser,
        smudge_enabled: info.smudge_enabled,
        smudge_rate: info.smudge_rate,
        color_rate: info.color_rate,
        smudge_dulling: info.smudge_dulling,
        smudge_overlay: info.smudge_overlay,
        source_engine: if info.source_engine.trim().is_empty() {
            None
        } else {
            Some(info.source_engine.trim().to_string())
        },
        pack_id: if info.pack_id.trim().is_empty() {
            None
        } else {
            Some(info.pack_id.trim().to_string())
        },
        pack_name: if info.pack_name.trim().is_empty() {
            None
        } else {
            Some(info.pack_name.trim().to_string())
        },
    }
    .sanitized()
}
