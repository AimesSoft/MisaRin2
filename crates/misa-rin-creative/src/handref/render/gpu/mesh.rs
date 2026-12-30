//! Cached uploads shared by camera-only frames. Buffers never alias temporary mesh addresses.

use std::sync::Arc;

use super::super::{
    BASE_LIGHT_DISTANCE, CameraBasis, DEFAULT_SHADOW_EXTENT, DEG_TO_RAD, NEAR_PLANE,
    ResolvedMeshMaterial, resolve_lighting, srgb_to_linear,
};
use super::{PreviewGpu, bind, texture, uniform};
use crate::handref::types::{
    GrayTexture, HandRefCamera, HandRefLight, HandRefShading, HandRefShadingMode, RenderMesh,
};
use glam::Vec3;
use wgpu::{BindingResource, BufferUsages, TextureFormat, TextureUsages};

pub(super) type Scene = [[f32; 4]; 16];
type Material = [[f32; 4]; 4];

// Pack the Rust camera and studio lighting into the vec4 rows in preview.wgsl.
pub(super) fn scene_uniform(
    meshes: &[RenderMesh],
    camera: &HandRefCamera,
    light: &HandRefLight,
    shading: &HandRefShading,
    (width, height): (u32, u32),
) -> Scene {
    let camera = CameraBasis::from_camera(camera, width, height);
    let l = resolve_lighting(&camera, light);
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let points = || {
        meshes
            .iter()
            .flat_map(|m| m.positions.iter())
            .copied()
            .map(Vec3::from_array)
            .filter(|p| p.is_finite())
    };
    for p in points() {
        min = min.min(p);
        max = max.max(p);
    }
    let center = if min.is_finite() {
        (min + max) * 0.5
    } else {
        Vec3::ZERO
    };
    let radius = points()
        .map(|p| p.distance_squared(center))
        .fold(0.0, f32::max)
        .sqrt();
    let extent = (1.06 * radius).max(DEFAULT_SHADOW_EXTENT);
    let scale = extent / DEFAULT_SHADOW_EXTENT;
    let distance = BASE_LIGHT_DISTANCE * scale;
    let near = 0.05 * scale;
    let hint = if l.key_dir.y.abs() < 0.95 {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let right = hint.cross(l.key_dir).normalize();
    let up = l.key_dir.cross(right).normalize();
    let mode = match shading.mode {
        HandRefShadingMode::Skin => 0.,
        HandRefShadingMode::Notan => 1.,
        HandRefShadingMode::LineArt => 2.,
    };
    let angle = shading.line_threshold_deg.clamp(1., 89.) * DEG_TO_RAD;
    let row = |v: Vec3, w: f32| v.extend(w).to_array();
    [
        row(camera.eye, NEAR_PLANE),
        row(camera.right, camera.focal_y / camera.aspect),
        row(camera.up, camera.focal_y),
        row(camera.back, 2.0 / (camera.focal_y * height as f32)),
        row(l.key_dir, 0.),
        row(l.key_color * l.key_intensity, 0.),
        row(l.rim_dir, 0.),
        row(l.rim_color * l.rim_intensity, 0.),
        row(l.hemi_sky * l.hemi_intensity, l.env_intensity),
        row(l.hemi_ground * l.hemi_intensity, 0.),
        row(center, scale),
        row(right / extent, distance - near),
        row(up / extent, 1.0 / (2.0 * distance - near)),
        row(srgb_to_linear(Vec3::from_array(shading.skin_tone)), 0.),
        [
            mode,
            shading.notan_threshold,
            shading.line_shade as u8 as f32,
            shading.toon_steps as f32,
        ],
        [
            2. - 2. * angle.cos(),
            2. - 2. * (angle + 10. * DEG_TO_RAD).cos(),
            shading.line_width.clamp(0.5, 8.),
            shading.transparent_bg as u8 as f32,
        ],
    ]
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    uv: [f32; 2],
    part: f32,
}
impl Vertex {
    pub(super) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x2,4=>Float32],
    };
}

pub(super) struct Mesh {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    last_vertices: Vec<Vertex>,
    last_indices: Vec<u32>,
    seam: Option<Arc<GrayTexture>>,
    material: wgpu::Buffer,
    group: wgpu::BindGroup,
}

fn upload_seam(gpu: &PreviewGpu, image: Option<&GrayTexture>) -> wgpu::TextureView {
    let (w, h, data) = image
        .filter(|im| {
            im.width > 0
                && im.height > 0
                && im.data.len() == (im.width as usize) * (im.height as usize)
        })
        .map_or((1, 1, &[255u8][..]), |im| {
            (im.width, im.height, im.data.as_slice())
        });
    let map = texture(
        &gpu.device,
        "HandRef seam",
        (w, h),
        TextureFormat::R8Unorm,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    gpu.queue.write_texture(
        map.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w),
            rows_per_image: None,
        },
        map.size(),
    );
    map.create_view(&Default::default())
}

fn stream_buffer(gpu: &PreviewGpu, size: u64, usage: BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("HandRef mesh stream"),
        size,
        usage: BufferUsages::COPY_DST | usage,
        mapped_at_creation: false,
    })
}

impl Mesh {
    fn new(gpu: &PreviewGpu, mesh: &RenderMesh) -> Self {
        let seam = mesh.seam_texture.clone();
        let view = upload_seam(gpu, seam.as_deref());
        let material = uniform::<Material>(&gpu.device);
        let group = bind(
            &gpu.device,
            &gpu.pipelines.surface,
            1,
            &[
                (0, material.as_entire_binding()),
                (1, BindingResource::TextureView(&view)),
                (2, BindingResource::Sampler(&gpu.linear)),
            ],
        );
        Self {
            vertex: stream_buffer(
                gpu,
                (mesh.positions.len() * size_of::<Vertex>()) as u64,
                BufferUsages::VERTEX,
            ),
            index: stream_buffer(
                gpu,
                (mesh.indices.len() * size_of::<u32>()) as u64,
                BufferUsages::INDEX,
            ),
            last_vertices: Vec::new(),
            last_indices: Vec::new(),
            seam,
            material,
            group,
        }
    }

    fn fits(&self, m: &RenderMesh) -> bool {
        self.vertex.size() >= (m.positions.len() * size_of::<Vertex>()) as u64
            && self.index.size() >= (m.indices.len() * size_of::<u32>()) as u64
            && match (&self.seam, &m.seam_texture) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
    fn update(&mut self, queue: &wgpu::Queue, mesh: &RenderMesh, scratch: &mut Vec<Vertex>) {
        let mat = ResolvedMeshMaterial::from_mesh(mesh);
        let f = mat.finish;
        let params: Material = [
            [
                f.roughness,
                f.specular_intensity,
                f.sheen,
                f.sheen_roughness,
            ],
            [
                f.clearcoat,
                f.clearcoat_roughness,
                mat.use_sss as u8 as f32,
                mat.seam_bump_scale,
            ],
            mat.sheen_color_lin.extend(0.).to_array(),
            [
                (mat.use_sss && !mat.has_vertex_color) as u8 as f32,
                mesh.double_sided as u8 as f32,
                mat.seam_texture.is_some() as u8 as f32,
                0.,
            ],
        ];
        queue.write_buffer(&self.material, 0, bytemuck::bytes_of(&params));
        scratch.clear();
        let colors = mesh.colors.as_deref().unwrap_or_default();
        let uvs = mesh.uvs.as_deref().unwrap_or_default();
        let parts = mesh.part_ids.as_deref().unwrap_or_default();
        scratch.extend(
            mesh.positions
                .iter()
                .enumerate()
                .map(|(i, &position)| Vertex {
                    position,
                    normal: mesh.normals.get(i).copied().unwrap_or([0., 0., 1.]),
                    color: colors.get(i).copied().unwrap_or(mesh.base_color),
                    uv: uvs.get(i).copied().unwrap_or_default(),
                    part: parts.get(i).copied().unwrap_or(mesh.part_id as f32),
                }),
        );
        let bytes: &[u8] = bytemuck::cast_slice(scratch);
        if bytes != bytemuck::cast_slice::<_, u8>(&self.last_vertices) {
            queue.write_buffer(&self.vertex, 0, bytes);
            std::mem::swap(scratch, &mut self.last_vertices);
        }
        if self.last_indices != mesh.indices {
            queue.write_buffer(&self.index, 0, bytemuck::cast_slice(&mesh.indices));
            self.last_indices.clone_from(&mesh.indices);
        }
    }
    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, shadow: bool) {
        if !shadow {
            pass.set_bind_group(1, &self.group, &[]);
        }
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.last_indices.len() as u32, 0, 0..1);
    }
}

impl PreviewGpu {
    pub(super) fn upload(&mut self, meshes: &[RenderMesh]) -> Result<(), String> {
        let mut count = 0;
        let limits = self.device.limits();
        for m in meshes
            .iter()
            .filter(|m| !m.indices.is_empty() && !m.positions.is_empty())
        {
            if m.indices.len() > u32::MAX as usize
                || m.indices.iter().any(|&i| i as usize >= m.positions.len())
                || (m.positions.len() * size_of::<Vertex>()) as u64 > limits.max_buffer_size
                || (m.indices.len() * 4) as u64 > limits.max_buffer_size
                || m.seam_texture
                    .as_ref()
                    .is_some_and(|t| t.width.max(t.height) > limits.max_texture_dimension_2d)
            {
                return Err("HandRef 网格或纹理超出 GPU 限制".into());
            }
            if self.meshes.get(count).is_none_or(|cache| !cache.fits(m)) {
                let slot = Mesh::new(self, m);
                if count == self.meshes.len() {
                    self.meshes.push(slot)
                } else {
                    self.meshes[count] = slot;
                }
            }
            self.meshes[count].update(&self.queue, m, &mut self.vertices);
            count += 1;
        }
        self.meshes.truncate(count);
        Ok(())
    }
}
