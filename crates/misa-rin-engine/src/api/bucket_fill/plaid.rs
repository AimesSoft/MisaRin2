//! Procedural tartan / JK plaid fabric texture generator for the bucket fill tool.
//!
//! Renders seamless, arbitrarily rotated plaid patterns with:
//! - Configurable warp (vertical) and weft (horizontal) bands ordered with fine accent lines on top;
//! - 2x2 textile twill weave modulation or clean cel-shaded 50/50 weave;
//! - Three color modes: `PresetFull`, `TransparentOverlay`, and `ForegroundDerived` (HSL palette derivation);
//! - Adaptive subpixel supersampling (1x / 2x2 RGSS / 3x3 / 4x4) for crisp, flicker-free lines at any angle;
//! - Shared RGBA8 preview renderer so host UI thumbnails and live previews match canvas output 1:1.

use std::f32::consts::PI;

pub const PLAID_MIN_TILE_SIZE: f32 = 16.0;
pub const PLAID_MAX_TILE_SIZE: f32 = 512.0;
pub const PLAID_DEFAULT_TILE_SIZE: f32 = 96.0;

pub const PLAID_MIN_ANGLE_DEG: f32 = -180.0;
pub const PLAID_MAX_ANGLE_DEG: f32 = 180.0;
pub const PLAID_DEFAULT_ANGLE_DEG: f32 = 0.0;

/// How plaid colors are sourced and composited against the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaidColorMode {
    /// Opaque full-coverage plaid using the pattern's preset palette.
    #[default]
    PresetFull,
    /// Fully transparent base; renders only warp/weft bands, accent lines and darkened intersections.
    TransparentOverlay,
    /// Derives a harmonious tonal JK plaid palette in HSL space from the active foreground color.
    ForegroundDerived,
}

/// Semantic role of a single stripe band in a plaid recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaidBandRole {
    #[default]
    Primary,
    Secondary,
    Accent,
}

/// Which weave axis (or both) a band runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaidBandAxis {
    #[default]
    Both,
    /// Vertical stripes (distributed along local `u`).
    Warp,
    /// Horizontal stripes (distributed along local `v`).
    Weft,
}

/// A normalized stripe definition within a single plaid tile `[0.0, 1.0)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaidBand {
    /// Normalized center position in `[0.0, 1.0)`.
    pub center: f32,
    /// Normalized width proportion in `0.0..=1.0`.
    pub width: f32,
    pub role: PlaidBandRole,
    /// Band opacity in `0.0..=1.0`.
    pub opacity: f32,
    pub axis: PlaidBandAxis,
}

impl PlaidBand {
    #[inline]
    pub const fn new(
        center: f32,
        width: f32,
        role: PlaidBandRole,
        opacity: f32,
        axis: PlaidBandAxis,
    ) -> Self {
        Self {
            center,
            width,
            role,
            opacity,
            axis,
        }
    }
}

/// Classic tartan band recipe used as the default when `PlaidPattern::bands` is empty.
pub fn default_plaid_bands() -> Vec<PlaidBand> {
    vec![
        PlaidBand::new(0.25, 0.24, PlaidBandRole::Primary, 0.88, PlaidBandAxis::Both),
        PlaidBand::new(0.72, 0.14, PlaidBandRole::Secondary, 0.78, PlaidBandAxis::Both),
        PlaidBand::new(0.0, 0.08, PlaidBandRole::Secondary, 0.72, PlaidBandAxis::Both),
        PlaidBand::new(0.25, 0.025, PlaidBandRole::Accent, 0.95, PlaidBandAxis::Both),
        PlaidBand::new(0.72, 0.018, PlaidBandRole::Accent, 0.90, PlaidBandAxis::Both),
    ]
}

/// Procedural plaid pattern configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaidPattern {
    /// Repeat period in pixels (`16.0..=512.0`, default `96.0`).
    pub tile_size: f32,
    /// Clockwise rotation in degrees (`-180.0..=180.0`, default `0.0`).
    pub angle_deg: f32,
    /// Pattern alignment origin X in canvas pixel coordinates.
    pub origin_x: f32,
    /// Pattern alignment origin Y in canvas pixel coordinates.
    pub origin_y: f32,
    /// Base cloth color in straight ARGB (`0xAARRGGBB`).
    pub base_color: u32,
    /// Primary broad band color in straight ARGB (`0xAARRGGBB`).
    pub primary_color: u32,
    /// Secondary band color in straight ARGB (`0xAARRGGBB`).
    pub secondary_color: u32,
    /// Fine accent line color in straight ARGB (`0xAARRGGBB`).
    pub accent_color: u32,
    pub color_mode: PlaidColorMode,
    /// Enables 2x2 diagonal textile twill weave shading (default `true`).
    pub twill_enabled: bool,
    /// Stripe bands. If empty, a classic tartan layout is used automatically.
    pub bands: Vec<PlaidBand>,
}

impl Default for PlaidPattern {
    fn default() -> Self {
        Self {
            tile_size: PLAID_DEFAULT_TILE_SIZE,
            angle_deg: PLAID_DEFAULT_ANGLE_DEG,
            origin_x: 0.0,
            origin_y: 0.0,
            base_color: 0xff8b_1e2d,
            primary_color: 0xff1e_2d42,
            secondary_color: 0xff1f_4d36,
            accent_color: 0xffe8_c96b,
            color_mode: PlaidColorMode::PresetFull,
            twill_enabled: true,
            bands: default_plaid_bands(),
        }
    }
}

impl PlaidPattern {
    /// Returns a sanitized copy with finite clamped parameters.
    pub fn sanitized(&self) -> Self {
        let tile_size = if self.tile_size.is_finite() {
            self.tile_size
                .clamp(PLAID_MIN_TILE_SIZE, PLAID_MAX_TILE_SIZE)
        } else {
            PLAID_DEFAULT_TILE_SIZE
        };
        let angle_deg = if self.angle_deg.is_finite() {
            self.angle_deg
                .clamp(PLAID_MIN_ANGLE_DEG, PLAID_MAX_ANGLE_DEG)
        } else {
            PLAID_DEFAULT_ANGLE_DEG
        };
        let origin_x = if self.origin_x.is_finite() {
            self.origin_x
        } else {
            0.0
        };
        let origin_y = if self.origin_y.is_finite() {
            self.origin_y
        } else {
            0.0
        };
        let bands = self
            .bands
            .iter()
            .filter_map(|band| {
                let width = if band.width.is_finite() {
                    band.width.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let opacity = if band.opacity.is_finite() {
                    band.opacity.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if width <= 0.0 || opacity <= 0.0 {
                    return None;
                }
                let center = if band.center.is_finite() {
                    band.center.rem_euclid(1.0)
                } else {
                    0.0
                };
                Some(PlaidBand {
                    center,
                    width,
                    role: band.role,
                    opacity,
                    axis: band.axis,
                })
            })
            .collect();

        Self {
            tile_size,
            angle_deg,
            origin_x,
            origin_y,
            base_color: self.base_color,
            primary_color: self.primary_color,
            secondary_color: self.secondary_color,
            accent_color: self.accent_color,
            color_mode: self.color_mode,
            twill_enabled: self.twill_enabled,
            bands,
        }
    }

    /// Precomputes trig, yarn pitch, ordered bands and resolved palette for fast pixel sampling.
    pub fn prepare(&self, foreground_argb: u32) -> PreparedPlaid {
        PreparedPlaid::from_pattern(self, foreground_argb)
    }
}

#[derive(Debug, Clone, Copy)]
struct PreparedBand {
    center: f32,
    half_width: f32,
    role: PlaidBandRole,
    opacity: f32,
    axis: PlaidBandAxis,
}

/// Precomputed plaid sampler ready for tight per-pixel evaluation.
#[derive(Debug, Clone)]
pub struct PreparedPlaid {
    tile_size: f32,
    inv_tile_size: f32,
    cos_a: f32,
    sin_a: f32,
    origin_x: f32,
    origin_y: f32,
    inv_yarn_step: f32,
    color_mode: PlaidColorMode,
    twill_enabled: bool,
    fallback_base_argb: u32,
    bound_foreground_argb: Option<u32>,
    base_rgba: [f32; 4],
    primary_rgba: [f32; 4],
    secondary_rgba: [f32; 4],
    accent_rgba: [f32; 4],
    bands: Vec<PreparedBand>,
}

impl PreparedPlaid {
    /// Builds a prepared plaid sampler from `pattern` and an optional `foreground_argb`.
    pub fn from_pattern(pattern: &PlaidPattern, foreground_argb: u32) -> Self {
        let p = pattern.sanitized();
        let angle_rad = p.angle_deg * (PI / 180.0);
        let cos_a = angle_rad.cos();
        let sin_a = angle_rad.sin();
        let yarn_step = (p.tile_size / 42.0).clamp(1.5, 3.5);

        let raw_bands = if p.bands.is_empty() {
            default_plaid_bands()
        } else {
            p.bands
        };

        // Keep original ordering within layers while ensuring fine Accent lines sit above wider bands.
        let mut bands = Vec::with_capacity(raw_bands.len());
        for band in raw_bands
            .iter()
            .filter(|b| !matches!(b.role, PlaidBandRole::Accent))
        {
            bands.push(PreparedBand {
                center: band.center.rem_euclid(1.0),
                half_width: (band.width * 0.5).clamp(0.0, 0.5),
                role: band.role,
                opacity: band.opacity.clamp(0.0, 1.0),
                axis: band.axis,
            });
        }
        for band in raw_bands
            .iter()
            .filter(|b| matches!(b.role, PlaidBandRole::Accent))
        {
            bands.push(PreparedBand {
                center: band.center.rem_euclid(1.0),
                half_width: (band.width * 0.5).clamp(0.0, 0.5),
                role: band.role,
                opacity: band.opacity.clamp(0.0, 1.0),
                axis: band.axis,
            });
        }

        let (base_argb, primary_argb, secondary_argb, accent_argb, bound_fg) = match p.color_mode {
            PlaidColorMode::PresetFull => (
                0xff00_0000 | (p.base_color & 0x00ff_ffff),
                p.primary_color,
                p.secondary_color,
                p.accent_color,
                None,
            ),
            PlaidColorMode::TransparentOverlay => (
                0x0000_0000,
                p.primary_color,
                p.secondary_color,
                p.accent_color,
                None,
            ),
            PlaidColorMode::ForegroundDerived => {
                let seed = if (foreground_argb >> 24) != 0 {
                    foreground_argb
                } else {
                    0xff00_0000 | (p.base_color & 0x00ff_ffff)
                };
                let (b, pr, sc, ac) = derive_plaid_palette_from_foreground(seed);
                (b, pr, sc, ac, Some(foreground_argb))
            }
        };

        Self {
            tile_size: p.tile_size,
            inv_tile_size: 1.0 / p.tile_size,
            cos_a,
            sin_a,
            origin_x: p.origin_x,
            origin_y: p.origin_y,
            inv_yarn_step: 1.0 / yarn_step,
            color_mode: p.color_mode,
            twill_enabled: p.twill_enabled,
            fallback_base_argb: 0xff00_0000 | (p.base_color & 0x00ff_ffff),
            bound_foreground_argb: bound_fg,
            base_rgba: argb_to_rgba_f32(base_argb),
            primary_rgba: argb_to_rgba_f32(primary_argb),
            secondary_rgba: argb_to_rgba_f32(secondary_argb),
            accent_rgba: argb_to_rgba_f32(accent_argb),
            bands,
        }
    }

    #[inline]
    pub fn color_mode(&self) -> PlaidColorMode {
        self.color_mode
    }

    #[inline]
    pub fn needs_foreground_rebind(&self, foreground_argb: u32) -> bool {
        self.color_mode == PlaidColorMode::ForegroundDerived
            && self.bound_foreground_argb != Some(foreground_argb)
    }

    /// Returns a copy with palette updated for `foreground_argb` when in `ForegroundDerived` mode.
    pub fn with_foreground(&self, foreground_argb: u32) -> Self {
        let mut next = self.clone();
        next.rebind_foreground(foreground_argb);
        next
    }

    /// Updates the resolved palette in place when `color_mode == ForegroundDerived`.
    pub fn rebind_foreground(&mut self, foreground_argb: u32) {
        if self.color_mode != PlaidColorMode::ForegroundDerived {
            return;
        }
        if self.bound_foreground_argb == Some(foreground_argb) {
            return;
        }
        let seed = if (foreground_argb >> 24) != 0 {
            foreground_argb
        } else {
            self.fallback_base_argb
        };
        let (b, pr, sc, ac) = derive_plaid_palette_from_foreground(seed);
        self.base_rgba = argb_to_rgba_f32(b);
        self.primary_rgba = argb_to_rgba_f32(pr);
        self.secondary_rgba = argb_to_rgba_f32(sc);
        self.accent_rgba = argb_to_rgba_f32(ac);
        self.bound_foreground_argb = Some(foreground_argb);
    }

    /// Samples straight ARGB (`0xAARRGGBB`) at canvas coordinate `(px, py)` with adaptive supersampling.
    #[inline]
    pub fn sample_argb(&self, px: f32, py: f32, aa_level: u8) -> u32 {
        if aa_level == 0 {
            let rgba = self.sample_point_rgba(px, py, false);
            return rgba_f32_to_argb(rgba);
        }

        if aa_level <= 4 && self.tile_size >= 36.0 {
            // 2x2 Rotated Grid Super-Sampling (RGSS) for smooth rotated stripes.
            const RGSS_OFFSETS: [(f32, f32); 4] = [
                (-0.375, -0.125),
                (0.125, -0.375),
                (0.375, 0.125),
                (-0.125, 0.375),
            ];
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for (ox, oy) in RGSS_OFFSETS {
                let c = self.sample_point_rgba(px + ox, py + oy, true);
                pr += c[0] * c[3];
                pg += c[1] * c[3];
                pb += c[2] * c[3];
                pa += c[3];
            }
            return premul_accum_to_argb(pr, pg, pb, pa, 0.25);
        }

        let grid: usize = if aa_level >= 7 || self.tile_size < 24.0 {
            4
        } else {
            3
        };
        let step = 1.0 / (grid as f32);
        let inv_count = 1.0 / ((grid * grid) as f32);
        let mut pr = 0.0f32;
        let mut pg = 0.0f32;
        let mut pb = 0.0f32;
        let mut pa = 0.0f32;
        for sy in 0..grid {
            let oy = -0.5 + (sy as f32 + 0.5) * step;
            for sx in 0..grid {
                let ox = -0.5 + (sx as f32 + 0.5) * step;
                let c = self.sample_point_rgba(px + ox, py + oy, true);
                pr += c[0] * c[3];
                pg += c[1] * c[3];
                pb += c[2] * c[3];
                pa += c[3];
            }
        }
        premul_accum_to_argb(pr, pg, pb, pa, inv_count)
    }

    #[inline]
    fn role_rgba(&self, role: PlaidBandRole) -> [f32; 4] {
        match role {
            PlaidBandRole::Primary => self.primary_rgba,
            PlaidBandRole::Secondary => self.secondary_rgba,
            PlaidBandRole::Accent => self.accent_rgba,
        }
    }

    #[inline]
    fn sample_point_rgba(&self, px: f32, py: f32, smooth_edges: bool) -> [f32; 4] {
        let dx = px - self.origin_x;
        let dy = py - self.origin_y;
        // Inverse rotate by -angle_deg into pattern-local pixel coordinates.
        let u_px = dx * self.cos_a + dy * self.sin_a;
        let v_px = -dx * self.sin_a + dy * self.cos_a;

        let u = (u_px * self.inv_tile_size).rem_euclid(1.0);
        let v = (v_px * self.inv_tile_size).rem_euclid(1.0);
        let base_feather = if smooth_edges {
            0.35 * self.inv_tile_size
        } else {
            0.0
        };

        let (warp_weight, twill_shade) = if self.twill_enabled {
            let iu = (u_px * self.inv_yarn_step).floor() as i64;
            let iv = (v_px * self.inv_yarn_step).floor() as i64;
            let phase = (iu + iv).rem_euclid(4);
            match phase {
                0 => (0.74f32, 1.036f32),
                1 => (0.70f32, 1.012f32),
                2 => (0.30f32, 0.988f32),
                _ => (0.26f32, 0.964f32),
            }
        } else {
            (0.5f32, 1.0f32)
        };

        if self.color_mode == PlaidColorMode::TransparentOverlay {
            let warp = self.eval_transparent_axis(u, true, base_feather);
            let weft = self.eval_transparent_axis(v, false, base_feather);
            return self.weave_transparent(warp, weft, warp_weight, twill_shade);
        }

        let (warp_rgb, warp_cov) = self.eval_opaque_axis(u, true, base_feather);
        let (weft_rgb, weft_cov) = self.eval_opaque_axis(v, false, base_feather);
        self.weave_opaque(
            warp_rgb,
            warp_cov,
            weft_rgb,
            weft_cov,
            warp_weight,
            twill_shade,
        )
    }

    #[inline]
    fn eval_opaque_axis(&self, t: f32, is_warp: bool, base_feather: f32) -> ([f32; 3], f32) {
        let mut rgb = [self.base_rgba[0], self.base_rgba[1], self.base_rgba[2]];
        let mut band_cov = 0.0f32;

        for band in &self.bands {
            if !axis_matches(band.axis, is_warp) {
                continue;
            }
            let cov = band_coverage(t, band.center, band.half_width, base_feather);
            if cov <= 0.0 {
                continue;
            }
            let bc = self.role_rgba(band.role);
            let a = (band.opacity * bc[3] * cov).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let inv = 1.0 - a;
            rgb[0] = rgb[0] * inv + bc[0] * a;
            rgb[1] = rgb[1] * inv + bc[1] * a;
            rgb[2] = rgb[2] * inv + bc[2] * a;
            band_cov = 1.0 - (1.0 - band_cov) * inv;
        }

        (rgb, band_cov)
    }

    #[inline]
    fn eval_transparent_axis(&self, t: f32, is_warp: bool, base_feather: f32) -> [f32; 4] {
        // Accumulate straight-over in premultiplied RGB + alpha so transparent base stays clean.
        let mut pr = 0.0f32;
        let mut pg = 0.0f32;
        let mut pb = 0.0f32;
        let mut pa = 0.0f32;

        for band in &self.bands {
            if !axis_matches(band.axis, is_warp) {
                continue;
            }
            let cov = band_coverage(t, band.center, band.half_width, base_feather);
            if cov <= 0.0 {
                continue;
            }
            let bc = self.role_rgba(band.role);
            let sa = (band.opacity * bc[3] * cov).clamp(0.0, 1.0);
            if sa <= 0.0 {
                continue;
            }
            let inv = 1.0 - sa;
            pr = bc[0] * sa + pr * inv;
            pg = bc[1] * sa + pg * inv;
            pb = bc[2] * sa + pb * inv;
            pa = sa + pa * inv;
        }

        if pa <= 1e-6 {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let inv_a = 1.0 / pa;
            [
                (pr * inv_a).clamp(0.0, 1.0),
                (pg * inv_a).clamp(0.0, 1.0),
                (pb * inv_a).clamp(0.0, 1.0),
                pa.clamp(0.0, 1.0),
            ]
        }
    }

    #[inline]
    fn weave_opaque(
        &self,
        warp_rgb: [f32; 3],
        warp_cov: f32,
        weft_rgb: [f32; 3],
        weft_cov: f32,
        warp_weight: f32,
        twill_shade: f32,
    ) -> [f32; 4] {
        let weft_weight = 1.0 - warp_weight;
        let overlap = (warp_cov * weft_cov).clamp(0.0, 1.0);
        // Cel-shaded mode gets a slightly clearer darkening on stripe intersections;
        // twill mode relies more on warp/weft alternation with subtle yarn absorption.
        let darken_strength = if self.twill_enabled {
            0.05 * overlap
        } else {
            0.12 * overlap
        };

        let mut out = [0.0f32; 4];
        for ch in 0..3 {
            let woven = warp_rgb[ch] * warp_weight + weft_rgb[ch] * weft_weight;
            let mult = warp_rgb[ch] * weft_rgb[ch];
            let mixed = woven * (1.0 - darken_strength) + mult * darken_strength;
            out[ch] = (mixed * twill_shade).clamp(0.0, 1.0);
        }
        out[3] = 1.0;
        out
    }

    #[inline]
    fn weave_transparent(
        &self,
        warp: [f32; 4],
        weft: [f32; 4],
        warp_weight: f32,
        twill_shade: f32,
    ) -> [f32; 4] {
        let wa = warp[3];
        let fa = weft[3];
        if wa <= 1e-6 && fa <= 1e-6 {
            return [0.0, 0.0, 0.0, 0.0];
        }
        if fa <= 1e-6 {
            return [
                (warp[0] * twill_shade).clamp(0.0, 1.0),
                (warp[1] * twill_shade).clamp(0.0, 1.0),
                (warp[2] * twill_shade).clamp(0.0, 1.0),
                wa,
            ];
        }
        if wa <= 1e-6 {
            return [
                (weft[0] * twill_shade).clamp(0.0, 1.0),
                (weft[1] * twill_shade).clamp(0.0, 1.0),
                (weft[2] * twill_shade).clamp(0.0, 1.0),
                fa,
            ];
        }

        // Intersection of warp and weft bands: naturally accumulate coverage and deepen color.
        let out_a = (wa + fa - wa * fa).clamp(0.0, 1.0);
        let overlap = (wa * fa).clamp(0.0, 1.0);
        let w_num = warp_weight * wa;
        let f_num = (1.0 - warp_weight) * fa;
        let denom = (w_num + f_num).max(1e-6);
        let w_ratio = w_num / denom;
        let f_ratio = f_num / denom;
        let darken_strength = if self.twill_enabled {
            0.14 * overlap
        } else {
            0.20 * overlap
        };

        let mut out = [0.0f32; 4];
        for ch in 0..3 {
            let woven = warp[ch] * w_ratio + weft[ch] * f_ratio;
            let mult = warp[ch] * weft[ch];
            let mixed = woven * (1.0 - darken_strength) + mult * darken_strength;
            out[ch] = (mixed * twill_shade).clamp(0.0, 1.0);
        }
        out[3] = out_a;
        out
    }
}

/// Renders an RGBA8 preview image (`width * height * 4` bytes) using the exact same sampler
/// as the bucket fill engine, so UI thumbnails and editors stay 100% faithful to canvas output.
pub fn render_plaid_preview_rgba(
    pattern: &PlaidPattern,
    foreground_argb: u32,
    width: u32,
    height: u32,
) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let Some(pixel_count) = (width as usize).checked_mul(height as usize) else {
        return Vec::new();
    };
    let Some(byte_len) = pixel_count.checked_mul(4) else {
        return Vec::new();
    };

    let prepared = PreparedPlaid::from_pattern(pattern, foreground_argb);
    let mut out = vec![0u8; byte_len];
    let w = width as usize;
    let h = height as usize;
    for y in 0..h {
        let py = y as f32 + 0.5;
        let row_offset = y * w * 4;
        for x in 0..w {
            let argb = prepared.sample_argb(x as f32 + 0.5, py, 4);
            let idx = row_offset + x * 4;
            out[idx] = ((argb >> 16) & 0xff) as u8;
            out[idx + 1] = ((argb >> 8) & 0xff) as u8;
            out[idx + 2] = (argb & 0xff) as u8;
            out[idx + 3] = ((argb >> 24) & 0xff) as u8;
        }
    }
    out
}

#[inline]
fn axis_matches(axis: PlaidBandAxis, is_warp: bool) -> bool {
    match axis {
        PlaidBandAxis::Both => true,
        PlaidBandAxis::Warp => is_warp,
        PlaidBandAxis::Weft => !is_warp,
    }
}

#[inline]
fn band_coverage(t: f32, center: f32, half_width: f32, base_feather: f32) -> f32 {
    if half_width <= 0.0 {
        return 0.0;
    }
    let mut dist = (t - center).abs();
    if dist > 0.5 {
        dist = 1.0 - dist;
    }
    if base_feather <= 0.0 {
        return if dist <= half_width { 1.0 } else { 0.0 };
    }
    let feather = base_feather.min(half_width * 0.5);
    let edge_dist = dist - half_width;
    if edge_dist <= -feather {
        1.0
    } else if edge_dist >= feather {
        0.0
    } else {
        (0.5 - edge_dist / (2.0 * feather)).clamp(0.0, 1.0)
    }
}

#[inline]
fn argb_to_rgba_f32(argb: u32) -> [f32; 4] {
    [
        (((argb >> 16) & 0xff) as f32) * (1.0 / 255.0),
        (((argb >> 8) & 0xff) as f32) * (1.0 / 255.0),
        ((argb & 0xff) as f32) * (1.0 / 255.0),
        (((argb >> 24) & 0xff) as f32) * (1.0 / 255.0),
    ]
}

#[inline]
fn rgba_f32_to_argb(rgba: [f32; 4]) -> u32 {
    let a = (rgba[3] * 255.0).round().clamp(0.0, 255.0) as u32;
    if a == 0 {
        return 0;
    }
    let r = (rgba[0] * 255.0).round().clamp(0.0, 255.0) as u32;
    let g = (rgba[1] * 255.0).round().clamp(0.0, 255.0) as u32;
    let b = (rgba[2] * 255.0).round().clamp(0.0, 255.0) as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

#[inline]
fn premul_accum_to_argb(pr: f32, pg: f32, pb: f32, pa: f32, inv_count: f32) -> u32 {
    let a_f = (pa * inv_count).clamp(0.0, 1.0);
    let a = (a_f * 255.0).round().clamp(0.0, 255.0) as u32;
    if a == 0 || pa <= 1e-6 {
        return 0;
    }
    let inv_pa = 1.0 / pa;
    let r = ((pr * inv_pa).clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = ((pg * inv_pa).clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = ((pb * inv_pa).clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

/// Derives `(base, primary, secondary, accent)` opaque ARGB colors in HSL space from `foreground_argb`.
pub(crate) fn derive_plaid_palette_from_foreground(foreground_argb: u32) -> (u32, u32, u32, u32) {
    let base = 0xff00_0000 | (foreground_argb & 0x00ff_ffff);
    let r = (((base >> 16) & 0xff) as f32) / 255.0;
    let g = (((base >> 8) & 0xff) as f32) / 255.0;
    let b = ((base & 0xff) as f32) / 255.0;
    let (h, s, l) = rgb_to_hsl(r, g, b);
    let is_neutral = s < 0.04;

    let (primary_hsl, secondary_hsl, accent_hsl) = if l >= 0.42 {
        let p_h = (h + 8.0).rem_euclid(360.0);
        let p_s = if is_neutral {
            s
        } else {
            (s * 0.92 + 0.06).clamp(0.0, 0.86)
        };
        let p_l = (l * 0.50).clamp(0.10, (l - 0.18).max(0.10));

        let s_h = (h + 350.0).rem_euclid(360.0);
        let s_s = if is_neutral {
            s
        } else {
            (s * 0.80 + 0.04).clamp(0.0, 0.80)
        };
        let s_l = (l * 0.72).clamp(0.18, (l - 0.10).max(0.18));

        let a_h = (h + 24.0).rem_euclid(360.0);
        let a_s = if is_neutral {
            s
        } else {
            (s * 0.65 + 0.08).clamp(0.0, 0.72)
        };
        let a_l = if l < 0.82 {
            (l + 0.24).clamp(0.76, 0.95)
        } else {
            (l - 0.46).clamp(0.22, 0.46)
        };
        ((p_h, p_s, p_l), (s_h, s_s, s_l), (a_h, a_s, a_l))
    } else {
        let p_h = (h + 6.0).rem_euclid(360.0);
        let p_s = if is_neutral {
            s
        } else {
            (s * 0.95 + 0.05).clamp(0.0, 0.88)
        };
        let p_l = if l > 0.16 {
            (l * 0.48).clamp(0.05, (l - 0.08).max(0.05))
        } else {
            (l + 0.15).clamp(0.16, 0.28)
        };

        let s_h = (h + 346.0).rem_euclid(360.0);
        let s_s = if is_neutral {
            s
        } else {
            (s * 0.82 + 0.05).clamp(0.0, 0.82)
        };
        let s_l = if l > 0.16 {
            (l + 0.14).clamp(0.22, 0.54)
        } else {
            (l + 0.28).clamp(0.28, 0.46)
        };

        let a_h = (h + 30.0).rem_euclid(360.0);
        let a_s = if is_neutral {
            s
        } else {
            (s * 0.62 + 0.10).clamp(0.0, 0.68)
        };
        let a_l = (l + 0.44).clamp(0.68, 0.92);
        ((p_h, p_s, p_l), (s_h, s_s, s_l), (a_h, a_s, a_l))
    };

    let primary = hsl_to_opaque_argb(primary_hsl.0, primary_hsl.1, primary_hsl.2);
    let secondary = hsl_to_opaque_argb(secondary_hsl.0, secondary_hsl.1, secondary_hsl.2);
    let accent = hsl_to_opaque_argb(accent_hsl.0, accent_hsl.1, accent_hsl.2);
    (base, primary, secondary, accent)
}

#[inline]
fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = 0.5 * (max + min);
    let delta = max - min;
    if delta <= 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6);
    let mut h = if (max - r).abs() <= 1e-6 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= 1e-6 {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    if h < 0.0 {
        h += 360.0;
    }
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

#[inline]
fn hsl_to_opaque_argb(h: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_prime = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - ((h_prime % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if h_prime < 1.0 {
        (c, x, 0.0)
    } else if h_prime < 2.0 {
        (x, c, 0.0)
    } else if h_prime < 3.0 {
        (0.0, c, x)
    } else if h_prime < 4.0 {
        (0.0, x, c)
    } else if h_prime < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - 0.5 * c;
    let r = ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    0xff00_0000 | (r << 16) | (g << 8) | b
}
