use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use misa_rin_core::MisaRinEngine;
use misa_rin_protocol::misarin::{
    DialogKind, Engine, PreferencesTab, ShortcutPreset, SystemCommands, WorkspaceCommands,
    WorkspaceLayout,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("misarin2_wave1_{tag}_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn onboarding_auto_triggers_on_first_run_and_persists_completion() {
    let dir = temp_test_dir("onboarding");

    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(!engine.state().onboarding_completed);
        assert_eq!(engine.state().active_dialog, DialogKind::Onboarding);

        engine.complete_onboarding().unwrap();
        assert!(engine.state().onboarding_completed);
        assert_eq!(engine.state().active_dialog, DialogKind::None);
    }

    // Restart from same directory: onboarding stays completed and does not auto-open.
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert!(engine.state().onboarding_completed);
        assert_eq!(engine.state().active_dialog, DialogKind::None);

        // Manual reopen and skip.
        engine.open_onboarding().unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::Onboarding);
        engine.skip_onboarding().unwrap();
        assert!(engine.state().onboarding_completed);
        assert_eq!(engine.state().active_dialog, DialogKind::None);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shortcut_presets_switch_persist_and_reset_to_active_preset() {
    let dir = temp_test_dir("shortcut_presets");

    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.complete_onboarding().unwrap();

        // Default preset is Photoshop.
        assert_eq!(engine.state().shortcut_preset, ShortcutPreset::Photoshop);
        assert_eq!(engine.state().keymap.tool_shape, "u");
        assert_eq!(engine.state().keymap.tool_rotate, "r");
        assert_eq!(engine.state().keymap.tool_smudge, "j");
        assert_eq!(engine.state().keymap.tool_grab, "shift+j");
        assert_eq!(engine.state().keymap.tool_spray, "a");
        assert_eq!(engine.state().keymap.tool_liquify, "cmd+shift+x");
        assert_eq!(engine.state().keymap.tool_lasso, "l");
        assert_eq!(engine.state().keymap.mb_merge_down, "cmd+e");
        assert_eq!(engine.state().keymap.mb_export, "cmd+alt+shift+w");

        // Switch to Clip Studio Paint.
        engine
            .set_shortcut_preset(ShortcutPreset::ClipStudioPaint)
            .unwrap();
        assert_eq!(
            engine.state().shortcut_preset,
            ShortcutPreset::ClipStudioPaint
        );
        assert_eq!(engine.state().keymap.tool_layer_adjust, "k");
        assert_eq!(engine.state().keymap.tool_pen, "p");
        assert_eq!(engine.state().keymap.tool_spray, "b");
        assert_eq!(engine.state().keymap.tool_lasso, "l");
        assert_eq!(engine.state().keymap.tool_liquify, "cmd+shift+x");
        assert_eq!(engine.state().keymap.tool_vector_pen, "o");
        assert_eq!(engine.state().keymap.grayscale, "cmd+alt+y");

        // Switch to SAI2, add an override, verify modified flag, then reset_shortcuts keeps SAI2.
        engine.set_shortcut_preset(ShortcutPreset::Sai2).unwrap();
        assert_eq!(engine.state().shortcut_preset, ShortcutPreset::Sai2);
        assert_eq!(engine.state().keymap.tool_pen, "n");
        assert_eq!(engine.state().keymap.tool_lasso, "l");
        assert_eq!(engine.state().keymap.tool_liquify, "cmd+shift+x");
        assert_eq!(engine.state().keymap.mirror, "h");
        assert_eq!(engine.state().keymap.tool_hand, "o");

        engine
            .set_shortcut("mirror".into(), "shift+h".into())
            .unwrap();
        engine.open_dialog(DialogKind::Preferences).unwrap();
        engine
            .set_preferences_tab(PreferencesTab::Shortcuts)
            .unwrap();
        let mirror_entry = engine
            .state()
            .preferences
            .shortcut_entries
            .iter()
            .find(|e| e.id == "mirror")
            .unwrap();
        assert_eq!(mirror_entry.keys, "shift+h");
        assert_eq!(mirror_entry.default_keys, "h");
        assert!(mirror_entry.modified);

        engine.reset_shortcuts().unwrap();
        assert_eq!(engine.state().shortcut_preset, ShortcutPreset::Sai2);
        assert_eq!(engine.state().keymap.mirror, "h");

        // Switch to Krita.
        engine.set_shortcut_preset(ShortcutPreset::Krita).unwrap();
        assert_eq!(engine.state().shortcut_preset, ShortcutPreset::Krita);
        assert_eq!(engine.state().keymap.tool_layer_adjust, "t");
        assert_eq!(engine.state().keymap.tool_selection, "cmd+r");
        assert_eq!(engine.state().keymap.tool_lasso, "l");
        assert_eq!(engine.state().keymap.tool_liquify, "cmd+shift+x");
        assert_eq!(engine.state().keymap.tool_text, "cmd+shift+t");
        assert_eq!(engine.state().keymap.mb_desel, "cmd+shift+a");
    }

    // Reload and confirm Krita preset persisted in shortcuts.json.
    {
        let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(engine.state().shortcut_preset, ShortcutPreset::Krita);
        assert_eq!(engine.state().keymap.mirror, "m");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn optional_features_presets_persistence_and_runtime_hard_linkage() {
    let dir = temp_test_dir("optional_features");

    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        engine.complete_onboarding().unwrap();

        // All optional features default to enabled.
        let f = &engine.state().features;
        assert!(f.streamline);
        assert!(f.virtual_pressure);
        assert!(f.palette_area);
        assert!(f.favorite_brushes_area);
        assert!(f.plugins);

        // Apply minimal preset -> all disabled.
        engine
            .apply_optional_features_preset("minimal".into())
            .unwrap();
        let f = &engine.state().features;
        assert!(!f.streamline);
        assert!(!f.virtual_pressure);
        assert!(!f.palette_area);
        assert!(!f.favorite_brushes_area);
        assert!(!f.plugins);

        // Streamline runtime guard: forced off and cannot be enabled while feature is off.
        assert!(!engine.state().brush_options.streamline_enabled);
        assert!(!engine.state().tools.streamline_enabled);
        assert_eq!(engine.state().tools.streamline_strength, 0.0);
        engine.set_streamline_enabled(true).unwrap();
        engine.set_streamline_strength(0.75).unwrap();
        assert!(!engine.state().brush_options.streamline_enabled);
        assert_eq!(engine.state().tools.streamline_strength, 0.0);

        // Virtual pressure runtime guard: forced off and cannot be enabled while feature is off.
        assert!(!engine.state().brush_options.simulate_pressure);
        assert!(!engine.state().tools.simulate_pressure);
        engine.set_simulate_pressure(true).unwrap();
        assert!(!engine.state().brush_options.simulate_pressure);
        assert!(!engine.state().tools.simulate_pressure);

        // Plugins runtime guard: menus cleared, PluginManager dialog ignored, store refresh & menu invoke skipped.
        let p = &engine.state().plugins;
        assert!(p.enabled_menus.is_empty());
        assert!(!p.has_menu_file);
        assert!(!p.has_menu_edit);
        assert!(!p.has_menu_image);
        assert!(!p.has_menu_layer);
        assert!(!p.has_menu_select);
        assert!(!p.has_menu_filter);
        assert!(!p.has_menu_tools);
        assert!(!p.has_menu_text);
        assert!(!p.has_menu_palette);
        assert!(!p.has_menu_reference);
        assert!(!p.has_menu_view);
        assert!(!p.has_menu_workspace);
        assert!(!p.has_menu_window);

        engine.open_dialog(DialogKind::PluginManager).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::None);
        engine.refresh_plugin_store().unwrap();
        assert!(!engine.state().plugins.store_loading);
        engine
            .invoke_plugin_menu("nonexistent".into(), "act".into(), "{}".into())
            .unwrap();

        // Standard preset: streamline/palette/favorite_brushes ON, virtual_pressure/plugins OFF.
        engine
            .apply_optional_features_preset("standard".into())
            .unwrap();
        let f = &engine.state().features;
        assert!(f.streamline);
        assert!(!f.virtual_pressure);
        assert!(f.palette_area);
        assert!(f.favorite_brushes_area);
        assert!(!f.plugins);
        assert!(engine.state().brush_options.streamline_enabled);

        // Unknown feature/preset returns error.
        assert!(engine.set_optional_feature("bogus".into(), true).is_err());
        assert!(
            engine
                .apply_optional_features_preset("bogus".into())
                .is_err()
        );
    }

    // Reload from disk and verify standard preset persisted.
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        let f = &engine.state().features;
        assert!(f.streamline);
        assert!(!f.virtual_pressure);
        assert!(f.palette_area);
        assert!(f.favorite_brushes_area);
        assert!(!f.plugins);

        // Re-enable plugins and virtual pressure -> normal behavior restored.
        engine.set_optional_feature("plugins".into(), true).unwrap();
        engine
            .set_optional_feature("virtual_pressure".into(), true)
            .unwrap();
        engine.set_simulate_pressure(true).unwrap();
        assert!(engine.state().brush_options.simulate_pressure);

        // WorkspaceLayout::Floating variant compatibility check.
        engine
            .set_workspace_layout(WorkspaceLayout::Floating)
            .unwrap();
        assert_eq!(engine.state().panels.layout, WorkspaceLayout::Floating);
    }

    let _ = fs::remove_dir_all(&dir);
}
