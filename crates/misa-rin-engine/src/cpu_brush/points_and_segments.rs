use super::circle_stamp::{draw_circle_stamps_wash_ex, CircleStamp};
use super::dab_resources::{
    composite_brush_pixel, BrushRenderExtras, BrushTarget, PreparedMaskedTip, PreparedPattern,
};
use super::primitives::*;
use super::sampled_stamp::{
    draw_points_sampled, draw_points_sampled_ex, square_coverage, BoundedPoint,
};
use super::segment_sampling::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct CapsuleCoverageSample {
    coverage: f32,
    radius: f32,
}

pub(super) fn capsule_coverage_sample(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    abx: f32,
    aby: f32,
    inv_len_sq: f32,
    include_start_cap: bool,
    variable_radius: bool,
    start_radius: f32,
    radius_delta: f32,
    feather: f32,
    antialias_level: u32,
) -> Option<CapsuleCoverageSample> {
    let raw_t = ((px - ax) * abx + (py - ay) * aby) * inv_len_sq;
    let mut t = raw_t;
    if t < 0.0 {
        if !include_start_cap && t < -1.0e-6 {
            return None;
        }
        t = 0.0;
    } else if t > 1.0 {
        t = 1.0;
    }
    let closest_x = ax + abx * t;
    let closest_y = ay + aby * t;
    let dxp = px - closest_x;
    let dyp = py - closest_y;
    let distance = (dxp * dxp + dyp * dyp).sqrt();
    let mut radius = if variable_radius {
        start_radius + radius_delta * t
    } else {
        start_radius
    };
    radius = radius.abs();
    if radius == 0.0 && feather == 0.0 {
        return None;
    }
    let coverage = compute_pixel_coverage(dxp, dyp, distance, radius, feather, antialias_level);
    if coverage <= 0.0 {
        return None;
    }
    Some(CapsuleCoverageSample { coverage, radius })
}

pub(super) fn supersample_capsule_coverage(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    abx: f32,
    aby: f32,
    inv_len_sq: f32,
    include_start_cap: bool,
    variable_radius: bool,
    start_radius: f32,
    radius_delta: f32,
    feather: f32,
    antialias_level: u32,
    supersample: i32,
) -> f32 {
    if supersample <= 1 {
        return capsule_coverage_sample(
            px,
            py,
            ax,
            ay,
            abx,
            aby,
            inv_len_sq,
            include_start_cap,
            variable_radius,
            start_radius,
            radius_delta,
            feather,
            antialias_level,
        )
        .map(|s| s.coverage)
        .unwrap_or(0.0);
    }
    let step = 1.0 / supersample as f32;
    let start = -0.5 + step * 0.5;
    let mut accum = 0.0;
    for sy in 0..supersample {
        let offset_y = start + sy as f32 * step;
        let sample_py = py + offset_y;
        for sx in 0..supersample {
            let offset_x = start + sx as f32 * step;
            let sample_px = px + offset_x;
            if let Some(sample) = capsule_coverage_sample(
                sample_px,
                sample_py,
                ax,
                ay,
                abx,
                aby,
                inv_len_sq,
                include_start_cap,
                variable_radius,
                start_radius,
                radius_delta,
                feather,
                antialias_level,
            ) {
                accum += sample.coverage;
            }
        }
    }
    let inv = 1.0 / (supersample * supersample) as f32;
    accum * inv
}

/// Sparse tile storage for Wash painting mode (`max` coverage per stroke
/// composited once over the pre-stroke layer snapshot, preventing overlapping-dab AA
/// edge crushing and subpixel hairline darkening).
pub trait WashTileStore {
    fn tile_size(&self) -> u32;
    /// Return `(before_row_slice, cov_row_slice)` for the tile `(tx, ty)` at local row `ly`.
    fn tile_row_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u8])>;
}

/// Build a single `StampPoint` using the exact same snapping and random rotation logic as
/// `cpu_brush_draw_stamp`, for routing single-stamp strokes through the Wash-mode rasterizer.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_single_stamp_point(
    center_x: f32,
    center_y: f32,
    radius: f32,
    brush_shape: u32,
    random_rotation: bool,
    rotation_seed: u32,
    rotation_jitter: f32,
    snap_to_pixel: bool,
    has_custom_mask: bool,
) -> StampPoint {
    let mut cx = center_x;
    let mut cy = center_y;
    let mut r = radius;
    if snap_to_pixel {
        cx = cx.floor() + 0.5;
        cy = cy.floor() + 0.5;
        if r.is_finite() {
            r = (r * 2.0).round() * 0.5;
        }
    }
    if !r.is_finite() || r <= 0.0 {
        r = 0.01;
    }
    let supports_rotation = brush_shape != 0 || has_custom_mask;
    let needs_rotation = random_rotation && rotation_jitter > 0.0001 && supports_rotation;
    let (rot_sin, rot_cos) = if needs_rotation {
        let jitter = if rotation_jitter.is_finite() {
            rotation_jitter.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let angle = brush_random_rotation_radians(cx, cy, rotation_seed) * jitter;
        (angle.sin(), angle.cos())
    } else {
        (0.0, 1.0)
    };
    StampPoint {
        x: cx,
        y: cy,
        radius: r,
        alpha: 1.0,
        rot_sin,
        rot_cos,
    }
}

/// Rasterize a batch of `StampPoint`s using Wash painting mode (`max` coverage
/// accumulated across the entire stroke and composited once over the pre-stroke layer tiles).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_points_wash(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    points: &[StampPoint],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    wash: &mut dyn WashTileStore,
) -> bool {
    cpu_brush_draw_points_wash_ex(
        pixels,
        width,
        height,
        points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        erase,
        custom_mask,
        selection,
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
        &BrushRenderExtras::default(),
        wash,
    )
}

/// Rasterize a batch of `StampPoint`s in Wash mode with 27 blend modes, Alpha Lock,
/// Masked Brush dual tip, and Pattern paper texture.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_points_wash_ex<'a>(
    pixels: impl Into<BrushTarget<'a>>,
    width: u32,
    height: u32,
    points: &[StampPoint],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    extras: &BrushRenderExtras<'_>,
    wash: &mut dyn WashTileStore,
) -> bool {
    if points.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut pixels = pixels.into();
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let base_a_u8 = ((color_argb >> 24) & 0xff) as u8;
    if base_a_u8 == 0 {
        return true;
    }
    let base_a_f32 = (base_a_u8 as f32) / 255.0;
    let selection = selection.filter(|s| s.len() >= pixel_count);
    let custom_mask_view = custom_mask
        .and_then(|(cw, ch, data)| custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len()));
    let screentone = screentone_settings_from_params(
        u8::from(screentone_enabled),
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );
    let aa_level = antialias_level.min(9);
    let soft = clamp01(softness);
    let feather = antialias_feather(aa_level);
    let use_screentone = screentone.enabled;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let has_masked_brush = extras.masked_brush.as_ref().is_some_and(|m| {
        m.opacity.is_finite() && m.opacity > 1e-6 && m.size_scale.is_finite() && m.size_scale > 0.0
    });
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;
    let fast_blend = blend_mode == 0 && !alpha_lock;

    // Unified high-precision circular brush path (without custom texture, screentone, or masked brush).
    if brush_shape == 0 && custom_mask_view.is_none() && !use_screentone && !has_masked_brush {
        let mut stamps = Vec::with_capacity(points.len());
        let mut union_min_x = width as i32;
        let mut union_min_y = height as i32;
        let mut union_max_x = 0i32;
        let mut union_max_y = 0i32;
        for p in points {
            if let Some(s) = CircleStamp::from_point(p, soft, feather, aa_level, width, height) {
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
            return true;
        }
        draw_circle_stamps_wash_ex(
            pixels,
            width as usize,
            selection,
            &stamps,
            union_min_x,
            union_max_x,
            union_min_y,
            union_max_y,
            color_argb,
            erase,
            blend_mode,
            alpha_lock,
            pattern_ref,
            wash,
        );
        return true;
    }

    // General Wash path (non-circle shapes, custom texture masks, screentone, masked brush).
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let custom_mask_ref = custom_mask_view.as_ref();

    let mut bounded: Vec<BoundedPoint<'_>> = Vec::with_capacity(points.len());
    let mut union_min_x = width as i32;
    let mut union_min_y = height as i32;
    let mut union_max_x = 0i32;
    let mut union_max_y = 0i32;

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
        return true;
    }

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
    let tile_size = wash.tile_size().max(1);
    let w_usize = width as usize;
    let min_y_u = union_min_y as usize;
    let max_y_u = union_max_y as usize;
    let mut row_pts_overflow: Vec<usize> = Vec::new();

    for y in min_y_u..=max_y_u {
        let yi = y as i32;
        let row_offset = y * w_usize;
        let row_px = pixels.row(y, w_usize);
        let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);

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
            continue;
        }
        let rx0 = rx0.max(union_min_x);
        let rx1 = rx1.min(union_max_x);
        let center_y = yi as f32 + 0.5;

        let eval_sample = |x: i32, sample_x: f32, sample_y: f32| -> f32 {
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
            if use_screentone {
                let mask = screentone_mask_at(sample_x, sample_y, screentone, aa_level);
                if mask <= 0.0 {
                    return 0.0;
                }
                best *= mask;
            }
            best
        };

        let ty = (y as u32) / tile_size;
        let ly = ((y as u32) - ty * tile_size) as usize;
        let tx_start = (rx0 as u32) / tile_size;
        let tx_end = (rx1 as u32) / tile_size;

        for tx in tx_start..=tx_end {
            let Some((before_row, cov_row)) = wash.tile_row_mut(tx, ty, ly) else {
                continue;
            };
            let tile_x0 = (tx * tile_size) as i32;
            let span_x0 = rx0.max(tile_x0);
            let span_x1 = rx1.min(tile_x0 + before_row.len() as i32 - 1);
            for x in span_x0..=span_x1 {
                let xi = x as usize;
                let selected = row_sel.map_or(255, |sel| sel[xi]);
                let lx = (x - tile_x0) as usize;
                let old_cov = cov_row[lx];
                if old_cov >= selected {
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
                        false,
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
                        false,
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
                let new_cov = (coverage * selected as f32 + 0.5) as u8;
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

    true
}

/// Rasterize a pre-sampled batch of `StampPoint`s in a single pass.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_points(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    points: &[StampPoint],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: bool,
    accumulate: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
) -> bool {
    cpu_brush_draw_points_ex(
        pixels,
        width,
        height,
        points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        erase,
        accumulate,
        custom_mask,
        selection,
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
        &BrushRenderExtras::default(),
    )
}

/// Rasterize a pre-sampled batch of `StampPoint`s with 27 blend modes, Alpha Lock,
/// Masked Brush dual tip, and Pattern paper texture.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_points_ex<'a>(
    pixels: impl Into<BrushTarget<'a>>,
    width: u32,
    height: u32,
    points: &[StampPoint],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: bool,
    accumulate: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    extras: &BrushRenderExtras<'_>,
) -> bool {
    if points.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let custom_mask_view = custom_mask
        .and_then(|(cw, ch, data)| custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len()));
    let screentone = screentone_settings_from_params(
        u8::from(screentone_enabled),
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );
    draw_points_sampled_ex(
        pixels.into(),
        width,
        height,
        points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        u8::from(erase),
        accumulate,
        selection,
        custom_mask_view,
        screentone,
        extras,
    ) != 0
}

#[no_mangle]
pub extern "C" fn cpu_brush_draw_stamp_segment(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    start_radius: f32,
    end_radius: f32,
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    include_start: u8,
    erase: u8,
    random_rotation: u8,
    smooth_rotation: u8,
    rotation_seed: u32,
    rotation_jitter: f32,
    screentone_enabled: u8,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    spacing: f32,
    scatter: f32,
    softness: f32,
    snap_to_pixel: u8,
    accumulate: u8,
    custom_mask_width: u32,
    custom_mask_height: u32,
    custom_mask_ptr: *const u8,
    custom_mask_len: usize,
    selection_ptr: *const u8,
    selection_len: usize,
) -> u8 {
    if pixels_ptr.is_null() || width == 0 || height == 0 {
        return 0;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }

    let distance = ((end_x - start_x).powi(2) + (end_y - start_y).powi(2)).sqrt();
    if !distance.is_finite() || distance <= 0.0001 {
        let sample_radius = if end_radius.is_finite() {
            end_radius
        } else {
            0.01
        };
        return cpu_brush_draw_stamp(
            pixels_ptr,
            pixels_len,
            width,
            height,
            end_x,
            end_y,
            sample_radius,
            color_argb,
            brush_shape,
            antialias_level,
            softness,
            erase,
            random_rotation,
            smooth_rotation,
            rotation_seed,
            rotation_jitter,
            screentone_enabled,
            screentone_spacing,
            screentone_dot_size,
            screentone_rotation,
            screentone_softness,
            screentone_shape,
            snap_to_pixel,
            custom_mask_width,
            custom_mask_height,
            custom_mask_ptr,
            custom_mask_len,
            selection_ptr,
            selection_len,
        );
    }

    let custom_mask = custom_mask_view_from_params(
        custom_mask_width,
        custom_mask_height,
        custom_mask_ptr,
        custom_mask_len,
    );
    let mut points: Vec<BrushPoint> = Vec::new();
    cpu_brush_sample_segment_points(
        &mut points,
        start_x,
        start_y,
        end_x,
        end_y,
        start_radius,
        end_radius,
        brush_shape,
        include_start != 0,
        random_rotation != 0,
        smooth_rotation != 0,
        rotation_seed,
        rotation_jitter,
        spacing,
        scatter,
        snap_to_pixel != 0,
        custom_mask.as_ref().map(|m| (m.width, m.height)),
    );
    let screentone = screentone_settings_from_params(
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );
    draw_points_sampled(
        pixels_ptr,
        pixels_len,
        width,
        height,
        &points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        erase,
        accumulate != 0,
        selection_ptr,
        selection_len,
        custom_mask,
        screentone,
    )
}

#[no_mangle]
pub extern "C" fn cpu_brush_draw_capsule_segment(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    start_radius: f32,
    end_radius: f32,
    color_argb: u32,
    antialias_level: u32,
    include_start_cap: u8,
    erase: u8,
    screentone_enabled: u8,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    selection_ptr: *const u8,
    selection_len: usize,
) -> u8 {
    if pixels_ptr.is_null() || width == 0 || height == 0 {
        return 0;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }

    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixels_len) };
    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, selection_len) })
    };

    let max_radius = start_radius.abs().max(end_radius.abs()).max(0.0);
    if max_radius <= 0.0 {
        return 1;
    }
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    let aa_level = antialias_level.min(9);
    let feather = antialias_feather(aa_level);
    let include_start = include_start_cap != 0;

    let src_a = unpack_a(color_argb);
    let src_r = unpack_r(color_argb);
    let src_g = unpack_g(color_argb);
    let src_b = unpack_b(color_argb);
    let screentone = screentone_settings_from_params(
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );

    if len_sq <= 1.0e-6 {
        let expand = max_radius + feather + 1.5;
        let min_x = (ax - expand).floor().max(0.0) as i32;
        let max_x = (ax + expand).ceil().min((width as f32) - 1.0) as i32;
        let min_y = (ay - expand).floor().max(0.0) as i32;
        let max_y = (ay + expand).ceil().min((height as f32) - 1.0) as i32;
        if min_x > max_x || min_y > max_y {
            return 1;
        }
        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            let row = (y as usize) * (width as usize);
            for x in min_x..=max_x {
                let idx = row + (x as usize);
                let selected = selection_alpha(selection, idx);
                if selected == 0.0 {
                    continue;
                }
                let px = x as f32 + 0.5;
                let dx = px - ax;
                let dy = py - ay;
                let distance = (dx * dx + dy * dy).sqrt();
                let mut coverage =
                    compute_pixel_coverage(dx, dy, distance, max_radius, feather, aa_level);
                if screentone.enabled {
                    let mask = screentone_mask_at(px, py, screentone, aa_level);
                    if mask <= 0.0 {
                        continue;
                    }
                    coverage *= mask;
                }
                if coverage <= 0.0 {
                    continue;
                }
                let dst = pixels[idx];
                let alpha = if coverage >= 0.999 {
                    src_a
                } else {
                    clamp01(coverage * src_a)
                } * selected;
                if alpha <= 0.0 {
                    continue;
                }
                pixels[idx] = if erase != 0 {
                    blend_erase(dst, alpha)
                } else {
                    blend_paint(dst, src_r, src_g, src_b, alpha)
                };
            }
        }
        return 1;
    }

    let inv_len_sq = 1.0 / len_sq;
    let expand = max_radius + feather + 1.5;
    let min_x = (ax.min(bx) - expand).floor().max(0.0) as i32;
    let max_x = (ax.max(bx) + expand).ceil().min((width as f32) - 1.0) as i32;
    let min_y = (ay.min(by) - expand).floor().max(0.0) as i32;
    let max_y = (ay.max(by) + expand).ceil().min((height as f32) - 1.0) as i32;
    if min_x > max_x || min_y > max_y {
        return 1;
    }

    let variable_radius = (start_radius - end_radius).abs() > 1.0e-6;
    let radius_delta = end_radius - start_radius;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = (y as usize) * (width as usize);
        for x in min_x..=max_x {
            let idx = row + (x as usize);
            let selected = selection_alpha(selection, idx);
            if selected == 0.0 {
                continue;
            }
            let px = x as f32 + 0.5;
            let Some(center_sample) = capsule_coverage_sample(
                px,
                py,
                ax,
                ay,
                abx,
                aby,
                inv_len_sq,
                include_start,
                variable_radius,
                start_radius,
                radius_delta,
                feather,
                aa_level,
            ) else {
                continue;
            };
            let mut coverage = center_sample.coverage;
            if coverage <= 0.0 {
                continue;
            }
            if needs_supersampling(center_sample.radius, aa_level) {
                let supersample = supersample_factor(center_sample.radius);
                coverage = supersample_capsule_coverage(
                    px,
                    py,
                    ax,
                    ay,
                    abx,
                    aby,
                    inv_len_sq,
                    include_start,
                    variable_radius,
                    start_radius,
                    radius_delta,
                    feather,
                    aa_level,
                    supersample,
                );
                if coverage <= 0.0 {
                    continue;
                }
            }
            if screentone.enabled {
                let mask = screentone_mask_at(px, py, screentone, aa_level);
                if mask <= 0.0 {
                    continue;
                }
                coverage *= mask;
                if coverage <= 0.0 {
                    continue;
                }
            }
            let dst = pixels[idx];
            let alpha = if coverage >= 0.999 {
                src_a
            } else {
                clamp01(coverage * src_a)
            } * selected;
            if alpha <= 0.0 {
                continue;
            }
            pixels[idx] = if erase != 0 {
                blend_erase(dst, alpha)
            } else {
                blend_paint(dst, src_r, src_g, src_b, alpha)
            };
        }
    }

    1
}
