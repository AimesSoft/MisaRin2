//! 1:1 port of `src/garment/garments.ts` and `PATTERN_ANGLES` (`src/garment/pattern.ts`).
//!
//! Single source of truth for all 6 garment specifications (Shirt `male/female × slim/regular/loose × long/short`,
//! Coat `male/female`, Down jacket `male/female`, Pleated skirt `30..=85 cm`, Flared circle skirt, Trousers),
//! anisotropic/isotropic `FABRICS`, physical `FINISHES`, `BELT_FINISH`, and `pattern_angles` / `pattern_frames`.

use std::f64::consts::FRAC_PI_2;

use crate::handref::garment::archive::FabricTuning;
use crate::handref::garment::torso::{
    Figure, JOINT_HIP_L, JOINT_HIP_R, JOINT_SHOULDER_L, JOINT_SHOULDER_R, SupportMode, TORSO_DOFS,
    TorsoAngles, TorsoFrames, rest_torso_angles, torso_angles_by_preset, torso_forward_kinematics,
};
use crate::handref::types::{FabricFinish, GarmentKind, ShirtFit, ShirtSleeve, UpperFigure};

use super::cut::Quilting;

/// Half-angle (radians) left open on either side of center front for collar stand top & collar fall.
pub const COLLAR_OPENING: f64 = 0.12;

/// Coat belt loop positions around the waist (`0` = front center, `+` towards wearer's left, `1` = full turn).
pub const COAT_LOOPS: [f64; 3] = [0.25, 0.5, 0.75];

/// Trouser belt loop positions around the waist.
pub const TROUSER_LOOPS: [f64; 7] = [0.13, 0.29, 0.41, 0.5, 0.59, 0.71, 0.87];

/// Number of shirt buttons ordered from collar to hem.
pub const SHIRT_BUTTONS: usize = 7;

/// Pleated skirt length slider bounds (cm).
pub const PLEATED_LENGTH_MIN_CM: u32 = 30;
pub const PLEATED_LENGTH_MAX_CM: u32 = 85;
pub const DEFAULT_PLEATED_LENGTH_CM: u32 = 46;

/// Stiffness / sharpness tuning bounds.
pub const SHARPNESS_MIN: f32 = 0.0;
pub const SHARPNESS_MAX: f32 = 1.0;
pub const STIFFNESS_MIN: f32 = 0.25;
pub const STIFFNESS_MAX: f32 = 4.0;

/// In-plane woven fabric stiffness (N/m) along pattern weft, warp, and shear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weave {
    pub weft: f32,
    pub warp: f32,
    pub shear: f32,
}

/// Edge stretch compliance (m/N) or anisotropic woven stiffness (`Weave`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FabricStretch {
    Compliance(f32),
    Woven(Weave),
}

/// Physical simulation parameters for a fabric (`Fabric` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TailorFabric {
    /// Area density (kg/m²).
    pub density: f32,
    /// Stretch compliance (m/N) or anisotropic `Weave`.
    pub stretch: FabricStretch,
    /// Warp-to-weft compression compliance multiplier (`12.5` for trousers, `None` = `1.0`).
    pub warp_compression: Option<f32>,
    /// Bending rigidity (N·m).
    pub rigidity: f32,
    /// Crease sharpness (`0.0..=1.0`).
    pub sharpness: f32,
    /// Cloth thickness (m), used for body clearance, self-collision, and collar thickness.
    pub thickness: f32,
    /// Body contact friction coefficient.
    pub friction: f32,
    /// Velocity damping (1/s).
    pub damping: f32,
}

impl TailorFabric {
    #[inline]
    pub fn warp_compression_factor(&self) -> f32 {
        self.warp_compression.unwrap_or(1.0)
    }

    #[inline]
    pub fn is_woven(&self) -> bool {
        matches!(self.stretch, FabricStretch::Woven(_))
    }
}

/// Belt specification (`BeltSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeltSpec {
    pub height: f64,
    pub girth: f64,
    pub width: f64,
    pub loops: &'static [f64],
}

/// Flat shirt pattern block net dimensions from center line to side seam (`ShirtBlock` in `shirtPattern.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShirtBlock {
    pub front: f64,
    pub back: f64,
    pub hem: f64,
    pub suppression: f64,
    pub dart: f64,
    pub slope: f64,
    pub scoop: f64,
}

/// Center-front closing construction (`TopSpec['closing']`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosingStyle {
    Placket,
    Zip,
    Lap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosingSpec {
    pub style: ClosingStyle,
    pub width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrapeSpec {
    pub top: [f64; 2],
    pub hem: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpreadSpec {
    pub chest: f64,
    pub hem: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmholeSpec {
    pub depth: f64,
    pub shoulder: f64,
    pub width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SleeveReach {
    UpperArm(f64),
    Wrist(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SleeveSpec {
    pub bicep: f64,
    pub end: f64,
    pub reach: SleeveReach,
    pub band: f64,
    pub slack: f64,
    pub cuff_ease: f64,
    pub cap: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollarFallSpec {
    pub width: f64,
    pub point: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollarSpec {
    pub neckline: f64,
    pub stand: f64,
    pub fall: Option<CollarFallSpec>,
}

/// Upper-body garment specification (`TopSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopSpec {
    pub figure: UpperFigure,
    pub ease: f64,
    pub drape: DrapeSpec,
    pub block: Option<ShirtBlock>,
    pub spread: Option<SpreadSpec>,
    pub belt: Option<BeltSpec>,
    pub hem: f64,
    pub hem_rise: f64,
    pub armhole: ArmholeSpec,
    pub shoulder: f64,
    pub yoke: Option<f64>,
    pub closing: ClosingSpec,
    pub topstitch: bool,
    pub sleeve: SleeveSpec,
    pub collar: CollarSpec,
    pub buttons: usize,
    pub cell: f64,
    pub fabric: TailorFabric,
    pub quilting: Option<Quilting>,
}

/// Waistband specification (`WaistSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaistSpec {
    pub top: f64,
    pub width: f64,
    pub ease: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PleatYokeSpec {
    pub depth: f64,
    pub flare: f64,
}

/// Pleated skirt specification (`PleatedSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PleatedSpec {
    pub waist: WaistSpec,
    pub length: f64,
    pub pleats: usize,
    pub pitch: f64,
    pub yoke: PleatYokeSpec,
    pub flare: f64,
    pub crease: f64,
    pub cell: f64,
    pub fabric: TailorFabric,
    pub quilting: Option<Quilting>,
}

/// Circle/flared skirt specification (`FlaredSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlaredSpec {
    pub waist: WaistSpec,
    pub length: f64,
    pub sweep: f64,
    pub cell: f64,
    pub fabric: TailorFabric,
    pub quilting: Option<Quilting>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrousersBeltSpec {
    pub width: f64,
    pub loops: &'static [f64],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegSectionSpec {
    pub thigh: [f64; 2],
    pub knee: [f64; 2],
    pub hem: [f64; 2],
}

/// Tailored trousers specification (`TrousersSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrousersSpec {
    pub waist: WaistSpec,
    pub belt: TrousersBeltSpec,
    /// Which front leg panel overlaps on top at the fly (`1` = wearer's left, `-1` = right).
    pub fly: i32,
    pub ease: f64,
    pub rise: f64,
    pub leg: LegSectionSpec,
    pub hem: f64,
    pub crease: f64,
    pub cell: f64,
    pub fabric: TailorFabric,
    pub quilting: Option<Quilting>,
}

/// Unified 6-garment specification (`GarmentSpec` in `garments.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GarmentSpec {
    Top(TopSpec),
    Pleated(PleatedSpec),
    Flared(FlaredSpec),
    Trousers(TrousersSpec),
}

impl GarmentSpec {
    pub fn cell(&self) -> f64 {
        match self {
            Self::Top(s) => s.cell,
            Self::Pleated(s) => s.cell,
            Self::Flared(s) => s.cell,
            Self::Trousers(s) => s.cell,
        }
    }

    pub fn fabric(&self) -> TailorFabric {
        match self {
            Self::Top(s) => s.fabric,
            Self::Pleated(s) => s.fabric,
            Self::Flared(s) => s.fabric,
            Self::Trousers(s) => s.fabric,
        }
    }

    pub fn quilting(&self) -> Option<Quilting> {
        match self {
            Self::Top(s) => s.quilting,
            Self::Pleated(s) => s.quilting,
            Self::Flared(s) => s.quilting,
            Self::Trousers(s) => s.quilting,
        }
    }

    pub fn is_upper(&self) -> bool {
        matches!(self, Self::Top(_))
    }
}

/// 1:1 `FABRICS` table from `garments.ts`.
pub fn fabric_for(kind: GarmentKind) -> TailorFabric {
    match kind {
        GarmentKind::Shirt => TailorFabric {
            density: 0.13,
            stretch: FabricStretch::Woven(Weave {
                weft: 1600.0,
                warp: 2400.0,
                shear: 144.0,
            }),
            warp_compression: None,
            rigidity: 7.5e-6,
            sharpness: 0.55,
            thickness: 0.0035,
            friction: 0.5,
            damping: 3.0,
        },
        GarmentKind::Coat => TailorFabric {
            density: 0.6,
            stretch: FabricStretch::Compliance(1e-7),
            warp_compression: None,
            rigidity: 1.2e-5,
            sharpness: 0.2,
            thickness: 0.008,
            friction: 0.6,
            damping: 3.0,
        },
        GarmentKind::Down => TailorFabric {
            density: 0.35,
            stretch: FabricStretch::Compliance(1e-7),
            warp_compression: None,
            rigidity: 1.5e-4,
            sharpness: 0.2,
            thickness: 0.016,
            friction: 0.6,
            damping: 4.0,
        },
        GarmentKind::Pleated => TailorFabric {
            density: 0.22,
            stretch: FabricStretch::Compliance(1e-7),
            warp_compression: None,
            rigidity: 2.4e-5,
            sharpness: 0.5,
            thickness: 0.0018,
            friction: 0.3,
            damping: 2.0,
        },
        GarmentKind::Skirt => TailorFabric {
            density: 0.2,
            stretch: FabricStretch::Compliance(1e-7),
            warp_compression: None,
            rigidity: 8e-6,
            sharpness: 0.15,
            thickness: 0.003,
            friction: 0.35,
            damping: 2.0,
        },
        GarmentKind::Trousers => TailorFabric {
            density: 0.28,
            stretch: FabricStretch::Compliance(1e-7),
            warp_compression: Some(12.5),
            rigidity: 1e-5,
            sharpness: 0.45,
            thickness: 0.0025,
            friction: 0.25,
            damping: 3.0,
        },
    }
}

pub fn default_tuning(kind: GarmentKind) -> FabricTuning {
    FabricTuning {
        stiffness: 1.0,
        sharpness: fabric_for(kind).sharpness,
    }
}

pub fn tuned_fabric(spec: &GarmentSpec, tuning: FabricTuning) -> TailorFabric {
    let mut f = spec.fabric();
    f.rigidity *= tuning.stiffness.clamp(STIFFNESS_MIN, STIFFNESS_MAX);
    f.sharpness = tuning.sharpness.clamp(SHARPNESS_MIN, SHARPNESS_MAX);
    f
}

/// 1:1 `FINISHES` physical BRDF parameters from `garments.ts`.
pub fn finish_for(kind: GarmentKind) -> FabricFinish {
    match kind {
        GarmentKind::Shirt => FabricFinish {
            roughness: 0.66,
            sheen: 0.2,
            sheen_roughness: 0.35,
            specular_intensity: 0.35,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
        },
        GarmentKind::Coat => FabricFinish {
            roughness: 0.95,
            sheen: 1.0,
            sheen_roughness: 0.85,
            specular_intensity: 0.08,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
        },
        GarmentKind::Down => FabricFinish {
            roughness: 0.55,
            sheen: 0.0,
            sheen_roughness: 0.0,
            specular_intensity: 0.5,
            clearcoat: 0.55,
            clearcoat_roughness: 0.32,
        },
        GarmentKind::Pleated => FabricFinish {
            roughness: 0.8,
            sheen: 0.4,
            sheen_roughness: 0.6,
            specular_intensity: 0.2,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
        },
        GarmentKind::Skirt => FabricFinish {
            roughness: 0.6,
            sheen: 0.5,
            sheen_roughness: 0.4,
            specular_intensity: 0.35,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
        },
        GarmentKind::Trousers => FabricFinish {
            roughness: 0.82,
            sheen: 0.5,
            sheen_roughness: 0.6,
            specular_intensity: 0.18,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
        },
    }
}

/// 1:1 `BELT_FINISH` from `garments.ts` (waxed leather strap & horn buckle).
pub const BELT_FINISH: FabricFinish = FabricFinish {
    roughness: 0.5,
    sheen: 0.0,
    sheen_roughness: 0.0,
    specular_intensity: 0.5,
    clearcoat: 0.3,
    clearcoat_roughness: 0.4,
};

fn with_shirt_sleeve(long: TopSpec, sleeve: ShirtSleeve) -> TopSpec {
    match sleeve {
        ShirtSleeve::Long => long,
        ShirtSleeve::Short => {
            let bicep = long.sleeve.bicep;
            TopSpec {
                sleeve: SleeveSpec {
                    reach: SleeveReach::UpperArm(0.75),
                    end: bicep,
                    band: 0.0,
                    cuff_ease: 0.0,
                    slack: 0.0,
                    ..long.sleeve
                },
                ..long
            }
        }
    }
}

fn male_shirt_regular() -> TopSpec {
    TopSpec {
        figure: UpperFigure::Male,
        ease: 0.016,
        drape: DrapeSpec {
            top: [0.196, 0.136],
            hem: [0.2, 0.138],
        },
        block: Some(ShirtBlock {
            front: 0.265,
            back: 0.275,
            hem: 0.277,
            suppression: 0.005,
            dart: 0.0,
            slope: 0.34,
            scoop: 0.018,
        }),
        spread: None,
        belt: None,
        hem: 0.78,
        hem_rise: 0.07,
        armhole: ArmholeSpec {
            depth: 1.27,
            shoulder: 0.215,
            width: 0.07,
        },
        shoulder: 0.0,
        yoke: Some(1.39),
        closing: ClosingSpec {
            style: ClosingStyle::Placket,
            width: 0.034,
        },
        topstitch: true,
        sleeve: SleeveSpec {
            bicep: 0.066,
            end: 0.04,
            reach: SleeveReach::Wrist(0.01),
            band: 0.06,
            slack: 0.028,
            cuff_ease: 0.065,
            cap: None,
        },
        collar: CollarSpec {
            neckline: 63.0,
            stand: 0.032,
            fall: Some(CollarFallSpec {
                width: 0.05,
                point: 0.032,
            }),
        },
        buttons: SHIRT_BUTTONS,
        cell: 0.016,
        fabric: fabric_for(GarmentKind::Shirt),
        quilting: None,
    }
}

fn female_shirt_regular() -> TopSpec {
    let base = male_shirt_regular();
    TopSpec {
        figure: UpperFigure::Female,
        ease: 0.014,
        drape: DrapeSpec {
            top: [0.177, 0.103],
            hem: [0.179, 0.112],
        },
        block: Some(ShirtBlock {
            front: 0.229,
            back: 0.225,
            hem: 0.247,
            suppression: 0.006,
            dart: 0.04,
            slope: 0.45,
            scoop: 0.027,
        }),
        hem: 0.873,
        hem_rise: 0.046,
        armhole: ArmholeSpec {
            depth: 1.282,
            shoulder: 0.188,
            width: 0.06,
        },
        sleeve: SleeveSpec {
            bicep: 0.058,
            end: 0.035,
            band: 0.055,
            ..base.sleeve
        },
        collar: CollarSpec {
            neckline: 63.0,
            stand: 0.028,
            fall: Some(CollarFallSpec {
                width: 0.046,
                point: 0.028,
            }),
        },
        ..base
    }
}

fn male_coat() -> TopSpec {
    TopSpec {
        figure: UpperFigure::Male,
        ease: 0.03,
        drape: DrapeSpec {
            top: [0.205, 0.15],
            hem: [0.235, 0.16],
        },
        block: None,
        spread: Some(SpreadSpec {
            chest: 0.06,
            hem: 0.005,
        }),
        belt: Some(BeltSpec {
            height: 1.07,
            girth: 0.82,
            width: 0.042,
            loops: &COAT_LOOPS,
        }),
        hem: 0.66,
        hem_rise: 0.0,
        armhole: ArmholeSpec {
            depth: 1.24,
            shoulder: 0.23,
            width: 0.08,
        },
        shoulder: -0.025,
        yoke: None,
        closing: ClosingSpec {
            style: ClosingStyle::Lap,
            width: 0.07,
        },
        topstitch: false,
        sleeve: SleeveSpec {
            bicep: 0.082,
            end: 0.055,
            reach: SleeveReach::Wrist(0.025),
            band: 0.0,
            cuff_ease: 0.0,
            slack: 0.02,
            cap: Some(0.04),
        },
        collar: CollarSpec {
            neckline: 61.0,
            stand: 0.03,
            fall: Some(CollarFallSpec {
                width: 0.062,
                point: 0.035,
            }),
        },
        buttons: 5,
        cell: 0.018,
        fabric: fabric_for(GarmentKind::Coat),
        quilting: None,
    }
}

fn female_coat() -> TopSpec {
    let base = male_coat();
    TopSpec {
        figure: UpperFigure::Female,
        ease: 0.028,
        drape: DrapeSpec {
            top: [0.185, 0.14],
            hem: [0.24, 0.165],
        },
        spread: Some(SpreadSpec {
            chest: 0.045,
            hem: 0.01,
        }),
        belt: Some(BeltSpec {
            height: 1.09,
            girth: 0.67,
            width: 0.038,
            loops: &COAT_LOOPS,
        }),
        armhole: ArmholeSpec {
            depth: 1.25,
            shoulder: 0.202,
            width: 0.07,
        },
        sleeve: SleeveSpec {
            bicep: 0.072,
            end: 0.05,
            ..base.sleeve
        },
        collar: CollarSpec {
            neckline: 61.0,
            stand: 0.028,
            fall: Some(CollarFallSpec {
                width: 0.058,
                point: 0.032,
            }),
        },
        ..base
    }
}

fn male_down() -> TopSpec {
    TopSpec {
        figure: UpperFigure::Male,
        ease: 0.042,
        drape: DrapeSpec {
            top: [0.215, 0.16],
            hem: [0.21, 0.155],
        },
        block: None,
        spread: Some(SpreadSpec {
            chest: 0.0,
            hem: 0.0,
        }),
        belt: None,
        hem: 0.84,
        hem_rise: 0.0,
        armhole: ArmholeSpec {
            depth: 1.23,
            shoulder: 0.235,
            width: 0.085,
        },
        shoulder: -0.012,
        yoke: Some(1.4),
        closing: ClosingSpec {
            style: ClosingStyle::Zip,
            width: 0.05,
        },
        topstitch: true,
        sleeve: SleeveSpec {
            bicep: 0.098,
            end: 0.048,
            reach: SleeveReach::Wrist(0.0),
            band: 0.0,
            cuff_ease: 0.0,
            slack: 0.02,
            cap: Some(0.03),
        },
        collar: CollarSpec {
            neckline: 63.0,
            stand: 0.04,
            fall: None,
        },
        buttons: 0,
        cell: 0.018,
        fabric: fabric_for(GarmentKind::Down),
        quilting: Some(Quilting {
            spacing: 0.1,
            puff: 0.014,
        }),
    }
}

fn female_down() -> TopSpec {
    let base = male_down();
    TopSpec {
        figure: UpperFigure::Female,
        ease: 0.04,
        drape: DrapeSpec {
            top: [0.185, 0.145],
            hem: [0.212, 0.15],
        },
        armhole: ArmholeSpec {
            depth: 1.24,
            shoulder: 0.208,
            width: 0.075,
        },
        sleeve: SleeveSpec {
            bicep: 0.087,
            end: 0.044,
            ..base.sleeve
        },
        ..base
    }
}

const LOWER_WAIST: WaistSpec = WaistSpec {
    top: 1.06,
    width: 0.034,
    ease: 0.002,
};

pub fn base_pleated_spec() -> PleatedSpec {
    PleatedSpec {
        waist: LOWER_WAIST,
        length: 0.46,
        pleats: 20,
        pitch: 0.105,
        yoke: PleatYokeSpec {
            depth: 0.16,
            flare: 0.44,
        },
        flare: 0.2,
        crease: 1.7 * FRAC_PI_2,
        cell: 0.0155,
        fabric: fabric_for(GarmentKind::Pleated),
        quilting: None,
    }
}

pub fn base_flared_spec() -> FlaredSpec {
    FlaredSpec {
        waist: LOWER_WAIST,
        length: 0.86,
        sweep: 2.4 * FRAC_PI_2,
        cell: 0.021,
        fabric: fabric_for(GarmentKind::Skirt),
        quilting: None,
    }
}

pub fn base_trousers_spec() -> TrousersSpec {
    TrousersSpec {
        waist: LOWER_WAIST,
        belt: TrousersBeltSpec {
            width: 0.026,
            loops: &TROUSER_LOOPS,
        },
        fly: -1,
        ease: 0.005,
        rise: 0.006,
        leg: LegSectionSpec {
            thigh: [0.089, 0.1],
            knee: [0.081, 0.09],
            hem: [0.067, 0.079],
        },
        hem: -0.055,
        crease: 0.8 * FRAC_PI_2,
        cell: 0.012,
        fabric: fabric_for(GarmentKind::Trousers),
        quilting: None,
    }
}

/// 1:1 `garmentSpec` from `garments.ts`: returns the base specification for `(kind, fit, upper_figure, sleeve)`.
pub fn garment_spec(
    kind: GarmentKind,
    fit: ShirtFit,
    upper_figure: UpperFigure,
    sleeve: ShirtSleeve,
) -> GarmentSpec {
    match kind {
        GarmentKind::Shirt => {
            let long = match (upper_figure, fit) {
                (UpperFigure::Male, ShirtFit::Regular) => male_shirt_regular(),
                (UpperFigure::Male, ShirtFit::Slim) => {
                    let base = male_shirt_regular();
                    TopSpec {
                        block: Some(ShirtBlock {
                            front: 0.251,
                            back: 0.26,
                            hem: 0.261,
                            suppression: 0.012,
                            dart: 0.0,
                            slope: 0.34,
                            scoop: 0.018,
                        }),
                        ease: 0.01,
                        drape: DrapeSpec {
                            top: [0.18, 0.125],
                            hem: [0.18, 0.125],
                        },
                        armhole: ArmholeSpec {
                            depth: 1.28,
                            shoulder: 0.207,
                            width: 0.065,
                        },
                        sleeve: SleeveSpec {
                            bicep: 0.058,
                            end: 0.037,
                            slack: 0.01,
                            cuff_ease: 0.04,
                            ..base.sleeve
                        },
                        ..base
                    }
                }
                (UpperFigure::Male, ShirtFit::Loose) => {
                    let base = male_shirt_regular();
                    TopSpec {
                        ease: 0.024,
                        block: Some(ShirtBlock {
                            front: 0.294,
                            back: 0.30,
                            hem: 0.31,
                            suppression: 0.0,
                            dart: 0.0,
                            slope: 0.34,
                            scoop: 0.018,
                        }),
                        drape: DrapeSpec {
                            top: [0.225, 0.145],
                            hem: [0.232, 0.165],
                        },
                        armhole: ArmholeSpec {
                            depth: 1.24,
                            shoulder: 0.232,
                            width: 0.08,
                        },
                        sleeve: SleeveSpec {
                            bicep: 0.08,
                            end: 0.045,
                            slack: 0.025,
                            cuff_ease: 0.068,
                            ..base.sleeve
                        },
                        ..base
                    }
                }
                (UpperFigure::Female, ShirtFit::Regular) => female_shirt_regular(),
                (UpperFigure::Female, ShirtFit::Slim) => {
                    let base = female_shirt_regular();
                    TopSpec {
                        block: Some(ShirtBlock {
                            front: 0.226,
                            back: 0.213,
                            hem: 0.244,
                            suppression: 0.014,
                            dart: 0.14,
                            slope: 0.45,
                            scoop: 0.027,
                        }),
                        hem: 0.88,
                        ease: 0.009,
                        drape: DrapeSpec {
                            top: [0.158, 0.096],
                            hem: [0.171, 0.108],
                        },
                        armhole: ArmholeSpec {
                            depth: 1.29,
                            shoulder: 0.182,
                            width: 0.056,
                        },
                        sleeve: SleeveSpec {
                            bicep: 0.052,
                            end: 0.035,
                            slack: 0.01,
                            cuff_ease: 0.04,
                            ..base.sleeve
                        },
                        ..base
                    }
                }
                (UpperFigure::Female, ShirtFit::Loose) => {
                    let base = female_shirt_regular();
                    TopSpec {
                        block: Some(ShirtBlock {
                            front: 0.248,
                            back: 0.251,
                            hem: 0.265,
                            suppression: 0.0,
                            dart: 0.06,
                            slope: 0.45,
                            scoop: 0.027,
                        }),
                        hem: 0.865,
                        ease: 0.022,
                        drape: DrapeSpec {
                            top: [0.188, 0.106],
                            hem: [0.19, 0.12],
                        },
                        armhole: ArmholeSpec {
                            depth: 1.25,
                            shoulder: 0.208,
                            width: 0.072,
                        },
                        sleeve: SleeveSpec {
                            bicep: 0.072,
                            end: 0.04,
                            slack: 0.025,
                            cuff_ease: 0.068,
                            ..base.sleeve
                        },
                        ..base
                    }
                }
            };
            GarmentSpec::Top(with_shirt_sleeve(long, sleeve))
        }
        GarmentKind::Coat => GarmentSpec::Top(match upper_figure {
            UpperFigure::Male => male_coat(),
            UpperFigure::Female => female_coat(),
        }),
        GarmentKind::Down => GarmentSpec::Top(match upper_figure {
            UpperFigure::Male => male_down(),
            UpperFigure::Female => female_down(),
        }),
        GarmentKind::Pleated => GarmentSpec::Pleated(base_pleated_spec()),
        GarmentKind::Skirt => GarmentSpec::Flared(base_flared_spec()),
        GarmentKind::Trousers => GarmentSpec::Trousers(base_trousers_spec()),
    }
}

/// 1:1 `resizePleats` (`garments.ts:503-508`): adjusts `flare` for skirts longer than `base.length`
/// so the expanded hem circumference remains constant and does not exhaust pleat underfolds.
pub fn resize_pleats(base: PleatedSpec, cm: f64) -> PleatedSpec {
    let length = cm / 100.0;
    let depth = base.yoke.depth;
    let flare = if length <= base.length {
        base.flare
    } else {
        let ratio = (base.flare.sin() * (base.length - depth) / (length - depth)).clamp(-1.0, 1.0);
        ratio.asin()
    };
    PleatedSpec {
        length,
        flare,
        ..base
    }
}

/// 1:1 `sizedGarment` (`garments.ts:498-500`).
pub fn sized_garment(spec: GarmentSpec, pleated_length_cm: Option<u32>) -> GarmentSpec {
    match (spec, pleated_length_cm) {
        (GarmentSpec::Pleated(p), Some(cm)) => {
            let clamped = cm.clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM) as f64;
            GarmentSpec::Pleated(resize_pleats(p, clamped))
        }
        _ => spec,
    }
}

/// 1:1 `PATTERN_ANGLES` (`pattern.ts:27`): both shoulders `sideways = 40°`, both hips `sideways = 9°` (A-pose).
pub fn pattern_angles(_figure: &Figure) -> TorsoAngles {
    let mut angles = rest_torso_angles();
    for dof in &TORSO_DOFS {
        if (dof.joint == JOINT_SHOULDER_R || dof.joint == JOINT_SHOULDER_L) && dof.key == "sideways"
        {
            angles[dof.index] = 40.0_f32.to_radians();
        } else if (dof.joint == JOINT_HIP_R || dof.joint == JOINT_HIP_L) && dof.key == "sideways" {
            angles[dof.index] = 9.0_f32.to_radians();
        }
    }
    angles
}

/// 1:1 `patternFrames` (`pattern.ts:28`): evaluates FK at `PATTERN_ANGLES`, settling grounded lower body onto `y = 0`.
pub fn pattern_frames(figure: &Figure) -> TorsoFrames {
    let angles = pattern_angles(figure);
    torso_forward_kinematics(figure, &angles, SupportMode::Stool)
}

/// 1:1 `standingAngles` (`presets.ts:172-174`).
pub fn standing_angles(figure: &Figure) -> TorsoAngles {
    let preset = if figure.grounded { "upright" } else { "stand" };
    torso_angles_by_preset(preset).unwrap_or_else(rest_torso_angles)
}

// ============================================================================
// Shared 1:1 numeric helpers (`bisect.ts`, `draft.ts:ramp`, Three.js `MathUtils.smoothstep`)
// ============================================================================

/// Linear ramp clamped to `[0.0, 1.0]` (`draft.ts:469`).
#[inline]
pub fn ramp(t: f64, from: f64, to: f64) -> f64 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

/// Three.js `MathUtils.smoothstep(x, min, max)` (note `x` is the first parameter!).
#[inline]
pub fn three_smoothstep(x: f64, min: f64, max: f64) -> f64 {
    if x <= min {
        return 0.0;
    }
    if x >= max {
        return 1.0;
    }
    let t = (x - min) / (max - min);
    t * t * (3.0 - 2.0 * t)
}

/// Unit `[0, 1]` Hermite smoothstep (`charts.ts:222`).
#[inline]
pub fn unit_smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 40-iteration root bisection (`math/bisect.ts`).
pub fn bisect(f: impl Fn(f64) -> f64, lo: f64, hi: f64) -> f64 {
    let flo = f(lo);
    if flo == 0.0 {
        return lo;
    }
    let fhi = f(hi);
    if fhi == 0.0 {
        return hi;
    }
    let (mut a, mut b, mut fa) = if flo * fhi < 0.0 {
        (lo, hi, flo)
    } else {
        // Guard against tiny endpoint rounding by scanning 32 subdivisions for a sign change.
        let steps = 32;
        let mut found = None;
        let mut prev_t = lo;
        let mut prev_v = flo;
        let mut best_t = if flo.abs() <= fhi.abs() { lo } else { hi };
        let mut best_abs = flo.abs().min(fhi.abs());
        for k in 1..=steps {
            let t = lo + (hi - lo) * (k as f64 / steps as f64);
            let v = f(t);
            if v.abs() < best_abs {
                best_abs = v.abs();
                best_t = t;
            }
            if v == 0.0 {
                return t;
            }
            if prev_v * v < 0.0 {
                found = Some((prev_t, t, prev_v));
                break;
            }
            prev_t = t;
            prev_v = v;
        }
        match found {
            Some(bracket) => bracket,
            None => return best_t,
        }
    };
    for _ in 0..40 {
        let m = 0.5 * (a + b);
        let fm = f(m);
        if fm == 0.0 {
            return m;
        }
        if fm * fa > 0.0 {
            a = m;
            fa = fm;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}
