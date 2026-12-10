//! 二次元人偶与打光参考插件（`anime-pose-3d`）宿主状态、资产加载与渲染桥接。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use misa_rin_creative::{
    find_builtin_pose, render_anime_pose_rgba, AnimeCameraPreset, AnimeLightingPreset,
    AnimePoseAsset, AnimePoseRenderParams, AnimeRenderMode, BUILTIN_ANIME_POSES,
};
use misa_rin_protocol::misarin::{
    AnimePoseBakeResolution, AnimePoseCameraPreset, AnimePoseLightingPreset, AnimePosePresetInfo,
    AnimePoseRenderMode, AnimePoseState,
};

pub const ANIME_POSE_PLUGIN_ID: &str = "anime-pose-3d";
pub const ANIME_POSE_STUDIO_VIEWPORT_ID: &str = "anime_pose:studio";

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
            let glb = glb_candidates
                .iter()
                .find_map(|k| vfs.get(*k).cloned());
            if glb.is_some() {
                let meta = meta_candidates
                    .iter()
                    .find_map(|k| vfs.get(*k).cloned());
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
    let h_clamped = hours.clamp(5.0, 20.0);
    let hh = h_clamped.floor() as u32;
    let mm = (((h_clamped - hh as f64) * 60.0).round() as u32).min(59);
    let period = if h_clamped < 7.5 {
        "晨曦"
    } else if h_clamped < 11.5 {
        "上午"
    } else if h_clamped < 14.5 {
        "正午"
    } else if h_clamped < 16.8 {
        "午后"
    } else if h_clamped < 19.0 {
        "日落"
    } else {
        "暮光"
    };
    format!("{hh:02}:{mm:02} · {period}")
}

pub fn builtin_pose_infos() -> Vec<AnimePosePresetInfo> {
    BUILTIN_ANIME_POSES
        .iter()
        .map(|p| AnimePosePresetInfo {
            id: p.id.to_string(),
            label: p.label_zh.to_string(),
        })
        .collect()
}

pub fn default_anime_pose_state() -> AnimePoseState {
    let (yaw, pitch, _dist, _ty, fov) = AnimeCameraPreset::FrontFull.default_camera();
    let sun_h = 10.5;
    AnimePoseState {
        model_loaded: false,
        active_card_id: String::new(),
        pose_id: "stand_natural".to_string(),
        pose_label: find_builtin_pose("stand_natural").label_zh.to_string(),
        poses: builtin_pose_infos(),
        camera_preset: AnimePoseCameraPreset::FrontFull,
        yaw_deg: yaw as f64,
        pitch_deg: pitch as f64,
        zoom: 1.0,
        fov_deg: fov as f64,
        render_mode: AnimePoseRenderMode::Cel,
        lighting_preset: AnimePoseLightingPreset::Sun,
        sun_time_hours: sun_h,
        sun_time_label: format_sun_time_label(sun_h),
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
    AnimePoseRenderParams {
        pose_id: st.pose_id.clone(),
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
