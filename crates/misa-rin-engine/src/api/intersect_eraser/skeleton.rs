use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use super::{GraphEdge, GraphNode, JunctionCluster, OWNER_CLUSTER, OWNER_EDGE, OWNER_NONE};

/// Zhang-Suen 二值骨架细化（仅在 `1..rw-1, 1..rh-1` 内部执行）。
pub(super) fn zhang_suen_thin(solid: &[u8], rw: usize, rh: usize) -> Vec<u8> {
    thin_ink(solid.to_vec(), rw, rh, usize::MAX, false)
}

/// Only revisit spans whose 3x3 neighbourhood has changed since the same
/// subpass. A thick solid in a bucket reference should not force dozens of
/// full-canvas sweeps. The eraser still thins to convergence.
pub(in crate::api) fn thin_ink(
    mut img: Vec<u8>,
    rw: usize,
    rh: usize,
    passes: usize,
    keep_caps: bool,
) -> Vec<u8> {
    const SPAN: usize = 32;
    let cols = rw.div_ceil(SPAN);
    let mut dirty = vec![0b11u8; cols * rh];
    let mut to_remove = Vec::with_capacity(256);
    for _ in 0..passes {
        let mut changed = false;
        for step in 0..2 {
            to_remove.clear();
            let bit = 1 << step;
            for y in 1..rh - 1 {
                let row = y * rw;
                for (col, flags) in dirty[y * cols..(y + 1) * cols].iter_mut().enumerate() {
                    if *flags & bit == 0 {
                        continue;
                    }
                    *flags &= !bit;
                    let x0 = col * SPAN;
                    for x in x0.max(1)..(x0 + SPAN).min(rw - 1) {
                        let i = row + x;
                        if img[i] == 0 {
                            continue;
                        }
                        let p2 = img[i - rw];
                        let p3 = img[i - rw + 1];
                        let p4 = img[i + 1];
                        let p5 = img[i + rw + 1];
                        let p6 = img[i + rw];
                        let p7 = img[i + rw - 1];
                        let p8 = img[i - 1];
                        let p9 = img[i - rw - 1];

                        let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                        // A one-pixel hook at the end of an L has two adjacent
                        // neighbours. Its direction matters when continuing ink.
                        if !(2..=6).contains(&b) || (keep_caps && b == 2) {
                            continue;
                        }
                        let a = u8::from(p2 == 0 && p3 == 1)
                            + u8::from(p3 == 0 && p4 == 1)
                            + u8::from(p4 == 0 && p5 == 1)
                            + u8::from(p5 == 0 && p6 == 1)
                            + u8::from(p6 == 0 && p7 == 1)
                            + u8::from(p7 == 0 && p8 == 1)
                            + u8::from(p8 == 0 && p9 == 1)
                            + u8::from(p9 == 0 && p2 == 1);
                        if a != 1 {
                            continue;
                        }
                        if step == 0 {
                            if p2 * p4 * p6 != 0 || p4 * p6 * p8 != 0 {
                                continue;
                            }
                        } else if p2 * p4 * p8 != 0 || p2 * p6 * p8 != 0 {
                            continue;
                        }
                        to_remove.push(i);
                    }
                }
            }
            changed |= !to_remove.is_empty();
            for &i in &to_remove {
                img[i] = 0;
                let (x, y) = (i % rw, i / rw);
                for row in y - 1..=y + 1 {
                    dirty[row * cols + (x - 1) / SPAN] = 0b11;
                    dirty[row * cols + (x + 1) / SPAN] = 0b11;
                }
            }
        }
        if !changed {
            break;
        }
    }
    img
}

/// 清理 Zhang-Suen 残留的 4-连通 L 形冗余角点（仅清理 `deg == 2` 且两邻居为正交 4-邻居的点），
/// 严禁触碰 `deg >= 3` 的真实分叉点。
pub(super) fn prune_redundant_l_corners(skel: &mut [u8], rw: usize, rh: usize) {
    for y in 1..(rh - 1) {
        let row = y * rw;
        for x in 1..(rw - 1) {
            let i = row + x;
            if skel[i] == 0 {
                continue;
            }
            let n = skel[i - rw];
            let ne = skel[i - rw + 1];
            let e = skel[i + 1];
            let se = skel[i + rw + 1];
            let s = skel[i + rw];
            let sw = skel[i + rw - 1];
            let w = skel[i - 1];
            let nw = skel[i - rw - 1];
            let deg = n + ne + e + se + s + sw + w + nw;
            if deg != 2 {
                continue;
            }
            // 两邻居互为正交 4-邻域（N+E、E+S、S+W、W+N），则它们本身已 8-相邻，删掉当前点保持连通
            if (n == 1 && e == 1) || (e == 1 && s == 1) || (s == 1 && w == 1) || (w == 1 && n == 1)
            {
                skel[i] = 0;
            }
        }
    }
}

const NEIGH8_DX: [isize; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
const NEIGH8_DY: [isize; 8] = [-1, -1, 0, 1, 1, 1, 0, -1];

pub(in crate::api) fn skeleton_neighbors(skel: &[u8], i: usize, rw: usize) -> [Option<usize>; 8] {
    let mut out = [None; 8];
    let x = (i % rw) as isize;
    let y = (i / rw) as isize;
    for k in 0..8 {
        let nx = (x + NEIGH8_DX[k]) as usize;
        let ny = (y + NEIGH8_DY[k]) as usize;
        let ni = ny * rw + nx;
        // 斜线的阶梯拐角已经有横、竖相连的路径。再连对角会产生三角环，
        // 使普通线段上的像素度数变成 3 或 4，整段被误并入交点。
        if NEIGH8_DX[k] != 0
            && NEIGH8_DY[k] != 0
            && (skel[ny * rw + x as usize] != 0 || skel[y as usize * rw + nx] != 0)
        {
            continue;
        }
        if skel[ni] != 0 {
            out[k] = Some(ni);
        }
    }
    out
}

fn skeleton_degree(skel: &[u8], i: usize, rw: usize) -> u8 {
    skeleton_neighbors(skel, i, rw)
        .into_iter()
        .flatten()
        .count() as u8
}

/// 从单像素骨架构建拓扑图（`Node` + `Edge`，显式支持自环、多重平行边与纯闭环）。
pub(super) fn build_skeleton_graph(
    skel: &[u8],
    rw: usize,
    rh: usize,
) -> (Vec<GraphNode>, Vec<GraphEdge>) {
    let n = rw * rh;
    let mut pixel_node_id = vec![u32::MAX; n];
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut edges: Vec<GraphEdge> = Vec::new();

    // 1. 收集所有 `deg != 2` 的节点像素，并把 8-相邻的 `deg >= 3` 像素聚合成初始分叉节点
    for y in 1..(rh - 1) {
        let row = y * rw;
        for x in 1..(rw - 1) {
            let i = row + x;
            if skel[i] == 0 || pixel_node_id[i] != u32::MAX {
                continue;
            }
            let deg = skeleton_degree(skel, i, rw);
            if deg == 2 {
                continue;
            }
            let nid = nodes.len();
            if deg >= 3 {
                // BFS 聚合相邻的 deg >= 3 像素
                let mut group = Vec::new();
                let mut q = VecDeque::new();
                pixel_node_id[i] = nid as u32;
                q.push_back(i);
                while let Some(cur) = q.pop_front() {
                    group.push(cur);
                    for ni in skeleton_neighbors(skel, cur, rw).into_iter().flatten() {
                        if pixel_node_id[ni] == u32::MAX && skeleton_degree(skel, ni, rw) >= 3 {
                            pixel_node_id[ni] = nid as u32;
                            q.push_back(ni);
                        }
                    }
                }
                nodes.push(GraphNode {
                    pixels: group,
                    is_junction: true,
                    alive: true,
                });
            } else {
                // deg == 0 或 deg == 1 端点
                pixel_node_id[i] = nid as u32;
                nodes.push(GraphNode {
                    pixels: vec![i],
                    is_junction: false,
                    alive: true,
                });
            }
        }
    }

    // 2. 追踪连接节点之间的 `deg == 2` 边（以及直接相邻的非同节点像素）
    let mut visited_chain = vec![0u8; n];
    for nid in 0..nodes.len() {
        let node_pixels = nodes[nid].pixels.clone();
        for &np in &node_pixels {
            for ni in skeleton_neighbors(skel, np, rw).into_iter().flatten() {
                let target_nid = pixel_node_id[ni];
                if target_nid == nid as u32 {
                    continue;
                }
                if target_nid != u32::MAX {
                    // 两个不同节点直接相邻（长度为 0 的极短边，例如两个端点相邻构成 2px 线段）
                    if (nid as u32) < target_nid {
                        edges.push(GraphEdge {
                            pixels: vec![np, ni],
                            start_node: Some(nid),
                            end_node: Some(target_nid as usize),
                            start_anchor_px: Some(np),
                            end_anchor_px: Some(ni),
                            alive: true,
                        });
                    }
                    continue;
                }
                if visited_chain[ni] != 0 {
                    continue;
                }

                // 沿 deg == 2 链追踪直到遇到下一个节点
                let mut chain = Vec::new();
                let mut prev = np;
                let mut cur = ni;
                let mut end_node = None;
                let mut end_anchor = None;
                loop {
                    visited_chain[cur] = 1;
                    chain.push(cur);
                    let mut next_opt = None;
                    for cand in skeleton_neighbors(skel, cur, rw).into_iter().flatten() {
                        if cand == prev {
                            continue;
                        }
                        if pixel_node_id[cand] != u32::MAX {
                            // 抵达终点节点（若刚走出 1 步且碰回同节点另一像素，则需优先走非节点像素）
                            if next_opt.is_none() {
                                next_opt = Some(cand);
                            }
                        } else if visited_chain[cand] == 0 {
                            next_opt = Some(cand);
                            break;
                        }
                    }
                    match next_opt {
                        Some(nxt) => {
                            if pixel_node_id[nxt] != u32::MAX {
                                end_node = Some(pixel_node_id[nxt] as usize);
                                end_anchor = Some(nxt);
                                break;
                            }
                            prev = cur;
                            cur = nxt;
                        }
                        None => {
                            // 回落：检查是否有相邻节点像素
                            for cand in skeleton_neighbors(skel, cur, rw).into_iter().flatten() {
                                if cand != prev && pixel_node_id[cand] != u32::MAX {
                                    end_node = Some(pixel_node_id[cand] as usize);
                                    end_anchor = Some(cand);
                                    break;
                                }
                            }
                            break;
                        }
                    }
                }

                edges.push(GraphEdge {
                    pixels: chain,
                    start_node: Some(nid),
                    end_node,
                    start_anchor_px: Some(np),
                    end_anchor_px: end_anchor,
                    alive: true,
                });
            }
        }
    }

    // 3. 追踪剩余未访问的纯闭环（所有像素 `deg == 2` 的孤立圆环）
    for y in 1..(rh - 1) {
        let row = y * rw;
        for x in 1..(rw - 1) {
            let i = row + x;
            if skel[i] == 0 || pixel_node_id[i] != u32::MAX || visited_chain[i] != 0 {
                continue;
            }
            let mut loop_pixels = Vec::new();
            let mut prev = usize::MAX;
            let mut cur = i;
            loop {
                visited_chain[cur] = 1;
                loop_pixels.push(cur);
                let mut nxt = None;
                for cand in skeleton_neighbors(skel, cur, rw).into_iter().flatten() {
                    if cand != prev && visited_chain[cand] == 0 && pixel_node_id[cand] == u32::MAX {
                        nxt = Some(cand);
                        break;
                    }
                }
                match nxt {
                    Some(n_px) => {
                        prev = cur;
                        cur = n_px;
                    }
                    None => break,
                }
            }
            edges.push(GraphEdge {
                pixels: loop_pixels,
                start_node: None,
                end_node: None,
                start_anchor_px: None,
                end_anchor_px: None,
                alive: true,
            });
        }
    }

    (nodes, edges)
}

#[inline]
pub(super) fn radius_at(edt: &[f32], idx: usize) -> f32 {
    (edt[idx] - 0.5).max(0.5)
}

fn node_max_radius(node: &GraphNode, edt: &[f32]) -> f32 {
    node.pixels
        .iter()
        .map(|&p| radius_at(edt, p))
        .fold(0.5f32, f32::max)
}

fn node_center(node: &GraphNode, rw: usize) -> (f32, f32) {
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    for &p in &node.pixels {
        sx += (p % rw) as f32 + 0.5;
        sy += (p / rw) as f32 + 0.5;
    }
    let inv = 1.0 / (node.pixels.len().max(1) as f32);
    (sx * inv, sy * inv)
}

/// 剪除细化产生的假毛刺：仅当端点分支末端完全落入分叉点最大内切圆范围以内（非真实外伸出头）时才剪枝；
/// 若剪枝后分叉节点度数降为 2，则将剩余两条边平滑合并为一条连续边。
pub(super) fn prune_false_spurs(
    nodes: &mut [GraphNode],
    edges: &mut [GraphEdge],
    edt: &[f32],
    rw: usize,
) {
    loop {
        let mut changed = false;

        // 统计每个节点的活跃关联边
        let mut inc: Vec<Vec<(usize, bool)>> = vec![Vec::new(); nodes.len()];
        for (eid, e) in edges.iter().enumerate() {
            if !e.alive {
                continue;
            }
            if let Some(s) = e.start_node {
                inc[s].push((eid, true));
            }
            if let Some(t) = e.end_node {
                inc[t].push((eid, false));
            }
        }

        // 查找符合假毛刺判据的 `(junction_node, endpoint_node)` 边
        for eid in 0..edges.len() {
            if !edges[eid].alive {
                continue;
            }
            let (Some(sn), Some(en)) = (edges[eid].start_node, edges[eid].end_node) else {
                continue;
            };
            if sn == en {
                continue;
            }
            let (j_nid, tip_nid) =
                if nodes[sn].is_junction && !nodes[en].is_junction && inc[en].len() == 1 {
                    (sn, en)
                } else if nodes[en].is_junction && !nodes[sn].is_junction && inc[sn].len() == 1 {
                    (en, sn)
                } else {
                    continue;
                };
            // 分叉节点至少需要保留 2 条其他边
            if inc[j_nid].len() < 3 {
                continue;
            }

            let r_j = node_max_radius(&nodes[j_nid], edt);
            let (jx, jy) = node_center(&nodes[j_nid], rw);
            let tip_px = nodes[tip_nid].pixels[0];
            let tx = (tip_px % rw) as f32 + 0.5;
            let ty = (tip_px / rw) as f32 + 0.5;
            let tip_dist = (tx - jx).hypot(ty - jy);

            // 关键判据：如果分支端点根本没有伸出分叉节点局部线宽圆盘之外，则是细化伪毛刺；
            // 若末端突出到 `r_j + 1.5` 之外，则是用户可能要擦除的真实短出头，坚决保留！
            let is_false_spur =
                tip_dist <= r_j + 1.35 || (edges[eid].pixels.len() <= 2 && r_j >= 2.2);
            if is_false_spur {
                edges[eid].alive = false;
                nodes[tip_nid].alive = false;
                changed = true;
            }
        }

        // 若某分叉节点剪枝后度数降为 2，将两条边合并为一条连续边，消除拐角假分叉
        let mut inc2: Vec<Vec<(usize, bool)>> = vec![Vec::new(); nodes.len()];
        for (eid, e) in edges.iter().enumerate() {
            if !e.alive {
                continue;
            }
            if let Some(s) = e.start_node {
                inc2[s].push((eid, true));
            }
            if let Some(t) = e.end_node {
                inc2[t].push((eid, false));
            }
        }
        for nid in 0..nodes.len() {
            if !nodes[nid].alive || !nodes[nid].is_junction {
                continue;
            }
            if inc2[nid].len() == 2 {
                let (e1, e1_starts_at_n) = inc2[nid][0];
                let (e2, e2_starts_at_n) = inc2[nid][1];
                if e1 == e2 {
                    // 自环退化为独立闭环
                    nodes[nid].alive = false;
                    nodes[nid].is_junction = false;
                    edges[e1].pixels.extend(nodes[nid].pixels.iter().copied());
                    edges[e1].start_node = None;
                    edges[e1].end_node = None;
                    edges[e1].start_anchor_px = None;
                    edges[e1].end_anchor_px = None;
                    changed = true;
                    continue;
                }
                // 合并 e1 + node_pixels + e2 到 e1
                let mut merged = Vec::with_capacity(
                    edges[e1].pixels.len() + nodes[nid].pixels.len() + edges[e2].pixels.len(),
                );
                let (new_start_node, new_start_anchor) = if e1_starts_at_n {
                    // 需要把 e1 反转，使 nid 位于尾部
                    merged.extend(edges[e1].pixels.iter().rev().copied());
                    (edges[e1].end_node, edges[e1].end_anchor_px)
                } else {
                    merged.extend(edges[e1].pixels.iter().copied());
                    (edges[e1].start_node, edges[e1].start_anchor_px)
                };
                merged.extend(nodes[nid].pixels.iter().copied());
                let (new_end_node, new_end_anchor) = if e2_starts_at_n {
                    merged.extend(edges[e2].pixels.iter().copied());
                    (edges[e2].end_node, edges[e2].end_anchor_px)
                } else {
                    merged.extend(edges[e2].pixels.iter().rev().copied());
                    (edges[e2].start_node, edges[e2].start_anchor_px)
                };

                edges[e1].pixels = merged;
                edges[e1].start_node = new_start_node;
                edges[e1].end_node = new_end_node;
                edges[e1].start_anchor_px = new_start_anchor;
                edges[e1].end_anchor_px = new_end_anchor;
                edges[e2].alive = false;
                nodes[nid].alive = false;
                nodes[nid].is_junction = false;
                changed = true;
                break; // 合并后重新计算邻接表
            } else if inc2[nid].len() <= 1 {
                nodes[nid].is_junction = false;
            }
        }

        if !changed {
            break;
        }
    }
}

fn edge_arc_length(pixels: &[usize], rw: usize) -> f32 {
    if pixels.len() <= 1 {
        return pixels.len() as f32;
    }
    let mut len = 0.0f32;
    for win in pixels.windows(2) {
        let ax = (win[0] % rw) as f32;
        let ay = (win[0] / rw) as f32;
        let bx = (win[1] % rw) as f32;
        let by = (win[1] / rw) as f32;
        len += (bx - ax).hypot(by - ay);
    }
    len
}

/// 粗细不同的线斜交时，骨架可能沿粗线分出两个 Y，桥身与粗线一样宽。
/// 只有两侧的外伸线能配成两条贯通线时，才将这样的桥当作同一交点。
fn forms_crossing(
    ends: [usize; 2],
    bridge: usize,
    incident: &[Vec<usize>],
    edges: &[GraphEdge],
    rw: usize,
    radius: f32,
) -> bool {
    let [a, b] = ends;
    if incident[a].len() != 3 || incident[b].len() != 3 {
        return false;
    }
    let skip = radius.ceil() as usize;
    let direction = |node: usize, eid: usize| {
        let e = &edges[eid];
        let n = e.pixels.len();
        if n < skip + 5 {
            return None;
        }
        let at = |k: usize| {
            let i = if e.start_node == Some(node) {
                k
            } else {
                n - 1 - k
            };
            let p = e.pixels[i];
            ((p % rw) as f32, (p / rw) as f32)
        };
        let (x, y) = at(skip);
        let (u, v) = at((skip + 8).min(n - 1));
        let len = (u - x).hypot(v - y).max(1.0);
        Some((x, y, (u - x) / len, (v - y) / len))
    };
    let arms = |node: usize| {
        let mut it = incident[node].iter().filter(|&&e| e != bridge);
        Some([direction(node, *it.next()?)?, direction(node, *it.next()?)?])
    };
    let (Some(left), Some(right)) = (arms(a), arms(b)) else {
        return false;
    };
    let aligned = |i: usize, j: usize| {
        let (x, y, dx, dy) = left[i];
        let (u, v, du, dv) = right[j];
        let (vx, vy) = (u - x, v - y);
        // 两端切线都应与连接两采样点的弦接近平行（误差不超过约 20°）。
        let limit = 0.94 * vx.hypot(vy);
        -vx * dx - vy * dy > limit && vx * du + vy * dv > limit
    };
    // 相邻的两个 T 形分叉不应吞掉中间线段，要求两条弦在各自内部相交。
    let crosses = |i: usize, j: usize| {
        if !aligned(0, i) || !aligned(1, j) {
            return false;
        }
        let (x, y, ..) = left[0];
        let (u, v, ..) = left[1];
        let (ax, ay) = (right[i].0 - x, right[i].1 - y);
        let (bx, by) = (right[j].0 - u, right[j].1 - v);
        let det = ax * by - ay * bx;
        if det == 0.0 {
            return false;
        }
        let t = ((u - x) * by - (v - y) * bx) / det;
        let s = ((u - x) * ay - (v - y) * ax) / det;
        t > 0.0 && t < 1.0 && s > 0.0 && s < 1.0
    };
    crosses(0, 1) || crosses(1, 0)
}

/// 合并粗线斜交产生的「双 Y 桥」交叉团簇，并返回 `(clusters, edge_endpoints)`，
/// 其中 `edge_endpoints[eid] = (Option<start_cluster_id>, Option<end_cluster_id>)`。
pub(super) fn build_junction_clusters(
    nodes: &[GraphNode],
    edges: &[GraphEdge],
    edt: &[f32],
    rw: usize,
) -> (Vec<JunctionCluster>, Vec<(Option<usize>, Option<usize>)>) {
    // 并查集仅对活着的 junction 节点做合并
    let mut parent: Vec<usize> = (0..nodes.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            parent[rb] = ra;
        }
    }

    let mut incident = vec![Vec::new(); nodes.len()];
    for (eid, e) in edges.iter().enumerate() {
        if e.alive {
            for nid in [e.start_node, e.end_node].into_iter().flatten() {
                incident[nid].push(eid);
            }
        }
    }
    // 预计算每个分叉节点的外部支线典型半径中位数
    let mut node_out_radii: Vec<f32> = vec![1.0; nodes.len()];
    for (nid, node) in nodes.iter().enumerate() {
        if !node.alive || !node.is_junction {
            continue;
        }
        let mut rs = Vec::new();
        for &eid in &incident[nid] {
            for &p in &edges[eid].pixels {
                rs.push(radius_at(edt, p));
            }
        }
        if !rs.is_empty() {
            rs.sort_by(|a, b| a.total_cmp(b));
            node_out_radii[nid] = rs[rs.len() / 2];
        }
    }

    let mut absorbed_edge = vec![false; edges.len()];
    for (eid, e) in edges.iter().enumerate() {
        if !e.alive {
            continue;
        }
        let (Some(sn), Some(en)) = (e.start_node, e.end_node) else {
            continue;
        };
        if !nodes[sn].alive || !nodes[en].alive || !nodes[sn].is_junction || !nodes[en].is_junction
        {
            continue;
        }
        if sn == en {
            let r_j = node_max_radius(&nodes[sn], edt);
            if edge_arc_length(&e.pixels, rw) <= (r_j * 2.5).max(4.0) {
                absorbed_edge[eid] = true;
            }
            continue;
        }

        let r1 = node_max_radius(&nodes[sn], edt);
        let r2 = node_max_radius(&nodes[en], edt);
        let r_sum = r1 + r2;
        let arc_len = edge_arc_length(&e.pixels, rw);
        let min_r_on_bridge = e
            .pixels
            .iter()
            .map(|&p| radius_at(edt, p))
            .fold(f32::INFINITY, f32::min);
        let out_r = node_out_radii[sn].min(node_out_radii[en]).max(0.5);

        // 粗线斜交内部桥特征：短于两个分叉半径之和，或整个桥身处于重叠膨胀区内（最小半径显著宽于单线）
        let is_short_bridge = arc_len <= (r_sum * 1.35).max(3.5);
        let is_acute_overlap_bridge = arc_len <= (r_sum * 3.5).max(6.0)
            && (min_r_on_bridge > out_r * 1.18
                || forms_crossing([sn, en], eid, &incident, edges, rw, r1.max(r2)));

        if is_short_bridge || is_acute_overlap_bridge {
            union(&mut parent, sn, en);
            absorbed_edge[eid] = true;
        }
    }

    // 把每个并查集连通根映射为连续的 `cluster_id`
    let mut root_to_cid = vec![usize::MAX; nodes.len()];
    let mut clusters: Vec<JunctionCluster> = Vec::new();
    for (nid, node) in nodes.iter().enumerate() {
        if !node.alive || !node.is_junction {
            continue;
        }
        let root = find(&mut parent, nid);
        let cid = if root_to_cid[root] == usize::MAX {
            let id = clusters.len();
            root_to_cid[root] = id;
            clusters.push(JunctionCluster {
                pixels: Vec::new(),
                center_x: 0.0,
                center_y: 0.0,
                max_radius: 0.5,
                incident_edges: Vec::new(),
            });
            id
        } else {
            root_to_cid[root]
        };
        clusters[cid].pixels.extend(node.pixels.iter().copied());
    }

    // 将被吸收的内部桥像素并入所属团簇
    for (eid, e) in edges.iter().enumerate() {
        if !e.alive || !absorbed_edge[eid] {
            continue;
        }
        if let Some(sn) = e.start_node {
            let root = find(&mut parent, sn);
            let cid = root_to_cid[root];
            if cid != usize::MAX {
                clusters[cid].pixels.extend(e.pixels.iter().copied());
            }
        }
    }

    // 计算每个团簇的质心与最大半径
    for c in &mut clusters {
        let mut sx = 0.0f32;
        let mut sy = 0.0f32;
        let mut max_r = 0.5f32;
        for &p in &c.pixels {
            sx += (p % rw) as f32 + 0.5;
            sy += (p / rw) as f32 + 0.5;
            max_r = max_r.max(radius_at(edt, p));
        }
        let inv = 1.0 / (c.pixels.len().max(1) as f32);
        c.center_x = sx * inv;
        c.center_y = sy * inv;
        c.max_radius = max_r;
    }

    // 绑定所有外部边到对应团簇
    let mut edge_endpoints: Vec<(Option<usize>, Option<usize>)> = vec![(None, None); edges.len()];
    for (eid, e) in edges.iter().enumerate() {
        if !e.alive || absorbed_edge[eid] {
            continue;
        }
        let sc = e.start_node.and_then(|sn| {
            if nodes[sn].alive && nodes[sn].is_junction {
                let cid = root_to_cid[find(&mut parent, sn)];
                (cid != usize::MAX).then_some(cid)
            } else {
                None
            }
        });
        let ec = e.end_node.and_then(|en| {
            if nodes[en].alive && nodes[en].is_junction {
                let cid = root_to_cid[find(&mut parent, en)];
                (cid != usize::MAX).then_some(cid)
            } else {
                None
            }
        });
        edge_endpoints[eid] = (sc, ec);
        if let Some(cid) = sc {
            clusters[cid].incident_edges.push((eid, true));
        }
        if let Some(cid) = ec {
            clusters[cid].incident_edges.push((eid, false));
        }
    }

    (clusters, edge_endpoints)
}

/// 在 `in_cc` 掩码内执行多源测地 Dijkstra 扩张，将全部前景与抗锯齿像素归属到最近的骨架边或交叉团簇。
pub(super) fn assign_pixel_owners(
    in_cc: &[u8],
    edges: &[GraphEdge],
    clusters: &[JunctionCluster],
    rw: usize,
    rh: usize,
) -> (Vec<u8>, Vec<u32>) {
    let n = rw * rh;
    let mut owner_kind = vec![OWNER_NONE; n];
    let mut owner_id = vec![u32::MAX; n];
    let mut dist_cost = vec![u32::MAX; n];

    // 小根堆：`(cost, pixel_idx)`，4-邻域步长 10，对角步长 14（极快且高度逼近欧氏测地距离）
    let mut heap: BinaryHeap<Reverse<(u32, usize)>> = BinaryHeap::new();

    // 优先注入交叉团簇种子（同距离下团簇优先，避免交点核心像素误算给单条边）
    for (cid, cluster) in clusters.iter().enumerate() {
        for &p in &cluster.pixels {
            if p < n && in_cc[p] != 0 && dist_cost[p] > 0 {
                dist_cost[p] = 0;
                owner_kind[p] = OWNER_CLUSTER;
                owner_id[p] = cid as u32;
                heap.push(Reverse((0, p)));
            }
        }
    }

    // 注入所有活跃边种子
    let mut is_cluster_seed = vec![false; n];
    for c in clusters {
        for &p in &c.pixels {
            if p < n {
                is_cluster_seed[p] = true;
            }
        }
    }
    for (eid, e) in edges.iter().enumerate() {
        if !e.alive {
            continue;
        }
        // 检查是否已被吸收为团簇（全部像素皆在团簇种子中则跳过）
        let mut any_non_cluster = false;
        for &p in &e.pixels {
            if p < n && !is_cluster_seed[p] {
                any_non_cluster = true;
                break;
            }
        }
        if !any_non_cluster {
            continue;
        }
        for &p in &e.pixels {
            if p < n && in_cc[p] != 0 && dist_cost[p] > 0 {
                dist_cost[p] = 0;
                owner_kind[p] = OWNER_EDGE;
                owner_id[p] = eid as u32;
                heap.push(Reverse((0, p)));
            }
        }
    }

    while let Some(Reverse((cost, cur))) = heap.pop() {
        if cost > dist_cost[cur] {
            continue;
        }
        let cx = cur % rw;
        let cy = cur / rw;
        let kind = owner_kind[cur];
        let oid = owner_id[cur];

        let x0 = cx.saturating_sub(1);
        let y0 = cy.saturating_sub(1);
        let x1 = (cx + 1).min(rw - 1);
        let y1 = (cy + 1).min(rh - 1);
        for ny in y0..=y1 {
            let nrow = ny * rw;
            for nx in x0..=x1 {
                if nx == cx && ny == cy {
                    continue;
                }
                let ni = nrow + nx;
                if in_cc[ni] == 0 {
                    continue;
                }
                let step = if nx != cx && ny != cy { 14 } else { 10 };
                let ncost = cost + step;
                if ncost < dist_cost[ni] {
                    dist_cost[ni] = ncost;
                    owner_kind[ni] = kind;
                    owner_id[ni] = oid;
                    heap.push(Reverse((ncost, ni)));
                }
            }
        }
    }

    (owner_kind, owner_id)
}

pub(super) fn is_inside_incident_cluster_core(
    lx: f32,
    ly: f32,
    edge: &GraphEdge,
    endpoints: &(Option<usize>, Option<usize>),
    clusters: &[JunctionCluster],
    rw: usize,
) -> bool {
    if *endpoints == (None, None) {
        return false;
    }
    // 若边本身非常短，允许近距离触发，防止极短出头点不到
    let edge_len = edge_arc_length(&edge.pixels, rw);
    if edge_len <= 4.0 {
        return false;
    }
    for cid_opt in [endpoints.0, endpoints.1] {
        if let Some(cid) = cid_opt {
            let c = &clusters[cid];
            let core_r = (c.max_radius * 0.72).min(edge_len * 0.45);
            let dx = lx - c.center_x;
            let dy = ly - c.center_y;
            if dx * dx + dy * dy <= core_r * core_r {
                return true;
            }
        }
    }
    false
}
