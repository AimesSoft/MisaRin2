//! Cross-platform canvas chrome color pre-compositing & derivation.
//!
//! All seven native canvas backends (`gpui`, `gtk`, `qt`, `winui3`, `swiftui`,
//! `compose`, `web`) implement this exact alpha pre-compositing and derivation
//! pipeline so semi-transparent theme roles (such as GTK `control.border` at
//! alpha 0.15, SwiftUI `Color.secondary` / `separatorColor`, Qt translucent
//! strokes, or WinUI 3 `ControlStrokeColorDefault`) never blow out into pure
//! white or pure black when converted to opaque canvas/ruler colors.

/// Opaque 8-bit sRGB triplet `[r, g, b]`.
pub type Rgb = [u8; 3];

/// sRGB color with normalized `[0.0, 1.0]` alpha channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RgbaColor {
    pub rgb: Rgb,
    pub alpha: f32,
}

impl RgbaColor {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            rgb: [r, g, b],
            alpha: 1.0,
        }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, alpha: f32) -> Self {
        Self {
            rgb: [r, g, b],
            alpha,
        }
    }
}

/// Semantic theme role inputs for deriving [`CanvasChrome`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasChromeThemeInput {
    pub dark: bool,
    pub surface_canvas: RgbaColor,
    /// Explicit `surface.panel` role when exposed by the backend. When `None`
    /// (GPUI backend), `panel` is derived from `canvas_surface` and
    /// `text_primary`.
    pub surface_panel: Option<RgbaColor>,
    pub accent: RgbaColor,
    pub control_border: RgbaColor,
    pub text_primary: RgbaColor,
    pub text_secondary: RgbaColor,
}

/// Resolved opaque RGB colors for the canvas backdrop, paper border, and rulers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasChrome {
    pub backdrop: Rgb,
    pub paper_border: Rgb,
    pub ruler_bg: Rgb,
    pub ruler_border: Rgb,
    pub ruler_major: Rgb,
    pub ruler_minor: Rgb,
    pub ruler_text: Rgb,
}

/// Linear channel interpolation in 8-bit sRGB space: `round(a + (b - a) * t)`.
pub fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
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

/// Porter-Duff source-over compositing of a semi-transparent foreground color
/// onto an opaque background color.
pub fn over_rgb(fg: RgbaColor, bg: Rgb) -> Rgb {
    mix_rgb(bg, fg.rgb, fg.alpha)
}

/// Default opaque dark/light base backdrop used when compositing translucent
/// `surface.canvas` theme roles.
pub const fn default_base_bg(dark: bool) -> Rgb {
    if dark {
        [0x1E, 0x1F, 0x25]
    } else {
        [0xF7, 0xF7, 0xFA]
    }
}

impl CanvasChrome {
    /// Historical darkroom neutral grayscale constants used when
    /// `system_dynamic_color` is disabled.
    pub const fn neutral(is_dark: bool, dark_canvas_gray: u8, dark_ruler_gray: u8) -> Self {
        if is_dark {
            Self {
                backdrop: [dark_canvas_gray, dark_canvas_gray, dark_canvas_gray],
                paper_border: [
                    dark_canvas_gray.saturating_add(46),
                    dark_canvas_gray.saturating_add(46),
                    dark_canvas_gray.saturating_add(46),
                ],
                ruler_bg: [dark_ruler_gray, dark_ruler_gray, dark_ruler_gray],
                ruler_border: [
                    dark_ruler_gray.saturating_add(36),
                    dark_ruler_gray.saturating_add(36),
                    dark_ruler_gray.saturating_add(36),
                ],
                ruler_major: [
                    dark_ruler_gray.saturating_add(64),
                    dark_ruler_gray.saturating_add(64),
                    dark_ruler_gray.saturating_add(64),
                ],
                ruler_minor: [
                    dark_ruler_gray.saturating_add(30),
                    dark_ruler_gray.saturating_add(30),
                    dark_ruler_gray.saturating_add(30),
                ],
                ruler_text: [
                    dark_ruler_gray.saturating_add(128),
                    dark_ruler_gray.saturating_add(128),
                    dark_ruler_gray.saturating_add(128),
                ],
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

    /// Derive dynamic canvas chrome colors with proper RGBA alpha
    /// pre-compositing against each role's actual surface backdrop.
    pub fn from_theme_input(input: CanvasChromeThemeInput) -> Self {
        let dark = input.dark;
        let base_bg = default_base_bg(dark);
        let canvas_surface = over_rgb(input.surface_canvas, base_bg);
        let panel = match input.surface_panel {
            Some(panel_role) => over_rgb(panel_role, canvas_surface),
            None => {
                let surface_text_primary = over_rgb(input.text_primary, canvas_surface);
                mix_rgb(
                    canvas_surface,
                    surface_text_primary,
                    if dark { 0.06 } else { 0.045 },
                )
            }
        };
        let accent = over_rgb(input.accent, panel);
        let border = over_rgb(input.control_border, panel);
        let text_primary = over_rgb(input.text_primary, panel);
        let backdrop = mix_rgb(panel, accent, if dark { 0.06 } else { 0.05 });
        let ruler_bg = mix_rgb(panel, text_primary, if dark { 0.12 } else { 0.07 });
        let text_secondary = over_rgb(input.text_secondary, ruler_bg);
        let paper_border = mix_rgb(border, text_secondary, 0.15);
        Self {
            backdrop,
            paper_border,
            ruler_bg,
            ruler_border: paper_border,
            ruler_major: mix_rgb(ruler_bg, text_secondary, 0.55),
            ruler_minor: mix_rgb(ruler_bg, paper_border, 0.82),
            ruler_text: text_secondary,
        }
    }

    /// Resolve active canvas chrome honoring the `system_dynamic_color` toggle.
    pub fn resolve(
        system_dynamic_color: bool,
        is_dark: bool,
        dark_canvas_gray: u8,
        dark_ruler_gray: u8,
        theme: CanvasChromeThemeInput,
    ) -> Self {
        if system_dynamic_color {
            Self::from_theme_input(theme)
        } else {
            Self::neutral(is_dark, dark_canvas_gray, dark_ruler_gray)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(rgb: Rgb) -> f32 {
        0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32
    }

    #[test]
    fn dark_translucent_roles_precomposite_without_whiteout() {
        let chrome = CanvasChrome::from_theme_input(CanvasChromeThemeInput {
            dark: true,
            surface_canvas: RgbaColor::rgb(0x1E, 0x1F, 0x25),
            surface_panel: Some(RgbaColor::rgb(0x24, 0x26, 0x2E)),
            accent: RgbaColor::rgb(0x8A, 0xB4, 0xF8),
            control_border: RgbaColor::rgba(255, 255, 255, 0.15),
            text_primary: RgbaColor::rgba(255, 255, 255, 0.92),
            text_secondary: RgbaColor::rgba(255, 255, 255, 0.55),
        });

        // Translucent white border must not blow out into pure white #FFFFFF.
        assert_ne!(chrome.paper_border, [255, 255, 255]);
        assert!(
            luma(chrome.paper_border) < 120.0,
            "paper_border too bright in dark mode: {:?}",
            chrome.paper_border
        );

        // Backdrop and ruler strip must remain visually distinct.
        assert_ne!(chrome.backdrop, chrome.ruler_bg);

        // Major ruler ticks must stand out strictly more than minor ticks.
        let bg_luma = luma(chrome.ruler_bg);
        let major_delta = (luma(chrome.ruler_major) - bg_luma).abs();
        let minor_delta = (luma(chrome.ruler_minor) - bg_luma).abs();
        assert!(
            major_delta > minor_delta && minor_delta > 0.0,
            "expected monotonic tick contrast: major_delta={major_delta}, minor_delta={minor_delta}, chrome={chrome:?}"
        );

        // Ruler labels must retain legible contrast against ruler_bg.
        let label_delta = (luma(chrome.ruler_text) - bg_luma).abs();
        assert!(
            label_delta >= 70.0,
            "ruler_text contrast too low in dark mode: delta={label_delta}, chrome={chrome:?}"
        );
    }

    #[test]
    fn light_translucent_roles_precomposite_without_blackout() {
        let chrome = CanvasChrome::from_theme_input(CanvasChromeThemeInput {
            dark: false,
            surface_canvas: RgbaColor::rgb(0xF7, 0xF7, 0xFA),
            surface_panel: Some(RgbaColor::rgb(0xEF, 0xEF, 0xF4)),
            accent: RgbaColor::rgb(0x3B, 0x6E, 0xF5),
            control_border: RgbaColor::rgba(0, 0, 0, 0.12),
            text_primary: RgbaColor::rgba(0, 0, 0, 0.88),
            text_secondary: RgbaColor::rgba(0, 0, 0, 0.55),
        });

        // Translucent black border must not blow out into pure black #000000.
        assert_ne!(chrome.paper_border, [0, 0, 0]);
        assert!(
            luma(chrome.paper_border) > 150.0,
            "paper_border too dark in light mode: {:?}",
            chrome.paper_border
        );

        // Backdrop and ruler strip must remain visually distinct.
        assert_ne!(chrome.backdrop, chrome.ruler_bg);

        // Major ruler ticks must stand out strictly more than minor ticks.
        let bg_luma = luma(chrome.ruler_bg);
        let major_delta = (luma(chrome.ruler_major) - bg_luma).abs();
        let minor_delta = (luma(chrome.ruler_minor) - bg_luma).abs();
        assert!(
            major_delta > minor_delta && minor_delta > 0.0,
            "expected monotonic tick contrast: major_delta={major_delta}, minor_delta={minor_delta}, chrome={chrome:?}"
        );

        // Ruler labels must retain legible contrast against ruler_bg.
        let label_delta = (luma(chrome.ruler_text) - bg_luma).abs();
        assert!(
            label_delta >= 70.0,
            "ruler_text contrast too low in light mode: delta={label_delta}, chrome={chrome:?}"
        );
    }

    #[test]
    fn gpui_derived_panel_path_preserves_contrast_in_both_modes() {
        for (dark, surface, border, text_primary, text_secondary) in [
            (
                true,
                RgbaColor::rgba(0x1E, 0x1F, 0x25, 0.90),
                RgbaColor::rgba(255, 255, 255, 0.15),
                RgbaColor::rgba(255, 255, 255, 0.92),
                RgbaColor::rgba(255, 255, 255, 0.55),
            ),
            (
                false,
                RgbaColor::rgba(0xF7, 0xF7, 0xFA, 0.90),
                RgbaColor::rgba(0, 0, 0, 0.12),
                RgbaColor::rgba(0, 0, 0, 0.88),
                RgbaColor::rgba(0, 0, 0, 0.55),
            ),
        ] {
            let chrome = CanvasChrome::from_theme_input(CanvasChromeThemeInput {
                dark,
                surface_canvas: surface,
                surface_panel: None,
                accent: RgbaColor::rgb(0x4F, 0x86, 0xF7),
                control_border: border,
                text_primary,
                text_secondary,
            });
            assert_ne!(chrome.backdrop, chrome.ruler_bg);
            let bg_luma = luma(chrome.ruler_bg);
            let major_delta = (luma(chrome.ruler_major) - bg_luma).abs();
            let minor_delta = (luma(chrome.ruler_minor) - bg_luma).abs();
            assert!(major_delta > minor_delta && minor_delta > 0.0);
            assert!((luma(chrome.ruler_text) - bg_luma).abs() >= 70.0);
        }
    }

    #[test]
    fn disabled_dynamic_color_returns_exact_neutral_darkroom_constants() {
        let dummy_theme = CanvasChromeThemeInput {
            dark: true,
            surface_canvas: RgbaColor::rgb(0x10, 0x20, 0x30),
            surface_panel: Some(RgbaColor::rgb(0x20, 0x30, 0x40)),
            accent: RgbaColor::rgb(0xFF, 0x00, 0x80),
            control_border: RgbaColor::rgba(255, 255, 255, 0.15),
            text_primary: RgbaColor::rgb(255, 255, 255),
            text_secondary: RgbaColor::rgba(255, 255, 255, 0.55),
        };

        let dark_neutral = CanvasChrome::resolve(false, true, 0x28, 0x32, dummy_theme);
        assert_eq!(
            dark_neutral,
            CanvasChrome {
                backdrop: [0x28, 0x28, 0x28],
                paper_border: [0x28 + 46, 0x28 + 46, 0x28 + 46],
                ruler_bg: [0x32, 0x32, 0x32],
                ruler_border: [0x32 + 36, 0x32 + 36, 0x32 + 36],
                ruler_major: [0x32 + 64, 0x32 + 64, 0x32 + 64],
                ruler_minor: [0x32 + 30, 0x32 + 30, 0x32 + 30],
                ruler_text: [0x32 + 128, 0x32 + 128, 0x32 + 128],
            }
        );

        let light_neutral = CanvasChrome::resolve(false, false, 0x28, 0x32, dummy_theme);
        assert_eq!(
            light_neutral,
            CanvasChrome {
                backdrop: [236, 236, 239],
                paper_border: [188, 188, 198],
                ruler_bg: [229, 229, 233],
                ruler_border: [188, 188, 198],
                ruler_major: [142, 142, 152],
                ruler_minor: [184, 184, 194],
                ruler_text: [82, 82, 92],
            }
        );
    }

    #[test]
    fn over_rgb_handles_alpha_extremes() {
        let bg = [0x24, 0x26, 0x2E];
        assert_eq!(over_rgb(RgbaColor::rgba(255, 0, 128, 0.0), bg), bg);
        assert_eq!(
            over_rgb(RgbaColor::rgba(255, 0, 128, 1.0), bg),
            [255, 0, 128]
        );
    }
}
