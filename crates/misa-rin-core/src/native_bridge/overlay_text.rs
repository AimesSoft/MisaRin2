//! Canvas overlay snapshot/JSON serialization and IME text-editing bridge APIs.

use super::*;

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

pub(super) fn overlay_json_with_selection(include_polygons: bool) -> String {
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

