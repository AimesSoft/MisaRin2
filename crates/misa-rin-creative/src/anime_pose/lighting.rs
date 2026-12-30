use std::collections::HashMap;
use std::f32::consts::PI;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::presets::{AnimeBodyShapeParams, AnimeCustomPose, AnimeHandPose};
use super::{AnimeCameraPreset, AnimeLightingPreset, AnimeRenderMode};

/// 6×7 视角网格坐标（与 `algorithms.js` 及 `anime_female_6head.glb` 完全一致）
const GRID_PITCHES: [f32; 6] = [38.0, 22.0, 0.0, -18.0, -36.0, -52.0];
const GRID_YAWS: [f32; 7] = [90.0, 60.0, 30.0, 0.0, -30.0, -60.0, -90.0];

const CLASSIC_RBF_ANCHORS: &[(&str, f32, f32)] = &[
    ("vd_yaw_45_l", -45.0, 0.0),
    ("vd_yaw_45_r", 45.0, 0.0),
    ("vd_yaw_90_l", -90.0, 0.0),
    ("vd_yaw_90_r", 90.0, 0.0),
    ("vd_pitch_up_45", 0.0, 45.0),
    ("vd_pitch_down_45", 0.0, -45.0),
    ("vd_diag_up_l", -45.0, 38.0),
    ("vd_diag_up_r", 45.0, 38.0),
    ("vd_diag_down_l", -45.0, -38.0),
    ("vd_diag_down_r", 45.0, -38.0),
];

fn default_notan_threshold() -> f32 {
    crate::stylized_shading::DEFAULT_NOTAN_THRESHOLD
}

fn default_line_width() -> f32 {
    crate::stylized_shading::DEFAULT_LINE_WIDTH
}

fn default_line_threshold_deg() -> f32 {
    crate::stylized_shading::DEFAULT_LINE_THRESHOLD_DEG
}

fn default_line_shade() -> bool {
    false
}

fn default_toon_steps() -> u8 {
    crate::stylized_shading::DEFAULT_LINE_TOON_STEPS
}
/// 渲染参数包（供实时悬浮卡、工作台预览与高清画布烘焙共用）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimePoseRenderParams {
    pub pose_id: String,
    #[serde(default)]
    pub custom_pose: Option<AnimeCustomPose>,
    pub left_hand: AnimeHandPose,
    pub right_hand: AnimeHandPose,
    pub body_shape: AnimeBodyShapeParams,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    #[serde(default)]
    pub roll_deg: f32,
    pub zoom: f32,
    pub base_distance: f32,
    #[serde(default)]
    pub target_x: f32,
    pub target_y: f32,
    #[serde(default)]
    pub target_z: f32,
    pub fov_deg: f32,
    pub render_mode: AnimeRenderMode,
    pub lighting_preset: AnimeLightingPreset,
    /// 太阳打光时间（小时，5.0..=20.0）
    pub sun_time_hours: f32,
    /// 太阳水平朝向偏移（度，-180..=180）
    pub sun_azimuth_offset_deg: f32,
    /// 通用灯光方位/仰角（度）
    pub light_azimuth_deg: f32,
    pub light_elevation_deg: f32,
    pub follow_camera_light: bool,
    pub ambient_strength: f32,
    pub rim_strength: f32,
    pub cel_threshold: f32,
    pub anime_correct_enabled: bool,
    pub anime_correct_strength: f32,
    pub show_outline: bool,
    pub outline_width: f32,
    pub show_face_guides: bool,
    pub show_body_guides: bool,
    pub show_texture: bool,
    pub transparent_bg: bool,
    /// 高清烘焙启用 2× 超采样抗锯齿
    pub supersample_2x: bool,
    /// 二分（Notan）亮暗切换阈值（0.0..=0.95）
    #[serde(default = "default_notan_threshold")]
    pub notan_threshold: f32,
    /// 线稿（LineArt）墨线宽度（输出像素）
    #[serde(default = "default_line_width")]
    pub line_width: f32,
    /// 线稿（LineArt）法线折痕角度阈值（度）
    #[serde(default = "default_line_threshold_deg")]
    pub line_threshold_deg: f32,
    /// 线稿（LineArt）是否叠加 2/3 阶明暗着色
    #[serde(default = "default_line_shade")]
    pub line_shade: bool,
    /// 线稿（LineArt）明暗色阶数（2 或 3）
    #[serde(default = "default_toon_steps")]
    pub toon_steps: u8,
}

impl AnimePoseRenderParams {
    /// 视口相机注视目标点（世界空间，支持上下左右平移后的 3D 目标点）
    #[inline]
    pub fn camera_target(&self) -> Vec3 {
        let x = if self.target_x.is_finite() {
            self.target_x
        } else {
            0.0
        };
        let y = if self.target_y.is_finite() {
            self.target_y
        } else {
            0.86
        };
        let z = if self.target_z.is_finite() {
            self.target_z
        } else {
            0.0
        };
        Vec3::new(x, y, z)
    }

    /// 计算与 `camera_matrices` 严格一致的相机正交基 `(cam_dir, cam_right, cam_up)`：
    /// - `cam_dir`：由目标点指向相机的单位向量（视图空间 `+Z`）
    /// - `cam_right`：屏幕向右方向的单位向量（视图空间 `+X`）
    /// - `cam_up`：屏幕向上方向的单位向量（视图空间 `+Y`）
    #[inline]
    pub fn camera_basis(yaw_deg: f32, pitch_deg: f32) -> (Vec3, Vec3, Vec3) {
        let yaw_r = yaw_deg.to_radians();
        let pitch_r = pitch_deg.clamp(-78.0, 78.0).to_radians();
        let cp = pitch_r.cos();
        let cam_dir = Vec3::new(cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()).normalize();
        let cam_right = Vec3::Y.cross(cam_dir).normalize_or_zero();
        let cam_up = cam_dir.cross(cam_right).normalize_or_zero();
        (cam_dir, cam_right, cam_up)
    }

    /// 计算含画面滚转角 `roll_deg` 的相机正交基 `(cam_dir, cam_right, cam_up)`：
    /// - `roll_deg > 0` 表示画面在屏幕上顺时针旋转（与 2D 画布旋转及双指顺时针旋转手势一致）
    #[inline]
    pub fn camera_basis_rolled(yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> (Vec3, Vec3, Vec3) {
        let (cam_dir, right0, up0) = Self::camera_basis(yaw_deg, pitch_deg);
        let r = if roll_deg.is_finite() {
            roll_deg.to_radians()
        } else {
            0.0
        };
        if r.abs() <= 1e-6 {
            return (cam_dir, right0, up0);
        }
        let (sr, cr) = r.sin_cos();
        let cam_right = (right0 * cr + up0 * sr).normalize_or_zero();
        let cam_up = (up0 * cr - right0 * sr).normalize_or_zero();
        (cam_dir, cam_right, cam_up)
    }

    /// 将归一化屏幕拖拽增量 `(dx_norm, dy_norm)`（`+x` 向右、`+y` 向下，相对于视口绘制宽高 `0..1`）
    /// 换算为注视目标点在世界空间的 1:1 跟手平移量。
    #[allow(clippy::too_many_arguments)]
    pub fn pan_target_delta(
        yaw_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
        zoom: f32,
        base_distance: f32,
        fov_deg: f32,
        aspect: f32,
        dx_norm: f32,
        dy_norm: f32,
    ) -> Vec3 {
        if !dx_norm.is_finite() || !dy_norm.is_finite() {
            return Vec3::ZERO;
        }
        let dist = (base_distance / zoom.clamp(0.35, 4.5)).clamp(0.28, 6.5);
        let fov_rad = fov_deg.clamp(16.0, 85.0).to_radians();
        let safe_aspect = if aspect.is_finite() && aspect > 1e-4 {
            aspect
        } else {
            1.0
        };
        let visible_h = 2.0 * dist * (fov_rad * 0.5).tan();
        let visible_w = visible_h * safe_aspect;
        let (_, cam_right, cam_up) = Self::camera_basis_rolled(yaw_deg, pitch_deg, roll_deg);
        // 拖拽向右 (+dx) -> 画面中的人偶向右移动 -> 相机及注视点沿 -cam_right 平移
        // 拖拽向下 (+dy) -> 画面中的人偶向下移动 -> 相机及注视点沿 +cam_up 平移
        -cam_right * (dx_norm * visible_w) + cam_up * (dy_norm * visible_h)
    }

    /// 提取共享二分/线稿风格化参数包
    pub fn stylized_params(&self) -> crate::stylized_shading::StylizedShadingParams {
        crate::stylized_shading::StylizedShadingParams {
            notan_threshold: self.notan_threshold,
            line_width: self.line_width,
            line_threshold_deg: self.line_threshold_deg,
            line_shade: self.line_shade,
            toon_steps: self.toon_steps,
        }
    }
}

impl Default for AnimePoseRenderParams {
    fn default() -> Self {
        let (yaw, pitch, dist, ty, fov) = AnimeCameraPreset::FrontFull.default_camera();
        Self {
            pose_id: "stand_natural".to_string(),
            custom_pose: None,
            left_hand: AnimeHandPose::default(),
            right_hand: AnimeHandPose::default(),
            body_shape: AnimeBodyShapeParams::default(),
            yaw_deg: yaw,
            pitch_deg: pitch,
            roll_deg: 0.0,
            zoom: 1.0,
            base_distance: dist,
            target_x: 0.0,
            target_y: ty,
            target_z: 0.0,
            fov_deg: fov,
            render_mode: AnimeRenderMode::Cel,
            lighting_preset: AnimeLightingPreset::Sun,
            sun_time_hours: 10.5,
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
            transparent_bg: false,
            supersample_2x: false,
            notan_threshold: default_notan_threshold(),
            line_width: default_line_width(),
            line_threshold_deg: default_line_threshold_deg(),
            line_shade: default_line_shade(),
            toon_steps: default_toon_steps(),
        }
    }
}

/// 演算后的有效光影氛围
#[derive(Debug, Clone, Copy)]
pub struct ResolvedAnimeLighting {
    pub key_dir: Vec3,
    pub key_color: Vec3,
    pub shadow_color: Vec3,
    pub rim_color: Vec3,
    pub rim_strength: f32,
    pub secondary_rim_dir: Vec3,
    pub secondary_rim_color: Vec3,
    pub secondary_rim_strength: f32,
    pub cel_threshold: f32,
    pub bg_top: Vec3,
    pub bg_bottom: Vec3,
    pub sun_elevation_deg: f32,
    pub sun_azimuth_deg: f32,
}

/// 根据预设打光类型与环境参数（含太阳时间）计算完整光照方向、冷暖光色、暗部色与边缘光
pub fn resolve_anime_lighting(
    params: &AnimePoseRenderParams,
    camera_dir_from_target: Vec3,
) -> ResolvedAnimeLighting {
    let amb = params.ambient_strength.clamp(0.0, 1.0);
    let cam_yaw = camera_dir_from_target
        .x
        .atan2(camera_dir_from_target.z)
        .to_degrees();

    let (
        az_deg,
        el_deg,
        key_col,
        shadow_col,
        rim_col,
        rim_mul,
        sec_dir,
        sec_col,
        sec_str,
        thr,
        bg_t,
        bg_b,
    ) = match params.lighting_preset {
        AnimeLightingPreset::Sun => {
            // 太阳时间 5.0..=20.0 -> 日照弧线（正午 12.5 最高 ~74°，日出/日落低至 ~6°）
            let h = params.sun_time_hours.clamp(5.0, 20.0);
            let day_t = ((h - 5.5) / 14.0).clamp(0.0, 1.0); // 0=日出, 0.5=正午, 1=日落
            let sun_arc = (day_t * PI).sin().max(0.0);
            let el = -4.0 + sun_arc.powf(0.85) * 76.0;
            // 上午偏东 (+X)，下午偏西 (-X) + 用户偏移角
            let az = (95.0 - day_t * 190.0) + params.sun_azimuth_offset_deg;

            // 按时间段平滑插值冷暖光色、阴影色与背景氛围
            let (k_col, s_col, r_col, bt, bb) = if h < 7.5 {
                // 晨曦：柔暖粉金光 + 清冷蓝紫影
                let t = ((h - 5.0) / 2.5).clamp(0.0, 1.0);
                (
                    Vec3::new(1.06, 0.84, 0.72).lerp(Vec3::new(1.04, 0.96, 0.90), t),
                    Vec3::new(0.60, 0.64, 0.82).lerp(Vec3::new(0.70, 0.70, 0.82), t),
                    Vec3::new(1.00, 0.85, 0.74),
                    Vec3::new(0.14, 0.16, 0.25),
                    Vec3::new(0.22, 0.19, 0.26),
                )
            } else if h < 15.5 {
                // 上午至正午：干净明快日光
                let noon = 1.0 - ((h - 12.5).abs() / 4.0).clamp(0.0, 1.0);
                (
                    Vec3::new(1.02, 0.99, 0.96).lerp(Vec3::new(1.04, 1.03, 1.01), noon),
                    Vec3::new(0.72, 0.70, 0.80).lerp(Vec3::new(0.66, 0.69, 0.80), noon),
                    Vec3::new(1.00, 0.97, 0.91),
                    Vec3::new(0.13, 0.16, 0.22),
                    Vec3::new(0.17, 0.19, 0.25),
                )
            } else if h < 18.8 {
                // 黄金时刻 / 日落晚霞：暖金橘光 + 暮紫蓝暗部
                let t = ((h - 15.5) / 3.3).clamp(0.0, 1.0);
                (
                    Vec3::new(1.02, 0.98, 0.93).lerp(Vec3::new(1.12, 0.76, 0.56), t),
                    Vec3::new(0.70, 0.69, 0.80).lerp(Vec3::new(0.56, 0.52, 0.74), t),
                    Vec3::new(1.05, 0.80, 0.58),
                    Vec3::new(0.16, 0.14, 0.23),
                    Vec3::new(0.26, 0.17, 0.21),
                )
            } else {
                // 暮光蓝调：深蓝紫柔光
                let t = ((h - 18.8) / 1.2).clamp(0.0, 1.0);
                (
                    Vec3::new(1.02, 0.74, 0.62).lerp(Vec3::new(0.72, 0.80, 1.02), t),
                    Vec3::new(0.54, 0.52, 0.74).lerp(Vec3::new(0.42, 0.48, 0.68), t),
                    Vec3::new(0.78, 0.85, 1.05),
                    Vec3::new(0.09, 0.11, 0.18),
                    Vec3::new(0.14, 0.14, 0.22),
                )
            };
            // 环境光亮度提升暗部明度
            let s_lifted = s_col.lerp(Vec3::new(0.86, 0.85, 0.90), amb * 0.45);
            let rim_boost = if h < 7.5 || (h >= 16.5 && h <= 19.0) {
                1.35
            } else {
                1.0
            };
            (
                az,
                el,
                k_col,
                s_lifted,
                r_col,
                rim_boost,
                Vec3::Y,
                Vec3::ZERO,
                0.0,
                params.cel_threshold,
                bt,
                bb,
            )
        }
        AnimeLightingPreset::Studio => {
            let az = if params.follow_camera_light {
                cam_yaw + params.light_azimuth_deg
            } else {
                params.light_azimuth_deg
            };
            let s_col = Vec3::new(0.69, 0.67, 0.77).lerp(Vec3::new(0.85, 0.84, 0.89), amb * 0.5);
            (
                az,
                params.light_elevation_deg,
                Vec3::new(1.01, 1.00, 0.99),
                s_col,
                Vec3::new(1.0, 0.96, 0.90),
                1.0,
                light_dir_from_angles(az - 130.0, 18.0),
                Vec3::new(0.86, 0.91, 1.0),
                0.22 * amb,
                params.cel_threshold,
                Vec3::new(0.12, 0.13, 0.17),
                Vec3::new(0.17, 0.18, 0.23),
            )
        }
        AnimeLightingPreset::Backlight => {
            let az = cam_yaw + 155.0 + params.light_azimuth_deg * 0.35;
            let el = params.light_elevation_deg.clamp(5.0, 70.0);
            let s_col = Vec3::new(0.58, 0.60, 0.74).lerp(Vec3::new(0.76, 0.77, 0.86), amb * 0.55);
            (
                az,
                el,
                Vec3::new(1.08, 1.01, 0.92),
                s_col,
                Vec3::new(1.12, 0.96, 0.78),
                1.85,
                light_dir_from_angles(cam_yaw, 12.0),
                Vec3::new(0.78, 0.84, 0.96),
                0.18 * amb,
                params.cel_threshold + 0.08,
                Vec3::new(0.10, 0.12, 0.18),
                Vec3::new(0.20, 0.18, 0.22),
            )
        }
        AnimeLightingPreset::TopDrama => {
            let az = if params.follow_camera_light {
                cam_yaw + params.light_azimuth_deg * 0.4
            } else {
                params.light_azimuth_deg
            };
            let el = params.light_elevation_deg.clamp(48.0, 86.0);
            let s_col = Vec3::new(0.52, 0.53, 0.66).lerp(Vec3::new(0.72, 0.73, 0.82), amb * 0.45);
            (
                az,
                el,
                Vec3::new(1.05, 1.02, 0.97),
                s_col,
                Vec3::new(0.95, 0.96, 1.02),
                1.1,
                Vec3::Y,
                Vec3::ZERO,
                0.0,
                params.cel_threshold + 0.06,
                Vec3::new(0.08, 0.09, 0.13),
                Vec3::new(0.13, 0.14, 0.19),
            )
        }
        AnimeLightingPreset::Moonlight => {
            let az = if params.follow_camera_light {
                cam_yaw + params.light_azimuth_deg
            } else {
                params.light_azimuth_deg
            };
            let s_col = Vec3::new(0.40, 0.46, 0.68).lerp(Vec3::new(0.58, 0.64, 0.82), amb * 0.5);
            (
                az,
                params.light_elevation_deg.clamp(12.0, 75.0),
                Vec3::new(0.84, 0.92, 1.12),
                s_col,
                Vec3::new(0.78, 0.92, 1.18),
                1.45,
                Vec3::Y,
                Vec3::ZERO,
                0.0,
                params.cel_threshold + 0.02,
                Vec3::new(0.06, 0.08, 0.15),
                Vec3::new(0.11, 0.14, 0.24),
            )
        }
        AnimeLightingPreset::NeonDual => {
            let az = if params.follow_camera_light {
                cam_yaw + params.light_azimuth_deg
            } else {
                params.light_azimuth_deg
            };
            let s_col = Vec3::new(0.54, 0.48, 0.72).lerp(Vec3::new(0.70, 0.64, 0.84), amb * 0.45);
            (
                az,
                params.light_elevation_deg.clamp(-10.0, 55.0),
                Vec3::new(0.78, 1.02, 1.14), // 青蓝主光
                s_col,
                Vec3::new(0.62, 1.04, 1.18),
                1.35,
                light_dir_from_angles(az + 165.0, 14.0),
                Vec3::new(1.16, 0.52, 0.88), // 玫红对向霓虹轮廓光
                0.78 * (0.45 + 0.55 * params.rim_strength.clamp(0.0, 1.5)),
                params.cel_threshold,
                Vec3::new(0.08, 0.09, 0.17),
                Vec3::new(0.18, 0.10, 0.20),
            )
        }
    };

    ResolvedAnimeLighting {
        key_dir: light_dir_from_angles(az_deg, el_deg),
        key_color: key_col,
        shadow_color: shadow_col,
        rim_color: rim_col,
        rim_strength: (params.rim_strength * rim_mul).clamp(0.0, 1.6),
        secondary_rim_dir: sec_dir,
        secondary_rim_color: sec_col,
        secondary_rim_strength: sec_str,
        cel_threshold: thr.clamp(-0.6, 0.6),
        bg_top: bg_t,
        bg_bottom: bg_b,
        sun_elevation_deg: el_deg,
        sun_azimuth_deg: az_deg,
    }
}

#[inline]
pub(crate) fn light_dir_from_angles(az_deg: f32, el_deg: f32) -> Vec3 {
    let az = az_deg.to_radians();
    let el = el_deg.to_radians();
    let ce = el.cos();
    Vec3::new(ce * az.sin(), el.sin(), ce * az.cos()).normalize_or_zero()
}

/// 主渲染入口：输出直通 RGBA8 缓冲区 `(width * height * 4)`（纯净无参考图叠影、无 Gizmo，供画布烘焙、PNG 导出与悬浮卡共用）

pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if (e1 - e0).abs() < 1e-8 {
        return if x >= e1 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn smootherstep01(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    c * c * c * (c * (c * 6.0 - 15.0) + 10.0)
}

fn locate_desc_interval(axis: &[f32], value: f32) -> (usize, usize, f32) {
    let last = axis.len() - 1;
    if value >= axis[0] {
        return (0, 0, 0.0);
    }
    if value <= axis[last] {
        return (last, last, 0.0);
    }
    for i in 0..last {
        let hi = axis[i];
        let lo = axis[i + 1];
        if value <= hi && value >= lo {
            let span = hi - lo;
            let t = if span > 1e-6 {
                (hi - value) / span
            } else {
                0.0
            };
            return (i, i + 1, t);
        }
    }
    (last, last, 0.0)
}

pub(crate) fn evaluate_grid_6x7_weights(
    yaw_deg: f32,
    pitch_deg: f32,
    strength: f32,
    out: &mut HashMap<String, f32>,
) {
    let back_fade = 1.0 - smoothstep(105.0, 145.0, yaw_deg.abs());
    if back_fade <= 1e-5 {
        return;
    }
    let eval_yaw = yaw_deg.clamp(-90.0, 90.0);
    let eval_pitch = pitch_deg.clamp(GRID_PITCHES[5], GRID_PITCHES[0]);
    let (r0, r1, t_row) = locate_desc_interval(&GRID_PITCHES, eval_pitch);
    let (c0, c1, t_col) = locate_desc_interval(&GRID_YAWS, eval_yaw);

    let u_row = smootherstep01(t_row);
    let u_col = smootherstep01(t_col);
    let wr0 = 1.0 - u_row;
    let wr1 = u_row;
    let wc0 = 1.0 - u_col;
    let wc1 = u_col;
    let scale = strength * back_fade;

    let corners = [
        (r0, c0, wr0 * wc0),
        (r0, c1, wr0 * wc1),
        (r1, c0, wr1 * wc0),
        (r1, c1, wr1 * wc1),
    ];
    for (ri, ci, w) in corners {
        if w <= 1e-6 || (ri == 2 && ci == 3) {
            continue;
        }
        let key = format!("vd_g_r{}_c{}", ri + 1, ci + 1);
        *out.entry(key).or_insert(0.0) += w * scale;
    }
}

pub(crate) fn evaluate_classic_rbf_weights(
    yaw_deg: f32,
    pitch_deg: f32,
    sigma_deg: f32,
    strength: f32,
    out: &mut HashMap<String, f32>,
) {
    let back_fade = 1.0 - smoothstep(105.0, 145.0, yaw_deg.abs());
    if back_fade <= 1e-5 {
        return;
    }
    let eval_yaw = yaw_deg.clamp(-90.0, 90.0);
    let support_r = (sigma_deg * 1.65).max(46.0);
    let wendland = |dist: f32| -> f32 {
        let u = dist / support_r;
        let core = if u < 1.0 {
            (1.0 - u).powi(4) * (4.0 * u + 1.0)
        } else {
            0.0
        };
        core + 1e-4 * (-(dist * dist) / (2.0 * 48.0 * 48.0)).exp()
    };

    let d0 = (eval_yaw * eval_yaw + (pitch_deg * 1.15).powi(2)).sqrt();
    let mut sum = wendland(d0);
    let mut raws = Vec::with_capacity(CLASSIC_RBF_ANCHORS.len());
    for &(name, ay, ap) in CLASSIC_RBF_ANCHORS {
        let dy = eval_yaw - ay;
        let dp = (pitch_deg - ap) * 1.15;
        let w = wendland((dy * dy + dp * dp).sqrt());
        raws.push((name, w));
        sum += w;
    }
    let scale = (strength * back_fade) / sum.max(1e-6);
    for (name, w) in raws {
        if w * scale > 1e-4 {
            out.insert(name.to_string(), w * scale);
        }
    }
}

pub(crate) fn evaluate_anime_feature_weights(
    yaw_deg: f32,
    strength: f32,
    eye_counter_persp: f32,
    mouth_shift: f32,
    out: &mut HashMap<String, f32>,
) {
    let abs_yaw = yaw_deg.abs();
    let back_fade = 1.0 - smoothstep(105.0, 145.0, abs_yaw);
    if back_fade <= 1e-5 {
        return;
    }
    let eff = strength * back_fade;
    let eye_bell =
        (smoothstep(14.0, 44.0, abs_yaw) * (1.0 - smoothstep(66.0, 90.0, abs_yaw))).clamp(0.0, 1.0);
    let mouth_bell = (smoothstep(24.0, 62.0, abs_yaw) * (1.0 - smoothstep(82.0, 108.0, abs_yaw)))
        .clamp(0.0, 1.0);
    if yaw_deg > 0.0 {
        out.insert("vd_eye_far_r".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_r".into(), mouth_bell * mouth_shift * eff);
    } else if yaw_deg < 0.0 {
        out.insert("vd_eye_far_l".into(), eye_bell * eye_counter_persp * eff);
        out.insert("vd_mouth_shift_l".into(), mouth_bell * mouth_shift * eff);
    }
}

/// 1:1 复刻 `algorithms.js:createProceduralFaceSdfTexture`（256×256 单通道阈值图）
pub(crate) fn build_procedural_face_sdf(size: u32) -> Vec<f32> {
    let mut data = vec![0.5f32; (size * size) as usize];
    for iy in 0..size {
        let v = iy as f32 / (size - 1) as f32;
        let ny = (v - 0.5) * 2.0;
        for ix in 0..size {
            let u = ix as f32 / (size - 1) as f32;
            let mut thr = 1.0 - u;
            let nose_w = (-((ny + 0.14) / 0.22).powi(2)).exp();
            let nose_x = (-((u - 0.52) / 0.14).powi(2)).exp();
            thr += 0.14 * nose_w * nose_x;

            let brow_w = (-((ny - 0.24) / 0.16).powi(2)).exp();
            thr += 0.07 * brow_w * (1.0 - (u - 0.5).abs() * 1.4).max(0.0);

            let cheek_w = (-((ny + 0.24) / 0.28).powi(2)).exp();
            let cheek_x = (-((u - 0.72) / 0.20).powi(2)).exp();
            thr += 0.09 * cheek_w * cheek_x;

            let chin_w = (-((ny + 0.72) / 0.18).powi(2)).exp();
            let chin_x = (-((u - 0.5) / 0.25).powi(2)).exp();
            thr -= 0.05 * chin_w * chin_x;

            let forehead_w = ((ny - 0.35) / 0.65).clamp(0.0, 1.0);
            thr += 0.04 * forehead_w * (1.0 - (u - 0.5).abs() * 1.2).max(0.0);

            data[(iy * size + ix) as usize] = thr.clamp(0.02, 0.98);
        }
    }
    data
}

#[inline]
pub(crate) fn sample_face_sdf(sdf: &[f32], size: u32, u: f32, v: f32) -> f32 {
    if size == 0 || sdf.is_empty() {
        return 0.5;
    }
    let s = size as f32;
    let x = (u.clamp(0.0, 1.0) * (s - 1.0)) as u32;
    let y = (v.clamp(0.0, 1.0) * (s - 1.0)) as u32;
    sdf[(y * size + x) as usize]
}

