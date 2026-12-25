//! HandRef 3D 参考引擎（`handref-3d`）宿主状态、资产加载、照片识手外置模型管理、
//! 服装物理与布形存档、多实例活体悬浮小窗及透明底烘焙桥接。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Quat, Vec3};
use misa_rin_creative::handref::garment::{
    ClothArchiveRecord, FabricParams, FabricTuning, GarmentBuildConfig, GarmentFramingSpec,
    GarmentSession, LOWER_PRESET_IDS, LegMesh, PLEATED_LENGTH_DEFAULT_CM, PLEATED_LENGTH_MAX_CM,
    PLEATED_LENGTH_MIN_CM, SHIRT_BUTTON_COUNT, SupportMode, UPPER_PRESET_IDS, WindConfig,
    garment_framing_points_with_figure, lower_figure, tailor, torso_forward_kinematics,
};
use misa_rin_creative::handref::hand::{
    HAND_DOF_SPECS, HAND_PRESETS, HandAngles, HandAsset, HandBodies, HandFrame, HandSceneConfig,
    HandWorldPlacement, build_hand_meshes, clamp_angles, hand_camera_preset, measure_girth,
    preset_angles, rest_angles,
};
use misa_rin_creative::handref::photo_pose::{
    BoneGirth, FitterRig, PhotoPoseEngine, PhotoPoseResult,
};
#[cfg(not(target_family = "wasm"))]
use misa_rin_creative::handref::photo_pose::{
    HAND_LANDMARKER_DOWNLOAD_URL, validate_order_model_json, validate_pose_prior_json,
    validate_task_bundle,
};
use misa_rin_creative::handref::render::{
    DEFAULT_CAMERA_FILL, HANDREF_BACKGROUNDS, HANDREF_SKIN_TONES, fit_camera_to_points,
    hitchcock_fov, light_preset_by_id, orbit_camera, render_handref, trackball_orbit_camera,
    zoom_camera,
};
use misa_rin_creative::handref::types::{
    GarmentKind as CreativeGarmentKind, HAND_ANGLE_COUNT, HandRefCamera, HandRefLight,
    HandRefShading, HandRefShadingMode as CreativeShadingMode, HandRefSubject as CreativeSubject,
    HandSide as CreativeHandSide, HandStyle as CreativeHandStyle, HandsMode as CreativeHandsMode,
    RenderMesh, ShirtFit as CreativeShirtFit, ShirtSleeve as CreativeShirtSleeve,
    UpperFigure as CreativeUpperFigure, ViewportOverlay, ViewportToolMode,
};
use misa_rin_protocol::misarin::{
    HandRefBakeResolution, HandRefDofSlider, HandRefGarmentKind, HandRefHandSide, HandRefHandStyle,
    HandRefHandsMode, HandRefPresetItem, HandRefShadingMode, HandRefShirtFit, HandRefShirtSleeve,
    HandRefState, HandRefSubject, HandRefTorsoDofSlider, HandRefUpperFigure, HandRefViewportTool,
};

pub const HANDREF_PLUGIN_ID: &str = "handref-3d";
pub const HANDREF_STUDIO_VIEWPORT_ID: &str = "handref:studio";
pub const HANDREF_CARD_VIEWPORT_PREFIX: &str = "handref:card:";

/// 供后台渲染线程使用的自包含单帧渲染快照（零锁渲染）。
#[derive(Clone)]
pub struct HandRefRenderScene {
    pub meshes: Vec<RenderMesh>,
    pub camera: HandRefCamera,
    pub light: HandRefLight,
    pub shading: HandRefShading,
    pub overlay: Option<ViewportOverlay>,
}

impl HandRefRenderScene {
    pub fn render_rgba(&self, width: u32, height: u32) -> Vec<u8> {
        render_handref(
            &self.meshes,
            &self.camera,
            &self.light,
            &self.shading,
            self.overlay.as_ref(),
            (width.max(1), height.max(1)),
        )
    }
}

/// 单个独立活体悬浮小窗的完整状态快照（支持多开、独立轨道视角、独立着色切换与一键回工作台/烘焙）。
#[derive(Clone)]
pub struct HandRefCardScene {
    pub card_id: String,
    pub subject: HandRefSubject,
    pub shading_mode: HandRefShadingMode,
    pub camera: HandRefCamera,
    pub default_camera: HandRefCamera,
    pub zoom: f64,
    pub light: HandRefLight,
    pub shading: HandRefShading,
    pub skin_tone_index: i64,
    pub bg_index: i64,
    pub notan_threshold: f64,
    pub toon_steps: i64,
    pub line_width: f64,
    pub line_threshold_deg: f64,
    pub line_shade: bool,
    pub light_preset_id: String,
    pub viewport_width: u32,
    pub viewport_height: u32,
    // Hand state snapshot (for restoring studio or re-skinning)
    pub hands_mode: HandRefHandsMode,
    pub single_side: HandRefHandSide,
    pub edit_side: HandRefHandSide,
    pub hand_style: HandRefHandStyle,
    pub boniness: f64,
    pub active_hand_preset_id: String,
    pub right_angles: HandAngles,
    pub left_angles: HandAngles,
    pub right_placement: Option<HandWorldPlacement>,
    pub left_placement: Option<HandWorldPlacement>,
    // Garment snapshot (for restoring studio)
    pub garment_archive: Option<ClothArchiveRecord>,
    // Frozen/current meshes ready for fast card orbit & shading & bake
    pub meshes: Vec<RenderMesh>,
}

impl HandRefCardScene {
    pub fn build_render_scene(&self, for_bake: bool, bake_include_bg: bool) -> HandRefRenderScene {
        let mut shading = self.shading;
        shading.mode = to_creative_shading_mode(&self.shading_mode);
        shading.transparent_bg = if for_bake { !bake_include_bg } else { false };
        HandRefRenderScene {
            meshes: self.meshes.clone(),
            camera: self.camera,
            light: self.light,
            shading,
            overlay: None,
        }
    }
}

/// 外置照片识手模型目录扫描结果（A2 方案：插件零捆绑非商/大体积模型文件）。
#[derive(Debug, Clone, Default)]
pub struct HandRefModelsStatus {
    pub models_dir: String,
    pub has_task_model: bool,
    pub has_pose_prior: bool,
    pub has_order_model: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedModelKind {
    HandLandmarkerTask,
    PosePriorJson,
    OrderModelJson,
}

/// 照片识手外置模型下载与推理宿主。
pub struct HandRefHost {
    hand_bodies: Option<HandBodies>,
    #[allow(dead_code)]
    custom_leg_mesh: Option<Arc<LegMesh>>,
    last_error: Option<String>,
    garment: GarmentSession,
    pub right_angles: HandAngles,
    pub left_angles: HandAngles,
    pub right_placement: Option<HandWorldPlacement>,
    pub left_placement: Option<HandWorldPlacement>,
    pub hand_camera: HandRefCamera,
    pub upper_camera: HandRefCamera,
    pub lower_camera: HandRefCamera,
    last_hand_frame: HandFrame,
    last_framing_radius: f32,
    last_studio_aspect: f32,
    models_dir: PathBuf,
    saves_dir: PathBuf,
    #[cfg(not(target_family = "wasm"))]
    cached_photo_engine: Option<Arc<PhotoPoseEngine>>,
    #[cfg(not(target_family = "wasm"))]
    cached_model_sig: (Option<u64>, Option<u64>, Option<u64>),
    #[cfg(target_family = "wasm")]
    wasm_archives: HashMap<String, HashMap<String, ClothArchiveRecord>>,
}

impl HandRefHost {
    pub fn new(user_data_dir: &Path) -> Self {
        let base_dir = user_data_dir.join("plugins").join("handref");
        let models_dir = base_dir.join("models");
        let saves_dir = base_dir.join("saves");
        let relaxed = preset_angles("relaxed").unwrap_or_else(rest_angles);
        let garment = GarmentSession::new(GarmentBuildConfig::default());
        let default_upper = default_camera_for_subject(&HandRefSubject::Upper);
        let upper_camera = fit_camera_to_points(
            &default_upper,
            &garment.framing_points(),
            1.0,
            DEFAULT_CAMERA_FILL,
        );
        let lower_camera = {
            let default_lower = default_camera_for_subject(&HandRefSubject::Lower);
            let fig = lower_figure();
            let standing_ang = tailor::standing_angles(fig);
            let standing_frames = torso_forward_kinematics(fig, &standing_ang, SupportMode::Stool);
            let spec = GarmentFramingSpec::from_garment_options(
                CreativeGarmentKind::Pleated,
                CreativeUpperFigure::Male,
                CreativeShirtFit::Regular,
                CreativeShirtSleeve::Long,
                Some(PLEATED_LENGTH_DEFAULT_CM),
            );
            let pts = garment_framing_points_with_figure(fig, &standing_frames, &spec);
            fit_camera_to_points(&default_lower, &pts, 1.0, DEFAULT_CAMERA_FILL)
        };
        #[cfg(target_family = "wasm")]
        let wasm_archives = load_wasm_archives_from_store();
        Self {
            hand_bodies: None,
            custom_leg_mesh: None,
            last_error: None,
            garment,
            right_angles: relaxed,
            left_angles: relaxed,
            right_placement: None,
            left_placement: None,
            hand_camera: default_camera_for_subject(&HandRefSubject::Hands),
            upper_camera,
            lower_camera,
            last_hand_frame: HandFrame {
                fingers: Vec3::Y,
                dorsal: Vec3::Z,
                radial: Vec3::NEG_X,
            },
            last_framing_radius: 0.125,
            last_studio_aspect: 1.0,
            models_dir,
            saves_dir,
            #[cfg(not(target_family = "wasm"))]
            cached_photo_engine: None,
            #[cfg(not(target_family = "wasm"))]
            cached_model_sig: (None, None, None),
            #[cfg(target_family = "wasm")]
            wasm_archives,
        }
    }

    pub fn load_plugin_assets(
        &mut self,
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) {
        let (hand_glb, legs_glb) = Self::find_asset_bytes(plugin_assets_dir, plugin_assets_vfs);

        if let Some(bytes) = legs_glb {
            match LegMesh::from_glb_bytes(&bytes) {
                Ok(legs) => {
                    self.custom_leg_mesh = Some(Arc::new(legs));
                }
                Err(err) => {
                    log::warn!("[handref_host] 插件 legs.glb 解析失败，回退内置模型: {err}");
                    self.custom_leg_mesh = None;
                }
            }
        } else {
            // 预热内置 legs.glb，确保下装渲染随时可用
            let _ = LegMesh::load_default();
            self.custom_leg_mesh = None;
        }

        match hand_glb {
            Some(glb) => match HandAsset::from_glb_bytes(&glb) {
                Ok(base_asset) => {
                    log::info!(
                        "[handref_host] Loaded hand-right.glb: verts={}, tris={}",
                        base_asset.mesh.positions.len(),
                        base_asset.mesh.indices.len() / 3
                    );
                    self.hand_bodies = Some(HandBodies::new(base_asset));
                    self.last_error = None;
                }
                Err(err) => {
                    log::warn!("[handref_host] Failed to parse hand-right.glb: {err}");
                    self.hand_bodies = None;
                    self.last_error = Some(format!("解析 hand-right.glb 失败: {err}"));
                }
            },
            None => {
                self.hand_bodies = None;
                self.last_error = Some(
                    "未找到 hand-right.glb 模型资产（请安装或启用 handref-3d 插件包）".to_string(),
                );
            }
        }
    }

    fn find_asset_bytes(
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        let hand_candidates = [
            "hand-right.glb",
            "models/hand-right.glb",
            "assets/hand-right.glb",
            "assets/models/hand-right.glb",
        ];
        let legs_candidates = [
            "legs.glb",
            "models/legs.glb",
            "assets/legs.glb",
            "assets/models/legs.glb",
        ];

        let mut hand_bytes = None;
        let mut legs_bytes = None;

        // 1. 优先插件内存 VFS（ZIP / Web 插件包）
        if let Some(vfs) = plugin_assets_vfs {
            hand_bytes = hand_candidates.iter().find_map(|k| vfs.get(*k).cloned());
            legs_bytes = legs_candidates.iter().find_map(|k| vfs.get(*k).cloned());
        }

        // 2. 插件磁盘 assets 目录
        if let Some(dir) = plugin_assets_dir {
            if hand_bytes.is_none() {
                for rel in &hand_candidates {
                    if let Ok(b) = std::fs::read(dir.join(rel)) {
                        hand_bytes = Some(b);
                        break;
                    }
                }
            }
            if legs_bytes.is_none() {
                for rel in &legs_candidates {
                    if let Ok(b) = std::fs::read(dir.join(rel)) {
                        legs_bytes = Some(b);
                        break;
                    }
                }
            }
        }

        // 3. 可选环境变量/开发期夹具回退
        #[cfg(not(target_family = "wasm"))]
        if hand_bytes.is_none() {
            if let Ok(env_path) = std::env::var("MISARIN_HANDREF_HAND_GLB") {
                if let Ok(b) = std::fs::read(env_path) {
                    hand_bytes = Some(b);
                }
            }
        }

        (hand_bytes, legs_bytes)
    }

    pub fn is_hand_loaded(&self) -> bool {
        self.hand_bodies.is_some()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn active_cloth_backend_name(&self) -> &'static str {
        self.garment.active_backend_name()
    }

    pub fn garment(&self) -> &GarmentSession {
        &self.garment
    }

    pub fn garment_mut(&mut self) -> &mut GarmentSession {
        &mut self.garment
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn saves_dir(&self) -> &Path {
        &self.saves_dir
    }

    pub fn camera_for(&self, subject: &HandRefSubject) -> HandRefCamera {
        match subject {
            HandRefSubject::Hands => self.hand_camera,
            HandRefSubject::Upper => self.upper_camera,
            HandRefSubject::Lower => self.lower_camera,
        }
    }

    pub fn camera_for_mut(&mut self, subject: &HandRefSubject) -> &mut HandRefCamera {
        match subject {
            HandRefSubject::Hands => &mut self.hand_camera,
            HandRefSubject::Upper => &mut self.upper_camera,
            HandRefSubject::Lower => &mut self.lower_camera,
        }
    }

    pub fn set_studio_aspect(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.last_studio_aspect = (width as f32) / (height as f32);
        }
    }

    /// 保持当前轨道朝向（初始为三四分微俯），按 `garment.framing_points()` 透视自动取景，
    /// 确保人台颈顶、抬臂、长裙下摆与圆角底座在任意纵横比下完整居中、绝不裁切。
    pub fn auto_frame_garment_camera(
        &mut self,
        subject: &HandRefSubject,
        aspect: f32,
        fov_deg: f32,
    ) {
        if !matches!(subject, HandRefSubject::Upper | HandRefSubject::Lower) {
            return;
        }
        if aspect.is_finite() && aspect > 1e-4 {
            self.last_studio_aspect = aspect;
        }
        let eff_aspect = self.last_studio_aspect;
        let matches_half =
            (*subject == HandRefSubject::Upper) == self.garment.config.kind.is_upper();
        if !matches_half {
            return;
        }
        let pts = self.garment.framing_points();
        if pts.is_empty() {
            return;
        }
        let mut cam = self.camera_for(subject);
        cam.fov_deg = fov_deg.clamp(8.0, 100.0);
        let fitted = fit_camera_to_points(&cam, &pts, eff_aspect, DEFAULT_CAMERA_FILL);
        *self.camera_for_mut(subject) = fitted;
    }

    pub fn reset_camera_for(&mut self, subject: &HandRefSubject, fov_deg: f32) {
        let aspect = self.last_studio_aspect;
        self.reset_camera_for_aspect(subject, aspect, fov_deg);
    }

    pub fn reset_camera_for_aspect(&mut self, subject: &HandRefSubject, aspect: f32, fov_deg: f32) {
        if aspect.is_finite() && aspect > 1e-4 {
            self.last_studio_aspect = aspect;
        }
        let clamped_fov = fov_deg.clamp(8.0, 100.0);
        match subject {
            HandRefSubject::Hands => {
                let cam = hitchcock_fov(&default_camera_for_subject(subject), clamped_fov);
                self.hand_camera = cam;
            }
            HandRefSubject::Upper | HandRefSubject::Lower => {
                let mut cam = default_camera_for_subject(subject);
                cam.fov_deg = clamped_fov;
                let matches_half =
                    (*subject == HandRefSubject::Upper) == self.garment.config.kind.is_upper();
                if matches_half {
                    let pts = self.garment.framing_points();
                    if !pts.is_empty() {
                        cam = fit_camera_to_points(
                            &cam,
                            &pts,
                            self.last_studio_aspect,
                            DEFAULT_CAMERA_FILL,
                        );
                    }
                }
                *self.camera_for_mut(subject) = cam;
            }
        }
    }

    /// 服装视角预设（正面 / 背面 / 左侧 / 右侧 / 斜侧 3/4 / 背斜侧 / 俯视），
    /// 按预设方向摆放视线后调用 `fit_camera_to_points` 自动取景。
    pub fn apply_garment_view_preset(
        &mut self,
        subject: &HandRefSubject,
        preset_id: &str,
        aspect: f32,
        fov_deg: f32,
    ) -> bool {
        if !matches!(subject, HandRefSubject::Upper | HandRefSubject::Lower) {
            return false;
        }
        if aspect.is_finite() && aspect > 1e-4 {
            self.last_studio_aspect = aspect;
        }
        let dir = match preset_id.trim() {
            "front" | "torso-front" => Vec3::new(0.0, 0.0, 1.0),
            "back" | "torso-back" => Vec3::new(0.0, 0.0, -1.0),
            "left" | "torso-left" | "thumb" => Vec3::new(1.0, 0.0, 0.0),
            "right" | "torso-right" | "pinky" => Vec3::new(-1.0, 0.0, 0.0),
            "palm" | "torso-34" | "34" | "three-quarter" | "three_quarter" | "oblique" => {
                Vec3::new(0.5, 0.15, 0.8).normalize()
            }
            "back-34" => Vec3::new(-0.5, 0.15, -0.8).normalize(),
            "top" | "overhead" | "above" => Vec3::new(0.0, 0.94, 0.34).normalize(),
            _ => return false,
        };
        let probe = HandRefCamera {
            eye: dir.to_array(),
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: fov_deg.clamp(8.0, 100.0),
        };
        let pts = self.garment.framing_points();
        let fitted = if !pts.is_empty() {
            fit_camera_to_points(&probe, &pts, self.last_studio_aspect, DEFAULT_CAMERA_FILL)
        } else {
            let mut cam = default_camera_for_subject(subject);
            let dist = (Vec3::from_array(cam.eye) - Vec3::from_array(cam.target))
                .length()
                .max(0.5);
            cam.eye = (dir * dist).to_array();
            cam.fov_deg = probe.fov_deg;
            cam
        };
        *self.camera_for_mut(subject) = fitted;
        true
    }

    /// 确保 `self.garment` 与当前 `state` 所选上/下装及版型选项一致并已完成 `prepare_standing()` 稳态悬垂。
    pub fn ensure_garment_synced_for_subject(
        &mut self,
        subject: &HandRefSubject,
        state: &HandRefState,
    ) {
        let target_kind = match subject {
            HandRefSubject::Upper => to_creative_garment_kind(&state.upper_kind),
            HandRefSubject::Lower => to_creative_garment_kind(&state.lower_kind),
            HandRefSubject::Hands => return,
        };
        let desired_upper_fig = to_creative_upper_figure(&state.upper_figure);
        let desired_fit = to_creative_shirt_fit(&state.shirt_fit);
        let desired_sleeve = to_creative_shirt_sleeve(&state.shirt_sleeve);
        let desired_len = clamp_pleated_length_cm(state.pleated_length_cm);
        let desired_unbuttoned =
            (state.shirt_unbuttoned_mask & ((1i64 << SHIRT_BUTTON_COUNT) - 1)) as u8;

        let cur = self.garment.config;
        let kind_or_shape_changed = cur.kind != target_kind
            || (target_kind.is_upper() && cur.upper_figure != desired_upper_fig)
            || (target_kind == CreativeGarmentKind::Shirt
                && (cur.shirt_fit != desired_fit || cur.shirt_sleeve != desired_sleeve))
            || (target_kind == CreativeGarmentKind::Pleated
                && cur.pleated_length_cm != desired_len);

        if kind_or_shape_changed {
            let cfg = GarmentBuildConfig {
                kind: target_kind,
                upper_figure: desired_upper_fig,
                shirt_fit: desired_fit,
                shirt_sleeve: desired_sleeve,
                unbuttoned: if target_kind == CreativeGarmentKind::Shirt {
                    desired_unbuttoned
                } else {
                    0
                },
                pleated_length_cm: desired_len,
                tuning: FabricTuning {
                    stiffness: 1.0,
                    sharpness: FabricParams::for_kind(target_kind).sharpness,
                },
            };
            self.garment.rebuild_garment(cfg);
        } else if target_kind == CreativeGarmentKind::Shirt && cur.unbuttoned != desired_unbuttoned
        {
            self.garment.set_unbuttoned_mask(desired_unbuttoned);
            self.garment.step_frames(12, 1.0 / 60.0);
        }

        if !self.garment.is_pose_settled() {
            self.garment.settle_pose_transition(72);
        }
    }

    pub fn apply_hand_view_preset(&mut self, preset_id: &str, fov_deg: f32) -> bool {
        if let Some(cam) = hand_camera_preset(
            preset_id,
            &self.last_hand_frame,
            self.last_framing_radius,
            fov_deg,
            None,
        ) {
            self.hand_camera = cam;
            true
        } else {
            false
        }
    }

    pub fn orbit_subject(&mut self, subject: &HandRefSubject, dyaw_deg: f64, dpitch_deg: f64) {
        let dyaw = (dyaw_deg as f32).to_radians();
        let dpitch = (dpitch_deg as f32).to_radians();
        let cam = self.camera_for(subject);
        let next = match subject {
            HandRefSubject::Hands => trackball_orbit_camera(&cam, dyaw, dpitch),
            HandRefSubject::Upper | HandRefSubject::Lower => orbit_camera(&cam, dyaw, dpitch),
        };
        *self.camera_for_mut(subject) = next;
    }

    pub fn zoom_subject(&mut self, subject: &HandRefSubject, factor: f64) {
        let cam = self.camera_for(subject);
        // factor > 1 means zoom in (closer distance)
        let inv = (1.0 / factor.max(0.05)) as f32;
        *self.camera_for_mut(subject) = zoom_camera(&cam, inv);
    }

    pub fn set_fov_for(&mut self, subject: &HandRefSubject, fov_deg: f64) {
        let cam = self.camera_for(subject);
        *self.camera_for_mut(subject) = hitchcock_fov(&cam, fov_deg as f32);
    }

    pub fn build_fitter_rig(&self) -> FitterRig {
        if let Some(ref bodies) = self.hand_bodies {
            let base = bodies.base();
            let raw_girth = measure_girth(base);
            let positions = std::array::from_fn(|i| base.rig.positions[i].to_array());
            let quaternions = std::array::from_fn(|i| base.rig.quaternions[i].to_array());
            let girth = std::array::from_fn(|i| BoneGirth {
                start: raw_girth[i].start,
                end: raw_girth[i].end,
                thickness: raw_girth[i].thickness,
                reach: raw_girth[i].reach,
            });
            FitterRig::from_world_pose(positions, quaternions, girth)
        } else {
            FitterRig::default_anatomical()
        }
    }

    // =========================================================================
    // A2 外置模型目录扫描、导入、打开与缓存加载
    // =========================================================================

    #[cfg(not(target_family = "wasm"))]
    fn find_task_model_path(&self) -> Option<PathBuf> {
        let plain = self.models_dir.join("hand_landmarker.task");
        if plain.is_file() {
            return Some(plain);
        }
        let gz = self.models_dir.join("hand_landmarker.task.gzip");
        if gz.is_file() {
            return Some(gz);
        }
        None
    }

    pub fn scan_models_status(&self) -> HandRefModelsStatus {
        #[cfg(target_family = "wasm")]
        {
            HandRefModelsStatus {
                models_dir: self.models_dir.to_string_lossy().into_owned(),
                has_task_model: false,
                has_pose_prior: false,
                has_order_model: false,
            }
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let has_task_model = self.find_task_model_path().is_some();
            let has_pose_prior = self.models_dir.join("posePrior.json").is_file();
            let has_order_model = self.models_dir.join("orderModel.json").is_file();
            HandRefModelsStatus {
                models_dir: self.models_dir.to_string_lossy().into_owned(),
                has_task_model,
                has_pose_prior,
                has_order_model,
            }
        }
    }

    pub fn open_models_dir(&self) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            Err("Web 端不支持打开本地文件夹，请直接上传外置模型文件".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            std::fs::create_dir_all(&self.models_dir)
                .map_err(|e| format!("创建模型目录失败: {e}"))?;
            let path_str = self.models_dir.to_string_lossy().into_owned();
            // 优先直接用系统文件管理器打开目录
            #[cfg(target_os = "macos")]
            let status = std::process::Command::new("open")
                .arg(&self.models_dir)
                .status();
            #[cfg(target_os = "windows")]
            let status = std::process::Command::new("explorer")
                .arg(&self.models_dir)
                .status();
            #[cfg(target_os = "linux")]
            let status = std::process::Command::new("xdg-open")
                .arg(&self.models_dir)
                .status();
            #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
            let status: std::io::Result<std::process::ExitStatus> = Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "unsupported platform",
            ));

            match status {
                Ok(s) if s.success() => Ok(()),
                _ => bern::platform::reveal_in_file_manager(&path_str)
                    .map_err(|e| format!("无法打开模型目录: {e}")),
            }
        }
    }

    /// 自动识别并校验导入 `.task` / `posePrior.json` / `orderModel.json` 至外置模型目录。
    pub fn import_external_model_bytes(
        &mut self,
        bytes: &[u8],
    ) -> Result<ImportedModelKind, String> {
        #[cfg(target_family = "wasm")]
        {
            let _ = bytes;
            Err("Web 端暂不支持外置模型落盘".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if bytes.is_empty() {
                return Err("导入的模型文件为空".to_string());
            }
            std::fs::create_dir_all(&self.models_dir)
                .map_err(|e| format!("创建模型目录失败: {e}"))?;

            let (kind, filename) = if validate_task_bundle(bytes).is_ok() {
                (
                    ImportedModelKind::HandLandmarkerTask,
                    "hand_landmarker.task",
                )
            } else if validate_pose_prior_json(bytes).is_ok() {
                (ImportedModelKind::PosePriorJson, "posePrior.json")
            } else if validate_order_model_json(bytes).is_ok() {
                (ImportedModelKind::OrderModelJson, "orderModel.json")
            } else {
                return Err(
                    "无法识别的文件格式：仅支持 MediaPipe hand_landmarker.task、posePrior.json 或 orderModel.json"
                        .to_string(),
                );
            };

            let target = self.models_dir.join(filename);
            atomic_write_file(&target, bytes)?;
            self.cached_photo_engine = None;
            self.cached_model_sig = (None, None, None);
            Ok(kind)
        }
    }

    pub fn load_or_get_photo_engine(&mut self) -> Result<Arc<PhotoPoseEngine>, String> {
        #[cfg(target_family = "wasm")]
        {
            Err("Web 端暂不支持本地照片识手模型推理".to_string())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let task_path = self.find_task_model_path().ok_or_else(|| {
                "未找到 hand_landmarker.task 模型，请先点击「一键下载手部识别模型」或导入外置模型文件"
                    .to_string()
            })?;
            let pp_path = self.models_dir.join("posePrior.json");
            let om_path = self.models_dir.join("orderModel.json");
            let sig = (
                file_len_mtime_sig(&task_path),
                file_len_mtime_sig(&pp_path),
                file_len_mtime_sig(&om_path),
            );
            if self.cached_model_sig == sig {
                if let Some(ref eng) = self.cached_photo_engine {
                    return Ok(Arc::clone(eng));
                }
            }
            let task_bytes = std::fs::read(&task_path)
                .map_err(|e| format!("读取 hand_landmarker.task 失败: {e}"))?;
            let pp_bytes = std::fs::read(&pp_path).ok();
            let om_bytes = std::fs::read(&om_path).ok();
            let engine = Arc::new(PhotoPoseEngine::from_task_bytes(
                &task_bytes,
                pp_bytes.as_deref(),
                om_bytes.as_deref(),
            )?);
            self.cached_photo_engine = Some(Arc::clone(&engine));
            self.cached_model_sig = sig;
            Ok(engine)
        }
    }

    /// 将照片识手结果直接同步到当前手部角度、朝向位置和单/双手显示模式。
    pub fn apply_photo_pose_result(
        &mut self,
        result: &PhotoPoseResult,
        state: &mut HandRefState,
        locale: &str,
    ) -> Result<String, String> {
        if result.hands.is_empty() {
            return Err("未在图片中检测到手部，请尝试光线更清晰、手掌更完整的图片".to_string());
        }
        self.right_placement = None;
        self.left_placement = None;

        let mut detected_sides = Vec::new();
        for fitted in &result.hands {
            let rot = Quat::from_xyzw(
                fitted.wrist_rotation[0],
                fitted.wrist_rotation[1],
                fitted.wrist_rotation[2],
                fitted.wrist_rotation[3],
            )
            .normalize();
            let pos = if result.hands.len() == 2 {
                // 双手居中归一化到原点附近
                let cx = 0.5 * (result.hands[0].hand_center[0] + result.hands[1].hand_center[0]);
                let cy = 0.5 * (result.hands[0].hand_center[1] + result.hands[1].hand_center[1]);
                let cz = 0.5 * (result.hands[0].hand_center[2] + result.hands[1].hand_center[2]);
                let rel = Vec3::new(
                    fitted.hand_center[0] - cx,
                    fitted.hand_center[1] - cy,
                    fitted.hand_center[2] - cz,
                );
                if fitted.side == CreativeHandSide::Left {
                    // Left hand mirrors X at root in build_single_hand_mesh
                    Vec3::new(-rel.x, rel.y, rel.z)
                } else {
                    rel
                }
            } else {
                Vec3::ZERO
            };
            let placement = HandWorldPlacement {
                position: pos,
                rotation: rot,
            };
            match fitted.side {
                CreativeHandSide::Right => {
                    self.right_angles = clamp_angles(&fitted.angles);
                    self.right_placement = Some(placement);
                    detected_sides.push(HandRefHandSide::Right);
                }
                CreativeHandSide::Left => {
                    self.left_angles = clamp_angles(&fitted.angles);
                    self.left_placement = Some(placement);
                    detected_sides.push(HandRefHandSide::Left);
                }
            }
        }

        state.subject = HandRefSubject::Hands;
        state.active_hand_preset_id = "photo_fit".to_string();
        if detected_sides.len() >= 2 {
            state.hands_mode = HandRefHandsMode::Both;
            state.edit_side = HandRefHandSide::Right;
        } else if let Some(side) = detected_sides.first().cloned() {
            state.hands_mode = HandRefHandsMode::Single;
            state.single_side = side.clone();
            state.edit_side = side;
        }
        self.sync_dof_sliders_to_state(state, locale);

        let priors_tag = match (result.used_pose_prior, result.used_order_model) {
            (true, true) => "（已启用外置先验+遮挡排序）",
            (true, false) => "（已启用外置姿态先验）",
            (false, true) => "（已启用外置遮挡排序）",
            (false, false) => "",
        };
        let msg = if detected_sides.len() >= 2 {
            format!("已识别双手姿态{priors_tag}")
        } else if detected_sides.first() == Some(&HandRefHandSide::Left) {
            format!("已识别左手姿态{priors_tag}")
        } else {
            format!("已识别右手姿态{priors_tag}")
        };
        Ok(msg)
    }

    // =========================================================================
    // 场景构建（工作台 + 浮窗快照）
    // =========================================================================

    pub fn build_hand_scene_meshes(
        &mut self,
        state: &HandRefState,
    ) -> Result<Vec<RenderMesh>, String> {
        let Some(ref mut bodies) = self.hand_bodies else {
            return Err(self
                .last_error
                .clone()
                .unwrap_or_else(|| "未加载 hand-right.glb 手部模型".to_string()));
        };
        let skin_tone = skin_tone_by_index(state.skin_tone_index);
        let cfg = HandSceneConfig {
            mode: to_creative_hands_mode(&state.hands_mode),
            single_side: to_creative_hand_side(&state.single_side),
            style: to_creative_hand_style(&state.hand_style),
            boniness: (state.boniness as f32).clamp(0.0, 1.0),
            right_angles: self.right_angles,
            left_angles: self.left_angles,
            right_placement: self.right_placement,
            left_placement: self.left_placement,
            skin_tone,
        };
        let out = build_hand_meshes(bodies, &cfg);
        self.last_hand_frame = out.primary_frame;
        self.last_framing_radius = out.framing_radius;
        Ok(out.meshes)
    }

    pub fn build_studio_render_scene(
        &mut self,
        state: &HandRefState,
        width: u32,
        height: u32,
        for_bake: bool,
    ) -> Result<HandRefRenderScene, String> {
        if !for_bake {
            self.set_studio_aspect(width, height);
        }
        let camera = self.camera_for(&state.subject);
        let light = build_light_from_state(state);
        let transparent_bg = if for_bake {
            !state.bake_include_bg
        } else {
            false
        };
        let shading = build_shading_from_state(state, transparent_bg);

        let (meshes, overlay) = match state.subject {
            HandRefSubject::Hands => (self.build_hand_scene_meshes(state)?, None),
            HandRefSubject::Upper | HandRefSubject::Lower => {
                let meshes = self.garment.build_render_meshes();
                let ov = if !for_bake && state.viewport_tool == HandRefViewportTool::FineTuneJoints
                {
                    Some(self.garment.build_gizmo_overlay(&camera, width, height))
                } else {
                    None
                };
                (meshes, ov)
            }
        };

        Ok(HandRefRenderScene {
            meshes,
            camera,
            light,
            shading,
            overlay,
        })
    }

    /// 基于当前工作台状态创建独立活体悬浮小窗场景快照。
    pub fn snapshot_card_scene(
        &mut self,
        card_id: String,
        state: &HandRefState,
        subject_override: Option<HandRefSubject>,
    ) -> Result<HandRefCardScene, String> {
        const CARD_DEFAULT_W: u32 = 340;
        const CARD_DEFAULT_H: u32 = 360;
        let card_aspect = CARD_DEFAULT_W as f32 / CARD_DEFAULT_H as f32;
        let subject = subject_override.unwrap_or_else(|| state.subject.clone());
        let fov = (state.camera_fov_deg as f32).clamp(8.0, 100.0);
        let light = build_light_from_state(state);
        let shading = build_shading_from_state(state, false);

        let (meshes, garment_archive, camera, default_camera) = match subject {
            HandRefSubject::Hands => {
                let meshes = self.build_hand_scene_meshes(state)?;
                let cam = self.camera_for(&subject);
                let def_cam = hitchcock_fov(&default_camera_for_subject(&subject), fov);
                (meshes, None, cam, def_cam)
            }
            HandRefSubject::Upper | HandRefSubject::Lower => {
                // 确保即使从未打开过工作台，也已完成 prepare_standing 稳态悬垂，并按小窗宽高比精准取景
                self.ensure_garment_synced_for_subject(&subject, state);
                let pts = self.garment.framing_points();
                let mut cam = self.camera_for(&subject);
                cam.fov_deg = fov;
                let mut def_cam = default_camera_for_subject(&subject);
                def_cam.fov_deg = fov;
                if !pts.is_empty() {
                    cam = fit_camera_to_points(&cam, &pts, card_aspect, DEFAULT_CAMERA_FILL);
                    def_cam =
                        fit_camera_to_points(&def_cam, &pts, card_aspect, DEFAULT_CAMERA_FILL);
                }
                (
                    self.garment.build_render_meshes(),
                    Some(self.garment.save_archive()),
                    cam,
                    def_cam,
                )
            }
        };

        Ok(HandRefCardScene {
            card_id,
            subject,
            shading_mode: state.shading_mode.clone(),
            camera,
            default_camera,
            zoom: 1.0,
            light,
            shading,
            skin_tone_index: state.skin_tone_index,
            bg_index: state.bg_index,
            notan_threshold: state.notan_threshold,
            toon_steps: state.toon_steps,
            line_width: state.line_width,
            line_threshold_deg: state.line_threshold_deg,
            line_shade: state.line_shade,
            light_preset_id: state.light_preset_id.clone(),
            viewport_width: CARD_DEFAULT_W,
            viewport_height: CARD_DEFAULT_H,
            hands_mode: state.hands_mode.clone(),
            single_side: state.single_side.clone(),
            edit_side: state.edit_side.clone(),
            hand_style: state.hand_style.clone(),
            boniness: state.boniness,
            active_hand_preset_id: state.active_hand_preset_id.clone(),
            right_angles: self.right_angles,
            left_angles: self.left_angles,
            right_placement: self.right_placement,
            left_placement: self.left_placement,
            garment_archive,
            meshes,
        })
    }

    /// 把悬浮小窗的状态回填到工作台（编辑视角、主体、着色、手势或服装存档）。
    pub fn restore_from_card_scene(
        &mut self,
        scene: &HandRefCardScene,
        state: &mut HandRefState,
        locale: &str,
    ) {
        state.subject = scene.subject.clone();
        state.shading_mode = scene.shading_mode.clone();
        state.skin_tone_index = scene.skin_tone_index;
        state.bg_index = scene.bg_index;
        state.notan_threshold = scene.notan_threshold;
        state.toon_steps = scene.toon_steps;
        state.line_width = scene.line_width;
        state.line_threshold_deg = scene.line_threshold_deg;
        state.line_shade = scene.line_shade;
        state.light_preset_id = scene.light_preset_id.clone();
        state.light_azimuth_deg = scene.light.azimuth_deg as f64;
        state.light_elevation_deg = scene.light.elevation_deg as f64;
        state.light_intensity = scene.light.intensity as f64;
        state.light_ambient = scene.light.ambient as f64;
        state.light_rim = scene.light.rim as f64;
        state.camera_fov_deg = scene.camera.fov_deg as f64;
        *self.camera_for_mut(&scene.subject) = scene.camera;

        match scene.subject {
            HandRefSubject::Hands => {
                state.hands_mode = scene.hands_mode.clone();
                state.single_side = scene.single_side.clone();
                state.edit_side = scene.edit_side.clone();
                state.hand_style = scene.hand_style.clone();
                state.boniness = scene.boniness;
                state.active_hand_preset_id = scene.active_hand_preset_id.clone();
                self.right_angles = scene.right_angles;
                self.left_angles = scene.left_angles;
                self.right_placement = scene.right_placement;
                self.left_placement = scene.left_placement;
                self.sync_dof_sliders_to_state(state, locale);
            }
            HandRefSubject::Upper | HandRefSubject::Lower => {
                if let Some(ref arch) = scene.garment_archive {
                    if self.garment.load_archive(arch).is_ok() {
                        self.sync_garment_to_state(state, locale);
                    }
                }
            }
        }
    }

    // =========================================================================
    // 归一化指针交互（PullCloth 拽布 / FineTuneJoints 关节弧线 Gizmo）
    // =========================================================================

    /// 返回 `true` 表示当前工具捕获并消费了本次指针事件；返回 `false` 时原生视口回退至 Orbit 旋转。
    pub fn handle_studio_pointer(
        &mut self,
        state: &HandRefState,
        width: u32,
        height: u32,
        phase: u32,
        u: f64,
        v: f64,
        _button: u32,
        _modifiers: u32,
    ) -> bool {
        if state.subject == HandRefSubject::Hands {
            return false;
        }
        let tool = to_creative_viewport_tool(&state.viewport_tool);
        if tool == ViewportToolMode::Orbit {
            return false;
        }
        let cam = self.camera_for(&state.subject);
        let w = width.max(1);
        let h = height.max(1);
        let px = (u.clamp(0.0, 1.0) as f32) * (w as f32);
        let py = (v.clamp(0.0, 1.0) as f32) * (h as f32);

        match tool {
            ViewportToolMode::PullCloth => match phase {
                0 => self.garment.begin_cloth_drag(&cam, w, h, px, py),
                1 => {
                    if self.garment.cloth_drag.is_some() {
                        self.garment.move_cloth_drag(&cam, w, h, px, py);
                        self.garment.step_frame(1.0 / 60.0);
                        true
                    } else {
                        false
                    }
                }
                2 | 3 => {
                    if self.garment.cloth_drag.is_some() {
                        self.garment.end_cloth_drag();
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            },
            ViewportToolMode::FineTuneJoints => match phase {
                0 => self.garment.begin_joint_drag(&cam, w, h, px, py).is_some(),
                1 => {
                    if self.garment.active_gizmo_drag.is_some() {
                        let moved = self.garment.move_joint_drag(&cam, w, h, px, py);
                        if moved {
                            self.garment.step_frame(1.0 / 60.0);
                        }
                        moved
                    } else {
                        false
                    }
                }
                2 | 3 => {
                    if self.garment.active_gizmo_drag.is_some() {
                        self.garment.end_joint_drag();
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            },
            ViewportToolMode::Orbit => false,
        }
    }

    // =========================================================================
    // 状态同步 helpers
    // =========================================================================

    pub fn active_edit_angles(&self, side: &HandRefHandSide) -> &HandAngles {
        match side {
            HandRefHandSide::Right => &self.right_angles,
            HandRefHandSide::Left => &self.left_angles,
        }
    }

    pub fn active_edit_angles_mut(&mut self, side: &HandRefHandSide) -> &mut HandAngles {
        match side {
            HandRefHandSide::Right => &mut self.right_angles,
            HandRefHandSide::Left => &mut self.left_angles,
        }
    }

    pub fn sync_dof_sliders_to_state(&self, state: &mut HandRefState, locale: &str) {
        let angles = self.active_edit_angles(&state.edit_side);
        state.hand_dof_sliders = build_dof_sliders(angles, locale);
    }

    pub fn sync_garment_to_state(&self, state: &mut HandRefState, locale: &str) {
        let cfg = self.garment.config;
        state.active_cloth_backend = self.garment.active_backend_name().to_string();
        state.upper_figure = from_creative_upper_figure(cfg.upper_figure);
        let proto_kind = from_creative_garment_kind(cfg.kind);
        if cfg.kind.is_upper() {
            state.upper_kind = proto_kind;
        } else {
            state.lower_kind = proto_kind;
        }
        state.shirt_fit = from_creative_shirt_fit(cfg.shirt_fit);
        state.shirt_sleeve = from_creative_shirt_sleeve(cfg.shirt_sleeve);
        state.shirt_unbuttoned_mask = (cfg.unbuttoned as i64) & ((1i64 << SHIRT_BUTTON_COUNT) - 1);
        state.pleated_length_cm = cfg.pleated_length_cm as f64;
        state.pleated_length_int = cfg.pleated_length_cm as i64;
        let stiff = (cfg.tuning.stiffness as f64).clamp(0.25, 4.0);
        state.fabric_stiffness = round_2dp(stiff);
        state.fabric_stiffness_log2 = round_2dp(stiff.log2());
        state.fabric_stiffness_label = format!("×{stiff:.2}");
        state.fabric_sharpness = round_2dp(cfg.tuning.sharpness as f64);
        state.fabric_sharpness_pct = ((cfg.tuning.sharpness as f64) * 100.0).round() as i64;
        state.wind_speed = round_2dp(self.garment.wind.speed as f64);
        state.wind_azimuth_deg = round_2dp(self.garment.wind.azimuth_deg as f64);
        state.wind_held = self.garment.wind.held;
        state.active_torso_preset_id = self.garment.preset_id.clone().unwrap_or_default();
        state.torso_presets = torso_preset_items_localized(cfg.kind.is_upper(), locale);
        state.selected_torso_joint = self.garment.selected_joint.map(|j| j as i64).unwrap_or(-1);
        state.torso_dof_sliders =
            build_torso_dof_sliders(&self.garment.angles, cfg.kind.is_upper(), locale);
        let names = self.list_cloth_archives(cfg.kind);
        state.suggested_archive_name = suggest_next_archive_name(cfg.kind, &names, locale);
        state.cloth_archives = names
            .iter()
            .map(|n| HandRefPresetItem {
                id: n.clone(),
                label: n.clone(),
            })
            .collect();
        state.cloth_archive_names = names;
    }

    // =========================================================================
    // 命名布形存档落盘（桌面端文件系统 / Web 端 bern::storage::Store）
    // =========================================================================

    pub fn list_cloth_archives(&self, kind: CreativeGarmentKind) -> Vec<String> {
        #[cfg(target_family = "wasm")]
        {
            let mut names: Vec<String> = self
                .wasm_archives
                .get(kind.id())
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            names.sort();
            names
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let dir = self.saves_dir.join(kind.id());
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return Vec::new();
            };
            let mut names = Vec::new();
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        names.push(stem.to_string());
                    }
                }
            }
            names.sort();
            names
        }
    }

    pub fn save_cloth_archive(&mut self, name: &str) -> Result<String, String> {
        let clean = sanitize_archive_name(name)?;
        let record = self.garment.save_archive();
        let kind_id = record.options.kind.id().to_string();

        #[cfg(target_family = "wasm")]
        {
            self.wasm_archives
                .entry(kind_id)
                .or_default()
                .insert(clean.clone(), record);
            save_wasm_archives_to_store(&self.wasm_archives);
            Ok(clean)
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let json = record
                .to_json()
                .map_err(|e| format!("序列化布形存档失败: {e}"))?;
            let dir = self.saves_dir.join(kind_id);
            std::fs::create_dir_all(&dir).map_err(|e| format!("创建存档目录失败: {e}"))?;
            let path = dir.join(format!("{clean}.json"));
            atomic_write_file(&path, json.as_bytes())?;
            Ok(clean)
        }
    }

    pub fn load_cloth_archive(&mut self, name: &str) -> Result<String, String> {
        let clean = sanitize_archive_name(name)?;
        let kind_id = self.garment.config.kind.id();

        #[cfg(target_family = "wasm")]
        let record = self
            .wasm_archives
            .get(kind_id)
            .and_then(|m| m.get(&clean))
            .cloned()
            .ok_or_else(|| format!("未找到布形存档「{clean}」"))?;

        #[cfg(not(target_family = "wasm"))]
        let record = {
            let path = self.saves_dir.join(kind_id).join(format!("{clean}.json"));
            let json = std::fs::read_to_string(&path)
                .map_err(|e| format!("读取布形存档「{clean}」失败: {e}"))?;
            ClothArchiveRecord::from_json(&json).map_err(|e| format!("解析布形存档失败: {e}"))?
        };

        self.garment
            .load_archive(&record)
            .map_err(|e| format!("加载布形存档失败: {e}"))?;
        Ok(clean)
    }

    pub fn delete_cloth_archive(&mut self, name: &str) -> Result<String, String> {
        let clean = sanitize_archive_name(name)?;
        let kind_id = self.garment.config.kind.id();

        #[cfg(target_family = "wasm")]
        {
            if let Some(map) = self.wasm_archives.get_mut(kind_id) {
                map.remove(&clean);
            }
            save_wasm_archives_to_store(&self.wasm_archives);
            Ok(clean)
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let path = self.saves_dir.join(kind_id).join(format!("{clean}.json"));
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| format!("删除布形存档失败: {e}"))?;
            }
            Ok(clean)
        }
    }
}

// =============================================================================
// 后台下载开源 MediaPipe hand_landmarker.task（Apache-2.0）
// =============================================================================

#[cfg(not(target_family = "wasm"))]
pub fn download_task_model_to_dir(
    models_dir: &Path,
    mut on_progress: impl FnMut(f64),
) -> Result<PathBuf, String> {
    use std::io::Read;

    std::fs::create_dir_all(models_dir).map_err(|e| format!("创建模型目录失败: {e}"))?;
    let agent = crate::plugin_store::shared_http_agent();
    let req = agent.get(HAND_LANDMARKER_DOWNLOAD_URL).header(
        "User-Agent",
        concat!("MisaRin2/", env!("CARGO_PKG_VERSION")),
    );
    let mut response = req
        .config()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .timeout_global(Some(std::time::Duration::from_secs(180)))
        .http_status_as_error(false)
        .https_only(true)
        .build()
        .call()
        .map_err(|e| format!("下载 hand_landmarker.task 失败: {e}"))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("下载失败：HTTP {status}"));
    }

    let total_bytes = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(7_820_000)
        .max(1);

    let mut body = response.body_mut().as_reader();
    let mut buf = Vec::with_capacity(total_bytes.min(32 * 1024 * 1024) as usize);
    let mut chunk = [0u8; 32 * 1024];
    let mut last_reported = -1.0f64;
    const MAX_TASK_BYTES: usize = 48 * 1024 * 1024;
    loop {
        let n = body
            .read(&mut chunk)
            .map_err(|e| format!("读取模型数据流失败: {e}"))?;
        if n == 0 {
            break;
        }
        if buf.len() + n > MAX_TASK_BYTES {
            return Err("下载的模型文件超出允许大小限制".to_string());
        }
        buf.extend_from_slice(&chunk[..n]);
        let prog = (buf.len() as f64 / total_bytes as f64).clamp(0.0, 0.99);
        if (prog - last_reported).abs() >= 0.02 {
            last_reported = prog;
            on_progress(prog);
        }
    }

    validate_task_bundle(&buf).map_err(|e| format!("下载的模型校验失败: {e}"))?;
    let target = models_dir.join("hand_landmarker.task");
    atomic_write_file(&target, &buf)?;
    on_progress(1.0);
    Ok(target)
}

#[cfg(not(target_family = "wasm"))]
fn atomic_write_file(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = target.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("写入临时文件失败: {e}"))?;
    if let Err(err) = std::fs::rename(&tmp, target) {
        // Windows fallback when target already exists
        let _ = std::fs::remove_file(target);
        std::fs::rename(&tmp, target).map_err(|e2| {
            let _ = std::fs::remove_file(&tmp);
            format!("保存文件失败: {err}; {e2}")
        })?;
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn file_len_mtime_sig(path: &Path) -> Option<u64> {
    let meta = std::fs::metadata(path).ok()?;
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some(len.wrapping_mul(1_000_003) ^ mtime)
}

#[cfg(target_family = "wasm")]
const WASM_HANDREF_ARCHIVES_KEY: &str = "handref_cloth_archives_v1";

#[cfg(target_family = "wasm")]
fn load_wasm_archives_from_store() -> HashMap<String, HashMap<String, ClothArchiveRecord>> {
    let store = bern::storage::Store::host();
    store
        .read(WASM_HANDREF_ARCHIVES_KEY)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[cfg(target_family = "wasm")]
fn save_wasm_archives_to_store(map: &HashMap<String, HashMap<String, ClothArchiveRecord>>) {
    if let Ok(bytes) = serde_json::to_vec(map) {
        let _ = bern::storage::Store::host().write(WASM_HANDREF_ARCHIVES_KEY, &bytes);
    }
}

fn sanitize_archive_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("存档名称不能为空".to_string());
    }
    let clean: String = trimmed
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let clean = clean.trim().trim_matches('.').to_string();
    if clean.is_empty() {
        return Err("存档名称包含非法字符".to_string());
    }
    Ok(clean)
}

// =============================================================================
// 默认状态、本地化清单与类型映射
// =============================================================================

#[inline]
pub fn round_2dp(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

pub fn default_camera_for_subject(subject: &HandRefSubject) -> HandRefCamera {
    // 对齐原版 `views.ts`: `torsoView('torso-34', 0.5, 0.15, 0.8)` 优雅三四分微俯视角
    let torso_34 = Vec3::new(0.5, 0.15, 0.8).normalize();
    match subject {
        HandRefSubject::Hands => HandRefCamera {
            eye: [0.22, 0.08, 0.34],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        },
        HandRefSubject::Upper => HandRefCamera {
            eye: (torso_34 * 1.10).to_array(),
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        },
        HandRefSubject::Lower => HandRefCamera {
            eye: (torso_34 * 1.38).to_array(),
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        },
    }
}

pub fn default_handref_state_localized(
    models_status: &HandRefModelsStatus,
    backend_name: &str,
    locale_tag: &str,
) -> HandRefState {
    let relaxed = preset_angles("relaxed").unwrap_or_else(rest_angles);
    let default_shirt = FabricParams::for_kind(CreativeGarmentKind::Shirt);
    HandRefState {
        model_loaded: false,
        active_card_id: String::new(),
        studio_viewport_revision: 0,
        studio_viewport_url: crate::mem_images::blank_placeholder(),
        active_cloth_backend: backend_name.to_string(),
        subject: HandRefSubject::Hands,
        viewport_tool: HandRefViewportTool::Orbit,
        busy_status: String::new(),
        error_message: String::new(),
        hands_mode: HandRefHandsMode::Single,
        single_side: HandRefHandSide::Right,
        edit_side: HandRefHandSide::Right,
        hand_style: HandRefHandStyle::Realistic,
        boniness: 0.3,
        active_hand_preset_id: "relaxed".to_string(),
        hand_presets: hand_preset_items_localized(locale_tag),
        hand_dof_sliders: build_dof_sliders(&relaxed, locale_tag),
        models_dir: models_status.models_dir.clone(),
        has_task_model: models_status.has_task_model,
        has_pose_prior: models_status.has_pose_prior,
        has_order_model: models_status.has_order_model,
        downloading_model: false,
        download_progress: 0.0,
        photo_fitting: false,
        photo_status: String::new(),
        upper_figure: HandRefUpperFigure::Male,
        upper_kind: HandRefGarmentKind::Shirt,
        lower_kind: HandRefGarmentKind::Pleated,
        shirt_fit: HandRefShirtFit::Regular,
        shirt_sleeve: HandRefShirtSleeve::Long,
        shirt_unbuttoned_mask: 0,
        pleated_length_cm: PLEATED_LENGTH_DEFAULT_CM as f64,
        pleated_length_int: PLEATED_LENGTH_DEFAULT_CM as i64,
        fabric_stiffness: 1.0,
        fabric_stiffness_log2: 0.0,
        fabric_stiffness_label: "×1.00".to_string(),
        fabric_sharpness: round_2dp(default_shirt.sharpness as f64),
        fabric_sharpness_pct: ((default_shirt.sharpness as f64) * 100.0).round() as i64,
        wind_speed: 0.0,
        wind_azimuth_deg: 0.0,
        wind_held: false,
        active_torso_preset_id: "stand".to_string(),
        torso_presets: torso_preset_items_localized(true, locale_tag),
        selected_torso_joint: -1,
        torso_dof_sliders: build_torso_dof_sliders(
            &misa_rin_creative::handref::garment::torso::rest_torso_angles(),
            true,
            locale_tag,
        ),
        cloth_archive_names: Vec::new(),
        cloth_archives: Vec::new(),
        suggested_archive_name: suggest_next_archive_name(
            CreativeGarmentKind::Shirt,
            &[],
            locale_tag,
        ),
        cloth_archive_status: String::new(),
        cloth_sim_running: true,
        shading_mode: HandRefShadingMode::Skin,
        skin_tone_index: 0,
        bg_index: 0,
        notan_threshold: 0.35,
        toon_steps: 2,
        line_width: 1.5,
        line_threshold_deg: 12.0,
        line_shade: false,
        light_preset_id: "rembrandt".to_string(),
        light_azimuth_deg: -45.0,
        light_elevation_deg: 40.0,
        light_intensity: 2.6,
        light_ambient: 0.5,
        light_rim: 0.2,
        camera_fov_deg: 35.0,
        bake_resolution: HandRefBakeResolution::R1024,
        // A1 硬性默认：透明底！
        bake_include_bg: false,
    }
}

pub fn hand_preset_items_localized(locale_tag: &str) -> Vec<HandRefPresetItem> {
    let is_en = crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En;
    HAND_PRESETS
        .iter()
        .map(|p| HandRefPresetItem {
            id: p.id.to_string(),
            label: if is_en {
                p.name_en.to_string()
            } else {
                p.name_zh.to_string()
            },
        })
        .collect()
}

pub fn torso_preset_items_localized(is_upper: bool, locale_tag: &str) -> Vec<HandRefPresetItem> {
    let ids: &[&str] = if is_upper {
        &UPPER_PRESET_IDS
    } else {
        &LOWER_PRESET_IDS
    };
    ids.iter()
        .map(|&id| HandRefPresetItem {
            id: id.to_string(),
            label: crate::i18n::handref_torso_preset_name(id, locale_tag).to_string(),
        })
        .collect()
}

pub fn suggest_next_archive_name(
    kind: CreativeGarmentKind,
    existing: &[String],
    locale_tag: &str,
) -> String {
    let is_en = crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En;
    let prefix = match (kind, is_en) {
        (CreativeGarmentKind::Shirt, false) => "衬衫",
        (CreativeGarmentKind::Shirt, true) => "Shirt",
        (CreativeGarmentKind::Coat, false) => "大衣",
        (CreativeGarmentKind::Coat, true) => "Coat",
        (CreativeGarmentKind::Down, false) => "羽绒服",
        (CreativeGarmentKind::Down, true) => "Down",
        (CreativeGarmentKind::Pleated, false) => "百褶裙",
        (CreativeGarmentKind::Pleated, true) => "Pleated",
        (CreativeGarmentKind::Skirt, false) => "长裙",
        (CreativeGarmentKind::Skirt, true) => "Skirt",
        (CreativeGarmentKind::Trousers, false) => "西裤",
        (CreativeGarmentKind::Trousers, true) => "Trousers",
    };
    for n in 1..=999 {
        let candidate = format!("{prefix} {n}");
        if !existing.iter().any(|e| e == &candidate) {
            return candidate;
        }
    }
    format!("{prefix} 1")
}

pub fn build_dof_sliders(angles: &HandAngles, locale_tag: &str) -> Vec<HandRefDofSlider> {
    let is_en = crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En;
    let mut out = Vec::with_capacity(HAND_ANGLE_COUNT);
    for spec in &HAND_DOF_SPECS {
        let deg = angles[spec.index].to_degrees() as f64;
        out.push(HandRefDofSlider {
            index: spec.index as i64,
            finger: if is_en {
                spec.finger_en.to_string()
            } else {
                spec.finger_zh.to_string()
            },
            joint_id: spec.joint_en.to_ascii_lowercase(),
            joint_label: if is_en {
                spec.joint_en.to_string()
            } else {
                spec.joint_zh.to_string()
            },
            dof_label: if is_en {
                spec.dof_en.to_string()
            } else {
                spec.dof_zh.to_string()
            },
            label: if is_en {
                spec.label_en.to_string()
            } else {
                spec.label_zh.to_string()
            },
            min_deg: spec.min_deg as f64,
            max_deg: spec.max_deg as f64,
            value_deg: round_2dp(deg),
            value_deg_int: deg.round() as i64,
        });
    }
    out
}

pub fn build_torso_dof_sliders(
    angles: &[f32; misa_rin_creative::handref::TORSO_ANGLE_COUNT],
    is_upper: bool,
    locale_tag: &str,
) -> Vec<HandRefTorsoDofSlider> {
    use misa_rin_creative::handref::garment::torso::{TORSO_DOFS, TORSO_JOINTS};
    let is_en = crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En;
    let mut out = Vec::new();
    for (idx, dof) in TORSO_DOFS.iter().enumerate() {
        let j = dof.joint;
        let j_upper = matches!(j, 1..=8);
        let j_lower = matches!(j, 0 | 9..=16);
        if (is_upper && !j_upper) || (!is_upper && !j_lower) {
            continue;
        }
        let jname = TORSO_JOINTS.get(j).copied().unwrap_or("joint");
        let (part_id, part_zh, part_en) = if j <= 2 {
            ("trunk", "躯干", "Trunk")
        } else if j <= 5 {
            ("arm-right", "右臂", "Right Arm")
        } else if j <= 8 {
            ("arm-left", "左臂", "Left Arm")
        } else if j <= 12 {
            ("leg-right", "右腿", "Right Leg")
        } else {
            ("leg-left", "左腿", "Left Leg")
        };
        let (joint_zh, joint_en) = match jname {
            "pelvis" => ("骨盆", "Pelvis"),
            "chest" => ("胸椎", "Chest"),
            "neck" => ("颈部", "Neck"),
            s if s.starts_with("shoulder") => ("肩", "Shoulder"),
            s if s.starts_with("elbow") => ("肘", "Elbow"),
            s if s.starts_with("wrist") => ("腕", "Wrist"),
            s if s.starts_with("hip") => ("髋", "Hip"),
            s if s.starts_with("knee") => ("膝", "Knee"),
            s if s.starts_with("ankle") => ("踝", "Ankle"),
            _ => (jname, jname),
        };
        let (dof_zh, dof_en) = match dof.key {
            "flexion" | "tilt" => ("前后俯仰", "Tilt"),
            "lateral" | "lean" => ("侧倾", "Lean"),
            "rotation" | "turn" | "twist" => ("扭转", "Twist"),
            "forward" => ("前摆", "Forward"),
            "sideways" => ("侧抬", "Sideways"),
            "bend" => ("弯曲", "Bend"),
            _ => (dof.key, dof.key),
        };
        let deg = angles[idx].to_degrees() as f64;
        out.push(HandRefTorsoDofSlider {
            index: idx as i64,
            part_id: part_id.to_string(),
            part_label: (if is_en { part_en } else { part_zh }).to_string(),
            joint_index: j as i64,
            joint_label: (if is_en { joint_en } else { joint_zh }).to_string(),
            label: (if is_en { dof_en } else { dof_zh }).to_string(),
            min_deg: round_2dp(dof.min_deg as f64),
            max_deg: round_2dp(dof.max_deg as f64),
            value_deg: round_2dp(deg),
            value_deg_int: deg.round() as i64,
        });
    }
    out
}

pub fn next_shading_mode(mode: &HandRefShadingMode) -> HandRefShadingMode {
    match mode {
        HandRefShadingMode::Skin => HandRefShadingMode::Notan,
        HandRefShadingMode::Notan => HandRefShadingMode::LineArt,
        HandRefShadingMode::LineArt => HandRefShadingMode::Skin,
    }
}

pub fn bake_resolution_px(res: &HandRefBakeResolution) -> (u32, u32) {
    match res {
        HandRefBakeResolution::R512 => (512, 512),
        HandRefBakeResolution::R1024 => (1024, 1024),
        HandRefBakeResolution::R2048 => (2048, 2048),
    }
}

pub fn skin_tone_by_index(index: i64) -> [f32; 3] {
    let idx = index.clamp(0, (HANDREF_SKIN_TONES.len() - 1) as i64) as usize;
    HANDREF_SKIN_TONES[idx]
}

pub fn background_by_index(index: i64) -> [f32; 3] {
    let idx = index.clamp(0, (HANDREF_BACKGROUNDS.len() - 1) as i64) as usize;
    HANDREF_BACKGROUNDS[idx]
}

pub fn build_shading_from_state(state: &HandRefState, transparent_bg: bool) -> HandRefShading {
    HandRefShading {
        mode: to_creative_shading_mode(&state.shading_mode),
        skin_tone: skin_tone_by_index(state.skin_tone_index),
        notan_threshold: (state.notan_threshold as f32).clamp(0.05, 0.95),
        toon_steps: state.toon_steps.clamp(2, 4) as u8,
        line_width: (state.line_width as f32).clamp(0.5, 4.0),
        line_threshold_deg: (state.line_threshold_deg as f32).clamp(2.0, 45.0),
        line_shade: state.line_shade,
        background: background_by_index(state.bg_index),
        transparent_bg,
    }
}

pub fn build_light_from_state(state: &HandRefState) -> HandRefLight {
    HandRefLight {
        azimuth_deg: state.light_azimuth_deg as f32,
        elevation_deg: state.light_elevation_deg as f32,
        intensity: (state.light_intensity as f32).clamp(0.2, 6.0),
        ambient: (state.light_ambient as f32).clamp(0.0, 2.0),
        rim: (state.light_rim as f32).clamp(0.0, 2.5),
    }
}

pub fn parse_subject_str(s: &str) -> Option<HandRefSubject> {
    match s.trim().to_ascii_lowercase().as_str() {
        "hands" | "hand" => Some(HandRefSubject::Hands),
        "upper" | "top" | "shirt" | "coat" | "down" => Some(HandRefSubject::Upper),
        "lower" | "bottom" | "skirt" | "pleated" | "trousers" => Some(HandRefSubject::Lower),
        _ => None,
    }
}

pub fn to_creative_subject(s: &HandRefSubject) -> CreativeSubject {
    match s {
        HandRefSubject::Hands => CreativeSubject::Hands,
        HandRefSubject::Upper => CreativeSubject::Upper,
        HandRefSubject::Lower => CreativeSubject::Lower,
    }
}

pub fn to_creative_hands_mode(m: &HandRefHandsMode) -> CreativeHandsMode {
    match m {
        HandRefHandsMode::Single => CreativeHandsMode::Single,
        HandRefHandsMode::Both => CreativeHandsMode::Both,
    }
}

pub fn to_creative_hand_side(s: &HandRefHandSide) -> CreativeHandSide {
    match s {
        HandRefHandSide::Left => CreativeHandSide::Left,
        HandRefHandSide::Right => CreativeHandSide::Right,
    }
}

pub fn to_creative_hand_style(s: &HandRefHandStyle) -> CreativeHandStyle {
    match s {
        HandRefHandStyle::Realistic => CreativeHandStyle::Realistic,
        HandRefHandStyle::Doll => CreativeHandStyle::Doll,
        HandRefHandStyle::Planar => CreativeHandStyle::Planar,
    }
}

pub fn to_creative_shading_mode(m: &HandRefShadingMode) -> CreativeShadingMode {
    match m {
        HandRefShadingMode::Skin => CreativeShadingMode::Skin,
        HandRefShadingMode::Notan => CreativeShadingMode::Notan,
        HandRefShadingMode::LineArt => CreativeShadingMode::LineArt,
    }
}

pub fn to_creative_upper_figure(f: &HandRefUpperFigure) -> CreativeUpperFigure {
    match f {
        HandRefUpperFigure::Male => CreativeUpperFigure::Male,
        HandRefUpperFigure::Female => CreativeUpperFigure::Female,
    }
}

pub fn from_creative_upper_figure(f: CreativeUpperFigure) -> HandRefUpperFigure {
    match f {
        CreativeUpperFigure::Male => HandRefUpperFigure::Male,
        CreativeUpperFigure::Female => HandRefUpperFigure::Female,
    }
}

pub fn to_creative_garment_kind(k: &HandRefGarmentKind) -> CreativeGarmentKind {
    match k {
        HandRefGarmentKind::Shirt => CreativeGarmentKind::Shirt,
        HandRefGarmentKind::Coat => CreativeGarmentKind::Coat,
        HandRefGarmentKind::Down => CreativeGarmentKind::Down,
        HandRefGarmentKind::Pleated => CreativeGarmentKind::Pleated,
        HandRefGarmentKind::Skirt => CreativeGarmentKind::Skirt,
        HandRefGarmentKind::Trousers => CreativeGarmentKind::Trousers,
    }
}

pub fn from_creative_garment_kind(k: CreativeGarmentKind) -> HandRefGarmentKind {
    match k {
        CreativeGarmentKind::Shirt => HandRefGarmentKind::Shirt,
        CreativeGarmentKind::Coat => HandRefGarmentKind::Coat,
        CreativeGarmentKind::Down => HandRefGarmentKind::Down,
        CreativeGarmentKind::Pleated => HandRefGarmentKind::Pleated,
        CreativeGarmentKind::Skirt => HandRefGarmentKind::Skirt,
        CreativeGarmentKind::Trousers => HandRefGarmentKind::Trousers,
    }
}

pub fn to_creative_shirt_fit(f: &HandRefShirtFit) -> CreativeShirtFit {
    match f {
        HandRefShirtFit::Slim => CreativeShirtFit::Slim,
        HandRefShirtFit::Regular => CreativeShirtFit::Regular,
        HandRefShirtFit::Loose => CreativeShirtFit::Loose,
    }
}

pub fn from_creative_shirt_fit(f: CreativeShirtFit) -> HandRefShirtFit {
    match f {
        CreativeShirtFit::Slim => HandRefShirtFit::Slim,
        CreativeShirtFit::Regular => HandRefShirtFit::Regular,
        CreativeShirtFit::Loose => HandRefShirtFit::Loose,
    }
}

pub fn to_creative_shirt_sleeve(s: &HandRefShirtSleeve) -> CreativeShirtSleeve {
    match s {
        HandRefShirtSleeve::Long => CreativeShirtSleeve::Long,
        HandRefShirtSleeve::Short => CreativeShirtSleeve::Short,
    }
}

pub fn from_creative_shirt_sleeve(s: CreativeShirtSleeve) -> HandRefShirtSleeve {
    match s {
        CreativeShirtSleeve::Long => HandRefShirtSleeve::Long,
        CreativeShirtSleeve::Short => HandRefShirtSleeve::Short,
    }
}

pub fn to_creative_viewport_tool(t: &HandRefViewportTool) -> ViewportToolMode {
    match t {
        HandRefViewportTool::Orbit => ViewportToolMode::Orbit,
        HandRefViewportTool::PullCloth => ViewportToolMode::PullCloth,
        HandRefViewportTool::FineTuneJoints => ViewportToolMode::FineTuneJoints,
    }
}

pub fn apply_light_preset_to_state(state: &mut HandRefState, preset_id: &str) -> bool {
    let Some(preset) = light_preset_by_id(preset_id) else {
        return false;
    };
    state.light_preset_id = preset.id.to_string();
    state.light_azimuth_deg = preset.azimuth_deg as f64;
    state.light_elevation_deg = preset.elevation_deg as f64;
    state.light_rim = preset.rim as f64;
    true
}

pub fn clamp_pleated_length_cm(cm: f64) -> u32 {
    (cm.round() as i64).clamp(PLEATED_LENGTH_MIN_CM as i64, PLEATED_LENGTH_MAX_CM as i64) as u32
}

pub fn build_wind_config(speed: f64, azimuth_deg: f64, held: bool) -> WindConfig {
    WindConfig {
        speed: (speed as f32).clamp(0.0, 6.0),
        azimuth_deg: azimuth_deg as f32,
        held,
    }
}

pub fn build_fabric_tuning(stiffness: f64, sharpness: f64) -> FabricTuning {
    FabricTuning {
        stiffness: (stiffness as f32).clamp(0.25, 4.0),
        sharpness: (sharpness as f32).clamp(0.0, 1.0),
    }
}
