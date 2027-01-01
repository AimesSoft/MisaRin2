//! Bern protocol `State` snapshot assembly, ToolSettings projection, and render/performance diagnostics.

use super::*;
use misa_rin_protocol::misarin::{ToolbarConfigState, ToolbarToolItem};

fn toolbar_id_to_canvas_tool(id: &str) -> Option<CanvasTool> {
    match id {
        "selection" => Some(CanvasTool::Selection),
        "lasso" => Some(CanvasTool::Lasso),
        "magic_wand" => Some(CanvasTool::MagicWand),
        "selection_pen" => Some(CanvasTool::SelectionPen),
        "layer_adjust" => Some(CanvasTool::LayerAdjust),
        "crop" => Some(CanvasTool::Crop),
        "pen" => Some(CanvasTool::Pen),
        "perspective_pen" => Some(CanvasTool::PerspectivePen),
        "spray" => Some(CanvasTool::Spray),
        "scatter" => Some(CanvasTool::Scatter),
        "smudge" => Some(CanvasTool::Smudge),
        "grab" => Some(CanvasTool::Grab),
        "liquify" => Some(CanvasTool::Liquify),
        "eraser" => Some(CanvasTool::Eraser),
        "intersect_eraser" => Some(CanvasTool::IntersectEraser),
        "bucket" => Some(CanvasTool::Bucket),
        "enclose_fill" => Some(CanvasTool::EncloseFill),
        "eyedropper" => Some(CanvasTool::Eyedropper),
        "curve_pen" => Some(CanvasTool::CurvePen),
        "vector_pen" => Some(CanvasTool::VectorPen),
        "shape" => Some(CanvasTool::Shape),
        "text" => Some(CanvasTool::Text),
        "hand" => Some(CanvasTool::Hand),
        "rotate" => Some(CanvasTool::Rotate),
        _ => None,
    }
}

fn build_toolbar_config_state(tuning: &AppearanceTuning) -> ToolbarConfigState {
    let mut normalized = tuning.clone();
    normalized.sanitize_toolbar();
    let total_len = normalized.toolbar_tool_order.len();
    let visible_count_usize = total_len.saturating_sub(normalized.toolbar_hidden_tools.len());
    let is_default_order = normalized.is_default_toolbar_order();
    let active_preset = normalized.active_toolbar_preset().to_string();

    let mut items = Vec::with_capacity(total_len);
    let mut visible_items = Vec::with_capacity(visible_count_usize);

    for (idx, id) in normalized.toolbar_tool_order.iter().enumerate() {
        let Some(tool) = toolbar_id_to_canvas_tool(id) else {
            continue;
        };
        let visible = !normalized.toolbar_hidden_tools.iter().any(|h| h == id);
        let entry = ToolbarToolItem {
            id: id.clone(),
            tool,
            visible,
            index: idx as i64,
            prev_index: idx.saturating_sub(1) as i64,
            next_index: (idx + 1).min(total_len.saturating_sub(1)) as i64,
            is_first: idx == 0,
            is_last: idx + 1 == total_len,
            can_hide: !visible || visible_count_usize > 1,
            divider_after: false,
        };
        if visible {
            visible_items.push(entry.clone());
        }
        items.push(entry);
    }

    if is_default_order && visible_items.len() > 1 {
        for i in 0..(visible_items.len() - 1) {
            let g_curr =
                misa_rin_formats::preferences::default_toolbar_tool_group(&visible_items[i].id);
            let g_next =
                misa_rin_formats::preferences::default_toolbar_tool_group(&visible_items[i + 1].id);
            if g_curr != g_next {
                visible_items[i].divider_after = true;
            }
        }
    }

    let compact_visible_items: Vec<ToolbarToolItem> = visible_items
        .iter()
        .take(11)
        .cloned()
        .map(|mut item| {
            item.divider_after = false;
            item
        })
        .collect();

    ToolbarConfigState {
        visible_count: visible_items.len() as i64,
        total_count: items.len() as i64,
        items,
        visible_items,
        compact_visible_items,
        is_default_order,
        active_preset,
    }
}

impl CoreState {
    // Snapshot Builder for Bern Protocol `State`
    // -------------------------------------------------------------------------

    pub(crate) fn brush_size_display(
        tools: &ToolSettings,
    ) -> misa_rin_protocol::misarin::BrushSizeDisplay {
        let (size, pos) = match tools.active_tool {
            CanvasTool::Eraser | CanvasTool::IntersectEraser => {
                (tools.eraser_size, tools.eraser_size_pos)
            }
            CanvasTool::Spray => (tools.spray_size, tools.spray_size_pos),
            CanvasTool::Scatter => (tools.scatter_size, tools.scatter_size_pos),
            CanvasTool::Smudge => (tools.smudge_size, tools.smudge_size_pos),
            CanvasTool::Grab => (tools.grab_size, tools.grab_size_pos),
            CanvasTool::Liquify => (tools.liquify_size, tools.liquify_size_pos),
            CanvasTool::SelectionPen => (tools.selection_pen_size, tools.selection_pen_size_pos),
            _ => (tools.pen_size, tools.pen_size_pos),
        };
        misa_rin_protocol::misarin::BrushSizeDisplay {
            size,
            pos,
            label: format_stroke_size_label(size),
        }
    }

    pub(crate) fn tool_settings(&self) -> ToolSettings {
        let doc = self.active_doc();
        let (pen_min, pen_max) = self.prefs.pen_stroke_slider_range.bounds();
        let (eraser_min, eraser_max) = self.prefs.eraser_stroke_slider_range.bounds();
        let (spray_min, spray_max) = self.prefs.spray_stroke_slider_range.bounds();
        let (scatter_min, scatter_max) = self.prefs.scatter_stroke_slider_range.bounds();
        let pen_size = round_stroke_width(self.prefs.pen_stroke_width);
        let eraser_size = round_stroke_width(self.prefs.eraser_stroke_width);
        let spray_size = round_stroke_width(self.prefs.spray_stroke_width);
        let scatter_size = round_stroke_width(self.prefs.scatter_stroke_width);
        let stabilizer_strength = round_ratio(self.prefs.stroke_stabilizer_strength);
        let streamline_strength = if self.appearance_tuning.feature_streamline {
            round_ratio(self.prefs.streamline_strength)
        } else {
            0.0
        };
        let smudge_size = round_stroke_width_clamped(self.prefs.smudge_stroke_width, 8.0, 500.0);
        let smudge_strength = round_ratio(self.prefs.smudge_strength);
        let smudge_softness = round_ratio(self.prefs.smudge_softness);
        let grab_size = round_stroke_width_clamped(self.prefs.grab_stroke_width, 8.0, 500.0);
        let liquify_size = round_stroke_width_clamped(self.prefs.liquify_stroke_width, 8.0, 500.0);
        let liquify_strength = round_ratio(self.prefs.liquify_strength);
        let liquify_softness = round_ratio(self.prefs.liquify_softness);
        let liquify_mix = round_ratio(self.prefs.liquify_mix);
        let selection_pen_size = round_stroke_width_clamped(self.selection_pen_size, 1.0, 500.0);

        ToolSettings {
            active_tool: self.active_tool.clone(),
            pen_size,
            pen_size_label: format_stroke_size_label(pen_size),
            pen_size_pos: size_to_log_pos(pen_size, pen_min, pen_max),
            pen_slider_range: slider_range_from_pref(self.prefs.pen_stroke_slider_range),
            eraser_size,
            eraser_size_label: format_stroke_size_label(eraser_size),
            eraser_size_pos: size_to_log_pos(eraser_size, eraser_min, eraser_max),
            eraser_slider_range: slider_range_from_pref(self.prefs.eraser_stroke_slider_range),
            global_eraser_mode: self.prefs.brush_tools_eraser_mode,
            stabilizer_strength,
            stabilizer_pct: ratio_to_pct(stabilizer_strength),
            streamline_enabled: self.appearance_tuning.feature_streamline
                && self.prefs.streamline_strength > 0.0,
            streamline_strength,
            streamline_pct: ratio_to_pct(streamline_strength),
            stylus_pressure_enabled: self.prefs.stylus_pressure_enabled,
            stylus_pressure_curve: self.prefs.stylus_pressure_curve,
            brush_cursor_follows_pressure: self.prefs.brush_cursor_follows_pressure,
            eyedropper_ignore_layer_effects: self.prefs.eyedropper_ignore_layer_effects,
            touch_drawing_enabled: self.prefs.touch_drawing_enabled,
            block_ui_touch_while_drawing: self.prefs.block_ui_touch_while_drawing,
            simulate_pressure: self.appearance_tuning.feature_virtual_pressure
                && self.prefs.simulate_pen_pressure,
            pen_antialias_level: self.prefs.pen_antialias_level as i64,
            spray_size,
            spray_size_label: format_stroke_size_label(spray_size),
            spray_size_pos: size_to_log_pos(spray_size, spray_min, spray_max),
            spray_slider_range: slider_range_from_pref(self.prefs.spray_stroke_slider_range),
            spray_mode: spray_mode_from_pref(self.prefs.spray_mode),
            spray_texture: spray_texture_from_pref(self.prefs.spray_texture),
            spray_flow: i64::from(self.prefs.spray_flow),
            spray_flow_pos: range_u8_to_pos(self.prefs.spray_flow, 1, 100),
            spray_hardness: i64::from(self.prefs.spray_hardness),
            spray_hardness_pos: f64::from(self.prefs.spray_hardness),
            spray_screentone_spacing: self.prefs.spray_screentone_spacing,
            spray_screentone_spacing_pos: size_to_log_pos(
                self.prefs.spray_screentone_spacing,
                SPRAY_SCREENTONE_MIN_SPACING,
                SPRAY_SCREENTONE_MAX_SPACING,
            ),
            spray_screentone_spacing_label: format_bucket_pattern_size(
                self.prefs.spray_screentone_spacing,
            ),
            spray_screentone_angle: i64::from(self.prefs.spray_screentone_angle),
            spray_screentone_angle_value: f64::from(self.prefs.spray_screentone_angle),
            spray_screentone_angle_pos: range_u8_to_pos(self.prefs.spray_screentone_angle, 0, 90),
            spray_screentone_softness: i64::from(self.prefs.spray_screentone_softness),
            spray_screentone_softness_pos: f64::from(self.prefs.spray_screentone_softness),
            spray_texture_preview_url: if self.prefs.spray_texture == SprayTexturePreference::Solid
            {
                self.spray_solid_preview_url.clone()
            } else {
                self.spray_texture_preview_url.clone()
            },
            spray_solid_preview_url: self.spray_solid_preview_url.clone(),
            spray_screentone_preview_url: self.spray_screentone_preview_url.clone(),
            scatter_size,
            scatter_size_label: format_stroke_size_label(scatter_size),
            scatter_size_pos: size_to_log_pos(scatter_size, scatter_min, scatter_max),
            scatter_slider_range: slider_range_from_pref(self.prefs.scatter_stroke_slider_range),
            scatter_texture: scatter_texture_from_pref(self.prefs.scatter_texture),
            scatter_particle_size: i64::from(self.prefs.scatter_particle_size),
            scatter_particle_size_value: f64::from(self.prefs.scatter_particle_size),
            scatter_particle_size_pos: range_u8_to_pos(
                self.prefs.scatter_particle_size,
                SCATTER_MIN_PARTICLE_SIZE,
                SCATTER_MAX_PARTICLE_SIZE,
            ),
            scatter_density: i64::from(self.prefs.scatter_density),
            scatter_density_pos: range_u8_to_pos(
                self.prefs.scatter_density,
                SCATTER_MIN_DENSITY,
                SCATTER_MAX_DENSITY,
            ),
            scatter_size_jitter: i64::from(self.prefs.scatter_size_jitter),
            scatter_size_jitter_pos: f64::from(self.prefs.scatter_size_jitter),
            scatter_rotation_jitter: i64::from(self.prefs.scatter_rotation_jitter),
            scatter_rotation_jitter_pos: f64::from(self.prefs.scatter_rotation_jitter),
            scatter_angle: i64::from(self.prefs.scatter_angle),
            scatter_angle_pos: scatter_angle_to_pos(self.prefs.scatter_angle),
            scatter_opacity_jitter: i64::from(self.prefs.scatter_opacity_jitter),
            scatter_opacity_jitter_pos: f64::from(self.prefs.scatter_opacity_jitter),
            scatter_hue_jitter: i64::from(self.prefs.scatter_hue_jitter),
            scatter_hue_jitter_pos: f64::from(self.prefs.scatter_hue_jitter),
            scatter_lightness_jitter: i64::from(self.prefs.scatter_lightness_jitter),
            scatter_lightness_jitter_pos: f64::from(self.prefs.scatter_lightness_jitter),
            scatter_aspect_ratio: i64::from(self.prefs.scatter_aspect_ratio),
            scatter_aspect_ratio_pos: range_u8_to_pos(
                self.prefs.scatter_aspect_ratio,
                SCATTER_MIN_ASPECT_RATIO,
                SCATTER_MAX_ASPECT_RATIO,
            ),
            scatter_texture_preview_url: self.scatter_texture_preview_url.clone(),
            scatter_circle_preview_url: self.scatter_circle_preview_url.clone(),
            scatter_leaf_preview_url: self.scatter_leaf_preview_url.clone(),
            smudge_size,
            smudge_size_pos: size_to_log_pos(smudge_size, 8.0, 500.0),
            smudge_strength,
            smudge_strength_pct: ratio_to_pct(smudge_strength),
            smudge_softness,
            smudge_softness_pct: ratio_to_pct(smudge_softness),
            grab_size,
            grab_size_pos: size_to_log_pos(grab_size, 8.0, 500.0),
            liquify_size,
            liquify_size_pos: size_to_log_pos(liquify_size, 8.0, 500.0),
            liquify_mode: liquify_mode_from_pref(self.prefs.liquify_options.mode),
            liquify_size_pressure: self.prefs.liquify_options.size_pressure,
            liquify_strength_pressure: self.prefs.liquify_options.strength_pressure,
            liquify_hardness: round_ratio(1.0 - liquify_softness),
            liquify_hardness_pct: 100 - ratio_to_pct(liquify_softness),
            liquify_strength,
            liquify_strength_pct: ratio_to_pct(liquify_strength),
            liquify_softness,
            liquify_softness_pct: ratio_to_pct(liquify_softness),
            liquify_mix,
            liquify_blend_pct: ratio_to_pct(liquify_mix),
            shape_variant: self.shape_variant.clone(),
            shape_origin: match self.prefs.shape_tool_origin {
                ShapeOriginPreference::TopLeft => ShapeOrigin::TopLeft,
                ShapeOriginPreference::Center => ShapeOrigin::Center,
            },
            shape_filled: self.prefs.shape_tool_fill_enabled,
            enclose_mode: match self.prefs.enclose.mode {
                ModePref::Enclose => EncloseMode::Enclose,
                ModePref::Cross => EncloseMode::Cross,
            },
            enclose_ignore_exterior: self.prefs.enclose.ignore_exterior,
            enclose_target: match self.prefs.enclose.target {
                TargetPref::WhiteOrTransparent => EncloseTarget::WhiteOrTransparent,
                TargetPref::Transparent => EncloseTarget::Transparent,
                TargetPref::White => EncloseTarget::White,
            },
            enclose_tolerance: self.prefs.enclose.tolerance.into(),
            enclose_tolerance_pos: int_to_linear_pos(self.prefs.enclose.tolerance, 255),
            enclose_gap: self.prefs.enclose.gap.into(),
            enclose_gap_pos: int_to_linear_pos(self.prefs.enclose.gap, 64),
            enclose_expand: self.prefs.enclose.expand.into(),
            enclose_expand_pos: int_to_linear_pos((self.prefs.enclose.expand + 16) as u8, 32),
            enclose_antialias: self.prefs.enclose.antialias.into(),
            enclose_all_layers: self.prefs.enclose.all_layers,
            enclose_canvas_edge: self.prefs.enclose.canvas_edge,
            bucket_tolerance: self.prefs.bucket_tolerance as i64,
            bucket_tolerance_pos: int_to_linear_pos(self.prefs.bucket_tolerance, 255),
            bucket_fill_gap: self.prefs.bucket_fill_gap as i64,
            bucket_gap_pos: int_to_linear_pos(self.prefs.bucket_fill_gap, 64),
            bucket_antialias_level: self.prefs.bucket_antialias_level as i64,
            bucket_sample_all_layers: self.prefs.bucket_sample_all_layers,
            bucket_contiguous: self.prefs.bucket_contiguous,
            bucket_swallow_color_line: self.prefs.bucket_swallow_color_line,
            bucket_swallow_mode: swallow_mode_from_pref(self.prefs.bucket_swallow_color_line_mode),
            bucket_texture: bucket_texture_from_pref(self.prefs.bucket_texture),
            bucket_pattern_size: self.prefs.bucket_pattern_size,
            bucket_pattern_size_pos: size_to_log_pos(
                self.prefs.bucket_pattern_size,
                BUCKET_PATTERN_MIN_SIZE,
                BUCKET_PATTERN_MAX_SIZE,
            ),
            bucket_pattern_size_label: format_bucket_pattern_size(self.prefs.bucket_pattern_size),
            bucket_pattern_density: self.prefs.bucket_pattern_density as i64,
            bucket_pattern_density_value: f64::from(self.prefs.bucket_pattern_density),
            bucket_pattern_density_pos: bucket_density_to_pos(self.prefs.bucket_pattern_density),
            bucket_texture_preview_url: if self.prefs.bucket_texture
                == BucketTexturePreference::Solid
            {
                self.bucket_solid_preview_url.clone()
            } else if self.prefs.bucket_texture == BucketTexturePreference::Plaid {
                self.bucket_plaid_active_preview.clone()
            } else {
                self.bucket_texture_preview_url.clone()
            },
            bucket_solid_preview_url: self.bucket_solid_preview_url.clone(),
            bucket_screentone_preview_url: self.bucket_screentone_preview_url.clone(),
            bucket_manga_grid_preview_url: self.bucket_manga_grid_preview_url.clone(),
            bucket_plaid_available: self.bucket_plaid_available(),
            bucket_plaid_preset_id: self
                .active_bucket_plaid_preset()
                .map(|p| p.id.clone())
                .unwrap_or_default(),
            bucket_plaid_preset_name: self.active_bucket_plaid_preset_name(),
            bucket_plaid_tile_size: self.prefs.bucket_plaid_tile_size,
            bucket_plaid_tile_size_pos: ((self.prefs.bucket_plaid_tile_size - 16.0) / 496.0
                * 100.0)
                .clamp(0.0, 100.0),
            bucket_plaid_angle_deg: self.prefs.bucket_plaid_angle_deg,
            bucket_plaid_angle_pos: ((self.prefs.bucket_plaid_angle_deg + 180.0) / 360.0 * 100.0)
                .clamp(0.0, 100.0),
            bucket_plaid_color_mode: plaid_color_mode_from_pref(self.prefs.bucket_plaid_color_mode),
            bucket_plaid_twill: self.prefs.bucket_plaid_twill,
            bucket_plaid_drag_scale: self.prefs.bucket_plaid_drag_scale,
            bucket_plaid_preview: self.bucket_plaid_active_preview.clone(),
            bucket_plaid_presets: self.build_bucket_plaid_preset_items(),
            bucket_drag_active: self.bucket_drag_session.is_some(),
            color_line_argb: self.prefs.color_line_color as i64,
            magic_wand_tolerance: self.prefs.magic_wand_tolerance as i64,
            wand_tolerance_pos: int_to_linear_pos(self.prefs.magic_wand_tolerance, 255),
            selection_shape: self.selection_shape.clone(),
            selection_additive: self.selection_additive,
            selection_subtract: self.selection_subtract,
            lasso_mask_enabled: self.prefs.lasso_mask_enabled,
            selection_pen_mode: self.selection_pen_mode.clone(),
            selection_pen_size,
            selection_pen_size_pos: size_to_log_pos(selection_pen_size, 1.0, 500.0),
            selection_pen_pressure_enabled: self.prefs.selection_pen_pressure_enabled,
            layer_adjust_crop_outside: self.prefs.layer_adjust_crop_outside,
            curve_point_count: doc.active_curve_point_count(),
            vector_pen_mode: self.vector_pen_mode.clone(),
            vector_pen_rubber_band: self.vector_pen_rubber_band,
            vector_pen_auto_add_delete: self.vector_pen_auto_add_delete,
            vector_pen_anchor_count: doc.vector_pen.anchor_count() as i64,
            vector_pen_closed: doc.vector_pen.closed,
        }
    }

    /// Compile-time default platform label before the native canvas reports a refined identity
    /// (such as distinguishing `iPadOS` from `iOS`).
    pub(crate) fn default_render_platform() -> &'static str {
        if cfg!(target_family = "wasm") {
            "Web"
        } else if cfg!(target_os = "windows") {
            "Windows"
        } else if cfg!(target_os = "ios") {
            "iOS"
        } else if cfg!(target_os = "macos") {
            "macOS"
        } else if cfg!(target_os = "android") {
            "Android"
        } else if cfg!(target_os = "linux") {
            "Linux"
        } else {
            "Desktop"
        }
    }

    /// Build the minimal render diagnostics identity from native-bridge reports.
    pub(crate) fn render_diag(&self) -> RenderDiag {
        let (reported_platform, reported_backend) = crate::native_bridge::render_backend_info();
        let platform = if reported_platform.is_empty() {
            Self::default_render_platform().to_string()
        } else {
            reported_platform
        };
        RenderDiag {
            platform,
            backend: reported_backend,
        }
    }

    /// Whether the Rendering Diagnostics section is currently visible in the Preferences modal.
    pub(crate) fn is_render_diagnostics_visible(&self) -> bool {
        if self.active_dialog != DialogKind::Preferences {
            return false;
        }
        let trimmed = self.preferences_search_query.trim();
        if trimmed.is_empty() {
            self.preferences_tab == PreferencesTab::StorageDiagnostics
        } else {
            let locale = self.effective_locale_tag();
            let out = crate::preferences_search::search_preferences(
                locale,
                trimmed,
                &self.shortcut_profile,
            );
            out.setting_hits
                .iter()
                .any(|h| h.item == PreferenceItemId::RenderDiagnostics)
        }
    }

    /// Whether OS process CPU sampling should currently be enabled (HUD or visible diagnostics).
    pub(crate) fn should_sample_cpu(&self) -> bool {
        self.prefs.show_fps_overlay || self.is_render_diagnostics_visible()
    }

    /// Synchronize the lock-free `native_bridge` CPU sampling switch with current UI visibility.
    pub(crate) fn sync_cpu_sampling_enabled(&self) {
        crate::native_bridge::set_cpu_sampling_enabled(self.should_sample_cpu());
    }

    /// Format a structured plain-text rendering diagnostics summary for clipboard copy.
    pub(crate) fn format_render_diagnostics_text(&self) -> String {
        let doc = self.active_doc();
        let diag = self.render_diag();
        let perf = self.perf_metrics(doc.revision as i64);
        let zoom_pct = (doc.view_zoom * 100.0).round().max(1.0) as i64;
        let backend = if diag.backend.is_empty() {
            "—"
        } else {
            diag.backend.as_str()
        };
        let frames = if perf.fps > 0.0 {
            format!("{:.1} FPS ({:.1} ms)", perf.fps, perf.frame_interval_ms)
        } else {
            "—".to_string()
        };
        let presented = if perf.presented_fps > 0.0 {
            format!("{:.1} FPS", perf.presented_fps)
        } else {
            "—".to_string()
        };
        let display = if perf.display_refresh_hz > 0.0 {
            format!("{:.0} Hz", perf.display_refresh_hz)
        } else {
            "—".to_string()
        };
        let cpu = if perf.cpu_machine_percent > 0.0 {
            format!("{:.1}% (whole machine)", perf.cpu_machine_percent)
        } else {
            "—".to_string()
        };
        let latency = if perf.stroke_latency_label.is_empty() {
            "—"
        } else {
            perf.stroke_latency_label.as_str()
        };
        format!(
            "MisaRin2 {} Rendering Diagnostics\nPlatform: {}\nBackend: {}\nCanvas: {} × {} px ({}%)\nRender: {}\nPresented: {}\nDisplay: {}\nCPU: {}\nStroke Latency: {}\nCanvas Revision: {}",
            env!("CARGO_PKG_VERSION"),
            diag.platform,
            backend,
            doc.width,
            doc.height,
            zoom_pct,
            frames,
            presented,
            display,
            cpu,
            latency,
            perf.canvas_revision,
        )
    }

    pub(crate) fn perf_metrics(&self, canvas_revision: i64) -> PerfMetrics {
        let (fps_x10, interval_us) = crate::native_bridge::live_sample();
        let cpu_percent = if self.should_sample_cpu() {
            crate::native_bridge::live_cpu_percent()
        } else {
            0.0
        };
        let cpu_machine_percent = if self.should_sample_cpu() {
            crate::native_bridge::live_cpu_machine_percent()
        } else {
            0.0
        };
        let presented_fps = crate::native_bridge::live_presented_fps();
        let display_refresh_hz = crate::native_bridge::live_display_refresh_hz();
        PerfMetrics {
            enabled: self.prefs.show_fps_overlay,
            fps: f64::from(fps_x10) / 10.0,
            render_fps_label: if fps_x10 > 0 {
                format!("{:.1} FPS", f64::from(fps_x10) / 10.0)
            } else {
                "—".to_string()
            },
            frame_interval_ms: f64::from(crate::native_bridge::frame_interval_tenths_ms(
                interval_us,
            )) / 10.0,
            cpu_percent,
            cpu_machine_percent,
            presented_fps,
            display_refresh_hz,
            cpu_machine_percent_label: if cpu_machine_percent > 0.0 {
                format!("{:.1}%", cpu_machine_percent)
            } else {
                "—".to_string()
            },
            presented_fps_label: if presented_fps > 0.0 {
                format!("{:.1} FPS", presented_fps)
            } else {
                "—".to_string()
            },
            display_refresh_label: if display_refresh_hz > 0.0 {
                format!("{:.0} Hz", display_refresh_hz)
            } else {
                "—".to_string()
            },
            stroke_latency_ms: self.last_stroke_latency_ms.unwrap_or_default(),
            stroke_latency_label: match self.last_stroke_latency_ms {
                None => "—".into(),
                Some(ms) if ms < 0.01 => "<0.01 ms".into(),
                Some(ms) => format!("{ms:.2} ms"),
            },
            canvas_revision,
        }
    }

    pub fn build_protocol_state(&self) -> State {
        let mut rev = 0;
        let mut act_fp = 0;
        self.build_protocol_state_reusing(None, &mut rev, &mut act_fp)
    }

    /// Reuse unchanged fonts, palettes and actions from the previous snapshot.
    pub fn build_protocol_state_reusing(
        &self,
        mut prev: Option<&mut State>,
        synced_fonts_revision: &mut u64,
        synced_actions_fp: &mut u64,
    ) -> State {
        // Picking a color and drawing shouldn't relocalize hundreds of swatches.
        let reused_palettes = prev
            .as_deref_mut()
            .filter(|p| {
                p.color.palette_revision == self.palette_revision
                    && p.color.active_palette_id == self.active_palette_id
                    && p.preferences.locale == locale_from_pref(self.prefs.locale_override)
            })
            .map(|p| {
                (
                    std::mem::take(&mut p.color.palette_cards),
                    std::mem::take(&mut p.color.active_palette_swatches),
                )
            });
        let reuse_fonts = prev.is_some() && *synced_fonts_revision == self.fonts_revision;
        let cur_actions_fp = self.actions.protocol_state_fingerprint();
        let reuse_actions = prev.is_some() && *synced_actions_fp == cur_actions_fp;
        let reused_actions = if reuse_actions {
            prev.as_deref_mut().map(|p| {
                std::mem::replace(
                    &mut p.actions,
                    crate::actions::ActionsRuntime::empty_protocol_state(),
                )
            })
        } else {
            None
        };
        *synced_actions_fp = cur_actions_fp;
        let doc = self.active_doc();
        let tabs: Vec<WorkspaceTabSummary> = self
            .documents
            .iter()
            .enumerate()
            .map(|(i, d)| WorkspaceTabSummary {
                id: d.id.clone(),
                title: d.title.clone(),
                width: d.width as i64,
                height: d.height as i64,
                dirty: d.dirty,
                path: d.path.clone(),
                active: i == self.active_doc_index,
            })
            .collect();

        let locale = self.effective_locale_tag();
        let brushes: Vec<BrushPresetInfo> = self
            .brush_library
            .presets()
            .iter()
            .map(|p| self.brush_preset_to_info_localized(p))
            .collect();
        let sel_id = self.brush_library.selected_id();
        let active_brush_info = brushes
            .iter()
            .find(|b| b.id == sel_id)
            .or_else(|| brushes.first());
        let selected_brush_name = active_brush_info
            .map(|b| b.name.clone())
            .unwrap_or_default();
        let selected_brush_preview_url = active_brush_info
            .map(|b| b.preview_url.clone())
            .unwrap_or_else(mem_images::blank_placeholder);

        let brush_shapes: Vec<BrushShapeInfo> = self
            .brush_library
            .shape_library()
            .shapes()
            .iter()
            .map(|s| BrushShapeInfo {
                id: s.id.clone(),
                name: self
                    .brush_library
                    .shape_library()
                    .display_name_for(&s.id, locale),
                is_builtin: matches!(
                    s.source,
                    misa_rin_formats::brush_library::BrushShapeSource::BuiltIn
                ),
                file_type: s.file_type.as_str().to_string(),
                tip_preview_url: self
                    .brush_tip_preview_urls
                    .get(&s.id)
                    .cloned()
                    .unwrap_or_else(mem_images::blank_placeholder),
            })
            .collect();

        let brush_patterns: Vec<BrushPatternInfo> = self
            .pattern_library
            .definitions()
            .iter()
            .map(|d| BrushPatternInfo {
                id: d.id.clone(),
                name: self.pattern_library.display_name_for(&d.id, locale),
                is_builtin: d.is_builtin,
                preview_url: self
                    .brush_pattern_preview_urls
                    .get(&d.id)
                    .cloned()
                    .unwrap_or_else(mem_images::blank_placeholder),
            })
            .collect();

        let filter_session = doc
            .filter_backup
            .as_ref()
            .map(|b| b.session.clone())
            .unwrap_or(FilterSessionState {
                active: false,
                kind: FilterKind::EdgeSoftening,
                edge_softening_level: 1,
                line_narrow_px: crate::document::DEFAULT_MORPHOLOGY_RADIUS_PX,
                fill_expand_px: crate::document::DEFAULT_MORPHOLOGY_RADIUS_PX,
                gaussian_blur_radius: 4.0,
                leak_removal_px: 2,
                hue: 0.0,
                saturation: 0.0,
                lightness: 0.0,
                brightness: 0.0,
                contrast: 0.0,
                bw_black: 0.0,
                bw_white: 100.0,
                bw_midtone: 0.0,
                binarize_threshold: 128,
                color_range_current_colors: 1,
                color_range_target_colors: 16,
                is_preview_pending: false,
            });

        let prim = self.prefs.primary_color;
        let (pr, pg, pb, pa) = (
            ((prim >> 16) & 0xff) as i64,
            ((prim >> 8) & 0xff) as i64,
            (prim & 0xff) as i64,
            ((prim >> 24) & 0xff) as i64,
        );
        let (raw_ph, ps, pv) = rgb_to_hsv_f64(pr as u8, pg as u8, pb as u8);
        let ph = if ps > 1e-4 && pv > 1e-4 {
            raw_ph
        } else {
            self.primary_hue_deg.rem_euclid(360.0)
        };

        let reference_cards: Vec<ReferenceCardInfo> = self
            .reference_cards
            .iter()
            .map(|c| {
                let (w, h) = c
                    .source_doc_id
                    .as_deref()
                    .and_then(|doc_id| self.documents.iter().find(|d| d.id == doc_id))
                    .map(|d| (d.width, d.height))
                    .unwrap_or((c.img_width, c.img_height));
                ReferenceCardInfo {
                    id: c.id.clone(),
                    title: c.title.clone(),
                    image_url: c.image_url.clone(),
                    img_width: w as i64,
                    img_height: h as i64,
                    revision: c.revision as i64,
                    pos_x: c.pos_x,
                    pos_y: c.pos_y,
                    width: c.width,
                    height: c.height,
                    zoom: c.zoom,
                    pan_x: c.pan_x,
                    pan_y: c.pan_y,
                }
            })
            .collect();
        let reference_card_count = reference_cards.len() as i64;

        let active_ref_card = self
            .reference_cards
            .iter()
            .find(|c| c.id == self.active_reference_id)
            .or_else(|| self.reference_cards.last());
        let active_reference_id = active_ref_card.map(|c| c.id.clone()).unwrap_or_default();
        let active_reference_zoom = active_ref_card.map(|c| c.zoom).unwrap_or(1.0);
        let active_reference_pan_x = active_ref_card.map(|c| c.pan_x).unwrap_or(0.0);
        let active_reference_pan_y = active_ref_card.map(|c| c.pan_y).unwrap_or(0.0);
        let active_reference_revision = active_ref_card.map(|c| c.revision as i64).unwrap_or(0);
        let (active_reference_width, active_reference_height) = active_ref_card
            .map(|c| {
                let (w, h) = c
                    .source_doc_id
                    .as_deref()
                    .and_then(|doc_id| self.documents.iter().find(|d| d.id == doc_id))
                    .map(|d| (d.width, d.height))
                    .unwrap_or((c.img_width, c.img_height));
                (w as i64, h as i64)
            })
            .unwrap_or((0, 0));
        let active_reference_image_url = active_ref_card
            .map(|c| c.image_url.clone())
            .unwrap_or_else(mem_images::blank_placeholder);

        let autosave_total_bytes = self.cached_autosave_total_bytes as i64;

        // Lazily populate heavy 800+ system font lists only while the corresponding picker dialog is open,
        // shrinking idle AppState wire payload by ~70% (~74 KB -> ~19 KB).
        let need_text_fonts = self.active_dialog == DialogKind::FontPicker;
        let need_cube3d_font_items = self.active_dialog == DialogKind::Cube3dText;
        let (cube_available_fonts, cube_font_items, text_available_fonts, text_font_items) =
            if let Some(prev_state) = prev {
                let cube_avail = if reuse_fonts && !prev_state.cube3d.available_fonts.is_empty() {
                    std::mem::take(&mut prev_state.cube3d.available_fonts)
                } else {
                    self.cube3d_state.available_fonts.clone()
                };
                let cube_items = if need_cube3d_font_items {
                    if reuse_fonts
                        && prev_state.cube3d.font_items.len() == self.cached_cube3d_font_items.len()
                    {
                        std::mem::take(&mut prev_state.cube3d.font_items)
                    } else {
                        self.cached_cube3d_font_items.clone()
                    }
                } else {
                    Vec::new()
                };
                let (text_avail, text_items) = if need_text_fonts {
                    if reuse_fonts
                        && prev_state.text_tool.available_fonts.len()
                            == self.text_tool.available_fonts.len()
                        && prev_state.text_tool.font_items.len() == self.cached_font_items.len()
                    {
                        (
                            std::mem::take(&mut prev_state.text_tool.available_fonts),
                            std::mem::take(&mut prev_state.text_tool.font_items),
                        )
                    } else {
                        (
                            self.text_tool.available_fonts.clone(),
                            self.cached_font_items.clone(),
                        )
                    }
                } else {
                    (Vec::new(), Vec::new())
                };
                *synced_fonts_revision = self.fonts_revision;
                (cube_avail, cube_items, text_avail, text_items)
            } else {
                *synced_fonts_revision = self.fonts_revision;
                (
                    self.cube3d_state.available_fonts.clone(),
                    if need_cube3d_font_items {
                        self.cached_cube3d_font_items.clone()
                    } else {
                        Vec::new()
                    },
                    if need_text_fonts {
                        self.text_tool.available_fonts.clone()
                    } else {
                        Vec::new()
                    },
                    if need_text_fonts {
                        self.cached_font_items.clone()
                    } else {
                        Vec::new()
                    },
                )
            };

        let active_cube_obj = self
            .cube3d_state
            .objects
            .iter()
            .find(|o| o.id == self.cube3d_state.selected_object_id)
            .or_else(|| self.cube3d_state.objects.first())
            .cloned();
        let (active_object, active_face_slot) = if let Some(active) = active_cube_obj {
            let slot = get_face_slot(&active, &self.cube3d_state.active_face);
            (active, slot)
        } else {
            (
                self.cube3d_state.active_object.clone(),
                self.cube3d_state.active_face_slot.clone(),
            )
        };
        let cube3d = Cube3dTextState {
            objects: self.cube3d_state.objects.clone(),
            selected_object_id: self.cube3d_state.selected_object_id.clone(),
            active_object,
            active_face: self.cube3d_state.active_face.clone(),
            active_face_slot,
            global_font_id: self.cube3d_state.global_font_id.clone(),
            available_fonts: cube_available_fonts,
            font_items: cube_font_items,
            material_presets: self.cube3d_state.material_presets.clone(),
            selected_material_preset: self.cube3d_state.selected_material_preset.clone(),
            camera_yaw_deg: self.cube3d_state.camera_yaw_deg,
            camera_pitch_deg: self.cube3d_state.camera_pitch_deg,
            camera_zoom: self.cube3d_state.camera_zoom,
            transparent_bg: self.cube3d_state.transparent_bg,
            ssaa_2x: self.cube3d_state.ssaa_2x,
            trim_transparent: self.cube3d_state.trim_transparent,
            preview_url: self.cube3d_state.preview_url.clone(),
            viewport_id: self.cube3d_state.viewport_id.clone(),
            viewport_revision: self.cube3d_state.viewport_revision,
            output_width: self.cube3d_state.output_width,
            output_height: self.cube3d_state.output_height,
            fov_deg: self.cube3d_state.fov_deg,
            export_format: self.cube3d_state.export_format.clone(),
            suggested_export_name: self.cube3d_state.suggested_export_name.clone(),
        };

        let text_can_undo = self.text_tool.session_active
            && (self.text_editor.can_undo() || self.has_pending_changed_text_transaction());
        let text_can_redo = self.text_tool.session_active && self.text_editor.can_redo();
        let text_has_preedit = self.text_tool.session_active && self.text_editor.has_preedit();

        let text_tool = TextToolState {
            session_active: self.text_tool.session_active,
            session_seq: self.text_tool.session_seq,
            editing_layer_id: self.text_tool.editing_layer_id.clone(),
            text: self.text_tool.text.clone(),
            origin_x: self.text_tool.origin_x,
            origin_y: self.text_tool.origin_y,
            font_family: self.text_tool.font_family.clone(),
            font_size: self.text_tool.font_size,
            line_height: self.text_tool.line_height,
            letter_spacing: self.text_tool.letter_spacing,
            align: self.text_tool.align.clone(),
            orientation: self.text_tool.orientation.clone(),
            antialias: self.text_tool.antialias,
            stroke_enabled: self.text_tool.stroke_enabled,
            stroke_width: self.text_tool.stroke_width,
            stroke_color_argb: (self.text_tool.stroke_color_argb as u32 & 0x00FF_FFFF) as i64,
            bold: self.text_tool.bold,
            italic: self.text_tool.italic,
            underline: self.text_tool.underline,
            strikethrough: self.text_tool.strikethrough,
            rotation_deg: self.text_tool.rotation_deg,
            box_width: self.text_tool.box_width,
            box_height: self.text_tool.box_height,
            is_box_mode: self.text_tool.is_box_mode,
            can_undo: text_can_undo,
            can_redo: text_can_redo,
            has_preedit: text_has_preedit,
            available_fonts: text_available_fonts,
            font_items: text_font_items,
        };

        let (can_undo, can_redo) = if self.text_tool.session_active {
            (text_can_undo, text_can_redo)
        } else if self.crop.is_some() || doc.filter_backup.is_some() || doc.free_transform.is_some()
        {
            (true, false)
        } else {
            (
                !doc.undo_stack.is_empty() || self.has_pending_changed_doc_transaction(doc),
                !doc.redo_stack.is_empty(),
            )
        };

        let (localized_cards, cached_swatches) = match reused_palettes {
            Some((cards, swatches)) => (cards, Some(swatches)),
            None => (self.localized_palette_cards(), None),
        };
        let active_palette = localized_cards
            .iter()
            .find(|c| c.id == self.active_palette_id)
            .or_else(|| localized_cards.first());

        let layers = doc.layer_summaries();
        let active_layer_doc = doc.selected_layer();
        let has_active_layer = active_layer_doc.is_some();
        let active_layer_id = active_layer_doc.map(|l| l.id.clone()).unwrap_or_default();
        let active_layer_name = active_layer_doc.map(|l| l.name.clone()).unwrap_or_default();
        let active_layer_blend_mode = active_layer_doc
            .map(|l| l.blend_mode.clone())
            .unwrap_or(misa_rin_protocol::misarin::BlendMode::Normal);
        let active_layer_opacity = active_layer_doc.map(|l| l.opacity).unwrap_or(1.0);
        let active_layer_opacity_pct = active_layer_doc
            .map(|l| (l.opacity.clamp(0.0, 1.0) * 100.0).round() as i64)
            .unwrap_or(100);
        let active_layer_clipping_mask = active_layer_doc.map(|l| l.clipping_mask).unwrap_or(false);
        let active_layer_locked = active_layer_doc.map(|l| l.locked).unwrap_or(false);
        let active_layer_alpha_lock = active_layer_doc.map(|l| l.alpha_lock).unwrap_or(false);
        let active_layer_is_group = active_layer_doc.map(|l| l.is_group).unwrap_or(false);
        let active_layer_is_text = active_layer_doc.map(|l| l.text.is_some()).unwrap_or(false);
        let active_layer_is_3d = active_layer_doc
            .map(|l| l.scene_3d.is_some())
            .unwrap_or(false);
        let is_zh = self.last_ui_language.starts_with("zh") || self.last_ui_language.is_empty();
        let plugin_locale = if self.last_ui_language.is_empty() {
            self.plugins.locale()
        } else {
            self.last_ui_language.as_str()
        };
        let active_scene3d = doc
            .selected_layer()
            .and_then(|l| {
                l.scene_3d.as_deref().map(|s| {
                    let plugin_models = s
                        .plugin_id
                        .as_deref()
                        .map(|pid| self.plugins.list_scene3d_models(pid, plugin_locale))
                        .unwrap_or_default();
                    s.build_active_state(
                        &l.id,
                        self.scene3d_orbit_mode,
                        self.scene3d_panel_expanded,
                        is_zh,
                        self.scene3d_selected_feature_part,
                        self.scene3d_selected_feature_side,
                        self.scene3d_quad_view_open,
                        self.scene3d_quad_view_version,
                        &self.scene3d_quad_view_urls,
                        self.scene3d_gizmo_mode,
                        self.scene3d_templates.clone(),
                        plugin_models,
                    )
                })
            })
            .unwrap_or_else(|| {
                empty_active_scene3d_state(
                    self.scene3d_orbit_mode,
                    self.scene3d_panel_expanded,
                    self.scene3d_selected_feature_part,
                    self.scene3d_selected_feature_side,
                    self.scene3d_quad_view_open,
                    self.scene3d_quad_view_version,
                    &self.scene3d_quad_view_urls,
                    self.scene3d_gizmo_mode,
                    self.scene3d_templates.clone(),
                )
            });

        let text_layer_guard = if let Some(g) = self.text_layer_guard.as_ref() {
            let ratio = if g.total_ms > 0.0 {
                (g.remaining_ms / g.total_ms).clamp(0.0, 1.0)
            } else {
                0.0
            };
            TextLayerGuardState {
                visible: true,
                x: g.x,
                y: g.y,
                width: g.width,
                height: g.height,
                flipped_left: g.flipped_left,
                notch_x: if g.flipped_left {
                    (g.width - 3.0).max(0.0)
                } else {
                    0.0
                },
                progress_width: (g.width * ratio).round(),
                layer_id: g.layer_id.clone(),
            }
        } else {
            TextLayerGuardState {
                visible: false,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                flipped_left: false,
                notch_x: 0.0,
                progress_width: 0.0,
                layer_id: String::new(),
            }
        };

        let tools = self.tool_settings();
        let suggested_stem = self.suggested_document_stem_at(self.active_doc_index);
        let export_artwork_ext = self.active_export_artwork_extension();
        State {
            document_title: doc.title.clone(),
            suggested_save_rin_name: format!("{suggested_stem}.rin"),
            suggested_export_artwork_name: format!("{suggested_stem}.{export_artwork_ext}"),
            suggested_export_psd_name: format!("{suggested_stem}.psd"),
            suggested_export_sai2_name: format!("{suggested_stem}.sai2"),
            canvas_width: doc.width as i64,
            canvas_height: doc.height as i64,
            engine_ready: true,
            is_macos: cfg!(target_os = "macos"),
            external_ai_available: self.external_ai_available,
            external_ai_copy_notice: self.external_ai_copy_notice.clone(),
            active_tab_id: doc.id.clone(),
            tabs,
            should_confirm_exit: self.should_confirm_exit(),
            exit_confirm_message: self.exit_confirm_message(),
            can_undo,
            can_redo,
            undo_count: doc.undo_stack.len() as i64,
            redo_count: doc.redo_stack.len() as i64,
            status_notice: self.status_notice.clone(),
            text_layer_guard,
            active_dialog: self.active_dialog.clone(),
            svg_raster_size_px: self.svg_raster_size_px,
            pending_svg_path: self.pending_svg_path.clone(),
            panels: self.panels.clone(),
            perf: self.perf_metrics(doc.revision as i64),
            render_diag: self.render_diag(),
            canvas_revision: doc.revision as i64,
            canvas_controls: misa_rin_protocol::misarin::CanvasControls {
                active_tool: self.active_tool.clone(),
                curve_point_count: doc.active_curve_point_count(),
                touch_drawing_enabled: self.prefs.touch_drawing_enabled,
                block_ui_touch_while_drawing: self.prefs.block_ui_touch_while_drawing,
                stylus_pressure_enabled: self.prefs.stylus_pressure_enabled,
                perf_overlay_enabled: self.prefs.show_fps_overlay,
            },
            brush_size_display: Self::brush_size_display(&tools),
            brush_options: misa_rin_protocol::misarin::BrushOptions {
                global_eraser_mode: tools.global_eraser_mode,
                stabilizer_strength: tools.stabilizer_strength,
                stabilizer_pct: tools.stabilizer_pct,
                streamline_enabled: tools.streamline_enabled,
                simulate_pressure: tools.simulate_pressure,
                spray_mode: tools.spray_mode.clone(),
                smudge_strength: tools.smudge_strength,
                smudge_strength_pct: tools.smudge_strength_pct,
                smudge_softness: tools.smudge_softness,
                smudge_softness_pct: tools.smudge_softness_pct,
                liquify_mode: tools.liquify_mode.clone(),
                liquify_size_pressure: tools.liquify_size_pressure,
                liquify_strength_pressure: tools.liquify_strength_pressure,
                liquify_hardness: tools.liquify_hardness,
                liquify_hardness_pct: tools.liquify_hardness_pct,
                liquify_strength: tools.liquify_strength,
                liquify_strength_pct: tools.liquify_strength_pct,
                liquify_softness: tools.liquify_softness,
                liquify_softness_pct: tools.liquify_softness_pct,
                liquify_mix: tools.liquify_mix,
                liquify_blend_pct: tools.liquify_blend_pct,
                selection_shape: tools.selection_shape.clone(),
                selection_additive: tools.selection_additive,
                selection_subtract: tools.selection_subtract,
                lasso_mask_enabled: tools.lasso_mask_enabled,
                selection_pen_mode: tools.selection_pen_mode.clone(),
                selection_pen_pressure_enabled: tools.selection_pen_pressure_enabled,
                vector_pen_mode: tools.vector_pen_mode.clone(),
                vector_pen_rubber_band: tools.vector_pen_rubber_band,
                vector_pen_auto_add_delete: tools.vector_pen_auto_add_delete,
            },
            tools,
            plaid_editor: self.build_plaid_editor_state(),
            brushes,
            selected_brush_id: self.brush_library.selected_id().to_string(),
            selected_brush_name,
            selected_brush_preview_url,
            brush_editor_draft: self.brush_editor_draft.clone(),
            brush_editor_curve_channel: self.brush_editor_curve_channel.clone(),
            brush_shapes,
            brush_patterns,
            layer_count: layers.len() as i64,
            layers,
            selected_layer_id: doc.selected_layer_id.clone(),
            selected_layer_ids: doc.effective_selected_layer_ids(),
            selected_layer_count: doc.effective_selected_layer_ids().len() as i64,
            has_multi_layer_selection: doc.effective_selected_layer_ids().len() > 1,
            can_merge_selected_layers: {
                let sel_ids = doc.effective_selected_layer_ids();
                if sel_ids.len() > 1 {
                    let expanded = doc.expand_selection_to_subtree_indices(&sel_ids);
                    !expanded.is_empty() && expanded.iter().all(|&i| !doc.is_effective_locked(i))
                } else {
                    doc.selected_layer_index().is_some_and(|idx| {
                        let l = &doc.layers[idx];
                        if doc.is_effective_locked(idx) {
                            return false;
                        }
                        if l.is_group {
                            let sub = doc.subtree_indices(idx);
                            sub.iter().all(|&i| !doc.is_effective_locked(i))
                        } else {
                            idx > 0
                                && !doc.layers[idx - 1].is_group
                                && !doc.is_effective_locked(idx - 1)
                        }
                    })
                }
            },
            can_delete_selected_layers: {
                let sel_ids = doc.effective_selected_layer_ids();
                let deletable_roots: Vec<String> = doc
                    .top_level_selected_ids(&sel_ids)
                    .into_iter()
                    .filter(|id| {
                        doc.layer_index(id).is_some_and(|i| {
                            doc.subtree_indices(i)
                                .iter()
                                .all(|&si| !doc.is_effective_locked(si))
                        })
                    })
                    .collect();
                let removed = doc.expand_selection_to_subtree_indices(&deletable_roots);
                let removed_leaves = removed.iter().filter(|&&i| !doc.layers[i].is_group).count();
                let total_leaves = doc.layers.iter().filter(|l| !l.is_group).count();
                !removed.is_empty() && total_leaves > removed_leaves
            },
            can_group_selected_layers: !doc.layers.is_empty(),
            can_ungroup_active_layer: {
                let sel_ids = doc.effective_selected_layer_ids();
                sel_ids.iter().any(|id| {
                    doc.layer_index(id).is_some_and(|i| {
                        doc.layers[i].is_group || doc.layers[i].parent_id.is_some()
                    })
                })
            },
            has_layer_groups: doc.has_groups(),
            has_active_layer,
            active_layer_id,
            active_layer_name,
            active_layer_blend_mode,
            active_layer_opacity,
            active_layer_opacity_pct,
            active_layer_clipping_mask,
            active_layer_locked,
            active_layer_alpha_lock,
            active_layer_is_group,
            active_layer_is_text,
            active_layer_is_3d,
            active_scene3d,
            selection: doc.selection_state(),
            touch_assist: TouchAssistState {
                bar_mode: touch_action_bar_mode_from_pref(
                    self.appearance_tuning.touch_action_bar_mode,
                ),
                shift_active: self.touch_mod_shift,
                alt_active: self.touch_mod_alt,
                ctrl_active: self.touch_mod_ctrl,
                polygon_selection_point_count: doc.polygon_selection_points.len() as i64,
                perspective_pen_has_anchor: doc.perspective_pen_preview.is_some(),
                has_brush_line_anchor: doc.last_brush_anchor.is_some(),
                vector_pen_anchor_count: doc.vector_pen.anchor_count() as i64,
                vector_pen_closed: doc.vector_pen.closed,
                has_clipboard: self.effective_has_clipboard_image(),
                clipboard_revision: self.clipboard_revision,
            },
            crop: self.crop_view(),
            free_transform: doc.free_transform_view(),
            filter_session,
            color_range_session: doc.color_range_session_state(),
            view: ViewTransformState {
                zoom: (doc.view_zoom * 100.0).round() / 100.0,
                zoom_pos: zoom_to_log_pos(doc.view_zoom),
                zoom_pct: (doc.view_zoom * 100.0).round().max(1.0) as i64,
                pan_x: doc.view_pan_x,
                pan_y: doc.view_pan_y,
                rotation_deg: {
                    let r = (doc.view_rotation_deg * 10.0).round() / 10.0;
                    if r == 0.0 { 0.0 } else { r }
                },
                rotation_deg_int: doc.view_rotation_deg.round() as i64,
                pixel_grid_visible: doc.pixel_grid_visible,
                black_white_preview: doc.black_white_preview,
                mirror_preview: doc.mirror_preview,
                tile_preview: doc.tile_preview,
                navigator_thumbnail_url: doc.navigator_thumbnail_url.clone(),
            },
            perspective: doc.perspective_state(),
            symmetry: self.symmetry.clone(),
            color: ColorState {
                primary_argb: (prim & 0x00FF_FFFF) as i64,
                primary_hex: argb_to_hex(prim),
                primary_r: pr,
                primary_g: pg,
                primary_b: pb,
                primary_a: pa,
                primary_h: ph,
                primary_s: ps,
                primary_v: pv,
                secondary_argb: (self.secondary_color_argb & 0x00FF_FFFF) as i64,
                secondary_hex: argb_to_hex(self.secondary_color_argb),
                picker_mode: self.color_picker_mode.clone(),
                cel_red_argb: 0xFFFF_0000u32 as i64,
                cel_blue_argb: 0xFF00_00FFu32 as i64,
                cel_green_argb: 0xFF00_FF00u32 as i64,
                recent_colors_argb: self.recent_colors_argb.iter().map(|&c| c as i64).collect(),
                recent_colors_hex: self
                    .recent_colors_argb
                    .iter()
                    .map(|&c| argb_to_hex(c))
                    .collect(),
                recent_swatches: self
                    .recent_colors_argb
                    .iter()
                    .enumerate()
                    .map(|(idx, &c)| build_palette_swatch("recent", idx, c, String::new()))
                    .collect(),
                active_palette_id: active_palette.map(|c| c.id.clone()).unwrap_or_default(),
                active_palette_name: active_palette
                    .map(|c| {
                        let count = c.color_count;
                        let suffix_spaced = format!(" ({count})");
                        let suffix_tight = format!("({count})");
                        if let Some(stripped) = c.name.strip_suffix(&suffix_spaced) {
                            stripped.trim_end().to_string()
                        } else if let Some(stripped) = c.name.strip_suffix(&suffix_tight) {
                            stripped.trim_end().to_string()
                        } else {
                            c.name.clone()
                        }
                    })
                    .unwrap_or_default(),
                active_palette_is_builtin: active_palette.map(|c| c.is_builtin).unwrap_or(false),
                active_palette_color_count: active_palette.map(|c| c.color_count).unwrap_or(0),
                active_palette_swatches: cached_swatches.unwrap_or_else(|| {
                    active_palette
                        .map(|c| c.swatches.clone())
                        .unwrap_or_default()
                }),
                palette_revision: self.palette_revision,
                palette_cards: localized_cards,
                palette_tones: crate::palette_groups::tone_options(self.effective_locale_tag()),
                palette_extract_count: self.palette_extract_count,
            },
            text_tool,
            reference_cards,
            reference_card_count,
            active_reference_id,
            active_reference_zoom,
            active_reference_pan_x,
            active_reference_pan_y,
            active_reference_revision,
            active_reference_width,
            active_reference_height,
            active_reference_image_url,
            bedrock: self.bedrock_state.clone(),
            cube3d,
            new_canvas: {
                let mut nc = self.new_canvas.clone();
                if self.active_dialog == DialogKind::NewCanvas {
                    nc.presets = build_new_canvas_presets(
                        locale,
                        &nc.category,
                        &nc.selected_preset_id,
                        nc.clipboard_width,
                        nc.clipboard_height,
                    );
                }
                nc
            },
            export_options: self.export_options.clone(),
            recent_projects: self.recent_projects.clone(),
            autosave_projects: self.autosave_projects.clone(),
            keymap: self.shortcut_profile.keys(),
            shortcut_preset: self.shortcut_profile.preset.into(),
            features: OptionalFeaturesState {
                streamline: self.appearance_tuning.feature_streamline,
                virtual_pressure: self.appearance_tuning.feature_virtual_pressure,
                palette_area: self.appearance_tuning.feature_palette_area,
                favorite_brushes_area: self.appearance_tuning.feature_favorite_brushes_area,
                plugins: self.appearance_tuning.feature_plugins,
                photos_export: cfg!(any(target_os = "ios", target_os = "android")),
                enabled_count: (self.appearance_tuning.feature_streamline as i64)
                    + (self.appearance_tuning.feature_virtual_pressure as i64)
                    + (self.appearance_tuning.feature_palette_area as i64)
                    + (self.appearance_tuning.feature_plugins as i64),
            },
            toolbar: build_toolbar_config_state(&self.appearance_tuning),
            onboarding_completed: self.appearance_tuning.onboarding_completed,
            preferences: {
                let is_prefs_open = self.active_dialog == DialogKind::Preferences;
                let search_active =
                    is_prefs_open && !self.preferences_search_query.trim().is_empty();
                let search_out = if search_active {
                    crate::preferences_search::search_preferences(
                        locale,
                        &self.preferences_search_query,
                        &self.shortcut_profile,
                    )
                } else {
                    crate::preferences_search::PreferenceSearchOutput {
                        all_hits: Vec::new(),
                        setting_hits: Vec::new(),
                        shortcut_entries: Vec::new(),
                    }
                };
                let search_hit_count = search_out.all_hits.len() as i64;
                let search_shortcut_count = search_out.shortcut_entries.len() as i64;
                PreferencesState {
                    search_query: self.preferences_search_query.clone(),
                    search_active,
                    search_hits: search_out.all_hits,
                    search_setting_hits: search_out.setting_hits,
                    search_shortcut_entries: search_out.shortcut_entries,
                    search_hit_count,
                    search_shortcut_count,
                    highlighted_item: self.highlighted_pref_item.clone(),
                    highlighted_shortcut_id: self.highlighted_shortcut_id.clone(),
                    highlight_seq: self.pref_highlight_seq,
                    shortcut_entries: if is_prefs_open
                        && self.preferences_tab == PreferencesTab::Shortcuts
                    {
                        self.shortcut_profile.entries(locale, &self.shortcut_query)
                    } else {
                        Vec::new()
                    },
                    can_reassign_shortcut: self.shortcut_offer.is_some(),
                    shortcut_conflict: self.shortcut_conflict.clone(),
                    shortcut_query: self.shortcut_query.clone(),
                    brush_drag: self.shortcut_profile.drag.clone(),
                    lasso_add_modifier: self.shortcut_profile.lasso.add.clone(),
                    lasso_subtract_modifier: self.shortcut_profile.lasso.subtract.clone(),
                    lasso_shift_label: crate::shortcuts::format_lasso_modifier_label(
                        &LassoModifier::Shift,
                        cfg!(target_vendor = "apple"),
                    )
                    .to_string(),
                    lasso_alt_label: crate::shortcuts::format_lasso_modifier_label(
                        &LassoModifier::Alt,
                        cfg!(target_vendor = "apple"),
                    )
                    .to_string(),
                    lasso_ctrl_label: crate::shortcuts::format_lasso_modifier_label(
                        &LassoModifier::Ctrl,
                        cfg!(target_vendor = "apple"),
                    )
                    .to_string(),
                    brush_drag_primary_label: if cfg!(target_vendor = "apple") {
                        "⌘ + ⌥".to_string()
                    } else {
                        "Ctrl + Alt".to_string()
                    },
                    brush_drag_shift_label: if cfg!(target_vendor = "apple") {
                        "⇧ + ⌥".to_string()
                    } else {
                        "Shift + Alt".to_string()
                    },
                    active_tab: self.preferences_tab.clone(),
                    locale: locale_from_pref(self.prefs.locale_override),
                    theme: theme_from_pref(self.prefs.theme_mode),
                    use_system_dynamic_color: self.appearance_tuning.use_system_dynamic_color,
                    dark_tone: dark_tone_from_pref(self.appearance_tuning.dark_tone),
                    dark_brightness: (self.appearance_tuning.dark_brightness * 100.0).round()
                        / 100.0,
                    dark_brightness_track_pos: (self
                        .appearance_tuning
                        .dark_brightness
                        .clamp(0.0, 1.0)
                        * 254.0),
                    pressure_gamma_track_pos: (((self.prefs.stylus_pressure_curve - 0.25)
                        / (3.20 - 0.25))
                        .clamp(0.0, 1.0)
                        * 254.0),
                    canvas_filter_mode: canvas_filter_mode_from_pref(
                        self.appearance_tuning.canvas_filter_mode,
                    ),
                    canvas_filter_mode_code: self.appearance_tuning.canvas_filter_mode.as_code(),
                    runtime_palette_json: self.effective_runtime_palette_json(),
                    history_limit: self.prefs.history_limit as i64,
                    history_limit_track_pos: if self.prefs.history_limit
                        == misa_rin_formats::preferences::HISTORY_LIMIT_AUTO
                    {
                        254.0
                    } else {
                        ((self.prefs.history_limit as f64 - 5.0) / (200.0 - 5.0)).clamp(0.0, 1.0)
                            * 254.0
                    },
                    autosave_cleanup_threshold_mb: self.prefs.auto_save_cleanup_threshold_mb as i64,
                    autosave_threshold_track_pos: (((self.prefs.auto_save_cleanup_threshold_mb
                        as f64
                        - 100.0)
                        / (5000.0 - 100.0))
                        .clamp(0.0, 1.0)
                        * 254.0),
                    autosave_total_bytes,
                    autosave_usage_label: if autosave_total_bytes >= 1024 * 1024 {
                        format!("{:.1} MB", autosave_total_bytes as f64 / (1024.0 * 1024.0))
                    } else if autosave_total_bytes >= 1024 {
                        format!("{:.1} KB", autosave_total_bytes as f64 / 1024.0)
                    } else {
                        format!("{autosave_total_bytes} B")
                    },
                    default_new_width: self.prefs.new_canvas_width as i64,
                    default_new_width_track_pos: (((self.prefs.new_canvas_width as f64 - 1.0)
                        / (16000.0 - 1.0))
                        .clamp(0.0, 1.0)
                        * 254.0),
                    default_new_height: self.prefs.new_canvas_height as i64,
                    default_new_height_track_pos: (((self.prefs.new_canvas_height as f64 - 1.0)
                        / (16000.0 - 1.0))
                        .clamp(0.0, 1.0)
                        * 254.0),
                    default_new_bg_argb: self.prefs.new_canvas_background_color as i64,
                    stylus_diagnostics_log: self.stylus_diagnostics_log.clone(),
                    stylus_diagnostics_rows: self
                        .stylus_diagnostics_log
                        .iter()
                        .enumerate()
                        .rev()
                        .map(|(idx, line)| misa_rin_protocol::misarin::StylusDiagRow {
                            id: format!("diag_{idx}_{}", line.len()),
                            text: line.clone(),
                        })
                        .collect(),
                    stylus_diagnostics_count: self.stylus_diagnostics_log.len() as i64,
                    timelapse_auto_record: self.appearance_tuning.timelapse_auto_record,
                    timelapse_default_resolution: crate::timelapse::resolution_from_u8(
                        self.appearance_tuning.timelapse_default_resolution,
                    ),
                    timelapse_embed_in_rin: self.appearance_tuning.timelapse_embed_in_rin,
                    exit_confirm_mode: exit_confirm_mode_from_pref(
                        self.appearance_tuning.exit_confirm_mode,
                    ),
                    show_tooltips: self.appearance_tuning.show_tooltips,
                }
            },
            actions: reused_actions.unwrap_or_else(|| self.actions.build_protocol_state()),
            plugins: {
                let mut plugins_state = self
                    .plugins
                    .build_protocol_state(&self.floating_cards, &self.plugin_modal);
                if !self.appearance_tuning.feature_plugins {
                    plugins_state.enabled_menus.clear();
                    plugins_state.has_menu_file = false;
                    plugins_state.has_menu_edit = false;
                    plugins_state.has_menu_image = false;
                    plugins_state.has_menu_layer = false;
                    plugins_state.has_menu_select = false;
                    plugins_state.has_menu_filter = false;
                    plugins_state.has_menu_tools = false;
                    plugins_state.has_menu_text = false;
                    plugins_state.has_menu_palette = false;
                    plugins_state.has_menu_reference = false;
                    plugins_state.has_menu_view = false;
                    plugins_state.has_menu_workspace = false;
                    plugins_state.has_menu_window = false;
                }
                plugins_state
            },
            bedrock_actions: self.bedrock_actions_state.clone(),
            anime_pose: self.anime_pose_state.clone(),
            handref: self.handref_state.clone(),
            stylus_telemetry: StylusTelemetry {
                hover_active: self.hover_active,
                hover_x: self.hover_x,
                hover_y: self.hover_y,
                hover_z: self.hover_z,
                hover_tilt_x: self.hover_tilt_x,
                hover_tilt_y: self.hover_tilt_y,
                hover_altitude_deg: self.hover_altitude_deg,
                hover_azimuth_deg: self.hover_azimuth_deg,
                hover_barrel_rotation_deg: self.hover_barrel_rotation_deg,
                last_kind: self.stylus_last_kind.clone(),
                last_device: self.stylus_last_device.clone(),
                last_raw_pressure: self.stylus_last_raw_pressure,
                last_mapped_pressure: self.stylus_last_mapped_pressure,
                last_tilt_x: self.stylus_last_tilt_x,
                last_tilt_y: self.stylus_last_tilt_y,
                last_altitude_deg: self.stylus_last_altitude_deg,
                last_azimuth_deg: self.stylus_last_azimuth_deg,
                last_barrel_rotation_deg: self.stylus_last_barrel_rotation_deg,
                last_timestamp_ms: self.stylus_last_timestamp_ms,
                sample_count: self.stylus_sample_count,
                last_interaction: self.stylus_last_interaction.clone(),
                squeeze_active: self.stylus_squeeze_active,
                double_tap_action: self.apple_pencil_double_tap_action.clone(),
                squeeze_action: self.apple_pencil_squeeze_action.clone(),
                hover_preview_enabled: self.apple_pencil_hover_preview_enabled,
            },
            timelapse: self.timelapse.to_protocol_state(&self.active_doc().id),
            runtime_log_revision: 0,
            runtime_log_level: misa_rin_protocol::misarin::RuntimeLogLevel::Info,
            runtime_log_notice: String::new(),
        }
    }
}
