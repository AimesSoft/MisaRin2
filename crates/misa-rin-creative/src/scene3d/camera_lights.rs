use glam::{Mat4, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::anime_pose::{
    AnimeLightingPreset, AnimePoseRenderParams, ResolvedAnimeLighting, resolve_anime_lighting,
};

use super::{Scene3dCamera, Scene3dRenderParams};

#[derive(Clone, Copy)]
pub(crate) struct CameraMatrices {
    pub(crate) cam_pos: Vec3,
    pub(crate) cam_dir: Vec3,
    pub(crate) view: Mat4,
    pub(crate) proj: Mat4,
    pub(crate) view_proj: Mat4,
    pub(crate) fov_rad: f32,
}

pub(crate) fn compute_camera_matrices(
    camera: &Scene3dCamera,
    canvas_w: u32,
    canvas_h: u32,
) -> CameraMatrices {
    let w = canvas_w.max(1) as f32;
    let h = canvas_h.max(1) as f32;
    let base_dist = camera.distance.clamp(0.35, 25.0);
    let base_fov_deg = camera.fov_deg.clamp(15.0, 85.0);
    let mp = camera.manga_perspective.clamp(0.0, 1.0);

    let (eff_fov_rad, eff_dist, z_exag_mat) = if mp <= 1e-5 {
        (base_fov_deg.to_radians(), base_dist, Mat4::IDENTITY)
    } else {
        // 漫画透视：Dolly-Zoom 广角拉焦（主体中心画面占比保持稳定，近处剧烈放大）+ 可逆视图 Z 纵深拉伸
        let eff_fov_deg = (base_fov_deg + mp * 44.0).clamp(15.0, 118.0);
        let base_tan = (base_fov_deg.to_radians() * 0.5).tan();
        let eff_tan = (eff_fov_deg.to_radians() * 0.5).tan();
        let dist_dolly = (base_dist * (base_tan / eff_tan.max(1e-4))).max(0.55);
        let z_stretch = 1.0 + mp * 0.35;
        let z_mat = Mat4::from_translation(Vec3::new(0.0, 0.0, -dist_dolly))
            * Mat4::from_scale(Vec3::new(1.0, 1.0, z_stretch))
            * Mat4::from_translation(Vec3::new(0.0, 0.0, dist_dolly));
        (eff_fov_deg.to_radians(), dist_dolly, z_mat)
    };

    let yaw_r = camera.yaw_deg.to_radians();
    let pitch_r = camera.pitch_deg.clamp(-84.0, 84.0).to_radians();
    let roll_r = camera.roll_deg.to_radians();
    let cp = pitch_r.cos();
    let cam_dir = Vec3::new(cp * yaw_r.sin(), -pitch_r.sin(), cp * yaw_r.cos()).normalize();
    let cam_pos = cam_dir * eff_dist;

    let right = Vec3::Y.cross(cam_dir).normalize_or_zero();
    let right = if right.length_squared() > 1e-6 {
        right
    } else {
        Vec3::X
    };
    let up0 = cam_dir.cross(right).normalize_or_zero();
    let up = (up0 * roll_r.cos() + right * roll_r.sin()).normalize_or_zero();

    let view = Mat4::look_at_rh(cam_pos, Vec3::ZERO, up);
    let aspect = w / h;
    let base_proj = Mat4::perspective_rh(eff_fov_rad, aspect, 0.05, 60.0);
    // 画布像素平移作为主点偏移编码进投影矩阵，确保光栅化/回投/透视尺共用严格同一 view_proj
    let pan_mat = Mat4::from_translation(Vec3::new(
        camera.pan_x * 2.0 / w,
        -camera.pan_y * 2.0 / h,
        0.0,
    ));
    let proj = pan_mat * base_proj * z_exag_mat;
    let view_proj = proj * view;

    CameraMatrices {
        cam_pos,
        cam_dir,
        view,
        proj,
        view_proj,
        fov_rad: eff_fov_rad,
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ResolvedDualLights {
    pub(crate) base: ResolvedAnimeLighting,
    pub(crate) key_enabled: bool,
    pub(crate) key_dir: Vec3,
    pub(crate) key_color: Vec3,
    pub(crate) fill_enabled: bool,
    pub(crate) fill_dir: Vec3,
    pub(crate) fill_color: Vec3,
}

pub(crate) fn resolve_scene3d_dual_lights(
    params: &Scene3dRenderParams,
    cam_dir: Vec3,
) -> ResolvedDualLights {
    let preset = match params.light_preset {
        0 => AnimeLightingPreset::Sun,
        1 => AnimeLightingPreset::Studio,
        2 => AnimeLightingPreset::Backlight,
        3 => AnimeLightingPreset::TopDrama,
        4 => AnimeLightingPreset::Moonlight,
        _ => AnimeLightingPreset::NeonDual,
    };
    let mut ap = AnimePoseRenderParams::default();
    ap.lighting_preset = preset;
    ap.sun_time_hours = params.sun_time_hours;
    ap.light_azimuth_deg = params.light_azimuth_deg;
    ap.light_elevation_deg = params.light_elevation_deg;
    ap.follow_camera_light = params.follow_camera_light;
    ap.ambient_strength = params.ambient_strength;
    ap.rim_strength = params.rim_strength;
    ap.cel_threshold = params.cel_threshold;
    let base = resolve_anime_lighting(&ap, cam_dir);

    let key_enabled = params.key_light_enabled && params.key_light_intensity > 1e-4;
    let key_tint = Vec3::from_array(params.key_light_color).clamp(Vec3::ZERO, Vec3::splat(4.0));
    let key_int = params.key_light_intensity.clamp(0.0, 4.0);
    let key_color = if key_enabled {
        base.key_color * key_tint * key_int
    } else {
        Vec3::ZERO
    };

    let fill_enabled = params.fill_light_enabled && params.fill_light_intensity > 1e-4;
    let fill_dir = if fill_enabled {
        let az = params.fill_light_azimuth_deg.to_radians();
        let el = params
            .fill_light_elevation_deg
            .clamp(-85.0, 85.0)
            .to_radians();
        let ce = el.cos();
        let local_d = Vec3::new(ce * az.sin(), el.sin(), ce * az.cos()).normalize_or_zero();
        if params.follow_camera_light {
            let fwd = cam_dir.normalize_or_zero();
            let right = Vec3::Y.cross(fwd).normalize_or_zero();
            let right = if right.length_squared() > 1e-6 {
                right
            } else {
                Vec3::X
            };
            let up = fwd.cross(right).normalize_or_zero();
            (right * local_d.x + up * local_d.y + fwd * local_d.z).normalize_or_zero()
        } else {
            local_d
        }
    } else {
        Vec3::Y
    };
    let fill_color = if fill_enabled {
        Vec3::from_array(params.fill_light_color).clamp(Vec3::ZERO, Vec3::splat(4.0))
            * params.fill_light_intensity.clamp(0.0, 4.0)
    } else {
        Vec3::ZERO
    };

    ResolvedDualLights {
        base,
        key_enabled,
        key_dir: base.key_dir,
        key_color,
        fill_enabled,
        fill_dir,
        fill_color,
    }
}


// ============================================================================
// 3D 相机一键同步 MisaRin2 透视尺
// ============================================================================

/// 同步到 MisaRin2 透视尺的 1/2/3 点灭点与地平线坐标（画布像素空间）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SyncedPerspectiveGuide {
    /// 1 = 一点透视, 2 = 两点透视, 3 = 三点透视
    pub mode: u8,
    pub horizon_y: f64,
    pub vp1: (f64, f64),
    pub vp2: Option<(f64, f64)>,
    pub vp3: Option<(f64, f64)>,
}

/// 用相机 `view_proj` 精确投影世界正交轴无穷远点 `(1,0,0,0)`, `(0,0,1,0)`, `(0,1,0,0)`，
/// 按偏航角与俯仰角自动输出 1 点、2 点或 3 点透视尺坐标（画布像素空间，带安全 clamp 防无穷远爆炸）。
pub fn compute_perspective_guide_from_camera(
    camera: &Scene3dCamera,
    canvas_w: u32,
    canvas_h: u32,
) -> SyncedPerspectiveGuide {
    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let wf = cw as f64;
    let hf = ch as f64;
    let cam = compute_camera_matrices(camera, cw, ch);
    let vp_mat = cam.view_proj;
    let max_coord = wf.max(hf) * 12.0;

    let project_inf_dir = |dir: Vec3| -> Option<(f64, f64)> {
        let clip = vp_mat * Vec4::new(dir.x, dir.y, dir.z, 0.0);
        if clip.w.abs() < 1e-4 {
            return None;
        }
        let ndc_x = (clip.x / clip.w) as f64;
        let ndc_y = (clip.y / clip.w) as f64;
        if !ndc_x.is_finite() || !ndc_y.is_finite() {
            return None;
        }
        let sx = ((ndc_x * 0.5 + 0.5) * wf).clamp(-max_coord, wf + max_coord);
        let sy = ((0.5 - ndc_y * 0.5) * hf).clamp(-max_coord, hf + max_coord);
        Some((sx, sy))
    };

    // 水平面正前方无穷远点确定精确地平线高度
    let yaw_r = camera.yaw_deg.to_radians();
    let horiz_fwd = Vec3::new(-yaw_r.sin(), 0.0, -yaw_r.cos());
    let horizon_pt = project_inf_dir(horiz_fwd).unwrap_or((wf * 0.5, hf * 0.5));
    let horizon_y = horizon_pt.1;

    let vp_x = project_inf_dir(Vec3::X);
    let vp_z = project_inf_dir(Vec3::Z);
    let vp_y = project_inf_dir(Vec3::Y);

    let yaw_rem = camera.yaw_deg.rem_euclid(90.0);
    let yaw_off_axis = yaw_rem.min(90.0 - yaw_rem);
    let abs_pitch = camera.pitch_deg.abs();

    // 选出最靠近画面中心的正交水平主轴灭点（用于 1 点透视）
    let center_dist = |p: (f64, f64)| (p.0 - wf * 0.5).hypot(p.1 - hf * 0.5);
    let primary_horiz = match (vp_x, vp_z) {
        (Some(px), Some(pz)) => {
            if center_dist(px) <= center_dist(pz) {
                px
            } else {
                pz
            }
        }
        (Some(px), None) => px,
        (None, Some(pz)) => pz,
        (None, None) => (wf * 0.5, horizon_y),
    };

    // 3 点透视：明显仰视或俯视（|pitch| >= 10°）且垂直灭点有效
    if abs_pitch >= 10.0 {
        if let Some(p3) = vp_y {
            let (p1, p2) = match (vp_x, vp_z) {
                (Some(a), Some(b)) if (a.0 - b.0).abs() > 1.0 => {
                    if a.0 <= b.0 {
                        (a, b)
                    } else {
                        (b, a)
                    }
                }
                _ => {
                    // 相机正对坐标轴且抬头/低头时，取对称水平灭点保证 3 点尺完整可用
                    let span = wf * 1.6;
                    (
                        (
                            (primary_horiz.0 - span).clamp(-max_coord, wf + max_coord),
                            horizon_y,
                        ),
                        (
                            (primary_horiz.0 + span).clamp(-max_coord, wf + max_coord),
                            horizon_y,
                        ),
                    )
                }
            };
            return SyncedPerspectiveGuide {
                mode: 3,
                horizon_y,
                vp1: p1,
                vp2: Some(p2),
                vp3: Some(p3),
            };
        }
    }

    // 2 点透视：水平偏离主轴（yaw_off_axis >= 6°）且 X/Z 两水平灭点均有效
    if yaw_off_axis >= 6.0 {
        if let (Some(a), Some(b)) = (vp_x, vp_z) {
            let (left, right) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            return SyncedPerspectiveGuide {
                mode: 2,
                horizon_y,
                vp1: left,
                vp2: Some(right),
                vp3: None,
            };
        }
    }

    // 1 点透视：平视正对主轴
    SyncedPerspectiveGuide {
        mode: 1,
        horizon_y,
        vp1: primary_horiz,
        vp2: None,
        vp3: None,
    }
}

