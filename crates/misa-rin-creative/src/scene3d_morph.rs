//! 3D 人头 9 风格预设 Face Mixer、7 大部位精细五官调节与独立头颈转向混合变形引擎。
//!
//! 变形管线（高性能且正交叠加）：
//! 1. 优先叠加 `.glb` 内嵌的 `style_*` 与 `feat_*` Morph Target（如 `misarin_head_v2.glb`）；
//! 2. 对不含 `style_*` Morph 的旧资产提供净室参数化几何风格变形兜底；
//! 3. 基于归一化头颅空间坐标 `head_norm_pos` 的平滑软权重局部变换场，执行全部 7 部位五官调节
//!    （含眉/眼/耳的左 `x > 0` / 右 `x < 0` 严格单侧隔离变形）、头部非均匀 `scale_xyz` 缩放、
//!    以及与相机独立的 `Direction`（颈部以上平滑过渡刚体旋转，脖子自然扭转不撕裂）；
//! 4. 仅在存在非零变形时通过局部数值雅可比更新法线；默认零值时完全走 fast-path 零开销。

use std::collections::{HashMap, HashSet};

use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::anime_pose::smoothstep;

/// 内置 8 个可混血风格键名（居中基准 `basic` 为隐式全 0 状态）
pub const FACE_MIXER_STYLE_KEYS: [&str; 8] = [
    "realistic",
    "manga_soft",
    "manga_hard",
    "anime_soft",
    "anime_hard",
    "toon_soft",
    "tough",
    "chibi",
];

/// 对应 `.glb` 内的 8 组标准风格 Morph Target 名称
pub const FACE_MIXER_MORPH_NAMES: [&str; 8] = [
    "style_realistic",
    "style_manga_soft",
    "style_manga_hard",
    "style_anime_soft",
    "style_anime_hard",
    "style_toon_soft",
    "style_tough",
    "style_chibi",
];

fn default_true_morph() -> bool {
    true
}

fn default_scale_xyz() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

// ============================================================================
// 1. 9 风格预设 Face Mixer（Scene3dFaceMixer）
// ============================================================================

/// 9 风格预设 Face Mixer（`basic` 为全 0 中心基准，8 路风格可任意权重混血）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scene3dFaceMixer {
    #[serde(default)]
    pub realistic: f32,
    #[serde(default)]
    pub manga_soft: f32,
    #[serde(default)]
    pub manga_hard: f32,
    #[serde(default)]
    pub anime_soft: f32,
    #[serde(default)]
    pub anime_hard: f32,
    #[serde(default)]
    pub toon_soft: f32,
    #[serde(default)]
    pub tough: f32,
    #[serde(default)]
    pub chibi: f32,
    /// 开启时若 8 风格权重和 > 1.0，则按比例柔和归一化防止网格崩坏/穿模
    #[serde(default = "default_true_morph")]
    pub limit_face_mixer: bool,
}

impl Default for Scene3dFaceMixer {
    fn default() -> Self {
        Self {
            realistic: 0.0,
            manga_soft: 0.0,
            manga_hard: 0.0,
            anime_soft: 0.0,
            anime_hard: 0.0,
            toon_soft: 0.0,
            tough: 0.0,
            chibi: 0.0,
            limit_face_mixer: true,
        }
    }
}

impl Scene3dFaceMixer {
    /// 将全部 8 路风格权重清零回到 `basic` 基准（保留 `limit_face_mixer` 开关）
    pub fn reset(&mut self) {
        self.realistic = 0.0;
        self.manga_soft = 0.0;
        self.manga_hard = 0.0;
        self.anime_soft = 0.0;
        self.anime_hard = 0.0;
        self.toon_soft = 0.0;
        self.tough = 0.0;
        self.chibi = 0.0;
    }

    /// 切换到指定 9 风格预设之一（`"basic"` 或 8 种风格名，兼容 `"style_*"` 前缀）
    pub fn set_preset(&mut self, id: &str) {
        self.reset();
        let trimmed = id.trim().to_ascii_lowercase();
        let key = trimmed.strip_prefix("style_").unwrap_or(&trimmed);
        match key {
            "" | "basic" | "default" => {}
            "realistic" => self.realistic = 1.0,
            "manga_soft" => self.manga_soft = 1.0,
            "manga_hard" => self.manga_hard = 1.0,
            "anime_soft" => self.anime_soft = 1.0,
            "anime_hard" => self.anime_hard = 1.0,
            "toon_soft" => self.toon_soft = 1.0,
            "tough" => self.tough = 1.0,
            "chibi" => self.chibi = 1.0,
            _ => {}
        }
    }

    /// 返回限幅前的 8 路权重（各自 clamp 到 `0.0..=1.5`）
    #[inline]
    pub fn raw_weights(&self) -> [f32; 8] {
        [
            self.realistic.clamp(0.0, 1.5),
            self.manga_soft.clamp(0.0, 1.5),
            self.manga_hard.clamp(0.0, 1.5),
            self.anime_soft.clamp(0.0, 1.5),
            self.anime_hard.clamp(0.0, 1.5),
            self.toon_soft.clamp(0.0, 1.5),
            self.tough.clamp(0.0, 1.5),
            self.chibi.clamp(0.0, 1.5),
        ]
    }

    /// 返回生效后的 8 路权重：当 `limit_face_mixer` 开启且总和 > 1.0 时按比例归一化
    #[inline]
    pub fn effective_weights(&self) -> [f32; 8] {
        let mut w = self.raw_weights();
        if self.limit_face_mixer {
            let sum: f32 = w.iter().sum();
            if sum > 1.0 {
                let inv = 1.0 / sum;
                for v in &mut w {
                    *v *= inv;
                }
            }
        }
        w
    }

    /// 返回 `(morph_name, effective_weight)` 配对数组
    #[inline]
    pub fn effective_morph_pairs(&self) -> [(&'static str, f32); 8] {
        let w = self.effective_weights();
        [
            (FACE_MIXER_MORPH_NAMES[0], w[0]),
            (FACE_MIXER_MORPH_NAMES[1], w[1]),
            (FACE_MIXER_MORPH_NAMES[2], w[2]),
            (FACE_MIXER_MORPH_NAMES[3], w[3]),
            (FACE_MIXER_MORPH_NAMES[4], w[4]),
            (FACE_MIXER_MORPH_NAMES[5], w[5]),
            (FACE_MIXER_MORPH_NAMES[6], w[6]),
            (FACE_MIXER_MORPH_NAMES[7], w[7]),
        ]
    }

    /// 是否全为默认 0 权重（用于 fast-path 零开销短路）
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.raw_weights().iter().all(|&v| v <= 1e-5)
    }
}

// ============================================================================
// 2. 7 大部位五官精细调节 + 独立头颈转向（Scene3dFacialFeatures）
// ============================================================================

/// 头部可调部位枚举
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dFeaturePart {
    #[default]
    Head,
    Direction,
    Eyebrows,
    Eyes,
    Nose,
    Mouth,
    Ears,
    Neck,
}

/// 左右独立控制模式（作用于 `Eyebrows`、`Eyes`、`Ears`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dFeatureSide {
    #[default]
    Both,
    Left,
    Right,
}

/// 头部整体比例与 3D 非均匀缩放
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scene3dHeadFeatures {
    #[serde(default)]
    pub crown_height: f32,
    #[serde(default)]
    pub head_width: f32,
    #[serde(default)]
    pub head_depth: f32,
    #[serde(default)]
    pub jaw_width: f32,
    #[serde(default)]
    pub chin_length: f32,
    #[serde(default)]
    pub cheek_fullness: f32,
    /// 非均匀 3D 缩放（默认 `[1.0, 1.0, 1.0]`，供画布 3D 缩放操纵器直接操作）
    #[serde(default = "default_scale_xyz")]
    pub scale_xyz: [f32; 3],
}

impl Default for Scene3dHeadFeatures {
    fn default() -> Self {
        Self {
            crown_height: 0.0,
            head_width: 0.0,
            head_depth: 0.0,
            jaw_width: 0.0,
            chin_length: 0.0,
            cheek_fullness: 0.0,
            scale_xyz: [1.0, 1.0, 1.0],
        }
    }
}

impl Scene3dHeadFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.crown_height.abs() <= 1e-5
            && self.head_width.abs() <= 1e-5
            && self.head_depth.abs() <= 1e-5
            && self.jaw_width.abs() <= 1e-5
            && self.chin_length.abs() <= 1e-5
            && self.cheek_fullness.abs() <= 1e-5
            && (self.scale_xyz[0] - 1.0).abs() <= 1e-5
            && (self.scale_xyz[1] - 1.0).abs() <= 1e-5
            && (self.scale_xyz[2] - 1.0).abs() <= 1e-5
    }
}

/// 独立头颈转向（与相机分离，单位：度）
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dHeadDirection {
    /// 抬头/低头（`-45..=45`，正值抬头、负值低头）
    #[serde(default)]
    pub tilt_deg: f32,
    /// 左右转头（`-70..=70`）
    #[serde(default)]
    pub angle_deg: f32,
    /// 歪头滚转（`-40..=40`）
    #[serde(default)]
    pub side_tilt_deg: f32,
}

impl Scene3dHeadDirection {
    /// 归一化头颅空间中的颈部旋转枢轴点
    pub const NECK_PIVOT_NORM: Vec3 = Vec3::new(0.0, -0.92, -0.06);

    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.tilt_deg.abs() <= 1e-4
            && self.angle_deg.abs() <= 1e-4
            && self.side_tilt_deg.abs() <= 1e-4
    }

    /// 构造头颈转向四元数（先 yaw 再 pitch 再 roll，保证抬头正值向 +Y 仰起）
    #[inline]
    pub fn rotation_quat(&self) -> Quat {
        let yaw = self.angle_deg.clamp(-70.0, 70.0).to_radians();
        let pitch = (-self.tilt_deg.clamp(-45.0, 45.0)).to_radians();
        let roll = self.side_tilt_deg.clamp(-40.0, 40.0).to_radians();
        Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll).normalize()
    }
}

/// 单侧眉毛参数
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dBrowSideParams {
    #[serde(default)]
    pub pos_y: f32,
    #[serde(default)]
    pub pos_x: f32,
    #[serde(default)]
    pub pos_z: f32,
    #[serde(default)]
    pub size: f32,
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub curve: f32,
}

impl Scene3dBrowSideParams {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.pos_y.abs() <= 1e-5
            && self.pos_x.abs() <= 1e-5
            && self.pos_z.abs() <= 1e-5
            && self.size.abs() <= 1e-5
            && self.angle.abs() <= 1e-5
            && self.curve.abs() <= 1e-5
    }
}

/// 眉毛（支持左右独立）
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dBrowFeatures {
    #[serde(default)]
    pub left: Scene3dBrowSideParams,
    #[serde(default)]
    pub right: Scene3dBrowSideParams,
}

impl Scene3dBrowFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.left.is_neutral() && self.right.is_neutral()
    }

    pub fn reset_side(&mut self, side: Scene3dFeatureSide) {
        match side {
            Scene3dFeatureSide::Both => {
                self.left = Scene3dBrowSideParams::default();
                self.right = Scene3dBrowSideParams::default();
            }
            Scene3dFeatureSide::Left => self.left = Scene3dBrowSideParams::default(),
            Scene3dFeatureSide::Right => self.right = Scene3dBrowSideParams::default(),
        }
    }
}

/// 单侧眼睛参数
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dEyeSideParams {
    #[serde(default)]
    pub pos_y: f32,
    #[serde(default)]
    pub pos_x: f32,
    #[serde(default)]
    pub pos_z: f32,
    #[serde(default)]
    pub size: f32,
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub openness: f32,
}

impl Scene3dEyeSideParams {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.pos_y.abs() <= 1e-5
            && self.pos_x.abs() <= 1e-5
            && self.pos_z.abs() <= 1e-5
            && self.size.abs() <= 1e-5
            && self.angle.abs() <= 1e-5
            && self.openness.abs() <= 1e-5
    }
}

/// 眼睛（支持左右独立）
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dEyeFeatures {
    #[serde(default)]
    pub left: Scene3dEyeSideParams,
    #[serde(default)]
    pub right: Scene3dEyeSideParams,
}

impl Scene3dEyeFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.left.is_neutral() && self.right.is_neutral()
    }

    pub fn reset_side(&mut self, side: Scene3dFeatureSide) {
        match side {
            Scene3dFeatureSide::Both => {
                self.left = Scene3dEyeSideParams::default();
                self.right = Scene3dEyeSideParams::default();
            }
            Scene3dFeatureSide::Left => self.left = Scene3dEyeSideParams::default(),
            Scene3dFeatureSide::Right => self.right = Scene3dEyeSideParams::default(),
        }
    }
}

/// 鼻子精细参数
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dNoseFeatures {
    #[serde(default)]
    pub pos_y: f32,
    #[serde(default)]
    pub size: f32,
    #[serde(default)]
    pub bridge_height: f32,
    #[serde(default)]
    pub width: f32,
    #[serde(default)]
    pub tip_angle: f32,
}

impl Scene3dNoseFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.pos_y.abs() <= 1e-5
            && self.size.abs() <= 1e-5
            && self.bridge_height.abs() <= 1e-5
            && self.width.abs() <= 1e-5
            && self.tip_angle.abs() <= 1e-5
    }
}

/// 嘴巴精细参数
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dMouthFeatures {
    #[serde(default)]
    pub pos_y: f32,
    #[serde(default)]
    pub width: f32,
    #[serde(default)]
    pub lip_thickness: f32,
    #[serde(default)]
    pub depth: f32,
    #[serde(default)]
    pub corner_angle: f32,
}

impl Scene3dMouthFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.pos_y.abs() <= 1e-5
            && self.width.abs() <= 1e-5
            && self.lip_thickness.abs() <= 1e-5
            && self.depth.abs() <= 1e-5
            && self.corner_angle.abs() <= 1e-5
    }
}

/// 单侧耳朵参数
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dEarSideParams {
    #[serde(default)]
    pub pos_y: f32,
    #[serde(default)]
    pub size: f32,
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub flare: f32,
}

impl Scene3dEarSideParams {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.pos_y.abs() <= 1e-5
            && self.size.abs() <= 1e-5
            && self.angle.abs() <= 1e-5
            && self.flare.abs() <= 1e-5
    }
}

/// 耳朵（支持左右独立）
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dEarFeatures {
    #[serde(default)]
    pub left: Scene3dEarSideParams,
    #[serde(default)]
    pub right: Scene3dEarSideParams,
}

impl Scene3dEarFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.left.is_neutral() && self.right.is_neutral()
    }

    pub fn reset_side(&mut self, side: Scene3dFeatureSide) {
        match side {
            Scene3dFeatureSide::Both => {
                self.left = Scene3dEarSideParams::default();
                self.right = Scene3dEarSideParams::default();
            }
            Scene3dFeatureSide::Left => self.left = Scene3dEarSideParams::default(),
            Scene3dFeatureSide::Right => self.right = Scene3dEarSideParams::default(),
        }
    }
}

/// 颈部精细参数
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dNeckFeatures {
    #[serde(default)]
    pub thickness: f32,
    #[serde(default)]
    pub length: f32,
}

impl Scene3dNeckFeatures {
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.thickness.abs() <= 1e-5 && self.length.abs() <= 1e-5
    }
}

/// 7 部位五官精细调节 + 独立头颈转向聚合结构体
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene3dFacialFeatures {
    #[serde(default)]
    pub head: Scene3dHeadFeatures,
    #[serde(default)]
    pub direction: Scene3dHeadDirection,
    #[serde(default)]
    pub eyebrows: Scene3dBrowFeatures,
    #[serde(default)]
    pub eyes: Scene3dEyeFeatures,
    #[serde(default)]
    pub nose: Scene3dNoseFeatures,
    #[serde(default)]
    pub mouth: Scene3dMouthFeatures,
    #[serde(default)]
    pub ears: Scene3dEarFeatures,
    #[serde(default)]
    pub neck: Scene3dNeckFeatures,
}

impl Scene3dFacialFeatures {
    /// 按部位（以及可选左右侧）重置对应参数
    pub fn reset_part(&mut self, part: Scene3dFeaturePart, side: Scene3dFeatureSide) {
        match part {
            Scene3dFeaturePart::Head => self.head = Scene3dHeadFeatures::default(),
            Scene3dFeaturePart::Direction => self.direction = Scene3dHeadDirection::default(),
            Scene3dFeaturePart::Eyebrows => self.eyebrows.reset_side(side),
            Scene3dFeaturePart::Eyes => self.eyes.reset_side(side),
            Scene3dFeaturePart::Nose => self.nose = Scene3dNoseFeatures::default(),
            Scene3dFeaturePart::Mouth => self.mouth = Scene3dMouthFeatures::default(),
            Scene3dFeaturePart::Ears => self.ears.reset_side(side),
            Scene3dFeaturePart::Neck => self.neck = Scene3dNeckFeatures::default(),
        }
    }

    /// 重置全部 7 部位与头颈转向
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// 是否全为默认零值（用于 fast-path 零开销短路）
    #[inline]
    pub fn is_neutral(&self) -> bool {
        self.head.is_neutral()
            && self.direction.is_neutral()
            && self.eyebrows.is_neutral()
            && self.eyes.is_neutral()
            && self.nose.is_neutral()
            && self.mouth.is_neutral()
            && self.ears.is_neutral()
            && self.neck.is_neutral()
    }
}

// ============================================================================
// 3. 混合变形引擎（Morph Target 权重收集 + 归一化头颅空间软权重局部变换）
// ============================================================================

/// 识别资产中应保留的全部 Morph Target 名称（视角形变 `vd_*`、风格 `style_*`、五官 `feat_*`）
#[inline]
pub(crate) fn is_supported_scene3d_morph_name(name: &str) -> bool {
    name.starts_with("vd_g_")
        || name.starts_with("vd_yaw_")
        || name.starts_with("vd_pitch_")
        || name.starts_with("vd_diag_")
        || name.starts_with("vd_eye_far_")
        || name.starts_with("vd_mouth_shift_")
        || name.starts_with("style_")
        || name.starts_with("feat_")
}

/// 将 Face Mixer 与五官调节对应的 `style_*` / `feat_*` 权重写入 `morph_weights`，
/// 并返回资产未提供 `style_*` 时是否需要参数化风格兜底，以及哪些 `feat_*` 已被 GLB 原生 Morph 覆盖。
pub(crate) fn collect_face_and_feature_morph_weights(
    face_mixer: &Scene3dFaceMixer,
    features: &Scene3dFacialFeatures,
    available_morphs: &HashSet<String>,
    morph_weights: &mut HashMap<String, f32>,
) -> (bool, FeatureMorphCoverage) {
    let mut use_parametric_style_fallback = false;
    if !face_mixer.is_neutral() {
        let mut any_style_morph_in_asset = false;
        for (morph_name, wt) in face_mixer.effective_morph_pairs() {
            if available_morphs.contains(morph_name) {
                any_style_morph_in_asset = true;
                if wt.abs() > 1e-4 {
                    *morph_weights.entry(morph_name.to_string()).or_insert(0.0) += wt;
                }
            }
        }
        if !any_style_morph_in_asset {
            use_parametric_style_fallback = true;
        }
    }

    let mut cov = FeatureMorphCoverage::default();
    if !features.is_neutral() {
        let push_feat = |name: &str, val: f32, mw: &mut HashMap<String, f32>| -> bool {
            if available_morphs.contains(name) {
                let v = val.clamp(-1.5, 1.5);
                if v.abs() > 1e-4 {
                    *mw.entry(name.to_string()).or_insert(0.0) += v;
                }
                true
            } else {
                false
            }
        };

        cov.crown_height = push_feat(
            "feat_crown_height",
            features.head.crown_height,
            morph_weights,
        );
        cov.head_width = push_feat("feat_head_width", features.head.head_width, morph_weights);
        cov.head_depth = push_feat("feat_head_depth", features.head.head_depth, morph_weights);
        cov.jaw_width = push_feat("feat_jaw_width", features.head.jaw_width, morph_weights);
        cov.chin_length = push_feat("feat_chin_length", features.head.chin_length, morph_weights);
        cov.cheek_fullness = push_feat(
            "feat_cheek_fullness",
            features.head.cheek_fullness,
            morph_weights,
        );
        cov.nose_bridge = push_feat(
            "feat_nose_bridge",
            features.nose.bridge_height,
            morph_weights,
        );
        cov.nose_width = push_feat("feat_nose_width", features.nose.width, morph_weights);
        cov.lip_thickness = push_feat(
            "feat_lip_thickness",
            features.mouth.lip_thickness,
            morph_weights,
        );
        cov.mouth_width = push_feat("feat_mouth_width", features.mouth.width, morph_weights);
        cov.neck_thickness = push_feat(
            "feat_neck_thickness",
            features.neck.thickness,
            morph_weights,
        );
        cov.neck_length = push_feat("feat_neck_length", features.neck.length, morph_weights);
    }

    (use_parametric_style_fallback, cov)
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FeatureMorphCoverage {
    pub crown_height: bool,
    pub head_width: bool,
    pub head_depth: bool,
    pub jaw_width: bool,
    pub chin_length: bool,
    pub cheek_fullness: bool,
    pub nose_bridge: bool,
    pub nose_width: bool,
    pub lip_thickness: bool,
    pub mouth_width: bool,
    pub neck_thickness: bool,
    pub neck_length: bool,
}

/// 预计算的本帧空间变形上下文（循环不变量全部提前计算，零堆分配）
#[derive(Debug, Clone, Copy)]
pub(crate) struct ParametricHeadDeformContext {
    pub active: bool,
    pub head_center: Vec3,
    pub head_radius: f32,
    pub inv_head_radius: f32,
    pub head_right: Vec3,
    pub head_up: Vec3,
    pub head_forward: Vec3,
    pub guide_ys: [f32; 4],
    pub style_weights: [f32; 8],
    pub use_style_fallback: bool,
    pub features: Scene3dFacialFeatures,
    pub cov: FeatureMorphCoverage,
    pub has_direction: bool,
    pub dir_quat: Quat,
    pub has_scale_xyz: bool,
    pub scale_xyz: Vec3,
}

impl ParametricHeadDeformContext {
    pub(crate) fn build(
        has_head: bool,
        head_center: Vec3,
        head_radius: f32,
        head_right: Vec3,
        head_up: Vec3,
        head_forward: Vec3,
        guide_ys: [f32; 4],
        face_mixer: &Scene3dFaceMixer,
        features: &Scene3dFacialFeatures,
        use_style_fallback: bool,
        cov: FeatureMorphCoverage,
    ) -> Self {
        let style_weights = face_mixer.effective_weights();
        let has_style = use_style_fallback && !face_mixer.is_neutral();
        let has_feat = !features.is_neutral();
        let has_direction = !features.direction.is_neutral();
        let dir_quat = if has_direction {
            features.direction.rotation_quat()
        } else {
            Quat::IDENTITY
        };
        let scale_xyz = Vec3::new(
            features.head.scale_xyz[0].clamp(0.4, 2.5),
            features.head.scale_xyz[1].clamp(0.4, 2.5),
            features.head.scale_xyz[2].clamp(0.4, 2.5),
        );
        let has_scale_xyz = (scale_xyz - Vec3::ONE).length_squared() > 1e-8;
        let r = head_radius.max(0.05);
        Self {
            active: has_head && (has_style || has_feat),
            head_center,
            head_radius: r,
            inv_head_radius: 1.0 / r,
            head_right: head_right.normalize_or_zero(),
            head_up: head_up.normalize_or_zero(),
            head_forward: head_forward.normalize_or_zero(),
            guide_ys,
            style_weights,
            use_style_fallback: has_style,
            features: *features,
            cov,
            has_direction,
            dir_quat,
            has_scale_xyz,
            scale_xyz,
        }
    }

    #[inline]
    fn to_head_norm(&self, local_pos: Vec3) -> Vec3 {
        let d = local_pos - self.head_center;
        Vec3::new(
            d.dot(self.head_right),
            d.dot(self.head_up),
            d.dot(self.head_forward),
        ) * self.inv_head_radius
    }

    #[inline]
    fn from_head_norm(&self, h: Vec3) -> Vec3 {
        self.head_center
            + (self.head_right * h.x + self.head_up * h.y + self.head_forward * h.z)
                * self.head_radius
    }

    /// 在归一化头颅空间 `h` 上执行平滑区域软权重局部变形，返回变形后的归一化坐标 `h'`
    #[inline]
    fn deform_head_norm(&self, h0: Vec3) -> Vec3 {
        let mut h = h0;
        let brow_y = self.guide_ys[0];
        let eye_y = self.guide_ys[1];
        let nose_y = self.guide_ys[2];
        let mouth_y = self.guide_ys[3];

        // 0. 风格参数化几何兜底（仅当资产无 style_* morph 时启用）
        if self.use_style_fallback {
            let [w_real, w_ms, w_mh, w_as, w_ah, w_toon, w_tough, w_chibi] = self.style_weights;
            // 各风格映射到清晰的净室颅面比例参数
            let crown_d = w_real * 0.10 + w_mh * 0.06 + w_tough * 0.08 - w_chibi * 0.06;
            let width_d = -w_real * 0.06 + w_ms * 0.05 - w_mh * 0.05
                + w_as * 0.06
                + w_toon * 0.10
                + w_tough * 0.12
                + w_chibi * 0.24;
            let depth_d = w_real * 0.10 + w_tough * 0.08 - w_toon * 0.08 - w_chibi * 0.12;
            let jaw_d = w_real * 0.08 - w_ms * 0.08 - w_mh * 0.16 - w_as * 0.14 - w_ah * 0.22
                + w_toon * 0.08
                + w_tough * 0.28
                + w_chibi * 0.16;
            let chin_d = w_real * 0.12 - w_ms * 0.06 + w_mh * 0.08 - w_as * 0.10 + w_ah * 0.04
                - w_toon * 0.18
                + w_tough * 0.16
                - w_chibi * 0.34;
            let cheek_d = -w_real * 0.04 + w_ms * 0.08 - w_mh * 0.08 + w_as * 0.12 - w_ah * 0.06
                + w_toon * 0.18
                - w_tough * 0.12
                + w_chibi * 0.30;
            let nose_d =
                w_real * 0.22 + w_tough * 0.18 - w_as * 0.12 - w_toon * 0.16 - w_chibi * 0.24;
            let eye_scale_d =
                -w_real * 0.10 + w_ms * 0.10 + w_as * 0.16 + w_ah * 0.12 + w_toon * 0.18
                    - w_tough * 0.12
                    + w_chibi * 0.28;

            h = apply_head_proportion_deform(h, crown_d, width_d, depth_d, jaw_d, chin_d, cheek_d);
            if nose_d.abs() > 1e-5 {
                let w_nose = gaussian_ellipsoid(
                    h - Vec3::new(0.0, nose_y, 0.85),
                    Vec3::new(0.24, 0.26, 0.36),
                ) * smoothstep(0.15, 0.55, h.z);
                h.z += nose_d * 0.14 * w_nose;
            }
            if eye_scale_d.abs() > 1e-5 {
                let eye_cx = 0.36;
                let w_l = gaussian_ellipsoid(
                    h - Vec3::new(eye_cx, eye_y, 0.72),
                    Vec3::new(0.28, 0.22, 0.36),
                ) * smoothstep(0.0, 0.12, h.x)
                    * smoothstep(0.05, 0.45, h.z);
                let w_r = gaussian_ellipsoid(
                    h - Vec3::new(-eye_cx, eye_y, 0.72),
                    Vec3::new(0.28, 0.22, 0.36),
                ) * smoothstep(0.0, 0.12, -h.x)
                    * smoothstep(0.05, 0.45, h.z);
                if w_l > 1e-4 {
                    let c = Vec3::new(eye_cx, eye_y, 0.72);
                    h += (h - c) * (eye_scale_d * 0.20 * w_l);
                }
                if w_r > 1e-4 {
                    let c = Vec3::new(-eye_cx, eye_y, 0.72);
                    h += (h - c) * (eye_scale_d * 0.20 * w_r);
                }
            }
        }

        let f = &self.features;
        let cov = &self.cov;

        // 1. Head（头部整体比例；已被 GLB feat_* morph 覆盖的通道不重复加倍）
        let crown_h = if cov.crown_height {
            0.0
        } else {
            f.head.crown_height.clamp(-1.5, 1.5)
        };
        let head_w = if cov.head_width {
            0.0
        } else {
            f.head.head_width.clamp(-1.5, 1.5)
        };
        let head_d = if cov.head_depth {
            0.0
        } else {
            f.head.head_depth.clamp(-1.5, 1.5)
        };
        let jaw_w = if cov.jaw_width {
            0.0
        } else {
            f.head.jaw_width.clamp(-1.5, 1.5)
        };
        let chin_l = if cov.chin_length {
            0.0
        } else {
            f.head.chin_length.clamp(-1.5, 1.5)
        };
        let cheek_f = if cov.cheek_fullness {
            0.0
        } else {
            f.head.cheek_fullness.clamp(-1.5, 1.5)
        };
        if crown_h.abs() > 1e-5
            || head_w.abs() > 1e-5
            || head_d.abs() > 1e-5
            || jaw_w.abs() > 1e-5
            || chin_l.abs() > 1e-5
            || cheek_f.abs() > 1e-5
        {
            h = apply_head_proportion_deform(h, crown_h, head_w, head_d, jaw_w, chin_l, cheek_f);
        }

        // 左右严格单侧隔离掩码：h0.x > 0 为角色左侧，h0.x < 0 为角色右侧，跨中线零串边且平滑连续
        let left_mask = smoothstep(0.0, 0.09, h0.x);
        let right_mask = smoothstep(0.0, 0.09, -h0.x);
        let front_mask = smoothstep(0.02, 0.42, h0.z);

        // 2. Eyebrows（左/右独立）
        if !f.eyebrows.is_neutral() && front_mask > 1e-4 {
            if left_mask > 1e-4 && !f.eyebrows.left.is_neutral() {
                h = apply_brow_side(h, h0, &f.eyebrows.left, 1.0, brow_y, left_mask * front_mask);
            }
            if right_mask > 1e-4 && !f.eyebrows.right.is_neutral() {
                h = apply_brow_side(
                    h,
                    h0,
                    &f.eyebrows.right,
                    -1.0,
                    brow_y,
                    right_mask * front_mask,
                );
            }
        }

        // 3. Eyes（左/右独立）
        if !f.eyes.is_neutral() && front_mask > 1e-4 {
            if left_mask > 1e-4 && !f.eyes.left.is_neutral() {
                h = apply_eye_side(h, h0, &f.eyes.left, 1.0, eye_y, left_mask * front_mask);
            }
            if right_mask > 1e-4 && !f.eyes.right.is_neutral() {
                h = apply_eye_side(h, h0, &f.eyes.right, -1.0, eye_y, right_mask * front_mask);
            }
        }

        // 4. Nose（鼻部）
        if !f.nose.is_neutral() && front_mask > 1e-4 {
            let n = &f.nose;
            let nose_center = Vec3::new(0.0, nose_y, 0.86);
            let w_nose =
                gaussian_ellipsoid(h0 - nose_center, Vec3::new(0.24, 0.26, 0.38)) * front_mask;
            if w_nose > 1e-4 {
                let mut p = h - nose_center;
                let s = n.size.clamp(-1.0, 1.0);
                let width = if cov.nose_width {
                    0.0
                } else {
                    n.width.clamp(-1.0, 1.0)
                };
                let bridge = if cov.nose_bridge {
                    0.0
                } else {
                    n.bridge_height.clamp(-1.0, 1.0)
                };
                p.x *= 1.0 + (s * 0.22 + width * 0.28) * w_nose;
                p.y *= 1.0 + (s * 0.20) * w_nose;
                p.z *= 1.0 + (s * 0.22) * w_nose;

                // 鼻尖倾角（绕 X 轴旋转鼻尖下半部分）
                let tip_a = n.tip_angle.clamp(-1.0, 1.0) * 0.35 * w_nose;
                if tip_a.abs() > 1e-5 {
                    let (sin_a, cos_a) = tip_a.sin_cos();
                    let ny = p.y * cos_a - p.z * sin_a;
                    let nz = p.y * sin_a + p.z * cos_a;
                    p.y = ny;
                    p.z = nz;
                }

                h = nose_center + p;
                h.y += n.pos_y.clamp(-1.0, 1.0) * 0.14 * w_nose;
                h.z += bridge * 0.16 * w_nose;
            }
        }

        // 5. Mouth（嘴部）
        if !f.mouth.is_neutral() && front_mask > 1e-4 {
            let m = &f.mouth;
            let mouth_center = Vec3::new(0.0, mouth_y, 0.78);
            let w_mouth =
                gaussian_ellipsoid(h0 - mouth_center, Vec3::new(0.36, 0.18, 0.34)) * front_mask;
            if w_mouth > 1e-4 {
                let mut p = h - mouth_center;
                let mw = if cov.mouth_width {
                    0.0
                } else {
                    m.width.clamp(-1.0, 1.0)
                };
                let lip = if cov.lip_thickness {
                    0.0
                } else {
                    m.lip_thickness.clamp(-1.0, 1.0)
                };
                p.x *= 1.0 + mw * 0.28 * w_mouth;
                p.y *= 1.0 + lip * 0.32 * w_mouth;
                p.z += lip * 0.06 * w_mouth;

                // 嘴角上扬/下垂：随 |x| 平滑增大
                let corner = m.corner_angle.clamp(-1.0, 1.0);
                if corner.abs() > 1e-5 {
                    let corner_w = smoothstep(0.06, 0.28, h0.x.abs()) * w_mouth;
                    p.y += corner * 0.10 * corner_w;
                }

                h = mouth_center + p;
                h.y += m.pos_y.clamp(-1.0, 1.0) * 0.12 * w_mouth;
                h.z += m.depth.clamp(-1.0, 1.0) * 0.14 * w_mouth;
            }
        }

        // 6. Ears（左/右独立）
        if !f.ears.is_neutral() {
            let ear_y = eye_y - 0.10;
            if left_mask > 1e-4 && !f.ears.left.is_neutral() {
                h = apply_ear_side(h, h0, &f.ears.left, 1.0, ear_y, left_mask);
            }
            if right_mask > 1e-4 && !f.ears.right.is_neutral() {
                h = apply_ear_side(h, h0, &f.ears.right, -1.0, ear_y, right_mask);
            }
        }

        // 7. Neck（颈部粗细与长度）
        if !f.neck.is_neutral() {
            let w_neck = smoothstep(-0.72, -1.08, h0.y);
            if w_neck > 1e-4 {
                let thick = if cov.neck_thickness {
                    0.0
                } else {
                    f.neck.thickness.clamp(-1.0, 1.0)
                };
                let len = if cov.neck_length {
                    0.0
                } else {
                    f.neck.length.clamp(-1.0, 1.0)
                };
                let radial = 1.0 + thick * 0.28 * w_neck;
                h.x *= radial;
                h.z = -0.05 + (h.z + 0.05) * radial;
                h.y -= len * 0.26 * w_neck;
            }
        }

        // 8. 头部非均匀 3D 缩放（scale_xyz，供画布 3D 缩放操纵器使用）
        if self.has_scale_xyz {
            let w_head = smoothstep(-1.35, -0.78, h0.y);
            let s = Vec3::ONE.lerp(self.scale_xyz, w_head);
            h = Vec3::new(h.x * s.x, h.y * s.y, h.z * s.z);
        }

        // 9. 独立头颈转向 Direction（颈部以上刚体旋转 + 中颈平滑过渡不撕裂）
        if self.has_direction {
            let pivot = Scene3dHeadDirection::NECK_PIVOT_NORM;
            let rot_w = smoothstep(-1.38, -0.68, h0.y);
            if rot_w > 1e-4 {
                let q = if rot_w >= 0.9999 {
                    self.dir_quat
                } else {
                    Quat::IDENTITY.slerp(self.dir_quat, rot_w)
                };
                h = pivot + q.mul_vec3(h - pivot);
            }
        }

        h
    }

    /// 对单个局部空间顶点与法线执行平滑变形与局部雅可比法线修正。
    #[inline]
    pub(crate) fn deform_vertex(&self, local_pos: Vec3, local_normal: Vec3) -> (Vec3, Vec3) {
        if !self.active {
            return (local_pos, local_normal);
        }
        let h0 = self.to_head_norm(local_pos);
        // 超出头颈影响包络的远端躯干/四肢顶点直接短路零开销
        if h0.length_squared() > 6.25 && h0.y < -1.55 {
            return (local_pos, local_normal);
        }
        let h1 = self.deform_head_norm(h0);
        if (h1 - h0).length_squared() <= 1e-12 && !self.has_direction && !self.has_scale_xyz {
            return (local_pos, local_normal);
        }

        let new_pos = self.from_head_norm(h1);

        // 通过三向微小有限差分计算局部雅可比矩阵 J，并用 inv(J)^T 更新法线
        let eps = 0.012f32;
        let dx = (self.deform_head_norm(h0 + Vec3::new(eps, 0.0, 0.0)) - h1) / eps;
        let dy = (self.deform_head_norm(h0 + Vec3::new(0.0, eps, 0.0)) - h1) / eps;
        let dz = (self.deform_head_norm(h0 + Vec3::new(0.0, 0.0, eps)) - h1) / eps;
        let jac = Mat3::from_cols(dx, dy, dz);
        let det = jac.determinant();
        let new_normal = if det.abs() > 1e-4 {
            let n_head = Vec3::new(
                local_normal.dot(self.head_right),
                local_normal.dot(self.head_up),
                local_normal.dot(self.head_forward),
            );
            let n_head_new = (jac.inverse().transpose() * n_head).normalize_or_zero();
            let reconstructed = self.head_right * n_head_new.x
                + self.head_up * n_head_new.y
                + self.head_forward * n_head_new.z;
            reconstructed.try_normalize().unwrap_or(local_normal)
        } else {
            local_normal
        };

        (new_pos, new_normal)
    }
}

#[inline]
fn gaussian_ellipsoid(delta: Vec3, radii: Vec3) -> f32 {
    let rx = delta.x / radii.x.max(1e-4);
    let ry = delta.y / radii.y.max(1e-4);
    let rz = delta.z / radii.z.max(1e-4);
    let d2 = rx * rx + ry * ry + rz * rz;
    if d2 >= 9.0 { 0.0 } else { (-d2 * 1.6).exp() }
}

#[inline]
fn apply_head_proportion_deform(
    mut h: Vec3,
    crown_height: f32,
    head_width: f32,
    head_depth: f32,
    jaw_width: f32,
    chin_length: f32,
    cheek_fullness: f32,
) -> Vec3 {
    let head_env = smoothstep(-1.15, -0.65, h.y);
    if head_env <= 1e-4 {
        return h;
    }
    if crown_height.abs() > 1e-5 {
        let w_crown = smoothstep(0.05, 0.72, h.y);
        h.y += crown_height * 0.24 * w_crown;
    }
    if head_width.abs() > 1e-5 {
        let w_w = smoothstep(-0.95, -0.20, h.y);
        h.x *= 1.0 + head_width * 0.22 * w_w;
    }
    if head_depth.abs() > 1e-5 {
        let w_d = smoothstep(-0.95, -0.20, h.y);
        h.z *= 1.0 + head_depth * 0.22 * w_d;
    }
    if jaw_width.abs() > 1e-5 {
        let w_jaw = smoothstep(-0.18, -0.58, h.y)
            * smoothstep(-1.08, -0.82, h.y)
            * smoothstep(0.08, 0.42, h.x.abs());
        h.x *= 1.0 + jaw_width * 0.28 * w_jaw;
    }
    if chin_length.abs() > 1e-5 {
        let w_chin = smoothstep(-0.45, -0.85, h.y)
            * smoothstep(-1.12, -0.92, h.y)
            * (1.0 - smoothstep(0.20, 0.68, h.x.abs()))
            * smoothstep(-0.10, 0.45, h.z);
        h.y -= chin_length * 0.22 * w_chin;
    }
    if cheek_fullness.abs() > 1e-5 {
        let w_cheek = gaussian_ellipsoid(
            Vec3::new(h.x.abs() - 0.50, h.y + 0.42, h.z - 0.46),
            Vec3::new(0.32, 0.30, 0.42),
        ) * head_env;
        if w_cheek > 1e-4 {
            let side = if h.x >= 0.0 { 1.0 } else { -1.0 };
            h.x += side * cheek_fullness * 0.14 * w_cheek;
            h.z += cheek_fullness * 0.09 * w_cheek;
        }
    }
    h
}

#[inline]
fn apply_brow_side(
    mut h: Vec3,
    h0: Vec3,
    b: &Scene3dBrowSideParams,
    side_sign: f32,
    brow_y: f32,
    gate: f32,
) -> Vec3 {
    let center = Vec3::new(side_sign * 0.34, brow_y, 0.74);
    let w = gaussian_ellipsoid(h0 - center, Vec3::new(0.28, 0.16, 0.34)) * gate;
    if w <= 1e-4 {
        return h;
    }
    let mut p = h - center;
    let s = b.size.clamp(-1.0, 1.0);
    p *= 1.0 + s * 0.22 * w;
    // 倾角：正值眉尾上扬（剑眉），左右对称镜像
    let ang = b.angle.clamp(-1.0, 1.0) * 0.38 * w * side_sign;
    if ang.abs() > 1e-5 {
        let (sa, ca) = ang.sin_cos();
        let nx = p.x * ca - p.y * sa;
        let ny = p.x * sa + p.y * ca;
        p.x = nx;
        p.y = ny;
    }
    // 眉峰曲度：中段上拱/下压
    let curve = b.curve.clamp(-1.0, 1.0);
    if curve.abs() > 1e-5 {
        let arch = (1.0 - (p.x / 0.24).clamp(-1.0, 1.0).powi(2)).max(0.0);
        p.y += curve * 0.09 * arch * w;
        p.z += curve * 0.04 * arch * w;
    }
    h = center + p;
    h.y += b.pos_y.clamp(-1.0, 1.0) * 0.13 * w;
    h.x += side_sign * b.pos_x.clamp(-1.0, 1.0) * 0.12 * w;
    h.z += b.pos_z.clamp(-1.0, 1.0) * 0.12 * w;
    h
}

#[inline]
fn apply_eye_side(
    mut h: Vec3,
    h0: Vec3,
    e: &Scene3dEyeSideParams,
    side_sign: f32,
    eye_y: f32,
    gate: f32,
) -> Vec3 {
    let center = Vec3::new(side_sign * 0.36, eye_y, 0.72);
    let w = gaussian_ellipsoid(h0 - center, Vec3::new(0.27, 0.20, 0.35)) * gate;
    if w <= 1e-4 {
        return h;
    }
    let mut p = h - center;
    let s = e.size.clamp(-1.0, 1.0);
    let open = e.openness.clamp(-1.0, 1.0);
    p.x *= 1.0 + s * 0.24 * w;
    p.y *= 1.0 + (s * 0.24 + open * 0.30) * w;
    p.z *= 1.0 + s * 0.14 * w;

    // 眼角倾角（正值吊眼/上挑，负值下垂眼，左右对称镜像）
    let ang = e.angle.clamp(-1.0, 1.0) * 0.36 * w * side_sign;
    if ang.abs() > 1e-5 {
        let (sa, ca) = ang.sin_cos();
        let nx = p.x * ca - p.y * sa;
        let ny = p.x * sa + p.y * ca;
        p.x = nx;
        p.y = ny;
    }

    h = center + p;
    h.y += e.pos_y.clamp(-1.0, 1.0) * 0.14 * w;
    h.x += side_sign * e.pos_x.clamp(-1.0, 1.0) * 0.14 * w;
    h.z += e.pos_z.clamp(-1.0, 1.0) * 0.14 * w;
    h
}

#[inline]
fn apply_ear_side(
    mut h: Vec3,
    h0: Vec3,
    ear: &Scene3dEarSideParams,
    side_sign: f32,
    ear_y: f32,
    side_gate: f32,
) -> Vec3 {
    let center = Vec3::new(side_sign * 0.86, ear_y, -0.05);
    let lat_gate = smoothstep(0.50, 0.74, h0.x * side_sign) * side_gate;
    if lat_gate <= 1e-4 {
        return h;
    }
    let w = gaussian_ellipsoid(h0 - center, Vec3::new(0.28, 0.34, 0.30)) * lat_gate;
    if w <= 1e-4 {
        return h;
    }
    let mut p = h - center;
    let s = ear.size.clamp(-1.0, 1.0);
    p *= 1.0 + s * 0.28 * w;

    // 前后倾角（YZ 平面绕耳根旋转）
    let ang = ear.angle.clamp(-1.0, 1.0) * 0.42 * w;
    if ang.abs() > 1e-5 {
        let (sa, ca) = ang.sin_cos();
        let ny = p.y * ca - p.z * sa;
        let nz = p.y * sa + p.z * ca;
        p.y = ny;
        p.z = nz;
    }

    h = center + p;
    h.y += ear.pos_y.clamp(-1.0, 1.0) * 0.16 * w;
    // 向外张开度（招风耳效果：沿外侧 +X / -X 推出）
    h.x += side_sign * ear.flare.clamp(-1.0, 1.0) * 0.18 * w;
    h
}
