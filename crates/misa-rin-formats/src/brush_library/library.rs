use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{FormatError, Result};

use super::DEFAULT_BUILTIN_BRUSH_FILES;
use super::abr_convert::{
    convert_abr_bytes_to_mrb, sanitize_file_id, shape_bytes_equal, unique_id, unique_name,
};
use super::localization::{
    BrushLocalizationTable, PackBrushLocalizationTable, builtin_brush_display_name,
    clean_imported_brush_name, is_builtin_default_name, looks_like_raw_imported_brush_name,
};
use super::package::{BrushPackageCodec, BrushPackageData};
use super::preset::{BrushPreset, BrushShape};
use super::shape::BrushShapeLibrary;

// ---------------------------------------------------------------------------
// 笔刷库管理器
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(super) enum BrushSource {
    BuiltIn(PathBuf),
    UserFile(PathBuf),
}

impl BrushSource {
    fn is_built_in(&self) -> bool {
        matches!(self, Self::BuiltIn(_))
    }

    fn path(&self) -> &Path {
        match self {
            Self::BuiltIn(p) | Self::UserFile(p) => p.as_path(),
        }
    }
}

/// 笔刷库管理器：加载 `assets/brushes/*.mrb`、`assets/brush_shapes/*.svg` 与用户笔刷目录。
#[derive(Debug)]
pub struct BrushLibrary {
    shape_library: BrushShapeLibrary,
    presets: Vec<BrushPreset>,
    base_presets: HashMap<String, BrushPreset>,
    overrides: BTreeMap<String, BrushPreset>,
    pub(super) sources: HashMap<String, BrushSource>,
    localizations: HashMap<String, BrushLocalizationTable>,
    pack_localizations: BTreeMap<String, PackBrushLocalizationTable>,
    selected_id: String,
    user_brushes_dir: Option<PathBuf>,
    library_meta_path: Option<PathBuf>,
}

impl BrushLibrary {
    /// 从内置资源目录（`assets/brushes` 与 `assets/brush_shapes`）及可选用户目录加载笔刷库。
    pub fn load(
        builtin_brushes_dir: &Path,
        builtin_shapes_dir: &Path,
        user_root_dir: Option<&Path>,
    ) -> Result<Self> {
        #[cfg(not(target_family = "wasm"))]
        let (user_shapes_dir, user_brushes_dir, library_meta_path) = (
            user_root_dir.map(|r| r.join("brush_shapes")),
            user_root_dir.map(|r| r.join("brushes")),
            user_root_dir.map(|r| r.join("brush_library.json")),
        );
        #[cfg(target_family = "wasm")]
        let (user_shapes_dir, user_brushes_dir, library_meta_path): (
            Option<PathBuf>,
            Option<PathBuf>,
            Option<PathBuf>,
        ) = {
            let _ = user_root_dir;
            (None, None, None)
        };

        let mut shape_library =
            BrushShapeLibrary::load(Some(builtin_shapes_dir), user_shapes_dir.as_deref())?;
        let mut presets = Vec::new();
        let mut base_presets = HashMap::new();
        let mut sources = HashMap::new();
        let mut localizations = HashMap::new();

        // 1. 按固定顺序加载内置笔刷
        #[cfg(not(target_family = "wasm"))]
        for file_name in DEFAULT_BUILTIN_BRUSH_FILES {
            let path = builtin_brushes_dir.join(file_name);
            if !path.is_file() {
                continue;
            }
            let bytes = fs::read(&path)?;
            let pkg = BrushPackageCodec::decode(&bytes)?;
            let mut preset = pkg.preset.sanitized();
            ensure_shape_for_package(&mut shape_library, &mut preset, &pkg)?;
            if let Some(table) = pkg.localizations {
                localizations.insert(preset.id.clone(), table);
            }
            base_presets.insert(preset.id.clone(), preset.clone());
            sources.insert(preset.id.clone(), BrushSource::BuiltIn(path));
            presets.push(preset);
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = builtin_brushes_dir;
            const EMBEDDED_BRUSHES: &[(&str, &[u8])] = &[
                (
                    "pencil.mrb",
                    include_bytes!("../../../../assets/brushes/pencil.mrb"),
                ),
                (
                    "cel.mrb",
                    include_bytes!("../../../../assets/brushes/cel.mrb"),
                ),
                (
                    "pen.mrb",
                    include_bytes!("../../../../assets/brushes/pen.mrb"),
                ),
                (
                    "sumi_e.mrb",
                    include_bytes!("../../../../assets/brushes/sumi_e.mrb"),
                ),
                (
                    "chalk.mrb",
                    include_bytes!("../../../../assets/brushes/chalk.mrb"),
                ),
                (
                    "screentone.mrb",
                    include_bytes!("../../../../assets/brushes/screentone.mrb"),
                ),
                (
                    "pixel.mrb",
                    include_bytes!("../../../../assets/brushes/pixel.mrb"),
                ),
                (
                    "triangle.mrb",
                    include_bytes!("../../../../assets/brushes/triangle.mrb"),
                ),
                (
                    "square.mrb",
                    include_bytes!("../../../../assets/brushes/square.mrb"),
                ),
                (
                    "star.mrb",
                    include_bytes!("../../../../assets/brushes/star.mrb"),
                ),
                (
                    "foam.mrb",
                    include_bytes!("../../../../assets/brushes/foam.mrb"),
                ),
            ];
            for &(file_name, bytes) in EMBEDDED_BRUSHES {
                if let Ok(pkg) = BrushPackageCodec::decode(bytes) {
                    let mut preset = pkg.preset.sanitized();
                    let _ = ensure_shape_for_package(&mut shape_library, &mut preset, &pkg);
                    if let Some(table) = pkg.localizations {
                        localizations.insert(preset.id.clone(), table);
                    }
                    base_presets.insert(preset.id.clone(), preset.clone());
                    sources.insert(
                        preset.id.clone(),
                        BrushSource::BuiltIn(PathBuf::from(file_name)),
                    );
                    presets.push(preset);
                }
            }
        }

        // 2. 加载用户目录中的 .mrb
        #[cfg(not(target_family = "wasm"))]
        if let Some(ref dir) = user_brushes_dir {
            fs::create_dir_all(dir)?;
            let mut user_files: Vec<PathBuf> = fs::read_dir(dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("mrb"))
                            .unwrap_or(false)
                })
                .collect();
            user_files.sort();
            // Decode independent packages in bounded batches. Registration must
            // stay in sorted order to keep duplicate IDs and shape aliases stable.
            use rayon::prelude::*;
            let mut used_ids: HashSet<_> = base_presets.keys().cloned().collect();
            let mut used_names: HashSet<_> = presets.iter().map(|p| p.name.clone()).collect();
            for batch in user_files.chunks(8) {
                let decoded: Vec<_> = batch
                    .par_iter()
                    .map(|path| BrushPackageCodec::decode(&fs::read(path).ok()?).ok())
                    .collect();
                for (path, package) in batch.iter().zip(decoded) {
                    let Some(pkg) = package else { continue };
                    let mut preset = pkg.preset.sanitized();
                    preset.id = unique_id(&preset.id, &used_ids);
                    preset.name = unique_name(&preset.name, &used_names);
                    used_ids.insert(preset.id.clone());
                    used_names.insert(preset.name.clone());
                    ensure_shape_for_package(&mut shape_library, &mut preset, &pkg)?;
                    if let Some(table) = pkg.localizations {
                        localizations.insert(preset.id.clone(), table);
                    }
                    base_presets.insert(preset.id.clone(), preset.clone());
                    sources.insert(preset.id.clone(), BrushSource::UserFile(path.clone()));
                    presets.push(preset);
                }
            }
        }

        if presets.is_empty() {
            let fallback = BrushPreset::default().sanitized();
            base_presets.insert(fallback.id.clone(), fallback.clone());
            presets.push(fallback);
        }

        let selected_id = presets[0].id.clone();

        let mut lib = Self {
            shape_library,
            presets,
            base_presets,
            overrides: BTreeMap::new(),
            sources,
            localizations,
            pack_localizations: BTreeMap::new(),
            selected_id,
            user_brushes_dir,
            library_meta_path,
        };

        #[cfg(not(target_family = "wasm"))]
        if let Some(ref meta_path) = lib.library_meta_path {
            if let Ok(bytes) = fs::read(meta_path) {
                let _ = lib.apply_state_json(&bytes);
            }
        }

        Ok(lib)
    }

    pub fn export_state_json(&self) -> Result<Vec<u8>> {
        let mut overrides_map = serde_json::Map::new();
        for (id, preset) in &self.overrides {
            overrides_map.insert(id.clone(), Value::Object(preset.to_json_map()));
        }
        let mut root = serde_json::Map::new();
        root.insert("version".into(), Value::from(1));
        root.insert("selectedId".into(), Value::String(self.selected_id.clone()));
        root.insert("overrides".into(), Value::Object(overrides_map));
        Ok(serde_json::to_vec_pretty(&Value::Object(root))?)
    }

    pub fn apply_state_json(&mut self, bytes: &[u8]) -> Result<()> {
        let root: Value = serde_json::from_slice(bytes)?;
        let Some(obj) = root.as_object() else {
            return Err(FormatError::InvalidData(
                "brush_library.json 根节点必须为对象".into(),
            ));
        };
        if let Some(overrides_obj) = obj.get("overrides").and_then(Value::as_object) {
            for (id, val) in overrides_obj {
                let Some(map) = val.as_object() else {
                    continue;
                };
                let mut preset = BrushPreset::from_json_value(map);
                preset.id = id.clone();
                // Auto-heal stale or drifted shape IDs (e.g. legacy "circle_2" from an older WASM cache)
                // back to the canonical builtin shape or base preset shape.
                if let Some(sid) = preset.shape_id.clone() {
                    let healed = if let Some((base, suffix)) = sid.rsplit_once('_') {
                        if !suffix.is_empty()
                            && suffix.chars().all(|c| c.is_ascii_digit())
                            && BrushShape::from_id(base).is_some()
                        {
                            Some(base.to_string())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(canonical_id) = healed {
                        if let Some(builtin) = BrushShape::from_id(&canonical_id) {
                            preset.shape = builtin;
                            preset.shape_id = Some(canonical_id);
                        }
                    } else if self.shape_library.resolve(&sid).is_none() {
                        preset.shape_id = self
                            .base_presets
                            .get(id)
                            .and_then(|b| b.shape_id.clone())
                            .or_else(|| Some(preset.shape.as_id().to_string()));
                    }
                }
                if let Some(idx) = self.presets.iter().position(|p| p.id == *id) {
                    self.presets[idx] = preset.clone();
                    if self
                        .base_presets
                        .get(id)
                        .is_some_and(|b| b.is_same_as(&preset))
                    {
                        self.overrides.remove(id);
                    } else {
                        self.overrides.insert(id.clone(), preset);
                    }
                }
            }
        }
        if let Some(sel) = obj.get("selectedId").and_then(Value::as_str) {
            if self.presets.iter().any(|p| p.id == sel) {
                self.selected_id = sel.to_string();
            }
        }
        Ok(())
    }

    fn save_state_best_effort(&self) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(ref meta_path) = self.library_meta_path {
            if let Ok(bytes) = self.export_state_json() {
                if let Some(parent) = meta_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                let _ = fs::write(meta_path, bytes);
            }
        }
    }

    pub fn presets(&self) -> &[BrushPreset] {
        &self.presets
    }

    pub fn shape_library(&self) -> &BrushShapeLibrary {
        &self.shape_library
    }

    pub fn shape_library_mut(&mut self) -> &mut BrushShapeLibrary {
        &mut self.shape_library
    }

    pub fn selected_id(&self) -> &str {
        &self.selected_id
    }

    pub fn select_preset(&mut self, id: &str) -> bool {
        if self.presets.iter().any(|p| p.id == id) {
            self.selected_id = id.to_string();
            self.save_state_best_effort();
            true
        } else {
            false
        }
    }

    /// Select a preset in memory without persisting state to disk (used during action replay).
    pub fn select_preset_transient(&mut self, id: &str) -> bool {
        if self.presets.iter().any(|p| p.id == id) {
            self.selected_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn is_built_in(&self, id: &str) -> bool {
        self.sources.get(id).is_some_and(BrushSource::is_built_in)
    }

    pub fn source_path(&self, id: &str) -> Option<&Path> {
        self.sources.get(id).map(BrushSource::path)
    }

    /// 移除用户自定义笔刷（不允许删除内置笔刷或最后一个笔刷）。
    pub fn remove_preset(&mut self, id: &str) -> Result<bool> {
        if self.presets.len() <= 1 {
            return Ok(false);
        }
        if !self.presets.iter().any(|p| p.id == id) {
            return Ok(false);
        }
        if self.is_built_in(id) {
            return Ok(false);
        }
        let file_path = match self.sources.get(id) {
            Some(BrushSource::UserFile(path)) => Some(path.clone()),
            _ => None,
        };
        self.presets.retain(|p| p.id != id);
        self.base_presets.remove(id);
        self.overrides.remove(id);
        self.sources.remove(id);
        self.localizations.remove(id);
        if self.selected_id == id {
            if let Some(first) = self.presets.first() {
                self.selected_id = first.id.clone();
            }
        }
        if let Some(file_path) = file_path {
            if file_path.exists() {
                fs::remove_file(file_path)?;
            }
        }
        self.save_state_best_effort();
        Ok(true)
    }

    pub fn set_pack_localizations(&mut self, pack_id: &str, table: PackBrushLocalizationTable) {
        let key = pack_id.trim();
        if key.is_empty() {
            return;
        }
        if table.is_empty() {
            self.pack_localizations.remove(key);
        } else {
            self.pack_localizations.insert(key.to_string(), table);
        }
    }

    pub fn clear_pack_localizations(&mut self) {
        self.pack_localizations.clear();
    }

    pub fn is_name_localized(&self, preset: &BrushPreset, locale_tag: &str) -> bool {
        if self.is_built_in(&preset.id)
            && is_builtin_default_name(&preset.id, &preset.name)
            && builtin_brush_display_name(&preset.id, locale_tag).is_some()
        {
            return true;
        }
        if let Some(table) = self.localizations.get(&preset.id) {
            if table.resolve(&preset.name, locale_tag).is_some() {
                return true;
            }
        }
        if let Some(pack_id) = preset.pack_id.as_deref() {
            if let Some(table) = self.pack_localizations.get(pack_id) {
                if table.resolve(&preset.name, locale_tag).is_some()
                    || table.resolve(&preset.id, locale_tag).is_some()
                {
                    return true;
                }
            }
        }
        if preset.pack_id.is_some() || looks_like_raw_imported_brush_name(&preset.name) {
            if clean_imported_brush_name(&preset.name) != preset.name {
                return true;
            }
        }
        false
    }

    pub fn display_name_for(&self, preset: &BrushPreset, locale_tag: &str) -> String {
        if self.is_built_in(&preset.id) && is_builtin_default_name(&preset.id, &preset.name) {
            if let Some(name) = builtin_brush_display_name(&preset.id, locale_tag) {
                return name.to_string();
            }
        }
        if let Some(table) = self.localizations.get(&preset.id) {
            if let Some(resolved) = table.resolve(&preset.name, locale_tag) {
                return resolved.to_string();
            }
        }
        if let Some(pack_id) = preset.pack_id.as_deref() {
            if let Some(table) = self.pack_localizations.get(pack_id) {
                if let Some(resolved) = table
                    .resolve(&preset.name, locale_tag)
                    .or_else(|| table.resolve(&preset.id, locale_tag))
                {
                    return resolved.to_string();
                }
            }
        }
        if preset.pack_id.is_some() || looks_like_raw_imported_brush_name(&preset.name) {
            return clean_imported_brush_name(&preset.name);
        }
        preset.name.clone()
    }

    pub fn is_preset_modified(&self, id: &str) -> bool {
        let Some(cur) = self.presets.iter().find(|p| p.id == id) else {
            return false;
        };
        let Some(base) = self.base_presets.get(id) else {
            return false;
        };
        !cur.is_same_as(base)
    }

    pub fn base_preset(&self, id: &str) -> Option<&BrushPreset> {
        self.base_presets.get(id)
    }

    /// 导入 `.mrb` 字节并加入笔刷库。
    pub fn import_mrb_bytes(&mut self, bytes: &[u8]) -> Result<BrushPreset> {
        let pkg = BrushPackageCodec::decode(bytes)?;
        let mut preset = pkg.preset.sanitized();
        let used_ids: HashSet<String> = self.base_presets.keys().cloned().collect();
        let used_names: HashSet<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        preset.id = unique_id(&preset.id, &used_ids);
        preset.name = unique_name(&preset.name, &used_names);
        ensure_shape_for_package(&mut self.shape_library, &mut preset, &pkg)?;

        if let Some(table) = pkg.localizations.clone() {
            self.localizations.insert(preset.id.clone(), table);
        }

        if let Some(ref dir) = self.user_brushes_dir {
            fs::create_dir_all(dir)?;
            let base = sanitize_file_id(&preset.id, "brush");
            let mut path = dir.join(format!("{base}.mrb"));
            let mut suffix = 2usize;
            while path.exists() {
                path = dir.join(format!("{base}_{suffix}.mrb"));
                suffix += 1;
            }
            let encoded = BrushPackageCodec::encode_with_masked_shape(
                &preset,
                pkg.shape_bytes.as_deref(),
                pkg.shape_file_name.as_deref(),
                pkg.shape_type,
                pkg.masked_shape_bytes.as_deref(),
                pkg.masked_shape_file_name.as_deref(),
                pkg.masked_shape_type,
                pkg.localizations.as_ref(),
                pkg.localization_file_name.as_deref(),
                true,
            )?;
            fs::write(&path, encoded)?;
            self.sources
                .insert(preset.id.clone(), BrushSource::UserFile(path));
        }

        self.base_presets.insert(preset.id.clone(), preset.clone());
        self.presets.push(preset.clone());
        Ok(preset)
    }

    /// 直接从内存 `.abr` 字节转换并导入全部笔刷到笔刷库（WASM 与桌面端通用）。
    pub fn import_abr_bytes(&mut self, bytes: &[u8], file_name: &str) -> Result<Vec<BrushPreset>> {
        let mut used_ids: HashSet<String> = self.base_presets.keys().cloned().collect();
        let mut used_names: HashSet<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        let file_name_opt = (!file_name.trim().is_empty()).then_some(file_name);
        let converted =
            convert_abr_bytes_to_mrb(bytes, file_name_opt, &mut used_ids, &mut used_names)?;
        let mut imported = Vec::with_capacity(converted.packages.len());
        for pkg in converted.packages {
            let preset = self.import_mrb_bytes(&pkg.package_bytes)?;
            imported.push(preset);
        }
        Ok(imported)
    }

    /// 保存笔刷编辑器草稿：
    /// - 若为已有内置笔刷：原地更新并记录到 `brush_library.json` 的 `overrides`（与原版 MisaRin 一致，可用 `reset_preset` 还原）；
    /// - 若为已有自定义笔刷：原地更新并覆盖 `.mrb` 文件；
    /// - 若为全新笔刷：新建自定义笔刷并落盘。
    pub fn save_preset(&mut self, preset: BrushPreset) -> Result<BrushPreset> {
        let sanitized = preset.sanitized();
        if let Some(idx) = self.presets.iter().position(|p| p.id == sanitized.id) {
            if self.is_built_in(&sanitized.id) {
                self.presets[idx] = sanitized.clone();
                if self
                    .base_presets
                    .get(&sanitized.id)
                    .is_some_and(|base| base.is_same_as(&sanitized))
                {
                    self.overrides.remove(&sanitized.id);
                } else {
                    self.overrides
                        .insert(sanitized.id.clone(), sanitized.clone());
                }
                self.save_state_best_effort();
                return Ok(sanitized);
            }

            self.presets[idx] = sanitized.clone();
            self.base_presets
                .insert(sanitized.id.clone(), sanitized.clone());
            self.overrides.remove(&sanitized.id);
            if let Some(BrushSource::UserFile(path)) = self.sources.get(&sanitized.id).cloned() {
                let encoded = self.export_mrb_bytes(&sanitized.id, true)?;
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                fs::write(&path, encoded)?;
            }
            self.save_state_best_effort();
            return Ok(sanitized);
        }

        let shape_id = sanitized.resolved_shape_id();
        let (shape_bytes, shape_file_name, shape_type) =
            if let Some(def) = self.shape_library.resolve(&shape_id) {
                let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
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
            if let Some(ref m_id) = sanitized.masked_brush_shape_id {
                if let Some(def) = self.shape_library.resolve(m_id) {
                    let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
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
        let encoded = BrushPackageCodec::encode_with_masked_shape(
            &sanitized,
            shape_bytes.as_deref(),
            shape_file_name.as_deref(),
            shape_type,
            masked_bytes.as_deref(),
            masked_file_name.as_deref(),
            masked_type,
            None,
            None,
            true,
        )?;
        let saved = self.import_mrb_bytes(&encoded)?;
        self.save_state_best_effort();
        Ok(saved)
    }

    /// 基于默认圆笔新建自定义笔刷并选中。
    pub fn create_new_preset(&mut self, base_name: &str) -> Result<BrushPreset> {
        let used_ids: HashSet<String> = self.base_presets.keys().cloned().collect();
        let used_names: HashSet<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        let clean_name = if base_name.trim().is_empty() {
            "New Brush"
        } else {
            base_name.trim()
        };
        let preset = BrushPreset {
            id: unique_id("custom_brush", &used_ids),
            name: unique_name(clean_name, &used_names),
            shape: BrushShape::Circle,
            shape_id: Some("circle".to_string()),
            author: Some("MisaRin2".to_string()),
            version: Some("1.0.0".to_string()),
            spacing: 0.12,
            hardness: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            use_auto_spacing: true,
            auto_spacing_coeff: 0.8,
            ..BrushPreset::default()
        };
        let created = self.save_preset(preset)?;
        self.select_preset(&created.id);
        Ok(created)
    }

    /// 将指定笔刷重置为其初始预设参数，并清除覆盖记录。
    pub fn reset_preset(&mut self, id: &str) -> Result<Option<BrushPreset>> {
        let Some(base) = self.base_presets.get(id).cloned() else {
            return Ok(None);
        };
        if let Some(idx) = self.presets.iter().position(|p| p.id == id) {
            self.presets[idx] = base.clone();
            self.overrides.remove(id);
            self.save_state_best_effort();
            return Ok(Some(base));
        }
        Ok(None)
    }

    /// 导出指定 ID 的笔刷为 `.mrb` 字节流。
    pub fn export_mrb_bytes(&self, id: &str, as_text: bool) -> Result<Vec<u8>> {
        let preset = self
            .presets
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| FormatError::NotFound(format!("未找到笔刷预设: {id}")))?;
        let shape_id = preset.resolved_shape_id();
        let shape_def = self.shape_library.resolve(&shape_id);
        let (shape_bytes, shape_file_name, shape_type) = if let Some(def) = shape_def {
            let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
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
            if let Some(ref m_id) = preset.masked_brush_shape_id {
                if let Some(def) = self.shape_library.resolve(m_id) {
                    let bytes = self.shape_library.load_shape_bytes(&def.id).ok();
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
        let localizations = self.localizations.get(id);
        BrushPackageCodec::encode_with_masked_shape(
            preset,
            shape_bytes.as_deref(),
            shape_file_name.as_deref(),
            shape_type,
            masked_bytes.as_deref(),
            masked_file_name.as_deref(),
            masked_type,
            localizations,
            None,
            as_text,
        )
    }
}

fn ensure_shape_for_package(
    shape_library: &mut BrushShapeLibrary,
    preset: &mut BrushPreset,
    pkg: &BrushPackageData,
) -> Result<()> {
    let shape_id = preset.resolved_shape_id();
    if let (Some(bytes), Some(file_type)) = (pkg.shape_bytes.as_deref(), pkg.shape_type) {
        let already_same = shape_library
            .load_shape_bytes(&shape_id)
            .ok()
            .is_some_and(|existing| {
                !existing.is_empty() && shape_bytes_equal(&existing, bytes, file_type)
            });
        if !already_same {
            let imported_id = shape_library.import_shape_bytes(&shape_id, bytes, file_type)?;
            if imported_id != shape_id {
                preset.shape_id = Some(imported_id);
            }
        }
    }

    if let (Some(bytes), Some(file_type)) =
        (pkg.masked_shape_bytes.as_deref(), pkg.masked_shape_type)
    {
        let mask_id = preset
            .masked_brush_shape_id
            .clone()
            .unwrap_or_else(|| format!("{}_mask", preset.id));
        let already_same = shape_library
            .load_shape_bytes(&mask_id)
            .ok()
            .is_some_and(|existing| {
                !existing.is_empty() && shape_bytes_equal(&existing, bytes, file_type)
            });
        if !already_same {
            let imported_id = shape_library.import_shape_bytes(&mask_id, bytes, file_type)?;
            preset.masked_brush_shape_id = Some(imported_id);
        }
    }
    Ok(())
}
