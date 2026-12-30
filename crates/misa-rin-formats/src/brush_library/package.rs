use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use base64::Engine as _;
use serde_json::Value;

use crate::{FormatError, Result};

use super::localization::BrushLocalizationTable;
use super::preset::{BrushPreset, BrushShapeFileType};
use super::{
    BRUSH_CONFIG_FILE_NAME, DEFAULT_LOCALIZATION_FILE_NAME, LOCALIZATION_FILE_KEY, MRB_TEXT_MAGIC,
};

#[derive(Debug, Clone, PartialEq)]
pub struct BrushPackageData {
    pub preset: BrushPreset,
    pub shape_file_name: Option<String>,
    pub shape_type: Option<BrushShapeFileType>,
    pub shape_bytes: Option<Vec<u8>>,
    pub masked_shape_file_name: Option<String>,
    pub masked_shape_type: Option<BrushShapeFileType>,
    pub masked_shape_bytes: Option<Vec<u8>>,
    pub localization_file_name: Option<String>,
    pub localizations: Option<BrushLocalizationTable>,
}

/// `.mrb` 编解码器（支持 `MRB-TEXT 1` 文本格式含 CRLF 恢复，以及 ZIP 格式）。
pub struct BrushPackageCodec;

impl BrushPackageCodec {
    /// 自动识别并解码 `.mrb`（优先尝试 `MRB-TEXT 1`，含 CRLF 容错，其次回退 ZIP）。
    pub fn decode(bytes: &[u8]) -> Result<BrushPackageData> {
        if bytes.is_empty() {
            return Err(FormatError::InvalidData("MRB 笔刷包为空".into()));
        }
        if starts_with_text_magic(bytes) {
            if let Ok(pkg) = decode_text_package(bytes, false) {
                return Ok(pkg);
            }
            if let Ok(pkg) = decode_text_package(bytes, true) {
                return Ok(pkg);
            }
        }
        decode_zip_package(bytes)
    }

    /// 编码 `.mrb`（`as_text = true` 写出 `MRB-TEXT 1`，`false` 写出 ZIP）。
    pub fn encode(
        preset: &BrushPreset,
        shape_bytes: Option<&[u8]>,
        shape_file_name: Option<&str>,
        shape_type: Option<BrushShapeFileType>,
        localizations: Option<&BrushLocalizationTable>,
        localization_file_name: Option<&str>,
        as_text: bool,
    ) -> Result<Vec<u8>> {
        Self::encode_with_masked_shape(
            preset,
            shape_bytes,
            shape_file_name,
            shape_type,
            None,
            None,
            None,
            localizations,
            localization_file_name,
            as_text,
        )
    }

    /// 编码含主笔尖与可选次笔尖（Masked Brush）的 `.mrb` 笔刷包。
    #[allow(clippy::too_many_arguments)]
    pub fn encode_with_masked_shape(
        preset: &BrushPreset,
        shape_bytes: Option<&[u8]>,
        shape_file_name: Option<&str>,
        shape_type: Option<BrushShapeFileType>,
        masked_shape_bytes: Option<&[u8]>,
        masked_shape_file_name: Option<&str>,
        masked_shape_type: Option<BrushShapeFileType>,
        localizations: Option<&BrushLocalizationTable>,
        localization_file_name: Option<&str>,
        as_text: bool,
    ) -> Result<Vec<u8>> {
        if as_text {
            encode_text_package(
                preset,
                shape_bytes,
                shape_file_name,
                shape_type,
                masked_shape_bytes,
                masked_shape_file_name,
                masked_shape_type,
                localizations,
                localization_file_name,
            )
        } else {
            encode_zip_package(
                preset,
                shape_bytes,
                shape_file_name,
                shape_type,
                masked_shape_bytes,
                masked_shape_file_name,
                masked_shape_type,
                localizations,
                localization_file_name,
            )
        }
    }
}

fn skip_utf8_bom(bytes: &[u8]) -> usize {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        3
    } else {
        0
    }
}

fn starts_with_text_magic(bytes: &[u8]) -> bool {
    let offset = skip_utf8_bom(bytes);
    bytes[offset..].starts_with(MRB_TEXT_MAGIC.as_bytes())
}

fn parse_section_length(line: &str) -> Option<usize> {
    let trimmed = line.trim();
    let raw = trimmed
        .strip_prefix("length:")
        .or_else(|| trimmed.strip_prefix("length="))
        .or_else(|| trimmed.strip_prefix("len:"))?;
    raw.trim().parse::<usize>().ok()
}

pub(super) struct TextCursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> TextCursor<'a> {
    pub(super) fn new(bytes: &'a [u8], offset: usize) -> Self {
        Self { bytes, offset }
    }

    pub(super) fn is_done(&self) -> bool {
        self.offset >= self.bytes.len()
    }

    pub(super) fn read_line(&mut self) -> Option<String> {
        if self.is_done() {
            return None;
        }
        let mut end = self.offset;
        while end < self.bytes.len() && self.bytes[end] != b'\n' {
            end += 1;
        }
        let mut line_end = end;
        if line_end > self.offset && self.bytes[line_end - 1] == b'\r' {
            line_end -= 1;
        }
        let line = String::from_utf8_lossy(&self.bytes[self.offset..line_end]).into_owned();
        self.offset = if end < self.bytes.len() { end + 1 } else { end };
        Some(line)
    }

    pub(super) fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(len)?;
        let out = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(out)
    }

    pub(super) fn read_bytes_normalized(&mut self, len: usize) -> Option<Vec<u8>> {
        if len > self.bytes.len().saturating_sub(self.offset) {
            return None;
        }
        let mut out = Vec::with_capacity(len);
        while out.len() < len && self.offset < self.bytes.len() {
            let b = self.bytes[self.offset];
            self.offset += 1;
            if b == b'\r' {
                if self.offset < self.bytes.len() && self.bytes[self.offset] == b'\n' {
                    self.offset += 1;
                }
                out.push(b'\n');
            } else {
                out.push(b);
            }
        }
        if out.len() < len {
            return None;
        }
        Some(out)
    }

    pub(super) fn consume_line_break(&mut self) {
        if self.is_done() {
            return;
        }
        if self.bytes[self.offset] == b'\r' {
            self.offset += 1;
            if !self.is_done() && self.bytes[self.offset] == b'\n' {
                self.offset += 1;
            }
            return;
        }
        if self.bytes[self.offset] == b'\n' {
            self.offset += 1;
        }
    }
}

pub(super) fn decode_text_shape_section(
    file_name: &str,
    section_bytes: &[u8],
    explicit_type: Option<BrushShapeFileType>,
) -> Result<(String, BrushShapeFileType, Vec<u8>)> {
    let lower = file_name.to_ascii_lowercase();
    let (clean_name, had_b64_suffix) = if lower.ends_with(".base64") {
        (&file_name[..file_name.len() - ".base64".len()], true)
    } else {
        (file_name, false)
    };
    let shape_type = explicit_type
        .or_else(|| BrushShapeFileType::from_path(clean_name))
        .unwrap_or(BrushShapeFileType::Svg);
    let data = if had_b64_suffix || shape_type.is_binary() {
        // Packages written by the editor use a single base64 run, often
        // several MiB long. Only older, wrapped exports need normalization.
        let codec = base64::engine::general_purpose::STANDARD;
        codec
            .decode(section_bytes)
            .or_else(|error| {
                let text = String::from_utf8_lossy(section_bytes);
                if !text.contains(char::is_whitespace) {
                    return Err(error);
                }
                let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                codec.decode(cleaned)
            })
            .map_err(|e| FormatError::InvalidData(format!("笔尖 base64 解码失败: {e}")))?
    } else {
        section_bytes.to_vec()
    };
    Ok((clean_name.to_string(), shape_type, data))
}

fn find_text_section<'a>(
    sections: &'a [(String, Cow<'_, [u8]>)],
    target_name: &str,
) -> Option<(&'a str, &'a [u8])> {
    let target_b64 = format!("{target_name}.base64");
    for (name, data) in sections {
        if name == target_name
            || name.eq_ignore_ascii_case(target_name)
            || name.eq_ignore_ascii_case(&target_b64)
        {
            return Some((name.as_str(), data.as_ref()));
        }
    }
    None
}

fn decode_text_package(bytes: &[u8], normalize_crlf: bool) -> Result<BrushPackageData> {
    let mut cursor = TextCursor::new(bytes, skip_utf8_bom(bytes));
    let magic_line = cursor
        .read_line()
        .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少头部魔数".into()))?;
    if magic_line.trim() != MRB_TEXT_MAGIC {
        return Err(FormatError::InvalidData("MRB-TEXT 魔数不匹配".into()));
    }

    let mut config_bytes = None;
    let mut localization_bytes = None;
    let mut localization_file_name: Option<String> = None;
    let mut shape_sections = Vec::new();

    while !cursor.is_done() {
        let Some(header_line) = cursor.read_line() else {
            break;
        };
        let header = header_line.trim();
        if header.is_empty() {
            continue;
        }
        if !header.starts_with('[') || !header.ends_with(']') {
            return Err(FormatError::InvalidData(format!(
                "无效的 MRB-TEXT 区块头: {header}"
            )));
        }
        let file_name = header[1..header.len() - 1].trim().to_string();
        if file_name.is_empty() {
            return Err(FormatError::InvalidData("MRB-TEXT 区块文件名为空".into()));
        }
        let length_line = cursor
            .read_line()
            .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少 length 行".into()))?;
        let len = parse_section_length(&length_line)
            .ok_or_else(|| FormatError::InvalidData(format!("无效的 length 行: {length_line}")))?;
        let section_bytes = if normalize_crlf {
            cursor.read_bytes_normalized(len).map(Cow::Owned)
        } else {
            cursor.read_bytes(len).map(Cow::Borrowed)
        }
        .ok_or_else(|| FormatError::InvalidData("MRB-TEXT 区块长度超出文件末尾".into()))?;
        cursor.consume_line_break();

        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".json") {
            if config_bytes.is_none() {
                config_bytes = Some(section_bytes);
            }
        } else if lower.ends_with(".txt") {
            localization_bytes = Some(section_bytes);
            localization_file_name = Some(file_name);
        } else {
            let clean_lower = lower.strip_suffix(".base64").unwrap_or(&lower);
            if BrushShapeFileType::from_path(clean_lower).is_some() {
                shape_sections.push((file_name, section_bytes));
            }
        }
    }

    let config_raw =
        config_bytes.ok_or_else(|| FormatError::InvalidData("MRB-TEXT 缺少 brush.json".into()))?;
    let config_val: Value = serde_json::from_slice(&config_raw)?;
    let config = config_val
        .as_object()
        .ok_or_else(|| FormatError::InvalidData("brush.json 根节点必须为对象".into()))?;

    let preset = BrushPreset::from_json_value(config);
    let config_shape_file = config
        .get("shapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let config_shape_type = config
        .get("shapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose);
    let config_masked_shape_file = config
        .get("maskedShapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let config_masked_shape_type = config
        .get("maskedShapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose);

    let mut shape_bytes: Option<Vec<u8>> = None;
    let mut shape_file_name: Option<String> = None;
    let mut shape_type: Option<BrushShapeFileType> = None;

    if let Some(ref target) = config_shape_file {
        if let Some((sec_name, sec_data)) = find_text_section(&shape_sections, target) {
            let (clean, st, data) =
                decode_text_shape_section(sec_name, sec_data, config_shape_type)?;
            shape_file_name = Some(clean);
            shape_type = Some(st);
            shape_bytes = Some(data);
        }
    }
    if shape_bytes.is_none() {
        // 兼容未写 shapeFile 的旧 MRB-TEXT 包：取首个非 maskedShapeFile 的笔尖区块
        for (sec_name, sec_data) in &shape_sections {
            let is_masked = config_masked_shape_file.as_deref().is_some_and(|m| {
                sec_name.eq_ignore_ascii_case(m)
                    || sec_name.eq_ignore_ascii_case(&format!("{m}.base64"))
            });
            if is_masked {
                continue;
            }
            let (clean, st, data) =
                decode_text_shape_section(sec_name, sec_data, config_shape_type)?;
            shape_file_name = Some(clean);
            shape_type = Some(st);
            shape_bytes = Some(data);
            break;
        }
    }

    let mut masked_shape_bytes: Option<Vec<u8>> = None;
    let mut masked_shape_file_name: Option<String> = None;
    let mut masked_shape_type: Option<BrushShapeFileType> = None;
    if let Some(ref target) = config_masked_shape_file {
        if let Some((sec_name, sec_data)) = find_text_section(&shape_sections, target) {
            let (clean, st, data) =
                decode_text_shape_section(sec_name, sec_data, config_masked_shape_type)?;
            masked_shape_file_name = Some(clean);
            masked_shape_type = Some(st);
            masked_shape_bytes = Some(data);
        }
    }

    let resolved_shape_type = shape_type.or(config_shape_type).or_else(|| {
        config_shape_file
            .as_deref()
            .and_then(BrushShapeFileType::from_path)
    });
    let resolved_shape_file = shape_file_name.or(config_shape_file);
    let resolved_masked_shape_type = masked_shape_type.or(config_masked_shape_type).or_else(|| {
        config_masked_shape_file
            .as_deref()
            .and_then(BrushShapeFileType::from_path)
    });
    let resolved_masked_shape_file = masked_shape_file_name.or(config_masked_shape_file);
    let resolved_loc_file = localization_file_name.or_else(|| {
        config
            .get(LOCALIZATION_FILE_KEY)
            .and_then(Value::as_str)
            .map(ToString::to_string)
    });
    let localizations = localization_bytes
        .as_deref()
        .map(BrushLocalizationTable::parse);

    Ok(BrushPackageData {
        preset,
        shape_file_name: resolved_shape_file,
        shape_type: resolved_shape_type,
        shape_bytes,
        masked_shape_file_name: resolved_masked_shape_file,
        masked_shape_type: resolved_masked_shape_type,
        masked_shape_bytes,
        localization_file_name: resolved_loc_file,
        localizations,
    })
}

fn decode_zip_package(bytes: &[u8]) -> Result<BrushPackageData> {
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| FormatError::InvalidData(format!("无法解压 MRB ZIP 包: {e}")))?;

    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| FormatError::InvalidData(format!("读取 ZIP 条目失败: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        files.insert(entry.name().to_string(), data);
    }

    let config_raw = files
        .get(BRUSH_CONFIG_FILE_NAME)
        .or_else(|| {
            files
                .iter()
                .find(|(k, _)| k.to_ascii_lowercase().ends_with(".json"))
                .map(|(_, v)| v)
        })
        .ok_or_else(|| FormatError::InvalidData("MRB ZIP 缺少 brush.json".into()))?;

    let config_val: Value = serde_json::from_slice(config_raw)?;
    let config = config_val
        .as_object()
        .ok_or_else(|| FormatError::InvalidData("brush.json 根节点必须为对象".into()))?;

    let preset = BrushPreset::from_json_value(config);
    let shape_file_name = config
        .get("shapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let shape_type = config
        .get("shapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose)
        .or_else(|| {
            shape_file_name
                .as_deref()
                .and_then(BrushShapeFileType::from_path)
        });
    let shape_bytes = shape_file_name
        .as_deref()
        .and_then(|name| files.get(name))
        .cloned();

    let masked_shape_file_name = config
        .get("maskedShapeFile")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let masked_shape_type = config
        .get("maskedShapeType")
        .and_then(Value::as_str)
        .and_then(BrushShapeFileType::from_str_loose)
        .or_else(|| {
            masked_shape_file_name
                .as_deref()
                .and_then(BrushShapeFileType::from_path)
        });
    let masked_shape_bytes = masked_shape_file_name
        .as_deref()
        .and_then(|name| files.get(name))
        .cloned();

    let loc_file_name = config
        .get(LOCALIZATION_FILE_KEY)
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| {
            if files.contains_key(DEFAULT_LOCALIZATION_FILE_NAME) {
                Some(DEFAULT_LOCALIZATION_FILE_NAME.to_string())
            } else {
                files
                    .keys()
                    .find(|k| k.to_ascii_lowercase().ends_with(".txt"))
                    .cloned()
            }
        });
    let localizations = loc_file_name
        .as_deref()
        .and_then(|name| files.get(name))
        .map(|b| BrushLocalizationTable::parse(b));

    Ok(BrushPackageData {
        preset,
        shape_file_name,
        shape_type,
        shape_bytes,
        masked_shape_file_name,
        masked_shape_type,
        masked_shape_bytes,
        localization_file_name: loc_file_name,
        localizations,
    })
}

fn default_shape_filename(prefix: &str, shape_type: Option<BrushShapeFileType>) -> String {
    let ext = shape_type.unwrap_or(BrushShapeFileType::Svg).as_str();
    format!("{prefix}.{ext}")
}

#[allow(clippy::too_many_arguments)]
fn encode_text_package(
    preset: &BrushPreset,
    shape_bytes: Option<&[u8]>,
    shape_file_name: Option<&str>,
    shape_type: Option<BrushShapeFileType>,
    masked_shape_bytes: Option<&[u8]>,
    masked_shape_file_name: Option<&str>,
    masked_shape_type: Option<BrushShapeFileType>,
    localizations: Option<&BrushLocalizationTable>,
    localization_file_name: Option<&str>,
) -> Result<Vec<u8>> {
    let mut config = preset.to_json_map();
    config.insert("formatVersion".into(), Value::from(1));

    let resolved_shape_type =
        shape_type.or_else(|| shape_file_name.and_then(BrushShapeFileType::from_path));
    let resolved_shape_name = if shape_bytes.is_some() {
        Some(
            shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("shape", resolved_shape_type)),
        )
    } else {
        shape_file_name.map(ToString::to_string)
    };
    if let Some(ref name) = resolved_shape_name {
        config.insert("shapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_shape_type {
        config.insert("shapeType".into(), Value::String(st.as_str().to_string()));
    }

    let resolved_masked_type = masked_shape_type
        .or_else(|| masked_shape_file_name.and_then(BrushShapeFileType::from_path));
    let mut resolved_masked_name = if masked_shape_bytes.is_some() {
        Some(
            masked_shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("masked_shape", resolved_masked_type)),
        )
    } else {
        masked_shape_file_name.map(ToString::to_string)
    };
    if let (Some(main_n), Some(mask_n)) = (&resolved_shape_name, &resolved_masked_name) {
        if main_n.eq_ignore_ascii_case(mask_n) && masked_shape_bytes.is_some() {
            resolved_masked_name = Some(format!("masked_{mask_n}"));
        }
    }
    if let Some(ref name) = resolved_masked_name {
        config.insert("maskedShapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_masked_type {
        config.insert(
            "maskedShapeType".into(),
            Value::String(st.as_str().to_string()),
        );
    }

    let mut resolved_loc_file = localization_file_name.map(ToString::to_string);
    if let Some(table) = localizations {
        if !table.entries.is_empty() {
            let loc_name =
                resolved_loc_file.get_or_insert_with(|| DEFAULT_LOCALIZATION_FILE_NAME.to_string());
            config.insert(
                LOCALIZATION_FILE_KEY.into(),
                Value::String(loc_name.clone()),
            );
        }
    }

    let json_text = serde_json::to_string_pretty(&Value::Object(config))?;
    let mut sections: Vec<(String, Vec<u8>)> =
        vec![(BRUSH_CONFIG_FILE_NAME.to_string(), json_text.into_bytes())];

    if let (Some(table), Some(loc_file)) = (localizations, resolved_loc_file) {
        if !table.entries.is_empty() {
            sections.push((loc_file, table.encode().into_bytes()));
        }
    }

    if let (Some(bytes), Some(file_name)) = (shape_bytes, resolved_shape_name) {
        let st = resolved_shape_type
            .or_else(|| BrushShapeFileType::from_path(&file_name))
            .unwrap_or(BrushShapeFileType::Svg);
        let payload = if st.is_binary() {
            base64::engine::general_purpose::STANDARD
                .encode(bytes)
                .into_bytes()
        } else {
            bytes.to_vec()
        };
        sections.push((file_name, payload));
    }

    if let (Some(bytes), Some(file_name)) = (masked_shape_bytes, resolved_masked_name) {
        let st = resolved_masked_type
            .or_else(|| BrushShapeFileType::from_path(&file_name))
            .unwrap_or(BrushShapeFileType::Svg);
        let payload = if st.is_binary() {
            base64::engine::general_purpose::STANDARD
                .encode(bytes)
                .into_bytes()
        } else {
            bytes.to_vec()
        };
        sections.push((file_name, payload));
    }

    let mut out = Vec::new();
    out.extend_from_slice(MRB_TEXT_MAGIC.as_bytes());
    out.push(b'\n');
    for (name, data) in sections {
        out.extend_from_slice(format!("[{name}]\n").as_bytes());
        out.extend_from_slice(format!("length:{}\n", data.len()).as_bytes());
        out.extend_from_slice(&data);
        out.push(b'\n');
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn encode_zip_package(
    preset: &BrushPreset,
    shape_bytes: Option<&[u8]>,
    shape_file_name: Option<&str>,
    shape_type: Option<BrushShapeFileType>,
    masked_shape_bytes: Option<&[u8]>,
    masked_shape_file_name: Option<&str>,
    masked_shape_type: Option<BrushShapeFileType>,
    localizations: Option<&BrushLocalizationTable>,
    localization_file_name: Option<&str>,
) -> Result<Vec<u8>> {
    let mut config = preset.to_json_map();
    config.insert("formatVersion".into(), Value::from(1));

    let resolved_shape_type =
        shape_type.or_else(|| shape_file_name.and_then(BrushShapeFileType::from_path));
    let resolved_shape_name = if shape_bytes.is_some() {
        Some(
            shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("shape", resolved_shape_type)),
        )
    } else {
        shape_file_name.map(ToString::to_string)
    };
    if let Some(ref name) = resolved_shape_name {
        config.insert("shapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_shape_type {
        config.insert("shapeType".into(), Value::String(st.as_str().to_string()));
    }

    let resolved_masked_type = masked_shape_type
        .or_else(|| masked_shape_file_name.and_then(BrushShapeFileType::from_path));
    let mut resolved_masked_name = if masked_shape_bytes.is_some() {
        Some(
            masked_shape_file_name
                .map(ToString::to_string)
                .unwrap_or_else(|| default_shape_filename("masked_shape", resolved_masked_type)),
        )
    } else {
        masked_shape_file_name.map(ToString::to_string)
    };
    if let (Some(main_n), Some(mask_n)) = (&resolved_shape_name, &resolved_masked_name) {
        if main_n.eq_ignore_ascii_case(mask_n) && masked_shape_bytes.is_some() {
            resolved_masked_name = Some(format!("masked_{mask_n}"));
        }
    }
    if let Some(ref name) = resolved_masked_name {
        config.insert("maskedShapeFile".into(), Value::String(name.clone()));
    }
    if let Some(st) = resolved_masked_type {
        config.insert(
            "maskedShapeType".into(),
            Value::String(st.as_str().to_string()),
        );
    }

    let mut resolved_loc_file = localization_file_name.map(ToString::to_string);
    if let Some(table) = localizations {
        if !table.entries.is_empty() {
            let loc_name =
                resolved_loc_file.get_or_insert_with(|| DEFAULT_LOCALIZATION_FILE_NAME.to_string());
            config.insert(
                LOCALIZATION_FILE_KEY.into(),
                Value::String(loc_name.clone()),
            );
        }
    }

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let json_bytes = serde_json::to_vec(&Value::Object(config))?;
        zip.start_file(BRUSH_CONFIG_FILE_NAME, opts)
            .map_err(|e| FormatError::InvalidData(format!("ZIP 写入失败: {e}")))?;
        zip.write_all(&json_bytes)?;

        if let (Some(bytes), Some(name)) = (shape_bytes, &resolved_shape_name) {
            zip.start_file(name, opts)
                .map_err(|e| FormatError::InvalidData(format!("ZIP 写入笔尖失败: {e}")))?;
            zip.write_all(bytes)?;
        }

        if let (Some(bytes), Some(name)) = (masked_shape_bytes, &resolved_masked_name) {
            zip.start_file(name, opts)
                .map_err(|e| FormatError::InvalidData(format!("ZIP 写入次笔尖失败: {e}")))?;
            zip.write_all(bytes)?;
        }

        if let (Some(table), Some(loc_file)) = (localizations, resolved_loc_file) {
            if !table.entries.is_empty() {
                zip.start_file(loc_file, opts)
                    .map_err(|e| FormatError::InvalidData(format!("ZIP 写入词表失败: {e}")))?;
                zip.write_all(table.encode().as_bytes())?;
            }
        }

        zip.finish()
            .map_err(|e| FormatError::InvalidData(format!("ZIP 封包失败: {e}")))?;
    }
    Ok(cursor.into_inner())
}
