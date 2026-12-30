#[inline]
pub(super) fn rgba8_to_argb_u32(r: u8, g: u8, b: u8, a: u8) -> u32 {
    if a == 0 {
        0
    } else {
        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }
}

// ============================================================================
// 像素颜色、混合、采样与脏区工具函数
// ============================================================================

#[inline]
pub(super) fn clamp_rect_bounds(
    rect: Option<(u32, u32, u32, u32)>,
    w: u32,
    h: u32,
) -> (u32, u32, u32, u32) {
    match rect {
        Some((x, y, rw, rh)) => {
            let x0 = x.min(w);
            let y0 = y.min(h);
            let x1 = x0.saturating_add(rw).min(w);
            let y1 = y0.saturating_add(rh).min(h);
            (x0, y0, x1, y1)
        }
        None => (0, 0, w, h),
    }
}

#[inline]
pub(super) fn unpack_argb_f32(c: u32) -> [f32; 4] {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        ((c >> 24) & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
pub(super) fn pack_argb_f32(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let ai = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    if ai == 0 {
        return 0;
    }
    let ri = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let gi = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let bi = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (ai << 24) | (ri << 16) | (gi << 8) | bi
}

#[inline]
pub(super) fn blend_rgb_over(dst: [f32; 3], src: [f32; 4]) -> [f32; 3] {
    let a = src[3].clamp(0.0, 1.0);
    let inv = 1.0 - a;
    [
        src[0] * a + dst[0] * inv,
        src[1] * a + dst[1] * inv,
        src[2] * a + dst[2] * inv,
    ]
}

#[inline]
pub(super) fn over_rgba_f32(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let sa = src[3].clamp(0.0, 1.0);
    if sa <= 1e-6 {
        return dst;
    }
    let da = dst[3].clamp(0.0, 1.0);
    if da <= 1e-6 {
        return src;
    }
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-6 {
        return [0.0; 4];
    }
    let inv_out = 1.0 / out_a;
    let d_factor = da * (1.0 - sa);
    [
        (src[0] * sa + dst[0] * d_factor) * inv_out,
        (src[1] * sa + dst[1] * d_factor) * inv_out,
        (src[2] * sa + dst[2] * d_factor) * inv_out,
        out_a,
    ]
}

/// 标准 Straight-Alpha Porter-Duff Over（支持上层乘性 opacity）
#[inline]
pub(super) fn porter_duff_over_argb(dst: u32, src: u32, opacity: f32) -> u32 {
    let sa_u8 = (src >> 24) & 0xFF;
    if sa_u8 == 0 || opacity <= 1e-5 {
        return dst;
    }
    let sa = (sa_u8 as f32 / 255.0) * opacity.clamp(0.0, 1.0);
    if sa <= 1e-6 {
        return dst;
    }
    let da_u8 = (dst >> 24) & 0xFF;
    if da_u8 == 0 {
        let a = (sa * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
        return if a == 0 {
            0
        } else {
            (a << 24) | (src & 0x00FF_FFFF)
        };
    }
    if sa >= 0.9999 {
        return 0xFF00_0000 | (src & 0x00FF_FFFF);
    }

    let da = da_u8 as f32 / 255.0;
    let d_w = da * (1.0 - sa);
    let out_a = sa + d_w;
    if out_a <= 1e-6 {
        return 0;
    }
    let inv_a = 1.0 / out_a;

    let sr = ((src >> 16) & 0xFF) as f32;
    let sg = ((src >> 8) & 0xFF) as f32;
    let sb = (src & 0xFF) as f32;

    let dr = ((dst >> 16) & 0xFF) as f32;
    let dg = ((dst >> 8) & 0xFF) as f32;
    let db = (dst & 0xFF) as f32;

    let r = ((sr * sa + dr * d_w) * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = ((sg * sa + dg * d_w) * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let b = ((sb * sa + db * d_w) * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let a = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

#[inline]
pub(super) fn lerp_argb_premul(old_argb: u32, target_rgba: [f32; 4], t: f32) -> u32 {
    let old = unpack_argb_f32(old_argb);
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let oa = old[3] * inv + target_rgba[3] * t;
    if oa <= 1e-5 {
        return 0;
    }
    let inv_a = 1.0 / oa;
    let r = (old[0] * old[3] * inv + target_rgba[0] * target_rgba[3] * t) * inv_a;
    let g = (old[1] * old[3] * inv + target_rgba[1] * target_rgba[3] * t) * inv_a;
    let b = (old[2] * old[3] * inv + target_rgba[2] * target_rgba[3] * t) * inv_a;
    pack_argb_f32(r, g, b, oa)
}

/// UV 空间 ARGB8888 预乘双线性采样（防透明边界黑晕）
#[inline]
pub(crate) fn sample_argb_bilinear_premul(buf: &[u32], w: u32, h: u32, u: f32, v: f32) -> [f32; 4] {
    let uu = if (0.0..1.0).contains(&u) {
        u
    } else {
        u.rem_euclid(1.0)
    };
    let vv = if (0.0..1.0).contains(&v) {
        v
    } else {
        v.rem_euclid(1.0)
    };
    let fx = uu * (w - 1).max(1) as f32;
    let fy = vv * (h - 1).max(1) as f32;
    sample_screen_argb_bilinear_premul(buf, w, h, fx, fy)
}

/// 像素坐标空间 ARGB8888 预乘双线性采样
#[inline]
pub(super) fn sample_screen_argb_bilinear_premul(
    buf: &[u32],
    w: u32,
    h: u32,
    fx: f32,
    fy: f32,
) -> [f32; 4] {
    let fx = fx.clamp(0.0, (w - 1) as f32);
    let fy = fy.clamp(0.0, (h - 1) as f32);
    let x0 = (fx.floor() as u32).min(w - 1);
    let y0 = (fy.floor() as u32).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let p00 = buf[(y0 as usize) * (w as usize) + x0 as usize];
    let p10 = buf[(y0 as usize) * (w as usize) + x1 as usize];
    let p01 = buf[(y1 as usize) * (w as usize) + x0 as usize];
    let p11 = buf[(y1 as usize) * (w as usize) + x1 as usize];
    if ((p00 | p10 | p01 | p11) >> 24) == 0 {
        return [0.0; 4];
    }

    let to_pm = |c: u32| -> [f32; 4] {
        let a = ((c >> 24) & 0xFF) as f32 / 255.0;
        [
            (((c >> 16) & 0xFF) as f32 / 255.0) * a,
            (((c >> 8) & 0xFF) as f32 / 255.0) * a,
            ((c & 0xFF) as f32 / 255.0) * a,
            a,
        ]
    };
    let c00 = to_pm(p00);
    let c10 = to_pm(p10);
    let c01 = to_pm(p01);
    let c11 = to_pm(p11);

    let mut pm = [0.0f32; 4];
    for i in 0..4 {
        let r0 = c00[i] + (c10[i] - c00[i]) * tx;
        let r1 = c01[i] + (c11[i] - c01[i]) * tx;
        pm[i] = r0 + (r1 - r0) * ty;
    }
    if pm[3] > 1e-5 {
        let inv = 1.0 / pm[3];
        [
            (pm[0] * inv).clamp(0.0, 1.0),
            (pm[1] * inv).clamp(0.0, 1.0),
            (pm[2] * inv).clamp(0.0, 1.0),
            pm[3].clamp(0.0, 1.0),
        ]
    } else {
        [0.0; 4]
    }
}

#[inline]
pub(super) fn screen_neighborhood_changed(
    proxy: &[u32],
    base: &[u32],
    w: u32,
    h: u32,
    fx: f32,
    fy: f32,
) -> bool {
    let fx = fx.clamp(0.0, (w - 1) as f32);
    let fy = fy.clamp(0.0, (h - 1) as f32);
    let x0 = (fx.floor() as u32).min(w - 1);
    let y0 = (fy.floor() as u32).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let i00 = (y0 as usize) * (w as usize) + x0 as usize;
    let i10 = (y0 as usize) * (w as usize) + x1 as usize;
    let i01 = (y1 as usize) * (w as usize) + x0 as usize;
    let i11 = (y1 as usize) * (w as usize) + x1 as usize;
    proxy[i00] != base[i00]
        || proxy[i10] != base[i10]
        || proxy[i01] != base[i01]
        || proxy[i11] != base[i11]
}
