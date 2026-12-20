//! Photoshop Layer Effects (`lfx2`/`lmfx`/`lfxs`/`lrFX`) and Pattern (`PtFl`/`Patt`) rendering engine.

use crate::blend::{blend_argb, blend_argb_with_fill, blend_atop_rgb};
use crate::psd_icc::PsdIccConverter;
use crate::rin::CanvasLayerBlendMode;

/// Context shared across layer/group effect rendering for a single PSD document.
pub(crate) struct EffectContext<'a> {
    pub psd: &'a psd::Psd,
    pub icc: Option<&'a PsdIccConverter>,
    pub width: usize,
    pub height: usize,
    /// Padding added around canvas edges (when off-canvas pixels participate in effects).
    pub pad: usize,
    /// Optional layer reference point (`fxrp`) in document coordinates `(x, y)`.
    pub reference_point: Option<(f64, f64)>,
}

impl<'a> EffectContext<'a> {
    pub fn global_angle(&self) -> f64 {
        self.psd.global_angle() as f64
    }

    pub fn global_altitude(&self) -> f64 {
        self.psd.global_altitude() as f64
    }

    fn convert_rgb(&self, rgb: [u8; 3]) -> [u8; 3] {
        if let Some(conv) = self.icc {
            let mut px = [rgb[0], rgb[1], rgb[2], 255];
            conv.convert_rgba_in_place(&mut px);
            [px[0], px[1], px[2]]
        } else {
            rgb
        }
    }
}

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
fn render_gradient_for_effect(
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

/// Compute non-zero alpha bounding box `(min_x, min_y, max_x, max_y)` (half-open).
fn alpha_bbox(alpha: &[f32], width: usize, height: usize) -> (usize, usize, usize, usize) {
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            if alpha[row + x] > 1e-4 {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x + 1 > max_x {
                    max_x = x + 1;
                }
                if y + 1 > max_y {
                    max_y = y + 1;
                }
            }
        }
    }
    (min_x, min_y, max_x, max_y)
}

/// 1D squared Euclidean Distance Transform (Felzenszwalb & Huttenlocher, O(n)).
fn edt_1d(f: &[f32], out: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;

    for q in 1..n {
        let fq = f[q];
        if fq >= 1e18 {
            continue;
        }
        let qf = q as f32;
        loop {
            let vk = v[k];
            let fvk = f[vk];
            if fvk >= 1e18 {
                // Replace infinite initial parabola directly
                v[k] = q;
                z[k] = f32::NEG_INFINITY;
                z[k + 1] = f32::INFINITY;
                break;
            }
            let vkf = vk as f32;
            let s = ((fq + qf * qf) - (fvk + vkf * vkf)) / (2.0 * qf - 2.0 * vkf);
            if s <= z[k] {
                if k == 0 {
                    v[0] = q;
                    z[0] = f32::NEG_INFINITY;
                    z[1] = f32::INFINITY;
                    break;
                }
                k -= 1;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f32::INFINITY;
                break;
            }
        }
    }

    k = 0;
    for q in 0..n {
        let qf = q as f32;
        while z[k + 1] < qf {
            k += 1;
        }
        let vk = v[k];
        let d = qf - vk as f32;
        out[q] = (d * d + f[vk]).min(1e19);
    }
}

/// 2D Euclidean Distance Transform (Felzenszwalb & Huttenlocher, O(W * H)).
/// Returns Euclidean distance `sqrt(min_q ((p-q)^2 + g(q)))` for every pixel.
pub(crate) fn edt_2d(seed_costs: &[f32], width: usize, height: usize) -> Vec<f32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let max_dim = width.max(height);
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];
    let mut col_in = vec![0.0f32; height];
    let mut col_out = vec![0.0f32; height];
    let mut temp = vec![0.0f32; width * height];

    // Vertical pass
    for x in 0..width {
        for y in 0..height {
            col_in[y] = seed_costs[y * width + x];
        }
        edt_1d(&col_in, &mut col_out, &mut v[..height], &mut z[..=height]);
        for y in 0..height {
            temp[y * width + x] = col_out[y];
        }
    }

    // Horizontal pass
    let mut out = vec![0.0f32; width * height];
    for y in 0..height {
        let row = y * width;
        edt_1d(
            &temp[row..row + width],
            &mut out[row..row + width],
            &mut v[..width],
            &mut z[..=width],
        );
    }

    for d in &mut out {
        *d = d.max(0.0).sqrt();
    }
    out
}

/// Photoshop-accurate circular alpha expansion:
/// `expand(a, R)(p) = clamp(max_{||p-q|| <= ceil(R)} (a(q) + R - ||p-q||), 0.0, 1.0)`.
///
/// For `R <= 18.0`, evaluates the exact circular disk maximum (preserving subpixel antialiasing,
/// feathered alpha ramps, and partial mask density identically to Photoshop).
/// For `R > 18.0`, uses O(W * H) Felzenszwalb 2D EDT for fast linear-time distance computation.
pub(crate) fn expand_alpha_field(
    alpha: &[f32],
    width: usize,
    height: usize,
    radius: f32,
) -> Vec<f32> {
    if radius <= 1e-4 || width == 0 || height == 0 {
        return alpha.to_vec();
    }

    let (bx0, by0, bx1, by1) = alpha_bbox(alpha, width, height);
    if bx0 >= bx1 || by0 >= by1 {
        return vec![0.0f32; width * height];
    }

    if radius <= 18.0 {
        let r_ceil = radius.ceil() as isize;
        let r_lim = radius + 1.0;
        let r_lim_sq = r_lim * r_lim;
        let mut offsets: Vec<(isize, isize, f32)> = Vec::new();
        for dy in -r_ceil..=r_ceil {
            for dx in -r_ceil..=r_ceil {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let d2 = (dx * dx + dy * dy) as f32;
                if d2 < r_lim_sq {
                    let dist = d2.sqrt();
                    offsets.push((dx, dy, radius - dist));
                }
            }
        }

        let mut out = alpha.to_vec();
        let rx0 = bx0.saturating_sub(r_ceil as usize);
        let ry0 = by0.saturating_sub(r_ceil as usize);
        let rx1 = (bx1 + r_ceil as usize).min(width);
        let ry1 = (by1 + r_ceil as usize).min(height);
        let wi = width as isize;
        let hi = height as isize;

        for y in ry0..ry1 {
            let yi = y as isize;
            let row = y * width;
            for x in rx0..rx1 {
                let mut best = alpha[row + x];
                if best >= 0.9999 {
                    out[row + x] = 1.0;
                    continue;
                }
                let xi = x as isize;
                for &(dx, dy, bias) in &offsets {
                    let sx = xi + dx;
                    let sy = yi + dy;
                    if sx >= 0 && sx < wi && sy >= 0 && sy < hi {
                        let a = alpha[sy as usize * width + sx as usize];
                        if a > 0.0 {
                            let cand = a + bias;
                            if cand > best {
                                best = cand;
                                if best >= 1.0 {
                                    best = 1.0;
                                    break;
                                }
                            }
                        }
                    }
                }
                out[row + x] = best.clamp(0.0, 1.0);
            }
        }
        return out;
    }

    // Large-radius O(W * H) Felzenszwalb 2D EDT path
    const INF: f32 = 1e19;
    let mut seeds = vec![INF; width * height];
    for (dst, &a) in seeds.iter_mut().zip(alpha.iter()) {
        if a >= 0.5 {
            *dst = 0.0;
        }
    }
    let dist = edt_2d(&seeds, width, height);
    let mut out = vec![0.0f32; width * height];
    for i in 0..out.len() {
        let cov = (radius + 0.5 - dist[i]).clamp(0.0, 1.0);
        out[i] = cov.max(alpha[i]);
    }
    out
}

/// Photoshop-accurate circular alpha shrinkage (exact dual of `expand_alpha_field`):
/// `shrink(a, R) = 1.0 - expand(1.0 - a, R)`.
/// Pixels outside the canvas are treated as `alpha = 0.0` (so `1.0 - a = 1.0`),
/// ensuring shapes touching canvas borders shrink inward cleanly when `pad == 0`.
pub(crate) fn shrink_alpha_field(
    alpha: &[f32],
    width: usize,
    height: usize,
    radius: f32,
) -> Vec<f32> {
    if radius <= 1e-4 || width == 0 || height == 0 {
        return alpha.to_vec();
    }

    let (bx0, by0, bx1, by1) = alpha_bbox(alpha, width, height);
    if bx0 >= bx1 || by0 >= by1 {
        return vec![0.0f32; width * height];
    }

    if radius <= 18.0 {
        let r_ceil = radius.ceil() as isize;
        let r_lim = radius + 1.0;
        let r_lim_sq = r_lim * r_lim;
        let mut offsets: Vec<(isize, isize, f32)> = Vec::new();
        for dy in -r_ceil..=r_ceil {
            for dx in -r_ceil..=r_ceil {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let d2 = (dx * dx + dy * dy) as f32;
                if d2 < r_lim_sq {
                    offsets.push((dx, dy, radius - d2.sqrt()));
                }
            }
        }

        let mut out = vec![0.0f32; width * height];
        let wi = width as isize;
        let hi = height as isize;

        for y in by0..by1 {
            let yi = y as isize;
            let row = y * width;
            for x in bx0..bx1 {
                let a_self = alpha[row + x];
                if a_self <= 1e-4 {
                    continue;
                }
                let mut best_inv = 1.0 - a_self;
                let xi = x as isize;
                for &(dx, dy, bias) in &offsets {
                    let sx = xi + dx;
                    let sy = yi + dy;
                    let inv_a = if sx >= 0 && sx < wi && sy >= 0 && sy < hi {
                        1.0 - alpha[sy as usize * width + sx as usize]
                    } else {
                        1.0
                    };
                    if inv_a > 0.0 {
                        let cand = inv_a + bias;
                        if cand > best_inv {
                            best_inv = cand;
                            if best_inv >= 1.0 {
                                best_inv = 1.0;
                                break;
                            }
                        }
                    }
                }
                out[row + x] = (1.0 - best_inv).clamp(0.0, 1.0);
            }
        }
        return out;
    }

    const INF: f32 = 1e19;
    let mut seeds = vec![INF; width * height];
    for (dst, &a) in seeds.iter_mut().zip(alpha.iter()) {
        if a < 0.5 {
            *dst = 0.0;
        }
    }
    let dist = edt_2d(&seeds, width, height);
    let mut out = vec![0.0f32; width * height];
    for i in 0..out.len() {
        let shrunk = (dist[i] - radius - 0.5).clamp(0.0, 1.0);
        out[i] = shrunk.min(alpha[i]);
    }
    out
}

/// Separable Gaussian blur on an `f32` single-channel buffer.
/// `outside_val` specifies the boundary value outside `[0, W) x [0, H)` (0.0 for Drop Shadow/Outer Glow, 1.0 for inverted Inner Shadow/Glow).
pub(crate) fn gaussian_blur_f32(
    src: &[f32],
    width: usize,
    height: usize,
    sigma: f32,
    outside_val: f32,
) -> Vec<f32> {
    if sigma <= 0.1 || width == 0 || height == 0 {
        return src.to_vec();
    }

    let radius = (3.0 * sigma).ceil().max(1.0) as usize;
    let work_est = width.saturating_mul(height).saturating_mul(radius);
    if work_est > 50_000_000 {
        return box_blur_3pass_f32(src, width, height, sigma, outside_val);
    }

    let klen = radius * 2 + 1;
    let mut kernel = vec![0.0f32; klen];
    let inv_2s2 = 1.0 / (2.0 * (sigma as f64) * (sigma as f64));
    let mut sum = 0.0f64;
    for i in 0..klen {
        let d = i as isize - radius as isize;
        let w = (-(d * d) as f64 * inv_2s2).exp();
        kernel[i] = w as f32;
        sum += w;
    }
    let inv_sum = (1.0 / sum) as f32;
    for k in &mut kernel {
        *k *= inv_sum;
    }

    let mut temp = vec![0.0f32; width * height];
    let wi = width as isize;
    let hi = height as isize;
    let ri = radius as isize;

    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let xi = x as isize;
            let mut acc = 0.0f32;
            for k in -ri..=ri {
                let sx = xi + k;
                let v = if sx >= 0 && sx < wi {
                    src[row + sx as usize]
                } else {
                    outside_val
                };
                acc += v * kernel[(k + ri) as usize];
            }
            temp[row + x] = acc;
        }
    }

    let mut out = vec![0.0f32; width * height];
    for y in 0..height {
        let yi = y as isize;
        let row = y * width;
        for x in 0..width {
            let mut acc = 0.0f32;
            for k in -ri..=ri {
                let sy = yi + k;
                let v = if sy >= 0 && sy < hi {
                    temp[sy as usize * width + x]
                } else {
                    outside_val
                };
                acc += v * kernel[(k + ri) as usize];
            }
            out[row + x] = acc.clamp(0.0, 1.0);
        }
    }
    out
}

fn box_blur_3pass_f32(
    src: &[f32],
    width: usize,
    height: usize,
    sigma: f32,
    outside_val: f32,
) -> Vec<f32> {
    let s = sigma as f64;
    let w_ideal = ((12.0 * s * s / 3.0) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl % 2 == 0 && wl > 1 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal =
        (12.0 * s * s - 3.0 * (wl * wl) as f64 - 12.0 * wl as f64 - 9.0) / (-4.0 * wl as f64 - 4.0);
    let m = m_ideal.round().clamp(0.0, 3.0) as usize;

    let mut cur = src.to_vec();
    let mut tmp = vec![0.0f32; width * height];
    for pass in 0..3 {
        let box_w = if pass < m { wl } else { wu };
        let r = box_w / 2;
        if r == 0 {
            continue;
        }
        let inv = 1.0 / (2 * r + 1) as f32;
        for y in 0..height {
            let row = y * width;
            let mut acc = outside_val * r as f32;
            for i in 0..=r {
                acc += if i < width { cur[row + i] } else { outside_val };
            }
            for x in 0..width {
                tmp[row + x] = acc * inv;
                let add_x = x + r + 1;
                let sub_x = x as isize - r as isize;
                let add_v = if add_x < width {
                    cur[row + add_x]
                } else {
                    outside_val
                };
                let sub_v = if sub_x >= 0 {
                    cur[row + sub_x as usize]
                } else {
                    outside_val
                };
                acc += add_v - sub_v;
            }
        }
        for x in 0..width {
            let mut acc = outside_val * r as f32;
            for i in 0..=r {
                acc += if i < height {
                    tmp[i * width + x]
                } else {
                    outside_val
                };
            }
            for y in 0..height {
                cur[y * width + x] = acc * inv;
                let add_y = y + r + 1;
                let sub_y = y as isize - r as isize;
                let add_v = if add_y < height {
                    tmp[add_y * width + x]
                } else {
                    outside_val
                };
                let sub_v = if sub_y >= 0 {
                    tmp[sub_y as usize * width + x]
                } else {
                    outside_val
                };
                acc += add_v - sub_v;
            }
        }
    }
    for v in &mut cur {
        *v = v.clamp(0.0, 1.0);
    }
    cur
}

/// Bilinearly shift a single-channel `f32` buffer by `(dx, dy)` (positive `dx` shifts right, positive `dy` shifts down).
fn shift_f32_bilinear(
    src: &[f32],
    width: usize,
    height: usize,
    dx: f64,
    dy: f64,
    outside_val: f32,
) -> Vec<f32> {
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return src.to_vec();
    }
    let mut out = vec![outside_val; width * height];
    let wi = width as isize;
    let hi = height as isize;

    let sample = |sx: isize, sy: isize| -> f32 {
        if sx >= 0 && sx < wi && sy >= 0 && sy < hi {
            src[sy as usize * width + sx as usize]
        } else {
            outside_val
        }
    };

    if (dx - dx.round()).abs() < 1e-3 && (dy - dy.round()).abs() < 1e-3 {
        let idx = dx.round() as isize;
        let idy = dy.round() as isize;
        for y in 0..height {
            let sy = y as isize - idy;
            let row = y * width;
            for x in 0..width {
                out[row + x] = sample(x as isize - idx, sy);
            }
        }
        return out;
    }

    for y in 0..height {
        let sy_f = y as f64 - dy;
        let y0 = sy_f.floor() as isize;
        let fy = (sy_f - y0 as f64) as f32;
        let row = y * width;
        for x in 0..width {
            let sx_f = x as f64 - dx;
            let x0 = sx_f.floor() as isize;
            let fx = (sx_f - x0 as f64) as f32;

            let v00 = sample(x0, y0);
            let v10 = sample(x0 + 1, y0);
            let v01 = sample(x0, y0 + 1);
            let v11 = sample(x0 + 1, y0 + 1);
            let top = v00 + (v10 - v00) * fx;
            let bot = v01 + (v11 - v01) * fx;
            out[row + x] = (top + (bot - top) * fy).clamp(0.0, 1.0);
        }
    }
    out
}

/// Apply Photoshop Spread / Choke + Blur size to a matte (`0.0..=1.0`).
/// - `spread_pct` in `0.0..=100.0`
/// - `size` in pixels (`blur`)
fn compute_spread_blur_matte(
    src: &[f32],
    width: usize,
    height: usize,
    size: f64,
    spread_pct: f64,
    outside_val: f32,
) -> Vec<f32> {
    if size <= 0.05 {
        return src.to_vec();
    }
    let spread = (spread_pct / 100.0).clamp(0.0, 1.0);
    let expand_r = (size * spread) as f32;
    let blur_r = (size * (1.0 - spread)) as f32;

    let expanded = if expand_r > 0.05 {
        if outside_val > 0.5 {
            // For inverted inner shadow/glow: expanding outside=1.0 is symmetric with shrinking original
            let mut inv = vec![0.0f32; src.len()];
            for i in 0..src.len() {
                inv[i] = 1.0 - src[i];
            }
            let shrunk = shrink_alpha_field(&inv, width, height, expand_r);
            let mut res = vec![0.0f32; src.len()];
            for i in 0..src.len() {
                res[i] = 1.0 - shrunk[i];
            }
            res
        } else {
            expand_alpha_field(src, width, height, expand_r)
        }
    } else {
        src.to_vec()
    };

    if blur_r <= 0.1 {
        return expanded;
    }
    // Photoshop's Layer Style Size maps closely to Gaussian sigma ≈ blur_r * 0.45
    let sigma = (blur_r * 0.45).max(0.35);
    gaussian_blur_f32(&expanded, width, height, sigma, outside_val)
}

fn blend_mode_from_bytes(key: [u8; 4]) -> CanvasLayerBlendMode {
    let s = std::str::from_utf8(&key).unwrap_or("norm");
    CanvasLayerBlendMode::from_psd_key(s)
}

fn pack_argb(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Composite a solid-color matte with opacity & blend mode onto `dst` ARGB buffer.
fn composite_matte_color_over(
    dst: &mut [u32],
    matte: &[f32],
    rgb: [u8; 3],
    opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 {
        return;
    }
    let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
    for (idx, dst_px) in dst.iter_mut().enumerate() {
        let a_f = (matte[idx] as f64) * opacity;
        if a_f <= 1e-4 {
            continue;
        }
        let a_u8 = (a_f * 255.0).round().clamp(0.0, 255.0) as u32;
        if a_u8 == 0 {
            continue;
        }
        let src_px = (a_u8 << 24) | rgb_bits;
        *dst_px = blend_argb(*dst_px, src_px, mode, idx);
    }
}

/// Blend an interior effect (solid color + matte) atop `body_buf` (preserving `body_buf` alpha!).
fn blend_interior_matte_color_atop(
    body_buf: &mut [u32],
    matte: &[f32],
    rgb: [u8; 3],
    opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 {
        return;
    }
    let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
    for (idx, dst_px) in body_buf.iter_mut().enumerate() {
        let base_a = (*dst_px >> 24) & 0xff;
        if base_a == 0 {
            continue;
        }
        let m = matte[idx] as f64;
        if m <= 1e-4 {
            continue;
        }
        let m_u8 = (m * 255.0).round().clamp(0.0, 255.0) as u32;
        if m_u8 == 0 {
            continue;
        }
        let dr = ((*dst_px >> 16) & 0xff) as f64 / 255.0;
        let dg = ((*dst_px >> 8) & 0xff) as f64 / 255.0;
        let db = (*dst_px & 0xff) as f64 / 255.0;
        let src_px = (m_u8 << 24) | rgb_bits;
        let (rr, rg, rb) = blend_atop_rgb((dr, dg, db), src_px, opacity, 1.0, mode, idx);
        let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
        let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
        *dst_px = (base_a << 24) | (or << 16) | (og << 8) | ob;
    }
}

/// Blend an interior RGBA buffer atop `body_buf` (preserving `body_buf` alpha!).
fn blend_interior_rgba_atop(
    body_buf: &mut [u32],
    src_rgba: &[u8],
    opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 {
        return;
    }
    for (idx, dst_px) in body_buf.iter_mut().enumerate() {
        let base_a = (*dst_px >> 24) & 0xff;
        if base_a == 0 {
            continue;
        }
        let si = idx * 4;
        let sa = src_rgba[si + 3] as u32;
        if sa == 0 {
            continue;
        }
        let src_px = (sa << 24)
            | ((src_rgba[si] as u32) << 16)
            | ((src_rgba[si + 1] as u32) << 8)
            | (src_rgba[si + 2] as u32);
        let dr = ((*dst_px >> 16) & 0xff) as f64 / 255.0;
        let dg = ((*dst_px >> 8) & 0xff) as f64 / 255.0;
        let db = (*dst_px & 0xff) as f64 / 255.0;
        let (rr, rg, rb) = blend_atop_rgb((dr, dg, db), src_px, opacity, 1.0, mode, idx);
        let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
        let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
        *dst_px = (base_a << 24) | (or << 16) | (og << 8) | ob;
    }
}

/// Precomputed stroke geometry and RGBA paint buffer for a single `StrokeEffect`.
struct PreparedStroke {
    position: psd::StrokePosition,
    blend_mode: CanvasLayerBlendMode,
    opacity: f64,
    overprint: bool,
    outer: Vec<f32>,
    inner: Vec<f32>,
    paint_rgba: Vec<u8>,
}

fn prepare_strokes(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    shape_alpha: &[f32],
    bounds: (usize, usize, usize, usize),
) -> Vec<PreparedStroke> {
    let w = ctx.width;
    let h = ctx.height;
    let mut out = Vec::new();

    // Reverse order: Photoshop UI index 0 is topmost, so bottom-most stroke is rendered first.
    for st in fx.strokes.iter().rev() {
        if !st.enabled || st.size <= 0.0 || st.opacity <= 0.0 {
            continue;
        }
        let size = st.size as f32;
        let (r_out, r_in) = match st.position {
            psd::StrokePosition::Outside => (size, 0.0f32),
            psd::StrokePosition::Inside => (0.0f32, size),
            psd::StrokePosition::Center => (size * 0.5, size * 0.5),
        };
        let outer = if r_out > 0.0 {
            expand_alpha_field(shape_alpha, w, h, r_out)
        } else {
            shape_alpha.to_vec()
        };
        let inner = if r_in > 0.0 {
            shrink_alpha_field(shape_alpha, w, h, r_in)
        } else {
            shape_alpha.to_vec()
        };

        let paint_rgba = match &st.paint {
            psd::StrokePaint::SolidColor(rgb) => {
                let c = ctx.convert_rgb(*rgb);
                let mut buf = vec![0u8; w * h * 4];
                for px in buf.chunks_exact_mut(4) {
                    px[0] = c[0];
                    px[1] = c[1];
                    px[2] = c[2];
                    px[3] = 255;
                }
                buf
            }
            psd::StrokePaint::Gradient(grad) => {
                if &grad.gradient_type == b"ShpB" {
                    render_shapeburst_stroke_gradient(
                        grad,
                        shape_alpha,
                        &outer,
                        &inner,
                        w,
                        h,
                        size,
                        st.position,
                        ctx.icc,
                    )
                } else {
                    // For gradient strokes, align bounds include stroke expansion!
                    let pad = r_out.ceil() as usize;
                    let sb = (
                        bounds.0.saturating_sub(pad),
                        bounds.1.saturating_sub(pad),
                        (bounds.2 + pad).min(w),
                        (bounds.3 + pad).min(h),
                    );
                    render_gradient_for_effect(grad, w, h, sb, ctx.icc)
                }
            }
            psd::StrokePaint::Pattern(pfill) => {
                if let Some(pat) = ctx
                    .psd
                    .pattern_by_id(&pfill.pattern_id, &pfill.pattern_name)
                {
                    let ox = if pfill.linked {
                        bounds.0 as f64
                    } else {
                        ctx.pad as f64
                    };
                    let oy = if pfill.linked {
                        bounds.1 as f64
                    } else {
                        ctx.pad as f64
                    };
                    render_pattern_rgba(pat, pfill, w, h, ox, oy, ctx.icc)
                        .unwrap_or_else(|| vec![0u8; w * h * 4])
                } else {
                    vec![0u8; w * h * 4]
                }
            }
        };

        out.push(PreparedStroke {
            position: st.position,
            blend_mode: blend_mode_from_bytes(st.blend_mode),
            opacity: st.opacity,
            overprint: st.overprint,
            outer,
            inner,
            paint_rgba,
        });
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn render_shapeburst_stroke_gradient(
    grad: &psd::GradientFillData,
    shape_alpha: &[f32],
    _outer: &[f32],
    _inner: &[f32],
    w: usize,
    h: usize,
    size: f32,
    position: psd::StrokePosition,
    icc: Option<&PsdIccConverter>,
) -> Vec<u8> {
    const INF: f32 = 1e19;
    let mut out_seeds = vec![INF; w * h];
    let mut in_seeds = vec![INF; w * h];
    for i in 0..(w * h) {
        if shape_alpha[i] >= 0.5 {
            out_seeds[i] = 0.0;
        } else {
            in_seeds[i] = 0.0;
        }
    }
    let d_out = edt_2d(&out_seeds, w, h);
    let d_in = edt_2d(&in_seeds, w, h);
    let s = size.max(1.0);

    let mut out = vec![0u8; w * h * 4];
    for i in 0..(w * h) {
        let raw_t = match position {
            psd::StrokePosition::Outside => (d_out[i] / s).clamp(0.0, 1.0) as f64,
            psd::StrokePosition::Inside => ((s - d_in[i]) / s).clamp(0.0, 1.0) as f64,
            psd::StrokePosition::Center => {
                let signed = if shape_alpha[i] >= 0.5 {
                    -d_in[i]
                } else {
                    d_out[i]
                };
                ((signed + s * 0.5) / s).clamp(0.0, 1.0) as f64
            }
        };
        let t = if grad.reverse { 1.0 - raw_t } else { raw_t };
        let [r, g, b] = sample_gradient_color(&grad.color_stops, t);
        let a = sample_gradient_opacity(&grad.opacity_stops, t);
        out[i * 4] = r;
        out[i * 4 + 1] = g;
        out[i * 4 + 2] = b;
        out[i * 4 + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    if let Some(conv) = icc {
        conv.convert_rgba_in_place(&mut out);
    }
    out
}

/// Apply all interior effects (Pattern/Gradient/Color Overlays, Satin, Inner Glow, Inner Shadow, Inner Bevel)
/// onto `body_buf` (which holds the straight-alpha RGB + shape alpha).
///
/// - `blend_interior_as_group` (`infx`):
///   - When `true`: interior effects blend into `body_buf` at full shape alpha BEFORE `fill_opacity`
///     attenuates the combined (body + interior effects) group.
///   - When `false` (default): `body_buf` is attenuated by `fill_opacity` first, then interior effects
///     are blended on top at full opacity (so e.g. Color Overlay remains 100% opaque even when `iOpa == 0`).
pub(crate) fn apply_interior_effects(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    body_buf: &mut [u32],
    shape_alpha: &[f32],
    fill_opacity: f64,
    blend_interior_as_group: bool,
) {
    if !fx.master_switch || !fx.has_interior_effects() {
        return;
    }
    let w = ctx.width;
    let h = ctx.height;
    let bounds = alpha_bbox(shape_alpha, w, h);
    if bounds.0 >= bounds.2 || bounds.1 >= bounds.3 {
        return;
    }

    let pre_scale_body = !blend_interior_as_group && fill_opacity < 1.0 - 1e-4;
    let mut working_buf: Vec<u32> = if pre_scale_body {
        body_buf
            .iter()
            .map(|&px| {
                let a = ((px >> 24) & 0xff) as f64 * fill_opacity;
                let na = a.round().clamp(0.0, 255.0) as u32;
                (na << 24) | (px & 0x00FF_FFFF)
            })
            .collect()
    } else {
        body_buf.to_vec()
    };

    let apply_rgba = |buf: &mut [u32], src_rgba: &[u8], opa: f64, mode: CanvasLayerBlendMode| {
        if pre_scale_body {
            for (idx, dst_px) in buf.iter_mut().enumerate() {
                let sa_shape = shape_alpha[idx] as f64;
                if sa_shape <= 1e-4 {
                    continue;
                }
                let si = idx * 4;
                let a = (src_rgba[si + 3] as f64 / 255.0) * sa_shape * opa;
                let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                if a_u8 == 0 {
                    continue;
                }
                let src_px = (a_u8 << 24)
                    | ((src_rgba[si] as u32) << 16)
                    | ((src_rgba[si + 1] as u32) << 8)
                    | (src_rgba[si + 2] as u32);
                *dst_px = blend_argb(*dst_px, src_px, mode, idx);
            }
        } else {
            blend_interior_rgba_atop(buf, src_rgba, opa, mode);
        }
    };

    let apply_solid =
        |buf: &mut [u32], matte: &[f32], rgb: [u8; 3], opa: f64, mode: CanvasLayerBlendMode| {
            if pre_scale_body {
                let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
                for (idx, dst_px) in buf.iter_mut().enumerate() {
                    let a = (shape_alpha[idx] as f64) * (matte[idx] as f64) * opa;
                    let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                    if a_u8 == 0 {
                        continue;
                    }
                    let src_px = (a_u8 << 24) | rgb_bits;
                    *dst_px = blend_argb(*dst_px, src_px, mode, idx);
                }
            } else {
                blend_interior_matte_color_atop(buf, matte, rgb, opa, mode);
            }
        };

    // 1. Pattern Overlay (patternFill)
    if let Some(ref po) = fx.pattern_overlay {
        if po.enabled && po.opacity > 0.0 {
            if let Some(pat) = ctx
                .psd
                .pattern_by_id(&po.pattern.pattern_id, &po.pattern.pattern_name)
            {
                let (ox, oy) = if po.pattern.linked {
                    if let Some((rx, ry)) = ctx.reference_point {
                        (rx + ctx.pad as f64, ry + ctx.pad as f64)
                    } else {
                        (bounds.0 as f64, bounds.1 as f64)
                    }
                } else {
                    (ctx.pad as f64, ctx.pad as f64)
                };
                if let Some(pat_rgba) = render_pattern_rgba(pat, &po.pattern, w, h, ox, oy, ctx.icc)
                {
                    apply_rgba(
                        &mut working_buf,
                        &pat_rgba,
                        po.opacity,
                        blend_mode_from_bytes(po.blend_mode),
                    );
                }
            }
        }
    }

    // 2. Gradient Overlays (GrFl / gradientFillMulti, bottom-to-top)
    for go in fx.gradient_overlays.iter().rev() {
        if !go.enabled || go.opacity <= 0.0 {
            continue;
        }
        let grad_rgba = render_gradient_for_effect(&go.gradient, w, h, bounds, ctx.icc);
        apply_rgba(
            &mut working_buf,
            &grad_rgba,
            go.opacity,
            blend_mode_from_bytes(go.blend_mode),
        );
    }

    // 3. Color Overlays (SoFi / solidFillMulti, bottom-to-top)
    for co in fx.color_overlays.iter().rev() {
        if !co.enabled || co.opacity <= 0.0 {
            continue;
        }
        let rgb = ctx.convert_rgb(co.color);
        let full_matte = vec![1.0f32; w * h];
        apply_solid(
            &mut working_buf,
            &full_matte,
            rgb,
            co.opacity,
            blend_mode_from_bytes(co.blend_mode),
        );
    }

    // 4. Satin (ChFX)
    if let Some(ref sat) = fx.satin {
        if sat.enabled && sat.opacity > 0.0 {
            let rad = sat.angle.to_radians();
            let dx = -sat.distance * rad.cos();
            let dy = sat.distance * rad.sin();
            let a_pos = shift_f32_bilinear(shape_alpha, w, h, dx, dy, 0.0);
            let a_neg = shift_f32_bilinear(shape_alpha, w, h, -dx, -dy, 0.0);
            let mut diff = vec![0.0f32; w * h];
            for i in 0..diff.len() {
                let d = (a_pos[i] - a_neg[i]).abs();
                diff[i] = if sat.invert { 1.0 - d } else { d };
            }
            let matte = if sat.size > 0.1 {
                gaussian_blur_f32(
                    &diff,
                    w,
                    h,
                    (sat.size as f32) * 0.45,
                    if sat.invert { 1.0 } else { 0.0 },
                )
            } else {
                diff
            };
            let rgb = ctx.convert_rgb(sat.color);
            apply_solid(
                &mut working_buf,
                &matte,
                rgb,
                sat.opacity,
                blend_mode_from_bytes(sat.blend_mode),
            );
        }
    }

    // 5. Inner Glow (IrGl)
    if let Some(ref ig) = fx.inner_glow {
        if ig.enabled && ig.opacity > 0.0 {
            let matte = compute_inner_glow_matte(shape_alpha, w, h, ig);
            let mode = blend_mode_from_bytes(ig.blend_mode);
            if let Some(ref grad) = ig.gradient {
                let mut rgba = vec![0u8; w * h * 4];
                for i in 0..(w * h) {
                    let m = matte[i];
                    if m <= 1e-4 {
                        continue;
                    }
                    let t = (1.0 - m as f64).clamp(0.0, 1.0);
                    let rgb = ctx.convert_rgb(sample_gradient_color(&grad.color_stops, t));
                    let ga = sample_gradient_opacity(&grad.opacity_stops, t);
                    rgba[i * 4] = rgb[0];
                    rgba[i * 4 + 1] = rgb[1];
                    rgba[i * 4 + 2] = rgb[2];
                    rgba[i * 4 + 3] = ((m as f64 * ga) * 255.0).round().clamp(0.0, 255.0) as u8;
                }
                apply_rgba(&mut working_buf, &rgba, ig.opacity, mode);
            } else {
                let rgb = ctx.convert_rgb(ig.color);
                apply_solid(&mut working_buf, &matte, rgb, ig.opacity, mode);
            }
        }
    }

    // 6. Inner Shadows (IrSh / innerShadowMulti, bottom-to-top)
    for is in fx.inner_shadows.iter().rev() {
        if !is.enabled || is.opacity <= 0.0 {
            continue;
        }
        let angle = if is.use_global_light {
            ctx.global_angle()
        } else {
            is.angle
        };
        let rad = angle.to_radians();
        let dx = -is.distance * rad.cos();
        let dy = is.distance * rad.sin();
        // Invert shape alpha (outside=1.0, inside=0.0), shift, apply choke + blur
        let mut inv = vec![0.0f32; w * h];
        for i in 0..inv.len() {
            inv[i] = 1.0 - shape_alpha[i];
        }
        let shifted = shift_f32_bilinear(&inv, w, h, dx, dy, 1.0);
        let matte = compute_spread_blur_matte(&shifted, w, h, is.size, is.choke, 1.0);
        let rgb = ctx.convert_rgb(is.color);
        apply_solid(
            &mut working_buf,
            &matte,
            rgb,
            is.opacity,
            blend_mode_from_bytes(is.blend_mode),
        );
    }

    // 7. Inner Bevel & Emboss (InnerBevel / Emboss / PillowEmboss interior shading)
    if let Some(ref bev) = fx.bevel_emboss {
        if bev.enabled
            && matches!(
                bev.style,
                psd::BevelStyle::InnerBevel
                    | psd::BevelStyle::Emboss
                    | psd::BevelStyle::PillowEmboss
            )
        {
            let (hl_matte, sh_matte) = compute_bevel_mattes(ctx, bev, shape_alpha, true);
            let hl_rgb = ctx.convert_rgb(bev.highlight_color);
            let sh_rgb = ctx.convert_rgb(bev.shadow_color);
            apply_solid(
                &mut working_buf,
                &hl_matte,
                hl_rgb,
                bev.highlight_opacity,
                blend_mode_from_bytes(bev.highlight_mode),
            );
            apply_solid(
                &mut working_buf,
                &sh_matte,
                sh_rgb,
                bev.shadow_opacity,
                blend_mode_from_bytes(bev.shadow_mode),
            );
        }
    }

    body_buf.copy_from_slice(&working_buf);
}

fn compute_inner_glow_matte(
    shape_alpha: &[f32],
    w: usize,
    h: usize,
    ig: &psd::InnerGlowEffect,
) -> Vec<f32> {
    let mut inv = vec![0.0f32; w * h];
    for i in 0..inv.len() {
        inv[i] = 1.0 - shape_alpha[i];
    }
    let raw = if ig.technique_precise && ig.size > 0.05 {
        // Precise uses distance from edge
        let shrunk = shrink_alpha_field(shape_alpha, w, h, ig.size as f32);
        let mut m = vec![0.0f32; w * h];
        for i in 0..m.len() {
            m[i] = (1.0 - shrunk[i]).clamp(0.0, 1.0);
        }
        m
    } else {
        compute_spread_blur_matte(&inv, w, h, ig.size, ig.choke, 1.0)
    };
    let range = (ig.range / 50.0).clamp(0.02, 2.0) as f32;
    let mut out = vec![0.0f32; w * h];
    for i in 0..out.len() {
        let v = if ig.from_center {
            (1.0 - raw[i]).clamp(0.0, 1.0)
        } else {
            raw[i]
        };
        out[i] = (v / range).clamp(0.0, 1.0);
    }
    out
}

fn compute_bevel_mattes(
    ctx: &EffectContext<'_>,
    bev: &psd::BevelEmbossEffect,
    shape_alpha: &[f32],
    interior: bool,
) -> (Vec<f32>, Vec<f32>) {
    let w = ctx.width;
    let h = ctx.height;
    let size = (bev.size as f32).max(1.0);

    // Build smooth height map from shape distance / blurred alpha
    let height_map = if interior {
        let mut hmap = gaussian_blur_f32(shape_alpha, w, h, (size * 0.5).max(0.5), 0.0);
        if bev.soften > 0.1 {
            hmap = gaussian_blur_f32(&hmap, w, h, (bev.soften as f32) * 0.5, 0.0);
        }
        hmap
    } else {
        let expanded = expand_alpha_field(shape_alpha, w, h, size);
        let mut hmap = gaussian_blur_f32(&expanded, w, h, (size * 0.5).max(0.5), 0.0);
        if bev.soften > 0.1 {
            hmap = gaussian_blur_f32(&hmap, w, h, (bev.soften as f32) * 0.5, 0.0);
        }
        hmap
    };

    let angle = if bev.use_global_light {
        ctx.global_angle()
    } else {
        bev.angle
    };
    let alt = if bev.use_global_light {
        ctx.global_altitude()
    } else {
        bev.altitude
    };
    let ang_rad = angle.to_radians();
    let alt_rad = alt.clamp(0.0, 90.0).to_radians();
    let lx = (ang_rad.cos() * alt_rad.cos()) as f32;
    let ly = (-ang_rad.sin() * alt_rad.cos()) as f32;
    let lz = alt_rad.sin() as f32;

    let mut dir_sign = match bev.direction {
        psd::BevelDirection::Up => 1.0f32,
        psd::BevelDirection::Down => -1.0f32,
    };
    if bev.style == psd::BevelStyle::PillowEmboss && !interior {
        dir_sign = -dir_sign;
    }
    let depth_scale = ((bev.depth / 100.0) as f32) * size * 0.8 * dir_sign;

    let mut hl = vec![0.0f32; w * h];
    let mut sh = vec![0.0f32; w * h];

    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        let row = y * w;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let gx = (height_map[row + xp] - height_map[row + xm]) * 0.5 * depth_scale;
            let gy = (height_map[yp * w + x] - height_map[ym * w + x]) * 0.5 * depth_scale;
            if gx.abs() < 1e-4 && gy.abs() < 1e-4 {
                continue;
            }
            let inv_len = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
            let nx = -gx * inv_len;
            let ny = -gy * inv_len;
            let nz = inv_len;
            let dot = nx * lx + ny * ly + nz * lz;
            let delta = dot - lz;
            if delta > 0.0 {
                hl[row + x] = (delta / (1.0 - lz).max(0.15)).clamp(0.0, 1.0);
            } else {
                sh[row + x] = (-delta / (1.0 + lz).max(0.15)).clamp(0.0, 1.0);
            }
        }
    }

    (hl, sh)
}

/// Blend all interior effects directly onto `dst` masked by `shape_alpha * opacity`
/// (used when `clbl == false && infx == false`: clipped layers blend onto `dst` first,
/// then the base layer's interior effects apply on top of the clipped composite!).
pub(crate) fn apply_interior_effects_onto_dst(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    dst: &mut [u32],
    shape_alpha: &[f32],
    opacity: f64,
) {
    if !fx.master_switch || !fx.has_interior_effects() || opacity <= 0.0 {
        return;
    }
    let w = ctx.width;
    let h = ctx.height;
    let bounds = alpha_bbox(shape_alpha, w, h);
    if bounds.0 >= bounds.2 || bounds.1 >= bounds.3 {
        return;
    }

    let mut eff_shape = vec![0.0f32; w * h];
    for (o, &a) in eff_shape.iter_mut().zip(shape_alpha.iter()) {
        *o = (a * opacity as f32).clamp(0.0, 1.0);
    }

    let blend_rgba_masked =
        |target: &mut [u32], src_rgba: &[u8], opa: f64, mode: CanvasLayerBlendMode| {
            if opa <= 0.0 {
                return;
            }
            for (idx, dst_px) in target.iter_mut().enumerate() {
                let sa = eff_shape[idx] as f64;
                if sa <= 1e-4 {
                    continue;
                }
                let si = idx * 4;
                let a_u8 = ((src_rgba[si + 3] as f64 / 255.0) * sa * opa * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u32;
                if a_u8 == 0 {
                    continue;
                }
                let src_px = (a_u8 << 24)
                    | ((src_rgba[si] as u32) << 16)
                    | ((src_rgba[si + 1] as u32) << 8)
                    | (src_rgba[si + 2] as u32);
                *dst_px = blend_argb(*dst_px, src_px, mode, idx);
            }
        };

    let blend_solid_masked =
        |target: &mut [u32], matte: &[f32], rgb: [u8; 3], opa: f64, mode: CanvasLayerBlendMode| {
            if opa <= 0.0 {
                return;
            }
            let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
            for (idx, dst_px) in target.iter_mut().enumerate() {
                let a = (eff_shape[idx] as f64) * (matte[idx] as f64) * opa;
                let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                if a_u8 == 0 {
                    continue;
                }
                let src_px = (a_u8 << 24) | rgb_bits;
                *dst_px = blend_argb(*dst_px, src_px, mode, idx);
            }
        };

    if let Some(ref po) = fx.pattern_overlay {
        if po.enabled && po.opacity > 0.0 {
            if let Some(pat) = ctx
                .psd
                .pattern_by_id(&po.pattern.pattern_id, &po.pattern.pattern_name)
            {
                let (ox, oy) = if po.pattern.linked {
                    if let Some((rx, ry)) = ctx.reference_point {
                        (rx + ctx.pad as f64, ry + ctx.pad as f64)
                    } else {
                        (bounds.0 as f64, bounds.1 as f64)
                    }
                } else {
                    (ctx.pad as f64, ctx.pad as f64)
                };
                if let Some(pat_rgba) = render_pattern_rgba(pat, &po.pattern, w, h, ox, oy, ctx.icc)
                {
                    blend_rgba_masked(
                        dst,
                        &pat_rgba,
                        po.opacity,
                        blend_mode_from_bytes(po.blend_mode),
                    );
                }
            }
        }
    }
    for go in fx.gradient_overlays.iter().rev() {
        if go.enabled && go.opacity > 0.0 {
            let grad_rgba = render_gradient_for_effect(&go.gradient, w, h, bounds, ctx.icc);
            blend_rgba_masked(
                dst,
                &grad_rgba,
                go.opacity,
                blend_mode_from_bytes(go.blend_mode),
            );
        }
    }
    for co in fx.color_overlays.iter().rev() {
        if co.enabled && co.opacity > 0.0 {
            let rgb = ctx.convert_rgb(co.color);
            let full = vec![1.0f32; w * h];
            blend_solid_masked(
                dst,
                &full,
                rgb,
                co.opacity,
                blend_mode_from_bytes(co.blend_mode),
            );
        }
    }
    if let Some(ref sat) = fx.satin {
        if sat.enabled && sat.opacity > 0.0 {
            let rad = sat.angle.to_radians();
            let dx = -sat.distance * rad.cos();
            let dy = sat.distance * rad.sin();
            let a_pos = shift_f32_bilinear(shape_alpha, w, h, dx, dy, 0.0);
            let a_neg = shift_f32_bilinear(shape_alpha, w, h, -dx, -dy, 0.0);
            let mut diff = vec![0.0f32; w * h];
            for i in 0..diff.len() {
                let d = (a_pos[i] - a_neg[i]).abs();
                diff[i] = if sat.invert { 1.0 - d } else { d };
            }
            let matte = if sat.size > 0.1 {
                gaussian_blur_f32(
                    &diff,
                    w,
                    h,
                    (sat.size as f32) * 0.45,
                    if sat.invert { 1.0 } else { 0.0 },
                )
            } else {
                diff
            };
            blend_solid_masked(
                dst,
                &matte,
                ctx.convert_rgb(sat.color),
                sat.opacity,
                blend_mode_from_bytes(sat.blend_mode),
            );
        }
    }
    if let Some(ref ig) = fx.inner_glow {
        if ig.enabled && ig.opacity > 0.0 {
            let matte = compute_inner_glow_matte(shape_alpha, w, h, ig);
            blend_solid_masked(
                dst,
                &matte,
                ctx.convert_rgb(ig.color),
                ig.opacity,
                blend_mode_from_bytes(ig.blend_mode),
            );
        }
    }
    for is in fx.inner_shadows.iter().rev() {
        if is.enabled && is.opacity > 0.0 {
            let angle = if is.use_global_light {
                ctx.global_angle()
            } else {
                is.angle
            };
            let rad = angle.to_radians();
            let dx = -is.distance * rad.cos();
            let dy = is.distance * rad.sin();
            let inv: Vec<f32> = shape_alpha.iter().map(|&a| 1.0 - a).collect();
            let shifted = shift_f32_bilinear(&inv, w, h, dx, dy, 1.0);
            let matte = compute_spread_blur_matte(&shifted, w, h, is.size, is.choke, 1.0);
            blend_solid_masked(
                dst,
                &matte,
                ctx.convert_rgb(is.color),
                is.opacity,
                blend_mode_from_bytes(is.blend_mode),
            );
        }
    }
    if let Some(ref bev) = fx.bevel_emboss {
        if bev.enabled
            && matches!(
                bev.style,
                psd::BevelStyle::InnerBevel
                    | psd::BevelStyle::Emboss
                    | psd::BevelStyle::PillowEmboss
            )
        {
            let (hl_m, sh_m) = compute_bevel_mattes(ctx, bev, shape_alpha, true);
            blend_solid_masked(
                dst,
                &hl_m,
                ctx.convert_rgb(bev.highlight_color),
                bev.highlight_opacity,
                blend_mode_from_bytes(bev.highlight_mode),
            );
            blend_solid_masked(
                dst,
                &sh_m,
                ctx.convert_rgb(bev.shadow_color),
                bev.shadow_opacity,
                blend_mode_from_bytes(bev.shadow_mode),
            );
        }
    }
}

/// Composite a complete layer (with its effects, `opacity`, `fill_opacity`, `blend_mode`, and
/// optional `post_fx_mask` for `lmgm`/`vmgm`) onto `dst` ARGB buffer!
#[allow(clippy::too_many_arguments)]
pub(crate) fn composite_layer_with_effects(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    dst: &mut [u32],
    body_buf: &[u32],
    shape_alpha: &[f32],
    opacity: f64,
    fill_opacity: f64,
    blend_mode: CanvasLayerBlendMode,
    blend_interior_as_group: bool,
    skip_interior_effects: bool,
    post_fx_mask: Option<&[u8]>,
) {
    if opacity <= 0.0 {
        return;
    }
    let w = ctx.width;
    let h = ctx.height;
    let bounds = alpha_bbox(shape_alpha, w, h);
    if bounds.0 >= bounds.2 || bounds.1 >= bounds.3 {
        return;
    }

    let mut masked_target = post_fx_mask.map(|_| dst.to_vec());
    {
        let target: &mut [u32] = match masked_target.as_deref_mut() {
            Some(buf) => buf,
            None => dst,
        };

        let strokes = prepare_strokes(ctx, fx, shape_alpha, bounds);

        // Precompute stroke silhouette union for Drop Shadow knockout (`layerConceals == true`)
        let mut stroke_union_alpha: Option<Vec<f32>> = None;
        if !strokes.is_empty()
            && fx
                .drop_shadows
                .iter()
                .any(|ds| ds.enabled && ds.layer_conceals)
        {
            let mut union = shape_alpha.to_vec();
            for st in &strokes {
                for (u, &o) in union.iter_mut().zip(st.outer.iter()) {
                    if o > *u {
                        *u = o;
                    }
                }
            }
            stroke_union_alpha = Some(union);
        }

        // 1. Drop Shadows (behind everything, bottom-to-top)
        for ds in fx.drop_shadows.iter().rev() {
            if !ds.enabled || ds.opacity <= 0.0 {
                continue;
            }
            let angle = if ds.use_global_light {
                ctx.global_angle()
            } else {
                ds.angle
            };
            let rad = angle.to_radians();
            let dx = -ds.distance * rad.cos();
            let dy = ds.distance * rad.sin();
            let shifted = shift_f32_bilinear(shape_alpha, w, h, dx, dy, 0.0);
            let mut matte = compute_spread_blur_matte(&shifted, w, h, ds.size, ds.spread, 0.0);
            if ds.layer_conceals {
                let ko = stroke_union_alpha.as_deref().unwrap_or(shape_alpha);
                for (m, &k) in matte.iter_mut().zip(ko.iter()) {
                    *m *= (1.0 - k).clamp(0.0, 1.0);
                }
            }
            let rgb = ctx.convert_rgb(ds.color);
            let mode = blend_mode_from_bytes(ds.blend_mode);
            composite_matte_color_over(target, &matte, rgb, ds.opacity * opacity, mode);
        }

        // 2. Outer Glow (behind body & stroke)
        if let Some(ref og) = fx.outer_glow {
            if og.enabled && og.opacity > 0.0 {
                let raw = if og.technique_precise && og.size > 0.05 {
                    expand_alpha_field(shape_alpha, w, h, og.size as f32)
                } else {
                    compute_spread_blur_matte(shape_alpha, w, h, og.size, og.spread, 0.0)
                };
                let range = (og.range / 50.0).clamp(0.02, 2.0) as f32;
                let mut matte = vec![0.0f32; w * h];
                for i in 0..matte.len() {
                    let v = (raw[i] / range).clamp(0.0, 1.0);
                    matte[i] = v * (1.0 - shape_alpha[i]).clamp(0.0, 1.0);
                }
                let mode = blend_mode_from_bytes(og.blend_mode);
                if let Some(ref grad) = og.gradient {
                    for (idx, dst_px) in target.iter_mut().enumerate() {
                        let m = matte[idx] as f64;
                        if m <= 1e-4 {
                            continue;
                        }
                        let t = (1.0 - m).clamp(0.0, 1.0);
                        let rgb = ctx.convert_rgb(sample_gradient_color(&grad.color_stops, t));
                        let ga = sample_gradient_opacity(&grad.opacity_stops, t);
                        let a_u8 = (m * ga * og.opacity * opacity * 255.0)
                            .round()
                            .clamp(0.0, 255.0) as u32;
                        if a_u8 == 0 {
                            continue;
                        }
                        let src_px = pack_argb(rgb[0], rgb[1], rgb[2], a_u8 as u8);
                        *dst_px = blend_argb(*dst_px, src_px, mode, idx);
                    }
                } else {
                    let rgb = ctx.convert_rgb(og.color);
                    composite_matte_color_over(target, &matte, rgb, og.opacity * opacity, mode);
                }
            }
        }

        // 3. Outer Bevel / Emboss / PillowEmboss exterior halo
        if let Some(ref bev) = fx.bevel_emboss {
            if bev.enabled
                && matches!(
                    bev.style,
                    psd::BevelStyle::OuterBevel
                        | psd::BevelStyle::Emboss
                        | psd::BevelStyle::PillowEmboss
                )
            {
                let (mut hl_m, mut sh_m) = compute_bevel_mattes(ctx, bev, shape_alpha, false);
                for i in 0..hl_m.len() {
                    let ext = (1.0 - shape_alpha[i]).clamp(0.0, 1.0);
                    hl_m[i] *= ext;
                    sh_m[i] *= ext;
                }
                let hl_rgb = ctx.convert_rgb(bev.highlight_color);
                let sh_rgb = ctx.convert_rgb(bev.shadow_color);
                composite_matte_color_over(
                    target,
                    &hl_m,
                    hl_rgb,
                    bev.highlight_opacity * opacity,
                    blend_mode_from_bytes(bev.highlight_mode),
                );
                composite_matte_color_over(
                    target,
                    &sh_m,
                    sh_rgb,
                    bev.shadow_opacity * opacity,
                    blend_mode_from_bytes(bev.shadow_mode),
                );
            }
        }

        // 4. Prepare body with interior effects
        let mut final_body = body_buf.to_vec();
        let apply_int = !skip_interior_effects && fx.has_interior_effects();
        let effective_body_fill = if apply_int {
            apply_interior_effects(
                ctx,
                fx,
                &mut final_body,
                shape_alpha,
                fill_opacity,
                blend_interior_as_group,
            );
            // If `infx == true`, `fill_opacity` scales BOTH body + interior effects together!
            // If `infx == false`, `apply_interior_effects` already attenuated body pixels by
            // `fill_opacity` while keeping interior effects at full opacity.
            if blend_interior_as_group {
                fill_opacity
            } else {
                1.0
            }
        } else {
            fill_opacity
        };

        // 5. Composite Body + Strokes
        if strokes.is_empty() {
            composite_body_over(
                target,
                &final_body,
                opacity,
                effective_body_fill,
                blend_mode,
            );
        } else {
            composite_body_and_strokes(
                target,
                &final_body,
                shape_alpha,
                opacity,
                effective_body_fill,
                blend_mode,
                &strokes,
            );
        }
    }

    // 6. Apply post-FX mask (`lmgm` / `vmgm`) if enabled
    if let (Some(pmask), Some(target_buf)) = (post_fx_mask, masked_target.as_deref()) {
        for idx in 0..dst.len() {
            let m = pmask[idx] as f64 / 255.0;
            if m <= 0.0 {
                continue;
            }
            if m >= 1.0 {
                dst[idx] = target_buf[idx];
            } else {
                dst[idx] = crate::blend::apply_knockout_argb(dst[idx], target_buf[idx], m);
            }
        }
    }
}

fn composite_body_over(
    dst: &mut [u32],
    body: &[u32],
    opacity: f64,
    fill_opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 || fill_opacity <= 0.0 {
        return;
    }
    let use_special = fill_opacity < 1.0 - 1e-6 && crate::blend::is_special_fill_opacity_mode(mode);
    let combined = opacity * fill_opacity;
    for (idx, dst_px) in dst.iter_mut().enumerate() {
        let src = body[idx];
        let src_a = (src >> 24) & 0xff;
        if src_a == 0 {
            continue;
        }
        if use_special {
            *dst_px = blend_argb_with_fill(*dst_px, src, opacity, fill_opacity, mode, idx);
        } else {
            let eff_a = (src_a as f64 * combined).round().clamp(0.0, 255.0) as u32;
            if eff_a == 0 {
                continue;
            }
            let eff_src = (eff_a << 24) | (src & 0x00FF_FFFF);
            *dst_px = blend_argb(*dst_px, eff_src, mode, idx);
        }
    }
}

fn composite_body_and_strokes(
    dst: &mut [u32],
    body: &[u32],
    shape_alpha: &[f32],
    opacity: f64,
    body_fill: f64,
    body_mode: CanvasLayerBlendMode,
    strokes: &[PreparedStroke],
) {
    // Check if we can use the exact disjoint body+stroke premultiplied pass (Normal blend modes,
    // which covers Outside/Inside/Center strokes on feathered edges & mask-density shapes!)
    let all_normal = body_mode == CanvasLayerBlendMode::Normal
        && strokes
            .iter()
            .all(|s| s.blend_mode == CanvasLayerBlendMode::Normal && !s.overprint);

    if all_normal {
        // Compute per-pixel combined layer+stroke premultiplied RGBA, then blend onto dst at `opacity`!
        for (idx, dst_px) in dst.iter_mut().enumerate() {
            let sa = shape_alpha[idx] as f64;
            let bpx = body[idx];
            let ba_raw = ((bpx >> 24) & 0xff) as f64 / 255.0;
            let body_a = ba_raw * body_fill;
            let br = ((bpx >> 16) & 0xff) as f64;
            let bg = ((bpx >> 8) & 0xff) as f64;
            let bb = (bpx & 0xff) as f64;

            // Track remaining uncovered body fraction `rem_body_a` and accumulated premultiplied RGB + total alpha
            let mut acc_r = br * body_a;
            let mut acc_g = bg * body_a;
            let mut acc_b = bb * body_a;
            let mut acc_a = body_a;
            // Track total silhouette coverage already occupied (starts at `sa` for disjoint outside strokes)
            let mut sil_cov = sa;

            for st in strokes {
                let outer = st.outer[idx] as f64;
                let inner = st.inner[idx] as f64;
                let total_cov = (outer - inner).clamp(0.0, 1.0);
                if total_cov <= 1e-4 {
                    continue;
                }
                let si = idx * 4;
                let paint_a = (st.paint_rgba[si + 3] as f64 / 255.0) * st.opacity;
                if paint_a <= 1e-4 {
                    continue;
                }
                let sr = st.paint_rgba[si] as f64;
                let sg = st.paint_rgba[si + 1] as f64;
                let sb = st.paint_rgba[si + 2] as f64;

                // Split stroke into interior part (overlapping `sa`) and exterior part (disjoint from `sa`):
                let in_part = (sa - inner).clamp(0.0, 1.0);
                let out_part = (outer - sa).clamp(0.0, 1.0);

                // 1. Exterior part: sits outside `sa` in the disjoint region `(outer - sa)`.
                //    If multiple outside strokes exist, later (topmost) strokes composite OVER earlier ones!
                if out_part > 1e-4 {
                    // How much of `out_part` is newly uncovered vs overlapping an earlier outside stroke?
                    let prev_out = (sil_cov - sa).clamp(0.0, 1.0);
                    let overlap_out = out_part.min(prev_out);
                    let fresh_out = (out_part - overlap_out).max(0.0);

                    // Over fresh exterior region: disjoint additive (doesn't touch `body_a`!)
                    let add_a = fresh_out * paint_a;
                    acc_r += sr * add_a;
                    acc_g += sg * add_a;
                    acc_b += sb * add_a;
                    acc_a += add_a;

                    // Over already-covered exterior region: Porter-Duff Over
                    if overlap_out > 1e-4 {
                        let ov_a = overlap_out * paint_a;
                        // Blend only the overlapping fraction
                        let scale = 1.0
                            - (ov_a / acc_a.max(1e-6)).min(1.0)
                                * (overlap_out / (acc_a.max(overlap_out)));
                        acc_r = sr * ov_a + acc_r * scale;
                        acc_g = sg * ov_a + acc_g * scale;
                        acc_b = sb * ov_a + acc_b * scale;
                        acc_a = (acc_a + ov_a * (1.0 - (prev_out * paint_a).min(1.0))).min(1.0);
                    }
                    sil_cov = sil_cov.max(outer);
                }

                // 2. Interior part: overlaps `sa`!
                if in_part > 1e-4 {
                    // Within the interior region `sa`, the stroke covers fraction `frac = in_part / sa`
                    // with opacity `paint_a`, replacing/blending over the body!
                    let frac_of_sa = if sa > 1e-4 {
                        (in_part / sa).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let replace_weight = frac_of_sa * paint_a;
                    // Also handle body_fill == 0 (hollow fill, inside stroke still visible at `in_part * paint_a`!)
                    let in_stroke_a = in_part * paint_a;
                    if body_fill >= 1.0 - 1e-4 && acc_a > 1e-4 {
                        // Replace fraction `replace_weight` of the interior coverage with stroke color
                        let keep = 1.0 - replace_weight;
                        // Keep exterior part intact while replacing interior part!
                        let ext_frac = if acc_a > 1e-6 {
                            ((acc_a - sa).max(0.0) / acc_a).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let int_scale = keep * (1.0 - ext_frac) + ext_frac;
                        acc_r = acc_r * int_scale + sr * in_stroke_a;
                        acc_g = acc_g * int_scale + sg * in_stroke_a;
                        acc_b = acc_b * int_scale + sb * in_stroke_a;
                        acc_a = (acc_a * int_scale + in_stroke_a).clamp(0.0, 1.0);
                    } else {
                        // Standard Porter-Duff Source-Over inside shape (handles fill_opacity < 1 cleanly!)
                        acc_r = sr * in_stroke_a + acc_r * (1.0 - in_stroke_a);
                        acc_g = sg * in_stroke_a + acc_g * (1.0 - in_stroke_a);
                        acc_b = sb * in_stroke_a + acc_b * (1.0 - in_stroke_a);
                        acc_a = (in_stroke_a + acc_a * (1.0 - in_stroke_a)).clamp(0.0, 1.0);
                    }
                }
            }

            let out_a = (acc_a * opacity).clamp(0.0, 1.0);
            if out_a <= 1e-4 {
                continue;
            }
            let inv_a = 1.0 / acc_a.max(1e-6);
            let sr = (acc_r * inv_a).round().clamp(0.0, 255.0) as u8;
            let sg = (acc_g * inv_a).round().clamp(0.0, 255.0) as u8;
            let sb = (acc_b * inv_a).round().clamp(0.0, 255.0) as u8;
            let sa_u8 = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            if sa_u8 == 0 {
                continue;
            }
            let src_px = pack_argb(sr, sg, sb, sa_u8);
            *dst_px = blend_argb(*dst_px, src_px, CanvasLayerBlendMode::Normal, idx);
        }
        return;
    }

    // General path for non-Normal blend modes or overprint:
    // 1. Composite body onto dst
    composite_body_over(dst, body, opacity, body_fill, body_mode);

    // 2. Composite each stroke using its own blend mode & opacity
    for st in strokes {
        for (idx, dst_px) in dst.iter_mut().enumerate() {
            let cov = if st.overprint {
                match st.position {
                    psd::StrokePosition::Outside => st.outer[idx] as f64,
                    psd::StrokePosition::Inside => {
                        (shape_alpha[idx] - st.inner[idx]).clamp(0.0, 1.0) as f64
                    }
                    psd::StrokePosition::Center => {
                        (st.outer[idx] - st.inner[idx]).clamp(0.0, 1.0) as f64
                    }
                }
            } else {
                (st.outer[idx] - st.inner[idx]).clamp(0.0, 1.0) as f64
            };
            if cov <= 1e-4 {
                continue;
            }
            let si = idx * 4;
            let a = cov * (st.paint_rgba[si + 3] as f64 / 255.0) * st.opacity * opacity;
            let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            if a_u8 == 0 {
                continue;
            }
            let src_px = pack_argb(
                st.paint_rgba[si],
                st.paint_rgba[si + 1],
                st.paint_rgba[si + 2],
                a_u8,
            );
            *dst_px = blend_argb(*dst_px, src_px, st.blend_mode, idx);
        }
    }
}

/// Maximum outward pixel margin an active `LayerEffects` can extend beyond the source pixels.
pub(crate) fn effects_max_outward_margin(fx: &psd::LayerEffects) -> usize {
    if !fx.master_switch {
        return 0;
    }
    let mut margin = 0.0f64;
    for ds in &fx.drop_shadows {
        if ds.enabled {
            margin = margin.max(ds.distance + ds.size * 2.0);
        }
    }
    if let Some(ref og) = fx.outer_glow {
        if og.enabled {
            margin = margin.max(og.size * 2.0);
        }
    }
    for st in &fx.strokes {
        if st.enabled {
            let ext = match st.position {
                psd::StrokePosition::Outside => st.size,
                psd::StrokePosition::Center => st.size * 0.5,
                psd::StrokePosition::Inside => 0.0,
            };
            margin = margin.max(ext + 1.0);
        }
    }
    if let Some(ref bev) = fx.bevel_emboss {
        if bev.enabled
            && matches!(
                bev.style,
                psd::BevelStyle::OuterBevel
                    | psd::BevelStyle::Emboss
                    | psd::BevelStyle::PillowEmboss
            )
        {
            margin = margin.max(bev.size + bev.soften + 2.0);
        }
    }
    (margin.ceil() as usize).min(64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edt_2d_single_point_matches_euclidean_distance() {
        const INF: f32 = 1e19;
        let mut seeds = vec![INF; 9 * 9];
        seeds[4 * 9 + 4] = 0.0;
        let d = edt_2d(&seeds, 9, 9);
        assert!((d[4 * 9 + 4] - 0.0).abs() < 1e-4);
        assert!((d[4 * 9 + 7] - 3.0).abs() < 1e-4);
        assert!((d[7 * 9 + 8] - 5.0).abs() < 1e-4); // 3-4-5 right triangle
    }

    #[test]
    fn expand_and_shrink_exact_on_feathered_ramp() {
        // 1D horizontal ramp: 0 at x<5, 0.25 at x=5, 1.0 at x>=6
        let w = 16;
        let h = 1;
        let mut a = vec![0.0f32; w];
        a[5] = 0.25;
        for x in 6..12 {
            a[x] = 1.0;
        }
        let exp3 = expand_alpha_field(&a, w, h, 3.0);
        // At x=2 (dist 3 from x=5 where a=0.25): 0.25 + 3 - 3 = 0.25
        assert!((exp3[2] - 0.25).abs() < 1e-4, "exp3[2]={}", exp3[2]);
        // At x=3 (dist 2 from x=5): min(1, 0.25 + 1) = 1.0
        assert!((exp3[3] - 1.0).abs() < 1e-4, "exp3[3]={}", exp3[3]);
        assert!((exp3[1] - 0.0).abs() < 1e-4, "exp3[1]={}", exp3[1]);

        let exp_half = expand_alpha_field(&a, w, h, 0.5);
        // Sharp right edge at x=11 (a=1.0), x=12 (a=0.0): dist 1 -> 1.0 + 0.5 - 1.0 = 0.5
        assert!(
            (exp_half[12] - 0.5).abs() < 1e-4,
            "exp_half[12]={}",
            exp_half[12]
        );
        assert!(
            (exp_half[13] - 0.0).abs() < 1e-4,
            "exp_half[13]={}",
            exp_half[13]
        );

        // Shrink is exact dual of expand (use 2D 7x7 square inside 16x16 so top/bottom aren't clipped)
        let mut sq = vec![0.0f32; 16 * 16];
        for y in 4..11 {
            for x in 4..11 {
                sq[y * 16 + x] = 1.0;
            }
        }
        let sh2 = shrink_alpha_field(&sq, 16, 16, 2.0);
        assert!(
            sh2[4 * 16 + 7] < 0.01,
            "edge pixel should shrink away: {}",
            sh2[4 * 16 + 7]
        );
        assert!(
            (sh2[7 * 16 + 7] - 1.0).abs() < 1e-4,
            "deep interior should remain 1.0: {}",
            sh2[7 * 16 + 7]
        );
    }

    #[test]
    fn pattern_tiling_and_phase_offset() {
        // 2x2 checkerboard pattern: (10,20,30,255), (40,50,60,255) / (70,80,90,255), (100,110,120,0)
        let pat = psd::PatternData {
            id: "test-id".to_string(),
            name: "test".to_string(),
            width: 2,
            height: 2,
            rgba: vec![
                10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 0,
            ],
        };
        let fill = psd::PatternFillData {
            pattern_id: "test-id".to_string(),
            pattern_name: "test".to_string(),
            scale: 100.0,
            phase_x: 1.0,
            phase_y: 0.0,
            linked: true,
        };
        let out = render_pattern_rgba(&pat, &fill, 4, 2, 0.0, 0.0, None).unwrap();
        // With phase_x = 1.0, x=0 samples sx = (0 - 1) mod 2 = 1 -> (40,50,60,255)
        assert_eq!(&out[0..4], &[40, 50, 60, 255]);
        // x=1 samples sx = 0 -> (10,20,30,255)
        assert_eq!(&out[4..8], &[10, 20, 30, 255]);
        // row 1, x=0 samples (sx=1, sy=1) -> (100,110,120,0)
        assert_eq!(&out[16..20], &[100, 110, 120, 0]);
    }

    #[test]
    fn drop_shadow_and_stroke_and_color_overlay_render_accurately() {
        // Build a minimal valid 16x16 8-bit RGB PSD in memory just to construct `EffectContext`
        let mut psd_bytes = Vec::new();
        psd_bytes.extend_from_slice(b"8BPS");
        psd_bytes.extend_from_slice(&1u16.to_be_bytes()); // v1
        psd_bytes.extend_from_slice(&[0u8; 6]);
        psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // 3 channels
        psd_bytes.extend_from_slice(&16u32.to_be_bytes()); // height
        psd_bytes.extend_from_slice(&16u32.to_be_bytes()); // width
        psd_bytes.extend_from_slice(&8u16.to_be_bytes()); // 8-bit
        psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // color mode data
        psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // image resources
        psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // layer & mask info
        psd_bytes.extend_from_slice(&0u16.to_be_bytes()); // raw compression
        psd_bytes.extend_from_slice(&vec![255u8; 16 * 16 * 3]); // image data
        let psd = psd::Psd::from_bytes(&psd_bytes).unwrap();

        let w = 16;
        let h = 16;
        let ctx = EffectContext {
            psd: &psd,
            icc: None,
            width: w,
            height: h,
            pad: 0,
            reference_point: None,
        };

        // 4x4 blue square at (4..8, 4..8)
        let mut body = vec![0u32; w * h];
        let mut sa = vec![0.0f32; w * h];
        for y in 4..8 {
            for x in 4..8 {
                body[y * w + x] = pack_argb(0, 0, 255, 255);
                sa[y * w + x] = 1.0;
            }
        }

        // 1. Color overlay (red) + Outside stroke (green, 2px) + Drop shadow (black, angle 180 -> +4px right, blur 0, layerConceals=true)
        let mut fx = psd::LayerEffects::default();
        fx.color_overlays.push(psd::ColorOverlayEffect {
            enabled: true,
            blend_mode: *b"norm",
            color: [200, 10, 10],
            opacity: 1.0,
        });
        fx.strokes.push(psd::StrokeEffect {
            enabled: true,
            position: psd::StrokePosition::Outside,
            blend_mode: *b"norm",
            opacity: 1.0,
            size: 2.0,
            paint: psd::StrokePaint::SolidColor([0, 255, 0]),
            overprint: false,
        });
        fx.drop_shadows.push(psd::DropShadowEffect {
            enabled: true,
            blend_mode: *b"norm",
            color: [0, 0, 0],
            opacity: 1.0,
            use_global_light: false,
            angle: 180.0,
            distance: 4.0,
            spread: 0.0,
            size: 0.0,
            layer_conceals: true,
        });

        let mut dst = vec![pack_argb(255, 255, 255, 255); w * h];
        composite_layer_with_effects(
            &ctx,
            &fx,
            &mut dst,
            &body,
            &sa,
            1.0,
            1.0,
            CanvasLayerBlendMode::Normal,
            false,
            false,
            None,
        );

        // Interior (5,5) should be red Color Overlay
        assert_eq!(dst[5 * w + 5], pack_argb(200, 10, 10, 255));
        // Outside stroke at (2,5) and (9,5) should be green
        assert_eq!(dst[5 * w + 2], pack_argb(0, 255, 0, 255));
        assert_eq!(dst[5 * w + 9], pack_argb(0, 255, 0, 255));
        // Drop shadow extends to x=8..12; x=10..12 (outside 2px stroke) should be black
        assert_eq!(dst[5 * w + 11], pack_argb(0, 0, 0, 255));
        // Beyond shadow at (13,5) should remain white
        assert_eq!(dst[5 * w + 13], pack_argb(255, 255, 255, 255));

        // 2. Verify `infx == true` scales Color Overlay with `fill_opacity = 0.0`, while stroke stays opaque!
        let mut dst_infx = vec![pack_argb(255, 255, 255, 255); w * h];
        composite_layer_with_effects(
            &ctx,
            &fx,
            &mut dst_infx,
            &body,
            &sa,
            1.0,
            0.0,
            CanvasLayerBlendMode::Normal,
            true,
            false,
            None,
        );
        // Interior (5,5) is white because fill_opacity=0 attenuated both body + infx Color Overlay!
        assert_eq!(dst_infx[5 * w + 5], pack_argb(255, 255, 255, 255));
        // Exterior stroke at (2,5) is STILL 100% green!
        assert_eq!(dst_infx[5 * w + 2], pack_argb(0, 255, 0, 255));
    }
}
