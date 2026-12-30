//! Shared native compute device. The web bridge runs the same viewport kernels
//! asynchronously via WebGPU. Never poll a device from the browser event loop.
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use wgpu::{Buffer, BufferUsages as Usage, ComputePipeline, Device, Queue};
pub use {bytemuck, wgpu};

pub struct Compute {
    pub device: Device,
    pub queue: Queue,
    pub backend: &'static str,
    pub limits: wgpu::Limits,
    pub fragment_storage: bool,
    failed: Arc<AtomicBool>,
    pipelines: Mutex<Vec<Kernel>>,
}

struct Kernel {
    source: &'static str,
    entry: &'static str,
    compiled: Arc<OnceLock<Option<ComputePipeline>>>,
}

/// Device discovery may stall for hundreds of milliseconds on first use.
/// Run it outside the application lock, without starting any render job.
#[cfg(not(target_family = "wasm"))]
pub fn warm_up() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("gpu-init".into())
            .spawn(|| {
                let _ = shared();
            });
    });
}

#[cfg(not(target_family = "wasm"))]
pub fn shared() -> Option<&'static Compute> {
    static GPU: OnceLock<Option<Compute>> = OnceLock::new();
    GPU.get_or_init(|| pollster::block_on(Compute::new()))
        .as_ref()
        .filter(|g| g.ready())
}

impl Compute {
    pub(crate) async fn new() -> Option<Self> {
        let adapter = wgpu::Instance::default()
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .ok()?;
        let info = adapter.get_info();
        let flags = adapter.get_downlevel_capabilities().flags;
        if info.device_type == wgpu::DeviceType::Cpu
            || !flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
        {
            return None;
        }
        let backend = match info.backend {
            wgpu::Backend::Metal => "Metal",
            wgpu::Backend::Vulkan => "Vulkan",
            wgpu::Backend::Dx12 => "DX12",
            wgpu::Backend::Gl => "OpenGL",
            #[cfg(target_family = "wasm")]
            wgpu::Backend::BrowserWebGpu => "WebGPU",
            _ => return None,
        };
        let caps = adapter.limits();
        // Only request limits used by our shaders, including the large per-pixel
        // arrays for 4K tracing. Downlevel GPUs may still run smaller kernels.
        let mut limits = wgpu::Limits::downlevel_defaults()
            .using_resolution(caps.clone())
            .using_alignment(caps.clone());
        limits.max_storage_buffers_per_shader_stage =
            caps.max_storage_buffers_per_shader_stage.min(8);
        limits.max_storage_buffer_binding_size = caps.max_storage_buffer_binding_size;
        limits.max_buffer_size = caps.max_buffer_size;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("MisaRin compute"),
                required_limits: limits.clone(),
                ..Default::default()
            })
            .await
            .map_err(|e| log::warn!("wgpu {backend}: {e}"))
            .ok()?;
        let failed = Arc::new(AtomicBool::new(false));
        let error = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e| {
            error.store(true, Ordering::Release);
            log::error!("wgpu: {e}");
            #[cfg(test)]
            eprintln!("wgpu: {e}");
        }));
        let lost = failed.clone();
        device.set_device_lost_callback(move |reason, message| {
            lost.store(true, Ordering::Release);
            log::warn!("wgpu device lost ({reason:?}): {message}");
        });
        Some(Self {
            device,
            queue,
            backend,
            limits,
            fragment_storage: flags.contains(wgpu::DownlevelFlags::FRAGMENT_STORAGE),
            failed,
            pipelines: Mutex::default(),
        })
    }

    pub fn ready(&self) -> bool {
        !self.failed.load(Ordering::Acquire)
    }

    pub fn buffer(&self, size: u64, usage: Usage) -> Option<Buffer> {
        let size = size.max(4).checked_next_multiple_of(4)?;
        if !self.ready()
            || size > self.limits.max_buffer_size
            || (usage.contains(Usage::STORAGE)
                && size > u64::from(self.limits.max_storage_buffer_binding_size))
            || (usage.contains(Usage::UNIFORM)
                && size > u64::from(self.limits.max_uniform_buffer_binding_size))
        {
            return None;
        }
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        });
        self.ready().then_some(buf)
    }

    pub fn empty(&self, size: u64) -> Option<Buffer> {
        self.buffer(size, Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST)
    }
    pub fn storage(&self, data: &[u8]) -> Option<Buffer> {
        let buf = self.empty(data.len() as u64)?;
        self.write(&buf, data)?;
        Some(buf)
    }
    pub fn uniform(&self, data: &[u8]) -> Option<Buffer> {
        let buf = self.buffer(data.len() as u64, Usage::UNIFORM | Usage::COPY_DST)?;
        self.write(&buf, data)?;
        Some(buf)
    }
    pub fn write(&self, buf: &Buffer, data: &[u8]) -> Option<()> {
        if !self.ready() || data.len() as u64 > buf.size() || !data.len().is_multiple_of(4) {
            return None;
        }
        if !data.is_empty() {
            self.queue.write_buffer(buf, 0, data);
        }
        self.ready().then_some(())
    }
    pub fn readback(&self, size: u64) -> Option<Buffer> {
        self.buffer(size, Usage::MAP_READ | Usage::COPY_DST)
    }
    pub fn encoder(&self) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&Default::default())
    }
    /// Map once per batch, waiting for this submission only. Validate the
    /// completion before publishing any pixels or physics state to the CPU.
    #[cfg(not(target_family = "wasm"))]
    pub fn submit_read<T>(
        &self,
        encoder: wgpu::CommandEncoder,
        staging: &Buffer,
        read: impl FnOnce(&[u8]) -> T,
    ) -> Option<T> {
        if !self.ready() {
            return None;
        }
        let submission = self.queue.submit([encoder.finish()]);
        if !self.ready() {
            return None;
        }
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |status| {
            let _ = tx.send(status);
        });
        let result = self.device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(15)),
        });
        // Another worker may poll the shared device concurrently and own our
        // callback. Wait for its delivery instead of racing it with try_recv.
        if let Err(err) = result {
            self.failed.store(true, Ordering::Release);
            log::warn!("wgpu 提交未完成，已切回 CPU {err}");
            staging.unmap();
            return None;
        }
        match rx.recv_timeout(std::time::Duration::from_secs(1)) {
            Ok(Ok(())) if self.ready() => {}
            Ok(Err(_)) => {
                self.failed.store(true, Ordering::Release);
                return None;
            }
            _ => {
                self.failed.store(true, Ordering::Release);
                staging.unmap();
                return None;
            }
        }
        let output = read(&slice.get_mapped_range());
        staging.unmap();
        Some(output)
    }

    pub fn pipeline(&self, source: &'static str, entry: &'static str) -> Option<ComputePipeline> {
        if !self.ready() {
            return None;
        }
        // Only protect lookup and insertion. Driver compilation for one tool
        // must not delay unrelated jobs or recompile an already requested kernel.
        let slot = {
            let mut cache = self.pipelines.lock().ok()?;
            if let Some(k) = cache.iter().find(|k| {
                k.entry == entry && (std::ptr::eq(k.source, source) || k.source == source)
            }) {
                Arc::clone(&k.compiled)
            } else {
                let compiled = Arc::new(OnceLock::new());
                cache.push(Kernel {
                    source,
                    entry,
                    compiled: Arc::clone(&compiled),
                });
                compiled
            }
        };
        slot.get_or_init(|| {
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(entry),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
            if !self.ready() {
                return None;
            }
            let pipeline = self
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                });
            self.ready().then_some(pipeline)
        })
        .clone()
    }
    pub fn bind(&self, pipeline: &ComputePipeline, buffers: &[&Buffer]) -> Option<wgpu::BindGroup> {
        let entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        self.ready().then_some(group)
    }
    pub fn dispatch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &ComputePipeline,
        group: &wgpu::BindGroup,
        grid: [u32; 3],
    ) -> Option<()> {
        if !self.ready()
            || grid
                .iter()
                .any(|&n| n == 0 || n > self.limits.max_compute_workgroups_per_dimension)
        {
            return None;
        }
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(grid[0], grid[1], grid[2]);
        Some(())
    }
}
