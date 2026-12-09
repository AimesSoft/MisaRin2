//! Minecraft Bedrock 3D reference model host & offline bake controller.
//!
//! Loads the Steve / Alex / Cube models, 42-entry `dfsteve_armor.animation.json`
//! (28 static poses + 14 loop animations), and `clouds.png` noise texture from the
//! installed `minecraft-bedrock-3d` plugin assets directory, and renders zero-copy
//! Straight RGBA8 frames plus offline Normal / Cinematic / Cycles baked PNGs.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bern::resources::Resources;
use misa_rin_creative::{
    build_bedrock_model_mesh, render_path_traced_bake, BakeRenderOptions, BakeRendererPreset,
    BakeResolutionPreset, BedrockAnimationLibrary, BedrockGeometryModel, BedrockModelMesh,
    BedrockRenderer, CloudNoiseTexture, GroundMaterialKind, PathTraceOptions,
    ProgressiveBakeSession, RealtimeRenderOptions, RenderViewMode, Rgba8, SkyEnvironmentKind,
    TextureView,
};
use misa_rin_formats::export::{decode_bitmap_image, encode_png_rgba};
use misa_rin_protocol::misarin::{
    BakeAtmosphere, BakeGroundMaterial, BakePreset, BakeQuality, BakeResolution,
    BedrockAnimationInfo, BedrockBakeState, BedrockModelKind, BedrockViewMode,
};
use serde_json::Value;

const PLUGIN_BEDROCK_ASSETS_REL: &str = "plugins/minecraft-bedrock-3d/assets";

/// MisaRin1 内置 42 组姿势/动画中文显示名与排序表（28 静态姿势 + 14 动态动画）。
/// 对齐原版 `lib/app/widgets/painting_board_reference_model.dart` (`_kReferenceModelActionSeeds`)。
const BUILTIN_ACTION_DISPLAY_NAMES: &[(&str, &str, u32)] = &[
    // 28 组静态姿势 (order 0..=27)
    ("animation.dfsteve_armor.default_pose", "站立", 0),
    ("animation.dfsteve_armor.kawaii", "坐", 1),
    ("animation.dfsteve_armor.solemn_pose", "肃立", 2),
    ("animation.dfsteve_armor.brandish_pose", "挥舞", 3),
    ("animation.dfsteve_armor.honor_pose", "荣耀", 4),
    ("animation.dfsteve_armor.entertain_pose", "拥抱", 5),
    ("animation.dfsteve_armor.salute_pose", "欢迎", 6),
    ("animation.dfsteve_armor.zombie_pose", "僵尸", 7),
    ("animation.dfsteve_armor.cancan_a_pose", "康康舞a", 8),
    ("animation.dfsteve_armor.cancan_b_pose", "康康舞b", 9),
    ("animation.dfsteve_armor.hero_pose", "英雄", 10),
    ("animation.dfsteve_armor.athena_pose", "雅典娜", 11),
    ("animation.dfsteve_armor.wiggle", "立正", 12),
    ("animation.dfsteve_armor.riposte_pose", "耍酷", 13),
    ("animation.dfsteve_armor.qitao_pose", "卖萌", 14),
    ("animation.dfsteve_armor.hello_pose", "打招呼", 15),
    ("animation.dfsteve_armor.jojo_pose", "JOJO立", 16),
    ("animation.dfsteve_armor.dontstop_pose", "不要停下来", 17),
    ("animation.dfsteve_armor.bata_pose", "异议！！", 18),
    ("animation.dfsteve_armor.sneak_pose", "潜行", 19),
    ("animation.dfsteve_armor.sleep_pose", "睡觉", 20),
    ("animation.dfsteve_armor.sleep2_pose", "侧躺", 21),
    ("animation.dfsteve_armor.houbunjump_pose", "芳文跳", 22),
    ("animation.dfsteve_armor.yee_pose", "四脚着地", 23),
    ("animation.dfsteve_armor.run_pose", "奔跑", 24),
    ("animation.dfsteve_armor.saber_pose", "拔剑", 25),
    ("animation.dfsteve_armor.dame", "拦截", 26),
    ("animation.dfsteve_armor.down", "后仰撑地", 27),
    // 14 组动态动画 (order 100..=113)
    ("animation.dfsteve_armor.move", "奔跑", 100),
    ("animation.dfsteve_armor.stop", "立正", 101),
    ("animation.armor.swim", "游泳", 102),
    ("animation.armor.shoot", "射击", 103),
    ("animation.dfsteve_armor.anime_sneak", "潜行", 104),
    ("animation.dfsteve_armor.anime_eat", "吃东西", 105),
    ("animation.dfsteve_armor.anime_omedetou", "鼓掌", 106),
    ("animation.dfsteve_armor.anime_agree", "点头", 107),
    ("animation.dfsteve_armor.anime_disagree", "摇头", 108),
    ("animation.dfsteve_armor.anime_loop", "大风车", 109),
    ("animation.dfsteve_armor.anime_hunbunjump", "芳文跳", 110),
    ("animation.dfsteve_armor.anime_nani", "上下转", 111),
    ("animation.dfsteve_armor.anime_nani2", "左右转", 112),
    ("animation.dfsteve_armor.anime_head", "分头行动", 113),
];

/// 解析动作友好显示名与排序权重：
/// - 命中内置 42 组映射表直接返回对应的 MisaRin1 中文短名与排序号；
/// - 未命中的外部自定义动画自动剥离 `animation.<namespace>.`（或 `animation.`）前缀并美化下划线。
pub fn resolve_bedrock_animation_display_name(raw_id: &str) -> (String, u32) {
    let trimmed = raw_id.trim();
    for &(id, label, order) in BUILTIN_ACTION_DISPLAY_NAMES {
        if trimmed == id {
            return (label.to_string(), order);
        }
    }
    let stripped = if let Some(rest) = trimmed.strip_prefix("animation.") {
        if let Some((_, after_ns)) = rest.split_once('.') {
            after_ns
        } else {
            rest
        }
    } else {
        trimmed
    };
    let beautified: String = stripped
        .split(['_', '.', '-'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let label = if beautified.is_empty() {
        trimmed.to_string()
    } else {
        beautified
    };
    (label, u32::MAX)
}

/// 根据 `BedrockBakeState` 分辨率配置与可选预览最大边长，计算实际渲染像素尺寸。
pub fn resolve_bake_dimensions(bake: &BedrockBakeState, preview_max_side: Option<u32>) -> (u32, u32) {
    let (base_w, base_h) = match bake.resolution {
        BakeResolution::Hd => (1280u32, 720u32),
        BakeResolution::FullHd => (1920u32, 1080u32),
        BakeResolution::Qhd => (2560u32, 1440u32),
        BakeResolution::Uhd4k => (3840u32, 2160u32),
        BakeResolution::Custom => (
            bake.custom_width.clamp(64, 8192) as u32,
            bake.custom_height.clamp(64, 8192) as u32,
        ),
    };
    if let Some(max_side) = preview_max_side {
        let max_side = max_side.clamp(64, 8192);
        let longest = base_w.max(base_h).max(1);
        if longest > max_side {
            let scale = max_side as f64 / longest as f64;
            return (
                ((base_w as f64 * scale).round() as u32).max(64),
                ((base_h as f64 * scale).round() as u32).max(64),
            );
        }
    }
    (base_w, base_h)
}

/// 返回默认「晨曦水镜 (`DawnWater`)」路径追踪烘焙状态，供 `CoreState::new` 与测试复用。
pub fn default_bedrock_bake_state() -> BedrockBakeState {
    BedrockBakeState {
        preset: BakePreset::Cycles,
        time_hours: 6.6,
        animate_time: false,
        show_clouds: true,
        show_sky: true,
        show_ground: true,
        transparent_bg: false,
        brightness: 1.0,
        contrast: 1.05,
        resolution: BakeResolution::FullHd,
        custom_width: 1920,
        custom_height: 1080,
        last_baked_url: crate::mem_images::blank_placeholder(),
        last_export_path: None,
        card_id: String::new(),
        viewport_id: "bedrock:bake".to_string(),
        viewport_revision: 0,
        view_mode: BedrockViewMode::Single,
        atmosphere: BakeAtmosphere::DawnWater,
        ground_material: BakeGroundMaterial::WaterMirror,
        quality: BakeQuality::Standard,
        sun_azimuth_deg: 38.0,
        cloud_coverage: 0.45,
        atmosphere_density: 0.45,
        surface_roughness: 0.40,
        surface_clearcoat: 0.25,
        surface_metallic: 0.0,
        edge_bevel: 0.65,
        bloom_strength: 0.35,
        fov_deg: 38.0,
        dof_aperture: 0.12,
        current_samples: 0,
        target_samples: 48,
        progressive_done: false,
    }
}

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
        Self::load_with_plugin_dir(assets_dir, None)
    }

    pub fn load_with_plugin_dir(assets_dir: &Path, plugin_assets_dir: Option<&Path>) -> Self {
        Self::load_with_plugin_assets(assets_dir, plugin_assets_dir, None)
    }

    pub fn load_with_plugin_assets(
        assets_dir: &Path,
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) -> Self {
        let plugin_dirs = discover_plugin_asset_dirs(assets_dir, plugin_assets_dir);
        let resources = Resources::host();

        let load_model = |file: &str| -> Option<Arc<BedrockModelMesh>> {
            let json_text = read_bedrock_text_asset(
                &plugin_dirs,
                plugin_assets_vfs,
                &resources,
                assets_dir,
                &[
                    format!("models/{file}"),
                    format!("bedrock_models/{file}"),
                ],
                &[
                    format!("{PLUGIN_BEDROCK_ASSETS_REL}/models/{file}"),
                    format!("assets/bedrock_models/{file}"),
                ],
                &format!("bedrock_models/{file}"),
            );
            let parsed = json_text
                .as_deref()
                .and_then(|txt| BedrockGeometryModel::from_json_str(txt, None).ok())?;
            Some(Arc::new(build_bedrock_model_mesh(parsed)))
        };

        let steve = load_model("armor_steve.json");
        let alex = load_model("armor_alex.json");
        let cube = load_model("cube.json");

        let anim_text = read_bedrock_text_asset(
            &plugin_dirs,
            plugin_assets_vfs,
            &resources,
            assets_dir,
            &[
                "animations/dfsteve_armor.animation.json".to_string(),
                "bedrock_models/dfsteve_armor.animation.json".to_string(),
            ],
            &[
                format!("{PLUGIN_BEDROCK_ASSETS_REL}/animations/dfsteve_armor.animation.json"),
                "assets/bedrock_models/dfsteve_armor.animation.json".to_string(),
            ],
            "bedrock_models/dfsteve_armor.animation.json",
        );
        let animations = anim_text
            .as_deref()
            .and_then(|txt| BedrockAnimationLibrary::from_json_str(txt).ok())
            .unwrap_or_else(|| BedrockAnimationLibrary {
                animations: HashMap::new(),
            });

        let cloud_bytes = read_bedrock_binary_asset(
            &plugin_dirs,
            plugin_assets_vfs,
            &resources,
            assets_dir,
            &["clouds.png".to_string()],
            &[
                format!("{PLUGIN_BEDROCK_ASSETS_REL}/clouds.png"),
                "assets/clouds.png".to_string(),
            ],
            "clouds.png",
        );
        let cloud_noise = cloud_bytes
            .as_deref()
            .and_then(decode_cloud_noise_bytes)
            .map(Arc::new);

        let mut entries: Vec<(bool, u32, BedrockAnimationInfo)> =
            Vec::with_capacity(animations.animations.len());
        for name in animations.static_pose_names() {
            if let Some(anim) = animations.animations.get(name) {
                let (display_name, order) = resolve_bedrock_animation_display_name(&anim.name);
                entries.push((
                    false,
                    order,
                    BedrockAnimationInfo {
                        name: anim.name.clone(),
                        display_name,
                        is_dynamic: false,
                        length_sec: anim.length_seconds,
                    },
                ));
            }
        }
        for name in animations.dynamic_animation_names() {
            if let Some(anim) = animations.animations.get(name) {
                let (display_name, order) = resolve_bedrock_animation_display_name(&anim.name);
                entries.push((
                    true,
                    order,
                    BedrockAnimationInfo {
                        name: anim.name.clone(),
                        display_name,
                        is_dynamic: true,
                        length_sec: anim.length_seconds,
                    },
                ));
            }
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.name.cmp(&b.2.name)));
        let animation_infos: Vec<BedrockAnimationInfo> =
            entries.into_iter().map(|(_, _, info)| info).collect();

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

    /// 默认无动作（标准默认姿态），不默认选中 `athena_pose`。
    pub fn default_animation_name(&self) -> String {
        String::new()
    }

    /// 导入外部 `.json` 模型文件：支持标准 `minecraft:geometry` 与 `minecraft:client_entity`
    /// （自动向上遍历最多 6 层目录查找 `models/entity/` 并匹配目标 `geometryId`）。
    pub fn import_custom_model(&mut self, path: &Path) -> Result<String, String> {
        let json_text =
            fs::read_to_string(path).map_err(|e| format!("读取模型文件失败: {e}"))?;
        self.import_custom_model_json_with_path(&json_text, Some(path))
    }

    pub fn import_custom_model_json(&mut self, json_text: &str) -> Result<String, String> {
        self.import_custom_model_json_with_path(json_text, None)
    }

    pub fn parse_custom_model_json_with_path(
        &self,
        json_text: &str,
        source_path: Option<&Path>,
    ) -> Result<(String, Arc<BedrockModelMesh>), String> {
        if let Ok(geo) = BedrockGeometryModel::from_json_str(json_text, None) {
            let name = geo.identifier.clone();
            let mesh = Arc::new(build_bedrock_model_mesh(geo));
            return Ok((name, mesh));
        }

        let root: Value = serde_json::from_str(json_text)
            .map_err(|e| format!("JSON 解析失败: {e}"))?;
        let Some(geometry_id) = extract_client_entity_geometry_id(&root) else {
            return Err("不是有效的 Bedrock 几何或 client_entity JSON 文件".to_string());
        };
        let Some(src_path) = source_path.filter(|p| !p.as_os_str().is_empty()) else {
            return Err(format!(
                "Client entity JSON（{geometry_id}）需要文件路径才能向上解析 models/entity/ 下的几何文件"
            ));
        };

        let geo = resolve_client_entity_geometry(src_path, &geometry_id)?;
        let name = geo.identifier.clone();
        let mesh = Arc::new(build_bedrock_model_mesh(geo));
        Ok((name, mesh))
    }

    pub fn import_custom_model_json_with_path(
        &mut self,
        json_text: &str,
        source_path: Option<&Path>,
    ) -> Result<String, String> {
        let (name, mesh) = self.parse_custom_model_json_with_path(json_text, source_path)?;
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

    fn resolve_animation(
        &self,
        animation_name: &str,
        anim_time_sec: f64,
    ) -> Option<(&misa_rin_creative::BedrockAnimation, f64)> {
        let trimmed = animation_name.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            return None;
        }
        self.animations
            .animations
            .get(trimmed)
            .map(|a| (a, anim_time_sec))
    }

    /// 零拷贝实时预览渲染，直接返回直通 RGBA8 `(width, height, pixels)`，供原生 3D 视口呈现。
    #[allow(clippy::too_many_arguments)]
    pub fn render_preview_rgba(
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
        width: u32,
        height: u32,
    ) -> Option<(u32, u32, Vec<u8>)> {
        self.render_preview_rgba_result(
            kind,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            canvas_rgba,
            canvas_w,
            canvas_h,
            width,
            height,
        )
        .ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_preview_rgba_result(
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
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_preview_rgba_with_mesh(
            kind,
            None,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            canvas_rgba,
            canvas_w,
            canvas_h,
            width,
            height,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_preview_rgba_with_mesh(
        &self,
        kind: BedrockModelKind,
        custom_mesh: Option<&BedrockModelMesh>,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        width: u32,
        height: u32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let model = if kind == BedrockModelKind::Custom {
            custom_mesh.or_else(|| self.resolve_model(kind))
        } else {
            self.resolve_model(kind)
        }
        .ok_or_else(|| "Bedrock 3D 模型未加载".to_string())?;
        let texture = if canvas_w > 0
            && canvas_h > 0
            && canvas_rgba.len() == (canvas_w as usize) * (canvas_h as usize) * 4
        {
            Some(TextureView::new(canvas_rgba, canvas_w, canvas_h).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let anim = self.resolve_animation(animation_name, anim_time_sec);

        let opts = RealtimeRenderOptions {
            width: width.clamp(64, 4096),
            height: height.clamp(64, 4096),
            yaw: yaw_deg.to_radians(),
            pitch: pitch_deg.to_radians(),
            zoom: zoom.clamp(0.35, 6.0),
            view_mode: map_view_mode(view_mode),
            background: Rgba8([24, 24, 24, 255]),
            ..RealtimeRenderOptions::default()
        };

        BedrockRenderer::render_realtime_rgba(model, texture, anim, &opts)
            .map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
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
        let side = preview_size.clamp(64, 1024);
        let (w, h, rgba) = self.render_preview_rgba_result(
            kind,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            canvas_rgba,
            canvas_w,
            canvas_h,
            side,
            side,
        )?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    /// 零拷贝烘焙渲染，直接返回直通 RGBA8 `(width, height, pixels)`，供原生 3D 视口与「烘焙插入画布图层」复用。
    #[allow(clippy::too_many_arguments)]
    pub fn render_bake_rgba(
        &self,
        kind: BedrockModelKind,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        bake: &BedrockBakeState,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        preview_max_side: Option<u32>,
    ) -> Option<(u32, u32, Vec<u8>)> {
        self.render_bake_rgba_result(
            kind,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            bake,
            canvas_rgba,
            canvas_w,
            canvas_h,
            preview_max_side,
        )
        .ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_bake_rgba_result(
        &self,
        kind: BedrockModelKind,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        bake: &BedrockBakeState,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        preview_max_side: Option<u32>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        self.render_bake_rgba_with_mesh(
            kind,
            None,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            bake,
            canvas_rgba,
            canvas_w,
            canvas_h,
            preview_max_side,
        )
    }

    /// 从 `BedrockBakeState` 构建纯 Rust 物理路径追踪引擎 `PathTraceOptions`。
    #[allow(clippy::too_many_arguments)]
    pub fn build_path_trace_options(
        &self,
        bake: &BedrockBakeState,
        width: u32,
        height: u32,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        samples: u32,
        denoise: bool,
    ) -> PathTraceOptions {
        let mut ground_material = match bake.ground_material {
            BakeGroundMaterial::WaterMirror => GroundMaterialKind::WaterMirror,
            BakeGroundMaterial::WetReflective => GroundMaterialKind::WetReflective,
            BakeGroundMaterial::StudioFloor => GroundMaterialKind::StudioFloor,
            BakeGroundMaterial::MatteGround => GroundMaterialKind::MatteGround,
            BakeGroundMaterial::TransparentShadow => GroundMaterialKind::TransparentShadowCatcher,
        };
        if bake.transparent_bg && bake.show_ground {
            ground_material = GroundMaterialKind::TransparentShadowCatcher;
        }

        let sky_mode = if bake.atmosphere == BakeAtmosphere::StudioFigure && !bake.show_sky {
            SkyEnvironmentKind::StudioSoftbox
        } else if bake.show_sky {
            SkyEnvironmentKind::PhysicalSky
        } else {
            SkyEnvironmentKind::StudioSoftbox
        };

        let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };

        PathTraceOptions {
            width: width.clamp(64, 8192),
            height: height.clamp(64, 8192),
            view_mode: map_view_mode(view_mode),
            yaw: finite_or(yaw_deg, 0.0).to_radians(),
            pitch: finite_or(pitch_deg, 0.0).to_radians(),
            zoom: finite_or(zoom, 1.0).clamp(0.35, 6.0),
            fov_deg: finite_or(bake.fov_deg, 38.0).clamp(18.0, 75.0),
            dof_aperture: finite_or(bake.dof_aperture, 0.12).clamp(0.0, 1.0),
            sky_mode,
            time_hours: finite_or(bake.time_hours, 6.6).rem_euclid(24.0),
            sun_azimuth_deg: finite_or(bake.sun_azimuth_deg, 38.0).clamp(-180.0, 180.0),
            show_clouds: bake.show_clouds,
            cloud_coverage: finite_or(bake.cloud_coverage, 0.45).clamp(0.0, 1.0),
            atmosphere_density: finite_or(bake.atmosphere_density, 0.45).clamp(0.0, 1.0),
            ground_material,
            show_ground: bake.show_ground,
            transparent_background: bake.transparent_bg,
            surface_roughness: finite_or(bake.surface_roughness, 0.40).clamp(0.05, 1.0),
            surface_clearcoat: finite_or(bake.surface_clearcoat, 0.25).clamp(0.0, 1.0),
            surface_metallic: finite_or(bake.surface_metallic, 0.0).clamp(0.0, 1.0),
            edge_bevel: finite_or(bake.edge_bevel, 0.65).clamp(0.0, 1.0),
            bloom_strength: finite_or(bake.bloom_strength, 0.35).clamp(0.0, 1.0),
            brightness: finite_or(bake.brightness, 1.0).clamp(0.5, 2.0),
            contrast: finite_or(bake.contrast, 1.05).clamp(0.0, 2.0),
            samples: samples.clamp(1, 2048),
            max_bounces: 3,
            denoise,
            seed: 1337,
        }
    }

    /// 创建可中断的渐进式路径追踪会话，供渐进预览 Worker 与离线导出复用。
    #[allow(clippy::too_many_arguments)]
    pub fn create_progressive_bake_session(
        &self,
        kind: BedrockModelKind,
        custom_mesh: Option<&BedrockModelMesh>,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        bake: &BedrockBakeState,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        target_w: u32,
        target_h: u32,
        denoise: bool,
    ) -> Result<ProgressiveBakeSession, String> {
        let model = if kind == BedrockModelKind::Custom {
            custom_mesh.or_else(|| self.resolve_model(kind))
        } else {
            self.resolve_model(kind)
        }
        .ok_or_else(|| "Bedrock 3D 模型未加载".to_string())?;
        let texture = if canvas_w > 0
            && canvas_h > 0
            && canvas_rgba.len() == (canvas_w as usize) * (canvas_h as usize) * 4
        {
            Some(TextureView::new(canvas_rgba, canvas_w, canvas_h).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let anim = self.resolve_animation(animation_name, anim_time_sec);
        let clouds = if bake.show_clouds {
            self.cloud_noise.as_deref()
        } else {
            None
        };
        let opts = self.build_path_trace_options(
            bake,
            target_w,
            target_h,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            1,
            denoise,
        );
        ProgressiveBakeSession::new(model, texture, anim, clouds, &opts).map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_bake_rgba_with_mesh(
        &self,
        kind: BedrockModelKind,
        custom_mesh: Option<&BedrockModelMesh>,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        bake: &BedrockBakeState,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        preview_max_side: Option<u32>,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let model = if kind == BedrockModelKind::Custom {
            custom_mesh.or_else(|| self.resolve_model(kind))
        } else {
            self.resolve_model(kind)
        }
        .ok_or_else(|| "Bedrock 3D 模型未加载".to_string())?;
        let texture = if canvas_w > 0
            && canvas_h > 0
            && canvas_rgba.len() == (canvas_w as usize) * (canvas_h as usize) * 4
        {
            Some(TextureView::new(canvas_rgba, canvas_w, canvas_h).map_err(|e| e.to_string())?)
        } else {
            None
        };
        let anim = self.resolve_animation(animation_name, anim_time_sec);
        let clouds = if bake.show_clouds {
            self.cloud_noise.as_deref()
        } else {
            None
        };

        let (target_w, target_h) = resolve_bake_dimensions(bake, preview_max_side);

        if bake.preset == BakePreset::Cycles {
            let samples = if preview_max_side.is_some() {
                32
            } else {
                match bake.quality {
                    BakeQuality::Fast => 32,
                    BakeQuality::Standard => 64,
                    BakeQuality::Cinema => 128,
                    BakeQuality::Ultra => 256,
                }
            };
            let pt_opts = self.build_path_trace_options(
                bake,
                target_w,
                target_h,
                yaw_deg,
                pitch_deg,
                zoom,
                view_mode,
                samples,
                true,
            );
            return render_path_traced_bake(model, texture, anim, clouds, &pt_opts)
                .map_err(|e| e.to_string());
        }

        let resolution = BakeResolutionPreset::Custom {
            width: target_w,
            height: target_h,
        };

        let brightness = if bake.brightness.is_finite() {
            bake.brightness.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let contrast = if bake.contrast.is_finite() {
            bake.contrast.clamp(0.0, 2.0)
        } else {
            1.0
        };
        let time_hours = if bake.time_hours.is_finite() {
            bake.time_hours.rem_euclid(24.0)
        } else {
            12.0
        };

        let opts = BakeRenderOptions {
            resolution,
            preset: match bake.preset {
                BakePreset::Normal => BakeRendererPreset::Normal,
                BakePreset::Cinematic => BakeRendererPreset::Cinematic,
                BakePreset::Cycles => BakeRendererPreset::Cycles,
            },
            view_mode: map_view_mode(view_mode),
            yaw: yaw_deg.to_radians(),
            pitch: pitch_deg.to_radians(),
            zoom: zoom.clamp(0.35, 6.0),
            time_hours,
            brightness,
            contrast,
            show_sky: bake.show_sky && !bake.transparent_bg,
            show_ground: bake.show_ground,
            transparent_background: bake.transparent_bg,
            is_dark_theme: true,
            seed: 1337,
        };

        BedrockRenderer::bake_render_rgba(model, texture, anim, clouds, &opts)
            .map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_bake_png_with_view_mode(
        &self,
        kind: BedrockModelKind,
        animation_name: &str,
        anim_time_sec: f64,
        yaw_deg: f64,
        pitch_deg: f64,
        zoom: f64,
        view_mode: BedrockViewMode,
        bake: &BedrockBakeState,
        canvas_rgba: &[u8],
        canvas_w: u32,
        canvas_h: u32,
        preview_max_side: Option<u32>,
    ) -> Result<Vec<u8>, String> {
        let (w, h, rgba) = self.render_bake_rgba_result(
            kind,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            view_mode,
            bake,
            canvas_rgba,
            canvas_w,
            canvas_h,
            preview_max_side,
        )?;
        encode_png_rgba(&rgba, w, h).map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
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
        self.render_bake_png_with_view_mode(
            kind,
            animation_name,
            anim_time_sec,
            yaw_deg,
            pitch_deg,
            zoom,
            BedrockViewMode::Single,
            bake,
            canvas_rgba,
            canvas_w,
            canvas_h,
            preview_max_side,
        )
    }
}

fn map_view_mode(view_mode: BedrockViewMode) -> RenderViewMode {
    match view_mode {
        BedrockViewMode::Single => RenderViewMode::Single,
        BedrockViewMode::Quad => RenderViewMode::Quad,
        BedrockViewMode::SixView => RenderViewMode::SixView,
    }
}

fn decode_cloud_noise_bytes(bytes: &[u8]) -> Option<CloudNoiseTexture> {
    let img = decode_bitmap_image(bytes).ok()?;
    CloudNoiseTexture::from_rgba(&img.rgba, img.width, img.height).ok()
}

fn discover_plugin_asset_dirs(assets_dir: &Path, explicit: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_if_dir = |candidate: PathBuf| {
        if candidate.is_dir() && !dirs.contains(&candidate) {
            dirs.push(candidate);
        }
    };
    if let Some(dir) = explicit {
        push_if_dir(dir.to_path_buf());
    }
    #[cfg(not(target_family = "wasm"))]
    {
        if let Some(parent) = assets_dir.parent() {
            push_if_dir(parent.join(PLUGIN_BEDROCK_ASSETS_REL));
        }
        if let Some(res_root) = Resources::host().root() {
            push_if_dir(res_root.join(PLUGIN_BEDROCK_ASSETS_REL));
        }
        let manifest_plugin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(PLUGIN_BEDROCK_ASSETS_REL);
        push_if_dir(manifest_plugin);
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for rel in [
                    PLUGIN_BEDROCK_ASSETS_REL,
                    "../Resources/plugins/minecraft-bedrock-3d/assets",
                    "../../plugins/minecraft-bedrock-3d/assets",
                ] {
                    push_if_dir(dir.join(rel));
                }
            }
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = assets_dir;
    dirs
}

fn read_bedrock_text_asset(
    plugin_dirs: &[PathBuf],
    plugin_vfs: Option<&HashMap<String, Vec<u8>>>,
    resources: &Resources,
    assets_dir: &Path,
    plugin_rel_paths: &[String],
    resource_names: &[String],
    legacy_assets_rel: &str,
) -> Option<String> {
    if let Some(vfs) = plugin_vfs {
        for rel in plugin_rel_paths {
            let key = rel.replace('\\', "/");
            if let Some(bytes) = vfs.get(&key) {
                if let Ok(text) = std::str::from_utf8(bytes) {
                    return Some(text.to_string());
                }
            }
        }
    }
    #[cfg(not(target_family = "wasm"))]
    {
        for dir in plugin_dirs {
            for rel in plugin_rel_paths {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    if let Ok(text) = fs::read_to_string(&candidate) {
                        return Some(text);
                    }
                }
            }
        }
        for name in resource_names {
            if let Ok(path) = resources.path(name) {
                if let Ok(text) = fs::read_to_string(&path) {
                    return Some(text);
                }
            }
        }
        if let Some(root) = resources.root() {
            for name in resource_names {
                let candidate = root.join(name);
                if candidate.is_file() {
                    if let Ok(text) = fs::read_to_string(&candidate) {
                        return Some(text);
                    }
                }
            }
        }
        let legacy = assets_dir.join(legacy_assets_rel);
        if legacy.is_file() {
            if let Ok(text) = fs::read_to_string(&legacy) {
                return Some(text);
            }
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = (
        plugin_dirs,
        resources,
        assets_dir,
        plugin_rel_paths,
        resource_names,
        legacy_assets_rel,
    );
    None
}

fn read_bedrock_binary_asset(
    plugin_dirs: &[PathBuf],
    plugin_vfs: Option<&HashMap<String, Vec<u8>>>,
    resources: &Resources,
    assets_dir: &Path,
    plugin_rel_paths: &[String],
    resource_names: &[String],
    legacy_assets_rel: &str,
) -> Option<Vec<u8>> {
    if let Some(vfs) = plugin_vfs {
        for rel in plugin_rel_paths {
            let key = rel.replace('\\', "/");
            if let Some(bytes) = vfs.get(&key) {
                return Some(bytes.clone());
            }
        }
    }
    #[cfg(not(target_family = "wasm"))]
    {
        for dir in plugin_dirs {
            for rel in plugin_rel_paths {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    if let Ok(bytes) = fs::read(&candidate) {
                        return Some(bytes);
                    }
                }
            }
        }
        for name in resource_names {
            if let Ok(path) = resources.path(name) {
                if let Ok(bytes) = fs::read(&path) {
                    return Some(bytes);
                }
            }
        }
        if let Some(root) = resources.root() {
            for name in resource_names {
                let candidate = root.join(name);
                if candidate.is_file() {
                    if let Ok(bytes) = fs::read(&candidate) {
                        return Some(bytes);
                    }
                }
            }
        }
        let legacy = assets_dir.join(legacy_assets_rel);
        if legacy.is_file() {
            if let Ok(bytes) = fs::read(&legacy) {
                return Some(bytes);
            }
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = (
        plugin_dirs,
        resources,
        assets_dir,
        plugin_rel_paths,
        resource_names,
        legacy_assets_rel,
    );
    None
}

/// 1:1 复刻 MisaRin1 `_extractGeometryIdentifier`：
/// 解析 `minecraft:client_entity.description.geometry`（字符串或 map，优先 `default`）。
fn extract_client_entity_geometry_id(root: &Value) -> Option<String> {
    let geometry = root
        .get("minecraft:client_entity")
        .and_then(|ce| ce.get("description"))
        .and_then(|desc| desc.get("geometry"))?;
    if let Some(s) = geometry.as_str() {
        let trimmed = s.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(map) = geometry.as_object() {
        if let Some(def) = map.get("default").and_then(|v| v.as_str()) {
            let trimmed = def.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        for val in map.values() {
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

/// 从 `source_path` 所在目录向上遍历最多 6 层，查找包含 `models/entity` 的资源包根目录。
fn find_resource_pack_root(source_path: &Path) -> Option<PathBuf> {
    let mut dir = source_path.parent()?.to_path_buf();
    for _ in 0..6 {
        if dir.join("models").join("entity").is_dir() {
            return Some(dir);
        }
        let Some(parent) = dir.parent() else {
            break;
        };
        if parent == dir {
            break;
        }
        dir = parent.to_path_buf();
    }
    None
}

/// 解析 `minecraft:client_entity` 引用的几何文件：
/// 1) 向上遍历最多 6 层定位资源包根目录下的 `models/entity/`；
/// 2) 优先按 `geometry.<name>` -> `models/entity/<name>.json` 猜测路径；
/// 3) 若未命中，则扫描 `models/entity/*.json` 精确匹配 `description.identifier == geometry_id`。
fn resolve_client_entity_geometry(
    source_path: &Path,
    geometry_id: &str,
) -> Result<BedrockGeometryModel, String> {
    let Some(root) = find_resource_pack_root(source_path) else {
        return Err(format!(
            "无法解析几何文件：{geometry_id}（请直接导入 geometry JSON）"
        ));
    };
    let models_entity_dir = root.join("models").join("entity");
    if !models_entity_dir.is_dir() {
        return Err(format!(
            "无法解析几何文件：{geometry_id}（请直接导入 geometry JSON）"
        ));
    }

    let guessed_name = geometry_id
        .strip_prefix("geometry.")
        .unwrap_or(geometry_id);
    let guessed_path = models_entity_dir.join(format!("{guessed_name}.json"));
    if guessed_path.is_file() {
        if let Ok(text) = fs::read_to_string(&guessed_path) {
            if let Ok(parsed) = BedrockGeometryModel::from_json_str(&text, Some(geometry_id)) {
                if parsed.identifier == geometry_id {
                    return Ok(parsed);
                }
                // 与 MisaRin1 一致：若猜测文件名直接命中且仅含单一几何，继续扫描前先记住备选
                if let Ok(exact) = scan_models_entity_for_geometry(&models_entity_dir, geometry_id) {
                    return Ok(exact);
                }
                return Ok(parsed);
            }
        }
    }

    scan_models_entity_for_geometry(&models_entity_dir, geometry_id)
}

fn scan_models_entity_for_geometry(
    models_entity_dir: &Path,
    geometry_id: &str,
) -> Result<BedrockGeometryModel, String> {
    let Ok(entries) = fs::read_dir(models_entity_dir) else {
        return Err(format!(
            "无法解析几何文件：{geometry_id}（请直接导入 geometry JSON）"
        ));
    };
    let mut json_files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    json_files.sort();

    for path in json_files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(parsed) = BedrockGeometryModel::from_json_str(&text, Some(geometry_id)) else {
            continue;
        };
        if parsed.identifier == geometry_id {
            return Ok(parsed);
        }
    }

    Err(format!(
        "无法解析几何文件：{geometry_id}（请直接导入 geometry JSON）"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("misarin2_bedrock_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn test_bedrock_plugin_assets_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/plugins/minecraft-bedrock-3d/assets")
    }

    #[test]
    fn bedrock_host_defaults_to_no_animation_and_loads_builtin_fallback() {
        // 无外部插件时优雅降级：0 模型、0 动画，不 panic
        let empty = Path::new("/nonexistent_misarin2_assets_dir_test");
        let empty_host = BedrockHost::load_with_plugin_dir(empty, None);
        assert_eq!(empty_host.loaded_builtin_model_count(), 0);
        assert!(empty_host.animation_infos().is_empty());

        // 传入外部插件目录时完整加载 3 个模型和 42 组动作
        let plugin_assets = test_bedrock_plugin_assets_dir();
        let host = BedrockHost::load_with_plugin_dir(empty, Some(&plugin_assets));
        assert_eq!(host.loaded_builtin_model_count(), 3);
        assert_eq!(
            host.default_animation_name(),
            "",
            "默认动画应为空字符串（标准默认姿态），而不是 athena_pose"
        );
        let static_count = host
            .animation_infos()
            .iter()
            .filter(|a| !a.is_dynamic)
            .count();
        let dynamic_count = host
            .animation_infos()
            .iter()
            .filter(|a| a.is_dynamic)
            .count();
        assert_eq!(static_count, 28, "应保留 28 个静态姿势元数据");
        assert_eq!(dynamic_count, 14, "应保留 14 个动态动画元数据");

        // 验证零拷贝 RGBA8 预览与烘焙接口（含 SixView）
        let skin = vec![200u8; 64 * 64 * 4];
        let (pw, ph, preview_rgba) = host
            .render_preview_rgba(
                BedrockModelKind::Steve,
                "",
                0.0,
                15.0,
                -10.0,
                1.0,
                BedrockViewMode::Single,
                &skin,
                64,
                64,
                160,
                120,
            )
            .expect("render_preview_rgba should succeed");
        assert_eq!((pw, ph), (160, 120));
        assert_eq!(preview_rgba.len(), 160 * 120 * 4);

        let bake = BedrockBakeState {
            preset: BakePreset::Normal,
            time_hours: 12.0,
            animate_time: false,
            show_clouds: false,
            show_sky: false,
            show_ground: false,
            transparent_bg: true,
            brightness: 1.0,
            contrast: 1.0,
            resolution: BakeResolution::Custom,
            custom_width: 240,
            custom_height: 360,
            view_mode: BedrockViewMode::SixView,
            ..default_bedrock_bake_state()
        };
        let (bw, bh, bake_rgba) = host
            .render_bake_rgba(
                BedrockModelKind::Steve,
                "",
                0.0,
                0.0,
                0.0,
                1.0,
                BedrockViewMode::SixView,
                &bake,
                &skin,
                64,
                64,
                None,
            )
            .expect("render_bake_rgba SixView should succeed");
        assert_eq!((bw, bh), (240, 360));
        assert_eq!(bake_rgba.len(), 240 * 360 * 4);
    }

    #[test]
    fn bedrock_host_resolves_client_entity_upward_by_guess_and_scan() {
        let root = make_temp_dir("client_entity");
        let entity_dir = root.join("entity").join("sub");
        let models_dir = root.join("models").join("entity");
        fs::create_dir_all(&entity_dir).unwrap();
        fs::create_dir_all(&models_dir).unwrap();

        let geo_a = r#"{
            "format_version": "1.12.0",
            "minecraft:geometry": [{
                "description": {
                    "identifier": "geometry.custom_fox",
                    "texture_width": 64,
                    "texture_height": 64
                },
                "bones": [{
                    "name": "body",
                    "pivot": [0, 0, 0],
                    "cubes": [{"origin": [-4, 0, -4], "size": [8, 8, 8], "uv": [0, 0]}]
                }]
            }]
        }"#;
        let geo_b = r#"{
            "format_version": "1.12.0",
            "minecraft:geometry": [{
                "description": {
                    "identifier": "geometry.hidden_dragon",
                    "texture_width": 64,
                    "texture_height": 64
                },
                "bones": [{
                    "name": "root",
                    "pivot": [0, 0, 0],
                    "cubes": [{"origin": [-2, 0, -2], "size": [4, 4, 4], "uv": [0, 0]}]
                }]
            }]
        }"#;
        fs::write(models_dir.join("custom_fox.json"), geo_a).unwrap();
        // 故意用不同文件名存放，验证扫描匹配 geometryId
        fs::write(models_dir.join("zz_bundle_pack.json"), geo_b).unwrap();

        let ce_guess = entity_dir.join("fox.entity.json");
        fs::write(
            &ce_guess,
            r#"{
                "format_version": "1.10.0",
                "minecraft:client_entity": {
                    "description": {
                        "identifier": "demo:fox",
                        "geometry": { "default": "geometry.custom_fox" }
                    }
                }
            }"#,
        )
        .unwrap();

        let ce_scan = entity_dir.join("dragon.entity.json");
        fs::write(
            &ce_scan,
            r#"{
                "format_version": "1.10.0",
                "minecraft:client_entity": {
                    "description": {
                        "identifier": "demo:dragon",
                        "geometry": { "alt": "geometry.hidden_dragon" }
                    }
                }
            }"#,
        )
        .unwrap();

        let mut host = BedrockHost::load(Path::new("/nonexistent"));
        // 1) 按文件名猜测命中
        let id1 = host
            .import_custom_model(&ce_guess)
            .expect("client_entity guess lookup should succeed");
        assert_eq!(id1, "geometry.custom_fox");
        assert_eq!(
            host.model_display_name(BedrockModelKind::Custom),
            "geometry.custom_fox"
        );

        // 2) 扫描 models/entity/*.json 精确匹配 geometryId
        let id2 = host
            .import_custom_model(&ce_scan)
            .expect("client_entity directory scan lookup should succeed");
        assert_eq!(id2, "geometry.hidden_dragon");
        assert_eq!(
            host.model_display_name(BedrockModelKind::Custom),
            "geometry.hidden_dragon"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_builtin_42_chinese_action_display_names_and_custom_fallback() {
        let plugin_assets = test_bedrock_plugin_assets_dir();
        let host = BedrockHost::load_with_plugin_dir(Path::new("/nonexistent"), Some(&plugin_assets));
        let infos = host.animation_infos();
        assert_eq!(infos.len(), 42, "builtin animation library should have 42 entries");
        for info in infos {
            assert!(
                !info.display_name.is_empty() && !info.display_name.starts_with("animation."),
                "builtin animation {} should have friendly Chinese display_name, got {:?}",
                info.name,
                info.display_name
            );
        }
        let find_label = |id: &str| {
            infos
                .iter()
                .find(|a| a.name == id)
                .map(|a| a.display_name.as_str())
                .unwrap_or("")
        };
        assert_eq!(find_label("animation.dfsteve_armor.default_pose"), "站立");
        assert_eq!(find_label("animation.dfsteve_armor.houbunjump_pose"), "芳文跳");
        assert_eq!(find_label("animation.dfsteve_armor.jojo_pose"), "JOJO立");
        assert_eq!(find_label("animation.dfsteve_armor.bata_pose"), "异议！！");
        assert_eq!(find_label("animation.dfsteve_armor.anime_head"), "分头行动");
        assert_eq!(find_label("animation.armor.swim"), "游泳");

        // 外部自定义动画自动剥离 animation.<namespace>. 前缀并美化
        let (custom1, _) = resolve_bedrock_animation_display_name("animation.my_mod.happy_dance");
        assert_eq!(custom1, "Happy Dance");
        let (custom2, _) = resolve_bedrock_animation_display_name("animation.wave_hand");
        assert_eq!(custom2, "Wave Hand");
    }
}
