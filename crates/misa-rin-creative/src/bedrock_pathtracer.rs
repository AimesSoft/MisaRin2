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

mod bvh;
mod environment;
mod integrator;
mod math;
mod postprocess;
mod session;
#[cfg(test)]
mod tests;

use crate::bedrock_renderer::{
    BakeRenderOptions, CAMERA_ZOOM_MAX, CAMERA_ZOOM_MIN, RenderViewMode,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_2;

pub(crate) use bvh::{BvhNode, PtTriangle};
pub use environment::{DirectionalAreaLight, HdrEnvMap};
pub(crate) use integrator::ViewCamera;
pub use session::{ProgressiveBakeSession, render_path_traced_bake};

pub(super) const ENV_MAP_WIDTH: usize = 512;
pub(super) const ENV_MAP_HEIGHT: usize = 256;
pub(super) const INDIRECT_RADIANCE_CLAMP: f32 = 6.0;
pub(super) const ALPHA_CUTOUT_THRESHOLD: u8 = 128;
pub(super) const SURFACE_TAG_SKY: u8 = 0;
pub(super) const SURFACE_TAG_MODEL: u8 = 1;
pub(super) const SURFACE_TAG_GROUND: u8 = 2;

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
