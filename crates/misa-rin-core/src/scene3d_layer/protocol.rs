use bern::media::MediaSource;
use misa_rin_creative::{
    DEFAULT_LINE_THRESHOLD_DEG, DEFAULT_LINE_TOON_STEPS, DEFAULT_LINE_WIDTH,
    DEFAULT_NOTAN_THRESHOLD, Scene3dFeaturePart, Scene3dFeatureSide, Scene3dGizmoMode,
    default_scene3d_camera_presets,
};
use misa_rin_protocol::misarin::{
    ActiveScene3dState, Scene3dCameraPresetSummary, Scene3dModelOption, Scene3dNodeSummary,
    Scene3dPaintSublayerSummary, Scene3dTemplateSummary,
};

use crate::plugin_manager::{PluginScene3dModelOption, normalize_plugin_asset_rel};

use super::codec::{
    active_feature_scalars, attach_anchor_to_str, feature_part_to_str, feature_side_to_str,
    gizmo_mode_to_str, guide_mode_to_u8, rgb_f32_to_hex, round_1dp, round_2dp, shading_mode_to_name,
    shading_mode_to_u8,
};
use super::{Scene3dLayerState, Scene3dNodeKind};

impl Scene3dLayerState {
    /// 构建协议层 `ActiveScene3dState` 快照供前端画布悬浮条与详情面板绑定。
    #[allow(clippy::too_many_arguments)]
    pub fn build_active_state(
        &self,
        layer_id: &str,
        orbit_mode: bool,
        panel_expanded: bool,
        is_zh: bool,
        selected_feature_part: Scene3dFeaturePart,
        selected_feature_side: Scene3dFeatureSide,
        quad_view_open: bool,
        quad_view_version: i64,
        quad_view_urls: &[MediaSource; 4],
        gizmo_mode: Scene3dGizmoMode,
        templates: Vec<Scene3dTemplateSummary>,
        plugin_models: Vec<PluginScene3dModelOption>,
    ) -> ActiveScene3dState {
        let paint_layers = self
            .paint_layers
            .iter()
            .rev()
            .map(|sub| Scene3dPaintSublayerSummary {
                id: sub.id.clone(),
                name: sub.name.clone(),
                visible: sub.visible,
                opacity: sub.opacity as f64,
                opacity_pct: (sub.opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
                is_active: sub.id == self.active_paint_layer_id,
                locked: sub.locked,
                base_locked: sub.base_locked,
            })
            .collect();

        let presets_src = self
            .asset
            .as_ref()
            .map(|a| a.camera_presets.clone())
            .unwrap_or_else(default_scene3d_camera_presets);
        let camera_presets = presets_src
            .into_iter()
            .map(|p| Scene3dCameraPresetSummary {
                id: p.id,
                label: if is_zh {
                    if !p.label_zh.is_empty() {
                        p.label_zh
                    } else {
                        p.label_en
                    }
                } else if !p.label_en.is_empty() {
                    p.label_en
                } else {
                    p.label_zh
                },
                yaw_deg: p.yaw_deg as f64,
                pitch_deg: p.pitch_deg as f64,
                fov_deg: p.fov_deg as f64,
            })
            .collect();

        let mut nodes = Vec::with_capacity(self.extra_nodes.len() + 1);
        let body_id = self
            .extra_nodes
            .iter()
            .find(|n| n.record.kind == Scene3dNodeKind::BodyFigure)
            .map(|n| n.record.id.clone());
        for n in &self.extra_nodes {
            if n.record.kind == Scene3dNodeKind::BodyFigure {
                let r = &n.record;
                nodes.push(Scene3dNodeSummary {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    kind: "body_figure".to_string(),
                    parent_id: String::new(),
                    attach_anchor: "root".to_string(),
                    visible: r.visible,
                    tx: round_2dp(r.transform.translation[0] as f64),
                    ty: round_2dp(r.transform.translation[1] as f64),
                    tz: round_2dp(r.transform.translation[2] as f64),
                    rx_deg: round_1dp(r.transform.rotation_deg[0] as f64),
                    ry_deg: round_1dp(r.transform.rotation_deg[1] as f64),
                    rz_deg: round_1dp(r.transform.rotation_deg[2] as f64),
                    sx: round_2dp(r.transform.scale[0] as f64),
                    sy: round_2dp(r.transform.scale[1] as f64),
                    sz: round_2dp(r.transform.scale[2] as f64),
                });
            }
        }
        nodes.push(Scene3dNodeSummary {
            id: "primary_head".to_string(),
            name: self.asset_display_name.clone(),
            kind: "head".to_string(),
            parent_id: body_id.clone().unwrap_or_default(),
            attach_anchor: if body_id.is_some() {
                "head".to_string()
            } else {
                "root".to_string()
            },
            visible: true,
            tx: round_2dp(self.head_attach_transform.translation[0] as f64),
            ty: round_2dp(self.head_attach_transform.translation[1] as f64),
            tz: round_2dp(self.head_attach_transform.translation[2] as f64),
            rx_deg: round_1dp(self.head_attach_transform.rotation_deg[0] as f64),
            ry_deg: round_1dp(self.head_attach_transform.rotation_deg[1] as f64),
            rz_deg: round_1dp(self.head_attach_transform.rotation_deg[2] as f64),
            sx: round_2dp(self.head_attach_transform.scale[0] as f64),
            sy: round_2dp(self.head_attach_transform.scale[1] as f64),
            sz: round_2dp(self.head_attach_transform.scale[2] as f64),
        });
        for n in &self.extra_nodes {
            if n.record.kind == Scene3dNodeKind::Attachment {
                let r = &n.record;
                nodes.push(Scene3dNodeSummary {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    kind: "attachment".to_string(),
                    parent_id: r
                        .parent_id
                        .clone()
                        .unwrap_or_else(|| "primary_head".to_string()),
                    attach_anchor: attach_anchor_to_str(&r.attach_anchor),
                    visible: r.visible,
                    tx: round_2dp(r.transform.translation[0] as f64),
                    ty: round_2dp(r.transform.translation[1] as f64),
                    tz: round_2dp(r.transform.translation[2] as f64),
                    rx_deg: round_1dp(r.transform.rotation_deg[0] as f64),
                    ry_deg: round_1dp(r.transform.rotation_deg[1] as f64),
                    rz_deg: round_1dp(r.transform.rotation_deg[2] as f64),
                    sx: round_2dp(r.transform.scale[0] as f64),
                    sy: round_2dp(r.transform.scale[1] as f64),
                    sz: round_2dp(r.transform.scale[2] as f64),
                });
            }
        }

        let feat_vals = active_feature_scalars(
            &self.params.facial_features,
            selected_feature_part,
            selected_feature_side,
        );
        let facial_features_json =
            serde_json::to_string(&self.params.facial_features).unwrap_or_default();

        let current_rel_norm = self
            .asset_rel_path
            .as_deref()
            .map(normalize_plugin_asset_rel)
            .unwrap_or_default();
        let model_options: Vec<Scene3dModelOption> = plugin_models
            .into_iter()
            .map(|opt| {
                let opt_norm = normalize_plugin_asset_rel(&opt.asset_rel_path);
                let active = !current_rel_norm.is_empty() && opt_norm == current_rel_norm;
                Scene3dModelOption {
                    id: opt.id,
                    label: opt.label,
                    asset_rel_path: opt.asset_rel_path,
                    meta_rel_path: opt.meta_rel_path,
                    active,
                }
            })
            .collect();
        let has_model_switcher = model_options.len() > 1;

        ActiveScene3dState {
            active: true,
            layer_id: layer_id.to_string(),
            asset_display_name: self.asset_display_name.clone(),
            asset_rel_path: self.asset_rel_path.clone().unwrap_or_default(),
            has_model_switcher,
            model_options,
            missing_asset: self.missing_asset,
            missing_plugin_id: if self.missing_asset {
                self.plugin_id.clone().unwrap_or_default()
            } else {
                String::new()
            },
            orbit_mode,
            has_view_morphs: self.asset.as_ref().is_some_and(|a| a.has_view_morphs),
            has_style_morphs: self.asset.as_ref().is_some_and(|a| a.has_style_morphs),
            has_feature_morphs: self.asset.as_ref().is_some_and(|a| a.has_feature_morphs),
            yaw_deg: round_1dp(self.params.camera.yaw_deg as f64),
            pitch_deg: round_1dp(self.params.camera.pitch_deg as f64),
            roll_deg: round_1dp(self.params.camera.roll_deg as f64),
            fov_deg: round_1dp(self.params.camera.fov_deg as f64),
            distance: round_2dp(self.params.camera.distance as f64),
            pan_x: round_1dp(self.params.camera.pan_x as f64),
            pan_y: round_1dp(self.params.camera.pan_y as f64),
            model_scale: round_2dp(self.params.camera.model_scale as f64),
            manga_perspective: round_2dp(self.params.camera.manga_perspective as f64),
            shading_mode: shading_mode_to_u8(self.params.shading_mode) as i64,
            shading_mode_name: shading_mode_to_name(self.params.shading_mode).to_string(),
            light_preset: self.params.light_preset as i64,
            light_azimuth_deg: round_1dp(self.params.light_azimuth_deg as f64),
            light_elevation_deg: round_1dp(self.params.light_elevation_deg as f64),
            key_light_enabled: self.params.key_light_enabled,
            key_light_color: rgb_f32_to_hex(self.params.key_light_color),
            key_light_intensity: round_2dp(self.params.key_light_intensity as f64),
            fill_light_enabled: self.params.fill_light_enabled,
            fill_light_azimuth_deg: round_1dp(self.params.fill_light_azimuth_deg as f64),
            fill_light_elevation_deg: round_1dp(self.params.fill_light_elevation_deg as f64),
            fill_light_color: rgb_f32_to_hex(self.params.fill_light_color),
            fill_light_intensity: round_2dp(self.params.fill_light_intensity as f64),
            cast_shadows: self.params.cast_shadows,
            shadow_softness: round_2dp(self.params.shadow_softness as f64),
            shadow_strength: round_2dp(self.params.shadow_strength as f64),
            mat_base_color: rgb_f32_to_hex(self.params.material.base_color),
            mat_opacity: round_2dp(self.params.material.opacity as f64),
            mat_roughness: round_2dp(self.params.material.roughness as f64),
            mat_metallic: round_2dp(self.params.material.metallic as f64),
            mat_glow_color: rgb_f32_to_hex(self.params.material.glow_color),
            mat_glow_strength: round_2dp(self.params.material.glow_strength as f64),
            mat_ao_strength: round_2dp(self.params.material.ao_strength as f64),
            mat_normal_strength: round_2dp(self.params.material.normal_strength as f64),
            show_outline: self.params.show_outline,
            outline_width: round_2dp(self.params.outline_width as f64),
            notan_threshold: round_2dp(self.params.notan_threshold as f64),
            line_width: round_1dp(self.params.line_width as f64),
            line_threshold_deg: round_1dp(self.params.line_threshold_deg as f64),
            line_shade: self.params.line_shade,
            toon_steps: self.params.toon_steps as i64,
            show_base_texture: self.params.show_base_texture,
            show_shading: self.params.show_shading,
            view_morph_enabled: self.params.view_morph_enabled,
            view_morph_strength: round_2dp(self.params.view_morph_strength as f64),
            guide_mode: guide_mode_to_u8(self.params.guide_mode) as i64,
            guide_opacity: round_2dp(self.params.guide_opacity as f64),
            guide_opacity_pct: (self.params.guide_opacity.clamp(0.0, 1.0) * 100.0).round() as i64,
            guide_above_paint: self.params.guide_above_paint,
            guide_show_center_line: self.params.guide_show_center_line,
            guide_show_plane_break: self.params.guide_show_plane_break,
            guide_show_neck_planes: self.params.guide_show_neck_planes,
            symmetry_x: self.params.symmetry_x,
            panel_expanded,
            mix_realistic: round_2dp(self.params.face_mixer.realistic as f64),
            mix_manga_soft: round_2dp(self.params.face_mixer.manga_soft as f64),
            mix_manga_hard: round_2dp(self.params.face_mixer.manga_hard as f64),
            mix_anime_soft: round_2dp(self.params.face_mixer.anime_soft as f64),
            mix_anime_hard: round_2dp(self.params.face_mixer.anime_hard as f64),
            mix_toon_soft: round_2dp(self.params.face_mixer.toon_soft as f64),
            mix_tough: round_2dp(self.params.face_mixer.tough as f64),
            mix_chibi: round_2dp(self.params.face_mixer.chibi as f64),
            limit_face_mixer: self.params.face_mixer.limit_face_mixer,
            selected_feature_part: feature_part_to_str(selected_feature_part).to_string(),
            selected_feature_side: feature_side_to_str(selected_feature_side).to_string(),
            feat_v0: feat_vals[0],
            feat_v1: feat_vals[1],
            feat_v2: feat_vals[2],
            feat_v3: feat_vals[3],
            feat_v4: feat_vals[4],
            feat_v5: feat_vals[5],
            head_scale_x: round_2dp(self.params.facial_features.head.scale_xyz[0] as f64),
            head_scale_y: round_2dp(self.params.facial_features.head.scale_xyz[1] as f64),
            head_scale_z: round_2dp(self.params.facial_features.head.scale_xyz[2] as f64),
            head_dir_tilt_deg: round_1dp(self.params.facial_features.direction.tilt_deg as f64),
            head_dir_angle_deg: round_1dp(self.params.facial_features.direction.angle_deg as f64),
            head_dir_side_tilt_deg: round_1dp(
                self.params.facial_features.direction.side_tilt_deg as f64,
            ),
            facial_features_json,
            quad_view_open,
            quad_view_version,
            quad_view_current_url: quad_view_urls[0].clone(),
            quad_view_front_url: quad_view_urls[1].clone(),
            quad_view_side_url: quad_view_urls[2].clone(),
            quad_view_top_url: quad_view_urls[3].clone(),
            gizmo_mode: gizmo_mode_to_str(gizmo_mode).to_string(),
            attached_to_body_figure: body_id.is_some(),
            show_parent_figure_head: self.show_parent_figure_head,
            nodes,
            templates,
            active_paint_layer_id: self.active_paint_layer_id.clone(),
            paint_layers,
            camera_presets,
        }
    }
}

/// 当选中图层不是 3D 图层时返回的默认空 `ActiveScene3dState`。
#[allow(clippy::too_many_arguments)]
pub fn empty_active_scene3d_state(
    orbit_mode: bool,
    panel_expanded: bool,
    selected_feature_part: Scene3dFeaturePart,
    selected_feature_side: Scene3dFeatureSide,
    quad_view_open: bool,
    quad_view_version: i64,
    quad_view_urls: &[MediaSource; 4],
    gizmo_mode: Scene3dGizmoMode,
    templates: Vec<Scene3dTemplateSummary>,
) -> ActiveScene3dState {
    ActiveScene3dState {
        active: false,
        layer_id: String::new(),
        asset_display_name: String::new(),
        asset_rel_path: String::new(),
        has_model_switcher: false,
        model_options: Vec::new(),
        missing_asset: false,
        missing_plugin_id: String::new(),
        orbit_mode,
        has_view_morphs: false,
        has_style_morphs: false,
        has_feature_morphs: false,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        fov_deg: 35.0,
        distance: 2.6,
        pan_x: 0.0,
        pan_y: 0.0,
        model_scale: 1.0,
        manga_perspective: 0.0,
        shading_mode: 0,
        shading_mode_name: "cel".to_string(),
        light_preset: 1,
        light_azimuth_deg: 36.0,
        light_elevation_deg: 28.0,
        key_light_enabled: true,
        key_light_color: "#FFFFFF".to_string(),
        key_light_intensity: 1.0,
        fill_light_enabled: false,
        fill_light_azimuth_deg: -55.0,
        fill_light_elevation_deg: 12.0,
        fill_light_color: "#B8D6FF".to_string(),
        fill_light_intensity: 0.45,
        cast_shadows: false,
        shadow_softness: 1.0,
        shadow_strength: 0.65,
        mat_base_color: "#FFFFFF".to_string(),
        mat_opacity: 1.0,
        mat_roughness: 0.55,
        mat_metallic: 0.0,
        mat_glow_color: "#000000".to_string(),
        mat_glow_strength: 0.0,
        mat_ao_strength: 1.0,
        mat_normal_strength: 1.0,
        show_outline: true,
        outline_width: 1.35,
        notan_threshold: round_2dp(DEFAULT_NOTAN_THRESHOLD as f64),
        line_width: round_1dp(DEFAULT_LINE_WIDTH as f64),
        line_threshold_deg: round_1dp(DEFAULT_LINE_THRESHOLD_DEG as f64),
        line_shade: false,
        toon_steps: DEFAULT_LINE_TOON_STEPS as i64,
        show_base_texture: true,
        show_shading: true,
        view_morph_enabled: true,
        view_morph_strength: 1.0,
        guide_mode: 0,
        guide_opacity: 0.65,
        guide_opacity_pct: 65,
        guide_above_paint: true,
        guide_show_center_line: true,
        guide_show_plane_break: true,
        guide_show_neck_planes: true,
        symmetry_x: false,
        panel_expanded,
        mix_realistic: 0.0,
        mix_manga_soft: 0.0,
        mix_manga_hard: 0.0,
        mix_anime_soft: 0.0,
        mix_anime_hard: 0.0,
        mix_toon_soft: 0.0,
        mix_tough: 0.0,
        mix_chibi: 0.0,
        limit_face_mixer: true,
        selected_feature_part: feature_part_to_str(selected_feature_part).to_string(),
        selected_feature_side: feature_side_to_str(selected_feature_side).to_string(),
        feat_v0: 0.0,
        feat_v1: 0.0,
        feat_v2: 0.0,
        feat_v3: 0.0,
        feat_v4: 0.0,
        feat_v5: 0.0,
        head_scale_x: 1.0,
        head_scale_y: 1.0,
        head_scale_z: 1.0,
        head_dir_tilt_deg: 0.0,
        head_dir_angle_deg: 0.0,
        head_dir_side_tilt_deg: 0.0,
        facial_features_json: "{}".to_string(),
        quad_view_open,
        quad_view_version,
        quad_view_current_url: quad_view_urls[0].clone(),
        quad_view_front_url: quad_view_urls[1].clone(),
        quad_view_side_url: quad_view_urls[2].clone(),
        quad_view_top_url: quad_view_urls[3].clone(),
        gizmo_mode: gizmo_mode_to_str(gizmo_mode).to_string(),
        attached_to_body_figure: false,
        show_parent_figure_head: false,
        nodes: Vec::new(),
        templates,
        active_paint_layer_id: String::new(),
        paint_layers: Vec::new(),
        camera_presets: Vec::new(),
    }
}

