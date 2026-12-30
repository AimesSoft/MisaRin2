use super::primitives::*;
use super::sampled_stamp::draw_points_sampled;

pub(super) fn mix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846ca68b);
    h ^= h >> 16;
    h
}

pub(super) fn brush_random_rotation_radians(center_x: f32, center_y: f32, seed: u32) -> f32 {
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

pub(super) fn brush_random_unit(center_x: f32, center_y: f32, seed: u32, salt: u32) -> f32 {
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

pub(super) fn brush_scatter_offset(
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

pub(super) fn stroke_stamp_spacing(radius: f32, spacing: f32) -> f32 {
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

pub(super) fn custom_mask_half_extents(
    radius: f32,
    mask_width: u32,
    mask_height: u32,
) -> (f32, f32) {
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

pub(super) fn projected_half_extent_along_direction(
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

pub(super) fn stroke_stamp_spacing_custom_mask(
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

pub(super) type BrushPoint = StampPoint;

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
