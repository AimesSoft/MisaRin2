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

mod collision;
mod constraints;
mod contacts;
mod math;
#[cfg(test)]
mod tests;
mod topology;

pub use contacts::{
    BodyContactPlane, BodyContacts, ClothStateSnapshot, ClothStepInput, RestDetector,
    compute_body_contact_planes, compute_body_contact_planes_with_grip, lead_carried_per_substep,
    support_carried_per_substep,
};
pub use topology::{
    BuiltClothTopology, ClothFabricSpec, ClothFastener, ClothTopologyInput, ClothTopologySpec,
    TopologyEdge, WeaveElement, WeaveSpec, build_cloth_topology, fold_angle, independent_groups,
};
pub(crate) use topology::{build_rest_pos_array, extract_legacy_edges_and_overlap};

use crate::handref::garment::pattern::{ButtonClosure, ClothPattern, HingeConstraint};
use crate::handref::garment::torso::{BOARD_Z, BodyHalf, STOOL_Z};
use glam::{Vec3, Vec4};
use std::collections::HashSet;
use std::f32::consts::SQRT_2;
use std::sync::atomic::{AtomicI32, AtomicU32};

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
}
