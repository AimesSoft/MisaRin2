//! Native offscreen Z-buffer for interactive views. Draws share the compute
//! device but never touch the canvas surface. Each caller owns its geometry
//! and pipeline, and can discard a failed frame before falling back to CPU.

use crate::gpu_compute::{self, Compute};
use std::sync::OnceLock;
use wgpu::{BufferUsages as Buffers, TextureFormat, TextureUsages as Textures};

/// Compute availability alone does not guarantee fragment storage on
/// downlevel GL devices. Check before packing meshes or compiling shaders.
pub fn device(bindings: u32) -> Option<&'static Compute> {
    gpu_compute::shared().filter(|gpu| {
        gpu.fragment_storage
            && bindings <= gpu.limits.max_storage_buffers_per_shader_stage
            && cfg!(target_endian = "little")
    })
}

pub struct Raster<const N: usize = 4> {
    shader: &'static str,
    pipeline: OnceLock<wgpu::RenderPipeline>,
}

impl<const N: usize> Raster<N> {
    pub const fn new(shader: &'static str) -> Self {
        Self {
            shader,
            pipeline: OnceLock::new(),
        }
    }

    fn compile(&self, gpu: &Compute) -> wgpu::RenderPipeline {
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("3D preview"),
                source: wgpu::ShaderSource::Wgsl(self.shader.into()),
            });
        let attributes: [_; N] = std::array::from_fn(|i| wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: (i * 16) as u64,
            shader_location: i as u32,
        });
        let vertex = wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex<N>>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        };
        gpu.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("3D preview"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    buffers: &[vertex],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
    }

    /// Triangle list, optional index buffer, read-only fragment resources.
    /// Returns tightly packed straight RGBA8, regardless of device row pitch.
    pub fn draw(
        &self,
        size: (u32, u32),
        clear: [u8; 4],
        vertices: &[Vertex<N>],
        indices: Option<&[u32]>,
        data: &[&[u8]],
    ) -> Option<Vec<u8>> {
        #[cfg(test)]
        if CPU_ONLY.get() {
            return None;
        }
        let gpu = device(u32::try_from(data.len()).ok()?)?;
        let (w, h) = size;
        if w == 0
            || h == 0
            || w.max(h) > gpu.limits.max_texture_dimension_2d
            || vertices.is_empty()
            || indices.is_some_and(|i| i.is_empty())
        {
            return None;
        }
        let pipeline = self.pipeline.get_or_init(|| self.compile(gpu));
        if !gpu.ready() {
            return None;
        }
        let bufs = data
            .iter()
            .map(|bytes| gpu.storage(bytes))
            .collect::<Option<Vec<_>>>()?;
        let entries = bufs
            .iter()
            .enumerate()
            .map(|(i, buf)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: buf.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let upload = |bytes: &[u8], usage| {
            let buf = gpu.buffer(bytes.len() as u64, usage | Buffers::COPY_DST)?;
            gpu.write(&buf, bytes)?;
            Some(buf)
        };
        let vertex = upload(
            bytemuck::cast_slice(vertices.as_flattened()),
            Buffers::VERTEX,
        )?;
        let index = match indices {
            Some(items) => Some(upload(bytemuck::cast_slice(items), Buffers::INDEX)?),
            None => None,
        };
        let target = |format, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("3D preview"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: Textures::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            })
        };
        let color = target(TextureFormat::Rgba8Unorm, Textures::COPY_SRC);
        let depth = target(TextureFormat::Depth32Float, Textures::empty());
        let stride = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = gpu.readback(u64::from(stride) * u64::from(h))?;
        let mut encoder = gpu.encoder();
        {
            let [r, g, b, a] = clear.map(|x| f64::from(x) / 255.0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth.create_view(&Default::default()),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.set_vertex_buffer(0, vertex.slice(..));
            if let (Some(buf), Some(indices)) = (&index, indices) {
                pass.set_index_buffer(buf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            } else {
                pass.draw(0..vertices.len() as u32, 0..1);
            }
        }
        encoder.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            color.size(),
        );
        let rgba = gpu.submit_read(encoder, &readback, |bytes| {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for row in bytes.chunks_exact(stride as usize) {
                rgba.extend_from_slice(&row[..w as usize * 4]);
            }
            rgba
        })?;
        #[cfg(test)]
        DRAW_COUNT.set(DRAW_COUNT.get() + 1);
        Some(rgba)
    }
}

/// Clip position followed by shader-specific attributes.
pub type Vertex<const N: usize = 4> = [[f32; 4]; N];

#[cfg(test)]
thread_local! {
    pub(crate) static CPU_ONLY: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    pub(crate) static DRAW_COUNT: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};
}
