use crate::bedrock_renderer::CloudNoiseTexture;
use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::collections::hash_map::DefaultHasher;
use std::f32::consts::{PI as PI_F32, TAU as TAU_F32};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use super::math::{build_orthonormal_basis, pcg_hash, smoothstep};
use super::{
    ENV_MAP_HEIGHT, ENV_MAP_WIDTH, GroundMaterialKind, PathTraceOptions, SkyEnvironmentKind,
};

// ============================================================================
// 5. 预烘焙 HDR 物理大气天空 + 3D 体积云 + 摄影棚 HDRI（带线程安全缓存）
// ============================================================================

/// 用于 NEE 直接光采样的方向性面积光源（太阳/月亮/棚拍柔光箱）。
#[derive(Debug, Clone, Copy)]
pub struct DirectionalAreaLight {
    /// 指向光源中心的单位方向向量。
    pub dir: Vec3,
    /// 线性 HDR 辐照度贡献（已包含光源角面积积分强度）。
    pub irradiance: Vec3,
    /// 光源半张角（弧度），决定物理阴影的近实远虚柔和度。
    pub angular_radius: f32,
}

/// 512×256 预烘焙等距柱状投影 HDR 环境贴图与主光源集合。
pub struct HdrEnvMap {
    pub width: usize,
    pub height: usize,
    /// 线性 HDR 辐射度像素（行优先，`width * height`）。
    pub pixels: Vec<[f32; 3]>,
    /// 主光源方向（物理太阳或主柔光箱方向）。
    pub sun_dir: Vec3,
    /// 地平线平均大气透视色（供远景雾与水面折射融合）。
    pub horizon_color: Vec3,
    /// 供 NEE 直接光采样的主光源列表。
    pub lights: Vec<DirectionalAreaLight>,
}

type EnvMapCacheSlot = Mutex<Option<(u64, Arc<HdrEnvMap>)>>;
static ENV_MAP_CACHE: OnceLock<EnvMapCacheSlot> = OnceLock::new();

impl HdrEnvMap {
    /// 获取或生成缓存的 512×256 HDR 环境贴图（相机移动时 0ms 直接复用）。
    pub fn get_or_build(
        options: &PathTraceOptions,
        cloud_noise: Option<&CloudNoiseTexture>,
    ) -> Arc<Self> {
        let key = compute_env_cache_key(options, cloud_noise);
        let cache = ENV_MAP_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock()
            && let Some((cached_key, ref map)) = *guard
            && cached_key == key
        {
            return Arc::clone(map);
        }
        let built = Arc::new(Self::build(options, cloud_noise));
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((key, Arc::clone(&built)));
        }
        built
    }

    /// 主动构建 512×256 HDR 环境贴图。
    pub fn build(options: &PathTraceOptions, cloud_noise: Option<&CloudNoiseTexture>) -> Self {
        let opts = options.sanitized();
        let width = ENV_MAP_WIDTH;
        let height = ENV_MAP_HEIGHT;

        match opts.sky_mode {
            SkyEnvironmentKind::PhysicalSky => {
                build_physical_sky_env(width, height, &opts, cloud_noise)
            }
            SkyEnvironmentKind::StudioSoftbox => build_studio_softbox_env(width, height, &opts),
            SkyEnvironmentKind::None => build_minimal_none_env(width, height, &opts),
        }
    }

    /// 沿世界方向 `dir`（单位向量）双线性采样 HDR 环境辐射度。
    #[inline]
    pub fn sample_dir(&self, dir: Vec3) -> Vec3 {
        let d = dir.normalize_or_zero();
        let phi = d.z.atan2(d.x); // [-PI, PI]
        let u = (phi / TAU_F32).rem_euclid(1.0);
        let v = (d.y.clamp(-1.0, 1.0).acos() / PI_F32).clamp(0.0, 1.0);

        let fx = u * self.width as f32;
        let fy = v * (self.height - 1) as f32;
        let x0 = (fx.floor() as usize) % self.width;
        let x1 = (x0 + 1) % self.width;
        let y0 = (fy.floor() as usize).min(self.height - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx.fract();
        let ty = fy.fract();

        let c00 = Vec3::from_array(self.pixels[y0 * self.width + x0]);
        let c10 = Vec3::from_array(self.pixels[y0 * self.width + x1]);
        let c01 = Vec3::from_array(self.pixels[y1 * self.width + x0]);
        let c11 = Vec3::from_array(self.pixels[y1 * self.width + x1]);

        let top = c00 + (c10 - c00) * tx;
        let bot = c01 + (c11 - c01) * tx;
        top + (bot - top) * ty
    }
}

fn compute_env_cache_key(
    options: &PathTraceOptions,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> u64 {
    let opts = options.sanitized();
    let mut h = DefaultHasher::new();
    opts.sky_mode.hash(&mut h);
    ((opts.time_hours * 100.0).round() as i64).hash(&mut h);
    ((opts.sun_azimuth_deg * 10.0).round() as i64).hash(&mut h);
    opts.show_clouds.hash(&mut h);
    ((opts.cloud_coverage * 100.0).round() as i64).hash(&mut h);
    ((opts.atmosphere_density * 100.0).round() as i64).hash(&mut h);
    opts.seed.hash(&mut h);
    if let Some(cn) = cloud_noise {
        cn.width.hash(&mut h);
        cn.height.hash(&mut h);
        let step = (cn.luma.len() / 32).max(1);
        for v in cn.luma.iter().step_by(step) {
            v.to_bits().hash(&mut h);
        }
    } else {
        0u32.hash(&mut h);
    }
    h.finish()
}

/// 由时间（0..24h）与太阳方位角（度）计算物理太阳方向。
pub(super) fn compute_physical_sun_dir(time_hours: f64, sun_azimuth_deg: f64) -> Vec3 {
    // 6:00 日出 (0°), 12:00 正午 (~72°), 18:00 日落 (0°), 0:00 午夜 (-72°)
    let day_phase = ((time_hours - 6.0) / 24.0) * std::f64::consts::TAU;
    let elevation = day_phase.sin() * 72.0_f64.to_radians();
    let az = sun_azimuth_deg.to_radians();
    Vec3::new(
        (elevation.cos() * az.sin()) as f32,
        elevation.sin() as f32,
        (elevation.cos() * az.cos()) as f32,
    )
    .normalize()
}

#[inline]
fn henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * cos_theta).max(1e-4);
    (1.0 - g2) / (4.0 * PI_F32 * denom * denom.sqrt())
}

#[inline]
fn hash31(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ (z as u32).wrapping_mul(2_147_483_647)
        ^ seed.wrapping_mul(1_597_334_677);
    h = pcg_hash(h);
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
fn value_noise_3d(p: Vec3, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let ix = i.x as i32;
    let iy = i.y as i32;
    let iz = i.z as i32;

    let n000 = hash31(ix, iy, iz, seed);
    let n100 = hash31(ix + 1, iy, iz, seed);
    let n010 = hash31(ix, iy + 1, iz, seed);
    let n110 = hash31(ix + 1, iy + 1, iz, seed);
    let n001 = hash31(ix, iy, iz + 1, seed);
    let n101 = hash31(ix + 1, iy, iz + 1, seed);
    let n011 = hash31(ix, iy + 1, iz + 1, seed);
    let n111 = hash31(ix + 1, iy + 1, iz + 1, seed);

    let nx00 = n000 + (n100 - n000) * u.x;
    let nx10 = n010 + (n110 - n010) * u.x;
    let nx01 = n001 + (n101 - n001) * u.x;
    let nx11 = n011 + (n111 - n011) * u.x;
    let nxy0 = nx00 + (nx10 - nx00) * u.y;
    let nxy1 = nx01 + (nx11 - nx01) * u.y;
    nxy0 + (nxy1 - nxy0) * u.z
}

#[inline]
fn fbm_3d(mut p: Vec3, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.55f32;
    for oct in 0..4u32 {
        sum += amp * value_noise_3d(p, seed.wrapping_add(oct * 1013));
        p = p * 2.07 + Vec3::new(17.3, -9.1, 13.7);
        amp *= 0.48;
    }
    sum
}

#[inline]
fn sample_cloud_density(
    pos: Vec3,
    h0: f32,
    h1: f32,
    coverage: f32,
    seed: u32,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> f32 {
    let h_frac = ((pos.y - h0) / (h1 - h0)).clamp(0.0, 1.0);
    // 积云垂直剖面：平底蓬松顶
    let vertical_profile = smoothstep(0.0, 0.22, h_frac) * (1.0 - smoothstep(0.58, 1.0, h_frac));
    if vertical_profile <= 0.001 {
        return 0.0;
    }

    let base_noise = fbm_3d(Vec3::new(pos.x * 0.28, pos.y * 0.52, pos.z * 0.28), seed);
    let detail = value_noise_3d(pos * 1.15, seed.wrapping_add(7919));
    let tex_mod = if let Some(cn) = cloud_noise {
        let u = pos.x * 0.045 + 0.13;
        let v = pos.z * 0.045 + 0.27;
        0.55 + 0.75 * cn.sample_bilinear(u, v)
    } else {
        1.0
    };

    let shape = (base_noise * 0.78 + detail * 0.22) * tex_mod;
    let threshold = 0.72 - coverage * 0.42;
    let d = ((shape - threshold) / (1.0 - threshold).max(0.15)).clamp(0.0, 1.0);
    (d * vertical_profile * 2.2).clamp(0.0, 2.0)
}

fn build_physical_sky_env(
    width: usize,
    height: usize,
    opts: &PathTraceOptions,
    cloud_noise: Option<&CloudNoiseTexture>,
) -> HdrEnvMap {
    let sun_dir = compute_physical_sun_dir(opts.time_hours, opts.sun_azimuth_deg);
    let sun_el = sun_dir.y;

    // 昼夜过渡权重：day_t=1 为白天，0 为深黑月夜，twilight_t 在日出/日落时达峰
    let day_t = smoothstep(-0.08, 0.22, sun_el);
    let twilight_t = (1.0 - smoothstep(0.0, 0.36, sun_el.abs())) * smoothstep(-0.14, 0.02, sun_el);
    let night_t = 1.0 - smoothstep(-0.12, 0.08, sun_el);
    let atmo = opts.atmosphere_density as f32;

    // 太阳大气消光透射率（Nishita 物理光学厚度近似）
    let sun_air_mass = 1.0 / (sun_el.max(0.012) + 0.12);
    let beta_r = Vec3::new(0.055, 0.135, 0.31) * (0.65 + atmo * 0.75);
    let beta_m = Vec3::splat(0.045 * (0.5 + atmo));
    let sun_trans = Vec3::new(
        (-(beta_r.x + beta_m.x) * sun_air_mass).exp(),
        (-(beta_r.y + beta_m.y) * sun_air_mass).exp(),
        (-(beta_r.z + beta_m.z) * sun_air_mass).exp(),
    );

    // 太阳与月亮主光颜色及强度
    let sun_hdr_color = (Vec3::new(1.0, 0.96, 0.90) * sun_trans
        + Vec3::new(1.0, 0.42, 0.14) * (twilight_t * 0.45))
        .max(Vec3::ZERO);

    let moon_dir = Vec3::new(-sun_dir.x, (-sun_dir.y).clamp(0.24, 0.85), -sun_dir.z).normalize();
    let moon_hdr_color = Vec3::new(0.45, 0.62, 0.95);

    // 天顶与地平线基准物理色调
    let day_zenith = Vec3::new(0.11, 0.34, 0.85);
    let day_horizon = Vec3::new(0.68, 0.84, 0.98) * (0.85 + atmo * 0.35);
    let golden_zenith = Vec3::new(0.14, 0.20, 0.48);
    let golden_horizon = Vec3::new(1.35, 0.56, 0.28) * (0.8 + atmo * 0.45);
    let twilight_anti_horizon = Vec3::new(0.55, 0.34, 0.54);
    let night_zenith = Vec3::new(0.008, 0.015, 0.038);
    let night_horizon = Vec3::new(0.028, 0.048, 0.095);

    let zenith_base = night_zenith * night_t
        + (day_zenith * (1.0 - twilight_t * 0.72) + golden_zenith * (twilight_t * 0.72)) * day_t
        + golden_zenith * (twilight_t * 0.25);

    let evaluate_sky = |dir: Vec3| -> Vec3 {
        let up = dir.y.clamp(-1.0, 1.0);
        let up_pos = up.max(0.0);

        // 视线方向瑞利/米氏高度衰减
        let horizon_curve = (1.0 - up_pos).powf(2.6 + (1.0 - atmo) * 1.4);
        let sun_cos = dir.dot(sun_dir).clamp(-1.0, 1.0);
        let sun_side = (sun_cos * 0.5 + 0.5).powf(1.5);

        let horizon_day = day_horizon * (1.0 - twilight_t)
            + (twilight_anti_horizon * (1.0 - sun_side) + golden_horizon * sun_side) * twilight_t;
        let horizon_col = night_horizon * night_t + horizon_day * (1.0 - night_t * 0.9);

        let mut col = zenith_base * (1.0 - horizon_curve) + horizon_col * horizon_curve;

        // 日出/日落玫紫过渡带
        if twilight_t > 0.01 {
            let belt = (-((up_pos - 0.18) * 5.0).powi(2)).exp();
            let coral_purple = Vec3::new(0.92, 0.38, 0.42) * sun_side
                + Vec3::new(0.36, 0.22, 0.52) * (1.0 - sun_side);
            col += coral_purple * (belt * twilight_t * 0.42);
        }

        // 米氏前向散射太阳辉光与大气光柱
        if day_t > 0.01 || twilight_t > 0.01 {
            let mie_narrow = henyey_greenstein(sun_cos, 0.78);
            let mie_wide = henyey_greenstein(sun_cos, 0.42);
            let mie_strength = (0.28 + atmo * 0.95) * (day_t + twilight_t * 0.85);
            let horizon_boost = 1.0 + horizon_curve * 1.6;
            col += sun_hdr_color
                * ((mie_narrow * 0.55 + mie_wide * 0.35) * mie_strength * horizon_boost);

            // 高亮 HDR 太阳盘面
            let sun_ang = sun_cos.acos();
            let disc = 1.0 - smoothstep(0.022, 0.036, sun_ang);
            if disc > 0.0 && sun_dir.y > -0.04 {
                let above_horizon = smoothstep(-0.04, 0.02, sun_dir.y);
                col += sun_hdr_color * (disc * 24.0 * above_horizon);
            }
        }

        // 月夜星辰、银河与冷银月盘
        if night_t > 0.02 && up > 0.0 {
            let moon_cos = dir.dot(moon_dir).clamp(-1.0, 1.0);
            let moon_ang = moon_cos.acos();
            let moon_disc = 1.0 - smoothstep(0.022, 0.032, moon_ang);
            let moon_halo = henyey_greenstein(moon_cos, 0.65) * 0.12;
            col += moon_hdr_color * ((moon_disc * 6.5 + moon_halo) * night_t);

            // 柔和银河带
            let milky_plane = (dir.x * 0.52 + dir.y * 0.62 - dir.z * 0.58).abs();
            let band = (-(milky_plane * 5.2).powi(2)).exp();
            let band_noise = fbm_3d(dir * 6.5, opts.seed.wrapping_add(409));
            col += Vec3::new(0.045, 0.06, 0.11) * (band * band_noise * night_t * up_pos);

            // 程序化星辰
            let star_cell = (dir * 165.0).floor();
            let star_r = hash31(
                star_cell.x as i32,
                star_cell.y as i32,
                star_cell.z as i32,
                opts.seed.wrapping_add(9001),
            );
            if star_r > 0.9945 {
                let twinkle = ((star_r - 0.9945) / 0.0055).powi(2);
                let tint = if ((star_r * 1000.0) as u32).is_multiple_of(3) {
                    Vec3::new(0.75, 0.88, 1.0)
                } else {
                    Vec3::new(1.0, 0.94, 0.82)
                };
                col += tint * (twinkle * 3.8 * night_t * smoothstep(0.02, 0.25, up_pos));
            }
        }

        // 3D 体积云层 Raymarching（仅上半球且在覆盖率开启时）
        if opts.show_clouds && opts.cloud_coverage > 0.01 && up > 0.015 {
            let h0 = 1.75f32;
            let h1 = 3.15f32;
            // 带微弱曲率抑制，防止贴近地平线处射线过长
            let eff_y = up + 0.035;
            let t0 = h0 / eff_y;
            let t1 = (h1 / eff_y).min(t0 + 14.0);
            let steps = 16usize;
            let dt = (t1 - t0) / steps as f32;

            let primary_dir = if day_t >= 0.15 { sun_dir } else { moon_dir };
            let primary_col = if day_t >= 0.15 {
                sun_hdr_color * (2.6 + twilight_t * 2.2)
            } else {
                moon_hdr_color * (0.45 * night_t)
            };
            let phase_cos = dir.dot(primary_dir).clamp(-1.0, 1.0);
            // 双瓣 Henyey-Greenstein：前向银边 + 背向柔光
            let phase = 0.72 * henyey_greenstein(phase_cos, 0.72)
                + 0.28 * henyey_greenstein(phase_cos, -0.25);

            let cloud_amb_top = (zenith_base * 0.75 + horizon_col * 0.65) * (0.65 + 0.35 * day_t);
            let cloud_amb_bot = (horizon_col * 0.42 + Vec3::new(0.18, 0.11, 0.18) * twilight_t)
                * (0.45 + 0.35 * day_t);

            let mut transmittance = 1.0f32;
            let mut scattered = Vec3::ZERO;
            let cov = opts.cloud_coverage as f32;

            for s in 0..steps {
                if transmittance < 0.02 {
                    break;
                }
                let t = t0 + (s as f32 + 0.5) * dt;
                let pos = dir * t;
                let density = sample_cloud_density(pos, h0, h1, cov, opts.seed, cloud_noise);
                if density > 0.002 {
                    // 朝主光源 4 步短距透射率采样（形成暗底与亮边）
                    let mut light_tau = 0.0f32;
                    let light_step = 0.38f32;
                    for ls in 1..=4 {
                        let lp = pos + primary_dir * (ls as f32 * light_step);
                        if lp.y >= h0 && lp.y <= h1 {
                            light_tau +=
                                sample_cloud_density(lp, h0, h1, cov, opts.seed, cloud_noise)
                                    * light_step;
                        }
                    }
                    let light_trans = (-light_tau * 1.15).exp();
                    let powder = 1.0 - (-density * dt * 2.2).exp();
                    let direct_lit =
                        primary_col * (light_trans * (0.35 + phase * 2.8) * (0.35 + 0.65 * powder));
                    let h_frac = ((pos.y - h0) / (h1 - h0)).clamp(0.0, 1.0);
                    let ambient_lit = cloud_amb_bot * (1.0 - h_frac) + cloud_amb_top * h_frac;

                    let step_trans = (-density * dt * 0.95).exp();
                    let energy = (direct_lit + ambient_lit) * (1.0 - step_trans);
                    scattered += energy * transmittance;
                    transmittance *= step_trans;
                }
            }

            // 远方云层按大气透视自然融进地平线
            let aerial = 1.0 - smoothstep(0.015, 0.24, up);
            let cloud_alpha = (1.0 - transmittance) * (1.0 - aerial * 0.78);
            let cloud_col = scattered / (1.0 - transmittance).max(1e-4);
            let blended_cloud = cloud_col * (1.0 - aerial * 0.55) + horizon_col * (aerial * 0.55);
            col = col * (1.0 - cloud_alpha) + blended_cloud * cloud_alpha;
        }

        // 下半球返回柔和地面反射环境色（避免下方次级反射出现黑洞）
        if up < 0.0 {
            let down_t = (-up).clamp(0.0, 1.0);
            let ground_tint = horizon_col * (0.38 * (1.0 - down_t * 0.65));
            col = horizon_col * (1.0 - smoothstep(0.0, 0.18, down_t))
                + ground_tint * smoothstep(0.0, 0.18, down_t);
        }

        col.max(Vec3::ZERO)
    };

    let pixels = bake_env_pixels(width, height, &evaluate_sky);
    let horizon_color = (evaluate_sky(Vec3::new(1.0, 0.03, 0.0))
        + evaluate_sky(Vec3::new(-1.0, 0.03, 0.0))
        + evaluate_sky(Vec3::new(0.0, 0.03, 1.0))
        + evaluate_sky(Vec3::new(0.0, 0.03, -1.0)))
        * 0.25;

    let mut lights = Vec::with_capacity(2);
    if sun_dir.y > -0.02 && (day_t > 0.03 || twilight_t > 0.03) {
        let horizon_fade = smoothstep(-0.02, 0.08, sun_dir.y);
        let intensity = (2.8 * day_t + 2.1 * twilight_t) * horizon_fade;
        lights.push(DirectionalAreaLight {
            dir: sun_dir,
            irradiance: sun_hdr_color * intensity,
            angular_radius: 0.038, // ~2.2° 产生脚底锐利远处柔和的自然阴影
        });
    }
    if night_t > 0.08 {
        lights.push(DirectionalAreaLight {
            dir: moon_dir,
            irradiance: moon_hdr_color * (0.85 * night_t),
            angular_radius: 0.055,
        });
    }
    if lights.is_empty() {
        lights.push(DirectionalAreaLight {
            dir: Vec3::new(0.4, 0.85, 0.35).normalize(),
            irradiance: Vec3::new(0.35, 0.45, 0.65),
            angular_radius: 0.12,
        });
    }

    HdrEnvMap {
        width,
        height,
        pixels,
        sun_dir,
        horizon_color,
        lights,
    }
}

fn build_studio_softbox_env(width: usize, height: usize, opts: &PathTraceOptions) -> HdrEnvMap {
    let az = opts.sun_azimuth_deg.to_radians() as f32;
    let rot_y = |v: Vec3| -> Vec3 {
        let (s, c) = az.sin_cos();
        Vec3::new(v.x * c + v.z * s, v.y, -v.x * s + v.z * c).normalize()
    };

    // 主柔光箱（右前上方，5600K 暖白）
    let key_dir = rot_y(Vec3::new(0.55, 0.68, 0.48));
    let (key_t, key_b) = build_orthonormal_basis(key_dir);

    // 侧后轮廓条形灯（左后上方，7200K 微冷青白）
    let rim_dir = rot_y(Vec3::new(-0.72, 0.44, -0.53));
    let (rim_t, rim_b) = build_orthonormal_basis(rim_dir);

    // 左侧柔和辅助补光箱
    let fill_dir = rot_y(Vec3::new(-0.76, 0.28, 0.58));
    let (fill_t, fill_b) = build_orthonormal_basis(fill_dir);

    let evaluate_studio = |dir: Vec3| -> Vec3 {
        let up = dir.y.clamp(-1.0, 1.0);
        // 雅致手办摄影棚渐变暗穹顶
        let top_col = Vec3::new(0.065, 0.075, 0.095);
        let mid_col = Vec3::new(0.11, 0.12, 0.145);
        let bot_col = Vec3::new(0.04, 0.042, 0.048);
        let mut col = if up >= 0.0 {
            mid_col * (1.0 - up.powf(0.7)) + top_col * up.powf(0.7)
        } else {
            mid_col * (1.0 - (-up).powf(0.55)) + bot_col * (-up).powf(0.55)
        };

        // 矩形柔光箱投影函数（带柔和羽化边缘）
        let rect_box = |d: Vec3, center: Vec3, t: Vec3, b: Vec3, hw: f32, hh: f32| -> f32 {
            let z = d.dot(center);
            if z <= 0.15 {
                return 0.0;
            }
            let u = (d.dot(t) / z).abs();
            let v = (d.dot(b) / z).abs();
            let wx = 1.0 - smoothstep(hw * 0.72, hw, u);
            let wy = 1.0 - smoothstep(hh * 0.72, hh, v);
            wx * wy
        };

        let key_w = rect_box(dir, key_dir, key_t, key_b, 0.42, 0.32);
        let rim_w = rect_box(dir, rim_dir, rim_t, rim_b, 0.16, 0.62);
        let fill_w = rect_box(dir, fill_dir, fill_t, fill_b, 0.55, 0.40);

        col += Vec3::new(1.0, 0.95, 0.88) * (key_w * 5.8);
        col += Vec3::new(0.72, 0.88, 1.08) * (rim_w * 6.8);
        col += Vec3::new(0.84, 0.90, 1.0) * (fill_w * 1.65);
        col
    };

    let pixels = bake_env_pixels(width, height, &evaluate_studio);
    let lights = vec![
        DirectionalAreaLight {
            dir: key_dir,
            irradiance: Vec3::new(2.25, 2.12, 1.96),
            angular_radius: 0.24,
        },
        DirectionalAreaLight {
            dir: rim_dir,
            irradiance: Vec3::new(1.05, 1.32, 1.68),
            angular_radius: 0.16,
        },
        DirectionalAreaLight {
            dir: fill_dir,
            irradiance: Vec3::new(0.55, 0.60, 0.70),
            angular_radius: 0.34,
        },
    ];

    HdrEnvMap {
        width,
        height,
        pixels,
        sun_dir: key_dir,
        horizon_color: Vec3::new(0.09, 0.10, 0.12),
        lights,
    }
}

fn build_minimal_none_env(width: usize, height: usize, opts: &PathTraceOptions) -> HdrEnvMap {
    let sun_dir = compute_physical_sun_dir(opts.time_hours.max(8.5), opts.sun_azimuth_deg);
    let pixels = vec![[0.035, 0.038, 0.045]; width * height];
    let lights = vec![DirectionalAreaLight {
        dir: Vec3::new(sun_dir.x, sun_dir.y.max(0.45), sun_dir.z).normalize(),
        irradiance: Vec3::new(2.0, 1.98, 1.95),
        angular_radius: 0.18,
    }];
    HdrEnvMap {
        width,
        height,
        pixels,
        sun_dir,
        horizon_color: Vec3::new(0.035, 0.038, 0.045),
        lights,
    }
}

fn bake_env_pixels<F>(width: usize, height: usize, eval: &F) -> Vec<[f32; 3]>
where
    F: Fn(Vec3) -> Vec3 + Sync,
{
    let mut pixels = vec![[0.0f32; 3]; width * height];
    let compute_row = |(y, row): (usize, &mut [[f32; 3]])| {
        let v = (y as f32 + 0.5) / height as f32;
        let theta = v * PI_F32;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for (x, px) in row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) / width as f32;
            let phi = u * TAU_F32;
            let dir = Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin());
            let c = eval(dir);
            *px = [c.x, c.y, c.z];
        }
    };

    #[cfg(not(target_family = "wasm"))]
    pixels
        .par_chunks_exact_mut(width)
        .enumerate()
        .for_each(compute_row);
    #[cfg(target_family = "wasm")]
    pixels
        .chunks_exact_mut(width)
        .enumerate()
        .for_each(compute_row);

    pixels
}

// ============================================================================
// 6. 物理地面材质评估（水镜 / 湿润水洼 / 影棚无影台 / 自然雾地 / 透明阴影）
// ============================================================================

pub(super) struct GroundEval {
    pub(super) albedo: Vec3,
    pub(super) normal: Vec3,
    pub(super) roughness: f32,
    pub(super) f0: Vec3,
    /// 大气透视混合权重 `[0, 1]`（远景融进地平线）。
    pub(super) fog_blend: f32,
    pub(super) fog_color: Vec3,
}

#[inline]
fn hash21(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_597_334_677);
    h = pcg_hash(h);
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
fn value_noise_2d(x: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let n00 = hash21(ix, iz, seed);
    let n10 = hash21(ix + 1, iz, seed);
    let n01 = hash21(ix, iz + 1, seed);
    let n11 = hash21(ix + 1, iz + 1, seed);
    let nx0 = n00 + (n10 - n00) * ux;
    let nx1 = n01 + (n11 - n01) * ux;
    nx0 + (nx1 - nx0) * uz
}

#[inline]
fn fbm_2d(mut x: f32, mut z: f32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.55f32;
    for oct in 0..4u32 {
        sum += amp * value_noise_2d(x, z, seed.wrapping_add(oct * 1319));
        let nx = x * 1.92 - z * 0.74 + 11.7;
        let nz = x * 0.74 + z * 1.92 - 7.3;
        x = nx;
        z = nz;
        amp *= 0.48;
    }
    sum
}

pub(super) fn evaluate_ground_material(
    kind: GroundMaterialKind,
    hit_pos: Vec3,
    extent: f32,
    opts: &PathTraceOptions,
    env: &HdrEnvMap,
) -> GroundEval {
    let inv_ext = 1.0 / extent.max(1.0);
    let px = hit_pos.x * inv_ext;
    let pz = hit_pos.z * inv_ext;
    let radial = (px * px + pz * pz).sqrt();
    let atmo = opts.atmosphere_density as f32;

    match kind {
        GroundMaterialKind::WaterMirror => {
            // 多频柔和微水波：近景幅度极低保留刀锋清晰倒影，中远景增添灵动波光
            let wave_atten = 1.0 / (1.0 + radial * 0.14);
            let near_calm = smoothstep(0.15, 2.2, radial) * 0.55 + 0.45;
            let amp = 0.014 * wave_atten * near_calm;
            let dx = (px * 7.5 + pz * 2.1).cos() * 0.45
                + (px * 15.2 - pz * 9.8).cos() * 0.30
                + (px * 27.0 + pz * 19.0).sin() * 0.15
                + (value_noise_2d(px * 6.0 + 0.05, pz * 6.0, opts.seed)
                    - value_noise_2d(px * 6.0 - 0.05, pz * 6.0, opts.seed))
                    * 1.4;
            let dz = (pz * 8.3 - px * 2.9).cos() * 0.45
                + (pz * 14.1 + px * 11.2).sin() * 0.30
                + (pz * 25.0 - px * 17.5).cos() * 0.15
                + (value_noise_2d(px * 6.0, pz * 6.0 + 0.05, opts.seed)
                    - value_noise_2d(px * 6.0, pz * 6.0 - 0.05, opts.seed))
                    * 1.4;
            let normal = Vec3::new(-dx * amp, 1.0, -dz * amp).normalize();
            let fog_blend = (1.0 - (-radial * (0.015 + atmo * 0.055)).exp()).clamp(0.0, 0.96);
            GroundEval {
                albedo: Vec3::new(0.016, 0.032, 0.048),
                normal,
                roughness: 0.025,
                f0: Vec3::splat(0.02),
                fog_blend,
                fog_color: env.horizon_color,
            }
        }
        GroundMaterialKind::WetReflective => {
            let puddle_n = fbm_2d(px * 1.15, pz * 1.15, opts.seed.wrapping_add(313));
            let puddle = smoothstep(0.45, 0.62, puddle_n);
            let micro = fbm_2d(px * 8.5, pz * 8.5, opts.seed.wrapping_add(773));
            let eps = 0.04;
            let gx = fbm_2d((px + eps) * 8.5, pz * 8.5, opts.seed.wrapping_add(773)) - micro;
            let gz = fbm_2d(px * 8.5, (pz + eps) * 8.5, opts.seed.wrapping_add(773)) - micro;
            let bump_amp = (1.0 - puddle) * 0.28 + puddle * 0.015;
            let normal = Vec3::new(-gx * bump_amp, 1.0, -gz * bump_amp).normalize();
            let slate_base = Vec3::new(0.068, 0.072, 0.082) * (0.82 + 0.35 * micro);
            let wet_dark = slate_base * (1.0 - puddle * 0.52);
            let fog_blend = (1.0 - (-radial * (0.022 + atmo * 0.068)).exp()).clamp(0.0, 0.98);
            GroundEval {
                albedo: wet_dark,
                normal,
                roughness: 0.28 * (1.0 - puddle) + 0.03 * puddle,
                f0: Vec3::splat(0.035 + 0.01 * puddle),
                fog_blend,
                fog_color: env.horizon_color,
            }
        }
        GroundMaterialKind::StudioFloor => {
            let base = if opts.sky_mode == SkyEnvironmentKind::StudioSoftbox {
                Vec3::new(0.055, 0.060, 0.070)
            } else {
                Vec3::new(0.13, 0.135, 0.145)
            };
            // 径向柔焦渐变无缝融入影棚背景
            let fog_blend = smoothstep(2.2, 16.0, radial);
            GroundEval {
                albedo: base,
                normal: Vec3::Y,
                roughness: 0.14,
                f0: Vec3::splat(0.04),
                fog_blend,
                fog_color: env.horizon_color,
            }
        }
        GroundMaterialKind::MatteGround => {
            let grain = fbm_2d(px * 3.2, pz * 3.2, opts.seed.wrapping_add(557));
            let base = Vec3::new(0.21, 0.23, 0.20) * (0.86 + 0.26 * grain);
            let fog_blend = (1.0 - (-radial * (0.035 + atmo * 0.085)).exp()).clamp(0.0, 0.99);
            GroundEval {
                albedo: base,
                normal: Vec3::Y,
                roughness: 0.85,
                f0: Vec3::splat(0.025),
                fog_blend,
                fog_color: env.horizon_color,
            }
        }
        GroundMaterialKind::TransparentShadowCatcher => GroundEval {
            albedo: Vec3::splat(0.92),
            normal: Vec3::Y,
            roughness: 0.9,
            f0: Vec3::splat(0.02),
            fog_blend: 0.0,
            fog_color: Vec3::ZERO,
        },
    }
}

