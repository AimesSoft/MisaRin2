//! 连续点-面/边-边空间哈希自碰撞查找、多层跟随、解纠缠、排斥推开与阻尼。

use super::math::{
    accumulate_fixed, apart_move, board_correction, cell_of, collect_fixed_mut, decode_contact,
    enroll_grid, first_in_grid, in_reach_grid, is_crowded, is_tangled, measure_gap, near_ball,
    neighbor_offset, next_of_grid, pierce_segment_tri, segment_distance, separation_dist,
    spread_dist, triangle_distance, within_sphere,
};
use super::{
    COMPRESSED_GAP, CONTACT_SLACK, CpuClothSolver, DRIFT_RATIO, EDGE_EDGE_BIT, FIXED_POS,
    FIXED_SPEED, FLAG_CROWDED, FLAG_TANGLED, FLAG_TOUCHED, FOLDED_RATIO, FREE_BOUND, GRAZING_SIN,
    GRID_HEADERS, GRID_TABLE_SIZE, INTERNAL_DAMPING, NO_VERTEX, PLACKET_GAP, RECOVERY_MAX,
    SEARCH_LANES, SHARE_GAP, UNTANGLE_STEP,
};
use glam::{Vec3, Vec4};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::sync::atomic::Ordering;

impl CpuClothSolver {
    // ------------------------------------------------------------------------
    // 连续点-面 / 边-边空间哈希自碰撞查找（contactFind.wgsl）
    // ------------------------------------------------------------------------

    pub(super) fn find_all_contacts(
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

    pub(super) fn measure_start(&mut self) {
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

    pub(super) fn follow_together(&mut self) {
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
    pub(super) fn apply_together(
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

    pub(super) fn bound_moves(&mut self) {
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

    pub(super) fn untangle(&mut self) {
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

    pub(super) fn push_apart(&mut self, compression: f32) {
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
    pub(super) fn apply_pushes(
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

    pub(super) fn sweep_drag(&mut self) {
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

    pub(super) fn limit_drag(&mut self) {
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

    pub(super) fn update_velocity(&mut self, h: f32) {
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

    pub(super) fn damp_contacts(&mut self) {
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

    pub(super) fn apply_damping(&mut self) {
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

    pub(super) fn damp_internal_group(&mut self, start: usize, count: usize) {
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
