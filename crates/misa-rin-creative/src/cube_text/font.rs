use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use ttf_parser::{Face, GlyphId, OutlineBuilder, name_id};

use super::CubeTextFontConvertResult;

#[derive(Deserialize)]
pub(super) struct FontJson {
    pub(super) glyphs: HashMap<String, GlyphJson>,
    #[serde(default)]
    #[serde(rename = "familyName")]
    pub(super) family_name: Option<String>,
    #[serde(default)]
    pub(super) resolution: Option<f64>,
}

#[derive(Deserialize)]
pub(super) struct GlyphJson {
    #[serde(default)]
    pub(super) ha: Option<f64>,
    #[serde(default)]
    pub(super) x_min: Option<f64>,
    #[serde(default)]
    pub(super) x_max: Option<f64>,
    #[serde(default)]
    pub(super) o: Option<String>,
}


pub(super) fn convert_ttf_face_to_font_json(
    bytes: &[u8],
    face_index: u32,
    only_chars: Option<&HashSet<char>>,
) -> Result<CubeTextFontConvertResult, String> {
    let face =
        Face::parse(bytes, face_index).map_err(|error| format!("TTF 字体解析失败: {error:?}"))?;
    let units_per_em = f64::from(face.units_per_em()).max(1.0);
    let scale = (1000.0 * 100.0) / (units_per_em * 72.0);
    let family_name = font_name(&face).unwrap_or_else(|| "Custom Font".to_string());
    let mut glyphs: Map<String, Value> = Map::new();
    if let Some(target_chars) = only_chars {
        for &ch in target_chars {
            if ch == '\0' {
                continue;
            }
            let Some(glyph_id) = face.glyph_index(ch) else {
                continue;
            };
            if let Some(value) = glyph_json_for_ttf_glyph(&face, glyph_id, scale) {
                glyphs.insert(ch.to_string(), value);
            }
        }
    } else {
        let mut seen = HashSet::<u32>::new();
        if let Some(cmap) = face.tables().cmap {
            for subtable in cmap.subtables {
                if !subtable.is_unicode() {
                    continue;
                }
                subtable.codepoints(|codepoint| {
                    if codepoint == 0 || !seen.insert(codepoint) {
                        return;
                    }
                    let Some(ch) = char::from_u32(codepoint) else {
                        return;
                    };
                    let Some(glyph_id) = face.glyph_index(ch) else {
                        return;
                    };
                    if let Some(value) = glyph_json_for_ttf_glyph(&face, glyph_id, scale) {
                        glyphs.insert(ch.to_string(), value);
                    }
                });
            }
        }
    }
    if glyphs.is_empty() {
        return Err("字体中没有可转换的 Unicode 轮廓字形".to_string());
    }

    let bbox = face.global_bounding_box();
    let underline = face.underline_metrics();
    let root = json!({
        "glyphs": glyphs,
        "familyName": family_name,
        "ascender": round_f64(f64::from(face.ascender()) * scale),
        "descender": round_f64(f64::from(face.descender()) * scale),
        "underlinePosition": underline
            .map(|metrics| round_f64(f64::from(metrics.position) * scale))
            .unwrap_or(0),
        "underlineThickness": underline
            .map(|metrics| round_f64(f64::from(metrics.thickness) * scale))
            .unwrap_or(0),
        "boundingBox": {
            "yMin": round_f64(f64::from(bbox.y_min) * scale),
            "xMin": round_f64(f64::from(bbox.x_min) * scale),
            "yMax": round_f64(f64::from(bbox.y_max) * scale),
            "xMax": round_f64(f64::from(bbox.x_max) * scale),
        },
        "resolution": 1000,
        "original_font_information": font_names_json(&face),
        "cssFontWeight": if face.is_bold() { "bold" } else { "normal" },
        "cssFontStyle": if face.is_italic() { "italic" } else { "normal" },
    });
    let json =
        serde_json::to_string(&root).map_err(|error| format!("字体 JSON 生成失败: {error}"))?;
    Ok(CubeTextFontConvertResult {
        font_id: family_name,
        json,
    })
}

fn glyph_json_for_ttf_glyph(face: &Face<'_>, glyph_id: GlyphId, scale: f64) -> Option<Value> {
    let mut builder = FaceTypeOutlineBuilder::new(scale);
    let bounds = face.outline_glyph(glyph_id, &mut builder)?;
    if builder.commands.trim().is_empty() {
        return None;
    }
    Some(json!({
        "ha": round_f64(f64::from(face.glyph_hor_advance(glyph_id).unwrap_or_default()) * scale),
        "x_min": round_f64(f64::from(bounds.x_min) * scale),
        "x_max": round_f64(f64::from(bounds.x_max) * scale),
        "o": builder.commands.trim_end(),
    }))
}

fn font_name(face: &Face<'_>) -> Option<String> {
    let preferred = [
        name_id::FULL_NAME,
        name_id::TYPOGRAPHIC_FAMILY,
        name_id::FAMILY,
    ];
    for target in preferred {
        let mut fallback = None;
        for name in face.names() {
            if name.name_id != target {
                continue;
            }
            let Some(value) = name.to_string() else {
                continue;
            };
            let trimmed = value.trim();
            if trimmed.is_empty() {
                continue;
            }
            if name.language_id == 0x0409 || name.language_id == 0 {
                return Some(trimmed.to_string());
            }
            fallback.get_or_insert_with(|| trimmed.to_string());
        }
        if fallback.is_some() {
            return fallback;
        }
    }
    None
}

fn font_names_json(face: &Face<'_>) -> Value {
    let mut by_id: BTreeMap<String, String> = BTreeMap::new();
    for name in face.names() {
        let Some(value) = name.to_string() else {
            continue;
        };
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        by_id
            .entry(name.name_id.to_string())
            .or_insert_with(|| trimmed.to_string());
    }
    json!(by_id)
}

fn round_f64(value: f64) -> i64 {
    value.round() as i64
}

pub(super) struct FaceTypeOutlineBuilder {
    scale: f64,
    pub(super) commands: String,
}

impl FaceTypeOutlineBuilder {
    pub(super) fn new(scale: f64) -> Self {
        Self {
            scale,
            commands: String::new(),
        }
    }

    fn push_point(&mut self, x: f32, y: f32) {
        self.commands.push_str(&format!(
            "{} {} ",
            round_f64(f64::from(x) * self.scale),
            round_f64(f64::from(y) * self.scale)
        ));
    }
}

impl OutlineBuilder for FaceTypeOutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push_str("m ");
        self.push_point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push_str("l ");
        self.push_point(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.commands.push_str("q ");
        self.push_point(x1, y1);
        self.push_point(x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.commands.push_str("b ");
        self.push_point(x1, y1);
        self.push_point(x2, y2);
        self.push_point(x, y);
    }

    fn close(&mut self) {
        self.commands.push_str("z ");
    }
}

