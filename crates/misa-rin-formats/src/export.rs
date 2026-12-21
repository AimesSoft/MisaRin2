//! 位图导出（PNG / WebP 有损 & 无损）、缩放重采样、0–9 级二次边缘柔化、
//! 位图转 SVG 矢量化（色彩量化 + 轮廓追踪 + Douglas-Peucker 简化），以及常规图像与 SVG 栅格化导入。
//!
//! 对照原 Dart `lib/canvas/canvas_exporter.dart`、`lib/app/utils/svg_rasterizer.dart`
//! 与 `lib/app/dialogs/export_dialog.dart` 1:1 实现。

use std::collections::HashMap;
use std::fmt::Write as _;

use image::ImageEncoder;
use serde::{Deserialize, Serialize};

use crate::blend::{
    argb_to_rgba, composite_layers_argb, rgba_to_argb, unpremultiply_rgba_in_place,
};
use crate::rin::{
    CanvasCreationLogic, CanvasLayerData, CanvasSettings, ProjectDocument, generate_layer_id,
};
use crate::{FormatError, Result};

/// 默认 SVG 栅格化导入最长边像素。
pub const DEFAULT_SVG_RASTER_SIZE_PX: u32 = 1024;
/// SVG 栅格化允许的最小最长边像素。
pub const MIN_SVG_RASTER_SIZE_PX: u32 = 16;
/// SVG 栅格化允许的最大最长边像素。
pub const MAX_SVG_RASTER_SIZE_PX: u32 = 16384;

/// 导出模式（位图或矢量）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportMode {
    Bitmap,
    Vector,
}

/// 位图导出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BitmapFormat {
    Png,
    Webp,
}

/// 导出缩放重采样算法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ResampleFilter {
    /// 最近邻（保留锐利像素边界，与原 Dart `FilterQuality.none` 一致）
    #[default]
    Nearest,
    /// 双线性插值（平滑缩放）
    Bilinear,
}

/// 完整导出选项（对应 `export_dialog.dart` 的 `CanvasExportOptions`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportOptions {
    pub mode: ExportMode,
    /// 目标宽度（可选；未指定时按 `scale` 或原尺寸计算）
    pub width: Option<u32>,
    /// 目标高度（可选；未指定时按 `scale` 或原尺寸计算）
    pub height: Option<u32>,
    /// 缩放倍率（常用 0.25x–4.0x；若同时指定 width/height 则优先使用自定义尺寸）
    pub scale: f64,
    pub bitmap_format: BitmapFormat,
    pub resample: ResampleFilter,
    pub webp_lossless: bool,
    /// WebP 有损质量（1–100）
    pub webp_quality: u8,
    pub edge_softening_enabled: bool,
    /// 二次边缘柔化等级（0–9）
    pub edge_softening_level: u32,
    /// 矢量化颜色数（2–16，内部兼容 1–32）
    pub vector_max_colors: usize,
    /// Douglas-Peucker 简化容差（推荐 0.5–4.0，默认 1.2）
    pub vector_simplify_epsilon: f64,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            mode: ExportMode::Bitmap,
            width: None,
            height: None,
            scale: 1.0,
            bitmap_format: BitmapFormat::Png,
            resample: ResampleFilter::Nearest,
            webp_lossless: false,
            webp_quality: 85,
            edge_softening_enabled: false,
            edge_softening_level: 2,
            vector_max_colors: 8,
            vector_simplify_epsilon: 1.2,
        }
    }
}

/// 解码后的位图或栅格化 SVG 图像（直通 RGBA8888）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub is_svg_rasterized: bool,
}

/// 合成所有图层并导出为 RGBA8888 字节（可选应用 0–9 级二次边缘柔化）。
pub fn export_to_rgba(
    settings: &CanvasSettings,
    layers: &[CanvasLayerData],
    apply_edge_softening: bool,
    edge_softening_level: u32,
) -> Result<(u32, u32, Vec<u8>)> {
    let width = settings.width.round();
    let height = settings.height.round();
    if width <= 0.0 || height <= 0.0 {
        return Err(FormatError::InvalidData("画布尺寸必须大于 0".into()));
    }
    let width = width as u32;
    let height = height as u32;

    let mut argb = composite_layers_argb(width as usize, height as usize, layers);
    if apply_edge_softening {
        argb = apply_edge_softening_argb(argb, width, height, edge_softening_level);
    }
    Ok((width, height, argb_to_rgba(&argb)))
}

/// 调用 `misa-rin-engine` CPU 抗锯齿管线执行 0–9 级导出二次边缘柔化（输入/输出为 ARGB `u32`）。
pub fn apply_edge_softening_argb(
    pixels: Vec<u32>,
    width: u32,
    height: u32,
    level: u32,
) -> Vec<u32> {
    if pixels.is_empty() || width == 0 || height == 0 {
        return pixels;
    }
    let clamped_level = level.min(9);
    let result = misa_rin_engine::api::cpu_filters::cpu_filters_apply_antialias_rgba(
        pixels,
        width,
        height,
        clamped_level,
        false,
    );
    result.pixels
}

/// 对 RGBA8888 像素缓冲直接应用 0–9 级二次边缘柔化。
pub fn apply_edge_softening_rgba(rgba: &[u8], width: u32, height: u32, level: u32) -> Vec<u8> {
    let argb = rgba_to_argb(rgba);
    let softened = apply_edge_softening_argb(argb, width, height, level);
    argb_to_rgba(&softened)
}

/// 缩放重采样 RGBA8888（支持最近邻 `Nearest` 与双线性 `Bilinear`）。
pub fn resize_rgba(
    src: &[u8],
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
    filter: ResampleFilter,
) -> Result<Vec<u8>> {
    if src_width == 0 || src_height == 0 || dst_width == 0 || dst_height == 0 {
        return Err(FormatError::InvalidData("缩放图像尺寸必须大于 0".into()));
    }
    let expected = (src_width as usize) * (src_height as usize) * 4;
    if src.len() != expected {
        return Err(FormatError::InvalidData(
            "源 RGBA 字节长度与尺寸不匹配".into(),
        ));
    }
    if src_width == dst_width && src_height == dst_height {
        return Ok(src.to_vec());
    }

    let sw = src_width as usize;
    let sh = src_height as usize;
    let dw = dst_width as usize;
    let dh = dst_height as usize;
    let mut out = vec![0u8; dw * dh * 4];

    match filter {
        ResampleFilter::Nearest => {
            for y in 0..dh {
                let sy = ((y as f64 + 0.5) * (sh as f64) / (dh as f64)).floor() as usize;
                let sy = sy.min(sh - 1);
                for x in 0..dw {
                    let sx = ((x as f64 + 0.5) * (sw as f64) / (dw as f64)).floor() as usize;
                    let sx = sx.min(sw - 1);
                    let src_idx = (sy * sw + sx) * 4;
                    let dst_idx = (y * dw + x) * 4;
                    out[dst_idx..dst_idx + 4].copy_from_slice(&src[src_idx..src_idx + 4]);
                }
            }
        }
        ResampleFilter::Bilinear => {
            for y in 0..dh {
                let fy = ((y as f64 + 0.5) * (sh as f64) / (dh as f64) - 0.5)
                    .clamp(0.0, (sh - 1) as f64);
                let y0 = fy.floor() as usize;
                let y1 = (y0 + 1).min(sh - 1);
                let wy = fy - y0 as f64;

                for x in 0..dw {
                    let fx = ((x as f64 + 0.5) * (sw as f64) / (dw as f64) - 0.5)
                        .clamp(0.0, (sw - 1) as f64);
                    let x0 = fx.floor() as usize;
                    let x1 = (x0 + 1).min(sw - 1);
                    let wx = fx - x0 as f64;

                    let i00 = (y0 * sw + x0) * 4;
                    let i10 = (y0 * sw + x1) * 4;
                    let i01 = (y1 * sw + x0) * 4;
                    let i11 = (y1 * sw + x1) * 4;

                    let w00 = (1.0 - wx) * (1.0 - wy);
                    let w10 = wx * (1.0 - wy);
                    let w01 = (1.0 - wx) * wy;
                    let w11 = wx * wy;

                    let dst_idx = (y * dw + x) * 4;
                    // 预乘加权避免透明边缘黑边
                    let a00 = src[i00 + 3] as f64;
                    let a10 = src[i10 + 3] as f64;
                    let a01 = src[i01 + 3] as f64;
                    let a11 = src[i11 + 3] as f64;
                    let out_a = w00 * a00 + w10 * a10 + w01 * a01 + w11 * a11;

                    if out_a <= 1e-6 {
                        out[dst_idx..dst_idx + 4].fill(0);
                    } else {
                        for c in 0..3 {
                            let premul = w00 * src[i00 + c] as f64 * a00
                                + w10 * src[i10 + c] as f64 * a10
                                + w01 * src[i01 + c] as f64 * a01
                                + w11 * src[i11 + c] as f64 * a11;
                            out[dst_idx + c] = (premul / out_a).round().clamp(0.0, 255.0) as u8;
                        }
                        out[dst_idx + 3] = out_a.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }

    Ok(out)
}

/// 将 RGBA8888 编码为 PNG 字节流。
pub fn encode_png_rgba(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| FormatError::InvalidData(format!("PNG 编码失败: {e}")))?;
    Ok(out)
}

/// 将 RGBA8888 以极速低延迟模式编码为标准 PNG（`CompressionType::Fast` + `FilterType::NoFilter`），
/// 专为实时预览播放与滑块拖动设计，全平台兼容且比默认自适应压缩快 20–40 倍。
pub fn encode_png_rgba_fast(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::with_capacity((rgba.len() / 4).max(4096));
    let encoder =
        PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::NoFilter);
    encoder
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| FormatError::InvalidData(format!("快速 PNG 编码失败: {e}")))?;
    Ok(out)
}

/// 将 RGBA8888 编码为 WebP 字节流（全平台纯 Rust 零 C 依赖：
/// 无损走 `image-webp` VP8L，有损走 `webp-lossy` VP8 + VP8L 压缩 Alpha）。
pub fn encode_webp_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    lossless: bool,
    quality: u8,
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 {
        return Err(FormatError::InvalidData("WebP 图像尺寸必须大于 0".into()));
    }
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected {
        return Err(FormatError::InvalidData("WebP 源 RGBA 长度不匹配".into()));
    }
    if lossless {
        let mut out = Vec::new();
        let encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut out);
        encoder
            .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|e| FormatError::InvalidData(format!("WebP 无损编码失败: {e}")))?;
        Ok(out)
    } else {
        let q = quality.clamp(1, 100) as f32;
        let encoder = webp_lossy::Encoder::new(webp_lossy::Config::new(q));
        encoder
            .encode_rgba(width, height, rgba)
            .map_err(|e| FormatError::InvalidData(format!("WebP 有损编码失败: {e}")))
    }
}

/// 根据 `ExportOptions` 统一导出画布（PNG / WebP / SVG）。
pub fn export_document(document: &ProjectDocument, options: &ExportOptions) -> Result<Vec<u8>> {
    match options.mode {
        ExportMode::Vector => export_to_svg(
            &document.settings,
            &document.layers,
            options.vector_max_colors,
            options.vector_simplify_epsilon,
        ),
        ExportMode::Bitmap => {
            let (base_w, base_h, rgba) = export_to_rgba(
                &document.settings,
                &document.layers,
                options.edge_softening_enabled,
                options.edge_softening_level,
            )?;
            let (out_w, out_h) = resolve_output_dimensions(base_w, base_h, options)?;
            let final_rgba = if out_w != base_w || out_h != base_h {
                resize_rgba(&rgba, base_w, base_h, out_w, out_h, options.resample)?
            } else {
                rgba
            };
            match options.bitmap_format {
                BitmapFormat::Png => encode_png_rgba(&final_rgba, out_w, out_h),
                BitmapFormat::Webp => encode_webp_rgba(
                    &final_rgba,
                    out_w,
                    out_h,
                    options.webp_lossless,
                    options.webp_quality,
                ),
            }
        }
    }
}

fn resolve_output_dimensions(
    base_w: u32,
    base_h: u32,
    options: &ExportOptions,
) -> Result<(u32, u32)> {
    if let (Some(w), Some(h)) = (options.width, options.height) {
        if w == 0 || h == 0 {
            return Err(FormatError::InvalidData("输出尺寸必须大于 0".into()));
        }
        return Ok((w.clamp(1, 100_000), h.clamp(1, 100_000)));
    }
    let scale = if options.scale.is_finite() && options.scale > 0.0 {
        options.scale
    } else {
        1.0
    };
    let out_w = ((base_w as f64 * scale).round() as u32).clamp(1, 100_000);
    let out_h = ((base_h as f64 * scale).round() as u32).clamp(1, 100_000);
    Ok((out_w, out_h))
}

// ---------------------------------------------------------------------------
// 位图转 SVG 矢量化（4-bit 色彩量化 + 网格边界追踪 + Douglas-Peucker 路径简化）
// ---------------------------------------------------------------------------

/// 将画布图层合成并矢量化为标准 `.svg` 字节流。
pub fn export_to_svg(
    settings: &CanvasSettings,
    layers: &[CanvasLayerData],
    max_colors: usize,
    simplify_epsilon: f64,
) -> Result<Vec<u8>> {
    let (width, height, rgba) = export_to_rgba(settings, layers, false, 0)?;
    vectorize_rgba_to_svg(&rgba, width, height, max_colors, simplify_epsilon)
}

/// 将 RGBA8888 位图矢量化为标准 `.svg` UTF-8 字节流。
pub fn vectorize_rgba_to_svg(
    rgba: &[u8],
    width: u32,
    height: u32,
    max_colors: usize,
    simplify_epsilon: f64,
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 {
        return Err(FormatError::InvalidData("画布尺寸必须大于 0".into()));
    }
    if max_colors == 0 {
        return Err(FormatError::InvalidData("颜色数量必须大于 0".into()));
    }
    let shapes = vectorize_rgba(
        rgba,
        width as usize,
        height as usize,
        max_colors.clamp(1, 32),
        simplify_epsilon.clamp(0.0, 8.0),
    );
    if shapes.is_empty() {
        return Err(FormatError::InvalidData(
            "当前画面为空，无法导出矢量图".into(),
        ));
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );

    for shape in &shapes {
        let fill = format!("#{:02x}{:02x}{:02x}", shape.r, shape.g, shape.b);
        let opacity = shape.opacity.clamp(0.0, 1.0);
        let mut path_data = String::new();
        for polygon in &shape.polygons {
            if polygon.len() < 3 {
                continue;
            }
            let _ = write!(path_data, "M{:.2} {:.2}", polygon[0].0, polygon[0].1);
            for &(x, y) in &polygon[1..] {
                let _ = write!(path_data, " L{:.2} {:.2}", x, y);
            }
            path_data.push_str(" Z ");
        }
        let trimmed = path_data.trim();
        if trimmed.is_empty() {
            continue;
        }
        let _ = write!(out, "<path fill=\"{fill}\" fill-rule=\"evenodd\"");
        if opacity < 0.999 {
            let _ = write!(out, " fill-opacity=\"{opacity:.3}\"");
        }
        let _ = writeln!(out, " d=\"{trimmed}\"/>");
    }

    out.push_str("</svg>");
    Ok(out.into_bytes())
}

#[derive(Default)]
struct VectorPaletteBucket {
    count: usize,
    sum_r: u64,
    sum_g: u64,
    sum_b: u64,
}

struct VectorColorPaths {
    r: u8,
    g: u8,
    b: u8,
    opacity: f64,
    polygons: Vec<Vec<(f64, f64)>>,
}

#[derive(Clone, Copy)]
struct GridEdge {
    start: usize,
    end: usize,
}

fn vectorize_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
    max_colors: usize,
    simplify_epsilon: f64,
) -> Vec<VectorColorPaths> {
    if rgba.len() < width * height * 4 || width == 0 || height == 0 {
        return Vec::new();
    }
    let palette = extract_vector_palette(rgba, max_colors);
    if palette.is_empty() {
        return Vec::new();
    }

    let pixel_count = width * height;
    const INVALID_LABEL: u8 = 0xFF;
    let mut labels = vec![INVALID_LABEL; pixel_count];
    let mut counts = vec![0usize; palette.len()];
    let mut alpha_sum = vec![0u64; palette.len()];

    for (p, px) in rgba.chunks_exact(4).take(pixel_count).enumerate() {
        let a = px[3];
        if a == 0 {
            continue;
        }
        let r = px[0] as i32;
        let g = px[1] as i32;
        let b = px[2] as i32;
        let mut best_idx = 0usize;
        let mut best_score = i32::MAX;
        for (c, &(pr, pg, pb)) in palette.iter().enumerate() {
            let dr = r - pr as i32;
            let dg = g - pg as i32;
            let db = b - pb as i32;
            let score = dr * dr + dg * dg + db * db;
            if score < best_score {
                best_score = score;
                best_idx = c;
            }
        }
        labels[p] = best_idx as u8;
        counts[best_idx] += 1;
        alpha_sum[best_idx] += a as u64;
    }

    let mut shapes = Vec::new();
    for (c, &(r, g, b)) in palette.iter().enumerate() {
        if counts[c] == 0 {
            continue;
        }
        let mut mask = vec![0u8; pixel_count];
        for i in 0..pixel_count {
            if labels[i] as usize == c {
                mask[i] = 1;
            }
        }
        let polygons = mask_to_polygons(&mask, width, height, simplify_epsilon);
        if polygons.is_empty() {
            continue;
        }
        let opacity = (alpha_sum[c] as f64 / (counts[c] as f64 * 255.0)).clamp(0.0, 1.0);
        shapes.push(VectorColorPaths {
            r,
            g,
            b,
            opacity,
            polygons,
        });
    }
    shapes
}

fn extract_vector_palette(rgba: &[u8], max_colors: usize) -> Vec<(u8, u8, u8)> {
    const STEP: u8 = 16; // 4-bit per channel
    let mut buckets: HashMap<u32, VectorPaletteBucket> = HashMap::new();
    for px in rgba.chunks_exact(4) {
        if px[3] == 0 {
            continue;
        }
        let qr = ((px[0] / STEP) * STEP) as u32;
        let qg = ((px[1] / STEP) * STEP) as u32;
        let qb = ((px[2] / STEP) * STEP) as u32;
        let key = (qr << 16) | (qg << 8) | qb;
        let bucket = buckets.entry(key).or_default();
        bucket.count += 1;
        bucket.sum_r += px[0] as u64;
        bucket.sum_g += px[1] as u64;
        bucket.sum_b += px[2] as u64;
    }

    let mut sorted: Vec<(u32, VectorPaletteBucket)> = buckets.into_iter().collect();
    sorted.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(&b.0)));

    sorted
        .into_iter()
        .take(max_colors)
        .map(|(_, b)| {
            let count = b.count.max(1) as f64;
            (
                (b.sum_r as f64 / count).round().clamp(0.0, 255.0) as u8,
                (b.sum_g as f64 / count).round().clamp(0.0, 255.0) as u8,
                (b.sum_b as f64 / count).round().clamp(0.0, 255.0) as u8,
            )
        })
        .collect()
}

fn mask_to_polygons(
    mask: &[u8],
    width: usize,
    height: usize,
    simplify_epsilon: f64,
) -> Vec<Vec<(f64, f64)>> {
    let point_stride = width + 1;
    let encode_pt = |x: usize, y: usize| -> usize { y * point_stride + x };
    let decode_pt = |key: usize| -> (f64, f64) {
        let y = key / point_stride;
        let x = key - y * point_stride;
        (x as f64, y as f64)
    };

    let mut edges = Vec::new();
    for y in 0..height {
        let row_offset = y * width;
        for x in 0..width {
            if mask[row_offset + x] == 0 {
                continue;
            }
            let top_empty = y == 0 || mask[row_offset + x - width] == 0;
            let bottom_empty = y == height - 1 || mask[row_offset + x + width] == 0;
            let left_empty = x == 0 || mask[row_offset + x - 1] == 0;
            let right_empty = x == width - 1 || mask[row_offset + x + 1] == 0;

            if top_empty {
                edges.push(GridEdge {
                    start: encode_pt(x, y),
                    end: encode_pt(x + 1, y),
                });
            }
            if right_empty {
                edges.push(GridEdge {
                    start: encode_pt(x + 1, y),
                    end: encode_pt(x + 1, y + 1),
                });
            }
            if bottom_empty {
                edges.push(GridEdge {
                    start: encode_pt(x + 1, y + 1),
                    end: encode_pt(x, y + 1),
                });
            }
            if left_empty {
                edges.push(GridEdge {
                    start: encode_pt(x, y + 1),
                    end: encode_pt(x, y),
                });
            }
        }
    }

    if edges.is_empty() {
        return Vec::new();
    }

    let mut edges_from: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, edge) in edges.iter().enumerate() {
        edges_from.entry(edge.start).or_default().push(i);
    }

    let mut used = vec![false; edges.len()];
    let mut polygons = Vec::new();

    for i in 0..edges.len() {
        if used[i] {
            continue;
        }
        let mut points = Vec::new();
        let mut current = i;
        let start_key = edges[i].start;
        let mut closed = false;

        loop {
            let edge = edges[current];
            used[current] = true;
            if points.is_empty() {
                points.push(decode_pt(edge.start));
            }
            points.push(decode_pt(edge.end));
            if edge.end == start_key {
                closed = true;
                break;
            }
            let next = edges_from.get_mut(&edge.end).and_then(|cands| {
                while let Some(cand) = cands.pop() {
                    if !used[cand] {
                        return Some(cand);
                    }
                }
                None
            });
            match next {
                Some(idx) => current = idx,
                None => break,
            }
        }

        if points.len() < 3 || !closed {
            continue;
        }
        if points.first() != points.last() {
            points.push(points[0]);
        }
        let simplified = simplify_polygon(&points, simplify_epsilon);
        if simplified.len() < 3 {
            continue;
        }
        if polygon_area(&simplified).abs() < 0.5 {
            continue;
        }
        polygons.push(simplified);
    }

    polygons
}

fn polygon_area(points: &[(f64, f64)]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let closed = points.first() == points.last();
    let limit = if closed {
        points.len() - 1
    } else {
        points.len()
    };
    let mut area = 0.0;
    for i in 0..limit {
        let p1 = points[i];
        let p2 = points[(i + 1) % limit];
        area += p1.0 * p2.1 - p2.0 * p1.1;
    }
    area * 0.5
}

fn simplify_polygon(points: &[(f64, f64)], epsilon: f64) -> Vec<(f64, f64)> {
    if points.len() <= 3 || epsilon <= 0.0 {
        return points.to_vec();
    }
    let mut work = points.to_vec();
    if work.first() != work.last() {
        work.push(work[0]);
    }
    let mut simplified = rdp(&work, epsilon);
    if !simplified.is_empty() && simplified.first() != simplified.last() {
        simplified.push(simplified[0]);
    }
    simplified
}

fn rdp(pts: &[(f64, f64)], epsilon: f64) -> Vec<(f64, f64)> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let mut max_dist = 0.0;
    let mut index = 0usize;
    for (i, &pt) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = point_to_segment_distance(pt, first, last);
        if d > max_dist {
            max_dist = d;
            index = i;
        }
    }
    if max_dist > epsilon {
        let mut left = rdp(&pts[..=index], epsilon);
        let right = rdp(&pts[index..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

fn point_to_segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    if dx == 0.0 && dy == 0.0 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt();
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let proj_x = a.0 + t * dx;
    let proj_y = a.1 + t * dy;
    ((p.0 - proj_x).powi(2) + (p.1 - proj_y).powi(2)).sqrt()
}

// ---------------------------------------------------------------------------
// 常规图像导入（PNG/JPG/BMP/GIF/WebP）与 SVG 指定最长边栅格化导入
// ---------------------------------------------------------------------------

/// 规范化 SVG 栅格化最长边像素（默认 1024，范围 16..=16384）。
pub fn normalize_svg_raster_size(raster_size_px: Option<u32>) -> u32 {
    raster_size_px
        .unwrap_or(DEFAULT_SVG_RASTER_SIZE_PX)
        .clamp(MIN_SVG_RASTER_SIZE_PX, MAX_SVG_RASTER_SIZE_PX)
}

/// 解码常规位图（PNG / JPEG / BMP / GIF / WebP）为直通 RGBA8888。
pub fn decode_bitmap_image(bytes: &[u8]) -> Result<DecodedImage> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| FormatError::InvalidData(format!("图像解码失败: {e}")))?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(DecodedImage {
        width,
        height,
        rgba: rgba.into_raw(),
        is_svg_rasterized: false,
    })
}

/// 将 SVG 按指定最长边（默认 1024px）等比栅格化为直通 RGBA8888。
pub fn rasterize_svg(bytes: &[u8], raster_size_px: Option<u32>) -> Result<DecodedImage> {
    let longest_side = normalize_svg_raster_size(raster_size_px);
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(bytes, &opt)
        .map_err(|e| FormatError::InvalidData(format!("SVG 解析失败: {e}")))?;
    let src = tree.size();

    let (target_w, target_h, scale) = if src.width().is_finite()
        && src.height().is_finite()
        && src.width() > 0.0
        && src.height() > 0.0
    {
        let src_longest = src.width().max(src.height());
        let s = longest_side as f32 / src_longest;
        let w = (src.width() * s).round().max(1.0) as u32;
        let h = (src.height() * s).round().max(1.0) as u32;
        (w, h, s)
    } else {
        (longest_side, longest_side, 1.0)
    };

    let mut pixmap = resvg::tiny_skia::Pixmap::new(target_w, target_h)
        .ok_or_else(|| FormatError::InvalidData("无法创建 SVG 栅格化画布".into()))?;
    let transform = if (scale - 1.0).abs() > f32::EPSILON {
        resvg::tiny_skia::Transform::from_scale(scale, scale)
    } else {
        resvg::tiny_skia::Transform::identity()
    };
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let mut rgba = pixmap.take();
    unpremultiply_rgba_in_place(&mut rgba);
    Ok(DecodedImage {
        width: target_w,
        height: target_h,
        rgba,
        is_svg_rasterized: true,
    })
}

/// 自动识别并解码位图或 SVG（先尝试常规位图，失败后回退 SVG 栅格化）。
pub fn decode_bitmap_or_svg(bytes: &[u8], svg_raster_size_px: Option<u32>) -> Result<DecodedImage> {
    match decode_bitmap_image(bytes) {
        Ok(img) => Ok(img),
        Err(bitmap_err) => rasterize_svg(bytes, svg_raster_size_px).map_err(|_| bitmap_err),
    }
}

/// 将位图或 SVG 字节流导入为新的 `ProjectDocument`（含可选隐藏的白色背景层 + 图像层）。
pub fn import_image_as_document(
    bytes: &[u8],
    name: Option<&str>,
    svg_raster_size_px: Option<u32>,
    hide_background_layer: bool,
) -> Result<ProjectDocument> {
    let decoded = decode_bitmap_or_svg(bytes, svg_raster_size_px)?;
    let resolved_name = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("导入图像")
        .to_string();

    let settings = CanvasSettings {
        width: decoded.width as f32,
        height: decoded.height as f32,
        background_color: 0xFFFF_FFFF,
        creation_logic: CanvasCreationLogic::MultiThread,
    };

    let mut doc = ProjectDocument::new_project(settings, resolved_name.clone());
    if let Some(bg) = doc.layers.first_mut() {
        bg.visible = !hide_background_layer;
    }
    let mut img_layer = CanvasLayerData::new(generate_layer_id(), resolved_name);
    img_layer.visible = true;
    img_layer.bitmap = Some(decoded.rgba);
    img_layer.bitmap_width = Some(decoded.width);
    img_layer.bitmap_height = Some(decoded.height);
    img_layer.bitmap_left = Some(0);
    img_layer.bitmap_top = Some(0);

    if doc.layers.len() > 1 {
        doc.layers[1] = img_layer;
    } else {
        doc.layers.push(img_layer);
    }
    Ok(doc)
}

/// 单帧解码后的预览图（已预编码为 PNG 字节流）。
#[derive(Debug, Clone)]
pub struct DecodedMediaFrame {
    pub png_bytes: Vec<u8>,
    pub delay_ms: u32,
}

/// 静态图或 GIF 动图的多帧预览解码结果。
#[derive(Debug, Clone)]
pub struct DecodedMedia {
    pub width: u32,
    pub height: u32,
    pub is_gif: bool,
    pub frames: Vec<DecodedMediaFrame>,
}

fn fit_preview_dimensions(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (1, 1);
    }
    let mw = max_w.max(1);
    let mh = max_h.max(1);
    if w <= mw && h <= mh {
        return (w, h);
    }
    let scale = (mw as f64 / w as f64).min(mh as f64 / h as f64);
    let nw = ((w as f64 * scale).round() as u32).clamp(1, mw);
    let nh = ((h as f64 * scale).round() as u32).clamp(1, mh);
    (nw, nh)
}

/// 解码静态图（PNG/JPEG/WebP/BMP/SVG）或 GIF 动图，输出适合插件详情窗口直接播放的 PNG 帧序列。
pub fn decode_media_for_preview(
    bytes: &[u8],
    max_width: u32,
    max_height: u32,
    max_gif_frames: usize,
) -> Result<DecodedMedia> {
    use image::AnimationDecoder;

    if bytes.is_empty() {
        return Err(FormatError::InvalidData("媒体数据为空".into()));
    }

    let is_gif_magic = bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a");
    if is_gif_magic {
        let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes))
            .map_err(|e| FormatError::InvalidData(format!("GIF 解码失败: {e}")))?;
        let raw_frames = decoder
            .into_frames()
            .collect_frames()
            .map_err(|e| FormatError::InvalidData(format!("GIF 帧解码失败: {e}")))?;
        if raw_frames.is_empty() {
            return Err(FormatError::InvalidData("GIF 不包含任何帧".into()));
        }

        let cap = max_gif_frames.max(1);
        let total = raw_frames.len();
        let stride = if total > cap { total.div_ceil(cap) } else { 1 };

        let mut out_frames: Vec<DecodedMediaFrame> = Vec::with_capacity(total.min(cap));
        let mut out_w = 0u32;
        let mut out_h = 0u32;
        let mut pending_delay: u32 = 0;

        for (idx, frame) in raw_frames.into_iter().enumerate() {
            let (numer, denom) = frame.delay().numer_denom_ms();
            let raw_ms = if denom == 0 { 100 } else { numer / denom };
            let frame_ms = if raw_ms == 0 {
                100
            } else {
                raw_ms.clamp(40, 10_000)
            };

            if idx % stride == 0 {
                let buf = frame.into_buffer();
                let (w, h) = buf.dimensions();
                let (tw, th) = fit_preview_dimensions(w, h, max_width, max_height);
                out_w = tw;
                out_h = th;
                let rgba = if tw == w && th == h {
                    buf.into_raw()
                } else {
                    resize_rgba(buf.as_raw(), w, h, tw, th, ResampleFilter::Bilinear)?
                };
                let png_bytes = encode_png_rgba(&rgba, tw, th)?;
                if let Some(prev) = out_frames.last_mut() {
                    if pending_delay > 0 {
                        prev.delay_ms = prev.delay_ms.saturating_add(pending_delay).min(10_000);
                        pending_delay = 0;
                    }
                }
                out_frames.push(DecodedMediaFrame {
                    png_bytes,
                    delay_ms: frame_ms,
                });
            } else {
                pending_delay = pending_delay.saturating_add(frame_ms);
            }
        }
        if let Some(last) = out_frames.last_mut() {
            if pending_delay > 0 {
                last.delay_ms = last.delay_ms.saturating_add(pending_delay).min(10_000);
            }
        }

        let animated = out_frames.len() > 1;
        return Ok(DecodedMedia {
            width: out_w,
            height: out_h,
            is_gif: animated,
            frames: out_frames,
        });
    }

    let decoded = decode_bitmap_or_svg(bytes, Some(max_width.max(max_height)))?;
    let (tw, th) = fit_preview_dimensions(decoded.width, decoded.height, max_width, max_height);
    let rgba = if tw == decoded.width && th == decoded.height {
        decoded.rgba
    } else {
        resize_rgba(
            &decoded.rgba,
            decoded.width,
            decoded.height,
            tw,
            th,
            ResampleFilter::Bilinear,
        )?
    };
    let png_bytes = encode_png_rgba(&rgba, tw, th)?;
    Ok(DecodedMedia {
        width: tw,
        height: th,
        is_gif: false,
        frames: vec![DecodedMediaFrame {
            png_bytes,
            delay_ms: 0,
        }],
    })
}
