//! 二次元人偶与打光参考插件（`anime-pose-3d`）宿主状态、资产加载与渲染桥接。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use misa_rin_creative::{
    AnimeBodyShapeParams, AnimeCameraPreset, AnimeHandPose, AnimeLightingPreset, AnimePoseAsset,
    AnimePoseRenderParams, AnimeRenderMode, BUILTIN_ANIME_BUST_PRESETS, BUILTIN_ANIME_HAND_POSES,
    BUILTIN_ANIME_POSES, find_builtin_bust_preset, find_builtin_hand_pose, find_builtin_pose,
    render_anime_pose_rgba,
};
use misa_rin_protocol::misarin::{
    AnimeBodyMorphSlider, AnimeHandPoseState, AnimePoseBakeResolution, AnimePoseCameraPreset,
    AnimePoseLightingPreset, AnimePosePresetInfo, AnimePoseRenderMode, AnimePoseState,
};

pub const ANIME_POSE_PLUGIN_ID: &str = "anime-pose-3d";
pub const ANIME_POSE_STUDIO_VIEWPORT_ID: &str = "anime_pose:studio";

/// 规范化滑块两位小数精度，消除 `f32 -> f64` 转换或步进累加产生的二进制尾差（如 `0.40000000000000013`）。
#[inline]
pub fn round_slider_2dp(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

#[derive(Debug, Clone)]
pub struct AnimePoseCardScene {
    pub card_id: String,
    pub pose_id: String,
    pub camera_preset: AnimePoseCameraPreset,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub zoom: f64,
    pub base_distance: f64,
    pub target_y: f64,
    pub fov_deg: f64,
    pub viewport_width: u32,
    pub viewport_height: u32,
}

impl Default for AnimePoseCardScene {
    fn default() -> Self {
        let (yaw, pitch, dist, ty, fov) = AnimeCameraPreset::FrontFull.default_camera();
        Self {
            card_id: String::new(),
            pose_id: "stand_natural".to_string(),
            camera_preset: AnimePoseCameraPreset::FrontFull,
            yaw_deg: yaw as f64,
            pitch_deg: pitch as f64,
            zoom: 1.0,
            base_distance: dist as f64,
            target_y: ty as f64,
            fov_deg: fov as f64,
            viewport_width: 340,
            viewport_height: 360,
        }
    }
}

pub struct AnimePoseHost {
    asset: Option<Arc<AnimePoseAsset>>,
    last_error: Option<String>,
}

impl Default for AnimePoseHost {
    fn default() -> Self {
        Self {
            asset: None,
            last_error: None,
        }
    }
}

impl AnimePoseHost {
    pub fn load_with_plugin_assets(
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) -> Self {
        let mut host = Self::default();
        let (glb_bytes, meta_bytes) = Self::find_asset_bytes(plugin_assets_dir, plugin_assets_vfs);
        let Some(glb) = glb_bytes else {
            host.last_error = Some("未找到 anime_female_6head.glb 模型资产".to_string());
            return host;
        };
        match AnimePoseAsset::from_glb_bytes(&glb, meta_bytes.as_deref()) {
            Ok(asset) => {
                log::info!(
                    "[anime_pose_host] Loaded GLB asset: verts={}, morphs={}",
                    asset.vertex_count(),
                    asset.morph_count()
                );
                host.asset = Some(Arc::new(asset));
            }
            Err(err) => {
                log::warn!("[anime_pose_host] Failed to parse GLB asset: {err}");
                host.last_error = Some(err.to_string());
            }
        }
        host
    }

    fn find_asset_bytes(
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        let glb_candidates = [
            "anime_female_6head.glb",
            "models/anime_female_6head.glb",
            "assets/anime_female_6head.glb",
        ];
        let meta_candidates = [
            "anime_female_6head_meta.json",
            "models/anime_female_6head_meta.json",
            "assets/anime_female_6head_meta.json",
        ];

        // 1. 优先内存 VFS（ZIP / Web 插件包）
        if let Some(vfs) = plugin_assets_vfs {
            let glb = glb_candidates.iter().find_map(|k| vfs.get(*k).cloned());
            if glb.is_some() {
                let meta = meta_candidates.iter().find_map(|k| vfs.get(*k).cloned());
                return (glb, meta);
            }
        }

        // 2. 插件磁盘 assets 目录
        if let Some(dir) = plugin_assets_dir {
            for rel in &glb_candidates {
                let p = dir.join(rel);
                if let Ok(bytes) = std::fs::read(&p) {
                    let meta = meta_candidates
                        .iter()
                        .find_map(|mr| std::fs::read(dir.join(mr)).ok());
                    return (Some(bytes), meta);
                }
            }
        }

        (None, None)
    }

    pub fn is_loaded(&self) -> bool {
        self.asset.is_some()
    }

    pub fn asset(&self) -> Option<Arc<AnimePoseAsset>> {
        self.asset.clone()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// 将当前已加载 GLB 资产中的通用扩展体型 Morph 同步到状态列表（保留用户已调数值）
    pub fn sync_body_morphs_to_state(&self, st: &mut AnimePoseState, locale_tag: &str) {
        let Some(asset) = self.asset.as_ref() else {
            return;
        };
        let is_en = crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En;
        let prev_vals: HashMap<String, f64> = st
            .body_morphs
            .iter()
            .map(|m| (m.id.clone(), m.value))
            .collect();
        st.body_morphs = asset
            .extra_body_morph_specs()
            .iter()
            .map(|sp| {
                let label = if let Some(localized) =
                    crate::i18n::anime_body_morph_name(&sp.id, locale_tag)
                {
                    localized.to_string()
                } else if is_en {
                    if !sp.label_en.is_empty() {
                        sp.label_en.clone()
                    } else {
                        sp.id.clone()
                    }
                } else if !sp.label_zh.is_empty() {
                    sp.label_zh.clone()
                } else if !sp.label_en.is_empty() {
                    sp.label_en.clone()
                } else {
                    sp.id.clone()
                };
                let min = round_slider_2dp(sp.min as f64);
                let max = round_slider_2dp(sp.max as f64);
                let def = round_slider_2dp((sp.default_value as f64).clamp(min, max));
                let val = round_slider_2dp(
                    prev_vals
                        .get(&sp.id)
                        .copied()
                        .unwrap_or(def)
                        .clamp(min, max),
                );
                AnimeBodyMorphSlider {
                    id: sp.id.clone(),
                    label,
                    min,
                    max,
                    value: val,
                    default_value: def,
                }
            })
            .collect();
        st.has_extra_body_morphs = !st.body_morphs.is_empty();
    }

    pub fn render_rgba(
        &self,
        params: &AnimePoseRenderParams,
        width: u32,
        height: u32,
    ) -> Option<Vec<u8>> {
        let asset = self.asset.as_ref()?;
        Some(render_anime_pose_rgba(asset, params, width, height))
    }
}

pub fn format_sun_time_label(hours: f64) -> String {
    let locale = bern::platform::ui_language();
    crate::i18n::format_sun_time_localized(hours, &locale)
}

pub fn format_sun_time_label_localized(hours: f64, locale_tag: &str) -> String {
    crate::i18n::format_sun_time_localized(hours, locale_tag)
}

pub fn anime_pose_label_localized(pose_id: &str, locale_tag: &str) -> String {
    if let Some(label) = crate::i18n::anime_pose_name(pose_id, locale_tag) {
        return label.to_string();
    }
    let pose = find_builtin_pose(pose_id);
    if crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En {
        pose.label_en.to_string()
    } else {
        pose.label_zh.to_string()
    }
}

pub fn builtin_pose_infos() -> Vec<AnimePosePresetInfo> {
    let locale = bern::platform::ui_language();
    builtin_pose_infos_localized(&locale)
}

pub fn builtin_pose_infos_localized(locale_tag: &str) -> Vec<AnimePosePresetInfo> {
    BUILTIN_ANIME_POSES
        .iter()
        .map(|p| AnimePosePresetInfo {
            id: p.id.to_string(),
            label: anime_pose_label_localized(p.id, locale_tag),
        })
        .collect()
}

pub fn anime_hand_pose_label_localized(preset_id: &str, locale_tag: &str) -> String {
    let hp = find_builtin_hand_pose(preset_id);
    if crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En {
        hp.label_en.to_string()
    } else {
        hp.label_zh.to_string()
    }
}

pub fn builtin_hand_pose_infos_localized(locale_tag: &str) -> Vec<AnimePosePresetInfo> {
    BUILTIN_ANIME_HAND_POSES
        .iter()
        .map(|p| AnimePosePresetInfo {
            id: p.id.to_string(),
            label: anime_hand_pose_label_localized(p.id, locale_tag),
        })
        .collect()
}

pub fn anime_bust_preset_label_localized(preset_id: &str, locale_tag: &str) -> String {
    if let Some(label) = crate::i18n::anime_bust_preset_name(preset_id, locale_tag) {
        return label.to_string();
    }
    let bp = find_builtin_bust_preset(preset_id);
    if crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En {
        bp.label_en.to_string()
    } else {
        bp.label_zh.to_string()
    }
}

pub fn builtin_bust_preset_infos_localized(locale_tag: &str) -> Vec<AnimePosePresetInfo> {
    BUILTIN_ANIME_BUST_PRESETS
        .iter()
        .map(|p| AnimePosePresetInfo {
            id: p.id.to_string(),
            label: anime_bust_preset_label_localized(p.id, locale_tag),
        })
        .collect()
}

pub fn hand_state_from_preset(preset_id: &str) -> AnimeHandPoseState {
    let hp = find_builtin_hand_pose(preset_id);
    AnimeHandPoseState {
        preset_id: hp.id.to_string(),
        thumb_curl: round_slider_2dp(hp.pose.finger_curls[0] as f64),
        index_curl: round_slider_2dp(hp.pose.finger_curls[1] as f64),
        middle_curl: round_slider_2dp(hp.pose.finger_curls[2] as f64),
        ring_curl: round_slider_2dp(hp.pose.finger_curls[3] as f64),
        pinky_curl: round_slider_2dp(hp.pose.finger_curls[4] as f64),
        spread: round_slider_2dp(hp.pose.spread as f64),
        thumb_oppose: round_slider_2dp(hp.pose.thumb_oppose as f64),
    }
}

pub fn to_creative_hand_pose(st: &AnimeHandPoseState) -> AnimeHandPose {
    AnimeHandPose::new(
        [
            st.thumb_curl as f32,
            st.index_curl as f32,
            st.middle_curl as f32,
            st.ring_curl as f32,
            st.pinky_curl as f32,
        ],
        st.spread as f32,
        st.thumb_oppose as f32,
    )
    .clamped()
}

pub fn default_anime_pose_state() -> AnimePoseState {
    let locale = bern::platform::ui_language();
    default_anime_pose_state_localized(&locale)
}

pub fn default_anime_pose_state_localized(locale_tag: &str) -> AnimePoseState {
    let (yaw, pitch, _dist, _ty, fov) = AnimeCameraPreset::FrontFull.default_camera();
    let sun_h = 10.5;
    let default_pose = find_builtin_pose("stand_natural");
    let default_bust = find_builtin_bust_preset("standard");
    AnimePoseState {
        model_loaded: false,
        active_card_id: String::new(),
        pose_id: default_pose.id.to_string(),
        pose_label: anime_pose_label_localized(default_pose.id, locale_tag),
        poses: builtin_pose_infos_localized(locale_tag),
        hand_presets: builtin_hand_pose_infos_localized(locale_tag),
        left_hand: hand_state_from_preset(default_pose.default_left_hand),
        right_hand: hand_state_from_preset(default_pose.default_right_hand),
        bust_presets: builtin_bust_preset_infos_localized(locale_tag),
        bust_preset: default_bust.id.to_string(),
        bust_size: round_slider_2dp(default_bust.bust_size as f64),
        bust_gravity: round_slider_2dp(default_bust.bust_gravity as f64),
        bust_cleavage: round_slider_2dp(default_bust.bust_cleavage as f64),
        has_extra_body_morphs: false,
        body_morphs: Vec::new(),
        camera_preset: AnimePoseCameraPreset::FrontFull,
        yaw_deg: yaw as f64,
        pitch_deg: pitch as f64,
        zoom: 1.0,
        fov_deg: fov as f64,
        render_mode: AnimePoseRenderMode::Cel,
        lighting_preset: AnimePoseLightingPreset::Sun,
        sun_time_hours: sun_h,
        sun_time_label: format_sun_time_label_localized(sun_h, locale_tag),
        sun_azimuth_offset_deg: 24.0,
        light_azimuth_deg: 38.0,
        light_elevation_deg: 28.0,
        follow_camera_light: false,
        ambient_strength: 0.45,
        rim_strength: 0.42,
        cel_threshold: 0.06,
        anime_correct_enabled: true,
        anime_correct_strength: 1.0,
        show_outline: true,
        outline_width: 1.45,
        show_face_guides: false,
        show_body_guides: false,
        show_texture: true,
        bake_transparent_bg: true,
        bake_resolution: AnimePoseBakeResolution::Canvas,
        studio_viewport_revision: 0,
        studio_viewport_url: crate::mem_images::blank_placeholder(),
        bake_busy: false,
        bake_status: String::new(),
    }
}

pub fn to_creative_render_mode(m: &AnimePoseRenderMode) -> AnimeRenderMode {
    match m {
        AnimePoseRenderMode::Cel => AnimeRenderMode::Cel,
        AnimePoseRenderMode::Sketch => AnimeRenderMode::Sketch,
        AnimePoseRenderMode::Sculpt => AnimeRenderMode::Sculpt,
    }
}

pub fn to_creative_lighting_preset(p: &AnimePoseLightingPreset) -> AnimeLightingPreset {
    match p {
        AnimePoseLightingPreset::Sun => AnimeLightingPreset::Sun,
        AnimePoseLightingPreset::Studio => AnimeLightingPreset::Studio,
        AnimePoseLightingPreset::Backlight => AnimeLightingPreset::Backlight,
        AnimePoseLightingPreset::TopDrama => AnimeLightingPreset::TopDrama,
        AnimePoseLightingPreset::Moonlight => AnimeLightingPreset::Moonlight,
        AnimePoseLightingPreset::NeonDual => AnimeLightingPreset::NeonDual,
    }
}

pub fn to_creative_camera_preset(p: &AnimePoseCameraPreset) -> AnimeCameraPreset {
    match p {
        AnimePoseCameraPreset::FrontFull => AnimeCameraPreset::FrontFull,
        AnimePoseCameraPreset::FaceFront => AnimeCameraPreset::FaceFront,
        AnimePoseCameraPreset::Face34 => AnimeCameraPreset::Face34,
        AnimePoseCameraPreset::FaceProfile => AnimeCameraPreset::FaceProfile,
        AnimePoseCameraPreset::LowAngle => AnimeCameraPreset::LowAngle,
        AnimePoseCameraPreset::HighAngle => AnimeCameraPreset::HighAngle,
        AnimePoseCameraPreset::WideAction => AnimeCameraPreset::WideAction,
    }
}

pub fn render_params_from_state(
    st: &AnimePoseState,
    base_distance: f64,
    target_y: f64,
    transparent_bg: bool,
    supersample_2x: bool,
) -> AnimePoseRenderParams {
    let mut morph_overrides = HashMap::new();
    for m in &st.body_morphs {
        if m.value.abs() > 1e-4 {
            morph_overrides.insert(m.id.clone(), m.value as f32);
        }
    }
    let body_shape = AnimeBodyShapeParams {
        bust_size: st.bust_size as f32,
        bust_gravity: st.bust_gravity as f32,
        bust_cleavage: st.bust_cleavage as f32,
        morph_overrides,
    };
    AnimePoseRenderParams {
        pose_id: st.pose_id.clone(),
        left_hand: to_creative_hand_pose(&st.left_hand),
        right_hand: to_creative_hand_pose(&st.right_hand),
        body_shape,
        yaw_deg: st.yaw_deg as f32,
        pitch_deg: st.pitch_deg as f32,
        zoom: st.zoom as f32,
        base_distance: base_distance as f32,
        target_y: target_y as f32,
        fov_deg: st.fov_deg as f32,
        render_mode: to_creative_render_mode(&st.render_mode),
        lighting_preset: to_creative_lighting_preset(&st.lighting_preset),
        sun_time_hours: st.sun_time_hours as f32,
        sun_azimuth_offset_deg: st.sun_azimuth_offset_deg as f32,
        light_azimuth_deg: st.light_azimuth_deg as f32,
        light_elevation_deg: st.light_elevation_deg as f32,
        follow_camera_light: st.follow_camera_light,
        ambient_strength: st.ambient_strength as f32,
        rim_strength: st.rim_strength as f32,
        cel_threshold: st.cel_threshold as f32,
        anime_correct_enabled: st.anime_correct_enabled,
        anime_correct_strength: st.anime_correct_strength as f32,
        show_outline: st.show_outline,
        outline_width: st.outline_width as f32,
        show_face_guides: st.show_face_guides,
        show_body_guides: st.show_body_guides,
        show_texture: st.show_texture,
        transparent_bg,
        supersample_2x,
    }
}

pub fn render_params_for_card(
    st: &AnimePoseState,
    card: &AnimePoseCardScene,
) -> AnimePoseRenderParams {
    let mut p = render_params_from_state(st, card.base_distance, card.target_y, false, false);
    p.pose_id = card.pose_id.clone();
    p.yaw_deg = card.yaw_deg as f32;
    p.pitch_deg = card.pitch_deg as f32;
    p.zoom = card.zoom as f32;
    p.fov_deg = card.fov_deg as f32;
    p
}
