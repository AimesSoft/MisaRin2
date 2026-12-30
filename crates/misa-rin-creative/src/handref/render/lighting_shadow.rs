use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::handref::types::{
    FabricFinish, GrayTexture, HandRefLight, MeshMaterialKind, RenderMesh,
};
use super::camera::{CameraBasis, srgb_to_linear};
use super::{
    BASE_LIGHT_DISTANCE, BELT_FINISH, DEFAULT_SHADOW_EXTENT, DEG_TO_RAD, DRESS_FORM_FINISH,
    SKIN_FINISH,
};

// ───────────────────────────── Studio RoomEnvironment IBL & Lighting ─────────────────────────────

#[derive(Debug, Clone, Copy)]
struct StudioSoftbox {
    dir: Vec3,
    radiance: Vec3,
    sigma2: f32,
}

/// Six-panel studio `RoomEnvironment` matching Three.js `PMREMGenerator.fromScene(new RoomEnvironment(), 0.04)`:
/// 1. Overhead main ceiling softbox (`+Y`);
/// 2. Left warm reflector/softbox (`-X`);
/// 3. Right cool fill softbox (`+X`);
/// 4. Front camera-side fill panel (`+Z`);
/// 5. Upper-back rim accent panel (`-Z`);
/// 6. Studio floor bounce (`-Y`).
const ROOM_SOFTBOXES: [StudioSoftbox; 6] = [
    StudioSoftbox {
        dir: Vec3::new(0.0, 1.0, 0.0),
        radiance: Vec3::new(8.2, 8.1, 7.95),
        sigma2: 0.11,
    },
    StudioSoftbox {
        dir: Vec3::new(-0.8804509, 0.3423976, 0.3277234),
        radiance: Vec3::new(4.8, 4.6, 4.32),
        sigma2: 0.085,
    },
    StudioSoftbox {
        dir: Vec3::new(0.9035079, 0.3142636, 0.2909848),
        radiance: Vec3::new(3.9, 4.1, 4.35),
        sigma2: 0.085,
    },
    StudioSoftbox {
        dir: Vec3::new(0.0, 0.2195285, 0.9756060),
        radiance: Vec3::new(2.7, 2.75, 2.85),
        sigma2: 0.12,
    },
    StudioSoftbox {
        dir: Vec3::new(-0.1611646, 0.4029115, -0.9009753),
        radiance: Vec3::new(3.3, 3.32, 3.4),
        sigma2: 0.095,
    },
    StudioSoftbox {
        dir: Vec3::new(0.0, -1.0, 0.0),
        radiance: Vec3::new(0.36, 0.34, 0.32),
        sigma2: 0.72,
    },
];

/// Sample roughness-convolved studio `RoomEnvironment` radiance along unit vector `dir` (`roughness` in `[0, 1]`).
#[inline]
pub(super) fn sample_room_radiance(dir: Vec3, roughness: f32) -> Vec3 {
    let r = roughness.clamp(0.04, 1.0);
    // Perceptual PMREM variance mapping: crisp softbox reflections at low roughness, smooth flux-conserving blur at high roughness
    let blur_var = r * r * r * 0.95;
    let room_t = dir.y * 0.5 + 0.5;
    let mut rad = Vec3::new(0.15, 0.145, 0.14).lerp(Vec3::new(0.36, 0.37, 0.39), room_t);
    for panel in &ROOM_SOFTBOXES {
        let var = panel.sigma2 + blur_var;
        let energy_scale = panel.sigma2 / var;
        let cos_d = dir.dot(panel.dir).clamp(-1.0, 1.0);
        let weight = (-(1.0 - cos_d) / var).exp() * energy_scale;
        rad += panel.radiance * weight;
    }
    rad
}

/// Sample cosine-convolved diffuse studio irradiance `E(N) = ∫ L(ω) (N·ω)+ dω` (includes π factor,
/// so multiplying by `BRDF_Lambert = albedo / π` preserves unit energy).
#[inline]
pub(super) fn sample_room_irradiance(normal: Vec3) -> Vec3 {
    sample_room_radiance(normal, 1.0) * std::f32::consts::PI * 0.58
}

/// Lazarov / Three.js split-sum environment BRDF approximation for dielectric `F0`..`F90`.
#[inline]
pub(super) fn env_brdf_approx(f0: f32, f90: f32, roughness: f32, ndv: f32) -> f32 {
    let c0 = glam::Vec4::new(-1.0, -0.0275, -0.572, 0.022);
    let c1 = glam::Vec4::new(1.0, 0.0425, 1.04, -0.04);
    let r = c0 * roughness + c1;
    let a004 = (r.x * r.x).min((-9.28 * ndv).exp2()) * r.x + r.y;
    let fab_x = (-1.04 * a004 + r.z).max(0.0);
    let fab_y = (1.04 * a004 + r.w).max(0.0);
    f0 * fab_x + f90 * fab_y
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ResolvedLighting {
    pub(super) key_dir: Vec3,
    pub(super) key_color: Vec3,
    pub(super) key_intensity: f32,
    pub(super) rim_dir: Vec3,
    pub(super) rim_color: Vec3,
    pub(super) rim_intensity: f32,
    pub(super) hemi_sky: Vec3,
    pub(super) hemi_ground: Vec3,
    pub(super) hemi_intensity: f32,
    pub(super) env_intensity: f32,
}

pub(super) fn light_direction_camera_space(azimuth_deg: f32, elevation_deg: f32) -> Vec3 {
    let az = azimuth_deg * DEG_TO_RAD;
    let el = elevation_deg * DEG_TO_RAD;
    Vec3::new(az.sin() * el.cos(), el.sin(), az.cos() * el.cos()).normalize()
}

pub(super) fn resolve_lighting(basis: &CameraBasis, light: &HandRefLight) -> ResolvedLighting {
    let key_cam = light_direction_camera_space(light.azimuth_deg, light.elevation_deg);
    let key_dir = basis.view_dir_to_world(key_cam).normalize();

    let az = light.azimuth_deg * DEG_TO_RAD;
    let rim_cam = Vec3::new(-az.sin() * 0.6, 0.35, -0.75).normalize();
    let rim_dir = basis.view_dir_to_world(rim_cam).normalize();

    ResolvedLighting {
        key_dir,
        key_color: srgb_to_linear(Vec3::new(1.0, 0xf6 as f32 / 255.0, 0xec as f32 / 255.0)),
        key_intensity: light.intensity.max(0.0),
        rim_dir,
        rim_color: srgb_to_linear(Vec3::new(0xdf as f32 / 255.0, 0xe8 as f32 / 255.0, 1.0)),
        rim_intensity: (light.rim.max(0.0)) * 2.5,
        hemi_sky: srgb_to_linear(Vec3::new(0xf2 as f32 / 255.0, 0xf4 as f32 / 255.0, 1.0)),
        hemi_ground: srgb_to_linear(Vec3::new(
            0x3a as f32 / 255.0,
            0x34 as f32 / 255.0,
            0x30 as f32 / 255.0,
        )),
        hemi_intensity: light.ambient.max(0.0) * 0.8,
        env_intensity: light.ambient.max(0.0) * 0.7,
    }
}

// ───────────────────────────── 2048×2048 Orthographic Sub-Texel Bilinear PCF Shadow Map ─────────────────────────────

#[derive(Clone, Copy)]
struct ShadowTri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    inv_area: f32,
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

/// Normalized 5×5 separable Gaussian PCF kernel (`sigma = 1.45` texels, 1.15-texel spacing,
/// covering `radius = 3` texels including `2×2` bilinear tent support; weights sum strictly to 1.0).
const PCF_TAPS_5X5: [(f32, f32, f32); 25] = [
    (-2.30, -2.30, 0.00870458),
    (-1.15, -2.30, 0.02249691),
    (0.00, -2.30, 0.03089522),
    (1.15, -2.30, 0.02249691),
    (2.30, -2.30, 0.00870458),
    (-2.30, -1.15, 0.02249691),
    (-1.15, -1.15, 0.05814323),
    (0.00, -1.15, 0.07984857),
    (1.15, -1.15, 0.05814323),
    (2.30, -1.15, 0.02249691),
    (-2.30, 0.00, 0.03089522),
    (-1.15, 0.00, 0.07984857),
    (0.00, 0.00, 0.10965832),
    (1.15, 0.00, 0.07984857),
    (2.30, 0.00, 0.03089522),
    (-2.30, 1.15, 0.02249691),
    (-1.15, 1.15, 0.05814323),
    (0.00, 1.15, 0.07984857),
    (1.15, 1.15, 0.05814323),
    (2.30, 1.15, 0.02249691),
    (-2.30, 2.30, 0.00870458),
    (-1.15, 2.30, 0.02249691),
    (0.00, 2.30, 0.03089522),
    (1.15, 2.30, 0.02249691),
    (2.30, 2.30, 0.00870458),
];

pub(super) struct ShadowMap {
    size: usize,
    depths: Vec<f32>,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    light_dir: Vec3,
    inv_2ext: f32,
    light_distance: f32,
    near: f32,
    inv_span: f32,
    scale_ratio: f32,
}

fn rasterize_shadow_strip(
    strip: &mut [f32],
    size: usize,
    y_start: usize,
    y_end: usize,
    tris: &[ShadowTri],
    tri_indices: &[u32],
) {
    for &ti in tri_indices {
        let t = &tris[ti as usize];
        let y0 = t.min_y.max(y_start);
        let y1 = t.max_y.min(y_end - 1);
        if y0 > y1 {
            continue;
        }
        let (dx0, dy0) = (t.c.y - t.b.y, t.b.x - t.c.x);
        let (dx1, dy1) = (t.a.y - t.c.y, t.c.x - t.a.x);
        let (dx2, dy2) = (t.b.y - t.a.y, t.a.x - t.b.x);

        for py in y0..=y1 {
            let y = py as f32 + 0.5;
            let row = (py - y_start) * size;
            for px in t.min_x..=t.max_x {
                let x = px as f32 + 0.5;
                let e0 = (x - t.b.x) * dx0 + (y - t.b.y) * dy0;
                if e0 < 0.0 {
                    continue;
                }
                let e1 = (x - t.c.x) * dx1 + (y - t.c.y) * dy1;
                if e1 < 0.0 {
                    continue;
                }
                let e2 = (x - t.a.x) * dx2 + (y - t.a.y) * dy2;
                if e2 < 0.0 {
                    continue;
                }
                let w0 = e0 * t.inv_area;
                let w1 = e1 * t.inv_area;
                let w2 = 1.0 - w0 - w1;
                let z = (t.a.z * w0 + t.b.z * w1 + t.c.z * w2).clamp(0.0, 1.0);
                let idx = row + px;
                if z < strip[idx] {
                    strip[idx] = z;
                }
            }
        }
    }
}

impl ShadowMap {
    pub(super) fn build(meshes: &[RenderMesh], key_dir: Vec3, size: usize) -> Self {
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for mesh in meshes {
            for &p in &mesh.positions {
                let v = Vec3::from_array(p);
                if v.is_finite() {
                    bmin = bmin.min(v);
                    bmax = bmax.max(v);
                }
            }
        }

        let (center, scene_radius) = if bmin.x.is_finite() {
            let c = (bmin + bmax) * 0.5;
            let mut max_r2 = 0.0f32;
            for mesh in meshes {
                for &p in &mesh.positions {
                    let v = Vec3::from_array(p);
                    if v.is_finite() {
                        max_r2 = max_r2.max((v - c).length_squared());
                    }
                }
            }
            (c, max_r2.sqrt())
        } else {
            (Vec3::ZERO, DEFAULT_SHADOW_EXTENT)
        };

        // Match Lighting.ts SHADOW_EXTENT = 0.32 by default; expand smoothly only if scene exceeds 0.30m
        let extent = if scene_radius <= 0.30 {
            DEFAULT_SHADOW_EXTENT
        } else {
            (scene_radius * 1.06).max(DEFAULT_SHADOW_EXTENT)
        };
        let scale_ratio = extent / DEFAULT_SHADOW_EXTENT;
        let light_distance = BASE_LIGHT_DISTANCE * scale_ratio.max(1.0);
        let near = 0.05 * scale_ratio.max(1.0);
        let far = 2.0 * light_distance;
        let depth_span = (far - near).max(1e-3);
        let inv_2ext = 0.5 / extent;
        let inv_span = 1.0 / depth_span;

        let up_hint = if key_dir.y.abs() < 0.95 {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let right = up_hint.cross(key_dir).normalize();
        let up = key_dir.cross(right).normalize();

        let s_f = size as f32;
        let total_tris: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
        let mut shadow_tris = Vec::with_capacity(total_tris / 2);

        for mesh in meshes {
            // Match Shading.ts `material.shadowSide = FrontSide` across all meshes:
            // closed hands/mannequin cast crisp front-face shadows; double-sided cloth avoids inner/outer layer acne.
            for tri in mesh.indices.chunks_exact(3) {
                let p0 = Vec3::from_array(mesh.positions[tri[0] as usize]) - center;
                let p1 = Vec3::from_array(mesh.positions[tri[1] as usize]) - center;
                let p2 = Vec3::from_array(mesh.positions[tri[2] as usize]) - center;

                let to_sc = |p: Vec3| -> Vec3 {
                    let u = (p.dot(right) * inv_2ext + 0.5) * s_f;
                    let v = (0.5 - p.dot(up) * inv_2ext) * s_f;
                    let z = ((light_distance - p.dot(key_dir)) - near) * inv_span;
                    Vec3::new(u, v, z)
                };
                let v0 = to_sc(p0);
                let v1 = to_sc(p1);
                let v2 = to_sc(p2);

                let area = (v1.x - v0.x) * (v2.y - v0.y) - (v1.y - v0.y) * (v2.x - v0.x);
                // Front-facing CCW triangles in `(u_right, v_down)` satisfy `area < 0`
                if area >= -1e-6 {
                    continue;
                }
                let inv_area = -1.0 / area;

                let min_xf = v0.x.min(v1.x).min(v2.x).floor();
                let max_xf = v0.x.max(v1.x).max(v2.x).ceil();
                let min_yf = v0.y.min(v1.y).min(v2.y).floor();
                let max_yf = v0.y.max(v1.y).max(v2.y).ceil();
                if max_xf < 0.0 || max_yf < 0.0 || min_xf >= s_f || min_yf >= s_f {
                    continue;
                }
                let min_x = min_xf.max(0.0) as usize;
                let max_x = max_xf.min(s_f - 1.0) as usize;
                let min_y = min_yf.max(0.0) as usize;
                let max_y = max_yf.min(s_f - 1.0) as usize;
                if min_x > max_x || min_y > max_y {
                    continue;
                }

                shadow_tris.push(ShadowTri {
                    a: v0,
                    b: v1,
                    c: v2,
                    inv_area,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                });
            }
        }

        let mut depths = vec![1.0f32; size * size];
        if !shadow_tris.is_empty() {
            const STRIP_H: usize = 64;
            let strip_count = (size + STRIP_H - 1) / STRIP_H;
            let mut bins: Vec<Vec<u32>> = vec![Vec::new(); strip_count];
            for (ti, tri) in shadow_tris.iter().enumerate() {
                let s0 = tri.min_y / STRIP_H;
                let s1 = (tri.max_y / STRIP_H).min(strip_count - 1);
                for bin in &mut bins[s0..=s1] {
                    bin.push(ti as u32);
                }
            }

            #[cfg(not(target_family = "wasm"))]
            {
                depths
                    .par_chunks_mut(STRIP_H * size)
                    .enumerate()
                    .for_each(|(si, strip)| {
                        let y_start = si * STRIP_H;
                        let y_end = (y_start + STRIP_H).min(size);
                        rasterize_shadow_strip(
                            strip,
                            size,
                            y_start,
                            y_end,
                            &shadow_tris,
                            &bins[si],
                        );
                    });
            }
            #[cfg(target_family = "wasm")]
            {
                for (si, strip) in depths.chunks_mut(STRIP_H * size).enumerate() {
                    let y_start = si * STRIP_H;
                    let y_end = (y_start + STRIP_H).min(size);
                    rasterize_shadow_strip(strip, size, y_start, y_end, &shadow_tris, &bins[si]);
                }
            }
        }

        Self {
            size,
            depths,
            center,
            right,
            up,
            light_dir: key_dir,
            inv_2ext,
            light_distance,
            near,
            inv_span,
            scale_ratio,
        }
    }

    /// Single bilinear `2×2` percentage-closer depth comparison (`texture2DShadowLerp` in Three.js).
    #[inline]
    fn compare_bilinear(&self, tx: f32, ty: f32, z_ref: f32) -> f32 {
        let x0_i = tx.floor() as isize;
        let y0_i = ty.floor() as isize;
        let wx = tx - x0_i as f32;
        let wy = ty - y0_i as f32;
        let max_i = (self.size - 1) as isize;
        let x0 = x0_i.clamp(0, max_i) as usize;
        let x1 = (x0_i + 1).clamp(0, max_i) as usize;
        let y0 = y0_i.clamp(0, max_i) as usize * self.size;
        let y1 = (y0_i + 1).clamp(0, max_i) as usize * self.size;

        let c00 = if z_ref <= self.depths[y0 + x0] {
            1.0
        } else {
            0.0
        };
        let c10 = if z_ref <= self.depths[y0 + x1] {
            1.0
        } else {
            0.0
        };
        let c01 = if z_ref <= self.depths[y1 + x0] {
            1.0
        } else {
            0.0
        };
        let c11 = if z_ref <= self.depths[y1 + x1] {
            1.0
        } else {
            0.0
        };

        let top = c00 + (c10 - c00) * wx;
        let bot = c01 + (c11 - c01) * wx;
        top + (bot - top) * wy
    }

    /// Sub-texel `2×2`-bilinear `5×5` Gaussian PCF soft shadow visibility in `[0.0, 1.0]`
    /// (`1.0` = lit, `0.0` = shadowed), using unperturbed smooth geometric normal `geom_world_normal`.
    #[inline]
    pub(super) fn sample_pcf(&self, world_pos: Vec3, geom_world_normal: Vec3) -> f32 {
        let ndl = geom_world_normal.dot(self.light_dir);
        let slope = 1.0 - ndl.abs().clamp(0.0, 1.0);
        // Lighting.ts: normalBias = 0.0015, bias = -0.0002 (+ gentle slope compensation for grazing polygons)
        let normal_bias = (0.0015 + 0.00045 * slope) * self.scale_ratio;
        let depth_bias = (0.0002 + 0.00015 * slope) * self.scale_ratio;

        let p = (world_pos + geom_world_normal * normal_bias) - self.center;
        let s_f = self.size as f32;
        let fx = (p.dot(self.right) * self.inv_2ext + 0.5) * s_f - 0.5;
        let fy = (0.5 - p.dot(self.up) * self.inv_2ext) * s_f - 0.5;
        let z_ref = ((self.light_distance - p.dot(self.light_dir)) - self.near) * self.inv_span
            - depth_bias;

        if fx < -2.0
            || fy < -2.0
            || fx >= s_f + 1.0
            || fy >= s_f + 1.0
            || z_ref <= 0.0
            || z_ref >= 1.0
        {
            return 1.0;
        }

        let mut vis = 0.0f32;
        for &(ox, oy, w) in &PCF_TAPS_5X5 {
            vis += w * self.compare_bilinear(fx + ox, fy + oy, z_ref);
        }
        vis.clamp(0.0, 1.0)
    }
}

// ───────────────────────────── Resolved Per-Mesh Material Table ─────────────────────────────

pub(super) struct ResolvedMeshMaterial<'a> {
    pub(super) kind: MeshMaterialKind,
    pub(super) has_vertex_color: bool,
    pub(super) finish: FabricFinish,
    pub(super) sheen_color_lin: Vec3,
    pub(super) use_sss: bool,
    pub(super) seam_texture: Option<&'a GrayTexture>,
    pub(super) seam_bump_scale: f32,
}

impl<'a> ResolvedMeshMaterial<'a> {
    pub(super) fn from_mesh(mesh: &'a RenderMesh) -> Self {
        let is_skin = mesh.material == MeshMaterialKind::Skin;
        let default_finish = match mesh.material {
            MeshMaterialKind::Skin => SKIN_FINISH,
            MeshMaterialKind::Mannequin | MeshMaterialKind::Prop => DRESS_FORM_FINISH,
            MeshMaterialKind::Trim => BELT_FINISH,
            MeshMaterialKind::Fabric => FabricFinish::default(),
        };
        let finish = mesh.fabric_finish.unwrap_or(default_finish);
        let sheen_color_lin = if is_skin {
            srgb_to_linear(Vec3::new(1.0, 0xd2 as f32 / 255.0, 0xc4 as f32 / 255.0))
        } else {
            Vec3::ONE
        };
        let has_uv = mesh
            .uvs
            .as_ref()
            .is_some_and(|uvs| uvs.len() >= mesh.positions.len());
        let seam_texture = if has_uv {
            mesh.seam_texture.as_deref()
        } else {
            None
        };
        Self {
            kind: mesh.material,
            has_vertex_color: mesh.colors.is_some(),
            finish,
            sheen_color_lin,
            use_sss: is_skin,
            seam_texture,
            seam_bump_scale: if seam_texture.is_some() {
                mesh.seam_bump_scale.max(0.0)
            } else {
                0.0
            },
        }
    }
}
