//! 全 6 端原生 GPU Compute + CPU 回退双后端 1:1 布料物理求解器封装。
//!
//! - macOS / iOS : `Metal` (`native/gpu_cloth_metal.mm`)
//! - Windows     : `D3D11` (`native/gpu_cloth_d3d11.cpp`, `cs_5_0`, `<= 4` UAVs)
//! - Linux       : `OpenGL 4.3` (`native/gpu_cloth_gl.c`)
//! - Android     : `GLES 3.1` (`native/gpu_cloth_gles.c`)
//! - Web         : `WebGPU` (`cloth_wgsl.rs` `"MRCL"` v2 协议，无 WebGPU 时回退 WASM CPU)
//! - CPU 回退    : `CPU (Rayon)` (`solver_cpu.rs`)

mod abi;
mod ffi;
mod step;
#[cfg(test)]
mod tests;

pub use abi::{
    GPU_CLOTH_FLAG_DIRECTIONAL, GPU_CLOTH_FLAG_DRIVE_GRAB, GPU_CLOTH_FLAG_DRIVE_LIFT,
    GPU_CLOTH_FLAG_FOLLOW, GPU_CLOTH_FLAG_WOVEN, GPU_CLOTH_GRID_TABLE_SIZE, GpuClothButtonPull,
    GpuClothClosure, GpuClothEdge, GpuClothGripItem, GpuClothGroup, GpuClothHinge, GpuClothParams,
    GpuClothPlane, GpuClothVertexDyn, GpuClothWeaveElement,
};
pub use ffi::{is_native_gpu_cloth_available, native_gpu_cloth_backend_name};

use crate::handref::garment::pattern::{ButtonClosure, ClothPattern};
use crate::handref::garment::solver_cpu::{
    BuiltClothTopology, COMPRESSION_COMPLIANCE, ClothFastener, ClothStateSnapshot, CpuClothSolver,
};
use ffi::RawGpuClothHandle;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
use ffi::{
    misarin_gpu_cloth_create_context, misarin_gpu_cloth_upload_mesh,
    misarin_gpu_cloth_upload_state,
};
use std::collections::HashSet;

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
