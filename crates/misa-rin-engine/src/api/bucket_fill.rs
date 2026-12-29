mod antialias;
mod cross;
pub use cross::{CrossFill, CrossFillCache, CrossReference};
mod edge;
mod enclose;
pub use enclose::{enclose_fill_patch, EncloseOptions, EncloseTarget};
mod gap;
pub(crate) mod pattern;
pub use pattern::{
    BUCKET_PATTERN_DEFAULT_DENSITY, BUCKET_PATTERN_DEFAULT_SIZE, BUCKET_PATTERN_MAX_DENSITY,
    BUCKET_PATTERN_MAX_SIZE, BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MIN_SIZE, BucketPattern,
    BucketTextureKind, PreparedPattern,
};
mod swallow;

use std::cmp;

#[derive(Debug, Clone)]
pub struct FloodFillPatch {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl FloodFillPatch {
    fn empty() -> Self {
        Self {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            pixels: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FloodFillRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl FloodFillRect {
    fn empty() -> Self {
        Self {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
        }
    }
}

pub fn flood_fill_patch(
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    sample_pixels: Option<Vec<u32>>,
    start_x: i32,
    start_y: i32,
    color_value: u32,
    target_color_value: Option<u32>,
    contiguous: bool,
    tolerance: i32,
    fill_gap: i32,
    selection_mask: Option<Vec<u8>>,
    swallow_colors: Option<Vec<u32>>,
    antialias_level: i32,
) -> FloodFillPatch {
    flood_fill_patch_with_pattern(
        width,
        height,
        pixels,
        sample_pixels,
        start_x,
        start_y,
        color_value,
        target_color_value,
        contiguous,
        tolerance,
        fill_gap,
        selection_mask,
        swallow_colors,
        antialias_level,
        BucketPattern::SOLID,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn flood_fill_patch_with_pattern(
    width: i32,
    height: i32,
    mut pixels: Vec<u32>,
    sample_pixels: Option<Vec<u32>>,
    start_x: i32,
    start_y: i32,
    color_value: u32,
    target_color_value: Option<u32>,
    contiguous: bool,
    tolerance: i32,
    fill_gap: i32,
    selection_mask: Option<Vec<u8>>,
    swallow_colors: Option<Vec<u32>>,
    antialias_level: i32,
    pattern: BucketPattern,
) -> FloodFillPatch {
    if width <= 0 || height <= 0 {
        return FloodFillPatch::empty();
    }
    let width_usize = width as usize;
    let height_usize = height as usize;
    let len = match width_usize.checked_mul(height_usize) {
        Some(v) => v,
        None => return FloodFillPatch::empty(),
    };
    if pixels.len() != len {
        return FloodFillPatch::empty();
    }

    let Some((min_x, min_y, max_x, max_y)) = flood_fill_bounds(
        width_usize,
        height_usize,
        pixels.as_mut_slice(),
        sample_pixels,
        start_x,
        start_y,
        color_value,
        target_color_value,
        contiguous,
        tolerance,
        fill_gap,
        selection_mask,
        swallow_colors,
        antialias_level,
        pattern,
    ) else {
        return FloodFillPatch::empty();
    };

    export_patch(width_usize, &pixels, min_x, min_y, max_x, max_y)
}

pub fn flood_fill_in_place(
    ptr: usize,
    width: i32,
    height: i32,
    sample_pixels: Option<Vec<u32>>,
    start_x: i32,
    start_y: i32,
    color_value: u32,
    target_color_value: Option<u32>,
    contiguous: bool,
    tolerance: i32,
    fill_gap: i32,
    selection_mask: Option<Vec<u8>>,
    swallow_colors: Option<Vec<u32>>,
    antialias_level: i32,
) -> FloodFillRect {
    flood_fill_in_place_with_pattern(
        ptr,
        width,
        height,
        sample_pixels,
        start_x,
        start_y,
        color_value,
        target_color_value,
        contiguous,
        tolerance,
        fill_gap,
        selection_mask,
        swallow_colors,
        antialias_level,
        BucketPattern::SOLID,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn flood_fill_in_place_with_pattern(
    ptr: usize,
    width: i32,
    height: i32,
    sample_pixels: Option<Vec<u32>>,
    start_x: i32,
    start_y: i32,
    color_value: u32,
    target_color_value: Option<u32>,
    contiguous: bool,
    tolerance: i32,
    fill_gap: i32,
    selection_mask: Option<Vec<u8>>,
    swallow_colors: Option<Vec<u32>>,
    antialias_level: i32,
    pattern: BucketPattern,
) -> FloodFillRect {
    if ptr == 0 || width <= 0 || height <= 0 {
        return FloodFillRect::empty();
    }
    let width_usize = width as usize;
    let height_usize = height as usize;
    let len = match width_usize.checked_mul(height_usize) {
        Some(v) => v,
        None => return FloodFillRect::empty(),
    };
    if len == 0 || len > isize::MAX as usize {
        return FloodFillRect::empty();
    }

    let pixels: &mut [u32] = unsafe { std::slice::from_raw_parts_mut(ptr as *mut u32, len) };

    let Some((min_x, min_y, max_x, max_y)) = flood_fill_bounds(
        width_usize,
        height_usize,
        pixels,
        sample_pixels,
        start_x,
        start_y,
        color_value,
        target_color_value,
        contiguous,
        tolerance,
        fill_gap,
        selection_mask,
        swallow_colors,
        antialias_level,
        pattern,
    ) else {
        return FloodFillRect::empty();
    };

    FloodFillRect {
        left: min_x,
        top: min_y,
        width: max_x.saturating_sub(min_x).saturating_add(1),
        height: max_y.saturating_sub(min_y).saturating_add(1),
    }
}

pub fn magic_wand_mask(
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    start_x: i32,
    start_y: i32,
    tolerance: i32,
    selection_mask: Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let width_usize = width as usize;
    let height_usize = height as usize;
    let len = width_usize.checked_mul(height_usize)?;
    if pixels.len() != len {
        return None;
    }
    if start_x < 0 || start_y < 0 {
        return None;
    }
    if start_x as usize >= width_usize || start_y as usize >= height_usize {
        return None;
    }

    let start_index = (start_y as usize) * width_usize + (start_x as usize);
    let selection_mask = selection_mask.filter(|mask| mask.len() == len);
    if let Some(mask) = selection_mask.as_deref() {
        if mask[start_index] == 0 {
            return None;
        }
    }

    let base_color = pixels[start_index];
    let tol = tolerance.clamp(0, 255) as u8;
    let mut fill_mask: Vec<u8> = vec![0; len];
    let mut stack: Vec<usize> = vec![start_index];
    while let Some(index) = stack.pop() {
        if fill_mask[index] == 1 {
            continue;
        }
        if !colors_within_tolerance(pixels[index], base_color, tol) {
            continue;
        }
        if let Some(mask) = selection_mask.as_deref() {
            if mask[index] == 0 {
                continue;
            }
        }
        fill_mask[index] = 1;
        let x = index % width_usize;
        let y = index / width_usize;
        if x > 0 {
            stack.push(index - 1);
        }
        if x + 1 < width_usize {
            stack.push(index + 1);
        }
        if y > 0 {
            stack.push(index - width_usize);
        }
        if y + 1 < height_usize {
            stack.push(index + width_usize);
        }
    }

    if tol > 0 {
        expand_mask_by_one(
            &mut fill_mask,
            width_usize,
            height_usize,
            selection_mask.as_deref(),
        );
    }

    if fill_mask.iter().all(|&value| value == 0) {
        return None;
    }
    Some(fill_mask)
}

#[allow(clippy::too_many_arguments)]
fn flood_fill_bounds(
    width: usize,
    height: usize,
    pixels: &mut [u32],
    sample_pixels: Option<Vec<u32>>,
    start_x: i32,
    start_y: i32,
    color_value: u32,
    target_color_value: Option<u32>,
    contiguous: bool,
    tolerance: i32,
    fill_gap: i32,
    selection_mask: Option<Vec<u8>>,
    swallow_colors: Option<Vec<u32>>,
    antialias_level: i32,
    fill_pattern: BucketPattern,
) -> Option<(i32, i32, i32, i32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let len: usize = width.checked_mul(height)?;
    if pixels.len() != len {
        return None;
    }
    if start_x < 0 || start_y < 0 {
        return None;
    }
    if start_x as usize >= width || start_y as usize >= height {
        return None;
    }

    let is_solid = fill_pattern.is_solid();
    let prepared_pattern = fill_pattern.prepare();

    let start = start_y as usize * width + start_x as usize;
    let sample_pixels = sample_pixels.filter(|p| p.len() == len);
    let samples = sample_pixels.as_deref().unwrap_or(pixels);
    let base = target_color_value.unwrap_or(samples[start]);
    let selection = selection_mask.as_deref().filter(|m| m.len() == len);
    let swallow = swallow_colors.as_deref().unwrap_or_default();
    if selection.is_some_and(|mask| mask[start] == 0)
        || (is_solid && pixels[start] == color_value && base == color_value && swallow.is_empty())
    {
        return None;
    }

    let tol = tolerance.clamp(0, 255) as u8;
    let gap = fill_gap.clamp(0, 64) as usize;
    let aa = antialias_level.clamp(0, 9) as u8;
    let guides = swallow::Guides {
        colors: swallow,
        pixels,
        samples,
        start,
        selection,
    };
    let matches = |i: usize| {
        selection.is_none_or(|mask| mask[i] != 0)
            && distance(samples[i], base) <= tol
            // Keep even faint guides as barriers until the side is known.
            && (samples[i] == base || !guides.contains(i))
    };
    let mut mask = vec![0; len];
    if contiguous && gap == 0 {
        if !matches(start) {
            return None;
        }
        flood(&mut mask, width, start, matches);
    } else {
        for (i, m) in mask.iter_mut().enumerate() {
            *m = u8::from(matches(i));
        }
        if contiguous {
            if mask[start] == 0 {
                return None;
            }
            gap::connected(&mut mask, width, height, start, gap);
        }
        for m in &mut mask {
            *m *= INTERIOR;
        }
    }

    // Resolve which side of each stroke belongs to the seed before changing
    // any colours. The same mask now stores the ink coverage at its fringe.
    let edges = edge::Boundary {
        width,
        height,
        samples,
        base,
        selection,
        tolerance: tol,
    };
    edges.trace(&mut mask, &guides);
    let swallowed = guides.trace(&mut mask, width);
    if is_solid && swallowed.is_none() && pixels[start] == color_value && base == color_value {
        return None;
    }

    let dst_base = pixels[start];
    let mut left = width;
    let mut top = height;
    let mut right = 0;
    let mut bottom = 0;
    for (i, &coverage) in mask.iter().enumerate() {
        if coverage == 0 {
            continue;
        }
        let dst = pixels[i];
        let opacity = swallowed.as_ref().map_or(0, |line| line[i]);
        let next = if opacity != 0 {
            if is_solid {
                swallow::dye(dst, dst_base, color_value, opacity)
            } else {
                // Non-solid textured bucket fills still trace and swallow color lines,
                // erasing the guide pixels directly instead of tinting them to a flat color.
                swallow::dye(dst, dst_base, 0, opacity)
            }
        } else if !is_solid {
            let x = i % width;
            let y = i / width;
            let tex_cov = prepared_pattern.coverage_at(x, y, aa);
            if coverage != INTERIOR {
                let backed = pattern::apply_pixel(dst_base, color_value, tex_cov);
                edge::underpaint(dst, dst_base, backed, coverage)
            } else {
                let painted = pattern::apply_pixel(dst, color_value, tex_cov);
                if aa > 0 && has_neighbor(&mask, width, i, 0) {
                    edge::smooth(
                        &mask,
                        width,
                        height,
                        i,
                        aa,
                        pixels,
                        sample_pixels.as_deref(),
                        selection,
                        painted,
                    )
                } else {
                    painted
                }
            }
        } else if coverage != INTERIOR {
            edge::underpaint(dst, dst_base, color_value, coverage)
        } else if aa > 0 && has_neighbor(&mask, width, i, 0) {
            // Only read neighbours outside the mask. Their colour is never
            // changed by this pass, even for the in-place API.
            edge::smooth(
                &mask,
                width,
                height,
                i,
                aa,
                pixels,
                sample_pixels.as_deref(),
                selection,
                color_value,
            )
        } else {
            color_value
        };
        if next != dst {
            pixels[i] = next;
            let x = i % width;
            let y = i / width;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
    }
    (left < width).then_some((left as i32, top as i32, right as i32, bottom as i32))
}

// For transparent seeds the only visible difference is opacity. Otherwise
// compare the composited channels on both black and white, so hidden RGB is
// irrelevant and both colour and opacity have the same 0..255 scale.
#[inline]
fn distance(a: u32, b: u32) -> u8 {
    if a == b {
        return 0;
    }
    let (aa, ba) = (a >> 24, b >> 24);
    if aa == 0 || ba == 0 {
        return aa.max(ba) as u8;
    }
    if aa == 255 && ba == 255 {
        return rgb_distance(a, b);
    }
    let mut d = aa.abs_diff(ba) * 255;
    for shift in [0, 8, 16] {
        let x = ((a >> shift) & 255) * aa;
        let y = ((b >> shift) & 255) * ba;
        d = d.max(x.abs_diff(y));
        d = d.max((x + (255 - aa) * 255).abs_diff(y + (255 - ba) * 255));
    }
    d.div_ceil(255) as u8
}

#[inline]
fn rgb_distance(a: u32, b: u32) -> u8 {
    (a as u8)
        .abs_diff(b as u8)
        .max(((a >> 8) as u8).abs_diff((b >> 8) as u8))
        .max(((a >> 16) as u8).abs_diff((b >> 16) as u8))
}

const INTERIOR: u8 = 255;

#[inline]
fn has_neighbor(mask: &[u8], width: usize, i: usize, value: u8) -> bool {
    (i >= width && mask[i - width] == value)
        || (i + width < mask.len() && mask[i + width] == value)
        || (i > 0 && mask[i - 1] == value && i % width != 0)
        || (i + 1 < mask.len() && mask[i + 1] == value && i % width + 1 < width)
}

#[inline]
fn neighbors(i: usize, width: usize, len: usize, mut visit: impl FnMut(usize)) {
    if i >= width {
        visit(i - width);
    }
    if i + width < len {
        visit(i + width);
    }
    let x = i % width;
    if x > 0 {
        visit(i - 1);
    }
    if x + 1 < width {
        visit(i + 1);
    }
}

// Push one seed per horizontal span instead of one stack entry per neighbour.
fn flood(mask: &mut [u8], width: usize, start: usize, matches: impl Fn(usize) -> bool) {
    let mut stack = vec![start];
    while let Some(i) = stack.pop() {
        if mask[i] == INTERIOR {
            continue;
        }
        let row = i - i % width;
        let mut left = i;
        while left > row && mask[left - 1] != INTERIOR && matches(left - 1) {
            left -= 1;
        }
        let mut end = i + 1;
        while end < row + width && mask[end] != INTERIOR && matches(end) {
            end += 1;
        }
        mask[left..end].fill(INTERIOR);
        let mut scan = |first: usize| {
            let mut inside = false;
            for j in first..first + (end - left) {
                let open = mask[j] != INTERIOR && matches(j);
                if open && !inside {
                    stack.push(j);
                }
                inside = open;
            }
        };
        if left >= width {
            scan(left - width);
        }
        if left + width < mask.len() {
            scan(left + width);
        }
    }
}

fn export_patch(
    width: usize,
    pixels: &[u32],
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
) -> FloodFillPatch {
    if max_x < min_x || max_y < min_y {
        return FloodFillPatch::empty();
    }
    let patch_width = (max_x - min_x + 1) as usize;
    let patch_height = (max_y - min_y + 1) as usize;
    let left = min_x as usize;
    let top = min_y as usize;
    let mut patch_pixels: Vec<u32> = Vec::with_capacity(patch_width * patch_height);
    for row in 0..patch_height {
        let src_offset = (top + row) * width + left;
        patch_pixels.extend_from_slice(&pixels[src_offset..src_offset + patch_width]);
    }
    FloodFillPatch {
        left: min_x,
        top: min_y,
        width: patch_width as i32,
        height: patch_height as i32,
        pixels: patch_pixels,
    }
}

fn colors_within_tolerance(a: u32, b: u32, tolerance: u8) -> bool {
    if tolerance == 0 {
        return a == b;
    }
    let aa = ((a >> 24) & 0xff) as i32;
    let ar = ((a >> 16) & 0xff) as i32;
    let ag = ((a >> 8) & 0xff) as i32;
    let ab = (a & 0xff) as i32;

    let ba = ((b >> 24) & 0xff) as i32;
    let br = ((b >> 16) & 0xff) as i32;
    let bg = ((b >> 8) & 0xff) as i32;
    let bb = (b & 0xff) as i32;

    let t = tolerance as i32;
    (aa - ba).abs() <= t && (ar - br).abs() <= t && (ag - bg).abs() <= t && (ab - bb).abs() <= t
}

fn expand_mask_by_one(
    fill_mask: &mut [u8],
    width: usize,
    height: usize,
    selection_mask: Option<&[u8]>,
) {
    // Find current bounds.
    let mut min_x: i32 = width as i32;
    let mut min_y: i32 = height as i32;
    let mut max_x: i32 = -1;
    let mut max_y: i32 = -1;

    for i in 0..fill_mask.len() {
        if fill_mask[i] == 0 {
            continue;
        }
        let x = (i % width) as i32;
        let y = (i / width) as i32;
        if x < min_x {
            min_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if x > max_x {
            max_x = x;
        }
        if y > max_y {
            max_y = y;
        }
    }

    if max_x < min_x || max_y < min_y {
        return;
    }

    let expand_min_x = cmp::max(0, min_x - 1) as usize;
    let expand_max_x = cmp::min(width as i32 - 1, max_x + 1) as usize;
    let expand_min_y = cmp::max(0, min_y - 1) as usize;
    let expand_max_y = cmp::min(height as i32 - 1, max_y + 1) as usize;

    let mut expansion: Vec<usize> = Vec::new();
    for y in expand_min_y..=expand_max_y {
        let row_offset = y * width;
        for x in expand_min_x..=expand_max_x {
            let index = row_offset + x;
            if fill_mask[index] == 1 {
                continue;
            }
            if let Some(sel) = selection_mask {
                if sel[index] == 0 {
                    continue;
                }
            }
            let mut has_filled_neighbor = false;
            if x > 0 && fill_mask[index - 1] == 1 {
                has_filled_neighbor = true;
            } else if x + 1 < width && fill_mask[index + 1] == 1 {
                has_filled_neighbor = true;
            } else if y > 0 && fill_mask[index - width] == 1 {
                has_filled_neighbor = true;
            } else if y + 1 < height && fill_mask[index + width] == 1 {
                has_filled_neighbor = true;
            }
            if has_filled_neighbor {
                expansion.push(index);
            }
        }
    }

    for index in expansion {
        fill_mask[index] = 1;
    }
}
