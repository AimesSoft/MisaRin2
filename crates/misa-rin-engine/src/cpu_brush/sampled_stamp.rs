use std::f32::consts::FRAC_1_SQRT_2;

use super::circle_stamp::{
    draw_circle_stamps_multi, draw_circle_stamps_multi_ex, draw_single_circle_stamp, CircleStamp,
};
use super::dab_resources::{
    composite_brush_pixel, BrushRenderExtras, BrushTarget, PreparedMaskedTip, PreparedPattern,
};
use super::primitives::*;
use super::segment_sampling::{mix32, BrushPoint};

#[derive(Clone, Copy)]
pub(super) struct BoundedPoint<'b> {
    pub(super) p: BrushPoint,
    pub(super) alpha: f32,
    pub(super) min_x: i32,
    pub(super) max_x: i32,
    pub(super) min_y: i32,
    pub(super) max_y: i32,
    pub(super) masked: Option<PreparedMaskedTip<'b>>,
}

impl BoundedPoint<'_> {
    pub(super) fn plain_square(&self) -> bool {
        // Preserve the general path for degenerate or extreme coordinates.
        let p = &self.p;
        p.rot_sin == 0.0
            && p.rot_cos == 1.0
            && p.radius > EPS
            && p.radius <= 65536.0
            && p.x.abs().max(p.y.abs()) <= 65536.0
    }
}

/// Same 2 × 2 or 4 × 4 sample locations, stamp order and reduction order as the
/// general rasterizer. A plain square needs no rotation or texture lookup.
#[allow(clippy::too_many_arguments)]
pub(super) fn square_coverage<const N: usize>(
    bounded: &[BoundedPoint<'_>],
    row: &[usize],
    x: i32,
    center_y: f32,
    feather: f32,
    softness: f32,
    accumulate: bool,
    offsets: [f32; N],
) -> f32 {
    let center_x = x as f32 + 0.5;
    let mut coverage = [if accumulate { 1.0f32 } else { 0.0 }; 16];
    for &index in row {
        let bp = &bounded[index];
        if x < bp.min_x || x > bp.max_x {
            continue;
        }
        let p = &bp.p;
        let half = p.radius * FRAC_1_SQRT_2;
        let edge = feather.max(p.radius * softness);
        let inner = (p.radius - edge).max(0.0);
        let outer = p.radius + edge;
        // The farthest sample is 0.375 px along either axis. Use a
        // conservative half pixel to classify wholly empty or solid pixels.
        let d = (center_x - p.x).abs().max((center_y - p.y).abs());
        if d > half + edge + 0.5 {
            continue;
        }
        if bp.alpha == 1.0 && d + 0.5 + edge < half {
            return 1.0;
        }
        for (row, oy) in coverage.chunks_exact_mut(N).zip(offsets) {
            let dy = center_y + oy - p.y;
            for (sample, ox) in row.iter_mut().zip(offsets) {
                let dx = center_x + ox - p.x;
                let dist = p.radius + signed_distance_box(dx, dy, half);
                let a = ((outer - dist) / (outer - inner)).clamp(0.0, 1.0) * bp.alpha;
                if accumulate {
                    *sample *= 1.0 - a;
                    if *sample <= 0.0001 {
                        *sample = 0.0;
                    }
                } else {
                    *sample = sample.max(a);
                }
            }
        }
    }
    let mut sum = 0.0;
    for &v in &coverage[..N * N] {
        sum += if accumulate { 1.0 - v } else { v };
    }
    clamp01(sum / (N * N) as f32)
}

pub(super) fn draw_points_sampled<'a>(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    points: &[BrushPoint],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: u8,
    accumulate: bool,
    selection_ptr: *const u8,
    selection_len: usize,
    custom_mask: Option<CustomMaskView<'a>>,
    screentone: ScreentoneSettings,
) -> u8 {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if points.is_empty() || pixels_ptr.is_null() || pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixel_count) };
    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, pixel_count) })
    };
    draw_points_sampled_ex(
        BrushTarget::Direct(pixels),
        width,
        height,
        points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        erase,
        accumulate,
        selection,
        custom_mask,
        screentone,
        &BrushRenderExtras::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_points_sampled_ex<'a>(
    pixels: BrushTarget<'_>,
    width: u32,
    height: u32,
    points: &[BrushPoint],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: u8,
    accumulate: bool,
    selection: Option<&[u8]>,
    custom_mask: Option<CustomMaskView<'a>>,
    screentone: ScreentoneSettings,
    extras: &BrushRenderExtras<'_>,
) -> u8 {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if points.is_empty() || pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return 0;
    }
    let selection = selection.filter(|s| s.len() >= pixel_count);

    let base_a = unpack_a(color_argb);
    if base_a <= 0.0 {
        return 1;
    }
    let aa_level = antialias_level.min(9);
    let soft = clamp01(softness);
    let feather = antialias_feather(aa_level);
    let use_screentone = screentone.enabled;
    let erase_flag = erase != 0;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let has_masked_brush = extras.masked_brush.as_ref().is_some_and(|m| {
        m.opacity.is_finite() && m.opacity > 1e-6 && m.size_scale.is_finite() && m.size_scale > 0.0
    });
    let fast_blend = extras.blend_mode == 0 && !extras.alpha_lock;

    // Unified high-precision circular brush path (without custom texture, screentone, or masked brush):
    // - radius <= 0.6px: exact subpixel disk-pixel area integral
    // - 0.6px < radius < 1.25px: 6x6 geometric supersampling
    // - 1.25px <= radius < 5.0px: 3x3 geometric supersampling
    // - radius >= 5.0px (or aa_level == 0): analytic scanline fast path with symmetric AA
    if brush_shape == 0 && custom_mask.is_none() && !use_screentone && !has_masked_brush {
        {
            let mut stamps = Vec::with_capacity(points.len());
            let mut union_min_x = width as i32;
            let mut union_min_y = height as i32;
            let mut union_max_x = 0i32;
            let mut union_max_y = 0i32;
            for p in points {
                if let Some(s) = CircleStamp::from_point(p, soft, feather, aa_level, width, height)
                {
                    if stamps.is_empty() {
                        union_min_x = s.min_x;
                        union_max_x = s.max_x;
                        union_min_y = s.min_y;
                        union_max_y = s.max_y;
                    } else {
                        union_min_x = union_min_x.min(s.min_x);
                        union_max_x = union_max_x.max(s.max_x);
                        union_min_y = union_min_y.min(s.min_y);
                        union_max_y = union_max_y.max(s.max_y);
                    }
                    stamps.push(s);
                }
            }
            if stamps.is_empty() {
                return 1;
            }
            if fast_blend && pattern.is_none() {
                if stamps.len() == 1 {
                    draw_single_circle_stamp(
                        pixels,
                        width as usize,
                        selection,
                        &stamps[0],
                        color_argb,
                        base_a,
                        erase_flag,
                    );
                } else {
                    draw_circle_stamps_multi(
                        pixels,
                        width as usize,
                        selection,
                        &stamps,
                        union_min_x,
                        union_max_x,
                        union_min_y,
                        union_max_y,
                        color_argb,
                        base_a,
                        erase_flag,
                        accumulate,
                    );
                }
            } else {
                draw_circle_stamps_multi_ex(
                    pixels,
                    width as usize,
                    selection,
                    &stamps,
                    union_min_x,
                    union_max_x,
                    union_min_y,
                    union_max_y,
                    color_argb,
                    base_a,
                    erase_flag,
                    accumulate,
                    extras.blend_mode,
                    extras.alpha_lock,
                    pattern.as_ref(),
                );
            }
            return 1;
        }
    }

    // General path (small <10px AA brushes, triangle/square/star shapes, custom masks, screentone, masked brush)
    // with per-point bbox culling, bilinear large custom-mask single-sample optimization, and row parallelism.
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let custom_mask_ref = custom_mask.as_ref();

    let mut bounded: Vec<BoundedPoint<'_>> = Vec::with_capacity(points.len());
    let mut union_min_x = width as i32;
    let mut union_min_y = height as i32;
    let mut union_max_x: i32 = 0;
    let mut union_max_y: i32 = 0;
    let mut min_valid_radius = f32::INFINITY;

    for (pt_idx, p) in points.iter().enumerate() {
        if !p.x.is_finite() || !p.y.is_finite() || !p.radius.is_finite() || p.radius <= 0.0 {
            continue;
        }
        let alpha = if p.alpha.is_finite() {
            p.alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if alpha <= 0.0 {
            continue;
        }
        let edge = feather.max(p.radius * soft);
        let outer = p.radius + edge + 1.5;
        let min_x = (p.x - outer).floor().max(0.0) as i32;
        let max_x = (p.x + outer).ceil().min((width as f32) - 1.0) as i32;
        let min_y = (p.y - outer).floor().max(0.0) as i32;
        let max_y = (p.y + outer).ceil().min((height as f32) - 1.0) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }
        min_valid_radius = min_valid_radius.min(p.radius);
        if bounded.is_empty() {
            union_min_x = min_x;
            union_max_x = max_x;
            union_min_y = min_y;
            union_max_y = max_y;
        } else {
            union_min_x = union_min_x.min(min_x);
            union_max_x = union_max_x.max(max_x);
            union_min_y = union_min_y.min(min_y);
            union_max_y = union_max_y.max(max_y);
        }
        let masked = extras.masked_brush.as_ref().and_then(|tip| {
            let seed = mix32(
                (pt_idx as u32).wrapping_mul(0x9E37_79B1)
                    ^ p.x.to_bits().rotate_left(13)
                    ^ p.y.to_bits(),
            );
            PreparedMaskedTip::new(
                tip,
                p.x,
                p.y,
                p.radius * 2.0,
                p.rot_sin,
                p.rot_cos,
                seed,
                aa_level,
            )
        });
        bounded.push(BoundedPoint {
            p: *p,
            alpha,
            min_x,
            max_x,
            min_y,
            max_y,
            masked,
        });
    }

    if bounded.is_empty() {
        return 1;
    }

    // Custom texture masks already use bilinear sampling; single center sample avoids
    // redundant samples^2 bilinear lookups across all diameters (4x–16x speedup on sumi_e/chalk).
    // For non-circle shapes, screentone, or sub-6px AA>=2 circles, cap supersampling order
    // at 4x4 so high AA levels never stall interactive strokes.
    let _ = min_valid_radius;
    let samples = if (custom_mask_ref.is_some() || has_masked_brush) && !use_screentone {
        1u32
    } else {
        antialias_samples_per_axis(aa_level).min(MAX_GENERAL_SUPERSAMPLE_AXIS)
    };
    let plain_square = brush_shape == 2
        && matches!(samples, 2 | 4)
        && custom_mask_ref.is_none()
        && !has_masked_brush
        && !use_screentone
        && bounded.iter().all(BoundedPoint::plain_square);
    let inv_samples = 1.0 / (samples as f32);
    let total_samples = (samples * samples) as f32;

    let w_usize = width as usize;
    let min_y_u = union_min_y as usize;
    let max_y_u = union_max_y as usize;
    let bbox_w = (union_max_x - union_min_x + 1).max(0) as usize;
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;

    let process_row = |y: usize, row_px: &mut [u32], row_pts_overflow: &mut Vec<usize>| {
        let yi = y as i32;
        let row_sel = selection.map(|s| &s[y * w_usize..(y + 1) * w_usize]);

        let mut row_pts_stack: [usize; 64] = [0; 64];
        let mut row_pts_len = 0usize;
        row_pts_overflow.clear();
        let mut rx0 = union_max_x + 1;
        let mut rx1 = union_min_x - 1;
        for (i, bp) in bounded.iter().enumerate() {
            if yi >= bp.min_y && yi <= bp.max_y {
                if row_pts_len < row_pts_stack.len() && row_pts_overflow.is_empty() {
                    row_pts_stack[row_pts_len] = i;
                    row_pts_len += 1;
                } else {
                    if row_pts_overflow.is_empty() {
                        row_pts_overflow.extend_from_slice(&row_pts_stack[..row_pts_len]);
                    }
                    row_pts_overflow.push(i);
                }
                rx0 = rx0.min(bp.min_x);
                rx1 = rx1.max(bp.max_x);
            }
        }
        let row_pts: &[usize] = if row_pts_overflow.is_empty() {
            &row_pts_stack[..row_pts_len]
        } else {
            row_pts_overflow.as_slice()
        };
        if row_pts.is_empty() || rx0 > rx1 {
            return;
        }
        let rx0 = rx0.max(union_min_x);
        let rx1 = rx1.min(union_max_x);

        let eval_sample = |x: i32, sample_x: f32, sample_y: f32| -> f32 {
            let mut sample_cov = if accumulate {
                let mut remain = 1.0f32;
                for &bi in row_pts {
                    let bp = &bounded[bi];
                    if x < bp.min_x || x > bp.max_x {
                        continue;
                    }
                    let p = &bp.p;
                    let mut a = if let Some(mask) = custom_mask_ref {
                        let rel_x = sample_x - p.x;
                        let rel_y = sample_y - p.y;
                        let (rx, ry) = rotate_to_brush_space(rel_x, rel_y, p.rot_sin, p.rot_cos);
                        custom_mask_alpha(rx, ry, p.radius, soft, mask) * bp.alpha
                    } else {
                        let dist = shape_distance_to_point(
                            sample_x,
                            sample_y,
                            p.x,
                            p.y,
                            p.radius,
                            p.rot_sin,
                            p.rot_cos,
                            brush_shape,
                        );
                        brush_alpha(dist, p.radius, soft, aa_level) * bp.alpha
                    };
                    if a > 0.0 {
                        if let Some(ref mt) = bp.masked {
                            a = mt.modulate(a, sample_x, sample_y);
                        }
                    }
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
                for &bi in row_pts {
                    let bp = &bounded[bi];
                    if x < bp.min_x || x > bp.max_x {
                        continue;
                    }
                    let p = &bp.p;
                    let mut a = if let Some(mask) = custom_mask_ref {
                        let rel_x = sample_x - p.x;
                        let rel_y = sample_y - p.y;
                        let (rx, ry) = rotate_to_brush_space(rel_x, rel_y, p.rot_sin, p.rot_cos);
                        custom_mask_alpha(rx, ry, p.radius, soft, mask) * bp.alpha
                    } else {
                        let dist = shape_distance_to_point(
                            sample_x,
                            sample_y,
                            p.x,
                            p.y,
                            p.radius,
                            p.rot_sin,
                            p.rot_cos,
                            brush_shape,
                        );
                        brush_alpha(dist, p.radius, soft, aa_level) * bp.alpha
                    };
                    if a > 0.0 {
                        if let Some(ref mt) = bp.masked {
                            a = mt.modulate(a, sample_x, sample_y);
                        }
                    }
                    if a > best {
                        best = a;
                        if best >= 1.0 {
                            break;
                        }
                    }
                }
                best
            };
            if use_screentone {
                let mask = screentone_mask_at(sample_x, sample_y, screentone, aa_level);
                if mask <= 0.0 {
                    return 0.0;
                }
                sample_cov *= mask;
            }
            sample_cov
        };

        let center_y = yi as f32 + 0.5;
        let row_offset = y * w_usize;
        for x in rx0..=rx1 {
            let xi = x as usize;
            let selected = selection_alpha(row_sel, xi);
            if selected == 0.0 {
                continue;
            }
            let center_x = x as f32 + 0.5;
            let mut coverage = if plain_square && samples == 2 {
                square_coverage(
                    &bounded,
                    row_pts,
                    x,
                    center_y,
                    feather,
                    soft,
                    accumulate,
                    [-0.25, 0.25],
                )
            } else if plain_square {
                square_coverage(
                    &bounded,
                    row_pts,
                    x,
                    center_y,
                    feather,
                    soft,
                    accumulate,
                    [-0.375, -0.125, 0.125, 0.375],
                )
            } else if samples == 1 {
                clamp01(eval_sample(x, center_x, center_y))
            } else {
                let mut accum = 0.0f32;
                for sy in 0..samples {
                    let oy = (sy as f32 + 0.5) * inv_samples - 0.5;
                    let sample_y = center_y + oy;
                    for sx in 0..samples {
                        let ox = (sx as f32 + 0.5) * inv_samples - 0.5;
                        let sample_x = center_x + ox;
                        accum += eval_sample(x, sample_x, sample_y);
                    }
                }
                clamp01(accum / total_samples.max(1.0))
            };
            if coverage <= 0.0 {
                continue;
            }
            if let Some(pat) = pattern_ref {
                coverage = pat.modulate(coverage, center_x, center_y);
                if coverage <= 0.0 {
                    continue;
                }
            }
            let eff_a = clamp01(coverage * base_a * selected);
            if eff_a <= 0.0 {
                continue;
            }
            let dst = row_px[xi];
            row_px[xi] = if fast_blend {
                let paint_a = (eff_a * 255.0 + 0.5) as u32;
                if paint_a == 0 {
                    continue;
                }
                if erase_flag {
                    blend_erase_u8(dst, paint_a)
                } else {
                    blend_paint_u8(dst, sr, sg, sb, paint_a)
                }
            } else {
                composite_brush_pixel(
                    dst,
                    color_argb,
                    eff_a,
                    erase_flag,
                    blend_mode,
                    alpha_lock,
                    row_offset + xi,
                )
            };
        }
    };

    pixels.for_rows(w_usize, min_y_u, max_y_u + 1, bbox_w, process_row);
    1
}
