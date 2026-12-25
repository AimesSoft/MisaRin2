//! Shared domain types for the HandRef 3D reference engine (M1 hands + M2 photo pose + M3 garment/cloth).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Active subject in the HandRef studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandRefSubject {
    Hands,
    Upper,
    Lower,
}

impl Default for HandRefSubject {
    fn default() -> Self {
        Self::Hands
    }
}

/// Single or pair hand display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandsMode {
    Single,
    Both,
}

impl Default for HandsMode {
    fn default() -> Self {
        Self::Single
    }
}

/// Left or right anatomical hand side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandSide {
    Left,
    Right,
}

impl Default for HandSide {
    fn default() -> Self {
        Self::Right
    }
}

/// Hand geometry style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandStyle {
    Realistic,
    Doll,
    Planar,
}

impl Default for HandStyle {
    fn default() -> Self {
        Self::Realistic
    }
}

/// Shading mode matching HandRef's skin / notan / lineart modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandRefShadingMode {
    Skin,
    Notan,
    LineArt,
}

impl Default for HandRefShadingMode {
    fn default() -> Self {
        Self::Skin
    }
}

/// Upper-body torso figure gender/proportion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpperFigure {
    Male,
    Female,
}

impl Default for UpperFigure {
    fn default() -> Self {
        Self::Male
    }
}

/// Garment kinds across upper and lower bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GarmentKind {
    Shirt,
    Coat,
    Down,
    Pleated,
    Skirt,
    Trousers,
}

impl GarmentKind {
    pub fn is_upper(self) -> bool {
        matches!(self, Self::Shirt | Self::Coat | Self::Down)
    }

    pub fn is_lower(self) -> bool {
        !self.is_upper()
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Shirt => "shirt",
            Self::Coat => "coat",
            Self::Down => "down",
            Self::Pleated => "pleated",
            Self::Skirt => "skirt",
            Self::Trousers => "trousers",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s {
            "shirt" => Some(Self::Shirt),
            "coat" => Some(Self::Coat),
            "down" => Some(Self::Down),
            "pleated" => Some(Self::Pleated),
            "skirt" => Some(Self::Skirt),
            "trousers" => Some(Self::Trousers),
            _ => None,
        }
    }
}

/// Shirt fit variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShirtFit {
    Slim,
    Regular,
    Loose,
}

impl Default for ShirtFit {
    fn default() -> Self {
        Self::Regular
    }
}

/// Shirt sleeve length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShirtSleeve {
    Long,
    Short,
}

impl Default for ShirtSleeve {
    fn default() -> Self {
        Self::Long
    }
}

/// Viewport interaction mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewportToolMode {
    Orbit,
    PullCloth,
    FineTuneJoints,
}

impl Default for ViewportToolMode {
    fn default() -> Self {
        Self::Orbit
    }
}

/// Camera lighting configuration relative to camera basis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HandRefLight {
    /// Azimuth in degrees (0 = front, + = right).
    pub azimuth_deg: f32,
    /// Elevation in degrees (+ = above).
    pub elevation_deg: f32,
    pub intensity: f32,
    pub ambient: f32,
    pub rim: f32,
}

impl Default for HandRefLight {
    fn default() -> Self {
        Self {
            azimuth_deg: -45.0,
            elevation_deg: 40.0,
            intensity: 2.6,
            ambient: 0.5,
            rim: 0.2,
        }
    }
}

/// Shading configuration matching HandRef's controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HandRefShading {
    pub mode: HandRefShadingMode,
    /// Linear/sRGB base skin tone [r, g, b] in 0..=1.
    pub skin_tone: [f32; 3],
    pub notan_threshold: f32,
    pub toon_steps: u8,
    pub line_width: f32,
    pub line_threshold_deg: f32,
    pub line_shade: bool,
    /// Background sRGB [r, g, b] in 0..=1.
    pub background: [f32; 3],
    /// When true, output transparent alpha for background pixels (default for canvas baking).
    pub transparent_bg: bool,
}

impl Default for HandRefShading {
    fn default() -> Self {
        Self {
            mode: HandRefShadingMode::Skin,
            skin_tone: [
                0xf1 as f32 / 255.0,
                0xc7 as f32 / 255.0,
                0xa8 as f32 / 255.0,
            ],
            notan_threshold: 0.35,
            toon_steps: 2,
            line_width: 1.5,
            line_threshold_deg: 12.0,
            line_shade: false,
            background: [
                0xf2 as f32 / 255.0,
                0xf3 as f32 / 255.0,
                0xf5 as f32 / 255.0,
            ],
            transparent_bg: false,
        }
    }
}

/// Perspective camera parameters in world space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HandRefCamera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_deg: f32,
}

impl Default for HandRefCamera {
    fn default() -> Self {
        Self {
            eye: [0.22, 0.08, 0.34],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_deg: 35.0,
        }
    }
}

/// Material class for a render mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshMaterialKind {
    Skin,
    Mannequin,
    Fabric,
    Trim,
    Prop,
}

/// Single-channel 8-bit grayscale texture (used by `SeamTexture` for pressed seam darkening, topstitching, and UV bump).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayTexture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl GrayTexture {
    /// Bilinearly sample `[u, v]` in `[0, 1]^2` and return normalized grayscale in `[0.0, 1.0]`.
    #[inline]
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        if self.width == 0 || self.height == 0 || self.data.is_empty() {
            return 1.0;
        }
        let u = u.clamp(0.0, 1.0) * (self.width as f32 - 1.0).max(0.0);
        let v = v.clamp(0.0, 1.0) * (self.height as f32 - 1.0).max(0.0);
        let x0 = (u.floor() as u32).min(self.width - 1);
        let y0 = (v.floor() as u32).min(self.height - 1);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = u - x0 as f32;
        let fy = v - y0 as f32;
        let at = |x: u32, y: u32| -> f32 {
            self.data
                .get((y * self.width + x) as usize)
                .copied()
                .unwrap_or(255) as f32
                * (1.0 / 255.0)
        };
        let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
        let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
        top * (1.0 - fy) + bot * fy
    }
}

/// Physical fabric BRDF finish parameters matching HandRef `FINISHES` (`MeshPhysicalMaterial`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FabricFinish {
    pub roughness: f32,
    pub sheen: f32,
    pub sheen_roughness: f32,
    pub specular_intensity: f32,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
}

impl Default for FabricFinish {
    fn default() -> Self {
        Self {
            roughness: 0.78,
            sheen: 0.25,
            sheen_roughness: 0.65,
            specular_intensity: 0.22,
            clearcoat: 0.0,
            clearcoat_roughness: 0.4,
        }
    }
}

/// Generic triangle mesh ready for the HandRef renderer (shared by hands, torso, and garments).
#[derive(Debug, Clone)]
pub struct RenderMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Optional per-vertex sRGB colors (used by planar hand style and `DressedForm` cloth/collar/lapel tints).
    pub colors: Option<Vec<[f32; 3]>>,
    /// Optional per-vertex 2D pattern UVs (used for `SeamTexture` albedo & bump normal perturbation).
    pub uvs: Option<Vec<[f32; 2]>>,
    /// Optional per-vertex floating-point part IDs (used for sub-panel line-art seam/lapel/crease boundaries).
    pub part_ids: Option<Vec<f32>>,
    /// Triangle indices (len % 3 == 0).
    pub indices: Vec<u32>,
    /// Fallback mesh-level part identifier encoded in line-art normal/id pass (5 = buttons, >= 6 = fabric).
    pub part_id: u8,
    pub material: MeshMaterialKind,
    /// Base albedo color in sRGB 0..=1 (ignored for Skin when shading overrides skin_tone).
    pub base_color: [f32; 3],
    /// Optional grayscale seam/stitching/crease texture (`1.0` = untouched cloth, `< 1.0` = darkened seam/stitch).
    pub seam_texture: Option<Arc<GrayTexture>>,
    /// Bump scale applied in UV space from `seam_texture` (`SEAM_BUMP = 1.5` in HandRef).
    pub seam_bump_scale: f32,
    /// Optional physical fabric BRDF parameters (`FINISHES` in `DressedForm.ts`).
    pub fabric_finish: Option<FabricFinish>,
    /// Render both sides (used for cloth shells).
    pub double_sided: bool,
    /// Cast shadow only from front faces (prevents self-shadow acne on double-sided cloth).
    pub front_face_shadow_only: bool,
}

impl Default for RenderMesh {
    fn default() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            colors: None,
            uvs: None,
            part_ids: None,
            indices: Vec::new(),
            part_id: 1,
            material: MeshMaterialKind::Mannequin,
            base_color: [0.85, 0.85, 0.85],
            seam_texture: None,
            seam_bump_scale: 0.0,
            fabric_finish: None,
            double_sided: false,
            front_face_shadow_only: false,
        }
    }
}

/// 2D screen-space overlay primitives (joints, rotation arcs, cloth grip) drawn on interactive viewports.
#[derive(Debug, Clone, Default)]
pub struct ViewportOverlay {
    pub lines: Vec<OverlayLine>,
    pub circles: Vec<OverlayCircle>,
    pub polylines: Vec<OverlayPolyline>,
}

#[derive(Debug, Clone, Copy)]
pub struct OverlayLine {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub width: f32,
    pub color: [u8; 4],
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct OverlayCircle {
    pub cx: f32,
    pub cy: f32,
    pub radius: f32,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub stroke_width: f32,
}

#[derive(Debug, Clone)]
pub struct OverlayPolyline {
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    pub color: [u8; 4],
    pub dashed: bool,
}

/// Number of hand articulation DOFs (matches HandRef ANGLE_COUNT = 23).
pub const HAND_ANGLE_COUNT: usize = 23;
/// Number of hand joints in the skeleton (0..25).
pub const HAND_JOINT_COUNT: usize = 25;
/// Number of torso joints in the skeleton (0..17).
pub const TORSO_JOINT_COUNT: usize = 17;
/// Number of torso articulation DOFs (matches HandRef TORSO_DOFS = 27).
pub const TORSO_ANGLE_COUNT: usize = 27;
