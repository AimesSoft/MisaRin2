//! Cross-platform pressure lab palette pre-compositing & derivation.
//!
//! All seven native pressure lab backends (`gpui`, `gtk`, `qt`, `winui3`,
//! `swiftui`, `compose`, `web`) mirror this exact RGBA alpha pre-compositing
//! and surface-layered derivation so semi-transparent theme roles (such as
//! GTK `control.border` at alpha 0.15, SwiftUI `Color.secondary` /
//! `separatorColor`, Qt translucent strokes, or WinUI 3
//! `ControlStrokeColorDefault`) never blow out into pure white or pure black,
//! and neutral darkroom palettes stay faithful when dynamic color is disabled.

use crate::canvas_chrome::{Rgb, RgbaColor, default_base_bg, mix_rgb, over_rgb};

/// Semantic theme role inputs for deriving [`PressureLabPalette`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressureLabThemeInput {
    pub dark: bool,
    pub surface_canvas: RgbaColor,
    /// Explicit `surface.panel` role when exposed by the backend. When `None`
    /// (GPUI backend), `surface_panel` is derived from `surface_canvas` and
    /// `text_primary`.
    pub surface_panel: Option<RgbaColor>,
    pub accent: RgbaColor,
    pub control_border: RgbaColor,
    pub text_primary: RgbaColor,
    pub text_secondary: RgbaColor,
}

/// Resolved opaque sRGB palette for the 50/50 pressure curve & stylus test lab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PressureLabPalette {
    pub surface_canvas: Rgb,
    pub surface_panel: Rgb,
    pub surface_raised: Rgb,
    pub selection_bg: Rgb,
    pub control_border: Rgb,
    pub divider: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub text_primary: Rgb,
    pub text_secondary: Rgb,
    pub text_muted: Rgb,
}

/// Relative luminance per WCAG 2.x.
pub fn relative_luminance(rgb: Rgb) -> f64 {
    let linear = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

/// WCAG contrast ratio between two opaque sRGB colors (`>= 1.0`).
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

impl PressureLabPalette {
    /// Derive the full opaque pressure lab palette from semantic theme roles
    /// with proper Porter-Duff source-over pre-compositing at every surface tier.
    pub fn from_theme_input(input: PressureLabThemeInput) -> Self {
        let dark = input.dark;
        let base_bg = default_base_bg(dark);
        let surface_canvas = over_rgb(input.surface_canvas, base_bg);
        let surface_panel = match input.surface_panel {
            Some(panel_role) => over_rgb(panel_role, surface_canvas),
            None => {
                let surface_text_primary = over_rgb(input.text_primary, surface_canvas);
                mix_rgb(
                    surface_canvas,
                    surface_text_primary,
                    if dark { 0.06 } else { 0.045 },
                )
            }
        };
        let accent = over_rgb(input.accent, surface_panel);
        let control_border = over_rgb(input.control_border, surface_panel);
        let text_primary = over_rgb(input.text_primary, surface_panel);
        let text_secondary = over_rgb(input.text_secondary, surface_panel);

        let surface_raised = if dark {
            mix_rgb(surface_panel, text_primary, 0.05)
        } else {
            mix_rgb(surface_panel, [255, 255, 255], 0.55)
        };
        let selection_bg = mix_rgb(surface_panel, accent, if dark { 0.17 } else { 0.08 });
        let divider = mix_rgb(surface_canvas, control_border, 0.55);
        let text_muted = mix_rgb(text_secondary, surface_canvas, 0.35);

        let on_dark = [28, 28, 30];
        let on_light = [248, 248, 250];
        let on_accent = if contrast_ratio(accent, on_dark) >= contrast_ratio(accent, on_light) {
            on_dark
        } else {
            on_light
        };

        Self {
            surface_canvas,
            surface_panel,
            surface_raised,
            selection_bg,
            control_border,
            divider,
            accent,
            on_accent,
            text_primary,
            text_secondary,
            text_muted,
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
        let pal = PressureLabPalette::from_theme_input(PressureLabThemeInput {
            dark: true,
            surface_canvas: RgbaColor::rgb(0x1E, 0x1F, 0x25),
            surface_panel: Some(RgbaColor::rgb(0x24, 0x26, 0x2E)),
            accent: RgbaColor::rgb(0x8A, 0xB4, 0xF8),
            control_border: RgbaColor::rgba(255, 255, 255, 0.15),
            text_primary: RgbaColor::rgba(255, 255, 255, 0.92),
            text_secondary: RgbaColor::rgba(255, 255, 255, 0.55),
        });

        // Translucent white border and secondary text must never blow out to #FFFFFF.
        assert_ne!(pal.control_border, [255, 255, 255]);
        assert_ne!(pal.text_secondary, [255, 255, 255]);
        assert!(
            luma(pal.control_border) < 100.0,
            "dark control_border blown out: {:?}",
            pal.control_border
        );
        assert!(
            luma(pal.divider) > luma(pal.surface_canvas)
                && luma(pal.divider) < luma(pal.control_border),
            "expected grid divider strictly between canvas and border: {pal:?}"
        );

        // Curve accent, primary text, and secondary labels must keep clear contrast.
        assert!(
            contrast_ratio(pal.accent, pal.surface_canvas) >= 4.5,
            "dark curve accent contrast too low: {}",
            contrast_ratio(pal.accent, pal.surface_canvas)
        );
        assert!(
            contrast_ratio(pal.text_primary, pal.surface_panel) >= 7.0,
            "dark primary text contrast too low"
        );
        assert!(
            contrast_ratio(pal.text_secondary, pal.surface_panel) >= 3.5,
            "dark secondary text contrast too low"
        );
        assert!(
            contrast_ratio(pal.on_accent, pal.accent) >= 4.5,
            "dark on_accent contrast too low"
        );
    }

    #[test]
    fn light_translucent_roles_precomposite_without_blackout() {
        let pal = PressureLabPalette::from_theme_input(PressureLabThemeInput {
            dark: false,
            surface_canvas: RgbaColor::rgb(0xF7, 0xF7, 0xFA),
            surface_panel: Some(RgbaColor::rgb(0xEF, 0xEF, 0xF4)),
            accent: RgbaColor::rgb(0x3B, 0x6E, 0xF5),
            control_border: RgbaColor::rgba(0, 0, 0, 0.12),
            text_primary: RgbaColor::rgba(0, 0, 0, 0.88),
            text_secondary: RgbaColor::rgba(0, 0, 0, 0.55),
        });

        // Translucent black border and secondary text must never collapse to #000000.
        assert_ne!(pal.control_border, [0, 0, 0]);
        assert_ne!(pal.text_secondary, [0, 0, 0]);
        assert!(
            luma(pal.control_border) > 180.0,
            "light control_border blown out: {:?}",
            pal.control_border
        );
        assert!(
            luma(pal.divider) < luma(pal.surface_canvas)
                && luma(pal.divider) > luma(pal.control_border),
            "expected light grid divider strictly between canvas and border: {pal:?}"
        );

        assert!(
            contrast_ratio(pal.accent, pal.surface_canvas) >= 4.0,
            "light curve accent contrast too low"
        );
        assert!(
            contrast_ratio(pal.text_primary, pal.surface_panel) >= 7.0,
            "light primary text contrast too low"
        );
        assert!(
            contrast_ratio(pal.text_secondary, pal.surface_panel) >= 3.5,
            "light secondary text contrast too low"
        );
        assert!(
            contrast_ratio(pal.on_accent, pal.accent) >= 4.0,
            "light on_accent contrast too low"
        );
    }

    #[test]
    fn gpui_derived_panel_path_preserves_contrast_in_both_modes() {
        for (dark, surface, accent, border, text_primary, text_secondary) in [
            (
                true,
                RgbaColor::rgba(0x1E, 0x1F, 0x25, 0.90),
                RgbaColor::rgb(0x8A, 0xB4, 0xF8),
                RgbaColor::rgba(255, 255, 255, 0.15),
                RgbaColor::rgba(255, 255, 255, 0.92),
                RgbaColor::rgba(255, 255, 255, 0.55),
            ),
            (
                false,
                RgbaColor::rgba(0xF7, 0xF7, 0xFA, 0.90),
                RgbaColor::rgb(0x3B, 0x6E, 0xF5),
                RgbaColor::rgba(0, 0, 0, 0.12),
                RgbaColor::rgba(0, 0, 0, 0.88),
                RgbaColor::rgba(0, 0, 0, 0.55),
            ),
        ] {
            let pal = PressureLabPalette::from_theme_input(PressureLabThemeInput {
                dark,
                surface_canvas: surface,
                surface_panel: None,
                accent,
                control_border: border,
                text_primary,
                text_secondary,
            });
            assert_ne!(pal.surface_canvas, pal.surface_panel);
            assert_ne!(pal.control_border, [255, 255, 255]);
            assert_ne!(pal.control_border, [0, 0, 0]);
            assert!(contrast_ratio(pal.accent, pal.surface_canvas) >= 4.0);
            assert!(contrast_ratio(pal.text_primary, pal.surface_panel) >= 7.0);
            assert!(contrast_ratio(pal.text_secondary, pal.surface_panel) >= 3.5);
        }
    }

    #[test]
    fn neutral_darkroom_runtime_palette_is_preserved_without_drift() {
        // Exact darkroom neutral palette values at dark_brightness = 0.50 (default).
        let dark_pal = PressureLabPalette::from_theme_input(PressureLabThemeInput {
            dark: true,
            surface_canvas: RgbaColor::rgb(0x28, 0x28, 0x28),
            surface_panel: Some(RgbaColor::rgb(0x32, 0x32, 0x32)),
            accent: RgbaColor::rgb(0xEA, 0xEA, 0xEA),
            control_border: RgbaColor::rgb(0x56, 0x56, 0x56),
            text_primary: RgbaColor::rgb(0xEC, 0xEC, 0xEC),
            text_secondary: RgbaColor::rgb(0xBC, 0xBC, 0xBC),
        });

        assert_eq!(dark_pal.surface_canvas, [0x28, 0x28, 0x28]);
        assert_eq!(dark_pal.surface_panel, [0x32, 0x32, 0x32]);
        assert_eq!(dark_pal.control_border, [0x56, 0x56, 0x56]);
        assert_eq!(dark_pal.accent, [0xEA, 0xEA, 0xEA]);
        assert_eq!(dark_pal.text_primary, [0xEC, 0xEC, 0xEC]);
        assert_eq!(dark_pal.text_secondary, [0xBC, 0xBC, 0xBC]);
        // All neutral darkroom channels remain strictly achromatic (R == G == B).
        for rgb in [
            dark_pal.surface_canvas,
            dark_pal.surface_panel,
            dark_pal.surface_raised,
            dark_pal.selection_bg,
            dark_pal.control_border,
            dark_pal.divider,
            dark_pal.accent,
            dark_pal.text_primary,
            dark_pal.text_secondary,
            dark_pal.text_muted,
        ] {
            assert_eq!(rgb[0], rgb[1]);
            assert_eq!(rgb[1], rgb[2]);
        }
        assert!(dark_pal.surface_canvas[0] < dark_pal.surface_panel[0]);
        assert!(dark_pal.surface_panel[0] < dark_pal.surface_raised[0]);
        assert!(contrast_ratio(dark_pal.accent, dark_pal.surface_canvas) >= 10.0);

        // Exact light neutral palette values when dynamic color is disabled.
        let light_pal = PressureLabPalette::from_theme_input(PressureLabThemeInput {
            dark: false,
            surface_canvas: RgbaColor::rgb(0xEC, 0xEC, 0xEF),
            surface_panel: Some(RgbaColor::rgb(0xE5, 0xE5, 0xE9)),
            accent: RgbaColor::rgb(0x18, 0x18, 0x1C),
            control_border: RgbaColor::rgb(0xBC, 0xBC, 0xC6),
            text_primary: RgbaColor::rgb(0x14, 0x14, 0x18),
            text_secondary: RgbaColor::rgb(0x52, 0x52, 0x5C),
        });
        assert_eq!(light_pal.surface_canvas, [0xEC, 0xEC, 0xEF]);
        assert_eq!(light_pal.surface_panel, [0xE5, 0xE5, 0xE9]);
        assert_eq!(light_pal.control_border, [0xBC, 0xBC, 0xC6]);
        assert_eq!(light_pal.accent, [0x18, 0x18, 0x1C]);
        assert_eq!(light_pal.on_accent, [248, 248, 250]);
        assert!(contrast_ratio(light_pal.accent, light_pal.surface_canvas) >= 12.0);
    }
}
