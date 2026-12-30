use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use bern::resources::Resources;
use misa_rin_creative::cube_text::{
    CubeTextFontAsset, CubeTextMaterials, CubeTextObject, CubeTextOptions, CubeTextScene,
    cube_text_build_scene, cube_text_convert_ttf_face_to_font_json,
    cube_text_convert_ttf_to_font_json, cube_text_face_has_outline_for_char,
};
use misa_rin_creative::text_engine::{list_system_outline_fonts, with_system_font_face};
use misa_rin_protocol::misarin::Cube3dTextState;

use super::materials::{overlay_to_str, parse_material_json_text, slot_to_engine};
use super::{
    BUILTIN_GOLD_PRESET_JSON, CachedFontAsset, Cube3dHost, CubeMaterialsBundle,
    PLUGIN_CUBE3D_ASSETS_REL, PREFERRED_ASCII_FONT_ID, SMALL_NON_CJK_TTF_LIMIT_BYTES,
    SYSTEM_FONT_SUFFIX, SystemFontEntry,
};

impl Cube3dHost {
    pub fn load(assets_dir: &Path) -> Self {
        Self::load_with_plugin_dir(assets_dir, None, true)
    }

    pub fn load_with_system_fonts(assets_dir: &Path, include_system_fonts: bool) -> Self {
        Self::load_with_plugin_dir(assets_dir, None, include_system_fonts)
    }

    pub fn load_with_plugin_dir(
        assets_dir: &Path,
        plugin_assets_dir: Option<&Path>,
        include_system_fonts: bool,
    ) -> Self {
        Self::load_with_plugin_assets(assets_dir, plugin_assets_dir, None, include_system_fonts)
    }

    pub fn load_with_plugin_assets(
        assets_dir: &Path,
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<Arc<HashMap<String, Vec<u8>>>>,
        include_system_fonts: bool,
    ) -> Self {
        let resources = Resources::host();
        let asset_roots = discover_cube3d_asset_roots(assets_dir, plugin_assets_dir, &resources);

        let mut font_paths: HashMap<String, PathBuf> = HashMap::new();
        let mut font_vfs: HashMap<String, Vec<u8>> = HashMap::new();
        let mut font_order: Vec<String> = Vec::new();
        #[cfg_attr(not(target_family = "wasm"), allow(unused_mut))]
        let mut initial_font_cache: HashMap<String, CachedFontAsset> = HashMap::new();

        if let Some(ref vfs) = plugin_assets_vfs {
            let mut vfs_font_keys: Vec<(&String, String)> = vfs
                .keys()
                .filter_map(|k| {
                    let rest = k
                        .strip_prefix("font/")
                        .or_else(|| k.strip_prefix("fonts/"))?;
                    if rest.contains('/') {
                        return None;
                    }
                    let stem = rest
                        .strip_suffix(".json")
                        .or_else(|| rest.strip_suffix(".JSON"))?;
                    if stem.is_empty() {
                        return None;
                    }
                    Some((k, stem.to_string()))
                })
                .collect();
            vfs_font_keys.sort_by(|a, b| a.1.cmp(&b.1));
            for (key, id) in vfs_font_keys {
                if !font_vfs.contains_key(&id) {
                    if let Some(bytes) = vfs.get(key) {
                        font_vfs.insert(id.clone(), bytes.clone());
                        font_order.push(id);
                    }
                }
            }
        }

        #[cfg(not(target_family = "wasm"))]
        {
            for root in &asset_roots {
                for sub in ["font", "fonts"] {
                    let font_dir = root.join(sub);
                    let Ok(entries) = fs::read_dir(&font_dir) else {
                        continue;
                    };
                    let mut paths: Vec<PathBuf> = entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| {
                            p.is_file()
                                && p.extension()
                                    .and_then(|e| e.to_str())
                                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                        })
                        .collect();
                    paths.sort();
                    for p in paths {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            let id = stem.to_string();
                            if !font_paths.contains_key(&id) {
                                font_paths.insert(id.clone(), p);
                                font_order.push(id);
                            }
                        }
                    }
                }
            }
            for res_name in [
                format!("{PLUGIN_CUBE3D_ASSETS_REL}/font/{PREFERRED_ASCII_FONT_ID}.json"),
                format!("assets/cube_3d_text/font/{PREFERRED_ASCII_FONT_ID}.json"),
            ] {
                if !font_paths.contains_key(PREFERRED_ASCII_FONT_ID) {
                    if let Ok(path) = resources.path(&res_name) {
                        font_paths.insert(PREFERRED_ASCII_FONT_ID.to_string(), path);
                        font_order.push(PREFERRED_ASCII_FONT_ID.to_string());
                    }
                }
            }
        }

        #[cfg(target_family = "wasm")]
        {
            let _ = (&assets_dir, &plugin_assets_dir);
        }
        // Prefer fast ASCII font first for quick initial preview if present.
        if let Some(pos) = font_order.iter().position(|f| f.contains("Unifont_ASCII")) {
            let ascii = font_order.remove(pos);
            font_order.insert(0, ascii);
        }

        let mut system_fonts = HashMap::new();
        let mut system_family_aliases = HashMap::new();
        let mut preferred_cjk_font_id = None;

        if include_system_fonts {
            let mut cjk_candidates: Vec<(String, SystemFontEntry)> = Vec::new();
            for info in list_system_outline_fonts() {
                let id = format!("{}{}", info.family, SYSTEM_FONT_SUFFIX);
                if font_paths.contains_key(&id) || system_fonts.contains_key(&id) {
                    continue;
                }
                let entry = SystemFontEntry {
                    family: info.family.clone(),
                    path: info.path,
                    face_index: info.face_index,
                    is_cjk_preferred: info.is_cjk_preferred,
                };
                if entry.is_cjk_preferred {
                    cjk_candidates.push((id.clone(), entry.clone()));
                }
                system_family_aliases.insert(info.family.to_ascii_lowercase(), id.clone());
                system_fonts.insert(id.clone(), entry);
                font_order.push(id);
            }

            // Probe a single outline in place, even for large CJK font collections.
            for (id, entry) in cjk_candidates.iter().take(12) {
                if with_system_entry(entry, |bytes, index| {
                    cube_text_face_has_outline_for_char(bytes, index, '中')
                }) == Some(true)
                {
                    preferred_cjk_font_id = Some(id.clone());
                    break;
                }
            }

            // Place the verified default CJK system font right after the lightweight fallback.
            if let Some(ref cjk_id) = preferred_cjk_font_id {
                if let Some(pos) = font_order.iter().position(|f| f == cjk_id) {
                    let item = font_order.remove(pos);
                    let target = usize::from(!font_order.is_empty());
                    font_order.insert(target, item);
                }
            }
        }

        let mut material_presets = HashMap::new();
        let mut material_preset_order = Vec::new();
        material_presets.insert("default".to_string(), CubeMaterialsBundle::default_preset());
        material_preset_order.push("default".to_string());

        let mut index_names: Vec<String> = read_cube3d_text_asset(
            &asset_roots,
            plugin_assets_vfs.as_deref(),
            &resources,
            "materials/index.json",
        )
        .and_then(|txt| serde_json::from_str(&txt).ok())
        .unwrap_or_default();

        if let Some(ref vfs) = plugin_assets_vfs {
            let mut extra: Vec<String> = vfs
                .keys()
                .filter_map(|k| {
                    let rest = k.strip_prefix("materials/")?;
                    if rest.contains('/') {
                        return None;
                    }
                    let stem = rest
                        .strip_suffix(".json")
                        .or_else(|| rest.strip_suffix(".JSON"))?;
                    if stem.is_empty() || stem.eq_ignore_ascii_case("index") {
                        return None;
                    }
                    Some(stem.to_string())
                })
                .collect();
            extra.sort();
            for stem in extra {
                if !index_names.iter().any(|n| n == &stem) {
                    index_names.push(stem);
                }
            }
        }

        // Also discover any extra plugin-provided material JSONs beyond index.json.
        #[cfg(not(target_family = "wasm"))]
        for root in &asset_roots {
            let mat_dir = root.join("materials");
            let Ok(entries) = fs::read_dir(&mat_dir) else {
                continue;
            };
            let mut extra: Vec<String> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                })
                .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
                .filter(|stem| !stem.eq_ignore_ascii_case("index"))
                .collect();
            extra.sort();
            for stem in extra {
                if !index_names.iter().any(|n| n == &stem) {
                    index_names.push(stem);
                }
            }
        }

        for name in index_names {
            if material_presets.contains_key(&name) {
                continue;
            }
            let rel = format!("materials/{name}.json");
            let raw_text = read_cube3d_text_asset(
                &asset_roots,
                plugin_assets_vfs.as_deref(),
                &resources,
                &rel,
            );
            let bundle = raw_text
                .as_deref()
                .and_then(|txt| parse_material_json_text(txt).ok())
                .unwrap_or_else(CubeMaterialsBundle::default_preset);
            material_presets.insert(name.clone(), bundle);
            material_preset_order.push(name);
        }

        // Ensure reference `gold` preset is available whenever plugin materials are loaded
        // (including older installed plugin packages that predate `gold.json`).
        if material_presets.len() > 1 && !material_presets.contains_key("gold") {
            if let Ok(bundle) = parse_material_json_text(BUILTIN_GOLD_PRESET_JSON) {
                material_presets.insert("gold".to_string(), bundle);
                material_preset_order.push("gold".to_string());
            }
        }

        Self {
            asset_roots,
            plugin_assets_vfs,
            font_paths,
            font_vfs,
            system_fonts,
            system_family_aliases,
            font_cache: Arc::new(RwLock::new(initial_font_cache)),
            texture_cache: Arc::new(RwLock::new(HashMap::new())),
            font_order,
            preferred_cjk_font_id,
            material_presets,
            material_preset_order,
        }
    }

    pub fn available_fonts(&self) -> Vec<String> {
        self.font_order.clone()
    }

    pub fn material_preset_names(&self) -> Vec<String> {
        self.material_preset_order.clone()
    }

    pub fn preferred_cjk_font_id(&self) -> Option<&str> {
        self.preferred_cjk_font_id.as_deref()
    }

    pub fn system_font_count(&self) -> usize {
        self.system_fonts.len()
    }

    pub fn cached_font_count(&self) -> usize {
        self.font_cache
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }

    pub fn is_font_cached(&self, id: &str) -> bool {
        let canonical = self.canonicalize_font_id(id);
        self.font_cache
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains_key(&canonical)
    }

    pub fn text_needs_cjk_font(text: &str) -> bool {
        text.chars().any(|ch| !ch.is_ascii() && !ch.is_whitespace())
    }

    pub fn is_ascii_only_font(font_id: &str) -> bool {
        let trimmed = font_id.trim();
        trimmed.is_empty() || trimmed.to_ascii_lowercase().contains("ascii")
    }

    pub fn default_font_id(&self) -> String {
        self.font_order
            .first()
            .cloned()
            .unwrap_or_else(|| "Unifont_ASCII_Regular".to_string())
    }

    pub fn default_font_id_for_text(&self, text: &str) -> String {
        if Self::text_needs_cjk_font(text) {
            if let Some(cjk) = &self.preferred_cjk_font_id {
                return cjk.clone();
            }
        }
        self.default_font_id()
    }

    pub fn resolve_font_for_text(&self, requested_font_id: &str, text: &str) -> String {
        let canonical = self.canonicalize_font_id(requested_font_id);
        if Self::text_needs_cjk_font(text) && Self::is_ascii_only_font(&canonical) {
            if let Some(cjk) = &self.preferred_cjk_font_id {
                return cjk.clone();
            }
        }
        if canonical.is_empty() {
            self.default_font_id_for_text(text)
        } else {
            canonical
        }
    }

    fn canonicalize_font_id(&self, id: &str) -> String {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if self.font_paths.contains_key(trimmed)
            || self.system_fonts.contains_key(trimmed)
            || self
                .font_cache
                .read()
                .unwrap_or_else(|poison| poison.into_inner())
                .contains_key(trimmed)
        {
            return trimmed.to_string();
        }
        if let Some(mapped) = self
            .system_family_aliases
            .get(&trimmed.to_ascii_lowercase())
        {
            return mapped.clone();
        }
        trimmed.to_string()
    }

    pub fn get_material_preset(&self, name: &str) -> Option<&CubeMaterialsBundle> {
        self.material_presets.get(name)
    }

    pub fn convert_ttf_file(&mut self, path: &Path) -> Result<String, String> {
        let bytes = fs::read(path).map_err(|e| format!("读取字体文件失败: {e}"))?;
        self.convert_ttf_bytes(bytes)
    }

    pub fn convert_ttf_bytes(&mut self, bytes: Vec<u8>) -> Result<String, String> {
        let converted = cube_text_convert_ttf_to_font_json(bytes)?;
        let id = converted.font_id.clone();
        self.font_cache
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(
                id.clone(),
                CachedFontAsset {
                    json: converted.json,
                    covered_chars: None,
                },
            );
        if !self.font_order.contains(&id) {
            self.font_order.push(id.clone());
        }
        Ok(id)
    }

    fn load_font_json_for_chars(
        &mut self,
        id: &str,
        required_chars: &HashSet<char>,
    ) -> Option<String> {
        let canonical = self.canonicalize_font_id(id);
        if canonical.is_empty() {
            return None;
        }

        let mut existing_covered: Option<HashSet<char>> = None;
        {
            let cache = self
                .font_cache
                .read()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cached) = cache.get(&canonical) {
                match &cached.covered_chars {
                    None => return Some(cached.json.clone()),
                    Some(covered) if required_chars.iter().all(|ch| covered.contains(ch)) => {
                        return Some(cached.json.clone());
                    }
                    Some(covered) => {
                        existing_covered = Some(covered.clone());
                    }
                }
            }
        }

        if let Some(bytes) = self.font_vfs.get(&canonical) {
            let text = std::str::from_utf8(bytes).ok()?.to_string();
            self.font_cache
                .write()
                .unwrap_or_else(|poison| poison.into_inner())
                .insert(
                    canonical,
                    CachedFontAsset {
                        json: text.clone(),
                        covered_chars: None,
                    },
                );
            return Some(text);
        }

        if let Some(path) = self.font_paths.get(&canonical).cloned() {
            let text = fs::read_to_string(&path).ok()?;
            self.font_cache
                .write()
                .unwrap_or_else(|poison| poison.into_inner())
                .insert(
                    canonical,
                    CachedFontAsset {
                        json: text.clone(),
                        covered_chars: None,
                    },
                );
            return Some(text);
        }

        let entry = self.system_fonts.get(&canonical)?;
        let (json, covered_chars) = with_system_entry(entry, |bytes, face_index| {
            let full = !entry.is_cjk_preferred
                && face_index == 0
                && bytes.len() <= SMALL_NON_CJK_TTF_LIMIT_BYTES;
            let subset = (!full).then(|| {
                let mut chars = existing_covered.take().unwrap_or_default();
                chars.extend('!'..='~');
                chars.extend(
                    required_chars
                        .iter()
                        .copied()
                        .filter(|&ch| !ch.is_whitespace() && ch != '\0'),
                );
                chars
            });
            let converted =
                cube_text_convert_ttf_face_to_font_json(bytes, face_index, subset.as_ref()).ok()?;
            Some((converted.json, subset))
        })
        .flatten()?;

        self.font_cache
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(
                canonical,
                CachedFontAsset {
                    json: json.clone(),
                    covered_chars,
                },
            );
        Some(json)
    }

    pub(super) fn collect_fonts_and_objects(
        &mut self,
        state: &Cube3dTextState,
    ) -> Result<(Vec<CubeTextFontAsset>, String, Vec<CubeTextObject>), String> {
        let mut effective_global_font = self.canonicalize_font_id(&state.global_font_id);
        let any_cjk = state
            .objects
            .iter()
            .any(|o| Self::text_needs_cjk_font(&o.content));
        if any_cjk && Self::is_ascii_only_font(&effective_global_font) {
            if let Some(cjk) = &self.preferred_cjk_font_id {
                effective_global_font = cjk.clone();
            }
        }
        if effective_global_font.is_empty() {
            effective_global_font = if any_cjk {
                self.preferred_cjk_font_id
                    .clone()
                    .unwrap_or_else(|| self.default_font_id())
            } else {
                self.default_font_id()
            };
        }

        let mut chars_by_font: HashMap<String, HashSet<char>> = HashMap::new();
        let mut needed_ids: Vec<String> = Vec::new();
        let mut push_needed = |id: &str| {
            if !id.is_empty() && !needed_ids.iter().any(|existing| existing == id) {
                needed_ids.push(id.to_string());
            }
        };

        let mut resolved_object_fonts: Vec<String> = Vec::with_capacity(state.objects.len());
        for obj in &state.objects {
            let raw_font = if obj.font_id.trim().is_empty() {
                effective_global_font.as_str()
            } else {
                obj.font_id.as_str()
            };
            let resolved = self.resolve_font_for_text(raw_font, &obj.content);
            push_needed(&resolved);
            let char_set = chars_by_font.entry(resolved.clone()).or_default();
            for ch in obj.content.chars() {
                if !ch.is_whitespace() && ch != '\0' {
                    char_set.insert(ch);
                }
            }
            resolved_object_fonts.push(resolved);
        }
        push_needed(&effective_global_font);

        let mut loaded_map: HashMap<String, String> = HashMap::new();
        for id in &needed_ids {
            let chars = chars_by_font.get(id).cloned().unwrap_or_default();
            if let Some(json) = self.load_font_json_for_chars(id, &chars) {
                loaded_map.insert(id.clone(), json);
            }
        }

        // Graceful fallback if a requested system font failed to load or had no outline glyphs.
        let mut fallback_id = None;
        if loaded_map.is_empty() || needed_ids.iter().any(|id| !loaded_map.contains_key(id)) {
            let all_chars: HashSet<char> = chars_by_font
                .values()
                .flat_map(|s| s.iter().copied())
                .collect();
            let candidates: Vec<String> = [
                if any_cjk {
                    self.preferred_cjk_font_id.clone()
                } else {
                    None
                },
                Some(self.default_font_id()),
            ]
            .into_iter()
            .flatten()
            .collect();
            for cand in candidates {
                if loaded_map.contains_key(&cand) {
                    fallback_id = Some(cand);
                    break;
                }
                if let Some(json) = self.load_font_json_for_chars(&cand, &all_chars) {
                    loaded_map.insert(cand.clone(), json);
                    fallback_id = Some(cand);
                    break;
                }
            }
        }

        if loaded_map.is_empty() {
            return Err("未加载任何 Cube 3D 字体".to_string());
        }

        if !loaded_map.contains_key(&effective_global_font) {
            if let Some(fb) = fallback_id
                .clone()
                .or_else(|| loaded_map.keys().next().cloned())
            {
                effective_global_font = fb;
            }
        }

        let fonts: Vec<CubeTextFontAsset> = loaded_map
            .iter()
            .map(|(id, json)| CubeTextFontAsset {
                id: id.clone(),
                json: json.clone(),
            })
            .collect();

        let objects: Vec<CubeTextObject> = state
            .objects
            .iter()
            .zip(resolved_object_fonts.into_iter())
            .map(|(o, resolved_font)| {
                let final_font = if loaded_map.contains_key(&resolved_font) {
                    resolved_font
                } else {
                    effective_global_font.clone()
                };
                CubeTextObject {
                    content: o.content.clone(),
                    font_id: final_font,
                    opts: CubeTextOptions {
                        size: o.size as f32,
                        depth: o.depth as f32,
                        x: o.x as f32,
                        y: o.y as f32,
                        z: o.z as f32,
                        rot_y: o.rot_y as f32,
                        rot_x: o.rot_x as f32,
                        rot_z: o.rot_z as f32,
                        outline_width: o.outline_width as f32,
                        letter_spacing: o.letter_spacing as f32,
                        spacing_width: o.spacing_width as f32,
                        overlay: overlay_to_str(&o.overlay).to_string(),
                        materials: CubeTextMaterials {
                            front: slot_to_engine(&o.front),
                            back: slot_to_engine(&o.back),
                            up: slot_to_engine(&o.up),
                            down: slot_to_engine(&o.down),
                            left: slot_to_engine(&o.left),
                            right: slot_to_engine(&o.right),
                            outline: slot_to_engine(&o.outline),
                        },
                    },
                }
            })
            .collect();

        Ok((fonts, effective_global_font, objects))
    }

    pub fn build_scene(&mut self, state: &Cube3dTextState) -> Result<CubeTextScene, String> {
        let (fonts, global_font_id, objects) = self.collect_fonts_and_objects(state)?;
        cube_text_build_scene(fonts, global_font_id, objects)
    }
}

pub(super) fn with_system_entry<T>(
    entry: &SystemFontEntry,
    mut read: impl FnMut(&[u8], u32) -> T,
) -> Option<T> {
    with_system_font_face(&entry.family, Some(entry.face_index), &mut read).or_else(|| {
        let bytes = fs::read(entry.path.as_ref()?).ok()?;
        Some(read(&bytes, entry.face_index))
    })
}


fn discover_cube3d_asset_roots(
    assets_dir: &Path,
    explicit_plugin_dir: Option<&Path>,
    resources: &Resources,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push_if_dir = |candidate: PathBuf| {
        if candidate.is_dir() && !roots.contains(&candidate) {
            roots.push(candidate);
        }
    };
    if let Some(dir) = explicit_plugin_dir {
        push_if_dir(dir.to_path_buf());
    }
    #[cfg(not(target_family = "wasm"))]
    {
        if let Some(parent) = assets_dir.parent() {
            push_if_dir(parent.join(PLUGIN_CUBE3D_ASSETS_REL));
        }
        if let Some(res_root) = resources.root() {
            push_if_dir(res_root.join(PLUGIN_CUBE3D_ASSETS_REL));
            push_if_dir(res_root.join("assets").join("cube_3d_text"));
        }
        let manifest_plugin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(PLUGIN_CUBE3D_ASSETS_REL);
        push_if_dir(manifest_plugin);
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for rel in [
                    PLUGIN_CUBE3D_ASSETS_REL,
                    "../Resources/plugins/cube-3d-text/assets",
                    "../../plugins/cube-3d-text/assets",
                ] {
                    push_if_dir(dir.join(rel));
                }
            }
        }
        push_if_dir(assets_dir.join("cube_3d_text"));
    }
    #[cfg(target_family = "wasm")]
    let _ = (assets_dir, resources);
    roots
}

fn read_cube3d_text_asset(
    asset_roots: &[PathBuf],
    plugin_vfs: Option<&HashMap<String, Vec<u8>>>,
    resources: &Resources,
    rel: &str,
) -> Option<String> {
    if let Some(vfs) = plugin_vfs {
        let key = rel.replace('\\', "/");
        if let Some(bytes) = vfs.get(&key) {
            if let Ok(text) = std::str::from_utf8(bytes) {
                return Some(text.to_string());
            }
        }
    }
    #[cfg(not(target_family = "wasm"))]
    {
        for root in asset_roots {
            let candidate = root.join(rel);
            if candidate.is_file() {
                if let Ok(text) = fs::read_to_string(&candidate) {
                    return Some(text);
                }
            }
        }
        for res_name in [
            format!("{PLUGIN_CUBE3D_ASSETS_REL}/{rel}"),
            format!("assets/cube_3d_text/{rel}"),
        ] {
            if let Ok(path) = resources.path(&res_name) {
                if let Ok(text) = fs::read_to_string(&path) {
                    return Some(text);
                }
            }
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = (asset_roots, resources, rel);
    None
}

