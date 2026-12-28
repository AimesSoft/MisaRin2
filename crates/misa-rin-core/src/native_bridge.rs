//! In-process C ABI & Android JNI bridge for cross-platform `NativeView` zero-copy canvas connection
//! (macOS/iOS Swift `@_silgen_name`, Windows C++ `extern "C"`, GTK 4 Rust, Android JNI).
//!
//! C ABI Exports:
//! - `misarin_bridge_canvas_dimensions(out_w, out_h) -> i32`
//! - `misarin_bridge_render_composite_rgba(out_buf, buf_len, out_w, out_h, out_rev) -> i32`
//! - `misarin_bridge_pointer_event(kind, x, y, pressure, tilt_x, tilt_y, device_type, modifiers, timestamp_ms) -> i32`
//! - `misarin_bridge_gesture(kind, scale, rotation_rad, dx, dy) -> i32`
//! - `misarin_bridge_gesture_at(kind, scale, rotation_rad, dx, dy, focal_dx, focal_dy) -> i32`
//! - `misarin_bridge_spray_tick(timestamp_ms) -> i32`
//! - `misarin_bridge_fit_view(view_w, view_h) -> i32`
//! - `misarin_bridge_set_hsv(h, s, v) -> i32`
//! - `misarin_bridge_overlay_json(out_buf, buf_len) -> i32`
//! - `misarin_bridge_overlay_metadata_json(out_buf, buf_len) -> i32`
//! - `misarin_bridge_selection_geometry(known_generation, generation, quads, capacity, fill_count) -> i32`
//! - `misarin_bridge_revision() -> u64`
//! - `misarin_bridge_viewport_revision() -> u64`
//! - `misarin_bridge_read_viewport(out_vp) -> i32`
//! - `misarin_bridge_frame_tick(timestamp_ms) -> fps_x10`
//! - `misarin_bridge_reset_frame_clock()`
//! - `misarin_bridge_set_render_backend(platform_ptr, platform_len, backend_ptr, backend_len)`
//! - `misarin_bridge_report_perf(fps_x10, frame_time_us)`
//!
//! Android JNI Exports (`#[cfg(target_os = "android")]`):
//! - `nativeCanvasDimensions`
//! - `nativeRenderCompositeRgba`
//! - `nativePointerEvent`
//! - `nativeGesture`
//! - `nativeOverlayJson`
//! - `nativeRevision`
//! - `nativeFrameTick`
//! - `nativeResetFrameClock`
//! - `nativeSetRenderBackend`

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

use bern::wake::Waker;

use crate::clock::MonotonicInstant;
use crate::core_state::{self, CoreState};

static ACTIVE_CORE: OnceLock<RwLock<Option<Arc<Mutex<CoreState>>>>> = OnceLock::new();
#[cfg(test)]
thread_local! {
    static TEST_ACTIVE_CORE: std::cell::RefCell<Option<std::sync::Weak<Mutex<CoreState>>>> =
        const { std::cell::RefCell::new(None) };
}
static ACTIVE_WAKER: OnceLock<RwLock<Option<Waker>>> = OnceLock::new();
static BRIDGE_REVISION: AtomicU64 = AtomicU64::new(1);
static BRIDGE_PIXEL_REVISION: AtomicU64 = AtomicU64::new(1);
// A displayed prediction requests one more frame until its 32 ms lifetime ends.
static PREDICTION_FRAME_AT_MS: AtomicU64 = AtomicU64::new(0);
static BRIDGE_OVERLAY_REVISION: AtomicU64 = AtomicU64::new(1);
static BRIDGE_VIEWPORT_REVISION: AtomicU64 = AtomicU64::new(1);
static REF_BRIDGE_REVISION: AtomicU64 = AtomicU64::new(1);
static HAS_LIVE_CANVAS_REF: AtomicBool = AtomicBool::new(false);
static LAST_REF_WAKE_MS: AtomicU64 = AtomicU64::new(0);
#[cfg(not(target_family = "wasm"))]
static REF_TRAILING_SCHEDULED: AtomicBool = AtomicBool::new(false);
#[cfg(not(target_family = "wasm"))]
const REF_WAKE_THROTTLE_MS: u64 = 60;
static BRIDGE_TEXT_EDITING: AtomicBool = AtomicBool::new(false);
static SCENE3D_CAMERA_DRAGGING: AtomicBool = AtomicBool::new(false);
static FREEHAND_STROKE_ACTIVE: AtomicBool = AtomicBool::new(false);
static DARK_CANVAS_BG_RGB: AtomicU32 = AtomicU32::new(0x0028_2828);
static DARK_RULER_BG_RGB: AtomicU32 = AtomicU32::new(0x0032_3232);
static BRIDGE_EPOCH: OnceLock<MonotonicInstant> = OnceLock::new();
static GESTURE_UI_SYNC_NEEDED: AtomicBool = AtomicBool::new(false);
mod frame_stats;
#[cfg(any(target_os = "linux", test))]
pub mod gtk_input;
mod process_stats;
mod selection_geometry;
pub use frame_stats::frame_tick;
pub use selection_geometry::misarin_bridge_selection_geometry;

pub fn reset_frame_clock() {
    frame_stats::reset_frame_clock();
    LIVE_PRESENTED_FPS.store(0, Ordering::Release);
}

// Pack both measurements so the status bar never mixes consecutive windows.
static LIVE_PERF: AtomicU64 = AtomicU64::new(0);
// Explicit switch for HUD / diagnostics CPU sampling so hidden panels incur zero OS syscalls.
static CPU_SAMPLING_ENABLED: AtomicBool = AtomicBool::new(false);
static LIVE_CPU_X10: AtomicU32 = AtomicU32::new(0);
/// Maximum age (ms) before a `presented_fps` reading decays back to 0.0 when
/// no new presentation feedback arrives (e.g. idle canvas).
const PRESENTED_FPS_STALE_MS: u64 = 1000;
const PRESENTED_FPS_X10_BITS: u32 = 20;
const PRESENTED_FPS_X10_MASK: u64 = (1u64 << PRESENTED_FPS_X10_BITS) - 1;
const PRESENTED_FPS_STAMP_MASK: u64 = (1u64 << (64 - PRESENTED_FPS_X10_BITS)) - 1;
// Atomic pack: upper 44 bits = monotonic_ms + 1 (0 = unset), lower 20 bits = presented_fps_x10.
static LIVE_PRESENTED_FPS: AtomicU64 = AtomicU64::new(0);
static LAST_QUEUED_PRESENTED_FPS_X10: AtomicU32 = AtomicU32::new(0);
static LIVE_DISPLAY_REFRESH_MHZ: AtomicU32 = AtomicU32::new(0);
// Platform + native presentation backend reported by the active canvas surface.
static RENDER_BACKEND_INFO: OnceLock<RwLock<(String, String)>> = OnceLock::new();
static RENDER_BACKEND_GENERATION: AtomicU64 = AtomicU64::new(0);
// Lock-free live brush cursor diameter (f32::to_bits) pushed while a freehand stroke is active.
// 0.0 (bits == 0) means no live override; native renderers fall back to `overlay.cursor.diameter`.
static LIVE_BRUSH_CURSOR_DIAMETER_BITS: AtomicU32 = AtomicU32::new(0);
// Input and undo commit synchronously. Coalesce UI notifications at the
// display boundary so a pen-up cannot start a layout pass just before vsync.
const FRAME_SIZE: u32 = 1;
const FRAME_STROKE: u32 = 2;
static FRAME_REQUESTS: AtomicU32 = AtomicU32::new(0);
static SIZE_READY: AtomicBool = AtomicBool::new(false);
static PERF_WAKE_PENDING: AtomicBool = AtomicBool::new(false);
static STROKE_LATENCY_DIRTY: AtomicBool = AtomicBool::new(false);
static LAST_HSV_WAKE_MS: AtomicU64 = AtomicU64::new(0);
#[cfg(not(target_family = "wasm"))]
static HSV_TRAILING_SCHEDULED: AtomicBool = AtomicBool::new(false);
#[cfg(not(target_family = "wasm"))]
const HSV_WAKE_THROTTLE_MS: u64 = 70;

pub const VIEWPORT_FLAG_SHOW_RULERS: u32 = 1 << 0;
pub const VIEWPORT_FLAG_SHOW_PIXEL_GRID: u32 = 1 << 1;
pub const VIEWPORT_FLAG_MIRROR_PREVIEW: u32 = 1 << 2;
pub const VIEWPORT_FLAG_BLACK_WHITE_PREVIEW: u32 = 1 << 3;
pub const VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY: u32 = 1 << 4;
pub const VIEWPORT_FLAG_IS_SPRAYING: u32 = 1 << 5;
pub const VIEWPORT_FLAG_PERF_OVERLAY_ENABLED: u32 = 1 << 6;

/// Zero-copy, fixed-layout C ABI viewport snapshot read at display refresh rate (120Hz/240Hz)
/// without JSON serialization or heap allocation.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct MisarinBridgeViewport {
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub rotation_deg: f64,
    pub canvas_w: u32,
    pub canvas_h: u32,
    /// bit 0: show_rulers, bit 1: show_pixel_grid, bit 2: mirror_preview,
    /// bit 3: black_white_preview, bit 4: has_active_overlay, bit 5: is_spraying,
    /// bit 6: perf_overlay_enabled
    pub flags: u32,
    pub _pad: u32,
    pub viewport_rev: u64,
    pub overlay_rev: u64,
    pub pixel_rev: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ViewportStateFingerprint {
    zoom_bits: u64,
    pan_x_bits: u64,
    pan_y_bits: u64,
    rotation_deg_bits: u64,
    canvas_w: u32,
    canvas_h: u32,
    flags: u32,
}

#[inline]
fn compute_viewport_flags(core: &CoreState) -> u32 {
    let doc = core.active_doc();
    let mut flags = VIEWPORT_FLAG_SHOW_RULERS;
    if doc.pixel_grid_visible {
        flags |= VIEWPORT_FLAG_SHOW_PIXEL_GRID;
    }
    if doc.mirror_preview {
        flags |= VIEWPORT_FLAG_MIRROR_PREVIEW;
    }
    if doc.black_white_preview {
        flags |= VIEWPORT_FLAG_BLACK_WHITE_PREVIEW;
    }
    if core.has_active_overlay() {
        flags |= VIEWPORT_FLAG_HAS_ACTIVE_OVERLAY;
    }
    if core.is_spraying() {
        flags |= VIEWPORT_FLAG_IS_SPRAYING;
    }
    if core.prefs.show_fps_overlay {
        flags |= VIEWPORT_FLAG_PERF_OVERLAY_ENABLED;
    }
    flags
}

#[inline]
fn capture_viewport_fingerprint(core: &CoreState) -> ViewportStateFingerprint {
    let doc = core.active_doc();
    ViewportStateFingerprint {
        zoom_bits: doc.view_zoom.to_bits(),
        pan_x_bits: doc.view_pan_x.to_bits(),
        pan_y_bits: doc.view_pan_y.to_bits(),
        rotation_deg_bits: doc.view_rotation_deg.to_bits(),
        canvas_w: doc.width,
        canvas_h: doc.height,
        flags: compute_viewport_flags(core),
    }
}

fn monotonic_ms() -> u64 {
    let start = BRIDGE_EPOCH.get_or_init(MonotonicInstant::now);
    start.elapsed().as_millis().min(u64::MAX as u128) as u64
}

fn core_slot() -> &'static RwLock<Option<Arc<Mutex<CoreState>>>> {
    ACTIVE_CORE.get_or_init(|| RwLock::new(None))
}

fn waker_slot() -> &'static RwLock<Option<Waker>> {
    ACTIVE_WAKER.get_or_init(|| RwLock::new(None))
}

fn render_backend_slot() -> &'static RwLock<(String, String)> {
    RENDER_BACKEND_INFO.get_or_init(|| RwLock::new((String::new(), String::new())))
}

/// Register the active `CoreState` instance for the in-process `NativeView` bridge.
pub fn register_core(core: Arc<Mutex<CoreState>>) {
    let (dark_brightness, text_editing, has_live_ref, sample_cpu) = {
        let guard = core.lock().unwrap_or_else(|poison| poison.into_inner());
        let has_live = guard.reference_cards.iter().any(|c| {
            c.source_doc_id
                .as_deref()
                .is_some_and(|doc_id| guard.documents.iter().any(|d| d.id == doc_id))
        });
        (
            guard.appearance_tuning.dark_brightness,
            guard.is_text_editing_active(),
            has_live,
            guard.should_sample_cpu(),
        )
    };
    sync_dark_palette_colors(dark_brightness);
    frame_stats::reset();
    process_stats::reset();
    {
        let mut slot = render_backend_slot()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        if !slot.0.is_empty() || !slot.1.is_empty() {
            slot.0.clear();
            slot.1.clear();
            RENDER_BACKEND_GENERATION.fetch_add(1, Ordering::AcqRel);
        }
    }
    FRAME_REQUESTS.store(0, Ordering::Release);
    SIZE_READY.store(false, Ordering::Release);
    LIVE_PERF.store(0, Ordering::Release);
    LIVE_CPU_X10.store(0, Ordering::Release);
    LIVE_PRESENTED_FPS.store(0, Ordering::Release);
    LAST_QUEUED_PRESENTED_FPS_X10.store(0, Ordering::Release);
    LIVE_DISPLAY_REFRESH_MHZ.store(0, Ordering::Release);
    CPU_SAMPLING_ENABLED.store(sample_cpu, Ordering::Release);
    if sample_cpu {
        process_stats::prime();
    }
    PERF_WAKE_PENDING.store(false, Ordering::Release);
    STROKE_LATENCY_DIRTY.store(false, Ordering::Release);
    sync_text_editing_flag_value(text_editing);
    sync_scene3d_camera_dragging_flag(false);
    sync_freehand_stroke_active_flag(false);
    sync_live_brush_cursor_diameter(None);
    set_has_live_canvas_ref(has_live_ref);
    GESTURE_UI_SYNC_NEEDED.store(false, Ordering::Release);
    #[cfg(test)]
    TEST_ACTIVE_CORE.with(|slot| {
        *slot.borrow_mut() = Some(Arc::downgrade(&core));
    });
    *core_slot()
        .write()
        .unwrap_or_else(|poison| poison.into_inner()) = Some(core);
    bump_revision();
    bump_pixel_revision();
    bump_overlay_revision();
    bump_viewport_revision();
    bump_ref_revision();
    #[cfg(target_family = "wasm")]
    wasm_bridge::install_global_bridge();
}

/// Lock-free update of the active text-editing state flag.
#[inline]
pub(crate) fn sync_text_editing_flag_value(active: bool) {
    BRIDGE_TEXT_EDITING.store(active, Ordering::Release);
}

/// Synchronize `BRIDGE_TEXT_EDITING` from the active `CoreState`.
pub fn sync_text_editing_flag() {
    let active = active_core()
        .map(|core_arc| {
            let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.is_text_editing_active()
        })
        .unwrap_or(false);
    BRIDGE_TEXT_EDITING.store(active, Ordering::Release);
}

/// Lock-free check whether an interactive canvas text editing session is currently active.
#[inline]
pub fn text_is_editing() -> bool {
    BRIDGE_TEXT_EDITING.load(Ordering::Acquire)
}

/// Lock-free update of the active 3D layer camera drag flag.
#[inline]
pub(crate) fn sync_scene3d_camera_dragging_flag(active: bool) {
    SCENE3D_CAMERA_DRAGGING.store(active, Ordering::Release);
}

/// Lock-free check whether a 3D layer camera orbit/pan/zoom drag is currently active.
#[inline]
pub fn is_scene3d_camera_dragging() -> bool {
    SCENE3D_CAMERA_DRAGGING.load(Ordering::Acquire)
}

/// Lock-free update of the active freehand paint stroke flag.
#[inline]
pub(crate) fn sync_freehand_stroke_active_flag(active: bool) {
    FREEHAND_STROKE_ACTIVE.store(active, Ordering::Release);
}

/// Lock-free check whether a freehand paint / selection-pen stroke is currently active.
#[inline]
pub fn is_freehand_stroke_active() -> bool {
    FREEHAND_STROKE_ACTIVE.load(Ordering::Acquire)
}

/// Lock-free update of the active freehand stroke's live brush cursor diameter (canvas px).
/// Pass `None` outside an active pressure-tracking stroke to restore static `overlay.cursor.diameter`.
#[inline]
pub(crate) fn sync_live_brush_cursor_diameter(diameter: Option<f64>) {
    let bits = match diameter {
        Some(d) if d.is_finite() && d > 0.0 => (d as f32).to_bits(),
        _ => 0,
    };
    LIVE_BRUSH_CURSOR_DIAMETER_BITS.store(bits, Ordering::Release);
}

/// Lock-free read of the live brush cursor diameter (canvas px) for the active freehand stroke.
/// Returns `0.0` when no live override is active (hosts fall back to `overlay.cursor.diameter`).
#[inline]
pub fn live_brush_cursor_diameter() -> f32 {
    let v = f32::from_bits(LIVE_BRUSH_CURSOR_DIAMETER_BITS.load(Ordering::Acquire));
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// Synchronize the lock-free darkroom canvas & ruler RGB caches from `dark_brightness`.
pub fn sync_dark_palette_colors(brightness: f64) {
    DARK_CANVAS_BG_RGB.store(
        core_state::dark_canvas_bg_rgb(brightness),
        Ordering::Release,
    );
    DARK_RULER_BG_RGB.store(core_state::dark_ruler_bg_rgb(brightness), Ordering::Release);
}

/// Read the active pure-neutral darkroom canvas surround color (`0x00RRGGBB`) without locking.
pub fn dark_canvas_bg_rgb() -> u32 {
    DARK_CANVAS_BG_RGB.load(Ordering::Acquire)
}

/// Read the active pure-neutral darkroom 18px ruler strip color (`0x00RRGGBB`) without locking.
pub fn dark_ruler_bg_rgb() -> u32 {
    DARK_RULER_BG_RGB.load(Ordering::Acquire)
}

static WAKE_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Store the current Bern engine `Waker` so pointer/gesture FFI calls wake the UI loop.
pub fn set_waker(waker: Option<Waker>) {
    if let Some(w) = waker {
        let should_wake = WAKE_PENDING.swap(false, Ordering::AcqRel);
        *waker_slot()
            .write()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(w.clone());
        if should_wake {
            w.wake();
        }
    }
}

/// Increment and return the monotonic canvas revision counter.
pub fn bump_revision() -> u64 {
    BRIDGE_REVISION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Read the current monotonic revision without locking.
pub fn current_revision() -> u64 {
    BRIDGE_REVISION.load(Ordering::Acquire)
}

/// Increment and return the monotonic pixel-content revision counter.
/// Also bumps `REF_BRIDGE_REVISION` lock-free when any live canvas-linked reference card is active.
pub fn bump_pixel_revision() -> u64 {
    if HAS_LIVE_CANVAS_REF.load(Ordering::Relaxed) {
        bump_ref_revision();
    }
    bump_present_revision()
}

/// A display-only change must not invalidate live reference images.
pub(crate) fn bump_present_revision() -> u64 {
    BRIDGE_PIXEL_REVISION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Read the current monotonic pixel-content revision without locking.
pub fn current_pixel_revision() -> u64 {
    BRIDGE_PIXEL_REVISION.load(Ordering::Acquire)
}

pub(crate) fn request_prediction_frame() {
    PREDICTION_FRAME_AT_MS.store(monotonic_ms() + 4, Ordering::Release);
}

pub fn poll_pixel_revision() -> u64 {
    let due = PREDICTION_FRAME_AT_MS.load(Ordering::Acquire);
    if due != 0
        && monotonic_ms() >= due
        && PREDICTION_FRAME_AT_MS
            .compare_exchange(due, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        return bump_pixel_revision();
    }
    current_pixel_revision()
}

/// Increment and return the monotonic overlay-state revision counter.
pub fn bump_overlay_revision() -> u64 {
    BRIDGE_OVERLAY_REVISION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Read the current monotonic overlay-state revision without locking.
pub fn current_overlay_revision() -> u64 {
    BRIDGE_OVERLAY_REVISION.load(Ordering::Acquire)
}

/// Increment and return the monotonic viewport-state revision counter.
pub fn bump_viewport_revision() -> u64 {
    BRIDGE_VIEWPORT_REVISION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Read the current monotonic viewport-state revision without locking.
pub fn current_viewport_revision() -> u64 {
    BRIDGE_VIEWPORT_REVISION.load(Ordering::Acquire)
}

/// Increment and return the monotonic reference-image revision counter.
pub fn bump_ref_revision() -> u64 {
    REF_BRIDGE_REVISION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Read the current monotonic reference-image revision without locking.
pub fn current_ref_revision() -> u64 {
    REF_BRIDGE_REVISION.load(Ordering::Acquire)
}

/// Update the lock-free flag indicating whether at least one live canvas-linked reference card exists.
#[inline]
pub fn set_has_live_canvas_ref(active: bool) {
    HAS_LIVE_CANVAS_REF.store(active, Ordering::Release);
}

fn wake_engine_ref_throttled() {
    #[cfg(not(target_family = "wasm"))]
    {
        let now = monotonic_ms();
        let last = LAST_REF_WAKE_MS.load(Ordering::Relaxed);
        if now.saturating_sub(last) >= REF_WAKE_THROTTLE_MS {
            LAST_REF_WAKE_MS.store(now, Ordering::Relaxed);
            wake_engine();
        } else if !REF_TRAILING_SCHEDULED.swap(true, Ordering::AcqRel) {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(REF_WAKE_THROTTLE_MS));
                REF_TRAILING_SCHEDULED.store(false, Ordering::Release);
                LAST_REF_WAKE_MS.store(monotonic_ms(), Ordering::Relaxed);
                wake_engine();
            });
        }
    }
    #[cfg(target_family = "wasm")]
    {
        LAST_REF_WAKE_MS.store(monotonic_ms(), Ordering::Relaxed);
        wake_engine();
    }
}

pub(crate) fn live_sample() -> (u32, u32) {
    let sample = LIVE_PERF.load(Ordering::Acquire);
    ((sample >> 32) as u32, sample as u32)
}

pub fn live_fps() -> f64 {
    f64::from(live_sample().0) / 10.0
}

pub fn live_frame_time_us() -> u32 {
    live_sample().1
}

fn pack_presented_fps(x10: u32, now_ms: u64) -> u64 {
    if x10 == 0 {
        return 0;
    }
    let clamped_x10 = u64::from(x10.min(99_999));
    let stamped = now_ms.saturating_add(1) & PRESENTED_FPS_STAMP_MASK;
    (stamped << PRESENTED_FPS_X10_BITS) | clamped_x10
}

fn live_presented_fps_x10_at(now_ms: u64) -> u32 {
    let packed = LIVE_PRESENTED_FPS.load(Ordering::Acquire);
    let x10 = (packed & PRESENTED_FPS_X10_MASK) as u32;
    let stamped = packed >> PRESENTED_FPS_X10_BITS;
    if x10 == 0 || stamped == 0 {
        return 0;
    }
    let updated_ms = stamped - 1;
    if now_ms.saturating_sub(updated_ms) > PRESENTED_FPS_STALE_MS {
        0
    } else {
        x10
    }
}

fn set_presented_fps_at(fps: Option<f64>, now_ms: u64) {
    let x10 = fps
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| (value.min(9_999.9) * 10.0).round() as u32)
        .unwrap_or(0);
    LIVE_PRESENTED_FPS.store(pack_presented_fps(x10, now_ms), Ordering::Release);
}

pub fn live_presented_fps() -> f64 {
    f64::from(live_presented_fps_x10_at(monotonic_ms())) / 10.0
}

pub fn set_presented_fps(fps: Option<f64>) {
    set_presented_fps_at(fps, monotonic_ms());
}

pub fn live_display_refresh_hz() -> f64 {
    f64::from(LIVE_DISPLAY_REFRESH_MHZ.load(Ordering::Acquire)) / 1000.0
}

pub fn set_display_refresh_hz(hz: Option<f64>) {
    let mhz = hz
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| (value.min(4_000_000.0) * 1000.0).round() as u32)
        .unwrap_or(0);
    if LIVE_DISPLAY_REFRESH_MHZ.swap(mhz, Ordering::AcqRel) != mhz
        && !PERF_WAKE_PENDING.swap(true, Ordering::AcqRel)
    {
        wake_engine();
    }
}

/// Enable or disable process CPU sampling on the 500 ms perf-window beat.
///
/// Toggling resets `process_stats` and clears the published reading so reopening
/// the HUD never reports a multi-minute average accumulated while hidden. When
/// enabling, a fresh CPU baseline is primed immediately so the first 500 ms
/// display window emits a live reading.
pub fn set_cpu_sampling_enabled(enabled: bool) {
    let prev = CPU_SAMPLING_ENABLED.swap(enabled, Ordering::AcqRel);
    if prev != enabled {
        LIVE_CPU_X10.store(0, Ordering::Release);
        if enabled {
            process_stats::prime();
        } else {
            process_stats::reset();
        }
    }
}

/// Whether process CPU sampling is currently active for the performance HUD.
pub fn is_cpu_sampling_enabled() -> bool {
    CPU_SAMPLING_ENABLED.load(Ordering::Acquire)
}

/// Read the latest published process CPU usage (%) without issuing OS syscalls.
pub fn live_cpu_percent() -> f64 {
    if !is_cpu_sampling_enabled() {
        return 0.0;
    }
    f64::from(LIVE_CPU_X10.load(Ordering::Acquire)) / 10.0
}

pub fn live_cpu_machine_percent() -> f64 {
    if !is_cpu_sampling_enabled() {
        return 0.0;
    }
    process_stats::machine_percent_from_percent_x10(LIVE_CPU_X10.load(Ordering::Acquire))
}

/// Record the active platform label and native presentation backend reported by a canvas surface.
///
/// Only bumps the generation counter and wakes the engine when either string actually changes.
pub fn set_render_backend_info(platform: &str, backend: &str) {
    let platform = platform.trim();
    let backend = backend.trim();
    let changed = {
        let mut slot = render_backend_slot()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.0 == platform && slot.1 == backend {
            false
        } else {
            slot.0.clear();
            slot.0.push_str(platform);
            slot.1.clear();
            slot.1.push_str(backend);
            RENDER_BACKEND_GENERATION.fetch_add(1, Ordering::AcqRel);
            true
        }
    };
    if changed {
        wake_engine();
    }
}

/// Read the latest `(platform, backend)` reported by the native canvas surface.
pub fn render_backend_info() -> (String, String) {
    let slot = render_backend_slot()
        .read()
        .unwrap_or_else(|poison| poison.into_inner());
    (slot.0.clone(), slot.1.clone())
}

/// Monotonic generation counter incremented whenever `set_render_backend_info` changes values.
pub fn render_backend_generation() -> u64 {
    RENDER_BACKEND_GENERATION.load(Ordering::Acquire)
}

pub(crate) fn frame_interval_tenths_ms(us: u32) -> u32 {
    us.saturating_add(50) / 100
}

pub(crate) fn request_brush_size_frame() {
    FRAME_REQUESTS.fetch_or(FRAME_SIZE, Ordering::Release);
}

/// Returns whether a completed stroke UI wake is currently deferred behind `FRAME_STROKE`.
pub fn has_pending_stroke_frame_request() -> bool {
    FRAME_REQUESTS.load(Ordering::Acquire) & FRAME_STROKE != 0
}

fn take_frame_requests() -> bool {
    if FRAME_REQUESTS.load(Ordering::Acquire) == 0 {
        return false;
    }
    let pending = FRAME_REQUESTS.swap(0, Ordering::AcqRel);
    let size = pending & FRAME_SIZE != 0 && !SIZE_READY.swap(true, Ordering::AcqRel);
    size || pending & FRAME_STROKE != 0
}

pub(crate) fn take_brush_size_frame() -> bool {
    SIZE_READY.swap(false, Ordering::AcqRel)
}

pub(crate) fn take_perf_wake_pending() -> bool {
    PERF_WAKE_PENDING.swap(false, Ordering::AcqRel)
}

/// Publish the latest window even with the optional HUD hidden. Coalesce
/// outstanding reports without invalidating the canvas or its overlays.
pub fn report_perf(fps_x10: u32, frame_time_us: u32) {
    if queue_perf_sample(fps_x10, frame_time_us) {
        wake_engine();
    }
}

fn queue_perf_sample(fps_x10: u32, frame_time_us: u32) -> bool {
    let sample = (u64::from(fps_x10) << 32) | u64::from(frame_time_us);
    let prev = LIVE_PERF.swap(sample, Ordering::AcqRel);
    let cpu_changed = if is_cpu_sampling_enabled() {
        let cpu_x10 = process_stats::sample_x10();
        let prev_cpu_x10 = LIVE_CPU_X10.swap(cpu_x10, Ordering::AcqRel);
        cpu_x10 != prev_cpu_x10
    } else {
        LIVE_CPU_X10.swap(0, Ordering::AcqRel) != 0
    };
    let presented_x10 = live_presented_fps_x10_at(monotonic_ms());
    let presented_changed =
        LAST_QUEUED_PRESENTED_FPS_X10.swap(presented_x10, Ordering::AcqRel) != presented_x10;
    // Input, CPU usage, or presented FPS (including idle expiration) can change
    // even at a steady render rate. Skip idle wakes when nothing displayed changed.
    if !STROKE_LATENCY_DIRTY.swap(false, Ordering::AcqRel)
        && !cpu_changed
        && !presented_changed
        && prev >> 32 == sample >> 32
        && frame_interval_tenths_ms(prev as u32) == frame_interval_tenths_ms(frame_time_us)
    {
        return false;
    }
    !PERF_WAKE_PENDING.swap(true, Ordering::AcqRel)
}

/// Read the authoritative viewport matrix, canvas dimensions, display flags, and monotonic
/// revision counters under a minimal (< 5 µs) lock with zero allocations.
pub fn read_viewport() -> Option<MisarinBridgeViewport> {
    let core_arc = active_core()?;
    let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    let doc = guard.active_doc();
    let flags = compute_viewport_flags(&guard);
    Some(MisarinBridgeViewport {
        zoom: doc.view_zoom,
        pan_x: doc.view_pan_x,
        pan_y: doc.view_pan_y,
        rotation_deg: doc.view_rotation_deg,
        canvas_w: doc.width,
        canvas_h: doc.height,
        flags,
        _pad: 0,
        viewport_rev: current_viewport_revision(),
        overlay_rev: current_overlay_revision(),
        pixel_rev: current_pixel_revision(),
    })
}

fn wake_engine() {
    let waker = waker_slot()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    if let Some(waker) = waker {
        waker.wake();
    } else {
        WAKE_PENDING.store(true, Ordering::Release);
    }
}

/// Wake the Bern engine loop from a background worker thread after updating `CoreState`.
pub(crate) fn wake_ui() {
    wake_engine();
}

fn active_core() -> Option<Arc<Mutex<CoreState>>> {
    #[cfg(test)]
    if let Some(core) =
        TEST_ACTIVE_CORE.with(|slot| slot.borrow().as_ref().and_then(std::sync::Weak::upgrade))
    {
        return Some(core);
    }
    core_slot()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

// =============================================================================
// Safe Rust API (used directly by GTK 4 `canvas.gtk.rs` and Android JNI)
// =============================================================================

/// Read the active canvas dimensions in pixels without unsafe FFI.
pub fn canvas_dimensions() -> Option<(u32, u32)> {
    let core_arc = active_core()?;
    let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    let doc = guard.active_doc();
    Some((doc.width, doc.height))
}

/// Zero-allocation composite pull into a caller-provided RGBA8 slice.
///
/// Returns `Some((width, height, revision, required_or_written))`:
/// - When `out_buf.len() >= width * height * 4`, writes pixels in-place and returns `Ok((w, h, rev, written))`.
/// - When `out_buf.len() < width * height * 4`, writes nothing and returns `Err((w, h, rev, required))`.
/// - Returns `Ok((0, 0, rev, 0))` if no engine is registered.
pub fn render_composite_rgba_into(
    out_buf: &mut [u8],
) -> Result<(u32, u32, u64, usize), (u32, u32, u64, usize)> {
    let Some(core_arc) = active_core() else {
        return Ok((0, 0, current_revision(), 0));
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.flush_pending_scene3d_interactive_render();
    let rev = current_revision();
    let doc = guard.active_doc_mut();
    let w = doc.width;
    let h = doc.height;
    let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    if out_buf.len() < required {
        return Err((w, h, rev, required));
    }
    let written = guard.write_canvas_rgba(&mut out_buf[..required]);
    Ok((w, h, rev, written))
}

/// Dispatch a pointer / stylus / touch event directly into the active engine.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_pointer_event(
    kind: u32,
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    device_type: u32,
    modifiers: u32,
    timestamp_ms: f64,
) -> bool {
    dispatch_pointer_event_ext(
        kind,
        x,
        y,
        pressure,
        tilt_x,
        tilt_y,
        0.0,
        device_type,
        modifiers,
        timestamp_ms,
    )
}

/// Dispatch a pointer / stylus / touch event with stylus barrel rotation (`barrel_rotation_deg`)
/// directly into the active engine.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_pointer_event_ext(
    kind: u32,
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
    device_type: u32,
    modifiers: u32,
    timestamp_ms: f64,
) -> bool {
    dispatch_pointer_event_pencil(
        kind,
        x,
        y,
        pressure,
        tilt_x,
        tilt_y,
        barrel_rotation_deg,
        0.0,
        -1.0,
        -1.0,
        device_type,
        modifiers,
        timestamp_ms,
    )
}

/// Dispatch a full Apple Pencil / stylus pointer event (including hover Z, altitude/azimuth,
/// and barrel rotation) directly into the active engine.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_pointer_event_pencil(
    kind: u32,
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
    hover_z: f64,
    altitude_deg: f64,
    azimuth_deg: f64,
    device_type: u32,
    modifiers: u32,
    timestamp_ms: f64,
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (
        changed,
        should_wake_ui,
        overlay_changed,
        viewport_changed,
        pixel_changed,
        stroke_ended,
        actions_changed,
    ) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pixel_before = guard.active_doc().pixel_revision;
        let actions_rev_before = guard.actions.mutation_revision;
        let ending_stroke =
            kind == core_state::POINTER_UP && guard.active_doc().active_stroke.is_some();
        let was_hidden = !guard.hover_active;
        let latency_before = guard.last_stroke_latency_ms;
        let (changed, should_wake_ui, overlay_changed) = guard
            .handle_pointer_event_detailed_pencil(
                kind,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                barrel_rotation_deg,
                hover_z,
                altitude_deg,
                azimuth_deg,
                device_type,
                modifiers,
                timestamp_ms,
            );
        // The host caches the cursor diameter even outside the canvas. Refresh
        // it once on re-entry if the user resized the brush while it was hidden.
        if was_hidden
            && !overlay_changed
            && let Some(cached) = guard.presented_cursor_diameter
            && guard.visible_brush_diameter().is_some_and(|d| d != cached)
        {
            bump_overlay_revision();
        }
        if guard.last_stroke_latency_ms != latency_before {
            STROKE_LATENCY_DIRTY.store(true, Ordering::Release);
        }
        let vp_after = capture_viewport_fingerprint(&guard);
        let pixel_after = guard.active_doc().pixel_revision;
        let actions_changed = guard.actions.mutation_revision != actions_rev_before;
        sync_text_editing_flag_value(guard.is_text_editing_active());
        sync_scene3d_camera_dragging_flag(
            guard.scene3d_camera_drag.is_some() || guard.scene3d_gizmo_drag.is_some(),
        );
        sync_freehand_stroke_active_flag(guard.is_freehand_stroke_active());
        sync_live_brush_cursor_diameter(guard.live_brush_cursor_diameter());
        (
            changed,
            should_wake_ui,
            overlay_changed,
            vp_before != vp_after,
            pixel_before != pixel_after,
            ending_stroke && guard.active_doc().active_stroke.is_none(),
            actions_changed,
        )
    };
    if viewport_changed {
        bump_viewport_revision();
    }
    if overlay_changed {
        bump_overlay_revision();
    }
    if changed {
        if pixel_changed || overlay_changed || !viewport_changed {
            bump_revision();
        }
        if should_wake_ui {
            // The native canvas consumes pixel revisions directly. Defer only
            // the completed stroke's UI snapshot, never a tool/overlay/actions event.
            if stroke_ended
                && !overlay_changed
                && !viewport_changed
                && !actions_changed
                && frame_stats::has_clock()
            {
                FRAME_REQUESTS.fetch_or(FRAME_STROKE, Ordering::Release);
            } else {
                wake_engine();
            }
        }
        true
    } else {
        false
    }
}

/// Dispatch an Apple Pencil double-tap or Pro squeeze interaction directly into the active engine.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_pencil_interaction(
    interaction_kind: u32,
    phase: u32,
    preferred_action: u32,
    has_hover_pose: bool,
    x: f64,
    y: f64,
    hover_z: f64,
    altitude_deg: f64,
    azimuth_deg: f64,
    barrel_rotation_deg: f64,
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, viewport_changed, overlay_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let ov_before = guard.active_doc().overlay_revision;
        let ok = guard.with_selection_display_update(|core| {
            core.handle_pencil_interaction(
                interaction_kind,
                phase,
                preferred_action,
                has_hover_pose,
                x,
                y,
                hover_z,
                altitude_deg,
                azimuth_deg,
                barrel_rotation_deg,
            )
        });
        guard.sync_thumbnail_refresh_if_needed();
        let vp_after = capture_viewport_fingerprint(&guard);
        let ov_after = guard.active_doc().overlay_revision;
        (ok, vp_before != vp_after, ov_before != ov_after)
    };
    if changed {
        bump_revision();
        if viewport_changed {
            bump_viewport_revision();
        }
        if overlay_changed {
            bump_overlay_revision();
        }
        wake_engine();
        true
    } else {
        false
    }
}

/// Update one of the 11 dynamic curve channels (`size`, `opacity`, `flow`, `softness`,
/// `rotation`, `ratio`, `spacing`, `scatter`, `hue`, `saturation`, `value`) on the active
/// `brush_editor_draft`, refresh its live preview, and wake the UI engine.
/// Returns `1` on success, `0` otherwise.
pub fn set_brush_curve(channel: &str, curve: &str) -> i32 {
    let Some(core_arc) = active_core() else {
        return 0;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.set_brush_draft_curve_channel_curve(channel, curve);
        if ok {
            guard.bridge_mutated = true;
        }
        ok
    };
    if changed {
        bump_revision();
        wake_engine();
        1
    } else {
        0
    }
}

/// Automatically fit the active document centered inside `(view_w, view_h)` if it has not
/// been manually adjusted or auto-fitted yet.
pub fn dispatch_fit_view(view_w: f64, view_h: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.fit_active_view_to_viewport(view_w, view_h)
    };
    if changed {
        bump_viewport_revision();
        bump_revision();
        bump_overlay_revision();
        wake_engine();
        true
    } else {
        false
    }
}

/// Record the main canvas host's logical viewport dimensions (including rulers) and ruler thickness.
pub fn dispatch_canvas_viewport_size(view_w: f64, view_h: f64, ruler_px: f64) {
    if !view_w.is_finite() || !view_h.is_finite() || view_w <= 0.0 || view_h <= 0.0 {
        return;
    }
    let Some(core_arc) = active_core() else {
        return;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.set_canvas_viewport(view_w, view_h, ruler_px);
}

/// Spawn a lightweight background ticker thread (native only) driving the cursor-adjacent
/// text-layer guard countdown at ~20 Hz (50ms) until it expires, is dismissed, or is superseded.
pub fn start_text_layer_guard_ticker(generation: u64) {
    #[cfg(not(target_family = "wasm"))]
    {
        let Some(core_arc) = active_core() else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("misarin-text-guard-tick".to_string())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(50));
                    if !active_core().is_some_and(|cur| Arc::ptr_eq(&cur, &core_arc)) {
                        break;
                    }
                    let (keep_running, should_wake) = {
                        let mut guard =
                            core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
                        let prev_rem = guard
                            .text_layer_guard
                            .as_ref()
                            .filter(|g| g.generation == generation)
                            .map(|g| g.remaining_ms.to_bits());
                        if let Some(prev_bits) = prev_rem {
                            let alive = guard.tick_text_layer_guard(Some(generation));
                            if !alive {
                                guard.bridge_mutated = true;
                                (false, true)
                            } else {
                                let next_bits = guard
                                    .text_layer_guard
                                    .as_ref()
                                    .map(|g| g.remaining_ms.to_bits());
                                let changed = next_bits != Some(prev_bits);
                                if changed {
                                    guard.bridge_mutated = true;
                                }
                                (true, changed)
                            }
                        } else {
                            (false, false)
                        }
                    };
                    if should_wake {
                        wake_ui();
                    }
                    if !keep_running {
                        break;
                    }
                }
            });
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = generation;
    }
}

/// Update the active primary color from HSV (`h`: 0–360, `s`: 0–1, `v`: 0–1) and wake the UI loop
/// (throttled to ~70ms with a trailing flush so 120Hz wheel dragging stays silky smooth).
pub fn dispatch_set_hsv(h: f64, s: f64, v: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, text_session_active) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.set_primary_color_hsv_bridge(h, s, v);
        (ok, guard.text_tool.session_active)
    };
    if changed {
        if text_session_active {
            bump_revision();
            bump_overlay_revision();
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let now = monotonic_ms();
            let last = LAST_HSV_WAKE_MS.load(Ordering::Relaxed);
            if now.saturating_sub(last) >= HSV_WAKE_THROTTLE_MS {
                LAST_HSV_WAKE_MS.store(now, Ordering::Relaxed);
                wake_engine();
            } else if !HSV_TRAILING_SCHEDULED.swap(true, Ordering::AcqRel) {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(HSV_WAKE_THROTTLE_MS));
                    HSV_TRAILING_SCHEDULED.store(false, Ordering::Release);
                    LAST_HSV_WAKE_MS.store(monotonic_ms(), Ordering::Relaxed);
                    wake_engine();
                });
            }
        }
        #[cfg(target_family = "wasm")]
        {
            LAST_HSV_WAKE_MS.store(monotonic_ms(), Ordering::Relaxed);
            wake_engine();
        }
        true
    } else {
        false
    }
}

/// Read raw Straight RGBA8 pixels for a reference image card (or active card when `card_id` is empty).
///
/// - Returns `Ok((w, h, rev, written))` when `out_buf` is large enough (or `Ok((0, 0, rev, 0))` if missing).
/// - Returns `Err((w, h, rev, required))` when `out_buf` is smaller than `w * h * 4`.
pub fn read_ref_rgba_into(
    card_id: &str,
    out_buf: &mut [u8],
) -> Result<(u32, u32, u64, usize), (u32, u32, u64, usize)> {
    let rev = current_ref_revision();
    let Some(core_arc) = active_core() else {
        return Ok((0, 0, rev, 0));
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.flush_pending_scene3d_interactive_render();
    let rev = current_ref_revision();
    match guard.copy_reference_card_rgba_into(card_id, out_buf) {
        Ok((w, h, written)) => Ok((w, h, rev, written)),
        Err((w, h, required)) => Err((w, h, rev, required)),
    }
}

/// Read raw Straight RGBA8 pixels for a reference image card into an owned `Vec<u8>`.
pub fn read_ref_rgba_vec(card_id: &str) -> Option<(u32, u32, u64, Vec<u8>)> {
    let core_arc = active_core()?;
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.flush_pending_scene3d_interactive_render();
    let rev = current_ref_revision();
    let (w, h, rgba) = guard.read_reference_card_rgba_vec(card_id)?;
    Some((w, h, rev, rgba))
}

/// Update a reference image card's zoom/pan from the native viewer with throttled UI wakeups.
pub fn dispatch_ref_view_update(card_id: &str, zoom: f64, pan_x: f64, pan_y: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.update_reference_card_view_bridge(card_id, zoom, pan_x, pan_y)
    };
    if changed {
        wake_engine_ref_throttled();
    }
    changed
}

/// Sample a pixel color from a reference image card at normalized `(u, v)` in `0..=1`.
/// - `commit == false`: preview-updates primary color without touching `recent_colors` (throttled UI wakeup).
/// - `commit == true`: commits primary color + writes `recent_colors` (immediate UI wakeup).
/// Returns sampled `0xFFRRGGBB` ARGB value, or `0` on failure.
pub fn dispatch_ref_eyedrop(card_id: &str, u: f64, v: f64, commit: bool) -> u32 {
    let Some(core_arc) = active_core() else {
        return 0;
    };
    let (argb, text_session_active) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let Some(sampled) = guard.sample_reference_card_argb(card_id, u, v) else {
            return 0;
        };
        if commit {
            guard.set_primary_color(sampled);
            guard.bridge_mutated = true;
        } else {
            guard.set_primary_color_preview(sampled);
        }
        (sampled, guard.text_tool.session_active)
    };
    if text_session_active {
        bump_revision();
        bump_overlay_revision();
    }
    if commit {
        wake_engine();
    } else {
        wake_engine_ref_throttled();
    }
    argb
}

/// Dispatch a multi-touch or Apple Pencil gesture directly into the active engine
/// (default focal point at viewport center `(0.0, 0.0)`).
pub fn dispatch_gesture(kind: u32, scale: f64, rotation_rad: f64, dx: f64, dy: f64) -> bool {
    dispatch_gesture_at(kind, scale, rotation_rad, dx, dy, 0.0, 0.0)
}

/// Dispatch a multi-touch, trackpad, wheel, or screen-space Hand/Rotate gesture anchored at
/// viewport-center-relative focal point `(focal_dx, focal_dy)`.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_gesture_at(
    kind: u32,
    scale: f64,
    rotation_rad: f64,
    dx: f64,
    dy: f64,
    focal_dx: f64,
    focal_dy: f64,
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let is_end_flush = kind == 0
        && (scale - 1.0).abs() < 1e-9
        && rotation_rad.abs() < 1e-9
        && dx.abs() < 1e-9
        && dy.abs() < 1e-9;
    let is_pure_pan =
        kind == 0 && !is_end_flush && (scale - 1.0).abs() < 1e-6 && rotation_rad.abs() < 1e-6;
    let (changed, viewport_changed, overlay_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let ov_before = guard.active_doc().overlay_revision;
        let ok = guard.with_selection_display_update(|core| {
            core.handle_gesture_at(kind, scale, rotation_rad, dx, dy, focal_dx, focal_dy)
        });
        guard.sync_thumbnail_refresh_if_needed();
        let vp_after = capture_viewport_fingerprint(&guard);
        let ov_after = guard.active_doc().overlay_revision;
        (ok, vp_before != vp_after, ov_before != ov_after)
    };
    if changed {
        if kind != 0 {
            bump_revision();
            if viewport_changed {
                bump_viewport_revision();
            }
            if overlay_changed {
                bump_overlay_revision();
            }
            wake_engine();
        } else if is_end_flush {
            if viewport_changed {
                bump_viewport_revision();
            }
            // Only wake UI once at gesture end if zoom or rotation changed during the gesture.
            // Pure pan never updates any UI widget so it causes zero wakeups.
            if GESTURE_UI_SYNC_NEEDED.swap(false, Ordering::AcqRel) {
                wake_engine();
            }
        } else {
            // Continuous pan / zoom / rotate: bump ONLY viewport_rev — never overlay_rev,
            // never doc.revision, and zero periodic UI wakeups while the gesture is in flight.
            bump_viewport_revision();
            if !is_pure_pan {
                GESTURE_UI_SYNC_NEEDED.store(true, Ordering::Release);
            }
        }
        true
    } else {
        false
    }
}

/// Advance continuous `SprayMode::Splatter` particle emission while holding pointer stationary.
pub fn dispatch_spray_tick(timestamp_ms: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.handle_spray_tick(timestamp_ms)
    };
    if changed {
        bump_revision();
        true
    } else {
        false
    }
}

/// Typed lightweight 120Hz overlay snapshot for direct Rust consumers (e.g. GTK 4 `canvas.gtk.rs`)
/// without JSON serialization/deserialization overhead.
#[derive(Clone, Debug, Default)]
pub struct OverlaySnapshot {
    pub revision: u64,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub active_tool: String,
    pub cursor_kind: String,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub rotation_deg: f64,
    pub pixel_grid_visible: bool,
    pub black_white_preview: bool,
    pub mirror_preview: bool,
    pub cursor_visible: bool,
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub cursor_diameter: f64,
    pub selection_polygons: Vec<Vec<[u32; 2]>>,
    pub selection_fill_alpha: f64,
    pub perspective_visible: bool,
    pub perspective_lines: Vec<(f64, f64, f64, f64, bool)>,
    pub perspective_handles: Vec<(f64, f64)>,
    pub free_transform_corners: Option<[[f64; 2]; 4]>,
    pub free_transform_handles: Vec<(f64, f64, bool)>,
    pub curve_points: Vec<(f64, f64)>,
    pub dark_canvas_bg_rgb: u32,
    pub dark_ruler_bg_rgb: u32,
}

/// Read the current overlay state directly as a typed Rust struct (used by GTK 4 `canvas.gtk.rs`).
pub fn overlay_snapshot() -> Option<OverlaySnapshot> {
    let core_arc = active_core()?;
    let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    let doc = guard.active_doc();
    let perspective_visible = doc.perspective.visible
        && doc.perspective.mode != misa_rin_creative::PerspectiveGuideMode::Off;
    let perspective_lines = if perspective_visible {
        doc.perspective
            .generate_guide_lines(doc.width as f64, doc.height as f64)
            .into_iter()
            .map(|seg| {
                (
                    seg.start.x,
                    seg.start.y,
                    seg.end.x,
                    seg.end.y,
                    seg.is_horizon,
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut perspective_handles = Vec::new();
    if perspective_visible {
        perspective_handles.push((doc.perspective.vp1.x, doc.perspective.vp1.y));
        if doc.perspective.mode != misa_rin_creative::PerspectiveGuideMode::OnePoint {
            if let Some(vp2) = doc.perspective.vp2 {
                perspective_handles.push((vp2.x, vp2.y));
            }
        }
        if doc.perspective.mode == misa_rin_creative::PerspectiveGuideMode::ThreePoint {
            if let Some(vp3) = doc.perspective.vp3 {
                perspective_handles.push((vp3.x, vp3.y));
            }
        }
    }
    let (free_transform_corners, free_transform_handles) =
        if let Some(ft) = doc.free_transform.as_ref() {
            let c = ft.state.corners();
            let corners = [
                [c[0].x, c[0].y],
                [c[1].x, c[1].y],
                [c[2].x, c[2].y],
                [c[3].x, c[3].y],
            ];
            let rot_dist = ft.state.rotation_handle_distance(doc.view_zoom);
            let handles = [
                misa_rin_creative::FreeTransformHandle::TopLeft,
                misa_rin_creative::FreeTransformHandle::Top,
                misa_rin_creative::FreeTransformHandle::TopRight,
                misa_rin_creative::FreeTransformHandle::Right,
                misa_rin_creative::FreeTransformHandle::BottomRight,
                misa_rin_creative::FreeTransformHandle::Bottom,
                misa_rin_creative::FreeTransformHandle::BottomLeft,
                misa_rin_creative::FreeTransformHandle::Left,
                misa_rin_creative::FreeTransformHandle::Rotation,
            ]
            .into_iter()
            .map(|h| {
                let pt = ft.state.handle_position(h, Some(rot_dist));
                let is_rot = matches!(h, misa_rin_creative::FreeTransformHandle::Rotation);
                (pt.x, pt.y, is_rot)
            })
            .collect();
            (Some(corners), handles)
        } else {
            (None, Vec::new())
        };
    let curve_points = doc
        .curve_pen
        .points()
        .iter()
        .map(|pt| (pt.position.x, pt.position.y))
        .collect();
    let (cursor_center, cursor_diameter, resizing) = guard.brush_cursor();

    Some(OverlaySnapshot {
        revision: current_revision(),
        canvas_width: doc.width,
        canvas_height: doc.height,
        active_tool: CoreState::active_tool_id(&guard.active_tool).to_string(),
        cursor_kind: if resizing {
            "brush"
        } else {
            CoreState::cursor_kind_id(&guard.active_tool, doc.free_transform.is_some())
        }
        .to_string(),
        zoom: doc.view_zoom,
        pan_x: doc.view_pan_x,
        pan_y: doc.view_pan_y,
        rotation_deg: doc.view_rotation_deg,
        pixel_grid_visible: doc.pixel_grid_visible,
        black_white_preview: doc.black_white_preview,
        mirror_preview: doc.mirror_preview,
        cursor_visible: guard.hover_active,
        cursor_x: cursor_center.x,
        cursor_y: cursor_center.y,
        cursor_diameter,
        selection_polygons: guard.visible_selection_polygons(),
        selection_fill_alpha: guard.active_selection_fill_alpha(),
        perspective_visible,
        perspective_lines,
        perspective_handles,
        free_transform_corners,
        free_transform_handles,
        curve_points,
        dark_canvas_bg_rgb: dark_canvas_bg_rgb(),
        dark_ruler_bg_rgb: dark_ruler_bg_rgb(),
    })
}

/// Serialize lightweight 120Hz overlay instructions as a JSON string.
pub fn overlay_json_string() -> String {
    overlay_json_with_selection(true)
}

fn overlay_json_with_selection(include_polygons: bool) -> String {
    let Some(core_arc) = active_core() else {
        return String::new();
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.presented_cursor_diameter = Some(guard.brush_cursor().1);
    if include_polygons {
        guard.build_overlay_json()
    } else {
        guard.build_overlay_json_with_polygons(&[])
    }
}

// --- Safe Rust Direct Canvas Text Editing API (GTK 4 / Android JNI / Tests) ---

fn finish_text_bridge_mutation(
    changed: bool,
    wake_ui: bool,
    pixel_changed: bool,
    overlay_changed: bool,
    viewport_changed: bool,
) -> bool {
    if viewport_changed {
        bump_viewport_revision();
    }
    if changed {
        if pixel_changed {
            bump_pixel_revision();
        }
        if overlay_changed || pixel_changed {
            bump_overlay_revision();
        }
        bump_revision();
        if wake_ui {
            wake_engine();
        }
        true
    } else {
        false
    }
}

/// Insert committed UTF-8 text into the active canvas text session.
pub fn dispatch_text_insert(text: &str) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let ok = guard.text_insert(text);
        guard.sync_thumbnail_refresh_if_needed();
        sync_text_editing_flag_value(guard.is_text_editing_active());
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            ok,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    finish_text_bridge_mutation(
        changed,
        changed,
        pixel_changed,
        overlay_changed,
        viewport_changed,
    )
}

/// Set active IME preedit (marked text) and selection within preedit (UTF-16 offsets).
pub fn dispatch_text_set_preedit(text: &str, sel_start_utf16: u32, sel_len_utf16: u32) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let ok = guard.text_set_preedit(text, sel_start_utf16, sel_len_utf16);
        sync_text_editing_flag_value(guard.is_text_editing_active());
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            ok,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    finish_text_bridge_mutation(
        changed,
        changed,
        pixel_changed,
        overlay_changed,
        viewport_changed,
    )
}

/// Clear active IME preedit text without committing it.
pub fn dispatch_text_clear_preedit() -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let ok = guard.text_clear_preedit();
        guard.sync_thumbnail_refresh_if_needed();
        sync_text_editing_flag_value(guard.is_text_editing_active());
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            ok,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    finish_text_bridge_mutation(
        changed,
        changed,
        pixel_changed,
        overlay_changed,
        viewport_changed,
    )
}

/// Dispatch a cross-platform keyboard editing / navigation / style action (`TEXT_ACTION_*`).
pub fn dispatch_text_key_action(action_code: u32, modifiers: u32) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, wake_ui, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let (ok, should_wake) = guard.text_key_action(action_code, modifiers);
        guard.sync_thumbnail_refresh_if_needed();
        sync_text_editing_flag_value(guard.is_text_editing_active());
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            ok,
            should_wake,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    finish_text_bridge_mutation(
        changed,
        wake_ui,
        pixel_changed,
        overlay_changed,
        viewport_changed,
    )
}

/// Dispatch a multi-click selection event (1=caret, 2=word, 3=line/column, 4+=all).
pub fn dispatch_text_pointer_click(
    canvas_x: f64,
    canvas_y: f64,
    click_count: u32,
    modifiers: u32,
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, wake_ui, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let (ok, should_wake) =
            guard.text_pointer_click(canvas_x, canvas_y, click_count, modifiers);
        guard.sync_thumbnail_refresh_if_needed();
        sync_text_editing_flag_value(guard.is_text_editing_active());
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            ok,
            should_wake,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    finish_text_bridge_mutation(
        changed,
        wake_ui,
        pixel_changed,
        overlay_changed,
        viewport_changed,
    )
}

/// Copy (or cut when `cut == true`) the active text selection.
pub fn dispatch_text_copy_selection(cut: bool) -> Option<String> {
    let core_arc = active_core()?;
    let (selected, wake_ui, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let (sel, mutated) = guard.text_copy_selection(cut);
        guard.sync_thumbnail_refresh_if_needed();
        sync_text_editing_flag_value(guard.is_text_editing_active());
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            sel,
            mutated,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    if wake_ui {
        finish_text_bridge_mutation(true, true, pixel_changed, overlay_changed, viewport_changed);
    }
    selected
}

/// Read the active display text content (including IME preedit) as UTF-8.
pub fn text_content_utf8() -> Option<String> {
    let core_arc = active_core()?;
    let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.text_get_display_content()
}

/// Set active text selection using UTF-16 code-unit `(loc, len)` offsets.
pub fn dispatch_text_set_selection_utf16(loc: u32, len: u32) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let (changed, pixel_changed, overlay_changed, viewport_changed) = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let vp_before = capture_viewport_fingerprint(&guard);
        let pix_before = guard.active_doc().pixel_revision;
        let ov_before = guard.active_doc().overlay_revision;
        let ok = guard.text_set_selection_utf16(loc, len);
        let vp_after = capture_viewport_fingerprint(&guard);
        let pix_after = guard.active_doc().pixel_revision;
        let ov_after = guard.active_doc().overlay_revision;
        (
            ok,
            pix_before != pix_after,
            ov_before != ov_after,
            vp_before != vp_after,
        )
    };
    finish_text_bridge_mutation(
        changed,
        false,
        pixel_changed,
        overlay_changed,
        viewport_changed,
    )
}

/// Read IME caret segment (canvas coordinates) and UTF-16 selected/marked ranges.
pub fn text_ime_state() -> Option<(f32, f32, f32, f32, u32, u32, u32, u32)> {
    let core_arc = active_core()?;
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.text_get_ime_state()
}

// =============================================================================
// C ABI Exports (macOS/iOS SwiftUI, Windows WinUI 3 / XAML Islands)
// =============================================================================

/// Read the active canvas dimensions in pixels.
/// Returns `1` on success, `0` when no active engine is registered.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_canvas_dimensions(out_w: *mut u32, out_h: *mut u32) -> i32 {
    let Some((w, h)) = canvas_dimensions() else {
        return 0;
    };
    if !out_w.is_null() {
        // SAFETY: caller provides a valid writable pointer.
        unsafe {
            *out_w = w;
        }
    }
    if !out_h.is_null() {
        // SAFETY: caller provides a valid writable pointer.
        unsafe {
            *out_h = h;
        }
    }
    1
}

/// Pull the latest composited RGBA8 frame (with all 27 blend modes, clipping masks,
/// live filter preview, B&W proof, and horizontal mirror preview) directly into `out_buf`
/// with zero intermediate pixel buffer allocation.
///
/// If `out_buf` is null or `buf_len` is smaller than `width * height * 4`, writes
/// `out_w`/`out_h`/`out_rev` and returns the required byte length as negative (`-(required as i32)`),
/// or `0` if unavailable. On success, copies pixels into `out_buf` and returns bytes written (`> 0`).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_render_composite_rgba(
    out_buf: *mut u8,
    buf_len: usize,
    out_w: *mut u32,
    out_h: *mut u32,
    out_rev: *mut u64,
) -> i32 {
    let Some(core_arc) = active_core() else {
        return 0;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.flush_pending_scene3d_interactive_render();
    let rev = current_revision();
    let doc = guard.active_doc_mut();
    let w = doc.width;
    let h = doc.height;
    let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);

    if !out_w.is_null() {
        // SAFETY: caller provides a valid writable pointer.
        unsafe {
            *out_w = w;
        }
    }
    if !out_h.is_null() {
        // SAFETY: caller provides a valid writable pointer.
        unsafe {
            *out_h = h;
        }
    }
    if !out_rev.is_null() {
        // SAFETY: caller provides a valid writable pointer.
        unsafe {
            *out_rev = rev;
        }
    }

    if out_buf.is_null() || buf_len < required {
        return -(required.min(i32::MAX as usize) as i32);
    }

    // SAFETY: `out_buf` is non-null and holds at least `buf_len >= required` writable bytes.
    let out_slice = unsafe { std::slice::from_raw_parts_mut(out_buf, required) };
    let written = guard.write_canvas_rgba(out_slice);
    written.min(i32::MAX as usize) as i32
}

/// Dispatch a native pointer / stylus / touch event directly into the painting engine.
///
/// - `kind`: 0=Down, 1=Move, 2=Up, 3=Cancel, 4=Hover
/// - `device_type`: 0=Mouse, 1=Stylus, 2=Touch, 3=StylusEraser
/// - `modifiers`: bitmask (1=Shift, 2=Alt, 4=Ctrl, 8=Meta, 16=Space)
/// Returns `1` if the canvas or engine state changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_pointer_event(
    kind: u32,
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    device_type: u32,
    modifiers: u32,
    timestamp_ms: f64,
) -> i32 {
    if dispatch_pointer_event(
        kind,
        x,
        y,
        pressure,
        tilt_x,
        tilt_y,
        device_type,
        modifiers,
        timestamp_ms,
    ) {
        1
    } else {
        0
    }
}

/// Extended C ABI pointer event dispatcher including stylus barrel rotation (`barrel_rotation_deg`).
/// Returns `1` if the canvas or engine state changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_pointer_event_ext(
    kind: u32,
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
    device_type: u32,
    modifiers: u32,
    timestamp_ms: f64,
) -> i32 {
    if dispatch_pointer_event_ext(
        kind,
        x,
        y,
        pressure,
        tilt_x,
        tilt_y,
        barrel_rotation_deg,
        device_type,
        modifiers,
        timestamp_ms,
    ) {
        1
    } else {
        0
    }
}

/// Full Apple Pencil C ABI pointer event dispatcher including hover height (`hover_z`),
/// altitude/azimuth angles (`altitude_deg`, `azimuth_deg`), and barrel rotation (`barrel_rotation_deg`).
/// Returns `1` if the canvas or engine state changed, `0` otherwise.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn misarin_bridge_pointer_event_pencil(
    kind: u32,
    x: f64,
    y: f64,
    pressure: f64,
    tilt_x: f64,
    tilt_y: f64,
    barrel_rotation_deg: f64,
    hover_z: f64,
    altitude_deg: f64,
    azimuth_deg: f64,
    device_type: u32,
    modifiers: u32,
    timestamp_ms: f64,
) -> i32 {
    if dispatch_pointer_event_pencil(
        kind,
        x,
        y,
        pressure,
        tilt_x,
        tilt_y,
        barrel_rotation_deg,
        hover_z,
        altitude_deg,
        azimuth_deg,
        device_type,
        modifiers,
        timestamp_ms,
    ) {
        1
    } else {
        0
    }
}

/// Apple Pencil Double-Tap & Pro Squeeze C ABI interaction dispatcher with optional hover pose.
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn misarin_bridge_pencil_interaction(
    interaction_kind: u32,
    phase: u32,
    preferred_action: u32,
    has_hover_pose: u32,
    x: f64,
    y: f64,
    hover_z: f64,
    altitude_deg: f64,
    azimuth_deg: f64,
    barrel_rotation_deg: f64,
) -> i32 {
    if dispatch_pencil_interaction(
        interaction_kind,
        phase,
        preferred_action,
        has_hover_pose != 0,
        x,
        y,
        hover_z,
        altitude_deg,
        azimuth_deg,
        barrel_rotation_deg,
    ) {
        1
    } else {
        0
    }
}

/// C ABI bridge for native interactive `curve_editor` views: updates a brush dynamics curve
/// channel on `brush_editor_draft`, refreshes live preview, and wakes the UI engine.
/// Returns `1` on success, `0` on invalid UTF-8 / unknown channel / uninitialized core.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_set_brush_curve(
    channel_ptr: *const u8,
    channel_len: usize,
    curve_ptr: *const u8,
    curve_len: usize,
) -> i32 {
    if channel_ptr.is_null() || channel_len == 0 {
        return 0;
    }
    let ch_bytes = unsafe { std::slice::from_raw_parts(channel_ptr, channel_len) };
    let Ok(channel) = std::str::from_utf8(ch_bytes) else {
        return 0;
    };
    let curve = if curve_ptr.is_null() || curve_len == 0 {
        ""
    } else {
        let cv_bytes = unsafe { std::slice::from_raw_parts(curve_ptr, curve_len) };
        match std::str::from_utf8(cv_bytes) {
            Ok(s) => s,
            Err(_) => return 0,
        }
    };
    set_brush_curve(channel, curve)
}

/// Dispatch a multi-touch or Apple Pencil gesture directly into the engine.
///
/// - `kind`: 0=Pinch/Pan/Rotate, 1=TwoFingerTapUndo, 2=TwoFingerFlickReset,
///   3=ApplePencilDoubleTap, 4=ThreeFingerTapRedo
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_gesture(
    kind: u32,
    scale: f64,
    rotation_rad: f64,
    dx: f64,
    dy: f64,
) -> i32 {
    if dispatch_gesture(kind, scale, rotation_rad, dx, dy) {
        1
    } else {
        0
    }
}

/// Dispatch a multi-touch, trackpad, wheel, or screen-space Hand/Rotate gesture anchored at
/// viewport-center-relative focal point `(focal_dx, focal_dy)`.
///
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_gesture_at(
    kind: u32,
    scale: f64,
    rotation_rad: f64,
    dx: f64,
    dy: f64,
    focal_dx: f64,
    focal_dy: f64,
) -> i32 {
    if dispatch_gesture_at(kind, scale, rotation_rad, dx, dy, focal_dx, focal_dy) {
        1
    } else {
        0
    }
}

/// Advance continuous `SprayMode::Splatter` particle emission while holding pointer stationary.
/// Returns `1` if new spray particles were drawn, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_spray_tick(timestamp_ms: f64) -> i32 {
    if dispatch_spray_tick(timestamp_ms) {
        1
    } else {
        0
    }
}

/// Fit the active canvas centered into `(view_w, view_h)` on first open or canvas size change.
/// Returns `1` if `view_zoom` was updated, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_fit_view(view_w: f64, view_h: f64) -> i32 {
    if dispatch_fit_view(view_w, view_h) {
        1
    } else {
        0
    }
}

/// Record the main canvas host's logical viewport size (including rulers) and ruler thickness.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_set_canvas_viewport(view_w: f64, view_h: f64, ruler_px: f64) {
    dispatch_canvas_viewport_size(view_w, view_h, ruler_px);
}

/// Update the active primary color from HSV (`h`: 0–360, `s`: 0–1, `v`: 0–1) at 120Hz
/// from the native color wheel and wake the Bern UI loop.
/// Returns `1` if the color or hue changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_set_hsv(h: f64, s: f64, v: f64) -> i32 {
    if dispatch_set_hsv(h, s, v) { 1 } else { 0 }
}

/// Serialize lightweight 120Hz overlay instructions (marching ants polygons, 1/2/3-point
/// perspective lines & VP handles, free-transform 10 handles, curve pen points, brush cursor,
/// pixel grid) as UTF-8 JSON into `out_buf`.
///
/// Returns bytes written on success, negative required length if `out_buf` is too small or null,
/// or `0` if no active engine is registered.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_overlay_json(out_buf: *mut u8, buf_len: usize) -> i32 {
    write_overlay_json(overlay_json_string(), out_buf, buf_len)
}

/// Same wire format with empty `selection_polygons` for clients that cache the
/// selection separately via `misarin_bridge_selection_geometry`.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_overlay_metadata_json(out_buf: *mut u8, buf_len: usize) -> i32 {
    write_overlay_json(overlay_json_with_selection(false), out_buf, buf_len)
}

fn write_overlay_json(json: String, out_buf: *mut u8, buf_len: usize) -> i32 {
    if json.is_empty() {
        return 0;
    }
    let json_bytes = json.as_bytes();
    let required = json_bytes.len();
    if out_buf.is_null() || buf_len < required {
        return -(required.min(i32::MAX as usize) as i32);
    }
    // SAFETY: `out_buf` is non-null with at least `required` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(json_bytes.as_ptr(), out_buf, required);
    }
    required.min(i32::MAX as usize) as i32
}

/// Atomic monotonically increasing revision number for zero-overhead dirty-frame checks
/// from `CADisplayLink` / `SwapChain` / `Choreographer` / `GtkGLArea`.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_revision() -> u64 {
    current_revision()
}

/// Atomic monotonically increasing pixel-only revision number (does NOT advance on
/// viewport pan/zoom/rotate/hover).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_pixel_revision() -> u64 {
    poll_pixel_revision()
}

/// Atomic monotonically increasing overlay-state revision number (does NOT advance on
/// pure brush strokes, hover, or local pan/zoom gestures).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_overlay_revision() -> u64 {
    current_overlay_revision()
}

/// Atomic monotonically increasing viewport-state revision number (advances on pan/zoom/rotate,
/// canvas resize/tab switch, display flag toggles, and active-overlay/spray state transitions).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport_revision() -> u64 {
    current_viewport_revision()
}

/// Zero-copy read of the authoritative viewport transform, canvas dimensions, display flags,
/// and monotonic revision counters into `out_vp`.
/// Returns `1` on success, `0` when `out_vp` is null or no engine is registered.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_read_viewport(out_vp: *mut MisarinBridgeViewport) -> i32 {
    if out_vp.is_null() {
        return 0;
    }
    let Some(vp) = read_viewport() else {
        return 0;
    };
    // SAFETY: caller provides a valid writable pointer to `MisarinBridgeViewport`.
    unsafe {
        *out_vp = vp;
    }
    1
}

/// Feed the platform display clock without requiring a canvas paint.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_frame_tick(timestamp_ms: f64) -> u32 {
    frame_tick(timestamp_ms)
}

/// Clear the active frame-clock baseline when the host surface is hidden,
/// suspended, minimized, unmapped, or switching monitors.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_reset_frame_clock() {
    reset_frame_clock();
}

/// Report the active platform label and native presentation backend from Swift/C++ canvas surfaces.
///
/// # Safety
/// If `platform_len > 0`, `platform_ptr` must be valid for `platform_len` bytes.
/// If `backend_len > 0`, `backend_ptr` must be valid for `backend_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn misarin_bridge_set_render_backend(
    platform_ptr: *const u8,
    platform_len: usize,
    backend_ptr: *const u8,
    backend_len: usize,
) {
    let platform = if !platform_ptr.is_null() && platform_len > 0 {
        let bytes = unsafe { std::slice::from_raw_parts(platform_ptr, platform_len) };
        String::from_utf8_lossy(bytes)
    } else {
        std::borrow::Cow::Borrowed("")
    };
    let backend = if !backend_ptr.is_null() && backend_len > 0 {
        let bytes = unsafe { std::slice::from_raw_parts(backend_ptr, backend_len) };
        String::from_utf8_lossy(bytes)
    } else {
        std::borrow::Cow::Borrowed("")
    };
    set_render_backend_info(platform.as_ref(), backend.as_ref());
}

/// Compatibility entry point for hosts supplying precomputed samples.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_report_perf(fps_x10: u32, frame_time_us: u32) {
    report_perf(fps_x10, frame_time_us);
}

/// Lock-free active pure-neutral darkroom canvas surround color (`0x00RRGGBB`, e.g. `0x282828` for Scheme B).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_dark_canvas_bg_rgb() -> u32 {
    dark_canvas_bg_rgb()
}

/// Lock-free active pure-neutral darkroom 18px ruler strip color (`0x00RRGGBB`, e.g. `0x323232` for Scheme B).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_dark_ruler_bg_rgb() -> u32 {
    dark_ruler_bg_rgb()
}

/// Lock-free live brush cursor diameter in canvas pixels during an active freehand stroke.
/// Returns `0.0` when idle or when pressure-following cursor is disabled so renderers fall back
/// to the static `overlay.cursor.diameter`.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_live_brush_cursor_diameter() -> f32 {
    live_brush_cursor_diameter()
}

/// Mark the active document's presenter dirty state as requiring a full-canvas upload
/// (e.g., after Direct3D device loss or when a new canvas surface mounts).
/// Returns `1` on success, `0` when no engine is registered.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_invalidate_present() -> i32 {
    let Some(core_arc) = active_core() else {
        return 0;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    let doc = guard.active_doc_mut();
    doc.present_full_dirty = true;
    doc.present_dirty_rect = Some((0, 0, doc.width, doc.height));
    1
}

/// Pull either the accumulated localized dirty rectangle or the full canvas as tightly packed
/// Premultiplied BGRA8 (`stride = rw * 4`) directly into `out_buf`.
///
/// Return value:
/// - `1`: localized dirty rectangle `[out_x..out_x+out_rw) × [out_y..out_y+out_rh)` written
/// - `2`: full canvas `(0, 0, out_w, out_h)` written
/// - `0`: no pending pixel change (or no active engine)
/// - `< 0`: `-(required_bytes as i32)` when `out_buf` is null or smaller than `rw * rh * 4`
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn misarin_bridge_pull_dirty_bgra_premul(
    out_buf: *mut u8,
    buf_len: usize,
    out_w: *mut u32,
    out_h: *mut u32,
    out_x: *mut u32,
    out_y: *mut u32,
    out_rw: *mut u32,
    out_rh: *mut u32,
    out_pixel_rev: *mut u64,
) -> i32 {
    let Some(core_arc) = active_core() else {
        return 0;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    // 在读取 pixel_rev 与脏区前先合并消费挂起的 3D 交互渲染，保证每帧 VSync 仅光栅化最新视角 1 次。
    guard.flush_pending_scene3d_interactive_render();
    let pixel_rev = current_pixel_revision();
    let out_slice = if out_buf.is_null() || buf_len == 0 {
        None
    } else {
        // SAFETY: caller provides a valid writable buffer of `buf_len` bytes.
        Some(unsafe { std::slice::from_raw_parts_mut(out_buf, buf_len) })
    };
    let (status, w, h, x, y, rw, rh) = guard.write_canvas_dirty_bgra(out_slice, false);
    if !out_w.is_null() {
        unsafe {
            *out_w = w;
        }
    }
    if !out_h.is_null() {
        unsafe {
            *out_h = h;
        }
    }
    if !out_x.is_null() {
        unsafe {
            *out_x = x;
        }
    }
    if !out_y.is_null() {
        unsafe {
            *out_y = y;
        }
    }
    if !out_rw.is_null() {
        unsafe {
            *out_rw = rw;
        }
    }
    if !out_rh.is_null() {
        unsafe {
            *out_rh = rh;
        }
    }
    if !out_pixel_rev.is_null() {
        unsafe {
            *out_pixel_rev = pixel_rev;
        }
    }
    status
}

// --- Direct Canvas Text Editing C ABI Exports ---

/// Lock-free check whether an interactive canvas text editing session is currently active.
/// Returns `1` when active, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_is_editing() -> i32 {
    if text_is_editing() { 1 } else { 0 }
}

/// Lock-free check whether a 3D layer camera drag session is currently active.
/// Returns `1` when active, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_is_scene3d_camera_dragging() -> i32 {
    if is_scene3d_camera_dragging() { 1 } else { 0 }
}

/// Lock-free check whether a freehand paint / selection-pen stroke is currently active.
/// Returns `1` when active, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_is_freehand_stroke_active() -> i32 {
    if is_freehand_stroke_active() { 1 } else { 0 }
}

/// Insert committed UTF-8 text into the active canvas text editing session.
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_insert(utf8_ptr: *const u8, utf8_len: usize) -> i32 {
    let text = if utf8_ptr.is_null() || utf8_len == 0 {
        ""
    } else {
        // SAFETY: caller provides a valid readable buffer of `utf8_len` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(utf8_ptr, utf8_len) };
        match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return 0,
        }
    };
    if dispatch_text_insert(text) { 1 } else { 0 }
}

/// Update active IME preedit (marked text) and selection within preedit (in UTF-16 code units).
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_set_preedit(
    utf8_ptr: *const u8,
    utf8_len: usize,
    sel_start_utf16: u32,
    sel_len_utf16: u32,
) -> i32 {
    let text = if utf8_ptr.is_null() || utf8_len == 0 {
        ""
    } else {
        // SAFETY: caller provides a valid readable buffer of `utf8_len` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(utf8_ptr, utf8_len) };
        match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return 0,
        }
    };
    if dispatch_text_set_preedit(text, sel_start_utf16, sel_len_utf16) {
        1
    } else {
        0
    }
}

/// Clear active IME preedit text without committing it.
/// Returns `1` if preedit was cleared, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_clear_preedit() -> i32 {
    if dispatch_text_clear_preedit() { 1 } else { 0 }
}

/// Dispatch a cross-platform keyboard editing / navigation / style action (`TEXT_ACTION_*`).
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_key_action(action_code: u32, modifiers: u32) -> i32 {
    if dispatch_text_key_action(action_code, modifiers) {
        1
    } else {
        0
    }
}

/// Dispatch a canvas multi-click selection event (1=caret, 2=word, 3=line/column, 4+=select all).
/// Returns `1` if handled/changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_pointer_click(
    canvas_x: f64,
    canvas_y: f64,
    click_count: u32,
    modifiers: u32,
) -> i32 {
    if dispatch_text_pointer_click(canvas_x, canvas_y, click_count, modifiers) {
        1
    } else {
        0
    }
}

/// Copy (or cut when `cut != 0`) the active text selection into `out_buf`.
///
/// Buffer protocol (matching `misarin_bridge_overlay_json`):
/// - Returns `0` when no selection exists or no text session is active.
/// - Returns `-(required as i32)` when `out_buf` is null or `buf_len < required` (without cutting!).
/// - Returns bytes written (`> 0`) on success (performing cut when `cut != 0`).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_copy_selection(
    out_buf: *mut u8,
    buf_len: usize,
    cut: i32,
) -> i32 {
    let Some(preview) = dispatch_text_copy_selection(false) else {
        return 0;
    };
    let required = preview.len();
    if required == 0 {
        return 0;
    }
    if out_buf.is_null() || buf_len < required {
        return -(required.min(i32::MAX as usize) as i32);
    }
    let final_text = if cut != 0 {
        match dispatch_text_copy_selection(true) {
            Some(s) => s,
            None => return 0,
        }
    } else {
        preview
    };
    let bytes = final_text.as_bytes();
    let written = bytes.len();
    if buf_len < written {
        return -(written.min(i32::MAX as usize) as i32);
    }
    // SAFETY: `out_buf` is non-null with at least `written` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, written);
    }
    written.min(i32::MAX as usize) as i32
}

/// Read the active display text content (including IME preedit) as UTF-8 into `out_buf`.
///
/// Buffer protocol:
/// - Returns `0` when no session is active or display text is empty.
/// - Returns `-(required as i32)` when `out_buf` is null or `buf_len < required`.
/// - Returns bytes written (`> 0`) on success.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_get_content_utf8(out_buf: *mut u8, buf_len: usize) -> i32 {
    let Some(text) = text_content_utf8() else {
        return 0;
    };
    let bytes = text.as_bytes();
    let required = bytes.len();
    if required == 0 {
        return 0;
    }
    if out_buf.is_null() || buf_len < required {
        return -(required.min(i32::MAX as usize) as i32);
    }
    // SAFETY: `out_buf` is non-null with at least `required` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, required);
    }
    required.min(i32::MAX as usize) as i32
}

/// Set active text selection using UTF-16 code-unit `(loc, len)` offsets.
/// Returns `1` on success, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_text_set_selection_utf16(loc: u32, len: u32) -> i32 {
    if dispatch_text_set_selection_utf16(loc, len) {
        1
    } else {
        0
    }
}

/// Query IME caret segment in canvas space and UTF-16 selected/marked ranges.
/// Returns `1` and writes all non-null output pointers when a text session is active, or `0` otherwise.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn misarin_bridge_text_get_ime_state(
    out_x0: *mut f32,
    out_y0: *mut f32,
    out_x1: *mut f32,
    out_y1: *mut f32,
    out_sel_loc: *mut u32,
    out_sel_len: *mut u32,
    out_marked_loc: *mut u32,
    out_marked_len: *mut u32,
) -> i32 {
    let Some((x0, y0, x1, y1, sel_loc, sel_len, marked_loc, marked_len)) = text_ime_state() else {
        return 0;
    };
    if !out_x0.is_null() {
        unsafe {
            *out_x0 = x0;
        }
    }
    if !out_y0.is_null() {
        unsafe {
            *out_y0 = y0;
        }
    }
    if !out_x1.is_null() {
        unsafe {
            *out_x1 = x1;
        }
    }
    if !out_y1.is_null() {
        unsafe {
            *out_y1 = y1;
        }
    }
    if !out_sel_loc.is_null() {
        unsafe {
            *out_sel_loc = sel_loc;
        }
    }
    if !out_sel_len.is_null() {
        unsafe {
            *out_sel_len = sel_len;
        }
    }
    if !out_marked_loc.is_null() {
        unsafe {
            *out_marked_loc = marked_loc;
        }
    }
    if !out_marked_len.is_null() {
        unsafe {
            *out_marked_len = marked_len;
        }
    }
    1
}

// --- Reference Image Viewer C ABI Exports ---

/// Atomic monotonically increasing reference-image revision counter.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_ref_revision() -> u64 {
    current_ref_revision()
}

/// Copy raw Straight RGBA8 pixels for the requested reference card (or the active card when
/// `card_id_ptr` is null or `card_id_len == 0`) into `out_buf`.
///
/// Returns bytes written on success, negative required length if `out_buf` is null or too small,
/// or `0` if no active engine or card exists.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn misarin_bridge_ref_rgba(
    card_id_ptr: *const u8,
    card_id_len: usize,
    out_buf: *mut u8,
    buf_len: usize,
    out_w: *mut u32,
    out_h: *mut u32,
    out_rev: *mut u64,
) -> i32 {
    let card_id = if card_id_ptr.is_null() || card_id_len == 0 {
        ""
    } else {
        // SAFETY: caller provides a valid readable buffer of `card_id_len` UTF-8 bytes.
        let bytes = unsafe { std::slice::from_raw_parts(card_id_ptr, card_id_len) };
        match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return 0,
        }
    };

    let Some(core_arc) = active_core() else {
        return 0;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.flush_pending_scene3d_interactive_render();
    let rev = current_ref_revision();
    if out_buf.is_null() {
        let Some((w, h)) = guard.resolve_reference_card_dims(card_id) else {
            return 0;
        };
        let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if required == 0 {
            return 0;
        }
        if !out_w.is_null() {
            unsafe {
                *out_w = w;
            }
        }
        if !out_h.is_null() {
            unsafe {
                *out_h = h;
            }
        }
        if !out_rev.is_null() {
            unsafe {
                *out_rev = rev;
            }
        }
        return -(required.min(i32::MAX as usize) as i32);
    }

    // SAFETY: `out_buf` is non-null with `buf_len` writable bytes.
    let out_slice = unsafe { std::slice::from_raw_parts_mut(out_buf, buf_len) };
    match guard.copy_reference_card_rgba_into(card_id, out_slice) {
        Ok((w, h, written)) => {
            if written == 0 {
                return 0;
            }
            if !out_w.is_null() {
                unsafe {
                    *out_w = w;
                }
            }
            if !out_h.is_null() {
                unsafe {
                    *out_h = h;
                }
            }
            if !out_rev.is_null() {
                unsafe {
                    *out_rev = rev;
                }
            }
            written.min(i32::MAX as usize) as i32
        }
        Err((w, h, required)) => {
            if !out_w.is_null() {
                unsafe {
                    *out_w = w;
                }
            }
            if !out_h.is_null() {
                unsafe {
                    *out_h = h;
                }
            }
            if !out_rev.is_null() {
                unsafe {
                    *out_rev = rev;
                }
            }
            -(required.min(i32::MAX as usize) as i32)
        }
    }
}

/// Update a reference image card's viewport transform (`zoom`, `pan_x`, `pan_y`) from a native viewer.
/// Returns `1` if updated, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_ref_view_update(
    card_id_ptr: *const u8,
    card_id_len: usize,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
) -> i32 {
    let card_id = if card_id_ptr.is_null() || card_id_len == 0 {
        ""
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(card_id_ptr, card_id_len) };
        match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return 0,
        }
    };
    if dispatch_ref_view_update(card_id, zoom, pan_x, pan_y) {
        1
    } else {
        0
    }
}

/// Sample a reference image card pixel at normalized `(u, v)` in `0..=1`.
/// - `commit == 0`: preview-updates primary color without touching `recent_colors`.
/// - `commit != 0`: commits primary color and pushes into `recent_colors`.
/// Returns sampled `0xFFRRGGBB` ARGB color, or `0` on failure.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_ref_eyedrop(
    card_id_ptr: *const u8,
    card_id_len: usize,
    u: f64,
    v: f64,
    commit: i32,
) -> u32 {
    let card_id = if card_id_ptr.is_null() || card_id_len == 0 {
        ""
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(card_id_ptr, card_id_len) };
        match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return 0,
        }
    };
    dispatch_ref_eyedrop(card_id, u, v, commit != 0)
}

// =============================================================================
// Zero-Copy 3D Viewport Frame Store & Floating Card Drag Bridge
// =============================================================================

/// Thread-safe rendered 3D viewport frame (Straight RGBA8 + Premultiplied BGRA8).
#[derive(Clone)]
pub struct Viewport3dFrame {
    pub width: u32,
    pub height: u32,
    pub revision: u64,
    pub rgba: Arc<Vec<u8>>,
    pub bgra_premul: Arc<Vec<u8>>,
}

static VIEWPORT3D_FRAMES: OnceLock<RwLock<HashMap<String, Viewport3dFrame>>> = OnceLock::new();
static NEXT_VIEWPORT3D_REV: AtomicU64 = AtomicU64::new(1);

fn viewport3d_store() -> &'static RwLock<HashMap<String, Viewport3dFrame>> {
    VIEWPORT3D_FRAMES.get_or_init(|| RwLock::new(HashMap::new()))
}

#[inline]
fn rgba_to_bgra_premul(rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; rgba.len()];
    for (src, dst) in rgba.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let a = src[3];
        if a == 255 {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        } else if a != 0 {
            let au = a as u32;
            let tb = src[2] as u32 * au + 128;
            let tg = src[1] as u32 * au + 128;
            let tr = src[0] as u32 * au + 128;
            dst[0] = ((tb + (tb >> 8)) >> 8) as u8;
            dst[1] = ((tg + (tg >> 8)) >> 8) as u8;
            dst[2] = ((tr + (tr >> 8)) >> 8) as u8;
            dst[3] = a;
        }
    }
    out
}

/// Publish a newly rendered Straight RGBA8 3D viewport frame into the zero-copy frame store.
/// Returns the monotonically increasing revision for `viewport_id`.
pub fn publish_viewport3d_rgba(viewport_id: &str, width: u32, height: u32, rgba: Vec<u8>) -> u64 {
    let key = viewport_id.trim();
    if key.is_empty()
        || width == 0
        || height == 0
        || rgba.len()
            != (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4)
    {
        return 0;
    }
    let bgra = rgba_to_bgra_premul(&rgba);
    let rev = NEXT_VIEWPORT3D_REV.fetch_add(1, Ordering::AcqRel);
    let frame = Viewport3dFrame {
        width,
        height,
        revision: rev,
        rgba: Arc::new(rgba),
        bgra_premul: Arc::new(bgra),
    };
    viewport3d_store()
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(key.to_string(), frame);
    rev
}

/// Remove a closed 3D viewport from the zero-copy frame store.
pub fn remove_viewport3d(viewport_id: &str) {
    let key = viewport_id.trim();
    if key.is_empty() {
        return;
    }
    viewport3d_store()
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(key);
}

/// Read the latest revision of a 3D viewport (`0` if not yet published).
pub fn viewport3d_revision(viewport_id: &str) -> u64 {
    let key = viewport_id.trim();
    if key.is_empty() {
        return 0;
    }
    viewport3d_store()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(key)
        .map(|f| f.revision)
        .unwrap_or(0)
}

/// Clone the zero-copy `Arc` handles of the latest 3D viewport frame (ideal for GTK 4 / Rust callers).
pub fn read_viewport3d_frame(viewport_id: &str) -> Option<Viewport3dFrame> {
    let key = viewport_id.trim();
    if key.is_empty() {
        return None;
    }
    viewport3d_store()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(key)
        .cloned()
}

/// Copy Straight RGBA8 pixels of `viewport_id` into `out_buf`.
/// - Returns `Ok((w, h, rev, written))` on success (or `Ok((0, 0, 0, 0))` if not found).
/// - Returns `Err((w, h, rev, required))` if `out_buf.len() < required`.
pub fn copy_viewport3d_rgba(
    viewport_id: &str,
    out_buf: &mut [u8],
) -> Result<(u32, u32, u64, usize), (u32, u32, u64, usize)> {
    let Some(frame) = read_viewport3d_frame(viewport_id) else {
        return Ok((0, 0, 0, 0));
    };
    let required = frame.rgba.len();
    if out_buf.len() < required {
        return Err((frame.width, frame.height, frame.revision, required));
    }
    out_buf[..required].copy_from_slice(&frame.rgba);
    Ok((frame.width, frame.height, frame.revision, required))
}

/// Copy Premultiplied BGRA8 pixels of `viewport_id` into `out_buf`.
pub fn copy_viewport3d_bgra_premul(
    viewport_id: &str,
    out_buf: &mut [u8],
) -> Result<(u32, u32, u64, usize), (u32, u32, u64, usize)> {
    let Some(frame) = read_viewport3d_frame(viewport_id) else {
        return Ok((0, 0, 0, 0));
    };
    let required = frame.bgra_premul.len();
    if out_buf.len() < required {
        return Err((frame.width, frame.height, frame.revision, required));
    }
    out_buf[..required].copy_from_slice(&frame.bgra_premul);
    Ok((frame.width, frame.height, frame.revision, required))
}

/// Dispatch an interactive 3D viewport orbit gesture (`dyaw_deg`, `dpitch_deg`) without blocking.
/// Runs entirely on the zero-copy 3D worker -> `VIEWPORT3D_FRAMES` path without waking the full UI tree.
pub fn dispatch_viewport3d_orbit(viewport_id: &str, dyaw_deg: f64, dpitch_deg: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.host3d_viewport_orbit(viewport_id, dyaw_deg, dpitch_deg)
}

/// Dispatch an interactive 3D viewport camera pan gesture (`dx_norm`, `dy_norm` in viewport fractions)
/// without blocking or waking the full UI tree.
pub fn dispatch_viewport3d_pan(viewport_id: &str, dx_norm: f64, dy_norm: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.host3d_viewport_pan(viewport_id, dx_norm, dy_norm)
}

/// Dispatch an interactive 3D viewport camera in-plane roll gesture (`droll_deg`, clockwise positive)
/// without blocking. Wakes the UI throttled so angle readouts stay synchronized.
pub fn dispatch_viewport3d_roll(viewport_id: &str, droll_deg: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.host3d_viewport_roll(viewport_id, droll_deg);
        if ok {
            guard.bridge_mutated = true;
        }
        ok
    };
    if changed {
        wake_engine_ref_throttled();
    }
    changed
}

/// Dispatch an interactive 3D viewport zoom gesture (multiplicative `factor`) without blocking.
pub fn dispatch_viewport3d_zoom(viewport_id: &str, factor: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.host3d_viewport_zoom(viewport_id, factor);
        if ok {
            guard.bridge_mutated = true;
        }
        ok
    };
    if changed {
        wake_engine_ref_throttled();
    }
    changed
}

/// Dispatch a 3D viewport camera reset (e.g., double-click) without blocking.
pub fn dispatch_viewport3d_reset(viewport_id: &str) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.host3d_viewport_reset(viewport_id);
        if ok {
            guard.bridge_mutated = true;
        }
        ok
    };
    if changed {
        wake_engine();
    }
    changed
}

/// Notify the 3D viewport renderer of its native surface pixel dimensions `(width, height)`.
pub fn dispatch_viewport3d_resize(viewport_id: &str, width: u32, height: u32) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.host3d_viewport_resize(viewport_id, width, height)
}

/// Dispatch a normalized 3D viewport pointer picking/drag event (`u`, `v` in `0.0..=1.0`,
/// `phase`: `0=Down, 1=Move, 2=Up, 3=Cancel`).
/// Returns `true` when the viewport tool consumed the event (e.g., cloth pull or joint gizmo);
/// returns `false` when unhandled so native viewports naturally fall back to orbit rotation.
pub fn dispatch_viewport3d_pointer(
    viewport_id: &str,
    phase: u32,
    u: f64,
    v: f64,
    button: u32,
    modifiers: u32,
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let consumed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.host3d_viewport_pointer(viewport_id, phase, u, v, button, modifiers);
        if ok && phase != 1 {
            guard.bridge_mutated = true;
        }
        ok
    };
    if consumed && phase != 1 {
        wake_engine();
    }
    consumed
}

/// Focus (bring to front) a canvas-embedded floating card by `card_id`.
pub fn dispatch_card_focus(card_id: &str) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.focus_floating_card(card_id);
        if ok {
            guard.bridge_mutated = true;
        }
        ok
    };
    if changed {
        wake_engine();
    }
    changed
}

/// Drag-move a canvas-embedded floating card by `(dx, dy)` logical pixels.
pub fn dispatch_card_drag(card_id: &str, dx: f64, dy: f64) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let changed = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        let ok = guard.move_floating_card(card_id, dx, dy);
        if ok {
            guard.bridge_mutated = true;
        }
        ok
    };
    if changed {
        wake_engine();
    }
    changed
}

#[inline]
unsafe fn read_utf8_id<'a>(id_ptr: *const u8, id_len: usize) -> Option<&'a str> {
    if id_ptr.is_null() || id_len == 0 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(id_ptr, id_len) };
    std::str::from_utf8(bytes).ok()
}

/// Monotonic revision of a published 3D viewport frame (`0` if unpublished or invalid id).
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_revision(id_ptr: *const u8, id_len: usize) -> u64 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    viewport3d_revision(id)
}

/// Copy Straight RGBA8 pixels for `viewport_id` into `out_ptr`.
///
/// Buffer protocol:
/// - Returns `0` when the viewport has no rendered frame yet.
/// - Returns `-(required as i32)` when `out_ptr` is null or `out_cap < required` (still fills `out_w`/`out_h`).
/// - Returns bytes written (`> 0`) on success.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_copy_rgba(
    id_ptr: *const u8,
    id_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    let Some(frame) = read_viewport3d_frame(id) else {
        return 0;
    };
    let required = frame.rgba.len();
    if required == 0 {
        return 0;
    }
    if !out_w.is_null() {
        unsafe {
            *out_w = frame.width;
        }
    }
    if !out_h.is_null() {
        unsafe {
            *out_h = frame.height;
        }
    }
    if out_ptr.is_null() || out_cap < required {
        return -(required.min(i32::MAX as usize) as i32);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(frame.rgba.as_ptr(), out_ptr, required);
    }
    required.min(i32::MAX as usize) as i32
}

/// Copy Premultiplied BGRA8 pixels for `viewport_id` into `out_ptr` (for Metal/Direct2D/CoreGraphics).
/// Uses the same buffer protocol as `misarin_bridge_viewport3d_copy_rgba`.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_copy_bgra_premul(
    id_ptr: *const u8,
    id_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    let Some(frame) = read_viewport3d_frame(id) else {
        return 0;
    };
    let required = frame.bgra_premul.len();
    if required == 0 {
        return 0;
    }
    if !out_w.is_null() {
        unsafe {
            *out_w = frame.width;
        }
    }
    if !out_h.is_null() {
        unsafe {
            *out_h = frame.height;
        }
    }
    if out_ptr.is_null() || out_cap < required {
        return -(required.min(i32::MAX as usize) as i32);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(frame.bgra_premul.as_ptr(), out_ptr, required);
    }
    required.min(i32::MAX as usize) as i32
}

/// Orbit a 3D viewport by `(dyaw_deg, dpitch_deg)`. Returns `1` if handled, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_orbit(
    id_ptr: *const u8,
    id_len: usize,
    dyaw_deg: f64,
    dpitch_deg: f64,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_orbit(id, dyaw_deg, dpitch_deg))
}

/// Pan a 3D viewport camera by normalized viewport fractions `(dx_norm, dy_norm)`. Returns `1` if handled, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_pan(
    id_ptr: *const u8,
    id_len: usize,
    dx_norm: f64,
    dy_norm: f64,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_pan(id, dx_norm, dy_norm))
}

/// Roll a 3D viewport camera in-plane clockwise by `droll_deg` degrees. Returns `1` if handled, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_roll(
    id_ptr: *const u8,
    id_len: usize,
    droll_deg: f64,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_roll(id, droll_deg))
}

/// Zoom a 3D viewport by multiplicative `factor`. Returns `1` if handled, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_zoom(
    id_ptr: *const u8,
    id_len: usize,
    factor: f64,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_zoom(id, factor))
}

/// Reset a 3D viewport's camera transform. Returns `1` if handled, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_reset(id_ptr: *const u8, id_len: usize) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_reset(id))
}

/// Update target render resolution `(width, height)` for a 3D viewport. Returns `1` if resized, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_resize(
    id_ptr: *const u8,
    id_len: usize,
    width: u32,
    height: u32,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_resize(id, width, height))
}

/// Dispatch a normalized pointer picking/drag event `(u, v in 0..1)` to a 3D viewport.
/// `phase`: `0=Down, 1=Move, 2=Up, 3=Cancel`. Returns `1` if consumed, `0` to fall back to orbit.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_viewport3d_pointer(
    id_ptr: *const u8,
    id_len: usize,
    phase: u32,
    u: f64,
    v: f64,
    button: u32,
    modifiers: u32,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_viewport3d_pointer(
        id, phase, u, v, button, modifiers,
    ))
}

/// Focus (bring to front) a canvas floating card by `card_id`. Returns `1` if changed, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_card_focus(id_ptr: *const u8, id_len: usize) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_card_focus(id))
}

/// Drag-move a canvas floating card by `(dx, dy)` logical pixels. Returns `1` if moved, `0` otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_card_drag(
    id_ptr: *const u8,
    id_len: usize,
    dx: f64,
    dy: f64,
) -> i32 {
    let Some(id) = (unsafe { read_utf8_id(id_ptr, id_len) }) else {
        return 0;
    };
    i32::from(dispatch_card_drag(id, dx, dy))
}

/// Query raw straight-RGBA8 pixel dimensions for an in-memory `misarin-mem:` thumbnail URL.
/// Writes `*out_w = w`, `*out_h = h` and returns `1` if found, otherwise returns `0`.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_pixel_image_meta(
    url_ptr: *const u8,
    url_len: usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> u8 {
    let Some(url) = (unsafe { read_utf8_id(url_ptr, url_len) }) else {
        return 0;
    };
    let Some((w, h, _rgba)) = crate::mem_images::read_raw_rgba(url) else {
        return 0;
    };
    if !out_w.is_null() {
        unsafe {
            *out_w = w;
        }
    }
    if !out_h.is_null() {
        unsafe {
            *out_h = h;
        }
    }
    1
}

/// Copy raw straight-RGBA8 pixels for an in-memory `misarin-mem:` thumbnail URL into `dst_ptr`.
/// If found and `dst_cap >= rgba.len()`, copies bytes into `dst_ptr`, writes `*out_w`, `*out_h`,
/// and returns `1`; otherwise returns `0`.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_pixel_image_copy_rgba(
    url_ptr: *const u8,
    url_len: usize,
    dst_ptr: *mut u8,
    dst_cap: usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> u8 {
    let Some(url) = (unsafe { read_utf8_id(url_ptr, url_len) }) else {
        return 0;
    };
    let Some((w, h, rgba)) = crate::mem_images::read_raw_rgba(url) else {
        return 0;
    };
    let required = rgba.len();
    if required == 0 || dst_ptr.is_null() || dst_cap < required {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), dst_ptr, required);
    }
    if !out_w.is_null() {
        unsafe {
            *out_w = w;
        }
    }
    if !out_h.is_null() {
        unsafe {
            *out_h = h;
        }
    }
    1
}

// =============================================================================
// Android JNI Exports (`canvas.compose.kt` -> `libbern_app.so`)
// =============================================================================

/// Bitmap.copyPixelsFromBuffer copies bytes verbatim into a premultiplied
/// ARGB_8888 bitmap. Straight RGB would make faint selection edges glow on
/// transparent paper. Keep the shared canvas RGBA API straight.
#[cfg(any(target_os = "android", test))]
pub(crate) fn premultiply_android_canvas(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha != 255 {
            for c in &mut pixel[..3] {
                *c = ((*c as u32 * alpha + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(target_os = "android")]
mod android_jni {
    use super::*;
    use jni_sys::{
        JNIEnv, jbyte, jbyteArray, jdouble, jdoubleArray, jfloat, jint, jintArray, jlong,
        jlongArray, jobject, jsize, jstring,
    };

    unsafe fn jni_read_jstring(env: *mut JNIEnv, s: jstring) -> String {
        if s.is_null() {
            return String::new();
        }
        unsafe {
            let chars = ((**env).v1_6.GetStringUTFChars)(env, s, std::ptr::null_mut());
            if chars.is_null() {
                return String::new();
            }
            let result = std::ffi::CStr::from_ptr(chars)
                .to_string_lossy()
                .into_owned();
            ((**env).v1_6.ReleaseStringUTFChars)(env, s, chars);
            result
        }
    }

    unsafe fn jni_read_utf8_bytes(env: *mut JNIEnv, arr: jbyteArray) -> Option<String> {
        if arr.is_null() {
            return Some(String::new());
        }
        unsafe {
            let len = ((**env).v1_6.GetArrayLength)(env, arr);
            if len <= 0 {
                return Some(String::new());
            }
            let mut buf = vec![0u8; len as usize];
            ((**env).v1_6.GetByteArrayRegion)(env, arr, 0, len, buf.as_mut_ptr() as *mut jbyte);
            String::from_utf8(buf).ok()
        }
    }

    unsafe fn jni_make_byte_array(env: *mut JNIEnv, bytes: &[u8]) -> jbyteArray {
        let len = bytes.len().min(i32::MAX as usize) as jsize;
        unsafe {
            let arr = ((**env).v1_6.NewByteArray)(env, len);
            if !arr.is_null() && len > 0 {
                ((**env).v1_6.SetByteArrayRegion)(env, arr, 0, len, bytes.as_ptr() as *const jbyte);
            }
            arr
        }
    }

    unsafe fn jni_text_copy_selection(env: *mut JNIEnv, cut: jint) -> jbyteArray {
        let text = dispatch_text_copy_selection(cut != 0).unwrap_or_default();
        unsafe { jni_make_byte_array(env, text.as_bytes()) }
    }

    unsafe fn jni_text_get_content(env: *mut JNIEnv) -> jbyteArray {
        let text = text_content_utf8().unwrap_or_default();
        unsafe { jni_make_byte_array(env, text.as_bytes()) }
    }

    unsafe fn jni_text_get_ime_state(env: *mut JNIEnv) -> jdoubleArray {
        unsafe {
            if let Some((x0, y0, x1, y1, sl, slen, ml, mlen)) = text_ime_state() {
                let values: [jdouble; 8] = [
                    x0 as jdouble,
                    y0 as jdouble,
                    x1 as jdouble,
                    y1 as jdouble,
                    sl as jdouble,
                    slen as jdouble,
                    ml as jdouble,
                    mlen as jdouble,
                ];
                let arr = ((**env).v1_6.NewDoubleArray)(env, 8);
                if !arr.is_null() {
                    ((**env).v1_6.SetDoubleArrayRegion)(env, arr, 0, 8, values.as_ptr());
                }
                arr
            } else {
                ((**env).v1_6.NewDoubleArray)(env, 0)
            }
        }
    }

    unsafe fn jni_canvas_dimensions(env: *mut JNIEnv) -> jintArray {
        let (w, h) = canvas_dimensions().unwrap_or((0, 0));
        let values: [jint; 2] = [w as jint, h as jint];
        // SAFETY: `env` is a valid JNI environment pointer from the JVM.
        unsafe {
            let arr = ((**env).v1_6.NewIntArray)(env, 2);
            if !arr.is_null() {
                ((**env).v1_6.SetIntArrayRegion)(env, arr, 0, 2, values.as_ptr());
            }
            arr
        }
    }

    unsafe fn jni_render_composite_rgba(env: *mut JNIEnv, direct_buffer: jobject) -> jlongArray {
        // Returns `[status_or_bytes, width, height, revision]`:
        // - `status_or_bytes > 0`: bytes written directly into `direct_buffer`
        // - `status_or_bytes < 0`: `-required_bytes` (caller should reallocate DirectByteBuffer)
        // - `status_or_bytes == 0`: no active canvas engine
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let mut out_rev: u64 = 0;

        let (ptr, cap) = if direct_buffer.is_null() {
            (std::ptr::null_mut(), 0usize)
        } else {
            // SAFETY: caller passes a `java.nio.ByteBuffer` allocated with `allocateDirect`.
            unsafe {
                let addr = ((**env).v1_6.GetDirectBufferAddress)(env, direct_buffer) as *mut u8;
                let capacity = ((**env).v1_6.GetDirectBufferCapacity)(env, direct_buffer);
                if addr.is_null() || capacity <= 0 {
                    (std::ptr::null_mut(), 0usize)
                } else {
                    (addr, capacity as usize)
                }
            }
        };

        let status =
            misarin_bridge_render_composite_rgba(ptr, cap, &mut out_w, &mut out_h, &mut out_rev);
        if status > 0 {
            // SAFETY: the successful pull initialized this many bytes in the direct buffer.
            let pixels = unsafe { std::slice::from_raw_parts_mut(ptr, status as usize) };
            premultiply_android_canvas(pixels);
        }
        let values: [jlong; 4] = [
            status as jlong,
            out_w as jlong,
            out_h as jlong,
            out_rev as jlong,
        ];
        // SAFETY: `env` is a valid JNI environment pointer from the JVM.
        unsafe {
            let arr = ((**env).v1_6.NewLongArray)(env, 4);
            if !arr.is_null() {
                ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 4, values.as_ptr());
            }
            arr
        }
    }

    unsafe fn jni_overlay_json(env: *mut JNIEnv) -> jbyteArray {
        let json = overlay_json_string();
        let bytes = json.as_bytes();
        let len = bytes.len().min(i32::MAX as usize) as jsize;
        // SAFETY: `env` is a valid JNI environment pointer from the JVM.
        unsafe {
            let arr = ((**env).v1_6.NewByteArray)(env, len);
            if !arr.is_null() && len > 0 {
                ((**env).v1_6.SetByteArrayRegion)(env, arr, 0, len, bytes.as_ptr() as *const jbyte);
            }
            arr
        }
    }

    macro_rules! export_jni_bridge_for_class {
        (
            $dim_fn:ident,
            $render_fn:ident,
            $ptr_fn:ident,
            $gest_fn:ident,
            $overlay_fn:ident,
            $rev_fn:ident,
            $pixel_rev_fn:ident,
            $frame_tick_fn:ident,
            $reset_frame_clock_fn:ident,
            $set_render_backend_fn:ident,
            $text_is_editing_fn:ident,
            $text_insert_fn:ident,
            $text_set_preedit_fn:ident,
            $text_clear_preedit_fn:ident,
            $text_key_action_fn:ident,
            $text_pointer_click_fn:ident,
            $text_copy_sel_fn:ident,
            $text_get_content_fn:ident,
            $text_set_sel_utf16_fn:ident,
            $text_get_ime_state_fn:ident,
            $set_canvas_viewport_fn:ident
        ) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $dim_fn(env: *mut JNIEnv, _this: jobject) -> jintArray {
                unsafe { jni_canvas_dimensions(env) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $render_fn(
                env: *mut JNIEnv,
                _this: jobject,
                direct_buffer: jobject,
            ) -> jlongArray {
                unsafe { jni_render_composite_rgba(env, direct_buffer) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $ptr_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                kind: jint,
                x: jdouble,
                y: jdouble,
                pressure: jdouble,
                tilt_x: jdouble,
                tilt_y: jdouble,
                device_type: jint,
                modifiers: jint,
                timestamp_ms: jdouble,
            ) -> jint {
                misarin_bridge_pointer_event(
                    kind as u32,
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    device_type as u32,
                    modifiers as u32,
                    timestamp_ms,
                ) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $gest_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                kind: jint,
                scale: jdouble,
                rotation_rad: jdouble,
                dx: jdouble,
                dy: jdouble,
            ) -> jint {
                misarin_bridge_gesture(kind as u32, scale, rotation_rad, dx, dy) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $overlay_fn(
                env: *mut JNIEnv,
                _this: jobject,
            ) -> jbyteArray {
                unsafe { jni_overlay_json(env) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $rev_fn(_env: *mut JNIEnv, _this: jobject) -> jlong {
                misarin_bridge_revision() as jlong
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $pixel_rev_fn(
                _env: *mut JNIEnv,
                _this: jobject,
            ) -> jlong {
                misarin_bridge_pixel_revision() as jlong
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $frame_tick_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                timestamp_ms: jdouble,
            ) {
                frame_tick(timestamp_ms);
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $reset_frame_clock_fn(_env: *mut JNIEnv, _this: jobject) {
                reset_frame_clock();
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $set_render_backend_fn(
                env: *mut JNIEnv,
                _this: jobject,
                platform: jstring,
                backend: jstring,
            ) {
                let platform = unsafe { jni_read_jstring(env, platform) };
                let backend = unsafe { jni_read_jstring(env, backend) };
                set_render_backend_info(&platform, &backend);
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_is_editing_fn(
                _env: *mut JNIEnv,
                _this: jobject,
            ) -> jint {
                misarin_bridge_text_is_editing() as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_insert_fn(
                env: *mut JNIEnv,
                _this: jobject,
                utf8_bytes: jbyteArray,
            ) -> jint {
                let Some(text) = (unsafe { jni_read_utf8_bytes(env, utf8_bytes) }) else {
                    return 0;
                };
                if dispatch_text_insert(&text) { 1 } else { 0 }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_set_preedit_fn(
                env: *mut JNIEnv,
                _this: jobject,
                utf8_bytes: jbyteArray,
                sel_start_utf16: jint,
                sel_len_utf16: jint,
            ) -> jint {
                let Some(text) = (unsafe { jni_read_utf8_bytes(env, utf8_bytes) }) else {
                    return 0;
                };
                if dispatch_text_set_preedit(
                    &text,
                    sel_start_utf16.max(0) as u32,
                    sel_len_utf16.max(0) as u32,
                ) {
                    1
                } else {
                    0
                }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_clear_preedit_fn(
                _env: *mut JNIEnv,
                _this: jobject,
            ) -> jint {
                misarin_bridge_text_clear_preedit() as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_key_action_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                action_code: jint,
                modifiers: jint,
            ) -> jint {
                misarin_bridge_text_key_action(action_code as u32, modifiers as u32) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_pointer_click_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                canvas_x: jdouble,
                canvas_y: jdouble,
                click_count: jint,
                modifiers: jint,
            ) -> jint {
                misarin_bridge_text_pointer_click(
                    canvas_x,
                    canvas_y,
                    click_count.max(0) as u32,
                    modifiers as u32,
                ) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_copy_sel_fn(
                env: *mut JNIEnv,
                _this: jobject,
                cut: jint,
            ) -> jbyteArray {
                unsafe { jni_text_copy_selection(env, cut) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_get_content_fn(
                env: *mut JNIEnv,
                _this: jobject,
            ) -> jbyteArray {
                unsafe { jni_text_get_content(env) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_set_sel_utf16_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                loc: jint,
                len: jint,
            ) -> jint {
                misarin_bridge_text_set_selection_utf16(loc.max(0) as u32, len.max(0) as u32)
                    as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $text_get_ime_state_fn(
                env: *mut JNIEnv,
                _this: jobject,
            ) -> jdoubleArray {
                unsafe { jni_text_get_ime_state(env) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $set_canvas_viewport_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                view_w: jdouble,
                view_h: jdouble,
                ruler_px: jdouble,
            ) {
                misarin_bridge_set_canvas_viewport(view_w, view_h, ruler_px);
            }
        };
    }

    // Export JNI symbols for `MisaRinCanvasBridge` across Bern's generated `native_<scope>_canvas_surface`
    // sub-packages (underscore in Java package names is JNI-mangled as `_1`).
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );
    export_jni_bridge_for_class!(
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeCanvasDimensions,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeRenderCompositeRgba,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativePointerEvent,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeGesture,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeOverlayJson,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeRevision,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativePixelRevision,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeFrameTick,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeResetFrameClock,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeSetRenderBackend,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextIsEditing,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextInsert,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetPreedit,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextClearPreedit,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextKeyAction,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextPointerClick,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextCopySelection,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetContent,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextSetSelectionUtf16,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeTextGetImeState,
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeSetCanvasViewport
    );

    macro_rules! export_jni_pointer_ext_for_class {
        ($ptr_ext_fn:ident) => {
            #[unsafe(no_mangle)]
            #[allow(clippy::too_many_arguments)]
            pub unsafe extern "system" fn $ptr_ext_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                kind: jint,
                x: jdouble,
                y: jdouble,
                pressure: jdouble,
                tilt_x: jdouble,
                tilt_y: jdouble,
                barrel_rotation_deg: jdouble,
                device_type: jint,
                modifiers: jint,
                timestamp_ms: jdouble,
            ) -> jint {
                misarin_bridge_pointer_event_ext(
                    kind as u32,
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    barrel_rotation_deg,
                    device_type as u32,
                    modifiers as u32,
                    timestamp_ms,
                ) as jint
            }
        };
    }

    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );
    export_jni_pointer_ext_for_class!(
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativePointerEventExt
    );

    macro_rules! export_jni_live_brush_cursor_diameter_for_class {
        ($live_diam_fn:ident) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $live_diam_fn(
                _env: *mut JNIEnv,
                _this: jobject,
            ) -> jfloat {
                misarin_bridge_live_brush_cursor_diameter() as jfloat
            }
        };
    }

    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1canvas_1stage_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1main_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1app_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1workspace_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1canvas_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1studio_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );
    export_jni_live_brush_cursor_diameter_for_class!(
        Java_com_misarin_studio_native_1editor_1canvas_1surface_MisaRinCanvasBridge_nativeLiveBrushCursorDiameter
    );

    macro_rules! export_jni_curve_editor_for_class {
        ($set_curve_fn:ident) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $set_curve_fn(
                env: *mut JNIEnv,
                _this: jobject,
                channel_bytes: jbyteArray,
                curve_bytes: jbyteArray,
            ) -> jint {
                let channel =
                    unsafe { jni_read_utf8_bytes(env, channel_bytes) }.unwrap_or_default();
                let curve = unsafe { jni_read_utf8_bytes(env, curve_bytes) }.unwrap_or_default();
                set_brush_curve(&channel, &curve) as jint
            }
        };
    }

    export_jni_curve_editor_for_class!(
        Java_com_misarin_studio_native_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
    );
    export_jni_curve_editor_for_class!(
        Java_com_misarin_studio_native_1dialogs_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
    );
    export_jni_curve_editor_for_class!(
        Java_com_misarin_studio_native_1brush_1studio_1modal_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
    );
    export_jni_curve_editor_for_class!(
        Java_com_misarin_studio_native_1brush_1editor_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
    );
    export_jni_curve_editor_for_class!(
        Java_com_misarin_studio_native_1brush_1studio_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
    );
    export_jni_curve_editor_for_class!(
        Java_com_misarin_studio_native_1brush_1dynamics_1editor_1curve_1editor_MisaRinCurveEditorBridge_nativeSetBrushCurve
    );

    macro_rules! export_jni_color_wheel_for_class {
        ($set_hsv_fn:ident) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $set_hsv_fn(
                _env: *mut JNIEnv,
                _this: jobject,
                h: jdouble,
                s: jdouble,
                v: jdouble,
            ) -> jint {
                misarin_bridge_set_hsv(h, s, v) as jint
            }
        };
    }

    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1color_1wheel_1section_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1navigator_1and_1color_1panel_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1panels_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1color_1panel_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1right_1inspector_1dock_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1main_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1app_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1workspace_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );
    export_jni_color_wheel_for_class!(
        Java_com_misarin_studio_native_1studio_1color_1wheel_MisaRinColorWheelBridge_nativeSetHsv
    );

    unsafe fn jni_ref_meta(env: *mut JNIEnv, card_id_bytes: jbyteArray) -> jlongArray {
        let card_id = unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
        let rev = current_ref_revision();
        let (w, h) = active_core()
            .and_then(|arc| {
                let guard = arc.lock().unwrap_or_else(|p| p.into_inner());
                guard.resolve_reference_card_dims(&card_id)
            })
            .unwrap_or((0, 0));
        unsafe {
            let arr = ((**env).v1_6.NewLongArray)(env, 3);
            if !arr.is_null() {
                let vals: [jlong; 3] = [w as jlong, h as jlong, rev as jlong];
                ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 3, vals.as_ptr());
            }
            arr
        }
    }

    unsafe fn jni_ref_rgba(env: *mut JNIEnv, card_id_bytes: jbyteArray) -> jbyteArray {
        let card_id = unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
        let Some((_w, _h, _rev, rgba)) = read_ref_rgba_vec(&card_id) else {
            return unsafe { jni_make_byte_array(env, &[]) };
        };
        unsafe { jni_make_byte_array(env, &rgba) }
    }

    macro_rules! export_jni_ref_viewer_for_class {
        ($rev_fn:ident, $meta_fn:ident, $rgba_fn:ident, $view_fn:ident, $eyedrop_fn:ident) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $rev_fn(_env: *mut JNIEnv, _this: jobject) -> jlong {
                misarin_bridge_ref_revision() as jlong
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $meta_fn(
                env: *mut JNIEnv,
                _this: jobject,
                card_id_bytes: jbyteArray,
            ) -> jlongArray {
                unsafe { jni_ref_meta(env, card_id_bytes) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $rgba_fn(
                env: *mut JNIEnv,
                _this: jobject,
                card_id_bytes: jbyteArray,
            ) -> jbyteArray {
                unsafe { jni_ref_rgba(env, card_id_bytes) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $view_fn(
                env: *mut JNIEnv,
                _this: jobject,
                card_id_bytes: jbyteArray,
                zoom: jdouble,
                pan_x: jdouble,
                pan_y: jdouble,
            ) -> jint {
                let card_id =
                    unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
                if dispatch_ref_view_update(&card_id, zoom, pan_x, pan_y) {
                    1
                } else {
                    0
                }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $eyedrop_fn(
                env: *mut JNIEnv,
                _this: jobject,
                card_id_bytes: jbyteArray,
                u: jdouble,
                v: jdouble,
                commit: jint,
            ) -> jint {
                let card_id =
                    unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
                dispatch_ref_eyedrop(&card_id, u, v, commit != 0) as jint
            }
        };
    }

    export_jni_ref_viewer_for_class!(
        Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRevision,
        Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefMeta,
        Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRgba,
        Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefViewUpdate,
        Java_com_misarin_studio_native_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefEyedrop
    );
    export_jni_ref_viewer_for_class!(
        Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRevision,
        Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefMeta,
        Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRgba,
        Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefViewUpdate,
        Java_com_misarin_studio_native_1reference_1window_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefEyedrop
    );
    export_jni_ref_viewer_for_class!(
        Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRevision,
        Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefMeta,
        Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefRgba,
        Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefViewUpdate,
        Java_com_misarin_studio_native_1reference_1window_1body_1reference_1viewer_MisaRinReferenceViewerBridge_nativeRefEyedrop
    );

    unsafe fn jni_viewport3d_meta(env: *mut JNIEnv, viewport_id_bytes: jbyteArray) -> jlongArray {
        let viewport_id =
            unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
        let (w, h, rev) = read_viewport3d_frame(&viewport_id)
            .map(|f| (f.width as jlong, f.height as jlong, f.revision as jlong))
            .unwrap_or((0, 0, 0));
        unsafe {
            let arr = ((**env).v1_6.NewLongArray)(env, 3);
            if !arr.is_null() {
                let vals: [jlong; 3] = [w, h, rev];
                ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 3, vals.as_ptr());
            }
            arr
        }
    }

    unsafe fn jni_viewport3d_rgba(env: *mut JNIEnv, viewport_id_bytes: jbyteArray) -> jbyteArray {
        let viewport_id =
            unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
        let Some(frame) = read_viewport3d_frame(&viewport_id) else {
            return unsafe { jni_make_byte_array(env, &[]) };
        };
        unsafe { jni_make_byte_array(env, &frame.rgba) }
    }

    macro_rules! export_jni_viewport3d_for_class {
        (
            $rev_fn:ident,
            $meta_fn:ident,
            $rgba_fn:ident,
            $orbit_fn:ident,
            $pan_fn:ident,
            $roll_fn:ident,
            $zoom_fn:ident,
            $reset_fn:ident,
            $resize_fn:ident,
            $pointer_fn:ident
        ) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $rev_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
            ) -> jlong {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                viewport3d_revision(&viewport_id) as jlong
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $meta_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
            ) -> jlongArray {
                unsafe { jni_viewport3d_meta(env, viewport_id_bytes) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $rgba_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
            ) -> jbyteArray {
                unsafe { jni_viewport3d_rgba(env, viewport_id_bytes) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $orbit_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
                dyaw_deg: jdouble,
                dpitch_deg: jdouble,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_orbit(
                    &viewport_id,
                    dyaw_deg,
                    dpitch_deg,
                )) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $pan_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
                dx_norm: jdouble,
                dy_norm: jdouble,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_pan(&viewport_id, dx_norm, dy_norm)) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $roll_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
                droll_deg: jdouble,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_roll(&viewport_id, droll_deg)) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $zoom_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
                factor: jdouble,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_zoom(&viewport_id, factor)) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $reset_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_reset(&viewport_id)) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $resize_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
                width: jint,
                height: jint,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_resize(
                    &viewport_id,
                    width.max(0) as u32,
                    height.max(0) as u32,
                )) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $pointer_fn(
                env: *mut JNIEnv,
                _this: jobject,
                viewport_id_bytes: jbyteArray,
                phase: jint,
                u: jdouble,
                v: jdouble,
                button: jint,
                modifiers: jint,
            ) -> jint {
                let viewport_id =
                    unsafe { jni_read_utf8_bytes(env, viewport_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_viewport3d_pointer(
                    &viewport_id,
                    phase.max(0) as u32,
                    u,
                    v,
                    button.max(0) as u32,
                    modifiers.max(0) as u32,
                )) as jint
            }
        };
    }

    // Export JNI symbols for `MisaRinViewport3dBridge` across Bern's generated `native_<scope>_viewport_3d` sub-packages.
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1cube3d_1text_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1bedrock_1bake_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1bedrock_1actions_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1bedrock_1preview_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1canvas_1stage_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1floating_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1floating_1card_1item_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1floating_1card_1view_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1bedrock_1card_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1dialogs_13d_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1studio_1workspace_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1viewport_13d_1host_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1handref_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );
    export_jni_viewport3d_for_class!(
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRevision,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dMeta,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRgba,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dOrbit,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPan,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dRoll,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dZoom,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dReset,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dResize,
        Java_com_misarin_studio_native_1anime_1pose_1studio_1modal_1viewport_13d_MisaRinViewport3dBridge_nativeViewport3dPointer
    );

    macro_rules! export_jni_card_drag_for_class {
        ($focus_fn:ident, $drag_fn:ident) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $focus_fn(
                env: *mut JNIEnv,
                _this: jobject,
                card_id_bytes: jbyteArray,
            ) -> jint {
                let card_id =
                    unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_card_focus(&card_id)) as jint
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $drag_fn(
                env: *mut JNIEnv,
                _this: jobject,
                card_id_bytes: jbyteArray,
                dx: jdouble,
                dy: jdouble,
            ) -> jint {
                let card_id =
                    unsafe { jni_read_utf8_bytes(env, card_id_bytes) }.unwrap_or_default();
                i32::from(dispatch_card_drag(&card_id, dx, dy)) as jint
            }
        };
    }

    // Export JNI symbols for `MisaRinFloatingDragBarBridge` across Bern's generated `native_<scope>_floating_drag_bar` sub-packages.
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1canvas_1stage_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1canvas_1stage_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1cards_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1card_1overlay_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1card_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1item_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1card_1item_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1view_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1card_1view_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1header_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1card_1header_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1card_1chrome_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1card_1chrome_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1studio_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1studio_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1desktop_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1desktop_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1workspace_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );
    export_jni_card_drag_for_class!(
        Java_com_misarin_studio_native_1floating_1drag_1bar_1host_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardFocus,
        Java_com_misarin_studio_native_1floating_1drag_1bar_1host_1floating_1drag_1bar_MisaRinFloatingDragBarBridge_nativeCardDrag
    );

    unsafe fn jni_pixel_image_meta(env: *mut JNIEnv, url_bytes: jbyteArray) -> jlongArray {
        let url = unsafe { jni_read_utf8_bytes(env, url_bytes) }.unwrap_or_default();
        let (w, h) = crate::mem_images::read_raw_rgba(&url)
            .map(|(w, h, _)| (w as jlong, h as jlong))
            .unwrap_or((0, 0));
        unsafe {
            let arr = ((**env).v1_6.NewLongArray)(env, 2);
            if !arr.is_null() {
                let vals: [jlong; 2] = [w, h];
                ((**env).v1_6.SetLongArrayRegion)(env, arr, 0, 2, vals.as_ptr());
            }
            arr
        }
    }

    unsafe fn jni_pixel_image_rgba(env: *mut JNIEnv, url_bytes: jbyteArray) -> jbyteArray {
        let url = unsafe { jni_read_utf8_bytes(env, url_bytes) }.unwrap_or_default();
        let Some((_w, _h, rgba)) = crate::mem_images::read_raw_rgba(&url) else {
            return unsafe { jni_make_byte_array(env, &[]) };
        };
        unsafe { jni_make_byte_array(env, &rgba) }
    }

    macro_rules! export_jni_pixel_image_for_class {
        ($meta_fn:ident, $rgba_fn:ident) => {
            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $meta_fn(
                env: *mut JNIEnv,
                _this: jobject,
                url_bytes: jbyteArray,
            ) -> jlongArray {
                unsafe { jni_pixel_image_meta(env, url_bytes) }
            }

            #[unsafe(no_mangle)]
            pub unsafe extern "system" fn $rgba_fn(
                env: *mut JNIEnv,
                _this: jobject,
                url_bytes: jbyteArray,
            ) -> jbyteArray {
                unsafe { jni_pixel_image_rgba(env, url_bytes) }
            }
        };
    }

    // Export JNI symbols for `MisaRinPixelImageBridge` across Bern's generated `native_<scope>_pixel_image` sub-packages.
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1pixel_1image_1view_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1pixel_1image_1view_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1pixel_1image_1host_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1pixel_1image_1host_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1navigator_1section_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1navigator_1section_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1canvas_1stage_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1canvas_1stage_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1layer_1row_1content_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1layer_1row_1content_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1layers_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1layers_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1layers_1panel_1docked_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1layers_1panel_1docked_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1autosave_1manager_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1autosave_1manager_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1recent_1projects_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1recent_1projects_1modal_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1studio_1workspace_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1studio_1workspace_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1reference_1and_13d_1panel_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
    export_jni_pixel_image_for_class!(
        Java_com_misarin_studio_native_1plugin_1ui_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageMeta,
        Java_com_misarin_studio_native_1plugin_1ui_1pixel_1image_MisaRinPixelImageBridge_nativePixelImageRgba
    );
}

// =============================================================================
// WebAssembly Exports (`canvas.web.js` / `color_wheel.web.js` -> `globalThis.__misarinBridge`)
// =============================================================================

#[cfg(target_family = "wasm")]
pub fn dispatch_flush_thumbnails() -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let updated = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        if guard.flush_pending_thumbnails_sync() {
            guard.bridge_mutated = true;
            true
        } else {
            false
        }
    };
    if updated {
        wake_engine();
    }
    updated
}

#[cfg(target_family = "wasm")]
pub fn dispatch_viewport3d_step_cpu_bake(viewport_id: &str, max_samples: u32) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let updated = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.step_wasm_bedrock_bake_cpu(viewport_id, max_samples)
    };
    if updated {
        wake_engine();
    }
    updated
}

#[cfg(target_family = "wasm")]
pub fn dispatch_viewport3d_report_gpu_progress(
    viewport_id: &str,
    current: u32,
    total: u32,
    done: bool,
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let updated = {
        let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.report_wasm_bedrock_gpu_progress(viewport_id, current, total, done)
    };
    if updated {
        wake_engine();
    }
    updated
}

#[cfg(target_family = "wasm")]
static VIEWPORT3D_GPU_PACKETS: OnceLock<RwLock<HashMap<String, (u64, Arc<Vec<u8>>)>>> =
    OnceLock::new();

#[cfg(target_family = "wasm")]
static NEXT_VIEWPORT3D_GPU_PACKET_REV: AtomicU64 = AtomicU64::new(1);

#[cfg(target_family = "wasm")]
fn viewport3d_gpu_packet_store() -> &'static RwLock<HashMap<String, (u64, Arc<Vec<u8>>)>> {
    VIEWPORT3D_GPU_PACKETS.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Publish the latest `"MRPT"` v1 binary GPU path-trace scene packet for `viewport_id` (WebGPU).
#[cfg(target_family = "wasm")]
pub fn publish_viewport3d_gpu_packet(viewport_id: &str, blob: Vec<u8>) {
    let key = viewport_id.trim();
    if key.is_empty() || blob.is_empty() {
        return;
    }
    let rev = NEXT_VIEWPORT3D_GPU_PACKET_REV.fetch_add(1, Ordering::AcqRel);
    viewport3d_gpu_packet_store()
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(key.to_string(), (rev, Arc::new(blob)));
}

#[cfg(target_family = "wasm")]
pub fn viewport3d_gpu_packet_revision(viewport_id: &str) -> u64 {
    let key = viewport_id.trim();
    if key.is_empty() {
        return 0;
    }
    viewport3d_gpu_packet_store()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(key)
        .map(|(rev, _)| *rev)
        .unwrap_or(0)
}

#[cfg(target_family = "wasm")]
pub fn read_viewport3d_gpu_packet(viewport_id: &str) -> Option<(u64, Arc<Vec<u8>>)> {
    let key = viewport_id.trim();
    if key.is_empty() {
        return None;
    }
    viewport3d_gpu_packet_store()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(key)
        .cloned()
}

// =============================================================================
// WebGPU `"MRCL"` Cloth Packet Store (Web Compute -> Host Mesh Readback)
// =============================================================================

static VIEWPORT3D_CLOTH_PACKETS: OnceLock<RwLock<HashMap<String, (u64, Arc<Vec<u8>>)>>> =
    OnceLock::new();

static NEXT_VIEWPORT3D_CLOTH_PACKET_REV: AtomicU64 = AtomicU64::new(1);

fn viewport3d_cloth_packet_store() -> &'static RwLock<HashMap<String, (u64, Arc<Vec<u8>>)>> {
    VIEWPORT3D_CLOTH_PACKETS.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Publish the latest `"MRCL"` binary cloth topology/state packet for `viewport_id` (WebGPU).
pub fn publish_viewport3d_cloth_packet(viewport_id: &str, blob: Vec<u8>) {
    let key = viewport_id.trim();
    if key.is_empty() || blob.is_empty() {
        return;
    }
    let rev = NEXT_VIEWPORT3D_CLOTH_PACKET_REV.fetch_add(1, Ordering::AcqRel);
    viewport3d_cloth_packet_store()
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(key.to_string(), (rev, Arc::new(blob)));
}

pub fn viewport3d_cloth_packet_revision(viewport_id: &str) -> u64 {
    let key = viewport_id.trim();
    if key.is_empty() {
        return 0;
    }
    viewport3d_cloth_packet_store()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(key)
        .map(|(rev, _)| *rev)
        .unwrap_or(0)
}

pub fn read_viewport3d_cloth_packet(viewport_id: &str) -> Option<(u64, Arc<Vec<u8>>)> {
    let key = viewport_id.trim();
    if key.is_empty() {
        return None;
    }
    viewport3d_cloth_packet_store()
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(key)
        .cloned()
}

/// Submit WebGPU cloth-compute simulated vertex positions (`[x0,y0,z0, x1,y1,z1, ...]`) back into host state.
pub fn dispatch_viewport3d_submit_cloth_positions(
    viewport_id: &str,
    positions_xyz: &[f32],
) -> bool {
    let Some(core_arc) = active_core() else {
        return false;
    };
    let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.host3d_viewport_submit_cloth_positions(viewport_id, positions_xyz)
}

#[cfg(target_family = "wasm")]
pub mod wasm_bridge {
    use std::cell::{Cell, RefCell};
    use wasm_bindgen::prelude::*;

    use super::*;

    thread_local! {
        static DIRTY_RGBA_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static DIRTY_RGBA_LEN: Cell<usize> = const { Cell::new(0) };
    }

    #[wasm_bindgen]
    pub struct MisarinWasmBridge;

    pub(super) fn install_global_bridge() {
        let _ = js_sys::Reflect::set(
            &js_sys::global(),
            &JsValue::from_str("__misarinBridge"),
            &JsValue::from(MisarinWasmBridge),
        );
    }

    #[wasm_bindgen]
    impl MisarinWasmBridge {
        #[wasm_bindgen(js_name = "prepareBrushPreview")]
        pub fn prepare_brush_preview(&self) {
            static READY: std::sync::Once = std::sync::Once::new();
            READY.call_once(crate::document::LiveDocument::prepare_brush_preview);
        }

        #[wasm_bindgen(js_name = "canvasDimensions")]
        pub fn canvas_dimensions(&self) -> Vec<u32> {
            match super::canvas_dimensions() {
                Some((w, h)) => vec![w, h],
                None => vec![0, 0],
            }
        }

        /// Incrementally composite and stage the pending dirty rectangle (or full canvas when
        /// `force_full` is true) into a reusable scratch buffer as tightly packed Straight RGBA8.
        ///
        /// Returns `[status, canvas_w, canvas_h, x, y, rw, rh, pixel_rev_lo, pixel_rev_hi]`:
        /// - `status == 0`: no pixel change pending
        /// - `status == 1`: localized dirty rectangle staged (`rw * rh * 4` bytes)
        /// - `status == 2`: full canvas staged (`canvas_w * canvas_h * 4` bytes)
        #[wasm_bindgen(js_name = "pullDirtyRgbaMeta")]
        pub fn pull_dirty_rgba_meta(&self, force_full: bool) -> Vec<i32> {
            let Some(core_arc) = super::active_core() else {
                DIRTY_RGBA_LEN.with(|c| c.set(0));
                return vec![0, 0, 0, 0, 0, 0, 0, 0, 0];
            };
            let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.flush_pending_scene3d_interactive_render();
            let pixel_rev = super::current_pixel_revision();
            let (status, w, h, x, y, rw, rh) = DIRTY_RGBA_SCRATCH
                .with(|cell| guard.write_canvas_dirty_rgba(&mut cell.borrow_mut(), force_full));

            let staged_len = if status == 1 || status == 2 {
                (rw as usize).saturating_mul(rh as usize).saturating_mul(4)
            } else {
                0
            };
            DIRTY_RGBA_LEN.with(|c| c.set(staged_len));

            vec![
                status,
                w as i32,
                h as i32,
                x as i32,
                y as i32,
                rw as i32,
                rh as i32,
                (pixel_rev & 0xffff_ffff) as i32,
                ((pixel_rev >> 32) & 0xffff_ffff) as i32,
            ]
        }

        /// Copy only the staged dirty rectangle bytes (`rw * rh * 4`) from WASM scratch memory
        /// into a newly sized JS `Uint8Array`. Safe against subsequent WASM memory growth.
        #[wasm_bindgen(js_name = "dirtyRgbaBytes")]
        pub fn dirty_rgba_bytes(&self) -> js_sys::Uint8Array {
            let len = DIRTY_RGBA_LEN.with(|c| c.get());
            if len == 0 {
                return js_sys::Uint8Array::new_with_length(0);
            }
            DIRTY_RGBA_SCRATCH.with(|cell| {
                let buf = cell.borrow();
                let actual = len.min(buf.len());
                js_sys::Uint8Array::from(&buf[..actual])
            })
        }

        /// Mark the active document's presenter dirty state as requiring a full-canvas upload.
        #[wasm_bindgen(js_name = "invalidatePresent")]
        pub fn invalidate_present(&self) -> i32 {
            super::misarin_bridge_invalidate_present()
        }

        /// Flush pending debounced layer & navigator thumbnails and wake the UI if updated.
        #[wasm_bindgen(js_name = "flushThumbnails")]
        pub fn flush_thumbnails(&self) -> i32 {
            if super::dispatch_flush_thumbnails() {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "renderCompositeRgba")]
        pub fn render_composite_rgba(&self) -> Vec<u8> {
            let Some(core_arc) = super::active_core() else {
                return Vec::new();
            };
            let mut guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
            let doc = guard.active_doc_mut();
            let w = doc.width;
            let h = doc.height;
            let required = (w as usize).saturating_mul(h as usize).saturating_mul(4);
            if required == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u8; required];
            let written = guard.write_canvas_rgba(&mut buf);
            buf.truncate(written);
            buf
        }

        #[wasm_bindgen(js_name = "readViewport")]
        pub fn read_viewport(&self) -> Vec<f64> {
            let Some(vp) = super::read_viewport() else {
                return Vec::new();
            };
            vec![
                vp.zoom,
                vp.pan_x,
                vp.pan_y,
                vp.rotation_deg,
                vp.canvas_w as f64,
                vp.canvas_h as f64,
                vp.flags as f64,
                vp.viewport_rev as f64,
                vp.overlay_rev as f64,
                vp.pixel_rev as f64,
                super::dark_canvas_bg_rgb() as f64,
                super::dark_ruler_bg_rgb() as f64,
            ]
        }

        #[wasm_bindgen(js_name = "overlayJson")]
        pub fn overlay_json(&self) -> String {
            super::overlay_json_string()
        }

        #[wasm_bindgen(js_name = "revision")]
        pub fn revision(&self) -> f64 {
            super::current_revision() as f64
        }

        #[wasm_bindgen(js_name = "pixelRevision")]
        pub fn pixel_revision(&self) -> f64 {
            super::poll_pixel_revision() as f64
        }

        #[wasm_bindgen(js_name = "overlayRevision")]
        pub fn overlay_revision(&self) -> f64 {
            super::current_overlay_revision() as f64
        }

        #[wasm_bindgen(js_name = "viewportRevision")]
        pub fn viewport_revision(&self) -> f64 {
            super::current_viewport_revision() as f64
        }

        #[wasm_bindgen(js_name = "liveBrushCursorDiameter")]
        pub fn live_brush_cursor_diameter(&self) -> f64 {
            super::live_brush_cursor_diameter() as f64
        }

        #[wasm_bindgen(js_name = "pointerEvent")]
        #[allow(clippy::too_many_arguments)]
        pub fn pointer_event(
            &self,
            kind: u32,
            x: f64,
            y: f64,
            pressure: f64,
            tilt_x: f64,
            tilt_y: f64,
            device_type: u32,
            modifiers: u32,
            timestamp_ms: f64,
        ) -> i32 {
            if super::dispatch_pointer_event(
                kind,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                device_type,
                modifiers,
                timestamp_ms,
            ) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "pointerEventExt")]
        #[allow(clippy::too_many_arguments)]
        pub fn pointer_event_ext(
            &self,
            kind: u32,
            x: f64,
            y: f64,
            pressure: f64,
            tilt_x: f64,
            tilt_y: f64,
            barrel_rotation_deg: f64,
            device_type: u32,
            modifiers: u32,
            timestamp_ms: f64,
        ) -> i32 {
            if super::dispatch_pointer_event_ext(
                kind,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                barrel_rotation_deg,
                device_type,
                modifiers,
                timestamp_ms,
            ) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "setBrushCurve")]
        pub fn set_brush_curve(&self, channel: &str, curve: &str) -> i32 {
            super::set_brush_curve(channel, curve)
        }

        #[wasm_bindgen(js_name = "gesture")]
        pub fn gesture(&self, kind: u32, scale: f64, rotation_rad: f64, dx: f64, dy: f64) -> i32 {
            if super::dispatch_gesture(kind, scale, rotation_rad, dx, dy) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "gestureAt")]
        #[allow(clippy::too_many_arguments)]
        pub fn gesture_at(
            &self,
            kind: u32,
            scale: f64,
            rotation_rad: f64,
            dx: f64,
            dy: f64,
            focal_dx: f64,
            focal_dy: f64,
        ) -> i32 {
            if super::dispatch_gesture_at(kind, scale, rotation_rad, dx, dy, focal_dx, focal_dy) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "sprayTick")]
        pub fn spray_tick(&self, timestamp_ms: f64) -> i32 {
            if super::dispatch_spray_tick(timestamp_ms) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "fitView")]
        pub fn fit_view(&self, view_w: f64, view_h: f64) -> i32 {
            if super::dispatch_fit_view(view_w, view_h) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "setCanvasViewport")]
        pub fn set_canvas_viewport(&self, view_w: f64, view_h: f64, ruler_px: f64) {
            super::dispatch_canvas_viewport_size(view_w, view_h, ruler_px);
        }

        #[wasm_bindgen(js_name = "setHsv")]
        pub fn set_hsv(&self, h: f64, s: f64, v: f64) -> i32 {
            if super::dispatch_set_hsv(h, s, v) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "refRevision")]
        pub fn ref_revision(&self) -> f64 {
            super::current_ref_revision() as f64
        }

        #[wasm_bindgen(js_name = "refMeta")]
        pub fn ref_meta(&self, card_id: &str) -> Vec<i32> {
            let rev = super::current_ref_revision();
            let Some(core_arc) = super::active_core() else {
                return vec![0, 0, 0, 0];
            };
            let guard = core_arc.lock().unwrap_or_else(|poison| poison.into_inner());
            let Some((w, h)) = guard.resolve_reference_card_dims(card_id) else {
                return vec![
                    0,
                    0,
                    (rev & 0xffff_ffff) as i32,
                    ((rev >> 32) & 0xffff_ffff) as i32,
                ];
            };
            vec![
                w as i32,
                h as i32,
                (rev & 0xffff_ffff) as i32,
                ((rev >> 32) & 0xffff_ffff) as i32,
            ]
        }

        #[wasm_bindgen(js_name = "refRgba")]
        pub fn ref_rgba(&self, card_id: &str) -> js_sys::Uint8Array {
            let Some((_w, _h, _rev, rgba)) = super::read_ref_rgba_vec(card_id) else {
                return js_sys::Uint8Array::new_with_length(0);
            };
            js_sys::Uint8Array::from(rgba.as_slice())
        }

        #[wasm_bindgen(js_name = "refViewUpdate")]
        pub fn ref_view_update(&self, card_id: &str, zoom: f64, pan_x: f64, pan_y: f64) -> i32 {
            if super::dispatch_ref_view_update(card_id, zoom, pan_x, pan_y) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "refEyedrop")]
        pub fn ref_eyedrop(&self, card_id: &str, u: f64, v: f64, commit: bool) -> u32 {
            super::dispatch_ref_eyedrop(card_id, u, v, commit)
        }

        #[wasm_bindgen(js_name = "frameTick")]
        pub fn frame_tick(&self, timestamp_ms: f64) {
            super::frame_tick(timestamp_ms);
        }

        #[wasm_bindgen(js_name = "resetFrameClock")]
        pub fn reset_frame_clock(&self) {
            super::reset_frame_clock();
        }

        #[wasm_bindgen(js_name = "setRenderBackend")]
        pub fn set_render_backend(&self, platform: &str, backend: &str) {
            super::set_render_backend_info(platform, backend);
        }

        #[wasm_bindgen(js_name = "reportPerf")]
        pub fn report_perf(&self, fps_x10: u32, frame_time_us: u32) {
            super::report_perf(fps_x10, frame_time_us);
        }

        #[wasm_bindgen(js_name = "textIsEditing")]
        pub fn text_is_editing(&self) -> bool {
            super::text_is_editing()
        }

        #[wasm_bindgen(js_name = "isScene3dCameraDragging")]
        pub fn is_scene3d_camera_dragging(&self) -> bool {
            super::is_scene3d_camera_dragging()
        }

        #[wasm_bindgen(js_name = "isFreehandStrokeActive")]
        pub fn is_freehand_stroke_active(&self) -> bool {
            super::is_freehand_stroke_active()
        }

        #[wasm_bindgen(js_name = "textInsert")]
        pub fn text_insert(&self, text: &str) -> i32 {
            if super::dispatch_text_insert(text) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "textSetPreedit")]
        pub fn text_set_preedit(&self, text: &str, cursor_utf16: u32) -> i32 {
            if super::dispatch_text_set_preedit(text, cursor_utf16, 0) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "textClearPreedit")]
        pub fn text_clear_preedit(&self) -> i32 {
            if super::dispatch_text_clear_preedit() {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "textKeyAction")]
        pub fn text_key_action(&self, action_code: u32, modifiers: u32) -> i32 {
            if super::dispatch_text_key_action(action_code, modifiers) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "textPointerClick")]
        pub fn text_pointer_click(&self, x: f64, y: f64, click_count: u32, shift: bool) -> i32 {
            let modifiers = if shift { core_state::MOD_SHIFT } else { 0 };
            if super::dispatch_text_pointer_click(x, y, click_count, modifiers) {
                1
            } else {
                0
            }
        }

        #[wasm_bindgen(js_name = "viewport3dRevision")]
        pub fn viewport3d_revision(&self, viewport_id: &str) -> f64 {
            super::viewport3d_revision(viewport_id) as f64
        }

        #[wasm_bindgen(js_name = "viewport3dMeta")]
        pub fn viewport3d_meta(&self, viewport_id: &str) -> Vec<i32> {
            let Some(frame) = super::read_viewport3d_frame(viewport_id) else {
                return vec![0, 0, 0, 0];
            };
            vec![
                frame.width as i32,
                frame.height as i32,
                (frame.revision & 0xffff_ffff) as i32,
                ((frame.revision >> 32) & 0xffff_ffff) as i32,
            ]
        }

        #[wasm_bindgen(js_name = "viewport3dRgba")]
        pub fn viewport3d_rgba(&self, viewport_id: &str) -> js_sys::Uint8Array {
            let Some(frame) = super::read_viewport3d_frame(viewport_id) else {
                return js_sys::Uint8Array::new_with_length(0);
            };
            js_sys::Uint8Array::from(frame.rgba.as_slice())
        }

        #[wasm_bindgen(js_name = "viewport3dGpuPacketRevision")]
        pub fn viewport3d_gpu_packet_revision(&self, viewport_id: &str) -> u64 {
            super::viewport3d_gpu_packet_revision(viewport_id)
        }

        #[wasm_bindgen(js_name = "viewport3dGpuPacket")]
        pub fn viewport3d_gpu_packet(&self, viewport_id: &str) -> js_sys::Uint8Array {
            let Some((_, blob)) = super::read_viewport3d_gpu_packet(viewport_id) else {
                return js_sys::Uint8Array::new_with_length(0);
            };
            js_sys::Uint8Array::from(blob.as_slice())
        }

        #[wasm_bindgen(js_name = "viewport3dStepCpuBake")]
        pub fn viewport3d_step_cpu_bake(&self, viewport_id: &str, max_samples: u32) -> i32 {
            i32::from(super::dispatch_viewport3d_step_cpu_bake(
                viewport_id,
                max_samples,
            ))
        }

        #[wasm_bindgen(js_name = "viewport3dReportGpuProgress")]
        pub fn viewport3d_report_gpu_progress(
            &self,
            viewport_id: &str,
            current: u32,
            total: u32,
            done: i32,
        ) -> i32 {
            i32::from(super::dispatch_viewport3d_report_gpu_progress(
                viewport_id,
                current,
                total,
                done != 0,
            ))
        }

        #[wasm_bindgen(js_name = "viewport3dOrbit")]
        pub fn viewport3d_orbit(&self, viewport_id: &str, dyaw_deg: f64, dpitch_deg: f64) -> i32 {
            i32::from(super::dispatch_viewport3d_orbit(
                viewport_id,
                dyaw_deg,
                dpitch_deg,
            ))
        }

        #[wasm_bindgen(js_name = "viewport3dPan")]
        pub fn viewport3d_pan(&self, viewport_id: &str, dx_norm: f64, dy_norm: f64) -> i32 {
            i32::from(super::dispatch_viewport3d_pan(
                viewport_id,
                dx_norm,
                dy_norm,
            ))
        }

        #[wasm_bindgen(js_name = "viewport3dRoll")]
        pub fn viewport3d_roll(&self, viewport_id: &str, droll_deg: f64) -> i32 {
            i32::from(super::dispatch_viewport3d_roll(viewport_id, droll_deg))
        }

        #[wasm_bindgen(js_name = "viewport3dZoom")]
        pub fn viewport3d_zoom(&self, viewport_id: &str, factor: f64) -> i32 {
            i32::from(super::dispatch_viewport3d_zoom(viewport_id, factor))
        }

        #[wasm_bindgen(js_name = "viewport3dReset")]
        pub fn viewport3d_reset(&self, viewport_id: &str) -> i32 {
            i32::from(super::dispatch_viewport3d_reset(viewport_id))
        }

        #[wasm_bindgen(js_name = "viewport3dResize")]
        pub fn viewport3d_resize(&self, viewport_id: &str, width: u32, height: u32) -> i32 {
            i32::from(super::dispatch_viewport3d_resize(
                viewport_id,
                width,
                height,
            ))
        }

        #[wasm_bindgen(js_name = "viewport3dPointer")]
        pub fn viewport3d_pointer(
            &self,
            viewport_id: &str,
            phase: u32,
            u: f64,
            v: f64,
            button: u32,
            modifiers: u32,
        ) -> i32 {
            i32::from(super::dispatch_viewport3d_pointer(
                viewport_id,
                phase,
                u,
                v,
                button,
                modifiers,
            ))
        }

        #[wasm_bindgen(js_name = "viewport3dClothPacketRevision")]
        pub fn viewport3d_cloth_packet_revision(&self, viewport_id: &str) -> f64 {
            super::viewport3d_cloth_packet_revision(viewport_id) as f64
        }

        #[wasm_bindgen(js_name = "viewport3dClothPacket")]
        pub fn viewport3d_cloth_packet(&self, viewport_id: &str) -> js_sys::Uint8Array {
            let Some((_, blob)) = super::read_viewport3d_cloth_packet(viewport_id) else {
                return js_sys::Uint8Array::new_with_length(0);
            };
            js_sys::Uint8Array::from(blob.as_slice())
        }

        #[wasm_bindgen(js_name = "viewport3dSubmitClothPositions")]
        pub fn viewport3d_submit_cloth_positions(
            &self,
            viewport_id: &str,
            positions_xyz: &[f32],
        ) -> i32 {
            i32::from(super::dispatch_viewport3d_submit_cloth_positions(
                viewport_id,
                positions_xyz,
            ))
        }

        #[wasm_bindgen(js_name = "cardFocus")]
        pub fn card_focus(&self, card_id: &str) -> i32 {
            i32::from(super::dispatch_card_focus(card_id))
        }

        #[wasm_bindgen(js_name = "cardDrag")]
        pub fn card_drag(&self, card_id: &str, dx: f64, dy: f64) -> i32 {
            i32::from(super::dispatch_card_drag(card_id, dx, dy))
        }
    }
}

#[cfg(target_family = "wasm")]
pub use wasm_bridge::MisarinWasmBridge;

#[cfg(test)]
mod perf_bridge_tests {
    use super::*;
    use std::sync::Mutex;

    static PERF_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn display_refresh_hz_change_marks_perf_wake_pending_once() {
        let _guard = PERF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        LIVE_DISPLAY_REFRESH_MHZ.store(0, Ordering::Release);
        PERF_WAKE_PENDING.store(false, Ordering::Release);

        set_display_refresh_hz(Some(120.0));
        assert_eq!(live_display_refresh_hz(), 120.0);
        assert!(
            take_perf_wake_pending(),
            "display refresh rate change must set PERF_WAKE_PENDING"
        );

        // Re-reporting the same refresh rate must stay quiet.
        set_display_refresh_hz(Some(120.0));
        assert!(!take_perf_wake_pending());

        // Clearing back to None also marks perf wake pending.
        set_display_refresh_hz(None);
        assert_eq!(live_display_refresh_hz(), 0.0);
        assert!(take_perf_wake_pending());
    }

    #[test]
    fn presented_fps_expires_after_idle_window_and_tracks_dirty_changes() {
        let _guard = PERF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        LIVE_PRESENTED_FPS.store(0, Ordering::Release);
        LAST_QUEUED_PRESENTED_FPS_X10.store(0, Ordering::Release);
        LIVE_PERF.store(0, Ordering::Release);
        PERF_WAKE_PENDING.store(false, Ordering::Release);

        let t0 = 5_000u64;
        set_presented_fps_at(Some(59.8), t0);
        assert_eq!(live_presented_fps_x10_at(t0), 598);
        assert_eq!(live_presented_fps_x10_at(t0 + PRESENTED_FPS_STALE_MS), 598);
        assert_eq!(
            live_presented_fps_x10_at(t0 + PRESENTED_FPS_STALE_MS + 1),
            0,
            "presented_fps must decay to 0 once older than PRESENTED_FPS_STALE_MS"
        );

        // Invalid / non-positive inputs clear immediately.
        set_presented_fps_at(Some(f64::NAN), t0);
        assert_eq!(live_presented_fps_x10_at(t0), 0);
        set_presented_fps_at(Some(-12.0), t0);
        assert_eq!(live_presented_fps_x10_at(t0), 0);

        // Steady render FPS still wakes via queue_perf_sample when presented_fps changes.
        assert!(queue_perf_sample(600, 16_667));
        assert!(take_perf_wake_pending());
        assert!(!queue_perf_sample(600, 16_667));

        set_presented_fps(Some(58.5));
        assert!(
            queue_perf_sample(600, 16_667),
            "presented_fps change must trigger perf wake even at steady render FPS"
        );
        assert!(take_perf_wake_pending());
        // Steady presented_fps stays quiet on the next 2 Hz beat.
        assert!(!queue_perf_sample(600, 16_667));

        // Resetting presented_fps back to 0 also wakes on the next perf sample.
        set_presented_fps(None);
        assert!(queue_perf_sample(600, 16_667));
        assert!(take_perf_wake_pending());
    }

    #[test]
    fn register_core_clears_presented_fps_and_display_refresh_state() {
        let _guard = PERF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_presented_fps(Some(144.0));
        set_display_refresh_hz(Some(144.0));
        let _ = queue_perf_sample(1440, 6_944);
        assert!(live_presented_fps() > 0.0);
        assert!(live_display_refresh_hz() > 0.0);

        let core = Arc::new(Mutex::new(CoreState::initialize(None)));
        register_core(core);

        assert_eq!(live_presented_fps(), 0.0);
        assert_eq!(live_display_refresh_hz(), 0.0);
        assert_eq!(LAST_QUEUED_PRESENTED_FPS_X10.load(Ordering::Acquire), 0);
        assert!(!take_perf_wake_pending());
    }
}
