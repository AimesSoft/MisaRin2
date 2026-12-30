//! Progressive CPU/GPU offline path-trace bake worker for Minecraft Bedrock 3D scenes.

use super::*;

#[cfg(not(target_family = "wasm"))]
pub(super) enum BedrockBakeJobKind {
    Preview { max_side: u32 },
    ExportPng { output_path: String },
    InsertToCanvas,
}

#[cfg(not(target_family = "wasm"))]
pub(super) struct BedrockBakeRenderJob {
    pub(super) kind: BedrockBakeJobKind,
    pub(super) host: BedrockHost,
    pub(super) model_kind: BedrockModelKind,
    pub(super) custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    pub(super) active_animation: String,
    pub(super) anim_time_sec: f64,
    pub(super) yaw_deg: f64,
    pub(super) pitch_deg: f64,
    pub(super) zoom: f64,
    pub(super) view_mode: BedrockViewMode,
    pub(super) bake: BedrockBakeState,
    pub(super) skin_w: u32,
    pub(super) skin_h: u32,
    pub(super) skin_rgba: Arc<Vec<u8>>,
    pub(super) generation: u64,
}

pub(crate) fn preview_target_samples_for_quality(quality: &BakeQuality) -> u32 {
    match quality {
        BakeQuality::Fast => 24,
        BakeQuality::Standard => 48,
        BakeQuality::Cinema => 64,
        BakeQuality::Ultra => 96,
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn gpu_preview_target_samples_for_quality(quality: &BakeQuality) -> u32 {
    match quality {
        BakeQuality::Fast => 32,
        BakeQuality::Standard => 64,
        BakeQuality::Cinema => 128,
        BakeQuality::Ultra => 192,
    }
}

#[cfg(not(target_family = "wasm"))]
fn ensure_worker_gpu_ctx(gpu_ctx: &mut Option<GpuPathTracerContext>, attempted: &mut bool) {
    if !*attempted {
        *attempted = true;
        if GpuPathTracerContext::is_available() {
            *gpu_ctx = GpuPathTracerContext::new();
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn render_bedrock_bake_job_rgba(
    job: &BedrockBakeRenderJob,
    gpu_ctx: &mut Option<GpuPathTracerContext>,
    gpu_ctx_init_attempted: &mut bool,
    preview_max_side: Option<u32>,
) -> Result<(u32, u32, Vec<u8>), String> {
    if job.bake.preset == BakePreset::Cycles {
        ensure_worker_gpu_ctx(gpu_ctx, gpu_ctx_init_attempted);
        if gpu_ctx.is_some() {
            let (target_w, target_h) = resolve_bake_dimensions(&job.bake, preview_max_side);
            let total_spp = if preview_max_side.is_some() {
                32
            } else {
                export_samples_for_quality(&job.bake.quality)
            };
            let mut session = job.host.create_progressive_bake_session(
                job.model_kind.clone(),
                job.custom_mesh.as_deref(),
                &job.active_animation,
                job.anim_time_sec,
                job.yaw_deg,
                job.pitch_deg,
                job.zoom,
                job.view_mode.clone(),
                &job.bake,
                &job.skin_rgba,
                job.skin_w,
                job.skin_h,
                target_w,
                target_h,
                true,
            )?;
            if session.sub_view_count() <= 1 {
                // 单视图按像素量遵循防 Windows TDR 分批上限（4K <= 8 spp，其余 <= 16 spp）
                let batch_cap = gpu_safe_batch_spp(target_w, target_h);
                let mut remaining = total_spp;
                while remaining > 0 {
                    let step = batch_cap.min(remaining);
                    session.render_samples_with_gpu(gpu_ctx, step, None);
                    remaining = remaining.saturating_sub(step);
                }
            } else {
                // 多视图内部对每一小格自动按防 TDR 分批，避免重复渲染各子格
                session.render_samples_with_gpu(gpu_ctx, total_spp, None);
            }
            if let Some(context) = gpu_ctx {
                context.release_large_frame();
            }
            return Ok(session.resolve_rgba());
        }
    }

    job.host.render_bake_rgba_with_mesh(
        job.model_kind.clone(),
        job.custom_mesh.as_deref(),
        &job.active_animation,
        job.anim_time_sec,
        job.yaw_deg,
        job.pitch_deg,
        job.zoom,
        job.view_mode.clone(),
        &job.bake,
        &job.skin_rgba,
        job.skin_w,
        job.skin_h,
        preview_max_side,
    )
}

pub(crate) fn export_samples_for_quality(quality: &BakeQuality) -> u32 {
    match quality {
        BakeQuality::Fast => 32,
        BakeQuality::Standard => 64,
        BakeQuality::Cinema => 128,
        BakeQuality::Ultra => 256,
    }
}

/// 将 5 套一键摄影氛围预设精确写入 `BedrockBakeState`。
pub fn apply_atmosphere_to_bake_state(bake: &mut BedrockBakeState, atmosphere: BakeAtmosphere) {
    bake.atmosphere = atmosphere.clone();
    bake.preset = BakePreset::Cycles;
    match atmosphere {
        BakeAtmosphere::DawnWater => {
            bake.time_hours = 6.6;
            bake.sun_azimuth_deg = 38.0;
            bake.show_sky = true;
            bake.show_clouds = true;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::WaterMirror;
            bake.cloud_coverage = 0.45;
            bake.atmosphere_density = 0.45;
            bake.surface_roughness = 0.40;
            bake.surface_clearcoat = 0.25;
            bake.surface_metallic = 0.0;
            bake.edge_bevel = 0.65;
            bake.bloom_strength = 0.35;
            bake.fov_deg = 38.0;
            bake.dof_aperture = 0.12;
            bake.brightness = 1.0;
            bake.contrast = 1.05;
        }
        BakeAtmosphere::SunsetClouds => {
            bake.time_hours = 17.55;
            bake.sun_azimuth_deg = -52.0;
            bake.show_sky = true;
            bake.show_clouds = true;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::WetReflective;
            bake.cloud_coverage = 0.68;
            bake.atmosphere_density = 0.58;
            bake.surface_roughness = 0.36;
            bake.surface_clearcoat = 0.30;
            bake.surface_metallic = 0.0;
            bake.edge_bevel = 0.70;
            bake.bloom_strength = 0.48;
            bake.fov_deg = 38.0;
            bake.dof_aperture = 0.14;
            bake.brightness = 1.02;
            bake.contrast = 1.08;
        }
        BakeAtmosphere::MoonlitNight => {
            bake.time_hours = 22.8;
            bake.sun_azimuth_deg = 135.0;
            bake.show_sky = true;
            bake.show_clouds = true;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::WaterMirror;
            bake.cloud_coverage = 0.28;
            bake.atmosphere_density = 0.35;
            bake.surface_roughness = 0.38;
            bake.surface_clearcoat = 0.28;
            bake.surface_metallic = 0.05;
            bake.edge_bevel = 0.70;
            bake.bloom_strength = 0.42;
            bake.fov_deg = 38.0;
            bake.dof_aperture = 0.12;
            bake.brightness = 1.08;
            bake.contrast = 1.05;
        }
        BakeAtmosphere::StudioFigure => {
            bake.time_hours = 12.0;
            bake.sun_azimuth_deg = 42.0;
            bake.show_sky = false;
            bake.show_clouds = false;
            bake.show_ground = true;
            bake.transparent_bg = false;
            bake.ground_material = BakeGroundMaterial::StudioFloor;
            bake.cloud_coverage = 0.0;
            bake.atmosphere_density = 0.10;
            bake.surface_roughness = 0.30;
            bake.surface_clearcoat = 0.42;
            bake.surface_metallic = 0.04;
            bake.edge_bevel = 0.85;
            bake.bloom_strength = 0.22;
            bake.fov_deg = 34.0;
            bake.dof_aperture = 0.20;
            bake.brightness = 1.02;
            bake.contrast = 1.06;
        }
        BakeAtmosphere::TransparentCutout => {
            bake.time_hours = 10.5;
            bake.sun_azimuth_deg = 35.0;
            bake.show_sky = false;
            bake.show_clouds = false;
            bake.show_ground = true;
            bake.transparent_bg = true;
            bake.ground_material = BakeGroundMaterial::TransparentShadow;
            bake.cloud_coverage = 0.0;
            bake.atmosphere_density = 0.0;
            bake.surface_roughness = 0.42;
            bake.surface_clearcoat = 0.20;
            bake.surface_metallic = 0.0;
            bake.edge_bevel = 0.65;
            bake.bloom_strength = 0.12;
            bake.fov_deg = 36.0;
            bake.dof_aperture = 0.0;
            bake.brightness = 1.04;
            bake.contrast = 1.02;
        }
    }
}

#[cfg(not(target_family = "wasm"))]
struct BedrockBakeWorkerState {
    latest_preview: Option<BedrockBakeRenderJob>,
    actions_queue: VecDeque<BedrockBakeRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
    preview_cancel: Option<Arc<AtomicBool>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct BedrockBakeAsyncWorker {
    state: Mutex<BedrockBakeWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl BedrockBakeAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(BedrockBakeWorkerState {
                latest_preview: None,
                actions_queue: VecDeque::new(),
                shutdown: false,
                core: Weak::new(),
                preview_cancel: None,
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-bedrock-bake".into())
            .spawn(move || {
                // 惰性初始化 Worker 独占原生 GPU 上下文（首次收到 Cycles 任务时才创建，不拖慢 App 启动）
                let mut gpu_ctx: Option<GpuPathTracerContext> = None;
                let mut gpu_ctx_init_attempted = false;
                loop {
                    let (job, core_arc, cancel_flag) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        guard.preview_cancel = None;
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.actions_queue.pop_front() {
                                break (job, guard.core.upgrade(), None);
                            }
                            if let Some(job) = guard.latest_preview.take() {
                                let cancel = Arc::new(AtomicBool::new(false));
                                guard.preview_cancel = Some(Arc::clone(&cancel));
                                break (job, guard.core.upgrade(), Some(cancel));
                            }
                            guard = bg
                                .cv
                                .wait(guard)
                                .unwrap_or_else(|poison| poison.into_inner());
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };

                    match job.kind {
                        BedrockBakeJobKind::Preview { max_side } => {
                            let cancel =
                                cancel_flag.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
                            if job.bake.preset == BakePreset::Cycles {
                                ensure_worker_gpu_ctx(&mut gpu_ctx, &mut gpu_ctx_init_attempted);
                                let use_gpu = gpu_ctx.is_some();
                                let preview_cap = if use_gpu { 1280 } else { 960 };
                                let (full_w, full_h) = resolve_bake_dimensions(
                                    &job.bake,
                                    Some(max_side.clamp(320, preview_cap)),
                                );
                                let target_spp = if use_gpu {
                                    gpu_preview_target_samples_for_quality(&job.bake.quality)
                                } else {
                                    preview_target_samples_for_quality(&job.bake.quality)
                                };

                                // 无 GPU 时保留半分辨率 1 spp 降噪快预草图；有原生 GPU 时直接全预览分辨率极速出图
                                if !use_gpu
                                    && full_w.max(full_h) >= 560
                                    && !cancel.load(Ordering::Relaxed)
                                {
                                    let fast_w = (full_w / 2).max(64);
                                    let fast_h = (full_h / 2).max(64);
                                    if let Ok(mut fast_session) =
                                        job.host.create_progressive_bake_session(
                                            job.model_kind.clone(),
                                            job.custom_mesh.as_deref(),
                                            &job.active_animation,
                                            job.anim_time_sec,
                                            job.yaw_deg,
                                            job.pitch_deg,
                                            job.zoom,
                                            job.view_mode.clone(),
                                            &job.bake,
                                            &job.skin_rgba,
                                            job.skin_w,
                                            job.skin_h,
                                            fast_w,
                                            fast_h,
                                            true,
                                        )
                                    {
                                        if fast_session.render_samples(1, Some(&cancel))
                                            && !cancel.load(Ordering::Relaxed)
                                        {
                                            let (fw, fh, frgba) = fast_session.resolve_rgba();
                                            if !cancel.load(Ordering::Relaxed) {
                                                let need_init_png = {
                                                    let guard =
                                                        core_arc.lock().unwrap_or_else(|poison| {
                                                            poison.into_inner()
                                                        });
                                                    guard.bedrock_bake_preview_gen == job.generation
                                                        && (guard
                                                            .bedrock_state
                                                            .bake
                                                            .viewport_revision
                                                            == 0
                                                            || mem_images::is_blank_placeholder(
                                                                &guard
                                                                    .bedrock_state
                                                                    .bake
                                                                    .last_baked_url,
                                                            ))
                                                };
                                                let init_png = if need_init_png {
                                                    encode_png_rgba(&frgba, fw, fh).ok()
                                                } else {
                                                    None
                                                };
                                                let vp_rev =
                                                    crate::native_bridge::publish_viewport3d_rgba(
                                                        "bedrock:bake",
                                                        fw,
                                                        fh,
                                                        frgba,
                                                    );
                                                let mut should_wake = false;
                                                {
                                                    let mut guard =
                                                        core_arc.lock().unwrap_or_else(|poison| {
                                                            poison.into_inner()
                                                        });
                                                    if guard.bedrock_bake_preview_gen
                                                        == job.generation
                                                    {
                                                        guard
                                                            .bedrock_state
                                                            .bake
                                                            .viewport_revision = vp_rev as i64;
                                                        guard.bedrock_state.bake.current_samples =
                                                            1;
                                                        guard.bedrock_state.bake.target_samples =
                                                            target_spp as i64;
                                                        guard.bedrock_state.bake.progressive_done =
                                                            false;
                                                        if let Some(png) = init_png {
                                                            guard
                                                                .bedrock_state
                                                                .bake
                                                                .last_baked_url =
                                                                mem_images::put_png(
                                                                    "bedrock/bake_preview",
                                                                    png,
                                                                );
                                                        }
                                                        guard.bridge_mutated = true;
                                                        should_wake = true;
                                                    }
                                                }
                                                if should_wake {
                                                    crate::native_bridge::wake_ui();
                                                }
                                            }
                                        }
                                    }
                                }

                                if cancel.load(Ordering::Relaxed) {
                                    continue;
                                }

                                // 渐进收敛阶段：全预览分辨率按递增批次采样并实时刷新视口与顶部进度徽章
                                let mut session = match job.host.create_progressive_bake_session(
                                    job.model_kind.clone(),
                                    job.custom_mesh.as_deref(),
                                    &job.active_animation,
                                    job.anim_time_sec,
                                    job.yaw_deg,
                                    job.pitch_deg,
                                    job.zoom,
                                    job.view_mode.clone(),
                                    &job.bake,
                                    &job.skin_rgba,
                                    job.skin_w,
                                    job.skin_h,
                                    full_w,
                                    full_h,
                                    true,
                                ) {
                                    Ok(s) => s,
                                    Err(err) => {
                                        let mut guard = core_arc
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner());
                                        guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                        guard.bridge_mutated = true;
                                        crate::native_bridge::wake_ui();
                                        continue;
                                    }
                                };

                                let gpu_batches = [2u32, 6, 16, 24, 32, 48];
                                let cpu_batches = [2u32, 6, 16, 24, 32, 32];
                                let batches = if use_gpu { &gpu_batches } else { &cpu_batches };
                                let tail_cap = if use_gpu { 48u32 } else { 32u32 };
                                let mut remaining = target_spp;
                                let mut batch_idx = 0usize;
                                while remaining > 0 {
                                    if cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let batch_cap =
                                        batches.get(batch_idx).copied().unwrap_or(tail_cap);
                                    batch_idx += 1;
                                    let step = batch_cap.min(remaining);
                                    let step_ok = if use_gpu {
                                        session.render_samples_with_gpu(
                                            &mut gpu_ctx,
                                            step,
                                            Some(&cancel),
                                        )
                                    } else {
                                        session.render_samples(step, Some(&cancel))
                                    };
                                    if !step_ok || cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    remaining = remaining.saturating_sub(step);
                                    let acc = session.accumulated_samples();
                                    let done = remaining == 0 || acc >= target_spp;
                                    let (bw, bh, rgba) = session.resolve_rgba();
                                    if cancel.load(Ordering::Relaxed) {
                                        break;
                                    }

                                    let need_png = {
                                        let guard = core_arc
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner());
                                        guard.bedrock_bake_preview_gen == job.generation
                                            && (done
                                                || guard.bedrock_state.bake.viewport_revision == 0
                                                || mem_images::is_blank_placeholder(
                                                    &guard.bedrock_state.bake.last_baked_url,
                                                ))
                                    };
                                    let png = if need_png {
                                        encode_png_rgba(&rgba, bw, bh).ok()
                                    } else {
                                        None
                                    };
                                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                        "bedrock:bake",
                                        bw,
                                        bh,
                                        rgba,
                                    );
                                    let mut should_wake = false;
                                    {
                                        let mut guard = core_arc
                                            .lock()
                                            .unwrap_or_else(|poison| poison.into_inner());
                                        if guard.bedrock_bake_preview_gen == job.generation {
                                            guard.bedrock_state.bake.viewport_revision =
                                                vp_rev as i64;
                                            guard.bedrock_state.bake.current_samples = acc as i64;
                                            guard.bedrock_state.bake.target_samples =
                                                target_spp as i64;
                                            guard.bedrock_state.bake.progressive_done = done;
                                            if let Some(png) = png {
                                                guard.bedrock_state.bake.last_baked_url =
                                                    mem_images::put_png(
                                                        "bedrock/bake_preview",
                                                        png,
                                                    );
                                            }
                                            guard.bridge_mutated = true;
                                            should_wake = true;
                                        }
                                    }
                                    if should_wake {
                                        crate::native_bridge::wake_ui();
                                    }
                                }
                                continue;
                            }

                            // Normal / Cinematic：单帧极速光栅化输出
                            let rendered = job.host.render_bake_rgba_with_mesh(
                                job.model_kind,
                                job.custom_mesh.as_deref(),
                                &job.active_animation,
                                job.anim_time_sec,
                                job.yaw_deg,
                                job.pitch_deg,
                                job.zoom,
                                job.view_mode,
                                &job.bake,
                                &job.skin_rgba,
                                job.skin_w,
                                job.skin_h,
                                Some(max_side),
                            );
                            let Ok((bw, bh, rgba)) = rendered else {
                                if let Err(err) = rendered {
                                    let mut guard = core_arc
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                    guard.bridge_mutated = true;
                                }
                                crate::native_bridge::wake_ui();
                                continue;
                            };
                            if cancel.load(Ordering::Relaxed) {
                                continue;
                            }
                            let is_latest_gen = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                guard.bedrock_bake_preview_gen == job.generation
                            };
                            let png = if is_latest_gen {
                                encode_png_rgba(&rgba, bw, bh).ok()
                            } else {
                                None
                            };
                            let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                "bedrock:bake",
                                bw,
                                bh,
                                rgba,
                            );
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.bedrock_bake_preview_gen == job.generation {
                                    guard.bedrock_state.bake.viewport_revision = vp_rev as i64;
                                    guard.bedrock_state.bake.current_samples = 1;
                                    guard.bedrock_state.bake.target_samples = 1;
                                    guard.bedrock_state.bake.progressive_done = true;
                                    if let Some(png) = png {
                                        guard.bedrock_state.bake.last_baked_url =
                                            mem_images::put_png("bedrock/bake_preview", png);
                                    }
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                        BedrockBakeJobKind::ExportPng { ref output_path } => {
                            let rendered = render_bedrock_bake_job_rgba(
                                &job,
                                &mut gpu_ctx,
                                &mut gpu_ctx_init_attempted,
                                None,
                            );
                            let Ok((bw, bh, rgba)) = rendered else {
                                if let Err(err) = rendered {
                                    let mut guard = core_arc
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                    guard.bridge_mutated = true;
                                }
                                crate::native_bridge::wake_ui();
                                continue;
                            };
                            let Ok(png) = encode_png_rgba(&rgba, bw, bh) else {
                                continue;
                            };
                            let export_spp = if job.bake.preset == BakePreset::Cycles {
                                export_samples_for_quality(&job.bake.quality) as i64
                            } else {
                                1
                            };
                            let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                "bedrock:bake",
                                bw,
                                bh,
                                rgba,
                            );
                            let target = file_io::normalize_download_ext(output_path, "png");
                            let write_res = file_io::write_bytes(&target, &png);
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                match write_res {
                                    Ok(display) => {
                                        guard.bedrock_state.bake.viewport_revision = vp_rev as i64;
                                        guard.bedrock_state.bake.current_samples = export_spp;
                                        guard.bedrock_state.bake.target_samples = export_spp;
                                        guard.bedrock_state.bake.progressive_done = true;
                                        guard.bedrock_state.bake.last_baked_url =
                                            mem_images::put_png("bedrock/bake_export", png);
                                        guard.bedrock_state.bake.last_export_path =
                                            Some(if file_io::is_url_target(&target) {
                                                display.clone()
                                            } else {
                                                target
                                            });
                                        guard.status_notice =
                                            format!("已导出 Bedrock 烘焙图: {display}");
                                    }
                                    Err(err) => {
                                        guard.status_notice =
                                            format!("导出 Bedrock 烘焙图失败: {}", err.message);
                                    }
                                }
                                guard.bridge_mutated = true;
                            }
                            crate::native_bridge::wake_ui();
                        }
                        BedrockBakeJobKind::InsertToCanvas => {
                            let rendered = render_bedrock_bake_job_rgba(
                                &job,
                                &mut gpu_ctx,
                                &mut gpu_ctx_init_attempted,
                                None,
                            );
                            let Ok((bw, bh, rgba)) = rendered else {
                                if let Err(err) = rendered {
                                    let mut guard = core_arc
                                        .lock()
                                        .unwrap_or_else(|poison| poison.into_inner());
                                    guard.status_notice = format!("Bedrock 烘焙失败: {err}");
                                    guard.bridge_mutated = true;
                                }
                                crate::native_bridge::wake_ui();
                                continue;
                            };
                            let export_spp = if job.bake.preset == BakePreset::Cycles {
                                export_samples_for_quality(&job.bake.quality) as i64
                            } else {
                                1
                            };
                            let png = encode_png_rgba(&rgba, bw, bh).ok();
                            let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                                "bedrock:bake",
                                bw,
                                bh,
                                rgba.clone(),
                            );
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let limit = guard.prefs.history_limit as usize;
                                let bake_layer_name = crate::i18n::bedrock_bake_layer_name(
                                    guard.effective_locale_tag(),
                                );
                                let bake_notice = crate::i18n::notice_inserted_to_layer(
                                    guard.effective_locale_tag(),
                                    bake_layer_name,
                                );
                                {
                                    let doc = guard.active_doc_mut();
                                    doc.push_undo(limit);
                                    let layer = make_layer_from_rgba(
                                        bake_layer_name,
                                        &rgba,
                                        bw,
                                        bh,
                                        doc.width,
                                        doc.height,
                                    );
                                    let id = layer.id.clone();
                                    doc.layers.push(layer);
                                    doc.selected_layer_id = id;
                                    doc.mark_changed(true);
                                }
                                guard.bedrock_state.bake.viewport_revision = vp_rev as i64;
                                guard.bedrock_state.bake.current_samples = export_spp;
                                guard.bedrock_state.bake.target_samples = export_spp;
                                guard.bedrock_state.bake.progressive_done = true;
                                if let Some(png) = png {
                                    guard.bedrock_state.bake.last_baked_url =
                                        mem_images::put_png("bedrock/bake_preview", png);
                                }
                                guard.schedule_thumbnail_refresh();
                                guard.status_notice = bake_notice;
                                guard.bridge_mutated = true;
                            }
                            crate::native_bridge::bump_pixel_revision();
                            crate::native_bridge::bump_revision();
                            crate::native_bridge::wake_ui();
                        }
                    }
                }
            });
        worker
    }

    pub(super) fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    pub(super) fn enqueue_preview(&self, job: BedrockBakeRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cancel) = &guard.preview_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            guard.latest_preview = Some(job);
        }
        self.cv.notify_one();
    }

    pub(super) fn enqueue_action(&self, job: BedrockBakeRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cancel) = &guard.preview_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            guard.actions_queue.push_back(job);
        }
        self.cv.notify_one();
    }

    pub(super) fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(cancel) = &guard.preview_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct WasmProgressiveBakeSession {
    pub target_samples: u32,
    pub session: ProgressiveBakeSession,
}

#[cfg(target_family = "wasm")]
pub(crate) struct BedrockBakeAsyncWorker;

#[cfg(target_family = "wasm")]
impl BedrockBakeAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    pub(super) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(super) fn shutdown(&self) {}
}
