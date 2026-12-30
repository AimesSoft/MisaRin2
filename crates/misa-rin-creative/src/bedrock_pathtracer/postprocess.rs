use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::SURFACE_TAG_SKY;
use super::math::luminance;

// ============================================================================
// 8. A-Trous 联合双边保边降噪（Albedo Demodulation 像素 0 糊边！）
// ============================================================================

const ATROUS_KERNEL: [f32; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];

#[allow(clippy::too_many_arguments)]
pub(super) fn atrous_denoise_vec3(
    src: &[Vec3],
    normals: &[Vec3],
    depths: &[f32],
    tags: &[u8],
    width: usize,
    height: usize,
    depth_scale: f32,
    sigma_luma: f32,
) -> Vec<Vec3> {
    let mut ping = src.to_vec();
    let mut pong = vec![Vec3::ZERO; src.len()];

    for &step in &[1isize, 2, 4] {
        let inv_depth_scale = 1.0 / (depth_scale * step as f32).max(1e-4);
        let inv_luma_scale = 1.0 / sigma_luma.max(1e-3);

        let filter_row = |(y, out_row): (usize, &mut [Vec3])| {
            let row_off = y * width;
            for (x, out_px) in out_row.iter_mut().enumerate() {
                let idx = row_off + x;
                let tag_p = tags[idx];
                if tag_p == SURFACE_TAG_SKY {
                    *out_px = ping[idx];
                    continue;
                }
                let cp = ping[idx];
                let np = normals[idx];
                let zp = depths[idx];
                let lp = luminance(cp);

                let mut sum = Vec3::ZERO;
                let mut w_sum = 0.0f32;

                for ky in -2..=2isize {
                    let ny = y as isize + ky * step;
                    if ny < 0 || ny >= height as isize {
                        continue;
                    }
                    let wy = ATROUS_KERNEL[(ky + 2) as usize];
                    let nrow = ny as usize * width;
                    for kx in -2..=2isize {
                        let nx = x as isize + kx * step;
                        if nx < 0 || nx >= width as isize {
                            continue;
                        }
                        let q = nrow + nx as usize;
                        if tags[q] != tag_p {
                            continue;
                        }
                        let ndot = np.dot(normals[q]).max(0.0);
                        if ndot < 0.72 {
                            continue;
                        }
                        let w_n = ndot.powi(24);
                        let dz = (zp - depths[q]).abs() * inv_depth_scale;
                        let w_z = (-dz).exp();
                        let cq = ping[q];
                        let dl = (lp - luminance(cq)).abs() * inv_luma_scale;
                        let w_l = (-dl).exp();

                        let w = wy * ATROUS_KERNEL[(kx + 2) as usize] * w_n * w_z * w_l;
                        sum += cq * w;
                        w_sum += w;
                    }
                }
                *out_px = if w_sum > 1e-6 { sum / w_sum } else { cp };
            }
        };

        #[cfg(not(target_family = "wasm"))]
        pong.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);
        #[cfg(target_family = "wasm")]
        pong.chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);

        std::mem::swap(&mut ping, &mut pong);
    }

    ping
}

pub(super) fn atrous_denoise_scalar(
    src: &[f32],
    depths: &[f32],
    tags: &[u8],
    target_tag: u8,
    width: usize,
    height: usize,
    depth_scale: f32,
) -> Vec<f32> {
    let mut ping = src.to_vec();
    let mut pong = vec![0.0f32; src.len()];

    for &step in &[1isize, 2] {
        let inv_depth_scale = 1.0 / (depth_scale * step as f32).max(1e-4);
        let filter_row = |(y, out_row): (usize, &mut [f32])| {
            let row_off = y * width;
            for (x, out_px) in out_row.iter_mut().enumerate() {
                let idx = row_off + x;
                if tags[idx] != target_tag {
                    *out_px = ping[idx];
                    continue;
                }
                let vp = ping[idx];
                let zp = depths[idx];
                let mut sum = 0.0f32;
                let mut w_sum = 0.0f32;
                for ky in -2..=2isize {
                    let ny = y as isize + ky * step;
                    if ny < 0 || ny >= height as isize {
                        continue;
                    }
                    let wy = ATROUS_KERNEL[(ky + 2) as usize];
                    let nrow = ny as usize * width;
                    for kx in -2..=2isize {
                        let nx = x as isize + kx * step;
                        if nx < 0 || nx >= width as isize {
                            continue;
                        }
                        let q = nrow + nx as usize;
                        if tags[q] != target_tag {
                            continue;
                        }
                        let w_z = (-(zp - depths[q]).abs() * inv_depth_scale).exp();
                        let w = wy * ATROUS_KERNEL[(kx + 2) as usize] * w_z;
                        sum += ping[q] * w;
                        w_sum += w;
                    }
                }
                *out_px = if w_sum > 1e-6 { sum / w_sum } else { vp };
            }
        };

        #[cfg(not(target_family = "wasm"))]
        pong.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);
        #[cfg(target_family = "wasm")]
        pong.chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);

        std::mem::swap(&mut ping, &mut pong);
    }

    ping
}

// ============================================================================
// 9. 电影后处理（可分离高斯 Bloom + ACES Filmic + 亮度/对比度 + sRGB）
// ============================================================================

pub(super) fn apply_hdr_bloom(hdr: &mut [Vec3], width: usize, height: usize, bloom_strength: f32) {
    if bloom_strength <= 0.001 || width < 4 || height < 4 {
        return;
    }
    let bw = (width / 2).max(1);
    let bh = (height / 2).max(1);
    let mut buf_a = vec![Vec3::ZERO; bw * bh];
    let mut buf_b = vec![Vec3::ZERO; bw * bh];

    // 1. 降采样并提取超过阈值 1.05 的高亮能量（软膝过渡）
    let threshold = 1.05f32;
    let knee = 0.45f32;
    for by in 0..bh {
        let sy0 = (by * 2).min(height - 1);
        let sy1 = (sy0 + 1).min(height - 1);
        for bx in 0..bw {
            let sx0 = (bx * 2).min(width - 1);
            let sx1 = (sx0 + 1).min(width - 1);
            let avg = (hdr[sy0 * width + sx0]
                + hdr[sy0 * width + sx1]
                + hdr[sy1 * width + sx0]
                + hdr[sy1 * width + sx1])
                * 0.25;
            let l = luminance(avg);
            let soft = (l - threshold + knee).clamp(0.0, 2.0 * knee);
            let soft_term = (soft * soft) / (4.0 * knee + 1e-5);
            let contrib = (l - threshold).max(soft_term);
            buf_a[by * bw + bx] = if l > 1e-5 && contrib > 0.0 {
                avg * (contrib / l).min(4.0)
            } else {
                Vec3::ZERO
            };
        }
    }

    // 2. 两轮可分离 9-tap 高斯模糊
    const GAUSS: [f32; 5] = [0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216];
    for _ in 0..2 {
        // 水平模糊 buf_a -> buf_b
        for y in 0..bh {
            let row = y * bw;
            for x in 0..bw {
                let mut acc = buf_a[row + x] * GAUSS[0];
                for (offset, &weight) in GAUSS.iter().enumerate().skip(1) {
                    let xl = x.saturating_sub(offset);
                    let xr = (x + offset).min(bw - 1);
                    acc += (buf_a[row + xl] + buf_a[row + xr]) * weight;
                }
                buf_b[row + x] = acc;
            }
        }
        // 垂直模糊 buf_b -> buf_a
        for y in 0..bh {
            for x in 0..bw {
                let mut acc = buf_b[y * bw + x] * GAUSS[0];
                for (offset, &weight) in GAUSS.iter().enumerate().skip(1) {
                    let yt = y.saturating_sub(offset);
                    let yb = (y + offset).min(bh - 1);
                    acc += (buf_b[yt * bw + x] + buf_b[yb * bw + x]) * weight;
                }
                buf_a[y * bw + x] = acc;
            }
        }
    }

    // 3. 双线性上采样并回加到原 HDR 图像
    let gain = bloom_strength * 0.42;
    let add_row = |(y, row): (usize, &mut [Vec3])| {
        let fy = ((y as f32 + 0.5) * 0.5 - 0.5).clamp(0.0, (bh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(bh - 1);
        let ty = fy - y0 as f32;
        for (x, px) in row.iter_mut().enumerate() {
            let fx = ((x as f32 + 0.5) * 0.5 - 0.5).clamp(0.0, (bw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(bw - 1);
            let tx = fx - x0 as f32;
            let c00 = buf_a[y0 * bw + x0];
            let c10 = buf_a[y0 * bw + x1];
            let c01 = buf_a[y1 * bw + x0];
            let c11 = buf_a[y1 * bw + x1];
            let top = c00 + (c10 - c00) * tx;
            let bot = c01 + (c11 - c01) * tx;
            *px += (top + (bot - top) * ty) * gain;
        }
    };

    #[cfg(not(target_family = "wasm"))]
    hdr.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(add_row);
    #[cfg(target_family = "wasm")]
    hdr.chunks_exact_mut(width).enumerate().for_each(add_row);
}

#[inline]
pub(super) fn linear_to_srgb_f32(v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

