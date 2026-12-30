//! Debounced preference saver, background thumbnail worker, and RGBA downsampler.

use super::*;

// =============================================================================
// Process-Wide Debounced Preference Disk Saver (500ms)
// =============================================================================

#[cfg(not(target_family = "wasm"))]
struct PendingPrefWrite {
    prefs: AppPreferences,
    tuning: AppearanceTuning,
    deadline: MonotonicInstant,
}

#[cfg(not(target_family = "wasm"))]
struct PrefDebouncer {
    pending: Mutex<HashMap<PathBuf, PendingPrefWrite>>,
    cv: Condvar,
}

#[cfg(not(target_family = "wasm"))]
static PREF_DEBOUNCER: OnceLock<Arc<PrefDebouncer>> = OnceLock::new();

#[cfg(not(target_family = "wasm"))]
fn pref_debouncer() -> &'static Arc<PrefDebouncer> {
    PREF_DEBOUNCER.get_or_init(|| {
        let debouncer = Arc::new(PrefDebouncer {
            pending: Mutex::new(HashMap::new()),
            cv: Condvar::new(),
        });
        let worker = Arc::clone(&debouncer);
        let _ = std::thread::Builder::new()
            .name("misarin-pref-saver".into())
            .spawn(move || {
                loop {
                    let ready: Vec<(PathBuf, AppPreferences, AppearanceTuning)> = {
                        let mut guard = worker
                            .pending
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.is_empty() {
                                guard = worker
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                continue;
                            }
                            let now = MonotonicInstant::now();
                            let next_deadline = guard
                                .values()
                                .map(|item| item.deadline)
                                .min()
                                .unwrap_or(now);
                            if next_deadline > now {
                                let wait_dur = next_deadline.saturating_duration_since(now);
                                let (g, _) = worker
                                    .cv
                                    .wait_timeout(guard, wait_dur)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                                continue;
                            }
                            let due_keys: Vec<PathBuf> = guard
                                .iter()
                                .filter(|(_, item)| item.deadline <= now)
                                .map(|(k, _)| k.clone())
                                .collect();
                            let mut out = Vec::with_capacity(due_keys.len());
                            for k in due_keys {
                                if let Some(entry) = guard.remove(&k) {
                                    out.push((k, entry.prefs, entry.tuning));
                                }
                            }
                            break out;
                        }
                    };
                    for (path, prefs, tuning) in ready {
                        let _ = prefs.save_to_path(&path);
                        tuning.save_companion_best_effort(&path);
                    }
                }
            });
        debouncer
    })
}

#[cfg(not(target_family = "wasm"))]
pub fn enqueue_preferences_save(path: PathBuf, prefs: AppPreferences, tuning: AppearanceTuning) {
    let d = pref_debouncer();
    {
        let mut guard = d
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.insert(
            path,
            PendingPrefWrite {
                prefs,
                tuning,
                deadline: MonotonicInstant::now() + Duration::from_millis(500),
            },
        );
    }
    d.cv.notify_one();
}

#[cfg(not(target_family = "wasm"))]
pub fn flush_preferences_for_path(path: &Path) {
    let Some(d) = PREF_DEBOUNCER.get() else {
        return;
    };
    let entry = {
        let mut guard = d
            .pending
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.remove(path)
    };
    if let Some(item) = entry {
        let _ = item.prefs.save_to_path(path);
        item.tuning.save_companion_best_effort(path);
    }
}

/// One-time migration for browser `localStorage` preferences that persisted the
/// temporary `1.85` default curve from an earlier build before the linear default.
pub fn migrate_legacy_wasm_stylus_curve(curve: f64) -> f64 {
    if (curve - 1.85).abs() <= 0.06 {
        1.0
    } else {
        curve
    }
}

#[cfg(target_family = "wasm")]
pub(super) const WASM_STYLUS_CURVE_MIGRATION_KEY: &str = "prefs_migrated_linear_curve_v1";

#[cfg(target_family = "wasm")]
pub(super) const WASM_PREFERENCES_STORAGE_KEY: &str = "app_preferences.rinconfig";

#[cfg(target_family = "wasm")]
pub(super) const WASM_APPEARANCE_TUNING_STORAGE_KEY: &str = "appearance_tuning.json";

#[cfg(target_family = "wasm")]
pub fn enqueue_preferences_save(
    _path: PathBuf,
    prefs: AppPreferences,
    mut tuning: AppearanceTuning,
) {
    let store = bern::storage::Store::host();
    let _ = store.write(WASM_PREFERENCES_STORAGE_KEY, &prefs.encode());
    tuning.sanitize();
    if let Ok(json) = serde_json::to_vec(&tuning) {
        let _ = store.write(WASM_APPEARANCE_TUNING_STORAGE_KEY, &json);
    }
}

#[cfg(target_family = "wasm")]
pub fn flush_preferences_for_path(_path: &Path) {}

// =============================================================================
// Per-Engine Background Debounced Thumbnail & Latest-Wins 3D Preview Workers
// =============================================================================

#[cfg(not(target_family = "wasm"))]
struct ThumbScheduleState {
    deadline: Option<MonotonicInstant>,
    shutdown: bool,
    core: Weak<Mutex<CoreState>>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct ThumbDebouncer {
    state: Mutex<ThumbScheduleState>,
    cv: Condvar,
    stroke_active: Arc<AtomicBool>,
    armed: AtomicBool,
}

#[cfg(not(target_family = "wasm"))]
impl ThumbDebouncer {
    pub(super) fn new() -> Arc<Self> {
        let debouncer = Arc::new(Self {
            state: Mutex::new(ThumbScheduleState {
                deadline: None,
                shutdown: false,
                core: Weak::new(),
            }),
            cv: Condvar::new(),
            stroke_active: Arc::new(AtomicBool::new(false)),
            armed: AtomicBool::new(false),
        });
        let worker = Arc::clone(&debouncer);
        let _ = std::thread::Builder::new()
            .name("misarin-thumb-worker".into())
            .spawn(move || {
                let mut last_deferred_rev: u64 = 0;
                let mut defer_retries: u32 = 0;
                loop {
                    let core_arc = {
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            let Some(deadline) = guard.deadline else {
                                worker.armed.store(false, Ordering::Release);
                                guard = worker
                                    .cv
                                    .wait(guard)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                continue;
                            };
                            let now = MonotonicInstant::now();
                            if deadline > now {
                                let wait = deadline.saturating_duration_since(now);
                                let (g, _) = worker
                                    .cv
                                    .wait_timeout(guard, wait)
                                    .unwrap_or_else(|poison| poison.into_inner());
                                guard = g;
                                continue;
                            }
                            // Never touch CoreState, clone layer.pixels, render thumbnails, or
                            // wake WinUI 3 while the user is actively stroking/dragging!
                            if worker.stroke_active.load(Ordering::Acquire) {
                                guard.deadline =
                                    Some(MonotonicInstant::now() + Duration::from_millis(250));
                                worker.armed.store(true, Ordering::Release);
                                continue;
                            }
                            guard.deadline = None;
                            worker.armed.store(false, Ordering::Release);
                            break guard.core.upgrade();
                        }
                    };
                    let Some(core_arc) = core_arc else {
                        continue;
                    };
                    // Hold CoreState lock strictly < 0.1ms on the fast path:
                    // - Abort & defer 250ms immediately if an active stroke/drag is in progress
                    //   so `layer.pixels` Arc::strong_count NEVER gets bumped to 2 mid-stroke!
                    // - Navigator thumbnail: prefer sampling the presenter-updated
                    //   `composite_cache_rgba` without compositing under lock; only fall back to
                    //   `ensure_composite_cache_rgba()` after 2 idle retries (~680ms) if no
                    //   presenter pulled the dirty rect (e.g. occluded window or headless test)
                    //   so the navigator never stays permanently stale.
                    let snapshot = {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let blocked = worker.stroke_active.load(Ordering::Acquire)
                            || guard.is_thumbnail_worker_blocked();
                        if blocked {
                            None
                        } else {
                            let doc = guard.active_doc_mut();
                            let doc_id = doc.id.clone();
                            let w = doc.width;
                            let h = doc.height;
                            let content_rev = doc.thumb_content_revision;
                            let dirty_layers: Vec<(String, u64, Arc<Vec<u32>>)> = doc
                                .layers
                                .iter()
                                .filter(|l| !l.is_group && l.thumb_dirty)
                                .map(|l| (l.id.clone(), l.pixel_gen, l.pixels.clone()))
                                .collect();
                            let required =
                                (w as usize).saturating_mul(h as usize).saturating_mul(4);
                            let nav_needed = content_rev != doc.thumb_synced_revision
                                || doc.navigator_thumbnail_url.url.is_empty();
                            let (nav_sample, nav_deferred) = if !nav_needed || w == 0 || h == 0 {
                                (None, false)
                            } else if !doc.composite_dirty
                                && doc.dirty_rect.is_none()
                                && doc.composite_cache_rgba.len() >= required
                            {
                                (
                                    Some(sample_rgba_raw_nearest(
                                        &doc.composite_cache_rgba,
                                        w,
                                        h,
                                        NAV_THUMB_MAX_SIDE,
                                    )),
                                    false,
                                )
                            } else if content_rev == last_deferred_rev && defer_retries >= 2 {
                                doc.ensure_composite_cache_rgba();
                                if doc.composite_cache_rgba.len() >= required {
                                    (
                                        Some(sample_rgba_raw_nearest(
                                            &doc.composite_cache_rgba,
                                            w,
                                            h,
                                            NAV_THUMB_MAX_SIDE,
                                        )),
                                        false,
                                    )
                                } else {
                                    (None, false)
                                }
                            } else {
                                (None, true)
                            };
                            Some((
                                doc_id,
                                w,
                                h,
                                content_rev,
                                dirty_layers,
                                nav_sample,
                                nav_deferred,
                            ))
                        }
                    };
                    let Some((doc_id, w, h, content_rev, dirty_layers, nav_sample, nav_deferred)) =
                        snapshot
                    else {
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        if guard.deadline.is_none() {
                            guard.deadline =
                                Some(MonotonicInstant::now() + Duration::from_millis(250));
                            worker.armed.store(true, Ordering::Release);
                        }
                        continue;
                    };

                    // Render thumbnails & PNG encode completely outside the CoreState lock!
                    // Drop each `pixels_arc` immediately after rasterizing its thumbnail so
                    // `Arc::strong_count` returns to 1 as fast as possible.
                    let mut rendered_layers = Vec::with_capacity(dirty_layers.len());
                    for (layer_id, orig_pixel_gen, pixels_arc) in dirty_layers {
                        let (raw_w, raw_h, raw_rgba) =
                            sample_argb_raw_nearest(&pixels_arc, w, h, LAYER_THUMB_MAX_SIDE);
                        drop(pixels_arc);
                        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            LAYER_THUMB_MAX_SIDE,
                            LAYER_THUMB_CHECKER_CELL,
                        );
                        let url = mem_images::put_pixel_thumbnail(
                            &format!("layer/{doc_id}/{layer_id}"),
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            &fb_rgba,
                            fb_w,
                            fb_h,
                        );
                        rendered_layers.push((layer_id, orig_pixel_gen, url));
                    }
                    let nav_url = nav_sample.map(|(raw_w, raw_h, raw_rgba)| {
                        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            NAV_THUMB_MAX_SIDE,
                            NAV_THUMB_CHECKER_CELL,
                        );
                        mem_images::put_pixel_thumbnail(
                            &format!("navigator/{doc_id}"),
                            &raw_rgba,
                            raw_w,
                            raw_h,
                            &fb_rgba,
                            fb_w,
                            fb_h,
                        )
                    });

                    let mut should_wake = false;
                    let mut deferred_for_stroke = false;
                    let mut still_pending_newer_edit = false;
                    if !rendered_layers.is_empty() || nav_url.is_some() {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let stroke_busy = worker.stroke_active.load(Ordering::Acquire)
                            || guard.active_doc().active_stroke.is_some();
                        if let Some(doc) = guard.documents.iter_mut().find(|d| d.id == doc_id) {
                            for (layer_id, orig_pixel_gen, url) in rendered_layers {
                                if let Some(layer) =
                                    doc.layers.iter_mut().find(|l| l.id == layer_id)
                                {
                                    layer.thumbnail_url = url;
                                    if layer.pixel_gen == orig_pixel_gen {
                                        layer.thumb_dirty = false;
                                    }
                                }
                            }
                            if let Some(url) = nav_url {
                                doc.navigator_thumbnail_url = url;
                                if doc.thumb_content_revision == content_rev {
                                    doc.thumb_synced_revision = content_rev;
                                }
                            }
                            if !nav_deferred && doc.has_pending_thumbnail_update() {
                                still_pending_newer_edit = true;
                            }
                            if stroke_busy {
                                deferred_for_stroke = true;
                            } else {
                                should_wake = true;
                            }
                        }
                        if should_wake {
                            guard.bridge_mutated = true;
                        }
                        if !stroke_busy {
                            guard.schedule_live_bedrock_texture_sync_if_needed();
                        }
                    } else {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let stroke_busy = worker.stroke_active.load(Ordering::Acquire)
                            || guard.active_doc().active_stroke.is_some();
                        if !stroke_busy {
                            guard.schedule_live_bedrock_texture_sync_if_needed();
                        }
                    }
                    if should_wake && !worker.stroke_active.load(Ordering::Acquire) {
                        crate::native_bridge::wake_ui();
                    } else if deferred_for_stroke {
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        if guard.deadline.is_none() {
                            guard.deadline =
                                Some(MonotonicInstant::now() + Duration::from_millis(250));
                            worker.armed.store(true, Ordering::Release);
                        }
                    }

                    if nav_deferred {
                        if content_rev != last_deferred_rev {
                            last_deferred_rev = content_rev;
                            defer_retries = 0;
                        }
                        defer_retries = defer_retries.saturating_add(1);
                        let mut guard = worker
                            .state
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner());
                        if guard.deadline.is_none() {
                            guard.deadline =
                                Some(MonotonicInstant::now() + Duration::from_millis(250));
                            worker.armed.store(true, Ordering::Release);
                        }
                    } else {
                        defer_retries = 0;
                        if still_pending_newer_edit {
                            let mut guard = worker
                                .state
                                .lock()
                                .unwrap_or_else(|poison| poison.into_inner());
                            if guard.deadline.is_none() {
                                guard.deadline =
                                    Some(MonotonicInstant::now() + Duration::from_millis(180));
                                worker.armed.store(true, Ordering::Release);
                            }
                        }
                    }
                }
            });
        debouncer
    }

    pub(crate) fn set_stroke_active(&self, active: bool) {
        self.stroke_active.store(active, Ordering::Release);
    }

    pub(crate) fn is_stroke_active(&self) -> bool {
        self.stroke_active.load(Ordering::Acquire)
    }

    pub(super) fn attach_core(&self, core: Weak<Mutex<CoreState>>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.core = core;
    }

    pub(super) fn schedule(&self) {
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.deadline = Some(MonotonicInstant::now() + Duration::from_millis(180));
            self.armed.store(true, Ordering::Release);
        }
        self.cv.notify_one();
    }

    /// Arm the 180ms timer only if it is currently idle, so high-frequency hover/idle
    /// checks never push back an already-pending deadline.
    pub(crate) fn ensure_scheduled(&self) {
        if self.armed.load(Ordering::Acquire) {
            return;
        }
        let mut notify = false;
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if guard.deadline.is_none() {
                guard.deadline = Some(MonotonicInstant::now() + Duration::from_millis(180));
                self.armed.store(true, Ordering::Release);
                notify = true;
            }
        }
        if notify {
            self.cv.notify_one();
        }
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
pub(crate) struct ThumbDebouncer {
    pending: AtomicBool,
    stroke_active: Arc<AtomicBool>,
}

#[cfg(target_family = "wasm")]
impl ThumbDebouncer {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            pending: AtomicBool::new(false),
            stroke_active: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(crate) fn set_stroke_active(&self, active: bool) {
        self.stroke_active.store(active, Ordering::Release);
    }

    pub(crate) fn is_stroke_active(&self) -> bool {
        self.stroke_active.load(Ordering::Acquire)
    }

    pub(super) fn attach_core(&self, _core: Weak<Mutex<CoreState>>) {}

    pub(super) fn schedule(&self) {
        self.pending.store(true, Ordering::Release);
    }

    pub(crate) fn ensure_scheduled(&self) {
        self.pending.store(true, Ordering::Release);
    }

    pub(crate) fn take_pending(&self) -> bool {
        self.pending.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn mark_pending(&self) {
        self.pending.store(true, Ordering::Release);
    }

    pub(super) fn shutdown(&self) {}
}

/// Downsample an RGBA8 canvas buffer to fit inside `max_side × max_side` for fast 3D skin sampling.
pub(super) fn downsample_rgba_max_side(
    src: &[u8],
    w: u32,
    h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    if w == 0 || h == 0 || (w <= max_side && h <= max_side) {
        return (w, h, src.to_vec());
    }
    let scale = (max_side as f64) / (w.max(h) as f64);
    let dw = ((w as f64 * scale).round() as u32).max(1);
    let dh = ((h as f64 * scale).round() as u32).max(1);
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    let sw = w as usize;
    let sh = h as usize;
    for y in 0..(dh as usize) {
        let sy = ((y * sh) / (dh as usize)).min(sh - 1);
        for x in 0..(dw as usize) {
            let sx = ((x * sw) / (dw as usize)).min(sw - 1);
            let s_off = (sy * sw + sx) * 4;
            let d_off = (y * (dw as usize) + x) * 4;
            out[d_off..d_off + 4].copy_from_slice(&src[s_off..s_off + 4]);
        }
    }
    (dw, dh, out)
}
