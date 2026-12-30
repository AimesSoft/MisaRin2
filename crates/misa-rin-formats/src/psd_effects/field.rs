/// Compute non-zero alpha bounding box `(min_x, min_y, max_x, max_y)` (half-open).
pub(super) fn alpha_bbox(
    alpha: &[f32],
    width: usize,
    height: usize,
) -> (usize, usize, usize, usize) {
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
pub(super) fn shift_f32_bilinear(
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
pub(super) fn compute_spread_blur_matte(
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
