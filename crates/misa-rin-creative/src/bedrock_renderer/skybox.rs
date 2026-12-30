use glam::{Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::{CloudNoiseTexture, RenderedFrame};

// ============================================================================
// 5. 体积云光线步进天空盒（完整 1:1 移植 `shaders/bake_clouds.frag` + `rayon` 并行）
// ============================================================================

/// 体积云渲染 Uniform 参数（1:1 对应 `shaders/bake_clouds.frag` 全部 uniform）。
#[derive(Debug, Clone, Copy)]
pub struct VolumetricCloudParams {
    pub width: u32,
    pub height: u32,
    pub time_hours: f32,
    pub seed: f32,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_zoom: f32,
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub zenith_color: Vec3,
    pub horizon_color: Vec3,
    pub cloud_color: Vec3,
    pub cloud_height: f32,
    pub tile_world_size: f32,
    pub block_texel_size: f32,
    pub cloud_opacity: f32,
    pub shadow_strength: f32,
}

/// 独立渲染纯体积云天空盒 RGBA8 帧（`rayon` 行级多核并行）。
pub fn render_volumetric_skybox_parallel(
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> RenderedFrame {
    let mut rgba = vec![0u8; (params.width as usize) * (params.height as usize) * 4];
    composite_volumetric_skybox_parallel(&mut rgba, params, cloud_noise);
    RenderedFrame {
        width: params.width,
        height: params.height,
        rgba,
    }
}

/// 并行评估体积云光线步进天空盒并与前景模型 RGBA8 缓冲合成（跳过前景完全不透明像素，极大提速！）。
pub fn composite_volumetric_skybox_parallel(
    rgba: &mut [u8],
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
) {
    let width = params.width as usize;
    let height = params.height as usize;
    if width == 0 || height == 0 {
        return;
    }

    let row_bytes = width * 4;
    let process_row = |(y, row): (usize, &mut [u8])| {
        let py = y as f32 + 0.5;
        for x in 0..width {
            let bi = x * 4;
            let fg_a = row[bi + 3];
            if fg_a == 255 {
                continue;
            }
            let sky_col = eval_bake_clouds_pixel(x as f32 + 0.5, py, params, cloud_noise);
            let bg_r = (sky_col.x.clamp(0.0, 1.0) * 255.0).round() as u32;
            let bg_g = (sky_col.y.clamp(0.0, 1.0) * 255.0).round() as u32;
            let bg_b = (sky_col.z.clamp(0.0, 1.0) * 255.0).round() as u32;

            if fg_a == 0 {
                row[bi] = bg_r as u8;
                row[bi + 1] = bg_g as u8;
                row[bi + 2] = bg_b as u8;
                row[bi + 3] = 255;
            } else {
                // 直通（Straight）前景覆叠到天空盒：out = fg * a + bg * (1 - a)
                let a = fg_a as u32;
                let inv_a = 255 - a;
                row[bi] = ((row[bi] as u32 * a + bg_r * inv_a + 127) / 255) as u8;
                row[bi + 1] = ((row[bi + 1] as u32 * a + bg_g * inv_a + 127) / 255) as u8;
                row[bi + 2] = ((row[bi + 2] as u32 * a + bg_b * inv_a + 127) / 255) as u8;
                row[bi + 3] = 255;
            }
        }
    };
    #[cfg(not(target_family = "wasm"))]
    rgba.par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(process_row);
    #[cfg(target_family = "wasm")]
    rgba.chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(process_row);
}

#[inline]
fn rotate_y_f32(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(c * v.x + s * v.z, v.y, -s * v.x + c * v.z)
}

#[inline]
fn rotate_x_f32(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    Vec3::new(v.x, c * v.y - s * v.z, s * v.y + c * v.z)
}

#[inline]
fn fract_f32(x: f32) -> f32 {
    x - x.floor()
}

#[inline]
fn fract_vec3(v: Vec3) -> Vec3 {
    Vec3::new(fract_f32(v.x), fract_f32(v.y), fract_f32(v.z))
}

#[inline]
fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash11(n: f32) -> f32 {
    fract_f32(n.sin() * 43758.5453)
}

#[inline]
fn hash12(p: Vec2) -> f32 {
    let mut p3 = fract_vec3(Vec3::new(p.x, p.y, p.x) * 0.1031);
    p3 += Vec3::splat(p3.dot(Vec3::new(p3.y, p3.z, p3.x) + Vec3::splat(33.33)));
    fract_f32((p3.x + p3.y) * p3.z)
}

#[inline]
fn hash13(p3: Vec3) -> f32 {
    let mut p3 = fract_vec3(p3 * 0.1031);
    p3 += Vec3::splat(p3.dot(Vec3::new(p3.y, p3.z, p3.x) + Vec3::splat(33.33)));
    fract_f32((p3.x + p3.y) * p3.z)
}

#[inline]
fn noise2(x: Vec2, cloud_noise: Option<&CloudNoiseTexture>) -> f32 {
    if let Some(tex) = cloud_noise {
        // 使用加载的 `assets/clouds.png` 作为平铺天气/云噪声贴图
        return tex.sample_bilinear(x.x * 0.125, x.y * 0.125);
    }
    let i = x.floor();
    let mut f = x - i;
    f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let a = hash12(i);
    let b = hash12(i + Vec2::new(1.0, 0.0));
    let c = hash12(i + Vec2::new(0.0, 1.0));
    let d = hash12(i + Vec2::new(1.0, 1.0));
    let u = a + (b - a) * f.x;
    let v = c + (d - c) * f.x;
    u + (v - u) * f.y
}

#[inline]
fn noise3(x: Vec3) -> f32 {
    let i = x.floor();
    let mut f = x - i;
    f = f * f * (Vec3::splat(3.0) - 2.0 * f);

    let n000 = hash13(i + Vec3::new(0.0, 0.0, 0.0));
    let n100 = hash13(i + Vec3::new(1.0, 0.0, 0.0));
    let n010 = hash13(i + Vec3::new(0.0, 1.0, 0.0));
    let n110 = hash13(i + Vec3::new(1.0, 1.0, 0.0));
    let n001 = hash13(i + Vec3::new(0.0, 0.0, 1.0));
    let n101 = hash13(i + Vec3::new(1.0, 0.0, 1.0));
    let n011 = hash13(i + Vec3::new(0.0, 1.0, 1.0));
    let n111 = hash13(i + Vec3::new(1.0, 1.0, 1.0));

    let n00 = n000 + (n100 - n000) * f.x;
    let n10 = n010 + (n110 - n010) * f.x;
    let n01 = n001 + (n101 - n001) * f.x;
    let n11 = n011 + (n111 - n011) * f.x;

    let n0 = n00 + (n10 - n00) * f.y;
    let n1 = n01 + (n11 - n01) * f.y;
    n0 + (n1 - n0) * f.z
}

#[inline]
fn fbm3(mut p: Vec3) -> f32 {
    // GLSL 列主序 mat3(0.00, 0.80, 0.60, -0.80, 0.36, -0.48, -0.60, -0.48, 0.64)
    let mul_m = |v: Vec3| -> Vec3 {
        Vec3::new(
            0.00 * v.x - 0.80 * v.y - 0.60 * v.z,
            0.80 * v.x + 0.36 * v.y - 0.48 * v.z,
            0.60 * v.x - 0.48 * v.y + 0.64 * v.z,
        )
    };
    let mut f = 0.0;
    f += 0.5000 * noise3(p);
    p = mul_m(p) * 2.02;
    f += 0.2500 * noise3(p);
    p = mul_m(p) * 2.03;
    f += 0.1250 * noise3(p);
    f
}

#[inline]
fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * cos_theta).max(1e-4);
    (1.0 - g2) / denom.powf(1.5)
}

#[inline]
fn numerical_mie_fit(costh: f32) -> f32 {
    const BP: [f32; 10] = [
        9.805233e-06,
        -6.500000e+01,
        -5.500000e+01,
        8.194068e-01,
        1.388198e-01,
        -8.370334e+01,
        7.810083e+00,
        2.054747e-03,
        2.600563e-02,
        -4.552125e-12,
    ];
    let p1 = costh + BP[3];
    let e0 = (BP[1] * costh + BP[2]).exp() * BP[0];
    let e1 = (BP[5] * p1 * p1).exp() * BP[4];
    let e2 = (BP[6] * costh).exp() * BP[7];
    let e3 = (BP[9] * costh).exp() * BP[8];
    e0 + e1 + e2 + e3
}

fn sample_clouds_density(
    p: Vec3,
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
    fast: bool,
) -> (f32, f32) {
    let cloud_base = params.cloud_height.max(0.0);
    let cloud_thickness = params.block_texel_size.max(12.0);
    let cloud_h = ((p.y - cloud_base) / cloud_thickness.max(1e-3)).clamp(0.0, 1.0);
    if cloud_h <= 0.0 || cloud_h >= 1.0 {
        return (0.0, cloud_h);
    }

    let world_scale = params.tile_world_size.max(1.0) / 16.0;
    let mut wp =
        p * world_scale + Vec3::new(params.seed * 0.27, params.seed * 0.19, params.seed * 0.23);

    wp.z += params.time_hours * 10.3;
    let large_weather = ((noise2(Vec2::new(-0.00005 * wp.z, -0.00005 * wp.x), cloud_noise) - 0.18)
        * 5.0)
        .clamp(0.0, 2.0);
    wp.x += params.time_hours * 8.3;
    let mut weather = large_weather
        * (noise2(Vec2::new(0.0002 * wp.z, 0.0002 * wp.x), cloud_noise) - 0.28).max(0.0)
        / 0.72;
    weather *= smoothstep_f32(0.0, 0.5, cloud_h) * smoothstep_f32(1.0, 0.5, cloud_h);
    let cloud_shape = weather.powf(0.3 + 1.5 * smoothstep_f32(0.2, 0.5, cloud_h));
    if cloud_shape <= 0.0 {
        return (0.0, cloud_h);
    }

    wp.x += params.time_hours * 12.3;
    let mut den = (cloud_shape - 0.7 * fbm3(wp * 0.01)).max(0.0);
    if den <= 0.0 {
        return (0.0, cloud_h);
    }
    if fast {
        return (large_weather * 0.2 * (5.0 * den).min(1.0), cloud_h);
    }
    wp.y += params.time_hours * 15.2;
    den = (den - 0.2 * fbm3(wp * 0.05)).max(0.0);
    (large_weather * 0.2 * (5.0 * den).min(1.0), cloud_h)
}

#[allow(clippy::too_many_arguments)]
fn eval_light_ray(
    mut p: Vec3,
    phase_fn: f32,
    dc: f32,
    mu: f32,
    sun_dir: Vec3,
    cloud_h: f32,
    cloud_thickness: f32,
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
    fast: bool,
) -> f32 {
    let nb_sample_light = if fast { 7 } else { 16 };
    let z_maxl = (cloud_thickness * 2.5).max(24.0);
    let step_l = z_maxl / nb_sample_light as f32;

    let mut light_ray_den = 0.0f32;
    p += sun_dir * step_l * hash11(p.dot(Vec3::new(12.256, 2.646, 6.356)) + params.time_hours);
    for j in 0..nb_sample_light {
        let (d, _) =
            sample_clouds_density(p + sun_dir * (j as f32 * step_l), params, cloud_noise, fast);
        light_ray_den += d;
    }

    if fast {
        let result = (0.5 * (-0.4 * step_l * light_ray_den).exp()
            + (-mu * 0.6 + 0.3).max(0.0) * (-0.02 * step_l * light_ray_den).exp())
            * phase_fn;
        return result.clamp(0.0, 1.0);
    }

    let scatter_amount = 0.008 + (1.0 - 0.008) * smoothstep_f32(0.96, 0.0, mu);
    let beers_law = (-step_l * light_ray_den).exp()
        + 0.5 * scatter_amount * (-0.1 * step_l * light_ray_den).exp()
        + scatter_amount * 0.4 * (-0.02 * step_l * light_ray_den).exp();
    let height_boost = 0.3 + 5.5 * cloud_h;
    let dens_boost = (dc * 8.5).min(1.0).powf(height_boost);
    let t_mix = (light_ray_den * 0.4).clamp(0.0, 1.0);
    let mult = (0.05 + 1.5 * dens_boost) * (1.0 - t_mix) + t_mix;
    (beers_law * phase_fn * mult).clamp(0.0, 1.0)
}

fn eval_bake_clouds_pixel(
    coord_x: f32,
    coord_y: f32,
    params: &VolumetricCloudParams,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> Vec3 {
    let res_x = params.width as f32;
    let res_y = (params.height as f32).max(1.0);
    let uv_x = coord_x / res_x;
    let uv_y = coord_y / res_y;

    let normalized_time = params.time_hours.rem_euclid(24.0);
    let pi_f = std::f32::consts::PI;
    let tau_f = std::f32::consts::TAU;
    let day_phase = ((normalized_time - 6.0) / 12.0) * pi_f;
    let sun_height = day_phase.sin().clamp(-1.0, 1.0);
    let day_blend = smoothstep_f32(-0.35, 0.15, sun_height);
    let night_blend = 1.0 - day_blend;

    let aspect = res_x / res_y;
    let px = (uv_x - 0.5) * 2.0 * aspect;
    let py = (0.5 - uv_y) * 2.0;
    let zoom = params.camera_zoom.clamp(0.8, 2.5);
    let fov = 1.1 / zoom;
    let mut ray_dir = Vec3::new(px, py, fov).normalize();
    ray_dir = rotate_x_f32(ray_dir, -params.camera_pitch);
    ray_dir = rotate_y_f32(ray_dir, -params.camera_yaw);

    let sun_dir = params.sun_dir.normalize_or_zero();
    let sky_t = (1.0 - ray_dir.y).clamp(0.0, 1.0);
    let mut sky = params.zenith_color.lerp(params.horizon_color, sky_t);

    // 星空（夜间可见，位于云层之后）
    let mut stars_strength = night_blend.clamp(0.0, 1.0).powf(1.8);
    stars_strength *= smoothstep_f32(0.02, 0.38, ray_dir.y);
    if stars_strength > 0.001 {
        let sky_uv = Vec2::new(
            ray_dir.x.atan2(ray_dir.z) / tau_f + 0.5,
            ray_dir.y.clamp(-1.0, 1.0).asin() / pi_f + 0.5,
        );
        let star_coord = sky_uv * Vec2::new(520.0, 260.0);
        let base_cell = star_coord.floor();
        let mut stars = Vec3::ZERO;
        for oy in -1..=1 {
            for ox in -1..=1 {
                let cell = base_cell + Vec2::new(ox as f32, oy as f32);
                let rnd = hash12(cell + Vec2::splat(params.seed * 0.031 + 12.34));
                if rnd > 0.985 {
                    let jitter = Vec2::new(
                        hash12(cell + Vec2::new(3.1, 5.7)),
                        hash12(cell + Vec2::new(7.3, 1.9)),
                    );
                    let star_pos = cell + jitter;
                    let d = star_coord - star_pos;
                    let dist2 = d.dot(d);
                    let size = 0.03 + (0.11 - 0.03) * hash12(cell + Vec2::new(2.2, 9.4));
                    let size2 = (size * size).max(1e-4);
                    let core = smoothstep_f32(size2, 0.0, dist2);
                    let sparkle = smoothstep_f32(0.985, 0.9995, rnd);
                    let twinkle =
                        0.75 + 0.25 * ((params.time_hours * 0.18 + rnd * 17.0) * tau_f).sin();
                    let intensity = core * sparkle * twinkle;
                    let star_col = Vec3::new(0.65, 0.72, 1.0)
                        .lerp(Vec3::ONE, hash12(cell + Vec2::new(5.9, 2.6)));
                    stars += star_col * intensity;
                }
            }
        }
        sky += stars * stars_strength * 0.95;
    }

    // 太阳与月亮
    let azimuth = (normalized_time / 24.0) * tau_f;
    let sun_disc_dir = Vec3::new(azimuth.cos(), sun_height, -azimuth.sin()).normalize();
    let moon_disc_dir =
        Vec3::new((azimuth + pi_f).cos(), -sun_height, -(azimuth + pi_f).sin()).normalize();
    let sun_dot = ray_dir.dot(sun_disc_dir).clamp(-1.0, 1.0);
    let moon_dot = ray_dir.dot(moon_disc_dir).clamp(-1.0, 1.0);

    let sun_core = smoothstep_f32(0.040f32.cos(), 1.0, sun_dot);
    let sun_glow = smoothstep_f32(0.130f32.cos(), 1.0, sun_dot).powf(2.4);
    let sun_vis = smoothstep_f32(-0.12, 0.05, sun_height) * day_blend;
    let sun_col = Vec3::new(1.0, 0.66, 0.34).lerp(params.sun_color, 0.65);
    sky += sun_col * sun_vis * (sun_glow * 0.45 + sun_core * 1.35);

    let moon_core = smoothstep_f32(0.034f32.cos(), 1.0, moon_dot);
    let moon_glow = smoothstep_f32(0.090f32.cos(), 1.0, moon_dot).powf(2.0);
    let moon_vis = smoothstep_f32(-0.10, 0.06, -sun_height) * night_blend;
    let moon_col = Vec3::new(0.55, 0.62, 0.85).lerp(params.sun_color, 0.85);
    sky += moon_col * moon_vis * (moon_glow * 0.22 + moon_core * 0.62);

    if ray_dir.y <= 0.001 {
        return sky.clamp(Vec3::ZERO, Vec3::ONE);
    }

    let cloud_base = params.cloud_height;
    let thickness = params.block_texel_size.max(6.0);
    let cloud_top = cloud_base + thickness;
    let mut t0 = cloud_base / ray_dir.y;
    let mut t1 = cloud_top / ray_dir.y;
    if t1 <= 0.0 {
        return sky.clamp(Vec3::ZERO, Vec3::ONE);
    }
    t0 = t0.max(0.0);
    t1 = t1.min(t0 + thickness * 7.0);
    if t1 <= t0 {
        return sky.clamp(Vec3::ZERO, Vec3::ONE);
    }

    let shadow_strength = params.shadow_strength.clamp(0.0, 1.0);
    let mut density_scale = 0.18 + (0.88 - 0.18) * params.cloud_opacity.clamp(0.0, 1.0);
    density_scale *= smoothstep_f32(0.05, 0.28, ray_dir.y);

    const STEPS: usize = 24;
    let dt = (t1 - t0) / STEPS as f32;
    let jitter = hash13(Vec3::new(coord_x, coord_y, params.seed)) - 0.5;
    let t_start = t0 + jitter * dt;

    let mut trans = 1.0f32;
    let mut accum = Vec3::ZERO;
    let absorption = 0.48f32;
    let scatter_scale = 1.75f32;
    let mu = ray_dir.dot(sun_dir).clamp(-1.0, 1.0);
    let phase = hg_phase(mu, 0.70);
    let phase_forward = hg_phase(mu, 0.90) * 0.18;
    let mie_phase = (numerical_mie_fit(mu) * 0.12).clamp(0.0, 1.0);
    let fast = (res_x * res_y) > 900_000.0;

    for i in 0..STEPS {
        let pos = ray_dir * (t_start + i as f32 * dt);
        let (raw_d, cloud_h) = sample_clouds_density(pos, params, cloud_noise, fast);
        let d = raw_d * density_scale;
        if d > 0.001 {
            let mut light_t = 1.0f32;
            if shadow_strength > 0.001 {
                let raw_light = eval_light_ray(
                    pos,
                    mie_phase,
                    d,
                    mu,
                    sun_dir,
                    cloud_h,
                    thickness,
                    params,
                    cloud_noise,
                    fast,
                );
                light_t = 1.0 + (raw_light - 1.0) * shadow_strength;
            }

            let ambient_tint = sky.lerp(Vec3::ONE, 0.28);
            let ambient = ambient_tint * (0.34 + 0.62 * (1.0 - sky_t));
            let sun_lit = params.sun_color * (0.62 * phase + phase_forward) * light_t;
            let lighting = (ambient + sun_lit).max(ambient_tint * 0.25 + Vec3::splat(0.04));

            let step_ext = d * dt * absorption;
            let atten = (-step_ext).exp();
            let scatter_amt = 1.0 - atten;

            let albedo = Vec3::ONE.lerp(params.cloud_color, 0.18);
            let powder = 1.0 - (-d * 2.4).exp();
            let mut col = albedo * lighting * (0.88 + 0.70 * powder);
            col += albedo * params.sun_color * (0.06 + 0.04 * powder) * (1.0 - light_t);

            accum += trans * scatter_amt * col * scatter_scale;
            trans *= atten;
            if trans < 0.012 {
                break;
            }
        }
    }

    (sky * trans + accum).clamp(Vec3::ZERO, Vec3::ONE)
}

