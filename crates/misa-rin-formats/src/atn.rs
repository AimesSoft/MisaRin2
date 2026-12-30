//! Photoshop `.atn`（Actions File Format v16）大端二进制解析器与 MisaRin2 语义映射器。
//!
//! 完整支持 Photoshop `.atn` 动作集头、动作元数据（快捷键、颜色标签、展开状态）、
//! 动作项（`TEXT` / `long` 事件 ID）以及嵌套 Descriptor（`Objc`/`GlbO`/`VlLs`/`doub`/`UntF`/
//! `TEXT`/`enum`/`long`/`comp`/`bool`/`type`/`GlbC`/`alis`/`tdta`/`Pth `/`obj `/`ObAr`）。
//! 无法直接映射的罕见 Photoshop 事件会自动降级保留为 [`ActionStepKind::UnsupportedImported`]，
//! 并展开原始参数键值到 `detail_lines` 与 `raw_params`，绝不静默丢弃或崩溃。

mod descriptor;
mod mapping;
mod reader;
mod select_set;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;

use crate::actions::{ActionDef, ActionLabelColor, ActionSet};
use crate::{FormatError, Result};

use descriptor::parse_action_item;
use mapping::map_atn_item_to_step;
use reader::{AtnReader, MAX_PREALLOC};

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
