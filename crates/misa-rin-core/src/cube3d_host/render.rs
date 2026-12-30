use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use misa_rin_creative::cube_text::{CubeTextMaterialOption, cube_text_export_scene};
use misa_rin_formats::export::{decode_bitmap_image, encode_png_rgba};
use misa_rin_protocol::misarin::{Cube3dTextState, CubeExportFormat, CubeOverlayKind};

use super::materials::{parse_color_rgb, parse_material_text_index};
use super::{CUBE3D_MAX_PIXELS, CUBE3D_MAX_SIDE_PX, Cube3dHost, DecodedTexture};

#[cfg(all(test, not(target_family = "wasm")))]
thread_local! {
    pub(super) static PREVIEW_DRAWS: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};
}

impl Cube3dHost {
    /// Software-rasterize the Cube 3D Text scene into Straight RGBA8 (supports 2×2 SSAA,
    /// transparent background, trim, textures, per-object overlays, and custom sizes).
    pub fn render_rgba(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_sized(state, width, height, false)
    }

    /// Custom-size Straight RGBA8 render entry point (shared by zero-copy `viewport_3d`,
    /// canvas layer insertion, and custom-resolution PNG export).
    pub fn render_rgba_sized(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
        for_preview: bool,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_inner(state, width, height, for_preview, for_preview)
    }

    /// Zero-copy preview RGBA8 frame (composites darkroom checkerboard when `transparent_bg`
    /// is enabled, without paying PNG encode/decode overhead).
    pub fn render_preview_rgba(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_rgba_sized(state, width, height, true)
    }

    /// Render a dialog preview PNG. When `transparent_bg` is enabled, composites over a crisp
    /// darkroom checkerboard for visual clarity while exported PNGs remain truly transparent.
    pub fn render_preview_png(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_preview_rgba(state, width, height)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    pub(super) fn resolve_material_texture(&self, source: &str) -> Option<Arc<DecodedTexture>> {
        let key = source.trim();
        if key.is_empty() {
            return None;
        }
        if let Some(cached) = self
            .texture_cache
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(key)
        {
            return cached.clone();
        }
        let decoded =
            decode_texture_source(key, &self.asset_roots, self.plugin_assets_vfs.as_deref())
                .map(Arc::new);
        self.texture_cache
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(key.to_string(), decoded.clone());
        decoded
    }

    fn render_rgba_inner(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
        for_preview: bool,
        _try_gpu: bool,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        if width == 0 || height == 0 || width > CUBE3D_MAX_SIDE_PX || height > CUBE3D_MAX_SIDE_PX {
            return Err(format!(
                "无效的 Cube 3D 渲染分辨率: {width}x{height}（单边需在 1..={CUBE3D_MAX_SIDE_PX}）"
            ));
        }
        let clamped_w = width.clamp(64, CUBE3D_MAX_SIDE_PX);
        let clamped_h = height.clamp(64, CUBE3D_MAX_SIDE_PX);
        if (clamped_w as u64).saturating_mul(clamped_h as u64) > CUBE3D_MAX_PIXELS {
            return Err(format!(
                "Cube 3D 渲染像素总数超限: {clamped_w}x{clamped_h}（上限 {CUBE3D_MAX_PIXELS} 像素）"
            ));
        }

        let scene = self.build_scene(state)?;
        let want_ssaa = if state.ssaa_2x { 2u32 } else { 1u32 };
        let ssaa = if want_ssaa == 2
            && (clamped_w as u64)
                .saturating_mul(2)
                .saturating_mul((clamped_h as u64).saturating_mul(2))
                <= CUBE3D_MAX_PIXELS
        {
            2u32
        } else {
            1u32
        };
        let rw = (clamped_w * ssaa) as usize;
        let rh = (clamped_h * ssaa) as usize;

        let bg = if state.transparent_bg {
            [0u8, 0, 0, 0]
        } else {
            [20u8, 20, 24, 255]
        };
        #[cfg(not(target_family = "wasm"))]
        let gpu =
            _try_gpu && rw * rh >= 65_536 && misa_rin_creative::gpu_viewport::device(2).is_some();
        #[cfg(target_family = "wasm")]
        let gpu = false;
        #[cfg(not(target_family = "wasm"))]
        let mut vertices = Vec::new();
        let cpu_pixels = if gpu { 0 } else { rw * rh };
        let mut color_buf = vec![0u8; cpu_pixels * 4];
        for px in color_buf.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
        let mut z_buf = vec![f32::INFINITY; cpu_pixels];

        // Pre-decode & cache textures and per-object overlays indexed by scene material index.
        let material_textures: Vec<Option<Arc<DecodedTexture>>> = scene
            .materials
            .iter()
            .map(|m| {
                let mode_lc = m.option.mode.to_ascii_lowercase();
                if (mode_lc == "image" || mode_lc == "texture") && !m.option.image.trim().is_empty()
                {
                    self.resolve_material_texture(&m.option.image)
                } else {
                    None
                }
            })
            .collect();

        let non_empty_overlays: Vec<CubeOverlayKind> = state
            .objects
            .iter()
            .filter(|o| !o.content.is_empty())
            .map(|o| o.overlay.clone())
            .collect();
        let material_overlays: Vec<CubeOverlayKind> = scene
            .materials
            .iter()
            .enumerate()
            .map(|(mat_i, m)| {
                if let Some(obj_idx) = parse_material_text_index(&m.name) {
                    if let Some(obj) = state.objects.get(obj_idx) {
                        return obj.overlay.clone();
                    }
                }
                non_empty_overlays
                    .get(mat_i / 7)
                    .cloned()
                    .or_else(|| state.objects.first().map(|o| o.overlay.clone()))
                    .unwrap_or(CubeOverlayKind::None)
            })
            .collect();

        let bmin = [
            *scene.bounds_min.first().unwrap_or(&-1.0),
            *scene.bounds_min.get(1).unwrap_or(&-1.0),
            *scene.bounds_min.get(2).unwrap_or(&-1.0),
        ];
        let bmax = [
            *scene.bounds_max.first().unwrap_or(&1.0),
            *scene.bounds_max.get(1).unwrap_or(&1.0),
            *scene.bounds_max.get(2).unwrap_or(&1.0),
        ];
        let center = [
            (bmin[0] + bmax[0]) * 0.5,
            (bmin[1] + bmax[1]) * 0.5,
            (bmin[2] + bmax[2]) * 0.5,
        ];
        let extent = ((bmax[0] - bmin[0]).abs())
            .max((bmax[1] - bmin[1]).abs())
            .max((bmax[2] - bmin[2]).abs())
            .max(1.0);

        let yaw = (state.camera_yaw_deg as f32).to_radians();
        let pitch = (state.camera_pitch_deg as f32).to_radians();
        let zoom = (state.camera_zoom as f32).clamp(0.25, 6.0);
        let fov_deg = if state.fov_deg.is_finite() {
            state.fov_deg.clamp(0.0, 120.0) as f32
        } else {
            35.0
        };
        let is_ortho = fov_deg <= 0.5;
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let scale = (rw.min(rh) as f32 * 0.42 * zoom) / (extent * 0.5).max(0.001);
        let cam_dist = if is_ortho {
            extent * 4.0
        } else {
            let tan_half = (fov_deg * 0.5).to_radians().tan().max(0.02);
            (extent * 0.78 / tan_half).max(extent * 0.65)
        };
        // Camera-space front-top key light + soft lower-left fill light for bright, clear front faces.
        let key_light = normalize3([0.30, 0.50, 0.81]);
        let fill_light = normalize3([-0.45, -0.20, 0.87]);
        let half_vec = normalize3([key_light[0], key_light[1], key_light[2] + 1.0]);

        let project = |p: [f32; 3]| -> [f32; 3] {
            let x0 = p[0] - center[0];
            let y0 = p[1] - center[1];
            let z0 = p[2] - center[2];
            // Rotate Y (yaw)
            let x1 = x0 * cy + z0 * sy;
            let z1 = -x0 * sy + z0 * cy;
            // Rotate X (pitch)
            let y2 = y0 * cp - z1 * sp;
            let z2 = y0 * sp + z1 * cp;
            let z_cam = (cam_dist - z2).max(0.1 * extent);
            let persp = if is_ortho { 1.0 } else { cam_dist / z_cam };
            let sx = rw as f32 * 0.5 + x1 * scale * persp;
            let sy_scr = rh as f32 * 0.5 - y2 * scale * persp;
            [sx, sy_scr, z_cam]
        };

        let rotate_normal = |v: [f32; 3]| -> [f32; 3] {
            let x1 = v[0] * cy + v[2] * sy;
            let z1 = -v[0] * sy + v[2] * cy;
            let y2 = v[1] * cp - z1 * sp;
            let z2 = v[1] * sp + z1 * cp;
            normalize3([x1, y2, z2])
        };

        let tri_count = scene.indices.len() / 3;
        for tri in 0..tri_count {
            let i0 = scene.indices[tri * 3] as usize;
            let i1 = scene.indices[tri * 3 + 1] as usize;
            let i2 = scene.indices[tri * 3 + 2] as usize;
            if (i0 + 1) * 3 > scene.positions.len()
                || (i1 + 1) * 3 > scene.positions.len()
                || (i2 + 1) * 3 > scene.positions.len()
            {
                continue;
            }
            let p0 = project([
                scene.positions[i0 * 3],
                scene.positions[i0 * 3 + 1],
                scene.positions[i0 * 3 + 2],
            ]);
            let p1 = project([
                scene.positions[i1 * 3],
                scene.positions[i1 * 3 + 1],
                scene.positions[i1 * 3 + 2],
            ]);
            let p2 = project([
                scene.positions[i2 * 3],
                scene.positions[i2 * 3 + 1],
                scene.positions[i2 * 3 + 2],
            ]);

            let mat_idx = scene.material_indices.get(tri).copied().unwrap_or(0);
            let mat_usize = mat_idx.max(0) as usize;
            let mat = scene.materials.get(mat_usize);
            let mat_tex = material_textures.get(mat_usize).and_then(|t| t.as_deref());
            let tri_overlay = material_overlays
                .get(mat_usize)
                .unwrap_or(&CubeOverlayKind::None);
            let is_outline = mat
                .map(|m| m.slot == "outline")
                .unwrap_or_else(|| mat_idx >= 0 && mat_idx % 7 == 6);

            let area = edge_fn(p0, p1, p2);
            // Inverted-hull outline culling:
            // - Body mesh: keep front-facing triangles (area > 0), cull back faces.
            // - Outline shell: keep back-facing triangles (area < 0), cull front faces so
            //   the expanded dark shell never occludes the bright front face of the text.
            if is_outline {
                if area >= -1e-4 {
                    continue;
                }
            } else if area <= 1e-4 {
                continue;
            }

            let n_world = if (i0 + 1) * 3 <= scene.normals.len() {
                normalize3([
                    scene.normals[i0 * 3],
                    scene.normals[i0 * 3 + 1],
                    scene.normals[i0 * 3 + 2],
                ])
            } else {
                [0.0, 0.0, 1.0]
            };
            let vn = rotate_normal(n_world);

            let u0 = scene.uvs.get(i0 * 2).copied().unwrap_or(0.5);
            let v0 = scene.uvs.get(i0 * 2 + 1).copied().unwrap_or(0.5);
            let u1 = scene.uvs.get(i1 * 2).copied().unwrap_or(0.5);
            let v1 = scene.uvs.get(i1 * 2 + 1).copied().unwrap_or(0.5);
            let u2 = scene.uvs.get(i2 * 2).copied().unwrap_or(0.5);
            let v2 = scene.uvs.get(i2 * 2 + 1).copied().unwrap_or(0.5);

            let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
            let max_x = p0[0].max(p1[0]).max(p2[0]).ceil().min((rw - 1) as f32) as usize;
            let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
            let max_y = p0[1].max(p1[1]).max(p2[1]).ceil().min((rh - 1) as f32) as usize;

            let shade = if is_outline {
                // Keep inverted-hull outline clean and faithful to its material color.
                (1.0, 0.0)
            } else {
                let ndl_key =
                    (vn[0] * key_light[0] + vn[1] * key_light[1] + vn[2] * key_light[2]).max(0.0);
                let ndl_fill =
                    (vn[0] * fill_light[0] + vn[1] * fill_light[1] + vn[2] * fill_light[2])
                        .max(0.0);
                let ndh =
                    (vn[0] * half_vec[0] + vn[1] * half_vec[1] + vn[2] * half_vec[2]).max(0.0);
                let ndv = vn[2].max(0.0);
                compute_overlay_shade(ndl_key, ndl_fill, ndh, ndv, tri_overlay)
            };

            #[cfg(not(target_family = "wasm"))]
            if gpu {
                // Preserve the CPU camera, inverted hull, face selection and overlay lighting.
                // Clip-space W delegates perspective-correct UVs and occlusion to the rasterizer.
                let material = mat_usize.min(scene.materials.len()) as f32;
                for ([x, y, z], u, v) in [(p0, u0, v0), (p1, u1, v1), (p2, u2, v2)] {
                    let (depth, w) = if is_ortho {
                        (z / (cam_dist + extent), 1.)
                    } else {
                        (z - extent * 0.05, z)
                    };
                    vertices.push([
                        [
                            (2. * x / rw as f32 - 1.) * w,
                            (1. - 2. * y / rh as f32) * w,
                            depth,
                            w,
                        ],
                        [u, v, shade.0, shade.1],
                        [material, 0., 0., 0.],
                        [0.; 4],
                    ]);
                }
                continue;
            }

            let inv_z0 = 1.0 / p0[2];
            let inv_z1 = 1.0 / p1[2];
            let inv_z2 = 1.0 / p2[2];
            let u0_z = u0 * inv_z0;
            let v0_z = v0 * inv_z0;
            let u1_z = u1 * inv_z1;
            let v1_z = v1 * inv_z1;
            let u2_z = u2 * inv_z2;
            let v2_z = v2 * inv_z2;

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let pt = [px as f32 + 0.5, py as f32 + 0.5, 0.0];
                    let w0 = edge_fn(p1, p2, pt) / area;
                    let w1 = edge_fn(p2, p0, pt) / area;
                    let w2 = edge_fn(p0, p1, pt) / area;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let (z, u, v) = if is_ortho {
                        (
                            w0 * p0[2] + w1 * p1[2] + w2 * p2[2],
                            w0 * u0 + w1 * u1 + w2 * u2,
                            w0 * v0 + w1 * v1 + w2 * v2,
                        )
                    } else {
                        let inv_z = w0 * inv_z0 + w1 * inv_z1 + w2 * inv_z2;
                        if inv_z <= 1e-8 {
                            continue;
                        }
                        let z_corr = 1.0 / inv_z;
                        (
                            z_corr,
                            (w0 * u0_z + w1 * u1_z + w2 * u2_z) * z_corr,
                            (w0 * v0_z + w1 * v1_z + w2 * v2_z) * z_corr,
                        )
                    };
                    let idx = py * rw + px;
                    if z >= z_buf[idx] {
                        continue;
                    }
                    z_buf[idx] = z;
                    let base = sample_material_rgb(mat.map(|m| &m.option), mat_tex, u, v);
                    let r = ((base[0] as f32 * shade.0 + shade.1 * 255.0).clamp(0.0, 255.0)) as u8;
                    let g = ((base[1] as f32 * shade.0 + shade.1 * 255.0).clamp(0.0, 255.0)) as u8;
                    let b = ((base[2] as f32 * shade.0 + shade.1 * 255.0).clamp(0.0, 255.0)) as u8;
                    let off = idx * 4;
                    color_buf[off] = r;
                    color_buf[off + 1] = g;
                    color_buf[off + 2] = b;
                    color_buf[off + 3] = 255;
                }
            }
        }

        #[cfg(not(target_family = "wasm"))]
        if gpu {
            let Some(rgba) = draw_preview(
                (rw as u32, rh as u32),
                bg,
                &vertices,
                &scene.materials,
                &material_textures,
            ) else {
                return self.render_rgba_inner(state, width, height, for_preview, false);
            };
            #[cfg(test)]
            PREVIEW_DRAWS.set(PREVIEW_DRAWS.get() + 1);
            color_buf = rgba;
        }
        let (mut out_w, mut out_h, mut out_rgba) = if ssaa == 2 {
            let dw = (rw / 2) as u32;
            let dh = (rh / 2) as u32;
            let mut down = vec![0u8; (dw as usize) * (dh as usize) * 4];
            for y in 0..dh as usize {
                for x in 0..dw as usize {
                    let mut sum_a = 0u32;
                    let mut sum_r = 0u32;
                    let mut sum_g = 0u32;
                    let mut sum_b = 0u32;
                    for oy in 0..2 {
                        for ox in 0..2 {
                            let off = ((y * 2 + oy) * rw + (x * 2 + ox)) * 4;
                            let a = color_buf[off + 3] as u32;
                            sum_a += a;
                            sum_r += color_buf[off] as u32 * a;
                            sum_g += color_buf[off + 1] as u32 * a;
                            sum_b += color_buf[off + 2] as u32 * a;
                        }
                    }
                    let dst = (y * dw as usize + x) * 4;
                    let avg_a = (sum_a / 4) as u8;
                    if sum_a > 0 {
                        down[dst] = ((sum_r + sum_a / 2) / sum_a).min(255) as u8;
                        down[dst + 1] = ((sum_g + sum_a / 2) / sum_a).min(255) as u8;
                        down[dst + 2] = ((sum_b + sum_a / 2) / sum_a).min(255) as u8;
                        down[dst + 3] = avg_a;
                    }
                }
            }
            (dw, dh, down)
        } else {
            (rw as u32, rh as u32, color_buf)
        };

        if for_preview && state.transparent_bg {
            // Composite over darkroom checkerboard for clear preview of transparent output.
            let w = out_w as usize;
            let h = out_h as usize;
            for y in 0..h {
                let ty = (y / 12) & 1;
                for x in 0..w {
                    let off = (y * w + x) * 4;
                    let a = out_rgba[off + 3] as u32;
                    let is_alt = ((x / 12) & 1) ^ ty != 0;
                    let (cr, cg, cb) = if is_alt {
                        (34u32, 34u32, 40u32)
                    } else {
                        (48u32, 48u32, 56u32)
                    };
                    if a == 0 {
                        out_rgba[off] = cr as u8;
                        out_rgba[off + 1] = cg as u8;
                        out_rgba[off + 2] = cb as u8;
                        out_rgba[off + 3] = 255;
                    } else if a < 255 {
                        let inv = 255 - a;
                        out_rgba[off] = ((out_rgba[off] as u32 * a + cr * inv + 127) / 255) as u8;
                        out_rgba[off + 1] =
                            ((out_rgba[off + 1] as u32 * a + cg * inv + 127) / 255) as u8;
                        out_rgba[off + 2] =
                            ((out_rgba[off + 2] as u32 * a + cb * inv + 127) / 255) as u8;
                        out_rgba[off + 3] = 255;
                    }
                }
            }
        } else if !for_preview && state.trim_transparent && state.transparent_bg {
            if let Some((tw, th, trimmed)) = trim_transparent_bounds(&out_rgba, out_w, out_h) {
                out_w = tw;
                out_h = th;
                out_rgba = trimmed;
            }
        }

        Ok((out_w, out_h, out_rgba))
    }

    pub fn render_png(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_rgba(state, width, height)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    pub fn export_png_sized(
        &mut self,
        state: &Cube3dTextState,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_rgba_sized(state, width, height, false)?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    pub fn export_bytes_sized(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
        png_width: u32,
        png_height: u32,
    ) -> Result<Vec<u8>, String> {
        match format {
            CubeExportFormat::Png => self.export_png_sized(state, png_width, png_height),
            CubeExportFormat::Glb
            | CubeExportFormat::Gltf
            | CubeExportFormat::Obj
            | CubeExportFormat::Stl => {
                let (fonts, global_font_id, objects) = self.collect_fonts_and_objects(state)?;
                let fmt = match format {
                    CubeExportFormat::Glb => "glb",
                    CubeExportFormat::Gltf => "gltf",
                    CubeExportFormat::Obj => "obj",
                    CubeExportFormat::Stl => "stl",
                    CubeExportFormat::Png => unreachable!(),
                };
                let exported =
                    cube_text_export_scene(fonts, global_font_id, objects, fmt.to_string())?;
                Ok(exported.bytes)
            }
        }
    }

    pub fn export_bytes(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
    ) -> Result<Vec<u8>, String> {
        let w = if state.output_width > 0 {
            state.output_width.clamp(64, CUBE3D_MAX_SIDE_PX as i64) as u32
        } else {
            1600
        };
        let h = if state.output_height > 0 {
            state.output_height.clamp(64, CUBE3D_MAX_SIDE_PX as i64) as u32
        } else {
            900
        };
        self.export_bytes_sized(state, format, w, h)
    }

    pub fn suggested_export_name(format: &CubeExportFormat) -> String {
        let ext = match format {
            CubeExportFormat::Png => "png",
            CubeExportFormat::Glb => "glb",
            CubeExportFormat::Gltf => "gltf",
            CubeExportFormat::Obj => "obj",
            CubeExportFormat::Stl => "stl",
        };
        format!("cube_3d_text.{ext}")
    }

    pub fn export_file(
        &mut self,
        state: &Cube3dTextState,
        format: CubeExportFormat,
        output_path: &Path,
    ) -> Result<(), String> {
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let bytes = self.export_bytes(state, format)?;
        fs::write(output_path, bytes).map_err(|e| e.to_string())
    }
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len <= 1e-6 {
        [0.0, 0.0, 1.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

#[inline]
fn edge_fn(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

fn compute_overlay_shade(
    ndl_key: f32,
    ndl_fill: f32,
    ndh: f32,
    ndv: f32,
    overlay: &CubeOverlayKind,
) -> (f32, f32) {
    // Match `EaseCation/cube-3d-text` (`THREE.MeshBasicMaterial`, unlit) when overlay is `None`:
    // per-face preset colors & pixel textures already carry their own top/side/bottom contrast.
    if matches!(overlay, CubeOverlayKind::None) {
        return (1.0, 0.0);
    }
    let base = (0.56 + 0.44 * ndl_key + 0.14 * ndl_fill).min(1.12);
    match overlay {
        CubeOverlayKind::None => (1.0, 0.0),
        CubeOverlayKind::Specular => (base, ndh.powf(20.0) * 0.28),
        CubeOverlayKind::Gloss => (base * 1.06, ndh.powf(32.0) * 0.42),
        CubeOverlayKind::Rim => (base, (1.0 - ndv).powf(2.2) * 0.34),
        CubeOverlayKind::Metallic => (
            0.42 + 0.72 * ndl_key + 0.14 * ndl_fill,
            ndh.powf(10.0) * 0.34,
        ),
        CubeOverlayKind::OutlineGlow => (base, (1.0 - ndv).powf(2.6) * 0.42),
        CubeOverlayKind::GradientSheen => (base, (ndl_key * 0.5 + 0.5) * 0.16),
        CubeOverlayKind::Toon => {
            let stepped = if ndl_key > 0.65 {
                1.05
            } else if ndl_key > 0.25 {
                0.80
            } else {
                0.56
            };
            (stepped, 0.0)
        }
    }
}

fn texture_transform(opt: &CubeTextMaterialOption) -> [f32; 4] {
    let rx = if opt.repeat_x.is_finite() && opt.repeat_x.abs() > 1e-6 {
        opt.repeat_x
    } else if opt.repeat.is_finite() && opt.repeat.abs() > 1e-6 {
        opt.repeat
    } else {
        1.0
    };
    let ry = if opt.repeat_y.is_finite() && opt.repeat_y.abs() > 1e-6 {
        opt.repeat_y
    } else if opt.repeat.is_finite() && opt.repeat.abs() > 1e-6 {
        opt.repeat
    } else {
        1.0
    };
    let ox = if opt.offset_x.is_finite() {
        opt.offset_x
    } else if opt.offset.is_finite() {
        opt.offset
    } else {
        0.0
    };
    let oy = if opt.offset_y.is_finite() {
        opt.offset_y
    } else {
        0.0
    };
    [rx, ry, ox, oy]
}

fn gradient_transform(opt: &CubeTextMaterialOption) -> (f32, f32) {
    let repeat = if opt.repeat.is_finite() && opt.repeat > 0.0 {
        opt.repeat.max(0.01)
    } else {
        1.0
    };
    let offset = if opt.offset.is_finite() {
        opt.offset
    } else {
        0.0
    };
    (repeat, offset)
}

#[cfg(not(target_family = "wasm"))]
fn draw_preview(
    size: (u32, u32),
    bg: [u8; 4],
    vertices: &[misa_rin_creative::gpu_viewport::Vertex],
    materials: &[misa_rin_creative::cube_text::CubeTextSceneMaterial],
    textures: &[Option<Arc<DecodedTexture>>],
) -> Option<Vec<u8>> {
    use misa_rin_creative::{gpu_compute::bytemuck, gpu_viewport::Raster};
    static RASTER: Raster = Raster::new(include_str!("preview.wgsl"));
    let mut pixels = Vec::new();
    let mut atlas = HashMap::new();
    let mut descriptors = Vec::with_capacity(materials.len() + 1);
    let rgb = |[r, g, b]: [u8; 3]| u32::from_le_bytes([r, g, b, 0]);
    let fallback = rgb([230; 3]);
    for (mat, texture) in materials.iter().zip(textures) {
        let opt = &mat.option;
        let base = parse_color_rgb(&opt.color).map_or(fallback, rgb);
        let mut info = [base, 0, 0, 0];
        let mut transform = [0.; 4];
        if opt.mode.eq_ignore_ascii_case("gradient") {
            info[0] = rgb(parse_color_rgb(&opt.color_gradual_start).unwrap_or([220; 3]));
            info[1] = rgb(parse_color_rgb(&opt.color_gradual_end).unwrap_or([120; 3]));
            info[3] = u32::MAX;
            let (repeat, offset) = gradient_transform(opt);
            transform = [repeat, offset, 0., 0.];
        } else if let Some(tex) = texture.as_ref().filter(|t| t.width > 0 && t.height > 0) {
            let key = Arc::as_ptr(tex);
            let start = if let Some(&offset) = atlas.get(&key) {
                offset
            } else {
                let offset = u32::try_from(pixels.len() / 4).ok()?;
                let bytes = tex.width as usize * tex.height as usize * 4;
                pixels.extend_from_slice(tex.rgba.get(..bytes)?);
                atlas.insert(key, offset);
                offset
            };
            info = [base, start, tex.width, tex.height];
            transform = texture_transform(opt);
        }
        descriptors.push([info, transform.map(f32::to_bits)]);
    }
    descriptors.push([[fallback, 0, 0, 0], [0; 4]]);
    RASTER.draw(
        size,
        bg,
        vertices,
        None,
        &[bytemuck::cast_slice(&descriptors), &pixels],
    )
}

pub(super) fn sample_material_rgb(
    opt: Option<&CubeTextMaterialOption>,
    tex: Option<&DecodedTexture>,
    u: f32,
    v: f32,
) -> [u8; 3] {
    let Some(opt) = opt else {
        return [230, 230, 230];
    };
    if opt.mode.eq_ignore_ascii_case("image") || opt.mode.eq_ignore_ascii_case("texture") {
        let fallback = parse_color_rgb(&opt.color).unwrap_or([230, 230, 230]);
        if let Some(tex) = tex {
            if tex.width > 0 && tex.height > 0 {
                let [rx, ry, ox, oy] = texture_transform(opt);
                // Match WebGL/Three.js `RepeatWrapping` + `NearestFilter` + `flipY = true`:
                // v=0 maps to bottom row (height - 1), v=1 wraps seamlessly to top row (0)
                // without an integer-boundary jump onto row 0 at v=0.
                let u_rep = (u * rx + ox).rem_euclid(1.0);
                let v_rep = (v * ry + oy).rem_euclid(1.0);
                let tx = ((u_rep * tex.width as f32).floor() as usize).min(tex.width as usize - 1);
                let gl_y =
                    ((v_rep * tex.height as f32).floor() as usize).min(tex.height as usize - 1);
                let ty = (tex.height as usize - 1) - gl_y;
                let off = (ty * tex.width as usize + tx) * 4;
                if off + 3 < tex.rgba.len() {
                    let a = tex.rgba[off + 3] as u32;
                    if a == 255 {
                        return [tex.rgba[off], tex.rgba[off + 1], tex.rgba[off + 2]];
                    } else if a == 0 {
                        return fallback;
                    } else {
                        let inv = 255 - a;
                        return [
                            ((tex.rgba[off] as u32 * a + fallback[0] as u32 * inv + 127) / 255)
                                as u8,
                            ((tex.rgba[off + 1] as u32 * a + fallback[1] as u32 * inv + 127) / 255)
                                as u8,
                            ((tex.rgba[off + 2] as u32 * a + fallback[2] as u32 * inv + 127) / 255)
                                as u8,
                        ];
                    }
                }
            }
        }
        return fallback;
    }
    if opt.mode.eq_ignore_ascii_case("gradient") {
        let a = parse_color_rgb(&opt.color_gradual_start).unwrap_or([220, 220, 220]);
        let b = parse_color_rgb(&opt.color_gradual_end).unwrap_or([120, 120, 120]);
        let (repeat, offset) = gradient_transform(opt);
        // Match Three.js `CanvasTexture` linear gradient (top=start at v=1, bottom=end at v=0)
        // with `ClampToEdgeWrapping` (never wrapping back across v=1 or offset bounds).
        let v_tex = (v * repeat + offset).clamp(0.0, 1.0);
        let t = 1.0 - v_tex;
        [
            ((a[0] as f32) * (1.0 - t) + (b[0] as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8,
            ((a[1] as f32) * (1.0 - t) + (b[1] as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8,
            ((a[2] as f32) * (1.0 - t) + (b[2] as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8,
        ]
    } else {
        parse_color_rgb(&opt.color).unwrap_or([230, 230, 230])
    }
}

/// 全面解析 CSS/材质颜色：`#RGB`、`#RGBA`、`#RRGGBB`、`#AARRGGBB`、`rgb(r,g,b)`、`rgba(r,g,b,a)`。

fn decode_texture_source(
    source: &str,
    asset_roots: &[PathBuf],
    plugin_vfs: Option<&HashMap<String, Vec<u8>>>,
) -> Option<DecodedTexture> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = if trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("data:") {
        let (meta, payload) = trimmed.split_once(',')?;
        if meta.to_ascii_lowercase().contains(";base64") {
            decode_base64(payload)?
        } else {
            return None;
        }
    } else if let Some(vfs_bytes) = plugin_vfs.and_then(|vfs| {
        let norm = trimmed.replace('\\', "/");
        let clean = norm.trim_start_matches("./");
        vfs.get(clean)
            .or_else(|| clean.strip_prefix("assets/").and_then(|k| vfs.get(k)))
            .cloned()
    }) {
        vfs_bytes
    } else {
        #[cfg(not(target_family = "wasm"))]
        {
            let path_str = trimmed.strip_prefix("file://").unwrap_or(trimmed);
            let direct = PathBuf::from(path_str);
            if direct.is_file() {
                fs::read(&direct).ok()?
            } else {
                let mut found = None;
                for root in asset_roots {
                    let cand = root.join(path_str);
                    if cand.is_file() {
                        if let Ok(b) = fs::read(&cand) {
                            found = Some(b);
                            break;
                        }
                    }
                    if let Some(parent) = root.parent() {
                        let cand2 = parent.join(path_str);
                        if cand2.is_file() {
                            if let Ok(b) = fs::read(&cand2) {
                                found = Some(b);
                                break;
                            }
                        }
                    }
                }
                found?
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = asset_roots;
            crate::file_io::read_bytes(trimmed).ok()?
        }
    };

    let img = decode_bitmap_image(&bytes).ok()?;
    if img.width == 0 || img.height == 0 {
        return None;
    }
    Some(DecodedTexture {
        width: img.width,
        height: img.height,
        rgba: img.rgba,
    })
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for &b in input.as_bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

fn trim_transparent_bounds(rgba: &[u8], width: u32, height: u32) -> Option<(u32, u32, Vec<u8>)> {
    let w = width as usize;
    let h = height as usize;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut any = false;
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 0 {
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !any {
        return None;
    }
    let tw = (max_x - min_x + 1) as u32;
    let th = (max_y - min_y + 1) as u32;
    let mut out = vec![0u8; (tw as usize) * (th as usize) * 4];
    for y in 0..th as usize {
        let src_start = ((min_y + y) * w + min_x) * 4;
        let dst_start = y * (tw as usize) * 4;
        out[dst_start..dst_start + (tw as usize) * 4]
            .copy_from_slice(&rgba[src_start..src_start + (tw as usize) * 4]);
    }
    Some((tw, th, out))
}
