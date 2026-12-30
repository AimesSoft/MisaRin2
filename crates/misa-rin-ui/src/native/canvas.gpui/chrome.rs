use super::Theme;
use super::compositor::GpuFrame;
use bern_gpui::gpui::{self, Bounds, Corners, Pixels, Window, point, px, size};
use misa_rin_core::native_bridge;
use std::cell::RefCell;
use std::time::Instant;

/// Resolved chrome colors for the painter viewport and its rulers.
///
/// When system dynamic color is disabled these reproduce the historical
/// neutral grayscale formula exactly. When enabled they follow the active
/// Bern theme roles so the canvas stage matches the surrounding shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    pub(super) fn paper_border_rgb(&self) -> u32 {
        rgb24(self.paper_border)
    }

    pub(super) fn neutral(is_dark: bool) -> Self {
        if is_dark {
            let canvas = (native_bridge::dark_canvas_bg_rgb() & 0xFF) as u8;
            let ruler = (native_bridge::dark_ruler_bg_rgb() & 0xFF) as u8;
            let border = canvas.saturating_add(46);
            let gray = |v: u8| [v, v, v];
            Self {
                backdrop: gray(canvas),
                paper_border: gray(border),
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

    pub(super) fn from_theme(theme: &Theme) -> Self {
        let dark = theme.dark;
        let base_bg = if dark {
            [0x1E, 0x1F, 0x25]
        } else {
            [0xF7, 0xF7, 0xFA]
        };
        let canvas_surface = over_rgb(rgba_components(theme.surface), base_bg);
        let surface_text_primary = over_rgb(rgba_components(theme.text_primary), canvas_surface);
        // GPUI's generated Theme exposes the core roles only; approximate the
        // elevated panel color used by the surrounding chrome.
        let panel = mix_rgb(
            canvas_surface,
            surface_text_primary,
            if dark { 0.06 } else { 0.045 },
        );
        let accent = over_rgb(rgba_components(theme.accent), panel);
        let border = over_rgb(rgba_components(theme.border), panel);
        let text_primary = over_rgb(rgba_components(theme.text_primary), panel);
        // The raw canvas role is the window background (near black in dark
        // dynamic palettes). Build a slightly tinted canvas from the panel
        // tone, and keep rulers one visible elevation step lighter/darker.
        let backdrop = mix_rgb(panel, accent, if dark { 0.06 } else { 0.05 });
        let ruler_bg = mix_rgb(panel, text_primary, if dark { 0.12 } else { 0.07 });
        let text_secondary = over_rgb(rgba_components(theme.text_secondary), ruler_bg);
        let paper_border = mix_rgb(border, text_secondary, 0.15);
        let ruler_major = mix_rgb(ruler_bg, text_secondary, 0.55);
        let ruler_minor = mix_rgb(ruler_bg, paper_border, 0.82);
        Self {
            backdrop,
            paper_border,
            ruler_bg,
            ruler_border: paper_border,
            ruler_major,
            ruler_minor,
            ruler_text: text_secondary,
        }
    }
}

fn rgb24(rgb: [u8; 3]) -> u32 {
    ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32
}

fn rgba_components(color: gpui::Rgba) -> ([u8; 3], f32) {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        [channel(color.r), channel(color.g), channel(color.b)],
        color.a.clamp(0.0, 1.0),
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

fn packed_rgb_color(rgb: u32) -> gpui::Hsla {
    let channel = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    gpui::Rgba {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
    .into()
}

fn scale_rgb_shifts(rgb: u32, keep1: u32, keep2: u32) -> u32 {
    let scale = |shift: u32| {
        let c = (rgb >> shift) & 0xFF;
        ((c * keep1) >> 8) * keep2 >> 8
    };
    (scale(16) << 16) | (scale(8) << 8) | scale(0)
}

fn paint_gpu_rect(
    window: &mut Window,
    origin: gpui::Point<Pixels>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: gpui::Hsla,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let bounds = Bounds::new(
        point(origin.x + px(x), origin.y + px(y)),
        size(px(w), px(h)),
    );
    window.paint_quad(gpui::fill(bounds, color));
}

pub(super) fn paint_gpu_frame(
    frame: GpuFrame,
    paint_bounds: Bounds<Pixels>,
    window: &mut Window,
) -> bool {
    let GpuFrame {
        image,
        nearest,
        x,
        y,
        w,
        h,
        backdrop_rgb,
        paper_border_rgb,
        is_dark,
    } = frame;
    let origin = paint_bounds.origin;
    window.paint_quad(gpui::fill(paint_bounds, packed_rgb_color(backdrop_rgb)));

    // Two-step paper shadow, matching the CPU compositor's constants.
    let keep1 = if is_dark { 199 } else { 240 };
    let keep2 = if is_dark { 168 } else { 230 };
    let shadow1 = scale_rgb_shifts(backdrop_rgb, keep1, 256);
    let shadow2 = scale_rgb_shifts(backdrop_rgb, keep1, keep2);
    paint_gpu_rect(
        window,
        origin,
        x - 4.0,
        y - 4.0 + 2.5,
        w + 8.0,
        h + 8.0,
        packed_rgb_color(shadow1),
    );
    paint_gpu_rect(
        window,
        origin,
        x - 1.5,
        y - 1.5 + 1.25,
        w + 3.0,
        h + 3.0,
        packed_rgb_color(shadow2),
    );

    let image_bounds = Bounds::new(
        point(origin.x + px(x), origin.y + px(y)),
        size(px(w), px(h)),
    );
    let painted = if nearest {
        window.paint_image_nearest(
            image_bounds,
            image_bounds,
            Corners::default(),
            image,
            0,
            false,
        )
    } else {
        window.paint_image(
            image_bounds,
            image_bounds,
            Corners::default(),
            image,
            0,
            false,
        )
    };
    if painted.is_err() {
        return false;
    }

    let border_color = packed_rgb_color(paper_border_rgb);
    paint_gpu_rect(window, origin, x - 0.5, y - 0.5, 1.0, h + 1.0, border_color);
    paint_gpu_rect(
        window,
        origin,
        x + w - 0.5,
        y - 0.5,
        1.0,
        h + 1.0,
        border_color,
    );
    paint_gpu_rect(window, origin, x - 0.5, y - 0.5, w + 1.0, 1.0, border_color);
    paint_gpu_rect(
        window,
        origin,
        x - 0.5,
        y + h - 0.5,
        w + 1.0,
        1.0,
        border_color,
    );
    true
}

fn parse_env_flag(value: Option<&std::ffi::OsStr>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let Some(text) = value.to_str() else {
        return true;
    };
    let trimmed = text.trim();
    !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("0")
        && !trimmed.eq_ignore_ascii_case("false")
        && !trimmed.eq_ignore_ascii_case("off")
        && !trimmed.eq_ignore_ascii_case("no")
}

pub(super) fn active_drawing_gpu_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| parse_env_flag(std::env::var_os("MISA_GPU_ACTIVE_DRAW").as_deref()))
}

const FRAME_PROFILE_MAX_GAP_US: u64 = 1_000_000;

#[derive(Default)]
struct FrameProfileState {
    last_paint: Option<Instant>,
    frames: u64,
    gap_samples: u64,
    gap_us: u64,
    paint_us: u64,
    sync_us: u64,
    compositor_us: u64,
    overlay_us: u64,
}

pub(super) fn frame_profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| parse_env_flag(std::env::var_os("MISA_FRAME_PROFILE").as_deref()))
}

pub(super) fn frame_profile_record(
    paint_us: u64,
    sync_us: u64,
    compositor_us: u64,
    overlay_us: u64,
    frame_start: Instant,
) {
    thread_local! {
        static PROFILE: RefCell<FrameProfileState> = RefCell::new(FrameProfileState::default());
    }
    PROFILE.with(|cell| {
        let mut p = cell.borrow_mut();
        if let Some(last) = p.last_paint {
            let gap_us = frame_start.saturating_duration_since(last).as_micros() as u64;
            // Skip >1000 ms idle gaps so paused windows never skew active frame cadence.
            if gap_us <= FRAME_PROFILE_MAX_GAP_US {
                p.gap_us += gap_us;
                p.gap_samples += 1;
            }
        }
        p.last_paint = Some(frame_start);
        p.paint_us += paint_us;
        p.sync_us += sync_us;
        p.compositor_us += compositor_us;
        p.overlay_us += overlay_us;
        p.frames += 1;
        if p.frames >= 240 {
            let n = p.frames;
            let gap_ms = if p.gap_samples > 0 {
                p.gap_us as f64 / p.gap_samples as f64 / 1000.0
            } else {
                0.0
            };
            let fps = if p.gap_samples > 0 && p.gap_us > 0 {
                p.gap_samples as f64 * 1_000_000.0 / p.gap_us as f64
            } else {
                0.0
            };
            eprintln!(
                "[MISA_FRAME_PROFILE] frames={} gap_ms={:.2} paint_ms={:.2} sync_ms={:.2} compositor_ms={:.2} overlay_ms={:.2} fps={:.1}",
                n,
                gap_ms,
                p.paint_us as f64 / n as f64 / 1000.0,
                p.sync_us as f64 / n as f64 / 1000.0,
                p.compositor_us as f64 / n as f64 / 1000.0,
                p.overlay_us as f64 / n as f64 / 1000.0,
                fps,
            );
            p.frames = 0;
            p.gap_samples = 0;
            p.gap_us = 0;
            p.paint_us = 0;
            p.sync_us = 0;
            p.compositor_us = 0;
            p.overlay_us = 0;
        }
    });
}
