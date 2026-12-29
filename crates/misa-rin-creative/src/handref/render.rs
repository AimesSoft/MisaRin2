//! Universal HandRef 1:1 studio renderer and transparent-background canvas baking pipeline.
//!
//! Aligned 1:1 with the reference HandRef WebGL/Three.js rendering architecture:
//! - `Lighting.ts`: Three-point camera-relative lighting + `2048×2048` front-face orthographic
//!   shadow map (`SHADOW_EXTENT = 0.32`, `near = 0.05`, `far = 2.0`, `normalBias = 0.0015`,
//!   `bias = -0.0002`) with sub-texel `2×2` bilinear `5×5` Gaussian/disk PCF (`radius = 3`),
//!   6-panel `RoomEnvironment` PMREM studio IBL (diffuse irradiance + roughness-convolved specular
//!   & clearcoat softbox radiance), and `HemisphereLight('#f2f4ff', '#3a3430')`;
//! - `materials.ts` & `Shading.ts`: Physical `RE_Direct_Skin` subsurface scattering (wrap
//!   terminator + backlight transmission), physical `FabricFinish` (GGX specular with
//!   `KHR_materials_specular`, GGX clearcoat, Estevez-Kulla Charlie sheen + Neubelt visibility),
//!   `SeamTexture` bilinear albedo & Mikkelsen `dHdxy_fwd` + `perturbNormalArb` UV bump mapping
//!   (`SEAM_BUMP = 1.5`), `Notan` two-tone key+shadow step, `MeshToonMaterial` 2/3-step gradient,
//!   and Khronos PBR `NeutralToneMapping`;
//! - `LineArtPass.ts` & `apparentRidges.ts`: True `2×` SSAA (`dpr = 2.0`) screen-space line art
//!   with per-vertex floating-point `part_ids` (`PART_STEP = 4/255`, `sameSurface` `< 0.625`
//!   ignoring half-step `0.5` gradients), `1×` CSS-resolution Sobel `RIDGE_FIELD`, true bilinear
//!   `tRidge` sampling with boundary weight normalization and 3-point parabola subpixel peak fit;
//! - `CameraRig.ts`: Exact perspective frustum auto-framing (`fit_camera_to_points`,
//!   `DEFAULT_CAMERA_FILL = 0.86`) plus `orbit_camera`, `trackball_orbit_camera`, `pan_camera`,
//!   `zoom_camera`, `hitchcock_fov`, `screen_ray`, `project_point`, and 2D `ViewportOverlay`.

use glam::{Vec2, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::types::{
    FabricFinish, GrayTexture, HandRefCamera, HandRefLight, HandRefShading, HandRefShadingMode,
    MeshMaterialKind, OverlayCircle, OverlayLine, OverlayPolyline, RenderMesh, ViewportOverlay,
};

// ───────────────────────────── Constants & Presets ─────────────────────────────

const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;
const NEAR_PLANE: f32 = 0.01;
const MIN_CAMERA_DIST: f32 = 0.05;
const MAX_CAMERA_DIST: f32 = 5.0;
const MIN_FOV_DEG: f32 = 8.0;
const MAX_FOV_DEG: f32 = 100.0;

/// Maximum internal supersampled side dimension (`2048 * 2 = 4096`, preserving full 2× SSAA up to 2K bakes).
const MAX_SSAA_SIDE: usize = 4096;

/// Fixed 2048×2048 orthographic shadow map matching `Lighting.ts` (`shadow.mapSize.set(2048, 2048)`).
const SHADOW_MAP_SIZE: usize = 2048;
/// Default orthographic shadow camera half-extent in meters (`Lighting.ts`: `SHADOW_EXTENT = 0.32`).
const DEFAULT_SHADOW_EXTENT: f32 = 0.32;
/// Base directional light distance in meters (`Lighting.ts`: `LIGHT_DISTANCE = 1`).
const BASE_LIGHT_DISTANCE: f32 = 1.0;

/// Default perspective camera viewport fill factor (`CameraRig.ts`: `fill = 0.86`, 7% margin per side).
pub const DEFAULT_CAMERA_FILL: f32 = 0.86;

/// Part ID threshold matching HandRef's `FABRIC_ID = 6` (buttons = 5, fabric >= 6).
pub const FABRIC_PART_ID: u8 = 6;

/// Alpha step per integer part ID in `LineArtPass.ts` (`PART_STEP = 4 / 255`).
const PART_STEP: f32 = 4.0 / 255.0;
/// Upper alpha boundary for `isFabric(id)` (`1.0 - PART_STEP * (FABRIC_ID - 0.5)`).
const FABRIC_ALPHA_LIMIT: f32 = 1.0 - PART_STEP * (FABRIC_PART_ID as f32 - 0.5);
/// Tolerance for `sameSurface(a, b)` (`PART_STEP * 0.625` -> `|part_a - part_b| < 0.625`).
const SAME_SURFACE_ALPHA_EPS: f32 = PART_STEP * 0.625;

const PAPER_SRGB: Vec3 = Vec3::new(
    0xf4 as f32 / 255.0,
    0xf1 as f32 / 255.0,
    0xea as f32 / 255.0,
);
const INK_SRGB: Vec3 = Vec3::new(
    0x1d as f32 / 255.0,
    0x1b as f32 / 255.0,
    0x1a as f32 / 255.0,
);
const INK_RGBA_U8: [u8; 3] = [0x1d, 0x1b, 0x1a];
const NOTAN_LIGHT_SRGB: Vec3 = Vec3::new(
    0xec as f32 / 255.0,
    0xe7 as f32 / 255.0,
    0xde as f32 / 255.0,
);
const NOTAN_SHADOW_SRGB: Vec3 = Vec3::new(
    0x6f as f32 / 255.0,
    0x69 as f32 / 255.0,
    0x64 as f32 / 255.0,
);
const TOON_BASE_SRGB: Vec3 = Vec3::new(
    0xe7 as f32 / 255.0,
    0xe2 as f32 / 255.0,
    0xd8 as f32 / 255.0,
);

/// Standard HandRef skin tone palette (sRGB 0..=1).
pub const HANDREF_SKIN_TONES: [[f32; 3]; 4] = [
    [
        0xf1 as f32 / 255.0,
        0xc7 as f32 / 255.0,
        0xa8 as f32 / 255.0,
    ],
    [
        0xd9 as f32 / 255.0,
        0xa0 as f32 / 255.0,
        0x7c as f32 / 255.0,
    ],
    [
        0xa8 as f32 / 255.0,
        0x71 as f32 / 255.0,
        0x4f as f32 / 255.0,
    ],
    [
        0x6b as f32 / 255.0,
        0x46 as f32 / 255.0,
        0x30 as f32 / 255.0,
    ],
];

/// Standard HandRef viewport backgrounds (sRGB 0..=1).
pub const HANDREF_BACKGROUNDS: [[f32; 3]; 4] = [
    [
        0xf2 as f32 / 255.0,
        0xf3 as f32 / 255.0,
        0xf5 as f32 / 255.0,
    ],
    [
        0xe6 as f32 / 255.0,
        0xe4 as f32 / 255.0,
        0xdf as f32 / 255.0,
    ],
    [
        0x78 as f32 / 255.0,
        0x78 as f32 / 255.0,
        0x78 as f32 / 255.0,
    ],
    [
        0x17 as f32 / 255.0,
        0x17 as f32 / 255.0,
        0x17 as f32 / 255.0,
    ],
];

/// Dress form linen finish (`dressForm.ts`: `DRESS_FORM_FINISH`).
const DRESS_FORM_FINISH: FabricFinish = FabricFinish {
    roughness: 0.9,
    sheen: 0.35,
    sheen_roughness: 0.7,
    specular_intensity: 0.2,
    clearcoat: 0.0,
    clearcoat_roughness: 0.0,
};

/// Waxed leather & horn buckle finish (`garments.ts`: `BELT_FINISH`).
const BELT_FINISH: FabricFinish = FabricFinish {
    roughness: 0.5,
    sheen: 0.0,
    sheen_roughness: 0.0,
    specular_intensity: 0.5,
    clearcoat: 0.3,
    clearcoat_roughness: 0.4,
};

/// Physical skin finish (`materials.ts`: `createSkinMaterial`).
const SKIN_FINISH: FabricFinish = FabricFinish {
    roughness: 0.52,
    sheen: 0.35,
    sheen_roughness: 0.6,
    specular_intensity: 0.55,
    clearcoat: 0.04,
    clearcoat_roughness: 0.5,
};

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
struct CameraBasis {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    back: Vec3,
    focal_y: f32,
    aspect: f32,
}

impl CameraBasis {
    fn from_camera(camera: &HandRefCamera, width: u32, height: u32) -> Self {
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
    fn world_to_view(&self, p: Vec3) -> Vec3 {
        let rel = p - self.eye;
        Vec3::new(rel.dot(self.right), rel.dot(self.up), rel.dot(self.back))
    }

    #[inline]
    fn world_dir_to_view(&self, d: Vec3) -> Vec3 {
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.back))
    }

    #[inline]
    fn view_dir_to_world(&self, d: Vec3) -> Vec3 {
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
fn srgb_to_linear_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
fn srgb_to_linear(v: Vec3) -> Vec3 {
    Vec3::new(
        srgb_to_linear_channel(v.x),
        srgb_to_linear_channel(v.y),
        srgb_to_linear_channel(v.z),
    )
}

#[inline]
fn linear_to_srgb(v: Vec3) -> Vec3 {
    Vec3::new(
        linear_to_srgb_channel(v.x),
        linear_to_srgb_channel(v.y),
        linear_to_srgb_channel(v.z),
    )
}

/// Khronos PBR Neutral tone mapping (matches Three.js `NeutralToneMapping`).
#[inline]
fn neutral_tone_mapping(color: Vec3) -> Vec3 {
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
fn to_u8(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ───────────────────────────── Studio RoomEnvironment IBL & Lighting ─────────────────────────────

#[derive(Debug, Clone, Copy)]
struct StudioSoftbox {
    dir: Vec3,
    radiance: Vec3,
    sigma2: f32,
}

/// Six-panel studio `RoomEnvironment` matching Three.js `PMREMGenerator.fromScene(new RoomEnvironment(), 0.04)`:
/// 1. Overhead main ceiling softbox (`+Y`);
/// 2. Left warm reflector/softbox (`-X`);
/// 3. Right cool fill softbox (`+X`);
/// 4. Front camera-side fill panel (`+Z`);
/// 5. Upper-back rim accent panel (`-Z`);
/// 6. Studio floor bounce (`-Y`).
const ROOM_SOFTBOXES: [StudioSoftbox; 6] = [
    StudioSoftbox {
        dir: Vec3::new(0.0, 1.0, 0.0),
        radiance: Vec3::new(8.2, 8.1, 7.95),
        sigma2: 0.11,
    },
    StudioSoftbox {
        dir: Vec3::new(-0.8804509, 0.3423976, 0.3277234),
        radiance: Vec3::new(4.8, 4.6, 4.32),
        sigma2: 0.085,
    },
    StudioSoftbox {
        dir: Vec3::new(0.9035079, 0.3142636, 0.2909848),
        radiance: Vec3::new(3.9, 4.1, 4.35),
        sigma2: 0.085,
    },
    StudioSoftbox {
        dir: Vec3::new(0.0, 0.2195285, 0.9756060),
        radiance: Vec3::new(2.7, 2.75, 2.85),
        sigma2: 0.12,
    },
    StudioSoftbox {
        dir: Vec3::new(-0.1611646, 0.4029115, -0.9009753),
        radiance: Vec3::new(3.3, 3.32, 3.4),
        sigma2: 0.095,
    },
    StudioSoftbox {
        dir: Vec3::new(0.0, -1.0, 0.0),
        radiance: Vec3::new(0.36, 0.34, 0.32),
        sigma2: 0.72,
    },
];

/// Sample roughness-convolved studio `RoomEnvironment` radiance along unit vector `dir` (`roughness` in `[0, 1]`).
#[inline]
fn sample_room_radiance(dir: Vec3, roughness: f32) -> Vec3 {
    let r = roughness.clamp(0.04, 1.0);
    // Perceptual PMREM variance mapping: crisp softbox reflections at low roughness, smooth flux-conserving blur at high roughness
    let blur_var = r * r * r * 0.95;
    let room_t = dir.y * 0.5 + 0.5;
    let mut rad = Vec3::new(0.15, 0.145, 0.14).lerp(Vec3::new(0.36, 0.37, 0.39), room_t);
    for panel in &ROOM_SOFTBOXES {
        let var = panel.sigma2 + blur_var;
        let energy_scale = panel.sigma2 / var;
        let cos_d = dir.dot(panel.dir).clamp(-1.0, 1.0);
        let weight = (-(1.0 - cos_d) / var).exp() * energy_scale;
        rad += panel.radiance * weight;
    }
    rad
}

/// Sample cosine-convolved diffuse studio irradiance `E(N) = ∫ L(ω) (N·ω)+ dω` (includes π factor,
/// so multiplying by `BRDF_Lambert = albedo / π` preserves unit energy).
#[inline]
fn sample_room_irradiance(normal: Vec3) -> Vec3 {
    sample_room_radiance(normal, 1.0) * std::f32::consts::PI * 0.58
}

/// Lazarov / Three.js split-sum environment BRDF approximation for dielectric `F0`..`F90`.
#[inline]
fn env_brdf_approx(f0: f32, f90: f32, roughness: f32, ndv: f32) -> f32 {
    let c0 = glam::Vec4::new(-1.0, -0.0275, -0.572, 0.022);
    let c1 = glam::Vec4::new(1.0, 0.0425, 1.04, -0.04);
    let r = c0 * roughness + c1;
    let a004 = (r.x * r.x).min((-9.28 * ndv).exp2()) * r.x + r.y;
    let fab_x = (-1.04 * a004 + r.z).max(0.0);
    let fab_y = (1.04 * a004 + r.w).max(0.0);
    f0 * fab_x + f90 * fab_y
}

#[derive(Debug, Clone, Copy)]
struct ResolvedLighting {
    key_dir: Vec3,
    key_color: Vec3,
    key_intensity: f32,
    rim_dir: Vec3,
    rim_color: Vec3,
    rim_intensity: f32,
    hemi_sky: Vec3,
    hemi_ground: Vec3,
    hemi_intensity: f32,
    env_intensity: f32,
}

fn light_direction_camera_space(azimuth_deg: f32, elevation_deg: f32) -> Vec3 {
    let az = azimuth_deg * DEG_TO_RAD;
    let el = elevation_deg * DEG_TO_RAD;
    Vec3::new(az.sin() * el.cos(), el.sin(), az.cos() * el.cos()).normalize()
}

fn resolve_lighting(basis: &CameraBasis, light: &HandRefLight) -> ResolvedLighting {
    let key_cam = light_direction_camera_space(light.azimuth_deg, light.elevation_deg);
    let key_dir = basis.view_dir_to_world(key_cam).normalize();

    let az = light.azimuth_deg * DEG_TO_RAD;
    let rim_cam = Vec3::new(-az.sin() * 0.6, 0.35, -0.75).normalize();
    let rim_dir = basis.view_dir_to_world(rim_cam).normalize();

    ResolvedLighting {
        key_dir,
        key_color: srgb_to_linear(Vec3::new(1.0, 0xf6 as f32 / 255.0, 0xec as f32 / 255.0)),
        key_intensity: light.intensity.max(0.0),
        rim_dir,
        rim_color: srgb_to_linear(Vec3::new(0xdf as f32 / 255.0, 0xe8 as f32 / 255.0, 1.0)),
        rim_intensity: (light.rim.max(0.0)) * 2.5,
        hemi_sky: srgb_to_linear(Vec3::new(0xf2 as f32 / 255.0, 0xf4 as f32 / 255.0, 1.0)),
        hemi_ground: srgb_to_linear(Vec3::new(
            0x3a as f32 / 255.0,
            0x34 as f32 / 255.0,
            0x30 as f32 / 255.0,
        )),
        hemi_intensity: light.ambient.max(0.0) * 0.8,
        env_intensity: light.ambient.max(0.0) * 0.7,
    }
}

// ───────────────────────────── 2048×2048 Orthographic Sub-Texel Bilinear PCF Shadow Map ─────────────────────────────

#[derive(Clone, Copy)]
struct ShadowTri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    inv_area: f32,
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

/// Normalized 5×5 separable Gaussian PCF kernel (`sigma = 1.45` texels, 1.15-texel spacing,
/// covering `radius = 3` texels including `2×2` bilinear tent support; weights sum strictly to 1.0).
const PCF_TAPS_5X5: [(f32, f32, f32); 25] = [
    (-2.30, -2.30, 0.00870458),
    (-1.15, -2.30, 0.02249691),
    (0.00, -2.30, 0.03089522),
    (1.15, -2.30, 0.02249691),
    (2.30, -2.30, 0.00870458),
    (-2.30, -1.15, 0.02249691),
    (-1.15, -1.15, 0.05814323),
    (0.00, -1.15, 0.07984857),
    (1.15, -1.15, 0.05814323),
    (2.30, -1.15, 0.02249691),
    (-2.30, 0.00, 0.03089522),
    (-1.15, 0.00, 0.07984857),
    (0.00, 0.00, 0.10965832),
    (1.15, 0.00, 0.07984857),
    (2.30, 0.00, 0.03089522),
    (-2.30, 1.15, 0.02249691),
    (-1.15, 1.15, 0.05814323),
    (0.00, 1.15, 0.07984857),
    (1.15, 1.15, 0.05814323),
    (2.30, 1.15, 0.02249691),
    (-2.30, 2.30, 0.00870458),
    (-1.15, 2.30, 0.02249691),
    (0.00, 2.30, 0.03089522),
    (1.15, 2.30, 0.02249691),
    (2.30, 2.30, 0.00870458),
];

struct ShadowMap {
    size: usize,
    depths: Vec<f32>,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    light_dir: Vec3,
    inv_2ext: f32,
    light_distance: f32,
    near: f32,
    inv_span: f32,
    scale_ratio: f32,
}

fn rasterize_shadow_strip(
    strip: &mut [f32],
    size: usize,
    y_start: usize,
    y_end: usize,
    tris: &[ShadowTri],
    tri_indices: &[u32],
) {
    for &ti in tri_indices {
        let t = &tris[ti as usize];
        let y0 = t.min_y.max(y_start);
        let y1 = t.max_y.min(y_end - 1);
        if y0 > y1 {
            continue;
        }
        let (dx0, dy0) = (t.c.y - t.b.y, t.b.x - t.c.x);
        let (dx1, dy1) = (t.a.y - t.c.y, t.c.x - t.a.x);
        let (dx2, dy2) = (t.b.y - t.a.y, t.a.x - t.b.x);

        for py in y0..=y1 {
            let y = py as f32 + 0.5;
            let row = (py - y_start) * size;
            for px in t.min_x..=t.max_x {
                let x = px as f32 + 0.5;
                let e0 = (x - t.b.x) * dx0 + (y - t.b.y) * dy0;
                if e0 < 0.0 {
                    continue;
                }
                let e1 = (x - t.c.x) * dx1 + (y - t.c.y) * dy1;
                if e1 < 0.0 {
                    continue;
                }
                let e2 = (x - t.a.x) * dx2 + (y - t.a.y) * dy2;
                if e2 < 0.0 {
                    continue;
                }
                let w0 = e0 * t.inv_area;
                let w1 = e1 * t.inv_area;
                let w2 = 1.0 - w0 - w1;
                let z = (t.a.z * w0 + t.b.z * w1 + t.c.z * w2).clamp(0.0, 1.0);
                let idx = row + px;
                if z < strip[idx] {
                    strip[idx] = z;
                }
            }
        }
    }
}

impl ShadowMap {
    fn build(meshes: &[RenderMesh], key_dir: Vec3, size: usize) -> Self {
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for mesh in meshes {
            for &p in &mesh.positions {
                let v = Vec3::from_array(p);
                if v.is_finite() {
                    bmin = bmin.min(v);
                    bmax = bmax.max(v);
                }
            }
        }

        let (center, scene_radius) = if bmin.x.is_finite() {
            let c = (bmin + bmax) * 0.5;
            let mut max_r2 = 0.0f32;
            for mesh in meshes {
                for &p in &mesh.positions {
                    let v = Vec3::from_array(p);
                    if v.is_finite() {
                        max_r2 = max_r2.max((v - c).length_squared());
                    }
                }
            }
            (c, max_r2.sqrt())
        } else {
            (Vec3::ZERO, DEFAULT_SHADOW_EXTENT)
        };

        // Match Lighting.ts SHADOW_EXTENT = 0.32 by default; expand smoothly only if scene exceeds 0.30m
        let extent = if scene_radius <= 0.30 {
            DEFAULT_SHADOW_EXTENT
        } else {
            (scene_radius * 1.06).max(DEFAULT_SHADOW_EXTENT)
        };
        let scale_ratio = extent / DEFAULT_SHADOW_EXTENT;
        let light_distance = BASE_LIGHT_DISTANCE * scale_ratio.max(1.0);
        let near = 0.05 * scale_ratio.max(1.0);
        let far = 2.0 * light_distance;
        let depth_span = (far - near).max(1e-3);
        let inv_2ext = 0.5 / extent;
        let inv_span = 1.0 / depth_span;

        let up_hint = if key_dir.y.abs() < 0.95 {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let right = up_hint.cross(key_dir).normalize();
        let up = key_dir.cross(right).normalize();

        let s_f = size as f32;
        let total_tris: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
        let mut shadow_tris = Vec::with_capacity(total_tris / 2);

        for mesh in meshes {
            // Match Shading.ts `material.shadowSide = FrontSide` across all meshes:
            // closed hands/mannequin cast crisp front-face shadows; double-sided cloth avoids inner/outer layer acne.
            for tri in mesh.indices.chunks_exact(3) {
                let p0 = Vec3::from_array(mesh.positions[tri[0] as usize]) - center;
                let p1 = Vec3::from_array(mesh.positions[tri[1] as usize]) - center;
                let p2 = Vec3::from_array(mesh.positions[tri[2] as usize]) - center;

                let to_sc = |p: Vec3| -> Vec3 {
                    let u = (p.dot(right) * inv_2ext + 0.5) * s_f;
                    let v = (0.5 - p.dot(up) * inv_2ext) * s_f;
                    let z = ((light_distance - p.dot(key_dir)) - near) * inv_span;
                    Vec3::new(u, v, z)
                };
                let v0 = to_sc(p0);
                let v1 = to_sc(p1);
                let v2 = to_sc(p2);

                let area = (v1.x - v0.x) * (v2.y - v0.y) - (v1.y - v0.y) * (v2.x - v0.x);
                // Front-facing CCW triangles in `(u_right, v_down)` satisfy `area < 0`
                if area >= -1e-6 {
                    continue;
                }
                let inv_area = -1.0 / area;

                let min_xf = v0.x.min(v1.x).min(v2.x).floor();
                let max_xf = v0.x.max(v1.x).max(v2.x).ceil();
                let min_yf = v0.y.min(v1.y).min(v2.y).floor();
                let max_yf = v0.y.max(v1.y).max(v2.y).ceil();
                if max_xf < 0.0 || max_yf < 0.0 || min_xf >= s_f || min_yf >= s_f {
                    continue;
                }
                let min_x = min_xf.max(0.0) as usize;
                let max_x = max_xf.min(s_f - 1.0) as usize;
                let min_y = min_yf.max(0.0) as usize;
                let max_y = max_yf.min(s_f - 1.0) as usize;
                if min_x > max_x || min_y > max_y {
                    continue;
                }

                shadow_tris.push(ShadowTri {
                    a: v0,
                    b: v1,
                    c: v2,
                    inv_area,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                });
            }
        }

        let mut depths = vec![1.0f32; size * size];
        if !shadow_tris.is_empty() {
            const STRIP_H: usize = 64;
            let strip_count = (size + STRIP_H - 1) / STRIP_H;
            let mut bins: Vec<Vec<u32>> = vec![Vec::new(); strip_count];
            for (ti, tri) in shadow_tris.iter().enumerate() {
                let s0 = tri.min_y / STRIP_H;
                let s1 = (tri.max_y / STRIP_H).min(strip_count - 1);
                for bin in &mut bins[s0..=s1] {
                    bin.push(ti as u32);
                }
            }

            #[cfg(not(target_family = "wasm"))]
            {
                depths
                    .par_chunks_mut(STRIP_H * size)
                    .enumerate()
                    .for_each(|(si, strip)| {
                        let y_start = si * STRIP_H;
                        let y_end = (y_start + STRIP_H).min(size);
                        rasterize_shadow_strip(
                            strip,
                            size,
                            y_start,
                            y_end,
                            &shadow_tris,
                            &bins[si],
                        );
                    });
            }
            #[cfg(target_family = "wasm")]
            {
                for (si, strip) in depths.chunks_mut(STRIP_H * size).enumerate() {
                    let y_start = si * STRIP_H;
                    let y_end = (y_start + STRIP_H).min(size);
                    rasterize_shadow_strip(strip, size, y_start, y_end, &shadow_tris, &bins[si]);
                }
            }
        }

        Self {
            size,
            depths,
            center,
            right,
            up,
            light_dir: key_dir,
            inv_2ext,
            light_distance,
            near,
            inv_span,
            scale_ratio,
        }
    }

    /// Single bilinear `2×2` percentage-closer depth comparison (`texture2DShadowLerp` in Three.js).
    #[inline]
    fn compare_bilinear(&self, tx: f32, ty: f32, z_ref: f32) -> f32 {
        let x0_i = tx.floor() as isize;
        let y0_i = ty.floor() as isize;
        let wx = tx - x0_i as f32;
        let wy = ty - y0_i as f32;
        let max_i = (self.size - 1) as isize;
        let x0 = x0_i.clamp(0, max_i) as usize;
        let x1 = (x0_i + 1).clamp(0, max_i) as usize;
        let y0 = y0_i.clamp(0, max_i) as usize * self.size;
        let y1 = (y0_i + 1).clamp(0, max_i) as usize * self.size;

        let c00 = if z_ref <= self.depths[y0 + x0] {
            1.0
        } else {
            0.0
        };
        let c10 = if z_ref <= self.depths[y0 + x1] {
            1.0
        } else {
            0.0
        };
        let c01 = if z_ref <= self.depths[y1 + x0] {
            1.0
        } else {
            0.0
        };
        let c11 = if z_ref <= self.depths[y1 + x1] {
            1.0
        } else {
            0.0
        };

        let top = c00 + (c10 - c00) * wx;
        let bot = c01 + (c11 - c01) * wx;
        top + (bot - top) * wy
    }

    /// Sub-texel `2×2`-bilinear `5×5` Gaussian PCF soft shadow visibility in `[0.0, 1.0]`
    /// (`1.0` = lit, `0.0` = shadowed), using unperturbed smooth geometric normal `geom_world_normal`.
    #[inline]
    fn sample_pcf(&self, world_pos: Vec3, geom_world_normal: Vec3) -> f32 {
        let ndl = geom_world_normal.dot(self.light_dir);
        let slope = 1.0 - ndl.abs().clamp(0.0, 1.0);
        // Lighting.ts: normalBias = 0.0015, bias = -0.0002 (+ gentle slope compensation for grazing polygons)
        let normal_bias = (0.0015 + 0.00045 * slope) * self.scale_ratio;
        let depth_bias = (0.0002 + 0.00015 * slope) * self.scale_ratio;

        let p = (world_pos + geom_world_normal * normal_bias) - self.center;
        let s_f = self.size as f32;
        let fx = (p.dot(self.right) * self.inv_2ext + 0.5) * s_f - 0.5;
        let fy = (0.5 - p.dot(self.up) * self.inv_2ext) * s_f - 0.5;
        let z_ref = ((self.light_distance - p.dot(self.light_dir)) - self.near) * self.inv_span
            - depth_bias;

        if fx < -2.0
            || fy < -2.0
            || fx >= s_f + 1.0
            || fy >= s_f + 1.0
            || z_ref <= 0.0
            || z_ref >= 1.0
        {
            return 1.0;
        }

        let mut vis = 0.0f32;
        for &(ox, oy, w) in &PCF_TAPS_5X5 {
            vis += w * self.compare_bilinear(fx + ox, fy + oy, z_ref);
        }
        vis.clamp(0.0, 1.0)
    }
}

// ───────────────────────────── Resolved Per-Mesh Material Table ─────────────────────────────

struct ResolvedMeshMaterial<'a> {
    kind: MeshMaterialKind,
    has_vertex_color: bool,
    finish: FabricFinish,
    sheen_color_lin: Vec3,
    use_sss: bool,
    seam_texture: Option<&'a GrayTexture>,
    seam_bump_scale: f32,
}

impl<'a> ResolvedMeshMaterial<'a> {
    fn from_mesh(mesh: &'a RenderMesh) -> Self {
        let is_skin = mesh.material == MeshMaterialKind::Skin;
        let default_finish = match mesh.material {
            MeshMaterialKind::Skin => SKIN_FINISH,
            MeshMaterialKind::Mannequin | MeshMaterialKind::Prop => DRESS_FORM_FINISH,
            MeshMaterialKind::Trim => BELT_FINISH,
            MeshMaterialKind::Fabric => FabricFinish::default(),
        };
        let finish = mesh.fabric_finish.unwrap_or(default_finish);
        let sheen_color_lin = if is_skin {
            srgb_to_linear(Vec3::new(1.0, 0xd2 as f32 / 255.0, 0xc4 as f32 / 255.0))
        } else {
            Vec3::ONE
        };
        let has_uv = mesh
            .uvs
            .as_ref()
            .is_some_and(|uvs| uvs.len() >= mesh.positions.len());
        let seam_texture = if has_uv {
            mesh.seam_texture.as_deref()
        } else {
            None
        };
        Self {
            kind: mesh.material,
            has_vertex_color: mesh.colors.is_some(),
            finish,
            sheen_color_lin,
            use_sss: is_skin,
            seam_texture,
            seam_bump_scale: if seam_texture.is_some() {
                mesh.seam_bump_scale.max(0.0)
            } else {
                0.0
            },
        }
    }
}

// ───────────────────────────── True 2× SSAA G-Buffer Rasterizer ─────────────────────────────

#[derive(Clone, Copy)]
struct GBufferPixel {
    depth: f32,
    normal_view: [f32; 3],
    color_lin: [f32; 3],
    uv: [f32; 2],
    part: f32,
    tri_idx: u32,
}

impl Default for GBufferPixel {
    fn default() -> Self {
        Self {
            depth: f32::INFINITY,
            normal_view: [0.0, 0.0, 1.0],
            color_lin: [1.0, 1.0, 1.0],
            uv: [0.0, 0.0],
            part: 0.0,
            tri_idx: u32::MAX,
        }
    }
}

#[derive(Clone, Copy)]
struct ClipVertex {
    view_pos: Vec3,
    view_normal: Vec3,
    color_lin: Vec3,
    uv: Vec2,
    part: f32,
}

#[derive(Clone, Copy)]
struct ScreenTri {
    s0: Vec2,
    s1: Vec2,
    s2: Vec2,
    inv_z0: f32,
    inv_z1: f32,
    inv_z2: f32,
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
    c0: Vec3,
    c1: Vec3,
    c2: Vec3,
    uv0: Vec2,
    uv1: Vec2,
    uv2: Vec2,
    part0: f32,
    part1: f32,
    part2: f32,
    inv_area: f32,
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
    mesh_idx: u16,
}

fn clip_tri_near(v: [ClipVertex; 3], out: &mut Vec<[ClipVertex; 3]>) {
    let dist = |p: Vec3| -p.z - NEAR_PLANE;
    let mut poly = [v[0], v[1], v[2], v[0]];
    let len = 3usize;
    let mut res = [v[0]; 4];
    let mut rlen = 0usize;

    for i in 0..len {
        let a = poly[i];
        let b = poly[(i + 1) % len];
        let da = dist(a.view_pos);
        let db = dist(b.view_pos);
        let a_in = da >= 0.0;
        let b_in = db >= 0.0;
        if a_in {
            res[rlen] = a;
            rlen += 1;
        }
        if a_in != b_in {
            let t = (da / (da - db)).clamp(0.0, 1.0);
            res[rlen] = ClipVertex {
                view_pos: a.view_pos.lerp(b.view_pos, t),
                view_normal: a.view_normal.lerp(b.view_normal, t).normalize_or_zero(),
                color_lin: a.color_lin.lerp(b.color_lin, t),
                uv: a.uv.lerp(b.uv, t),
                part: a.part + (b.part - a.part) * t,
            };
            rlen += 1;
        }
    }
    if rlen == 3 {
        out.push([res[0], res[1], res[2]]);
    } else if rlen == 4 {
        poly = res;
        out.push([poly[0], poly[1], poly[2]]);
        out.push([poly[0], poly[2], poly[3]]);
    }
}

fn prepare_screen_triangles(
    meshes: &[RenderMesh],
    basis: &CameraBasis,
    width: usize,
    height: usize,
) -> Vec<ScreenTri> {
    let total_tris: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
    let mut out = Vec::with_capacity(total_tris);
    let mut clipped = Vec::with_capacity(2);
    let wf = width as f32;
    let hf = height as f32;
    let fx = basis.focal_y / basis.aspect;
    let fy = basis.focal_y;

    for (m_idx, mesh) in meshes.iter().enumerate() {
        let mesh_idx = m_idx.min(u16::MAX as usize) as u16;
        let base_lin = srgb_to_linear(Vec3::from_array(mesh.base_color));
        let default_part = mesh.part_id as f32;
        let uvs_slice = mesh.uvs.as_deref();
        let cols_slice = mesh.colors.as_deref();
        let parts_slice = mesh.part_ids.as_deref();
        let pos_len = mesh.positions.len();
        let norm_len = mesh.normals.len();

        for tri in mesh.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= pos_len || i1 >= pos_len || i2 >= pos_len {
                continue;
            }
            let cv = |i: usize| -> ClipVertex {
                let p = basis.world_to_view(Vec3::from_array(mesh.positions[i]));
                let raw_n = if i < norm_len {
                    Vec3::from_array(mesh.normals[i])
                } else {
                    Vec3::Z
                };
                let n = basis.world_dir_to_view(raw_n).normalize_or_zero();
                let c_lin = match cols_slice.and_then(|cols| cols.get(i)) {
                    Some(&c) => srgb_to_linear(Vec3::from_array(c)),
                    None => base_lin,
                };
                let uv = match uvs_slice.and_then(|uvs| uvs.get(i)) {
                    Some(&uv) => Vec2::from_array(uv),
                    None => Vec2::ZERO,
                };
                let part = parts_slice
                    .and_then(|pids| pids.get(i).copied())
                    .unwrap_or(default_part);
                ClipVertex {
                    view_pos: p,
                    view_normal: n,
                    color_lin: c_lin,
                    uv,
                    part,
                }
            };
            let v0 = cv(i0);
            let v1 = cv(i1);
            let v2 = cv(i2);
            if -v0.view_pos.z <= NEAR_PLANE
                && -v1.view_pos.z <= NEAR_PLANE
                && -v2.view_pos.z <= NEAR_PLANE
            {
                continue;
            }

            clipped.clear();
            if -v0.view_pos.z > NEAR_PLANE
                && -v1.view_pos.z > NEAR_PLANE
                && -v2.view_pos.z > NEAR_PLANE
            {
                clipped.push([v0, v1, v2]);
            } else {
                clip_tri_near([v0, v1, v2], &mut clipped);
            }

            for ctri in &clipped {
                let project = |p: Vec3| -> (Vec2, f32) {
                    let inv_z = 1.0 / (-p.z);
                    let ndc_x = p.x * fx * inv_z;
                    let ndc_y = p.y * fy * inv_z;
                    (
                        Vec2::new((ndc_x * 0.5 + 0.5) * wf, (0.5 - ndc_y * 0.5) * hf),
                        inv_z,
                    )
                };
                let (s0, iz0) = project(ctri[0].view_pos);
                let (s1, iz1) = project(ctri[1].view_pos);
                let (s2, iz2) = project(ctri[2].view_pos);
                let area = (s1.x - s0.x) * (s2.y - s0.y) - (s1.y - s0.y) * (s2.x - s0.x);
                if area.abs() < 1e-5 {
                    continue;
                }
                let is_front = area < 0.0;
                if !mesh.double_sided && !is_front {
                    continue;
                }

                let (
                    a_s,
                    b_s,
                    c_s,
                    a_iz,
                    b_iz,
                    c_iz,
                    a_n,
                    b_n,
                    c_n,
                    a_c,
                    b_c,
                    c_c,
                    a_uv,
                    b_uv,
                    c_uv,
                    a_p,
                    b_p,
                    c_p,
                    inv_area,
                ) = if is_front {
                    (
                        s0,
                        s1,
                        s2,
                        iz0,
                        iz1,
                        iz2,
                        ctri[0].view_normal,
                        ctri[1].view_normal,
                        ctri[2].view_normal,
                        ctri[0].color_lin,
                        ctri[1].color_lin,
                        ctri[2].color_lin,
                        ctri[0].uv,
                        ctri[1].uv,
                        ctri[2].uv,
                        ctri[0].part,
                        ctri[1].part,
                        ctri[2].part,
                        -1.0 / area,
                    )
                } else {
                    (
                        s0,
                        s2,
                        s1,
                        iz0,
                        iz2,
                        iz1,
                        -ctri[0].view_normal,
                        -ctri[2].view_normal,
                        -ctri[1].view_normal,
                        ctri[0].color_lin,
                        ctri[2].color_lin,
                        ctri[1].color_lin,
                        ctri[0].uv,
                        ctri[2].uv,
                        ctri[1].uv,
                        ctri[0].part,
                        ctri[2].part,
                        ctri[1].part,
                        1.0 / area,
                    )
                };

                let min_xf = a_s.x.min(b_s.x).min(c_s.x).floor();
                let max_xf = a_s.x.max(b_s.x).max(c_s.x).ceil();
                let min_yf = a_s.y.min(b_s.y).min(c_s.y).floor();
                let max_yf = a_s.y.max(b_s.y).max(c_s.y).ceil();
                if max_xf < 0.0 || max_yf < 0.0 || min_xf >= wf || min_yf >= hf {
                    continue;
                }
                let min_x = min_xf.max(0.0) as usize;
                let max_x = max_xf.min(wf - 1.0) as usize;
                let min_y = min_yf.max(0.0) as usize;
                let max_y = max_yf.min(hf - 1.0) as usize;
                if min_x > max_x || min_y > max_y {
                    continue;
                }

                out.push(ScreenTri {
                    s0: a_s,
                    s1: b_s,
                    s2: c_s,
                    inv_z0: a_iz,
                    inv_z1: b_iz,
                    inv_z2: c_iz,
                    n0: a_n,
                    n1: b_n,
                    n2: c_n,
                    c0: a_c,
                    c1: b_c,
                    c2: c_c,
                    uv0: a_uv,
                    uv1: b_uv,
                    uv2: c_uv,
                    part0: a_p,
                    part1: b_p,
                    part2: c_p,
                    inv_area,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                    mesh_idx,
                });
            }
        }
    }
    out
}

fn rasterize_strip(
    strip: &mut [GBufferPixel],
    width: usize,
    y_start: usize,
    y_end: usize,
    tris: &[ScreenTri],
    tri_indices: &[u32],
) {
    for &ti in tri_indices {
        let t = &tris[ti as usize];
        let y0 = t.min_y.max(y_start);
        let y1 = t.max_y.min(y_end - 1);
        if y0 > y1 {
            continue;
        }
        // Edge equations oriented so interior points satisfy e0, e1, e2 >= 0 (for area < 0)
        let (dx0, dy0) = (t.s2.y - t.s1.y, t.s1.x - t.s2.x);
        let (dx1, dy1) = (t.s0.y - t.s2.y, t.s2.x - t.s0.x);
        let (dx2, dy2) = (t.s1.y - t.s0.y, t.s0.x - t.s1.x);

        for py in y0..=y1 {
            let row_offset = (py - y_start) * width;
            let sy = py as f32 + 0.5;
            for px in t.min_x..=t.max_x {
                let sx = px as f32 + 0.5;
                let e0 = (sx - t.s1.x) * dx0 + (sy - t.s1.y) * dy0;
                if e0 < 0.0 {
                    continue;
                }
                let e1 = (sx - t.s2.x) * dx1 + (sy - t.s2.y) * dy1;
                if e1 < 0.0 {
                    continue;
                }
                let e2 = (sx - t.s0.x) * dx2 + (sy - t.s0.y) * dy2;
                if e2 < 0.0 {
                    continue;
                }

                let w0 = e0 * t.inv_area;
                let w1 = e1 * t.inv_area;
                let w2 = 1.0 - w0 - w1;
                let pw0 = w0 * t.inv_z0;
                let pw1 = w1 * t.inv_z1;
                let pw2 = w2 * t.inv_z2;
                let inv_z = pw0 + pw1 + pw2;
                if inv_z <= 1e-8 {
                    continue;
                }
                let z = 1.0 / inv_z;

                let pix = &mut strip[row_offset + px];
                if z < pix.depth {
                    let n = (t.n0 * pw0 + t.n1 * pw1 + t.n2 * pw2).normalize_or_zero();
                    let c = (t.c0 * pw0 + t.c1 * pw1 + t.c2 * pw2) * z;
                    let uv = (t.uv0 * pw0 + t.uv1 * pw1 + t.uv2 * pw2) * z;
                    let part = (t.part0 * pw0 + t.part1 * pw1 + t.part2 * pw2) * z;
                    pix.depth = z;
                    pix.normal_view = [n.x, n.y, n.z];
                    pix.color_lin = [c.x, c.y, c.z];
                    pix.uv = [uv.x, uv.y];
                    pix.part = part;
                    pix.tri_idx = ti;
                }
            }
        }
    }
}

fn rasterize_gbuffer(
    meshes: &[RenderMesh],
    basis: &CameraBasis,
    width: usize,
    height: usize,
) -> (Vec<GBufferPixel>, Vec<ScreenTri>) {
    let tris = prepare_screen_triangles(meshes, basis, width, height);
    let mut gbuf = vec![GBufferPixel::default(); width * height];
    if tris.is_empty() {
        return (gbuf, tris);
    }

    const STRIP_H: usize = 32;
    let strip_count = (height + STRIP_H - 1) / STRIP_H;
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); strip_count];
    for (ti, tri) in tris.iter().enumerate() {
        let s0 = tri.min_y / STRIP_H;
        let s1 = (tri.max_y / STRIP_H).min(strip_count - 1);
        for bin in &mut bins[s0..=s1] {
            bin.push(ti as u32);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    {
        gbuf.par_chunks_mut(STRIP_H * width)
            .enumerate()
            .for_each(|(si, strip)| {
                let y_start = si * STRIP_H;
                let y_end = (y_start + STRIP_H).min(height);
                rasterize_strip(strip, width, y_start, y_end, &tris, &bins[si]);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for (si, strip) in gbuf.chunks_mut(STRIP_H * width).enumerate() {
            let y_start = si * STRIP_H;
            let y_end = (y_start + STRIP_H).min(height);
            rasterize_strip(strip, width, y_start, y_end, &tris, &bins[si]);
        }
    }

    (gbuf, tris)
}

// ───────────────────────────── Physical BRDFs, Bump Mapping & Shading ─────────────────────────────

#[inline]
fn reconstruct_view_pos(
    px: usize,
    py: usize,
    z_dist: f32,
    width: usize,
    height: usize,
    pixel_scale: f32,
) -> Vec3 {
    let ox = (px as f32 + 0.5) - 0.5 * width as f32;
    let oy = 0.5 * height as f32 - (py as f32 + 0.5);
    Vec3::new(
        ox * pixel_scale * z_dist,
        oy * pixel_scale * z_dist,
        -z_dist,
    )
}

/// Evaluate perspective-correct `(view_pos, uv)` on the exact triangle plane of `t` at screen
/// coordinate `(sx, sy)` (equivalent to GPU hardware `2×2` quad helper lanes for `dFdx` / `dFdy`,
/// never crossing UV cut seams or silhouette edges).
#[inline]
fn eval_tri_pos_uv_at(
    t: &ScreenTri,
    sx: f32,
    sy: f32,
    wf: f32,
    hf: f32,
    pixel_scale: f32,
) -> (Vec3, Vec2) {
    let (dx0, dy0) = (t.s2.y - t.s1.y, t.s1.x - t.s2.x);
    let (dx1, dy1) = (t.s0.y - t.s2.y, t.s2.x - t.s0.x);
    let w0 = ((sx - t.s1.x) * dx0 + (sy - t.s1.y) * dy0) * t.inv_area;
    let w1 = ((sx - t.s2.x) * dx1 + (sy - t.s2.y) * dy1) * t.inv_area;
    let w2 = 1.0 - w0 - w1;
    let pw0 = w0 * t.inv_z0;
    let pw1 = w1 * t.inv_z1;
    let pw2 = w2 * t.inv_z2;
    let inv_z = (pw0 + pw1 + pw2).max(1e-6);
    let z_dist = 1.0 / inv_z;
    let uv = (t.uv0 * pw0 + t.uv1 * pw1 + t.uv2 * pw2) * z_dist;
    let ox = sx - 0.5 * wf;
    let oy = 0.5 * hf - sy;
    let view_pos = Vec3::new(
        ox * pixel_scale * z_dist,
        oy * pixel_scale * z_dist,
        -z_dist,
    );
    (view_pos, uv)
}

/// Mikkelsen unparametrized surface bump perturbation (`perturbNormalArb` in Three.js
/// `bumpmap_pars_fragment.glsl.js`).
#[inline]
fn perturb_normal_arb(
    surf_pos: Vec3,
    surf_pos_dx: Vec3,
    surf_pos_dy: Vec3,
    surf_norm: Vec3,
    d_hdxy: Vec2,
) -> Vec3 {
    let sigma_x = (surf_pos_dx - surf_pos).normalize_or_zero();
    let sigma_y = (surf_pos_dy - surf_pos).normalize_or_zero();
    let r1 = sigma_y.cross(surf_norm);
    let r2 = surf_norm.cross(sigma_x);
    let f_det = sigma_x.dot(r1);
    if f_det.abs() < 1e-6 {
        return surf_norm;
    }
    let sign_det = if f_det >= 0.0 { 1.0 } else { -1.0 };
    let v_grad = (r1 * d_hdxy.x + r2 * d_hdxy.y) * sign_det;
    let n = (surf_norm * f_det.abs() - v_grad).normalize_or_zero();
    if n.length_squared() > 0.5 {
        n
    } else {
        surf_norm
    }
}

/// GGX microfacet specular (`BRDF_GGX` in Three.js with `KHR_materials_specular` `f0` & `f90`),
/// including the `N·L` cosine factor.
#[inline]
fn ggx_specular(n: Vec3, v: Vec3, l: Vec3, roughness: f32, f0: f32, f90: f32) -> f32 {
    let ndl = n.dot(l);
    let ndv = n.dot(v).max(1e-4);
    if ndl <= 0.0 {
        return 0.0;
    }
    let r = roughness.clamp(0.0525, 1.0);
    let h = (l + v).normalize_or_zero();
    let ndh = n.dot(h).max(0.0);
    let vdh = v.dot(h).max(0.0);
    let a = r * r;
    let a2 = a * a;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / (std::f32::consts::PI * denom * denom).max(1e-6);
    let k = (r + 1.0) * (r + 1.0) * 0.125;
    let g_v = ndv / (ndv * (1.0 - k) + k);
    let g_l = ndl / (ndl * (1.0 - k) + k);
    let fresnel = f0 + (f90 - f0) * (1.0 - vdh).powi(5);
    (d * g_v * g_l * fresnel) / (4.0 * ndv * ndl).max(1e-5) * ndl
}

/// Estevez & Kulla 2017 "Production Friendly Microfacet Sheen BRDF" (`D_Charlie * V_Neubelt`
/// in Three.js `BRDF_Sheen`), including the `N·L` cosine factor.
#[inline]
fn charlie_sheen_direct(n: Vec3, v: Vec3, l: Vec3, sheen_roughness: f32) -> f32 {
    let ndl = n.dot(l);
    if ndl <= 0.0 {
        return 0.0;
    }
    let ndv = n.dot(v).max(1e-4);
    let h = (l + v).normalize_or_zero();
    let ndh = n.dot(h).clamp(0.0, 1.0);
    let alpha = sheen_roughness.clamp(0.07, 1.0).powi(2);
    let inv_alpha = 1.0 / alpha;
    let sin2h = (1.0 - ndh * ndh).max(1e-4);
    let d_charlie =
        (2.0 + inv_alpha) * sin2h.powf(inv_alpha * 0.5) * (0.5 * std::f32::consts::FRAC_1_PI);
    let v_neubelt = (1.0 / (4.0 * (ndl + ndv - ndl * ndv)).max(1e-4)).min(1.0);
    (d_charlie * v_neubelt * ndl).min(4.0)
}

/// Analytic directional albedo approximation of Charlie sheen for indirect IBL irradiance.
#[inline]
fn charlie_sheen_ibl_brdf(sheen_roughness: f32, ndv: f32) -> f32 {
    let r = sheen_roughness.clamp(0.07, 1.0);
    let grazing = (1.0 - ndv).clamp(0.0, 1.0);
    let rim = grazing.powf(1.5 + 2.5 * (1.0 - r));
    let body = 0.045 * r * r;
    (body + (0.32 + 0.18 * r) * rim).clamp(0.0, 0.55)
}

#[inline]
fn reflect_view(view_dir: Vec3, normal: Vec3) -> Vec3 {
    (normal * (2.0 * normal.dot(view_dir)) - view_dir).normalize_or_zero()
}

#[allow(clippy::too_many_arguments)]
fn shade_skin_pixel(
    pix: &GBufferPixel,
    px: usize,
    py: usize,
    ss_w: usize,
    ss_h: usize,
    pixel_scale: f32,
    tris: &[ScreenTri],
    mats: &[ResolvedMeshMaterial<'_>],
    basis: &CameraBasis,
    view_pos: Vec3,
    world_pos: Vec3,
    geom_world_normal: Vec3,
    lighting: &ResolvedLighting,
    shadow: &ShadowMap,
    skin_tone_lin: Vec3,
) -> Vec3 {
    let tri = &tris[pix.tri_idx as usize];
    let mat = &mats[tri.mesh_idx as usize];

    // Shading.ts:42,57 — Planar block hand (`Skin && has_vertex_color`) uses `#ffffff * vertexColor`;
    // Realistic & Doll hands use `shading.skin_tone`; garments/mannequins use vertex/base color.
    let mut albedo = if mat.kind == MeshMaterialKind::Skin && !mat.has_vertex_color {
        skin_tone_lin
    } else {
        Vec3::from_array(pix.color_lin)
    };

    // SeamTexture bilinear albedo darkening + dHdxy_fwd + perturbNormalArb bump mapping (SEAM_BUMP = 1.5)
    let mut shading_world_normal = geom_world_normal;
    if let Some(seam_tex) = mat.seam_texture {
        let h0 = seam_tex.sample_bilinear(pix.uv[0], pix.uv[1]);
        albedo *= h0;

        if mat.seam_bump_scale > 0.0 {
            let wf = ss_w as f32;
            let hf = ss_h as f32;
            let sx = px as f32 + 0.5;
            let sy = py as f32 + 0.5;
            let (vp_dx, uv_dx) = eval_tri_pos_uv_at(tri, sx + 1.0, sy, wf, hf, pixel_scale);
            let (vp_dy, uv_dy) = eval_tri_pos_uv_at(tri, sx, sy + 1.0, wf, hf, pixel_scale);
            let h_dx = seam_tex.sample_bilinear(uv_dx.x, uv_dx.y);
            let h_dy = seam_tex.sample_bilinear(uv_dy.x, uv_dy.y);
            let d_hdxy = Vec2::new(
                mat.seam_bump_scale * (h_dx - h0),
                mat.seam_bump_scale * (h_dy - h0),
            );
            if d_hdxy.length_squared() > 1e-12 {
                let view_norm = Vec3::from_array(pix.normal_view);
                let perturbed_view = perturb_normal_arb(view_pos, vp_dx, vp_dy, view_norm, d_hdxy);
                shading_world_normal = basis.view_dir_to_world(perturbed_view).normalize_or_zero();
            }
        }
    }

    let finish = mat.finish;
    let roughness = finish.roughness.clamp(0.0525, 1.0);
    let spec_int = finish.specular_intensity.max(0.0);
    let f0 = 0.04 * spec_int;
    let f90 = spec_int.clamp(0.0, 1.0);
    let sheen = finish.sheen.max(0.0);
    let sheen_roughness = finish.sheen_roughness.clamp(0.07, 1.0);
    let clearcoat = finish.clearcoat.clamp(0.0, 1.0);
    let clearcoat_roughness = finish.clearcoat_roughness.clamp(0.0525, 1.0);

    let view_dir = (basis.eye - world_pos).normalize_or_zero();
    let inv_pi = std::f32::consts::FRAC_1_PI;
    let diffuse_brdf = albedo * inv_pi;

    // Clearcoat layer uses unperturbed geometric normal (matching Three.js `geometryClearcoatNormal`)
    let ndv = shading_world_normal.dot(view_dir).clamp(1e-4, 1.0);
    let ndv_cc = geom_world_normal.dot(view_dir).clamp(1e-4, 1.0);
    let cc_fresnel = if clearcoat > 0.0 {
        clearcoat * env_brdf_approx(0.04, 1.0, clearcoat_roughness, ndv_cc)
    } else {
        0.0
    };
    let base_layer_atten = (1.0 - cc_fresnel).max(0.0);

    // Physical skin SSS parameters (`materials.ts:31-35`)
    let skin_scatter = Vec3::new(1.0, 0.36, 0.24);
    let skin_wrap = 0.55f32;
    let skin_trans = 0.35f32;

    let eval_direct = |l_dir: Vec3, l_color: Vec3, l_int: f32, vis: f32| -> Vec3 {
        if l_int <= 0.0 || vis <= 0.0 {
            return Vec3::ZERO;
        }
        let light_col = l_color * (l_int * vis);
        let ndl = shading_world_normal.dot(l_dir);
        let diff_n = ndl.max(0.0);

        let mut direct_diffuse = light_col * diffuse_brdf * diff_n;
        let mut direct_spec = Vec3::splat(ggx_specular(
            shading_world_normal,
            view_dir,
            l_dir,
            roughness,
            f0,
            f90,
        )) * light_col;

        // Charlie fabric/skin sheen (`BRDF_Sheen`)
        if sheen > 0.0 && diff_n > 0.0 {
            let s_val =
                charlie_sheen_direct(shading_world_normal, view_dir, l_dir, sheen_roughness);
            direct_spec += light_col * mat.sheen_color_lin * (sheen * s_val);
        }

        // `RE_Direct_Skin` subsurface scattering (`materials.ts:48-55`)
        if mat.use_sss {
            let wrapped = ((ndl + skin_wrap) / (1.0 + skin_wrap)).max(0.0);
            let terminator = (wrapped - diff_n).max(0.0);
            let back_dir = (l_dir + shading_world_normal * 0.4).normalize_or_zero();
            let transmitted = view_dir.dot(-back_dir).clamp(0.0, 1.0).powi(4) * skin_trans;
            direct_diffuse += light_col * diffuse_brdf * skin_scatter * (terminator + transmitted);
        }

        let mut total = (direct_diffuse + direct_spec) * base_layer_atten;
        if clearcoat > 0.0 {
            let cc_spec = clearcoat
                * ggx_specular(
                    geom_world_normal,
                    view_dir,
                    l_dir,
                    clearcoat_roughness,
                    0.04,
                    1.0,
                );
            total += light_col * cc_spec;
        }
        total
    };

    // Shadow offset uses smooth unperturbed geometric normal (matches Three.js vertex shadow coord)
    let shadow_vis = shadow.sample_pcf(world_pos, geom_world_normal);
    let mut color = eval_direct(
        lighting.key_dir,
        lighting.key_color,
        lighting.key_intensity,
        shadow_vis,
    );
    color += eval_direct(
        lighting.rim_dir,
        lighting.rim_color,
        lighting.rim_intensity,
        1.0,
    );

    // HemisphereLight('#f2f4ff', '#3a3430', ambient * 0.8) + 6-panel RoomEnvironment IBL (ambient * 0.7)
    let hemi_t = shading_world_normal.y * 0.5 + 0.5;
    let hemi_irrad = lighting.hemi_ground.lerp(lighting.hemi_sky, hemi_t) * lighting.hemi_intensity;
    let ibl_irrad = sample_room_irradiance(shading_world_normal) * lighting.env_intensity;

    let spec_dfg = env_brdf_approx(f0, f90, roughness, ndv);
    let mut indirect_diffuse = diffuse_brdf * (hemi_irrad + ibl_irrad) * (1.0 - spec_dfg).max(0.0);

    let refl_dir = reflect_view(view_dir, shading_world_normal);
    let mut indirect_spec =
        sample_room_radiance(refl_dir, roughness) * (lighting.env_intensity * spec_dfg);

    if sheen > 0.0 {
        let sheen_ibl = sheen * charlie_sheen_ibl_brdf(sheen_roughness, ndv);
        indirect_spec += (ibl_irrad + hemi_irrad * 0.5) * inv_pi * mat.sheen_color_lin * sheen_ibl;
        indirect_diffuse *= (1.0 - sheen_ibl * 0.5).max(0.0);
    }

    color += (indirect_diffuse + indirect_spec) * base_layer_atten;

    if clearcoat > 0.0 {
        let refl_cc = reflect_view(view_dir, geom_world_normal);
        color += sample_room_radiance(refl_cc, clearcoat_roughness)
            * (lighting.env_intensity * cc_fresnel);
    }

    linear_to_srgb(neutral_tone_mapping(color))
}

/// Three.js `MeshToonMaterial` (`materials.ts:95-102`, `Shading.ts:57`):
/// 2-step `[70, 255]` or 3-step `[55, 150, 255]` `NearestFilter` gradient lookup over
/// `coord = dotNL * 0.5 + 0.5`, returning linear RGB `[0..1]` for `LineArtPass` `tShade`.
#[inline]
fn toon_gradient_level(ndl: f32, toon_steps: u8) -> f32 {
    let coord = (ndl * 0.5 + 0.5).clamp(0.0, 1.0);
    if toon_steps >= 3 {
        if coord >= (2.0 / 3.0) {
            1.0
        } else if coord >= (1.0 / 3.0) {
            150.0 / 255.0
        } else {
            55.0 / 255.0
        }
    } else if coord >= 0.5 {
        1.0
    } else {
        70.0 / 255.0
    }
}

fn shade_toon_pixel_linear(
    pix: &GBufferPixel,
    tris: &[ScreenTri],
    mats: &[ResolvedMeshMaterial<'_>],
    world_pos: Vec3,
    world_normal: Vec3,
    lighting: &ResolvedLighting,
    shadow: &ShadowMap,
    toon_steps: u8,
) -> Vec3 {
    let tri = &tris[pix.tri_idx as usize];
    let mat = &mats[tri.mesh_idx as usize];
    let toon_base_lin = srgb_to_linear(TOON_BASE_SRGB);
    // Shading.ts:43,57 — `colored = look !== 'skin'`: multiply `#e7e2d8` by vertex/mesh color when colored
    let diffuse_lin = if mat.has_vertex_color || mat.kind != MeshMaterialKind::Skin {
        toon_base_lin * Vec3::from_array(pix.color_lin)
    } else {
        toon_base_lin
    };

    let inv_pi = std::f32::consts::FRAC_1_PI;
    let shadow_vis = shadow.sample_pcf(world_pos, world_normal);
    let key_grad = toon_gradient_level(world_normal.dot(lighting.key_dir), toon_steps);
    let mut lit = lighting.key_color * (lighting.key_intensity * shadow_vis * key_grad);

    if lighting.rim_intensity > 0.0 {
        let rim_grad = toon_gradient_level(world_normal.dot(lighting.rim_dir), toon_steps);
        lit += lighting.rim_color * (lighting.rim_intensity * rim_grad);
    }

    let hemi_t = world_normal.y * 0.5 + 0.5;
    let hemi_irrad = lighting.hemi_ground.lerp(lighting.hemi_sky, hemi_t) * lighting.hemi_intensity;
    lit = (lit + hemi_irrad) * (diffuse_lin * inv_pi);
    lit.clamp(Vec3::ZERO, Vec3::ONE)
}

// ───────────────────────────── 1:1 LineArtPass.ts + apparentRidges.ts ─────────────────────────────

#[inline]
fn pack_part_alpha(part: f32) -> f32 {
    (1.0 - PART_STEP * part).clamp(1e-4, 1.0)
}

#[inline]
fn is_fabric_alpha(a: f32) -> bool {
    a > 0.0 && a < FABRIC_ALPHA_LIMIT
}

#[inline]
fn same_surface_alpha(a: f32, b: f32) -> bool {
    (a - b).abs() < SAME_SURFACE_ALPHA_EPS
}

#[inline]
fn fetch_normal_texel(pix: &GBufferPixel) -> [f32; 4] {
    if pix.tri_idx == u32::MAX {
        [0.0, 0.0, 0.0, 0.0]
    } else {
        [
            pix.normal_view[0] * 0.5 + 0.5,
            pix.normal_view[1] * 0.5 + 0.5,
            pix.normal_view[2] * 0.5 + 0.5,
            pack_part_alpha(pix.part),
        ]
    }
}

/// True `GL_LINEAR` + `GL_CLAMP_TO_EDGE` `texture2D(tNormal, uv)` over the `2×` `normalTarget`.
#[inline]
fn sample_normal_bilinear(
    gbuf: &[GBufferPixel],
    ss_w: usize,
    ss_h: usize,
    u: f32,
    v: f32,
) -> [f32; 4] {
    let fx = u * ss_w as f32 - 0.5;
    let fy = v * ss_h as f32 - 0.5;
    let x0_i = fx.floor() as isize;
    let y0_i = fy.floor() as isize;
    let tx = fx - x0_i as f32;
    let ty = fy - y0_i as f32;
    let max_x = (ss_w - 1) as isize;
    let max_y = (ss_h - 1) as isize;
    let x0 = x0_i.clamp(0, max_x) as usize;
    let x1 = (x0_i + 1).clamp(0, max_x) as usize;
    let y0 = y0_i.clamp(0, max_y) as usize * ss_w;
    let y1 = (y0_i + 1).clamp(0, max_y) as usize * ss_w;

    let s00 = fetch_normal_texel(&gbuf[y0 + x0]);
    let s10 = fetch_normal_texel(&gbuf[y0 + x1]);
    let s01 = fetch_normal_texel(&gbuf[y1 + x0]);
    let s11 = fetch_normal_texel(&gbuf[y1 + x1]);

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;
    [
        s00[0] * w00 + s10[0] * w10 + s01[0] * w01 + s11[0] * w11,
        s00[1] * w00 + s10[1] * w10 + s01[1] * w01 + s11[1] * w11,
        s00[2] * w00 + s10[2] * w10 + s01[2] * w01 + s11[2] * w11,
        s00[3] * w00 + s10[3] * w10 + s01[3] * w01 + s11[3] * w11,
    ]
}

/// Compute `ridgeTarget` (`apparentRidges.ts`: `RIDGE_FIELD`) at `1×` CSS resolution
/// `(ridge_w, ridge_h)` sampling `2×` `tNormal` with `ridgeStep = (2.0 / ridge_w, 2.0 / ridge_h)`.
fn compute_ridge_field(
    gbuf: &[GBufferPixel],
    ss_w: usize,
    ss_h: usize,
    ridge_w: usize,
    ridge_h: usize,
) -> Vec<[f32; 4]> {
    let mut field = vec![[0.0f32; 4]; ridge_w * ridge_h];
    let step_u = 2.0 / ridge_w as f32;
    let step_v = 2.0 / ridge_h as f32;

    let compute_row = |ry: usize, row_out: &mut [[f32; 4]]| {
        let v = (ry as f32 + 0.5) / ridge_h as f32;
        for (rx, dst) in row_out.iter_mut().enumerate() {
            let u = (rx as f32 + 0.5) / ridge_w as f32;
            let center = sample_normal_bilinear(gbuf, ss_w, ss_h, u, v);
            if !is_fabric_alpha(center[3]) {
                continue;
            }
            let cid = center[3];
            let mut continuous = true;
            let mut difference = |du: f32, dv: f32| -> Vec3 {
                let a = sample_normal_bilinear(gbuf, ss_w, ss_h, u + du, v + dv);
                let b = sample_normal_bilinear(gbuf, ss_w, ss_h, u - du, v - dv);
                continuous =
                    continuous && same_surface_alpha(a[3], cid) && same_surface_alpha(b[3], cid);
                Vec3::new(a[0] - b[0], a[1] - b[1], a[2] - b[2])
            };

            let across = difference(step_u, step_v);
            let along = difference(step_u, -step_v);
            let dx = (across + along) * 0.5 + difference(step_u, 0.0);
            let dy = (across - along) * 0.5 + difference(0.0, step_v);
            if !continuous {
                continue;
            }

            let a = dx.dot(dx);
            let b = dx.dot(dy);
            let c = dy.dot(dy);
            let axis = Vec2::new(a - c, 2.0 * b);
            let lambda = 0.5 * (a + c + axis.length());
            let inv_l = 1.0 / lambda.max(1e-6);
            *dst = [
                axis.x * inv_l * 0.5 + 0.5,
                axis.y * inv_l * 0.5 + 0.5,
                lambda.sqrt() * 0.5,
                1.0,
            ];
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        field
            .par_chunks_mut(ridge_w)
            .enumerate()
            .for_each(|(ry, row)| compute_row(ry, row));
    }
    #[cfg(target_family = "wasm")]
    {
        for (ry, row) in field.chunks_mut(ridge_w).enumerate() {
            compute_row(ry, row);
        }
    }
    field
}

/// True `GL_LINEAR` + `GL_CLAMP_TO_EDGE` `texture2D(tRidge, uv)` over the `1×` `ridgeTarget`.
#[inline]
fn sample_ridge_rgba_bilinear(
    field: &[[f32; 4]],
    ridge_w: usize,
    ridge_h: usize,
    uv: Vec2,
) -> [f32; 4] {
    let fx = uv.x * ridge_w as f32 - 0.5;
    let fy = uv.y * ridge_h as f32 - 0.5;
    let x0_i = fx.floor() as isize;
    let y0_i = fy.floor() as isize;
    let tx = fx - x0_i as f32;
    let ty = fy - y0_i as f32;
    let max_x = (ridge_w - 1) as isize;
    let max_y = (ridge_h - 1) as isize;
    let x0 = x0_i.clamp(0, max_x) as usize;
    let x1 = (x0_i + 1).clamp(0, max_x) as usize;
    let y0 = y0_i.clamp(0, max_y) as usize * ridge_w;
    let y1 = (y0_i + 1).clamp(0, max_y) as usize * ridge_w;

    let s00 = field[y0 + x0];
    let s10 = field[y0 + x1];
    let s01 = field[y1 + x0];
    let s11 = field[y1 + x1];

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;
    [
        s00[0] * w00 + s10[0] * w10 + s01[0] * w01 + s11[0] * w11,
        s00[1] * w00 + s10[1] * w10 + s01[1] * w01 + s11[1] * w11,
        s00[2] * w00 + s10[2] * w10 + s01[2] * w01 + s11[2] * w11,
        s00[3] * w00 + s10[3] * w10 + s01[3] * w01 + s11[3] * w11,
    ]
}

/// Exact 1:1 port of `ridgeLine(uv, width)` in `apparentRidges.ts:46-73`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn eval_ridge_line(
    field: &[[f32; 4]],
    ridge_w: usize,
    ridge_h: usize,
    ss_w: usize,
    ss_h: usize,
    uv: Vec2,
    line_radius: f32,
    crease_min: f32,
    crease_max: f32,
) -> f32 {
    let f = sample_ridge_rgba_bilinear(field, ridge_w, ridge_h, uv);
    let q = f[2] * 2.0;
    if q * q <= crease_min || f[3] < 0.99 {
        return 0.0;
    }
    let axis = Vec2::new(f[0] * 2.0 - 1.0, f[1] * 2.0 - 1.0);
    let prominence = axis.length();
    if prominence < 0.2 {
        return 0.0;
    }
    let cosine = (axis.x / prominence).clamp(-1.0, 1.0);
    let mut direction = Vec2::new(
        (0.5 * (1.0 + cosine)).max(0.0).sqrt(),
        (0.5 * (1.0 - cosine)).max(0.0).sqrt(),
    );
    if axis.y < 0.0 {
        direction.y = -direction.y;
    }

    let ridge_step = Vec2::new(2.0 / ridge_w as f32, 2.0 / ridge_h as f32);
    let offset = direction * ridge_step;
    let left_rgba = sample_ridge_rgba_bilinear(field, ridge_w, ridge_h, uv - offset);
    let right_rgba = sample_ridge_rgba_bilinear(field, ridge_w, ridge_h, uv + offset);
    let left_w = left_rgba[3];
    let right_w = right_rgba[3];
    if left_w.min(right_w) < 0.5 {
        return 0.0;
    }
    // Boundary validity normalization (`left.x /= left.y; right.x /= right.y;`)
    let left_x = left_rgba[2] / left_w;
    let right_x = right_rgba[2] / right_w;

    // 3-point parabola subpixel peak distance fit
    let bend = 2.0 * (q - left_x - right_x);
    if bend <= 0.0 {
        return 0.0;
    }
    let radius = Vec2::new(offset.x * ss_w as f32, offset.y * ss_h as f32).length();
    let distance = radius * (right_x - left_x).abs() / bend;
    let stroke = (line_radius + 0.5 - distance).clamp(0.0, 1.0);
    let strength = smoothstep(crease_min, crease_max, q * q);
    stroke * strength * smoothstep(0.04, 0.2, bend / q) * smoothstep(0.2, 0.6, prominence)
}

// ───────────────────────────── Main Render Entry Point (Full 2× SSAA) ─────────────────────────────

#[inline]
fn resolve_supersample_dimensions(width: usize, height: usize) -> (usize, usize, bool) {
    if width.saturating_mul(2) <= MAX_SSAA_SIDE && height.saturating_mul(2) <= MAX_SSAA_SIDE {
        (width * 2, height * 2, true)
    } else {
        (width, height, false)
    }
}

/// Average `N` RGBA `[0..1]` supersamples using Premultiplied Alpha when `transparent_bg == true`
/// so silhouette edges never suffer from gray/black background color bleeding.
#[inline]
fn resolve_rgba_samples(samples: &[[f32; 4]], transparent_bg: bool, dst: &mut [u8]) {
    let inv_n = 1.0 / samples.len() as f32;
    if transparent_bg {
        let mut pm_r = 0.0f32;
        let mut pm_g = 0.0f32;
        let mut pm_b = 0.0f32;
        let mut sum_a = 0.0f32;
        for s in samples {
            let a = s[3];
            pm_r += s[0] * a;
            pm_g += s[1] * a;
            pm_b += s[2] * a;
            sum_a += a;
        }
        let out_a = sum_a * inv_n;
        let a_u8 = to_u8(out_a);
        if a_u8 == 0 || sum_a <= 1e-6 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            let inv_sum_a = 1.0 / sum_a;
            dst[0] = to_u8(pm_r * inv_sum_a);
            dst[1] = to_u8(pm_g * inv_sum_a);
            dst[2] = to_u8(pm_b * inv_sum_a);
            dst[3] = a_u8;
        }
    } else {
        let mut r = 0.0f32;
        let mut g = 0.0f32;
        let mut b = 0.0f32;
        for s in samples {
            r += s[0];
            g += s[1];
            b += s[2];
        }
        dst[0] = to_u8(r * inv_n);
        dst[1] = to_u8(g * inv_n);
        dst[2] = to_u8(b * inv_n);
        dst[3] = 255;
    }
}

/// Render meshes into an RGBA8 buffer (`width * height * 4` bytes, row-major, sRGB,
/// non-premultiplied alpha). Pass `overlay = None` for clean canvas baking.
pub fn render_handref(
    meshes: &[RenderMesh],
    camera: &HandRefCamera,
    light: &HandRefLight,
    shading: &HandRefShading,
    overlay: Option<&ViewportOverlay>,
    size: (u32, u32),
) -> Vec<u8> {
    let width = size.0.max(1) as usize;
    let height = size.1.max(1) as usize;
    let (ss_w, ss_h, is_2x) = resolve_supersample_dimensions(width, height);

    let basis = CameraBasis::from_camera(camera, size.0.max(1), size.1.max(1));
    let lighting = resolve_lighting(&basis, light);
    let resolved_mats: Vec<ResolvedMeshMaterial<'_>> =
        meshes.iter().map(ResolvedMeshMaterial::from_mesh).collect();
    let (gbuf, tris) = rasterize_gbuffer(meshes, &basis, ss_w, ss_h);

    let need_shadow = matches!(
        shading.mode,
        HandRefShadingMode::Skin | HandRefShadingMode::Notan
    ) || (shading.mode == HandRefShadingMode::LineArt && shading.line_shade);
    let shadow = if need_shadow {
        Some(ShadowMap::build(meshes, lighting.key_dir, SHADOW_MAP_SIZE))
    } else {
        None
    };

    let pixel_scale = 2.0 / (basis.focal_y * ss_h as f32);
    let bg_srgb = Vec3::from_array(shading.background);
    let skin_tone_lin = srgb_to_linear(Vec3::from_array(shading.skin_tone));
    let mut out = vec![0u8; width * height * 4];

    match shading.mode {
        HandRefShadingMode::Skin | HandRefShadingMode::Notan => {
            let shadow_ref = shadow.as_ref().unwrap();
            let is_notan = shading.mode == HandRefShadingMode::Notan;
            let notan_thresh = shading.notan_threshold;
            let transparent_bg = shading.transparent_bg;

            let eval_sample = |sx: usize, sy: usize| -> [f32; 4] {
                let pix = &gbuf[sy * ss_w + sx];
                if pix.tri_idx == u32::MAX {
                    return if transparent_bg {
                        [0.0, 0.0, 0.0, 0.0]
                    } else {
                        [bg_srgb.x, bg_srgb.y, bg_srgb.z, 1.0]
                    };
                }
                let view_pos = reconstruct_view_pos(sx, sy, pix.depth, ss_w, ss_h, pixel_scale);
                let world_pos = basis.eye + basis.view_dir_to_world(view_pos);
                let geom_world_normal = basis
                    .view_dir_to_world(Vec3::from_array(pix.normal_view))
                    .normalize_or_zero();

                let fg_srgb = if is_notan {
                    let ndl = geom_world_normal.dot(lighting.key_dir);
                    if ndl >= notan_thresh
                        && shadow_ref.sample_pcf(world_pos, geom_world_normal) >= 0.5
                    {
                        NOTAN_LIGHT_SRGB
                    } else {
                        NOTAN_SHADOW_SRGB
                    }
                } else {
                    shade_skin_pixel(
                        pix,
                        sx,
                        sy,
                        ss_w,
                        ss_h,
                        pixel_scale,
                        &tris,
                        &resolved_mats,
                        &basis,
                        view_pos,
                        world_pos,
                        geom_world_normal,
                        &lighting,
                        shadow_ref,
                        skin_tone_lin,
                    )
                };
                [fg_srgb.x, fg_srgb.y, fg_srgb.z, 1.0]
            };

            let shade_row = |y: usize, row_rgba: &mut [u8]| {
                if is_2x {
                    let sy0 = y * 2;
                    let sy1 = sy0 + 1;
                    for x in 0..width {
                        let sx0 = x * 2;
                        let sx1 = sx0 + 1;
                        let samples = [
                            eval_sample(sx0, sy0),
                            eval_sample(sx1, sy0),
                            eval_sample(sx0, sy1),
                            eval_sample(sx1, sy1),
                        ];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                } else {
                    for x in 0..width {
                        let samples = [eval_sample(x, y)];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            {
                out.par_chunks_mut(width * 4)
                    .enumerate()
                    .for_each(|(y, row)| shade_row(y, row));
            }
            #[cfg(target_family = "wasm")]
            {
                for (y, row) in out.chunks_mut(width * 4).enumerate() {
                    shade_row(y, row);
                }
            }
        }
        HandRefShadingMode::LineArt => {
            let has_fabric = meshes.iter().any(|m| {
                m.part_id >= FABRIC_PART_ID
                    || m.part_ids
                        .as_ref()
                        .is_some_and(|pids| pids.iter().any(|&p| p > FABRIC_PART_ID as f32 - 0.5))
            });
            let ridge_field = if has_fabric {
                Some(compute_ridge_field(&gbuf, ss_w, ss_h, width, height))
            } else {
                None
            };

            let dpr = ss_w as f32 / width as f32;
            let angle = shading.line_threshold_deg.clamp(1.0, 89.0) * DEG_TO_RAD;
            let crease_min = 2.0 - 2.0 * angle.cos();
            let crease_max = 2.0 - 2.0 * (angle + 10.0 * DEG_TO_RAD).cos();
            let line_width = shading.line_width.clamp(0.5, 8.0) * dpr;
            let rad_out = line_width * 0.5;
            let rad_in = line_width * 0.35;
            let use_shade = shading.line_shade;
            let transparent_bg = shading.transparent_bg;
            let toon_steps = shading.toon_steps;
            let shadow_ref = shadow.as_ref();
            let paper_lin = srgb_to_linear(PAPER_SRGB);
            let ink_lin = srgb_to_linear(INK_SRGB);

            const DIRS: [(isize, isize); 8] = [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
                (-1, -1),
            ];
            let last_x = (ss_w - 1) as isize;
            let last_y = (ss_h - 1) as isize;

            let eval_line_sample = |sx: usize, sy: usize| -> (f32, &GBufferPixel, Vec3, Vec3) {
                let center = &gbuf[sy * ss_w + sx];
                let covered = center.tri_idx != u32::MAX;
                let center_a = if covered {
                    pack_part_alpha(center.part)
                } else {
                    0.0
                };
                let center_n = Vec3::from_array(center.normal_view);
                let center_p = if covered {
                    reconstruct_view_pos(sx, sy, center.depth, ss_w, ss_h, pixel_scale)
                } else {
                    Vec3::ZERO
                };

                let mut line = if let Some(rf) = &ridge_field {
                    if is_fabric_alpha(center_a) {
                        let uv = Vec2::new(
                            (sx as f32 + 0.5) / ss_w as f32,
                            (sy as f32 + 0.5) / ss_h as f32,
                        );
                        eval_ridge_line(
                            rf, width, height, ss_w, ss_h, uv, rad_in, crease_min, crease_max,
                        )
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                for (di, &(dx, dy)) in DIRS.iter().enumerate() {
                    let scale = if di < 4 {
                        1.0
                    } else {
                        std::f32::consts::FRAC_1_SQRT_2
                    };
                    let step_out = rad_out * scale;
                    let step_in = rad_in * scale;
                    for j in 0..2 {
                        let dist_out = step_out.floor() as isize + j;
                        let dist_in = step_in.floor() as isize + j;
                        let w_out = if j == 0 { 1.0 } else { step_out.fract() };
                        let w_in = if j == 0 { 1.0 } else { step_in.fract() };

                        if dist_out > 0 && w_out > line {
                            let rx = (sx as isize + dx * dist_out).clamp(0, last_x) as usize;
                            let ry = (sy as isize + dy * dist_out).clamp(0, last_y) as usize;
                            let rim_cov = gbuf[ry * ss_w + rx].tri_idx != u32::MAX;
                            if covered != rim_cov {
                                line = w_out;
                            }
                        }
                        if covered && dist_in > 0 && w_in > line {
                            let px_n = (sx as isize + dx * dist_in).clamp(0, last_x) as usize;
                            let py_n = (sy as isize + dy * dist_in).clamp(0, last_y) as usize;
                            let s = &gbuf[py_n * ss_w + px_n];
                            if s.tri_idx != u32::MAX {
                                let s_a = pack_part_alpha(s.part);
                                let inner = if !same_surface_alpha(s_a, center_a) {
                                    1.0
                                } else {
                                    let sp = reconstruct_view_pos(
                                        px_n,
                                        py_n,
                                        s.depth,
                                        ss_w,
                                        ss_h,
                                        pixel_scale,
                                    );
                                    let delta = sp - center_p;
                                    let gap = center_n.dot(delta) / (-center_p.z * pixel_scale);
                                    let occlusion = if delta.z > 0.0 {
                                        smoothstep(1.0, 2.5, gap)
                                    } else {
                                        0.0
                                    };
                                    if is_fabric_alpha(center_a) {
                                        occlusion
                                    } else {
                                        let dn = Vec3::from_array(s.normal_view) - center_n;
                                        occlusion.max(smoothstep(
                                            crease_min,
                                            crease_max,
                                            dn.length_squared(),
                                        ))
                                    }
                                };
                                line = line.max(w_in * inner);
                            }
                        }
                    }
                }

                (line.clamp(0.0, 1.0), center, center_p, center_n)
            };

            let eval_rgba_sample = |sx: usize, sy: usize| -> [f32; 4] {
                let (line, center, center_p, center_n) = eval_line_sample(sx, sy);
                let covered = center.tri_idx != u32::MAX;
                if transparent_bg {
                    if !use_shade {
                        [INK_SRGB.x, INK_SRGB.y, INK_SRGB.z, line]
                    } else if !covered {
                        if line <= 0.0 {
                            [0.0, 0.0, 0.0, 0.0]
                        } else {
                            [INK_SRGB.x, INK_SRGB.y, INK_SRGB.z, line]
                        }
                    } else {
                        let world_pos = basis.eye + basis.view_dir_to_world(center_p);
                        let world_normal = basis.view_dir_to_world(center_n).normalize_or_zero();
                        let shade_lin = shade_toon_pixel_linear(
                            center,
                            &tris,
                            &resolved_mats,
                            world_pos,
                            world_normal,
                            &lighting,
                            shadow_ref.unwrap(),
                            toon_steps,
                        );
                        let base_lin = paper_lin.lerp(shade_lin, 0.85);
                        let col_srgb = linear_to_srgb(base_lin.lerp(ink_lin, line));
                        [col_srgb.x, col_srgb.y, col_srgb.z, 1.0]
                    }
                } else {
                    let base_lin = if use_shade && covered {
                        let world_pos = basis.eye + basis.view_dir_to_world(center_p);
                        let world_normal = basis.view_dir_to_world(center_n).normalize_or_zero();
                        let shade_lin = shade_toon_pixel_linear(
                            center,
                            &tris,
                            &resolved_mats,
                            world_pos,
                            world_normal,
                            &lighting,
                            shadow_ref.unwrap(),
                            toon_steps,
                        );
                        paper_lin.lerp(shade_lin, 0.85)
                    } else {
                        paper_lin
                    };
                    let col_srgb = linear_to_srgb(base_lin.lerp(ink_lin, line));
                    [col_srgb.x, col_srgb.y, col_srgb.z, 1.0]
                }
            };

            let shade_row = |y: usize, row_rgba: &mut [u8]| {
                if transparent_bg && !use_shade {
                    // Pure ink transparent-background fast path: exact `#1d1b1a` RGB + 2× SSAA alpha
                    if is_2x {
                        let sy0 = y * 2;
                        let sy1 = sy0 + 1;
                        for x in 0..width {
                            let sx0 = x * 2;
                            let sx1 = sx0 + 1;
                            let a = 0.25
                                * (eval_line_sample(sx0, sy0).0
                                    + eval_line_sample(sx1, sy0).0
                                    + eval_line_sample(sx0, sy1).0
                                    + eval_line_sample(sx1, sy1).0);
                            let a_u8 = to_u8(a);
                            let dst = &mut row_rgba[x * 4..x * 4 + 4];
                            if a_u8 == 0 {
                                dst.copy_from_slice(&[0, 0, 0, 0]);
                            } else {
                                dst[0] = INK_RGBA_U8[0];
                                dst[1] = INK_RGBA_U8[1];
                                dst[2] = INK_RGBA_U8[2];
                                dst[3] = a_u8;
                            }
                        }
                    } else {
                        for x in 0..width {
                            let a_u8 = to_u8(eval_line_sample(x, y).0);
                            let dst = &mut row_rgba[x * 4..x * 4 + 4];
                            if a_u8 == 0 {
                                dst.copy_from_slice(&[0, 0, 0, 0]);
                            } else {
                                dst[0] = INK_RGBA_U8[0];
                                dst[1] = INK_RGBA_U8[1];
                                dst[2] = INK_RGBA_U8[2];
                                dst[3] = a_u8;
                            }
                        }
                    }
                } else if is_2x {
                    let sy0 = y * 2;
                    let sy1 = sy0 + 1;
                    for x in 0..width {
                        let sx0 = x * 2;
                        let sx1 = sx0 + 1;
                        let samples = [
                            eval_rgba_sample(sx0, sy0),
                            eval_rgba_sample(sx1, sy0),
                            eval_rgba_sample(sx0, sy1),
                            eval_rgba_sample(sx1, sy1),
                        ];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                } else {
                    for x in 0..width {
                        let samples = [eval_rgba_sample(x, y)];
                        resolve_rgba_samples(
                            &samples,
                            transparent_bg,
                            &mut row_rgba[x * 4..x * 4 + 4],
                        );
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            {
                out.par_chunks_mut(width * 4)
                    .enumerate()
                    .for_each(|(y, row)| shade_row(y, row));
            }
            #[cfg(target_family = "wasm")]
            {
                for (y, row) in out.chunks_mut(width * 4).enumerate() {
                    shade_row(y, row);
                }
            }
        }
    }

    if let Some(ov) = overlay {
        draw_overlay(&mut out, width, height, ov);
    }

    out
}

// ───────────────────────────── Anti-Aliased 2D Overlay Rasterizer ─────────────────────────────

#[inline]
fn blend_pixel_over(dst: &mut [u8], src_rgba: [u8; 4], coverage: f32) {
    let sa = (src_rgba[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if sa <= 1e-4 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return;
    }
    let inv_a = 1.0 / out_a;
    for c in 0..3 {
        let sc = src_rgba[c] as f32 / 255.0;
        let dc = dst[c] as f32 / 255.0;
        let oc = (sc * sa + dc * da * (1.0 - sa)) * inv_a;
        dst[c] = to_u8(oc);
    }
    dst[3] = to_u8(out_a);
}

fn draw_aa_segment(
    buf: &mut [u8],
    width: usize,
    height: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    line_width: f32,
    color: [u8; 4],
    dashed: bool,
    dash_phase: f32,
) {
    let half_w = (line_width * 0.5).max(0.5);
    let pad = half_w + 1.5;
    let min_x = x0.min(x1) - pad;
    let max_x = x0.max(x1) + pad;
    let min_y = y0.min(y1) - pad;
    let max_y = y0.max(y1) + pad;
    if max_x < 0.0 || max_y < 0.0 || min_x >= width as f32 || min_y >= height as f32 {
        return;
    }
    let ix0 = min_x.floor().max(0.0) as usize;
    let ix1 = max_x.ceil().min((width - 1) as f32) as usize;
    let iy0 = min_y.floor().max(0.0) as usize;
    let iy1 = max_y.ceil().min((height - 1) as f32) as usize;

    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = dx * dx + dy * dy;
    let len = len_sq.sqrt();
    let dash_len = (line_width * 3.5).max(6.0);
    let gap_len = (line_width * 2.2).max(4.0);
    let period = dash_len + gap_len;

    for py in iy0..=iy1 {
        let y = py as f32 + 0.5;
        let row = py * width * 4;
        for px in ix0..=ix1 {
            let x = px as f32 + 0.5;
            let t = if len_sq > 1e-6 {
                (((x - x0) * dx + (y - y0) * dy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let qx = x0 + dx * t;
            let qy = y0 + dy * t;
            let dist = ((x - qx) * (x - qx) + (y - qy) * (y - qy)).sqrt();
            let mut cov = (half_w + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            if dashed {
                let s = (dash_phase + t * len) % period;
                if s > dash_len {
                    // Smooth dash edges
                    let edge = (s - dash_len).min(period - s);
                    cov *= (0.5 - edge).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        continue;
                    }
                }
            }
            let off = row + px * 4;
            blend_pixel_over(&mut buf[off..off + 4], color, cov);
        }
    }
}

fn draw_aa_circle(buf: &mut [u8], width: usize, height: usize, c: &OverlayCircle) {
    let outer = c.radius + c.stroke_width * 0.5 + 1.5;
    let min_x = c.cx - outer;
    let max_x = c.cx + outer;
    let min_y = c.cy - outer;
    let max_y = c.cy + outer;
    if max_x < 0.0 || max_y < 0.0 || min_x >= width as f32 || min_y >= height as f32 {
        return;
    }
    let ix0 = min_x.floor().max(0.0) as usize;
    let ix1 = max_x.ceil().min((width - 1) as f32) as usize;
    let iy0 = min_y.floor().max(0.0) as usize;
    let iy1 = max_y.ceil().min((height - 1) as f32) as usize;
    let half_sw = c.stroke_width * 0.5;

    for py in iy0..=iy1 {
        let y = py as f32 + 0.5;
        let row = py * width * 4;
        for px in ix0..=ix1 {
            let x = px as f32 + 0.5;
            let dist = ((x - c.cx) * (x - c.cx) + (y - c.cy) * (y - c.cy)).sqrt();
            let off = row + px * 4;
            if c.fill[3] > 0 {
                let fill_cov = (c.radius + 0.5 - dist).clamp(0.0, 1.0);
                if fill_cov > 0.0 {
                    blend_pixel_over(&mut buf[off..off + 4], c.fill, fill_cov);
                }
            }
            if c.stroke[3] > 0 && c.stroke_width > 0.0 {
                let ring_dist = (dist - c.radius).abs();
                let stroke_cov = (half_sw + 0.5 - ring_dist).clamp(0.0, 1.0);
                if stroke_cov > 0.0 {
                    blend_pixel_over(&mut buf[off..off + 4], c.stroke, stroke_cov);
                }
            }
        }
    }
}

/// Draw anti-aliased 2D overlay primitives directly onto an RGBA8 framebuffer.
pub fn draw_overlay(buf: &mut [u8], width: usize, height: usize, overlay: &ViewportOverlay) {
    for line in &overlay.lines {
        let &OverlayLine {
            x0,
            y0,
            x1,
            y1,
            width: w,
            color,
            dashed,
        } = line;
        draw_aa_segment(buf, width, height, x0, y0, x1, y1, w, color, dashed, 0.0);
    }
    for poly in &overlay.polylines {
        let OverlayPolyline {
            points,
            width: w,
            color,
            dashed,
        } = poly;
        let mut phase = 0.0f32;
        for seg in points.windows(2) {
            let [x0, y0] = seg[0];
            let [x1, y1] = seg[1];
            draw_aa_segment(
                buf, width, height, x0, y0, x1, y1, *w, *color, *dashed, phase,
            );
            phase += ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        }
    }
    for circle in &overlay.circles {
        draw_aa_circle(buf, width, height, circle);
    }
}

// ───────────────────────────── Unit Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handref::hand::{
        HandAsset, HandBodies, HandSceneConfig, build_hand_meshes, hand_camera_preset,
    };
    use crate::handref::types::{FabricFinish, GrayTexture, HandSide, HandStyle, HandsMode};
    use std::path::Path;
    use std::sync::Arc;

    const REFERENCE_GLB: &str = "/Users/dfsteve/.gemini/antigravity/brain/64f33b1f-0dc4-4e2a-a15b-b2339011469b/scratch/handref/public/models/hand-right.glb";

    fn unit_cube_mesh(part_id: u8, material: MeshMaterialKind) -> RenderMesh {
        let r = 0.06f32;
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [[-r, -r, r], [r, -r, r], [r, r, r], [-r, r, r]],
            ),
            (
                [0.0, 0.0, -1.0],
                [[r, -r, -r], [-r, -r, -r], [-r, r, -r], [r, r, -r]],
            ),
            (
                [1.0, 0.0, 0.0],
                [[r, -r, r], [r, -r, -r], [r, r, -r], [r, r, r]],
            ),
            (
                [-1.0, 0.0, 0.0],
                [[-r, -r, -r], [-r, -r, r], [-r, r, r], [-r, r, -r]],
            ),
            (
                [0.0, 1.0, 0.0],
                [[-r, r, r], [r, r, r], [r, r, -r], [-r, r, -r]],
            ),
            (
                [0.0, -1.0, 0.0],
                [[-r, -r, -r], [r, -r, -r], [r, -r, r], [-r, -r, r]],
            ),
        ];
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();
        for (n, verts) in faces {
            let base = positions.len() as u32;
            for v in verts {
                positions.push(v);
                normals.push(n);
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        RenderMesh {
            positions,
            normals,
            colors: None,
            indices,
            part_id,
            material,
            base_color: [0.9, 0.78, 0.68],
            double_sided: false,
            front_face_shadow_only: false,
            ..Default::default()
        }
    }

    #[test]
    fn camera_helpers_roundtrip_hitchcock_and_fit_points() {
        let cam = HandRefCamera::default();
        let w = 640u32;
        let h = 480u32;
        let (orig, dir) = screen_ray(&cam, 320.0, 240.0, w, h);
        let p = [
            orig[0] + dir[0] * 0.4,
            orig[1] + dir[1] * 0.4,
            orig[2] + dir[2] * 0.4,
        ];
        let proj = project_point(&cam, p, w, h).expect("center point projects");
        assert!((proj[0] - 320.0).abs() < 1e-3);
        assert!((proj[1] - 240.0).abs() < 1e-3);
        assert!((proj[2] - 0.4).abs() < 1e-3);

        let zoomed = zoom_camera(&cam, 0.5);
        let d0 = (Vec3::from_array(cam.eye) - Vec3::from_array(cam.target)).length();
        let d1 = (Vec3::from_array(zoomed.eye) - Vec3::from_array(zoomed.target)).length();
        assert!((d1 - d0 * 0.5).abs() < 1e-4);

        let dolly = hitchcock_fov(&cam, 70.0);
        assert!((dolly.fov_deg - 70.0).abs() < 1e-4);
        let dd = (Vec3::from_array(dolly.eye) - Vec3::from_array(dolly.target)).length();
        assert!(
            dd < d0,
            "wider FOV moves camera closer to preserve subject scale"
        );

        let orb = orbit_camera(&cam, 0.4, 0.2);
        let do_dist = (Vec3::from_array(orb.eye) - Vec3::from_array(orb.target)).length();
        assert!((do_dist - d0).abs() < 1e-4);

        // Positive delta_pitch_rad (drag down) must raise camera elevation, matching
        // `trackball_orbit_camera` and clamping cleanly at ±88° without pole flip.
        let flat_cam = HandRefCamera {
            eye: [0.0, 0.0, 1.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        };
        let orb_down = orbit_camera(&flat_cam, 0.0, 0.3);
        let tb_down = trackball_orbit_camera(&flat_cam, 0.0, 0.3);
        assert!(
            orb_down.eye[1] > 0.25 && (orb_down.eye[1] - tb_down.eye[1]).abs() < 1e-5,
            "orbit_camera positive pitch must raise eye identically to trackball_orbit_camera: orb={:?} tb={:?}",
            orb_down.eye,
            tb_down.eye
        );
        let orb_up = orbit_camera(&flat_cam, 0.0, -0.3);
        let tb_up = trackball_orbit_camera(&flat_cam, 0.0, -0.3);
        assert!(
            orb_up.eye[1] < -0.25 && (orb_up.eye[1] - tb_up.eye[1]).abs() < 1e-5,
            "orbit_camera negative pitch must lower eye identically to trackball_orbit_camera: orb={:?} tb={:?}",
            orb_up.eye,
            tb_up.eye
        );

        let mut high = flat_cam;
        let mut low = flat_cam;
        for _ in 0..20 {
            high = orbit_camera(&high, 0.1, 0.4);
            low = orbit_camera(&low, -0.1, -0.4);
        }
        let max_sin = (88.0 * DEG_TO_RAD).sin();
        assert!(
            (high.eye[1] - max_sin).abs() < 1e-3,
            "upper pole clamp failed: eye={:?}",
            high.eye
        );
        assert!(
            (low.eye[1] + max_sin).abs() < 1e-3,
            "lower pole clamp failed: eye={:?}",
            low.eye
        );
        // Pulling back away from clamped poles must move smoothly in the opposite direction.
        let backed_off_high = orbit_camera(&high, 0.0, -0.3);
        let backed_off_low = orbit_camera(&low, 0.0, 0.3);
        assert!(backed_off_high.eye[1] < high.eye[1] - 0.01);
        assert!(backed_off_low.eye[1] > low.eye[1] + 0.01);

        // Verify `fit_camera_to_points` encloses full upper/lower mannequin + floor disc without clipping
        let mut points = Vec::new();
        for &y in &[-0.28f32, 0.0, 0.31] {
            for k in 0..16 {
                let a = (k as f32 / 16.0) * std::f32::consts::TAU;
                let rad = if y < -0.2 { 0.22 } else { 0.16 };
                points.push([rad * a.cos(), y, rad * a.sin()]);
            }
        }
        let base_view_dir = (Vec3::from_array(cam.eye) - Vec3::from_array(cam.target)).normalize();

        for &(vw, vh) in &[(360u32, 640u32), (720, 540), (960, 420)] {
            let aspect = vw as f32 / vh as f32;
            let fitted = fit_camera_to_points(&cam, &points, aspect, DEFAULT_CAMERA_FILL);
            let fitted_dir =
                (Vec3::from_array(fitted.eye) - Vec3::from_array(fitted.target)).normalize();
            assert!(
                fitted_dir.dot(base_view_dir) > 0.9999,
                "fit_camera_to_points must preserve viewing direction"
            );

            let margin_x = vw as f32 * (1.0 - DEFAULT_CAMERA_FILL) * 0.5;
            let margin_y = vh as f32 * (1.0 - DEFAULT_CAMERA_FILL) * 0.5;
            let mut min_sx = f32::INFINITY;
            let mut max_sx = f32::NEG_INFINITY;
            let mut min_sy = f32::INFINITY;
            let mut max_sy = f32::NEG_INFINITY;
            for &pt in &points {
                let sp = project_point(&fitted, pt, vw, vh).expect("fitted point visible");
                min_sx = min_sx.min(sp[0]);
                max_sx = max_sx.max(sp[0]);
                min_sy = min_sy.min(sp[1]);
                max_sy = max_sy.max(sp[1]);
            }
            assert!(
                min_sx >= margin_x - 0.5
                    && max_sx <= vw as f32 - margin_x + 0.5
                    && min_sy >= margin_y - 0.5
                    && max_sy <= vh as f32 - margin_y + 0.5,
                "points clipped outside fill bounds on {vw}x{vh}: x=[{min_sx}, {max_sx}], y=[{min_sy}, {max_sy}]"
            );
            // At least one axis must tightly match the fill margin
            let tight_x =
                (min_sx - margin_x).abs() < 1.0 || ((vw as f32 - margin_x) - max_sx).abs() < 1.0;
            let tight_y =
                (min_sy - margin_y).abs() < 1.0 || ((vh as f32 - margin_y) - max_sy).abs() < 1.0;
            assert!(tight_x || tight_y, "framing must tightly fit subject");
        }
    }

    #[test]
    fn shadow_map_zero_acne_on_grazing_slopes_and_smooth_bilinear_pcf() {
        // Large sloped flat quad tilted at 74° to the light (harsh grazing angle test)
        let tilt = 74.0 * DEG_TO_RAD;
        let n = Vec3::new(tilt.sin(), 0.0, tilt.cos()).normalize();
        let tangent = Vec3::new(tilt.cos(), 0.0, -tilt.sin()).normalize();
        let bitan = Vec3::Y;
        let r = 0.14f32;
        let corners = [
            -tangent * r - bitan * r,
            tangent * r - bitan * r,
            tangent * r + bitan * r,
            -tangent * r + bitan * r,
        ];
        let receiver = RenderMesh {
            positions: corners.map(|v| v.to_array()).to_vec(),
            normals: vec![n.to_array(); 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            part_id: 1,
            material: MeshMaterialKind::Mannequin,
            base_color: [0.85, 0.85, 0.85],
            ..Default::default()
        };

        let key_dir = Vec3::Z;
        let shadow_alone = ShadowMap::build(&[receiver.clone()], key_dir, SHADOW_MAP_SIZE);
        for iy in -25..=25 {
            for ix in -25..=25 {
                let p = tangent * (ix as f32 * 0.004) + bitan * (iy as f32 * 0.004);
                let vis = shadow_alone.sample_pcf(p, n);
                assert!(
                    (vis - 1.0).abs() < 1e-4,
                    "unoccluded 74°-tilted surface must have zero shadow acne (got vis={vis} at ({ix},{iy}))"
                );
            }
        }

        // Add a small close contact occluder 5mm in front of the plane -> verify crisp shadow + smooth bilinear penumbra
        let occ_z = 0.005f32;
        let occ_r = 0.025f32;
        let occluder = RenderMesh {
            positions: vec![
                [-occ_r, -occ_r, occ_z],
                [occ_r, -occ_r, occ_z],
                [occ_r, occ_r, occ_z],
                [-occ_r, occ_r, occ_z],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            part_id: 6,
            material: MeshMaterialKind::Fabric,
            double_sided: true,
            front_face_shadow_only: true,
            ..Default::default()
        };
        let flat_receiver = RenderMesh {
            positions: vec![
                [-0.12, -0.12, 0.0],
                [0.12, -0.12, 0.0],
                [0.12, 0.12, 0.0],
                [-0.12, 0.12, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            part_id: 1,
            material: MeshMaterialKind::Mannequin,
            ..Default::default()
        };
        let shadow_contact = ShadowMap::build(&[flat_receiver, occluder], key_dir, SHADOW_MAP_SIZE);
        assert!(
            shadow_contact.sample_pcf(Vec3::ZERO, Vec3::Z) < 0.02,
            "5mm close contact shadow under collar/finger must be preserved"
        );
        // Sweep across the penumbra edge at x = occ_r (0.025m) in fine 0.05mm sub-texel steps
        let mut prev_vis = 0.0f32;
        let mut intermediate_taps = 0usize;
        for k in 0..40 {
            let x = occ_r - 0.001 + (k as f32) * 0.00005;
            let vis = shadow_contact.sample_pcf(Vec3::new(x, 0.0, 0.0), Vec3::Z);
            assert!(
                vis + 1e-4 >= prev_vis,
                "bilinear PCF penumbra must increase monotonically without stair-step jumps ({prev_vis} -> {vis})"
            );
            if vis > 0.05 && vis < 0.95 {
                intermediate_taps += 1;
            }
            prev_vis = vis;
        }
        assert!(
            intermediate_taps >= 12,
            "sub-texel bilinear PCF must produce smooth continuous penumbra (got {intermediate_taps} intermediate steps)"
        );
    }

    #[test]
    fn seam_texture_bump_and_fabric_finish_studio_highlights() {
        // Build a 128x128 GrayTexture with a vertical dark seam groove around u = 0.5
        let tw = 128u32;
        let th = 128u32;
        let mut data = vec![255u8; (tw * th) as usize];
        for y in 0..th {
            for x in 0..tw {
                let du = ((x as f32) / (tw - 1) as f32 - 0.5).abs();
                let groove = (-((du / 0.035).powi(2))).exp() * 0.5;
                data[(y * tw + x) as usize] = to_u8(1.0 - groove);
            }
        }
        let seam_tex = Arc::new(GrayTexture {
            width: tw,
            height: th,
            data,
        });

        let cloth_quad = |bump_scale: f32, finish: FabricFinish| -> RenderMesh {
            let r = 0.09f32;
            RenderMesh {
                positions: vec![[-r, -r, 0.0], [r, -r, 0.0], [r, r, 0.0], [-r, r, 0.0]],
                normals: vec![[0.0, 0.0, 1.0]; 4],
                uvs: Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
                indices: vec![0, 1, 2, 0, 2, 3],
                part_id: FABRIC_PART_ID,
                material: MeshMaterialKind::Fabric,
                base_color: [0.85, 0.83, 0.79],
                seam_texture: Some(Arc::clone(&seam_tex)),
                seam_bump_scale: bump_scale,
                fabric_finish: Some(finish),
                double_sided: true,
                front_face_shadow_only: true,
                ..Default::default()
            }
        };

        let cam = HandRefCamera {
            eye: [0.0, 0.0, 0.34],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        };
        // Side light from the LEFT (-65° azimuth): left inner wall of groove should darken, right inner wall catch light
        let side_light = HandRefLight {
            azimuth_deg: -65.0,
            elevation_deg: 15.0,
            intensity: 3.0,
            ambient: 0.35,
            rim: 0.0,
        };
        let shading = HandRefShading {
            mode: HandRefShadingMode::Skin,
            ..Default::default()
        };

        let flat_img = render_handref(
            &[cloth_quad(0.0, FabricFinish::default())],
            &cam,
            &side_light,
            &shading,
            None,
            (128, 128),
        );
        let bump_img = render_handref(
            &[cloth_quad(1.5, FabricFinish::default())],
            &cam,
            &side_light,
            &shading,
            None,
            (128, 128),
        );

        let luma = |img: &[u8], x: usize, y: usize| -> f32 {
            let i = (y * 128 + x) * 4;
            0.299 * img[i] as f32 + 0.587 * img[i + 1] as f32 + 0.114 * img[i + 2] as f32
        };
        // Center groove (`x = 64`) is darkened by `seam_texture` albedo relative to untouched cloth (`x = 32`)
        assert!(
            luma(&flat_img, 64, 64) + 25.0 < luma(&flat_img, 32, 64),
            "SeamTexture must darken groove albedo"
        );
        // With bump = 1.5 and light from left (-X), right wall of groove (`x = 66`) is brighter than left wall (`x = 62`)
        let flat_asym = luma(&flat_img, 66, 64) - luma(&flat_img, 62, 64);
        let bump_asym = luma(&bump_img, 66, 64) - luma(&bump_img, 62, 64);
        assert!(
            bump_asym > flat_asym + 8.0,
            "UV bump perturbation must create directional 3D groove relief (flat_asym={flat_asym}, bump_asym={bump_asym})"
        );

        // Verify Down-jacket clearcoat (`clearcoat = 0.55`) produces stronger studio reflection than matte wool Coat
        let down_finish = FabricFinish {
            roughness: 0.55,
            sheen: 0.0,
            sheen_roughness: 0.0,
            specular_intensity: 0.5,
            clearcoat: 0.55,
            clearcoat_roughness: 0.32,
        };
        let coat_finish = FabricFinish {
            roughness: 0.95,
            sheen: 1.0,
            sheen_roughness: 0.85,
            specular_intensity: 0.08,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
        };
        let ambient_only = HandRefLight {
            azimuth_deg: 0.0,
            elevation_deg: 45.0,
            intensity: 0.0,
            ambient: 1.2,
            rim: 0.0,
        };
        let down_img = render_handref(
            &[cloth_quad(0.0, down_finish)],
            &cam,
            &ambient_only,
            &shading,
            None,
            (96, 96),
        );
        let coat_img = render_handref(
            &[cloth_quad(0.0, coat_finish)],
            &cam,
            &ambient_only,
            &shading,
            None,
            (96, 96),
        );
        let down_center = down_img[(48 * 96 + 48) * 4];
        let coat_center = coat_img[(48 * 96 + 48) * 4];
        assert!(
            down_center > coat_center + 4,
            "clearcoat nylon must reflect front RoomEnvironment fill softbox more strongly than matte wool ({down_center} vs {coat_center})"
        );
    }

    #[test]
    fn lineart_per_vertex_part_ids_half_step_vs_panel_boundary() {
        let cam = HandRefCamera {
            eye: [0.0, 0.0, 0.35],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        };
        let light = HandRefLight::default();
        let shading = HandRefShading {
            mode: HandRefShadingMode::LineArt,
            line_shade: false,
            transparent_bg: true,
            line_width: 1.5,
            ..Default::default()
        };

        // Coplanar two-panel quad split vertically at x = 0:
        // Case A: half-step 6.0 vs 6.5 (`|6.0 - 6.5| = 0.5 < 0.625` -> NO inner line!)
        let make_split_quad = |right_part: f32| -> RenderMesh {
            let r = 0.08f32;
            RenderMesh {
                positions: vec![
                    [-r, -r, 0.0],
                    [0.0, -r, 0.0],
                    [0.0, r, 0.0],
                    [-r, r, 0.0],
                    [0.0, -r, 0.0],
                    [r, -r, 0.0],
                    [r, r, 0.0],
                    [0.0, r, 0.0],
                ],
                normals: vec![[0.0, 0.0, 1.0]; 8],
                part_ids: Some(vec![
                    6.0, 6.0, 6.0, 6.0, right_part, right_part, right_part, right_part,
                ]),
                indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
                part_id: FABRIC_PART_ID,
                material: MeshMaterialKind::Fabric,
                double_sided: true,
                front_face_shadow_only: true,
                ..Default::default()
            }
        };

        let half_step_img = render_handref(
            &[make_split_quad(6.5)],
            &cam,
            &light,
            &shading,
            None,
            (128, 128),
        );
        let full_step_img = render_handref(
            &[make_split_quad(7.0)],
            &cam,
            &light,
            &shading,
            None,
            (128, 128),
        );

        let count_center_seam_ink = |img: &[u8]| -> usize {
            let mut n = 0;
            for y in 44..84 {
                for x in 61..67 {
                    if img[(y * 128 + x) * 4 + 3] > 32 {
                        n += 1;
                    }
                }
            }
            n
        };
        assert_eq!(
            count_center_seam_ink(&half_step_img),
            0,
            "0.5 half-step part_id gradient must NOT produce spurious inner seam line"
        );
        assert!(
            count_center_seam_ink(&full_step_img) >= 40,
            "1.0 discrete part_id boundary must draw crisp inner seam line"
        );
    }

    #[test]
    fn render_three_modes_and_transparent_baking_on_cube() {
        let mesh = unit_cube_mesh(0, MeshMaterialKind::Skin);
        let cam = HandRefCamera::default();
        let light = HandRefLight::default();

        // 1. Skin transparent background (2× SSAA with premultiplied alpha resolve)
        let mut shading = HandRefShading {
            mode: HandRefShadingMode::Skin,
            transparent_bg: true,
            ..Default::default()
        };
        let rgba = render_handref(&[mesh.clone()], &cam, &light, &shading, None, (128, 128));
        assert_eq!(rgba.len(), 128 * 128 * 4);
        assert_eq!(rgba[3], 0, "corner background pixel must have alpha = 0");
        let opaque_count = rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
        assert!(
            opaque_count > 500,
            "subject must have opaque interior pixels"
        );
        // Verify semi-transparent silhouette AA pixels exist and have uncontaminated non-dark skin RGB
        let edge_pixels: Vec<&[u8]> = rgba
            .chunks_exact(4)
            .filter(|p| p[3] > 0 && p[3] < 255)
            .collect();
        assert!(
            edge_pixels.len() > 30,
            "2× SSAA must produce smooth anti-aliased silhouette edge pixels"
        );
        for px in &edge_pixels {
            assert!(
                px[0] > 60,
                "premultiplied alpha resolve must prevent black halo on semi-transparent skin edge (got {:?})",
                px
            );
        }

        // 2. Notan transparent background
        shading.mode = HandRefShadingMode::Notan;
        let notan = render_handref(&[mesh.clone()], &cam, &light, &shading, None, (128, 128));
        assert_eq!(notan[3], 0);
        assert!(notan.chunks_exact(4).filter(|p| p[3] == 255).count() > 500);

        // 3. LineArt transparent pure-ink baking (line_shade = false)
        shading.mode = HandRefShadingMode::LineArt;
        shading.line_shade = false;
        let lineart = render_handref(&[mesh.clone()], &cam, &light, &shading, None, (128, 128));
        assert_eq!(
            lineart[3], 0,
            "background must be transparent in lineart bake"
        );
        let ink_pixels: Vec<&[u8]> = lineart.chunks_exact(4).filter(|p| p[3] > 0).collect();
        assert!(
            ink_pixels.len() > 80,
            "lineart must produce visible ink strokes"
        );
        for px in &ink_pixels {
            assert_eq!([px[0], px[1], px[2]], INK_RGBA_U8);
        }

        // 4. LineArt with shade + fabric apparent ridges (part_id = 6)
        let fabric_mesh = unit_cube_mesh(FABRIC_PART_ID, MeshMaterialKind::Fabric);
        shading.line_shade = true;
        shading.transparent_bg = true;
        let fabric_line = render_handref(&[fabric_mesh], &cam, &light, &shading, None, (128, 128));
        assert_eq!(fabric_line[3], 0);
        assert!(fabric_line.chunks_exact(4).filter(|p| p[3] > 200).count() > 500);

        // 5. Overlay rendering smoke test
        let overlay = ViewportOverlay {
            lines: vec![OverlayLine {
                x0: 10.0,
                y0: 10.0,
                x1: 110.0,
                y1: 20.0,
                width: 2.0,
                color: [255, 64, 64, 255],
                dashed: true,
            }],
            circles: vec![OverlayCircle {
                cx: 64.0,
                cy: 64.0,
                radius: 8.0,
                fill: [255, 255, 255, 220],
                stroke: [20, 20, 20, 255],
                stroke_width: 2.0,
            }],
            polylines: vec![OverlayPolyline {
                points: vec![[20.0, 90.0], [60.0, 100.0], [100.0, 85.0]],
                width: 2.0,
                color: [64, 160, 255, 255],
                dashed: false,
            }],
        };
        shading.transparent_bg = false;
        shading.mode = HandRefShadingMode::Skin;
        let with_ov = render_handref(&[mesh], &cam, &light, &shading, Some(&overlay), (128, 128));
        assert_eq!(with_ov[3], 255);
    }

    #[test]
    fn render_real_hand_glb_all_modes() {
        let path = Path::new(REFERENCE_GLB);
        if !path.exists() {
            return;
        }
        let bytes = std::fs::read(path).expect("read hand-right.glb");
        let base = HandAsset::from_glb_bytes_with_subdivision(&bytes, 1).expect("load hand L1");
        let mut bodies = HandBodies::new(base);
        let cfg = HandSceneConfig {
            mode: HandsMode::Single,
            single_side: HandSide::Right,
            style: HandStyle::Realistic,
            ..Default::default()
        };
        let scene = build_hand_meshes(&mut bodies, &cfg);
        let cam = hand_camera_preset(
            "back-34",
            &scene.primary_frame,
            scene.framing_radius,
            35.0,
            None,
        )
        .expect("back-34 camera");
        let light = HANDREF_LIGHT_PRESETS[0].apply_to(HandRefLight::default());

        for (mode, line_shade) in [
            (HandRefShadingMode::Skin, false),
            (HandRefShadingMode::Notan, false),
            (HandRefShadingMode::LineArt, false),
            (HandRefShadingMode::LineArt, true),
        ] {
            let shading = HandRefShading {
                mode,
                line_shade,
                transparent_bg: true,
                ..Default::default()
            };
            let img = render_handref(&scene.meshes, &cam, &light, &shading, None, (192, 192));
            assert_eq!(img[3], 0, "mode {mode:?} corner must be transparent");
            let non_empty = img.chunks_exact(4).filter(|p| p[3] > 0).count();
            assert!(
                non_empty > 400,
                "mode {mode:?} (line_shade={line_shade}) rendered too few pixels: {non_empty}"
            );
        }

        // Verify mirrored Left hand renders front-facing (not backface-culled) & all 3 styles render
        for (style, side, boniness) in [
            (HandStyle::Realistic, HandSide::Left, 0.85),
            (HandStyle::Doll, HandSide::Right, 0.0),
            (HandStyle::Planar, HandSide::Left, 0.0),
        ] {
            let c = HandSceneConfig {
                mode: HandsMode::Single,
                single_side: side,
                style,
                boniness,
                ..Default::default()
            };
            let s = build_hand_meshes(&mut bodies, &c);
            let cam_s =
                hand_camera_preset("back-34", &s.primary_frame, s.framing_radius, 35.0, None)
                    .expect("camera");
            let sh = HandRefShading {
                mode: HandRefShadingMode::Skin,
                transparent_bg: true,
                ..Default::default()
            };
            let img = render_handref(&s.meshes, &cam_s, &light, &sh, None, (160, 160));
            assert_eq!(img[3], 0);
            let opaque = img.chunks_exact(4).filter(|p| p[3] == 255).count();
            assert!(
                opaque > 800,
                "style={style:?} side={side:?} rendered too few opaque pixels: {opaque}"
            );
        }
    }

    #[test]
    fn fabric_apparent_ridges_detect_cloth_fold() {
        // Build a double-sided cloth sheet with a realistic cloth fold along Y
        // (`w = 0.014` in scene space = 3.5 cm fold in body space at TORSO_SCALE = 0.4).
        let make_cloth_fold = |nx: usize, ny: usize, fold_half_w: f32, amp: f32| -> RenderMesh {
            let mut positions = Vec::with_capacity((nx + 1) * (ny + 1));
            let mut normals = Vec::with_capacity((nx + 1) * (ny + 1));
            let mut indices = Vec::with_capacity(nx * ny * 6);
            for iy in 0..=ny {
                let v = (iy as f32 / ny as f32 - 0.5) * 0.24;
                for ix in 0..=nx {
                    let u = (ix as f32 / nx as f32 - 0.5) * 0.24;
                    let z = amp * (-(u / fold_half_w).powi(2)).exp();
                    let dz_du = z * (-2.0 * u / (fold_half_w * fold_half_w));
                    let n = Vec3::new(-dz_du, 0.0, 1.0).normalize();
                    positions.push([u, v, z]);
                    normals.push([n.x, n.y, n.z]);
                }
            }
            for iy in 0..ny {
                for ix in 0..nx {
                    let a = (iy * (nx + 1) + ix) as u32;
                    let b = a + 1;
                    let c = a + (nx + 1) as u32;
                    let d = c + 1;
                    indices.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }
            RenderMesh {
                positions,
                normals,
                colors: None,
                indices,
                part_id: FABRIC_PART_ID,
                material: MeshMaterialKind::Fabric,
                base_color: [0.85, 0.85, 0.88],
                double_sided: true,
                front_face_shadow_only: true,
                ..Default::default()
            }
        };

        let cam = HandRefCamera {
            eye: [0.0, 0.0, 0.45],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        };
        let light = HandRefLight::default();
        let shading = HandRefShading {
            mode: HandRefShadingMode::LineArt,
            line_shade: false,
            line_threshold_deg: 10.0,
            line_width: 1.5,
            transparent_bg: true,
            ..Default::default()
        };

        let cloth_fold = make_cloth_fold(64, 16, 0.014, 0.026);
        let img = render_handref(&[cloth_fold], &cam, &light, &shading, None, (160, 160));
        // Inspect the central interior band (away from outer sheet silhouette) for ridge ink pixels
        let mut center_ink = 0usize;
        for y in 48..112 {
            for x in 68..92 {
                if img[(y * 160 + x) * 4 + 3] > 80 {
                    center_ink += 1;
                }
            }
        }
        assert!(
            center_ink >= 64,
            "apparent ridges must detect the central cloth fold peak (got {center_ink} bold ink pixels)"
        );

        // Broad low-curvature dome must NOT be painted black (`apparentRidges.ts:65`)
        let broad_dome = make_cloth_fold(64, 16, 0.09, 0.020);
        let dome_img = render_handref(&[broad_dome], &cam, &light, &shading, None, (160, 160));
        let mut dome_ink = 0usize;
        for y in 48..112 {
            for x in 68..92 {
                if dome_img[(y * 160 + x) * 4 + 3] > 20 {
                    dome_ink += 1;
                }
            }
        }
        assert_eq!(
            dome_ink, 0,
            "broad uniform-curvature region must not produce false ridge lines"
        );
    }
}
