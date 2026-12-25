//! Rayon 多线程 CPU XPBD 布料物理求解器、1:1 布料约束拓扑构建器 + `BodyContacts` + `RestDetector`。
//!
//! 1:1 对齐 HandRef 原版网页源码：
//! - `clothTime.ts`（`SUBSTEP_DT = 1/600`, `MAX_SUBSTEPS = 12`, `GRIP_SPEED = 0.8`）
//! - `clothTopology.ts`（缝线/衬布/熨痕铰链、经向受压柔度分解、翻领双层质量与初始折角、机织三角形形函数梯度 `weaveElements`、图着色分组）
//! - `BodyContacts.ts`（连续切平面碰撞检测 + `lead` 法向扫掠补偿 + 地面/凳面 `support` 过渡区）
//! - `ClothSolver.ts` & 全部 10 个 `.wgsl` 着色器（`solveWeave` 3×3 正交各向异性耦合求解、交替扫描 `solveStretch`、
//!   `holdFabric` / `limitStretch` 高张力拽布保护、`releaseButtons` 解扣正弦拨开力、自适应空间哈希点-面/边-边连续自碰撞、
//!   `followTogether` 多层协同跟随、`boundMoves` 安全行程上限、Volino `untangle` 解纠缠、8-pass 定点累加 `pushApart`、
//!   非弹性库仑摩擦 `dampContacts` 与沿边内阻尼 `dampInternal`）。

use crate::handref::garment::pattern::{
    ButtonClosure, ClothDrag, ClothPattern, ConstraintGroup, HingeConstraint,
};
use crate::handref::garment::torso::{
    BOARD_DEPTH, BOARD_HEIGHT, BOARD_ROUND, BOARD_WIDTH, BOARD_Z, BodyHalf, BodyShape,
    STOOL_RADIUS, STOOL_ROUND, STOOL_Z, outside_seat,
};
use glam::{IVec3, Vec2, Vec3, Vec4};
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, SQRT_2, TAU};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

// ============================================================================
// 1. 1:1 物理与拓扑常数（对齐 clothTime.ts / ClothSolver.ts / clothTopology.ts / placket.ts）
// ============================================================================

/// 子步时间步长（秒）：`1 / 600`（Macklin 2019 Small Steps XPBD）。
pub const SUBSTEP_DT: f32 = 1.0 / 600.0;
/// 单帧最大子步数上限（掉帧保护）。
pub const MAX_SUBSTEPS: u32 = 12;
/// `1 / 60 s` 标准帧对应的子步数（`10`）。
pub const DEFAULT_SUBSTEPS: u32 = 10;
/// 拽布时为手部动作预留的速度（米/秒）。
pub const GRIP_SPEED: f32 = 0.8;
/// 拽布单子步最大行程（米）。
pub const GRIP_TRAVEL_LIMIT: f32 = GRIP_SPEED * SUBSTEP_DT;
/// 标准重力加速度（米/秒²）。
pub const GRAVITY: [f32; 3] = [0.0, -9.81, 0.0];
/// 沿边内阻尼系数（每子步消去相邻点相对速度的比例）。
pub const INTERNAL_DAMPING: f32 = 0.30;
/// 面料受压基础柔度（米/牛）。
pub const COMPRESSION_COMPLIANCE: f32 = 0.40;
/// 单子步自碰撞回弹距离上限（米）。
pub const RECOVERY_MAX: f32 = 1.0e-4;
/// Volino 已穿插边面每子步沿交线缩短方向退出的距离（米）。
pub const UNTANGLE_STEP: f32 = 3.0e-4;
/// 接触查找额外安全余量（米）。
pub const CONTACT_SLACK: f32 = 0.003;
/// 触发重新查找接触对的最大预测行程（米）。
pub const MAX_TRAVEL: f32 = 0.004;
/// 地面与凳面附近的预测位移过渡区高度（米）。
pub const SUPPORT_RANGE: f32 = 0.09;
/// 纽扣扣脚允许分离长度（米）。
pub const SHANK_LENGTH: f32 = 0.0014;
/// 门襟自由间距（米）。
pub const PLACKET_GAP: f32 = 0.0034;
/// 门襟受压压实下限间距（米）。
pub const COMPRESSED_GAP: f32 = 0.0010;
/// 纽扣厚度（米）。
pub const BUTTON_THICKNESS: f32 = 0.0022;
/// 扣眼竖槽半长（米）。
pub const DEFAULT_SLOT_HALF: f32 = 0.0055;
/// 扣脚在扣眼圆孔内可移动的净半径（`SLOT_RADIUS - SHANK_RADIUS = 0.0016 - 0.0007`）。
pub const DEFAULT_SLOT_CLEARANCE: f32 = 0.0009;
/// 解扣拨开力持续子步数（`round(0.4 / (1/600)) = 240`）。
pub const RELEASE_STEPS: u32 = 240;
/// 解扣拨开力大小（牛）。
pub const RELEASE_FORCE: f32 = 0.045;
/// 缝线处抗弯刚度倍数。
pub const SEAM_STIFFNESS: f32 = 4.0;
/// 熨死折痕处抗弯刚度倍数。
pub const FOLD_STIFFNESS: f32 = 8.0;
/// 熨死折痕处屈服角倍数。
pub const FOLD_YIELD: f32 = 20.0;
/// 单颗纽扣质量（千克）。
pub const BUTTON_MASS: f32 = 0.00016;
/// 边界边无对角顶点的哨兵索引。
pub const NO_VERTEX: u32 = 0xFFFF_FFFF;

const GRIP_PRESSURE: f32 = 3000.0;
const MESH_SHARE: f32 = 0.45;
const CREASE_ROUND: f32 = 0.80;
const CREASE_SHARP: f32 = 0.12;
const SHARP_RIGIDITY: f32 = 4.0;
const NO_FLOOR: f32 = -1000.0;

const GRID_TABLE_SIZE: usize = 16384;
const GRID_HEADERS: usize = 2 * GRID_TABLE_SIZE;
const SEARCH_LANES: usize = 4;
const MIN_CONTACTS: usize = 1 << 17;
const MIN_CROSSINGS: usize = 1 << 12;

const PUSHES: usize = 8;
const TOGETHER: usize = 4;
const TOGETHER_FIRST: usize = 16;
const SLEEVE_PASSES: usize = 6;

const EDGE_EDGE_BIT: u32 = 0x8000_0000;
const PARALLEL_SIN: f32 = 0.05;
const FOLDED_RATIO: f32 = 0.85;
const FLAG_CROWDED: u32 = 1;
const FLAG_TANGLED: u32 = 2;
const FLAG_TOUCHED: u32 = 4;

const FIXED_POS: f32 = 1.0e8;
const FIXED_SPEED: f32 = 1.0e5;
const FREE_BOUND: u32 = 0xFFFF_FFFF;
const SHARE_GAP: f32 = 0.9;
const DRIFT_RATIO: f32 = 0.2;
const GRAZING_SIN: f32 = 0.2;

/// 计算给定帧时长 `dt` 对应的整数子步数（`1..=MAX_SUBSTEPS`）。
#[inline]
pub fn compute_substeps(dt: f32) -> u32 {
    (dt / SUBSTEP_DT).round().clamp(1.0, MAX_SUBSTEPS as f32) as u32
}

/// 给出 `dt` 秒时 `step` 实际模拟的整数子步总时长（对齐 `clothTime.ts:stepDuration`）。
#[inline]
pub fn step_duration(dt: f32) -> f32 {
    compute_substeps(dt) as f32 * SUBSTEP_DT
}

/// 计算每子步线性空气阻尼保留比例（对齐 `ClothSolver.ts`: `max(0, 1 - damping * h)`）。
#[inline]
pub fn compute_drag(damping: f32, h: f32) -> f32 {
    (1.0 - damping * h).max(0.0)
}

/// 根据面料 `sharpness` 换算弯曲柔度缩放与屈服角（与 HandRef `ClothSolver.ts` 一致）。
#[inline]
pub fn compute_bend_params(rigidity: f32, sharpness: f32, h: f32) -> (f32, f32) {
    let s = sharpness.clamp(0.0, 1.0);
    let crease = CREASE_ROUND * (CREASE_SHARP / CREASE_ROUND).powf(s);
    let rigid_mult = SHARP_RIGIDITY.powf(s);
    let bend_scale = 1.0 / ((rigidity * rigid_mult).max(1e-8) * h * h);
    (bend_scale, crease)
}

// ============================================================================
// 2. 1:1 布料拓扑与机织单元构建器（clothTopology.ts）
// ============================================================================

/// 机织面料的纬向、经向抗拉刚度与剪切模量（牛/米，对应 `garments.ts` `Weave`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaveSpec {
    pub weft: f32,
    pub warp: f32,
    pub shear: f32,
}

/// 1:1 面料物理参数定义（支持机织正交各向异性 `weave` 与针织/沿边拉伸 `stretch_compliance`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothFabricSpec {
    pub density: f32,
    /// 沿边拉伸柔度（米/牛）；当 `weave` 为 `Some` 时忽略沿边拉伸，改用机织三角形单元求解。
    pub stretch_compliance: Option<f32>,
    /// 机织经纬与剪切刚度（存在时启用 `solveWeave`）。
    pub weave: Option<WeaveSpec>,
    /// 经向相对纬向的受压柔度倍率（如西裤精纺羊毛为 `12.5`，普通面料为 `1.0`）。
    pub warp_compression: f32,
    /// 基础受压柔度（默认 `COMPRESSION_COMPLIANCE = 0.40`）。
    pub compression_compliance: f32,
    pub rigidity: f32,
    pub sharpness: f32,
    pub thickness: f32,
    pub friction: f32,
    pub damping: f32,
}

impl Default for ClothFabricSpec {
    fn default() -> Self {
        Self {
            density: 0.13,
            stretch_compliance: None,
            weave: Some(WeaveSpec {
                weft: 900.0,
                warp: 1400.0,
                shear: 85.0,
            }),
            warp_compression: 1.0,
            compression_compliance: COMPRESSION_COMPLIANCE,
            rigidity: 4.5e-5,
            sharpness: 0.72,
            thickness: 0.0012,
            friction: 0.30,
            damping: 1.2,
        }
    }
}

/// 1:1 门襟纽扣扣合与解扣拨开几何对（对应 `placket.ts` `Fastener`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothFastener {
    pub button: u32,
    pub center: u32,
    pub minus: u32,
    pub plus: u32,
    pub below: u32,
    pub above: u32,
    pub button_edge: u32,
    pub eye_edge: u32,
    pub slot_half: f32,
    pub slot_radius: f32,
}

impl ClothFastener {
    #[allow(clippy::too_many_arguments)]
    pub fn standard(
        button: u32,
        center: u32,
        minus: u32,
        plus: u32,
        below: u32,
        above: u32,
        button_edge: u32,
        eye_edge: u32,
    ) -> Self {
        Self {
            button,
            center,
            minus,
            plus,
            below,
            above,
            button_edge,
            eye_edge,
            slot_half: DEFAULT_SLOT_HALF,
            slot_radius: DEFAULT_SLOT_CLEARANCE,
        }
    }

    pub fn to_button_closure(&self, button_index: usize) -> ButtonClosure {
        ButtonClosure {
            button_v: self.button,
            eye_v: self.center,
            left_v: self.minus,
            right_v: self.plus,
            down_v: self.below,
            up_v: self.above,
            slot_half: self.slot_half,
            slot_radius: self.slot_radius,
            button_index,
        }
    }
}

/// 含两侧对角顶点的完整边拓扑（同时服务于沿边拉伸、内阻尼、拖拽张力传递与 Volino 解纠缠）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopologyEdge {
    pub v0: u32,
    pub v1: u32,
    pub opp0: u32,
    pub opp1: u32,
    pub rest_len: f32,
    pub inv_mass0: f32,
    pub inv_mass1: f32,
    pub stiffness: f32,
}

/// 机织正交各向异性三角形单元（对应 `weave.wgsl` `Element`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaveElement {
    pub ids: [u32; 3],
    pub du: [f32; 3],
    pub dv: [f32; 3],
    /// `[alpha_weft, alpha_warp, alpha_shear, alpha_compression]`（基于 `SUBSTEP_DT` 预缩放）。
    pub alpha: [f32; 4],
}

/// 1:1 布料约束拓扑构建输入（对齐 `clothTopology.ts` `ClothPattern` + `ClothSolver.ts` `ClothInput`）。
pub struct ClothTopologyInput<'a> {
    pub index: &'a [u32],
    pub cut_index: &'a [u32],
    pub cut_uv: &'a [[f32; 2]],
    /// 腰头横向收拢倍率（按 `cut_uv` 顶点下标，`1.0` 为不收拢；无需收拢时直接传 `&[]`）。
    pub gather: &'a [f32],
    pub tri_stiffness: &'a [f32],
    pub folds: &'a [(u32, u32, f32)],
    pub cuff: &'a [bool],
    pub pinned: &'a [bool],
    pub fasteners: &'a [ClothFastener],
    pub open_buttons: &'a [u32],
    pub overlap: &'a [u32],
    pub positions: &'a [[f32; 3]],
    pub collar_start: usize,
    pub leash: &'a [f32],
    pub backstop: &'a [f32],
    pub grounded: bool,
    pub fabric: ClothFabricSpec,
}

/// 类型别名，便于外部模块按 `ClothTopologySpec` 引用。
pub type ClothTopologySpec<'a> = ClothTopologyInput<'a>;

/// 1:1 构建完成的布料约束拓扑（可直接初始化 `CpuClothSolver` 与 `UnifiedClothSolver`）。
#[derive(Debug, Clone)]
pub struct BuiltClothTopology {
    pub positions: Vec<[f32; 3]>,
    pub faces: Vec<[u32; 3]>,
    pub inv_mass: Vec<f32>,
    pub pinned: Vec<bool>,
    pub cuff: Vec<bool>,
    pub leash: Vec<f32>,
    pub backstop: Vec<f32>,
    pub collar_start: usize,
    pub grounded: bool,
    pub fabric: ClothFabricSpec,
    pub self_distance: f32,
    pub edges: Vec<TopologyEdge>,
    pub edge_groups: Vec<ConstraintGroup>,
    pub hinges: Vec<HingeConstraint>,
    pub hinge_groups: Vec<ConstraintGroup>,
    pub weave_elements: Vec<WeaveElement>,
    pub weave_groups: Vec<ConstraintGroup>,
    pub fasteners: Vec<ClothFastener>,
    pub open_buttons: Vec<u32>,
    pub overlap: Vec<u32>,
    /// `xyz` 为版型初始三维坐标，`w` 为松弛比（`>= 1`）、叠层门襟标记（`0`）或未扣合纽扣负厚度（`-(BUTTON_THICKNESS + SHANK_LENGTH)`）。
    pub rest_pos: Vec<[f32; 4]>,
}

#[derive(Clone, Copy)]
struct FirstEdgeSeen {
    a: u32,
    b: u32,
    opposite: u32,
    cut_a: u32,
    triangle: usize,
    edge: usize,
}

#[inline]
fn edge_key(a: u32, b: u32) -> u64 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    ((lo as u64) << 32) | (hi as u64)
}

/// 三角形（首个角下标 `t`）在二维裁片上的面积（对齐 `clothTopology.ts:cutArea`）。
#[inline]
fn cut_area(cut_index: &[u32], cut_uv: &[[f32; 2]], t: usize) -> f32 {
    let a = cut_uv[cut_index[t] as usize];
    let b = cut_uv[cut_index[t + 1] as usize];
    let c = cut_uv[cut_index[t + 2] as usize];
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()
}

/// 与 `bend.wgsl` 100% 同号的有向初始二面角（对齐 `clothTopology.ts:foldAngle`）。
#[inline]
pub fn fold_angle(positions: &[[f32; 3]], a: u32, b: u32, p: u32, r: u32) -> f32 {
    let pa = Vec3::from_array(positions[a as usize]);
    let pb = Vec3::from_array(positions[b as usize]);
    let pp = Vec3::from_array(positions[p as usize]);
    let pr = Vec3::from_array(positions[r as usize]);
    let edge = (pb - pa).normalize_or_zero();
    let first = edge.cross(pp - pa).normalize_or_zero();
    let second = (pr - pa).cross(edge).normalize_or_zero();
    second
        .cross(first)
        .dot(edge)
        .atan2(first.dot(second).clamp(-1.0, 1.0))
}

/// 贪心图着色独立分组（对齐 `clothTopology.ts:independentGroups`）。
/// 固定点不会移动，共用固定点不算冲突；全部顶点均固定的约束排在末尾且不归入任何执行组。
pub fn independent_groups(
    vertices: &[u32],
    arity: usize,
    pinned: &[bool],
) -> (Vec<usize>, Vec<ConstraintGroup>) {
    let mut used = vec![0u128; pinned.len()];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut idle: Vec<usize> = Vec::new();
    let count = vertices.len() / arity;

    for c in 0..count {
        let slice = &vertices[c * arity..(c + 1) * arity];
        let mut free_buf = [0usize; 4];
        let mut free_len = 0usize;
        for &v in slice {
            let vi = v as usize;
            if vi < pinned.len() && !pinned[vi] {
                free_buf[free_len] = vi;
                free_len += 1;
            }
        }
        if free_len == 0 {
            idle.push(c);
            continue;
        }
        let mut taken = 0u128;
        for &vi in &free_buf[..free_len] {
            taken |= used[vi];
        }
        let group = if taken == u128::MAX {
            127usize
        } else {
            (!taken).trailing_zeros() as usize
        };
        let bit = 1u128 << group;
        for &vi in &free_buf[..free_len] {
            used[vi] |= bit;
        }
        if members.len() <= group {
            members.resize_with(group + 1, Vec::new);
        }
        members[group].push(c);
    }

    let mut start = 0usize;
    let mut groups = Vec::with_capacity(members.len());
    let mut order = Vec::with_capacity(count);
    for bucket in members {
        let len = bucket.len();
        groups.push(ConstraintGroup { start, count: len });
        start += len;
        order.extend(bucket);
    }
    order.extend(idle);
    (order, groups)
}

/// 1:1 构建布料边、铰链、机织三角形单元、逆质量与自碰撞静止参考数据（对齐 `clothTopology.ts` & `ClothSolver.ts`）。
pub fn build_cloth_topology(input: &ClothTopologyInput<'_>) -> BuiltClothTopology {
    assert_eq!(input.index.len() % 3, 0, "三角形 index 长度必须为 3 的倍数");
    assert_eq!(
        input.index.len(),
        input.cut_index.len(),
        "index 与 cut_index 长度必须一致"
    );
    let n = input.positions.len();
    assert_eq!(input.pinned.len(), n, "pinned 长度必须等于顶点数");

    let woven = input.fabric.weave.is_some();
    let warp_compression = if input.fabric.warp_compression > 0.0 {
        input.fabric.warp_compression
    } else {
        1.0
    };

    // 1. 顶点逆质量（翻领双层面料质量加倍，纽扣钉扣点叠加 BUTTON_MASS）
    let mut mass = vec![0.0f32; n];
    let face_count = input.index.len() / 3;
    let mut faces = Vec::with_capacity(face_count);
    for face in 0..face_count {
        let t = face * 3;
        let i0 = input.index[t];
        let i1 = input.index[t + 1];
        let i2 = input.index[t + 2];
        faces.push([i0, i1, i2]);
        let layers = if (i0.max(i1).max(i2) as usize) >= input.collar_start {
            2.0
        } else {
            1.0
        };
        let share =
            (cut_area(input.cut_index, input.cut_uv, t) * input.fabric.density * layers) / 3.0;
        mass[i0 as usize] += share;
        mass[i1 as usize] += share;
        mass[i2 as usize] += share;
    }
    for f in input.fasteners {
        if (f.button as usize) < n {
            mass[f.button as usize] += BUTTON_MASS;
        }
    }
    let inv_mass: Vec<f32> = mass
        .iter()
        .enumerate()
        .map(|(i, &m)| {
            if input.pinned[i] || m <= 1e-12 {
                0.0
            } else {
                1.0 / m
            }
        })
        .collect();

    // 2. 边与内部铰链提取
    let mut pressed: HashMap<u64, f32> = HashMap::with_capacity(input.folds.len());
    for &(a, b, angle) in input.folds {
        pressed.insert(edge_key(a, b), angle);
    }

    let mut first: HashMap<u64, FirstEdgeSeen> = HashMap::with_capacity(face_count * 2);
    let mut raw_pairs: Vec<u32> = Vec::with_capacity(face_count * 4);
    let mut raw_lengths: Vec<f32> = Vec::with_capacity(face_count * 2);
    let mut raw_resistances: Vec<f32> = Vec::with_capacity(face_count * 2);
    let mut raw_opposites: Vec<[u32; 2]> = Vec::with_capacity(face_count * 2);

    let mut raw_hinge_verts: Vec<u32> = Vec::with_capacity(face_count * 6);
    let mut raw_hinges: Vec<HingeConstraint> = Vec::with_capacity(face_count * 2);

    for face in 0..face_count {
        let t = face * 3;
        let tri_stiff = input
            .tri_stiffness
            .get(face)
            .copied()
            .unwrap_or(1.0)
            .max(1e-6);
        for k in 0..3 {
            let i = t + k;
            let j = t + ((k + 1) % 3);
            let a = input.index[i];
            let b = input.index[j];
            let opposite = input.index[t + ((k + 2) % 3)];
            let cut_a = input.cut_index[i] as usize;
            let cut_b = input.cut_index[j] as usize;
            let ga = input.gather.get(cut_a).copied().unwrap_or(1.0);
            let gb = input.gather.get(cut_b).copied().unwrap_or(1.0);
            let du = (input.cut_uv[cut_a][0] - input.cut_uv[cut_b][0]) * ((ga + gb) * 0.5);
            let dv = input.cut_uv[cut_a][1] - input.cut_uv[cut_b][1];
            let length = du.hypot(dv);
            let compression = if (warp_compression - 1.0).abs() <= 1e-6 || length <= 1e-12 {
                1.0
            } else {
                let r = dv / length;
                1.0 + (warp_compression - 1.0) * r * r
            };
            let resistance = tri_stiff / compression;
            let key = edge_key(a, b);
            let Some(seen) = first.get(&key).copied() else {
                let edge_idx = raw_lengths.len();
                first.insert(
                    key,
                    FirstEdgeSeen {
                        a,
                        b,
                        opposite,
                        cut_a: cut_a as u32,
                        triangle: t,
                        edge: edge_idx,
                    },
                );
                raw_pairs.push(a);
                raw_pairs.push(b);
                raw_lengths.push(length);
                raw_resistances.push(resistance);
                raw_opposites.push([opposite, NO_VERTEX]);
                continue;
            };

            let seam = seen.cut_a != cut_b as u32;
            let rest = (raw_lengths[seen.edge] + length) * 0.5;
            raw_lengths[seen.edge] = rest;
            raw_opposites[seen.edge][1] = opposite;
            raw_resistances[seen.edge] = (raw_resistances[seen.edge] + resistance) * 0.5;

            let left = input
                .tri_stiffness
                .get(seen.triangle / 3)
                .copied()
                .unwrap_or(1.0)
                .max(1e-6);
            let right = tri_stiff;
            let area_l = cut_area(input.cut_index, input.cut_uv, seen.triangle);
            let area_r = cut_area(input.cut_index, input.cut_uv, t);
            let lined = if woven {
                let denom = area_l / left + area_r / right;
                if denom > 1e-12 {
                    (area_l + area_r) / denom
                } else {
                    (left + right) * 0.5
                }
            } else {
                (left + right) * 0.5
            };

            let shaped = (seen.a.max(seen.b).max(seen.opposite).max(opposite) as usize)
                >= input.collar_start;
            let fold = pressed.get(&key).copied();
            // JS `fold ? FOLD_STIFFNESS : ...` 中 `fold === 0` 为假值且 `fold !== undefined` 使 `sewn = false`
            let fold_nonzero = matches!(fold, Some(ang) if ang != 0.0);
            let sewn =
                seam && (!woven || (left - right).abs() <= 1e-6) && !shaped && fold.is_none();
            let factor = lined
                * if fold_nonzero {
                    FOLD_STIFFNESS
                } else if sewn {
                    SEAM_STIFFNESS
                } else {
                    1.0
                };
            let compliance_ratio =
                (area_l + area_r) / (3.0 * (rest * rest).max(1e-12) * factor.max(1e-6));
            let yield_mult = lined * if fold_nonzero { FOLD_YIELD } else { 1.0 };
            let rest_angle = if shaped {
                fold_angle(input.positions, seen.a, seen.b, seen.opposite, opposite)
            } else {
                -fold.unwrap_or(0.0)
            };

            raw_hinge_verts.extend_from_slice(&[seen.a, seen.b, seen.opposite, opposite]);
            raw_hinges.push(HingeConstraint {
                e0: seen.a,
                e1: seen.b,
                w0: seen.opposite,
                w1: opposite,
                compliance_ratio,
                yield_mult,
                rest_angle,
            });
        }
    }

    let (edge_order, edge_groups) = independent_groups(&raw_pairs, 2, input.pinned);
    let edges: Vec<TopologyEdge> = edge_order
        .iter()
        .map(|&idx| {
            let v0 = raw_pairs[idx * 2];
            let v1 = raw_pairs[idx * 2 + 1];
            let opp = raw_opposites[idx];
            TopologyEdge {
                v0,
                v1,
                opp0: opp[0],
                opp1: opp[1],
                rest_len: raw_lengths[idx],
                inv_mass0: inv_mass[v0 as usize],
                inv_mass1: inv_mass[v1 as usize],
                stiffness: raw_resistances[idx],
            }
        })
        .collect();

    let (hinge_order, hinge_groups) = independent_groups(&raw_hinge_verts, 4, input.pinned);
    let hinges: Vec<HingeConstraint> = hinge_order.iter().map(|&idx| raw_hinges[idx]).collect();

    // 3. 机织正交各向异性三角形单元（clothTopology.ts:216-235 & ClothSolver.ts:648）
    let (weave_elements, weave_groups) = if let Some(weave) = input.fabric.weave {
        let comp_weave = input.fabric.compression_compliance / (2.0 * 3.0f32.sqrt());
        let (w_order, w_groups) = independent_groups(input.index, 3, input.pinned);
        let mut elems = Vec::with_capacity(w_order.len());
        for &face in &w_order {
            let t = face * 3;
            let ca = input.cut_index[t] as usize;
            let cb = input.cut_index[t + 1] as usize;
            let cc = input.cut_index[t + 2] as usize;
            let ua = input.cut_uv[ca];
            let ub = input.cut_uv[cb];
            let uc = input.cut_uv[cc];
            let u1 = ub[0] - ua[0];
            let v1 = ub[1] - ua[1];
            let u2 = uc[0] - ua[0];
            let v2 = uc[1] - ua[1];
            let det = u1 * v2 - u2 * v1;
            let safe_det = if det.abs() < 1e-12 {
                if det >= 0.0 { 1e-12 } else { -1e-12 }
            } else {
                det
            };
            let scale = 2.0 / (safe_det.abs() * SUBSTEP_DT * SUBSTEP_DT);
            let stiff = input
                .tri_stiffness
                .get(face)
                .copied()
                .unwrap_or(1.0)
                .max(1e-6);
            elems.push(WeaveElement {
                ids: [input.index[t], input.index[t + 1], input.index[t + 2]],
                du: [(v1 - v2) / safe_det, v2 / safe_det, -v1 / safe_det],
                dv: [(u2 - u1) / safe_det, -u2 / safe_det, u1 / safe_det],
                alpha: [
                    scale / weave.weft.max(1e-6),
                    scale / weave.warp.max(1e-6),
                    scale / weave.shear.max(1e-6),
                    scale * comp_weave / stiff,
                ],
            });
        }
        (elems, w_groups)
    } else {
        (Vec::new(), Vec::new())
    };

    // 4. 自碰撞保持间距与版型静止松弛比/叠层标记（ClothSolver.ts:192-193, 571-579）
    let mean_edge = if edges.is_empty() {
        0.01
    } else {
        edges.iter().map(|e| e.rest_len).sum::<f32>() / edges.len() as f32
    };
    let self_distance = (2.0 * input.fabric.thickness).min(MESH_SHARE * mean_edge);

    let rest_pos = build_rest_pos_array(input.positions, &edges, input.overlap, input.open_buttons);

    let leash = if input.leash.len() == n {
        input.leash.to_vec()
    } else {
        vec![0.0; n]
    };
    let backstop = if input.backstop.len() == n {
        input.backstop.to_vec()
    } else {
        vec![100.0; n]
    };
    let cuff = if input.cuff.len() == n {
        input.cuff.to_vec()
    } else {
        vec![false; n]
    };

    BuiltClothTopology {
        positions: input.positions.to_vec(),
        faces,
        inv_mass,
        pinned: input.pinned.to_vec(),
        cuff,
        leash,
        backstop,
        collar_start: input.collar_start,
        grounded: input.grounded,
        fabric: input.fabric,
        self_distance,
        edges,
        edge_groups,
        hinges,
        hinge_groups,
        weave_elements,
        weave_groups,
        fasteners: input.fasteners.to_vec(),
        open_buttons: input.open_buttons.to_vec(),
        overlap: input.overlap.to_vec(),
        rest_pos,
    }
}

pub(crate) fn build_rest_pos_array(
    positions: &[[f32; 3]],
    edges: &[TopologyEdge],
    overlap: &[u32],
    open_buttons: &[u32],
) -> Vec<[f32; 4]> {
    let n = positions.len();
    let mut rest_pos: Vec<[f32; 4]> = positions.iter().map(|&p| [p[0], p[1], p[2], 1.0]).collect();
    for e in edges {
        let a = e.v0 as usize;
        let b = e.v1 as usize;
        if a < n && b < n {
            let d = Vec3::from_array(positions[a]).distance(Vec3::from_array(positions[b]));
            if d > 1e-9 {
                let longer = e.rest_len / d;
                rest_pos[a][3] = rest_pos[a][3].max(longer);
                rest_pos[b][3] = rest_pos[b][3].max(longer);
            }
        }
    }
    for &v in overlap {
        let vi = v as usize;
        if vi < n {
            rest_pos[vi][3] = 0.0;
        }
    }
    let open_h = -(BUTTON_THICKNESS + SHANK_LENGTH);
    for &v in open_buttons {
        let vi = v as usize;
        if vi < n {
            rest_pos[vi][3] = open_h;
        }
    }
    rest_pos
}

/// 从旧版 `ClothPattern` 提取三角形对角顶点与门襟叠层顶点，使既有 `GarmentSession` 同样受益于连续自碰撞。
pub(crate) fn extract_legacy_edges_and_overlap(
    pattern: &ClothPattern,
) -> (Vec<[u32; 3]>, Vec<TopologyEdge>, Vec<u32>) {
    let face_count = pattern.indices.len() / 3;
    let mut faces = Vec::with_capacity(face_count);
    let mut opp_map: HashMap<u64, [u32; 2]> = HashMap::with_capacity(pattern.edges.len());
    for face in 0..face_count {
        let t = face * 3;
        let tri = [
            pattern.indices[t],
            pattern.indices[t + 1],
            pattern.indices[t + 2],
        ];
        faces.push(tri);
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let opp = tri[(k + 2) % 3];
            let key = edge_key(a, b);
            opp_map
                .entry(key)
                .and_modify(|slot| {
                    if slot[1] == NO_VERTEX {
                        slot[1] = opp;
                    }
                })
                .or_insert([opp, NO_VERTEX]);
        }
    }
    let edges: Vec<TopologyEdge> = pattern
        .edges
        .iter()
        .map(|e| {
            let opp = opp_map
                .get(&edge_key(e.v0, e.v1))
                .copied()
                .unwrap_or([NO_VERTEX, NO_VERTEX]);
            TopologyEdge {
                v0: e.v0,
                v1: e.v1,
                opp0: opp[0],
                opp1: opp[1],
                rest_len: e.rest_len,
                inv_mass0: e.inv_mass0,
                inv_mass1: e.inv_mass1,
                stiffness: e.stiffness,
            }
        })
        .collect();

    let mut overlap_set: HashSet<u32> = HashSet::new();
    for c in &pattern.all_closures {
        overlap_set.extend([c.button_v, c.eye_v, c.left_v, c.right_v, c.down_v, c.up_v]);
    }
    let mut overlap: Vec<u32> = overlap_set.into_iter().collect();
    overlap.sort_unstable();
    (faces, edges, overlap)
}

// ============================================================================
// 3. BodyContacts 连续切平面接触 + lead 法向扫掠补偿 + 地面/凳面 support
// ============================================================================

/// 每帧每个顶点附近的人台切平面与连续碰撞扫描位移（与 `GpuClothPlane` 同构）。
#[derive(Debug, Clone, Copy, Default)]
pub struct BodyContactPlane {
    pub normal: [f32; 3],
    pub offset: f32,
    pub sweep: [f32; 3],
    pub active: bool,
    /// 该点本帧接触的人台基本形掩码（供 `ClothSurface::update` 细分防穿模使用）。
    pub mask: u32,
}

/// 1:1 复刻 `BodyContacts.ts`：管理各点接触掩码、切平面与人台顶布法向扫掠补偿 `lead`。
#[derive(Debug, Clone)]
pub struct BodyContacts {
    pinned: Vec<bool>,
    thickness: f32,
    push: f32,
    pub touched: Vec<u32>,
    pub planes: Vec<BodyContactPlane>,
}

impl BodyContacts {
    pub fn new(pinned: &[bool], thickness: f32, self_distance: f32) -> Self {
        let n = pinned.len();
        Self {
            pinned: pinned.to_vec(),
            thickness,
            push: self_distance,
            touched: vec![0; n],
            planes: vec![BodyContactPlane::default(); n],
        }
    }

    /// 找出本帧（`dt` 秒）可能碰到人台的点并生成线性扫掠切平面（对齐 `BodyContacts.find`）。
    pub fn find(
        &mut self,
        body: &BodyShape,
        positions: &[[f32; 3]],
        velocities: &[[f32; 3]],
        dt: f32,
        grip_speed: f32,
    ) {
        self.planes = compute_body_contact_planes_with_grip(
            body,
            positions,
            velocities,
            &self.pinned,
            self.thickness,
            self.push,
            dt,
            grip_speed,
        );
        for (dst, pl) in self.touched.iter_mut().zip(self.planes.iter()) {
            *dst = pl.mask;
        }
    }

    /// 将人台顶布移动量合入**整帧**携带位移 `carried_frame`（对齐 `BodyContacts.lead`）。
    pub fn lead(&self, carried_frame: &mut [[f32; 3]]) {
        for (i, pl) in self.planes.iter().enumerate() {
            if !pl.active || i >= carried_frame.len() {
                continue;
            }
            let n = Vec3::from_array(pl.normal);
            let sw = Vec3::from_array(pl.sweep);
            let c = Vec3::from_array(carried_frame[i]);
            let short = (sw - c).dot(n);
            if short > 0.0 {
                carried_frame[i] = (c + n * short).to_array();
            }
        }
    }

    /// 将人台顶布移动量合入**每子步**携带位移 `carried_sub`。
    pub fn lead_per_substep(&self, carried_sub: &mut [[f32; 3]], substeps: u32) {
        lead_carried_per_substep(&self.planes, carried_sub, substeps);
    }
}

/// 计算每帧所有自由顶点的人台切平面接触（保留 7 参数向后兼容签名）。
pub fn compute_body_contact_planes(
    body: &BodyShape,
    positions: &[[f32; 3]],
    velocities: &[[f32; 3]],
    pinned: &[bool],
    thickness: f32,
    self_distance: f32,
    dt: f32,
) -> Vec<BodyContactPlane> {
    compute_body_contact_planes_with_grip(
        body,
        positions,
        velocities,
        pinned,
        thickness,
        self_distance,
        dt,
        0.0,
    )
}

/// 计算每帧所有自由顶点的人台切平面接触（支持拽布预留速度 `grip_speed`，1:1 对齐 `BodyContacts.ts`）。
#[allow(clippy::too_many_arguments)]
pub fn compute_body_contact_planes_with_grip(
    body: &BodyShape,
    positions: &[[f32; 3]],
    velocities: &[[f32; 3]],
    pinned: &[bool],
    thickness: f32,
    self_distance: f32,
    dt: f32,
    grip_speed: f32,
) -> Vec<BodyContactPlane> {
    let n = positions.len();
    let stationary = body.stationary();
    let reach = thickness + 0.04;

    let compute_one = |i: usize| -> BodyContactPlane {
        if i < pinned.len() && pinned[i] {
            return BodyContactPlane::default();
        }
        let p = Vec3::from_array(positions[i]);
        let start = if stationary {
            p
        } else {
            match body.carry(p, reach) {
                Some(c) => c,
                None => return BodyContactPlane::default(),
            }
        };
        let (mask, d) = body.sample(start, reach);
        if mask == 0 {
            return BodyContactPlane::default();
        }
        let speed = Vec3::from_array(velocities[i]).length().max(grip_speed);
        if d - thickness > body.moved(mask) + speed * dt + self_distance + CONTACT_SLACK {
            return BodyContactPlane::default();
        }
        let normal = body.normal(start, mask);
        if normal.length_squared() < 1e-6 {
            return BodyContactPlane::default();
        }
        let sweep = start - p;
        BodyContactPlane {
            normal: normal.to_array(),
            offset: d - normal.dot(start),
            sweep: sweep.to_array(),
            active: true,
            mask,
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        (0..n).into_par_iter().map(compute_one).collect()
    }
    #[cfg(target_family = "wasm")]
    {
        (0..n).map(compute_one).collect()
    }
}

/// 将人台切平面的法向扫掠位移补入每子步 `carried_sub`（幂等，对齐 `BodyContacts.lead`）。
pub fn lead_carried_per_substep(
    planes: &[BodyContactPlane],
    carried_sub: &mut [[f32; 3]],
    substeps: u32,
) {
    let inv_sub = 1.0 / substeps.max(1) as f32;
    for (i, pl) in planes.iter().enumerate() {
        if !pl.active || i >= carried_sub.len() {
            continue;
        }
        let n = Vec3::from_array(pl.normal);
        let sw_sub = Vec3::from_array(pl.sweep) * inv_sub;
        let c = Vec3::from_array(carried_sub[i]);
        let short = (sw_sub - c).dot(n);
        if short > 0.0 {
            carried_sub[i] = (c + n * short).to_array();
        }
    }
}

/// 为地面与圆凳/坐板上方 `SUPPORT_RANGE = 0.09 m` 过渡区内的布层连续分配向上支撑预计位移
/// （1:1 对齐 `ClothSolver.ts:support`）。
pub fn support_carried_per_substep(
    positions: &[[f32; 3]],
    carried_sub: &mut [[f32; 3]],
    substeps: u32,
    thickness: f32,
    stool_prev: f32,
    stool_rise: f32,
    has_board: bool,
) {
    let sub_f = substeps.max(1) as f32;
    let inv_sub = 1.0 / sub_f;
    for (p, c) in positions.iter().zip(carried_sub.iter_mut()) {
        let y = p[1] - thickness;
        let dy = c[1] * sub_f;
        if y > stool_prev + SUPPORT_RANGE || dy >= stool_rise.max(0.0) {
            continue;
        }
        let gap = (y - stool_prev)
            .abs()
            .max(outside_seat(p[0], p[2], has_board));
        let ground = (-dy).max(0.0) * (1.0 - y.max(0.0) / SUPPORT_RANGE).max(0.0);
        let seat = (stool_rise - dy).max(0.0) * (1.0 - gap / SUPPORT_RANGE).max(0.0);
        c[1] += ground.max(seat) * inv_sub;
    }
}

// ============================================================================
// 4. 每帧动态输入与站姿快照结构
// ============================================================================

/// 每帧动态输入（所有后端共用，保持既有字段签名 100% 向后兼容）。
pub struct ClothStepInput<'a> {
    pub dt: f32,
    pub substeps: u32,
    pub anchors: &'a [[f32; 3]],
    pub anchor_normals: &'a [[f32; 3]],
    pub carried: &'a [[f32; 3]],
    pub slides: &'a [[f32; 3]],
    pub push: &'a [[f32; 3]],
    pub planes: &'a [BodyContactPlane],
    pub active_closures: &'a [ButtonClosure],
    pub grip: Option<&'a ClothDrag>,
    pub stool_from: f32,
    pub stool_to: f32,
    pub has_board: bool,
    pub has_floor: bool,
    pub self_collision: bool,
}

/// 穿衣完成后的站姿快照（对齐 `ClothSolver.ts:saveStanding`）。
#[derive(Debug, Clone)]
pub struct ClothStateSnapshot {
    pub positions: Vec<[f32; 3]>,
    pub release_step: u32,
    pub stool: f32,
}

/// 静止收敛检测器（对应 HandRef `RestDetector.ts`）。
#[derive(Debug, Clone)]
pub struct RestDetector {
    checkpoint: Option<Vec<[f32; 3]>>,
    frames_since_check: u32,
    awake_frames: u32,
    pub asleep: bool,
}

impl Default for RestDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl RestDetector {
    pub const WINDOW: u32 = 30;
    pub const DRIFT_THRESHOLD: f32 = 1e-3;
    pub const MAX_AWAKE: u32 = 150;

    pub fn new() -> Self {
        Self {
            checkpoint: None,
            frames_since_check: 0,
            awake_frames: 0,
            asleep: false,
        }
    }

    pub fn wake(&mut self) {
        self.asleep = false;
        self.checkpoint = None;
        self.frames_since_check = 0;
        self.awake_frames = 0;
    }

    pub fn observe(&mut self, positions: &[[f32; 3]]) {
        self.awake_frames += 1;
        if self.awake_frames >= Self::MAX_AWAKE {
            self.asleep = true;
        }
        self.frames_since_check += 1;
        if self.frames_since_check < Self::WINDOW && self.checkpoint.is_some() {
            return;
        }
        self.frames_since_check = 0;
        if let Some(ref mut cp) = self.checkpoint {
            let mut max_drift = 0.0f32;
            for (p, c) in positions.iter().zip(cp.iter()) {
                max_drift = max_drift
                    .max((p[0] - c[0]).abs())
                    .max((p[1] - c[1]).abs())
                    .max((p[2] - c[2]).abs());
            }
            if max_drift < Self::DRIFT_THRESHOLD {
                self.asleep = true;
            }
            cp.copy_from_slice(positions);
        } else {
            self.checkpoint = Some(positions.to_vec());
        }
    }
}

// ============================================================================
// 5. 1:1 Rayon CPU XPBD 布料物理求解器
// ============================================================================

#[derive(Clone, Copy, Default)]
struct MoveVec {
    led: Vec3,
    own: Vec3,
}

#[derive(Clone, Copy)]
struct RuntimeWeaveElem {
    ids: [u32; 3],
    du: [f32; 3],
    dv: [f32; 3],
    alpha: [f32; 4],
    lambda: [f32; 3],
}

#[derive(Clone, Copy, Default)]
struct GapResult {
    normal: Vec3,
    distance: f32,
    weight: Vec4,
    valid: bool,
}

#[derive(Clone, Copy, Default)]
struct HitResult {
    normal: Vec3,
    s: f32,
    weight: Vec3,
    valid: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriveMode {
    Grab,
    Lift,
}

/// Rayon 多线程 CPU XPBD 布料物理求解器（1:1 对齐 `ClothSolver.ts` + 10 个 `.wgsl` 着色器）。
pub struct CpuClothSolver {
    pub positions: Vec<[f32; 3]>,
    pub prev_positions: Vec<[f32; 3]>,
    pub velocities: Vec<[f32; 3]>,

    inv_mass: Vec<f32>,
    leash: Vec<f32>,
    backstop: Vec<f32>,
    collar_start: usize,
    grounded: bool,

    faces: Vec<[u32; 3]>,
    edges: Vec<TopologyEdge>,
    edge_groups: Vec<(usize, usize)>,
    hinges: Vec<HingeConstraint>,
    hinge_groups: Vec<(usize, usize)>,
    weave_elems: Vec<RuntimeWeaveElem>,
    weave_groups: Vec<(usize, usize)>,

    /// 全部纽扣定义（用于动态切换解扣时重算 `open_pulls`、`active_fastener_closures` 与 `rest_pos.w`）。
    fasteners: Vec<ClothFastener>,
    active_fastener_closures: Vec<ButtonClosure>,
    legacy_closures: Vec<ButtonClosure>,
    open_pulls: Vec<[u32; 4]>,
    base_rest_positions: Vec<[f32; 3]>,
    overlap_vertices: Vec<u32>,
    rest_pos: Vec<[f32; 4]>,

    density: f32,
    stretch_compliance: f32,
    compression_compliance: f32,
    warp_compression: f32,
    rigidity: f32,
    sharpness: f32,
    thickness: f32,
    friction: f32,
    damping: f32,
    self_distance: f32,

    release_step: u32,
    stool: f32,
    grip_applied: Vec4,

    // 自碰撞与协同运动状态缓冲（与 GPU 显存缓冲 1:1 对应）
    carried_scratch: Vec<[f32; 3]>,
    led: Vec<[f32; 4]>,
    moves: Vec<MoveVec>,
    searched: Vec<[f32; 3]>,
    balls: Vec<[f32; 4]>,
    grid: Vec<AtomicU32>,
    flags: Vec<AtomicU32>,
    contacts: Vec<[u32; 4]>,
    crossings: Vec<[u32; 2]>,
    counts: [AtomicU32; 2],
    sep_at_start: Vec<f32>,
    gap_at_start: Vec<[f32; 4]>,
    touching: Vec<[f32; 4]>,
    sum: Vec<AtomicI32>,
    bound: Vec<AtomicU32>,

    touched_flags: Vec<bool>,
    touched_masks: Vec<u32>,
}

impl CpuClothSolver {
    /// 从既有 `ClothPattern` 构建求解器（保持 100% 向后兼容）。
    pub fn new(pattern: &ClothPattern) -> Self {
        let (faces, edges, overlap) = extract_legacy_edges_and_overlap(pattern);
        let unbuttoned = pattern.config.unbuttoned;
        let mut open_buttons = Vec::new();
        let mut open_pulls = Vec::new();
        for c in &pattern.all_closures {
            if ((unbuttoned >> c.button_index) & 1) != 0 {
                open_buttons.push(c.button_v);
                open_pulls.push([c.eye_v, c.button_v, c.right_v, c.left_v]);
            }
        }
        let rest_pos =
            build_rest_pos_array(&pattern.rest_positions, &edges, &overlap, &open_buttons);
        let grounded = pattern.half == BodyHalf::Lower;

        Self::init_internal(
            pattern.rest_positions.clone(),
            pattern.inv_mass.clone(),
            pattern.leash.clone(),
            pattern.backstop.clone(),
            pattern.collar_start,
            grounded,
            faces,
            edges,
            pattern
                .edge_groups
                .iter()
                .map(|g| (g.start, g.count))
                .collect(),
            pattern.hinges.clone(),
            pattern
                .hinge_groups
                .iter()
                .map(|g| (g.start, g.count))
                .collect(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            pattern.all_closures.clone(),
            open_pulls,
            overlap,
            rest_pos,
            pattern.fabric.density,
            pattern.fabric.stretch_compliance,
            COMPRESSION_COMPLIANCE.max(pattern.fabric.compression_compliance),
            1.0,
            pattern.fabric.rigidity,
            pattern.fabric.sharpness,
            pattern.fabric.thickness,
            pattern.fabric.friction,
            pattern.fabric.damping,
            pattern.self_distance,
        )
    }

    /// 从 1:1 `BuiltClothTopology` 构建求解器（支持机织 `Weave`、经向受压分解与完整门襟拓扑）。
    pub fn from_built_topology(topo: &BuiltClothTopology) -> Self {
        let open_set: HashSet<u32> = topo.open_buttons.iter().copied().collect();
        let active_fastener_closures: Vec<ButtonClosure> = topo
            .fasteners
            .iter()
            .enumerate()
            .filter(|(_, f)| !open_set.contains(&f.button))
            .map(|(i, f)| f.to_button_closure(i))
            .collect();
        let open_pulls: Vec<[u32; 4]> = topo
            .fasteners
            .iter()
            .filter(|f| open_set.contains(&f.button))
            .map(|f| [f.center, f.button, f.eye_edge, f.button_edge])
            .collect();
        let weave_elems: Vec<RuntimeWeaveElem> = topo
            .weave_elements
            .iter()
            .map(|w| RuntimeWeaveElem {
                ids: w.ids,
                du: w.du,
                dv: w.dv,
                alpha: w.alpha,
                lambda: [0.0; 3],
            })
            .collect();

        Self::init_internal(
            topo.positions.clone(),
            topo.inv_mass.clone(),
            topo.leash.clone(),
            topo.backstop.clone(),
            topo.collar_start,
            topo.grounded,
            topo.faces.clone(),
            topo.edges.clone(),
            topo.edge_groups
                .iter()
                .map(|g| (g.start, g.count))
                .collect(),
            topo.hinges.clone(),
            topo.hinge_groups
                .iter()
                .map(|g| (g.start, g.count))
                .collect(),
            weave_elems,
            topo.weave_groups
                .iter()
                .map(|g| (g.start, g.count))
                .collect(),
            topo.fasteners.clone(),
            active_fastener_closures,
            Vec::new(),
            open_pulls,
            topo.overlap.clone(),
            topo.rest_pos.clone(),
            topo.fabric.density,
            topo.fabric.stretch_compliance.unwrap_or(0.0),
            topo.fabric.compression_compliance,
            if topo.fabric.warp_compression > 0.0 {
                topo.fabric.warp_compression
            } else {
                1.0
            },
            topo.fabric.rigidity,
            topo.fabric.sharpness,
            topo.fabric.thickness,
            topo.fabric.friction,
            topo.fabric.damping,
            topo.self_distance,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn init_internal(
        positions: Vec<[f32; 3]>,
        inv_mass: Vec<f32>,
        leash: Vec<f32>,
        backstop: Vec<f32>,
        collar_start: usize,
        grounded: bool,
        faces: Vec<[u32; 3]>,
        edges: Vec<TopologyEdge>,
        edge_groups: Vec<(usize, usize)>,
        hinges: Vec<HingeConstraint>,
        hinge_groups: Vec<(usize, usize)>,
        weave_elems: Vec<RuntimeWeaveElem>,
        weave_groups: Vec<(usize, usize)>,
        fasteners: Vec<ClothFastener>,
        active_fastener_closures: Vec<ButtonClosure>,
        legacy_closures: Vec<ButtonClosure>,
        open_pulls: Vec<[u32; 4]>,
        overlap_vertices: Vec<u32>,
        rest_pos: Vec<[f32; 4]>,
        density: f32,
        stretch_compliance: f32,
        compression_compliance: f32,
        warp_compression: f32,
        rigidity: f32,
        sharpness: f32,
        thickness: f32,
        friction: f32,
        damping: f32,
        self_distance: f32,
    ) -> Self {
        let n = positions.len();
        let f_cnt = faces.len();
        let e_cnt = edges.len();
        let max_prim = n.max(f_cnt).max(e_cnt).max(1);
        let contact_cap = if grounded {
            MIN_CONTACTS.max(36 * n)
        } else {
            MIN_CONTACTS
        };
        let crossing_cap = MIN_CROSSINGS.max(e_cnt);

        let grid = (0..(GRID_HEADERS + max_prim))
            .map(|_| AtomicU32::new(0))
            .collect();
        let flags = (0..n).map(|_| AtomicU32::new(0)).collect();
        let sum = (0..(n * 4)).map(|_| AtomicI32::new(0)).collect();
        let bound = (0..n).map(|_| AtomicU32::new(FREE_BOUND)).collect();

        Self {
            prev_positions: positions.clone(),
            base_rest_positions: positions.clone(),
            searched: positions.clone(),
            positions,
            velocities: vec![[0.0; 3]; n],
            inv_mass,
            leash,
            backstop,
            collar_start,
            grounded,
            faces,
            edges,
            edge_groups,
            hinges,
            hinge_groups,
            weave_elems,
            weave_groups,
            fasteners,
            active_fastener_closures,
            legacy_closures,
            open_pulls,
            overlap_vertices,
            rest_pos,
            density,
            stretch_compliance,
            compression_compliance,
            warp_compression,
            rigidity,
            sharpness,
            thickness,
            friction,
            damping,
            self_distance,
            release_step: 0,
            stool: 0.0,
            grip_applied: Vec4::ZERO,
            carried_scratch: vec![[0.0; 3]; n],
            led: vec![[0.0; 4]; n],
            moves: vec![MoveVec::default(); n],
            balls: vec![[0.0; 4]; f_cnt.max(e_cnt).max(1)],
            grid,
            flags,
            contacts: vec![[0; 4]; contact_cap],
            crossings: vec![[0; 2]; crossing_cap],
            counts: [AtomicU32::new(0), AtomicU32::new(0)],
            sep_at_start: vec![0.0; contact_cap],
            gap_at_start: vec![[0.0; 4]; contact_cap],
            touching: vec![[0.0; 4]; contact_cap],
            sum,
            bound,
            touched_flags: vec![false; n],
            touched_masks: vec![0; n],
        }
    }

    // ------------------------------------------------------------------------
    // 状态访问与快照控制（save_standing / restore_standing / reset_velocities / set_positions / touched）
    // ------------------------------------------------------------------------

    /// 保存穿衣到位后的站姿快照（对齐 `ClothSolver.ts:saveStanding`）。
    pub fn save_standing(&self) -> ClothStateSnapshot {
        ClothStateSnapshot {
            positions: self.positions.clone(),
            release_step: self.release_step,
            stool: self.stool,
        }
    }

    /// 恢复站姿快照并清零速度与接触状态。
    pub fn restore_standing(&mut self, snap: &ClothStateSnapshot) {
        if snap.positions.len() == self.positions.len() {
            self.positions.copy_from_slice(&snap.positions);
            self.prev_positions.copy_from_slice(&snap.positions);
            self.searched.copy_from_slice(&snap.positions);
            self.velocities.fill([0.0; 3]);
            self.release_step = snap.release_step;
            self.stool = snap.stool;
            self.touched_flags.fill(false);
            self.touched_masks.fill(0);
            self.clear_solver_accumulators();
        }
    }

    /// 清零穿衣速度与接触状态，更新基准凳高（对齐 `ClothSolver.ts:reset(stool, false)`）。
    pub fn reset_velocities(&mut self, stool: f32) {
        self.reset(stool, false);
    }

    /// 重置速度、前一步位置与接触状态；`dressed = true` 时标记解扣拨开已完成（存档恢复时不重复拨开门襟）。
    pub fn reset(&mut self, stool: f32, dressed: bool) {
        if dressed {
            self.release_step = RELEASE_STEPS;
        }
        self.stool = stool;
        self.prev_positions.copy_from_slice(&self.positions);
        self.searched.copy_from_slice(&self.positions);
        self.velocities.fill([0.0; 3]);
        self.touched_flags.fill(false);
        self.touched_masks.fill(0);
        self.clear_solver_accumulators();
    }

    /// 直接覆写顶点位置（用于下装 `stand_in_front` 整体平移或 `skirt.gather` 收腰后写回）。
    pub fn set_positions(&mut self, pos: &[[f32; 3]]) {
        if pos.len() == self.positions.len() {
            self.positions.copy_from_slice(pos);
            self.prev_positions.copy_from_slice(pos);
            self.searched.copy_from_slice(pos);
        }
    }

    pub fn set_state(&mut self, positions: &[[f32; 3]], velocities: Option<&[[f32; 3]]>) {
        if positions.len() == self.positions.len() {
            self.positions.copy_from_slice(positions);
            self.prev_positions.copy_from_slice(positions);
            self.searched.copy_from_slice(positions);
            if let Some(v) = velocities {
                if v.len() == self.velocities.len() {
                    self.velocities.copy_from_slice(v);
                }
            } else {
                self.velocities.fill([0.0; 3]);
            }
            self.clear_solver_accumulators();
        }
    }

    /// 返回各顶点本步是否接触人台、支撑面（地面/圆凳/坐板）或发生自碰撞接触。
    pub fn touched(&self) -> &[bool] {
        &self.touched_flags
    }

    /// 返回各顶点本步接触的人台基本形位掩码（1:1 对应 `BodyContacts.touched: Uint32Array`）。
    pub fn touched_masks(&self) -> &[u32] {
        &self.touched_masks
    }

    /// 每子步两层布相向运动时允许的安全接触行程（对齐 `ClothSolver.ts:contactTravel`）。
    pub fn contact_travel(&self, duration: f32) -> f32 {
        0.5 * self.self_distance * duration / SUBSTEP_DT
    }

    /// 判断布面拉伸均方根或自由边总伸长是否超出比例上限 `limit`（对齐 `ClothSolver.ts:overstretched`）。
    pub fn overstretched(&self, limit: f32) -> bool {
        let mut excess = 0.0f32;
        let mut rest = 0.0f32;
        let mut border_len = 0.0f32;
        let mut border_stretch = 0.0f32;
        for e in &self.edges {
            let a = Vec3::from_array(self.positions[e.v0 as usize]);
            let b = Vec3::from_array(self.positions[e.v1 as usize]);
            let dist = a.distance(b);
            let stretch = (dist - e.rest_len).max(0.0);
            if e.opp1 == NO_VERTEX && self.inv_mass[e.v0 as usize] > 0.0 {
                border_len += e.rest_len;
                border_stretch += stretch;
            }
            excess += stretch * stretch;
            rest += e.rest_len * e.rest_len;
        }
        excess > limit * limit * rest || border_stretch > limit * border_len
    }

    /// 判断下一批子步内布面均方根位移是否仍大于面料厚度（对齐 `ClothSolver.ts:stillMoving`）。
    pub fn still_moving(&self, dt: f32) -> bool {
        let sum_v2: f32 = self
            .velocities
            .iter()
            .map(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
            .sum();
        sum_v2 * dt * dt > (self.positions.len() as f32) * self.thickness * self.thickness
    }

    pub fn update_fabric_tuning(&mut self, rigidity: f32, sharpness: f32) {
        self.rigidity = rigidity;
        self.sharpness = sharpness;
    }

    /// 动态同步已解开的纽扣顶点集合（用于 1:1 `BuiltClothTopology` 模式）。
    pub fn sync_open_buttons(&mut self, open_buttons: &[u32]) {
        let open_set: HashSet<u32> = open_buttons.iter().copied().collect();
        self.active_fastener_closures = self
            .fasteners
            .iter()
            .enumerate()
            .filter(|(_, f)| !open_set.contains(&f.button))
            .map(|(i, f)| f.to_button_closure(i))
            .collect();
        let next_pulls: Vec<[u32; 4]> = self
            .fasteners
            .iter()
            .filter(|f| open_set.contains(&f.button))
            .map(|f| [f.center, f.button, f.eye_edge, f.button_edge])
            .collect();
        if next_pulls != self.open_pulls {
            if next_pulls.len() > self.open_pulls.len() {
                self.release_step = 0;
            }
            self.open_pulls = next_pulls;
            self.rest_pos = build_rest_pos_array(
                &self.base_rest_positions,
                &self.edges,
                &self.overlap_vertices,
                open_buttons,
            );
        }
    }

    /// 动态同步旧版 `unbuttoned_mask` 解扣位掩码（用于 `ClothPattern` 兼容模式）。
    pub fn sync_legacy_unbuttoned(&mut self, unbuttoned_mask: u8) {
        if self.legacy_closures.is_empty() {
            return;
        }
        let mut open_buttons = Vec::new();
        let mut next_pulls = Vec::new();
        for c in &self.legacy_closures {
            if ((unbuttoned_mask >> c.button_index) & 1) != 0 {
                open_buttons.push(c.button_v);
                next_pulls.push([c.eye_v, c.button_v, c.right_v, c.left_v]);
            }
        }
        if next_pulls != self.open_pulls {
            if next_pulls.len() > self.open_pulls.len() {
                self.release_step = 0;
            }
            self.open_pulls = next_pulls;
            self.rest_pos = build_rest_pos_array(
                &self.base_rest_positions,
                &self.edges,
                &self.overlap_vertices,
                &open_buttons,
            );
        }
    }

    pub(crate) fn release_step(&self) -> u32 {
        self.release_step
    }

    pub(crate) fn set_release_step(&mut self, step: u32) {
        self.release_step = step;
    }

    pub(crate) fn rest_pos_slice(&self) -> &[[f32; 4]] {
        &self.rest_pos
    }

    pub(crate) fn faces_slice(&self) -> &[[u32; 3]] {
        &self.faces
    }

    pub(crate) fn edges_slice(&self) -> &[TopologyEdge] {
        &self.edges
    }

    pub(crate) fn open_pulls_slice(&self) -> &[[u32; 4]] {
        &self.open_pulls
    }

    pub(crate) fn warp_compression(&self) -> f32 {
        self.warp_compression
    }

    pub(crate) fn is_grounded(&self) -> bool {
        self.grounded
    }

    pub(crate) fn apply_gpu_readback_metadata(
        &mut self,
        planes: &[BodyContactPlane],
        raw_touched: &[u8],
        stool_to: f32,
    ) {
        self.stool = stool_to;
        self.prev_positions.copy_from_slice(&self.positions);
        for i in 0..self.positions.len() {
            let pl = planes.get(i).copied().unwrap_or_default();
            self.touched_masks[i] = if pl.active { pl.mask.max(1) } else { 0 };
            let gpu_hit = raw_touched.get(i).copied().unwrap_or(0) != 0;
            self.touched_flags[i] = pl.active || gpu_hit;
        }
    }

    fn clear_solver_accumulators(&mut self) {
        self.led.fill([0.0; 4]);
        self.moves.fill(MoveVec::default());
        for a in &mut self.sum {
            *a.get_mut() = 0;
        }
        for b in &mut self.bound {
            *b.get_mut() = FREE_BOUND;
        }
        for f in &mut self.flags {
            *f.get_mut() = 0;
        }
    }

    // ------------------------------------------------------------------------
    // 核心帧步进管线（1:1 ClothSolver.ts:step + encode）
    // ------------------------------------------------------------------------

    /// 推进一帧（内含 `substeps` 个 XPBD 子步）。
    pub fn step(&mut self, input: &ClothStepInput<'_>) {
        let drive = match input.grip {
            Some(g) if !g.items.is_empty() => Some(DriveMode::Grab),
            _ => None,
        };
        self.step_with_drive(input, GRAVITY, drive);
    }

    /// 支持自定义空间重力方向（如 `relax` 零重力松弛或 `lift` 提布预解）的底层步进入口。
    pub(crate) fn step_with_drive(
        &mut self,
        input: &ClothStepInput<'_>,
        gravity: [f32; 3],
        drive: Option<DriveMode>,
    ) {
        let n = self.positions.len();
        if n == 0 {
            return;
        }
        let substeps = input.substeps.max(1);
        let h = (input.dt / substeps as f32).clamp(1e-4, 1.0 / 60.0);
        let drag = compute_drag(self.damping, h);
        let tension = self.stretch_compliance / (h * h);
        let compression = self.compression_compliance / (h * h);
        let (bend_scale, crease) = compute_bend_params(self.rigidity, self.sharpness, h);
        let floor_y = if input.has_floor { 0.0 } else { NO_FLOOR };
        let stool_z = if input.has_board { BOARD_Z } else { STOOL_Z };
        let grounded = input.has_floor;

        // 准备每子步有效携带位移（下装自动执行 BodyContacts::lead + 地面/凳面 support）
        self.carried_scratch.copy_from_slice(input.carried);
        if grounded {
            lead_carried_per_substep(input.planes, &mut self.carried_scratch, substeps);
            support_carried_per_substep(
                &self.positions,
                &mut self.carried_scratch,
                substeps,
                self.thickness,
                input.stool_from,
                input.stool_to - input.stool_from,
                input.has_board,
            );
        }

        // 初始化本帧接触标记
        for i in 0..n {
            let pl = input.planes[i];
            self.touched_masks[i] = if pl.active { pl.mask.max(1) } else { 0 };
            *self.flags[i].get_mut() = if pl.active { FLAG_TOUCHED } else { 0 };
            *self.bound[i].get_mut() = FREE_BOUND;
        }
        for s in &mut self.sum {
            *s.get_mut() = 0;
        }

        // 自适应接触查找步频与格子尺寸（对齐 ClothSolver.ts:316-318, 497-525）
        let grip_speed = if drive.is_some() { GRIP_SPEED } else { 0.0 };
        let max_speed = self.max_relative_speed(h).max(grip_speed);
        let interval = if max_speed * h <= 1e-12 {
            substeps
        } else {
            ((MAX_TRAVEL / (max_speed * h)).floor() as u32).clamp(1, substeps)
        };
        let travel = (max_speed * h * (interval as f32) + CONTACT_SLACK).min(MAX_TRAVEL);
        let search_interval_f = interval as f32;
        let grip_travel = (0.5 * self.self_distance).min(travel / search_interval_f);
        let longest_edge = self.compute_longest_edge();
        let reach = self.self_distance + CONTACT_SLACK + 2.0 * travel;
        let vertex_cell = reach.hypot(longest_edge / SQRT_2).max(1e-4);
        let face_cell = (reach + (2.0 / 3.0) * longest_edge)
            .max((7.0 / 6.0) * longest_edge)
            .max(1e-4);
        let edge_cell = (reach + longest_edge).max(1e-4);

        let grabbed = drive == Some(DriveMode::Grab);
        let woven = !self.weave_elems.is_empty();
        let directional = !woven && (self.warp_compression - 1.0).abs() > 1e-6;
        let follow = drive.is_some()
            || input.has_board
            || self.needs_follow(substeps, input.anchors, grounded);
        let weave_h_scale = (SUBSTEP_DT / h) * (SUBSTEP_DT / h);
        let release_step_frame_start = self.release_step;

        for s in 0..substeps {
            let sub = s + 1;

            // 1. 拽布初速度注入 或 锚点共同位移初始化
            if grabbed {
                if let Some(grip) = input.grip {
                    self.pull_fabric(grip, h, grip_travel);
                }
            } else if drive.is_none() && (s == 0 || !grounded || !follow) {
                self.follow_anchors();
            }

            // 2. 自适应空间哈希连续接触查找
            if input.self_collision && (s % interval == 0) {
                if drive.is_some() {
                    self.follow_drag(h, grip_travel);
                    self.sweep_transport();
                }
                self.predict_moves(h, search_interval_f, travel);
                self.find_all_contacts(longest_edge, travel, vertex_cell, face_cell, edge_cell);
            }

            // 3. 积分 + 固定点平滑推进
            self.integrate(input.anchors, input.push, gravity, h, drag, sub, substeps);

            // 4. 解扣拨开力（240 子步正弦相位平滑衰减 + 0.65 m/s 限幅）
            if !self.open_pulls.is_empty() && self.release_step < RELEASE_STEPS {
                self.release_buttons(release_step_frame_start, sub, h);
                self.release_step += 1;
            }

            // 5. 面内约束（机织 3x3 耦合单元 或 沿边交替方向拉伸）+ 离散薄壳弯曲 + 拖拽保持
            let reverse = directional && (s % 2 == 1);
            if woven {
                self.sweep_weave(false, true, weave_h_scale);
            } else {
                self.sweep_stretch(reverse, false, tension, compression);
            }

            for gi in 0..self.hinge_groups.len() {
                let (start, count) = self.hinge_groups[gi];
                self.solve_bend_group(start, count, bend_scale, crease);
            }

            if woven {
                self.sweep_weave(true, false, weave_h_scale);
            } else {
                self.sweep_stretch(!reverse, false, tension, compression);
            }

            if grabbed || woven {
                if grabbed {
                    if let Some(grip) = input.grip {
                        self.hold_fabric(grip, h, grip_travel);
                    }
                }
                if woven {
                    self.sweep_weave(false, false, weave_h_scale);
                } else {
                    self.sweep_stretch(false, false, tension, compression);
                }

                if grabbed {
                    if let Some(grip) = input.grip {
                        self.hold_fabric(grip, h, grip_travel);
                    }
                }
                if woven {
                    self.sweep_weave(true, false, weave_h_scale);
                } else {
                    self.sweep_stretch(true, false, tension, compression);
                }
            }

            if grabbed && !woven {
                if let Some(grip) = input.grip {
                    self.hold_fabric(grip, h, grip_travel);
                }
                self.sweep_stretch(false, true, tension, compression);
            }

            // 6. 纽扣竖槽与扣脚约束（优先使用调用方显式传入的 active_closures，否则使用拓扑内置未解开纽扣）
            if !input.active_closures.is_empty() {
                for closure in input.active_closures {
                    self.solve_button(closure, tension);
                }
            } else {
                for ci in 0..self.active_fastener_closures.len() {
                    let closure = self.active_fastener_closures[ci];
                    self.solve_button(&closure, tension);
                }
            }

            // 7. 长程锚点限位、后挡、袖口滑动 + 地面/圆凳/坐板/人台切平面库仑摩擦碰撞
            self.constrain(input, sub, substeps, floor_y, stool_z);

            // 8. 多层协同跟随 + Volino 解纠缠 + 8-pass 定点累加推开 + 拖拽扫掠保护
            if input.self_collision {
                self.measure_start();
                let together_iters = if grounded {
                    if s == 0 { TOGETHER_FIRST } else { TOGETHER }
                } else {
                    SLEEVE_PASSES
                };
                if follow {
                    for _ in 0..together_iters {
                        self.follow_together();
                        self.apply_together(
                            sub,
                            substeps,
                            floor_y,
                            stool_z,
                            input.stool_from,
                            input.stool_to,
                            input.has_board,
                        );
                    }
                }
                self.bound_moves();
                self.untangle();
                for _ in 0..PUSHES {
                    self.push_apart(compression);
                    self.apply_pushes(
                        sub,
                        substeps,
                        interval,
                        search_interval_f,
                        floor_y,
                        stool_z,
                        input.stool_from,
                        input.stool_to,
                        input.has_board,
                    );
                }
                if drive.is_some() {
                    self.sweep_drag();
                    self.limit_drag();
                }
            }

            // 9. 速度更新 + 非弹性自碰撞接触阻尼 + 沿边内阻尼
            self.update_velocity(h);
            if input.self_collision {
                self.damp_contacts();
                self.apply_damping();
            }
            for gi in 0..self.edge_groups.len() {
                let (start, count) = self.edge_groups[gi];
                self.damp_internal_group(start, count);
            }
        }

        self.stool = input.stool_to;
        for i in 0..n {
            let f = *self.flags[i].get_mut();
            self.touched_flags[i] = (f & (FLAG_TOUCHED | FLAG_TANGLED)) != 0;
        }
    }

    // ------------------------------------------------------------------------
    // 辅助物理度量与拽布控制（motion.wgsl / stretch.wgsl / weave.wgsl / button.wgsl）
    // ------------------------------------------------------------------------

    fn max_relative_speed(&self, h: f32) -> f32 {
        let inv_h = 1.0 / h.max(1e-6);
        let mut max_s2 = 0.0f32;
        for (v, c) in self.velocities.iter().zip(self.carried_scratch.iter()) {
            let vel = Vec3::from_array(*v);
            let by = Vec3::from_array(*c) * inv_h;
            max_s2 = max_s2
                .max(vel.length_squared())
                .max(by.length_squared())
                .max((vel - by).length_squared());
        }
        max_s2.sqrt()
    }

    fn compute_longest_edge(&self) -> f32 {
        let mut max_d2 = 0.0f32;
        for e in &self.edges {
            let a = Vec3::from_array(self.positions[e.v0 as usize]);
            let b = Vec3::from_array(self.positions[e.v1 as usize]);
            max_d2 = max_d2.max((a - b).length_squared());
        }
        max_d2.sqrt()
    }

    fn needs_follow(&self, substeps: u32, anchors: &[[f32; 3]], grounded: bool) -> bool {
        let reach = (substeps as f32) * (MAX_TRAVEL + CONTACT_SLACK);
        for i in 0..self.positions.len() {
            let c = self.carried_scratch[i];
            if c[0] != 0.0 || c[1] != 0.0 || c[2] != 0.0 {
                return true;
            }
            if grounded && (self.positions[i][1] <= reach || anchors[i][1] <= reach) {
                return true;
            }
        }
        false
    }

    #[inline]
    fn grip_step(&self, goal: Vec3, center: Vec3, h: f32, grip_travel: f32) -> Vec3 {
        let offset = (goal - center) * (1.0 - (-100.0 * h).exp());
        let lim = grip_travel.min(GRIP_TRAVEL_LIMIT);
        limit_vec(offset, lim)
    }

    fn pull_fabric(&mut self, grip: &ClothDrag, h: f32, grip_travel: f32) {
        let mut center = Vec3::ZERO;
        let mut motion = Vec3::ZERO;
        for &(v, w) in &grip.items {
            let vi = v as usize;
            if vi < self.positions.len() {
                center += Vec3::from_array(self.positions[vi]) * w;
                motion += Vec3::from_array(self.velocities[vi]) * w;
            }
        }
        let delta = self.grip_step(grip.goal, center, h, grip_travel);
        let lim = GRIP_PRESSURE * self.friction * h / self.density.max(1e-4);
        let dv = limit_vec(delta / h.max(1e-6) - motion, lim);
        self.grip_applied = Vec4::new(dv.x, dv.y, dv.z, lim);
        for &(v, w) in &grip.items {
            let vi = v as usize;
            if vi < self.positions.len() && self.inv_mass[vi] > 0.0 && w > 0.0 {
                let vel = Vec3::from_array(self.velocities[vi]) + dv;
                self.velocities[vi] = vel.to_array();
            }
        }
    }

    fn hold_fabric(&mut self, grip: &ClothDrag, h: f32, grip_travel: f32) {
        let mut start = Vec3::ZERO;
        let mut now = Vec3::ZERO;
        for &(v, w) in &grip.items {
            let vi = v as usize;
            if vi < self.positions.len() {
                start += Vec3::from_array(self.prev_positions[vi]) * w;
                now += Vec3::from_array(self.positions[vi]) * w;
            }
        }
        let dv = (start + self.grip_step(grip.goal, start, h, grip_travel) - now) / h.max(1e-6);
        let applied = self.grip_applied.truncate();
        let cap = self.grip_applied.w;
        let total = limit_vec(applied + dv, cap);
        let correction = (total - applied) * h;
        self.grip_applied = Vec4::new(total.x, total.y, total.z, cap);
        for &(v, w) in &grip.items {
            let vi = v as usize;
            if vi < self.positions.len() && self.inv_mass[vi] > 0.0 && w > 0.0 {
                let p = Vec3::from_array(self.positions[vi]) + correction;
                self.positions[vi] = p.to_array();
            }
        }
    }

    fn follow_anchors(&mut self) {
        for (dst, c) in self.led.iter_mut().zip(self.carried_scratch.iter()) {
            *dst = [c[0], c[1], c[2], 0.0];
        }
    }

    fn follow_drag(&mut self, h: f32, grip_travel: f32) {
        for i in 0..self.positions.len() {
            let base = Vec3::from_array(self.carried_scratch[i]);
            let p = if self.inv_mass[i] > 0.0 {
                within_sphere(Vec3::from_array(self.velocities[i]) * h, base, grip_travel)
            } else {
                base
            };
            self.led[i] = [p.x, p.y, p.z, 0.0];
        }
    }

    fn sweep_transport(&mut self) {
        let ng = self.edge_groups.len();
        for gi in 0..ng {
            let (start, count) = self.edge_groups[gi];
            self.transport_group(start, count);
        }
        for gi in (0..ng).rev() {
            let (start, count) = self.edge_groups[gi];
            self.transport_group(start, count);
        }
    }

    fn transport_group(&mut self, start: usize, count: usize) {
        for e in &self.edges[start..start + count] {
            let i0 = e.v0 as usize;
            let i1 = e.v1 as usize;
            let wsum = e.inv_mass0 + e.inv_mass1;
            if wsum <= 1e-12 {
                continue;
            }
            let edge = Vec3::from_array(self.positions[i0]) - Vec3::from_array(self.positions[i1]);
            let v0 = Vec3::new(self.led[i0][0], self.led[i0][1], self.led[i0][2]);
            let v1 = Vec3::new(self.led[i1][0], self.led[i1][1], self.led[i1][2]);
            let next = edge + v0 - v1;
            let l = next.length();
            let extra = l - edge.length().max(e.rest_len);
            if extra <= 0.0 || l <= 1e-12 {
                continue;
            }
            let corr = next * (extra / (l * wsum));
            if e.inv_mass0 > 0.0 {
                let n0 = v0 - corr * e.inv_mass0;
                self.led[i0][0] = n0.x;
                self.led[i0][1] = n0.y;
                self.led[i0][2] = n0.z;
            }
            if e.inv_mass1 > 0.0 {
                let n1 = v1 + corr * e.inv_mass1;
                self.led[i1][0] = n1.x;
                self.led[i1][1] = n1.y;
                self.led[i1][2] = n1.z;
            }
        }
    }

    fn predict_moves(&mut self, h: f32, search_interval: f32, travel: f32) {
        for i in 0..self.positions.len() {
            let together =
                Vec3::new(self.led[i][0], self.led[i][1], self.led[i][2]) * search_interval;
            let own = Vec3::from_array(self.velocities[i]) * (h * search_interval) - together;
            let scale = (travel / own.length().max(1e-12)).min(1.0);
            self.moves[i] = MoveVec {
                led: together,
                own: own * scale,
            };
            self.searched[i] = self.positions[i];
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn integrate(
        &mut self,
        anchors: &[[f32; 3]],
        push: &[[f32; 3]],
        gravity: [f32; 3],
        h: f32,
        drag: f32,
        substep: u32,
        substeps: u32,
    ) {
        let g = Vec3::from_array(gravity);
        let left = (substeps - substep) as f32;
        let inv_mass = &self.inv_mass;
        let carried = &self.carried_scratch;

        #[cfg(not(target_family = "wasm"))]
        {
            self.positions
                .par_iter_mut()
                .zip(self.prev_positions.par_iter_mut())
                .zip(self.velocities.par_iter_mut())
                .enumerate()
                .for_each(|(i, ((pos, prev), vel))| {
                    *prev = *pos;
                    if inv_mass[i] <= 0.0 {
                        let a = Vec3::from_array(anchors[i]) - Vec3::from_array(carried[i]) * left;
                        *pos = a.to_array();
                        return;
                    }
                    let acc = g + Vec3::from_array(push[i]);
                    let v = (Vec3::from_array(*vel) + acc * h) * drag;
                    *vel = v.to_array();
                    *pos = (Vec3::from_array(*pos) + v * h).to_array();
                });
        }
        #[cfg(target_family = "wasm")]
        {
            for i in 0..self.positions.len() {
                self.prev_positions[i] = self.positions[i];
                if inv_mass[i] <= 0.0 {
                    let a = Vec3::from_array(anchors[i]) - Vec3::from_array(carried[i]) * left;
                    self.positions[i] = a.to_array();
                    continue;
                }
                let acc = g + Vec3::from_array(push[i]);
                let v = (Vec3::from_array(self.velocities[i]) + acc * h) * drag;
                self.velocities[i] = v.to_array();
                self.positions[i] = (Vec3::from_array(self.positions[i]) + v * h).to_array();
            }
        }
    }

    fn release_buttons(&mut self, release_step_frame_start: u32, substep: u32, h: f32) {
        let phase = (release_step_frame_start as f32 + substep as f32 - 0.5) / RELEASE_STEPS as f32;
        let pulse = RELEASE_FORCE * (PI * phase).sin();
        let h2 = h * h;
        for &[eye_idx, btn_idx, eye_edge_idx, btn_edge_idx] in &self.open_pulls {
            let (ie, ib, iee, ibe) = (
                eye_idx as usize,
                btn_idx as usize,
                eye_edge_idx as usize,
                btn_edge_idx as usize,
            );
            let eye = Vec3::from_array(self.positions[ie]);
            let btn = Vec3::from_array(self.positions[ib]);
            let axis = (eye - Vec3::from_array(self.positions[iee]))
                - (btn - Vec3::from_array(self.positions[ibe]));
            let dir = axis / axis.length().max(1e-9);
            let speed = (Vec3::from_array(self.velocities[ie])
                - Vec3::from_array(self.velocities[ib]))
            .dot(dir);
            let force = dir * (pulse * (1.0 - speed / 0.65).clamp(0.0, 1.0));
            let disp = force * h2;
            let we = self.inv_mass[ie];
            let wb = self.inv_mass[ib];
            if we > 0.0 {
                self.positions[ie] = (eye + disp * we).to_array();
            }
            if wb > 0.0 {
                self.positions[ib] = (btn - disp * wb).to_array();
            }
        }
    }

    fn sweep_weave(&mut self, reverse: bool, first: bool, h_scale: f32) {
        let ng = self.weave_groups.len();
        for gi in 0..ng {
            let idx = if reverse { ng - 1 - gi } else { gi };
            let (start, count) = self.weave_groups[idx];
            self.solve_weave_group(start, count, first, h_scale);
        }
    }

    /// 3×3 联合耦合对称线性方程组解算机织正交各向异性三角形单元（1:1 对齐 `weave.wgsl`）。
    fn solve_weave_group(&mut self, start: usize, count: usize, first: bool, h_scale: f32) {
        for elem in &mut self.weave_elems[start..start + count] {
            let prev = if first {
                Vec3::ZERO
            } else {
                Vec3::from_array(elem.lambda)
            };
            let (ia, ib, ic) = (
                elem.ids[0] as usize,
                elem.ids[1] as usize,
                elem.ids[2] as usize,
            );
            let a = Vec3::from_array(self.positions[ia]);
            let b = Vec3::from_array(self.positions[ib]);
            let c = Vec3::from_array(self.positions[ic]);
            let (wa, wb, wc) = (self.inv_mass[ia], self.inv_mass[ib], self.inv_mass[ic]);
            let w = Vec3::new(wa, wb, wc);
            let edu = Vec3::from_array(elem.du);
            let edv = Vec3::from_array(elem.dv);

            let u = (b - a) * edu.y + (c - a) * edu.z;
            let v = (b - a) * edv.y + (c - a) * edv.z;
            let lx = u.length().max(1e-7);
            let ly = v.length().max(1e-7);
            let s = u.dot(v);

            let uu = (edu * w).dot(edu);
            let vv = (edv * w).dot(edv);
            let uv = (edu * w).dot(edv);
            let uv_entry = uv * s / (lx * ly);
            let us = uu * s / lx + uv * lx;
            let vs = vv * s / ly + uv * ly;
            let ss = uu * ly * ly + vv * lx * lx + 2.0 * uv * s;

            let alpha_u = elem.alpha[0] * h_scale;
            let alpha_v = elem.alpha[1] * h_scale;
            let alpha_s = elem.alpha[2] * h_scale;
            let alpha_c = elem.alpha[3] * h_scale;

            let gp = Vec3::new(
                uu * prev.x + uv_entry * prev.y + us * prev.z,
                uv_entry * prev.x + vv * prev.y + vs * prev.z,
                us * prev.x + vs * prev.y + ss * prev.z,
            );
            let rhs = Vec3::new(1.0 - lx, 1.0 - ly, -s) + gp;
            let coupling = Vec2::new(us, vs);
            let z = ss + alpha_s;
            if z <= 1e-12 {
                continue;
            }
            let diag = Vec2::new(uu, vv) - coupling * coupling / z;
            let off = uv_entry - us * vs / z;
            let f = Vec2::new(rhs.x, rhs.y) - coupling * (rhs.z / z);

            let trial_ax = if f.x < 0.0 { alpha_u } else { alpha_c };
            let trial_ay = if f.y < 0.0 { alpha_v } else { alpha_c };
            let trial = Vec2::new(
                f.x / (diag.x + trial_ax).max(1e-12),
                f.y / (diag.y + trial_ay).max(1e-12),
            );
            let tens_x = (f.x - off * trial.y) < 0.0;
            let tens_y = (f.y - off * trial.x) < 0.0;
            let dx = diag.x + if tens_x { alpha_u } else { alpha_c };
            let dy = diag.y + if tens_y { alpha_v } else { alpha_c };
            let det2 = dx * dy - off * off;
            if det2.abs() <= 1e-20 {
                continue;
            }
            let yarn = Vec2::new((f.x * dy - off * f.y) / det2, (f.y * dx - off * f.x) / det2);
            let total = Vec3::new(yarn.x, yarn.y, (rhs.z - coupling.dot(yarn)) / z);
            elem.lambda = total.to_array();

            let dlambda = total - prev;
            let du_vec = u * (dlambda.x / lx) + v * dlambda.z;
            let dv_vec = v * (dlambda.y / ly) + u * dlambda.z;
            if wa > 0.0 {
                self.positions[ia] = (a + (du_vec * edu.x + dv_vec * edv.x) * wa).to_array();
            }
            if wb > 0.0 {
                self.positions[ib] = (b + (du_vec * edu.y + dv_vec * edv.y) * wb).to_array();
            }
            if wc > 0.0 {
                self.positions[ic] = (c + (du_vec * edu.z + dv_vec * edv.z) * wc).to_array();
            }
        }
    }

    fn sweep_stretch(&mut self, reverse: bool, limit_only: bool, tension: f32, compression: f32) {
        let ng = self.edge_groups.len();
        for gi in 0..ng {
            let idx = if reverse { ng - 1 - gi } else { gi };
            let (start, count) = self.edge_groups[idx];
            self.solve_stretch_group(start, count, limit_only, tension, compression);
        }
    }

    fn solve_stretch_group(
        &mut self,
        start: usize,
        count: usize,
        limit_only: bool,
        tension: f32,
        compression: f32,
    ) {
        for e in &self.edges[start..start + count] {
            let i0 = e.v0 as usize;
            let i1 = e.v1 as usize;
            let p0 = Vec3::from_array(self.positions[i0]);
            let p1 = Vec3::from_array(self.positions[i1]);
            let d = p0 - p1;
            let l = d.length();
            let rest = if limit_only {
                e.rest_len + 2.0 * GRIP_TRAVEL_LIMIT
            } else {
                e.rest_len
            };
            if l < 1e-9 || (limit_only && l <= rest) {
                continue;
            }
            let comp = if l > e.rest_len {
                tension
            } else {
                (compression / e.stiffness.max(1e-4)).max(tension)
            };
            let denom = l * (e.inv_mass0 + e.inv_mass1 + comp);
            if denom <= 1e-12 {
                continue;
            }
            let s = d * ((rest - l) / denom);
            if e.inv_mass0 > 0.0 {
                self.positions[i0] = (p0 + s * e.inv_mass0).to_array();
            }
            if e.inv_mass1 > 0.0 {
                self.positions[i1] = (p1 - s * e.inv_mass1).to_array();
            }
        }
    }

    fn solve_bend_group(&mut self, start: usize, count: usize, bend_scale: f32, crease: f32) {
        for h in &self.hinges[start..start + count] {
            let (ia, ib, ip, ir) = (h.e0 as usize, h.e1 as usize, h.w0 as usize, h.w1 as usize);
            let a = Vec3::from_array(self.positions[ia]);
            let b = Vec3::from_array(self.positions[ib]);
            let p = Vec3::from_array(self.positions[ip]);
            let r = Vec3::from_array(self.positions[ir]);
            let e = b - a;
            let l = e.length();
            let n0 = (p - a).cross(p - b);
            let n1 = (r - b).cross(r - a);
            let l0 = n0.length();
            let l1 = n1.length();
            if l0 < 1e-12 || l1 < 1e-12 || l < 1e-9 {
                continue;
            }
            let u0 = n0 / l0;
            let u1 = n1 / l1;
            let axis = e / l;
            let turned = u1.cross(u0).dot(axis).atan2(u0.dot(u1).clamp(-1.0, 1.0)) - h.rest_angle;
            let closed_fold = h.rest_angle.abs() > TAU * 0.25
                && ia < self.collar_start
                && ib < self.collar_start
                && ip < self.collar_start
                && ir < self.collar_start;
            let angle = if closed_fold {
                turned
            } else {
                turned - TAU * (turned / TAU).round()
            };
            let g2 = u0 * (l / l0);
            let g3 = u1 * (l / l1);
            let g0 = u0 * ((p - b).dot(axis) / l0) + u1 * ((r - b).dot(axis) / l1);
            let g1 = u0 * (-(p - a).dot(axis) / l0) + u1 * (-(r - a).dot(axis) / l1);
            let yielded = (angle.abs() / (crease * h.yield_mult).max(1e-5)).max(1.0);
            let wa = self.inv_mass[ia];
            let wb = self.inv_mass[ib];
            let wp = self.inv_mass[ip];
            let wr = self.inv_mass[ir];
            let denom = wa * g0.length_squared()
                + wb * g1.length_squared()
                + wp * g2.length_squared()
                + wr * g3.length_squared()
                + h.compliance_ratio * bend_scale * yielded * yielded;
            if denom <= 1e-12 {
                continue;
            }
            let s = -angle / denom;
            if wa > 0.0 {
                self.positions[ia] = (a + g0 * (wa * s)).to_array();
            }
            if wb > 0.0 {
                self.positions[ib] = (b + g1 * (wb * s)).to_array();
            }
            if wp > 0.0 {
                self.positions[ip] = (p + g2 * (wp * s)).to_array();
            }
            if wr > 0.0 {
                self.positions[ir] = (r + g3 * (wr * s)).to_array();
            }
        }
    }

    fn solve_button(&mut self, f: &ButtonClosure, tension: f32) {
        let ib = f.button_v as usize;
        let ie = f.eye_v as usize;
        let btn = Vec3::from_array(self.positions[ib]);
        let eye = Vec3::from_array(self.positions[ie]);
        let along = (Vec3::from_array(self.positions[f.up_v as usize])
            - Vec3::from_array(self.positions[f.down_v as usize]))
        .normalize_or_zero();
        if along.length_squared() < 0.5 {
            return;
        }
        let across = Vec3::from_array(self.positions[f.right_v as usize])
            - Vec3::from_array(self.positions[f.left_v as usize]);
        let normal = across.cross(along).normalize_or_zero();
        if normal.length_squared() < 0.5 {
            return;
        }
        let delta = btn - eye;
        let height = delta.dot(normal);
        let on_axis = delta.dot(along).clamp(-f.slot_half, f.slot_half);
        let radial = delta - normal * height - along * on_axis;
        let rlen = radial.length();
        let pull = radial * (1.0 - f.slot_radius / rlen.max(1e-9)).max(0.0)
            + normal * (height + SHANK_LENGTH).min(0.0);
        let wb = self.inv_mass[ib];
        let we = self.inv_mass[ie];
        let denom = wb + we + tension;
        if denom <= 1e-12 {
            return;
        }
        let corr = pull / denom;
        if wb > 0.0 {
            self.positions[ib] = (btn - corr * wb).to_array();
        }
        if we > 0.0 {
            self.positions[ie] = (eye + corr * we).to_array();
        }
    }

    fn constrain(
        &mut self,
        input: &ClothStepInput<'_>,
        substep: u32,
        substeps: u32,
        floor_y: f32,
        stool_z: f32,
    ) {
        let left = (substeps - substep) as f32;
        let t = substep as f32 / substeps.max(1) as f32;
        let thickness = self.thickness;
        let friction = self.friction;
        let inv_mass = &self.inv_mass;
        let leash = &self.leash;
        let backstop = &self.backstop;
        let prev = &self.prev_positions;
        let anchors = input.anchors;
        let anchor_normals = input.anchor_normals;
        let carried = &self.carried_scratch;
        let slides = input.slides;
        let planes = input.planes;
        let has_floor = input.has_floor;
        let has_board = input.has_board;
        let stool_from = input.stool_from;
        let stool_to = input.stool_to;
        let flags = &self.flags;

        let apply_one = |i: usize, pos: &mut [f32; 3]| {
            if inv_mass[i] <= 0.0 {
                return;
            }
            let mut anchor = Vec3::from_array(anchors[i]);
            if has_floor {
                anchor -= Vec3::from_array(carried[i]) * left;
            }
            let mut p = Vec3::from_array(*pos);
            let away = p - anchor;
            let far = away.length();
            if leash[i] > 0.0 && far > leash[i] {
                p = anchor + away * (leash[i] / far);
            }
            if backstop[i] < 10.0 {
                let n = Vec3::from_array(anchor_normals[i]);
                let along = (p - anchor).dot(n);
                if along < -backstop[i] {
                    p += n * (-backstop[i] - along);
                }
            }
            let sl = Vec3::from_array(slides[i]);
            let sd = (p - anchor).dot(sl);
            if sd < 0.0 {
                p += sl * (-sd);
            }
            let prev_p = Vec3::from_array(prev[i]);
            let mut hit = false;

            let top = stool_from + (stool_to - stool_from) * t;
            if top > floor_y {
                let drift = Vec3::new(0.0, (stool_to - stool_from) / substeps.max(1) as f32, 0.0);
                if has_board {
                    let (np, bh) =
                        collide_board(p, prev_p, top, stool_z, drift, thickness, friction);
                    p = np;
                    hit |= bh;
                }
                let col_top = if has_board { top - BOARD_HEIGHT } else { top };
                let r = if has_board { 0.0 } else { STOOL_ROUND };
                let axis = Vec2::new(p.x, p.z - stool_z);
                let d = axis.length();
                let outward = axis / d.max(1e-9);
                let q = Vec2::new(d - STOOL_RADIUS + r, p.y - col_top + r);
                let corner = q.max(Vec2::ZERO).length();
                let depth = thickness - (corner + q.x.max(q.y).min(0.0) - r);
                if depth > 0.0 {
                    let n2 = if corner > 0.0 {
                        q.max(Vec2::ZERO) / corner
                    } else if q.x > q.y {
                        Vec2::X
                    } else {
                        Vec2::Y
                    };
                    p = apply_rest_friction(
                        p,
                        prev_p,
                        Vec3::new(outward.x * n2.x, n2.y, outward.y * n2.x),
                        depth,
                        drift,
                        friction,
                    );
                    hit = true;
                }
            }
            if has_floor {
                let sunk = floor_y + thickness - p.y;
                if sunk > 0.0 {
                    p = apply_rest_friction(p, prev_p, Vec3::Y, sunk, Vec3::ZERO, friction);
                    hit = true;
                }
            }
            let pl = planes[i];
            if pl.active {
                let m = Vec3::from_array(pl.normal);
                let sw = Vec3::from_array(pl.sweep);
                let depth = thickness - (m.dot(p) + pl.offset + (1.0 - t) * m.dot(sw));
                if depth > 0.0 {
                    p = apply_rest_friction(
                        p,
                        prev_p,
                        m,
                        depth,
                        sw / substeps.max(1) as f32,
                        friction,
                    );
                    hit = true;
                }
            }
            if hit {
                flags[i].fetch_or(FLAG_TOUCHED, Ordering::Relaxed);
            }
            *pos = p.to_array();
        };

        #[cfg(not(target_family = "wasm"))]
        {
            self.positions
                .par_iter_mut()
                .enumerate()
                .for_each(|(i, pos)| apply_one(i, pos));
        }
        #[cfg(target_family = "wasm")]
        {
            for i in 0..self.positions.len() {
                let mut p = self.positions[i];
                apply_one(i, &mut p);
                self.positions[i] = p;
            }
        }
    }

    // ------------------------------------------------------------------------
    // 连续点-面 / 边-边空间哈希自碰撞查找（contactFind.wgsl）
    // ------------------------------------------------------------------------

    fn find_all_contacts(
        &mut self,
        longest_edge: f32,
        travel: f32,
        vertex_cell: f32,
        face_cell: f32,
        edge_cell: f32,
    ) {
        let v_cnt = self.positions.len();
        let f_cnt = self.faces.len();
        let e_cnt = self.edges.len();

        *self.counts[0].get_mut() = 0;
        *self.counts[1].get_mut() = 0;

        // 1. 顶点哈希 + findCrowded
        for slot in &mut self.grid[..GRID_TABLE_SIZE] {
            *slot.get_mut() = 0;
        }
        for i in 0..v_cnt {
            *self.flags[i].get_mut() &= FLAG_TOUCHED;
            let cell = cell_of(Vec3::from_array(self.positions[i]), vertex_cell);
            enroll_grid(&self.grid, i, cell, 0.0);
        }

        {
            let positions = &self.positions;
            let rest_pos = &self.rest_pos;
            let moves = &self.moves;
            let grid = &self.grid;
            let flags = &self.flags;
            let collar_start = self.collar_start;
            let base_reach = self.self_distance + CONTACT_SLACK;
            let half2 = longest_edge * longest_edge * 0.5;

            let check_vertex = |i: usize| {
                if rest_pos[i][3] <= 0.0 || i >= collar_start {
                    flags[i].fetch_or(FLAG_CROWDED, Ordering::Relaxed);
                    return;
                }
                let p = Vec3::from_array(positions[i]);
                let home = cell_of(p, vertex_cell);
                let ri = Vec3::new(rest_pos[i][0], rest_pos[i][1], rest_pos[i][2]);
                let wi = rest_pos[i][3];
                for k in 0..27u32 {
                    let mut n = first_in_grid(grid, home + neighbor_offset(k));
                    while n != 0 {
                        let j = (n - 1) as usize;
                        let d = p - Vec3::from_array(positions[j]);
                        let d2 = d.length_squared();
                        let rj = Vec3::new(rest_pos[j][0], rest_pos[j][1], rest_pos[j][2]);
                        let r = (ri - rj) * wi.max(rest_pos[j][3]);
                        if j < collar_start
                            && d2 >= FOLDED_RATIO * FOLDED_RATIO * r.length_squared()
                        {
                            n = next_of_grid(grid, n);
                            continue;
                        }
                        let reach = base_reach + apart_move(moves, i, j);
                        if d2 <= reach * reach + half2 {
                            flags[i].fetch_or(FLAG_CROWDED, Ordering::Relaxed);
                            return;
                        }
                        n = next_of_grid(grid, n);
                    }
                }
            };

            #[cfg(not(target_family = "wasm"))]
            (0..v_cnt).into_par_iter().for_each(check_vertex);
            #[cfg(target_family = "wasm")]
            (0..v_cnt).for_each(check_vertex);
        }

        // 2. 三角形面哈希 + findCrossings + findFaceContacts
        for slot in &mut self.grid[..GRID_HEADERS] {
            *slot.get_mut() = 0;
        }
        for fi in 0..f_cnt {
            let f = self.faces[fi];
            if is_crowded(&self.flags, f[0] as usize)
                || is_crowded(&self.flags, f[1] as usize)
                || is_crowded(&self.flags, f[2] as usize)
            {
                let a = Vec3::from_array(self.positions[f[0] as usize]);
                let b = Vec3::from_array(self.positions[f[1] as usize]);
                let c = Vec3::from_array(self.positions[f[2] as usize]);
                let center = (a + b + c) / 3.0;
                let radius = a
                    .distance(center)
                    .max(b.distance(center))
                    .max(c.distance(center));
                self.balls[fi] = [center.x, center.y, center.z, radius];
                enroll_grid(&self.grid, fi, cell_of(center, face_cell), radius);
            }
        }

        let widest = self.self_distance + CONTACT_SLACK + 2.0 * travel;

        // 2a. findCrossings（边-三角形穿插检测）
        if e_cnt > 0 && f_cnt > 0 {
            let positions = &self.positions;
            let edges = &self.edges;
            let faces = &self.faces;
            let balls = &self.balls;
            let grid = &self.grid;
            let flags = &self.flags;
            let counts = &self.counts;
            let crossings_ptr = self.crossings.as_mut_ptr() as usize;
            let crossings_cap = self.crossings.len();

            let check_crossing_lane = |lane_id: usize| {
                let ei = lane_id / SEARCH_LANES;
                let lane = (lane_id % SEARCH_LANES) as u32;
                let e = &edges[ei];
                let (ex, ey) = (e.v0 as usize, e.v1 as usize);
                if !is_crowded(flags, ex) && !is_crowded(flags, ey) {
                    return;
                }
                let pa = Vec3::from_array(positions[ex]);
                let pb = Vec3::from_array(positions[ey]);
                let own_c = (pa + pb) * 0.5;
                let own_r = pa.distance(pb) * 0.5;
                let own = [own_c.x, own_c.y, own_c.z, own_r];
                let home = cell_of(own_c, face_cell);
                let mut k = lane;
                while k < 27 {
                    let cell = home + neighbor_offset(k);
                    if in_reach_grid(grid, own_c, cell, face_cell, own_r) {
                        let mut n = first_in_grid(grid, cell);
                        while n != 0 {
                            let item = (n - 1) as usize;
                            if near_ball(own, balls[item], 0.0, cell, face_cell) {
                                let f = faces[item];
                                if f[0] != e.v0
                                    && f[1] != e.v0
                                    && f[2] != e.v0
                                    && f[0] != e.v1
                                    && f[1] != e.v1
                                    && f[2] != e.v1
                                    && pierce_segment_tri(
                                        pa,
                                        pb,
                                        Vec3::from_array(positions[f[0] as usize]),
                                        Vec3::from_array(positions[f[1] as usize]),
                                        Vec3::from_array(positions[f[2] as usize]),
                                    )
                                    .valid
                                {
                                    let at = counts[1].fetch_add(1, Ordering::Relaxed) as usize;
                                    if at < crossings_cap {
                                        unsafe {
                                            *(crossings_ptr as *mut [u32; 2]).add(at) =
                                                [ei as u32, item as u32];
                                        }
                                    }
                                    flags[f[0] as usize].fetch_or(FLAG_TANGLED, Ordering::Relaxed);
                                    flags[f[1] as usize].fetch_or(FLAG_TANGLED, Ordering::Relaxed);
                                    flags[f[2] as usize].fetch_or(FLAG_TANGLED, Ordering::Relaxed);
                                    flags[ex].fetch_or(FLAG_TANGLED, Ordering::Relaxed);
                                    flags[ey].fetch_or(FLAG_TANGLED, Ordering::Relaxed);
                                }
                            }
                            n = next_of_grid(grid, n);
                        }
                    }
                    k += SEARCH_LANES as u32;
                }
            };

            #[cfg(not(target_family = "wasm"))]
            (0..(e_cnt * SEARCH_LANES))
                .into_par_iter()
                .for_each(check_crossing_lane);
            #[cfg(target_family = "wasm")]
            (0..(e_cnt * SEARCH_LANES)).for_each(check_crossing_lane);
        }

        // 2b. findFaceContacts（点-三角形接触对）
        if f_cnt > 0 {
            let positions = &self.positions;
            let moves = &self.moves;
            let faces = &self.faces;
            let balls = &self.balls;
            let grid = &self.grid;
            let flags = &self.flags;
            let counts = &self.counts;
            let contacts_ptr = self.contacts.as_mut_ptr() as usize;
            let contacts_cap = self.contacts.len();
            let base_reach = self.self_distance + CONTACT_SLACK;

            let check_face_lane = |lane_id: usize| {
                let p = lane_id / SEARCH_LANES;
                if !is_crowded(flags, p) {
                    return;
                }
                let lane = (lane_id % SEARCH_LANES) as u32;
                let pp = Vec3::from_array(positions[p]);
                let own = [pp.x, pp.y, pp.z, 0.0];
                let home = cell_of(pp, face_cell);
                let mut k = lane;
                while k < 27 {
                    let cell = home + neighbor_offset(k);
                    if in_reach_grid(grid, pp, cell, face_cell, widest) {
                        let mut n = first_in_grid(grid, cell);
                        while n != 0 {
                            let item = (n - 1) as usize;
                            if near_ball(own, balls[item], widest, cell, face_cell) {
                                let f = faces[item];
                                let pu = p as u32;
                                if f[0] != pu && f[1] != pu && f[2] != pu {
                                    let reach = base_reach
                                        + apart_move(moves, p, f[0] as usize)
                                            .max(apart_move(moves, p, f[1] as usize))
                                            .max(apart_move(moves, p, f[2] as usize));
                                    if triangle_distance(
                                        pp,
                                        Vec3::from_array(positions[f[0] as usize]),
                                        Vec3::from_array(positions[f[1] as usize]),
                                        Vec3::from_array(positions[f[2] as usize]),
                                    ) <= reach
                                        && !(is_tangled(flags, p)
                                            && is_tangled(flags, f[0] as usize)
                                            && is_tangled(flags, f[1] as usize)
                                            && is_tangled(flags, f[2] as usize))
                                    {
                                        let at = counts[0].fetch_add(1, Ordering::Relaxed) as usize;
                                        if at < contacts_cap {
                                            unsafe {
                                                *(contacts_ptr as *mut [u32; 4]).add(at) =
                                                    [pu, f[0], f[1], f[2]];
                                            }
                                        }
                                    }
                                }
                            }
                            n = next_of_grid(grid, n);
                        }
                    }
                    k += SEARCH_LANES as u32;
                }
            };

            #[cfg(not(target_family = "wasm"))]
            (0..(v_cnt * SEARCH_LANES))
                .into_par_iter()
                .for_each(check_face_lane);
            #[cfg(target_family = "wasm")]
            (0..(v_cnt * SEARCH_LANES)).for_each(check_face_lane);
        }

        // 3. 边哈希 + findEdgeContacts（异面边-边接触对）
        for slot in &mut self.grid[..GRID_HEADERS] {
            *slot.get_mut() = 0;
        }
        for ei in 0..e_cnt {
            let e = &self.edges[ei];
            if is_crowded(&self.flags, e.v0 as usize) || is_crowded(&self.flags, e.v1 as usize) {
                let a = Vec3::from_array(self.positions[e.v0 as usize]);
                let b = Vec3::from_array(self.positions[e.v1 as usize]);
                let center = (a + b) * 0.5;
                let radius = a.distance(b) * 0.5;
                self.balls[ei] = [center.x, center.y, center.z, radius];
                enroll_grid(&self.grid, ei, cell_of(center, edge_cell), radius);
            }
        }

        if e_cnt > 1 {
            let positions = &self.positions;
            let moves = &self.moves;
            let edges = &self.edges;
            let balls = &self.balls;
            let grid = &self.grid;
            let flags = &self.flags;
            let counts = &self.counts;
            let contacts_ptr = self.contacts.as_mut_ptr() as usize;
            let contacts_cap = self.contacts.len();
            let base_reach = self.self_distance + CONTACT_SLACK;

            let check_edge_lane = |lane_id: usize| {
                let i = lane_id / SEARCH_LANES;
                let e = &edges[i];
                let (ex, ey) = (e.v0 as usize, e.v1 as usize);
                if !is_crowded(flags, ex) && !is_crowded(flags, ey) {
                    return;
                }
                let lane = (lane_id % SEARCH_LANES) as u32;
                let own = balls[i];
                let own_c = Vec3::new(own[0], own[1], own[2]);
                let home = cell_of(own_c, edge_cell);
                let mut k = lane;
                while k < 27 {
                    let cell = home + neighbor_offset(k);
                    if in_reach_grid(grid, own_c, cell, edge_cell, own[3] + widest) {
                        let mut n = first_in_grid(grid, cell);
                        while n != 0 {
                            let item = (n - 1) as usize;
                            if item > i && near_ball(own, balls[item], widest, cell, edge_cell) {
                                let f = &edges[item];
                                if f.v0 != e.v0 && f.v1 != e.v0 && f.v0 != e.v1 && f.v1 != e.v1 {
                                    let (fx, fy) = (f.v0 as usize, f.v1 as usize);
                                    let reach = base_reach
                                        + apart_move(moves, ex, fx)
                                            .max(apart_move(moves, ex, fy))
                                            .max(apart_move(moves, ey, fx))
                                            .max(apart_move(moves, ey, fy));
                                    if segment_distance(
                                        Vec3::from_array(positions[ex]),
                                        Vec3::from_array(positions[ey]),
                                        Vec3::from_array(positions[fx]),
                                        Vec3::from_array(positions[fy]),
                                    ) <= reach
                                        && !(is_tangled(flags, ex)
                                            && is_tangled(flags, ey)
                                            && is_tangled(flags, fx)
                                            && is_tangled(flags, fy))
                                    {
                                        let at = counts[0].fetch_add(1, Ordering::Relaxed) as usize;
                                        if at < contacts_cap {
                                            unsafe {
                                                *(contacts_ptr as *mut [u32; 4]).add(at) =
                                                    [e.v0 | EDGE_EDGE_BIT, e.v1, f.v0, f.v1];
                                            }
                                        }
                                    }
                                }
                            }
                            n = next_of_grid(grid, n);
                        }
                    }
                    k += SEARCH_LANES as u32;
                }
            };

            #[cfg(not(target_family = "wasm"))]
            (0..(e_cnt * SEARCH_LANES))
                .into_par_iter()
                .for_each(check_edge_lane);
            #[cfg(target_family = "wasm")]
            (0..(e_cnt * SEARCH_LANES)).for_each(check_edge_lane);
        }

        // limitCounts
        let c_cnt = (*self.counts[0].get_mut() as usize).min(self.contacts.len());
        let p_cnt = (*self.counts[1].get_mut() as usize).min(self.crossings.len());
        *self.counts[0].get_mut() = c_cnt as u32;
        *self.counts[1].get_mut() = p_cnt as u32;
    }

    // ------------------------------------------------------------------------
    // 自碰撞协同跟随、解纠缠、8-pass 推开与接触阻尼（contactSolve.wgsl）
    // ------------------------------------------------------------------------

    fn measure_start(&mut self) {
        let c_cnt = *self.counts[0].get_mut() as usize;
        if c_cnt == 0 {
            return;
        }
        let contacts = &self.contacts[..c_cnt];
        let prev = &self.prev_positions;
        let sep_out = &mut self.sep_at_start[..c_cnt];
        let gap_out = &mut self.gap_at_start[..c_cnt];

        #[cfg(not(target_family = "wasm"))]
        {
            sep_out
                .par_iter_mut()
                .zip(gap_out.par_iter_mut())
                .enumerate()
                .for_each(|(c, (sep, gap))| {
                    let (v, edge_edge) = decode_contact(contacts[c]);
                    let a = Vec3::from_array(prev[v[0]]);
                    let b = Vec3::from_array(prev[v[1]]);
                    let p = Vec3::from_array(prev[v[2]]);
                    let q = Vec3::from_array(prev[v[3]]);
                    *sep = separation_dist(edge_edge, a, b, p, q);
                    let g = measure_gap(edge_edge, a, b, p, q, false);
                    *gap = [g.normal.x, g.normal.y, g.normal.z, g.distance];
                });
        }
        #[cfg(target_family = "wasm")]
        {
            for c in 0..c_cnt {
                let (v, edge_edge) = decode_contact(contacts[c]);
                let a = Vec3::from_array(prev[v[0]]);
                let b = Vec3::from_array(prev[v[1]]);
                let p = Vec3::from_array(prev[v[2]]);
                let q = Vec3::from_array(prev[v[3]]);
                sep_out[c] = separation_dist(edge_edge, a, b, p, q);
                let g = measure_gap(edge_edge, a, b, p, q, false);
                gap_out[c] = [g.normal.x, g.normal.y, g.normal.z, g.distance];
            }
        }
    }

    fn follow_together(&mut self) {
        let c_cnt = *self.counts[0].get_mut() as usize;
        if c_cnt == 0 {
            return;
        }
        let contacts = &self.contacts[..c_cnt];
        let led = &self.led;
        let sep = &self.sep_at_start[..c_cnt];
        let inv_mass = &self.inv_mass;
        let sum = &self.sum;

        let step_contact = |c: usize| {
            let (v, edge_edge) = decode_contact(contacts[c]);
            let l0 = Vec3::new(led[v[0]][0], led[v[0]][1], led[v[0]][2]);
            let l1 = Vec3::new(led[v[1]][0], led[v[1]][1], led[v[1]][2]);
            let l2 = Vec3::new(led[v[2]][0], led[v[2]][1], led[v[2]][2]);
            let l3 = Vec3::new(led[v[3]][0], led[v[3]][1], led[v[3]][2]);
            let apart = spread_dist(edge_edge, l0, l1, l2, l3);
            let room = sep[c] * DRIFT_RATIO;
            if apart <= room {
                return;
            }
            let pinned = [
                if inv_mass[v[0]] == 0.0 { 1.0 } else { 0.0 },
                if inv_mass[v[1]] == 0.0 { 1.0 } else { 0.0 },
                if inv_mass[v[2]] == 0.0 { 1.0 } else { 0.0 },
                if inv_mass[v[3]] == 0.0 { 1.0 } else { 0.0 },
            ];
            let fixed = pinned[0] + pinned[1] + pinned[2] + pinned[3];
            let share = if fixed > 0.0 {
                [
                    pinned[0] / fixed,
                    pinned[1] / fixed,
                    pinned[2] / fixed,
                    pinned[3] / fixed,
                ]
            } else {
                [0.25; 4]
            };
            let ls = [l0, l1, l2, l3];
            let together = l0 * share[0] + l1 * share[1] + l2 * share[2] + l3 * share[3];
            let ratio = 1.0 - room / apart;
            for k in 0..4 {
                if pinned[k] == 0.0 {
                    accumulate_fixed(sum, v[k], (together - ls[k]) * ratio, FIXED_POS);
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        (0..c_cnt).into_par_iter().for_each(step_contact);
        #[cfg(target_family = "wasm")]
        (0..c_cnt).for_each(step_contact);
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_together(
        &mut self,
        substep: u32,
        substeps: u32,
        floor_y: f32,
        stool_z: f32,
        stool_from: f32,
        stool_to: f32,
        has_board: bool,
    ) {
        let t = substep as f32 / substeps.max(1) as f32;
        let top = stool_from + (stool_to - stool_from) * t;
        for i in 0..self.positions.len() {
            let delta = collect_fixed_mut(&mut self.sum, i, FIXED_POS);
            let mut movement = Vec3::new(self.led[i][0], self.led[i][1], self.led[i][2]) + delta;
            let prev_p = Vec3::from_array(self.prev_positions[i]);
            movement += board_correction(
                prev_p + movement,
                has_board,
                top,
                floor_y,
                stool_z,
                self.thickness,
                self.friction,
            );
            self.led[i] = [
                movement.x,
                movement.y.max(floor_y - prev_p.y),
                movement.z,
                0.0,
            ];
        }
    }

    fn bound_moves(&mut self) {
        let c_cnt = *self.counts[0].get_mut() as usize;
        if c_cnt == 0 {
            return;
        }
        let contacts = &self.contacts[..c_cnt];
        let led = &self.led;
        let sep = &self.sep_at_start[..c_cnt];
        let bound = &self.bound;
        let touching = &mut self.touching[..c_cnt];

        #[cfg(not(target_family = "wasm"))]
        {
            touching.par_iter_mut().enumerate().for_each(|(c, tch)| {
                *tch = [0.0; 4];
                let (v, edge_edge) = decode_contact(contacts[c]);
                let m0 = Vec3::new(led[v[0]][0], led[v[0]][1], led[v[0]][2]);
                let m1 = Vec3::new(led[v[1]][0], led[v[1]][1], led[v[1]][2]);
                let m2 = Vec3::new(led[v[2]][0], led[v[2]][1], led[v[2]][2]);
                let m3 = Vec3::new(led[v[3]][0], led[v[3]][1], led[v[3]][2]);
                let drift = spread_dist(edge_edge, m0, m1, m2, m3);
                let room = ((sep[c] - drift).max(0.0) * SHARE_GAP * 0.5 * FIXED_POS) as u32;
                for &vi in &v {
                    bound[vi].fetch_min(room, Ordering::Relaxed);
                }
            });
        }
        #[cfg(target_family = "wasm")]
        {
            for c in 0..c_cnt {
                touching[c] = [0.0; 4];
                let (v, edge_edge) = decode_contact(contacts[c]);
                let m0 = Vec3::new(led[v[0]][0], led[v[0]][1], led[v[0]][2]);
                let m1 = Vec3::new(led[v[1]][0], led[v[1]][1], led[v[1]][2]);
                let m2 = Vec3::new(led[v[2]][0], led[v[2]][1], led[v[2]][2]);
                let m3 = Vec3::new(led[v[3]][0], led[v[3]][1], led[v[3]][2]);
                let drift = spread_dist(edge_edge, m0, m1, m2, m3);
                let room = ((sep[c] - drift).max(0.0) * SHARE_GAP * 0.5 * FIXED_POS) as u32;
                for &vi in &v {
                    bound[vi].fetch_min(room, Ordering::Relaxed);
                }
            }
        }
    }

    fn untangle(&mut self) {
        let p_cnt = *self.counts[1].get_mut() as usize;
        if p_cnt == 0 {
            return;
        }
        let crossings = &self.crossings[..p_cnt];
        let edges = &self.edges;
        let faces = &self.faces;
        let positions = &self.positions;
        let inv_mass = &self.inv_mass;
        let sum = &self.sum;

        let step_crossing = |c: usize| {
            let [ei, fi] = crossings[c];
            let e = &edges[ei as usize];
            let f = faces[fi as usize];
            let (ia, ib) = (e.v0 as usize, e.v1 as usize);
            let a = Vec3::from_array(positions[ia]);
            let b = Vec3::from_array(positions[ib]);
            let hit = pierce_segment_tri(
                a,
                b,
                Vec3::from_array(positions[f[0] as usize]),
                Vec3::from_array(positions[f[1] as usize]),
                Vec3::from_array(positions[f[2] as usize]),
            );
            if !hit.valid {
                return;
            }
            let n = hit.normal;
            let along = (b - a).normalize_or_zero();
            let en = along.dot(n);
            let steep = if en.abs() < GRAZING_SIN {
                if en < 0.0 { -GRAZING_SIN } else { GRAZING_SIN }
            } else {
                en
            };
            let mut g = Vec3::ZERO;
            for opp in [e.opp0, e.opp1] {
                if opp == NO_VERTEX {
                    continue;
                }
                let m = along.cross(Vec3::from_array(positions[opp as usize]) - a);
                let mut r = m.cross(n);
                let l = r.length();
                if l < 1e-9 {
                    continue;
                }
                let sign = if r.dot(m.cross(along)) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                r *= sign / l;
                g += r - n * (2.0 * along.dot(r) / steep);
            }
            let l = g.length();
            let wa = inv_mass[ia];
            let wb = inv_mass[ib];
            let wf = Vec3::new(
                inv_mass[f[0] as usize],
                inv_mass[f[1] as usize],
                inv_mass[f[2] as usize],
            );
            let total = wa * (1.0 - hit.s) * (1.0 - hit.s)
                + wb * hit.s * hit.s
                + wf.dot(hit.weight * hit.weight);
            if l < 1e-9 || total <= 0.0 {
                return;
            }
            let by = g * (UNTANGLE_STEP / (l * total));
            accumulate_fixed(sum, ia, by * (wa * (1.0 - hit.s)), FIXED_POS);
            accumulate_fixed(sum, ib, by * (wb * hit.s), FIXED_POS);
            let hw = hit.weight.to_array();
            let wfa = wf.to_array();
            for k in 0..3 {
                accumulate_fixed(sum, f[k] as usize, -by * (wfa[k] * hw[k]), FIXED_POS);
            }
        };

        #[cfg(not(target_family = "wasm"))]
        (0..p_cnt).into_par_iter().for_each(step_crossing);
        #[cfg(target_family = "wasm")]
        (0..p_cnt).for_each(step_crossing);
    }

    fn push_apart(&mut self, compression: f32) {
        let c_cnt = *self.counts[0].get_mut() as usize;
        if c_cnt == 0 {
            return;
        }
        let contacts = &self.contacts[..c_cnt];
        let positions = &self.positions;
        let inv_mass = &self.inv_mass;
        let rest_pos = &self.rest_pos;
        let led = &self.led;
        let gap_at_start = &self.gap_at_start[..c_cnt];
        let touching = &mut self.touching[..c_cnt];
        let sum = &self.sum;
        let self_distance = self.self_distance;

        let push_one = |c: usize, tch: &mut [f32; 4]| {
            let (v, edge_edge) = decode_contact(contacts[c]);
            if led[v[0]][3] + led[v[1]][3] + led[v[2]][3] + led[v[3]][3] == 4.0 && *tch == [0.0; 4]
            {
                return;
            }
            let mut gap = measure_gap(
                edge_edge,
                Vec3::from_array(positions[v[0]]),
                Vec3::from_array(positions[v[1]]),
                Vec3::from_array(positions[v[2]]),
                Vec3::from_array(positions[v[3]]),
                true,
            );
            if !gap.valid {
                return;
            }
            let before = gap_at_start[c];
            let before_n = Vec3::new(before[0], before[1], before[2]);
            if before_n.length_squared() == 0.0 {
                return;
            }
            if (gap.normal.dot(before_n) < 0.0) != (before[3] < 0.0) {
                gap.normal = -gap.normal;
                gap.distance = -gap.distance;
            }
            let w = Vec4::new(
                inv_mass[v[0]],
                inv_mass[v[1]],
                inv_mass[v[2]],
                inv_mass[v[3]],
            );
            let total = w.dot(gap.weight * gap.weight);
            if total <= 0.0 {
                return;
            }
            let rw = Vec4::new(
                rest_pos[v[0]][3],
                rest_pos[v[1]][3],
                rest_pos[v[2]][3],
                rest_pos[v[3]][3],
            );
            let mask = Vec4::new(
                if rw.x <= 0.0 { 1.0 } else { 0.0 },
                if rw.y <= 0.0 { 1.0 } else { 0.0 },
                if rw.z <= 0.0 { 1.0 } else { 0.0 },
                if rw.w <= 0.0 { 1.0 } else { 0.0 },
            );
            let abs_gw = gap.weight.abs();
            let overlap = (abs_gw.dot(mask) - 1.0).max(0.0);
            let button = abs_gw.dot((-rw).max(Vec4::ZERO));

            // 腰头等固定缝边连续间距过渡
            let movable_mask = Vec4::new(
                if w.x > 0.0 { 1.0 } else { 0.0 },
                if w.y > 0.0 { 1.0 } else { 0.0 },
                if w.z > 0.0 { 1.0 } else { 0.0 },
                if w.w > 0.0 { 1.0 } else { 0.0 },
            );
            let movable = abs_gw.dot(movable_mask);
            let spacing = if movable >= 1.0 {
                self_distance
            } else {
                let rest_sep = separation_dist(
                    edge_edge,
                    Vec3::new(rest_pos[v[0]][0], rest_pos[v[0]][1], rest_pos[v[0]][2]),
                    Vec3::new(rest_pos[v[1]][0], rest_pos[v[1]][1], rest_pos[v[1]][2]),
                    Vec3::new(rest_pos[v[2]][0], rest_pos[v[2]][1], rest_pos[v[2]][2]),
                    Vec3::new(rest_pos[v[3]][0], rest_pos[v[3]][1], rest_pos[v[3]][2]),
                );
                let base = self_distance.min(rest_sep);
                base + (self_distance - base) * (movable * movable)
            };

            let free = spacing + ((PLACKET_GAP + button) - spacing) * overlap;
            let limit = spacing + ((COMPRESSED_GAP + button) - spacing) * overlap;
            let recovery = before[3].abs() + RECOVERY_MAX;
            let elastic = (free - gap.distance) * total / (total + compression * overlap);
            let depth = (recovery - gap.distance).min((limit - gap.distance).max(elastic));
            if depth <= 0.0 {
                return;
            }
            *tch = gap.weight.to_array();
            let wa = w.to_array();
            let gwa = gap.weight.to_array();
            for k in 0..4 {
                if wa[k] > 0.0 {
                    accumulate_fixed(
                        sum,
                        v[k],
                        gap.normal * (wa[k] * gwa[k] * depth / total),
                        FIXED_POS,
                    );
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        {
            touching
                .par_iter_mut()
                .enumerate()
                .for_each(|(c, tch)| push_one(c, tch));
        }
        #[cfg(target_family = "wasm")]
        {
            for (c, tch) in touching.iter_mut().enumerate() {
                push_one(c, tch);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_pushes(
        &mut self,
        substep: u32,
        substeps: u32,
        interval: u32,
        search_interval: f32,
        floor_y: f32,
        stool_z: f32,
        stool_from: f32,
        stool_to: f32,
        has_board: bool,
    ) {
        let share = (((substep - 1) % interval) as f32 + 1.0) / search_interval;
        let t = substep as f32 / substeps.max(1) as f32;
        let top = stool_from + (stool_to - stool_from) * t;

        for i in 0..self.positions.len() {
            let by = collect_fixed_mut(&mut self.sum, i, FIXED_POS);
            let room = *self.bound[i].get_mut();
            if self.inv_mass[i] <= 0.0 {
                continue;
            }
            let cur = Vec3::from_array(self.positions[i]);
            let start = Vec3::from_array(self.searched[i]) + self.moves[i].led * share;
            let own = self.moves[i].own;
            let candidate = cur + by;
            let proposed = candidate
                + board_correction(
                    candidate,
                    has_board,
                    top,
                    floor_y,
                    stool_z,
                    self.thickness,
                    self.friction,
                );
            let gone =
                ((proposed - start).dot(own) / own.length_squared().max(1e-12)).clamp(0.0, share);
            let mut p = within_sphere(proposed, start + own * gone, CONTACT_SLACK * 0.5);
            if room != FREE_BOUND {
                let led_p = Vec3::from_array(self.prev_positions[i])
                    + Vec3::new(self.led[i][0], self.led[i][1], self.led[i][2]);
                p = within_sphere(p, led_p, room as f32 / FIXED_POS);
            }
            self.led[i][3] = if p == cur { 1.0 } else { 0.0 };
            self.positions[i] = p.to_array();
        }
    }

    fn sweep_drag(&mut self) {
        let c_cnt = *self.counts[0].get_mut() as usize;
        if c_cnt == 0 {
            return;
        }
        let contacts = &self.contacts[..c_cnt];
        let positions = &self.positions;
        let prev = &self.prev_positions;
        let carried = &self.carried_scratch;
        let sep = &self.sep_at_start[..c_cnt];
        let gap_at_start = &self.gap_at_start[..c_cnt];
        let sum = &self.sum;

        let sweep_one = |c: usize| {
            let (v, edge_edge) = decode_contact(contacts[c]);
            let gap = gap_at_start[c];
            let gap_n = Vec3::new(gap[0], gap[1], gap[2]);
            let gap_w = gap[3];
            let drift = spread_dist(
                edge_edge,
                Vec3::from_array(carried[v[0]]),
                Vec3::from_array(carried[v[1]]),
                Vec3::from_array(carried[v[2]]),
                Vec3::from_array(carried[v[3]]),
            );
            let room = (sep[c] - drift).max(0.0) * SHARE_GAP * 0.5;
            let normal_room = (gap_w.abs() - drift) * SHARE_GAP * 0.5;
            let mut radial = [1.0f32; 4];
            let mut projected = [1.0f32; 4];
            let gap_sgn = if gap_w > 0.0 {
                1.0
            } else if gap_w < 0.0 {
                -1.0
            } else {
                0.0
            };
            for k in 0..4 {
                let i = v[k];
                let disp = Vec3::from_array(positions[i])
                    - Vec3::from_array(prev[i])
                    - Vec3::from_array(carried[i]);
                let tr = disp.length();
                let side = if k == 0 || (k == 1 && edge_edge) {
                    1.0
                } else {
                    -1.0
                };
                let closing = -side * gap_sgn * disp.dot(gap_n);
                if tr > room && tr > 1e-12 {
                    radial[k] = room / tr;
                }
                if normal_room > 0.0 && closing > normal_room {
                    projected[k] = normal_room / closing;
                }
            }
            let sum_proj: f32 = projected.iter().sum();
            let sum_rad: f32 = radial.iter().sum();
            let safe = if normal_room > 0.0 && sum_proj > sum_rad {
                projected
            } else {
                radial
            };
            for k in 0..4 {
                if safe[k] < 1.0 {
                    let undo = ((1.0 - safe[k]) * FIXED_POS).ceil() as i32;
                    sum[v[k] * 4].fetch_max(undo, Ordering::Relaxed);
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        (0..c_cnt).into_par_iter().for_each(sweep_one);
        #[cfg(target_family = "wasm")]
        (0..c_cnt).for_each(sweep_one);
    }

    fn limit_drag(&mut self) {
        for i in 0..self.positions.len() {
            let undo = std::mem::replace(self.sum[i * 4].get_mut(), 0);
            if undo <= 0 || self.inv_mass[i] <= 0.0 {
                continue;
            }
            let base = Vec3::from_array(self.prev_positions[i])
                + Vec3::from_array(self.carried_scratch[i]);
            let cur = Vec3::from_array(self.positions[i]);
            let alpha = (undo as f32 / FIXED_POS).clamp(0.0, 1.0);
            self.positions[i] = cur.lerp(base, alpha).to_array();
        }
    }

    fn update_velocity(&mut self, h: f32) {
        let inv_h = 1.0 / h.max(1e-6);
        let pos = &self.positions;
        let prev = &self.prev_positions;
        #[cfg(not(target_family = "wasm"))]
        {
            self.velocities
                .par_iter_mut()
                .enumerate()
                .for_each(|(i, vel)| {
                    let v = (Vec3::from_array(pos[i]) - Vec3::from_array(prev[i])) * inv_h;
                    *vel = v.to_array();
                });
        }
        #[cfg(target_family = "wasm")]
        {
            for i in 0..self.velocities.len() {
                let v = (Vec3::from_array(pos[i]) - Vec3::from_array(prev[i])) * inv_h;
                self.velocities[i] = v.to_array();
            }
        }
    }

    fn damp_contacts(&mut self) {
        let c_cnt = *self.counts[0].get_mut() as usize;
        if c_cnt == 0 {
            return;
        }
        let contacts = &self.contacts[..c_cnt];
        let touching = &self.touching[..c_cnt];
        let positions = &self.positions;
        let velocities = &self.velocities;
        let inv_mass = &self.inv_mass;
        let rest_pos = &self.rest_pos;
        let friction = self.friction;
        let sum = &self.sum;

        let damp_one = |c: usize| {
            let k = Vec4::from_array(touching[c]);
            if k == Vec4::ZERO {
                return;
            }
            let (v, edge_edge) = decode_contact(contacts[c]);
            let w = Vec4::new(
                inv_mass[v[0]],
                inv_mass[v[1]],
                inv_mass[v[2]],
                inv_mass[v[3]],
            );
            let total = w.dot(k * k);
            if total <= 0.0 {
                return;
            }
            let mut relative = Vec3::from_array(velocities[v[0]]) * k.x
                + Vec3::from_array(velocities[v[1]]) * k.y
                + Vec3::from_array(velocities[v[2]]) * k.z
                + Vec3::from_array(velocities[v[3]]) * k.w;

            let mask = Vec4::new(
                if rest_pos[v[0]][3] <= 0.0 { 1.0 } else { 0.0 },
                if rest_pos[v[1]][3] <= 0.0 { 1.0 } else { 0.0 },
                if rest_pos[v[2]][3] <= 0.0 { 1.0 } else { 0.0 },
                if rest_pos[v[3]][3] <= 0.0 { 1.0 } else { 0.0 },
            );
            if k.abs().dot(mask) > 1.0 {
                let n = measure_gap(
                    edge_edge,
                    Vec3::from_array(positions[v[0]]),
                    Vec3::from_array(positions[v[1]]),
                    Vec3::from_array(positions[v[2]]),
                    Vec3::from_array(positions[v[3]]),
                    false,
                )
                .normal;
                let impact = relative.dot(n);
                let slide = relative - n * impact;
                relative = n * impact
                    + slide * (friction * impact.abs() / slide.length().max(1e-9)).min(1.0);
            }
            let wa = w.to_array();
            let ka = k.to_array();
            for i in 0..4 {
                if wa[i] > 0.0 {
                    accumulate_fixed(sum, v[i], -relative * (wa[i] * ka[i] / total), FIXED_SPEED);
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        (0..c_cnt).into_par_iter().for_each(damp_one);
        #[cfg(target_family = "wasm")]
        (0..c_cnt).for_each(damp_one);
    }

    fn apply_damping(&mut self) {
        for i in 0..self.positions.len() {
            if *self.sum[i * 4 + 3].get_mut() != 0 {
                *self.flags[i].get_mut() |= FLAG_TOUCHED;
            }
            let dv = collect_fixed_mut(&mut self.sum, i, FIXED_SPEED);
            if dv != Vec3::ZERO && self.inv_mass[i] > 0.0 {
                self.velocities[i] = (Vec3::from_array(self.velocities[i]) + dv).to_array();
            }
            *self.bound[i].get_mut() = FREE_BOUND;
        }
    }

    fn damp_internal_group(&mut self, start: usize, count: usize) {
        for e in &self.edges[start..start + count] {
            let wsum = e.inv_mass0 + e.inv_mass1;
            if wsum <= 1e-12 {
                continue;
            }
            let i0 = e.v0 as usize;
            let i1 = e.v1 as usize;
            let v0 = Vec3::from_array(self.velocities[i0]);
            let v1 = Vec3::from_array(self.velocities[i1]);
            let s = (v0 - v1) * (INTERNAL_DAMPING / wsum);
            if e.inv_mass0 > 0.0 {
                self.velocities[i0] = (v0 - s * e.inv_mass0).to_array();
            }
            if e.inv_mass1 > 0.0 {
                self.velocities[i1] = (v1 + s * e.inv_mass1).to_array();
            }
        }
    }
}

// ============================================================================
// 6. 几何、空间哈希与定点累加纯函数（1:1 contactGeometry.wgsl / contactFind.wgsl / support.wgsl）
// ============================================================================

#[inline]
fn limit_vec(v: Vec3, lim: f32) -> Vec3 {
    let l = v.length();
    if l > lim && l > 1e-9 {
        v * (lim / l)
    } else {
        v
    }
}

#[inline]
fn within_sphere(p: Vec3, center: Vec3, radius: f32) -> Vec3 {
    let away = p - center;
    center + away * (radius / away.length().max(1e-12)).min(1.0)
}

#[inline]
fn cell_of(p: Vec3, size: f32) -> IVec3 {
    IVec3::new(
        (p.x / size).floor() as i32,
        (p.y / size).floor() as i32,
        (p.z / size).floor() as i32,
    )
}

#[inline]
fn bucket_of(c: IVec3) -> usize {
    let h = (c.x as u32).wrapping_mul(92_837_111)
        ^ (c.y as u32).wrapping_mul(689_287_499)
        ^ (c.z as u32).wrapping_mul(283_923_481);
    (h as usize) & (GRID_TABLE_SIZE - 1)
}

#[inline]
fn neighbor_offset(k: u32) -> IVec3 {
    IVec3::new(
        (k % 3) as i32 - 1,
        ((k / 3) % 3) as i32 - 1,
        (k / 9) as i32 - 1,
    )
}

#[inline]
fn enroll_grid(grid: &[AtomicU32], item: usize, cell: IVec3, radius: f32) {
    let bucket = bucket_of(cell);
    let prev = grid[bucket].swap((item + 1) as u32, Ordering::Relaxed);
    grid[GRID_HEADERS + item].store(prev, Ordering::Relaxed);
    if radius > 0.0 {
        grid[GRID_TABLE_SIZE + bucket].fetch_max(radius.to_bits(), Ordering::Relaxed);
    }
}

#[inline]
fn first_in_grid(grid: &[AtomicU32], cell: IVec3) -> u32 {
    grid[bucket_of(cell)].load(Ordering::Relaxed)
}

#[inline]
fn next_of_grid(grid: &[AtomicU32], n: u32) -> u32 {
    grid[GRID_HEADERS + (n - 1) as usize].load(Ordering::Relaxed)
}

#[inline]
fn in_reach_grid(grid: &[AtomicU32], center: Vec3, cell: IVec3, size: f32, radius: f32) -> bool {
    let cell_center = (cell.as_vec3() + Vec3::splat(0.5)) * size;
    let d = ((center - cell_center).abs() - Vec3::splat(0.5 * size)).max(Vec3::ZERO);
    let max_r = f32::from_bits(grid[GRID_TABLE_SIZE + bucket_of(cell)].load(Ordering::Relaxed));
    let reach = radius + max_r;
    d.length_squared() <= reach * reach
}

#[inline]
fn near_ball(own: [f32; 4], ball: [f32; 4], reach: f32, cell: IVec3, size: f32) -> bool {
    let bc = Vec3::new(ball[0], ball[1], ball[2]);
    let d = Vec3::new(own[0], own[1], own[2]) - bc;
    let far = own[3] + ball[3] + reach;
    d.length_squared() <= far * far && cell_of(bc, size) == cell
}

#[inline]
fn is_crowded(flags: &[AtomicU32], v: usize) -> bool {
    (flags[v].load(Ordering::Relaxed) & FLAG_CROWDED) != 0
}

#[inline]
fn is_tangled(flags: &[AtomicU32], v: usize) -> bool {
    (flags[v].load(Ordering::Relaxed) & FLAG_TANGLED) != 0
}

#[inline]
fn apart_move(moves: &[MoveVec], a: usize, b: usize) -> f32 {
    let p = moves[a].own;
    let q = moves[b].own;
    moves[a].led.distance(moves[b].led) + p.distance(q).max(p.length().max(q.length()))
}

#[inline]
fn decode_contact(raw: [u32; 4]) -> ([usize; 4], bool) {
    let edge_edge = (raw[0] & EDGE_EDGE_BIT) != 0;
    (
        [
            (raw[0] & !EDGE_EDGE_BIT) as usize,
            raw[1] as usize,
            raw[2] as usize,
            raw[3] as usize,
        ],
        edge_edge,
    )
}

#[inline]
fn accumulate_fixed(sum: &[AtomicI32], v: usize, by: Vec3, unit: f32) {
    let qx = (by.x * unit).round() as i32;
    let qy = (by.y * unit).round() as i32;
    let qz = (by.z * unit).round() as i32;
    let base = v * 4;
    sum[base].fetch_add(qx, Ordering::Relaxed);
    sum[base + 1].fetch_add(qy, Ordering::Relaxed);
    sum[base + 2].fetch_add(qz, Ordering::Relaxed);
    sum[base + 3].fetch_add(1, Ordering::Relaxed);
}

#[inline]
fn collect_fixed_mut(sum: &mut [AtomicI32], v: usize, unit: f32) -> Vec3 {
    let base = v * 4;
    let n = std::mem::replace(sum[base + 3].get_mut(), 0);
    if n == 0 {
        *sum[base].get_mut() = 0;
        *sum[base + 1].get_mut() = 0;
        *sum[base + 2].get_mut() = 0;
        return Vec3::ZERO;
    }
    let qx = std::mem::replace(sum[base].get_mut(), 0) as f32;
    let qy = std::mem::replace(sum[base + 1].get_mut(), 0) as f32;
    let qz = std::mem::replace(sum[base + 2].get_mut(), 0) as f32;
    Vec3::new(qx, qy, qz) / (unit * (n.max(1) as f32))
}

#[inline]
fn face_gap(p: Vec3, a: Vec3, b: Vec3, c: Vec3, inside: bool) -> GapResult {
    let u = b - a;
    let v = c - a;
    let w = p - a;
    let n = u.cross(v);
    let l = n.length();
    if l < 1e-9 {
        return GapResult::default();
    }
    let normal = n / l;
    let beta = w.cross(v).dot(normal) / l;
    let gamma = u.cross(w).dot(normal) / l;
    GapResult {
        normal,
        distance: w.dot(normal),
        weight: Vec4::new(1.0, beta + gamma - 1.0, -beta, -gamma),
        valid: !inside || (beta >= 0.0 && gamma >= 0.0 && beta + gamma <= 1.0),
    }
}

#[inline]
fn edge_gap(a: Vec3, b: Vec3, p: Vec3, q: Vec3, inside: bool) -> GapResult {
    let u = b - a;
    let v = q - p;
    let r = a - p;
    let uu = u.length_squared();
    let vv = v.length_squared();
    let uv = u.dot(v);
    let n = u.cross(v);
    let n2 = n.length_squared();
    if n2 <= PARALLEL_SIN * PARALLEL_SIN * uu * vv {
        return GapResult::default();
    }
    let ur = u.dot(r);
    let vr = v.dot(r);
    let s = (uv * vr - vv * ur) / n2;
    let t = (uu * vr - uv * ur) / n2;
    let normal = n / n2.sqrt();
    GapResult {
        normal,
        distance: r.dot(normal),
        weight: Vec4::new(1.0 - s, s, t - 1.0, -t),
        valid: !inside || ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)),
    }
}

#[inline]
fn measure_gap(edge_edge: bool, a: Vec3, b: Vec3, c: Vec3, d: Vec3, inside: bool) -> GapResult {
    if edge_edge {
        edge_gap(a, b, c, d, inside)
    } else {
        face_gap(a, b, c, d, inside)
    }
}

#[inline]
fn segment_distance(a: Vec3, b: Vec3, p: Vec3, q: Vec3) -> f32 {
    let u = b - a;
    let v = q - p;
    let r = a - p;
    let uu = u.length_squared();
    let vv = v.length_squared();
    let uv = u.dot(v);
    let ur = u.dot(r);
    let vr = v.dot(r);
    let n2 = uu * vv - uv * uv;
    let mut s = if n2 > 1e-6 * uu * vv {
        ((uv * vr - ur * vv) / n2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = if vv > 1e-18 { (uv * s + vr) / vv } else { 0.0 };
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = if uu > 1e-18 {
            ((uv * t - ur) / uu).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    (r + u * s - v * t).length()
}

#[inline]
fn point_segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let u = b - a;
    let uu = u.length_squared();
    let t = if uu > 1e-18 {
        ((p - a).dot(u) / uu).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - u * t).length()
}

#[inline]
fn triangle_distance(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let g = face_gap(p, a, b, c, true);
    if g.valid {
        return g.distance.abs();
    }
    point_segment_distance(p, a, b)
        .min(point_segment_distance(p, b, c))
        .min(point_segment_distance(p, c, a))
}

#[inline]
fn separation_dist(edge_edge: bool, a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    if edge_edge {
        segment_distance(a, b, c, d)
    } else {
        triangle_distance(a, b, c, d)
    }
}

#[inline]
fn spread_dist(edge_edge: bool, a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    let first = a.distance(c).max(a.distance(d));
    let second = if edge_edge {
        b.distance(c).max(b.distance(d))
    } else {
        a.distance(b)
    };
    first.max(second)
}

#[inline]
fn pierce_segment_tri(a: Vec3, b: Vec3, p: Vec3, q: Vec3, r: Vec3) -> HitResult {
    let u = q - p;
    let v = r - p;
    let n = u.cross(v);
    let l = n.length();
    if l < 1e-9 {
        return HitResult::default();
    }
    let normal = n / l;
    let da = normal.dot(a - p);
    let db = normal.dot(b - p);
    if da * db >= 0.0 {
        return HitResult::default();
    }
    let s = da / (da - db);
    let w = a.lerp(b, s) - p;
    let kq = w.cross(v).dot(normal) / l;
    let kr = u.cross(w).dot(normal) / l;
    HitResult {
        normal,
        s,
        weight: Vec3::new(1.0 - kq - kr, kq, kr),
        valid: kq >= 0.0 && kr >= 0.0 && kq + kr <= 1.0,
    }
}

#[inline]
fn apply_rest_friction(
    p: Vec3,
    from_p: Vec3,
    normal: Vec3,
    depth: f32,
    drift: Vec3,
    friction: f32,
) -> Vec3 {
    let out_p = p + normal * depth;
    let moved = out_p - from_p - drift;
    let slide = moved - normal * moved.dot(normal);
    let dist = slide.length();
    if dist <= 1e-12 {
        return out_p;
    }
    out_p - slide * (friction * depth / dist).min(1.0)
}

#[inline]
fn collide_board(
    p: Vec3,
    prev_p: Vec3,
    top: f32,
    stool_z: f32,
    drift: Vec3,
    thickness: f32,
    friction: f32,
) -> (Vec3, bool) {
    let r = BOARD_ROUND;
    let bx = BOARD_WIDTH * 0.5;
    let by = BOARD_HEIGHT * 0.5;
    let bz = BOARD_DEPTH * 0.5;
    let delta = p - Vec3::new(0.0, top - by, stool_z);
    let q = delta.abs() - Vec3::new(bx, by, bz) + Vec3::splat(r);
    let outside = q.max(Vec3::ZERO);
    let d = outside.length();
    let nearest = q.x.max(q.y).max(q.z);
    let depth = thickness + r - d - nearest.min(0.0);
    if depth <= 0.0 {
        return (p, false);
    }
    let n = if d > 0.0 {
        outside / d
    } else if nearest == q.x {
        Vec3::X
    } else if nearest == q.z {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let sgn = Vec3::new(
        if delta.x >= 0.0 { 1.0 } else { -1.0 },
        if delta.y >= 0.0 { 1.0 } else { -1.0 },
        if delta.z >= 0.0 { 1.0 } else { -1.0 },
    );
    (
        apply_rest_friction(p, prev_p, n * sgn, depth, drift, friction),
        true,
    )
}

#[inline]
fn board_correction(
    p: Vec3,
    has_board: bool,
    top: f32,
    floor_y: f32,
    stool_z: f32,
    thickness: f32,
    friction: f32,
) -> Vec3 {
    if has_board && top > floor_y {
        let by = BOARD_HEIGHT * 0.5;
        if (p.y - top + by).abs() < by + thickness {
            let (np, _) = collide_board(p, p, top, stool_z, Vec3::ZERO, thickness, friction);
            return np - p;
        }
    }
    Vec3::ZERO
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handref::garment::torso::{
        SupportMode, figure_for, rest_torso_angles, torso_forward_kinematics,
    };
    use crate::handref::types::UpperFigure;

    #[test]
    fn solver_constants_and_time_stepping_match_handref() {
        assert!((SUBSTEP_DT - 1.0 / 600.0).abs() < 1e-9);
        assert_eq!(MAX_SUBSTEPS, 12);
        assert_eq!(DEFAULT_SUBSTEPS, 10);
        assert_eq!(compute_substeps(1.0 / 60.0), 10);
        assert_eq!(compute_substeps(0.1), 12);
        assert!((step_duration(1.0 / 60.0) - 10.0 / 600.0).abs() < 1e-7);
        assert!((INTERNAL_DAMPING - 0.30).abs() < 1e-7);
        assert!((COMPRESSION_COMPLIANCE - 0.40).abs() < 1e-7);
        assert!((SHANK_LENGTH - 0.0014).abs() < 1e-7);
        assert_eq!(RELEASE_STEPS, 240);
        assert!((RELEASE_FORCE - 0.045).abs() < 1e-7);
        assert!((compute_drag(1.2, SUBSTEP_DT) - (1.0 - 1.2 * SUBSTEP_DT)).abs() < 1e-7);
        assert_eq!(compute_drag(1000.0, 0.01), 0.0);
    }

    #[test]
    fn solver_topology_woven_elements_directional_warp_lined_and_folds() {
        // 3 个相连三角形（5 个 3D 顶点，其中 Tri0 与 Tri1 在 2D 裁片相连但衬布刚度不同，
        // Tri1 与 Tri2 通过缝线拼接且处于 collar_start 之上并带折角）：
        // Tri0: (0, 1, 2)  tri_stiffness = 4.0
        // Tri1: (1, 3, 2)  tri_stiffness = 1.0, fold along (1, 2)
        // Tri2: (3, 4, 2)  seam along (3, 2) (different cut_index), v4 >= collar_start (= 4)
        let positions = vec![
            [0.00, 0.00, 0.00], // 0
            [0.04, 0.00, 0.00], // 1
            [0.00, 0.04, 0.00], // 2
            [0.04, 0.04, 0.00], // 3
            [0.06, 0.04, 0.02], // 4 (angled collar flap)
        ];
        let index = vec![0, 1, 2, 1, 3, 2, 3, 4, 2];
        // Tri0 & Tri1 share cut vertices 0..4; Tri2 is a separate cut piece (cut vertices 4, 5, 6) -> seam on edge (2, 3)
        let cut_uv = vec![
            [0.00, 0.00], // cut 0 -> v0
            [0.04, 0.00], // cut 1 -> v1
            [0.00, 0.04], // cut 2 -> v2
            [0.04, 0.04], // cut 3 -> v3
            [0.04, 0.04], // cut 4 -> v3 (piece 2)
            [0.08, 0.04], // cut 5 -> v4 (piece 2)
            [0.00, 0.04], // cut 6 -> v2 (piece 2)
        ];
        let cut_index = vec![0, 1, 2, 1, 3, 2, 4, 5, 6];
        let gather: &[f32] = &[];
        let tri_stiffness = vec![4.0, 1.0, 1.0];
        let folds = vec![(1u32, 2u32, -0.6f32)];
        let cuff = vec![false; 5];
        let pinned = vec![true, false, false, false, false];
        let fasteners = vec![ClothFastener::standard(3, 1, 0, 2, 0, 2, 2, 0)];
        let open_buttons = vec![3u32];
        let overlap = vec![1u32];
        let leash = vec![0.0; 5];
        let backstop = vec![100.0; 5];

        let woven_fabric = ClothFabricSpec {
            density: 0.15,
            stretch_compliance: None,
            weave: Some(WeaveSpec {
                weft: 900.0,
                warp: 1400.0,
                shear: 85.0,
            }),
            warp_compression: 1.0,
            compression_compliance: COMPRESSION_COMPLIANCE,
            rigidity: 4.5e-5,
            sharpness: 0.7,
            thickness: 0.0012,
            friction: 0.3,
            damping: 1.2,
        };

        let topo_woven = build_cloth_topology(&ClothTopologyInput {
            index: &index,
            cut_index: &cut_index,
            cut_uv: &cut_uv,
            gather: &gather,
            tri_stiffness: &tri_stiffness,
            folds: &folds,
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &fasteners,
            open_buttons: &open_buttons,
            overlap: &overlap,
            positions: &positions,
            collar_start: 4,
            leash: &leash,
            backstop: &backstop,
            grounded: false,
            fabric: woven_fabric,
        });

        assert_eq!(topo_woven.weave_elements.len(), 3);
        assert!(!topo_woven.weave_groups.is_empty());
        // 每个独立分组内任意两个机织三角形不得共享自由顶点
        for g in &topo_woven.weave_groups {
            let mut seen = HashSet::new();
            for elem in &topo_woven.weave_elements[g.start..g.start + g.count] {
                for &vid in &elem.ids {
                    if !pinned[vid as usize] {
                        assert!(
                            seen.insert(vid),
                            "同一 weave_group 内出现了共享自由顶点 {vid}"
                        );
                    }
                }
                // 形函数梯度之和恒为 0
                let sum_du: f32 = elem.du.iter().sum();
                let sum_dv: f32 = elem.dv.iter().sum();
                assert!(sum_du.abs() < 1e-5);
                assert!(sum_dv.abs() < 1e-5);
            }
        }
        // Tri0 形函数梯度在正交局部 UV 下应精确恢复 u=(1,0,0), v=(0,1,0)
        let tri0 = topo_woven
            .weave_elements
            .iter()
            .find(|e| e.ids == [0, 1, 2])
            .expect("应包含 Tri0 机织单元");
        let a = Vec3::from_array(positions[0]);
        let b = Vec3::from_array(positions[1]);
        let c = Vec3::from_array(positions[2]);
        let u_vec = (b - a) * tri0.du[1] + (c - a) * tri0.du[2];
        let v_vec = (b - a) * tri0.dv[1] + (c - a) * tri0.dv[2];
        assert!((u_vec - Vec3::X).length() < 1e-5);
        assert!((v_vec - Vec3::Y).length() < 1e-5);

        // 检验铰链：机织衬布与无衬交界 (1, 2) 采用面积加权调和平均 2 / (1/4 + 1/1) = 1.6，
        // 故 yield_mult == lined * FOLD_YIELD == 32.0，且 rest_angle == -fold == +0.6
        assert_eq!(topo_woven.hinges.len(), 2);
        let fold_hinge = topo_woven
            .hinges
            .iter()
            .find(|h| (h.e0 == 1 && h.e1 == 2) || (h.e0 == 2 && h.e1 == 1))
            .expect("应包含 (1,2) 熨痕铰链");
        assert!((fold_hinge.yield_mult - 1.6 * FOLD_YIELD).abs() < 1e-4);
        assert!((fold_hinge.rest_angle - 0.6).abs() < 1e-5);

        // 缝线 + 翻领铰链 (2, 3)：w0/w1 中含顶点 4 >= collar_start，故 rest_angle 非零，等于初始二面角
        let seam_hinge = topo_woven
            .hinges
            .iter()
            .find(|h| (h.e0 == 2 && h.e1 == 3) || (h.e0 == 3 && h.e1 == 2))
            .expect("应包含 (2,3) 缝线翻领铰链");
        assert!(seam_hinge.rest_angle.abs() > 0.1);

        // rest_pos.w：叠层点 v1 为 0.0，解开纽扣点 v3 为 -(BUTTON_THICKNESS + SHANK_LENGTH)
        assert_eq!(topo_woven.rest_pos[1][3], 0.0);
        assert!((topo_woven.rest_pos[3][3] - (-(BUTTON_THICKNESS + SHANK_LENGTH))).abs() < 1e-6);

        // 检验非机织西裤面料经向受压柔度分解（warp_compression = 12.5）与纽扣附加质量
        let wool_fabric = ClothFabricSpec {
            weave: None,
            stretch_compliance: Some(1.0e-6),
            warp_compression: 12.5,
            ..woven_fabric
        };
        let topo_wool = build_cloth_topology(&ClothTopologyInput {
            index: &index,
            cut_index: &cut_index,
            cut_uv: &cut_uv,
            gather: &gather,
            tri_stiffness: &tri_stiffness,
            folds: &[],
            cuff: &cuff,
            pinned: &pinned,
            fasteners: &[],
            open_buttons: &[],
            overlap: &[],
            positions: &positions,
            collar_start: 5,
            leash: &leash,
            backstop: &backstop,
            grounded: false,
            fabric: wool_fabric,
        });
        assert!(topo_wool.weave_elements.is_empty());
        // 顶点 3 在有纽扣时质量更大（inv_mass 更小）
        let mass_with_btn = 1.0 / topo_woven.inv_mass[3];
        let mass_no_btn = 1.0 / topo_wool.inv_mass[3];
        assert!((mass_with_btn - mass_no_btn - BUTTON_MASS).abs() < 1e-6);

        // 水平纬向边 (0, 1) dv=0 -> compression=1 -> stiffness = 4.0 / 1.0 = 4.0
        // 竖直经向边 (0, 2) du=0 -> compression=12.5 -> stiffness = 4.0 / 12.5 = 0.32
        let weft_edge = topo_wool
            .edges
            .iter()
            .find(|e| (e.v0 == 0 && e.v1 == 1) || (e.v0 == 1 && e.v1 == 0))
            .unwrap();
        let warp_edge = topo_wool
            .edges
            .iter()
            .find(|e| (e.v0 == 0 && e.v1 == 2) || (e.v0 == 2 && e.v1 == 0))
            .unwrap();
        assert!((weft_edge.stiffness - 4.0).abs() < 1e-4);
        assert!((warp_edge.stiffness - 4.0 / 12.5).abs() < 1e-4);
    }

    #[test]
    fn solver_body_contacts_lead_and_support() {
        let fig = figure_for(BodyHalf::Upper, UpperFigure::Male);
        let angles0 = rest_torso_angles();
        let frames0 = torso_forward_kinematics(fig, &angles0, SupportMode::Stool);
        let mut body = BodyShape::new(fig, 0.0015);
        body.set_pose(&frames0);

        // 推动胸部前倾，制造非静止人台扫掠
        let mut angles1 = angles0;
        angles1[2] = 0.12;
        let frames1 = torso_forward_kinematics(fig, &angles1, SupportMode::Stool);
        body.set_pose(&frames1);

        let chest_pos = frames0.p[2];
        let probe = [chest_pos.x, chest_pos.y + 0.08, chest_pos.z + 0.11];
        let positions = vec![probe];
        let velocities = vec![[0.0, 0.0, -0.5]];
        let pinned = vec![false];

        let mut bc = BodyContacts::new(&pinned, 0.002, 0.003);
        bc.find(&body, &positions, &velocities, 1.0 / 60.0, GRIP_SPEED);

        // 手动验证 lead：当切平面向 +Z 扫掠 0.01m 而 carried 为 0 时，lead 会补齐 +Z 法向扫掠分量
        bc.planes[0] = BodyContactPlane {
            normal: [0.0, 0.0, 1.0],
            offset: -0.10,
            sweep: [0.0, 0.0, 0.012],
            active: true,
            mask: 1,
        };
        let mut carried_frame = vec![[0.0, 0.0, 0.002]];
        bc.lead(&mut carried_frame);
        assert!((carried_frame[0][2] - 0.012).abs() < 1e-6);

        // 验证 support：地面附近 (y = 0.02 < SUPPORT_RANGE = 0.09) 且锚点下移时自动分配向上支撑缓冲
        let floor_pts = vec![[0.0, 0.022, 0.0], [0.0, 0.45, STOOL_Z]];
        let mut carried_sub = vec![[0.0, -0.002, 0.0], [0.0, 0.0, 0.0]];
        support_carried_per_substep(&floor_pts, &mut carried_sub, 10, 0.002, 0.44, 0.03, false);
        assert!(
            carried_sub[0][1] > -0.002,
            "近地面下坠顶点应获得地面向上支撑补偿"
        );
        assert!(
            carried_sub[1][1] > 0.0,
            "圆凳上方过渡区顶点在凳面上升时应获得向上抬升补偿"
        );
    }
}
