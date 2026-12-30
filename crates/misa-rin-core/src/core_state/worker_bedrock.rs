//! Latest-wins background software renderer for Minecraft Bedrock 3D viewports.

use super::*;

#[cfg(not(target_family = "wasm"))]
#[derive(Clone)]
pub(super) enum BedrockRenderTarget {
    LegacyPreview,
    FloatingCard { card_id: String },
    ActionsModal,
}

#[cfg(not(target_family = "wasm"))]
pub(super) struct BedrockRenderJob {
    pub(super) target: BedrockRenderTarget,
    pub(super) viewport_id: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) host: BedrockHost,
    pub(super) model_kind: BedrockModelKind,
    pub(super) custom_mesh: Option<Arc<misa_rin_creative::BedrockModelMesh>>,
    pub(super) active_animation: String,
    pub(super) anim_time_sec: f64,
    pub(super) yaw_deg: f64,
    pub(super) pitch_deg: f64,
    pub(super) zoom: f64,
    pub(super) view_mode: BedrockViewMode,
    pub(super) doc_id: String,
    pub(super) doc_rev: u64,
    pub(super) skin_w: u32,
    pub(super) skin_h: u32,
    pub(super) skin_rgba: Arc<Vec<u8>>,
    pub(super) generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct BedrockWorkerState {
    latest_by_viewport: HashMap<String, BedrockRenderJob>,
    order: VecDeque<String>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct BedrockAsyncWorker {
    state: Mutex<BedrockWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl BedrockAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(BedrockWorkerState {
                latest_by_viewport: HashMap::new(),
                order: VecDeque::new(),
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-bedrock-3d".into())
            .spawn(move || {
                const ANIM_FRAME_INTERVAL: Duration = Duration::from_micros(16_667);
                let mut last_anim_tick = std::time::Instant::now();
                let mut anim_was_active = false;
                loop {
                    let (job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(vp_key) = guard.order.pop_front() {
                                if let Some(job) = guard.latest_by_viewport.remove(&vp_key) {
                                    break (job, guard.core.upgrade());
                                }
                                continue;
                            }
                            let core_opt = guard.core.upgrade();
                            // Release bg.state lock before locking CoreState to keep lock order
                            // strictly CoreState -> BedrockWorkerState.
                            drop(guard);

                            let mut anim_jobs: Vec<BedrockRenderJob> = Vec::new();
                            let mut has_active_anim = false;
                            if let Some(ref core_arc) = core_opt {
                                let mut cguard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let actions_dynamic = cguard.active_dialog
                                    == DialogKind::BedrockActions
                                    && !cguard
                                        .bedrock_actions_state
                                        .selected_animation
                                        .trim()
                                        .is_empty()
                                    && cguard.bedrock_state.animations.iter().any(|a| {
                                        a.name == cguard.bedrock_actions_state.selected_animation
                                            && a.is_dynamic
                                    });
                                let any_card_playing = cguard
                                    .bedrock_scenes
                                    .values()
                                    .any(|s| s.playing && !s.animation_name.trim().is_empty());
                                has_active_anim = any_card_playing || actions_dynamic;
                                if has_active_anim {
                                    let now = std::time::Instant::now();
                                    let elapsed = if anim_was_active {
                                        now.saturating_duration_since(last_anim_tick)
                                    } else {
                                        last_anim_tick = now;
                                        anim_was_active = true;
                                        Duration::ZERO
                                    };
                                    if elapsed >= ANIM_FRAME_INTERVAL {
                                        let dt = elapsed.as_secs_f64().clamp(0.0, 0.1);
                                        last_anim_tick = now;
                                        let (doc_id, doc_rev, skin_w, skin_h, skin_rgba) =
                                            cguard.cached_bedrock_skin_texture();
                                        let host = cguard.bedrock_host.clone();
                                        let playing_ids: Vec<String> = cguard
                                            .bedrock_scenes
                                            .iter()
                                            .filter(|(_, s)| {
                                                s.playing && !s.animation_name.trim().is_empty()
                                            })
                                            .map(|(id, _)| id.clone())
                                            .collect();
                                        for card_id in playing_ids {
                                            if let Some(scene) =
                                                cguard.bedrock_scenes.get_mut(&card_id)
                                            {
                                                scene.anim_time_sec =
                                                    (scene.anim_time_sec + dt).max(0.0);
                                                scene.render_gen = scene.render_gen.wrapping_add(1);
                                                anim_jobs.push(BedrockRenderJob {
                                                    target: BedrockRenderTarget::FloatingCard {
                                                        card_id,
                                                    },
                                                    viewport_id: scene.viewport_id.clone(),
                                                    width: scene.viewport_width.clamp(64, 1600),
                                                    height: scene.viewport_height.clamp(64, 1600),
                                                    host: host.clone(),
                                                    model_kind: scene.model_kind.clone(),
                                                    custom_mesh: scene.custom_mesh.clone(),
                                                    active_animation: scene.animation_name.clone(),
                                                    anim_time_sec: scene.anim_time_sec,
                                                    yaw_deg: scene.yaw_deg,
                                                    pitch_deg: scene.pitch_deg,
                                                    zoom: scene.zoom,
                                                    view_mode: scene.view_mode.clone(),
                                                    doc_id: doc_id.clone(),
                                                    doc_rev,
                                                    skin_w,
                                                    skin_h,
                                                    skin_rgba: Arc::clone(&skin_rgba),
                                                    generation: scene.render_gen,
                                                });
                                            }
                                        }
                                        if actions_dynamic {
                                            cguard.bedrock_actions_anim_time_sec =
                                                (cguard.bedrock_actions_anim_time_sec + dt)
                                                    .max(0.0);
                                            cguard.bedrock_actions_gen =
                                                cguard.bedrock_actions_gen.wrapping_add(1);
                                            let card_id =
                                                cguard.bedrock_actions_state.card_id.clone();
                                            let (model_kind, custom_mesh) = cguard
                                                .bedrock_scenes
                                                .get(&card_id)
                                                .map(|s| {
                                                    (s.model_kind.clone(), s.custom_mesh.clone())
                                                })
                                                .unwrap_or_else(|| {
                                                    (cguard.bedrock_state.model_kind.clone(), None)
                                                });
                                            anim_jobs.push(BedrockRenderJob {
                                                target: BedrockRenderTarget::ActionsModal,
                                                viewport_id: "bedrock:actions".to_string(),
                                                width: cguard
                                                    .bedrock_actions_viewport_w
                                                    .clamp(128, 1280),
                                                height: cguard
                                                    .bedrock_actions_viewport_h
                                                    .clamp(128, 1280),
                                                host,
                                                model_kind,
                                                custom_mesh,
                                                active_animation: cguard
                                                    .bedrock_actions_state
                                                    .selected_animation
                                                    .clone(),
                                                anim_time_sec: cguard.bedrock_actions_anim_time_sec,
                                                yaw_deg: cguard.bedrock_actions_yaw_deg,
                                                pitch_deg: cguard.bedrock_actions_pitch_deg,
                                                zoom: cguard.bedrock_actions_zoom,
                                                view_mode: BedrockViewMode::Single,
                                                doc_id,
                                                doc_rev,
                                                skin_w,
                                                skin_h,
                                                skin_rgba,
                                                generation: cguard.bedrock_actions_gen,
                                            });
                                        }
                                    }
                                } else {
                                    anim_was_active = false;
                                }
                            } else {
                                anim_was_active = false;
                            }

                            guard = bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                            if guard.shutdown {
                                return;
                            }
                            if !anim_jobs.is_empty() {
                                for job in anim_jobs {
                                    let key = job.viewport_id.clone();
                                    if !guard.latest_by_viewport.contains_key(&key) {
                                        guard.latest_by_viewport.insert(key.clone(), job);
                                        guard.order.push_back(key);
                                    }
                                }
                                continue;
                            }
                            if !guard.order.is_empty() {
                                continue;
                            }
                            if has_active_anim {
                                let wait_dur = ANIM_FRAME_INTERVAL
                                    .saturating_sub(last_anim_tick.elapsed())
                                    .max(Duration::from_millis(1));
                                let (g, _) = bg
                                    .cv
                                    .wait_timeout(guard, wait_dur)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                            } else {
                                guard = bg
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                            }
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    let Ok((rw, rh, rgba)) = job.host.render_preview_rgba_with_mesh(
                        job.model_kind,
                        job.custom_mesh.as_deref(),
                        &job.active_animation,
                        job.anim_time_sec,
                        job.yaw_deg,
                        job.pitch_deg,
                        job.zoom,
                        job.view_mode,
                        &job.skin_rgba,
                        job.skin_w,
                        job.skin_h,
                        job.width,
                        job.height,
                    ) else {
                        continue;
                    };
                    // Publish immediately to the zero-copy native 3D viewport store with zero PNG delay.
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        &job.viewport_id,
                        rw,
                        rh,
                        rgba,
                    );
                    let mut should_wake = false;
                    match &job.target {
                        BedrockRenderTarget::LegacyPreview => {
                            let is_current = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                guard.bedrock_preview_gen == job.generation
                            };
                            if is_current {
                                let png =
                                    crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                        .and_then(|frame| {
                                            encode_png_rgba(&frame.rgba, frame.width, frame.height)
                                                .ok()
                                        });
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.bedrock_preview_gen == job.generation {
                                    if let Some(png) = png {
                                        guard.bedrock_state.preview_url =
                                            mem_images::put_png("bedrock/preview", png);
                                    }
                                    guard.bedrock_preview_doc_id = job.doc_id;
                                    guard.bedrock_preview_doc_revision = job.doc_rev;
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                        }
                        BedrockRenderTarget::FloatingCard { card_id } => {
                            // Only encode fallback PNG and wake the Bern UI tree on the very first
                            // frame; all subsequent orbit/zoom/animation frames bypass PNG & wake_ui.
                            let need_init_ui = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let is_current = guard
                                    .bedrock_scenes
                                    .get(card_id)
                                    .is_some_and(|s| s.render_gen == job.generation);
                                is_current
                                    && guard
                                        .floating_cards
                                        .iter()
                                        .find(|c| &c.id == card_id)
                                        .is_some_and(|c| {
                                            c.viewport_revision == 0
                                                || mem_images::is_blank_placeholder(&c.viewport_url)
                                        })
                            };
                            if need_init_ui {
                                let png =
                                    crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                        .and_then(|frame| {
                                            encode_png_rgba(&frame.rgba, frame.width, frame.height)
                                                .ok()
                                        });
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                let is_current = guard
                                    .bedrock_scenes
                                    .get(card_id)
                                    .is_some_and(|s| s.render_gen == job.generation);
                                if is_current {
                                    let url = png.map(|bytes| {
                                        mem_images::put_png(
                                            &format!("vp3d/{}", job.viewport_id),
                                            bytes,
                                        )
                                    });
                                    if let Some(card) =
                                        guard.floating_cards.iter_mut().find(|c| &c.id == card_id)
                                    {
                                        card.viewport_revision = vp_rev as i64;
                                        if let Some(u) = url {
                                            card.viewport_url = u;
                                        }
                                        guard.bridge_mutated = true;
                                        should_wake = true;
                                    }
                                }
                            }
                        }
                        BedrockRenderTarget::ActionsModal => {
                            let need_init_ui = {
                                let guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                guard.bedrock_actions_gen == job.generation
                                    && (guard.bedrock_actions_state.viewport_revision == 0
                                        || mem_images::is_blank_placeholder(
                                            &guard.bedrock_actions_state.preview_url,
                                        ))
                            };
                            if need_init_ui {
                                let png =
                                    crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                        .and_then(|frame| {
                                            encode_png_rgba(&frame.rgba, frame.width, frame.height)
                                                .ok()
                                        });
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.bedrock_actions_gen == job.generation {
                                    guard.bedrock_actions_state.viewport_revision = vp_rev as i64;
                                    if let Some(bytes) = png {
                                        guard.bedrock_actions_state.preview_url =
                                            mem_images::put_png("bedrock/actions_preview", bytes);
                                    }
                                    guard.bridge_mutated = true;
                                    should_wake = true;
                                }
                            }
                        }
                    }
                    if should_wake {
                        crate::native_bridge::wake_ui();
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

    pub(super) fn enqueue(&self, job: BedrockRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let key = job.viewport_id.clone();
            let already_queued = guard.latest_by_viewport.contains_key(&key);
            guard.latest_by_viewport.insert(key.clone(), job);
            if !already_queued {
                guard.order.push_back(key);
            }
        }
        self.cv.notify_one();
    }

    pub(super) fn shutdown(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct BedrockAsyncWorker;

#[cfg(target_family = "wasm")]
impl BedrockAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    pub(super) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(super) fn shutdown(&self) {}
}
