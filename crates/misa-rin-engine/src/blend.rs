//! 笔刷级 27 种混合模式与 Alpha Lock 像素合成内核（遵循 W3C Compositing / Photoshop 规范）。
//!
//! 序号 `0..=26` 与 `misa-rin-formats::rin::CanvasLayerBlendMode` 保持严格 1:1 一致，
//! 色彩合成公式与 `misa-rin-formats::blend` 完全对齐。

const EPSILON: f64 = 1e-7;

/// 27 种笔刷混合模式（与 `CanvasLayerBlendMode` 序号 `0..=26` 严格 1:1 对应）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum BrushBlendMode {
    #[default]
    Normal = 0,
    Multiply = 1,
    Dissolve = 2,
    Darken = 3,
    ColorBurn = 4,
    LinearBurn = 5,
    DarkerColor = 6,
    Lighten = 7,
    Screen = 8,
    ColorDodge = 9,
    LinearDodge = 10,
    LighterColor = 11,
    Overlay = 12,
    SoftLight = 13,
    HardLight = 14,
    VividLight = 15,
    LinearLight = 16,
    PinLight = 17,
    HardMix = 18,
    Difference = 19,
    Exclusion = 20,
    Subtract = 21,
    Divide = 22,
    Hue = 23,
    Saturation = 24,
    Color = 25,
    Luminosity = 26,
}

impl BrushBlendMode {
    pub const ALL: [Self; 27] = [
        Self::Normal,
        Self::Multiply,
        Self::Dissolve,
        Self::Darken,
        Self::ColorBurn,
        Self::LinearBurn,
        Self::DarkerColor,
        Self::Lighten,
        Self::Screen,
        Self::ColorDodge,
        Self::LinearDodge,
        Self::LighterColor,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::VividLight,
        Self::LinearLight,
        Self::PinLight,
        Self::HardMix,
        Self::Difference,
        Self::Exclusion,
        Self::Subtract,
        Self::Divide,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    #[inline]
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Normal,
            1 => Self::Multiply,
            2 => Self::Dissolve,
            3 => Self::Darken,
            4 => Self::ColorBurn,
            5 => Self::LinearBurn,
            6 => Self::DarkerColor,
            7 => Self::Lighten,
            8 => Self::Screen,
            9 => Self::ColorDodge,
            10 => Self::LinearDodge,
            11 => Self::LighterColor,
            12 => Self::Overlay,
            13 => Self::SoftLight,
            14 => Self::HardLight,
            15 => Self::VividLight,
            16 => Self::LinearLight,
            17 => Self::PinLight,
            18 => Self::HardMix,
            19 => Self::Difference,
            20 => Self::Exclusion,
            21 => Self::Subtract,
            22 => Self::Divide,
            23 => Self::Hue,
            24 => Self::Saturation,
            25 => Self::Color,
            26 => Self::Luminosity,
            _ => Self::Normal,
        }
    }

    #[inline]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

#[inline(always)]
fn div_255_round(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

#[inline(always)]
fn clamp01(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

#[inline(always)]
fn to_byte(value: f64) -> u32 {
    (clamp01(value) * 255.0).round().clamp(0.0, 255.0) as u32
}

/// 高性能单像素直通 ARGB (`0xAARRGGBB`) 笔刷混合函数。
///
/// - `dst`: 目标像素 (`0xAARRGGBB`)
/// - `src_rgb`: 笔刷源颜色（仅使用低 24 位 RGB，透明通道由 `alpha_0_1` 控制）
/// - `alpha_0_1`: 当前像素有效笔刷不透明度 `[0.0, 1.0]`
/// - `mode`: 混合模式序号 `0..=26`（对应 `BrushBlendMode`）
/// - `pixel_index`: 像素线性索引（用于 `Dissolve` 确定性抖动）
/// - `alpha_lock`: 开启时保护目标像素透明度（`dst_a == 0` 直接返回 `dst`，否则仅混合 RGB 且输出 Alpha 严格保持不变）
#[inline]
pub fn blend_brush_pixel(
    dst: u32,
    src_rgb: u32,
    alpha_0_1: f32,
    mode: u8,
    pixel_index: usize,
    alpha_lock: bool,
) -> u32 {
    if !alpha_0_1.is_finite() || alpha_0_1 <= 0.0 {
        return dst;
    }
    let sa_f32 = alpha_0_1.clamp(0.0, 1.0);
    let rgb = src_rgb & 0x00FF_FFFF;

    // 极速路径：Normal (0) 且无 Alpha Lock
    if mode == 0 && !alpha_lock {
        let sa = (sa_f32 * 255.0 + 0.5) as u32;
        if sa == 0 {
            return dst;
        }
        let sr = (rgb >> 16) & 0xff;
        let sg = (rgb >> 8) & 0xff;
        let sb = rgb & 0xff;
        let da = (dst >> 24) & 0xff;
        if sa >= 255 || da == 0 {
            return (sa.min(255) << 24) | rgb;
        }
        let inv_sa = 255 - sa;
        if da == 255 {
            let dr = (dst >> 16) & 0xff;
            let dg = (dst >> 8) & 0xff;
            let db = dst & 0xff;
            let r = div_255_round(sr * sa + dr * inv_sa);
            let g = div_255_round(sg * sa + dg * inv_sa);
            let b = div_255_round(sb * sa + db * inv_sa);
            return 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
        let da_eff = div_255_round(da * inv_sa);
        let out_a = sa + da_eff;
        if out_a == 0 {
            return 0;
        }
        let dr = (dst >> 16) & 0xff;
        let dg = (dst >> 8) & 0xff;
        let db = dst & 0xff;
        let half = out_a >> 1;
        let r = ((sr * sa + dr * da_eff + half) / out_a).min(255);
        let g = ((sg * sa + dg * da_eff + half) / out_a).min(255);
        let b = ((sb * sa + db * da_eff + half) / out_a).min(255);
        return (out_a.min(255) << 24) | (r << 16) | (g << 8) | b;
    }

    let blend_mode = BrushBlendMode::from_u8(mode);

    if alpha_lock {
        let dst_a = (dst >> 24) & 0xff;
        if dst_a == 0 {
            return dst;
        }
        if blend_mode == BrushBlendMode::Normal {
            let sa = (sa_f32 * 255.0 + 0.5) as u32;
            if sa == 0 {
                return dst;
            }
            if sa >= 255 {
                return (dst_a << 24) | rgb;
            }
            let inv_sa = 255 - sa;
            let sr = (rgb >> 16) & 0xff;
            let sg = (rgb >> 8) & 0xff;
            let sb = rgb & 0xff;
            let dr = (dst >> 16) & 0xff;
            let dg = (dst >> 8) & 0xff;
            let db = dst & 0xff;
            let r = div_255_round(sr * sa + dr * inv_sa);
            let g = div_255_round(sg * sa + dg * inv_sa);
            let b = div_255_round(sb * sa + db * inv_sa);
            return (dst_a << 24) | (r << 16) | (g << 8) | b;
        }

        let sa = sa_f32 as f64;
        if blend_mode == BrushBlendMode::Dissolve {
            let sa_u8 = to_byte(sa);
            if sa_u8 == 0 {
                return dst;
            }
            let eff_src = (sa_u8 << 24) | rgb;
            let noise = pseudo_random(pixel_index, eff_src, dst);
            return if noise <= sa {
                (dst_a << 24) | rgb
            } else {
                dst
            };
        }

        let sr = ((rgb >> 16) & 0xff) as f64 / 255.0;
        let sg = ((rgb >> 8) & 0xff) as f64 / 255.0;
        let sb = (rgb & 0xff) as f64 / 255.0;
        let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
        let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
        let db = (dst & 0xff) as f64 / 255.0;

        let (fr, fg, fb) = blend_rgb_mode(dr, dg, db, sr, sg, sb, blend_mode);
        let rr = dr * (1.0 - sa) + fr * sa;
        let rg = dg * (1.0 - sa) + fg * sa;
        let rb = db * (1.0 - sa) + fb * sa;
        return (dst_a << 24) | (to_byte(rr) << 16) | (to_byte(rg) << 8) | to_byte(rb);
    }

    // 非 Normal 且非 Alpha Lock：标准 W3C / Photoshop 合成
    let sa = sa_f32 as f64;
    let sa_u8 = to_byte(sa);
    if sa_u8 == 0 {
        return dst;
    }

    if blend_mode == BrushBlendMode::Dissolve {
        let eff_src = (sa_u8 << 24) | rgb;
        let noise = pseudo_random(pixel_index, eff_src, dst);
        let threshold = sa_u8 as f64 / 255.0;
        return if noise > threshold {
            dst
        } else {
            0xFF00_0000 | rgb
        };
    }

    let dst_a = (dst >> 24) & 0xff;
    if dst_a == 0 {
        return (sa_u8 << 24) | rgb;
    }

    let da = dst_a as f64 / 255.0;
    let sr = ((rgb >> 16) & 0xff) as f64 / 255.0;
    let sg = ((rgb >> 8) & 0xff) as f64 / 255.0;
    let sb = (rgb & 0xff) as f64 / 255.0;
    let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
    let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
    let db = (dst & 0xff) as f64 / 255.0;

    let (fr, fg, fb) = blend_rgb_mode(dr, dg, db, sr, sg, sb, blend_mode);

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

/// 单像素橡皮擦合成函数；当 `alpha_lock == true` 时原样返回 `dst` 不改变透明度。
#[inline]
pub fn blend_erase_pixel(dst: u32, alpha_0_1: f32, alpha_lock: bool) -> u32 {
    if alpha_lock || !alpha_0_1.is_finite() || alpha_0_1 <= 0.0 {
        return dst;
    }
    let da = (dst >> 24) & 0xff;
    if da == 0 {
        return dst;
    }
    let ea = (alpha_0_1.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    if ea == 0 {
        return dst;
    }
    if ea >= 255 {
        return 0;
    }
    let out_a = div_255_round(da * (255 - ea));
    if out_a == 0 {
        return 0;
    }
    (out_a << 24) | (dst & 0x00FF_FFFF)
}

/// 纯 RGB 混合函数 `B(Cb, Cs)`（`d` 为底图 `Cb`，`s` 为源图 `Cs`）。
#[inline]
pub(crate) fn blend_rgb_mode(
    dr: f64,
    dg: f64,
    db: f64,
    sr: f64,
    sg: f64,
    sb: f64,
    mode: BrushBlendMode,
) -> (f64, f64, f64) {
    match mode {
        BrushBlendMode::Normal | BrushBlendMode::Dissolve => (sr, sg, sb),
        BrushBlendMode::Darken => (sr.min(dr), sg.min(dg), sb.min(db)),
        BrushBlendMode::Multiply => (sr * dr, sg * dg, sb * db),
        BrushBlendMode::ColorBurn => (color_burn(sr, dr), color_burn(sg, dg), color_burn(sb, db)),
        BrushBlendMode::LinearBurn => (
            clamp01(dr + sr - 1.0),
            clamp01(dg + sg - 1.0),
            clamp01(db + sb - 1.0),
        ),
        BrushBlendMode::DarkerColor => {
            if lum(sr, sg, sb) < lum(dr, dg, db) {
                (sr, sg, sb)
            } else {
                (dr, dg, db)
            }
        }
        BrushBlendMode::Lighten => (sr.max(dr), sg.max(dg), sb.max(db)),
        BrushBlendMode::Screen => (
            1.0 - (1.0 - sr) * (1.0 - dr),
            1.0 - (1.0 - sg) * (1.0 - dg),
            1.0 - (1.0 - sb) * (1.0 - db),
        ),
        BrushBlendMode::ColorDodge => (
            color_dodge(sr, dr),
            color_dodge(sg, dg),
            color_dodge(sb, db),
        ),
        BrushBlendMode::LinearDodge => (clamp01(dr + sr), clamp01(dg + sg), clamp01(db + sb)),
        BrushBlendMode::LighterColor => {
            if lum(sr, sg, sb) > lum(dr, dg, db) {
                (sr, sg, sb)
            } else {
                (dr, dg, db)
            }
        }
        BrushBlendMode::Overlay => (overlay(sr, dr), overlay(sg, dg), overlay(sb, db)),
        BrushBlendMode::SoftLight => (soft_light(sr, dr), soft_light(sg, dg), soft_light(sb, db)),
        BrushBlendMode::HardLight => (hard_light(sr, dr), hard_light(sg, dg), hard_light(sb, db)),
        BrushBlendMode::VividLight => (
            vivid_light(sr, dr),
            vivid_light(sg, dg),
            vivid_light(sb, db),
        ),
        BrushBlendMode::LinearLight => (
            clamp01(dr + 2.0 * sr - 1.0),
            clamp01(dg + 2.0 * sg - 1.0),
            clamp01(db + 2.0 * sb - 1.0),
        ),
        BrushBlendMode::PinLight => (pin_light(sr, dr), pin_light(sg, dg), pin_light(sb, db)),
        BrushBlendMode::HardMix => (hard_mix(sr, dr), hard_mix(sg, dg), hard_mix(sb, db)),
        BrushBlendMode::Difference => ((dr - sr).abs(), (dg - sg).abs(), (db - sb).abs()),
        BrushBlendMode::Exclusion => (
            dr + sr - 2.0 * dr * sr,
            dg + sg - 2.0 * dg * sg,
            db + sb - 2.0 * db * sb,
        ),
        BrushBlendMode::Subtract => ((dr - sr).max(0.0), (dg - sg).max(0.0), (db - sb).max(0.0)),
        BrushBlendMode::Divide => (divide(dr, sr), divide(dg, sg), divide(db, sb)),
        BrushBlendMode::Hue
        | BrushBlendMode::Saturation
        | BrushBlendMode::Color
        | BrushBlendMode::Luminosity => blend_hsy_modes(sr, sg, sb, dr, dg, db, mode),
    }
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
    mode: BrushBlendMode,
) -> (f64, f64, f64) {
    match mode {
        BrushBlendMode::Hue => {
            let (r, g, b) = set_sat(sr, sg, sb, sat(dr, dg, db));
            set_lum(r, g, b, lum(dr, dg, db))
        }
        BrushBlendMode::Saturation => {
            let (r, g, b) = set_sat(dr, dg, db, sat(sr, sg, sb));
            set_lum(r, g, b, lum(dr, dg, db))
        }
        BrushBlendMode::Color => set_lum(sr, sg, sb, lum(dr, dg, db)),
        BrushBlendMode::Luminosity => set_lum(dr, dg, db, lum(sr, sg, sb)),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(a: u8, r: u8, g: u8, b: u8) -> u32 {
        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    fn ch(argb: u32) -> (u8, u8, u8, u8) {
        (
            ((argb >> 24) & 0xff) as u8,
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
        )
    }

    #[test]
    fn test_blend_mode_enum_roundtrip_all_27() {
        assert_eq!(BrushBlendMode::ALL.len(), 27);
        for (idx, &mode) in BrushBlendMode::ALL.iter().enumerate() {
            assert_eq!(mode.as_u8(), idx as u8);
            assert_eq!(BrushBlendMode::from_u8(idx as u8), mode);
        }
        assert_eq!(BrushBlendMode::from_u8(99), BrushBlendMode::Normal);
    }

    #[test]
    fn test_all_27_blend_modes_semantics_and_bounds() {
        let dst = rgba(255, 180, 120, 60);
        let src = rgba(255, 100, 200, 150);

        // Normal full alpha replaces dst
        assert_eq!(blend_brush_pixel(dst, src, 1.0, 0, 0, false), src);
        // Normal zero alpha leaves dst
        assert_eq!(blend_brush_pixel(dst, src, 0.0, 0, 0, false), dst);

        // Multiply: (180*100/255, 120*200/255, 60*150/255) = (71, 94, 35)
        let mul = ch(blend_brush_pixel(
            dst,
            src,
            1.0,
            BrushBlendMode::Multiply.as_u8(),
            0,
            false,
        ));
        assert_eq!(mul.0, 255);
        assert!((mul.1 as i32 - 71).abs() <= 1);
        assert!((mul.2 as i32 - 94).abs() <= 1);
        assert!((mul.3 as i32 - 35).abs() <= 1);

        // Darken: min per channel -> (100, 120, 60)
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::Darken.as_u8(), 0, false),
            rgba(255, 100, 120, 60)
        );

        // Lighten: max per channel -> (180, 200, 150)
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::Lighten.as_u8(), 0, false),
            rgba(255, 180, 200, 150)
        );

        // Screen: 1 - (1-d)*(1-s)
        let scr = ch(blend_brush_pixel(
            dst,
            src,
            1.0,
            BrushBlendMode::Screen.as_u8(),
            0,
            false,
        ));
        assert!(scr.1 > 180 && scr.2 > 200 && scr.3 > 150);

        // LinearDodge (Add): clamped sum -> (255, 255, 210)
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::LinearDodge.as_u8(), 0, false),
            rgba(255, 255, 255, 210)
        );

        // LinearBurn: clamp(d + s - 255) -> (25, 65, 0)
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::LinearBurn.as_u8(), 0, false),
            rgba(255, 25, 65, 0)
        );

        // DarkerColor & LighterColor: lum(dst) = 0.3*180 + 0.59*120 + 0.11*60 = 131.4,
        // lum(src) = 0.3*100 + 0.59*200 + 0.11*150 = 164.5 => src is lighter
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::DarkerColor.as_u8(), 0, false),
            dst
        );
        assert_eq!(
            blend_brush_pixel(
                dst,
                src,
                1.0,
                BrushBlendMode::LighterColor.as_u8(),
                0,
                false
            ),
            src
        );

        // Difference: |d - s| = (80, 80, 90)
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::Difference.as_u8(), 0, false),
            rgba(255, 80, 80, 90)
        );

        // Subtract: max(0, d - s) = (80, 0, 0)
        assert_eq!(
            blend_brush_pixel(dst, src, 1.0, BrushBlendMode::Subtract.as_u8(), 0, false),
            rgba(255, 80, 0, 0)
        );

        // HardMix: each channel is 0 or 255
        let hm = ch(blend_brush_pixel(
            dst,
            src,
            1.0,
            BrushBlendMode::HardMix.as_u8(),
            0,
            false,
        ));
        assert!(hm.1 == 0 || hm.1 == 255);
        assert!(hm.2 == 0 || hm.2 == 255);
        assert!(hm.3 == 0 || hm.3 == 255);

        // Dissolve at 50% alpha produces mix of dst and opaque src across indices
        let mut hits = 0usize;
        for idx in 0..200 {
            let out =
                blend_brush_pixel(dst, src, 0.5, BrushBlendMode::Dissolve.as_u8(), idx, false);
            assert!(out == dst || out == src);
            if out == src {
                hits += 1;
            }
        }
        assert!(
            hits > 50 && hits < 150,
            "dissolve distribution skewed: {hits}/200"
        );

        // All 27 modes run cleanly for both opaque & semi-transparent dst and src
        let semi_dst = rgba(128, 180, 120, 60);
        for mode in 0..=26u8 {
            let o1 = blend_brush_pixel(dst, src, 0.5, mode, 42, false);
            assert_eq!(ch(o1).0, 255);
            let o2 = blend_brush_pixel(semi_dst, src, 0.5, mode, 42, false);
            assert!(ch(o2).0 >= 128);
            // Transparent dst becomes src with effective alpha (or 0/255 for Dissolve)
            let o3 = blend_brush_pixel(0, src, 0.5, mode, 42, false);
            if mode == BrushBlendMode::Dissolve.as_u8() {
                assert!(o3 == 0 || o3 == src);
            } else {
                assert_eq!(o3 & 0x00FF_FFFF, src & 0x00FF_FFFF);
                assert!((ch(o3).0 as i32 - 128).abs() <= 1);
            }
        }
    }

    #[test]
    fn test_alpha_lock_preserves_transparent_and_semi_opaque_alpha_all_modes() {
        let src = rgba(255, 240, 80, 40);
        let semi_dst = rgba(137, 60, 120, 200);
        let opaque_dst = rgba(255, 60, 120, 200);

        for mode in 0..=26u8 {
            // Transparent dst MUST remain untouched (0x00000000)
            assert_eq!(
                blend_brush_pixel(0, src, 1.0, mode, 7, true),
                0,
                "alpha_lock leaked into transparent pixel on mode {mode}"
            );
            assert_eq!(
                blend_brush_pixel(0x0012_3456, src, 0.8, mode, 7, true),
                0x0012_3456,
                "alpha_lock modified alpha=0 pixel on mode {mode}"
            );

            // Semi-transparent dst MUST keep alpha == 137 strictly
            let out_semi = blend_brush_pixel(semi_dst, src, 0.75, mode, 7, true);
            assert_eq!(
                (out_semi >> 24) & 0xff,
                137,
                "alpha_lock altered semi-transparent alpha on mode {mode}"
            );

            // Opaque dst MUST keep alpha == 255 strictly
            let out_opaque = blend_brush_pixel(opaque_dst, src, 0.75, mode, 7, true);
            assert_eq!(
                (out_opaque >> 24) & 0xff,
                255,
                "alpha_lock altered opaque alpha on mode {mode}"
            );
        }

        // Verify RGB actually updated on semi-transparent dst under Normal + Alpha Lock
        let locked_normal = blend_brush_pixel(semi_dst, src, 1.0, 0, 0, true);
        assert_eq!(locked_normal, rgba(137, 240, 80, 40));
    }

    #[test]
    fn test_blend_erase_pixel_and_alpha_lock() {
        let px = rgba(200, 100, 150, 220);
        // Alpha lock blocks erasing completely
        assert_eq!(blend_erase_pixel(px, 1.0, true), px);
        assert_eq!(blend_erase_pixel(px, 0.5, true), px);

        // Without alpha lock, 100% erase clears pixel
        assert_eq!(blend_erase_pixel(px, 1.0, false), 0);
        // 50% erase halves alpha and preserves RGB
        let half = blend_erase_pixel(px, 0.5, false);
        assert!((ch(half).0 as i32 - 100).abs() <= 1);
        assert_eq!(half & 0x00FF_FFFF, px & 0x00FF_FFFF);
        // Transparent pixel stays transparent
        assert_eq!(blend_erase_pixel(0, 0.5, false), 0);
    }
}
