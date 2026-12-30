//! C ABI FFI exports for canvas, pointer, gesture, overlay, perf, text IME, and reference cards.

use super::*;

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

/// Copy the off-page crop preview once per source revision, in straight RGBA8.
#[unsafe(no_mangle)]
pub extern "C" fn misarin_bridge_crop_reveal_rgba(
    out_buf: *mut u8,
    buf_len: usize,
    width: u32,
    height: u32,
) -> i32 {
    if out_buf.is_null() {
        return 0;
    }
    let Some(bytes) = crop_reveal_rgba(width, height) else {
        return 0;
    };
    if buf_len < bytes.len() {
        return 0;
    }
    // SAFETY: the caller provided space for at least bytes.len() bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, bytes.len()) };
    1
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

/// The legacy status and size negotiation apply. On success each rectangle
/// is [x,y,width,height], followed in order by its tightly packed BGRA pixels
/// in out_buf. Metadata and bytes belong to a single preview transaction.
///
/// # Safety
/// Supply disjoint writable buffers for buf_len bytes and rect_capacity
/// four-u32 rectangles, plus one aligned scalar per output pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn misarin_bridge_pull_dirty_bgra_regions(
    out_buf: *mut u8,
    buf_len: usize,
    out_w: *mut u32,
    out_h: *mut u32,
    rectangles: *mut u32,
    rect_capacity: usize,
    out_count: *mut u32,
    out_pixel_rev: *mut u64,
) -> i32 {
    if rectangles.is_null()
        || rect_capacity == 0
        || out_w.is_null()
        || out_h.is_null()
        || out_count.is_null()
        || out_pixel_rev.is_null()
    {
        return 0;
    }
    let Some(core) = active_core() else {
        return 0;
    };
    let mut guard = core.lock().unwrap_or_else(|e| e.into_inner());
    guard.flush_pending_scene3d_interactive_render();
    let rev = current_pixel_revision();
    // SAFETY: the host supplies the aligned, disjoint output spans above.
    let rects =
        unsafe { std::slice::from_raw_parts_mut(rectangles.cast::<[u32; 4]>(), rect_capacity) };
    let output = if out_buf.is_null() || buf_len == 0 {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts_mut(out_buf, buf_len) })
    };
    let (status, w, h, n) = guard.write_canvas_regions(output, rects);
    unsafe {
        *out_w = w;
        *out_h = h;
        *out_count = n as u32;
        *out_pixel_rev = rev;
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
