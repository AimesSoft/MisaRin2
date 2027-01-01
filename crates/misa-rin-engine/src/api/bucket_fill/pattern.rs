//! Procedural fill patterns for the bucket tool (Solid, Screentone, Manga Grid, Plaid).
//!
//! Both monochrome patterns (`Screentone`, `MangaGrid`) expose two orthogonal parameters:
//! - `element_size`: diameter of a screentone dot (px) or width of a grid line (px).
//! - `density`: visual ink coverage percentage (`5.0..=95.0`).
//!
//! Keeping density as area coverage means adjusting `element_size` scales the whole
//! pattern proportionally at constant tone, while adjusting `density` changes pitch
//! without distorting individual dot diameter or line width.
//!
//! `Plaid` carries a full procedural [`PlaidPattern`] configuration for multi-color
//! or transparent-overlay woven fabric rendering.

use std::f32::consts::{FRAC_1_SQRT_2, PI};

use super::plaid::{PlaidPattern, PreparedPlaid};

pub const BUCKET_PATTERN_MIN_SIZE: f32 = 1.0;
pub const BUCKET_PATTERN_MAX_SIZE: f32 = 128.0;
pub const BUCKET_PATTERN_DEFAULT_SIZE: f32 = 4.0;

pub const BUCKET_PATTERN_MIN_DENSITY: f32 = 5.0;
pub const BUCKET_PATTERN_MAX_DENSITY: f32 = 95.0;
pub const BUCKET_PATTERN_DEFAULT_DENSITY: f32 = 35.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BucketTextureKind {
    #[default]
    Solid,
    Screentone,
    MangaGrid,
    Plaid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BucketPattern {
    pub kind: BucketTextureKind,
    /// Single element size in pixels: dot diameter for `Screentone`, line width for `MangaGrid`.
    pub element_size: f32,
    /// Visual density percentage (`5.0..=95.0`).
    pub density: f32,
    /// Optional procedural plaid configuration (used when `kind == BucketTextureKind::Plaid`).
    pub plaid: Option<PlaidPattern>,
}

impl Default for BucketPattern {
    fn default() -> Self {
        Self::SOLID
    }
}

impl BucketPattern {
    pub const SOLID: Self = Self {
        kind: BucketTextureKind::Solid,
        element_size: BUCKET_PATTERN_DEFAULT_SIZE,
        density: BUCKET_PATTERN_DEFAULT_DENSITY,
        plaid: None,
    };

    #[inline]
    pub const fn solid() -> Self {
        Self::SOLID
    }

    #[inline]
    pub const fn new(kind: BucketTextureKind, element_size: f32, density: f32) -> Self {
        Self {
            kind,
            element_size,
            density,
            plaid: None,
        }
    }

    #[inline]
    pub fn plaid(plaid: PlaidPattern) -> Self {
        Self {
            kind: BucketTextureKind::Plaid,
            element_size: BUCKET_PATTERN_DEFAULT_SIZE,
            density: BUCKET_PATTERN_DEFAULT_DENSITY,
            plaid: Some(plaid),
        }
    }

    #[inline]
    pub const fn is_solid(&self) -> bool {
        matches!(self.kind, BucketTextureKind::Solid)
    }

    #[inline]
    pub fn sanitized(&self) -> Self {
        let element_size = if self.element_size.is_finite() {
            self.element_size
                .clamp(BUCKET_PATTERN_MIN_SIZE, BUCKET_PATTERN_MAX_SIZE)
        } else {
            BUCKET_PATTERN_DEFAULT_SIZE
        };
        let density = if self.density.is_finite() {
            self.density
                .clamp(BUCKET_PATTERN_MIN_DENSITY, BUCKET_PATTERN_MAX_DENSITY)
        } else {
            BUCKET_PATTERN_DEFAULT_DENSITY
        };
        let plaid = self.plaid.as_ref().map(PlaidPattern::sanitized);
        Self {
            kind: self.kind,
            element_size,
            density,
            plaid,
        }
    }

    #[inline]
    pub fn prepare(&self) -> PreparedPattern {
        let p = self.sanitized();
        let d = (p.density / 100.0).clamp(0.05, 0.95);
        match p.kind {
            BucketTextureKind::Solid => PreparedPattern::Solid,
            BucketTextureKind::Screentone => {
                let radius = p.element_size * 0.5;
                // In a 45° square lattice of cell area S^2, a circular dot of radius R
                // occupies area pi * R^2 => S = R * sqrt(pi / d).
                let spacing = (radius * (PI / d).sqrt()).max(1.0);
                PreparedPattern::Screentone { radius, spacing }
            }
            BucketTextureKind::MangaGrid => {
                let half_line = p.element_size * 0.5;
                // Orthogonal grid lines of width W and pitch P cover 1 - (1 - W/P)^2 = d
                // => P = W / (1 - sqrt(1 - d)).
                let denom = (1.0 - (1.0 - d).sqrt()).max(0.01);
                let pitch = (p.element_size / denom).max(p.element_size + 0.5);
                PreparedPattern::MangaGrid { half_line, pitch }
            }
            BucketTextureKind::Plaid => {
                let plaid = p.plaid.unwrap_or_default();
                let prepared = PreparedPlaid::from_pattern(&plaid, plaid.base_color);
                PreparedPattern::Plaid(prepared)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum PreparedPattern {
    Solid,
    Screentone { radius: f32, spacing: f32 },
    MangaGrid { half_line: f32, pitch: f32 },
    Plaid(PreparedPlaid),
}

impl PreparedPattern {
    #[inline]
    pub fn is_solid(&self) -> bool {
        matches!(self, Self::Solid)
    }

    #[inline]
    pub fn is_color_pattern(&self) -> bool {
        matches!(self, Self::Plaid(_))
    }

    /// Pre-binds `fill_color` once before a tight pixel loop so `ForegroundDerived`
    /// plaid patterns avoid per-pixel palette derivation.
    #[inline]
    pub fn bind_foreground(&mut self, fill_color: u32) {
        if let Self::Plaid(plaid) = self {
            plaid.rebind_foreground(fill_color);
        }
    }

    #[inline]
    pub fn coverage_at(&self, x: usize, y: usize, aa_level: u8) -> f32 {
        self.coverage_at_xy(x as f32 + 0.5, y as f32 + 0.5, aa_level)
    }

    #[inline]
    pub fn coverage_at_xy(&self, px: f32, py: f32, aa_level: u8) -> f32 {
        match self {
            Self::Solid => 1.0,
            &Self::Screentone { radius, spacing } => {
                if aa_level == 0 {
                    let sd = screentone_signed_distance(px, py, radius, spacing);
                    if sd <= 0.0 {
                        1.0
                    } else {
                        0.0
                    }
                } else if radius < 1.5 {
                    // 4x4 subpixel supersampling prevents aliasing on very small dots (1..3 px).
                    let mut sum = 0.0f32;
                    for sy in 0..4 {
                        let oy = py - 0.5 + (sy as f32 + 0.5) * 0.25;
                        for sx in 0..4 {
                            let ox = px - 0.5 + (sx as f32 + 0.5) * 0.25;
                            if screentone_signed_distance(ox, oy, radius, spacing) <= 0.0 {
                                sum += 1.0;
                            }
                        }
                    }
                    sum * (1.0 / 16.0)
                } else {
                    let sd = screentone_signed_distance(px, py, radius, spacing);
                    let aa_width = 0.75 + (aa_level.min(9) as f32 - 1.0) * 0.1;
                    (0.5 - sd / aa_width).clamp(0.0, 1.0)
                }
            }
            &Self::MangaGrid { half_line, pitch } => {
                let dx = (px - ((px / pitch).floor() + 0.5) * pitch).abs();
                let dy = (py - ((py / pitch).floor() + 0.5) * pitch).abs();
                let sd_v = dx - half_line;
                let sd_h = dy - half_line;
                if aa_level == 0 {
                    if sd_v <= 0.0 || sd_h <= 0.0 {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    let aa_width = 0.75 + (aa_level.min(9) as f32 - 1.0) * 0.08;
                    let cov_v = (0.5 - sd_v / aa_width).clamp(0.0, 1.0);
                    let cov_h = (0.5 - sd_h / aa_width).clamp(0.0, 1.0);
                    1.0 - (1.0 - cov_v) * (1.0 - cov_h)
                }
            }
            Self::Plaid(plaid) => {
                let argb = plaid.sample_argb(px, py, aa_level);
                ((argb >> 24) as f32) * (1.0 / 255.0)
            }
        }
    }

    /// Computes the output pixel at `(x, y)` given destination `dst` and active `fill_color`.
    ///
    /// - `Solid`: returns `fill_color` directly.
    /// - `Screentone` / `MangaGrid`: uses coverage-based `apply_pixel`.
    /// - `Plaid`: samples straight ARGB from `PreparedPlaid::sample_argb` and alpha-composites
    ///   over `dst` (or erases `dst` proportionally to plaid alpha when `fill_color >> 24 == 0`).
    #[inline]
    pub fn sample_pixel(&self, dst: u32, fill_color: u32, x: usize, y: usize, aa_level: u8) -> u32 {
        match self {
            Self::Solid => fill_color,
            Self::Screentone { .. } | Self::MangaGrid { .. } => {
                let tex_cov = self.coverage_at(x, y, aa_level);
                apply_pixel(dst, fill_color, tex_cov)
            }
            Self::Plaid(plaid) => {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let plaid_argb = if plaid.needs_foreground_rebind(fill_color) {
                    plaid
                        .with_foreground(fill_color)
                        .sample_argb(px, py, aa_level)
                } else {
                    plaid.sample_argb(px, py, aa_level)
                };

                let fill_a = fill_color >> 24;
                if fill_a == 0 {
                    let cov = ((plaid_argb >> 24) as f32) * (1.0 / 255.0);
                    apply_pixel(dst, 0, cov)
                } else if (plaid_argb >> 24) == 0 {
                    dst
                } else {
                    let opacity = (fill_a as f32) * (1.0 / 255.0);
                    apply_pixel(dst, plaid_argb, opacity)
                }
            }
        }
    }
}

#[inline]
fn screentone_signed_distance(px: f32, py: f32, radius: f32, spacing: f32) -> f32 {
    // Classic 45-degree rotated halftone lattice.
    let rx = (px + py) * FRAC_1_SQRT_2;
    let ry = (-px + py) * FRAC_1_SQRT_2;
    let cx = ((rx / spacing).floor() + 0.5) * spacing;
    let cy = ((ry / spacing).floor() + 0.5) * spacing;
    (rx - cx).hypot(ry - cy) - radius
}

/// Composite or erase a patterned bucket pixel against `dst` using coverage `0.0..=1.0`.
///
/// - Normal paint (`fill_color >> 24 != 0`): composites `fill_color` scaled by `cov` over `dst`
///   in straight ARGB space, leaving gaps untouched (transparent on blank layers, preserving
///   existing color on painted/white layers).
/// - Eraser mode (`fill_color >> 24 == 0`): erases `dst` alpha proportionally to `cov`.
#[inline]
pub fn apply_pixel(dst: u32, fill_color: u32, cov: f32) -> u32 {
    if cov <= 0.0 {
        return dst;
    }
    let cov = cov.min(1.0);
    let fill_a = fill_color >> 24;
    if fill_a == 0 {
        let da = (dst >> 24) as f32;
        let next_a = (da * (1.0 - cov)).round().clamp(0.0, 255.0) as u32;
        return if next_a == 0 {
            0
        } else {
            (next_a << 24) | (dst & 0x00ff_ffff)
        };
    }

    let sa = ((fill_a as f32) * cov).round().clamp(0.0, 255.0) as u32;
    if sa == 0 {
        return dst;
    }
    let da = dst >> 24;
    if da == 0 {
        return (sa << 24) | (fill_color & 0x00ff_ffff);
    }
    if sa == 255 {
        return 0xff00_0000 | (fill_color & 0x00ff_ffff);
    }

    let inv_sa = 255 - sa;
    let src_w = sa * 255;
    let dst_w = da * inv_sa;
    let denom = src_w + dst_w;
    let out_a = (denom + 127) / 255;
    if out_a == 0 {
        return 0;
    }
    let mut out = out_a << 24;
    for shift in [0, 8, 16] {
        let sc = (fill_color >> shift) & 255;
        let dc = (dst >> shift) & 255;
        let c = (sc * src_w + dc * dst_w + denom / 2) / denom;
        out |= c.min(255) << shift;
    }
    out
}
