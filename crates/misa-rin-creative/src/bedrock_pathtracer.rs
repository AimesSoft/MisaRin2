//! Minecraft Bedrock 纯 Rust 蒙特卡洛渐进式路径追踪引擎（Cycles 物理级离线烘焙）。
//!
//! 核心特性：
//! - 紧凑扁平 SAH BVH + 严格最近邻纹理采样 + 外层透明像素 Alpha 穿透；
//! - 程序化方块外棱边微倒角法线（Edge Bevel），避开内部对角线并严格区分几何/着色法线；
//! - 预烘焙 512×256 HDR 物理大气天空（Nishita 双散射 + 3D Raymarched 体积云 + 星辰月夜）与专业影棚柔光箱 HDRI（线程安全缓存）；
//! - 5 种物理地面材质（水镜、湿润水洼、影棚无影台、自然雾地、透明阴影接收面）；
//! - 真实透视薄透镜景深相机 + Next Event Estimation (NEE) + GGX/Clearcoat/Diffuse 多反弹路径追踪；
//! - Albedo Demodulation + 3 轮 A-Trous 联合双边保边降噪（MC 皮肤像素块 100% 刀锋锐利）；
//! - 可分离高斯 HDR Bloom + ACES Filmic 色调映射 + 渐进式 `ProgressiveBakeSession`（支持毫秒级取消）。

use crate::bedrock_model::{BedrockAnimation, BedrockMesh, BedrockModelMesh};
use crate::bedrock_renderer::{
    BakeRenderOptions, BedrockRenderError, CAMERA_ZOOM_MAX, CAMERA_ZOOM_MIN, CloudNoiseTexture,
    GRID_VIEW_FILL_RATIO, RenderViewMode, SINGLE_VIEW_FILL_RATIO, TextureView, color_luts,
    compute_camera_framing, resolve_frame_mesh, validate_render_dimensions,
};
use crate::gpu_pathtracer::{
    GpuPathTraceScenePacket, GpuPathTracerContext, gpu_safe_batch_spp, try_with_shared_gpu_context,
};
use glam::{DMat4, DVec3, Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::f32::consts::{PI as PI_F32, TAU as TAU_F32};
use std::f64::consts::{FRAC_PI_2, PI};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const ENV_MAP_WIDTH: usize = 512;
const ENV_MAP_HEIGHT: usize = 256;
const INDIRECT_RADIANCE_CLAMP: f32 = 6.0;
const ALPHA_CUTOUT_THRESHOLD: u8 = 128;
const SURFACE_TAG_SKY: u8 = 0;
const SURFACE_TAG_MODEL: u8 = 1;
const SURFACE_TAG_GROUND: u8 = 2;

// ============================================================================
// 1. 公开配置与预设
// ============================================================================

/// 物理地面材质类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum GroundMaterialKind {
    /// 晨曦水镜：深邃蓝灰水体 + 多频微水波法线 + 真实 GGX 菲涅尔镜面反射。
    #[default]
    WaterMirror,
    /// 雨后湿润地面：深石板凹凸表面 + 程序化镜面水洼。
    WetReflective,
    /// 手办影棚无影台：深炭灰清漆柔反射 + 径向柔焦渐变。
    StudioFloor,
    /// 自然柔雾地面：哑光微纹理地形 + 指数大气透视雾融入地平线。
    MatteGround,
    /// 透明阴影接收面：仅将真实软阴影与脚底 AO 写入 Alpha 通道。
    TransparentShadowCatcher,
}

/// 天空与环境照明模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SkyEnvironmentKind {
    /// 物理大气天空（Nishita 瑞利/米氏双散射 + 太阳/月亮 + 3D 体积云）。
    #[default]
    PhysicalSky,
    /// 专业手办摄影棚 HDRI（暖白主柔光箱 + 冷青轮廓条形灯 + 辅助补光箱）。
    StudioSoftbox,
    /// 极简暗景微环境光。
    None,
}

/// 路径追踪渲染配置参数。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathTraceOptions {
    pub width: u32,
    pub height: u32,
    pub view_mode: RenderViewMode,
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    /// 垂直/主视野角（度），默认 `38.0`，范围 `18.0..=75.0`。
    pub fov_deg: f64,
    /// 薄透镜景深光圈强度 `0.0..=1.0`，默认 `0.12`，自动对焦角色几何中心。
    pub dof_aperture: f64,
    pub sky_mode: SkyEnvironmentKind,
    /// 24 小时制时间 `0.0..=24.0`，默认 `6.6`（晨曦黄金时刻）。
    pub time_hours: f64,
    /// 太阳/主灯方位角（度）`-180.0..=180.0`，默认 `38.0`。
    pub sun_azimuth_deg: f64,
    pub show_clouds: bool,
    /// 体积云覆盖率 `0.0..=1.0`，默认 `0.45`。
    pub cloud_coverage: f64,
    /// 大气散射与地平线空气透视密度 `0.0..=1.0`，默认 `0.45`。
    pub atmosphere_density: f64,
    pub ground_material: GroundMaterialKind,
    pub show_ground: bool,
    pub transparent_background: bool,
    /// 角色表面粗糙度 `0.05..=1.0`，默认 `0.42`。
    pub surface_roughness: f64,
    /// 手办清漆涂层强度 `0.0..=1.0`，默认 `0.25`。
    pub surface_clearcoat: f64,
    /// 金属度 `0.0..=1.0`，默认 `0.0`。
    pub surface_metallic: f64,
    /// MC 方块外棱边微倒角高光强度 `0.0..=1.0`，默认 `0.65`。
    pub edge_bevel: f64,
    /// HDR 溢光强度 `0.0..=1.0`，默认 `0.35`。
    pub bloom_strength: f64,
    /// 曝光/亮度倍率，默认 `1.0`。
    pub brightness: f64,
    /// 对比度倍率，默认 `1.0`。
    pub contrast: f64,
    /// 离线一次性导出默认采样数 `64`。
    pub samples: u32,
    /// 最大光线反弹次数，默认 `3`。
    pub max_bounces: u32,
    /// 是否启用 Albedo Demodulation 保边降噪，默认 `true`。
    pub denoise: bool,
    pub seed: u32,
}

impl Default for PathTraceOptions {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            view_mode: RenderViewMode::Single,
            yaw: 0.55,
            pitch: -0.18,
            zoom: 1.0,
            fov_deg: 38.0,
            dof_aperture: 0.12,
            sky_mode: SkyEnvironmentKind::PhysicalSky,
            time_hours: 6.6,
            sun_azimuth_deg: 38.0,
            show_clouds: true,
            cloud_coverage: 0.45,
            atmosphere_density: 0.45,
            ground_material: GroundMaterialKind::WaterMirror,
            show_ground: true,
            transparent_background: false,
            surface_roughness: 0.42,
            surface_clearcoat: 0.25,
            surface_metallic: 0.0,
            edge_bevel: 0.65,
            bloom_strength: 0.35,
            brightness: 1.0,
            contrast: 1.0,
            samples: 64,
            max_bounces: 3,
            denoise: true,
            seed: 1337,
        }
    }
}

impl PathTraceOptions {
    /// 从既有 `BakeRenderOptions` 无缝映射到路径追踪配置（用于 `BakeRendererPreset::Cycles` 路由）。
    pub fn from_bake_options(options: &BakeRenderOptions, width: u32, height: u32) -> Self {
        let mut pt = Self {
            width,
            height,
            view_mode: options.view_mode,
            yaw: options.yaw,
            pitch: options.pitch,
            zoom: options.zoom,
            time_hours: options.time_hours,
            brightness: options.brightness,
            contrast: options.contrast,
            show_ground: options.show_ground,
            transparent_background: options.transparent_background,
            seed: options.seed,
            ..Self::default()
        };

        if options.transparent_background {
            pt.sky_mode = if options.show_sky {
                SkyEnvironmentKind::PhysicalSky
            } else {
                SkyEnvironmentKind::StudioSoftbox
            };
            pt.show_clouds = false;
            pt.ground_material = GroundMaterialKind::TransparentShadowCatcher;
            pt.bloom_strength = 0.0;
        } else if options.show_sky {
            pt.sky_mode = SkyEnvironmentKind::PhysicalSky;
            pt.show_clouds = true;
            pt.ground_material = GroundMaterialKind::WaterMirror;
        } else {
            pt.sky_mode = SkyEnvironmentKind::StudioSoftbox;
            pt.show_clouds = false;
            pt.ground_material = GroundMaterialKind::StudioFloor;
        }

        pt
    }

    /// 预设：晨曦水镜（低角度金色日出 + 镜面水波倒影）。
    pub fn preset_sunrise_water(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            ..Self::default()
        }
    }

    /// 预设：火烧云日落（珊瑚橙紫天光 + 立体体积云 + 湿润石板水洼）。
    pub fn preset_sunset_clouds(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            sky_mode: SkyEnvironmentKind::PhysicalSky,
            time_hours: 17.6,
            sun_azimuth_deg: -42.0,
            show_clouds: true,
            cloud_coverage: 0.62,
            atmosphere_density: 0.65,
            ground_material: GroundMaterialKind::WetReflective,
            bloom_strength: 0.42,
            ..Self::default()
        }
    }

    /// 预设：手办摄影棚（三点柔光箱 HDRI + 清漆光泽 + 无影台倒影）。
    pub fn preset_studio_figure(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            sky_mode: SkyEnvironmentKind::StudioSoftbox,
            show_clouds: false,
            ground_material: GroundMaterialKind::StudioFloor,
            surface_roughness: 0.32,
            surface_clearcoat: 0.45,
            edge_bevel: 0.78,
            bloom_strength: 0.22,
            ..Self::default()
        }
    }

    /// 预设：透明底物理软阴影（适用于直接贴图至任意设计画布）。
    pub fn preset_transparent_shadow(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            sky_mode: SkyEnvironmentKind::PhysicalSky,
            time_hours: 10.5,
            show_clouds: false,
            ground_material: GroundMaterialKind::TransparentShadowCatcher,
            show_ground: true,
            transparent_background: true,
            bloom_strength: 0.0,
            ..Self::default()
        }
    }

    fn sanitized(mut self) -> Self {
        self.yaw = if self.yaw.is_finite() { self.yaw } else { 0.0 };
        self.pitch = if self.pitch.is_finite() {
            self.pitch.clamp(-FRAC_PI_2, FRAC_PI_2)
        } else {
            0.0
        };
        self.zoom = if self.zoom.is_finite() {
            self.zoom.clamp(CAMERA_ZOOM_MIN, CAMERA_ZOOM_MAX)
        } else {
            1.0
        };
        self.fov_deg = if self.fov_deg.is_finite() {
            self.fov_deg.clamp(18.0, 75.0)
        } else {
            38.0
        };
        self.dof_aperture = if self.dof_aperture.is_finite() {
            self.dof_aperture.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.time_hours = if self.time_hours.is_finite() {
            self.time_hours.rem_euclid(24.0)
        } else {
            6.6
        };
        self.sun_azimuth_deg = if self.sun_azimuth_deg.is_finite() {
            self.sun_azimuth_deg.clamp(-180.0, 180.0)
        } else {
            38.0
        };
        self.cloud_coverage = if self.cloud_coverage.is_finite() {
            self.cloud_coverage.clamp(0.0, 1.0)
        } else {
            0.45
        };
        self.atmosphere_density = if self.atmosphere_density.is_finite() {
            self.atmosphere_density.clamp(0.0, 1.0)
        } else {
            0.45
        };
        self.surface_roughness = if self.surface_roughness.is_finite() {
            self.surface_roughness.clamp(0.05, 1.0)
        } else {
            0.42
        };
        self.surface_clearcoat = if self.surface_clearcoat.is_finite() {
            self.surface_clearcoat.clamp(0.0, 1.0)
        } else {
            0.25
        };
        self.surface_metallic = if self.surface_metallic.is_finite() {
            self.surface_metallic.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.edge_bevel = if self.edge_bevel.is_finite() {
            self.edge_bevel.clamp(0.0, 1.0)
        } else {
            0.65
        };
        self.bloom_strength = if self.bloom_strength.is_finite() {
            self.bloom_strength.clamp(0.0, 1.0)
        } else {
            0.35
        };
        self.brightness = if self.brightness.is_finite() {
            self.brightness.clamp(0.2, 3.0)
        } else {
            1.0
        };
        self.contrast = if self.contrast.is_finite() {
            self.contrast.clamp(0.0, 2.0)
        } else {
            1.0
        };
        self.samples = self.samples.clamp(1, 2048);
        self.max_bounces = self.max_bounces.clamp(1, 8);
        self
    }
}

// ============================================================================
// 2. 快速确定性 PRNG 与 BRDF 数学工具
// ============================================================================

#[derive(Clone, Copy)]
struct RngState(u32);

impl RngState {
    #[inline]
    fn from_pixel(x: u32, y: u32, sample: u32, seed: u32) -> Self {
        let mut s = x
            .wrapping_mul(1_973_593_129)
            .wrapping_add(y.wrapping_mul(927_700_009))
            .wrapping_add(sample.wrapping_mul(266_991_397))
            .wrapping_add(seed.wrapping_mul(747_796_405));
        s = pcg_hash(s);
        Self(s)
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word =
            ((self.0 >> ((self.0 >> 28).wrapping_add(4))) ^ self.0).wrapping_mul(277_803_737);
        (word >> 22) ^ word
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        // [0, 1) 24-bit uniform float
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

#[inline]
fn pcg_hash(input: u32) -> u32 {
    let state = input.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28).wrapping_add(4))) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

#[inline]
fn build_orthonormal_basis(n: Vec3) -> (Vec3, Vec3) {
    let sign = if n.z >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (sign + n.z);
    let b = n.x * n.y * a;
    let t = Vec3::new(1.0 + sign * n.x * n.x * a, sign * b, -sign * n.x);
    let bitangent = Vec3::new(b, sign + n.y * n.y * a, -n.y);
    (t, bitangent)
}

#[inline]
fn sample_cosine_hemisphere(n: Vec3, u1: f32, u2: f32) -> Vec3 {
    let r = u1.clamp(0.0, 0.999999).sqrt();
    let phi = TAU_F32 * u2;
    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - r * r).max(0.0).sqrt();
    let (t, b) = build_orthonormal_basis(n);
    (t * x + b * y + n * z).normalize_or_zero()
}

#[inline]
fn sample_concentric_disk(u1: f32, u2: f32) -> Vec2 {
    let sx = 2.0 * u1 - 1.0;
    let sy = 2.0 * u2 - 1.0;
    if sx == 0.0 && sy == 0.0 {
        return Vec2::ZERO;
    }
    let (r, theta) = if sx.abs() > sy.abs() {
        (sx, (PI_F32 * 0.25) * (sy / sx))
    } else {
        (sy, (PI_F32 * 0.5) - (PI_F32 * 0.25) * (sx / sy))
    };
    Vec2::new(r * theta.cos(), r * theta.sin())
}

#[inline]
fn sample_cone_direction(axis: Vec3, angular_radius: f32, u1: f32, u2: f32) -> Vec3 {
    if angular_radius <= 1e-5 {
        return axis;
    }
    let cos_max = angular_radius.cos();
    let cos_theta = 1.0 - u1 * (1.0 - cos_max);
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let phi = TAU_F32 * u2;
    let (t, b) = build_orthonormal_basis(axis);
    (t * (phi.cos() * sin_theta) + b * (phi.sin() * sin_theta) + axis * cos_theta)
        .normalize_or_zero()
}

#[inline]
fn fresnel_schlick(cos_theta: f32, f0: Vec3) -> Vec3 {
    let m = (1.0 - cos_theta.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let m2 = m * m;
    let m5 = m2 * m2 * m;
    f0 + (Vec3::ONE - f0) * m5
}

#[inline]
fn fresnel_schlick_scalar(cos_theta: f32, f0: f32) -> f32 {
    let m = (1.0 - cos_theta.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let m2 = m * m;
    f0 + (1.0 - f0) * (m2 * m2 * m)
}

#[inline]
fn ggx_d(ndoth: f32, alpha: f32) -> f32 {
    let a2 = (alpha * alpha).max(1e-6);
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (PI_F32 * d * d).max(1e-7)
}

#[inline]
fn smith_g1_ggx(ndotx: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let ndotx2 = ndotx * ndotx;
    2.0 * ndotx / (ndotx + (a2 + (1.0 - a2) * ndotx2).max(1e-7).sqrt()).max(1e-7)
}

#[inline]
fn smith_g_ggx(ndotv: f32, ndotl: f32, alpha: f32) -> f32 {
    smith_g1_ggx(ndotv, alpha) * smith_g1_ggx(ndotl, alpha)
}

/// GGX 微表面法线重要性采样，返回半程向量 `h`。
#[inline]
fn sample_ggx_half_vector(n: Vec3, alpha: f32, u1: f32, u2: f32) -> Vec3 {
    let a2 = (alpha * alpha).max(1e-6);
    let u = u1.clamp(1e-6, 0.999999);
    let cos_theta = ((1.0 - u) / (1.0 + (a2 - 1.0) * u)).max(0.0).sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let phi = TAU_F32 * u2;
    let (t, b) = build_orthonormal_basis(n);
    (t * (phi.cos() * sin_theta) + b * (phi.sin() * sin_theta) + n * cos_theta).normalize_or_zero()
}

#[inline]
fn clamp_radiance(v: Vec3, max_luma: f32) -> Vec3 {
    if !v.is_finite() {
        return Vec3::ZERO;
    }
    let v = v.max(Vec3::ZERO);
    let peak = v.max_element();
    if peak > max_luma && peak > 0.0 {
        v * (max_luma / peak)
    } else {
        v
    }
}

#[inline]
fn luminance(c: Vec3) -> f32 {
    c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn aces_filmic(x: Vec3) -> Vec3 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(Vec3::ZERO, Vec3::ONE)
}

// ============================================================================
// 3. 拥有纹理数据与严格最近邻采样
// ============================================================================

#[derive(Clone)]
pub(crate) struct OwnedTexture {
    pub(crate) rgba: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) u_scale: f32,
    pub(crate) v_scale: f32,
}

impl OwnedTexture {
    fn from_view(tex: TextureView<'_>, model_tex_w: u32, model_tex_h: u32) -> Self {
        let u_scale = if model_tex_w > 0 {
            tex.width as f32 / model_tex_w as f32
        } else {
            1.0
        };
        let v_scale = if model_tex_h > 0 {
            tex.height as f32 / model_tex_h as f32
        } else {
            1.0
        };
        Self {
            rgba: tex.rgba.to_vec(),
            width: tex.width,
            height: tex.height,
            u_scale,
            v_scale,
        }
    }

    /// 严格最近邻采样（`floor` 索引，严禁双线性插值），返回线性 RGB 与原始 Alpha。
    #[inline]
    fn sample_nearest(&self, u: f32, v: f32) -> (Vec3, u8) {
        let tu = ((u * self.u_scale).floor() as i32).clamp(0, self.width as i32 - 1) as usize;
        let tv = ((v * self.v_scale).floor() as i32).clamp(0, self.height as i32 - 1) as usize;
        let idx = (tv * self.width as usize + tu) * 4;
        let a = self.rgba[idx + 3];
        if a < ALPHA_CUTOUT_THRESHOLD {
            return (Vec3::ZERO, a);
        }
        let s2l = &color_luts().srgb_to_linear;
        let rgb = Vec3::new(
            s2l[self.rgba[idx] as usize],
            s2l[self.rgba[idx + 1] as usize],
            s2l[self.rgba[idx + 2] as usize],
        );
        (rgb, a)
    }
}

// ============================================================================
// 4. 紧凑扁平 SAH BVH + 程序化方块外棱边微倒角
// ============================================================================

#[derive(Clone, Copy)]
pub(crate) struct PtTriangle {
    pub(crate) p0: Vec3,
    pub(crate) e1: Vec3,
    pub(crate) e2: Vec3,
    pub(crate) uv0: Vec2,
    pub(crate) uv1: Vec2,
    pub(crate) uv2: Vec2,
    pub(crate) geo_normal: Vec3,
    /// 对应三条边 (p1-p2 对角 p0, p2-p0 对角 p1, p0-p1 对角 p2) 的外部切向单位向量。
    pub(crate) edge_out: [Vec3; 3],
    /// 对角顶点到对应边的垂直高度（点到边距离 = w_opp * edge_height[k]）。
    pub(crate) edge_height: [f32; 3],
    /// 位掩码：bit0=边(p1,p2)是外棱边，bit1=边(p2,p0)是外棱边，bit2=边(p0,p1)是外棱边。
    pub(crate) bevel_mask: u8,
}

impl PtTriangle {
    #[inline]
    fn bounds(&self) -> (Vec3, Vec3) {
        let p1 = self.p0 + self.e1;
        let p2 = self.p0 + self.e2;
        let bmin = self.p0.min(p1).min(p2);
        let bmax = self.p0.max(p1).max(p2);
        (bmin, bmax)
    }

    #[inline]
    fn centroid(&self) -> Vec3 {
        self.p0 + (self.e1 + self.e2) * (1.0 / 3.0)
    }

    #[inline]
    fn shading_normal(&self, b1: f32, b2: f32, bevel_width: f32, edge_bevel: f32) -> Vec3 {
        if self.bevel_mask == 0 || edge_bevel <= 1e-4 || bevel_width <= 1e-5 {
            return self.geo_normal;
        }
        let w = [1.0 - b1 - b2, b1, b2];
        let mut tilt = Vec3::ZERO;
        for (k, &wk) in w.iter().enumerate() {
            if (self.bevel_mask & (1 << k)) != 0 {
                let h = self.edge_height[k];
                if h > 1e-5 {
                    let effective_w = bevel_width.min(h * 0.28);
                    let dist = wk * h;
                    if dist < effective_w {
                        let t = 1.0 - dist / effective_w;
                        let smooth = t * t * (3.0 - 2.0 * t);
                        tilt += self.edge_out[k] * smooth;
                    }
                }
            }
        }
        if tilt.length_squared() <= 1e-8 {
            return self.geo_normal;
        }
        // 最大约 18° 倒角偏转（tan(18°) ≈ 0.325）
        let max_tilt = 0.325 * edge_bevel;
        let tilt_len = tilt.length();
        if tilt_len > 1.0 {
            tilt /= tilt_len;
        }
        (self.geo_normal + tilt * max_tilt).normalize_or_zero()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BvhNode {
    pub(crate) bmin: Vec3,
    /// 叶节点：三角形起始下标；内部节点：右孩子节点下标（左孩子紧跟当前节点 `idx + 1`）。
    pub(crate) right_or_start: u32,
    pub(crate) bmax: Vec3,
    /// `> 0` 表示叶节点包含的三角形数；`0` 表示内部节点。
    pub(crate) count: u32,
    /// 内部节点分割轴（0=X, 1=Y, 2=Z）。
    pub(crate) axis: u8,
}

pub(crate) struct BvhTree {
    pub(crate) nodes: Vec<BvhNode>,
    pub(crate) triangles: Vec<PtTriangle>,
}

#[derive(Clone, Copy)]
struct SurfaceHit {
    t: f32,
    position: Vec3,
    geo_normal: Vec3,
    shading_normal: Vec3,
    albedo: Vec3,
}

#[inline]
fn quantize_vertex(p: Vec3) -> [i32; 3] {
    [
        (p.x * 1000.0).round() as i32,
        (p.y * 1000.0).round() as i32,
        (p.z * 1000.0).round() as i32,
    ]
}

#[inline]
fn edge_key(a: [i32; 3], b: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    if a <= b { (a, b) } else { (b, a) }
}

impl BvhTree {
    fn build(mesh: &BedrockMesh, model_offset: DVec3) -> Self {
        let raw_count = mesh.triangles.len();
        if raw_count == 0 {
            return Self {
                nodes: Vec::new(),
                triangles: Vec::new(),
            };
        }

        // 1. 收集所有有效三角形并索引共享边（用于识别共面内部对角线，避免在方块面中间误加倒角）
        let mut verts: Vec<[Vec3; 3]> = Vec::with_capacity(raw_count);
        let mut normals: Vec<Vec3> = Vec::with_capacity(raw_count);
        let mut uvs: Vec<[Vec2; 3]> = Vec::with_capacity(raw_count);
        let mut edge_coplanar: HashMap<([i32; 3], [i32; 3]), Vec<Vec3>> =
            HashMap::with_capacity(raw_count * 2);

        for tri in &mesh.triangles {
            let p0 = (tri.p0 + model_offset).as_vec3();
            let p1 = (tri.p1 + model_offset).as_vec3();
            let p2 = (tri.p2 + model_offset).as_vec3();
            let e1 = p1 - p0;
            let e2 = p2 - p0;
            let cross = e1.cross(e2);
            if cross.length_squared() <= 1e-12 {
                continue;
            }
            let mut n = tri.normal.as_vec3().normalize_or_zero();
            if n.length_squared() <= 0.5 {
                n = cross.normalize();
            } else if n.dot(cross) < 0.0 {
                // 保持与模型指定法线一致
            }

            let q0 = quantize_vertex(p0);
            let q1 = quantize_vertex(p1);
            let q2 = quantize_vertex(p2);
            for (qa, qb) in [(q1, q2), (q2, q0), (q0, q1)] {
                edge_coplanar.entry(edge_key(qa, qb)).or_default().push(n);
            }

            verts.push([p0, p1, p2]);
            normals.push(n);
            uvs.push([tri.uv0.as_vec2(), tri.uv1.as_vec2(), tri.uv2.as_vec2()]);
        }

        // 2. 构建带外棱边微倒角信息的 PtTriangle
        let mut triangles = Vec::with_capacity(verts.len());
        for i in 0..verts.len() {
            let [p0, p1, p2] = verts[i];
            let n = normals[i];
            let [uv0, uv1, uv2] = uvs[i];
            let centroid = (p0 + p1 + p2) * (1.0 / 3.0);
            let q = [
                quantize_vertex(p0),
                quantize_vertex(p1),
                quantize_vertex(p2),
            ];
            // k=0 对应边 (p1, p2) 对角顶点 p0
            // k=1 对应边 (p2, p0) 对角顶点 p1
            // k=2 对应边 (p0, p1) 对角顶点 p2
            let edges = [
                (p1, p2, p0, q[1], q[2]),
                (p2, p0, p1, q[2], q[0]),
                (p0, p1, p2, q[0], q[1]),
            ];

            let mut edge_out = [Vec3::ZERO; 3];
            let mut edge_height = [0.0f32; 3];
            let mut bevel_mask = 0u8;

            for (k, &(ea, eb, opp, qa, qb)) in edges.iter().enumerate() {
                let ev = eb - ea;
                let elen = ev.length();
                if elen <= 1e-6 {
                    continue;
                }
                let area2 = ev.cross(opp - ea).length();
                edge_height[k] = area2 / elen;

                let mut out_dir = ev.cross(n).normalize_or_zero();
                let mid = (ea + eb) * 0.5;
                if out_dir.dot(mid - centroid) < 0.0 {
                    out_dir = -out_dir;
                }
                edge_out[k] = out_dir;

                // 若同边存在共面邻接三角形（dot > 0.99），则为内部对角线/共面缝，不倒角
                let key = edge_key(qa, qb);
                let coplanar_count = edge_coplanar
                    .get(&key)
                    .map(|ns| ns.iter().filter(|other| other.dot(n) > 0.99).count())
                    .unwrap_or(1);
                if coplanar_count <= 1 {
                    bevel_mask |= 1 << k;
                }
            }

            triangles.push(PtTriangle {
                p0,
                e1: p1 - p0,
                e2: p2 - p0,
                uv0,
                uv1,
                uv2,
                geo_normal: n,
                edge_out,
                edge_height,
                bevel_mask,
            });
        }

        if triangles.is_empty() {
            return Self {
                nodes: Vec::new(),
                triangles,
            };
        }

        let mut nodes = Vec::with_capacity(triangles.len() * 2);
        let total = triangles.len();
        build_bvh_recursive(&mut nodes, &mut triangles, 0, total);
        Self { nodes, triangles }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn intersect(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
        texture: Option<&OwnedTexture>,
        bevel_width: f32,
        edge_bevel: f32,
    ) -> Option<SurfaceHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-12 {
                1.0 / dir.x
            } else {
                f32::copysign(1e12, dir.x)
            },
            if dir.y.abs() > 1e-12 {
                1.0 / dir.y
            } else {
                f32::copysign(1e12, dir.y)
            },
            if dir.z.abs() > 1e-12 {
                1.0 / dir.z
            } else {
                f32::copysign(1e12, dir.z)
            },
        );
        let dir_neg = [dir.x < 0.0, dir.y < 0.0, dir.z < 0.0];

        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        let mut best_t = t_max;
        let mut best_hit: Option<(usize, f32, f32, Vec3)> = None;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp] as usize;
            let node = self.nodes[node_idx];
            if !aabb_hit(node.bmin, node.bmax, origin, inv_dir, t_min, best_t) {
                continue;
            }
            if node.count > 0 {
                let start = node.right_or_start as usize;
                let end = start + node.count as usize;
                for tri_idx in start..end {
                    let tri = &self.triangles[tri_idx];
                    if let Some((t, b1, b2)) =
                        moller_trumbore(origin, dir, tri.p0, tri.e1, tri.e2, t_min, best_t)
                    {
                        let albedo = if let Some(tex) = texture {
                            let w0 = 1.0 - b1 - b2;
                            let u = w0 * tri.uv0.x + b1 * tri.uv1.x + b2 * tri.uv2.x;
                            let v = w0 * tri.uv0.y + b1 * tri.uv1.y + b2 * tri.uv2.y;
                            let (rgb, alpha) = tex.sample_nearest(u, v);
                            if alpha < ALPHA_CUTOUT_THRESHOLD {
                                // 外层透明像素：直接穿透继续搜索后面三角形
                                continue;
                            }
                            rgb
                        } else {
                            Vec3::new(0.58, 0.60, 0.64)
                        };
                        best_t = t;
                        best_hit = Some((tri_idx, b1, b2, albedo));
                    }
                }
            } else {
                let left = (node_idx + 1) as u32;
                let right = node.right_or_start;
                if dir_neg[node.axis as usize] {
                    if sp + 2 <= stack.len() {
                        stack[sp] = left;
                        stack[sp + 1] = right;
                        sp += 2;
                    }
                } else if sp + 2 <= stack.len() {
                    stack[sp] = right;
                    stack[sp + 1] = left;
                    sp += 2;
                }
            }
        }

        let (tri_idx, b1, b2, albedo) = best_hit?;
        let tri = &self.triangles[tri_idx];
        let mut geo_n = tri.geo_normal;
        let mut shade_n = tri.shading_normal(b1, b2, bevel_width, edge_bevel);
        if geo_n.dot(dir) > 0.0 {
            geo_n = -geo_n;
            shade_n = -shade_n;
        }
        if shade_n.dot(geo_n) < 0.05 {
            shade_n = geo_n;
        }
        Some(SurfaceHit {
            t: best_t,
            position: origin + dir * best_t,
            geo_normal: geo_n,
            shading_normal: shade_n,
            albedo,
        })
    }

    #[inline]
    fn occluded(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
        texture: Option<&OwnedTexture>,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-12 {
                1.0 / dir.x
            } else {
                f32::copysign(1e12, dir.x)
            },
            if dir.y.abs() > 1e-12 {
                1.0 / dir.y
            } else {
                f32::copysign(1e12, dir.y)
            },
            if dir.z.abs() > 1e-12 {
                1.0 / dir.z
            } else {
                f32::copysign(1e12, dir.z)
            },
        );

        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp] as usize;
            let node = self.nodes[node_idx];
            if !aabb_hit(node.bmin, node.bmax, origin, inv_dir, t_min, t_max) {
                continue;
            }
            if node.count > 0 {
                let start = node.right_or_start as usize;
                let end = start + node.count as usize;
                for tri in &self.triangles[start..end] {
                    if let Some((_t, b1, b2)) =
                        moller_trumbore(origin, dir, tri.p0, tri.e1, tri.e2, t_min, t_max)
                    {
                        if let Some(tex) = texture {
                            let w0 = 1.0 - b1 - b2;
                            let u = w0 * tri.uv0.x + b1 * tri.uv1.x + b2 * tri.uv2.x;
                            let v = w0 * tri.uv0.y + b1 * tri.uv1.y + b2 * tri.uv2.y;
                            let (_, alpha) = tex.sample_nearest(u, v);
                            if alpha < ALPHA_CUTOUT_THRESHOLD {
                                continue;
                            }
                        }
                        return true;
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.right_or_start;
                stack[sp + 1] = (node_idx + 1) as u32;
                sp += 2;
            }
        }
        false
    }
}

fn build_bvh_recursive(
    nodes: &mut Vec<BvhNode>,
    triangles: &mut [PtTriangle],
    start: usize,
    end: usize,
) -> usize {
    let node_idx = nodes.len();
    let (mut bmin, mut bmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let (mut cmin, mut cmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for tri in &triangles[start..end] {
        let (tmin, tmax) = tri.bounds();
        bmin = bmin.min(tmin);
        bmax = bmax.max(tmax);
        let c = tri.centroid();
        cmin = cmin.min(c);
        cmax = cmax.max(c);
    }

    let count = end - start;
    if count <= 4 {
        nodes.push(BvhNode {
            bmin,
            right_or_start: start as u32,
            bmax,
            count: count as u32,
            axis: 0,
        });
        return node_idx;
    }

    let c_extent = cmax - cmin;
    let axis = if c_extent.x >= c_extent.y && c_extent.x >= c_extent.z {
        0usize
    } else if c_extent.y >= c_extent.z {
        1usize
    } else {
        2usize
    };

    let span = c_extent[axis];
    if span <= 1e-6 {
        nodes.push(BvhNode {
            bmin,
            right_or_start: start as u32,
            bmax,
            count: count as u32,
            axis: axis as u8,
        });
        return node_idx;
    }

    // 8-bucket 简易 SAH 划分，兼顾构建速度与遍历效率
    const BUCKETS: usize = 8;
    let mut bucket_counts = [0usize; BUCKETS];
    let mut bucket_min = [Vec3::splat(f32::INFINITY); BUCKETS];
    let mut bucket_max = [Vec3::splat(f32::NEG_INFINITY); BUCKETS];

    let inv_span = BUCKETS as f32 / span;
    for tri in &triangles[start..end] {
        let c = tri.centroid()[axis];
        let b = (((c - cmin[axis]) * inv_span) as usize).min(BUCKETS - 1);
        bucket_counts[b] += 1;
        let (tmin, tmax) = tri.bounds();
        bucket_min[b] = bucket_min[b].min(tmin);
        bucket_max[b] = bucket_max[b].max(tmax);
    }

    let mut best_cost = f32::INFINITY;
    let mut best_split = BUCKETS / 2;
    for split in 1..BUCKETS {
        let mut l_cnt = 0usize;
        let mut l_min = Vec3::splat(f32::INFINITY);
        let mut l_max = Vec3::splat(f32::NEG_INFINITY);
        for b in 0..split {
            l_cnt += bucket_counts[b];
            l_min = l_min.min(bucket_min[b]);
            l_max = l_max.max(bucket_max[b]);
        }
        let mut r_cnt = 0usize;
        let mut r_min = Vec3::splat(f32::INFINITY);
        let mut r_max = Vec3::splat(f32::NEG_INFINITY);
        for b in split..BUCKETS {
            r_cnt += bucket_counts[b];
            r_min = r_min.min(bucket_min[b]);
            r_max = r_max.max(bucket_max[b]);
        }
        if l_cnt == 0 || r_cnt == 0 {
            continue;
        }
        let cost = l_cnt as f32 * aabb_area(l_min, l_max) + r_cnt as f32 * aabb_area(r_min, r_max);
        if cost < best_cost {
            best_cost = cost;
            best_split = split;
        }
    }

    let split_pos = cmin[axis] + span * (best_split as f32 / BUCKETS as f32);
    let mut mid = start;
    for i in start..end {
        if triangles[i].centroid()[axis] < split_pos {
            triangles.swap(i, mid);
            mid += 1;
        }
    }
    if mid == start || mid == end {
        mid = start + count / 2;
    }

    // 占位内部节点
    nodes.push(BvhNode {
        bmin,
        right_or_start: 0,
        bmax,
        count: 0,
        axis: axis as u8,
    });
    let _left_idx = build_bvh_recursive(nodes, triangles, start, mid);
    let right_idx = build_bvh_recursive(nodes, triangles, mid, end);
    nodes[node_idx].right_or_start = right_idx as u32;
    node_idx
}

#[inline]
fn aabb_area(bmin: Vec3, bmax: Vec3) -> f32 {
    let d = (bmax - bmin).max(Vec3::ZERO);
    2.0 * (d.x * d.y + d.y * d.z + d.z * d.x)
}

#[inline]
fn aabb_hit(bmin: Vec3, bmax: Vec3, origin: Vec3, inv_dir: Vec3, t_min: f32, t_max: f32) -> bool {
    let t0 = (bmin - origin) * inv_dir;
    let t1 = (bmax - origin) * inv_dir;
    let tsmaller = t0.min(t1);
    let tbigger = t0.max(t1);
    let t_enter = t_min.max(tsmaller.x.max(tsmaller.y.max(tsmaller.z)));
    let t_exit = t_max.min(tbigger.x.min(tbigger.y.min(tbigger.z)));
    t_enter <= t_exit
}

#[inline]
fn moller_trumbore(
    origin: Vec3,
    dir: Vec3,
    p0: Vec3,
    e1: Vec3,
    e2: Vec3,
    t_min: f32,
    t_max: f32,
) -> Option<(f32, f32, f32)> {
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - p0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t > t_min && t < t_max {
        Some((t, u, v))
    } else {
        None
    }
}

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
fn compute_physical_sun_dir(time_hours: f64, sun_azimuth_deg: f64) -> Vec3 {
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

struct GroundEval {
    albedo: Vec3,
    normal: Vec3,
    roughness: f32,
    f0: Vec3,
    /// 大气透视混合权重 `[0, 1]`（远景融进地平线）。
    fog_blend: f32,
    fog_color: Vec3,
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

fn evaluate_ground_material(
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
    fn generate_ray(&self, lx: f32, ly: f32, rng: &mut RngState) -> (Vec3, Vec3) {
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

struct SampleOutput {
    diffuse_irrad: Vec3,
    specular: Vec3,
    albedo: Vec3,
    normal: Vec3,
    depth: f32,
    alpha: f32,
    shadow_catch: f32,
    tag: u8,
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
fn trace_primary_sample(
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

// ============================================================================
// 8. A-Trous 联合双边保边降噪（Albedo Demodulation 像素 0 糊边！）
// ============================================================================

const ATROUS_KERNEL: [f32; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];

#[allow(clippy::too_many_arguments)]
fn atrous_denoise_vec3(
    src: &[Vec3],
    normals: &[Vec3],
    depths: &[f32],
    tags: &[u8],
    width: usize,
    height: usize,
    depth_scale: f32,
    sigma_luma: f32,
) -> Vec<Vec3> {
    let mut ping = src.to_vec();
    let mut pong = vec![Vec3::ZERO; src.len()];

    for &step in &[1isize, 2, 4] {
        let inv_depth_scale = 1.0 / (depth_scale * step as f32).max(1e-4);
        let inv_luma_scale = 1.0 / sigma_luma.max(1e-3);

        let filter_row = |(y, out_row): (usize, &mut [Vec3])| {
            let row_off = y * width;
            for (x, out_px) in out_row.iter_mut().enumerate() {
                let idx = row_off + x;
                let tag_p = tags[idx];
                if tag_p == SURFACE_TAG_SKY {
                    *out_px = ping[idx];
                    continue;
                }
                let cp = ping[idx];
                let np = normals[idx];
                let zp = depths[idx];
                let lp = luminance(cp);

                let mut sum = Vec3::ZERO;
                let mut w_sum = 0.0f32;

                for ky in -2..=2isize {
                    let ny = y as isize + ky * step;
                    if ny < 0 || ny >= height as isize {
                        continue;
                    }
                    let wy = ATROUS_KERNEL[(ky + 2) as usize];
                    let nrow = ny as usize * width;
                    for kx in -2..=2isize {
                        let nx = x as isize + kx * step;
                        if nx < 0 || nx >= width as isize {
                            continue;
                        }
                        let q = nrow + nx as usize;
                        if tags[q] != tag_p {
                            continue;
                        }
                        let ndot = np.dot(normals[q]).max(0.0);
                        if ndot < 0.72 {
                            continue;
                        }
                        let w_n = ndot.powi(24);
                        let dz = (zp - depths[q]).abs() * inv_depth_scale;
                        let w_z = (-dz).exp();
                        let cq = ping[q];
                        let dl = (lp - luminance(cq)).abs() * inv_luma_scale;
                        let w_l = (-dl).exp();

                        let w = wy * ATROUS_KERNEL[(kx + 2) as usize] * w_n * w_z * w_l;
                        sum += cq * w;
                        w_sum += w;
                    }
                }
                *out_px = if w_sum > 1e-6 { sum / w_sum } else { cp };
            }
        };

        #[cfg(not(target_family = "wasm"))]
        pong.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);
        #[cfg(target_family = "wasm")]
        pong.chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);

        std::mem::swap(&mut ping, &mut pong);
    }

    ping
}

fn atrous_denoise_scalar(
    src: &[f32],
    depths: &[f32],
    tags: &[u8],
    target_tag: u8,
    width: usize,
    height: usize,
    depth_scale: f32,
) -> Vec<f32> {
    let mut ping = src.to_vec();
    let mut pong = vec![0.0f32; src.len()];

    for &step in &[1isize, 2] {
        let inv_depth_scale = 1.0 / (depth_scale * step as f32).max(1e-4);
        let filter_row = |(y, out_row): (usize, &mut [f32])| {
            let row_off = y * width;
            for (x, out_px) in out_row.iter_mut().enumerate() {
                let idx = row_off + x;
                if tags[idx] != target_tag {
                    *out_px = ping[idx];
                    continue;
                }
                let vp = ping[idx];
                let zp = depths[idx];
                let mut sum = 0.0f32;
                let mut w_sum = 0.0f32;
                for ky in -2..=2isize {
                    let ny = y as isize + ky * step;
                    if ny < 0 || ny >= height as isize {
                        continue;
                    }
                    let wy = ATROUS_KERNEL[(ky + 2) as usize];
                    let nrow = ny as usize * width;
                    for kx in -2..=2isize {
                        let nx = x as isize + kx * step;
                        if nx < 0 || nx >= width as isize {
                            continue;
                        }
                        let q = nrow + nx as usize;
                        if tags[q] != target_tag {
                            continue;
                        }
                        let w_z = (-(zp - depths[q]).abs() * inv_depth_scale).exp();
                        let w = wy * ATROUS_KERNEL[(kx + 2) as usize] * w_z;
                        sum += ping[q] * w;
                        w_sum += w;
                    }
                }
                *out_px = if w_sum > 1e-6 { sum / w_sum } else { vp };
            }
        };

        #[cfg(not(target_family = "wasm"))]
        pong.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);
        #[cfg(target_family = "wasm")]
        pong.chunks_exact_mut(width)
            .enumerate()
            .for_each(filter_row);

        std::mem::swap(&mut ping, &mut pong);
    }

    ping
}

// ============================================================================
// 9. 电影后处理（可分离高斯 Bloom + ACES Filmic + 亮度/对比度 + sRGB）
// ============================================================================

fn apply_hdr_bloom(hdr: &mut [Vec3], width: usize, height: usize, bloom_strength: f32) {
    if bloom_strength <= 0.001 || width < 4 || height < 4 {
        return;
    }
    let bw = (width / 2).max(1);
    let bh = (height / 2).max(1);
    let mut buf_a = vec![Vec3::ZERO; bw * bh];
    let mut buf_b = vec![Vec3::ZERO; bw * bh];

    // 1. 降采样并提取超过阈值 1.05 的高亮能量（软膝过渡）
    let threshold = 1.05f32;
    let knee = 0.45f32;
    for by in 0..bh {
        let sy0 = (by * 2).min(height - 1);
        let sy1 = (sy0 + 1).min(height - 1);
        for bx in 0..bw {
            let sx0 = (bx * 2).min(width - 1);
            let sx1 = (sx0 + 1).min(width - 1);
            let avg = (hdr[sy0 * width + sx0]
                + hdr[sy0 * width + sx1]
                + hdr[sy1 * width + sx0]
                + hdr[sy1 * width + sx1])
                * 0.25;
            let l = luminance(avg);
            let soft = (l - threshold + knee).clamp(0.0, 2.0 * knee);
            let soft_term = (soft * soft) / (4.0 * knee + 1e-5);
            let contrib = (l - threshold).max(soft_term);
            buf_a[by * bw + bx] = if l > 1e-5 && contrib > 0.0 {
                avg * (contrib / l).min(4.0)
            } else {
                Vec3::ZERO
            };
        }
    }

    // 2. 两轮可分离 9-tap 高斯模糊
    const GAUSS: [f32; 5] = [0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216];
    for _ in 0..2 {
        // 水平模糊 buf_a -> buf_b
        for y in 0..bh {
            let row = y * bw;
            for x in 0..bw {
                let mut acc = buf_a[row + x] * GAUSS[0];
                for (offset, &weight) in GAUSS.iter().enumerate().skip(1) {
                    let xl = x.saturating_sub(offset);
                    let xr = (x + offset).min(bw - 1);
                    acc += (buf_a[row + xl] + buf_a[row + xr]) * weight;
                }
                buf_b[row + x] = acc;
            }
        }
        // 垂直模糊 buf_b -> buf_a
        for y in 0..bh {
            for x in 0..bw {
                let mut acc = buf_b[y * bw + x] * GAUSS[0];
                for (offset, &weight) in GAUSS.iter().enumerate().skip(1) {
                    let yt = y.saturating_sub(offset);
                    let yb = (y + offset).min(bh - 1);
                    acc += (buf_b[yt * bw + x] + buf_b[yb * bw + x]) * weight;
                }
                buf_a[y * bw + x] = acc;
            }
        }
    }

    // 3. 双线性上采样并回加到原 HDR 图像
    let gain = bloom_strength * 0.42;
    let add_row = |(y, row): (usize, &mut [Vec3])| {
        let fy = ((y as f32 + 0.5) * 0.5 - 0.5).clamp(0.0, (bh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(bh - 1);
        let ty = fy - y0 as f32;
        for (x, px) in row.iter_mut().enumerate() {
            let fx = ((x as f32 + 0.5) * 0.5 - 0.5).clamp(0.0, (bw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(bw - 1);
            let tx = fx - x0 as f32;
            let c00 = buf_a[y0 * bw + x0];
            let c10 = buf_a[y0 * bw + x1];
            let c01 = buf_a[y1 * bw + x0];
            let c11 = buf_a[y1 * bw + x1];
            let top = c00 + (c10 - c00) * tx;
            let bot = c01 + (c11 - c01) * tx;
            *px += (top + (bot - top) * ty) * gain;
        }
    };

    #[cfg(not(target_family = "wasm"))]
    hdr.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(add_row);
    #[cfg(target_family = "wasm")]
    hdr.chunks_exact_mut(width).enumerate().for_each(add_row);
}

#[inline]
fn linear_to_srgb_f32(v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

// ============================================================================
// 10. 渐进式路径追踪会话 ProgressiveBakeSession 与一次性导出入口
// ============================================================================

/// 渐进式蒙特卡洛路径追踪会话，供实时预览 Worker 分批累积样本并随时取消。
pub struct ProgressiveBakeSession {
    options: PathTraceOptions,
    width: usize,
    height: usize,
    bvh: BvhTree,
    texture: Option<OwnedTexture>,
    env: Arc<HdrEnvMap>,
    cameras: Vec<ViewCamera>,
    grid_dims: Option<(u32, u32)>,
    ground_y: f32,
    extent: f32,
    bevel_width: f32,
    ray_eps: f32,

    // 每像素累加缓冲
    diffuse_sum: Vec<[f32; 3]>,
    specular_sum: Vec<[f32; 3]>,
    albedo_sum: Vec<[f32; 3]>,
    normal_sum: Vec<[f32; 3]>,
    depth_sum: Vec<f32>,
    alpha_sum: Vec<f32>,
    shadow_catch_sum: Vec<f32>,
    surface_tag: Vec<u8>,
    albedo_counts: Vec<u32>,
    sample_counts: Vec<u32>,
    completed_samples: u32,

    // 原生 GPU Compute 路径追踪惰性缓存
    gpu_packet: Option<GpuPathTraceScenePacket>,
    gpu_rgba: Option<Vec<u8>>,
    gpu_accum_reset_needed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GpuBatchOutcome {
    Completed,
    Cancelled,
    Failed,
}

impl ProgressiveBakeSession {
    /// 创建渐进式路径追踪会话（构建 BVH 与获取缓存的 HDR 环境贴图）。
    pub fn new(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &PathTraceOptions,
    ) -> Result<Self, BedrockRenderError> {
        let opts = options.sanitized();
        validate_render_dimensions(opts.width, opts.height)?;

        let mesh = resolve_frame_mesh(base_model, animation);
        let fill_ratio = match opts.view_mode {
            RenderViewMode::Single => SINGLE_VIEW_FILL_RATIO,
            RenderViewMode::Quad | RenderViewMode::SixView => GRID_VIEW_FILL_RATIO,
        };
        let framing = compute_camera_framing(base_model, &mesh, fill_ratio);

        let (extent, model_offset, ground_y) = if let Some(f) = framing {
            let offset = DVec3::new(-f.target.x, -f.target.y, -f.target.z);
            let gy = base_model.mesh.bounds_min.y - f.target.y;
            (f.extent, offset, gy as f32)
        } else {
            (32.0, DVec3::ZERO, -16.0)
        };

        let bvh = BvhTree::build(&mesh, model_offset);
        let owned_tex = texture.map(|t| {
            OwnedTexture::from_view(
                t,
                base_model.model.texture_width,
                base_model.model.texture_height,
            )
        });
        let env = HdrEnvMap::get_or_build(&opts, cloud_noise);

        let (cameras, grid_dims) = build_view_cameras(&opts, extent, fill_ratio);
        let w = opts.width as usize;
        let h = opts.height as usize;
        let n = w * h;

        // 0.02 格微倒角宽度（以 MC 模型的体素尺度自适应上限）
        let bevel_width = ((0.02 * extent) as f32).clamp(0.08, 0.36);
        let ray_eps = ((extent * 1e-4) as f32).clamp(1e-4, 0.02);

        Ok(Self {
            options: opts,
            width: w,
            height: h,
            bvh,
            texture: owned_tex,
            env,
            cameras,
            grid_dims,
            ground_y,
            extent: extent as f32,
            bevel_width,
            ray_eps,
            diffuse_sum: vec![[0.0; 3]; n],
            specular_sum: vec![[0.0; 3]; n],
            albedo_sum: vec![[0.0; 3]; n],
            normal_sum: vec![[0.0; 3]; n],
            depth_sum: vec![0.0; n],
            alpha_sum: vec![0.0; n],
            shadow_catch_sum: vec![0.0; n],
            surface_tag: vec![SURFACE_TAG_SKY; n],
            albedo_counts: vec![0; n],
            sample_counts: vec![0; n],
            completed_samples: 0,
            gpu_packet: None,
            gpu_rgba: None,
            gpu_accum_reset_needed: true,
        })
    }

    /// 优先在原生 GPU 上下文执行 `batch_spp` 轮路径追踪采样；
    /// - 内部按像素量自动执行防 Windows DXGI/TDR 2 秒超时的安全分批 Dispatch；
    /// - 若 `cancel` 置位则立即停止并返回 `false`（不触发 CPU 回退）；
    /// - 若 `gpu` 为 `None` 或任意 GPU 调用失败，无缝静默回退至纯 Rust CPU `render_samples`。
    pub fn render_samples_with_gpu(
        &mut self,
        gpu: &mut Option<GpuPathTracerContext>,
        batch_spp: u32,
        cancel: Option<&AtomicBool>,
    ) -> bool {
        if is_cancelled(cancel) {
            return false;
        }
        if batch_spp == 0 {
            return true;
        }
        if let Some(ctx) = gpu.as_mut() {
            match self.render_samples_on_gpu_ctx(ctx, batch_spp, cancel) {
                GpuBatchOutcome::Completed => return true,
                GpuBatchOutcome::Cancelled => return false,
                GpuBatchOutcome::Failed => {
                    self.gpu_rgba = None;
                    self.gpu_accum_reset_needed = true;
                }
            }
        }
        self.render_samples(batch_spp, cancel)
    }

    fn render_samples_on_gpu_ctx(
        &mut self,
        ctx: &mut GpuPathTracerContext,
        batch_spp: u32,
        cancel: Option<&AtomicBool>,
    ) -> GpuBatchOutcome {
        if is_cancelled(cancel) {
            return GpuBatchOutcome::Cancelled;
        }
        if batch_spp == 0 {
            return GpuBatchOutcome::Completed;
        }

        if self.gpu_packet.is_none() {
            self.gpu_packet = Some(GpuPathTraceScenePacket::from_session(self));
        }
        let packet_uploaded = self
            .gpu_packet
            .as_ref()
            .is_some_and(|packet| ctx.upload_scene(packet));
        if !packet_uploaded {
            return GpuBatchOutcome::Failed;
        }

        let sub_view_count = self
            .gpu_packet
            .as_ref()
            .map_or(1, GpuPathTraceScenePacket::sub_view_count);

        if sub_view_count <= 1 {
            let prev_samples = self.completed_samples;
            let mut offset = if self.gpu_accum_reset_needed {
                0
            } else {
                self.completed_samples
            };
            let max_step = gpu_safe_batch_spp(self.width as u32, self.height as u32);
            let required_bytes = self.width * self.height * 4;
            let mut rgba_buf = self
                .gpu_rgba
                .take()
                .filter(|buf| buf.len() == required_bytes)
                .unwrap_or_else(|| vec![0u8; required_bytes]);

            let mut remaining = batch_spp;
            let mut completed_any = false;
            while remaining > 0 {
                if is_cancelled(cancel) {
                    if completed_any {
                        self.gpu_rgba = Some(rgba_buf);
                    }
                    return GpuBatchOutcome::Cancelled;
                }
                let step = max_step.min(remaining);
                let reset_accum = offset == 0 || self.gpu_accum_reset_needed;
                let mut uniforms = self.gpu_packet.as_ref().unwrap().uniforms;
                uniforms.width = self.width as u32;
                uniforms.height = self.height as u32;
                uniforms.sample_offset = offset;
                uniforms.batch_samples = step;
                uniforms.total_samples = offset.saturating_add(step);
                uniforms.reset_accum = u32::from(reset_accum);

                if !ctx.render_batch(&uniforms, &mut rgba_buf) {
                    if self.sample_counts.iter().all(|&c| c == 0) {
                        self.completed_samples = prev_samples;
                    }
                    self.gpu_rgba = None;
                    self.gpu_accum_reset_needed = true;
                    return GpuBatchOutcome::Failed;
                }

                offset = offset.saturating_add(step);
                self.completed_samples = offset;
                self.gpu_accum_reset_needed = false;
                remaining = remaining.saturating_sub(step);
                completed_any = true;
            }

            self.gpu_rgba = Some(rgba_buf);
            return GpuBatchOutcome::Completed;
        }

        // 多视图（Quad / SixView）：逐格渲染至 target_total_spp 后拼装回完整画布并绘制网格分隔线
        let target_total_spp = self.completed_samples.saturating_add(batch_spp);
        let mut frame_rgba = vec![0u8; self.width * self.height * 4];
        let mut cell_rgba = Vec::new();

        for view_idx in 0..sub_view_count {
            if is_cancelled(cancel) {
                return GpuBatchOutcome::Cancelled;
            }
            let Some([ox, oy, vw, vh]) = self
                .gpu_packet
                .as_ref()
                .and_then(|p| p.sub_view_rect(view_idx))
            else {
                return GpuBatchOutcome::Failed;
            };
            if vw == 0 || vh == 0 {
                continue;
            }
            let cell_bytes = (vw as usize) * (vh as usize) * 4;
            cell_rgba.resize(cell_bytes, 0);

            let cell_cap = gpu_safe_batch_spp(vw, vh);
            let mut cell_done = 0u32;
            while cell_done < target_total_spp {
                if is_cancelled(cancel) {
                    return GpuBatchOutcome::Cancelled;
                }
                let step = cell_cap.min(target_total_spp - cell_done);
                let Some(mut uniforms) = self.gpu_packet.as_ref().and_then(|p| {
                    p.uniforms_for_sub_view(view_idx, cell_done, step, cell_done == 0)
                }) else {
                    return GpuBatchOutcome::Failed;
                };
                uniforms.total_samples = cell_done.saturating_add(step);
                if !ctx.render_batch(&uniforms, &mut cell_rgba) {
                    return GpuBatchOutcome::Failed;
                }
                cell_done = cell_done.saturating_add(step);
            }

            let ox_u = ox as usize;
            let oy_u = oy as usize;
            let copy_w = (vw as usize).min(self.width.saturating_sub(ox_u));
            let copy_h = (vh as usize).min(self.height.saturating_sub(oy_u));
            let src_stride = (vw as usize) * 4;
            let dst_stride = self.width * 4;
            let row_bytes = copy_w * 4;
            for row in 0..copy_h {
                let src_off = row * src_stride;
                let dst_off = (oy_u + row) * dst_stride + ox_u * 4;
                frame_rgba[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&cell_rgba[src_off..src_off + row_bytes]);
            }
        }

        draw_multiview_grid_lines(
            &mut frame_rgba,
            self.width,
            self.height,
            self.grid_dims,
            self.options.transparent_background,
        );
        self.completed_samples = target_total_spp;
        self.gpu_rgba = Some(frame_rgba);
        self.gpu_accum_reset_needed = true;
        GpuBatchOutcome::Completed
    }

    /// 累积渲染 `batch_spp` 轮路径追踪样本；若中途 `cancel` 置位则立即停止并返回 `false`。
    pub fn render_samples(&mut self, batch_spp: u32, cancel: Option<&AtomicBool>) -> bool {
        if batch_spp == 0 {
            return !is_cancelled(cancel);
        }
        self.gpu_rgba = None;
        self.gpu_accum_reset_needed = true;

        let width = self.width;
        let opts = self.options;
        let bvh = &self.bvh;
        let texture = self.texture.as_ref();
        let env = self.env.as_ref();
        let cameras = &self.cameras;
        let ground_y = self.ground_y;
        let extent = self.extent;
        let bevel_width = self.bevel_width;
        let ray_eps = self.ray_eps;

        for _ in 0..batch_spp {
            if is_cancelled(cancel) {
                return false;
            }
            let sample_idx = self.completed_samples;
            let aborted = AtomicBool::new(false);

            struct AccumRow<'a> {
                y: usize,
                diff: &'a mut [[f32; 3]],
                spec: &'a mut [[f32; 3]],
                alb: &'a mut [[f32; 3]],
                norm: &'a mut [[f32; 3]],
                depth: &'a mut [f32],
                alpha: &'a mut [f32],
                sc: &'a mut [f32],
                tag: &'a mut [u8],
                alb_cnt: &'a mut [u32],
                cnt: &'a mut [u32],
            }

            // 按行借用所有累加缓冲的可变切片，零额外大内存分配
            let row_iter = self
                .diffuse_sum
                .chunks_exact_mut(width)
                .zip(self.specular_sum.chunks_exact_mut(width))
                .zip(self.albedo_sum.chunks_exact_mut(width))
                .zip(self.normal_sum.chunks_exact_mut(width))
                .zip(self.depth_sum.chunks_exact_mut(width))
                .zip(self.alpha_sum.chunks_exact_mut(width))
                .zip(self.shadow_catch_sum.chunks_exact_mut(width))
                .zip(self.surface_tag.chunks_exact_mut(width))
                .zip(self.albedo_counts.chunks_exact_mut(width))
                .zip(self.sample_counts.chunks_exact_mut(width))
                .enumerate()
                .map(
                    |(
                        y,
                        (
                            ((((((((diff, spec), alb), norm), depth), alpha), sc), tag), alb_cnt),
                            cnt,
                        ),
                    )| AccumRow {
                        y,
                        diff,
                        spec,
                        alb,
                        norm,
                        depth,
                        alpha,
                        sc,
                        tag,
                        alb_cnt,
                        cnt,
                    },
                );

            #[cfg(not(target_family = "wasm"))]
            let rows: Vec<AccumRow<'_>> = row_iter.collect();

            let process_row = |row: AccumRow<'_>| {
                if is_cancelled(cancel) {
                    aborted.store(true, Ordering::Relaxed);
                    return;
                }
                let y_u32 = row.y as u32;
                for x in 0..width {
                    let x_u32 = x as u32;
                    let Some(cam) = find_camera_for_pixel(cameras, x_u32, y_u32) else {
                        continue;
                    };
                    let mut rng = RngState::from_pixel(x_u32, y_u32, sample_idx, opts.seed);

                    // 亚像素抗锯齿抖动（首样本落像素中心保证 1spp 预览也清晰锐利）
                    let (jx, jy) = if sample_idx == 0 {
                        (0.5, 0.5)
                    } else {
                        (rng.next_f32(), rng.next_f32())
                    };
                    let lx = (x_u32 - cam.ox) as f32 + jx;
                    let ly = (y_u32 - cam.oy) as f32 + jy;
                    let (ro, rd) = cam.generate_ray(lx, ly, &mut rng);

                    let out = trace_primary_sample(
                        ro,
                        rd,
                        bvh,
                        texture,
                        env,
                        &opts,
                        ground_y,
                        extent,
                        bevel_width,
                        ray_eps,
                        &mut rng,
                    );

                    if row.cnt[x] == 0 {
                        row.tag[x] = out.tag;
                    } else if out.tag == SURFACE_TAG_MODEL && row.tag[x] != SURFACE_TAG_MODEL {
                        // 将此前已累积的非模型漫射迁入 spec（避免后续乘上模型 albedo 串色）
                        row.spec[x][0] += row.diff[x][0];
                        row.spec[x][1] += row.diff[x][1];
                        row.spec[x][2] += row.diff[x][2];
                        row.diff[x] = [0.0; 3];
                        row.tag[x] = SURFACE_TAG_MODEL;
                    }

                    if row.tag[x] == SURFACE_TAG_MODEL && out.tag != SURFACE_TAG_MODEL {
                        // 轮廓抗锯齿样本打在天空或地面：直接并入 spec 保持 100% 能量守恒
                        row.spec[x][0] += out.diffuse_irrad.x + out.specular.x;
                        row.spec[x][1] += out.diffuse_irrad.y + out.specular.y;
                        row.spec[x][2] += out.diffuse_irrad.z + out.specular.z;
                    } else {
                        row.diff[x][0] += out.diffuse_irrad.x;
                        row.diff[x][1] += out.diffuse_irrad.y;
                        row.diff[x][2] += out.diffuse_irrad.z;

                        row.spec[x][0] += out.specular.x;
                        row.spec[x][1] += out.specular.y;
                        row.spec[x][2] += out.specular.z;
                    }

                    if out.tag == SURFACE_TAG_MODEL {
                        row.alb[x][0] += out.albedo.x;
                        row.alb[x][1] += out.albedo.y;
                        row.alb[x][2] += out.albedo.z;
                        row.alb_cnt[x] += 1;
                    }

                    row.norm[x][0] += out.normal.x;
                    row.norm[x][1] += out.normal.y;
                    row.norm[x][2] += out.normal.z;
                    row.depth[x] += out.depth;
                    row.alpha[x] += out.alpha;
                    row.sc[x] += out.shadow_catch;
                    row.cnt[x] += 1;
                }
            };

            #[cfg(not(target_family = "wasm"))]
            rows.into_par_iter().for_each(process_row);
            #[cfg(target_family = "wasm")]
            row_iter.for_each(process_row);

            if aborted.load(Ordering::Relaxed) || is_cancelled(cancel) {
                return false;
            }
            self.completed_samples += 1;
        }

        true
    }

    /// 已完整完成的路径追踪样本数。
    #[inline]
    pub fn accumulated_samples(&self) -> u32 {
        self.completed_samples
    }

    /// 获取当前渲染使用的 HDR 环境贴图引用（供调试与校验）。
    #[inline]
    pub fn env_map(&self) -> &HdrEnvMap {
        &self.env
    }

    /// 获取当前会话使用的标准化路径追踪配置。
    #[inline]
    pub fn options(&self) -> &PathTraceOptions {
        &self.options
    }

    /// 获取当前会话输出宽度（像素）。
    #[inline]
    pub fn width(&self) -> u32 {
        self.width as u32
    }

    /// 获取当前会话输出高度（像素）。
    #[inline]
    pub fn height(&self) -> u32 {
        self.height as u32
    }

    /// 获取地面平面高度 Y（与模型归一化坐标系一致）。
    #[inline]
    pub fn ground_y(&self) -> f32 {
        self.ground_y
    }

    /// 获取模型包围盒特征尺度。
    #[inline]
    pub fn extent(&self) -> f32 {
        self.extent
    }

    /// 获取方块外棱边微倒角宽度。
    #[inline]
    pub fn bevel_width(&self) -> f32 {
        self.bevel_width
    }

    /// 获取多视图网格行列数（单视图为 `None`）。
    #[inline]
    pub fn grid_dims(&self) -> Option<(u32, u32)> {
        self.grid_dims
    }

    /// 获取当前会话包含的视角数量（单视图为 1，Quad 为 4，SixView 为 6）。
    #[inline]
    pub fn sub_view_count(&self) -> usize {
        self.cameras.len()
    }

    #[inline]
    pub(crate) fn bvh(&self) -> &BvhTree {
        &self.bvh
    }

    #[inline]
    pub(crate) fn texture(&self) -> Option<&OwnedTexture> {
        self.texture.as_ref()
    }

    #[inline]
    pub(crate) fn cameras(&self) -> &[ViewCamera] {
        &self.cameras
    }

    /// 解析当前已累积缓冲（优先零开销返回 GPU 最新后处理帧；否则执行 CPU Albedo Demodulation 保边降噪 + Bloom + ACES + sRGB），返回直通 RGBA8。
    pub fn resolve_rgba(&self) -> (u32, u32, Vec<u8>) {
        if let Some(gpu_rgba) = &self.gpu_rgba {
            return (self.options.width, self.options.height, gpu_rgba.clone());
        }

        let w = self.width;
        let h = self.height;
        let n = w * h;

        let mut diff_buf = vec![Vec3::ZERO; n];
        let mut spec_buf = vec![Vec3::ZERO; n];
        let mut albedo_buf = vec![Vec3::ONE; n];
        let mut normal_buf = vec![Vec3::Y; n];
        let mut depth_buf = vec![0.0f32; n];
        let mut alpha_buf = vec![0.0f32; n];
        let mut shadow_buf = vec![0.0f32; n];

        for i in 0..n {
            let cnt = self.sample_counts[i];
            if cnt == 0 {
                continue;
            }
            let inv = 1.0 / cnt as f32;
            diff_buf[i] = Vec3::from_array(self.diffuse_sum[i]) * inv;
            spec_buf[i] = Vec3::from_array(self.specular_sum[i]) * inv;
            let acnt = self.albedo_counts[i];
            albedo_buf[i] = if acnt > 0 {
                Vec3::from_array(self.albedo_sum[i]) * (1.0 / acnt as f32)
            } else {
                Vec3::ONE
            };
            normal_buf[i] = (Vec3::from_array(self.normal_sum[i]) * inv).normalize_or_zero();
            depth_buf[i] = self.depth_sum[i] * inv;
            alpha_buf[i] = (self.alpha_sum[i] * inv).clamp(0.0, 1.0);
            shadow_buf[i] = (self.shadow_catch_sum[i] * inv).clamp(0.0, 1.0);
        }

        // Albedo Demodulation 保边降噪：只滤光照通道，绝对不模糊皮肤 albedo！
        let depth_scale = (self.extent * 0.08).max(0.25);
        let (final_diff, final_spec, final_shadow) = if self.options.denoise {
            let d = atrous_denoise_vec3(
                &diff_buf,
                &normal_buf,
                &depth_buf,
                &self.surface_tag,
                w,
                h,
                depth_scale,
                0.70,
            );
            // 水镜倒影使用更紧的亮度阈值，确保倒影清晰锐利
            let spec_sigma = if self.options.ground_material == GroundMaterialKind::WaterMirror {
                0.32
            } else {
                0.55
            };
            let s = atrous_denoise_vec3(
                &spec_buf,
                &normal_buf,
                &depth_buf,
                &self.surface_tag,
                w,
                h,
                depth_scale,
                spec_sigma,
            );
            let sc = if self.options.transparent_background
                && self.options.ground_material == GroundMaterialKind::TransparentShadowCatcher
            {
                atrous_denoise_scalar(
                    &shadow_buf,
                    &depth_buf,
                    &self.surface_tag,
                    SURFACE_TAG_GROUND,
                    w,
                    h,
                    depth_scale * 1.5,
                )
            } else {
                shadow_buf
            };
            (d, s, sc)
        } else {
            (diff_buf, spec_buf, shadow_buf)
        };

        // 还原完整线性 HDR 图像：denoised_irradiance * exact_albedo + denoised_specular
        let mut hdr = vec![Vec3::ZERO; n];
        for i in 0..n {
            if self.surface_tag[i] == SURFACE_TAG_MODEL {
                hdr[i] = final_diff[i] * albedo_buf[i] + final_spec[i];
            } else {
                hdr[i] = final_diff[i] + final_spec[i];
            }
        }

        // HDR 可分离高斯 Bloom（透明底时跳过以免污染透明边界）
        if !self.options.transparent_background && self.options.bloom_strength > 0.001 {
            apply_hdr_bloom(&mut hdr, w, h, self.options.bloom_strength as f32);
        }

        // ACES Filmic + 亮度/对比度 + 精准 sRGB -> RGBA8
        let brightness = self.options.brightness as f32;
        let contrast = self.options.contrast as f32;
        let transparent_bg = self.options.transparent_background;
        let shadow_catcher =
            self.options.ground_material == GroundMaterialKind::TransparentShadowCatcher;

        let mut rgba = vec![0u8; n * 4];
        for i in 0..n {
            let off = i * 4;
            let tag = self.surface_tag[i];
            if transparent_bg && tag == SURFACE_TAG_GROUND && shadow_catcher {
                let sa = (final_shadow[i].clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[off] = 0;
                rgba[off + 1] = 0;
                rgba[off + 2] = 0;
                rgba[off + 3] = sa;
                continue;
            }
            let a_f = if transparent_bg { alpha_buf[i] } else { 1.0 };
            let a_u8 = (a_f.clamp(0.0, 1.0) * 255.0).round() as u8;
            if a_u8 == 0 {
                rgba[off..off + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            let exposed = (hdr[i] * brightness).max(Vec3::ZERO);
            let mapped = aces_filmic(exposed);
            let mut sr = linear_to_srgb_f32(mapped.x);
            let mut sg = linear_to_srgb_f32(mapped.y);
            let mut sb = linear_to_srgb_f32(mapped.z);

            if (contrast - 1.0).abs() > 1e-4 {
                sr = ((sr - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
                sg = ((sg - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
                sb = ((sb - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
            }

            rgba[off] = (sr * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[off + 1] = (sg * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[off + 2] = (sb * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[off + 3] = a_u8;
        }

        // 多视图模式绘制清晰细分隔线（非透明背景）
        draw_multiview_grid_lines(&mut rgba, w, h, self.grid_dims, transparent_bg);

        (self.options.width, self.options.height, rgba)
    }
}

/// 一次性路径追踪离线烘焙便利入口（优先通过进程级共享原生 GPU 上下文按防 TDR 分批执行，失败或无 GPU 时无缝静默回退纯 Rust CPU）。
pub fn render_path_traced_bake(
    base_model: &BedrockModelMesh,
    texture: Option<TextureView<'_>>,
    animation: Option<(&BedrockAnimation, f64)>,
    cloud_noise: Option<&CloudNoiseTexture>,
    options: &PathTraceOptions,
) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
    let mut session =
        ProgressiveBakeSession::new(base_model, texture, animation, cloud_noise, options)?;
    let target_spp = session.options.samples;
    let rendered_on_gpu = if target_spp > 0 {
        try_with_shared_gpu_context(|ctx| {
            matches!(
                session.render_samples_on_gpu_ctx(ctx, target_spp, None),
                GpuBatchOutcome::Completed
            )
        })
        .unwrap_or(false)
    } else {
        false
    };
    if !rendered_on_gpu {
        session.gpu_rgba = None;
        session.gpu_accum_reset_needed = true;
        session.completed_samples = 0;
        session.render_samples(target_spp, None);
    }
    Ok(session.resolve_rgba())
}

fn draw_multiview_grid_lines(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    grid_dims: Option<(u32, u32)>,
    transparent_bg: bool,
) {
    if transparent_bg || w == 0 || h == 0 {
        return;
    }
    let Some((cols, rows)) = grid_dims else {
        return;
    };
    let line_col = [56u8, 60, 68, 255];
    for c in 1..cols {
        let x = (((c as u64 * w as u64) / cols as u64) as usize).min(w - 1);
        for y in 0..h {
            let di = (y * w + x) * 4;
            rgba[di..di + 4].copy_from_slice(&line_col);
        }
    }
    for r in 1..rows {
        let y = (((r as u64 * h as u64) / rows as u64) as usize).min(h - 1);
        for x in 0..w {
            let di = (y * w + x) * 4;
            rgba[di..di + 4].copy_from_slice(&line_col);
        }
    }
}

#[inline]
fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn build_view_cameras(
    opts: &PathTraceOptions,
    extent: f64,
    fill_ratio: f64,
) -> (Vec<ViewCamera>, Option<(u32, u32)>) {
    let w = opts.width;
    let h = opts.height;
    match opts.view_mode {
        RenderViewMode::Single => (
            vec![ViewCamera::new(
                0,
                0,
                w,
                h,
                extent,
                fill_ratio,
                opts.yaw,
                opts.pitch,
                opts.zoom,
                opts.fov_deg,
                opts.dof_aperture,
            )],
            None,
        ),
        RenderViewMode::Quad => {
            let views = [(0.0, 0.0), (PI, 0.0), (-FRAC_PI_2, 0.0), (FRAC_PI_2, 0.0)];
            (
                build_grid_cameras(w, h, 2, 2, &views, extent, fill_ratio, opts),
                Some((2, 2)),
            )
        }
        RenderViewMode::SixView => {
            let views = [
                (0.0, 0.0),
                (0.0, FRAC_PI_2),
                (PI, 0.0),
                (-FRAC_PI_2, 0.0),
                (0.0, -FRAC_PI_2),
                (FRAC_PI_2, 0.0),
            ];
            (
                build_grid_cameras(w, h, 2, 3, &views, extent, fill_ratio, opts),
                Some((2, 3)),
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_grid_cameras(
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    views: &[(f64, f64)],
    extent: f64,
    fill_ratio: f64,
    opts: &PathTraceOptions,
) -> Vec<ViewCamera> {
    let col_edge = |c: u32| -> u32 { ((c as u64 * width as u64) / cols as u64) as u32 };
    let row_edge = |r: u32| -> u32 { ((r as u64 * height as u64) / rows as u64) as u32 };
    views
        .iter()
        .enumerate()
        .map(|(idx, &(vyaw, vpitch))| {
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            let x0 = col_edge(col);
            let x1 = col_edge(col + 1).max(x0 + 1).min(width);
            let y0 = row_edge(row);
            let y1 = row_edge(row + 1).max(y0 + 1).min(height);
            ViewCamera::new(
                x0,
                y0,
                x1 - x0,
                y1 - y0,
                extent,
                fill_ratio,
                vyaw,
                vpitch,
                opts.zoom,
                opts.fov_deg,
                opts.dof_aperture,
            )
        })
        .collect()
}

#[inline]
fn find_camera_for_pixel(cameras: &[ViewCamera], x: u32, y: u32) -> Option<&ViewCamera> {
    if cameras.len() == 1 {
        return Some(&cameras[0]);
    }
    cameras
        .iter()
        .find(|c| x >= c.ox && x < c.ox + c.width && y >= c.oy && y < c.oy + c.height)
}

// ============================================================================
// 11. 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bedrock_model::{BedrockGeometryModel, build_bedrock_model_mesh};
    use std::path::PathBuf;
    use std::time::Instant;

    fn assets_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    fn load_steve_mesh() -> BedrockModelMesh {
        let steve = BedrockGeometryModel::from_file(
            assets_dir().join("bedrock_models/armor_steve.json"),
            None,
        )
        .unwrap();
        build_bedrock_model_mesh(steve)
    }

    fn make_checker_skin_64x64() -> Vec<u8> {
        let mut buf = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let i = (y * 64 + x) * 4;
                let c = if ((x / 4) + (y / 4)) % 2 == 0 {
                    [225, 165, 115, 255]
                } else {
                    [58, 128, 212, 255]
                };
                buf[i..i + 4].copy_from_slice(&c);
            }
        }
        buf
    }

    #[test]
    fn test_hdr_env_map_time_of_day_studio_and_azimuth() {
        let times = [
            ("sunrise", 6.5, SkyEnvironmentKind::PhysicalSky),
            ("noon", 12.0, SkyEnvironmentKind::PhysicalSky),
            ("sunset", 17.6, SkyEnvironmentKind::PhysicalSky),
            ("night", 23.0, SkyEnvironmentKind::PhysicalSky),
            ("studio", 12.0, SkyEnvironmentKind::StudioSoftbox),
        ];

        for (label, hour, sky_mode) in times {
            let opts = PathTraceOptions {
                sky_mode,
                time_hours: hour,
                sun_azimuth_deg: 35.0,
                show_clouds: true,
                cloud_coverage: 0.5,
                ..Default::default()
            };
            let env = HdrEnvMap::build(&opts, None);
            assert_eq!(env.width, ENV_MAP_WIDTH);
            assert_eq!(env.height, ENV_MAP_HEIGHT);
            assert_eq!(env.pixels.len(), ENV_MAP_WIDTH * ENV_MAP_HEIGHT);
            assert!(!env.lights.is_empty(), "{label} should provide NEE lights");

            let mut total_energy = 0.0f64;
            let mut max_val = 0.0f32;
            for px in &env.pixels {
                assert!(
                    px[0].is_finite() && px[1].is_finite() && px[2].is_finite(),
                    "{label} env pixel must be finite"
                );
                assert!(
                    px[0] >= 0.0 && px[1] >= 0.0 && px[2] >= 0.0,
                    "{label} env pixel must be non-negative"
                );
                let l = px[0] + px[1] + px[2];
                total_energy += l as f64;
                max_val = max_val.max(l);
            }
            assert!(
                total_energy > 10.0 && max_val > 0.1,
                "{label} should output meaningful non-zero HDR energy (total={total_energy}, max={max_val})"
            );
        }

        // 验证太阳方向随 sun_azimuth_deg 明显变化
        let env_a = HdrEnvMap::build(
            &PathTraceOptions {
                time_hours: 9.0,
                sun_azimuth_deg: -60.0,
                ..Default::default()
            },
            None,
        );
        let env_b = HdrEnvMap::build(
            &PathTraceOptions {
                time_hours: 9.0,
                sun_azimuth_deg: 60.0,
                ..Default::default()
            },
            None,
        );
        assert!(
            env_a.sun_dir.dot(env_b.sun_dir) < 0.7,
            "sun_dir should rotate with sun_azimuth_deg: {:?} vs {:?}",
            env_a.sun_dir,
            env_b.sun_dir
        );
    }

    #[test]
    fn test_progressive_bake_modes_water_reflection_and_shadow_catcher() {
        let base_mesh = load_steve_mesh();
        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();
        let cloud_tex = CloudNoiseTexture::from_png_file(assets_dir().join("clouds.png")).ok();

        // 1) WaterMirror：地面区域应有真实倒影亮度变化（非纯色平面）
        let t0 = Instant::now();
        let mut water_opts = PathTraceOptions::preset_sunrise_water(160, 120);
        water_opts.pitch = -0.24;
        water_opts.yaw = 0.45;
        let mut water_session = ProgressiveBakeSession::new(
            &base_mesh,
            Some(tex),
            None,
            cloud_tex.as_ref(),
            &water_opts,
        )
        .unwrap();
        assert!(water_session.render_samples(8, None));
        assert_eq!(water_session.accumulated_samples(), 8);
        let (w, h, water_rgba) = water_session.resolve_rgba();
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!((w, h), (160, 120));
        assert!(water_rgba.chunks_exact(4).all(|px| px[3] == 255));

        // 检查画面下方水面区域（地面标签）的亮度动态变化（说明存在真实天空/模型倒影）
        let mut water_lumas = Vec::new();
        for y in (h * 72 / 100)..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                if water_session.surface_tag[idx] == SURFACE_TAG_GROUND {
                    let off = idx * 4;
                    let luma = (water_rgba[off] as u16
                        + water_rgba[off + 1] as u16
                        + water_rgba[off + 2] as u16)
                        / 3;
                    water_lumas.push(luma);
                }
            }
        }
        assert!(
            water_lumas.len() > 200,
            "WaterMirror should expose visible ground water area, got {} pixels",
            water_lumas.len()
        );
        let min_l = *water_lumas.iter().min().unwrap();
        let max_l = *water_lumas.iter().max().unwrap();
        assert!(
            max_l > min_l + 20,
            "WaterMirror ground should contain clear sky/model reflection variation (min={min_l}, max={max_l}, {elapsed_ms:.1}ms)"
        );

        // 2) SunsetClouds
        let mut sunset_opts = PathTraceOptions::preset_sunset_clouds(128, 96);
        sunset_opts.samples = 6;
        let (_, _, sunset_rgba) = render_path_traced_bake(
            &base_mesh,
            Some(tex),
            None,
            cloud_tex.as_ref(),
            &sunset_opts,
        )
        .unwrap();
        assert!(sunset_rgba.chunks_exact(4).all(|px| px[3] == 255));
        assert!(
            sunset_rgba
                .chunks_exact(4)
                .any(|px| px[0] as i32 > px[2] as i32 + 15)
        );

        // 3) StudioFigure
        let mut studio_opts = PathTraceOptions::preset_studio_figure(128, 96);
        studio_opts.samples = 6;
        let (_, _, studio_rgba) =
            render_path_traced_bake(&base_mesh, Some(tex), None, None, &studio_opts).unwrap();
        assert!(studio_rgba.chunks_exact(4).all(|px| px[3] == 255));

        // 4) TransparentShadowCatcher：远景外透明、脚底有非零阴影 Alpha
        let mut shadow_opts = PathTraceOptions::preset_transparent_shadow(160, 160);
        shadow_opts.yaw = 0.45;
        shadow_opts.pitch = -0.35;
        shadow_opts.zoom = 0.9;
        shadow_opts.samples = 12;
        let (_, _, trans_rgba) =
            render_path_traced_bake(&base_mesh, Some(tex), None, None, &shadow_opts).unwrap();
        let transparent_outside = trans_rgba.chunks_exact(4).filter(|px| px[3] == 0).count();
        let shadow_alpha_pixels = trans_rgba
            .chunks_exact(4)
            .filter(|px| px[0] == 0 && px[1] == 0 && px[2] == 0 && px[3] > 0 && px[3] < 255)
            .count();
        let opaque_model = trans_rgba.chunks_exact(4).filter(|px| px[3] == 255).count();
        assert!(
            transparent_outside > 1000,
            "TransparentShadowCatcher should leave outer sky/ground fully transparent, got {transparent_outside}"
        );
        assert!(
            shadow_alpha_pixels > 40,
            "TransparentShadowCatcher should produce soft shadow alpha under feet, got {shadow_alpha_pixels}"
        );
        assert!(opaque_model > 500, "Model pixels should remain opaque");

        // 5) 取消打断测试：预先置位 cancel 立即返回 false
        let cancel_flag = AtomicBool::new(true);
        let before = water_session.accumulated_samples();
        assert!(!water_session.render_samples(4, Some(&cancel_flag)));
        assert_eq!(water_session.accumulated_samples(), before);
    }

    #[test]
    fn test_albedo_demodulation_preserves_pixel_sharp_dual_color_skin() {
        let base_mesh = load_steve_mesh();

        // 构造 64×64 硬边双色测试皮肤：外层透明镂空，内层躯干左半鲜红 [235, 30, 30]，右半鲜蓝 [30, 80, 235]
        let mut skin = vec![0u8; 64 * 64 * 4];
        let mut fill_rect = |x0: usize, y0: usize, w: usize, h: usize, rgba: [u8; 4]| {
            for y in y0..(y0 + h) {
                for x in x0..(x0 + w) {
                    let i = (y * 64 + x) * 4;
                    skin[i..i + 4].copy_from_slice(&rgba);
                }
            }
        };
        // 脸部 UV x=[8..16), y=[8..16)：左半鲜红，右半鲜蓝
        fill_rect(8, 8, 4, 8, [235, 30, 30, 255]);
        fill_rect(12, 8, 4, 8, [30, 80, 235, 255]);
        // 躯干正面 UV x=[20..28), y=[20..32)：左半鲜红，右半鲜蓝
        fill_rect(20, 20, 4, 12, [235, 30, 30, 255]);
        fill_rect(24, 20, 4, 12, [30, 80, 235, 255]);

        let tex = TextureView::new(&skin, 64, 64).unwrap();
        let opts = PathTraceOptions {
            width: 192,
            height: 192,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.15,
            dof_aperture: 0.0,
            sky_mode: SkyEnvironmentKind::StudioSoftbox,
            show_clouds: false,
            show_ground: false,
            transparent_background: true,
            surface_roughness: 0.65,
            surface_clearcoat: 0.0,
            edge_bevel: 0.0,
            bloom_strength: 0.0,
            samples: 16,
            max_bounces: 3,
            denoise: true,
            seed: 42,
            ..Default::default()
        };

        let (w, h, rgba) =
            render_path_traced_bake(&base_mesh, Some(tex), None, None, &opts).unwrap();

        // 在躯干中部水平扫描线（y ≈ h/2）上取中轴线左右相邻的色块像素，验证降噪后色相依然清晰分离
        let mid_y = h / 2;
        let cx = w / 2;
        let sample = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * w + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };

        let left_px = sample(cx - 4, mid_y);
        let right_px = sample(cx + 4, mid_y);
        assert_eq!(left_px[3], 255, "left torso should be opaque");
        assert_eq!(right_px[3], 255, "right torso should be opaque");

        // 无论朝向是左红右蓝还是镜像左蓝右红，一侧必定强烈偏红、另一侧强烈偏蓝，绝不抹成灰紫
        let left_is_red = left_px[0] as i32 > left_px[2] as i32 + 70;
        let right_is_blue = right_px[2] as i32 > right_px[0] as i32 + 70;
        let left_is_blue = left_px[2] as i32 > left_px[0] as i32 + 70;
        let right_is_red = right_px[0] as i32 > right_px[2] as i32 + 70;
        assert!(
            (left_is_red && right_is_blue) || (left_is_blue && right_is_red),
            "Albedo demodulation denoiser must keep sharp dual-color separation: left={left_px:?}, right={right_px:?}"
        );
    }

    #[test]
    fn test_multiview_quad_and_six_view_path_traced() {
        let base_mesh = load_steve_mesh();
        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();

        let opts = PathTraceOptions {
            width: 160,
            height: 240,
            view_mode: RenderViewMode::SixView,
            sky_mode: SkyEnvironmentKind::StudioSoftbox,
            show_clouds: false,
            show_ground: false,
            transparent_background: true,
            samples: 4,
            ..Default::default()
        };
        let (w, h, rgba) =
            render_path_traced_bake(&base_mesh, Some(tex), None, None, &opts).unwrap();
        assert_eq!((w, h), (160, 240));
        for row in 0..3u32 {
            for col in 0..2u32 {
                let mut opaque = 0usize;
                for y in (row * 80)..((row + 1) * 80) {
                    for x in (col * 80)..((col + 1) * 80) {
                        if rgba[((y * w + x) * 4 + 3) as usize] > 0 {
                            opaque += 1;
                        }
                    }
                }
                assert!(
                    opaque > 60,
                    "SixView path-traced cell ({col},{row}) should paint model, got {opaque}"
                );
            }
        }
    }

    #[test]
    #[ignore]
    fn bench_pathtracer_release_timing() {
        let base_mesh = load_steve_mesh();
        let skin = make_checker_skin_64x64();
        let tex = TextureView::new(&skin, 64, 64).unwrap();
        let cloud_tex = CloudNoiseTexture::from_png_file(assets_dir().join("clouds.png")).ok();

        for (w, h) in [(640u32, 360u32), (1280u32, 720u32)] {
            let opts = PathTraceOptions::preset_sunrise_water(w, h);
            let t_init = Instant::now();
            let mut sess =
                ProgressiveBakeSession::new(&base_mesh, Some(tex), None, cloud_tex.as_ref(), &opts)
                    .unwrap();
            let init_ms = t_init.elapsed().as_secs_f64() * 1000.0;

            let t_1spp = Instant::now();
            sess.render_samples(1, None);
            let _ = sess.resolve_rgba();
            let spp1_ms = t_1spp.elapsed().as_secs_f64() * 1000.0;

            let t_32 = Instant::now();
            sess.render_samples(31, None);
            let _ = sess.resolve_rgba();
            let total_32_ms = spp1_ms + t_32.elapsed().as_secs_f64() * 1000.0;

            println!(
                "[BENCH {w}x{h}] init(env+bvh)={init_ms:.1}ms | 1spp+resolve={spp1_ms:.1}ms | 32spp+resolve={total_32_ms:.1}ms"
            );
        }
    }
}
