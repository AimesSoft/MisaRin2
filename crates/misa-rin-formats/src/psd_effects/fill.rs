use crate::psd_icc::PsdIccConverter;

/// Render a tiled/scaled/phase-shifted Photoshop Pattern (`Patt` + `PtFl` / `patternFill`) to RGBA8888.
pub(crate) fn render_pattern_rgba(
    pat: &psd::PatternData,
    fill: &psd::PatternFillData,
    width: usize,
    height: usize,
    origin_x: f64,
    origin_y: f64,
    icc: Option<&PsdIccConverter>,
) -> Option<Vec<u8>> {
    let pw = pat.width as usize;
    let ph = pat.height as usize;
    if pw == 0 || ph == 0 || pat.rgba.len() < pw * ph * 4 {
        return None;
    }
    let pixel_count = width.checked_mul(height)?;
    let mut out = vec![0u8; pixel_count.checked_mul(4)?];
    if width == 0 || height == 0 {
        return Some(out);
    }

    let scale = (fill.scale / 100.0).max(0.01);
    let ox = origin_x + fill.phase_x;
    let oy = origin_y + fill.phase_y;
    let exact_1x = (scale - 1.0).abs() < 1e-4
        && (ox - ox.round()).abs() < 1e-4
        && (oy - oy.round()).abs() < 1e-4;

    if exact_1x {
        let iox = ox.round() as isize;
        let ioy = oy.round() as isize;
        let pwi = pw as isize;
        let phi = ph as isize;
        for y in 0..height {
            let sy = ((y as isize - ioy).rem_euclid(phi)) as usize;
            let src_row = sy * pw * 4;
            let dst_row = y * width * 4;
            for x in 0..width {
                let sx = ((x as isize - iox).rem_euclid(pwi)) as usize;
                let si = src_row + sx * 4;
                let di = dst_row + x * 4;
                out[di] = pat.rgba[si];
                out[di + 1] = pat.rgba[si + 1];
                out[di + 2] = pat.rgba[si + 2];
                out[di + 3] = pat.rgba[si + 3];
            }
        }
    } else {
        let pw_f = pw as f64;
        let ph_f = ph as f64;
        for y in 0..height {
            let sy = ((y as f64 - oy) / scale).rem_euclid(ph_f);
            let y0 = sy.floor() as usize % ph;
            let y1 = (y0 + 1) % ph;
            let fy = sy - sy.floor();
            let dst_row = y * width * 4;
            for x in 0..width {
                let sx = ((x as f64 - ox) / scale).rem_euclid(pw_f);
                let x0 = sx.floor() as usize % pw;
                let x1 = (x0 + 1) % pw;
                let fx = sx - sx.floor();

                let i00 = (y0 * pw + x0) * 4;
                let i10 = (y0 * pw + x1) * 4;
                let i01 = (y1 * pw + x0) * 4;
                let i11 = (y1 * pw + x1) * 4;

                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;

                let di = dst_row + x * 4;
                for c in 0..4 {
                    let v = pat.rgba[i00 + c] as f64 * w00
                        + pat.rgba[i10 + c] as f64 * w10
                        + pat.rgba[i01 + c] as f64 * w01
                        + pat.rgba[i11 + c] as f64 * w11;
                    out[di + c] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    if let Some(conv) = icc {
        conv.convert_rgba_in_place(&mut out);
    }

    Some(out)
}

/// Sample a Photoshop gradient color stop list at `t in 0..=1`.
pub(crate) fn sample_gradient_color(stops: &[psd::GradientColorStop], t: f64) -> [u8; 3] {
    if stops.is_empty() {
        return [0, 0, 0];
    }
    if stops.len() == 1 || t <= stops[0].location {
        return stops[0].color;
    }
    let last = &stops[stops.len() - 1];
    if t >= last.location {
        return last.color;
    }
    for win in stops.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if t <= b.location {
            let span = (b.location - a.location).max(1e-6);
            let w = gradient_midpoint_weight((t - a.location) / span, a.midpoint);
            let r = (a.color[0] as f64 * (1.0 - w) + b.color[0] as f64 * w)
                .round()
                .clamp(0.0, 255.0) as u8;
            let g = (a.color[1] as f64 * (1.0 - w) + b.color[1] as f64 * w)
                .round()
                .clamp(0.0, 255.0) as u8;
            let bl = (a.color[2] as f64 * (1.0 - w) + b.color[2] as f64 * w)
                .round()
                .clamp(0.0, 255.0) as u8;
            return [r, g, bl];
        }
    }
    last.color
}

/// Sample a Photoshop gradient opacity stop list at `t in 0..=1`.
pub(crate) fn sample_gradient_opacity(stops: &[psd::GradientOpacityStop], t: f64) -> f64 {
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

fn gradient_midpoint_weight(local_t: f64, midpoint_pct: f64) -> f64 {
    let t = local_t.clamp(0.0, 1.0);
    let m = (midpoint_pct / 100.0).clamp(0.05, 0.95);
    if (m - 0.5).abs() < 1e-4 {
        return t;
    }
    if t <= m {
        0.5 * (t / m)
    } else {
        0.5 + 0.5 * ((t - m) / (1.0 - m))
    }
}

/// Render a gradient into a full `(width x height)` RGBA8888 buffer aligned either to
/// `align_bounds = (min_x, min_y, max_x, max_y)` (when `grad.align_with_layer == true`)
/// or to the full canvas.
pub(super) fn render_gradient_for_effect(
    grad: &psd::GradientFillData,
    width: usize,
    height: usize,
    align_bounds: (usize, usize, usize, usize),
    icc: Option<&PsdIccConverter>,
) -> Vec<u8> {
    let mut out = vec![0u8; width * height * 4];
    if width == 0 || height == 0 || grad.color_stops.is_empty() {
        return out;
    }

    let (bx0, by0, bx1, by1) = if grad.align_with_layer
        && align_bounds.2 > align_bounds.0
        && align_bounds.3 > align_bounds.1
    {
        align_bounds
    } else {
        (0, 0, width, height)
    };
    let bw = (bx1 - bx0).max(1) as f64;
    let bh = (by1 - by0).max(1) as f64;
    let cx = bx0 as f64 + bw * 0.5 + (grad.offset_x / 100.0) * bw;
    let cy = by0 as f64 + bh * 0.5 + (grad.offset_y / 100.0) * bh;

    let rad = grad.angle.to_radians();
    let dx = rad.cos();
    let dy = -rad.sin();
    let scale = (grad.scale / 100.0).max(1e-4);
    let proj_span = (bw * dx.abs() + bh * dy.abs()).max(1.0) * scale;
    let radial_span = (0.5 * (bw * bw + bh * bh).sqrt()).max(1.0) * scale;

    for y in 0..height {
        let py = (y as f64 + 0.5) - cy;
        let row_off = y * width * 4;
        for x in 0..width {
            let px = (x as f64 + 0.5) - cx;
            let raw_t = match &grad.gradient_type {
                b"Rdl " => ((px * px + py * py).sqrt() / radial_span).clamp(0.0, 1.0),
                b"Rflc" => ((px * dx + py * dy).abs() / (0.5 * proj_span)).clamp(0.0, 1.0),
                b"Angl" => {
                    let a = (-py).atan2(px) - rad;
                    ((-a) / (2.0 * std::f64::consts::PI))
                        .rem_euclid(1.0)
                        .clamp(0.0, 1.0)
                }
                b"Dmnd" => {
                    let u = (px * dx + py * dy).abs();
                    let v = (-px * dy + py * dx).abs();
                    ((u + v) / (0.5 * proj_span)).clamp(0.0, 1.0)
                }
                _ => (0.5 + (px * dx + py * dy) / proj_span).clamp(0.0, 1.0),
            };
            let t = if grad.reverse { 1.0 - raw_t } else { raw_t };
            let [r, g, b] = sample_gradient_color(&grad.color_stops, t);
            let a = sample_gradient_opacity(&grad.opacity_stops, t);
            let di = row_off + x * 4;
            out[di] = r;
            out[di + 1] = g;
            out[di + 2] = b;
            out[di + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    if let Some(conv) = icc {
        conv.convert_rgba_in_place(&mut out);
    }
    out
}

