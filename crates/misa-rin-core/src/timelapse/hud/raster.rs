//! HUD 底层 RGBA 栅格化与缩放合成原语。

use super::CachedHudText;

pub(super) fn fit_rect_centered(
    src_w: u32,
    src_h: u32,
    avail_x: u32,
    avail_y: u32,
    avail_w: u32,
    avail_h: u32,
) -> (u32, u32, u32, u32) {
    let sw = src_w.max(1) as f64;
    let sh = src_h.max(1) as f64;
    let aw = avail_w.max(1) as f64;
    let ah = avail_h.max(1) as f64;
    let scale = (aw / sw).min(ah / sh);
    let dw = (sw * scale).round().clamp(1.0, aw) as u32;
    let dh = (sh * scale).round().clamp(1.0, ah) as u32;
    let dx = avail_x + (avail_w.saturating_sub(dw)) / 2;
    let dy = avail_y + (avail_h.saturating_sub(dh)) / 2;
    (dx, dy, dw, dh)
}

/// 将缓存文本的可见墨水区域精准合成到 `(dst_ink_x, dst_ink_y)`，右侧严格裁剪到 `clip_right`。
#[allow(clippy::too_many_arguments)]
pub(super) fn blit_hud_text(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    bmp: &CachedHudText,
    dst_ink_x: i32,
    dst_ink_y: i32,
    clip_right: i32,
) {
    let max_x_in_ink = (clip_right - dst_ink_x).clamp(0, bmp.ink_w);
    for iy in 0..bmp.ink_h {
        let oy = dst_ink_y + iy;
        if oy < 0 || oy >= out_h as i32 {
            continue;
        }
        let sy = (bmp.ink_y0 + iy) as usize;
        if sy >= bmp.height as usize {
            continue;
        }
        for ix in 0..max_x_in_ink {
            let ox = dst_ink_x + ix;
            if ox < 0 || ox >= out_w as i32 {
                continue;
            }
            let sx = (bmp.ink_x0 + ix) as usize;
            if sx >= bmp.width as usize {
                continue;
            }
            let soff = (sy * (bmp.width as usize) + sx) * 4;
            let sa = bmp.pixels[soff + 3];
            if sa == 0 {
                continue;
            }
            let doff = ((oy as usize) * (out_w as usize) + (ox as usize)) * 4;
            blend_over_rgba(
                &mut out[doff..doff + 4],
                [
                    bmp.pixels[soff],
                    bmp.pixels[soff + 1],
                    bmp.pixels[soff + 2],
                    sa,
                ],
            );
        }
    }
}

#[inline]
pub(super) fn blend_over_rgba(dst: &mut [u8], src: [u8; 4]) {
    let sa = src[3] as u32;
    if sa == 0 {
        return;
    }
    if sa == 255 {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
        dst[3] = 255;
        return;
    }
    let inv = 255 - sa;
    dst[0] = ((src[0] as u32 * sa + dst[0] as u32 * inv + 127) / 255) as u8;
    dst[1] = ((src[1] as u32 * sa + dst[1] as u32 * inv + 127) / 255) as u8;
    dst[2] = ((src[2] as u32 * sa + dst[2] as u32 * inv + 127) / 255) as u8;
    dst[3] = 255;
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rect_alpha(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: [u8; 4],
) {
    if w <= 0 || h <= 0 || color[3] == 0 {
        return;
    }
    let x0 = x.max(0).min(out_w as i32);
    let y0 = y.max(0).min(out_h as i32);
    let x1 = (x + w).max(0).min(out_w as i32);
    let y1 = (y + h).max(0).min(out_h as i32);
    for py in y0..y1 {
        let row = (py as usize) * (out_w as usize);
        for px in x0..x1 {
            let off = (row + px as usize) * 4;
            blend_over_rgba(&mut out[off..off + 4], color);
        }
    }
}

pub(super) fn draw_rect_border(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: [u8; 4],
) {
    fill_rect_alpha(out, out_w, out_h, x, y, w, 1, color);
    fill_rect_alpha(out, out_w, out_h, x, y + h - 1, w, 1, color);
    fill_rect_alpha(out, out_w, out_h, x, y + 1, 1, h - 2, color);
    fill_rect_alpha(out, out_w, out_h, x + w - 1, y + 1, 1, h - 2, color);
}

pub(super) fn draw_mini_checkerboard(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    size: i32,
    alpha: u8,
) {
    let cell = (size / 4).max(3);
    for py in 0..size {
        let oy = y + py;
        if oy < 0 || oy >= out_h as i32 {
            continue;
        }
        for px in 0..size {
            let ox = x + px;
            if ox < 0 || ox >= out_w as i32 {
                continue;
            }
            let light = ((px / cell) + (py / cell)) % 2 == 0;
            let v = if light { 232 } else { 196 };
            let off = ((oy as usize) * (out_w as usize) + (ox as usize)) * 4;
            blend_over_rgba(&mut out[off..off + 4], [v, v, v, alpha]);
        }
    }
}

/// 抗锯齿圆角矩形 SDF 填充 + 可选 1px 内描边。
#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rounded_rect_alpha(
    out: &mut [u8],
    out_w: u32,
    out_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: f32,
    fill: [u8; 4],
    border: Option<[u8; 4]>,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let r = radius.clamp(0.0, (w.min(h) as f32) * 0.5);
    let x0 = x.max(0).min(out_w as i32);
    let y0 = y.max(0).min(out_h as i32);
    let x1 = (x + w).max(0).min(out_w as i32);
    let y1 = (y + h).max(0).min(out_h as i32);
    let cx = x as f32 + w as f32 * 0.5;
    let cy = y as f32 + h as f32 * 0.5;
    let hx = w as f32 * 0.5 - r;
    let hy = h as f32 * 0.5 - r;

    for py in y0..y1 {
        let dy = ((py as f32 + 0.5 - cy).abs() - hy).max(0.0);
        let row = (py as usize) * (out_w as usize);
        for px in x0..x1 {
            let dx = ((px as f32 + 0.5 - cx).abs() - hx).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() - r;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.001 {
                continue;
            }
            let off = (row + px as usize) * 4;
            if fill[3] > 0 {
                let fa = (fill[3] as f32 * cov).round() as u8;
                blend_over_rgba(&mut out[off..off + 4], [fill[0], fill[1], fill[2], fa]);
            }
            if let Some(bc) = border {
                if dist > -1.25 && dist < 0.35 && bc[3] > 0 {
                    let bcov = (1.0 - (dist + 0.5).abs() * 1.1).clamp(0.0, 1.0) * cov;
                    let ba = (bc[3] as f32 * bcov).round() as u8;
                    blend_over_rgba(&mut out[off..off + 4], [bc[0], bc[1], bc[2], ba]);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn blit_scaled_bilinear(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut [u8],
    dst_stride_w: u32,
    dst_stride_h: u32,
    dst_x: u32,
    dst_y: u32,
    dst_w: u32,
    dst_h: u32,
) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let ow = dst_stride_w as usize;
    let oh = dst_stride_h as usize;

    if sw == dw && sh == dh {
        for y in 0..dh {
            let oy = dst_y as usize + y;
            if oy >= oh {
                break;
            }
            let copy_px = dw.min(ow.saturating_sub(dst_x as usize));
            let s_off = y * sw * 4;
            let d_off = (oy * ow + dst_x as usize) * 4;
            dst[d_off..d_off + copy_px * 4].copy_from_slice(&src[s_off..s_off + copy_px * 4]);
        }
        return;
    }

    let copy_w = dw.min(ow.saturating_sub(dst_x as usize));
    if copy_w == 0 {
        return;
    }

    let x_ratio = sw as f32 / dw as f32;
    let y_ratio = sh as f32 / dh as f32;
    let max_x = (sw - 1) as f32;
    let max_y = (sh - 1) as f32;

    // 预计算水平采样表（8-bit 定点权重），消除内层循环浮点运算与边界 clamp。
    let mut x_table: Vec<(usize, usize, u32, u32)> = Vec::with_capacity(copy_w);
    for x in 0..copy_w {
        let fx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, max_x);
        let x0 = fx as usize;
        let x1 = (x0 + 1).min(sw - 1);
        let wx = (((fx - x0 as f32) * 256.0 + 0.5) as u32).min(256);
        x_table.push((x0 * 4, x1 * 4, 256 - wx, wx));
    }

    let row_stride = sw * 4;
    let dst_x_off = dst_x as usize;
    for y in 0..dh {
        let oy = dst_y as usize + y;
        if oy >= oh {
            break;
        }
        let fy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, max_y);
        let y0 = fy as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = (((fy - y0 as f32) * 256.0 + 0.5) as u32).min(256);
        let wy0 = 256 - wy;

        let r0 = &src[y0 * row_stride..y0 * row_stride + row_stride];
        let r1 = &src[y1 * row_stride..y1 * row_stride + row_stride];
        let dst_row_start = (oy * ow + dst_x_off) * 4;
        let dst_row = &mut dst[dst_row_start..dst_row_start + copy_w * 4];

        for (x, &(x0_off, x1_off, wx0, wx1)) in x_table.iter().enumerate() {
            let doff = x * 4;
            let p00 = &r0[x0_off..x0_off + 4];
            let p10 = &r0[x1_off..x1_off + 4];
            let p01 = &r1[x0_off..x0_off + 4];
            let p11 = &r1[x1_off..x1_off + 4];

            let top0 = p00[0] as u32 * wx0 + p10[0] as u32 * wx1;
            let bot0 = p01[0] as u32 * wx0 + p11[0] as u32 * wx1;
            dst_row[doff] = ((top0 * wy0 + bot0 * wy + 32768) >> 16) as u8;

            let top1 = p00[1] as u32 * wx0 + p10[1] as u32 * wx1;
            let bot1 = p01[1] as u32 * wx0 + p11[1] as u32 * wx1;
            dst_row[doff + 1] = ((top1 * wy0 + bot1 * wy + 32768) >> 16) as u8;

            let top2 = p00[2] as u32 * wx0 + p10[2] as u32 * wx1;
            let bot2 = p01[2] as u32 * wx0 + p11[2] as u32 * wx1;
            dst_row[doff + 2] = ((top2 * wy0 + bot2 * wy + 32768) >> 16) as u8;

            let top3 = p00[3] as u32 * wx0 + p10[3] as u32 * wx1;
            let bot3 = p01[3] as u32 * wx0 + p11[3] as u32 * wx1;
            dst_row[doff + 3] = ((top3 * wy0 + bot3 * wy + 32768) >> 16) as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn blit_scaled_alpha(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut [u8],
    dst_stride_w: u32,
    dst_stride_h: u32,
    dst_x: i32,
    dst_y: i32,
    dst_w: u32,
    dst_h: u32,
    alpha_mul: f32,
) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    for y in 0..dh {
        let oy = dst_y + y as i32;
        if oy < 0 || oy >= dst_stride_h as i32 {
            continue;
        }
        let sy = (y * sh) / dh;
        for x in 0..dw {
            let ox = dst_x + x as i32;
            if ox < 0 || ox >= dst_stride_w as i32 {
                continue;
            }
            let sx = (x * sw) / dw;
            let soff = (sy * sw + sx) * 4;
            let sa = (src[soff + 3] as f32 * alpha_mul).round().clamp(0.0, 255.0) as u8;
            if sa == 0 {
                continue;
            }
            let doff = ((oy as usize) * (dst_stride_w as usize) + (ox as usize)) * 4;
            blend_over_rgba(
                &mut dst[doff..doff + 4],
                [src[soff], src[soff + 1], src[soff + 2], sa],
            );
        }
    }
}
