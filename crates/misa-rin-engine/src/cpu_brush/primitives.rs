use std::f32::consts::{FRAC_1_SQRT_2, PI};

#[cfg(not(target_family = "wasm"))]
pub(super) const PARALLEL_BBOX_PIXEL_THRESHOLD: usize = 8_192;

pub(super) const EPS: f32 = 1.0e-6;
pub(super) const SUBPIXEL_RADIUS_LIMIT: f32 = 0.6;
pub(super) const HALF_PIXEL: f32 = 0.5;
pub(super) const SUPERSAMPLE_DIAMETER_THRESHOLD: f32 = 10.0;
pub(super) const SUPERSAMPLE_FINE_DIAMETER: f32 = 1.0;
pub(super) const MIN_STAMP_SPACING_PX: f32 = 0.25;
pub(super) const MAX_GENERAL_SUPERSAMPLE_AXIS: u32 = 4;
pub(super) const MIN_INTEGRATION_SLICES: i32 = 6;
pub(super) const MAX_INTEGRATION_SLICES: i32 = 20;

#[derive(Clone, Copy)]
pub(super) struct ScreentoneSettings {
    pub(super) enabled: bool,
    pub(super) spacing: f32,
    pub(super) dot_size: f32,
    pub(super) rot_sin: f32,
    pub(super) rot_cos: f32,
    pub(super) softness: f32,
    pub(super) shape: u32,
}

impl ScreentoneSettings {
    pub(super) fn disabled() -> Self {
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

pub(super) fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Selection masks store 8-bit coverage. Callers validate the mask size
/// once before the pixel loops. No selection means full coverage.
#[inline]
pub(super) fn selection_alpha(selection: Option<&[u8]>, index: usize) -> f32 {
    selection.map_or(1.0, |mask| mask[index] as f32 * (1.0 / 255.0))
}

pub(super) fn antialias_feather(level: u32) -> f32 {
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

pub(super) fn antialias_samples_per_axis(level: u32) -> u32 {
    let clamped = level.min(9);
    if clamped <= 3 {
        1u32 << clamped
    } else {
        8 + (clamped - 3) * 2
    }
}

pub(super) fn screentone_settings_from_params(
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

pub(super) fn screentone_mask_at(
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

pub(super) fn needs_supersampling(radius: f32, antialias_level: u32) -> bool {
    if antialias_level == 0 || radius <= 0.0 {
        return false;
    }
    let diameter = radius * 2.0;
    if diameter < SUPERSAMPLE_FINE_DIAMETER {
        return true;
    }
    diameter < SUPERSAMPLE_DIAMETER_THRESHOLD
}

pub(super) fn supersample_factor(radius: f32) -> i32 {
    let diameter = radius * 2.0;
    if diameter < SUPERSAMPLE_FINE_DIAMETER {
        return 6;
    }
    if diameter < SUPERSAMPLE_DIAMETER_THRESHOLD {
        return 3;
    }
    1
}

pub(super) fn brush_alpha(dist: f32, radius: f32, softness: f32, aa_level: u32) -> f32 {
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

pub(super) fn radial_coverage(
    distance: f32,
    radius: f32,
    feather: f32,
    antialias_level: u32,
) -> f32 {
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

pub(super) fn integration_slices_for_radius(radius: f32) -> i32 {
    let scaled =
        (radius * 32.0).clamp(MIN_INTEGRATION_SLICES as f32, MAX_INTEGRATION_SLICES as f32);
    let rounded = scaled.round() as i32;
    rounded.clamp(MIN_INTEGRATION_SLICES, MAX_INTEGRATION_SLICES)
}

pub(super) fn vertical_intersection_length(sample_x: f32, cx: f32, cy: f32, radius: f32) -> f32 {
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

pub(super) fn projected_pixel_coverage(dx: f32, dy: f32, radius: f32) -> f32 {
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
pub(super) fn circle_geom_sample_alpha(dist: f32, radius: f32, soft: f32) -> f32 {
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
pub(super) fn supersample_circle_geom_coverage(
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

pub(super) fn supersample_circle_coverage(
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

pub(super) fn compute_pixel_coverage(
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

pub(super) fn rotate_to_brush_space(x: f32, y: f32, rot_sin: f32, rot_cos: f32) -> (f32, f32) {
    (x * rot_cos + y * rot_sin, -x * rot_sin + y * rot_cos)
}

#[derive(Clone, Copy)]
pub(super) struct CustomMaskView<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) data: &'a [u8],
}

pub(super) fn custom_mask_view_from_params<'a>(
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

pub(super) fn custom_mask_alpha(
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

pub(super) fn tri_vert(i: u32) -> (f32, f32) {
    match i {
        0 => (0.0, -1.0),
        1 => (0.866025404, 0.5),
        _ => (-0.866025404, 0.5),
    }
}

pub(super) fn star_vert(i: u32) -> (f32, f32) {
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

pub(super) fn segment_distance(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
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

pub(super) fn signed_distance_box(px: f32, py: f32, half: f32) -> f32 {
    let dx = px.abs() - half;
    let dy = py.abs() - half;
    let outside = (dx.max(0.0) * dx.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt();
    let inside = dx.max(dy).min(0.0);
    outside + inside
}

pub(super) fn signed_distance_triangle_unit(px: f32, py: f32) -> f32 {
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

pub(super) fn signed_distance_star_unit(px: f32, py: f32) -> f32 {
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

pub(super) fn shape_distance_to_point(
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

pub(super) fn unpack_a(argb: u32) -> f32 {
    ((argb >> 24) & 0xff) as f32 / 255.0
}

pub(super) fn unpack_r(argb: u32) -> f32 {
    ((argb >> 16) & 0xff) as f32 / 255.0
}

pub(super) fn unpack_g(argb: u32) -> f32 {
    ((argb >> 8) & 0xff) as f32 / 255.0
}

pub(super) fn unpack_b(argb: u32) -> f32 {
    (argb & 0xff) as f32 / 255.0
}

pub(super) fn pack_argb(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let aa = (clamp01(a) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let rr = (clamp01(r) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let gg = (clamp01(g) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let bb = (clamp01(b) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    (aa << 24) | (rr << 16) | (gg << 8) | bb
}

#[inline(always)]
pub(super) fn div_255_round(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

#[inline(always)]
pub(super) fn blend_paint_u8(dst: u32, sr: u32, sg: u32, sb: u32, sa: u32) -> u32 {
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
pub(super) fn blend_erase_u8(dst: u32, ea: u32) -> u32 {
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

pub(super) fn blend_paint(dst: u32, src_r: f32, src_g: f32, src_b: f32, src_a: f32) -> u32 {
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

pub(super) fn blend_erase(dst: u32, erase_a: f32) -> u32 {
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
