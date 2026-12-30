use crate::bedrock_model::{BedrockMesh, BedrockMeshTriangle};
use glam::{DMat4, DVec2, DVec3};

use super::lighting::{default_light_direction, smoothstep_f64};
use super::{LINEAR_TO_SRGB_TABLE_SIZE, Rgba8, SHADOW_DIRECTION_EPSILON, TextureView, color_luts};

pub(super) struct SelfShadowMap {
    depth: Vec<f32>,
    size: usize,
    light_dir: DVec3,
    right: DVec3,
    up: DVec3,
    u_min: f64,
    v_min: f64,
    u_scale: f64,
    v_scale: f64,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_self_shadow_map(
    mesh: &BedrockMesh,
    extent: f64,
    yaw: f64,
    pitch: f64,
    model_offset: DVec3,
    light_direction: DVec3,
    light_follows_camera: bool,
    map_size: usize,
    texture: Option<TextureView<'_>>,
    model_tex_w: u32,
    model_tex_h: u32,
    alpha_cutoff: u8,
) -> Option<SelfShadowMap> {
    if mesh.triangles.is_empty() {
        return None;
    }
    let size = map_size.clamp(64, 2048);
    if extent <= 0.0 {
        return None;
    }
    if light_direction.length_squared() <= 0.0 {
        return None;
    }
    let light_dir = light_direction.normalize();
    let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);

    let light_dir_view = if light_follows_camera {
        light_dir
    } else {
        rot.transform_vector3(light_dir).normalize()
    };
    let mut up_ref = DVec3::Y;
    if light_dir_view.dot(up_ref).abs() > 0.92 {
        up_ref = DVec3::X;
    }
    let right = up_ref.cross(light_dir_view).normalize();
    let up = light_dir_view.cross(right).normalize();

    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;

    for tri in &mesh.triangles {
        for p in [tri.p0, tri.p1, tri.p2] {
            let pw = rot.transform_vector3(p + model_offset);
            let u = pw.dot(right);
            let v = pw.dot(up);
            u_min = u_min.min(u);
            u_max = u_max.max(u);
            v_min = v_min.min(v);
            v_max = v_max.max(v);
        }
    }

    let u_span = u_max - u_min;
    let v_span = v_max - v_min;
    if !u_span.is_finite() || !v_span.is_finite() || u_span <= 1e-9 || v_span <= 1e-9 {
        return None;
    }
    let pad_u = u_span * 0.06 + 1e-3;
    let pad_v = v_span * 0.06 + 1e-3;
    u_min -= pad_u;
    u_max += pad_u;
    v_min -= pad_v;
    v_max += pad_v;

    let u_scale = (size - 1) as f64 / (u_max - u_min);
    let v_scale = (size - 1) as f64 / (v_max - v_min);
    let mut depth = vec![f32::NEG_INFINITY; size * size];

    let alpha_test = texture.is_some() && model_tex_w > 0 && model_tex_h > 0;
    let tex_u_scale = texture
        .map(|t| {
            if model_tex_w > 0 {
                t.width as f64 / model_tex_w as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);
    let tex_v_scale = texture
        .map(|t| {
            if model_tex_h > 0 {
                t.height as f64 / model_tex_h as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    for tri in &mesh.triangles {
        let p0w = rot.transform_vector3(tri.p0 + model_offset);
        let p1w = rot.transform_vector3(tri.p1 + model_offset);
        let p2w = rot.transform_vector3(tri.p2 + model_offset);

        let u0 = (p0w.dot(right) - u_min) * u_scale;
        let v0 = (p0w.dot(up) - v_min) * v_scale;
        let u1 = (p1w.dot(right) - u_min) * u_scale;
        let v1 = (p1w.dot(up) - v_min) * v_scale;
        let u2 = (p2w.dot(right) - u_min) * u_scale;
        let v2 = (p2w.dot(up) - v_min) * v_scale;

        let d0 = p0w.dot(light_dir_view);
        let d1 = p1w.dot(light_dir_view);
        let d2 = p2w.dot(light_dir_view);

        let area = edge_fn(u0, v0, u1, v1, u2, v2);
        if area == 0.0 {
            continue;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let abs_inv_area = sign / area;

        let x_min = u0.min(u1.min(u2));
        let x_max = u0.max(u1.max(u2));
        let y_min = v0.min(v1.min(v2));
        let y_max = v0.max(v1.max(v2));
        if x_max < 0.0 || x_min >= size as f64 || y_max < 0.0 || y_min >= size as f64 {
            continue;
        }
        let x_start = (x_min.floor() as isize).clamp(0, size as isize - 1) as usize;
        let x_end = (x_max.ceil() as isize).clamp(0, size as isize - 1) as usize;
        let y_start = (y_min.floor() as isize).clamp(0, size as isize - 1) as usize;
        let y_end = (y_max.ceil() as isize).clamp(0, size as isize - 1) as usize;

        let tu0 = tri.uv0.x * tex_u_scale;
        let tv0 = tri.uv0.y * tex_v_scale;
        let tu1 = tri.uv1.x * tex_u_scale;
        let tv1 = tri.uv1.y * tex_v_scale;
        let tu2 = tri.uv2.x * tex_u_scale;
        let tv2 = tri.uv2.y * tex_v_scale;

        let px0 = x_start as f64 + 0.5;
        let py0 = y_start as f64 + 0.5;
        let mut w0_row = edge_fn(u1, v1, u2, v2, px0, py0) * sign;
        let mut w1_row = edge_fn(u2, v2, u0, v0, px0, py0) * sign;
        let mut w2_row = edge_fn(u0, v0, u1, v1, px0, py0) * sign;
        let dw0_dx = (v2 - v1) * sign;
        let dw1_dx = (v0 - v2) * sign;
        let dw2_dx = (v1 - v0) * sign;
        let dw0_dy = (u1 - u2) * sign;
        let dw1_dy = (u2 - u0) * sign;
        let dw2_dy = (u0 - u1) * sign;
        let alpha_min = alpha_cutoff.max(1);

        for y in y_start..=y_end {
            let row = y * size;
            let mut w0 = w0_row;
            let mut w1 = w1_row;
            let mut w2 = w2_row;
            for x in x_start..=x_end {
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let a = w0 * abs_inv_area;
                    let b = w1 * abs_inv_area;
                    let c = w2 * abs_inv_area;

                    let mut visible = true;
                    if alpha_test {
                        let tex = texture.unwrap();
                        let ut = (a * tu0 + b * tu1 + c * tu2).floor() as isize;
                        let vt = (a * tv0 + b * tv1 + c * tv2).floor() as isize;
                        let us = ut.clamp(0, tex.width as isize - 1) as usize;
                        let vs = vt.clamp(0, tex.height as isize - 1) as usize;
                        if tex.rgba[(vs * tex.width as usize + us) * 4 + 3] < alpha_min {
                            visible = false;
                        }
                    }

                    if visible {
                        let depth_val = (a * d0 + b * d1 + c * d2) as f32;
                        let idx = row + x;
                        if depth_val > depth[idx] {
                            depth[idx] = depth_val;
                        }
                    }
                }
                w0 += dw0_dx;
                w1 += dw1_dx;
                w2 += dw2_dx;
            }
            w0_row += dw0_dy;
            w1_row += dw1_dy;
            w2_row += dw2_dy;
        }
    }

    Some(SelfShadowMap {
        depth,
        size,
        light_dir: light_dir_view,
        right,
        up,
        u_min,
        v_min,
        u_scale,
        v_scale,
    })
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_self_shadow_factor(
    map: &SelfShadowMap,
    su_lin: f64,
    sv_lin: f64,
    sd_lin: f64,
    radius: i32,
    bias: f64,
    strength: f64,
) -> f64 {
    if map.size == 0 || strength <= 0.0 {
        return 1.0;
    }
    let sx = (su_lin - map.u_min) * map.u_scale;
    let sy = (sv_lin - map.v_min) * map.v_scale;
    if !sx.is_finite() || !sy.is_finite() {
        return 1.0;
    }
    let base_x = sx.floor() as i32;
    let base_y = sy.floor() as i32;
    let size_i = map.size as i32;
    if base_x < 0 || base_y < 0 || base_x >= size_i || base_y >= size_i {
        return 1.0;
    }

    let mut lit = 0i32;
    let mut total = 0i32;
    for oy in -radius..=radius {
        let py = base_y + oy;
        if py < 0 || py >= size_i {
            continue;
        }
        let row = (py as usize) * map.size;
        for ox in -radius..=radius {
            let px = base_x + ox;
            if px < 0 || px >= size_i {
                continue;
            }
            total += 1;
            let map_depth = map.depth[row + px as usize] as f64;
            if map_depth.is_infinite() && map_depth.is_sign_negative() {
                lit += 1;
                continue;
            }
            if sd_lin >= map_depth - bias {
                lit += 1;
            }
        }
    }
    if total <= 0 {
        return 1.0;
    }
    let vis = lit as f64 / total as f64;
    (1.0 - strength * (1.0 - vis)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy)]
struct ClipVert {
    x: f64,
    y: f64,
    z: f64,
    u: f64,
    v: f64,
    su: f64,
    sv: f64,
    sd: f64,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rasterize_mesh(
    mesh: &BedrockMesh,
    color_buffer: &mut [u8],
    depth_buffer: &mut [f32],
    width: usize,
    height: usize,
    extent: f64,
    fill_ratio: f64,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    model_offset: DVec3,
    light_direction: DVec3,
    ambient: f64,
    diffuse: f64,
    sun_color: Rgba8,
    sky_color: Rgba8,
    ground_bounce_color: Rgba8,
    specular_strength: f64,
    roughness: f64,
    exposure: f64,
    tone_map: bool,
    light_follows_camera: bool,
    texture: Option<TextureView<'_>>,
    model_tex_w: u32,
    model_tex_h: u32,
    untextured_base_color: Rgba8,
    self_shadow_map: Option<&SelfShadowMap>,
    self_shadow_strength: f64,
    self_shadow_bias: f64,
    self_shadow_slope_bias: f64,
    self_shadow_pcf_radius: i32,
    #[cfg(not(target_family = "wasm"))] mut preview: Option<&mut Vec<crate::gpu_viewport::Vertex>>,
) {
    if mesh.triangles.is_empty() || width == 0 || height == 0 {
        return;
    }
    if extent <= 0.0 {
        return;
    }

    let has_texture = texture.is_some() && model_tex_w > 0 && model_tex_h > 0;
    let u_scale = texture
        .map(|t| {
            if model_tex_w > 0 {
                t.width as f64 / model_tex_w as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);
    let v_scale = texture
        .map(|t| {
            if model_tex_h > 0 {
                t.height as f64 / model_tex_h as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    let light_dir = if light_direction.length_squared() > 0.0 {
        light_direction.normalize()
    } else {
        default_light_direction()
    };
    let ambient_c = ambient.clamp(0.0, 1.0);
    let diffuse_c = diffuse.clamp(0.0, 1.0);
    let exposure_c = if exposure.is_finite() {
        exposure.clamp(0.0, 4.0)
    } else {
        1.0
    };
    let spec_str_c = specular_strength.clamp(0.0, 1.0);
    let roughness_c = roughness.clamp(0.0, 1.0);
    let ss_str_c = self_shadow_strength.clamp(0.0, 1.0);
    let ss_bias_c = self_shadow_bias.clamp(0.0, 1.0);
    let ss_slope_c = self_shadow_slope_bias.clamp(0.0, 1.0);
    let ss_radius_c = self_shadow_pcf_radius.clamp(0, 4);
    let enable_ss = self_shadow_map.is_some() && ss_str_c > 0.0 && diffuse_c > 0.0;

    let luts = color_luts();
    let s2l = &luts.srgb_to_linear;
    let l2s = &luts.linear_to_srgb;
    let lin_max = (LINEAR_TO_SRGB_TABLE_SIZE - 1) as f64;

    let sun_lin = DVec3::new(
        s2l[sun_color.0[0] as usize] as f64,
        s2l[sun_color.0[1] as usize] as f64,
        s2l[sun_color.0[2] as usize] as f64,
    );
    let sky_lin = DVec3::new(
        s2l[sky_color.0[0] as usize] as f64,
        s2l[sky_color.0[1] as usize] as f64,
        s2l[sky_color.0[2] as usize] as f64,
    );
    let ground_lin = DVec3::new(
        s2l[ground_bounce_color.0[0] as usize] as f64,
        s2l[ground_bounce_color.0[1] as usize] as f64,
        s2l[ground_bounce_color.0[2] as usize] as f64,
    );
    let untex_lin = DVec3::new(
        s2l[untextured_base_color.0[0] as usize] as f64,
        s2l[untextured_base_color.0[1] as usize] as f64,
        s2l[untextured_base_color.0[2] as usize] as f64,
    );
    let untex_a8 = untextured_base_color.0[3];

    let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);
    let center_x = width as f64 * 0.5;
    let center_y = height as f64 * 0.5;
    let base_scale = ((width.min(height) as f64) / extent) * fill_ratio;
    let scale = base_scale * zoom;
    let camera_distance = extent * 2.4;
    let near_plane = (camera_distance * 0.01).max(1e-3);

    let intersect_near = |a: ClipVert, b: ClipVert| -> ClipVert {
        let denom = b.z - a.z;
        let t = if denom.abs() <= 1e-9 {
            0.0
        } else {
            ((near_plane - a.z) / denom).clamp(0.0, 1.0)
        };
        ClipVert {
            x: a.x + (b.x - a.x) * t,
            y: a.y + (b.y - a.y) * t,
            z: near_plane,
            u: a.u + (b.u - a.u) * t,
            v: a.v + (b.v - a.v) * t,
            su: a.su + (b.su - a.su) * t,
            sv: a.sv + (b.sv - a.sv) * t,
            sd: a.sd + (b.sd - a.sd) * t,
        }
    };

    for tri in &mesh.triangles {
        let n = rot.transform_vector3(tri.normal);
        let p0w = rot.transform_vector3(tri.p0 + model_offset);
        let p1w = rot.transform_vector3(tri.p1 + model_offset);
        let p2w = rot.transform_vector3(tri.p2 + model_offset);

        let centroid = (p0w + p1w + p2w) / 3.0;
        let view_vec = DVec3::new(-centroid.x, -centroid.y, -(centroid.z + camera_distance));
        if n.dot(view_vec) < 0.0 {
            continue;
        }

        let n_len = n.length();
        let (tri_amb, tri_sun, tri_spec, tri_use_ss, tri_bias) = if n_len <= 0.0 {
            (
                DVec3::splat(ambient_c),
                DVec3::ZERO,
                DVec3::ZERO,
                false,
                0.0,
            )
        } else {
            let nv = n / n_len;
            let lv_raw = if light_follows_camera {
                light_dir
            } else {
                rot.transform_vector3(light_dir)
            };
            let lv = if lv_raw.length_squared() > 0.0 {
                lv_raw.normalize()
            } else {
                lv_raw
            };
            let ndotl = nv.dot(lv).max(0.0);
            let sun_intensity = diffuse_c * ndotl;

            let up_dot = if light_follows_camera {
                nv.y
            } else {
                tri.normal.y
            };
            let hemi = ((up_dot * 0.5) + 0.5).clamp(0.0, 1.0);
            let amb = (ground_lin * (1.0 - hemi) + sky_lin * hemi) * ambient_c;
            let sun_term = sun_lin * sun_intensity;

            let use_ss = enable_ss && sun_intensity > 0.0;
            let bias = if use_ss {
                ss_bias_c + ss_slope_c * (1.0 - ndotl)
            } else {
                0.0
            };

            let mut spec = DVec3::ZERO;
            if spec_str_c > 0.0 && sun_intensity > 0.0 {
                let v = view_vec.normalize_or_zero();
                let h_vec = (lv + v).normalize_or_zero();
                let ndoth = nv.dot(h_vec).max(0.0);
                let ndotv = nv.dot(v).max(0.0);
                let smooth = 1.0 - roughness_c;
                let shininess = 8.0 + (smooth * smooth) * 120.0;
                let spec_pow = ndoth.powf(shininess);
                let one_minus = 1.0 - ndotv;
                let fresnel = 0.04 + 0.96 * one_minus.powi(5);
                let spec_intensity = spec_str_c * spec_pow * fresnel * sun_intensity;
                spec = sun_lin * spec_intensity;
            }
            (amb, sun_term, spec, use_ss, bias)
        };

        let make_vert = |pw: DVec3, uv: DVec2| -> ClipVert {
            let (su, sv, sd) = if let Some(smap) = self_shadow_map.filter(|_| enable_ss) {
                (pw.dot(smap.right), pw.dot(smap.up), pw.dot(smap.light_dir))
            } else {
                (0.0, 0.0, 0.0)
            };
            ClipVert {
                x: pw.x,
                y: pw.y,
                z: pw.z + camera_distance,
                u: uv.x * u_scale,
                v: uv.y * v_scale,
                su,
                sv,
                sd,
            }
        };

        let v0 = make_vert(p0w, tri.uv0);
        let v1 = make_vert(p1w, tri.uv1);
        let v2 = make_vert(p2w, tri.uv2);

        let in0 = v0.z > near_plane;
        let in1 = v1.z > near_plane;
        let in2 = v2.z > near_plane;
        let inside_count = (in0 as u8) + (in1 as u8) + (in2 as u8);
        if inside_count == 0 {
            continue;
        }

        let mut clipped = [None, None];
        match inside_count {
            3 => clipped[0] = Some((v0, v1, v2)),
            1 => {
                if in0 {
                    clipped[0] = Some((v0, intersect_near(v0, v1), intersect_near(v0, v2)));
                } else if in1 {
                    clipped[0] = Some((v1, intersect_near(v1, v2), intersect_near(v1, v0)));
                } else {
                    clipped[0] = Some((v2, intersect_near(v2, v0), intersect_near(v2, v1)));
                }
            }
            2 => {
                if !in0 {
                    let p10 = intersect_near(v1, v0);
                    let p20 = intersect_near(v2, v0);
                    clipped[0] = Some((v1, v2, p20));
                    clipped[1] = Some((v1, p20, p10));
                } else if !in1 {
                    let p01 = intersect_near(v0, v1);
                    let p21 = intersect_near(v2, v1);
                    clipped[0] = Some((v2, v0, p01));
                    clipped[1] = Some((v2, p01, p21));
                } else {
                    let p02 = intersect_near(v0, v2);
                    let p12 = intersect_near(v1, v2);
                    clipped[0] = Some((v0, v1, p12));
                    clipped[1] = Some((v0, p12, p02));
                }
            }
            _ => {}
        }

        for (va, vb, vc) in clipped.into_iter().flatten() {
            if va.z <= 0.0 || vb.z <= 0.0 || vc.z <= 0.0 {
                continue;
            }
            let inv_z0 = 1.0 / va.z;
            let inv_z1 = 1.0 / vb.z;
            let inv_z2 = 1.0 / vc.z;

            let s0 = camera_distance * inv_z0;
            let s1 = camera_distance * inv_z1;
            let s2 = camera_distance * inv_z2;

            let x0 = center_x + va.x * s0 * scale;
            let y0 = center_y - va.y * s0 * scale;
            let x1 = center_x + vb.x * s1 * scale;
            let y1 = center_y - vb.y * s1 * scale;
            let x2 = center_x + vc.x * s2 * scale;
            let y2 = center_y - vc.y * s2 * scale;

            let area = edge_fn(x0, y0, x1, y1, x2, y2);
            if area == 0.0 {
                continue;
            }
            #[cfg(not(target_family = "wasm"))]
            if let Some(out) = preview.as_deref_mut() {
                let (tw, th) = texture
                    .filter(|_| has_texture)
                    .map_or((0, 0), |tex| (tex.width, tex.height));
                let [r, g, b, a] = untextured_base_color.0;
                let lit = (tri_amb + tri_sun)
                    .as_vec3()
                    .extend(u16::from_le_bytes([r, g]) as f32);
                let spec = tri_spec.as_vec3().extend(u16::from_le_bytes([b, a]) as f32);
                for v in [va, vb, vc] {
                    out.push([
                        [
                            (v.x * camera_distance * scale / center_x) as f32,
                            (v.y * camera_distance * scale / center_y) as f32,
                            (v.z - near_plane) as f32,
                            v.z as f32,
                        ],
                        [v.u as f32, v.v as f32, tw as f32, th as f32],
                        lit.to_array(),
                        spec.to_array(),
                    ]);
                }
                continue;
            }
            let sign = if area > 0.0 { 1.0 } else { -1.0 };
            let abs_inv_area = sign / area;

            let x_min = x0.min(x1.min(x2));
            let x_max = x0.max(x1.max(x2));
            let y_min = y0.min(y1.min(y2));
            let y_max = y0.max(y1.max(y2));
            if x_max < 0.0 || x_min >= width as f64 || y_max < 0.0 || y_min >= height as f64 {
                continue;
            }
            let x_start = (x_min.floor() as isize).clamp(0, width as isize - 1) as usize;
            let x_end = (x_max.ceil() as isize).clamp(0, width as isize - 1) as usize;
            let y_start = (y_min.floor() as isize).clamp(0, height as isize - 1) as usize;
            let y_end = (y_max.ceil() as isize).clamp(0, height as isize - 1) as usize;

            let u0z = va.u * inv_z0;
            let v0z = va.v * inv_z0;
            let u1z = vb.u * inv_z1;
            let v1z = vb.v * inv_z1;
            let u2z = vc.u * inv_z2;
            let v2z = vc.v * inv_z2;

            let su0z = va.su * inv_z0;
            let sv0z = va.sv * inv_z0;
            let sd0z = va.sd * inv_z0;
            let su1z = vb.su * inv_z1;
            let sv1z = vb.sv * inv_z1;
            let sd1z = vb.sd * inv_z1;
            let su2z = vc.su * inv_z2;
            let sv2z = vc.sv * inv_z2;
            let sd2z = vc.sd * inv_z2;

            let px0 = x_start as f64 + 0.5;
            let py0 = y_start as f64 + 0.5;
            let mut w0_row = edge_fn(x1, y1, x2, y2, px0, py0) * sign;
            let mut w1_row = edge_fn(x2, y2, x0, y0, px0, py0) * sign;
            let mut w2_row = edge_fn(x0, y0, x1, y1, px0, py0) * sign;
            let dw0_dx = (y2 - y1) * sign;
            let dw1_dx = (y0 - y2) * sign;
            let dw2_dx = (y1 - y0) * sign;
            let dw0_dy = (x1 - x2) * sign;
            let dw1_dy = (x2 - x0) * sign;
            let dw2_dy = (x0 - x1) * sign;

            let tex_ref = if has_texture { texture } else { None };
            let (tex_w_usize, tex_max_u, tex_max_v) = if let Some(tex) = tex_ref {
                (
                    tex.width as usize,
                    tex.width as isize - 1,
                    tex.height as isize - 1,
                )
            } else {
                (0, 0, 0)
            };
            let full_light_col = tri_amb + tri_sun;
            let full_spec_col = tri_spec;

            for y in y_start..=y_end {
                let row = y * width;
                let mut w0 = w0_row;
                let mut w1 = w1_row;
                let mut w2 = w2_row;
                for x in x_start..=x_end {
                    if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                        let a = w0 * abs_inv_area;
                        let b = w1 * abs_inv_area;
                        let c = w2 * abs_inv_area;
                        let inv_z = a * inv_z0 + b * inv_z1 + c * inv_z2;
                        if inv_z > 0.0 {
                            let idx = row + x;
                            let inv_z_f32 = inv_z as f32;
                            if inv_z_f32 > depth_buffer[idx] {
                                let z = 1.0 / inv_z;
                                let mut skip_pixel = false;
                                let (base_lin, a_out) = if let Some(tex) = tex_ref {
                                    let u = (a * u0z + b * u1z + c * u2z) * z;
                                    let v = (a * v0z + b * v1z + c * v2z) * z;
                                    let tu = (u.floor() as isize).clamp(0, tex_max_u) as usize;
                                    let tv = (v.floor() as isize).clamp(0, tex_max_v) as usize;
                                    let ti = (tv * tex_w_usize + tu) * 4;
                                    let ta = tex.rgba[ti + 3];
                                    if ta == 0 {
                                        skip_pixel = true;
                                        (DVec3::ZERO, 0)
                                    } else {
                                        (
                                            DVec3::new(
                                                s2l[tex.rgba[ti] as usize] as f64,
                                                s2l[tex.rgba[ti + 1] as usize] as f64,
                                                s2l[tex.rgba[ti + 2] as usize] as f64,
                                            ),
                                            ta,
                                        )
                                    }
                                } else {
                                    (untex_lin, untex_a8)
                                };

                                if !skip_pixel {
                                    let (light_col, spec_col) = if tri_use_ss {
                                        if let Some(smap) = self_shadow_map {
                                            let su = (a * su0z + b * su1z + c * su2z) * z;
                                            let sv = (a * sv0z + b * sv1z + c * sv2z) * z;
                                            let sd = (a * sd0z + b * sd1z + c * sd2z) * z;
                                            let shadow = compute_self_shadow_factor(
                                                smap,
                                                su,
                                                sv,
                                                sd,
                                                ss_radius_c,
                                                tri_bias,
                                                ss_str_c,
                                            );
                                            (tri_amb + tri_sun * shadow, tri_spec * shadow)
                                        } else {
                                            (full_light_col, full_spec_col)
                                        }
                                    } else {
                                        (full_light_col, full_spec_col)
                                    };

                                    let r_lin =
                                        (base_lin.x * light_col.x + spec_col.x) * exposure_c;
                                    let g_lin =
                                        (base_lin.y * light_col.y + spec_col.y) * exposure_c;
                                    let b_lin =
                                        (base_lin.z * light_col.z + spec_col.z) * exposure_c;

                                    let r_map = if tone_map {
                                        r_lin / (1.0 + r_lin)
                                    } else {
                                        r_lin
                                    };
                                    let g_map = if tone_map {
                                        g_lin / (1.0 + g_lin)
                                    } else {
                                        g_lin
                                    };
                                    let b_map = if tone_map {
                                        b_lin / (1.0 + b_lin)
                                    } else {
                                        b_lin
                                    };

                                    let r_out =
                                        l2s[(r_map.clamp(0.0, 1.0) * lin_max).round() as usize];
                                    let g_out =
                                        l2s[(g_map.clamp(0.0, 1.0) * lin_max).round() as usize];
                                    let b_out =
                                        l2s[(b_map.clamp(0.0, 1.0) * lin_max).round() as usize];

                                    depth_buffer[idx] = inv_z_f32;
                                    let bi = idx * 4;
                                    if a_out == 0 {
                                        color_buffer[bi] = 0;
                                        color_buffer[bi + 1] = 0;
                                        color_buffer[bi + 2] = 0;
                                        color_buffer[bi + 3] = 0;
                                    } else {
                                        color_buffer[bi] = r_out;
                                        color_buffer[bi + 1] = g_out;
                                        color_buffer[bi + 2] = b_out;
                                        color_buffer[bi + 3] = a_out;
                                    }
                                }
                            }
                        }
                    }
                    w0 += dw0_dx;
                    w1 += dw1_dx;
                    w2 += dw2_dx;
                }
                w0_row += dw0_dy;
                w1_row += dw1_dy;
                w2_row += dw2_dy;
            }
        }
    }
}

pub(super) fn build_ground_mesh(ground_y: f64, half_size: f64, double_sided: bool) -> BedrockMesh {
    let p0 = DVec3::new(-half_size, ground_y, -half_size);
    let p1 = DVec3::new(half_size, ground_y, -half_size);
    let p2 = DVec3::new(half_size, ground_y, half_size);
    let p3 = DVec3::new(-half_size, ground_y, half_size);
    let mut triangles = vec![
        BedrockMeshTriangle {
            p0,
            p1,
            p2,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::Y,
        },
        BedrockMeshTriangle {
            p0,
            p1: p2,
            p2: p3,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::Y,
        },
    ];
    if double_sided {
        triangles.push(BedrockMeshTriangle {
            p0,
            p1: p2,
            p2: p1,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::NEG_Y,
        });
        triangles.push(BedrockMeshTriangle {
            p0,
            p1: p3,
            p2,
            uv0: DVec2::ZERO,
            uv1: DVec2::ZERO,
            uv2: DVec2::ZERO,
            normal: DVec3::NEG_Y,
        });
    }
    BedrockMesh {
        triangles,
        bounds_min: DVec3::new(-half_size, ground_y, -half_size),
        bounds_max: DVec3::new(half_size, ground_y, half_size),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rasterize_planar_shadow_mask(
    mesh: &BedrockMesh,
    mask: &mut [u8],
    depth_buffer: &[f32],
    width: usize,
    height: usize,
    extent: f64,
    fill_ratio: f64,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    light_direction: DVec3,
    light_follows_camera: bool,
    ground_y: f64,
    model_offset: DVec3,
    texture: Option<TextureView<'_>>,
    model_tex_w: u32,
    model_tex_h: u32,
    alpha_cutoff: u8,
) {
    if mesh.triangles.is_empty() || width == 0 || height == 0 {
        return;
    }
    if extent <= 0.0 {
        return;
    }

    let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);
    let light_dir = if light_direction.length_squared() > 0.0 {
        light_direction.normalize()
    } else {
        default_light_direction()
    };
    let light_dir_model = if light_follows_camera {
        rot.transpose().transform_vector3(light_dir).normalize()
    } else {
        light_dir
    };
    let shadow_dir = -light_dir_model;
    if shadow_dir.y.abs() <= SHADOW_DIRECTION_EPSILON {
        return;
    }

    let center_x = width as f64 * 0.5;
    let center_y = height as f64 * 0.5;
    let scale = ((width.min(height) as f64) / extent) * fill_ratio * zoom;
    let camera_distance = extent * 2.4;

    let alpha_test = texture.is_some() && model_tex_w > 0 && model_tex_h > 0;
    let tex_u_scale = texture
        .map(|t| {
            if model_tex_w > 0 {
                t.width as f64 / model_tex_w as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);
    let tex_v_scale = texture
        .map(|t| {
            if model_tex_h > 0 {
                t.height as f64 / model_tex_h as f64
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    let project = |p: DVec3| -> DVec3 {
        let shifted = p + model_offset;
        let t = (ground_y - shifted.y) / shadow_dir.y;
        DVec3::new(
            shifted.x + shadow_dir.x * t,
            shifted.y + shadow_dir.y * t,
            shifted.z + shadow_dir.z * t,
        )
    };

    for tri in &mesh.triangles {
        let a = rot.transform_vector3(project(tri.p0));
        let b = rot.transform_vector3(project(tri.p1));
        let c = rot.transform_vector3(project(tri.p2));

        let za = a.z + camera_distance;
        let zb = b.z + camera_distance;
        let zc = c.z + camera_distance;
        if za <= 0.0 || zb <= 0.0 || zc <= 0.0 {
            continue;
        }
        let sa = camera_distance / za;
        let sb = camera_distance / zb;
        let sc = camera_distance / zc;

        let x0 = center_x + a.x * sa * scale;
        let y0 = center_y - a.y * sa * scale;
        let x1 = center_x + b.x * sb * scale;
        let y1 = center_y - b.y * sb * scale;
        let x2 = center_x + c.x * sc * scale;
        let y2 = center_y - c.y * sc * scale;

        let area = edge_fn(x0, y0, x1, y1, x2, y2);
        if area == 0.0 {
            continue;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let abs_inv_area = sign / area;

        let x_min = x0.min(x1.min(x2));
        let x_max = x0.max(x1.max(x2));
        let y_min = y0.min(y1.min(y2));
        let y_max = y0.max(y1.max(y2));
        if x_max < 0.0 || x_min >= width as f64 || y_max < 0.0 || y_min >= height as f64 {
            continue;
        }
        let x_start = (x_min.floor() as isize).clamp(0, width as isize - 1) as usize;
        let x_end = (x_max.ceil() as isize).clamp(0, width as isize - 1) as usize;
        let y_start = (y_min.floor() as isize).clamp(0, height as isize - 1) as usize;
        let y_end = (y_max.ceil() as isize).clamp(0, height as isize - 1) as usize;

        let tu0 = tri.uv0.x * tex_u_scale;
        let tv0 = tri.uv0.y * tex_v_scale;
        let tu1 = tri.uv1.x * tex_u_scale;
        let tv1 = tri.uv1.y * tex_v_scale;
        let tu2 = tri.uv2.x * tex_u_scale;
        let tv2 = tri.uv2.y * tex_v_scale;

        let px0 = x_start as f64 + 0.5;
        let py0 = y_start as f64 + 0.5;
        let mut w0_row = edge_fn(x1, y1, x2, y2, px0, py0) * sign;
        let mut w1_row = edge_fn(x2, y2, x0, y0, px0, py0) * sign;
        let mut w2_row = edge_fn(x0, y0, x1, y1, px0, py0) * sign;
        let dw0_dx = (y2 - y1) * sign;
        let dw1_dx = (y0 - y2) * sign;
        let dw2_dx = (y1 - y0) * sign;
        let dw0_dy = (x1 - x2) * sign;
        let dw1_dy = (x2 - x0) * sign;
        let dw2_dy = (x0 - x1) * sign;
        let alpha_min = alpha_cutoff.max(1);

        for y in y_start..=y_end {
            let row = y * width;
            let mut w0 = w0_row;
            let mut w1 = w1_row;
            let mut w2 = w2_row;
            for x in x_start..=x_end {
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let alpha = w0 * abs_inv_area;
                    let beta = w1 * abs_inv_area;
                    let gamma = w2 * abs_inv_area;
                    if alpha * za + beta * zb + gamma * zc > 0.0 {
                        let idx = row + x;
                        if depth_buffer[idx] > 0.0 {
                            let mut visible = true;
                            if alpha_test {
                                let tex = texture.unwrap();
                                let us = ((alpha * tu0 + beta * tu1 + gamma * tu2).floor() as isize)
                                    .clamp(0, tex.width as isize - 1)
                                    as usize;
                                let vs = ((alpha * tv0 + beta * tv1 + gamma * tv2).floor() as isize)
                                    .clamp(0, tex.height as isize - 1)
                                    as usize;
                                if tex.rgba[(vs * tex.width as usize + us) * 4 + 3] < alpha_min {
                                    visible = false;
                                }
                            }
                            if visible {
                                mask[idx] = 255;
                            }
                        }
                    }
                }
                w0 += dw0_dx;
                w1 += dw1_dx;
                w2 += dw2_dx;
            }
            w0_row += dw0_dy;
            w1_row += dw1_dy;
            w2_row += dw2_dy;
        }
    }
}

pub(super) fn rasterize_contact_shadow_mask(
    depth_buffer: &[f32],
    mask: &mut [u8],
    width: usize,
    height: usize,
    depth_epsilon: f64,
) {
    let eps = if depth_epsilon.is_finite() {
        depth_epsilon.clamp(0.0, 0.25)
    } else {
        0.01
    };
    mask.fill(0);
    if eps <= 0.0 || width == 0 || height == 0 {
        return;
    }
    let rel_factor = 1.0 / (1.0 - eps) - 1.0;
    let max_inv_z = depth_buffer.iter().copied().fold(0.0f32, f32::max) as f64;
    if max_inv_z <= 0.0 || rel_factor <= 0.0 {
        return;
    }
    let min_dim = width.min(height);
    let min_delta_scale = if min_dim == 0 {
        0.25
    } else {
        (1.0 / (rel_factor * min_dim as f64)).max(0.25)
    };
    let min_delta = max_inv_z * rel_factor * min_delta_scale;

    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let idx = row + x;
            let inv_z = depth_buffer[idx] as f64;
            if inv_z <= 0.0 {
                continue;
            }
            let threshold = inv_z + (inv_z * rel_factor).max(min_delta);
            let mut occluded = false;
            'outer: for oy in -1isize..=1 {
                let ny = y as isize + oy;
                if ny < 0 || ny >= height as isize {
                    continue;
                }
                let n_row = (ny as usize) * width;
                for ox in -1isize..=1 {
                    if ox == 0 && oy == 0 {
                        continue;
                    }
                    let nx = x as isize + ox;
                    if nx < 0 || nx >= width as isize {
                        continue;
                    }
                    if (depth_buffer[n_row + nx as usize] as f64) > threshold {
                        occluded = true;
                        break 'outer;
                    }
                }
            }
            if occluded {
                mask[idx] = 255;
            }
        }
    }
}

pub(super) fn blur_mask(
    mask: &mut [u8],
    scratch: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
) {
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let r = radius as isize;
    let window = (radius * 2 + 1) as u32;

    for y in 0..height {
        let row = y * width;
        let mut sum = 0u32;
        for i in -r..=r {
            let x = i.clamp(0, width as isize - 1) as usize;
            sum += mask[row + x] as u32;
        }
        for x in 0..width {
            scratch[row + x] = (sum / window) as u8;
            let rx = (x as isize - r).clamp(0, width as isize - 1) as usize;
            let ax = (x as isize + r + 1).clamp(0, width as isize - 1) as usize;
            sum = sum + mask[row + ax] as u32 - mask[row + rx] as u32;
        }
    }

    for x in 0..width {
        let mut sum = 0u32;
        for i in -r..=r {
            let y = i.clamp(0, height as isize - 1) as usize;
            sum += scratch[y * width + x] as u32;
        }
        for y in 0..height {
            mask[y * width + x] = (sum / window) as u8;
            let ry = (y as isize - r).clamp(0, height as isize - 1) as usize;
            let ay = (y as isize + r + 1).clamp(0, height as isize - 1) as usize;
            sum = sum + scratch[ay * width + x] as u32 - scratch[ry * width + x] as u32;
        }
    }
}

pub(super) fn apply_shadow_mask(
    color_buffer: &mut [u8],
    depth_buffer: &[f32],
    mask: &[u8],
    strength: f64,
) {
    let s = strength.clamp(0.0, 1.0);
    if s <= 0.0 {
        return;
    }
    for (i, &a) in mask.iter().enumerate() {
        if a == 0 || depth_buffer[i] <= 0.0 {
            continue;
        }
        let factor = 1.0 - s * (a as f64 / 255.0);
        let bi = i * 4;
        color_buffer[bi] = (color_buffer[bi] as f64 * factor).round().clamp(0.0, 255.0) as u8;
        color_buffer[bi + 1] = (color_buffer[bi + 1] as f64 * factor)
            .round()
            .clamp(0.0, 255.0) as u8;
        color_buffer[bi + 2] = (color_buffer[bi + 2] as f64 * factor)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
}

pub(super) fn apply_shadow_mask_to_alpha(
    color_buffer: &mut [u8],
    depth_buffer: &[f32],
    mask: &[u8],
    strength: f64,
) {
    let s = strength.clamp(0.0, 1.0);
    let strength8 = (s * 255.0).round().clamp(0.0, 255.0) as u32;
    if strength8 == 0 {
        return;
    }
    for (i, &a) in mask.iter().enumerate() {
        if a == 0 || depth_buffer[i] <= 0.0 {
            continue;
        }
        let shadow_alpha = ((a as u32 * strength8 + 127) / 255) as u8;
        if shadow_alpha == 0 {
            continue;
        }
        let bi = i * 4;
        if shadow_alpha <= color_buffer[bi + 3] {
            continue;
        }
        color_buffer[bi] = 0;
        color_buffer[bi + 1] = 0;
        color_buffer[bi + 2] = 0;
        color_buffer[bi + 3] = shadow_alpha;
    }
}

pub(super) fn apply_ground_distance_fade(
    color_buffer: &mut [u8],
    depth_buffer: &[f32],
    width: usize,
    height: usize,
    camera_distance: f64,
    ground_half_size: f64,
) {
    if width == 0 || height == 0 || camera_distance <= 0.0 || ground_half_size <= 0.0 {
        return;
    }
    let start = camera_distance + ground_half_size * 0.85;
    let end = camera_distance + ground_half_size * 1.45;
    if end <= start {
        return;
    }
    let inv_start = 1.0 / start;
    let inv_end = 1.0 / end;
    let inv_range = 1.0 / (inv_start - inv_end);

    for (i, &inv_z_f32) in depth_buffer.iter().enumerate() {
        let inv_z = inv_z_f32 as f64;
        if inv_z <= 0.0 {
            continue;
        }
        let fade_t = smoothstep_f64(0.0, 1.0, (inv_start - inv_z) * inv_range);
        if fade_t <= 0.0 {
            continue;
        }
        let fade_float = 255.0 * (1.0 - fade_t);
        let mut fade_alpha = fade_float.floor() as i32;
        let frac = ((fade_float - fade_alpha as f64) * 256.0)
            .floor()
            .clamp(0.0, 255.0) as u32;
        let dither = ((i as u32).wrapping_mul(1103515245).wrapping_add(12345) >> 16) & 0xFF;
        if frac > dither {
            fade_alpha += 1;
        }
        let fade_alpha = fade_alpha.clamp(0, 255) as u8;
        if fade_alpha >= 255 {
            continue;
        }
        let bi = i * 4;
        let a = color_buffer[bi + 3];
        if a == 0 || a <= fade_alpha {
            continue;
        }
        if fade_alpha == 0 {
            color_buffer[bi..bi + 4].fill(0);
            continue;
        }
        // `color_buffer` 存储直通（Straight）RGBA8：淡出仅衰减 Alpha，保持直通 RGB 不被重复预乘。
        color_buffer[bi + 3] = fade_alpha;
    }
}

pub(super) fn composite_opaque_background(rgba: &mut [u8], background: Rgba8) {
    let bg_r = background.0[0] as u32;
    let bg_g = background.0[1] as u32;
    let bg_b = background.0[2] as u32;
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 255 {
            continue;
        }
        if a == 0 {
            px[0] = bg_r as u8;
            px[1] = bg_g as u8;
            px[2] = bg_b as u8;
            px[3] = 255;
            continue;
        }
        // 直通（Straight）前景覆叠到不透明背景：out = fg * a + bg * (1 - a)
        let inv_a = 255 - a;
        px[0] = ((px[0] as u32 * a + bg_r * inv_a + 127) / 255) as u8;
        px[1] = ((px[1] as u32 * a + bg_g * inv_a + 127) / 255) as u8;
        px[2] = ((px[2] as u32 * a + bg_b * inv_a + 127) / 255) as u8;
        px[3] = 255;
    }
}

#[inline]
fn edge_fn(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (cx - ax) * (by - ay) - (cy - ay) * (bx - ax)
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn draw_preview(
    w: u32,
    h: u32,
    vertices: &[crate::gpu_viewport::Vertex],
    texture: Option<TextureView<'_>>,
) -> Option<Vec<u8>> {
    use crate::gpu_viewport::Raster;
    static RASTER: Raster = Raster::new(include_str!("preview.wgsl"));
    let lut = color_luts();
    let skin = match texture {
        Some(tex) => tex
            .rgba
            .get(..tex.width as usize * tex.height as usize * 4)?,
        None => &[0; 4],
    };
    RASTER.draw(
        (w, h),
        [0; 4],
        vertices,
        None,
        &[
            skin,
            bytemuck::cast_slice(&lut.srgb_to_linear),
            &lut.linear_to_srgb,
        ],
    )
}
