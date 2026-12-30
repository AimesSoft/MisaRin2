//! Interactive, single-sample HandRef renderer for Metal, DX12, Vulkan/GLES and WebGPU.
//! Render into the viewport's existing straight RGBA8 frame store. Keep the same device,
//! pipelines, texture uploads, mesh buffers and readback allocation across requests.

mod mesh;
use super::{
    HandRefCamera, HandRefLight, HandRefShading, HandRefShadingMode, RenderMesh, SHADOW_MAP_SIZE,
    ViewportOverlay, draw_overlay,
};
use mesh::{Mesh, Scene, Vertex, scene_uniform};
use std::sync::{Arc, Mutex};
use wgpu::{
    BindingResource, BufferUsages, Color, Device, RenderPipeline, TextureFormat, TextureUsages,
    TextureView,
};

const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth24Plus;
const SHADER: &str = concat!(
    include_str!("gpu/preview.wgsl"),
    "\n",
    include_str!("gpu/lighting.wgsl"),
    "\n",
    include_str!("gpu/line.wgsl")
);

fn texture(
    device: &Device,
    label: &str,
    (width, height): (u32, u32),
    format: TextureFormat,
    usage: TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn target(device: &Device, label: &str, size: (u32, u32), format: TextureFormat) -> TextureView {
    let mut usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
    if format == COLOR {
        usage |= TextureUsages::COPY_SRC;
    }
    texture(device, label, size, format, usage).create_view(&Default::default())
}

fn uniform<T>(device: &Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("HandRef uniform"),
        size: size_of::<T>() as u64,
        usage: BufferUsages::COPY_DST | BufferUsages::UNIFORM,
        mapped_at_creation: false,
    })
}

fn bind(
    device: &Device,
    pipeline: &RenderPipeline,
    group: u32,
    resources: &[(u32, BindingResource<'_>)],
) -> wgpu::BindGroup {
    let entries: Vec<_> = resources
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("HandRef bindings"),
        layout: &pipeline.get_bind_group_layout(group),
        entries: &entries,
    })
}

struct Pipelines {
    shadow: RenderPipeline,
    surface: RenderPipeline,
    ridge: RenderPipeline,
    composite: RenderPipeline,
}

impl Pipelines {
    fn new(device: &Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("HandRef preview"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let build = |vertex: &str, fragment: Option<&str>, colors: usize, geometry: bool| {
            let outputs = vec![Some(COLOR.into()); colors];
            let vertices = [Vertex::LAYOUT];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment.unwrap_or(vertex)),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if geometry { &vertices } else { &[] },
                },
                primitive: wgpu::PrimitiveState {
                    // The light sees front faces only. The main pass uses the material's sidedness.
                    cull_mode: fragment.is_none().then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: geometry.then_some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: fragment.map(|name| wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    targets: &outputs,
                }),
                multiview: None,
                cache: None,
            })
        };
        Self {
            shadow: build("shadow_vertex", None, 0, true),
            surface: build("vertex_main", Some("shade"), 3, true),
            ridge: build("fullscreen", Some("ridge_field"), 1, false),
            composite: build("fullscreen", Some("composite"), 1, false),
        }
    }
}

struct Frame {
    size: (u32, u32),
    color: TextureView,
    normals: TextureView,
    line_depth: TextureView,
    depth: TextureView,
    ridge: TextureView,
    line: TextureView,
    ridge_bind: wgpu::BindGroup,
    line_bind: wgpu::BindGroup,
    stride: u32,
    readback: wgpu::Buffer,
}

impl Frame {
    fn new(gpu: &PreviewGpu, size: (u32, u32)) -> Self {
        let device = &gpu.device;
        let color = target(device, "HandRef color", size, COLOR);
        let normals = target(device, "HandRef normals", size, COLOR);
        let depth = texture(
            device,
            "HandRef depth",
            size,
            DEPTH,
            TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let line_depth = target(device, "HandRef packed depth", size, COLOR);
        let ridge = target(device, "HandRef ridge", size, COLOR);
        let line = target(device, "HandRef line art", size, COLOR);
        let ridge_bind = bind(
            device,
            &gpu.pipelines.ridge,
            0,
            &[(3, BindingResource::TextureView(&normals))],
        );
        let line_bind = bind(
            device,
            &gpu.pipelines.composite,
            0,
            &[
                (0, gpu.scene.as_entire_binding()),
                (3, BindingResource::TextureView(&normals)),
                (4, BindingResource::TextureView(&line_depth)),
                (5, BindingResource::TextureView(&color)),
                (6, BindingResource::TextureView(&ridge)),
                (7, BindingResource::Sampler(&gpu.linear)),
            ],
        );
        let stride = (size.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HandRef RGBA readback"),
            size: stride as u64 * size.1 as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            size,
            color,
            normals,
            line_depth,
            depth,
            ridge,
            line,
            ridge_bind,
            line_bind,
            stride,
            readback,
        }
    }

    fn copy(&self, encoder: &mut wgpu::CommandEncoder, line: bool) {
        let texture = if line { &self.line } else { &self.color }.texture();
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
    }

    async fn read(&self, device: &Device) -> Result<Vec<u8>, String> {
        let buffer = self.readback.slice(..);
        let (tx, rx) = futures_channel::oneshot::channel();
        buffer.map_async(wgpu::MapMode::Read, move |status| {
            let _ = tx.send(status);
        });
        // Native callers run on the preview worker. Browsers deliver map completions via
        // the event loop, so never poll, block or spin on the JS thread.
        #[cfg(not(target_family = "wasm"))]
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(|e| e.to_string())?;
        #[cfg(target_family = "wasm")]
        let _ = device;
        rx.await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let data = buffer.get_mapped_range();
        let width = self.size.0 as usize * 4;
        let mut rgba = Vec::with_capacity(width * self.size.1 as usize);
        for row in data.chunks_exact(self.stride as usize) {
            rgba.extend_from_slice(&row[..width]);
        }
        drop(data);
        self.readback.unmap();
        Ok(rgba)
    }
}

/// Single-owner renderer. Use one instance per render worker, including on the web.
pub struct PreviewGpu {
    device: Device,
    queue: wgpu::Queue,
    backend: String,
    failure: Arc<Mutex<Option<String>>>,
    pipelines: Pipelines,
    scene: wgpu::Buffer,
    shadow: TextureView,
    shadow_bind: wgpu::BindGroup,
    surface_bind: wgpu::BindGroup,
    linear: wgpu::Sampler,
    meshes: Vec<Mesh>,
    vertices: Vec<Vertex>,
    frame: Option<Frame>,
}

impl PreviewGpu {
    pub async fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err("HandRef 未找到硬件图形适配器".into());
        }
        // No compute, storage textures, or other optional features required.
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("HandRef preview"),
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let failure = Arc::new(Mutex::new(None));
        let errors = Arc::clone(&failure);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            *errors.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
        }));
        let lost = Arc::clone(&failure);
        device.set_device_lost_callback(move |reason, message| {
            *lost.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(format!("HandRef GPU {reason:?}: {message}"));
        });
        // Check shader/layout errors before using the inferred bind group layouts.
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = Pipelines::new(&device);
        if let Some(e) = device.pop_error_scope().await {
            return Err(e.to_string());
        }
        let scene = uniform::<Scene>(&device);
        let shadow = target(
            &device,
            "HandRef shadow",
            (SHADOW_MAP_SIZE as u32, SHADOW_MAP_SIZE as u32),
            DEPTH,
        );
        let linear_desc = wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        };
        let linear = device.create_sampler(&linear_desc);
        let comparison = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..linear_desc
        });
        let shadow_bind = bind(
            &device,
            &pipelines.shadow,
            0,
            &[(0, scene.as_entire_binding())],
        );
        let surface_bind = bind(
            &device,
            &pipelines.surface,
            0,
            &[
                (0, scene.as_entire_binding()),
                (1, BindingResource::TextureView(&shadow)),
                (2, BindingResource::Sampler(&comparison)),
            ],
        );
        let gpu = Self {
            device,
            queue,
            backend: format!("{:?}", info.backend),
            failure,
            pipelines,
            scene,
            shadow,
            shadow_bind,
            surface_bind,
            linear,
            meshes: Vec::new(),
            vertices: Vec::new(),
            frame: None,
        };
        gpu.check()?;
        Ok(gpu)
    }

    fn check(&self) -> Result<(), String> {
        match self
            .failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// Render the supplied scene at native pixel density, including screen-space gizmos.
    pub async fn render(
        &mut self,
        meshes: &[RenderMesh],
        camera: &HandRefCamera,
        light: &HandRefLight,
        shading: &HandRefShading,
        overlay: Option<&ViewportOverlay>,
        size: (u32, u32),
    ) -> Result<Vec<u8>, String> {
        self.check()?;
        let (w, h) = size;
        let limits = self.device.limits();
        if w == 0
            || h == 0
            || w.max(h) > limits.max_texture_dimension_2d
            || (w as u64 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64) * h as u64
                > limits.max_buffer_size
        {
            return Err("HandRef 视口尺寸超出 GPU 限制".into());
        }
        self.upload(meshes)?;
        let params = scene_uniform(meshes, camera, light, shading, size);
        self.queue
            .write_buffer(&self.scene, 0, bytemuck::bytes_of(&params));
        if self.frame.as_ref().is_none_or(|f| f.size != size) {
            self.frame = Some(Frame::new(self, size));
        }
        let frame = self.frame.as_ref().ok_or("HandRef 视口分配失败")?;
        self.check()?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let line = shading.mode == HandRefShadingMode::LineArt;
        if !line || shading.line_shade {
            self.geometry(&mut encoder, &[], &self.shadow, true);
        }
        let [r, g, b] = shading.background.map(f64::from);
        let bg = if shading.transparent_bg {
            Color::TRANSPARENT
        } else {
            Color { r, g, b, a: 1. }
        };
        self.geometry(
            &mut encoder,
            &[
                attachment(&frame.color, bg, true),
                attachment(&frame.normals, Color::TRANSPARENT, line),
                attachment(&frame.line_depth, Color::TRANSPARENT, line),
            ],
            &frame.depth,
            false,
        );
        if line {
            for (target, pipeline, group) in [
                (&frame.ridge, &self.pipelines.ridge, &frame.ridge_bind),
                (&frame.line, &self.pipelines.composite, &frame.line_bind),
            ] {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[attachment(target, Color::TRANSPARENT, true)],
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        frame.copy(&mut encoder, line);
        self.queue.submit([encoder.finish()]);
        self.check()?;
        let mut rgba = frame.read(&self.device).await?;
        self.check()?;
        if let Some(overlay) = overlay {
            draw_overlay(&mut rgba, w as usize, h as usize, overlay);
        }
        Ok(rgba)
    }

    fn geometry(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        colors: &[Option<wgpu::RenderPassColorAttachment<'_>>],
        depth: &TextureView,
        shadow: bool,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: colors,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: if shadow {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let (pipeline, group) = if shadow {
            (&self.pipelines.shadow, &self.shadow_bind)
        } else {
            (&self.pipelines.surface, &self.surface_bind)
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        for mesh in &self.meshes {
            mesh.draw(&mut pass, shadow);
        }
    }
}

fn attachment(
    view: &TextureView,
    clear: Color,
    keep: bool,
) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear),
            store: if keep {
                wgpu::StoreOp::Store
            } else {
                wgpu::StoreOp::Discard
            },
        },
    })
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests;
