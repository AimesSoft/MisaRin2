#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::blend::blend_brush_pixel;

use super::primitives::*;
use super::segment_sampling::{brush_random_rotation_radians, brush_scatter_offset};

use crate::brush_math::{EllipticalTipMask, MaskedBrushBlendMode, PatternTextureMode};

/// 双笔尖动态遮罩（Masked Brush）次笔尖参数。
#[derive(Clone, Copy, Debug)]
pub struct MaskedBrushTip<'a> {
    pub shape: u32,
    pub custom_mask: Option<(u32, u32, &'a [u8])>,
    pub size_scale: f32,
    pub hardness: f32,
    pub ratio: f32,
    pub rotation_rad: f32,
    pub rotation_jitter: f32,
    pub scatter: f32,
    pub blend_mode: u32, // 0=Multiply, 1=Subtract, 2=Darken, 3=AlphaDarken
    pub opacity: f32,
}

/// 纸张/图案纹理（Pattern Texture）参数。
#[derive(Clone, Copy, Debug)]
pub struct PatternTexture<'a> {
    pub width: u32,
    pub height: u32,
    pub gray: &'a [u8], // 长度 width * height, 0..=255
    pub scale: f32,
    pub strength: f32,
    pub mode: u32, // 0=Multiply, 1=Subtract, 2=Cutoff
    pub invert: bool,
    pub offset_x: f32,
    pub offset_y: f32,
}

/// 笔刷扩展渲染参数（混合模式、Alpha Lock、Masked Brush、Pattern 纸张纹理、RGBA 彩色笔尖与 `.gih` 多帧笔尖）。
#[derive(Clone, Copy, Debug, Default)]
pub struct BrushRenderExtras<'a> {
    pub blend_mode: u8, // 0..=26
    pub alpha_lock: bool,
    pub masked_brush: Option<MaskedBrushTip<'a>>,
    pub pattern: Option<PatternTexture<'a>>,
    pub rgba_tip: Option<(u32, u32, &'a [u32])>, // 直通 ARGB8888 彩色笔尖 (w, h, pixels)
    pub extra_masks: Option<&'a [(u32, u32, &'a [u8])]>, // .gih 多帧双通道遮罩切片（若非空且 len > 1，则按 frame_selection_mode 选帧）
    pub frame_selection_mode: u32, // 0=Constant, 1=Incremental, 2=Random, 3=Angular, 4=Pressure, 5=Tilt
}

/// Color Smudge 厚涂混色参数。
#[derive(Clone, Copy, Debug)]
pub struct SmudgeBrushParams {
    pub smudge_rate: f32, // 0.0..=1.0，混色/拖色强度
    pub color_rate: f32,  // 0.0..=1.0，前景色颜料占比
    pub dulling: bool,    // false=Smearing(沿笔迹拖色), true=Dulling(取均值保持笔尖轮廓柔和混色)
    pub overlay: bool,    // true=若提供 overlay_backdrop 则从全层合成画面采色
}

impl Default for SmudgeBrushParams {
    fn default() -> Self {
        Self {
            smudge_rate: 0.5,
            color_rate: 0.0,
            dulling: false,
            overlay: false,
        }
    }
}

/// 单笔触内持续携带的 Color Smudge 蘸色状态（跨多批次 `dabs` 延续拖色/混色）。
#[derive(Clone, Debug, Default)]
pub struct SmudgeStrokeState {
    pub width: u32,
    pub height: u32,
    pub buffer: Vec<u32>, // 上一枚 dab 采样并携带的局部像素块（Smearing）
    pub dull_color: u32,  // 上一枚 dab 的平均蘸取色（Dulling）
    pub initialized: bool,
}

#[inline]
pub(super) fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[inline]
pub(super) fn select_gih_frame_index(
    dab_idx: usize,
    dab: &BrushDab,
    frame_count: usize,
    mode: u32,
) -> usize {
    if frame_count <= 1 {
        return 0;
    }
    match mode {
        0 => 0,                                                         // Constant
        1 => dab_idx % frame_count,                                     // Incremental
        2 => (hash_u32(dab.seed ^ 0xA5A5_1234) as usize) % frame_count, // Random
        3 => {
            // Angular: map atan2(rot_sin, rot_cos) -> [0..frame_count)
            let angle = dab.rot_sin.atan2(dab.rot_cos);
            if !angle.is_finite() {
                0
            } else {
                let norm = angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                ((norm * frame_count as f32).floor() as usize).min(frame_count - 1)
            }
        }
        4 => {
            // Pressure: normalized from dab.opacity
            let t = clamp01(dab.opacity);
            ((t * (frame_count - 1) as f32).round() as usize).min(frame_count - 1)
        }
        5 => {
            // Tilt: normalized from dab.flow
            let t = clamp01(dab.flow);
            ((t * (frame_count - 1) as f32).round() as usize).min(frame_count - 1)
        }
        _ => dab_idx % frame_count,
    }
}

#[derive(Clone, Copy)]
pub(super) struct RgbaTipView<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pixels: &'a [u32],
}

impl<'a> RgbaTipView<'a> {
    pub(super) fn from_tuple(width: u32, height: u32, pixels: &'a [u32]) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let expected = (width as usize).checked_mul(height as usize)?;
        if pixels.len() < expected {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels: &pixels[..expected],
        })
    }

    /// Premultiplied bilinear sampling in brush space; returns `(0xFFRRGGBB, coverage_0_1)`.
    #[inline]
    pub(super) fn sample(&self, rel_x: f32, rel_y: f32, radius: f32) -> (u32, f32) {
        if radius <= EPS || self.width == 0 || self.height == 0 {
            return (0, 0.0);
        }
        let tip_w = self.width as f32;
        let tip_h = self.height as f32;
        let max_dim = tip_w.max(tip_h).max(1.0);
        let half_w = radius * (tip_w / max_dim);
        let half_h = radius * (tip_h / max_dim);
        if half_w <= EPS || half_h <= EPS {
            return (0, 0.0);
        }
        let u = rel_x / half_w * 0.5 + 0.5;
        let v = rel_y / half_h * 0.5 + 0.5;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return (0, 0.0);
        }
        let fx = u * (self.width - 1) as f32;
        let fy = v * (self.height - 1) as f32;
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.width as usize - 1);
        let y1 = (y0 + 1).min(self.height as usize - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;

        let stride = self.width as usize;
        let p00 = self.pixels[y0 * stride + x0];
        let p10 = self.pixels[y0 * stride + x1];
        let p01 = self.pixels[y1 * stride + x0];
        let p11 = self.pixels[y1 * stride + x1];

        let inv255 = 1.0f32 / 255.0;
        let a00 = ((p00 >> 24) & 0xff) as f32 * inv255;
        let a10 = ((p10 >> 24) & 0xff) as f32 * inv255;
        let a01 = ((p01 >> 24) & 0xff) as f32 * inv255;
        let a11 = ((p11 >> 24) & 0xff) as f32 * inv255;

        let a = (a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11).clamp(0.0, 1.0);
        if a <= EPS {
            return (0, 0.0);
        }

        let r_pre = (((p00 >> 16) & 0xff) as f32) * a00 * w00
            + (((p10 >> 16) & 0xff) as f32) * a10 * w10
            + (((p01 >> 16) & 0xff) as f32) * a01 * w01
            + (((p11 >> 16) & 0xff) as f32) * a11 * w11;
        let g_pre = (((p00 >> 8) & 0xff) as f32) * a00 * w00
            + (((p10 >> 8) & 0xff) as f32) * a10 * w10
            + (((p01 >> 8) & 0xff) as f32) * a01 * w01
            + (((p11 >> 8) & 0xff) as f32) * a11 * w11;
        let b_pre = ((p00 & 0xff) as f32) * a00 * w00
            + ((p10 & 0xff) as f32) * a10 * w10
            + ((p01 & 0xff) as f32) * a01 * w01
            + ((p11 & 0xff) as f32) * a11 * w11;

        let inv_a = 1.0 / a;
        let r = (r_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
        let g = (g_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
        let b = (b_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
        (0xFF00_0000 | (r << 16) | (g << 8) | b, a)
    }
}

/// Premultiplied linear interpolation between two straight ARGB8888 pixels (`t=0` -> `a`, `t=1` -> `b`).
#[inline]
pub(super) fn lerp_argb_premul(a: u32, b: u32, t: f32) -> u32 {
    let t = clamp01(t);
    if t <= EPS {
        return a;
    }
    if t >= 1.0 - EPS {
        return b;
    }
    let inv_t = 1.0 - t;
    let aa = ((a >> 24) & 0xff) as f32 * (1.0 / 255.0);
    let ba = ((b >> 24) & 0xff) as f32 * (1.0 / 255.0);
    let out_a = (aa * inv_t + ba * t).clamp(0.0, 1.0);
    if out_a <= EPS {
        return 0;
    }
    let wa = aa * inv_t;
    let wb = ba * t;
    let inv_out_a = 1.0 / out_a;
    let ar = ((a >> 16) & 0xff) as f32;
    let ag = ((a >> 8) & 0xff) as f32;
    let ab = (a & 0xff) as f32;
    let br = ((b >> 16) & 0xff) as f32;
    let bg = ((b >> 8) & 0xff) as f32;
    let bb = (b & 0xff) as f32;
    let r = ((ar * wa + br * wb) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = ((ag * wa + bg * wb) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let bl = ((ab * wa + bb * wb) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let a_u8 = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    (a_u8 << 24) | (r << 16) | (g << 8) | bl
}

/// Premultiplied bilinear sample from a straight ARGB8888 buffer at continuous pixel coordinates `(fx, fy)`.
#[inline]
pub(super) fn sample_argb_bilinear(
    at: impl Fn(usize, usize) -> u32,
    width: u32,
    height: u32,
    fx: f32,
    fy: f32,
) -> u32 {
    if width == 0 || height == 0 {
        return 0;
    }
    let w = width as usize;
    let h = height as usize;
    let fx = fx.clamp(0.0, (width - 1) as f32);
    let fy = fy.clamp(0.0, (height - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    // Resampling a patch at its own pixel centres visits integer coordinates.
    // Premultiplied interpolation also removes hidden RGB at zero alpha.
    let p00 = at(x0, y0);
    if tx == 0.0 && ty == 0.0 {
        return if p00 >> 24 == 0 { 0 } else { p00 };
    }

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let p10 = at(x1, y0);
    let p01 = at(x0, y1);
    let p11 = at(x1, y1);
    if p00 == p10 && p00 == p01 && p00 == p11 {
        return if p00 >> 24 == 0 { 0 } else { p00 };
    }

    let inv255 = 1.0f32 / 255.0;
    let a00 = ((p00 >> 24) & 0xff) as f32 * inv255;
    let a10 = ((p10 >> 24) & 0xff) as f32 * inv255;
    let a01 = ((p01 >> 24) & 0xff) as f32 * inv255;
    let a11 = ((p11 >> 24) & 0xff) as f32 * inv255;

    let out_a = (a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11).clamp(0.0, 1.0);
    if out_a <= EPS {
        return 0;
    }
    let r_pre = (((p00 >> 16) & 0xff) as f32) * a00 * w00
        + (((p10 >> 16) & 0xff) as f32) * a10 * w10
        + (((p01 >> 16) & 0xff) as f32) * a01 * w01
        + (((p11 >> 16) & 0xff) as f32) * a11 * w11;
    let g_pre = (((p00 >> 8) & 0xff) as f32) * a00 * w00
        + (((p10 >> 8) & 0xff) as f32) * a10 * w10
        + (((p01 >> 8) & 0xff) as f32) * a01 * w01
        + (((p11 >> 8) & 0xff) as f32) * a11 * w11;
    let b_pre = ((p00 & 0xff) as f32) * a00 * w00
        + ((p10 & 0xff) as f32) * a10 * w10
        + ((p01 & 0xff) as f32) * a01 * w01
        + ((p11 & 0xff) as f32) * a11 * w11;
    let inv_a = 1.0 / out_a;
    let r = (r_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = (g_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let b = (b_pre * inv_a + 0.5).clamp(0.0, 255.0) as u32;
    let a_u8 = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    (a_u8 << 24) | (r << 16) | (g << 8) | b
}

#[inline]
pub(super) fn sample_patch_uv(width: u32, height: u32, buf: &[u32], u: f32, v: f32) -> u32 {
    if width == 0 || height == 0 {
        return 0;
    }
    let expected = (width as usize).saturating_mul(height as usize);
    if buf.len() < expected {
        return 0;
    }
    let fx = clamp01(u) * (width - 1) as f32;
    let fy = clamp01(v) * (height - 1) as f32;
    sample_argb_bilinear(|x, y| buf[y * width as usize + x], width, height, fx, fy)
}

/// Combine carried smudge pixel (weighted by `w_smudge`) and opaque foreground color
/// (weighted by `w_color`) in premultiplied space. Returns `(0xFFRRGGBB, out_alpha_0_1)`.
#[inline]
pub(super) fn mix_smudge_and_fg(
    carried_px: u32,
    fg_argb: u32,
    w_smudge: f32,
    w_color: f32,
) -> (u32, f32) {
    let ca = ((carried_px >> 24) & 0xff) as f32 * (1.0 / 255.0);
    let a_smudge = w_smudge * ca;
    let out_a = (a_smudge + w_color).clamp(0.0, 1.0);
    if out_a <= EPS {
        return (0, 0.0);
    }
    if w_color <= EPS {
        return (0xFF00_0000 | (carried_px & 0x00FF_FFFF), out_a);
    }
    if a_smudge <= EPS {
        return (0xFF00_0000 | (fg_argb & 0x00FF_FFFF), out_a);
    }
    let inv_out_a = 1.0 / out_a;
    let cr = ((carried_px >> 16) & 0xff) as f32;
    let cg = ((carried_px >> 8) & 0xff) as f32;
    let cb = (carried_px & 0xff) as f32;
    let fgr = ((fg_argb >> 16) & 0xff) as f32;
    let fgg = ((fg_argb >> 8) & 0xff) as f32;
    let fgb = (fg_argb & 0xff) as f32;
    let r = ((cr * a_smudge + fgr * w_color) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let g = ((cg * a_smudge + fgg * w_color) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    let b = ((cb * a_smudge + fgb * w_color) * inv_out_a + 0.5).clamp(0.0, 255.0) as u32;
    (0xFF00_0000 | (r << 16) | (g << 8) | b, out_a)
}

#[derive(Clone, Copy)]
pub(super) enum MaskedCustomMask<'a> {
    TwoChannel(CustomMaskView<'a>),
    SingleChannel {
        width: u32,
        height: u32,
        data: &'a [u8],
    },
}

impl<'a> MaskedCustomMask<'a> {
    pub(super) fn from_tuple(width: u32, height: u32, data: &'a [u8]) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let pixels = (width as usize).checked_mul(height as usize)?;
        if let Some(two_ch) = pixels.checked_mul(2) {
            if data.len() >= two_ch {
                return Some(Self::TwoChannel(CustomMaskView {
                    width,
                    height,
                    data: &data[..two_ch],
                }));
            }
        }
        if data.len() >= pixels {
            return Some(Self::SingleChannel {
                width,
                height,
                data: &data[..pixels],
            });
        }
        None
    }

    #[inline]
    pub(super) fn sample(&self, rel_x: f32, rel_y: f32, radius: f32, softness: f32) -> f32 {
        match *self {
            Self::TwoChannel(ref view) => custom_mask_alpha(rel_x, rel_y, radius, softness, view),
            Self::SingleChannel {
                width,
                height,
                data,
            } => {
                if radius <= EPS || width == 0 || height == 0 {
                    return 0.0;
                }
                let mask_w = width as f32;
                let mask_h = height as f32;
                let max_dim = mask_w.max(mask_h).max(1.0);
                let half_w = radius * (mask_w / max_dim);
                let half_h = radius * (mask_h / max_dim);
                if half_w <= EPS || half_h <= EPS {
                    return 0.0;
                }
                let u = rel_x / half_w * 0.5 + 0.5;
                let v = rel_y / half_h * 0.5 + 0.5;
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    return 0.0;
                }
                let fx = u * (width - 1) as f32;
                let fy = v * (height - 1) as f32;
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(width as usize - 1);
                let y1 = (y0 + 1).min(height as usize - 1);
                let tx = fx - x0 as f32;
                let ty = fy - y0 as f32;
                let stride = width as usize;
                let g00 = data[y0 * stride + x0] as f32;
                let g10 = data[y0 * stride + x1] as f32;
                let g01 = data[y1 * stride + x0] as f32;
                let g11 = data[y1 * stride + x1] as f32;
                let g0 = g00 + (g10 - g00) * tx;
                let g1 = g01 + (g11 - g01) * tx;
                ((g0 + (g1 - g0) * ty) * (1.0 / 255.0)).clamp(0.0, 1.0)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct PreparedMaskedTip<'a> {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) radius: f32,
    pub(super) ratio: f32,
    pub(super) softness: f32,
    pub(super) shape: u32,
    pub(super) rot_sin: f32,
    pub(super) rot_cos: f32,
    pub(super) circle_mask: Option<EllipticalTipMask>,
    pub(super) custom_mask: Option<MaskedCustomMask<'a>>,
    pub(super) mode: MaskedBrushBlendMode,
    pub(super) opacity: f32,
    pub(super) aa_level: u32,
}

impl<'a> PreparedMaskedTip<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        tip: &MaskedBrushTip<'a>,
        dab_x: f32,
        dab_y: f32,
        dab_diameter: f32,
        dab_rot_sin: f32,
        dab_rot_cos: f32,
        dab_seed: u32,
        aa_level: u32,
    ) -> Option<Self> {
        let opacity = clamp01(tip.opacity);
        if opacity <= 1e-6 || !tip.size_scale.is_finite() || tip.size_scale <= 0.0 {
            return None;
        }
        let seed = dab_seed ^ 0x9E37_79B9;
        let mask_diameter = (dab_diameter * tip.size_scale).max(1.0);
        let mask_radius = mask_diameter * 0.5;
        let hardness = clamp01(tip.hardness);
        let ratio = if tip.ratio.is_finite() {
            tip.ratio.clamp(0.05, 1.0)
        } else {
            1.0
        };
        let extra_rot = if tip.rotation_rad.is_finite() {
            tip.rotation_rad
        } else {
            0.0
        };
        let base_angle = dab_rot_sin.atan2(dab_rot_cos) + extra_rot;
        let rot_jitter = clamp01(tip.rotation_jitter);
        let jitter_angle = if rot_jitter > 1e-5 {
            brush_random_rotation_radians(dab_x, dab_y, seed) * rot_jitter
        } else {
            0.0
        };
        let total_angle = base_angle + jitter_angle;
        let (rot_sin, rot_cos) = (total_angle.sin(), total_angle.cos());

        let scatter = clamp01(tip.scatter);
        let (sx, sy) = if scatter > 1e-5 {
            brush_scatter_offset(dab_x, dab_y, seed, mask_radius * scatter * 2.0, 0xA5A5_1234)
        } else {
            (0.0, 0.0)
        };
        let custom_mask = tip
            .custom_mask
            .and_then(|(w, h, data)| MaskedCustomMask::from_tuple(w, h, data));
        let circle_mask = if custom_mask.is_none() && tip.shape == 0 {
            Some(EllipticalTipMask::new(
                mask_diameter,
                ratio,
                hardness,
                hardness,
                1.0,
                2,
                aa_level > 0,
            ))
        } else {
            None
        };
        Some(Self {
            cx: dab_x + sx,
            cy: dab_y + sy,
            radius: mask_radius,
            ratio,
            softness: 1.0 - hardness,
            shape: tip.shape,
            rot_sin,
            rot_cos,
            circle_mask,
            custom_mask,
            mode: MaskedBrushBlendMode::from_u32(tip.blend_mode),
            opacity,
            aa_level,
        })
    }

    #[inline(always)]
    fn sample_coverage(&self, px: f32, py: f32) -> f32 {
        let dx = px - self.cx;
        let dy = py - self.cy;
        if let Some(ref cm) = self.custom_mask {
            let (rx, ry) = rotate_to_brush_space(dx, dy, self.rot_sin, self.rot_cos);
            let ry_scaled = if self.ratio > 1e-4 {
                ry / self.ratio
            } else {
                ry
            };
            cm.sample(rx, ry_scaled, self.radius, self.softness)
        } else if let Some(ref circle) = self.circle_mask {
            circle.pixel_coverage(dx, dy, self.rot_sin, self.rot_cos)
        } else {
            let dist = shape_distance_to_point(
                px,
                py,
                self.cx,
                self.cy,
                self.radius,
                self.rot_sin,
                self.rot_cos,
                self.shape,
            );
            brush_alpha(dist, self.radius, self.softness, self.aa_level)
        }
    }

    #[inline(always)]
    pub(super) fn modulate(&self, cov: f32, px: f32, py: f32) -> f32 {
        if cov <= 0.0 {
            return 0.0;
        }
        let m_cov = self.sample_coverage(px, py).clamp(0.0, 1.0);
        let op = self.opacity;
        let out = match self.mode {
            MaskedBrushBlendMode::Multiply => cov * (1.0 - op + op * m_cov),
            MaskedBrushBlendMode::Subtract => (cov - m_cov * op).max(0.0),
            MaskedBrushBlendMode::Darken => cov + (cov.min(m_cov) - cov) * op,
            MaskedBrushBlendMode::AlphaDarken => cov.min(m_cov * op + (1.0 - op)),
        };
        out.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct PreparedPattern<'a> {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) width_f: f32,
    pub(super) height_f: f32,
    pub(super) gray: &'a [u8],
    pub(super) inv_scale: f32,
    pub(super) strength: f32,
    pub(super) mode: PatternTextureMode,
    pub(super) invert: bool,
    pub(super) offset_x: f32,
    pub(super) offset_y: f32,
}

impl<'a> PreparedPattern<'a> {
    pub(super) fn new(pat: &PatternTexture<'a>) -> Option<Self> {
        if pat.width == 0 || pat.height == 0 {
            return None;
        }
        let expected = (pat.width as usize).checked_mul(pat.height as usize)?;
        if pat.gray.len() < expected {
            return None;
        }
        let strength = clamp01(pat.strength);
        if strength <= 1e-6 {
            return None;
        }
        let scale = if pat.scale.is_finite() {
            pat.scale.max(0.05)
        } else {
            1.0
        };
        Some(Self {
            width: pat.width as usize,
            height: pat.height as usize,
            width_f: pat.width as f32,
            height_f: pat.height as f32,
            gray: &pat.gray[..expected],
            inv_scale: 1.0 / scale,
            strength,
            mode: PatternTextureMode::from_u32(pat.mode),
            invert: pat.invert,
            offset_x: if pat.offset_x.is_finite() {
                pat.offset_x
            } else {
                0.0
            },
            offset_y: if pat.offset_y.is_finite() {
                pat.offset_y
            } else {
                0.0
            },
        })
    }

    #[inline(always)]
    fn sample_tex(&self, px: f32, py: f32) -> f32 {
        let u = (px + self.offset_x) * self.inv_scale;
        let v = (py + self.offset_y) * self.inv_scale;
        let tu = u.rem_euclid(self.width_f);
        let tv = v.rem_euclid(self.height_f);
        let x0 = (tu.floor() as usize) % self.width;
        let y0 = (tv.floor() as usize) % self.height;
        let x1 = (x0 + 1) % self.width;
        let y1 = (y0 + 1) % self.height;
        let fx = tu - tu.floor();
        let fy = tv - tv.floor();
        let g00 = self.gray[y0 * self.width + x0] as f32;
        let g10 = self.gray[y0 * self.width + x1] as f32;
        let g01 = self.gray[y1 * self.width + x0] as f32;
        let g11 = self.gray[y1 * self.width + x1] as f32;
        let g0 = g00 + (g10 - g00) * fx;
        let g1 = g01 + (g11 - g01) * fx;
        let mut tex = ((g0 + (g1 - g0) * fy) * (1.0 / 255.0)).clamp(0.0, 1.0);
        if self.invert {
            tex = 1.0 - tex;
        }
        tex
    }

    #[inline(always)]
    pub(super) fn modulate(&self, cov: f32, px: f32, py: f32) -> f32 {
        if cov <= 0.0 {
            return 0.0;
        }
        let tex = self.sample_tex(px, py);
        let s = self.strength;
        let out = match self.mode {
            PatternTextureMode::Multiply => cov * (1.0 - s + s * tex),
            PatternTextureMode::Subtract => (cov - (1.0 - tex) * s).max(0.0),
            PatternTextureMode::Cutoff => {
                let threshold = (1.0 - cov * 0.85) * s;
                let feather = (1.0 - threshold).min(1.0 - s * 0.85).max(0.05);
                let ramp = ((tex - threshold) / feather).clamp(0.0, 1.0);
                let smooth = ramp * ramp * (3.0 - 2.0 * ramp);
                let target = cov * smooth;
                cov + (target - cov) * s
            }
        };
        out.clamp(0.0, 1.0)
    }
}

#[inline(always)]
pub(super) fn composite_brush_pixel(
    dst: u32,
    color_argb: u32,
    alpha_0_1: f32,
    erase: bool,
    blend_mode: u8,
    alpha_lock: bool,
    pixel_index: usize,
) -> u32 {
    if erase {
        if alpha_lock {
            return dst;
        }
        let ea = (alpha_0_1.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        blend_erase_u8(dst, ea)
    } else if blend_mode == 0 && !alpha_lock {
        let sa = (alpha_0_1.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        let sr = (color_argb >> 16) & 0xff;
        let sg = (color_argb >> 8) & 0xff;
        let sb = color_argb & 0xff;
        blend_paint_u8(dst, sr, sg, sb, sa)
    } else {
        blend_brush_pixel(
            dst,
            color_argb,
            alpha_0_1,
            blend_mode,
            pixel_index,
            alpha_lock,
        )
    }
}

#[inline(always)]
pub(super) fn lerp_rgb_keep_target_alpha(cur: u32, target: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 - 1e-4 || ((cur >> 24) & 0xff) == 0 {
        return target;
    }
    let w = (t * 255.0 + 0.5) as u32;
    if w == 0 {
        return (target & 0xFF00_0000) | (cur & 0x00FF_FFFF);
    }
    if w >= 255 {
        return target;
    }
    let inv = 255 - w;
    let cr = (cur >> 16) & 0xff;
    let cg = (cur >> 8) & 0xff;
    let cb = cur & 0xff;
    let tr = (target >> 16) & 0xff;
    let tg = (target >> 8) & 0xff;
    let tb = target & 0xff;
    let r = div_255_round(tr * w + cr * inv);
    let g = div_255_round(tg * w + cg * inv);
    let b = div_255_round(tb * w + cb * inv);
    (target & 0xFF00_0000) | (r << 16) | (g << 8) | b
}

/// Single evaluated brush dab ready for elliptical / custom-tip rasterization.
#[derive(Clone, Copy, Debug)]
pub struct BrushDab {
    pub x: f32,
    pub y: f32,
    pub diameter: f32,
    pub ratio: f32,
    pub hfade: f32,
    pub vfade: f32,
    pub softness: f32,
    pub spikes: u32,
    pub opacity: f32,
    pub flow: f32,
    pub rot_sin: f32,
    pub rot_cos: f32,
    pub density: f32,
    pub randomness: f32,
    pub seed: u32,
}

impl BrushDab {
    #[inline]
    pub fn simple_circle(x: f32, y: f32, diameter: f32) -> Self {
        Self {
            x,
            y,
            diameter,
            ratio: 1.0,
            hfade: 1.0,
            vfade: 1.0,
            softness: 1.0,
            spikes: 2,
            opacity: 1.0,
            flow: 1.0,
            rot_sin: 0.0,
            rot_cos: 1.0,
            density: 1.0,
            randomness: 0.0,
            seed: 0,
        }
    }
}

/// 16-bit internal temporary stroke-layer backing for Wash compositing mode.
/// Stores per-pixel 16-bit (`0..=65535`) temporary stroke alpha plus the running
/// `average_opacity` state across incremental dabs.
pub trait BrushWashTileStore {
    fn tile_size(&self) -> u32;
    fn average_opacity_mut(&mut self) -> &mut f32;
    /// Return `(before_row_argb, temp_stroke_alpha_u16_row)` for tile `(tx, ty)` at local row `ly`.
    fn tile_row_alpha16_mut(&mut self, tx: u32, ty: u32, ly: usize)
        -> Option<(&[u32], &mut [u16])>;
}

/// Lightweight single-buffer `BrushWashTileStore` for one-shot rendering (e.g. brush previews
/// or callers without an active `StrokeTileRecorder`).
pub struct FlatBrushWashStore {
    width: usize,
    height: usize,
    before: Vec<u32>,
    pub(super) alpha16: Vec<u16>,
    pub(super) average_opacity: f32,
}

impl FlatBrushWashStore {
    pub fn from_pixels(pixels: &[u32], width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        let mut before = vec![0u32; len];
        let copy_len = len.min(pixels.len());
        before[..copy_len].copy_from_slice(&pixels[..copy_len]);
        Self {
            width: width as usize,
            height: height as usize,
            before,
            alpha16: vec![0u16; len],
            average_opacity: 0.0,
        }
    }
}

impl BrushWashTileStore for FlatBrushWashStore {
    #[inline]
    fn tile_size(&self) -> u32 {
        self.width.max(self.height).max(1) as u32
    }

    #[inline]
    fn average_opacity_mut(&mut self) -> &mut f32 {
        &mut self.average_opacity
    }

    #[inline]
    fn tile_row_alpha16_mut(
        &mut self,
        tx: u32,
        ty: u32,
        ly: usize,
    ) -> Option<(&[u32], &mut [u16])> {
        if tx != 0 || ty != 0 || ly >= self.height {
            return None;
        }
        let off = ly * self.width;
        Some((
            &self.before[off..off + self.width],
            &mut self.alpha16[off..off + self.width],
        ))
    }
}

/// Per-dab supersampling axis count for non-`EllipticalTipMask` shapes (custom SVG/PNG masks,
/// analytical polygons, and screentone). Uses subpixel thresholds (`< 1px => 6x6`,
/// `< 10px => 3x3`) so thin/light-pressure strokes never collapse into binary dashed dots.
#[inline]
pub(super) fn general_samples_for_dab(
    dab: &BrushDab,
    has_custom_mask: bool,
    use_screentone: bool,
    aa_level: u32,
) -> u32 {
    if aa_level == 0 {
        return 1;
    }
    let eff_w = dab.diameter.abs();
    let eff_h = eff_w * dab.ratio.clamp(0.01, 1.0);
    if has_custom_mask && !use_screentone {
        if eff_w < 1.0 || eff_h < 1.0 {
            6
        } else if eff_w < 10.0 || eff_h < 10.0 {
            3
        } else if eff_w < 32.0 || eff_h < 32.0 {
            2
        } else {
            1
        }
    } else {
        let base = antialias_samples_per_axis(aa_level).min(MAX_GENERAL_SUPERSAMPLE_AXIS);
        if eff_w < 1.0 || eff_h < 1.0 {
            base.max(6)
        } else if eff_w < 10.0 || eff_h < 10.0 {
            base.max(3)
        } else {
            base
        }
    }
}

// Unrotated ellipses have zero coverage outside their actual radii.
// Pixel x covers [x,x+1]; even the finest 6×6 sample grid is inset by
// 1/12 px. Keep a margin for rounding and use the original generous
// bounds for degenerate transforms, masks and large coordinates.
#[inline]
pub(super) fn dab_bounds(
    dab: &BrushDab,
    ellipse: bool,
    bound: f32,
    width: i32,
    height: i32,
) -> (i32, i32, i32, i32) {
    if ellipse
        && dab.spikes <= 2
        && dab.rot_sin == 0.0
        && dab.rot_cos == 1.0
        && (0.0..=1.0).contains(&dab.ratio)
        && dab.diameter * dab.ratio > 1e-6
        && dab.diameter <= 65536.0
        && dab.x.abs().max(dab.y.abs()) <= 65536.0
    {
        let rx = dab.diameter * 0.5 + 0.0625;
        let ry = dab.diameter * dab.ratio * 0.5 + 0.0625;
        return (
            (dab.x - rx).floor().max(0.0) as i32,
            (dab.x + rx).floor().min((width - 1) as f32) as i32,
            (dab.y - ry).floor().max(0.0) as i32,
            (dab.y + ry).floor().min((height - 1) as f32) as i32,
        );
    }
    (
        (dab.x - bound).floor().max(0.0) as i32,
        (dab.x + bound).ceil().min((width - 1) as f32) as i32,
        (dab.y - bound).floor().max(0.0) as i32,
        (dab.y + bound).ceil().min((height - 1) as f32) as i32,
    )
}

/// A regular paint layer or the rows of a layer being detached from a snapshot.
/// Keep absolute canvas coordinates for brushes, masks, texture and wash tiles.
pub enum BrushTarget<'a> {
    Direct(&'a mut [u32]),
    /// An initially transparent stroke. Allocate only rows actually touched by ink.
    TransparentRows(&'a mut [Vec<u32>]),
    Rows {
        source: &'a [u32],
        rows: &'a mut [Vec<u32>],
    },
}

impl<'a, T: AsMut<[u32]> + ?Sized> From<&'a mut T> for BrushTarget<'a> {
    fn from(pixels: &'a mut T) -> Self {
        Self::Direct(pixels.as_mut())
    }
}

impl BrushTarget<'_> {
    /// Lend the target to one row pass and retain it for the next pickup.
    pub(super) fn reborrow(&mut self) -> BrushTarget<'_> {
        match self {
            Self::Direct(pixels) => BrushTarget::Direct(pixels),
            Self::TransparentRows(rows) => BrushTarget::TransparentRows(rows),
            Self::Rows { source, rows } => BrushTarget::Rows { source, rows },
        }
    }

    /// Keep row coordinates and per-stripe scratch identical for every tip.
    /// Overlays only exist during the first few dabs on a shared buffer.
    #[inline]
    pub(super) fn for_rows(
        mut self,
        width: usize,
        y0: usize,
        y1: usize,
        _bounds_width: usize,
        paint: impl Fn(usize, &mut [u32], &mut Vec<usize>) + Sync,
    ) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(dispatch) = (y1 - y0 >= 16
            && _bounds_width.saturating_mul(y1 - y0) > PARALLEL_BBOX_PIXEL_THRESHOLD)
            .then(super::dab_fast::Dispatch::begin)
            .flatten()
        {
            const STRIPE: usize = 8;
            match &mut self {
                Self::Direct(pixels) => pixels[y0 * width..y1 * width]
                    .par_chunks_mut(STRIPE * width)
                    .enumerate()
                    .for_each(|(i, stripe)| {
                        dispatch.started(i);
                        let mut scratch = Vec::new();
                        for (dy, row) in stripe.chunks_exact_mut(width).enumerate() {
                            paint(y0 + i * STRIPE + dy, row, &mut scratch);
                        }
                    }),
                // A live preview on a snapshot owns disjoint writable rows.
                // Use the same stripe boundaries and stamp order as direct ink.
                Self::Rows { source, rows } => rows[y0..y1]
                    .par_chunks_mut(STRIPE)
                    .enumerate()
                    .for_each(|(i, stripe)| {
                        dispatch.started(i);
                        let mut scratch = Vec::new();
                        for (dy, row) in stripe.iter_mut().enumerate() {
                            let y = y0 + i * STRIPE + dy;
                            let original = &source[y * width..(y + 1) * width];
                            paint(y, Self::writable_row(row, original), &mut scratch);
                        }
                    }),
                Self::TransparentRows(rows) => rows[y0..y1]
                    .par_chunks_mut(STRIPE)
                    .enumerate()
                    .for_each(|(i, stripe)| {
                        dispatch.started(i);
                        let mut scratch = Vec::new();
                        for (dy, row) in stripe.iter_mut().enumerate() {
                            row.resize(width, 0);
                            paint(y0 + i * STRIPE + dy, row, &mut scratch);
                        }
                    }),
            }
            return;
        }
        let mut scratch = Vec::new();
        for y in y0..y1 {
            paint(y, self.row(y, width), &mut scratch);
        }
    }

    pub fn fits(&self, count: usize, height: u32) -> bool {
        match self {
            Self::Direct(pixels) => pixels.len() >= count,
            Self::TransparentRows(rows) => rows.len() >= height as usize,
            Self::Rows { source, rows } => source.len() >= count && rows.len() >= height as usize,
        }
    }

    #[inline]
    pub(super) fn pixel(&self, x: usize, y: usize, width: usize) -> u32 {
        match self {
            Self::Direct(pixels) => pixels[y * width + x],
            Self::TransparentRows(rows) => rows[y].get(x).copied().unwrap_or(0),
            Self::Rows { source, rows } if rows[y].is_empty() => source[y * width + x],
            Self::Rows { rows, .. } => rows[y][x],
        }
    }

    #[inline]
    fn writable_row<'b>(row: &'b mut Vec<u32>, original: &[u32]) -> &'b mut [u32] {
        if row.len() != original.len() {
            row.clear();
            row.extend_from_slice(original);
        }
        row
    }

    #[inline]
    pub fn row(&mut self, y: usize, width: usize) -> &mut [u32] {
        let range = y * width..(y + 1) * width;
        match self {
            Self::Direct(pixels) => &mut pixels[range],
            Self::TransparentRows(rows) => {
                rows[y].resize(width, 0);
                &mut rows[y]
            }
            Self::Rows { source, rows } => Self::writable_row(&mut rows[y], &source[range]),
        }
    }
}
