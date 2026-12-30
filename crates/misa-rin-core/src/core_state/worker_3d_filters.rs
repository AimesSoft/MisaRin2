//! Background latest-wins workers for Cube 3D, AnimePose 3D, and non-destructive Filters.

use super::*;

#[cfg(not(target_family = "wasm"))]
pub(super) struct Cube3dRenderJob {
    pub(super) host: Cube3dHost,
    pub(super) state: Cube3dTextState,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct Cube3dWorkerState {
    latest: Option<Cube3dRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct Cube3dAsyncWorker {
    state: Mutex<Cube3dWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl Cube3dAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(Cube3dWorkerState {
                latest: None,
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-cube3d".into())
            .spawn(move || {
                loop {
                    let (mut job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest.take() {
                                break (job, guard.core.upgrade());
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
                    let Ok((rw, rh, rgba)) = job
                        .host
                        .render_preview_rgba(&job.state, job.width, job.height)
                    else {
                        continue;
                    };
                    // Publish immediately to the zero-copy native 3D viewport store before any fallback PNG work.
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        "cube3d:preview",
                        rw,
                        rh,
                        rgba,
                    );
                    let need_init_ui = {
                        let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        guard.cube3d_preview_gen == job.generation
                            && (guard.cube3d_state.viewport_revision == 0
                                || mem_images::is_blank_placeholder(
                                    &guard.cube3d_state.preview_url,
                                ))
                    };
                    if need_init_ui {
                        let png = crate::native_bridge::read_viewport3d_frame("cube3d:preview")
                            .and_then(|frame| {
                                encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                            });
                        let mut should_wake = false;
                        {
                            let mut guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            if guard.cube3d_preview_gen == job.generation {
                                guard.cube3d_state.viewport_revision = vp_rev as i64;
                                if let Some(png) = png {
                                    guard.cube3d_state.preview_url =
                                        mem_images::put_png("cube3d/preview", png);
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

    pub(super) fn enqueue(&self, job: Cube3dRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest = Some(job);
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
pub(crate) struct Cube3dAsyncWorker;

#[cfg(target_family = "wasm")]
impl Cube3dAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    pub(super) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(super) fn shutdown(&self) {}
}

#[cfg(not(target_family = "wasm"))]
pub(super) struct AnimePoseRenderJob {
    pub(super) viewport_id: String,
    pub(super) card_id: Option<String>,
    pub(super) asset: Arc<misa_rin_creative::AnimePoseAsset>,
    pub(super) params: misa_rin_creative::AnimePoseRenderParams,
    pub(super) ref_overlay: Option<(Arc<Vec<u8>>, u32, u32, f32)>,
    pub(super) gizmo_overlay: Option<misa_rin_creative::AnimePoseGizmoOverlay>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct AnimePoseWorkerState {
    latest_studio: Option<AnimePoseRenderJob>,
    latest_cards: HashMap<String, AnimePoseRenderJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct AnimePoseAsyncWorker {
    state: Mutex<AnimePoseWorkerState>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
impl AnimePoseAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(AnimePoseWorkerState {
                latest_studio: None,
                latest_cards: HashMap::new(),
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-anime-pose".into())
            .spawn(move || {
                let mut studio = misa_rin_creative::anime_pose::AnimePoseStudioRenderer::default();
                loop {
                    let (job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest_studio.take() {
                                break (job, guard.core.upgrade());
                            }
                            if let Some(first_key) = guard.latest_cards.keys().next().cloned() {
                                if let Some(job) = guard.latest_cards.remove(&first_key) {
                                    break (job, guard.core.upgrade());
                                }
                            }
                            // 停止交互后释放线稿与可见面缓存，空闲时不再定时唤醒。
                            if studio.has_preview() {
                                let (next, timeout) = bg
                                    .cv
                                    .wait_timeout(guard, Duration::from_secs(5))
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = next;
                                if timeout.timed_out() {
                                    studio = Default::default();
                                }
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
                    let rgba = if job.card_id.is_none() {
                        let ref_ov = job
                            .ref_overlay
                            .as_ref()
                            .map(|(buf, rw, rh, op)| (buf.as_slice(), *rw, *rh, *op));
                        studio.render(
                            &job.asset,
                            &job.params,
                            job.width,
                            job.height,
                            ref_ov,
                            job.gizmo_overlay.as_ref(),
                        )
                    } else {
                        misa_rin_creative::render_anime_pose_studio_rgba(
                            &job.asset,
                            &job.params,
                            job.width,
                            job.height,
                            None,
                            None,
                        )
                    };
                    // 立即写入零拷贝原生 3D 视口缓冲区，不阻塞命令线程、也无需在每次拖拽帧做 PNG 编码。
                    let vp_rev = crate::native_bridge::publish_viewport3d_rgba(
                        &job.viewport_id,
                        job.width,
                        job.height,
                        rgba,
                    );
                    if let Some(card_id) = job.card_id {
                        let need_init_ui = {
                            let guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.anime_pose_card_gens.get(&card_id).copied()
                                == Some(job.generation)
                                && guard
                                    .floating_cards
                                    .iter()
                                    .find(|c| c.id == card_id)
                                    .is_some_and(|c| {
                                        c.viewport_revision == 0
                                            || mem_images::is_blank_placeholder(&c.viewport_url)
                                    })
                        };
                        if need_init_ui {
                            let png = crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                .and_then(|frame| {
                                    encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                                });
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.anime_pose_card_gens.get(&card_id).copied()
                                    == Some(job.generation)
                                {
                                    if let Some(card) =
                                        guard.floating_cards.iter_mut().find(|c| c.id == card_id)
                                    {
                                        card.viewport_revision = vp_rev as i64;
                                        if let Some(png) = png {
                                            let slot = format!("vp3d/{}", job.viewport_id);
                                            card.viewport_url = mem_images::put_png(&slot, png);
                                        }
                                        guard.bridge_mutated = true;
                                        should_wake = true;
                                    }
                                }
                            }
                            if should_wake {
                                crate::native_bridge::wake_ui();
                            }
                        }
                    } else {
                        let need_init_ui = {
                            let guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            guard.anime_pose_studio_gen == job.generation
                                && (guard.anime_pose_state.studio_viewport_revision == 0
                                    || mem_images::is_blank_placeholder(
                                        &guard.anime_pose_state.studio_viewport_url,
                                    ))
                        };
                        if need_init_ui {
                            let png = crate::native_bridge::read_viewport3d_frame(&job.viewport_id)
                                .and_then(|frame| {
                                    encode_png_rgba(&frame.rgba, frame.width, frame.height).ok()
                                });
                            let mut should_wake = false;
                            {
                                let mut guard =
                                    core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                                if guard.anime_pose_studio_gen == job.generation {
                                    guard.anime_pose_state.studio_viewport_revision = vp_rev as i64;
                                    if let Some(png) = png {
                                        guard.anime_pose_state.studio_viewport_url =
                                            mem_images::put_png("vp3d/anime_pose_studio", png);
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

    pub(super) fn enqueue_studio(&self, job: AnimePoseRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest_studio = Some(job);
        }
        self.cv.notify_one();
    }

    pub(super) fn enqueue_card(&self, card_id: String, job: AnimePoseRenderJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest_cards.insert(card_id, job);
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
pub(crate) struct AnimePoseAsyncWorker;

#[cfg(target_family = "wasm")]
impl AnimePoseAsyncWorker {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    pub(super) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(super) fn shutdown(&self) {}
}

#[cfg(not(target_family = "wasm"))]
pub(super) struct FilterJob {
    pub(super) doc_id: String,
    pub(super) edges: Option<Arc<EdgeSofteningPreview>>,
    pub(super) layer_id: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) original_pixels: Arc<Vec<u32>>,
    pub(super) selection_mask: Option<Arc<Vec<u8>>>,
    pub(super) content_bbox: Option<(u32, u32, u32, u32)>,
    pub(super) session: FilterSessionState,
    pub(super) generation: u64,
}

#[cfg(not(target_family = "wasm"))]
struct FilterWorkerState {
    latest: Option<FilterJob>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct FilterAsyncWorker {
    state: Mutex<FilterWorkerState>,
    cv: Condvar,
    generation: Arc<AtomicU64>,
}

#[cfg(not(target_family = "wasm"))]
impl FilterAsyncWorker {
    const TWO_STAGE_SETTLE_MS: u64 = 80;

    pub(super) fn new(generation: Arc<AtomicU64>) -> Arc<Self> {
        let worker = Arc::new(Self {
            state: Mutex::new(FilterWorkerState {
                latest: None,
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
            generation,
        });
        let bg = Arc::clone(&worker);
        let _ = std::thread::Builder::new()
            .name("misarin-filter-worker".into())
            .spawn(move || {
                loop {
                    let (job, core_arc) = {
                        let mut guard =
                            bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some(job) = guard.latest.take() {
                                break (job, guard.core.upgrade());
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
                    if bg.generation.load(Ordering::Acquire) != job.generation {
                        continue;
                    }

                    // Stage 1 (heavy spatial/quantization filters on large canvases):
                    // fast downsampled preview written back immediately for Photoshop-grade responsiveness.
                    if let Some((pw, ph)) =
                        filter_fast_preview_dimensions(job.width, job.height, &job.session)
                    {
                        let (fast_pixels, fast_colors) = compute_filter_fast_preview(
                            &job.original_pixels,
                            job.width,
                            job.height,
                            pw,
                            ph,
                            &job.session,
                            job.selection_mask.as_deref().map(Vec::as_slice),
                        );
                        if bg.generation.load(Ordering::Acquire) != job.generation {
                            continue;
                        }
                        let mut applied = false;
                        {
                            let mut guard =
                                core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                            if bg.generation.load(Ordering::Acquire) == job.generation {
                                if let Some(doc) =
                                    guard.documents.iter_mut().find(|d| d.id == job.doc_id)
                                {
                                    if doc.apply_async_filter_preview(
                                        &job.layer_id,
                                        fast_pixels,
                                        fast_colors,
                                        job.generation,
                                        false,
                                    ) {
                                        guard.bridge_mutated = true;
                                        applied = true;
                                    }
                                }
                            }
                        }
                        if applied {
                            crate::native_bridge::bump_revision();
                            crate::native_bridge::wake_ui();
                        }

                        // Brief settle delay before running the 100% full-resolution refinement pass.
                        // Any newer drag event or cancel/commit wakes this wait immediately.
                        let deadline = MonotonicInstant::now()
                            + Duration::from_millis(Self::TWO_STAGE_SETTLE_MS);
                        let superseded = {
                            let mut guard =
                                bg.state.lock().unwrap_or_else(|poison| poison.into_inner());
                            loop {
                                if guard.shutdown {
                                    return;
                                }
                                if guard.latest.is_some()
                                    || bg.generation.load(Ordering::Acquire) != job.generation
                                {
                                    break true;
                                }
                                let now = MonotonicInstant::now();
                                if now >= deadline {
                                    break false;
                                }
                                let (g, _) = bg
                                    .cv
                                    .wait_timeout(guard, deadline.saturating_duration_since(now))
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                            }
                        };
                        if superseded {
                            continue;
                        }
                    }

                    if bg.generation.load(Ordering::Acquire) != job.generation {
                        continue;
                    }

                    // Stage 2 (or single-stage for per-pixel / small canvas filters):
                    // 100% full-resolution exact computation.
                    let (full_pixels, full_colors) = compute_layer_filter_preview(
                        &job.original_pixels,
                        job.width,
                        job.height,
                        &job.session,
                        job.content_bbox,
                        job.selection_mask.as_deref().map(Vec::as_slice),
                        job.edges.as_deref(),
                    );
                    if bg.generation.load(Ordering::Acquire) != job.generation {
                        continue;
                    }
                    let mut applied = false;
                    {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        if bg.generation.load(Ordering::Acquire) == job.generation {
                            if let Some(doc) =
                                guard.documents.iter_mut().find(|d| d.id == job.doc_id)
                            {
                                if doc.apply_async_filter_preview(
                                    &job.layer_id,
                                    full_pixels,
                                    full_colors,
                                    job.generation,
                                    true,
                                ) {
                                    guard.bridge_mutated = true;
                                    applied = true;
                                }
                            }
                        }
                    }
                    if applied {
                        crate::native_bridge::bump_revision();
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

    pub(super) fn enqueue(&self, job: FilterJob) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest = Some(job);
        }
        self.cv.notify_one();
    }

    pub(super) fn invalidate(&self) -> u64 {
        let next = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.latest = None;
        }
        self.cv.notify_one();
        next
    }

    pub(super) fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.shutdown = true;
            guard.latest = None;
        }
        self.cv.notify_one();
    }
}

#[cfg(target_family = "wasm")]
pub(crate) struct FilterAsyncWorker {
    generation: Arc<AtomicU64>,
}

#[cfg(target_family = "wasm")]
impl FilterAsyncWorker {
    pub(super) fn new(generation: Arc<AtomicU64>) -> Arc<Self> {
        Arc::new(Self { generation })
    }

    pub(super) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(super) fn invalidate(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub(super) fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}
