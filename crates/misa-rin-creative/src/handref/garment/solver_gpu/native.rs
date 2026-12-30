//! The topology lives on the device. Each step uploads only external forces,
//! contact planes and ranges. Positions, velocities and contact bits share one
//! readback so the CPU solver can resume from the last complete frame.
use super::{UnifiedClothSolver as Solver, abi::*, kernels::SPECS, schedule::Schedule};
#[cfg(not(target_family = "wasm"))]
use crate::gpu_compute;
use crate::gpu_compute::Compute;
use bytemuck::{bytes_of, cast_slice};
use wgpu::{BindGroup, Buffer, BufferUsages as Usage, ComputePipeline};

const PARAMS: usize = 0;
const RANGES: usize = 1;
const POSITION: usize = 2;
const VELOCITY: usize = 4;
const DYNAMIC: usize = 12;
const PLANES: usize = 13;
const GRIP: usize = 14;
const FLAGS: usize = 21;

#[cfg(not(target_family = "wasm"))]
type Shared<T> = &'static T;
#[cfg(target_family = "wasm")]
type Shared<T> = std::rc::Rc<T>;

#[cfg(not(target_family = "wasm"))]
pub(super) fn device() -> Option<&'static Compute> {
    gpu_compute::shared().filter(|g| g.limits.max_storage_buffers_per_shader_stage >= 8)
}

pub(super) struct Cloth {
    gpu: Shared<Compute>,
    pipelines: Shared<[ComputePipeline]>,
    buffers: Vec<Buffer>,
    bindings: Vec<BindGroup>,
    readback: Buffer,
    schedule: Schedule,
}

impl Cloth {
    #[cfg(not(target_family = "wasm"))]
    pub fn new(s: &Solver) -> Option<Self> {
        let gpu = device()?;
        Self::create(s, gpu, super::kernels::pipelines(gpu)?)
    }

    pub fn create(
        s: &Solver,
        gpu: Shared<Compute>,
        pipelines: Shared<[ComputePipeline]>,
    ) -> Option<Self> {
        let n = s.cpu.positions.len() as u64;
        if n == 0 {
            return None;
        }
        let nf = s.gpu_faces.len() as u64;
        let ne = s.gpu_edges.len() as u64;
        let cc = (MIN_CONTACTS as u64).max(36 * n);
        let xc = (MIN_CROSSINGS as u64).max(ne);
        let table = u64::from(GPU_CLOTH_GRID_TABLE_SIZE) * 2;
        // A runtime-sized WGSL array still needs one valid element if the
        // current garment has no hinges, fasteners or weave elements.
        let upload = |data: &[u8], stride: u64| {
            let buffer = gpu.empty(stride.max(data.len() as u64))?;
            gpu.write(&buffer, data)?;
            Some(buffer)
        };
        let uniform = Usage::UNIFORM | Usage::COPY_DST;
        // Buffer order is the binding number in cloth.wgsl.
        let buffers = vec![
            gpu.buffer(256, uniform)?,
            gpu.buffer(16, uniform)?,
            gpu.empty(n * 16)?,
            gpu.empty(n * 16)?,
            gpu.empty(n * 16)?,
            upload(cast_slice(s.cpu.rest_pos_slice()), 16)?,
            upload(cast_slice(&s.gpu_faces), 16)?,
            upload(cast_slice(&s.gpu_edges), 32)?,
            upload(cast_slice(&s.gpu_hinges), 32)?,
            upload(cast_slice(&s.gpu_weave_elements), 64)?,
            upload(cast_slice(&s.gpu_closures), 32)?,
            upload(cast_slice(&s.gpu_button_pulls), 16)?,
            gpu.empty(n * 80)?,
            gpu.empty(n * 32)?,
            gpu.empty(n * 16)?,
            gpu.empty(16)?,
            gpu.empty(n * 16)?,
            gpu.empty(n * 32)?,
            gpu.empty(n * 16)?,
            gpu.empty((table + n.max(nf).max(ne)) * 4)?,
            gpu.empty(nf.max(ne).max(1) * 16)?,
            gpu.empty(n * 4)?,
            gpu.empty(cc * 16)?,
            gpu.empty(xc * 8)?,
            gpu.empty(16)?,
            gpu.empty(cc * 4)?,
            gpu.empty(cc * 16)?,
            gpu.empty(cc * 16)?,
            gpu.empty(n * 16)?,
            gpu.empty(n * 4)?,
        ];
        let ctx = Self {
            pipelines,
            buffers,
            bindings: Vec::new(),
            readback: gpu.readback(n * 36)?,
            schedule: Schedule::new(gpu.limits.min_uniform_buffer_offset_alignment),
            gpu,
        };
        ctx.upload_state(s)?;
        Some(ctx)
    }

    pub fn upload_state(&self, s: &Solver) -> Option<()> {
        let data = |value: &[[f32; 3]], mass: bool| -> Vec<[f32; 4]> {
            value
                .iter()
                .enumerate()
                .map(|(i, &[x, y, z])| [x, y, z, if mass { s.inv_mass[i] } else { 0. }])
                .collect()
        };
        self.gpu.write(
            &self.buffers[POSITION],
            cast_slice(&data(&s.cpu.positions, true)),
        )?;
        self.gpu.write(
            &self.buffers[VELOCITY],
            cast_slice(&data(&s.cpu.velocities, false)),
        )
    }

    fn prepare_bindings(&mut self) -> Option<()> {
        let bytes = self.schedule.bytes.len() as u64;
        if bytes > self.buffers[RANGES].size() {
            // The binding is 16 bytes. The *allocation* may span thousands
            // of independent, aligned dispatch ranges.
            let size = bytes.checked_next_power_of_two()?;
            if size > self.gpu.limits.max_buffer_size || size > u32::MAX as u64 {
                return None;
            }
            self.buffers[RANGES] = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Cloth ranges"),
                size,
                usage: Usage::UNIFORM | Usage::COPY_DST,
                mapped_at_creation: false,
            });
            self.bindings.clear();
        }
        if self.bindings.is_empty() {
            for (&(name, slots), pipeline) in SPECS.iter().zip(self.pipelines.iter()) {
                let entries: Vec<_> = slots
                    .iter()
                    .map(|&binding| {
                        let buffer = &self.buffers[binding as usize];
                        let resource = if binding as usize == RANGES {
                            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer,
                                offset: 0,
                                size: wgpu::BufferSize::new(16),
                            })
                        } else {
                            buffer.as_entire_binding()
                        };
                        wgpu::BindGroupEntry { binding, resource }
                    })
                    .collect();
                self.bindings.push(
                    self.gpu
                        .device
                        .create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some(name),
                            layout: &pipeline.get_bind_group_layout(0),
                            entries: &entries,
                        }),
                );
            }
        }
        self.gpu.write(&self.buffers[RANGES], &self.schedule.bytes)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn step(&mut self, s: &mut Solver, p: &GpuClothParams) -> Option<()> {
        let encoder = self.encode(s, p)?;
        self.gpu
            .submit_read(encoder, &self.readback, |data| Self::apply(s, data))?
    }

    #[cfg(target_family = "wasm")]
    pub fn submit(&mut self, s: &Solver, p: &GpuClothParams) -> Option<Buffer> {
        let encoder = self.encode(s, p)?;
        self.gpu.queue.submit([encoder.finish()]);
        self.gpu.ready().then(|| self.readback.clone())
    }

    fn encode(&mut self, s: &Solver, p: &GpuClothParams) -> Option<wgpu::CommandEncoder> {
        let g = &self.gpu;
        g.write(&self.buffers[PARAMS], bytes_of(p))?;
        g.write(&self.buffers[DYNAMIC], cast_slice(&s.dyn_scratch))?;
        g.write(&self.buffers[PLANES], cast_slice(&s.planes_scratch))?;
        g.write(&self.buffers[GRIP], cast_slice(&s.grip_scratch))?;
        self.schedule.build(
            p,
            &s.gpu_edge_groups,
            &s.gpu_hinge_groups,
            &s.gpu_weave_groups,
        );
        self.prepare_bindings()?;
        let g = &self.gpu;
        let mut encoder = g.encoder();
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            let mut previous = None;
            for cmd in &self.schedule.commands {
                if cmd.groups > g.limits.max_compute_workgroups_per_dimension {
                    return None;
                }
                let idx = cmd.kernel as usize;
                if previous != Some(idx) {
                    pass.set_pipeline(&self.pipelines[idx]);
                    previous = Some(idx);
                }
                pass.set_bind_group(0, &self.bindings[idx], cmd.offset.as_slice());
                pass.dispatch_workgroups(cmd.groups, 1, 1);
            }
        }
        let n = u64::from(p.vertex_count);
        for (slot, offset, len) in [
            (POSITION, 0, 16 * n),
            (VELOCITY, 16 * n, 16 * n),
            (FLAGS, 32 * n, 4 * n),
        ] {
            encoder.copy_buffer_to_buffer(&self.buffers[slot], 0, &self.readback, offset, len);
        }
        Some(encoder)
    }

    pub fn apply(s: &mut Solver, data: &[u8]) -> Option<()> {
        let n = s.cpu.positions.len();
        if data.len() != n.checked_mul(36)? {
            return None;
        }
        let (state, flags) = data.split_at(32 * n);
        let state: &[[f32; 4]] = bytemuck::try_cast_slice(state).ok()?;
        if !state.iter().all(|v| v[..3].iter().all(|x| x.is_finite())) {
            return None;
        }
        let flags: &[u32] = bytemuck::try_cast_slice(flags).ok()?;
        let (pos, vel) = state.split_at(n);
        for i in 0..n {
            s.cpu.positions[i].copy_from_slice(&pos[i][..3]);
            s.cpu.velocities[i].copy_from_slice(&vel[i][..3]);
            s.out_touched_raw[i] = u8::from(flags[i] & 6 != 0);
        }
        Some(())
    }
}
