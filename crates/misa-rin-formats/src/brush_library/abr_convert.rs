use std::collections::HashSet;
use std::fs;
use std::path::Path;

use image::ImageEncoder;

use crate::{FormatError, Result};

use super::package::BrushPackageCodec;
use super::preset::{BrushPreset, BrushShape, BrushShapeFileType};

// ---------------------------------------------------------------------------
// ABR -> MRB 转换器（调用 crate::abr::abr_decode）
// ---------------------------------------------------------------------------

/// 转换后的单个原生 `.mrb` 笔刷包。
#[derive(Debug, Clone)]
pub struct AbrConvertedPackage {
    pub preset_id: String,
    pub preset_name: String,
    pub preset: BrushPreset,
    pub shape_png_bytes: Vec<u8>,
    pub package_bytes: Vec<u8>,
}

/// `.abr` 批量转换为 `.mrb` 的结果。
#[derive(Debug, Clone)]
pub struct AbrNativeConversionResult {
    pub version: i32,
    pub subversion: i32,
    pub packages: Vec<AbrConvertedPackage>,
}

/// 调用 `crate::abr::abr_decode` 将 Photoshop `.abr` 字节流转换为一组原生 `.mrb` 笔刷包。
pub fn convert_abr_bytes_to_mrb(
    abr_bytes: &[u8],
    file_name: Option<&str>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<AbrNativeConversionResult> {
    let abr_data = crate::abr::abr_decode(abr_bytes.to_vec(), file_name.map(ToString::to_string))
        .map_err(FormatError::InvalidData)?;

    if abr_data.tips.is_empty() {
        return Err(FormatError::InvalidData("ABR 中没有可导入的笔刷".into()));
    }

    let source_stem = file_name
        .and_then(|f| Path::new(f).file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("abr_brush");
    let source_base = sanitize_file_id(source_stem, "brush");

    let mut packages = Vec::new();
    for (i, tip) in abr_data.tips.iter().enumerate() {
        if tip.width <= 0
            || tip.height <= 0
            || tip.alpha_mask.len() != (tip.width as usize) * (tip.height as usize)
        {
            continue;
        }
        let shape_png_bytes =
            encode_alpha_mask_png(&tip.alpha_mask, tip.width as u32, tip.height as u32)?;

        let raw_name = tip.name.trim();
        let base_name = if raw_name.is_empty() {
            format!("{source_base}_{}", i + 1)
        } else {
            raw_name.to_string()
        };
        let base_id = sanitize_file_id(&base_name, "brush");
        let preset_id = unique_id(&base_id, used_ids);
        used_ids.insert(preset_id.clone());
        let preset_name = unique_name(&base_name, used_names);
        used_names.insert(preset_name.clone());

        let spacing = tip
            .spacing
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(f64::from)
            .unwrap_or(0.25);
        let antialias_level = match tip.antialias {
            None => 1,
            Some(false) => 0,
            Some(true) => 1,
        };

        let preset = BrushPreset {
            id: preset_id.clone(),
            name: preset_name.clone(),
            shape: BrushShape::Circle,
            shape_id: Some(format!("{preset_id}_shape")),
            author: Some("ABR Import".to_string()),
            version: Some(format!("ABR {}.{}", abr_data.version, abr_data.subversion)),
            spacing,
            hardness: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            rotation_jitter: 0.0,
            antialias_level,
            hollow_ratio: 0.7,
            ..BrushPreset::default()
        }
        .sanitized();

        let shape_file_name = format!("{preset_id}_shape.png");
        let package_bytes = BrushPackageCodec::encode(
            &preset,
            Some(&shape_png_bytes),
            Some(&shape_file_name),
            Some(BrushShapeFileType::Png),
            None,
            None,
            true,
        )?;

        packages.push(AbrConvertedPackage {
            preset_id,
            preset_name,
            preset,
            shape_png_bytes,
            package_bytes,
        });
    }

    if packages.is_empty() {
        return Err(FormatError::InvalidData("ABR 笔尖转换结果为空".into()));
    }

    Ok(AbrNativeConversionResult {
        version: abr_data.version,
        subversion: abr_data.subversion,
        packages,
    })
}

/// 从磁盘路径读取 `.abr` 并转换为原生 `.mrb` 笔刷包列表。
pub fn convert_abr_file_to_mrb(
    path: impl AsRef<Path>,
    used_ids: &mut HashSet<String>,
    used_names: &mut HashSet<String>,
) -> Result<AbrNativeConversionResult> {
    let path = path.as_ref();
    let bytes = fs::read(path)?;
    let file_name = path.file_name().and_then(|n| n.to_str());
    convert_abr_bytes_to_mrb(&bytes, file_name, used_ids, used_names)
}

fn encode_alpha_mask_png(mask: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut rgba = Vec::with_capacity(mask.len() * 4);
    for &a in mask {
        rgba.push(255);
        rgba.push(255);
        rgba.push(255);
        rgba.push(a);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| FormatError::InvalidData(format!("编码笔尖 PNG 失败: {e}")))?;
    Ok(out)
}

pub(super) fn shape_bytes_equal(a: &[u8], b: &[u8], file_type: BrushShapeFileType) -> bool {
    a == b
        || (file_type == BrushShapeFileType::Svg
            && normalize_line_endings(a).trim_ascii() == normalize_line_endings(b).trim_ascii())
}

pub(super) fn normalize_line_endings(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 1;
            }
            out.push(b'\n');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    out
}

pub(crate) fn sanitize_file_id(raw: &str, fallback: &str) -> String {
    let sanitized: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.is_empty() {
        fallback.to_string()
    } else {
        sanitized
    }
}

pub(super) fn title_case_id(id: &str) -> String {
    let replaced = id.replace(['_', '-'], " ");
    let mut chars = replaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn unique_id(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    let mut counter = 2usize;
    loop {
        let candidate = format!("{base}_{counter}");
        if !used.contains(&candidate) {
            return candidate;
        }
        counter += 1;
    }
}

pub(crate) fn unique_name(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    let mut counter = 2usize;
    loop {
        let candidate = format!("{base} {counter}");
        if !used.contains(&candidate) {
            return candidate;
        }
        counter += 1;
    }
}
