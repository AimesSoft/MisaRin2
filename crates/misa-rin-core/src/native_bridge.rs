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
#[cfg(target_os = "android")]
mod android_jni;
mod dispatch;
mod ffi_canvas;
mod frame_stats;
#[cfg(any(target_os = "linux", test))]
pub mod gtk_input;
mod overlay_text;
mod process_stats;
mod selection_geometry;
mod viewport3d;
#[cfg(target_family = "wasm")]
pub mod wasm_bridge;

pub use dispatch::*;
pub use ffi_canvas::*;
pub use frame_stats::frame_tick;
pub use overlay_text::*;
pub use selection_geometry::misarin_bridge_selection_geometry;
pub use viewport3d::*;
#[cfg(target_family = "wasm")]
pub use wasm_bridge::{
    MisarinWasmBridge, dispatch_flush_thumbnails, dispatch_viewport3d_report_gpu_progress,
    dispatch_viewport3d_step_cpu_bake, publish_viewport3d_gpu_packet, read_viewport3d_gpu_packet,
    viewport3d_gpu_packet_revision,
};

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

fn crop_reveal_rgba(width: u32, height: u32) -> Option<Vec<u8>> {
    let core = active_core()?;
    let guard = core.lock().unwrap_or_else(|poison| poison.into_inner());
    guard.crop.as_ref()?;
    let doc = guard.active_doc();
    let info = doc.crop_reveal()?;
    if (width, height) != (info.pixel_width, info.pixel_height) {
        return None;
    }
    Some(doc.render_crop_reveal(info))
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
