//! GPU compute cloth solver `#[repr(C)]` ABI structures and static layout assertions.

use std::mem::{offset_of, size_of};

pub const GPU_CLOTH_GRID_TABLE_SIZE: u32 = 16384;

pub const GPU_CLOTH_FLAG_DIRECTIONAL: u32 = 1 << 0;
pub const GPU_CLOTH_FLAG_FOLLOW: u32 = 1 << 1;
pub const GPU_CLOTH_FLAG_DRIVE_GRAB: u32 = 1 << 2;
pub const GPU_CLOTH_FLAG_DRIVE_LIFT: u32 = 1 << 3;
pub const GPU_CLOTH_FLAG_WOVEN: u32 = 1 << 4;

pub(super) const MIN_CONTACTS: u32 = 1 << 17;
pub(super) const MIN_CROSSINGS: u32 = 1 << 12;

// ============================================================================
// 1. 与 cloth.wgsl 对应的 #[repr(C)] 结构
// ============================================================================

/// 256 bytes = 16 × float4
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuClothButtonPull {
    pub eye_v: u32,
    pub button_v: u32,
    pub eye_edge_v: u32,
    pub button_edge_v: u32,
}

/// 32 bytes = 2 × float4
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
pub struct GpuClothPlane {
    pub normal: [f32; 3],
    pub offset: f32,
    pub sweep: [f32; 3],
    pub active: f32,
}

/// 16 bytes = 1 × float4
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
pub struct GpuClothGroup {
    pub start: u32,
    pub count: u32,
    pub pad0: u32,
    pub pad1: u32,
}

/// 80 bytes = 5 × float4
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
#[derive(bytemuck::Pod, bytemuck::Zeroable, Debug, Clone, Copy, Default)]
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
