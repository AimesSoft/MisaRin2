//! 色彩范围 5-bit 分桶统计与中位切分减色重映射（1–256 色）。
//!
//! 对照原 Dart `painting_board_filters_color_range_compute.dart` 与 `painting_board_filters.dart` 常量 1:1 实现。

use std::collections::{BTreeMap, HashMap, HashSet};

/// 统计有效颜色的最小 Alpha 阈值。
pub const COLOR_RANGE_ALPHA_THRESHOLD: u8 = 12;
/// 5-bit 分桶步长（每通道 32 档）。
pub const COLOR_RANGE_QUANTIZATION_STEP: u8 = 8;
/// 合并小桶的最小绝对像素数。
pub const COLOR_RANGE_MIN_BUCKET_SIZE: usize = 3;
/// 合并小桶的最小覆盖比例（0.05%）。
pub const COLOR_RANGE_SMALL_BUCKET_FRACTION: f64 = 0.0005;
/// 色彩范围允许的最大目标颜色数。
pub const COLOR_RANGE_MAX_COLORS: usize = 256;

/// 色彩范围减色结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorRangeResult {
    /// 减色后的 RGBA8888 位图（若输入为 `None` 则返回 `None`）。
    pub bitmap: Option<Vec<u8>>,
    /// 减色后的纯色填充 ARGB（若输入为 `None` 则返回 `None`）。
    pub fill_color: Option<u32>,
    /// 实际生成的调色盘 RGB (`0x00RRGGBB`)。
    pub palette: Vec<u32>,
}

/// 统计 RGBA8888 中所有不透明像素（`alpha > 0`）的精确唯一 RGB 色数。
pub fn count_unique_colors_rgba(rgba: &[u8]) -> usize {
    if rgba.is_empty() {
        return 0;
    }
    let mut colors = HashSet::new();
    for px in rgba.chunks_exact(4) {
        if px[3] == 0 {
            continue;
        }
        let rgb = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
        colors.insert(rgb);
    }
    colors.len()
}

/// 使用 5-bit 分桶 + 小桶合并统计当前图层有效色数（上限 256 色，用于色彩范围滑块上限）。
pub fn count_layer_colors(bitmap: Option<&[u8]>, fill_color: Option<u32>) -> usize {
    let raw = build_color_histogram(bitmap, fill_color).len();
    raw.min(COLOR_RANGE_MAX_COLORS)
}

/// 返回未截断的 5-bit 分桶直方图色数（与 Dart `_countUniqueColorsForLayer` 一致）。
pub fn count_layer_histogram_colors(bitmap: Option<&[u8]>, fill_color: Option<u32>) -> usize {
    build_color_histogram(bitmap, fill_color).len()
}

/// 按目标色彩数（1–256）对图层位图和/或填充色执行中位切分减色重映射。
pub fn reduce_color_range(
    bitmap: Option<&[u8]>,
    fill_color: Option<u32>,
    target_colors: usize,
) -> ColorRangeResult {
    let histogram = build_color_histogram(bitmap, fill_color);
    if histogram.is_empty() {
        return ColorRangeResult {
            bitmap: bitmap.map(|b| b.to_vec()),
            fill_color,
            palette: Vec::new(),
        };
    }

    let target = target_colors.clamp(1, COLOR_RANGE_MAX_COLORS);
    let capped_target = target.min(histogram.len()).max(1);
    if capped_target >= histogram.len() {
        let palette = histogram.keys().copied().collect();
        return ColorRangeResult {
            bitmap: bitmap.map(|b| b.to_vec()),
            fill_color,
            palette,
        };
    }

    let mut buckets = vec![ColorRangeBucket::from_histogram(&histogram)];
    while buckets.len() < capped_target {
        let Some(index) = bucket_to_split_index(&buckets) else {
            break;
        };
        let bucket = buckets.remove(index);
        let splits = bucket.split();
        if splits.len() != 2 || splits[0].is_empty() || splits[1].is_empty() {
            buckets.extend(splits);
            break;
        }
        buckets.extend(splits);
    }

    let palette: Vec<u32> = buckets.iter().map(|b| b.average_color()).collect();

    let mut quantized_color_map: HashMap<u32, u32> = HashMap::new();
    let mut quantized_weights: HashMap<u32, usize> = HashMap::new();
    for (&color, &count) in &histogram {
        let quant_key = quantize_color_u32(color);
        let mapped = find_nearest_palette_color(color, &palette);
        let existing_weight = quantized_weights.get(&quant_key).copied();
        if existing_weight.map_or(true, |w| count > w) {
            quantized_color_map.insert(quant_key, mapped);
            quantized_weights.insert(quant_key, count);
        }
    }

    let reduced_bitmap = bitmap.map(|src| {
        let mut out = src.to_vec();
        for px in out.chunks_exact_mut(4) {
            if px[3] == 0 {
                continue;
            }
            let quant_key = quantize_color(px[0], px[1], px[2]);
            let mapped = quantized_color_map
                .get(&quant_key)
                .copied()
                .unwrap_or_else(|| find_nearest_palette_color(quant_key, &palette));
            px[0] = ((mapped >> 16) & 0xff) as u8;
            px[1] = ((mapped >> 8) & 0xff) as u8;
            px[2] = (mapped & 0xff) as u8;
        }
        out
    });

    let mapped_fill = fill_color.map(|fill| {
        let alpha = (fill >> 24) & 0xff;
        if alpha == 0 {
            fill
        } else {
            let quant_key = quantize_color_u32(fill & 0x00FF_FFFF);
            let mapped = quantized_color_map
                .get(&quant_key)
                .copied()
                .unwrap_or_else(|| find_nearest_palette_color(quant_key, &palette));
            (fill & 0xFF00_0000) | (mapped & 0x00FF_FFFF)
        }
    });

    ColorRangeResult {
        bitmap: reduced_bitmap,
        fill_color: mapped_fill,
        palette,
    }
}

#[inline]
fn quantize_color(r: u8, g: u8, b: u8) -> u32 {
    let step = COLOR_RANGE_QUANTIZATION_STEP as u32;
    let qr = (r as u32 / step) * step;
    let qg = (g as u32 / step) * step;
    let qb = (b as u32 / step) * step;
    (qr << 16) | (qg << 8) | qb
}

#[inline]
fn quantize_color_u32(color: u32) -> u32 {
    quantize_color(
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
    )
}

#[derive(Default)]
struct HistogramBucket {
    count: usize,
    sum_r: u64,
    sum_g: u64,
    sum_b: u64,
}

fn build_color_histogram(bitmap: Option<&[u8]>, fill_color: Option<u32>) -> BTreeMap<u32, usize> {
    let mut buckets: HashMap<u32, HistogramBucket> = HashMap::new();

    let mut add_color = |r: u8, g: u8, b: u8| {
        let key = quantize_color(r, g, b);
        let entry = buckets.entry(key).or_default();
        entry.count += 1;
        entry.sum_r += r as u64;
        entry.sum_g += g as u64;
        entry.sum_b += b as u64;
    };

    if let Some(bmp) = bitmap {
        for px in bmp.chunks_exact(4) {
            if px[3] < COLOR_RANGE_ALPHA_THRESHOLD {
                continue;
            }
            add_color(px[0], px[1], px[2]);
        }
    }

    if let Some(fill) = fill_color {
        let alpha = ((fill >> 24) & 0xff) as u8;
        if alpha >= COLOR_RANGE_ALPHA_THRESHOLD {
            add_color(
                ((fill >> 16) & 0xff) as u8,
                ((fill >> 8) & 0xff) as u8,
                (fill & 0xff) as u8,
            );
        }
    }

    let mut histogram: BTreeMap<u32, usize> = BTreeMap::new();
    for bucket in buckets.values() {
        let count = bucket.count.max(1) as f64;
        let r = (bucket.sum_r as f64 / count).round().clamp(0.0, 255.0) as u32;
        let g = (bucket.sum_g as f64 / count).round().clamp(0.0, 255.0) as u32;
        let b = (bucket.sum_b as f64 / count).round().clamp(0.0, 255.0) as u32;
        let color = (r << 16) | (g << 8) | b;
        *histogram.entry(color).or_insert(0) += bucket.count;
    }

    if histogram.len() <= 1 {
        return histogram;
    }
    merge_small_histogram_buckets(histogram)
}

fn merge_small_histogram_buckets(histogram: BTreeMap<u32, usize>) -> BTreeMap<u32, usize> {
    let total: usize = histogram.values().copied().sum();
    if total == 0 {
        return histogram;
    }
    let min_count = COLOR_RANGE_MIN_BUCKET_SIZE
        .max((total as f64 * COLOR_RANGE_SMALL_BUCKET_FRACTION).round() as usize);
    if min_count <= 1 {
        return histogram;
    }

    let mut sorted: Vec<(u32, usize)> = histogram.iter().map(|(&k, &v)| (k, v)).collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let anchors: Vec<u32> = sorted
        .iter()
        .filter(|&&(_, v)| v >= min_count)
        .map(|&(k, _)| k)
        .collect();
    if anchors.is_empty() {
        return histogram;
    }

    let mut merged: BTreeMap<u32, usize> = BTreeMap::new();
    for (color, count) in sorted {
        if count >= min_count {
            *merged.entry(color).or_insert(0) += count;
        } else {
            let nearest = find_nearest_palette_color(color, &anchors);
            *merged.entry(nearest).or_insert(0) += count;
        }
    }
    merged
}

#[derive(Clone, Copy)]
struct ColorCountEntry {
    color: u32,
    count: usize,
}

impl ColorCountEntry {
    #[inline]
    fn r(self) -> u8 {
        ((self.color >> 16) & 0xff) as u8
    }
    #[inline]
    fn g(self) -> u8 {
        ((self.color >> 8) & 0xff) as u8
    }
    #[inline]
    fn b(self) -> u8 {
        (self.color & 0xff) as u8
    }
    #[inline]
    fn component(self, channel: u8) -> u8 {
        match channel {
            0 => self.r(),
            1 => self.g(),
            _ => self.b(),
        }
    }
}

struct ColorRangeBucket {
    entries: Vec<ColorCountEntry>,
    min_r: u8,
    max_r: u8,
    min_g: u8,
    max_g: u8,
    min_b: u8,
    max_b: u8,
    total_count: usize,
}

impl ColorRangeBucket {
    fn new(entries: Vec<ColorCountEntry>) -> Self {
        let mut bucket = Self {
            entries,
            min_r: 0,
            max_r: 0,
            min_g: 0,
            max_g: 0,
            min_b: 0,
            max_b: 0,
            total_count: 0,
        };
        bucket.recompute_bounds();
        bucket
    }

    fn from_histogram(histogram: &BTreeMap<u32, usize>) -> Self {
        let entries = histogram
            .iter()
            .map(|(&color, &count)| ColorCountEntry { color, count })
            .collect();
        Self::new(entries)
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn max_range(&self) -> u8 {
        (self.max_r - self.min_r)
            .max(self.max_g - self.min_g)
            .max(self.max_b - self.min_b)
    }

    fn average_color(&self) -> u32 {
        if self.entries.is_empty() || self.total_count == 0 {
            return 0;
        }
        let mut r_sum: u64 = 0;
        let mut g_sum: u64 = 0;
        let mut b_sum: u64 = 0;
        for entry in &self.entries {
            let w = entry.count as u64;
            r_sum += entry.r() as u64 * w;
            g_sum += entry.g() as u64 * w;
            b_sum += entry.b() as u64 * w;
        }
        let total = self.total_count as f64;
        let r = (r_sum as f64 / total).round().clamp(0.0, 255.0) as u32;
        let g = (g_sum as f64 / total).round().clamp(0.0, 255.0) as u32;
        let b = (b_sum as f64 / total).round().clamp(0.0, 255.0) as u32;
        (r << 16) | (g << 8) | b
    }

    fn dominant_channel(&self) -> u8 {
        let r_range = self.max_r - self.min_r;
        let g_range = self.max_g - self.min_g;
        let b_range = self.max_b - self.min_b;
        if r_range >= g_range && r_range >= b_range {
            0
        } else if g_range >= r_range && g_range >= b_range {
            1
        } else {
            2
        }
    }

    fn split(self) -> Vec<Self> {
        if self.entries.len() <= 1 {
            return vec![self];
        }
        let channel = self.dominant_channel();
        let mut sorted = self.entries;
        sorted.sort_by_key(|e| (e.component(channel), e.color));
        let median_target = self.total_count / 2;
        let mut running = 0usize;
        let mut split_index = 0usize;
        for (i, entry) in sorted.iter().enumerate() {
            running += entry.count;
            split_index = i;
            if running >= median_target {
                break;
            }
        }
        let split_at = if split_index + 1 >= sorted.len() {
            sorted.len() / 2
        } else {
            split_index + 1
        };
        let second = sorted.split_off(split_at);
        vec![Self::new(sorted), Self::new(second)]
    }

    fn recompute_bounds(&mut self) {
        self.total_count = 0;
        if self.entries.is_empty() {
            self.min_r = 0;
            self.max_r = 0;
            self.min_g = 0;
            self.max_g = 0;
            self.min_b = 0;
            self.max_b = 0;
            return;
        }
        self.min_r = 255;
        self.min_g = 255;
        self.min_b = 255;
        self.max_r = 0;
        self.max_g = 0;
        self.max_b = 0;
        for entry in &self.entries {
            self.min_r = self.min_r.min(entry.r());
            self.max_r = self.max_r.max(entry.r());
            self.min_g = self.min_g.min(entry.g());
            self.max_g = self.max_g.max(entry.g());
            self.min_b = self.min_b.min(entry.b());
            self.max_b = self.max_b.max(entry.b());
            self.total_count += entry.count;
        }
    }
}

fn bucket_to_split_index(buckets: &[ColorRangeBucket]) -> Option<usize> {
    let mut best_index: Option<usize> = None;
    let mut best_range: i32 = -1;
    let mut best_count: usize = 0;
    for (i, bucket) in buckets.iter().enumerate() {
        if bucket.is_empty() || bucket.entries.len() <= 1 {
            continue;
        }
        let range = bucket.max_range() as i32;
        if range > best_range || (range == best_range && bucket.total_count > best_count) {
            best_range = range;
            best_count = bucket.total_count;
            best_index = Some(i);
        }
    }
    best_index
}

fn find_nearest_palette_color(color: u32, palette: &[u32]) -> u32 {
    if palette.is_empty() {
        return color;
    }
    let r = ((color >> 16) & 0xff) as i32;
    let g = ((color >> 8) & 0xff) as i32;
    let b = (color & 0xff) as i32;
    let mut best_color = palette[0];
    let mut best_dist = i32::MAX;
    for &candidate in palette {
        let dr = r - ((candidate >> 16) & 0xff) as i32;
        let dg = g - ((candidate >> 8) & 0xff) as i32;
        let db = b - (candidate & 0xff) as i32;
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_dist {
            best_dist = dist;
            best_color = candidate;
            if best_dist == 0 {
                break;
            }
        }
    }
    best_color
}
