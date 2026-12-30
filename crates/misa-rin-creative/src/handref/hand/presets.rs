use glam::{Mat3, Mat4, Quat, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::handref::types::{
    HAND_JOINT_COUNT, HandRefCamera, HandSide, HandStyle, HandsMode, MeshMaterialKind,
    RenderMesh,
};
use super::asset::{HandAsset, INFLUENCES};
use super::rig::{
    CENTER_JOINTS, CENTER_RATIO, DEG_TO_RAD, Finger, HandAngles, LANDMARK_JOINTS,
    PALM_LANDMARK_INDEX, PALM_LANDMARK_MIDDLE, PALM_LANDMARK_WRIST, THENAR_JOINT_INDEX, Thenar,
    WRIST, angle_offset, forward_kinematics, pose_from_angles, rest_angles,
};
use super::styles::HandBodies;

// ───────────────────────────── Parametric Poses & 16 Presets ─────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct FingerParams {
    pub base: f32,
    pub curl: f32,
    pub spread: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct ThumbParams {
    pub across: f32,
    pub lift: f32,
    pub curl: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PoseParams {
    pub thumb: ThumbParams,
    pub index: FingerParams,
    pub middle: FingerParams,
    pub ring: FingerParams,
    pub pinky: FingerParams,
}

const DIP_COUPLING: f32 = 0.7;
const THUMB_MCP_SHARE: f32 = 0.55;

/// Convert high-level parametric finger controls (degrees) into the 23-DOF angle array (radians).
pub fn angles_from_params(params: &PoseParams) -> HandAngles {
    let mut angles = rest_angles();
    let mut set = |joint: usize, k: usize, degrees: f32| {
        if let Some(off) = angle_offset(joint) {
            angles[off + k] = degrees * DEG_TO_RAD;
        }
    };

    let long_specs: [(Finger, FingerParams, f32, f32); 4] = [
        (Finger::Index, params.index, 0.0, 1.0),
        (Finger::Middle, params.middle, 0.0, 0.25),
        (Finger::Ring, params.ring, 0.08, -1.0),
        (Finger::Pinky, params.pinky, 0.16, -1.0),
    ];
    for (finger, p, cup, spread_sign) in long_specs {
        let chain = finger.chain();
        if cup > 0.0 {
            set(chain[0], 0, p.base * cup);
        }
        set(chain[1], 0, p.base);
        set(chain[1], 1, p.spread * spread_sign);
        set(chain[2], 0, p.curl);
        set(chain[3], 0, p.curl * DIP_COUPLING);
    }

    let t = params.thumb;
    let tc = Finger::Thumb.chain();
    set(tc[0], 0, t.lift);
    set(tc[0], 1, t.across);
    set(tc[1], 0, t.curl * THUMB_MCP_SHARE);
    set(tc[2], 0, t.curl);
    angles
}

#[derive(Debug, Clone, Copy)]
pub struct HandPreset {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub params: PoseParams,
}

const fn fp(base: f32, curl: f32, spread: f32) -> FingerParams {
    FingerParams { base, curl, spread }
}

const fn tp(across: f32, lift: f32, curl: f32) -> ThumbParams {
    ThumbParams { across, lift, curl }
}

const FIST_THUMB: ThumbParams = tp(5.0, 10.0, 84.5);
const VICTORY_THUMB: ThumbParams = tp(35.5, 3.5, 90.0);
const MIDDLE_RING_THUMB: ThumbParams = tp(23.0, 2.0, 89.0);
const FIST_INDEX: FingerParams = fp(86.0, 100.0, 0.0);
const FIST_MIDDLE: FingerParams = fp(90.0, 100.0, 0.0);
const FIST_RING: FingerParams = fp(92.0, 100.0, 0.0);
const FIST_PINKY: FingerParams = fp(94.0, 100.0, 0.0);

/// All 16 standard HandRef pose presets with localized Chinese & English names.
pub const HAND_PRESETS: [HandPreset; 16] = [
    HandPreset {
        id: "relaxed",
        name_zh: "放松",
        name_en: "Relaxed",
        params: PoseParams {
            thumb: tp(4.0, 6.0, 14.0),
            index: fp(10.0, 16.0, 3.0),
            middle: fp(14.0, 22.0, 1.0),
            ring: fp(18.0, 28.0, 2.0),
            pinky: fp(22.0, 34.0, 5.0),
        },
    },
    HandPreset {
        id: "open",
        name_zh: "张开",
        name_en: "Open",
        params: PoseParams {
            thumb: tp(-22.0, -6.0, -6.0),
            index: fp(-6.0, 0.0, 14.0),
            middle: fp(-6.0, 0.0, 14.0),
            ring: fp(-6.0, 0.0, 14.0),
            pinky: fp(-6.0, 0.0, 14.0),
        },
    },
    HandPreset {
        id: "flat",
        name_zh: "并拢",
        name_en: "Flat",
        params: PoseParams {
            thumb: tp(6.0, -8.0, 0.0),
            index: fp(0.0, 0.0, -3.0),
            middle: fp(0.0, 0.0, -3.0),
            ring: fp(0.0, 0.0, -3.0),
            pinky: fp(0.0, 0.0, -3.0),
        },
    },
    HandPreset {
        id: "fist",
        name_zh: "握拳",
        name_en: "Fist",
        params: PoseParams {
            thumb: FIST_THUMB,
            index: FIST_INDEX,
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "point",
        name_zh: "指向",
        name_en: "Point",
        params: PoseParams {
            thumb: MIDDLE_RING_THUMB,
            index: fp(0.0, 0.0, 2.0),
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "victory",
        name_zh: "剪刀手",
        name_en: "Victory",
        params: PoseParams {
            thumb: VICTORY_THUMB,
            index: fp(0.0, 0.0, 10.0),
            middle: fp(0.0, 0.0, 8.0),
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "ok",
        name_zh: "OK",
        name_en: "OK",
        params: PoseParams {
            thumb: tp(35.0, 12.0, -4.0),
            index: fp(42.0, 55.0, 0.0),
            middle: fp(10.0, 12.0, 6.0),
            ring: fp(14.0, 16.0, 8.0),
            pinky: fp(18.0, 20.0, 12.0),
        },
    },
    HandPreset {
        id: "thumbs-up",
        name_zh: "点赞",
        name_en: "Like",
        params: PoseParams {
            thumb: tp(-12.0, 4.0, -10.0),
            index: FIST_INDEX,
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "rock",
        name_zh: "摇滚",
        name_en: "Rock",
        params: PoseParams {
            thumb: MIDDLE_RING_THUMB,
            index: fp(0.0, 0.0, 6.0),
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: fp(0.0, 0.0, 10.0),
        },
    },
    HandPreset {
        id: "gun",
        name_zh: "手枪",
        name_en: "Gun",
        params: PoseParams {
            thumb: tp(-16.0, 0.0, 0.0),
            index: fp(0.0, 0.0, 0.0),
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: FIST_PINKY,
        },
    },
    HandPreset {
        id: "call",
        name_zh: "六",
        name_en: "Call me",
        params: PoseParams {
            thumb: tp(-20.0, 0.0, -4.0),
            index: FIST_INDEX,
            middle: FIST_MIDDLE,
            ring: FIST_RING,
            pinky: fp(0.0, 0.0, 16.0),
        },
    },
    HandPreset {
        id: "pinch",
        name_zh: "捏取",
        name_en: "Pinch",
        params: PoseParams {
            thumb: tp(35.0, 12.0, -4.0),
            index: fp(42.0, 55.0, 0.0),
            middle: fp(48.0, 56.0, 2.0),
            ring: fp(58.0, 66.0, 4.0),
            pinky: fp(66.0, 76.0, 6.0),
        },
    },
    HandPreset {
        id: "claw",
        name_zh: "爪",
        name_en: "Claw",
        params: PoseParams {
            thumb: tp(8.0, 22.0, 40.0),
            index: fp(4.0, 84.0, 10.0),
            middle: fp(4.0, 84.0, 10.0),
            ring: fp(4.0, 84.0, 10.0),
            pinky: fp(4.0, 84.0, 10.0),
        },
    },
    HandPreset {
        id: "grip",
        name_zh: "握杯",
        name_en: "Cup grip",
        params: PoseParams {
            thumb: tp(10.0, 46.0, 12.0),
            index: fp(46.0, 56.0, 0.0),
            middle: fp(46.0, 56.0, 0.0),
            ring: fp(46.0, 56.0, 0.0),
            pinky: fp(46.0, 56.0, 0.0),
        },
    },
    HandPreset {
        id: "pen",
        name_zh: "握笔",
        name_en: "Pen grip",
        params: PoseParams {
            thumb: tp(16.0, 40.0, 24.0),
            index: fp(36.0, 30.0, 0.0),
            middle: fp(46.0, 56.0, 0.0),
            ring: fp(62.0, 82.0, 0.0),
            pinky: fp(72.0, 92.0, 0.0),
        },
    },
    HandPreset {
        id: "knife",
        name_zh: "手刀",
        name_en: "Blade",
        params: PoseParams {
            thumb: tp(26.0, 2.0, 12.0),
            index: fp(0.0, 0.0, -3.0),
            middle: fp(0.0, 0.0, -3.0),
            ring: fp(0.0, 0.0, -3.0),
            pinky: fp(0.0, 0.0, -3.0),
        },
    },
];

pub fn hand_preset_by_id(id: &str) -> Option<&'static HandPreset> {
    HAND_PRESETS.iter().find(|p| p.id == id)
}

pub fn preset_angles(id: &str) -> Option<HandAngles> {
    hand_preset_by_id(id).map(|p| angles_from_params(&p.params))
}

// ───────────────────────────── Placement, Skinning & Anatomical Frame ─────────────────────────────

/// Canonical display orientation: fingers pointing +Y, dorsal side facing +Z.
pub fn canonical_orientation() -> Quat {
    Quat::from_mat3(&Mat3::from_cols(Vec3::Z, Vec3::NEG_Y, Vec3::X)).normalize()
}

/// Right-hand-semantic placement in placement space (left hand mirrors X at root).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandWorldPlacement {
    pub position: Vec3,
    pub rotation: Quat,
}

impl HandWorldPlacement {
    /// Centered single-hand preset placement.
    pub fn single_default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: canonical_orientation(),
        }
    }

    /// Side-by-side pair placement (right at `+0.07m`, yaw `-12°`; left mirrors via root X).
    pub fn pair_default() -> Self {
        Self {
            position: Vec3::new(0.07, 0.0, 0.0),
            rotation: (Quat::from_rotation_y(-12.0 * DEG_TO_RAD) * canonical_orientation())
                .normalize(),
        }
    }
}

/// Anatomical coordinate frame of a posed hand in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandFrame {
    /// Wrist -> middle MCP unit vector (finger direction).
    pub fingers: Vec3,
    /// Dorsal (back of hand) unit normal.
    pub dorsal: Vec3,
    /// Toward thumb (radial) unit vector.
    pub radial: Vec3,
}

/// Complete scene configuration for building hand render meshes.
#[derive(Debug, Clone)]
pub struct HandSceneConfig {
    pub mode: HandsMode,
    pub single_side: HandSide,
    pub style: HandStyle,
    /// Realistic boniness morph weight in `[0.0, 1.0]`.
    pub boniness: f32,
    pub right_angles: HandAngles,
    pub left_angles: HandAngles,
    /// Optional external world placement for the right hand (e.g. from M2 photo pose fitting).
    pub right_placement: Option<HandWorldPlacement>,
    /// Optional external world placement for the left hand (right-hand semantics before root X mirror).
    pub left_placement: Option<HandWorldPlacement>,
    /// Base skin color in sRGB 0..=1 (stored on `RenderMesh.base_color`; `Skin` mode may override).
    pub skin_tone: [f32; 3],
}

impl Default for HandSceneConfig {
    fn default() -> Self {
        let relaxed = preset_angles("relaxed").unwrap_or_else(rest_angles);
        Self {
            mode: HandsMode::Single,
            single_side: HandSide::Right,
            style: HandStyle::Realistic,
            boniness: 0.3,
            right_angles: relaxed,
            left_angles: relaxed,
            right_placement: None,
            left_placement: None,
            skin_tone: [
                0xf1 as f32 / 255.0,
                0xc7 as f32 / 255.0,
                0xa8 as f32 / 255.0,
            ],
        }
    }
}

/// Result of posing and skinning one or two hands into `RenderMesh`es.
#[derive(Debug, Clone)]
pub struct HandSceneOutput {
    pub meshes: Vec<RenderMesh>,
    pub primary_frame: HandFrame,
    pub framing_radius: f32,
    pub joint_world_positions: Vec<(HandSide, [Vec3; HAND_JOINT_COUNT])>,
}

pub(super) const HAND_RADIUS: f32 = 0.125;

/// Skin a single hand asset into a world-space `RenderMesh`, returning the mesh, world joint
/// positions, and anatomical `HandFrame`.
pub fn build_single_hand_mesh(
    asset: &HandAsset,
    side: HandSide,
    angles: &HandAngles,
    boniness: f32,
    placement: HandWorldPlacement,
    skin_tone: [f32; 3],
) -> (RenderMesh, [Vec3; HAND_JOINT_COUNT], HandFrame) {
    let rig = &asset.rig;
    let pose = pose_from_angles(rig, angles);
    let (world_q, world_p) = forward_kinematics(rig, &pose);
    let (thenar_p, thenar_q) = Thenar::follow(rig, world_q[WRIST], &world_p);
    let inverses = Thenar::bind_inverses(rig);

    let mut bone_mats = [Mat4::IDENTITY; HAND_JOINT_COUNT + 1];
    for j in 0..HAND_JOINT_COUNT {
        bone_mats[j] = Mat4::from_rotation_translation(world_q[j], world_p[j]) * inverses[j];
    }
    bone_mats[THENAR_JOINT_INDEX] =
        Mat4::from_rotation_translation(thenar_q, thenar_p) * inverses[THENAR_JOINT_INDEX];

    let center = world_p[CENTER_JOINTS[0]].lerp(world_p[CENTER_JOINTS[1]], CENTER_RATIO);
    let mirror = side == HandSide::Left;
    let mirror_scale = Vec3::new(if mirror { -1.0 } else { 1.0 }, 1.0, 1.0);
    let arm_to_world = Mat4::from_scale(mirror_scale)
        * Mat4::from_rotation_translation(placement.rotation, placement.position)
        * Mat4::from_translation(-center);
    let rot_to_world = Mat3::from_quat(placement.rotation);

    let mut joint_world = [Vec3::ZERO; HAND_JOINT_COUNT];
    for j in 0..HAND_JOINT_COUNT {
        joint_world[j] = arm_to_world.transform_point3(world_p[j]);
    }

    let wrist = joint_world[LANDMARK_JOINTS[PALM_LANDMARK_WRIST]];
    let middle = joint_world[LANDMARK_JOINTS[PALM_LANDMARK_MIDDLE]];
    let index = joint_world[LANDMARK_JOINTS[PALM_LANDMARK_INDEX]];
    let fingers = (middle - wrist).normalize_or_zero();
    let mut radial = index - middle;
    radial = (radial - fingers * radial.dot(fingers)).normalize_or_zero();
    let mut dorsal = fingers.cross(radial).normalize_or_zero();
    if mirror {
        dorsal = -dorsal;
    }
    let frame = HandFrame {
        fingers,
        dorsal,
        radial,
    };

    let mesh = &asset.mesh;
    let b_weight = boniness.clamp(0.0, 1.0);
    let morph_pos = if b_weight > 0.0 {
        mesh.morph_positions.as_deref()
    } else {
        None
    };
    let morph_norm = if b_weight > 0.0 {
        mesh.morph_normals.as_deref()
    } else {
        None
    };

    let vert_count = mesh.positions.len();
    let skin_vertex = |v: usize| -> ([f32; 3], [f32; 3]) {
        let p0 = match morph_pos {
            Some(mp) => mesh.positions[v].lerp(mp[v], b_weight),
            None => mesh.positions[v],
        };
        let n0 = match morph_norm {
            Some(mn) => mesh.normals[v].lerp(mn[v], b_weight).normalize_or_zero(),
            None => mesh.normals[v],
        };
        let js = mesh.skin_joints[v];
        let ws = mesh.skin_weights[v];
        let mut p_arm = Vec3::ZERO;
        let mut n_arm = Vec3::ZERO;
        for k in 0..INFLUENCES {
            let w = ws[k];
            if w <= 0.0 {
                continue;
            }
            let m = bone_mats[js[k] as usize];
            p_arm += m.transform_point3(p0) * w;
            n_arm += m.transform_vector3(n0) * w;
        }
        let pw = arm_to_world.transform_point3(p_arm);
        let mut nw = (rot_to_world * n_arm).normalize_or_zero();
        if mirror {
            nw.x = -nw.x;
        }
        ([pw.x, pw.y, pw.z], [nw.x, nw.y, nw.z])
    };

    let mut positions = vec![[0.0f32; 3]; vert_count];
    let mut normals = vec![[0.0f32; 3]; vert_count];
    #[cfg(not(target_family = "wasm"))]
    {
        positions
            .par_iter_mut()
            .zip(normals.par_iter_mut())
            .enumerate()
            .for_each(|(v, (pos_out, norm_out))| {
                let (p, n) = skin_vertex(v);
                *pos_out = p;
                *norm_out = n;
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for v in 0..vert_count {
            let (p, n) = skin_vertex(v);
            positions[v] = p;
            normals[v] = n;
        }
    }

    // Flip triangle winding for mirrored left hand so front faces remain CCW in world space.
    let indices = if mirror {
        let mut flipped = Vec::with_capacity(mesh.indices.len());
        for tri in mesh.indices.chunks_exact(3) {
            flipped.push(tri[0]);
            flipped.push(tri[2]);
            flipped.push(tri[1]);
        }
        flipped
    } else {
        mesh.indices.clone()
    };

    let render_mesh = RenderMesh {
        positions,
        normals,
        colors: mesh.colors.clone(),
        indices,
        part_id: 0,
        material: MeshMaterialKind::Skin,
        base_color: if mesh.colors.is_some() {
            [1.0, 1.0, 1.0]
        } else {
            skin_tone
        },
        double_sided: false,
        front_face_shadow_only: false,
        ..Default::default()
    };

    (render_mesh, joint_world, frame)
}

/// Build single or paired hand render meshes, anatomical primary frame, and framing radius.
pub fn build_hand_meshes(bodies: &mut HandBodies, config: &HandSceneConfig) -> HandSceneOutput {
    let asset = bodies.get(config.style).clone();
    let sides: Vec<HandSide> = match config.mode {
        HandsMode::Single => vec![config.single_side],
        HandsMode::Both => vec![HandSide::Right, HandSide::Left],
    };
    let default_placement = match config.mode {
        HandsMode::Single => HandWorldPlacement::single_default(),
        HandsMode::Both => HandWorldPlacement::pair_default(),
    };

    let mut meshes = Vec::with_capacity(sides.len());
    let mut joint_world_positions = Vec::with_capacity(sides.len());
    let mut primary_frame = HandFrame {
        fingers: Vec3::Y,
        dorsal: Vec3::Z,
        radial: Vec3::NEG_X,
    };
    let mut max_spread = 0.0f32;

    for (idx, side) in sides.into_iter().enumerate() {
        let (angles, custom_placement) = match side {
            HandSide::Right => (&config.right_angles, config.right_placement),
            HandSide::Left => (&config.left_angles, config.left_placement),
        };
        let placement = custom_placement.unwrap_or(default_placement);
        max_spread = max_spread.max(placement.position.length());
        let (mesh, joints, frame) = build_single_hand_mesh(
            &asset,
            side,
            angles,
            config.boniness,
            placement,
            config.skin_tone,
        );
        if idx == 0 {
            primary_frame = frame;
        }
        meshes.push(mesh);
        joint_world_positions.push((side, joints));
    }

    HandSceneOutput {
        meshes,
        primary_frame,
        framing_radius: HAND_RADIUS + max_spread,
        joint_world_positions,
    }
}

// ───────────────────────────── Hand Camera View Presets ─────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct HandViewPreset {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
}

/// All 6 HandRef hand camera presets (`front`, `back-34`, `back`, `palm`, `thumb`, `pinky`).
pub const HAND_VIEW_PRESETS: [HandViewPreset; 6] = [
    HandViewPreset {
        id: "front",
        name_zh: "正面",
        name_en: "Front",
    },
    HandViewPreset {
        id: "back-34",
        name_zh: "背侧 3/4",
        name_en: "Back 3/4",
    },
    HandViewPreset {
        id: "back",
        name_zh: "手背",
        name_en: "Back",
    },
    HandViewPreset {
        id: "palm",
        name_zh: "掌心",
        name_en: "Palm",
    },
    HandViewPreset {
        id: "thumb",
        name_zh: "拇指侧",
        name_en: "Thumb",
    },
    HandViewPreset {
        id: "pinky",
        name_zh: "小指侧",
        name_en: "Pinky",
    },
];

const CAMERA_MARGIN: f32 = 1.15;

/// Compute a `HandRefCamera` for one of the 6 hand view presets (`front`, `back-34`, `back`,
/// `palm`, `thumb`, `pinky`). `webcam_dir` defaults to `+Z` when `None`.
pub fn hand_camera_preset(
    preset_id: &str,
    frame: &HandFrame,
    framing_radius: f32,
    fov_deg: f32,
    webcam_dir: Option<Vec3>,
) -> Option<HandRefCamera> {
    let (direction, up) = match preset_id {
        "front" => (webcam_dir.unwrap_or(Vec3::Z).normalize_or_zero(), Vec3::Y),
        "back-34" => anatomical_view(frame, 0.8, 0.55, 0.25),
        "back" => anatomical_view(frame, 1.0, 0.0, 0.0),
        "palm" => anatomical_view(frame, -1.0, 0.0, 0.0),
        "thumb" => anatomical_view(frame, 0.0, 1.0, 0.0),
        "pinky" => anatomical_view(frame, 0.0, -1.0, 0.0),
        _ => return None,
    };

    let half_fov = (fov_deg.clamp(8.0, 100.0) * 0.5) * DEG_TO_RAD;
    let distance = (framing_radius * CAMERA_MARGIN) / half_fov.sin().max(1e-4);
    let eye = direction * distance;
    Some(HandRefCamera {
        eye: [eye.x, eye.y, eye.z],
        target: [0.0, 0.0, 0.0],
        up: [up.x, up.y, up.z],
        fov_deg,
    })
}

fn anatomical_view(frame: &HandFrame, d: f32, r: f32, f: f32) -> (Vec3, Vec3) {
    let direction = (frame.dorsal * d + frame.radial * r + frame.fingers * f).normalize_or_zero();
    let along_fingers = direction.dot(frame.fingers).abs() > 0.9;
    let up = if along_fingers {
        frame.dorsal
    } else {
        frame.fingers
    };
    (direction, up.normalize_or_zero())
}
