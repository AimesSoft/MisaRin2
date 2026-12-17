// Cropped GLArea viewport geometry, Wayland fractional-scaling framebuffer/DPR
// resolution, and per-instance backdrop CSS helpers for the GTK 4 canvas.

use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_CANVAS_BACKDROP_ID: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_canvas_backdrop_class() -> String {
    format!(
        "misarin-canvas-backdrop-{}",
        NEXT_CANVAS_BACKDROP_ID.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) fn canvas_backdrop_rgb(rgb: u32, is_dark: bool) -> (u8, u8, u8) {
    if is_dark {
        let g = (rgb & 0xFF) as u8;
        (g, g, g)
    } else {
        (236, 236, 239)
    }
}

pub(super) fn canvas_backdrop_css(class_name: &str, rgb: u32, is_dark: bool) -> String {
    let (r, g, b) = canvas_backdrop_rgb(rgb, is_dark);
    format!(".{class_name} {{ background-color: rgb({r}, {g}, {b}); }}")
}

/// Resolve the GLArea framebuffer pixel dimensions and effective DPR.
/// Prefers the exact framebuffer dimensions reported by `GLArea::connect_resize`
/// (`gl_fb_w` / `gl_fb_h`) so Wayland fractional scales (125% / 150% / 175%)
/// keep `glViewport`, `u_viewSizePx`, `u_dpr`, and pointer coordinates aligned;
/// falls back to `area * scale_factor` only before the first resize callback.
pub(super) fn resolve_gl_framebuffer_and_dpr(
    area_w: i32,
    area_h: i32,
    gl_fb_w: i32,
    gl_fb_h: i32,
    scale_factor: i32,
) -> (i32, i32, f64, f64) {
    let aw = area_w.max(1);
    let ah = area_h.max(1);
    let scale = scale_factor.max(1);
    let fb_w = if gl_fb_w > 0 {
        gl_fb_w
    } else {
        aw.saturating_mul(scale)
    };
    let fb_h = if gl_fb_h > 0 {
        gl_fb_h
    } else {
        ah.saturating_mul(scale)
    };
    let dpr_x = (fb_w as f64 / aw as f64).max(0.5);
    let dpr_y = (fb_h as f64 / ah as f64).max(0.5);
    (fb_w, fb_h, dpr_x, dpr_y)
}

/// Compute the minimal logical `(x, y, w, h)` rectangle within the paintable
/// viewport `[ruler_size..vw, ruler_size..vh]` that covers the visible paper
/// (including its drop shadow margin) and any active GPU-drawn cursor.
///
/// The paper+shadow bounding box is intersected with the paintable viewport
/// first so a completely offscreen canvas does not stretch a visible cursor
/// crop all the way back to the viewport edge.
pub(super) fn desired_gl_area_rect(
    vw: i32,
    vh: i32,
    ruler_size: f64,
    paper_corners: [(f64, f64); 4],
    cursor_pos: (f32, f32),
    cursor_radius: f32,
    cursor_kind: f32,
) -> (i32, i32, i32, i32) {
    let r = ruler_size as i32;
    if vw <= r + 1 || vh <= r + 1 {
        return (r, r, 1, 1);
    }
    let vwf = vw as f64;
    let vhf = vh as f64;

    let mut min_x = paper_corners[0].0;
    let mut max_x = paper_corners[0].0;
    let mut min_y = paper_corners[0].1;
    let mut max_y = paper_corners[0].1;
    for &(x, y) in paper_corners.iter().skip(1) {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let margin = 8.0;
    let px0 = (min_x - margin).max(ruler_size);
    let py0 = (min_y - margin).max(ruler_size);
    let px1 = (max_x + margin).min(vwf);
    let py1 = (max_y + margin).min(vhf);
    let paper_visible = px1 > px0 && py1 > py0;

    let cursor_rect = if cursor_kind > 0.5 {
        let ext: f64 = if cursor_kind < 1.5 {
            (cursor_radius + 4.0) as f64
        } else {
            15.0
        };
        let cx = cursor_pos.0 as f64;
        let cy = cursor_pos.1 as f64;
        let ix0 = (cx - ext).max(ruler_size);
        let iy0 = (cy - ext).max(ruler_size);
        let ix1 = (cx + ext).min(vwf);
        let iy1 = (cy + ext).min(vhf);
        if ix1 > ix0 && iy1 > iy0 {
            Some((ix0, iy0, ix1, iy1))
        } else {
            None
        }
    } else {
        None
    };

    let (x0, y0, x1, y1) = match (paper_visible, cursor_rect) {
        (true, Some((cx0, cy0, cx1, cy1))) => (
            px0.min(cx0),
            py0.min(cy0),
            px1.max(cx1),
            py1.max(cy1),
        ),
        (true, None) => (px0, py0, px1, py1),
        (false, Some((cx0, cy0, cx1, cy1))) => (cx0, cy0, cx1, cy1),
        (false, None) => return (r, r, 1, 1),
    };

    let x = (x0.floor() as i32).clamp(r, vw - 1);
    let y = (y0.floor() as i32).clamp(r, vh - 1);
    let x1 = (x1.ceil() as i32).clamp(x + 1, vw);
    let y1 = (y1.ceil() as i32).clamp(y + 1, vh);
    (x, y, (x1 - x).max(1), (y1 - y).max(1))
}

#[cfg(test)]
mod gl_area_crop_tests {
    use super::super::{CanvasState, OverlayData, RULER_SIZE};
    use super::resolve_gl_framebuffer_and_dpr;

    fn state_with_canvas(width: u32, height: u32) -> CanvasState {
        let mut state = CanvasState::new();
        state.canvas_width = width;
        state.canvas_height = height;
        state.zoom = 1.0;
        state.pan_x = 0.0;
        state.pan_y = 0.0;
        state.rotation_deg = 0.0;
        state.mirror_preview = false;
        state
    }

    #[test]
    fn zoomed_out_canvas_crops_to_paper_and_shadow_margin() {
        let mut state = state_with_canvas(3840, 2160);
        state.zoom = 0.15;
        let (x, y, w, h) = state.desired_gl_area_rect(1353, 863);
        assert_eq!((x, y, w, h), (389, 270, 593, 341));
        assert!(x >= RULER_SIZE as i32);
        assert!(y >= RULER_SIZE as i32);
        assert!(w < 1353 && h < 863);
    }

    #[test]
    fn oversized_canvas_uses_full_paintable_region() {
        let state = state_with_canvas(3840, 2160);
        assert_eq!(state.desired_gl_area_rect(800, 600), (18, 18, 782, 582));
    }

    #[test]
    fn rotation_and_mirror_keep_paper_inside_crop() {
        let mut state = state_with_canvas(400, 300);
        assert_eq!(state.desired_gl_area_rect(1353, 863), (477, 282, 417, 317));

        state.mirror_preview = true;
        assert_eq!(state.desired_gl_area_rect(1353, 863), (477, 282, 417, 317));

        state.mirror_preview = false;
        state.rotation_deg = 90.0;
        assert_eq!(state.desired_gl_area_rect(1353, 863), (527, 232, 317, 417));

        state.rotation_deg = 45.0;
        assert_eq!(state.desired_gl_area_rect(1353, 863), (430, 185, 511, 511));
    }

    #[test]
    fn cursor_outside_paper_expands_crop_but_fully_ruler_cursor_does_not() {
        let mut state = state_with_canvas(400, 300);
        state.overlay = OverlayData::parse_json(r#"{"cursor_kind":"crosshair"}"#);
        state.hover_view_pos = Some((650.0, 750.0));
        assert_eq!(state.desired_gl_area_rect(1353, 863), (477, 282, 417, 483));

        // Crosshair extends 15px; at x=2 its right edge is still inside the ruler strip.
        state.hover_view_pos = Some((2.0, 400.0));
        assert_eq!(state.desired_gl_area_rect(1353, 863), (477, 282, 417, 317));

        // At x=16 the crosshair overlaps the paintable area, so the crop must include
        // the visible clipped part instead of dropping it because its center is in the ruler.
        state.hover_view_pos = Some((16.0, 400.0));
        assert_eq!(state.desired_gl_area_rect(1353, 863), (18, 282, 876, 317));
    }

    #[test]
    fn offscreen_canvas_or_tiny_viewport_falls_back_to_minimal_rect() {
        let mut state = state_with_canvas(400, 300);
        state.pan_x = -1000.0;
        assert_eq!(state.desired_gl_area_rect(1353, 863), (18, 18, 1, 1));

        let state = state_with_canvas(400, 300);
        assert_eq!(state.desired_gl_area_rect(19, 100), (18, 18, 1, 1));
        assert_eq!(state.desired_gl_area_rect(18, 18), (18, 18, 1, 1));
    }

    #[test]
    fn offscreen_canvas_with_visible_cursor_crops_only_cursor_bounds() {
        let mut state = state_with_canvas(400, 300);
        state.pan_x = -1000.0;
        state.overlay = OverlayData::parse_json(r#"{"cursor_kind":"crosshair"}"#);
        state.hover_view_pos = Some((650.0, 400.0));

        // Canvas is completely offscreen to the left; crop must only wrap the 30x30
        // crosshair bounds instead of stretching from x=18 to x=665.
        assert_eq!(state.desired_gl_area_rect(1353, 863), (635, 385, 30, 30));

        // Cursor partially overlapping the top ruler is clipped to the paintable area.
        state.hover_view_pos = Some((650.0, 22.0));
        assert_eq!(state.desired_gl_area_rect(1353, 863), (635, 18, 30, 19));
    }

    #[test]
    fn fractional_scale_dpr_uses_reported_gl_framebuffer_size() {
        // Wayland 150% fractional scale: GTK reports integer scale_factor=2, while
        // GLArea::connect_resize reports exact 1.5x framebuffer dimensions.
        let (fb_w, fb_h, dpr_x, dpr_y) = resolve_gl_framebuffer_and_dpr(400, 300, 600, 450, 2);
        assert_eq!((fb_w, fb_h), (600, 450));
        assert!((dpr_x - 1.5).abs() < 1e-9);
        assert!((dpr_y - 1.5).abs() < 1e-9);

        // Wayland 125% fractional scale.
        let (fb_w, fb_h, dpr_x, dpr_y) = resolve_gl_framebuffer_and_dpr(400, 300, 500, 375, 2);
        assert_eq!((fb_w, fb_h), (500, 375));
        assert!((dpr_x - 1.25).abs() < 1e-9);
        assert!((dpr_y - 1.25).abs() < 1e-9);

        // Before the first resize callback (gl_fb_w/h == 0), fall back to area * scale.
        let (fb_w, fb_h, dpr_x, dpr_y) = resolve_gl_framebuffer_and_dpr(400, 300, 0, 0, 2);
        assert_eq!((fb_w, fb_h), (800, 600));
        assert!((dpr_x - 2.0).abs() < 1e-9);
        assert!((dpr_y - 2.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;

    #[test]
    fn backdrop_class_is_unique_per_canvas_instance() {
        let first = next_canvas_backdrop_class();
        let second = next_canvas_backdrop_class();
        assert_ne!(first, second);
        assert!(first.starts_with("misarin-canvas-backdrop-"));
    }

    #[test]
    fn backdrop_css_uses_theme_and_canvas_color_with_its_class() {
        let dark = canvas_backdrop_css("misarin-canvas-backdrop-7", 0x123456, true);
        assert!(dark.contains(".misarin-canvas-backdrop-7 {"));
        assert!(dark.contains("rgb(86, 86, 86)"));

        let light = canvas_backdrop_css("misarin-canvas-backdrop-8", 0x123456, false);
        assert!(light.contains(".misarin-canvas-backdrop-8 {"));
        assert!(light.contains("rgb(236, 236, 239)"));
    }
}
