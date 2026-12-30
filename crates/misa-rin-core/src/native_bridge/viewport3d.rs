//! Zero-copy 3D viewport frame store, WebGPU cloth packet store, floating card bridge,
//! and their C ABI FFI exports.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use super::*;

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
    prepare_viewport3d_rgba(viewport_id, width, height, rgba)
        .map_or(0, PreparedViewport3dFrame::publish)
}

/// Complete pixel conversion before locking a worker queue or validating a scene generation.
pub(crate) struct PreparedViewport3dFrame {
    key: String,
    frame: Viewport3dFrame,
}

pub(crate) fn prepare_viewport3d_rgba(
    viewport_id: &str,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Option<PreparedViewport3dFrame> {
    let key = viewport_id.trim();
    if key.is_empty()
        || width == 0
        || height == 0
        || rgba.len()
            != (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4)
    {
        return None;
    }
    let bgra = rgba_to_bgra_premul(&rgba);
    Some(PreparedViewport3dFrame {
        key: key.to_owned(),
        frame: Viewport3dFrame {
            width,
            height,
            revision: 0,
            rgba: Arc::new(rgba),
            bgra_premul: Arc::new(bgra),
        },
    })
}

impl PreparedViewport3dFrame {
    pub(crate) fn publish(mut self) -> u64 {
        let mut store = viewport3d_store()
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        // Issue the revision in publication order, even with concurrent writers.
        let rev = NEXT_VIEWPORT3D_REV.fetch_add(1, Ordering::AcqRel);
        self.frame.revision = rev;
        let previous = store.insert(self.key, self.frame);
        drop(store);
        drop(previous);
        rev
    }
}

/// Remove a closed 3D viewport from the zero-copy frame store.
pub fn remove_viewport3d(viewport_id: &str) {
    let key = viewport_id.trim();
    if key.is_empty() {
        return;
    }
    invalidate_viewport3d_cloth_packet(key);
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

/// Reject in-flight WebGPU readbacks as soon as their input state is obsolete.
pub fn invalidate_viewport3d_cloth_packet(viewport_id: &str) {
    if let Some(store) = VIEWPORT3D_CLOTH_PACKETS.get() {
        store
            .write()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(viewport_id.trim());
    }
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
