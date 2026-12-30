//! Universal HandRef 1:1 studio renderer and transparent-background canvas baking pipeline.
//!
//! Aligned 1:1 with the reference HandRef WebGL/Three.js rendering architecture:
//! - `Lighting.ts`: Three-point camera-relative lighting + `2048×2048` front-face orthographic
//!   shadow map (`SHADOW_EXTENT = 0.32`, `near = 0.05`, `far = 2.0`, `normalBias = 0.0015`,
//!   `bias = -0.0002`) with sub-texel `2×2` bilinear `5×5` Gaussian/disk PCF (`radius = 3`),
//!   6-panel `RoomEnvironment` PMREM studio IBL (diffuse irradiance + roughness-convolved specular
//!   & clearcoat softbox radiance), and `HemisphereLight('#f2f4ff', '#3a3430')`;
//! - `materials.ts` & `Shading.ts`: Physical `RE_Direct_Skin` subsurface scattering (wrap
//!   terminator + backlight transmission), physical `FabricFinish` (GGX specular with
//!   `KHR_materials_specular`, GGX clearcoat, Estevez-Kulla Charlie sheen + Neubelt visibility),
//!   `SeamTexture` bilinear albedo & Mikkelsen `dHdxy_fwd` + `perturbNormalArb` UV bump mapping
//!   (`SEAM_BUMP = 1.5`), `Notan` two-tone key+shadow step, `MeshToonMaterial` 2/3-step gradient,
//!   and Khronos PBR `NeutralToneMapping`;
//! - `LineArtPass.ts` & `apparentRidges.ts`: True `2×` SSAA (`dpr = 2.0`) screen-space line art
//!   with per-vertex floating-point `part_ids` (`PART_STEP = 4/255`, `sameSurface` `< 0.625`
//!   ignoring half-step `0.5` gradients), `1×` CSS-resolution Sobel `RIDGE_FIELD`, true bilinear
//!   `tRidge` sampling with boundary weight normalization and 3-point parabola subpixel peak fit;
//! - `CameraRig.ts`: Exact perspective frustum auto-framing (`fit_camera_to_points`,
//!   `DEFAULT_CAMERA_FILL = 0.86`) plus `orbit_camera`, `trackball_orbit_camera`, `pan_camera`,
//!   `zoom_camera`, `hitchcock_fov`, `screen_ray`, `project_point`, and 2D `ViewportOverlay`.

use glam::{Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

#[cfg(test)]
use super::types::MeshMaterialKind;
use super::types::{
    FabricFinish, HandRefCamera, HandRefLight, HandRefShading, HandRefShadingMode, RenderMesh,
    ViewportOverlay,
};

mod camera;
pub mod gpu;
mod lighting_shadow;
mod overlay;
mod raster_shade;

#[cfg(test)]
mod tests;

pub use camera::{
    HANDREF_LIGHT_PRESETS, HandRefLightPreset, fit_camera_to_points, hitchcock_fov,
    light_preset_by_id, orbit_camera, pan_camera, project_point, screen_ray, screen_ray_uv,
    trackball_orbit_camera, zoom_camera,
};
pub use overlay::draw_overlay;

use camera::{CameraBasis, linear_to_srgb, smoothstep, srgb_to_linear, to_u8};
use lighting_shadow::{ResolvedMeshMaterial, ShadowMap, resolve_lighting};
use raster_shade::{
    GBufferPixel, compute_ridge_field, eval_ridge_line, is_fabric_alpha, pack_part_alpha,
    rasterize_gbuffer, reconstruct_view_pos, same_surface_alpha, shade_skin_pixel,
    shade_toon_pixel_linear,
};

// ───────────────────────────── Constants & Presets ─────────────────────────────

const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;
const NEAR_PLANE: f32 = 0.01;
const MIN_CAMERA_DIST: f32 = 0.05;
const MAX_CAMERA_DIST: f32 = 5.0;
const MIN_FOV_DEG: f32 = 8.0;
const MAX_FOV_DEG: f32 = 100.0;

/// Maximum internal supersampled side dimension (`2048 * 2 = 4096`, preserving full 2× SSAA up to 2K bakes).
const MAX_SSAA_SIDE: usize = 4096;

/// Fixed 2048×2048 orthographic shadow map matching `Lighting.ts` (`shadow.mapSize.set(2048, 2048)`).
const SHADOW_MAP_SIZE: usize = 2048;
/// Default orthographic shadow camera half-extent in meters (`Lighting.ts`: `SHADOW_EXTENT = 0.32`).
const DEFAULT_SHADOW_EXTENT: f32 = 0.32;
/// Base directional light distance in meters (`Lighting.ts`: `LIGHT_DISTANCE = 1`).
const BASE_LIGHT_DISTANCE: f32 = 1.0;

/// Default perspective camera viewport fill factor (`CameraRig.ts`: `fill = 0.86`, 7% margin per side).
pub const DEFAULT_CAMERA_FILL: f32 = 0.86;

/// Part ID threshold matching HandRef's `FABRIC_ID = 6` (buttons = 5, fabric >= 6).
pub const FABRIC_PART_ID: u8 = 6;

/// Alpha step per integer part ID in `LineArtPass.ts` (`PART_STEP = 4 / 255`).
const PART_STEP: f32 = 4.0 / 255.0;
/// Upper alpha boundary for `isFabric(id)` (`1.0 - PART_STEP * (FABRIC_ID - 0.5)`).
const FABRIC_ALPHA_LIMIT: f32 = 1.0 - PART_STEP * (FABRIC_PART_ID as f32 - 0.5);
/// Tolerance for `sameSurface(a, b)` (`PART_STEP * 0.625` -> `|part_a - part_b| < 0.625`).
const SAME_SURFACE_ALPHA_EPS: f32 = PART_STEP * 0.625;

const PAPER_SRGB: Vec3 = Vec3::new(
    0xf4 as f32 / 255.0,
    0xf1 as f32 / 255.0,
    0xea as f32 / 255.0,
);
const INK_SRGB: Vec3 = Vec3::new(
    0x1d as f32 / 255.0,
    0x1b as f32 / 255.0,
    0x1a as f32 / 255.0,
);
const INK_RGBA_U8: [u8; 3] = [0x1d, 0x1b, 0x1a];
const NOTAN_LIGHT_SRGB: Vec3 = Vec3::new(
    0xec as f32 / 255.0,
    0xe7 as f32 / 255.0,
    0xde as f32 / 255.0,
);
const NOTAN_SHADOW_SRGB: Vec3 = Vec3::new(
    0x6f as f32 / 255.0,
    0x69 as f32 / 255.0,
    0x64 as f32 / 255.0,
);
const TOON_BASE_SRGB: Vec3 = Vec3::new(
    0xe7 as f32 / 255.0,
    0xe2 as f32 / 255.0,
    0xd8 as f32 / 255.0,
);

/// Standard HandRef skin tone palette (sRGB 0..=1).
pub const HANDREF_SKIN_TONES: [[f32; 3]; 4] = [
    [
        0xf1 as f32 / 255.0,
        0xc7 as f32 / 255.0,
        0xa8 as f32 / 255.0,
    ],
    [
        0xd9 as f32 / 255.0,
        0xa0 as f32 / 255.0,
        0x7c as f32 / 255.0,
    ],
    [
        0xa8 as f32 / 255.0,
        0x71 as f32 / 255.0,
        0x4f as f32 / 255.0,
    ],
    [
        0x6b as f32 / 255.0,
        0x46 as f32 / 255.0,
        0x30 as f32 / 255.0,
    ],
];

/// Standard HandRef viewport backgrounds (sRGB 0..=1).
pub const HANDREF_BACKGROUNDS: [[f32; 3]; 4] = [
    [
        0xf2 as f32 / 255.0,
        0xf3 as f32 / 255.0,
        0xf5 as f32 / 255.0,
    ],
    [
        0xe6 as f32 / 255.0,
        0xe4 as f32 / 255.0,
        0xdf as f32 / 255.0,
    ],
    [
        0x78 as f32 / 255.0,
        0x78 as f32 / 255.0,
        0x78 as f32 / 255.0,
    ],
    [
        0x17 as f32 / 255.0,
        0x17 as f32 / 255.0,
        0x17 as f32 / 255.0,
    ],
];

/// Dress form linen finish (`dressForm.ts`: `DRESS_FORM_FINISH`).
const DRESS_FORM_FINISH: FabricFinish = FabricFinish {
    roughness: 0.9,
    sheen: 0.35,
    sheen_roughness: 0.7,
    specular_intensity: 0.2,
    clearcoat: 0.0,
    clearcoat_roughness: 0.0,
};

/// Waxed leather & horn buckle finish (`garments.ts`: `BELT_FINISH`).
const BELT_FINISH: FabricFinish = FabricFinish {
    roughness: 0.5,
    sheen: 0.0,
    sheen_roughness: 0.0,
    specular_intensity: 0.5,
    clearcoat: 0.3,
    clearcoat_roughness: 0.4,
};

/// Physical skin finish (`materials.ts`: `createSkinMaterial`).
const SKIN_FINISH: FabricFinish = FabricFinish {
    roughness: 0.52,
    sheen: 0.35,
    sheen_roughness: 0.6,
    specular_intensity: 0.55,
    clearcoat: 0.04,
    clearcoat_roughness: 0.5,
};

#[inline]
fn resolve_supersample_dimensions(width: usize, height: usize) -> (usize, usize, bool) {
    if width.saturating_mul(2) <= MAX_SSAA_SIDE && height.saturating_mul(2) <= MAX_SSAA_SIDE {
        (width * 2, height * 2, true)
    } else {
        (width, height, false)
    }
}

/// Average `N` RGBA `[0..1]` supersamples using Premultiplied Alpha when `transparent_bg == true`
/// so silhouette edges never suffer from gray/black background color bleeding.
#[inline]
fn resolve_rgba_samples(samples: &[[f32; 4]], transparent_bg: bool, dst: &mut [u8]) {
    let inv_n = 1.0 / samples.len() as f32;
    if transparent_bg {
        let mut pm_r = 0.0f32;
        let mut pm_g = 0.0f32;
        let mut pm_b = 0.0f32;
        let mut sum_a = 0.0f32;
        for s in samples {
            let a = s[3];
            pm_r += s[0] * a;
            pm_g += s[1] * a;
            pm_b += s[2] * a;
            sum_a += a;
        }
        let out_a = sum_a * inv_n;
        let a_u8 = to_u8(out_a);
        if a_u8 == 0 || sum_a <= 1e-6 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            let inv_sum_a = 1.0 / sum_a;
            dst[0] = to_u8(pm_r * inv_sum_a);
            dst[1] = to_u8(pm_g * inv_sum_a);
            dst[2] = to_u8(pm_b * inv_sum_a);
            dst[3] = a_u8;
        }
    } else {
        let mut r = 0.0f32;
        let mut g = 0.0f32;
        let mut b = 0.0f32;
        for s in samples {
            r += s[0];
            g += s[1];
            b += s[2];
        }
        dst[0] = to_u8(r * inv_n);
        dst[1] = to_u8(g * inv_n);
        dst[2] = to_u8(b * inv_n);
        dst[3] = 255;
    }
}

/// Render meshes into an RGBA8 buffer (`width * height * 4` bytes, row-major, sRGB,
/// non-premultiplied alpha). Pass `overlay = None` for clean canvas baking.
pub fn render_handref(
    meshes: &[RenderMesh],
    camera: &HandRefCamera,
    light: &HandRefLight,
    shading: &HandRefShading,
    overlay: Option<&ViewportOverlay>,
    size: (u32, u32),
) -> Vec<u8> {
    let width = size.0.max(1) as usize;
    let height = size.1.max(1) as usize;
    let (ss_w, ss_h, is_2x) = resolve_supersample_dimensions(width, height);

    let basis = CameraBasis::from_camera(camera, size.0.max(1), size.1.max(1));
    let lighting = resolve_lighting(&basis, light);
    let resolved_mats: Vec<ResolvedMeshMaterial<'_>> =
        meshes.iter().map(ResolvedMeshMaterial::from_mesh).collect();
    let (gbuf, tris) = rasterize_gbuffer(meshes, &basis, ss_w, ss_h);

    let need_shadow = matches!(
        shading.mode,
        HandRefShadingMode::Skin | HandRefShadingMode::Notan
    ) || (shading.mode == HandRefShadingMode::LineArt && shading.line_shade);
    let shadow = if need_shadow {
        Some(ShadowMap::build(meshes, lighting.key_dir, SHADOW_MAP_SIZE))
    } else {
        None
    };

    let pixel_scale = 2.0 / (basis.focal_y * ss_h as f32);
    let bg_srgb = Vec3::from_array(shading.background);
    let skin_tone_lin = srgb_to_linear(Vec3::from_array(shading.skin_tone));
    let mut out = vec![0u8; width * height * 4];

    match shading.mode {
        HandRefShadingMode::Skin | HandRefShadingMode::Notan => {
            let shadow_ref = shadow.as_ref().unwrap();
            let is_notan = shading.mode == HandRefShadingMode::Notan;
            let notan_thresh = shading.notan_threshold;
            let transparent_bg = shading.transparent_bg;

            let eval_sample = |sx: usize, sy: usize| -> [f32; 4] {
                let pix = &gbuf[sy * ss_w + sx];
                if pix.tri_idx == u32::MAX {
                    return if transparent_bg {
                        [0.0, 0.0, 0.0, 0.0]
                    } else {
                        [bg_srgb.x, bg_srgb.y, bg_srgb.z, 1.0]
                    };
                }
                let view_pos = reconstruct_view_pos(sx, sy, pix.depth, ss_w, ss_h, pixel_scale);
                let world_pos = basis.eye + basis.view_dir_to_world(view_pos);
                let geom_world_normal = basis
                    .view_dir_to_world(Vec3::from_array(pix.normal_view))
                    .normalize_or_zero();

                let fg_srgb = if is_notan {
                    let ndl = geom_world_normal.dot(lighting.key_dir);
                    if ndl >= notan_thresh
                        && shadow_ref.sample_pcf(world_pos, geom_world_normal) >= 0.5
                    {
                        NOTAN_LIGHT_SRGB
                    } else {
                        NOTAN_SHADOW_SRGB
                    }
                } else {
                    shade_skin_pixel(
                        pix,
                        sx,
                        sy,
                        ss_w,
                        ss_h,
                        pixel_scale,
                        &tris,
                        &resolved_mats,
                        &basis,
                        view_pos,
                        world_pos,
                        geom_world_normal,
                        &lighting,
                        shadow_ref,
                        skin_tone_lin,
                    )
                };
                [fg_srgb.x, fg_srgb.y, fg_srgb.z, 1.0]
            };

            let shade_row = |y: usize, row_rgba: &mut [u8]| {
                if is_2x {
                    let sy0 = y * 2;
                    let sy1 = sy0 + 1;
                    for x in 0..width {
                        let sx0 = x * 2;
                        let sx1 = sx0 + 1;
                        let samples = [
                            eval_sample(sx0, sy0),
                            eval_sample(sx1, sy0),
                            eval_sample(sx0, sy1),
                            eval_sample(sx1, sy1),
                        ];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                } else {
                    for x in 0..width {
                        let samples = [eval_sample(x, y)];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            {
                out.par_chunks_mut(width * 4)
                    .enumerate()
                    .for_each(|(y, row)| shade_row(y, row));
            }
            #[cfg(target_family = "wasm")]
            {
                for (y, row) in out.chunks_mut(width * 4).enumerate() {
                    shade_row(y, row);
                }
            }
        }
        HandRefShadingMode::LineArt => {
            let has_fabric = meshes.iter().any(|m| {
                m.part_id >= FABRIC_PART_ID
                    || m.part_ids
                        .as_ref()
                        .is_some_and(|pids| pids.iter().any(|&p| p > FABRIC_PART_ID as f32 - 0.5))
            });
            let ridge_field = if has_fabric {
                Some(compute_ridge_field(&gbuf, ss_w, ss_h, width, height))
            } else {
                None
            };

            let dpr = ss_w as f32 / width as f32;
            let angle = shading.line_threshold_deg.clamp(1.0, 89.0) * DEG_TO_RAD;
            let crease_min = 2.0 - 2.0 * angle.cos();
            let crease_max = 2.0 - 2.0 * (angle + 10.0 * DEG_TO_RAD).cos();
            let line_width = shading.line_width.clamp(0.5, 8.0) * dpr;
            let rad_out = line_width * 0.5;
            let rad_in = line_width * 0.35;
            let use_shade = shading.line_shade;
            let transparent_bg = shading.transparent_bg;
            let toon_steps = shading.toon_steps;
            let shadow_ref = shadow.as_ref();
            let paper_lin = srgb_to_linear(PAPER_SRGB);
            let ink_lin = srgb_to_linear(INK_SRGB);

            const DIRS: [(isize, isize); 8] = [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
                (-1, -1),
            ];
            let last_x = (ss_w - 1) as isize;
            let last_y = (ss_h - 1) as isize;

            let eval_line_sample = |sx: usize, sy: usize| -> (f32, &GBufferPixel, Vec3, Vec3) {
                let center = &gbuf[sy * ss_w + sx];
                let covered = center.tri_idx != u32::MAX;
                let center_a = if covered {
                    pack_part_alpha(center.part)
                } else {
                    0.0
                };
                let center_n = Vec3::from_array(center.normal_view);
                let center_p = if covered {
                    reconstruct_view_pos(sx, sy, center.depth, ss_w, ss_h, pixel_scale)
                } else {
                    Vec3::ZERO
                };

                let mut line = if let Some(rf) = &ridge_field {
                    if is_fabric_alpha(center_a) {
                        let uv = Vec2::new(
                            (sx as f32 + 0.5) / ss_w as f32,
                            (sy as f32 + 0.5) / ss_h as f32,
                        );
                        eval_ridge_line(
                            rf, width, height, ss_w, ss_h, uv, rad_in, crease_min, crease_max,
                        )
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                for (di, &(dx, dy)) in DIRS.iter().enumerate() {
                    let scale = if di < 4 {
                        1.0
                    } else {
                        std::f32::consts::FRAC_1_SQRT_2
                    };
                    let step_out = rad_out * scale;
                    let step_in = rad_in * scale;
                    for j in 0..2 {
                        let dist_out = step_out.floor() as isize + j;
                        let dist_in = step_in.floor() as isize + j;
                        let w_out = if j == 0 { 1.0 } else { step_out.fract() };
                        let w_in = if j == 0 { 1.0 } else { step_in.fract() };

                        if dist_out > 0 && w_out > line {
                            let rx = (sx as isize + dx * dist_out).clamp(0, last_x) as usize;
                            let ry = (sy as isize + dy * dist_out).clamp(0, last_y) as usize;
                            let rim_cov = gbuf[ry * ss_w + rx].tri_idx != u32::MAX;
                            if covered != rim_cov {
                                line = w_out;
                            }
                        }
                        if covered && dist_in > 0 && w_in > line {
                            let px_n = (sx as isize + dx * dist_in).clamp(0, last_x) as usize;
                            let py_n = (sy as isize + dy * dist_in).clamp(0, last_y) as usize;
                            let s = &gbuf[py_n * ss_w + px_n];
                            if s.tri_idx != u32::MAX {
                                let s_a = pack_part_alpha(s.part);
                                let inner = if !same_surface_alpha(s_a, center_a) {
                                    1.0
                                } else {
                                    let sp = reconstruct_view_pos(
                                        px_n,
                                        py_n,
                                        s.depth,
                                        ss_w,
                                        ss_h,
                                        pixel_scale,
                                    );
                                    let delta = sp - center_p;
                                    let gap = center_n.dot(delta) / (-center_p.z * pixel_scale);
                                    let occlusion = if delta.z > 0.0 {
                                        smoothstep(1.0, 2.5, gap)
                                    } else {
                                        0.0
                                    };
                                    if is_fabric_alpha(center_a) {
                                        occlusion
                                    } else {
                                        let dn = Vec3::from_array(s.normal_view) - center_n;
                                        occlusion.max(smoothstep(
                                            crease_min,
                                            crease_max,
                                            dn.length_squared(),
                                        ))
                                    }
                                };
                                line = line.max(w_in * inner);
                            }
                        }
                    }
                }

                (line.clamp(0.0, 1.0), center, center_p, center_n)
            };

            let eval_rgba_sample = |sx: usize, sy: usize| -> [f32; 4] {
                let (line, center, center_p, center_n) = eval_line_sample(sx, sy);
                let covered = center.tri_idx != u32::MAX;
                if transparent_bg {
                    if !use_shade {
                        [INK_SRGB.x, INK_SRGB.y, INK_SRGB.z, line]
                    } else if !covered {
                        if line <= 0.0 {
                            [0.0, 0.0, 0.0, 0.0]
                        } else {
                            [INK_SRGB.x, INK_SRGB.y, INK_SRGB.z, line]
                        }
                    } else {
                        let world_pos = basis.eye + basis.view_dir_to_world(center_p);
                        let world_normal = basis.view_dir_to_world(center_n).normalize_or_zero();
                        let shade_lin = shade_toon_pixel_linear(
                            center,
                            &tris,
                            &resolved_mats,
                            world_pos,
                            world_normal,
                            &lighting,
                            shadow_ref.unwrap(),
                            toon_steps,
                        );
                        let base_lin = paper_lin.lerp(shade_lin, 0.85);
                        let col_srgb = linear_to_srgb(base_lin.lerp(ink_lin, line));
                        [col_srgb.x, col_srgb.y, col_srgb.z, 1.0]
                    }
                } else {
                    let base_lin = if use_shade && covered {
                        let world_pos = basis.eye + basis.view_dir_to_world(center_p);
                        let world_normal = basis.view_dir_to_world(center_n).normalize_or_zero();
                        let shade_lin = shade_toon_pixel_linear(
                            center,
                            &tris,
                            &resolved_mats,
                            world_pos,
                            world_normal,
                            &lighting,
                            shadow_ref.unwrap(),
                            toon_steps,
                        );
                        paper_lin.lerp(shade_lin, 0.85)
                    } else {
                        paper_lin
                    };
                    let col_srgb = linear_to_srgb(base_lin.lerp(ink_lin, line));
                    [col_srgb.x, col_srgb.y, col_srgb.z, 1.0]
                }
            };

            let shade_row = |y: usize, row_rgba: &mut [u8]| {
                if transparent_bg && !use_shade {
                    // Pure ink transparent-background fast path: exact `#1d1b1a` RGB + 2× SSAA alpha
                    if is_2x {
                        let sy0 = y * 2;
                        let sy1 = sy0 + 1;
                        for x in 0..width {
                            let sx0 = x * 2;
                            let sx1 = sx0 + 1;
                            let a = 0.25
                                * (eval_line_sample(sx0, sy0).0
                                    + eval_line_sample(sx1, sy0).0
                                    + eval_line_sample(sx0, sy1).0
                                    + eval_line_sample(sx1, sy1).0);
                            let a_u8 = to_u8(a);
                            let dst = &mut row_rgba[x * 4..x * 4 + 4];
                            if a_u8 == 0 {
                                dst.copy_from_slice(&[0, 0, 0, 0]);
                            } else {
                                dst[0] = INK_RGBA_U8[0];
                                dst[1] = INK_RGBA_U8[1];
                                dst[2] = INK_RGBA_U8[2];
                                dst[3] = a_u8;
                            }
                        }
                    } else {
                        for x in 0..width {
                            let a_u8 = to_u8(eval_line_sample(x, y).0);
                            let dst = &mut row_rgba[x * 4..x * 4 + 4];
                            if a_u8 == 0 {
                                dst.copy_from_slice(&[0, 0, 0, 0]);
                            } else {
                                dst[0] = INK_RGBA_U8[0];
                                dst[1] = INK_RGBA_U8[1];
                                dst[2] = INK_RGBA_U8[2];
                                dst[3] = a_u8;
                            }
                        }
                    }
                } else if is_2x {
                    let sy0 = y * 2;
                    let sy1 = sy0 + 1;
                    for x in 0..width {
                        let sx0 = x * 2;
                        let sx1 = sx0 + 1;
                        let samples = [
                            eval_rgba_sample(sx0, sy0),
                            eval_rgba_sample(sx1, sy0),
                            eval_rgba_sample(sx0, sy1),
                            eval_rgba_sample(sx1, sy1),
                        ];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                } else {
                    for x in 0..width {
                        let samples = [eval_rgba_sample(x, y)];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            {
                out.par_chunks_mut(width * 4)
                    .enumerate()
                    .for_each(|(y, row)| shade_row(y, row));
            }
            #[cfg(target_family = "wasm")]
            {
                for (y, row) in out.chunks_mut(width * 4).enumerate() {
                    shade_row(y, row);
                }
            }
        }
    }

    if let Some(ov) = overlay {
        draw_overlay(&mut out, width, height, ov);
    }

    out
}
