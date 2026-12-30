//! Safe Rust canvas, pointer, gesture, HSV, and reference-card dispatch APIs.

use std::sync::atomic::Ordering;
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

use super::*;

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

