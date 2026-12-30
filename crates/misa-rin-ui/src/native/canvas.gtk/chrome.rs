use super::gl_crop::canvas_backdrop_css;
use super::{CanvasState, Theme};
use bern_gtk::gtk::{self, cairo, gdk, prelude::*};
use misa_rin_core::native_bridge;
use std::time::Duration;

pub(super) const RULER_SIZE: f64 = 18.0;
pub(super) const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(530);
pub(super) const UI_TOUCH_GUARD_COOLDOWN: Duration = Duration::from_millis(220);
pub(super) const MULTI_FINGER_TAP_MAX_MS: f64 = 260.0;
pub(super) const MULTI_FINGER_TAP_MAX_STAGGER_MS: f64 = 140.0;
pub(super) const MULTI_FINGER_TAP_MAX_TRAVEL_PX: f64 = 14.0;
pub(super) const MULTI_FINGER_TAP_MAX_CENTROID_PX: f64 = 12.0;
pub(super) const MULTI_FINGER_TAP_MAX_SPAN_DELTA_PX: f64 = 10.0;
pub(super) const MULTI_FINGER_TAP_MAX_SCALE_DELTA: f64 = 0.06;
pub(super) const MULTI_FINGER_TAP_MIN_SCALE_SPAN_PX: f64 = 20.0;
pub(super) const MULTI_FINGER_TAP_MAX_ROTATION_RAD: f64 = 0.087266; // ~5 deg
pub(super) const POST_MULTITOUCH_TRANSFORM_COOLDOWN_MS: f64 = 180.0;
pub(super) const SINGLE_TAP_MAX_MS: f64 = 260.0;

#[derive(Clone, Copy)]
pub(super) struct ActiveTouchPoint {
    pub(super) start_x: f64,
    pub(super) start_y: f64,
    pub(super) cur_x: f64,
    pub(super) cur_y: f64,
}
pub(super) const SINGLE_TAP_MAX_TRAVEL_PX: f64 = 20.0;
pub(super) const DOUBLE_TAP_GAP_MAX_MS: f64 = 320.0;
pub(super) const DOUBLE_TAP_MAX_DIST_PX: f64 = 44.0;

pub(super) struct SingleTapCandidate {
    pub(super) seq: gdk::EventSequence,
    pub(super) down_ms: f64,
    pub(super) down_x: f64,
    pub(super) down_y: f64,
    pub(super) max_travel: f64,
    pub(super) paired_tap1: bool,
    pub(super) tap1_committed_undo: bool,
    pub(super) tool: String,
    pub(super) start_pixel_rev: u64,
    pub(super) start_overlay_rev: u64,
}

pub(super) struct PrevSingleTap {
    pub(super) up_ms: f64,
    pub(super) down_x: f64,
    pub(super) down_y: f64,
    pub(super) committed_undo: bool,
}

pub(super) struct PendingTap1Finalize {
    pub(super) up_ms: f64,
    pub(super) down_x: f64,
    pub(super) down_y: f64,
    pub(super) tool: String,
    pub(super) start_pixel_rev: u64,
    pub(super) start_overlay_rev: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TouchGestureAction {
    None,
    Undo,
    Redo,
}

pub(super) fn is_single_tap_undo_skipped_tool(tool: &str) -> bool {
    matches!(
        tool,
        "text" | "curve_pen" | "vector_pen" | "perspective_pen" | "selection"
    )
}

pub(super) fn is_instant_commit_touch_tool(tool: &str) -> bool {
    matches!(tool, "bucket" | "magic_wand")
}

pub(super) fn touch_event_widget_pos(canvas: &gtk::Overlay, ev: &gdk::Event) -> Option<(f64, f64)> {
    let (sx, sy) = ev.position()?;
    let (tx, ty) = canvas
        .native()
        .map(|n| n.surface_transform())
        .unwrap_or((0.0, 0.0));
    let Some(win_root) = canvas.root() else {
        return Some((sx - tx, sy - ty));
    };
    let root_widget: gtk::Widget = win_root.upcast();
    let pt = root_widget.compute_point(
        canvas,
        &gtk::graphene::Point::new((sx - tx) as f32, (sy - ty) as f32),
    )?;
    Some((f64::from(pt.x()), f64::from(pt.y())))
}

pub(super) fn wrap_angle_rad(mut rad: f64) -> f64 {
    while rad > std::f64::consts::PI {
        rad -= std::f64::consts::TAU;
    }
    while rad <= -std::f64::consts::PI {
        rad += std::f64::consts::TAU;
    }
    rad
}

pub(super) fn normalize_gdk_rotation_deg(raw: f64) -> f64 {
    if !raw.is_finite() {
        return 0.0;
    }
    if (0.0..=1.0).contains(&raw) {
        raw * 360.0
    } else if raw.abs() <= std::f64::consts::TAU {
        raw.to_degrees()
    } else {
        raw
    }
}

/// Returns `Some((x, y))` when `(x, y)` lies inside the paint area (excluding
/// the top/left ruler strips and anything outside the widget's bounds).
pub(super) fn hover_pos_in_paint_area(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Option<(f64, f64)> {
    if x >= RULER_SIZE && y >= RULER_SIZE && x < width && y < height {
        Some((x, y))
    } else {
        None
    }
}

pub(super) fn char_idx_to_utf16(s: &str, char_idx: i32) -> u32 {
    if char_idx <= 0 {
        return 0;
    }
    let mut utf16 = 0u32;
    for (idx, ch) in s.chars().enumerate() {
        if idx >= char_idx as usize {
            break;
        }
        utf16 = utf16.saturating_add(ch.len_utf16() as u32);
    }
    utf16
}

pub(super) fn resolve_canvas_filter_tier(
    mode: i64,
    effective_scale: f64,
    cw: u32,
    ch: u32,
    rotation_deg: f64,
) -> u8 {
    if mode == 2 {
        return 0;
    }
    let rot_rem = ((rotation_deg % 90.0) + 90.0) % 90.0;
    let is_orthogonal = rot_rem < 0.05 || rot_rem > 89.95;
    let is_exact_one_to_one = is_orthogonal && (effective_scale - 1.0).abs() < 0.01;
    if mode == 0 && cw.max(ch) <= 512 {
        return 0;
    }
    if effective_scale >= 2.0 {
        return 0;
    }
    if is_exact_one_to_one {
        return 0;
    }
    if effective_scale < 1.0 {
        return 2;
    }
    1
}

// =============================================================================
// Cached HiDPI 18px Studio Rulers & Layered Dirty Scheduling
// =============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CanvasChrome {
    pub(super) backdrop: [u8; 3],
    pub(super) paper_border: [u8; 3],
    pub(super) ruler_bg: [u8; 3],
    pub(super) ruler_border: [u8; 3],
    pub(super) ruler_major: [u8; 3],
    pub(super) ruler_minor: [u8; 3],
    pub(super) ruler_text: [u8; 3],
}

impl CanvasChrome {
    pub(super) fn backdrop_rgb(&self) -> u32 {
        rgb24(self.backdrop)
    }

    pub(super) fn neutral(is_dark: bool) -> Self {
        if is_dark {
            let canvas = (native_bridge::dark_canvas_bg_rgb() & 0xFF) as u8;
            let ruler = (native_bridge::dark_ruler_bg_rgb() & 0xFF) as u8;
            let gray = |v: u8| [v, v, v];
            Self {
                backdrop: gray(canvas),
                paper_border: gray(canvas.saturating_add(46)),
                ruler_bg: gray(ruler),
                ruler_border: gray(ruler.saturating_add(36)),
                ruler_major: gray(ruler.saturating_add(64)),
                ruler_minor: gray(ruler.saturating_add(30)),
                ruler_text: gray(ruler.saturating_add(128)),
            }
        } else {
            Self {
                backdrop: [236, 236, 239],
                paper_border: [188, 188, 198],
                ruler_bg: [229, 229, 233],
                ruler_border: [188, 188, 198],
                ruler_major: [142, 142, 152],
                ruler_minor: [184, 184, 194],
                ruler_text: [82, 82, 92],
            }
        }
    }

    pub(super) fn from_theme(theme: &Theme, widget: &gtk::Widget) -> Self {
        let dark = theme.is_dark();
        let base_bg = if dark {
            [0x1E, 0x1F, 0x25]
        } else {
            [0xF7, 0xF7, 0xFA]
        };
        let canvas_surface = over_rgb(role_rgba(theme, "surface.canvas", widget), base_bg);
        let panel = over_rgb(role_rgba(theme, "surface.panel", widget), canvas_surface);
        let accent = over_rgb(role_rgba(theme, "accent", widget), panel);
        let border = over_rgb(role_rgba(theme, "control.border", widget), panel);
        let text_primary = over_rgb(role_rgba(theme, "text.primary", widget), panel);
        let backdrop = mix_rgb(panel, accent, if dark { 0.06 } else { 0.05 });
        let ruler_bg = mix_rgb(panel, text_primary, if dark { 0.12 } else { 0.07 });
        let ruler_text = over_rgb(role_rgba(theme, "text.secondary", widget), ruler_bg);
        let paper_border = mix_rgb(border, ruler_text, 0.15);
        Self {
            backdrop,
            paper_border,
            ruler_bg,
            ruler_border: paper_border,
            ruler_major: mix_rgb(ruler_bg, ruler_text, 0.55),
            ruler_minor: mix_rgb(ruler_bg, paper_border, 0.82),
            ruler_text,
        }
    }
}

fn rgb24(rgb: [u8; 3]) -> u32 {
    ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32
}

fn role_rgba(theme: &Theme, role: &'static str, widget: &gtk::Widget) -> ([u8; 3], f32) {
    let color = theme.role(role, widget);
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        [
            channel(color.red()),
            channel(color.green()),
            channel(color.blue()),
        ],
        color.alpha().clamp(0.0, 1.0),
    )
}

fn over_rgb(fg: ([u8; 3], f32), bg: [u8; 3]) -> [u8; 3] {
    mix_rgb(bg, fg.0, fg.1)
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(a[0], b[0]),
        channel(a[1], b[1]),
        channel(a[2], b[2]),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TopRulerKey {
    pub(super) width: i32,
    pub(super) scale: i32,
    pub(super) zoom_bits: u64,
    pub(super) pan_x_bits: u64,
    pub(super) canvas_w: u32,
    pub(super) mirror: bool,
    pub(super) is_dark: bool,
    pub(super) chrome: CanvasChrome,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct LeftRulerKey {
    pub(super) height: i32,
    pub(super) scale: i32,
    pub(super) zoom_bits: u64,
    pub(super) pan_y_bits: u64,
    pub(super) canvas_h: u32,
    pub(super) is_dark: bool,
    pub(super) chrome: CanvasChrome,
}

#[derive(Default)]
pub(super) struct RulerCache {
    pub(super) top_key: Option<TopRulerKey>,
    pub(super) top_surface: Option<cairo::ImageSurface>,
    pub(super) left_key: Option<LeftRulerKey>,
    pub(super) left_surface: Option<cairo::ImageSurface>,
}

impl RulerCache {
    pub(super) fn invalidate(&mut self) {
        self.top_key = None;
        self.left_key = None;
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct SyncDirty {
    pub(super) canvas: bool,
    pub(super) overlay: bool,
    pub(super) rulers: bool,
    pub(super) backdrop: bool,
}

impl SyncDirty {
    pub(super) const ALL: Self = Self {
        canvas: true,
        overlay: true,
        rulers: true,
        backdrop: true,
    };

    pub(super) fn merge(&mut self, other: Self) {
        self.canvas |= other.canvas;
        self.overlay |= other.overlay;
        self.rulers |= other.rulers;
        self.backdrop |= other.backdrop;
    }

    pub(super) fn any(self) -> bool {
        self.canvas || self.overlay || self.rulers || self.backdrop
    }
}

#[derive(Clone)]
pub(super) struct CanvasWidgets {
    pub(super) root: gtk::Overlay,
    pub(super) backdrop_css: gtk::CssProvider,
    pub(super) backdrop_class: String,
    pub(super) gl_area: gtk::GLArea,
    pub(super) fallback_area: gtk::DrawingArea,
    pub(super) overlay_area: gtk::DrawingArea,
    pub(super) top_ruler: gtk::DrawingArea,
    pub(super) left_ruler: gtk::DrawingArea,
}

impl CanvasWidgets {
    pub(super) fn width(&self) -> i32 {
        self.root.width()
    }

    pub(super) fn height(&self) -> i32 {
        self.root.height()
    }

    pub(super) fn scale_factor(&self) -> i32 {
        self.root.scale_factor()
    }

    pub(super) fn grab_focus(&self) -> bool {
        self.root.grab_focus()
    }

    pub(super) fn set_backdrop_color(&self, rgb: u32, is_dark: bool) {
        self.backdrop_css.load_from_string(&canvas_backdrop_css(
            &self.backdrop_class,
            rgb,
            is_dark,
        ));
    }

    pub(super) fn switch_to_cairo_fallback(&self) {
        self.gl_area.set_visible(false);
        self.fallback_area.set_visible(true);
        self.fallback_area.queue_draw();
    }

    pub(super) fn switch_to_gl(&self) {
        self.gl_area.set_visible(true);
        self.fallback_area.set_visible(false);
        self.gl_area.queue_render();
    }

    /// Flush only the layers that actually became dirty this frame.
    /// In steady-state painting without vector overlays, `overlay_area` stays hidden
    /// (`set_visible(false)`) and only `gl_area.queue_render()` runs.
    pub(super) fn apply_dirty(&self, st: &mut CanvasState) {
        let has_overlay = st.has_vector_overlay();
        if self.overlay_area.is_visible() != has_overlay {
            self.overlay_area.set_visible(has_overlay);
            if has_overlay {
                st.pending_dirty.overlay = true;
            }
        }
        if st.gl_active
            && (st.pending_dirty.canvas || st.pending_dirty.overlay || st.pending_dirty.rulers)
        {
            let rw = self.root.width();
            let rh = self.root.height();
            if rw >= 1 && rh >= 1 {
                st.update_gl_area_geometry(self, rw, rh);
            }
        }
        let d = std::mem::take(&mut st.pending_dirty);
        if d.backdrop {
            self.set_backdrop_color(st.chrome.backdrop_rgb(), st.is_dark);
            self.root.queue_draw();
            if !st.gl_active {
                self.fallback_area.queue_draw();
            }
        }
        if d.canvas {
            if st.gl_active {
                self.gl_area.queue_render();
            } else {
                self.fallback_area.queue_draw();
            }
        }
        if d.overlay && has_overlay {
            self.overlay_area.queue_draw();
        }
        if d.rulers {
            self.top_ruler.queue_draw();
            self.left_ruler.queue_draw();
        }
    }
}

pub(super) fn report_gtk_render_backend(
    widget: &impl IsA<gtk::Widget>,
    gl_label: Option<&str>,
    fallback_reason: Option<&str>,
) {
    let gsk_env = std::env::var("GSK_RENDERER")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let renderer_name = widget
        .native()
        .and_then(|n| n.renderer())
        .map(|r| r.type_().name().to_string());
    let primary = if let Some(gl) = gl_label {
        gl.to_string()
    } else if let Some(reason) = fallback_reason {
        format!("Cairo (GL fallback: {reason})")
    } else {
        "Cairo".to_string()
    };
    let backend = match (renderer_name, gsk_env) {
        (Some(name), Some(env)) => format!("{primary} · {name} (GSK_RENDERER={env})"),
        (Some(name), None) => format!("{primary} · {name}"),
        (None, Some(env)) => format!("{primary} · GSK_RENDERER={env}"),
        (None, None) => primary,
    };
    native_bridge::set_render_backend_info("Linux", &backend);
}

// Helper: exact GTK4 `GtkGestureStylus` (`stylus_only = true`) predicate.
// GTK4 stores widget controllers via `g_list_prepend` (LIFO), so `GestureDrag`
// added after `GestureStylus` runs BEFORE `GestureStylus::down` on the same
// `GDK_BUTTON_PRESS`. Filtering by `ev.device_tool().is_some()` keeps stylus
// and mouse/touch controllers strictly mutually exclusive regardless of order.
pub(super) fn controller_event_is_stylus(ctrl: &impl IsA<gtk::EventController>) -> bool {
    ctrl.current_event()
        .is_some_and(|ev| ev.device_tool().is_some())
}
pub(super) fn controller_event_button(ctrl: &impl IsA<gtk::EventController>) -> u32 {
    ctrl.current_event()
        .and_then(|ev| ev.downcast::<gdk::ButtonEvent>().ok())
        .map(|b| b.button())
        .unwrap_or(1)
}
