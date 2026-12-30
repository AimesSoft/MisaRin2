//! Build one compute pass per frame. Each dispatch with a range uses an
//! aligned dynamic uniform offset so all substeps can be submitted together.
use super::abi::*;
use super::kernels::Kernel::{self, *};

pub(super) struct Dispatch {
    pub kernel: Kernel,
    pub groups: u32,
    pub offset: Option<u32>,
}

pub(super) struct Schedule {
    pub commands: Vec<Dispatch>,
    pub bytes: Vec<u8>,
    alignment: usize,
}

impl Schedule {
    pub fn new(alignment: u32) -> Self {
        Self {
            commands: Vec::new(),
            bytes: Vec::new(),
            alignment: alignment.max(16) as usize,
        }
    }

    fn emit(&mut self, kernel: Kernel, n: u32, offset: Option<u32>) {
        if n > 0 {
            self.commands.push(Dispatch {
                kernel,
                groups: n.div_ceil(64),
                offset,
            });
        }
    }

    fn range(&mut self, start: u32, count: u32, step: u32, flags: u32) -> Option<u32> {
        let at = self.bytes.len();
        self.bytes.resize(at + self.alignment, 0);
        self.bytes[at..at + 16].copy_from_slice(bytemuck::bytes_of(&[start, count, step, flags]));
        Some(at as u32)
    }

    fn sweep(
        &mut self,
        kernel: Kernel,
        groups: &[GpuClothGroup],
        reverse: bool,
        step: u32,
        flags: u32,
    ) {
        for i in 0..groups.len() {
            let group = &groups[if reverse { groups.len() - 1 - i } else { i }];
            let off = self.range(group.start, group.count, step, flags);
            self.emit(kernel, group.count, off);
        }
    }

    pub fn build(
        &mut self,
        p: &GpuClothParams,
        edges: &[GpuClothGroup],
        hinges: &[GpuClothGroup],
        weave: &[GpuClothGroup],
    ) {
        self.commands.clear();
        self.bytes.clear();
        let n = p.vertex_count;
        let stride = n.next_multiple_of(64);
        let grab = p.sim_flags & GPU_CLOTH_FLAG_DRIVE_GRAB != 0 && p.grip_count > 0;
        let drive = grab || p.sim_flags & GPU_CLOTH_FLAG_DRIVE_LIFT != 0;
        let follow = p.sim_flags & GPU_CLOTH_FLAG_FOLLOW != 0;
        let directional = p.sim_flags & GPU_CLOTH_FLAG_DIRECTIONAL != 0;
        let woven = p.sim_flags & GPU_CLOTH_FLAG_WOVEN != 0 && p.weave_count > 0;
        let (membrane, groups) = if woven {
            (Weave, weave)
        } else {
            (Stretch, edges)
        };
        let collision = p.self_collision_enabled != 0;
        let interval = (p.search_interval as u32).max(1);
        let grounded = p.has_floor != 0;
        self.emit(InitFrame, n, None);
        for first in 0..p.substeps {
            let step = first + 1;
            let vertex = self.range(0, n, step, 0);
            let strided = self.range(0, stride, step, 0);
            if grab {
                self.emit(Pull, 1, None);
            } else if !drive && (first == 0 || !grounded || !follow) {
                self.emit(FollowAnchors, n, None);
            }
            if collision && first % interval == 0 {
                if drive {
                    self.emit(FollowDrag, n, None);
                    self.sweep(Transport, edges, false, step, 0);
                    self.sweep(Transport, edges, true, step, 0);
                }
                self.emit(PredictMoves, n, None);
                self.emit(ClearCounts, 1, None);
                let grid = p.grid_table_size;
                let hash = self.range(0, grid, step, 0);
                self.emit(ClearHash, grid, hash);
                self.emit(BuildHash, n, None);
                self.emit(FindCrowded, n, None);
                let headers = self.range(0, grid * 2, step, 0);
                self.emit(ClearHash, grid * 2, headers);
                if p.face_count > 0 {
                    self.emit(GridFaces, p.face_count, None);
                    self.emit(FindCrossings, 4 * p.edge_count, None);
                    self.emit(FindFaceContacts, 4 * n, None);
                }
                self.emit(ClearHash, grid * 2, headers);
                self.emit(GridEdges, p.edge_count, None);
                self.emit(FindEdgeContacts, 4 * p.edge_count, None);
                self.emit(LimitCounts, 1, None);
            }
            self.emit(Integrate, n, vertex);
            if p.release_step + (first as f32) < p.release_steps {
                self.emit(ReleaseButtons, p.pull_count, vertex);
            }
            let reverse = directional && first % 2 == 1;
            self.sweep(membrane, groups, reverse, step, u32::from(woven));
            self.sweep(Bend, hinges, false, step, 0);
            self.sweep(membrane, groups, !reverse, step, 0);
            if grab || woven {
                for backwards in [false, true] {
                    if grab {
                        self.emit(Hold, 1, None);
                    }
                    self.sweep(membrane, groups, backwards, step, 0);
                }
            }
            if grab && !woven {
                self.emit(Hold, 1, None);
                self.sweep(Stretch, edges, false, step, 1);
            }
            self.emit(Buttons, p.closure_count, None);
            self.emit(Constrain, n, vertex);
            if collision {
                self.emit(MeasureStart, stride, strided);
                if follow {
                    let rounds = if !grounded {
                        6
                    } else if first == 0 {
                        16
                    } else {
                        4
                    };
                    for _ in 0..rounds {
                        self.emit(FollowTogether, stride, strided);
                        self.emit(ApplyTogether, n, vertex);
                    }
                }
                self.emit(BoundMoves, stride, strided);
                self.emit(Untangle, stride, strided);
                for _ in 0..8 {
                    self.emit(SelfColl, stride, strided);
                    self.emit(ApplyPushes, n, vertex);
                }
                if drive {
                    self.emit(SweepDrag, stride, strided);
                    self.emit(LimitDrag, n, None);
                }
            }
            self.emit(UpdateVel, n, None);
            if collision {
                self.emit(DampContacts, stride, strided);
                self.emit(ApplyDamping, n, None);
            }
            if p.internal_damping > 0. {
                self.sweep(DampInternal, edges, false, step, 0);
            }
        }
    }
}
