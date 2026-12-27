//! Grouping is a view of the flat palette. Keep source indices, duplicate colors
//! and the order of first appearance, including after a language change.

use std::collections::{HashMap, HashSet};

use misa_rin_formats::palette::{
    PackPaletteLocalizationTable, PaletteColor, PaletteGrouping, encode_json_palette_with_groups,
};
use misa_rin_protocol::misarin::{
    PaletteCardInfo, PaletteCategoryInfo, PaletteGroupInfo, PaletteSwatchInfo,
};

use crate::i18n::Locale;

const TONES: [&str; 3] = ["light", "midtone", "shadow"];

fn tone_label(tone: &str, loc: Locale) -> &str {
    match tone {
        "light" => loc.pick("亮部", "亮部", "Light", "明部", "밝은색"),
        "midtone" => loc.pick("中间色", "中間色", "Midtone", "中間色", "중간색"),
        "shadow" => loc.pick("暗部", "暗部", "Shadow", "暗部", "어두운색"),
        _ => tone,
    }
}

pub fn tone_options(locale: &str) -> Vec<PaletteCategoryInfo> {
    let loc = Locale::from_tag(locale);
    std::iter::once(PaletteCategoryInfo {
        id: String::new(),
        name: loc
            .pick("未指定", "未指定", "None", "指定なし", "지정 안 함")
            .into(),
    })
    .chain(TONES.map(|tone| PaletteCategoryInfo {
        id: tone.into(),
        name: tone_label(tone, loc).into(),
    }))
    .collect()
}

pub fn apply(card: &mut PaletteCardInfo, groupings: &[PaletteGrouping]) {
    for (swatch, meta) in card.swatches.iter_mut().zip(groupings) {
        swatch.category.clone_from(&meta.category);
        swatch.group.clone_from(&meta.group);
        swatch.tone.clone_from(&meta.tone);
    }
}

pub fn encode_json(card: &PaletteCardInfo, name: &str) -> misa_rin_formats::Result<Vec<u8>> {
    if card.swatches.is_empty() {
        return Err(misa_rin_formats::FormatError::InvalidData(
            "调色盘没有可导出的颜色。".into(),
        ));
    }
    let entries: Vec<_> = card
        .swatches
        .iter()
        .map(|s| {
            (
                PaletteColor::from_argb32(s.argb as u32),
                s.name.as_str(),
                PaletteGrouping {
                    category: s.category.clone(),
                    group: s.group.clone(),
                    tone: s.tone.clone(),
                },
            )
        })
        .collect();
    encode_json_palette_with_groups(name, &entries)
}

pub fn category_id(category: &str) -> String {
    // Empty selection means 'first category'. The uncategorized tab needs its own key.
    format!("category:{category}")
}

fn tooltip(s: &PaletteSwatchInfo) -> String {
    let mut parts = Vec::with_capacity(5);
    for value in [&s.category, &s.group, &s.tone_label] {
        if !value.is_empty()
            && !parts.contains(&value.as_str())
            && !s.name.split(" · ").any(|part| part == value)
        {
            parts.push(value.as_str());
        }
    }
    if !s.name.is_empty() {
        parts.push(&s.name);
    }
    parts.push(&s.hex);
    parts.join(" · ")
}

/// Populate only the visible sets. Raw keys drive grouping so translations with
/// the same display text cannot merge separate sets or change the selection.
pub fn populate(
    source: &PaletteCardInfo,
    card: &mut PaletteCardInfo,
    table: Option<&PackPaletteLocalizationTable>,
    sub_key: &str,
    locale: &str,
) {
    let loc = Locale::from_tag(locale);
    let mut seen = HashSet::new();
    let mut categories = Vec::new();
    for (raw, s) in source.swatches.iter().zip(&mut card.swatches) {
        if let Some(table) = table {
            if let Some(name) =
                table.localized_swatch_name(sub_key, s.index as usize, &s.hex, locale)
            {
                s.name = name.into();
            }
            if let Some(category) = table.localized_category(sub_key, &raw.category, locale) {
                s.category = category.into();
            }
            if let Some(group) = table.localized_group(sub_key, &raw.group, locale) {
                s.group = group.into();
            }
        }
        s.tone_label = tone_label(&raw.tone, loc).into();
        card.has_groups |= !s.category.is_empty() || !s.group.is_empty() || !s.tone.is_empty();
        if seen.insert(raw.category.as_str()) {
            categories.push(PaletteCategoryInfo {
                id: category_id(&raw.category),
                name: if raw.category.is_empty() {
                    loc.pick("未分类", "未分類", "Uncategorized", "未分類", "미분류")
                        .into()
                } else {
                    s.category.clone()
                },
            });
        }
        s.tooltip = tooltip(s);
        if source
            .editing_swatch
            .as_ref()
            .is_some_and(|edit| edit.id == raw.id)
        {
            card.editing_swatch = Some(s.clone());
        }
    }
    if !card.has_groups {
        return;
    }
    if !categories.iter().any(|c| c.id == card.selected_category) {
        card.selected_category.clone_from(&categories[0].id);
    }
    // Legacy files often have only group names. No need for a lone
    // "Uncategorized" tab above the group headings in that case.
    if categories.len() > 1 || !source.swatches[0].category.is_empty() {
        card.categories = categories;
    }
    let mut by_name = HashMap::new();
    for (raw, s) in source.swatches.iter().zip(&card.swatches) {
        if card.selected_category.strip_prefix("category:") != Some(raw.category.as_str()) {
            continue;
        }
        let idx = *by_name.entry(raw.group.as_str()).or_insert_with(|| {
            let idx = card.groups.len();
            card.groups.push(PaletteGroupInfo {
                id: raw.id.clone(),
                name: s.group.clone(),
                swatches: Vec::new(),
            });
            idx
        });
        card.groups[idx].swatches.push(s.clone());
    }
    for group in &mut card.groups {
        group.swatches.sort_by_key(|s| {
            TONES
                .iter()
                .position(|tone| *tone == s.tone)
                .unwrap_or(TONES.len())
        });
    }
    card.show_tone_header = card
        .groups
        .iter()
        .all(|group| group.swatches.iter().map(|s| s.tone.as_str()).eq(TONES));
}
