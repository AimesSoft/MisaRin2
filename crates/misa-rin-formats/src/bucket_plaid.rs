//! 通用油漆桶格纹/纹理插件预设数据结构与用户自定义预设原子持久化。
//!
//! - 插件包清单文件：`bucket_textures.json`（[`BucketTexturesFile`]）
//! - 用户自定义预设文件：`<user_data_dir>/bucket_plaid_custom_presets.json`

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{FormatError, Result};

/// 用户自定义格纹预设文件名（存放于 `<user_data_dir>` 下）。
pub const BUCKET_PLAID_CUSTOM_PRESETS_FILE_NAME: &str = "bucket_plaid_custom_presets.json";
/// `bucket_textures.json` 当前 schema 版本。
pub const BUCKET_PLAID_SCHEMA_VERSION: u32 = 1;

pub const BUCKET_PLAID_MIN_TILE_SIZE: f32 = 16.0;
pub const BUCKET_PLAID_MAX_TILE_SIZE: f32 = 512.0;
pub const BUCKET_PLAID_DEFAULT_TILE_SIZE: f32 = 96.0;

pub const BUCKET_PLAID_MIN_ANGLE_DEG: f32 = -180.0;
pub const BUCKET_PLAID_MAX_ANGLE_DEG: f32 = 180.0;
pub const BUCKET_PLAID_DEFAULT_ANGLE_DEG: f32 = 0.0;

pub const BUCKET_PLAID_MAX_BANDS: usize = 128;

const DEFAULT_BASE_COLOR: u32 = 0xFF8B_1E2D;
const DEFAULT_PRIMARY_COLOR: u32 = 0xFF1F_2A44;
const DEFAULT_SECONDARY_COLOR: u32 = 0xFF2B_5B3F;
const DEFAULT_ACCENT_COLOR: u32 = 0xFFF2_D16B;

/// 格纹条带编织方向（经纱 / 纬纱 / 双向）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaidBandAxisSpec {
    #[default]
    #[serde(alias = "Both")]
    Both,
    #[serde(alias = "Warp")]
    Warp,
    #[serde(alias = "Weft")]
    Weft,
}

/// 格纹条带使用的配色槽位角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaidBandRoleSpec {
    #[default]
    #[serde(alias = "Primary")]
    Primary,
    #[serde(alias = "Secondary")]
    Secondary,
    #[serde(alias = "Accent")]
    Accent,
}

/// 格纹着色模式规格（用于插件配置、预设渲染和跨模块数据交换）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaidColorModeSpec {
    #[default]
    #[serde(alias = "PresetFull")]
    PresetFull,
    #[serde(alias = "TransparentOverlay")]
    TransparentOverlay,
    #[serde(alias = "ForegroundDerived")]
    ForegroundDerived,
}

/// 单条格纹织纹条带定义（归一化到单周期 `[0.0, 1.0)`）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaidBandSpec {
    pub center: f32,
    pub width: f32,
    pub role: PlaidBandRoleSpec,
    pub opacity: f32,
    pub axis: PlaidBandAxisSpec,
}

impl Default for PlaidBandSpec {
    fn default() -> Self {
        Self {
            center: 0.5,
            width: 0.1,
            role: PlaidBandRoleSpec::Primary,
            opacity: 1.0,
            axis: PlaidBandAxisSpec::Both,
        }
    }
}

impl PlaidBandSpec {
    /// 将条带位置、宽度与不透明度裁剪到合法范围。
    pub fn sanitize(&mut self) {
        self.center = if self.center.is_finite() {
            let wrapped = self.center.rem_euclid(1.0);
            if wrapped >= 1.0 { 0.0 } else { wrapped }
        } else {
            0.0
        };
        self.width = if self.width.is_finite() {
            self.width.clamp(0.001, 1.0)
        } else {
            0.05
        };
        self.opacity = if self.opacity.is_finite() {
            self.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
    }
}

/// 单个油漆桶格纹预设（来自插件 `bucket_textures.json` 或用户自定义保存）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BucketPlaidPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub i18n_names: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub is_custom: bool,
    #[serde(default)]
    pub structure_id: String,
    #[serde(with = "hex_or_u32_color", default = "default_base_color")]
    pub base_color: u32,
    #[serde(with = "hex_or_u32_color", default = "default_primary_color")]
    pub primary_color: u32,
    #[serde(with = "hex_or_u32_color", default = "default_secondary_color")]
    pub secondary_color: u32,
    #[serde(with = "hex_or_u32_color", default = "default_accent_color")]
    pub accent_color: u32,
    #[serde(default = "default_tile_size")]
    pub default_tile_size: f32,
    #[serde(default = "default_angle_deg")]
    pub default_angle_deg: f32,
    #[serde(default = "default_twill")]
    pub default_twill: bool,
    #[serde(default)]
    pub bands: Vec<PlaidBandSpec>,
}

impl Default for BucketPlaidPreset {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            i18n_names: HashMap::new(),
            plugin_id: None,
            is_custom: false,
            structure_id: String::new(),
            base_color: DEFAULT_BASE_COLOR,
            primary_color: DEFAULT_PRIMARY_COLOR,
            secondary_color: DEFAULT_SECONDARY_COLOR,
            accent_color: DEFAULT_ACCENT_COLOR,
            default_tile_size: BUCKET_PLAID_DEFAULT_TILE_SIZE,
            default_angle_deg: BUCKET_PLAID_DEFAULT_ANGLE_DEG,
            default_twill: true,
            bands: Vec::new(),
        }
    }
}

impl BucketPlaidPreset {
    /// 规范化字段并裁剪数值至安全范围。
    pub fn sanitize(&mut self) {
        self.id = self.id.trim().to_string();
        self.name = self.name.trim().to_string();
        if self.name.is_empty() && !self.id.is_empty() {
            self.name = self.id.clone();
        }
        self.structure_id = self.structure_id.trim().to_string();
        if let Some(plugin_id) = self.plugin_id.take() {
            let trimmed = plugin_id.trim().to_string();
            if !trimmed.is_empty() {
                self.plugin_id = Some(trimmed);
            }
        }
        self.i18n_names = self
            .i18n_names
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim();
                let val = v.trim();
                if key.is_empty() || val.is_empty() {
                    None
                } else {
                    Some((key.to_string(), val.to_string()))
                }
            })
            .collect();
        self.default_tile_size = if self.default_tile_size.is_finite() {
            self.default_tile_size
                .clamp(BUCKET_PLAID_MIN_TILE_SIZE, BUCKET_PLAID_MAX_TILE_SIZE)
        } else {
            BUCKET_PLAID_DEFAULT_TILE_SIZE
        };
        self.default_angle_deg = if self.default_angle_deg.is_finite() {
            let clamped = self
                .default_angle_deg
                .clamp(BUCKET_PLAID_MIN_ANGLE_DEG, BUCKET_PLAID_MAX_ANGLE_DEG);
            if clamped == 0.0 { 0.0 } else { clamped }
        } else {
            BUCKET_PLAID_DEFAULT_ANGLE_DEG
        };
        if self.bands.len() > BUCKET_PLAID_MAX_BANDS {
            self.bands.truncate(BUCKET_PLAID_MAX_BANDS);
        }
        for band in &mut self.bands {
            band.sanitize();
        }
    }

    /// 按语言标签查找本地化名称，找不到时回退到 `name`。
    pub fn localized_name(&self, locale: &str) -> &str {
        let normalized = locale.trim();
        if !normalized.is_empty() {
            if let Some(name) = self.i18n_names.get(normalized) {
                return name.as_str();
            }
            let alt_dash = normalized.replace('_', "-");
            if let Some(name) = self.i18n_names.get(&alt_dash) {
                return name.as_str();
            }
            let lower = alt_dash.to_ascii_lowercase();
            for (k, v) in &self.i18n_names {
                if k.replace('_', "-").to_ascii_lowercase() == lower {
                    return v.as_str();
                }
            }
            if let Some((lang, _)) = lower.split_once('-') {
                for (k, v) in &self.i18n_names {
                    let k_lower = k.replace('_', "-").to_ascii_lowercase();
                    if k_lower == lang || k_lower.starts_with(&format!("{lang}-")) {
                        return v.as_str();
                    }
                }
            }
        }
        self.name.as_str()
    }
}

/// 插件 `bucket_textures.json` 与用户自定义预设文件的根结构。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BucketTexturesFile {
    pub schema_version: u32,
    pub presets: Vec<BucketPlaidPreset>,
}

impl Default for BucketTexturesFile {
    fn default() -> Self {
        Self {
            schema_version: BUCKET_PLAID_SCHEMA_VERSION,
            presets: Vec::new(),
        }
    }
}

impl BucketTexturesFile {
    /// 校验并清理所有预设条目（过滤空 `id` 并按首次出现去重）。
    pub fn sanitize(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = BUCKET_PLAID_SCHEMA_VERSION;
        }
        let mut seen = HashSet::new();
        let mut cleaned = Vec::with_capacity(self.presets.len());
        for mut preset in self.presets.drain(..) {
            preset.sanitize();
            if preset.id.is_empty() {
                continue;
            }
            if seen.insert(preset.id.clone()) {
                cleaned.push(preset);
            }
        }
        self.presets = cleaned;
    }

    /// 从 JSON 字符串解析并自动 `sanitize()`。
    pub fn from_json_str(raw: &str) -> Result<Self> {
        let mut parsed: Self = serde_json::from_str(raw)?;
        parsed.sanitize();
        Ok(parsed)
    }

    /// 从文件读取并解析 `bucket_textures.json`。
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let raw = fs::read_to_string(path.as_ref())?;
        Self::from_json_str(&raw)
    }
}

/// 返回用户自定义格纹预设文件路径 `<user_data_dir>/bucket_plaid_custom_presets.json`。
pub fn custom_plaid_presets_path(user_data_dir: impl AsRef<Path>) -> PathBuf {
    user_data_dir
        .as_ref()
        .join(BUCKET_PLAID_CUSTOM_PRESETS_FILE_NAME)
}

/// 从 `<user_data_dir>/bucket_plaid_custom_presets.json` 读取用户自定义格纹预设。
///
/// 文件不存在时返回空列表；解析结果会自动标记 `is_custom = true`、`plugin_id = None` 并执行 `sanitize()`。
pub fn load_custom_plaid_presets(user_data_dir: impl AsRef<Path>) -> Result<Vec<BucketPlaidPreset>> {
    let path = custom_plaid_presets_path(user_data_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path)?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut file = match serde_json::from_str::<BucketTexturesFile>(&raw) {
        Ok(file) => file,
        Err(first_err) => match serde_json::from_str::<Vec<BucketPlaidPreset>>(&raw) {
            Ok(presets) => BucketTexturesFile {
                schema_version: BUCKET_PLAID_SCHEMA_VERSION,
                presets,
            },
            Err(_) => return Err(FormatError::Json(first_err)),
        },
    };
    for preset in &mut file.presets {
        preset.is_custom = true;
        preset.plugin_id = None;
    }
    file.sanitize();
    Ok(file.presets)
}

/// 原子写入用户自定义格纹预设至 `<user_data_dir>/bucket_plaid_custom_presets.json`。
pub fn save_custom_plaid_presets(
    user_data_dir: impl AsRef<Path>,
    presets: &[BucketPlaidPreset],
) -> Result<()> {
    let dir = user_data_dir.as_ref();
    if !dir.as_os_str().is_empty() {
        fs::create_dir_all(dir)?;
    }
    let mut file = BucketTexturesFile {
        schema_version: BUCKET_PLAID_SCHEMA_VERSION,
        presets: presets
            .iter()
            .cloned()
            .map(|mut preset| {
                preset.is_custom = true;
                preset.plugin_id = None;
                preset
            })
            .collect(),
    };
    file.sanitize();

    let payload = serde_json::to_string_pretty(&file)?;
    let target = custom_plaid_presets_path(dir);
    let tmp_name = format!(
        ".{}.{}.tmp",
        BUCKET_PLAID_CUSTOM_PRESETS_FILE_NAME,
        std::process::id()
    );
    let tmp_path = dir.join(tmp_name);

    {
        let mut handle = fs::File::create(&tmp_path)?;
        handle.write_all(payload.as_bytes())?;
        handle.sync_all()?;
    }

    if let Err(rename_err) = fs::rename(&tmp_path, &target) {
        // Windows 上目标文件已存在时 rename 可能失败，回退为移除目标后再重命名。
        if target.exists() {
            let _ = fs::remove_file(&target);
            if let Err(retry_err) = fs::rename(&tmp_path, &target) {
                let _ = fs::remove_file(&tmp_path);
                return Err(FormatError::Io(retry_err));
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(FormatError::Io(rename_err));
        }
    }
    Ok(())
}

/// 解析十六进制颜色字符串为 ARGB `u32`（`0xAARRGGBB`）。
///
/// 支持 `#RGB`、`RGB`、`#RRGGBB`、`RRGGBB`、`#AARRGGBB`、`AARRGGBB`、`0xRRGGBB`、`0xAARRGGBB`（大小写不敏感）。
pub fn parse_hex_argb(raw: &str) -> std::result::Result<u32, String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix('#')
        .or_else(|| trimmed.strip_prefix("0x"))
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);

    match hex.len() {
        3 => {
            let mut chars = hex.chars();
            let r = chars
                .next()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| format!("无效的十六进制颜色: {raw}"))?;
            let g = chars
                .next()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| format!("无效的十六进制颜色: {raw}"))?;
            let b = chars
                .next()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| format!("无效的十六进制颜色: {raw}"))?;
            Ok(0xFF00_0000 | ((r * 17) << 16) | ((g * 17) << 8) | (b * 17))
        }
        6 => {
            let rgb = u32::from_str_radix(hex, 16)
                .map_err(|_| format!("无效的十六进制颜色: {raw}"))?;
            Ok(0xFF00_0000 | (rgb & 0x00FF_FFFF))
        }
        8 => u32::from_str_radix(hex, 16).map_err(|_| format!("无效的十六进制颜色: {raw}")),
        _ => Err(format!(
            "无效的十六进制颜色长度（需要 3/6/8 位十六进制字符）: {raw}"
        )),
    }
}

/// 将 ARGB `u32` 格式化为 `"#RRGGBB"` 大写字符串。
pub fn format_hex_rgb(argb: u32) -> String {
    format!("#{:06X}", argb & 0x00FF_FFFF)
}

/// 将 ARGB `u32` 格式化为 `"#AARRGGBB"` 大写字符串。
pub fn format_hex_argb(argb: u32) -> String {
    format!("#{:08X}", argb)
}

fn default_base_color() -> u32 {
    DEFAULT_BASE_COLOR
}

fn default_primary_color() -> u32 {
    DEFAULT_PRIMARY_COLOR
}

fn default_secondary_color() -> u32 {
    DEFAULT_SECONDARY_COLOR
}

fn default_accent_color() -> u32 {
    DEFAULT_ACCENT_COLOR
}

fn default_tile_size() -> f32 {
    BUCKET_PLAID_DEFAULT_TILE_SIZE
}

fn default_angle_deg() -> f32 {
    BUCKET_PLAID_DEFAULT_ANGLE_DEG
}

fn default_twill() -> bool {
    true
}

mod hex_or_u32_color {
    use super::{format_hex_argb, format_hex_rgb, parse_hex_argb};
    use serde::{Deserializer, Serializer, de};
    use std::fmt;

    pub fn serialize<S>(value: &u32, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if (*value >> 24) == 0xFF {
            serializer.serialize_str(&format_hex_rgb(*value))
        } else {
            serializer.serialize_str(&format_hex_argb(*value))
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> std::result::Result<u32, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ColorVisitor;

        impl<'de> de::Visitor<'de> for ColorVisitor {
            type Value = u32;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("hex color string (#RRGGBB / #AARRGGBB) or u32 ARGB integer")
            }

            fn visit_u64<E>(self, value: u64) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                u32::try_from(value).map_err(|_| E::custom(format!("color u32 out of range: {value}")))
            }

            fn visit_i64<E>(self, value: i64) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                u32::try_from(value).map_err(|_| E::custom(format!("color u32 out of range: {value}")))
            }

            fn visit_str<E>(self, value: &str) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                parse_hex_argb(value).map_err(E::custom)
            }
        }

        deserializer.deserialize_any(ColorVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_color_parse_and_format_helpers() {
        assert_eq!(parse_hex_argb("#8B1E2D").unwrap(), 0xFF8B_1E2D);
        assert_eq!(parse_hex_argb("  #8b1e2d  ").unwrap(), 0xFF8B_1E2D);
        assert_eq!(parse_hex_argb("8B1E2D").unwrap(), 0xFF8B_1E2D);
        assert_eq!(parse_hex_argb("0x8B1E2D").unwrap(), 0xFF8B_1E2D);
        assert_eq!(parse_hex_argb("#808B1E2D").unwrap(), 0x808B_1E2D);
        assert_eq!(parse_hex_argb("0x808B1E2D").unwrap(), 0x808B_1E2D);
        assert_eq!(parse_hex_argb("#abc").unwrap(), 0xFFAA_BBCC);
        assert!(parse_hex_argb("").is_err());
        assert!(parse_hex_argb("#12345").is_err());
        assert!(parse_hex_argb("#GGGGGG").is_err());

        assert_eq!(format_hex_rgb(0xFF8B_1E2D), "#8B1E2D");
        assert_eq!(format_hex_rgb(0x808B_1E2D), "#8B1E2D");
        assert_eq!(format_hex_argb(0x808B_1E2D), "#808B1E2D");
    }

    #[test]
    fn bucket_textures_json_parses_hex_and_u32_colors_and_sanitizes() {
        let json = r##"{
            "schema_version": 1,
            "presets": [
                {
                    "id": "  royal_stewart  ",
                    "name": "Royal Stewart",
                    "i18n_names": {
                        "zh-Hans": "皇家斯图尔特",
                        "en": "Royal Stewart",
                        "": "ignored",
                        "ja": "  "
                    },
                    "structure_id": "tartan_classic",
                    "base_color": "#8B1E2D",
                    "primary_color": 4280232516,
                    "secondary_color": "#CC2B5B3F",
                    "accent_color": "#f2d16b",
                    "default_tile_size": 999.0,
                    "default_angle_deg": -240.0,
                    "bands": [
                        { "center": 1.25, "width": 0.0, "role": "primary", "opacity": 1.5, "axis": "both" },
                        { "center": -0.25, "width": 0.08, "role": "accent", "opacity": 0.75, "axis": "warp" }
                    ]
                },
                {
                    "id": "",
                    "name": "Invalid Empty Id"
                },
                {
                    "id": "royal_stewart",
                    "name": "Duplicate Should Be Dropped"
                }
            ]
        }"##;

        let parsed = BucketTexturesFile::from_json_str(json).unwrap();
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.presets.len(), 1);

        let p = &parsed.presets[0];
        assert_eq!(p.id, "royal_stewart");
        assert_eq!(p.base_color, 0xFF8B_1E2D);
        assert_eq!(p.primary_color, 0xFF1F_2A44);
        assert_eq!(p.secondary_color, 0xCC2B_5B3F);
        assert_eq!(p.accent_color, 0xFFF2_D16B);
        assert_eq!(p.default_tile_size, BUCKET_PLAID_MAX_TILE_SIZE);
        assert_eq!(p.default_angle_deg, BUCKET_PLAID_MIN_ANGLE_DEG);
        assert!(p.default_twill);
        assert_eq!(p.localized_name("zh-Hans"), "皇家斯图尔特");
        assert_eq!(p.localized_name("zh_Hans"), "皇家斯图尔特");
        assert_eq!(p.localized_name("ko"), "Royal Stewart");
        assert_eq!(p.i18n_names.len(), 2);

        assert_eq!(p.bands.len(), 2);
        assert!((p.bands[0].center - 0.25).abs() < 1e-6);
        assert!((p.bands[0].width - 0.001).abs() < 1e-6);
        assert!((p.bands[0].opacity - 1.0).abs() < 1e-6);
        assert!((p.bands[1].center - 0.75).abs() < 1e-6);
        assert_eq!(p.bands[1].axis, PlaidBandAxisSpec::Warp);

        // 序列化输出人类可读的 hex 字符串，并可无损往返。
        let serialized = serde_json::to_string(&parsed).unwrap();
        assert!(serialized.contains("\"#8B1E2D\""));
        assert!(serialized.contains("\"#CC2B5B3F\""));
        let roundtrip = BucketTexturesFile::from_json_str(&serialized).unwrap();
        assert_eq!(roundtrip, parsed);
    }

    #[test]
    fn custom_presets_atomic_save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "misarin2_bucket_plaid_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        // 不存在时返回空列表。
        assert!(load_custom_plaid_presets(&dir).unwrap().is_empty());

        let preset = BucketPlaidPreset {
            id: "custom_jk_01".to_string(),
            name: "樱花粉格裙".to_string(),
            plugin_id: Some("should_be_cleared".to_string()),
            is_custom: false,
            structure_id: "jk_pleated".to_string(),
            base_color: 0xFFF7_D6E0,
            primary_color: 0xFF9C_3D5B,
            secondary_color: 0xFFFF_FFFF,
            accent_color: 0xFFE6_B422,
            default_tile_size: 84.0,
            default_angle_deg: 15.0,
            default_twill: true,
            bands: vec![PlaidBandSpec {
                center: 0.5,
                width: 0.14,
                role: PlaidBandRoleSpec::Primary,
                opacity: 0.9,
                axis: PlaidBandAxisSpec::Both,
            }],
            ..BucketPlaidPreset::default()
        };

        save_custom_plaid_presets(&dir, &[preset.clone()]).unwrap();
        let loaded = load_custom_plaid_presets(&dir).unwrap();
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].is_custom);
        assert_eq!(loaded[0].plugin_id, None);
        assert_eq!(loaded[0].id, "custom_jk_01");
        assert_eq!(loaded[0].base_color, 0xFFF7_D6E0);

        // 覆盖保存验证 Windows/Unix 重复写入安全。
        let mut updated = preset;
        updated.name = "樱花粉格裙 V2".to_string();
        save_custom_plaid_presets(&dir, &[updated]).unwrap();
        let reloaded = load_custom_plaid_presets(&dir).unwrap();
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].name, "樱花粉格裙 V2");

        let _ = fs::remove_dir_all(&dir);
    }
}
