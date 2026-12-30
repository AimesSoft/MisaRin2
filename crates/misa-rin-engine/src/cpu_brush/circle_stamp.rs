use std::f32::consts::FRAC_1_SQRT_2;

use super::dab_resources::{composite_brush_pixel, BrushTarget, PreparedPattern};
use super::points_and_segments::WashTileStore;
use super::primitives::*;
use super::segment_sampling::BrushPoint;

#[derive(Clone, Copy)]
pub(super) struct CircleStamp {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) radius: f32,
    pub(super) soft: f32,
    /// 0 = analytic (hard-edge or diameter >= 10px),
    /// 1 = analytic subpixel disk-pixel area integral (radius <= 0.6px),
    /// 2 = 6x6 geometric supersampling (0.6px < radius < 1.25px),
    /// 3 = 3x3 geometric supersampling (1.25px <= radius < 5.0px).
    pub(super) aa_mode: u8,
    pub(super) inner_sq: f32,
    pub(super) outer_sq: f32,
    pub(super) outer: f32,
    pub(super) inv_span: f32,
    pub(super) alpha: f32,
    pub(super) min_x: i32,
    pub(super) max_x: i32,
    pub(super) min_y: i32,
    pub(super) max_y: i32,
}

impl CircleStamp {
    #[inline]
    pub(super) fn from_point(
        p: &BrushPoint,
        soft: f32,
        feather: f32,
        aa_level: u32,
        width: u32,
        height: u32,
    ) -> Option<Self> {
        if !p.x.is_finite() || !p.y.is_finite() || !p.radius.is_finite() || p.radius <= 0.0 {
            return None;
        }
        let alpha = if p.alpha.is_finite() {
            p.alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if alpha <= 0.0 {
            return None;
        }
        let r = p.radius;
        let (aa_mode, inner, outer) = if aa_level == 0 {
            let edge = r * soft;
            (0u8, (r - edge).max(0.0), r)
        } else if r <= SUBPIXEL_RADIUS_LIMIT {
            // Exact subpixel circle-pixel intersection area: eliminates the ~2px solid
            // black "wire" artifact on tiny radii while tapering smoothly to zero.
            (1u8, 0.0f32, r + HALF_PIXEL + 0.05)
        } else if r < 1.25 {
            // 6x6 geometric supersampling for tiny tip radii.
            let solid_r = (r * (1.0 - soft) - FRAC_1_SQRT_2).max(0.0);
            (2u8, solid_r, r + FRAC_1_SQRT_2 + 0.05)
        } else if r < SUPERSAMPLE_DIAMETER_THRESHOLD * 0.5 {
            // 3x3 geometric supersampling for small tips (d < 10px).
            let solid_r = (r * (1.0 - soft) - FRAC_1_SQRT_2).max(0.0);
            (3u8, solid_r, r + FRAC_1_SQRT_2 + 0.05)
        } else {
            // Large circle analytic fast path with symmetric half-pixel AA band
            // seamlessly matching the 3x3 supersampling boundary at diameter = 10px.
            let aa_half = if aa_level == 1 {
                HALF_PIXEL
            } else {
                (feather * 0.5).max(HALF_PIXEL)
            };
            let edge_in = aa_half.max(r * soft);
            let inner = (r - edge_in).max(0.0);
            let outer = r + aa_half;
            (0u8, inner, outer)
        };
        let bound = outer + 1.0;
        let min_x = (p.x - bound).floor().max(0.0) as i32;
        let max_x = (p.x + bound).ceil().min((width as f32) - 1.0) as i32;
        let min_y = (p.y - bound).floor().max(0.0) as i32;
        let max_y = (p.y + bound).ceil().min((height as f32) - 1.0) as i32;
        if min_x > max_x || min_y > max_y {
            return None;
        }
        let span = outer - inner;
        let inv_span = if span > EPS { 1.0 / span } else { 0.0 };
        Some(Self {
            x: p.x,
            y: p.y,
            radius: r,
            soft,
            aa_mode,
            inner_sq: inner * inner,
            outer_sq: outer * outer,
            outer,
            inv_span,
            alpha,
            min_x,
            max_x,
            min_y,
            max_y,
        })
    }

    #[inline(always)]
    pub(super) fn coverage_at(&self, dx: f32, dy: f32, dist_sq: f32) -> f32 {
        if dist_sq >= self.outer_sq {
            return 0.0;
        }
        if self.inner_sq > 0.0 && dist_sq <= self.inner_sq {
            return 1.0;
        }
        match self.aa_mode {
            1 => {
                // Exact box-filtered swept-ribbon coverage for subpixel strokes (r <= 0.6px):
                // Unlike an isolated disk area (pi * r^2), which drops by 2.5x–4x and strobes
                // into dashed dots across pixel boundaries under Wash `max` compositing,
                // `min(0.5, dist + r) - max(-0.5, dist - r)` integrates the continuous 2r-wide
                // stroke across the 1px filter kernel, preserving 100% energy conservation
                // across pixel centers and boundaries with seamless continuity into 6x6 AA.
                let dist = dist_sq.sqrt();
                let area = (HALF_PIXEL.min(dist + self.radius)
                    - (-HALF_PIXEL).max(dist - self.radius))
                .clamp(0.0, 1.0);
                if self.soft > EPS {
                    area * (1.0 - self.soft * 0.30).clamp(0.2, 1.0)
                } else {
                    area
                }
            }
            2 => supersample_circle_geom_coverage(dx, dy, self.radius, self.soft, 6),
            3 => supersample_circle_geom_coverage(dx, dy, self.radius, self.soft, 3),
            _ => {
                if self.inv_span <= 0.0 {
                    if dist_sq <= self.outer_sq {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    ((self.outer - dist_sq.sqrt()) * self.inv_span).clamp(0.0, 1.0)
                }
            }
        }
    }
}

#[inline(always)]
pub(super) fn rasterize_single_circle_row(
    row_pixels: &mut [u32],
    row_sel: Option<&[u8]>,
    y: i32,
    stamp: &CircleStamp,
    sr: u32,
    sg: u32,
    sb: u32,
    base_a_f32: f32,
    opaque_argb: u32,
    erase: bool,
) {
    let py = y as f32 + 0.5;
    let dy = py - stamp.y;
    let dy2 = dy * dy;
    if dy2 > stamp.outer_sq {
        return;
    }
    let max_dx = (stamp.outer_sq - dy2).max(0.0).sqrt();
    let x0 = ((stamp.x - max_dx - 0.5).floor() as i32).max(stamp.min_x);
    let x1 = ((stamp.x + max_dx - 0.5).ceil() as i32).min(stamp.max_x);
    if x0 > x1 {
        return;
    }

    let full_a_f = (stamp.alpha * base_a_f32).clamp(0.0, 1.0);
    let full_a_u8 = (full_a_f * 255.0 + 0.5) as u32;
    if full_a_u8 == 0 {
        return;
    }

    let (solid_x0, solid_x1) = if dy2 < stamp.inner_sq {
        let inner_dx = (stamp.inner_sq - dy2).sqrt();
        // Conservative interior bounds so every pixel in [solid_x0..=solid_x1] satisfies dist_sq <= inner_sq.
        let sx0 = ((stamp.x - inner_dx - 0.5).ceil() as i32).max(x0);
        let sx1 = ((stamp.x + inner_dx - 0.5).floor() as i32).min(x1);
        if sx0 <= sx1 {
            (sx0, sx1)
        } else {
            (x1 + 1, x0 - 1)
        }
    } else {
        (x1 + 1, x0 - 1)
    };

    let apply_edge = |row_px: &mut [u32], xs: std::ops::RangeInclusive<i32>| {
        for x in xs {
            let xi = x as usize;
            let selected = selection_alpha(row_sel, xi);
            if selected == 0.0 {
                continue;
            }
            let dx = (x as f32 + 0.5) - stamp.x;
            let dist_sq = dx * dx + dy2;
            let cov = stamp.coverage_at(dx, dy, dist_sq);
            if cov <= 0.0 {
                continue;
            }
            let paint_a = ((cov * full_a_f * selected) * 255.0 + 0.5) as u32;
            if paint_a == 0 {
                continue;
            }
            let dst = row_px[xi];
            row_px[xi] = if erase {
                blend_erase_u8(dst, paint_a)
            } else {
                blend_paint_u8(dst, sr, sg, sb, paint_a)
            };
        }
    };

    if solid_x0 <= solid_x1 {
        if x0 < solid_x0 {
            apply_edge(row_pixels, x0..=(solid_x0 - 1));
        }
        let s0 = solid_x0 as usize;
        let s1 = solid_x1 as usize;
        if row_sel.is_none() {
            if !erase && full_a_u8 >= 255 {
                row_pixels[s0..=s1].fill(opaque_argb);
            } else if erase {
                for px in &mut row_pixels[s0..=s1] {
                    *px = blend_erase_u8(*px, full_a_u8);
                }
            } else {
                for px in &mut row_pixels[s0..=s1] {
                    *px = blend_paint_u8(*px, sr, sg, sb, full_a_u8);
                }
            }
        } else if let Some(sel) = row_sel {
            for xi in s0..=s1 {
                let paint_a = (full_a_f * sel[xi] as f32 + 0.5) as u32;
                if paint_a == 0 {
                    continue;
                }
                row_pixels[xi] = if erase {
                    blend_erase_u8(row_pixels[xi], paint_a)
                } else {
                    blend_paint_u8(row_pixels[xi], sr, sg, sb, paint_a)
                };
            }
        }
        if solid_x1 < x1 {
            apply_edge(row_pixels, (solid_x1 + 1)..=x1);
        }
    } else {
        apply_edge(row_pixels, x0..=x1);
    }
}

pub(super) fn draw_single_circle_stamp(
    pixels: BrushTarget<'_>,
    width: usize,
    selection: Option<&[u8]>,
    stamp: &CircleStamp,
    color_argb: u32,
    base_a_f32: f32,
    erase: bool,
) {
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let opaque_argb = 0xFF00_0000 | (sr << 16) | (sg << 8) | sb;

    let min_y = stamp.min_y as usize;
    let max_y = stamp.max_y as usize;
    let bbox_w = (stamp.max_x - stamp.min_x + 1).max(0) as usize;
    pixels.for_rows(width, min_y, max_y + 1, bbox_w, |y, row, _| {
        let mask = selection.map(|s| &s[y * width..(y + 1) * width]);
        rasterize_single_circle_row(
            row,
            mask,
            y as i32,
            stamp,
            sr,
            sg,
            sb,
            base_a_f32,
            opaque_argb,
            erase,
        );
    });
}

/// When many circles cross the same scanline, evaluating every stamp at
/// every pixel costs width × count. Accumulate short spans in stroke order
/// instead. Identical multiply order and early saturation preserve the edges.
pub(super) fn circle_row_coverage(
    stamps: &[CircleStamp],
    active: &[usize],
    x0: i32,
    x1: i32,
    py: f32,
    accumulate: bool,
) -> Option<Vec<f32>> {
    let width = x1 - x0;
    if width < 64 || active.len() < 3 {
        return None;
    }
    // Mirror strokes can have only a few active stamps on opposite sides
    // of a long scanline. Avoid scanning the gap once for every stamp.
    let first = &stamps[active[0]];
    if active.len() < 24 && first.max_x - first.min_x > width / 5 {
        return None;
    }
    let len = (x1 - x0 + 1) as usize;
    let saturated = if accumulate { 0.0f32 } else { 1.0 };
    let mut values = vec![1.0 - saturated; len];
    for &index in active {
        let s = &stamps[index];
        let dy = py - s.y;
        for x in x0.max(s.min_x)..=x1.min(s.max_x) {
            let value = &mut values[(x - x0) as usize];
            if *value == saturated {
                continue;
            }
            let dx = (x as f32 + 0.5) - s.x;
            if dx.abs() > s.outer {
                continue;
            }
            let a = s.coverage_at(dx, dy, dx * dx + dy * dy) * s.alpha;
            if accumulate {
                if a > 0.0 {
                    *value *= 1.0 - a;
                    if *value <= 0.0001 {
                        *value = 0.0;
                    }
                }
            } else if a > *value {
                *value = a;
            }
        }
    }
    if accumulate {
        for value in &mut values {
            *value = 1.0 - *value;
        }
    }
    Some(values)
}

pub(super) fn draw_circle_stamps_multi(
    pixels: BrushTarget<'_>,
    width: usize,
    selection: Option<&[u8]>,
    stamps: &[CircleStamp],
    union_min_x: i32,
    union_max_x: i32,
    union_min_y: i32,
    union_max_y: i32,
    color_argb: u32,
    base_a_f32: f32,
    erase: bool,
    accumulate: bool,
) {
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;

    let min_y = union_min_y as usize;
    let max_y = union_max_y as usize;
    let bbox_w = (union_max_x - union_min_x + 1).max(0) as usize;

    let process_row = |y: usize, row_px: &mut [u32], active_vec: &mut Vec<usize>| {
        let yi = y as i32;
        let py = yi as f32 + 0.5;
        let row_sel = selection.map(|s| &s[y * width..(y + 1) * width]);

        // Collect active stamps intersecting this row and compute tight row x-span.
        let mut active_indices: [usize; 64] = [0; 64];
        let mut active_len = 0usize;
        active_vec.clear();
        let mut row_x0 = union_max_x + 1;
        let mut row_x1 = union_min_x - 1;
        for (i, s) in stamps.iter().enumerate() {
            if yi >= s.min_y && yi <= s.max_y {
                let dy = py - s.y;
                let dy2 = dy * dy;
                if dy2 <= s.outer_sq {
                    if active_len < active_indices.len() && active_vec.is_empty() {
                        active_indices[active_len] = i;
                        active_len += 1;
                    } else {
                        if active_vec.is_empty() {
                            active_vec.extend_from_slice(&active_indices[..active_len]);
                        }
                        active_vec.push(i);
                    }
                    let max_dx = (s.outer_sq - dy2).max(0.0).sqrt();
                    let sx0 = ((s.x - max_dx - 0.5).floor() as i32).max(s.min_x);
                    let sx1 = ((s.x + max_dx - 0.5).ceil() as i32).min(s.max_x);
                    if sx0 < row_x0 {
                        row_x0 = sx0;
                    }
                    if sx1 > row_x1 {
                        row_x1 = sx1;
                    }
                }
            }
        }
        let active: &[usize] = if active_vec.is_empty() {
            &active_indices[..active_len]
        } else {
            active_vec.as_slice()
        };
        if active.is_empty() || row_x0 > row_x1 {
            return;
        }
        let row_x0 = row_x0.max(union_min_x);
        let row_x1 = row_x1.min(union_max_x);

        // Single active stamp on this row -> hit the zero-sqrt interior span fast path!
        if active.len() == 1 {
            let opaque_argb = 0xFF00_0000 | (sr << 16) | (sg << 8) | sb;
            rasterize_single_circle_row(
                row_px,
                row_sel,
                yi,
                &stamps[active[0]],
                sr,
                sg,
                sb,
                base_a_f32,
                opaque_argb,
                erase,
            );
            return;
        }

        let coverage = circle_row_coverage(stamps, active, row_x0, row_x1, py, accumulate);
        for x in row_x0..=row_x1 {
            let xi = x as usize;
            let selected = selection_alpha(row_sel, xi);
            if selected == 0.0 {
                continue;
            }
            let px = x as f32 + 0.5;
            let cov = if let Some(values) = &coverage {
                values[(x - row_x0) as usize]
            } else if accumulate {
                let mut remain = 1.0f32;
                for &si in active {
                    let s = &stamps[si];
                    let dx = px - s.x;
                    if dx.abs() > s.outer {
                        continue;
                    }
                    let dy = py - s.y;
                    let dist_sq = dx * dx + dy * dy;
                    let c = s.coverage_at(dx, dy, dist_sq);
                    if c <= 0.0 {
                        continue;
                    }
                    let a = c * s.alpha;
                    if a > 0.0 {
                        remain *= 1.0 - a;
                        if remain <= 0.0001 {
                            remain = 0.0;
                            break;
                        }
                    }
                }
                1.0 - remain
            } else {
                let mut best = 0.0f32;
                for &si in active {
                    let s = &stamps[si];
                    let dx = px - s.x;
                    if dx.abs() > s.outer {
                        continue;
                    }
                    let dy = py - s.y;
                    let dist_sq = dx * dx + dy * dy;
                    let c = s.coverage_at(dx, dy, dist_sq);
                    if c <= 0.0 {
                        continue;
                    }
                    let a = c * s.alpha;
                    if a > best {
                        best = a;
                        if best >= 1.0 {
                            break;
                        }
                    }
                }
                best
            };
            if cov <= 0.0 {
                continue;
            }
            let paint_a = ((cov * base_a_f32 * selected).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
            if paint_a == 0 {
                continue;
            }
            let dst = row_px[xi];
            row_px[xi] = if erase {
                blend_erase_u8(dst, paint_a)
            } else {
                blend_paint_u8(dst, sr, sg, sb, paint_a)
            };
        }
    };

    pixels.for_rows(width, min_y, max_y + 1, bbox_w, process_row);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_circle_stamps_multi_ex(
    pixels: BrushTarget<'_>,
    width: usize,
    selection: Option<&[u8]>,
    stamps: &[CircleStamp],
    union_min_x: i32,
    union_max_x: i32,
    union_min_y: i32,
    union_max_y: i32,
    color_argb: u32,
    base_a_f32: f32,
    erase: bool,
    accumulate: bool,
    blend_mode: u8,
    alpha_lock: bool,
    pattern: Option<&PreparedPattern<'_>>,
) {
    let min_y = union_min_y as usize;
    let max_y = union_max_y as usize;
    let bbox_w = (union_max_x - union_min_x + 1).max(0) as usize;

    let process_row = |y: usize, row_px: &mut [u32], active_vec: &mut Vec<usize>| {
        let yi = y as i32;
        let py = yi as f32 + 0.5;
        let row_sel = selection.map(|s| &s[y * width..(y + 1) * width]);
        let row_offset = y * width;

        let mut active_indices: [usize; 64] = [0; 64];
        let mut active_len = 0usize;
        active_vec.clear();
        let mut row_x0 = union_max_x + 1;
        let mut row_x1 = union_min_x - 1;
        for (i, s) in stamps.iter().enumerate() {
            if yi >= s.min_y && yi <= s.max_y {
                let dy = py - s.y;
                let dy2 = dy * dy;
                if dy2 <= s.outer_sq {
                    if active_len < active_indices.len() && active_vec.is_empty() {
                        active_indices[active_len] = i;
                        active_len += 1;
                    } else {
                        if active_vec.is_empty() {
                            active_vec.extend_from_slice(&active_indices[..active_len]);
                        }
                        active_vec.push(i);
                    }
                    let max_dx = (s.outer_sq - dy2).max(0.0).sqrt();
                    let sx0 = ((s.x - max_dx - 0.5).floor() as i32).max(s.min_x);
                    let sx1 = ((s.x + max_dx - 0.5).ceil() as i32).min(s.max_x);
                    if sx0 < row_x0 {
                        row_x0 = sx0;
                    }
                    if sx1 > row_x1 {
                        row_x1 = sx1;
                    }
                }
            }
        }
        let active: &[usize] = if active_vec.is_empty() {
            &active_indices[..active_len]
        } else {
            active_vec.as_slice()
        };
        if active.is_empty() || row_x0 > row_x1 {
            return;
        }
        let row_x0 = row_x0.max(union_min_x);
        let row_x1 = row_x1.min(union_max_x);

        let coverage = circle_row_coverage(stamps, active, row_x0, row_x1, py, accumulate);
        for x in row_x0..=row_x1 {
            let xi = x as usize;
            let selected = selection_alpha(row_sel, xi);
            if selected == 0.0 {
                continue;
            }
            let px = x as f32 + 0.5;
            let mut cov = if let Some(values) = &coverage {
                values[(x - row_x0) as usize]
            } else if accumulate {
                let mut remain = 1.0f32;
                for &si in active {
                    let s = &stamps[si];
                    let dx = px - s.x;
                    if dx.abs() > s.outer {
                        continue;
                    }
                    let dy = py - s.y;
                    let dist_sq = dx * dx + dy * dy;
                    let c = s.coverage_at(dx, dy, dist_sq);
                    if c <= 0.0 {
                        continue;
                    }
                    let a = c * s.alpha;
                    if a > 0.0 {
                        remain *= 1.0 - a;
                        if remain <= 0.0001 {
                            remain = 0.0;
                            break;
                        }
                    }
                }
                1.0 - remain
            } else {
                let mut best = 0.0f32;
                for &si in active {
                    let s = &stamps[si];
                    let dx = px - s.x;
                    if dx.abs() > s.outer {
                        continue;
                    }
                    let dy = py - s.y;
                    let dist_sq = dx * dx + dy * dy;
                    let c = s.coverage_at(dx, dy, dist_sq);
                    if c <= 0.0 {
                        continue;
                    }
                    let a = c * s.alpha;
                    if a > best {
                        best = a;
                        if best >= 1.0 {
                            break;
                        }
                    }
                }
                best
            };
            if cov <= 0.0 {
                continue;
            }
            if let Some(pat) = pattern {
                cov = pat.modulate(cov, px, py);
                if cov <= 0.0 {
                    continue;
                }
            }
            let eff_a = (cov * base_a_f32 * selected).clamp(0.0, 1.0);
            if eff_a <= 0.0 {
                continue;
            }
            row_px[xi] = composite_brush_pixel(
                row_px[xi],
                color_argb,
                eff_a,
                erase,
                blend_mode,
                alpha_lock,
                row_offset + xi,
            );
        }
    };

    pixels.for_rows(width, min_y, max_y + 1, bbox_w, process_row);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_circle_stamps_wash_ex(
    mut pixels: BrushTarget<'_>,
    width: usize,
    selection: Option<&[u8]>,
    stamps: &[CircleStamp],
    union_min_x: i32,
    union_max_x: i32,
    union_min_y: i32,
    union_max_y: i32,
    color_argb: u32,
    erase: bool,
    blend_mode: u8,
    alpha_lock: bool,
    pattern: Option<&PreparedPattern<'_>>,
    wash: &mut dyn WashTileStore,
) {
    let base_a_u8 = ((color_argb >> 24) & 0xff) as u8;
    if base_a_u8 == 0 {
        return;
    }
    let base_a_f32 = (base_a_u8 as f32) / 255.0;
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let fast_blend = blend_mode == 0 && !alpha_lock;
    let tile_size = wash.tile_size().max(1);
    let min_y = union_min_y as usize;
    let max_y = union_max_y as usize;
    let mut active_overflow: Vec<usize> = Vec::new();

    for y in min_y..=max_y {
        let yi = y as i32;
        let py = yi as f32 + 0.5;
        let row_offset = y * width;
        let row_px = pixels.row(y, width);
        let row_sel = selection.map(|s| &s[row_offset..(y + 1) * width]);

        let mut active_stack: [usize; 64] = [0; 64];
        let mut active_len = 0usize;
        active_overflow.clear();
        let mut row_x0 = union_max_x + 1;
        let mut row_x1 = union_min_x - 1;
        for (i, s) in stamps.iter().enumerate() {
            if yi >= s.min_y && yi <= s.max_y {
                if active_len < active_stack.len() && active_overflow.is_empty() {
                    active_stack[active_len] = i;
                    active_len += 1;
                } else {
                    if active_overflow.is_empty() {
                        active_overflow.extend_from_slice(&active_stack[..active_len]);
                    }
                    active_overflow.push(i);
                }
                row_x0 = row_x0.min(s.min_x);
                row_x1 = row_x1.max(s.max_x);
            }
        }
        let active: &[usize] = if active_overflow.is_empty() {
            &active_stack[..active_len]
        } else {
            active_overflow.as_slice()
        };
        if active.is_empty() || row_x0 > row_x1 {
            continue;
        }
        let row_x0 = row_x0.max(union_min_x);
        let row_x1 = row_x1.min(union_max_x);

        let ty = (y as u32) / tile_size;
        let ly = ((y as u32) - ty * tile_size) as usize;
        let tx_start = (row_x0 as u32) / tile_size;
        let tx_end = (row_x1 as u32) / tile_size;

        for tx in tx_start..=tx_end {
            let Some((before_row, cov_row)) = wash.tile_row_mut(tx, ty, ly) else {
                continue;
            };
            let tile_x0 = (tx * tile_size) as i32;
            let span_x0 = row_x0.max(tile_x0);
            let span_x1 = row_x1.min(tile_x0 + before_row.len() as i32 - 1);
            for x in span_x0..=span_x1 {
                let xi = x as usize;
                let selected = row_sel.map_or(255, |sel| sel[xi]);
                let lx = (x - tile_x0) as usize;
                let old_cov = cov_row[lx];
                if old_cov >= selected {
                    continue;
                }
                let px = x as f32 + 0.5;
                let mut best = 0.0f32;
                for &si in active {
                    let s = &stamps[si];
                    let dx = px - s.x;
                    if dx.abs() > s.outer {
                        continue;
                    }
                    let dy = py - s.y;
                    let dist_sq = dx * dx + dy * dy;
                    let c = s.coverage_at(dx, dy, dist_sq);
                    if c <= 0.0 {
                        continue;
                    }
                    let a = c * s.alpha;
                    if a > best {
                        best = a;
                        if best >= 1.0 {
                            break;
                        }
                    }
                }
                if best <= 0.0 {
                    continue;
                }
                if let Some(pat) = pattern {
                    best = pat.modulate(best, px, py);
                    if best <= 0.0 {
                        continue;
                    }
                }
                let new_cov = (best.clamp(0.0, 1.0) * selected as f32 + 0.5) as u8;
                if new_cov <= old_cov {
                    continue;
                }
                cov_row[lx] = new_cov;
                let pre = before_row[lx];
                if fast_blend {
                    let paint_a = if base_a_u8 == 255 {
                        new_cov as u32
                    } else {
                        div_255_round((new_cov as u32) * (base_a_u8 as u32))
                    };
                    if paint_a == 0 {
                        continue;
                    }
                    row_px[xi] = if erase {
                        blend_erase_u8(pre, paint_a)
                    } else {
                        blend_paint_u8(pre, sr, sg, sb, paint_a)
                    };
                } else {
                    let eff_a = ((new_cov as f32) / 255.0 * base_a_f32).clamp(0.0, 1.0);
                    if eff_a <= 0.0 {
                        continue;
                    }
                    row_px[xi] = composite_brush_pixel(
                        pre,
                        color_argb,
                        eff_a,
                        erase,
                        blend_mode,
                        alpha_lock,
                        row_offset + xi,
                    );
                }
            }
        }
    }
}
