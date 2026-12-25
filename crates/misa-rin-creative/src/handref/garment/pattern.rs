//! HandRef M3 6 款服装打版、约束图着色拓扑、面料调参、风力场、射线拽布与 `RenderMesh` 导出。
//!
//! 覆盖全部 6 款服装：
//! - 上装：`Shirt`（`Slim/Regular/Loose` × `Long/Short` × 7 颗可单独解开纽扣 + 翻领/门襟）、
//!   `Coat`（系带大衣 + 5 扣 + 腰带 + 翻领）、`Down`（羽绒服 + 立领 + 绗缝鼓起显示网格）；
//! - 下装：`Pleated`（20 个单向顺倒褶百褶裙 + `pleated_length_cm ∈ [30, 85]`）、
//!   `Skirt`（长圆裙）、`Trousers`（4 片西裤 + 前后烫死裤线 + 腰头皮带）。

use crate::handref::garment::archive::{FabricTuning, WindConfig, fnv1a_64_pattern_hash};
use crate::handref::garment::torso::{
    BodyHalf, BodyShape, Figure, JOINT_ELBOW_L, JOINT_ELBOW_R, JOINT_HIP_L, JOINT_HIP_R,
    JOINT_KNEE_L, JOINT_KNEE_R, JOINT_NECK, JOINT_PELVIS, JOINT_SHOULDER_L, JOINT_SHOULDER_R,
    JOINT_WRIST_L, JOINT_WRIST_R, SupportMode, TORSO_SCALE, TorsoFrames, ViewportProjector,
    compute_vertex_normals, figure_for, rest_torso_angles, torso_forward_kinematics,
};
use crate::handref::types::{
    GarmentKind, HandRefCamera, MeshMaterialKind, RenderMesh, ShirtFit, ShirtSleeve,
    TORSO_JOINT_COUNT, UpperFigure,
};
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

pub const SHIRT_BUTTON_COUNT: usize = 7;
pub const COAT_BUTTON_COUNT: usize = 5;
pub const PLEATED_LENGTH_MIN_CM: u32 = 30;
pub const PLEATED_LENGTH_MAX_CM: u32 = 85;
pub const PLEATED_LENGTH_DEFAULT_CM: u32 = 46;

/// 面料基础物理参数（对应 HandRef `garments.ts` 的 `FABRICS`）。
#[derive(Debug, Clone, Copy)]
pub struct FabricParams {
    pub density: f32,
    pub stretch_compliance: f32,
    pub compression_compliance: f32,
    pub rigidity: f32,
    pub sharpness: f32,
    pub thickness: f32,
    pub friction: f32,
    pub damping: f32,
    pub base_color: [f32; 3],
}

impl FabricParams {
    pub fn for_kind(kind: GarmentKind) -> Self {
        match kind {
            GarmentKind::Shirt => Self {
                density: 0.13,
                stretch_compliance: 1.0e-6,
                compression_compliance: 0.35,
                rigidity: 7.5e-6,
                sharpness: 0.55,
                thickness: 0.0035,
                friction: 0.50,
                damping: 3.0,
                base_color: [0.93, 0.94, 0.96],
            },
            GarmentKind::Coat => Self {
                density: 0.60,
                stretch_compliance: 1.0e-7,
                compression_compliance: 0.40,
                rigidity: 1.2e-5,
                sharpness: 0.20,
                thickness: 0.008,
                friction: 0.60,
                damping: 3.0,
                base_color: [0.46, 0.40, 0.34],
            },
            GarmentKind::Down => Self {
                density: 0.35,
                stretch_compliance: 1.0e-7,
                compression_compliance: 0.25,
                rigidity: 1.5e-4,
                sharpness: 0.20,
                thickness: 0.016,
                friction: 0.60,
                damping: 4.0,
                base_color: [0.24, 0.28, 0.36],
            },
            GarmentKind::Pleated => Self {
                density: 0.22,
                stretch_compliance: 1.0e-7,
                compression_compliance: 0.35,
                rigidity: 2.4e-5,
                sharpness: 0.50,
                thickness: 0.0020,
                friction: 0.30,
                damping: 2.0,
                base_color: [0.23, 0.29, 0.42],
            },
            GarmentKind::Skirt => Self {
                density: 0.20,
                stretch_compliance: 1.0e-7,
                compression_compliance: 0.40,
                rigidity: 8.0e-6,
                sharpness: 0.15,
                thickness: 0.003,
                friction: 0.35,
                damping: 2.0,
                base_color: [0.76, 0.68, 0.62],
            },
            GarmentKind::Trousers => Self {
                density: 0.28,
                stretch_compliance: 1.0e-7,
                compression_compliance: 0.45,
                rigidity: 1.0e-5,
                sharpness: 0.45,
                thickness: 0.0025,
                friction: 0.25,
                damping: 3.0,
                base_color: [0.28, 0.30, 0.34],
            },
        }
    }

    pub fn tuned(kind: GarmentKind, tuning: FabricTuning) -> Self {
        let mut f = Self::for_kind(kind);
        f.rigidity *= tuning.stiffness.clamp(0.25, 4.0);
        f.sharpness = tuning.sharpness.clamp(0.0, 1.0);
        f
    }
}

/// 服装生成选项。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GarmentBuildConfig {
    pub kind: GarmentKind,
    pub upper_figure: UpperFigure,
    pub shirt_fit: ShirtFit,
    pub shirt_sleeve: ShirtSleeve,
    /// 衬衫 7 颗扣解开位掩码（bit 0 = 最上扣，1 = 解开）。
    pub unbuttoned: u8,
    /// 百褶裙长度（厘米，30..=85）。
    pub pleated_length_cm: u32,
    pub tuning: FabricTuning,
}

impl Default for GarmentBuildConfig {
    fn default() -> Self {
        Self {
            kind: GarmentKind::Shirt,
            upper_figure: UpperFigure::Male,
            shirt_fit: ShirtFit::Regular,
            shirt_sleeve: ShirtSleeve::Long,
            unbuttoned: 0,
            pleated_length_cm: PLEATED_LENGTH_DEFAULT_CM,
            tuning: FabricTuning {
                stiffness: 1.0,
                sharpness: FabricParams::for_kind(GarmentKind::Shirt).sharpness,
            },
        }
    }
}

/// 图着色约束独立分组。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstraintGroup {
    pub start: usize,
    pub count: usize,
}

/// 拉伸/抗压边约束。
#[derive(Debug, Clone, Copy)]
pub struct EdgeConstraint {
    pub v0: u32,
    pub v1: u32,
    pub rest_len: f32,
    pub inv_mass0: f32,
    pub inv_mass1: f32,
    pub stiffness: f32,
}

/// 离散薄壳弯曲铰链约束。
#[derive(Debug, Clone, Copy)]
pub struct HingeConstraint {
    pub e0: u32,
    pub e1: u32,
    pub w0: u32,
    pub w1: u32,
    pub compliance_ratio: f32,
    pub yield_mult: f32,
    pub rest_angle: f32,
}

/// 纽扣扣合约束（对应 `button.wgsl` 的 `Closure`）。
#[derive(Debug, Clone, Copy)]
pub struct ButtonClosure {
    pub button_v: u32,
    pub eye_v: u32,
    pub left_v: u32,
    pub right_v: u32,
    pub down_v: u32,
    pub up_v: u32,
    pub slot_half: f32,
    pub slot_radius: f32,
    pub button_index: usize,
}

/// 皮带显示环定义（跟随一圈布料顶点）。
#[derive(Debug, Clone)]
pub struct BeltRing {
    pub ring_vertices: Vec<usize>,
    pub width: f32,
    pub thickness: f32,
    pub color: [f32; 3],
}

/// 完整服装网格与物理拓扑。
#[derive(Debug, Clone)]
pub struct ClothPattern {
    pub config: GarmentBuildConfig,
    pub half: BodyHalf,
    pub fabric: FabricParams,
    pub bind_frames: TorsoFrames,
    /// 版型姿态初始顶点位置（人体空间，米）。
    pub rest_positions: Vec<[f32; 3]>,
    /// 版型姿态初始外法线（用于后挡方向）。
    pub rest_normals: Vec<[f32; 3]>,
    /// 展平裁片 2D 坐标（米）。
    pub uv: Vec<[f32; 2]>,
    /// 三角形索引。
    pub indices: Vec<u32>,
    /// 顶点质量倒数（固定点为 0.0）。
    pub inv_mass: Vec<f32>,
    pub pinned: Vec<bool>,
    /// 蒙皮关节与权重（用于每帧锚点、后挡与人台携带位移）。
    pub skin_joints: Vec<[u16; 4]>,
    pub skin_weights: Vec<[f32; 4]>,
    /// 长程约束半径、后挡最大内移、袖口滑动方向。
    pub leash: Vec<f32>,
    pub backstop: Vec<f32>,
    pub cuff_slide: Vec<[f32; 3]>,
    /// 翻领/立领顶点起始下标。
    pub collar_start: usize,
    /// 边约束与独立色组。
    pub edges: Vec<EdgeConstraint>,
    pub edge_groups: Vec<ConstraintGroup>,
    /// 弯曲铰链约束与独立色组。
    pub hinges: Vec<HingeConstraint>,
    pub hinge_groups: Vec<ConstraintGroup>,
    /// 全部纽扣定义（供解扣掩码动态过滤）。
    pub all_closures: Vec<ButtonClosure>,
    /// 纽扣装饰锚点顶点下标。
    pub button_vertices: Vec<usize>,
    /// 腰带显示结构（大衣 / 西裤）。
    pub belt: Option<BeltRing>,
    /// 羽绒服绗缝参数 `(spacing_m, puff_m)`。
    pub quilting: Option<(f32, f32)>,
    /// 自碰撞推荐间距。
    pub self_distance: f32,
    /// 拓扑 FNV-1a 哈希。
    pub pattern_hash: u64,
}

impl ClothPattern {
    /// 返回当前未解开的纽扣约束列表。
    pub fn active_closures(&self, unbuttoned_mask: u8) -> Vec<ButtonClosure> {
        self.all_closures
            .iter()
            .copied()
            .filter(|c| ((unbuttoned_mask >> c.button_index) & 1) == 0)
            .collect()
    }
}

/// 服装版型构建入口：根据 `GarmentBuildConfig` 生成全部 6 款服装。
pub fn build_garment_pattern(config: GarmentBuildConfig) -> ClothPattern {
    let half = if config.kind.is_upper() {
        BodyHalf::Upper
    } else {
        BodyHalf::Lower
    };
    let figure = figure_for(half, config.upper_figure);
    let fabric = FabricParams::tuned(config.kind, config.tuning);

    // 上装打版姿态：双臂略微外展 25° 便于平滑裁袖；下装直立站姿
    let mut bind_angles = rest_torso_angles();
    if half == BodyHalf::Upper {
        // shoulder-right sideways (index 6), shoulder-left sideways (index 11)
        bind_angles[6] = 24.0_f32.to_radians();
        bind_angles[11] = 24.0_f32.to_radians();
    }
    let bind_frames = torso_forward_kinematics(figure, &bind_angles, SupportMode::Disabled);
    let mut body = BodyShape::new(figure, 0.0);
    body.set_pose(&bind_frames);

    let draft = match config.kind {
        GarmentKind::Shirt => {
            draft_upper_garment(figure, &bind_frames, &body, config, UpperKind::Shirt)
        }
        GarmentKind::Coat => {
            draft_upper_garment(figure, &bind_frames, &body, config, UpperKind::Coat)
        }
        GarmentKind::Down => {
            draft_upper_garment(figure, &bind_frames, &body, config, UpperKind::Down)
        }
        GarmentKind::Pleated => draft_pleated_skirt(figure, &bind_frames, &body, config),
        GarmentKind::Skirt => draft_flared_skirt(figure, &bind_frames, &body, config),
        GarmentKind::Trousers => draft_trousers(figure, &bind_frames, &body, config),
    };

    finalize_pattern(config, half, fabric, figure, bind_frames, &body, draft)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UpperKind {
    Shirt,
    Coat,
    Down,
}

struct RawGarmentDraft {
    positions: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
    pinned: Vec<bool>,
    leash: Vec<f32>,
    backstop: Vec<f32>,
    cuff_slide: Vec<[f32; 3]>,
    /// 预设折痕 `(v0, v1, rest_angle_rad, stiffness_mult, yield_mult)`。
    folds: Vec<(u32, u32, f32, f32, f32)>,
    /// 局部抗弯/抗压倍率（按顶点，如领座、袖头、门襟衬布）。
    vertex_stiffness: Vec<f32>,
    collar_start: usize,
    all_closures: Vec<ButtonClosure>,
    button_vertices: Vec<usize>,
    belt: Option<BeltRing>,
    quilting: Option<(f32, f32)>,
    extra_hash_tag: u64,
}

/// 沿水平方向从中心向外探测人台表面轮廓半径，确保版型包在人台外部 `ease` 距离。
fn probe_body_radius(
    body: &BodyShape,
    y: f32,
    angle: f32,
    min_r: f32,
    max_r: f32,
    mask: u32,
) -> f32 {
    let dx = angle.sin();
    let dz = angle.cos();
    let mut lo = min_r;
    let mut hi = max_r;
    for _ in 0..10 {
        let mid = 0.5 * (lo + hi);
        let p = Vec3::new(dx * mid, y, dz * mid);
        if body.distance(p, mask) < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// 生成 3 款上装（衬衫、大衣、羽绒服）：衣身筒（前中开襟）+ 左右双袖 + 领座/翻领 + 纽扣/腰带/绗缝。
fn draft_upper_garment(
    _figure: &Figure,
    frames: &TorsoFrames,
    body: &BodyShape,
    config: GarmentBuildConfig,
    ukind: UpperKind,
) -> RawGarmentDraft {
    let female = config.upper_figure == UpperFigure::Female;
    let (
        ease,
        hem_y,
        hem_rise,
        armhole_y,
        sleeve_r_top,
        sleeve_r_end,
        short_sleeve,
        buttons_n,
        has_fall,
        has_belt,
        quilting,
    ) = match ukind {
        UpperKind::Shirt => {
            let (e, sr_top, sr_end) = match (female, config.shirt_fit) {
                (false, ShirtFit::Slim) => (0.012, 0.058, 0.038),
                (false, ShirtFit::Regular) => (0.018, 0.066, 0.042),
                (false, ShirtFit::Loose) => (0.028, 0.080, 0.048),
                (true, ShirtFit::Slim) => (0.010, 0.052, 0.036),
                (true, ShirtFit::Regular) => (0.015, 0.058, 0.038),
                (true, ShirtFit::Loose) => (0.024, 0.072, 0.044),
            };
            let short = config.shirt_sleeve == ShirtSleeve::Short;
            (
                e,
                if female { 0.87 } else { 0.79 },
                if female { 0.045 } else { 0.065 },
                if female { 1.28 } else { 1.27 },
                sr_top,
                if short { sr_top } else { sr_end },
                short,
                SHIRT_BUTTON_COUNT,
                true,
                false,
                None,
            )
        }
        UpperKind::Coat => (
            if female { 0.030 } else { 0.034 },
            0.66,
            0.0,
            if female { 1.25 } else { 1.24 },
            if female { 0.074 } else { 0.084 },
            if female { 0.052 } else { 0.056 },
            false,
            COAT_BUTTON_COUNT,
            true,
            true,
            None,
        ),
        UpperKind::Down => (
            if female { 0.042 } else { 0.046 },
            0.84,
            0.0,
            if female { 1.24 } else { 1.23 },
            if female { 0.088 } else { 0.098 },
            if female { 0.046 } else { 0.050 },
            false,
            0,
            false,
            false,
            Some((0.10, 0.014)),
        ),
    };

    let mut positions = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    let mut pinned = Vec::new();
    let mut leash = Vec::new();
    let mut backstop = Vec::new();
    let mut cuff_slide = Vec::new();
    let mut vertex_stiffness = Vec::new();
    let mut folds = Vec::new();

    // 1. 衣身网格（沿前中线切开：col=0 为右前襟，col=cols 为左前襟，形成真实门襟叠合）
    let rows = if ukind == UpperKind::Coat { 22 } else { 18 };
    let cols = 28;
    let neck_y = 1.445;
    let open_gap = if ukind == UpperKind::Down {
        0.015
    } else {
        0.024
    };

    let mut torso_grid = vec![vec![0usize; cols + 1]; rows + 1];
    let mut waist_ring_verts = Vec::new();
    let waist_row = ((1.07 - hem_y) / (neck_y - hem_y) * rows as f32)
        .round()
        .clamp(2.0, (rows - 2) as f32) as usize;

    for r in 0..=rows {
        let v_frac = r as f32 / rows as f32; // 0 = 下摆, 1 = 领口
        for c in 0..=cols {
            let u_frac = c as f32 / cols as f32;
            // 前中线 (+Z, angle = 0) 略微左右错开以便纽扣/门襟交叠
            let angle = (u_frac - 0.5) * (TAU - 0.04) + PI;
            // 衬衫弧形下摆（两侧略高）
            let side_factor = angle.sin().abs();
            let y_base = hem_y + hem_rise * side_factor * (1.0 - v_frac);
            let y = y_base + (neck_y - y_base) * v_frac;

            let body_r = probe_body_radius(body, y, angle, 0.04, 0.28, body.trunk_mask);
            // 从胸到下摆自然垂坠（大衣略呈 A 字外放）
            let flare = if ukind == UpperKind::Coat {
                0.032 * (1.0 - v_frac)
            } else if ukind == UpperKind::Shirt && config.shirt_fit == ShirtFit::Loose {
                0.015 * (1.0 - v_frac)
            } else {
                0.004 * (1.0 - v_frac)
            };
            let mut rad = body_r + ease + flare;
            // 领口收紧贴合颈根
            if v_frac > 0.88 {
                let t = (v_frac - 0.88) / 0.12;
                rad = rad * (1.0 - 0.20 * t) + (body_r + 0.008) * (0.20 * t);
            }
            let mut x = angle.sin() * rad;
            let mut z = angle.cos() * rad;
            // 门襟左右交叠（右襟略靠外 +3mm）
            if c == 0 {
                x += open_gap * 0.45;
                z += 0.003;
            } else if c == cols {
                x -= open_gap * 0.45;
                z -= 0.001;
            }
            let idx = positions.len();
            torso_grid[r][c] = idx;
            positions.push([x, y, z]);
            // 展平 2D 裁片坐标
            let girth = 2.0 * PI * (0.145 + ease);
            uv.push([(u_frac - 0.5) * girth, y]);
            let is_pin = r == rows || (r == rows - 1 && (c <= 2 || c >= cols - 2));
            pinned.push(is_pin);
            leash.push(if is_pin {
                0.0
            } else {
                0.12 + 0.08 * (1.0 - v_frac)
            });
            backstop.push(if is_pin { 0.0 } else { 0.045 });
            cuff_slide.push([0.0, 0.0, 0.0]);
            let placket_stiff = if c <= 1 || c >= cols - 1 { 2.5 } else { 1.0 };
            vertex_stiffness.push(placket_stiff);
            if r == waist_row && c < cols {
                waist_ring_verts.push(idx);
            }
        }
    }

    // 留出左右袖窿开口位置
    let is_armhole_quad = |r: usize, c: usize| -> bool {
        let v_frac = (r as f32 + 0.5) / rows as f32;
        let y = hem_y + (neck_y - hem_y) * v_frac;
        let u_frac = (c as f32 + 0.5) / cols as f32;
        let angle = (u_frac - 0.5) * TAU + PI;
        let near_side = angle.sin().abs() > 0.90;
        near_side && y > armhole_y && y < 1.39
    };

    for r in 0..rows {
        for c in 0..cols {
            if is_armhole_quad(r, c) {
                continue;
            }
            let a = torso_grid[r][c] as u32;
            let b = torso_grid[r][c + 1] as u32;
            let d = torso_grid[r + 1][c] as u32;
            let e = torso_grid[r + 1][c + 1] as u32;
            indices.extend_from_slice(&[a, b, e, a, e, d]);
        }
    }

    // 2. 纽扣闭合约束与装饰纽扣（衬衫 7 颗 / 大衣 5 颗）
    let mut all_closures = Vec::new();
    let mut button_vertices = Vec::new();
    if buttons_n > 0 {
        for k in 0..buttons_n {
            let frac = 1.0 - (k as f32 + 0.6) / (buttons_n as f32 + 0.8);
            let r = (frac * rows as f32).round().clamp(1.0, (rows - 1) as f32) as usize;
            let btn_v = torso_grid[r][0] as u32;
            let eye_v = torso_grid[r][cols] as u32;
            let left_v = torso_grid[r][cols.saturating_sub(1)] as u32;
            let right_v = torso_grid[r][1] as u32;
            let down_v = torso_grid[r.saturating_sub(1)][cols] as u32;
            let up_v = torso_grid[(r + 1).min(rows)][cols] as u32;
            all_closures.push(ButtonClosure {
                button_v: btn_v,
                eye_v,
                left_v,
                right_v,
                down_v,
                up_v,
                slot_half: 0.006,
                slot_radius: 0.003,
                button_index: k,
            });
            button_vertices.push(btn_v as usize);
        }
    }

    // 3. 左右双袖筒（沿肩-肘-腕骨架分段生成，肩峰处缝合固定，腕口支持袖头滑动）
    let sleeve_rings = if short_sleeve { 7 } else { 14 };
    let sleeve_segs = 14;
    for &(sh, el, wr) in &[
        (JOINT_SHOULDER_R, JOINT_ELBOW_R, JOINT_WRIST_R),
        (JOINT_SHOULDER_L, JOINT_ELBOW_L, JOINT_WRIST_L),
    ] {
        let p_sh = frames.p[sh];
        let p_el = frames.p[el];
        let p_wr = frames.p[wr];
        let total_len = if short_sleeve {
            p_sh.distance(p_el) * 0.78
        } else {
            p_sh.distance(p_el) + p_el.distance(p_wr) + 0.015
        };
        let arm_dir_upper = (p_el - p_sh).normalize_or(Vec3::NEG_Y);
        let arm_dir_fore = (p_wr - p_el).normalize_or(Vec3::NEG_Y);
        let u_len = p_sh.distance(p_el);

        let mut sgrid = vec![vec![0usize; sleeve_segs]; sleeve_rings + 1];
        for r in 0..=sleeve_rings {
            let t = r as f32 / sleeve_rings as f32;
            let dist = t * total_len;
            let (center, dir) = if dist <= u_len {
                (p_sh + arm_dir_upper * dist, arm_dir_upper)
            } else {
                (p_el + arm_dir_fore * (dist - u_len), arm_dir_fore)
            };
            let helper = if dir.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            let ax_u = dir.cross(helper).normalize();
            let ax_v = dir.cross(ax_u).normalize();
            let rad = sleeve_r_top + (sleeve_r_end - sleeve_r_top) * t;
            let is_cuff = !short_sleeve && r >= sleeve_rings - 1 && ukind == UpperKind::Shirt;

            for c in 0..sleeve_segs {
                let theta = (c as f32 / sleeve_segs as f32) * TAU;
                let pt = center + (ax_u * theta.cos() + ax_v * theta.sin()) * rad;
                let idx = positions.len();
                sgrid[r][c] = idx;
                positions.push(pt.to_array());
                uv.push([theta * rad, -dist]);
                let pin = r == 0;
                pinned.push(pin);
                leash.push(if pin { 0.0 } else { 0.065 });
                backstop.push(if pin { 0.0 } else { 0.032 });
                cuff_slide.push(if is_cuff { (-dir).to_array() } else { [0.0; 3] });
                vertex_stiffness.push(if is_cuff { 3.5 } else { 1.0 });
            }
        }
        for r in 0..sleeve_rings {
            for c in 0..sleeve_segs {
                let cn = (c + 1) % sleeve_segs;
                let a = sgrid[r][c] as u32;
                let b = sgrid[r][cn] as u32;
                let d = sgrid[r + 1][c] as u32;
                let e = sgrid[r + 1][cn] as u32;
                indices.extend_from_slice(&[a, d, e, a, e, b]);
            }
        }
    }

    // 4. 领座 + 翻领 / 立领
    let collar_start = positions.len();
    let collar_segs = 18;
    let stand_h = match ukind {
        UpperKind::Shirt => 0.032,
        UpperKind::Coat => 0.030,
        UpperKind::Down => 0.048,
    };
    let collar_rows = if has_fall { 4 } else { 3 };
    let mut cgrid = vec![vec![0usize; collar_segs + 1]; collar_rows + 1];
    let neck_p = frames.p[JOINT_NECK];
    let neck_r = if female { 0.056 } else { 0.066 } + ease * 0.35;

    for r in 0..=collar_rows {
        let v_frac = r as f32 / collar_rows as f32;
        for c in 0..=collar_segs {
            let u_frac = c as f32 / collar_segs as f32;
            // 前中线留出 COLLAR_OPENING (0.12 rad)
            let span = TAU - 0.24;
            let angle = 0.12 + u_frac * span;
            let (rad, y) = if has_fall && r >= 2 {
                let ft = (r - 2) as f32 / (collar_rows - 2) as f32;
                let point_extra = if u_frac < 0.15 || u_frac > 0.85 {
                    0.018
                } else {
                    0.0
                };
                (
                    neck_r + 0.008 + (0.042 + point_extra) * ft,
                    neck_p.y + stand_h - (0.036 + point_extra) * ft,
                )
            } else {
                let st = if has_fall { r as f32 / 2.0 } else { v_frac };
                (neck_r + 0.004 * st, neck_p.y + stand_h * st)
            };
            let pt = Vec3::new(angle.sin() * rad, y, neck_p.z + angle.cos() * rad);
            let idx = positions.len();
            cgrid[r][c] = idx;
            positions.push(pt.to_array());
            uv.push([u_frac * TAU * neck_r, v_frac * 0.08]);
            let pin = r <= 1;
            pinned.push(pin);
            leash.push(if pin { 0.0 } else { 0.035 });
            backstop.push(0.02);
            cuff_slide.push([0.0; 3]);
            vertex_stiffness.push(4.0);
        }
    }
    for r in 0..collar_rows {
        for c in 0..collar_segs {
            let a = cgrid[r][c] as u32;
            let b = cgrid[r][c + 1] as u32;
            let d = cgrid[r + 1][c] as u32;
            let e = cgrid[r + 1][c + 1] as u32;
            indices.extend_from_slice(&[a, b, e, a, e, d]);
        }
    }
    // 翻领折线硬折痕
    if has_fall {
        for c in 0..collar_segs {
            folds.push((cgrid[2][c] as u32, cgrid[2][c + 1] as u32, -2.2, 6.0, 15.0));
        }
    }

    let belt = if has_belt {
        Some(BeltRing {
            ring_vertices: waist_ring_verts,
            width: if female { 0.038 } else { 0.042 },
            thickness: 0.007,
            color: [0.24, 0.19, 0.15],
        })
    } else {
        None
    };

    let extra_hash_tag = ((config.upper_figure as u64) << 16)
        | ((config.shirt_fit as u64) << 8)
        | ((config.shirt_sleeve as u64) << 4)
        | (ukind as u64);

    RawGarmentDraft {
        positions,
        uv,
        indices,
        pinned,
        leash,
        backstop,
        cuff_slide,
        folds,
        vertex_stiffness,
        collar_start,
        all_closures,
        button_vertices,
        belt,
        quilting,
        extra_hash_tag,
    }
}

/// 生成百褶裙：20 个单向顺倒刀褶 + `pleated_length_cm ∈ [30, 85]` + 烫死折痕角度。
fn draft_pleated_skirt(
    _figure: &Figure,
    _frames: &TorsoFrames,
    body: &BodyShape,
    config: GarmentBuildConfig,
) -> RawGarmentDraft {
    let length_cm = config
        .pleated_length_cm
        .clamp(PLEATED_LENGTH_MIN_CM, PLEATED_LENGTH_MAX_CM);
    let length = length_cm as f32 / 100.0;
    let waist_top = 1.06;
    let waist_w = 0.034;
    let pleats = 20usize;
    let cols_per_pleat = 3usize; // 外折脊 -> 内折谷 -> 过渡边，完整刻画单向顺倒刀褶
    let cols = pleats * cols_per_pleat;
    let rows = ((length / 0.035).round() as usize).clamp(10, 22);
    let pitch = 0.105f32;
    let crease_angle = 1.7 * (PI * 0.5); // 2.67 rad

    let mut positions = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    let mut pinned = Vec::new();
    let mut leash = Vec::new();
    let mut backstop = Vec::new();
    let mut cuff_slide = Vec::new();
    let mut vertex_stiffness = Vec::new();
    let mut folds = Vec::new();

    let mut grid = vec![vec![0usize; cols]; rows + 1];
    for r in 0..=rows {
        let v_frac = r as f32 / rows as f32; // 0 = 腰头顶, 1 = 裙摆
        let drop = v_frac * (length + waist_w);
        let y = waist_top - drop;
        let below_waist = (drop - waist_w).max(0.0);
        // 过胯段（yoke 0.16m 内）略外撑，往下保留原摆围
        let yoke_t = (below_waist / 0.16).min(1.0);
        let flare_extra = yoke_t * 0.055 + (below_waist - 0.16).max(0.0) * 0.18;

        for c in 0..cols {
            let pleat_idx = c / cols_per_pleat;
            let sub = c % cols_per_pleat;
            let base_ang = ((pleat_idx as f32 + sub as f32 * 0.33) / pleats as f32) * TAU;
            let body_r = probe_body_radius(body, y.max(0.75), base_ang, 0.06, 0.25, body.all_mask);
            let depth = if r <= 1 {
                0.0
            } else {
                let d = 0.016 * (0.4 + 0.6 * v_frac);
                match sub {
                    0 => d,        // 刀褶外脊
                    1 => -d * 0.7, // 刀褶内谷
                    _ => 0.0,      // 褶面中间
                }
            };
            // 单向顺倒：外脊略朝逆时针方向偏移
            let skew = if r <= 1 {
                0.0
            } else if sub == 0 {
                0.035
            } else if sub == 1 {
                -0.025
            } else {
                0.0
            };
            let ang = base_ang + skew;
            let rad = body_r + 0.008 + flare_extra + depth;
            let pt = Vec3::new(ang.sin() * rad, y, ang.cos() * rad);

            let idx = positions.len();
            grid[r][c] = idx;
            positions.push(pt.to_array());
            let u_coord = (pleat_idx as f32 + sub as f32 / cols_per_pleat as f32) * pitch;
            uv.push([u_coord, -drop]);
            let pin = r == 0;
            pinned.push(pin);
            leash.push(if pin { 0.0 } else { 0.45 + 0.35 * v_frac });
            backstop.push(100.0); // 裙子自由摆动不做硬后挡
            cuff_slide.push([0.0; 3]);
            vertex_stiffness.push(if r <= 1 { 4.0 } else { 1.0 });
        }
    }

    for r in 0..rows {
        for c in 0..cols {
            let cn = (c + 1) % cols;
            let a = grid[r][c] as u32;
            let b = grid[r][cn] as u32;
            let d = grid[r + 1][c] as u32;
            let e = grid[r + 1][cn] as u32;
            indices.extend_from_slice(&[a, d, e, a, e, b]);
        }
        // 纵向刀褶折痕：外脊向内凸，内谷向外凹
        if r >= 1 {
            for p in 0..pleats {
                let ridge_c = p * cols_per_pleat;
                let valley_c = ridge_c + 1;
                folds.push((
                    grid[r][ridge_c] as u32,
                    grid[r + 1][ridge_c] as u32,
                    -crease_angle,
                    8.0,
                    20.0,
                ));
                folds.push((
                    grid[r][valley_c] as u32,
                    grid[r + 1][valley_c] as u32,
                    crease_angle,
                    8.0,
                    20.0,
                ));
            }
        }
    }

    let collar_start = positions.len();
    RawGarmentDraft {
        positions,
        uv,
        indices,
        pinned,
        leash,
        backstop,
        cuff_slide,
        folds,
        vertex_stiffness,
        collar_start,
        all_closures: Vec::new(),
        button_vertices: Vec::new(),
        belt: None,
        quilting: None,
        extra_hash_tag: length_cm as u64,
    }
}

/// 生成长圆裙（扇形裁法 `sweep = 2.4 * π/2`，长度 `0.86 m`，自然垂落大波浪褶）。
fn draft_flared_skirt(
    _figure: &Figure,
    _frames: &TorsoFrames,
    body: &BodyShape,
    _config: GarmentBuildConfig,
) -> RawGarmentDraft {
    let waist_top = 1.06;
    let waist_w = 0.034;
    let length = 0.86;
    let sweep = 2.4 * (PI * 0.5);
    let cols = 40usize;
    let rows = 18usize;
    let waist_girth = 0.72f32;
    let r_inner = waist_girth / sweep;

    let mut positions = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    let mut pinned = Vec::new();
    let mut leash = Vec::new();
    let mut backstop = Vec::new();
    let mut cuff_slide = Vec::new();
    let mut vertex_stiffness = Vec::new();

    let mut grid = vec![vec![0usize; cols]; rows + 1];
    for r in 0..=rows {
        let v_frac = r as f32 / rows as f32;
        let drop = v_frac * (length + waist_w);
        let y = waist_top - drop;
        let fan_r = r_inner + drop;

        for c in 0..cols {
            let u_frac = c as f32 / cols as f32;
            let ang = u_frac * TAU;
            let body_r = probe_body_radius(body, y.max(0.60), ang, 0.06, 0.24, body.all_mask);
            // 初始带柔和波浪，确保模拟第一帧即自然起垂褶
            let wave = 0.018 * v_frac * (ang * 7.0).sin();
            let rad = (body_r + 0.008 + 0.24 * v_frac + wave).max(body_r + 0.006);
            let pt = Vec3::new(ang.sin() * rad, y, ang.cos() * rad);
            let idx = positions.len();
            grid[r][c] = idx;
            positions.push(pt.to_array());
            let fan_ang = (u_frac - 0.5) * sweep;
            uv.push([fan_r * fan_ang.sin(), -fan_r * fan_ang.cos()]);
            let pin = r == 0;
            pinned.push(pin);
            leash.push(if pin { 0.0 } else { 0.65 + 0.35 * v_frac });
            backstop.push(100.0);
            cuff_slide.push([0.0; 3]);
            vertex_stiffness.push(if r <= 1 { 4.0 } else { 1.0 });
        }
    }

    for r in 0..rows {
        for c in 0..cols {
            let cn = (c + 1) % cols;
            let a = grid[r][c] as u32;
            let b = grid[r][cn] as u32;
            let d = grid[r + 1][c] as u32;
            let e = grid[r + 1][cn] as u32;
            indices.extend_from_slice(&[a, d, e, a, e, b]);
        }
    }

    let collar_start = positions.len();
    RawGarmentDraft {
        positions,
        uv,
        indices,
        pinned,
        leash,
        backstop,
        cuff_slide,
        folds: Vec::new(),
        vertex_stiffness,
        collar_start,
        all_closures: Vec::new(),
        button_vertices: Vec::new(),
        belt: None,
        quilting: None,
        extra_hash_tag: 0x534B_4952,
    }
}

/// 生成 4 片西裤（腰臀段 + 左右裤管 + 前后烫死裤线 + 腰头皮带）。
fn draft_trousers(
    figure: &Figure,
    frames: &TorsoFrames,
    body: &BodyShape,
    _config: GarmentBuildConfig,
) -> RawGarmentDraft {
    let waist_top = 1.06;
    let crotch_y = 0.775;
    let hem_y = (frames.p[JOINT_HIP_R].y - 0.81).max(0.08);
    let crease_angle = 0.8 * (PI * 0.5);

    let mut positions = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    let mut pinned = Vec::new();
    let mut leash = Vec::new();
    let mut backstop = Vec::new();
    let mut cuff_slide = Vec::new();
    let mut vertex_stiffness = Vec::new();
    let mut folds = Vec::new();

    // 1. 臀腰上段（腰头到横裆）
    let hip_rows = 8usize;
    let hip_cols = 28usize;
    let mut hip_grid = vec![vec![0usize; hip_cols]; hip_rows + 1];
    let mut belt_ring = Vec::with_capacity(hip_cols);
    for r in 0..=hip_rows {
        let vf = r as f32 / hip_rows as f32;
        let y = waist_top + (crotch_y - waist_top) * vf;
        for c in 0..hip_cols {
            let uf = c as f32 / hip_cols as f32;
            let ang = uf * TAU;
            let body_r = probe_body_radius(body, y, ang, 0.05, 0.25, body.all_mask);
            let rad = body_r + 0.010 + 0.008 * vf;
            let pt = Vec3::new(ang.sin() * rad, y, ang.cos() * rad);
            let idx = positions.len();
            hip_grid[r][c] = idx;
            positions.push(pt.to_array());
            uv.push([(uf - 0.5) * 0.96, y]);
            let pin = r == 0;
            pinned.push(pin);
            leash.push(if pin { 0.0 } else { 0.14 });
            backstop.push(0.05);
            cuff_slide.push([0.0; 3]);
            vertex_stiffness.push(if r <= 1 { 4.0 } else { 1.0 });
            if r == 0 {
                belt_ring.push(idx);
            }
        }
    }
    for r in 0..hip_rows {
        for c in 0..hip_cols {
            let cn = (c + 1) % hip_cols;
            let a = hip_grid[r][c] as u32;
            let b = hip_grid[r][cn] as u32;
            let d = hip_grid[r + 1][c] as u32;
            let e = hip_grid[r + 1][cn] as u32;
            indices.extend_from_slice(&[a, d, e, a, e, b]);
        }
    }

    // 2. 左右两条独立裤管（前中/后中两道烫死裤线，构成 4 片西裤结构）
    let leg_rows = 16usize;
    let leg_cols = 16usize; // 0 = 前裤线, 8 = 后裤线
    for &(hip_j, knee_j, side_sign) in &[
        (JOINT_HIP_R, JOINT_KNEE_R, -1.0f32),
        (JOINT_HIP_L, JOINT_KNEE_L, 1.0f32),
    ] {
        let p_hip = figure.rest[hip_j];
        let p_knee = figure.rest[knee_j];
        let mut lgrid = vec![vec![0usize; leg_cols]; leg_rows + 1];
        for r in 0..=leg_rows {
            let vf = r as f32 / leg_rows as f32;
            let y = crotch_y + (hem_y - crotch_y) * vf;
            // 沿大腿-小腿轴心插值中心，截面按 thigh -> knee -> hem 收窄
            let st = vf.min(0.6) / 0.6;
            let cx = (p_hip.x + (p_knee.x - p_hip.x) * st) * 0.85 + side_sign * 0.014;
            let cz = p_hip.z + (p_knee.z - p_hip.z) * st;
            let (rx, rz) = if vf < 0.45 {
                let t = vf / 0.45;
                (0.089 + (0.081 - 0.089) * t, 0.100 + (0.090 - 0.100) * t)
            } else {
                let t = (vf - 0.45) / 0.55;
                (0.081 + (0.067 - 0.081) * t, 0.090 + (0.079 - 0.090) * t)
            };
            for c in 0..leg_cols {
                let ang = (c as f32 / leg_cols as f32) * TAU;
                // 前后裤线略向外挺起 3mm
                let crease_boost = if c == 0 || c == leg_cols / 2 {
                    0.004
                } else {
                    0.0
                };
                let x = cx + ang.sin() * rx;
                let z = cz + ang.cos() * (rz + crease_boost);
                let idx = positions.len();
                lgrid[r][c] = idx;
                positions.push([x, y, z]);
                uv.push([side_sign * 0.35 + (c as f32 / leg_cols as f32) * 0.48, y]);
                let pin = r == 0;
                pinned.push(pin);
                leash.push(if pin { 0.0 } else { 0.12 + 0.06 * vf });
                backstop.push(0.045);
                cuff_slide.push([0.0; 3]);
                vertex_stiffness.push(1.0);
            }
        }
        for r in 0..leg_rows {
            for c in 0..leg_cols {
                let cn = (c + 1) % leg_cols;
                let a = lgrid[r][c] as u32;
                let b = lgrid[r][cn] as u32;
                let d = lgrid[r + 1][c] as u32;
                let e = lgrid[r + 1][cn] as u32;
                indices.extend_from_slice(&[a, d, e, a, e, b]);
            }
            // 前裤线 (col = 0) 与后裤线 (col = leg_cols/2) 硬折痕
            for crease_c in [0usize, leg_cols / 2] {
                folds.push((
                    lgrid[r][crease_c] as u32,
                    lgrid[r + 1][crease_c] as u32,
                    -crease_angle,
                    8.0,
                    20.0,
                ));
            }
        }
    }

    let collar_start = positions.len();
    RawGarmentDraft {
        positions,
        uv,
        indices,
        pinned,
        leash,
        backstop,
        cuff_slide,
        folds,
        vertex_stiffness,
        collar_start,
        all_closures: Vec::new(),
        button_vertices: Vec::new(),
        belt: Some(BeltRing {
            ring_vertices: belt_ring,
            width: 0.026,
            thickness: 0.006,
            color: [0.16, 0.14, 0.13],
        }),
        quilting: None,
        extra_hash_tag: 0x5452_4F55,
    }
}

/// 将原始草图转化为带质量、图着色边/铰链约束与蒙皮权重的完整 `ClothPattern`。
fn finalize_pattern(
    config: GarmentBuildConfig,
    half: BodyHalf,
    fabric: FabricParams,
    _figure: &Figure,
    bind_frames: TorsoFrames,
    body: &BodyShape,
    draft: RawGarmentDraft,
) -> ClothPattern {
    let vcount = draft.positions.len();
    let rest_normals = compute_vertex_normals(&draft.positions, &draft.indices);

    // 1. 计算顶点质量倒数
    let mut mass = vec![0.0f32; vcount];
    for tri in draft.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let ua = draft.uv[a];
        let ub = draft.uv[b];
        let uc = draft.uv[c];
        let area_uv =
            0.5 * ((ub[0] - ua[0]) * (uc[1] - ua[1]) - (ub[1] - ua[1]) * (uc[0] - ua[0])).abs();
        let pa = Vec3::from_array(draft.positions[a]);
        let pb = Vec3::from_array(draft.positions[b]);
        let pc = Vec3::from_array(draft.positions[c]);
        let area_3d = 0.5 * (pb - pa).cross(pc - pa).length();
        let area = area_uv.max(area_3d).max(1e-6);
        let layers = if a.max(b).max(c) >= draft.collar_start {
            2.0
        } else {
            1.0
        };
        let share = area * fabric.density * layers / 3.0;
        mass[a] += share;
        mass[b] += share;
        mass[c] += share;
    }
    for &bv in &draft.button_vertices {
        if bv < vcount {
            mass[bv] += 0.00016;
        }
    }
    let inv_mass: Vec<f32> = (0..vcount)
        .map(|i| {
            if draft.pinned[i] || mass[i] <= 1e-8 {
                0.0
            } else {
                1.0 / mass[i]
            }
        })
        .collect();

    // 2. 提取唯一边与内部弯曲铰链
    let edge_key = |a: u32, b: u32| -> u64 {
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        ((lo as u64) << 32) | (hi as u64)
    };
    let mut fold_map: HashMap<u64, (f32, f32, f32)> = HashMap::new();
    for &(a, b, ang, st, ym) in &draft.folds {
        fold_map.insert(edge_key(a, b), (ang, st, ym));
    }

    struct FirstSeen {
        a: u32,
        b: u32,
        opp: u32,
        area: f32,
        edge_idx: usize,
    }
    let mut seen: HashMap<u64, FirstSeen> = HashMap::new();
    let mut raw_edges: Vec<EdgeConstraint> = Vec::new();
    let mut raw_hinges: Vec<HingeConstraint> = Vec::new();

    for tri in draft.indices.chunks_exact(3) {
        let pa = Vec3::from_array(draft.positions[tri[0] as usize]);
        let pb = Vec3::from_array(draft.positions[tri[1] as usize]);
        let pc = Vec3::from_array(draft.positions[tri[2] as usize]);
        let area = (0.5 * (pb - pa).cross(pc - pa).length()).max(1e-6);
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let opp = tri[(k + 2) % 3];
            let key = edge_key(a, b);
            let p0 = Vec3::from_array(draft.positions[a as usize]);
            let p1 = Vec3::from_array(draft.positions[b as usize]);
            let rest_len = p0.distance(p1).max(1e-5);
            let st =
                0.5 * (draft.vertex_stiffness[a as usize] + draft.vertex_stiffness[b as usize]);

            if let Some(first) = seen.get(&key) {
                let r = raw_edges[first.edge_idx].rest_len;
                let area_sum = first.area + area;
                let (rest_ang, fold_st, yield_m) = if let Some(&(ang, fs, ym)) = fold_map.get(&key)
                {
                    (ang, fs, ym)
                } else if a.max(b).max(first.opp).max(opp) as usize >= draft.collar_start {
                    (
                        dihedral_angle(&draft.positions, first.a, first.b, first.opp, opp),
                        1.0,
                        2.0,
                    )
                } else {
                    (0.0, 1.0, 1.0)
                };
                let factor = (st * fold_st).max(0.5);
                raw_hinges.push(HingeConstraint {
                    e0: first.a,
                    e1: first.b,
                    w0: first.opp,
                    w1: opp,
                    compliance_ratio: area_sum / (3.0 * r * r * factor),
                    yield_mult: st * yield_m,
                    rest_angle: rest_ang,
                });
            } else {
                let idx = raw_edges.len();
                raw_edges.push(EdgeConstraint {
                    v0: a,
                    v1: b,
                    rest_len,
                    inv_mass0: inv_mass[a as usize],
                    inv_mass1: inv_mass[b as usize],
                    stiffness: st,
                });
                seen.insert(
                    key,
                    FirstSeen {
                        a,
                        b,
                        opp,
                        area,
                        edge_idx: idx,
                    },
                );
            }
        }
    }

    // 3. 图着色独立分组（同组约束互不共用自由顶点，支持 GPU/Rayon 零竞争并行）
    let (edges, edge_groups) = color_constraints(&raw_edges, vcount, &draft.pinned, |e| {
        vec![e.v0 as usize, e.v1 as usize]
    });
    let (hinges, hinge_groups) = color_constraints(&raw_hinges, vcount, &draft.pinned, |h| {
        vec![h.e0 as usize, h.e1 as usize, h.w0 as usize, h.w1 as usize]
    });

    // 4. 计算人台蒙皮权重
    let mut skin_joints = Vec::with_capacity(vcount);
    let mut skin_weights = Vec::with_capacity(vcount);
    for p in &draft.positions {
        let wp = Vec3::from_array(*p);
        let (js, ws) = if half == BodyHalf::Lower && config.kind != GarmentKind::Trousers {
            // 百褶裙与长裙绑定骨盆（与 HandRef DressedForm.ts 一致）
            ([JOINT_PELVIS as u16, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
        } else {
            body.skin_weights(wp, body.all_mask)
        };
        skin_joints.push(js);
        skin_weights.push(ws);
    }

    let mean_edge = if edges.is_empty() {
        0.02
    } else {
        edges.iter().map(|e| e.rest_len).sum::<f32>() / edges.len() as f32
    };
    let self_distance = (2.0 * fabric.thickness).min(0.45 * mean_edge).max(0.002);

    let pattern_hash = fnv1a_64_pattern_hash(
        config.kind,
        vcount,
        &draft.indices,
        edges.len(),
        hinges.len(),
        draft.extra_hash_tag,
    );

    ClothPattern {
        config,
        half,
        fabric,
        bind_frames,
        rest_positions: draft.positions,
        rest_normals,
        uv: draft.uv,
        indices: draft.indices,
        inv_mass,
        pinned: draft.pinned,
        skin_joints,
        skin_weights,
        leash: draft.leash,
        backstop: draft.backstop,
        cuff_slide: draft.cuff_slide,
        collar_start: draft.collar_start,
        edges,
        edge_groups,
        hinges,
        hinge_groups,
        all_closures: draft.all_closures,
        button_vertices: draft.button_vertices,
        belt: draft.belt,
        quilting: draft.quilting,
        self_distance,
        pattern_hash,
    }
}

fn dihedral_angle(positions: &[[f32; 3]], a: u32, b: u32, p: u32, r: u32) -> f32 {
    let va = Vec3::from_array(positions[a as usize]);
    let vb = Vec3::from_array(positions[b as usize]);
    let vp = Vec3::from_array(positions[p as usize]);
    let vr = Vec3::from_array(positions[r as usize]);
    let edge = (vb - va).normalize_or_zero();
    let n0 = (vp - va).cross(vp - vb).normalize_or_zero();
    let n1 = (vr - vb).cross(vr - va).normalize_or_zero();
    n1.cross(n0).dot(edge).atan2(n0.dot(n1).clamp(-1.0, 1.0))
}

fn color_constraints<T: Copy, F: Fn(&T) -> Vec<usize>>(
    items: &[T],
    vertex_count: usize,
    pinned: &[bool],
    verts_of: F,
) -> (Vec<T>, Vec<ConstraintGroup>) {
    let mut used = vec![0u64; vertex_count];
    let mut buckets: Vec<Vec<usize>> = Vec::new();
    let mut idle: Vec<usize> = Vec::new();

    for (ci, item) in items.iter().enumerate() {
        let free: Vec<usize> = verts_of(item)
            .into_iter()
            .filter(|&v| v < vertex_count && !pinned[v])
            .collect();
        if free.is_empty() {
            idle.push(ci);
            continue;
        }
        let mut taken = 0u64;
        for &v in &free {
            taken |= used[v];
        }
        let group = (!taken).trailing_zeros() as usize;
        if group < 64 {
            for &v in &free {
                used[v] |= 1u64 << group;
            }
            if buckets.len() <= group {
                buckets.resize_with(group + 1, Vec::new);
            }
            buckets[group].push(ci);
        } else {
            // 超出 64 色时退化为单元素安全组（实际三角形网格通常只需 6~18 色）
            buckets.push(vec![ci]);
        }
    }

    let mut reordered = Vec::with_capacity(items.len());
    let mut groups = Vec::with_capacity(buckets.len());
    for bucket in buckets {
        if bucket.is_empty() {
            continue;
        }
        let start = reordered.len();
        let count = bucket.len();
        for ci in bucket {
            reordered.push(items[ci]);
        }
        groups.push(ConstraintGroup { start, count });
    }
    for ci in idle {
        reordered.push(items[ci]);
    }
    (reordered, groups)
}

// ============================================================================
// 风力场 (`WindField`) 与射线拾取拽布 (`ClothDrag`)
// ============================================================================

/// 风力求解器（对应 HandRef `Wind.ts`，按法线投影二次空气阻力 + 行进阵风）。
#[derive(Debug, Clone, Default)]
pub struct WindField {
    pub time: f32,
}

impl WindField {
    pub fn compute_push(
        &mut self,
        wind: WindConfig,
        dt: f32,
        density: f32,
        positions: &[[f32; 3]],
        velocities: &[[f32; 3]],
        indices: &[u32],
        out_push: &mut Vec<[f32; 3]>,
    ) {
        out_push.resize(positions.len(), [0.0; 3]);
        if wind.speed <= 1e-4 || wind.held {
            for p in out_push.iter_mut() {
                *p = [0.0; 3];
            }
            return;
        }
        self.time += dt;
        let speed = wind.speed.clamp(0.0, 6.0);
        let from = wind.azimuth_deg.to_radians();
        let along = Vec3::new(-from.sin(), 0.0, -from.cos());
        let across = Vec3::new(-along.z, 0.0, along.x);
        let normals = compute_vertex_normals(positions, indices);
        const DRAG: f32 = 0.4;
        const GUST: f32 = 0.45;
        const GUST_LEN: f32 = 1.1;
        const SWAY: f32 = 0.3;

        for i in 0..positions.len() {
            let p = Vec3::from_array(positions[i]);
            let v = Vec3::from_array(velocities[i]);
            let n = Vec3::from_array(normals[i]);
            let a = along.x * p.x + along.z * p.z;
            let c = across.x * p.x + across.z * p.z;
            let phase = (a - speed * self.time) * TAU / GUST_LEN;
            let gust = speed
                * (1.0
                    + GUST
                        * (0.6 * (phase + 1.7 * c).sin()
                            + 0.4 * (1.83 * phase + 2.9 * c + 1.3).sin()));
            let side = gust * SWAY * (0.61 * phase + 2.3 * p.y + 0.7).sin();
            let rise = gust * SWAY * (1.27 * phase - 1.9 * c + 2.1).sin();
            let rel = along * gust + across * side + Vec3::new(0.0, rise, 0.0) - v;
            let through = rel.dot(n);
            let force = (DRAG * through.abs() * through) / density.max(0.05);
            out_push[i] = (n * force).to_array();
        }
    }
}

/// 拽布状态（射线拾取命中的布料顶点群、重心权重与目标位置）。
#[derive(Debug, Clone)]
pub struct ClothDrag {
    /// `(vertex_index, normalized_weight)`，总权重 = 1.0。
    pub items: Vec<(u32, f32)>,
    /// 目标位置（人体空间，米）。
    pub goal: Vec3,
    /// 拖拽平面深度锚点（人体空间）。
    pub plane_origin: Vec3,
}

/// 射线与三角形 Möller–Trumbore 相交检测。
fn ray_triangle(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<(f32, f32, f32)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-8 {
        return None;
    }
    let f = 1.0 / a;
    let s = orig - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > 1e-4 { Some((t, u, v)) } else { None }
}

/// 屏幕坐标射线拾取布料表面，生成带邻域高斯权重与重心权重的 `ClothDrag`。
pub fn pick_cloth_drag(
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &Figure,
    positions: &[[f32; 3]],
    indices: &[u32],
    pinned: &[bool],
    px: f32,
    py: f32,
) -> Option<ClothDrag> {
    let proj = ViewportProjector::from_camera(camera, width, height);
    let (ray_o, ray_d) = proj.unproject_body_ray(figure, px, py);

    let mut best_t = f32::INFINITY;
    let mut best_hit: Option<(usize, usize, usize, f32, f32, f32)> = None;
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let v0 = Vec3::from_array(positions[i0]);
        let v1 = Vec3::from_array(positions[i1]);
        let v2 = Vec3::from_array(positions[i2]);
        if let Some((t, u, v)) = ray_triangle(ray_o, ray_d, v0, v1, v2) {
            if t < best_t {
                best_t = t;
                best_hit = Some((i0, i1, i2, 1.0 - u - v, u, v));
            }
        }
    }

    let (i0, i1, i2, w0, w1, w2) = best_hit?;
    let hit_pt = Vec3::from_array(positions[i0]) * w0
        + Vec3::from_array(positions[i1]) * w1
        + Vec3::from_array(positions[i2]) * w2;

    // 抓取半径 4.5cm 内的自由顶点按距离高斯加权，兼顾命中三角形重心权重
    let radius = 0.045f32;
    let mut items: Vec<(u32, f32)> = Vec::new();
    for (vi, p) in positions.iter().enumerate() {
        if pinned[vi] {
            continue;
        }
        let d = Vec3::from_array(*p).distance(hit_pt);
        if d <= radius {
            let w = (-(d / (radius * 0.55)).powi(2)).exp();
            items.push((vi as u32, w));
        }
    }
    if items.is_empty() {
        for (vi, bw) in [(i0, w0), (i1, w1), (i2, w2)] {
            if !pinned[vi] && bw > 0.0 {
                items.push((vi as u32, bw));
            }
        }
    }
    if items.is_empty() {
        return None;
    }
    let sum: f32 = items.iter().map(|(_, w)| *w).sum();
    for (_, w) in &mut items {
        *w /= sum.max(1e-6);
    }

    Some(ClothDrag {
        items,
        goal: hit_pt,
        plane_origin: hit_pt,
    })
}

/// 更新拽布目标位置（沿与镜头朝向垂直的拖动平面）。
pub fn update_cloth_drag_goal(
    drag: &mut ClothDrag,
    camera: &HandRefCamera,
    width: u32,
    height: u32,
    figure: &Figure,
    px: f32,
    py: f32,
) {
    let proj = ViewportProjector::from_camera(camera, width, height);
    let (ray_o, ray_d) = proj.unproject_body_ray(figure, px, py);
    let cam_fwd =
        (Vec3::from_array(camera.target) - Vec3::from_array(camera.eye)).normalize_or(Vec3::NEG_Z);
    let denom = ray_d.dot(cam_fwd);
    if denom.abs() > 1e-5 {
        let t = (drag.plane_origin - ray_o).dot(cam_fwd) / denom;
        drag.goal = ray_o + ray_d * t.max(0.05);
    }
}

// ============================================================================
// 渲染网格导出（布料 part_id = 6+, 饰件 part_id = 5, 含羽绒服绗缝鼓起）
// ============================================================================

/// 导出布料本体（`part_id = 6`, `double_sided = true`, `front_face_shadow_only = true`）
/// 与纽扣/皮带饰件（`part_id = 5`）的 `Vec<RenderMesh>`。
pub fn build_garment_render_meshes(
    pattern: &ClothPattern,
    figure: &Figure,
    positions_body: &[[f32; 3]],
) -> Vec<RenderMesh> {
    let mut out = Vec::with_capacity(2);

    // 1. 若为羽绒服，仅在显示网格上叠加绗缝鼓起（不干扰物理碰撞层）
    let mut display_body = positions_body.to_vec();
    if let Some((spacing, puff)) = pattern.quilting {
        let normals = compute_vertex_normals(positions_body, &pattern.indices);
        for i in 0..display_body.len() {
            if i >= pattern.collar_start || pattern.pinned[i] {
                continue;
            }
            let phase = (pattern.uv[i][1] / spacing) * PI;
            let bump = phase.sin().abs().powf(0.75) * puff;
            let p = Vec3::from_array(display_body[i]) + Vec3::from_array(normals[i]) * bump;
            display_body[i] = p.to_array();
        }
    }

    let scene_positions: Vec<[f32; 3]> = display_body
        .iter()
        .map(|p| ((Vec3::from_array(*p) - figure.center) * TORSO_SCALE).to_array())
        .collect();
    let scene_normals = compute_vertex_normals(&scene_positions, &pattern.indices);

    out.push(RenderMesh {
        positions: scene_positions.clone(),
        normals: scene_normals.clone(),
        colors: None,
        indices: pattern.indices.clone(),
        part_id: 6,
        material: MeshMaterialKind::Fabric,
        base_color: pattern.fabric.base_color,
        double_sided: true,
        front_face_shadow_only: true,
        ..Default::default()
    });

    // 2. 纽扣与皮带饰件网格（part_id = 5）
    let mut trim_pos: Vec<[f32; 3]> = Vec::new();
    let mut trim_idx: Vec<u32> = Vec::new();

    // 纽扣小圆盘
    if !pattern.button_vertices.is_empty() {
        let btn_r = 0.006 * TORSO_SCALE;
        let btn_h = 0.0025 * TORSO_SCALE;
        for &vi in &pattern.button_vertices {
            if vi >= scene_positions.len() {
                continue;
            }
            let c = Vec3::from_array(scene_positions[vi]);
            let n = Vec3::from_array(scene_normals[vi]).normalize_or(Vec3::Z);
            let helper = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            let u = n.cross(helper).normalize();
            let v = n.cross(u).normalize();
            let base = trim_pos.len() as u32;
            let segs = 10usize;
            trim_pos.push((c + n * btn_h).to_array());
            for s in 0..=segs {
                let a = (s as f32 / segs as f32) * TAU;
                let rim = c + (u * a.cos() + v * a.sin()) * btn_r;
                trim_pos.push((rim + n * btn_h).to_array());
                trim_pos.push(rim.to_array());
            }
            for s in 0..segs as u32 {
                let t0 = base + 1 + s * 2;
                let b0 = t0 + 1;
                let t1 = t0 + 2;
                let b1 = t1 + 1;
                trim_idx.extend_from_slice(&[base, t0, t1, t0, b0, t1, t1, b0, b1]);
            }
        }
    }

    // 皮带环（大衣 / 西裤）
    if let Some(ref belt) = pattern.belt {
        let n_ring = belt.ring_vertices.len();
        if n_ring >= 6 {
            let half_w = belt.width * 0.5 * TORSO_SCALE;
            let thick = belt.thickness * TORSO_SCALE;
            let base = trim_pos.len() as u32;
            for &vi in &belt.ring_vertices {
                let p = Vec3::from_array(scene_positions[vi]);
                let n = Vec3::from_array(scene_normals[vi]).normalize_or(Vec3::Z);
                let out_p = p + n * thick;
                trim_pos.push((out_p + Vec3::new(0.0, half_w, 0.0)).to_array());
                trim_pos.push((out_p - Vec3::new(0.0, half_w, 0.0)).to_array());
            }
            for i in 0..n_ring {
                let ni = (i + 1) % n_ring;
                let a = base + (i * 2) as u32;
                let b = a + 1;
                let c = base + (ni * 2) as u32;
                let d = c + 1;
                trim_idx.extend_from_slice(&[a, b, c, c, b, d]);
            }
        }
    }

    if !trim_idx.is_empty() {
        let trim_normals = compute_vertex_normals(&trim_pos, &trim_idx);
        let trim_color = pattern
            .belt
            .as_ref()
            .map(|b| b.color)
            .unwrap_or([0.85, 0.84, 0.80]);
        out.push(RenderMesh {
            positions: trim_pos,
            normals: trim_normals,
            colors: None,
            indices: trim_idx,
            part_id: 5,
            material: MeshMaterialKind::Trim,
            base_color: trim_color,
            double_sided: false,
            front_face_shadow_only: false,
            ..Default::default()
        });
    }

    out
}

/// 根据当前姿态计算每个顶点的锚点、锚点外法线、本帧携带位移与袖口滑移方向。
pub fn compute_vertex_anchors(
    pattern: &ClothPattern,
    prev_frames: &TorsoFrames,
    next_frames: &TorsoFrames,
    substeps: u32,
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let mut cur_mats = [Mat4::IDENTITY; TORSO_JOINT_COUNT];
    let mut prev_mats = [Mat4::IDENTITY; TORSO_JOINT_COUNT];
    for j in 0..TORSO_JOINT_COUNT {
        let bind_inv =
            Mat4::from_rotation_translation(pattern.bind_frames.q[j], pattern.bind_frames.p[j])
                .inverse();
        cur_mats[j] =
            Mat4::from_rotation_translation(next_frames.q[j], next_frames.p[j]) * bind_inv;
        prev_mats[j] =
            Mat4::from_rotation_translation(prev_frames.q[j], prev_frames.p[j]) * bind_inv;
    }

    let n = pattern.rest_positions.len();
    let inv_sub = 1.0 / substeps.max(1) as f32;
    let mut anchors = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    let mut carried = Vec::with_capacity(n);
    let mut slides = Vec::with_capacity(n);

    for i in 0..n {
        let rp = Vec3::from_array(pattern.rest_positions[i]);
        let rn = Vec3::from_array(pattern.rest_normals[i]);
        let rs = Vec3::from_array(pattern.cuff_slide[i]);
        let mut p_cur = Vec3::ZERO;
        let mut p_prev = Vec3::ZERO;
        let mut n_cur = Vec3::ZERO;
        let mut s_cur = Vec3::ZERO;
        for k in 0..4 {
            let w = pattern.skin_weights[i][k];
            if w <= 0.0 {
                continue;
            }
            let j = (pattern.skin_joints[i][k] as usize).min(TORSO_JOINT_COUNT - 1);
            p_cur += cur_mats[j].transform_point3(rp) * w;
            p_prev += prev_mats[j].transform_point3(rp) * w;
            n_cur += cur_mats[j].transform_vector3(rn) * w;
            s_cur += cur_mats[j].transform_vector3(rs) * w;
        }
        anchors.push(p_cur.to_array());
        normals.push(n_cur.normalize_or(Vec3::Z).to_array());
        carried.push(((p_cur - p_prev) * inv_sub).to_array());
        slides.push(if rs.length_squared() > 1e-6 {
            s_cur.normalize_or_zero().to_array()
        } else {
            [0.0; 3]
        });
    }
    (anchors, normals, carried, slides)
}
