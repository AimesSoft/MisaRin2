//! Persistent scene and accumulation buffers for the native wgpu path tracer.
//! Only the final straight RGBA image crosses back to the application.
use super::{
    ATROUS, BLOOM_H, GpuPathTraceScenePacket as Packet, GpuPathTraceUniforms as Uniforms,
    PATHTRACE, TONEMAP,
};
use crate::gpu_compute::{self, Compute};
use wgpu::{BindGroup, Buffer, ComputePipeline, Texture};

fn device() -> Option<&'static Compute> {
    gpu_compute::shared().filter(|g| {
        g.limits.max_storage_buffers_per_shader_stage >= 7
            && g.limits.max_storage_textures_per_shader_stage > 0
    })
}

struct Scene {
    hash: u64,
    nodes: Buffer,
    triangles: Buffer,
    skin: Buffer,
}

struct Environment {
    hash: u64,
    pixels: Buffer,
}

pub struct GpuPathTracerContext {
    gpu: &'static Compute,
    trace: ComputePipeline,
    atrous: ComputePipeline,
    bloom: ComputePipeline,
    tonemap: ComputePipeline,
    scene: Option<Scene>,
    environment: Option<Environment>,
    frame: Option<Frame>,
    last_batch: u64,
}

impl GpuPathTracerContext {
    pub fn is_available() -> bool {
        device().is_some()
    }
    pub fn backend_name() -> &'static str {
        device().map_or("None", |g| g.backend)
    }
    pub fn new() -> Option<Self> {
        let gpu = device()?;
        Some(Self {
            gpu,
            trace: gpu.pipeline(PATHTRACE, "main")?,
            atrous: gpu.pipeline(ATROUS, "main")?,
            bloom: gpu.pipeline(BLOOM_H, "main")?,
            tonemap: gpu.pipeline(TONEMAP, "main")?,
            scene: None,
            environment: None,
            frame: None,
            last_batch: 0,
        })
    }

    pub fn upload_scene(&mut self, packet: &Packet) -> bool {
        self.upload(packet).is_some()
    }

    fn upload(&mut self, p: &Packet) -> Option<()> {
        let required = |w: u32, h: u32| (w as usize).checked_mul(h as usize)?.checked_mul(4);
        if !self.gpu.ready()
            || p.skin_rgba.len() < required(p.skin_width, p.skin_height)?
            || p.env_rgba32f.len() < required(p.env_width, p.env_height)?
        {
            return None;
        }
        let storage = |bytes: &[u8], min: u64| {
            let buf = self.gpu.empty((bytes.len() as u64).max(min))?;
            self.gpu.write(&buf, bytes)?;
            Some(buf)
        };
        if self.scene.as_ref().is_none_or(|s| s.hash != p.scene_hash) {
            let scene = Scene {
                hash: p.scene_hash,
                nodes: storage(p.bvh_nodes_bytes(), 32)?,
                triangles: storage(p.triangles_bytes(), 112)?,
                skin: storage(&p.skin_rgba, 4)?,
            };
            self.scene = Some(scene);
            self.frame = None;
        }
        if self
            .environment
            .as_ref()
            .is_none_or(|e| e.hash != p.env_hash)
        {
            self.environment = Some(Environment {
                hash: p.env_hash,
                pixels: storage(p.env_rgba32f_bytes(), 16)?,
            });
            self.frame = None;
        }
        Some(())
    }

    pub fn render_batch(&mut self, u: &Uniforms, out: &mut [u8]) -> bool {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_BATCH: AtomicU64 = AtomicU64::new(1);
        if self.render(u, out).is_none() {
            self.frame = None;
            return false;
        }
        self.last_batch = NEXT_BATCH.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub(crate) fn last_batch(&self) -> u64 {
        if self.frame.is_some() {
            self.last_batch
        } else {
            0
        }
    }

    /// Keep small interactive buffers warm, release large export targets.
    pub fn release_large_frame(&mut self) {
        if self
            .frame
            .as_ref()
            .is_some_and(|f| u64::from(f.key.0) * u64::from(f.key.1) > 1_048_576)
        {
            self.frame = None;
        }
    }

    fn render(&mut self, u: &Uniforms, out: &mut [u8]) -> Option<()> {
        let max = self.gpu.limits.max_texture_dimension_2d;
        if u.width == 0
            || u.height == 0
            || u.width > max
            || u.height > max
            || u64::from(u.width) * u64::from(u.height) * 4 > out.len() as u64
        {
            return None;
        }
        let key = (u.width, u.height, u.denoise_enabled != 0);
        if self.frame.as_ref().is_none_or(|f| f.key != key) {
            self.frame = None;
            self.frame = Some(Frame::new(self, key)?);
        }
        let f = self.frame.as_ref()?;
        self.gpu.write(&f.uniforms, u.as_bytes())?;
        let mut encoder = self.gpu.encoder();
        let grid = [u.width.div_ceil(8), u.height.div_ceil(8), 1];
        self.gpu
            .dispatch(&mut encoder, &self.trace, &f.trace, grid)?;
        for round in &f.rounds {
            self.gpu.dispatch(&mut encoder, &self.atrous, round, grid)?;
        }
        if u.transparent_bg == 0 && u.bloom_strength > 0.001 && u.width >= 4 && u.height >= 4 {
            self.gpu.dispatch(
                &mut encoder,
                &self.bloom,
                &f.bloom,
                [(u.width / 2).div_ceil(8), (u.height / 2).div_ceil(8), 1],
            )?;
        }
        self.gpu
            .dispatch(&mut encoder, &self.tonemap, &f.tonemap, grid)?;
        encoder.copy_texture_to_buffer(
            f.color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &f.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(f.stride),
                    rows_per_image: None,
                },
            },
            f.color.size(),
        );
        self.gpu.submit_read(encoder, &f.staging, |bytes| {
            let width = u.width as usize * 4;
            for (src, dst) in bytes
                .chunks_exact(f.stride as usize)
                .zip(out.chunks_exact_mut(width))
            {
                dst.copy_from_slice(&src[..width]);
            }
        })
    }
}

struct Frame {
    key: (u32, u32, bool),
    uniforms: Buffer,
    trace: BindGroup,
    rounds: Vec<BindGroup>,
    bloom: BindGroup,
    tonemap: BindGroup,
    color: Texture,
    stride: u32,
    staging: Buffer,
}

impl Frame {
    fn new(ctx: &GpuPathTracerContext, key: (u32, u32, bool)) -> Option<Self> {
        let (width, height, denoise) = key;
        let g = ctx.gpu;
        let scene = ctx.scene.as_ref()?;
        let env = ctx.environment.as_ref()?;
        let pixels = u64::from(width) * u64::from(height);
        // A valid single binding can still be too large in aggregate. Account
        // for both accumulation planes, scratch, bloom, output and row pitch.
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = pixels * (48 + 32 + 32 + if denoise { 32 } else { 0 } + 4 + 4)
            + u64::from(stride) * u64::from(height);
        let budget_mib = if cfg!(any(target_os = "android", target_os = "ios")) {
            384
        } else {
            1536
        };
        if bytes > budget_mib * 1024 * 1024 {
            return None;
        }
        let bw = (width / 2).max(1);
        let bh = (height / 2).max(1);
        let uniforms = g.buffer(
            size_of::<Uniforms>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        )?;
        let gbuf = g.empty(pixels * 48)?;
        let radiance = g.empty(pixels * 32)?;
        let a = g.empty(pixels * 32)?;
        let trace = g.bind(
            &ctx.trace,
            &[
                &uniforms,
                &scene.nodes,
                &scene.triangles,
                &scene.skin,
                &env.pixels,
                &radiance,
                &gbuf,
                &a,
            ],
        )?;
        let mut rounds = Vec::new();
        let final_color = if denoise {
            let b = g.empty(pixels * 32)?;
            for (step, src, dst) in [(1u32, &a, &b), (2, &b, &a), (4, &a, &b)] {
                let step = g.uniform(bytemuck::bytes_of(&[step, 0, 0, 0]))?;
                rounds.push(g.bind(&ctx.atrous, &[&uniforms, &step, &gbuf, src, dst])?);
            }
            b
        } else {
            a
        };
        let dims = g.uniform(bytemuck::bytes_of(&[bw, bh, 0, 0]))?;
        let half = g.empty(u64::from(bw) * u64::from(bh) * 16)?;
        let post = [&uniforms, &dims, &gbuf, &final_color, &half];
        let bloom = g.bind(&ctx.bloom, &post)?;
        let color = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("MC bake"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = color.create_view(&Default::default());
        let mut entries: Vec<_> = post
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::TextureView(&view),
        });
        let tonemap = g.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MC tonemap"),
            layout: &ctx.tonemap.get_bind_group_layout(0),
            entries: &entries,
        });
        let staging = g.readback(u64::from(stride) * u64::from(height))?;
        Some(Self {
            key,
            uniforms,
            trace,
            rounds,
            bloom,
            tonemap,
            color,
            stride,
            staging,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BedrockGeometryModel, PathTraceOptions, ProgressiveBakeSession, build_bedrock_model_mesh,
    };

    // Exercise the actual GPU entry points without the session's CPU fallback
    // masking a failed shader, stale accumulation or a padded final row.
    #[test]
    fn gpu_batches_preserve_accumulation_and_row_padding() {
        let Some(mut ctx) = GpuPathTracerContext::new() else {
            assert!(!cfg!(target_os = "macos") && !GpuPathTracerContext::is_available());
            return;
        };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/bedrock_models/armor_steve.json");
        let mesh = build_bedrock_model_mesh(BedrockGeometryModel::from_file(path, None).unwrap());
        let mut opts = PathTraceOptions::preset_sunrise_water(129, 95);
        opts.samples = 4;
        let session = ProgressiveBakeSession::new(&mesh, None, None, None, &opts).unwrap();
        let mut packet = Packet::from_session(&session);
        let mut u = packet.uniforms;
        let len = (u.width * u.height * 4) as usize;
        let mut split = vec![0; len + 4];
        split[len..].fill(42);
        assert!(!ctx.render_batch(&u, &mut split));
        assert!(ctx.upload_scene(&packet));
        assert!(!ctx.render_batch(&u, &mut split[..len - 1]));
        u.batch_samples = 2;
        assert!(ctx.render_batch(&u, &mut split));
        assert!(ctx.upload_scene(&packet));
        u.reset_accum = 0;
        u.sample_offset = 2;
        assert!(ctx.render_batch(&u, &mut split));
        assert_eq!(&split[len..], &[42; 4]);
        assert!(split[..len].chunks_exact(4).all(|p| p[3] == 255));
        let mut whole = vec![0; len];
        u.batch_samples = 4;
        u.reset_accum = 1;
        u.sample_offset = 0;
        assert!(ctx.render_batch(&u, &mut whole));
        assert!(whole.iter().zip(&split).all(|(a, b)| a.abs_diff(*b) <= 1));
        assert!(whole.chunks_exact(4).any(|p| p[0] > 30));
        u.denoise_enabled = 0;
        u.transparent_bg = 1;
        u.show_ground = 0;
        assert!(ctx.render_batch(&u, &mut whole));
        assert!(whole.chunks_exact(4).any(|p| p[3] == 0));
        assert!(whole.chunks_exact(4).any(|p| p[3] == 255));
        packet.skin_rgba.clear();
        assert!(!ctx.upload_scene(&packet));
    }
}
