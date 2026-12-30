use glam::{DMat4, DVec3, Vec3};
use std::f32::consts::PI as PI_F32;

use super::bvh::{BvhTree, OwnedTexture, SurfaceHit};
use super::environment::{GroundEval, HdrEnvMap, evaluate_ground_material};
use super::math::{
    RngState, clamp_radiance, fresnel_schlick, fresnel_schlick_scalar, ggx_d, luminance,
    sample_concentric_disk, sample_cone_direction, sample_cosine_hemisphere,
    sample_ggx_half_vector, smith_g_ggx, smoothstep,
};
use super::{
    GroundMaterialKind, INDIRECT_RADIANCE_CLAMP, PathTraceOptions, SURFACE_TAG_GROUND,
    SURFACE_TAG_MODEL, SURFACE_TAG_SKY,
};

// ============================================================================
// 7. 物理薄透镜相机与蒙特卡洛路径追踪核心
// ============================================================================

#[derive(Clone, Copy)]
pub(crate) struct ViewCamera {
    pub(crate) ox: u32,
    pub(crate) oy: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) cam_origin: Vec3,
    pub(crate) right: Vec3,
    pub(crate) up: Vec3,
    pub(crate) forward: Vec3,
    pub(crate) effective_focal_px: f32,
    pub(crate) focus_distance: f32,
    pub(crate) lens_radius: f32,
}

impl ViewCamera {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        ox: u32,
        oy: u32,
        width: u32,
        height: u32,
        extent: f64,
        fill_ratio: f64,
        yaw: f64,
        pitch: f64,
        zoom: f64,
        fov_deg: f64,
        dof_aperture: f64,
    ) -> Self {
        let min_dim = width.min(height) as f64;
        let half_tan = (fov_deg.to_radians() * 0.5).tan().max(1e-4);
        // 安全相机距离（确保任意 zoom 均不穿模且透视纵深随 fov_deg 真实变化）
        let camera_distance = (extent / (2.0 * half_tan * fill_ratio)).max(extent * 1.15);
        let effective_focal_px = (min_dim * fill_ratio * zoom * camera_distance) / extent;

        // 与 bedrock_renderer.rs 完全一致的旋转约定：
        // p_view = rot * p_world + (0, 0, camera_distance)，相机在视图原点看向 +Z
        let rot = DMat4::from_rotation_x(pitch) * DMat4::from_rotation_y(yaw);
        let inv_rot = rot.transpose();

        let cam_origin = inv_rot
            .transform_vector3(DVec3::new(0.0, 0.0, -camera_distance))
            .as_vec3();
        let right = inv_rot.transform_vector3(DVec3::X).normalize().as_vec3();
        let up = inv_rot.transform_vector3(DVec3::Y).normalize().as_vec3();
        let forward = inv_rot.transform_vector3(DVec3::Z).normalize().as_vec3();

        // 镜头孔径半径与角色尺度成正比，柔和虚化远景但不糊焦平面主体
        let lens_radius = (dof_aperture * 0.022 * extent) as f32;

        Self {
            ox,
            oy,
            width,
            height,
            cam_origin,
            right,
            up,
            forward,
            effective_focal_px: effective_focal_px as f32,
            focus_distance: camera_distance as f32,
            lens_radius,
        }
    }

    #[inline]
    pub(super) fn generate_ray(&self, lx: f32, ly: f32, rng: &mut RngState) -> (Vec3, Vec3) {
        let cx = self.width as f32 * 0.5;
        let cy = self.height as f32 * 0.5;
        let ndc_x = (lx - cx) / self.effective_focal_px;
        let ndc_y = (cy - ly) / self.effective_focal_px;

        let pinhole_dir = (self.right * ndc_x + self.up * ndc_y + self.forward).normalize_or_zero();

        if self.lens_radius <= 1e-6 {
            return (self.cam_origin, pinhole_dir);
        }

        // 薄透镜圆盘采样，焦平面锁定在角色几何中心（沿前向距离 focus_distance）
        let disk = sample_concentric_disk(rng.next_f32(), rng.next_f32()) * self.lens_radius;
        let focus_t = self.focus_distance / pinhole_dir.dot(self.forward).max(0.2);
        let focus_point = self.cam_origin + pinhole_dir * focus_t;
        let origin = self.cam_origin + self.right * disk.x + self.up * disk.y;
        let dir = (focus_point - origin).normalize_or_zero();
        (origin, dir)
    }
}

pub(super) struct SampleOutput {
    pub(super) diffuse_irrad: Vec3,
    pub(super) specular: Vec3,
    pub(super) albedo: Vec3,
    pub(super) normal: Vec3,
    pub(super) depth: f32,
    pub(super) alpha: f32,
    pub(super) shadow_catch: f32,
    pub(super) tag: u8,
}

/// 评估主表面（角色）的 NEE 直接光，并拆分为「未乘 albedo 的漫射光照」与「镜面+清漆能量」。
#[allow(clippy::too_many_arguments)]
fn eval_model_nee(
    hit: &SurfaceHit,
    wo: Vec3,
    roughness: f32,
    metallic: f32,
    clearcoat: f32,
    bvh: &BvhTree,
    texture: Option<&OwnedTexture>,
    env: &HdrEnvMap,
    ray_eps: f32,
    rng: &mut RngState,
) -> (Vec3, Vec3) {
    let n = hit.shading_normal;
    let ndotv = n.dot(wo).max(1e-4);
    let alpha = (roughness * roughness).max(0.0025);
    let coat_alpha = 0.08 * 0.08;
    let f0 = hit.albedo * metallic + Vec3::splat(0.04) * (1.0 - metallic);

    let mut diff_irrad = Vec3::ZERO;
    let mut spec_rad = Vec3::ZERO;
    let shadow_origin = hit.position + hit.geo_normal * ray_eps;

    for light in &env.lights {
        let wi = sample_cone_direction(
            light.dir,
            light.angular_radius,
            rng.next_f32(),
            rng.next_f32(),
        );
        let ndotl = n.dot(wi);
        if ndotl <= 1e-4 || hit.geo_normal.dot(wi) <= 0.0 {
            continue;
        }
        if bvh.occluded(shadow_origin, wi, ray_eps, 1e6, texture) {
            continue;
        }

        let h = (wo + wi).normalize_or_zero();
        let ndoth = n.dot(h).max(0.0);
        let vdoth = wo.dot(h).max(0.0);

        let f = fresnel_schlick(vdoth, f0);
        let d = ggx_d(ndoth, alpha);
        let g = smith_g_ggx(ndotv, ndotl, alpha);
        let spec_brdf = f * (d * g / (4.0 * ndotv * ndotl).max(1e-5));

        let mut coat_spec = Vec3::ZERO;
        let mut coat_attenuation = 1.0f32;
        if clearcoat > 0.001 {
            let fc = fresnel_schlick_scalar(vdoth, 0.04) * clearcoat;
            let dc = ggx_d(ndoth, coat_alpha);
            let gc = smith_g_ggx(ndotv, ndotl, coat_alpha);
            coat_spec = Vec3::splat(fc * dc * gc / (4.0 * ndotv * ndotl).max(1e-5));
            coat_attenuation = 1.0 - fc * 0.5;
        }

        let kd = (Vec3::ONE - f) * (1.0 - metallic) * coat_attenuation;
        let li = light.irradiance * ndotl;
        diff_irrad += kd * (li * (1.0 / PI_F32));
        spec_rad += (spec_brdf * coat_attenuation + coat_spec) * li;
    }

    (diff_irrad, spec_rad)
}

/// 评估物理地面上的 NEE 直接光（返回漫射 + 镜面能量）。
#[allow(clippy::too_many_arguments)]
fn eval_ground_nee(
    hit_pos: Vec3,
    g: &GroundEval,
    wo: Vec3,
    bvh: &BvhTree,
    texture: Option<&OwnedTexture>,
    env: &HdrEnvMap,
    ray_eps: f32,
    rng: &mut RngState,
) -> (Vec3, Vec3) {
    let n = g.normal;
    let ndotv = n.dot(wo).max(1e-4);
    let alpha = (g.roughness * g.roughness).max(0.0006);
    let shadow_origin = hit_pos + Vec3::Y * ray_eps;

    let mut diff_rad = Vec3::ZERO;
    let mut spec_rad = Vec3::ZERO;

    for light in &env.lights {
        let wi = sample_cone_direction(
            light.dir,
            light.angular_radius,
            rng.next_f32(),
            rng.next_f32(),
        );
        let ndotl = n.dot(wi);
        if ndotl <= 1e-4 || wi.y <= 0.0 {
            continue;
        }
        if bvh.occluded(shadow_origin, wi, ray_eps, 1e6, texture) {
            continue;
        }

        let h = (wo + wi).normalize_or_zero();
        let ndoth = n.dot(h).max(0.0);
        let vdoth = wo.dot(h).max(0.0);
        let f = fresnel_schlick(vdoth, g.f0);
        let d = ggx_d(ndoth, alpha);
        let g_term = smith_g_ggx(ndotv, ndotl, alpha);
        let spec_brdf = f * (d * g_term / (4.0 * ndotv * ndotl).max(1e-5));
        let kd = Vec3::ONE - f;
        let li = light.irradiance * ndotl;
        diff_rad += g.albedo * kd * (li * (1.0 / PI_F32));
        spec_rad += clamp_radiance(spec_brdf * li, 18.0);
    }

    (diff_rad, spec_rad)
}

/// 追踪次级反弹路径（bounce >= 1），返回沿该次级射线入射的线性辐射度。
#[allow(clippy::too_many_arguments)]
fn trace_indirect_radiance(
    mut ray_origin: Vec3,
    mut ray_dir: Vec3,
    bvh: &BvhTree,
    texture: Option<&OwnedTexture>,
    env: &HdrEnvMap,
    opts: &PathTraceOptions,
    ground_y: f32,
    extent: f32,
    bevel_width: f32,
    ray_eps: f32,
    rng: &mut RngState,
) -> Vec3 {
    let roughness = opts.surface_roughness as f32;
    let metallic = opts.surface_metallic as f32;
    let clearcoat = opts.surface_clearcoat as f32;
    let edge_bevel = opts.edge_bevel as f32;

    let mut throughput = Vec3::ONE;
    let mut radiance = Vec3::ZERO;
    let remaining_bounces = opts.max_bounces.saturating_sub(1).max(1);

    for bounce in 0..remaining_bounces {
        // 求交：模型 BVH 与物理地面
        let model_hit = bvh.intersect(
            ray_origin,
            ray_dir,
            ray_eps,
            1e6,
            texture,
            bevel_width,
            edge_bevel,
        );
        let max_t = model_hit.map(|h| h.t).unwrap_or(1e6);

        let ground_t = if opts.show_ground
            && opts.ground_material != GroundMaterialKind::TransparentShadowCatcher
            && ray_dir.y < -1e-5
        {
            let t = (ground_y - ray_origin.y) / ray_dir.y;
            if t > ray_eps && t < max_t {
                Some(t)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(gt) = ground_t {
            let hit_pos = ray_origin + ray_dir * gt;
            let g = evaluate_ground_material(opts.ground_material, hit_pos, extent, opts, env);
            let wo = -ray_dir;
            let (gd, gs) = eval_ground_nee(hit_pos, &g, wo, bvh, texture, env, ray_eps, rng);
            let direct = (gd + gs) * (1.0 - g.fog_blend) + g.fog_color * g.fog_blend;
            radiance += throughput * clamp_radiance(direct, INDIRECT_RADIANCE_CLAMP);

            // 地面反弹继续向上采天光或反射模型
            if bounce + 1 >= remaining_bounces {
                break;
            }
            let f_avg = fresnel_schlick(g.normal.dot(wo).max(0.0), g.f0);
            let p_spec = f_avg.max_element().clamp(0.1, 0.92);
            if rng.next_f32() < p_spec {
                let alpha = (g.roughness * g.roughness).max(0.0006);
                let h = sample_ggx_half_vector(g.normal, alpha, rng.next_f32(), rng.next_f32());
                let wi = reflect(-wo, h);
                if wi.y <= 0.001 {
                    break;
                }
                let vdoth = wo.dot(h).max(1e-4);
                let f = fresnel_schlick(vdoth, g.f0);
                throughput *= (f / p_spec) * (1.0 - g.fog_blend);
                ray_origin = hit_pos + Vec3::Y * ray_eps;
                ray_dir = wi;
            } else {
                let wi = sample_cosine_hemisphere(g.normal, rng.next_f32(), rng.next_f32());
                throughput *=
                    (g.albedo * (Vec3::ONE - f_avg) / (1.0 - p_spec)) * (1.0 - g.fog_blend);
                ray_origin = hit_pos + Vec3::Y * ray_eps;
                ray_dir = wi;
            }
        } else if let Some(hit) = model_hit {
            let wo = -ray_dir;
            let (diff_irrad, spec_rad) = eval_model_nee(
                &hit, wo, roughness, metallic, clearcoat, bvh, texture, env, ray_eps, rng,
            );
            let direct = diff_irrad * hit.albedo + spec_rad;
            radiance += throughput * clamp_radiance(direct, INDIRECT_RADIANCE_CLAMP);

            if bounce + 1 >= remaining_bounces {
                break;
            }
            // 俄罗斯轮盘
            let max_tp = throughput.max_element();
            if max_tp < 0.02 {
                break;
            }
            let rr = max_tp.clamp(0.15, 0.95);
            if bounce >= 1 {
                if rng.next_f32() > rr {
                    break;
                }
                throughput /= rr;
            }

            let n = hit.shading_normal;
            let f0 = hit.albedo * metallic + Vec3::splat(0.04) * (1.0 - metallic);
            let f_est = fresnel_schlick(n.dot(wo).max(0.0), f0);
            let p_spec = (f_est.max_element() + clearcoat * 0.25).clamp(0.1, 0.9);
            if rng.next_f32() < p_spec {
                let alpha = (roughness * roughness).max(0.0025);
                let h = sample_ggx_half_vector(n, alpha, rng.next_f32(), rng.next_f32());
                let mut wi = reflect(-wo, h);
                if wi.dot(hit.geo_normal) <= 0.002 {
                    wi =
                        (wi - hit.geo_normal * (wi.dot(hit.geo_normal) - 0.02)).normalize_or_zero();
                }
                let vdoth = wo.dot(h).max(1e-4);
                let f = fresnel_schlick(vdoth, f0);
                throughput *= f / p_spec;
                ray_origin = hit.position + hit.geo_normal * ray_eps;
                ray_dir = wi;
            } else {
                let wi = sample_cosine_hemisphere(n, rng.next_f32(), rng.next_f32());
                if wi.dot(hit.geo_normal) <= 0.001 {
                    break;
                }
                throughput *= hit.albedo * (1.0 - metallic) * (Vec3::ONE - f_est) / (1.0 - p_spec);
                ray_origin = hit.position + hit.geo_normal * ray_eps;
                ray_dir = wi;
            }
        } else {
            // 命中 HDR 天空/影棚环境贴图
            let env_rad = env.sample_dir(ray_dir);
            radiance += throughput * clamp_radiance(env_rad, INDIRECT_RADIANCE_CLAMP * 2.5);
            break;
        }
    }

    radiance
}

#[inline]
fn reflect(i: Vec3, n: Vec3) -> Vec3 {
    i - 2.0 * i.dot(n) * n
}

/// 追踪单条主光线并按 Albedo Demodulation 拆解为漫射辐照度、镜面辐射度与精确像素反照率。
#[allow(clippy::too_many_arguments)]
pub(super) fn trace_primary_sample(
    ray_origin: Vec3,
    ray_dir: Vec3,
    bvh: &BvhTree,
    texture: Option<&OwnedTexture>,
    env: &HdrEnvMap,
    opts: &PathTraceOptions,
    ground_y: f32,
    extent: f32,
    bevel_width: f32,
    ray_eps: f32,
    rng: &mut RngState,
) -> SampleOutput {
    let roughness = opts.surface_roughness as f32;
    let metallic = opts.surface_metallic as f32;
    let clearcoat = opts.surface_clearcoat as f32;
    let edge_bevel = opts.edge_bevel as f32;

    let model_hit = bvh.intersect(
        ray_origin,
        ray_dir,
        ray_eps,
        1e6,
        texture,
        bevel_width,
        edge_bevel,
    );
    let max_t = model_hit.map(|h| h.t).unwrap_or(1e6);

    let ground_t = if opts.show_ground && ray_dir.y < -1e-5 {
        let t = (ground_y - ray_origin.y) / ray_dir.y;
        if t > ray_eps && t < max_t {
            Some(t)
        } else {
            None
        }
    } else {
        None
    };

    // Case A: 命中地面
    if let Some(gt) = ground_t {
        let hit_pos = ray_origin + ray_dir * gt;

        // 透明阴影接收面：统计直接光遮挡 + 上半球 AO，写入 shadow_catch 通道
        if opts.ground_material == GroundMaterialKind::TransparentShadowCatcher
            && opts.transparent_background
        {
            let shadow_origin = hit_pos + Vec3::Y * ray_eps;
            let mut direct_occ = 0.0f32;
            let mut weight_sum = 0.0f32;
            for light in &env.lights {
                let w = luminance(light.irradiance).max(0.1);
                let wi = sample_cone_direction(
                    light.dir,
                    light.angular_radius.max(0.05),
                    rng.next_f32(),
                    rng.next_f32(),
                );
                if wi.y > 0.0 && bvh.occluded(shadow_origin, wi, ray_eps, extent * 16.0, texture) {
                    direct_occ += w;
                }
                weight_sum += w;
            }
            let direct_ratio = if weight_sum > 0.0 {
                direct_occ / weight_sum
            } else {
                0.0
            };

            let ao_dir = sample_cosine_hemisphere(Vec3::Y, rng.next_f32(), rng.next_f32());
            let ao_occ = if bvh.occluded(shadow_origin, ao_dir, ray_eps, extent * 1.15, texture) {
                1.0f32
            } else {
                0.0f32
            };

            let radial = ((hit_pos.x * hit_pos.x + hit_pos.z * hit_pos.z).sqrt()) / extent.max(1.0);
            let dist_fade = 1.0 - smoothstep(2.4, 5.5, radial);
            let shadow_alpha = ((direct_ratio * 0.56 + ao_occ * 0.30) * dist_fade).clamp(0.0, 0.85);

            return SampleOutput {
                diffuse_irrad: Vec3::ZERO,
                specular: Vec3::ZERO,
                albedo: Vec3::ONE,
                normal: Vec3::Y,
                depth: gt,
                alpha: 0.0,
                shadow_catch: shadow_alpha,
                tag: SURFACE_TAG_GROUND,
            };
        }

        let g = evaluate_ground_material(opts.ground_material, hit_pos, extent, opts, env);
        let wo = -ray_dir;
        let (mut diff_rad, mut spec_rad) =
            eval_ground_nee(hit_pos, &g, wo, bvh, texture, env, ray_eps, rng);

        // 地面间接反射（倒影！）+ 漫反射环境光
        let f_view = fresnel_schlick(g.normal.dot(wo).max(0.0), g.f0);
        let spec_prob = if opts.ground_material == GroundMaterialKind::WaterMirror {
            // 水镜优先保证高质量镜面反射（同时仍保留水体漫射基色）
            f_view.max_element().clamp(0.45, 0.96)
        } else {
            f_view.max_element().clamp(0.15, 0.90)
        };

        if rng.next_f32() < spec_prob {
            let alpha = (g.roughness * g.roughness).max(0.0005);
            let h = sample_ggx_half_vector(g.normal, alpha, rng.next_f32(), rng.next_f32());
            let mut wi = reflect(-wo, h);
            if wi.y <= 0.002 {
                wi = Vec3::new(wi.x, 0.02, wi.z).normalize_or_zero();
            }
            let vdoth = wo.dot(h).max(1e-4);
            let f = fresnel_schlick(vdoth, g.f0);
            let refl_rad = trace_indirect_radiance(
                hit_pos + Vec3::Y * ray_eps,
                wi,
                bvh,
                texture,
                env,
                opts,
                ground_y,
                extent,
                bevel_width,
                ray_eps,
                rng,
            );
            // 菲涅尔能量加权（水镜在较陡俯视角度也保留柔和自然倒影可见度）
            let f_boost = if opts.ground_material == GroundMaterialKind::WaterMirror {
                f.max(Vec3::splat(0.12))
            } else {
                f
            };
            spec_rad += (refl_rad * f_boost) / spec_prob;
        } else {
            let wi = sample_cosine_hemisphere(g.normal, rng.next_f32(), rng.next_f32());
            let bounce_rad = trace_indirect_radiance(
                hit_pos + Vec3::Y * ray_eps,
                wi,
                bvh,
                texture,
                env,
                opts,
                ground_y,
                extent,
                bevel_width,
                ray_eps,
                rng,
            );
            diff_rad += (g.albedo * (Vec3::ONE - f_view) * bounce_rad) / (1.0 - spec_prob);
        }

        // 大气透视融于地平线（无生硬地平线边缘）
        let keep = 1.0 - g.fog_blend;
        diff_rad = diff_rad * keep + g.fog_color * g.fog_blend;
        spec_rad *= keep;

        return SampleOutput {
            diffuse_irrad: diff_rad,
            specular: spec_rad,
            albedo: Vec3::ONE,
            normal: g.normal,
            depth: gt,
            alpha: 1.0,
            shadow_catch: 0.0,
            tag: SURFACE_TAG_GROUND,
        };
    }

    // Case B: 命中角色模型
    if let Some(hit) = model_hit {
        let wo = -ray_dir;
        let (mut diff_irrad, mut spec_rad) = eval_model_nee(
            &hit, wo, roughness, metallic, clearcoat, bvh, texture, env, ray_eps, rng,
        );

        let n = hit.shading_normal;
        let f0 = hit.albedo * metallic + Vec3::splat(0.04) * (1.0 - metallic);
        let ndotv = n.dot(wo).max(1e-4);
        let f_view = fresnel_schlick(ndotv, f0);
        let coat_f = fresnel_schlick_scalar(ndotv, 0.04) * clearcoat;

        let p_coat = (coat_f * 0.85).clamp(0.0, 0.35);
        let p_spec = (f_view.max_element() * (0.45 + 0.55 * metallic)).clamp(0.08, 0.85 - p_coat);
        let p_diff = (1.0 - p_coat - p_spec).max(0.05);
        let r = rng.next_f32();

        if r < p_coat && clearcoat > 0.001 {
            // 清漆层光泽反射
            let coat_alpha = 0.08 * 0.08;
            let h = sample_ggx_half_vector(n, coat_alpha, rng.next_f32(), rng.next_f32());
            let mut wi = reflect(-wo, h);
            if wi.dot(hit.geo_normal) <= 0.002 {
                wi = (wi - hit.geo_normal * (wi.dot(hit.geo_normal) - 0.02)).normalize_or_zero();
            }
            let li = trace_indirect_radiance(
                hit.position + hit.geo_normal * ray_eps,
                wi,
                bvh,
                texture,
                env,
                opts,
                ground_y,
                extent,
                bevel_width,
                ray_eps,
                rng,
            );
            let fc = fresnel_schlick_scalar(wo.dot(h).max(0.0), 0.04) * clearcoat;
            spec_rad += clamp_radiance(li * (fc / p_coat), INDIRECT_RADIANCE_CLAMP * 1.5);
        } else if r < p_coat + p_spec {
            // 基底 GGX 镜面反射
            let alpha = (roughness * roughness).max(0.0025);
            let h = sample_ggx_half_vector(n, alpha, rng.next_f32(), rng.next_f32());
            let mut wi = reflect(-wo, h);
            if wi.dot(hit.geo_normal) <= 0.002 {
                wi = (wi - hit.geo_normal * (wi.dot(hit.geo_normal) - 0.02)).normalize_or_zero();
            }
            let li = trace_indirect_radiance(
                hit.position + hit.geo_normal * ray_eps,
                wi,
                bvh,
                texture,
                env,
                opts,
                ground_y,
                extent,
                bevel_width,
                ray_eps,
                rng,
            );
            let f = fresnel_schlick(wo.dot(h).max(0.0), f0);
            let coat_atten = 1.0 - coat_f * 0.5;
            spec_rad += clamp_radiance(
                li * f * (coat_atten / p_spec),
                INDIRECT_RADIANCE_CLAMP * 1.5,
            );
        } else {
            // 漫射间接反弹（注意：不乘 hit.albedo，以纯净 irradiance 存入供保边降噪！）
            let wi = sample_cosine_hemisphere(n, rng.next_f32(), rng.next_f32());
            if wi.dot(hit.geo_normal) > 0.001 {
                let li = trace_indirect_radiance(
                    hit.position + hit.geo_normal * ray_eps,
                    wi,
                    bvh,
                    texture,
                    env,
                    opts,
                    ground_y,
                    extent,
                    bevel_width,
                    ray_eps,
                    rng,
                );
                let coat_atten = 1.0 - coat_f * 0.5;
                let kd = (Vec3::ONE - f_view) * (1.0 - metallic) * coat_atten;
                diff_irrad += clamp_radiance(li * kd / p_diff, INDIRECT_RADIANCE_CLAMP);
            }
        }

        return SampleOutput {
            diffuse_irrad: diff_irrad,
            specular: spec_rad,
            albedo: hit.albedo,
            normal: hit.geo_normal, // 用几何法线作降噪守卫，确保方块 90° 棱角绝不渗色
            depth: hit.t,
            alpha: 1.0,
            shadow_catch: 0.0,
            tag: SURFACE_TAG_MODEL,
        };
    }

    // Case C: 命中背景天空
    if opts.transparent_background {
        SampleOutput {
            diffuse_irrad: Vec3::ZERO,
            specular: Vec3::ZERO,
            albedo: Vec3::ONE,
            normal: -ray_dir,
            depth: 1e5,
            alpha: 0.0,
            shadow_catch: 0.0,
            tag: SURFACE_TAG_SKY,
        }
    } else {
        SampleOutput {
            diffuse_irrad: Vec3::ZERO,
            specular: env.sample_dir(ray_dir),
            albedo: Vec3::ONE,
            normal: -ray_dir,
            depth: 1e5,
            alpha: 1.0,
            shadow_catch: 0.0,
            tag: SURFACE_TAG_SKY,
        }
    }
}

