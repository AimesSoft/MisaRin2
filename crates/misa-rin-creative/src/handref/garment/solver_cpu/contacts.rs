//! `BodyContacts` 连续切平面接触、`lead`/`support` 扫掠补偿、`ClothStepInput` 与 `RestDetector`。

use super::{CONTACT_SLACK, SUPPORT_RANGE};
use crate::handref::garment::pattern::{ButtonClosure, ClothDrag};
use crate::handref::garment::torso::{BodyShape, outside_seat};
use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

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
