use serde_json::{Map, Value, json};

use crate::{FormatError, Result};

use super::reader::{AtnReader, MAX_DESCRIPTOR_DEPTH, MAX_PREALLOC, fourcc_to_string};

/// 解析后的 Photoshop Descriptor 对象。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AtnDescriptor {
    pub(super) name: String,
    pub(super) class_id: String,
    pub(super) items: Vec<(String, AtnValue)>,
}

/// 解析后的 Photoshop Reference (`obj `) 项。
#[derive(Debug, Clone, PartialEq)]
pub(super) enum AtnRefItem {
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
pub(super) enum AtnValue {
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
    pub(super) fn get(&self, key: &str) -> Option<&AtnValue> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub(super) fn get_f64(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            AtnValue::Double(v) => Some(*v),
            AtnValue::UnitFloat { value, .. } => Some(*value),
            AtnValue::Long(v) => Some(*v as f64),
            AtnValue::Comp(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub(super) fn get_unit_float(&self, key: &str) -> Option<(&str, f64)> {
        match self.get(key)? {
            AtnValue::UnitFloat { unit, value } => Some((unit.as_str(), *value)),
            AtnValue::Double(v) => Some(("#Nne", *v)),
            AtnValue::Long(v) => Some(("#Nne", *v as f64)),
            AtnValue::Comp(v) => Some(("#Nne", *v as f64)),
            _ => None,
        }
    }

    pub(super) fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            AtnValue::Bool(b) => Some(*b),
            AtnValue::Long(v) => Some(*v != 0),
            _ => None,
        }
    }

    pub(super) fn get_text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            AtnValue::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub(super) fn get_enum(&self, key: &str) -> Option<(&str, &str)> {
        match self.get(key)? {
            AtnValue::Enum { type_id, value } => Some((type_id.as_str(), value.as_str())),
            _ => None,
        }
    }

    pub(super) fn get_descriptor(&self, key: &str) -> Option<&AtnDescriptor> {
        match self.get(key)? {
            AtnValue::Descriptor(d) => Some(d),
            _ => None,
        }
    }

    pub(super) fn get_list(&self, key: &str) -> Option<&[AtnValue]> {
        match self.get(key)? {
            AtnValue::List(list) => Some(list.as_slice()),
            _ => None,
        }
    }

    pub(super) fn get_reference(&self, key: &str) -> Option<&[AtnRefItem]> {
        match self.get(key)? {
            AtnValue::Reference(refs) => Some(refs.as_slice()),
            _ => None,
        }
    }

    pub(super) fn to_json(&self) -> Value {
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

    pub(super) fn to_detail_lines(&self, prefix: &str, out: &mut Vec<String>, limit: usize) {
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
    pub(super) fn to_json(&self) -> Value {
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

    pub(super) fn format_brief(&self) -> String {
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
    pub(super) fn to_json(&self) -> Value {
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

    pub(super) fn format_brief(&self) -> String {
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

pub(super) fn format_number(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}")
    }
}

pub(super) fn unit_suffix(unit: &str) -> &str {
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
pub(super) struct RawAtnItem {
    pub(super) expanded: bool,
    pub(super) enabled: bool,
    pub(super) with_dialog: bool,
    #[allow(dead_code)]
    pub(super) dialog_options: u8,
    pub(super) event_id: String,
    pub(super) display_name: String,
    pub(super) descriptor: Option<AtnDescriptor>,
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

pub(super) fn parse_action_item(reader: &mut AtnReader<'_>) -> Result<RawAtnItem> {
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

