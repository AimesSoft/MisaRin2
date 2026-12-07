//! 原生四端 GPU 路径追踪引擎（macOS Metal / Windows Direct3D 11 / Linux EGL+GL 4.3 Compute / Web WebGPU）
//! 的统一 C ABI 内存镜像、场景打包层与安全上下文封装。
//!
//! 内存布局与 `crates/misa-rin-creative/native/gpu_pt_abi.h` 逐字节对应，
//! 所有结构体按 16 字节对齐并通过编译期大小/偏移静态断言强校验。

use crate::bedrock_pathtracer::{
    BvhNode, GroundMaterialKind, PathTraceOptions, ProgressiveBakeSession, PtTriangle,
    SkyEnvironmentKind, ViewCamera,
};
use crate::bedrock_renderer::{
    RenderViewMode, CAMERA_ZOOM_MAX, CAMERA_ZOOM_MIN, GRID_VIEW_FILL_RATIO, SINGLE_VIEW_FILL_RATIO,
};
use std::f64::consts::FRAC_PI_2;
use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::slice;
use std::sync::{Mutex, OnceLock};

/// BVH 节点 `right_or_count` 最高位：置位表示叶节点，低 31 位为叶三角形数量；未置位表示内部节点，低 31 位为右子节点下标。
pub const GPU_BVH_LEAF_FLAG: u32 = 0x8000_0000;
/// BVH 节点 `right_or_count` 低 31 位掩码。
pub const GPU_BVH_INDEX_MASK: u32 = 0x7FFF_FFFF;

/// 方块外棱边微倒角位掩码：边 `(p1, p2)`（对角 `p0`，对应重心权重 `1 - b1 - b2`）。
pub const GPU_TRI_EDGE0_BEVEL_BIT: u32 = 1 << 0;
/// 方块外棱边微倒角位掩码：边 `(p2, p0)`（对角 `p1`，对应重心权重 `b1`）。
pub const GPU_TRI_EDGE1_BEVEL_BIT: u32 = 1 << 1;
/// 方块外棱边微倒角位掩码：边 `(p0, p1)`（对角 `p2`，对应重心权重 `b2`）。
pub const GPU_TRI_EDGE2_BEVEL_BIT: u32 = 1 << 2;

/// Uniforms 最多携带的 NEE 方向性面积光源数量。
pub const GPU_MAX_AREA_LIGHTS: usize = 3;

/// `GpuPathTraceScenePacket::to_binary_blob` 魔数（`"MRPT"`）。
pub const GPU_SCENE_BLOB_MAGIC: [u8; 4] = *b"MRPT";
/// `GpuPathTraceScenePacket::to_binary_blob` 格式版本号。
pub const GPU_SCENE_BLOB_VERSION: u32 = 1;
/// `GpuPathTraceScenePacket::to_binary_blob` 头部字节数（4 × 16 bytes）。
pub const GPU_SCENE_BLOB_HEADER_BYTES: usize = 64;

// ============================================================================
// 1. 与 native/gpu_pt_abi.h 100% 逐字节一致的 #[repr(C)] 共享结构
// ============================================================================

/// 扁平 BVH 节点（32 bytes = 2 × float4）。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuBvhNode {
    pub bmin: [f32; 3],
    /// 内部节点：左子节点下标；叶节点：首个三角形下标。
    pub left_or_first: u32,
    pub bmax: [f32; 3],
    /// 最高位 `0x80000000` 为叶节点标记；低 31 位为叶三角形数量或右子节点下标。
    pub right_or_count: u32,
}

/// 路径追踪三角形（112 bytes = 7 × float4）。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuTriangle {
    pub p0: [f32; 3],
    pub u0: f32,
    pub p1: [f32; 3],
    pub v0: f32,
    pub p2: [f32; 3],
    pub u1: f32,
    /// 单位几何法线。
    pub normal: [f32; 3],
    pub v1: f32,
    /// `p1 - p0`。
    pub e0: [f32; 3],
    pub u2: f32,
    /// `p2 - p0`。
    pub e1: [f32; 3],
    pub v2: f32,
    /// `bit0..2` 对应 3 条边是否为方块外棱边，用于 0.02 格微倒角。
    pub edge_flags: u32,
    pub pad0: u32,
    pub pad1: u32,
    pub pad2: u32,
}

/// NEE 方向性面积光源（32 bytes = 2 × float4）。
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GpuAreaLight {
    pub dir: [f32; 3],
    pub angular_radius: f32,
    pub radiance: [f32; 3],
    pub weight: f32,
}

/// 路径追踪批次 Uniform 块（304 bytes = 19 × float4）。
///
/// 透视光线生成公式（与 CPU `ViewCamera::generate_ray` 100% 像素一致）：
/// ```text
/// aspect = width / height
/// sx = ((px + jx) / width * 2.0 - 1.0) * aspect * fov_tan_half
/// sy = (1.0 - (py + jy) / height * 2.0) * fov_tan_half
/// pinhole_dir = normalize(cam_right * sx + cam_up * sy + cam_forward)
/// ```
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuPathTraceUniforms {
    pub width: u32,
    pub height: u32,
    pub sample_offset: u32,
    pub batch_samples: u32,

    pub total_samples: u32,
    pub max_bounces: u32,
    pub seed: u32,
    pub reset_accum: u32,

    pub cam_pos: [f32; 3],
    pub fov_tan_half: f32,

    pub cam_right: [f32; 3],
    pub dof_radius: f32,

    pub cam_up: [f32; 3],
    pub focus_dist: f32,

    pub cam_forward: [f32; 3],
    /// `> 0.0` 为正交视图，`0.0` 为透视视图。
    pub ortho_scale: f32,

    pub tri_count: u32,
    pub bvh_count: u32,
    pub skin_width: u32,
    pub skin_height: u32,

    pub u_scale: f32,
    pub v_scale: f32,
    pub env_width: u32,
    pub env_height: u32,

    pub ground_y: f32,
    pub ground_material: u32,
    pub show_ground: u32,
    pub transparent_bg: u32,

    pub sky_mode: u32,
    pub atmosphere_density: f32,
    pub extent: f32,
    pub bevel_width: f32,

    pub surface_roughness: f32,
    pub surface_clearcoat: f32,
    pub surface_metallic: f32,
    pub edge_bevel: f32,

    pub bloom_strength: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub denoise_enabled: u32,

    pub light_count: u32,
    pub is_multi_view: u32,
    pub view_index: u32,
    pub pad_l0: u32,

    pub lights: [GpuAreaLight; GPU_MAX_AREA_LIGHTS],
}

// 编译期严格校验大小与 16 字节分组偏移量，与 native/gpu_pt_abi.h 逐字节锁死
const _: () = assert!(size_of::<GpuBvhNode>() == 32);
const _: () = assert!(size_of::<GpuTriangle>() == 112);
const _: () = assert!(size_of::<GpuAreaLight>() == 32);
const _: () = assert!(size_of::<GpuPathTraceUniforms>() == 304);

const _: () = assert!(offset_of!(GpuBvhNode, bmax) == 16);
const _: () = assert!(offset_of!(GpuTriangle, edge_flags) == 96);
const _: () = assert!(offset_of!(GpuPathTraceUniforms, cam_pos) == 32);
const _: () = assert!(offset_of!(GpuPathTraceUniforms, tri_count) == 96);
const _: () = assert!(offset_of!(GpuPathTraceUniforms, ground_y) == 128);
const _: () = assert!(offset_of!(GpuPathTraceUniforms, surface_roughness) == 160);
const _: () = assert!(offset_of!(GpuPathTraceUniforms, light_count) == 192);
const _: () = assert!(offset_of!(GpuPathTraceUniforms, lights) == 208);

impl GpuBvhNode {
    /// 将 CPU `BvhNode`（位于索引 `node_idx`）编码为 GPU 32 字节节点。
    #[inline]
    pub(crate) fn from_cpu(node_idx: usize, node: &BvhNode) -> Self {
        if node.count > 0 {
            Self {
                bmin: node.bmin.to_array(),
                left_or_first: node.right_or_start,
                bmax: node.bmax.to_array(),
                right_or_count: GPU_BVH_LEAF_FLAG | (node.count & GPU_BVH_INDEX_MASK),
            }
        } else {
            Self {
                bmin: node.bmin.to_array(),
                left_or_first: (node_idx + 1) as u32,
                bmax: node.bmax.to_array(),
                right_or_count: node.right_or_start & GPU_BVH_INDEX_MASK,
            }
        }
    }

    #[inline]
    pub fn is_leaf(&self) -> bool {
        (self.right_or_count & GPU_BVH_LEAF_FLAG) != 0
    }

    #[inline]
    pub fn tri_count(&self) -> u32 {
        if self.is_leaf() {
            self.right_or_count & GPU_BVH_INDEX_MASK
        } else {
            0
        }
    }

    #[inline]
    pub fn right_child(&self) -> Option<u32> {
        if self.is_leaf() {
            None
        } else {
            Some(self.right_or_count & GPU_BVH_INDEX_MASK)
        }
    }
}

impl GpuTriangle {
    /// 将 CPU `PtTriangle` 打包为 112 字节 GPU 三角形。
    #[inline]
    pub(crate) fn from_cpu(tri: &PtTriangle) -> Self {
        let p0 = tri.p0;
        let p1 = p0 + tri.e1;
        let p2 = p0 + tri.e2;
        Self {
            p0: p0.to_array(),
            u0: tri.uv0.x,
            p1: p1.to_array(),
            v0: tri.uv0.y,
            p2: p2.to_array(),
            u1: tri.uv1.x,
            normal: tri.geo_normal.to_array(),
            v1: tri.uv1.y,
            e0: tri.e1.to_array(),
            u2: tri.uv2.x,
            e1: tri.e2.to_array(),
            v2: tri.uv2.y,
            edge_flags: tri.bevel_mask as u32,
            pad0: 0,
            pad1: 0,
            pad2: 0,
        }
    }
}

impl GpuPathTraceUniforms {
    /// 零拷贝字节视图（304 bytes，供 WebGPU / C FFI 直接读取）。
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: GpuPathTraceUniforms 是 #[repr(C)] 纯标量 POD 结构，无隐式未初始化填充字节。
        unsafe { slice::from_raw_parts((self as *const Self).cast::<u8>(), size_of::<Self>()) }
    }
}

/// 将 `GroundMaterialKind` 编码为 `gpu_pt_abi.h` 中定义的 `uint32_t` 常量。
#[inline]
pub fn encode_ground_material(kind: GroundMaterialKind) -> u32 {
    match kind {
        GroundMaterialKind::WaterMirror => 0,
        GroundMaterialKind::WetReflective => 1,
        GroundMaterialKind::StudioFloor => 2,
        GroundMaterialKind::MatteGround => 3,
        GroundMaterialKind::TransparentShadowCatcher => 4,
    }
}

/// 将 `SkyEnvironmentKind` 编码为 `gpu_pt_abi.h` 中定义的 `uint32_t` 常量。
#[inline]
pub fn encode_sky_mode(kind: SkyEnvironmentKind) -> u32 {
    match kind {
        SkyEnvironmentKind::PhysicalSky => 0,
        SkyEnvironmentKind::StudioSoftbox => 1,
        SkyEnvironmentKind::None => 2,
    }
}

// ============================================================================
// 2. 子视角描述与完整 GPU 场景打包层 GpuPathTraceScenePacket
// ============================================================================

/// 单个子视角的矩形与相机基向量参数（供 `Single` / `Quad` / `SixView` 复用同一份 GPU 场景）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuSubViewCamera {
    pub ox: u32,
    pub oy: u32,
    pub width: u32,
    pub height: u32,
    pub cam_pos: [f32; 3],
    pub cam_right: [f32; 3],
    pub cam_up: [f32; 3],
    pub cam_forward: [f32; 3],
    pub fov_tan_half: f32,
    pub dof_radius: f32,
    pub focus_dist: f32,
    pub ortho_scale: f32,
}

impl GpuSubViewCamera {
    #[inline]
    pub(crate) fn from_view_camera(cam: &ViewCamera) -> Self {
        // fov_tan_half = (height * 0.5) / effective_focal_px，使标准透视公式与 CPU generate_ray 100% 像素一致
        let fov_tan_half = if cam.effective_focal_px > 1e-6 {
            (cam.height as f32 * 0.5) / cam.effective_focal_px
        } else {
            0.35
        };
        Self {
            ox: cam.ox,
            oy: cam.oy,
            width: cam.width,
            height: cam.height,
            cam_pos: cam.cam_origin.to_array(),
            cam_right: cam.right.to_array(),
            cam_up: cam.up.to_array(),
            cam_forward: cam.forward.to_array(),
            fov_tan_half,
            dof_radius: cam.lens_radius,
            focus_dist: cam.focus_distance,
            ortho_scale: 0.0,
        }
    }

    #[inline]
    pub fn rect(&self) -> [u32; 4] {
        [self.ox, self.oy, self.width, self.height]
    }
}

/// 已打包完毕、可直接上传至 4 端原生 GPU 或 WebGPU 的完整场景快照。
#[derive(Debug, Clone)]
pub struct GpuPathTraceScenePacket {
    pub uniforms: GpuPathTraceUniforms,
    pub bvh_nodes: Vec<GpuBvhNode>,
    pub triangles: Vec<GpuTriangle>,
    pub skin_rgba: Vec<u8>,
    pub skin_width: u32,
    pub skin_height: u32,
    pub env_rgba32f: Vec<f32>,
    pub env_width: u32,
    pub env_height: u32,
    pub scene_hash: u64,
    pub env_hash: u64,
    /// 各子视角相机参数（单视图 1 项，Quad 4 项，SixView 6 项）。
    pub sub_views: Vec<GpuSubViewCamera>,
    /// 多视图网格 `(cols, rows)`（单视图为 `None`）。
    pub grid_dims: Option<(u32, u32)>,
    base_fill_ratio: f64,
    base_fov_deg: f64,
    base_dof_aperture: f64,
}

impl GpuPathTraceScenePacket {
    /// 直接从已构建的 `ProgressiveBakeSession` 提取 BVH、三角形、皮肤纹理、HDR 环境贴图与相机参数，
    /// 确保 GPU 看到与 CPU 100% 一致的场景、相机与天空。
    pub fn from_session(session: &ProgressiveBakeSession) -> Self {
        let opts = *session.options();
        let bvh = session.bvh();

        let bvh_nodes: Vec<GpuBvhNode> = bvh
            .nodes
            .iter()
            .enumerate()
            .map(|(idx, node)| GpuBvhNode::from_cpu(idx, node))
            .collect();

        let triangles: Vec<GpuTriangle> = bvh
            .triangles
            .iter()
            .map(GpuTriangle::from_cpu)
            .collect();

        // 若模型未绑定皮肤纹理，提供 1×1 默认灰占位（与 CPU 无纹理默认线性色 [0.58, 0.60, 0.64] 对应 sRGB [200, 203, 209, 255]）
        // 并将 u_scale/v_scale 置 0，确保任意 UV 均命中有效像素且 GPU 无需创建 0×0 纹理。
        let (skin_rgba, skin_width, skin_height, u_scale, v_scale) =
            if let Some(tex) = session.texture() {
                if tex.width > 0 && tex.height > 0 && !tex.rgba.is_empty() {
                    (
                        tex.rgba.clone(),
                        tex.width,
                        tex.height,
                        tex.u_scale,
                        tex.v_scale,
                    )
                } else {
                    (vec![200, 203, 209, 255], 1, 1, 0.0, 0.0)
                }
            } else {
                (vec![200, 203, 209, 255], 1, 1, 0.0, 0.0)
            };

        let env = session.env_map();
        let (env_rgba32f, env_width, env_height) = if env.width > 0
            && env.height > 0
            && env.pixels.len() == env.width * env.height
        {
            let mut buf = Vec::with_capacity(env.pixels.len() * 4);
            for &[r, g, b] in &env.pixels {
                buf.push(r);
                buf.push(g);
                buf.push(b);
                buf.push(1.0);
            }
            (buf, env.width as u32, env.height as u32)
        } else {
            (vec![0.0, 0.0, 0.0, 1.0], 1, 1)
        };

        let mut lights = [GpuAreaLight::default(); GPU_MAX_AREA_LIGHTS];
        let light_count = env.lights.len().min(GPU_MAX_AREA_LIGHTS);
        for (dst, src) in lights.iter_mut().zip(env.lights.iter().take(light_count)) {
            let luma = src.irradiance.x * 0.2126
                + src.irradiance.y * 0.7152
                + src.irradiance.z * 0.0722;
            *dst = GpuAreaLight {
                dir: src.dir.to_array(),
                angular_radius: src.angular_radius,
                radiance: src.irradiance.to_array(),
                weight: luma.max(0.1),
            };
        }

        let sub_views: Vec<GpuSubViewCamera> = session
            .cameras()
            .iter()
            .map(GpuSubViewCamera::from_view_camera)
            .collect();

        let primary_cam = sub_views.first().copied().unwrap_or(GpuSubViewCamera {
            ox: 0,
            oy: 0,
            width: session.width(),
            height: session.height(),
            cam_pos: [0.0, 0.0, -48.0],
            cam_right: [1.0, 0.0, 0.0],
            cam_up: [0.0, 1.0, 0.0],
            cam_forward: [0.0, 0.0, 1.0],
            fov_tan_half: 0.344_327_6,
            dof_radius: 0.0,
            focus_dist: 48.0,
            ortho_scale: 0.0,
        });

        let is_multi_view = u32::from(sub_views.len() > 1);
        let uniforms = GpuPathTraceUniforms {
            width: primary_cam.width,
            height: primary_cam.height,
            sample_offset: 0,
            batch_samples: 1,
            total_samples: opts.samples,
            max_bounces: opts.max_bounces,
            seed: opts.seed,
            reset_accum: 1,
            cam_pos: primary_cam.cam_pos,
            fov_tan_half: primary_cam.fov_tan_half,
            cam_right: primary_cam.cam_right,
            dof_radius: primary_cam.dof_radius,
            cam_up: primary_cam.cam_up,
            focus_dist: primary_cam.focus_dist,
            cam_forward: primary_cam.cam_forward,
            ortho_scale: primary_cam.ortho_scale,
            tri_count: triangles.len() as u32,
            bvh_count: bvh_nodes.len() as u32,
            skin_width,
            skin_height,
            u_scale,
            v_scale,
            env_width,
            env_height,
            ground_y: session.ground_y(),
            ground_material: encode_ground_material(opts.ground_material),
            show_ground: u32::from(opts.show_ground),
            transparent_bg: u32::from(opts.transparent_background),
            sky_mode: encode_sky_mode(opts.sky_mode),
            atmosphere_density: opts.atmosphere_density as f32,
            extent: session.extent(),
            bevel_width: session.bevel_width(),
            surface_roughness: opts.surface_roughness as f32,
            surface_clearcoat: opts.surface_clearcoat as f32,
            surface_metallic: opts.surface_metallic as f32,
            edge_bevel: opts.edge_bevel as f32,
            bloom_strength: opts.bloom_strength as f32,
            brightness: opts.brightness as f32,
            contrast: opts.contrast as f32,
            denoise_enabled: u32::from(opts.denoise),
            light_count: light_count as u32,
            is_multi_view,
            view_index: 0,
            pad_l0: 0,
            lights,
        };

        let scene_hash = compute_scene_hash(
            &bvh_nodes,
            &triangles,
            &skin_rgba,
            skin_width,
            skin_height,
        );
        let env_hash = compute_env_hash(
            &env_rgba32f,
            env_width,
            env_height,
            &lights[..light_count],
        );

        let base_fill_ratio = match opts.view_mode {
            RenderViewMode::Single => SINGLE_VIEW_FILL_RATIO,
            RenderViewMode::Quad | RenderViewMode::SixView => GRID_VIEW_FILL_RATIO,
        };

        Self {
            uniforms,
            bvh_nodes,
            triangles,
            skin_rgba,
            skin_width,
            skin_height,
            env_rgba32f,
            env_width,
            env_height,
            scene_hash,
            env_hash,
            sub_views,
            grid_dims: session.grid_dims(),
            base_fill_ratio,
            base_fov_deg: opts.fov_deg,
            base_dof_aperture: opts.dof_aperture,
        }
    }

    /// 返回当前场景包含的子视角数（单视图为 1，Quad 为 4，SixView 为 6）。
    #[inline]
    pub fn sub_view_count(&self) -> usize {
        self.sub_views.len()
    }

    /// 返回指定子视角在完整输出帧中的像素矩形 `[ox, oy, width, height]`。
    #[inline]
    pub fn sub_view_rect(&self, view_index: usize) -> Option<[u32; 4]> {
        self.sub_views.get(view_index).map(GpuSubViewCamera::rect)
    }

    /// 为指定子视角（如 `Quad` / `SixView` 的某格）构造可直接提交给 GPU 的 `GpuPathTraceUniforms`。
    pub fn uniforms_for_sub_view(
        &self,
        view_index: usize,
        sample_offset: u32,
        batch_samples: u32,
        reset_accum: bool,
    ) -> Option<GpuPathTraceUniforms> {
        let cam = self.sub_views.get(view_index)?;
        let mut u = self.uniforms;
        u.width = cam.width;
        u.height = cam.height;
        u.sample_offset = sample_offset;
        u.batch_samples = batch_samples.max(1);
        u.reset_accum = u32::from(reset_accum);
        u.cam_pos = cam.cam_pos;
        u.fov_tan_half = cam.fov_tan_half;
        u.cam_right = cam.cam_right;
        u.dof_radius = cam.dof_radius;
        u.cam_up = cam.cam_up;
        u.focus_dist = cam.focus_dist;
        u.cam_forward = cam.cam_forward;
        u.ortho_scale = cam.ortho_scale;
        u.is_multi_view = u32::from(self.sub_views.len() > 1);
        u.view_index = view_index as u32;
        Some(u)
    }

    /// 按自定义相机轨道角 `(yaw, pitch, zoom)` 构造 `GpuPathTraceUniforms`（复用当前分辨率、FOV 与景深）。
    pub fn uniforms_for_orbit(
        &self,
        yaw: f64,
        pitch: f64,
        zoom: f64,
        sample_offset: u32,
        batch_samples: u32,
        reset_accum: bool,
    ) -> GpuPathTraceUniforms {
        self.uniforms_for_camera(
            self.uniforms.width,
            self.uniforms.height,
            yaw,
            pitch,
            zoom,
            self.base_fov_deg,
            self.base_dof_aperture,
            sample_offset,
            batch_samples,
            reset_accum,
        )
    }

    /// 按自定义分辨率与完整相机参数构造 `GpuPathTraceUniforms`（直接复用 CPU `ViewCamera::new`，确保 100% 像素对齐）。
    #[allow(clippy::too_many_arguments)]
    pub fn uniforms_for_camera(
        &self,
        width: u32,
        height: u32,
        yaw: f64,
        pitch: f64,
        zoom: f64,
        fov_deg: f64,
        dof_aperture: f64,
        sample_offset: u32,
        batch_samples: u32,
        reset_accum: bool,
    ) -> GpuPathTraceUniforms {
        let w = width.max(1);
        let h = height.max(1);
        let safe_yaw = if yaw.is_finite() { yaw } else { 0.0 };
        let safe_pitch = if pitch.is_finite() {
            pitch.clamp(-FRAC_PI_2, FRAC_PI_2)
        } else {
            0.0
        };
        let safe_zoom = if zoom.is_finite() {
            zoom.clamp(CAMERA_ZOOM_MIN, CAMERA_ZOOM_MAX)
        } else {
            1.0
        };
        let safe_fov = if fov_deg.is_finite() {
            fov_deg.clamp(18.0, 75.0)
        } else {
            38.0
        };
        let safe_dof = if dof_aperture.is_finite() {
            dof_aperture.clamp(0.0, 1.0)
        } else {
            0.0
        };

        let cpu_cam = ViewCamera::new(
            0,
            0,
            w,
            h,
            self.uniforms.extent as f64,
            self.base_fill_ratio,
            safe_yaw,
            safe_pitch,
            safe_zoom,
            safe_fov,
            safe_dof,
        );
        let gpu_cam = GpuSubViewCamera::from_view_camera(&cpu_cam);

        let mut u = self.uniforms;
        u.width = gpu_cam.width;
        u.height = gpu_cam.height;
        u.sample_offset = sample_offset;
        u.batch_samples = batch_samples.max(1);
        u.reset_accum = u32::from(reset_accum);
        u.cam_pos = gpu_cam.cam_pos;
        u.fov_tan_half = gpu_cam.fov_tan_half;
        u.cam_right = gpu_cam.cam_right;
        u.dof_radius = gpu_cam.dof_radius;
        u.cam_up = gpu_cam.cam_up;
        u.focus_dist = gpu_cam.focus_dist;
        u.cam_forward = gpu_cam.cam_forward;
        u.ortho_scale = gpu_cam.ortho_scale;
        u.is_multi_view = 0;
        u.view_index = 0;
        u
    }

    /// 根据更新后的 `PathTraceOptions` 刷新轻量渲染参数（不重建 BVH 或重传贴图）。
    pub fn apply_runtime_options(&mut self, opts: &PathTraceOptions) {
        self.uniforms.total_samples = opts.samples.clamp(1, 2048);
        self.uniforms.max_bounces = opts.max_bounces.clamp(1, 8);
        self.uniforms.seed = opts.seed;
        self.uniforms.ground_material = encode_ground_material(opts.ground_material);
        self.uniforms.show_ground = u32::from(opts.show_ground);
        self.uniforms.transparent_bg = u32::from(opts.transparent_background);
        self.uniforms.sky_mode = encode_sky_mode(opts.sky_mode);
        self.uniforms.atmosphere_density = opts.atmosphere_density.clamp(0.0, 1.0) as f32;
        self.uniforms.surface_roughness = opts.surface_roughness.clamp(0.05, 1.0) as f32;
        self.uniforms.surface_clearcoat = opts.surface_clearcoat.clamp(0.0, 1.0) as f32;
        self.uniforms.surface_metallic = opts.surface_metallic.clamp(0.0, 1.0) as f32;
        self.uniforms.edge_bevel = opts.edge_bevel.clamp(0.0, 1.0) as f32;
        self.uniforms.bloom_strength = opts.bloom_strength.clamp(0.0, 1.0) as f32;
        self.uniforms.brightness = opts.brightness.clamp(0.2, 3.0) as f32;
        self.uniforms.contrast = opts.contrast.clamp(0.0, 2.0) as f32;
        self.uniforms.denoise_enabled = u32::from(opts.denoise);
    }

    /// Uniform 块的零拷贝只读字节切片（304 bytes，供 WebGPU WASM 直接写入 `queue.writeBuffer`）。
    #[inline]
    pub fn uniforms_bytes(&self) -> &[u8] {
        self.uniforms.as_bytes()
    }

    /// BVH 节点数组的零拷贝只读字节切片（`bvh_nodes.len() * 32` bytes）。
    #[inline]
    pub fn bvh_nodes_bytes(&self) -> &[u8] {
        pod_slice_as_bytes(&self.bvh_nodes)
    }

    /// 三角形数组的零拷贝只读字节切片（`triangles.len() * 112` bytes）。
    #[inline]
    pub fn triangles_bytes(&self) -> &[u8] {
        pod_slice_as_bytes(&self.triangles)
    }

    /// HDR 环境贴图 RGBA32F 数组的零拷贝只读字节切片（`env_width * env_height * 16` bytes）。
    #[inline]
    pub fn env_rgba32f_bytes(&self) -> &[u8] {
        pod_slice_as_bytes(&self.env_rgba32f)
    }

    /// 将整包场景序列化为 16 字节对齐的紧凑二进制块（供 WebGPU WASM / Worker 一次性零解析传输）。
    ///
    /// 64 字节小端头布局：
    /// - `[0..4]`: `b"MRPT"` 魔数
    /// - `[4..8]`: `version: u32` (`1`)
    /// - `[8..16]`: `uniforms_offset: u32`, `uniforms_bytes: u32`
    /// - `[16..24]`: `bvh_offset: u32`, `bvh_bytes: u32`
    /// - `[24..32]`: `tris_offset: u32`, `tris_bytes: u32`
    /// - `[32..40]`: `skin_offset: u32`, `skin_bytes: u32`
    /// - `[40..48]`: `env_offset: u32`, `env_bytes: u32`
    /// - `[48..56]`: `scene_hash: u64`
    /// - `[56..64]`: `env_hash: u64`
    pub fn to_binary_blob(&self) -> Vec<u8> {
        let uniforms_bytes = self.uniforms_bytes();
        let bvh_bytes = self.bvh_nodes_bytes();
        let tris_bytes = self.triangles_bytes();
        let skin_bytes = self.skin_rgba.as_slice();
        let env_bytes = self.env_rgba32f_bytes();

        let uniforms_offset = align_up_16(GPU_SCENE_BLOB_HEADER_BYTES);
        let bvh_offset = align_up_16(uniforms_offset + uniforms_bytes.len());
        let tris_offset = align_up_16(bvh_offset + bvh_bytes.len());
        let skin_offset = align_up_16(tris_offset + tris_bytes.len());
        let env_offset = align_up_16(skin_offset + skin_bytes.len());
        let total_size = align_up_16(env_offset + env_bytes.len());

        let mut blob = vec![0u8; total_size];
        blob[0..4].copy_from_slice(&GPU_SCENE_BLOB_MAGIC);
        blob[4..8].copy_from_slice(&GPU_SCENE_BLOB_VERSION.to_le_bytes());
        blob[8..12].copy_from_slice(&(uniforms_offset as u32).to_le_bytes());
        blob[12..16].copy_from_slice(&(uniforms_bytes.len() as u32).to_le_bytes());
        blob[16..20].copy_from_slice(&(bvh_offset as u32).to_le_bytes());
        blob[20..24].copy_from_slice(&(bvh_bytes.len() as u32).to_le_bytes());
        blob[24..28].copy_from_slice(&(tris_offset as u32).to_le_bytes());
        blob[28..32].copy_from_slice(&(tris_bytes.len() as u32).to_le_bytes());
        blob[32..36].copy_from_slice(&(skin_offset as u32).to_le_bytes());
        blob[36..40].copy_from_slice(&(skin_bytes.len() as u32).to_le_bytes());
        blob[40..44].copy_from_slice(&(env_offset as u32).to_le_bytes());
        blob[44..48].copy_from_slice(&(env_bytes.len() as u32).to_le_bytes());
        blob[48..56].copy_from_slice(&self.scene_hash.to_le_bytes());
        blob[56..64].copy_from_slice(&self.env_hash.to_le_bytes());

        blob[uniforms_offset..uniforms_offset + uniforms_bytes.len()]
            .copy_from_slice(uniforms_bytes);
        blob[bvh_offset..bvh_offset + bvh_bytes.len()].copy_from_slice(bvh_bytes);
        blob[tris_offset..tris_offset + tris_bytes.len()].copy_from_slice(tris_bytes);
        blob[skin_offset..skin_offset + skin_bytes.len()].copy_from_slice(skin_bytes);
        blob[env_offset..env_offset + env_bytes.len()].copy_from_slice(env_bytes);

        blob
    }
}

#[inline]
fn align_up_16(n: usize) -> usize {
    (n + 15) & !15
}

#[inline]
fn pod_slice_as_bytes<T: Copy>(data: &[T]) -> &[u8] {
    let byte_len = data.len().saturating_mul(size_of::<T>());
    if byte_len == 0 {
        return &[];
    }
    // SAFETY: 仅用于 crate 内部无隐式填充的 #[repr(C)] POD 类型或基本数值类型。
    unsafe { slice::from_raw_parts(data.as_ptr().cast::<u8>(), byte_len) }
}

// ============================================================================
// 3. 确定性 FNV-1a 64-bit 场景与环境贴图哈希（用于 GPU 缓冲零重传缓存）
// ============================================================================

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

#[inline]
fn fnv1a_update(mut state: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        state ^= b as u64;
        state = state.wrapping_mul(FNV1A_PRIME);
    }
    state
}

fn compute_scene_hash(
    bvh_nodes: &[GpuBvhNode],
    triangles: &[GpuTriangle],
    skin_rgba: &[u8],
    skin_width: u32,
    skin_height: u32,
) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    h = fnv1a_update(h, &(bvh_nodes.len() as u64).to_le_bytes());
    h = fnv1a_update(h, &(triangles.len() as u64).to_le_bytes());
    h = fnv1a_update(h, &skin_width.to_le_bytes());
    h = fnv1a_update(h, &skin_height.to_le_bytes());
    h = fnv1a_update(h, pod_slice_as_bytes(bvh_nodes));
    h = fnv1a_update(h, pod_slice_as_bytes(triangles));
    h = fnv1a_update(h, skin_rgba);
    h
}

fn compute_env_hash(
    env_rgba32f: &[f32],
    env_width: u32,
    env_height: u32,
    lights: &[GpuAreaLight],
) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    h = fnv1a_update(h, &env_width.to_le_bytes());
    h = fnv1a_update(h, &env_height.to_le_bytes());
    h = fnv1a_update(h, &(lights.len() as u32).to_le_bytes());
    h = fnv1a_update(h, pod_slice_as_bytes(lights));
    h = fnv1a_update(h, pod_slice_as_bytes(env_rgba32f));
    h
}

// ============================================================================
// 4. 条件编译原生 C ABI 绑定与安全上下文 GpuPathTracerContext
// ============================================================================

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
mod native_ffi {
    use super::{GpuBvhNode, GpuPathTraceUniforms, GpuTriangle};
    use std::ffi::{c_char, c_void, CStr};

    unsafe extern "C" {
        fn misarin_gpu_pt_is_available() -> i32;
        fn misarin_gpu_pt_backend_name() -> *const c_char;
        fn misarin_gpu_pt_create_context() -> *mut c_void;
        fn misarin_gpu_pt_destroy_context(ctx: *mut c_void);
        fn misarin_gpu_pt_upload_scene(
            ctx: *mut c_void,
            nodes: *const GpuBvhNode,
            node_count: u32,
            tris: *const GpuTriangle,
            tri_count: u32,
            skin_rgba: *const u8,
            skin_w: u32,
            skin_h: u32,
            env_rgba32f: *const f32,
            env_w: u32,
            env_h: u32,
            scene_hash: u64,
            env_hash: u64,
        ) -> i32;
        fn misarin_gpu_pt_render_batch(
            ctx: *mut c_void,
            uniforms: *const GpuPathTraceUniforms,
            out_rgba8: *mut u8,
            out_bytes: u32,
        ) -> i32;
    }

    #[inline]
    pub(super) fn is_available() -> bool {
        // SAFETY: 纯查询函数，无指针参数。
        unsafe { misarin_gpu_pt_is_available() != 0 }
    }

    #[inline]
    pub(super) fn backend_name() -> &'static str {
        // SAFETY: 后端返回静态生命周期只读以 NUL 结尾的 ASCII 字符串常量。
        unsafe {
            let ptr = misarin_gpu_pt_backend_name();
            if ptr.is_null() {
                "None"
            } else {
                CStr::from_ptr(ptr).to_str().unwrap_or("None")
            }
        }
    }

    #[inline]
    pub(super) fn create_context() -> *mut c_void {
        // SAFETY: 分配并返回独立后端上下文句柄，失败返回 null。
        unsafe { misarin_gpu_pt_create_context() }
    }

    #[inline]
    pub(super) unsafe fn destroy_context(ctx: *mut c_void) {
        if !ctx.is_null() {
            // SAFETY: 由调用方保证 ctx 是 create_context 返回且仅释放一次的有效句柄。
            unsafe { misarin_gpu_pt_destroy_context(ctx) };
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) unsafe fn upload_scene(
        ctx: *mut c_void,
        nodes: *const GpuBvhNode,
        node_count: u32,
        tris: *const GpuTriangle,
        tri_count: u32,
        skin_rgba: *const u8,
        skin_w: u32,
        skin_h: u32,
        env_rgba32f: *const f32,
        env_w: u32,
        env_h: u32,
        scene_hash: u64,
        env_hash: u64,
    ) -> bool {
        // SAFETY: 所有指针与计数均已在 Rust 外层校验边界，ctx 由 &mut self 独占访问。
        unsafe {
            misarin_gpu_pt_upload_scene(
                ctx,
                nodes,
                node_count,
                tris,
                tri_count,
                skin_rgba,
                skin_w,
                skin_h,
                env_rgba32f,
                env_w,
                env_h,
                scene_hash,
                env_hash,
            ) != 0
        }
    }

    #[inline]
    pub(super) unsafe fn render_batch(
        ctx: *mut c_void,
        uniforms: *const GpuPathTraceUniforms,
        out_rgba8: *mut u8,
        out_bytes: u32,
    ) -> bool {
        // SAFETY: uniforms 与 out_rgba8 边界已在 Rust 外层严格校验，ctx 由 &mut self 独占访问。
        unsafe { misarin_gpu_pt_render_batch(ctx, uniforms, out_rgba8, out_bytes) != 0 }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod native_ffi {
    use super::{GpuBvhNode, GpuPathTraceUniforms, GpuTriangle};
    use std::ffi::c_void;
    use std::ptr;

    #[inline]
    pub(super) fn is_available() -> bool {
        false
    }

    #[inline]
    pub(super) fn backend_name() -> &'static str {
        "None"
    }

    #[inline]
    pub(super) fn create_context() -> *mut c_void {
        ptr::null_mut()
    }

    #[inline]
    pub(super) unsafe fn destroy_context(_ctx: *mut c_void) {}

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) unsafe fn upload_scene(
        _ctx: *mut c_void,
        _nodes: *const GpuBvhNode,
        _node_count: u32,
        _tris: *const GpuTriangle,
        _tri_count: u32,
        _skin_rgba: *const u8,
        _skin_w: u32,
        _skin_h: u32,
        _env_rgba32f: *const f32,
        _env_w: u32,
        _env_h: u32,
        _scene_hash: u64,
        _env_hash: u64,
    ) -> bool {
        false
    }

    #[inline]
    pub(super) unsafe fn render_batch(
        _ctx: *mut c_void,
        _uniforms: *const GpuPathTraceUniforms,
        _out_rgba8: *mut u8,
        _out_bytes: u32,
    ) -> bool {
        false
    }
}

/// 线程间可安全移交（`Send`）的原生 GPU 路径追踪上下文句柄，离开作用域时自动释放底层 GPU 资源。
pub struct GpuPathTracerContext {
    raw: *mut c_void,
}

// SAFETY: 每个 GpuPathTracerContext 独占其底层原生上下文句柄，且所有可变操作均通过 &mut self 串行访问。
unsafe impl Send for GpuPathTracerContext {}

impl GpuPathTracerContext {
    /// 查询当前平台原生 GPU 路径追踪后端是否可用。
    #[inline]
    pub fn is_available() -> bool {
        native_ffi::is_available()
    }

    /// 返回当前编译链接的原生 GPU 后端名称（`"Metal"` / `"Direct3D11"` / `"OpenGL43"` / `"None"`）。
    #[inline]
    pub fn backend_name() -> &'static str {
        native_ffi::backend_name()
    }

    /// 创建独立的原生 GPU 路径追踪上下文；若硬件不支持或初始化失败返回 `None`。
    pub fn new() -> Option<Self> {
        let raw = native_ffi::create_context();
        if raw.is_null() {
            None
        } else {
            Some(Self { raw })
        }
    }

    /// 上传场景 BVH、三角形、皮肤纹理与 HDR 环境贴图至 GPU（相同 `scene_hash`/`env_hash` 由后端自动跳过重复上传）。
    pub fn upload_scene(&mut self, packet: &GpuPathTraceScenePacket) -> bool {
        if self.raw.is_null() {
            return false;
        }
        let Ok(node_count) = u32::try_from(packet.bvh_nodes.len()) else {
            return false;
        };
        let Ok(tri_count) = u32::try_from(packet.triangles.len()) else {
            return false;
        };

        let expected_skin_bytes = (packet.skin_width as usize)
            .checked_mul(packet.skin_height as usize)
            .and_then(|n| n.checked_mul(4));
        if expected_skin_bytes.is_none_or(|need| packet.skin_rgba.len() < need) {
            return false;
        }

        let expected_env_floats = (packet.env_width as usize)
            .checked_mul(packet.env_height as usize)
            .and_then(|n| n.checked_mul(4));
        if expected_env_floats.is_none_or(|need| packet.env_rgba32f.len() < need) {
            return false;
        }

        let nodes_ptr = if node_count == 0 {
            std::ptr::null()
        } else {
            packet.bvh_nodes.as_ptr()
        };
        let tris_ptr = if tri_count == 0 {
            std::ptr::null()
        } else {
            packet.triangles.as_ptr()
        };
        let skin_ptr = if packet.skin_rgba.is_empty() {
            std::ptr::null()
        } else {
            packet.skin_rgba.as_ptr()
        };
        let env_ptr = if packet.env_rgba32f.is_empty() {
            std::ptr::null()
        } else {
            packet.env_rgba32f.as_ptr()
        };

        // SAFETY: 所有指针均与传入计数严格匹配且 self.raw 有效。
        unsafe {
            native_ffi::upload_scene(
                self.raw,
                nodes_ptr,
                node_count,
                tris_ptr,
                tri_count,
                skin_ptr,
                packet.skin_width,
                packet.skin_height,
                env_ptr,
                packet.env_width,
                packet.env_height,
                packet.scene_hash,
                packet.env_hash,
            )
        }
    }

    /// 执行一批次 GPU 蒙特卡洛路径追踪采样，并将后处理结果写回直通 RGBA8 缓冲 `out_rgba`。
    pub fn render_batch(
        &mut self,
        uniforms: &GpuPathTraceUniforms,
        out_rgba: &mut [u8],
    ) -> bool {
        if self.raw.is_null() || uniforms.width == 0 || uniforms.height == 0 {
            return false;
        }
        let Some(required_bytes) = (uniforms.width as usize)
            .checked_mul(uniforms.height as usize)
            .and_then(|n| n.checked_mul(4))
        else {
            return false;
        };
        if out_rgba.len() < required_bytes {
            return false;
        }
        let Ok(out_bytes_u32) = u32::try_from(required_bytes) else {
            return false;
        };

        // SAFETY: out_rgba 至少包含 required_bytes 字节且 self.raw 有效。
        unsafe {
            native_ffi::render_batch(
                self.raw,
                uniforms as *const GpuPathTraceUniforms,
                out_rgba.as_mut_ptr(),
                out_bytes_u32,
            )
        }
    }
}

impl Drop for GpuPathTracerContext {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: self.raw 仅在 Drop 中释放一次。
            unsafe { native_ffi::destroy_context(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}

/// 进程级持久化复用的原生 GPU 路径追踪上下文池（零重复初始化 / 零 Shader 重编）。
static SHARED_GPU_CTX: OnceLock<Mutex<Option<GpuPathTracerContext>>> = OnceLock::new();

/// 按目标像素量返回防 Windows DXGI/TDR 2 秒超时保护的单次 GPU Dispatch 采样批次上限。
///
/// - 4K 级高分辨率（`width * height >= 3_000_000`）：每批最多 `8` spp；
/// - 其余分辨率（1080p / QHD / 预览等）：每批最多 `16` spp。
#[inline]
pub fn gpu_safe_batch_spp(width: u32, height: u32) -> u32 {
    let pixels = (width as u64).saturating_mul(height as u64);
    if pixels >= 3_000_000 {
        8
    } else {
        16
    }
}

/// 在进程级共享 `GpuPathTracerContext` 上执行回调 `f`。
///
/// - 首次调用时惰性探测 `GpuPathTracerContext::is_available()` 并创建单个底层 Metal/D3D11/GL 上下文；
/// - 此后复用已编译的 Compute Pipeline 与显存池（离线导出/插入画布 0ms 冷启动）；
/// - 若当前平台不支持或驱动初始化失败，则缓存 `None` 并立即返回 `None`，由调用方无缝回退 CPU 路径追踪。
pub fn try_with_shared_gpu_context<R>(f: impl FnOnce(&mut GpuPathTracerContext) -> R) -> Option<R> {
    let cell = SHARED_GPU_CTX.get_or_init(|| {
        let ctx = if GpuPathTracerContext::is_available() {
            GpuPathTracerContext::new()
        } else {
            None
        };
        Mutex::new(ctx)
    });
    let mut guard = cell.lock().unwrap_or_else(|poison| poison.into_inner());
    let ctx = guard.as_mut()?;
    Some(f(ctx))
}

// ============================================================================
// 5. 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bedrock_model::{build_bedrock_model_mesh, BedrockGeometryModel};
    use crate::bedrock_renderer::TextureView;
    use glam::Vec3;
    use std::path::PathBuf;

    fn load_steve_mesh() -> crate::bedrock_model::BedrockModelMesh {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets/bedrock_models/armor_steve.json");
        let model = BedrockGeometryModel::from_file(path, None).unwrap();
        build_bedrock_model_mesh(model)
    }

    #[test]
    fn test_gpu_abi_struct_layout_and_native_stub() {
        assert_eq!(size_of::<GpuBvhNode>(), 32);
        assert_eq!(size_of::<GpuTriangle>(), 112);
        assert_eq!(size_of::<GpuAreaLight>(), 32);
        assert_eq!(size_of::<GpuPathTraceUniforms>(), 304);

        #[cfg(target_os = "macos")]
        assert_eq!(GpuPathTracerContext::backend_name(), "Metal");
        #[cfg(target_os = "windows")]
        assert_eq!(GpuPathTracerContext::backend_name(), "Direct3D11");
        #[cfg(target_os = "linux")]
        assert_eq!(GpuPathTracerContext::backend_name(), "OpenGL43");

        // Wave 1 占位期返回 false / None，待 Wave 2 填充完整 GPU Compute 实现
        if !GpuPathTracerContext::is_available() {
            assert!(GpuPathTracerContext::new().is_none());
        }
    }

    #[test]
    fn test_scene_packet_from_session_camera_bvh_and_binary_blob() {
        let base_mesh = load_steve_mesh();
        let skin = vec![200u8; 64 * 64 * 4];
        let tex = TextureView::new(&skin, 64, 64).unwrap();

        let opts = PathTraceOptions {
            width: 320,
            height: 180,
            yaw: 0.62,
            pitch: -0.22,
            zoom: 1.15,
            fov_deg: 40.0,
            dof_aperture: 0.15,
            samples: 32,
            ..Default::default()
        };

        let session =
            ProgressiveBakeSession::new(&base_mesh, Some(tex), None, None, &opts).unwrap();
        let packet = GpuPathTraceScenePacket::from_session(&session);

        assert!(!packet.bvh_nodes.is_empty());
        assert!(!packet.triangles.is_empty());
        assert_eq!(packet.uniforms.bvh_count as usize, packet.bvh_nodes.len());
        assert_eq!(packet.uniforms.tri_count as usize, packet.triangles.len());
        assert_eq!(packet.skin_width, 64);
        assert_eq!(packet.skin_height, 64);
        assert_eq!(packet.env_width, 512);
        assert_eq!(packet.env_height, 256);
        assert_eq!(packet.env_rgba32f.len(), 512 * 256 * 4);
        assert!(packet.uniforms.light_count >= 1);
        assert_ne!(packet.scene_hash, 0);
        assert_ne!(packet.env_hash, 0);

        // 验证 BVH 节点叶/内部编码完整性
        let mut leaf_tris = 0u32;
        for node in &packet.bvh_nodes {
            if node.is_leaf() {
                let first = node.left_or_first;
                let cnt = node.tri_count();
                assert!(cnt > 0);
                assert!((first + cnt) as usize <= packet.triangles.len());
                leaf_tris += cnt;
            } else {
                let left = node.left_or_first as usize;
                let right = node.right_child().unwrap() as usize;
                assert!(left < packet.bvh_nodes.len());
                assert!(right < packet.bvh_nodes.len());
            }
        }
        assert_eq!(leaf_tris as usize, packet.triangles.len());

        // 验证 GPU 相机公式与 CPU ViewCamera 逐像素完全一致
        let cpu_cam = &session.cameras()[0];
        let u = &packet.uniforms;
        let aspect = u.width as f32 / u.height as f32;
        for &(px, py) in &[(0.5f32, 0.5f32), (160.0, 90.0), (319.5, 179.5), (73.25, 141.75)] {
            let cpu_ndc_x = (px - cpu_cam.width as f32 * 0.5) / cpu_cam.effective_focal_px;
            let cpu_ndc_y = (cpu_cam.height as f32 * 0.5 - py) / cpu_cam.effective_focal_px;
            let cpu_dir = (cpu_cam.right * cpu_ndc_x + cpu_cam.up * cpu_ndc_y + cpu_cam.forward)
                .normalize();

            let sx = ((px / u.width as f32) * 2.0 - 1.0) * aspect * u.fov_tan_half;
            let sy = (1.0 - (py / u.height as f32) * 2.0) * u.fov_tan_half;
            let gpu_dir = (Vec3::from_array(u.cam_right) * sx
                + Vec3::from_array(u.cam_up) * sy
                + Vec3::from_array(u.cam_forward))
            .normalize();

            assert!(
                (cpu_dir - gpu_dir).length() < 1e-5,
                "GPU ray must match CPU ray at ({px},{py}): cpu={cpu_dir:?}, gpu={gpu_dir:?}"
            );
        }

        // 验证紧凑二进制块头与 16 字节对齐
        let blob = packet.to_binary_blob();
        assert_eq!(&blob[0..4], &GPU_SCENE_BLOB_MAGIC);
        assert_eq!(
            u32::from_le_bytes(blob[4..8].try_into().unwrap()),
            GPU_SCENE_BLOB_VERSION
        );
        let u_off = u32::from_le_bytes(blob[8..12].try_into().unwrap()) as usize;
        let u_len = u32::from_le_bytes(blob[12..16].try_into().unwrap()) as usize;
        assert_eq!(u_off % 16, 0);
        assert_eq!(u_len, size_of::<GpuPathTraceUniforms>());
        assert_eq!(&blob[u_off..u_off + u_len], packet.uniforms_bytes());

        // 验证自定义轨道相机接口
        let orb = packet.uniforms_for_orbit(1.2, -0.3, 1.4, 4, 8, false);
        assert_eq!(orb.sample_offset, 4);
        assert_eq!(orb.batch_samples, 8);
        assert_eq!(orb.reset_accum, 0);
        assert_ne!(orb.cam_pos, packet.uniforms.cam_pos);
    }

    #[test]
    fn test_scene_packet_multiview_six_view_uniforms() {
        let base_mesh = load_steve_mesh();
        let opts = PathTraceOptions {
            width: 160,
            height: 240,
            view_mode: RenderViewMode::SixView,
            ..Default::default()
        };
        let session = ProgressiveBakeSession::new(&base_mesh, None, None, None, &opts).unwrap();
        let packet = GpuPathTraceScenePacket::from_session(&session);

        assert_eq!(packet.sub_view_count(), 6);
        assert_eq!(packet.grid_dims, Some((2, 3)));
        assert_eq!(packet.skin_width, 1);
        assert_eq!(packet.skin_height, 1);
        for view_idx in 0..6 {
            let rect = packet.sub_view_rect(view_idx).unwrap();
            let u = packet.uniforms_for_sub_view(view_idx, 2, 4, false).unwrap();
            assert_eq!(u.width, rect[2]);
            assert_eq!(u.height, rect[3]);
            assert_eq!(u.is_multi_view, 1);
            assert_eq!(u.view_index, view_idx as u32);
            assert_eq!(u.sample_offset, 2);
            assert_eq!(u.batch_samples, 4);
            assert_eq!(u.reset_accum, 0);
        }
        assert!(packet.uniforms_for_sub_view(6, 0, 1, true).is_none());
    }

    #[test]
    fn test_gpu_end_to_end_single_water_mirror_and_six_view_bake() {
        use crate::bedrock_pathtracer::render_path_traced_bake;
        use std::sync::atomic::AtomicBool;

        assert_eq!(gpu_safe_batch_spp(1920, 1080), 16);
        assert_eq!(gpu_safe_batch_spp(3840, 2160), 8);

        let base_mesh = load_steve_mesh();
        let mut skin = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let i = (y * 64 + x) * 4;
                let c = if ((x / 4) + (y / 4)) % 2 == 0 {
                    [228, 168, 118, 255]
                } else {
                    [54, 124, 214, 255]
                };
                skin[i..i + 4].copy_from_slice(&c);
            }
        }
        let tex = TextureView::new(&skin, 64, 64).unwrap();

        #[cfg(target_os = "macos")]
        {
            assert!(
                GpuPathTracerContext::is_available(),
                "macOS Metal GPU path tracer should be available"
            );
            let reused_ok = try_with_shared_gpu_context(|ctx| !ctx.raw.is_null()).unwrap_or(false);
            assert!(reused_ok, "shared GPU context pool should lazily initialize");
            let second_ok = try_with_shared_gpu_context(|ctx| !ctx.raw.is_null()).unwrap_or(false);
            assert!(second_ok, "shared GPU context pool should reuse context");
        }

        // 1) 单视图 WaterMirror：验证 render_path_traced_bake（在有 GPU 时走 Metal/D3D11/GL）无黑屏且水面有清晰倒影变化
        let mut water_opts = PathTraceOptions::preset_sunrise_water(256, 144);
        water_opts.pitch = -0.24;
        water_opts.yaw = 0.45;
        water_opts.samples = 16;
        let (w, h, water_rgba) =
            render_path_traced_bake(&base_mesh, Some(tex), None, None, &water_opts).unwrap();
        assert_eq!((w, h), (256, 144));
        assert_eq!(water_rgba.len(), (w * h * 4) as usize);
        assert!(water_rgba.chunks_exact(4).all(|px| px[3] == 255));

        let non_black = water_rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 8 || px[1] > 8 || px[2] > 8)
            .count();
        assert!(
            non_black > (w * h) as usize / 2,
            "single-view WaterMirror GPU render must not be black, got {non_black} non-black pixels"
        );

        let mut water_min = u16::MAX;
        let mut water_max = 0u16;
        for y in (h * 72 / 100)..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                let luma = (water_rgba[off] as u16
                    + water_rgba[off + 1] as u16
                    + water_rgba[off + 2] as u16)
                    / 3;
                water_min = water_min.min(luma);
                water_max = water_max.max(luma);
            }
        }
        assert!(
            water_max > water_min + 15,
            "WaterMirror lower water band should show non-flat reflection variation (min={water_min}, max={water_max})"
        );

        // 2) 六视图 SixView：验证 6 格均有正确画面、正确尺寸与网格分隔线
        let six_opts = PathTraceOptions {
            width: 160,
            height: 240,
            view_mode: RenderViewMode::SixView,
            sky_mode: SkyEnvironmentKind::StudioSoftbox,
            show_clouds: false,
            show_ground: true,
            ground_material: GroundMaterialKind::StudioFloor,
            transparent_background: false,
            samples: 8,
            ..Default::default()
        };
        let (sw, sh, six_rgba) =
            render_path_traced_bake(&base_mesh, Some(tex), None, None, &six_opts).unwrap();
        assert_eq!((sw, sh), (160, 240));
        assert_eq!(six_rgba.len(), (sw * sh * 4) as usize);
        assert!(six_rgba.chunks_exact(4).all(|px| px[3] == 255));
        for row in 0..3u32 {
            for col in 0..2u32 {
                let mut min_l = u16::MAX;
                let mut max_l = 0u16;
                for y in (row * 80 + 2)..((row + 1) * 80 - 2) {
                    for x in (col * 80 + 2)..((col + 1) * 80 - 2) {
                        let off = ((y * sw + x) * 4) as usize;
                        let luma = (six_rgba[off] as u16
                            + six_rgba[off + 1] as u16
                            + six_rgba[off + 2] as u16)
                            / 3;
                        min_l = min_l.min(luma);
                        max_l = max_l.max(luma);
                    }
                }
                assert!(
                    max_l > min_l + 15,
                    "SixView GPU cell ({col},{row}) should render model contrast (min={min_l}, max={max_l})"
                );
            }
        }
        // 中央垂直分隔线（x = 80）应绘制统一网格色 [56, 60, 68, 255]
        let sep_off = ((120 * sw + 80) * 4) as usize;
        assert_eq!(&six_rgba[sep_off..sep_off + 4], &[56, 60, 68, 255]);

        // 3) ProgressiveBakeSession::render_samples_with_gpu 渐进增量累积与取消中断
        let mut gpu_ctx = if GpuPathTracerContext::is_available() {
            GpuPathTracerContext::new()
        } else {
            None
        };
        let mut prog_opts = PathTraceOptions::preset_sunrise_water(160, 96);
        prog_opts.samples = 24;
        let mut session =
            ProgressiveBakeSession::new(&base_mesh, Some(tex), None, None, &prog_opts).unwrap();
        assert!(session.render_samples_with_gpu(&mut gpu_ctx, 2, None));
        assert_eq!(session.accumulated_samples(), 2);
        assert!(session.render_samples_with_gpu(&mut gpu_ctx, 6, None));
        assert_eq!(session.accumulated_samples(), 8);
        assert!(session.render_samples_with_gpu(&mut gpu_ctx, 16, None));
        assert_eq!(session.accumulated_samples(), 24);
        let (pw, ph, prog_rgba) = session.resolve_rgba();
        assert_eq!((pw, ph), (160, 96));
        assert!(prog_rgba
            .chunks_exact(4)
            .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));

        let cancel = AtomicBool::new(true);
        assert!(!session.render_samples_with_gpu(&mut gpu_ctx, 8, Some(&cancel)));
        assert_eq!(session.accumulated_samples(), 24);
    }
}
