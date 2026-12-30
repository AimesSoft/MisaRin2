mod contour;
mod export;
mod extrude;
mod font;
mod math;

use std::collections::HashSet;
use ttf_parser::Face;

use export::{export_gltf, export_obj, export_stl};
use extrude::build_scene;
use font::{FaceTypeOutlineBuilder, convert_ttf_face_to_font_json};

#[derive(Clone, Debug, Default)]
pub struct CubeTextFontAsset {
    pub id: String,
    pub json: String,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextMaterialOption {
    pub mode: String,
    pub color: String,
    pub color_gradual_start: String,
    pub color_gradual_end: String,
    pub repeat: f32,
    pub offset: f32,
    pub image: String,
    pub repeat_x: f32,
    pub repeat_y: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextMaterials {
    pub front: CubeTextMaterialOption,
    pub back: CubeTextMaterialOption,
    pub up: CubeTextMaterialOption,
    pub down: CubeTextMaterialOption,
    pub left: CubeTextMaterialOption,
    pub right: CubeTextMaterialOption,
    pub outline: CubeTextMaterialOption,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextOptions {
    pub size: f32,
    pub depth: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rot_y: f32,
    pub rot_x: f32,
    pub rot_z: f32,
    pub outline_width: f32,
    pub letter_spacing: f32,
    pub spacing_width: f32,
    pub overlay: String,
    pub materials: CubeTextMaterials,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextObject {
    pub content: String,
    pub font_id: String,
    pub opts: CubeTextOptions,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextSceneMaterial {
    pub name: String,
    pub slot: String,
    pub option: CubeTextMaterialOption,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextScene {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
    pub material_indices: Vec<i32>,
    pub materials: Vec<CubeTextSceneMaterial>,
    pub bounds_min: Vec<f32>,
    pub bounds_max: Vec<f32>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextExportResult {
    pub file_name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CubeTextFontConvertResult {
    pub font_id: String,
    pub json: String,
}


pub fn cube_text_build_scene(
    fonts: Vec<CubeTextFontAsset>,
    global_font_id: String,
    texts: Vec<CubeTextObject>,
) -> Result<CubeTextScene, String> {
    build_scene(fonts, global_font_id, texts)
}

pub fn cube_text_export_scene(
    fonts: Vec<CubeTextFontAsset>,
    global_font_id: String,
    texts: Vec<CubeTextObject>,
    format: String,
) -> Result<CubeTextExportResult, String> {
    let scene = build_scene(fonts, global_font_id, texts)?;
    let normalized = format.trim().to_ascii_lowercase();
    let (file_name, mime_type, bytes) = match normalized.as_str() {
        "obj" => (
            "cube-3d-text.obj".to_string(),
            "text/plain".to_string(),
            export_obj(&scene),
        ),
        "stl" => (
            "cube-3d-text.stl".to_string(),
            "model/stl".to_string(),
            export_stl(&scene),
        ),
        "gltf" => (
            "cube-3d-text.gltf".to_string(),
            "model/gltf+json".to_string(),
            export_gltf(&scene, false)?,
        ),
        "glb" => (
            "cube-3d-text.glb".to_string(),
            "model/gltf-binary".to_string(),
            export_gltf(&scene, true)?,
        ),
        _ => {
            return Err(format!("不支持的艺术字体导出格式: {}", format.trim()));
        }
    };
    Ok(CubeTextExportResult {
        file_name,
        mime_type,
        bytes,
        warnings: scene.warnings,
    })
}

pub fn cube_text_convert_ttf_to_font_json(
    bytes: Vec<u8>,
) -> Result<CubeTextFontConvertResult, String> {
    convert_ttf_face_to_font_json(&bytes, 0, None)
}

/// 将指定面索引的 TTF/OTF/TTC 字节转换为 Cube 3D 字体 JSON。
/// 当 `only_chars` 为 `Some(chars)` 时仅按需转换目标字符集（毫秒级），避免巨型 CJK 字体全量转换卡顿。
pub fn cube_text_convert_ttf_face_to_font_json(
    bytes: &[u8],
    face_index: u32,
    only_chars: Option<&HashSet<char>>,
) -> Result<CubeTextFontConvertResult, String> {
    convert_ttf_face_to_font_json(bytes, face_index, only_chars)
}

/// 快速检查给定 TTF/OTF/TTC 面是否能被 `ttf_parser` 解析且为指定字符提供非空矢量轮廓。
pub fn cube_text_face_has_outline_for_char(bytes: &[u8], face_index: u32, ch: char) -> bool {
    let Ok(face) = Face::parse(bytes, face_index) else {
        return false;
    };
    let Some(glyph_id) = face.glyph_index(ch) else {
        return false;
    };
    let units_per_em = f64::from(face.units_per_em()).max(1.0);
    let scale = (1000.0 * 100.0) / (units_per_em * 72.0);
    let mut builder = FaceTypeOutlineBuilder::new(scale);
    face.outline_glyph(glyph_id, &mut builder).is_some() && !builder.commands.trim().is_empty()
}

