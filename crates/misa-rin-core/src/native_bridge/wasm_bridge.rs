//! WebAssembly bridge exports (`globalThis.__misarinBridge`) and WebGPU path-trace packet store.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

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

    #[wasm_bindgen(js_name = "cropRevealRgba")]
    pub fn crop_reveal_rgba(&self, width: u32, height: u32) -> Vec<u8> {
        super::crop_reveal_rgba(width, height).unwrap_or_default()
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

    #[wasm_bindgen(js_name = "viewport3dGpuShader")]
    pub fn viewport3d_gpu_shader(&self, name: &str) -> String {
        use misa_rin_creative::{gpu_pathtracer, handref::garment};
        match name {
            "cloth" => garment::CLOTH_WGSL_SOURCE,
            "pathtrace" => gpu_pathtracer::PATHTRACE,
            "atrous" => gpu_pathtracer::ATROUS,
            "bloom_h" => gpu_pathtracer::BLOOM_H,
            "tonemap" => gpu_pathtracer::TONEMAP,
            _ => "",
        }
        .to_owned()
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

// =============================================================================
// WebAssembly Exports (`canvas.web.js` / `color_wheel.web.js` -> `globalThis.__misarinBridge`)
// =============================================================================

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

static VIEWPORT3D_GPU_PACKETS: OnceLock<RwLock<HashMap<String, (u64, Arc<Vec<u8>>)>>> =
    OnceLock::new();

static NEXT_VIEWPORT3D_GPU_PACKET_REV: AtomicU64 = AtomicU64::new(1);

fn viewport3d_gpu_packet_store() -> &'static RwLock<HashMap<String, (u64, Arc<Vec<u8>>)>> {
    VIEWPORT3D_GPU_PACKETS.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Publish the latest `"MRPT"` v1 binary GPU path-trace scene packet for `viewport_id` (WebGPU).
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
