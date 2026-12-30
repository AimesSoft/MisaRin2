use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::{FormatError, Result};

use super::abr_convert::{sanitize_file_id, shape_bytes_equal, title_case_id};
use super::localization::builtin_shape_display_name;
use super::preset::{BrushShape, BrushShapeFileType, BrushShapeSource};

// ---------------------------------------------------------------------------
// 笔尖栅格化与笔尖库
// ---------------------------------------------------------------------------

/// 预栅格化笔尖遮罩（硬边缘 `alpha` + 3×3 柔化 `soft_alpha`，范围 0..=255）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrushShapeRaster {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
    pub soft_alpha: Vec<u8>,
    /// 彩色笔尖的直通 ARGB8888 (`0xAARRGGBB`) 像素（`.gbr` 4-bpp / `.gih` 首帧 4-bpp / 彩色 `.png`）。
    pub rgba: Option<Vec<u32>>,
    /// `.gih` 多帧笔管的其余帧列表，每项为 `(width, height, alpha, soft_alpha)`。
    pub extra_frames: Vec<(u32, u32, Vec<u8>, Vec<u8>)>,
    /// `.gih` 选帧模式（`0=Constant, 1=Incremental, 2=Random, 3=Angular, 4=Pressure, 5=Tilt`）。
    pub frame_selection_mode: u32,
}

impl BrushShapeRaster {
    /// 生成交错打包的 `[alpha0, soft0, alpha1, soft1, ...]` 遮罩（直接供笔刷引擎采样）。
    pub fn packed_mask(&self) -> Vec<u8> {
        let count = (self.width as usize) * (self.height as usize);
        if count == 0 || self.alpha.len() != count || self.soft_alpha.len() != count {
            return Vec::new();
        }
        let mut packed = Vec::with_capacity(count * 2);
        for i in 0..count {
            packed.push(self.alpha[i]);
            packed.push(self.soft_alpha[i]);
        }
        packed
    }
}

/// 笔尖定义。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrushShapeDefinition {
    pub id: String,
    pub name: String,
    pub file_type: BrushShapeFileType,
    pub source: BrushShapeSource,
    pub file_path: Option<PathBuf>,
    pub built_in_shape: Option<BrushShape>,
}

fn resize_alpha_if_needed(
    width: u32,
    height: u32,
    alpha: Vec<u8>,
    rgba: Option<Vec<u32>>,
    target: Option<u32>,
) -> (u32, u32, Vec<u8>, Option<Vec<u32>>) {
    let Some(t) = target.filter(|&s| s > 0 && (s != width || s != height)) else {
        return (width, height, alpha, rgba);
    };
    let resized_alpha = if let Some(img) = image::GrayImage::from_raw(width, height, alpha.clone())
    {
        image::imageops::resize(&img, t, t, image::imageops::FilterType::Triangle).into_raw()
    } else {
        return (width, height, alpha, rgba);
    };
    let resized_rgba = rgba.and_then(|argb| {
        let mut rgba_bytes = Vec::with_capacity(argb.len() * 4);
        for px in argb {
            rgba_bytes.push(((px >> 16) & 0xFF) as u8);
            rgba_bytes.push(((px >> 8) & 0xFF) as u8);
            rgba_bytes.push((px & 0xFF) as u8);
            rgba_bytes.push(((px >> 24) & 0xFF) as u8);
        }
        let img = image::RgbaImage::from_raw(width, height, rgba_bytes)?;
        let scaled = image::imageops::resize(&img, t, t, image::imageops::FilterType::Triangle);
        Some(
            scaled
                .into_raw()
                .chunks_exact(4)
                .map(|p| {
                    ((p[3] as u32) << 24)
                        | ((p[0] as u32) << 16)
                        | ((p[1] as u32) << 8)
                        | (p[2] as u32)
                })
                .collect(),
        )
    });
    (t, t, resized_alpha, resized_rgba)
}

/// 栅格化 SVG / PNG / GBR / GIH 字节为 `BrushShapeRaster`（默认 SVG 尺寸 128×128，与 Dart 一致）。
pub fn rasterize_brush_shape(
    id: impl Into<String>,
    bytes: &[u8],
    file_type: BrushShapeFileType,
    size: Option<u32>,
) -> Result<BrushShapeRaster> {
    let id = id.into();
    match file_type {
        BrushShapeFileType::Png => {
            let img = image::load_from_memory(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 PNG 解码失败: {e}")))?;
            let rgba_img = if let Some(target) = size.filter(|&s| s > 0) {
                img.resize_exact(target, target, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            } else {
                img.to_rgba8()
            };
            let (width, height) = rgba_img.dimensions();
            let raw = rgba_img.into_raw();
            let all_opaque = raw.chunks_exact(4).all(|px| px[3] == 255);
            let has_color = raw.chunks_exact(4).any(|px| {
                px[3] > 0
                    && (px[0].abs_diff(px[1]) > 2
                        || px[1].abs_diff(px[2]) > 2
                        || px[0].abs_diff(px[2]) > 2)
            });

            let mut alpha = Vec::with_capacity((width as usize) * (height as usize));
            let mut rgba_out = if has_color {
                Some(Vec::with_capacity((width as usize) * (height as usize)))
            } else {
                None
            };
            for px in raw.chunks_exact(4) {
                let r = px[0];
                let g = px[1];
                let b = px[2];
                let a = px[3];
                if all_opaque {
                    let luma = (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    alpha.push(255u8.saturating_sub(luma));
                } else {
                    alpha.push(a);
                }
                if let Some(ref mut buf) = rgba_out {
                    buf.push(
                        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32),
                    );
                }
            }
            let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);
            Ok(BrushShapeRaster {
                id,
                width,
                height,
                alpha,
                soft_alpha,
                rgba: rgba_out,
                extra_frames: Vec::new(),
                frame_selection_mode: 0,
            })
        }
        BrushShapeFileType::Svg => {
            let raster_size = size.filter(|&s| s > 0).unwrap_or(128);
            let opt = resvg::usvg::Options::default();
            let tree = resvg::usvg::Tree::from_data(bytes, &opt)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 SVG 解析失败: {e}")))?;
            let src = tree.size();
            let mut pixmap = resvg::tiny_skia::Pixmap::new(raster_size, raster_size)
                .ok_or_else(|| FormatError::InvalidData("无法创建 SVG 笔尖栅格缓冲".into()))?;
            let transform = if src.width() > 0.0 && src.height() > 0.0 {
                let scale =
                    (raster_size as f32 / src.width()).min(raster_size as f32 / src.height());
                let dx = (raster_size as f32 - src.width() * scale) * 0.5;
                let dy = (raster_size as f32 - src.height() * scale) * 0.5;
                resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy)
            } else {
                resvg::tiny_skia::Transform::identity()
            };
            resvg::render(&tree, transform, &mut pixmap.as_mut());
            let alpha: Vec<u8> = pixmap.data().chunks_exact(4).map(|px| px[3]).collect();
            let soft_alpha = blur_alpha_3x3(&alpha, raster_size as usize, raster_size as usize);
            Ok(BrushShapeRaster {
                id,
                width: raster_size,
                height: raster_size,
                alpha,
                soft_alpha,
                rgba: None,
                extra_frames: Vec::new(),
                frame_selection_mode: 0,
            })
        }
        BrushShapeFileType::Gbr => {
            let frame = crate::gbr::decode_gbr(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 GBR 解码失败: {e}")))?;
            let (width, height, alpha, rgba) =
                resize_alpha_if_needed(frame.width, frame.height, frame.alpha, frame.rgba, size);
            let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);
            Ok(BrushShapeRaster {
                id,
                width,
                height,
                alpha,
                soft_alpha,
                rgba,
                extra_frames: Vec::new(),
                frame_selection_mode: 0,
            })
        }
        BrushShapeFileType::Gih => {
            let gih = crate::gbr::decode_gih(bytes)
                .map_err(|e| FormatError::InvalidData(format!("笔尖 GIH 解码失败: {e}")))?;
            let mut iter = gih.frames.into_iter();
            let first = iter
                .next()
                .ok_or_else(|| FormatError::InvalidData("GIH 笔尖不含有效帧".into()))?;
            let (width, height, alpha, rgba) =
                resize_alpha_if_needed(first.width, first.height, first.alpha, first.rgba, size);
            let soft_alpha = blur_alpha_3x3(&alpha, width as usize, height as usize);

            let mut extra_frames = Vec::new();
            for frame in iter {
                let (fw, fh, f_alpha, _) =
                    resize_alpha_if_needed(frame.width, frame.height, frame.alpha, None, size);
                let f_soft = blur_alpha_3x3(&f_alpha, fw as usize, fh as usize);
                extra_frames.push((fw, fh, f_alpha, f_soft));
            }
            Ok(BrushShapeRaster {
                id,
                width,
                height,
                alpha,
                soft_alpha,
                rgba,
                extra_frames,
                frame_selection_mode: gih.selection_mode.as_u32(),
            })
        }
    }
}

fn blur_alpha_3x3(src: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0u32;
            let mut count = 0u32;
            for dy in -1i32..=1 {
                let yy = y as i32 + dy;
                if yy < 0 || yy >= height as i32 {
                    continue;
                }
                for dx in -1i32..=1 {
                    let xx = x as i32 + dx;
                    if xx < 0 || xx >= width as i32 {
                        continue;
                    }
                    sum += src[yy as usize * width + xx as usize] as u32;
                    count += 1;
                }
            }
            out[y * width + x] =
                ((sum as f64 / count.max(1) as f64).round()).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// One size of one tip, shared between the active brush and the asynchronous
/// image reader. A preview must not borrow or lock the running engine.
#[derive(Debug)]
pub struct BrushTipAsset {
    shape: BrushShapeDefinition,
    size: Option<u32>,
    bytes: Option<Arc<Vec<u8>>>,
    pub(super) raster: OnceLock<BrushShapeRaster>,
    decoding: Mutex<()>,
}

impl BrushTipAsset {
    pub fn raster(&self) -> Result<&BrushShapeRaster> {
        if let Some(raster) = self.raster.get() {
            return Ok(raster);
        }
        // A thumbnail and the first stroke can race for the same tip. Lock
        // only the cold path and keep I/O failures retryable.
        let _guard = self.decoding.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(raster) = self.raster.get() {
            return Ok(raster);
        }
        let file;
        let bytes = if let Some(bytes) = &self.bytes {
            bytes.as_slice()
        } else if let Some(path) = &self.shape.file_path {
            file = fs::read(path)?;
            &file
        } else {
            return Err(FormatError::NotFound(format!(
                "笔尖缺少数据来源: {}",
                self.shape.id
            )));
        };
        let raster = rasterize_brush_shape(&self.shape.id, bytes, self.shape.file_type, self.size)?;
        Ok(self.raster.get_or_init(|| raster))
    }
}

/// 笔尖资源库（加载 `assets/brush_shapes/*.svg` 与用户自定义 `.svg`/`.png`）。
#[derive(Debug, Default)]
pub struct BrushShapeLibrary {
    shapes: Vec<BrushShapeDefinition>,
    embedded_bytes: HashMap<String, Arc<Vec<u8>>>,
    raster_cache: HashMap<String, Arc<BrushTipAsset>>,
    shape_directory: Option<PathBuf>,
}

impl BrushShapeLibrary {
    /// 从指定内置笔尖目录（如 `assets/brush_shapes`）与可选用户笔尖目录加载。
    pub fn load(builtin_shapes_dir: Option<&Path>, user_shapes_dir: Option<&Path>) -> Result<Self> {
        #[cfg(not(target_family = "wasm"))]
        let shape_directory = user_shapes_dir.map(Path::to_path_buf);
        #[cfg(target_family = "wasm")]
        let shape_directory = None;

        let mut lib = Self {
            shapes: Vec::new(),
            embedded_bytes: HashMap::new(),
            raster_cache: HashMap::new(),
            shape_directory,
        };

        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(dir) = builtin_shapes_dir {
                if dir.exists() {
                    lib.scan_dir(dir, true)?;
                }
            }
            if let Some(dir) = user_shapes_dir {
                fs::create_dir_all(dir)?;
                lib.scan_dir(dir, false)?;
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = (builtin_shapes_dir, user_shapes_dir);
            const EMBEDDED_SHAPES: &[(&str, &[u8])] = &[
                (
                    "circle",
                    include_bytes!("../../../../assets/brush_shapes/circle.svg"),
                ),
                (
                    "square",
                    include_bytes!("../../../../assets/brush_shapes/square.svg"),
                ),
                (
                    "star",
                    include_bytes!("../../../../assets/brush_shapes/star.svg"),
                ),
                (
                    "triangle",
                    include_bytes!("../../../../assets/brush_shapes/triangle.svg"),
                ),
            ];
            for &(id, bytes) in EMBEDDED_SHAPES {
                lib.shapes.push(BrushShapeDefinition {
                    id: id.to_string(),
                    name: title_case_id(id),
                    file_type: BrushShapeFileType::Svg,
                    source: BrushShapeSource::BuiltIn,
                    file_path: None,
                    built_in_shape: BrushShape::from_id(id),
                });
                lib.embedded_bytes
                    .insert(id.to_string(), Arc::new(bytes.to_vec()));
            }
        }
        lib.shapes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(lib)
    }

    #[cfg(not(target_family = "wasm"))]
    fn scan_dir(&mut self, dir: &Path, is_builtin: bool) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let Some(file_type) = BrushShapeFileType::from_str_loose(ext) else {
                continue;
            };
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if self.shapes.iter().any(|s| s.id == id) {
                continue;
            }
            let built_in_shape = BrushShape::from_id(id);
            self.shapes.push(BrushShapeDefinition {
                id: id.to_string(),
                name: title_case_id(id),
                file_type,
                source: if is_builtin || built_in_shape.is_some() {
                    BrushShapeSource::BuiltIn
                } else {
                    BrushShapeSource::User
                },
                file_path: Some(path),
                built_in_shape,
            });
        }
        Ok(())
    }

    pub fn shapes(&self) -> &[BrushShapeDefinition] {
        &self.shapes
    }

    pub fn resolve(&self, id: &str) -> Option<&BrushShapeDefinition> {
        self.shapes.iter().find(|s| s.id == id)
    }

    pub fn display_name_for(&self, shape_id: &str, locale_tag: &str) -> String {
        if let Some(builtin_name) = builtin_shape_display_name(shape_id, locale_tag) {
            return builtin_name.to_string();
        }
        self.resolve(shape_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| title_case_id(shape_id))
    }

    /// 注册内存中的笔尖字节（例如从 `.mrb` 笔刷包内嵌提取的笔尖）。
    pub fn register_embedded_shape(
        &mut self,
        id: &str,
        bytes: Vec<u8>,
        file_type: BrushShapeFileType,
    ) -> String {
        let sanitized = sanitize_file_id(id, "shape");
        if BrushShape::from_id(&sanitized).is_some() && self.resolve(&sanitized).is_some() {
            return sanitized;
        }
        if let Some(existing) = self.load_shape_bytes(&sanitized).ok() {
            if shape_bytes_equal(&existing, &bytes, file_type) {
                return sanitized;
            }
        }
        let mut final_id = sanitized.clone();
        if self.resolve(&final_id).is_some() {
            let mut suffix = 2usize;
            while self.resolve(&format!("{sanitized}_{suffix}")).is_some() {
                suffix += 1;
            }
            final_id = format!("{sanitized}_{suffix}");
        }
        self.embedded_bytes
            .insert(final_id.clone(), Arc::new(bytes));
        self.shapes.push(BrushShapeDefinition {
            id: final_id.clone(),
            name: title_case_id(&final_id),
            file_type,
            source: BrushShapeSource::Imported,
            file_path: None,
            built_in_shape: BrushShape::from_id(&final_id),
        });
        final_id
    }

    /// 导入自定义笔尖并持久化到用户笔尖目录（若配置了目录）。
    pub fn import_shape_bytes(
        &mut self,
        id: &str,
        bytes: &[u8],
        file_type: BrushShapeFileType,
    ) -> Result<String> {
        let Some(dir) = self.shape_directory.clone() else {
            return Ok(self.register_embedded_shape(id, bytes.to_vec(), file_type));
        };
        fs::create_dir_all(&dir)?;
        let sanitized = sanitize_file_id(id, "shape");
        let ext = file_type.as_str();
        let mut final_id = sanitized.clone();
        let mut path = dir.join(format!("{final_id}.{ext}"));
        if path.exists() {
            let existing = fs::read(&path)?;
            if !shape_bytes_equal(&existing, bytes, file_type) {
                let mut suffix = 2usize;
                loop {
                    let cand_id = format!("{sanitized}_{suffix}");
                    let cand_path = dir.join(format!("{cand_id}.{ext}"));
                    if !cand_path.exists() {
                        final_id = cand_id;
                        path = cand_path;
                        break;
                    }
                    let cand_bytes = fs::read(&cand_path)?;
                    if shape_bytes_equal(&cand_bytes, bytes, file_type) {
                        return Ok(cand_id);
                    }
                    suffix += 1;
                }
            }
        }
        fs::write(&path, bytes)?;
        if self.resolve(&final_id).is_none() {
            self.shapes.push(BrushShapeDefinition {
                id: final_id.clone(),
                name: title_case_id(&final_id),
                file_type,
                source: BrushShapeSource::Imported,
                file_path: Some(path),
                built_in_shape: BrushShape::from_id(&final_id),
            });
        }
        Ok(final_id)
    }

    pub fn load_shape_bytes(&self, id: &str) -> Result<Vec<u8>> {
        if let Some(embedded) = self.embedded_bytes.get(id) {
            return Ok(embedded.as_ref().clone());
        }
        let shape = self
            .resolve(id)
            .ok_or_else(|| FormatError::NotFound(format!("未找到笔尖: {id}")))?;
        if let Some(ref path) = shape.file_path {
            return Ok(fs::read(path)?);
        }
        Err(FormatError::NotFound(format!("笔尖缺少数据来源: {id}")))
    }

    /// 取得可按需解码的笔尖，不读取文件或分配像素。
    pub fn tip_asset(&mut self, id: &str, size: Option<u32>) -> Result<&Arc<BrushTipAsset>> {
        if self
            .raster_cache
            .get(id)
            .is_none_or(|entry| entry.size != size)
        {
            let shape = self
                .resolve(id)
                .ok_or_else(|| FormatError::NotFound(format!("未找到笔尖: {id}")))?;
            let asset = BrushTipAsset {
                shape: shape.clone(),
                size,
                bytes: self.embedded_bytes.get(id).cloned(),
                raster: OnceLock::new(),
                decoding: Mutex::new(()),
            };
            self.raster_cache.insert(id.to_string(), Arc::new(asset));
        }
        self.raster_cache
            .get(id)
            .ok_or_else(|| FormatError::NotFound(format!("笔尖栅格缓存缺失: {id}")))
    }

    /// 栅格化并缓存指定笔尖遮罩。
    pub fn load_raster(&mut self, id: &str, size: Option<u32>) -> Result<&BrushShapeRaster> {
        self.tip_asset(id, size)?.raster()
    }
}
