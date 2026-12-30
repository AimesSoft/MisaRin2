use glam::{Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::handref::types::{MeshMaterialKind, RenderMesh};
use super::camera::{
    CameraBasis, linear_to_srgb, neutral_tone_mapping, smoothstep, srgb_to_linear,
};
use super::lighting_shadow::{
    ResolvedLighting, ResolvedMeshMaterial, ShadowMap, env_brdf_approx, sample_room_irradiance,
    sample_room_radiance,
};
use super::{
    FABRIC_ALPHA_LIMIT, NEAR_PLANE, PART_STEP, SAME_SURFACE_ALPHA_EPS, TOON_BASE_SRGB,
};

// ───────────────────────────── True 2× SSAA G-Buffer Rasterizer ─────────────────────────────

#[derive(Clone, Copy)]
pub(super) struct GBufferPixel {
    pub(super) depth: f32,
    pub(super) normal_view: [f32; 3],
    pub(super) color_lin: [f32; 3],
    pub(super) uv: [f32; 2],
    pub(super) part: f32,
    pub(super) tri_idx: u32,
}

impl Default for GBufferPixel {
    fn default() -> Self {
        Self {
            depth: f32::INFINITY,
            normal_view: [0.0, 0.0, 1.0],
            color_lin: [1.0, 1.0, 1.0],
            uv: [0.0, 0.0],
            part: 0.0,
            tri_idx: u32::MAX,
        }
    }
}

#[derive(Clone, Copy)]
struct ClipVertex {
    view_pos: Vec3,
    view_normal: Vec3,
    color_lin: Vec3,
    uv: Vec2,
    part: f32,
}

#[derive(Clone, Copy)]
pub(super) struct ScreenTri {
    s0: Vec2,
    s1: Vec2,
    s2: Vec2,
    inv_z0: f32,
    inv_z1: f32,
    inv_z2: f32,
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
    c0: Vec3,
    c1: Vec3,
    c2: Vec3,
    uv0: Vec2,
    uv1: Vec2,
    uv2: Vec2,
    part0: f32,
    part1: f32,
    part2: f32,
    inv_area: f32,
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
    mesh_idx: u16,
}

fn clip_tri_near(v: [ClipVertex; 3], out: &mut Vec<[ClipVertex; 3]>) {
    let dist = |p: Vec3| -p.z - NEAR_PLANE;
    let mut poly = [v[0], v[1], v[2], v[0]];
    let len = 3usize;
    let mut res = [v[0]; 4];
    let mut rlen = 0usize;

    for i in 0..len {
        let a = poly[i];
        let b = poly[(i + 1) % len];
        let da = dist(a.view_pos);
        let db = dist(b.view_pos);
        let a_in = da >= 0.0;
        let b_in = db >= 0.0;
        if a_in {
            res[rlen] = a;
            rlen += 1;
        }
        if a_in != b_in {
            let t = (da / (da - db)).clamp(0.0, 1.0);
            res[rlen] = ClipVertex {
                view_pos: a.view_pos.lerp(b.view_pos, t),
                view_normal: a.view_normal.lerp(b.view_normal, t).normalize_or_zero(),
                color_lin: a.color_lin.lerp(b.color_lin, t),
                uv: a.uv.lerp(b.uv, t),
                part: a.part + (b.part - a.part) * t,
            };
            rlen += 1;
        }
    }
    if rlen == 3 {
        out.push([res[0], res[1], res[2]]);
    } else if rlen == 4 {
        poly = res;
        out.push([poly[0], poly[1], poly[2]]);
        out.push([poly[0], poly[2], poly[3]]);
    }
}

pub(super) fn prepare_screen_triangles(
    meshes: &[RenderMesh],
    basis: &CameraBasis,
    width: usize,
    height: usize,
) -> Vec<ScreenTri> {
    let total_tris: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
    let mut out = Vec::with_capacity(total_tris);
    let mut clipped = Vec::with_capacity(2);
    let wf = width as f32;
    let hf = height as f32;
    let fx = basis.focal_y / basis.aspect;
    let fy = basis.focal_y;

    for (m_idx, mesh) in meshes.iter().enumerate() {
        let mesh_idx = m_idx.min(u16::MAX as usize) as u16;
        let base_lin = srgb_to_linear(Vec3::from_array(mesh.base_color));
        let default_part = mesh.part_id as f32;
        let uvs_slice = mesh.uvs.as_deref();
        let cols_slice = mesh.colors.as_deref();
        let parts_slice = mesh.part_ids.as_deref();
        let pos_len = mesh.positions.len();
        let norm_len = mesh.normals.len();

        for tri in mesh.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= pos_len || i1 >= pos_len || i2 >= pos_len {
                continue;
            }
            let cv = |i: usize| -> ClipVertex {
                let p = basis.world_to_view(Vec3::from_array(mesh.positions[i]));
                let raw_n = if i < norm_len {
                    Vec3::from_array(mesh.normals[i])
                } else {
                    Vec3::Z
                };
                let n = basis.world_dir_to_view(raw_n).normalize_or_zero();
                let c_lin = match cols_slice.and_then(|cols| cols.get(i)) {
                    Some(&c) => srgb_to_linear(Vec3::from_array(c)),
                    None => base_lin,
                };
                let uv = match uvs_slice.and_then(|uvs| uvs.get(i)) {
                    Some(&uv) => Vec2::from_array(uv),
                    None => Vec2::ZERO,
                };
                let part = parts_slice
                    .and_then(|pids| pids.get(i).copied())
                    .unwrap_or(default_part);
                ClipVertex {
                    view_pos: p,
                    view_normal: n,
                    color_lin: c_lin,
                    uv,
                    part,
                }
            };
            let v0 = cv(i0);
            let v1 = cv(i1);
            let v2 = cv(i2);
            if -v0.view_pos.z <= NEAR_PLANE
                && -v1.view_pos.z <= NEAR_PLANE
                && -v2.view_pos.z <= NEAR_PLANE
            {
                continue;
            }

            clipped.clear();
            if -v0.view_pos.z > NEAR_PLANE
                && -v1.view_pos.z > NEAR_PLANE
                && -v2.view_pos.z > NEAR_PLANE
            {
                clipped.push([v0, v1, v2]);
            } else {
                clip_tri_near([v0, v1, v2], &mut clipped);
            }

            for ctri in &clipped {
                let project = |p: Vec3| -> (Vec2, f32) {
                    let inv_z = 1.0 / (-p.z);
                    let ndc_x = p.x * fx * inv_z;
                    let ndc_y = p.y * fy * inv_z;
                    (
                        Vec2::new((ndc_x * 0.5 + 0.5) * wf, (0.5 - ndc_y * 0.5) * hf),
                        inv_z,
                    )
                };
                let (s0, iz0) = project(ctri[0].view_pos);
                let (s1, iz1) = project(ctri[1].view_pos);
                let (s2, iz2) = project(ctri[2].view_pos);
                let area = (s1.x - s0.x) * (s2.y - s0.y) - (s1.y - s0.y) * (s2.x - s0.x);
                if area.abs() < 1e-5 {
                    continue;
                }
                let is_front = area < 0.0;
                if !mesh.double_sided && !is_front {
                    continue;
                }

                let (
                    a_s,
                    b_s,
                    c_s,
                    a_iz,
                    b_iz,
                    c_iz,
                    a_n,
                    b_n,
                    c_n,
                    a_c,
                    b_c,
                    c_c,
                    a_uv,
                    b_uv,
                    c_uv,
                    a_p,
                    b_p,
                    c_p,
                    inv_area,
                ) = if is_front {
                    (
                        s0,
                        s1,
                        s2,
                        iz0,
                        iz1,
                        iz2,
                        ctri[0].view_normal,
                        ctri[1].view_normal,
                        ctri[2].view_normal,
                        ctri[0].color_lin,
                        ctri[1].color_lin,
                        ctri[2].color_lin,
                        ctri[0].uv,
                        ctri[1].uv,
                        ctri[2].uv,
                        ctri[0].part,
                        ctri[1].part,
                        ctri[2].part,
                        -1.0 / area,
                    )
                } else {
                    (
                        s0,
                        s2,
                        s1,
                        iz0,
                        iz2,
                        iz1,
                        -ctri[0].view_normal,
                        -ctri[2].view_normal,
                        -ctri[1].view_normal,
                        ctri[0].color_lin,
                        ctri[2].color_lin,
                        ctri[1].color_lin,
                        ctri[0].uv,
                        ctri[2].uv,
                        ctri[1].uv,
                        ctri[0].part,
                        ctri[2].part,
                        ctri[1].part,
                        1.0 / area,
                    )
                };

                let min_xf = a_s.x.min(b_s.x).min(c_s.x).floor();
                let max_xf = a_s.x.max(b_s.x).max(c_s.x).ceil();
                let min_yf = a_s.y.min(b_s.y).min(c_s.y).floor();
                let max_yf = a_s.y.max(b_s.y).max(c_s.y).ceil();
                if max_xf < 0.0 || max_yf < 0.0 || min_xf >= wf || min_yf >= hf {
                    continue;
                }
                let min_x = min_xf.max(0.0) as usize;
                let max_x = max_xf.min(wf - 1.0) as usize;
                let min_y = min_yf.max(0.0) as usize;
                let max_y = max_yf.min(hf - 1.0) as usize;
                if min_x > max_x || min_y > max_y {
                    continue;
                }

                out.push(ScreenTri {
                    s0: a_s,
                    s1: b_s,
                    s2: c_s,
                    inv_z0: a_iz,
                    inv_z1: b_iz,
                    inv_z2: c_iz,
                    n0: a_n,
                    n1: b_n,
                    n2: c_n,
                    c0: a_c,
                    c1: b_c,
                    c2: c_c,
                    uv0: a_uv,
                    uv1: b_uv,
                    uv2: c_uv,
                    part0: a_p,
                    part1: b_p,
                    part2: c_p,
                    inv_area,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                    mesh_idx,
                });
            }
        }
    }
    out
}

fn rasterize_strip(
    strip: &mut [GBufferPixel],
    width: usize,
    y_start: usize,
    y_end: usize,
    tris: &[ScreenTri],
    tri_indices: &[u32],
) {
    for &ti in tri_indices {
        let t = &tris[ti as usize];
        let y0 = t.min_y.max(y_start);
        let y1 = t.max_y.min(y_end - 1);
        if y0 > y1 {
            continue;
        }
        // Edge equations oriented so interior points satisfy e0, e1, e2 >= 0 (for area < 0)
        let (dx0, dy0) = (t.s2.y - t.s1.y, t.s1.x - t.s2.x);
        let (dx1, dy1) = (t.s0.y - t.s2.y, t.s2.x - t.s0.x);
        let (dx2, dy2) = (t.s1.y - t.s0.y, t.s0.x - t.s1.x);

        for py in y0..=y1 {
            let row_offset = (py - y_start) * width;
            let sy = py as f32 + 0.5;
            for px in t.min_x..=t.max_x {
                let sx = px as f32 + 0.5;
                let e0 = (sx - t.s1.x) * dx0 + (sy - t.s1.y) * dy0;
                if e0 < 0.0 {
                    continue;
                }
                let e1 = (sx - t.s2.x) * dx1 + (sy - t.s2.y) * dy1;
                if e1 < 0.0 {
                    continue;
                }
                let e2 = (sx - t.s0.x) * dx2 + (sy - t.s0.y) * dy2;
                if e2 < 0.0 {
                    continue;
                }

                let w0 = e0 * t.inv_area;
                let w1 = e1 * t.inv_area;
                let w2 = 1.0 - w0 - w1;
                let pw0 = w0 * t.inv_z0;
                let pw1 = w1 * t.inv_z1;
                let pw2 = w2 * t.inv_z2;
                let inv_z = pw0 + pw1 + pw2;
                if inv_z <= 1e-8 {
                    continue;
                }
                let z = 1.0 / inv_z;

                let pix = &mut strip[row_offset + px];
                if z < pix.depth {
                    let n = (t.n0 * pw0 + t.n1 * pw1 + t.n2 * pw2).normalize_or_zero();
                    let c = (t.c0 * pw0 + t.c1 * pw1 + t.c2 * pw2) * z;
                    let uv = (t.uv0 * pw0 + t.uv1 * pw1 + t.uv2 * pw2) * z;
                    let part = (t.part0 * pw0 + t.part1 * pw1 + t.part2 * pw2) * z;
                    pix.depth = z;
                    pix.normal_view = [n.x, n.y, n.z];
                    pix.color_lin = [c.x, c.y, c.z];
                    pix.uv = [uv.x, uv.y];
                    pix.part = part;
                    pix.tri_idx = ti;
                }
            }
        }
    }
}

pub(super) fn rasterize_gbuffer(
    meshes: &[RenderMesh],
    basis: &CameraBasis,
    width: usize,
    height: usize,
) -> (Vec<GBufferPixel>, Vec<ScreenTri>) {
    let tris = prepare_screen_triangles(meshes, basis, width, height);
    let mut gbuf = vec![GBufferPixel::default(); width * height];
    if tris.is_empty() {
        return (gbuf, tris);
    }

    const STRIP_H: usize = 32;
    let strip_count = (height + STRIP_H - 1) / STRIP_H;
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); strip_count];
    for (ti, tri) in tris.iter().enumerate() {
        let s0 = tri.min_y / STRIP_H;
        let s1 = (tri.max_y / STRIP_H).min(strip_count - 1);
        for bin in &mut bins[s0..=s1] {
            bin.push(ti as u32);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    {
        gbuf.par_chunks_mut(STRIP_H * width)
            .enumerate()
            .for_each(|(si, strip)| {
                let y_start = si * STRIP_H;
                let y_end = (y_start + STRIP_H).min(height);
                rasterize_strip(strip, width, y_start, y_end, &tris, &bins[si]);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for (si, strip) in gbuf.chunks_mut(STRIP_H * width).enumerate() {
            let y_start = si * STRIP_H;
            let y_end = (y_start + STRIP_H).min(height);
            rasterize_strip(strip, width, y_start, y_end, &tris, &bins[si]);
        }
    }

    (gbuf, tris)
}

// ───────────────────────────── Physical BRDFs, Bump Mapping & Shading ─────────────────────────────

#[inline]
pub(super) fn reconstruct_view_pos(
    px: usize,
    py: usize,
    z_dist: f32,
    width: usize,
    height: usize,
    pixel_scale: f32,
) -> Vec3 {
    let ox = (px as f32 + 0.5) - 0.5 * width as f32;
    let oy = 0.5 * height as f32 - (py as f32 + 0.5);
    Vec3::new(
        ox * pixel_scale * z_dist,
        oy * pixel_scale * z_dist,
        -z_dist,
    )
}

/// Evaluate perspective-correct `(view_pos, uv)` on the exact triangle plane of `t` at screen
/// coordinate `(sx, sy)` (equivalent to GPU hardware `2×2` quad helper lanes for `dFdx` / `dFdy`,
/// never crossing UV cut seams or silhouette edges).
#[inline]
pub(super) fn eval_tri_pos_uv_at(
    t: &ScreenTri,
    sx: f32,
    sy: f32,
    wf: f32,
    hf: f32,
    pixel_scale: f32,
) -> (Vec3, Vec2) {
    let (dx0, dy0) = (t.s2.y - t.s1.y, t.s1.x - t.s2.x);
    let (dx1, dy1) = (t.s0.y - t.s2.y, t.s2.x - t.s0.x);
    let w0 = ((sx - t.s1.x) * dx0 + (sy - t.s1.y) * dy0) * t.inv_area;
    let w1 = ((sx - t.s2.x) * dx1 + (sy - t.s2.y) * dy1) * t.inv_area;
    let w2 = 1.0 - w0 - w1;
    let pw0 = w0 * t.inv_z0;
    let pw1 = w1 * t.inv_z1;
    let pw2 = w2 * t.inv_z2;
    let inv_z = (pw0 + pw1 + pw2).max(1e-6);
    let z_dist = 1.0 / inv_z;
    let uv = (t.uv0 * pw0 + t.uv1 * pw1 + t.uv2 * pw2) * z_dist;
    let ox = sx - 0.5 * wf;
    let oy = 0.5 * hf - sy;
    let view_pos = Vec3::new(
        ox * pixel_scale * z_dist,
        oy * pixel_scale * z_dist,
        -z_dist,
    );
    (view_pos, uv)
}

/// Mikkelsen unparametrized surface bump perturbation (`perturbNormalArb` in Three.js
/// `bumpmap_pars_fragment.glsl.js`).
#[inline]
pub(super) fn perturb_normal_arb(
    surf_pos: Vec3,
    surf_pos_dx: Vec3,
    surf_pos_dy: Vec3,
    surf_norm: Vec3,
    d_hdxy: Vec2,
) -> Vec3 {
    let sigma_x = (surf_pos_dx - surf_pos).normalize_or_zero();
    let sigma_y = (surf_pos_dy - surf_pos).normalize_or_zero();
    let r1 = sigma_y.cross(surf_norm);
    let r2 = surf_norm.cross(sigma_x);
    let f_det = sigma_x.dot(r1);
    if f_det.abs() < 1e-6 {
        return surf_norm;
    }
    let sign_det = if f_det >= 0.0 { 1.0 } else { -1.0 };
    let v_grad = (r1 * d_hdxy.x + r2 * d_hdxy.y) * sign_det;
    let n = (surf_norm * f_det.abs() - v_grad).normalize_or_zero();
    if n.length_squared() > 0.5 {
        n
    } else {
        surf_norm
    }
}

/// GGX microfacet specular (`BRDF_GGX` in Three.js with `KHR_materials_specular` `f0` & `f90`),
/// including the `N·L` cosine factor.
#[inline]
fn ggx_specular(n: Vec3, v: Vec3, l: Vec3, roughness: f32, f0: f32, f90: f32) -> f32 {
    let ndl = n.dot(l);
    let ndv = n.dot(v).max(1e-4);
    if ndl <= 0.0 {
        return 0.0;
    }
    let r = roughness.clamp(0.0525, 1.0);
    let h = (l + v).normalize_or_zero();
    let ndh = n.dot(h).max(0.0);
    let vdh = v.dot(h).max(0.0);
    let a = r * r;
    let a2 = a * a;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / (std::f32::consts::PI * denom * denom).max(1e-6);
    let k = (r + 1.0) * (r + 1.0) * 0.125;
    let g_v = ndv / (ndv * (1.0 - k) + k);
    let g_l = ndl / (ndl * (1.0 - k) + k);
    let fresnel = f0 + (f90 - f0) * (1.0 - vdh).powi(5);
    (d * g_v * g_l * fresnel) / (4.0 * ndv * ndl).max(1e-5) * ndl
}

/// Estevez & Kulla 2017 "Production Friendly Microfacet Sheen BRDF" (`D_Charlie * V_Neubelt`
/// in Three.js `BRDF_Sheen`), including the `N·L` cosine factor.
#[inline]
fn charlie_sheen_direct(n: Vec3, v: Vec3, l: Vec3, sheen_roughness: f32) -> f32 {
    let ndl = n.dot(l);
    if ndl <= 0.0 {
        return 0.0;
    }
    let ndv = n.dot(v).max(1e-4);
    let h = (l + v).normalize_or_zero();
    let ndh = n.dot(h).clamp(0.0, 1.0);
    let alpha = sheen_roughness.clamp(0.07, 1.0).powi(2);
    let inv_alpha = 1.0 / alpha;
    let sin2h = (1.0 - ndh * ndh).max(1e-4);
    let d_charlie =
        (2.0 + inv_alpha) * sin2h.powf(inv_alpha * 0.5) * (0.5 * std::f32::consts::FRAC_1_PI);
    let v_neubelt = (1.0 / (4.0 * (ndl + ndv - ndl * ndv)).max(1e-4)).min(1.0);
    (d_charlie * v_neubelt * ndl).min(4.0)
}

/// Analytic directional albedo approximation of Charlie sheen for indirect IBL irradiance.
#[inline]
fn charlie_sheen_ibl_brdf(sheen_roughness: f32, ndv: f32) -> f32 {
    let r = sheen_roughness.clamp(0.07, 1.0);
    let grazing = (1.0 - ndv).clamp(0.0, 1.0);
    let rim = grazing.powf(1.5 + 2.5 * (1.0 - r));
    let body = 0.045 * r * r;
    (body + (0.32 + 0.18 * r) * rim).clamp(0.0, 0.55)
}

#[inline]
fn reflect_view(view_dir: Vec3, normal: Vec3) -> Vec3 {
    (normal * (2.0 * normal.dot(view_dir)) - view_dir).normalize_or_zero()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shade_skin_pixel(
    pix: &GBufferPixel,
    px: usize,
    py: usize,
    ss_w: usize,
    ss_h: usize,
    pixel_scale: f32,
    tris: &[ScreenTri],
    mats: &[ResolvedMeshMaterial<'_>],
    basis: &CameraBasis,
    view_pos: Vec3,
    world_pos: Vec3,
    geom_world_normal: Vec3,
    lighting: &ResolvedLighting,
    shadow: &ShadowMap,
    skin_tone_lin: Vec3,
) -> Vec3 {
    let tri = &tris[pix.tri_idx as usize];
    let mat = &mats[tri.mesh_idx as usize];

    // Shading.ts:42,57 — Planar block hand (`Skin && has_vertex_color`) uses `#ffffff * vertexColor`;
    // Realistic & Doll hands use `shading.skin_tone`; garments/mannequins use vertex/base color.
    let mut albedo = if mat.kind == MeshMaterialKind::Skin && !mat.has_vertex_color {
        skin_tone_lin
    } else {
        Vec3::from_array(pix.color_lin)
    };

    // SeamTexture bilinear albedo darkening + dHdxy_fwd + perturbNormalArb bump mapping (SEAM_BUMP = 1.5)
    let mut shading_world_normal = geom_world_normal;
    if let Some(seam_tex) = mat.seam_texture {
        let h0 = seam_tex.sample_bilinear(pix.uv[0], pix.uv[1]);
        albedo *= h0;

        if mat.seam_bump_scale > 0.0 {
            let wf = ss_w as f32;
            let hf = ss_h as f32;
            let sx = px as f32 + 0.5;
            let sy = py as f32 + 0.5;
            let (vp_dx, uv_dx) = eval_tri_pos_uv_at(tri, sx + 1.0, sy, wf, hf, pixel_scale);
            let (vp_dy, uv_dy) = eval_tri_pos_uv_at(tri, sx, sy + 1.0, wf, hf, pixel_scale);
            let h_dx = seam_tex.sample_bilinear(uv_dx.x, uv_dx.y);
            let h_dy = seam_tex.sample_bilinear(uv_dy.x, uv_dy.y);
            let d_hdxy = Vec2::new(
                mat.seam_bump_scale * (h_dx - h0),
                mat.seam_bump_scale * (h_dy - h0),
            );
            if d_hdxy.length_squared() > 1e-12 {
                let view_norm = Vec3::from_array(pix.normal_view);
                let perturbed_view = perturb_normal_arb(view_pos, vp_dx, vp_dy, view_norm, d_hdxy);
                shading_world_normal = basis.view_dir_to_world(perturbed_view).normalize_or_zero();
            }
        }
    }

    let finish = mat.finish;
    let roughness = finish.roughness.clamp(0.0525, 1.0);
    let spec_int = finish.specular_intensity.max(0.0);
    let f0 = 0.04 * spec_int;
    let f90 = spec_int.clamp(0.0, 1.0);
    let sheen = finish.sheen.max(0.0);
    let sheen_roughness = finish.sheen_roughness.clamp(0.07, 1.0);
    let clearcoat = finish.clearcoat.clamp(0.0, 1.0);
    let clearcoat_roughness = finish.clearcoat_roughness.clamp(0.0525, 1.0);

    let view_dir = (basis.eye - world_pos).normalize_or_zero();
    let inv_pi = std::f32::consts::FRAC_1_PI;
    let diffuse_brdf = albedo * inv_pi;

    // Clearcoat layer uses unperturbed geometric normal (matching Three.js `geometryClearcoatNormal`)
    let ndv = shading_world_normal.dot(view_dir).clamp(1e-4, 1.0);
    let ndv_cc = geom_world_normal.dot(view_dir).clamp(1e-4, 1.0);
    let cc_fresnel = if clearcoat > 0.0 {
        clearcoat * env_brdf_approx(0.04, 1.0, clearcoat_roughness, ndv_cc)
    } else {
        0.0
    };
    let base_layer_atten = (1.0 - cc_fresnel).max(0.0);

    // Physical skin SSS parameters (`materials.ts:31-35`)
    let skin_scatter = Vec3::new(1.0, 0.36, 0.24);
    let skin_wrap = 0.55f32;
    let skin_trans = 0.35f32;

    let eval_direct = |l_dir: Vec3, l_color: Vec3, l_int: f32, vis: f32| -> Vec3 {
        if l_int <= 0.0 || vis <= 0.0 {
            return Vec3::ZERO;
        }
        let light_col = l_color * (l_int * vis);
        let ndl = shading_world_normal.dot(l_dir);
        let diff_n = ndl.max(0.0);

        let mut direct_diffuse = light_col * diffuse_brdf * diff_n;
        let mut direct_spec = Vec3::splat(ggx_specular(
            shading_world_normal,
            view_dir,
            l_dir,
            roughness,
            f0,
            f90,
        )) * light_col;

        // Charlie fabric/skin sheen (`BRDF_Sheen`)
        if sheen > 0.0 && diff_n > 0.0 {
            let s_val =
                charlie_sheen_direct(shading_world_normal, view_dir, l_dir, sheen_roughness);
            direct_spec += light_col * mat.sheen_color_lin * (sheen * s_val);
        }

        // `RE_Direct_Skin` subsurface scattering (`materials.ts:48-55`)
        if mat.use_sss {
            let wrapped = ((ndl + skin_wrap) / (1.0 + skin_wrap)).max(0.0);
            let terminator = (wrapped - diff_n).max(0.0);
            let back_dir = (l_dir + shading_world_normal * 0.4).normalize_or_zero();
            let transmitted = view_dir.dot(-back_dir).clamp(0.0, 1.0).powi(4) * skin_trans;
            direct_diffuse += light_col * diffuse_brdf * skin_scatter * (terminator + transmitted);
        }

        let mut total = (direct_diffuse + direct_spec) * base_layer_atten;
        if clearcoat > 0.0 {
            let cc_spec = clearcoat
                * ggx_specular(
                    geom_world_normal,
                    view_dir,
                    l_dir,
                    clearcoat_roughness,
                    0.04,
                    1.0,
                );
            total += light_col * cc_spec;
        }
        total
    };

    // Shadow offset uses smooth unperturbed geometric normal (matches Three.js vertex shadow coord)
    let shadow_vis = shadow.sample_pcf(world_pos, geom_world_normal);
    let mut color = eval_direct(
        lighting.key_dir,
        lighting.key_color,
        lighting.key_intensity,
        shadow_vis,
    );
    color += eval_direct(
        lighting.rim_dir,
        lighting.rim_color,
        lighting.rim_intensity,
        1.0,
    );

    // HemisphereLight('#f2f4ff', '#3a3430', ambient * 0.8) + 6-panel RoomEnvironment IBL (ambient * 0.7)
    let hemi_t = shading_world_normal.y * 0.5 + 0.5;
    let hemi_irrad = lighting.hemi_ground.lerp(lighting.hemi_sky, hemi_t) * lighting.hemi_intensity;
    let ibl_irrad = sample_room_irradiance(shading_world_normal) * lighting.env_intensity;

    let spec_dfg = env_brdf_approx(f0, f90, roughness, ndv);
    let mut indirect_diffuse = diffuse_brdf * (hemi_irrad + ibl_irrad) * (1.0 - spec_dfg).max(0.0);

    let refl_dir = reflect_view(view_dir, shading_world_normal);
    let mut indirect_spec =
        sample_room_radiance(refl_dir, roughness) * (lighting.env_intensity * spec_dfg);

    if sheen > 0.0 {
        let sheen_ibl = sheen * charlie_sheen_ibl_brdf(sheen_roughness, ndv);
        indirect_spec += (ibl_irrad + hemi_irrad * 0.5) * inv_pi * mat.sheen_color_lin * sheen_ibl;
        indirect_diffuse *= (1.0 - sheen_ibl * 0.5).max(0.0);
    }

    color += (indirect_diffuse + indirect_spec) * base_layer_atten;

    if clearcoat > 0.0 {
        let refl_cc = reflect_view(view_dir, geom_world_normal);
        color += sample_room_radiance(refl_cc, clearcoat_roughness)
            * (lighting.env_intensity * cc_fresnel);
    }

    linear_to_srgb(neutral_tone_mapping(color))
}

/// Three.js `MeshToonMaterial` (`materials.ts:95-102`, `Shading.ts:57`):
/// 2-step `[70, 255]` or 3-step `[55, 150, 255]` `NearestFilter` gradient lookup over
/// `coord = dotNL * 0.5 + 0.5`, returning linear RGB `[0..1]` for `LineArtPass` `tShade`.
#[inline]
fn toon_gradient_level(ndl: f32, toon_steps: u8) -> f32 {
    let coord = (ndl * 0.5 + 0.5).clamp(0.0, 1.0);
    if toon_steps >= 3 {
        if coord >= (2.0 / 3.0) {
            1.0
        } else if coord >= (1.0 / 3.0) {
            150.0 / 255.0
        } else {
            55.0 / 255.0
        }
    } else if coord >= 0.5 {
        1.0
    } else {
        70.0 / 255.0
    }
}

pub(super) fn shade_toon_pixel_linear(
    pix: &GBufferPixel,
    tris: &[ScreenTri],
    mats: &[ResolvedMeshMaterial<'_>],
    world_pos: Vec3,
    world_normal: Vec3,
    lighting: &ResolvedLighting,
    shadow: &ShadowMap,
    toon_steps: u8,
) -> Vec3 {
    let tri = &tris[pix.tri_idx as usize];
    let mat = &mats[tri.mesh_idx as usize];
    let toon_base_lin = srgb_to_linear(TOON_BASE_SRGB);
    // Shading.ts:43,57 — `colored = look !== 'skin'`: multiply `#e7e2d8` by vertex/mesh color when colored
    let diffuse_lin = if mat.has_vertex_color || mat.kind != MeshMaterialKind::Skin {
        toon_base_lin * Vec3::from_array(pix.color_lin)
    } else {
        toon_base_lin
    };

    let inv_pi = std::f32::consts::FRAC_1_PI;
    let shadow_vis = shadow.sample_pcf(world_pos, world_normal);
    let key_grad = toon_gradient_level(world_normal.dot(lighting.key_dir), toon_steps);
    let mut lit = lighting.key_color * (lighting.key_intensity * shadow_vis * key_grad);

    if lighting.rim_intensity > 0.0 {
        let rim_grad = toon_gradient_level(world_normal.dot(lighting.rim_dir), toon_steps);
        lit += lighting.rim_color * (lighting.rim_intensity * rim_grad);
    }

    let hemi_t = world_normal.y * 0.5 + 0.5;
    let hemi_irrad = lighting.hemi_ground.lerp(lighting.hemi_sky, hemi_t) * lighting.hemi_intensity;
    lit = (lit + hemi_irrad) * (diffuse_lin * inv_pi);
    lit.clamp(Vec3::ZERO, Vec3::ONE)
}

// ───────────────────────────── 1:1 LineArtPass.ts + apparentRidges.ts ─────────────────────────────

#[inline]
pub(super) fn pack_part_alpha(part: f32) -> f32 {
    (1.0 - PART_STEP * part).clamp(1e-4, 1.0)
}

#[inline]
pub(super) fn is_fabric_alpha(a: f32) -> bool {
    a > 0.0 && a < FABRIC_ALPHA_LIMIT
}

#[inline]
pub(super) fn same_surface_alpha(a: f32, b: f32) -> bool {
    (a - b).abs() < SAME_SURFACE_ALPHA_EPS
}

#[inline]
fn fetch_normal_texel(pix: &GBufferPixel) -> [f32; 4] {
    if pix.tri_idx == u32::MAX {
        [0.0, 0.0, 0.0, 0.0]
    } else {
        [
            pix.normal_view[0] * 0.5 + 0.5,
            pix.normal_view[1] * 0.5 + 0.5,
            pix.normal_view[2] * 0.5 + 0.5,
            pack_part_alpha(pix.part),
        ]
    }
}

/// True `GL_LINEAR` + `GL_CLAMP_TO_EDGE` `texture2D(tNormal, uv)` over the `2×` `normalTarget`.
#[inline]
fn sample_normal_bilinear(
    gbuf: &[GBufferPixel],
    ss_w: usize,
    ss_h: usize,
    u: f32,
    v: f32,
) -> [f32; 4] {
    let fx = u * ss_w as f32 - 0.5;
    let fy = v * ss_h as f32 - 0.5;
    let x0_i = fx.floor() as isize;
    let y0_i = fy.floor() as isize;
    let tx = fx - x0_i as f32;
    let ty = fy - y0_i as f32;
    let max_x = (ss_w - 1) as isize;
    let max_y = (ss_h - 1) as isize;
    let x0 = x0_i.clamp(0, max_x) as usize;
    let x1 = (x0_i + 1).clamp(0, max_x) as usize;
    let y0 = y0_i.clamp(0, max_y) as usize * ss_w;
    let y1 = (y0_i + 1).clamp(0, max_y) as usize * ss_w;

    let s00 = fetch_normal_texel(&gbuf[y0 + x0]);
    let s10 = fetch_normal_texel(&gbuf[y0 + x1]);
    let s01 = fetch_normal_texel(&gbuf[y1 + x0]);
    let s11 = fetch_normal_texel(&gbuf[y1 + x1]);

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;
    [
        s00[0] * w00 + s10[0] * w10 + s01[0] * w01 + s11[0] * w11,
        s00[1] * w00 + s10[1] * w10 + s01[1] * w01 + s11[1] * w11,
        s00[2] * w00 + s10[2] * w10 + s01[2] * w01 + s11[2] * w11,
        s00[3] * w00 + s10[3] * w10 + s01[3] * w01 + s11[3] * w11,
    ]
}

/// Compute `ridgeTarget` (`apparentRidges.ts`: `RIDGE_FIELD`) at `1×` CSS resolution
/// `(ridge_w, ridge_h)` sampling `2×` `tNormal` with `ridgeStep = (2.0 / ridge_w, 2.0 / ridge_h)`.
pub(super) fn compute_ridge_field(
    gbuf: &[GBufferPixel],
    ss_w: usize,
    ss_h: usize,
    ridge_w: usize,
    ridge_h: usize,
) -> Vec<[f32; 4]> {
    let mut field = vec![[0.0f32; 4]; ridge_w * ridge_h];
    let step_u = 2.0 / ridge_w as f32;
    let step_v = 2.0 / ridge_h as f32;

    let compute_row = |ry: usize, row_out: &mut [[f32; 4]]| {
        let v = (ry as f32 + 0.5) / ridge_h as f32;
        for (rx, dst) in row_out.iter_mut().enumerate() {
            let u = (rx as f32 + 0.5) / ridge_w as f32;
            let center = sample_normal_bilinear(gbuf, ss_w, ss_h, u, v);
            if !is_fabric_alpha(center[3]) {
                continue;
            }
            let cid = center[3];
            let mut continuous = true;
            let mut difference = |du: f32, dv: f32| -> Vec3 {
                let a = sample_normal_bilinear(gbuf, ss_w, ss_h, u + du, v + dv);
                let b = sample_normal_bilinear(gbuf, ss_w, ss_h, u - du, v - dv);
                continuous =
                    continuous && same_surface_alpha(a[3], cid) && same_surface_alpha(b[3], cid);
                Vec3::new(a[0] - b[0], a[1] - b[1], a[2] - b[2])
            };

            let across = difference(step_u, step_v);
            let along = difference(step_u, -step_v);
            let dx = (across + along) * 0.5 + difference(step_u, 0.0);
            let dy = (across - along) * 0.5 + difference(0.0, step_v);
            if !continuous {
                continue;
            }

            let a = dx.dot(dx);
            let b = dx.dot(dy);
            let c = dy.dot(dy);
            let axis = Vec2::new(a - c, 2.0 * b);
            let lambda = 0.5 * (a + c + axis.length());
            let inv_l = 1.0 / lambda.max(1e-6);
            *dst = [
                axis.x * inv_l * 0.5 + 0.5,
                axis.y * inv_l * 0.5 + 0.5,
                lambda.sqrt() * 0.5,
                1.0,
            ];
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        field
            .par_chunks_mut(ridge_w)
            .enumerate()
            .for_each(|(ry, row)| compute_row(ry, row));
    }
    #[cfg(target_family = "wasm")]
    {
        for (ry, row) in field.chunks_mut(ridge_w).enumerate() {
            compute_row(ry, row);
        }
    }
    field
}

/// True `GL_LINEAR` + `GL_CLAMP_TO_EDGE` `texture2D(tRidge, uv)` over the `1×` `ridgeTarget`.
#[inline]
fn sample_ridge_rgba_bilinear(
    field: &[[f32; 4]],
    ridge_w: usize,
    ridge_h: usize,
    uv: Vec2,
) -> [f32; 4] {
    let fx = uv.x * ridge_w as f32 - 0.5;
    let fy = uv.y * ridge_h as f32 - 0.5;
    let x0_i = fx.floor() as isize;
    let y0_i = fy.floor() as isize;
    let tx = fx - x0_i as f32;
    let ty = fy - y0_i as f32;
    let max_x = (ridge_w - 1) as isize;
    let max_y = (ridge_h - 1) as isize;
    let x0 = x0_i.clamp(0, max_x) as usize;
    let x1 = (x0_i + 1).clamp(0, max_x) as usize;
    let y0 = y0_i.clamp(0, max_y) as usize * ridge_w;
    let y1 = (y0_i + 1).clamp(0, max_y) as usize * ridge_w;

    let s00 = field[y0 + x0];
    let s10 = field[y0 + x1];
    let s01 = field[y1 + x0];
    let s11 = field[y1 + x1];

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;
    [
        s00[0] * w00 + s10[0] * w10 + s01[0] * w01 + s11[0] * w11,
        s00[1] * w00 + s10[1] * w10 + s01[1] * w01 + s11[1] * w11,
        s00[2] * w00 + s10[2] * w10 + s01[2] * w01 + s11[2] * w11,
        s00[3] * w00 + s10[3] * w10 + s01[3] * w01 + s11[3] * w11,
    ]
}

/// Exact 1:1 port of `ridgeLine(uv, width)` in `apparentRidges.ts:46-73`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) fn eval_ridge_line(
    field: &[[f32; 4]],
    ridge_w: usize,
    ridge_h: usize,
    ss_w: usize,
    ss_h: usize,
    uv: Vec2,
    line_radius: f32,
    crease_min: f32,
    crease_max: f32,
) -> f32 {
    let f = sample_ridge_rgba_bilinear(field, ridge_w, ridge_h, uv);
    let q = f[2] * 2.0;
    if q * q <= crease_min || f[3] < 0.99 {
        return 0.0;
    }
    let axis = Vec2::new(f[0] * 2.0 - 1.0, f[1] * 2.0 - 1.0);
    let prominence = axis.length();
    if prominence < 0.2 {
        return 0.0;
    }
    let cosine = (axis.x / prominence).clamp(-1.0, 1.0);
    let mut direction = Vec2::new(
        (0.5 * (1.0 + cosine)).max(0.0).sqrt(),
        (0.5 * (1.0 - cosine)).max(0.0).sqrt(),
    );
    if axis.y < 0.0 {
        direction.y = -direction.y;
    }

    let ridge_step = Vec2::new(2.0 / ridge_w as f32, 2.0 / ridge_h as f32);
    let offset = direction * ridge_step;
    let left_rgba = sample_ridge_rgba_bilinear(field, ridge_w, ridge_h, uv - offset);
    let right_rgba = sample_ridge_rgba_bilinear(field, ridge_w, ridge_h, uv + offset);
    let left_w = left_rgba[3];
    let right_w = right_rgba[3];
    if left_w.min(right_w) < 0.5 {
        return 0.0;
    }
    // Boundary validity normalization (`left.x /= left.y; right.x /= right.y;`)
    let left_x = left_rgba[2] / left_w;
    let right_x = right_rgba[2] / right_w;

    // 3-point parabola subpixel peak distance fit
    let bend = 2.0 * (q - left_x - right_x);
    if bend <= 0.0 {
        return 0.0;
    }
    let radius = Vec2::new(offset.x * ss_w as f32, offset.y * ss_h as f32).length();
    let distance = radius * (right_x - left_x).abs() / bend;
    let stroke = (line_radius + 0.5 - distance).clamp(0.0, 1.0);
    let strength = smoothstep(crease_min, crease_max, q * q);
    stroke * strength * smoothstep(0.04, 0.2, bend / q) * smoothstep(0.2, 0.6, prominence)
}

// ───────────────────────────── Main Render Entry Point (Full 2× SSAA) ─────────────────────────────
