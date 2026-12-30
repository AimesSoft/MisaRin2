//! XPBD 约束投影、拽布控制、解扣释放与人台/支撑碰撞（`motion`/`stretch`/`weave`/`button`）。

use super::contacts::ClothStepInput;
use super::math::{apply_rest_friction, collide_board, limit_vec, within_sphere};
use super::{
    CONTACT_SLACK, CpuClothSolver, FLAG_TOUCHED, GRIP_PRESSURE, GRIP_TRAVEL_LIMIT, MAX_TRAVEL,
    MoveVec, RELEASE_FORCE, RELEASE_STEPS, SHANK_LENGTH,
};
use crate::handref::garment::pattern::{ButtonClosure, ClothDrag};
use crate::handref::garment::torso::{BOARD_HEIGHT, STOOL_RADIUS, STOOL_ROUND};
use glam::{Vec2, Vec3, Vec4};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering;

impl CpuClothSolver {
    // ------------------------------------------------------------------------
    // 辅助物理度量与拽布控制（motion.wgsl / stretch.wgsl / weave.wgsl / button.wgsl）
    // ------------------------------------------------------------------------

    pub(super) fn max_relative_speed(&self, h: f32) -> f32 {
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

    pub(super) fn compute_longest_edge(&self) -> f32 {
        let mut max_d2 = 0.0f32;
        for e in &self.edges {
            let a = Vec3::from_array(self.positions[e.v0 as usize]);
            let b = Vec3::from_array(self.positions[e.v1 as usize]);
            max_d2 = max_d2.max((a - b).length_squared());
        }
        max_d2.sqrt()
    }

    pub(super) fn needs_follow(&self, substeps: u32, anchors: &[[f32; 3]], grounded: bool) -> bool {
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
    pub(super) fn grip_step(&self, goal: Vec3, center: Vec3, h: f32, grip_travel: f32) -> Vec3 {
        let offset = (goal - center) * (1.0 - (-100.0 * h).exp());
        let lim = grip_travel.min(GRIP_TRAVEL_LIMIT);
        limit_vec(offset, lim)
    }

    pub(super) fn pull_fabric(&mut self, grip: &ClothDrag, h: f32, grip_travel: f32) {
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

    pub(super) fn hold_fabric(&mut self, grip: &ClothDrag, h: f32, grip_travel: f32) {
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

    pub(super) fn follow_anchors(&mut self) {
        for (dst, c) in self.led.iter_mut().zip(self.carried_scratch.iter()) {
            *dst = [c[0], c[1], c[2], 0.0];
        }
    }

    pub(super) fn follow_drag(&mut self, h: f32, grip_travel: f32) {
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

    pub(super) fn sweep_transport(&mut self) {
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

    pub(super) fn transport_group(&mut self, start: usize, count: usize) {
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

    pub(super) fn predict_moves(&mut self, h: f32, search_interval: f32, travel: f32) {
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
    pub(super) fn integrate(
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

    pub(super) fn release_buttons(&mut self, release_step_frame_start: u32, substep: u32, h: f32) {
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

    pub(super) fn sweep_weave(&mut self, reverse: bool, first: bool, h_scale: f32) {
        let ng = self.weave_groups.len();
        for gi in 0..ng {
            let idx = if reverse { ng - 1 - gi } else { gi };
            let (start, count) = self.weave_groups[idx];
            self.solve_weave_group(start, count, first, h_scale);
        }
    }

    /// 3×3 联合耦合对称线性方程组解算机织正交各向异性三角形单元（1:1 对齐 `weave.wgsl`）。
    pub(super) fn solve_weave_group(
        &mut self,
        start: usize,
        count: usize,
        first: bool,
        h_scale: f32,
    ) {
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

    pub(super) fn sweep_stretch(
        &mut self,
        reverse: bool,
        limit_only: bool,
        tension: f32,
        compression: f32,
    ) {
        let ng = self.edge_groups.len();
        for gi in 0..ng {
            let idx = if reverse { ng - 1 - gi } else { gi };
            let (start, count) = self.edge_groups[idx];
            self.solve_stretch_group(start, count, limit_only, tension, compression);
        }
    }

    pub(super) fn solve_stretch_group(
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

    pub(super) fn solve_bend_group(
        &mut self,
        start: usize,
        count: usize,
        bend_scale: f32,
        crease: f32,
    ) {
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

    pub(super) fn solve_button(&mut self, f: &ButtonClosure, tension: f32) {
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

    pub(super) fn constrain(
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
}
