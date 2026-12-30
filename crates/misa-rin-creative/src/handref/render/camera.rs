use glam::Vec3;

use super::{
    DEFAULT_CAMERA_FILL, DEG_TO_RAD, MAX_CAMERA_DIST, MAX_FOV_DEG, MIN_CAMERA_DIST, MIN_FOV_DEG,
    NEAR_PLANE,
};
use crate::handref::types::{HandRefCamera, HandRefLight};

/// Lighting preset descriptor matching HandRef's 6 presets.
#[derive(Debug, Clone, Copy)]
pub struct HandRefLightPreset {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    pub rim: f32,
}

impl HandRefLightPreset {
    /// Apply this preset's direction and rim onto an existing `HandRefLight`, keeping key/ambient.
    pub fn apply_to(self, base: HandRefLight) -> HandRefLight {
        HandRefLight {
            azimuth_deg: self.azimuth_deg,
            elevation_deg: self.elevation_deg,
            rim: self.rim,
            ..base
        }
    }
}

/// All 6 HandRef lighting presets (`rembrandt`, `side`, `front`, `top`, `under`, `back`).
pub const HANDREF_LIGHT_PRESETS: [HandRefLightPreset; 6] = [
    HandRefLightPreset {
        id: "rembrandt",
        name_zh: "伦勃朗光",
        name_en: "Rembrandt",
        azimuth_deg: -45.0,
        elevation_deg: 40.0,
        rim: 0.2,
    },
    HandRefLightPreset {
        id: "side",
        name_zh: "侧光",
        name_en: "Side",
        azimuth_deg: -90.0,
        elevation_deg: 10.0,
        rim: 0.2,
    },
    HandRefLightPreset {
        id: "front",
        name_zh: "顺光",
        name_en: "Front",
        azimuth_deg: 0.0,
        elevation_deg: 15.0,
        rim: 0.0,
    },
    HandRefLightPreset {
        id: "top",
        name_zh: "顶光",
        name_en: "Top",
        azimuth_deg: 0.0,
        elevation_deg: 80.0,
        rim: 0.2,
    },
    HandRefLightPreset {
        id: "under",
        name_zh: "底光",
        name_en: "Under",
        azimuth_deg: 20.0,
        elevation_deg: -55.0,
        rim: 0.2,
    },
    HandRefLightPreset {
        id: "back",
        name_zh: "逆光",
        name_en: "Backlight",
        azimuth_deg: 160.0,
        elevation_deg: 25.0,
        rim: 1.2,
    },
];

pub fn light_preset_by_id(id: &str) -> Option<&'static HandRefLightPreset> {
    HANDREF_LIGHT_PRESETS.iter().find(|p| p.id == id)
}

// ───────────────────────────── Camera Helpers & Auto-Framing ─────────────────────────────

#[derive(Debug, Clone, Copy)]
pub(super) struct CameraBasis {
    pub(super) eye: Vec3,
    pub(super) right: Vec3,
    pub(super) up: Vec3,
    pub(super) back: Vec3,
    pub(super) focal_y: f32,
    pub(super) aspect: f32,
}

impl CameraBasis {
    pub(super) fn from_camera(camera: &HandRefCamera, width: u32, height: u32) -> Self {
        let aspect = (width.max(1) as f32) / (height.max(1) as f32);
        Self::from_camera_aspect(camera, aspect)
    }

    fn from_camera_aspect(camera: &HandRefCamera, aspect: f32) -> Self {
        let eye = Vec3::from_array(camera.eye);
        let target = Vec3::from_array(camera.target);
        let mut back = (eye - target).normalize_or_zero();
        if back.length_squared() < 1e-8 {
            back = Vec3::Z;
        }
        let mut up_hint = Vec3::from_array(camera.up).normalize_or_zero();
        if up_hint.length_squared() < 1e-8 {
            up_hint = Vec3::Y;
        }
        let mut right = up_hint.cross(back);
        if right.length_squared() < 1e-8 {
            let fallback = if back.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            right = fallback.cross(back);
        }
        right = right.normalize();
        let up = back.cross(right).normalize();
        let fov_rad = camera.fov_deg.clamp(5.0, 140.0) * DEG_TO_RAD;
        let focal_y = 1.0 / (fov_rad * 0.5).tan();
        let aspect = if aspect.is_finite() && aspect > 1e-4 {
            aspect
        } else {
            1.0
        };
        Self {
            eye,
            right,
            up,
            back,
            focal_y,
            aspect,
        }
    }

    #[inline]
    pub(super) fn world_to_view(&self, p: Vec3) -> Vec3 {
        let rel = p - self.eye;
        Vec3::new(rel.dot(self.right), rel.dot(self.up), rel.dot(self.back))
    }

    #[inline]
    pub(super) fn world_dir_to_view(&self, d: Vec3) -> Vec3 {
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.back))
    }

    #[inline]
    pub(super) fn view_dir_to_world(&self, d: Vec3) -> Vec3 {
        self.right * d.x + self.up * d.y + self.back * d.z
    }
}

/// Orbit camera around `target` using spherical yaw/pitch deltas (radians), keeping `up` upright.
pub fn orbit_camera(
    camera: &HandRefCamera,
    delta_yaw_rad: f32,
    delta_pitch_rad: f32,
) -> HandRefCamera {
    let eye = Vec3::from_array(camera.eye);
    let target = Vec3::from_array(camera.target);
    let offset = eye - target;
    let dist = offset.length().clamp(MIN_CAMERA_DIST, MAX_CAMERA_DIST);
    let basis = CameraBasis::from_camera(camera, 1, 1);

    let world_up = Vec3::from_array(camera.up).normalize_or_zero();
    let up_axis = if world_up.length_squared() > 1e-8 {
        world_up
    } else {
        Vec3::Y
    };

    // Yaw around up axis, pitch around camera right axis (clamped away from poles)
    let yaw_q = glam::Quat::from_axis_angle(up_axis, -delta_yaw_rad);
    let mut dir = (yaw_q * basis.back).normalize();
    let right_after_yaw = (yaw_q * basis.right).normalize();

    let cur_elev = dir.dot(up_axis).clamp(-1.0, 1.0).asin();
    let max_elev = 88.0 * DEG_TO_RAD;
    let new_elev = (cur_elev + delta_pitch_rad).clamp(-max_elev, max_elev);
    let applied_pitch = new_elev - cur_elev;
    // Right-hand rule around `right_after_yaw`: negative angle rotates `back` toward `+up_axis`
    // (increases elevation), matching `trackball_orbit_camera` and `new_elev = cur_elev + delta`.
    let pitch_q = glam::Quat::from_axis_angle(right_after_yaw, -applied_pitch);
    dir = (pitch_q * dir).normalize();

    let new_eye = target + dir * dist;
    HandRefCamera {
        eye: [new_eye.x, new_eye.y, new_eye.z],
        target: camera.target,
        up: [up_axis.x, up_axis.y, up_axis.z],
        fov_deg: camera.fov_deg,
    }
}

/// Free trackball-style orbit around `target` (rotates both eye and camera up vector, allowing
/// upside-down hand inspection without gimbal lock).
pub fn trackball_orbit_camera(
    camera: &HandRefCamera,
    delta_x_rad: f32,
    delta_y_rad: f32,
) -> HandRefCamera {
    let eye = Vec3::from_array(camera.eye);
    let target = Vec3::from_array(camera.target);
    let dist = (eye - target)
        .length()
        .clamp(MIN_CAMERA_DIST, MAX_CAMERA_DIST);
    let basis = CameraBasis::from_camera(camera, 1, 1);
    let rot = glam::Quat::from_axis_angle(basis.up, -delta_x_rad)
        * glam::Quat::from_axis_angle(basis.right, -delta_y_rad);
    let new_back = (rot * basis.back).normalize();
    let new_up = (rot * basis.up).normalize();
    let new_eye = target + new_back * dist;
    HandRefCamera {
        eye: [new_eye.x, new_eye.y, new_eye.z],
        target: camera.target,
        up: [new_up.x, new_up.y, new_up.z],
        fov_deg: camera.fov_deg,
    }
}

/// Pan camera and target along camera screen-space right/up axes (in world units).
pub fn pan_camera(camera: &HandRefCamera, delta_right: f32, delta_up: f32) -> HandRefCamera {
    let basis = CameraBasis::from_camera(camera, 1, 1);
    let shift = basis.right * delta_right + basis.up * delta_up;
    let new_eye = Vec3::from_array(camera.eye) + shift;
    let new_target = Vec3::from_array(camera.target) + shift;
    HandRefCamera {
        eye: [new_eye.x, new_eye.y, new_eye.z],
        target: [new_target.x, new_target.y, new_target.z],
        up: camera.up,
        fov_deg: camera.fov_deg,
    }
}

/// Zoom camera by scaling the eye-to-target distance by `factor` (`< 1` zooms in, `> 1` zooms out).
pub fn zoom_camera(camera: &HandRefCamera, factor: f32) -> HandRefCamera {
    let eye = Vec3::from_array(camera.eye);
    let target = Vec3::from_array(camera.target);
    let offset = eye - target;
    let dist = (offset.length() * factor.max(0.01)).clamp(MIN_CAMERA_DIST, MAX_CAMERA_DIST);
    let dir = offset.normalize_or_zero();
    let dir = if dir.length_squared() < 1e-8 {
        Vec3::Z
    } else {
        dir
    };
    let new_eye = target + dir * dist;
    HandRefCamera {
        eye: [new_eye.x, new_eye.y, new_eye.z],
        target: camera.target,
        up: camera.up,
        fov_deg: camera.fov_deg,
    }
}

/// Hitchcock / dolly zoom: change vertical FOV while adjusting camera distance so subject screen
/// size at `target` stays constant.
pub fn hitchcock_fov(camera: &HandRefCamera, new_fov_deg: f32) -> HandRefCamera {
    let clamped = new_fov_deg.clamp(MIN_FOV_DEG, MAX_FOV_DEG);
    if (clamped - camera.fov_deg).abs() < 1e-5 {
        return *camera;
    }
    let old_tan = (camera.fov_deg.clamp(MIN_FOV_DEG, MAX_FOV_DEG) * 0.5 * DEG_TO_RAD).tan();
    let new_tan = (clamped * 0.5 * DEG_TO_RAD).tan();
    let scale = old_tan / new_tan.max(1e-6);
    let eye = Vec3::from_array(camera.eye);
    let target = Vec3::from_array(camera.target);
    let new_eye = target + (eye - target) * scale;
    HandRefCamera {
        eye: [new_eye.x, new_eye.y, new_eye.z],
        target: camera.target,
        up: camera.up,
        fov_deg: clamped,
    }
}

/// Fit camera target and eye distance to enclose all 3D `points` inside `[-fill, +fill]` of the
/// perspective frustum while preserving the current viewing direction and `up` vector.
///
/// Direct 1:1 port of `fitPoints` in `CameraRig.ts:207-229`: folds each point's view-axis depth
/// into the four perspective frustum planes so near features (extended knees/hands, floor disc
/// front rim, raised elbows) never clip at any aspect ratio or FOV.
pub fn fit_camera_to_points(
    camera: &HandRefCamera,
    points: &[[f32; 3]],
    aspect: f32,
    fill: f32,
) -> HandRefCamera {
    if points.is_empty() {
        return *camera;
    }
    let aspect = if aspect.is_finite() && aspect > 1e-4 {
        aspect
    } else {
        1.0
    };
    let fill = if fill.is_finite() {
        fill.clamp(0.1, 1.0)
    } else {
        DEFAULT_CAMERA_FILL
    };
    let basis = CameraBasis::from_camera_aspect(camera, aspect);
    let fov_deg = camera.fov_deg.clamp(MIN_FOV_DEG, MAX_FOV_DEG);
    let tan_half = (fov_deg * 0.5 * DEG_TO_RAD).tan();
    let horizontal = (tan_half * aspect * fill).max(1e-5);
    let vertical = (tan_half * fill).max(1e-5);

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut any_finite = false;

    for &pt in points {
        let p = Vec3::from_array(pt);
        if !p.is_finite() {
            continue;
        }
        any_finite = true;
        let x = p.dot(basis.right);
        let y = p.dot(basis.up);
        let z = p.dot(basis.back);
        // Project the 4 perspective frustum planes by each point's view-axis depth `z`
        min = min.min(Vec3::new(x - z * horizontal, y - z * vertical, z));
        max = max.max(Vec3::new(x + z * horizontal, y + z * vertical, z));
    }

    if !any_finite {
        return *camera;
    }

    let size = max - min;
    let center_local = (min + max) * 0.5;
    let eye_z = (size.x / (2.0 * horizontal))
        .max(size.y / (2.0 * vertical))
        .max(max.z + NEAR_PLANE * 2.0);
    let distance = (eye_z - center_local.z).clamp(MIN_CAMERA_DIST, MAX_CAMERA_DIST);

    let new_target =
        basis.right * center_local.x + basis.up * center_local.y + basis.back * center_local.z;
    let new_eye = new_target + basis.back * distance;

    HandRefCamera {
        eye: [new_eye.x, new_eye.y, new_eye.z],
        target: [new_target.x, new_target.y, new_target.z],
        up: camera.up,
        fov_deg: camera.fov_deg,
    }
}

/// Cast a world-space ray `(origin, unit_dir)` from pixel coordinates `(u, v)` in
/// `[0..width, 0..height]` (origin top-left, +x right, +y down).
pub fn screen_ray(
    camera: &HandRefCamera,
    u: f32,
    v: f32,
    width: u32,
    height: u32,
) -> ([f32; 3], [f32; 3]) {
    let u_norm = u / width.max(1) as f32;
    let v_norm = v / height.max(1) as f32;
    screen_ray_uv(camera, u_norm, v_norm, width, height)
}

/// Cast a world-space ray `(origin, unit_dir)` from normalized screen UV `(u_norm, v_norm)` in
/// `[0.0..1.0]` (origin top-left).
pub fn screen_ray_uv(
    camera: &HandRefCamera,
    u_norm: f32,
    v_norm: f32,
    width: u32,
    height: u32,
) -> ([f32; 3], [f32; 3]) {
    let basis = CameraBasis::from_camera(camera, width, height);
    let ndc_x = 2.0 * u_norm - 1.0;
    let ndc_y = 1.0 - 2.0 * v_norm;
    let dir_view = Vec3::new(
        ndc_x * basis.aspect / basis.focal_y,
        ndc_y / basis.focal_y,
        -1.0,
    );
    let dir_world = basis.view_dir_to_world(dir_view).normalize();
    (
        [basis.eye.x, basis.eye.y, basis.eye.z],
        [dir_world.x, dir_world.y, dir_world.z],
    )
}

/// Project a world-space 3D point into pixel coordinates `[screen_x, screen_y, linear_depth]`
/// (origin top-left). Returns `None` if behind the near plane.
pub fn project_point(
    camera: &HandRefCamera,
    p: [f32; 3],
    width: u32,
    height: u32,
) -> Option<[f32; 3]> {
    let basis = CameraBasis::from_camera(camera, width, height);
    let pv = basis.world_to_view(Vec3::from_array(p));
    let z_dist = -pv.z;
    if z_dist <= NEAR_PLANE {
        return None;
    }
    let ndc_x = (pv.x * basis.focal_y / basis.aspect) / z_dist;
    let ndc_y = (pv.y * basis.focal_y) / z_dist;
    let sx = (ndc_x * 0.5 + 0.5) * width.max(1) as f32;
    let sy = (0.5 - ndc_y * 0.5) * height.max(1) as f32;
    Some([sx, sy, z_dist])
}

// ───────────────────────────── Color & Tone Mapping ─────────────────────────────

#[inline]
pub(super) fn srgb_to_linear_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub(super) fn linear_to_srgb_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
pub(super) fn srgb_to_linear(v: Vec3) -> Vec3 {
    Vec3::new(
        srgb_to_linear_channel(v.x),
        srgb_to_linear_channel(v.y),
        srgb_to_linear_channel(v.z),
    )
}

#[inline]
pub(super) fn linear_to_srgb(v: Vec3) -> Vec3 {
    Vec3::new(
        linear_to_srgb_channel(v.x),
        linear_to_srgb_channel(v.y),
        linear_to_srgb_channel(v.z),
    )
}

/// Khronos PBR Neutral tone mapping (matches Three.js `NeutralToneMapping`).
#[inline]
pub(super) fn neutral_tone_mapping(color: Vec3) -> Vec3 {
    let start_compression = 0.76f32;
    let desaturation = 0.15f32;
    let x = color.x.min(color.y).min(color.z);
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let mut c = color - Vec3::splat(offset);
    let peak = c.x.max(c.y).max(c.z);
    if peak < start_compression {
        return c.max(Vec3::ZERO);
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    c *= new_peak / peak;
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    c.lerp(Vec3::splat(new_peak), g).max(Vec3::ZERO)
}

#[inline]
pub(super) fn to_u8(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
