mod antialias;
mod cross;
pub use cross::{CrossFill, CrossFillCache, CrossReference};
mod edge;
mod enclose;
pub use enclose::{enclose_fill_patch, EncloseOptions, EncloseTarget};
mod gap;
pub(crate) mod pattern;
pub use pattern::{
    BucketPattern, BucketTextureKind, PreparedPattern, BUCKET_PATTERN_DEFAULT_DENSITY,
    BUCKET_PATTERN_DEFAULT_SIZE, BUCKET_PATTERN_MAX_DENSITY, BUCKET_PATTERN_MAX_SIZE,
    BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MIN_SIZE,
};
pub(crate) mod plaid;
pub use plaid::{
    default_plaid_bands, render_plaid_preview_rgba, PlaidBand, PlaidBandAxis, PlaidBandRole,
    PlaidColorMode, PlaidPattern, PreparedPlaid, PLAID_DEFAULT_ANGLE_DEG, PLAID_DEFAULT_TILE_SIZE,
    PLAID_MAX_ANGLE_DEG, PLAID_MAX_TILE_SIZE, PLAID_MIN_ANGLE_DEG, PLAID_MIN_TILE_SIZE,
};
mod swallow;

use std::cmp;
use std::sync::Arc;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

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

#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Phase-1 locked flood-fill region that caches the connectivity mask, edge coverage and
/// swallowed guide map so phase-2 [`Self::render_patch`] can rapidly re-shade the exact same
/// region while the user adjusts pattern angle, tile size, origin, or preset interactively.
#[derive(Debug, Clone)]
pub struct LockedBucketRegion {
    width: usize,
    height: usize,
    mask: Vec<u8>,
    swallowed: Option<Vec<u8>>,
    bounds: FloodFillRect,
    dst_base: u32,
    aa: u8,
    src_pixels: Arc<Vec<u32>>,
    sample_pixels: Option<Arc<Vec<u32>>>,
    selection: Option<Arc<Vec<u8>>>,
}

impl LockedBucketRegion {
    /// Bounding rectangle of all pixels included in the locked fill mask.
    #[inline]
    pub fn bounds(&self) -> FloodFillRect {
        self.bounds.clone()
    }

    /// Phase-2 shading: iterates only over `self.bounds` and renders a [`FloodFillPatch`]
    /// whose pixels are bit-for-bit identical to a single-pass `flood_fill_patch_with_pattern`.
    pub fn render_patch(&self, color_value: u32, pattern: BucketPattern) -> Option<FloodFillPatch> {
        if self.bounds.width <= 0 || self.bounds.height <= 0 {
            return None;
        }
        let is_solid = pattern.is_solid();
        let mut prepared_pattern = pattern.prepare();
        prepared_pattern.bind_foreground(color_value);

        let b_left = self.bounds.left as usize;
        let b_top = self.bounds.top as usize;
        let b_w = self.bounds.width as usize;
        let b_h = self.bounds.height as usize;
        let buf_len = b_w.checked_mul(b_h)?;
        let mut buf = vec![0u32; buf_len];

        let src_pixels = self.src_pixels.as_slice();
        let sample_pixels = self.sample_pixels.as_deref().map(Vec::as_slice);
        let selection = self.selection.as_deref().map(Vec::as_slice);
        let swallowed = self.swallowed.as_deref();
        let mask = self.mask.as_slice();
        let width = self.width;
        let height = self.height;
        let dst_base = self.dst_base;
        let aa = self.aa;

        let shade_row = |local_y: usize, row_out: &mut [u32]| -> Option<(usize, usize)> {
            let y = b_top + local_y;
            let row_start = y * width + b_left;
            let mut row_min_x = usize::MAX;
            let mut row_max_x = 0usize;
            for local_x in 0..b_w {
                let i = row_start + local_x;
                let dst = src_pixels[i];
                let coverage = mask[i];
                if coverage == 0 {
                    row_out[local_x] = dst;
                    continue;
                }
                let opacity = swallowed.map_or(0, |line| line[i]);
                let next = shade_bucket_pixel(
                    i,
                    coverage,
                    dst,
                    dst_base,
                    opacity,
                    color_value,
                    is_solid,
                    &prepared_pattern,
                    mask,
                    width,
                    height,
                    aa,
                    src_pixels,
                    sample_pixels,
                    selection,
                );
                row_out[local_x] = next;
                if next != dst {
                    let x = b_left + local_x;
                    row_min_x = row_min_x.min(x);
                    row_max_x = row_max_x.max(x);
                }
            }
            (row_min_x != usize::MAX).then_some((row_min_x, row_max_x))
        };

        let mut min_x = width;
        let mut min_y = height;
        let mut max_x = 0usize;
        let mut max_y = 0usize;

        #[cfg(not(target_family = "wasm"))]
        const PARALLEL_PIXEL_THRESHOLD: usize = 16_384;

        #[cfg(not(target_family = "wasm"))]
        let use_parallel = buf_len >= PARALLEL_PIXEL_THRESHOLD && b_h >= 8;

        #[cfg(not(target_family = "wasm"))]
        if use_parallel {
            let row_extents: Vec<Option<(usize, usize)>> = buf
                .par_chunks_mut(b_w)
                .enumerate()
                .map(|(local_y, row_out)| shade_row(local_y, row_out))
                .collect();
            for (local_y, extent) in row_extents.into_iter().enumerate() {
                if let Some((rmin, rmax)) = extent {
                    let y = b_top + local_y;
                    min_x = min_x.min(rmin);
                    max_x = max_x.max(rmax);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        } else {
            for (local_y, row_out) in buf.chunks_mut(b_w).enumerate() {
                if let Some((rmin, rmax)) = shade_row(local_y, row_out) {
                    let y = b_top + local_y;
                    min_x = min_x.min(rmin);
                    max_x = max_x.max(rmax);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }

        #[cfg(target_family = "wasm")]
        {
            for (local_y, row_out) in buf.chunks_mut(b_w).enumerate() {
                if let Some((rmin, rmax)) = shade_row(local_y, row_out) {
                    let y = b_top + local_y;
                    min_x = min_x.min(rmin);
                    max_x = max_x.max(rmax);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }

        if min_x >= width || min_y >= height {
            return None;
        }

        let b_right = b_left + b_w - 1;
        let b_bottom = b_top + b_h - 1;
        if min_x == b_left && min_y == b_top && max_x == b_right && max_y == b_bottom {
            return Some(FloodFillPatch {
                left: self.bounds.left,
                top: self.bounds.top,
                width: self.bounds.width,
                height: self.bounds.height,
                pixels: buf,
            });
        }

        let crop_w = max_x - min_x + 1;
        let crop_h = max_y - min_y + 1;
        let dx = min_x - b_left;
        let dy = min_y - b_top;
        let mut cropped = Vec::with_capacity(crop_w * crop_h);
        for row in 0..crop_h {
            let off = (dy + row) * b_w + dx;
            cropped.extend_from_slice(&buf[off..off + crop_w]);
        }
        Some(FloodFillPatch {
            left: min_x as i32,
            top: min_y as i32,
            width: crop_w as i32,
            height: crop_h as i32,
            pixels: cropped,
        })
    }
}

/// Phase-1 flood-fill region computation.
///
/// Uses the same region/edge/guide logic as [`flood_fill_patch_with_pattern`] and returns a
/// reusable [`LockedBucketRegion`] whose [`LockedBucketRegion::render_patch`] can be invoked
/// repeatedly with different patterns/colors without re-running flood fill.
#[allow(clippy::too_many_arguments)]
pub fn compute_locked_bucket_region(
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
    pattern: BucketPattern,
) -> Option<LockedBucketRegion> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let width_usize = width as usize;
    let height_usize = height as usize;
    let len = width_usize.checked_mul(height_usize)?;
    if pixels.len() != len {
        return None;
    }

    let sample_pixels = sample_pixels.filter(|p| p.len() == len);
    let selection_mask = selection_mask.filter(|m| m.len() == len);
    let is_solid = pattern.is_solid();

    let traced = trace_bucket_region(
        width_usize,
        height_usize,
        pixels.as_slice(),
        sample_pixels.as_deref(),
        start_x,
        start_y,
        color_value,
        target_color_value,
        contiguous,
        tolerance,
        fill_gap,
        selection_mask.as_deref(),
        swallow_colors.as_deref().unwrap_or_default(),
        antialias_level,
        is_solid,
    )?;

    let mut left = width_usize;
    let mut top = height_usize;
    let mut right = 0usize;
    let mut bottom = 0usize;
    for (i, &cov) in traced.mask.iter().enumerate() {
        if cov != 0 {
            let x = i % width_usize;
            let y = i / width_usize;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
    }
    if left >= width_usize || top >= height_usize {
        return None;
    }

    let bounds = FloodFillRect {
        left: left as i32,
        top: top as i32,
        width: (right - left + 1) as i32,
        height: (bottom - top + 1) as i32,
    };

    Some(LockedBucketRegion {
        width: width_usize,
        height: height_usize,
        mask: traced.mask,
        swallowed: traced.swallowed,
        bounds,
        dst_base: traced.dst_base,
        aa: traced.aa,
        src_pixels: Arc::new(pixels),
        sample_pixels: sample_pixels.map(Arc::new),
        selection: selection_mask.map(Arc::new),
    })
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

struct TracedBucketRegion {
    mask: Vec<u8>,
    swallowed: Option<Vec<u8>>,
    dst_base: u32,
    aa: u8,
}

#[allow(clippy::too_many_arguments)]
fn trace_bucket_region(
    width: usize,
    height: usize,
    pixels: &[u32],
    sample_pixels: Option<&[u32]>,
    start_x: i32,
    start_y: i32,
    color_value: u32,
    target_color_value: Option<u32>,
    contiguous: bool,
    tolerance: i32,
    fill_gap: i32,
    selection: Option<&[u8]>,
    swallow: &[u32],
    antialias_level: i32,
    is_solid: bool,
) -> Option<TracedBucketRegion> {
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

    let start = start_y as usize * width + start_x as usize;
    let samples = sample_pixels.unwrap_or(pixels);
    let base = target_color_value.unwrap_or(samples[start]);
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

    Some(TracedBucketRegion {
        mask,
        swallowed,
        dst_base: pixels[start],
        aa,
    })
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn shade_bucket_pixel(
    i: usize,
    coverage: u8,
    dst: u32,
    dst_base: u32,
    opacity: u8,
    color_value: u32,
    is_solid: bool,
    prepared_pattern: &PreparedPattern,
    mask: &[u8],
    width: usize,
    height: usize,
    aa: u8,
    pixels_for_smooth: &[u32],
    sample_pixels: Option<&[u32]>,
    selection: Option<&[u8]>,
) -> u32 {
    if opacity != 0 {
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
        if coverage != INTERIOR {
            let backed = prepared_pattern.sample_pixel(dst_base, color_value, x, y, aa);
            edge::underpaint(dst, dst_base, backed, coverage)
        } else {
            let painted = prepared_pattern.sample_pixel(dst, color_value, x, y, aa);
            if aa > 0 && has_neighbor(mask, width, i, 0) {
                edge::smooth(
                    mask,
                    width,
                    height,
                    i,
                    aa,
                    pixels_for_smooth,
                    sample_pixels,
                    selection,
                    painted,
                )
            } else {
                painted
            }
        }
    } else if coverage != INTERIOR {
        edge::underpaint(dst, dst_base, color_value, coverage)
    } else if aa > 0 && has_neighbor(mask, width, i, 0) {
        // Only read neighbours outside the mask. Their colour is never
        // changed by this pass, even for the in-place API.
        edge::smooth(
            mask,
            width,
            height,
            i,
            aa,
            pixels_for_smooth,
            sample_pixels,
            selection,
            color_value,
        )
    } else {
        color_value
    }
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
    let len = width.checked_mul(height)?;
    let sample_pixels = sample_pixels.filter(|p| p.len() == len);
    let selection = selection_mask.as_deref().filter(|m| m.len() == len);
    let swallow = swallow_colors.as_deref().unwrap_or_default();

    let is_solid = fill_pattern.is_solid();
    let traced = trace_bucket_region(
        width,
        height,
        pixels,
        sample_pixels.as_deref(),
        start_x,
        start_y,
        color_value,
        target_color_value,
        contiguous,
        tolerance,
        fill_gap,
        selection,
        swallow,
        antialias_level,
        is_solid,
    )?;

    let mut prepared_pattern = fill_pattern.prepare();
    prepared_pattern.bind_foreground(color_value);

    let mask = traced.mask;
    let swallowed = traced.swallowed;
    let dst_base = traced.dst_base;
    let aa = traced.aa;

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
        let next = shade_bucket_pixel(
            i,
            coverage,
            dst,
            dst_base,
            opacity,
            color_value,
            is_solid,
            &prepared_pattern,
            &mask,
            width,
            height,
            aa,
            pixels,
            sample_pixels.as_deref(),
            selection,
        );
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
