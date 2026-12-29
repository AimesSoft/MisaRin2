//! 图层混合模式数学与 CPU 合成管线（遵循 Photoshop / W3C Compositing 规范）。

use crate::rin::{CanvasLayerBlendMode, CanvasLayerData};

const EPSILON: f64 = 1e-7;

/// 判断混合模式是否属于 Photoshop "Special 8" 填充不透明度模式。
#[inline]
pub(crate) fn is_special_fill_opacity_mode(mode: CanvasLayerBlendMode) -> bool {
    matches!(
        mode,
        CanvasLayerBlendMode::ColorBurn
            | CanvasLayerBlendMode::LinearBurn
            | CanvasLayerBlendMode::ColorDodge
            | CanvasLayerBlendMode::LinearDodge
            | CanvasLayerBlendMode::VividLight
            | CanvasLayerBlendMode::LinearLight
            | CanvasLayerBlendMode::HardMix
            | CanvasLayerBlendMode::Difference
    )
}

/// 混合两个 ARGB (`0xAARRGGBB`) 像素，返回混合后的 ARGB 像素。
pub fn blend_argb(dst: u32, src: u32, mode: CanvasLayerBlendMode, pixel_index: usize) -> u32 {
    let src_a = (src >> 24) & 0xff;
    if src_a == 0 {
        return dst;
    }

    if mode == CanvasLayerBlendMode::Dissolve {
        return blend_dissolve(dst, src, pixel_index);
    }

    let dst_a = (dst >> 24) & 0xff;
    if dst_a == 0 {
        return src;
    }

    let sa = src_a as f64 / 255.0;
    let da = dst_a as f64 / 255.0;

    let sr = ((src >> 16) & 0xff) as f64 / 255.0;
    let sg = ((src >> 8) & 0xff) as f64 / 255.0;
    let sb = (src & 0xff) as f64 / 255.0;

    let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
    let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
    let db = (dst & 0xff) as f64 / 255.0;

    let (fr, fg, fb) = blend_rgb_mode(dr, dg, db, sr, sg, sb, mode);

    // W3C / Photoshop 半透明底图合成公式：
    // Cs' = (1 - da) * Cs + da * B(Cb, Cs)
    let cs_r = (1.0 - da) * sr + da * fr;
    let cs_g = (1.0 - da) * sg + da * fg;
    let cs_b = (1.0 - da) * sb + da * fb;

    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return 0;
    }

    let rr = (cs_r * sa + dr * da * (1.0 - sa)) / out_a;
    let rg = (cs_g * sa + dg * da * (1.0 - sa)) / out_a;
    let rb = (cs_b * sa + db * da * (1.0 - sa)) / out_a;

    (to_byte(out_a) << 24) | (to_byte(rr) << 16) | (to_byte(rg) << 8) | to_byte(rb)
}

/// 支持独立 `opacity` 与 `fill_opacity`（含 Photoshop Special 8 模式语义）的像素混合。
pub(crate) fn blend_argb_with_fill(
    dst: u32,
    src: u32,
    opacity: f64,
    fill_opacity: f64,
    mode: CanvasLayerBlendMode,
    pixel_index: usize,
) -> u32 {
    let raw_src_a = (src >> 24) & 0xff;
    if raw_src_a == 0 || opacity <= 0.0 {
        return dst;
    }
    let opa = opacity.clamp(0.0, 1.0);
    let fill = fill_opacity.clamp(0.0, 1.0);

    if fill >= 1.0 - 1e-6 || !is_special_fill_opacity_mode(mode) {
        let total_a = (raw_src_a as f64 / 255.0) * opa * fill;
        if total_a <= 0.0 {
            return dst;
        }
        let eff_src = (to_byte(total_a) << 24) | (src & 0x00FF_FFFF);
        return blend_argb(dst, eff_src, mode, pixel_index);
    }

    if fill <= 0.0 {
        return dst;
    }

    let sa = (raw_src_a as f64 / 255.0) * opa;
    if sa <= 0.0 {
        return dst;
    }

    let dst_a = (dst >> 24) & 0xff;
    let sr = ((src >> 16) & 0xff) as f64 / 255.0;
    let sg = ((src >> 8) & 0xff) as f64 / 255.0;
    let sb = (src & 0xff) as f64 / 255.0;

    if dst_a == 0 {
        // 透明底图上，Special 8 模式的源像素按 sa * fill 落盘
        let out_a = sa * fill;
        if out_a <= 0.0 {
            return 0;
        }
        return (to_byte(out_a) << 24) | (src & 0x00FF_FFFF);
    }

    let da = dst_a as f64 / 255.0;
    let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
    let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
    let db = (dst & 0xff) as f64 / 255.0;

    let (fr, fg, fb) = blend_rgb_special_fill(dr, dg, db, sr, sg, sb, fill, mode);

    // Special 8 模式中，在底图不透明区使用 sa（由 opacity 控制），
    // 在底图透明区（1 - da）仍受 fill 缩放
    let out_a = sa * fill + da * (1.0 - sa * fill);
    if out_a <= 0.0 {
        return 0;
    }

    // 预乘分解：
    // - 交叠区 (sa * da): 按 Special-fill 混合结果 fr，叠加到 da 上
    // - 仅源区 (sa * fill * (1 - da)): 源颜色 sr
    // - 仅底区 (da * (1 - sa)): 底颜色 dr
    // 归一化系数 = sa * fill * (1 - da) + sa * da + da * (1 - sa) = da + sa * fill * (1 - da) = out_a!
    let w_src_only = sa * fill * (1.0 - da);
    let w_both = sa * da;
    let w_dst_only = da * (1.0 - sa);

    let rr = (w_src_only * sr + w_both * fr + w_dst_only * dr) / out_a;
    let rg = (w_src_only * sg + w_both * fg + w_dst_only * dg) / out_a;
    let rb = (w_src_only * sb + w_both * fb + w_dst_only * db) / out_a;

    (to_byte(out_a) << 24) | (to_byte(rr) << 16) | (to_byte(rg) << 8) | to_byte(rb)
}

/// 在剪贴组内部对直通底色做 Source-Atop 混合（不改变剪贴组的输出 Alpha）。
pub(crate) fn blend_atop_rgb(
    dst_rgb: (f64, f64, f64),
    src: u32,
    opacity: f64,
    fill_opacity: f64,
    mode: CanvasLayerBlendMode,
    pixel_index: usize,
) -> (f64, f64, f64) {
    let raw_src_a = (src >> 24) & 0xff;
    if raw_src_a == 0 || opacity <= 0.0 || fill_opacity <= 0.0 {
        return dst_rgb;
    }
    let opa = opacity.clamp(0.0, 1.0);
    let fill = fill_opacity.clamp(0.0, 1.0);
    let (dr, dg, db) = dst_rgb;
    let sr = ((src >> 16) & 0xff) as f64 / 255.0;
    let sg = ((src >> 8) & 0xff) as f64 / 255.0;
    let sb = (src & 0xff) as f64 / 255.0;

    if mode == CanvasLayerBlendMode::Dissolve {
        let sa = (raw_src_a as f64 / 255.0) * opa * fill;
        let dst_u32 = (0xffu32 << 24) | (to_byte(dr) << 16) | (to_byte(dg) << 8) | to_byte(db);
        let eff_src = (to_byte(sa) << 24) | (src & 0x00FF_FFFF);
        let noise = pseudo_random(pixel_index, eff_src, dst_u32);
        return if noise <= sa { (sr, sg, sb) } else { dst_rgb };
    }

    if fill < 1.0 - 1e-6 && is_special_fill_opacity_mode(mode) {
        let sa = (raw_src_a as f64 / 255.0) * opa;
        let (fr, fg, fb) = blend_rgb_special_fill(dr, dg, db, sr, sg, sb, fill, mode);
        return (
            dr * (1.0 - sa) + fr * sa,
            dg * (1.0 - sa) + fg * sa,
            db * (1.0 - sa) + fb * sa,
        );
    }

    let sa = (raw_src_a as f64 / 255.0) * opa * fill;
    let (fr, fg, fb) = blend_rgb_mode(dr, dg, db, sr, sg, sb, mode);
    (
        dr * (1.0 - sa) + fr * sa,
        dg * (1.0 - sa) + fg * sa,
        db * (1.0 - sa) + fb * sa,
    )
}

/// 在预乘 Alpha 空间中执行 Photoshop Knockout 挖空：
/// 将当前缓冲 `cur` 按 `shape_alpha` 向挖空目标底图 `knockout_bg` 插值替换。
pub(crate) fn apply_knockout_argb(cur: u32, knockout_bg: u32, shape_alpha: f64) -> u32 {
    let k = shape_alpha.clamp(0.0, 1.0);
    if k <= 0.0 {
        return cur;
    }
    if k >= 1.0 {
        return knockout_bg;
    }

    let ca = ((cur >> 24) & 0xff) as f64 / 255.0;
    let cr = ((cur >> 16) & 0xff) as f64 / 255.0;
    let cg = ((cur >> 8) & 0xff) as f64 / 255.0;
    let cb = (cur & 0xff) as f64 / 255.0;

    let ka = ((knockout_bg >> 24) & 0xff) as f64 / 255.0;
    let kr = ((knockout_bg >> 16) & 0xff) as f64 / 255.0;
    let kg = ((knockout_bg >> 8) & 0xff) as f64 / 255.0;
    let kb = (knockout_bg & 0xff) as f64 / 255.0;

    let out_a = ca * (1.0 - k) + ka * k;
    if out_a <= 0.0 {
        return 0;
    }
    let out_r = (cr * ca * (1.0 - k) + kr * ka * k) / out_a;
    let out_g = (cg * ca * (1.0 - k) + kg * ka * k) / out_a;
    let out_b = (cb * ca * (1.0 - k) + kb * ka * k) / out_a;

    (to_byte(out_a) << 24) | (to_byte(out_r) << 16) | (to_byte(out_g) << 8) | to_byte(out_b)
}

/// 纯 RGB 混合函数 `B(Cb, Cs)`（`d` 为底图 `Cb`，`s` 为源图 `Cs`）。
pub(crate) fn blend_rgb_mode(
    dr: f64,
    dg: f64,
    db: f64,
    sr: f64,
    sg: f64,
    sb: f64,
    mode: CanvasLayerBlendMode,
) -> (f64, f64, f64) {
    match mode {
        CanvasLayerBlendMode::Normal
        | CanvasLayerBlendMode::Dissolve
        | CanvasLayerBlendMode::PassThrough => (sr, sg, sb),
        CanvasLayerBlendMode::Darken => (sr.min(dr), sg.min(dg), sb.min(db)),
        CanvasLayerBlendMode::Multiply => (sr * dr, sg * dg, sb * db),
        CanvasLayerBlendMode::ColorBurn => {
            (color_burn(sr, dr), color_burn(sg, dg), color_burn(sb, db))
        }
        CanvasLayerBlendMode::LinearBurn => (
            clamp01(dr + sr - 1.0),
            clamp01(dg + sg - 1.0),
            clamp01(db + sb - 1.0),
        ),
        CanvasLayerBlendMode::DarkerColor => {
            if lum(sr, sg, sb) < lum(dr, dg, db) {
                (sr, sg, sb)
            } else {
                (dr, dg, db)
            }
        }
        CanvasLayerBlendMode::Lighten => (sr.max(dr), sg.max(dg), sb.max(db)),
        CanvasLayerBlendMode::Screen => (
            1.0 - (1.0 - sr) * (1.0 - dr),
            1.0 - (1.0 - sg) * (1.0 - dg),
            1.0 - (1.0 - sb) * (1.0 - db),
        ),
        CanvasLayerBlendMode::ColorDodge => (
            color_dodge(sr, dr),
            color_dodge(sg, dg),
            color_dodge(sb, db),
        ),
        CanvasLayerBlendMode::LinearDodge => (clamp01(dr + sr), clamp01(dg + sg), clamp01(db + sb)),
        CanvasLayerBlendMode::LighterColor => {
            if lum(sr, sg, sb) > lum(dr, dg, db) {
                (sr, sg, sb)
            } else {
                (dr, dg, db)
            }
        }
        CanvasLayerBlendMode::Overlay => (overlay(sr, dr), overlay(sg, dg), overlay(sb, db)),
        CanvasLayerBlendMode::SoftLight => {
            (soft_light(sr, dr), soft_light(sg, dg), soft_light(sb, db))
        }
        CanvasLayerBlendMode::HardLight => {
            (hard_light(sr, dr), hard_light(sg, dg), hard_light(sb, db))
        }
        CanvasLayerBlendMode::VividLight => (
            vivid_light(sr, dr),
            vivid_light(sg, dg),
            vivid_light(sb, db),
        ),
        CanvasLayerBlendMode::LinearLight => (
            clamp01(dr + 2.0 * sr - 1.0),
            clamp01(dg + 2.0 * sg - 1.0),
            clamp01(db + 2.0 * sb - 1.0),
        ),
        CanvasLayerBlendMode::PinLight => (pin_light(sr, dr), pin_light(sg, dg), pin_light(sb, db)),
        CanvasLayerBlendMode::HardMix => (hard_mix(sr, dr), hard_mix(sg, dg), hard_mix(sb, db)),
        CanvasLayerBlendMode::Difference => ((dr - sr).abs(), (dg - sg).abs(), (db - sb).abs()),
        CanvasLayerBlendMode::Exclusion => (
            dr + sr - 2.0 * dr * sr,
            dg + sg - 2.0 * dg * sg,
            db + sb - 2.0 * db * sb,
        ),
        CanvasLayerBlendMode::Subtract => {
            ((dr - sr).max(0.0), (dg - sg).max(0.0), (db - sb).max(0.0))
        }
        CanvasLayerBlendMode::Divide => (divide(dr, sr), divide(dg, sg), divide(db, sb)),
        CanvasLayerBlendMode::Hue
        | CanvasLayerBlendMode::Saturation
        | CanvasLayerBlendMode::Color
        | CanvasLayerBlendMode::Luminosity => blend_hsy_modes(sr, sg, sb, dr, dg, db, mode),
    }
}

fn blend_rgb_special_fill(
    dr: f64,
    dg: f64,
    db: f64,
    sr: f64,
    sg: f64,
    sb: f64,
    fill: f64,
    mode: CanvasLayerBlendMode,
) -> (f64, f64, f64) {
    let apply = |d: f64, s: f64| -> f64 {
        match mode {
            CanvasLayerBlendMode::ColorBurn => color_burn(1.0 - fill * (1.0 - s), d),
            CanvasLayerBlendMode::LinearBurn => clamp01(d + fill * (s - 1.0)),
            CanvasLayerBlendMode::ColorDodge => color_dodge(fill * s, d),
            CanvasLayerBlendMode::LinearDodge => clamp01(d + fill * s),
            CanvasLayerBlendMode::VividLight => {
                if s <= 0.5 {
                    color_burn(1.0 - fill * (1.0 - 2.0 * s), d)
                } else {
                    color_dodge(fill * (2.0 * s - 1.0), d)
                }
            }
            CanvasLayerBlendMode::LinearLight => clamp01(d + fill * (2.0 * s - 1.0)),
            CanvasLayerBlendMode::HardMix => {
                if fill >= 1.0 - 1e-6 {
                    hard_mix(s, d)
                } else {
                    clamp01((d + fill * s - fill) / (1.0 - fill))
                }
            }
            CanvasLayerBlendMode::Difference => (d - fill * s).abs(),
            _ => s,
        }
    };
    (apply(dr, sr), apply(dg, sg), apply(db, sb))
}

fn blend_dissolve(dst: u32, src: u32, pixel_index: usize) -> u32 {
    let src_a = (src >> 24) & 0xff;
    if src_a == 0 {
        return dst;
    }

    let sa = src_a as f64 / 255.0;
    let noise = pseudo_random(pixel_index, src, dst);
    if noise > sa {
        return dst;
    }

    let dst_a = (dst >> 24) & 0xff;
    let effective_alpha = 1.0;
    let da = dst_a as f64 / 255.0;

    let sr = ((src >> 16) & 0xff) as f64 / 255.0;
    let sg = ((src >> 8) & 0xff) as f64 / 255.0;
    let sb = (src & 0xff) as f64 / 255.0;

    let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
    let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
    let db = (dst & 0xff) as f64 / 255.0;

    let out_a = effective_alpha + da * (1.0 - effective_alpha);
    if out_a <= 0.0 {
        return 0;
    }

    let rr = (sr * effective_alpha + dr * da * (1.0 - effective_alpha)) / out_a;
    let rg = (sg * effective_alpha + dg * da * (1.0 - effective_alpha)) / out_a;
    let rb = (sb * effective_alpha + db * da * (1.0 - effective_alpha)) / out_a;

    (to_byte(out_a) << 24) | (to_byte(rr) << 16) | (to_byte(rg) << 8) | to_byte(rb)
}

#[inline]
fn to_byte(value: f64) -> u32 {
    (clamp01(value) * 255.0).round().clamp(0.0, 255.0) as u32
}

#[inline]
fn clamp01(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

fn color_burn(s: f64, d: f64) -> f64 {
    if d >= 1.0 - EPSILON {
        1.0
    } else if s <= EPSILON {
        0.0
    } else {
        1.0 - ((1.0 - d) / s).min(1.0)
    }
}

fn color_dodge(s: f64, d: f64) -> f64 {
    if d <= EPSILON {
        0.0
    } else if s >= 1.0 - EPSILON {
        1.0
    } else {
        (d / (1.0 - s)).min(1.0)
    }
}

fn overlay(s: f64, d: f64) -> f64 {
    if d <= 0.5 {
        2.0 * s * d
    } else {
        1.0 - 2.0 * (1.0 - s) * (1.0 - d)
    }
}

fn hard_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        2.0 * s * d
    } else {
        1.0 - 2.0 * (1.0 - s) * (1.0 - d)
    }
}

fn soft_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        d - (1.0 - 2.0 * s) * d * (1.0 - d)
    } else {
        d + (2.0 * s - 1.0) * (soft_light_lum(d) - d)
    }
}

fn soft_light_lum(d: f64) -> f64 {
    if d <= 0.25 {
        ((16.0 * d - 12.0) * d + 4.0) * d
    } else {
        d.sqrt()
    }
}

fn vivid_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        if s <= EPSILON {
            0.0
        } else {
            1.0 - ((1.0 - d) / (2.0 * s)).min(1.0)
        }
    } else if s >= 1.0 - EPSILON {
        1.0
    } else {
        (d / (2.0 * (1.0 - s))).min(1.0)
    }
}

fn pin_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        d.min(2.0 * s)
    } else {
        d.max(2.0 * s - 1.0)
    }
}

fn hard_mix(s: f64, d: f64) -> f64 {
    // Photoshop Hard Mix 精确边界语义（等价于 Vivid Light 阈值）：
    // s + d > 1.0 时为 1.0；当 s + d == 1.0 时仅在 d > 0.5 时为 1.0
    // （例如 d=0, s=1 -> 0；d=1, s=0 -> 1）。
    let sum = s + d;
    if sum > 1.0 + 1e-9 || ((sum - 1.0).abs() <= 1e-9 && d > 0.5) {
        1.0
    } else {
        0.0
    }
}

fn divide(d: f64, s: f64) -> f64 {
    if d <= EPSILON {
        0.0
    } else if s <= EPSILON {
        1.0
    } else {
        clamp01(d / s)
    }
}

#[inline]
fn lum(r: f64, g: f64, b: f64) -> f64 {
    0.30 * r + 0.59 * g + 0.11 * b
}

fn clip_color(mut r: f64, mut g: f64, mut b: f64) -> (f64, f64, f64) {
    let l = lum(r, g, b);
    let n = r.min(g).min(b);
    let x = r.max(g).max(b);
    if n < 0.0 {
        let denom = l - n;
        if denom > EPSILON {
            r = l + ((r - l) * l) / denom;
            g = l + ((g - l) * l) / denom;
            b = l + ((b - l) * l) / denom;
        } else {
            r = l;
            g = l;
            b = l;
        }
    }
    if x > 1.0 {
        let denom = x - l;
        if denom > EPSILON {
            r = l + ((r - l) * (1.0 - l)) / denom;
            g = l + ((g - l) * (1.0 - l)) / denom;
            b = l + ((b - l) * (1.0 - l)) / denom;
        } else {
            r = l;
            g = l;
            b = l;
        }
    }
    (clamp01(r), clamp01(g), clamp01(b))
}

fn set_lum(r: f64, g: f64, b: f64, l: f64) -> (f64, f64, f64) {
    let d = l - lum(r, g, b);
    clip_color(r + d, g + d, b + d)
}

#[inline]
fn sat(r: f64, g: f64, b: f64) -> f64 {
    r.max(g).max(b) - r.min(g).min(b)
}

fn set_sat(r: f64, g: f64, b: f64, s: f64) -> (f64, f64, f64) {
    let mut c = [r, g, b];
    let mut idx = [0usize, 1, 2];
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    if c[idx[1]] > c[idx[2]] {
        idx.swap(1, 2);
    }
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    let (i_min, i_mid, i_max) = (idx[0], idx[1], idx[2]);
    let c_min = c[i_min];
    let c_mid = c[i_mid];
    let c_max = c[i_max];
    if c_max > c_min {
        c[i_mid] = ((c_mid - c_min) * s) / (c_max - c_min);
        c[i_max] = s;
    } else {
        c[i_mid] = 0.0;
        c[i_max] = 0.0;
    }
    c[i_min] = 0.0;
    (c[0], c[1], c[2])
}

fn blend_hsy_modes(
    sr: f64,
    sg: f64,
    sb: f64,
    dr: f64,
    dg: f64,
    db: f64,
    mode: CanvasLayerBlendMode,
) -> (f64, f64, f64) {
    match mode {
        CanvasLayerBlendMode::Hue => {
            let (r, g, b) = set_sat(sr, sg, sb, sat(dr, dg, db));
            set_lum(r, g, b, lum(dr, dg, db))
        }
        CanvasLayerBlendMode::Saturation => {
            let (r, g, b) = set_sat(dr, dg, db, sat(sr, sg, sb));
            set_lum(r, g, b, lum(dr, dg, db))
        }
        CanvasLayerBlendMode::Color => set_lum(sr, sg, sb, lum(dr, dg, db)),
        CanvasLayerBlendMode::Luminosity => set_lum(dr, dg, db, lum(sr, sg, sb)),
        _ => (dr, dg, db),
    }
}

fn pseudo_random(index: usize, src: u32, dst: u32) -> f64 {
    let mut hash: u32 = 0x9E37_79B9;
    hash = mix_hash(hash, index as u32);
    hash = mix_hash(hash, src);
    hash = mix_hash(hash, dst);
    hash ^= hash >> 16;
    hash as f64 / (u32::MAX as f64)
}

fn mix_hash(hash: u32, value: u32) -> u32 {
    let mut mixed = hash ^ value;
    mixed = mixed.wrapping_mul(0x7FEB_352D);
    mixed ^= mixed >> 15;
    mixed = mixed.wrapping_mul(0x846C_A68B);
    mixed ^= mixed >> 16;
    mixed
}

/// 将单层扩展为画布全尺寸 ARGB (`u32`) 数组（处理 `bitmap_left`/`bitmap_top` 偏移与 `fill_color`）。
pub fn build_layer_argb(layer: &CanvasLayerData, width: usize, height: usize) -> Vec<u32> {
    let mut pixels = vec![0u32; width * height];
    if let (Some(bitmap), Some(src_w), Some(src_h)) = (
        layer.bitmap.as_deref(),
        layer.bitmap_width,
        layer.bitmap_height,
    ) {
        let src_w = src_w as usize;
        let src_h = src_h as usize;
        let offset_x = layer.bitmap_left.unwrap_or(0);
        let offset_y = layer.bitmap_top.unwrap_or(0);
        for y in 0..src_h {
            let canvas_y = y as i32 + offset_y;
            if canvas_y < 0 || canvas_y >= height as i32 {
                continue;
            }
            let row_offset = y * src_w;
            for x in 0..src_w {
                let canvas_x = x as i32 + offset_x;
                if canvas_x < 0 || canvas_x >= width as i32 {
                    continue;
                }
                let rgba_idx = (row_offset + x) * 4;
                if rgba_idx + 3 >= bitmap.len() {
                    continue;
                }
                // This is the editable layer, in straight alpha. Keep RGB
                // under zero alpha just as build_layer_rgba does. The
                // compositor, not the loader, decides what is visible.
                let a = bitmap[rgba_idx + 3] as u32;
                let r = bitmap[rgba_idx] as u32;
                let g = bitmap[rgba_idx + 1] as u32;
                let b = bitmap[rgba_idx + 2] as u32;
                pixels[canvas_y as usize * width + canvas_x as usize] =
                    (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
    } else if let Some(fill) = layer.fill_color {
        pixels.fill(fill);
    }
    pixels
}

/// 将单层扩展为画布全尺寸 RGBA8888 字节数组。
pub fn build_layer_rgba(layer: &CanvasLayerData, width: usize, height: usize) -> Vec<u8> {
    let mut output = vec![0u8; width * height * 4];
    if let (Some(bitmap), Some(src_w), Some(src_h)) = (
        layer.bitmap.as_deref(),
        layer.bitmap_width,
        layer.bitmap_height,
    ) {
        let src_w = src_w as usize;
        let src_h = src_h as usize;
        let left = layer.bitmap_left.unwrap_or(0);
        let top = layer.bitmap_top.unwrap_or(0);
        for y in 0..src_h {
            let dest_y = y as i32 + top;
            if dest_y < 0 || dest_y >= height as i32 {
                continue;
            }
            let src_row = y * src_w * 4;
            let (src_x, dest_x) = if left < 0 {
                ((-left) as usize, 0usize)
            } else {
                (0usize, left as usize)
            };
            if src_x >= src_w || dest_x >= width {
                continue;
            }
            let max_pixels = (src_w - src_x).min(width - dest_x);
            if max_pixels == 0 {
                continue;
            }
            let src_start = src_row + src_x * 4;
            let copy_bytes = max_pixels * 4;
            if src_start + copy_bytes > bitmap.len() {
                continue;
            }
            let dest_start = (dest_y as usize * width + dest_x) * 4;
            output[dest_start..dest_start + copy_bytes]
                .copy_from_slice(&bitmap[src_start..src_start + copy_bytes]);
        }
        return output;
    }
    if let Some(fill) = layer.fill_color {
        let r = ((fill >> 16) & 0xff) as u8;
        let g = ((fill >> 8) & 0xff) as u8;
        let b = (fill & 0xff) as u8;
        let a = ((fill >> 24) & 0xff) as u8;
        for px in output.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = a;
        }
    }
    output
}

/// 合成所有可见图层（包含图层分组、穿透/隔离组、剪贴蒙版与 28 种混合模式），返回 ARGB (`u32`) 画布缓冲。
pub fn composite_layers_argb(width: usize, height: usize, layers: &[CanvasLayerData]) -> Vec<u32> {
    let pixel_count = width.saturating_mul(height);
    if pixel_count == 0 || layers.is_empty() {
        return vec![0u32; pixel_count];
    }

    // 快速检查：若没有任何分组，走原有高效剪贴组路径；若有分组则递归构造图层树精确合成。
    let has_groups = layers.iter().any(|l| l.is_group);
    if !has_groups {
        return composite_flat_layers_argb(width, height, layers);
    }

    enum TreeNode<'a> {
        Leaf(&'a CanvasLayerData),
        Group {
            layer: &'a CanvasLayerData,
            children: Vec<TreeNode<'a>>,
        },
    }

    fn build_tree<'a>(
        layers: &'a [CanvasLayerData],
        parent_id: Option<&str>,
    ) -> Vec<TreeNode<'a>> {
        let mut nodes = Vec::new();
        for layer in layers {
            if layer.parent_id.as_deref() != parent_id {
                continue;
            }
            if layer.is_group {
                let children = build_tree(layers, Some(layer.id.as_str()));
                nodes.push(TreeNode::Group { layer, children });
            } else {
                nodes.push(TreeNode::Leaf(layer));
            }
        }
        nodes
    }

    fn render_node_isolated(
        node: &TreeNode<'_>,
        width: usize,
        height: usize,
    ) -> Vec<u32> {
        let pixel_count = width * height;
        match node {
            TreeNode::Leaf(l) => build_layer_argb(l, width, height),
            TreeNode::Group { children, .. } => {
                let mut buf = vec![0u32; pixel_count];
                render_siblings_into(children, width, height, &mut buf);
                buf
            }
        }
    }

    fn node_meta<'a>(node: &'a TreeNode<'a>) -> &'a CanvasLayerData {
        match node {
            TreeNode::Leaf(l) => l,
            TreeNode::Group { layer, .. } => layer,
        }
    }

    fn lerp_premul_argb(dst: u32, src: u32, factor: f64) -> u32 {
        let t = factor.clamp(0.0, 1.0);
        if t <= 0.0 {
            return dst;
        }
        if t >= 1.0 {
            return src;
        }
        let da = ((dst >> 24) & 0xff) as f64 / 255.0;
        let dr = ((dst >> 16) & 0xff) as f64 / 255.0 * da;
        let dg = ((dst >> 8) & 0xff) as f64 / 255.0 * da;
        let db = (dst & 0xff) as f64 / 255.0 * da;

        let sa = ((src >> 24) & 0xff) as f64 / 255.0;
        let sr = ((src >> 16) & 0xff) as f64 / 255.0 * sa;
        let sg = ((src >> 8) & 0xff) as f64 / 255.0 * sa;
        let sb = (src & 0xff) as f64 / 255.0 * sa;

        let out_a = da + (sa - da) * t;
        if out_a <= 1e-6 {
            return 0;
        }
        let out_r = (dr + (sr - dr) * t) / out_a;
        let out_g = (dg + (sg - dg) * t) / out_a;
        let out_b = (db + (sb - db) * t) / out_a;
        (to_byte(out_a) << 24) | (to_byte(out_r) << 16) | (to_byte(out_g) << 8) | to_byte(out_b)
    }

    fn render_siblings_into(
        nodes: &[TreeNode<'_>],
        width: usize,
        height: usize,
        dst: &mut [u32],
    ) {
        let pixel_count = width * height;
        let mut i = 0usize;
        while i < nodes.len() {
            let base = &nodes[i];
            let base_meta = node_meta(base);
            i += 1;
            if base_meta.clipping_mask {
                continue;
            }
            let mut clipped: Vec<&TreeNode<'_>> = Vec::new();
            while i < nodes.len() && node_meta(&nodes[i]).clipping_mask {
                clipped.push(&nodes[i]);
                i += 1;
            }
            if !base_meta.visible || base_meta.opacity <= 0.0 {
                continue;
            }

            // PassThrough 组（无剪贴子兄弟）直接透传底层画布
            if let TreeNode::Group { layer, children } = base {
                if layer.blend_mode == CanvasLayerBlendMode::PassThrough && clipped.is_empty() {
                    let opacity = (layer.opacity as f64).clamp(0.0, 1.0);
                    if opacity >= 1.0 - 1e-6 {
                        render_siblings_into(children, width, height, dst);
                    } else {
                        let mut scratch = dst.to_vec();
                        render_siblings_into(children, width, height, &mut scratch);
                        for idx in 0..pixel_count {
                            dst[idx] = lerp_premul_argb(dst[idx], scratch[idx], opacity);
                        }
                    }
                    continue;
                }
            }

            let base_pixels = render_node_isolated(base, width, height);
            let base_opacity = (base_meta.opacity as f64).clamp(0.0, 1.0);
            let base_mode = if base_meta.blend_mode == CanvasLayerBlendMode::PassThrough {
                CanvasLayerBlendMode::Normal
            } else {
                base_meta.blend_mode
            };

            if clipped.is_empty() {
                for index in 0..pixel_count {
                    let src = base_pixels[index];
                    let src_a = (src >> 24) & 0xff;
                    if src_a == 0 {
                        continue;
                    }
                    let eff_a = (src_a as f64 * base_opacity).round().clamp(0.0, 255.0) as u32;
                    if eff_a == 0 {
                        continue;
                    }
                    let eff_color = (eff_a << 24) | (src & 0x00FF_FFFF);
                    dst[index] = blend_argb(dst[index], eff_color, base_mode, index);
                }
            } else {
                let mut prepared_clipped: Vec<(Vec<u32>, f64, CanvasLayerBlendMode)> = Vec::new();
                for cnode in clipped {
                    let cm = node_meta(cnode);
                    if !cm.visible || cm.opacity <= 0.0 {
                        continue;
                    }
                    let cmode = if cm.blend_mode == CanvasLayerBlendMode::PassThrough {
                        CanvasLayerBlendMode::Normal
                    } else {
                        cm.blend_mode
                    };
                    prepared_clipped.push((
                        render_node_isolated(cnode, width, height),
                        (cm.opacity as f64).clamp(0.0, 1.0),
                        cmode,
                    ));
                }
                for index in 0..pixel_count {
                    let base_src = base_pixels[index];
                    let base_a = (base_src >> 24) & 0xff;
                    if base_a == 0 {
                        continue;
                    }
                    let base_eff_a =
                        (base_a as f64 * base_opacity).round().clamp(0.0, 255.0) as u32;
                    if base_eff_a == 0 {
                        continue;
                    }
                    let mut acc_rgb = (
                        ((base_src >> 16) & 0xff) as f64 / 255.0,
                        ((base_src >> 8) & 0xff) as f64 / 255.0,
                        (base_src & 0xff) as f64 / 255.0,
                    );
                    for (cpix, copa, cmode) in &prepared_clipped {
                        let c_src = cpix[index];
                        if (c_src >> 24) & 0xff == 0 {
                            continue;
                        }
                        acc_rgb = blend_atop_rgb(acc_rgb, c_src, *copa, 1.0, *cmode, index);
                    }
                    let group_px = (base_eff_a << 24)
                        | (to_byte(acc_rgb.0) << 16)
                        | (to_byte(acc_rgb.1) << 8)
                        | to_byte(acc_rgb.2);
                    dst[index] = blend_argb(dst[index], group_px, base_mode, index);
                }
            }
        }
    }

    let roots = build_tree(layers, None);
    let mut composite = vec![0u32; pixel_count];
    render_siblings_into(&roots, width, height, &mut composite);
    composite
}

fn composite_flat_layers_argb(width: usize, height: usize, layers: &[CanvasLayerData]) -> Vec<u32> {
    struct PreparedLayer {
        pixels: Vec<u32>,
        opacity: f64,
        blend_mode: CanvasLayerBlendMode,
    }

    struct ClipGroup {
        base: PreparedLayer,
        clipped: Vec<PreparedLayer>,
    }

    // 按自下而上原始顺序划分剪贴组：
    // 若基底层不可见，紧随其后的所有 clipping_mask == true 图层也一并不可见。
    let mut groups: Vec<ClipGroup> = Vec::new();
    let mut i = 0usize;
    while i < layers.len() {
        let base_layer = &layers[i];
        i += 1;
        if base_layer.clipping_mask {
            // 位于所有基底层之前的孤立剪贴层不参与渲染
            continue;
        }
        let mut clipped = Vec::new();
        while i < layers.len() && layers[i].clipping_mask {
            let child = &layers[i];
            i += 1;
            if base_layer.visible && child.visible && child.opacity > 0.0 {
                clipped.push(PreparedLayer {
                    pixels: build_layer_argb(child, width, height),
                    opacity: (child.opacity as f64).clamp(0.0, 1.0),
                    blend_mode: child.blend_mode,
                });
            }
        }
        if !base_layer.visible || base_layer.opacity <= 0.0 {
            continue;
        }
        groups.push(ClipGroup {
            base: PreparedLayer {
                pixels: build_layer_argb(base_layer, width, height),
                opacity: (base_layer.opacity as f64).clamp(0.0, 1.0),
                blend_mode: base_layer.blend_mode,
            },
            clipped,
        });
    }

    let pixel_count = width * height;
    let mut composite = vec![0u32; pixel_count];

    for group in &groups {
        if group.clipped.is_empty() {
            let base = &group.base;
            for index in 0..pixel_count {
                let src = base.pixels[index];
                let src_a = (src >> 24) & 0xff;
                if src_a == 0 {
                    continue;
                }
                let effective_a = (src_a as f64 * base.opacity).round().clamp(0.0, 255.0) as u32;
                if effective_a == 0 {
                    continue;
                }
                let effective_color = (effective_a << 24) | (src & 0x00FF_FFFF);
                composite[index] =
                    blend_argb(composite[index], effective_color, base.blend_mode, index);
            }
        } else {
            let base = &group.base;
            for index in 0..pixel_count {
                let base_src = base.pixels[index];
                let base_a = (base_src >> 24) & 0xff;
                if base_a == 0 {
                    continue;
                }
                let base_eff_a = (base_a as f64 * base.opacity).round().clamp(0.0, 255.0) as u32;
                if base_eff_a == 0 {
                    continue;
                }

                // 剪贴组内部：以 base 直通色为底，所有被剪贴层按 Source-Atop 依次混合，
                // 最终输出 Alpha 严格锁定为 base 的有效 Alpha，不外泄也不二次膨胀。
                let mut acc_rgb = (
                    ((base_src >> 16) & 0xff) as f64 / 255.0,
                    ((base_src >> 8) & 0xff) as f64 / 255.0,
                    (base_src & 0xff) as f64 / 255.0,
                );
                for child in &group.clipped {
                    let c_src = child.pixels[index];
                    if (c_src >> 24) & 0xff == 0 {
                        continue;
                    }
                    acc_rgb =
                        blend_atop_rgb(acc_rgb, c_src, child.opacity, 1.0, child.blend_mode, index);
                }
                let group_px = (base_eff_a << 24)
                    | (to_byte(acc_rgb.0) << 16)
                    | (to_byte(acc_rgb.1) << 8)
                    | to_byte(acc_rgb.2);
                composite[index] = blend_argb(composite[index], group_px, base.blend_mode, index);
            }
        }
    }

    composite
}

/// ARGB (`u32`) 缓冲转换为 RGBA8888 字节数组。
pub fn argb_to_rgba(argb: &[u32]) -> Vec<u8> {
    let mut rgba = vec![0u8; argb.len() * 4];
    for (i, &pixel) in argb.iter().enumerate() {
        let offset = i * 4;
        rgba[offset] = ((pixel >> 16) & 0xff) as u8;
        rgba[offset + 1] = ((pixel >> 8) & 0xff) as u8;
        rgba[offset + 2] = (pixel & 0xff) as u8;
        rgba[offset + 3] = ((pixel >> 24) & 0xff) as u8;
    }
    rgba
}

/// RGBA8888 字节数组转换为 ARGB (`u32`) 缓冲。
pub fn rgba_to_argb(rgba: &[u8]) -> Vec<u32> {
    rgba.chunks_exact(4)
        .map(|px| {
            ((px[3] as u32) << 24) | ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32)
        })
        .collect()
}

/// 将预乘 Alpha 的 RGBA 缓冲原地转换为直通（Straight）RGBA。
pub fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editable_argb_preserves_every_channel_of_the_rgba_layer() {
        let mut layer = CanvasLayerData::new("source", "source");
        layer.bitmap = Some(vec![9, 17, 85, 0, 200, 19, 40, 120]);
        layer.bitmap_width = Some(2);
        layer.bitmap_height = Some(1);
        layer.bitmap_left = Some(1);
        layer.bitmap_top = Some(1);
        assert_eq!(
            argb_to_rgba(&build_layer_argb(&layer, 4, 3)),
            build_layer_rgba(&layer, 4, 3)
        );
    }

    #[test]
    fn backdrop_alpha_compositing_multiply_over_semitransparent() {
        // dst = 50% red (a=128, r=255, g=0, b=0), src = 50% blue (a=128, r=0, g=0, b=255)
        // Multiply(red, blue) = (0, 0, 0).
        // Cs' = (1 - da)*src + da*B = 0.5*(0,0,1) + 0.5*(0,0,0) = (0, 0, 0.5)
        // out_a = 0.5 + 0.5*0.5 = 0.75 (~192)
        // out_r = (0 + 1*0.5*0.5)/0.75 = 1/3 (~85)
        // out_b = (0.5*0.5 + 0)/0.75 = 1/3 (~85)
        let dst = 0x80FF_0000u32;
        let src = 0x8000_00FFu32;
        let out = blend_argb(dst, src, CanvasLayerBlendMode::Multiply, 0);
        let a = (out >> 24) & 0xff;
        let r = (out >> 16) & 0xff;
        let g = (out >> 8) & 0xff;
        let b = out & 0xff;
        assert!((a as i32 - 192).abs() <= 1, "a={a}");
        assert!((r as i32 - 85).abs() <= 2, "r={r}");
        assert_eq!(g, 0);
        assert!((b as i32 - 85).abs() <= 2, "b={b}");
    }

    #[test]
    fn color_dodge_and_burn_edge_cases() {
        // ColorDodge: cb==0 -> 0 even when cs==1
        assert_eq!(color_dodge(1.0, 0.0), 0.0);
        assert_eq!(color_dodge(1.0, 0.5), 1.0);
        // ColorBurn: cb==1 -> 1 even when cs==0
        assert_eq!(color_burn(0.0, 1.0), 1.0);
        assert_eq!(color_burn(0.0, 0.5), 0.0);
        // Divide: 0/0 -> 0, >0/0 -> 1
        assert_eq!(divide(0.0, 0.0), 0.0);
        assert_eq!(divide(0.5, 0.0), 1.0);
    }

    #[test]
    fn hsy_luminosity_and_color_preserve_rec601_lum() {
        // Pure green (0, 1, 0) has Rec.601 lum = 0.59; pure blue (0, 0, 1) has lum = 0.11.
        // Color(dst=green, src=blue) should keep lum=0.59 with blue hue -> clip_color lifts R,G.
        let (r, g, b) = blend_hsy_modes(0.0, 0.0, 1.0, 0.0, 1.0, 0.0, CanvasLayerBlendMode::Color);
        let l = lum(r, g, b);
        assert!((l - 0.59).abs() < 1e-4, "expected lum 0.59, got {l}");
        assert!(b > r && b > g);
    }

    #[test]
    fn clipping_mask_preserves_base_alpha_across_multiple_clipped_layers() {
        let mut base = CanvasLayerData::new("base", "base");
        base.bitmap = Some(vec![255, 0, 0, 128]); // 50% red
        base.bitmap_width = Some(1);
        base.bitmap_height = Some(1);
        base.bitmap_left = Some(0);
        base.bitmap_top = Some(0);

        let mut clip1 = CanvasLayerData::new("clip1", "clip1");
        clip1.clipping_mask = true;
        clip1.bitmap = Some(vec![0, 255, 0, 128]); // 50% green
        clip1.bitmap_width = Some(1);
        clip1.bitmap_height = Some(1);
        clip1.bitmap_left = Some(0);
        clip1.bitmap_top = Some(0);

        let mut clip2 = CanvasLayerData::new("clip2", "clip2");
        clip2.clipping_mask = true;
        clip2.bitmap = Some(vec![0, 0, 255, 255]); // 100% blue
        clip2.bitmap_width = Some(1);
        clip2.bitmap_height = Some(1);
        clip2.bitmap_left = Some(0);
        clip2.bitmap_top = Some(0);

        let out = composite_layers_argb(1, 1, &[base, clip1, clip2]);
        let px = out[0];
        let a = (px >> 24) & 0xff;
        let r = (px >> 16) & 0xff;
        let g = (px >> 8) & 0xff;
        let b = px & 0xff;
        // Alpha must strictly stay 128 (never inflated to 192/255), color is 100% blue.
        assert_eq!(a, 128);
        assert_eq!((r, g, b), (0, 0, 255));
    }

    #[test]
    fn hard_mix_boundary_ties_match_photoshop() {
        // When s + d == 1.0, Photoshop returns 1.0 iff d > 0.5
        assert_eq!(hard_mix(1.0, 0.0), 0.0);
        assert_eq!(hard_mix(0.0, 1.0), 1.0);
        assert_eq!(hard_mix(0.5, 0.5), 0.0);
        assert_eq!(hard_mix(0.4, 0.6), 1.0);
        assert_eq!(hard_mix(0.6, 0.4), 0.0);
        assert_eq!(hard_mix(0.6, 0.5), 1.0);
        assert_eq!(hard_mix(0.4, 0.5), 0.0);
    }
}
