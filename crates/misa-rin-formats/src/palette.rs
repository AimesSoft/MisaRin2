//! 调色盘读写（`.gpl` / `.ase` / `.aseprite` / `.json`）与画布智能提色、主色渐变调色盘生成。
//!
//! 对照原 Dart `palette_importer.dart`、`palette_exporter.dart` 与 `painting_board_palette.dart` 实现。

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{FormatError, Result};

/// 智能提色最小颜色数量。
pub const MIN_PALETTE_COLOR_COUNT: usize = 2;
/// 智能提色最大颜色数量。
pub const MAX_PALETTE_COLOR_COUNT: usize = 32;
const PALETTE_MIN_COLOR_DISTANCE: f64 = 0.12;
const PALETTE_DUPLICATE_EPSILON: f64 = 0.01;

/// 调色盘色块（RGBA 8-bit）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaletteColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl PaletteColor {
    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 0xFF }
    }

    pub const fn from_argb32(argb: u32) -> Self {
        Self {
            a: ((argb >> 24) & 0xff) as u8,
            r: ((argb >> 16) & 0xff) as u8,
            g: ((argb >> 8) & 0xff) as u8,
            b: (argb & 0xff) as u8,
        }
    }

    pub const fn to_argb32(self) -> u32 {
        ((self.a as u32) << 24)
            | ((self.r as u32) << 16)
            | ((self.g as u32) << 8)
            | (self.b as u32)
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn to_hex(self) -> String {
        if self.a == 0xFF {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.a, self.r, self.g, self.b)
        }
    }
}

/// 调色盘导入结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteData {
    pub name: String,
    pub colors: Vec<PaletteColor>,
}

/// 支持的调色盘导出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaletteFormat {
    Gimp,
    Aseprite,
    Json,
}

/// 支持的调色盘扩展名列表。
pub const SUPPORTED_PALETTE_EXTENSIONS: &[&str] = &["gpl", "ase", "aseprite", "json"];

/// 根据扩展名导入调色盘（`.gpl` / `.ase` / `.aseprite` / `.json`）。
pub fn import_palette(
    data: &[u8],
    extension: &str,
    file_name: Option<&str>,
) -> Result<PaletteData> {
    let ext = extension.trim().trim_start_matches('.').to_ascii_lowercase();
    match ext.as_str() {
        "gpl" => parse_gimp_palette(data, file_name),
        "ase" | "aseprite" => parse_aseprite_palette(data, file_name),
        "json" => parse_json_palette(data, file_name),
        _ => Err(FormatError::Unsupported(format!(
            "暂不支持该调色盘格式 ({extension})。"
        ))),
    }
}

/// 导出调色盘为指定格式字节流（GIMP `.gpl` / Aseprite `.ase`/`.aseprite` / `.json`）。
pub fn export_palette(
    format: PaletteFormat,
    palette_name: &str,
    colors: &[PaletteColor],
) -> Result<Vec<u8>> {
    if colors.is_empty() {
        return Err(FormatError::InvalidData("调色盘没有可导出的颜色。".into()));
    }
    match format {
        PaletteFormat::Gimp => Ok(encode_gimp_palette(palette_name, colors)),
        PaletteFormat::Aseprite => Ok(encode_aseprite_palette(colors)),
        PaletteFormat::Json => encode_json_palette(palette_name, colors),
    }
}

// ---------------------------------------------------------------------------
// GIMP (.gpl)
// ---------------------------------------------------------------------------

fn parse_gimp_palette(data: &[u8], file_name: Option<&str>) -> Result<PaletteData> {
    let content = String::from_utf8_lossy(data);
    let mut lines = content.lines();
    let Some(first) = lines.next() else {
        return Err(FormatError::InvalidData("GIMP 调色盘为空。".into()));
    };
    if !first.trim().to_ascii_lowercase().starts_with("gimp palette") {
        return Err(FormatError::InvalidData(
            "不是有效的 GIMP Palette 文件。".into(),
        ));
    }

    let mut name = file_name.unwrap_or("GIMP 调色盘").to_string();
    let mut colors = Vec::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.len() >= 5 && line[..5].eq_ignore_ascii_case("name:") {
            name = line[5..].trim().to_string();
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let (Ok(r), Ok(g), Ok(b)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<i32>(),
            parts[2].parse::<i32>(),
        ) else {
            continue;
        };
        colors.push(PaletteColor::from_rgb(
            r.clamp(0, 255) as u8,
            g.clamp(0, 255) as u8,
            b.clamp(0, 255) as u8,
        ));
    }

    if colors.is_empty() {
        return Err(FormatError::InvalidData(
            "该 GIMP 调色盘没有有效的颜色数据。".into(),
        ));
    }

    let final_name = if name.trim().is_empty() {
        file_name.unwrap_or("调色盘").to_string()
    } else {
        name
    };
    Ok(PaletteData {
        name: final_name,
        colors,
    })
}

fn encode_gimp_palette(palette_name: &str, colors: &[PaletteColor]) -> Vec<u8> {
    let name = if palette_name.trim().is_empty() {
        "调色盘"
    } else {
        palette_name.trim()
    };
    let columns = colors.len().clamp(1, 16);
    let mut out = String::new();
    out.push_str("GIMP Palette\n");
    out.push_str(&format!("Name: {name}\n"));
    out.push_str(&format!("Columns: {columns}\n"));
    out.push_str("# Generated by Misa Rin\n");
    for c in colors {
        out.push_str(&format!("{:>3} {:>3} {:>3}\n", c.r, c.g, c.b));
    }
    out.into_bytes()
}

// ---------------------------------------------------------------------------
// Aseprite (.ase / .aseprite) — 块 0x2019, 0x0004, 0x0011
// ---------------------------------------------------------------------------

fn parse_aseprite_palette(data: &[u8], file_name: Option<&str>) -> Result<PaletteData> {
    if data.len() < 128 {
        return Err(FormatError::InvalidData(
            "Aseprite 文件长度不足 128 字节。".into(),
        ));
    }
    let mut reader = PaletteLeReader::new(data);
    let _file_size = reader.read_u32()?;
    let magic = reader.read_u16()?;
    if magic != 0xA5E0 {
        return Err(FormatError::InvalidData(
            "不是有效的 Aseprite 文件（魔数不匹配）。".into(),
        ));
    }
    let frame_count = reader.read_u16()?;
    reader.skip(120);

    let default_name = file_name.unwrap_or("Aseprite 调色盘").to_string();

    for _frame in 0..frame_count {
        let _frame_bytes = reader.read_u32()?;
        let frame_magic = reader.read_u16()?;
        if frame_magic != 0xF1FA {
            return Err(FormatError::InvalidData("无效的 Aseprite 文件。".into()));
        }
        let old_chunk_count = reader.read_u16()? as u32;
        let _duration = reader.read_u16()?;
        reader.skip(2);
        let chunk_count = reader.read_u32()?;
        let actual_chunk_count = if chunk_count == 0 {
            old_chunk_count
        } else {
            chunk_count
        };

        for _chunk in 0..actual_chunk_count {
            let chunk_size = reader.read_u32()? as usize;
            let chunk_type = reader.read_u16()?;
            let chunk_data_end = reader.offset.saturating_add(chunk_size.saturating_sub(6));
            if chunk_type == 0x2019 {
                let colors = read_aseprite_palette_chunk(&mut reader)?;
                return Ok(PaletteData {
                    name: default_name,
                    colors,
                });
            } else if chunk_type == 0x0004 || chunk_type == 0x0011 {
                let colors = read_aseprite_old_palette_chunk(&mut reader, chunk_type == 0x0011)?;
                return Ok(PaletteData {
                    name: default_name,
                    colors,
                });
            }
            reader.seek(chunk_data_end);
        }
    }

    Err(FormatError::InvalidData(
        "文件中不包含可用的调色盘。".into(),
    ))
}

fn read_aseprite_palette_chunk(reader: &mut PaletteLeReader<'_>) -> Result<Vec<PaletteColor>> {
    let palette_size = reader.read_u32()? as usize;
    let _first_index = reader.read_u32()?;
    let _last_index = reader.read_u32()?;
    reader.skip(8);
    let mut colors = Vec::with_capacity(palette_size.min(4096));
    for _ in 0..palette_size {
        let flags = reader.read_u16()?;
        let r = reader.read_u8()?;
        let g = reader.read_u8()?;
        let b = reader.read_u8()?;
        let a = reader.read_u8()?;
        if (flags & 0x0001) != 0 {
            let _name = reader.read_string()?;
        }
        colors.push(PaletteColor::from_rgba(r, g, b, a));
    }
    if colors.is_empty() {
        return Err(FormatError::InvalidData("Aseprite 调色盘为空。".into()));
    }
    Ok(colors)
}

fn read_aseprite_old_palette_chunk(
    reader: &mut PaletteLeReader<'_>,
    is_six_bit: bool,
) -> Result<Vec<PaletteColor>> {
    let packet_count = reader.read_u16()?;
    let mut entries: [Option<PaletteColor>; 256] = [None; 256];
    let mut index = 0usize;
    for _ in 0..packet_count {
        let skip = reader.read_u8()? as usize;
        index = (index + skip).min(256);
        let raw_count = reader.read_u8()? as usize;
        let color_count = if raw_count == 0 { 256 } else { raw_count };
        for _ in 0..color_count {
            let r = reader.read_u8()?;
            let g = reader.read_u8()?;
            let b = reader.read_u8()?;
            if index >= 256 {
                continue;
            }
            entries[index] = Some(PaletteColor::from_rgb(
                if is_six_bit { expand_6bit(r) } else { r },
                if is_six_bit { expand_6bit(g) } else { g },
                if is_six_bit { expand_6bit(b) } else { b },
            ));
            index += 1;
        }
    }
    let colors: Vec<PaletteColor> = entries.into_iter().flatten().collect();
    if colors.is_empty() {
        return Err(FormatError::InvalidData(
            "该 Aseprite 调色盘没有有效颜色。".into(),
        ));
    }
    Ok(colors)
}

#[inline]
fn expand_6bit(value: u8) -> u8 {
    (((value & 0x3F) as u32 * 255) / 63).min(255) as u8
}

fn encode_aseprite_palette(colors: &[PaletteColor]) -> Vec<u8> {
    let palette_size = colors.len();
    let canvas_width = palette_size.clamp(1, 0xFFFF) as u16;
    let entry_count = palette_size as u32;
    let chunk_data_size = 4 + 4 + 4 + 8 + entry_count * 6;
    let chunk_size = chunk_data_size + 6;
    let frame_bytes = 16 + chunk_size;
    let total_file_size = 128 + frame_bytes;

    let mut out = Vec::with_capacity(total_file_size as usize);

    // 128-byte Aseprite header
    let mut header = [0u8; 128];
    header[0..4].copy_from_slice(&total_file_size.to_le_bytes());
    header[4..6].copy_from_slice(&0xA5E0u16.to_le_bytes()); // magic
    header[6..8].copy_from_slice(&1u16.to_le_bytes()); // frame count
    header[8..10].copy_from_slice(&canvas_width.to_le_bytes());
    header[10..12].copy_from_slice(&1u16.to_le_bytes()); // height
    header[12..14].copy_from_slice(&32u16.to_le_bytes()); // color depth RGBA
    header[14..18].copy_from_slice(&1u32.to_le_bytes()); // flags
    header[18..20].copy_from_slice(&1u16.to_le_bytes()); // speed
    header[32..34].copy_from_slice(&(palette_size.min(0xFFFF) as u16).to_le_bytes());
    header[34] = 1; // pixel width
    header[35] = 1; // pixel height
    header[40..42].copy_from_slice(&canvas_width.to_le_bytes());
    header[42..44].copy_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&header);

    // 16-byte frame header
    out.extend_from_slice(&frame_bytes.to_le_bytes());
    out.extend_from_slice(&0xF1FAu16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // old chunk count
    out.extend_from_slice(&0u16.to_le_bytes()); // duration
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u32.to_le_bytes()); // new chunk count

    // 6-byte chunk header (0x2019 palette chunk)
    out.extend_from_slice(&chunk_size.to_le_bytes());
    out.extend_from_slice(&0x2019u16.to_le_bytes());

    // 20-byte palette chunk fixed header
    out.extend_from_slice(&entry_count.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // first color index
    out.extend_from_slice(&entry_count.saturating_sub(1).to_le_bytes()); // last color index
    out.extend_from_slice(&[0u8; 8]); // reserved

    for c in colors {
        out.extend_from_slice(&0u16.to_le_bytes()); // flags (no name)
        out.push(c.r);
        out.push(c.g);
        out.push(c.b);
        out.push(c.a);
    }

    out
}

// ---------------------------------------------------------------------------
// JSON (.json)
// ---------------------------------------------------------------------------

fn parse_json_palette(data: &[u8], file_name: Option<&str>) -> Result<PaletteData> {
    let text = String::from_utf8_lossy(data);
    let root: Value = serde_json::from_str(&text)
        .map_err(|_| FormatError::InvalidData("JSON 文件格式无效。".into()))?;
    let obj = root
        .as_object()
        .ok_or_else(|| FormatError::InvalidData("JSON 调色盘根节点必须是对象。".into()))?;
    let raw_colors = obj
        .get("colors")
        .and_then(Value::as_array)
        .ok_or_else(|| FormatError::InvalidData("JSON 调色盘缺少 colors 数组。".into()))?;

    let mut colors = Vec::new();
    for raw in raw_colors {
        if let Some(c) = parse_json_color(raw) {
            colors.push(c);
        }
    }
    if colors.is_empty() {
        return Err(FormatError::InvalidData("JSON 调色盘没有有效颜色。".into()));
    }

    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| file_name.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("JSON 调色盘")
        .to_string();

    Ok(PaletteData { name, colors })
}

fn encode_json_palette(palette_name: &str, colors: &[PaletteColor]) -> Result<Vec<u8>> {
    let name = if palette_name.trim().is_empty() {
        "调色盘"
    } else {
        palette_name.trim()
    };
    let hex_list: Vec<String> = colors.iter().map(|c| c.to_hex()).collect();
    let payload = serde_json::json!({
        "name": name,
        "colors": hex_list,
    });
    let text = serde_json::to_string_pretty(&payload)?;
    Ok(text.into_bytes())
}

fn parse_json_color(raw: &Value) -> Option<PaletteColor> {
    match raw {
        Value::String(s) => parse_hex_color(s),
        Value::Object(map) => {
            if let Some(hex) = map
                .get("hex")
                .or_else(|| map.get("color"))
                .or_else(|| map.get("value"))
                .and_then(Value::as_str)
            {
                return parse_hex_color(hex);
            }
            let r = parse_channel(map.get("r").or_else(|| map.get("red"))?, false)?;
            let g = parse_channel(map.get("g").or_else(|| map.get("green"))?, false)?;
            let b = parse_channel(map.get("b").or_else(|| map.get("blue"))?, false)?;
            let a = map
                .get("a")
                .or_else(|| map.get("alpha"))
                .and_then(|v| parse_channel(v, true))
                .unwrap_or(0xFF);
            Some(PaletteColor::from_rgba(r, g, b, a))
        }
        Value::Array(arr) => {
            if arr.len() < 3 {
                return None;
            }
            let r = parse_channel(&arr[0], false)?;
            let g = parse_channel(&arr[1], false)?;
            let b = parse_channel(&arr[2], false)?;
            let a = if arr.len() >= 4 {
                parse_channel(&arr[3], true)?
            } else {
                0xFF
            };
            Some(PaletteColor::from_rgba(r, g, b, a))
        }
        _ => None,
    }
}

fn parse_channel(raw: &Value, is_alpha: bool) -> Option<u8> {
    match raw {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if is_alpha && (0..=1).contains(&i) {
                    // 注意：Dart 中 int 0/1 不乘 255，仅 double 0.0..1.0 乘 255
                    return Some(i.clamp(0, 255) as u8);
                }
                return Some(i.clamp(0, 255) as u8);
            }
            let f = n.as_f64()?;
            if !f.is_finite() {
                return None;
            }
            let scaled = if is_alpha && (0.0..=1.0).contains(&f) {
                f * 255.0
            } else {
                f
            };
            Some(scaled.round().clamp(0.0, 255.0) as u8)
        }
        Value::String(s) => {
            let f: f64 = s.trim().parse().ok()?;
            if !f.is_finite() {
                return None;
            }
            let scaled = if is_alpha && (0.0..=1.0).contains(&f) {
                f * 255.0
            } else {
                f
            };
            Some(scaled.round().clamp(0.0, 255.0) as u8)
        }
        _ => None,
    }
}

fn parse_hex_color(raw: &str) -> Option<PaletteColor> {
    let mut normalized = raw.trim();
    if normalized.is_empty() {
        return None;
    }
    if let Some(rest) = normalized.strip_prefix('#') {
        normalized = rest;
    } else if let Some(rest) = normalized
        .strip_prefix("0x")
        .or_else(|| normalized.strip_prefix("0X"))
    {
        normalized = rest;
    }
    let expanded = match normalized.len() {
        3 => {
            let chars: Vec<char> = normalized.chars().collect();
            format!(
                "FF{}{}{}{}{}{}",
                chars[0], chars[0], chars[1], chars[1], chars[2], chars[2]
            )
        }
        6 => format!("FF{normalized}"),
        8 => normalized.to_string(),
        _ => return None,
    };
    let argb = u32::from_str_radix(&expanded, 16).ok()?;
    Some(PaletteColor::from_argb32(argb))
}

// ---------------------------------------------------------------------------
// 智能提色与主色渐变调色盘（对照 painting_board_palette.dart）
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ExtractBucket {
    weight: u64,
    r: u64,
    g: u64,
    b: u64,
}

/// 从画布 RGBA8888 像素智能提取 2–32 色主调色盘（5-bit 分桶 + 最远点采样 + 辨识度排序）。
pub fn extract_palette_from_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    desired_count: usize,
) -> Vec<PaletteColor> {
    if width == 0 || height == 0 || rgba.len() < (width as usize) * (height as usize) * 4 {
        return Vec::new();
    }

    let total_pixels = (width as usize) * (height as usize);
    let sample_target = total_pixels.min(60_000);
    let step = (total_pixels / sample_target).max(1);

    let mut buckets: HashMap<u32, ExtractBucket> = HashMap::new();
    let mut i = 0usize;
    while i < total_pixels {
        let index = i * 4;
        let r = rgba[index] as u64;
        let g = rgba[index + 1] as u64;
        let b = rgba[index + 2] as u64;
        let a = rgba[index + 3] as u64;
        i += step;
        if a < 12 {
            continue;
        }
        let key = (((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3)) as u32;
        let bucket = buckets.entry(key).or_default();
        bucket.weight += a;
        bucket.r += r * a;
        bucket.g += g * a;
        bucket.b += b * a;
    }

    let mut sorted: Vec<(u32, ExtractBucket)> = buckets.into_iter().collect();
    sorted.sort_by(|a, b| b.1.weight.cmp(&a.1.weight).then_with(|| a.0.cmp(&b.0)));

    let mut candidates: Vec<PaletteColor> = Vec::new();
    for (_, bucket) in sorted {
        if bucket.weight == 0 {
            continue;
        }
        let r = (bucket.r / bucket.weight).min(255) as u8;
        let g = (bucket.g / bucket.weight).min(255) as u8;
        let b = (bucket.b / bucket.weight).min(255) as u8;
        let color = PaletteColor::from_rgb(r, g, b);
        let is_dup = candidates
            .iter()
            .any(|&existing| color_distance(existing, color) < PALETTE_DUPLICATE_EPSILON);
        if !is_dup {
            candidates.push(color);
        }
    }

    if candidates.is_empty() {
        return Vec::new();
    }

    let clamped_desired = desired_count.clamp(MIN_PALETTE_COLOR_COUNT, MAX_PALETTE_COLOR_COUNT);
    let target_count = clamped_desired.min(candidates.len()).max(1);

    // 最远点采样（Farthest-point sampling）
    let mut selected = vec![candidates[0]];
    let mut used = HashSet::new();
    used.insert(0usize);

    while selected.len() < target_count {
        let mut best_distance = -1.0f64;
        let mut best_index: Option<usize> = None;
        for (idx, &candidate) in candidates.iter().enumerate() {
            if used.contains(&idx) {
                continue;
            }
            let min_dist = selected
                .iter()
                .map(|&s| color_distance(candidate, s))
                .fold(f64::INFINITY, f64::min);
            if min_dist > best_distance {
                best_distance = min_dist;
                best_index = Some(idx);
            }
        }
        let Some(idx) = best_index else {
            break;
        };
        if best_distance < PALETTE_MIN_COLOR_DISTANCE {
            break;
        }
        used.insert(idx);
        selected.push(candidates[idx]);
    }

    // 按与其余已选色最小距离降序排列
    let mut scored: Vec<(PaletteColor, f64)> = selected
        .iter()
        .enumerate()
        .map(|(i, &color)| {
            let min_dist = selected
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, &other)| color_distance(color, other))
                .fold(f64::INFINITY, f64::min);
            let score = if min_dist.is_infinite() {
                f64::MAX
            } else {
                min_dist
            };
            (color, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.into_iter().map(|(c, _)| c).collect()
}

/// 从主色生成渐变/邻近色调色盘（暗部、亮部、中性灰、饱和度偏移、色相偏移，与 Dart `_buildPrimaryColorGradientPalette` 1:1 一致）。
pub fn build_gradient_palette_from_primary(primary: PaletteColor) -> Vec<PaletteColor> {
    let base_color = primary.with_alpha(0xFF);
    let (base_h, base_s, base_v) = rgb_to_hsv(base_color);
    let mut unique = HashSet::new();
    let mut collected = Vec::new();

    let mut add_color = |color: PaletteColor| {
        let sanitized = color.with_alpha(0xFF);
        if unique.insert(sanitized.to_argb32()) {
            collected.push(sanitized);
        }
    };

    add_color(base_color);

    let black = PaletteColor::from_rgb(0, 0, 0);
    for stop in [0.2, 0.4, 0.6] {
        add_color(lerp_color(base_color, black, stop));
    }

    let white = PaletteColor::from_rgb(255, 255, 255);
    for stop in [0.18, 0.35, 0.5] {
        add_color(lerp_color(base_color, white, stop));
    }

    let neutral = PaletteColor::from_rgb(0x7F, 0x7F, 0x7F);
    for stop in [0.25, 0.5, 0.75] {
        add_color(lerp_color(base_color, neutral, stop));
    }

    for delta in [-0.4, -0.25, -0.1, 0.15, 0.3] {
        let s = (base_s + delta).clamp(0.0, 1.0);
        add_color(hsv_to_rgb(base_h, s, base_v));
    }

    for offset in [-24.0, -12.0, 12.0, 24.0] {
        let mut h = base_h + offset;
        while h < 0.0 {
            h += 360.0;
        }
        while h >= 360.0 {
            h -= 360.0;
        }
        add_color(hsv_to_rgb(h, base_s, base_v));
    }

    collected.truncate(MAX_PALETTE_COLOR_COUNT);
    collected
}

fn color_distance(a: PaletteColor, b: PaletteColor) -> f64 {
    let dr = (a.r as f64 - b.r as f64) / 255.0;
    let dg = (a.g as f64 - b.g as f64) / 255.0;
    let db = (a.b as f64 - b.b as f64) / 255.0;
    (dr * dr + dg * dg + db * db).sqrt()
}

fn lerp_color(a: PaletteColor, b: PaletteColor, t: f64) -> PaletteColor {
    let t = t.clamp(0.0, 1.0);
    let lerp = |ca: u8, cb: u8| -> u8 {
        (ca as f64 + (cb as f64 - ca as f64) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    PaletteColor::from_rgba(
        lerp(a.r, b.r),
        lerp(a.g, b.g),
        lerp(a.b, b.b),
        lerp(a.a, b.a),
    )
}

fn rgb_to_hsv(c: PaletteColor) -> (f64, f64, f64) {
    let r = c.r as f64 / 255.0;
    let g = c.g as f64 / 255.0;
    let b = c.b as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max == 0.0 { 0.0 } else { delta / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> PaletteColor {
    let c = v * s;
    let h_prime = ((h % 360.0) + 360.0) % 360.0 / 60.0;
    let x = c * (1.0 - ((h_prime % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if h_prime < 1.0 {
        (c, x, 0.0)
    } else if h_prime < 2.0 {
        (x, c, 0.0)
    } else if h_prime < 3.0 {
        (0.0, c, x)
    } else if h_prime < 4.0 {
        (0.0, x, c)
    } else if h_prime < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = v - c;
    PaletteColor::from_rgb(
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

struct PaletteLeReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> PaletteLeReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn seek(&mut self, pos: usize) {
        self.offset = pos.min(self.bytes.len());
    }

    fn skip(&mut self, len: usize) {
        self.seek(self.offset.saturating_add(len));
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| FormatError::InvalidData("调色盘读取偏移溢出".into()))?;
        if end > self.bytes.len() {
            return Err(FormatError::InvalidData("调色盘文件数据不完整".into()));
        }
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_string(&mut self) -> Result<String> {
        let len = self.read_u16()? as usize;
        if len == 0 {
            return Ok(String::new());
        }
        let b = self.read_bytes(len)?;
        Ok(String::from_utf8_lossy(b).into_owned())
    }
}
