// ============================================================================
// 6. Masked Brush / Pattern Texture Modes & RGB↔HSV Color Jitter
// ============================================================================

/// 双笔尖遮罩（Masked Brush）合成模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum MaskedBrushBlendMode {
    #[default]
    Multiply = 0,
    Subtract = 1,
    Darken = 2,
    AlphaDarken = 3,
}

impl MaskedBrushBlendMode {
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Subtract,
            2 => Self::Darken,
            3 => Self::AlphaDarken,
            _ => Self::Multiply,
        }
    }

    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// 纸张/图案纹理（Pattern Texture）调制模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum PatternTextureMode {
    #[default]
    Multiply = 0,
    Subtract = 1,
    Cutoff = 2,
}

impl PatternTextureMode {
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Subtract,
            2 => Self::Cutoff,
            _ => Self::Multiply,
        }
    }

    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// 将归一化 RGB (`0.0..=1.0`) 转换为 HSV（`H` in `0.0..360.0`, `S/V` in `0.0..=1.0`）。
#[inline]
pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let r = if r.is_finite() {
        r.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let g = if g.is_finite() {
        g.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let b = if b.is_finite() {
        b.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let v = max;
    let s = if max > 1e-6 { delta / max } else { 0.0 };
    let mut h = if delta <= 1e-6 {
        0.0
    } else if r >= g && r >= b {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if g >= r && g >= b {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    h = h.rem_euclid(360.0);
    if h >= 360.0 || !h.is_finite() {
        h = 0.0;
    }
    (h, s.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
}

/// 将 HSV（`H` 环绕 `0.0..360.0`, `S/V` in `0.0..=1.0`）转换为 RGB (`0.0..=1.0`)。
#[inline]
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = if h.is_finite() {
        let wrapped = h.rem_euclid(360.0);
        if wrapped >= 360.0 {
            0.0
        } else {
            wrapped
        }
    } else {
        0.0
    };
    let s = if s.is_finite() {
        s.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };

    if s <= 1e-6 {
        return (v, v, v);
    }

    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let m = v - c;

    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

/// 对 ARGB (`0xAARRGGBB`) 颜色施加 HSV 色彩抖动（保持 Alpha 不变）。
#[inline]
pub fn apply_hsv_jitter(
    color_argb: u32,
    hue_delta_deg: f32,
    sat_delta: f32,
    val_delta: f32,
) -> u32 {
    let dh = if hue_delta_deg.is_finite() {
        hue_delta_deg
    } else {
        0.0
    };
    let ds = if sat_delta.is_finite() {
        sat_delta
    } else {
        0.0
    };
    let dv = if val_delta.is_finite() {
        val_delta
    } else {
        0.0
    };
    if dh.abs() <= 1e-6 && ds.abs() <= 1e-6 && dv.abs() <= 1e-6 {
        return color_argb;
    }

    let a = color_argb & 0xFF00_0000;
    let r = ((color_argb >> 16) & 0xff) as f32 / 255.0;
    let g = ((color_argb >> 8) & 0xff) as f32 / 255.0;
    let b = (color_argb & 0xff) as f32 / 255.0;

    let (h, s, v) = rgb_to_hsv(r, g, b);
    let nh = (h + dh).rem_euclid(360.0);
    let ns = (s + ds).clamp(0.0, 1.0);
    let nv = (v + dv).clamp(0.0, 1.0);

    let (nr, ng, nb) = hsv_to_rgb(nh, ns, nv);
    let rb = (nr * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let gb = (ng * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    let bb = (nb * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u32;
    a | (rb << 16) | (gb << 8) | bb
}

