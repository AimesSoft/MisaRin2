//! 全 6 端原生 GPU Compute + CPU 回退双后端 1:1 布料物理求解器封装。
//!
//! - macOS / iOS : `Metal` (`native/gpu_cloth_metal.mm`)
//! - Windows     : `D3D11` (`native/gpu_cloth_d3d11.cpp`, `cs_5_0`, `<= 4` UAVs)
//! - Linux       : `OpenGL 4.3` (`native/gpu_cloth_gl.c`)
//! - Android     : `GLES 3.1` (`native/gpu_cloth_gles.c`)
//! - Web         : `WebGPU` (`cloth_wgsl.rs` `"MRCL"` v2 协议，无 WebGPU 时回退 WASM CPU)
//! - CPU 回退    : `CPU (Rayon)` (`solver_cpu.rs`)

use crate::handref::garment::cloth_wgsl::pack_cloth_webgpu_blob;
use crate::handref::garment::pattern::{ButtonClosure, ClothPattern};
use crate::handref::garment::solver_cpu::{
    BuiltClothTopology, COMPRESSED_GAP, COMPRESSION_COMPLIANCE, CONTACT_SLACK, ClothFastener,
    ClothStateSnapshot, ClothStepInput, CpuClothSolver, DEFAULT_SUBSTEPS, DriveMode, GRAVITY,
    GRIP_SPEED, GRIP_TRAVEL_LIMIT, INTERNAL_DAMPING, MAX_TRAVEL, PLACKET_GAP, RECOVERY_MAX,
    RELEASE_FORCE, RELEASE_STEPS, SHANK_LENGTH, SUBSTEP_DT, UNTANGLE_STEP, compute_bend_params,
    compute_drag, lead_carried_per_substep, support_carried_per_substep,
};
use crate::handref::garment::torso::{
    BOARD_DEPTH, BOARD_HEIGHT, BOARD_WIDTH, STOOL_RADIUS, STOOL_ROUND, STOOL_Z,
};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
use crate::handref::garment::torso::{BOARD_ROUND, BOARD_Z};
use glam::Vec3;
use std::collections::HashSet;
use std::f32::consts::SQRT_2;
use std::ffi::c_void;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
use std::ffi::{CStr, c_char};
use std::mem::{offset_of, size_of};

pub const GPU_CLOTH_GRID_TABLE_SIZE: u32 = 16384;

pub const GPU_CLOTH_FLAG_DIRECTIONAL: u32 = 1 << 0;
pub const GPU_CLOTH_FLAG_FOLLOW: u32 = 1 << 1;
pub const GPU_CLOTH_FLAG_DRIVE_GRAB: u32 = 1 << 2;
pub const GPU_CLOTH_FLAG_DRIVE_LIFT: u32 = 1 << 3;
pub const GPU_CLOTH_FLAG_WOVEN: u32 = 1 << 4;

const MIN_CONTACTS: u32 = 1 << 17;
const MIN_CROSSINGS: u32 = 1 << 12;

// ============================================================================
// 1. 与 native/gpu_cloth_abi.h 100% 逐字节锁死的 #[repr(C)] 结构
// ============================================================================

/// 256 bytes = 16 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothParams {
    pub gravity: [f32; 3],
    pub h: f32,

    pub drag: f32,
    pub tension: f32,
    pub compression: f32,
    pub bend_scale: f32,

    pub crease: f32,
    pub thickness: f32,
    pub friction: f32,
    pub floor_y: f32,

    pub internal_damping: f32,
    pub self_distance: f32,
    pub recovery: f32,
    pub grip_travel_limit: f32,

    pub stool_z: f32,
    pub stool_radius: f32,
    pub stool_round: f32,
    pub stool_from: f32,

    pub stool_to: f32,
    pub board_x: f32,
    pub board_y: f32,
    pub board_z: f32,

    pub board_round: f32,
    pub shank_length: f32,
    pub density: f32,
    pub release_force: f32,

    pub vertex_count: u32,
    pub edge_count: u32,
    pub hinge_count: u32,
    pub closure_count: u32,

    pub edge_group_count: u32,
    pub hinge_group_count: u32,
    pub collar_start: u32,
    pub substeps: u32,

    pub cell_size: f32,
    pub grid_table_size: u32,
    pub self_collision_enabled: u32,
    pub has_floor: u32,

    pub release_step: f32,
    pub release_steps: f32,
    pub stretch_iters: u32,
    pub substep_index: u32,

    pub grip_goal: [f32; 3],
    pub grip_count: u32,

    pub slack: f32,
    pub untangle: f32,
    pub longest_edge: f32,
    pub travel: f32,

    pub search_interval: f32,
    pub vertex_cell: f32,
    pub face_cell: f32,
    pub edge_cell: f32,

    pub placket_gap: f32,
    pub compressed_gap: f32,
    pub face_count: u32,
    pub pull_count: u32,

    pub weave_count: u32,
    pub contact_capacity: u32,
    pub crossing_capacity: u32,
    pub sim_flags: u32,
}

/// 32 bytes = 2 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothEdge {
    pub v0: u32,
    pub v1: u32,
    pub opp0: u32,
    pub opp1: u32,
    pub rest_len: f32,
    pub inv_mass0: f32,
    pub inv_mass1: f32,
    pub stiffness: f32,
}

/// 32 bytes = 2 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothHinge {
    pub e0: u32,
    pub e1: u32,
    pub w0: u32,
    pub w1: u32,
    pub compliance_ratio: f32,
    pub yield_mult: f32,
    pub rest_angle: f32,
    pub pad0: f32,
}

/// 64 bytes = 4 × float4（机织正交各向异性三角形单元，对齐 `weave.wgsl` `Element`）
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothWeaveElement {
    pub v0: u32,
    pub v1: u32,
    pub v2: u32,
    pub lambda_u: f32,
    pub du: [f32; 3],
    pub lambda_v: f32,
    pub dv: [f32; 3],
    pub lambda_s: f32,
    pub alpha: [f32; 4],
}

/// 32 bytes = 2 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothClosure {
    pub button_v: u32,
    pub eye_v: u32,
    pub left_v: u32,
    pub right_v: u32,
    pub down_v: u32,
    pub up_v: u32,
    pub slot_half: f32,
    pub slot_radius: f32,
}

/// 16 bytes = 1 × uint4（已解开纽扣拨开对，对齐 `button.wgsl` `pulls`）
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuClothButtonPull {
    pub eye_v: u32,
    pub button_v: u32,
    pub eye_edge_v: u32,
    pub button_edge_v: u32,
}

/// 32 bytes = 2 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothPlane {
    pub normal: [f32; 3],
    pub offset: f32,
    pub sweep: [f32; 3],
    pub active: f32,
}

/// 16 bytes = 1 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothGroup {
    pub start: u32,
    pub count: u32,
    pub pad0: u32,
    pub pad1: u32,
}

/// 80 bytes = 5 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothVertexDyn {
    pub anchor: [f32; 3],
    pub backstop: f32,
    pub anchor_normal: [f32; 3],
    pub leash: f32,
    pub carried: [f32; 3],
    pub pad0: f32,
    pub slide: [f32; 3],
    pub pad1: f32,
    pub push: [f32; 3],
    pub pad2: f32,
}

/// 16 bytes = 1 × float4
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuClothGripItem {
    pub vertex_idx: u32,
    pub weight: f32,
    pub pad0: u32,
    pub pad1: u32,
}

// 编译期静态断言：与 native/gpu_cloth_abi.h 100% 逐字节对齐
const _: () = assert!(size_of::<GpuClothParams>() == 256);
const _: () = assert!(size_of::<GpuClothEdge>() == 32);
const _: () = assert!(size_of::<GpuClothHinge>() == 32);
const _: () = assert!(size_of::<GpuClothWeaveElement>() == 64);
const _: () = assert!(size_of::<GpuClothClosure>() == 32);
const _: () = assert!(size_of::<GpuClothButtonPull>() == 16);
const _: () = assert!(size_of::<GpuClothPlane>() == 32);
const _: () = assert!(size_of::<GpuClothGroup>() == 16);
const _: () = assert!(size_of::<GpuClothVertexDyn>() == 80);
const _: () = assert!(size_of::<GpuClothGripItem>() == 16);

const _: () = assert!(offset_of!(GpuClothParams, drag) == 16);
const _: () = assert!(offset_of!(GpuClothParams, crease) == 32);
const _: () = assert!(offset_of!(GpuClothParams, stool_z) == 64);
const _: () = assert!(offset_of!(GpuClothParams, vertex_count) == 112);
const _: () = assert!(offset_of!(GpuClothParams, grip_goal) == 176);
const _: () = assert!(offset_of!(GpuClothParams, slack) == 192);
const _: () = assert!(offset_of!(GpuClothParams, search_interval) == 208);
const _: () = assert!(offset_of!(GpuClothParams, placket_gap) == 224);
const _: () = assert!(offset_of!(GpuClothParams, weave_count) == 240);

const _: () = assert!(offset_of!(GpuClothWeaveElement, lambda_u) == 12);
const _: () = assert!(offset_of!(GpuClothWeaveElement, du) == 16);
const _: () = assert!(offset_of!(GpuClothWeaveElement, dv) == 32);
const _: () = assert!(offset_of!(GpuClothWeaveElement, alpha) == 48);

// ============================================================================
// 2. 平台条件 FFI 绑定
// ============================================================================

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
unsafe extern "C" {
    fn misarin_gpu_cloth_is_available() -> i32;
    fn misarin_gpu_cloth_backend_name() -> *const c_char;
    fn misarin_gpu_cloth_create_context() -> *mut c_void;
    fn misarin_gpu_cloth_destroy_context(ctx: *mut c_void);
    fn misarin_gpu_cloth_upload_mesh(
        ctx: *mut c_void,
        pos_inv_mass_xyzw: *const f32,
        vel_xyz0: *const f32,
        rest_pos_xyzw: *const f32,
        vertex_count: u32,
        faces_xyzw: *const u32,
        face_count: u32,
        edges: *const GpuClothEdge,
        edge_count: u32,
        edge_groups: *const GpuClothGroup,
        edge_group_count: u32,
        hinges: *const GpuClothHinge,
        hinge_count: u32,
        hinge_groups: *const GpuClothGroup,
        hinge_group_count: u32,
        weave_elements: *const GpuClothWeaveElement,
        weave_count: u32,
        weave_groups: *const GpuClothGroup,
        weave_group_count: u32,
        closures: *const GpuClothClosure,
        closure_count: u32,
        button_pulls: *const GpuClothButtonPull,
        pull_count: u32,
        grounded: u32,
    ) -> i32;
    fn misarin_gpu_cloth_upload_state(
        ctx: *mut c_void,
        pos_inv_mass_xyzw: *const f32,
        vel_xyz0: *const f32,
        vertex_count: u32,
    ) -> i32;
    fn misarin_gpu_cloth_step(
        ctx: *mut c_void,
        params: *const GpuClothParams,
        vertex_dyn: *const GpuClothVertexDyn,
        planes: *const GpuClothPlane,
        grip_items: *const GpuClothGripItem,
        grip_count: u32,
        substeps: u32,
        out_positions_xyz: *mut f32,
        out_velocities_xyz: *mut f32,
        out_touched: *mut u8,
    ) -> i32;
}

/// 探测本机原生 GPU Compute 布料后端是否可用。
pub fn is_native_gpu_cloth_available() -> bool {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    ))]
    {
        unsafe { misarin_gpu_cloth_is_available() != 0 }
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    )))]
    {
        false
    }
}

/// 返回本机编译链接的原生 GPU Compute 后端名称（如 `"Metal"`, `"D3D11"`, `"OpenGL 4.3"`, `"GLES 3.1"`, `"WebGPU"`）。
pub fn native_gpu_cloth_backend_name() -> &'static str {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    ))]
    {
        unsafe {
            let ptr = misarin_gpu_cloth_backend_name();
            if ptr.is_null() {
                "Unknown"
            } else {
                CStr::from_ptr(ptr).to_str().unwrap_or("Unknown")
            }
        }
    }
    #[cfg(target_family = "wasm")]
    {
        "WebGPU"
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android",
        target_family = "wasm"
    )))]
    {
        "CPU (Rayon)"
    }
}

// ============================================================================
// 3. 安全原生 GPU 上下文与统一双后端封装
// ============================================================================

struct RawGpuClothHandle {
    ptr: *mut c_void,
}

unsafe impl Send for RawGpuClothHandle {}

impl Drop for RawGpuClothHandle {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "windows",
                target_os = "linux",
                target_os = "android"
            ))]
            unsafe {
                misarin_gpu_cloth_destroy_context(self.ptr);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

/// 统一双后端布料求解器：优先原生 GPU Compute，不可用或任意出错时自动无缝回退 Rayon CPU。
pub struct UnifiedClothSolver {
    gpu: Option<RawGpuClothHandle>,
    cpu: CpuClothSolver,
    backend_name: &'static str,

    inv_mass: Vec<f32>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    leash: Vec<f32>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    backstop: Vec<f32>,
    collar_start: u32,
    grounded: bool,

    gpu_faces: Vec<[u32; 4]>,
    gpu_edges: Vec<GpuClothEdge>,
    gpu_edge_groups: Vec<GpuClothGroup>,
    gpu_hinges: Vec<GpuClothHinge>,
    gpu_hinge_groups: Vec<GpuClothGroup>,
    gpu_weave_elements: Vec<GpuClothWeaveElement>,
    gpu_weave_groups: Vec<GpuClothGroup>,
    gpu_closures: Vec<GpuClothClosure>,
    gpu_button_pulls: Vec<GpuClothButtonPull>,
    all_fasteners: Vec<ClothFastener>,
    uploaded_closure_mask: u8,

    density: f32,
    stretch_compliance: f32,
    compression_compliance: f32,
    rigidity: f32,
    sharpness: f32,
    thickness: f32,
    friction: f32,
    damping: f32,
    self_distance: f32,

    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    carried_scratch: Vec<[f32; 3]>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    dyn_scratch: Vec<GpuClothVertexDyn>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    planes_scratch: Vec<GpuClothPlane>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    grip_scratch: Vec<GpuClothGripItem>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    out_pos_flat: Vec<f32>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    out_vel_flat: Vec<f32>,
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )),
        allow(dead_code)
    )]
    out_touched_raw: Vec<u8>,
}

impl UnifiedClothSolver {
    /// 创建自动探测后端的布料求解器（优先原生 GPU，否则自动回退 Rayon CPU，保持既有签名）。
    pub fn new(pattern: &ClothPattern, initial_unbuttoned: u8) -> Self {
        Self::new_with_preference(pattern, initial_unbuttoned, true)
    }

    /// 创建纯 CPU（Rayon）求解器（供单元测试与对比验证使用）。
    pub fn new_cpu_only(pattern: &ClothPattern, initial_unbuttoned: u8) -> Self {
        Self::new_with_preference(pattern, initial_unbuttoned, false)
    }

    fn new_with_preference(
        pattern: &ClothPattern,
        initial_unbuttoned: u8,
        prefer_gpu: bool,
    ) -> Self {
        let mut cpu = CpuClothSolver::new(pattern);
        cpu.sync_legacy_unbuttoned(initial_unbuttoned);
        let n = pattern.rest_positions.len();

        let gpu_faces: Vec<[u32; 4]> = cpu
            .faces_slice()
            .iter()
            .map(|&f| [f[0], f[1], f[2], 0])
            .collect();
        let gpu_edges: Vec<GpuClothEdge> = cpu
            .edges_slice()
            .iter()
            .map(|e| GpuClothEdge {
                v0: e.v0,
                v1: e.v1,
                opp0: e.opp0,
                opp1: e.opp1,
                rest_len: e.rest_len,
                inv_mass0: e.inv_mass0,
                inv_mass1: e.inv_mass1,
                stiffness: e.stiffness,
            })
            .collect();
        let gpu_edge_groups: Vec<GpuClothGroup> = pattern
            .edge_groups
            .iter()
            .map(|g| GpuClothGroup {
                start: g.start as u32,
                count: g.count as u32,
                pad0: 0,
                pad1: 0,
            })
            .collect();
        let gpu_hinges: Vec<GpuClothHinge> = pattern
            .hinges
            .iter()
            .map(|h| GpuClothHinge {
                e0: h.e0,
                e1: h.e1,
                w0: h.w0,
                w1: h.w1,
                compliance_ratio: h.compliance_ratio,
                yield_mult: h.yield_mult,
                rest_angle: h.rest_angle,
                pad0: 0.0,
            })
            .collect();
        let gpu_hinge_groups: Vec<GpuClothGroup> = pattern
            .hinge_groups
            .iter()
            .map(|g| GpuClothGroup {
                start: g.start as u32,
                count: g.count as u32,
                pad0: 0,
                pad1: 0,
            })
            .collect();
        let closures = pattern.active_closures(initial_unbuttoned);
        let gpu_closures = encode_closures(&closures);
        let gpu_button_pulls = encode_pulls(cpu.open_pulls_slice());
        let grounded = cpu.is_grounded();

        Self::finish_init(
            cpu,
            n,
            pattern.inv_mass.clone(),
            pattern.leash.clone(),
            pattern.backstop.clone(),
            pattern.collar_start as u32,
            grounded,
            gpu_faces,
            gpu_edges,
            gpu_edge_groups,
            gpu_hinges,
            gpu_hinge_groups,
            Vec::new(),
            Vec::new(),
            gpu_closures,
            gpu_button_pulls,
            Vec::new(),
            initial_unbuttoned,
            pattern.fabric.density,
            pattern.fabric.stretch_compliance,
            COMPRESSION_COMPLIANCE.max(pattern.fabric.compression_compliance),
            pattern.fabric.rigidity,
            pattern.fabric.sharpness,
            pattern.fabric.thickness,
            pattern.fabric.friction,
            pattern.fabric.damping,
            pattern.self_distance,
            prefer_gpu,
        )
    }

    /// 从 1:1 `BuiltClothTopology` 创建自动探测后端的布料求解器（支持机织 `Weave`、经向受压分解与完整门襟拓扑）。
    pub fn from_built_topology(topo: &BuiltClothTopology) -> Self {
        Self::from_built_topology_with_preference(topo, true)
    }

    /// 从 1:1 `BuiltClothTopology` 创建纯 CPU 求解器（供测试与对照使用）。
    pub fn from_built_topology_cpu_only(topo: &BuiltClothTopology) -> Self {
        Self::from_built_topology_with_preference(topo, false)
    }

    pub fn from_built_topology_with_preference(
        topo: &BuiltClothTopology,
        prefer_gpu: bool,
    ) -> Self {
        let cpu = CpuClothSolver::from_built_topology(topo);
        let n = topo.positions.len();

        let gpu_faces: Vec<[u32; 4]> = topo.faces.iter().map(|&f| [f[0], f[1], f[2], 0]).collect();
        let gpu_edges: Vec<GpuClothEdge> = topo
            .edges
            .iter()
            .map(|e| GpuClothEdge {
                v0: e.v0,
                v1: e.v1,
                opp0: e.opp0,
                opp1: e.opp1,
                rest_len: e.rest_len,
                inv_mass0: e.inv_mass0,
                inv_mass1: e.inv_mass1,
                stiffness: e.stiffness,
            })
            .collect();
        let gpu_edge_groups: Vec<GpuClothGroup> = topo
            .edge_groups
            .iter()
            .map(|g| GpuClothGroup {
                start: g.start as u32,
                count: g.count as u32,
                pad0: 0,
                pad1: 0,
            })
            .collect();
        let gpu_hinges: Vec<GpuClothHinge> = topo
            .hinges
            .iter()
            .map(|h| GpuClothHinge {
                e0: h.e0,
                e1: h.e1,
                w0: h.w0,
                w1: h.w1,
                compliance_ratio: h.compliance_ratio,
                yield_mult: h.yield_mult,
                rest_angle: h.rest_angle,
                pad0: 0.0,
            })
            .collect();
        let gpu_hinge_groups: Vec<GpuClothGroup> = topo
            .hinge_groups
            .iter()
            .map(|g| GpuClothGroup {
                start: g.start as u32,
                count: g.count as u32,
                pad0: 0,
                pad1: 0,
            })
            .collect();
        let gpu_weave_elements: Vec<GpuClothWeaveElement> = topo
            .weave_elements
            .iter()
            .map(|w| GpuClothWeaveElement {
                v0: w.ids[0],
                v1: w.ids[1],
                v2: w.ids[2],
                lambda_u: 0.0,
                du: w.du,
                lambda_v: 0.0,
                dv: w.dv,
                lambda_s: 0.0,
                alpha: w.alpha,
            })
            .collect();
        let gpu_weave_groups: Vec<GpuClothGroup> = topo
            .weave_groups
            .iter()
            .map(|g| GpuClothGroup {
                start: g.start as u32,
                count: g.count as u32,
                pad0: 0,
                pad1: 0,
            })
            .collect();

        let open_set: HashSet<u32> = topo.open_buttons.iter().copied().collect();
        let active_closures: Vec<ButtonClosure> = topo
            .fasteners
            .iter()
            .enumerate()
            .filter(|(_, f)| !open_set.contains(&f.button))
            .map(|(i, f)| f.to_button_closure(i))
            .collect();
        let gpu_closures = encode_closures(&active_closures);
        let gpu_button_pulls = encode_pulls(cpu.open_pulls_slice());

        Self::finish_init(
            cpu,
            n,
            topo.inv_mass.clone(),
            topo.leash.clone(),
            topo.backstop.clone(),
            topo.collar_start as u32,
            topo.grounded,
            gpu_faces,
            gpu_edges,
            gpu_edge_groups,
            gpu_hinges,
            gpu_hinge_groups,
            gpu_weave_elements,
            gpu_weave_groups,
            gpu_closures,
            gpu_button_pulls,
            topo.fasteners.clone(),
            0,
            topo.fabric.density,
            topo.fabric.stretch_compliance.unwrap_or(0.0),
            topo.fabric.compression_compliance,
            topo.fabric.rigidity,
            topo.fabric.sharpness,
            topo.fabric.thickness,
            topo.fabric.friction,
            topo.fabric.damping,
            topo.self_distance,
            prefer_gpu,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_init(
        cpu: CpuClothSolver,
        n: usize,
        inv_mass: Vec<f32>,
        leash: Vec<f32>,
        backstop: Vec<f32>,
        collar_start: u32,
        grounded: bool,
        gpu_faces: Vec<[u32; 4]>,
        gpu_edges: Vec<GpuClothEdge>,
        gpu_edge_groups: Vec<GpuClothGroup>,
        gpu_hinges: Vec<GpuClothHinge>,
        gpu_hinge_groups: Vec<GpuClothGroup>,
        gpu_weave_elements: Vec<GpuClothWeaveElement>,
        gpu_weave_groups: Vec<GpuClothGroup>,
        gpu_closures: Vec<GpuClothClosure>,
        gpu_button_pulls: Vec<GpuClothButtonPull>,
        all_fasteners: Vec<ClothFastener>,
        uploaded_closure_mask: u8,
        density: f32,
        stretch_compliance: f32,
        compression_compliance: f32,
        rigidity: f32,
        sharpness: f32,
        thickness: f32,
        friction: f32,
        damping: f32,
        self_distance: f32,
        prefer_gpu: bool,
    ) -> Self {
        #[cfg_attr(
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "windows",
                target_os = "linux",
                target_os = "android"
            )),
            allow(unused_mut)
        )]
        let mut solver = Self {
            gpu: None,
            cpu,
            backend_name: "CPU (Rayon)",
            inv_mass,
            leash,
            backstop,
            collar_start,
            grounded,
            gpu_faces,
            gpu_edges,
            gpu_edge_groups,
            gpu_hinges,
            gpu_hinge_groups,
            gpu_weave_elements,
            gpu_weave_groups,
            gpu_closures,
            gpu_button_pulls,
            all_fasteners,
            uploaded_closure_mask,
            density,
            stretch_compliance,
            compression_compliance,
            rigidity,
            sharpness,
            thickness,
            friction,
            damping,
            self_distance,
            carried_scratch: vec![[0.0; 3]; n],
            dyn_scratch: vec![GpuClothVertexDyn::default(); n],
            planes_scratch: vec![GpuClothPlane::default(); n],
            grip_scratch: Vec::new(),
            out_pos_flat: vec![0.0; n * 3],
            out_vel_flat: vec![0.0; n * 3],
            out_touched_raw: vec![0u8; n],
        };

        if prefer_gpu && is_native_gpu_cloth_available() {
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "windows",
                target_os = "linux",
                target_os = "android"
            ))]
            {
                let ptr = unsafe { misarin_gpu_cloth_create_context() };
                if !ptr.is_null() {
                    solver.gpu = Some(RawGpuClothHandle { ptr });
                    if solver.upload_full_mesh_to_gpu() {
                        solver.backend_name = native_gpu_cloth_backend_name();
                    } else {
                        solver.gpu = None;
                        solver.backend_name = "CPU (Rayon)";
                    }
                }
            }
        }
        solver
    }

    pub fn active_backend_name(&self) -> &'static str {
        self.backend_name
    }

    pub fn is_using_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    pub fn positions(&self) -> &[[f32; 3]] {
        &self.cpu.positions
    }

    pub fn velocities(&self) -> &[[f32; 3]] {
        &self.cpu.velocities
    }

    /// 返回各顶点本步是否接触人台、支撑面或自碰撞（供 `ClothSurface::update` 防穿模细分使用）。
    pub fn touched(&self) -> &[bool] {
        self.cpu.touched()
    }

    /// 返回各顶点接触的人台基本形位掩码。
    pub fn touched_masks(&self) -> &[u32] {
        self.cpu.touched_masks()
    }

    pub fn contact_travel(&self, duration: f32) -> f32 {
        self.cpu.contact_travel(duration)
    }

    pub fn overstretched(&self, limit: f32) -> bool {
        self.cpu.overstretched(limit)
    }

    pub fn still_moving(&self, dt: f32) -> bool {
        self.cpu.still_moving(dt)
    }

    pub fn update_fabric_tuning(&mut self, rigidity: f32, sharpness: f32) {
        self.rigidity = rigidity;
        self.sharpness = sharpness;
        self.cpu.update_fabric_tuning(rigidity, sharpness);
    }

    // ------------------------------------------------------------------------
    // 站姿快照与状态同步（CPU + GPU 显存同步）
    // ------------------------------------------------------------------------

    pub fn save_standing(&self) -> ClothStateSnapshot {
        self.cpu.save_standing()
    }

    pub fn restore_standing(&mut self, snap: &ClothStateSnapshot) {
        self.cpu.restore_standing(snap);
        self.sync_state_only_to_gpu();
    }

    pub fn reset_velocities(&mut self, stool: f32) {
        self.cpu.reset_velocities(stool);
        self.sync_state_only_to_gpu();
    }

    pub fn reset(&mut self, stool: f32, dressed: bool) {
        self.cpu.reset(stool, dressed);
        self.sync_state_only_to_gpu();
    }

    pub fn set_positions(&mut self, pos: &[[f32; 3]]) {
        self.cpu.set_positions(pos);
        self.sync_state_only_to_gpu();
    }

    pub fn set_state(&mut self, positions: &[[f32; 3]], velocities: Option<&[[f32; 3]]>) {
        self.cpu.set_state(positions, velocities);
        self.sync_state_only_to_gpu();
    }

    /// 当衬衫纽扣解开状态变化时同步 CPU & GPU 纽扣闭合与解扣拨开缓冲（旧版位掩码接口）。
    pub fn sync_closures(&mut self, unbuttoned_mask: u8, active_closures: &[ButtonClosure]) {
        if self.uploaded_closure_mask == unbuttoned_mask {
            return;
        }
        self.uploaded_closure_mask = unbuttoned_mask;
        self.cpu.sync_legacy_unbuttoned(unbuttoned_mask);
        self.gpu_closures = encode_closures(active_closures);
        self.gpu_button_pulls = encode_pulls(self.cpu.open_pulls_slice());
        if self.gpu.is_some() && !self.upload_full_mesh_to_gpu() {
            self.gpu = None;
            self.backend_name = "CPU (Rayon)";
        }
    }

    /// 当 1:1 `BuiltClothTopology` 模式下解开纽扣集合变化时同步闭合与拨开缓冲。
    pub fn sync_open_buttons(&mut self, open_buttons: &[u32]) {
        self.cpu.sync_open_buttons(open_buttons);
        let open_set: HashSet<u32> = open_buttons.iter().copied().collect();
        let active: Vec<ButtonClosure> = self
            .all_fasteners
            .iter()
            .enumerate()
            .filter(|(_, f)| !open_set.contains(&f.button))
            .map(|(i, f)| f.to_button_closure(i))
            .collect();
        self.gpu_closures = encode_closures(&active);
        self.gpu_button_pulls = encode_pulls(self.cpu.open_pulls_slice());
        if self.gpu.is_some() && !self.upload_full_mesh_to_gpu() {
            self.gpu = None;
            self.backend_name = "CPU (Rayon)";
        }
    }

    fn sync_state_only_to_gpu(&mut self) {
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        ))]
        if let Some(ref handle) = self.gpu {
            let n = self.cpu.positions.len();
            let mut pos4 = Vec::with_capacity(n * 4);
            let mut vel4 = Vec::with_capacity(n * 4);
            for i in 0..n {
                let p = self.cpu.positions[i];
                let v = self.cpu.velocities[i];
                pos4.extend_from_slice(&[p[0], p[1], p[2], self.inv_mass[i]]);
                vel4.extend_from_slice(&[v[0], v[1], v[2], 0.0]);
            }
            let ok = unsafe {
                misarin_gpu_cloth_upload_state(handle.ptr, pos4.as_ptr(), vel4.as_ptr(), n as u32)
            };
            if ok == 0 {
                self.gpu = None;
                self.backend_name = "CPU (Rayon)";
            }
        }
    }

    fn upload_full_mesh_to_gpu(&self) -> bool {
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        ))]
        {
            let Some(ref handle) = self.gpu else {
                return false;
            };
            let n = self.cpu.positions.len();
            let mut pos4 = Vec::with_capacity(n * 4);
            let mut vel4 = Vec::with_capacity(n * 4);
            for i in 0..n {
                let p = self.cpu.positions[i];
                let v = self.cpu.velocities[i];
                pos4.extend_from_slice(&[p[0], p[1], p[2], self.inv_mass[i]]);
                vel4.extend_from_slice(&[v[0], v[1], v[2], 0.0]);
            }
            let rest_pos = self.cpu.rest_pos_slice();
            let ok = unsafe {
                misarin_gpu_cloth_upload_mesh(
                    handle.ptr,
                    pos4.as_ptr(),
                    vel4.as_ptr(),
                    rest_pos.as_ptr().cast::<f32>(),
                    n as u32,
                    if self.gpu_faces.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_faces.as_ptr().cast::<u32>()
                    },
                    self.gpu_faces.len() as u32,
                    if self.gpu_edges.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_edges.as_ptr()
                    },
                    self.gpu_edges.len() as u32,
                    if self.gpu_edge_groups.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_edge_groups.as_ptr()
                    },
                    self.gpu_edge_groups.len() as u32,
                    if self.gpu_hinges.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_hinges.as_ptr()
                    },
                    self.gpu_hinges.len() as u32,
                    if self.gpu_hinge_groups.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_hinge_groups.as_ptr()
                    },
                    self.gpu_hinge_groups.len() as u32,
                    if self.gpu_weave_elements.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_weave_elements.as_ptr()
                    },
                    self.gpu_weave_elements.len() as u32,
                    if self.gpu_weave_groups.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_weave_groups.as_ptr()
                    },
                    self.gpu_weave_groups.len() as u32,
                    if self.gpu_closures.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_closures.as_ptr()
                    },
                    self.gpu_closures.len() as u32,
                    if self.gpu_button_pulls.is_empty() {
                        std::ptr::null()
                    } else {
                        self.gpu_button_pulls.as_ptr()
                    },
                    self.gpu_button_pulls.len() as u32,
                    u32::from(self.grounded),
                )
            };
            ok != 0
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        )))]
        {
            false
        }
    }

    // ------------------------------------------------------------------------
    // 帧步进执行（优先原生 GPU，任何异常无缝回退 CPU）
    // ------------------------------------------------------------------------

    pub fn step(&mut self, input: &ClothStepInput<'_>) {
        let drive = match input.grip {
            Some(g) if !g.items.is_empty() => Some(DriveMode::Grab),
            _ => None,
        };
        self.step_with_gravity_and_drive(input, GRAVITY, drive);
    }

    /// 支持自定义空间重力加速度（如 `relax` 零重力松弛或 `lift` 提布预解）的步进入口。
    pub fn step_custom_gravity(
        &mut self,
        input: &ClothStepInput<'_>,
        gravity: [f32; 3],
        is_lift: bool,
    ) {
        let drive = if is_lift {
            Some(DriveMode::Lift)
        } else {
            match input.grip {
                Some(g) if !g.items.is_empty() => Some(DriveMode::Grab),
                _ => None,
            }
        };
        self.step_with_gravity_and_drive(input, gravity, drive);
    }

    fn step_with_gravity_and_drive(
        &mut self,
        input: &ClothStepInput<'_>,
        gravity: [f32; 3],
        drive: Option<DriveMode>,
    ) {
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "windows",
            target_os = "linux",
            target_os = "android"
        ))]
        if let Some(ref handle) = self.gpu {
            let n = self.cpu.positions.len();
            let substeps = input.substeps.max(1);
            let h = (input.dt / substeps as f32).clamp(1e-4, 1.0 / 60.0);

            self.carried_scratch.copy_from_slice(input.carried);
            if input.has_floor {
                lead_carried_per_substep(input.planes, &mut self.carried_scratch, substeps);
                support_carried_per_substep(
                    &self.cpu.positions,
                    &mut self.carried_scratch,
                    substeps,
                    self.thickness,
                    input.stool_from,
                    input.stool_to - input.stool_from,
                    input.has_board,
                );
            }

            let params = self.build_gpu_params(input, gravity, h, substeps, drive);
            for i in 0..n {
                self.dyn_scratch[i] = GpuClothVertexDyn {
                    anchor: input.anchors[i],
                    backstop: self.backstop[i],
                    anchor_normal: input.anchor_normals[i],
                    leash: self.leash[i],
                    carried: self.carried_scratch[i],
                    pad0: 0.0,
                    slide: input.slides[i],
                    pad1: 0.0,
                    push: input.push[i],
                    pad2: 0.0,
                };
                let pl = input.planes[i];
                self.planes_scratch[i] = GpuClothPlane {
                    normal: pl.normal,
                    offset: pl.offset,
                    sweep: pl.sweep,
                    active: if pl.active { 1.0 } else { 0.0 },
                };
            }
            self.grip_scratch.clear();
            if drive == Some(DriveMode::Grab) {
                if let Some(grip) = input.grip {
                    for &(vi, w) in &grip.items {
                        self.grip_scratch.push(GpuClothGripItem {
                            vertex_idx: vi,
                            weight: w,
                            pad0: 0,
                            pad1: 0,
                        });
                    }
                }
            }

            let release_start = self.cpu.release_step();
            let ok = unsafe {
                misarin_gpu_cloth_step(
                    handle.ptr,
                    &params,
                    self.dyn_scratch.as_ptr(),
                    self.planes_scratch.as_ptr(),
                    if self.grip_scratch.is_empty() {
                        std::ptr::null()
                    } else {
                        self.grip_scratch.as_ptr()
                    },
                    self.grip_scratch.len() as u32,
                    substeps,
                    self.out_pos_flat.as_mut_ptr(),
                    self.out_vel_flat.as_mut_ptr(),
                    self.out_touched_raw.as_mut_ptr(),
                )
            };

            if ok != 0 {
                let finite = self.out_pos_flat.iter().all(|v| v.is_finite())
                    && self.out_vel_flat.iter().all(|v| v.is_finite());
                if finite {
                    for i in 0..n {
                        self.cpu.positions[i] = [
                            self.out_pos_flat[i * 3],
                            self.out_pos_flat[i * 3 + 1],
                            self.out_pos_flat[i * 3 + 2],
                        ];
                        self.cpu.velocities[i] = [
                            self.out_vel_flat[i * 3],
                            self.out_vel_flat[i * 3 + 1],
                            self.out_vel_flat[i * 3 + 2],
                        ];
                    }
                    if !self.gpu_button_pulls.is_empty() && release_start < RELEASE_STEPS {
                        self.cpu
                            .set_release_step((release_start + substeps).min(RELEASE_STEPS));
                    }
                    self.cpu.apply_gpu_readback_metadata(
                        input.planes,
                        &self.out_touched_raw,
                        input.stool_to,
                    );
                    return;
                }
            }
            // GPU 步进失败或产出异常时自动回退至 CPU
            self.gpu = None;
            self.backend_name = "CPU (Rayon)";
        }

        self.cpu.step_with_drive(input, gravity, drive);
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    ))]
    fn build_gpu_params(
        &self,
        input: &ClothStepInput<'_>,
        gravity: [f32; 3],
        h: f32,
        substeps: u32,
        drive: Option<DriveMode>,
    ) -> GpuClothParams {
        let n = self.cpu.positions.len();
        let drag = compute_drag(self.damping, h);
        let tension = self.stretch_compliance / (h * h);
        let compression = self.compression_compliance / (h * h);
        let (bend_scale, crease) = compute_bend_params(self.rigidity, self.sharpness, h);
        let floor_y = if input.has_floor { 0.0 } else { -1000.0 };
        let stool_z = if input.has_board { BOARD_Z } else { STOOL_Z };

        let (grip_goal, grip_count) = match (drive, input.grip) {
            (Some(DriveMode::Grab), Some(g)) => (g.goal.to_array(), g.items.len() as u32),
            _ => ([0.0; 3], 0),
        };

        let inv_h = 1.0 / h.max(1e-6);
        let mut max_s2 = 0.0f32;
        for i in 0..n {
            let v = Vec3::from_array(self.cpu.velocities[i]);
            let by = Vec3::from_array(self.carried_scratch[i]) * inv_h;
            max_s2 = max_s2
                .max(v.length_squared())
                .max(by.length_squared())
                .max((v - by).length_squared());
        }
        let grip_speed = if drive.is_some() { GRIP_SPEED } else { 0.0 };
        let max_speed = max_s2.sqrt().max(grip_speed);
        let interval = if max_speed * h <= 1e-12 {
            substeps
        } else {
            ((MAX_TRAVEL / (max_speed * h)).floor() as u32).clamp(1, substeps)
        };
        let travel = (max_speed * h * (interval as f32) + CONTACT_SLACK).min(MAX_TRAVEL);

        let mut max_e2 = 0.0f32;
        for e in &self.gpu_edges {
            let a = Vec3::from_array(self.cpu.positions[e.v0 as usize]);
            let b = Vec3::from_array(self.cpu.positions[e.v1 as usize]);
            max_e2 = max_e2.max((a - b).length_squared());
        }
        let longest_edge = max_e2.sqrt();
        let reach = self.self_distance + CONTACT_SLACK + 2.0 * travel;
        let vertex_cell = reach.hypot(longest_edge / SQRT_2).max(1e-4);
        let face_cell = (reach + (2.0 / 3.0) * longest_edge)
            .max((7.0 / 6.0) * longest_edge)
            .max(1e-4);
        let edge_cell = (reach + longest_edge).max(1e-4);

        let reach_y = (substeps as f32) * (MAX_TRAVEL + CONTACT_SLACK);
        let mut needs_follow = false;
        for i in 0..n {
            let c = self.carried_scratch[i];
            if c[0] != 0.0 || c[1] != 0.0 || c[2] != 0.0 {
                needs_follow = true;
                break;
            }
            if input.has_floor
                && (self.cpu.positions[i][1] <= reach_y || input.anchors[i][1] <= reach_y)
            {
                needs_follow = true;
                break;
            }
        }
        let follow = drive.is_some() || input.has_board || needs_follow;
        let is_woven = !self.gpu_weave_elements.is_empty();
        let is_directional = !is_woven && (self.cpu.warp_compression() - 1.0).abs() > 1e-6;

        let mut sim_flags = 0u32;
        if is_directional {
            sim_flags |= GPU_CLOTH_FLAG_DIRECTIONAL;
        }
        if follow {
            sim_flags |= GPU_CLOTH_FLAG_FOLLOW;
        }
        if drive == Some(DriveMode::Grab) {
            sim_flags |= GPU_CLOTH_FLAG_DRIVE_GRAB;
        }
        if drive == Some(DriveMode::Lift) {
            sim_flags |= GPU_CLOTH_FLAG_DRIVE_LIFT;
        }
        if is_woven {
            sim_flags |= GPU_CLOTH_FLAG_WOVEN;
        }

        let contact_capacity = if self.grounded || input.has_floor {
            MIN_CONTACTS.max(36 * (n as u32))
        } else {
            MIN_CONTACTS
        };
        let crossing_capacity = MIN_CROSSINGS.max(self.gpu_edges.len() as u32);

        GpuClothParams {
            gravity,
            h,
            drag,
            tension,
            compression,
            bend_scale,
            crease,
            thickness: self.thickness,
            friction: self.friction,
            floor_y,
            internal_damping: INTERNAL_DAMPING,
            self_distance: self.self_distance,
            recovery: RECOVERY_MAX,
            grip_travel_limit: GRIP_TRAVEL_LIMIT,
            stool_z,
            stool_radius: STOOL_RADIUS,
            stool_round: STOOL_ROUND,
            stool_from: input.stool_from,
            stool_to: input.stool_to,
            board_x: BOARD_WIDTH * 0.5,
            board_y: BOARD_HEIGHT * 0.5,
            board_z: BOARD_DEPTH * 0.5,
            board_round: if input.has_board { BOARD_ROUND } else { 0.0 },
            shank_length: SHANK_LENGTH,
            density: self.density,
            release_force: RELEASE_FORCE,
            vertex_count: n as u32,
            edge_count: self.gpu_edges.len() as u32,
            hinge_count: self.gpu_hinges.len() as u32,
            closure_count: self.gpu_closures.len() as u32,
            edge_group_count: self.gpu_edge_groups.len() as u32,
            hinge_group_count: self.gpu_hinge_groups.len() as u32,
            collar_start: self.collar_start,
            substeps,
            cell_size: vertex_cell,
            grid_table_size: GPU_CLOTH_GRID_TABLE_SIZE,
            self_collision_enabled: u32::from(input.self_collision),
            has_floor: u32::from(input.has_floor),
            release_step: self.cpu.release_step() as f32,
            release_steps: RELEASE_STEPS as f32,
            stretch_iters: 2,
            substep_index: 1,
            grip_goal,
            grip_count,
            slack: CONTACT_SLACK,
            untangle: UNTANGLE_STEP,
            longest_edge,
            travel,
            search_interval: interval as f32,
            vertex_cell,
            face_cell,
            edge_cell,
            placket_gap: PLACKET_GAP,
            compressed_gap: COMPRESSED_GAP,
            face_count: self.gpu_faces.len() as u32,
            pull_count: self.gpu_button_pulls.len() as u32,
            weave_count: self.gpu_weave_elements.len() as u32,
            contact_capacity,
            crossing_capacity,
            sim_flags,
        }
    }

    /// 导出第 6 端 WebGPU（`viewport_3d.web.js`）所需的 `"MRCL"` v2 二进制布料拓扑与初始状态包。
    pub fn export_webgpu_blob(&self) -> Vec<u8> {
        let n = self.cpu.positions.len();
        let mut pos4 = Vec::with_capacity(n);
        let mut vel4 = Vec::with_capacity(n);
        for i in 0..n {
            let p = self.cpu.positions[i];
            let v = self.cpu.velocities[i];
            pos4.push([p[0], p[1], p[2], self.inv_mass[i]]);
            vel4.push([v[0], v[1], v[2], 0.0]);
        }
        let h = SUBSTEP_DT;
        let (bend_scale, crease) = compute_bend_params(self.rigidity, self.sharpness, h);
        let mut max_e2 = 0.0f32;
        for e in &self.gpu_edges {
            let a = Vec3::from_array(self.cpu.positions[e.v0 as usize]);
            let b = Vec3::from_array(self.cpu.positions[e.v1 as usize]);
            max_e2 = max_e2.max((a - b).length_squared());
        }
        let longest_edge = max_e2.sqrt();
        let travel = CONTACT_SLACK;
        let reach = self.self_distance + CONTACT_SLACK + 2.0 * travel;
        let vertex_cell = reach.hypot(longest_edge / SQRT_2).max(1e-4);
        let face_cell = (reach + (2.0 / 3.0) * longest_edge)
            .max((7.0 / 6.0) * longest_edge)
            .max(1e-4);
        let edge_cell = (reach + longest_edge).max(1e-4);
        let contact_capacity = if self.grounded {
            MIN_CONTACTS.max(36 * (n as u32))
        } else {
            MIN_CONTACTS
        };
        let crossing_capacity = MIN_CROSSINGS.max(self.gpu_edges.len() as u32);
        let is_woven = !self.gpu_weave_elements.is_empty();
        let is_directional = !is_woven && (self.cpu.warp_compression() - 1.0).abs() > 1e-6;
        let mut sim_flags = 0u32;
        if is_directional {
            sim_flags |= GPU_CLOTH_FLAG_DIRECTIONAL;
        }
        if is_woven {
            sim_flags |= GPU_CLOTH_FLAG_WOVEN;
        }

        let params = GpuClothParams {
            gravity: GRAVITY,
            h,
            drag: compute_drag(self.damping, h),
            tension: self.stretch_compliance / (h * h),
            compression: self.compression_compliance / (h * h),
            bend_scale,
            crease,
            thickness: self.thickness,
            friction: self.friction,
            floor_y: if self.grounded { 0.0 } else { -1000.0 },
            internal_damping: INTERNAL_DAMPING,
            self_distance: self.self_distance,
            recovery: RECOVERY_MAX,
            grip_travel_limit: GRIP_TRAVEL_LIMIT,
            stool_z: STOOL_Z,
            stool_radius: STOOL_RADIUS,
            stool_round: STOOL_ROUND,
            stool_from: 0.0,
            stool_to: 0.0,
            board_x: BOARD_WIDTH * 0.5,
            board_y: BOARD_HEIGHT * 0.5,
            board_z: BOARD_DEPTH * 0.5,
            board_round: 0.0,
            shank_length: SHANK_LENGTH,
            density: self.density,
            release_force: RELEASE_FORCE,
            vertex_count: n as u32,
            edge_count: self.gpu_edges.len() as u32,
            hinge_count: self.gpu_hinges.len() as u32,
            closure_count: self.gpu_closures.len() as u32,
            edge_group_count: self.gpu_edge_groups.len() as u32,
            hinge_group_count: self.gpu_hinge_groups.len() as u32,
            collar_start: self.collar_start,
            substeps: DEFAULT_SUBSTEPS,
            cell_size: vertex_cell,
            grid_table_size: GPU_CLOTH_GRID_TABLE_SIZE,
            self_collision_enabled: 1,
            has_floor: u32::from(self.grounded),
            release_step: self.cpu.release_step() as f32,
            release_steps: RELEASE_STEPS as f32,
            stretch_iters: 2,
            substep_index: 1,
            grip_goal: [0.0; 3],
            grip_count: 0,
            slack: CONTACT_SLACK,
            untangle: UNTANGLE_STEP,
            longest_edge,
            travel,
            search_interval: DEFAULT_SUBSTEPS as f32,
            vertex_cell,
            face_cell,
            edge_cell,
            placket_gap: PLACKET_GAP,
            compressed_gap: COMPRESSED_GAP,
            face_count: self.gpu_faces.len() as u32,
            pull_count: self.gpu_button_pulls.len() as u32,
            weave_count: self.gpu_weave_elements.len() as u32,
            contact_capacity,
            crossing_capacity,
            sim_flags,
        };
        pack_cloth_webgpu_blob(
            &params,
            &pos4,
            &vel4,
            self.cpu.rest_pos_slice(),
            &self.gpu_faces,
            &self.gpu_edges,
            &self.gpu_edge_groups,
            &self.gpu_hinges,
            &self.gpu_hinge_groups,
            &self.gpu_weave_elements,
            &self.gpu_weave_groups,
            &self.gpu_closures,
            &self.gpu_button_pulls,
            self.grounded,
        )
    }
}

fn encode_closures(closures: &[ButtonClosure]) -> Vec<GpuClothClosure> {
    closures
        .iter()
        .map(|c| GpuClothClosure {
            button_v: c.button_v,
            eye_v: c.eye_v,
            left_v: c.left_v,
            right_v: c.right_v,
            down_v: c.down_v,
            up_v: c.up_v,
            slot_half: c.slot_half,
            slot_radius: c.slot_radius,
        })
        .collect()
}

fn encode_pulls(pulls: &[[u32; 4]]) -> Vec<GpuClothButtonPull> {
    pulls
        .iter()
        .map(|&p| GpuClothButtonPull {
            eye_v: p[0],
            button_v: p[1],
            eye_edge_v: p[2],
            button_edge_v: p[3],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handref::garment::cloth_wgsl::{
        GPU_CLOTH_BLOB_HEADER_BYTES, GPU_CLOTH_BLOB_VERSION, parse_cloth_webgpu_header,
    };
    use crate::handref::garment::pattern::ClothDrag;
    use crate::handref::garment::solver_cpu::{
        BodyContactPlane, ClothFabricSpec, ClothTopologyInput, WeaveSpec, build_cloth_topology,
    };

    /// 生成一张 `cols × rows` 规则网格的拓扑输入数据（间距 `step`，法向朝 `+Z`）。
    fn make_grid_mesh(
        cols: usize,
        rows: usize,
        step: f32,
        origin: [f32; 3],
    ) -> (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>) {
        let mut pos = Vec::with_capacity(cols * rows);
        let mut uv = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            for c in 0..cols {
                let u = c as f32 * step;
                let v = r as f32 * step;
                pos.push([origin[0] + u, origin[1] - v, origin[2]]);
                uv.push([u, v]);
            }
        }
        let mut idx = Vec::with_capacity((cols - 1) * (rows - 1) * 6);
        for r in 0..(rows - 1) {
            for c in 0..(cols - 1) {
                let i0 = (r * cols + c) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + cols as u32;
                let i3 = i2 + 1;
                idx.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
        (pos, uv, idx)
    }

    fn max_position_diff(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
        assert_eq!(a.len(), b.len());
        let mut max_d = 0.0f32;
        for (pa, pb) in a.iter().zip(b.iter()) {
            let d = Vec3::from_array(*pa).distance(Vec3::from_array(*pb));
            assert!(d.is_finite(), "顶点位置出现非有限值: {pa:?} vs {pb:?}");
            max_d = max_d.max(d);
        }
        max_d
    }

    #[test]
    fn solver_abi_layouts_and_mrcl_v2_roundtrip() {
        assert_eq!(size_of::<GpuClothParams>(), 256);
        assert_eq!(size_of::<GpuClothEdge>(), 32);
        assert_eq!(size_of::<GpuClothHinge>(), 32);
        assert_eq!(size_of::<GpuClothWeaveElement>(), 64);
        assert_eq!(size_of::<GpuClothClosure>(), 32);
        assert_eq!(size_of::<GpuClothButtonPull>(), 16);
        assert_eq!(size_of::<GpuClothPlane>(), 32);
        assert_eq!(size_of::<GpuClothGroup>(), 16);
        assert_eq!(size_of::<GpuClothVertexDyn>(), 80);
        assert_eq!(size_of::<GpuClothGripItem>(), 16);

        let (pos, uv, idx) = make_grid_mesh(4, 4, 0.025, [0.0, 1.0, 0.0]);
        let n = pos.len();
        let tri_count = idx.len() / 3;
        let tri_stiff = vec![1.0; tri_count];
        let cuff = vec![false; n];
        let mut pinned = vec![false; n];
        pinned[0] = true;
        pinned[3] = true;
        let fasteners = vec![
            ClothFastener::standard(5, 6, 5, 7, 9, 2, 4, 7),
            ClothFastener::standard(9, 10, 9, 11, 13, 6, 8, 11),
        ];
        let open_buttons = vec![5u32];
        let overlap = vec![5u32, 6, 9, 10];
        let leash = vec![0.0; n];
        let backstop = vec![100.0; n];

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &tri_stiff,
            folds: &[],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &fasteners,
            open_buttons: &open_buttons,
            overlap: &overlap,
            positions: &pos,
            collar_start: n,
            leash: &leash,
            backstop: &backstop,
            grounded: true,
            fabric: ClothFabricSpec::default(),
        });

        let solver = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        let blob = solver.export_webgpu_blob();
        let hdr = parse_cloth_webgpu_header(&blob).expect("MRCL v2 包头解析应成功");
        assert_eq!(hdr.version, GPU_CLOTH_BLOB_VERSION);
        assert_eq!(hdr.vertex_count, n as u32);
        assert_eq!(hdr.face_count, tri_count as u32);
        assert_eq!(hdr.weave_count, tri_count as u32);
        assert!(hdr.weave_group_count > 0);
        assert_eq!(hdr.closure_count, 1);
        assert_eq!(hdr.pull_count, 1);
        assert_eq!(hdr.grounded, 1);

        let expected_bytes = GPU_CLOTH_BLOB_HEADER_BYTES
            + size_of::<GpuClothParams>()
            + (hdr.vertex_count as usize) * 16 * 3
            + (hdr.face_count as usize) * 16
            + (hdr.edge_count as usize) * size_of::<GpuClothEdge>()
            + (hdr.edge_group_count as usize) * size_of::<GpuClothGroup>()
            + (hdr.hinge_count as usize) * size_of::<GpuClothHinge>()
            + (hdr.hinge_group_count as usize) * size_of::<GpuClothGroup>()
            + (hdr.weave_count as usize) * size_of::<GpuClothWeaveElement>()
            + (hdr.weave_group_count as usize) * size_of::<GpuClothGroup>()
            + (hdr.closure_count as usize) * size_of::<GpuClothClosure>()
            + (hdr.pull_count as usize) * size_of::<GpuClothButtonPull>();
        assert_eq!(blob.len(), expected_bytes);
    }

    #[test]
    fn solver_woven_3x3_orthotropic_cpu_and_metal_gpu_parity() {
        let (mut pos, uv, idx) = make_grid_mesh(7, 7, 0.025, [-0.075, 1.20, 0.0]);
        // 让府绸布片初始向 +Z 斜掀 35°，从而在重力下摆动垂落并检验 3×3 机织经纬/剪切刚度与折痕
        for r in 0..7 {
            let v = r as f32 * 0.025;
            for c in 0..7 {
                pos[r * 7 + c][1] = 1.20 - v * 0.82;
                pos[r * 7 + c][2] = v * 0.57;
            }
        }
        let n = pos.len();
        let tri_count = idx.len() / 3;
        let tri_stiff = vec![1.0; tri_count];
        let cuff = vec![false; n];
        let mut pinned = vec![false; n];
        pinned[0] = true;
        pinned[6] = true;
        let leash = vec![0.0; n];
        let backstop = vec![100.0; n];

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &tri_stiff,
            folds: &[(8, 15, 0.45)],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &pos,
            collar_start: n,
            leash: &leash,
            backstop: &backstop,
            grounded: false,
            fabric: ClothFabricSpec {
                weave: Some(WeaveSpec {
                    weft: 900.0,
                    warp: 1400.0,
                    shear: 85.0,
                }),
                ..ClothFabricSpec::default()
            },
        });

        let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
        let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        #[cfg(target_os = "macos")]
        assert!(
            gpu.is_using_gpu(),
            "macOS 本机应启用真实 Metal Compute 后端，当前后端: {}",
            gpu.active_backend_name()
        );

        let anchors = pos.clone();
        let normals = vec![[0.0, 0.0, 1.0]; n];
        let zero3 = vec![[0.0; 3]; n];
        let planes = vec![BodyContactPlane::default(); n];

        for _ in 0..12 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &zero3,
                planes: &planes,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            gpu.step(&step_in);
            cpu.step(&step_in);
        }

        // 自由底角在重力作用下显著下垂，同时机织 3×3 单元保持纱线低拉伸
        assert!(gpu.positions()[48][1] < pos[48][1] - 0.01);
        assert!(!gpu.overstretched(0.05));
        let diff = max_position_diff(gpu.positions(), cpu.positions());
        assert!(
            diff < 1.5e-3,
            "机织 3×3 Weave CPU vs GPU 顶点误差过大: {diff:.6} m"
        );
    }

    #[test]
    fn solver_directional_warp_compression_alternating_sweep_cpu_and_metal_gpu_parity() {
        let (pos, uv, idx) = make_grid_mesh(6, 6, 0.025, [-0.06, 1.10, 0.0]);
        let n = pos.len();
        let tri_count = idx.len() / 3;
        let tri_stiff = vec![1.0; tri_count];
        let cuff = vec![false; n];
        let mut pinned = vec![false; n];
        for c in 0..6 {
            pinned[c] = true;
        }
        let leash = vec![0.0; n];
        let backstop = vec![100.0; n];

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &tri_stiff,
            folds: &[],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &pos,
            collar_start: n,
            leash: &leash,
            backstop: &backstop,
            grounded: false,
            fabric: ClothFabricSpec {
                weave: None,
                stretch_compliance: Some(1.0e-6),
                warp_compression: 12.5,
                compression_compliance: COMPRESSION_COMPLIANCE,
                ..ClothFabricSpec::default()
            },
        });

        let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
        let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        #[cfg(target_os = "macos")]
        assert!(gpu.is_using_gpu());

        let anchors = pos.clone();
        let normals = vec![[0.0, 0.0, 1.0]; n];
        let zero3 = vec![[0.0; 3]; n];
        let push = vec![[0.0, 4.5, 0.8]; n];
        let planes = vec![BodyContactPlane::default(); n];

        for _ in 0..10 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &push,
                planes: &planes,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            gpu.step(&step_in);
            cpu.step(&step_in);
        }

        let diff = max_position_diff(gpu.positions(), cpu.positions());
        assert!(
            diff < 1.5e-3,
            "西裤经向受压分解正反交替扫描 CPU vs GPU 误差过大: {diff:.6} m"
        );
    }

    #[test]
    fn solver_release_buttons_opens_placket_cpu_and_metal_gpu_parity() {
        // 左右两片 3×4 门襟裁片叠合：
        // 右片（扣眼上叠层）z = +0.002，x ∈ [-0.01, 0.03]，外侧边在 x = -0.01 (c=0)，内侧固定在 x = +0.03 (c=2)
        // 左片（纽扣下叠层）z =  0.000，x ∈ [-0.03, 0.01]，内侧固定在 x = -0.03 (c=0)，外侧边在 x = +0.01 (c=2)
        let (pos_eye, uv_eye, idx_eye) = make_grid_mesh(3, 4, 0.02, [-0.01, 1.30, 0.002]);
        let (pos_btn, uv_btn, idx_btn) = make_grid_mesh(3, 4, 0.02, [-0.03, 1.30, 0.000]);
        let off = pos_eye.len() as u32; // 12

        let mut pos = pos_eye;
        pos.extend_from_slice(&pos_btn);
        let mut uv = uv_eye;
        for p in &uv_btn {
            uv.push([p[0] + 0.20, p[1]]);
        }
        let mut idx = idx_eye;
        for &v in &idx_btn {
            idx.push(v + off);
        }
        let n = pos.len(); // 24
        let tri_count = idx.len() / 3;
        let tri_stiff = vec![1.0; tri_count];
        let cuff = vec![false; n];
        let mut pinned = vec![false; n];
        for r in 0..4 {
            pinned[r * 3 + 2] = true; // 扣眼片右侧外缘固定
            pinned[12 + r * 3] = true; // 纽扣片左侧外缘固定
        }

        // 第 1 颗扣（上排 r=1，已解开）：eye center = 1*3+1 = 4, eye_edge = 1*3+0 = 3;
        //                              button = 12 + 1*3+1 = 16, button_edge = 12 + 1*3+2 = 17
        // 第 2 颗扣（下排 r=2，保持扣合）：eye center = 2*3+1 = 7, button = 12 + 2*3+1 = 19
        let top_fastener = ClothFastener::standard(16, 4, 3, 5, 7, 1, 17, 3);
        let bot_fastener = ClothFastener::standard(19, 7, 6, 8, 10, 4, 20, 6);
        let fasteners = vec![top_fastener, bot_fastener];
        let open_buttons = vec![16u32];
        let overlap: Vec<u32> = (0..n as u32).collect();
        let leash = vec![0.0; n];
        let backstop = vec![100.0; n];

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &tri_stiff,
            folds: &[],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &fasteners,
            open_buttons: &open_buttons,
            overlap: &overlap,
            positions: &pos,
            collar_start: n,
            leash: &leash,
            backstop: &backstop,
            grounded: false,
            fabric: ClothFabricSpec::default(),
        });

        let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
        let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        #[cfg(target_os = "macos")]
        assert!(gpu.is_using_gpu());

        let initial_top_gap = Vec3::from_array(pos[4]).distance(Vec3::from_array(pos[16]));
        let anchors = pos.clone();
        let normals = vec![[0.0, 0.0, 1.0]; n];
        let zero3 = vec![[0.0; 3]; n];
        let planes = vec![BodyContactPlane::default(); n];

        for _ in 0..14 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &zero3,
                planes: &planes,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            gpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
            cpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
        }

        let opened_top_gap_gpu =
            Vec3::from_array(gpu.positions()[4]).distance(Vec3::from_array(gpu.positions()[16]));
        let closed_bot_gap_gpu =
            Vec3::from_array(gpu.positions()[7]).distance(Vec3::from_array(gpu.positions()[19]));
        assert!(
            opened_top_gap_gpu > initial_top_gap + 0.002,
            "releaseButtons 应显著拨开已解开的上排门襟: init={initial_top_gap:.5}, now={opened_top_gap_gpu:.5}"
        );
        assert!(
            closed_bot_gap_gpu < 0.008,
            "未解开的下排纽扣应保持扣合: bot_gap={closed_bot_gap_gpu:.5}"
        );
        let diff = max_position_diff(gpu.positions(), cpu.positions());
        assert!(
            diff < 1.5e-3,
            "releaseButtons + holdButtons CPU vs GPU 误差过大: {diff:.6} m"
        );

        // 动态再解开第 2 颗扣，验证 sync_open_buttons 在 CPU 与 GPU 同步触发新一轮拨开
        gpu.sync_open_buttons(&[16, 19]);
        cpu.sync_open_buttons(&[16, 19]);
        for _ in 0..8 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &zero3,
                planes: &planes,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            gpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
            cpu.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
        }
        let opened_bot_gap_gpu =
            Vec3::from_array(gpu.positions()[7]).distance(Vec3::from_array(gpu.positions()[19]));
        assert!(
            opened_bot_gap_gpu > closed_bot_gap_gpu + 0.0015,
            "sync_open_buttons 解开下排扣后应继续微敞: before={closed_bot_gap_gpu:.5}, after={opened_bot_gap_gpu:.5}"
        );
        assert!(max_position_diff(gpu.positions(), cpu.positions()) < 1.5e-3);
    }

    #[test]
    fn solver_hold_fabric_and_limit_stretch_high_speed_drag_parity() {
        let (pos, uv, idx) = make_grid_mesh(6, 6, 0.025, [-0.06, 1.10, 0.0]);
        let n = pos.len();
        let tri_count = idx.len() / 3;
        let tri_stiff = vec![1.0; tri_count];
        let cuff = vec![false; n];
        let mut pinned = vec![false; n];
        pinned[0] = true;
        pinned[5] = true;
        let leash = vec![0.0; n];
        let backstop = vec![100.0; n];

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &tri_stiff,
            folds: &[],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &pos,
            collar_start: n,
            leash: &leash,
            backstop: &backstop,
            grounded: false,
            fabric: ClothFabricSpec::default(),
        });

        let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
        let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        #[cfg(target_os = "macos")]
        assert!(gpu.is_using_gpu());

        let grip = ClothDrag {
            items: vec![(32, 0.5), (33, 0.5)],
            goal: Vec3::new(0.35, 1.05, 0.45),
            plane_origin: Vec3::new(0.0, 1.0, 0.0),
        };
        let anchors = pos.clone();
        let normals = vec![[0.0, 0.0, 1.0]; n];
        let zero3 = vec![[0.0; 3]; n];
        let planes = vec![BodyContactPlane::default(); n];

        for _ in 0..8 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &zero3,
                planes: &planes,
                active_closures: &[],
                grip: Some(&grip),
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            gpu.step(&step_in);
            cpu.step(&step_in);
        }

        // 被拖拽点应显著朝 goal (+X, +Z) 移动，且 limitStretch + holdFabric 防止拉爆网格
        assert!(gpu.positions()[32][2] > pos[32][2] + 0.03);
        assert!(!gpu.overstretched(0.25));
        let diff = max_position_diff(gpu.positions(), cpu.positions());
        assert!(
            diff < 2.5e-3,
            "高张力拽布 holdFabric + limitStretch CPU vs GPU 误差过大: {diff:.6} m"
        );
    }

    #[test]
    fn solver_continuous_self_collision_multilayer_untangle_and_touched_parity() {
        // 算例 A：上下两层 5×5 水平布片跌落至地面（y = 0），检验连续点-面/边-边自碰撞、8-pass pushApart 与 touched()
        let make_horizontal = |y: f32, uv_off: f32| {
            let cols = 5usize;
            let rows = 5usize;
            let step = 0.025f32;
            let mut p = Vec::with_capacity(cols * rows);
            let mut uv = Vec::with_capacity(cols * rows);
            for r in 0..rows {
                for c in 0..cols {
                    let u = c as f32 * step;
                    let v = r as f32 * step;
                    p.push([-0.05 + u, y, -0.05 + v]);
                    uv.push([uv_off + u, v]);
                }
            }
            let mut idx = Vec::new();
            for r in 0..(rows - 1) {
                for c in 0..(cols - 1) {
                    let i0 = (r * cols + c) as u32;
                    let i1 = i0 + 1;
                    let i2 = i0 + cols as u32;
                    let i3 = i2 + 1;
                    idx.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
                }
            }
            (p, uv, idx)
        };

        let (p0, uv0, idx0) = make_horizontal(0.010, 0.0);
        let (p1, uv1, idx1) = make_horizontal(0.018, 0.30);
        let off = p0.len() as u32; // 25
        let mut pos = p0;
        pos.extend_from_slice(&p1);
        let mut uv = uv0;
        uv.extend_from_slice(&uv1);
        let mut idx = idx0;
        for &v in &idx1 {
            idx.push(v + off);
        }
        let n = pos.len(); // 50
        let tri_count = idx.len() / 3;
        let tri_stiff = vec![1.0; tri_count];
        let cuff = vec![false; n];
        let pinned = vec![false; n];
        let leash = vec![0.0; n];
        let backstop = vec![100.0; n];

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &tri_stiff,
            folds: &[],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &pos,
            collar_start: n,
            leash: &leash,
            backstop: &backstop,
            grounded: true,
            fabric: ClothFabricSpec {
                thickness: 0.0020,
                ..ClothFabricSpec::default()
            },
        });

        let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
        let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        #[cfg(target_os = "macos")]
        assert!(gpu.is_using_gpu());

        let anchors = pos.clone();
        let normals = vec![[0.0, 1.0, 0.0]; n];
        let zero3 = vec![[0.0; 3]; n];
        let planes = vec![BodyContactPlane::default(); n];

        for _ in 0..15 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors,
                anchor_normals: &normals,
                carried: &zero3,
                slides: &zero3,
                push: &zero3,
                planes: &planes,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: true,
                self_collision: true,
            };
            gpu.step(&step_in);
            cpu.step(&step_in);
        }

        // 上层中心点 y 应严格高于下层中心点 y（未穿透叠压），且地面接触使 touched() 生效
        let y_lower_gpu = gpu.positions()[12][1];
        let y_upper_gpu = gpu.positions()[25 + 12][1];
        assert!(
            y_lower_gpu >= 0.0018,
            "下层布片不应穿透地面: y_lower={y_lower_gpu:.5}"
        );
        assert!(
            y_upper_gpu > y_lower_gpu + 0.0015,
            "上层布片应保持在下层之上不穿模: lower={y_lower_gpu:.5}, upper={y_upper_gpu:.5}"
        );
        assert!(gpu.touched().iter().any(|&t| t));
        assert_eq!(gpu.touched(), cpu.touched());
        let diff = max_position_diff(gpu.positions(), cpu.positions());
        assert!(
            diff < 2.5e-3,
            "多层连续自碰撞 8-pass pushApart CPU vs GPU 误差过大: {diff:.6} m"
        );

        // 算例 B：Volino untangle 解纠缠 —— 折角翼片 A 的脊边 0-1 斜穿固定片 B（x=0 平面），
        // 零重力步进后脊边穿插被 untangle 沿交线缩短梯度 g 干净退出！
        let pos_tangle = vec![
            // 片 A：V 字折翼（共享脊边 0-1 以 45° 斜穿 x=0 平面，使 -n*(2*dot(along,r)/steep) 强力指向 -X）
            [-0.0140, 0.4860, 0.002],  // 0
            [0.0012, 0.5012, 0.002],   // 1 (刺入片 B x=0 平面 1.2mm)
            [-0.0140, 0.5020, 0.018],  // 2
            [-0.0140, 0.5020, -0.014], // 3
            // 片 B：竖直固定靶面（位于 x=0 平面，大面积覆盖使脊边唯一沿 -X 退出平面）
            [0.000, 0.440, -0.050], // 4
            [0.000, 0.580, -0.050], // 5
            [0.000, 0.510, 0.060],  // 6
            [0.000, 0.510, -0.090], // 7
        ];
        let uv_tangle = vec![
            [0.00, 0.00],
            [0.0215, 0.00],
            [0.0113, 0.0196],
            [0.0113, -0.0196],
            [0.20, -0.050],
            [0.20, 0.090],
            [0.31, 0.020],
            [0.16, 0.020],
        ];
        let idx_tangle = vec![0, 1, 2, 1, 0, 3, 4, 5, 6, 5, 4, 7];
        let nt = pos_tangle.len();
        let pinned_tangle = vec![false, false, false, false, true, true, true, true];
        // 版型静止态（rest_pos）中片 A 与片 B 分离，随后通过 set_positions 置入浅层穿插态以触发 findCrowded + findCrossings + untangle
        let mut rest_untangled = pos_tangle.clone();
        for p in &mut rest_untangled[0..4] {
            p[0] -= 0.08;
        }
        let keep_v_fold = -crate::handref::garment::solver_cpu::fold_angle(&pos_tangle, 0, 1, 2, 3);
        let topo_tangle = build_cloth_topology(&ClothTopologyInput {
            index: &idx_tangle,
            cut_index: &idx_tangle,
            cut_uv: &uv_tangle,
            gather: &[],
            tri_stiffness: &[1.0; 4],
            folds: &[(0, 1, keep_v_fold)],
            cuff: &vec![false; nt],
            pinned: &pinned_tangle,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &rest_untangled,
            collar_start: nt,
            leash: &vec![0.0; nt],
            backstop: &vec![100.0; nt],
            grounded: false,
            fabric: ClothFabricSpec::default(),
        });
        let mut gpu_t = UnifiedClothSolver::from_built_topology(&topo_tangle);
        let mut cpu_t = UnifiedClothSolver::from_built_topology_cpu_only(&topo_tangle);
        gpu_t.set_positions(&pos_tangle);
        cpu_t.set_positions(&pos_tangle);
        let anchors_t = pos_tangle.clone();
        let normals_t = vec![[0.0, 0.0, 1.0]; nt];
        let zero_t = vec![[0.0; 3]; nt];
        let planes_t = vec![BodyContactPlane::default(); nt];
        for _ in 0..24 {
            let step_in = ClothStepInput {
                dt: 1.0 / 60.0,
                substeps: DEFAULT_SUBSTEPS,
                anchors: &anchors_t,
                anchor_normals: &normals_t,
                carried: &zero_t,
                slides: &zero_t,
                push: &zero_t,
                planes: &planes_t,
                active_closures: &[],
                grip: None,
                stool_from: 0.0,
                stool_to: 0.0,
                has_board: false,
                has_floor: false,
                self_collision: true,
            };
            gpu_t.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
            cpu_t.step_custom_gravity(&step_in, [0.0, 0.0, 0.0], false);
        }
        // 顶点 1 初始刺过片 B 达 +4mm，经 Volino untangle 后应退回片 B 左侧（x1 < x_sheet_b）
        let sheet_b_x =
            (gpu_t.positions()[4][0] + gpu_t.positions()[5][0] + gpu_t.positions()[6][0]) / 3.0;
        assert!(
            gpu_t.positions()[1][0] < sheet_b_x,
            "Volino untangle 应将穿插内边退出三角形面: v1.x={:.5}, sheet_b.x={:.5}",
            gpu_t.positions()[1][0],
            sheet_b_x
        );
        let diff_t = max_position_diff(gpu_t.positions(), cpu_t.positions());
        assert!(
            diff_t < 2.0e-3,
            "Volino untangle CPU vs GPU 误差过大: {diff_t:.6} m"
        );
    }

    #[test]
    fn solver_standing_snapshot_set_positions_and_reset_velocities_gpu_sync() {
        let (pos, uv, idx) = make_grid_mesh(5, 5, 0.025, [-0.05, 1.15, 0.0]);
        let n = pos.len();
        let tri_count = idx.len() / 3;
        let mut pinned = vec![false; n];
        pinned[0] = true;
        pinned[4] = true;

        let topo = build_cloth_topology(&ClothTopologyInput {
            index: &idx,
            cut_index: &idx,
            cut_uv: &uv,
            gather: &[],
            tri_stiffness: &vec![1.0; tri_count],
            folds: &[],
            cuff: &vec![false; n],
            pinned: &pinned,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &pos,
            collar_start: n,
            leash: &vec![0.0; n],
            backstop: &vec![100.0; n],
            grounded: false,
            fabric: ClothFabricSpec::default(),
        });

        let mut gpu = UnifiedClothSolver::from_built_topology(&topo);
        let mut cpu = UnifiedClothSolver::from_built_topology_cpu_only(&topo);
        let anchors = pos.clone();
        let normals = vec![[0.0, 0.0, 1.0]; n];
        let zero3 = vec![[0.0; 3]; n];
        let planes = vec![BodyContactPlane::default(); n];

        let run_frames = |g: &mut UnifiedClothSolver,
                          c: &mut UnifiedClothSolver,
                          anc: &[[f32; 3]],
                          frames: usize| {
            for _ in 0..frames {
                let step_in = ClothStepInput {
                    dt: 1.0 / 60.0,
                    substeps: DEFAULT_SUBSTEPS,
                    anchors: anc,
                    anchor_normals: &normals,
                    carried: &zero3,
                    slides: &zero3,
                    push: &zero3,
                    planes: &planes,
                    active_closures: &[],
                    grip: None,
                    stool_from: 0.0,
                    stool_to: 0.0,
                    has_board: false,
                    has_floor: false,
                    self_collision: true,
                };
                g.step(&step_in);
                c.step(&step_in);
            }
        };

        run_frames(&mut gpu, &mut cpu, &anchors, 5);
        let snap_gpu = gpu.save_standing();
        let snap_cpu = cpu.save_standing();

        // 测试 set_positions + reset_velocities 同步回 GPU 缓冲区
        let shifted: Vec<[f32; 3]> = gpu
            .positions()
            .iter()
            .map(|p| [p[0], p[1], p[2] + 0.25])
            .collect();
        let shifted_anchors: Vec<[f32; 3]> =
            anchors.iter().map(|p| [p[0], p[1], p[2] + 0.25]).collect();
        gpu.set_positions(&shifted);
        cpu.set_positions(&shifted);
        gpu.reset_velocities(0.45);
        cpu.reset_velocities(0.45);
        run_frames(&mut gpu, &mut cpu, &shifted_anchors, 4);
        assert!(gpu.positions()[24][2] > 0.20);
        assert!(max_position_diff(gpu.positions(), cpu.positions()) < 1.0e-3);

        // 恢复站姿快照并继续步进，GPU 与 CPU 应回到原 z≈0 轨迹且高度一致
        gpu.restore_standing(&snap_gpu);
        cpu.restore_standing(&snap_cpu);
        assert!(gpu.velocities().iter().all(|v| v == &[0.0, 0.0, 0.0]));
        run_frames(&mut gpu, &mut cpu, &anchors, 4);
        assert!(gpu.positions()[24][2].abs() < 0.05);
        assert!(max_position_diff(gpu.positions(), cpu.positions()) < 1.0e-3);
    }
}
