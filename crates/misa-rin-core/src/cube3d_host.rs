//! Cube 3D Art Text host: manages bundled fonts, on-demand lazy system font conversion,
//! 18 material presets, TTF conversion, mesh generation (`misa_rin_creative::cube_text`),
//! software Z-buffer preview/PNG rasterization (with 2×2 SSAA, transparent background,
//! trim, and 8 highlight overlays), and GLB / glTF / OBJ / STL / workspace & material JSON
//! export/import.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use misa_rin_creative::cube_text::{
    cube_text_build_scene, cube_text_convert_ttf_face_to_font_json,
    cube_text_convert_ttf_to_font_json, cube_text_export_scene,
    cube_text_face_has_outline_for_char, CubeTextFontAsset, CubeTextMaterialOption,
    CubeTextMaterials, CubeTextObject, CubeTextOptions, CubeTextScene,
};
use misa_rin_creative::text_engine::{
    list_system_outline_fonts, read_system_font_face_bytes,
};
use misa_rin_formats::export::encode_png_rgba;
use misa_rin_protocol::misarin::{
    Cube3dTextState, CubeExportFormat, CubeMaterialFace, CubeMaterialMode, CubeMaterialSlotState,
    CubeOverlayKind, CubeTextObjectState,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const SYSTEM_FONT_SUFFIX: &str = " [系统]";
const SMALL_NON_CJK_TTF_LIMIT_BYTES: usize = 512 * 1024;

#[derive(Clone)]
struct SystemFontEntry {
    family: String,
    path: Option<PathBuf>,
    face_index: u32,
    is_cjk_preferred: bool,
}

#[derive(Clone)]
struct CachedFontAsset {
    json: String,
    /// `None` = 完整字体（内置 JSON 或完整转换的 TTF）；
    /// `Some(chars)` = 按需懒转换的系统字体已覆盖的字符集。
    covered_chars: Option<HashSet<char>>,
}

#[derive(Clone)]
pub struct Cube3dHost {
    font_paths: HashMap<String, PathBuf>,
    system_fonts: HashMap<String, SystemFontEntry>,
    system_family_aliases: HashMap<String, String>,
    font_cache: Arc<RwLock<HashMap<String, CachedFontAsset>>>,
    font_order: Vec<String>,
    preferred_cjk_font_id: Option<String>,
    material_presets: HashMap<String, CubeMaterialsBundle>,
    material_preset_order: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CubeMaterialsBundle {
    pub front: CubeMaterialSlotJson,
    pub back: CubeMaterialSlotJson,
    pub up: CubeMaterialSlotJson,
    pub down: CubeMaterialSlotJson,
    pub left: CubeMaterialSlotJson,
    pub right: CubeMaterialSlotJson,
    pub outline: CubeMaterialSlotJson,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CubeMaterialSlotJson {
    pub mode: String,
    pub color: String,
    pub color_gradual_start: String,
    pub color_gradual_end: String,
    pub repeat: f64,
    pub offset: f64,
    pub image: String,
}

impl CubeMaterialSlotJson {
    pub fn solid(hex: &str) -> Self {
        Self {
            mode: "color".to_string(),
            color: hex.to_string(),
            color_gradual_start: hex.to_string(),
            color_gradual_end: hex.to_string(),
            repeat: 1.0,
            offset: 0.0,
            image: String::new(),
        }
    }

    pub fn to_protocol(&self) -> CubeMaterialSlotState {
        let mode = match self.mode.to_ascii_lowercase().as_str() {
            "gradient" => CubeMaterialMode::Gradient,
            "texture" | "image" => CubeMaterialMode::Texture,
            _ => CubeMaterialMode::Color,
        };
        CubeMaterialSlotState {
            mode,
            color_hex: self.color.clone(),
            gradient_start_hex: self.color_gradual_start.clone(),
            gradient_end_hex: self.color_gradual_end.clone(),
            repeat: self.repeat,
            offset: self.offset,
            texture_path: self.image.clone(),
        }
    }

    pub fn from_protocol(slot: &CubeMaterialSlotState) -> Self {
        Self {
            mode: match slot.mode {
                CubeMaterialMode::Color => "color",
                CubeMaterialMode::Gradient => "gradient",
                CubeMaterialMode::Texture => "texture",
            }
            .to_string(),
            color: slot.color_hex.clone(),
            color_gradual_start: slot.gradient_start_hex.clone(),
            color_gradual_end: slot.gradient_end_hex.clone(),
            repeat: slot.repeat,
            offset: slot.offset,
            image: slot.texture_path.clone(),
        }
    }
}

impl CubeMaterialsBundle {
    pub fn default_preset() -> Self {
        Self {
            front: CubeMaterialSlotJson::solid("#F5F5F5"),
            back: CubeMaterialSlotJson::solid("#CCCCCC"),
            up: CubeMaterialSlotJson::solid("#A0A0A0"),
            down: CubeMaterialSlotJson::solid("#4A4A4A"),
            left: CubeMaterialSlotJson::solid("#6E6E6E"),
            right: CubeMaterialSlotJson::solid("#6E6E6E"),
            outline: CubeMaterialSlotJson::solid("#1A1A1A"),
        }
    }

    pub fn apply_to_object(&self, obj: &mut CubeTextObjectState) {
        obj.front = self.front.to_protocol();
        obj.back = self.back.to_protocol();
        obj.up = self.up.to_protocol();
        obj.down = self.down.to_protocol();
        obj.left = self.left.to_protocol();
        obj.right = self.right.to_protocol();
        obj.outline = self.outline.to_protocol();
    }

    pub fn from_object(obj: &CubeTextObjectState) -> Self {
        Self {
            front: CubeMaterialSlotJson::from_protocol(&obj.front),
            back: CubeMaterialSlotJson::from_protocol(&obj.back),
            up: CubeMaterialSlotJson::from_protocol(&obj.up),
            down: CubeMaterialSlotJson::from_protocol(&obj.down),
            left: CubeMaterialSlotJson::from_protocol(&obj.left),
            right: CubeMaterialSlotJson::from_protocol(&obj.right),
            outline: CubeMaterialSlotJson::from_protocol(&obj.outline),
        }
    }
}

impl Cube3dHost {
    pub fn load(assets_dir: &Path) -> Self {
        Self::load_with_system_fonts(assets_dir, true)
    }

    pub fn load_with_system_fonts(assets_dir: &Path, include_system_fonts: bool) -> Self {
        #[cfg(not(target_family = "wasm"))]
        let (font_paths, mut font_order, initial_font_cache) = {
            let root = assets_dir.join("cube_3d_text");
            let font_dir = root.join("font");
            let mut font_paths = HashMap::new();
            let mut font_order = Vec::new();
            if let Ok(entries) = fs::read_dir(&font_dir) {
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
                        font_paths.insert(id.clone(), p);
                        font_order.push(id);
                    }
                }
            }
            (font_paths, font_order, HashMap::new())
        };

        #[cfg(target_family = "wasm")]
        let (font_paths, mut font_order, initial_font_cache) = {
            let _ = assets_dir;
            let mut cache = HashMap::new();
            cache.insert(
                "Unifont_ASCII_Regular".to_string(),
                CachedFontAsset {
                    json: include_str!("../../../assets/cube_3d_text/font/Unifont_ASCII_Regular.json")
                        .to_string(),
                    covered_chars: None,
                },
            );
            (
                HashMap::new(),
                vec!["Unifont_ASCII_Regular".to_string()],
                cache,
            )
        };
        // Prefer fast ASCII font first for quick initial preview if present.
        if let Some(pos) = font_order
            .iter()
            .position(|f| f.contains("Unifont_ASCII"))
        {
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

            // Probe only until the first parseable CJK outline system font is found (< 5ms).
            for (id, entry) in cjk_candidates.iter().take(12) {
                if let Some((bytes, face_idx)) = load_system_entry_bytes(entry) {
                    if cube_text_face_has_outline_for_char(&bytes, face_idx, '中') {
                        preferred_cjk_font_id = Some(id.clone());
                        break;
                    }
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

        #[cfg(not(target_family = "wasm"))]
        {
            let mat_dir = assets_dir.join("cube_3d_text").join("materials");
            let index_path = mat_dir.join("index.json");
            let names: Vec<String> = fs::read_to_string(&index_path)
                .ok()
                .and_then(|txt| serde_json::from_str(&txt).ok())
                .unwrap_or_default();
            for name in names {
                let path = mat_dir.join(format!("{name}.json"));
                let bundle = fs::read_to_string(&path)
                    .ok()
                    .and_then(|txt| parse_material_json_text(&txt).ok())
                    .unwrap_or_else(CubeMaterialsBundle::default_preset);
                material_presets.insert(name.clone(), bundle);
                material_preset_order.push(name);
            }
        }

        #[cfg(target_family = "wasm")]
        {
            let names: Vec<String> = serde_json::from_str(include_str!(
                "../../../assets/cube_3d_text/materials/index.json"
            ))
            .unwrap_or_default();
            for name in names {
                let embedded = match name.as_str() {
                    "atmosphere" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/atmosphere.json"
                    )),
                    "bedrock_preview" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/bedrock_preview.json"
                    )),
                    "cherry" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/cherry.json"
                    )),
                    "cracked" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/cracked.json"
                    )),
                    "crystal" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/crystal.json"
                    )),
                    "deepdark" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/deepdark.json"
                    )),
                    "education" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/education.json"
                    )),
                    "gradient_blue" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_blue.json"
                    )),
                    "gradient_cyan" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_cyan.json"
                    )),
                    "gradient_green" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_green.json"
                    )),
                    "gradient_orange" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_orange.json"
                    )),
                    "gradient_pink" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_pink.json"
                    )),
                    "gradient_purple" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_purple.json"
                    )),
                    "gradient_red" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/gradient_red.json"
                    )),
                    "grass" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/grass.json"
                    )),
                    "snow" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/snow.json"
                    )),
                    "winter" => Some(include_str!(
                        "../../../assets/cube_3d_text/materials/winter.json"
                    )),
                    _ => None,
                };
                let bundle = embedded
                    .and_then(|txt| parse_material_json_text(txt).ok())
                    .unwrap_or_else(CubeMaterialsBundle::default_preset);
                material_presets.insert(name.clone(), bundle);
                material_preset_order.push(name);
            }
        }

        Self {
            font_paths,
            system_fonts,
            system_family_aliases,
            font_cache: Arc::new(RwLock::new(initial_font_cache)),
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
        if let Some(mapped) = self.system_family_aliases.get(&trimmed.to_ascii_lowercase()) {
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

        let entry = self.system_fonts.get(&canonical)?.clone();
        let (bytes, face_index) = load_system_entry_bytes(&entry)?;

        let (json, covered_chars) = if !entry.is_cjk_preferred
            && face_index == 0
            && bytes.len() <= SMALL_NON_CJK_TTF_LIMIT_BYTES
        {
            let converted = cube_text_convert_ttf_to_font_json(bytes).ok()?;
            (converted.json, None)
        } else {
            let mut target_chars = existing_covered.unwrap_or_default();
            for ch in '!'..='~' {
                target_chars.insert(ch);
            }
            for &ch in required_chars {
                if !ch.is_whitespace() && ch != '\0' {
                    target_chars.insert(ch);
                }
            }
            let converted =
                cube_text_convert_ttf_face_to_font_json(&bytes, face_index, Some(&target_chars))
                    .ok()?;
            (converted.json, Some(target_chars))
        };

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

    fn collect_fonts_and_objects(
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
            if let Some(fb) = fallback_id.clone().or_else(|| loaded_map.keys().next().cloned()) {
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

    /// Software-rasterize the Cube 3D Text scene into Straight RGBA8 (supports 2×2 SSAA,
    /// transparent background, trim, and 8 highlight overlays).
    pub fn render_rgba(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_inner(state, width, height, false)
    }

    /// Render a dialog preview PNG. When `transparent_bg` is enabled, composites over a crisp
    /// darkroom checkerboard for visual clarity while exported PNGs remain truly transparent.
    pub fn render_preview_png(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_rgba_inner(state, width, height, true)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    fn render_rgba_inner(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
        for_preview: bool,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let scene = self.build_scene(state)?;
        let ssaa = if state.ssaa_2x { 2u32 } else { 1u32 };
        let rw = (width.clamp(64, 2048) * ssaa) as usize;
        let rh = (height.clamp(64, 2048) * ssaa) as usize;

        let bg = if state.transparent_bg {
            [0u8, 0, 0, 0]
        } else {
            [20u8, 20, 24, 255]
        };
        let mut color_buf = vec![0u8; rw * rh * 4];
        for px in color_buf.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
        let mut z_buf = vec![f32::INFINITY; rw * rh];

        let bmin = [
            *scene.bounds_min.first().unwrap_or(&-1.0),
            *scene.bounds_min.get(1).unwrap_or(&-1.0),
            *scene.bounds_min.get(2).unwrap_or(&-1.0),
        ];
        let bmax = [
            *scene.bounds_max.first().unwrap_or(&1.0),
            *scene.bounds_max.get(1).unwrap_or(&1.0),
            *scene.bounds_max.get(2).unwrap_or(&1.0),
        ];
        let center = [
            (bmin[0] + bmax[0]) * 0.5,
            (bmin[1] + bmax[1]) * 0.5,
            (bmin[2] + bmax[2]) * 0.5,
        ];
        let extent = ((bmax[0] - bmin[0]).abs())
            .max((bmax[1] - bmin[1]).abs())
            .max((bmax[2] - bmin[2]).abs())
            .max(1.0);

        let yaw = (state.camera_yaw_deg as f32).to_radians();
        let pitch = (state.camera_pitch_deg as f32).to_radians();
        let zoom = (state.camera_zoom as f32).clamp(0.25, 6.0);
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let scale = (rw.min(rh) as f32 * 0.42 * zoom) / (extent * 0.5).max(0.001);
        let cam_dist = extent * 2.5;
        // Camera-space front-top key light + soft lower-left fill light for bright, clear front faces.
        let key_light = normalize3([0.30, 0.50, 0.81]);
        let fill_light = normalize3([-0.45, -0.20, 0.87]);
        let half_vec = normalize3([key_light[0], key_light[1], key_light[2] + 1.0]);
        let overlay = state
            .objects
            .iter()
            .find(|o| o.id == state.selected_object_id)
            .or_else(|| state.objects.first())
            .map(|o| o.overlay.clone())
            .unwrap_or(CubeOverlayKind::Specular);

        let project = |p: [f32; 3]| -> [f32; 3] {
            let x0 = p[0] - center[0];
            let y0 = p[1] - center[1];
            let z0 = p[2] - center[2];
            // Rotate Y (yaw)
            let x1 = x0 * cy + z0 * sy;
            let z1 = -x0 * sy + z0 * cy;
            // Rotate X (pitch)
            let y2 = y0 * cp - z1 * sp;
            let z2 = y0 * sp + z1 * cp;
            let persp = cam_dist / (cam_dist - z2).max(0.1 * extent);
            let sx = rw as f32 * 0.5 + x1 * scale * persp;
            let sy_scr = rh as f32 * 0.5 - y2 * scale * persp;
            [sx, sy_scr, cam_dist - z2]
        };

        let rotate_normal = |v: [f32; 3]| -> [f32; 3] {
            let x1 = v[0] * cy + v[2] * sy;
            let z1 = -v[0] * sy + v[2] * cy;
            let y2 = v[1] * cp - z1 * sp;
            let z2 = v[1] * sp + z1 * cp;
            normalize3([x1, y2, z2])
        };

        let tri_count = scene.indices.len() / 3;
        for tri in 0..tri_count {
            let i0 = scene.indices[tri * 3] as usize;
            let i1 = scene.indices[tri * 3 + 1] as usize;
            let i2 = scene.indices[tri * 3 + 2] as usize;
            if (i0 + 1) * 3 > scene.positions.len()
                || (i1 + 1) * 3 > scene.positions.len()
                || (i2 + 1) * 3 > scene.positions.len()
            {
                continue;
            }
            let p0 = project([
                scene.positions[i0 * 3],
                scene.positions[i0 * 3 + 1],
                scene.positions[i0 * 3 + 2],
            ]);
            let p1 = project([
                scene.positions[i1 * 3],
                scene.positions[i1 * 3 + 1],
                scene.positions[i1 * 3 + 2],
            ]);
            let p2 = project([
                scene.positions[i2 * 3],
                scene.positions[i2 * 3 + 1],
                scene.positions[i2 * 3 + 2],
            ]);

            let mat_idx = scene.material_indices.get(tri).copied().unwrap_or(0);
            let mat = scene.materials.get(mat_idx.max(0) as usize);
            let is_outline = mat
                .map(|m| m.slot == "outline")
                .unwrap_or_else(|| mat_idx >= 0 && mat_idx % 7 == 6);

            let area = edge_fn(p0, p1, p2);
            // Inverted-hull outline culling:
            // - Body mesh: keep front-facing triangles (area > 0), cull back faces.
            // - Outline shell: keep back-facing triangles (area < 0), cull front faces so
            //   the expanded dark shell never occludes the bright front face of the text.
            if is_outline {
                if area >= -1e-4 {
                    continue;
                }
            } else if area <= 1e-4 {
                continue;
            }

            let n_world = if (i0 + 1) * 3 <= scene.normals.len() {
                normalize3([
                    scene.normals[i0 * 3],
                    scene.normals[i0 * 3 + 1],
                    scene.normals[i0 * 3 + 2],
                ])
            } else {
                [0.0, 0.0, 1.0]
            };
            let vn = rotate_normal(n_world);

            let u0 = scene.uvs.get(i0 * 2).copied().unwrap_or(0.5);
            let v0 = scene.uvs.get(i0 * 2 + 1).copied().unwrap_or(0.5);
            let u1 = scene.uvs.get(i1 * 2).copied().unwrap_or(0.5);
            let v1 = scene.uvs.get(i1 * 2 + 1).copied().unwrap_or(0.5);
            let u2 = scene.uvs.get(i2 * 2).copied().unwrap_or(0.5);
            let v2 = scene.uvs.get(i2 * 2 + 1).copied().unwrap_or(0.5);

            let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
            let max_x = p0[0].max(p1[0]).max(p2[0]).ceil().min((rw - 1) as f32) as usize;
            let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
            let max_y = p0[1].max(p1[1]).max(p2[1]).ceil().min((rh - 1) as f32) as usize;

            let shade = if is_outline {
                // Keep inverted-hull outline clean and faithful to its material color.
                (1.0, 0.0)
            } else {
                let ndl_key = (vn[0] * key_light[0] + vn[1] * key_light[1] + vn[2] * key_light[2]).max(0.0);
                let ndl_fill = (vn[0] * fill_light[0] + vn[1] * fill_light[1] + vn[2] * fill_light[2]).max(0.0);
                let ndh = (vn[0] * half_vec[0] + vn[1] * half_vec[1] + vn[2] * half_vec[2]).max(0.0);
                let ndv = vn[2].max(0.0);
                compute_overlay_shade(ndl_key, ndl_fill, ndh, ndv, &overlay)
            };

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let pt = [px as f32 + 0.5, py as f32 + 0.5, 0.0];
                    let w0 = edge_fn(p1, p2, pt) / area;
                    let w1 = edge_fn(p2, p0, pt) / area;
                    let w2 = edge_fn(p0, p1, pt) / area;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                    let idx = py * rw + px;
                    if z >= z_buf[idx] {
                        continue;
                    }
                    z_buf[idx] = z;
                    let u = w0 * u0 + w1 * u1 + w2 * u2;
                    let v = w0 * v0 + w1 * v1 + w2 * v2;
                    let base = sample_material_rgb(mat.map(|m| &m.option), u, v);
                    let r = ((base[0] as f32 * shade.0 + shade.1 * 255.0).clamp(0.0, 255.0)) as u8;
                    let g = ((base[1] as f32 * shade.0 + shade.1 * 255.0).clamp(0.0, 255.0)) as u8;
                    let b = ((base[2] as f32 * shade.0 + shade.1 * 255.0).clamp(0.0, 255.0)) as u8;
                    let off = idx * 4;
                    color_buf[off] = r;
                    color_buf[off + 1] = g;
                    color_buf[off + 2] = b;
                    color_buf[off + 3] = 255;
                }
            }
        }

        let (mut out_w, mut out_h, mut out_rgba) = if ssaa == 2 {
            let dw = (rw / 2) as u32;
            let dh = (rh / 2) as u32;
            let mut down = vec![0u8; (dw as usize) * (dh as usize) * 4];
            for y in 0..dh as usize {
                for x in 0..dw as usize {
                    let mut sum_a = 0u32;
                    let mut sum_r = 0u32;
                    let mut sum_g = 0u32;
                    let mut sum_b = 0u32;
                    for oy in 0..2 {
                        for ox in 0..2 {
                            let off = ((y * 2 + oy) * rw + (x * 2 + ox)) * 4;
                            let a = color_buf[off + 3] as u32;
                            sum_a += a;
                            sum_r += color_buf[off] as u32 * a;
                            sum_g += color_buf[off + 1] as u32 * a;
                            sum_b += color_buf[off + 2] as u32 * a;
                        }
                    }
                    let dst = (y * dw as usize + x) * 4;
                    let avg_a = (sum_a / 4) as u8;
                    if sum_a > 0 {
                        down[dst] = ((sum_r + sum_a / 2) / sum_a).min(255) as u8;
                        down[dst + 1] = ((sum_g + sum_a / 2) / sum_a).min(255) as u8;
                        down[dst + 2] = ((sum_b + sum_a / 2) / sum_a).min(255) as u8;
                        down[dst + 3] = avg_a;
                    }
                }
            }
            (dw, dh, down)
        } else {
            (rw as u32, rh as u32, color_buf)
        };

        if for_preview && state.transparent_bg {
            // Composite over darkroom checkerboard for clear preview of transparent output.
            let w = out_w as usize;
            let h = out_h as usize;
            for y in 0..h {
                let ty = (y / 12) & 1;
                for x in 0..w {
                    let off = (y * w + x) * 4;
                    let a = out_rgba[off + 3] as u32;
                    let is_alt = ((x / 12) & 1) ^ ty != 0;
                    let (cr, cg, cb) = if is_alt { (34u32, 34u32, 40u32) } else { (48u32, 48u32, 56u32) };
                    if a == 0 {
                        out_rgba[off] = cr as u8;
                        out_rgba[off + 1] = cg as u8;
                        out_rgba[off + 2] = cb as u8;
                        out_rgba[off + 3] = 255;
                    } else if a < 255 {
                        let inv = 255 - a;
                        out_rgba[off] = ((out_rgba[off] as u32 * a + cr * inv + 127) / 255) as u8;
                        out_rgba[off + 1] = ((out_rgba[off + 1] as u32 * a + cg * inv + 127) / 255) as u8;
                        out_rgba[off + 2] = ((out_rgba[off + 2] as u32 * a + cb * inv + 127) / 255) as u8;
                        out_rgba[off + 3] = 255;
                    }
                }
            }
        } else if !for_preview && state.trim_transparent && state.transparent_bg {
            if let Some((tw, th, trimmed)) = trim_transparent_bounds(&out_rgba, out_w, out_h) {
                out_w = tw;
                out_h = th;
                out_rgba = trimmed;
            }
        }

        Ok((out_w, out_h, out_rgba))
    }

    pub fn render_png(&mut self, state: &Cube3dTextState, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_rgba(state, width, height)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    pub fn export_bytes(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
    ) -> Result<Vec<u8>, String> {
        match format {
            CubeExportFormat::Png => self.render_png(state, 1024, 512),
            CubeExportFormat::Glb
            | CubeExportFormat::Gltf
            | CubeExportFormat::Obj
            | CubeExportFormat::Stl => {
                let (fonts, global_font_id, objects) = self.collect_fonts_and_objects(state)?;
                let fmt = match format {
                    CubeExportFormat::Glb => "glb",
                    CubeExportFormat::Gltf => "gltf",
                    CubeExportFormat::Obj => "obj",
                    CubeExportFormat::Stl => "stl",
                    CubeExportFormat::Png => unreachable!(),
                };
                let exported =
                    cube_text_export_scene(fonts, global_font_id, objects, fmt.to_string())?;
                Ok(exported.bytes)
            }
        }
    }

    pub fn export_file(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
        output_path: &Path,
    ) -> Result<(), String> {
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let bytes = self.export_bytes(state, format)?;
        fs::write(output_path, bytes).map_err(|e| e.to_string())
    }

    pub fn export_workspace_json_string(state: &Cube3dTextState) -> Result<String, String> {
        let objects: Vec<Value> = state
            .objects
            .iter()
            .map(|o| {
                json!({
                    "id": o.id,
                    "content": o.content,
                    "fontId": o.font_id,
                    "size": o.size,
                    "depth": o.depth,
                    "x": o.x,
                    "y": o.y,
                    "z": o.z,
                    "rotX": o.rot_x,
                    "rotY": o.rot_y,
                    "rotZ": o.rot_z,
                    "outlineWidth": o.outline_width,
                    "letterSpacing": o.letter_spacing,
                    "spacingWidth": o.spacing_width,
                    "overlay": overlay_to_str(&o.overlay),
                    "materials": CubeMaterialsBundle::from_object(o),
                })
            })
            .collect();
        let doc = json!({
            "version": 1,
            "globalFontId": state.global_font_id,
            "camera": {
                "yawDeg": state.camera_yaw_deg,
                "pitchDeg": state.camera_pitch_deg,
                "zoom": state.camera_zoom,
            },
            "objects": objects,
        });
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
    }

    pub fn export_workspace_json(state: &Cube3dTextState, path: &Path) -> Result<(), String> {
        let text = Self::export_workspace_json_string(state)?;
        fs::write(path, text).map_err(|e| e.to_string())
    }

    pub fn import_workspace_json_str(
        text: &str,
        state: &mut Cube3dTextState,
    ) -> Result<(), String> {
        let val: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(gf) = val.get("globalFontId").and_then(|v| v.as_str()) {
            state.global_font_id = gf.to_string();
        }
        if let Some(cam) = val.get("camera") {
            if let Some(y) = cam.get("yawDeg").and_then(|v| v.as_f64()) {
                state.camera_yaw_deg = y;
            }
            if let Some(p) = cam.get("pitchDeg").and_then(|v| v.as_f64()) {
                state.camera_pitch_deg = p;
            }
            if let Some(z) = cam.get("zoom").and_then(|v| v.as_f64()) {
                state.camera_zoom = z;
            }
        }
        if let Some(arr) = val.get("objects").and_then(|v| v.as_array()) {
            let mut objs = Vec::new();
            for (idx, item) in arr.iter().enumerate() {
                let mut obj = default_cube_object(
                    item.get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&format!("obj_{}", idx + 1)),
                    item.get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("MisaRin"),
                    item.get("fontId")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&state.global_font_id),
                );
                obj.size = item.get("size").and_then(|v| v.as_f64()).unwrap_or(obj.size);
                obj.depth = item.get("depth").and_then(|v| v.as_f64()).unwrap_or(obj.depth);
                obj.x = item.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
                obj.y = item.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
                obj.z = item.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0);
                obj.rot_x = item.get("rotX").and_then(|v| v.as_f64()).unwrap_or(0.0);
                obj.rot_y = item.get("rotY").and_then(|v| v.as_f64()).unwrap_or(0.0);
                obj.rot_z = item.get("rotZ").and_then(|v| v.as_f64()).unwrap_or(0.0);
                obj.outline_width = item
                    .get("outlineWidth")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                obj.letter_spacing = item
                    .get("letterSpacing")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                obj.spacing_width = item
                    .get("spacingWidth")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.35);
                if let Some(ov) = item.get("overlay").and_then(|v| v.as_str()) {
                    obj.overlay = overlay_from_str(ov);
                }
                if let Some(mat_val) = item.get("materials") {
                    if let Ok(bundle) = serde_json::from_value::<CubeMaterialsBundle>(mat_val.clone()) {
                        bundle.apply_to_object(&mut obj);
                    }
                }
                objs.push(obj);
            }
            if !objs.is_empty() {
                state.selected_object_id = objs[0].id.clone();
                state.objects = objs;
            }
        }
        Ok(())
    }

    pub fn import_workspace_json(path: &Path, state: &mut Cube3dTextState) -> Result<(), String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::import_workspace_json_str(&text, state)
    }

    pub fn export_material_json_string(obj: &CubeTextObjectState) -> Result<String, String> {
        let bundle = CubeMaterialsBundle::from_object(obj);
        let doc = json!({
            "version": 1,
            "material": {
                "front": slot_to_json_value(&bundle.front),
                "back": slot_to_json_value(&bundle.back),
                "up": slot_to_json_value(&bundle.up),
                "down": slot_to_json_value(&bundle.down),
                "left": slot_to_json_value(&bundle.left),
                "right": slot_to_json_value(&bundle.right),
                "outline": slot_to_json_value(&bundle.outline),
            }
        });
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
    }

    pub fn export_material_json(obj: &CubeTextObjectState, path: &Path) -> Result<(), String> {
        let text = Self::export_material_json_string(obj)?;
        fs::write(path, text).map_err(|e| e.to_string())
    }

    pub fn import_material_json_str(text: &str) -> Result<CubeMaterialsBundle, String> {
        parse_material_json_text(text)
    }

    pub fn import_material_json(path: &Path) -> Result<CubeMaterialsBundle, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::import_material_json_str(&text)
    }
}

pub fn default_cube_object(id: &str, content: &str, font_id: &str) -> CubeTextObjectState {
    let default_mats = CubeMaterialsBundle::default_preset();
    CubeTextObjectState {
        id: id.to_string(),
        content: content.to_string(),
        font_id: font_id.to_string(),
        size: 1.0,
        depth: 0.35,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        rot_x: 0.0,
        rot_y: 0.0,
        rot_z: 0.0,
        outline_width: 0.04,
        letter_spacing: 0.0,
        spacing_width: 0.35,
        overlay: CubeOverlayKind::Specular,
        front: default_mats.front.to_protocol(),
        back: default_mats.back.to_protocol(),
        up: default_mats.up.to_protocol(),
        down: default_mats.down.to_protocol(),
        left: default_mats.left.to_protocol(),
        right: default_mats.right.to_protocol(),
        outline: default_mats.outline.to_protocol(),
    }
}

pub fn apply_face_slot(
    obj: &mut CubeTextObjectState,
    face: CubeMaterialFace,
    slot: CubeMaterialSlotState,
) {
    match face {
        CubeMaterialFace::Front => obj.front = slot,
        CubeMaterialFace::Back => obj.back = slot,
        CubeMaterialFace::Up => obj.up = slot,
        CubeMaterialFace::Down => obj.down = slot,
        CubeMaterialFace::Left => obj.left = slot,
        CubeMaterialFace::Right => obj.right = slot,
        CubeMaterialFace::Outline => obj.outline = slot,
    }
}

pub fn get_face_slot(obj: &CubeTextObjectState, face: &CubeMaterialFace) -> CubeMaterialSlotState {
    match face {
        CubeMaterialFace::Front => obj.front.clone(),
        CubeMaterialFace::Back => obj.back.clone(),
        CubeMaterialFace::Up => obj.up.clone(),
        CubeMaterialFace::Down => obj.down.clone(),
        CubeMaterialFace::Left => obj.left.clone(),
        CubeMaterialFace::Right => obj.right.clone(),
        CubeMaterialFace::Outline => obj.outline.clone(),
    }
}

fn load_system_entry_bytes(entry: &SystemFontEntry) -> Option<(Vec<u8>, u32)> {
    if let Some(loaded) = read_system_font_face_bytes(&entry.family, Some(entry.face_index)) {
        return Some(loaded);
    }
    let path = entry.path.as_ref()?;
    let bytes = fs::read(path).ok()?;
    Some((bytes, entry.face_index))
}

fn slot_to_json_value(s: &CubeMaterialSlotJson) -> Value {
    json!({
        "mode": s.mode,
        "color": s.color,
        "colorGradualStart": s.color_gradual_start,
        "colorGradualEnd": s.color_gradual_end,
        "repeat": s.repeat,
        "offset": s.offset,
        "image": s.image,
    })
}

fn parse_material_json_text(text: &str) -> Result<CubeMaterialsBundle, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mat = root.get("material").unwrap_or(&root);
    let parse_slot = |key: &str, fallback_hex: &str| -> CubeMaterialSlotJson {
        let Some(v) = mat.get(key) else {
            return CubeMaterialSlotJson::solid(fallback_hex);
        };
        let mode = v
            .get("mode")
            .and_then(|m| m.as_str())
            .unwrap_or("color")
            .to_string();
        let color = v
            .get("color")
            .and_then(|c| c.as_str())
            .unwrap_or(fallback_hex)
            .to_string();
        let start = v
            .get("colorGradualStart")
            .or_else(|| v.get("color_gradual_start"))
            .and_then(|c| c.as_str())
            .unwrap_or(&color)
            .to_string();
        let end = v
            .get("colorGradualEnd")
            .or_else(|| v.get("color_gradual_end"))
            .and_then(|c| c.as_str())
            .unwrap_or(&color)
            .to_string();
        let repeat = v.get("repeat").and_then(|r| r.as_f64()).unwrap_or(1.0);
        let offset = v.get("offset").and_then(|o| o.as_f64()).unwrap_or(0.0);
        let image = v
            .get("image")
            .and_then(|i| i.as_str())
            .unwrap_or("")
            .to_string();
        CubeMaterialSlotJson {
            mode,
            color,
            color_gradual_start: start,
            color_gradual_end: end,
            repeat,
            offset,
            image,
        }
    };
    Ok(CubeMaterialsBundle {
        front: parse_slot("front", "#F5F5F5"),
        back: parse_slot("back", "#CCCCCC"),
        up: parse_slot("up", "#A0A0A0"),
        down: parse_slot("down", "#4A4A4A"),
        left: parse_slot("left", "#6E6E6E"),
        right: parse_slot("right", "#6E6E6E"),
        outline: parse_slot("outline", "#1A1A1A"),
    })
}

fn slot_to_engine(slot: &CubeMaterialSlotState) -> CubeTextMaterialOption {
    CubeTextMaterialOption {
        mode: match slot.mode {
            CubeMaterialMode::Color => "color",
            CubeMaterialMode::Gradient => "gradient",
            CubeMaterialMode::Texture => "texture",
        }
        .to_string(),
        color: slot.color_hex.clone(),
        color_gradual_start: slot.gradient_start_hex.clone(),
        color_gradual_end: slot.gradient_end_hex.clone(),
        repeat: slot.repeat as f32,
        offset: slot.offset as f32,
        image: slot.texture_path.clone(),
        repeat_x: 1.0,
        repeat_y: 1.0,
        offset_x: 0.0,
        offset_y: 0.0,
    }
}

fn overlay_to_str(overlay: &CubeOverlayKind) -> &'static str {
    match overlay {
        CubeOverlayKind::None => "none",
        CubeOverlayKind::Specular => "specular",
        CubeOverlayKind::Gloss => "gloss",
        CubeOverlayKind::Rim => "rim",
        CubeOverlayKind::Metallic => "metallic",
        CubeOverlayKind::OutlineGlow => "outline_glow",
        CubeOverlayKind::GradientSheen => "gradient_sheen",
        CubeOverlayKind::Toon => "toon",
    }
}

fn overlay_from_str(s: &str) -> CubeOverlayKind {
    match s.trim().to_ascii_lowercase().as_str() {
        "none" => CubeOverlayKind::None,
        "gloss" => CubeOverlayKind::Gloss,
        "rim" => CubeOverlayKind::Rim,
        "metallic" => CubeOverlayKind::Metallic,
        "outline_glow" => CubeOverlayKind::OutlineGlow,
        "gradient_sheen" => CubeOverlayKind::GradientSheen,
        "toon" => CubeOverlayKind::Toon,
        _ => CubeOverlayKind::Specular,
    }
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len <= 1e-6 {
        [0.0, 0.0, 1.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

#[inline]
fn edge_fn(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

fn compute_overlay_shade(
    ndl_key: f32,
    ndl_fill: f32,
    ndh: f32,
    ndv: f32,
    overlay: &CubeOverlayKind,
) -> (f32, f32) {
    let base = (0.56 + 0.44 * ndl_key + 0.14 * ndl_fill).min(1.12);
    match overlay {
        CubeOverlayKind::None => (base, 0.0),
        CubeOverlayKind::Specular => (base, ndh.powf(20.0) * 0.28),
        CubeOverlayKind::Gloss => (base * 1.06, ndh.powf(32.0) * 0.42),
        CubeOverlayKind::Rim => (base, (1.0 - ndv).powf(2.2) * 0.34),
        CubeOverlayKind::Metallic => (0.42 + 0.72 * ndl_key + 0.14 * ndl_fill, ndh.powf(10.0) * 0.34),
        CubeOverlayKind::OutlineGlow => (base, (1.0 - ndv).powf(2.6) * 0.42),
        CubeOverlayKind::GradientSheen => (base, (ndl_key * 0.5 + 0.5) * 0.16),
        CubeOverlayKind::Toon => {
            let stepped = if ndl_key > 0.65 {
                1.05
            } else if ndl_key > 0.25 {
                0.80
            } else {
                0.56
            };
            (stepped, 0.0)
        }
    }
}

fn sample_material_rgb(opt: Option<&CubeTextMaterialOption>, _u: f32, v: f32) -> [u8; 3] {
    let Some(opt) = opt else {
        return [230, 230, 230];
    };
    if opt.mode.eq_ignore_ascii_case("gradient") {
        let a = parse_hex_rgb(&opt.color_gradual_start).unwrap_or([220, 220, 220]);
        let b = parse_hex_rgb(&opt.color_gradual_end).unwrap_or([120, 120, 120]);
        let t = (v * opt.repeat.max(0.01) + opt.offset).rem_euclid(1.0);
        [
            ((a[0] as f32) * (1.0 - t) + (b[0] as f32) * t) as u8,
            ((a[1] as f32) * (1.0 - t) + (b[1] as f32) * t) as u8,
            ((a[2] as f32) * (1.0 - t) + (b[2] as f32) * t) as u8,
        ]
    } else {
        parse_hex_rgb(&opt.color).unwrap_or([230, 230, 230])
    }
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
        Some([r, g, b])
    } else if clean.len() == 8 {
        let r = u8::from_str_radix(&clean[2..4], 16).ok()?;
        let g = u8::from_str_radix(&clean[4..6], 16).ok()?;
        let b = u8::from_str_radix(&clean[6..8], 16).ok()?;
        Some([r, g, b])
    } else {
        None
    }
}

fn trim_transparent_bounds(rgba: &[u8], width: u32, height: u32) -> Option<(u32, u32, Vec<u8>)> {
    let w = width as usize;
    let h = height as usize;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 0 {
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !any {
        return None;
    }
    let tw = (max_x - min_x + 1) as u32;
    let th = (max_y - min_y + 1) as u32;
    let mut out = vec![0u8; (tw as usize) * (th as usize) * 4];
    for y in 0..th as usize {
        let src_start = ((min_y + y) * w + min_x) * 4;
        let dst_start = y * (tw as usize) * 4;
        out[dst_start..dst_start + (tw as usize) * 4]
            .copy_from_slice(&rgba[src_start..src_start + (tw as usize) * 4]);
    }
    Some((tw, th, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_state::CoreState;

    #[test]
    fn cube3d_front_face_not_occluded_by_dark_outline_and_preview_has_checkerboard() {
        let mut core = CoreState::initialize(None);
        // Set pure bright cyan front + pitch black outline with generous outline_width.
        core.cube3d_state.objects[0].front.mode = CubeMaterialMode::Color;
        core.cube3d_state.objects[0].front.color_hex = "#40E0FF".to_string();
        core.cube3d_state.objects[0].outline.mode = CubeMaterialMode::Color;
        core.cube3d_state.objects[0].outline.color_hex = "#101010".to_string();
        core.cube3d_state.objects[0].outline_width = 0.08;
        core.cube3d_state.transparent_bg = true;
        core.cube3d_state.trim_transparent = false;

        // Export RGBA keeps true transparent background and bright un-occluded front face pixels.
        let (ew, eh, export_rgba) = core
            .cube3d_host
            .render_rgba(&core.cube3d_state, 256, 144)
            .expect("export render_rgba");
        assert_eq!((ew, eh), (256, 144));
        assert_eq!(export_rgba[3], 0, "exported RGBA corner must remain truly transparent");
        let bright_front_pixels = export_rgba
            .chunks_exact(4)
            .filter(|px| px[3] == 255 && px[2] > 160 && px[1] > 120)
            .count();
        assert!(
            bright_front_pixels > 200,
            "front face must remain bright and visible instead of occluded by dark outline (found {bright_front_pixels} bright px)"
        );

        // Preview PNG composites darkroom checkerboard over transparent pixels.
        let preview_png = core
            .cube3d_host
            .render_preview_png(&core.cube3d_state, 256, 144)
            .expect("preview render_preview_png");
        let preview_img = image::load_from_memory(&preview_png)
            .expect("valid preview PNG")
            .to_rgba8();
        assert_eq!(preview_img.get_pixel(0, 0).0[3], 255, "preview checkerboard must be opaque");
        assert_ne!(
            preview_img.get_pixel(0, 0).0,
            preview_img.get_pixel(12, 0).0,
            "preview checkerboard tiles must alternate"
        );
    }

    #[test]
    fn cube3d_system_font_lazy_conversion_and_cjk_rendering() {
        let assets_dir = crate::core_state::discover_assets_dir();
        let mut host = Cube3dHost::load(&assets_dir);

        // Startup must NOT eagerly convert any font into cache.
        assert_eq!(
            host.cached_font_count(),
            0,
            "Cube3dHost::load must stay lazy and convert zero fonts at startup"
        );
        let fonts = host.available_fonts();
        assert!(
            fonts.iter().any(|f| f == "Unifont_ASCII_Regular"),
            "bundled Unifont_ASCII_Regular fallback must always be present"
        );
        // Ensure deduplicated and no hidden dot-prefixed macOS private fonts leaked in.
        let unique: HashSet<&String> = fonts.iter().collect();
        assert_eq!(unique.len(), fonts.len(), "font list must be deduplicated");
        assert!(
            fonts.iter().all(|f| !f.starts_with('.')),
            "hidden dot-prefixed system fonts must be filtered out"
        );

        // If the host OS provides a CJK system font, verify auto-selection + lazy conversion + zero tofu.
        if let Some(cjk_font_id) = host.preferred_cjk_font_id().map(str::to_string) {
            assert!(
                cjk_font_id.ends_with(SYSTEM_FONT_SUFFIX),
                "system font entries should carry clear system suffix: {cjk_font_id}"
            );
            assert_eq!(
                host.default_font_id_for_text("中文艺术字"),
                cjk_font_id,
                "CJK text must automatically prefer a verified CJK system font"
            );
            assert!(
                !host.is_font_cached(&cjk_font_id),
                "CJK system font must remain uncached before first render"
            );

            // Simulate user typing Chinese while current font is still the bundled ASCII font.
            let mut obj = default_cube_object("obj_1", "你好艺术字", "Unifont_ASCII_Regular");
            obj.outline_width = 0.02;
            let state = Cube3dTextState {
                active_object: obj.clone(),
                active_face: CubeMaterialFace::Front,
                active_face_slot: get_face_slot(&obj, &CubeMaterialFace::Front),
                objects: vec![obj],
                selected_object_id: "obj_1".to_string(),
                global_font_id: "Unifont_ASCII_Regular".to_string(),
                available_fonts: fonts.clone(),
                font_items: Vec::new(),
                material_presets: host.material_preset_names(),
                selected_material_preset: "default".to_string(),
                camera_yaw_deg: 16.0,
                camera_pitch_deg: 10.0,
                camera_zoom: 1.0,
                transparent_bg: true,
                ssaa_2x: false,
                trim_transparent: false,
                preview_url: crate::mem_images::blank_placeholder(),
            };

            let scene = host
                .build_scene(&state)
                .expect("CJK scene must build via on-demand system font conversion");
            assert!(
                !scene.positions.is_empty() && !scene.indices.is_empty(),
                "CJK 3D mesh must contain extruded geometry"
            );
            assert!(
                !scene.warnings.iter().any(|w| w.contains("方块占位符")),
                "CJK rendering must not produce tofu placeholders, got warnings: {:?}",
                scene.warnings
            );
            assert!(
                host.is_font_cached(&cjk_font_id),
                "selected CJK system font must be cached in memory after lazy conversion"
            );

            // Render again with new Chinese characters to verify incremental cache extension & RGBA raster.
            let mut state2 = state.clone();
            state2.objects[0].content = "你好世界".to_string();
            let scene2 = host
                .build_scene(&state2)
                .expect("incremental CJK extension must succeed");
            assert!(
                !scene2.warnings.iter().any(|w| w.contains("方块占位符")),
                "extended CJK characters must not produce tofu placeholders: {:?}",
                scene2.warnings
            );
            let (w, h, rgba) = host
                .render_rgba(&state2, 160, 96)
                .expect("CJK render_rgba must succeed");
            assert_eq!((w, h), (160, 96));
            assert!(
                rgba.chunks_exact(4).any(|px| px[3] > 0),
                "rendered CJK image must contain visible non-transparent pixels"
            );
        }
    }

    #[test]
    fn cube3d_headless_fallback_to_bundled_ascii_font() {
        let assets_dir = crate::core_state::discover_assets_dir();
        let mut host = Cube3dHost::load_with_system_fonts(&assets_dir, false);

        assert_eq!(host.system_font_count(), 0);
        assert!(host.preferred_cjk_font_id().is_none());
        assert_eq!(host.default_font_id(), "Unifont_ASCII_Regular");
        assert_eq!(
            host.default_font_id_for_text("无系统字体回退"),
            "Unifont_ASCII_Regular",
            "headless environment without system fonts must gracefully fall back to bundled ASCII font"
        );

        let obj = default_cube_object("obj_1", "MisaRin", "NonExistentSystemFont");
        let state = Cube3dTextState {
            active_object: obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: get_face_slot(&obj, &CubeMaterialFace::Front),
            objects: vec![obj],
            selected_object_id: "obj_1".to_string(),
            global_font_id: "NonExistentSystemFont".to_string(),
            available_fonts: host.available_fonts(),
            font_items: Vec::new(),
            material_presets: host.material_preset_names(),
            selected_material_preset: "default".to_string(),
            camera_yaw_deg: 18.0,
            camera_pitch_deg: 12.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: false,
            trim_transparent: false,
            preview_url: crate::mem_images::blank_placeholder(),
        };

        let (w, h, rgba) = host
            .render_rgba(&state, 160, 96)
            .expect("missing system font must fall back to bundled Unifont_ASCII_Regular");
        assert_eq!((w, h), (160, 96));
        assert!(
            rgba.chunks_exact(4).any(|px| px[3] > 0),
            "fallback ASCII render must produce visible pixels"
        );
    }
}
