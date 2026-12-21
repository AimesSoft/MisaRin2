//! Cube 3D Art Text host: manages bundled fonts, on-demand lazy system font conversion,
//! 18 material presets, TTF conversion, mesh generation (`misa_rin_creative::cube_text`),
//! software Z-buffer preview/PNG rasterization (with 2×2 SSAA, transparent background,
//! trim, and 8 highlight overlays), and GLB / glTF / OBJ / STL / workspace & material JSON
//! export/import.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use bern::resources::Resources;
use misa_rin_creative::cube_text::{
    CubeTextFontAsset, CubeTextMaterialOption, CubeTextMaterials, CubeTextObject, CubeTextOptions,
    CubeTextScene, cube_text_build_scene, cube_text_convert_ttf_face_to_font_json,
    cube_text_convert_ttf_to_font_json, cube_text_export_scene,
    cube_text_face_has_outline_for_char,
};
use misa_rin_creative::text_engine::{list_system_outline_fonts, with_system_font_face};
use misa_rin_formats::export::{decode_bitmap_image, encode_png_rgba};
use misa_rin_protocol::misarin::{
    Cube3dTextState, CubeExportFormat, CubeMaterialFace, CubeMaterialMode, CubeMaterialSlotState,
    CubeOverlayKind, CubeTextObjectState,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const SYSTEM_FONT_SUFFIX: &str = " [系统]";
const SMALL_NON_CJK_TTF_LIMIT_BYTES: usize = 512 * 1024;
const CUBE3D_MAX_SIDE_PX: u32 = 4096;
const CUBE3D_MAX_PIXELS: u64 = 16_000_000;
const PLUGIN_CUBE3D_ASSETS_REL: &str = "plugins/cube-3d-text/assets";
const PREFERRED_ASCII_FONT_ID: &str = "Unifont_ASCII_Regular";
const BUILTIN_GOLD_PRESET_JSON: &str = r#"{
  "version": 1,
  "material": {
    "front": {
      "mode": "image",
      "image": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAABrUlEQVR4AXyTvUoDURCFz65iiCEQEAIWQUEQUlkIaQWLoK1PIfgQPoKVjQ9hG7DwDeyUQCCiWAgRIRBiXIle55vdu6yNYU/uzOSc+cvdNEz64XPQKfEzPgj/IXLDfS+AVPap9c+0dnTlSJo1ObaPlUTE2GKhWmdT8NU9MaXkCUK6p+Th3BFmmbRxKL3f5hheaz4eKbsbKnt51Xw2UXgauJgvT4ABQr3uVV1sAU9mJ8+ytSKw3t7CzZOblVItebuQi63VqjixlqloPDWabUUxcWKg7IC5CQAqQ6qK1W7luymSMhLcPAEz4xkQ2+EdURUgJqbJ1HewOv12l680u7kUwIlibDrgZDSPF2JiYGk74fQOavtdOYmIoSo2V9HHBoi9M3NSxHaWTyRTmWD0saMoLpOYd8BsOCW5sjDiVTR2dt31Bdtl8gQ4VbEzipn5Dd9PS4xdcs3xBHbmT0GgIwRsG2DTtu+pSOzj2G31iwSJmasEYmSNC6MqIBlx+JzeAaSv0aM+Js9//mfiXsmYCAE+3cSLl3J1WQxvWKN3KoANsP2ts2VhA3zeUl4By6tfAAAA//9iU/x5AAAABklEQVQDAIOoCWF1kpTkAAAAAElFTkSuQmCC",
      "repeatX": 1.445,
      "repeatY": 1.62,
      "offsetX": 0,
      "offsetY": 0
    },
    "back": {
      "mode": "image",
      "image": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAABrUlEQVR4AXyTvUoDURCFz65iiCEQEAIWQUEQUlkIaQWLoK1PIfgQPoKVjQ9hG7DwDeyUQCCiWAgRIRBiXIle55vdu6yNYU/uzOSc+cvdNEz64XPQKfEzPgj/IXLDfS+AVPap9c+0dnTlSJo1ObaPlUTE2GKhWmdT8NU9MaXkCUK6p+Th3BFmmbRxKL3f5hheaz4eKbsbKnt51Xw2UXgauJgvT4ABQr3uVV1sAU9mJ8+ytSKw3t7CzZOblVItebuQi63VqjixlqloPDWabUUxcWKg7IC5CQAqQ6qK1W7luymSMhLcPAEz4xkQ2+EdURUgJqbJ1HewOv12l680u7kUwIlibDrgZDSPF2JiYGk74fQOavtdOYmIoSo2V9HHBoi9M3NSxHaWTyRTmWD0saMoLpOYd8BsOCW5sjDiVTR2dt31Bdtl8gQ4VbEzipn5Dd9PS4xdcs3xBHbmT0GgIwRsG2DTtu+pSOzj2G31iwSJmasEYmSNC6MqIBlx+JzeAaSv0aM+Js9//mfiXsmYCAE+3cSLl3J1WQxvWKN3KoANsP2ts2VhA3zeUl4By6tfAAAA//9iU/x5AAAABklEQVQDAIOoCWF1kpTkAAAAAElFTkSuQmCC",
      "repeatX": 0.1,
      "repeatY": 0.1,
      "offsetX": 0,
      "offsetY": 0
    },
    "up": {
      "mode": "image",
      "image": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAABrUlEQVR4AXyTvUoDURCFz65iiCEQEAIWQUEQUlkIaQWLoK1PIfgQPoKVjQ9hG7DwDeyUQCCiWAgRIRBiXIle55vdu6yNYU/uzOSc+cvdNEz64XPQKfEzPgj/IXLDfS+AVPap9c+0dnTlSJo1ObaPlUTE2GKhWmdT8NU9MaXkCUK6p+Th3BFmmbRxKL3f5hheaz4eKbsbKnt51Xw2UXgauJgvT4ABQr3uVV1sAU9mJ8+ytSKw3t7CzZOblVItebuQi63VqjixlqloPDWabUUxcWKg7IC5CQAqQ6qK1W7luymSMhLcPAEz4xkQ2+EdURUgJqbJ1HewOv12l680u7kUwIlibDrgZDSPF2JiYGk74fQOavtdOYmIoSo2V9HHBoi9M3NSxHaWTyRTmWD0saMoLpOYd8BsOCW5sjDiVTR2dt31Bdtl8gQ4VbEzipn5Dd9PS4xdcs3xBHbmT0GgIwRsG2DTtu+pSOzj2G31iwSJmasEYmSNC6MqIBlx+JzeAaSv0aM+Js9//mfiXsmYCAE+3cSLl3J1WQxvWKN3KoANsP2ts2VhA3zeUl4By6tfAAAA//9iU/x5AAAABklEQVQDAIOoCWF1kpTkAAAAAElFTkSuQmCC",
      "repeatX": 0.005,
      "repeatY": 0.1,
      "offsetX": 0,
      "offsetY": 0
    },
    "down": {
      "mode": "image",
      "image": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAABrUlEQVR4AXyTvUoDURCFz65iiCEQEAIWQUEQUlkIaQWLoK1PIfgQPoKVjQ9hG7DwDeyUQCCiWAgRIRBiXIle55vdu6yNYU/uzOSc+cvdNEz64XPQKfEzPgj/IXLDfS+AVPap9c+0dnTlSJo1ObaPlUTE2GKhWmdT8NU9MaXkCUK6p+Th3BFmmbRxKL3f5hheaz4eKbsbKnt51Xw2UXgauJgvT4ABQr3uVV1sAU9mJ8+ytSKw3t7CzZOblVItebuQi63VqjixlqloPDWabUUxcWKg7IC5CQAqQ6qK1W7luymSMhLcPAEz4xkQ2+EdURUgJqbJ1HewOv12l680u7kUwIlibDrgZDSPF2JiYGk74fQOavtdOYmIoSo2V9HHBoi9M3NSxHaWTyRTmWD0saMoLpOYd8BsOCW5sjDiVTR2dt31Bdtl8gQ4VbEzipn5Dd9PS4xdcs3xBHbmT0GgIwRsG2DTtu+pSOzj2G31iwSJmasEYmSNC6MqIBlx+JzeAaSv0aM+Js9//mfiXsmYCAE+3cSLl3J1WQxvWKN3KoANsP2ts2VhA3zeUl4By6tfAAAA//9iU/x5AAAABklEQVQDAIOoCWF1kpTkAAAAAElFTkSuQmCC",
      "repeatX": 0.1,
      "repeatY": 0.1,
      "offsetX": 0,
      "offsetY": 0
    },
    "left": {
      "mode": "image",
      "image": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAABrUlEQVR4AXyTvUoDURCFz65iiCEQEAIWQUEQUlkIaQWLoK1PIfgQPoKVjQ9hG7DwDeyUQCCiWAgRIRBiXIle55vdu6yNYU/uzOSc+cvdNEz64XPQKfEzPgj/IXLDfS+AVPap9c+0dnTlSJo1ObaPlUTE2GKhWmdT8NU9MaXkCUK6p+Th3BFmmbRxKL3f5hheaz4eKbsbKnt51Xw2UXgauJgvT4ABQr3uVV1sAU9mJ8+ytSKw3t7CzZOblVItebuQi63VqjixlqloPDWabUUxcWKg7IC5CQAqQ6qK1W7luymSMhLcPAEz4xkQ2+EdURUgJqbJ1HewOv12l680u7kUwIlibDrgZDSPF2JiYGk74fQOavtdOYmIoSo2V9HHBoi9M3NSxHaWTyRTmWD0saMoLpOYd8BsOCW5sjDiVTR2dt31Bdtl8gQ4VbEzipn5Dd9PS4xdcs3xBHbmT0GgIwRsG2DTtu+pSOzj2G31iwSJmasEYmSNC6MqIBlx+JzeAaSv0aM+Js9//mfiXsmYCAE+3cSLl3J1WQxvWKN3KoANsP2ts2VhA3zeUl4By6tfAAAA//9iU/x5AAAABklEQVQDAIOoCWF1kpTkAAAAAElFTkSuQmCC",
      "repeatX": 0.005,
      "repeatY": 0.1,
      "offsetX": 4.74,
      "offsetY": 0
    },
    "right": {
      "mode": "image",
      "image": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAABrUlEQVR4AXyTvUoDURCFz65iiCEQEAIWQUEQUlkIaQWLoK1PIfgQPoKVjQ9hG7DwDeyUQCCiWAgRIRBiXIle55vdu6yNYU/uzOSc+cvdNEz64XPQKfEzPgj/IXLDfS+AVPap9c+0dnTlSJo1ObaPlUTE2GKhWmdT8NU9MaXkCUK6p+Th3BFmmbRxKL3f5hheaz4eKbsbKnt51Xw2UXgauJgvT4ABQr3uVV1sAU9mJ8+ytSKw3t7CzZOblVItebuQi63VqjixlqloPDWabUUxcWKg7IC5CQAqQ6qK1W7luymSMhLcPAEz4xkQ2+EdURUgJqbJ1HewOv12l680u7kUwIlibDrgZDSPF2JiYGk74fQOavtdOYmIoSo2V9HHBoi9M3NSxHaWTyRTmWD0saMoLpOYd8BsOCW5sjDiVTR2dt31Bdtl8gQ4VbEzipn5Dd9PS4xdcs3xBHbmT0GgIwRsG2DTtu+pSOzj2G31iwSJmasEYmSNC6MqIBlx+JzeAaSv0aM+Js9//mfiXsmYCAE+3cSLl3J1WQxvWKN3KoANsP2ts2VhA3zeUl4By6tfAAAA//9iU/x5AAAABklEQVQDAIOoCWF1kpTkAAAAAElFTkSuQmCC",
      "repeatX": 0.1,
      "repeatY": 0.1,
      "offsetX": 0,
      "offsetY": 0
    },
    "outline": {
      "mode": "color",
      "color": "rgb(255,177,44)"
    }
  }
}"#;

#[derive(Clone)]
struct DecodedTexture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn default_one_f64() -> f64 {
    1.0
}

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
    asset_roots: Vec<PathBuf>,
    plugin_assets_vfs: Option<Arc<HashMap<String, Vec<u8>>>>,
    font_paths: HashMap<String, PathBuf>,
    font_vfs: HashMap<String, Vec<u8>>,
    system_fonts: HashMap<String, SystemFontEntry>,
    system_family_aliases: HashMap<String, String>,
    font_cache: Arc<RwLock<HashMap<String, CachedFontAsset>>>,
    texture_cache: Arc<RwLock<HashMap<String, Option<Arc<DecodedTexture>>>>>,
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
    #[serde(default = "default_one_f64")]
    pub repeat_x: f64,
    #[serde(default = "default_one_f64")]
    pub repeat_y: f64,
    #[serde(default)]
    pub offset_x: f64,
    #[serde(default)]
    pub offset_y: f64,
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
            repeat_x: 1.0,
            repeat_y: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }

    pub fn to_protocol(&self) -> CubeMaterialSlotState {
        let mode = match self.mode.to_ascii_lowercase().as_str() {
            "gradient" => CubeMaterialMode::Gradient,
            "texture" | "image" => CubeMaterialMode::Texture,
            _ => CubeMaterialMode::Color,
        };
        let (repeat, repeat_y, offset, offset_y) = if mode == CubeMaterialMode::Texture {
            (
                if self.repeat_x.is_finite() && self.repeat_x > 0.0 {
                    self.repeat_x
                } else {
                    self.repeat
                },
                if self.repeat_y.is_finite() && self.repeat_y > 0.0 {
                    self.repeat_y
                } else {
                    self.repeat
                },
                if self.offset_x.is_finite() {
                    self.offset_x
                } else {
                    self.offset
                },
                if self.offset_y.is_finite() {
                    self.offset_y
                } else {
                    0.0
                },
            )
        } else {
            (self.repeat, 1.0, self.offset, 0.0)
        };
        CubeMaterialSlotState {
            mode,
            color_hex: self.color.clone(),
            gradient_start_hex: self.color_gradual_start.clone(),
            gradient_end_hex: self.color_gradual_end.clone(),
            repeat,
            repeat_y,
            offset,
            offset_y,
            texture_path: self.image.clone(),
        }
    }

    pub fn from_protocol(slot: &CubeMaterialSlotState) -> Self {
        let is_texture = slot.mode == CubeMaterialMode::Texture;
        Self {
            mode: match slot.mode {
                CubeMaterialMode::Color => "color",
                CubeMaterialMode::Gradient => "gradient",
                CubeMaterialMode::Texture => "image",
            }
            .to_string(),
            color: slot.color_hex.clone(),
            color_gradual_start: slot.gradient_start_hex.clone(),
            color_gradual_end: slot.gradient_end_hex.clone(),
            repeat: slot.repeat,
            offset: slot.offset,
            image: slot.texture_path.clone(),
            repeat_x: if is_texture { slot.repeat } else { 1.0 },
            repeat_y: if is_texture { slot.repeat_y } else { 1.0 },
            offset_x: if is_texture { slot.offset } else { 0.0 },
            offset_y: if is_texture { slot.offset_y } else { 0.0 },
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

    /// Software-rasterize the Cube 3D Text scene into Straight RGBA8 (supports 2×2 SSAA,
    /// transparent background, trim, textures, per-object overlays, and custom sizes).
    pub fn render_rgba(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_sized(state, width, height, false)
    }

    /// Custom-size Straight RGBA8 render entry point (shared by zero-copy `viewport_3d`,
    /// canvas layer insertion, and custom-resolution PNG export).
    pub fn render_rgba_sized(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
        for_preview: bool,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_inner(state, width, height, for_preview)
    }

    /// Zero-copy preview RGBA8 frame (composites darkroom checkerboard when `transparent_bg`
    /// is enabled, without paying PNG encode/decode overhead).
    pub fn render_preview_rgba(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_sized(state, width, height, true)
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

    fn resolve_material_texture(&self, source: &str) -> Option<Arc<DecodedTexture>> {
        let key = source.trim();
        if key.is_empty() {
            return None;
        }
        if let Some(cached) = self
            .texture_cache
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(key)
        {
            return cached.clone();
        }
        let decoded =
            decode_texture_source(key, &self.asset_roots, self.plugin_assets_vfs.as_deref())
                .map(Arc::new);
        self.texture_cache
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(key.to_string(), decoded.clone());
        decoded
    }

    fn render_rgba_inner(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
        for_preview: bool,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        if width == 0 || height == 0 || width > CUBE3D_MAX_SIDE_PX || height > CUBE3D_MAX_SIDE_PX {
            return Err(format!(
                "无效的 Cube 3D 渲染分辨率: {width}x{height}（单边需在 1..={CUBE3D_MAX_SIDE_PX}）"
            ));
        }
        let clamped_w = width.clamp(64, CUBE3D_MAX_SIDE_PX);
        let clamped_h = height.clamp(64, CUBE3D_MAX_SIDE_PX);
        if (clamped_w as u64).saturating_mul(clamped_h as u64) > CUBE3D_MAX_PIXELS {
            return Err(format!(
                "Cube 3D 渲染像素总数超限: {clamped_w}x{clamped_h}（上限 {CUBE3D_MAX_PIXELS} 像素）"
            ));
        }

        let scene = self.build_scene(state)?;
        let want_ssaa = if state.ssaa_2x { 2u32 } else { 1u32 };
        let ssaa = if want_ssaa == 2
            && (clamped_w as u64)
                .saturating_mul(2)
                .saturating_mul((clamped_h as u64).saturating_mul(2))
                <= CUBE3D_MAX_PIXELS
        {
            2u32
        } else {
            1u32
        };
        let rw = (clamped_w * ssaa) as usize;
        let rh = (clamped_h * ssaa) as usize;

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

        // Pre-decode & cache textures and per-object overlays indexed by scene material index.
        let material_textures: Vec<Option<Arc<DecodedTexture>>> = scene
            .materials
            .iter()
            .map(|m| {
                let mode_lc = m.option.mode.to_ascii_lowercase();
                if (mode_lc == "image" || mode_lc == "texture") && !m.option.image.trim().is_empty()
                {
                    self.resolve_material_texture(&m.option.image)
                } else {
                    None
                }
            })
            .collect();

        let non_empty_overlays: Vec<CubeOverlayKind> = state
            .objects
            .iter()
            .filter(|o| !o.content.is_empty())
            .map(|o| o.overlay.clone())
            .collect();
        let material_overlays: Vec<CubeOverlayKind> = scene
            .materials
            .iter()
            .enumerate()
            .map(|(mat_i, m)| {
                if let Some(obj_idx) = parse_material_text_index(&m.name) {
                    if let Some(obj) = state.objects.get(obj_idx) {
                        return obj.overlay.clone();
                    }
                }
                non_empty_overlays
                    .get(mat_i / 7)
                    .cloned()
                    .or_else(|| state.objects.first().map(|o| o.overlay.clone()))
                    .unwrap_or(CubeOverlayKind::None)
            })
            .collect();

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
        let fov_deg = if state.fov_deg.is_finite() {
            state.fov_deg.clamp(0.0, 120.0) as f32
        } else {
            35.0
        };
        let is_ortho = fov_deg <= 0.5;
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let scale = (rw.min(rh) as f32 * 0.42 * zoom) / (extent * 0.5).max(0.001);
        let cam_dist = if is_ortho {
            extent * 4.0
        } else {
            let tan_half = (fov_deg * 0.5).to_radians().tan().max(0.02);
            (extent * 0.78 / tan_half).max(extent * 0.65)
        };
        // Camera-space front-top key light + soft lower-left fill light for bright, clear front faces.
        let key_light = normalize3([0.30, 0.50, 0.81]);
        let fill_light = normalize3([-0.45, -0.20, 0.87]);
        let half_vec = normalize3([key_light[0], key_light[1], key_light[2] + 1.0]);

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
            let z_cam = (cam_dist - z2).max(0.1 * extent);
            let persp = if is_ortho { 1.0 } else { cam_dist / z_cam };
            let sx = rw as f32 * 0.5 + x1 * scale * persp;
            let sy_scr = rh as f32 * 0.5 - y2 * scale * persp;
            [sx, sy_scr, z_cam]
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
            let mat_usize = mat_idx.max(0) as usize;
            let mat = scene.materials.get(mat_usize);
            let mat_tex = material_textures.get(mat_usize).and_then(|t| t.as_deref());
            let tri_overlay = material_overlays
                .get(mat_usize)
                .unwrap_or(&CubeOverlayKind::None);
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
                let ndl_key =
                    (vn[0] * key_light[0] + vn[1] * key_light[1] + vn[2] * key_light[2]).max(0.0);
                let ndl_fill =
                    (vn[0] * fill_light[0] + vn[1] * fill_light[1] + vn[2] * fill_light[2])
                        .max(0.0);
                let ndh =
                    (vn[0] * half_vec[0] + vn[1] * half_vec[1] + vn[2] * half_vec[2]).max(0.0);
                let ndv = vn[2].max(0.0);
                compute_overlay_shade(ndl_key, ndl_fill, ndh, ndv, tri_overlay)
            };

            let inv_z0 = 1.0 / p0[2];
            let inv_z1 = 1.0 / p1[2];
            let inv_z2 = 1.0 / p2[2];
            let u0_z = u0 * inv_z0;
            let v0_z = v0 * inv_z0;
            let u1_z = u1 * inv_z1;
            let v1_z = v1 * inv_z1;
            let u2_z = u2 * inv_z2;
            let v2_z = v2 * inv_z2;

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let pt = [px as f32 + 0.5, py as f32 + 0.5, 0.0];
                    let w0 = edge_fn(p1, p2, pt) / area;
                    let w1 = edge_fn(p2, p0, pt) / area;
                    let w2 = edge_fn(p0, p1, pt) / area;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let (z, u, v) = if is_ortho {
                        (
                            w0 * p0[2] + w1 * p1[2] + w2 * p2[2],
                            w0 * u0 + w1 * u1 + w2 * u2,
                            w0 * v0 + w1 * v1 + w2 * v2,
                        )
                    } else {
                        let inv_z = w0 * inv_z0 + w1 * inv_z1 + w2 * inv_z2;
                        if inv_z <= 1e-8 {
                            continue;
                        }
                        let z_corr = 1.0 / inv_z;
                        (
                            z_corr,
                            (w0 * u0_z + w1 * u1_z + w2 * u2_z) * z_corr,
                            (w0 * v0_z + w1 * v1_z + w2 * v2_z) * z_corr,
                        )
                    };
                    let idx = py * rw + px;
                    if z >= z_buf[idx] {
                        continue;
                    }
                    z_buf[idx] = z;
                    let base = sample_material_rgb(mat.map(|m| &m.option), mat_tex, u, v);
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
                    let (cr, cg, cb) = if is_alt {
                        (34u32, 34u32, 40u32)
                    } else {
                        (48u32, 48u32, 56u32)
                    };
                    if a == 0 {
                        out_rgba[off] = cr as u8;
                        out_rgba[off + 1] = cg as u8;
                        out_rgba[off + 2] = cb as u8;
                        out_rgba[off + 3] = 255;
                    } else if a < 255 {
                        let inv = 255 - a;
                        out_rgba[off] = ((out_rgba[off] as u32 * a + cr * inv + 127) / 255) as u8;
                        out_rgba[off + 1] =
                            ((out_rgba[off + 1] as u32 * a + cg * inv + 127) / 255) as u8;
                        out_rgba[off + 2] =
                            ((out_rgba[off + 2] as u32 * a + cb * inv + 127) / 255) as u8;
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

    pub fn render_png(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_rgba(state, width, height)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    pub fn export_png_sized(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_rgba_sized(state, width, height, false)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    pub fn export_bytes_sized(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
        png_width: u32,
        png_height: u32,
    ) -> Result<Vec<u8>, String> {
        match format {
            CubeExportFormat::Png => self.export_png_sized(state, png_width, png_height),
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

    pub fn export_bytes(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
    ) -> Result<Vec<u8>, String> {
        let w = if state.output_width > 0 {
            state.output_width.clamp(64, CUBE3D_MAX_SIDE_PX as i64) as u32
        } else {
            1600
        };
        let h = if state.output_height > 0 {
            state.output_height.clamp(64, CUBE3D_MAX_SIDE_PX as i64) as u32
        } else {
            900
        };
        self.export_bytes_sized(state, format, w, h)
    }

    pub fn suggested_export_name(format: &CubeExportFormat) -> String {
        let ext = match format {
            CubeExportFormat::Png => "png",
            CubeExportFormat::Glb => "glb",
            CubeExportFormat::Gltf => "gltf",
            CubeExportFormat::Obj => "obj",
            CubeExportFormat::Stl => "stl",
        };
        format!("cube_3d_text.{ext}")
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
                obj.size = item
                    .get("size")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(obj.size);
                obj.depth = item
                    .get("depth")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(obj.depth);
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
                    if let Ok(bundle) =
                        serde_json::from_value::<CubeMaterialsBundle>(mat_val.clone())
                    {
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
        overlay: CubeOverlayKind::None,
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

fn with_system_entry<T>(
    entry: &SystemFontEntry,
    mut read: impl FnMut(&[u8], u32) -> T,
) -> Option<T> {
    with_system_font_face(&entry.family, Some(entry.face_index), &mut read).or_else(|| {
        let bytes = fs::read(entry.path.as_ref()?).ok()?;
        Some(read(&bytes, entry.face_index))
    })
}

fn slot_to_json_value(s: &CubeMaterialSlotJson) -> Value {
    json!({
        "mode": s.mode,
        "color": s.color,
        "colorGradualStart": s.color_gradual_start,
        "colorGradualEnd": s.color_gradual_end,
        "repeat": s.repeat,
        "offset": s.offset,
        "repeatX": s.repeat_x,
        "repeatY": s.repeat_y,
        "offsetX": s.offset_x,
        "offsetY": s.offset_y,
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
        let raw_repeat = v.get("repeat").and_then(|r| r.as_f64());
        let raw_offset = v.get("offset").and_then(|o| o.as_f64());
        let repeat_x = v
            .get("repeatX")
            .or_else(|| v.get("repeat_x"))
            .and_then(|r| r.as_f64())
            .or(raw_repeat)
            .unwrap_or(1.0);
        let repeat_y = v
            .get("repeatY")
            .or_else(|| v.get("repeat_y"))
            .and_then(|r| r.as_f64())
            .or(raw_repeat)
            .unwrap_or(1.0);
        let offset_x = v
            .get("offsetX")
            .or_else(|| v.get("offset_x"))
            .and_then(|o| o.as_f64())
            .or(raw_offset)
            .unwrap_or(0.0);
        let offset_y = v
            .get("offsetY")
            .or_else(|| v.get("offset_y"))
            .and_then(|o| o.as_f64())
            .or(raw_offset)
            .unwrap_or(0.0);
        let repeat = raw_repeat.unwrap_or(repeat_x);
        let offset = raw_offset.unwrap_or(offset_x);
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
            repeat_x,
            repeat_y,
            offset_x,
            offset_y,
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

fn slot_to_engine(slot: &CubeMaterialSlotState) -> CubeTextMaterialOption {
    let (repeat_x, repeat_y, offset_x, offset_y) = if slot.mode == CubeMaterialMode::Texture {
        let rx = if slot.repeat.is_finite() && slot.repeat.abs() > 1e-6 {
            slot.repeat as f32
        } else {
            1.0
        };
        let ry = if slot.repeat_y.is_finite() && slot.repeat_y.abs() > 1e-6 {
            slot.repeat_y as f32
        } else {
            rx
        };
        let ox = if slot.offset.is_finite() {
            slot.offset as f32
        } else {
            0.0
        };
        let oy = if slot.offset_y.is_finite() {
            slot.offset_y as f32
        } else {
            0.0
        };
        (rx, ry, ox, oy)
    } else {
        (1.0, 1.0, 0.0, 0.0)
    };

    CubeTextMaterialOption {
        mode: match slot.mode {
            CubeMaterialMode::Color => "color",
            CubeMaterialMode::Gradient => "gradient",
            CubeMaterialMode::Texture => "image",
        }
        .to_string(),
        color: slot.color_hex.clone(),
        color_gradual_start: slot.gradient_start_hex.clone(),
        color_gradual_end: slot.gradient_end_hex.clone(),
        repeat: slot.repeat as f32,
        offset: slot.offset as f32,
        image: slot.texture_path.clone(),
        repeat_x,
        repeat_y,
        offset_x,
        offset_y,
    }
}

fn parse_material_text_index(material_name: &str) -> Option<usize> {
    let rest = material_name.strip_prefix("text")?;
    let (num_str, _) = rest.split_once('_')?;
    let one_based = num_str.parse::<usize>().ok()?;
    one_based.checked_sub(1)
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
        "specular" => CubeOverlayKind::Specular,
        "gloss" => CubeOverlayKind::Gloss,
        "rim" => CubeOverlayKind::Rim,
        "metallic" => CubeOverlayKind::Metallic,
        "outline_glow" => CubeOverlayKind::OutlineGlow,
        "gradient_sheen" => CubeOverlayKind::GradientSheen,
        "toon" => CubeOverlayKind::Toon,
        _ => CubeOverlayKind::None,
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
    // Match `EaseCation/cube-3d-text` (`THREE.MeshBasicMaterial`, unlit) when overlay is `None`:
    // per-face preset colors & pixel textures already carry their own top/side/bottom contrast.
    if matches!(overlay, CubeOverlayKind::None) {
        return (1.0, 0.0);
    }
    let base = (0.56 + 0.44 * ndl_key + 0.14 * ndl_fill).min(1.12);
    match overlay {
        CubeOverlayKind::None => (1.0, 0.0),
        CubeOverlayKind::Specular => (base, ndh.powf(20.0) * 0.28),
        CubeOverlayKind::Gloss => (base * 1.06, ndh.powf(32.0) * 0.42),
        CubeOverlayKind::Rim => (base, (1.0 - ndv).powf(2.2) * 0.34),
        CubeOverlayKind::Metallic => (
            0.42 + 0.72 * ndl_key + 0.14 * ndl_fill,
            ndh.powf(10.0) * 0.34,
        ),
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

fn sample_material_rgb(
    opt: Option<&CubeTextMaterialOption>,
    tex: Option<&DecodedTexture>,
    u: f32,
    v: f32,
) -> [u8; 3] {
    let Some(opt) = opt else {
        return [230, 230, 230];
    };
    if opt.mode.eq_ignore_ascii_case("image") || opt.mode.eq_ignore_ascii_case("texture") {
        let fallback = parse_color_rgb(&opt.color).unwrap_or([230, 230, 230]);
        if let Some(tex) = tex {
            if tex.width > 0 && tex.height > 0 {
                let rx = if opt.repeat_x.is_finite() && opt.repeat_x.abs() > 1e-6 {
                    opt.repeat_x
                } else if opt.repeat.is_finite() && opt.repeat.abs() > 1e-6 {
                    opt.repeat
                } else {
                    1.0
                };
                let ry = if opt.repeat_y.is_finite() && opt.repeat_y.abs() > 1e-6 {
                    opt.repeat_y
                } else if opt.repeat.is_finite() && opt.repeat.abs() > 1e-6 {
                    opt.repeat
                } else {
                    1.0
                };
                let ox = if opt.offset_x.is_finite() {
                    opt.offset_x
                } else if opt.offset.is_finite() {
                    opt.offset
                } else {
                    0.0
                };
                let oy = if opt.offset_y.is_finite() {
                    opt.offset_y
                } else {
                    0.0
                };
                // Match WebGL/Three.js `RepeatWrapping` + `NearestFilter` + `flipY = true`:
                // v=0 maps to bottom row (height - 1), v=1 wraps seamlessly to top row (0)
                // without an integer-boundary jump onto row 0 at v=0.
                let u_rep = (u * rx + ox).rem_euclid(1.0);
                let v_rep = (v * ry + oy).rem_euclid(1.0);
                let tx = ((u_rep * tex.width as f32).floor() as usize).min(tex.width as usize - 1);
                let gl_y =
                    ((v_rep * tex.height as f32).floor() as usize).min(tex.height as usize - 1);
                let ty = (tex.height as usize - 1) - gl_y;
                let off = (ty * tex.width as usize + tx) * 4;
                if off + 3 < tex.rgba.len() {
                    let a = tex.rgba[off + 3] as u32;
                    if a == 255 {
                        return [tex.rgba[off], tex.rgba[off + 1], tex.rgba[off + 2]];
                    } else if a == 0 {
                        return fallback;
                    } else {
                        let inv = 255 - a;
                        return [
                            ((tex.rgba[off] as u32 * a + fallback[0] as u32 * inv + 127) / 255)
                                as u8,
                            ((tex.rgba[off + 1] as u32 * a + fallback[1] as u32 * inv + 127) / 255)
                                as u8,
                            ((tex.rgba[off + 2] as u32 * a + fallback[2] as u32 * inv + 127) / 255)
                                as u8,
                        ];
                    }
                }
            }
        }
        return fallback;
    }
    if opt.mode.eq_ignore_ascii_case("gradient") {
        let a = parse_color_rgb(&opt.color_gradual_start).unwrap_or([220, 220, 220]);
        let b = parse_color_rgb(&opt.color_gradual_end).unwrap_or([120, 120, 120]);
        let repeat = if opt.repeat.is_finite() && opt.repeat > 0.0 {
            opt.repeat.max(0.01)
        } else {
            1.0
        };
        let offset = if opt.offset.is_finite() {
            opt.offset
        } else {
            0.0
        };
        // Match Three.js `CanvasTexture` linear gradient (top=start at v=1, bottom=end at v=0)
        // with `ClampToEdgeWrapping` (never wrapping back across v=1 or offset bounds).
        let v_tex = (v * repeat + offset).clamp(0.0, 1.0);
        let t = 1.0 - v_tex;
        [
            ((a[0] as f32) * (1.0 - t) + (b[0] as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8,
            ((a[1] as f32) * (1.0 - t) + (b[1] as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8,
            ((a[2] as f32) * (1.0 - t) + (b[2] as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8,
        ]
    } else {
        parse_color_rgb(&opt.color).unwrap_or([230, 230, 230])
    }
}

/// 全面解析 CSS/材质颜色：`#RGB`、`#RGBA`、`#RRGGBB`、`#AARRGGBB`、`rgb(r,g,b)`、`rgba(r,g,b,a)`。
pub fn parse_color_rgb(raw: &str) -> Option<[u8; 3]> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("rgb(") || lower.starts_with("rgba(") {
        let open = trimmed.find('(')?;
        let close = trimmed.rfind(')')?;
        if close <= open + 1 {
            return None;
        }
        let inner = &trimmed[open + 1..close];
        let parts: Vec<&str> = inner
            .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() < 3 {
            return None;
        }
        let parse_channel = |token: &str| -> Option<u8> {
            let t = token.trim();
            if let Some(pct) = t.strip_suffix('%') {
                let v = pct.trim().parse::<f64>().ok()?;
                if !v.is_finite() {
                    return None;
                }
                return Some((v * 2.55).round().clamp(0.0, 255.0) as u8);
            }
            let v = t.parse::<f64>().ok()?;
            if !v.is_finite() {
                return None;
            }
            Some(v.round().clamp(0.0, 255.0) as u8)
        };
        return Some([
            parse_channel(parts[0])?,
            parse_channel(parts[1])?,
            parse_channel(parts[2])?,
        ]);
    }

    let clean = trimmed.trim_start_matches('#');
    match clean.len() {
        3 => {
            let r = u8::from_str_radix(&clean[0..1], 16).ok()?;
            let g = u8::from_str_radix(&clean[1..2], 16).ok()?;
            let b = u8::from_str_radix(&clean[2..3], 16).ok()?;
            Some([r * 17, g * 17, b * 17])
        }
        4 => {
            let r = u8::from_str_radix(&clean[0..1], 16).ok()?;
            let g = u8::from_str_radix(&clean[1..2], 16).ok()?;
            let b = u8::from_str_radix(&clean[2..3], 16).ok()?;
            Some([r * 17, g * 17, b * 17])
        }
        6 => {
            let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
            let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
            let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
            Some([r, g, b])
        }
        8 => {
            // 与既有协议保持一致：8 位十六进制按 `#AARRGGBB` 解析
            let r = u8::from_str_radix(&clean[2..4], 16).ok()?;
            let g = u8::from_str_radix(&clean[4..6], 16).ok()?;
            let b = u8::from_str_radix(&clean[6..8], 16).ok()?;
            Some([r, g, b])
        }
        _ => None,
    }
}

fn decode_texture_source(
    source: &str,
    asset_roots: &[PathBuf],
    plugin_vfs: Option<&HashMap<String, Vec<u8>>>,
) -> Option<DecodedTexture> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = if trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("data:") {
        let (meta, payload) = trimmed.split_once(',')?;
        if meta.to_ascii_lowercase().contains(";base64") {
            decode_base64(payload)?
        } else {
            return None;
        }
    } else if let Some(vfs_bytes) = plugin_vfs.and_then(|vfs| {
        let norm = trimmed.replace('\\', "/");
        let clean = norm.trim_start_matches("./");
        vfs.get(clean)
            .or_else(|| clean.strip_prefix("assets/").and_then(|k| vfs.get(k)))
            .cloned()
    }) {
        vfs_bytes
    } else {
        #[cfg(not(target_family = "wasm"))]
        {
            let path_str = trimmed.strip_prefix("file://").unwrap_or(trimmed);
            let direct = PathBuf::from(path_str);
            if direct.is_file() {
                fs::read(&direct).ok()?
            } else {
                let mut found = None;
                for root in asset_roots {
                    let cand = root.join(path_str);
                    if cand.is_file() {
                        if let Ok(b) = fs::read(&cand) {
                            found = Some(b);
                            break;
                        }
                    }
                    if let Some(parent) = root.parent() {
                        let cand2 = parent.join(path_str);
                        if cand2.is_file() {
                            if let Ok(b) = fs::read(&cand2) {
                                found = Some(b);
                                break;
                            }
                        }
                    }
                }
                found?
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = asset_roots;
            crate::file_io::read_bytes(trimmed).ok()?
        }
    };

    let img = decode_bitmap_image(&bytes).ok()?;
    if img.width == 0 || img.height == 0 {
        return None;
    }
    Some(DecodedTexture {
        width: img.width,
        height: img.height,
        rgba: img.rgba,
    })
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for &b in input.as_bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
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
    fn font_probe_matches_disk_fallback_and_missing_face() {
        let mut entry = SystemFontEntry {
            family: String::new(),
            path: None,
            face_index: 7,
            is_cjk_preferred: false,
        };
        assert!(with_system_entry(&entry, |_, _| ()).is_none());
        // A known file suffices here. The callback tests the byte source and
        // face index independently of any fonts installed on this computer.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        entry.path = Some(path.clone());
        let mut calls = 0;
        let value = with_system_entry(&entry, |bytes, index| {
            calls += 1;
            assert_eq!(bytes, include_bytes!("../Cargo.toml"));
            index
        });
        assert_eq!(calls, 1);
        assert_eq!(value, Some(7));
        entry.path = Some(path.join("absent.ttc"));
        assert!(with_system_entry(&entry, |_, _| ()).is_none());
    }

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
        assert_eq!(
            export_rgba[3], 0,
            "exported RGBA corner must remain truly transparent"
        );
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
        assert_eq!(
            preview_img.get_pixel(0, 0).0[3],
            255,
            "preview checkerboard must be opaque"
        );
        assert_ne!(
            preview_img.get_pixel(0, 0).0,
            preview_img.get_pixel(12, 0).0,
            "preview checkerboard tiles must alternate"
        );
    }

    fn test_cube3d_plugin_assets_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins/cube-3d-text/assets")
    }

    #[test]
    fn cube3d_system_font_lazy_conversion_and_cjk_rendering() {
        let assets_dir = crate::core_state::discover_assets_dir();
        let plugin_assets = test_cube3d_plugin_assets_dir();
        let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), true);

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
                viewport_id: "cube3d:preview".to_string(),
                viewport_revision: 0,
                output_width: 1600,
                output_height: 900,
                fov_deg: 35.0,
                export_format: CubeExportFormat::Png,
                suggested_export_name: "cube_3d_text.png".to_string(),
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
        let empty_host = Cube3dHost::load_with_plugin_dir(&assets_dir, None, false);
        assert!(empty_host.available_fonts().is_empty());

        let plugin_assets = test_cube3d_plugin_assets_dir();
        let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);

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
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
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

    #[test]
    fn cube3d_color_parsing_and_all_18_material_presets_render_non_gray() {
        // 1) 全面颜色格式解析验证
        assert_eq!(parse_color_rgb("#f0a"), Some([255, 0, 170]));
        assert_eq!(parse_color_rgb("#7f4668"), Some([127, 70, 104]));
        assert_eq!(parse_color_rgb("#ff345678"), Some([0x34, 0x56, 0x78]));
        assert_eq!(parse_color_rgb("rgb(248,193,39)"), Some([248, 193, 39]));
        assert_eq!(
            parse_color_rgb("rgba( 59, 132, 136, 0.8 )"),
            Some([59, 132, 136])
        );

        // 2) 遍历全部 19 套内置材质预设，验证非灰块渲染与 mode: "image" 纹理采样
        let assets_dir = crate::core_state::discover_assets_dir();
        let plugin_assets = test_cube3d_plugin_assets_dir();
        let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);
        let presets = host.material_preset_names();
        assert_eq!(
            presets.len(),
            19,
            "应完整加载 19 套内置材质预设（default + 18 套 JSON 含 gold），实际: {:?}",
            presets
        );

        let image_presets = [
            "cherry",
            "deepdark",
            "crystal",
            "grass",
            "snow",
            "winter",
            "atmosphere",
            "cracked",
            "gold",
        ];
        for name in &presets {
            let bundle = host
                .get_material_preset(name)
                .cloned()
                .expect("material preset must exist");
            let mut obj = default_cube_object("obj_1", "AB", "Unifont_ASCII_Regular");
            obj.outline_width = 0.0;
            bundle.apply_to_object(&mut obj);

            let state = Cube3dTextState {
                active_object: obj.clone(),
                active_face: CubeMaterialFace::Front,
                active_face_slot: get_face_slot(&obj, &CubeMaterialFace::Front),
                objects: vec![obj],
                selected_object_id: "obj_1".to_string(),
                global_font_id: "Unifont_ASCII_Regular".to_string(),
                available_fonts: host.available_fonts(),
                font_items: Vec::new(),
                material_presets: presets.clone(),
                selected_material_preset: name.clone(),
                camera_yaw_deg: 10.0,
                camera_pitch_deg: 8.0,
                camera_zoom: 1.2,
                transparent_bg: true,
                ssaa_2x: false,
                trim_transparent: false,
                preview_url: crate::mem_images::blank_placeholder(),
                viewport_id: "cube3d:preview".to_string(),
                viewport_revision: 0,
                output_width: 1600,
                output_height: 900,
                fov_deg: 35.0,
                export_format: CubeExportFormat::Png,
                suggested_export_name: "cube_3d_text.png".to_string(),
            };

            let (w, h, rgba) = host
                .render_rgba_sized(&state, 128, 96, false)
                .unwrap_or_else(|e| panic!("preset `{name}` render failed: {e}"));
            assert_eq!((w, h), (128, 96));

            let opaque_pixels: Vec<[u8; 3]> = rgba
                .chunks_exact(4)
                .filter(|px| px[3] == 255)
                .map(|px| [px[0], px[1], px[2]])
                .collect();
            assert!(
                opaque_pixels.len() > 200,
                "preset `{name}` should render visible pixels, got {}",
                opaque_pixels.len()
            );

            // 非 default / cracked 的所有彩色或纹理预设，必须存在明显的彩色通道差（不再退化为灰白 [230,230,230]）
            if name != "default" && name != "cracked" {
                let colored = opaque_pixels
                    .iter()
                    .filter(|p| {
                        let max_c = p[0].max(p[1]).max(p[2]);
                        let min_c = p[0].min(p[1]).min(p[2]);
                        max_c.saturating_sub(min_c) >= 12
                    })
                    .count();
                assert!(
                    colored > 80,
                    "preset `{name}` should render colorful/textured pixels rather than gray fallback (colored={colored})"
                );
            }
            if image_presets.contains(&name.as_str()) {
                assert!(
                    host.resolve_material_texture(&bundle.front.image).is_some(),
                    "image preset `{name}` front texture data URI must decode and cache cleanly"
                );
                // 纹理贴图表面应具有多色像素变化（若退化为纯色/灰块，front 面仅会有极少单一色阶）
                let unique_colors: HashSet<[u8; 3]> = opaque_pixels.iter().copied().collect();
                assert!(
                    unique_colors.len() >= 5,
                    "image preset `{name}` should sample textured pixels with variation, got {} unique colors",
                    unique_colors.len()
                );
            }
        }
    }

    #[test]
    fn cube3d_multi_object_independent_overlays_and_sized_export() {
        let assets_dir = crate::core_state::discover_assets_dir();
        let plugin_assets = test_cube3d_plugin_assets_dir();
        let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);

        let mut left_obj = default_cube_object("obj_left", "A", "Unifont_ASCII_Regular");
        left_obj.x = -1.2;
        left_obj.outline_width = 0.0;
        left_obj.front.mode = CubeMaterialMode::Color;
        left_obj.front.color_hex = "#4080C0".to_string();
        left_obj.overlay = CubeOverlayKind::None;

        let mut right_obj = default_cube_object("obj_right", "A", "Unifont_ASCII_Regular");
        right_obj.x = 1.2;
        right_obj.outline_width = 0.0;
        right_obj.front.mode = CubeMaterialMode::Color;
        right_obj.front.color_hex = "#4080C0".to_string();
        right_obj.overlay = CubeOverlayKind::Gloss;

        let mut state_select_left = Cube3dTextState {
            active_object: left_obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: get_face_slot(&left_obj, &CubeMaterialFace::Front),
            objects: vec![left_obj.clone(), right_obj.clone()],
            selected_object_id: "obj_left".to_string(),
            global_font_id: "Unifont_ASCII_Regular".to_string(),
            available_fonts: host.available_fonts(),
            font_items: Vec::new(),
            material_presets: host.material_preset_names(),
            selected_material_preset: "default".to_string(),
            camera_yaw_deg: 0.0,
            camera_pitch_deg: 0.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: false,
            trim_transparent: false,
            preview_url: crate::mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };

        let (w1, h1, rgba_sel_left) = host
            .render_rgba_sized(&state_select_left, 240, 120, false)
            .expect("render with left selected");

        state_select_left.selected_object_id = "obj_right".to_string();
        let (w2, h2, rgba_sel_right) = host
            .render_rgba_sized(&state_select_left, 240, 120, false)
            .expect("render with right selected");

        assert_eq!((w1, h1), (240, 120));
        assert_eq!((w2, h2), (240, 120));
        // 切换选中对象绝对不能影响各自独立 overlay 的渲染结果
        assert_eq!(
            rgba_sel_left, rgba_sel_right,
            "switching selected_object_id must not cause overlay bleeding across objects"
        );

        // 左半屏 (None) 与右半屏 (Gloss) 平均亮度应有明显差异（Gloss 更亮）
        let half_avg_luma = |x_range: std::ops::Range<usize>| -> f64 {
            let mut sum = 0u64;
            let mut cnt = 0u64;
            for y in 0..120 {
                for x in x_range.clone() {
                    let off = (y * 240 + x) * 4;
                    if rgba_sel_left[off + 3] == 255 {
                        sum += rgba_sel_left[off] as u64
                            + rgba_sel_left[off + 1] as u64
                            + rgba_sel_left[off + 2] as u64;
                        cnt += 1;
                    }
                }
            }
            assert!(cnt > 50);
            sum as f64 / cnt as f64
        };
        let left_luma = half_avg_luma(0..120);
        let right_luma = half_avg_luma(120..240);
        assert!(
            right_luma > left_luma + 15.0,
            "Gloss object (right={right_luma:.1}) should be visibly brighter than None object (left={left_luma:.1})"
        );

        // 自定义分辨率 PNG 导出与零拷贝预览 RGBA 验证
        let sized_png = host
            .export_png_sized(&state_select_left, 320, 180)
            .expect("export_png_sized should succeed");
        let img = image::load_from_memory(&sized_png).unwrap();
        assert_eq!((img.width(), img.height()), (320, 180));

        let (pw, ph, preview_rgba) = host
            .render_preview_rgba(&state_select_left, 200, 100)
            .expect("render_preview_rgba should succeed");
        assert_eq!((pw, ph), (200, 100));
        assert_eq!(preview_rgba[3], 255, "preview RGBA composites checkerboard");
    }

    #[test]
    fn cube3d_pattern_repeat_scale_gradient_orientation_and_gold_multiface_parity() {
        let assets_dir = crate::core_state::discover_assets_dir();
        let plugin_assets = test_cube3d_plugin_assets_dir();
        let mut host = Cube3dHost::load_with_plugin_dir(&assets_dir, Some(&plugin_assets), false);

        // 1) Gradient orientation matches Three.js CanvasTexture (top v=1 = start, bottom v=0 = end)
        //    and clamps at edges instead of wrapping v=1 back to 0.
        let grad_opt = CubeTextMaterialOption {
            mode: "gradient".to_string(),
            color: "#ffffff".to_string(),
            color_gradual_start: "#ff0000".to_string(),
            color_gradual_end: "#0000ff".to_string(),
            repeat: 1.0,
            offset: 0.0,
            image: String::new(),
            repeat_x: 1.0,
            repeat_y: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        };
        assert_eq!(
            sample_material_rgb(Some(&grad_opt), None, 0.5, 1.0),
            [255, 0, 0]
        );
        assert_eq!(
            sample_material_rgb(Some(&grad_opt), None, 0.5, 0.0),
            [0, 0, 255]
        );
        assert_eq!(
            sample_material_rgb(Some(&grad_opt), None, 0.5, 1.5),
            [255, 0, 0]
        );
        assert_eq!(
            sample_material_rgb(Some(&grad_opt), None, 0.5, -0.5),
            [0, 0, 255]
        );

        // 2) Texture boundary sampling: v=0 maps to bottom row (y=1), not top row (y=0).
        let tex_2x2 = DecodedTexture {
            width: 2,
            height: 2,
            // row 0 (top): red, green; row 1 (bottom): blue, yellow
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
            ],
        };
        let tex_opt = CubeTextMaterialOption {
            mode: "image".to_string(),
            repeat: 1.0,
            repeat_x: 1.0,
            repeat_y: 1.0,
            offset: 0.0,
            offset_x: 0.0,
            offset_y: 0.0,
            ..Default::default()
        };
        assert_eq!(
            sample_material_rgb(Some(&tex_opt), Some(&tex_2x2), 0.1, 0.0),
            [0, 0, 255],
            "v=0 must sample bottom row rather than wrapping to top row"
        );
        assert_eq!(
            sample_material_rgb(Some(&tex_opt), Some(&tex_2x2), 0.1, 0.99),
            [255, 0, 0],
            "v near 1 must sample top row"
        );

        // 3) Per-object aspect-ratio repeatScale keeps pixel patterns 1:1 on wide text.
        let cherry = host
            .get_material_preset("cherry")
            .cloned()
            .expect("cherry preset");
        let mut wide_obj = default_cube_object("obj_wide", "MISARIN", "Unifont_ASCII_Regular");
        wide_obj.outline_width = 0.0;
        cherry.apply_to_object(&mut wide_obj);
        assert_eq!(wide_obj.front.repeat, 1.0);
        assert_eq!(wide_obj.front.repeat_y, 2.0);
        assert_eq!(wide_obj.overlay, CubeOverlayKind::None);

        let wide_state = Cube3dTextState {
            active_object: wide_obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: get_face_slot(&wide_obj, &CubeMaterialFace::Front),
            objects: vec![wide_obj],
            selected_object_id: "obj_wide".to_string(),
            global_font_id: "Unifont_ASCII_Regular".to_string(),
            available_fonts: host.available_fonts(),
            font_items: Vec::new(),
            material_presets: host.material_preset_names(),
            selected_material_preset: "cherry".to_string(),
            camera_yaw_deg: 0.0,
            camera_pitch_deg: 0.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: false,
            trim_transparent: false,
            preview_url: crate::mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };
        let scene = host
            .build_scene(&wide_state)
            .expect("build wide cherry scene");
        let width = (scene.bounds_max[0] - scene.bounds_min[0]).abs();
        let height = (scene.bounds_max[1] - scene.bounds_min[1]).abs();
        let expected_rx = 1.0 * (width / height);
        let front_mat = scene
            .materials
            .iter()
            .find(|m| m.slot == "front")
            .expect("front material");
        assert!(
            (front_mat.option.repeat_x - expected_rx).abs() < 0.05
                && front_mat.option.repeat_x > 3.0,
            "front repeat_x should scale by W/H (~{expected_rx:.2}), got {}",
            front_mat.option.repeat_x
        );
        assert!(
            (front_mat.option.repeat_y - 2.0).abs() < 1e-4,
            "cherry front repeat_y must remain 2.0, got {}",
            front_mat.option.repeat_y
        );

        // 4) Gold preset shares one 16x16 image across all 6 faces with distinct repeat/offset.
        let gold = host
            .get_material_preset("gold")
            .cloned()
            .expect("gold preset");
        let mut gold_obj = default_cube_object("obj_gold", "GOLD", "Unifont_ASCII_Regular");
        gold.apply_to_object(&mut gold_obj);
        assert!((gold_obj.front.repeat - 1.445).abs() < 1e-6);
        assert!((gold_obj.front.repeat_y - 1.62).abs() < 1e-6);
        assert!((gold_obj.up.repeat - 0.005).abs() < 1e-6);
        assert!((gold_obj.up.repeat_y - 0.1).abs() < 1e-6);
        assert!((gold_obj.left.repeat - 0.005).abs() < 1e-6);
        assert!((gold_obj.left.offset - 4.74).abs() < 1e-6);
        assert!((gold_obj.down.repeat - 0.1).abs() < 1e-6);
        assert!((gold_obj.down.repeat_y - 0.1).abs() < 1e-6);

        // 5) Unlit default (`CubeOverlayKind::None`) must render exact flat front color without washout.
        let mut flat_obj = default_cube_object("obj_flat", "H", "Unifont_ASCII_Regular");
        flat_obj.outline_width = 0.0;
        flat_obj.front.mode = CubeMaterialMode::Color;
        flat_obj.front.color_hex = "#306090".to_string();
        let flat_state = Cube3dTextState {
            active_object: flat_obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: get_face_slot(&flat_obj, &CubeMaterialFace::Front),
            objects: vec![flat_obj],
            selected_object_id: "obj_flat".to_string(),
            global_font_id: "Unifont_ASCII_Regular".to_string(),
            available_fonts: host.available_fonts(),
            font_items: Vec::new(),
            material_presets: host.material_preset_names(),
            selected_material_preset: "default".to_string(),
            camera_yaw_deg: 0.0,
            camera_pitch_deg: 0.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: false,
            trim_transparent: false,
            preview_url: crate::mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };
        let (_, _, flat_rgba) = host
            .render_rgba_sized(&flat_state, 160, 120, false)
            .expect("render flat unlit");
        let exact_matches = flat_rgba
            .chunks_exact(4)
            .filter(|px| px[3] == 255 && px[0] == 0x30 && px[1] == 0x60 && px[2] == 0x90)
            .count();
        assert!(
            exact_matches > 200,
            "CubeOverlayKind::None must preserve exact unlit RGB (#306090), got {exact_matches} exact px"
        );
    }
}
