//! Photoshop `.atn`（Actions File Format v16）大端二进制解析器与 MisaRin2 语义映射器。
//!
//! 完整支持 Photoshop `.atn` 动作集头、动作元数据（快捷键、颜色标签、展开状态）、
//! 动作项（`TEXT` / `long` 事件 ID）以及嵌套 Descriptor（`Objc`/`GlbO`/`VlLs`/`doub`/`UntF`/
//! `TEXT`/`enum`/`long`/`comp`/`bool`/`type`/`GlbC`/`alis`/`tdta`/`Pth `/`obj `/`ObAr`）。
//! 无法直接映射的罕见 Photoshop 事件会自动降级保留为 [`ActionStepKind::UnsupportedImported`]，
//! 并展开原始参数键值到 `detail_lines` 与 `raw_params`，绝不静默丢弃或崩溃。

use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::actions::{
    ActionDef, ActionLabelColor, ActionSet, ActionStep, ActionStepKind, LayerTargetRef,
};
use crate::{FormatError, Result};

/// 最大 Descriptor 递归嵌套深度，防止恶意/损坏文件导致栈溢出。
const MAX_DESCRIPTOR_DEPTH: usize = 64;
/// 单次容器预分配上限，防止损坏的超大计数导致 OOM。
const MAX_PREALLOC: usize = 4096;

/// Photoshop `.atn` 大端二进制游标读取器。
struct AtnReader<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> AtnReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn position(&self) -> usize {
        self.offset
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.offset.checked_add(len).ok_or_else(|| {
            FormatError::InvalidData(format!("ATN 读取偏移溢出 (pos={}, len={len})", self.offset))
        })?;
        if end > self.data.len() {
            return Err(FormatError::InvalidData(format!(
                "ATN 数据意外结束：在偏移 {} 处需要 {} 字节，仅剩 {} 字节",
                self.offset,
                len,
                self.remaining()
            )));
        }
        let slice = &self.data[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    fn skip(&mut self, len: usize) -> Result<()> {
        let _ = self.read_bytes(len)?;
        Ok(())
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_u8()? != 0)
    }

    fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    #[allow(dead_code)]
    fn read_i16(&mut self) -> Result<i16> {
        let b = self.read_bytes(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i64(&mut self) -> Result<i64> {
        let b = self.read_bytes(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_f64(&mut self) -> Result<f64> {
        let b = self.read_bytes(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_4(&mut self) -> Result<[u8; 4]> {
        let b = self.read_bytes(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    /// 读取 Photoshop UCS-2 / UTF-16BE 字符串（`u32` 码元数 + `count * 2` 字节）。
    fn read_unicode_string(&mut self) -> Result<String> {
        let char_count = self.read_u32()? as usize;
        let byte_len = char_count.checked_mul(2).ok_or_else(|| {
            FormatError::InvalidData(format!("ATN Unicode 字符串长度溢出: {char_count}"))
        })?;
        let raw = self.read_bytes(byte_len)?;
        let mut units = Vec::with_capacity(char_count.min(MAX_PREALLOC));
        for chunk in raw.chunks_exact(2) {
            units.push(u16::from_be_bytes([chunk[0], chunk[1]]));
        }
        while units.last() == Some(&0) {
            units.pop();
        }
        Ok(String::from_utf16_lossy(&units))
    }

    /// 读取 4 字节长度前缀的 ASCII/字节字符串（Photoshop `.atn` 用于 `TEXT` 事件 ID 与显示名）。
    fn read_len_prefixed_ascii(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        let raw = self.read_bytes(len)?;
        let trimmed = strip_trailing_nul(raw);
        Ok(decode_ascii_or_utf8(trimmed))
    }

    /// 读取 Photoshop 1 字节 Pascal 字符串（用于兼容旧版头字段）。
    #[allow(dead_code)]
    fn read_pascal_string(&mut self) -> Result<String> {
        let len = self.read_u8()? as usize;
        let raw = self.read_bytes(len)?;
        Ok(decode_ascii_or_utf8(strip_trailing_nul(raw)))
    }

    /// 读取 Photoshop Descriptor ClassID / Key（4 字节长度；若为 `0` 则读取 4 字节 FourCC）。
    fn read_string_id(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        let actual_len = if len == 0 { 4 } else { len };
        let raw = self.read_bytes(actual_len)?;
        Ok(decode_ascii_or_utf8(raw))
    }

    /// 按版本读取动作集名或动作名（v16 使用 UCS-2，v12 兼容使用长度前缀 ASCII）。
    fn read_header_name(&mut self, version: u32) -> Result<String> {
        if version <= 12 {
            self.read_len_prefixed_ascii()
        } else {
            self.read_unicode_string()
        }
    }
}

fn strip_trailing_nul(mut bytes: &[u8]) -> &[u8] {
    while let Some((&0, rest)) = bytes.split_last() {
        bytes = rest;
    }
    bytes
}

fn decode_ascii_or_utf8(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn fourcc_to_string(tag: [u8; 4]) -> String {
    decode_ascii_or_utf8(&tag)
}

/// 解析后的 Photoshop Descriptor 对象。
#[derive(Debug, Clone, PartialEq)]
struct AtnDescriptor {
    name: String,
    class_id: String,
    items: Vec<(String, AtnValue)>,
}

/// 解析后的 Photoshop Reference (`obj `) 项。
#[derive(Debug, Clone, PartialEq)]
enum AtnRefItem {
    Property {
        name: String,
        class_id: String,
        key_id: String,
    },
    Class {
        name: String,
        class_id: String,
    },
    Enumerated {
        name: String,
        class_id: String,
        type_id: String,
        value: String,
    },
    Offset {
        name: String,
        class_id: String,
        offset: i32,
    },
    Identifier {
        name: String,
        class_id: String,
        id: u32,
    },
    Index {
        name: String,
        class_id: String,
        index: u32,
    },
    Name {
        name: String,
        class_id: String,
        value: String,
    },
}

/// 解析后的 Photoshop Descriptor 值节点。
#[derive(Debug, Clone, PartialEq)]
enum AtnValue {
    Descriptor(AtnDescriptor),
    List(Vec<AtnValue>),
    Double(f64),
    UnitFloat {
        unit: String,
        value: f64,
    },
    UnitFloats {
        unit: String,
        values: Vec<f64>,
    },
    Text(String),
    Enum {
        type_id: String,
        value: String,
    },
    Long(i32),
    Comp(i64),
    Bool(bool),
    Class {
        name: String,
        class_id: String,
    },
    RawBytes {
        tag: String,
        byte_len: usize,
    },
    Reference(Vec<AtnRefItem>),
    ObjectArray {
        name: String,
        class_id: String,
        count: u32,
        items: Vec<(String, AtnValue)>,
    },
}

impl AtnDescriptor {
    fn get(&self, key: &str) -> Option<&AtnValue> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn get_f64(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            AtnValue::Double(v) => Some(*v),
            AtnValue::UnitFloat { value, .. } => Some(*value),
            AtnValue::Long(v) => Some(*v as f64),
            AtnValue::Comp(v) => Some(*v as f64),
            _ => None,
        }
    }

    fn get_unit_float(&self, key: &str) -> Option<(&str, f64)> {
        match self.get(key)? {
            AtnValue::UnitFloat { unit, value } => Some((unit.as_str(), *value)),
            AtnValue::Double(v) => Some(("#Nne", *v)),
            AtnValue::Long(v) => Some(("#Nne", *v as f64)),
            AtnValue::Comp(v) => Some(("#Nne", *v as f64)),
            _ => None,
        }
    }

    fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            AtnValue::Bool(b) => Some(*b),
            AtnValue::Long(v) => Some(*v != 0),
            _ => None,
        }
    }

    fn get_text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            AtnValue::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn get_enum(&self, key: &str) -> Option<(&str, &str)> {
        match self.get(key)? {
            AtnValue::Enum { type_id, value } => Some((type_id.as_str(), value.as_str())),
            _ => None,
        }
    }

    fn get_descriptor(&self, key: &str) -> Option<&AtnDescriptor> {
        match self.get(key)? {
            AtnValue::Descriptor(d) => Some(d),
            _ => None,
        }
    }

    fn get_list(&self, key: &str) -> Option<&[AtnValue]> {
        match self.get(key)? {
            AtnValue::List(list) => Some(list.as_slice()),
            _ => None,
        }
    }

    fn get_reference(&self, key: &str) -> Option<&[AtnRefItem]> {
        match self.get(key)? {
            AtnValue::Reference(refs) => Some(refs.as_slice()),
            _ => None,
        }
    }

    fn to_json(&self) -> Value {
        let mut fields = Map::new();
        for (k, v) in &self.items {
            fields.insert(k.clone(), v.to_json());
        }
        let mut obj = Map::new();
        if !self.name.is_empty() {
            obj.insert("_name".to_string(), Value::String(self.name.clone()));
        }
        if !self.class_id.is_empty() {
            obj.insert("_class".to_string(), Value::String(self.class_id.clone()));
        }
        for (k, v) in fields {
            obj.insert(k, v);
        }
        Value::Object(obj)
    }

    fn to_detail_lines(&self, prefix: &str, out: &mut Vec<String>, limit: usize) {
        for (key, value) in &self.items {
            if out.len() >= limit {
                return;
            }
            let full_key = if prefix.is_empty() {
                key.trim().to_string()
            } else {
                format!("{prefix}.{}", key.trim())
            };
            match value {
                AtnValue::Descriptor(nested) => {
                    if nested.items.is_empty() {
                        out.push(format!("{full_key}: {{{}}}", nested.class_id.trim()));
                    } else {
                        nested.to_detail_lines(&full_key, out, limit);
                    }
                }
                _ => {
                    out.push(format!("{full_key}: {}", value.format_brief()));
                }
            }
        }
    }
}

impl AtnRefItem {
    fn to_json(&self) -> Value {
        match self {
            Self::Property {
                name,
                class_id,
                key_id,
            } => json!({ "ref": "prop", "name": name, "class": class_id, "key": key_id }),
            Self::Class { name, class_id } => {
                json!({ "ref": "Clss", "name": name, "class": class_id })
            }
            Self::Enumerated {
                name,
                class_id,
                type_id,
                value,
            } => json!({
                "ref": "Enmr",
                "name": name,
                "class": class_id,
                "type": type_id,
                "value": value
            }),
            Self::Offset {
                name,
                class_id,
                offset,
            } => json!({ "ref": "rele", "name": name, "class": class_id, "offset": offset }),
            Self::Identifier { name, class_id, id } => {
                json!({ "ref": "Idnt", "name": name, "class": class_id, "id": id })
            }
            Self::Index {
                name,
                class_id,
                index,
            } => json!({ "ref": "indx", "name": name, "class": class_id, "index": index }),
            Self::Name {
                name,
                class_id,
                value,
            } => json!({ "ref": "name", "name": name, "class": class_id, "value": value }),
        }
    }

    fn format_brief(&self) -> String {
        match self {
            Self::Property {
                class_id, key_id, ..
            } => format!("{}.{}", class_id.trim(), key_id.trim()),
            Self::Class { class_id, .. } => class_id.trim().to_string(),
            Self::Enumerated {
                class_id, value, ..
            } => format!("{}({})", class_id.trim(), value.trim()),
            Self::Offset {
                class_id, offset, ..
            } => format!("{}[{offset:+}]", class_id.trim()),
            Self::Identifier { class_id, id, .. } => format!("{}#{id}", class_id.trim()),
            Self::Index {
                class_id, index, ..
            } => format!("{}[{index}]", class_id.trim()),
            Self::Name {
                class_id, value, ..
            } => format!("{}(\"{value}\")", class_id.trim()),
        }
    }
}

impl AtnValue {
    fn to_json(&self) -> Value {
        match self {
            Self::Descriptor(d) => d.to_json(),
            Self::List(items) => Value::Array(items.iter().map(Self::to_json).collect()),
            Self::Double(v) => json!(v),
            Self::UnitFloat { unit, value } => json!({ "unit": unit, "value": value }),
            Self::UnitFloats { unit, values } => json!({ "unit": unit, "values": values }),
            Self::Text(s) => Value::String(s.clone()),
            Self::Enum { type_id, value } => json!({ "enum": type_id, "value": value }),
            Self::Long(v) => json!(v),
            Self::Comp(v) => json!(v),
            Self::Bool(b) => Value::Bool(*b),
            Self::Class { name, class_id } => json!({ "name": name, "class": class_id }),
            Self::RawBytes { tag, byte_len } => {
                json!({ "raw_type": tag, "bytes": byte_len })
            }
            Self::Reference(refs) => Value::Array(refs.iter().map(AtnRefItem::to_json).collect()),
            Self::ObjectArray {
                name,
                class_id,
                count,
                items,
            } => {
                let mut map = Map::new();
                for (k, v) in items {
                    map.insert(k.clone(), v.to_json());
                }
                json!({
                    "_name": name,
                    "_class": class_id,
                    "count": count,
                    "items": map
                })
            }
        }
    }

    fn format_brief(&self) -> String {
        match self {
            Self::Descriptor(d) => format!("{{{}: {} 项}}", d.class_id.trim(), d.items.len()),
            Self::List(items) => {
                if items.len() <= 3 {
                    let joined: Vec<String> = items.iter().map(Self::format_brief).collect();
                    format!("[{}]", joined.join(", "))
                } else {
                    format!("[{} 项]", items.len())
                }
            }
            Self::Double(v) => format_number(*v),
            Self::UnitFloat { unit, value } => {
                format!("{}{}", format_number(*value), unit_suffix(unit))
            }
            Self::UnitFloats { unit, values } => {
                format!("{} 项 ({})", values.len(), unit.trim())
            }
            Self::Text(s) => format!("\"{s}\""),
            Self::Enum { type_id, value } => format!("{}:{}", type_id.trim(), value.trim()),
            Self::Long(v) => v.to_string(),
            Self::Comp(v) => v.to_string(),
            Self::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Self::Class { class_id, .. } => class_id.trim().to_string(),
            Self::RawBytes { tag, byte_len } => format!("<{}: {byte_len} bytes>", tag.trim()),
            Self::Reference(refs) => {
                let joined: Vec<String> = refs.iter().map(AtnRefItem::format_brief).collect();
                joined.join(" -> ")
            }
            Self::ObjectArray {
                class_id, count, ..
            } => format!("ObjectArray({}, {count})", class_id.trim()),
        }
    }
}

fn format_number(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}")
    }
}

fn unit_suffix(unit: &str) -> &str {
    match unit {
        "#Pxl" => " px",
        "#Prc" => "%",
        "#Ang" => "°",
        "#Rsl" => " ppi",
        "#Rlt" => " pt",
        "#Pnt" => " pt",
        "#Mlm" => " mm",
        "#Nne" => "",
        other => other.trim(),
    }
}

/// 原始解析出的 `.atn` 动作项。
struct RawAtnItem {
    expanded: bool,
    enabled: bool,
    with_dialog: bool,
    #[allow(dead_code)]
    dialog_options: u8,
    event_id: String,
    display_name: String,
    descriptor: Option<AtnDescriptor>,
}

fn parse_descriptor(reader: &mut AtnReader<'_>, depth: usize) -> Result<AtnDescriptor> {
    if depth > MAX_DESCRIPTOR_DEPTH {
        return Err(FormatError::InvalidData(
            "ATN Descriptor 嵌套层数超过安全上限".to_string(),
        ));
    }

    let name = reader.read_unicode_string()?;
    let class_id = reader.read_string_id()?;
    let count = reader.read_u32()? as usize;
    if count > reader.remaining() {
        return Err(FormatError::InvalidData(format!(
            "ATN Descriptor 字段数异常 ({count})，超出剩余字节 {}",
            reader.remaining()
        )));
    }

    let mut items = Vec::with_capacity(count.min(MAX_PREALLOC));
    for _ in 0..count {
        let key = reader.read_string_id()?;
        let val = parse_descriptor_value(reader, depth + 1)?;
        items.push((key, val));
    }

    Ok(AtnDescriptor {
        name,
        class_id,
        items,
    })
}

fn parse_descriptor_value(reader: &mut AtnReader<'_>, depth: usize) -> Result<AtnValue> {
    if depth > MAX_DESCRIPTOR_DEPTH {
        return Err(FormatError::InvalidData(
            "ATN Descriptor 值嵌套层数超过安全上限".to_string(),
        ));
    }

    let ostype = reader.read_4()?;
    match &ostype {
        b"Objc" | b"GlbO" => Ok(AtnValue::Descriptor(parse_descriptor(reader, depth + 1)?)),
        b"VlLs" => {
            let count = reader.read_u32()? as usize;
            if count > reader.remaining() {
                return Err(FormatError::InvalidData(format!(
                    "ATN VlLs 列表长度异常 ({count})"
                )));
            }
            let mut list = Vec::with_capacity(count.min(MAX_PREALLOC));
            for _ in 0..count {
                list.push(parse_descriptor_value(reader, depth + 1)?);
            }
            Ok(AtnValue::List(list))
        }
        b"doub" => Ok(AtnValue::Double(reader.read_f64()?)),
        b"UntF" => {
            let unit = fourcc_to_string(reader.read_4()?);
            let value = reader.read_f64()?;
            Ok(AtnValue::UnitFloat { unit, value })
        }
        b"Unts" | b"UnFl" => {
            let unit = fourcc_to_string(reader.read_4()?);
            let count = reader.read_u32()? as usize;
            if count.saturating_mul(8) > reader.remaining() {
                return Err(FormatError::InvalidData(format!(
                    "ATN UnitFloats 长度异常 ({count})"
                )));
            }
            let mut values = Vec::with_capacity(count.min(MAX_PREALLOC));
            for _ in 0..count {
                values.push(reader.read_f64()?);
            }
            Ok(AtnValue::UnitFloats { unit, values })
        }
        b"TEXT" => Ok(AtnValue::Text(reader.read_unicode_string()?)),
        b"enum" => {
            let type_id = reader.read_string_id()?;
            let value = reader.read_string_id()?;
            Ok(AtnValue::Enum { type_id, value })
        }
        b"long" => Ok(AtnValue::Long(reader.read_i32()?)),
        b"comp" => Ok(AtnValue::Comp(reader.read_i64()?)),
        b"bool" => Ok(AtnValue::Bool(reader.read_bool()?)),
        b"type" | b"GlbC" => {
            let name = reader.read_unicode_string()?;
            let class_id = reader.read_string_id()?;
            Ok(AtnValue::Class { name, class_id })
        }
        b"alis" | b"tdta" | b"Pth " | b"Raw " => {
            let byte_len = reader.read_u32()? as usize;
            reader.skip(byte_len)?;
            Ok(AtnValue::RawBytes {
                tag: fourcc_to_string(ostype),
                byte_len,
            })
        }
        b"obj " => Ok(AtnValue::Reference(parse_reference(reader)?)),
        b"ObAr" => {
            let count = reader.read_u32()?;
            let name = reader.read_unicode_string()?;
            let class_id = reader.read_string_id()?;
            let item_count = reader.read_u32()? as usize;
            if item_count > reader.remaining() {
                return Err(FormatError::InvalidData(format!(
                    "ATN ObAr 字段数量异常 ({item_count})"
                )));
            }
            let mut items = Vec::with_capacity(item_count.min(MAX_PREALLOC));
            for _ in 0..item_count {
                let key = reader.read_string_id()?;
                let val = parse_descriptor_value(reader, depth + 1)?;
                items.push((key, val));
            }
            Ok(AtnValue::ObjectArray {
                name,
                class_id,
                count,
                items,
            })
        }
        other => Err(FormatError::Unsupported(format!(
            "ATN Descriptor 包含未知字段类型 '{}' (偏移 {})",
            fourcc_to_string(*other),
            reader.position()
        ))),
    }
}

fn parse_reference(reader: &mut AtnReader<'_>) -> Result<Vec<AtnRefItem>> {
    let count = reader.read_u32()? as usize;
    if count > reader.remaining() {
        return Err(FormatError::InvalidData(format!(
            "ATN Reference 项数异常 ({count})"
        )));
    }
    let mut refs = Vec::with_capacity(count.min(MAX_PREALLOC));
    for _ in 0..count {
        let ref_type = reader.read_4()?;
        let item = match &ref_type {
            b"prop" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                let key_id = reader.read_string_id()?;
                AtnRefItem::Property {
                    name,
                    class_id,
                    key_id,
                }
            }
            b"Clss" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                AtnRefItem::Class { name, class_id }
            }
            b"Enmr" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                let type_id = reader.read_string_id()?;
                let value = reader.read_string_id()?;
                AtnRefItem::Enumerated {
                    name,
                    class_id,
                    type_id,
                    value,
                }
            }
            b"rele" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                let offset = reader.read_i32()?;
                AtnRefItem::Offset {
                    name,
                    class_id,
                    offset,
                }
            }
            b"Idnt" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                let id = reader.read_u32()?;
                AtnRefItem::Identifier { name, class_id, id }
            }
            b"indx" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                let index = reader.read_u32()?;
                AtnRefItem::Index {
                    name,
                    class_id,
                    index,
                }
            }
            b"name" => {
                let name = reader.read_unicode_string()?;
                let class_id = reader.read_string_id()?;
                let value = reader.read_unicode_string()?;
                AtnRefItem::Name {
                    name,
                    class_id,
                    value,
                }
            }
            other => {
                return Err(FormatError::Unsupported(format!(
                    "ATN Reference 包含未知引用类型 '{}' (偏移 {})",
                    fourcc_to_string(*other),
                    reader.position()
                )));
            }
        };
        refs.push(item);
    }
    Ok(refs)
}

fn parse_action_item(reader: &mut AtnReader<'_>) -> Result<RawAtnItem> {
    let expanded = reader.read_bool()?;
    let enabled = reader.read_bool()?;
    let with_dialog = reader.read_bool()?;
    let dialog_options = reader.read_u8()?;

    let id_type = reader.read_4()?;
    let event_id = match &id_type {
        b"TEXT" => reader.read_len_prefixed_ascii()?,
        b"long" => fourcc_to_string(reader.read_4()?),
        other => {
            return Err(FormatError::InvalidData(format!(
                "ATN 动作项 ID 类型无效: '{}'（期望 TEXT 或 long）",
                fourcc_to_string(*other)
            )));
        }
    };

    let display_name = reader.read_len_prefixed_ascii()?;
    let has_descriptor = reader.read_i32()?;
    let descriptor = if has_descriptor != 0 {
        Some(parse_descriptor(reader, 0)?)
    } else {
        None
    };

    Ok(RawAtnItem {
        expanded,
        enabled,
        with_dialog,
        dialog_options,
        event_id,
        display_name,
        descriptor,
    })
}

fn format_ps_shortcut(index: u16, shift: bool, command: bool) -> String {
    if !(1..=15).contains(&index) {
        return String::new();
    }
    let mut parts = Vec::with_capacity(3);
    if command {
        parts.push("Cmd".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    parts.push(format!("F{index}"));
    parts.join("+")
}

fn extract_layer_target_from_refs(refs: &[AtnRefItem]) -> Option<LayerTargetRef> {
    for r in refs {
        match r {
            AtnRefItem::Enumerated { type_id, value, .. } if type_id == "Ordn" => {
                match value.as_str() {
                    "Frwr" => return Some(LayerTargetRef::Forward),
                    "Bckw" => return Some(LayerTargetRef::Backward),
                    "Frnt" => return Some(LayerTargetRef::Front),
                    "Back" => return Some(LayerTargetRef::Back),
                    "Trgt" => return Some(LayerTargetRef::Active),
                    _ => {}
                }
            }
            AtnRefItem::Name { value, .. } => {
                if !value.is_empty() {
                    return Some(LayerTargetRef::ByName(value.clone()));
                }
            }
            AtnRefItem::Identifier { id, .. } => {
                return Some(LayerTargetRef::ById(id.to_string()));
            }
            _ => {}
        }
    }
    None
}

fn extract_layer_target(desc: Option<&AtnDescriptor>) -> Option<LayerTargetRef> {
    let d = desc?;
    let refs = d.get_reference("null")?;
    extract_layer_target_from_refs(refs)
}

fn map_ps_blend_mode(ps_mode: &str) -> &'static str {
    match ps_mode {
        "Nrml" | "normal" => "Normal",
        "Dslv" | "dissolve" => "Dissolve",
        "Drkn" | "darken" => "Darken",
        "Mltp" | "multiply" => "Multiply",
        "CBrn" | "colorBurn" => "ColorBurn",
        "linearBurn" | "LBrn" => "LinearBurn",
        "darkerColor" | "DkCl" => "DarkerColor",
        "Lghn" | "lighten" => "Lighten",
        "Scrn" | "screen" => "Screen",
        "CDdg" | "colorDodge" => "ColorDodge",
        "linearDodge" | "LDdg" => "LinearDodge",
        "lighterColor" | "LgCl" => "LighterColor",
        "Ovrl" | "overlay" => "Overlay",
        "SftL" | "softLight" => "SoftLight",
        "HrdL" | "hardLight" => "HardLight",
        "vividLight" | "VvdL" => "VividLight",
        "linearLight" | "LnrL" => "LinearLight",
        "pinLight" | "PnLt" => "PinLight",
        "hardMix" | "HrdM" => "HardMix",
        "Dfrn" | "difference" => "Difference",
        "Xclu" | "exclusion" => "Exclusion",
        "blendSubtraction" | "Sbtr" => "Subtract",
        "blendDivide" | "Dvde" => "Divide",
        "H   " | "hue" => "Hue",
        "Strt" | "saturation" => "Saturation",
        "Clr " | "color" => "Color",
        "Lmns" | "luminosity" => "Luminosity",
        _ => "Normal",
    }
}

fn map_ps_resample(ps_intr: Option<&str>) -> &'static str {
    match ps_intr {
        Some("Nrst") | Some("nearestNeighbor") => "Nearest",
        Some("Blnr") | Some("bilinear") => "Bilinear",
        Some("Bcbc")
        | Some("bicubic")
        | Some("bicubicSmoother")
        | Some("bicubicSharper")
        | Some("bicubicAutomatic") => "Lanczos",
        _ => "Bilinear",
    }
}

fn map_ps_anchor(hrzn: Option<&str>, vrtc: Option<&str>) -> &'static str {
    match (vrtc.unwrap_or("Cntr"), hrzn.unwrap_or("Cntr")) {
        ("Top ", "Left") => "TopLeft",
        ("Top ", "Cntr") => "TopCenter",
        ("Top ", "Rght") => "TopRight",
        ("Cntr", "Left") => "MiddleLeft",
        ("Cntr", "Cntr") => "Center",
        ("Cntr", "Rght") => "MiddleRight",
        ("Btom", "Left") => "BottomLeft",
        ("Btom", "Cntr") => "BottomCenter",
        ("Btom", "Rght") => "BottomRight",
        _ => "Center",
    }
}

fn extract_rgb_argb(desc: &AtnDescriptor) -> Option<(u32, u8, u8, u8)> {
    let r = desc.get_f64("Rd  ")?.round().clamp(0.0, 255.0) as u8;
    let g = desc.get_f64("Grn ")?.round().clamp(0.0, 255.0) as u8;
    let b = desc.get_f64("Bl  ")?.round().clamp(0.0, 255.0) as u8;
    let argb = 0xFF00_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    Some((argb, r, g, b))
}

fn build_unsupported_step(step_id: String, item: &RawAtnItem) -> ActionStep {
    let ps_name = if item.display_name.trim().is_empty() {
        item.event_id.trim().to_string()
    } else {
        item.display_name.trim().to_string()
    };

    let (raw_params, mut detail_lines) = match &item.descriptor {
        Some(desc) => {
            let mut lines = Vec::new();
            lines.push(format!("PS 事件: {} ({ps_name})", item.event_id.trim()));
            desc.to_detail_lines("", &mut lines, 24);
            (desc.to_json(), lines)
        }
        None => (
            Value::Object(Map::new()),
            vec![format!("PS 事件: {} ({ps_name})", item.event_id.trim())],
        ),
    };
    if detail_lines.len() == 1 && item.descriptor.is_some() {
        detail_lines.push("（无额外描述符参数）".to_string());
    }

    ActionStep {
        id: step_id,
        name: ps_name.clone(),
        summary: format!("未映射的 Photoshop 步骤 ({})", item.event_id.trim()),
        detail_lines,
        enabled: false,
        modal_control: item.with_dialog,
        has_dialog: item.with_dialog,
        expanded: item.expanded,
        kind: ActionStepKind::UnsupportedImported {
            ps_event: item.event_id.clone(),
            ps_name,
            raw_params,
        },
    }
}

fn map_atn_item_to_step(step_id: String, item: RawAtnItem) -> ActionStep {
    let desc = item.descriptor.as_ref();
    let event = item.event_id.as_str();
    let display = item.display_name.trim();

    match event {
        // --- Filters ---
        "GsnB" | "gaussianBlur" => {
            let radius = desc.and_then(|d| d.get_f64("Rds ")).unwrap_or(5.0);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "高斯模糊".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("高斯模糊 · 半径 {} px", format_number(radius)),
                detail_lines: vec![
                    "滤镜: GaussianBlur".to_string(),
                    format!("半径 (p1): {} px", format_number(radius)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "GaussianBlur",
                        "p1": radius,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "Blr " | "blurEvent" | "BlrM" | "blurMore" => {
            let is_more = matches!(event, "BlrM" | "blurMore");
            let radius = if is_more { 3.5 } else { 1.5 };
            let default_name = if is_more { "进一步模糊" } else { "模糊" };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    default_name.to_string()
                } else {
                    display.to_string()
                },
                summary: format!("高斯模糊 · 半径 {} px", format_number(radius)),
                detail_lines: vec![
                    "滤镜: GaussianBlur".to_string(),
                    format!("半径 (p1): {} px", format_number(radius)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "GaussianBlur",
                        "p1": radius,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": 0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "HStr" | "hueSaturation" => {
            let (hue, sat, light) = extract_hue_saturation(desc);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "色相 / 饱和度".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "色相 {}, 饱和度 {}, 明度 {}",
                    format_number(hue),
                    format_number(sat),
                    format_number(light)
                ),
                detail_lines: vec![
                    "滤镜: HueSaturation".to_string(),
                    format!("色相 (p1): {}", format_number(hue)),
                    format!("饱和度 (p2): {}", format_number(sat)),
                    format!("明度 (p3): {}", format_number(light)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "HueSaturation",
                        "p1": hue,
                        "p2": sat,
                        "p3": light,
                        "int_param": 0,
                        "hue": hue,
                        "saturation": sat,
                        "lightness": light
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "BrgC" | "brightnessEvent" | "brightnessContrast" => {
            let brightness = desc.and_then(|d| d.get_f64("Brgh")).unwrap_or(0.0);
            let contrast = desc.and_then(|d| d.get_f64("Cntr")).unwrap_or(0.0);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "亮度 / 对比度".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "亮度 {}, 对比度 {}",
                    format_number(brightness),
                    format_number(contrast)
                ),
                detail_lines: vec![
                    "滤镜: BrightnessContrast".to_string(),
                    format!("亮度 (p1): {}", format_number(brightness)),
                    format!("对比度 (p2): {}", format_number(contrast)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "BrightnessContrast",
                        "p1": brightness,
                        "p2": contrast,
                        "p3": 0.0,
                        "int_param": 0,
                        "brightness": brightness / 100.0,
                        "contrast": contrast / 100.0
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "Invr" | "invert" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "反相".to_string()
            } else {
                display.to_string()
            },
            summary: "颜色反相".to_string(),
            detail_lines: vec!["滤镜: Invert".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.apply_filter_direct".to_string(),
                params: json!({ "kind": "Invert" }),
                layer_target: Some(LayerTargetRef::Active),
            },
        },
        "USM " | "unsharpMask" | "Shrp" | "sharpen" => {
            let amount = desc.and_then(|d| d.get_f64("Amnt")).unwrap_or(50.0);
            let radius = desc.and_then(|d| d.get_f64("Rds ")).unwrap_or(1.0);
            let threshold = desc.and_then(|d| d.get_f64("Thsh")).unwrap_or(0.0);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "锐化".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "锐化 · 数量 {}%, 半径 {} px",
                    format_number(amount),
                    format_number(radius)
                ),
                detail_lines: vec![
                    "滤镜: Sharpen".to_string(),
                    format!("数量 (p1): {}%", format_number(amount)),
                    format!("半径 (p2): {} px", format_number(radius)),
                    format!("阈值 (p3): {}", format_number(threshold)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "Sharpen",
                        "p1": amount,
                        "p2": radius,
                        "p3": threshold,
                        "int_param": threshold.round() as i64
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "AdNs" | "addNoise" => {
            let amount = desc.and_then(|d| d.get_f64("Ns  ")).unwrap_or(10.0);
            let mono = desc.and_then(|d| d.get_bool("Mnch")).unwrap_or(false);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "添加杂色".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "杂色 · 数量 {}%{}",
                    format_number(amount),
                    if mono { " (单色)" } else { "" }
                ),
                detail_lines: vec![
                    "滤镜: Noise".to_string(),
                    format!("数量 (p1): {}%", format_number(amount)),
                    format!("单色: {}", if mono { "是" } else { "否" }),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_filter_direct".to_string(),
                    params: json!({
                        "kind": "Noise",
                        "p1": amount,
                        "p2": 0.0,
                        "p3": 0.0,
                        "int_param": if mono { 1 } else { 0 },
                        "monochromatic": mono
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }
        "Dstt" | "desaturate" | "BlWh" | "blackAndWhite" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "去色 / 黑白".to_string()
            } else {
                display.to_string()
            },
            summary: "黑白去色".to_string(),
            detail_lines: vec!["滤镜: BlackAndWhite".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: matches!(event, "BlWh" | "blackAndWhite") || item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.apply_filter_direct".to_string(),
                params: json!({
                    "kind": "BlackAndWhite",
                    "p1": 0.0,
                    "p2": 100.0,
                    "p3": 0.0,
                    "int_param": 0
                }),
                layer_target: Some(LayerTargetRef::Active),
            },
        },

        // --- Geometry & Canvas ---
        "ImgS" | "imageSize" => {
            let width_uf = desc.and_then(|d| d.get_unit_float("Wdth"));
            let height_uf = desc.and_then(|d| d.get_unit_float("Hght"));
            let intr = desc.and_then(|d| d.get_enum("Intr")).map(|(_, v)| v);
            let resample = map_ps_resample(intr);

            let mut params = Map::new();
            let mut detail_lines = Vec::new();
            let mut summary_parts = Vec::new();

            if let Some((unit, val)) = width_uf {
                if unit == "#Prc" {
                    params.insert("width_percent".to_string(), json!(val));
                } else {
                    params.insert("width".to_string(), json!(val.round() as i64));
                }
                let text = format!("{}{}", format_number(val), unit_suffix(unit));
                detail_lines.push(format!("宽度: {text}"));
                summary_parts.push(format!("宽 {text}"));
            }
            if let Some((unit, val)) = height_uf {
                if unit == "#Prc" {
                    params.insert("height_percent".to_string(), json!(val));
                } else {
                    params.insert("height".to_string(), json!(val.round() as i64));
                }
                let text = format!("{}{}", format_number(val), unit_suffix(unit));
                detail_lines.push(format!("高度: {text}"));
                summary_parts.push(format!("高 {text}"));
            }
            params.insert("resample".to_string(), json!(resample));
            detail_lines.push(format!("重采样: {resample}"));

            let summary = if summary_parts.is_empty() {
                format!("图像大小 · {resample}")
            } else {
                format!("{} · {resample}", summary_parts.join(" × "))
            };

            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "图像大小".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.resize_image".to_string(),
                    params: Value::Object(params),
                    layer_target: None,
                },
            }
        }
        "CnvS" | "canvasSize" => {
            let width = desc
                .and_then(|d| d.get_f64("Wdth"))
                .map(|v| v.round() as i64);
            let height = desc
                .and_then(|d| d.get_f64("Hght"))
                .map(|v| v.round() as i64);
            let hrzn = desc.and_then(|d| d.get_enum("Hrzn")).map(|(_, v)| v);
            let vrtc = desc.and_then(|d| d.get_enum("Vrtc")).map(|(_, v)| v);
            let relative = desc.and_then(|d| d.get_bool("Rltv")).unwrap_or(false);
            let anchor = map_ps_anchor(hrzn, vrtc);

            let mut params = Map::new();
            let mut detail_lines = Vec::new();
            if let Some(w) = width {
                params.insert("width".to_string(), json!(w));
                detail_lines.push(format!("宽度: {w} px"));
            }
            if let Some(h) = height {
                params.insert("height".to_string(), json!(h));
                detail_lines.push(format!("高度: {h} px"));
            }
            params.insert("anchor".to_string(), json!(anchor));
            params.insert("relative".to_string(), json!(relative));
            detail_lines.push(format!("锚点: {anchor}"));
            if relative {
                detail_lines.push("相对增量: 是".to_string());
            }

            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "画布大小".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "画布 {} × {} ({anchor})",
                    width
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "自动".to_string()),
                    height
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "自动".to_string())
                ),
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.resize_canvas".to_string(),
                    params: Value::Object(params),
                    layer_target: None,
                },
            }
        }
        "Rtte" | "rotateEventEnum" => {
            let angle = desc.and_then(|d| d.get_f64("Angl")).unwrap_or(90.0);
            let norm = ((angle % 360.0) + 360.0) % 360.0;
            let (target, summary, params) = if (norm - 90.0).abs() < 1e-3 {
                (
                    "misarin.rotate_canvas_90_cw",
                    "顺时针旋转 90°".to_string(),
                    json!({}),
                )
            } else if (norm - 270.0).abs() < 1e-3 {
                (
                    "misarin.rotate_canvas_90_ccw",
                    "逆时针旋转 90°".to_string(),
                    json!({}),
                )
            } else if (norm - 180.0).abs() < 1e-3 {
                (
                    "misarin.rotate_canvas_180",
                    "旋转 180°".to_string(),
                    json!({}),
                )
            } else {
                (
                    "misarin.apply_free_transform_direct",
                    format!("自由旋转 {}°", format_number(angle)),
                    json!({
                        "translate_x": 0.0,
                        "translate_y": 0.0,
                        "scale_x": 1.0,
                        "scale_y": 1.0,
                        "rotation_deg": angle
                    }),
                )
            };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "旋转画布".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines: vec![format!("角度: {}°", format_number(angle))],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: target.to_string(),
                    params,
                    layer_target: None,
                },
            }
        }
        "Flip" | "flip" => {
            let axis = desc.and_then(|d| d.get_enum("Axis")).map(|(_, v)| v);
            let is_vertical = matches!(axis, Some("Vrtc") | Some("vertical"));
            let (target, label) = if is_vertical {
                ("misarin.flip_canvas_vertical", "垂直翻转画布")
            } else {
                ("misarin.flip_canvas_horizontal", "水平翻转画布")
            };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    label.to_string()
                } else {
                    display.to_string()
                },
                summary: label.to_string(),
                detail_lines: vec![format!(
                    "方向: {}",
                    if is_vertical { "垂直" } else { "水平" }
                )],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: target.to_string(),
                    params: json!({}),
                    layer_target: None,
                },
            }
        }

        // --- Layer Operations ---
        "Mk  " | "make" => {
            let target_class = desc
                .and_then(|d| d.get_reference("null"))
                .and_then(|refs| refs.first())
                .map(|r| match r {
                    AtnRefItem::Class { class_id, .. }
                    | AtnRefItem::Property { class_id, .. }
                    | AtnRefItem::Enumerated { class_id, .. }
                    | AtnRefItem::Offset { class_id, .. }
                    | AtnRefItem::Identifier { class_id, .. }
                    | AtnRefItem::Index { class_id, .. }
                    | AtnRefItem::Name { class_id, .. } => class_id.as_str(),
                });

            let is_layer = matches!(
                target_class,
                None | Some("Lyr ") | Some("layer") | Some("layerSection")
            );
            if !is_layer {
                return build_unsupported_step(step_id, &item);
            }

            let layer_name = desc
                .and_then(|d| d.get_descriptor("Usng"))
                .and_then(|u| u.get_text("Nm  "))
                .map(str::to_string);
            let mut params = Map::new();
            let mut detail_lines = Vec::new();
            if let Some(ref name) = layer_name {
                params.insert("name".to_string(), json!(name));
                detail_lines.push(format!("图层名: {name}"));
            }
            let summary = match &layer_name {
                Some(name) => format!("新建图层 \"{name}\""),
                None => "新建透明图层".to_string(),
            };
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "新建图层".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.add_layer".to_string(),
                    params: Value::Object(params),
                    layer_target: None,
                },
            }
        }
        "Dplc" | "duplicate" => {
            let layer_target = extract_layer_target(desc).unwrap_or(LayerTargetRef::Active);
            let new_name = desc.and_then(|d| d.get_text("Nm  ")).map(str::to_string);
            let mut params = Map::new();
            let mut detail_lines =
                vec![format!("目标图层: {}", format_layer_target(&layer_target))];
            if let Some(ref name) = new_name {
                params.insert("name".to_string(), json!(name));
                detail_lines.push(format!("副本名称: {name}"));
            }
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "复制图层".to_string()
                } else {
                    display.to_string()
                },
                summary: match &new_name {
                    Some(name) => format!("复制图层为 \"{name}\""),
                    None => format!("复制 {}", format_layer_target(&layer_target)),
                },
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.duplicate_layer".to_string(),
                    params: Value::Object(params),
                    layer_target: Some(layer_target),
                },
            }
        }
        "Dlt " | "delete" => {
            let layer_target = extract_layer_target(desc).unwrap_or(LayerTargetRef::Active);
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "删除图层".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("删除 {}", format_layer_target(&layer_target)),
                detail_lines: vec![format!("目标图层: {}", format_layer_target(&layer_target))],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.delete_layer".to_string(),
                    params: json!({}),
                    layer_target: Some(layer_target),
                },
            }
        }
        "Mrg2" | "mergeLayersNew" | "mergeLayers" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "向下合并图层".to_string()
            } else {
                display.to_string()
            },
            summary: "向下合并当前图层".to_string(),
            detail_lines: vec!["目标图层: 当前图层".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.merge_layer_down".to_string(),
                params: json!({}),
                layer_target: Some(LayerTargetRef::Active),
            },
        },
        "MrgV" | "mergeVisible" | "FltI" | "flattenImage" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "拼合图层".to_string()
            } else {
                display.to_string()
            },
            summary: if matches!(event, "MrgV" | "mergeVisible") {
                "合并可见图层".to_string()
            } else {
                "拼合图像".to_string()
            },
            detail_lines: vec![format!("原事件: {}", event.trim())],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.flatten_layers".to_string(),
                params: json!({}),
                layer_target: None,
            },
        },
        "Slct" | "select" => map_select_event(step_id, item),
        "setd" | "set" => map_set_event(step_id, item),

        // --- Selection / Stop / Transform ---
        "Invs" | "inverse" => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "反选".to_string()
            } else {
                display.to_string()
            },
            summary: "反转当前选区".to_string(),
            detail_lines: vec!["操作: 反选".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.invert_selection".to_string(),
                params: json!({}),
                layer_target: None,
            },
        },
        "Stop" | "stop" => {
            let message = desc
                .and_then(|d| d.get_text("Msge"))
                .unwrap_or_default()
                .to_string();
            let allow_continue = desc.and_then(|d| d.get_bool("Cntn")).unwrap_or(false);
            let summary = if message.is_empty() {
                if allow_continue {
                    "停止（允许继续）".to_string()
                } else {
                    "停止回放".to_string()
                }
            } else {
                message.clone()
            };
            let mut detail_lines = Vec::new();
            if !message.is_empty() {
                detail_lines.push(format!("提示消息: {message}"));
            }
            detail_lines.push(format!(
                "允许继续: {}",
                if allow_continue { "是" } else { "否" }
            ));
            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "停止".to_string()
                } else {
                    display.to_string()
                },
                summary,
                detail_lines,
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Stop {
                    message,
                    allow_continue,
                },
            }
        }
        "Trnf" | "transform" => {
            let (tx, ty) = desc
                .and_then(|d| d.get_descriptor("Ofst"))
                .map(|o| {
                    (
                        o.get_f64("Hrzn").unwrap_or(0.0),
                        o.get_f64("Vrtc").unwrap_or(0.0),
                    )
                })
                .unwrap_or((0.0, 0.0));
            let sx = desc
                .and_then(|d| d.get_unit_float("Wdth"))
                .map(|(u, v)| if u == "#Prc" { v / 100.0 } else { v })
                .unwrap_or(1.0);
            let sy = desc
                .and_then(|d| d.get_unit_float("Hght"))
                .map(|(u, v)| if u == "#Prc" { v / 100.0 } else { v })
                .unwrap_or(1.0);
            let rotation_deg = desc.and_then(|d| d.get_f64("Angl")).unwrap_or(0.0);

            ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "自由变换".to_string()
                } else {
                    display.to_string()
                },
                summary: format!(
                    "缩放 {}%×{}%, 旋转 {}°",
                    format_number(sx * 100.0),
                    format_number(sy * 100.0),
                    format_number(rotation_deg)
                ),
                detail_lines: vec![
                    format!("平移: ({}, {})", format_number(tx), format_number(ty)),
                    format!("缩放: ({}, {})", format_number(sx), format_number(sy)),
                    format!("旋转: {}°", format_number(rotation_deg)),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: true,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.apply_free_transform_direct".to_string(),
                    params: json!({
                        "translate_x": tx,
                        "translate_y": ty,
                        "scale_x": sx,
                        "scale_y": sy,
                        "rotation_deg": rotation_deg
                    }),
                    layer_target: Some(LayerTargetRef::Active),
                },
            }
        }

        // --- Fallback: preserve unmapped Photoshop step losslessly ---
        _ => build_unsupported_step(step_id, &item),
    }
}

fn extract_hue_saturation(desc: Option<&AtnDescriptor>) -> (f64, f64, f64) {
    let Some(d) = desc else {
        return (0.0, 0.0, 0.0);
    };
    if d.get("H   ").is_some() || d.get("Strt").is_some() || d.get("Lght").is_some() {
        return (
            d.get_f64("H   ").unwrap_or(0.0),
            d.get_f64("Strt").unwrap_or(0.0),
            d.get_f64("Lght").unwrap_or(0.0),
        );
    }
    if let Some(adjs) = d.get_list("Adjs") {
        for entry in adjs {
            if let AtnValue::Descriptor(adj) = entry {
                return (
                    adj.get_f64("H   ").unwrap_or(0.0),
                    adj.get_f64("Strt").unwrap_or(0.0),
                    adj.get_f64("Lght").unwrap_or(0.0),
                );
            }
        }
    }
    (0.0, 0.0, 0.0)
}

fn map_select_event(step_id: String, item: RawAtnItem) -> ActionStep {
    let display = item.display_name.trim();
    let target = extract_layer_target(item.descriptor.as_ref());

    match target {
        Some(LayerTargetRef::Forward) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择上一图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择上一图层 (Forward)".to_string(),
            detail_lines: vec!["目标图层: 上一层 (Forward)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "forward" }),
                layer_target: Some(LayerTargetRef::Forward),
            },
        },
        Some(LayerTargetRef::Backward) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择下一图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择下一图层 (Backward)".to_string(),
            detail_lines: vec!["目标图层: 下一层 (Backward)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "backward" }),
                layer_target: Some(LayerTargetRef::Backward),
            },
        },
        Some(LayerTargetRef::Front) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择最顶图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择最顶图层 (Front)".to_string(),
            detail_lines: vec!["目标图层: 最顶层 (Front)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "front" }),
                layer_target: Some(LayerTargetRef::Front),
            },
        },
        Some(LayerTargetRef::Back) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                "选择最底图层".to_string()
            } else {
                display.to_string()
            },
            summary: "选择最底图层 (Back)".to_string(),
            detail_lines: vec!["目标图层: 最底层 (Back)".to_string()],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_relative_layer".to_string(),
                params: json!({ "direction": "back" }),
                layer_target: Some(LayerTargetRef::Back),
            },
        },
        Some(LayerTargetRef::ByName(name)) => ActionStep {
            id: step_id,
            name: if display.is_empty() {
                format!("选择图层 \"{name}\"")
            } else {
                display.to_string()
            },
            summary: format!("按名称选择图层 \"{name}\""),
            detail_lines: vec![format!("目标图层名: {name}")],
            enabled: item.enabled,
            modal_control: item.with_dialog,
            has_dialog: item.with_dialog,
            expanded: item.expanded,
            kind: ActionStepKind::Command {
                target: "misarin.select_layer_by_name".to_string(),
                params: json!({ "name": name }),
                layer_target: Some(LayerTargetRef::ByName(name)),
            },
        },
        _ => build_unsupported_step(step_id, &item),
    }
}

fn map_set_event(step_id: String, item: RawAtnItem) -> ActionStep {
    let Some(desc) = item.descriptor.as_ref() else {
        return build_unsupported_step(step_id, &item);
    };
    let display = item.display_name.trim();
    let null_refs = desc.get_reference("null").unwrap_or(&[]);

    // 1. 选区全选 / 取消选区 (null = prop Chnl.fsel)
    let is_selection = null_refs.iter().any(|r| {
        matches!(
            r,
            AtnRefItem::Property { key_id, .. } if key_id == "fsel"
        )
    });
    if is_selection {
        if let Some((_, enum_val)) = desc.get_enum("T   ") {
            match enum_val {
                "Al  " | "allEnum" => {
                    return ActionStep {
                        id: step_id,
                        name: if display.is_empty() {
                            "全选".to_string()
                        } else {
                            display.to_string()
                        },
                        summary: "全选画布".to_string(),
                        detail_lines: vec!["选区: 全部".to_string()],
                        enabled: item.enabled,
                        modal_control: item.with_dialog,
                        has_dialog: item.with_dialog,
                        expanded: item.expanded,
                        kind: ActionStepKind::Command {
                            target: "misarin.select_all".to_string(),
                            params: json!({}),
                            layer_target: None,
                        },
                    };
                }
                "None" | "none" => {
                    return ActionStep {
                        id: step_id,
                        name: if display.is_empty() {
                            "取消选择".to_string()
                        } else {
                            display.to_string()
                        },
                        summary: "取消当前选区".to_string(),
                        detail_lines: vec!["选区: 无".to_string()],
                        enabled: item.enabled,
                        modal_control: item.with_dialog,
                        has_dialog: item.with_dialog,
                        expanded: item.expanded,
                        kind: ActionStepKind::Command {
                            target: "misarin.deselect".to_string(),
                            params: json!({}),
                            layer_target: None,
                        },
                    };
                }
                _ => {}
            }
        }
    }

    // 2. 前景色 / 背景色 (null = prop Clr .FrgC / BckC)
    let is_fg = null_refs
        .iter()
        .any(|r| matches!(r, AtnRefItem::Property { key_id, .. } if key_id == "FrgC"));
    let is_bg = null_refs
        .iter()
        .any(|r| matches!(r, AtnRefItem::Property { key_id, .. } if key_id == "BckC"));
    if is_fg || is_bg {
        if let Some(color_desc) = desc.get_descriptor("T   ") {
            if let Some((argb, r, g, b)) = extract_rgb_argb(color_desc) {
                let hex = format!("#{r:02X}{g:02X}{b:02X}");
                let (target, label) = if is_fg {
                    ("misarin.set_primary_color_argb", "设置前景色")
                } else {
                    ("misarin.set_secondary_color_argb", "设置背景色")
                };
                return ActionStep {
                    id: step_id,
                    name: if display.is_empty() {
                        label.to_string()
                    } else {
                        display.to_string()
                    },
                    summary: format!("{label} {hex}"),
                    detail_lines: vec![format!("颜色: {hex} (RGB {r}, {g}, {b})")],
                    enabled: item.enabled,
                    modal_control: item.with_dialog,
                    has_dialog: item.with_dialog,
                    expanded: item.expanded,
                    kind: ActionStepKind::Command {
                        target: target.to_string(),
                        params: json!({
                            "argb": argb as i64,
                            "hex": hex,
                            "r": r,
                            "g": g,
                            "b": b
                        }),
                        layer_target: None,
                    },
                };
            }
        }
    }

    // 3. 图层属性设置（不透明度、混合模式、名称、可见性）
    if let Some(to_desc) = desc.get_descriptor("T   ") {
        let layer_target =
            extract_layer_target_from_refs(null_refs).unwrap_or(LayerTargetRef::Active);

        if let Some((unit, raw_opct)) = to_desc.get_unit_float("Opct") {
            let opacity = if unit == "#Prc" || raw_opct > 1.0 {
                (raw_opct / 100.0).clamp(0.0, 1.0)
            } else {
                raw_opct.clamp(0.0, 1.0)
            };
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "设置图层不透明度".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("不透明度 {}%", format_number(opacity * 100.0)),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!(
                        "不透明度: {} ({}%)",
                        format_number(opacity),
                        format_number(opacity * 100.0)
                    ),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_opacity".to_string(),
                    params: json!({ "opacity": opacity }),
                    layer_target: Some(layer_target),
                },
            };
        }

        if let Some((_, ps_mode)) = to_desc.get_enum("Md  ") {
            let mode = map_ps_blend_mode(ps_mode);
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "设置混合模式".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("混合模式: {mode}"),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!("混合模式: {mode} (PS: {})", ps_mode.trim()),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_blend_mode".to_string(),
                    params: json!({ "mode": mode }),
                    layer_target: Some(layer_target),
                },
            };
        }

        if let Some(new_name) = to_desc.get_text("Nm  ") {
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "重命名图层".to_string()
                } else {
                    display.to_string()
                },
                summary: format!("重命名为 \"{new_name}\""),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!("新名称: {new_name}"),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.rename_layer".to_string(),
                    params: json!({ "name": new_name }),
                    layer_target: Some(layer_target),
                },
            };
        }

        if let Some(visible) = to_desc.get_bool("Vsbl") {
            return ActionStep {
                id: step_id,
                name: if display.is_empty() {
                    "设置图层可见性".to_string()
                } else {
                    display.to_string()
                },
                summary: if visible {
                    "显示图层"
                } else {
                    "隐藏图层"
                }
                .to_string(),
                detail_lines: vec![
                    format!("目标图层: {}", format_layer_target(&layer_target)),
                    format!("可见: {}", if visible { "是" } else { "否" }),
                ],
                enabled: item.enabled,
                modal_control: item.with_dialog,
                has_dialog: item.with_dialog,
                expanded: item.expanded,
                kind: ActionStepKind::Command {
                    target: "misarin.set_layer_visibility".to_string(),
                    params: json!({ "visible": visible }),
                    layer_target: Some(layer_target),
                },
            };
        }
    }

    build_unsupported_step(step_id, &item)
}

fn format_layer_target(target: &LayerTargetRef) -> String {
    match target {
        LayerTargetRef::Active => "当前图层".to_string(),
        LayerTargetRef::ByName(name) => format!("图层 \"{name}\""),
        LayerTargetRef::Forward => "上一图层".to_string(),
        LayerTargetRef::Backward => "下一图层".to_string(),
        LayerTargetRef::Front => "最顶图层".to_string(),
        LayerTargetRef::Back => "最底图层".to_string(),
        LayerTargetRef::ById(id) => format!("图层 #{id}"),
    }
}

fn sanitize_id_fragment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(32));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '_' || ch == '-' || ch == ' ') && !out.ends_with('_') {
            out.push('_');
        }
        if out.len() >= 32 {
            break;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "imported".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 从内存字节流解析 Photoshop `.atn` 动作文件并映射为 MisaRin2 [`ActionSet`]。
pub fn parse_atn_bytes(bytes: &[u8]) -> Result<ActionSet> {
    if bytes.len() < 9 {
        return Err(FormatError::InvalidData(
            "ATN 文件过短，无法读取动作集头部".to_string(),
        ));
    }

    let mut reader = AtnReader::new(bytes);
    let version = reader.read_u32()?;
    // Photoshop CS/CC 标准 .atn 版本为 16；容错兼容 12..=17 常见版本头。
    if !(12..=17).contains(&version) {
        return Err(FormatError::Unsupported(format!(
            "不支持的 ATN 文件版本: {version}（期望 Photoshop v16）"
        )));
    }

    let raw_set_name = reader.read_header_name(version)?;
    let set_name = if raw_set_name.trim().is_empty() {
        "Imported Photoshop Actions".to_string()
    } else {
        raw_set_name.trim().to_string()
    };
    let expanded = reader.read_bool()?;
    let action_count = reader.read_u32()? as usize;
    if action_count > reader.remaining() {
        return Err(FormatError::InvalidData(format!(
            "ATN 动作数量异常 ({action_count})，超出剩余字节 {}",
            reader.remaining()
        )));
    }

    let set_slug = sanitize_id_fragment(&set_name);
    let set_id = format!("atn_{set_slug}");
    let mut actions = Vec::with_capacity(action_count.min(MAX_PREALLOC));

    for action_idx in 0..action_count {
        let key_index = reader.read_u16()?;
        let shift_key = reader.read_bool()?;
        let command_key = reader.read_bool()?;
        let color_index = reader.read_u16()?;
        let raw_action_name = reader.read_header_name(version)?;
        let action_name = if raw_action_name.trim().is_empty() {
            format!("Action {}", action_idx + 1)
        } else {
            raw_action_name.trim().to_string()
        };
        let action_expanded = reader.read_bool()?;
        let item_count = reader.read_u32()? as usize;
        if item_count > reader.remaining() {
            return Err(FormatError::InvalidData(format!(
                "ATN 动作 \"{action_name}\" 的步骤数量异常 ({item_count})"
            )));
        }

        let mut steps = Vec::with_capacity(item_count.min(MAX_PREALLOC));
        for step_idx in 0..item_count {
            let raw_item = parse_action_item(&mut reader)?;
            let step_id = format!("{set_id}_a{}_s{}", action_idx + 1, step_idx + 1);
            steps.push(map_atn_item_to_step(step_id, raw_item));
        }

        actions.push(ActionDef {
            id: format!("{set_id}_a{}", action_idx + 1),
            name: action_name,
            color: ActionLabelColor::from_ps_color_index(color_index),
            shortcut: format_ps_shortcut(key_index, shift_key, command_key),
            enabled: true,
            expanded: action_expanded,
            steps,
        });
    }

    Ok(ActionSet {
        id: set_id,
        name: set_name,
        expanded,
        actions,
    })
}

/// 从磁盘路径读取并解析 Photoshop `.atn` 动作文件。
pub fn parse_atn_file<P: AsRef<Path>>(path: P) -> Result<ActionSet> {
    let path_ref = path.as_ref();
    let bytes = fs::read(path_ref)?;
    let mut set = parse_atn_bytes(&bytes)?;
    if set.name == "Imported Photoshop Actions" {
        if let Some(stem) = path_ref.file_stem().and_then(|s| s.to_str()) {
            if !stem.trim().is_empty() {
                set.name = stem.trim().to_string();
            }
        }
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- 手工构造 Photoshop v16 .atn 二进制流辅助工具 ---

    struct AtnBuilder {
        buf: Vec<u8>,
    }

    impl AtnBuilder {
        fn new() -> Self {
            Self { buf: Vec::new() }
        }

        fn push_u8(&mut self, v: u8) {
            self.buf.push(v);
        }

        fn push_bool(&mut self, v: bool) {
            self.buf.push(if v { 1 } else { 0 });
        }

        fn push_u16(&mut self, v: u16) {
            self.buf.extend_from_slice(&v.to_be_bytes());
        }

        fn push_u32(&mut self, v: u32) {
            self.buf.extend_from_slice(&v.to_be_bytes());
        }

        fn push_i32(&mut self, v: i32) {
            self.buf.extend_from_slice(&v.to_be_bytes());
        }

        fn push_i64(&mut self, v: i64) {
            self.buf.extend_from_slice(&v.to_be_bytes());
        }

        fn push_f64(&mut self, v: f64) {
            self.buf.extend_from_slice(&v.to_be_bytes());
        }

        fn push_4(&mut self, tag: &[u8; 4]) {
            self.buf.extend_from_slice(tag);
        }

        fn push_unicode(&mut self, s: &str) {
            let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
            self.push_u32(units.len() as u32);
            for u in units {
                self.push_u16(u);
            }
        }

        fn push_len_ascii(&mut self, s: &str) {
            let bytes = s.as_bytes();
            self.push_u32(bytes.len() as u32);
            self.buf.extend_from_slice(bytes);
        }

        fn push_string_id(&mut self, id: &str) {
            let bytes = id.as_bytes();
            if bytes.len() == 4 {
                self.push_u32(0);
                self.buf.extend_from_slice(bytes);
            } else {
                self.push_u32(bytes.len() as u32);
                self.buf.extend_from_slice(bytes);
            }
        }

        fn push_item_header(
            &mut self,
            expanded: bool,
            enabled: bool,
            with_dialog: bool,
            id_type: &[u8; 4],
            event_id: &str,
            display_name: &str,
            has_desc: bool,
        ) {
            self.push_bool(expanded);
            self.push_bool(enabled);
            self.push_bool(with_dialog);
            self.push_u8(0); // dialog_options
            self.push_4(id_type);
            if id_type == b"long" {
                assert_eq!(event_id.len(), 4);
                self.buf.extend_from_slice(event_id.as_bytes());
            } else {
                self.push_len_ascii(event_id);
            }
            self.push_len_ascii(display_name);
            self.push_i32(if has_desc { -1 } else { 0 });
        }

        fn finish(self) -> Vec<u8> {
            self.buf
        }
    }

    #[test]
    fn parses_comprehensive_v16_atn_actions() {
        let mut b = AtnBuilder::new();
        // Set header: version 16, name "Studio Pack", expanded = true, 2 actions
        b.push_u32(16);
        b.push_unicode("Studio Pack");
        b.push_bool(true);
        b.push_u32(2);

        // === Action 1: "Portrait Polish" (F3 + Cmd + Shift, Red, 6 items) ===
        b.push_u16(3); // F3
        b.push_bool(true); // Shift
        b.push_bool(true); // Cmd
        b.push_u16(1); // Red
        b.push_unicode("Portrait Polish");
        b.push_bool(true); // expanded
        b.push_u32(6); // 6 items

        // Item 1: Make Layer (Mk  ) with nested Usng descriptor (Nm   = "Glow")
        b.push_item_header(false, true, false, b"long", "Mk  ", "Make", true);
        b.push_unicode("");
        b.push_string_id("Mk  ");
        b.push_u32(2); // null + Usng
        // key: null -> obj [Clss Lyr ]
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"Clss");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        // key: Usng -> Objc Lyr  { Nm   = "Glow" }
        b.push_string_id("Usng");
        b.push_4(b"Objc");
        b.push_unicode("Layer");
        b.push_string_id("Lyr ");
        b.push_u32(1);
        b.push_string_id("Nm  ");
        b.push_4(b"TEXT");
        b.push_unicode("Glow");

        // Item 2: Gaussian Blur (GsnB) with UntF #Pxl 8.5, with_dialog = true
        b.push_item_header(false, true, true, b"long", "GsnB", "Gaussian Blur", true);
        b.push_unicode("Gaussian Blur");
        b.push_string_id("GsnB");
        b.push_u32(1);
        b.push_string_id("Rds ");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(8.5);

        // Item 3: Hue/Saturation (HStr) with nested VlLs Adjs -> Objc { H   , Strt, Lght }
        b.push_item_header(false, true, false, b"long", "HStr", "Hue/Saturation", true);
        b.push_unicode("Hue/Saturation");
        b.push_string_id("HStr");
        b.push_u32(2);
        b.push_string_id("Clrz");
        b.push_4(b"bool");
        b.push_bool(false);
        b.push_string_id("Adjs");
        b.push_4(b"VlLs");
        b.push_u32(1);
        b.push_4(b"Objc");
        b.push_unicode("Hue/Saturation Adjustment");
        b.push_string_id("Hst2");
        b.push_u32(3);
        b.push_string_id("H   ");
        b.push_4(b"long");
        b.push_i32(-15);
        b.push_string_id("Strt");
        b.push_4(b"long");
        b.push_i32(22);
        b.push_string_id("Lght");
        b.push_4(b"long");
        b.push_i32(5);

        // Item 4: Select Layer Backward (Slct) with Enmr Ordn Bckw
        b.push_item_header(false, true, false, b"long", "Slct", "Select", true);
        b.push_unicode("");
        b.push_string_id("Slct");
        b.push_u32(1);
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"Enmr");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_string_id("Ordn");
        b.push_string_id("Bckw");

        // Item 5: Stop (Stop) with Msge + Cntn = true
        b.push_item_header(true, true, false, b"long", "Stop", "Stop", true);
        b.push_unicode("Stop");
        b.push_string_id("Stop");
        b.push_u32(2);
        b.push_string_id("Msge");
        b.push_4(b"TEXT");
        b.push_unicode("请先框选需要柔化的主体区域");
        b.push_string_id("Cntn");
        b.push_4(b"bool");
        b.push_bool(true);

        // Item 6: Unknown PS Event ("Crvs") with mixed descriptor types (comp, doub, alis, enum)
        b.push_item_header(false, true, false, b"long", "Crvs", "Curves", true);
        b.push_unicode("Curves");
        b.push_string_id("Crvs");
        b.push_u32(4);
        b.push_string_id("Prst");
        b.push_4(b"enum");
        b.push_string_id("CrvP");
        b.push_string_id("Cstm");
        b.push_string_id("Seed");
        b.push_4(b"comp");
        b.push_i64(9876543210);
        b.push_string_id("Gmma");
        b.push_4(b"doub");
        b.push_f64(1.25);
        b.push_string_id("Blob");
        b.push_4(b"alis");
        b.push_u32(4);
        b.push_4(b"DATA");

        // === Action 2: "Layer & Canvas Utils" (no shortcut, Blue, 5 items) ===
        b.push_u16(0);
        b.push_bool(false);
        b.push_bool(false);
        b.push_u16(5); // Blue
        b.push_unicode("Layer & Canvas Utils");
        b.push_bool(false);
        b.push_u32(5);

        // Item 1: Select Layer by name ("Lineart")
        b.push_item_header(false, true, false, b"TEXT", "select", "Select Layer", true);
        b.push_unicode("");
        b.push_string_id("Slct");
        b.push_u32(1);
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"name");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_unicode("Lineart");

        // Item 2: Set Layer Opacity to 40% (setd)
        b.push_item_header(false, true, false, b"long", "setd", "Set", true);
        b.push_unicode("");
        b.push_string_id("setd");
        b.push_u32(2);
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"Enmr");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_string_id("Ordn");
        b.push_string_id("Trgt");
        b.push_string_id("T   ");
        b.push_4(b"Objc");
        b.push_unicode("Layer");
        b.push_string_id("Lyr ");
        b.push_u32(1);
        b.push_string_id("Opct");
        b.push_4(b"UntF");
        b.push_4(b"#Prc");
        b.push_f64(40.0);

        // Item 3: Set Blend Mode to Multiply (setd)
        b.push_item_header(false, true, false, b"long", "setd", "Set", true);
        b.push_unicode("");
        b.push_string_id("setd");
        b.push_u32(2);
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"Enmr");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_string_id("Ordn");
        b.push_string_id("Trgt");
        b.push_string_id("T   ");
        b.push_4(b"Objc");
        b.push_unicode("Layer");
        b.push_string_id("Lyr ");
        b.push_u32(1);
        b.push_string_id("Md  ");
        b.push_4(b"enum");
        b.push_string_id("BlnM");
        b.push_string_id("Mltp");

        // Item 4: Image Size (ImgS) 2048 x 1024 Bicubic
        b.push_item_header(false, true, false, b"long", "ImgS", "Image Size", true);
        b.push_unicode("");
        b.push_string_id("ImgS");
        b.push_u32(3);
        b.push_string_id("Wdth");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(2048.0);
        b.push_string_id("Hght");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(1024.0);
        b.push_string_id("Intr");
        b.push_4(b"enum");
        b.push_string_id("Intp");
        b.push_string_id("Bcbc");

        // Item 5: Inverse Selection (Invs, no descriptor)
        b.push_item_header(false, true, false, b"long", "Invs", "Inverse", false);

        let bytes = b.finish();
        let set = parse_atn_bytes(&bytes).expect("parse v16 atn");

        assert_eq!(set.name, "Studio Pack");
        assert!(set.expanded);
        assert_eq!(set.actions.len(), 2);

        // Verify Action 1
        let a1 = &set.actions[0];
        assert_eq!(a1.name, "Portrait Polish");
        assert_eq!(a1.color, ActionLabelColor::Red);
        assert_eq!(a1.shortcut, "Cmd+Shift+F3");
        assert!(a1.expanded);
        assert_eq!(a1.steps.len(), 6);

        // Step 1: Make Layer
        match &a1.steps[0].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.add_layer");
                assert_eq!(params["name"], "Glow");
            }
            other => panic!("expected add_layer, got {other:?}"),
        }

        // Step 2: Gaussian Blur
        assert!(a1.steps[1].modal_control);
        assert!(a1.steps[1].has_dialog);
        match &a1.steps[1].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "GaussianBlur");
                assert_eq!(params["p1"], 8.5);
            }
            other => panic!("expected GaussianBlur, got {other:?}"),
        }

        // Step 3: Hue/Saturation
        match &a1.steps[2].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "HueSaturation");
                assert_eq!(params["p1"], -15.0);
                assert_eq!(params["p2"], 22.0);
                assert_eq!(params["p3"], 5.0);
            }
            other => panic!("expected HueSaturation, got {other:?}"),
        }

        // Step 4: Select Layer Backward
        match &a1.steps[3].kind {
            ActionStepKind::Command {
                target,
                params,
                layer_target,
            } => {
                assert_eq!(target, "misarin.select_relative_layer");
                assert_eq!(params["direction"], "backward");
                assert_eq!(*layer_target, Some(LayerTargetRef::Backward));
            }
            other => panic!("expected select_relative_layer, got {other:?}"),
        }

        // Step 5: Stop
        assert!(a1.steps[4].expanded);
        match &a1.steps[4].kind {
            ActionStepKind::Stop {
                message,
                allow_continue,
            } => {
                assert_eq!(message, "请先框选需要柔化的主体区域");
                assert!(*allow_continue);
            }
            other => panic!("expected Stop, got {other:?}"),
        }

        // Step 6: Unknown event Crvs -> UnsupportedImported & disabled
        assert!(!a1.steps[5].enabled);
        assert!(a1.steps[5].detail_lines.len() >= 4);
        match &a1.steps[5].kind {
            ActionStepKind::UnsupportedImported {
                ps_event,
                ps_name,
                raw_params,
            } => {
                assert_eq!(ps_event, "Crvs");
                assert_eq!(ps_name, "Curves");
                assert_eq!(raw_params["Seed"], 9876543210i64);
                assert_eq!(raw_params["Gmma"], 1.25);
            }
            other => panic!("expected UnsupportedImported, got {other:?}"),
        }

        // Verify Action 2
        let a2 = &set.actions[1];
        assert_eq!(a2.color, ActionLabelColor::Blue);
        assert_eq!(a2.shortcut, "");
        assert_eq!(a2.steps.len(), 5);

        match &a2.steps[0].kind {
            ActionStepKind::Command {
                target,
                params,
                layer_target,
            } => {
                assert_eq!(target, "misarin.select_layer_by_name");
                assert_eq!(params["name"], "Lineart");
                assert_eq!(
                    *layer_target,
                    Some(LayerTargetRef::ByName("Lineart".to_string()))
                );
            }
            other => panic!("expected select_layer_by_name, got {other:?}"),
        }
        match &a2.steps[1].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.set_layer_opacity");
                assert!((params["opacity"].as_f64().unwrap() - 0.4).abs() < 1e-6);
            }
            other => panic!("expected set_layer_opacity, got {other:?}"),
        }
        match &a2.steps[2].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.set_layer_blend_mode");
                assert_eq!(params["mode"], "Multiply");
            }
            other => panic!("expected set_layer_blend_mode, got {other:?}"),
        }
        match &a2.steps[3].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.resize_image");
                assert_eq!(params["width"], 2048);
                assert_eq!(params["height"], 1024);
                assert_eq!(params["resample"], "Lanczos");
            }
            other => panic!("expected resize_image, got {other:?}"),
        }
        match &a2.steps[4].kind {
            ActionStepKind::Command { target, .. } => {
                assert_eq!(target, "misarin.invert_selection");
            }
            other => panic!("expected invert_selection, got {other:?}"),
        }
    }

    #[test]
    fn maps_canvas_rotate_flip_transform_and_setd_color_selection() {
        let mut b = AtnBuilder::new();
        b.push_u32(16);
        b.push_unicode("Geometry & Color");
        b.push_bool(true);
        b.push_u32(1);

        b.push_u16(0);
        b.push_bool(false);
        b.push_bool(false);
        b.push_u16(4); // Green
        b.push_unicode("All Ops");
        b.push_bool(false);
        b.push_u32(6);

        // 1. Rotate 90 CCW (-90 deg)
        b.push_item_header(false, true, false, b"long", "Rtte", "Rotate Canvas", true);
        b.push_unicode("");
        b.push_string_id("Rtte");
        b.push_u32(1);
        b.push_string_id("Angl");
        b.push_4(b"UntF");
        b.push_4(b"#Ang");
        b.push_f64(-90.0);

        // 2. Flip Vertical
        b.push_item_header(false, true, false, b"long", "Flip", "Flip Canvas", true);
        b.push_unicode("");
        b.push_string_id("Flip");
        b.push_u32(1);
        b.push_string_id("Axis");
        b.push_4(b"enum");
        b.push_string_id("Ornt");
        b.push_string_id("Vrtc");

        // 3. Transform (Trnf) with Ofst, Wdth 150%, Hght 80%, Angl 30
        b.push_item_header(false, true, false, b"long", "Trnf", "Transform", true);
        b.push_unicode("");
        b.push_string_id("Trnf");
        b.push_u32(4);
        b.push_string_id("Ofst");
        b.push_4(b"Objc");
        b.push_unicode("Offset");
        b.push_string_id("Ofst");
        b.push_u32(2);
        b.push_string_id("Hrzn");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(12.0);
        b.push_string_id("Vrtc");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(-8.0);
        b.push_string_id("Wdth");
        b.push_4(b"UntF");
        b.push_4(b"#Prc");
        b.push_f64(150.0);
        b.push_string_id("Hght");
        b.push_4(b"UntF");
        b.push_4(b"#Prc");
        b.push_f64(80.0);
        b.push_string_id("Angl");
        b.push_4(b"UntF");
        b.push_4(b"#Ang");
        b.push_f64(30.0);

        // 4. Set Selection None (Deselect)
        b.push_item_header(false, true, false, b"long", "setd", "Set Selection", true);
        b.push_unicode("");
        b.push_string_id("setd");
        b.push_u32(2);
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"prop");
        b.push_unicode("");
        b.push_string_id("Chnl");
        b.push_string_id("fsel");
        b.push_string_id("T   ");
        b.push_4(b"enum");
        b.push_string_id("Ordn");
        b.push_string_id("None");

        // 5. Set Foreground Color (#102030)
        b.push_item_header(
            false,
            true,
            false,
            b"long",
            "setd",
            "Set Foreground Color",
            true,
        );
        b.push_unicode("");
        b.push_string_id("setd");
        b.push_u32(2);
        b.push_string_id("null");
        b.push_4(b"obj ");
        b.push_u32(1);
        b.push_4(b"prop");
        b.push_unicode("");
        b.push_string_id("Clr ");
        b.push_string_id("FrgC");
        b.push_string_id("T   ");
        b.push_4(b"Objc");
        b.push_unicode("RGB Color");
        b.push_string_id("RGBC");
        b.push_u32(3);
        b.push_string_id("Rd  ");
        b.push_4(b"doub");
        b.push_f64(16.0);
        b.push_string_id("Grn ");
        b.push_4(b"doub");
        b.push_f64(32.0);
        b.push_string_id("Bl  ");
        b.push_4(b"doub");
        b.push_f64(48.0);

        // 6. Canvas Size (TopLeft, 800x600)
        b.push_item_header(false, true, false, b"long", "CnvS", "Canvas Size", true);
        b.push_unicode("");
        b.push_string_id("CnvS");
        b.push_u32(4);
        b.push_string_id("Wdth");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(800.0);
        b.push_string_id("Hght");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(600.0);
        b.push_string_id("Hrzn");
        b.push_4(b"enum");
        b.push_string_id("HrzL");
        b.push_string_id("Left");
        b.push_string_id("Vrtc");
        b.push_4(b"enum");
        b.push_string_id("VrtL");
        b.push_string_id("Top ");

        let set = parse_atn_bytes(&b.finish()).expect("parse geometry atn");
        let steps = &set.actions[0].steps;
        assert_eq!(steps.len(), 6);

        assert!(matches!(
            &steps[0].kind,
            ActionStepKind::Command { target, .. } if target == "misarin.rotate_canvas_90_ccw"
        ));
        assert!(matches!(
            &steps[1].kind,
            ActionStepKind::Command { target, .. } if target == "misarin.flip_canvas_vertical"
        ));
        match &steps[2].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_free_transform_direct");
                assert_eq!(params["translate_x"], 12.0);
                assert_eq!(params["translate_y"], -8.0);
                assert_eq!(params["scale_x"], 1.5);
                assert_eq!(params["scale_y"], 0.8);
                assert_eq!(params["rotation_deg"], 30.0);
            }
            other => panic!("expected free transform, got {other:?}"),
        }
        assert!(matches!(
            &steps[3].kind,
            ActionStepKind::Command { target, .. } if target == "misarin.deselect"
        ));
        match &steps[4].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.set_primary_color_argb");
                assert_eq!(params["argb"], 0xFF10_2030u32 as i64);
                assert_eq!(params["hex"], "#102030");
            }
            other => panic!("expected set_primary_color_argb, got {other:?}"),
        }
        match &steps[5].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.resize_canvas");
                assert_eq!(params["width"], 800);
                assert_eq!(params["height"], 600);
                assert_eq!(params["anchor"], "TopLeft");
            }
            other => panic!("expected resize_canvas, got {other:?}"),
        }
    }

    #[test]
    fn maps_remaining_filters_layer_ops_and_descriptor_types() {
        let mut b = AtnBuilder::new();
        b.push_u32(16);
        b.push_unicode("Extended Coverage");
        b.push_bool(true);
        b.push_u32(1);

        b.push_u16(12); // F12
        b.push_bool(false);
        b.push_bool(true); // Cmd
        b.push_u16(6); // Purple
        b.push_unicode("Extended Ops");
        b.push_bool(false);
        b.push_u32(10);

        // 1. BrgC (Brightness +15, Contrast +30)
        b.push_item_header(
            false,
            true,
            false,
            b"long",
            "BrgC",
            "Brightness/Contrast",
            true,
        );
        b.push_unicode("");
        b.push_string_id("BrgC");
        b.push_u32(2);
        b.push_string_id("Brgh");
        b.push_4(b"long");
        b.push_i32(15);
        b.push_string_id("Cntr");
        b.push_4(b"long");
        b.push_i32(30);

        // 2. USM  (Unsharp Mask: Amnt 80%, Rds 2.0, Thsh 4)
        b.push_item_header(false, true, false, b"long", "USM ", "Unsharp Mask", true);
        b.push_unicode("");
        b.push_string_id("USM ");
        b.push_u32(3);
        b.push_string_id("Amnt");
        b.push_4(b"UntF");
        b.push_4(b"#Prc");
        b.push_f64(80.0);
        b.push_string_id("Rds ");
        b.push_4(b"UntF");
        b.push_4(b"#Pxl");
        b.push_f64(2.0);
        b.push_string_id("Thsh");
        b.push_4(b"long");
        b.push_i32(4);

        // 3. AdNs (Add Noise: 12%, monochromatic = true)
        b.push_item_header(false, true, false, b"long", "AdNs", "Add Noise", true);
        b.push_unicode("");
        b.push_string_id("AdNs");
        b.push_u32(2);
        b.push_string_id("Ns  ");
        b.push_4(b"UntF");
        b.push_4(b"#Prc");
        b.push_f64(12.0);
        b.push_string_id("Mnch");
        b.push_4(b"bool");
        b.push_bool(true);

        // 4. Dstt (Desaturate -> BlackAndWhite)
        b.push_item_header(false, true, false, b"long", "Dstt", "Desaturate", false);

        // 5. Invr (Invert)
        b.push_item_header(false, true, false, b"long", "Invr", "Invert", false);

        // 6. Dplc (Duplicate Layer)
        b.push_item_header(false, true, false, b"long", "Dplc", "Duplicate", true);
        b.push_unicode("");
        b.push_string_id("Dplc");
        b.push_u32(1);
        b.push_string_id("Nm  ");
        b.push_4(b"TEXT");
        b.push_unicode("Layer Copy");

        // 7. Dlt  (Delete Active Layer)
        b.push_item_header(false, true, false, b"long", "Dlt ", "Delete", false);

        // 8. Mrg2 (Merge Down)
        b.push_item_header(false, true, false, b"long", "Mrg2", "Merge Layers", false);

        // 9. FltI (Flatten Image)
        b.push_item_header(false, true, false, b"long", "FltI", "Flatten Image", false);

        // 10. Unknown event exercising GlbO, type, GlbC, tdta, Pth , rele, Idnt, indx
        b.push_item_header(false, true, false, b"long", "PlgS", "Custom Plugin", true);
        b.push_unicode("Plugin");
        b.push_string_id("PlgS");
        b.push_u32(6);
        b.push_string_id("Glb1");
        b.push_4(b"GlbO");
        b.push_unicode("");
        b.push_string_id("Sub ");
        b.push_u32(0);
        b.push_string_id("Typ1");
        b.push_4(b"type");
        b.push_unicode("MyClass");
        b.push_string_id("Cls1");
        b.push_string_id("Typ2");
        b.push_4(b"GlbC");
        b.push_unicode("GlobalClass");
        b.push_string_id("Cls2");
        b.push_string_id("Raw1");
        b.push_4(b"tdta");
        b.push_u32(3);
        b.push_u8(1);
        b.push_u8(2);
        b.push_u8(3);
        b.push_string_id("Fil1");
        b.push_4(b"Pth ");
        b.push_u32(4);
        b.push_4(b"PATH");
        b.push_string_id("Refs");
        b.push_4(b"obj ");
        b.push_u32(3);
        b.push_4(b"rele");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_i32(-2);
        b.push_4(b"Idnt");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_u32(42);
        b.push_4(b"indx");
        b.push_unicode("");
        b.push_string_id("Lyr ");
        b.push_u32(3);

        let set = parse_atn_bytes(&b.finish()).expect("parse extended atn");
        let a = &set.actions[0];
        assert_eq!(a.color, ActionLabelColor::Purple);
        assert_eq!(a.shortcut, "Cmd+F12");
        assert_eq!(a.steps.len(), 10);

        match &a.steps[0].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "BrightnessContrast");
                assert_eq!(params["p1"], 15.0);
                assert_eq!(params["p2"], 30.0);
            }
            other => panic!("unexpected: {other:?}"),
        }
        match &a.steps[1].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "Sharpen");
                assert_eq!(params["p1"], 80.0);
                assert_eq!(params["p2"], 2.0);
                assert_eq!(params["int_param"], 4);
            }
            other => panic!("unexpected: {other:?}"),
        }
        match &a.steps[2].kind {
            ActionStepKind::Command { target, params, .. } => {
                assert_eq!(target, "misarin.apply_filter_direct");
                assert_eq!(params["kind"], "Noise");
                assert_eq!(params["p1"], 12.0);
                assert_eq!(params["monochromatic"], true);
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert!(matches!(
            &a.steps[3].kind,
            ActionStepKind::Command { target, params, .. }
                if target == "misarin.apply_filter_direct" && params["kind"] == "BlackAndWhite"
        ));
        assert!(matches!(
            &a.steps[4].kind,
            ActionStepKind::Command { target, params, .. }
                if target == "misarin.apply_filter_direct" && params["kind"] == "Invert"
        ));
        assert!(matches!(
            &a.steps[5].kind,
            ActionStepKind::Command { target, params, .. }
                if target == "misarin.duplicate_layer" && params["name"] == "Layer Copy"
        ));
        assert!(matches!(
            &a.steps[6].kind,
            ActionStepKind::Command { target, layer_target: Some(LayerTargetRef::Active), .. }
                if target == "misarin.delete_layer"
        ));
        assert!(matches!(
            &a.steps[7].kind,
            ActionStepKind::Command { target, .. } if target == "misarin.merge_layer_down"
        ));
        assert!(matches!(
            &a.steps[8].kind,
            ActionStepKind::Command { target, .. } if target == "misarin.flatten_layers"
        ));
        assert!(!a.steps[9].enabled);
        assert!(matches!(
            &a.steps[9].kind,
            ActionStepKind::UnsupportedImported { ps_event, .. } if ps_event == "PlgS"
        ));
    }

    #[test]
    fn rejects_corrupted_or_unsupported_atn_gracefully() {
        assert!(parse_atn_bytes(b"").is_err());
        assert!(parse_atn_bytes(b"8BPS\x00\x01\x00\x00\x00\x00").is_err());

        // Unsupported version 99
        let mut bad_ver = Vec::new();
        bad_ver.extend_from_slice(&99u32.to_be_bytes());
        bad_ver.extend_from_slice(&[0u8; 16]);
        assert!(matches!(
            parse_atn_bytes(&bad_ver),
            Err(FormatError::Unsupported(_))
        ));
    }
}
