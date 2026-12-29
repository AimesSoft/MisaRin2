//! Halftone screentone airbrush and multi-variant scatter particle rasterizer.
//!
//! - **Spray (Airbrush)**:
//!   - `Solid` uses the standard smooth radial airbrush in `cpu_brush_draw_spray_ex`.
//!   - `Screentone` accumulates continuous airbrush intensity into a per-stroke 16-bit
//!     `BrushWashTileStore` and maps intensity `I ∈ [0, 1]` to exact area-preserving
//!     variable-size halftone dots (`r(I)`), composited over pre-stroke layer pixels.
//! - **Scatter**:
//!   - `Circle` rasterizes anti-aliased circles/ellipses with arbitrary rotation & aspect ratio.
//!   - `Leaf` rasterizes supersampled 256×256 botanical leaf silhouettes (3 natural variants)
//!     with arbitrary rotation, aspect ratio (full leaves → slender grass blades), per-particle
//!     opacity, and per-particle color (for hue/lightness jitter & noise).

use crate::api::bucket_fill::pattern::apply_pixel;
use crate::cpu_brush::BrushWashTileStore;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4, PI};
use std::sync::OnceLock;

pub const SPRAY_SCREENTONE_MIN_SPACING: f32 = 4.0;
pub const SPRAY_SCREENTONE_MAX_SPACING: f32 = 64.0;
pub const SPRAY_SCREENTONE_DEFAULT_SPACING: f32 = 12.0;
pub const SPRAY_SCREENTONE_DEFAULT_ANGLE: u8 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SprayTextureKind {
    #[default]
    Solid,
    Screentone,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SprayHalftoneParams {
    /// Halftone lattice cell spacing in canvas pixels (`4.0..=64.0`).
    pub spacing: f32,
    /// Halftone lattice rotation angle in degrees (`0.0..=90.0`).
    pub angle_deg: f32,
    /// Dot edge softness (`0.0..=1.0`, `0.0` = crisp anti-aliased comic screentone).
    pub dot_softness: f32,
    /// Airbrush edge softness (`0.0..=1.0`, `1.0` = classic soft airbrush, `0.0` = hard edge).
    pub brush_softness: f32,
}

impl Default for SprayHalftoneParams {
    fn default() -> Self {
        Self {
            spacing: SPRAY_SCREENTONE_DEFAULT_SPACING,
            angle_deg: f32::from(SPRAY_SCREENTONE_DEFAULT_ANGLE),
            dot_softness: 0.0,
            brush_softness: 1.0,
        }
    }
}

impl SprayHalftoneParams {
    #[inline]
    pub fn sanitized(self) -> Self {
        Self {
            spacing: if self.spacing.is_finite() {
                self.spacing
                    .clamp(SPRAY_SCREENTONE_MIN_SPACING, SPRAY_SCREENTONE_MAX_SPACING)
            } else {
                SPRAY_SCREENTONE_DEFAULT_SPACING
            },
            angle_deg: if self.angle_deg.is_finite() {
                self.angle_deg.rem_euclid(90.0)
            } else {
                f32::from(SPRAY_SCREENTONE_DEFAULT_ANGLE)
            },
            dot_softness: if self.dot_softness.is_finite() {
                self.dot_softness.clamp(0.0, 1.0)
            } else {
                0.0
            },
            brush_softness: if self.brush_softness.is_finite() {
                self.brush_softness.clamp(0.0, 1.0)
            } else {
                1.0
            },
        }
    }
}

/// Exact area-preserving circle radius `r ∈ [0, √2 / 2]` in unit cell coordinates `[-0.5, 0.5]^2`
/// whose covered area inside the unit square equals `intensity ∈ [0, 1]`.
#[inline]
pub fn halftone_circle_radius(intensity: f32) -> f32 {
    if intensity <= 0.0 {
        return 0.0;
    }
    if intensity >= 1.0 {
        return FRAC_1_SQRT_2;
    }
    if intensity <= FRAC_PI_4 {
        return (intensity / PI).sqrt();
    }
    // For r in (0.5, sqrt(2)/2], a circle centered at (0,0) clipped to [-0.5, 0.5]^2 has area:
    //   A(r) = pi*r^2 - 4*(r^2*acos(0.5/r) - 0.5*sqrt(r^2 - 0.25))
    //   A'(r) = 2*r*(pi - 4*acos(0.5/r))
    let t = (intensity - FRAC_PI_4) / (1.0 - FRAC_PI_4);
    let mut r = 0.5 + (FRAC_1_SQRT_2 - 0.5) * t.sqrt();
    for _ in 0..4 {
        let r_clamped = r.clamp(0.500_001, FRAC_1_SQRT_2 - 1e-6);
        let cos_val = (0.5 / r_clamped).clamp(-1.0, 1.0);
        let theta = cos_val.acos();
        let seg = r_clamped * r_clamped * theta - 0.5 * (r_clamped * r_clamped - 0.25).max(0.0).sqrt();
        let area = PI * r_clamped * r_clamped - 4.0 * seg;
        let deriv = (2.0 * r_clamped * (PI - 4.0 * theta)).max(1e-4);
        r = (r_clamped - (area - intensity) / deriv).clamp(0.5, FRAC_1_SQRT_2);
    }
    r
}

#[inline]
fn halftone_signed_distance_px(
    px: f32,
    py: f32,
    cos_a: f32,
    sin_a: f32,
    inv_spacing: f32,
    spacing: f32,
    r_norm: f32,
) -> f32 {
    let rx = px * cos_a + py * sin_a;
    let ry = -px * sin_a + py * cos_a;
    let gx = rx * inv_spacing;
    let gy = ry * inv_spacing;
    let u = gx - gx.floor() - 0.5;
    let v = gy - gy.floor() - 0.5;
    let mut d2 = u * u + v * v;
    if r_norm > 0.5 {
        // Overlapping circles from adjacent cardinal cells merge cleanly across boundaries.
        let ux = if u >= 0.0 { u - 1.0 } else { u + 1.0 };
        let vy = if v >= 0.0 { v - 1.0 } else { v + 1.0 };
        d2 = d2.min(ux * ux + v * v).min(u * u + vy * vy);
    }
    (d2.sqrt() - r_norm) * spacing
}

/// Evaluate halftone screentone dot coverage at canvas pixel center `(px, py)` for
/// continuous airbrush intensity `intensity ∈ [0, 1]`.
#[inline]
pub fn screentone_halftone_coverage(
    px: f32,
    py: f32,
    intensity: f32,
    spacing: f32,
    cos_a: f32,
    sin_a: f32,
    dot_softness: f32,
) -> f32 {
    if intensity <= 0.0005 {
        return 0.0;
    }
    if intensity >= 0.9995 {
        return 1.0;
    }
    let inv_spacing = 1.0 / spacing;
    let r_norm = halftone_circle_radius(intensity);
    let r_px = r_norm * spacing;
    let soft = dot_softness.clamp(0.0, 1.0);
    if soft <= 0.01 && r_px < 1.5 {
        // 4x4 subpixel supersampling prevents tiny edge dots from popping or aliasing.
        let mut sum = 0.0f32;
        for sy in 0..4 {
            let oy = py - 0.5 + (sy as f32 + 0.5) * 0.25;
            for sx in 0..4 {
                let ox = px - 0.5 + (sx as f32 + 0.5) * 0.25;
                if halftone_signed_distance_px(ox, oy, cos_a, sin_a, inv_spacing, spacing, r_norm)
                    <= 0.0
                {
                    sum += 1.0;
                }
            }
        }
        return sum * (1.0 / 16.0);
    }
    let sd = halftone_signed_distance_px(px, py, cos_a, sin_a, inv_spacing, spacing, r_norm);
    let aa_width = 0.85 + soft * spacing * 0.42;
    (0.5 - sd / aa_width).clamp(0.0, 1.0)
}

#[inline]
fn radial_airbrush_cov(dist: f32, radius: f32, softness: f32) -> f32 {
    let soft = softness.clamp(0.0, 1.0);
    if soft <= 0.001 {
        let feather = 0.85f32;
        let inner = (radius - feather * 0.5).max(0.0);
        if dist <= inner {
            1.0
        } else if dist >= radius + feather * 0.5 {
            0.0
        } else {
            let t = (dist - inner) / feather;
            1.0 - t * t * (3.0 - 2.0 * t)
        }
    } else {
        let inner = (radius * (1.0 - soft)).max(0.0);
        let outer = radius.max(inner + 0.5);
        if dist <= inner {
            1.0
        } else if dist >= outer {
            0.0
        } else {
            let t = (dist - inner) / (outer - inner);
            // Smooth airbrush bell curve: fuller core, gentle long tail for organic dot fadeout.
            let s = 1.0 - t * t * (3.0 - 2.0 * t);
            s * s
        }
    }
}

#[inline]
fn composite_pixel_with_alpha_lock(
    base_px: u32,
    color_argb: u32,
    cov: f32,
    erase: bool,
    alpha_lock: bool,
) -> u32 {
    if cov <= 0.0 {
        return base_px;
    }
    if erase {
        if alpha_lock {
            return base_px;
        }
        return apply_pixel(base_px, 0x0000_0000, cov);
    }
    let painted = apply_pixel(base_px, color_argb, cov);
    if alpha_lock {
        let base_a = base_px >> 24;
        if base_a == 0 {
            return 0;
        }
        (base_a << 24) | (painted & 0x00ff_ffff)
    } else {
        painted
    }
}

/// Rasterize continuous airbrush dabs `(x, y, radius, opacity)` as variable-size halftone
/// screentone dots using a tile-backed 16-bit intensity accumulation buffer (`wash_store`).
///
/// Accumulating continuous intensity per stroke ensures repeated passes and higher pressure
/// smoothly grow existing halftone dots larger (rather than stamping muddy translucent grey),
/// while brush edges naturally taper into smaller crisp dots.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_spray_halftone_ex<W: BrushWashTileStore>(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    points: &[f32],
    color_argb: u32,
    params: SprayHalftoneParams,
    erase: bool,
    selection: Option<&[u8]>,
    alpha_lock: bool,
    wash_store: &mut W,
) -> bool {
    if width == 0 || height == 0 || points.len() < 4 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels.len() < pixel_count {
        return false;
    }
    let base_a = ((color_argb >> 24) as f32) * (1.0 / 255.0);
    if !erase && base_a <= 0.0 {
        return true;
    }
    let params = params.sanitized();
    let angle_rad = params.angle_deg.to_radians();
    let cos_a = angle_rad.cos();
    let sin_a = angle_rad.sin();
    let tile_size = wash_store.tile_size().max(1);
    let tile_size_usize = tile_size as usize;
    let w_usize = width as usize;
    let sel = selection.filter(|s| s.len() >= pixel_count);
    let mut modified = false;

    for chunk in points.chunks_exact(4) {
        let (cx, cy, raw_r, raw_op) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        if !cx.is_finite()
            || !cy.is_finite()
            || !raw_r.is_finite()
            || !raw_op.is_finite()
            || raw_r <= 0.0
            || raw_op <= 0.0
        {
            continue;
        }
        let radius = raw_r.max(0.5);
        let dab_op = raw_op.clamp(0.0, 1.0) * if erase { 1.0 } else { base_a };
        if dab_op <= 0.0 {
            continue;
        }
        let outer = radius + 1.5;
        let min_x = (cx - outer).floor().max(0.0) as i32;
        let max_x = (cx + outer).ceil().min(width as f32 - 1.0) as i32;
        let min_y = (cy - outer).floor().max(0.0) as i32;
        let max_y = (cy + outer).ceil().min(height as f32 - 1.0) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let tx0 = (min_x as u32) / tile_size;
        let tx1 = (max_x as u32) / tile_size;
        let ty0 = (min_y as u32) / tile_size;
        let ty1 = (max_y as u32) / tile_size;

        for ty in ty0..=ty1 {
            let tile_y0 = (ty * tile_size) as i32;
            let row_y0 = min_y.max(tile_y0);
            let row_y1 = max_y.min(tile_y0 + tile_size as i32 - 1);
            for py_i in row_y0..=row_y1 {
                let ly = (py_i - tile_y0) as usize;
                let py = py_i as f32 + 0.5;
                let dy = py - cy;
                let dy2 = dy * dy;
                let row_off = (py_i as usize) * w_usize;
                for tx in tx0..=tx1 {
                    let tile_x0 = (tx * tile_size) as i32;
                    let col_x0 = min_x.max(tile_x0);
                    let col_x1 = max_x.min(tile_x0 + tile_size as i32 - 1);
                    let Some((before_row, alpha16_row)) =
                        wash_store.tile_row_alpha16_mut(tx, ty, ly)
                    else {
                        continue;
                    };
                    let row_limit = before_row.len().min(alpha16_row.len()).min(tile_size_usize);
                    for px_i in col_x0..=col_x1 {
                        let lx = (px_i - tile_x0) as usize;
                        if lx >= row_limit {
                            break;
                        }
                        let dst_idx = row_off + (px_i as usize);
                        let sel_a = match sel {
                            Some(mask) => {
                                let v = mask[dst_idx];
                                if v == 0 {
                                    continue;
                                }
                                f32::from(v) * (1.0 / 255.0)
                            }
                            None => 1.0,
                        };
                        let px = px_i as f32 + 0.5;
                        let dx = px - cx;
                        let dist2 = dx * dx + dy2;
                        if dist2 > outer * outer {
                            continue;
                        }
                        let dist = dist2.sqrt();
                        let cov = radial_airbrush_cov(dist, radius, params.brush_softness);
                        if cov <= 0.0005 {
                            continue;
                        }
                        let dab_a = (cov * dab_op * sel_a).clamp(0.0, 1.0);
                        if dab_a <= 0.0001 {
                            continue;
                        }
                        let prev_i = f32::from(alpha16_row[lx]) * (1.0 / 65535.0);
                        let next_i = (1.0 - (1.0 - prev_i) * (1.0 - dab_a)).clamp(0.0, 1.0);
                        let next_u16 = (next_i * 65535.0).round().clamp(0.0, 65535.0) as u16;
                        if next_u16 == alpha16_row[lx] {
                            continue;
                        }
                        alpha16_row[lx] = next_u16;
                        let tone_cov = screentone_halftone_coverage(
                            px,
                            py,
                            next_i,
                            params.spacing,
                            cos_a,
                            sin_a,
                            params.dot_softness,
                        ) * sel_a;
                        let base_px = before_row[lx];
                        // Full-opacity paint color for crisp dots; halftone dot size encodes opacity.
                        let dot_color = if erase {
                            0x0000_0000
                        } else {
                            0xff00_0000 | (color_argb & 0x00ff_ffff)
                        };
                        pixels[dst_idx] = composite_pixel_with_alpha_lock(
                            base_px,
                            dot_color,
                            tone_cov,
                            erase,
                            alpha_lock,
                        );
                        modified = true;
                    }
                }
            }
        }
    }

    modified
}

// ============================================================================
// Scatter Texture Stamps (Circle & Multi-Variant Botanical Leaf)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScatterTextureKind {
    #[default]
    Circle,
    Leaf,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScatterParticle {
    pub x: f32,
    pub y: f32,
    /// Outer half-length radius in canvas pixels.
    pub radius: f32,
    /// Width-to-length aspect ratio (`0.2..=1.0`, `1.0` = natural proportions, smaller = slender grass/ovals).
    pub aspect_ratio: f32,
    /// Rotation angle in radians (`0.0` = upright pointing up).
    pub rotation_rad: f32,
    /// Opacity multiplier (`0.0..=1.0`).
    pub opacity: f32,
    /// Per-particle ARGB color (`0xAARRGGBB`, already includes any hue/lightness jitter).
    pub color_argb: u32,
    /// Stamp variant index (used for multi-variant botanical leaves).
    pub variant: u8,
}

const LEAF_MASK_DIM: usize = 256;
const LEAF_VARIANT_COUNT: usize = 3;

struct LeafVariantSpec {
    /// Lateral S-curve bending of the leaf spine.
    bend: f32,
    /// Half-width scale relative to half-length.
    width_scale: f32,
    /// Asymmetric fullness bias between left and right lobes.
    asymmetry: f32,
    /// Position of widest belly along the blade (`0.3..0.48`).
    belly_pow: f32,
    /// Pointed tip sharpness exponent.
    tip_sharpness: f32,
    /// Whether to include a delicate short petiole stem at the base.
    has_stem: bool,
}

const LEAF_SPECS: [LeafVariantSpec; LEAF_VARIANT_COUNT] = [
    // Variant 0: Classic graceful organic botanical leaf with slight curve & delicate stem.
    LeafVariantSpec {
        bend: 0.13,
        width_scale: 0.44,
        asymmetry: 0.08,
        belly_pow: 0.72,
        tip_sharpness: 1.05,
        has_stem: true,
    },
    // Variant 1: Slightly fuller opposite-curved leaf for lush canopy variation.
    LeafVariantSpec {
        bend: -0.11,
        width_scale: 0.50,
        asymmetry: -0.07,
        belly_pow: 0.68,
        tip_sharpness: 0.98,
        has_stem: true,
    },
    // Variant 2: Slender curved leaf (natural side-view foliage & grass-friendly silhouette).
    LeafVariantSpec {
        bend: 0.16,
        width_scale: 0.34,
        asymmetry: 0.05,
        belly_pow: 0.78,
        tip_sharpness: 1.18,
        has_stem: false,
    },
];

/// Evaluate whether normalized point `(nx, ny) ∈ [-1, 1]^2` (`ny = -1` top tip, `ny = +1` base)
/// lies inside the botanical leaf silhouette for `spec`.
#[inline]
fn point_in_leaf(nx: f32, ny: f32, spec: &LeafVariantSpec) -> bool {
    // Map vertical axis: t = 0 at base of blade, t = 1 at pointed apex (top).
    // Reserve space for a subtle stem below t = 0 and breathing room around edges.
    let blade_top = -0.88f32;
    let blade_bottom = if spec.has_stem { 0.68f32 } else { 0.84f32 };
    let t = (blade_bottom - ny) / (blade_bottom - blade_top);

    // Subtle organic curve along the central midrib.
    let spine_x = spec.bend * (t - 0.35) * (t - 0.35) - spec.bend * 0.12;
    let dx = nx - spine_x;

    if (0.0..=1.0).contains(&t) {
        // Organic teardrop-lanceolate width envelope: rounded base, full lower belly, graceful pointed apex.
        let shaped = t.powf(spec.belly_pow);
        let base_profile = (PI * shaped).sin().max(0.0).powf(spec.tip_sharpness);
        // Gentle organic wave along margin for hand-drawn botanical feel (subtle, never jagged).
        let organic = 1.0 + 0.035 * (t * PI * 3.0).sin() * (1.0 - t);
        let side_bias = if dx >= 0.0 {
            1.0 + spec.asymmetry * (1.0 - t * 0.4)
        } else {
            1.0 - spec.asymmetry * (1.0 - t * 0.4)
        };
        let half_w = spec.width_scale * base_profile * organic * side_bias;
        return dx.abs() <= half_w;
    }

    // Short tapered curved petiole (stem) at the base of the leaf.
    if spec.has_stem && (-0.16..0.0).contains(&t) {
        let st = -t / 0.16; // 0 at blade base -> 1 at stem tip
        let stem_spine = spine_x - spec.bend * 0.38 * st * st;
        let stem_half_w = 0.034 * (1.0 - 0.35 * st);
        return (nx - stem_spine).abs() <= stem_half_w;
    }

    false
}

fn rasterize_leaf_variant(spec: &LeafVariantSpec) -> Vec<u8> {
    let mut mask = vec![0u8; LEAF_MASK_DIM * LEAF_MASK_DIM];
    let inv_dim = 2.0 / (LEAF_MASK_DIM as f32);
    for y in 0..LEAF_MASK_DIM {
        let row = y * LEAF_MASK_DIM;
        for x in 0..LEAF_MASK_DIM {
            // 4x4 subpixel supersampling for crisp anti-aliased botanical contours.
            let mut hits = 0u32;
            for sy in 0..4 {
                let ny = -1.0 + (y as f32 + (sy as f32 + 0.5) * 0.25) * inv_dim;
                for sx in 0..4 {
                    let nx = -1.0 + (x as f32 + (sx as f32 + 0.5) * 0.25) * inv_dim;
                    if point_in_leaf(nx, ny, spec) {
                        hits += 1;
                    }
                }
            }
            mask[row + x] = ((hits * 255 + 8) / 16) as u8;
        }
    }
    mask
}

/// Returns the cached 256×256 anti-aliased alpha mask for one of the 3 natural leaf variants.
pub fn leaf_variant_mask(variant: u8) -> &'static [u8] {
    static MASKS: OnceLock<[Vec<u8>; LEAF_VARIANT_COUNT]> = OnceLock::new();
    let all = MASKS.get_or_init(|| {
        [
            rasterize_leaf_variant(&LEAF_SPECS[0]),
            rasterize_leaf_variant(&LEAF_SPECS[1]),
            rasterize_leaf_variant(&LEAF_SPECS[2]),
        ]
    });
    &all[(variant as usize) % LEAF_VARIANT_COUNT]
}

#[inline]
fn sample_mask_bilinear(mask: &[u8], dim: usize, nx: f32, ny: f32) -> f32 {
    if nx <= -1.0 || nx >= 1.0 || ny <= -1.0 || ny >= 1.0 {
        return 0.0;
    }
    let fx = (nx + 1.0) * 0.5 * (dim as f32) - 0.5;
    let fy = (ny + 1.0) * 0.5 * (dim as f32) - 0.5;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let max_i = (dim as i32) - 1;
    let sample = |ix: i32, iy: i32| -> f32 {
        if ix < 0 || iy < 0 || ix > max_i || iy > max_i {
            0.0
        } else {
            f32::from(mask[(iy as usize) * dim + (ix as usize)]) * (1.0 / 255.0)
        }
    };
    let c00 = sample(x0, y0);
    let c10 = sample(x0 + 1, y0);
    let c01 = sample(x0, y0 + 1);
    let c11 = sample(x0 + 1, y0 + 1);
    let top = c00 + (c10 - c00) * tx;
    let bot = c01 + (c11 - c01) * tx;
    top + (bot - top) * ty
}

#[inline]
fn eval_scatter_particle_coverage(
    kind: ScatterTextureKind,
    mask: Option<&[u8]>,
    dx: f32,
    dy: f32,
    cos_r: f32,
    sin_r: f32,
    inv_r: f32,
    inv_aspect: f32,
    radius: f32,
    aspect: f32,
) -> f32 {
    // Rotate into particle-local space: (lx, ly).
    let lx = dx * cos_r + dy * sin_r;
    let ly = -dx * sin_r + dy * cos_r;
    match kind {
        ScatterTextureKind::Circle => {
            let nx = lx * inv_r * inv_aspect;
            let ny = ly * inv_r;
            let d = nx.hypot(ny);
            let min_axis = (radius * aspect).max(0.5);
            let aa_norm = (0.85 / min_axis).clamp(0.01, 0.55);
            let sd = d - 1.0;
            (0.5 - sd / aa_norm).clamp(0.0, 1.0)
        }
        ScatterTextureKind::Leaf => {
            let Some(m) = mask else {
                return 0.0;
            };
            let nx = lx * inv_r * inv_aspect;
            let ny = ly * inv_r;
            sample_mask_bilinear(m, LEAF_MASK_DIM, nx, ny)
        }
    }
}

/// Rasterize a batch of scatter particles (`Circle` or `Leaf`) onto `pixels`.
///
/// Supports arbitrary per-particle rotation, aspect ratio (full leaf vs slender grass blade),
/// per-particle color (hue/lightness jitter for foliage/noise), selection mask, alpha lock,
/// and eraser mode.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_scatter_ex(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    particles: &[ScatterParticle],
    kind: ScatterTextureKind,
    erase: bool,
    selection: Option<&[u8]>,
    alpha_lock: bool,
) -> bool {
    if width == 0 || height == 0 || particles.is_empty() {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels.len() < pixel_count {
        return false;
    }
    let w_usize = width as usize;
    let sel = selection.filter(|s| s.len() >= pixel_count);
    let mut modified = false;

    for p in particles {
        if !p.x.is_finite()
            || !p.y.is_finite()
            || !p.radius.is_finite()
            || !p.opacity.is_finite()
            || p.radius <= 0.0
            || p.opacity <= 0.0
        {
            continue;
        }
        let radius = p.radius.max(0.5);
        let aspect = if p.aspect_ratio.is_finite() {
            p.aspect_ratio.clamp(0.18, 1.0)
        } else {
            1.0
        };
        let opacity = p.opacity.clamp(0.0, 1.0);
        let base_a = if erase {
            1.0
        } else {
            f32::from((p.color_argb >> 24) as u8) * (1.0 / 255.0)
        };
        if base_a * opacity <= 0.001 {
            continue;
        }

        let outer = radius + 1.5;
        let min_x = (p.x - outer).floor().max(0.0) as i32;
        let max_x = (p.x + outer).ceil().min(width as f32 - 1.0) as i32;
        let min_y = (p.y - outer).floor().max(0.0) as i32;
        let max_y = (p.y + outer).ceil().min(height as f32 - 1.0) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let (sin_r, cos_r) = p.rotation_rad.sin_cos();
        let inv_r = 1.0 / radius;
        let inv_aspect = 1.0 / aspect;
        let mask = match kind {
            ScatterTextureKind::Circle => None,
            ScatterTextureKind::Leaf => Some(leaf_variant_mask(p.variant)),
        };
        // Supersample tiny leaves or thin grass blades to eliminate high-frequency aliasing.
        let supersample = (kind == ScatterTextureKind::Leaf && radius < 14.0)
            || (radius * aspect < 2.2);

        for py_i in min_y..=max_y {
            let row = (py_i as usize) * w_usize;
            let py = py_i as f32 + 0.5;
            let dy = py - p.y;
            for px_i in min_x..=max_x {
                let dst_idx = row + (px_i as usize);
                let sel_a = match sel {
                    Some(m) => {
                        let v = m[dst_idx];
                        if v == 0 {
                            continue;
                        }
                        f32::from(v) * (1.0 / 255.0)
                    }
                    None => 1.0,
                };
                let px = px_i as f32 + 0.5;
                let dx = px - p.x;
                if dx * dx + dy * dy > outer * outer {
                    continue;
                }
                let cov = if supersample {
                    let mut sum = 0.0f32;
                    for sy in 0..2 {
                        let sdy = dy - 0.25 + (sy as f32) * 0.5;
                        for sx in 0..2 {
                            let sdx = dx - 0.25 + (sx as f32) * 0.5;
                            sum += eval_scatter_particle_coverage(
                                kind, mask, sdx, sdy, cos_r, sin_r, inv_r, inv_aspect, radius,
                                aspect,
                            );
                        }
                    }
                    sum * 0.25
                } else {
                    eval_scatter_particle_coverage(
                        kind, mask, dx, dy, cos_r, sin_r, inv_r, inv_aspect, radius, aspect,
                    )
                };
                let eff_cov = (cov * opacity * sel_a).clamp(0.0, 1.0);
                if eff_cov <= 0.001 {
                    continue;
                }
                let dst = pixels[dst_idx];
                pixels[dst_idx] = composite_pixel_with_alpha_lock(
                    dst,
                    p.color_argb,
                    eff_cov,
                    erase,
                    alpha_lock,
                );
                modified = true;
            }
        }
    }

    modified
}

// ============================================================================
// Template Preview Renderers (160x44 white-alpha RGBA for Topbar & Popover)
// ============================================================================

/// Render a template preview (`width × height` RGBA, white RGB with varying alpha) for Spray texture.
pub fn render_spray_texture_preview_rgba(
    kind: SprayTextureKind,
    params: SprayHalftoneParams,
    width: usize,
    height: usize,
) -> Vec<u8> {
    const INSET: usize = 2;
    let params = params.sanitized();
    let mut rgba = vec![0u8; width * height * 4];
    let inner_w = (width.saturating_sub(INSET * 2)).max(1) as f32;
    let inner_h = (height.saturating_sub(INSET * 2)).max(1) as f32;
    let angle_rad = params.angle_deg.to_radians();
    let cos_a = angle_rad.cos();
    let sin_a = angle_rad.sin();
    // Scale preview spacing moderately so both fine and coarse settings read clearly in 160x44.
    let preview_spacing = (params.spacing * 0.72).clamp(4.5, 16.0);

    for y in INSET..(height.saturating_sub(INSET)) {
        let on_y_edge = y == INSET || y == height - INSET - 1;
        let v_norm = ((y - INSET) as f32 + 0.5) / inner_h;
        let v_falloff = 1.0 - ((v_norm - 0.5) * 1.45).powi(2).clamp(0.0, 0.55);
        for x in INSET..(width.saturating_sub(INSET)) {
            let on_x_edge = x == INSET || x == width - INSET - 1;
            if on_y_edge && on_x_edge {
                continue;
            }
            let u = ((x - INSET) as f32 + 0.5) / inner_w;
            // Smooth airbrush gradient from strong on left (0.94) tapering gently to light on right (0.04).
            let intensity = ((1.0 - u).powf(1.25) * 0.94 * v_falloff).clamp(0.0, 1.0);
            let alpha = match kind {
                SprayTextureKind::Solid => {
                    let fill_a = (intensity * 238.0).round().clamp(0.0, 238.0) as u8;
                    if on_x_edge || on_y_edge {
                        fill_a.max(64)
                    } else {
                        fill_a
                    }
                }
                SprayTextureKind::Screentone => {
                    let cov = screentone_halftone_coverage(
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        intensity,
                        preview_spacing,
                        cos_a,
                        sin_a,
                        params.dot_softness,
                    );
                    let fill_a = (cov * 238.0).round().clamp(0.0, 238.0) as u8;
                    if on_x_edge || on_y_edge {
                        fill_a.max(72)
                    } else {
                        fill_a
                    }
                }
            };
            if alpha > 0 {
                let off = (y * width + x) * 4;
                rgba[off] = 255;
                rgba[off + 1] = 255;
                rgba[off + 2] = 255;
                rgba[off + 3] = alpha;
            }
        }
    }
    rgba
}

/// Render a template preview (`width × height` RGBA, white RGB with varying alpha) for Scatter texture.
pub fn render_scatter_texture_preview_rgba(
    kind: ScatterTextureKind,
    aspect_ratio: f32,
    angle_deg: f32,
    rotation_jitter_pct: u8,
    width: usize,
    height: usize,
) -> Vec<u8> {
    let mut argb = vec![0u32; width * height];
    let aspect = aspect_ratio.clamp(0.2, 1.0);
    let base_rad = angle_deg.to_radians();
    let rot_jit = f32::from(rotation_jitter_pct.min(100)) * 0.01 * PI;

    // Carefully composed showcase layout inside 160×44 (scales proportionally for other sizes).
    let sx = width as f32 / 160.0;
    let sy = height as f32 / 44.0;
    let scale = sx.min(sy);
    let particles: Vec<ScatterParticle> = match kind {
        ScatterTextureKind::Circle => {
            let layout: [(f32, f32, f32, f32, f32); 15] = [
                (16.0, 15.0, 5.2, 0.92, -0.3),
                (27.0, 30.0, 3.4, 0.72, 0.4),
                (39.0, 13.0, 2.8, 0.85, -0.5),
                (48.0, 25.0, 6.4, 0.96, 0.2),
                (62.0, 14.0, 4.1, 0.78, 0.6),
                (70.0, 31.0, 2.5, 0.65, -0.7),
                (82.0, 21.0, 7.2, 0.98, 0.1),
                (96.0, 12.0, 3.5, 0.80, -0.4),
                (102.0, 29.0, 5.0, 0.88, 0.5),
                (115.0, 17.0, 4.5, 0.76, -0.2),
                (125.0, 30.0, 3.0, 0.70, 0.8),
                (134.0, 13.0, 5.8, 0.92, -0.6),
                (144.0, 25.0, 3.8, 0.82, 0.3),
                (110.0, 9.0, 2.2, 0.62, 0.9),
                (56.0, 35.0, 2.6, 0.68, -0.8),
            ];
            layout
                .iter()
                .map(|&(x, y, r, op, r_off)| ScatterParticle {
                    x: x * sx,
                    y: y * sy,
                    radius: r * scale,
                    aspect_ratio: aspect,
                    rotation_rad: base_rad + r_off * rot_jit,
                    opacity: op,
                    color_argb: 0xFFFF_FFFF,
                    variant: 0,
                })
                .collect()
        }
        ScatterTextureKind::Leaf => {
            let layout: [(f32, f32, f32, f32, f32, u8); 9] = [
                (19.0, 23.0, 13.5, 0.88, -0.45, 0),
                (38.0, 15.0, 10.5, 0.76, 0.32, 2),
                (53.0, 28.0, 14.0, 0.95, -0.18, 1),
                (75.0, 18.0, 15.5, 0.98, 0.42, 0),
                (94.0, 29.0, 11.5, 0.80, -0.58, 2),
                (109.0, 15.0, 13.0, 0.90, 0.20, 1),
                (127.0, 26.0, 14.5, 0.92, -0.30, 0),
                (143.0, 16.0, 11.0, 0.78, 0.55, 2),
                (63.0, 11.0, 8.5, 0.68, -0.75, 1),
            ];
            layout
                .iter()
                .map(|&(x, y, r, op, r_off, v)| ScatterParticle {
                    x: x * sx,
                    y: y * sy,
                    radius: r * scale,
                    aspect_ratio: aspect,
                    rotation_rad: base_rad + r_off * rot_jit,
                    opacity: op,
                    color_argb: 0xFFFF_FFFF,
                    variant: v,
                })
                .collect()
        }
    };

    cpu_brush_draw_scatter_ex(
        &mut argb,
        width as u32,
        height as u32,
        &particles,
        kind,
        false,
        None,
        false,
    );

    let mut rgba = vec![0u8; width * height * 4];
    const INSET: usize = 2;
    for y in 0..height {
        let in_box_y = y >= INSET && y < height.saturating_sub(INSET);
        let on_y_edge = y == INSET || y == height.saturating_sub(INSET + 1);
        for x in 0..width {
            let in_box_x = x >= INSET && x < width.saturating_sub(INSET);
            let on_x_edge = x == INSET || x == width.saturating_sub(INSET + 1);
            let a = if in_box_x && in_box_y {
                if on_x_edge && on_y_edge {
                    0
                } else {
                    let px_a = ((argb[y * width + x] >> 24) as u8).min(238);
                    if on_x_edge || on_y_edge {
                        px_a.max(64)
                    } else {
                        px_a
                    }
                }
            } else {
                0
            };
            if a > 0 {
                let off = (y * width + x) * 4;
                rgba[off] = 255;
                rgba[off + 1] = 255;
                rgba[off + 2] = 255;
                rgba[off + 3] = a;
            }
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu_brush::FlatBrushWashStore;

    #[test]
    fn halftone_radius_matches_exact_coverage_area() {
        for &intensity in &[0.05f32, 0.25, 0.5, 0.78, 0.85, 0.95] {
            let r = halftone_circle_radius(intensity);
            let samples = 64;
            let mut covered = 0usize;
            for iy in 0..samples {
                let v = (iy as f32 + 0.5) / samples as f32 - 0.5;
                for ix in 0..samples {
                    let u = (ix as f32 + 0.5) / samples as f32 - 0.5;
                    let mut d2 = u * u + v * v;
                    if r > 0.5 {
                        let ux = if u >= 0.0 { u - 1.0 } else { u + 1.0 };
                        let vy = if v >= 0.0 { v - 1.0 } else { v + 1.0 };
                        d2 = d2.min(ux * ux + v * v).min(u * u + vy * vy);
                    }
                    if d2 <= r * r {
                        covered += 1;
                    }
                }
            }
            let empirical = covered as f32 / (samples * samples) as f32;
            assert!(
                (empirical - intensity).abs() < 0.02,
                "intensity={intensity}, empirical={empirical}, r={r}"
            );
        }
    }

    #[test]
    fn halftone_airbrush_dots_grow_from_edge_to_center_and_on_repeat() {
        let w = 160u32;
        let h = 160u32;
        let mut pixels = vec![0u32; (w * h) as usize];
        let mut store = FlatBrushWashStore::from_pixels(&pixels, w, h);
        let params = SprayHalftoneParams {
            spacing: 12.0,
            angle_deg: 45.0,
            dot_softness: 0.0,
            brush_softness: 1.0,
        };
        assert!(cpu_brush_draw_spray_halftone_ex(
            &mut pixels,
            w,
            h,
            &[80.0, 80.0, 64.0, 0.55],
            0xFF00_0000,
            params,
            false,
            None,
            false,
            &mut store,
        ));
        let count_alpha = |pxs: &[u32], x0: u32, y0: u32, x1: u32, y1: u32| -> u64 {
            let mut sum = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += u64::from(pxs[(y * w + x) as usize] >> 24);
                }
            }
            sum
        };
        let center_1 = count_alpha(&pixels, 64, 64, 96, 96);
        let edge_1 = count_alpha(&pixels, 24, 64, 56, 96);
        assert!(
            center_1 > edge_1 * 2 && edge_1 > 0,
            "center dots ({center_1}) should be denser/larger than edge dots ({edge_1})"
        );
        // Second pass on same stroke grows dots even further.
        assert!(cpu_brush_draw_spray_halftone_ex(
            &mut pixels,
            w,
            h,
            &[80.0, 80.0, 64.0, 0.75],
            0xFF00_0000,
            params,
            false,
            None,
            false,
            &mut store,
        ));
        let center_2 = count_alpha(&pixels, 64, 64, 96, 96);
        assert!(
            center_2 > center_1,
            "repeated spray pass should enlarge halftone dots ({center_1} -> {center_2})"
        );
    }

    #[test]
    fn leaf_variants_have_clean_organic_silhouette() {
        for v in 0..3u8 {
            let mask = leaf_variant_mask(v);
            assert_eq!(mask.len(), LEAF_MASK_DIM * LEAF_MASK_DIM);
            let filled = mask.iter().filter(|&&a| a >= 128).count();
            let ratio = filled as f32 / mask.len() as f32;
            assert!(
                (0.12..0.48).contains(&ratio),
                "leaf variant {v} fill ratio {ratio} out of expected organic range"
            );
            // Corners must be completely transparent.
            assert_eq!(mask[0], 0);
            assert_eq!(mask[LEAF_MASK_DIM - 1], 0);
            assert_eq!(mask[mask.len() - 1], 0);
        }
    }
}
