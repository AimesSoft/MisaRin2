//! `.rin` project serialization, deserialization, and protocol enum conversions.

use super::*;

impl LiveDocument {
    pub fn from_project_document(project: ProjectDocument) -> Self {
        let locale = bern::platform::ui_language();
        Self::from_project_document_localized(project, &locale)
    }

    pub fn from_project_document_localized(project: ProjectDocument, locale_tag: &str) -> Self {
        Self::from_project_document_with_resolver(project, locale_tag, &mut |_, _| None)
    }

    pub fn from_project_document_with_resolver<F>(
        project: ProjectDocument,
        locale_tag: &str,
        resolve_plugin_file: &mut F,
    ) -> Self
    where
        F: FnMut(&str, &str) -> Option<Vec<u8>>,
    {
        let width = (project.settings.width.round() as i64).clamp(1, 16000) as u32;
        let height = (project.settings.height.round() as i64).clamp(1, 16000) as u32;
        let mut layers = Vec::with_capacity(project.layers.len().max(1));
        for layer_data in project.layers {
            let mut pixels = build_layer_argb(&layer_data, width as usize, height as usize);
            let transform_source = if layer_data.is_group || layer_data.scene_3d.is_some() {
                None
            } else {
                TransformSource::from_layer_data(&layer_data, width, height)
            };
            let mut content_bbox = None;
            let mut content_bbox_dirty = true;
            let scene_3d = layer_data.scene_3d.map(|s3d_data| {
                let mut s3d = Scene3dLayerState::from_rin_data(s3d_data, resolve_plugin_file);
                if !s3d.missing_asset {
                    if let Some((rendered, bbox)) = s3d.render_full(width, height) {
                        pixels = rendered;
                        if bbox.2 > 0 && bbox.3 > 0 {
                            content_bbox = Some((bbox.0, bbox.1, bbox.0 + bbox.2, bbox.1 + bbox.3));
                            content_bbox_dirty = false;
                        } else {
                            content_bbox = None;
                            content_bbox_dirty = false;
                        }
                    }
                }
                Box::new(s3d)
            });
            let is_group = layer_data.is_group;
            let parent_id = layer_data.parent_id;
            let expanded = layer_data.expanded;
            layers.push(LiveLayer {
                id: if layer_data.id.is_empty() {
                    generate_layer_id()
                } else {
                    layer_data.id
                },
                name: layer_data.name,
                visible: layer_data.visible,
                opacity: (layer_data.opacity as f64).clamp(0.0, 1.0),
                locked: layer_data.locked,
                alpha_lock: layer_data.alpha_lock,
                clipping_mask: layer_data.clipping_mask,
                blend_mode: blend_from_rin(layer_data.blend_mode),
                is_group,
                parent_id,
                expanded,
                pixels: if is_group {
                    Arc::new(Vec::new())
                } else {
                    Arc::new(pixels)
                }
                .into(),
                overflow: None,
                text: if is_group { None } else { layer_data.text },
                text_box_size: None,
                scene_3d: if is_group { None } else { scene_3d },
                vector_strokes: None,
                transform_source,
                thumbnail_url: mem_images::blank_placeholder(),
                thumb_dirty: !is_group,
                content_bbox: if is_group { None } else { content_bbox },
                content_bbox_dirty: if is_group { false } else { content_bbox_dirty },
                pixel_gen: alloc_pixel_gen(),
            });
        }
        if layers.is_empty() {
            layers.push(LiveLayer::filled(
                crate::i18n::default_background_layer_name(locale_tag),
                width,
                height,
                project.settings.background_color,
            ));
        }
        let selected_layer_id = layers.last().unwrap().id.clone();

        let mut perspective = PerspectiveGuide::defaults(width as f64, height as f64);
        if let Some(pg) = project.perspective_guide {
            perspective.mode = match pg.mode {
                RinPerspectiveMode::Off => CreativePerspectiveMode::Off,
                RinPerspectiveMode::OnePoint => CreativePerspectiveMode::OnePoint,
                RinPerspectiveMode::TwoPoint => CreativePerspectiveMode::TwoPoint,
                RinPerspectiveMode::ThreePoint => CreativePerspectiveMode::ThreePoint,
            };
            perspective.enabled = pg.enabled;
            perspective.visible = pg.visible;
            perspective.horizon_y = pg.horizon_y as f64;
            perspective.vp1 = Point2::new(pg.vp1.x as f64, pg.vp1.y as f64);
            perspective.vp2 = pg.vp2.map(|p| Point2::new(p.x as f64, p.y as f64));
            perspective.vp3 = pg.vp3.map(|p| Point2::new(p.x as f64, p.y as f64));
            perspective.snap_angle_tolerance_degrees = pg.snap_angle_tolerance_degrees as f64;
        }

        let mut doc = Self {
            id: if project.id.is_empty() {
                generate_project_id()
            } else {
                project.id
            },
            title: project.name,
            path: project.path,
            width,
            height,
            background_color: project.settings.background_color,
            created_at_micros: project.created_at_micros,
            updated_at_micros: project.updated_at_micros,
            dirty: false,
            layers,
            selected_layer_ids: vec![selected_layer_id.clone()],
            layer_selection_anchor_id: Some(selected_layer_id.clone()),
            selected_layer_id,
            selection_mask: None,
            selection_cache: Mutex::new(SelectionCache::default()),
            selection_preview: None,
            polygon_selection_points: Vec::new(),
            polygon_selection_additive: false,
            polygon_last_tap_ms: None,
            polygon_last_tap_pos: None,
            shape_preview: None,
            perspective_pen_preview: None,
            curve_pen_state: CurvePenInteractiveState::default(),
            vector_pen: VectorPenState::default(),
            last_brush_anchor: None,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            tile_undo_recorder: None,
            brush_preview: None,
            liquify: None,
            selection_brush: None,
            cross_fill_cache: Default::default(),
            shared_brush: None,
            #[cfg(not(target_family = "wasm"))]
            pending_copy: std::sync::Weak::new(),
            history_revision: 0,
            saved_history_revision: Some(0),
            next_history_revision: 1,
            view_zoom: 1.0,
            view_pan_x: 0.0,
            view_pan_y: 0.0,
            view_rotation_deg: 0.0,
            view_auto_fitted: false,
            view_user_adjusted: false,
            pixel_grid_visible: false,
            black_white_preview: false,
            mirror_preview: false,
            tile_preview: false,
            navigator_thumbnail_url: mem_images::blank_placeholder(),
            perspective,
            curve_pen: CurvePenPath::new(CurveInterpolationMode::CatmullRom),
            filter_backup: None,
            softened_layers: Vec::new(),
            color_range: None,
            free_transform: None,
            layer_adjust_preview: None,
            active_text_preview: None,
            active_stroke: None,
            composite_cache_rgba: Vec::new(),
            composite_cache_bgra_premul: Vec::new(),
            tier_cache: ThreeTierCompositeCache::default(),
            updates: Updates::default(),
            composite_dirty: true,
            dirty_rect: Some((0, 0, width, height)),
            recording_dirty_rect: Some((0, 0, width, height)),
            present_dirty_rect: Some((0, 0, width, height)),
            present_full_dirty: true,
            pixel_revision: 1,
            thumb_content_revision: 1,
            thumb_synced_revision: 0,
            thumb_scheduled_signature: 0,
            overlay_revision: 1,
            revision: 1,
        };
        doc.normalize_layer_hierarchy();
        doc.compact_inactive_layers();
        doc.refresh_thumbnails();
        doc
    }

    pub fn to_project_document(&mut self) -> ProjectDocument {
        self.project_document(true)
    }

    /// File exporters consume only the visible layers. Skip encoding the
    /// editable source, especially when it extends far beyond the canvas.
    pub(crate) fn export_document_view(&mut self) -> ProjectDocument {
        self.project_document(false)
    }

    fn project_document(&mut self, editable: bool) -> ProjectDocument {
        self.finish_3d_previews();
        if self.shared_brush.as_ref().is_some_and(|s| s.painted) {
            self.finish_shared_brush();
        }
        // Reuse the straight surface instead of making two more full-frame
        // copies for a 256-pixel cover. A save alone need not pin this cache.
        let transient = self.composite_cache_rgba.is_empty();
        self.ensure_composite_cache_rgba();
        let (preview_w, preview_h) =
            thumbnail_dimensions_nearest(self.width, self.height, PROJECT_PREVIEW_MAX_SIDE);
        let preview_bytes = misa_rin_formats::export::resize_rgba(
            &self.composite_cache_rgba,
            self.width,
            self.height,
            preview_w,
            preview_h,
            ResampleFilter::Nearest,
        )
        .ok()
        .and_then(|small| {
            misa_rin_formats::export::encode_png_rgba(&small, preview_w, preview_h).ok()
        });

        if transient {
            self.composite_cache_rgba = Vec::new();
        }

        let pending = editable.then(|| self.pending_ink_snapshot()).flatten();
        let layers = self
            .layers
            .iter()
            .map(|l| pending.as_ref().filter(|p| p.id == l.id).unwrap_or(l))
            .map(|l| CanvasLayerData {
                id: l.id.clone(),
                name: l.name.clone(),
                visible: l.visible,
                opacity: l.opacity as f32,
                locked: l.locked,
                alpha_lock: l.alpha_lock,
                clipping_mask: l.clipping_mask,
                blend_mode: blend_to_rin(l.blend_mode.clone()),
                fill_color: None,
                bitmap: if l.is_group {
                    None
                } else {
                    Some(l.pixels.rgba(self.width, self.height))
                },
                bitmap_width: if l.is_group { None } else { Some(self.width) },
                bitmap_height: if l.is_group { None } else { Some(self.height) },
                bitmap_left: if l.is_group { None } else { Some(0) },
                bitmap_top: if l.is_group { None } else { Some(0) },
                text: l.text.clone(),
                scene_3d: l.scene_3d.as_ref().map(|s| s.to_rin_data()),
                transform_source: l
                    .transform_source
                    .as_ref()
                    .filter(|_| editable)
                    .map(|s| s.encode(self.width, self.height)),
                is_group: l.is_group,
                parent_id: l.parent_id.clone(),
                expanded: l.expanded,
            })
            .collect();

        let perspective_guide = Some(PerspectiveGuideState {
            mode: match self.perspective.mode {
                CreativePerspectiveMode::Off => RinPerspectiveMode::Off,
                CreativePerspectiveMode::OnePoint => RinPerspectiveMode::OnePoint,
                CreativePerspectiveMode::TwoPoint => RinPerspectiveMode::TwoPoint,
                CreativePerspectiveMode::ThreePoint => RinPerspectiveMode::ThreePoint,
            },
            enabled: self.perspective.enabled,
            visible: self.perspective.visible,
            horizon_y: self.perspective.horizon_y as f32,
            vp1: PointF::new(self.perspective.vp1.x as f32, self.perspective.vp1.y as f32),
            vp2: self
                .perspective
                .vp2
                .map(|p| PointF::new(p.x as f32, p.y as f32)),
            vp3: self
                .perspective
                .vp3
                .map(|p| PointF::new(p.x as f32, p.y as f32)),
            snap_angle_tolerance_degrees: self.perspective.snap_angle_tolerance_degrees as f32,
        });

        ProjectDocument {
            id: self.id.clone(),
            name: self.title.clone(),
            settings: CanvasSettings {
                width: self.width as f32,
                height: self.height as f32,
                background_color: self.background_color,
                creation_logic: CanvasCreationLogic::MultiThread,
            },
            created_at_micros: self.created_at_micros,
            updated_at_micros: now_micros(),
            layers,
            preview_bytes,
            path: self.path.clone(),
            perspective_guide,
            timelapse_bundle: None,
        }
    }
}

// =============================================================================
// Conversions & Math Helpers
// =============================================================================

pub fn blend_to_rin(mode: BlendMode) -> CanvasLayerBlendMode {
    match mode {
        BlendMode::Normal => CanvasLayerBlendMode::Normal,
        BlendMode::PassThrough => CanvasLayerBlendMode::PassThrough,
        BlendMode::Multiply => CanvasLayerBlendMode::Multiply,
        BlendMode::Dissolve => CanvasLayerBlendMode::Dissolve,
        BlendMode::Darken => CanvasLayerBlendMode::Darken,
        BlendMode::ColorBurn => CanvasLayerBlendMode::ColorBurn,
        BlendMode::LinearBurn => CanvasLayerBlendMode::LinearBurn,
        BlendMode::DarkerColor => CanvasLayerBlendMode::DarkerColor,
        BlendMode::Lighten => CanvasLayerBlendMode::Lighten,
        BlendMode::Screen => CanvasLayerBlendMode::Screen,
        BlendMode::ColorDodge => CanvasLayerBlendMode::ColorDodge,
        BlendMode::LinearDodge => CanvasLayerBlendMode::LinearDodge,
        BlendMode::LighterColor => CanvasLayerBlendMode::LighterColor,
        BlendMode::Overlay => CanvasLayerBlendMode::Overlay,
        BlendMode::SoftLight => CanvasLayerBlendMode::SoftLight,
        BlendMode::HardLight => CanvasLayerBlendMode::HardLight,
        BlendMode::VividLight => CanvasLayerBlendMode::VividLight,
        BlendMode::LinearLight => CanvasLayerBlendMode::LinearLight,
        BlendMode::PinLight => CanvasLayerBlendMode::PinLight,
        BlendMode::HardMix => CanvasLayerBlendMode::HardMix,
        BlendMode::Difference => CanvasLayerBlendMode::Difference,
        BlendMode::Exclusion => CanvasLayerBlendMode::Exclusion,
        BlendMode::Subtract => CanvasLayerBlendMode::Subtract,
        BlendMode::Divide => CanvasLayerBlendMode::Divide,
        BlendMode::Hue => CanvasLayerBlendMode::Hue,
        BlendMode::Saturation => CanvasLayerBlendMode::Saturation,
        BlendMode::Color => CanvasLayerBlendMode::Color,
        BlendMode::Luminosity => CanvasLayerBlendMode::Luminosity,
    }
}

pub fn blend_from_rin(mode: CanvasLayerBlendMode) -> BlendMode {
    match mode {
        CanvasLayerBlendMode::Normal => BlendMode::Normal,
        CanvasLayerBlendMode::PassThrough => BlendMode::PassThrough,
        CanvasLayerBlendMode::Multiply => BlendMode::Multiply,
        CanvasLayerBlendMode::Dissolve => BlendMode::Dissolve,
        CanvasLayerBlendMode::Darken => BlendMode::Darken,
        CanvasLayerBlendMode::ColorBurn => BlendMode::ColorBurn,
        CanvasLayerBlendMode::LinearBurn => BlendMode::LinearBurn,
        CanvasLayerBlendMode::DarkerColor => BlendMode::DarkerColor,
        CanvasLayerBlendMode::Lighten => BlendMode::Lighten,
        CanvasLayerBlendMode::Screen => BlendMode::Screen,
        CanvasLayerBlendMode::ColorDodge => BlendMode::ColorDodge,
        CanvasLayerBlendMode::LinearDodge => BlendMode::LinearDodge,
        CanvasLayerBlendMode::LighterColor => BlendMode::LighterColor,
        CanvasLayerBlendMode::Overlay => BlendMode::Overlay,
        CanvasLayerBlendMode::SoftLight => BlendMode::SoftLight,
        CanvasLayerBlendMode::HardLight => BlendMode::HardLight,
        CanvasLayerBlendMode::VividLight => BlendMode::VividLight,
        CanvasLayerBlendMode::LinearLight => BlendMode::LinearLight,
        CanvasLayerBlendMode::PinLight => BlendMode::PinLight,
        CanvasLayerBlendMode::HardMix => BlendMode::HardMix,
        CanvasLayerBlendMode::Difference => BlendMode::Difference,
        CanvasLayerBlendMode::Exclusion => BlendMode::Exclusion,
        CanvasLayerBlendMode::Subtract => BlendMode::Subtract,
        CanvasLayerBlendMode::Divide => BlendMode::Divide,
        CanvasLayerBlendMode::Hue => BlendMode::Hue,
        CanvasLayerBlendMode::Saturation => BlendMode::Saturation,
        CanvasLayerBlendMode::Color => BlendMode::Color,
        CanvasLayerBlendMode::Luminosity => BlendMode::Luminosity,
    }
}

pub fn text_align_to_rin(a: TextAlign) -> RinTextAlign {
    match a {
        TextAlign::Left => RinTextAlign::Left,
        TextAlign::Center => RinTextAlign::Center,
        TextAlign::Right => RinTextAlign::Right,
    }
}

pub fn text_align_from_rin(a: RinTextAlign) -> TextAlign {
    match a {
        RinTextAlign::Center => TextAlign::Center,
        RinTextAlign::Right | RinTextAlign::End => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

pub fn text_orientation_to_rin(o: TextOrientation) -> RinTextOrientation {
    match o {
        TextOrientation::Horizontal => RinTextOrientation::Horizontal,
        TextOrientation::Vertical => RinTextOrientation::Vertical,
    }
}

pub fn text_orientation_from_rin(o: RinTextOrientation) -> TextOrientation {
    match o {
        RinTextOrientation::Horizontal => TextOrientation::Horizontal,
        RinTextOrientation::Vertical => TextOrientation::Vertical,
    }
}

pub fn free_transform_to_view(ft: &FreeTransformState, active: bool) -> FreeTransformViewState {
    FreeTransformViewState {
        active,
        translate_x: ft.translation.x,
        translate_y: ft.translation.y,
        scale_x: ft.scale_x,
        scale_y: ft.scale_y,
        rotation_deg: ft.rotation.to_degrees(),
        active_handle: ft
            .active_handle()
            .map(|h| format!("{h:?}"))
            .unwrap_or_default(),
    }
}

pub fn argb_to_rgba_arr(argb: u32) -> [u8; 4] {
    [
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
        ((argb >> 24) & 0xff) as u8,
    ]
}
