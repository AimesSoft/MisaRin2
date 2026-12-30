//! Per-frame stepping, uniform parameter construction, and WebGPU blob export for `UnifiedClothSolver`.

use super::UnifiedClothSolver;
use super::abi::{
    GPU_CLOTH_FLAG_DIRECTIONAL, GPU_CLOTH_FLAG_DRIVE_GRAB, GPU_CLOTH_FLAG_DRIVE_LIFT,
    GPU_CLOTH_FLAG_FOLLOW, GPU_CLOTH_FLAG_WOVEN, GPU_CLOTH_GRID_TABLE_SIZE, GpuClothGripItem,
    GpuClothParams, GpuClothPlane, GpuClothVertexDyn, MIN_CONTACTS, MIN_CROSSINGS,
};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
))]
use super::ffi::misarin_gpu_cloth_step;
use crate::handref::garment::cloth_wgsl::pack_cloth_webgpu_blob;
use crate::handref::garment::solver_cpu::{
    COMPRESSED_GAP, CONTACT_SLACK, ClothStepInput, DEFAULT_SUBSTEPS, DriveMode, GRAVITY,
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
use std::f32::consts::SQRT_2;

impl UnifiedClothSolver {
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
