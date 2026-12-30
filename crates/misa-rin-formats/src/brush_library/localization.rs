use std::collections::BTreeMap;

use serde_json::Value;

use super::abr_convert::sanitize_file_id;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrushLocalizationTable {
    /// `key -> (normalized_locale -> value)`
    pub entries: BTreeMap<String, BTreeMap<String, String>>,
}

impl BrushLocalizationTable {
    pub fn has_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn resolve(&self, key: &str, locale_tag: &str) -> Option<&str> {
        let values = self.entries.get(key)?;
        if values.is_empty() {
            return None;
        }
        let normalized = normalize_locale(locale_tag);
        let mut candidates = Vec::new();
        if !normalized.is_empty() {
            candidates.push(normalized.clone());
            match normalized.as_str() {
                "zh_hans" | "zh_cn" | "zh_sg" => {
                    candidates.push("zh_hans".to_string());
                    candidates.push("zh_cn".to_string());
                    candidates.push("zh".to_string());
                }
                "zh_hant" | "zh_tw" | "zh_hk" | "zh_mo" => {
                    candidates.push("zh_hant".to_string());
                    candidates.push("zh_tw".to_string());
                    candidates.push("zh_hk".to_string());
                    candidates.push("zh".to_string());
                }
                _ => {
                    if let Some(split) = normalized.find('_') {
                        if split > 0 {
                            candidates.push(normalized[..split].to_string());
                        }
                    }
                }
            }
        }
        candidates.push("default".to_string());
        candidates.push("*".to_string());

        for candidate in &candidates {
            if let Some(val) = values.get(candidate) {
                if !val.is_empty() {
                    return Some(val.as_str());
                }
            }
        }
        values.values().next().map(String::as_str)
    }

    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let mut entries: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            let mut parts: Vec<&str> = line.split('|').collect();
            if parts.len() < 3 {
                parts = line.split('\t').collect();
            }
            if parts.len() < 3 {
                continue;
            }
            let key = parts[0].trim();
            let locale = parts[1].trim();
            let value = parts[2..].join("|");
            let value = value.trim();
            if key.is_empty() || locale.is_empty() || value.is_empty() {
                continue;
            }
            entries
                .entry(key.to_string())
                .or_default()
                .insert(normalize_locale(locale), value.to_string());
        }
        Self { entries }
    }

    pub fn encode(&self) -> String {
        let mut lines = Vec::new();
        for (key, locales) in &self.entries {
            for (locale, value) in locales {
                if !value.is_empty() {
                    lines.push(format!("{key}|{locale}|{value}"));
                }
            }
        }
        lines.join("\n")
    }
}

pub(super) fn normalize_locale(raw: &str) -> String {
    raw.replace('-', "_").trim().to_ascii_lowercase()
}

pub fn canonical_ui_locale(locale_tag: &str) -> &'static str {
    let norm = normalize_locale(locale_tag);
    if norm.starts_with("zh_hant")
        || norm.starts_with("zh_tw")
        || norm.starts_with("zh_hk")
        || norm.starts_with("zh_mo")
    {
        "zh-Hant"
    } else if norm.starts_with("zh") {
        "zh-Hans"
    } else if norm.starts_with("ja") {
        "ja"
    } else if norm.starts_with("ko") {
        "ko"
    } else if norm.starts_with("en") {
        "en"
    } else {
        "zh-Hans"
    }
}

fn strip_brush_extension(mut s: String) -> String {
    loop {
        let lower = s.to_ascii_lowercase();
        let mut stripped = false;
        for ext in [".kpp", ".myb", ".mrb", ".abr"] {
            if lower.ends_with(ext) && s.len() > ext.len() {
                s.truncate(s.len() - ext.len());
                s = s.trim().to_string();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    s
}

fn strip_krita_sort_prefix(s: &str) -> &str {
    // 1. Standard Krita sorting prefix: `a)_`, `j)_`, `m)_`, `01)_`, `1)_`, `a) `, `01) `, etc.
    if let Some(paren_idx) = s.find(')') {
        if (1..=3).contains(&paren_idx) && s[..paren_idx].bytes().all(|b| b.is_ascii_alphanumeric())
        {
            let rest = &s[paren_idx + 1..];
            if rest.starts_with('_') || rest.starts_with(' ') || rest.starts_with('-') {
                let after =
                    rest.trim_start_matches(|c: char| c == '_' || c.is_whitespace() || c == '-');
                if !after.is_empty() {
                    return after;
                }
            }
        }
    }

    // 2. Sanitized Krita sorting prefix where `)_` became `__`: e.g. `a__`, `j__`, `1__`, `01__`.
    if let Some(dbl_idx) = s.find("__") {
        let prefix = &s[..dbl_idx];
        let is_single_alpha = prefix.len() == 1 && prefix.bytes().all(|b| b.is_ascii_alphabetic());
        let is_short_digits =
            (1..=2).contains(&prefix.len()) && prefix.bytes().all(|b| b.is_ascii_digit());
        if is_single_alpha || is_short_digits {
            let after = s[dbl_idx + 2..].trim_start_matches('_');
            if !after.is_empty() {
                return after;
            }
        }
    }

    s
}

fn strip_mypaint_suffix(mut s: String) -> String {
    const SUFFIXES: &[&str] = &[
        "_(mypaint)",
        " (mypaint)",
        "-(mypaint)",
        "(mypaint)",
        "__mypaint_",
        "_mypaint_",
        "__mypaint",
        "_mypaint",
    ];
    loop {
        let lower = s.to_ascii_lowercase();
        let mut matched = false;
        for suffix in SUFFIXES {
            if lower.ends_with(suffix) && s.len() > suffix.len() {
                let candidate = s[..s.len() - suffix.len()]
                    .trim_end_matches(|c: char| c == '_' || c.is_whitespace());
                if !candidate.is_empty() {
                    s = candidate.to_string();
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            break;
        }
    }
    s
}

fn normalize_brush_token(token: &str) -> String {
    if token.contains('-') {
        return token
            .split('-')
            .map(normalize_brush_word)
            .collect::<Vec<_>>()
            .join("-");
    }
    normalize_brush_word(token)
}

fn normalize_brush_word(word: &str) -> String {
    if word.eq_ignore_ascii_case("waterc") {
        "Watercolor".to_string()
    } else if word.eq_ignore_ascii_case("fx") {
        "FX".to_string()
    } else if word.eq_ignore_ascii_case("rgba") {
        "RGBA".to_string()
    } else {
        word.to_string()
    }
}

/// 清洗外部导入笔刷（Krita `.kpp` / MyPaint `.myb` / `.mrb` / `.abr`）的原始名称，
/// 去除排序前缀、MyPaint 尾缀、扩展名，规整下划线与空格，并规范化常见缩写。
pub fn clean_imported_brush_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return raw.to_string();
    }

    let no_ext = strip_brush_extension(trimmed.to_string());
    let no_prefix = strip_krita_sort_prefix(&no_ext).to_string();
    let no_suffix = strip_mypaint_suffix(no_prefix);

    let replaced = no_suffix.replace('_', " ");
    let words: Vec<String> = replaced
        .split_whitespace()
        .map(normalize_brush_token)
        .collect();
    let cleaned = words.join(" ");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        raw.to_string()
    } else {
        cleaned.to_string()
    }
}

pub(super) fn looks_like_raw_imported_brush_name(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".kpp")
        || lower.ends_with(".myb")
        || lower.ends_with(".mrb")
        || lower.ends_with(".abr")
    {
        return true;
    }
    if lower.contains("_(mypaint)")
        || lower.contains(" (mypaint)")
        || lower.contains("(mypaint)")
        || lower.contains("__mypaint")
        || lower.contains("waterc_")
        || trimmed.contains(")_")
        || trimmed.contains("__")
    {
        return true;
    }
    if let Some(paren_idx) = trimmed.find(')') {
        if (1..=3).contains(&paren_idx)
            && trimmed[..paren_idx]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric())
        {
            let rest = &trimmed[paren_idx + 1..];
            if rest.starts_with('_') || rest.starts_with(' ') || rest.starts_with('-') {
                return true;
            }
        }
    }
    false
}

/// 笔刷包级 5 语本地化词表（`brush_lang.json`），支持多级键规范化匹配。
#[derive(Clone, Debug, Default)]
pub struct PackBrushLocalizationTable {
    /// key: raw name or brush id -> canonical locale ("zh-Hans"|"zh-Hant"|"en"|"ja"|"ko") -> localized display name
    entries: BTreeMap<String, BTreeMap<String, String>>,
    /// Normalized alias keys (lowercase raw, sanitized file id, cleaned name) -> primary key in `entries`
    alias_index: BTreeMap<String, String>,
}

impl PackBrushLocalizationTable {
    /// 解析笔刷包 `brush_lang.json` 字节流：
    /// `{ "schema_version": 1, "brushes": { "<raw_key>": { "zh-Hans": "...", ... } } }`
    pub fn from_json_bytes(bytes: &[u8]) -> std::result::Result<Self, String> {
        let trimmed_bytes = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            &bytes[3..]
        } else {
            bytes
        };
        let root: Value = serde_json::from_slice(trimmed_bytes)
            .map_err(|e| format!("解析 brush_lang.json 失败: {e}"))?;
        let obj = root
            .as_object()
            .ok_or_else(|| "brush_lang.json 根节点必须为 JSON 对象".to_string())?;
        let brushes = obj
            .get("brushes")
            .and_then(Value::as_object)
            .ok_or_else(|| "brush_lang.json 缺少 brushes 对象".to_string())?;

        let mut table = Self::default();
        for (raw_key, val) in brushes {
            let key = raw_key.trim();
            if key.is_empty() {
                continue;
            }
            let Some(loc_obj) = val.as_object() else {
                continue;
            };
            let mut loc_map: BTreeMap<String, String> = BTreeMap::new();
            for (loc_raw, name_val) in loc_obj {
                let Some(name_str) = name_val.as_str().map(str::trim).filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let canon_loc = canonical_ui_locale(loc_raw).to_string();
                loc_map.insert(canon_loc, name_str.to_string());
            }
            if !loc_map.is_empty() {
                table.insert_entry(key, loc_map);
            }
        }
        Ok(table)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    fn insert_entry(&mut self, raw_key: &str, locales: BTreeMap<String, String>) {
        let primary = raw_key.trim().to_string();
        if primary.is_empty() {
            return;
        }
        self.entries.insert(primary.clone(), locales);

        // Build multi-level lookup aliases: raw lowercase, sanitized id, cleaned name, cleaned sanitized id.
        let mut aliases = Vec::with_capacity(6);
        aliases.push(primary.to_ascii_lowercase());
        let sanitized = sanitize_file_id(&primary, "");
        if !sanitized.is_empty() {
            aliases.push(sanitized.clone());
            aliases.push(sanitized.to_ascii_lowercase());
        }
        let cleaned = clean_imported_brush_name(&primary);
        if !cleaned.is_empty() {
            aliases.push(cleaned.clone());
            aliases.push(cleaned.to_ascii_lowercase());
            let cleaned_sanitized = sanitize_file_id(&cleaned, "");
            if !cleaned_sanitized.is_empty() {
                aliases.push(cleaned_sanitized.to_ascii_lowercase());
            }
        }
        for alias in aliases {
            if !alias.is_empty() && alias != primary {
                self.alias_index
                    .entry(alias)
                    .or_insert_with(|| primary.clone());
            }
        }
    }

    fn lookup_locales(&self, query: &str) -> Option<&BTreeMap<String, String>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(v) = self.entries.get(trimmed) {
            return Some(v);
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(primary) = self.alias_index.get(&lower) {
            if let Some(v) = self.entries.get(primary) {
                return Some(v);
            }
        }
        let sanitized = sanitize_file_id(trimmed, "");
        if !sanitized.is_empty() {
            if let Some(v) = self.entries.get(&sanitized) {
                return Some(v);
            }
            if let Some(primary) = self
                .alias_index
                .get(&sanitized)
                .or_else(|| self.alias_index.get(&sanitized.to_ascii_lowercase()))
            {
                if let Some(v) = self.entries.get(primary) {
                    return Some(v);
                }
            }
        }
        let cleaned = clean_imported_brush_name(trimmed);
        if !cleaned.is_empty() {
            if let Some(v) = self.entries.get(&cleaned) {
                return Some(v);
            }
            if let Some(primary) = self
                .alias_index
                .get(&cleaned)
                .or_else(|| self.alias_index.get(&cleaned.to_ascii_lowercase()))
            {
                if let Some(v) = self.entries.get(primary) {
                    return Some(v);
                }
            }
            let cleaned_sanitized = sanitize_file_id(&cleaned, "").to_ascii_lowercase();
            if let Some(primary) = self.alias_index.get(&cleaned_sanitized) {
                if let Some(v) = self.entries.get(primary) {
                    return Some(v);
                }
            }
        }
        None
    }

    pub fn resolve(&self, key: &str, locale_tag: &str) -> Option<&str> {
        let values = self.lookup_locales(key)?;
        if values.is_empty() {
            return None;
        }
        let loc = canonical_ui_locale(locale_tag);
        let fallback_chain: &[&str] = match loc {
            "zh-Hant" => &["zh-Hant", "zh-Hans", "en"],
            "zh-Hans" => &["zh-Hans", "en"],
            "ja" => &["ja", "en"],
            "ko" => &["ko", "en"],
            _ => &["en"],
        };
        for cand in fallback_chain {
            if let Some(val) = values.get(*cand) {
                let t = val.trim();
                if !t.is_empty() {
                    return Some(t);
                }
            }
        }
        values
            .values()
            .map(String::as_str)
            .map(str::trim)
            .find(|s| !s.is_empty())
    }
}

pub(super) fn is_builtin_default_name(preset_id: &str, name: &str) -> bool {
    if name == preset_id {
        return true;
    }
    for loc in ["zh-Hans", "zh-Hant", "en", "ja", "ko"] {
        if builtin_brush_display_name(preset_id, loc) == Some(name) {
            return true;
        }
    }
    false
}

/// 内置默认笔刷的 5 语言本地化名称兜底映射（与原版 MisaRin `.mrb` + ARB 一致）。
pub fn builtin_brush_display_name(preset_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = canonical_ui_locale(locale_tag);
    match preset_id {
        "pencil" => Some(match loc {
            "zh-Hant" => "鉛筆",
            "en" => "Pencil",
            "ja" => "鉛筆",
            "ko" => "연필",
            _ => "铅笔",
        }),
        "cel" => Some(match loc {
            "zh-Hant" => "賽璐璐畫筆",
            "en" => "Cel Brush",
            "ja" => "セル画ブラシ",
            "ko" => "셀화 브러시",
            _ => "赛璐璐画笔",
        }),
        "pen" => Some(match loc {
            "zh-Hant" => "鋼筆",
            "en" => "Pen",
            "ja" => "ペン",
            "ko" => "펜",
            _ => "钢笔",
        }),
        "sumi_e" => Some(match loc {
            "zh-Hant" => "毛筆",
            "en" => "Sumi-e",
            "ja" => "墨絵",
            "ko" => "수묵화",
            _ => "毛笔",
        }),
        "chalk" => Some(match loc {
            "zh-Hant" => "粉筆",
            "en" => "Chalk",
            "ja" => "チョーク",
            "ko" => "분필",
            _ => "粉笔",
        }),
        "screentone" => Some(match loc {
            "zh-Hant" => "網點筆",
            "en" => "Screentone",
            "ja" => "スクリーントーン",
            "ko" => "스크린톤",
            _ => "网点笔",
        }),
        "pixel" => Some(match loc {
            "zh-Hant" => "像素筆",
            "en" => "Pixel",
            "ja" => "ピクセル",
            "ko" => "픽셀",
            _ => "像素笔",
        }),
        "triangle" => Some(match loc {
            "zh-Hant" => "枯墨",
            "en" => "Dry Ink",
            "ja" => "枯墨",
            "ko" => "드라이 잉크",
            _ => "枯墨",
        }),
        "square" => Some(match loc {
            "zh-Hant" => "炭筆",
            "en" => "Charcoal",
            "ja" => "木炭",
            "ko" => "차콜",
            _ => "炭笔",
        }),
        "star" => Some(match loc {
            "zh-Hant" => "星星筆",
            "en" => "Star Brush",
            "ja" => "星形ブラシ",
            "ko" => "별 브러시",
            _ => "星星笔",
        }),
        "foam" => Some(match loc {
            "zh-Hant" => "泡沫筆",
            "en" => "Foam",
            "ja" => "泡ブラシ",
            "ko" => "거품 브러시",
            _ => "泡沫笔",
        }),
        _ => None,
    }
}

/// 内置 4 种基础笔尖形状的 5 语言本地化名称映射。
pub fn builtin_shape_display_name(shape_id: &str, locale_tag: &str) -> Option<&'static str> {
    let loc = canonical_ui_locale(locale_tag);
    match shape_id {
        "circle" => Some(match loc {
            "zh-Hant" => "圓形",
            "en" => "Circle",
            "ja" => "円",
            "ko" => "원",
            _ => "圆形",
        }),
        "triangle" => Some(match loc {
            "zh-Hant" => "三角形",
            "en" => "Triangle",
            "ja" => "三角形",
            "ko" => "삼각형",
            _ => "三角形",
        }),
        "square" => Some(match loc {
            "zh-Hant" => "正方形",
            "en" => "Square",
            "ja" => "正方形",
            "ko" => "정사각형",
            _ => "正方形",
        }),
        "star" => Some(match loc {
            "zh-Hant" => "五角星",
            "en" => "Star",
            "ja" => "五芒星",
            "ko" => "오각별",
            _ => "五角星",
        }),
        _ => None,
    }
}
