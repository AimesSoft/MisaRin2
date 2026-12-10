use std::f32::consts::{FRAC_1_SQRT_2, PI};

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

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
fn supersample_circle_geom_coverage(
    dx: f32,
    dy: f32,
    radius: f32,
    soft: f32,
    samples: i32,
) -> f32 {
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
    // and only apply softness inside the disk radius, matching Krita KisCircleMaskGenerator.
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
    // of the longer side, matching Krita-style image brush scaling.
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
            // 6x6 geometric supersampling (Krita shouldSupersample6x6 equivalent).
            let solid_r = (r * (1.0 - soft) - FRAC_1_SQRT_2).max(0.0);
            (2u8, solid_r, r + FRAC_1_SQRT_2 + 0.05)
        } else if r < SUPERSAMPLE_DIAMETER_THRESHOLD * 0.5 {
            // 3x3 geometric supersampling (Krita shouldSupersample equivalent for d < 10px).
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
                    if dist_sq <= self.outer_sq { 1.0 } else { 0.0 }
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
            if let Some(sel) = row_sel {
                if sel[xi] == 0 {
                    continue;
                }
            }
            let dx = (x as f32 + 0.5) - stamp.x;
            let dist_sq = dx * dx + dy2;
            let cov = stamp.coverage_at(dx, dy, dist_sq);
            if cov <= 0.0 {
                continue;
            }
            let paint_a = ((cov * full_a_f) * 255.0 + 0.5) as u32;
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
            if !erase && full_a_u8 >= 255 {
                for xi in s0..=s1 {
                    if sel[xi] != 0 {
                        row_pixels[xi] = opaque_argb;
                    }
                }
            } else if erase {
                for xi in s0..=s1 {
                    if sel[xi] != 0 {
                        row_pixels[xi] = blend_erase_u8(row_pixels[xi], full_a_u8);
                    }
                }
            } else {
                for xi in s0..=s1 {
                    if sel[xi] != 0 {
                        row_pixels[xi] = blend_paint_u8(row_pixels[xi], sr, sg, sb, full_a_u8);
                    }
                }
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
    pixels: &mut [u32],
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
    #[cfg(not(target_family = "wasm"))]
    let bbox_w = (stamp.max_x - stamp.min_x + 1).max(0) as usize;
    #[cfg(not(target_family = "wasm"))]
    let bbox_h = max_y - min_y + 1;
    let slice = &mut pixels[min_y * width..(max_y + 1) * width];

    #[cfg(not(target_family = "wasm"))]
    if bbox_w.saturating_mul(bbox_h) > PARALLEL_BBOX_PIXEL_THRESHOLD && bbox_h >= 16 {
        let stripe_rows = 8usize;
        let stripe_len = width * stripe_rows;
        slice
            .par_chunks_mut(stripe_len)
            .enumerate()
            .for_each(|(stripe_idx, chunk)| {
                let y_start = min_y + stripe_idx * stripe_rows;
                for (ry, row_px) in chunk.chunks_exact_mut(width).enumerate() {
                    let y = y_start + ry;
                    let row_sel = selection.map(|s| &s[y * width..(y + 1) * width]);
                    rasterize_single_circle_row(
                        row_px,
                        row_sel,
                        y as i32,
                        stamp,
                        sr,
                        sg,
                        sb,
                        base_a_f32,
                        opaque_argb,
                        erase,
                    );
                }
            });
        return;
    }

    for (ry, row_px) in slice.chunks_exact_mut(width).enumerate() {
        let y = min_y + ry;
        let row_sel = selection.map(|s| &s[y * width..(y + 1) * width]);
        rasterize_single_circle_row(
            row_px,
            row_sel,
            y as i32,
            stamp,
            sr,
            sg,
            sb,
            base_a_f32,
            opaque_argb,
            erase,
        );
    }
}

fn draw_circle_stamps_multi(
    pixels: &mut [u32],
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
    #[cfg(not(target_family = "wasm"))]
    let bbox_w = (union_max_x - union_min_x + 1).max(0) as usize;
    #[cfg(not(target_family = "wasm"))]
    let bbox_h = max_y - min_y + 1;
    let slice = &mut pixels[min_y * width..(max_y + 1) * width];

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

        for x in row_x0..=row_x1 {
            let xi = x as usize;
            if let Some(sel) = row_sel {
                if sel[xi] == 0 {
                    continue;
                }
            }
            let px = x as f32 + 0.5;
            let cov = if accumulate {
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
            let paint_a = ((cov * base_a_f32).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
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

    #[cfg(not(target_family = "wasm"))]
    if bbox_w.saturating_mul(bbox_h) > PARALLEL_BBOX_PIXEL_THRESHOLD && bbox_h >= 16 {
        let stripe_rows = 8usize;
        let stripe_len = width * stripe_rows;
        slice
            .par_chunks_mut(stripe_len)
            .enumerate()
            .for_each(|(stripe_idx, chunk)| {
                let y_start = min_y + stripe_idx * stripe_rows;
                let mut active_vec: Vec<usize> = Vec::new();
                for (ry, row_px) in chunk.chunks_exact_mut(width).enumerate() {
                    process_row(y_start + ry, row_px, &mut active_vec);
                }
            });
        return;
    }

    let mut active_vec: Vec<usize> = Vec::new();
    for (ry, row_px) in slice.chunks_exact_mut(width).enumerate() {
        process_row(min_y + ry, row_px, &mut active_vec);
    }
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
    if points.is_empty() || pixels_ptr.is_null() || width == 0 || height == 0 {
        return 0;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }

    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, selection_len) })
    };

    let base_a = unpack_a(color_argb);
    if base_a <= 0.0 {
        return 1;
    }
    let aa_level = antialias_level.min(9);
    let soft = clamp01(softness);
    let feather = antialias_feather(aa_level);
    let use_screentone = screentone.enabled;
    let erase_flag = erase != 0;

    // Unified high-precision circular brush path (without custom texture or screentone):
    // - radius <= 0.6px: exact subpixel disk-pixel area integral
    // - 0.6px < radius < 1.25px: 6x6 geometric supersampling
    // - 1.25px <= radius < 5.0px: 3x3 geometric supersampling
    // - radius >= 5.0px (or aa_level == 0): analytic scanline fast path with symmetric AA
    if brush_shape == 0 && custom_mask.is_none() && !use_screentone {
        {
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
                return 1;
            }
            let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixel_count) };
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
            return 1;
        }
    }

    // General path (small <10px AA brushes, triangle/square/star shapes, custom masks, screentone)
    // with per-point bbox culling, bilinear large custom-mask single-sample optimization, and row parallelism.
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let custom_mask_ref = custom_mask.as_ref();

    #[derive(Clone, Copy)]
    struct BoundedPoint {
        p: BrushPoint,
        alpha: f32,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    }

    let mut bounded: Vec<BoundedPoint> = Vec::with_capacity(points.len());
    let mut union_min_x = width as i32;
    let mut union_min_y = height as i32;
    let mut union_max_x: i32 = 0;
    let mut union_max_y: i32 = 0;
    let mut min_valid_radius = f32::INFINITY;

    for p in points {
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
        bounded.push(BoundedPoint {
            p: *p,
            alpha,
            min_x,
            max_x,
            min_y,
            max_y,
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
    let samples = if custom_mask_ref.is_some() && !use_screentone {
        1u32
    } else {
        antialias_samples_per_axis(aa_level).min(MAX_GENERAL_SUPERSAMPLE_AXIS)
    };
    let inv_samples = 1.0 / (samples as f32);
    let total_samples = (samples * samples) as f32;

    let w_usize = width as usize;
    let min_y_u = union_min_y as usize;
    let max_y_u = union_max_y as usize;
    #[cfg(not(target_family = "wasm"))]
    let bbox_w = (union_max_x - union_min_x + 1).max(0) as usize;
    #[cfg(not(target_family = "wasm"))]
    let bbox_h = max_y_u - min_y_u + 1;
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixel_count) };
    let slice = &mut pixels[min_y_u * w_usize..(max_y_u + 1) * w_usize];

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
                    let a = if let Some(mask) = custom_mask_ref {
                        let rel_x = sample_x - p.x;
                        let rel_y = sample_y - p.y;
                        let (rx, ry) =
                            rotate_to_brush_space(rel_x, rel_y, p.rot_sin, p.rot_cos);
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
                    let a = if let Some(mask) = custom_mask_ref {
                        let rel_x = sample_x - p.x;
                        let rel_y = sample_y - p.y;
                        let (rx, ry) =
                            rotate_to_brush_space(rel_x, rel_y, p.rot_sin, p.rot_cos);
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
        for x in rx0..=rx1 {
            let xi = x as usize;
            if let Some(sel) = row_sel {
                if sel[xi] == 0 {
                    continue;
                }
            }
            let coverage = if samples == 1 {
                clamp01(eval_sample(x, x as f32 + 0.5, center_y))
            } else {
                let mut accum = 0.0f32;
                for sy in 0..samples {
                    let oy = (sy as f32 + 0.5) * inv_samples - 0.5;
                    let sample_y = center_y + oy;
                    for sx in 0..samples {
                        let ox = (sx as f32 + 0.5) * inv_samples - 0.5;
                        let sample_x = x as f32 + 0.5 + ox;
                        accum += eval_sample(x, sample_x, sample_y);
                    }
                }
                clamp01(accum / total_samples.max(1.0))
            };
            if coverage <= 0.0 {
                continue;
            }
            let paint_a = (clamp01(coverage * base_a) * 255.0 + 0.5) as u32;
            if paint_a == 0 {
                continue;
            }
            let dst = row_px[xi];
            row_px[xi] = if erase_flag {
                blend_erase_u8(dst, paint_a)
            } else {
                blend_paint_u8(dst, sr, sg, sb, paint_a)
            };
        }
    };

    #[cfg(not(target_family = "wasm"))]
    if bbox_w.saturating_mul(bbox_h) > PARALLEL_BBOX_PIXEL_THRESHOLD && bbox_h >= 16 {
        let stripe_rows = 8usize;
        let stripe_len = w_usize * stripe_rows;
        slice
            .par_chunks_mut(stripe_len)
            .enumerate()
            .for_each(|(stripe_idx, chunk)| {
                let y_start = min_y_u + stripe_idx * stripe_rows;
                let mut row_pts_overflow: Vec<usize> = Vec::new();
                for (ry, row_px) in chunk.chunks_exact_mut(w_usize).enumerate() {
                    process_row(y_start + ry, row_px, &mut row_pts_overflow);
                }
            });
        return 1;
    }

    let mut row_pts_overflow: Vec<usize> = Vec::new();
    for (ry, row_px) in slice.chunks_exact_mut(w_usize).enumerate() {
        process_row(min_y_u + ry, row_px, &mut row_pts_overflow);
    }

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

use crate::krita_brush::{
    krita_alpha_darken_wash_alpha, krita_apply_randomness_and_density,
    krita_update_average_opacity, KritaCircleMask,
};

/// Single evaluated Krita dab ready for exact `KisCircleMaskGenerator` / `KoCompositeOpAlphaDarken`
/// rasterization (1:1 port of Krita's `KisDabRenderingJob`).
#[derive(Clone, Copy, Debug)]
pub struct KritaDab {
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

impl KritaDab {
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

/// 16-bit internal temporary stroke-layer backing for Krita's `KoCompositeOpAlphaDarken` Wash mode
/// (`PaintWash`). Stores per-pixel 16-bit (`0..=65535`) temporary stroke alpha plus the running
/// `averageOpacity` state across incremental dabs.
pub trait KritaWashTileStore {
    fn tile_size(&self) -> u32;
    fn average_opacity_mut(&mut self) -> &mut f32;
    /// Return `(before_row_argb, temp_stroke_alpha_u16_row)` for tile `(tx, ty)` at local row `ly`.
    fn tile_row_alpha16_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u16])>;
}

/// Lightweight single-buffer `KritaWashTileStore` for one-shot rendering (e.g. brush previews
/// or callers without an active `StrokeTileRecorder`).
pub struct FlatKritaWashStore {
    width: usize,
    height: usize,
    before: Vec<u32>,
    alpha16: Vec<u16>,
    average_opacity: f32,
}

impl FlatKritaWashStore {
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

impl KritaWashTileStore for FlatKritaWashStore {
    #[inline]
    fn tile_size(&self) -> u32 {
        self.width.max(self.height).max(1) as u32
    }

    #[inline]
    fn average_opacity_mut(&mut self) -> &mut f32 {
        &mut self.average_opacity
    }

    #[inline]
    fn tile_row_alpha16_mut(&mut self, tx: u32, ty: u32, ly: usize) -> Option<(&[u32], &mut [u16])> {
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

/// Per-dab supersampling axis count for non-`KritaCircleMask` shapes (custom SVG/PNG masks,
/// analytical polygons, and screentone). Matches Krita's subpixel thresholds (`< 1px => 6x6`,
/// `< 10px => 3x3`) so thin/light-pressure strokes never collapse into binary dashed dots.
#[inline]
fn krita_general_samples_for_dab(
    dab: &KritaDab,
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

/// Rasterize Krita dabs in exact 16-bit Wash mode (`KoCompositeOpAlphaDarken` Creamy or Hard).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_krita_dabs_wash(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[KritaDab],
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
    wash: &mut dyn KritaWashTileStore,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels.len() < pixel_count {
        return false;
    }
    let color_a = unpack_a(color_argb);
    let final_stroke_opacity = (color_a * stroke_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if final_stroke_opacity <= 0.0 {
        return true;
    }
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let selection = selection.filter(|s| s.len() >= pixel_count);
    let custom_mask_view = custom_mask.and_then(|(cw, ch, data)| {
        custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len())
    });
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
    let is_krita_circle = brush_shape == 0 && custom_mask_view.is_none() && !use_screentone;
    let custom_mask_ref = custom_mask_view.as_ref();
    let tile_size = wash.tile_size().max(1);
    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for dab in dabs {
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
        let avg_op = {
            let avg = wash.average_opacity_mut();
            *avg = krita_update_average_opacity(*avg, dab_op);
            *avg
        };
        let radius = dab.diameter * 0.5;
        let bound = if is_krita_circle {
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

        let circle_mask = if is_krita_circle {
            Some(KritaCircleMask::new(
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
        let general_samples = if is_krita_circle {
            1u32
        } else {
            krita_general_samples_for_dab(
                dab,
                custom_mask_ref.is_some(),
                use_screentone,
                aa_level,
            )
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

        for y in (min_y as usize)..=(max_y as usize) {
            let py = (y as f32) + 0.5;
            let dy = py - dab.y;
            let row_px = &mut pixels[y * w_usize..(y + 1) * w_usize];
            let row_sel = selection.map(|s| &s[y * w_usize..(y + 1) * w_usize]);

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
                for x in span_x0..=span_x1 {
                    let xi = x as usize;
                    if let Some(sel) = row_sel {
                        if sel[xi] == 0 {
                            continue;
                        }
                    }
                    let lx = (x - tile_x0) as usize;
                    let old_a16 = alpha16_row[lx];
                    if creamy_alpha_darken && old_a16 >= max_reachable_u16 && max_reachable_u16 > 0 {
                        continue;
                    }
                    let px = (x as f32) + 0.5;
                    let dx = px - dab.x;

                    let mut cov = if let Some(ref mask) = circle_mask {
                        mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos)
                    } else if general_samples == 1 {
                        let c = if let Some(cm) = custom_mask_ref {
                            let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                            let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                            custom_mask_alpha(rx, ry_scaled, radius, soft_legacy, cm)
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
                        if use_screentone {
                            c * screentone_mask_at(px, py, screentone, aa_level)
                        } else {
                            c
                        }
                    } else {
                        let mut acc = 0.0f32;
                        for sy in 0..general_samples {
                            let oy = (sy as f32 + 0.5) * inv_gen_samples - 0.5;
                            let sample_y = py + oy;
                            for sx in 0..general_samples {
                                let ox = (sx as f32 + 0.5) * inv_gen_samples - 0.5;
                                let sample_x = px + ox;
                                let mut c = if let Some(cm) = custom_mask_ref {
                                    let (rx, ry) = rotate_to_brush_space(
                                        sample_x - dab.x,
                                        sample_y - dab.y,
                                        dab.rot_sin,
                                        dab.rot_cos,
                                    );
                                    let ry_scaled =
                                        if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                    custom_mask_alpha(rx, ry_scaled, radius, soft_legacy, cm)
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
                        (acc / total_gen_samples).clamp(0.0, 1.0)
                    };

                    if cov <= 0.0 {
                        continue;
                    }
                    if has_rand_or_density {
                        cov = krita_apply_randomness_and_density(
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

                    let dst_a = (old_a16 as f32) * (1.0 / 65535.0);
                    let new_a = krita_alpha_darken_wash_alpha(
                        dst_a,
                        cov,
                        dab_op,
                        dab_flow,
                        avg_op,
                        creamy_alpha_darken,
                    );
                    let new_a16 = (new_a * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16;
                    if new_a16 == old_a16 {
                        continue;
                    }
                    alpha16_row[lx] = new_a16;
                    let paint_a = ((new_a * final_stroke_opacity).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                    if paint_a == 0 {
                        continue;
                    }
                    let pre = before_row[lx];
                    row_px[xi] = if erase {
                        blend_erase_u8(pre, paint_a)
                    } else {
                        blend_paint_u8(pre, sr, sg, sb, paint_a)
                    };
                }
            }
        }
    }

    true
}

/// Rasterize Krita dabs in BuildUp mode (`PaintIncremental`: each dab composites directly onto destination).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_krita_dabs_buildup(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[KritaDab],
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
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels.len() < pixel_count {
        return false;
    }
    let color_a = unpack_a(color_argb);
    let final_stroke_opacity = (color_a * stroke_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if final_stroke_opacity <= 0.0 {
        return true;
    }
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let selection = selection.filter(|s| s.len() >= pixel_count);
    let custom_mask_view = custom_mask.and_then(|(cw, ch, data)| {
        custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len())
    });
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
    let is_krita_circle = brush_shape == 0 && custom_mask_view.is_none() && !use_screentone;
    let custom_mask_ref = custom_mask_view.as_ref();
    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for dab in dabs {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let dab_alpha = (dab.opacity.clamp(0.0, 1.0) * dab.flow.clamp(0.0, 1.0) * final_stroke_opacity)
            .clamp(0.0, 1.0);
        if dab_alpha <= 0.0 {
            continue;
        }
        let radius = dab.diameter * 0.5;
        let bound = radius + 2.5;
        let min_x = (dab.x - bound).floor().max(0.0) as i32;
        let max_x = (dab.x + bound).ceil().min((w_i32 - 1) as f32) as i32;
        let min_y = (dab.y - bound).floor().max(0.0) as i32;
        let max_y = (dab.y + bound).ceil().min((h_i32 - 1) as f32) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }
        let circle_mask = if is_krita_circle {
            Some(KritaCircleMask::new(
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
        let general_samples = if is_krita_circle {
            1u32
        } else {
            krita_general_samples_for_dab(
                dab,
                custom_mask_ref.is_some(),
                use_screentone,
                aa_level,
            )
        };
        let inv_gen_samples = 1.0 / (general_samples as f32);
        let total_gen_samples = (general_samples * general_samples) as f32;
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        for y in (min_y as usize)..=(max_y as usize) {
            let py = (y as f32) + 0.5;
            let dy = py - dab.y;
            let row_px = &mut pixels[y * w_usize..(y + 1) * w_usize];
            let row_sel = selection.map(|s| &s[y * w_usize..(y + 1) * w_usize]);
            for x in min_x..=max_x {
                let xi = x as usize;
                if let Some(sel) = row_sel {
                    if sel[xi] == 0 {
                        continue;
                    }
                }
                let px = (x as f32) + 0.5;
                let dx = px - dab.x;
                let mut cov = if let Some(ref mask) = circle_mask {
                    mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos)
                } else if general_samples == 1 {
                    let c = if let Some(cm) = custom_mask_ref {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        custom_mask_alpha(rx, ry_scaled, radius, soft_legacy, cm)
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
                    if use_screentone {
                        c * screentone_mask_at(px, py, screentone, aa_level)
                    } else {
                        c
                    }
                } else {
                    let mut acc = 0.0f32;
                    for sy in 0..general_samples {
                        let oy = (sy as f32 + 0.5) * inv_gen_samples - 0.5;
                        let sample_y = py + oy;
                        for sx in 0..general_samples {
                            let ox = (sx as f32 + 0.5) * inv_gen_samples - 0.5;
                            let sample_x = px + ox;
                            let mut c = if let Some(cm) = custom_mask_ref {
                                let (rx, ry) = rotate_to_brush_space(
                                    sample_x - dab.x,
                                    sample_y - dab.y,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                );
                                let ry_scaled =
                                    if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                custom_mask_alpha(rx, ry_scaled, radius, soft_legacy, cm)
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
                    (acc / total_gen_samples).clamp(0.0, 1.0)
                };
                if cov <= 0.0 {
                    continue;
                }
                if has_rand_or_density {
                    cov = krita_apply_randomness_and_density(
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
                let paint_a = ((cov * dab_alpha).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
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
        }
    }
    true
}

/// Sparse tile storage for Krita-style Wash painting mode (`max` coverage per stroke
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
fn draw_circle_stamps_wash(
    pixels: &mut [u32],
    width: usize,
    selection: Option<&[u8]>,
    stamps: &[CircleStamp],
    union_min_x: i32,
    union_max_x: i32,
    union_min_y: i32,
    union_max_y: i32,
    color_argb: u32,
    erase: bool,
    wash: &mut dyn WashTileStore,
) {
    let base_a_u8 = ((color_argb >> 24) & 0xff) as u8;
    if base_a_u8 == 0 {
        return;
    }
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let tile_size = wash.tile_size().max(1);
    let min_y = union_min_y as usize;
    let max_y = union_max_y as usize;
    let mut active_overflow: Vec<usize> = Vec::new();

    for y in min_y..=max_y {
        let yi = y as i32;
        let py = yi as f32 + 0.5;
        let row_px = &mut pixels[y * width..(y + 1) * width];
        let row_sel = selection.map(|s| &s[y * width..(y + 1) * width]);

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
                if let Some(sel) = row_sel {
                    if sel[xi] == 0 {
                        continue;
                    }
                }
                let lx = (x - tile_x0) as usize;
                let old_cov = cov_row[lx];
                if old_cov == 255 {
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
                let new_cov = (best.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                if new_cov <= old_cov {
                    continue;
                }
                cov_row[lx] = new_cov;
                let paint_a = if base_a_u8 == 255 {
                    new_cov as u32
                } else {
                    div_255_round((new_cov as u32) * (base_a_u8 as u32))
                };
                if paint_a == 0 {
                    continue;
                }
                let pre = before_row[lx];
                row_px[xi] = if erase {
                    blend_erase_u8(pre, paint_a)
                } else {
                    blend_paint_u8(pre, sr, sg, sb, paint_a)
                };
            }
        }
    }
}

/// Rasterize a batch of `StampPoint`s using Krita-style Wash painting mode (`max` coverage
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
    if points.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels.len() < pixel_count {
        return false;
    }
    let base_a_u8 = ((color_argb >> 24) & 0xff) as u8;
    if base_a_u8 == 0 {
        return true;
    }
    let selection = selection.filter(|s| s.len() >= pixel_count);
    let custom_mask_view = custom_mask.and_then(|(cw, ch, data)| {
        custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len())
    });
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

    // Unified high-precision circular brush path (without custom texture or screentone).
    if brush_shape == 0 && custom_mask_view.is_none() && !use_screentone {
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
        draw_circle_stamps_wash(
            &mut pixels[..pixel_count],
            width as usize,
            selection,
            &stamps,
            union_min_x,
            union_max_x,
            union_min_y,
            union_max_y,
            color_argb,
            erase,
            wash,
        );
        return true;
    }

    // General Wash path (non-circle shapes, custom texture masks, screentone).
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    let custom_mask_ref = custom_mask_view.as_ref();

    #[derive(Clone, Copy)]
    struct BoundedPoint {
        p: BrushPoint,
        alpha: f32,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    }

    let mut bounded: Vec<BoundedPoint> = Vec::with_capacity(points.len());
    let mut union_min_x = width as i32;
    let mut union_min_y = height as i32;
    let mut union_max_x = 0i32;
    let mut union_max_y = 0i32;

    for p in points {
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
        bounded.push(BoundedPoint {
            p: *p,
            alpha,
            min_x,
            max_x,
            min_y,
            max_y,
        });
    }

    if bounded.is_empty() {
        return true;
    }

    let samples = if custom_mask_ref.is_some() && !use_screentone {
        1u32
    } else {
        antialias_samples_per_axis(aa_level).min(MAX_GENERAL_SUPERSAMPLE_AXIS)
    };
    let inv_samples = 1.0 / (samples as f32);
    let total_samples = (samples * samples) as f32;
    let tile_size = wash.tile_size().max(1);
    let w_usize = width as usize;
    let min_y_u = union_min_y as usize;
    let max_y_u = union_max_y as usize;
    let mut row_pts_overflow: Vec<usize> = Vec::new();

    for y in min_y_u..=max_y_u {
        let yi = y as i32;
        let row_px = &mut pixels[y * w_usize..(y + 1) * w_usize];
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
                let a = if let Some(mask) = custom_mask_ref {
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
                if let Some(sel) = row_sel {
                    if sel[xi] == 0 {
                        continue;
                    }
                }
                let lx = (x - tile_x0) as usize;
                let old_cov = cov_row[lx];
                if old_cov == 255 {
                    continue;
                }
                let coverage = if samples == 1 {
                    clamp01(eval_sample(x, x as f32 + 0.5, center_y))
                } else {
                    let mut accum = 0.0f32;
                    for sy in 0..samples {
                        let oy = (sy as f32 + 0.5) * inv_samples - 0.5;
                        let sample_y = center_y + oy;
                        for sx in 0..samples {
                            let ox = (sx as f32 + 0.5) * inv_samples - 0.5;
                            let sample_x = x as f32 + 0.5 + ox;
                            accum += eval_sample(x, sample_x, sample_y);
                        }
                    }
                    clamp01(accum / total_samples.max(1.0))
                };
                if coverage <= 0.0 {
                    continue;
                }
                let new_cov = (coverage * 255.0 + 0.5) as u8;
                if new_cov <= old_cov {
                    continue;
                }
                cov_row[lx] = new_cov;
                let paint_a = if base_a_u8 == 255 {
                    new_cov as u32
                } else {
                    div_255_round((new_cov as u32) * (base_a_u8 as u32))
                };
                if paint_a == 0 {
                    continue;
                }
                let pre = before_row[lx];
                row_px[xi] = if erase {
                    blend_erase_u8(pre, paint_a)
                } else {
                    blend_paint_u8(pre, sr, sg, sb, paint_a)
                };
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
    if points.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let custom_mask_view = custom_mask.and_then(|(cw, ch, data)| {
        custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len())
    });
    let (sel_ptr, sel_len) = match selection {
        Some(mask) => (mask.as_ptr(), mask.len()),
        None => (std::ptr::null(), 0),
    };
    let screentone = screentone_settings_from_params(
        u8::from(screentone_enabled),
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );
    draw_points_sampled(
        pixels.as_mut_ptr(),
        pixels.len(),
        width,
        height,
        points,
        color_argb,
        brush_shape,
        antialias_level,
        softness,
        u8::from(erase),
        accumulate,
        sel_ptr,
        sel_len,
        custom_mask_view,
        screentone,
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
                if let Some(mask) = selection {
                    if mask.get(idx).copied().unwrap_or(0) == 0 {
                        continue;
                    }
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
                };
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
            if let Some(mask) = selection {
                if mask.get(idx).copied().unwrap_or(0) == 0 {
                    continue;
                }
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
            };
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
    let mut iter = vertices_floats.chunks_exact(2);
    for chunk in &mut iter {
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

    let src_a = unpack_a(color_argb);
    let src_r = unpack_r(color_argb);
    let src_g = unpack_g(color_argb);
    let src_b = unpack_b(color_argb);

    for y in min_py..=max_py {
        let py = y as f32 + 0.5;
        let row = (y as usize) * (width as usize);
        for x in min_px..=max_px {
            let idx = row + (x as usize);
            if let Some(mask) = selection {
                if mask.get(idx).copied().unwrap_or(0) == 0 {
                    continue;
                }
            }
            let coverage = if supersample <= 1 {
                polygon_coverage_at_point(x as f32 + 0.5, py, &vertices, feather)
            } else {
                let mut accumulated = 0.0;
                for sy in 0..supersample {
                    let offset_y = start + sy as f32 * step;
                    let sample_py = py + offset_y;
                    for sx in 0..supersample {
                        let offset_x = start + sx as f32 * step;
                        let sample_px = x as f32 + 0.5 + offset_x;
                        accumulated +=
                            polygon_coverage_at_point(sample_px, sample_py, &vertices, feather);
                    }
                }
                accumulated * inv_sample_count
            };
            if coverage <= 0.0 {
                continue;
            }
            let dst = pixels[idx];
            let alpha = if coverage >= 0.999 {
                src_a
            } else {
                clamp01(coverage * src_a)
            };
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
    let points = unsafe { std::slice::from_raw_parts(points_ptr, points_len) };
    let point_count = points_len / 4;
    if point_count == 0 {
        return 0;
    }

    let base_a = unpack_a(color_argb);
    if base_a <= 0.0 {
        return 1;
    }

    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, selection_len) })
    };

    let aa_level = antialias_level.min(9);
    let soft = clamp01(softness);
    let feather = antialias_feather(aa_level);
    let erase_flag = erase != 0;

    // Non-accumulating multi-particle spray (rare): use row-filtered multi-stamp max coverage.
    if accumulate == 0 && point_count > 1 {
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
            return 1;
        }
        return draw_points_sampled(
            pixels_ptr,
            pixels_len,
            width,
            height,
            &brush_points,
            color_argb,
            brush_shape,
            antialias_level,
            softness,
            erase,
            false,
            selection_ptr,
            selection_len,
            None,
            ScreentoneSettings::disabled(),
        );
    }

    // Per-particle local-bbox analytic rasterization (no union-bbox scan, no samples^2 loop).
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixel_count) };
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
            if let Some(stamp) = CircleStamp::from_point(&bp, soft, feather, aa_level, width, height) {
                draw_single_circle_stamp(
                    pixels,
                    w_usize,
                    selection,
                    &stamp,
                    color_argb,
                    base_a,
                    erase_flag,
                );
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
                    if let Some(sel) = selection {
                        if sel[dst_idx] == 0 {
                            continue;
                        }
                    }
                    let px = px_i as f32 + 0.5;
                    let dist = shape_distance_to_point(px, py, x, y, radius, 0.0, 1.0, brush_shape);
                    let cov = brush_alpha(dist, radius, soft, aa_level);
                    if cov <= 0.0 {
                        continue;
                    }
                    let paint_a = (clamp01(cov * effective_base) * 255.0 + 0.5) as u32;
                    if paint_a == 0 {
                        continue;
                    }
                    let dst = pixels[dst_idx];
                    pixels[dst_idx] = if erase_flag {
                        blend_erase_u8(dst, paint_a)
                    } else {
                        blend_paint_u8(dst, sr, sg, sb, paint_a)
                    };
                }
            }
        }
    }

    1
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
