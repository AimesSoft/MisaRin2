use std::fs;
use std::path::Path;

use misa_rin_creative::cube_text::CubeTextMaterialOption;
use misa_rin_protocol::misarin::{
    Cube3dTextState, CubeMaterialFace, CubeMaterialMode, CubeMaterialSlotState, CubeOverlayKind,
    CubeTextObjectState,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Cube3dHost;

fn default_one_f64() -> f64 {
    1.0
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

pub(super) fn parse_material_json_text(text: &str) -> Result<CubeMaterialsBundle, String> {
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


pub(super) fn slot_to_engine(slot: &CubeMaterialSlotState) -> CubeTextMaterialOption {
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

pub(super) fn parse_material_text_index(material_name: &str) -> Option<usize> {
    let rest = material_name.strip_prefix("text")?;
    let (num_str, _) = rest.split_once('_')?;
    let one_based = num_str.parse::<usize>().ok()?;
    one_based.checked_sub(1)
}

pub(super) fn overlay_to_str(overlay: &CubeOverlayKind) -> &'static str {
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

