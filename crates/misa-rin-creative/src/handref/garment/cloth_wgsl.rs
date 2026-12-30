//! 原生和浏览器的 wgpu 布料求解器共用 WGSL 和调度表。
//! 保留 `MRCL` v2 拓扑与初始状态的导出接口供外部使用。
//! 实时物理直接更新驻留设备的网格，执行以下计算。
//! - 机织正交各向异性 3×3 耦合三角形单元 `cloth_solve_weave`
//! - 沿边交替拉伸 `cloth_solve_stretch`、`cloth_hold_fabric` 与高张力保护
//! - 离散薄壳弯曲与屈服折痕 `cloth_solve_bend`
//! - 纽扣竖槽闭合 `cloth_solve_buttons` 与解扣正弦拨开 `cloth_release_buttons`
//! - 连续点-面/边-边空间哈希自碰撞、多层协同跟随 `cloth_follow_together`、安全行程上限 `cloth_bound_moves`、
//!   Volino `cloth_untangle`、8-pass 定点累加 `cloth_solve_self_collision` (`pushApart`) 与接触阻尼 `cloth_damp_contacts`。
//! 每个计算入口静态引用的存储缓冲严格 `<= 8` 个，满足浏览器默认 `maxStorageBuffersPerShaderStage = 8` 上限。

use crate::handref::garment::solver_gpu::{
    GpuClothButtonPull, GpuClothClosure, GpuClothEdge, GpuClothGroup, GpuClothHinge,
    GpuClothParams, GpuClothWeaveElement,
};

/// WebGPU 布料网格二进制协议魔数（`"MRCL"`）。
pub const GPU_CLOTH_BLOB_MAGIC: [u8; 4] = *b"MRCL";
/// 协议版本号（v2：含 256B `GpuClothParams`、三角形面、机织单元与解扣拨开对）。
pub const GPU_CLOTH_BLOB_VERSION: u32 = 2;
/// 固定头部字节数（64 字节 = 4 × 16B）。
pub const GPU_CLOTH_BLOB_HEADER_BYTES: usize = 64;

/// 原生 wgpu 与浏览器 WebGPU 共用的布料物理内核。
pub const CLOTH_WGSL_SOURCE: &str = include_str!("solver_gpu/cloth.wgsl");

/// `"MRCL"` v2 WebGPU 布料网格二进制包头（用于校验和快速解析）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClothWebGpuHeader {
    pub version: u32,
    pub vertex_count: u32,
    pub edge_count: u32,
    pub edge_group_count: u32,
    pub hinge_count: u32,
    pub hinge_group_count: u32,
    pub closure_count: u32,
    pub face_count: u32,
    pub weave_count: u32,
    pub weave_group_count: u32,
    pub pull_count: u32,
    pub grounded: u32,
}

/// 将完整 1:1 布料网格、机织单元与拓扑打包为 `"MRCL"` v2 二进制流，供 Web 端 `navigator.gpu` 零解析上传。
#[allow(clippy::too_many_arguments)]
pub fn pack_cloth_webgpu_blob(
    params: &GpuClothParams,
    pos_inv_mass: &[[f32; 4]],
    vel_xyz0: &[[f32; 4]],
    rest_pos: &[[f32; 4]],
    faces_xyzw: &[[u32; 4]],
    edges: &[GpuClothEdge],
    edge_groups: &[GpuClothGroup],
    hinges: &[GpuClothHinge],
    hinge_groups: &[GpuClothGroup],
    weave_elements: &[GpuClothWeaveElement],
    weave_groups: &[GpuClothGroup],
    closures: &[GpuClothClosure],
    button_pulls: &[GpuClothButtonPull],
    grounded: bool,
) -> Vec<u8> {
    let parts: [&[u8]; 13] = [
        bytemuck::bytes_of(params),
        bytemuck::cast_slice(pos_inv_mass),
        bytemuck::cast_slice(vel_xyz0),
        bytemuck::cast_slice(rest_pos),
        bytemuck::cast_slice(faces_xyzw),
        bytemuck::cast_slice(edges),
        bytemuck::cast_slice(edge_groups),
        bytemuck::cast_slice(hinges),
        bytemuck::cast_slice(hinge_groups),
        bytemuck::cast_slice(weave_elements),
        bytemuck::cast_slice(weave_groups),
        bytemuck::cast_slice(closures),
        bytemuck::cast_slice(button_pulls),
    ];
    let total_bytes = GPU_CLOTH_BLOB_HEADER_BYTES + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_bytes);
    out.extend_from_slice(&GPU_CLOTH_BLOB_MAGIC);
    out.extend_from_slice(&GPU_CLOTH_BLOB_VERSION.to_le_bytes());
    out.extend_from_slice(&(pos_inv_mass.len() as u32).to_le_bytes());
    out.extend_from_slice(&(edges.len() as u32).to_le_bytes());
    out.extend_from_slice(&(edge_groups.len() as u32).to_le_bytes());
    out.extend_from_slice(&(hinges.len() as u32).to_le_bytes());
    out.extend_from_slice(&(hinge_groups.len() as u32).to_le_bytes());
    out.extend_from_slice(&(closures.len() as u32).to_le_bytes());
    out.extend_from_slice(&(faces_xyzw.len() as u32).to_le_bytes());
    out.extend_from_slice(&(weave_elements.len() as u32).to_le_bytes());
    out.extend_from_slice(&(weave_groups.len() as u32).to_le_bytes());
    out.extend_from_slice(&(button_pulls.len() as u32).to_le_bytes());
    out.extend_from_slice(&(u32::from(grounded)).to_le_bytes());
    out.resize(GPU_CLOTH_BLOB_HEADER_BYTES, 0);

    for bytes in parts {
        out.extend_from_slice(bytes);
    }
    out
}

/// 校验并解析 `"MRCL"` 二进制协议包头。
pub fn parse_cloth_webgpu_header(blob: &[u8]) -> Result<ClothWebGpuHeader, String> {
    if blob.len() < GPU_CLOTH_BLOB_HEADER_BYTES {
        return Err("MRCL 二进制包长度不足".into());
    }
    if blob[0..4] != GPU_CLOTH_BLOB_MAGIC {
        return Err("MRCL 魔数不匹配".into());
    }
    let u32_at = |off: usize| -> u32 {
        u32::from_le_bytes([blob[off], blob[off + 1], blob[off + 2], blob[off + 3]])
    };
    let version = u32_at(4);
    if version != GPU_CLOTH_BLOB_VERSION {
        return Err(format!("不支持的 MRCL 版本: {version}"));
    }
    Ok(ClothWebGpuHeader {
        version,
        vertex_count: u32_at(8),
        edge_count: u32_at(12),
        edge_group_count: u32_at(16),
        hinge_count: u32_at(20),
        hinge_group_count: u32_at(24),
        closure_count: u32_at(28),
        face_count: u32_at(32),
        weave_count: u32_at(36),
        weave_group_count: u32_at(40),
        pull_count: u32_at(44),
        grounded: u32_at(48),
    })
}
