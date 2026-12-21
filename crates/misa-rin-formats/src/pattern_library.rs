//! 内置程序化无缝灰度纸张/画布纹理库与自定义纹理导入器。
//!
//! 所有内置纹理均采用周期性平铺噪声、周期细胞噪声与周期编织函数生成，
//! 在 `128×128` 尺寸下保证上下、左右边界完全无缝循环。

use std::collections::HashMap;
use std::f64::consts::TAU;
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use base64::Engine as _;
use image::ImageEncoder;
use serde::{Deserialize, Serialize};

/// 内置程序化纹理默认边长（像素）。
pub const BUILTIN_PATTERN_SIZE: u32 = 128;
/// 纹理预览缩略图边长（像素）。
pub const PATTERN_PREVIEW_SIZE: u32 = 48;

/// 纸张/画布纹理元信息定义。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrushPatternDefinition {
    pub id: String,
    pub name: String,
    pub is_builtin: bool,
    pub width: u32,
    pub height: u32,
}

/// 可无缝平铺的灰度纹理栅格（`0..=255`，长度 `width * height`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrushPatternRaster {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub gray: Vec<u8>,
}

impl BrushPatternRaster {
    /// 按整数像素坐标无缝循环采样灰度值（`0..=255`）。
    #[inline]
    pub fn sample_tiled(&self, x: i32, y: i32) -> u8 {
        if self.width == 0 || self.height == 0 || self.gray.is_empty() {
            return 255;
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let wx = x.rem_euclid(w) as usize;
        let wy = y.rem_euclid(h) as usize;
        self.gray[wy * (self.width as usize) + wx]
    }

    /// 按浮点坐标执行无缝双线性采样，返回归一化灰度 `0.0..=1.0`。
    #[inline]
    pub fn sample_tiled_bilinear(&self, x: f32, y: f32) -> f32 {
        if self.width == 0 || self.height == 0 || self.gray.is_empty() {
            return 1.0;
        }
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;

        let g00 = self.sample_tiled(x0, y0) as f32;
        let g10 = self.sample_tiled(x0 + 1, y0) as f32;
        let g01 = self.sample_tiled(x0, y0 + 1) as f32;
        let g11 = self.sample_tiled(x0 + 1, y0 + 1) as f32;

        let top = g00 + (g10 - g00) * fx;
        let bot = g01 + (g11 - g01) * fx;
        ((top + (bot - top) * fy) / 255.0).clamp(0.0, 1.0)
    }
}

/// 内置 6 种纸张纹理的 5 语言本地化名称映射。
pub fn builtin_pattern_display_name(pattern_id: &str, locale_tag: &str) -> Option<&'static str> {
    let norm = locale_tag.replace('-', "_").trim().to_ascii_lowercase();
    let loc = if norm.starts_with("zh_hant")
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
    };

    match pattern_id {
        "paper_fine" => Some(match loc {
            "zh-Hant" => "細紋素描紙",
            "en" => "Fine Paper",
            "ja" => "細目スケッチ紙",
            "ko" => "세목 스케치 종이",
            _ => "细纹素描纸",
        }),
        "watercolor_cold" => Some(match loc {
            "zh-Hant" => "冷壓水彩紙",
            "en" => "Cold-Press Watercolor",
            "ja" => "中目水彩紙",
            "ko" => "중목 수채화지",
            _ => "冷压水彩纸",
        }),
        "canvas_weave" => Some(match loc {
            "zh-Hant" => "油畫布編織",
            "en" => "Canvas Weave",
            "ja" => "キャンバス織り",
            "ko" => "캔버스 직조",
            _ => "油画布编织",
        }),
        "linen_coarse" => Some(match loc {
            "zh-Hant" => "粗亞麻紋理",
            "en" => "Coarse Linen",
            "ja" => "粗目リネン",
            "ko" => "거친 리넨",
            _ => "粗亚麻纹理",
        }),
        "chalk_grain" => Some(match loc {
            "zh-Hant" => "粉筆顆粒",
            "en" => "Chalk Grain",
            "ja" => "チョーク粒子",
            "ko" => "분필 입자",
            _ => "粉笔颗粒",
        }),
        "soft_noise" => Some(match loc {
            "zh-Hant" => "柔和紙噪點",
            "en" => "Soft Paper Grain",
            "ja" => "ソフト紙ノイズ",
            "ko" => "부드러운 종이 입자",
            _ => "柔和纸噪点",
        }),
        _ => None,
    }
}

/// Decoding is shared by the brush engine and any number of preview requests.
/// Keep the encoded snapshot until the first read so that a subsequent edit
/// on disk cannot change a brush midway through a stroke.
type DecodePattern = Box<dyn FnOnce() -> Option<BrushPatternRaster> + Send + Sync>;

#[derive(Debug, Clone)]
pub struct BrushPatternAsset(Arc<LazyLock<Option<BrushPatternRaster>, DecodePattern>>);

impl BrushPatternAsset {
    fn new(decode: impl FnOnce() -> Option<BrushPatternRaster> + Send + Sync + 'static) -> Self {
        Self(Arc::new(LazyLock::new(Box::new(decode))))
    }

    pub fn raster(&self) -> Option<&BrushPatternRaster> {
        LazyLock::force(&self.0).as_ref()
    }
}

/// 笔刷纸张纹理库（包含 6 种内置无缝纹理与动态导入的用户灰度纹理）。
#[derive(Debug, Clone)]
pub struct BrushPatternLibrary {
    definitions: Vec<BrushPatternDefinition>,
    rasters: HashMap<String, BrushPatternAsset>,
    #[cfg(not(target_family = "wasm"))]
    storage_dir: Option<PathBuf>,
}

impl Default for BrushPatternLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl BrushPatternLibrary {
    /// 构建包含 6 种内置程序化无缝纹理（`128×128`）的纹理库。
    pub fn new() -> Self {
        let mut lib = Self {
            definitions: Vec::with_capacity(6),
            rasters: HashMap::with_capacity(6),
            #[cfg(not(target_family = "wasm"))]
            storage_dir: None,
        };
        let builtins: [(&str, &str, fn(u32, u32) -> Vec<u8>); 6] = [
            ("paper_fine", "细纹素描纸", generate_paper_fine),
            ("watercolor_cold", "冷压水彩纸", generate_watercolor_cold),
            ("canvas_weave", "油画布编织", generate_canvas_weave),
            ("linen_coarse", "粗亚麻纹理", generate_linen_coarse),
            ("chalk_grain", "粉笔颗粒", generate_chalk_grain),
            ("soft_noise", "柔和纸噪点", generate_soft_noise),
        ];

        for (id, name, generator) in builtins {
            lib.definitions.push(BrushPatternDefinition {
                id: id.to_string(),
                name: name.to_string(),
                is_builtin: true,
                width: BUILTIN_PATTERN_SIZE,
                height: BUILTIN_PATTERN_SIZE,
            });
            lib.rasters.insert(
                id.to_string(),
                BrushPatternAsset::new(move || {
                    Some(BrushPatternRaster {
                        id: id.to_string(),
                        width: BUILTIN_PATTERN_SIZE,
                        height: BUILTIN_PATTERN_SIZE,
                        gray: generator(BUILTIN_PATTERN_SIZE, BUILTIN_PATTERN_SIZE),
                    })
                }),
            );
        }

        lib
    }

    /// 构建纹理库并从本地持久化目录加载所有已保存的用户纹理（`.pat` / `.png` / `.jpg` / `.webp`）。
    #[cfg(not(target_family = "wasm"))]
    pub fn load_from_dir(dir: &Path) -> Self {
        let mut lib = Self::new();
        if dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                use rayon::prelude::*;
                let mut files: Vec<PathBuf> = entries
                    .flatten()
                    .filter(|e| {
                        e.file_type()
                            .is_ok_and(|t| t.is_file() || (t.is_symlink() && e.path().is_file()))
                    })
                    .map(|e| e.path())
                    .filter(|path| {
                        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "pat" | "png" | "jpg" | "jpeg" | "bmp" | "webp"
                        )
                    })
                    .collect();
                files.sort();
                // Only the dimensions and names are part of the catalog. Inspect
                // headers in parallel, then assign duplicate suffixes in path order.
                let headers = files
                    .par_iter()
                    .map(|path| {
                        let bytes = std::fs::read(path).ok()?;
                        let stem = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("pattern");
                        let (width, height, embedded) = if bytes.get(20..24) == Some(b"GPAT") {
                            let header = pat_header(&bytes).ok()?;
                            let embedded =
                                stem.trim().is_empty().then(|| pat_name(&bytes, &header));
                            (header.width, header.height, embedded)
                        } else {
                            let (width, height) =
                                image::ImageReader::new(std::io::Cursor::new(&bytes))
                                    .with_guessed_format()
                                    .ok()?
                                    .into_dimensions()
                                    .ok()?;
                            (width, height, None)
                        };
                        Some((pattern_name(stem, embedded), width, height, bytes))
                    })
                    .collect::<Vec<_>>();
                for (name, width, height, bytes) in headers.into_iter().flatten() {
                    let id = lib.unique_pattern_id(&sanitize_pattern_id(&name));
                    lib.definitions.push(BrushPatternDefinition {
                        id: id.clone(),
                        name,
                        is_builtin: false,
                        width,
                        height,
                    });
                    lib.rasters.insert(
                        id.clone(),
                        BrushPatternAsset::new(move || {
                            let (_, width, height, gray) = decode_pattern(&bytes).ok()?;
                            Some(BrushPatternRaster {
                                id,
                                width,
                                height,
                                gray,
                            })
                        }),
                    );
                }
            }
        }
        lib.storage_dir = Some(dir.to_path_buf());
        lib
    }

    #[cfg(target_family = "wasm")]
    pub fn load_from_dir(_dir: &std::path::Path) -> Self {
        Self::new()
    }

    /// 列出所有可用纹理定义（内置优先，按注册顺序）。
    pub fn definitions(&self) -> &[BrushPatternDefinition] {
        &self.definitions
    }

    /// 按 ID 查找纹理定义。
    pub fn resolve(&self, id: &str) -> Option<&BrushPatternDefinition> {
        self.definitions.iter().find(|d| d.id == id)
    }

    /// 获取纹理本地化显示名称。
    pub fn display_name_for(&self, pattern_id: &str, locale_tag: &str) -> String {
        if let Some(builtin) = builtin_pattern_display_name(pattern_id, locale_tag) {
            return builtin.to_string();
        }
        self.resolve(pattern_id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| pattern_id.to_string())
    }

    /// 按 ID 查询缓存的灰度纹理栅格。
    pub fn get_raster(&self, id: &str) -> Option<&BrushPatternRaster> {
        self.rasters.get(id)?.raster()
    }

    pub fn asset(&self, id: &str) -> Option<BrushPatternAsset> {
        self.rasters.get(id).cloned()
    }

    /// 从 PNG/JPEG/BMP/GIF/WebP 或 GIMP `.pat` 字节导入自定义灰度纹理。
    ///
    /// - 自动检测 `GPAT` 魔数走 `.pat` 解码，否则走通用图片解码；
    /// - 使用 Rec.601 感知亮度 `0.299 R + 0.587 G + 0.114 B` 转为灰度；
    /// - 半透明像素按白底预混合，避免透明通道产生纯黑遮挡；
    /// - 自动对生成的纹理 ID 进行去重（冲突时依次追加 `_2`、`_3`...）。
    pub fn import_pattern_bytes(
        &mut self,
        name: &str,
        bytes: &[u8],
    ) -> Result<BrushPatternDefinition, String> {
        if bytes.is_empty() {
            return Err("纹理图片数据为空".to_string());
        }

        #[cfg(not(target_family = "wasm"))]
        let is_pat = bytes.get(20..24) == Some(b"GPAT");
        let (pat_embedded_name, width, height, gray) = decode_pattern(bytes)?;

        let display_name = pattern_name(name, pat_embedded_name);
        let base_id = sanitize_pattern_id(&display_name);
        let id = self.unique_pattern_id(&base_id);

        #[cfg(not(target_family = "wasm"))]
        if let Some(ref dir) = self.storage_dir {
            if std::fs::create_dir_all(dir).is_ok() {
                let ext = if is_pat { "pat" } else { "png" };
                let target = dir.join(format!("{id}.{ext}"));
                let _ = std::fs::write(&target, bytes);
            }
        }

        let def = BrushPatternDefinition {
            id: id.clone(),
            name: display_name,
            is_builtin: false,
            width,
            height,
        };
        self.rasters.insert(
            id.clone(),
            BrushPatternAsset::new(move || {
                Some(BrushPatternRaster {
                    id,
                    width,
                    height,
                    gray,
                })
            }),
        );
        self.definitions.push(def.clone());
        Ok(def)
    }

    /// 按纹理名称、文件名或 ID 检索已有纹理 ID（忽略大小写、扩展名与路径/bundle 前缀）。
    pub fn find_by_name_or_filename(&self, query: &str) -> Option<String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }
        let query_lower = trimmed.to_ascii_lowercase();
        let query_base = extract_pattern_basename(trimmed).to_ascii_lowercase();
        let query_stem = strip_pattern_extension(&query_base);
        let query_sanitized = sanitize_pattern_id(query_stem);

        // 1. 精确 ID 或名称匹配（忽略大小写）
        for def in &self.definitions {
            if def.id.eq_ignore_ascii_case(&query_lower)
                || def.name.eq_ignore_ascii_case(&query_lower)
            {
                return Some(def.id.clone());
            }
        }

        // 2. 去掉路径前缀与扩展名后按 basename/stem 匹配
        for def in &self.definitions {
            let def_base = extract_pattern_basename(&def.name).to_ascii_lowercase();
            let def_stem = strip_pattern_extension(&def_base);
            if def.id.eq_ignore_ascii_case(query_stem)
                || def_base == query_base
                || def_stem == query_stem
            {
                return Some(def.id.clone());
            }
        }

        // 3. 规范化 ID 兜底匹配
        if !query_sanitized.is_empty() && query_sanitized != "custom_pattern" {
            for def in &self.definitions {
                if def.id == query_sanitized {
                    return Some(def.id.clone());
                }
                let def_base = extract_pattern_basename(&def.name).to_ascii_lowercase();
                let def_stem = strip_pattern_extension(&def_base);
                if sanitize_pattern_id(def_stem) == query_sanitized {
                    return Some(def.id.clone());
                }
            }
        }

        None
    }

    /// 生成 `48×48` PNG data URL 缩略图（`data:image/png;base64,...`）。
    pub fn pattern_preview_data_url(&self, id: &str) -> Option<String> {
        let rgba = self.get_raster(id)?.preview_rgba();
        let size = PATTERN_PREVIEW_SIZE;
        let mut png_bytes = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
        encoder
            .write_image(&rgba, size, size, image::ExtendedColorType::Rgba8)
            .ok()?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        Some(format!("data:image/png;base64,{encoded}"))
    }

    fn unique_pattern_id(&self, base: &str) -> String {
        if !self.rasters.contains_key(base) {
            return base.to_string();
        }
        let mut idx = 2usize;
        loop {
            let cand = format!("{base}_{idx}");
            if !self.rasters.contains_key(&cand) {
                return cand;
            }
            idx += 1;
        }
    }
}

impl BrushPatternRaster {
    pub fn preview_rgba(&self) -> Vec<u8> {
        let raster = self;
        if raster.width == 0 || raster.height == 0 || raster.gray.is_empty() {
            return Vec::new();
        }
        let size = PATTERN_PREVIEW_SIZE;
        let mut rgba = Vec::with_capacity((size * size * 4) as usize);
        let scale_x = raster.width as f32 / size as f32;
        let scale_y = raster.height as f32 / size as f32;

        for py in 0..size {
            let sy = (py as f32 + 0.5) * scale_y - 0.5;
            for px in 0..size {
                let sx = (px as f32 + 0.5) * scale_x - 0.5;
                let v = (raster.sample_tiled_bilinear(sx, sy) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                rgba.push(v);
                rgba.push(v);
                rgba.push(v);
                rgba.push(255);
            }
        }

        rgba
    }
}

fn pattern_name(name: &str, embedded: Option<String>) -> String {
    match name.trim() {
        "" => embedded
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Custom Pattern".to_owned()),
        name => name.to_owned(),
    }
}

fn decode_pattern(bytes: &[u8]) -> Result<(Option<String>, u32, u32, Vec<u8>), String> {
    if bytes.get(20..24) == Some(b"GPAT") {
        let (pat_name, w, h, g) = decode_pat_to_gray(bytes)?;
        Ok((Some(pat_name), w, h, g))
    } else {
        let img = image::load_from_memory(bytes)
            .map_err(|e| format!("无法解码纹理图片: {e}"))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        if width == 0 || height == 0 {
            return Err("纹理图片尺寸无效".to_string());
        }

        let mut gray = Vec::with_capacity((width as usize) * (height as usize));
        for px in img.pixels() {
            let r = px[0] as f64;
            let g = px[1] as f64;
            let b = px[2] as f64;
            let a = (px[3] as f64) / 255.0;
            let lum = 0.299 * r + 0.587 * g + 0.114 * b;
            let blended = lum * a + 255.0 * (1.0 - a);
            gray.push(blended.round().clamp(0.0, 255.0) as u8);
        }
        Ok((None, width, height, gray))
    }
}

struct PatHeader {
    header_size: usize,
    width: u32,
    height: u32,
    bpp: u32,
    total_len: usize,
}

fn pat_header(bytes: &[u8]) -> Result<PatHeader, String> {
    if bytes.len() < 24 {
        return Err(format!(
            "无效的 .pat 文件：长度 {} 小于最小头长度 24",
            bytes.len()
        ));
    }
    let header_size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let version = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let width = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let height = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let bpp = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let magic = &bytes[20..24];

    if version != 1 {
        return Err(format!("不支持的 .pat 版本: {version}（仅支持 v1）"));
    }
    if magic != b"GPAT" {
        return Err(format!("无效的 .pat 魔数: {magic:?}"));
    }
    if header_size < 24 || header_size > bytes.len() {
        return Err(format!(
            "无效的 .pat header_size={header_size}（总长度 {}）",
            bytes.len()
        ));
    }
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err(format!("无效的 .pat 尺寸: {width}x{height}"));
    }
    let pixel_count_u64 = (width as u64) * (height as u64);
    if pixel_count_u64 > 64_000_000 {
        return Err(format!(".pat 像素数超出安全上限: {pixel_count_u64}"));
    }
    if !matches!(bpp, 1 | 2 | 3 | 4) {
        return Err(format!("不支持的 .pat bpp={bpp}（仅支持 1/2/3/4）"));
    }

    let pixel_count = pixel_count_u64 as usize;
    let payload_len = pixel_count
        .checked_mul(bpp as usize)
        .ok_or_else(|| ".pat 像素数据长度溢出".to_string())?;
    let total_len = header_size
        .checked_add(payload_len)
        .ok_or_else(|| ".pat 总长度溢出".to_string())?;
    if total_len > bytes.len() {
        return Err(format!(
            ".pat 像素数据截断：需要 {total_len} 字节，实际仅 {} 字节",
            bytes.len()
        ));
    }

    Ok(PatHeader {
        header_size,
        width,
        height,
        bpp,
        total_len,
    })
}

fn pat_name(bytes: &[u8], header: &PatHeader) -> String {
    let name = &bytes[24..header.header_size];
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).trim().to_owned()
}

/// 解码 GIMP Pattern (`.pat` v1, magic `"GPAT"`) 为灰度纹理。
///
/// 返回 `(name, width, height, gray)`，支持 `bpp = 1/2/3/4`：
/// - `1`：原始灰度；
/// - `2`：灰度 + Alpha（透明处按白底 `255` 混合）；
/// - `3`：RGB 按 Rec.601 转为感知亮度；
/// - `4`：RGBA 转亮度并按白底 `255` 预混合透明通道。
pub fn decode_pat_to_gray(bytes: &[u8]) -> Result<(String, u32, u32, Vec<u8>), String> {
    let header = pat_header(bytes)?;
    let name = pat_name(bytes, &header);
    let PatHeader {
        header_size,
        width,
        height,
        bpp,
        total_len,
    } = header;
    let pixel_count = width as usize * height as usize;

    let pixels = &bytes[header_size..total_len];
    let mut gray = Vec::with_capacity(pixel_count);
    match bpp {
        1 => gray.extend_from_slice(pixels),
        2 => {
            for px in pixels.chunks_exact(2) {
                let g = px[0] as f64;
                let a = (px[1] as f64) / 255.0;
                let blended = g * a + 255.0 * (1.0 - a);
                gray.push(blended.round().clamp(0.0, 255.0) as u8);
            }
        }
        3 => {
            for px in pixels.chunks_exact(3) {
                let lum = 0.299 * px[0] as f64 + 0.587 * px[1] as f64 + 0.114 * px[2] as f64;
                gray.push(lum.round().clamp(0.0, 255.0) as u8);
            }
        }
        4 => {
            for px in pixels.chunks_exact(4) {
                let lum = 0.299 * px[0] as f64 + 0.587 * px[1] as f64 + 0.114 * px[2] as f64;
                let a = (px[3] as f64) / 255.0;
                let blended = lum * a + 255.0 * (1.0 - a);
                gray.push(blended.round().clamp(0.0, 255.0) as u8);
            }
        }
        _ => unreachable!(),
    }

    Ok((name, width, height, gray))
}

fn extract_pattern_basename(raw: &str) -> &str {
    let mut s = raw.trim();
    if let Some((_, after_slash)) = s.rsplit_once('/') {
        s = after_slash;
    }
    if let Some((_, after_backslash)) = s.rsplit_once('\\') {
        s = after_backslash;
    }
    if let Some((_, after_colon)) = s.rsplit_once(':') {
        s = after_colon;
    }
    s.trim()
}

fn strip_pattern_extension(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for ext in [".pat", ".png", ".jpg", ".jpeg", ".bmp", ".gif", ".webp"] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

fn sanitize_pattern_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "custom_pattern".to_string()
    } else {
        trimmed.to_string()
    }
}

// ============================================================================
// Seamless Periodic Noise & Procedural Paper/Canvas Generators
// ============================================================================

#[inline]
fn hash_u32(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h
}

#[inline]
fn hash_f64(x: i32, y: i32, seed: u32) -> f64 {
    (hash_u32(x, y, seed) >> 8) as f64 * (1.0 / 16_777_216.0)
}

#[inline]
fn fade_quintic(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// 严格周期无缝的值噪声（`u, v in [0, 1)`，周期 `period` 为正整数）。
fn tile_value_noise(u: f64, v: f64, period: i32, seed: u32) -> f64 {
    let p = period.max(1);
    let x = u * p as f64;
    let y = v * p as f64;
    let ix0 = (x.floor() as i32).rem_euclid(p);
    let iy0 = (y.floor() as i32).rem_euclid(p);
    let ix1 = (ix0 + 1).rem_euclid(p);
    let iy1 = (iy0 + 1).rem_euclid(p);

    let fx = fade_quintic(x - x.floor());
    let fy = fade_quintic(y - y.floor());

    let n00 = hash_f64(ix0, iy0, seed);
    let n10 = hash_f64(ix1, iy0, seed);
    let n01 = hash_f64(ix0, iy1, seed);
    let n11 = hash_f64(ix1, iy1, seed);

    let nx0 = n00 + (n10 - n00) * fx;
    let nx1 = n01 + (n11 - n01) * fx;
    nx0 + (nx1 - nx0) * fy
}

/// 严格周期无缝的多倍频 fBM（值域约 `[0, 1]`）。
fn tile_fbm(u: f64, v: f64, base_period: i32, octaves: u32, persistence: f64, seed: u32) -> f64 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut period = base_period.max(1);
    for oct in 0..octaves {
        sum += amp * tile_value_noise(u, v, period, seed.wrapping_add(oct.wrapping_mul(1013)));
        norm += amp;
        amp *= persistence;
        period *= 2;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

/// 严格周期无缝的 Worley 细胞最近距离噪声（返回 `[0, 1]`）。
fn tile_worley(u: f64, v: f64, period: i32, seed: u32) -> f64 {
    let p = period.max(1);
    let x = u * p as f64;
    let y = v * p as f64;
    let cx = x.floor() as i32;
    let cy = y.floor() as i32;

    let mut min_dist_sq = f64::INFINITY;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let nx = (cx + dx).rem_euclid(p);
            let ny = (cy + dy).rem_euclid(p);
            let ox = hash_f64(nx, ny, seed);
            let oy = hash_f64(nx, ny, seed ^ 0x5A17_9C31);
            let px = (cx + dx) as f64 + ox;
            let py = (cy + dy) as f64 + oy;
            let ddx = px - x;
            let ddy = py - y;
            let dist_sq = ddx * ddx + ddy * ddy;
            if dist_sq < min_dist_sq {
                min_dist_sq = dist_sq;
            }
        }
    }
    min_dist_sq.sqrt().clamp(0.0, 1.0)
}

#[inline]
fn to_u8_gray(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// 1. 细纹素描纸（Fine Paper）
fn generate_paper_fine(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let v = y as f64 / height as f64;
        for x in 0..width {
            let u = x as f64 / width as f64;
            let fine = tile_fbm(u, v, 16, 3, 0.55, 0x1101);
            let fiber_h = tile_value_noise(u, v * 2.0, 16, 0x1102);
            let fiber_v = tile_value_noise(u * 2.0, v, 16, 0x1103);
            let tooth = tile_value_noise(u, v, 64, 0x1104);
            let combined = 0.48 * fine + 0.16 * fiber_h + 0.16 * fiber_v + 0.20 * tooth;
            // 柔和对比度，呈现细腻素描纸齿感
            let val = 0.34 + 0.62 * combined;
            out.push(to_u8_gray(val));
        }
    }
    out
}

/// 2. 冷压水彩纸（Cold-Press Watercolor）
fn generate_watercolor_cold(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let v = y as f64 / height as f64;
        for x in 0..width {
            let u = x as f64 / width as f64;
            // 水彩纸标志性的圆润凹凸坑洼（Worley 反转 + 中高频纸浆起伏）
            let pit_large = 1.0 - tile_worley(u, v, 8, 0x2201);
            let pit_med = 1.0 - tile_worley(u, v, 16, 0x2202);
            let pulp = tile_fbm(u, v, 12, 3, 0.5, 0x2203);
            let val = 0.16 + 0.42 * pit_large + 0.24 * pit_med + 0.18 * pulp;
            out.push(to_u8_gray(val));
        }
    }
    out
}

/// 3. 油画布编织（Canvas Weave）
fn generate_canvas_weave(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height) as usize);
    let threads = 16.0;
    for y in 0..height {
        let v = y as f64 / height as f64;
        for x in 0..width {
            let u = x as f64 / width as f64;
            let wobble_u = (tile_value_noise(u, v, 8, 0x3301) - 0.5) * 0.015;
            let wobble_v = (tile_value_noise(u, v, 8, 0x3302) - 0.5) * 0.015;
            let uu = u + wobble_u;
            let vv = v + wobble_v;

            // 平纹经纬交错：经线与纬线按棋盘相位交替上下起伏
            let warp_profile = 0.5 + 0.5 * (TAU * threads * uu).cos();
            let weft_profile = 0.5 + 0.5 * (TAU * threads * vv).cos();
            let over_under =
                (TAU * (threads * 0.5) * uu).sin() * (TAU * (threads * 0.5) * vv).sin();

            let warp_height = warp_profile * (0.65 + 0.35 * over_under.max(0.0));
            let weft_height = weft_profile * (0.65 + 0.35 * (-over_under).max(0.0));
            let weave = warp_height.max(weft_height);

            let fiber = tile_fbm(u, v, 32, 2, 0.5, 0x3303);
            let val = 0.18 + 0.64 * weave + 0.18 * fiber;
            out.push(to_u8_gray(val));
        }
    }
    out
}

/// 4. 粗亚麻纹理（Coarse Linen）
fn generate_linen_coarse(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height) as usize);
    let threads = 10.0;
    for y in 0..height {
        let v = y as f64 / height as f64;
        for x in 0..width {
            let u = x as f64 / width as f64;
            // 亚麻粗细不均的竹节纱效果（仅沿单轴周期变化的粗细调制）
            let warp_slub = 0.72 + 0.28 * tile_value_noise(u, 0.0, 10, 0x4401);
            let weft_slub = 0.72 + 0.28 * tile_value_noise(0.0, v, 10, 0x4402);

            let warp_wave = (0.5 + 0.5 * (TAU * threads * u).cos()).powf(0.75) * warp_slub;
            let weft_wave = (0.5 + 0.5 * (TAU * threads * v).cos()).powf(0.75) * weft_slub;
            let checker = (TAU * (threads * 0.5) * u).cos() * (TAU * (threads * 0.5) * v).cos();

            let top = if checker >= 0.0 {
                warp_wave * 0.85 + weft_wave * 0.15
            } else {
                weft_wave * 0.85 + warp_wave * 0.15
            };
            let rough_grain = tile_fbm(u, v, 24, 3, 0.6, 0x4403);
            let val = 0.12 + 0.62 * top + 0.26 * rough_grain;
            out.push(to_u8_gray(val));
        }
    }
    out
}

/// 5. 粉笔颗粒（Chalk Grain）
fn generate_chalk_grain(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let v = y as f64 / height as f64;
        for x in 0..width {
            let u = x as f64 / width as f64;
            let grit_a = tile_worley(u, v, 16, 0x5501);
            let grit_b = tile_worley(u, v, 32, 0x5502);
            let speck = tile_value_noise(u, v, 64, 0x5503);
            let raw = 0.35 * grit_a + 0.35 * (1.0 - grit_b) + 0.30 * speck;
            // 提升对比度模拟粉笔/炭笔干擦颗粒孔隙
            let contrasted = ((raw - 0.5) * 1.55 + 0.5).clamp(0.0, 1.0);
            let val = 0.08 + 0.90 * contrasted;
            out.push(to_u8_gray(val));
        }
    }
    out
}

/// 6. 柔和纸噪点（Soft Paper Grain）
fn generate_soft_noise(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let v = y as f64 / height as f64;
        for x in 0..width {
            let u = x as f64 / width as f64;
            let fbm = tile_fbm(u, v, 8, 4, 0.52, 0x6601);
            let val = 0.42 + 0.52 * fbm;
            out.push(to_u8_gray(val));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_patterns_are_present_and_seamless() {
        let lib = BrushPatternLibrary::new();
        assert_eq!(lib.definitions().len(), 6);
        let expected_ids = [
            "paper_fine",
            "watercolor_cold",
            "canvas_weave",
            "linen_coarse",
            "chalk_grain",
            "soft_noise",
        ];
        for id in expected_ids {
            let def = lib.resolve(id).expect("builtin pattern exists");
            assert!(def.is_builtin);
            assert_eq!(def.width, 128);
            assert_eq!(def.height, 128);

            let raster = lib.get_raster(id).expect("raster cached");
            assert_eq!(raster.gray.len(), 128 * 128);
            let min_v = *raster.gray.iter().min().unwrap();
            let max_v = *raster.gray.iter().max().unwrap();
            assert!(
                max_v.saturating_sub(min_v) >= 40,
                "pattern {id} should have visible texture contrast (min={min_v}, max={max_v})"
            );

            // 检查左右与上下边界环绕连续性（平均相邻边界差值应远小于随机跳变）
            let mut lr_diff_sum = 0u64;
            let mut tb_diff_sum = 0u64;
            for i in 0..128 {
                let left = raster.sample_tiled(0, i);
                let right = raster.sample_tiled(127, i);
                lr_diff_sum += left.abs_diff(right) as u64;

                let top = raster.sample_tiled(i, 0);
                let bottom = raster.sample_tiled(i, 127);
                tb_diff_sum += top.abs_diff(bottom) as u64;
            }
            let avg_lr = lr_diff_sum as f64 / 128.0;
            let avg_tb = tb_diff_sum as f64 / 128.0;
            assert!(
                avg_lr < 45.0 && avg_tb < 45.0,
                "pattern {id} seam diff too high: lr={avg_lr:.2}, tb={avg_tb:.2}"
            );

            // 验证 48x48 PNG data URL 生成
            let url = lib
                .pattern_preview_data_url(id)
                .expect("preview data url generated");
            assert!(url.starts_with("data:image/png;base64,"));
            let b64 = &url["data:image/png;base64,".len()..];
            let png = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .expect("valid base64");
            let decoded = image::load_from_memory(&png).expect("valid png");
            assert_eq!(decoded.width(), 48);
            assert_eq!(decoded.height(), 48);
        }
    }

    #[test]
    fn import_custom_pattern_converts_luminance_and_deduplicates_id() {
        // 构造 4x4 彩色 PNG
        let mut rgba = Vec::with_capacity(4 * 4 * 4);
        for y in 0..4u8 {
            for x in 0..4u8 {
                rgba.extend_from_slice(&[x * 60, y * 60, 120, 255]);
            }
        }
        let mut png_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(&rgba, 4, 4, image::ExtendedColorType::Rgba8)
            .unwrap();

        let mut lib = BrushPatternLibrary::new();
        let def1 = lib
            .import_pattern_bytes("My Paper!", &png_bytes)
            .expect("first import");
        assert_eq!(def1.id, "my_paper");
        assert!(!def1.is_builtin);
        assert_eq!(def1.width, 4);
        assert_eq!(def1.height, 4);

        // 验证感知亮度转换 (x=2, y=1 => R=120, G=60, B=120 => 0.299*120+0.587*60+0.114*120 = 84.78 -> 85)
        let r1 = lib.get_raster(&def1.id).unwrap();
        assert_eq!(r1.sample_tiled(2, 1), 85);

        // 同名二次导入应自动去重 ID
        let def2 = lib
            .import_pattern_bytes("My Paper!", &png_bytes)
            .expect("second import");
        assert_eq!(def2.id, "my_paper_2");
        assert!(lib.pattern_preview_data_url(&def2.id).is_some());
    }

    fn build_gpat(name: &str, width: u32, height: u32, bpp: u32, pixels: &[u8]) -> Vec<u8> {
        let mut name_bytes = name.as_bytes().to_vec();
        name_bytes.push(0);
        let header_size = 24 + name_bytes.len() as u32;
        let mut out = Vec::with_capacity(header_size as usize + pixels.len());
        out.extend_from_slice(&header_size.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&bpp.to_be_bytes());
        out.extend_from_slice(b"GPAT");
        out.extend_from_slice(&name_bytes);
        out.extend_from_slice(pixels);
        out
    }

    #[test]
    #[cfg(not(target_family = "wasm"))]
    fn catalog_keeps_sorted_immutable_snapshots_and_rejects_truncated_pat() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("misarin-pat-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let pat = build_gpat("texture", 2, 1, 1, &[17, 72]);
        let png = crate::export::encode_png_rgba(&[255; 4], 1, 1).unwrap();
        std::fs::write(dir.join("tile.png"), &png).unwrap();
        std::fs::write(dir.join(" .png"), &png).unwrap();
        std::fs::write(dir.join(" .pat"), &pat).unwrap();
        std::fs::write(dir.join("tile.pat"), &pat).unwrap();
        std::fs::write(dir.join("bad.pat"), &pat[..pat.len() - 1]).unwrap();
        let catalog = BrushPatternLibrary::load_from_dir(&dir);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(catalog.resolve("bad").is_none());
        assert_eq!(catalog.resolve("texture").unwrap().name, "texture");
        assert_eq!(
            catalog.resolve("custom_pattern").unwrap().name,
            "Custom Pattern"
        );
        assert_eq!(catalog.resolve("tile").unwrap().width, 2);
        let asset = catalog.asset("tile").unwrap();
        assert!(LazyLock::get(&asset.0).is_none());
        assert_eq!(asset.raster().unwrap().gray, [17, 72]);
        assert!(std::ptr::eq(
            asset.raster().unwrap(),
            catalog.get_raster("tile").unwrap()
        ));
        assert_eq!(catalog.get_raster("tile_2").unwrap().gray, [255]);
    }

    #[test]
    fn decode_pat_supports_1_2_3_4_bpp_and_lookup() {
        // 1-bpp
        let p1 = build_gpat("Grain1", 2, 1, 1, &[40, 220]);
        let (n1, w1, h1, g1) = decode_pat_to_gray(&p1).expect("pat 1bpp");
        assert_eq!((n1.as_str(), w1, h1), ("Grain1", 2, 1));
        assert_eq!(g1, vec![40, 220]);

        // 2-bpp (gray + alpha, transparent blends to 255)
        let p2 = build_gpat("Grain2", 2, 1, 2, &[0, 0, 100, 255]);
        let (_, _, _, g2) = decode_pat_to_gray(&p2).expect("pat 2bpp");
        assert_eq!(g2, vec![255, 100]);

        // 3-bpp RGB
        let p3 = build_gpat("Grain3", 2, 1, 3, &[255, 0, 0, 0, 255, 0]);
        let (_, _, _, g3) = decode_pat_to_gray(&p3).expect("pat 3bpp");
        assert_eq!(g3, vec![76, 150]);

        // 4-bpp RGBA
        let p4 = build_gpat("Sand_fine.pat", 2, 1, 4, &[0, 0, 0, 0, 120, 60, 120, 255]);
        let (_, _, _, g4) = decode_pat_to_gray(&p4).expect("pat 4bpp");
        assert_eq!(g4, vec![255, 85]);

        // Auto-detect in import_pattern_bytes + find_by_name_or_filename
        let mut lib = BrushPatternLibrary::new();
        let def = lib
            .import_pattern_bytes("", &p4)
            .expect("import gpat auto-detect");
        assert_eq!(def.name, "Sand_fine.pat");
        assert_eq!(def.width, 2);
        assert_eq!(def.height, 1);

        assert_eq!(
            lib.find_by_name_or_filename("bundle://Pack_4.bundle:patterns/SAND_FINE.PNG"),
            Some(def.id.clone())
        );
        assert_eq!(
            lib.find_by_name_or_filename("/home/user/patterns/sand_fine.pat"),
            Some(def.id.clone())
        );
        assert_eq!(
            lib.find_by_name_or_filename("Paper_Fine"),
            Some("paper_fine".to_string())
        );
    }
}
