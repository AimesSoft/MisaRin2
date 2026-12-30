use crate::bedrock_model::{BedrockAnimation, BedrockModelMesh};
use crate::bedrock_renderer::{
    BedrockRenderError, CloudNoiseTexture, GRID_VIEW_FILL_RATIO, RenderViewMode,
    SINGLE_VIEW_FILL_RATIO, TextureView, compute_camera_framing, resolve_frame_mesh,
    validate_render_dimensions,
};
use crate::gpu_pathtracer::{
    GpuPathTraceScenePacket, GpuPathTracerContext, gpu_safe_batch_spp, try_with_shared_gpu_context,
};
use glam::{DVec3, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::bvh::{BvhTree, OwnedTexture};
use super::environment::HdrEnvMap;
use super::integrator::{ViewCamera, trace_primary_sample};
use super::math::{RngState, aces_filmic};
use super::postprocess::{
    apply_hdr_bloom, atrous_denoise_scalar, atrous_denoise_vec3, linear_to_srgb_f32,
};
use super::{
    GroundMaterialKind, PathTraceOptions, SURFACE_TAG_GROUND, SURFACE_TAG_MODEL, SURFACE_TAG_SKY,
};

// ============================================================================
// 10. 渐进式路径追踪会话 ProgressiveBakeSession 与一次性导出入口
// ============================================================================

/// 渐进式蒙特卡洛路径追踪会话，供实时预览 Worker 分批累积样本并随时取消。
pub struct ProgressiveBakeSession {
    options: PathTraceOptions,
    width: usize,
    height: usize,
    bvh: BvhTree,
    texture: Option<OwnedTexture>,
    env: Arc<HdrEnvMap>,
    cameras: Vec<ViewCamera>,
    grid_dims: Option<(u32, u32)>,
    ground_y: f32,
    extent: f32,
    bevel_width: f32,
    ray_eps: f32,

    // 每像素累加缓冲
    diffuse_sum: Vec<[f32; 3]>,
    specular_sum: Vec<[f32; 3]>,
    albedo_sum: Vec<[f32; 3]>,
    normal_sum: Vec<[f32; 3]>,
    depth_sum: Vec<f32>,
    alpha_sum: Vec<f32>,
    shadow_catch_sum: Vec<f32>,
    pub(super) surface_tag: Vec<u8>,
    albedo_counts: Vec<u32>,
    sample_counts: Vec<u32>,
    completed_samples: u32,

    // 原生 GPU Compute 路径追踪惰性缓存
    gpu_packet: Option<GpuPathTraceScenePacket>,
    gpu_rgba: Option<Vec<u8>>,
    gpu_batch: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GpuBatchOutcome {
    Completed,
    Cancelled,
    Failed,
}

impl ProgressiveBakeSession {
    /// 创建渐进式路径追踪会话（构建 BVH 与获取缓存的 HDR 环境贴图）。
    pub fn new(
        base_model: &BedrockModelMesh,
        texture: Option<TextureView<'_>>,
        animation: Option<(&BedrockAnimation, f64)>,
        cloud_noise: Option<&CloudNoiseTexture>,
        options: &PathTraceOptions,
    ) -> Result<Self, BedrockRenderError> {
        let opts = options.sanitized();
        validate_render_dimensions(opts.width, opts.height)?;

        let mesh = resolve_frame_mesh(base_model, animation);
        let fill_ratio = match opts.view_mode {
            RenderViewMode::Single => SINGLE_VIEW_FILL_RATIO,
            RenderViewMode::Quad | RenderViewMode::SixView => GRID_VIEW_FILL_RATIO,
        };
        let framing = compute_camera_framing(base_model, &mesh, fill_ratio);

        let (extent, model_offset, ground_y) = if let Some(f) = framing {
            let offset = DVec3::new(-f.target.x, -f.target.y, -f.target.z);
            let gy = base_model.mesh.bounds_min.y - f.target.y;
            (f.extent, offset, gy as f32)
        } else {
            (32.0, DVec3::ZERO, -16.0)
        };

        let bvh = BvhTree::build(&mesh, model_offset);
        let owned_tex = texture.map(|t| {
            OwnedTexture::from_view(
                t,
                base_model.model.texture_width,
                base_model.model.texture_height,
            )
        });
        let env = HdrEnvMap::get_or_build(&opts, cloud_noise);

        let (cameras, grid_dims) = build_view_cameras(&opts, extent, fill_ratio);
        let w = opts.width as usize;
        let h = opts.height as usize;
        let n = w * h;

        // 0.02 格微倒角宽度（以 MC 模型的体素尺度自适应上限）
        let bevel_width = ((0.02 * extent) as f32).clamp(0.08, 0.36);
        let ray_eps = ((extent * 1e-4) as f32).clamp(1e-4, 0.02);

        Ok(Self {
            options: opts,
            width: w,
            height: h,
            bvh,
            texture: owned_tex,
            env,
            cameras,
            grid_dims,
            ground_y,
            extent: extent as f32,
            bevel_width,
            ray_eps,
            diffuse_sum: Vec::new(),
            specular_sum: Vec::new(),
            albedo_sum: Vec::new(),
            normal_sum: Vec::new(),
            depth_sum: Vec::new(),
            alpha_sum: Vec::new(),
            shadow_catch_sum: Vec::new(),
            surface_tag: vec![SURFACE_TAG_SKY; n],
            albedo_counts: Vec::new(),
            sample_counts: Vec::new(),
            completed_samples: 0,
            gpu_packet: None,
            gpu_rgba: None,
            gpu_batch: 0,
        })
    }

    /// 优先在原生 GPU 上下文执行 `batch_spp` 轮路径追踪采样；
    /// - 内部按像素量自动执行防 Windows DXGI/TDR 2 秒超时的安全分批 Dispatch；
    /// - 若 `cancel` 置位则立即停止并返回 `false`（不触发 CPU 回退）；
    /// - 若 `gpu` 为 `None` 或任意 GPU 调用失败，无缝静默回退至纯 Rust CPU `render_samples`。
    pub fn render_samples_with_gpu(
        &mut self,
        gpu: &mut Option<GpuPathTracerContext>,
        batch_spp: u32,
        cancel: Option<&AtomicBool>,
    ) -> bool {
        if is_cancelled(cancel) {
            return false;
        }
        if batch_spp == 0 {
            return true;
        }
        // Once CPU accumulation is live, keep it authoritative for this session.
        if self.sample_counts.is_empty()
            && let Some(ctx) = gpu.as_mut()
        {
            let before = self.completed_samples;
            match self.render_samples_on_gpu_ctx(ctx, batch_spp, cancel) {
                GpuBatchOutcome::Completed => return true,
                GpuBatchOutcome::Cancelled => return false,
                GpuBatchOutcome::Failed => {
                    self.completed_samples = before;
                    ctx.release_large_frame();
                }
            }
        }
        self.render_samples(batch_spp, cancel)
    }

    fn render_samples_on_gpu_ctx(
        &mut self,
        ctx: &mut GpuPathTracerContext,
        batch_spp: u32,
        cancel: Option<&AtomicBool>,
    ) -> GpuBatchOutcome {
        if is_cancelled(cancel) {
            return GpuBatchOutcome::Cancelled;
        }
        if batch_spp == 0 {
            return GpuBatchOutcome::Completed;
        }

        if self.gpu_packet.is_none() {
            self.gpu_packet = Some(GpuPathTraceScenePacket::from_session(self));
        }
        let packet_uploaded = self
            .gpu_packet
            .as_ref()
            .is_some_and(|packet| ctx.upload_scene(packet));
        if !packet_uploaded {
            return GpuBatchOutcome::Failed;
        }

        let sub_view_count = self
            .gpu_packet
            .as_ref()
            .map_or(1, GpuPathTraceScenePacket::sub_view_count);

        if sub_view_count <= 1 {
            // A worker may reuse this device for an export or a different
            // preview between two batches, even with identical scene hashes.
            let target = self.completed_samples.saturating_add(batch_spp);
            let mut offset = if self.gpu_batch != 0 && ctx.last_batch() == self.gpu_batch {
                self.completed_samples
            } else {
                0
            };
            let max_step = gpu_safe_batch_spp(self.width as u32, self.height as u32);
            let required_bytes = self.width * self.height * 4;
            let mut rgba_buf = self
                .gpu_rgba
                .take()
                .filter(|buf| buf.len() == required_bytes)
                .unwrap_or_else(|| vec![0u8; required_bytes]);

            let mut remaining = target - offset;
            while remaining > 0 {
                if is_cancelled(cancel) {
                    if self.completed_samples > 0 {
                        self.gpu_rgba = Some(rgba_buf);
                    }
                    return GpuBatchOutcome::Cancelled;
                }
                let step = max_step.min(remaining);
                let reset_accum = offset == 0;
                let mut uniforms = self.gpu_packet.as_ref().unwrap().uniforms;
                uniforms.width = self.width as u32;
                uniforms.height = self.height as u32;
                uniforms.sample_offset = offset;
                uniforms.batch_samples = step;
                uniforms.total_samples = offset.saturating_add(step);
                uniforms.reset_accum = u32::from(reset_accum);

                if !ctx.render_batch(&uniforms, &mut rgba_buf) {
                    return GpuBatchOutcome::Failed;
                }

                offset = offset.saturating_add(step);
                self.completed_samples = offset;
                self.gpu_batch = ctx.last_batch();
                remaining = remaining.saturating_sub(step);
            }

            self.gpu_rgba = Some(rgba_buf);
            return GpuBatchOutcome::Completed;
        }

        // 多视图（Quad / SixView）：逐格渲染至 target_total_spp 后拼装回完整画布并绘制网格分隔线
        let target_total_spp = self.completed_samples.saturating_add(batch_spp);
        let mut frame_rgba = vec![0u8; self.width * self.height * 4];
        let mut cell_rgba = Vec::new();

        for view_idx in 0..sub_view_count {
            if is_cancelled(cancel) {
                return GpuBatchOutcome::Cancelled;
            }
            let Some([ox, oy, vw, vh]) = self
                .gpu_packet
                .as_ref()
                .and_then(|p| p.sub_view_rect(view_idx))
            else {
                return GpuBatchOutcome::Failed;
            };
            if vw == 0 || vh == 0 {
                continue;
            }
            let cell_bytes = (vw as usize) * (vh as usize) * 4;
            cell_rgba.resize(cell_bytes, 0);

            let cell_cap = gpu_safe_batch_spp(vw, vh);
            let mut cell_done = 0u32;
            while cell_done < target_total_spp {
                if is_cancelled(cancel) {
                    return GpuBatchOutcome::Cancelled;
                }
                let step = cell_cap.min(target_total_spp - cell_done);
                let Some(mut uniforms) = self.gpu_packet.as_ref().and_then(|p| {
                    p.uniforms_for_sub_view(view_idx, cell_done, step, cell_done == 0)
                }) else {
                    return GpuBatchOutcome::Failed;
                };
                uniforms.total_samples = cell_done.saturating_add(step);
                if !ctx.render_batch(&uniforms, &mut cell_rgba) {
                    return GpuBatchOutcome::Failed;
                }
                cell_done = cell_done.saturating_add(step);
            }

            let ox_u = ox as usize;
            let oy_u = oy as usize;
            let copy_w = (vw as usize).min(self.width.saturating_sub(ox_u));
            let copy_h = (vh as usize).min(self.height.saturating_sub(oy_u));
            let src_stride = (vw as usize) * 4;
            let dst_stride = self.width * 4;
            let row_bytes = copy_w * 4;
            for row in 0..copy_h {
                let src_off = row * src_stride;
                let dst_off = (oy_u + row) * dst_stride + ox_u * 4;
                frame_rgba[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&cell_rgba[src_off..src_off + row_bytes]);
            }
        }

        draw_multiview_grid_lines(
            &mut frame_rgba,
            self.width,
            self.height,
            self.grid_dims,
            self.options.transparent_background,
        );
        self.completed_samples = target_total_spp;
        self.gpu_rgba = Some(frame_rgba);
        self.gpu_batch = 0;
        GpuBatchOutcome::Completed
    }

    /// 累积渲染 `batch_spp` 轮路径追踪样本；若中途 `cancel` 置位则立即停止并返回 `false`。
    pub fn render_samples(&mut self, batch_spp: u32, cancel: Option<&AtomicBool>) -> bool {
        if is_cancelled(cancel) {
            return false;
        }
        if batch_spp == 0 {
            return true;
        }
        self.gpu_rgba = None;
        self.gpu_packet = None;
        self.gpu_batch = 0;
        // GPU readback is tone-mapped and cannot seed the linear CPU sums.
        // Allocate them only on first CPU use, replaying all earlier samples.
        let mut batch_spp = batch_spp;
        if self.sample_counts.is_empty() {
            batch_spp = batch_spp.saturating_add(std::mem::take(&mut self.completed_samples));
            let n = self.width * self.height;
            self.diffuse_sum.resize(n, [0.; 3]);
            self.specular_sum.resize(n, [0.; 3]);
            self.albedo_sum.resize(n, [0.; 3]);
            self.normal_sum.resize(n, [0.; 3]);
            self.depth_sum.resize(n, 0.);
            self.alpha_sum.resize(n, 0.);
            self.shadow_catch_sum.resize(n, 0.);
            self.albedo_counts.resize(n, 0);
            self.sample_counts.resize(n, 0);
        }

        let width = self.width;
        let opts = self.options;
        let bvh = &self.bvh;
        let texture = self.texture.as_ref();
        let env = self.env.as_ref();
        let cameras = &self.cameras;
        let ground_y = self.ground_y;
        let extent = self.extent;
        let bevel_width = self.bevel_width;
        let ray_eps = self.ray_eps;

        for _ in 0..batch_spp {
            if is_cancelled(cancel) {
                return false;
            }
            let sample_idx = self.completed_samples;
            let aborted = AtomicBool::new(false);

            struct AccumRow<'a> {
                y: usize,
                diff: &'a mut [[f32; 3]],
                spec: &'a mut [[f32; 3]],
                alb: &'a mut [[f32; 3]],
                norm: &'a mut [[f32; 3]],
                depth: &'a mut [f32],
                alpha: &'a mut [f32],
                sc: &'a mut [f32],
                tag: &'a mut [u8],
                alb_cnt: &'a mut [u32],
                cnt: &'a mut [u32],
            }

            // 按行借用所有累加缓冲的可变切片，零额外大内存分配
            let row_iter = self
                .diffuse_sum
                .chunks_exact_mut(width)
                .zip(self.specular_sum.chunks_exact_mut(width))
                .zip(self.albedo_sum.chunks_exact_mut(width))
                .zip(self.normal_sum.chunks_exact_mut(width))
                .zip(self.depth_sum.chunks_exact_mut(width))
                .zip(self.alpha_sum.chunks_exact_mut(width))
                .zip(self.shadow_catch_sum.chunks_exact_mut(width))
                .zip(self.surface_tag.chunks_exact_mut(width))
                .zip(self.albedo_counts.chunks_exact_mut(width))
                .zip(self.sample_counts.chunks_exact_mut(width))
                .enumerate()
                .map(
                    |(
                        y,
                        (
                            ((((((((diff, spec), alb), norm), depth), alpha), sc), tag), alb_cnt),
                            cnt,
                        ),
                    )| AccumRow {
                        y,
                        diff,
                        spec,
                        alb,
                        norm,
                        depth,
                        alpha,
                        sc,
                        tag,
                        alb_cnt,
                        cnt,
                    },
                );

            #[cfg(not(target_family = "wasm"))]
            let rows: Vec<AccumRow<'_>> = row_iter.collect();

            let process_row = |row: AccumRow<'_>| {
                if is_cancelled(cancel) {
                    aborted.store(true, Ordering::Relaxed);
                    return;
                }
                let y_u32 = row.y as u32;
                for x in 0..width {
                    let x_u32 = x as u32;
                    let Some(cam) = find_camera_for_pixel(cameras, x_u32, y_u32) else {
                        continue;
                    };
                    let mut rng = RngState::from_pixel(x_u32, y_u32, sample_idx, opts.seed);

                    // 亚像素抗锯齿抖动（首样本落像素中心保证 1spp 预览也清晰锐利）
                    let (jx, jy) = if sample_idx == 0 {
                        (0.5, 0.5)
                    } else {
                        (rng.next_f32(), rng.next_f32())
                    };
                    let lx = (x_u32 - cam.ox) as f32 + jx;
                    let ly = (y_u32 - cam.oy) as f32 + jy;
                    let (ro, rd) = cam.generate_ray(lx, ly, &mut rng);

                    let out = trace_primary_sample(
                        ro,
                        rd,
                        bvh,
                        texture,
                        env,
                        &opts,
                        ground_y,
                        extent,
                        bevel_width,
                        ray_eps,
                        &mut rng,
                    );

                    if row.cnt[x] == 0 {
                        row.tag[x] = out.tag;
                    } else if out.tag == SURFACE_TAG_MODEL && row.tag[x] != SURFACE_TAG_MODEL {
                        // 将此前已累积的非模型漫射迁入 spec（避免后续乘上模型 albedo 串色）
                        row.spec[x][0] += row.diff[x][0];
                        row.spec[x][1] += row.diff[x][1];
                        row.spec[x][2] += row.diff[x][2];
                        row.diff[x] = [0.0; 3];
                        row.tag[x] = SURFACE_TAG_MODEL;
                    }

                    if row.tag[x] == SURFACE_TAG_MODEL && out.tag != SURFACE_TAG_MODEL {
                        // 轮廓抗锯齿样本打在天空或地面：直接并入 spec 保持 100% 能量守恒
                        row.spec[x][0] += out.diffuse_irrad.x + out.specular.x;
                        row.spec[x][1] += out.diffuse_irrad.y + out.specular.y;
                        row.spec[x][2] += out.diffuse_irrad.z + out.specular.z;
                    } else {
                        row.diff[x][0] += out.diffuse_irrad.x;
                        row.diff[x][1] += out.diffuse_irrad.y;
                        row.diff[x][2] += out.diffuse_irrad.z;

                        row.spec[x][0] += out.specular.x;
                        row.spec[x][1] += out.specular.y;
                        row.spec[x][2] += out.specular.z;
                    }

                    if out.tag == SURFACE_TAG_MODEL {
                        row.alb[x][0] += out.albedo.x;
                        row.alb[x][1] += out.albedo.y;
                        row.alb[x][2] += out.albedo.z;
                        row.alb_cnt[x] += 1;
                    }

                    row.norm[x][0] += out.normal.x;
                    row.norm[x][1] += out.normal.y;
                    row.norm[x][2] += out.normal.z;
                    row.depth[x] += out.depth;
                    row.alpha[x] += out.alpha;
                    row.sc[x] += out.shadow_catch;
                    row.cnt[x] += 1;
                }
            };

            #[cfg(not(target_family = "wasm"))]
            rows.into_par_iter().for_each(process_row);
            #[cfg(target_family = "wasm")]
            row_iter.for_each(process_row);

            if aborted.load(Ordering::Relaxed) || is_cancelled(cancel) {
                return false;
            }
            self.completed_samples += 1;
        }

        true
    }

    /// 已完整完成的路径追踪样本数。
    #[inline]
    pub fn accumulated_samples(&self) -> u32 {
        self.completed_samples
    }

    /// 获取当前渲染使用的 HDR 环境贴图引用（供调试与校验）。
    #[inline]
    pub fn env_map(&self) -> &HdrEnvMap {
        &self.env
    }

    /// 获取当前会话使用的标准化路径追踪配置。
    #[inline]
    pub fn options(&self) -> &PathTraceOptions {
        &self.options
    }

    /// 获取当前会话输出宽度（像素）。
    #[inline]
    pub fn width(&self) -> u32 {
        self.width as u32
    }

    /// 获取当前会话输出高度（像素）。
    #[inline]
    pub fn height(&self) -> u32 {
        self.height as u32
    }

    /// 获取地面平面高度 Y（与模型归一化坐标系一致）。
    #[inline]
    pub fn ground_y(&self) -> f32 {
        self.ground_y
    }

    /// 获取模型包围盒特征尺度。
    #[inline]
    pub fn extent(&self) -> f32 {
        self.extent
    }

    /// 获取方块外棱边微倒角宽度。
    #[inline]
    pub fn bevel_width(&self) -> f32 {
        self.bevel_width
    }

    /// 获取多视图网格行列数（单视图为 `None`）。
    #[inline]
    pub fn grid_dims(&self) -> Option<(u32, u32)> {
        self.grid_dims
    }

    /// 获取当前会话包含的视角数量（单视图为 1，Quad 为 4，SixView 为 6）。
    #[inline]
    pub fn sub_view_count(&self) -> usize {
        self.cameras.len()
    }

    #[inline]
    pub(crate) fn bvh(&self) -> &BvhTree {
        &self.bvh
    }

    #[inline]
    pub(crate) fn texture(&self) -> Option<&OwnedTexture> {
        self.texture.as_ref()
    }

    #[inline]
    pub(crate) fn cameras(&self) -> &[ViewCamera] {
        &self.cameras
    }

    /// 解析当前已累积缓冲（优先零开销返回 GPU 最新后处理帧；否则执行 CPU Albedo Demodulation 保边降噪 + Bloom + ACES + sRGB），返回直通 RGBA8。
    pub fn resolve_rgba(&self) -> (u32, u32, Vec<u8>) {
        if let Some(gpu_rgba) = &self.gpu_rgba {
            return (self.options.width, self.options.height, gpu_rgba.clone());
        }

        let w = self.width;
        let h = self.height;
        let n = w * h;

        let mut diff_buf = vec![Vec3::ZERO; n];
        let mut spec_buf = vec![Vec3::ZERO; n];
        let mut albedo_buf = vec![Vec3::ONE; n];
        let mut normal_buf = vec![Vec3::Y; n];
        let mut depth_buf = vec![0.0f32; n];
        let mut alpha_buf = vec![0.0f32; n];
        let mut shadow_buf = vec![0.0f32; n];

        for (i, &cnt) in self.sample_counts.iter().enumerate() {
            if cnt == 0 {
                continue;
            }
            let inv = 1.0 / cnt as f32;
            diff_buf[i] = Vec3::from_array(self.diffuse_sum[i]) * inv;
            spec_buf[i] = Vec3::from_array(self.specular_sum[i]) * inv;
            let acnt = self.albedo_counts[i];
            albedo_buf[i] = if acnt > 0 {
                Vec3::from_array(self.albedo_sum[i]) * (1.0 / acnt as f32)
            } else {
                Vec3::ONE
            };
            normal_buf[i] = (Vec3::from_array(self.normal_sum[i]) * inv).normalize_or_zero();
            depth_buf[i] = self.depth_sum[i] * inv;
            alpha_buf[i] = (self.alpha_sum[i] * inv).clamp(0.0, 1.0);
            shadow_buf[i] = (self.shadow_catch_sum[i] * inv).clamp(0.0, 1.0);
        }

        // Albedo Demodulation 保边降噪：只滤光照通道，绝对不模糊皮肤 albedo！
        let depth_scale = (self.extent * 0.08).max(0.25);
        let (final_diff, final_spec, final_shadow) = if self.options.denoise {
            let d = atrous_denoise_vec3(
                &diff_buf,
                &normal_buf,
                &depth_buf,
                &self.surface_tag,
                w,
                h,
                depth_scale,
                0.70,
            );
            // 水镜倒影使用更紧的亮度阈值，确保倒影清晰锐利
            let spec_sigma = if self.options.ground_material == GroundMaterialKind::WaterMirror {
                0.32
            } else {
                0.55
            };
            let s = atrous_denoise_vec3(
                &spec_buf,
                &normal_buf,
                &depth_buf,
                &self.surface_tag,
                w,
                h,
                depth_scale,
                spec_sigma,
            );
            let sc = if self.options.transparent_background
                && self.options.ground_material == GroundMaterialKind::TransparentShadowCatcher
            {
                atrous_denoise_scalar(
                    &shadow_buf,
                    &depth_buf,
                    &self.surface_tag,
                    SURFACE_TAG_GROUND,
                    w,
                    h,
                    depth_scale * 1.5,
                )
            } else {
                shadow_buf
            };
            (d, s, sc)
        } else {
            (diff_buf, spec_buf, shadow_buf)
        };

        // 还原完整线性 HDR 图像：denoised_irradiance * exact_albedo + denoised_specular
        let mut hdr = vec![Vec3::ZERO; n];
        for i in 0..n {
            if self.surface_tag[i] == SURFACE_TAG_MODEL {
                hdr[i] = final_diff[i] * albedo_buf[i] + final_spec[i];
            } else {
                hdr[i] = final_diff[i] + final_spec[i];
            }
        }

        // HDR 可分离高斯 Bloom（透明底时跳过以免污染透明边界）
        if !self.options.transparent_background && self.options.bloom_strength > 0.001 {
            apply_hdr_bloom(&mut hdr, w, h, self.options.bloom_strength as f32);
        }

        // ACES Filmic + 亮度/对比度 + 精准 sRGB -> RGBA8
        let brightness = self.options.brightness as f32;
        let contrast = self.options.contrast as f32;
        let transparent_bg = self.options.transparent_background;
        let shadow_catcher =
            self.options.ground_material == GroundMaterialKind::TransparentShadowCatcher;

        let mut rgba = vec![0u8; n * 4];
        for i in 0..n {
            let off = i * 4;
            let tag = self.surface_tag[i];
            if transparent_bg && tag == SURFACE_TAG_GROUND && shadow_catcher {
                let sa = (final_shadow[i].clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[off] = 0;
                rgba[off + 1] = 0;
                rgba[off + 2] = 0;
                rgba[off + 3] = sa;
                continue;
            }
            let a_f = if transparent_bg { alpha_buf[i] } else { 1.0 };
            let a_u8 = (a_f.clamp(0.0, 1.0) * 255.0).round() as u8;
            if a_u8 == 0 {
                rgba[off..off + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            let exposed = (hdr[i] * brightness).max(Vec3::ZERO);
            let mapped = aces_filmic(exposed);
            let mut sr = linear_to_srgb_f32(mapped.x);
            let mut sg = linear_to_srgb_f32(mapped.y);
            let mut sb = linear_to_srgb_f32(mapped.z);

            if (contrast - 1.0).abs() > 1e-4 {
                sr = ((sr - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
                sg = ((sg - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
                sb = ((sb - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
            }

            rgba[off] = (sr * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[off + 1] = (sg * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[off + 2] = (sb * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[off + 3] = a_u8;
        }

        // 多视图模式绘制清晰细分隔线（非透明背景）
        draw_multiview_grid_lines(&mut rgba, w, h, self.grid_dims, transparent_bg);

        (self.options.width, self.options.height, rgba)
    }
}

/// 一次性路径追踪离线烘焙便利入口（优先通过进程级共享原生 GPU 上下文按防 TDR 分批执行，失败或无 GPU 时无缝静默回退纯 Rust CPU）。
pub fn render_path_traced_bake(
    base_model: &BedrockModelMesh,
    texture: Option<TextureView<'_>>,
    animation: Option<(&BedrockAnimation, f64)>,
    cloud_noise: Option<&CloudNoiseTexture>,
    options: &PathTraceOptions,
) -> Result<(u32, u32, Vec<u8>), BedrockRenderError> {
    let mut session =
        ProgressiveBakeSession::new(base_model, texture, animation, cloud_noise, options)?;
    let target_spp = session.options.samples;
    let rendered_on_gpu = if target_spp > 0 {
        try_with_shared_gpu_context(|ctx| {
            let result = session.render_samples_on_gpu_ctx(ctx, target_spp, None);
            ctx.release_large_frame();
            matches!(result, GpuBatchOutcome::Completed)
        })
        .unwrap_or(false)
    } else {
        false
    };
    if !rendered_on_gpu {
        session.gpu_rgba = None;
        session.gpu_batch = 0;
        session.completed_samples = 0;
        session.render_samples(target_spp, None);
    }
    Ok(session.resolve_rgba())
}

fn draw_multiview_grid_lines(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    grid_dims: Option<(u32, u32)>,
    transparent_bg: bool,
) {
    if transparent_bg || w == 0 || h == 0 {
        return;
    }
    let Some((cols, rows)) = grid_dims else {
        return;
    };
    let line_col = [56u8, 60, 68, 255];
    for c in 1..cols {
        let x = (((c as u64 * w as u64) / cols as u64) as usize).min(w - 1);
        for y in 0..h {
            let di = (y * w + x) * 4;
            rgba[di..di + 4].copy_from_slice(&line_col);
        }
    }
    for r in 1..rows {
        let y = (((r as u64 * h as u64) / rows as u64) as usize).min(h - 1);
        for x in 0..w {
            let di = (y * w + x) * 4;
            rgba[di..di + 4].copy_from_slice(&line_col);
        }
    }
}

#[inline]
fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn build_view_cameras(
    opts: &PathTraceOptions,
    extent: f64,
    fill_ratio: f64,
) -> (Vec<ViewCamera>, Option<(u32, u32)>) {
    let w = opts.width;
    let h = opts.height;
    match opts.view_mode {
        RenderViewMode::Single => (
            vec![ViewCamera::new(
                0,
                0,
                w,
                h,
                extent,
                fill_ratio,
                opts.yaw,
                opts.pitch,
                opts.zoom,
                opts.fov_deg,
                opts.dof_aperture,
            )],
            None,
        ),
        RenderViewMode::Quad => {
            let views = [(0.0, 0.0), (PI, 0.0), (-FRAC_PI_2, 0.0), (FRAC_PI_2, 0.0)];
            (
                build_grid_cameras(w, h, 2, 2, &views, extent, fill_ratio, opts),
                Some((2, 2)),
            )
        }
        RenderViewMode::SixView => {
            let views = [
                (0.0, 0.0),
                (0.0, FRAC_PI_2),
                (PI, 0.0),
                (-FRAC_PI_2, 0.0),
                (0.0, -FRAC_PI_2),
                (FRAC_PI_2, 0.0),
            ];
            (
                build_grid_cameras(w, h, 2, 3, &views, extent, fill_ratio, opts),
                Some((2, 3)),
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_grid_cameras(
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    views: &[(f64, f64)],
    extent: f64,
    fill_ratio: f64,
    opts: &PathTraceOptions,
) -> Vec<ViewCamera> {
    let col_edge = |c: u32| -> u32 { ((c as u64 * width as u64) / cols as u64) as u32 };
    let row_edge = |r: u32| -> u32 { ((r as u64 * height as u64) / rows as u64) as u32 };
    views
        .iter()
        .enumerate()
        .map(|(idx, &(vyaw, vpitch))| {
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            let x0 = col_edge(col);
            let x1 = col_edge(col + 1).max(x0 + 1).min(width);
            let y0 = row_edge(row);
            let y1 = row_edge(row + 1).max(y0 + 1).min(height);
            ViewCamera::new(
                x0,
                y0,
                x1 - x0,
                y1 - y0,
                extent,
                fill_ratio,
                vyaw,
                vpitch,
                opts.zoom,
                opts.fov_deg,
                opts.dof_aperture,
            )
        })
        .collect()
}

#[inline]
fn find_camera_for_pixel(cameras: &[ViewCamera], x: u32, y: u32) -> Option<&ViewCamera> {
    if cameras.len() == 1 {
        return Some(&cameras[0]);
    }
    cameras
        .iter()
        .find(|c| x >= c.ox && x < c.ox + c.width && y >= c.oy && y < c.oy + c.height)
}
