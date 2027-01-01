//! CoreState initialization, document save/export lifecycle, exit guard, and timelapse helpers.

use super::*;

impl CoreState {
    pub fn initialize(user_root_override: Option<PathBuf>) -> Self {
        mem_images::ensure_registered();

        let assets_dir = discover_assets_dir();
        #[cfg(target_os = "ios")]
        let has_user_root_override = user_root_override.is_some();
        #[cfg(not(target_family = "wasm"))]
        let user_data_dir = user_root_override
            .or_else(bern::storage::data_dir)
            .unwrap_or_else(|| std::env::temp_dir().join("misarin2-runtime"));
        #[cfg(target_family = "wasm")]
        let user_data_dir = user_root_override
            .or_else(bern::storage::data_dir)
            .unwrap_or_else(|| PathBuf::from("misarin2-runtime"));
        #[cfg(not(target_family = "wasm"))]
        let _ = std::fs::create_dir_all(&user_data_dir);

        let preferences_path = user_data_dir.join("app_preferences.rinconfig");
        #[cfg(not(target_family = "wasm"))]
        let (prefs, appearance_tuning) = {
            flush_preferences_for_path(&preferences_path);
            let prefs = if preferences_path.is_file() {
                AppPreferences::load_from_path(&preferences_path).unwrap_or_default()
            } else {
                AppPreferences::default()
            };
            let appearance_tuning = AppearanceTuning::load_companion(&preferences_path);
            (prefs, appearance_tuning)
        };
        #[cfg(target_family = "wasm")]
        let (prefs, appearance_tuning) = {
            let store = bern::storage::Store::host();
            let mut prefs = store
                .read(WASM_PREFERENCES_STORAGE_KEY)
                .ok()
                .flatten()
                .map(|bytes| AppPreferences::decode(&bytes))
                .unwrap_or_default();
            if store
                .read(WASM_STYLUS_CURVE_MIGRATION_KEY)
                .ok()
                .flatten()
                .is_none()
            {
                let migrated = migrate_legacy_wasm_stylus_curve(prefs.stylus_pressure_curve);
                if (migrated - prefs.stylus_pressure_curve).abs() > 1e-6 {
                    prefs.stylus_pressure_curve = migrated;
                    let _ = store.write(WASM_PREFERENCES_STORAGE_KEY, &prefs.encode());
                }
                let _ = store.write(WASM_STYLUS_CURVE_MIGRATION_KEY, b"1");
            }
            let appearance_tuning = store
                .read(WASM_APPEARANCE_TUNING_STORAGE_KEY)
                .ok()
                .flatten()
                .and_then(|bytes| serde_json::from_slice::<AppearanceTuning>(&bytes).ok())
                .map(|mut t| {
                    t.sanitize();
                    t
                })
                .unwrap_or_default();
            (prefs, appearance_tuning)
        };
        let cached_runtime_palette_brightness = appearance_tuning.dark_brightness;
        let cached_runtime_palette_json = resolve_runtime_palette_json(
            appearance_tuning.use_system_dynamic_color,
            cached_runtime_palette_brightness,
        );

        let project_root = {
            #[cfg(target_os = "ios")]
            {
                if !has_user_root_override {
                    std::env::var_os("HOME")
                        .map(|h| PathBuf::from(h).join("Documents").join("Projects"))
                        .unwrap_or_else(|| user_data_dir.join("projects"))
                } else {
                    user_data_dir.join("projects")
                }
            }
            #[cfg(not(target_os = "ios"))]
            {
                user_data_dir.join("projects")
            }
        };
        let project_store = ProjectStore::new(project_root).unwrap_or_else(|_| {
            #[cfg(not(target_family = "wasm"))]
            let fallback = std::env::temp_dir().join("misarin2-projects");
            #[cfg(target_family = "wasm")]
            let fallback = PathBuf::from("misarin2-projects");
            ProjectStore::new(fallback).expect("temp project store")
        });
        #[cfg(target_os = "ios")]
        if !has_user_root_override {
            let legacy_project_root = user_data_dir.join("projects");
            project_store.migrate_legacy_root(&legacy_project_root);
        }

        let init_locale: &'static str = match prefs.locale_override {
            Some(LocaleOverride::ZhCn) => "zh-Hans",
            Some(LocaleOverride::ZhTw) => "zh-Hant",
            Some(LocaleOverride::En) => "en",
            Some(LocaleOverride::Ja) => "ja",
            Some(LocaleOverride::Ko) => "ko",
            None => crate::i18n::Locale::from_tag(&bern::platform::ui_language()).tag(),
        };
        let default_w = u32::from(prefs.new_canvas_width).clamp(1, 16000);
        let default_h = u32::from(prefs.new_canvas_height).clamp(1, 16000);

        // Resolve file-backed brush resources alongside font discovery and
        // document allocation. Bern platform services stay on the calling thread.
        let load_brushes = || {
            #[allow(unused_mut)]
            let mut brush_library = BrushLibrary::load(
                &assets_dir.join("brushes"),
                &assets_dir.join("brush_shapes"),
                Some(&user_data_dir),
            )
            .unwrap_or_else(|_| {
                BrushLibrary::load(
                    &assets_dir.join("brushes"),
                    &assets_dir.join("brush_shapes"),
                    None,
                )
                .expect("builtin brush library")
            });
            #[cfg(target_family = "wasm")]
            {
                if let Ok(Some(bytes)) =
                    bern::storage::Store::host().read(WASM_BRUSH_LIBRARY_STORAGE_KEY)
                {
                    let _ = brush_library.apply_state_json(&bytes);
                }
            }
            brush_library
        };
        let load_patterns = || {
            let library = BrushPatternLibrary::load_from_dir(&user_data_dir.join("patterns"));
            let mut previews = HashMap::new();
            Self::register_pattern_previews(&library, &mut previews);
            (library, previews)
        };
        let new_document = || {
            let mut doc = LiveDocument::new_localized(
                crate::i18n::untitled_canvas_title(init_locale, 1),
                default_w,
                default_h,
                prefs.new_canvas_background_color,
                init_locale,
            );
            // Capture the initial recording in the same job as the canvas.
            // Its pixels and metadata are ready before the first input event.
            let res = crate::timelapse::resolution_from_u8(
                appearance_tuning.timelapse_default_resolution,
            );
            let mut timelapse = crate::timelapse::TimelapseRuntime::new(&user_data_dir, res);
            Self::ensure_doc_timelapse(&mut timelapse, &mut doc, &appearance_tuning);
            (doc, timelapse)
        };
        let load_fonts = || {
            // While the model worker opens the shared font database, request
            // the platform families on the engine's original thread.
            let host_fonts = bern::platform::system_fonts().unwrap_or_default();
            let mut text_engine = TextEngine::new_with_system_fonts();
            let (available_text_fonts, system_font_paths) =
                merge_system_fonts(&mut text_engine, host_fonts);
            let default_text_font = pick_default_text_font(&available_text_fonts);
            (
                text_engine,
                available_text_fonts,
                system_font_paths,
                default_text_font,
            )
        };

        // Plugin initialization captures the current Bern waker. Only the
        // independent asset snapshots should cross the thread boundary.
        let prepare_models = |plugins: &PluginManager| {
            let bedrock_vfs = plugins.plugin_assets_vfs("minecraft-bedrock-3d");
            let bedrock_dir = plugins.plugin_assets_dir("minecraft-bedrock-3d");
            let cube_vfs = plugins.plugin_assets_vfs("cube-3d-text");
            let cube_dir = plugins.plugin_assets_dir("cube-3d-text");
            let assets_dir = &assets_dir;
            move || {
                let bedrock_host = BedrockHost::load_with_plugin_assets(
                    assets_dir,
                    bedrock_dir.as_deref(),
                    bedrock_vfs.as_deref(),
                );
                let cube3d_host = Cube3dHost::load_with_plugin_assets(
                    assets_dir,
                    cube_dir.as_deref(),
                    cube_vfs,
                    true,
                );
                (bedrock_host, cube3d_host)
            }
        };

        #[cfg(not(target_family = "wasm"))]
        let (assets, (doc, timelapse), plugins, models, fonts) = std::thread::scope(|scope| {
            let assets = scope.spawn(|| rayon::join(load_brushes, load_patterns));
            let document = scope.spawn(new_document);
            let plugins = PluginManager::initialize(&user_data_dir);
            let models = scope.spawn(prepare_models(&plugins));
            let fonts = load_fonts();
            (
                assets.join().unwrap(),
                document.join().unwrap(),
                plugins,
                models.join().unwrap(),
                fonts,
            )
        });
        #[cfg(target_family = "wasm")]
        let (assets, (doc, timelapse), plugins, models, fonts) = {
            let plugins = PluginManager::initialize(&user_data_dir);
            let models = prepare_models(&plugins)();
            (
                (load_brushes(), load_patterns()),
                new_document(),
                plugins,
                models,
                load_fonts(),
            )
        };
        let (brush_library, (pattern_library, brush_pattern_preview_urls)) = assets;
        let (bedrock_host, cube3d_host) = models;
        let (text_engine, available_text_fonts, system_font_paths, default_text_font) = fonts;
        // Opening an anime card/studio owns loading the model and its morphs.
        // The painting workspace only needs the localized pose descriptors.
        let anime_pose_host = AnimePoseHost::new(&user_data_dir);
        let mut anime_pose_state =
            crate::anime_pose_host::default_anime_pose_state_localized(init_locale);
        let (_, _, pose_distance, pose_target_y, _) =
            misa_rin_creative::AnimeCameraPreset::FrontFull.default_camera();
        anime_pose_state.studio_viewport_url = mem_images::blank_placeholder();
        anime_pose_host.sync_pose_and_selection_to_state(&mut anime_pose_state, init_locale);

        let handref_host = HandRefHost::new(&user_data_dir);
        let handref_models = handref_host.scan_models_status();
        let handref_state = default_handref_state_localized(
            &handref_models,
            handref_host.active_cloth_backend_name(),
            init_locale,
        );

        let sel_id = brush_library.selected_id().to_string();
        let brush_editor_draft = brush_library
            .presets()
            .iter()
            .find(|p| p.id == sel_id)
            .or_else(|| brush_library.presets().first())
            .map(|p| brush_preset_to_info(p, brush_library.is_built_in(&p.id)))
            .unwrap_or_else(|| brush_preset_to_info(&BrushPreset::default(), true));

        let bedrock_anim_infos = bedrock_host.animation_infos_localized(init_locale);
        let bedrock_default_anim = bedrock_host.default_animation_name();
        let bedrock_state = BedrockState {
            model_kind: BedrockModelKind::Steve,
            model_name: bedrock_host.model_display_name(BedrockModelKind::Steve),
            active_animation: bedrock_default_anim,
            animations: bedrock_anim_infos,
            playing: false,
            anim_time_sec: 0.0,
            yaw_deg: 25.0,
            pitch_deg: 12.0,
            zoom: 1.0,
            view_mode: BedrockViewMode::Single,
            preview_url: mem_images::blank_placeholder(),
            bake: {
                let mut bake = default_bedrock_bake_state();
                apply_atmosphere_to_bake_state(&mut bake, BakeAtmosphere::DawnWater);
                bake.quality = BakeQuality::Standard;
                bake.resolution = BakeResolution::FullHd;
                bake.viewport_id = "bedrock:bake".to_string();
                bake
            },
        };
        let bedrock_actions_state = BedrockActionsModalState {
            card_id: String::new(),
            viewport_id: "bedrock:actions".to_string(),
            viewport_revision: 0,
            preview_url: mem_images::blank_placeholder(),
            search: String::new(),
            category: "all".to_string(),
            selected_animation: String::new(),
            filtered_animations: bedrock_state.animations.clone(),
        };

        let initial_cube_text = "MisaRin";
        let cube_default_font = cube3d_host.default_font_id_for_text(initial_cube_text);
        let mut initial_cube_obj =
            default_cube_object("obj_1", initial_cube_text, &cube_default_font);
        if let Some(preset) = cube3d_host.get_material_preset("gradient_blue") {
            preset.apply_to_object(&mut initial_cube_obj);
        }
        let cube_available_fonts = cube3d_host.available_fonts();
        let cached_cube3d_font_items: Vec<NamedOption> = cube_available_fonts
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        let initial_face_slot = get_face_slot(&initial_cube_obj, &CubeMaterialFace::Front);
        let cube3d_state = Cube3dTextState {
            active_object: initial_cube_obj.clone(),
            active_face: CubeMaterialFace::Front,
            active_face_slot: initial_face_slot,
            objects: vec![initial_cube_obj],
            selected_object_id: "obj_1".to_string(),
            global_font_id: cube_default_font,
            available_fonts: cube_available_fonts,
            font_items: Vec::new(),
            material_presets: cube3d_host.material_preset_names(),
            selected_material_preset: "gradient_blue".to_string(),
            camera_yaw_deg: 18.0,
            camera_pitch_deg: 12.0,
            camera_zoom: 1.0,
            transparent_bg: true,
            ssaa_2x: true,
            trim_transparent: true,
            preview_url: mem_images::blank_placeholder(),
            viewport_id: "cube3d:preview".to_string(),
            viewport_revision: 0,
            output_width: 1600,
            output_height: 900,
            fov_deg: 35.0,
            export_format: CubeExportFormat::Png,
            suggested_export_name: "cube_3d_text.png".to_string(),
        };

        let panels = WorkspacePanelsState {
            layout: layout_from_pref(prefs.workspace_layout),
            left_panel_open: true,
            right_panel_open: true,
            color_panel_open: true,
            layer_panel_open: true,
            brush_panel_open: true,
            navigator_open: true,
            reference_panel_open: false,
            reference_open_revision: 0,
            palette_open_revision: 0,
            command_palette_close_revision: 0,
            bedrock_panel_open: false,
            sai2_tool_panel_split: prefs.sai2_tool_panel_split,
            sai2_layer_panel_width_split: prefs.sai2_layer_panel_width_split,
            floating_color_panel_height: prefs.floating_color_panel_height.unwrap_or(280.0),
            sai2_color_panel_height: prefs.sai2_color_panel_height.unwrap_or(260.0),
        };

        let nc_w = (prefs.new_canvas_width as i64).clamp(1, 16000);
        let nc_h = (prefs.new_canvas_height as i64).clamp(1, 16000);
        let nc_bg = prefs.new_canvas_background_color as i64;
        let (nc_px, nc_py, nc_pw, nc_ph, nc_meta) = compute_new_canvas_preview_metrics(nc_w, nc_h);
        let new_canvas = NewCanvasState {
            category: NewCanvasCategory::All,
            title: String::new(),
            width: nc_w,
            height: nc_h,
            background_argb: nc_bg,
            lock_aspect: false,
            clipboard_width: 0,
            clipboard_height: 0,
            selected_preset_id: match_new_canvas_preset_id(nc_w, nc_h, 0, 0),
            preview_x: nc_px,
            preview_y: nc_py,
            preview_width: nc_pw,
            preview_height: nc_ph,
            preview_meta: nc_meta,
            checker_preview_url: bern::media::MediaSource::new(String::new()),
            presets: Vec::new(),
        };
        let new_canvas_aspect_ratio = nc_w as f64 / nc_h as f64;

        let export_options = ExportDialogState {
            mode: ExportModeKind::Bitmap,
            bitmap_format: BitmapExportFormat::Png,
            width: default_w as i64,
            height: default_h as i64,
            scale: 1.0,
            resample: ResampleMode::Nearest,
            webp_lossless: false,
            webp_quality: 85,
            edge_softening_enabled: false,
            edge_softening_level: 1,
            vector_max_colors: 8,
            vector_simplify_epsilon: 1.2,
        };

        let cached_font_items: Vec<NamedOption> = available_text_fonts
            .iter()
            .cloned()
            .map(|name| NamedOption { name })
            .collect();
        let text_tool = TextToolState {
            session_active: false,
            session_seq: 0,
            editing_layer_id: None,
            text: String::new(),
            origin_x: (default_w as f64 * 0.1).round(),
            origin_y: (default_h as f64 * 0.1).round(),
            font_family: default_text_font,
            font_size: 48.0,
            line_height: 1.2,
            letter_spacing: 0.0,
            align: TextAlign::Left,
            orientation: TextOrientation::Horizontal,
            antialias: true,
            stroke_enabled: false,
            stroke_width: 2.0,
            stroke_color_argb: 0xFFFF_FFFFu32 as i64,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            rotation_deg: 0.0,
            box_width: None,
            box_height: None,
            is_box_mode: false,
            can_undo: false,
            can_redo: false,
            has_preedit: false,
            available_fonts: available_text_fonts,
            font_items: Vec::new(),
        };

        let init_prim = prefs.primary_color;
        let (init_ph, _, _) = rgb_to_hsv_f64(
            ((init_prim >> 16) & 0xff) as u8,
            ((init_prim >> 8) & 0xff) as u8,
            (init_prim & 0xff) as u8,
        );
        let actions = crate::actions::ActionsRuntime::load(&user_data_dir);
        let scene3d_templates = scan_scene3d_templates(&user_data_dir.join("scene3d_templates"));
        let palette_library_path = user_data_dir.join("palettes").join("palettes_library.json");
        let (palette_cards, active_palette_id) = load_palette_library_cards(&palette_library_path);
        let filter_generation = Arc::new(AtomicU64::new(0));
        let filter_worker = FilterAsyncWorker::new(Arc::clone(&filter_generation));
        let symmetry = SymmetryState {
            mode: SymmetryMode::Off,
            enabled: false,
            visible: true,
            axis_x: default_w as f64 * 0.5,
            axis_y: default_h as f64 * 0.5,
            radial_count: 6,
        };
        let bucket_solid_preview_url =
            render_bucket_texture_preview("bucket_tex_solid", BucketTextureKind::Solid, 7.0, 42.0);
        let bucket_screentone_preview_url = render_bucket_texture_preview(
            "bucket_tex_screentone",
            BucketTextureKind::Screentone,
            7.0,
            42.0,
        );
        let bucket_manga_grid_preview_url = render_bucket_texture_preview(
            "bucket_tex_manga_grid",
            BucketTextureKind::MangaGrid,
            3.0,
            35.0,
        );
        let bucket_texture_preview_url = if prefs.bucket_texture == BucketTexturePreference::Solid {
            bucket_solid_preview_url.clone()
        } else {
            render_active_bucket_texture_preview(
                prefs.bucket_texture,
                prefs.bucket_pattern_size,
                prefs.bucket_pattern_density,
            )
        };
        let spray_solid_preview_url = render_spray_texture_preview(
            "spray_tex_solid",
            SprayTextureKind::Solid,
            SprayHalftoneParams::default(),
        );
        let spray_screentone_preview_url = render_spray_texture_preview(
            "spray_tex_screentone",
            SprayTextureKind::Screentone,
            SprayHalftoneParams::default(),
        );
        let spray_texture_preview_url = if prefs.spray_texture == SprayTexturePreference::Solid {
            spray_solid_preview_url.clone()
        } else {
            render_active_spray_texture_preview(&prefs)
        };
        let scatter_circle_preview_url = render_scatter_texture_preview(
            "scatter_tex_circle",
            ScatterTextureKind::Circle,
            1.0,
            0.0,
            100,
        );
        let scatter_leaf_preview_url = render_scatter_texture_preview(
            "scatter_tex_leaf",
            ScatterTextureKind::Leaf,
            1.0,
            0.0,
            100,
        );
        let scatter_texture_preview_url = render_active_scatter_texture_preview(&prefs);
        let custom_bucket_plaid_presets = {
            #[cfg(not(target_family = "wasm"))]
            {
                misa_rin_formats::bucket_plaid::load_custom_plaid_presets(&user_data_dir)
                    .unwrap_or_default()
            }
            #[cfg(target_family = "wasm")]
            {
                Vec::new()
            }
        };
        let mut core = Self {
            assets_dir,
            shortcut_profile: crate::shortcuts::ShortcutProfile::load(&user_data_dir),
            shortcut_offer: None,
            shortcut_conflict: String::new(),
            shortcut_query: String::new(),
            brush_resize: None,
            user_data_dir,
            preferences_path,
            prefs,
            appearance_tuning: appearance_tuning.clone(),
            project_store,
            brush_library,
            pattern_library,
            text_engine,
            system_font_paths,
            bedrock_host,
            anime_pose_host,
            handref_host,
            cube3d_host,
            documents: vec![doc],
            active_doc_index: 0,
            clipboard: None,
            clipboard_revision: 0,
            has_os_clipboard_image: false,
            os_clipboard_probe_available: false,
            os_clipboard_synced_from_app: false,
            last_clipboard_probe_ms: -10_000.0,
            touch_mod_shift: false,
            touch_mod_alt: false,
            touch_mod_ctrl: false,
            touch_eyedropper_oneshot: false,
            crop: None,
            active_tool: CanvasTool::Pen,
            previous_tool: CanvasTool::Pen,
            previous_non_eraser_tool: CanvasTool::Pen,
            shape_variant: ShapeVariant::Rectangle,
            selection_shape: SelectionShape::Rectangle,
            selection_additive: false,
            selection_subtract: false,
            selection_pen_mode: SelectionPenMode::Add,
            selection_pen_size: 24.0,
            vector_pen_mode: VectorPenMode::Path,
            vector_pen_rubber_band: true,
            vector_pen_auto_add_delete: true,
            secondary_color_argb: 0xFFFF_FFFF,
            primary_hue_deg: init_ph,
            color_picker_mode: ColorPickerMode::Square,
            recent_colors_argb: vec![
                0xFF00_0000,
                0xFFFF_FFFF,
                0xFFFF_0000,
                0xFF00_00FF,
                0xFF00_FF00,
            ],
            last_recent_drag_push: None,
            palette_revision: 0,
            palette_cards,
            active_palette_id,
            palette_extract_count: 8,
            palette_library_path,
            reference_cards: Vec::new(),
            active_reference_id: String::new(),
            panels,
            active_dialog: if appearance_tuning.onboarding_completed {
                DialogKind::None
            } else {
                DialogKind::Onboarding
            },
            status_notice: String::new(),
            external_ai_available: bern::external_ai::available(),
            external_ai_copy_notice: String::new(),
            svg_raster_size_px: 1024,
            pending_svg_path: None,
            brush_editor_draft,
            brush_editor_curve_channel: "size".to_string(),
            last_ui_language: bern::platform::ui_language(),
            brush_preview_cache: HashMap::new(),
            brush_preview_urls: HashMap::new(),
            brush_active_preview_urls: HashMap::new(),
            brush_tip_preview_urls: HashMap::new(),
            brush_pattern_preview_urls,
            bucket_solid_preview_url,
            bucket_screentone_preview_url,
            bucket_manga_grid_preview_url,
            bucket_texture_preview_url,
            plugin_bucket_plaid_presets: Vec::new(),
            custom_bucket_plaid_presets,
            bucket_plaid_preset_previews: HashMap::new(),
            bucket_plaid_active_preview: mem_images::blank_placeholder(),
            plaid_editor: PlaidEditorRuntime::default(),
            bucket_drag_session: None,
            next_custom_plaid_seq: 0,
            spray_solid_preview_url,
            spray_screentone_preview_url,
            spray_texture_preview_url,
            scatter_circle_preview_url,
            scatter_leaf_preview_url,
            scatter_texture_preview_url,
            symmetry,
            text_tool,
            text_editor: TextEditorState::default(),
            cached_font_items,
            cached_cube3d_font_items,
            fonts_revision: 1,
            bedrock_state,
            anime_pose_state,
            handref_state,
            bedrock_preview_doc_id: String::new(),
            bedrock_preview_doc_revision: 0,
            bedrock_preview_gen: 0,
            bedrock_bake_preview_gen: 0,
            cube3d_state,
            cube3d_preview_gen: 0,
            new_canvas,
            new_canvas_aspect_ratio,
            new_canvas_checker_key: (0, 0),
            export_options,
            preferences_tab: PreferencesTab::General,
            preferences_search_query: String::new(),
            highlighted_pref_item: PreferenceItemId::None,
            highlighted_shortcut_id: String::new(),
            pref_highlight_seq: 0,
            preferences_snapshot: None,
            stylus_diagnostics_log: Vec::new(),
            recent_projects: Vec::new(),
            autosave_projects: Vec::new(),
            cached_autosave_total_bytes: 0,
            project_lists_refresh_in_flight: false,
            hover_x: 0.0,
            hover_y: 0.0,
            hover_active: false,
            hover_z: 0.0,
            hover_tilt_x: 0.0,
            hover_tilt_y: 0.0,
            hover_altitude_deg: 90.0,
            hover_azimuth_deg: 0.0,
            hover_barrel_rotation_deg: 0.0,
            stylus_last_kind: String::new(),
            stylus_last_device: String::new(),
            stylus_last_raw_pressure: 0.0,
            stylus_last_mapped_pressure: 0.0,
            stylus_last_tilt_x: 0.0,
            stylus_last_tilt_y: 0.0,
            stylus_last_altitude_deg: 90.0,
            stylus_last_azimuth_deg: 0.0,
            stylus_last_barrel_rotation_deg: 0.0,
            stylus_last_timestamp_ms: 0.0,
            stylus_sample_count: 0,
            stylus_last_interaction: String::new(),
            stylus_squeeze_active: false,
            apple_pencil_double_tap_action: PencilAction::SwitchEraser,
            apple_pencil_squeeze_action: PencilAction::ToggleColorPanel,
            apple_pencil_hover_preview_enabled: true,
            canvas_view_w: 960.0,
            canvas_view_h: 640.0,
            canvas_ruler_px: 18.0,
            canvas_viewport_explicit: false,
            last_hover_canvas_pos: None,
            live_hover_cursor: None,
            #[cfg(not(target_family = "wasm"))]
            hover_copy: None,
            text_layer_guard: None,
            text_layer_guard_gen: 0,
            presented_cursor_diameter: None,
            hover_text_layer_id: None,
            text_drag_start_origin: Point2::ZERO,
            last_eyedropper_wake_ms: -1000.0,
            last_stroke_latency_ms: None,
            bridge_mutated: false,
            cached_runtime_palette_json,
            cached_runtime_palette_brightness,
            bedrock_cached_skin: None,
            thumb_debouncer: ThumbDebouncer::new(),
            bedrock_worker: BedrockAsyncWorker::new(),
            bedrock_bake_worker: BedrockBakeAsyncWorker::new(),
            #[cfg(target_family = "wasm")]
            wasm_bake_session: None,
            cube3d_worker: Cube3dAsyncWorker::new(),
            anime_pose_worker: AnimePoseAsyncWorker::new(),
            anime_pose_studio_gen: 0,
            anime_pose_card_gens: HashMap::new(),
            #[cfg(not(target_family = "wasm"))]
            anime_pose_dl_progress: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            #[cfg(not(target_family = "wasm"))]
            anime_pose_dl_rx: None,
            #[cfg(not(target_family = "wasm"))]
            anime_pose_photo_rx: None,
            handref_worker: handref::HandRefAsyncWorker::new(),
            handref_studio_gen: 0,
            handref_card_gens: HashMap::new(),
            handref_cloth_settle_ticks: 0,
            #[cfg(not(target_family = "wasm"))]
            handref_photo_rx: None,
            #[cfg(not(target_family = "wasm"))]
            handref_dl_progress: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            #[cfg(not(target_family = "wasm"))]
            handref_dl_rx: None,
            filter_generation,
            filter_worker,
            stroke_smoother: ActiveStrokeSmootherState::default(),
            pending_opacity_undo: None,
            pending_perspective_undo: None,
            pending_text_draft_undo: None,
            scene3d_orbit_mode: false,
            scene3d_panel_expanded: false,
            scene3d_camera_drag: None,
            pending_scene3d_interactive_render: None,
            scene3d_preview_initial_meta: None,
            scene3d_selected_feature_part: misa_rin_creative::Scene3dFeaturePart::Head,
            scene3d_selected_feature_side: misa_rin_creative::Scene3dFeatureSide::Both,
            scene3d_quad_view_open: false,
            scene3d_quad_view_version: 0,
            scene3d_quad_view_urls: [
                mem_images::blank_placeholder(),
                mem_images::blank_placeholder(),
                mem_images::blank_placeholder(),
                mem_images::blank_placeholder(),
            ],
            scene3d_gizmo_mode: misa_rin_creative::Scene3dGizmoMode::None,
            scene3d_gizmo_active_axis: None,
            scene3d_gizmo_drag: None,
            scene3d_templates,
            actions,
            timelapse,
            plugins,
            floating_cards: Vec::new(),
            plugin_modal: default_plugin_modal_state(),
            next_card_z_order: 1,
            next_card_seq: 1,
            bedrock_scenes: HashMap::new(),
            anime_pose_scenes: HashMap::new(),
            anime_pose_studio_base_distance: pose_distance as f64,
            anime_pose_studio_target_x: 0.0,
            anime_pose_studio_target_y: pose_target_y as f64,
            anime_pose_studio_target_z: 0.0,
            anime_pose_studio_pan_drag_uv: None,
            anime_pose_studio_viewport_w: 560,
            anime_pose_studio_viewport_h: 520,
            handref_scenes: HashMap::new(),
            handref_studio_viewport_w: 560,
            handref_studio_viewport_h: 520,
            bedrock_actions_state,
            bedrock_actions_yaw_deg: 25.0,
            bedrock_actions_pitch_deg: 12.0,
            bedrock_actions_zoom: 1.0,
            bedrock_actions_anim_time_sec: 0.0,
            bedrock_actions_viewport_w: 768,
            bedrock_actions_viewport_h: 768,
            bedrock_actions_gen: 0,
            bedrock_bake_viewport_w: 560,
            bedrock_bake_viewport_h: 420,
            bedrock_bake_custom_mesh: None,
            cube3d_viewport_w: 560,
            cube3d_viewport_h: 360,
            bedrock_synced_doc: (String::new(), 0),
        };
        let startup_locale = core.effective_locale_tag();
        core.plugins.set_locale(startup_locale);
        core.sync_brush_pack_plugins();
        core.sync_palette_pack_plugins();
        core.sync_bucket_texture_plugins();
        let active_id = core.brush_library.selected_id().to_string();
        core.sync_brush_editor_draft_from_id(&active_id);
        core.refresh_project_lists();
        // The 3D dialogs request their first preview from their normal render
        // workers when mounted, with the actual viewport and document.
        core
    }

    /// Ensure the active document is registered with the dual-track timelapse runtime
    /// and has an initial baseline frame captured when recording is enabled.
    pub fn ensure_active_doc_timelapse(&mut self) {
        Self::ensure_doc_timelapse(
            &mut self.timelapse,
            &mut self.documents[self.active_doc_index],
            &self.appearance_tuning,
        );
    }

    pub(super) fn ensure_doc_timelapse(
        timelapse: &mut crate::timelapse::TimelapseRuntime,
        doc: &mut LiveDocument,
        tuning: &AppearanceTuning,
    ) {
        timelapse.ensure_doc_registered(
            &doc.id,
            tuning.timelapse_auto_record,
            crate::timelapse::resolution_from_u8(tuning.timelapse_default_resolution),
            tuning.timelapse_embed_in_rin,
        );
        let needs_baseline = timelapse
            .docs
            .get(&doc.id)
            .is_some_and(|m| m.recording_enabled && !m.initialized);
        if needs_baseline {
            let ts = (misa_rin_formats::rin::now_micros() / 1000).max(0) as u64;
            timelapse.capture_commit_frame(
                doc,
                0,
                None,
                Some(crate::timelapse::make_simple_action_event(
                    misa_rin_formats::timelapse::TimelapseActionCategory::Canvas,
                    "画布初始状态",
                    format!("{} × {}", doc.width, doc.height),
                    "canvas:init",
                )),
                true,
                ts,
            );
        }
    }

    /// Capture a committed timelapse frame for the active document (no-op if recording disabled).
    pub fn capture_active_timelapse_commit(
        &mut self,
        flags: u8,
        dirty_rect_hint: Option<(u32, u32, u32, u32)>,
        action: Option<misa_rin_formats::timelapse::TimelapseActionEvent>,
        include_thumb: bool,
    ) {
        self.ensure_active_doc_timelapse();
        let doc = &mut self.documents[self.active_doc_index];
        let ts = (misa_rin_formats::rin::now_micros() / 1000).max(0) as u64;
        self.timelapse
            .capture_commit_frame(doc, flags, dirty_rect_hint, action, include_thumb, ts);
    }

    /// Build a `.rin` `ProjectDocument` for saving the document at `index`, optionally embedding
    /// the timelapse bundle when `embed_in_rin` is enabled for that document.
    pub fn build_project_document_for_save_at(
        &mut self,
        index: usize,
    ) -> misa_rin_formats::rin::ProjectDocument {
        let mut proj = self.documents[index].to_project_document();
        let doc_id = proj.id.clone();
        proj.timelapse_bundle = self.timelapse.export_embedded_bundle(&doc_id);
        proj
    }

    /// Build a `.rin` `ProjectDocument` for saving, optionally embedding the timelapse bundle
    /// when `embed_in_rin` is enabled for the active document.
    pub fn build_project_document_for_save(&mut self) -> misa_rin_formats::rin::ProjectDocument {
        self.build_project_document_for_save_at(self.active_doc_index)
    }

    /// Compute the canonical suggested filename stem (without extension) for the document at `index`.
    pub fn suggested_document_stem_at(&self, index: usize) -> String {
        let doc = &self.documents[index];
        let existing_stem = doc
            .path
            .as_deref()
            .and_then(crate::file_io::readable_file_stem);
        let ts = if doc.created_at_micros > 0 {
            doc.created_at_micros
        } else {
            doc.updated_at_micros
        };
        misa_rin_formats::project_store::suggest_document_stem(
            &doc.title,
            existing_stem.as_deref(),
            ts,
        )
    }

    /// Active export artwork extension (`"png"`, `"webp"`, or `"svg"`).
    pub fn active_export_artwork_extension(&self) -> &'static str {
        match self.export_options.mode {
            misa_rin_protocol::misarin::ExportModeKind::Vector => "svg",
            misa_rin_protocol::misarin::ExportModeKind::Bitmap => {
                match self.export_options.bitmap_format {
                    misa_rin_protocol::misarin::BitmapExportFormat::Png => "png",
                    misa_rin_protocol::misarin::BitmapExportFormat::Webp => "webp",
                }
            }
        }
    }

    /// Whether closing or quitting the application should ask the user about unsaved content
    /// or block accidental exit while a timelapse video export is in progress.
    pub fn should_confirm_exit(&self) -> bool {
        if self.timelapse.exporting {
            return true;
        }
        match self.appearance_tuning.exit_confirm_mode {
            PrefExitConfirmMode::Never => false,
            PrefExitConfirmMode::CurrentCanvas => self.active_doc().dirty,
            PrefExitConfirmMode::AllCanvases => self.documents.iter().any(|d| d.dirty),
        }
    }

    /// Localized heading displayed by the native close/quit confirmation dialog.
    pub fn exit_confirm_message(&self) -> String {
        let locale = self.effective_locale_tag();
        if self.timelapse.exporting {
            return match locale {
                "zh-Hant" => "正在匯出作畫過程影片，請等待匯出完成後再關閉視窗。".to_string(),
                "en" => {
                    "Timelapse video export is in progress. Wait for it to finish before closing."
                        .to_string()
                }
                "ja" => {
                    "タイムラプス動画を書き出し中です。完了してからウィンドウを閉じてください。"
                        .to_string()
                }
                "ko" => {
                    "타임랩스 비디오를 내보내는 중입니다. 완료된 후 창을 닫아 주세요.".to_string()
                }
                _ => "正在导出作画过程视频，请等待导出完成后再关闭窗口。".to_string(),
            };
        }
        let (dirty_count, single_title) = match self.appearance_tuning.exit_confirm_mode {
            PrefExitConfirmMode::Never => (0, self.active_doc().title.as_str()),
            PrefExitConfirmMode::CurrentCanvas => {
                let doc = self.active_doc();
                (usize::from(doc.dirty), doc.title.as_str())
            }
            PrefExitConfirmMode::AllCanvases => {
                let mut count = 0usize;
                let mut first_dirty_title = self.active_doc().title.as_str();
                for d in &self.documents {
                    if d.dirty {
                        if count == 0 {
                            first_dirty_title = d.title.as_str();
                        }
                        count += 1;
                    }
                }
                (count, first_dirty_title)
            }
        };
        if dirty_count > 1 {
            match locale {
                "zh-Hant" => {
                    format!("有 {dirty_count} 個畫布存在未儲存的修改，退出前要全部儲存嗎？")
                }
                "en" => format!(
                    "You have {dirty_count} canvases with unsaved changes. Save all before quitting?"
                ),
                "ja" => format!(
                    "{dirty_count} 件のキャンバスに未保存の変更があります。終了前にすべて保存しますか？"
                ),
                "ko" => format!(
                    "저장되지 않은 캔버스가 {dirty_count}개 있습니다. 종료하기 전에 모두 저장하시겠습니까?"
                ),
                _ => format!("有 {dirty_count} 个画布存在未保存的修改，退出前要全部保存吗？"),
            }
        } else {
            match locale {
                "zh-Hant" => format!("畫布「{single_title}」有未儲存的修改，退出前要儲存嗎？"),
                "en" => format!("Save changes to \"{single_title}\" before quitting?"),
                "ja" => format!("終了する前に「{single_title}」の変更を保存しますか？"),
                "ko" => format!("종료하기 전에 \"{single_title}\"의 변경 사항을 저장하시겠습니까?"),
                _ => format!("画布“{single_title}”有未保存的修改，退出前要保存吗？"),
            }
        }
    }

    pub(super) fn build_active_tool_timelapse_event(
        &self,
        tool: &CanvasTool,
        color_argb: u32,
        fill_mode: ModePref,
    ) -> misa_rin_formats::timelapse::TimelapseActionEvent {
        let locale = self.effective_locale_tag();
        let preset = self.active_brush_preset();
        let brush_name = self.brush_library.display_name_for(&preset, locale);
        match tool {
            CanvasTool::Pen => crate::timelapse::make_tool_action_event(
                "画笔",
                Some(&brush_name),
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                &format!("tool:pen:{}", preset.id),
            ),
            CanvasTool::Eraser => crate::timelapse::make_tool_action_event(
                "橡皮擦",
                None,
                Some(self.prefs.eraser_stroke_width),
                None,
                "tool:eraser",
            ),
            CanvasTool::IntersectEraser => crate::timelapse::make_tool_action_event(
                "交叉线橡皮",
                None,
                Some(self.prefs.eraser_stroke_width),
                None,
                "tool:intersect_eraser",
            ),
            CanvasTool::Spray => crate::timelapse::make_tool_action_event(
                "喷枪",
                None,
                Some(self.prefs.spray_stroke_width),
                Some(color_argb),
                "tool:spray",
            ),
            CanvasTool::Scatter => crate::timelapse::make_tool_action_event(
                "散布",
                None,
                Some(self.prefs.scatter_stroke_width),
                Some(color_argb),
                "tool:scatter",
            ),
            CanvasTool::Smudge => crate::timelapse::make_tool_action_event(
                "涂抹",
                None,
                Some(self.prefs.smudge_stroke_width),
                None,
                "tool:smudge",
            ),
            CanvasTool::Grab => crate::timelapse::make_tool_action_event(
                "拖拽",
                None,
                Some(self.prefs.grab_stroke_width),
                None,
                "tool:grab",
            ),
            CanvasTool::Liquify => crate::timelapse::make_tool_action_event(
                "液化",
                None,
                Some(self.prefs.liquify_stroke_width),
                None,
                "tool:liquify",
            ),
            CanvasTool::CurvePen => crate::timelapse::make_tool_action_event(
                "曲线笔",
                Some(&brush_name),
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:curve_pen",
            ),
            CanvasTool::PerspectivePen => crate::timelapse::make_tool_action_event(
                "透视笔",
                Some(&brush_name),
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:perspective_pen",
            ),
            CanvasTool::EncloseFill => crate::timelapse::make_tool_action_event(
                if fill_mode == ModePref::Cross {
                    "穿线涂抹"
                } else {
                    "围住涂抹"
                },
                None,
                None,
                Some(color_argb),
                if fill_mode == ModePref::Cross {
                    "tool:cross_fill"
                } else {
                    "tool:enclose_fill"
                },
            ),
            CanvasTool::Bucket => crate::timelapse::make_tool_action_event(
                "油漆桶填充",
                None,
                None,
                Some(color_argb),
                "tool:bucket",
            ),
            CanvasTool::Shape => crate::timelapse::make_tool_action_event(
                "绘制形状",
                None,
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:shape",
            ),
            CanvasTool::VectorPen => crate::timelapse::make_tool_action_event(
                "钢笔绘制",
                None,
                Some(self.prefs.pen_stroke_width),
                Some(color_argb),
                "tool:vector_pen",
            ),
            CanvasTool::LayerAdjust => crate::timelapse::make_simple_action_event(
                misa_rin_formats::timelapse::TimelapseActionCategory::Layer,
                "移动图层",
                "",
                "tool:layer_adjust",
            ),
            CanvasTool::Selection
            | CanvasTool::Lasso
            | CanvasTool::SelectionPen
            | CanvasTool::MagicWand => crate::timelapse::make_simple_action_event(
                misa_rin_formats::timelapse::TimelapseActionCategory::Selection,
                "编辑选区",
                "",
                "tool:selection",
            ),
            _ => crate::timelapse::make_tool_action_event(
                "绘制",
                None,
                None,
                Some(color_argb),
                "tool:draw",
            ),
        }
    }
}
