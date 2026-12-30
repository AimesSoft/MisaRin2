use crate::psd_icc::PsdIccConverter;

use super::decode::lab_d50_to_srgb_u8;

/// 渲染 Photoshop `GdFl` 渐变填充层为全画布 sRGB RGBA8888（原生色彩空间插值 + 32-bit 线性光/ICC 转换）。
pub(super) fn render_gradient_fill_rgba(
    grad: &psd::GradientFillData,
    color_mode: psd::ColorMode,
    depth: psd::PsdDepth,
    icc: Option<&PsdIccConverter>,
    width: usize,
    height: usize,
) -> Option<Vec<u8>> {
    let pixel_count = width.checked_mul(height)?;
    let mut out = vec![0u8; pixel_count.checked_mul(4)?];
    if width == 0 || height == 0 || grad.color_stops.is_empty() {
        return Some(out);
    }

    let w = width as f64;
    let h = height as f64;
    // Photoshop 渐变填充中心位于整像素 `(floor(W/2), floor(H/2))` + 偏移，
    // 终点向量取射线与包围盒交点按 scale 缩放后的整像素 floor 坐标，并在整像素 `(x, y)` 处求值。
    let cx = (w * 0.5).floor() + (grad.offset_x / 100.0) * w;
    let cy = (h * 0.5).floor() + (grad.offset_y / 100.0) * h;
    let rad = grad.angle.to_radians();
    // Photoshop angle: 0° = right (+x), 90° = up (-y)
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let scale = (grad.scale / 100.0).max(1e-4);
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let (dx_f, dy_f) = if cos_a.abs() * half_h >= sin_a.abs() * half_w {
        let sx = if cos_a >= 0.0 { 1.0 } else { -1.0 };
        let dx = half_w * scale * sx;
        let dy = if cos_a.abs() > 1e-9 {
            -dx * (sin_a / cos_a)
        } else {
            0.0
        };
        (dx, dy)
    } else {
        let sy = if sin_a >= 0.0 { 1.0 } else { -1.0 };
        let dy = -half_h * scale * sy;
        let dx = if sin_a.abs() > 1e-9 {
            -dy * (cos_a / sin_a)
        } else {
            0.0
        };
        (dx, dy)
    };
    let vx = (cx + dx_f).floor() - cx;
    let vy = (cy + dy_f).floor() - cy;
    let v_len_sq = vx * vx + vy * vy;
    let use_int_vec = v_len_sq >= 1e-6;
    let fallback_span = (w * cos_a.abs() + h * sin_a.abs()).max(1.0) * scale;
    let radial_span = (0.5 * (w * w + h * h).sqrt()).max(1.0) * scale;

    // 预计算每个像素的归一化 t 值并填充 alpha 通道
    let mut ts = vec![0.0f64; pixel_count];
    for y in 0..height {
        let py = y as f64 - cy;
        let row_idx = y * width;
        for x in 0..width {
            let px = x as f64 - cx;
            let raw_t = match &grad.gradient_type {
                b"Rdl " => ((px * px + py * py).sqrt() / radial_span).clamp(0.0, 1.0),
                b"Rflc" => {
                    if use_int_vec {
                        ((px * vx + py * vy).abs() / v_len_sq).clamp(0.0, 1.0)
                    } else {
                        ((px * cos_a - py * sin_a).abs() / (0.5 * fallback_span)).clamp(0.0, 1.0)
                    }
                }
                b"Angl" => {
                    let a = (-py).atan2(px) - rad;
                    let norm = ((-a) / std::f64::consts::TAU).rem_euclid(1.0);
                    norm.clamp(0.0, 1.0)
                }
                b"Dmnd" => {
                    let u = (px * cos_a - py * sin_a).abs();
                    let v = (px * sin_a + py * cos_a).abs();
                    let span = if use_int_vec {
                        v_len_sq.sqrt().max(1.0)
                    } else {
                        (0.5 * fallback_span).max(1.0)
                    };
                    ((u + v) / span).clamp(0.0, 1.0)
                }
                _ => {
                    if use_int_vec {
                        (0.5 + (px * vx + py * vy) / (2.0 * v_len_sq)).clamp(0.0, 1.0)
                    } else {
                        (0.5 + (px * cos_a - py * sin_a) / fallback_span).clamp(0.0, 1.0)
                    }
                }
            };
            let t = if grad.reverse { 1.0 - raw_t } else { raw_t };
            let pi = row_idx + x;
            ts[pi] = t;
            let a = sample_gradient_opacity(&grad.opacity_stops, t);
            out[pi * 4 + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    let first_raw = grad.color_stops[0].raw_color;
    match first_raw {
        psd::GradientStopColor::Cmyk(_) => {
            let mut cmyk_ink = Vec::with_capacity(pixel_count * 4);
            for &t in &ts {
                let [c, m, y, k] = sample_gradient_cmyk(&grad.color_stops, t);
                cmyk_ink.push((c.clamp(0.0, 100.0) * 2.55).round() as u8);
                cmyk_ink.push((m.clamp(0.0, 100.0) * 2.55).round() as u8);
                cmyk_ink.push((y.clamp(0.0, 100.0) * 2.55).round() as u8);
                cmyk_ink.push((k.clamp(0.0, 100.0) * 2.55).round() as u8);
            }
            if let Some(rgb) = icc.and_then(|c| c.convert_cmyk_ink_to_rgb(&cmyk_ink)) {
                for (px, s) in out.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                    px[0] = s[0];
                    px[1] = s[1];
                    px[2] = s[2];
                }
            } else {
                for (px, ink) in out.chunks_exact_mut(4).zip(cmyk_ink.chunks_exact(4)) {
                    let c = ink[0] as f64 / 255.0;
                    let m = ink[1] as f64 / 255.0;
                    let y = ink[2] as f64 / 255.0;
                    let k = ink[3] as f64 / 255.0;
                    px[0] = ((1.0 - c) * (1.0 - k) * 255.0).round() as u8;
                    px[1] = ((1.0 - m) * (1.0 - k) * 255.0).round() as u8;
                    px[2] = ((1.0 - y) * (1.0 - k) * 255.0).round() as u8;
                }
            }
        }
        psd::GradientStopColor::Lab(_) => {
            for (px, &t) in out.chunks_exact_mut(4).zip(ts.iter()) {
                let [l, a, b] = sample_gradient_lab(&grad.color_stops, t);
                let (r, g, bl) = lab_d50_to_srgb_u8(l as f32, a as f32, b as f32);
                px[0] = r;
                px[1] = g;
                px[2] = bl;
            }
        }
        psd::GradientStopColor::Gray(_) => {
            if depth == psd::PsdDepth::ThirtyTwo {
                let mut gray_f32 = Vec::with_capacity(pixel_count);
                for &t in &ts {
                    let gry = sample_gradient_gray(&grad.color_stops, t);
                    gray_f32.push((1.0 - gry / 100.0).clamp(0.0, 1.0) as f32);
                }
                if let Some(rgb) = icc.and_then(|c| c.convert_f32_gray_to_srgb_u8(&gray_f32)) {
                    for (px, s) in out.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                        px[0] = s[0];
                        px[1] = s[1];
                        px[2] = s[2];
                    }
                } else {
                    for (px, &g) in out.chunks_exact_mut(4).zip(gray_f32.iter()) {
                        let v = linear_f32_to_srgb_u8(g);
                        px[0] = v;
                        px[1] = v;
                        px[2] = v;
                    }
                }
            } else {
                for (px, &t) in out.chunks_exact_mut(4).zip(ts.iter()) {
                    let gry = sample_gradient_gray(&grad.color_stops, t);
                    let v = ((1.0 - gry / 100.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[0] = v;
                    px[1] = v;
                    px[2] = v;
                }
                if let Some(conv) = icc {
                    conv.convert_rgba_in_place(&mut out);
                }
            }
        }
        psd::GradientStopColor::Rgb(_) => {
            if depth == psd::PsdDepth::ThirtyTwo && color_mode == psd::ColorMode::Rgb {
                let mut rgb_f32 = Vec::with_capacity(pixel_count * 3);
                for &t in &ts {
                    let [r, g, b] = sample_gradient_rgb_f64(&grad.color_stops, t);
                    rgb_f32.push((r / 255.0).clamp(0.0, 1.0) as f32);
                    rgb_f32.push((g / 255.0).clamp(0.0, 1.0) as f32);
                    rgb_f32.push((b / 255.0).clamp(0.0, 1.0) as f32);
                }
                if let Some(rgb) = icc.and_then(|c| c.convert_f32_rgb_to_srgb_u8(&rgb_f32)) {
                    for (px, s) in out.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                        px[0] = s[0];
                        px[1] = s[1];
                        px[2] = s[2];
                    }
                } else {
                    for (px, s) in out.chunks_exact_mut(4).zip(rgb_f32.chunks_exact(3)) {
                        px[0] = linear_f32_to_srgb_u8(s[0]);
                        px[1] = linear_f32_to_srgb_u8(s[1]);
                        px[2] = linear_f32_to_srgb_u8(s[2]);
                    }
                }
            } else {
                for (px, &t) in out.chunks_exact_mut(4).zip(ts.iter()) {
                    let [r, g, b] = sample_gradient_rgb_f64(&grad.color_stops, t);
                    px[0] = r.round().clamp(0.0, 255.0) as u8;
                    px[1] = g.round().clamp(0.0, 255.0) as u8;
                    px[2] = b.round().clamp(0.0, 255.0) as u8;
                }
                if let Some(conv) = icc {
                    conv.convert_rgba_in_place(&mut out);
                }
            }
        }
    }

    Some(out)
}

#[inline]
pub(super) fn linear_f32_to_srgb_u8(v: f32) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    if v >= 1.0 {
        return 255;
    }
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn gradient_bracket(stops: &[psd::GradientColorStop], t: f64) -> (usize, usize, f64) {
    if stops.len() <= 1 || t <= stops[0].location {
        return (0, 0, 0.0);
    }
    let last = stops.len() - 1;
    if t >= stops[last].location {
        return (last, last, 0.0);
    }
    for i in 0..last {
        let a = &stops[i];
        let b = &stops[i + 1];
        if t <= b.location {
            let span = (b.location - a.location).max(1e-6);
            let w = gradient_midpoint_weight((t - a.location) / span, a.midpoint);
            return (i, i + 1, w);
        }
    }
    (last, last, 0.0)
}

fn sample_gradient_rgb_f64(stops: &[psd::GradientColorStop], t: f64) -> [f64; 3] {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_rgb = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Rgb(c) => c,
        _ => [s.color[0] as f64, s.color[1] as f64, s.color[2] as f64],
    };
    let a = to_rgb(&stops[i0]);
    let b = to_rgb(&stops[i1]);
    [
        a[0] * (1.0 - w) + b[0] * w,
        a[1] * (1.0 - w) + b[1] * w,
        a[2] * (1.0 - w) + b[2] * w,
    ]
}

fn sample_gradient_cmyk(stops: &[psd::GradientColorStop], t: f64) -> [f64; 4] {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_cmyk = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Cmyk(c) => c,
        _ => [0.0, 0.0, 0.0, 0.0],
    };
    let a = to_cmyk(&stops[i0]);
    let b = to_cmyk(&stops[i1]);
    [
        a[0] * (1.0 - w) + b[0] * w,
        a[1] * (1.0 - w) + b[1] * w,
        a[2] * (1.0 - w) + b[2] * w,
        a[3] * (1.0 - w) + b[3] * w,
    ]
}

fn sample_gradient_lab(stops: &[psd::GradientColorStop], t: f64) -> [f64; 3] {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_lab = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Lab(c) => c,
        _ => [0.0, 0.0, 0.0],
    };
    let a = to_lab(&stops[i0]);
    let b = to_lab(&stops[i1]);
    [
        a[0] * (1.0 - w) + b[0] * w,
        a[1] * (1.0 - w) + b[1] * w,
        a[2] * (1.0 - w) + b[2] * w,
    ]
}

fn sample_gradient_gray(stops: &[psd::GradientColorStop], t: f64) -> f64 {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_gray = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Gray(g) => g,
        _ => 100.0 - (s.color[0] as f64 / 255.0) * 100.0,
    };
    let a = to_gray(&stops[i0]);
    let b = to_gray(&stops[i1]);
    a * (1.0 - w) + b * w
}

fn gradient_midpoint_weight(local_t: f64, midpoint_pct: f64) -> f64 {
    let t = local_t.clamp(0.0, 1.0);
    let m = (midpoint_pct / 100.0).clamp(0.05, 0.95);
    let u = if (m - 0.5).abs() < 1e-4 {
        t
    } else if t <= m {
        0.5 * (t / m)
    } else {
        0.5 + 0.5 * ((t - m) / (1.0 - m))
    };
    // Photoshop 渐变默认 100% 平滑度（Intr=4096）：线性与三次 Hermite 的 50/50 混合，
    // 在端点 0/0.5/1 严格保值，在中间段平滑过渡。
    0.5 * u + 0.5 * (u * u * (3.0 - 2.0 * u))
}

fn sample_gradient_opacity(stops: &[psd::GradientOpacityStop], t: f64) -> f64 {
    if stops.is_empty() {
        return 1.0;
    }
    if stops.len() == 1 || t <= stops[0].location {
        return stops[0].opacity;
    }
    let last = &stops[stops.len() - 1];
    if t >= last.location {
        return last.opacity;
    }
    for win in stops.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if t <= b.location {
            let span = (b.location - a.location).max(1e-6);
            let w = gradient_midpoint_weight((t - a.location) / span, a.midpoint);
            return a.opacity * (1.0 - w) + b.opacity * w;
        }
    }
    last.opacity
}
