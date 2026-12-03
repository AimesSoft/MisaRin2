//! Minecraft Bedrock 3D reference model host & offline bake controller.
//!
//! Loads the bundled Steve / Alex / Cube models, 42-entry `dfsteve_armor.animation.json`
//! (28 static poses + 14 loop animations), and `clouds.png` noise texture, and renders
//! real-time Z-Buffer previews plus offline Normal / Cinematic / Cycles baked PNGs.

use std::path::Path;
use std::sync::Arc;

use misa_rin_creative::{
    build_bedrock_model_mesh, BakeRenderOptions, BakeRendererPreset, BakeResolutionPreset,
    BedrockAnimationLibrary, BedrockGeometryModel, BedrockModelMesh, BedrockRenderer,
    CloudNoiseTexture, RealtimeRenderOptions, RenderViewMode, Rgba8, TextureView,
};
use misa_rin_protocol::misarin::{
    BakePreset, BakeResolution, BedrockAnimationInfo, BedrockBakeState, BedrockModelKind,
    BedrockViewMode,
};

#[derive(Clone)]
pub struct BedrockHost {
    steve: Option<Arc<BedrockModelMesh>>,
    alex: Option<Arc<BedrockModelMesh>>,
    cube: Option<Arc<BedrockModelMesh>>,
    custom: Option<(String, Arc<BedrockModelMesh>)>,
    animations: Arc<BedrockAnimationLibrary>,
    cloud_noise: Option<Arc<CloudNoiseTexture>>,
    animation_infos: Arc<Vec<BedrockAnimationInfo>>,
}

impl BedrockHost {
    pub fn load(assets_dir: &Path) -> Self {
        #[cfg(not(target_family = "wasm"))]
        let (steve, alex, cube, animations, cloud_noise) = {
            let models_dir = assets_dir.join("bedrock_models");
            let load_model = |file: &str| -> Option<Arc<BedrockModelMesh>> {
                let path = models_dir.join(file);
                let geo = BedrockGeometryModel::from_file(&path, None).ok()?;
                Some(Arc::new(build_bedrock_model_mesh(geo)))
            };

            let steve = load_model("armor_steve.json");
            let alex = load_model("armor_alex.json");
            let cube = load_model("cube.json");

            let anim_path = models_dir.join("dfsteve_armor.animation.json");
            let animations = BedrockAnimationLibrary::from_file(&anim_path).unwrap_or_else(|_| {
                BedrockAnimationLibrary {
                    animations: std::collections::HashMap::new(),
                }
            });

            let cloud_path = assets_dir.join("clouds.png");
            let cloud_noise = CloudNoiseTexture::from_png_file(&cloud_path).ok().map(Arc::new);
            (steve, alex, cube, animations, cloud_noise)
        };

        #[cfg(target_family = "wasm")]
        let (steve, alex, cube, animations, cloud_noise) = {
            let _ = assets_dir;
            let load_model = |json: &str| -> Option<Arc<BedrockModelMesh>> {
                let geo = BedrockGeometryModel::from_json_str(json, None).ok()?;
                Some(Arc::new(build_bedrock_model_mesh(geo)))
            };

            let steve = load_model(include_str!("../../../assets/bedrock_models/armor_steve.json"));
            let alex = load_model(include_str!("../../../assets/bedrock_models/armor_alex.json"));
            let cube = load_model(include_str!("../../../assets/bedrock_models/cube.json"));

            let animations = BedrockAnimationLibrary::from_json_str(include_str!(
                "../../../assets/bedrock_models/dfsteve_armor.animation.json"
            ))
            .unwrap_or_else(|_| BedrockAnimationLibrary {
                animations: std::collections::HashMap::new(),
            });

            let cloud_noise = misa_rin_formats::export::decode_bitmap_image(include_bytes!(
                "../../../assets/clouds.png"
            ))
            .ok()
            .and_then(|img| CloudNoiseTexture::from_rgba(&img.rgba, img.width, img.height).ok())
            .map(Arc::new);
            (steve, alex, cube, animations, cloud_noise)
        };

        let mut animation_infos = Vec::with_capacity(animations.animations.len());
        for name in animations.static_pose_names() {
            if let Some(anim) = animations.animations.get(name) {
                animation_infos.push(BedrockAnimationInfo {
                    name: anim.name.clone(),
                    is_dynamic: false,
                    length_sec: anim.length_seconds,
                });
            }
        }
        for name in animations.dynamic_animation_names() {
            if let Some(anim) = animations.animations.get(name) {
                animation_infos.push(BedrockAnimationInfo {
                    name: anim.name.clone(),
                    is_dynamic: true,
                    length_sec: anim.length_seconds,
                });
            }
        }

        Self {
            steve,
            alex,
            cube,
            custom: None,
            animations: Arc::new(animations),
            cloud_noise,
            animation_infos: Arc::new(animation_infos),
        }
    }

    pub fn loaded_builtin_model_count(&self) -> usize {
        usize::from(self.steve.is_some())
            + usize::from(self.alex.is_some())
            + usize::from(self.cube.is_some())
    }

    pub fn animation_infos(&self) -> &[BedrockAnimationInfo] {
        self.animation_infos.as_slice()
    }

    pub fn default_animation_name(&self) -> String {
        self.animation_infos
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_default()
    }

    pub fn import_custom_model(&mut self, path: &Path) -> Result<String, String> {
        let geo = BedrockGeometryModel::from_file(path, None).map_err(|e| e.to_string())?;
        let name = geo.identifier.clone();
        let mesh = Arc::new(build_bedrock_model_mesh(geo));
        self.custom = Some((name.clone(), mesh));
        Ok(name)
    }

    pub fn import_custom_model_json(&mut self, json_text: &str) -> Result<String, String> {
        let geo =
            BedrockGeometryModel::from_json_str(json_text, None).map_err(|e| e.to_string())?;
        let name = geo.identifier.clone();
        let mesh = Arc::new(build_bedrock_model_mesh(geo));
        self.custom = Some((name.clone(), mesh));
        Ok(name)
    }

    pub fn model_display_name(&self, kind: BedrockModelKind) -> String {
        match kind {
            BedrockModelKind::Steve => "Steve".to_string(),
            BedrockModelKind::Alex => "Alex".to_string(),
            BedrockModelKind::Cube => "Cube".to_string(),
            BedrockModelKind::Custom => self
                .custom
                .as_ref()
                .map(|(n, _)| n.clone())
                .unwrap_or_else(|| "Custom".to_string()),
        }
    }

    pub fn has_model(&self, kind: BedrockModelKind) -> bool {
        self.resolve_model(kind).is_some()
    }

    fn resolve_model(&self, kind: BedrockModelKind) -> Option<&BedrockModelMesh> {
        match kind {
            BedrockModelKind::Steve => self.steve.as_deref(),
            BedrockModelKind::Alex => self.alex.as_deref(),
            BedrockModelKind::Cube => self.cube.as_deref(),
            BedrockModelKind::Custom => self
                .custom
                .as_ref()
                .map(|(_, m)| m.as_ref())
                .or(self.steve.as_deref()),
        }
    }

    pub fn render_realtime_png(
        &self,
        kind: BedrockModelKind,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        preview_size: u32,
    ) -> Result<Vec<u8>, String> {
        let model = self
            .resolve_model(kind)
            .ok_or_else(|| "Bedrock 3D 模型未加载".to_string())?;
        let texture = if canvas_w > 0 && canvas_h > 0 && canvas_rgba.len() == (canvas_w as usize) * (canvas_h as usize) * 4 {
            Some(TextureView::new(canvas_rgba, canvas_w, canvas_h).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let anim = self
            .animations
            .animations
            .get(animation_name)
            .map(|a| (a, anim_time_sec));

        let opts = RealtimeRenderOptions {
            width: preview_size.clamp(64, 1024),
            height: preview_size.clamp(64, 1024),
            yaw: yaw_deg.to_radians(),
            pitch: pitch_deg.to_radians(),
            zoom: zoom.clamp(0.35, 6.0),
            view_mode: match view_mode {
                BedrockViewMode::Single => RenderViewMode::Single,
                BedrockViewMode::Quad => RenderViewMode::Quad,
                BedrockViewMode::SixView => RenderViewMode::SixView,
            },
            background: Rgba8([24, 24, 24, 255]),
            ..RealtimeRenderOptions::default()
        };

        let frame = BedrockRenderer::render_realtime(model, texture, anim, &opts)
            .map_err(|e| e.to_string())?;
        frame.encode_png().map_err(|e| e.to_string())
    }

    pub fn render_bake_png(
        &self,
        kind: BedrockModelKind,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        bake: &BedrockBakeState,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        preview_max_side: Option<u32>,
    ) -> Result<Vec<u8>, String> {
        let model = self
            .resolve_model(kind)
            .ok_or_else(|| "Bedrock 3D 模型未加载".to_string())?;
        let texture = if canvas_w > 0 && canvas_h > 0 && canvas_rgba.len() == (canvas_w as usize) * (canvas_h as usize) * 4 {
            Some(TextureView::new(canvas_rgba, canvas_w, canvas_h).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let anim = self
            .animations
            .animations
            .get(animation_name)
            .map(|a| (a, anim_time_sec));

        let base_resolution = match bake.resolution {
            BakeResolution::Hd => BakeResolutionPreset::Hd,
            BakeResolution::FullHd => BakeResolutionPreset::FullHd,
            BakeResolution::Qhd => BakeResolutionPreset::Qhd,
            BakeResolution::Uhd4k => BakeResolutionPreset::Uhd4k,
            BakeResolution::Custom => BakeResolutionPreset::Custom {
                width: bake.custom_width.clamp(64, 8192) as u32,
                height: bake.custom_height.clamp(64, 8192) as u32,
            },
        };

        let resolution = if let Some(max_side) = preview_max_side {
            let (bw, bh) = base_resolution.dimensions().unwrap_or((1280, 720));
            let longest = bw.max(bh).max(1);
            if longest > max_side {
                let scale = max_side as f64 / longest as f64;
                BakeResolutionPreset::Custom {
                    width: ((bw as f64 * scale).round() as u32).max(64),
                    height: ((bh as f64 * scale).round() as u32).max(64),
                }
            } else {
                base_resolution
            }
        } else {
            base_resolution
        };

        let opts = BakeRenderOptions {
            resolution,
            preset: match bake.preset {
                BakePreset::Normal => BakeRendererPreset::Normal,
                BakePreset::Cinematic => BakeRendererPreset::Cinematic,
                BakePreset::Cycles => BakeRendererPreset::Cycles,
            },
            yaw: yaw_deg.to_radians(),
            pitch: pitch_deg.to_radians(),
            zoom: zoom.clamp(0.35, 6.0),
            time_hours: bake.time_hours.rem_euclid(24.0),
            brightness: bake.brightness.clamp(0.5, 2.0),
            contrast: bake.contrast.clamp(0.0, 2.0),
            show_sky: bake.show_sky && !bake.transparent_bg,
            show_ground: bake.show_ground,
            transparent_background: bake.transparent_bg,
            is_dark_theme: true,
            seed: 1337,
        };

        let clouds = if bake.show_clouds {
            self.cloud_noise.as_deref()
        } else {
            None
        };

        let frame = BedrockRenderer::bake_render(model, texture, anim, clouds, &opts)
            .map_err(|e| e.to_string())?;
        frame.encode_png().map_err(|e| e.to_string())
    }
}
