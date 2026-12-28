//! Integrate the same reconstructed contour over a variable pixel footprint.
//! Only pairs touching an actual coverage correction participate. Each pair
//! exchanges equal weights, conserving premultiplied colour and opacity
//! before rounding, regardless of strength or processing order.
use super::{composite, guide::Guide, keep_hidden, visible, Raster};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

// Four axial taps of weight 4 and four diagonal taps of weight 1. Each
// additional level moves about 10% of the pixel's weight to its neighbours.
// Odd denominator so complementary black/white values round symmetrically.
const FULL: u32 = 13;
const SCALE: u32 = 20 * 10 * (2 * FULL) - 1;

// Estimate thickness across a 7 px neighbourhood. A two-pixel
// slanted stroke can alternate between one and two solid pixels per column.
fn support(src: Raster<'_>, x: usize, y: usize, paper: u32, saved: &mut u8) -> u32 {
    if *saved == 0 {
        let mut count = 0u32;
        if x >= 3 && x + 3 < src.width && y >= 3 && y + 3 < src.height {
            for row in y - 3..=y + 3 {
                let i = row * src.width + x;
                let r = if row.abs_diff(y) == 3 { 2 } else { 3 };
                for &c in &src.pixels[i - r..=i + r] {
                    count += u32::from(visible(c) != paper);
                }
            }
        } else {
            for dy in -3i32..=3 {
                let r = if dy.abs() == 3 { 2 } else { 3 };
                for dx in -r..=r {
                    count += u32::from(src.at(x, y, dx, dy) != paper);
                }
            }
        }
        // About seven hits for a hairline, seventeen or more at full strength.
        *saved = (3 + count.saturating_sub(7)).min(FULL) as u8;
    }
    u32::from(*saved)
}

fn sample_row(
    src: Raster<'_>,
    y: usize,
    rows: [&[u32]; 3],
    cache: &mut [Vec<u8>; 3],
    dst: &mut [u32],
    step: u32,
    guide: &Guide,
) {
    let Raster {
        width,
        height,
        pixels,
        paper,
        ..
    } = src;
    let first = usize::from(y == 0);
    let end = 3 - usize::from(y + 1 == height);
    for (n, chunk) in dst.chunks_mut(32).enumerate() {
        let left = n * 32;
        let lo = left.saturating_sub(1);
        let hi = (left + chunk.len() + 1).min(width);
        // A changed sample can affect only its own column and the
        // adjacent two. Skip empty space even inside a partly active tile.
        let mut changed_columns = 0u64;
        for (r, row) in rows.iter().enumerate().take(end).skip(first) {
            let off = (y + r - 1) * width;
            let a = &row[lo..hi];
            let b = &pixels[off + lo..off + hi];
            if a != b {
                for (bit, (a, b)) in a.iter().zip(b).enumerate() {
                    changed_columns |= u64::from(a != b) << bit;
                }
            }
        }
        if changed_columns == 0 {
            continue;
        }
        let active = changed_columns | (changed_columns << 1) | (changed_columns >> 1);
        let mut mask = (active >> (left - lo)) & ((1u64 << chunk.len()) - 1);
        while mask != 0 {
            let j = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let result = &mut chunk[j];
            let x = left + j;
            let i = y * width + x;
            let p = src.pigment(rows[1][x]);
            let ca = visible(pixels[i]);
            let changed = rows[1][x] != pixels[i];
            let mut colors = [p; 9];
            let mut weights = [0; 9];
            let mut sum = 0;
            let mut k = 0;
            for r in first..end {
                let yy = y + r - 1;
                let dy = r as i32 - 1;
                for xx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let j = yy * width + xx;
                    let q = src.pigment(rows[r][xx]);
                    if p == q || !changed && rows[r][xx] == pixels[j] {
                        continue;
                    }
                    if guide.blocked(i, j, y * width + xx, yy * width + x) {
                        continue;
                    }
                    let cb = visible(pixels[j]);
                    let dx = (xx as isize - x as isize) as i32;
                    // Don't fill a one-pixel channel between two strokes.
                    let gap = ca != cb
                        && (paper.is_none_or(|c| ca == c) && src.at(x, y, -dx, -dy) != ca
                            || paper.is_none_or(|c| cb == c) && src.at(xx, yy, dx, dy) != cb);
                    let gain = if gap {
                        2
                    } else if let Some(paper) = paper {
                        support(src, x, y, paper, &mut cache[1][x])
                            + support(src, xx, yy, paper, &mut cache[r][xx])
                    } else {
                        2 * FULL
                    };
                    let w = step * gain * if dx == 0 || dy == 0 { 4 } else { 1 };
                    k += 1;
                    colors[k] = q;
                    weights[k] = w;
                    sum += w;
                }
            }
            if sum > 0 {
                weights[0] = SCALE - sum;
                *result = keep_hidden(pixels[i], composite(colors, weights, SCALE));
            }
            *result = src.resolve(*result);
        }
    }
}

pub(super) fn sample(src: Raster<'_>, coverage: &mut [u32], level: u32, guide: &Guide) {
    debug_assert!((1..=9).contains(&level));
    if level == 1 {
        // Zero additional footprint. Only opaque originals need compositing.
        if src.backdrop.is_some() {
            let resolve = |span: &mut [u32]| {
                for p in span {
                    *p = src.resolve(*p);
                }
            };
            #[cfg(not(target_family = "wasm"))]
            if coverage.len() >= 65536 {
                coverage.par_chunks_mut(16384).for_each(resolve);
                return;
            }
            resolve(coverage);
        }
        return;
    }
    let Raster { width, height, .. } = src;
    // Save the two rows spanning each parallel boundary before any writes.
    // A rolling three-row window inside each band avoids another full image.
    let rows = 64.min(height);
    let borders: Vec<_> = (rows..height)
        .step_by(rows)
        .map(|y| coverage[(y - 1) * width..(y + 1) * width].to_vec())
        .collect();
    let band = |(index, mut tail): (usize, &mut [u32])| {
        let mut y = index * rows;
        let mut prev = vec![0; width];
        if index > 0 {
            prev.copy_from_slice(&borders[index - 1][..width]);
        }
        let mut current = vec![0; width];
        let below = borders.get(index).map_or(&[][..], |row| &row[width..]);
        let mut cache = std::array::from_fn(|_| vec![0u8; width]);
        while !tail.is_empty() {
            let (dst, rest) = tail.split_at_mut(width);
            current.copy_from_slice(dst);
            let next = rest.get(..width).unwrap_or(below);
            sample_row(
                src,
                y,
                [&prev, &current, next],
                &mut cache,
                dst,
                level - 1,
                guide,
            );
            std::mem::swap(&mut prev, &mut current);
            cache.rotate_left(1);
            cache[2].fill(0);
            y += 1;
            tail = rest;
        }
    };
    #[cfg(not(target_family = "wasm"))]
    if coverage.len() >= 65536 {
        coverage
            .par_chunks_mut(rows * width)
            .enumerate()
            .for_each(band);
        return;
    }
    coverage.chunks_mut(rows * width).enumerate().for_each(band);
}
