//! Unit tests for font merging, darkroom color bridge, and new canvas presets.

use super::*;

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn merge_font_aliases_keeps_names_and_paths_after_unreadable_files() {
    let mut engine = TextEngine::new_empty();
    let actual = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let missing = actual.join("missing.ttf");
    let entry = |name: &str, path: &Path| bern::platform::SystemFont {
        family: name.into(),
        path: Some(path.display().to_string()),
    };
    let (families, paths) = merge_system_fonts(
        &mut engine,
        vec![
            entry(".Hidden", &actual),
            entry(" First ", &missing),
            entry("First", &actual),
            entry("first", &missing),
            entry("Second", &actual),
            entry("Third", &missing),
        ],
    );
    assert_eq!(families, ["First", "Second", "Third"]);
    assert_eq!(paths["First"], actual);
    assert_eq!(paths["first"], actual);
    assert_eq!(paths["second"], actual);
    assert_eq!(paths["third"], missing);
    assert!(!paths.contains_key(".Hidden"));
    assert!(engine.available_families().is_empty());
}

#[cfg(test)]
mod view_color_bridge_tests {
    use crate::MisaRinEngine;
    use crate::native_bridge::misarin_bridge_set_hsv;
    use misa_rin_protocol::misarin::{CanvasCommands, Engine, SystemCommands};
    use std::sync::Mutex;

    /// Serialize tests that bind the process-global `native_bridge` singleton (`ACTIVE_CORE`).
    static BRIDGE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn view_rounding_24bit_color_picker_and_bridge_set_hsv() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir =
            std::env::temp_dir().join(format!("misarin2-view-color-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();

        // 1. Zoom/rotation rounding in protocol state while preserving full internal precision.
        {
            let core = engine.shared_core();
            let mut g = core.lock().unwrap();
            let doc = g.active_doc_mut();
            doc.view_zoom = 0.5325520833333334;
            doc.view_rotation_deg = -12.349;
            g.bridge_mutated = true;
        }
        engine.wake();
        assert_eq!(engine.state().view.zoom, 0.53);
        assert_eq!(engine.state().view.rotation_deg, -12.3);
        {
            let core = engine.shared_core();
            let g = core.lock().unwrap();
            assert!((g.active_doc().view_zoom - 0.5325520833333334).abs() < 1e-12);
        }

        // 2. 24-bit ColorPicker values (including black 0x000000) auto-promote to opaque ARGB
        //    internally and expose 24-bit RGB in ColorState so Bern ColorPicker never clamps to white.
        engine.set_primary_color_argb(0x0000_0000).unwrap();
        assert_eq!(engine.state().color.primary_argb, 0x0000_0000);
        assert_eq!(engine.state().color.primary_a, 255);
        assert_eq!(engine.state().color.primary_hex, "#000000");

        engine.set_secondary_color_argb(0x00E8_4C6F).unwrap();
        assert_eq!(engine.state().color.secondary_argb, 0x00E8_4C6F);
        assert_eq!(engine.state().color.secondary_hex, "#E84C6F");

        // 3. `misarin_bridge_set_hsv` updates primary color & preserves hue even on black.
        assert_eq!(misarin_bridge_set_hsv(210.0, 0.0, 0.0), 1);
        engine.wake();
        assert!((engine.state().color.primary_h - 210.0).abs() < 1e-3);
        assert_eq!(engine.state().color.primary_argb, 0x0000_0000);

        assert_eq!(misarin_bridge_set_hsv(346.5, 0.672, 0.910), 1);
        engine.wake();
        assert!(engine.state().color.primary_r > 220);
        assert!(engine.state().color.primary_argb <= 0x00FF_FFFF);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_palette_schemes_neutrality_and_bridge_sync() {
        let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::core_state::{
            build_runtime_palette_json, dark_canvas_bg_rgb, dark_ruler_bg_rgb,
        };
        use crate::native_bridge::{
            misarin_bridge_dark_canvas_bg_rgb, misarin_bridge_dark_ruler_bg_rgb,
            misarin_bridge_overlay_revision,
        };
        use misa_rin_protocol::misarin::DarkThemeTone;

        // Scheme A (0.25) exact hex verification
        let pal_a: serde_json::Value =
            serde_json::from_str(&build_runtime_palette_json(0.25)).unwrap();
        assert_eq!(pal_a["surface.canvas"]["dark"], "#1E1E1E");
        assert_eq!(pal_a["surface.panel"]["dark"], "#272727");
        assert_eq!(pal_a["surface.raised"]["dark"], "#2E2E2E");
        assert_eq!(pal_a["fill.subtle"]["dark"], "#3A3A3A");
        assert_eq!(pal_a["fill.strong"]["dark"], "#424242");
        assert_eq!(pal_a["control.border"]["dark"], "#4A4A4A");
        assert_eq!(pal_a["control.thumb"]["dark"], "#363636");
        assert_eq!(pal_a["control.thumb"]["light"], "#FFFFFF");
        assert_eq!(pal_a["text.primary"]["dark"], "#EAEAEA");
        assert_eq!(pal_a["text.secondary"]["dark"], "#B4B4B4");
        assert_eq!(pal_a["icon.primary"]["dark"], "#EAEAEA");
        assert_eq!(pal_a["icon.secondary"]["dark"], "#B4B4B4");
        assert_eq!(pal_a["disabled.foreground"]["dark"], "#707070");
        assert_eq!(pal_a["disabled.surface"]["dark"], "#242424");
        assert_eq!(pal_a["accent"]["dark"], "#E8E8E8");
        assert_eq!(pal_a["on_accent"]["dark"], "#181818");
        assert_eq!(pal_a["selection.background"]["dark"], "#424242");
        assert_eq!(pal_a["selection.container"]["dark"], "#424242");
        assert_eq!(
            pal_a["selection.on_container"]["dark"],
            pal_a["selection.foreground"]["dark"]
        );
        assert_eq!(pal_a["selection.foreground"]["dark"], "#F0F0F0");

        // Scheme B (0.50 default) exact hex verification
        let pal_b: serde_json::Value =
            serde_json::from_str(&build_runtime_palette_json(0.50)).unwrap();
        assert_eq!(pal_b["surface.canvas"]["dark"], "#282828");
        assert_eq!(pal_b["surface.panel"]["dark"], "#323232");
        assert_eq!(pal_b["surface.raised"]["dark"], "#3A3A3A");
        assert_eq!(pal_b["fill.subtle"]["dark"], "#464646");
        assert_eq!(pal_b["fill.strong"]["dark"], "#4E4E4E");
        assert_eq!(pal_b["control.border"]["dark"], "#565656");
        assert_eq!(pal_b["control.thumb"]["dark"], "#424242");
        assert_eq!(pal_b["control.thumb"]["light"], "#FFFFFF");
        assert_eq!(pal_b["text.primary"]["dark"], "#ECECEC");
        assert_eq!(pal_b["text.secondary"]["dark"], "#BCBCBC");
        assert_eq!(pal_b["icon.primary"]["dark"], "#ECECEC");
        assert_eq!(pal_b["icon.secondary"]["dark"], "#BCBCBC");
        assert_eq!(pal_b["disabled.foreground"]["dark"], "#7E7E7E");
        assert_eq!(pal_b["disabled.surface"]["dark"], "#303030");
        assert_eq!(pal_b["accent"]["dark"], "#EAEAEA");
        assert_eq!(pal_b["on_accent"]["dark"], "#1E1E1E");
        assert_eq!(pal_b["selection.background"]["dark"], "#4E4E4E");
        assert_eq!(pal_b["selection.container"]["dark"], "#4E4E4E");
        assert_eq!(
            pal_b["selection.on_container"]["dark"],
            pal_b["selection.foreground"]["dark"]
        );
        assert_eq!(pal_b["selection.foreground"]["dark"], "#F4F4F4");
        assert_eq!(pal_b["surface.canvas"]["light"], "#ECECEF");
        assert_eq!(pal_b["surface.panel"]["light"], "#E5E5E9");
        assert_eq!(pal_b["surface.raised"]["light"], "#F4F4F6");

        // Scheme C (0.80) exact hex verification
        let pal_c: serde_json::Value =
            serde_json::from_str(&build_runtime_palette_json(0.80)).unwrap();
        assert_eq!(pal_c["surface.canvas"]["dark"], "#343434");
        assert_eq!(pal_c["surface.panel"]["dark"], "#3F3F3F");
        assert_eq!(pal_c["surface.raised"]["dark"], "#474747");
        assert_eq!(pal_c["fill.subtle"]["dark"], "#555555");
        assert_eq!(pal_c["fill.strong"]["dark"], "#5D5D5D");
        assert_eq!(pal_c["control.border"]["dark"], "#666666");
        assert_eq!(pal_c["control.thumb"]["dark"], "#505050");
        assert_eq!(pal_c["control.thumb"]["light"], "#FFFFFF");
        assert_eq!(pal_c["text.primary"]["dark"], "#F0F0F0");
        assert_eq!(pal_c["text.secondary"]["dark"], "#C8C8C8");
        assert_eq!(pal_c["icon.primary"]["dark"], "#F0F0F0");
        assert_eq!(pal_c["icon.secondary"]["dark"], "#C8C8C8");
        assert_eq!(pal_c["disabled.foreground"]["dark"], "#8E8E8E");
        assert_eq!(pal_c["disabled.surface"]["dark"], "#3B3B3B");
        assert_eq!(pal_c["accent"]["dark"], "#EFEFEF");
        assert_eq!(pal_c["on_accent"]["dark"], "#222222");
        assert_eq!(pal_c["selection.background"]["dark"], "#5D5D5D");
        assert_eq!(pal_c["selection.container"]["dark"], "#5D5D5D");
        assert_eq!(
            pal_c["selection.on_container"]["dark"],
            pal_c["selection.foreground"]["dark"]
        );
        assert_eq!(pal_c["selection.foreground"]["dark"], "#F8F8F8");

        fn hex_luminance(hex: &str) -> f64 {
            let linear = |c: u8| {
                let v = c as f64 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            let r = u8::from_str_radix(&hex[1..3], 16).unwrap();
            let g = u8::from_str_radix(&hex[3..5], 16).unwrap();
            let b = u8::from_str_radix(&hex[5..7], 16).unwrap();
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        }
        fn contrast_ratio(a: &str, b: &str) -> f64 {
            let la = hex_luminance(a);
            let lb = hex_luminance(b);
            (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
        }

        // Continuous range 0.0..=1.0: strict R=G=B neutrality, clear surface hierarchy,
        // and high-contrast thumb/accent/on_accent separation in both light and dark modes.
        for step in 0..=20 {
            let b = step as f64 / 20.0;
            let pal: serde_json::Value =
                serde_json::from_str(&build_runtime_palette_json(b)).unwrap();
            let obj = pal.as_object().unwrap();
            for (role, pair) in obj {
                let dark = pair["dark"].as_str().unwrap();
                assert_eq!(dark.len(), 7, "role {role} dark hex invalid: {dark}");
                assert!(dark.starts_with('#'));
                let r = u8::from_str_radix(&dark[1..3], 16).unwrap();
                let g = u8::from_str_radix(&dark[3..5], 16).unwrap();
                let bl = u8::from_str_radix(&dark[5..7], 16).unwrap();
                assert_eq!(r, g, "role {role} at b={b} must be neutral (R=G): {dark}");
                assert_eq!(g, bl, "role {role} at b={b} must be neutral (G=B): {dark}");
            }
            for mode in ["light", "dark"] {
                let thumb = pal["control.thumb"][mode].as_str().unwrap();
                let accent = pal["accent"][mode].as_str().unwrap();
                let on_accent = pal["on_accent"][mode].as_str().unwrap();
                let panel = pal["surface.panel"][mode].as_str().unwrap();
                let track = pal["control.track"][mode].as_str().unwrap();
                let focus = pal["focus.indicator"][mode].as_str().unwrap();

                assert_ne!(
                    thumb, accent,
                    "control.thumb must differ from accent in {mode} mode at b={b}"
                );
                assert_ne!(
                    thumb, panel,
                    "control.thumb must differ from surface.panel in {mode} mode at b={b}"
                );
                assert_ne!(
                    thumb, track,
                    "control.thumb must differ from control.track in {mode} mode at b={b}"
                );
                assert!(
                    contrast_ratio(thumb, accent) >= 4.5,
                    "control.thumb ({thumb}) vs accent ({accent}) contrast too low in {mode} at b={b}: {:.2}",
                    contrast_ratio(thumb, accent)
                );
                assert!(
                    contrast_ratio(accent, on_accent) >= 4.5,
                    "accent ({accent}) vs on_accent ({on_accent}) contrast too low in {mode} at b={b}: {:.2}",
                    contrast_ratio(accent, on_accent)
                );
                assert!(
                    contrast_ratio(focus, panel) >= 4.5,
                    "focus.indicator ({focus}) vs surface.panel ({panel}) contrast too low in {mode} at b={b}: {:.2}",
                    contrast_ratio(focus, panel)
                );
            }
            // Dark mode monotonic elevation: canvas < panel < raised < thumb < track < border < accent
            let dark_gray = |role: &str| {
                u8::from_str_radix(&pal[role]["dark"].as_str().unwrap()[1..3], 16).unwrap()
            };
            assert!(dark_gray("surface.canvas") < dark_gray("surface.panel"));
            assert!(dark_gray("surface.panel") < dark_gray("surface.raised"));
            assert!(dark_gray("surface.raised") < dark_gray("control.thumb"));
            assert!(dark_gray("control.thumb") < dark_gray("control.track"));
            assert!(dark_gray("control.track") < dark_gray("control.border"));
            assert!(dark_gray("control.border") < dark_gray("accent"));
            assert!(dark_canvas_bg_rgb(b) < dark_ruler_bg_rgb(b));
        }
        assert_eq!(dark_canvas_bg_rgb(0.0), 0x141414);
        assert_eq!(dark_canvas_bg_rgb(1.0), 0x3C3C3C);

        // Engine commands + native bridge sync + companion JSON persistence
        let dir = std::env::temp_dir().join(format!(
            "misarin2-palette-bridge-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);

        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.bind_native_bridge();
        assert_eq!(
            engine.state().preferences.dark_tone,
            DarkThemeTone::BalancedGray
        );
        assert!((engine.state().preferences.dark_brightness - 0.50).abs() < 1e-9);
        assert_eq!(misarin_bridge_dark_canvas_bg_rgb(), 0x282828);
        assert_eq!(misarin_bridge_dark_ruler_bg_rgb(), 0x323232);

        let rev_before = misarin_bridge_overlay_revision();
        engine
            .set_dark_theme_tone(DarkThemeTone::SoftNeutral)
            .unwrap();
        assert!(misarin_bridge_overlay_revision() > rev_before);
        assert_eq!(
            engine.state().preferences.dark_tone,
            DarkThemeTone::SoftNeutral
        );
        assert!((engine.state().preferences.dark_brightness - 0.80).abs() < 1e-9);
        assert_eq!(misarin_bridge_dark_canvas_bg_rgb(), 0x343434);
        assert_eq!(misarin_bridge_dark_ruler_bg_rgb(), 0x3F3F3F);

        engine.set_dark_brightness(0.25).unwrap();
        assert_eq!(
            engine.state().preferences.dark_tone,
            DarkThemeTone::DeepGraphite
        );
        assert_eq!(misarin_bridge_dark_canvas_bg_rgb(), 0x1E1E1E);
        assert_eq!(misarin_bridge_dark_ruler_bg_rgb(), 0x272727);

        // Reload engine from same directory: appearance_tuning.json restores 0.25 / DeepGraphite
        let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(
            reloaded.state().preferences.dark_tone,
            DarkThemeTone::DeepGraphite
        );
        assert!((reloaded.state().preferences.dark_brightness - 0.25).abs() < 1e-9);
        assert!(!reloaded.state().preferences.use_system_dynamic_color);
        assert!(!reloaded.state().preferences.runtime_palette_json.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_dynamic_color_toggles_runtime_palette_json_and_persists() {
        use super::resolve_runtime_palette_json;

        // Pure helper contract: off -> neutral darkroom JSON, on -> empty string
        let neutral = resolve_runtime_palette_json(false, 0.50);
        let parsed: serde_json::Value = serde_json::from_str(&neutral).unwrap();
        assert_eq!(parsed["surface.canvas"]["dark"], "#282828");
        assert_eq!(resolve_runtime_palette_json(true, 0.50), "");

        let dir = std::env::temp_dir().join(format!(
            "misarin2-dynamic-color-pref-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);

        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(!engine.state().preferences.use_system_dynamic_color);
        assert_eq!(
            engine.state().preferences.runtime_palette_json,
            resolve_runtime_palette_json(false, 0.50)
        );

        // Enable system dynamic color -> runtime_palette_json clears to ""
        engine.set_use_system_dynamic_color(true).unwrap();
        assert!(engine.state().preferences.use_system_dynamic_color);
        assert!(engine.state().preferences.runtime_palette_json.is_empty());

        // Persists across reload
        let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(reloaded.state().preferences.use_system_dynamic_color);
        assert!(reloaded.state().preferences.runtime_palette_json.is_empty());

        // Disable restores neutral darkroom palette JSON
        reloaded.set_use_system_dynamic_color(false).unwrap();
        assert!(!reloaded.state().preferences.use_system_dynamic_color);
        assert_eq!(
            reloaded.state().preferences.runtime_palette_json,
            resolve_runtime_palette_json(false, 0.50)
        );

        // Reset defaults returns to false with neutral palette
        reloaded.set_use_system_dynamic_color(true).unwrap();
        reloaded.reset_preferences_to_default().unwrap();
        assert!(!reloaded.state().preferences.use_system_dynamic_color);
        assert!(!reloaded.state().preferences.runtime_palette_json.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod new_canvas_tests {
    use super::*;

    #[test]
    fn pixel_presets_include_128_64_32_16_8_as_pixel_canvas() {
        let items = build_new_canvas_presets("zh-Hans", &NewCanvasCategory::Pixel, "px-16", 0, 0);
        let dims: Vec<(i64, i64)> = items.iter().map(|i| (i.width, i.height)).collect();
        assert_eq!(dims, vec![(128, 128), (64, 64), (32, 32), (16, 16), (8, 8)]);
        assert!(items.iter().all(|i| i.name == "像素画布"));
        assert!(items.iter().any(|i| i.id == "px-16" && i.selected));
    }

    #[test]
    fn preview_metrics_preserve_aspect_ratio_and_format_ratio() {
        let (_x, _y, pw, ph, meta) = compute_new_canvas_preview_metrics(1920, 1080);
        assert_eq!(meta, "1920 × 1080 · 16:9");
        assert!(pw > ph);
        let (_x2, _y2, pw2, ph2, meta2) = compute_new_canvas_preview_metrics(540, 960);
        assert_eq!(meta2, "540 × 960 · 9:16");
        assert!(ph2 > pw2);

        let (sq_w, sq_h) = compute_new_canvas_thumb_size(1024, 1024);
        assert_eq!((sq_w, sq_h), (26.0, 26.0));
        let (land_w, land_h) = compute_new_canvas_thumb_size(1920, 1080);
        assert!(land_w > land_h);
        let (port_w, port_h) = compute_new_canvas_thumb_size(2480, 3508);
        assert!(port_h > port_w);
    }
}
