//! Shared commercial-grade stylized shading passes (`Notan` two-tone shadow & `LineArt` screen-space
//! ink contours + optional 2/3-step toon shading + premultiplied 2×2 SSAA downsample).
//!
//! Shared across HandRef 3D, Anime Head 3D (`scene3d` / `scene3d_graph`), and Anime Pose 3D (`anime_pose`)
//! so all 3D reference tools deliver identical ink quality, shadow cleanliness, and transparent-background baking.

use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

// ───────────────────────────── HandRef-Matched Palette ─────────────────────────────

/// Warm drafting paper sRGB `#f4f1ea` (used as opaque LineArt backdrop).
pub const STYLIZED_PAPER_SRGB: [f32; 3] = [
    0xf4 as f32 / 255.0,
    0xf1 as f32 / 255.0,
    0xea as f32 / 255.0,
];
/// Crisp charcoal ink sRGB `#1d1b1a`.
pub const STYLIZED_INK_SRGB: [f32; 3] = [
    0x1d as f32 / 255.0,
    0x1b as f32 / 255.0,
    0x1a as f32 / 255.0,
];
pub const STYLIZED_INK_U8: [u8; 3] = [0x1d, 0x1b, 0x1a];

/// Two-tone Notan light surface sRGB `#ece7de`.
pub const NOTAN_LIGHT_SRGB: [f32; 3] = [
    0xec as f32 / 255.0,
    0xe7 as f32 / 255.0,
    0xde as f32 / 255.0,
];
/// Two-tone Notan shadow surface sRGB `#6f6964`.
pub const NOTAN_SHADOW_SRGB: [f32; 3] = [
    0x6f as f32 / 255.0,
    0x69 as f32 / 255.0,
    0x64 as f32 / 255.0,
];
/// Neutral warm clay base sRGB `#e7e2d8` for LineArt + Toon shading overlay.
pub const LINEART_TOON_BASE_SRGB: [f32; 3] = [
    0xe7 as f32 / 255.0,
    0xe2 as f32 / 255.0,
    0xd8 as f32 / 255.0,
];

/// Default Notan threshold (`0.35`, matching HandRef).
pub const DEFAULT_NOTAN_THRESHOLD: f32 = 0.35;
/// Default LineArt stroke width in output pixels (`1.5`, matching HandRef).
pub const DEFAULT_LINE_WIDTH: f32 = 1.5;
/// Default LineArt normal crease threshold in degrees (`12.0`, matching HandRef).
pub const DEFAULT_LINE_THRESHOLD_DEG: f32 = 12.0;
/// Default LineArt toon shade step count (`2`, matching HandRef).
pub const DEFAULT_LINE_TOON_STEPS: u8 = 2;

/// Shared tunable parameters for Notan and LineArt shading modes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StylizedShadingParams {
    pub notan_threshold: f32,
    pub line_width: f32,
    pub line_threshold_deg: f32,
    pub line_shade: bool,
    pub toon_steps: u8,
}

impl Default for StylizedShadingParams {
    fn default() -> Self {
        Self {
            notan_threshold: DEFAULT_NOTAN_THRESHOLD,
            line_width: DEFAULT_LINE_WIDTH,
            line_threshold_deg: DEFAULT_LINE_THRESHOLD_DEG,
            line_shade: false,
            toon_steps: DEFAULT_LINE_TOON_STEPS,
        }
    }
}

/// Compact per-sample surface record consumed by `resolve_lineart_buffer`.
#[derive(Debug, Clone, Copy, Default)]
pub struct StylizedLineSample {
    pub covered: bool,
    /// Positive camera-space depth in front of the camera (`> 0.0`).
    pub view_z: f32,
    /// Unit normal in view space (`+X` right, `+Y` up, `+Z` toward camera).
    pub normal_view: [f32; 3],
    /// Continuous/discrete part identifier; `|a - b| >= 0.625` draws an interior boundary line.
    pub part_id: f32,
    /// Pre-shaded sRGB surface color (`0..=1`) used when `params.line_shade == true`.
    pub shade_srgb: [f32; 3],
}

// ───────────────────────────── Color & Math Helpers ─────────────────────────────

#[inline]
pub fn srgb_to_linear_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
pub fn srgb_to_linear3(c: [f32; 3]) -> Vec3 {
    Vec3::new(
        srgb_to_linear_channel(c[0]),
        srgb_to_linear_channel(c[1]),
        srgb_to_linear_channel(c[2]),
    )
}

#[inline]
pub fn linear_to_srgb3(c: Vec3) -> [f32; 3] {
    [
        linear_to_srgb_channel(c.x),
        linear_to_srgb_channel(c.y),
        linear_to_srgb_channel(c.z),
    ]
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-8 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ───────────────────────────── Notan & Toon Evaluators ─────────────────────────────

/// Evaluate two-tone Notan sRGB color (`#ece7de` light vs `#6f6964` shadow).
///
/// Matches HandRef `createNotanMaterial`: lit iff `dot(N, L_key) >= threshold` AND `shadow_vis >= 0.5`.
#[inline]
pub fn eval_notan_srgb(ndl: f32, shadow_vis: f32, threshold: f32) -> [f32; 3] {
    let t = threshold.clamp(0.0, 0.95);
    if ndl >= t && shadow_vis >= 0.5 {
        NOTAN_LIGHT_SRGB
    } else {
        NOTAN_SHADOW_SRGB
    }
}

/// Evaluate discrete 2-step or 3-step toon gradient level (matching HandRef `createToonMaterial`).
#[inline]
pub fn eval_toon_gradient_level(ndl: f32, steps: u8) -> f32 {
    let v = ndl.clamp(0.0, 1.0);
    if steps <= 2 {
        if v < 0.5 { 70.0 / 255.0 } else { 1.0 }
    } else if v < (1.0 / 3.0) {
        55.0 / 255.0
    } else if v < (2.0 / 3.0) {
        150.0 / 255.0
    } else {
        1.0
    }
}

/// Evaluate LineArt optional 2/3-step shaded base color in sRGB (`0..=1`).
///
/// Uses `LINEART_TOON_BASE_SRGB` (`#e7e2d8`) tinted slightly by `surface_tint_srgb` (pass `[1,1,1]` for clay)
/// with directional shadow visibility and gentle studio ambient lift so dark regions stay clean.
#[inline]
pub fn eval_lineart_toon_shade_srgb(
    ndl: f32,
    shadow_vis: f32,
    surface_tint_srgb: [f32; 3],
    toon_steps: u8,
) -> [f32; 3] {
    let base_lin = srgb_to_linear3(LINEART_TOON_BASE_SRGB) * srgb_to_linear3(surface_tint_srgb);
    let irr = eval_toon_gradient_level(ndl.max(0.0), toon_steps) * shadow_vis.clamp(0.0, 1.0);
    let lit = base_lin * (0.24 + 0.76 * irr);
    linear_to_srgb3(lit)
}

// ───────────────────────────── 2×2 Premultiplied SSAA Resolve ─────────────────────────────

/// Downsample a `2×` RGBA8 image `(out_w * 2, out_h * 2)` to `(out_w, out_h)` using
/// premultiplied-alpha 2×2 box averaging so transparent silhouettes never develop dark/gray halos.
pub fn downsample_rgba_2x2_premul(ss_rgba: &[u8], out_w: u32, out_h: u32) -> Vec<u8> {
    let ow = out_w as usize;
    let oh = out_h as usize;
    let sw = ow * 2;
    let mut out = vec![0u8; ow * oh * 4];

    let process_row = |(y, row_out): (usize, &mut [u8])| {
        let sy0 = y * 2;
        let sy1 = sy0 + 1;
        for x in 0..ow {
            let sx0 = x * 2;
            let sx1 = sx0 + 1;
            let idxs = [
                (sy0 * sw + sx0) * 4,
                (sy0 * sw + sx1) * 4,
                (sy1 * sw + sx0) * 4,
                (sy1 * sw + sx1) * 4,
            ];
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for idx in idxs {
                let a = ss_rgba[idx + 3] as f32 * (1.0 / 255.0);
                pr += (ss_rgba[idx] as f32 * (1.0 / 255.0)) * a;
                pg += (ss_rgba[idx + 1] as f32 * (1.0 / 255.0)) * a;
                pb += (ss_rgba[idx + 2] as f32 * (1.0 / 255.0)) * a;
                pa += a;
            }
            let a_avg = pa * 0.25;
            let dst = x * 4;
            if a_avg > 1e-5 {
                let inv = 1.0 / pa;
                row_out[dst] = ((pr * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                row_out[dst + 1] = ((pg * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                row_out[dst + 2] = ((pb * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                row_out[dst + 3] = (a_avg.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            } else {
                row_out[dst] = 0;
                row_out[dst + 1] = 0;
                row_out[dst + 2] = 0;
                row_out[dst + 3] = 0;
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    out.par_chunks_exact_mut(ow * 4)
        .enumerate()
        .for_each(process_row);
    #[cfg(target_family = "wasm")]
    out.chunks_exact_mut(ow * 4)
        .enumerate()
        .for_each(process_row);

    out
}

// ───────────────────────────── Screen-Space LineArt Pass ─────────────────────────────

/// Resolve a `(ss_w, ss_h)` buffer of `StylizedLineSample` into `(out_w, out_h)` RGBA8.
///
/// - Supports `1×` (`ss_w == out_w, ss_h == out_h`) and `2×` SSAA (`ss_w == out_w * 2, ss_h == out_h * 2`).
/// - `focal_y` is `1.0 / tan(fov_y_rad * 0.5)` (projection matrix element `[1][1]`).
/// - Matches HandRef `LineArtPass.ts`:
///   - Outer silhouette edge (`covered != neighbor.covered`)
///   - Discrete part boundary (`|part_a - part_b| >= 0.625`)
///   - View-space tangent-plane self-occlusion gap (`smoothstep(1.0, 2.5, gap)`)
///   - View-space normal crease (`smoothstep(crease_lo, crease_hi, |dn|^2)` with 10° ramp)
///   - Pure `#1d1b1a` transparent-background ink when `transparent_bg && !params.line_shade`
pub fn resolve_lineart_buffer(
    samples: &[StylizedLineSample],
    ss_w: u32,
    ss_h: u32,
    out_w: u32,
    out_h: u32,
    focal_y: f32,
    params: StylizedShadingParams,
    transparent_bg: bool,
) -> Vec<u8> {
    let sw = ss_w as usize;
    let sh = ss_h as usize;
    let ow = out_w as usize;
    let oh = out_h as usize;
    if sw == 0 || sh == 0 || ow == 0 || oh == 0 || samples.len() < sw * sh {
        return vec![0u8; ow * oh * 4];
    }

    let dpr = (ss_w as f32 / out_w as f32).max(1.0);
    let line_width_px = params.line_width.clamp(0.4, 6.0) * dpr;
    let radius_rim = line_width_px * 0.5;
    let radius_inner = line_width_px * 0.35;

    let angle_rad = params.line_threshold_deg.clamp(1.0, 80.0).to_radians();
    let angle_hi_rad = (params.line_threshold_deg.clamp(1.0, 80.0) + 10.0).to_radians();
    let crease_lo = (2.0 - 2.0 * angle_rad.cos()).max(1e-5);
    let crease_hi = (2.0 - 2.0 * angle_hi_rad.cos()).max(crease_lo + 1e-4);

    // Camera-space pixel edge length at depth = 1.0 (matches LineArtPass.ts:118).
    let pixel_scale = 2.0 / (focal_y.max(0.1) * ss_h as f32);
    let half_w = 0.5 * ss_w as f32;
    let half_h = 0.5 * ss_h as f32;

    let paper_lin = srgb_to_linear3(STYLIZED_PAPER_SRGB);
    let ink_lin = srgb_to_linear3(STYLIZED_INK_SRGB);
    let use_shade = params.line_shade;

    const DIRS: [(i32, i32); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];

    let view_point = |x: i32, y: i32, view_z: f32| -> Vec3 {
        let ox = (x as f32 + 0.5 - half_w) * pixel_scale;
        let oy = (half_h - (y as f32 + 0.5)) * pixel_scale;
        Vec3::new(ox * view_z, oy * view_z, -view_z)
    };

    let mut ss_rgba = vec![0u8; sw * sh * 4];
    let max_x = ss_w as i32 - 1;
    let max_y = ss_h as i32 - 1;

    let eval_row = |(y_usize, row_rgba): (usize, &mut [u8])| {
        let y = y_usize as i32;
        for x in 0..ss_w as i32 {
            let center = samples[y_usize * sw + x as usize];
            let covered = center.covered;
            let p_center = if covered {
                view_point(x, y, center.view_z)
            } else {
                Vec3::ZERO
            };
            let n_center = Vec3::from_array(center.normal_view);

            let mut line = 0.0f32;

            for (di, &(dx, dy)) in DIRS.iter().enumerate() {
                let diag = if di < 4 {
                    1.0f32
                } else {
                    std::f32::consts::FRAC_1_SQRT_2
                };
                let step_rim = radius_rim * diag;
                let step_inner = radius_inner * diag;
                let floor_rim = step_rim.floor() as i32;
                let frac_rim = step_rim.fract();
                let floor_inner = step_inner.floor() as i32;
                let frac_inner = step_inner.fract();

                for j in 0..2i32 {
                    let dist_rim = floor_rim + j;
                    let w_rim = if j == 0 { 1.0 } else { frac_rim };
                    if dist_rim > 0 && w_rim > line {
                        let rx = (x + dx * dist_rim).clamp(0, max_x);
                        let ry = (y + dy * dist_rim).clamp(0, max_y);
                        let neigh_cov = samples[ry as usize * sw + rx as usize].covered;
                        if covered != neigh_cov {
                            line = w_rim;
                        }
                    }

                    let dist_inner = floor_inner + j;
                    let w_inner = if j == 0 { 1.0 } else { frac_inner };
                    if covered && dist_inner > 0 && w_inner > line {
                        let nx = (x + dx * dist_inner).clamp(0, max_x);
                        let ny = (y + dy * dist_inner).clamp(0, max_y);
                        let s = samples[ny as usize * sw + nx as usize];
                        if s.covered {
                            let inner = if (s.part_id - center.part_id).abs() >= 0.625 {
                                1.0
                            } else {
                                let p_neigh = view_point(nx, ny, s.view_z);
                                let delta = p_neigh - p_center;
                                // View-space +Z points toward camera: delta.z > 0 means neighbor is in front.
                                let gap =
                                    n_center.dot(delta) / (center.view_z.max(1e-4) * pixel_scale);
                                let occlusion = if delta.z > 0.0 {
                                    smoothstep(1.0, 2.5, gap)
                                } else {
                                    0.0
                                };
                                let dn = Vec3::from_array(s.normal_view) - n_center;
                                let crease = smoothstep(crease_lo, crease_hi, dn.length_squared());
                                occlusion.max(crease)
                            };
                            line = line.max(w_inner * inner);
                        }
                    }
                }
            }

            line = line.clamp(0.0, 1.0);
            let dst = (x as usize) * 4;
            if transparent_bg {
                if !use_shade {
                    // Pure ink `#1d1b1a` on transparent background.
                    let a = (line * 255.0 + 0.5) as u8;
                    if a == 0 {
                        row_rgba[dst] = 0;
                        row_rgba[dst + 1] = 0;
                        row_rgba[dst + 2] = 0;
                        row_rgba[dst + 3] = 0;
                    } else {
                        row_rgba[dst] = STYLIZED_INK_U8[0];
                        row_rgba[dst + 1] = STYLIZED_INK_U8[1];
                        row_rgba[dst + 2] = STYLIZED_INK_U8[2];
                        row_rgba[dst + 3] = a;
                    }
                } else if covered {
                    let shade_lin = srgb_to_linear3(center.shade_srgb);
                    let base_lin = paper_lin.lerp(shade_lin, 0.85);
                    let final_srgb = linear_to_srgb3(base_lin.lerp(ink_lin, line));
                    row_rgba[dst] = (final_srgb[0] * 255.0 + 0.5) as u8;
                    row_rgba[dst + 1] = (final_srgb[1] * 255.0 + 0.5) as u8;
                    row_rgba[dst + 2] = (final_srgb[2] * 255.0 + 0.5) as u8;
                    row_rgba[dst + 3] = 255;
                } else {
                    // Exterior silhouette ink fringe outside covered object on transparent background.
                    let a = (line * 255.0 + 0.5) as u8;
                    if a == 0 {
                        row_rgba[dst] = 0;
                        row_rgba[dst + 1] = 0;
                        row_rgba[dst + 2] = 0;
                        row_rgba[dst + 3] = 0;
                    } else {
                        row_rgba[dst] = STYLIZED_INK_U8[0];
                        row_rgba[dst + 1] = STYLIZED_INK_U8[1];
                        row_rgba[dst + 2] = STYLIZED_INK_U8[2];
                        row_rgba[dst + 3] = a;
                    }
                }
            } else {
                let base_lin = if use_shade && covered {
                    paper_lin.lerp(srgb_to_linear3(center.shade_srgb), 0.85)
                } else {
                    paper_lin
                };
                let final_srgb = linear_to_srgb3(base_lin.lerp(ink_lin, line));
                row_rgba[dst] = (final_srgb[0] * 255.0 + 0.5) as u8;
                row_rgba[dst + 1] = (final_srgb[1] * 255.0 + 0.5) as u8;
                row_rgba[dst + 2] = (final_srgb[2] * 255.0 + 0.5) as u8;
                row_rgba[dst + 3] = 255;
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    ss_rgba
        .par_chunks_exact_mut(sw * 4)
        .enumerate()
        .for_each(eval_row);
    #[cfg(target_family = "wasm")]
    ss_rgba
        .chunks_exact_mut(sw * 4)
        .enumerate()
        .for_each(eval_row);

    if ss_w == out_w * 2 && ss_h == out_h * 2 {
        downsample_rgba_2x2_premul(&ss_rgba, out_w, out_h)
    } else {
        ss_rgba
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notan_respects_threshold_and_shadow() {
        assert_eq!(eval_notan_srgb(0.6, 1.0, 0.35), NOTAN_LIGHT_SRGB);
        assert_eq!(eval_notan_srgb(0.2, 1.0, 0.35), NOTAN_SHADOW_SRGB);
        assert_eq!(eval_notan_srgb(0.8, 0.25, 0.35), NOTAN_SHADOW_SRGB);
    }

    #[test]
    fn lineart_draws_silhouette_part_and_occlusion_on_transparent_bg() {
        let out_w = 64u32;
        let out_h = 64u32;
        let ss_w = out_w * 2;
        let ss_h = out_h * 2;
        let mut samples = vec![StylizedLineSample::default(); (ss_w * ss_h) as usize];
        for y in 24..104 {
            for x in 24..104 {
                let idx = (y * ss_w + x) as usize;
                let part = if x < 64 { 1.0 } else { 2.0 };
                samples[idx] = StylizedLineSample {
                    covered: true,
                    view_z: 2.0,
                    normal_view: [0.0, 0.0, 1.0],
                    part_id: part,
                    shade_srgb: LINEART_TOON_BASE_SRGB,
                };
            }
        }
        let rgba = resolve_lineart_buffer(
            &samples,
            ss_w,
            ss_h,
            out_w,
            out_h,
            2.5,
            StylizedShadingParams::default(),
            true,
        );
        // Far corner must be completely transparent
        assert_eq!(rgba[3], 0);
        // Interior flat region away from part seam (x=20, y=32) must be transparent
        assert_eq!(rgba[(32 * out_w + 20) as usize * 4 + 3], 0);
        // Part boundary splits between x=31 (ss_x=63) and x=32 (ss_x=64): ~1.05 px stroke => ~134/255 on each side
        let seam_l = rgba[(32 * out_w + 31) as usize * 4 + 3];
        let seam_r = rgba[(32 * out_w + 32) as usize * 4 + 3];
        assert!(
            seam_l >= 120 && seam_r >= 120,
            "expected symmetric seam ink across x=31..32, got left={seam_l}, right={seam_r}"
        );
        // Silhouette boundary at x=12, y=32 must have strong ink alpha
        let sil_a = rgba[(32 * out_w + 12) as usize * 4 + 3];
        assert!(
            sil_a >= 120,
            "expected strong silhouette ink, got alpha={sil_a}"
        );
    }
}
