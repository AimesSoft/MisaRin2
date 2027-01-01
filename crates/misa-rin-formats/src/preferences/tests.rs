mod appearance_tuning_tests {
    use std::fs;

    use super::super::codec::{
        decode_pen_stroke_width_v10, decode_ratio_byte, encode_pen_stroke_width, encode_ratio_byte,
    };
    use crate::preferences::*;

    #[test]
    fn default_tuning_is_balanced_gray_scheme_b() {
        let tuning = AppearanceTuning::default();
        assert_eq!(tuning.dark_tone, DarkThemeTone::BalancedGray);
        assert!((tuning.dark_brightness - 0.50).abs() < 1e-9);
    }

    #[test]
    fn tone_presets_and_brightness_classification() {
        let a = AppearanceTuning::from_tone(DarkThemeTone::DeepGraphite);
        assert_eq!(a.dark_tone, DarkThemeTone::DeepGraphite);
        assert!((a.dark_brightness - 0.25).abs() < 1e-9);

        let b = AppearanceTuning::from_tone(DarkThemeTone::BalancedGray);
        assert_eq!(b.dark_tone, DarkThemeTone::BalancedGray);
        assert!((b.dark_brightness - 0.50).abs() < 1e-9);

        let c = AppearanceTuning::from_tone(DarkThemeTone::SoftNeutral);
        assert_eq!(c.dark_tone, DarkThemeTone::SoftNeutral);
        assert!((c.dark_brightness - 0.80).abs() < 1e-9);

        let low = AppearanceTuning::from_brightness(-0.4);
        assert_eq!(low.dark_tone, DarkThemeTone::DeepGraphite);
        assert!((low.dark_brightness - 0.0).abs() < 1e-9);

        let high = AppearanceTuning::from_brightness(1.8);
        assert_eq!(high.dark_tone, DarkThemeTone::SoftNeutral);
        assert!((high.dark_brightness - 1.0).abs() < 1e-9);

        let nan = AppearanceTuning::from_brightness(f64::NAN);
        assert_eq!(nan.dark_tone, DarkThemeTone::BalancedGray);
        assert!((nan.dark_brightness - 0.50).abs() < 1e-9);
    }

    #[test]
    fn companion_json_roundtrip_and_fallback() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "misarin2_appearance_tuning_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        let prefs_path = tmp_dir.join(PREFERENCES_FILE_NAME);

        // Missing file safely returns Scheme B defaults.
        let missing = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(missing, AppearanceTuning::default());

        // Round-trip save & load companion JSON without affecting v45 binary preferences.
        let saved = AppearanceTuning::from_brightness(0.84);
        saved.save_companion_best_effort(&prefs_path);
        let loaded = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(loaded.dark_tone, DarkThemeTone::SoftNeutral);
        assert!((loaded.dark_brightness - 0.84).abs() < 1e-9);

        // Preserve the v51 prefix including the reserved byte at index 80.
        let mut prefs = AppPreferences::default();
        assert!(prefs.selection_pen_pressure_enabled);
        assert!(prefs.brush_cursor_follows_pressure);
        assert!(!prefs.eyedropper_ignore_layer_effects);
        assert!(prefs.lasso_mask_enabled);
        let encoded_default = prefs.encode();
        assert_eq!(encoded_default.len(), PREFERENCES_V60_MIN_BYTE_LEN);
        let mut legacy_v57 = encoded_default[..PREFERENCES_V57_BYTE_LEN].to_vec();
        legacy_v57[0] = 57;
        let decoded_v57 = AppPreferences::decode(&legacy_v57);
        assert_eq!(decoded_v57.spray_texture, SprayTexturePreference::Solid);
        assert_eq!(decoded_v57.spray_flow, 100);
        assert_eq!(
            decoded_v57.scatter_texture,
            ScatterTexturePreference::Circle
        );
        assert_eq!(decoded_v57.scatter_stroke_width, SCATTER_DEFAULT_WIDTH);
        let mut legacy_v55 = encoded_default[..PREFERENCES_V55_BYTE_LEN].to_vec();
        legacy_v55[0] = 55;
        assert_eq!(
            AppPreferences::decode(&legacy_v55).liquify_options,
            LiquifyOptions::default()
        );
        let mut legacy_v54 = encoded_default[..PREFERENCES_V54_BYTE_LEN].to_vec();
        legacy_v54[0] = 54;
        assert_eq!(
            AppPreferences::decode(&legacy_v54).shape_tool_origin,
            ShapeOriginPreference::TopLeft
        );
        let mut legacy_v53 = encoded_default[..PREFERENCES_V53_BYTE_LEN].to_vec();
        legacy_v53[0] = 53;
        let decoded_v53 = AppPreferences::decode(&legacy_v53);
        assert_eq!(decoded_v53.bucket_texture, BucketTexturePreference::Solid);
        assert_eq!(decoded_v53.bucket_pattern_size, BUCKET_PATTERN_DEFAULT_SIZE);
        assert_eq!(
            decoded_v53.bucket_pattern_density,
            BUCKET_PATTERN_DEFAULT_DENSITY
        );
        let mut legacy_v51 = encoded_default[..PREFERENCES_V51_BYTE_LEN].to_vec();
        legacy_v51[0] = 51;
        assert_eq!(
            AppPreferences::decode(&legacy_v51).enclose,
            EncloseFillPreferences::default()
        );
        assert_eq!(encoded_default[80], 0);
        prefs.selection_pen_pressure_enabled = false;
        prefs.brush_cursor_follows_pressure = false;
        prefs.eyedropper_ignore_layer_effects = true;
        prefs.lasso_mask_enabled = false;
        let decoded_off = AppPreferences::decode(&prefs.encode());
        assert!(!decoded_off.selection_pen_pressure_enabled);
        assert!(!decoded_off.brush_cursor_follows_pressure);
        assert!(decoded_off.eyedropper_ignore_layer_effects);
        assert!(!decoded_off.lasso_mask_enabled);
        let mut legacy_v46 = encoded_default[..PREFERENCES_V46_BYTE_LEN].to_vec();
        legacy_v46[0] = 46;
        assert!(AppPreferences::decode(&legacy_v46).selection_pen_pressure_enabled);
        let mut legacy_v47 = encoded_default[..PREFERENCES_V47_BYTE_LEN].to_vec();
        legacy_v47[0] = 47;
        assert!(AppPreferences::decode(&legacy_v47).brush_cursor_follows_pressure);
        let mut legacy_v48 = encoded_default[..PREFERENCES_V48_BYTE_LEN].to_vec();
        legacy_v48[0] = 48;
        assert!(!AppPreferences::decode(&legacy_v48).eyedropper_ignore_layer_effects);
        let mut legacy_v49 = encoded_default[..PREFERENCES_V49_BYTE_LEN].to_vec();
        legacy_v49[0] = 49;
        assert!(AppPreferences::decode(&legacy_v49).lasso_mask_enabled);
        let mut legacy_v50 = encoded_default[..PREFERENCES_V50_BYTE_LEN].to_vec();
        legacy_v50[0] = 50;
        assert!(AppPreferences::decode(&legacy_v50).lasso_mask_enabled);

        // Corrupted JSON falls back cleanly to Scheme B defaults.
        let json_path = AppearanceTuning::companion_path_for(&prefs_path);
        fs::write(&json_path, "{broken json").unwrap();
        let fallback = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(fallback, AppearanceTuning::default());

        // Legacy JSON missing onboarding / optional feature fields deserializes backward-compatibly.
        fs::write(
            &json_path,
            r#"{"dark_tone":"DeepGraphite","dark_brightness":0.25,"canvas_filter_mode":"Nearest"}"#,
        )
        .unwrap();
        let legacy = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(legacy.dark_tone, DarkThemeTone::DeepGraphite);
        assert!(!legacy.onboarding_completed);
        assert!(legacy.feature_streamline);
        assert!(legacy.feature_virtual_pressure);
        assert!(legacy.feature_palette_area);
        assert!(legacy.feature_favorite_brushes_area);
        assert!(legacy.feature_plugins);

        // Full round-trip of onboarding and optional feature fields.
        let mut custom = AppearanceTuning::default();
        custom.onboarding_completed = true;
        custom.feature_streamline = false;
        custom.feature_virtual_pressure = false;
        custom.feature_palette_area = true;
        custom.feature_favorite_brushes_area = false;
        custom.feature_plugins = false;
        custom.save_companion_best_effort(&prefs_path);
        let reloaded = AppearanceTuning::load_companion(&prefs_path);
        assert_eq!(reloaded, custom);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn exit_confirm_mode_defaults_and_roundtrips() {
        let legacy: AppearanceTuning = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.exit_confirm_mode, ExitConfirmMode::AllCanvases);

        for mode in [
            ExitConfirmMode::Never,
            ExitConfirmMode::CurrentCanvas,
            ExitConfirmMode::AllCanvases,
        ] {
            let mut tuning = AppearanceTuning::default();
            tuning.exit_confirm_mode = mode;
            let raw = serde_json::to_string(&tuning).unwrap();
            let decoded: AppearanceTuning = serde_json::from_str(&raw).unwrap();
            assert_eq!(decoded.exit_confirm_mode, mode);
        }
    }

    #[test]
    fn show_tooltips_defaults_and_roundtrips() {
        assert!(AppearanceTuning::default().show_tooltips);

        let legacy: AppearanceTuning = serde_json::from_str("{}").unwrap();
        assert!(legacy.show_tooltips);

        for enabled in [false, true] {
            let mut tuning = AppearanceTuning::default();
            tuning.show_tooltips = enabled;
            let raw = serde_json::to_string(&tuning).unwrap();
            let decoded: AppearanceTuning = serde_json::from_str(&raw).unwrap();
            assert_eq!(decoded.show_tooltips, enabled);
        }
    }

    #[test]
    fn toolbar_config_sanitizes_legacy_duplicates_and_keeps_one_visible() {
        let mut legacy: AppearanceTuning = serde_json::from_str("{}").unwrap();
        legacy.sanitize();
        assert_eq!(
            legacy.toolbar_tool_order.len(),
            DEFAULT_TOOLBAR_TOOL_ORDER.len()
        );
        assert!(legacy.toolbar_hidden_tools.is_empty());
        assert!(legacy.is_default_toolbar_order());
        assert_eq!(legacy.active_toolbar_preset(), "all");

        // Duplicates, unknown IDs, missing tools, and hiding every tool are all sanitized safely.
        let mut dirty = AppearanceTuning::default();
        dirty.toolbar_tool_order = vec![
            "pen".into(),
            "unknown_tool".into(),
            "pen".into(),
            "eraser".into(),
        ];
        dirty.toolbar_hidden_tools = DEFAULT_TOOLBAR_TOOL_ORDER
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        dirty.sanitize();
        assert_eq!(
            dirty.toolbar_tool_order.len(),
            DEFAULT_TOOLBAR_TOOL_ORDER.len()
        );
        assert_eq!(dirty.toolbar_tool_order[0], "pen");
        assert_eq!(dirty.toolbar_tool_order[1], "eraser");
        assert_eq!(
            dirty.toolbar_hidden_tools.len(),
            DEFAULT_TOOLBAR_TOOL_ORDER.len() - 1
        );
        assert!(!dirty.toolbar_hidden_tools.contains(&"pen".to_string()));
    }

    #[test]
    fn pen_stroke_width_and_ratio_byte_roundtrip_exact_without_float_tail() {
        // Specifically guard against 12.0 -> 12.000068945223807 regression.
        assert_eq!(
            decode_pen_stroke_width_v10(encode_pen_stroke_width(12.0)),
            12.0
        );
        assert_eq!(
            decode_pen_stroke_width_v10(encode_pen_stroke_width(12.5)),
            12.5
        );
        assert_eq!(
            decode_pen_stroke_width_v10(encode_pen_stroke_width(42.5)),
            42.5
        );

        // Exhaustive check: every 0.5 step in 1.0..=60.0 round-trips identically.
        for half_steps in 2..=120 {
            let expected = half_steps as f64 * 0.5;
            let raw = encode_pen_stroke_width(expected);
            let decoded = decode_pen_stroke_width_v10(raw);
            assert_eq!(
                decoded, expected,
                "pen width {expected} drifted to {decoded} (raw={raw})"
            );
        }

        // Exhaustive check: every integer in 60..=5000 round-trips identically.
        for px in 60..=5000 {
            let expected = px as f64;
            let raw = encode_pen_stroke_width(expected);
            let decoded = decode_pen_stroke_width_v10(raw);
            assert_eq!(
                decoded, expected,
                "pen width {expected} drifted to {decoded} (raw={raw})"
            );
        }

        // Exhaustive check: every integer percentage 0..=100 round-trips cleanly.
        for pct in 0..=100 {
            let expected = pct as f64 / 100.0;
            let raw = encode_ratio_byte(expected);
            let decoded = decode_ratio_byte(raw);
            assert!(
                (decoded - expected).abs() < 1e-12,
                "ratio {expected} drifted to {decoded} (raw={raw})"
            );
        }
    }

    #[test]
    fn grab_diameter_is_independent_and_legacy_preferences_keep_the_default() {
        let prefs = AppPreferences {
            grab_stroke_width: 427.0,
            liquify_stroke_width: 163.0,
            ..AppPreferences::default()
        };
        let mut bytes = prefs.encode();
        assert_eq!(bytes.len(), PREFERENCES_V60_MIN_BYTE_LEN);
        assert_eq!(AppPreferences::decode(&bytes).grab_stroke_width, 427.0);
        let mut small = prefs.clone();
        small.grab_stroke_width = 18.5;
        assert_eq!(
            AppPreferences::decode(&small.encode()).grab_stroke_width,
            18.5
        );
        let mut json = serde_json::to_value(&prefs).unwrap();
        json.as_object_mut().unwrap().remove("grab_stroke_width");
        assert_eq!(
            serde_json::from_value::<AppPreferences>(json)
                .unwrap()
                .grab_stroke_width,
            86.0
        );
        assert_eq!(AppPreferences::decode(&bytes[..99]).grab_stroke_width, 86.0);
        bytes[0] = 56;
        let migrated = AppPreferences::decode(&bytes[..PREFERENCES_V56_BYTE_LEN]);
        assert_eq!(migrated.grab_stroke_width, 86.0);
        assert_eq!(migrated.liquify_stroke_width, 163.0);
    }

    #[test]
    fn liquify_preferences_v56_roundtrip_and_upgrade() {
        let mut prefs = AppPreferences::default();
        assert_eq!(prefs.liquify_mix, 0.0);
        for mode in 0..6 {
            prefs.liquify_options = LiquifyOptions {
                mode: LiquifyMode::from_u8(mode),
                size_pressure: mode % 2 == 0,
                strength_pressure: mode % 3 == 0,
            };
            let encoded = prefs.encode();
            assert_eq!(encoded[95], mode);
            assert_eq!(
                AppPreferences::decode(&encoded).liquify_options,
                prefs.liquify_options
            );
        }
        let mut old = prefs.encode();
        old[0] = 55;
        old[70] = encode_ratio_byte(0.25);
        let migrated = AppPreferences::decode(&old[..PREFERENCES_V55_BYTE_LEN]);
        assert_eq!(migrated.liquify_options, LiquifyOptions::default());
        assert_eq!(migrated.liquify_mix, 0.0);
        assert_eq!(migrated.liquify_stroke_width, prefs.liquify_stroke_width);
    }

    #[test]
    fn bucket_texture_preferences_v54_roundtrip() {
        for (texture, size, density) in [
            (BucketTexturePreference::Solid, 4.0, 35),
            (BucketTexturePreference::Screentone, 6.5, 55),
            (BucketTexturePreference::MangaGrid, 128.0, 95),
            (BucketTexturePreference::Screentone, 1.0, 5),
        ] {
            let mut prefs = AppPreferences::default();
            prefs.bucket_texture = texture;
            prefs.bucket_pattern_size = size;
            prefs.bucket_pattern_density = density;
            let encoded = prefs.encode();
            assert_eq!(encoded.len(), PREFERENCES_V60_MIN_BYTE_LEN);
            let decoded = AppPreferences::decode(&encoded);
            assert_eq!(decoded.bucket_texture, texture);
            assert_eq!(decoded.bucket_pattern_size, size);
            assert_eq!(decoded.bucket_pattern_density, density);
        }

        let mut out_of_range = AppPreferences::default();
        out_of_range.bucket_pattern_size = 999.0;
        out_of_range.bucket_pattern_density = 250;
        let decoded = AppPreferences::decode(&out_of_range.encode());
        assert_eq!(decoded.bucket_pattern_size, BUCKET_PATTERN_MAX_SIZE);
        assert_eq!(decoded.bucket_pattern_density, BUCKET_PATTERN_MAX_DENSITY);
    }

    #[test]
    fn shape_origin_preference_v55_roundtrip() {
        for origin in [
            ShapeOriginPreference::TopLeft,
            ShapeOriginPreference::Center,
        ] {
            let mut prefs = AppPreferences::default();
            prefs.shape_tool_origin = origin;
            let encoded = prefs.encode();
            assert_eq!(encoded.len(), PREFERENCES_V60_MIN_BYTE_LEN);
            let decoded = AppPreferences::decode(&encoded);
            assert_eq!(decoded.shape_tool_origin, origin);
        }
    }

    #[test]
    fn spray_and_scatter_preferences_v58_roundtrip_and_upgrade() {
        let mut prefs = AppPreferences::default();
        prefs.spray_texture = SprayTexturePreference::Screentone;
        prefs.spray_flow = 68;
        prefs.spray_hardness = 35;
        prefs.spray_screentone_spacing = 18.5;
        prefs.spray_screentone_angle = 30;
        prefs.spray_screentone_softness = 22;
        prefs.scatter_stroke_width = 240.0;
        prefs.scatter_stroke_slider_range = PenStrokeSliderRange::Medium;
        prefs.scatter_texture = ScatterTexturePreference::Leaf;
        prefs.scatter_particle_size = 34;
        prefs.scatter_density = 72;
        prefs.scatter_size_jitter = 80;
        prefs.scatter_rotation_jitter = 35;
        prefs.scatter_angle = -25;
        prefs.scatter_opacity_jitter = 40;
        prefs.scatter_hue_jitter = 18;
        prefs.scatter_lightness_jitter = 28;
        prefs.scatter_aspect_ratio = 45;

        let encoded = prefs.encode();
        assert_eq!(encoded.len(), PREFERENCES_V60_MIN_BYTE_LEN);
        let decoded = AppPreferences::decode(&encoded);
        assert_eq!(decoded.spray_texture, SprayTexturePreference::Screentone);
        assert_eq!(decoded.spray_flow, 68);
        assert_eq!(decoded.spray_hardness, 35);
        assert_eq!(decoded.spray_screentone_spacing, 18.5);
        assert_eq!(decoded.spray_screentone_angle, 30);
        assert_eq!(decoded.spray_screentone_softness, 22);
        assert_eq!(decoded.scatter_stroke_width, 240.0);
        assert_eq!(
            decoded.scatter_stroke_slider_range,
            PenStrokeSliderRange::Medium
        );
        assert_eq!(decoded.scatter_texture, ScatterTexturePreference::Leaf);
        assert_eq!(decoded.scatter_particle_size, 34);
        assert_eq!(decoded.scatter_density, 72);
        assert_eq!(decoded.scatter_size_jitter, 80);
        assert_eq!(decoded.scatter_rotation_jitter, 35);
        assert_eq!(decoded.scatter_angle, -25);
        assert_eq!(decoded.scatter_opacity_jitter, 40);
        assert_eq!(decoded.scatter_hue_jitter, 18);
        assert_eq!(decoded.scatter_lightness_jitter, 28);
        assert_eq!(decoded.scatter_aspect_ratio, 45);
    }

    #[test]
    fn default_history_limit_is_auto_and_legacy_30_migrates() {
        assert_eq!(DEFAULT_HISTORY_LIMIT, HISTORY_LIMIT_AUTO);
        assert_eq!(AppPreferences::default().history_limit, HISTORY_LIMIT_AUTO);

        // v60 roundtrips auto (0) and explicit manual values including 30.
        let auto_bytes = AppPreferences::default().encode();
        assert_eq!(auto_bytes[0], PREFERENCES_VERSION);
        assert_eq!(auto_bytes.len(), PREFERENCES_V60_MIN_BYTE_LEN);
        assert_eq!(
            AppPreferences::decode(&auto_bytes).history_limit,
            HISTORY_LIMIT_AUTO
        );

        let mut manual_30 = AppPreferences::default();
        manual_30.history_limit = 30;
        let manual_30_bytes = manual_30.encode();
        assert_eq!(AppPreferences::decode(&manual_30_bytes).history_limit, 30);

        // v59 storing 30 stays 30 (no legacy auto-migration).
        let mut legacy_v59_manual_30 = manual_30_bytes[..PREFERENCES_V59_BYTE_LEN].to_vec();
        legacy_v59_manual_30[0] = 59;
        assert_eq!(
            AppPreferences::decode(&legacy_v59_manual_30).history_limit,
            30
        );

        // v58 (and older) storing the legacy default 30 auto-migrates to HISTORY_LIMIT_AUTO.
        let mut legacy_v58_default = manual_30_bytes[..PREFERENCES_V58_BYTE_LEN].to_vec();
        legacy_v58_default[0] = 58;
        assert_eq!(
            AppPreferences::decode(&legacy_v58_default).history_limit,
            HISTORY_LIMIT_AUTO
        );

        // v58 storing a user-customized value (e.g., 75) stays untouched.
        let mut manual_75 = AppPreferences::default();
        manual_75.history_limit = 75;
        let mut legacy_v58_custom = manual_75.encode()[..PREFERENCES_V58_BYTE_LEN].to_vec();
        legacy_v58_custom[0] = 58;
        assert_eq!(AppPreferences::decode(&legacy_v58_custom).history_limit, 75);
    }

    #[test]
    fn bucket_plaid_preferences_v60_roundtrip_and_v59_backward_compat() {
        let mut prefs = AppPreferences::default();
        assert_eq!(prefs.bucket_plaid_preset_id, "");
        assert_eq!(
            prefs.bucket_plaid_tile_size,
            BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE
        );
        assert_eq!(
            prefs.bucket_plaid_angle_deg,
            BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG
        );
        assert_eq!(
            prefs.bucket_plaid_color_mode,
            PlaidColorModePreference::PresetFull
        );
        assert!(prefs.bucket_plaid_twill);
        assert!(!prefs.bucket_plaid_drag_scale);

        prefs.bucket_texture = BucketTexturePreference::Plaid;
        prefs.bucket_plaid_preset_id = "plaid_sakura_经典格裙".to_string();
        prefs.bucket_plaid_tile_size = 142.5;
        prefs.bucket_plaid_angle_deg = -37.5;
        prefs.bucket_plaid_color_mode = PlaidColorModePreference::ForegroundDerived;
        prefs.bucket_plaid_twill = false;
        prefs.bucket_plaid_drag_scale = true;

        let encoded = prefs.encode();
        assert_eq!(encoded[0], PREFERENCES_VERSION);
        assert_eq!(
            encoded.len(),
            PREFERENCES_V60_MIN_BYTE_LEN + prefs.bucket_plaid_preset_id.len()
        );

        let decoded = AppPreferences::decode(&encoded);
        assert_eq!(decoded.bucket_texture, BucketTexturePreference::Plaid);
        assert_eq!(decoded.bucket_plaid_preset_id, "plaid_sakura_经典格裙");
        assert_eq!(decoded.bucket_plaid_tile_size, 142.5);
        assert_eq!(decoded.bucket_plaid_angle_deg, -37.5);
        assert_eq!(
            decoded.bucket_plaid_color_mode,
            PlaidColorModePreference::ForegroundDerived
        );
        assert!(!decoded.bucket_plaid_twill);
        assert!(decoded.bucket_plaid_drag_scale);

        // v59 历史配置文件（121 字节）升级后格纹字段安全回退到默认值。
        let mut legacy_v59 = encoded[..PREFERENCES_V59_BYTE_LEN].to_vec();
        legacy_v59[0] = 59;
        let decoded_v59 = AppPreferences::decode(&legacy_v59);
        assert_eq!(decoded_v59.bucket_plaid_preset_id, "");
        assert_eq!(
            decoded_v59.bucket_plaid_tile_size,
            BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE
        );
        assert_eq!(
            decoded_v59.bucket_plaid_angle_deg,
            BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG
        );
        assert_eq!(
            decoded_v59.bucket_plaid_color_mode,
            PlaidColorModePreference::PresetFull
        );
        assert!(decoded_v59.bucket_plaid_twill);
        assert!(!decoded_v59.bucket_plaid_drag_scale);

        // 超界值与旧 JSON 缺省字段均向后兼容并正确裁剪。
        let mut out_of_range = AppPreferences::default();
        out_of_range.bucket_plaid_tile_size = 9999.0;
        out_of_range.bucket_plaid_angle_deg = -720.0;
        let decoded_clamped = AppPreferences::decode(&out_of_range.encode());
        assert_eq!(
            decoded_clamped.bucket_plaid_tile_size,
            BUCKET_PLAID_PREF_MAX_TILE_SIZE
        );
        assert_eq!(
            decoded_clamped.bucket_plaid_angle_deg,
            BUCKET_PLAID_PREF_MIN_ANGLE_DEG
        );

        let mut json = serde_json::to_value(&prefs).unwrap();
        let obj = json.as_object_mut().unwrap();
        obj.remove("bucket_plaid_preset_id");
        obj.remove("bucket_plaid_tile_size");
        obj.remove("bucket_plaid_angle_deg");
        obj.remove("bucket_plaid_color_mode");
        obj.remove("bucket_plaid_twill");
        obj.remove("bucket_plaid_drag_scale");
        let from_legacy_json: AppPreferences = serde_json::from_value(json).unwrap();
        assert_eq!(from_legacy_json.bucket_plaid_preset_id, "");
        assert_eq!(
            from_legacy_json.bucket_plaid_tile_size,
            BUCKET_PLAID_PREF_DEFAULT_TILE_SIZE
        );
        assert_eq!(
            from_legacy_json.bucket_plaid_angle_deg,
            BUCKET_PLAID_PREF_DEFAULT_ANGLE_DEG
        );
        assert_eq!(
            from_legacy_json.bucket_plaid_color_mode,
            PlaidColorModePreference::PresetFull
        );
        assert!(from_legacy_json.bucket_plaid_twill);
        assert!(!from_legacy_json.bucket_plaid_drag_scale);
    }
}
