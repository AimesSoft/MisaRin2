use super::circle_stamp::{draw_circle_stamps_multi_ex, draw_single_circle_stamp, CircleStamp};
use super::dab_resources::{composite_brush_pixel, BrushRenderExtras, BrushTarget};
use super::sampled_stamp::draw_points_sampled_ex;
use super::segment_sampling::BrushPoint;
use super::primitives::*;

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
