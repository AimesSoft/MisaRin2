//! Preferences, stylus diagnostics, Apple Pencil, exit confirmation, and touch bar tests.

use std::fs;

use misa_rin_protocol::misarin::{
    AppLocale, AppThemeMode, CanvasCommands, CanvasFilterMode, CanvasTool, CreativeCommands,
    DialogKind, Engine, ExitConfirmMode, LassoModifier, PencilAction, PreferenceItemId,
    PreferencesTab, SystemCommands, TouchActionBarMode, WorkspaceCommands,
};
use serde_json::{Value, json};

use crate::{
    core_state::{
        DEVICE_STYLUS, PENCIL_ACTION_TOGGLE_COLOR_PANEL, PENCIL_INTERACTION_SQUEEZE,
        PENCIL_PHASE_ENDED, POINTER_HOVER,
    },
    native_bridge,
};

use super::MisaRinEngine;
use super::tests_platform_layers::{BRIDGE_TEST_LOCK, test_temp_dir};

#[test]
fn preferences_cancel_rolls_back_snapshot_and_close_commits() {
    let dir = test_temp_dir("prefs-cancel-rollback");
    {
        let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

        let initial_locale = engine.state().preferences.locale.clone();
        let initial_theme = engine.state().preferences.theme.clone();
        let initial_brightness = engine.state().preferences.dark_brightness;
        let initial_filter = engine.state().preferences.canvas_filter_mode.clone();
        let initial_history = engine.state().preferences.history_limit;
        let initial_autosave = engine.state().preferences.autosave_cleanup_threshold_mb;
        let initial_width = engine.state().preferences.default_new_width;
        let initial_height = engine.state().preferences.default_new_height;
        let initial_perf = engine.state().perf.enabled;
        let initial_brush_larger = engine.state().keymap.brush_larger.clone();

        engine.open_dialog(DialogKind::Preferences).unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::Preferences);
        assert_eq!(
            engine.state().preferences.active_tab,
            PreferencesTab::General
        );
        engine
            .set_preferences_tab(PreferencesTab::BrushStylus)
            .unwrap();

        engine.set_locale(AppLocale::Ja).unwrap();
        engine.set_theme_mode(AppThemeMode::Light).unwrap();
        engine.set_dark_brightness(0.85).unwrap();
        engine
            .set_canvas_filter_mode(CanvasFilterMode::Nearest)
            .unwrap();
        engine.set_history_limit(90).unwrap();
        engine.set_autosave_cleanup_threshold(1200).unwrap();
        engine
            .set_default_new_canvas(2560, 1440, 0xFF11_2233)
            .unwrap();
        engine.set_perf_overlay(!initial_perf).unwrap();
        engine
            .set_shortcut("brush_larger".into(), "b".into())
            .unwrap();
        assert!(!engine.state().preferences.shortcut_conflict.is_empty());
        engine
            .set_shortcut("brush_larger".into(), "Shift+9".into())
            .unwrap();
        assert_eq!(engine.state().keymap.brush_larger, "shift+9");

        engine.cancel_preferences().unwrap();

        assert_eq!(engine.state().active_dialog, DialogKind::None);
        assert_eq!(engine.state().preferences.locale, initial_locale);
        assert_eq!(engine.state().preferences.theme, initial_theme);
        assert!((engine.state().preferences.dark_brightness - initial_brightness).abs() < 1e-6);
        assert_eq!(
            engine.state().preferences.canvas_filter_mode,
            initial_filter
        );
        assert_eq!(engine.state().preferences.history_limit, initial_history);
        assert_eq!(
            engine.state().preferences.autosave_cleanup_threshold_mb,
            initial_autosave
        );
        assert_eq!(engine.state().preferences.default_new_width, initial_width);
        assert_eq!(
            engine.state().preferences.default_new_height,
            initial_height
        );
        assert_eq!(engine.state().perf.enabled, initial_perf);
        assert_eq!(engine.state().keymap.brush_larger, initial_brush_larger);
        assert!(engine.state().preferences.shortcut_conflict.is_empty());

        // Open again: the tab always resets to General (the first sidebar item).
        engine.open_dialog(DialogKind::Preferences).unwrap();
        assert_eq!(
            engine.state().preferences.active_tab,
            PreferencesTab::General
        );
        engine.set_history_limit(75).unwrap();
        engine.set_dark_brightness(0.32).unwrap();
        engine.set_perf_overlay(true).unwrap();
        engine.close_dialog().unwrap();
        assert_eq!(engine.state().active_dialog, DialogKind::None);
        assert_eq!(engine.state().preferences.history_limit, 75);

        // Defensive cancel after close must not revert committed changes.
        engine.cancel_preferences().unwrap();
        assert_eq!(engine.state().preferences.history_limit, 75);
    }

    // Reload from disk to confirm persisted values match committed state.
    {
        let engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
        assert_eq!(engine.state().preferences.history_limit, 75);
        assert!((engine.state().preferences.dark_brightness - 0.32).abs() < 1e-3);
        assert!(engine.state().perf.enabled);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn append_stylus_diagnostic_respects_cap_and_truncation() {
    let dir = test_temp_dir("stylus-diag-append");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine
        .append_stylus_diagnostic("   \n\t  ".to_string())
        .unwrap();
    assert!(engine.state().preferences.stylus_diagnostics_log.is_empty());

    let long_cjk = "压感测试".repeat(100);
    engine.append_stylus_diagnostic(long_cjk).unwrap();
    assert_eq!(engine.state().preferences.stylus_diagnostics_log.len(), 1);
    assert_eq!(
        engine.state().preferences.stylus_diagnostics_log[0]
            .chars()
            .count(),
        256
    );

    for i in 0..70 {
        engine
            .append_stylus_diagnostic(format!("LAB #{i}\np=0.500"))
            .unwrap();
    }
    let log = &engine.state().preferences.stylus_diagnostics_log;
    assert_eq!(log.len(), 64);
    assert_eq!(log.first().map(String::as_str), Some("LAB #6 p=0.500"));
    assert_eq!(log.last().map(String::as_str), Some("LAB #69 p=0.500"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preferences_search_finds_concrete_items_and_reveals_target() {
    let dir = test_temp_dir("prefs-item-search");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    engine.open_dialog(DialogKind::Preferences).unwrap();
    assert!(!engine.state().preferences.search_active);
    assert_eq!(engine.state().preferences.search_hit_count, 0);

    // 1. Search by specific option value ("透明") -> finds DefaultCanvasBackground directly
    engine.set_preferences_search_query("透明".into()).unwrap();
    let prefs = engine.state().preferences.clone();
    assert!(prefs.search_active);
    assert!(
        prefs
            .search_setting_hits
            .iter()
            .any(|h| h.item == PreferenceItemId::DefaultCanvasBackground)
    );
    assert!(
        prefs
            .search_hits
            .iter()
            .any(|h| h.id == "canvas.default_background")
    );

    // 2. Reveal setting item -> switches tab, highlights exact item, clears search
    engine
        .reveal_preference_item("canvas.default_background".into())
        .unwrap();
    // Echoing the cleared search text from TextBox.TextChanged must NOT wipe the highlight
    engine.set_preferences_search_query(String::new()).unwrap();
    let prefs = engine.state().preferences.clone();
    assert!(!prefs.search_active);
    assert_eq!(prefs.active_tab, PreferencesTab::Canvas);
    assert_eq!(
        prefs.highlighted_item,
        PreferenceItemId::DefaultCanvasBackground
    );
    assert!(prefs.highlight_seq > 0);

    // 3. Search shortcut command by key binding ("cmd+t") -> returns inline shortcut entry
    engine.set_preferences_search_query("cmd+t".into()).unwrap();
    let prefs = engine.state().preferences.clone();
    assert!(prefs.search_active);
    assert!(prefs.search_shortcut_count > 0);
    assert!(
        prefs
            .search_shortcut_entries
            .iter()
            .any(|e| e.id == "mb_free_transform")
    );

    // 4. Reveal shortcut hit -> switches to Shortcuts tab, highlights & filters that command
    engine
        .reveal_preference_item("shortcut:mb_free_transform".into())
        .unwrap();
    let prefs = engine.state().preferences.clone();
    assert!(!prefs.search_active);
    assert_eq!(prefs.active_tab, PreferencesTab::Shortcuts);
    assert_eq!(prefs.highlighted_item, PreferenceItemId::ShortcutCommand);
    assert_eq!(prefs.highlighted_shortcut_id, "mb_free_transform");
    assert!(
        prefs
            .shortcut_entries
            .iter()
            .any(|e| e.id == "mb_free_transform")
    );

    // 5. Closing Preferences clears search & highlight state
    engine.set_preferences_search_query("gamma".into()).unwrap();
    assert!(engine.state().preferences.search_active);
    engine.close_dialog().unwrap();
    assert!(!engine.state().preferences.search_active);
    assert!(engine.state().preferences.search_query.is_empty());
    assert_eq!(
        engine.state().preferences.highlighted_item,
        PreferenceItemId::None
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apple_pencil_hover_pose_altitude_tilt_and_overlay_sync() {
    let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = test_temp_dir("pencil-hover-pose");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(128, 128).unwrap();

    let ov_before = native_bridge::current_overlay_revision();
    engine
        .stylus_pointer_event(
            "hover".into(),
            48.0,
            52.0,
            0.0,
            0.0,
            0.0,
            270.0, // wraps to -90.0
            0.42,
            30.0, // altitude 30 deg -> cos(30)=0.866025
            60.0, // azimuth 60 deg -> (0.4330, 0.75)
            "stylus".into(),
            0,
            100.0,
        )
        .unwrap();

    assert!(
        native_bridge::current_overlay_revision() > ov_before,
        "stylus hover pose update must bump overlay revision"
    );
    let tel = &engine.state().stylus_telemetry;
    assert!(tel.hover_active);
    assert!((tel.hover_x - 48.0).abs() < 1e-6);
    assert!((tel.hover_y - 52.0).abs() < 1e-6);
    assert!((tel.hover_z - 0.42).abs() < 1e-6);
    assert!((tel.hover_altitude_deg - 30.0).abs() < 1e-3);
    assert!((tel.hover_azimuth_deg - 60.0).abs() < 1e-3);
    assert!(
        (tel.hover_tilt_x - (30.0f64.to_radians().cos() * 60.0f64.to_radians().cos())).abs() < 1e-4
    );
    assert!(
        (tel.hover_tilt_y - (30.0f64.to_radians().cos() * 60.0f64.to_radians().sin())).abs() < 1e-4
    );
    assert!((tel.hover_barrel_rotation_deg - (-90.0)).abs() < 1e-6);
    assert_eq!(tel.last_kind, "hover");
    assert_eq!(tel.last_device, "stylus");
    assert_eq!(tel.sample_count, 1);

    // Verify reverse conversion (tilt -> altitude/azimuth) when altitude_deg < 0.
    let (alt_rt, az_rt) =
        crate::core_state::tilt_to_altitude_azimuth(tel.hover_tilt_x, tel.hover_tilt_y);
    assert!((alt_rt - 30.0).abs() < 1e-3);
    assert!((az_rt - 60.0).abs() < 1e-3);

    // Verify overlay JSON cursor object carries all Apple Pencil fields.
    let overlay: Value = {
        let core = engine.shared_core();
        let g = core.lock().unwrap();
        serde_json::from_str(&g.build_overlay_json()).unwrap()
    };
    assert_eq!(overlay["cursor"]["visible"], true);
    assert!((overlay["cursor"]["hover_z"].as_f64().unwrap() - 0.42).abs() < 1e-6);
    assert!((overlay["cursor"]["altitude_deg"].as_f64().unwrap() - 30.0).abs() < 1e-3);
    assert!((overlay["cursor"]["azimuth_deg"].as_f64().unwrap() - 60.0).abs() < 1e-3);
    assert!((overlay["cursor"]["barrel_rotation_deg"].as_f64().unwrap() - (-90.0)).abs() < 1e-6);
    assert_eq!(overlay["cursor"]["hover_preview_enabled"], true);

    // Cancel clears hover_z and hides hover.
    engine
        .stylus_pointer_event(
            "cancel".into(),
            48.0,
            52.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.42,
            -1.0,
            -1.0,
            "stylus".into(),
            0,
            120.0,
        )
        .unwrap();
    assert!(!engine.state().stylus_telemetry.hover_active);
    assert_eq!(engine.state().stylus_telemetry.hover_z, 0.0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apple_pencil_simulate_stroke_and_palm_rejection() {
    let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = test_temp_dir("pencil-sim-stroke");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(128, 128).unwrap();
    engine
        .set_primary_color_argb(0xFFCC_1122u32 as i64)
        .unwrap();
    engine.set_pen_size(12.0).unwrap();
    engine.set_stylus_pressure(true, 1.5).unwrap();

    // Enable pencil-only drawing (touch_drawing_enabled = false).
    engine
        .set_apple_pencil_prefs(
            PencilAction::SwitchEraser,
            PencilAction::ToggleColorPanel,
            true,
            true,
        )
        .unwrap();
    assert!(!engine.state().canvas_controls.touch_drawing_enabled);
    assert!(engine.state().stylus_telemetry.hover_preview_enabled);

    let count_ink = |eng: &MisaRinEngine| -> usize {
        let core = eng.shared_core();
        let g = core.lock().unwrap();
        let doc = g.active_doc();
        let idx = doc.layer_index(&doc.selected_layer_id).unwrap();
        doc.layers[idx]
            .pixels
            .iter()
            .filter(|&&p| ((p >> 24) & 0xff) > 16)
            .count()
    };

    // Touch stroke with respect_palm_rejection = true must be rejected.
    engine
        .stylus_simulate_stroke(
            "[[20, 20, 0.8], [60, 20, 0.8], [100, 20, 0.8]]".into(),
            "touch".into(),
            true,
        )
        .unwrap();
    assert_eq!(
        count_ink(&engine),
        0,
        "palm rejection must block touch stroke"
    );

    // Touch stroke with respect_palm_rejection = false draws WITHOUT disabling palm rejection.
    engine
        .stylus_simulate_stroke(
            "[[20, 20, 0.8], [60, 20, 0.8], [100, 20, 0.8]]".into(),
            "touch".into(),
            false,
        )
        .unwrap();
    assert!(
        count_ink(&engine) > 200,
        "simulated touch stroke should draw when palm rejection bypassed"
    );
    assert!(
        !engine.state().canvas_controls.touch_drawing_enabled,
        "touch_drawing_enabled preference must remain false"
    );

    // Object-array Apple Pencil stroke with altitude/azimuth/roll & diagnostics.
    engine.add_layer().unwrap();
    let samples = json!([
        {"x": 24.0, "y": 64.0, "pressure": 0.4, "altitude_deg": 45.0, "azimuth_deg": 90.0, "barrel_rotation_deg": 225.0, "dt_ms": 8.0},
        {"x": 64.0, "y": 64.0, "pressure": 0.9, "altitude_deg": 45.0, "azimuth_deg": 90.0, "barrel_rotation_deg": 270.0, "dt_ms": 8.0},
        {"x": 104.0, "y": 64.0, "pressure": 0.5, "altitude_deg": 45.0, "azimuth_deg": 90.0, "barrel_rotation_deg": 315.0, "dt_ms": 8.0}
    ])
    .to_string();
    engine
        .stylus_simulate_stroke(samples, "stylus".into(), true)
        .unwrap();
    assert!(count_ink(&engine) > 200);
    let tel = &engine.state().stylus_telemetry;
    assert_eq!(tel.last_device, "stylus");
    assert_eq!(tel.last_kind, "up");
    assert!((tel.last_barrel_rotation_deg - (-45.0)).abs() < 1e-6);
    assert!(
        engine
            .state()
            .preferences
            .stylus_diagnostics_log
            .iter()
            .any(|line| line.contains("roll=")),
        "stylus diagnostics must include roll angle"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apple_pencil_interactions_double_tap_squeeze_and_gestures() {
    let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = test_temp_dir("pencil-interactions");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(128, 128).unwrap();
    engine
        .set_primary_color_argb(0xFF11_88EEu32 as i64)
        .unwrap();
    engine.set_pen_size(14.0).unwrap();

    // 1. Default Double-Tap -> SwitchEraser.
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);
    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "default".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Eraser);
    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "default".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);

    // 2. SwitchPrevious between Pen and Spray.
    engine.select_tool(CanvasTool::Spray).unwrap();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Spray);
    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "switch_previous".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Pen);
    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "switch_previous".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(engine.state().tools.active_tool, CanvasTool::Spray);
    engine.select_tool(CanvasTool::Pen).unwrap();

    // 3. Squeeze lifecycle: began -> squeeze_active=true, cancelled -> false (no toggle), ended -> toggles color_panel_open.
    let color_open_initial = engine.state().panels.color_panel_open;
    engine
        .stylus_pencil_interaction(
            "squeeze_began".into(),
            "show_contextual_palette".into(),
            64.0,
            64.0,
            0.3,
            60.0,
            45.0,
            190.0,
        )
        .unwrap();
    assert!(engine.state().stylus_telemetry.squeeze_active);
    assert_eq!(engine.state().panels.color_panel_open, color_open_initial);
    assert!((engine.state().stylus_telemetry.hover_barrel_rotation_deg - (-170.0)).abs() < 1e-6);

    engine
        .stylus_pencil_interaction(
            "squeeze_cancelled".into(),
            "show_contextual_palette".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert!(!engine.state().stylus_telemetry.squeeze_active);
    assert_eq!(engine.state().panels.color_panel_open, color_open_initial);

    engine
        .stylus_pencil_interaction(
            "squeeze".into(),
            "show_ink_attributes".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(engine.state().panels.color_panel_open, !color_open_initial);

    // 4. Toggle color panel via show_color_palette alias.
    let color_open_before = engine.state().panels.color_panel_open;
    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "show_color_palette".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(engine.state().panels.color_panel_open, !color_open_before);

    // 5. Draw stroke, test Eyedropper hover sampling, Undo action, and canvas gestures.
    engine
        .stylus_simulate_stroke(
            "[[40, 40, 1.0], [80, 40, 1.0]]".into(),
            "stylus".into(),
            true,
        )
        .unwrap();
    assert!(engine.state().can_undo);
    engine
        .set_primary_color_argb(0xFF00_0000u32 as i64)
        .unwrap();
    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "eyedropper".into(),
            60.0,
            40.0,
            0.15,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert_eq!(
        engine.state().color.primary_argb,
        0x0011_88EE,
        "eyedropper with hover pose must sample hovered canvas pixel"
    );

    engine
        .stylus_pencil_interaction(
            "double_tap".into(),
            "undo".into(),
            -1.0,
            -1.0,
            0.0,
            -1.0,
            -1.0,
            0.0,
        )
        .unwrap();
    assert!(engine.state().can_redo);

    engine
        .canvas_gesture("three_finger_tap_redo".into(), 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        .unwrap();
    assert!(engine.state().can_undo);

    engine
        .canvas_gesture("pinch_pan_rotate".into(), 2.0, 30.0, 15.0, -10.0, 0.0, 0.0)
        .unwrap();
    assert!((engine.state().view.zoom - 2.0).abs() < 1e-3);
    assert!((engine.state().view.rotation_deg - 30.0).abs() < 1e-3);

    engine
        .canvas_gesture(
            "two_finger_flick_reset".into(),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        )
        .unwrap();
    assert!((engine.state().view.zoom - 1.0).abs() < 1e-3);
    assert!(engine.state().view.rotation_deg.abs() < 1e-3);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apple_pencil_c_abi_bridge_pointer_and_interaction() {
    let _bridge_guard = BRIDGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = test_temp_dir("pencil-c-abi");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.new_canvas(128, 128).unwrap();
    engine.bind_native_bridge();

    let rc_hover = native_bridge::misarin_bridge_pointer_event_pencil(
        POINTER_HOVER,
        32.0,
        44.0,
        0.0,
        0.0,
        0.0,
        300.0, // wraps to -60.0
        0.25,
        45.0,
        180.0,
        DEVICE_STYLUS,
        0,
        500.0,
    );
    assert_eq!(rc_hover, 1);

    let color_open_before = engine.state().panels.color_panel_open;
    let rc_squeeze = native_bridge::misarin_bridge_pencil_interaction(
        PENCIL_INTERACTION_SQUEEZE,
        PENCIL_PHASE_ENDED,
        PENCIL_ACTION_TOGGLE_COLOR_PANEL,
        1,
        32.0,
        44.0,
        0.25,
        45.0,
        180.0,
        300.0,
    );
    assert_eq!(rc_squeeze, 1);
    engine.wake();
    assert_eq!(engine.state().panels.color_panel_open, !color_open_before);
    assert!((engine.state().stylus_telemetry.hover_barrel_rotation_deg - (-60.0)).abs() < 1e-6);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn exit_confirm_mode_rules_and_save_before_exit() {
    let dir = test_temp_dir("exit-confirm-mode");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // Default mode is AllCanvases; clean initial canvas should not prompt.
    assert_eq!(
        engine.state().preferences.exit_confirm_mode,
        ExitConfirmMode::AllCanvases
    );
    assert!(!engine.state().should_confirm_exit);

    // Mutate tab 0 so it becomes dirty.
    let tab0_id = engine.state().active_tab_id.clone();
    engine.add_layer().unwrap();
    assert!(engine.state().tabs[0].dirty);
    assert!(engine.state().should_confirm_exit);

    // Open a second clean canvas tab (tab 1 becomes active).
    engine.new_canvas(128, 128).unwrap();
    let tab1_id = engine.state().active_tab_id.clone();
    assert_ne!(tab0_id, tab1_id);
    assert!(engine.state().tabs[0].dirty);
    assert!(!engine.state().tabs[1].dirty);

    // Under AllCanvases: tab 0 is dirty, so should_confirm_exit stays true.
    assert!(engine.state().should_confirm_exit);

    // Under CurrentCanvas: active tab 1 is clean, so should_confirm_exit becomes false.
    engine
        .set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
        .unwrap();
    assert!(!engine.state().should_confirm_exit);

    // Switch back to dirty tab 0 -> CurrentCanvas prompts again.
    engine.switch_tab(tab0_id.clone()).unwrap();
    assert!(engine.state().should_confirm_exit);

    // Under Never: never prompts even when active tab is dirty.
    engine
        .set_exit_confirm_mode(ExitConfirmMode::Never)
        .unwrap();
    assert!(!engine.state().should_confirm_exit);

    // Switch to tab 1, dirty it too, and restore AllCanvases.
    engine.switch_tab(tab1_id.clone()).unwrap();
    engine.add_layer().unwrap();
    engine
        .set_exit_confirm_mode(ExitConfirmMode::AllCanvases)
        .unwrap();
    assert!(engine.state().tabs.iter().all(|t| t.dirty));
    assert!(engine.state().should_confirm_exit);
    assert!(
        engine.state().exit_confirm_message.contains('2'),
        "expected multi-canvas count in exit_confirm_message, got: {}",
        engine.state().exit_confirm_message
    );

    // CurrentCanvas save_before_exit saves ONLY the active tab (tab 1).
    engine
        .set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
        .unwrap();
    engine.save_before_exit().unwrap();
    assert!(engine.state().tabs[0].dirty);
    assert!(!engine.state().tabs[1].dirty);
    assert!(!engine.state().should_confirm_exit);

    // AllCanvases save_before_exit saves all remaining dirty tabs (tab 0).
    engine
        .set_exit_confirm_mode(ExitConfirmMode::AllCanvases)
        .unwrap();
    assert!(engine.state().should_confirm_exit);
    engine.save_before_exit().unwrap();
    assert!(engine.state().tabs.iter().all(|t| !t.dirty));
    assert!(!engine.state().should_confirm_exit);

    // Verify preference persistence across engine restarts & Preferences cancel rollback.
    engine
        .set_exit_confirm_mode(ExitConfirmMode::CurrentCanvas)
        .unwrap();
    engine.open_dialog(DialogKind::Preferences).unwrap();
    engine
        .set_exit_confirm_mode(ExitConfirmMode::Never)
        .unwrap();
    assert_eq!(
        engine.state().preferences.exit_confirm_mode,
        ExitConfirmMode::Never
    );
    engine.cancel_preferences().unwrap();
    assert_eq!(
        engine.state().preferences.exit_confirm_mode,
        ExitConfirmMode::CurrentCanvas
    );

    // Preferences search finds ExitConfirmMode.
    engine.open_dialog(DialogKind::Preferences).unwrap();
    engine.set_preferences_search_query("退出".into()).unwrap();
    assert!(
        engine
            .state()
            .preferences
            .search_setting_hits
            .iter()
            .any(|h| h.item == PreferenceItemId::ExitConfirmMode)
    );

    drop(engine);
    let reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(
        reloaded.state().preferences.exit_confirm_mode,
        ExitConfirmMode::CurrentCanvas
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn show_tooltips_set_cancel_reset_and_persist() {
    let dir = test_temp_dir("show-tooltips");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    assert!(engine.state().preferences.show_tooltips);

    engine.set_show_tooltips(false).unwrap();
    assert!(!engine.state().preferences.show_tooltips);

    // Changing inside Preferences and cancelling rolls back to the pre-dialog value.
    engine.open_dialog(DialogKind::Preferences).unwrap();
    engine.set_show_tooltips(true).unwrap();
    assert!(engine.state().preferences.show_tooltips);
    engine.cancel_preferences().unwrap();
    assert!(!engine.state().preferences.show_tooltips);

    // Persisted false value survives engine reload.
    drop(engine);
    let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert!(!reloaded.state().preferences.show_tooltips);

    // Resetting preferences restores show_tooltips to true.
    reloaded.reset_preferences_to_default().unwrap();
    assert!(reloaded.state().preferences.show_tooltips);

    // Preferences search locates ShowTooltips.
    reloaded.open_dialog(DialogKind::Preferences).unwrap();
    reloaded
        .set_preferences_search_query("悬停提示".into())
        .unwrap();
    assert!(
        reloaded
            .state()
            .preferences
            .search_setting_hits
            .iter()
            .any(|h| h.item == PreferenceItemId::ShowTooltips)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn touch_action_bar_mode_persist_cancel_reset_and_search() {
    let dir = test_temp_dir("touch-action-bar-mode");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    assert_eq!(
        engine.state().touch_assist.bar_mode,
        TouchActionBarMode::Auto
    );

    engine
        .set_touch_action_bar_mode(TouchActionBarMode::Always)
        .unwrap();
    assert_eq!(
        engine.state().touch_assist.bar_mode,
        TouchActionBarMode::Always
    );

    // Changing inside Preferences and cancelling rolls back.
    engine.open_dialog(DialogKind::Preferences).unwrap();
    engine
        .set_touch_action_bar_mode(TouchActionBarMode::Off)
        .unwrap();
    assert_eq!(
        engine.state().touch_assist.bar_mode,
        TouchActionBarMode::Off
    );
    engine.cancel_preferences().unwrap();
    assert_eq!(
        engine.state().touch_assist.bar_mode,
        TouchActionBarMode::Always
    );

    // Persisted mode survives engine reload.
    drop(engine);
    let mut reloaded = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    assert_eq!(
        reloaded.state().touch_assist.bar_mode,
        TouchActionBarMode::Always
    );

    // Resetting preferences restores Auto.
    reloaded.reset_preferences_to_default().unwrap();
    assert_eq!(
        reloaded.state().touch_assist.bar_mode,
        TouchActionBarMode::Auto
    );

    // Preferences search finds TouchActionBar.
    reloaded.open_dialog(DialogKind::Preferences).unwrap();
    reloaded
        .set_preferences_search_query("触屏快捷".into())
        .unwrap();
    assert!(
        reloaded
            .state()
            .preferences
            .search_setting_hits
            .iter()
            .any(|h| h.item == PreferenceItemId::TouchActionBar)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lasso_shortcut_preferences_validation_rollback_reset_and_query_cleanup() {
    let dir = test_temp_dir("lasso-shortcut-prefs");
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    // 1. import_shortcuts rejects identical lasso.add == lasso.subtract.
    let bad_path = dir.join("bad_shortcuts.json");
    fs::write(
        &bad_path,
        br#"{"preset":"photoshop","overrides":{},"drag":"primary_alt","lasso":{"add":"alt","subtract":"alt"}}"#,
    )
    .unwrap();
    assert!(
        engine
            .import_shortcuts(bad_path.to_string_lossy().into_owned())
            .is_err()
    );
    assert_eq!(
        engine.state().preferences.lasso_add_modifier,
        LassoModifier::Shift
    );
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Alt
    );

    // 2. reveal_preference_item("shortcut:tool_lasso") opens Preferences & highlights tool_lasso.
    engine
        .reveal_preference_item("shortcut:tool_lasso".into())
        .unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::Preferences);
    assert_eq!(
        engine.state().preferences.active_tab,
        PreferencesTab::Shortcuts
    );
    assert_eq!(
        engine.state().preferences.highlighted_shortcut_id,
        "tool_lasso"
    );
    assert!(!engine.state().preferences.shortcut_query.is_empty());

    // 3. Modifying lasso bindings inside Preferences and cancelling rolls back & clears shortcut_query.
    engine.set_lasso_add_modifier(LassoModifier::Ctrl).unwrap();
    assert_eq!(
        engine.state().preferences.lasso_add_modifier,
        LassoModifier::Ctrl
    );
    let lasso_entry = engine
        .state()
        .preferences
        .shortcut_entries
        .iter()
        .find(|e| e.id == "tool_lasso")
        .unwrap();
    assert!(lasso_entry.modified);
    engine.cancel_preferences().unwrap();
    assert_eq!(engine.state().active_dialog, DialogKind::None);
    assert_eq!(
        engine.state().preferences.lasso_add_modifier,
        LassoModifier::Shift
    );
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Alt
    );
    assert!(engine.state().preferences.shortcut_query.is_empty());

    // 4. close_dialog also clears shortcut_query, and reset_shortcut("tool_lasso") resets modifiers + key.
    engine.open_dialog(DialogKind::Preferences).unwrap();
    engine
        .set_preferences_tab(PreferencesTab::Shortcuts)
        .unwrap();
    engine.set_shortcut_query("套索".into()).unwrap();
    engine
        .set_lasso_subtract_modifier(LassoModifier::Ctrl)
        .unwrap();
    engine
        .set_shortcut("tool_lasso".into(), "shift+l".into())
        .unwrap();
    let lasso_entry = engine
        .state()
        .preferences
        .shortcut_entries
        .iter()
        .find(|e| e.id == "tool_lasso")
        .unwrap();
    assert!(lasso_entry.modified);
    engine.reset_shortcut("tool_lasso".into()).unwrap();
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Alt
    );
    assert_eq!(engine.state().keymap.tool_lasso, "l");

    // 5. reset_shortcuts also restores lasso modifiers.
    engine.set_lasso_add_modifier(LassoModifier::Alt).unwrap();
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Shift
    );
    engine.reset_shortcuts().unwrap();
    assert_eq!(
        engine.state().preferences.lasso_add_modifier,
        LassoModifier::Shift
    );
    assert_eq!(
        engine.state().preferences.lasso_subtract_modifier,
        LassoModifier::Alt
    );

    engine.close_dialog().unwrap();
    assert!(engine.state().preferences.shortcut_query.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_tab_updates_title_dirty_and_validates_inputs() {
    let dir = std::env::temp_dir().join(format!(
        "misarin2-rename-tab-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);

    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));

    let tab0_id = engine.state().active_tab_id.clone();
    let original_title = engine.state().document_title.clone();
    assert!(!engine.state().tabs[0].dirty);
    let (rev_before_noop, updated_before_noop) = {
        let guard = engine.inner.lock().unwrap();
        let doc = &guard.documents[0];
        (doc.revision, doc.updated_at_micros)
    };

    // Same title (even with surrounding whitespace) is a no-op: does not dirty or bump revision.
    engine
        .rename_tab(tab0_id.clone(), format!("  {original_title}  "))
        .unwrap();
    assert_eq!(engine.state().document_title, original_title);
    assert_eq!(engine.state().tabs[0].title, original_title);
    assert!(!engine.state().tabs[0].dirty);
    {
        let guard = engine.inner.lock().unwrap();
        let doc = &guard.documents[0];
        assert_eq!(doc.revision, rev_before_noop);
        assert_eq!(doc.updated_at_micros, updated_before_noop);
    }

    // Empty or whitespace-only title is rejected with invalid_params.
    for bad in ["", "   ", "\t\n "] {
        let err = engine
            .rename_tab(tab0_id.clone(), bad.to_string())
            .expect_err("empty/blank title must be rejected");
        assert_eq!(err.code, "invalid_params");
    }
    assert_eq!(engine.state().document_title, original_title);
    assert!(!engine.state().tabs[0].dirty);

    // Non-existent tab_id returns not_found.
    let err = engine
        .rename_tab("tab-does-not-exist".into(), "新标题".into())
        .expect_err("unknown tab_id must return not_found");
    assert_eq!(err.code, "not_found");

    // Normal rename trims title, updates tab + document_title + suggested filename, marks dirty,
    // bumps revision, and does not push onto undo stack.
    let undo_before = engine.state().undo_count;
    engine
        .rename_tab(tab0_id.clone(), "  角色立绘精草  ".into())
        .unwrap();
    assert_eq!(engine.state().document_title, "角色立绘精草");
    assert_eq!(engine.state().tabs[0].title, "角色立绘精草");
    assert!(engine.state().tabs[0].dirty);
    assert_eq!(engine.state().suggested_save_rin_name, "角色立绘精草.rin");
    assert_eq!(engine.state().undo_count, undo_before);
    {
        let guard = engine.inner.lock().unwrap();
        assert!(guard.documents[0].revision > rev_before_noop);
    }

    // Open a second canvas (now active) and rename the inactive first tab by id.
    engine.new_canvas(128, 128).unwrap();
    let tab1_id = engine.state().active_tab_id.clone();
    let tab1_title = engine.state().document_title.clone();
    assert_ne!(tab0_id, tab1_id);
    assert!(!engine.state().tabs[1].dirty);

    engine
        .rename_tab(tab0_id.clone(), "封面线稿".into())
        .unwrap();
    // Active tab 1 stays unaffected while inactive tab 0 is updated and dirty.
    assert_eq!(engine.state().active_tab_id, tab1_id);
    assert_eq!(engine.state().document_title, tab1_title);
    assert!(!engine.state().tabs[1].dirty);
    let tab0_summary = engine
        .state()
        .tabs
        .iter()
        .find(|t| t.id == tab0_id)
        .expect("tab0 present");
    assert_eq!(tab0_summary.title, "封面线稿");
    assert!(tab0_summary.dirty);

    // Switching back to tab 0 reflects the renamed title in document_title too.
    engine.switch_tab(tab0_id).unwrap();
    assert_eq!(engine.state().document_title, "封面线稿");

    let _ = fs::remove_dir_all(&dir);
}
