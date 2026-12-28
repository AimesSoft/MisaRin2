use std::f32::consts::{FRAC_1_SQRT_2, PI};

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::blend::blend_brush_pixel;

#[cfg(not(target_family = "wasm"))]
const PARALLEL_BBOX_PIXEL_THRESHOLD: usize = 8_192;

const EPS: f32 = 1.0e-6;
const SUBPIXEL_RADIUS_LIMIT: f32 = 0.6;
const HALF_PIXEL: f32 = 0.5;
const SUPERSAMPLE_DIAMETER_THRESHOLD: f32 = 10.0;
const SUPERSAMPLE_FINE_DIAMETER: f32 = 1.0;
const MIN_STAMP_SPACING_PX: f32 = 0.25;
const MAX_GENERAL_SUPERSAMPLE_AXIS: u32 = 4;
const MIN_INTEGRATION_SLICES: i32 = 6;
const MAX_INTEGRATION_SLICES: i32 = 20;

#[derive(Clone, Copy)]
struct ScreentoneSettings {
    enabled: bool,
    spacing: f32,
    dot_size: f32,
    rot_sin: f32,
    rot_cos: f32,
    softness: f32,
    shape: u32,
}

impl ScreentoneSettings {
    fn disabled() -> Self {
        Self {
            enabled: false,
            spacing: 10.0,
            dot_size: 0.6,
            rot_sin: 0.0,
            rot_cos: 1.0,
            softness: 0.0,
            shape: 0,
        }
    }
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Selection masks store 8-bit coverage. Callers validate the mask size
/// once before the pixel loops. No selection means full coverage.
#[inline]
fn selection_alpha(selection: Option<&[u8]>, index: usize) -> f32 {
    selection.map_or(1.0, |mask| mask[index] as f32 * (1.0 / 255.0))
}

fn antialias_feather(level: u32) -> f32 {
    match level {
        0 => 0.0,
        1 => 0.7,
        2 => 1.1,
        3 => 1.6,
        4 => 1.9,
        5 => 2.2,
        6 => 2.5,
        7 => 2.8,
        8 => 3.1,
        _ => 3.4,
    }
}

fn antialias_samples_per_axis(level: u32) -> u32 {
    let clamped = level.min(9);
    if clamped <= 3 {
        1u32 << clamped
    } else {
        8 + (clamped - 3) * 2
    }
}

fn screentone_settings_from_params(
    enabled: u8,
    spacing: f32,
    dot_size: f32,
    rotation_deg: f32,
    softness: f32,
    shape: u32,
) -> ScreentoneSettings {
    if enabled == 0 {
        return ScreentoneSettings::disabled();
    }
    let spacing = if spacing.is_finite() { spacing } else { 10.0 }.clamp(2.0, 200.0);
    let dot_size = if dot_size.is_finite() { dot_size } else { 0.6 }.clamp(0.0, 1.0);
    let rotation = if rotation_deg.is_finite() {
        rotation_deg
    } else {
        45.0
    }
    .clamp(-180.0, 180.0);
    let angle = rotation * (PI / 180.0);
    let rot_sin = angle.sin();
    let rot_cos = angle.cos();
    let softness = if softness.is_finite() { softness } else { 0.0 }.clamp(0.0, 1.0);
    ScreentoneSettings {
        enabled: true,
        spacing,
        dot_size,
        rot_sin,
        rot_cos,
        softness,
        shape,
    }
}

fn screentone_mask_at(
    sample_x: f32,
    sample_y: f32,
    settings: ScreentoneSettings,
    antialias_level: u32,
) -> f32 {
    if !settings.enabled {
        return 1.0;
    }
    let spacing = settings.spacing;
    if !spacing.is_finite() || spacing <= 0.0 {
        return 1.0;
    }
    let dot_radius = (spacing * 0.5 * settings.dot_size).max(0.0);
    if dot_radius <= 0.0 {
        return 0.0;
    }
    let rx = sample_x * settings.rot_cos + sample_y * settings.rot_sin;
    let ry = -sample_x * settings.rot_sin + sample_y * settings.rot_cos;
    let cell_x = (rx / spacing).floor();
    let cell_y = (ry / spacing).floor();
    let center_x = (cell_x + 0.5) * spacing;
    let center_y = (cell_y + 0.5) * spacing;
    let dx = rx - center_x;
    let dy = ry - center_y;
    let aa_feather = antialias_feather(antialias_level);
    let edge = (dot_radius * settings.softness).max(aa_feather);
    let dist = match settings.shape {
        2 => {
            let half_side = dot_radius * FRAC_1_SQRT_2;
            let sd = signed_distance_box(dx, dy, half_side);
            dot_radius + sd
        }
        1 | 3 => {
            if dot_radius <= EPS {
                dot_radius
            } else {
                let inv_r = 1.0 / dot_radius;
                let ux = dx * inv_r;
                let uy = dy * inv_r;
                let sd_unit = if settings.shape == 3 {
                    signed_distance_star_unit(ux, uy)
                } else {
                    signed_distance_triangle_unit(ux, uy)
                };
                dot_radius + sd_unit * dot_radius
            }
        }
        _ => (dx * dx + dy * dy).sqrt(),
    };
    let coverage = brush_alpha(dist, dot_radius, settings.softness, antialias_level);
    if edge <= 0.0 {
        return if coverage > 0.0 { 1.0 } else { 0.0 };
    }
    coverage
}

fn needs_supersampling(radius: f32, antialias_level: u32) -> bool {
    if antialias_level == 0 || radius <= 0.0 {
        return false;
    }
    let diameter = radius * 2.0;
    if diameter < SUPERSAMPLE_FINE_DIAMETER {
        return true;
    }
    diameter < SUPERSAMPLE_DIAMETER_THRESHOLD
}

fn supersample_factor(radius: f32) -> i32 {
    let diameter = radius * 2.0;
    if diameter < SUPERSAMPLE_FINE_DIAMETER {
        return 6;
    }
    if diameter < SUPERSAMPLE_DIAMETER_THRESHOLD {
        return 3;
    }
    1
}

fn brush_alpha(dist: f32, radius: f32, softness: f32, aa_level: u32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    let s = clamp01(softness);
    let aa_feather = antialias_feather(aa_level);
    let edge = aa_feather.max(radius * s);
    if edge <= 0.0 {
        return if dist <= radius { 1.0 } else { 0.0 };
    }
    let inner = (radius - edge).max(0.0);
    let outer = radius + edge;
    if dist <= inner {
        return 1.0;
    }
    if dist >= outer {
        return 0.0;
    }
    (outer - dist) / (outer - inner)
}

fn radial_coverage(distance: f32, radius: f32, feather: f32, antialias_level: u32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    if antialias_level == 0 || feather <= 0.0 {
        return if distance <= radius { 1.0 } else { 0.0 };
    }
    let inner = (radius - feather).max(0.0);
    let outer = radius + feather;
    if distance <= inner {
        return 1.0;
    }
    if distance >= outer || outer <= inner {
        return 0.0;
    }
    (outer - distance) / (outer - inner)
}

fn integration_slices_for_radius(radius: f32) -> i32 {
    let scaled =
        (radius * 32.0).clamp(MIN_INTEGRATION_SLICES as f32, MAX_INTEGRATION_SLICES as f32);
    let rounded = scaled.round() as i32;
    rounded.clamp(MIN_INTEGRATION_SLICES, MAX_INTEGRATION_SLICES)
}

fn vertical_intersection_length(sample_x: f32, cx: f32, cy: f32, radius: f32) -> f32 {
    let dx = sample_x - cx;
    let rad_sq = radius * radius;
    let remainder = rad_sq - dx * dx;
    if remainder <= 0.0 {
        return 0.0;
    }
    let chord = remainder.sqrt();
    let low = (-HALF_PIXEL).max(cy - chord);
    let high = HALF_PIXEL.min(cy + chord);
    let span = high - low;
    if span > 0.0 {
        span
    } else {
        0.0
    }
}

fn projected_pixel_coverage(dx: f32, dy: f32, radius: f32) -> f32 {
    let abs_dx = dx.abs();
    let abs_dy = dy.abs();
    if abs_dx >= radius + HALF_PIXEL || abs_dy >= radius + HALF_PIXEL {
        return 0.0;
    }
    if abs_dx + radius <= HALF_PIXEL && abs_dy + radius <= HALF_PIXEL {
        let area = std::f32::consts::PI * radius * radius;
        return if area >= 1.0 { 1.0 } else { area };
    }
    let cx = -dx;
    let cy = -dy;
    let min_x = (-HALF_PIXEL).max(cx - radius);
    let max_x = HALF_PIXEL.min(cx + radius);
    if min_x >= max_x {
        return 0.0;
    }
    let width = max_x - min_x;
    let slices = integration_slices_for_radius(radius);
    let mut area = 0.0;
    for i in 0..slices {
        let start = min_x + width * (i as f32 / slices as f32);
        let end = min_x + width * ((i + 1) as f32 / slices as f32);
        let mid = (start + end) * 0.5;
        let span = vertical_intersection_length(mid, cx, cy, radius);
        if span <= 0.0 {
            continue;
        }
        area += span * (end - start);
    }
    area.clamp(0.0, 1.0)
}

#[inline(always)]
fn circle_geom_sample_alpha(dist: f32, radius: f32, soft: f32) -> f32 {
    if dist >= radius || radius <= EPS {
        return 0.0;
    }
    if soft <= EPS {
        return 1.0;
    }
    let inner = (radius * (1.0 - soft)).max(0.0);
    if dist <= inner {
        return 1.0;
    }
    let span = radius - inner;
    if span <= EPS {
        return 0.0;
    }
    ((radius - dist) / span).clamp(0.0, 1.0)
}

#[inline]
fn supersample_circle_geom_coverage(dx: f32, dy: f32, radius: f32, soft: f32, samples: i32) -> f32 {
    let step = 1.0 / samples as f32;
    let start = -0.5 + step * 0.5;
    let mut accum = 0.0f32;
    for sy in 0..samples {
        let sample_dy = dy + start + sy as f32 * step;
        let dy2 = sample_dy * sample_dy;
        for sx in 0..samples {
            let sample_dx = dx + start + sx as f32 * step;
            let dist = (sample_dx * sample_dx + dy2).sqrt();
            accum += circle_geom_sample_alpha(dist, radius, soft);
        }
    }
    accum / (samples * samples) as f32
}

fn supersample_circle_coverage(
    dx: f32,
    dy: f32,
    radius: f32,
    feather: f32,
    antialias_level: u32,
) -> f32 {
    if antialias_level > 0 && radius <= SUBPIXEL_RADIUS_LIMIT {
        return projected_pixel_coverage(dx, dy, radius);
    }
    let samples = supersample_factor(radius).clamp(1, 6);
    if samples <= 1 {
        let dist = (dx * dx + dy * dy).sqrt();
        return radial_coverage(dist, radius, feather, antialias_level);
    }
    // Keep true geometric disk boundary (never inflate sub-10px tips by +feather)
    // and only apply softness inside the disk radius.
    let soft = if radius > EPS && feather > 0.0 {
        ((feather - 0.7).max(0.0) / radius).clamp(0.0, 0.95)
    } else {
        0.0
    };
    supersample_circle_geom_coverage(dx, dy, radius, soft, samples)
}

fn compute_pixel_coverage(
    dx: f32,
    dy: f32,
    distance: f32,
    radius: f32,
    feather: f32,
    antialias_level: u32,
) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    if needs_supersampling(radius, antialias_level) {
        return supersample_circle_coverage(dx, dy, radius, feather, antialias_level);
    }
    if antialias_level > 0 && radius <= SUBPIXEL_RADIUS_LIMIT {
        return projected_pixel_coverage(dx, dy, radius);
    }
    radial_coverage(distance, radius, feather, antialias_level)
}

fn rotate_to_brush_space(x: f32, y: f32, rot_sin: f32, rot_cos: f32) -> (f32, f32) {
    (x * rot_cos + y * rot_sin, -x * rot_sin + y * rot_cos)
}

#[derive(Clone, Copy)]
struct CustomMaskView<'a> {
    width: u32,
    height: u32,
    data: &'a [u8],
}

fn custom_mask_view_from_params<'a>(
    width: u32,
    height: u32,
    mask_ptr: *const u8,
    mask_len: usize,
) -> Option<CustomMaskView<'a>> {
    if mask_ptr.is_null() || width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|v| v.checked_mul(2));
    let expected = match expected {
        Some(value) => value,
        None => return None,
    };
    if mask_len < expected {
        return None;
    }
    let data = unsafe { std::slice::from_raw_parts(mask_ptr, mask_len) };
    Some(CustomMaskView {
        width,
        height,
        data: &data[..expected],
    })
}

fn custom_mask_alpha(
    rel_x: f32,
    rel_y: f32,
    radius: f32,
    softness: f32,
    mask: &CustomMaskView<'_>,
) -> f32 {
    if radius <= EPS {
        return 0.0;
    }
    if mask.width == 0 || mask.height == 0 {
        return 0.0;
    }
    // Preserve the original tip aspect ratio. `radius` controls the half-size
    // of the longer side, preserving aspect ratio for image tips.
    let mask_w = mask.width as f32;
    let mask_h = mask.height as f32;
    let max_dim = mask_w.max(mask_h).max(1.0);
    let half_w = radius * (mask_w / max_dim);
    let half_h = radius * (mask_h / max_dim);
    if half_w <= EPS || half_h <= EPS {
        return 0.0;
    }
    let u = rel_x / half_w * 0.5 + 0.5;
    let v = rel_y / half_h * 0.5 + 0.5;
    if u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 {
        return 0.0;
    }
    let max_x = (mask.width - 1) as f32;
    let max_y = (mask.height - 1) as f32;
    let fx = u * max_x;
    let fy = v * max_y;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let x1 = (x0 + 1).min(mask.width as i32 - 1);
    let y1 = (y0 + 1).min(mask.height as i32 - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let stride = (mask.width as usize) * 2;
    let inv255 = 1.0f32 / 255.0;
    let t = clamp01(softness);
    let data = mask.data;
    let i00 = (y0 as usize) * stride + (x0 as usize) * 2;
    let i10 = (y0 as usize) * stride + (x1 as usize) * 2;
    let i01 = (y1 as usize) * stride + (x0 as usize) * 2;
    let i11 = (y1 as usize) * stride + (x1 as usize) * 2;

    if t <= EPS {
        let a00 = data[i00] as f32;
        let a10 = data[i10] as f32;
        let a01 = data[i01] as f32;
        let a11 = data[i11] as f32;
        let a0 = a00 + (a10 - a00) * tx;
        let a1 = a01 + (a11 - a01) * tx;
        return (a0 + (a1 - a0) * ty) * inv255;
    }

    let a00 = data[i00] as f32;
    let b00 = data[i00 + 1] as f32;
    let a10 = data[i10] as f32;
    let b10 = data[i10 + 1] as f32;
    let a01 = data[i01] as f32;
    let b01 = data[i01 + 1] as f32;
    let a11 = data[i11] as f32;
    let b11 = data[i11 + 1] as f32;

    let a0 = a00 + (a10 - a00) * tx;
    let b0 = b00 + (b10 - b00) * tx;
    let a1 = a01 + (a11 - a01) * tx;
    let b1 = b01 + (b11 - b01) * tx;
    let sa = a0 + (a1 - a0) * ty;
    let sb = b0 + (b1 - b0) * ty;
    (sa + (sb - sa) * t) * inv255
}

fn tri_vert(i: u32) -> (f32, f32) {
    match i {
        0 => (0.0, -1.0),
        1 => (0.866025404, 0.5),
        _ => (-0.866025404, 0.5),
    }
}

fn star_vert(i: u32) -> (f32, f32) {
    match i {
        0 => (0.0, -1.0),
        1 => (0.224513988, -0.309016994),
        2 => (0.951056516, -0.309016994),
        3 => (0.363271264, 0.118033989),
        4 => (0.587785252, 0.809016994),
        5 => (0.0, 0.381966011),
        6 => (-0.587785252, 0.809016994),
        7 => (-0.363271264, 0.118033989),
        8 => (-0.951056516, -0.309016994),
        _ => (-0.224513988, -0.309016994),
    }
}

fn segment_distance(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let ab_len2 = abx * abx + aby * aby;
    if ab_len2 <= EPS {
        return ((px - ax) * (px - ax) + (py - ay) * (py - ay)).sqrt();
    }
    let t = (apx * abx + apy * aby) / ab_len2;
    let t = t.clamp(0.0, 1.0);
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
}

fn signed_distance_box(px: f32, py: f32, half: f32) -> f32 {
    let dx = px.abs() - half;
    let dy = py.abs() - half;
    let outside = (dx.max(0.0) * dx.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt();
    let inside = dx.max(dy).min(0.0);
    outside + inside
}

fn signed_distance_triangle_unit(px: f32, py: f32) -> f32 {
    let mut min_dist: f32 = 1.0e9;
    let mut inside = false;
    let mut j = 2u32;
    for i in 0..3u32 {
        let (ax, ay) = tri_vert(j);
        let (bx, by) = tri_vert(i);
        min_dist = min_dist.min(segment_distance(px, py, ax, ay, bx, by));
        if (ay > py) != (by > py) {
            let x = ax + (py - ay) * (bx - ax) / (by - ay);
            if px < x {
                inside = !inside;
            }
        }
        j = i;
    }
    if inside {
        -min_dist
    } else {
        min_dist
    }
}

fn signed_distance_star_unit(px: f32, py: f32) -> f32 {
    let mut min_dist: f32 = 1.0e9;
    let mut inside = false;
    let mut j = 9u32;
    for i in 0..10u32 {
        let (ax, ay) = star_vert(j);
        let (bx, by) = star_vert(i);
        min_dist = min_dist.min(segment_distance(px, py, ax, ay, bx, by));
        if (ay > py) != (by > py) {
            let x = ax + (py - ay) * (bx - ax) / (by - ay);
            if px < x {
                inside = !inside;
            }
        }
        j = i;
    }
    if inside {
        -min_dist
    } else {
        min_dist
    }
}

fn shape_distance_to_point(
    sample_x: f32,
    sample_y: f32,
    center_x: f32,
    center_y: f32,
    radius: f32,
    rot_sin: f32,
    rot_cos: f32,
    shape: u32,
) -> f32 {
    let rel_x = sample_x - center_x;
    let rel_y = sample_y - center_y;
    let (rx, ry) = rotate_to_brush_space(rel_x, rel_y, rot_sin, rot_cos);
    match shape {
        0 => (rx * rx + ry * ry).sqrt(), // circle
        2 => {
            if radius <= EPS {
                radius
            } else {
                let half_side = radius * FRAC_1_SQRT_2;
                let sd = signed_distance_box(rx, ry, half_side);
                radius + sd
            }
        }
        1 | 3 => {
            if radius <= EPS {
                return radius;
            }
            let inv_r = 1.0 / radius;
            let ux = rx * inv_r;
            let uy = ry * inv_r;
            let sd_unit = if shape == 3 {
                signed_distance_star_unit(ux, uy)
            } else {
                signed_distance_triangle_unit(ux, uy)
            };
            radius + sd_unit * radius
        }
        _ => (rx * rx + ry * ry).sqrt(),
    }
}

fn unpack_a(argb: u32) -> f32 {
    ((argb >> 24) & 0xff) as f32 / 255.0
}

fn unpack_r(argb: u32) -> f32 {
    ((argb >> 16) & 0xff) as f32 / 255.0
}

fn unpack_g(argb: u32) -> f32 {
    ((argb >> 8) & 0xff) as f32 / 255.0
}

fn unpack_b(argb: u32) -> f32 {
    (argb & 0xff) as f32 / 255.0
}

fn pack_argb(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let aa = (clamp01(a) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let rr = (clamp01(r) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let gg = (clamp01(g) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let bb = (clamp01(b) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    (aa << 24) | (rr << 16) | (gg << 8) | bb
}

#[inline(always)]
fn div_255_round(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

#[inline(always)]
fn blend_paint_u8(dst: u32, sr: u32, sg: u32, sb: u32, sa: u32) -> u32 {
    if sa == 0 {
        return dst;
    }
    let da = (dst >> 24) & 0xff;
    if sa >= 255 || da == 0 {
        return (sa.min(255) << 24) | (sr << 16) | (sg << 8) | sb;
    }
    let inv_sa = 255 - sa;
    if da == 255 {
        let dr = (dst >> 16) & 0xff;
        let dg = (dst >> 8) & 0xff;
        let db = dst & 0xff;
        let r = div_255_round(sr * sa + dr * inv_sa);
        let g = div_255_round(sg * sa + dg * inv_sa);
        let b = div_255_round(sb * sa + db * inv_sa);
        return 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }
    let da_eff = div_255_round(da * inv_sa);
    let out_a = sa + da_eff;
    if out_a == 0 {
        return 0;
    }
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let half = out_a >> 1;
    let r = ((sr * sa + dr * da_eff + half) / out_a).min(255);
    let g = ((sg * sa + dg * da_eff + half) / out_a).min(255);
    let b = ((sb * sa + db * da_eff + half) / out_a).min(255);
    (out_a.min(255) << 24) | (r << 16) | (g << 8) | b
}

#[inline(always)]
fn blend_erase_u8(dst: u32, ea: u32) -> u32 {
    if ea == 0 {
        return dst;
    }
    let da = (dst >> 24) & 0xff;
    if da == 0 {
        return dst;
    }
    if ea >= 255 {
        return 0;
    }
    let out_a = div_255_round(da * (255 - ea));
    if out_a == 0 {
        return 0;
    }
    (out_a << 24) | (dst & 0x00FF_FFFF)
}

fn blend_paint(dst: u32, src_r: f32, src_g: f32, src_b: f32, src_a: f32) -> u32 {
    if src_a <= 0.0 {
        return dst;
    }
    let da = unpack_a(dst);
    let dr = unpack_r(dst);
    let dg = unpack_g(dst);
    let db = unpack_b(dst);
    let out_a = src_a + da * (1.0 - src_a);
    if out_a <= 0.0 {
        return 0;
    }
    let dst_w = da * (1.0 - src_a);
    let out_r = (src_r * src_a + dr * dst_w) / out_a;
    let out_g = (src_g * src_a + dg * dst_w) / out_a;
    let out_b = (src_b * src_a + db * dst_w) / out_a;
    pack_argb(out_a, out_r, out_g, out_b)
}

fn blend_erase(dst: u32, erase_a: f32) -> u32 {
    if erase_a <= 0.0 {
        return dst;
    }
    let da = unpack_a(dst);
    if da <= 0.0 {
        return dst;
    }
    let out_a = da * (1.0 - clamp01(erase_a));
    if out_a <= 0.0 {
        return 0;
    }
    pack_argb(out_a, unpack_r(dst), unpack_g(dst), unpack_b(dst))
}

#[derive(Clone, Copy, Debug)]
struct CapsuleCoverageSample {
    coverage: f32,
    radius: f32,
}

fn capsule_coverage_sample(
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

fn supersample_capsule_coverage(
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

#[cfg(test)]
fn signed_distance_to_polygon(px: f32, py: f32, vertices: &[(f32, f32)]) -> f32 {
    let count = vertices.len();
    if count < 3 {
        return f32::INFINITY;
    }
    let mut min_dist_sq = f32::INFINITY;
    let mut inside = false;
    for i in 0..count {
        let (ax, ay) = vertices[i];
        let (bx, by) = vertices[(i + 1) % count];
        let abx = bx - ax;
        let aby = by - ay;
        let mut proj = 0.0;
        let denom = abx * abx + aby * aby;
        if denom > 0.0 {
            proj = ((px - ax) * abx + (py - ay) * aby) / denom;
            if proj < 0.0 {
                proj = 0.0;
            } else if proj > 1.0 {
                proj = 1.0;
            }
        }
        let closest_x = ax + abx * proj;
        let closest_y = ay + aby * proj;
        let dx = px - closest_x;
        let dy = py - closest_y;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq < min_dist_sq {
            min_dist_sq = dist_sq;
        }
        if (ay > py) != (by > py) {
            let x = ax + (bx - ax) * (py - ay) / (by - ay);
            if px < x {
                inside = !inside;
            }
        }
    }
    let distance = (min_dist_sq.max(0.0)).sqrt();
    if inside {
        -distance
    } else {
        distance
    }
}

#[cfg(test)]
fn polygon_coverage_at_point(px: f32, py: f32, vertices: &[(f32, f32)], feather: f32) -> f32 {
    let signed_distance = signed_distance_to_polygon(px, py, vertices);
    if !signed_distance.is_finite() {
        return 0.0;
    }
    if feather <= 0.0 {
        return if signed_distance <= 0.0 { 1.0 } else { 0.0 };
    }
    if signed_distance <= -feather {
        return 1.0;
    }
    if signed_distance >= feather {
        return 0.0;
    }
    (feather - signed_distance) / (2.0 * feather)
}

fn mix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    h
}

fn brush_random_rotation_radians(center_x: f32, center_y: f32, seed: u32) -> f32 {
    let x = (center_x * 256.0).round() as i32;
    let y = (center_y * 256.0).round() as i32;

    let mut h: u32 = 0;
    h ^= seed;
    h ^= (x as u32).wrapping_mul(0x9e3779b1);
    h ^= (y as u32).wrapping_mul(0x85ebca77);
    h = mix32(h);

    let unit = (h as f64) / 4294967296.0;
    (unit * std::f64::consts::PI * 2.0) as f32
}

fn brush_random_unit(center_x: f32, center_y: f32, seed: u32, salt: u32) -> f32 {
    let x = (center_x * 256.0).round() as i32;
    let y = (center_y * 256.0).round() as i32;

    let mut h: u32 = 0;
    h ^= seed;
    h ^= salt;
    h ^= (x as u32).wrapping_mul(0x9e3779b1);
    h ^= (y as u32).wrapping_mul(0x85ebca77);
    h = mix32(h);

    (h as f64 / 4294967296.0) as f32
}

fn brush_scatter_offset(
    center_x: f32,
    center_y: f32,
    seed: u32,
    radius: f32,
    salt: u32,
) -> (f32, f32) {
    if !radius.is_finite() || radius <= 0.0 {
        return (0.0, 0.0);
    }
    let u = brush_random_unit(center_x, center_y, seed, salt);
    let v = brush_random_unit(center_x, center_y, seed, salt.wrapping_add(1));
    let dist = u.sqrt() * radius;
    let angle = v * std::f32::consts::PI * 2.0;
    (angle.cos() * dist, angle.sin() * dist)
}

fn stroke_stamp_spacing(radius: f32, spacing: f32) -> f32 {
    let mut r = if radius.is_finite() {
        radius.abs()
    } else {
        0.0
    };
    if !r.is_finite() {
        r = 0.0;
    }
    let mut s = if spacing.is_finite() { spacing } else { 0.15 };
    s = s.clamp(0.02, 2.5);
    (r * 2.0 * s).max(MIN_STAMP_SPACING_PX)
}

fn custom_mask_half_extents(radius: f32, mask_width: u32, mask_height: u32) -> (f32, f32) {
    let mut r = if radius.is_finite() {
        radius.abs()
    } else {
        0.0
    };
    if !r.is_finite() || r <= 0.0 {
        r = 0.0;
    }

    let w = mask_width as f32;
    let h = mask_height as f32;
    if w <= 0.0 || h <= 0.0 || r <= 0.0 {
        return (0.0, 0.0);
    }

    let max_dim = w.max(h).max(1.0);
    (r * (w / max_dim), r * (h / max_dim))
}

fn projected_half_extent_along_direction(
    half_w: f32,
    half_h: f32,
    dir_x: f32,
    dir_y: f32,
    rot_sin: f32,
    rot_cos: f32,
) -> f32 {
    if half_w <= EPS || half_h <= EPS {
        return 0.0;
    }

    let len = (dir_x * dir_x + dir_y * dir_y).sqrt();
    if !len.is_finite() || len <= EPS {
        return half_w.min(half_h);
    }

    let ux = dir_x / len;
    let uy = dir_y / len;

    // Convert the movement direction into brush local space.
    let bx = ux * rot_cos + uy * rot_sin;
    let by = -ux * rot_sin + uy * rot_cos;

    let inv_w2 = 1.0 / (half_w * half_w);
    let inv_h2 = 1.0 / (half_h * half_h);
    let denom = bx * bx * inv_w2 + by * by * inv_h2;
    if !denom.is_finite() || denom <= EPS {
        return half_w.min(half_h);
    }

    let extent = 1.0 / denom.sqrt();
    if extent.is_finite() {
        extent
    } else {
        half_w.min(half_h)
    }
}

fn stroke_stamp_spacing_custom_mask(
    radius: f32,
    spacing: f32,
    mask_width: u32,
    mask_height: u32,
    dir_x: f32,
    dir_y: f32,
    rot_sin: f32,
    rot_cos: f32,
    may_random_rotate: bool,
) -> f32 {
    let mut s = if spacing.is_finite() { spacing } else { 0.15 };
    s = s.clamp(0.02, 2.5);

    let (half_w, half_h) = custom_mask_half_extents(radius, mask_width, mask_height);
    if half_w <= EPS || half_h <= EPS {
        return (radius.abs() * 2.0 * s).max(MIN_STAMP_SPACING_PX);
    }

    // If random rotation is enabled, use the most conservative axis so stamps
    // don't separate when orientation jitters.
    let extent = if may_random_rotate {
        half_w.min(half_h)
    } else {
        projected_half_extent_along_direction(half_w, half_h, dir_x, dir_y, rot_sin, rot_cos)
    };

    (extent * 2.0 * s).max(MIN_STAMP_SPACING_PX)
}

#[derive(Clone, Copy, Debug)]
pub struct StampPoint {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub alpha: f32,
    pub rot_sin: f32,
    pub rot_cos: f32,
}

type BrushPoint = StampPoint;

#[derive(Clone, Copy)]
struct CircleStamp {
    x: f32,
    y: f32,
    radius: f32,
    soft: f32,
    /// 0 = analytic (hard-edge or diameter >= 10px),
    /// 1 = analytic subpixel disk-pixel area integral (radius <= 0.6px),
    /// 2 = 6x6 geometric supersampling (0.6px < radius < 1.25px),
    /// 3 = 3x3 geometric supersampling (1.25px <= radius < 5.0px).
    aa_mode: u8,
    inner_sq: f32,
    outer_sq: f32,
    outer: f32,
    inv_span: f32,
    alpha: f32,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
}

impl CircleStamp {
    #[inline]
    fn from_point(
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
    fn coverage_at(&self, dx: f32, dy: f32, dist_sq: f32) -> f32 {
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
fn rasterize_single_circle_row(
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

fn draw_single_circle_stamp(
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
fn circle_row_coverage(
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

fn draw_circle_stamps_multi(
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
fn draw_circle_stamps_multi_ex(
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

#[derive(Clone, Copy)]
struct BoundedPoint<'b> {
    p: BrushPoint,
    alpha: f32,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    masked: Option<PreparedMaskedTip<'b>>,
}

impl BoundedPoint<'_> {
    fn plain_square(&self) -> bool {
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
fn square_coverage<const N: usize>(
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

fn draw_points_sampled<'a>(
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
fn draw_points_sampled_ex<'a>(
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

#[no_mangle]
pub extern "C" fn cpu_brush_draw_stamp(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    center_x: f32,
    center_y: f32,
    radius: f32,
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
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
    snap_to_pixel: u8,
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

    let mut cx = center_x;
    let mut cy = center_y;
    let mut r = radius;
    if snap_to_pixel != 0 {
        cx = cx.floor() + 0.5;
        cy = cy.floor() + 0.5;
        if r.is_finite() {
            r = (r * 2.0).round() * 0.5;
        }
    }
    if !r.is_finite() || r <= 0.0 {
        r = 0.01;
    }
    let _ = smooth_rotation;
    let custom_mask = custom_mask_view_from_params(
        custom_mask_width,
        custom_mask_height,
        custom_mask_ptr,
        custom_mask_len,
    );
    let supports_rotation = brush_shape != 0 || custom_mask.is_some();
    let needs_rotation = random_rotation != 0 && rotation_jitter > 0.0001 && supports_rotation;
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
    let point = BrushPoint {
        x: cx,
        y: cy,
        radius: r,
        alpha: 1.0,
        rot_sin,
        rot_cos,
    };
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
        std::slice::from_ref(&point),
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        erase,
        true,
        selection_ptr,
        selection_len,
        custom_mask,
        screentone,
    )
}

/// Append arc-length-spaced brush stamp points along `(start_x, start_y) -> (end_x, end_y)`
/// while carrying cross-segment phase `residual` so adjacent micro-segments never
/// double-stamp or bead at segment boundaries.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_sample_segment_points_with_residual(
    out: &mut Vec<StampPoint>,
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    start_radius: f32,
    end_radius: f32,
    brush_shape: u32,
    include_start: bool,
    random_rotation: bool,
    smooth_rotation: bool,
    rotation_seed: u32,
    rotation_jitter: f32,
    spacing: f32,
    scatter: f32,
    snap_to_pixel: bool,
    custom_mask_dims: Option<(u32, u32)>,
    residual: &mut f32,
) {
    let mut res = if residual.is_finite() && *residual >= 0.0 {
        *residual
    } else {
        0.0
    };
    let dx = end_x - start_x;
    let dy = end_y - start_y;
    let distance = (dx * dx + dy * dy).sqrt();
    let supports_rotation = brush_shape != 0 || custom_mask_dims.is_some();
    let needs_rotation = random_rotation && rotation_jitter > 0.0001 && supports_rotation;
    let jitter = if rotation_jitter.is_finite() {
        rotation_jitter.clamp(0.0, 1.0)
    } else {
        1.0
    };

    let push_stamp = |out: &mut Vec<StampPoint>,
                      mut sample_x: f32,
                      mut sample_y: f32,
                      mut radius: f32,
                      base_angle: f32,
                      scatter_radius: f32,
                      sample_idx: u32| {
        if scatter_radius > 0.0 {
            let (jx, jy) = brush_scatter_offset(
                sample_x,
                sample_y,
                rotation_seed,
                scatter_radius,
                sample_idx,
            );
            sample_x += jx;
            sample_y += jy;
        }
        if snap_to_pixel {
            sample_x = sample_x.floor() + 0.5;
            sample_y = sample_y.floor() + 0.5;
            if radius.is_finite() {
                radius = (radius * 2.0).round() * 0.5;
            }
        }
        if !radius.is_finite() || radius <= 0.0 {
            radius = 0.01;
        }
        let (rot_sin, rot_cos) = if needs_rotation || smooth_rotation {
            let mut angle = base_angle;
            if needs_rotation {
                angle += brush_random_rotation_radians(sample_x, sample_y, rotation_seed) * jitter;
            }
            (angle.sin(), angle.cos())
        } else {
            (0.0, 1.0)
        };
        out.push(StampPoint {
            x: sample_x,
            y: sample_y,
            radius,
            alpha: 1.0,
            rot_sin,
            rot_cos,
        });
    };

    if !distance.is_finite() || distance <= 0.0001 {
        if include_start {
            let r = if end_radius.is_finite() {
                end_radius
            } else if start_radius.is_finite() {
                start_radius
            } else {
                0.01
            };
            push_stamp(out, end_x, end_y, r, 0.0, 0.0, 0);
            *residual = 0.0;
        } else {
            *residual = res;
        }
        return;
    }

    let base_angle = if smooth_rotation && supports_rotation {
        dy.atan2(dx)
    } else {
        0.0
    };
    let r0 = if start_radius.is_finite() {
        start_radius
    } else if end_radius.is_finite() {
        end_radius
    } else {
        0.01
    };
    let r1 = if end_radius.is_finite() {
        end_radius
    } else {
        r0
    };
    let (base_sin, base_cos) = (base_angle.sin(), base_angle.cos());
    let step_for_radius = |r: f32| -> f32 {
        let rr = r.abs().max(0.01);
        if let Some((mw, mh)) = custom_mask_dims {
            stroke_stamp_spacing_custom_mask(
                rr,
                spacing,
                mw,
                mh,
                dx,
                dy,
                base_sin,
                base_cos,
                needs_rotation,
            )
        } else {
            stroke_stamp_spacing(rr, spacing)
        }
        .max(MIN_STAMP_SPACING_PX)
    };

    let varying_radius = (r1 - r0).abs() > 0.1;
    let init_step = step_for_radius(r0);

    let scatter_factor = if scatter.is_finite() {
        scatter.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut sample_idx = 0u32;
    if include_start {
        let scatter_r0 = r0.abs().max(0.01) * scatter_factor * 2.0;
        push_stamp(out, start_x, start_y, r0, base_angle, scatter_r0, 0);
        res = 0.0;
        sample_idx = 1;
    }

    let mut cursor = (init_step - res).max(0.0);
    if distance < cursor {
        *residual = res + distance;
        return;
    }

    let min_step_est = step_for_radius(r0.abs().min(r1.abs()));
    let est = (((distance - cursor) / min_step_est).floor() as usize)
        .saturating_add(1)
        .min(4096);
    out.reserve(est);

    let mut last_emitted_dist = 0.0f32;
    while cursor <= distance {
        let t = (cursor / distance).clamp(0.0, 1.0);
        let radius = r0 + (r1 - r0) * t;
        let sample_x = if start_x.is_finite() && end_x.is_finite() {
            start_x + dx * t
        } else {
            end_x
        };
        let sample_y = if start_y.is_finite() && end_y.is_finite() {
            start_y + dy * t
        } else {
            end_y
        };
        let scatter_radius = radius.abs().max(0.01) * scatter_factor * 2.0;
        push_stamp(
            out,
            sample_x,
            sample_y,
            radius,
            base_angle,
            scatter_radius,
            sample_idx,
        );
        last_emitted_dist = cursor;
        sample_idx = sample_idx.wrapping_add(1);
        let next_step = if varying_radius {
            let s_cur = step_for_radius(radius);
            let t_mid = ((cursor + s_cur * 0.5) / distance).clamp(0.0, 1.0);
            let r_mid = r0 + (r1 - r0) * t_mid;
            step_for_radius(r_mid)
        } else {
            init_step
        };
        cursor += next_step;
    }

    *residual = (distance - last_emitted_dist).max(0.0);
}

/// Append interpolated brush stamp points along `(start_x, start_y) -> (end_x, end_y)`
/// into a caller-owned reusable `Vec<StampPoint>` so multi-segment curves can rasterize
/// in a single batched pass.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_sample_segment_points(
    out: &mut Vec<StampPoint>,
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    start_radius: f32,
    end_radius: f32,
    brush_shape: u32,
    include_start: bool,
    random_rotation: bool,
    smooth_rotation: bool,
    rotation_seed: u32,
    rotation_jitter: f32,
    spacing: f32,
    scatter: f32,
    snap_to_pixel: bool,
    custom_mask_dims: Option<(u32, u32)>,
) {
    let distance = ((end_x - start_x).powi(2) + (end_y - start_y).powi(2)).sqrt();
    let supports_rotation = brush_shape != 0 || custom_mask_dims.is_some();
    let needs_rotation = random_rotation && rotation_jitter > 0.0001 && supports_rotation;
    if !distance.is_finite() || distance <= 0.0001 {
        if include_start {
            let mut cx = end_x;
            let mut cy = end_y;
            let mut r = if end_radius.is_finite() {
                end_radius
            } else {
                0.01
            };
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
            out.push(StampPoint {
                x: cx,
                y: cy,
                radius: r,
                alpha: 1.0,
                rot_sin,
                rot_cos,
            });
        }
        return;
    }

    let base_angle = if smooth_rotation && supports_rotation {
        (end_y - start_y).atan2(end_x - start_x)
    } else {
        0.0
    };
    let max_radius = start_radius.abs().max(end_radius.abs()).max(0.01);
    let (base_sin, base_cos) = (base_angle.sin(), base_angle.cos());
    let step = if let Some((mw, mh)) = custom_mask_dims {
        stroke_stamp_spacing_custom_mask(
            max_radius,
            spacing,
            mw,
            mh,
            end_x - start_x,
            end_y - start_y,
            base_sin,
            base_cos,
            needs_rotation,
        )
    } else {
        stroke_stamp_spacing(max_radius, spacing)
    };
    let samples = ((distance / step).ceil() as i32).max(1);
    let start_index = if include_start { 0 } else { 1 };
    let scatter_factor = if scatter.is_finite() {
        scatter.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let scatter_radius = max_radius * scatter_factor * 2.0;

    out.reserve((samples - start_index + 1).max(1) as usize);
    for i in start_index..=samples {
        let t = if samples == 0 {
            1.0
        } else {
            i as f32 / samples as f32
        };
        let mut radius = if start_radius.is_finite() && end_radius.is_finite() {
            start_radius + (end_radius - start_radius) * t
        } else if end_radius.is_finite() {
            end_radius
        } else if start_radius.is_finite() {
            start_radius
        } else {
            0.01
        };
        let mut sample_x = if start_x.is_finite() && end_x.is_finite() {
            start_x + (end_x - start_x) * t
        } else {
            end_x
        };
        let mut sample_y = if start_y.is_finite() && end_y.is_finite() {
            start_y + (end_y - start_y) * t
        } else {
            end_y
        };
        let (jx, jy) = if scatter_radius > 0.0 {
            brush_scatter_offset(sample_x, sample_y, rotation_seed, scatter_radius, i as u32)
        } else {
            (0.0, 0.0)
        };
        sample_x += jx;
        sample_y += jy;
        if snap_to_pixel {
            sample_x = sample_x.floor() + 0.5;
            sample_y = sample_y.floor() + 0.5;
            if radius.is_finite() {
                radius = (radius * 2.0).round() * 0.5;
            }
        }
        if !radius.is_finite() || radius <= 0.0 {
            radius = 0.01;
        }
        let (rot_sin, rot_cos) = if needs_rotation || smooth_rotation {
            let mut angle = base_angle;
            if needs_rotation {
                angle += brush_random_rotation_radians(sample_x, sample_y, rotation_seed)
                    * rotation_jitter;
            }
            (angle.sin(), angle.cos())
        } else {
            (0.0, 1.0)
        };
        out.push(StampPoint {
            x: sample_x,
            y: sample_y,
            radius,
            alpha: 1.0,
            rot_sin,
            rot_cos,
        });
    }
}

use crate::brush_math::{
    alpha_darken_wash_alpha, apply_randomness_and_density, update_average_opacity,
    EllipticalTipMask, MaskedBrushBlendMode, PatternTextureMode,
};

/// 双笔尖动态遮罩（Masked Brush）次笔尖参数。
#[derive(Clone, Copy, Debug)]
pub struct MaskedBrushTip<'a> {
    pub shape: u32,
    pub custom_mask: Option<(u32, u32, &'a [u8])>,
    pub size_scale: f32,
    pub hardness: f32,
    pub ratio: f32,
    pub rotation_rad: f32,
    pub rotation_jitter: f32,
    pub scatter: f32,
    pub blend_mode: u32, // 0=Multiply, 1=Subtract, 2=Darken, 3=AlphaDarken
    pub opacity: f32,
}

/// 纸张/图案纹理（Pattern Texture）参数。
#[derive(Clone, Copy, Debug)]
pub struct PatternTexture<'a> {
    pub width: u32,
    pub height: u32,
    pub gray: &'a [u8], // 长度 width * height, 0..=255
    pub scale: f32,
    pub strength: f32,
    pub mode: u32, // 0=Multiply, 1=Subtract, 2=Cutoff
    pub invert: bool,
    pub offset_x: f32,
    pub offset_y: f32,
}

/// 笔刷扩展渲染参数（混合模式、Alpha Lock、Masked Brush、Pattern 纸张纹理、RGBA 彩色笔尖与 `.gih` 多帧笔尖）。
#[derive(Clone, Copy, Debug, Default)]
pub struct BrushRenderExtras<'a> {
    pub blend_mode: u8, // 0..=26
    pub alpha_lock: bool,
    pub masked_brush: Option<MaskedBrushTip<'a>>,
    pub pattern: Option<PatternTexture<'a>>,
    pub rgba_tip: Option<(u32, u32, &'a [u32])>, // 直通 ARGB8888 彩色笔尖 (w, h, pixels)
    pub extra_masks: Option<&'a [(u32, u32, &'a [u8])]>, // .gih 多帧双通道遮罩切片（若非空且 len > 1，则按 frame_selection_mode 选帧）
    pub frame_selection_mode: u32, // 0=Constant, 1=Incremental, 2=Random, 3=Angular, 4=Pressure, 5=Tilt
}

/// Color Smudge 厚涂混色参数。
#[derive(Clone, Copy, Debug)]
pub struct SmudgeBrushParams {
    pub smudge_rate: f32, // 0.0..=1.0，混色/拖色强度
    pub color_rate: f32,  // 0.0..=1.0，前景色颜料占比
    pub dulling: bool,    // false=Smearing(沿笔迹拖色), true=Dulling(取均值保持笔尖轮廓柔和混色)
    pub overlay: bool,    // true=若提供 overlay_backdrop 则从全层合成画面采色
}

impl Default for SmudgeBrushParams {
    fn default() -> Self {
        Self {
            smudge_rate: 0.5,
            color_rate: 0.0,
            dulling: false,
            overlay: false,
        }
    }
}

/// 单笔触内持续携带的 Color Smudge 蘸色状态（跨多批次 `dabs` 延续拖色/混色）。
#[derive(Clone, Debug, Default)]
pub struct SmudgeStrokeState {
    pub width: u32,
    pub height: u32,
    pub buffer: Vec<u32>, // 上一枚 dab 采样并携带的局部像素块（Smearing）
    pub dull_color: u32,  // 上一枚 dab 的平均蘸取色（Dulling）
    pub initialized: bool,
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[inline]
fn select_gih_frame_index(dab_idx: usize, dab: &BrushDab, frame_count: usize, mode: u32) -> usize {
    if frame_count <= 1 {
        return 0;
    }
    match mode {
        0 => 0,                                                         // Constant
        1 => dab_idx % frame_count,                                     // Incremental
        2 => (hash_u32(dab.seed ^ 0xA5A5_1234) as usize) % frame_count, // Random
        3 => {
            // Angular: map atan2(rot_sin, rot_cos) -> [0..frame_count)
            let angle = dab.rot_sin.atan2(dab.rot_cos);
            if !angle.is_finite() {
                0
            } else {
                let norm = angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                ((norm * frame_count as f32).floor() as usize).min(frame_count - 1)
            }
        }
        4 => {
            // Pressure: normalized from dab.opacity
            let t = clamp01(dab.opacity);
            ((t * (frame_count - 1) as f32).round() as usize).min(frame_count - 1)
        }
        5 => {
            // Tilt: normalized from dab.flow
            let t = clamp01(dab.flow);
            ((t * (frame_count - 1) as f32).round() as usize).min(frame_count - 1)
        }
        _ => dab_idx % frame_count,
    }
}

#[derive(Clone, Copy)]
struct RgbaTipView<'a> {
    width: u32,
    height: u32,
    pixels: &'a [u32],
}

impl<'a> RgbaTipView<'a> {
    fn from_tuple(width: u32, height: u32, pixels: &'a [u32]) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let expected = (width as usize).checked_mul(height as usize)?;
        if pixels.len() < expected {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels: &pixels[..expected],
        })
    }

    /// Premultiplied bilinear sampling in brush space; returns `(0xFFRRGGBB, coverage_0_1)`.
    #[inline]
    fn sample(&self, rel_x: f32, rel_y: f32, radius: f32) -> (u32, f32) {
        if radius <= EPS || self.width == 0 || self.height == 0 {
            return (0, 0.0);
        }
        let tip_w = self.width as f32;
        let tip_h = self.height as f32;
        let max_dim = tip_w.max(tip_h).max(1.0);
        let half_w = radius * (tip_w / max_dim);
        let half_h = radius * (tip_h / max_dim);
        if half_w <= EPS || half_h <= EPS {
            return (0, 0.0);
        }
        let u = rel_x / half_w * 0.5 + 0.5;
        let v = rel_y / half_h * 0.5 + 0.5;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return (0, 0.0);
        }
        let fx = u * (self.width - 1) as f32;
        let fy = v * (self.height - 1) as f32;
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.width as usize - 1);
        let y1 = (y0 + 1).min(self.height as usize - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;

        let stride = self.width as usize;
        let p00 = self.pixels[y0 * stride + x0];
        let p10 = self.pixels[y0 * stride + x1];
        let p01 = self.pixels[y1 * stride + x0];
        let p11 = self.pixels[y1 * stride + x1];

        let inv255 = 1.0f32 / 255.0;
        let a00 = ((p00 >> 24) & 0xff) as f32 * inv255;
        let a10 = ((p10 >> 24) & 0xff) as f32 * inv255;
        let a01 = ((p01 >> 24) & 0xff) as f32 * inv255;
        let a11 = ((p11 >> 24) & 0xff) as f32 * inv255;

        let a = (a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11).clamp(0.0, 1.0);
        if a <= EPS {
            return (0, 0.0);
        }

        let r_pre = (((p00 >> 16) & 0xff) as f32) * a00 * w00
            + (((p10 >> 16) & 0xff) as f32) * a10 * w10
            + (((p01 >> 16) & 0xff) as f32) * a01 * w01
            + (((p11 >> 16) & 0xff) as f32) * a11 * w11;
        let g_pre = (((p00 >> 8) & 0xff) as f32) * a00 * w00
            + (((p10 >> 8) & 0xff) as f32) * a10 * w10
            + (((p01 >> 8) & 0xff) as f32) * a01 * w01
            + (((p11 >> 8) & 0xff) as f32) * a11 * w11;
        let b_pre = ((p00 & 0xff) as f32) * a00 * w00
            + ((p10 & 0xff) as f32) * a10 * w10
            + ((p01 & 0xff) as f32) * a01 * w01
            + ((p11 & 0xff) as f32) * a11 * w11;

        let inv_a = 1.0 / a;
        let r = (r_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
        let g = (g_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
        let b = (b_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
        (0xFF00_0000 | (r << 16) | (g << 8) | b, a)
    }
}

/// Premultiplied linear interpolation between two straight ARGB8888 pixels (`t=0` -> `a`, `t=1` -> `b`).
#[inline]
fn lerp_argb_premul(a: u32, b: u32, t: f32) -> u32 {
    let t = clamp01(t);
    if t <= EPS {
        return a;
    }
    if t >= 1.0 - EPS {
        return b;
    }
    let inv_t = 1.0 - t;
    let aa = ((a >> 24) & 0xff) as f32 * (1.0 / 255.0);
    let ba = ((b >> 24) & 0xff) as f32 * (1.0 / 255.0);
    let out_a = (aa * inv_t + ba * t).clamp(0.0, 1.0);
    if out_a <= EPS {
        return 0;
    }
    let wa = aa * inv_t;
    let wb = ba * t;
    let inv_out_a = 1.0 / out_a;
    let ar = ((a >> 16) & 0xff) as f32;
    let ag = ((a >> 8) & 0xff) as f32;
    let ab = (a & 0xff) as f32;
    let br = ((b >> 16) & 0xff) as f32;
    let bg = ((b >> 8) & 0xff) as f32;
    let bb = (b & 0xff) as f32;
    let r = ((ar * wa + br * wb) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = ((ag * wa + bg * wb) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let bl = ((ab * wa + bb * wb) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let a_u8 = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    (a_u8 << 24) | (r << 16) | (g << 8) | bl
}

/// Premultiplied bilinear sample from a straight ARGB8888 buffer at continuous pixel coordinates `(fx, fy)`.
#[inline]
fn sample_argb_bilinear(
    at: impl Fn(usize, usize) -> u32,
    width: u32,
    height: u32,
    fx: f32,
    fy: f32,
) -> u32 {
    if width == 0 || height == 0 {
        return 0;
    }
    let w = width as usize;
    let h = height as usize;
    let fx = fx.clamp(0.0, (width - 1) as f32);
    let fy = fy.clamp(0.0, (height - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    // Resampling a patch at its own pixel centres visits integer coordinates.
    // Premultiplied interpolation also removes hidden RGB at zero alpha.
    let p00 = at(x0, y0);
    if tx == 0.0 && ty == 0.0 {
        return if p00 >> 24 == 0 { 0 } else { p00 };
    }

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let p10 = at(x1, y0);
    let p01 = at(x0, y1);
    let p11 = at(x1, y1);
    if p00 == p10 && p00 == p01 && p00 == p11 {
        return if p00 >> 24 == 0 { 0 } else { p00 };
    }

    let inv255 = 1.0f32 / 255.0;
    let a00 = ((p00 >> 24) & 0xff) as f32 * inv255;
    let a10 = ((p10 >> 24) & 0xff) as f32 * inv255;
    let a01 = ((p01 >> 24) & 0xff) as f32 * inv255;
    let a11 = ((p11 >> 24) & 0xff) as f32 * inv255;

    let out_a = (a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11).clamp(0.0, 1.0);
    if out_a <= EPS {
        return 0;
    }
    let r_pre = (((p00 >> 16) & 0xff) as f32) * a00 * w00
        + (((p10 >> 16) & 0xff) as f32) * a10 * w10
        + (((p01 >> 16) & 0xff) as f32) * a01 * w01
        + (((p11 >> 16) & 0xff) as f32) * a11 * w11;
    let g_pre = (((p00 >> 8) & 0xff) as f32) * a00 * w00
        + (((p10 >> 8) & 0xff) as f32) * a10 * w10
        + (((p01 >> 8) & 0xff) as f32) * a01 * w01
        + (((p11 >> 8) & 0xff) as f32) * a11 * w11;
    let b_pre = ((p00 & 0xff) as f32) * a00 * w00
        + ((p10 & 0xff) as f32) * a10 * w10
        + ((p01 & 0xff) as f32) * a01 * w01
        + ((p11 & 0xff) as f32) * a11 * w11;
    let inv_a = 1.0 / out_a;
    let r = (r_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = (g_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let b = (b_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let a_u8 = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    (a_u8 << 24) | (r << 16) | (g << 8) | b
}

#[inline]
fn sample_patch_uv(width: u32, height: u32, buf: &[u32], u: f32, v: f32) -> u32 {
    if width == 0 || height == 0 {
        return 0;
    }
    let expected = (width as usize).saturating_mul(height as usize);
    if buf.len() < expected {
        return 0;
    }
    let fx = clamp01(u) * (width - 1) as f32;
    let fy = clamp01(v) * (height - 1) as f32;
    sample_argb_bilinear(|x, y| buf[y * width as usize + x], width, height, fx, fy)
}

/// Combine carried smudge pixel (weighted by `w_smudge`) and opaque foreground color
/// (weighted by `w_color`) in premultiplied space. Returns `(0xFFRRGGBB, out_alpha_0_1)`.
#[inline]
fn mix_smudge_and_fg(carried_px: u32, fg_argb: u32, w_smudge: f32, w_color: f32) -> (u32, f32) {
    let ca = ((carried_px >> 24) & 0xff) as f32 * (1.0 / 255.0);
    let a_smudge = w_smudge * ca;
    let out_a = (a_smudge + w_color).clamp(0.0, 1.0);
    if out_a <= EPS {
        return (0, 0.0);
    }
    if w_color <= EPS {
        return (0xFF00_0000 | (carried_px & 0x00FF_FFFF), out_a);
    }
    if a_smudge <= EPS {
        return (0xFF00_0000 | (fg_argb & 0x00FF_FFFF), out_a);
    }
    let inv_out_a = 1.0 / out_a;
    let cr = ((carried_px >> 16) & 0xff) as f32;
    let cg = ((carried_px >> 8) & 0xff) as f32;
    let cb = (carried_px & 0xff) as f32;
    let fgr = ((fg_argb >> 16) & 0xff) as f32;
    let fgg = ((fg_argb >> 8) & 0xff) as f32;
    let fgb = (fg_argb & 0xff) as f32;
    let r = ((cr * a_smudge + fgr * w_color) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = ((cg * a_smudge + fgg * w_color) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let b = ((cb * a_smudge + fgb * w_color) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    (0xFF00_0000 | (r << 16) | (g << 8) | b, out_a)
}

#[derive(Clone, Copy)]
enum MaskedCustomMask<'a> {
    TwoChannel(CustomMaskView<'a>),
    SingleChannel {
        width: u32,
        height: u32,
        data: &'a [u8],
    },
}

impl<'a> MaskedCustomMask<'a> {
    fn from_tuple(width: u32, height: u32, data: &'a [u8]) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let pixels = (width as usize).checked_mul(height as usize)?;
        if let Some(two_ch) = pixels.checked_mul(2) {
            if data.len() >= two_ch {
                return Some(Self::TwoChannel(CustomMaskView {
                    width,
                    height,
                    data: &data[..two_ch],
                }));
            }
        }
        if data.len() >= pixels {
            return Some(Self::SingleChannel {
                width,
                height,
                data: &data[..pixels],
            });
        }
        None
    }

    #[inline]
    fn sample(&self, rel_x: f32, rel_y: f32, radius: f32, softness: f32) -> f32 {
        match *self {
            Self::TwoChannel(ref view) => custom_mask_alpha(rel_x, rel_y, radius, softness, view),
            Self::SingleChannel {
                width,
                height,
                data,
            } => {
                if radius <= EPS || width == 0 || height == 0 {
                    return 0.0;
                }
                let mask_w = width as f32;
                let mask_h = height as f32;
                let max_dim = mask_w.max(mask_h).max(1.0);
                let half_w = radius * (mask_w / max_dim);
                let half_h = radius * (mask_h / max_dim);
                if half_w <= EPS || half_h <= EPS {
                    return 0.0;
                }
                let u = rel_x / half_w * 0.5 + 0.5;
                let v = rel_y / half_h * 0.5 + 0.5;
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    return 0.0;
                }
                let fx = u * (width - 1) as f32;
                let fy = v * (height - 1) as f32;
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(width as usize - 1);
                let y1 = (y0 + 1).min(height as usize - 1);
                let tx = fx - x0 as f32;
                let ty = fy - y0 as f32;
                let stride = width as usize;
                let g00 = data[y0 * stride + x0] as f32;
                let g10 = data[y0 * stride + x1] as f32;
                let g01 = data[y1 * stride + x0] as f32;
                let g11 = data[y1 * stride + x1] as f32;
                let g0 = g00 + (g10 - g00) * tx;
                let g1 = g01 + (g11 - g01) * tx;
                ((g0 + (g1 - g0) * ty) * (1.0 / 255.0)).clamp(0.0, 1.0)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct PreparedMaskedTip<'a> {
    cx: f32,
    cy: f32,
    radius: f32,
    ratio: f32,
    softness: f32,
    shape: u32,
    rot_sin: f32,
    rot_cos: f32,
    circle_mask: Option<EllipticalTipMask>,
    custom_mask: Option<MaskedCustomMask<'a>>,
    mode: MaskedBrushBlendMode,
    opacity: f32,
    aa_level: u32,
}

impl<'a> PreparedMaskedTip<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        tip: &MaskedBrushTip<'a>,
        dab_x: f32,
        dab_y: f32,
        dab_diameter: f32,
        dab_rot_sin: f32,
        dab_rot_cos: f32,
        dab_seed: u32,
        aa_level: u32,
    ) -> Option<Self> {
        let opacity = clamp01(tip.opacity);
        if opacity <= 1e-6 || !tip.size_scale.is_finite() || tip.size_scale <= 0.0 {
            return None;
        }
        let seed = dab_seed ^ 0x9E37_79B9;
        let mask_diameter = (dab_diameter * tip.size_scale).max(1.0);
        let mask_radius = mask_diameter * 0.5;
        let hardness = clamp01(tip.hardness);
        let ratio = if tip.ratio.is_finite() {
            tip.ratio.clamp(0.05, 1.0)
        } else {
            1.0
        };
        let extra_rot = if tip.rotation_rad.is_finite() {
            tip.rotation_rad
        } else {
            0.0
        };
        let base_angle = dab_rot_sin.atan2(dab_rot_cos) + extra_rot;
        let rot_jitter = clamp01(tip.rotation_jitter);
        let jitter_angle = if rot_jitter > 1e-5 {
            brush_random_rotation_radians(dab_x, dab_y, seed) * rot_jitter
        } else {
            0.0
        };
        let total_angle = base_angle + jitter_angle;
        let (rot_sin, rot_cos) = (total_angle.sin(), total_angle.cos());

        let scatter = clamp01(tip.scatter);
        let (sx, sy) = if scatter > 1e-5 {
            brush_scatter_offset(dab_x, dab_y, seed, mask_radius * scatter * 2.0, 0xA5A5_1234)
        } else {
            (0.0, 0.0)
        };
        let custom_mask = tip
            .custom_mask
            .and_then(|(w, h, data)| MaskedCustomMask::from_tuple(w, h, data));
        let circle_mask = if custom_mask.is_none() && tip.shape == 0 {
            Some(EllipticalTipMask::new(
                mask_diameter,
                ratio,
                hardness,
                hardness,
                1.0,
                2,
                aa_level > 0,
            ))
        } else {
            None
        };
        Some(Self {
            cx: dab_x + sx,
            cy: dab_y + sy,
            radius: mask_radius,
            ratio,
            softness: 1.0 - hardness,
            shape: tip.shape,
            rot_sin,
            rot_cos,
            circle_mask,
            custom_mask,
            mode: MaskedBrushBlendMode::from_u32(tip.blend_mode),
            opacity,
            aa_level,
        })
    }

    #[inline(always)]
    fn sample_coverage(&self, px: f32, py: f32) -> f32 {
        let dx = px - self.cx;
        let dy = py - self.cy;
        if let Some(ref cm) = self.custom_mask {
            let (rx, ry) = rotate_to_brush_space(dx, dy, self.rot_sin, self.rot_cos);
            let ry_scaled = if self.ratio > 1e-4 {
                ry / self.ratio
            } else {
                ry
            };
            cm.sample(rx, ry_scaled, self.radius, self.softness)
        } else if let Some(ref circle) = self.circle_mask {
            circle.pixel_coverage(dx, dy, self.rot_sin, self.rot_cos)
        } else {
            let dist = shape_distance_to_point(
                px,
                py,
                self.cx,
                self.cy,
                self.radius,
                self.rot_sin,
                self.rot_cos,
                self.shape,
            );
            brush_alpha(dist, self.radius, self.softness, self.aa_level)
        }
    }

    #[inline(always)]
    fn modulate(&self, cov: f32, px: f32, py: f32) -> f32 {
        if cov <= 0.0 {
            return 0.0;
        }
        let m_cov = self.sample_coverage(px, py).clamp(0.0, 1.0);
        let op = self.opacity;
        let out = match self.mode {
            MaskedBrushBlendMode::Multiply => cov * (1.0 - op + op * m_cov),
            MaskedBrushBlendMode::Subtract => (cov - m_cov * op).max(0.0),
            MaskedBrushBlendMode::Darken => cov + (cov.min(m_cov) - cov) * op,
            MaskedBrushBlendMode::AlphaDarken => cov.min(m_cov * op + (1.0 - op)),
        };
        out.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy)]
struct PreparedPattern<'a> {
    width: usize,
    height: usize,
    width_f: f32,
    height_f: f32,
    gray: &'a [u8],
    inv_scale: f32,
    strength: f32,
    mode: PatternTextureMode,
    invert: bool,
    offset_x: f32,
    offset_y: f32,
}

impl<'a> PreparedPattern<'a> {
    fn new(pat: &PatternTexture<'a>) -> Option<Self> {
        if pat.width == 0 || pat.height == 0 {
            return None;
        }
        let expected = (pat.width as usize).checked_mul(pat.height as usize)?;
        if pat.gray.len() < expected {
            return None;
        }
        let strength = clamp01(pat.strength);
        if strength <= 1e-6 {
            return None;
        }
        let scale = if pat.scale.is_finite() {
            pat.scale.max(0.05)
        } else {
            1.0
        };
        Some(Self {
            width: pat.width as usize,
            height: pat.height as usize,
            width_f: pat.width as f32,
            height_f: pat.height as f32,
            gray: &pat.gray[..expected],
            inv_scale: 1.0 / scale,
            strength,
            mode: PatternTextureMode::from_u32(pat.mode),
            invert: pat.invert,
            offset_x: if pat.offset_x.is_finite() {
                pat.offset_x
            } else {
                0.0
            },
            offset_y: if pat.offset_y.is_finite() {
                pat.offset_y
            } else {
                0.0
            },
        })
    }

    #[inline(always)]
    fn sample_tex(&self, px: f32, py: f32) -> f32 {
        let u = (px + self.offset_x) * self.inv_scale;
        let v = (py + self.offset_y) * self.inv_scale;
        let tu = u.rem_euclid(self.width_f);
        let tv = v.rem_euclid(self.height_f);
        let x0 = (tu.floor() as usize) % self.width;
        let y0 = (tv.floor() as usize) % self.height;
        let x1 = (x0 + 1) % self.width;
        let y1 = (y0 + 1) % self.height;
        let fx = tu - tu.floor();
        let fy = tv - tv.floor();
        let g00 = self.gray[y0 * self.width + x0] as f32;
        let g10 = self.gray[y0 * self.width + x1] as f32;
        let g01 = self.gray[y1 * self.width + x0] as f32;
        let g11 = self.gray[y1 * self.width + x1] as f32;
        let g0 = g00 + (g10 - g00) * fx;
        let g1 = g01 + (g11 - g01) * fx;
        let mut tex = ((g0 + (g1 - g0) * fy) * (1.0 / 255.0)).clamp(0.0, 1.0);
        if self.invert {
            tex = 1.0 - tex;
        }
        tex
    }

    #[inline(always)]
    fn modulate(&self, cov: f32, px: f32, py: f32) -> f32 {
        if cov <= 0.0 {
            return 0.0;
        }
        let tex = self.sample_tex(px, py);
        let s = self.strength;
        let out = match self.mode {
            PatternTextureMode::Multiply => cov * (1.0 - s + s * tex),
            PatternTextureMode::Subtract => (cov - (1.0 - tex) * s).max(0.0),
            PatternTextureMode::Cutoff => {
                let threshold = (1.0 - cov * 0.85) * s;
                let feather = (1.0 - threshold).min(1.0 - s * 0.85).max(0.05);
                let ramp = ((tex - threshold) / feather).clamp(0.0, 1.0);
                let smooth = ramp * ramp * (3.0 - 2.0 * ramp);
                let target = cov * smooth;
                cov + (target - cov) * s
            }
        };
        out.clamp(0.0, 1.0)
    }
}

#[inline(always)]
fn composite_brush_pixel(
    dst: u32,
    color_argb: u32,
    alpha_0_1: f32,
    erase: bool,
    blend_mode: u8,
    alpha_lock: bool,
    pixel_index: usize,
) -> u32 {
    if erase {
        if alpha_lock {
            return dst;
        }
        let ea = (alpha_0_1.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        blend_erase_u8(dst, ea)
    } else if blend_mode == 0 && !alpha_lock {
        let sa = (alpha_0_1.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        let sr = (color_argb >> 16) & 0xff;
        let sg = (color_argb >> 8) & 0xff;
        let sb = color_argb & 0xff;
        blend_paint_u8(dst, sr, sg, sb, sa)
    } else {
        blend_brush_pixel(
            dst,
            color_argb,
            alpha_0_1,
            blend_mode,
            pixel_index,
            alpha_lock,
        )
    }
}

#[inline(always)]
fn lerp_rgb_keep_target_alpha(cur: u32, target: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 - 1e-4 || ((cur >> 24) & 0xff) == 0 {
        return target;
    }
    let w = (t * 255.0 + 0.5) as u32;
    if w == 0 {
        return (target & 0xFF00_0000) | (cur & 0x00FF_FFFF);
    }
    if w >= 255 {
        return target;
    }
    let inv = 255 - w;
    let cr = (cur >> 16) & 0xff;
    let cg = (cur >> 8) & 0xff;
    let cb = cur & 0xff;
    let tr = (target >> 16) & 0xff;
    let tg = (target >> 8) & 0xff;
    let tb = target & 0xff;
    let r = div_255_round(tr * w + cr * inv);
    let g = div_255_round(tg * w + cg * inv);
    let b = div_255_round(tb * w + cb * inv);
    (target & 0xFF00_0000) | (r << 16) | (g << 8) | b
}

/// Single evaluated brush dab ready for elliptical / custom-tip rasterization.
#[derive(Clone, Copy, Debug)]
pub struct BrushDab {
    pub x: f32,
    pub y: f32,
    pub diameter: f32,
    pub ratio: f32,
    pub hfade: f32,
    pub vfade: f32,
    pub softness: f32,
    pub spikes: u32,
    pub opacity: f32,
    pub flow: f32,
    pub rot_sin: f32,
    pub rot_cos: f32,
    pub density: f32,
    pub randomness: f32,
    pub seed: u32,
}

impl BrushDab {
    #[inline]
    pub fn simple_circle(x: f32, y: f32, diameter: f32) -> Self {
        Self {
            x,
            y,
            diameter,
            ratio: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            softness: 1.0,
            spikes: 2,
            opacity: 1.0,
            flow: 1.0,
            rot_sin: 0.0,
            rot_cos: 1.0,
            density: 1.0,
            randomness: 0.0,
            seed: 0,
        }
    }
}

/// 16-bit internal temporary stroke-layer backing for Wash compositing mode.
/// Stores per-pixel 16-bit (`0..=65535`) temporary stroke alpha plus the running
/// `average_opacity` state across incremental dabs.
pub trait BrushWashTileStore {
    fn tile_size(&self) -> u32;
    fn average_opacity_mut(&mut self) -> &mut f32;
    /// Return `(before_row_argb, temp_stroke_alpha_u16_row)` for tile `(tx, ty)` at local row `ly`.
    fn tile_row_alpha16_mut(&mut self, tx: u32, ty: u32, ly: usize)
        -> Option<(&[u32], &mut [u16])>;
}

/// Lightweight single-buffer `BrushWashTileStore` for one-shot rendering (e.g. brush previews
/// or callers without an active `StrokeTileRecorder`).
pub struct FlatBrushWashStore {
    width: usize,
    height: usize,
    before: Vec<u32>,
    alpha16: Vec<u16>,
    average_opacity: f32,
}

impl FlatBrushWashStore {
    pub fn from_pixels(pixels: &[u32], width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        let mut before = vec![0u32; len];
        let copy_len = len.min(pixels.len());
        before[..copy_len].copy_from_slice(&pixels[..copy_len]);
        Self {
            width: width as usize,
            height: height as usize,
            before,
            alpha16: vec![0u16; len],
            average_opacity: 0.0,
        }
    }
}

impl BrushWashTileStore for FlatBrushWashStore {
    #[inline]
    fn tile_size(&self) -> u32 {
        self.width.max(self.height).max(1) as u32
    }

    #[inline]
    fn average_opacity_mut(&mut self) -> &mut f32 {
        &mut self.average_opacity
    }

    #[inline]
    fn tile_row_alpha16_mut(
        &mut self,
        tx: u32,
        ty: u32,
        ly: usize,
    ) -> Option<(&[u32], &mut [u16])> {
        if tx != 0 || ty != 0 || ly >= self.height {
            return None;
        }
        let off = ly * self.width;
        Some((
            &self.before[off..off + self.width],
            &mut self.alpha16[off..off + self.width],
        ))
    }
}

/// Per-dab supersampling axis count for non-`EllipticalTipMask` shapes (custom SVG/PNG masks,
/// analytical polygons, and screentone). Uses subpixel thresholds (`< 1px => 6x6`,
/// `< 10px => 3x3`) so thin/light-pressure strokes never collapse into binary dashed dots.
#[inline]
fn general_samples_for_dab(
    dab: &BrushDab,
    has_custom_mask: bool,
    use_screentone: bool,
    aa_level: u32,
) -> u32 {
    if aa_level == 0 {
        return 1;
    }
    let eff_w = dab.diameter.abs();
    let eff_h = eff_w * dab.ratio.clamp(0.01, 1.0);
    if has_custom_mask && !use_screentone {
        if eff_w < 1.0 || eff_h < 1.0 {
            6
        } else if eff_w < 10.0 || eff_h < 10.0 {
            3
        } else if eff_w < 32.0 || eff_h < 32.0 {
            2
        } else {
            1
        }
    } else {
        let base = antialias_samples_per_axis(aa_level).min(MAX_GENERAL_SUPERSAMPLE_AXIS);
        if eff_w < 1.0 || eff_h < 1.0 {
            base.max(6)
        } else if eff_w < 10.0 || eff_h < 10.0 {
            base.max(3)
        } else {
            base
        }
    }
}

// Unrotated ellipses have zero coverage outside their actual radii.
// Pixel x covers [x,x+1]; even the finest 6×6 sample grid is inset by
// 1/12 px. Keep a margin for rounding and use the original generous
// bounds for degenerate transforms, masks and large coordinates.
#[inline]
fn dab_bounds(
    dab: &BrushDab,
    ellipse: bool,
    bound: f32,
    width: i32,
    height: i32,
) -> (i32, i32, i32, i32) {
    if ellipse
        && dab.spikes <= 2
        && dab.rot_sin == 0.0
        && dab.rot_cos == 1.0
        && (0.0..=1.0).contains(&dab.ratio)
        && dab.diameter * dab.ratio > 1e-6
        && dab.diameter <= 65536.0
        && dab.x.abs().max(dab.y.abs()) <= 65536.0
    {
        let rx = dab.diameter * 0.5 + 0.0625;
        let ry = dab.diameter * dab.ratio * 0.5 + 0.0625;
        return (
            (dab.x - rx).floor().max(0.0) as i32,
            (dab.x + rx).floor().min((width - 1) as f32) as i32,
            (dab.y - ry).floor().max(0.0) as i32,
            (dab.y + ry).floor().min((height - 1) as f32) as i32,
        );
    }
    (
        (dab.x - bound).floor().max(0.0) as i32,
        (dab.x + bound).ceil().min((width - 1) as f32) as i32,
        (dab.y - bound).floor().max(0.0) as i32,
        (dab.y + bound).ceil().min((height - 1) as f32) as i32,
    )
}

/// Rasterize brush dabs in 16-bit Wash mode (smooth or hard alpha-darken cap).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_wash(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    creamy_alpha_darken: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    wash: &mut dyn BrushWashTileStore,
) -> bool {
    cpu_brush_draw_dabs_wash_ex(
        pixels,
        width,
        height,
        dabs,
        color_argb,
        stroke_opacity,
        brush_shape,
        antialias_level,
        erase,
        creamy_alpha_darken,
        custom_mask,
        selection,
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
        None,
        &BrushRenderExtras::default(),
        wash,
    )
}

/// A regular paint layer or the rows of a layer being detached from a snapshot.
/// Keep absolute canvas coordinates for brushes, masks, texture and wash tiles.
pub enum BrushTarget<'a> {
    Direct(&'a mut [u32]),
    /// An initially transparent stroke. Allocate only rows actually touched by ink.
    TransparentRows(&'a mut [Vec<u32>]),
    Rows {
        source: &'a [u32],
        rows: &'a mut [Vec<u32>],
    },
}

impl<'a, T: AsMut<[u32]> + ?Sized> From<&'a mut T> for BrushTarget<'a> {
    fn from(pixels: &'a mut T) -> Self {
        Self::Direct(pixels.as_mut())
    }
}

impl BrushTarget<'_> {
    /// Keep row coordinates and per-stripe scratch identical for every tip.
    /// Overlays only exist during the first few dabs on a shared buffer.
    #[inline]
    fn for_rows(
        mut self,
        width: usize,
        y0: usize,
        y1: usize,
        _bounds_width: usize,
        paint: impl Fn(usize, &mut [u32], &mut Vec<usize>) + Sync,
    ) {
        #[cfg(not(target_family = "wasm"))]
        if y1 - y0 >= 16 && _bounds_width.saturating_mul(y1 - y0) > PARALLEL_BBOX_PIXEL_THRESHOLD {
            const STRIPE: usize = 8;
            match &mut self {
                Self::Direct(pixels) => pixels[y0 * width..y1 * width]
                    .par_chunks_mut(STRIPE * width)
                    .enumerate()
                    .for_each(|(i, stripe)| {
                        let mut scratch = Vec::new();
                        for (dy, row) in stripe.chunks_exact_mut(width).enumerate() {
                            paint(y0 + i * STRIPE + dy, row, &mut scratch);
                        }
                    }),
                // A live preview on a snapshot owns disjoint writable rows.
                // Use the same stripe boundaries and stamp order as direct ink.
                Self::Rows { source, rows } => rows[y0..y1]
                    .par_chunks_mut(STRIPE)
                    .enumerate()
                    .for_each(|(i, stripe)| {
                        let mut scratch = Vec::new();
                        for (dy, row) in stripe.iter_mut().enumerate() {
                            let y = y0 + i * STRIPE + dy;
                            let original = &source[y * width..(y + 1) * width];
                            paint(y, Self::writable_row(row, original), &mut scratch);
                        }
                    }),
                Self::TransparentRows(rows) => rows[y0..y1]
                    .par_chunks_mut(STRIPE)
                    .enumerate()
                    .for_each(|(i, stripe)| {
                        let mut scratch = Vec::new();
                        for (dy, row) in stripe.iter_mut().enumerate() {
                            row.resize(width, 0);
                            paint(y0 + i * STRIPE + dy, row, &mut scratch);
                        }
                    }),
            }
            return;
        }
        let mut scratch = Vec::new();
        for y in y0..y1 {
            paint(y, self.row(y, width), &mut scratch);
        }
    }

    pub fn fits(&self, count: usize, height: u32) -> bool {
        match self {
            Self::Direct(pixels) => pixels.len() >= count,
            Self::TransparentRows(rows) => rows.len() >= height as usize,
            Self::Rows { source, rows } => source.len() >= count && rows.len() >= height as usize,
        }
    }

    #[inline]
    fn pixel(&self, x: usize, y: usize, width: usize) -> u32 {
        match self {
            Self::Direct(pixels) => pixels[y * width + x],
            Self::TransparentRows(rows) => rows[y].get(x).copied().unwrap_or(0),
            Self::Rows { source, rows } if rows[y].is_empty() => source[y * width + x],
            Self::Rows { rows, .. } => rows[y][x],
        }
    }

    #[inline]
    fn writable_row<'b>(row: &'b mut Vec<u32>, original: &[u32]) -> &'b mut [u32] {
        if row.len() != original.len() {
            row.clear();
            row.extend_from_slice(original);
        }
        row
    }

    #[inline]
    pub fn row(&mut self, y: usize, width: usize) -> &mut [u32] {
        let range = y * width..(y + 1) * width;
        match self {
            Self::Direct(pixels) => &mut pixels[range],
            Self::TransparentRows(rows) => {
                rows[y].resize(width, 0);
                &mut rows[y]
            }
            Self::Rows { source, rows } => Self::writable_row(&mut rows[y], &source[range]),
        }
    }
}

/// Rasterize brush dabs in 16-bit Wash mode with optional per-dab colors (HSV jitter),
/// 27 blend modes, Alpha Lock, Masked Brush dual tip, and Pattern paper texture.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_wash_ex<'a>(
    pixels: impl Into<BrushTarget<'a>>,
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    creamy_alpha_darken: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    dab_colors: Option<&[u32]>,
    extras: &BrushRenderExtras<'_>,
    wash: &mut dyn BrushWashTileStore,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut pixels = pixels.into();
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let color_a = if erase { 1.0 } else { unpack_a(color_argb) };
    let final_stroke_opacity = (color_a * stroke_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if final_stroke_opacity <= 0.0 {
        return true;
    }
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
    let aa_edges = aa_level > 0;
    let use_screentone = screentone.enabled;
    let rgba_tip_view = if !erase {
        extras
            .rgba_tip
            .and_then(|(tw, th, tpx)| RgbaTipView::from_tuple(tw, th, tpx))
    } else {
        None
    };
    let extra_frames = extras.extra_masks.filter(|f| f.len() > 1);
    let has_any_custom_tip =
        rgba_tip_view.is_some() || extra_frames.is_some() || custom_mask_view.is_some();
    let is_elliptical_tip = brush_shape == 0 && !has_any_custom_tip && !use_screentone;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;
    let fast_blend = blend_mode == 0 && !alpha_lock;
    let has_per_dab_color = !erase && (dab_colors.is_some() || rgba_tip_view.is_some());

    let tile_size = wash.tile_size().max(1);
    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for (dab_idx, dab) in dabs.iter().enumerate() {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let dab_op = dab.opacity.clamp(0.0, 1.0);
        let dab_flow = dab.flow.clamp(0.0, 1.0);
        if dab_op <= 0.0 || dab_flow <= 0.0 {
            continue;
        }
        let dab_color = dab_colors
            .and_then(|cols| cols.get(dab_idx).copied())
            .unwrap_or(color_argb);
        let sr = (dab_color >> 16) & 0xff;
        let sg = (dab_color >> 8) & 0xff;
        let sb = dab_color & 0xff;

        let dab_custom_mask: Option<MaskedCustomMask<'_>> = if rgba_tip_view.is_some() {
            None
        } else {
            extra_frames
                .and_then(|frames| {
                    let fidx = select_gih_frame_index(
                        dab_idx,
                        dab,
                        frames.len(),
                        extras.frame_selection_mode,
                    );
                    let (fw, fh, fdata) = frames[fidx];
                    MaskedCustomMask::from_tuple(fw, fh, fdata)
                })
                .or_else(|| custom_mask_view.map(MaskedCustomMask::TwoChannel))
        };

        let avg_op = {
            let avg = wash.average_opacity_mut();
            *avg = update_average_opacity(*avg, dab_op);
            *avg
        };
        let radius = dab.diameter * 0.5;
        let bound = if is_elliptical_tip || rgba_tip_view.is_some() || dab_custom_mask.is_some() {
            radius + 2.0
        } else {
            let soft = (1.0 - dab.hfade.min(dab.vfade)).clamp(0.0, 1.0);
            radius + antialias_feather(aa_level).max(radius * soft) + 2.0
        };
        let (min_x, max_x, min_y, max_y) = dab_bounds(dab, is_elliptical_tip, bound, w_i32, h_i32);
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let circle_mask = if is_elliptical_tip {
            Some(EllipticalTipMask::new(
                dab.diameter,
                dab.ratio,
                dab.hfade,
                dab.vfade,
                dab.softness,
                dab.spikes,
                aa_edges,
            ))
        } else {
            None
        };
        let masked_tip = extras.masked_brush.as_ref().and_then(|tip| {
            PreparedMaskedTip::new(
                tip,
                dab.x,
                dab.y,
                dab.diameter,
                dab.rot_sin,
                dab.rot_cos,
                dab.seed,
                aa_level,
            )
        });
        let general_samples = if is_elliptical_tip {
            1u32
        } else {
            general_samples_for_dab(dab, dab_custom_mask.is_some(), use_screentone, aa_level)
        };
        let inv_gen_samples = 1.0 / (general_samples as f32);
        let total_gen_samples = (general_samples * general_samples) as f32;
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let max_reachable_a = if creamy_alpha_darken {
            dab_op.max(avg_op)
        } else {
            1.0
        };
        let max_reachable_u16 = (max_reachable_a * 65535.0 + 0.5) as u16;
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        let plain_tip = circle_mask.as_ref().filter(|_| {
            fast_blend
                && !has_per_dab_color
                && !has_rand_or_density
                && selection.is_none()
                && masked_tip.is_none()
                && pattern_ref.is_none()
        });
        let update_alpha = |alpha: &mut u16, cov: f32, per_dab_color: bool| {
            let old_a16 = *alpha;
            let dst_a = (old_a16 as f32) * (1.0 / 65535.0);
            let new_a =
                alpha_darken_wash_alpha(dst_a, cov, dab_op, dab_flow, avg_op, creamy_alpha_darken);
            let new_a16 = (new_a * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16;
            if !per_dab_color && new_a16 == old_a16 {
                return 0.0;
            }
            *alpha = new_a16;
            (new_a * final_stroke_opacity).clamp(0.0, 1.0)
        };
        let paint = |dst: &mut u32, pre: u32, paint_a_f: f32| {
            let paint_a = (paint_a_f * 255.0 + 0.5) as u32;
            if paint_a == 0 {
                return;
            }
            *dst = if erase {
                blend_erase_u8(pre, paint_a)
            } else {
                blend_paint_u8(pre, sr, sg, sb, paint_a)
            };
        };

        for y in (min_y as usize)..=(max_y as usize) {
            let py = (y as f32) + 0.5;
            let dy = py - dab.y;
            let row_offset = y * w_usize;
            let row_px = pixels.row(y, w_usize);
            let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);

            let ty = (y as u32) / tile_size;
            let ly = ((y as u32) - ty * tile_size) as usize;
            let tx_start = (min_x as u32) / tile_size;
            let tx_end = (max_x as u32) / tile_size;

            for tx in tx_start..=tx_end {
                let Some((before_row, alpha16_row)) = wash.tile_row_alpha16_mut(tx, ty, ly) else {
                    continue;
                };
                let tile_x0 = (tx * tile_size) as i32;
                let span_x0 = min_x.max(tile_x0);
                let span_x1 = max_x.min(tile_x0 + before_row.len() as i32 - 1);
                // Plain ellipse spans can skip the per-pixel texture, selection
                // and blend mode dispatch. Both loops use the same wash math.
                if let Some(mask) = plain_tip {
                    for x in span_x0..=span_x1 {
                        let lx = (x - tile_x0) as usize;
                        let alpha = &mut alpha16_row[lx];
                        if creamy_alpha_darken
                            && *alpha >= max_reachable_u16
                            && max_reachable_u16 > 0
                        {
                            continue;
                        }
                        let dx = x as f32 + 0.5 - dab.x;
                        let cov = mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos);
                        if cov > 0.0 {
                            let a = update_alpha(alpha, cov, false);
                            paint(&mut row_px[x as usize], before_row[lx], a);
                        }
                    }
                    continue;
                }
                for x in span_x0..=span_x1 {
                    let xi = x as usize;
                    let selected = selection_alpha(row_sel, xi);
                    if selected == 0.0 {
                        continue;
                    }
                    let lx = (x - tile_x0) as usize;
                    let old_a16 = alpha16_row[lx];
                    if !has_per_dab_color
                        && creamy_alpha_darken
                        && old_a16 >= max_reachable_u16
                        && max_reachable_u16 > 0
                    {
                        continue;
                    }
                    let px = (x as f32) + 0.5;
                    let dx = px - dab.x;

                    let (px_color, mut cov) = if let Some(ref tip) = rgba_tip_view {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        let (tip_rgb, mut c) = tip.sample(rx, ry_scaled, radius);
                        if use_screentone && c > 0.0 {
                            c *= screentone_mask_at(px, py, screentone, aa_level);
                        }
                        (tip_rgb, c)
                    } else if let Some(ref mask) = circle_mask {
                        (
                            dab_color,
                            mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                        )
                    } else if general_samples == 1 {
                        let c = if let Some(ref cm) = dab_custom_mask {
                            let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                            let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                            cm.sample(rx, ry_scaled, radius, soft_legacy)
                        } else {
                            let dist = shape_distance_to_point(
                                px,
                                py,
                                dab.x,
                                dab.y,
                                radius,
                                dab.rot_sin,
                                dab.rot_cos,
                                brush_shape,
                            );
                            brush_alpha(dist, radius, soft_legacy, aa_level)
                        };
                        let c = if use_screentone {
                            c * screentone_mask_at(px, py, screentone, aa_level)
                        } else {
                            c
                        };
                        (dab_color, c)
                    } else {
                        let mut acc = 0.0f32;
                        for sy in 0..general_samples {
                            let oy = (sy as f32 + 0.5) * inv_gen_samples - 0.5;
                            let sample_y = py + oy;
                            for sx in 0..general_samples {
                                let ox = (sx as f32 + 0.5) * inv_gen_samples - 0.5;
                                let sample_x = px + ox;
                                let mut c = if let Some(ref cm) = dab_custom_mask {
                                    let (rx, ry) = rotate_to_brush_space(
                                        sample_x - dab.x,
                                        sample_y - dab.y,
                                        dab.rot_sin,
                                        dab.rot_cos,
                                    );
                                    let ry_scaled =
                                        if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                    cm.sample(rx, ry_scaled, radius, soft_legacy)
                                } else {
                                    let dist = shape_distance_to_point(
                                        sample_x,
                                        sample_y,
                                        dab.x,
                                        dab.y,
                                        radius,
                                        dab.rot_sin,
                                        dab.rot_cos,
                                        brush_shape,
                                    );
                                    brush_alpha(dist, radius, soft_legacy, aa_level)
                                };
                                if use_screentone {
                                    c *= screentone_mask_at(
                                        sample_x, sample_y, screentone, aa_level,
                                    );
                                }
                                acc += c;
                            }
                        }
                        (dab_color, (acc / total_gen_samples).clamp(0.0, 1.0))
                    };

                    if cov <= 0.0 {
                        continue;
                    }
                    if let Some(ref mt) = masked_tip {
                        cov = mt.modulate(cov, px, py);
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    if let Some(pat) = pattern_ref {
                        cov = pat.modulate(cov, px, py);
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    if has_rand_or_density {
                        cov = apply_randomness_and_density(
                            cov,
                            dab.randomness,
                            dab.density,
                            x as u32,
                            y as u32,
                            dab.seed,
                        );
                        if cov <= 0.0 {
                            continue;
                        }
                    }

                    // Apply the selection after wash accumulation so repeated
                    // dabs cannot build past the edge's fractional coverage.
                    let paint_a_f =
                        update_alpha(&mut alpha16_row[lx], cov, has_per_dab_color) * selected;
                    if paint_a_f <= 0.0 {
                        continue;
                    }
                    let pre = before_row[lx];
                    if has_per_dab_color {
                        let target = composite_brush_pixel(
                            pre,
                            px_color,
                            paint_a_f,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                        row_px[xi] = if old_a16 == 0 {
                            target
                        } else {
                            let mix_t = (cov * dab_flow).clamp(0.0, 1.0);
                            lerp_rgb_keep_target_alpha(row_px[xi], target, mix_t)
                        };
                    } else if fast_blend {
                        paint(&mut row_px[xi], pre, paint_a_f);
                    } else {
                        row_px[xi] = composite_brush_pixel(
                            pre,
                            px_color,
                            paint_a_f,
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

    true
}

/// Rasterize brush dabs in BuildUp mode (each dab composites directly onto destination).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_buildup(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
) -> bool {
    cpu_brush_draw_dabs_buildup_ex(
        pixels,
        width,
        height,
        dabs,
        color_argb,
        stroke_opacity,
        brush_shape,
        antialias_level,
        erase,
        custom_mask,
        selection,
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
        None,
        &BrushRenderExtras::default(),
    )
}

/// Rasterize brush dabs in BuildUp mode with optional per-dab colors (HSV jitter),
/// 27 blend modes, Alpha Lock, Masked Brush dual tip, and Pattern paper texture.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_buildup_ex<'a>(
    pixels: impl Into<BrushTarget<'a>>,
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    dab_colors: Option<&[u32]>,
    extras: &BrushRenderExtras<'_>,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut pixels = pixels.into();
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let color_a = if erase { 1.0 } else { unpack_a(color_argb) };
    let final_stroke_opacity = (color_a * stroke_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if final_stroke_opacity <= 0.0 {
        return true;
    }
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
    let aa_edges = aa_level > 0;
    let use_screentone = screentone.enabled;
    let rgba_tip_view = if !erase {
        extras
            .rgba_tip
            .and_then(|(tw, th, tpx)| RgbaTipView::from_tuple(tw, th, tpx))
    } else {
        None
    };
    let extra_frames = extras.extra_masks.filter(|f| f.len() > 1);
    let has_any_custom_tip =
        rgba_tip_view.is_some() || extra_frames.is_some() || custom_mask_view.is_some();
    let is_elliptical_tip = brush_shape == 0 && !has_any_custom_tip && !use_screentone;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;
    let fast_blend = blend_mode == 0 && !alpha_lock;

    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for (dab_idx, dab) in dabs.iter().enumerate() {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let dab_alpha =
            (dab.opacity.clamp(0.0, 1.0) * dab.flow.clamp(0.0, 1.0) * final_stroke_opacity)
                .clamp(0.0, 1.0);
        if dab_alpha <= 0.0 {
            continue;
        }
        let dab_color = dab_colors
            .and_then(|cols| cols.get(dab_idx).copied())
            .unwrap_or(color_argb);

        let dab_custom_mask: Option<MaskedCustomMask<'_>> = if rgba_tip_view.is_some() {
            None
        } else {
            extra_frames
                .and_then(|frames| {
                    let fidx = select_gih_frame_index(
                        dab_idx,
                        dab,
                        frames.len(),
                        extras.frame_selection_mode,
                    );
                    let (fw, fh, fdata) = frames[fidx];
                    MaskedCustomMask::from_tuple(fw, fh, fdata)
                })
                .or_else(|| custom_mask_view.map(MaskedCustomMask::TwoChannel))
        };

        let radius = dab.diameter * 0.5;
        let bound = radius + 2.5;
        let (min_x, max_x, min_y, max_y) = dab_bounds(dab, is_elliptical_tip, bound, w_i32, h_i32);
        if min_x > max_x || min_y > max_y {
            continue;
        }
        let circle_mask = if is_elliptical_tip {
            Some(EllipticalTipMask::new(
                dab.diameter,
                dab.ratio,
                dab.hfade,
                dab.vfade,
                dab.softness,
                dab.spikes,
                aa_edges,
            ))
        } else {
            None
        };
        let masked_tip = extras.masked_brush.as_ref().and_then(|tip| {
            PreparedMaskedTip::new(
                tip,
                dab.x,
                dab.y,
                dab.diameter,
                dab.rot_sin,
                dab.rot_cos,
                dab.seed,
                aa_level,
            )
        });
        let general_samples = if is_elliptical_tip {
            1u32
        } else {
            general_samples_for_dab(dab, dab_custom_mask.is_some(), use_screentone, aa_level)
        };
        let inv_gen_samples = 1.0 / (general_samples as f32);
        let total_gen_samples = (general_samples * general_samples) as f32;
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        for y in (min_y as usize)..=(max_y as usize) {
            let py = (y as f32) + 0.5;
            let dy = py - dab.y;
            let row_offset = y * w_usize;
            let row_px = pixels.row(y, w_usize);
            let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
            for x in min_x..=max_x {
                let xi = x as usize;
                let selected = selection_alpha(row_sel, xi);
                if selected == 0.0 {
                    continue;
                }
                let px = (x as f32) + 0.5;
                let dx = px - dab.x;
                let (px_color, mut cov) = if let Some(ref tip) = rgba_tip_view {
                    let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                    let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                    let (tip_rgb, mut c) = tip.sample(rx, ry_scaled, radius);
                    if use_screentone && c > 0.0 {
                        c *= screentone_mask_at(px, py, screentone, aa_level);
                    }
                    (tip_rgb, c)
                } else if let Some(ref mask) = circle_mask {
                    (
                        dab_color,
                        mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                    )
                } else if general_samples == 1 {
                    let c = if let Some(ref cm) = dab_custom_mask {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        cm.sample(rx, ry_scaled, radius, soft_legacy)
                    } else {
                        let dist = shape_distance_to_point(
                            px,
                            py,
                            dab.x,
                            dab.y,
                            radius,
                            dab.rot_sin,
                            dab.rot_cos,
                            brush_shape,
                        );
                        brush_alpha(dist, radius, soft_legacy, aa_level)
                    };
                    let c = if use_screentone {
                        c * screentone_mask_at(px, py, screentone, aa_level)
                    } else {
                        c
                    };
                    (dab_color, c)
                } else {
                    let mut acc = 0.0f32;
                    for sy in 0..general_samples {
                        let oy = (sy as f32 + 0.5) * inv_gen_samples - 0.5;
                        let sample_y = py + oy;
                        for sx in 0..general_samples {
                            let ox = (sx as f32 + 0.5) * inv_gen_samples - 0.5;
                            let sample_x = px + ox;
                            let mut c = if let Some(ref cm) = dab_custom_mask {
                                let (rx, ry) = rotate_to_brush_space(
                                    sample_x - dab.x,
                                    sample_y - dab.y,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                );
                                let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                cm.sample(rx, ry_scaled, radius, soft_legacy)
                            } else {
                                let dist = shape_distance_to_point(
                                    sample_x,
                                    sample_y,
                                    dab.x,
                                    dab.y,
                                    radius,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                    brush_shape,
                                );
                                brush_alpha(dist, radius, soft_legacy, aa_level)
                            };
                            if use_screentone {
                                c *= screentone_mask_at(sample_x, sample_y, screentone, aa_level);
                            }
                            acc += c;
                        }
                    }
                    (dab_color, (acc / total_gen_samples).clamp(0.0, 1.0))
                };
                if cov <= 0.0 {
                    continue;
                }
                if let Some(ref mt) = masked_tip {
                    cov = mt.modulate(cov, px, py);
                    if cov <= 0.0 {
                        continue;
                    }
                }
                if let Some(pat) = pattern_ref {
                    cov = pat.modulate(cov, px, py);
                    if cov <= 0.0 {
                        continue;
                    }
                }
                if has_rand_or_density {
                    cov = apply_randomness_and_density(
                        cov,
                        dab.randomness,
                        dab.density,
                        x as u32,
                        y as u32,
                        dab.seed,
                    );
                    if cov <= 0.0 {
                        continue;
                    }
                }
                let eff_a = (cov * dab_alpha * selected).clamp(0.0, 1.0);
                if eff_a <= 0.0 {
                    continue;
                }
                let dst = row_px[xi];
                row_px[xi] = if fast_blend {
                    let paint_a = (eff_a * 255.0 + 0.5) as u32;
                    if paint_a == 0 {
                        continue;
                    }
                    if erase {
                        blend_erase_u8(dst, paint_a)
                    } else {
                        let sr = (px_color >> 16) & 0xff;
                        let sg = (px_color >> 8) & 0xff;
                        let sb = px_color & 0xff;
                        blend_paint_u8(dst, sr, sg, sb, paint_a)
                    }
                } else {
                    composite_brush_pixel(
                        dst,
                        px_color,
                        eff_a,
                        erase,
                        blend_mode,
                        alpha_lock,
                        row_offset + xi,
                    )
                };
            }
        }
    }
    true
}

const MAX_SMUDGE_BUFFER_DIM: u32 = 128;

/// Rasterize Color Smudge dabs (Smearing & Dulling modes, optional cross-layer
/// `overlay_backdrop`, foreground `color_rate` mixing, full mask/gih/RGBA-tip/pattern/
/// masked-brush/selection/blend-mode/Alpha-Lock support).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_smudge(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    extras: &BrushRenderExtras<'_>,
    smudge: SmudgeBrushParams,
    overlay_backdrop: Option<&[u32]>,
    state: &mut SmudgeStrokeState,
) -> bool {
    let count = (width as usize).saturating_mul(height as usize);
    let backdrop = overlay_backdrop
        .filter(|data| data.len() >= count)
        .map(|data| move |x, y| data[y * width as usize + x]);
    cpu_brush_draw_smudge_ex(
        BrushTarget::Direct(pixels),
        width,
        height,
        dabs,
        color_argb,
        stroke_opacity,
        brush_shape,
        antialias_level,
        custom_mask,
        selection,
        extras,
        smudge,
        backdrop,
        state,
    )
}

/// Sample the pre-batch composite in canvas coordinates. Without a backdrop,
/// each dab samples the current target, including any rows just painted.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_smudge_ex(
    mut pixels: BrushTarget<'_>,
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    extras: &BrushRenderExtras<'_>,
    smudge: SmudgeBrushParams,
    overlay_backdrop: Option<impl Fn(usize, usize) -> u32>,
    state: &mut SmudgeStrokeState,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let stroke_op = clamp01(stroke_opacity);
    if stroke_op <= 0.0 {
        return true;
    }
    let color_a = unpack_a(color_argb);
    let smudge_rate = clamp01(smudge.smudge_rate);
    let color_rate = (clamp01(smudge.color_rate) * color_a).clamp(0.0, 1.0);
    if smudge_rate <= 0.0 && color_rate <= 0.0 {
        return true;
    }
    let fg_color = 0xFF00_0000 | (color_argb & 0x00FF_FFFF);
    let w_smudge = smudge_rate * (1.0 - color_rate);
    let w_color = color_rate;

    let selection = selection.filter(|s| s.len() >= pixel_count);
    let overlay_src = if smudge.overlay {
        overlay_backdrop
    } else {
        None
    };
    let custom_mask_view = custom_mask
        .and_then(|(cw, ch, data)| custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len()));
    let rgba_tip_view = extras
        .rgba_tip
        .and_then(|(tw, th, tpx)| RgbaTipView::from_tuple(tw, th, tpx));
    let extra_frames = extras.extra_masks.filter(|f| f.len() > 1);
    let has_any_custom_tip =
        rgba_tip_view.is_some() || extra_frames.is_some() || custom_mask_view.is_some();

    let aa_level = antialias_level.min(9);
    let aa_edges = aa_level > 0;
    let is_elliptical_tip = brush_shape == 0 && !has_any_custom_tip;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;

    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    // Reusable scratch buffers across dabs to avoid per-dab heap churn.
    let mut mask_buf: Vec<f32> = Vec::new();
    let mut fg_buf: Vec<u32> = Vec::new();
    let mut patch_buf: Vec<u32> = Vec::new();
    let mut next_buf: Vec<u32> = Vec::new();

    for (dab_idx, dab) in dabs.iter().enumerate() {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let base_dab_alpha =
            (dab.opacity.clamp(0.0, 1.0) * dab.flow.clamp(0.0, 1.0) * stroke_op).clamp(0.0, 1.0);
        if base_dab_alpha <= 0.0 {
            continue;
        }

        let dab_custom_mask: Option<MaskedCustomMask<'_>> = if rgba_tip_view.is_some() {
            None
        } else {
            extra_frames
                .and_then(|frames| {
                    let fidx = select_gih_frame_index(
                        dab_idx,
                        dab,
                        frames.len(),
                        extras.frame_selection_mode,
                    );
                    let (fw, fh, fdata) = frames[fidx];
                    MaskedCustomMask::from_tuple(fw, fh, fdata)
                })
                .or_else(|| custom_mask_view.map(MaskedCustomMask::TwoChannel))
        };

        let radius = dab.diameter * 0.5;
        let bound = if is_elliptical_tip || rgba_tip_view.is_some() || dab_custom_mask.is_some() {
            radius + 2.0
        } else {
            let soft = (1.0 - dab.hfade.min(dab.vfade)).clamp(0.0, 1.0);
            radius + antialias_feather(aa_level).max(radius * soft) + 2.0
        };
        let min_x = (dab.x - bound).floor().max(0.0) as i32;
        let max_x = (dab.x + bound).ceil().min((w_i32 - 1) as f32) as i32;
        let min_y = (dab.y - bound).floor().max(0.0) as i32;
        let max_y = (dab.y + bound).ceil().min((h_i32 - 1) as f32) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let circle_mask = if is_elliptical_tip {
            Some(EllipticalTipMask::new(
                dab.diameter,
                dab.ratio,
                dab.hfade,
                dab.vfade,
                dab.softness,
                dab.spikes,
                aa_edges,
            ))
        } else {
            None
        };
        let masked_tip = extras.masked_brush.as_ref().and_then(|tip| {
            PreparedMaskedTip::new(
                tip,
                dab.x,
                dab.y,
                dab.diameter,
                dab.rot_sin,
                dab.rot_cos,
                dab.seed,
                aa_level,
            )
        });
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        let bw = (max_x - min_x + 1) as usize;
        let bh = (max_y - min_y + 1) as usize;

        let sample = |x, y| match &overlay_src {
            Some(backdrop) => backdrop(x, y),
            None => pixels.pixel(x, y, w_usize),
        };
        if smudge.dulling {
            // --- Dulling mode: compute mask-weighted average color under dab, then stamp tip ---
            let bbox_len = bw * bh;
            mask_buf.clear();
            mask_buf.resize(bbox_len, 0.0);
            let use_rgba_fg = rgba_tip_view.is_some();
            if use_rgba_fg {
                fg_buf.clear();
                fg_buf.resize(bbox_len, fg_color);
            }

            let mut w_total = 0.0f32;
            let mut a_sum = 0.0f32;
            let mut r_pre_sum = 0.0f32;
            let mut g_pre_sum = 0.0f32;
            let mut b_pre_sum = 0.0f32;

            for ly in 0..bh {
                let y = min_y as usize + ly;
                let py = (y as f32) + 0.5;
                let dy = py - dab.y;
                let row_offset = y * w_usize;
                let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
                let mask_row = &mut mask_buf[ly * bw..(ly + 1) * bw];
                let mut fg_row = if use_rgba_fg {
                    Some(&mut fg_buf[ly * bw..(ly + 1) * bw])
                } else {
                    None
                };

                for lx in 0..bw {
                    let x = min_x + lx as i32;
                    let xi = x as usize;
                    let selected = selection_alpha(row_sel, xi);
                    if selected == 0.0 {
                        continue;
                    }
                    let px = (x as f32) + 0.5;
                    let dx = px - dab.x;
                    let mut cov = if let Some(ref tip) = rgba_tip_view {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        let (tip_rgb, c) = tip.sample(rx, ry_scaled, radius);
                        if let Some(ref mut fgr) = fg_row {
                            fgr[lx] = tip_rgb;
                        }
                        c
                    } else if let Some(ref mask) = circle_mask {
                        mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos)
                    } else if let Some(ref cm) = dab_custom_mask {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        cm.sample(rx, ry_scaled, radius, soft_legacy)
                    } else {
                        let dist = shape_distance_to_point(
                            px,
                            py,
                            dab.x,
                            dab.y,
                            radius,
                            dab.rot_sin,
                            dab.rot_cos,
                            brush_shape,
                        );
                        brush_alpha(dist, radius, soft_legacy, aa_level)
                    };
                    if cov <= 0.0 {
                        continue;
                    }
                    if let Some(ref mt) = masked_tip {
                        cov = mt.modulate(cov, px, py);
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    if let Some(pat) = pattern_ref {
                        cov = pat.modulate(cov, px, py);
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    if has_rand_or_density {
                        cov = apply_randomness_and_density(
                            cov,
                            dab.randomness,
                            dab.density,
                            x as u32,
                            y as u32,
                            dab.seed,
                        );
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    cov *= selected;
                    mask_row[lx] = cov;
                    w_total += cov;
                    let spx = sample(xi, y);
                    let sa = ((spx >> 24) & 0xff) as f32 * (1.0 / 255.0);
                    if sa > EPS {
                        let w_sa = cov * sa;
                        a_sum += w_sa;
                        r_pre_sum += w_sa * (((spx >> 16) & 0xff) as f32);
                        g_pre_sum += w_sa * (((spx >> 8) & 0xff) as f32);
                        b_pre_sum += w_sa * ((spx & 0xff) as f32);
                    }
                }
            }

            if w_total <= EPS {
                continue;
            }
            let sampled_avg = if a_sum > EPS {
                let avg_a = (a_sum / w_total).clamp(0.0, 1.0);
                let inv_a_sum = 1.0 / a_sum;
                let r = (r_pre_sum * inv_a_sum + 0.5).clamp(0.0, 255.0) as u32;
                let g = (g_pre_sum * inv_a_sum + 0.5).clamp(0.0, 255.0) as u32;
                let b = (b_pre_sum * inv_a_sum + 0.5).clamp(0.0, 255.0) as u32;
                let a_u8 = (avg_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
                (a_u8 << 24) | (r << 16) | (g << 8) | b
            } else {
                0
            };

            if !state.initialized {
                state.dull_color = if a_sum > EPS {
                    sampled_avg
                } else if color_rate > 0.0 {
                    fg_color
                } else {
                    0
                };
                state.initialized = true;
            } else if (state.dull_color >> 24) == 0 && a_sum > EPS {
                state.dull_color = sampled_avg;
            } else {
                state.dull_color =
                    lerp_argb_premul(sampled_avg, state.dull_color, smudge_rate.min(0.92));
            }

            let carried = state.dull_color;
            if !use_rgba_fg {
                let (paint_rgb, out_a) = mix_smudge_and_fg(carried, fg_color, w_smudge, w_color);
                if out_a <= EPS {
                    continue;
                }
                let dab_eff_scale = base_dab_alpha * out_a;
                for ly in 0..bh {
                    let y = min_y as usize + ly;
                    let row_offset = y * w_usize;
                    let row_px = pixels.row(y, w_usize);
                    let mask_row = &mask_buf[ly * bw..(ly + 1) * bw];
                    for lx in 0..bw {
                        let cov = mask_row[lx];
                        if cov <= 0.0 {
                            continue;
                        }
                        let eff_a = (cov * dab_eff_scale).clamp(0.0, 1.0);
                        if eff_a <= 0.0 {
                            continue;
                        }
                        let xi = (min_x + lx as i32) as usize;
                        row_px[xi] = composite_brush_pixel(
                            row_px[xi],
                            paint_rgb,
                            eff_a,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }
            } else {
                for ly in 0..bh {
                    let y = min_y as usize + ly;
                    let row_offset = y * w_usize;
                    let row_px = pixels.row(y, w_usize);
                    let mask_row = &mask_buf[ly * bw..(ly + 1) * bw];
                    let fg_row = &fg_buf[ly * bw..(ly + 1) * bw];
                    for lx in 0..bw {
                        let cov = mask_row[lx];
                        if cov <= 0.0 {
                            continue;
                        }
                        let (paint_rgb, out_a) =
                            mix_smudge_and_fg(carried, fg_row[lx], w_smudge, w_color);
                        let eff_a = (cov * base_dab_alpha * out_a).clamp(0.0, 1.0);
                        if eff_a <= 0.0 {
                            continue;
                        }
                        let xi = (min_x + lx as i32) as usize;
                        row_px[xi] = composite_brush_pixel(
                            row_px[xi],
                            paint_rgb,
                            eff_a,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }
            }
        } else {
            // --- Smearing mode: carry local pixel patch (capped at 128x128) along stroke ---
            let sample_half = bound.max(1.0);
            let sample_span = sample_half * 2.0;
            let buf_dim = (sample_span.ceil() as u32).clamp(1, MAX_SMUDGE_BUFFER_DIM);
            let buf_len = (buf_dim as usize) * (buf_dim as usize);
            let inv_dim_m1 = if buf_dim > 1 {
                1.0 / ((buf_dim - 1) as f32)
            } else {
                0.0
            };

            // Sample pre-dab source canvas into `patch_buf`.
            patch_buf.clear();
            patch_buf.resize(buf_len, 0);
            {
                for by in 0..buf_dim {
                    let v = if buf_dim > 1 {
                        (by as f32) * inv_dim_m1
                    } else {
                        0.5
                    };
                    let sy = dab.y + (v - 0.5) * sample_span - 0.5;
                    let row_off = (by as usize) * (buf_dim as usize);
                    for bx in 0..buf_dim {
                        let u = if buf_dim > 1 {
                            (bx as f32) * inv_dim_m1
                        } else {
                            0.5
                        };
                        let sx = dab.x + (u - 0.5) * sample_span - 0.5;
                        patch_buf[row_off + bx as usize] =
                            sample_argb_bilinear(sample, width, height, sx, sy);
                    }
                }
            }

            let state_valid = state.initialized
                && state.width > 0
                && state.height > 0
                && state.buffer.len()
                    >= (state.width as usize).saturating_mul(state.height as usize);

            if !state_valid {
                // First dab: load bristles from canvas; if foreground paint or overlay is active,
                // immediately deposit paint on dab 0 (ensuring transparent canvas + color_rate > 0 paints).
                state.buffer.clear();
                state.buffer.extend_from_slice(&patch_buf);
                state.width = buf_dim;
                state.height = buf_dim;
                state.initialized = true;

                if color_rate > 0.0 || overlay_src.is_some() {
                    let inv_span = 1.0 / sample_span;
                    for y in (min_y as usize)..=(max_y as usize) {
                        let py = (y as f32) + 0.5;
                        let dy = py - dab.y;
                        let v = (dy * inv_span + 0.5).clamp(0.0, 1.0);
                        let row_offset = y * w_usize;
                        let row_px = pixels.row(y, w_usize);
                        let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
                        for x in min_x..=max_x {
                            let xi = x as usize;
                            let selected = selection_alpha(row_sel, xi);
                            if selected == 0.0 {
                                continue;
                            }
                            let px = (x as f32) + 0.5;
                            let dx = px - dab.x;
                            let (px_fg, mut cov) = if let Some(ref tip) = rgba_tip_view {
                                let (rx, ry) =
                                    rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                                let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                tip.sample(rx, ry_scaled, radius)
                            } else if let Some(ref mask) = circle_mask {
                                (
                                    fg_color,
                                    mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                                )
                            } else if let Some(ref cm) = dab_custom_mask {
                                let (rx, ry) =
                                    rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                                let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                (fg_color, cm.sample(rx, ry_scaled, radius, soft_legacy))
                            } else {
                                let dist = shape_distance_to_point(
                                    px,
                                    py,
                                    dab.x,
                                    dab.y,
                                    radius,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                    brush_shape,
                                );
                                (fg_color, brush_alpha(dist, radius, soft_legacy, aa_level))
                            };
                            if cov <= 0.0 {
                                continue;
                            }
                            if let Some(ref mt) = masked_tip {
                                cov = mt.modulate(cov, px, py);
                                if cov <= 0.0 {
                                    continue;
                                }
                            }
                            if let Some(pat) = pattern_ref {
                                cov = pat.modulate(cov, px, py);
                                if cov <= 0.0 {
                                    continue;
                                }
                            }
                            if has_rand_or_density {
                                cov = apply_randomness_and_density(
                                    cov,
                                    dab.randomness,
                                    dab.density,
                                    x as u32,
                                    y as u32,
                                    dab.seed,
                                );
                                if cov <= 0.0 {
                                    continue;
                                }
                            }
                            let u = (dx * inv_span + 0.5).clamp(0.0, 1.0);
                            let carried =
                                sample_patch_uv(state.width, state.height, &state.buffer, u, v);
                            let (paint_rgb, out_a) =
                                mix_smudge_and_fg(carried, px_fg, w_smudge, w_color);
                            let eff_a = (cov * base_dab_alpha * out_a * selected).clamp(0.0, 1.0);
                            if eff_a <= 0.0 {
                                continue;
                            }
                            row_px[xi] = composite_brush_pixel(
                                row_px[xi],
                                paint_rgb,
                                eff_a,
                                false,
                                blend_mode,
                                alpha_lock,
                                row_offset + xi,
                            );
                        }
                    }

                    if color_rate > 0.0 {
                        for px in &mut state.buffer {
                            *px = lerp_argb_premul(*px, fg_color, color_rate);
                        }
                    }
                }
            } else {
                // Subsequent dab: paint carried `state.buffer` (bilinearly resampled) + fg onto canvas.
                let inv_span = 1.0 / sample_span;
                for y in (min_y as usize)..=(max_y as usize) {
                    let py = (y as f32) + 0.5;
                    let dy = py - dab.y;
                    let v = (dy * inv_span + 0.5).clamp(0.0, 1.0);
                    let row_offset = y * w_usize;
                    let row_px = pixels.row(y, w_usize);
                    let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
                    for x in min_x..=max_x {
                        let xi = x as usize;
                        let selected = selection_alpha(row_sel, xi);
                        if selected == 0.0 {
                            continue;
                        }
                        let px = (x as f32) + 0.5;
                        let dx = px - dab.x;
                        let (px_fg, mut cov) = if let Some(ref tip) = rgba_tip_view {
                            let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                            let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                            tip.sample(rx, ry_scaled, radius)
                        } else if let Some(ref mask) = circle_mask {
                            (
                                fg_color,
                                mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                            )
                        } else if let Some(ref cm) = dab_custom_mask {
                            let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                            let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                            (fg_color, cm.sample(rx, ry_scaled, radius, soft_legacy))
                        } else {
                            let dist = shape_distance_to_point(
                                px,
                                py,
                                dab.x,
                                dab.y,
                                radius,
                                dab.rot_sin,
                                dab.rot_cos,
                                brush_shape,
                            );
                            (fg_color, brush_alpha(dist, radius, soft_legacy, aa_level))
                        };
                        if cov <= 0.0 {
                            continue;
                        }
                        if let Some(ref mt) = masked_tip {
                            cov = mt.modulate(cov, px, py);
                            if cov <= 0.0 {
                                continue;
                            }
                        }
                        if let Some(pat) = pattern_ref {
                            cov = pat.modulate(cov, px, py);
                            if cov <= 0.0 {
                                continue;
                            }
                        }
                        if has_rand_or_density {
                            cov = apply_randomness_and_density(
                                cov,
                                dab.randomness,
                                dab.density,
                                x as u32,
                                y as u32,
                                dab.seed,
                            );
                            if cov <= 0.0 {
                                continue;
                            }
                        }
                        let u = (dx * inv_span + 0.5).clamp(0.0, 1.0);
                        let carried =
                            sample_patch_uv(state.width, state.height, &state.buffer, u, v);
                        let (paint_rgb, out_a) =
                            mix_smudge_and_fg(carried, px_fg, w_smudge, w_color);
                        let eff_a = (cov * base_dab_alpha * out_a * selected).clamp(0.0, 1.0);
                        if eff_a <= 0.0 {
                            continue;
                        }
                        row_px[xi] = composite_brush_pixel(
                            row_px[xi],
                            paint_rgb,
                            eff_a,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }

                // Update carried buffer for next dab: blend pre-dab canvas sample with previous carried patch.
                next_buf.clear();
                next_buf.resize(buf_len, 0);
                for by in 0..buf_dim {
                    let v = if buf_dim > 1 {
                        (by as f32) * inv_dim_m1
                    } else {
                        0.5
                    };
                    let row_off = (by as usize) * (buf_dim as usize);
                    for bx in 0..buf_dim {
                        let u = if buf_dim > 1 {
                            (bx as f32) * inv_dim_m1
                        } else {
                            0.5
                        };
                        let idx = row_off + bx as usize;
                        let old_px =
                            sample_patch_uv(state.width, state.height, &state.buffer, u, v);
                        let src_px = patch_buf[idx];
                        let mut updated = if (old_px >> 24) == 0 && (src_px >> 24) > 0 {
                            src_px
                        } else {
                            lerp_argb_premul(src_px, old_px, smudge_rate.min(0.92))
                        };
                        if color_rate > 0.0 {
                            updated = lerp_argb_premul(updated, fg_color, color_rate);
                        }
                        next_buf[idx] = updated;
                    }
                }
                std::mem::swap(&mut state.buffer, &mut next_buf);
                state.width = buf_dim;
                state.height = buf_dim;
            }
        }
    }

    true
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

#[allow(clippy::too_many_arguments)]
fn draw_circle_stamps_wash_ex(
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

#[derive(Clone, Copy)]
struct PolyEdge {
    ax: f32,
    ay: f32,
    abx: f32,
    aby: f32,
    inv_denom: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    by: f32,
    inv_dy: f32,
}

#[derive(Clone, Copy)]
struct ActiveScanEdge {
    edge_idx: usize,
    ix0: i32,
    ix1: i32,
}

#[inline(always)]
fn sd_to_coverage(signed_distance: f32, feather: f32) -> f32 {
    if !signed_distance.is_finite() {
        return 0.0;
    }
    if feather <= 0.0 {
        return if signed_distance <= 0.0 { 1.0 } else { 0.0 };
    }
    if signed_distance <= -feather {
        return 1.0;
    }
    if signed_distance >= feather {
        return 0.0;
    }
    (feather - signed_distance) / (2.0 * feather)
}

#[inline(always)]
fn dist_sq_to_poly_edge(px: f32, py: f32, e: &PolyEdge) -> f32 {
    let proj = if e.inv_denom > 0.0 {
        (((px - e.ax) * e.abx + (py - e.ay) * e.aby) * e.inv_denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (e.ax + e.abx * proj);
    let dy = py - (e.ay + e.aby * proj);
    dx * dx + dy * dy
}

#[inline(always)]
fn parity_from_sorted_crossings(px: f32, crossings: &[f32]) -> bool {
    let first_gt = crossings.partition_point(|&cx| cx <= px);
    ((crossings.len() - first_gt) & 1) == 1
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn fill_solid_span(
    row_pixels: &mut [u32],
    row_selection: Option<&[u8]>,
    x0: usize,
    x1: usize,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
) {
    if x0 > x1 {
        return;
    }
    let opaque_src = src_a >= 0.9999;
    match row_selection {
        None => {
            let slice = &mut row_pixels[x0..=x1];
            if erase != 0 {
                if opaque_src {
                    slice.fill(0);
                } else {
                    for px in slice {
                        *px = blend_erase(*px, src_a);
                    }
                }
            } else if opaque_src {
                slice.fill(color_argb);
            } else {
                for px in slice {
                    *px = blend_paint(*px, src_r, src_g, src_b, src_a);
                }
            }
        }
        Some(sel) => {
            if erase != 0 {
                for x in x0..=x1 {
                    let s = sel[x];
                    if s == 0 {
                        continue;
                    }
                    if s == 255 && opaque_src {
                        row_pixels[x] = 0;
                    } else {
                        let alpha = src_a * (s as f32 * (1.0 / 255.0));
                        row_pixels[x] = blend_erase(row_pixels[x], alpha);
                    }
                }
            } else {
                for x in x0..=x1 {
                    let s = sel[x];
                    if s == 0 {
                        continue;
                    }
                    if s == 255 && opaque_src {
                        row_pixels[x] = color_argb;
                    } else {
                        let alpha = src_a * (s as f32 * (1.0 / 255.0));
                        row_pixels[x] = blend_paint(row_pixels[x], src_r, src_g, src_b, alpha);
                    }
                }
            }
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn blend_polygon_pixel(
    pixel: &mut u32,
    coverage: f32,
    selected: f32,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
) {
    if coverage <= 0.0 {
        return;
    }
    let alpha = if coverage >= 0.999 {
        src_a
    } else {
        clamp01(coverage * src_a)
    } * selected;
    if alpha <= 0.0 {
        return;
    }
    if alpha >= 0.9999 {
        *pixel = if erase != 0 { 0 } else { color_argb };
    } else {
        let dst = *pixel;
        *pixel = if erase != 0 {
            blend_erase(dst, alpha)
        } else {
            blend_paint(dst, src_r, src_g, src_b, alpha)
        };
    }
}

fn detect_axis_aligned_rect(
    vertices: &[(f32, f32)],
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
) -> Option<(f32, f32, f32, f32)> {
    if vertices.len() != 4 || max_x <= min_x || max_y <= min_y {
        return None;
    }
    const EPS: f32 = 1e-4;
    let mut area2 = 0.0f64;
    for i in 0..4 {
        let (ax, ay) = vertices[i];
        let (bx, by) = vertices[(i + 1) & 3];
        let horiz = (ay - by).abs() <= EPS;
        let vert = (ax - bx).abs() <= EPS;
        if !horiz && !vert {
            return None;
        }
        area2 += (ax as f64) * (by as f64) - (bx as f64) * (ay as f64);
    }
    let expected_area = (max_x - min_x) as f64 * (max_y - min_y) as f64;
    if (area2.abs() * 0.5 - expected_area).abs() > expected_area * 1e-3 + 1e-3 {
        return None;
    }
    Some((min_x, min_y, max_x, max_y))
}

#[inline(always)]
fn rect_coverage_at_point(
    px: f32,
    py: f32,
    rx0: f32,
    ry0: f32,
    rx1: f32,
    ry1: f32,
    feather: f32,
) -> f32 {
    let dx = (rx0 - px).max(px - rx1);
    let dy = (ry0 - py).max(py - ry1);
    let sd = if dx > 0.0 && dy > 0.0 {
        (dx * dx + dy * dy).sqrt()
    } else {
        dx.max(dy)
    };
    sd_to_coverage(sd, feather)
}

#[allow(clippy::too_many_arguments)]
fn fill_axis_aligned_rect_row(
    y: i32,
    row_pixels: &mut [u32],
    row_selection: Option<&[u8]>,
    min_px: i32,
    max_px: i32,
    rx0: f32,
    ry0: f32,
    rx1: f32,
    ry1: f32,
    feather: f32,
    band_radius: f32,
    supersample: i32,
    step: f32,
    start: f32,
    inv_sample_count: f32,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
) {
    let py = y as f32 + 0.5;
    let y_outside = py < ry0 - band_radius || py > ry1 + band_radius;
    if y_outside {
        return;
    }
    let y_strictly_inside = py > ry0 + band_radius && py < ry1 - band_radius;
    let inner_x0 = (rx0 + band_radius).ceil() as i32;
    let inner_x1 = (rx1 - band_radius).floor() as i32;

    let eval_pixel = |x: i32, row_pixels: &mut [u32]| {
        let ux = x as usize;
        let selected = match row_selection {
            Some(sel) => {
                let s = sel[ux];
                if s == 0 {
                    return;
                }
                s as f32 * (1.0 / 255.0)
            }
            None => 1.0,
        };
        let px = x as f32 + 0.5;
        let coverage = if supersample <= 1 {
            rect_coverage_at_point(px, py, rx0, ry0, rx1, ry1, feather)
        } else {
            let mut acc = 0.0f32;
            for sy in 0..supersample {
                let sample_py = py + start + sy as f32 * step;
                for sx in 0..supersample {
                    let sample_px = px + start + sx as f32 * step;
                    acc += rect_coverage_at_point(sample_px, sample_py, rx0, ry0, rx1, ry1, feather);
                }
            }
            acc * inv_sample_count
        };
        blend_polygon_pixel(
            &mut row_pixels[ux],
            coverage,
            selected,
            color_argb,
            src_r,
            src_g,
            src_b,
            src_a,
            erase,
        );
    };

    if y_strictly_inside && inner_x0 <= inner_x1 {
        let clamped_inner_x0 = inner_x0.max(min_px);
        let clamped_inner_x1 = inner_x1.min(max_px);
        let left_end = (clamped_inner_x0 - 1).min(max_px);
        for x in min_px..=left_end {
            eval_pixel(x, row_pixels);
        }
        if clamped_inner_x0 <= clamped_inner_x1 {
            fill_solid_span(
                row_pixels,
                row_selection,
                clamped_inner_x0 as usize,
                clamped_inner_x1 as usize,
                color_argb,
                src_r,
                src_g,
                src_b,
                src_a,
                erase,
            );
        }
        let right_start = (clamped_inner_x1 + 1).max(min_px);
        for x in right_start..=max_px {
            eval_pixel(x, row_pixels);
        }
    } else {
        for x in min_px..=max_px {
            eval_pixel(x, row_pixels);
        }
    }
}

#[derive(Default)]
struct PolygonScanScratch {
    active: Vec<ActiveScanEdge>,
    x_crossings: Vec<f32>,
    intervals: Vec<(i32, i32)>,
    merged: Vec<(i32, i32)>,
    dist_edges: Vec<usize>,
    sub_crossings: Vec<f32>,
}

#[allow(clippy::too_many_arguments)]
fn fill_polygon_scanline(
    y: i32,
    row_pixels: &mut [u32],
    row_selection: Option<&[u8]>,
    edges: &[PolyEdge],
    min_px: i32,
    max_px: i32,
    feather: f32,
    band_radius: f32,
    band_radius_sq: f32,
    supersample: i32,
    step: f32,
    start: f32,
    inv_sample_count: f32,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
    scratch: &mut PolygonScanScratch,
) {
    let py = y as f32 + 0.5;
    scratch.active.clear();
    scratch.x_crossings.clear();
    scratch.intervals.clear();
    scratch.merged.clear();

    for (edge_idx, e) in edges.iter().enumerate() {
        if py < e.min_y - band_radius || py > e.max_y + band_radius {
            continue;
        }
        if (e.ay > py) != (e.by > py) {
            scratch.x_crossings.push(e.ax + (py - e.ay) * e.inv_dy);
        }
        // Exact tight X interval where any point (x, py) can be within `band_radius` of segment AB.
        let (x_lo, x_hi) = if e.aby.abs() < 1e-6 {
            (e.min_x - band_radius, e.max_x + band_radius)
        } else {
            let inv_aby = 1.0 / e.aby;
            let ta = (py - band_radius - e.ay) * inv_aby;
            let tb = (py + band_radius - e.ay) * inv_aby;
            let t0 = ta.min(tb).clamp(0.0, 1.0);
            let t1 = ta.max(tb).clamp(0.0, 1.0);
            let xa = e.ax + e.abx * t0;
            let xb = e.ax + e.abx * t1;
            (xa.min(xb) - band_radius, xa.max(xb) + band_radius)
        };
        let ix0 = (x_lo - 0.5).floor() as i32;
        let ix1 = (x_hi - 0.5).ceil() as i32;
        scratch.active.push(ActiveScanEdge { edge_idx, ix0, ix1 });
        if ix1 >= min_px && ix0 <= max_px {
            scratch
                .intervals
                .push((ix0.max(min_px), ix1.min(max_px)));
        }
    }

    if scratch.active.is_empty() && scratch.x_crossings.is_empty() {
        return;
    }

    scratch
        .x_crossings
        .sort_unstable_by(|a, b| a.total_cmp(b));

    if !scratch.intervals.is_empty() {
        scratch.intervals.sort_unstable_by_key(|&(a, _)| a);
        let mut cur = scratch.intervals[0];
        for &(a, b) in &scratch.intervals[1..] {
            if a <= cur.1 + 1 {
                if b > cur.1 {
                    cur.1 = b;
                }
            } else {
                scratch.merged.push(cur);
                cur = (a, b);
            }
        }
        scratch.merged.push(cur);
    }

    // Walk [min_px..=max_px], alternating pure spans (exact constant coverage 0 or 1)
    // and narrow boundary band spans.
    let mut cursor = min_px;
    let merged_len = scratch.merged.len();
    for m_idx in 0..=merged_len {
        let pure_end = if m_idx < merged_len {
            scratch.merged[m_idx].0 - 1
        } else {
            max_px
        };
        if cursor <= pure_end {
            let sample_x = cursor as f32 + 0.5;
            if parity_from_sorted_crossings(sample_x, &scratch.x_crossings) {
                fill_solid_span(
                    row_pixels,
                    row_selection,
                    cursor as usize,
                    pure_end as usize,
                    color_argb,
                    src_r,
                    src_g,
                    src_b,
                    src_a,
                    erase,
                );
            }
        }

        if m_idx == merged_len {
            break;
        }
        let (bx0, bx1) = scratch.merged[m_idx];
        for x in bx0..=bx1 {
            let ux = x as usize;
            let selected = match row_selection {
                Some(sel) => {
                    let s = sel[ux];
                    if s == 0 {
                        continue;
                    }
                    s as f32 * (1.0 / 255.0)
                }
                None => 1.0,
            };

            let px = x as f32 + 0.5;
            scratch.dist_edges.clear();
            let mut center_dist_sq = f32::INFINITY;
            for ae in &scratch.active {
                if x >= ae.ix0 && x <= ae.ix1 {
                    scratch.dist_edges.push(ae.edge_idx);
                    let d2 = dist_sq_to_poly_edge(px, py, &edges[ae.edge_idx]);
                    if d2 < center_dist_sq {
                        center_dist_sq = d2;
                    }
                }
            }

            let coverage = if center_dist_sq >= band_radius_sq {
                if parity_from_sorted_crossings(px, &scratch.x_crossings) {
                    1.0
                } else {
                    0.0
                }
            } else if supersample <= 1 {
                let inside = parity_from_sorted_crossings(px, &scratch.x_crossings);
                let dist = center_dist_sq.max(0.0).sqrt();
                let sd = if inside { -dist } else { dist };
                sd_to_coverage(sd, feather)
            } else {
                let x_left = x as f32;
                let mut accumulated = 0.0f32;
                for sy in 0..supersample {
                    let sample_py = py + start + sy as f32 * step;
                    scratch.sub_crossings.clear();
                    for ae in &scratch.active {
                        let e = &edges[ae.edge_idx];
                        if e.max_x >= x_left && (e.ay > sample_py) != (e.by > sample_py) {
                            scratch.sub_crossings.push(e.ax + (sample_py - e.ay) * e.inv_dy);
                        }
                    }
                    for sx in 0..supersample {
                        let sample_px = px + start + sx as f32 * step;
                        let mut min_dist_sq = f32::INFINITY;
                        for &edge_idx in &scratch.dist_edges {
                            let d2 = dist_sq_to_poly_edge(sample_px, sample_py, &edges[edge_idx]);
                            if d2 < min_dist_sq {
                                min_dist_sq = d2;
                            }
                        }
                        let mut inside = false;
                        for &cx in &scratch.sub_crossings {
                            if sample_px < cx {
                                inside = !inside;
                            }
                        }
                        let dist = min_dist_sq.max(0.0).sqrt();
                        let sd = if inside { -dist } else { dist };
                        accumulated += sd_to_coverage(sd, feather);
                    }
                }
                accumulated * inv_sample_count
            };

            blend_polygon_pixel(
                &mut row_pixels[ux],
                coverage,
                selected,
                color_argb,
                src_r,
                src_g,
                src_b,
                src_a,
                erase,
            );
        }
        cursor = bx1 + 1;
    }
}

#[no_mangle]
pub extern "C" fn cpu_brush_fill_polygon(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    vertices_ptr: *const f32,
    vertices_len: usize,
    radius: f32,
    color_argb: u32,
    antialias_level: u32,
    softness: f32,
    erase: u8,
    selection_ptr: *const u8,
    selection_len: usize,
) -> u8 {
    if pixels_ptr.is_null() || width == 0 || height == 0 {
        return 0;
    }
    if vertices_ptr.is_null() || vertices_len < 6 {
        return 0;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }

    let vertices_floats = unsafe { std::slice::from_raw_parts(vertices_ptr, vertices_len) };
    let mut vertices: Vec<(f32, f32)> = Vec::with_capacity(vertices_len / 2);
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for chunk in vertices_floats.chunks_exact(2) {
        let x = chunk[0];
        let y = chunk[1];
        if !x.is_finite() || !y.is_finite() {
            return 0;
        }
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
        vertices.push((x, y));
    }
    if vertices.len() < 3 {
        return 0;
    }
    if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
        return 0;
    }

    let src_a = unpack_a(color_argb);
    if src_a <= 0.0 {
        return 1;
    }
    let src_r = unpack_r(color_argb);
    let src_g = unpack_g(color_argb);
    let src_b = unpack_b(color_argb);

    let aa_level = antialias_level.min(9);
    let base_feather = antialias_feather(aa_level);
    let soft = clamp01(softness);
    let softness_feather = radius * soft;
    let feather = if aa_level > 0 {
        base_feather.max(softness_feather)
    } else {
        softness_feather
    };
    let padding = feather + 1.5;
    let min_px = (min_x - padding).floor().max(0.0) as i32;
    let max_px = (max_x + padding).ceil().min((width as f32) - 1.0) as i32;
    let min_py = (min_y - padding).floor().max(0.0) as i32;
    let max_py = (max_y + padding).ceil().min((height as f32) - 1.0) as i32;
    if min_px > max_px || min_py > max_py {
        return 1;
    }

    // Any subpixel sample lies within sqrt(0.5^2 + 0.5^2) <= 0.7072 of pixel center.
    let band_radius = feather + 0.76;
    let band_radius_sq = band_radius * band_radius;

    let mut supersample = 1;
    let mut step = 1.0;
    let mut start = 0.0;
    let mut inv_sample_count = 1.0;
    if aa_level > 0 {
        let requires_supersampling = needs_supersampling(radius, aa_level);
        let adaptive_samples = if requires_supersampling {
            supersample_factor(radius).clamp(1, 6)
        } else {
            1
        };
        let desired_samples = (aa_level + 1) as i32 * 2;
        supersample = adaptive_samples.max(desired_samples).clamp(2, 6);
        // For wide soft feathering (linear ramp >= 8 px wide), subpixel variation is already
        // smooth across a pixel, so 2x2 supersampling is visually identical while 9x faster.
        if feather >= 4.0 && supersample > 2 {
            supersample = 2;
        }
        step = 1.0 / supersample as f32;
        start = -0.5 + step * 0.5;
        inv_sample_count = 1.0 / (supersample * supersample) as f32;
    }

    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixels_len) };
    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, selection_len) })
    };

    let width_usize = width as usize;
    let y0_usize = min_py as usize;
    let y1_excl = (max_py + 1) as usize;
    let bbox_w = (max_px - min_px + 1) as usize;
    let bbox_h = y1_excl - y0_usize;

    // Fast path 1: Axis-aligned rectangle uses closed-form O(1) SDF and interior span fills.
    if let Some((rx0, ry0, rx1, ry1)) =
        detect_axis_aligned_rect(&vertices, min_x, max_x, min_y, max_y)
    {
        #[cfg(not(target_family = "wasm"))]
        if bbox_h >= 32 && bbox_w.saturating_mul(bbox_h) >= PARALLEL_BBOX_PIXEL_THRESHOLD {
            const STRIPE: usize = 16;
            pixels[y0_usize * width_usize..y1_excl * width_usize]
                .par_chunks_mut(STRIPE * width_usize)
                .enumerate()
                .for_each(|(si, stripe)| {
                    let base_y = y0_usize + si * STRIPE;
                    for (dy, row) in stripe.chunks_exact_mut(width_usize).enumerate() {
                        let y = base_y + dy;
                        let row_sel =
                            selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
                        fill_axis_aligned_rect_row(
                            y as i32,
                            row,
                            row_sel,
                            min_px,
                            max_px,
                            rx0,
                            ry0,
                            rx1,
                            ry1,
                            feather,
                            band_radius,
                            supersample,
                            step,
                            start,
                            inv_sample_count,
                            color_argb,
                            src_r,
                            src_g,
                            src_b,
                            src_a,
                            erase,
                        );
                    }
                });
            return 1;
        }

        for y in y0_usize..y1_excl {
            let row = &mut pixels[y * width_usize..(y + 1) * width_usize];
            let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
            fill_axis_aligned_rect_row(
                y as i32,
                row,
                row_sel,
                min_px,
                max_px,
                rx0,
                ry0,
                rx1,
                ry1,
                feather,
                band_radius,
                supersample,
                step,
                start,
                inv_sample_count,
                color_argb,
                src_r,
                src_g,
                src_b,
                src_a,
                erase,
            );
        }
        return 1;
    }

    // General polygon path: precompute edges once, then scanline band-split + local-edge SDF.
    let v_count = vertices.len();
    let mut edges = Vec::with_capacity(v_count);
    for i in 0..v_count {
        let (ax, ay) = vertices[i];
        let (bx, by) = vertices[(i + 1) % v_count];
        let abx = bx - ax;
        let aby = by - ay;
        let denom = abx * abx + aby * aby;
        edges.push(PolyEdge {
            ax,
            ay,
            abx,
            aby,
            inv_denom: if denom > 0.0 { 1.0 / denom } else { 0.0 },
            min_x: ax.min(bx),
            max_x: ax.max(bx),
            min_y: ay.min(by),
            max_y: ay.max(by),
            by,
            inv_dy: if aby != 0.0 { abx / aby } else { 0.0 },
        });
    }

    #[cfg(not(target_family = "wasm"))]
    if bbox_h >= 16 && bbox_w.saturating_mul(bbox_h) >= PARALLEL_BBOX_PIXEL_THRESHOLD {
        const STRIPE: usize = 16;
        pixels[y0_usize * width_usize..y1_excl * width_usize]
            .par_chunks_mut(STRIPE * width_usize)
            .enumerate()
            .for_each(|(si, stripe)| {
                let mut scratch = PolygonScanScratch::default();
                let base_y = y0_usize + si * STRIPE;
                for (dy, row) in stripe.chunks_exact_mut(width_usize).enumerate() {
                    let y = base_y + dy;
                    let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
                    fill_polygon_scanline(
                        y as i32,
                        row,
                        row_sel,
                        &edges,
                        min_px,
                        max_px,
                        feather,
                        band_radius,
                        band_radius_sq,
                        supersample,
                        step,
                        start,
                        inv_sample_count,
                        color_argb,
                        src_r,
                        src_g,
                        src_b,
                        src_a,
                        erase,
                        &mut scratch,
                    );
                }
            });
        return 1;
    }

    let mut scratch = PolygonScanScratch::default();
    for y in y0_usize..y1_excl {
        let row = &mut pixels[y * width_usize..(y + 1) * width_usize];
        let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
        fill_polygon_scanline(
            y as i32,
            row,
            row_sel,
            &edges,
            min_px,
            max_px,
            feather,
            band_radius,
            band_radius_sq,
            supersample,
            step,
            start,
            inv_sample_count,
            color_argb,
            src_r,
            src_g,
            src_b,
            src_a,
            erase,
            &mut scratch,
        );
    }

    1
}

/// Safe Rust spray particle rasterizer supporting all 27 brush blend modes and Alpha Lock.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_spray_ex(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    points: &[f32],
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: bool,
    accumulate: bool,
    selection: Option<&[u8]>,
    blend_mode: u8,
    alpha_lock: bool,
) -> bool {
    if width == 0 || height == 0 || points.len() < 4 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels.len() < pixel_count {
        return false;
    }
    let point_count = points.len() / 4;
    if point_count == 0 {
        return false;
    }

    let base_a = unpack_a(color_argb);
    if base_a <= 0.0 {
        return true;
    }

    let selection = selection.filter(|s| s.len() >= pixel_count);
    let aa_level = antialias_level.min(9);
    let soft = clamp01(softness);
    let feather = antialias_feather(aa_level);
    let fast_blend = blend_mode == 0 && !alpha_lock;

    // Non-accumulating multi-particle spray (rare): use row-filtered multi-stamp max coverage.
    if !accumulate && point_count > 1 {
        let mut brush_points: Vec<BrushPoint> = Vec::with_capacity(point_count);
        for i in 0..point_count {
            let idx = i * 4;
            let x = points[idx];
            let y = points[idx + 1];
            let radius = points[idx + 2];
            let alpha = points[idx + 3];
            if !x.is_finite() || !y.is_finite() || !radius.is_finite() || radius <= 0.0 {
                continue;
            }
            let point_alpha = if alpha.is_finite() {
                alpha.clamp(0.0, 1.0)
            } else {
                0.0
            };
            if point_alpha <= 0.0 {
                continue;
            }
            brush_points.push(BrushPoint {
                x,
                y,
                radius,
                alpha: point_alpha,
                rot_sin: 0.0,
                rot_cos: 1.0,
            });
        }
        if brush_points.is_empty() {
            return true;
        }
        let extras = BrushRenderExtras {
            blend_mode,
            alpha_lock,
            ..Default::default()
        };
        return draw_points_sampled_ex(
            pixels.into(),
            width,
            height,
            &brush_points,
            color_argb,
            brush_shape,
            antialias_level,
            softness,
            u8::from(erase),
            false,
            selection,
            None,
            ScreentoneSettings::disabled(),
            &extras,
        ) != 0;
    }

    // Per-particle local-bbox analytic rasterization (no union-bbox scan, no samples^2 loop).
    let pixels = &mut pixels[..pixel_count];
    let w_usize = width as usize;
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;

    for i in 0..point_count {
        let idx = i * 4;
        let x = points[idx];
        let y = points[idx + 1];
        let radius = points[idx + 2];
        let alpha = points[idx + 3];
        if !x.is_finite() || !y.is_finite() || !radius.is_finite() || radius <= 0.0 {
            continue;
        }
        let point_alpha = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if point_alpha <= 0.0 {
            continue;
        }
        if brush_shape == 0 {
            let bp = BrushPoint {
                x,
                y,
                radius,
                alpha: point_alpha,
                rot_sin: 0.0,
                rot_cos: 1.0,
            };
            if let Some(stamp) =
                CircleStamp::from_point(&bp, soft, feather, aa_level, width, height)
            {
                if fast_blend {
                    draw_single_circle_stamp(
                        BrushTarget::Direct(pixels),
                        w_usize,
                        selection,
                        &stamp,
                        color_argb,
                        base_a,
                        erase,
                    );
                } else {
                    draw_circle_stamps_multi_ex(
                        BrushTarget::Direct(pixels),
                        w_usize,
                        selection,
                        std::slice::from_ref(&stamp),
                        stamp.min_x,
                        stamp.max_x,
                        stamp.min_y,
                        stamp.max_y,
                        color_argb,
                        base_a,
                        erase,
                        true,
                        blend_mode,
                        alpha_lock,
                        None,
                    );
                }
            }
        } else {
            let edge = feather.max(radius * soft);
            let outer = radius + edge + 1.0;
            let min_x = (x - outer).floor().max(0.0) as i32;
            let max_x = (x + outer).ceil().min((width as f32) - 1.0) as i32;
            let min_y = (y - outer).floor().max(0.0) as i32;
            let max_y = (y + outer).ceil().min((height as f32) - 1.0) as i32;
            if min_x > max_x || min_y > max_y {
                continue;
            }
            let effective_base = point_alpha * base_a;
            for py_i in min_y..=max_y {
                let row = (py_i as usize) * w_usize;
                let py = py_i as f32 + 0.5;
                for px_i in min_x..=max_x {
                    let dst_idx = row + (px_i as usize);
                    let selected = selection_alpha(selection, dst_idx);
                    if selected == 0.0 {
                        continue;
                    }
                    let px = px_i as f32 + 0.5;
                    let dist = shape_distance_to_point(px, py, x, y, radius, 0.0, 1.0, brush_shape);
                    let cov = brush_alpha(dist, radius, soft, aa_level);
                    if cov <= 0.0 {
                        continue;
                    }
                    let eff_a = clamp01(cov * effective_base * selected);
                    if eff_a <= 0.0 {
                        continue;
                    }
                    let dst = pixels[dst_idx];
                    pixels[dst_idx] = if fast_blend {
                        let paint_a = (eff_a * 255.0 + 0.5) as u32;
                        if paint_a == 0 {
                            continue;
                        }
                        if erase {
                            blend_erase_u8(dst, paint_a)
                        } else {
                            blend_paint_u8(dst, sr, sg, sb, paint_a)
                        }
                    } else {
                        composite_brush_pixel(
                            dst, color_argb, eff_a, erase, blend_mode, alpha_lock, dst_idx,
                        )
                    };
                }
            }
        }
    }

    true
}

#[no_mangle]
pub extern "C" fn cpu_brush_draw_spray(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    points_ptr: *const f32,
    points_len: usize,
    color_argb: u32,
    brush_shape: u32,
    antialias_level: u32,
    softness: f32,
    erase: u8,
    accumulate: u8,
    selection_ptr: *const u8,
    selection_len: usize,
) -> u8 {
    if pixels_ptr.is_null() || width == 0 || height == 0 {
        return 0;
    }
    if points_ptr.is_null() || points_len < 4 {
        return 0;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixels_len) };
    let points = unsafe { std::slice::from_raw_parts(points_ptr, points_len) };
    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, selection_len) })
    };
    u8::from(cpu_brush_draw_spray_ex(
        pixels,
        width,
        height,
        points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        erase != 0,
        accumulate != 0,
        selection,
        0,
        false,
    ))
}

#[derive(Clone, Copy)]
struct StrokeSample {
    x: f32,
    y: f32,
    r: f32,
}

fn streamline_turning_angle(prev: StrokeSample, curr: StrokeSample, next: StrokeSample) -> f32 {
    let v1x = curr.x - prev.x;
    let v1y = curr.y - prev.y;
    let v2x = next.x - curr.x;
    let v2y = next.y - curr.y;
    let len1 = (v1x * v1x + v1y * v1y).sqrt();
    let len2 = (v2x * v2x + v2y * v2y).sqrt();
    if len1 <= 1.0e-6 || len2 <= 1.0e-6 {
        return 0.0;
    }
    let cos = ((v1x * v2x + v1y * v2y) / (len1 * len2)).clamp(-1.0, 1.0);
    cos.acos()
}

fn streamline_point_distance(a: StrokeSample, b: StrokeSample) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

fn streamline_catmull_rom(
    p0: StrokeSample,
    p1: StrokeSample,
    p2: StrokeSample,
    p3: StrokeSample,
    t: f32,
) -> StrokeSample {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t2 = t * t;
    let t3 = t2 * t;
    let x = 0.5
        * ((2.0 * p1.x)
            + (-p0.x + p2.x) * t
            + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
            + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
    let y = 0.5
        * ((2.0 * p1.y)
            + (-p0.y + p2.y) * t
            + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
            + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
    StrokeSample { x, y, r: p1.r }
}

fn streamline_resample(samples: &[StrokeSample], target_count: usize) -> Vec<StrokeSample> {
    if samples.len() < 2 || target_count < 2 {
        return samples.to_vec();
    }

    let mut turning: Vec<f32> = vec![0.0; samples.len()];
    for i in 1..samples.len().saturating_sub(1) {
        turning[i] = streamline_turning_angle(samples[i - 1], samples[i], samples[i + 1]);
    }

    let curvature_weight = 0.75f32;
    let mut weights: Vec<f32> = Vec::with_capacity(samples.len().saturating_sub(1));
    let mut total_weight = 0.0f32;
    for i in 0..samples.len().saturating_sub(1) {
        let length = streamline_point_distance(samples[i], samples[i + 1]);
        let mut curvature = 0.0f32;
        let mut count = 0.0f32;
        if i > 0 {
            curvature += turning[i];
            count += 1.0;
        }
        if i + 1 < samples.len().saturating_sub(1) {
            curvature += turning[i + 1];
            count += 1.0;
        }
        if count > 0.0 {
            curvature /= count;
        }
        let weight = (length * (1.0 + curvature_weight * curvature)).max(1.0e-4);
        weights.push(weight);
        total_weight += weight;
    }
    if !total_weight.is_finite() || total_weight <= 0.0 {
        return samples.to_vec();
    }

    let mut output: Vec<StrokeSample> = Vec::with_capacity(target_count);
    output.push(samples[0]);

    let step = total_weight / (target_count.saturating_sub(1) as f32);
    if !step.is_finite() || step <= 0.0 {
        return samples.to_vec();
    }

    let mut seg_index = 0usize;
    let mut seg_start = 0.0f32;
    let mut seg_end = weights[0];

    for sample_idx in 1..target_count.saturating_sub(1) {
        let target = step * sample_idx as f32;
        while target > seg_end && seg_index + 1 < weights.len() {
            seg_index += 1;
            seg_start = seg_end;
            seg_end += weights[seg_index];
        }

        let denom = (seg_end - seg_start).max(1.0e-6);
        let t = ((target - seg_start) / denom).clamp(0.0, 1.0);

        let p0 = if seg_index == 0 {
            samples[0]
        } else {
            samples[seg_index - 1]
        };
        let p1 = samples[seg_index];
        let p2 = samples[seg_index + 1];
        let p3 = if seg_index + 2 < samples.len() {
            samples[seg_index + 2]
        } else {
            samples[samples.len() - 1]
        };
        let mut pos = streamline_catmull_rom(p0, p1, p2, p3, t);
        pos.r = p1.r + (p2.r - p1.r) * t;
        output.push(pos);
    }

    output.push(samples[samples.len() - 1]);
    output
}

fn apply_streamline_samples(samples: &[StrokeSample], strength: f32) -> Vec<StrokeSample> {
    let strength = if strength.is_finite() {
        strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if strength <= 0.0001 || samples.len() < 3 {
        return samples.to_vec();
    }
    let eased = strength.powf(0.7);
    let passes = ((eased * 2.0).ceil() as usize).clamp(1, 3);
    let mut smoothed = streamline_resample(samples, samples.len());
    for _ in 1..passes {
        smoothed = streamline_resample(&smoothed, smoothed.len());
    }
    if smoothed.len() != samples.len() {
        return samples.to_vec();
    }
    let mut output: Vec<StrokeSample> = Vec::with_capacity(samples.len());
    for (orig, smooth) in samples.iter().zip(smoothed.iter()) {
        let x = orig.x + (smooth.x - orig.x) * eased;
        let y = orig.y + (smooth.y - orig.y) * eased;
        let blended_r = orig.r + (smooth.r - orig.r) * (eased * 0.5);
        let r = if blended_r.is_finite() {
            blended_r
        } else {
            orig.r
        };
        output.push(StrokeSample { x, y, r });
    }
    output
}

#[no_mangle]
pub extern "C" fn cpu_brush_apply_streamline(
    samples_ptr: *mut f32,
    samples_len: usize,
    strength: f32,
) -> u8 {
    if samples_ptr.is_null() || samples_len < 6 || samples_len % 3 != 0 {
        return 0;
    }
    let count = samples_len / 3;
    if count < 2 {
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(samples_ptr, samples_len) };
    let mut samples: Vec<StrokeSample> = Vec::with_capacity(count);
    for i in 0..count {
        let idx = i * 3;
        samples.push(StrokeSample {
            x: slice[idx],
            y: slice[idx + 1],
            r: slice[idx + 2],
        });
    }
    let smoothed = apply_streamline_samples(&samples, strength);
    if smoothed.len() != samples.len() {
        return 0;
    }
    for i in 0..count {
        let idx = i * 3;
        slice[idx] = smoothed[i].x;
        slice[idx + 1] = smoothed[i].y;
        slice[idx + 2] = smoothed[i].r;
    }
    1
}

pub struct CpuStreamlineResult {
    pub ok: bool,
    pub samples: Vec<f32>,
}

pub fn cpu_brush_apply_streamline_samples(
    mut samples: Vec<f32>,
    strength: f32,
) -> CpuStreamlineResult {
    let ok = cpu_brush_apply_streamline(samples.as_mut_ptr(), samples.len(), strength);
    CpuStreamlineResult {
        ok: ok != 0,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend::BrushBlendMode;
    use crate::brush_math::apply_hsv_jitter;

    // Reference the scalar, per-pixel reductions, including their rounding and
    // saturation threshold. Comparing only final ARGB hides small edge changes.
    fn reference_coverage(samples: impl Iterator<Item = f32>, accumulate: bool) -> f32 {
        if !accumulate {
            return samples.fold(0.0, f32::max);
        }
        let mut remain = 1.0;
        for a in samples {
            remain *= 1.0 - a;
            if remain <= 0.0001 {
                return 1.0;
            }
        }
        1.0 - remain
    }

    fn overlapping_points() -> impl Iterator<Item = BrushPoint> {
        (0..84).map(|i| BrushPoint {
            x: (i % 28) as f32 * 4.75 + (i / 28) as f32 * 0.375 - 1.5,
            y: 8.25 + (i % 3) as f32 * 0.25,
            radius: [0.3, 0.6, 0.601, 1.249, 1.25, 4.99, 5.0, 9.125, 21.0][i % 9],
            alpha: [1.0, 0.93, 0.025, 0.5, 0.12][i % 5],
            rot_sin: 0.0,
            rot_cos: 1.0,
        })
    }

    #[test]
    fn shared_row_stripes_preserve_old_ink_and_absolute_coordinates() {
        // Cross several eight-row work units, with an uneven last unit.
        let (width, height) = (384, 43);
        let source: Vec<u32> = (0..width * height).map(|p| p as u32).collect();
        let mut expected = source.clone();
        let mut saved = vec![Vec::new(); height];
        for y in [2, 9, 31, 41] {
            saved[y] = vec![0x77123456; width];
            expected[y * width..(y + 1) * width].copy_from_slice(&saved[y]);
        }
        let paint = |target: BrushTarget<'_>| {
            target.for_rows(width, 5, 40, width, |y, row, _| {
                for (x, px) in row.iter_mut().enumerate() {
                    *px ^= (y as u32) << 16 | x as u32;
                }
            });
        };
        for _ in 0..3 {
            paint(BrushTarget::Direct(&mut expected));
            paint(BrushTarget::Rows {
                source: &source,
                rows: &mut saved,
            });
            for (y, row) in saved.iter().enumerate() {
                assert_eq!(
                    row.is_empty(),
                    !(5..40).contains(&y) && !matches!(y, 2 | 41)
                );
                let range = y * width..(y + 1) * width;
                let actual = if row.is_empty() {
                    &source[range.clone()]
                } else {
                    row.as_slice()
                };
                assert_eq!(&expected[range], actual, "row {y}");
            }
        }
        assert!(source.iter().enumerate().all(|(i, &p)| i as u32 == p));
    }

    #[test]
    fn circle_spans_match_the_pixel_loop_in_stroke_order() {
        for (aa, soft) in [(0, 0.0), (1, 0.0), (2, 0.37), (9, 1.0)] {
            let stamps: Vec<_> = overlapping_points()
                .filter_map(|p| {
                    CircleStamp::from_point(&p, soft, antialias_feather(aa), aa, 128, 24)
                })
                .collect();
            let row: Vec<_> = (0..stamps.len()).rev().collect();
            for accumulate in [true, false] {
                assert!(circle_row_coverage(&stamps, &row[..2], 0, 127, 8.5, accumulate).is_none());
                assert!(circle_row_coverage(&stamps, &row, 0, 63, 8.5, accumulate).is_none());
                let sparse = [0, 11, 23];
                for (x0, x1, row) in [
                    (0, 127, row.as_slice()),
                    (13, 109, row.as_slice()),
                    (0, 127, &sparse),
                ] {
                    let spans = circle_row_coverage(&stamps, row, x0, x1, 8.5, accumulate).unwrap();
                    for (x, actual) in (x0..=x1).zip(spans) {
                        let alpha = row.iter().map(|&i| {
                            let s = &stamps[i];
                            let dx = x as f32 + 0.5 - s.x;
                            let dy = 8.5 - s.y;
                            s.coverage_at(dx, dy, dx * dx + dy * dy) * s.alpha
                        });
                        assert_eq!(
                            actual,
                            reference_coverage(alpha, accumulate),
                            "aa={aa} x={x}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn plain_square_matches_general_supersampling_at_edges_and_overlaps() {
        let points: Vec<_> = overlapping_points()
            .map(|p| BoundedPoint {
                p,
                alpha: p.alpha,
                min_x: 0,
                max_x: 127,
                min_y: 0,
                max_y: 23,
                masked: None,
            })
            .collect();
        assert!(points.iter().all(BoundedPoint::plain_square));
        let mut rotated = points[0];
        rotated.p.rot_sin = 0.001;
        assert!(!rotated.plain_square());
        let row: Vec<_> = (0..points.len()).rev().collect();
        for (aa, soft) in [(1, 0.0), (2, 0.37), (9, 1.0)] {
            let n = antialias_samples_per_axis(aa).min(MAX_GENERAL_SUPERSAMPLE_AXIS);
            let feather = antialias_feather(aa);
            for accumulate in [true, false] {
                for cy in [0.5, 8.5, 19.5] {
                    for x in 0..128 {
                        let mut sum = 0.0;
                        for j in 0..n {
                            for k in 0..n {
                                let sx = x as f32 + (k as f32 + 0.5) / n as f32;
                                let sy = cy - 0.5 + (j as f32 + 0.5) / n as f32;
                                let alpha = row.iter().map(|&i| {
                                    let p = points[i].p;
                                    let d = shape_distance_to_point(
                                        sx, sy, p.x, p.y, p.radius, 0.0, 1.0, 2,
                                    );
                                    brush_alpha(d, p.radius, soft, aa) * p.alpha
                                });
                                sum += reference_coverage(alpha, accumulate);
                            }
                        }
                        let expected = sum / (n * n) as f32;
                        let actual = if n == 2 {
                            square_coverage(
                                &points,
                                &row,
                                x,
                                cy,
                                feather,
                                soft,
                                accumulate,
                                [-0.25, 0.25],
                            )
                        } else {
                            square_coverage(
                                &points,
                                &row,
                                x,
                                cy,
                                feather,
                                soft,
                                accumulate,
                                [-0.375, -0.125, 0.125, 0.375],
                            )
                        };
                        assert_eq!(actual, expected, "aa={aa} x={x} cy={cy}");
                    }
                }
            }
        }
    }

    #[test]
    fn tighter_dab_bounds_only_skip_zero_coverage() {
        let mut seed = 0x41e2_u32;
        let mut sample = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.0
        };
        for i in 0..600 {
            let diameter = [0.03, 0.999, 1.0, 3.2, 9.999, 10.0, 14.5, 27.3][i % 8];
            let mut dab =
                BrushDab::simple_circle(sample() * 48.0 - 4.0, sample() * 40.0 - 4.0, diameter);
            dab.ratio = [1.0, 0.03, sample(), 0.7, 0.0001][i % 5];
            dab.softness = if i % 3 == 0 { 0.42 } else { 1.0 };
            let mask =
                EllipticalTipMask::new(diameter, dab.ratio, 1.0, 1.0, dab.softness, 2, i % 7 != 0);
            let bound = diameter * 0.5 + 2.5;
            let (left, right, top, bottom) = dab_bounds(&dab, true, bound, 40, 32);
            let (x0, x1, y0, y1) = dab_bounds(&dab, false, bound, 40, 32);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if x < left || x > right || y < top || y > bottom {
                        let dx = x as f32 + 0.5 - dab.x;
                        let dy = y as f32 + 0.5 - dab.y;
                        assert_eq!(mask.pixel_coverage(dx, dy, 0.0, 1.0), 0.0, "{dab:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn dab_bounds_keep_the_original_limits_for_transformed_or_degenerate_tips() {
        let base = BrushDab::simple_circle(35.5, 11.7, 16.0);
        for dab in [
            BrushDab { ratio: 0.0, ..base },
            BrushDab {
                ratio: 1e-9,
                ..base
            },
            BrushDab { spikes: 5, ..base },
            BrushDab {
                rot_sin: 1.0,
                rot_cos: 0.0,
                ..base
            },
            BrushDab { x: 66000.0, ..base },
            BrushDab {
                diameter: 70000.0,
                x: 42000.0,
                ..base
            },
        ] {
            let bound = dab.diameter * 0.5 + 2.0;
            let limits = |ellipse| dab_bounds(&dab, ellipse, bound, 100000, 100000);
            assert_eq!(limits(true), limits(false));
        }
    }

    struct FlatWashStore {
        width: usize,
        height: usize,
        before: Vec<u32>,
        cov: Vec<u8>,
    }

    impl FlatWashStore {
        fn from_pixels(pixels: &[u32], width: u32, height: u32) -> Self {
            let len = (width as usize) * (height as usize);
            let mut before = vec![0u32; len];
            before.copy_from_slice(&pixels[..len]);
            Self {
                width: width as usize,
                height: height as usize,
                before,
                cov: vec![0u8; len],
            }
        }
    }

    impl WashTileStore for FlatWashStore {
        fn tile_size(&self) -> u32 {
            self.width.max(self.height).max(1) as u32
        }

        fn tile_row_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u8])> {
            if tx != 0 || ty != 0 || ly >= self.height {
                return None;
            }
            let off = ly * self.width;
            Some((
                &self.before[off..off + self.width],
                &mut self.cov[off..off + self.width],
            ))
        }
    }

    #[test]
    fn test_masked_brush_four_modes_and_custom_mask() {
        let w = 48u32;
        let h = 48u32;
        let mut dab = BrushDab::simple_circle(24.0, 24.0, 28.0);
        dab.opacity = 1.0;
        dab.flow = 1.0;
        dab.seed = 12345;
        let color = 0xFFFF_0000;

        // Baseline without masked brush
        let mut base = vec![0u32; (w * h) as usize];
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut base,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras::default(),
        ));
        let center_idx = (24 * w + 24) as usize;
        let outer_idx = (24 * w + 34) as usize; // r=10px from center (inside main d=28, outside mask d=11.2)
        assert_eq!((base[center_idx] >> 24) & 0xff, 255);
        assert_eq!((base[outer_idx] >> 24) & 0xff, 255);

        // Mode 0 (Multiply) with smaller secondary circle (size_scale=0.4 -> d=11.2):
        // center stays opaque, outer ring is masked out to transparent
        let make_tip = |mode: u32, opacity: f32| MaskedBrushTip {
            shape: 0,
            custom_mask: None,
            size_scale: 0.4,
            hardness: 1.0,
            ratio: 1.0,
            rotation_rad: 0.0,
            rotation_jitter: 0.0,
            scatter: 0.0,
            blend_mode: mode,
            opacity,
        };

        let mut mul_buf = vec![0u32; (w * h) as usize];
        let extras_mul = BrushRenderExtras {
            masked_brush: Some(make_tip(0, 1.0)),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut mul_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_mul,
        ));
        assert_eq!((mul_buf[center_idx] >> 24) & 0xff, 255);
        assert_eq!((mul_buf[outer_idx] >> 24) & 0xff, 0);

        // Mode 1 (Subtract): center is carved out (0), outer ring remains opaque (255)!
        let mut sub_buf = vec![0u32; (w * h) as usize];
        let extras_sub = BrushRenderExtras {
            masked_brush: Some(make_tip(1, 1.0)),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut sub_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_sub,
        ));
        assert_eq!((sub_buf[center_idx] >> 24) & 0xff, 0);
        assert_eq!((sub_buf[outer_idx] >> 24) & 0xff, 255);

        // Mode 2 (Darken) at opacity=0.5 vs Mode 3 (AlphaDarken) at opacity=0.5 on soft coverage:
        // Verify all 4 modes produce valid modulated alphas and opacity=0 is exact identity.
        let mut darken_buf = vec![0u32; (w * h) as usize];
        let extras_darken = BrushRenderExtras {
            masked_brush: Some(make_tip(2, 0.5)),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut darken_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_darken,
        ));
        let outer_a_darken = (darken_buf[outer_idx] >> 24) & 0xff;
        assert!(
            outer_a_darken > 100 && outer_a_darken < 160,
            "darken outer alpha={outer_a_darken}"
        );

        let mut ad_buf = vec![0u32; (w * h) as usize];
        let extras_ad = BrushRenderExtras {
            masked_brush: Some(make_tip(3, 0.5)),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut ad_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_ad,
        ));
        let outer_a_ad = (ad_buf[outer_idx] >> 24) & 0xff;
        assert!(
            outer_a_ad > 100 && outer_a_ad < 160,
            "alpha_darken outer alpha={outer_a_ad}"
        );

        // Opacity = 0 is exact identity with baseline
        let mut id_buf = vec![0u32; (w * h) as usize];
        let extras_zero = BrushRenderExtras {
            masked_brush: Some(make_tip(0, 0.0)),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut id_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_zero,
        ));
        assert_eq!(id_buf, base);

        // Single-channel 4x4 quadrant custom mask on MaskedBrushTip:
        // top-left 2x2 = 255, top-right 2x2 = 0, bottom-left 2x2 = 0, bottom-right 2x2 = 255
        let mask_1ch: [u8; 16] = [
            255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255,
        ];
        let mut cm_buf = vec![0u32; (w * h) as usize];
        let extras_cm = BrushRenderExtras {
            masked_brush: Some(MaskedBrushTip {
                shape: 0,
                custom_mask: Some((4, 4, &mask_1ch)),
                size_scale: 1.0,
                hardness: 1.0,
                ratio: 1.0,
                rotation_rad: 0.0,
                rotation_jitter: 0.0,
                scatter: 0.0,
                blend_mode: 0,
                opacity: 1.0,
            }),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut cm_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_cm,
        ));
        let tl_a = (cm_buf[(18 * w + 18) as usize] >> 24) & 0xff;
        let tr_a = (cm_buf[(18 * w + 30) as usize] >> 24) & 0xff;
        assert!(
            tl_a > 220 && tr_a < 35,
            "1ch custom mask should modulate quadrants: tl={tl_a}, tr={tr_a}"
        );

        // Two-channel custom mask (hard/soft interleaved) works identically when hardness=1.0
        let mut mask_2ch = Vec::with_capacity(32);
        for &v in &mask_1ch {
            mask_2ch.push(v);
            mask_2ch.push(v / 2);
        }
        let mut cm2_buf = vec![0u32; (w * h) as usize];
        let extras_cm2 = BrushRenderExtras {
            masked_brush: Some(MaskedBrushTip {
                shape: 0,
                custom_mask: Some((4, 4, &mask_2ch)),
                size_scale: 1.0,
                hardness: 1.0,
                ratio: 1.0,
                rotation_rad: 0.0,
                rotation_jitter: 0.0,
                scatter: 0.0,
                blend_mode: 0,
                opacity: 1.0,
            }),
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut cm2_buf,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_cm2,
        ));
        assert_eq!(cm2_buf, cm_buf);
    }

    #[test]
    fn test_pattern_texture_three_modes_and_invert() {
        let w = 32u32;
        let h = 32u32;
        // 4x4 striped pattern: left 2 cols = 255 (paper peak), right 2 cols = 0 (paper valley)
        let mut pat_gray = vec![0u8; 16];
        for y in 0..4 {
            for x in 0..4 {
                pat_gray[y * 4 + x] = if x < 2 { 255 } else { 0 };
            }
        }
        let dab = BrushDab::simple_circle(16.0, 16.0, 24.0);
        let color = 0xFF20_80FF;

        // Strength = 0 must match no-pattern baseline identically
        let mut no_pat = vec![0u32; (w * h) as usize];
        let mut zero_pat = vec![0u32; (w * h) as usize];
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut no_pat,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras::default(),
        ));
        let pat_zero = PatternTexture {
            width: 4,
            height: 4,
            gray: &pat_gray,
            scale: 2.0,
            strength: 0.0,
            mode: 2,
            invert: false,
            offset_x: 0.0,
            offset_y: 0.0,
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut zero_pat,
            w,
            h,
            &[dab],
            color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras {
                pattern: Some(pat_zero),
                ..Default::default()
            },
        ));
        assert_eq!(zero_pat, no_pat);

        // Test all 3 modes at strength=1.0: peaks (x=16 -> u=8.25 -> col 0) > valleys (x=20 -> u=10.25 -> col 2)
        let peak_idx = (16 * w + 16) as usize;
        let valley_idx = (16 * w + 20) as usize;
        for mode in 0..=2u32 {
            let mut buf = vec![0u32; (w * h) as usize];
            let pat = PatternTexture {
                width: 4,
                height: 4,
                gray: &pat_gray,
                scale: 2.0,
                strength: 1.0,
                mode,
                invert: false,
                offset_x: 0.0,
                offset_y: 0.0,
            };
            assert!(cpu_brush_draw_dabs_buildup_ex(
                &mut buf,
                w,
                h,
                &[dab],
                color,
                1.0,
                0,
                1,
                false,
                None,
                None,
                false,
                10.0,
                0.5,
                0.0,
                0.0,
                0,
                None,
                &BrushRenderExtras {
                    pattern: Some(pat),
                    ..Default::default()
                },
            ));
            let peak_a = (buf[peak_idx] >> 24) & 0xff;
            let valley_a = (buf[valley_idx] >> 24) & 0xff;
            assert!(
                peak_a >= 240 && valley_a <= 20,
                "pattern mode {mode} failed: peak_a={peak_a}, valley_a={valley_a}"
            );

            // Inverted pattern swaps peak and valley!
            let mut inv_buf = vec![0u32; (w * h) as usize];
            let inv_pat = PatternTexture {
                invert: true,
                ..pat
            };
            assert!(cpu_brush_draw_dabs_buildup_ex(
                &mut inv_buf,
                w,
                h,
                &[dab],
                color,
                1.0,
                0,
                1,
                false,
                None,
                None,
                false,
                10.0,
                0.5,
                0.0,
                0.0,
                0,
                None,
                &BrushRenderExtras {
                    pattern: Some(inv_pat),
                    ..Default::default()
                },
            ));
            let inv_peak_a = (inv_buf[peak_idx] >> 24) & 0xff;
            let inv_valley_a = (inv_buf[valley_idx] >> 24) & 0xff;
            assert!(
                inv_valley_a >= 240 && inv_peak_a <= 20,
                "inverted pattern mode {mode} failed: peak_a={inv_peak_a}, valley_a={inv_valley_a}"
            );
        }
    }

    #[test]
    fn selection_coverage_scales_paint_and_erase_once_per_wash_stroke() {
        // Exercise every coverage value, including 1 (the lightest possible edge).
        let selection: Vec<u8> = (0..=255).collect();
        let mask = Some(selection.as_slice());
        let dab = BrushDab::simple_circle(128.0, 0.5, 512.0);
        for erase in [false, true] {
            let initial = vec![if erase { 0xFF12_3456 } else { 0 }; 256];
            let expected: Vec<u8> = selection
                .iter()
                .map(|&a| if erase { 255 - a } else { a })
                .collect();
            let alpha = |pixels: &[u32]| pixels.iter().map(|p| (p >> 24) as u8).collect::<Vec<_>>();
            let mut build = initial.clone();
            assert!(cpu_brush_draw_dabs_buildup(
                &mut build,
                256,
                1,
                &[dab],
                0xFF12_3456,
                1.0,
                0,
                3,
                erase,
                None,
                mask,
                false,
                0.0,
                0.0,
                0.0,
                0.0,
                0,
            ));
            assert_eq!(alpha(&build), expected);

            let mut pixels = initial;
            let mut wash = FlatBrushWashStore::from_pixels(&pixels, 256, 1);
            for _ in 0..2 {
                assert!(cpu_brush_draw_dabs_wash(
                    &mut pixels,
                    256,
                    1,
                    &[dab; 4],
                    0xFF12_3456,
                    1.0,
                    0,
                    3,
                    erase,
                    true,
                    None,
                    mask,
                    false,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0,
                    &mut wash,
                ));
                assert_eq!(alpha(&pixels), expected);
            }
        }
    }

    #[test]
    fn selection_coverage_modulates_single_and_overlapping_stamps() {
        let mask: &[u8] = &[0, 1, 64, 128, 192, 254, 255];
        for shape in [0, 1] {
            let point =
                cpu_brush_single_stamp_point(3.5, 0.5, 16.0, shape, false, 0, 0.0, false, false);
            let mut wash_pixels = vec![0; mask.len()];
            let mut wash = FlatWashStore::from_pixels(&wash_pixels, 7, 1);
            for points in [&[point][..], &[point, point][..]] {
                let mut direct = vec![0; mask.len()];
                assert!(cpu_brush_draw_points(
                    &mut direct,
                    7,
                    1,
                    points,
                    0xFFFF_FFFF,
                    shape,
                    1,
                    0.0,
                    false,
                    true,
                    None,
                    Some(mask),
                    false,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0,
                ));
                assert!(cpu_brush_draw_points_wash(
                    &mut wash_pixels,
                    7,
                    1,
                    points,
                    0xFFFF_FFFF,
                    shape,
                    1,
                    0.0,
                    false,
                    None,
                    Some(mask),
                    false,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0,
                    &mut wash,
                ));
                assert_eq!(direct, wash_pixels);
                for (&pixel, &coverage) in direct.iter().zip(mask) {
                    assert_eq!((pixel >> 24) as u8, coverage);
                }
            }
        }
    }

    #[test]
    fn plain_wash_matches_the_masked_loop_in_pixels_and_alpha() {
        let (w, h) = (37, 31);
        let all = vec![255; (w * h) as usize];
        let dabs: Vec<_> = (0..47)
            .map(|i| {
                let angle = if i % 3 == 0 { i as f32 * 0.17 } else { 0.0 };
                BrushDab {
                    opacity: [0.13, 0.9, 1.0, 0.5][i % 4],
                    flow: [1.0, 0.7, 0.05][i % 3],
                    ratio: [1.0, 0.33][i % 2],
                    hfade: if i % 5 == 0 { 0.5 } else { 1.0 },
                    rot_sin: angle.sin(),
                    rot_cos: angle.cos(),
                    ..BrushDab::simple_circle(
                        i as f32 * 0.875 - 2.0,
                        11.4 + angle.sin(),
                        [0.9, 7.4, 18.0][i % 3],
                    )
                }
            })
            .collect();
        for erase in [true, false] {
            for creamy in [true, false] {
                for aa in [0, 3] {
                    let draw = |selection: Option<&[u8]>| {
                        let mut px: Vec<_> = (0..w * h)
                            .map(|i: u32| i.wrapping_mul(0x5abe_9101))
                            .collect();
                        let mut wash = FlatBrushWashStore::from_pixels(&px, w, h);
                        assert!(cpu_brush_draw_dabs_wash_ex(
                            &mut px,
                            w,
                            h,
                            &dabs,
                            0xc0a8_f290,
                            0.81,
                            0,
                            aa,
                            erase,
                            creamy,
                            None,
                            selection,
                            false,
                            10.0,
                            0.5,
                            0.0,
                            0.0,
                            0,
                            None,
                            &BrushRenderExtras::default(),
                            &mut wash,
                        ));
                        assert!(wash.alpha16.iter().any(|a| *a > 0));
                        (px, wash.alpha16, wash.average_opacity)
                    };
                    assert_eq!(draw(None), draw(Some(&all)));
                }
            }
        }
    }

    #[test]
    fn test_wash_and_buildup_blend_mode_consistency_and_alpha_lock() {
        let w = 32u32;
        let h = 32u32;
        // Left half opaque warm gray, right half transparent (alpha=0)
        let mut bg = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..16 {
                bg[(y * w + x) as usize] = 0xC0B4_783C; // alpha=192
            }
        }
        let dab = BrushDab::simple_circle(16.0, 16.0, 20.0);
        let brush_color = 0xFF64_C896;

        for mode in [
            BrushBlendMode::Normal.as_u8(),
            BrushBlendMode::Multiply.as_u8(),
            BrushBlendMode::Screen.as_u8(),
            BrushBlendMode::Overlay.as_u8(),
            BrushBlendMode::Difference.as_u8(),
            BrushBlendMode::Color.as_u8(),
        ] {
            let extras = BrushRenderExtras {
                blend_mode: mode,
                alpha_lock: false,
                ..Default::default()
            };
            let mut wash_px = bg.clone();
            let mut store = FlatBrushWashStore::from_pixels(&wash_px, w, h);
            assert!(cpu_brush_draw_dabs_wash_ex(
                &mut wash_px,
                w,
                h,
                &[dab],
                brush_color,
                0.75,
                0,
                1,
                false,
                true,
                None,
                None,
                false,
                10.0,
                0.5,
                0.0,
                0.0,
                0,
                None,
                &extras,
                &mut store,
            ));

            let mut buildup_px = bg.clone();
            assert!(cpu_brush_draw_dabs_buildup_ex(
                &mut buildup_px,
                w,
                h,
                &[dab],
                brush_color,
                0.75,
                0,
                1,
                false,
                None,
                None,
                false,
                10.0,
                0.5,
                0.0,
                0.0,
                0,
                None,
                &extras,
            ));

            // For a single dab at flow=1.0, Wash and BuildUp must produce identical pixels!
            assert_eq!(
                wash_px, buildup_px,
                "Wash vs BuildUp mismatch on blend mode {mode}"
            );
        }

        // Alpha Lock test on Wash + BuildUp + Erase
        let locked_extras = BrushRenderExtras {
            blend_mode: BrushBlendMode::Multiply.as_u8(),
            alpha_lock: true,
            ..Default::default()
        };
        let mut locked_wash = bg.clone();
        let mut store = FlatBrushWashStore::from_pixels(&locked_wash, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut locked_wash,
            w,
            h,
            &[dab],
            brush_color,
            1.0,
            0,
            1,
            false,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &locked_extras,
            &mut store,
        ));
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                assert_eq!(
                    (locked_wash[idx] >> 24) & 0xff,
                    (bg[idx] >> 24) & 0xff,
                    "Alpha Lock violated at ({x},{y})"
                );
            }
        }
        // Verify left-side RGB actually changed under Multiply
        assert_ne!(
            locked_wash[(16 * w + 12) as usize],
            bg[(16 * w + 12) as usize]
        );

        // Erase under Alpha Lock must leave pixels 100% untouched
        let mut erase_locked = bg.clone();
        let mut store_e = FlatBrushWashStore::from_pixels(&erase_locked, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut erase_locked,
            w,
            h,
            &[dab],
            0xFFFF_FFFF,
            1.0,
            0,
            1,
            true,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &locked_extras,
            &mut store_e,
        ));
        assert_eq!(erase_locked, bg);
    }

    #[test]
    fn test_per_dab_hsv_jitter_in_wash_and_buildup() {
        let w = 48u32;
        let h = 24u32;
        let mut d0 = BrushDab::simple_circle(16.0, 12.0, 14.0);
        let mut d1 = BrushDab::simple_circle(28.0, 12.0, 14.0);
        d0.opacity = 0.5;
        d1.opacity = 0.5;
        let base_color = 0xFFFF_0000; // pure red
        let c0 = apply_hsv_jitter(base_color, 0.0, 0.0, 0.0); // red
        let c1 = apply_hsv_jitter(base_color, 240.0, 0.0, 0.0); // blue

        // Wash mode with per-dab colors: left dab red, right dab blue, overlap never exceeds 0.5 Wash alpha cap
        let mut wash_px = vec![0u32; (w * h) as usize];
        let mut store = FlatBrushWashStore::from_pixels(&wash_px, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut wash_px,
            w,
            h,
            &[d0, d1],
            base_color,
            1.0,
            0,
            1,
            false,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            Some(&[c0, c1]),
            &BrushRenderExtras::default(),
            &mut store,
        ));

        let left_px = wash_px[(12 * w + 12) as usize];
        let right_px = wash_px[(12 * w + 32) as usize];
        let mid_px = wash_px[(12 * w + 22) as usize];
        assert!(
            ((left_px >> 16) & 0xff) > 200 && (left_px & 0xff) < 30,
            "left should be red: {left_px:#010x}"
        );
        assert!(
            (right_px & 0xff) > 200 && ((right_px >> 16) & 0xff) < 30,
            "right should be blue: {right_px:#010x}"
        );
        let mid_a = (mid_px >> 24) & 0xff;
        assert!(
            mid_a <= 130,
            "Wash alpha cap violated in overlap: alpha={mid_a}"
        );

        // BuildUp mode with per-dab colors
        let mut buildup_px = vec![0u32; (w * h) as usize];
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buildup_px,
            w,
            h,
            &[d0, d1],
            base_color,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            Some(&[c0, c1]),
            &BrushRenderExtras::default(),
        ));
        let b_left = buildup_px[(12 * w + 12) as usize];
        let b_right = buildup_px[(12 * w + 32) as usize];
        assert!(((b_left >> 16) & 0xff) > 200 && (b_left & 0xff) < 30);
        assert!((b_right & 0xff) > 200 && ((b_right >> 16) & 0xff) < 30);
    }

    #[test]
    fn test_points_wash_ex_points_ex_and_spray_ex_blend_and_alpha_lock() {
        let w = 32u32;
        let h = 32u32;
        let mut bg = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..16 {
                bg[(y * w + x) as usize] = 0xFF80_8080;
            }
        }
        let pt = StampPoint {
            x: 16.0,
            y: 16.0,
            radius: 8.0,
            alpha: 1.0,
            rot_sin: 0.0,
            rot_cos: 1.0,
        };
        let extras = BrushRenderExtras {
            blend_mode: BrushBlendMode::Multiply.as_u8(),
            alpha_lock: true,
            ..Default::default()
        };

        // cpu_brush_draw_points_wash_ex
        let mut p_wash = bg.clone();
        let mut store = FlatWashStore::from_pixels(&p_wash, w, h);
        assert!(cpu_brush_draw_points_wash_ex(
            &mut p_wash,
            w,
            h,
            &[pt],
            0xFFFF_0000,
            0,
            1,
            0.0,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            &extras,
            &mut store,
        ));
        assert_eq!(p_wash[(16 * w + 20) as usize], 0); // transparent side locked
        let hit = p_wash[(16 * w + 12) as usize];
        assert_eq!(hit, 0xFF80_0000); // Multiply(128,128,128 with 255,0,0) = (128,0,0)

        // cpu_brush_draw_points_ex
        let mut p_direct = bg.clone();
        assert!(cpu_brush_draw_points_ex(
            &mut p_direct,
            w,
            h,
            &[pt],
            0xFFFF_0000,
            0,
            1,
            0.0,
            false,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            &extras,
        ));
        assert_eq!(p_direct[(16 * w + 20) as usize], 0);
        assert_eq!(p_direct[(16 * w + 12) as usize], 0xFF80_0000);

        // cpu_brush_draw_spray_ex
        let spray_pts = [16.0f32, 16.0, 8.0, 1.0];
        let mut p_spray = bg.clone();
        assert!(cpu_brush_draw_spray_ex(
            &mut p_spray,
            w,
            h,
            &spray_pts,
            0xFFFF_0000,
            0,
            1,
            0.0,
            false,
            true,
            None,
            BrushBlendMode::Multiply.as_u8(),
            true,
        ));
        assert_eq!(p_spray[(16 * w + 20) as usize], 0);
        assert_eq!(p_spray[(16 * w + 12) as usize], 0xFF80_0000);
    }

    #[test]
    fn smudge_resampling_preserves_straight_color_and_clears_hidden_rgb() {
        for alpha in 0..=255u32 {
            let p = alpha << 24 | 0x00e2_1a93;
            let expected = if alpha == 0 { 0 } else { p };
            let sample = |x, y| if (x, y) == (1, 1) { p } else { 0x8874_32ba };
            assert_eq!(sample_argb_bilinear(sample, 3, 3, 1.0, 1.0), expected);
            assert_eq!(sample_argb_bilinear(|_, _| p, 2, 2, 0.37, 0.61), expected);
        }
        // Neighbouring transparent RGB must not tint a partially covered sample.
        let edge = |x, _| if x == 0 { 0xffff_0000 } else { 0x0000_00ff };
        assert_eq!(sample_argb_bilinear(edge, 2, 1, 0.5, 0.0), 0x80ff_0000);
    }

    #[test]
    fn test_smudge_smearing_smooth_gradient_across_color_boundary() {
        let w = 80u32;
        let h = 32u32;
        let mut bg = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                bg[(y * w + x) as usize] = if x < 32 { 0xFFFF_0000 } else { 0xFF00_00FF };
            }
        }
        let dabs: Vec<BrushDab> = (0..10)
            .map(|i| BrushDab::simple_circle(22.0 + i as f32 * 4.0, 16.0, 14.0))
            .collect();
        let params = SmudgeBrushParams {
            smudge_rate: 0.8,
            color_rate: 0.0,
            dulling: false,
            overlay: false,
        };

        // Single-batch render
        let mut pixels_batch = bg.clone();
        let mut state_batch = SmudgeStrokeState::default();
        assert!(cpu_brush_draw_smudge(
            &mut pixels_batch,
            w,
            h,
            &dabs,
            0xFF00_FF00,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            params,
            None,
            &mut state_batch,
        ));
        assert!(state_batch.initialized);

        // Incremental 1-dab-per-call render with shared state must match bit-for-bit
        let mut pixels_inc = bg.clone();
        let mut state_inc = SmudgeStrokeState::default();
        for dab in &dabs {
            assert!(cpu_brush_draw_smudge(
                &mut pixels_inc,
                w,
                h,
                &[*dab],
                0xFF00_FF00,
                1.0,
                0,
                1,
                None,
                None,
                &BrushRenderExtras::default(),
                params,
                None,
                &mut state_inc,
            ));
        }
        assert_eq!(pixels_batch, pixels_inc);

        // Verify smooth red-to-blue smear dragged into the right (blue) half
        let r_at = |x: u32| ((pixels_batch[(16 * w + x) as usize] >> 16) & 0xff) as i32;
        let b_at = |x: u32| (pixels_batch[(16 * w + x) as usize] & 0xff) as i32;
        let a_at = |x: u32| (pixels_batch[(16 * w + x) as usize] >> 24) & 0xff;
        assert_eq!(a_at(34), 255);
        assert_eq!(a_at(42), 255);
        assert!(
            r_at(34) > 120 && r_at(34) > r_at(40) && r_at(40) > r_at(48) && r_at(48) > 10,
            "Expected monotonic red smear decay: r(34)={}, r(40)={}, r(48)={}",
            r_at(34),
            r_at(40),
            r_at(48)
        );
        assert!(
            b_at(34) < b_at(40) && b_at(40) < b_at(48) && b_at(70) == 255,
            "Expected monotonic blue rise: b(34)={}, b(40)={}, b(48)={}",
            b_at(34),
            b_at(40),
            b_at(48)
        );

        // Verify oversized brush diameter caps local buffer dimension at <= 128
        let mut big_state = SmudgeStrokeState::default();
        let big_dab = BrushDab::simple_circle(40.0, 16.0, 320.0);
        let mut big_px = bg.clone();
        assert!(cpu_brush_draw_smudge(
            &mut big_px,
            w,
            h,
            &[big_dab],
            0xFFFF_FFFF,
            1.0,
            0,
            1,
            None,
            None,
            &BrushRenderExtras::default(),
            params,
            None,
            &mut big_state,
        ));
        assert!(
            big_state.width <= MAX_SMUDGE_BUFFER_DIM && big_state.height <= MAX_SMUDGE_BUFFER_DIM
        );
    }

    #[test]
    fn test_smudge_dulling_smooth_blend_preserves_tip_shape() {
        let w = 64u32;
        let h = 48u32;
        let mut bg = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                bg[(y * w + x) as usize] = if x < 28 { 0xFFFF_0000 } else { 0xFF00_00FF };
            }
        }
        // Build a 2-channel 4x4 top-half-only custom mask to verify Dulling preserves exact tip silhouette.
        let mut top_mask_2ch = Vec::with_capacity(4 * 4 * 2);
        for y in 0..4 {
            for _x in 0..4 {
                let v = if y < 2 { 255u8 } else { 0u8 };
                top_mask_2ch.push(v);
                top_mask_2ch.push(v);
            }
        }

        let dabs = [
            BrushDab::simple_circle(20.0, 24.0, 16.0),
            BrushDab::simple_circle(28.0, 24.0, 16.0),
            BrushDab::simple_circle(36.0, 24.0, 16.0),
        ];
        let params = SmudgeBrushParams {
            smudge_rate: 0.75,
            color_rate: 0.0,
            dulling: true,
            overlay: false,
        };
        let mut px = bg.clone();
        let mut state = SmudgeStrokeState::default();
        assert!(cpu_brush_draw_smudge(
            &mut px,
            w,
            h,
            &dabs,
            0xFF00_FF00,
            1.0,
            0,
            1,
            Some((4, 4, &top_mask_2ch)),
            None,
            &BrushRenderExtras::default(),
            params,
            None,
            &mut state,
        ));
        assert!(state.initialized);

        // Top half of dab 2 (y=19, x=36) was painted with mixed red+blue dull color
        let blended = px[(19 * w + 36) as usize];
        let br = (blended >> 16) & 0xff;
        let bb = blended & 0xff;
        assert!(
            br > 60 && bb > 60,
            "Dulling should blend red and blue in top half: pixel={blended:#010x}"
        );
        // Bottom half of dab 2 (y=29, x=36) was masked out -> remains untouched pure blue!
        assert_eq!(
            px[(29 * w + 36) as usize],
            0xFF00_00FF,
            "Dulling must preserve custom tip silhouette"
        );
    }

    #[test]
    fn test_smudge_transparent_canvas_with_color_rate_paints_foreground() {
        let w = 48u32;
        let h = 32u32;
        let fg = 0xFF20_A0FF;
        let dabs = [
            BrushDab::simple_circle(16.0, 16.0, 14.0),
            BrushDab::simple_circle(24.0, 16.0, 14.0),
            BrushDab::simple_circle(32.0, 16.0, 14.0),
        ];

        for dulling in [false, true] {
            // With color_rate > 0 on empty transparent canvas -> must visibly paint foreground!
            let mut px = vec![0u32; (w * h) as usize];
            let mut state = SmudgeStrokeState::default();
            let params = SmudgeBrushParams {
                smudge_rate: 0.7,
                color_rate: 0.5,
                dulling,
                overlay: false,
            };
            assert!(cpu_brush_draw_smudge(
                &mut px,
                w,
                h,
                &dabs,
                fg,
                1.0,
                0,
                1,
                None,
                None,
                &BrushRenderExtras::default(),
                params,
                None,
                &mut state,
            ));
            for x in [16u32, 24, 32] {
                let p = px[(16 * w + x) as usize];
                let a = (p >> 24) & 0xff;
                let r = (p >> 16) & 0xff;
                let g = (p >> 8) & 0xff;
                let b = p & 0xff;
                assert!(
                    a >= 110 && r <= 40 && g >= 145 && b >= 240,
                    "dulling={dulling} failed to paint fg on transparent canvas at x={x}: {p:#010x}"
                );
            }

            // With color_rate == 0 on empty transparent canvas -> stays transparent
            let mut empty_px = vec![0u32; (w * h) as usize];
            let mut empty_state = SmudgeStrokeState::default();
            let pure_smudge = SmudgeBrushParams {
                smudge_rate: 0.8,
                color_rate: 0.0,
                dulling,
                overlay: false,
            };
            assert!(cpu_brush_draw_smudge(
                &mut empty_px,
                w,
                h,
                &dabs,
                fg,
                1.0,
                0,
                1,
                None,
                None,
                &BrushRenderExtras::default(),
                pure_smudge,
                None,
                &mut empty_state,
            ));
            assert!(empty_px.iter().all(|&p| p == 0));
        }
    }

    #[test]
    fn test_smudge_overlay_backdrop_and_alpha_lock() {
        let w = 64u32;
        let h = 32u32;
        let mut backdrop = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                backdrop[(y * w + x) as usize] = if x < 32 { 0xFFFF_0000 } else { 0xFF00_00FF };
            }
        }
        let dabs = [
            BrushDab::simple_circle(22.0, 16.0, 14.0),
            BrushDab::simple_circle(30.0, 16.0, 14.0),
            BrushDab::simple_circle(38.0, 16.0, 14.0),
        ];

        // 1) Overlay backdrop cross-layer sampling onto an empty active layer (both Smearing & Dulling)
        for dulling in [false, true] {
            let mut layer = vec![0u32; (w * h) as usize];
            let mut state = SmudgeStrokeState::default();
            let params = SmudgeBrushParams {
                smudge_rate: 0.8,
                color_rate: 0.0,
                dulling,
                overlay: true,
            };
            assert!(cpu_brush_draw_smudge(
                &mut layer,
                w,
                h,
                &dabs,
                0xFF00_FF00,
                1.0,
                0,
                1,
                None,
                None,
                &BrushRenderExtras::default(),
                params,
                Some(&backdrop),
                &mut state,
            ));
            let p_left = layer[(16 * w + 22) as usize];
            let p_right = layer[(16 * w + 38) as usize];
            assert!(
                ((p_left >> 24) & 0xff) > 150 && ((p_left >> 16) & 0xff) > 200,
                "overlay dulling={dulling} should sample red from backdrop: {p_left:#010x}"
            );
            assert!(
                ((p_right >> 24) & 0xff) > 150 && ((p_right >> 16) & 0xff) > 80,
                "overlay dulling={dulling} should drag red across to x=38: {p_right:#010x}"
            );

            // With overlay=false, backdrop is ignored and empty layer stays empty
            let mut no_ov = vec![0u32; (w * h) as usize];
            let mut no_ov_state = SmudgeStrokeState::default();
            assert!(cpu_brush_draw_smudge(
                &mut no_ov,
                w,
                h,
                &dabs,
                0xFF00_FF00,
                1.0,
                0,
                1,
                None,
                None,
                &BrushRenderExtras::default(),
                SmudgeBrushParams {
                    overlay: false,
                    ..params
                },
                Some(&backdrop),
                &mut no_ov_state,
            ));
            assert!(no_ov.iter().all(|&p| p == 0));
        }

        // 2) Alpha Lock protection: top half opaque (red left / blue right), bottom half transparent
        let mut half_bg = vec![0u32; (w * h) as usize];
        for y in 0..16 {
            for x in 0..w {
                half_bg[(y * w + x) as usize] = if x < 32 { 0xC0FF_0000 } else { 0xC000_00FF };
            }
        }
        let locked_extras = BrushRenderExtras {
            alpha_lock: true,
            ..Default::default()
        };
        for dulling in [false, true] {
            let mut px = half_bg.clone();
            let mut state = SmudgeStrokeState::default();
            let params = SmudgeBrushParams {
                smudge_rate: 0.8,
                color_rate: 0.3,
                dulling,
                overlay: false,
            };
            assert!(cpu_brush_draw_smudge(
                &mut px,
                w,
                h,
                &dabs,
                0xFF00_FF00,
                1.0,
                0,
                1,
                None,
                None,
                &locked_extras,
                params,
                None,
                &mut state,
            ));
            for i in 0..px.len() {
                assert_eq!(
                    (px[i] >> 24) & 0xff,
                    (half_bg[i] >> 24) & 0xff,
                    "Smudge dulling={dulling} violated alpha_lock at pixel {i}"
                );
            }
            // Verify opaque region RGB actually blended
            assert_ne!(px[(14 * w + 34) as usize], half_bg[(14 * w + 34) as usize]);
        }
    }

    #[test]
    fn test_rgba_tip_colored_stamp_wash_and_buildup() {
        let w = 48u32;
        let h = 48u32;
        // 4x4 straight ARGB8888 colored brush tip:
        // TL = red, TR = green, BL = blue, BR = transparent
        const R: u32 = 0xFFFF_0000;
        const G: u32 = 0xFF00_FF00;
        const B: u32 = 0xFF00_00FF;
        const T: u32 = 0x0000_0000;
        let tip_px: [u32; 16] = [R, R, G, G, R, R, G, G, B, B, T, T, B, B, T, T];
        let dab = BrushDab::simple_circle(24.0, 24.0, 24.0);
        let extras = BrushRenderExtras {
            rgba_tip: Some((4, 4, &tip_px)),
            ..Default::default()
        };

        // BuildUp mode
        let mut buildup = vec![0u32; (w * h) as usize];
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buildup,
            w,
            h,
            &[dab],
            0xFF10_1010, // should be superseded by rgba_tip pixel RGB
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras,
        ));

        // Wash mode
        let mut wash = vec![0u32; (w * h) as usize];
        let mut store = FlatBrushWashStore::from_pixels(&wash, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut wash,
            w,
            h,
            &[dab],
            0xFF10_1010,
            1.0,
            0,
            1,
            false,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras,
            &mut store,
        ));

        for (label, buf) in [("buildup", &buildup), ("wash", &wash)] {
            let tl = buf[(16 * w + 16) as usize];
            let tr = buf[(16 * w + 31) as usize];
            let bl = buf[(31 * w + 16) as usize];
            let br = buf[(31 * w + 31) as usize];
            assert!(
                ((tl >> 24) & 0xff) >= 240
                    && ((tl >> 16) & 0xff) >= 240
                    && ((tl >> 8) & 0xff) <= 15,
                "{label} TL should be red: {tl:#010x}"
            );
            assert!(
                ((tr >> 24) & 0xff) >= 240
                    && ((tr >> 8) & 0xff) >= 240
                    && ((tr >> 16) & 0xff) <= 15,
                "{label} TR should be green: {tr:#010x}"
            );
            assert!(
                ((bl >> 24) & 0xff) >= 240 && (bl & 0xff) >= 240 && ((bl >> 16) & 0xff) <= 15,
                "{label} BL should be blue: {bl:#010x}"
            );
            assert_eq!(
                (br >> 24) & 0xff,
                0,
                "{label} BR should remain transparent: {br:#010x}"
            );
        }

        // Pattern modulation applies to rgba_tip coverage as well
        let zero_pat = vec![0u8; 16];
        let extras_pat = BrushRenderExtras {
            rgba_tip: Some((4, 4, &tip_px)),
            pattern: Some(PatternTexture {
                width: 4,
                height: 4,
                gray: &zero_pat,
                scale: 1.0,
                strength: 1.0,
                mode: 0,
                invert: false,
                offset_x: 0.0,
                offset_y: 0.0,
            }),
            ..Default::default()
        };
        let mut pat_buf = vec![0u32; (w * h) as usize];
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut pat_buf,
            w,
            h,
            &[dab],
            0xFFFF_FFFF,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_pat,
        ));
        assert!(pat_buf.iter().all(|&p| p == 0));
    }

    #[test]
    fn test_gih_extra_masks_incremental_random_angular_modes() {
        // 4 rotation-invariant 2-channel 4x4 frames with distinct uniform intensities:
        // frame 0 = 60, frame 1 = 125, frame 2 = 190, frame 3 = 255
        let make_const_2ch = |val: u8| -> Vec<u8> { vec![val; 4 * 4 * 2] };
        let f0 = make_const_2ch(60);
        let f1 = make_const_2ch(125);
        let f2 = make_const_2ch(190);
        let f3 = make_const_2ch(255);
        let frames: [(u32, u32, &[u8]); 4] = [(4, 4, &f0), (4, 4, &f1), (4, 4, &f2), (4, 4, &f3)];
        let expected_vals = [60u32, 125, 190, 255];

        let w = 128u32;
        let h = 32u32;
        let centers = [16.0f32, 48.0, 80.0, 112.0];

        // 1) Mode 1 (Incremental): dab 0..3 -> frames 0, 1, 2, 3 in both BuildUp and Wash
        let inc_dabs: Vec<BrushDab> = centers
            .iter()
            .map(|&cx| BrushDab::simple_circle(cx, 16.0, 16.0))
            .collect();
        let extras_inc = BrushRenderExtras {
            extra_masks: Some(&frames),
            frame_selection_mode: 1,
            ..Default::default()
        };
        let mut buf_inc = vec![0u32; (w * h) as usize];
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buf_inc,
            w,
            h,
            &inc_dabs,
            0xFFFF_0000,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_inc,
        ));
        let mut buf_inc_wash = vec![0u32; (w * h) as usize];
        let mut wash_store = FlatBrushWashStore::from_pixels(&buf_inc_wash, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut buf_inc_wash,
            w,
            h,
            &inc_dabs,
            0xFFFF_0000,
            1.0,
            0,
            1,
            false,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_inc,
            &mut wash_store,
        ));
        for (i, &cx) in centers.iter().enumerate() {
            let a_b = (buf_inc[(16 * w + cx as u32) as usize] >> 24) & 0xff;
            let a_w = (buf_inc_wash[(16 * w + cx as u32) as usize] >> 24) & 0xff;
            let exp = expected_vals[i];
            assert!(
                a_b.abs_diff(exp) <= 2 && a_w.abs_diff(exp) <= 2,
                "Incremental dab {i}: expected ~{exp}, buildup={a_b}, wash={a_w}"
            );
        }

        // 2) Mode 2 (Random): deterministic selection matching hash_u32(seed ^ 0xA5A5_1234) % 4
        let mut rand_dabs = Vec::new();
        let mut rand_expected = Vec::new();
        let w_rand = 256u32;
        for i in 0..8usize {
            let mut d = BrushDab::simple_circle(16.0 + i as f32 * 32.0, 16.0, 16.0);
            d.seed = (i as u32 + 1) * 7919;
            let fidx = (hash_u32(d.seed ^ 0xA5A5_1234) as usize) % frames.len();
            rand_expected.push(expected_vals[fidx]);
            rand_dabs.push(d);
        }
        let mut buf_rand = vec![0u32; (w_rand * h) as usize];
        let extras_rand = BrushRenderExtras {
            extra_masks: Some(&frames),
            frame_selection_mode: 2,
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buf_rand,
            w_rand,
            h,
            &rand_dabs,
            0xFFFF_0000,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_rand,
        ));
        let mut distinct_alphas = std::collections::HashSet::new();
        for (i, &exp) in rand_expected.iter().enumerate() {
            let cx = 16 + i as u32 * 32;
            let a = (buf_rand[(16 * w_rand + cx) as usize] >> 24) & 0xff;
            assert!(
                a.abs_diff(exp) <= 2,
                "Random dab {i}: expected ~{exp}, got {a}"
            );
            distinct_alphas.insert(exp);
        }
        assert!(
            distinct_alphas.len() >= 3,
            "Random mode should switch across multiple frames: {distinct_alphas:?}"
        );

        // 3) Mode 3 (Angular): 45°, 135°, 225°, 315° -> frames 0, 1, 2, 3
        let angles_deg = [45.0f32, 135.0, 225.0, 315.0];
        let ang_dabs: Vec<BrushDab> = centers
            .iter()
            .zip(angles_deg.iter())
            .map(|(&cx, &deg)| {
                let rad = deg.to_radians();
                let mut d = BrushDab::simple_circle(cx, 16.0, 16.0);
                d.rot_sin = rad.sin();
                d.rot_cos = rad.cos();
                d
            })
            .collect();
        let mut buf_ang = vec![0u32; (w * h) as usize];
        let extras_ang = BrushRenderExtras {
            extra_masks: Some(&frames),
            frame_selection_mode: 3,
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buf_ang,
            w,
            h,
            &ang_dabs,
            0xFFFF_0000,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_ang,
        ));
        for (i, &cx) in centers.iter().enumerate() {
            let a = (buf_ang[(16 * w + cx as u32) as usize] >> 24) & 0xff;
            let exp = expected_vals[i];
            assert!(
                a.abs_diff(exp) <= 2,
                "Angular dab {i}: expected ~{exp}, got {a}"
            );
        }

        // 4) Mode 0 (Constant): all 4 dabs select frame 0 (60)
        let mut buf_const = vec![0u32; (w * h) as usize];
        let extras_const = BrushRenderExtras {
            extra_masks: Some(&frames),
            frame_selection_mode: 0,
            ..Default::default()
        };
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut buf_const,
            w,
            h,
            &inc_dabs,
            0xFFFF_0000,
            1.0,
            0,
            1,
            false,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &extras_const,
        ));
        for &cx in &centers {
            let a = (buf_const[(16 * w + cx as u32) as usize] >> 24) & 0xff;
            assert!(a.abs_diff(60) <= 2, "Constant mode expected ~60, got {a}");
        }
    }

    #[test]
    fn test_soft_zero_fade_airbrush_eraser_buildup_and_wash() {
        // Airbrush_eraser style: erase=true, BuildUp, hfade=0, vfade=0, opacity=1.0, flow=1.0
        let w = 64u32;
        let h = 64u32;
        let mut pixels = vec![0xFF33_66CCu32; (w * h) as usize];
        let mut dab = BrushDab::simple_circle(32.5, 32.5, 40.0);
        dab.hfade = 0.0;
        dab.vfade = 0.0;
        dab.softness = 1.0;
        dab.opacity = 1.0;
        dab.flow = 1.0;

        // Even with transparent foreground color_argb, erase=true must still erase!
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut pixels,
            w,
            h,
            &[dab],
            0x0000_0000,
            1.0,
            0,
            0,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras::default(),
        ));

        let center_a = (pixels[(32 * w + 32) as usize] >> 24) & 0xff;
        let mid_a = (pixels[(32 * w + 42) as usize] >> 24) & 0xff;
        let outer_a = (pixels[(32 * w + 55) as usize] >> 24) & 0xff;
        assert_eq!(center_a, 0, "soft airbrush eraser center must fully erase");
        assert!(
            mid_a > 60 && mid_a < 200,
            "soft airbrush eraser mid-radius should smoothly partially erase, got alpha={mid_a}"
        );
        assert_eq!(outer_a, 255, "pixels outside tip must remain untouched");

        // Low-flow BuildUp repeated soft erase accumulates smoothly
        let mut low_flow_px = vec![0xFF33_66CCu32; (w * h) as usize];
        let mut low_dab = dab;
        low_dab.flow = 0.25;
        assert!(cpu_brush_draw_dabs_buildup_ex(
            &mut low_flow_px,
            w,
            h,
            &[low_dab, low_dab, low_dab],
            0xFFFF_FFFF,
            1.0,
            0,
            1,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras::default(),
        ));
        let lf_center_a = (low_flow_px[(32 * w + 32) as usize] >> 24) & 0xff;
        assert!(
            lf_center_a < 120 && lf_center_a > 70,
            "3x 0.25 flow buildup erase expected ~108 alpha remaining, got {lf_center_a}"
        );

        // Wash mode soft eraser (hfade=0, vfade=0) also smoothly erases
        let mut wash_px = vec![0xFF33_66CCu32; (w * h) as usize];
        let mut wash_store = FlatBrushWashStore::from_pixels(&wash_px, w, h);
        assert!(cpu_brush_draw_dabs_wash_ex(
            &mut wash_px,
            w,
            h,
            &[dab],
            0xFFFF_FFFF,
            1.0,
            0,
            1,
            true,
            true,
            None,
            None,
            false,
            10.0,
            0.5,
            0.0,
            0.0,
            0,
            None,
            &BrushRenderExtras::default(),
            &mut wash_store,
        ));
        let wash_center_a = (wash_px[(32 * w + 32) as usize] >> 24) & 0xff;
        let wash_mid_a = (wash_px[(32 * w + 42) as usize] >> 24) & 0xff;
        assert_eq!(wash_center_a, 0, "wash soft eraser center must fully erase");
        assert!(
            wash_mid_a > 60 && wash_mid_a < 200,
            "wash soft eraser mid-radius should smoothly partially erase, got {wash_mid_a}"
        );
    }

    fn naive_fill_polygon_ref(
        pixels: &mut [u32],
        width: u32,
        height: u32,
        vertices: &[(f32, f32)],
        radius: f32,
        color_argb: u32,
        antialias_level: u32,
        softness: f32,
        erase: u8,
        selection: Option<&[u8]>,
    ) {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(x, y) in vertices {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let aa_level = antialias_level.min(9);
        let base_feather = antialias_feather(aa_level);
        let soft = clamp01(softness);
        let softness_feather = radius * soft;
        let feather = if aa_level > 0 {
            base_feather.max(softness_feather)
        } else {
            softness_feather
        };
        let padding = feather + 1.5;
        let min_px = (min_x - padding).floor().max(0.0) as i32;
        let max_px = (max_x + padding).ceil().min((width as f32) - 1.0) as i32;
        let min_py = (min_y - padding).floor().max(0.0) as i32;
        let max_py = (max_y + padding).ceil().min((height as f32) - 1.0) as i32;
        let mut supersample = 1;
        let mut step = 1.0;
        let mut start = 0.0;
        let mut inv_sample_count = 1.0;
        if aa_level > 0 {
            let requires_supersampling = needs_supersampling(radius, aa_level);
            let adaptive_samples = if requires_supersampling {
                supersample_factor(radius).clamp(1, 6)
            } else {
                1
            };
            let desired_samples = (aa_level + 1) as i32 * 2;
            supersample = adaptive_samples.max(desired_samples).clamp(2, 6);
            if feather >= 4.0 && supersample > 2 {
                supersample = 2;
            }
            step = 1.0 / supersample as f32;
            start = -0.5 + step * 0.5;
            inv_sample_count = 1.0 / (supersample * supersample) as f32;
        }
        let src_a = unpack_a(color_argb);
        let src_r = unpack_r(color_argb);
        let src_g = unpack_g(color_argb);
        let src_b = unpack_b(color_argb);
        for y in min_py..=max_py {
            let py = y as f32 + 0.5;
            let row = (y as usize) * (width as usize);
            for x in min_px..=max_px {
                let idx = row + (x as usize);
                let selected = selection_alpha(selection, idx);
                if selected == 0.0 {
                    continue;
                }
                let coverage = if supersample <= 1 {
                    polygon_coverage_at_point(x as f32 + 0.5, py, vertices, feather)
                } else {
                    let mut acc = 0.0;
                    for sy in 0..supersample {
                        let sample_py = py + start + sy as f32 * step;
                        for sx in 0..supersample {
                            let sample_px = x as f32 + 0.5 + start + sx as f32 * step;
                            acc += polygon_coverage_at_point(sample_px, sample_py, vertices, feather);
                        }
                    }
                    acc * inv_sample_count
                };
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
    }

    fn max_channel_diff(a: u32, b: u32) -> u32 {
        let mut m = 0u32;
        for shift in [0, 8, 16, 24] {
            let ca = (a >> shift) & 0xff;
            let cb = (b >> shift) & 0xff;
            m = m.max(ca.abs_diff(cb));
        }
        m
    }

    #[test]
    fn optimized_fill_polygon_matches_reference_across_shapes_and_modes() {
        let w = 160u32;
        let h = 140u32;
        let n = (w * h) as usize;

        // 1. Axis-aligned rectangle
        let rect = vec![(18.3f32, 22.7), (134.2, 22.7), (134.2, 118.4), (18.3, 118.4)];
        // 2. 64-segment ellipse
        let mut ellipse = Vec::with_capacity(64);
        for i in 0..64 {
            let t = (i as f32 / 64.0) * std::f32::consts::TAU;
            ellipse.push((80.0 + 58.3 * t.cos(), 70.0 + 44.7 * t.sin()));
        }
        // 3. Triangle
        let tri = vec![(80.0f32, 12.5), (144.2, 126.3), (15.8, 126.3)];
        // 4. Concave 10-point star
        let mut star = Vec::with_capacity(10);
        for i in 0..10 {
            let t = (i as f32 / 10.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { 56.0 } else { 24.0 };
            star.push((80.0 + r * t.cos(), 70.0 + r * t.sin()));
        }

        let mut sel = vec![0u8; n];
        for y in 30..110 {
            for x in 25..135 {
                sel[y * w as usize + x] = if (x + y) % 3 == 0 { 180 } else { 255 };
            }
        }

        let shapes: &[(&str, &[(f32, f32)])] = &[
            ("rect", &rect),
            ("ellipse", &ellipse),
            ("triangle", &tri),
            ("concave_star", &star),
        ];

        for &(name, poly) in shapes {
            let flat: Vec<f32> = poly.iter().flat_map(|&(x, y)| [x, y]).collect();
            for &(aa, radius, soft, color, erase, use_sel) in &[
                (0u32, 4.0f32, 0.0f32, 0xFFE6_3946u32, 0u8, false),
                (1, 6.0, 0.0, 0xCC2A_9D8F, 0, false),
                (2, 10.0, 0.25, 0xFF45_7B9D, 0, true),
                (1, 14.0, 0.5, 0xFFFF_FFFF, 1, false),
                (2, 20.0, 0.6, 0xDD1D_3557, 0, true),
            ] {
                let bg = if erase != 0 { 0xFFAA_BBCC } else { 0x3311_2233 };
                let mut fast = vec![bg; n];
                let mut naive = vec![bg; n];
                let (sel_ptr, sel_len, sel_opt) = if use_sel {
                    (sel.as_ptr(), sel.len(), Some(sel.as_slice()))
                } else {
                    (std::ptr::null(), 0, None)
                };
                assert_eq!(
                    cpu_brush_fill_polygon(
                        fast.as_mut_ptr(),
                        fast.len(),
                        w,
                        h,
                        flat.as_ptr(),
                        flat.len(),
                        radius,
                        color,
                        aa,
                        soft,
                        erase,
                        sel_ptr,
                        sel_len,
                    ),
                    1
                );
                naive_fill_polygon_ref(
                    &mut naive, w, h, poly, radius, color, aa, soft, erase, sel_opt,
                );
                let mut worst = 0u32;
                let mut diff_count = 0usize;
                for i in 0..n {
                    let d = max_channel_diff(fast[i], naive[i]);
                    if d > worst {
                        worst = d;
                    }
                    if d > 1 {
                        diff_count += 1;
                    }
                }
                assert!(
                    worst <= 1,
                    "fill_polygon parity mismatch for {name} (aa={aa}, soft={soft}, erase={erase}, sel={use_sel}): worst_diff={worst}, pixels_over_1={diff_count}"
                );
            }
        }
    }

    #[test]
    fn large_filled_ellipse_rasterizes_without_stalling() {
        let w = 1024u32;
        let h = 1024u32;
        let mut pixels = vec![0u32; (w * h) as usize];
        let mut flat = Vec::with_capacity(64 * 2);
        for i in 0..64 {
            let t = (i as f32 / 64.0) * std::f32::consts::TAU;
            flat.push(512.0 + 480.0 * t.cos());
            flat.push(512.0 + 460.0 * t.sin());
        }
        let t0 = std::time::Instant::now();
        assert_eq!(
            cpu_brush_fill_polygon(
                pixels.as_mut_ptr(),
                pixels.len(),
                w,
                h,
                flat.as_ptr(),
                flat.len(),
                12.0,
                0xFF22_66EE,
                2,
                0.0,
                0,
                std::ptr::null(),
                0,
            ),
            1
        );
        let elapsed = t0.elapsed();
        assert_eq!(pixels[(512 * w + 512) as usize], 0xFF22_66EE);
        assert_eq!(pixels[0], 0);
        // Previously ~5–20s in release (and >60s in debug); now milliseconds.
        assert!(
            elapsed.as_millis() < 2000,
            "1024x1024 filled ellipse took {elapsed:?}, expected fast scanline rasterization"
        );
    }
}
