//! Cube 3D Art Text host: manages bundled fonts, on-demand lazy system font conversion,
//! 18 material presets, TTF conversion, mesh generation (`misa_rin_creative::cube_text`),
//! software Z-buffer preview/PNG rasterization (with 2×2 SSAA, transparent background,
//! trim, and 8 highlight overlays), and GLB / glTF / OBJ / STL / workspace & material JSON
//! export/import.

mod fonts;
mod materials;
mod render;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

pub use materials::{
    CubeMaterialSlotJson, CubeMaterialsBundle, apply_face_slot, default_cube_object, get_face_slot,
    parse_color_rgb,
};
#[cfg(test)]
use fonts::with_system_entry;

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

