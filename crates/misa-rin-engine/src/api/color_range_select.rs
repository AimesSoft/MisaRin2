//! Photoshop-grade Color Range selection and Magic Wand "Select Similar Color (with fringe)"
//! algorithms operating on full-canvas ARGB8888 (`0xAARRGGBB`) buffers and producing `0..=255`
//! soft selection coverage masks.

use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;

/// Photoshop-aligned Color Range selection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRangeMode {
    SampledColors,
    Reds,
    Yellows,
    Greens,
    Cyans,
    Blues,
    Magentas,
    Highlights,
    Midtones,
    Shadows,
    SkinTones,
}

/// A sampled color point on the canvas (in pixel coordinates) for `SampledColors` mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRangeSample {
    pub argb: u32,
    pub x: f32,
    pub y: f32,
}

/// Complete parameter set for `compute_color_range_mask`.
#[derive(Debug, Clone)]
pub struct ColorRangeParams {
    pub mode: ColorRangeMode,
    /// Fuzziness `0..=200` (PS default `40`; for Highlights/Midtones/Shadows `0..=100`).
    pub fuzziness: u16,
    /// Restrict sampled colors spatially around each sample point (PS "Localized Color Clusters").
    pub localized_clusters: bool,
    /// Spatial cluster radius percentage `0..=100` (used when `localized_clusters == true`).
    pub localized_range: u8,
    /// Tone range lower bound `0..=255` (Highlights threshold, Midtones lower bound).
    pub range_min: u8,
    /// Tone range upper bound `0..=255` (Shadows threshold, Midtones upper bound).
    pub range_max: u8,
    /// Invert resulting mask (`255 - coverage`).
    pub invert: bool,
    /// Positive sampled colors (`+` eyedropper / main eyedropper).
    pub samples: Vec<ColorRangeSample>,
    /// Negative excluded colors (`-` eyedropper).
    pub exclusions: Vec<ColorRangeSample>,
}

impl Default for ColorRangeParams {
    fn default() -> Self {
        Self {
            mode: ColorRangeMode::SampledColors,
            fuzziness: 40,
            localized_clusters: false,
            localized_range: 100,
            range_min: 105,
            range_max: 150,
            invert: false,
            samples: Vec::new(),
            exclusions: Vec::new(),
        }
    }
}

/// Precomputed sRGB byte -> linear float lookup table (eliminates per-pixel `powf`).
fn srgb_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0.0f32; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let s = i as f32 / 255.0;
            *slot = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
        }
        lut
    })
}

/// Convert sRGB `(r, g, b)` to scaled perceptual OKLab coordinates `(L, a, b)`.
/// Scaling (`L * 100`, `a * 260`, `b * 260`) aligns Euclidean distances with Photoshop's
/// `0..=200` Fuzziness scale while preserving OKLab's hue uniformity.
#[inline]
fn rgb_to_scaled_oklab(r: u8, g: u8, b: u8, lut: &[f32; 256]) -> (f32, f32, f32) {
    let lr = lut[r as usize];
    let lg = lut[g as usize];
    let lb = lut[b as usize];

    let l = (0.412_221_46 * lr + 0.536_332_55 * lg + 0.051_445_995 * lb).cbrt();
    let m = (0.211_903_5 * lr + 0.680_699_5 * lg + 0.107_396_96 * lb).cbrt();
    let s = (0.088_302_46 * lr + 0.281_718_85 * lg + 0.629_978_7 * lb).cbrt();

    let ok_l = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let ok_a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let ok_b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;

    (ok_l * 100.0, ok_a * 260.0, ok_b * 260.0)
}

#[derive(Clone, Copy)]
struct PreparedSample {
    transparent: bool,
    l: f32,
    a: f32,
    b: f32,
    x: f32,
    y: f32,
}

impl PreparedSample {
    fn from_sample(s: ColorRangeSample, lut: &[f32; 256]) -> Self {
        let alpha = (s.argb >> 24) & 0xff;
        let r = ((s.argb >> 16) & 0xff) as u8;
        let g = ((s.argb >> 8) & 0xff) as u8;
        let b = (s.argb & 0xff) as u8;
        let (l, a, ok_b) = rgb_to_scaled_oklab(r, g, b, lut);
        Self {
            transparent: alpha == 0,
            l,
            a,
            b: ok_b,
            x: s.x,
            y: s.y,
        }
    }
}

#[inline]
fn sample_color_weight(
    px_alpha: u8,
    px_lab: (f32, f32, f32),
    sample: &PreparedSample,
    fuzziness: f32,
    r_inner: f32,
    r_outer: f32,
) -> f32 {
    if sample.transparent {
        let d = px_alpha as f32 * (200.0 / 255.0);
        if fuzziness <= 0.0 {
            return if px_alpha == 0 { 1.0 } else { 0.0 };
        }
        if d <= r_inner {
            1.0
        } else if d >= r_outer {
            0.0
        } else {
            let t = (d - r_inner) / (r_outer - r_inner);
            (1.0 - t).clamp(0.0, 1.0)
        }
    } else {
        if px_alpha == 0 {
            return 0.0;
        }
        let dl = px_lab.0 - sample.l;
        let da = px_lab.1 - sample.a;
        let db = px_lab.2 - sample.b;
        let d = (dl * dl + da * da + db * db).sqrt();
        let color_w = if fuzziness <= 0.0 {
            if d < 0.6 {
                1.0
            } else {
                0.0
            }
        } else if d <= r_inner {
            1.0
        } else if d >= r_outer {
            0.0
        } else {
            let t = (d - r_inner) / (r_outer - r_inner);
            // Smoothstep-blended linear ramp for silky PS-like rolloff
            let lin = 1.0 - t;
            let smooth = lin * lin * (3.0 - 2.0 * lin);
            (0.55 * lin + 0.45 * smooth).clamp(0.0, 1.0)
        };
        if px_alpha == 255 {
            color_w
        } else {
            color_w * (px_alpha as f32 / 255.0)
        }
    }
}

#[inline]
fn spatial_cluster_weight(px: f32, py: f32, sx: f32, sy: f32, r_space: f32) -> f32 {
    let dx = px - sx;
    let dy = py - sy;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist >= r_space {
        return 0.0;
    }
    let inner = r_space * 0.5;
    if dist <= inner {
        1.0
    } else {
        let t = (dist - inner) / (r_space - inner).max(1e-4);
        let lin = 1.0 - t;
        (lin * lin * (3.0 - 2.0 * lin)).clamp(0.0, 1.0)
    }
}

/// Compute a `0..=255` soft selection mask matching Photoshop's Color Range dialog.
pub fn compute_color_range_mask(
    width: u32,
    height: u32,
    pixels: &[u32],
    params: &ColorRangeParams,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let len = w.saturating_mul(h);
    if len == 0 || pixels.len() != len {
        return Vec::new();
    }

    let lut = srgb_to_linear_lut();
    let mut mask = vec![0u8; len];

    match params.mode {
        ColorRangeMode::SampledColors => {
            if params.samples.is_empty() {
                if params.invert {
                    mask.fill(255);
                }
                return mask;
            }
            let pos_samples: Vec<PreparedSample> = params
                .samples
                .iter()
                .map(|&s| PreparedSample::from_sample(s, lut))
                .collect();
            let neg_samples: Vec<PreparedSample> = params
                .exclusions
                .iter()
                .map(|&s| PreparedSample::from_sample(s, lut))
                .collect();

            let fuzz = params.fuzziness.min(200) as f32;
            let r_outer = (fuzz * 0.72).max(0.6);
            let r_inner = r_outer * 0.35;
            let localized = params.localized_clusters;
            let diag = ((w as f32).hypot(h as f32)).max(1.0);
            let r_space = ((params.localized_range.min(100) as f32 / 100.0).max(0.02)) * diag;

            // Fast path: cache last pixel ARGB when no spatial localization is active,
            // giving massive speedups on flat-colored illustration regions!
            if !localized {
                let mut last_argb: u32 = u32::MAX;
                let mut last_cov: u8 = 0;
                for (i, &argb) in pixels.iter().enumerate() {
                    if argb == last_argb && i > 0 {
                        mask[i] = last_cov;
                        continue;
                    }
                    let alpha = ((argb >> 24) & 0xff) as u8;
                    let r = ((argb >> 16) & 0xff) as u8;
                    let g = ((argb >> 8) & 0xff) as u8;
                    let b = (argb & 0xff) as u8;
                    let lab = if alpha == 0 {
                        (0.0, 0.0, 0.0)
                    } else {
                        rgb_to_scaled_oklab(r, g, b, lut)
                    };
                    let mut w_pos = 0.0f32;
                    for s in &pos_samples {
                        let cw = sample_color_weight(alpha, lab, s, fuzz, r_inner, r_outer);
                        if cw > w_pos {
                            w_pos = cw;
                            if w_pos >= 1.0 {
                                break;
                            }
                        }
                    }
                    if w_pos > 0.0 && !neg_samples.is_empty() {
                        let mut w_neg = 0.0f32;
                        for s in &neg_samples {
                            let cw = sample_color_weight(alpha, lab, s, fuzz, r_inner, r_outer);
                            if cw > w_neg {
                                w_neg = cw;
                                if w_neg >= 1.0 {
                                    break;
                                }
                            }
                        }
                        w_pos *= 1.0 - w_neg;
                    }
                    let mut cov = (w_pos * 255.0).round().clamp(0.0, 255.0) as u8;
                    if params.invert {
                        cov = 255 - cov;
                    }
                    mask[i] = cov;
                    last_argb = argb;
                    last_cov = cov;
                }
            } else {
                for y in 0..h {
                    let fy = y as f32;
                    let row = y * w;
                    for x in 0..w {
                        let fx = x as f32;
                        let i = row + x;
                        let argb = pixels[i];
                        let alpha = ((argb >> 24) & 0xff) as u8;
                        let r = ((argb >> 16) & 0xff) as u8;
                        let g = ((argb >> 8) & 0xff) as u8;
                        let b = (argb & 0xff) as u8;
                        let lab = if alpha == 0 {
                            (0.0, 0.0, 0.0)
                        } else {
                            rgb_to_scaled_oklab(r, g, b, lut)
                        };
                        let mut w_pos = 0.0f32;
                        for s in &pos_samples {
                            let sw = spatial_cluster_weight(fx, fy, s.x, s.y, r_space);
                            if sw <= 0.0 {
                                continue;
                            }
                            let cw =
                                sample_color_weight(alpha, lab, s, fuzz, r_inner, r_outer) * sw;
                            if cw > w_pos {
                                w_pos = cw;
                            }
                        }
                        if w_pos > 0.0 && !neg_samples.is_empty() {
                            let mut w_neg = 0.0f32;
                            for s in &neg_samples {
                                let sw = spatial_cluster_weight(fx, fy, s.x, s.y, r_space);
                                if sw <= 0.0 {
                                    continue;
                                }
                                let cw =
                                    sample_color_weight(alpha, lab, s, fuzz, r_inner, r_outer) * sw;
                                if cw > w_neg {
                                    w_neg = cw;
                                }
                            }
                            w_pos *= 1.0 - w_neg;
                        }
                        let mut cov = (w_pos * 255.0).round().clamp(0.0, 255.0) as u8;
                        if params.invert {
                            cov = 255 - cov;
                        }
                        mask[i] = cov;
                    }
                }
            }
        }
        ColorRangeMode::Reds
        | ColorRangeMode::Yellows
        | ColorRangeMode::Greens
        | ColorRangeMode::Cyans
        | ColorRangeMode::Blues
        | ColorRangeMode::Magentas => {
            for (i, &argb) in pixels.iter().enumerate() {
                let alpha = (argb >> 24) & 0xff;
                let mut cov = if alpha == 0 {
                    0u8
                } else {
                    let r = ((argb >> 16) & 0xff) as i32;
                    let g = ((argb >> 8) & 0xff) as i32;
                    let b = (argb & 0xff) as i32;
                    let raw = match params.mode {
                        ColorRangeMode::Reds => (r - g.max(b)).max(0),
                        ColorRangeMode::Greens => (g - r.max(b)).max(0),
                        ColorRangeMode::Blues => (b - r.max(g)).max(0),
                        ColorRangeMode::Yellows => (r.min(g) - b).max(0),
                        ColorRangeMode::Cyans => (g.min(b) - r).max(0),
                        ColorRangeMode::Magentas => (r.min(b) - g).max(0),
                        _ => 0,
                    };
                    ((raw as u32 * alpha + 127) / 255).min(255) as u8
                };
                if params.invert {
                    cov = 255 - cov;
                }
                mask[i] = cov;
            }
        }
        ColorRangeMode::Highlights => {
            let threshold = params.range_min as f32;
            let spread = (params.fuzziness.min(100) as f32) * 2.55;
            for (i, &argb) in pixels.iter().enumerate() {
                let alpha = ((argb >> 24) & 0xff) as u8;
                let mut cov = if alpha == 0 {
                    0u8
                } else {
                    let r = ((argb >> 16) & 0xff) as f32;
                    let g = ((argb >> 8) & 0xff) as f32;
                    let b = (argb & 0xff) as f32;
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let w_tone = if lum >= threshold {
                        1.0
                    } else if spread <= 0.0 {
                        0.0
                    } else {
                        (1.0 - (threshold - lum) / spread).clamp(0.0, 1.0)
                    };
                    (w_tone * alpha as f32).round().clamp(0.0, 255.0) as u8
                };
                if params.invert {
                    cov = 255 - cov;
                }
                mask[i] = cov;
            }
        }
        ColorRangeMode::Shadows => {
            let threshold = params.range_max as f32;
            let spread = (params.fuzziness.min(100) as f32) * 2.55;
            for (i, &argb) in pixels.iter().enumerate() {
                let alpha = ((argb >> 24) & 0xff) as u8;
                let mut cov = if alpha == 0 {
                    0u8
                } else {
                    let r = ((argb >> 16) & 0xff) as f32;
                    let g = ((argb >> 8) & 0xff) as f32;
                    let b = (argb & 0xff) as f32;
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let w_tone = if lum <= threshold {
                        1.0
                    } else if spread <= 0.0 {
                        0.0
                    } else {
                        (1.0 - (lum - threshold) / spread).clamp(0.0, 1.0)
                    };
                    (w_tone * alpha as f32).round().clamp(0.0, 255.0) as u8
                };
                if params.invert {
                    cov = 255 - cov;
                }
                mask[i] = cov;
            }
        }
        ColorRangeMode::Midtones => {
            let lo = params.range_min.min(params.range_max) as f32;
            let hi = params.range_min.max(params.range_max) as f32;
            let spread = (params.fuzziness.min(100) as f32) * 2.55;
            for (i, &argb) in pixels.iter().enumerate() {
                let alpha = ((argb >> 24) & 0xff) as u8;
                let mut cov = if alpha == 0 {
                    0u8
                } else {
                    let r = ((argb >> 16) & 0xff) as f32;
                    let g = ((argb >> 8) & 0xff) as f32;
                    let b = (argb & 0xff) as f32;
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let w_tone = if lum >= lo && lum <= hi {
                        1.0
                    } else if spread <= 0.0 {
                        0.0
                    } else if lum < lo {
                        (1.0 - (lo - lum) / spread).clamp(0.0, 1.0)
                    } else {
                        (1.0 - (lum - hi) / spread).clamp(0.0, 1.0)
                    };
                    (w_tone * alpha as f32).round().clamp(0.0, 255.0) as u8
                };
                if params.invert {
                    cov = 255 - cov;
                }
                mask[i] = cov;
            }
        }
        ColorRangeMode::SkinTones => {
            let fuzz = params.fuzziness.min(200) as f32;
            let scale = (0.35 + (fuzz / 40.0) * 0.65).clamp(0.25, 3.2);
            for (i, &argb) in pixels.iter().enumerate() {
                let alpha = ((argb >> 24) & 0xff) as u8;
                let mut cov = if alpha == 0 {
                    0u8
                } else {
                    let r = ((argb >> 16) & 0xff) as f32;
                    let g = ((argb >> 8) & 0xff) as f32;
                    let b = (argb & 0xff) as f32;
                    // BT.601 YCbCr skin ellipsoid (covers light to deep natural skin tones)
                    let y_v = 0.299 * r + 0.587 * g + 0.114 * b;
                    let cb = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b;
                    let cr = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b;
                    let d_cb = (cb - 104.0) / (23.0 * scale);
                    let d_cr = (cr - 151.0) / (21.0 * scale);
                    let dist = (d_cb * d_cb + d_cr * d_cr).sqrt();
                    let w_chroma = if dist <= 0.45 {
                        1.0
                    } else if dist >= 1.25 {
                        0.0
                    } else {
                        let t = (dist - 0.45) / 0.80;
                        let lin = 1.0 - t;
                        (lin * lin * (3.0 - 2.0 * lin)).clamp(0.0, 1.0)
                    };
                    // Exclude pitch-black shadows and pure clipping white with zero chroma
                    let w_luma = if y_v < 28.0 {
                        (y_v / 28.0).clamp(0.0, 1.0)
                    } else if y_v > 246.0 {
                        ((255.0 - y_v) / 9.0).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    (w_chroma * w_luma * alpha as f32).round().clamp(0.0, 255.0) as u8
                };
                if params.invert {
                    cov = 255 - cov;
                }
                mask[i] = cov;
            }
        }
    }

    mask
}

/// Render a compact aspect-preserving RGBA8 preview thumbnail for the Color Range dialog.
/// - `show_selection == true`: crisp grayscale selection mask (white = selected, black = unselected).
/// - `show_selection == false`: original canvas image preview.
pub fn render_color_range_thumbnail(
    width: u32,
    height: u32,
    pixels: &[u32],
    mask: &[u8],
    show_selection: bool,
    max_w: u32,
    max_h: u32,
) -> (Vec<u8>, u32, u32) {
    if width == 0 || height == 0 || max_w == 0 || max_h == 0 {
        return (vec![0, 0, 0, 255], 1, 1);
    }
    let scale = (max_w as f64 / width as f64)
        .min(max_h as f64 / height as f64)
        .min(1.0);
    let tw = ((width as f64 * scale).round() as u32).clamp(1, max_w);
    let th = ((height as f64 * scale).round() as u32).clamp(1, max_h);
    let mut rgba = vec![0u8; (tw as usize) * (th as usize) * 4];
    let w = width as usize;
    let h = height as usize;

    for ty in 0..th {
        let sy0 = ((ty as u64 * height as u64) / th as u64) as usize;
        let sy1 = ((((ty + 1) as u64 * height as u64) / th as u64) as usize)
            .max(sy0 + 1)
            .min(h);
        for tx in 0..tw {
            let sx0 = ((tx as u64 * width as u64) / tw as u64) as usize;
            let sx1 = ((((tx + 1) as u64 * width as u64) / tw as u64) as usize)
                .max(sx0 + 1)
                .min(w);
            let out_idx = ((ty as usize) * (tw as usize) + (tx as usize)) * 4;
            if show_selection {
                // Box-average subsample so thin lines remain visible in the grayscale preview
                let mut sum: u32 = 0;
                let mut cnt: u32 = 0;
                let step_y = ((sy1 - sy0) / 3).max(1);
                let step_x = ((sx1 - sx0) / 3).max(1);
                let mut sy = sy0;
                while sy < sy1 {
                    let row = sy * w;
                    let mut sx = sx0;
                    while sx < sx1 {
                        if let Some(&v) = mask.get(row + sx) {
                            sum += v as u32;
                            cnt += 1;
                        }
                        sx += step_x;
                    }
                    sy += step_y;
                }
                let v = if cnt > 0 { (sum / cnt) as u8 } else { 0 };
                rgba[out_idx] = v;
                rgba[out_idx + 1] = v;
                rgba[out_idx + 2] = v;
                rgba[out_idx + 3] = 255;
            } else {
                let sy = (sy0 + sy1) / 2;
                let sx = (sx0 + sx1) / 2;
                let argb = pixels.get(sy * w + sx).copied().unwrap_or(0);
                let a = ((argb >> 24) & 0xff) as u32;
                let r = ((argb >> 16) & 0xff) as u32;
                let g = ((argb >> 8) & 0xff) as u32;
                let b = (argb & 0xff) as u32;
                // Composite over subtle checkerboard so transparency is readable
                let checker = if ((tx / 6) + (ty / 6)) % 2 == 0 {
                    216u32
                } else {
                    184u32
                };
                rgba[out_idx] = ((r * a + checker * (255 - a) + 127) / 255) as u8;
                rgba[out_idx + 1] = ((g * a + checker * (255 - a) + 127) / 255) as u8;
                rgba[out_idx + 2] = ((b * a + checker * (255 - a) + 127) / 255) as u8;
                rgba[out_idx + 3] = 255;
            }
        }
    }

    (rgba, tw, th)
}

/// Extract representative color(s) and centroid from the current selection mask, used both to
/// seed Color Range when opened with an active selection and to power Magic Wand's
/// "Select Similar Color (with automatic fringe inclusion)".
pub fn extract_selection_dominant_sample(
    width: u32,
    height: u32,
    pixels: &[u32],
    selection_mask: &[u8],
) -> Option<ColorRangeSample> {
    let w = width as usize;
    let h = height as usize;
    let len = w.saturating_mul(h);
    if len == 0 || pixels.len() != len || selection_mask.len() != len {
        return None;
    }

    let mut interior = Vec::new();
    let mut fallback = Vec::new();
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let i = row + x;
            let cov = selection_mask[i];
            if cov == 0 {
                continue;
            }
            fallback.push(i);
            if cov >= 128 {
                let px = pixels[i];
                let top = y == 0
                    || (selection_mask[i - w] >= 128 && argb_chebyshev(px, pixels[i - w]) <= 16);
                let bot = y + 1 == h
                    || (selection_mask[i + w] >= 128 && argb_chebyshev(px, pixels[i + w]) <= 16);
                let left = x == 0
                    || (selection_mask[i - 1] >= 128 && argb_chebyshev(px, pixels[i - 1]) <= 16);
                let right = x + 1 == w
                    || (selection_mask[i + 1] >= 128 && argb_chebyshev(px, pixels[i + 1]) <= 16);
                if top && bot && left && right {
                    interior.push(i);
                }
            }
        }
    }
    let indices = if !interior.is_empty() {
        &interior
    } else if !fallback.is_empty() {
        &fallback
    } else {
        return None;
    };

    // Quantize to 6-bit per channel for fast mode finding, tracking exact centroid & RGB sum.
    let mut buckets: HashMap<u32, (u64, u64, u64, u64, u64, u64, u64)> = HashMap::new();
    for &i in indices {
        let argb = pixels[i];
        let a = (argb >> 24) & 0xff;
        let key = if a == 0 {
            0
        } else {
            let r = (argb >> 16) & 0xff;
            let g = (argb >> 8) & 0xff;
            let b = argb & 0xff;
            0x0100_0000 | ((r >> 2) << 12) | ((g >> 2) << 6) | (b >> 2)
        };
        let x = (i % w) as u64;
        let y = (i / w) as u64;
        let entry = buckets.entry(key).or_insert((0, 0, 0, 0, 0, 0, 0));
        entry.0 += 1;
        entry.1 += a as u64;
        entry.2 += ((argb >> 16) & 0xff) as u64;
        entry.3 += ((argb >> 8) & 0xff) as u64;
        entry.4 += (argb & 0xff) as u64;
        entry.5 += x;
        entry.6 += y;
    }

    let best = buckets.into_values().max_by_key(|v| v.0)?;
    let cnt = best.0.max(1);
    let a = (best.1 / cnt).min(255) as u32;
    let r = (best.2 / cnt).min(255) as u32;
    let g = (best.3 / cnt).min(255) as u32;
    let b = (best.4 / cnt).min(255) as u32;
    let argb = if a == 0 {
        0
    } else {
        (a << 24) | (r << 16) | (g << 8) | b
    };
    Some(ColorRangeSample {
        argb,
        x: best.5 as f32 / cnt as f32,
        y: best.6 as f32 / cnt as f32,
    })
}

#[inline]
fn argb_chebyshev(a: u32, b: u32) -> u8 {
    let aa = (a >> 24) & 0xff;
    let ba = (b >> 24) & 0xff;
    if aa == 0 && ba == 0 {
        return 0;
    }
    let da = aa.abs_diff(ba);
    let dr = ((a >> 16) & 0xff).abs_diff((b >> 16) & 0xff);
    let dg = ((a >> 8) & 0xff).abs_diff((b >> 8) & 0xff);
    let db = (a & 0xff).abs_diff(b & 0xff);
    da.max(dr).max(dg).max(db) as u8
}

#[inline]
fn rgb_chebyshev(a: u32, b: u32) -> u8 {
    let dr = ((a >> 16) & 0xff).abs_diff((b >> 16) & 0xff);
    let dg = ((a >> 8) & 0xff).abs_diff((b >> 8) & 0xff);
    let db = (a & 0xff).abs_diff(b & 0xff);
    dr.max(dg).max(db) as u8
}

/// Magic Wand "Select Same Color (with automatic fringe inclusion)":
/// 1. Extracts core representative color cluster(s) from the current selection mask
///    (preferring strictly interior pixels so any 1px lineart bleed from prior wand expansion
///    cannot contaminate the target color).
/// 2. Selects all matching pixels across the entire canvas (non-contiguous).
/// 3. Automatically traces and includes anti-aliased / feathered fringe pixels (毛边)
///    around every matched region via linear color unmixing & alpha-ramp detection, without
///    bleeding into solid lineart or unrelated adjacent colors.
pub fn select_similar_color_with_fringe(
    width: u32,
    height: u32,
    pixels: &[u32],
    current_selection: &[u8],
    tolerance: u8,
) -> Option<Vec<u8>> {
    let w = width as usize;
    let h = height as usize;
    let len = w.saturating_mul(h);
    if len == 0 || pixels.len() != len || current_selection.len() != len {
        return None;
    }

    // 1. Collect color-homogeneous strictly interior pixels (all in-bounds 4-neighbors
    //    must be selected AND within color tolerance of the pixel itself). This cleanly
    //    excludes any 1px lineart/border bleed from prior wand expansion, even along
    //    canvas edges (x=0, y=0, x=w-1, y=h-1).
    let homo_tol = tolerance.max(16);
    let mut interior = Vec::new();
    let mut fallback = Vec::new();
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let i = row + x;
            let cov = current_selection[i];
            if cov == 0 {
                continue;
            }
            fallback.push(i);
            if cov >= 128 {
                let px = pixels[i];
                let ok_top = y == 0
                    || (current_selection[i - w] >= 128
                        && argb_chebyshev(px, pixels[i - w]) <= homo_tol);
                let ok_bot = y + 1 == h
                    || (current_selection[i + w] >= 128
                        && argb_chebyshev(px, pixels[i + w]) <= homo_tol);
                let ok_left = x == 0
                    || (current_selection[i - 1] >= 128
                        && argb_chebyshev(px, pixels[i - 1]) <= homo_tol);
                let ok_right = x + 1 == w
                    || (current_selection[i + 1] >= 128
                        && argb_chebyshev(px, pixels[i + 1]) <= homo_tol);
                if ok_top && ok_bot && ok_left && ok_right {
                    interior.push(i);
                }
            }
        }
    }
    let sample_indices = if !interior.is_empty() {
        &interior
    } else if !fallback.is_empty() {
        &fallback
    } else {
        return None;
    };

    // Histogram quantized colors (6-bit/ch) to cluster representative target colors.
    let mut hist: HashMap<u32, (u64, u64, u64, u64, u64)> = HashMap::new();
    let mut total_count: u64 = 0;
    let mut transparent_count: u64 = 0;
    for &i in sample_indices {
        let argb = pixels[i];
        let a = (argb >> 24) & 0xff;
        total_count += 1;
        if a == 0 {
            transparent_count += 1;
            continue;
        }
        let r = (argb >> 16) & 0xff;
        let g = (argb >> 8) & 0xff;
        let b = argb & 0xff;
        let key = ((a >> 2) << 18) | ((r >> 2) << 12) | ((g >> 2) << 6) | (b >> 2);
        let e = hist.entry(key).or_insert((0, 0, 0, 0, 0));
        e.0 += 1;
        e.1 += a as u64;
        e.2 += r as u64;
        e.3 += g as u64;
        e.4 += b as u64;
    }

    let mut ranked: Vec<(u64, u32)> = hist
        .into_values()
        .map(|(cnt, sa, sr, sg, sb)| {
            let a = (sa / cnt).min(255) as u32;
            let r = (sr / cnt).min(255) as u32;
            let g = (sg / cnt).min(255) as u32;
            let b = (sb / cnt).min(255) as u32;
            (cnt, (a << 24) | (r << 16) | (g << 8) | b)
        })
        .collect();
    ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0));

    let cluster_tol = tolerance.max(8);
    let mut targets: Vec<(u64, u32)> = Vec::new();
    for (cnt, argb) in ranked {
        if let Some(existing) = targets
            .iter_mut()
            .find(|(_, t)| argb_chebyshev(*t, argb) <= cluster_tol)
        {
            existing.0 += cnt;
        } else if targets.len() < 12 {
            targets.push((cnt, argb));
        }
    }
    // Drop tiny edge-noise clusters (< 2% and < 20 px), always preserving the dominant color.
    let min_keep = ((total_count as f64 * 0.02).ceil() as u64).min(20);
    if targets.len() > 1 {
        let primary = targets[0];
        targets.retain(|&(cnt, _)| cnt >= min_keep);
        if targets.is_empty() {
            targets.push(primary);
        }
    }
    if transparent_count > 0 && (targets.is_empty() || transparent_count * 20 >= total_count) {
        targets.push((transparent_count, 0x0000_0000));
    }
    if targets.is_empty() {
        return None;
    }

    let target_colors: Vec<u32> = targets.into_iter().map(|(_, c)| c).collect();

    // 2. Global non-contiguous core match across the whole canvas.
    let mut out_mask = vec![0u8; len];
    let mut owner_target = vec![u8::MAX; len];
    let mut any_core = false;

    for (i, &px) in pixels.iter().enumerate() {
        let mut best_idx = u8::MAX;
        let mut best_dist = u8::MAX;
        for (ti, &tc) in target_colors.iter().enumerate() {
            let d = argb_chebyshev(px, tc);
            if d <= tolerance && d < best_dist {
                best_dist = d;
                best_idx = ti as u8;
                if d == 0 {
                    break;
                }
            }
        }
        if best_idx != u8::MAX {
            out_mask[i] = 255;
            owner_target[i] = best_idx;
            any_core = true;
        }
    }
    if !any_core {
        return None;
    }

    // 3. Automatic anti-aliased / feathered fringe inclusion (毛边自动包含).
    // Multi-layer outward frontier (up to 4px deep) using exact linear color unmixing
    // for opaque anti-aliased edges and RGB-matched alpha inclusion for transparent fringes.
    const MAX_FRINGE_DEPTH: u8 = 4;
    let mut visited = vec![0u8; len]; // 0 = unvisited, 1 = core, 2 = fringe
    for i in 0..len {
        if out_mask[i] == 255 {
            visited[i] = 1;
        }
    }

    struct FringeNode {
        idx: usize,
        target_idx: u8,
        depth: u8,
        prev_t: f32,
    }
    let mut queue: VecDeque<FringeNode> = VecDeque::new();

    // Seed frontier with all unmatched 8-connected neighbors of core pixels.
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let i = row + x;
            if visited[i] != 0 {
                continue;
            }
            let mut adj_target = u8::MAX;
            let mut min_d = u8::MAX;
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(h - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            for ny in y0..=y1 {
                let nrow = ny * w;
                for nx in x0..=x1 {
                    let j = nrow + nx;
                    if visited[j] == 1 {
                        let ti = owner_target[j];
                        let d = argb_chebyshev(pixels[i], target_colors[ti as usize]);
                        if d < min_d {
                            min_d = d;
                            adj_target = ti;
                        }
                    }
                }
            }
            if adj_target != u8::MAX {
                visited[i] = 2;
                queue.push_back(FringeNode {
                    idx: i,
                    target_idx: adj_target,
                    depth: 1,
                    prev_t: 0.0,
                });
            }
        }
    }

    let perp_tol = (tolerance as f32 * 0.6 + 12.0).clamp(14.0, 48.0);

    while let Some(node) = queue.pop_front() {
        let i = node.idx;
        let px = pixels[i];
        let base = target_colors[node.target_idx as usize];
        let px_a = ((px >> 24) & 0xff) as u8;
        let base_a = ((base >> 24) & 0xff) as u8;

        let eval = evaluate_fringe_pixel(
            i,
            w,
            h,
            pixels,
            &out_mask,
            &owner_target,
            node.target_idx,
            px,
            px_a,
            base,
            base_a,
            tolerance,
            perp_tol,
            node.depth,
            node.prev_t,
        );

        let Some((coverage, next_t)) = eval else {
            continue;
        };
        if coverage == 0 {
            continue;
        }
        if coverage > out_mask[i] {
            out_mask[i] = coverage;
            owner_target[i] = node.target_idx;
        }

        if node.depth < MAX_FRINGE_DEPTH && next_t < 0.85 {
            let x = i % w;
            let y = i / w;
            let mut push_neighbor = |j: usize| {
                if visited[j] == 0 {
                    visited[j] = 2;
                    queue.push_back(FringeNode {
                        idx: j,
                        target_idx: node.target_idx,
                        depth: node.depth + 1,
                        prev_t: next_t,
                    });
                }
            };
            if x > 0 {
                push_neighbor(i - 1);
            }
            if x + 1 < w {
                push_neighbor(i + 1);
            }
            if y > 0 {
                push_neighbor(i - w);
            }
            if y + 1 < h {
                push_neighbor(i + w);
            }
        }
    }

    Some(out_mask)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_fringe_pixel(
    i: usize,
    w: usize,
    h: usize,
    pixels: &[u32],
    out_mask: &[u8],
    owner_target: &[u8],
    target_idx: u8,
    px: u32,
    px_a: u8,
    base: u32,
    base_a: u8,
    tolerance: u8,
    perp_tol: f32,
    depth: u8,
    prev_t: f32,
) -> Option<(u8, f32)> {
    // Case A: Transparent target -> include semi-transparent backing edge.
    if base_a == 0 {
        if px_a == 255 {
            return None;
        }
        let t = px_a as f32 / 255.0;
        if depth > 1 && t <= prev_t {
            return None;
        }
        let cov = ((1.0 - t).powf(0.85) * 255.0).round().clamp(1.0, 255.0) as u8;
        return Some((cov, t));
    }

    // Case B: Opaque target, semi-transparent edge pixel (anti-aliased shape on transparent canvas).
    if px_a == 0 {
        return None;
    }
    if px_a < 255 {
        let rgb_d = rgb_chebyshev(px, base);
        let full_d = tolerance.saturating_add(20);
        let fade_d = tolerance.saturating_add(56);
        if rgb_d <= full_d {
            // Pure same-color semi-transparent fringe -> full selection so recolor/delete leaves zero halo.
            let t = 1.0 - (px_a as f32 / 255.0);
            return Some((255, t));
        } else if rgb_d < fade_d {
            let f = 1.0 - (rgb_d - full_d) as f32 / (fade_d - full_d).max(1) as f32;
            let cov = (f * 255.0).round().clamp(1.0, 255.0) as u8;
            let t = 1.0 - f * (px_a as f32 / 255.0);
            return Some((cov, t));
        }
        return None;
    }

    // Case C: Both base and pixel are opaque -> linear color unmixing along local contrast slope.
    // Find the opposing color `L` (e.g. lineart or adjacent flat color) by climbing RGB distance
    // away from `base` starting at `i` (up to 4 steps).
    let d_self = rgb_chebyshev(px, base);
    let mut pos = i;
    let mut peak_d = d_self;
    let mut ridge_color = px;
    let mut stepped_away = false;

    for _ in 0..4 {
        let cx = pos % w;
        let cy = pos / w;
        let y0 = cy.saturating_sub(1);
        let y1 = (cy + 1).min(h - 1);
        let x0 = cx.saturating_sub(1);
        let x1 = (cx + 1).min(w - 1);
        let mut best_next = pos;
        let mut best_d = peak_d;
        for ny in y0..=y1 {
            let nrow = ny * w;
            for nx in x0..=x1 {
                let j = nrow + nx;
                if j == pos || (out_mask[j] == 255 && owner_target[j] == target_idx) {
                    continue;
                }
                let c = pixels[j];
                if (c >> 24) & 0xff != 255 {
                    continue;
                }
                let d = rgb_chebyshev(c, base);
                if d > best_d {
                    best_d = d;
                    best_next = j;
                }
            }
        }
        if best_next == pos {
            break;
        }
        pos = best_next;
        peak_d = best_d;
        ridge_color = pixels[pos];
        stepped_away = true;
    }

    // If `i` is already at a local plateau with no strictly higher-contrast neighbor beyond it,
    // it is the solid opposing color itself (not an anti-aliased transition slope).
    if !stepped_away {
        return None;
    }

    let br = ((base >> 16) & 0xff) as f32;
    let bg = ((base >> 8) & 0xff) as f32;
    let bb = (base & 0xff) as f32;

    let lr = ((ridge_color >> 16) & 0xff) as f32;
    let lg = ((ridge_color >> 8) & 0xff) as f32;
    let lb = (ridge_color & 0xff) as f32;

    let pr = ((px >> 16) & 0xff) as f32;
    let pg = ((px >> 8) & 0xff) as f32;
    let pb = (px & 0xff) as f32;

    let ux = lr - br;
    let uy = lg - bg;
    let uz = lb - bb;
    let u_len_sq = ux * ux + uy * uy + uz * uz;
    if u_len_sq < 64.0 {
        return None;
    }

    let vx = pr - br;
    let vy = pg - bg;
    let vz = pb - bb;
    let t = (vx * ux + vy * uy + vz * uz) / u_len_sq;
    if t <= 0.0 || t >= 0.94 || (depth > 1 && t <= prev_t + 0.02) {
        return None;
    }

    let ex = (vx - t * ux).abs();
    let ey = (vy - t * uy).abs();
    let ez = (vz - t * uz).abs();
    let perp = ex.max(ey).max(ez);
    if perp > perp_tol {
        return None;
    }

    // Also verify gradient direction faces outward from the selected core (don't climb back
    // over a thin hairline onto the opposite side).
    let x = i % w;
    let y = i / w;
    let mut core_dx = 0i32;
    let mut core_dy = 0i32;
    let mut grad_dx = 0i32;
    let mut grad_dy = 0i32;
    for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
        let nrow = ny * w;
        for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
            let j = nrow + nx;
            if j == i {
                continue;
            }
            let dx = nx as i32 - x as i32;
            let dy = ny as i32 - y as i32;
            if out_mask[j] == 255 {
                core_dx += dx;
                core_dy += dy;
            }
            let d = rgb_chebyshev(pixels[j], base) as i32 - d_self as i32;
            grad_dx += dx * d;
            grad_dy += dy * d;
        }
    }
    if (core_dx != 0 || core_dy != 0) && (core_dx * grad_dx + core_dy * grad_dy > 0) {
        return None;
    }

    let mut cov = ((1.0 - t).powf(0.85) * 255.0).round().clamp(1.0, 255.0) as u8;
    // If the opposing ridge belongs to another selected target color, the fringe is a blend
    // between two selected colors and should be 100% selected with no seam.
    if out_mask[pos] == 255 && owner_target[pos] != target_idx {
        cov = 255;
    }
    Some((cov, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba_px(r: u8, g: u8, b: u8, a: u8) -> u32 {
        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    #[test]
    fn color_range_sampled_colors_add_subtract_and_invert() {
        let red = rgba_px(220, 40, 40, 255);
        let blue = rgba_px(40, 80, 220, 255);
        let green = rgba_px(40, 200, 70, 255);
        // 3x1 image: [red, blue, green]
        let pixels = vec![red, blue, green];

        let mut params = ColorRangeParams {
            mode: ColorRangeMode::SampledColors,
            fuzziness: 40,
            samples: vec![ColorRangeSample {
                argb: red,
                x: 0.0,
                y: 0.0,
            }],
            ..Default::default()
        };
        let mask = compute_color_range_mask(3, 1, &pixels, &params);
        assert_eq!(mask[0], 255);
        assert_eq!(mask[1], 0);
        assert_eq!(mask[2], 0);

        // Add blue sample (+)
        params.samples.push(ColorRangeSample {
            argb: blue,
            x: 1.0,
            y: 0.0,
        });
        let mask2 = compute_color_range_mask(3, 1, &pixels, &params);
        assert_eq!(mask2[0], 255);
        assert_eq!(mask2[1], 255);
        assert_eq!(mask2[2], 0);

        // Subtract blue sample (-)
        params.exclusions.push(ColorRangeSample {
            argb: blue,
            x: 1.0,
            y: 0.0,
        });
        let mask3 = compute_color_range_mask(3, 1, &pixels, &params);
        assert_eq!(mask3[0], 255);
        assert_eq!(mask3[1], 0);
        assert_eq!(mask3[2], 0);

        // Invert
        params.invert = true;
        let mask4 = compute_color_range_mask(3, 1, &pixels, &params);
        assert_eq!(mask4[0], 0);
        assert_eq!(mask4[1], 255);
        assert_eq!(mask4[2], 255);
    }

    #[test]
    fn color_range_localized_clusters_limits_spatial_extent() {
        let blue = rgba_px(50, 110, 230, 255);
        // 20x1 all-blue strip, sample at x=0 with small localized range
        let pixels = vec![blue; 20];
        let params = ColorRangeParams {
            mode: ColorRangeMode::SampledColors,
            fuzziness: 40,
            localized_clusters: true,
            localized_range: 25,
            samples: vec![ColorRangeSample {
                argb: blue,
                x: 0.0,
                y: 0.0,
            }],
            ..Default::default()
        };
        let mask = compute_color_range_mask(20, 1, &pixels, &params);
        assert_eq!(mask[0], 255);
        assert_eq!(mask[19], 0);
    }

    #[test]
    fn color_range_presets_match_channels_and_tones() {
        let pixels = vec![
            rgba_px(255, 0, 0, 255),     // pure red
            rgba_px(0, 255, 0, 255),     // pure green
            rgba_px(0, 0, 255, 255),     // pure blue
            rgba_px(255, 255, 255, 255), // highlight white
            rgba_px(10, 10, 10, 255),    // shadow black
            rgba_px(228, 178, 148, 255), // skin tone
        ];

        let reds = compute_color_range_mask(
            6,
            1,
            &pixels,
            &ColorRangeParams {
                mode: ColorRangeMode::Reds,
                ..Default::default()
            },
        );
        assert_eq!(reds[0], 255);
        assert_eq!(reds[1], 0);
        assert_eq!(reds[2], 0);
        assert_eq!(reds[3], 0);

        let highlights = compute_color_range_mask(
            6,
            1,
            &pixels,
            &ColorRangeParams {
                mode: ColorRangeMode::Highlights,
                fuzziness: 10,
                range_min: 200,
                ..Default::default()
            },
        );
        assert_eq!(highlights[3], 255);
        assert_eq!(highlights[4], 0);

        let shadows = compute_color_range_mask(
            6,
            1,
            &pixels,
            &ColorRangeParams {
                mode: ColorRangeMode::Shadows,
                fuzziness: 10,
                range_max: 50,
                ..Default::default()
            },
        );
        assert_eq!(shadows[4], 255);
        assert_eq!(shadows[3], 0);

        let skin = compute_color_range_mask(
            6,
            1,
            &pixels,
            &ColorRangeParams {
                mode: ColorRangeMode::SkinTones,
                fuzziness: 40,
                ..Default::default()
            },
        );
        assert!(
            skin[5] > 180,
            "expected skin pixel selected, got {}",
            skin[5]
        );
        assert_eq!(skin[2], 0, "pure blue should not be selected as skin");
    }

    #[test]
    fn select_similar_color_selects_all_islands_and_includes_aa_fringe_without_lineart() {
        // 16x8 canvas:
        // Left island x=1..=4, y=1..=6 is blue (60, 120, 240)
        // Anti-aliased fringe at x=5 (50% mix of blue & black lineart: 30, 60, 120)
        // Solid black lineart at x=6..=7 (0, 0, 0)
        // Anti-aliased fringe at x=8 (50% mix of blue & black: 30, 60, 120)
        // Right island x=9..=12, y=1..=6 is same blue (60, 120, 240)
        // Unrelated solid red at x=13..=15 (220, 30, 30)
        let w = 16usize;
        let h = 8usize;
        let blue = rgba_px(60, 120, 240, 255);
        let aa_fringe = rgba_px(30, 60, 120, 255);
        let black = rgba_px(0, 0, 0, 255);
        let red = rgba_px(220, 30, 30, 255);
        let mut pixels = vec![black; w * h];
        for y in 1..=6 {
            for x in 1..=4 {
                pixels[y * w + x] = blue;
            }
            pixels[y * w + 5] = aa_fringe;
            pixels[y * w + 8] = aa_fringe;
            for x in 9..=12 {
                pixels[y * w + x] = blue;
            }
            for x in 13..=15 {
                pixels[y * w + x] = red;
            }
        }

        // Initial selection: only the left blue island (plus 1px leaked black border like old wand)
        let mut initial_sel = vec![0u8; w * h];
        for y in 1..=6 {
            for x in 1..=5 {
                initial_sel[y * w + x] = 255;
            }
        }

        let result =
            select_similar_color_with_fringe(w as u32, h as u32, &pixels, &initial_sel, 12)
                .expect("should produce mask");

        // Both left and right blue islands are 100% selected!
        assert_eq!(result[3 * w + 2], 255);
        assert_eq!(result[3 * w + 10], 255);
        // Both anti-aliased fringe columns are automatically included with soft coverage!
        assert!(
            result[3 * w + 5] > 100 && result[3 * w + 5] < 255,
            "left AA fringe should be softly included, got {}",
            result[3 * w + 5]
        );
        assert!(
            result[3 * w + 8] > 100 && result[3 * w + 8] < 255,
            "right AA fringe should be softly included, got {}",
            result[3 * w + 8]
        );
        // Solid black lineart stays untouched!
        assert_eq!(
            result[3 * w + 6],
            0,
            "solid black lineart must not be selected"
        );
        assert_eq!(
            result[3 * w + 7],
            0,
            "solid black lineart must not be selected"
        );
        // Unrelated solid red stays untouched!
        assert_eq!(result[3 * w + 14], 0, "unrelated red must not be selected");
    }

    #[test]
    fn select_similar_color_includes_semitransparent_fringe_on_transparency() {
        let w = 8usize;
        let h = 4usize;
        let blue = rgba_px(50, 140, 240, 255);
        let semi_blue = rgba_px(50, 140, 240, 96);
        let mut pixels = vec![0u32; w * h];
        // Island 1: x=1..=2, fringe at x=3
        // Island 2: x=6, fringe at x=5
        for y in 1..=2 {
            pixels[y * w + 1] = blue;
            pixels[y * w + 2] = blue;
            pixels[y * w + 3] = semi_blue;
            pixels[y * w + 5] = semi_blue;
            pixels[y * w + 6] = blue;
        }
        let mut initial_sel = vec![0u8; w * h];
        initial_sel[1 * w + 1] = 255;
        initial_sel[1 * w + 2] = 255;

        let result =
            select_similar_color_with_fringe(w as u32, h as u32, &pixels, &initial_sel, 10)
                .expect("should produce mask");

        assert_eq!(result[1 * w + 1], 255);
        assert_eq!(result[1 * w + 6], 255);
        assert_eq!(
            result[1 * w + 3],
            255,
            "semi-transparent fringe should be included"
        );
        assert_eq!(
            result[1 * w + 5],
            255,
            "island 2 semi-transparent fringe should be included"
        );
        assert_eq!(
            result[1 * w + 4],
            0,
            "pure transparent gap must stay unselected"
        );
    }
}
