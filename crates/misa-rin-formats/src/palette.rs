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
        ((self.a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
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

/// 一个色块的用途、所属配色和明暗层次。空字段表示未指定。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteGrouping {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// 常用值为 light、midtone、shadow，其他值按原文保留。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tone: String,
}

impl PaletteGrouping {
    pub fn is_empty(&self) -> bool {
        self.category.is_empty() && self.group.is_empty() && self.tone.is_empty()
    }
}

/// 调色盘导入结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteData {
    pub name: String,
    pub colors: Vec<PaletteColor>,
    #[serde(default)]
    pub color_names: Vec<String>,
    /// 全部未分组时为空，否则与 colors 按索引一一对应。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groupings: Vec<PaletteGrouping>,
}

impl PaletteData {
    /// 返回 `(argb32, name)` 列表，名称缺失时回退为空字符串。
    pub fn entries(&self) -> Vec<(u32, String)> {
        self.colors
            .iter()
            .enumerate()
            .map(|(idx, c)| {
                let name = self
                    .color_names
                    .get(idx)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                (c.to_argb32(), name)
            })
            .collect()
    }
}

/// 支持的调色盘导出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaletteFormat {
    Gimp,
    Aseprite,
    Json,
}

impl PaletteFormat {
    /// 返回该格式默认扩展名（不含 `.`）。
    pub const fn default_extension(self) -> &'static str {
        match self {
            PaletteFormat::Gimp => "gpl",
            PaletteFormat::Aseprite => "ase",
            PaletteFormat::Json => "json",
        }
    }
}

/// 支持的调色盘扩展名列表。
pub const SUPPORTED_PALETTE_EXTENSIONS: &[&str] = &["gpl", "ase", "aseprite", "json"];

/// 持久化调色盘库版本号。
pub const PALETTE_LIBRARY_VERSION: u32 = 3;

/// 持久化调色盘单色块。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredPaletteSwatch {
    pub argb: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tone: String,
}

impl StoredPaletteSwatch {
    pub fn from_argb(argb: u32, name: impl Into<String>) -> Self {
        Self {
            argb,
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn from_rgb(r: u8, g: u8, b: u8, name: impl Into<String>) -> Self {
        Self::from_argb(PaletteColor::from_rgb(r, g, b).to_argb32(), name)
    }
}

/// 持久化调色盘卡片。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredPaletteCard {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_id: Option<String>,
    pub swatches: Vec<StoredPaletteSwatch>,
    #[serde(default)]
    pub pos_x: f64,
    #[serde(default)]
    pub pos_y: f64,
}

/// 持久化调色盘库（保存全部内置/自定义调色盘及当前激活项）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaletteLibrary {
    #[serde(default = "default_palette_library_version")]
    pub version: u32,
    #[serde(default)]
    pub active_palette_id: String,
    #[serde(default)]
    pub cards: Vec<StoredPaletteCard>,
}

const fn default_palette_library_version() -> u32 {
    PALETTE_LIBRARY_VERSION
}

/// 赛璐璐色线红绿蓝三色内置色板。
pub fn builtin_cel_rgb_card() -> StoredPaletteCard {
    StoredPaletteCard {
        id: "builtin_cel_rgb".to_string(),
        name: "赛璐璐色线".to_string(),
        is_builtin: true,
        pack_id: None,
        swatches: vec![
            StoredPaletteSwatch::from_rgb(0xFF, 0x00, 0x00, "红线"),
            StoredPaletteSwatch::from_rgb(0x00, 0xFF, 0x00, "绿线"),
            StoredPaletteSwatch::from_rgb(0x00, 0x00, 0xFF, "蓝线"),
        ],
        pos_x: 16.0,
        pos_y: 64.0,
    }
}

/// 生成 4 套精炼内置色板：`基础常用色` (16 色)、`人物肤色` (12 色)、`赛璐璐色线` (RGB 3 色)、`灰度阶` (10 色)。
pub fn default_builtin_palette_library() -> PaletteLibrary {
    let cel_rgb = builtin_cel_rgb_card();

    let basic = StoredPaletteCard {
        id: "builtin_basic".to_string(),
        name: "基础常用色".to_string(),
        is_builtin: true,
        pack_id: None,
        swatches: vec![
            StoredPaletteSwatch::from_rgb(0x14, 0x14, 0x16, "墨黑"),
            StoredPaletteSwatch::from_rgb(0x4A, 0x4A, 0x52, "炭灰"),
            StoredPaletteSwatch::from_rgb(0xA6, 0xA8, 0xB0, "银灰"),
            StoredPaletteSwatch::from_rgb(0xFA, 0xFA, 0xFC, "纸白"),
            StoredPaletteSwatch::from_rgb(0xE6, 0x39, 0x46, "朱红"),
            StoredPaletteSwatch::from_rgb(0xF4, 0x7A, 0x38, "橘橙"),
            StoredPaletteSwatch::from_rgb(0xF6, 0xC9, 0x45, "明黄"),
            StoredPaletteSwatch::from_rgb(0xA7, 0xD1, 0x49, "嫩绿"),
            StoredPaletteSwatch::from_rgb(0x3E, 0xA8, 0x6B, "翠绿"),
            StoredPaletteSwatch::from_rgb(0x2D, 0xA8, 0xA8, "青碧"),
            StoredPaletteSwatch::from_rgb(0x4E, 0xA8, 0xDE, "天蓝"),
            StoredPaletteSwatch::from_rgb(0x3B, 0x6F, 0xD4, "钴蓝"),
            StoredPaletteSwatch::from_rgb(0x6B, 0x5B, 0xD6, "靛紫"),
            StoredPaletteSwatch::from_rgb(0xB4, 0x5B, 0xC8, "紫罗兰"),
            StoredPaletteSwatch::from_rgb(0xE8, 0x5D, 0x8F, "玫粉"),
            StoredPaletteSwatch::from_rgb(0x8C, 0x58, 0x3A, "暖棕"),
        ],
        pos_x: 32.0,
        pos_y: 80.0,
    };

    let skin = StoredPaletteCard {
        id: "builtin_skin".to_string(),
        name: "人物肤色".to_string(),
        is_builtin: true,
        pack_id: None,
        swatches: vec![
            StoredPaletteSwatch::from_rgb(0xFF, 0xF3, 0xEA, "瓷白高光"),
            StoredPaletteSwatch::from_rgb(0xFD, 0xE6, 0xD6, "浅象牙"),
            StoredPaletteSwatch::from_rgb(0xF8, 0xD5, 0xBE, "暖白肤"),
            StoredPaletteSwatch::from_rgb(0xF2, 0xC2, 0xA6, "自然肤"),
            StoredPaletteSwatch::from_rgb(0xF5, 0xB8, 0xB0, "腮红粉"),
            StoredPaletteSwatch::from_rgb(0xE4, 0xA7, 0x8E, "暖影一"),
            StoredPaletteSwatch::from_rgb(0xD3, 0x8F, 0x7A, "暖影二"),
            StoredPaletteSwatch::from_rgb(0xC2, 0x7A, 0x72, "玫瑰影"),
            StoredPaletteSwatch::from_rgb(0xD9, 0xA5, 0x7F, "小麦肤"),
            StoredPaletteSwatch::from_rgb(0xB8, 0x7F, 0x5C, "健康棕"),
            StoredPaletteSwatch::from_rgb(0x8E, 0x5A, 0x42, "深肤影"),
            StoredPaletteSwatch::from_rgb(0x61, 0x3B, 0x2E, "深褐暗部"),
        ],
        pos_x: 56.0,
        pos_y: 104.0,
    };

    let grayscale = StoredPaletteCard {
        id: "builtin_grayscale".to_string(),
        name: "灰度阶".to_string(),
        is_builtin: true,
        pack_id: None,
        swatches: vec![
            StoredPaletteSwatch::from_rgb(0x00, 0x00, 0x00, "0%"),
            StoredPaletteSwatch::from_rgb(0x1C, 0x1C, 0x1C, "11%"),
            StoredPaletteSwatch::from_rgb(0x39, 0x39, 0x39, "22%"),
            StoredPaletteSwatch::from_rgb(0x55, 0x55, 0x55, "33%"),
            StoredPaletteSwatch::from_rgb(0x71, 0x71, 0x71, "44%"),
            StoredPaletteSwatch::from_rgb(0x8E, 0x8E, 0x8E, "56%"),
            StoredPaletteSwatch::from_rgb(0xAA, 0xAA, 0xAA, "67%"),
            StoredPaletteSwatch::from_rgb(0xC6, 0xC6, 0xC6, "78%"),
            StoredPaletteSwatch::from_rgb(0xE3, 0xE3, 0xE3, "89%"),
            StoredPaletteSwatch::from_rgb(0xFF, 0xFF, 0xFF, "100%"),
        ],
        pos_x: 80.0,
        pos_y: 128.0,
    };

    PaletteLibrary {
        version: PALETTE_LIBRARY_VERSION,
        active_palette_id: basic.id.clone(),
        cards: vec![basic, skin, cel_rgb, grayscale],
    }
}

/// 返回旧版本调色盘迁移时“赛璐璐色线”应插入的位置（`builtin_skin` 之后，否则 `builtin_basic` 之后或末尾）。
fn cel_rgb_insert_index(cards: &[StoredPaletteCard]) -> usize {
    if let Some(skin_idx) = cards.iter().position(|c| c.id == "builtin_skin") {
        skin_idx + 1
    } else if let Some(basic_idx) = cards.iter().position(|c| c.id == "builtin_basic") {
        basic_idx + 1
    } else {
        cards.len()
    }
}

/// 返回给定调色盘 ID 是否为软件内置默认色板。
pub fn is_builtin_palette_id(id: &str) -> bool {
    matches!(
        id,
        "builtin_basic" | "builtin_skin" | "builtin_cel_rgb" | "builtin_grayscale"
    )
}

/// 从 JSON 字节流反序列化调色盘库（旧版自动补入并将赛璐璐红绿蓝三色调色板置于人物肤色之后）。
pub fn parse_palette_library_json(data: &[u8]) -> Result<PaletteLibrary> {
    let mut lib: PaletteLibrary = serde_json::from_slice(data)
        .map_err(|e| FormatError::InvalidData(format!("调色盘库 JSON 无效: {e}")))?;
    if lib.version < PALETTE_LIBRARY_VERSION {
        if let Some(pos) = lib.cards.iter().position(|c| c.id == "builtin_cel_rgb") {
            if lib.version == 2 && pos == 0 {
                let card = lib.cards.remove(pos);
                let idx = cel_rgb_insert_index(&lib.cards);
                lib.cards.insert(idx, card);
            }
        } else {
            let idx = cel_rgb_insert_index(&lib.cards);
            lib.cards.insert(idx, builtin_cel_rgb_card());
        }
        lib.version = PALETTE_LIBRARY_VERSION;
    }
    for card in &mut lib.cards {
        if is_builtin_palette_id(&card.id) {
            card.is_builtin = true;
        }
    }
    Ok(lib)
}

/// 将调色盘库序列化为格式化 JSON 字节流。
pub fn serialize_palette_library_json(library: &PaletteLibrary) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(library).map_err(FormatError::from)
}

/// 按扩展名（`.gpl` / `.ase` / `.aseprite` / `.json`）导出调色盘字节流。
pub fn export_palette_by_extension(
    extension: &str,
    palette_name: &str,
    colors: &[PaletteColor],
) -> Result<(Vec<u8>, &'static str)> {
    let ext = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let (format, canonical_ext) = match ext.as_str() {
        "gpl" => (PaletteFormat::Gimp, "gpl"),
        "ase" => (PaletteFormat::Aseprite, "ase"),
        "aseprite" => (PaletteFormat::Aseprite, "aseprite"),
        "json" => (PaletteFormat::Json, "json"),
        _ => {
            return Err(FormatError::Unsupported(format!(
                "暂不支持该调色盘导出格式 ({extension})。"
            )));
        }
    };
    let bytes = export_palette(format, palette_name, colors)?;
    Ok((bytes, canonical_ext))
}

/// 根据扩展名导入调色盘（`.gpl` / `.ase` / `.aseprite` / `.json`）。
pub fn import_palette(
    data: &[u8],
    extension: &str,
    file_name: Option<&str>,
) -> Result<PaletteData> {
    let ext = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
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
    if !first
        .trim()
        .to_ascii_lowercase()
        .starts_with("gimp palette")
    {
        return Err(FormatError::InvalidData(
            "不是有效的 GIMP Palette 文件。".into(),
        ));
    }

    let mut name = file_name.unwrap_or("GIMP 调色盘").to_string();
    let mut colors = Vec::new();
    let mut color_names = Vec::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.len() >= 5 && line[..5].eq_ignore_ascii_case("name:") {
            name = line[5..].trim().to_string();
            continue;
        }
        if line.len() >= 8 && line[..8].eq_ignore_ascii_case("columns:") {
            continue;
        }
        let mut iter = line.split_whitespace();
        let (Some(s_r), Some(s_g), Some(s_b)) = (iter.next(), iter.next(), iter.next()) else {
            continue;
        };
        let (Ok(r), Ok(g), Ok(b)) = (s_r.parse::<i32>(), s_g.parse::<i32>(), s_b.parse::<i32>())
        else {
            continue;
        };
        let rest: Vec<&str> = iter.collect();
        let swatch_name = rest.join(" ");
        colors.push(PaletteColor::from_rgb(
            r.clamp(0, 255) as u8,
            g.clamp(0, 255) as u8,
            b.clamp(0, 255) as u8,
        ));
        color_names.push(swatch_name);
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
        color_names,
        groupings: Vec::new(),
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
                let (colors, color_names) = read_aseprite_palette_chunk(&mut reader)?;
                return Ok(PaletteData {
                    name: default_name,
                    colors,
                    color_names,
                    groupings: Vec::new(),
                });
            } else if chunk_type == 0x0004 || chunk_type == 0x0011 {
                let colors = read_aseprite_old_palette_chunk(&mut reader, chunk_type == 0x0011)?;
                let color_names = vec![String::new(); colors.len()];
                return Ok(PaletteData {
                    name: default_name,
                    colors,
                    color_names,
                    groupings: Vec::new(),
                });
            }
            reader.seek(chunk_data_end);
        }
    }

    Err(FormatError::InvalidData(
        "文件中不包含可用的调色盘。".into(),
    ))
}

fn read_aseprite_palette_chunk(
    reader: &mut PaletteLeReader<'_>,
) -> Result<(Vec<PaletteColor>, Vec<String>)> {
    let palette_size = reader.read_u32()? as usize;
    let _first_index = reader.read_u32()?;
    let _last_index = reader.read_u32()?;
    reader.skip(8);
    let cap = palette_size.min(4096);
    let mut colors = Vec::with_capacity(cap);
    let mut names = Vec::with_capacity(cap);
    for _ in 0..palette_size {
        let flags = reader.read_u16()?;
        let r = reader.read_u8()?;
        let g = reader.read_u8()?;
        let b = reader.read_u8()?;
        let a = reader.read_u8()?;
        let name = if (flags & 0x0001) != 0 {
            reader.read_string()?.trim().to_string()
        } else {
            String::new()
        };
        colors.push(PaletteColor::from_rgba(r, g, b, a));
        names.push(name);
    }
    if colors.is_empty() {
        return Err(FormatError::InvalidData("Aseprite 调色盘为空。".into()));
    }
    Ok((colors, names))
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
        .or_else(|| obj.get("swatches"))
        .and_then(Value::as_array)
        .ok_or_else(|| FormatError::InvalidData("JSON 调色盘缺少 colors 数组。".into()))?;

    let mut colors = Vec::new();
    let mut color_names = Vec::new();
    let mut groupings = Vec::new();
    for raw in raw_colors {
        if let Some(c) = parse_json_color(raw) {
            let (name, grouping) = parse_json_swatch_labels(raw);
            if !grouping.is_empty() || !groupings.is_empty() {
                // 第一项分组可能出现在一串普通色块之后。无效颜色不占用索引。
                groupings.resize_with(colors.len(), PaletteGrouping::default);
                groupings.push(grouping);
            }
            colors.push(c);
            color_names.push(name);
        }
    }
    if colors.is_empty() {
        return Err(FormatError::InvalidData("JSON 调色盘没有有效颜色。".into()));
    }

    let name = obj
        .get("name")
        .or_else(|| obj.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| file_name.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("JSON 调色盘")
        .to_string();

    Ok(PaletteData {
        name,
        colors,
        color_names,
        groupings,
    })
}

fn parse_json_swatch_labels(raw: &Value) -> (String, PaletteGrouping) {
    let Some(map) = raw.as_object() else {
        return Default::default();
    };
    let field = |key: &str| {
        map.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string()
    };
    let grouping = PaletteGrouping {
        category: field("category"),
        group: field("group"),
        tone: field("tone"),
    };
    let name = map
        .get("name")
        .or_else(|| map.get("label"))
        .or_else(|| map.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    // 旧色板的单层组名也只在显示时组合，避免改组后色名仍带有原分组。
    (name.to_owned(), grouping)
}

/// 将带可选名称的调色盘色块编码为格式化 JSON（所有色块名均为空时退化为紧凑 Hex 字符串数组）。
pub fn encode_json_palette_with_names(
    palette_name: &str,
    entries: &[(PaletteColor, &str)],
) -> Result<Vec<u8>> {
    let ungrouped = PaletteGrouping::default();
    encode_json_entries(
        palette_name,
        entries.iter().map(|&(c, n)| (c, n, &ungrouped)),
    )
}

/// 导出带用途、配色和明暗层次的色块，保留原始顺序及重复色值。
pub fn encode_json_palette_with_groups(
    palette_name: &str,
    entries: &[(PaletteColor, &str, PaletteGrouping)],
) -> Result<Vec<u8>> {
    encode_json_entries(palette_name, entries.iter().map(|(c, n, g)| (*c, *n, g)))
}

fn encode_json_entries<'a>(
    palette_name: &str,
    entries: impl Iterator<Item = (PaletteColor, &'a str, &'a PaletteGrouping)> + Clone,
) -> Result<Vec<u8>> {
    let name = if palette_name.trim().is_empty() {
        "调色盘"
    } else {
        palette_name.trim()
    };
    let compact = entries
        .clone()
        .all(|(_, n, g)| n.trim().is_empty() && g.is_empty());
    let mut colors = Vec::new();
    for (color, label, grouping) in entries {
        let hex = Value::String(color.to_hex());
        if compact {
            colors.push(hex);
        } else {
            let mut item = serde_json::to_value(grouping)?;
            item["hex"] = hex;
            if !label.trim().is_empty() {
                item["name"] = Value::String(label.trim().to_string());
            }
            colors.push(item);
        }
    }
    Ok(serde_json::to_vec_pretty(
        &serde_json::json!({ "name": name, "colors": colors }),
    )?)
}

/// 商店调色板包多语言本地化表（`palette_lang.json`）。
///
/// JSON 结构示例：
/// ```json
/// {
///   "palettes": {
///     "default": {
///       "title": { "zh-Hans": "...", "en": "..." },
///       "categories": { "头发": { "zh-Hans": "头发", "en": "Hair" } },
///       "groups": { "冰蓝": { "zh-Hans": "冰蓝", "en": "Ice blue" } },
///       "swatches": {
///         "#5E5758": { "zh-Hans": "...", "en": "..." }
///       }
///     }
///   }
/// }
/// ```
#[derive(Debug, Clone, Default)]
pub struct PackPaletteLocalizationTable {
    palettes: HashMap<String, PackPaletteLocaleEntry>,
}

#[derive(Debug, Clone, Default)]
struct PackPaletteLocaleEntry {
    titles: HashMap<String, String>,
    categories: HashMap<String, HashMap<String, String>>,
    groups: HashMap<String, HashMap<String, String>>,
    swatches_by_hex: HashMap<String, HashMap<String, String>>,
    swatches_by_index: Vec<HashMap<String, String>>,
}

fn palette_translations(value: &Value) -> HashMap<String, String> {
    let mut translations = HashMap::new();
    if let Some(map) = value.as_object() {
        for (key, text) in map {
            if key != "hex"
                && let Some(text) = text.as_str().map(str::trim).filter(|v| !v.is_empty())
            {
                translations.insert(canonical_palette_locale_key(key), text.to_owned());
            }
        }
    }
    translations
}

fn palette_label_translations(value: &Value) -> HashMap<String, HashMap<String, String>> {
    let mut labels = HashMap::new();
    if let Some(map) = value.as_object() {
        for (key, value) in map {
            let translations = palette_translations(value);
            if !key.trim().is_empty() && !translations.is_empty() {
                labels.insert(key.trim().to_owned(), translations);
            }
        }
    }
    labels
}

impl PackPaletteLocalizationTable {
    pub fn from_json_bytes(data: &[u8]) -> Result<Self> {
        let root: Value = serde_json::from_slice(data)
            .map_err(|e| FormatError::InvalidData(format!("palette_lang.json 解析失败: {e}")))?;
        let obj = root
            .as_object()
            .ok_or_else(|| FormatError::InvalidData("palette_lang.json 根节点必须是对象".into()))?;
        let palettes_obj = obj
            .get("palettes")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                FormatError::InvalidData("palette_lang.json 缺少 palettes 对象".into())
            })?;

        let mut palettes = HashMap::new();
        for (pal_key, pal_val) in palettes_obj {
            let Some(pal_map) = pal_val.as_object() else {
                continue;
            };
            let mut entry = PackPaletteLocaleEntry {
                titles: palette_translations(&pal_val["title"]),
                categories: palette_label_translations(&pal_val["categories"]),
                groups: palette_label_translations(&pal_val["groups"]),
                ..Default::default()
            };
            if let Some(sw_val) = pal_map.get("swatches") {
                if let Some(sw_obj) = sw_val.as_object() {
                    for (hex_key, loc_val) in sw_obj {
                        let norm_hex = normalize_hex_lookup_key(hex_key);
                        if norm_hex.is_empty() {
                            continue;
                        }
                        let map = palette_translations(loc_val);
                        if !map.is_empty() {
                            entry.swatches_by_hex.insert(norm_hex, map);
                        }
                    }
                } else if let Some(sw_arr) = sw_val.as_array() {
                    for item in sw_arr {
                        let map = palette_translations(item);
                        if let Some(hex) = item.get("hex").and_then(Value::as_str) {
                            let norm_hex = normalize_hex_lookup_key(hex);
                            if !norm_hex.is_empty() && !map.is_empty() {
                                entry.swatches_by_hex.insert(norm_hex, map.clone());
                            }
                        }
                        entry.swatches_by_index.push(map);
                    }
                }
            }
            palettes.insert(pal_key.trim().to_string(), entry);
        }

        Ok(Self { palettes })
    }

    pub fn is_empty(&self) -> bool {
        self.palettes.is_empty()
    }

    fn resolve_entry(&self, sub_key: &str) -> Option<&PackPaletteLocaleEntry> {
        let trimmed = sub_key.trim();
        if !trimmed.is_empty() {
            if let Some(e) = self.palettes.get(trimmed) {
                return Some(e);
            }
        }
        self.palettes.get("default").or_else(|| {
            (self.palettes.len() == 1)
                .then(|| self.palettes.values().next())
                .flatten()
        })
    }

    pub fn localized_title(&self, sub_key: &str, locale_tag: &str) -> Option<&str> {
        let entry = self.resolve_entry(sub_key)?;
        lookup_palette_locale_map(&entry.titles, locale_tag)
    }

    pub fn localized_category(&self, sub_key: &str, key: &str, locale_tag: &str) -> Option<&str> {
        let entry = self.resolve_entry(sub_key)?;
        lookup_palette_locale_map(entry.categories.get(key.trim())?, locale_tag)
    }

    pub fn localized_group(&self, sub_key: &str, key: &str, locale_tag: &str) -> Option<&str> {
        let entry = self.resolve_entry(sub_key)?;
        lookup_palette_locale_map(entry.groups.get(key.trim())?, locale_tag)
    }

    pub fn localized_swatch_name(
        &self,
        sub_key: &str,
        index: usize,
        hex: &str,
        locale_tag: &str,
    ) -> Option<&str> {
        let entry = self.resolve_entry(sub_key)?;
        let norm_hex = normalize_hex_lookup_key(hex);
        if !norm_hex.is_empty() {
            if let Some(map) = entry.swatches_by_hex.get(&norm_hex) {
                if let Some(found) = lookup_palette_locale_map(map, locale_tag) {
                    return Some(found);
                }
            }
        }
        if let Some(map) = entry.swatches_by_index.get(index) {
            if let Some(found) = lookup_palette_locale_map(map, locale_tag) {
                return Some(found);
            }
        }
        None
    }
}

fn canonical_palette_locale_key(raw: &str) -> String {
    let norm = raw.replace('-', "_").trim().to_ascii_lowercase();
    if norm.starts_with("zh_hant")
        || norm.starts_with("zh_tw")
        || norm.starts_with("zh_hk")
        || norm.starts_with("zh_mo")
    {
        "zh-Hant".to_string()
    } else if norm == "zh" || norm.starts_with("zh_") {
        "zh-Hans".to_string()
    } else if norm == "ja" || norm.starts_with("ja_") {
        "ja".to_string()
    } else if norm == "ko" || norm.starts_with("ko_") {
        "ko".to_string()
    } else if norm == "en" || norm.starts_with("en_") {
        "en".to_string()
    } else {
        raw.trim().to_string()
    }
}

fn lookup_palette_locale_map<'a>(
    map: &'a HashMap<String, String>,
    locale_tag: &str,
) -> Option<&'a str> {
    if map.is_empty() {
        return None;
    }
    let chain: &[&str] = match canonical_palette_locale_key(locale_tag).as_str() {
        "zh-Hant" => &["zh-Hant", "zh-Hans", "en"],
        "zh-Hans" => &["zh-Hans", "zh-Hant", "en"],
        "ja" => &["ja", "en", "zh-Hans"],
        "ko" => &["ko", "en", "zh-Hans"],
        _ => &["en", "zh-Hans"],
    };
    for cand in chain {
        if let Some(val) = map.get(*cand) {
            let t = val.trim();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }
    None
}

fn normalize_hex_lookup_key(raw: &str) -> String {
    parse_hex_color(raw).map(|c| c.to_hex()).unwrap_or_default()
}

fn encode_json_palette(palette_name: &str, colors: &[PaletteColor]) -> Result<Vec<u8>> {
    let ungrouped = PaletteGrouping::default();
    encode_json_entries(palette_name, colors.iter().map(|&c| (c, "", &ungrouped)))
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
    if !normalized.is_ascii() {
        return None;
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
