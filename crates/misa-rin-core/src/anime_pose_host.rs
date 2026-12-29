//! 二次元人偶与打光参考插件（`anime-pose-3d`）宿主状态、IK/FK 历史栈、参考图 AI 识姿模型管理、
//! 自定义姿势持久化与渲染桥接。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use misa_rin_creative::{
    ANIME_BONE_DOF_SPECS, ANIME_POSE_BONE_NAMES, AnimeBodyShapeParams, AnimeCameraPreset,
    AnimeCustomPose, AnimeHandPose, AnimeLightingPreset, AnimeLimbKind, AnimePoseAsset,
    AnimePoseGizmoOverlay, AnimePoseInteractiveState, AnimePoseRenderParams, AnimeRenderMode,
    BUILTIN_ANIME_BUST_PRESETS, BUILTIN_ANIME_HAND_POSES, BUILTIN_ANIME_POSES,
    compute_limb_pole_angle_deg, find_builtin_bust_preset, find_builtin_hand_pose,
    find_builtin_pose, render_anime_pose_rgba,
};
#[cfg(not(target_family = "wasm"))]
use misa_rin_creative::{
    AnimePosePhotoEngine, POSE_LANDMARKER_FULL_DOWNLOAD_URL, handref::photo_pose::PhotoPoseEngine,
    validate_pose_task_bundle,
};
use misa_rin_protocol::misarin::{
    AnimeBodyMorphSlider, AnimeHandPoseState, AnimePoseBakeResolution, AnimePoseCameraPreset,
    AnimePoseLightingPreset, AnimePosePresetInfo, AnimePoseRenderMode, AnimePoseState,
};
use serde::{Deserialize, Serialize};

pub const ANIME_POSE_PLUGIN_ID: &str = "anime-pose-3d";
pub const ANIME_POSE_STUDIO_VIEWPORT_ID: &str = "anime_pose:studio";
pub const ANIME_POSE_UNDO_LIMIT: usize = 64;

#[cfg(not(target_family = "wasm"))]
const POSE_MODEL_CANDIDATES: &[&str] = &[
    "pose_landmarker_full.task",
    "pose_landmarker_full.task.gzip",
    "pose_landmarker.task",
    "pose_landmarker.task.gzip",
    "pose_landmarker_lite.task",
    "pose_landmarker_lite.task.gzip",
];

#[cfg(not(target_family = "wasm"))]
const HAND_MODEL_CANDIDATES: &[&str] = &["hand_landmarker.task", "hand_landmarker.task.gzip"];

/// 规范化滑块两位小数精度，消除 `f32 -> f64` 转换或步进累加产生的二进制尾差。
#[inline]
pub fn round_slider_2dp(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

#[inline]
pub fn round_deg_1dp(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedAnimeCustomPose {
    pub id: String,
    pub name: String,
    pub pose: AnimeCustomPose,
}

#[derive(Debug, Clone)]
pub struct AnimePoseCardScene {
    pub card_id: String,
    pub pose_id: String,
    pub custom_pose: Option<AnimeCustomPose>,
    pub camera_preset: AnimePoseCameraPreset,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub roll_deg: f64,
    pub zoom: f64,
    pub base_distance: f64,
    pub target_x: f64,
    pub target_y: f64,
    pub target_z: f64,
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
            custom_pose: None,
            camera_preset: AnimePoseCameraPreset::FrontFull,
            yaw_deg: yaw as f64,
            pitch_deg: pitch as f64,
            roll_deg: 0.0,
            zoom: 1.0,
            base_distance: dist as f64,
            target_x: 0.0,
            target_y: ty as f64,
            target_z: 0.0,
            fov_deg: fov as f64,
            viewport_width: 340,
            viewport_height: 360,
        }
    }
}

impl AnimePoseCardScene {
    // (yaw, pitch, distance, target_y, fov)，与 AnimeCameraPreset::default_camera 一致。
    const SEATED_FRONT: (f32, f32, f32, f32, f32) = (0.0, -8.0, 2.05, 0.37, 34.0);

    pub(crate) fn reset_camera(&mut self) {
        let preset = to_creative_camera_preset(&self.camera_preset);
        // 自定义姿势、撤销和重做都可能保留旧 ID，按实际骨盆高度选择坐姿取景。
        let seated = self
            .custom_pose
            .as_ref()
            .is_some_and(|p| p.hips_offset[1] < -0.5);
        let (yaw, pitch, dist, ty, fov) = if preset == AnimeCameraPreset::FrontFull && seated {
            Self::SEATED_FRONT
        } else {
            preset.default_camera()
        };
        self.yaw_deg = yaw as f64;
        self.pitch_deg = pitch as f64;
        self.roll_deg = 0.0;
        self.zoom = 1.0;
        self.base_distance = dist as f64;
        self.target_x = 0.0;
        self.target_y = ty as f64;
        self.target_z = 0.0;
        self.fov_deg = fov as f64;
    }

    pub(crate) fn reframe_if_default(&mut self) {
        // 仅跟随未经用户旋转、缩放或平移的全身机位，工作台和每张卡片独立判断。
        if self.camera_preset != AnimePoseCameraPreset::FrontFull
            || self.roll_deg != 0.0
            || self.zoom != 1.0
            || self.target_x != 0.0
            || self.target_z != 0.0
        {
            return;
        }
        let current = [
            self.yaw_deg,
            self.pitch_deg,
            self.base_distance,
            self.target_y,
            self.fov_deg,
        ];
        let standing = AnimeCameraPreset::FrontFull.default_camera();
        if [standing, Self::SEATED_FRONT]
            .into_iter()
            .any(|(yaw, pitch, d, y, fov)| current == [yaw, pitch, d, y, fov].map(f64::from))
        {
            self.reset_camera();
        }
    }
}

pub struct AnimePoseHost {
    asset: Option<Arc<AnimePoseAsset>>,
    last_error: Option<String>,
    pub current_pose: AnimeCustomPose,
    pub undo_stack: Vec<AnimeCustomPose>,
    pub redo_stack: Vec<AnimeCustomPose>,
    pub drag_start_pose: Option<AnimeCustomPose>,
    pub macro_base_pose: Option<AnimeCustomPose>,
    pub interactive: AnimePoseInteractiveState,
    pub custom_poses: Vec<SavedAnimeCustomPose>,
    pub ref_image: Option<(Arc<Vec<u8>>, u32, u32)>,
    models_dir: Option<PathBuf>,
    handref_models_dir: Option<PathBuf>,
    poses_file: Option<PathBuf>,
    #[cfg(not(target_family = "wasm"))]
    cached_pose_engine: Option<(Option<(u64, u64)>, Arc<AnimePosePhotoEngine>)>,
    #[cfg(not(target_family = "wasm"))]
    cached_hand_engine: Option<(
        (Option<(u64, u64)>, Option<(u64, u64)>, Option<(u64, u64)>),
        Arc<PhotoPoseEngine>,
    )>,
}

impl Default for AnimePoseHost {
    fn default() -> Self {
        Self {
            asset: None,
            last_error: None,
            current_pose: AnimeCustomPose::from_builtin("stand_natural"),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            drag_start_pose: None,
            macro_base_pose: None,
            interactive: AnimePoseInteractiveState::new(),
            custom_poses: Vec::new(),
            ref_image: None,
            models_dir: None,
            handref_models_dir: None,
            poses_file: None,
            #[cfg(not(target_family = "wasm"))]
            cached_pose_engine: None,
            #[cfg(not(target_family = "wasm"))]
            cached_hand_engine: None,
        }
    }
}

impl AnimePoseHost {
    pub fn new(user_data_dir: &Path) -> Self {
        let mut host = Self::default();
        host.configure_user_data_dir(user_data_dir);
        host
    }

    pub fn configure_user_data_dir(&mut self, user_data_dir: &Path) {
        let base = user_data_dir.join("plugins").join("anime_pose");
        self.models_dir = Some(base.join("models"));
        self.handref_models_dir =
            Some(user_data_dir.join("plugins").join("handref").join("models"));
        let poses_path = base.join("poses").join("custom_poses.json");
        if self.poses_file.as_ref() != Some(&poses_path) {
            self.poses_file = Some(poses_path);
            self.reload_custom_poses_from_disk();
        }
    }

    pub fn load_plugin_assets(
        &mut self,
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) {
        let (glb_bytes, meta_bytes) = Self::find_asset_bytes(plugin_assets_dir, plugin_assets_vfs);
        let Some(glb) = glb_bytes else {
            self.asset = None;
            self.last_error = Some("未找到 anime_female_6head.glb 模型资产".to_string());
            return;
        };
        match AnimePoseAsset::from_glb_bytes(&glb, meta_bytes.as_deref()) {
            Ok(asset) => {
                log::info!(
                    "[anime_pose_host] Loaded GLB asset: verts={}, morphs={}",
                    asset.vertex_count(),
                    asset.morph_count()
                );
                self.asset = Some(Arc::new(asset));
                self.last_error = None;
            }
            Err(err) => {
                log::warn!("[anime_pose_host] Failed to parse GLB asset: {err}");
                self.asset = None;
                self.last_error = Some(err.to_string());
            }
        }
    }

    pub fn load_with_plugin_assets(
        plugin_assets_dir: Option<&Path>,
        plugin_assets_vfs: Option<&HashMap<String, Vec<u8>>>,
    ) -> Self {
        let mut host = Self::default();
        host.load_plugin_assets(plugin_assets_dir, plugin_assets_vfs);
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

        if let Some(vfs) = plugin_assets_vfs {
            let glb = glb_candidates.iter().find_map(|k| vfs.get(*k).cloned());
            if glb.is_some() {
                let meta = meta_candidates.iter().find_map(|k| vfs.get(*k).cloned());
                return (glb, meta);
            }
        }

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

    pub fn models_dir(&self) -> Option<&Path> {
        self.models_dir.as_deref()
    }

    // =========================================================================
    // 64 步独立 Undo / Redo 历史栈与宏基线管理
    // =========================================================================

    pub fn record_undo_snapshot(&mut self, before: AnimeCustomPose) {
        if self.undo_stack.last() == Some(&before) {
            self.redo_stack.clear();
            return;
        }
        if self.undo_stack.len() >= ANIME_POSE_UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(before);
        self.redo_stack.clear();
    }

    pub fn push_current_to_undo(&mut self) {
        let snap = self.current_pose.clone();
        self.record_undo_snapshot(snap);
    }

    pub fn undo_pose(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let cur = std::mem::replace(&mut self.current_pose, prev);
        if self.redo_stack.len() >= ANIME_POSE_UNDO_LIMIT {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(cur);
        self.macro_base_pose = None;
        true
    }

    pub fn redo_pose(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let cur = std::mem::replace(&mut self.current_pose, next);
        if self.undo_stack.len() >= ANIME_POSE_UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(cur);
        self.macro_base_pose = None;
        true
    }

    pub fn reset_macro_sliders(&mut self, st: &mut AnimePoseState) {
        self.macro_base_pose = None;
        st.macro_contrapposto = 0.0;
        st.macro_torso_arch = 0.0;
    }

    // =========================================================================
    // 自定义收藏姿势库持久化 (<user_data_dir>/plugins/anime_pose/poses/custom_poses.json)
    // =========================================================================

    pub fn reload_custom_poses_from_disk(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(ref path) = self.poses_file else {
                return;
            };
            let Ok(bytes) = std::fs::read(path) else {
                return;
            };
            if let Ok(mut list) = serde_json::from_slice::<Vec<SavedAnimeCustomPose>>(&bytes) {
                for item in &mut list {
                    item.pose.clamp_all();
                }
                self.custom_poses = list;
            }
        }
    }

    fn persist_custom_poses_to_disk(&self) -> Result<(), String> {
        #[cfg(target_family = "wasm")]
        {
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(ref path) = self.poses_file else {
                return Ok(());
            };
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建姿势存档目录失败: {e}"))?;
            }
            let bytes = serde_json::to_vec_pretty(&self.custom_poses)
                .map_err(|e| format!("序列化自定义姿势失败: {e}"))?;
            atomic_write_file(path, &bytes)
        }
    }

    pub fn custom_pose_infos(&self) -> Vec<AnimePosePresetInfo> {
        self.custom_poses
            .iter()
            .map(|p| AnimePosePresetInfo {
                id: p.id.clone(),
                label: p.name.clone(),
            })
            .collect()
    }

    pub fn save_custom_pose(&mut self, raw_name: &str) -> Result<SavedAnimeCustomPose, String> {
        let trimmed = raw_name.trim();
        let name = if trimmed.is_empty() {
            format!("自定义姿势 {}", self.custom_poses.len() + 1)
        } else {
            trimmed.chars().take(40).collect::<String>()
        };
        let mut pose = self.current_pose.clone();
        pose.clamp_all();

        if let Some(existing) = self.custom_poses.iter_mut().find(|p| p.name == name) {
            existing.pose = pose;
            let saved = existing.clone();
            self.persist_custom_poses_to_disk()?;
            return Ok(saved);
        }

        #[cfg(not(target_family = "wasm"))]
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        #[cfg(target_family = "wasm")]
        let ts = crate::clock::now_monotonic_ms().max(0.0) as u128;
        let id = format!("custom_{ts}_{}", self.custom_poses.len() + 1);
        let entry = SavedAnimeCustomPose { id, name, pose };
        self.custom_poses.push(entry.clone());
        self.persist_custom_poses_to_disk()?;
        Ok(entry)
    }

    pub fn find_custom_pose(&self, id: &str) -> Option<&SavedAnimeCustomPose> {
        let trimmed = id.trim();
        self.custom_poses.iter().find(|p| p.id == trimmed)
    }

    pub fn delete_custom_pose(&mut self, id: &str) -> Result<bool, String> {
        let trimmed = id.trim();
        let prev = self.custom_poses.len();
        self.custom_poses.retain(|p| p.id != trimmed);
        if self.custom_poses.len() == prev {
            return Ok(false);
        }
        self.persist_custom_poses_to_disk()?;
        Ok(true)
    }

    // =========================================================================
    // 外置 AI 识姿模型扫描、导入与手部联合引擎加载
    // =========================================================================

    pub fn find_pose_model_path(&self) -> Option<PathBuf> {
        #[cfg(target_family = "wasm")]
        {
            None
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let dir = self.models_dir.as_ref()?;
            POSE_MODEL_CANDIDATES
                .iter()
                .map(|name| dir.join(name))
                .find(|p| p.is_file())
        }
    }

    pub fn find_linked_hand_model_and_dir(&self) -> Option<(PathBuf, PathBuf)> {
        #[cfg(target_family = "wasm")]
        {
            None
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let candidate_dirs = [self.handref_models_dir.as_ref(), self.models_dir.as_ref()];
            for dir_opt in candidate_dirs.into_iter().flatten() {
                for name in HAND_MODEL_CANDIDATES {
                    let p = dir_opt.join(name);
                    if p.is_file() {
                        return Some((p, dir_opt.clone()));
                    }
                }
            }
            None
        }
    }

    pub fn import_pose_model_bytes(&mut self, bytes: &[u8]) -> Result<PathBuf, String> {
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
            let dir = self
                .models_dir
                .clone()
                .ok_or_else(|| "模型目录尚未初始化".to_string())?;
            validate_pose_task_bundle(bytes).map_err(|e| {
                format!("模型校验失败（需为 MediaPipe pose_landmarker_*.task）: {e}")
            })?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("创建模型目录失败: {e}"))?;
            let dst = dir.join("pose_landmarker_full.task");
            atomic_write_file(&dst, bytes)?;
            self.cached_pose_engine = None;
            Ok(dst)
        }
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn load_or_get_pose_and_hand_engines(
        &mut self,
    ) -> Result<(Arc<AnimePosePhotoEngine>, Option<Arc<PhotoPoseEngine>>), String> {
        let pose_path = self.find_pose_model_path().ok_or_else(|| {
            "未找到 pose_landmarker_full.task 模型，请先下载或导入识姿模型".to_string()
        })?;
        let pose_sig = file_len_mtime_sig(&pose_path);
        let pose_engine = match self.cached_pose_engine.as_ref() {
            Some((sig, eng)) if *sig == pose_sig => Arc::clone(eng),
            _ => {
                let bytes =
                    std::fs::read(&pose_path).map_err(|e| format!("读取识姿模型失败: {e}"))?;
                let eng = Arc::new(AnimePosePhotoEngine::from_task_bytes(&bytes)?);
                self.cached_pose_engine = Some((pose_sig, Arc::clone(&eng)));
                eng
            }
        };

        let hand_engine = if let Some((hand_path, hand_dir)) = self.find_linked_hand_model_and_dir()
        {
            let pp_path = hand_dir.join("posePrior.json");
            let om_path = hand_dir.join("orderModel.json");
            let h_sig = (
                file_len_mtime_sig(&hand_path),
                file_len_mtime_sig(&pp_path),
                file_len_mtime_sig(&om_path),
            );
            match self.cached_hand_engine.as_ref() {
                Some((sig, eng)) if *sig == h_sig => Some(Arc::clone(eng)),
                _ => {
                    if let Ok(h_bytes) = std::fs::read(&hand_path) {
                        let pp = std::fs::read(&pp_path).ok();
                        let om = std::fs::read(&om_path).ok();
                        if let Ok(eng) =
                            PhotoPoseEngine::from_task_bytes(&h_bytes, pp.as_deref(), om.as_deref())
                        {
                            let arc = Arc::new(eng);
                            self.cached_hand_engine = Some((h_sig, Arc::clone(&arc)));
                            Some(arc)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            }
        } else {
            None
        };

        Ok((pose_engine, hand_engine))
    }

    // =========================================================================
    // 视口指针交互与协议状态同步
    // =========================================================================

    /// 处理 Studio 3D 视口指针事件：返回 `(consumed, drag_committed_undo)`。
    #[allow(clippy::too_many_arguments)]
    pub fn handle_studio_pointer(
        &mut self,
        st: &mut AnimePoseState,
        base_distance: f64,
        target: [f64; 3],
        width: u32,
        height: u32,
        phase: u32,
        u: f64,
        v: f64,
        locale_tag: &str,
    ) -> (bool, bool) {
        let Some(asset) = self.asset.clone() else {
            return (false, false);
        };
        let params = render_params_from_state_with_pose(
            st,
            Some(&self.current_pose),
            base_distance,
            target,
            false,
            false,
        );

        match phase {
            0 => {
                let before = self.current_pose.clone();
                let consumed = self.interactive.handle_viewport_pointer(
                    &asset,
                    &params,
                    &mut self.current_pose,
                    width,
                    height,
                    0,
                    u,
                    v,
                );
                if consumed {
                    self.drag_start_pose = Some(before);
                    self.sync_pose_and_selection_to_state(st, locale_tag);
                }
                (consumed, false)
            }
            1 => {
                let consumed = self.interactive.handle_viewport_pointer(
                    &asset,
                    &params,
                    &mut self.current_pose,
                    width,
                    height,
                    1,
                    u,
                    v,
                );
                if consumed {
                    if self.drag_start_pose.as_ref() != Some(&self.current_pose) {
                        self.reset_macro_sliders(st);
                        st.is_custom_pose = true;
                    }
                    self.sync_pose_and_selection_to_state(st, locale_tag);
                }
                (consumed, false)
            }
            2 | 3 => {
                let consumed = self.interactive.handle_viewport_pointer(
                    &asset,
                    &params,
                    &mut self.current_pose,
                    width,
                    height,
                    phase,
                    u,
                    v,
                );
                let mut committed = false;
                if let Some(start_pose) = self.drag_start_pose.take() {
                    if start_pose != self.current_pose {
                        self.record_undo_snapshot(start_pose);
                        self.reset_macro_sliders(st);
                        st.is_custom_pose = true;
                        committed = true;
                    }
                }
                if consumed || committed {
                    self.sync_pose_and_selection_to_state(st, locale_tag);
                }
                (consumed, committed)
            }
            _ => (false, false),
        }
    }

    pub fn build_studio_overlays(
        &self,
        st: &AnimePoseState,
        base_distance: f64,
        target: [f64; 3],
        width: u32,
        height: u32,
    ) -> (
        Option<(Arc<Vec<u8>>, u32, u32, f32)>,
        Option<AnimePoseGizmoOverlay>,
    ) {
        let ref_ov = if st.show_ref_overlay {
            self.ref_image.as_ref().and_then(|(rgba, rw, rh)| {
                let op = (st.ref_overlay_opacity as f32).clamp(0.0, 0.9);
                if op > 0.005 && *rw > 0 && *rh > 0 {
                    Some((Arc::clone(rgba), *rw, *rh, op))
                } else {
                    None
                }
            })
        } else {
            None
        };

        let gizmo_ov = if self.interactive.show_gizmo {
            self.asset.as_ref().and_then(|asset| {
                let params = render_params_from_state_with_pose(
                    st,
                    Some(&self.current_pose),
                    base_distance,
                    target,
                    false,
                    false,
                );
                self.interactive
                    .build_overlay(asset, &params, &self.current_pose, width, height)
            })
        } else {
            None
        };

        (ref_ov, gizmo_ov)
    }

    /// 将当前 `current_pose`、撤销栈、视口交互开关、选中骨骼自由度/极向角、自定义姿势库与外置模型状态同步到 `AnimePoseState`
    pub fn sync_pose_and_selection_to_state(&self, st: &mut AnimePoseState, locale_tag: &str) {
        let is_en = crate::i18n::Locale::from_tag(locale_tag) == crate::i18n::Locale::En;

        st.show_gizmo = self.interactive.show_gizmo;
        st.pin_feet = self.interactive.pin_feet;
        st.symmetry_mode = self.interactive.symmetry_mode;
        st.can_undo_pose = !self.undo_stack.is_empty();
        st.can_redo_pose = !self.redo_stack.is_empty();

        // 保持手部协议状态与 current_pose 双向一致
        st.left_hand = hand_state_from_pose(&st.left_hand.preset_id, self.current_pose.left_hand);
        st.right_hand =
            hand_state_from_pose(&st.right_hand.preset_id, self.current_pose.right_hand);

        st.custom_poses = self.custom_pose_infos();
        st.has_pose_model = self.find_pose_model_path().is_some();
        st.has_hand_model_linked = self.find_linked_hand_model_and_dir().is_some();
        st.has_ref_image = self.ref_image.is_some();

        if let Some(sel_idx) = self
            .interactive
            .selected_bone
            .filter(|&idx| idx < ANIME_BONE_DOF_SPECS.len())
        {
            let spec = &ANIME_BONE_DOF_SPECS[sel_idx];
            let eulers = self.current_pose.bone_eulers[sel_idx];
            st.selected_bone_index = sel_idx as i64;
            st.selected_bone_label = if is_en {
                spec.label_en.to_string()
            } else {
                spec.label_zh.to_string()
            };

            st.selected_bone_has_x = spec.active_axes[0];
            st.selected_bone_x_label =
                localized_axis_label(spec.name, 0, spec.axis_labels_zh[0], is_en);
            st.selected_bone_x_min = spec.min_deg[0] as f64;
            st.selected_bone_x_max = spec.max_deg[0] as f64;
            st.selected_bone_x_deg = round_deg_1dp(eulers[0] as f64);

            st.selected_bone_has_y = spec.active_axes[1];
            st.selected_bone_y_label =
                localized_axis_label(spec.name, 1, spec.axis_labels_zh[1], is_en);
            st.selected_bone_y_min = spec.min_deg[1] as f64;
            st.selected_bone_y_max = spec.max_deg[1] as f64;
            st.selected_bone_y_deg = round_deg_1dp(eulers[1] as f64);

            st.selected_bone_has_z = spec.active_axes[2];
            st.selected_bone_z_label =
                localized_axis_label(spec.name, 2, spec.axis_labels_zh[2], is_en);
            st.selected_bone_z_min = spec.min_deg[2] as f64;
            st.selected_bone_z_max = spec.max_deg[2] as f64;
            st.selected_bone_z_deg = round_deg_1dp(eulers[2] as f64);

            if let Some(limb) = AnimeLimbKind::from_bone_index(sel_idx) {
                st.selected_limb_has_pole = true;
                st.selected_limb_pole_label = if limb.is_arm() {
                    if is_en {
                        "Elbow Swivel".to_string()
                    } else {
                        "肘部开合".to_string()
                    }
                } else if is_en {
                    "Knee Swivel".to_string()
                } else {
                    "膝部开合".to_string()
                };
                let pole = self
                    .asset
                    .as_ref()
                    .map(|a| compute_limb_pole_angle_deg(a, &self.current_pose, limb))
                    .unwrap_or(0.0);
                st.selected_limb_pole_deg = round_deg_1dp(pole as f64);
            } else {
                st.selected_limb_has_pole = false;
                st.selected_limb_pole_label.clear();
                st.selected_limb_pole_deg = 0.0;
            }
        } else {
            clear_selected_bone_fields(st);
        }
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

fn clear_selected_bone_fields(st: &mut AnimePoseState) {
    st.selected_bone_index = -1;
    st.selected_bone_label.clear();
    st.selected_bone_has_x = false;
    st.selected_bone_x_label.clear();
    st.selected_bone_x_min = 0.0;
    st.selected_bone_x_max = 0.0;
    st.selected_bone_x_deg = 0.0;
    st.selected_bone_has_y = false;
    st.selected_bone_y_label.clear();
    st.selected_bone_y_min = 0.0;
    st.selected_bone_y_max = 0.0;
    st.selected_bone_y_deg = 0.0;
    st.selected_bone_has_z = false;
    st.selected_bone_z_label.clear();
    st.selected_bone_z_min = 0.0;
    st.selected_bone_z_max = 0.0;
    st.selected_bone_z_deg = 0.0;
    st.selected_limb_has_pole = false;
    st.selected_limb_pole_label.clear();
    st.selected_limb_pole_deg = 0.0;
}

fn localized_axis_label(bone_name: &str, axis: usize, zh_label: &str, is_en: bool) -> String {
    if !is_en {
        return zh_label.to_string();
    }
    match (bone_name, axis) {
        ("lowerArmL" | "lowerArmR", 0) => "Elbow Bend".to_string(),
        ("lowerArmL" | "lowerArmR", 1) => "Forearm Twist".to_string(),
        ("lowerLegL" | "lowerLegR", 0) => "Knee Bend".to_string(),
        ("shoulderL" | "shoulderR", 0) => "Tilt".to_string(),
        ("shoulderL" | "shoulderR", 1) => "Reach".to_string(),
        ("shoulderL" | "shoulderR", 2) => "Shrug".to_string(),
        (_, 0) => "Pitch / Swing".to_string(),
        (_, 1) => "Turn / Twist".to_string(),
        (_, _) => "Tilt / Spread".to_string(),
    }
}

#[cfg(not(target_family = "wasm"))]
fn file_len_mtime_sig(path: &Path) -> Option<(u64, u64)> {
    let md = std::fs::metadata(path).ok()?;
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((md.len(), mtime))
}

#[cfg(not(target_family = "wasm"))]
fn atomic_write_file(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("anime_pose"),
        std::process::id()
    );
    let tmp_path = target.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes).map_err(|e| format!("写入临时文件失败: {e}"))?;
    std::fs::rename(&tmp_path, target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        format!("原子替换文件失败: {e}")
    })
}

/// 后台按需下载官方 Apache-2.0 MediaPipe `pose_landmarker_full.task`（上限 32 MiB，落盘前校验 Bundle）
#[cfg(not(target_family = "wasm"))]
pub fn download_pose_model_to_dir(
    models_dir: &Path,
    mut on_progress: impl FnMut(f64),
) -> Result<PathBuf, String> {
    use std::io::Read;

    std::fs::create_dir_all(models_dir).map_err(|e| format!("创建识姿模型目录失败: {e}"))?;
    let agent = crate::plugin_store::shared_http_agent();
    let req = agent.get(POSE_LANDMARKER_FULL_DOWNLOAD_URL).header(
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
        .map_err(|e| format!("下载 pose_landmarker_full.task 失败: {e}"))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("下载失败：HTTP {status}"));
    }

    const MAX_POSE_TASK_BYTES: usize = 32 * 1024 * 1024;
    let total_bytes = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(9_450_000)
        .max(1);
    if total_bytes > MAX_POSE_TASK_BYTES as u64 {
        return Err("远端模型文件大小超出 32 MiB 安全上限".to_string());
    }

    let mut body = response.body_mut().as_reader();
    let mut buf = Vec::with_capacity((total_bytes as usize).min(MAX_POSE_TASK_BYTES));
    let mut chunk = [0u8; 32 * 1024];
    let mut last_reported = -1.0f64;
    loop {
        let n = body
            .read(&mut chunk)
            .map_err(|e| format!("读取模型下载流失败: {e}"))?;
        if n == 0 {
            break;
        }
        if buf.len() + n > MAX_POSE_TASK_BYTES {
            return Err("下载数据流超出 32 MiB 安全上限".to_string());
        }
        buf.extend_from_slice(&chunk[..n]);
        let prog = (buf.len() as f64 / total_bytes as f64).clamp(0.0, 0.99);
        if (prog - last_reported).abs() >= 0.01 {
            last_reported = prog;
            on_progress(prog);
        }
    }

    validate_pose_task_bundle(&buf).map_err(|e| format!("下载的识姿模型包校验未通过: {e}"))?;
    let target = models_dir.join("pose_landmarker_full.task");
    atomic_write_file(&target, &buf)?;
    on_progress(1.0);
    Ok(target)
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
    hand_state_from_pose(hp.id, hp.pose)
}

pub fn hand_state_from_pose(preset_id: &str, pose: AnimeHandPose) -> AnimeHandPoseState {
    let p = pose.clamped();
    let matched_preset = BUILTIN_ANIME_HAND_POSES
        .iter()
        .find(|bp| {
            (bp.pose.spread - p.spread).abs() < 5e-3
                && (bp.pose.thumb_oppose - p.thumb_oppose).abs() < 5e-3
                && (0..5).all(|i| (bp.pose.finger_curls[i] - p.finger_curls[i]).abs() < 5e-3)
        })
        .map(|bp| bp.id)
        .unwrap_or_else(|| {
            if preset_id.is_empty() {
                "custom"
            } else {
                preset_id
            }
        });

    AnimeHandPoseState {
        preset_id: matched_preset.to_string(),
        thumb_curl: round_slider_2dp(p.finger_curls[0] as f64),
        index_curl: round_slider_2dp(p.finger_curls[1] as f64),
        middle_curl: round_slider_2dp(p.finger_curls[2] as f64),
        ring_curl: round_slider_2dp(p.finger_curls[3] as f64),
        pinky_curl: round_slider_2dp(p.finger_curls[4] as f64),
        spread: round_slider_2dp(p.spread as f64),
        thumb_oppose: round_slider_2dp(p.thumb_oppose as f64),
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

pub fn body_shape_from_state(st: &AnimePoseState) -> AnimeBodyShapeParams {
    let mut morph_overrides = HashMap::new();
    for m in &st.body_morphs {
        if m.value.abs() > 1e-4 {
            morph_overrides.insert(m.id.clone(), m.value as f32);
        }
    }
    AnimeBodyShapeParams {
        bust_size: st.bust_size as f32,
        bust_gravity: st.bust_gravity as f32,
        bust_cleavage: st.bust_cleavage as f32,
        morph_overrides,
    }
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
    let _ = ANIME_POSE_BONE_NAMES.len();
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
        roll_deg: 0.0,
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
        notan_threshold: 0.35,
        line_width: 1.5,
        line_threshold_deg: 12.0,
        line_shade: false,
        toon_steps: 2,
        show_face_guides: false,
        show_body_guides: false,
        show_texture: true,
        bake_transparent_bg: true,
        bake_resolution: AnimePoseBakeResolution::Canvas,
        studio_viewport_revision: 0,
        studio_viewport_url: crate::mem_images::blank_placeholder(),
        bake_busy: false,
        bake_status: String::new(),
        show_gizmo: true,
        camera_pan_mode: false,
        pin_feet: true,
        symmetry_mode: false,
        can_undo_pose: false,
        can_redo_pose: false,
        is_custom_pose: false,
        macro_contrapposto: 0.0,
        macro_torso_arch: 0.0,
        selected_bone_index: -1,
        selected_bone_label: String::new(),
        selected_bone_has_x: false,
        selected_bone_x_label: String::new(),
        selected_bone_x_min: 0.0,
        selected_bone_x_max: 0.0,
        selected_bone_x_deg: 0.0,
        selected_bone_has_y: false,
        selected_bone_y_label: String::new(),
        selected_bone_y_min: 0.0,
        selected_bone_y_max: 0.0,
        selected_bone_y_deg: 0.0,
        selected_bone_has_z: false,
        selected_bone_z_label: String::new(),
        selected_bone_z_min: 0.0,
        selected_bone_z_max: 0.0,
        selected_bone_z_deg: 0.0,
        selected_limb_has_pole: false,
        selected_limb_pole_label: String::new(),
        selected_limb_pole_deg: 0.0,
        custom_poses: Vec::new(),
        has_pose_model: false,
        has_hand_model_linked: false,
        downloading_pose_model: false,
        download_pose_progress: 0.0,
        download_pose_progress_pct: 0,
        photo_fitting: false,
        photo_status: String::new(),
        photo_align_camera: true,
        has_ref_image: false,
        show_ref_overlay: true,
        ref_overlay_opacity: 0.35,
    }
}

pub fn to_creative_render_mode(m: &AnimePoseRenderMode) -> AnimeRenderMode {
    match m {
        AnimePoseRenderMode::Cel => AnimeRenderMode::Cel,
        AnimePoseRenderMode::Sketch => AnimeRenderMode::Sketch,
        AnimePoseRenderMode::Sculpt => AnimeRenderMode::Sculpt,
        AnimePoseRenderMode::Notan => AnimeRenderMode::Notan,
        AnimePoseRenderMode::LineArt => AnimeRenderMode::LineArt,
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
    target: [f64; 3],
    transparent_bg: bool,
    supersample_2x: bool,
) -> AnimePoseRenderParams {
    render_params_from_state_with_pose(
        st,
        None,
        base_distance,
        target,
        transparent_bg,
        supersample_2x,
    )
}

pub fn render_params_from_state_with_pose(
    st: &AnimePoseState,
    custom_pose: Option<&AnimeCustomPose>,
    base_distance: f64,
    target: [f64; 3],
    transparent_bg: bool,
    supersample_2x: bool,
) -> AnimePoseRenderParams {
    let body_shape = body_shape_from_state(st);
    AnimePoseRenderParams {
        pose_id: st.pose_id.clone(),
        custom_pose: custom_pose.cloned(),
        left_hand: to_creative_hand_pose(&st.left_hand),
        right_hand: to_creative_hand_pose(&st.right_hand),
        body_shape,
        yaw_deg: st.yaw_deg as f32,
        pitch_deg: st.pitch_deg as f32,
        roll_deg: st.roll_deg as f32,
        zoom: st.zoom as f32,
        base_distance: base_distance as f32,
        target_x: target[0] as f32,
        target_y: target[1] as f32,
        target_z: target[2] as f32,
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
        notan_threshold: if st.notan_threshold.is_finite() {
            (st.notan_threshold as f32).clamp(0.05, 0.95)
        } else {
            0.35
        },
        line_width: if st.line_width.is_finite() {
            (st.line_width as f32).clamp(0.5, 4.0)
        } else {
            1.5
        },
        line_threshold_deg: if st.line_threshold_deg.is_finite() {
            (st.line_threshold_deg as f32).clamp(2.0, 45.0)
        } else {
            12.0
        },
        line_shade: st.line_shade,
        toon_steps: st.toon_steps.clamp(2, 3) as u8,
    }
}

pub fn render_params_for_card(
    st: &AnimePoseState,
    card: &AnimePoseCardScene,
) -> AnimePoseRenderParams {
    let mut p = render_params_from_state_with_pose(
        st,
        card.custom_pose.as_ref(),
        card.base_distance,
        [card.target_x, card.target_y, card.target_z],
        false,
        false,
    );
    p.pose_id = card.pose_id.clone();
    if let Some(ref cp) = card.custom_pose {
        p.left_hand = cp.left_hand;
        p.right_hand = cp.right_hand;
    }
    p.yaw_deg = card.yaw_deg as f32;
    p.pitch_deg = card.pitch_deg as f32;
    p.roll_deg = card.roll_deg as f32;
    p.zoom = card.zoom as f32;
    p.fov_deg = card.fov_deg as f32;
    p
}
