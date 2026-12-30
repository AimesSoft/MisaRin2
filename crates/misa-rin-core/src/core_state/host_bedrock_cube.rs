//! Bedrock 3D preview/offline bake, Cube 3D preview, 3D plugin reload, and floating card JSON parsers.

use super::*;

impl CoreState {

    /// Hot-reload 3D plugin hosts (`minecraft-bedrock-3d` & `cube-3d-text`) whenever
    /// plugins are installed, updated, refreshed, or uninstalled at runtime.
    pub fn reload_3d_plugin_hosts(&mut self) {
        let bedrock_vfs = self.plugins.plugin_assets_vfs("minecraft-bedrock-3d");
        self.bedrock_host = BedrockHost::load_with_plugin_assets(
            &self.assets_dir,
            self.plugins
                .plugin_assets_dir("minecraft-bedrock-3d")
                .as_deref(),
            bedrock_vfs.as_deref(),
        );
        self.bedrock_state.animations = self.bedrock_host.animation_infos().to_vec();
        self.bedrock_state.model_name = self
            .bedrock_host
            .model_display_name(self.bedrock_state.model_kind.clone());
        if self.bedrock_state.active_animation.is_empty()
            || !self
                .bedrock_state
                .animations
                .iter()
                .any(|a| a.name == self.bedrock_state.active_animation)
        {
            self.bedrock_state.active_animation = self.bedrock_host.default_animation_name();
        }
        self.bedrock_actions_state.filtered_animations = self.bedrock_state.animations.clone();

        let had_presets = self.cube3d_state.material_presets.len() > 1;
        self.cube3d_host = Cube3dHost::load_with_plugin_assets(
            &self.assets_dir,
            self.plugins.plugin_assets_dir("cube-3d-text").as_deref(),
            self.plugins.plugin_assets_vfs("cube-3d-text"),
            true,
        );
        self.reload_anime_pose_model();
        self.reload_handref_assets();
        self.sync_cube3d_fonts();
        self.cube3d_state.material_presets = self.cube3d_host.material_preset_names();
        if !had_presets {
            if let Some(preset) = self
                .cube3d_host
                .get_material_preset(&self.cube3d_state.selected_material_preset)
            {
                if let Some(first_obj) = self.cube3d_state.objects.first_mut() {
                    preset.apply_to_object(first_obj);
                    if self.cube3d_state.selected_object_id == first_obj.id {
                        self.cube3d_state.active_object = first_obj.clone();
                        self.cube3d_state.active_face_slot =
                            get_face_slot(first_obj, &self.cube3d_state.active_face);
                    }
                }
            }
        }
        for obj in &mut self.cube3d_state.objects {
            let resolved = self
                .cube3d_host
                .resolve_font_for_text(&obj.font_id, &obj.content);
            if !resolved.is_empty() && obj.font_id != resolved {
                obj.font_id = resolved;
            }
        }
        if let Some(active) = self
            .cube3d_state
            .objects
            .iter()
            .find(|o| o.id == self.cube3d_state.selected_object_id)
        {
            self.cube3d_state.active_object = active.clone();
            if self.cube3d_state.global_font_id.is_empty() {
                self.cube3d_state.global_font_id = active.font_id.clone();
            }
        }
    }



    /// Obtain a cached downsampled (max 2048px) RGBA texture of the active canvas for Bedrock 3D
    /// real-time preview, rebuilding whenever `(doc.id, doc.revision, doc.pixel_revision)` changes.
    pub(super) fn cached_bedrock_skin_texture(&mut self) -> (String, u64, u32, u32, Arc<Vec<u8>>) {
        let (doc_id, doc_rev, doc_pix_rev) = {
            let doc = self.active_doc();
            (doc.id.clone(), doc.revision, doc.pixel_revision)
        };
        if let Some((ref cid, crev, cpix, cw, ch, ref rgba)) = self.bedrock_cached_skin {
            if *cid == doc_id && crev == doc_rev && cpix == doc_pix_rev {
                return (doc_id, doc_rev, cw, ch, Arc::clone(rgba));
            }
        }
        let (w, h, rgba_arc) = {
            let doc = self.active_doc_mut();
            doc.ensure_composite_cache_rgba();
            let (dw, dh, down) =
                downsample_rgba_max_side(&doc.composite_cache_rgba, doc.width, doc.height, 2048);
            (dw, dh, Arc::new(down))
        };
        self.bedrock_cached_skin = Some((
            doc_id.clone(),
            doc_rev,
            doc_pix_rev,
            w,
            h,
            Arc::clone(&rgba_arc),
        ));
        (doc_id, doc_rev, w, h, rgba_arc)
    }

    pub fn refresh_bedrock_preview(&mut self) -> Result<(), String> {
        let (doc_id, doc_rev, w, h, rgba) = self.cached_bedrock_skin_texture();
        let (rw, rh, out_rgba) = self.bedrock_host.render_preview_rgba_result(
            self.bedrock_state.model_kind.clone(),
            &self.bedrock_state.active_animation,
            self.bedrock_state.anim_time_sec,
            self.bedrock_state.yaw_deg,
            self.bedrock_state.pitch_deg,
            self.bedrock_state.zoom,
            self.bedrock_state.view_mode.clone(),
            &rgba,
            w,
            h,
            256,
            256,
        )?;
        let png = encode_png_rgba(&out_rgba, rw, rh).map_err(|e| e.to_string())?;
        let _ = crate::native_bridge::publish_viewport3d_rgba("bedrock:preview", rw, rh, out_rgba);
        self.bedrock_state.preview_url = mem_images::put_png("bedrock/preview", png);
        self.bedrock_preview_doc_id = doc_id;
        self.bedrock_preview_doc_revision = doc_rev;
        self.bedrock_preview_gen = self.bedrock_preview_gen.wrapping_add(1);
        Ok(())
    }

    /// Enqueue a latest-wins background Bedrock 3D preview render (used by legacy preview & camera sliders).
    pub fn schedule_bedrock_camera_render(&mut self) {
        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
        self.bedrock_preview_gen = self.bedrock_preview_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, out_rgba)) = self.bedrock_host.render_preview_rgba_result(
                self.bedrock_state.model_kind.clone(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.view_mode.clone(),
                &skin_rgba,
                skin_w,
                skin_h,
                256,
                256,
            ) {
                let png = encode_png_rgba(&out_rgba, rw, rh).ok();
                let _ = crate::native_bridge::publish_viewport3d_rgba(
                    "bedrock:preview",
                    rw,
                    rh,
                    out_rgba,
                );
                if let Some(png) = png {
                    self.bedrock_state.preview_url = mem_images::put_png("bedrock/preview", png);
                }
                self.bedrock_preview_doc_id = doc_id;
                self.bedrock_preview_doc_revision = doc_rev;
                self.bridge_mutated = true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockRenderJob {
                target: BedrockRenderTarget::LegacyPreview,
                viewport_id: "bedrock:preview".to_string(),
                width: 256,
                height: 256,
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: None,
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.view_mode.clone(),
                doc_id,
                doc_rev,
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_preview_gen,
            };
            self.bedrock_worker.enqueue(job);
        }
    }

    /// Apply one of the 5 photography atmosphere presets and schedule a progressive preview refresh.
    pub fn apply_bedrock_bake_atmosphere(&mut self, atmosphere: BakeAtmosphere) {
        apply_atmosphere_to_bake_state(&mut self.bedrock_state.bake, atmosphere);
        self.schedule_bedrock_bake_preview();
    }

    /// Update physical studio parameters (strictly clamped) and schedule a progressive preview refresh.
    #[allow(clippy::too_many_arguments)]
    pub fn set_bedrock_bake_studio_params(
        &mut self,
        ground_material: BakeGroundMaterial,
        quality: BakeQuality,
        sun_azimuth_deg: f64,
        cloud_coverage: f64,
        atmosphere_density: f64,
        surface_roughness: f64,
        surface_clearcoat: f64,
        surface_metallic: f64,
        edge_bevel: f64,
        bloom_strength: f64,
        fov_deg: f64,
        dof_aperture: f64,
    ) {
        let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
        let b = &mut self.bedrock_state.bake;
        b.ground_material = ground_material;
        b.quality = quality;
        b.sun_azimuth_deg = finite_or(sun_azimuth_deg, b.sun_azimuth_deg).clamp(-180.0, 180.0);
        b.cloud_coverage = finite_or(cloud_coverage, b.cloud_coverage).clamp(0.0, 1.0);
        b.atmosphere_density = finite_or(atmosphere_density, b.atmosphere_density).clamp(0.0, 1.0);
        b.surface_roughness = finite_or(surface_roughness, b.surface_roughness).clamp(0.05, 1.0);
        b.surface_clearcoat = finite_or(surface_clearcoat, b.surface_clearcoat).clamp(0.0, 1.0);
        b.surface_metallic = finite_or(surface_metallic, b.surface_metallic).clamp(0.0, 1.0);
        b.edge_bevel = finite_or(edge_bevel, b.edge_bevel).clamp(0.0, 1.0);
        b.bloom_strength = finite_or(bloom_strength, b.bloom_strength).clamp(0.0, 1.0);
        b.fov_deg = finite_or(fov_deg, b.fov_deg).clamp(18.0, 75.0);
        b.dof_aperture = finite_or(dof_aperture, b.dof_aperture).clamp(0.0, 1.0);
        self.schedule_bedrock_bake_preview();
    }

    /// Enqueue a latest-wins background Bedrock offline-bake preview render whenever a model is loaded.
    pub fn schedule_bedrock_bake_preview(&mut self) {
        if self.bedrock_state.model_kind != BedrockModelKind::Custom
            && !self
                .bedrock_host
                .has_model(self.bedrock_state.model_kind.clone())
        {
            return;
        }
        let (_doc_id, _doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
        self.bedrock_bake_preview_gen = self.bedrock_bake_preview_gen.wrapping_add(1);
        let target_spp = match self.bedrock_state.bake.preset {
            BakePreset::Cycles => {
                #[cfg(not(target_family = "wasm"))]
                {
                    if GpuPathTracerContext::is_available() {
                        gpu_preview_target_samples_for_quality(&self.bedrock_state.bake.quality)
                    } else {
                        preview_target_samples_for_quality(&self.bedrock_state.bake.quality)
                    }
                }
                #[cfg(target_family = "wasm")]
                {
                    preview_target_samples_for_quality(&self.bedrock_state.bake.quality)
                }
            }
            BakePreset::Normal | BakePreset::Cinematic => 1,
        };
        self.bedrock_state.bake.current_samples = 0;
        self.bedrock_state.bake.target_samples = target_spp as i64;
        self.bedrock_state.bake.progressive_done = false;
        let max_side = self
            .bedrock_bake_viewport_w
            .max(self.bedrock_bake_viewport_h)
            .clamp(256, 1280);
        #[cfg(target_family = "wasm")]
        {
            if self.bedrock_state.bake.preset == BakePreset::Cycles {
                let is_multi_view = self.bedrock_state.bake.view_mode != BedrockViewMode::Single;
                // 多视图在 WASM 下始终回退单线程 CPU 渐进渲染，将预览分辨率与采样数控制在流畅交互区间；
                // 单视图走 WebGPU，保持完整预览分辨率与目标采样数。
                let effective_max_side = if is_multi_view {
                    max_side.min(512)
                } else {
                    max_side
                };
                let total_spp = if is_multi_view {
                    target_spp.clamp(1, 16)
                } else {
                    target_spp.max(1)
                };
                let (target_w, target_h) =
                    resolve_bake_dimensions(&self.bedrock_state.bake, Some(effective_max_side));
                if let Ok(session) = self.bedrock_host.create_progressive_bake_session(
                    self.bedrock_state.model_kind.clone(),
                    self.bedrock_bake_custom_mesh.as_deref(),
                    &self.bedrock_state.active_animation,
                    self.bedrock_state.anim_time_sec,
                    self.bedrock_state.yaw_deg,
                    self.bedrock_state.pitch_deg,
                    self.bedrock_state.zoom,
                    self.bedrock_state.bake.view_mode.clone(),
                    &self.bedrock_state.bake,
                    &skin_rgba,
                    skin_w,
                    skin_h,
                    target_w,
                    target_h,
                    true,
                ) {
                    // 清除旧的 2D RGBA 残留帧（例如上次四视图/六视图的缓冲），避免切回单视图或二次打开弹窗时闪烁旧图。
                    crate::native_bridge::remove_viewport3d("bedrock:bake");
                    // 优先向 viewport_3d.web.js 推送 "MRPT" v1 二进制场景包驱动 WebGPU 渐进路径追踪；
                    // 绝不在主线程同步阻塞执行多 spp CPU 路径追踪。
                    let mut packet = GpuPathTraceScenePacket::from_session(&session);
                    packet.uniforms.total_samples = total_spp;
                    let blob = packet.to_binary_blob();
                    crate::native_bridge::publish_viewport3d_gpu_packet("bedrock:bake", blob);

                    // 将渐进会话暂存，仅在无 WebGPU / 回退 / 多视图时由 rAF 分帧调用 `step_wasm_bedrock_bake_cpu` 推进。
                    self.wasm_bake_session = Some(WasmProgressiveBakeSession {
                        target_samples: total_spp,
                        session,
                    });
                    self.bedrock_state.bake.current_samples = 0;
                    self.bedrock_state.bake.target_samples = total_spp as i64;
                    self.bedrock_state.bake.progressive_done = false;
                    self.bridge_mutated = true;
                }
            } else {
                // 非 Cycles 模式清除 WebGPU overlay 活跃态与渐进会话，回交 Canvas 2D 渲染
                self.wasm_bake_session = None;
                crate::native_bridge::publish_viewport3d_gpu_packet("bedrock:bake", vec![0u8; 4]);
                if let Ok((bw, bh, out_rgba)) = self.bedrock_host.render_bake_rgba_with_mesh(
                    self.bedrock_state.model_kind.clone(),
                    self.bedrock_bake_custom_mesh.as_deref(),
                    &self.bedrock_state.active_animation,
                    self.bedrock_state.anim_time_sec,
                    self.bedrock_state.yaw_deg,
                    self.bedrock_state.pitch_deg,
                    self.bedrock_state.zoom,
                    self.bedrock_state.bake.view_mode.clone(),
                    &self.bedrock_state.bake,
                    &skin_rgba,
                    skin_w,
                    skin_h,
                    Some(max_side),
                ) {
                    let png = encode_png_rgba(&out_rgba, bw, bh).ok();
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        "bedrock:bake",
                        bw,
                        bh,
                        out_rgba,
                    );
                    self.bedrock_state.bake.viewport_revision = vp_rev as i64;
                    self.bedrock_state.bake.current_samples = 1;
                    self.bedrock_state.bake.target_samples = 1;
                    self.bedrock_state.bake.progressive_done = true;
                    if let Some(png) = png {
                        self.bedrock_state.bake.last_baked_url =
                            mem_images::put_png("bedrock/bake_preview", png);
                    }
                    self.bridge_mutated = true;
                }
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockBakeRenderJob {
                kind: BedrockBakeJobKind::Preview { max_side },
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: self.bedrock_bake_custom_mesh.clone(),
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.bake.view_mode.clone(),
                bake: self.bedrock_state.bake.clone(),
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_bake_preview_gen,
            };
            self.bedrock_bake_worker.enqueue_preview(job);
        }
    }

    /// Step WASM progressive CPU fallback bake by a small batch of samples (called from rAF when WebGPU is inactive).
    #[cfg(target_family = "wasm")]
    pub fn step_wasm_bedrock_bake_cpu(&mut self, viewport_id: &str, max_samples: u32) -> bool {
        if viewport_id.trim() != "bedrock:bake" {
            return false;
        }
        if self.active_dialog != DialogKind::BedrockBake {
            self.wasm_bake_session = None;
            return false;
        }
        let Some(mut pending) = self.wasm_bake_session.take() else {
            return false;
        };
        // 若浏览器不支持 WebGPU（或 WebGPU 回退），避免单线程 CPU 在 1280px 高分辨率下卡死主线程：
        // 在首帧按需降采样到 <= 512px 与 <= 16 spp 的流畅 CPU 预览会话。
        if pending.session.accumulated_samples() == 0
            && pending.session.width().max(pending.session.height()) > 560
        {
            let (_doc_id, _doc_rev, skin_w, skin_h, skin_rgba) = self.cached_bedrock_skin_texture();
            let (cw, ch) = resolve_bake_dimensions(&self.bedrock_state.bake, Some(512));
            if let Ok(cpu_session) = self.bedrock_host.create_progressive_bake_session(
                self.bedrock_state.model_kind.clone(),
                self.bedrock_bake_custom_mesh.as_deref(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.bake.view_mode.clone(),
                &self.bedrock_state.bake,
                &skin_rgba,
                skin_w,
                skin_h,
                cw,
                ch,
                true,
            ) {
                pending.session = cpu_session;
                pending.target_samples = pending.target_samples.clamp(1, 16);
            }
        }
        let target_spp = pending.target_samples.max(1);
        let before = pending.session.accumulated_samples();
        if before >= target_spp {
            return false;
        }
        let batch = max_samples.clamp(1, 4).min(target_spp - before);
        pending.session.render_samples(batch, None);
        let cur = pending.session.accumulated_samples();
        let done = cur >= target_spp;
        let (bw, bh, out_rgba) = pending.session.resolve_rgba();
        let png = if before == 0 || done {
            encode_png_rgba(&out_rgba, bw, bh).ok()
        } else {
            None
        };
        let vp_rev =
            crate::native_bridge::publish_viewport3d_rgba("bedrock:bake", bw, bh, out_rgba);
        self.bedrock_state.bake.viewport_revision = vp_rev as i64;
        self.bedrock_state.bake.current_samples = cur as i64;
        self.bedrock_state.bake.target_samples = target_spp as i64;
        self.bedrock_state.bake.progressive_done = done;
        if let Some(png) = png {
            self.bedrock_state.bake.last_baked_url =
                mem_images::put_png("bedrock/bake_preview", png);
        }
        if done {
            if self.status_notice == "正在后台刷新 Bedrock 烘焙预览…" {
                self.status_notice.clear();
            }
        } else {
            self.wasm_bake_session = Some(pending);
        }
        self.bridge_mutated = true;
        true
    }

    /// Sync progressive sample progress reported by the browser WebGPU path tracer.
    #[cfg(target_family = "wasm")]
    pub fn report_wasm_bedrock_gpu_progress(
        &mut self,
        viewport_id: &str,
        current: u32,
        total: u32,
        done: bool,
    ) -> bool {
        if viewport_id.trim() != "bedrock:bake" {
            return false;
        }
        if self.active_dialog != DialogKind::BedrockBake {
            self.wasm_bake_session = None;
            return false;
        }
        // WebGPU has taken over single-view rendering; drop any unused CPU fallback buffers.
        self.wasm_bake_session = None;
        let tgt = total.max(1) as i64;
        let incoming_cur = (current.min(total.max(1))) as i64;
        let cur = if self.bedrock_state.bake.target_samples == tgt {
            self.bedrock_state.bake.current_samples.max(incoming_cur)
        } else {
            incoming_cur
        };
        let effective_done = done || cur >= tgt;
        let mut changed = false;
        if self.bedrock_state.bake.current_samples != cur {
            self.bedrock_state.bake.current_samples = cur;
            changed = true;
        }
        if self.bedrock_state.bake.target_samples != tgt {
            self.bedrock_state.bake.target_samples = tgt;
            changed = true;
        }
        if self.bedrock_state.bake.progressive_done != effective_done {
            self.bedrock_state.bake.progressive_done = effective_done;
            changed = true;
        }
        if (effective_done || cur > 0) && self.status_notice == "正在后台刷新 Bedrock 烘焙预览…"
        {
            self.status_notice.clear();
            changed = true;
        }
        if changed {
            self.bridge_mutated = true;
        }
        changed
    }

    /// Enqueue a full-resolution async Bedrock offline bake PNG export (never holds `CoreState` lock).
    pub fn schedule_bedrock_bake_export_png(&mut self, output_path: String) -> Result<(), String> {
        if output_path.trim().is_empty() {
            return Err("导出路径为空".to_string());
        }
        let (skin_w, skin_h, skin_rgba) = {
            let doc = self.active_doc_mut();
            (
                doc.width,
                doc.height,
                Arc::new(doc.ensure_composite_rgba(false)),
            )
        };
        self.bedrock_bake_preview_gen = self.bedrock_bake_preview_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            let (bw, bh, rgba) = self.bedrock_host.render_bake_rgba_with_mesh(
                self.bedrock_state.model_kind.clone(),
                self.bedrock_bake_custom_mesh.as_deref(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.bake.view_mode.clone(),
                &self.bedrock_state.bake,
                &skin_rgba,
                skin_w,
                skin_h,
                None,
            )?;
            let png = encode_png_rgba(&rgba, bw, bh).map_err(|e| e.to_string())?;
            let target = file_io::normalize_download_ext(&output_path, "png");
            let display = file_io::write_bytes(&target, &png).map_err(|e| e.message)?;
            let vp_rev =
                crate::native_bridge::publish_viewport3d_rgba("bedrock:bake", bw, bh, rgba);
            self.bedrock_state.bake.viewport_revision = vp_rev as i64;
            self.bedrock_state.bake.last_baked_url =
                mem_images::put_png("bedrock/bake_export", png);
            self.bedrock_state.bake.last_export_path = Some(if file_io::is_url_target(&target) {
                display.clone()
            } else {
                target
            });
            self.status_notice = format!("已导出 Bedrock 烘焙图: {display}");
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockBakeRenderJob {
                kind: BedrockBakeJobKind::ExportPng { output_path },
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: self.bedrock_bake_custom_mesh.clone(),
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.bake.view_mode.clone(),
                bake: self.bedrock_state.bake.clone(),
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_bake_preview_gen,
            };
            self.bedrock_bake_worker.enqueue_action(job);
            self.status_notice = "正在后台导出 Bedrock 烘焙 PNG…".to_string();
            Ok(())
        }
    }

    /// Enqueue a full-resolution async Bedrock offline bake and insert the result as a new layer on the active canvas.
    pub fn schedule_bedrock_bake_insert_to_canvas(&mut self) -> Result<(), String> {
        let (skin_w, skin_h, skin_rgba) = {
            let doc = self.active_doc_mut();
            (
                doc.width,
                doc.height,
                Arc::new(doc.ensure_composite_rgba(false)),
            )
        };
        self.bedrock_bake_preview_gen = self.bedrock_bake_preview_gen.wrapping_add(1);
        #[cfg(target_family = "wasm")]
        {
            let (bw, bh, rgba) = self.bedrock_host.render_bake_rgba_with_mesh(
                self.bedrock_state.model_kind.clone(),
                self.bedrock_bake_custom_mesh.as_deref(),
                &self.bedrock_state.active_animation,
                self.bedrock_state.anim_time_sec,
                self.bedrock_state.yaw_deg,
                self.bedrock_state.pitch_deg,
                self.bedrock_state.zoom,
                self.bedrock_state.bake.view_mode.clone(),
                &self.bedrock_state.bake,
                &skin_rgba,
                skin_w,
                skin_h,
                None,
            )?;
            let limit = self.prefs.history_limit as usize;
            {
                let doc = self.active_doc_mut();
                doc.push_undo(limit);
                let layer =
                    make_layer_from_rgba("Bedrock 3D 烘焙", &rgba, bw, bh, doc.width, doc.height);
                let id = layer.id.clone();
                doc.layers.push(layer);
                doc.selected_layer_id = id;
                doc.mark_changed(true);
            }
            let png = encode_png_rgba(&rgba, bw, bh).ok();
            let vp_rev =
                crate::native_bridge::publish_viewport3d_rgba("bedrock:bake", bw, bh, rgba);
            self.bedrock_state.bake.viewport_revision = vp_rev as i64;
            if let Some(png) = png {
                self.bedrock_state.bake.last_baked_url =
                    mem_images::put_png("bedrock/bake_preview", png);
            }
            self.schedule_thumbnail_refresh();
            self.status_notice = "已将 Bedrock 烘焙图插入画布图层".to_string();
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = BedrockBakeRenderJob {
                kind: BedrockBakeJobKind::InsertToCanvas,
                host: self.bedrock_host.clone(),
                model_kind: self.bedrock_state.model_kind.clone(),
                custom_mesh: self.bedrock_bake_custom_mesh.clone(),
                active_animation: self.bedrock_state.active_animation.clone(),
                anim_time_sec: self.bedrock_state.anim_time_sec,
                yaw_deg: self.bedrock_state.yaw_deg,
                pitch_deg: self.bedrock_state.pitch_deg,
                zoom: self.bedrock_state.zoom,
                view_mode: self.bedrock_state.bake.view_mode.clone(),
                bake: self.bedrock_state.bake.clone(),
                skin_w,
                skin_h,
                skin_rgba,
                generation: self.bedrock_bake_preview_gen,
            };
            self.bedrock_bake_worker.enqueue_action(job);
            self.status_notice = "正在后台烘焙并插入画布图层…".to_string();
            Ok(())
        }
    }

    pub fn refresh_cube3d_preview(&mut self) -> Result<(), String> {
        let w = self.cube3d_viewport_w.clamp(64, 1600);
        let h = self.cube3d_viewport_h.clamp(64, 1600);
        let (rw, rh, rgba) = self
            .cube3d_host
            .render_preview_rgba(&self.cube3d_state, w, h)?;
        let png = encode_png_rgba(&rgba, rw, rh).map_err(|e| e.to_string())?;
        let vp_rev = crate::native_bridge::publish_viewport3d_rgba("cube3d:preview", rw, rh, rgba);
        self.cube3d_state.viewport_revision = vp_rev as i64;
        self.cube3d_state.preview_url = mem_images::put_png("cube3d/preview", png);
        self.cube3d_preview_gen = self.cube3d_preview_gen.wrapping_add(1);
        Ok(())
    }

    /// Enqueue a latest-wins background Cube 3D Art Text preview render for any geometry, transform,
    /// material, text/font, export-flag, or camera adjustment.
    pub fn schedule_cube3d_render(&mut self) {
        self.cube3d_preview_gen = self.cube3d_preview_gen.wrapping_add(1);
        let w = self.cube3d_viewport_w.clamp(64, 1600);
        let h = self.cube3d_viewport_h.clamp(64, 1600);
        #[cfg(target_family = "wasm")]
        {
            if let Ok((rw, rh, rgba)) =
                self.cube3d_host
                    .render_preview_rgba(&self.cube3d_state, w, h)
            {
                let png = encode_png_rgba(&rgba, rw, rh).ok();
                let vp_rev =
                    crate::native_bridge::publish_viewport3d_rgba("cube3d:preview", rw, rh, rgba);
                self.cube3d_state.viewport_revision = vp_rev as i64;
                if let Some(png) = png {
                    self.cube3d_state.preview_url = mem_images::put_png("cube3d/preview", png);
                }
                self.bridge_mutated = true;
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let job = Cube3dRenderJob {
                host: self.cube3d_host.clone(),
                state: self.cube3d_state.clone(),
                width: w,
                height: h,
                generation: self.cube3d_preview_gen,
            };
            self.cube3d_worker.enqueue(job);
        }
    }

    /// Alias kept for camera-slider callers; routes through the unified latest-wins Cube 3D worker.
    pub fn schedule_cube3d_camera_render(&mut self) {
        self.schedule_cube3d_render();
    }

    // -------------------------------------------------------------------------
    // Multi-Instance 3D Host Primitives, Floating Cards & Live Canvas Sync
    // -------------------------------------------------------------------------

    pub fn has_active_bedrock_viewports(&self) -> bool {
        !self.bedrock_scenes.is_empty()
            || self.active_dialog == DialogKind::BedrockActions
            || self.active_dialog == DialogKind::BedrockBake
    }

    /// Automatically refresh all live canvas-bound Bedrock 3D viewports whenever the active canvas changes.
    pub fn schedule_live_bedrock_texture_sync_if_needed(&mut self) {
        if !self.has_active_bedrock_viewports() {
            return;
        }
        let current_doc = {
            let doc = self.active_doc();
            (doc.id.clone(), doc.pixel_revision)
        };
        if current_doc == self.bedrock_synced_doc {
            return;
        }
        self.bedrock_synced_doc = current_doc;
        self.bedrock_cached_skin = None;

        let card_ids: Vec<String> = self
            .bedrock_scenes
            .iter()
            .filter(|(_, s)| s.auto_sync_canvas)
            .map(|(id, _)| id.clone())
            .collect();
        for card_id in card_ids {
            self.schedule_bedrock_card_render(&card_id);
        }
        if self.active_dialog == DialogKind::BedrockActions {
            self.schedule_bedrock_actions_render();
        }
        if self.active_dialog == DialogKind::BedrockBake {
            self.schedule_bedrock_bake_preview();
        }
    }



    /// Return `true` when `bedrock_state.preview_url` is blank or behind the active canvas revision.
    pub fn bedrock_preview_needs_refresh(&self) -> bool {
        let doc = self.active_doc();
        mem_images::is_blank_placeholder(&self.bedrock_state.preview_url)
            || self.bedrock_preview_doc_id != doc.id
            || self.bedrock_preview_doc_revision != doc.revision
    }

    /// Return `true` when `cube3d_state.preview_url` has not yet been rendered.
    pub fn cube3d_preview_needs_refresh(&self) -> bool {
        mem_images::is_blank_placeholder(&self.cube3d_state.preview_url)
    }

}

/// Build the 1:1 MisaRin1 floating card header actions for a Minecraft Bedrock 3D card.
pub fn build_bedrock_card_actions(
    model_kind: &BedrockModelKind,
    view_mode: &BedrockViewMode,
) -> Vec<FloatingCardActionState> {
    let locale = bern::platform::ui_language();
    build_bedrock_card_actions_localized(model_kind, view_mode, &locale)
}

pub fn build_bedrock_card_actions_localized(
    model_kind: &BedrockModelKind,
    view_mode: &BedrockViewMode,
    locale_tag: &str,
) -> Vec<FloatingCardActionState> {
    let is_cube = *model_kind == BedrockModelKind::Cube;
    let mut actions = Vec::with_capacity(6);
    if !is_cube {
        actions.push(FloatingCardActionState {
            id: "actions".to_string(),
            label: crate::i18n::floating_card_action_label("actions", "Actions", locale_tag),
            icon: "figure.walk".to_string(),
            active: false,
            enabled: true,
        });
    }
    actions.push(FloatingCardActionState {
        id: "refresh_texture".to_string(),
        label: crate::i18n::floating_card_action_label(
            "refresh_texture",
            "Refresh Texture",
            locale_tag,
        ),
        icon: "arrow.clockwise".to_string(),
        active: false,
        enabled: true,
    });
    actions.push(FloatingCardActionState {
        id: "reset_camera".to_string(),
        label: crate::i18n::floating_card_action_label("reset_camera", "Reset Camera", locale_tag),
        icon: "viewfinder".to_string(),
        active: false,
        enabled: true,
    });
    actions.push(FloatingCardActionState {
        id: "bake".to_string(),
        label: crate::i18n::floating_card_action_label("bake", "Bake", locale_tag),
        icon: "camera".to_string(),
        active: false,
        enabled: true,
    });
    actions.push(FloatingCardActionState {
        id: "toggle_six_view".to_string(),
        label: crate::i18n::floating_card_action_label("toggle_six_view", "Six Views", locale_tag),
        icon: "square.grid.2x2".to_string(),
        active: *view_mode == BedrockViewMode::SixView,
        enabled: !is_cube,
    });
    actions.push(FloatingCardActionState {
        id: "close".to_string(),
        label: crate::i18n::floating_card_action_label("close", "Close", locale_tag),
        icon: "xmark".to_string(),
        active: false,
        enabled: true,
    });
    actions
}

/// Parse JSON array of `FloatingCardActionState` passed from JS plugins via `bern.cli`.
pub fn parse_floating_card_actions_json(raw: &str) -> Vec<FloatingCardActionState> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            let obj = v.as_object()?;
            let id = obj.get("id")?.as_str()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            Some(FloatingCardActionState {
                id,
                label: obj
                    .get("label")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                icon: obj
                    .get("icon")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                active: obj.get("active").and_then(|x| x.as_bool()).unwrap_or(false),
                enabled: obj.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true),
            })
        })
        .collect()
}

/// Parse JSON array of `PluginModalFieldState` passed from JS plugins via `bern.cli`.
pub fn parse_plugin_modal_fields_json(raw: &str) -> Vec<PluginModalFieldState> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            let obj = v.as_object()?;
            let id = obj.get("id")?.as_str()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            let kind = match obj
                .get("kind")
                .and_then(|x| x.as_str())
                .unwrap_or("text")
                .to_ascii_lowercase()
                .as_str()
            {
                "heading" => PluginModalFieldKind::Heading,
                "slider" => PluginModalFieldKind::Slider,
                "toggle" => PluginModalFieldKind::Toggle,
                "select" => PluginModalFieldKind::Select,
                "button" => PluginModalFieldKind::Button,
                _ => PluginModalFieldKind::Text,
            };
            let options = obj
                .get("options")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some(PluginModalFieldState {
                id,
                kind,
                label: obj
                    .get("label")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                value_text: obj
                    .get("value_text")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                value_num: obj.get("value_num").and_then(|x| x.as_f64()).unwrap_or(0.0),
                min_num: obj.get("min_num").and_then(|x| x.as_f64()).unwrap_or(0.0),
                max_num: obj.get("max_num").and_then(|x| x.as_f64()).unwrap_or(100.0),
                value_bool: obj
                    .get("value_bool")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                options,
            })
        })
        .collect()
}
