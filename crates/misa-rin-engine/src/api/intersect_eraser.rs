//! CSP 风格「擦除交叉线条」（Erase to Intersection）光栅线稿算法。
//!
//! 工作流程：
//! 1. **局部 ROI 裁剪**：仅从橡皮擦轨迹触碰到的前景像素出发做连通域 BFS，并外扩 padding 构造紧凑 ROI，
//!    避免大画布全图扫描，同时保证不连通的邻近线条绝对不受影响。
//! 2. **自动抗锯齿检测 & 精确 2D EDT**：自动识别当前线稿是硬边像素画还是抗锯齿平滑线稿，
//!    构建抗锯齿感知的实体核心掩码 `solid`，并通过 Felzenszwalb-Huttenlocher 线性时间算法求精确欧氏距离变换。
//! 3. **骨架细化 & 拓扑图**：执行 Zhang-Suen 细化 + 保拓扑角点清理，抽取节点、边与独立闭环；
//!    基于分叉内切圆包含性剪除细化假毛刺（不误剪真实短出头），并合并粗线斜交产生的「双 Y 桥」交叉团簇。
//! 4. **测地像素归属 & 碰撞判定**：在连通前景掩码（含抗锯齿外晕）内做多源测地距离扩张，
//!    将全部像素归属到对应骨架边或交叉团簇；橡皮擦胶囊轨迹触碰到的边记为待擦除。
//! 5. **交点保留线包络重建 & 抗锯齿自动还原**：对同时连接保留边与擦除边的活跃交点，
//!    按分支归属测算线宽与切线方向，为共线保留边构造平滑三次 Hermite 贯通桥，仅在与擦除分支重叠处
//!    按原图是否含抗锯齿自动以硬边或匹配柔化宽度的 smoothstep 裁剪交点边界；
//!    远离活跃交点的保留线 100% 保持原像素不动，被擦除边及其全部抗锯齿光晕彻底清零。


use std::collections::VecDeque;

mod envelope;
mod mask_and_fallback;
mod skeleton;

#[cfg(test)]
mod tests;

pub(super) use skeleton::{skeleton_neighbors, thin_ink};

use envelope::{build_active_junction_envelopes, JunctionEnvelopes, JunctionRaster};
use mask_and_fallback::{
    build_solid_mask, compute_exact_edt, detect_antialias_profile, plan_erase_entire_cc,
    plan_fallback_erase_stroke, point_hits_stroke,
};
use skeleton::{
    assign_pixel_owners, build_junction_clusters, build_skeleton_graph,
    is_inside_incident_cluster_core, prune_false_spurs, prune_redundant_l_corners,
    zhang_suen_thin,
};

/// 橡皮擦轨迹采样点（画布像素坐标与半径）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntersectErasePoint {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// 交叉线条擦除执行结果。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntersectEraseResult {
    /// 实际被修改像素的紧凑脏矩形 `(x0, y0, x1, y1)`（右/下开区间）；未修改时为 `None`。
    pub dirty_rect: Option<(u32, u32, u32, u32)>,
    /// 实际修改的像素数。
    pub modified_pixels: usize,
    /// 是否自动检测到线稿存在抗锯齿。
    pub detected_antialias: bool,
    /// 被擦除的骨架边数量（回退到常规擦除时为 0）。
    pub erased_edges: usize,
    /// 是否触发了大色块/不透明底色防呆回退（退回按橡皮擦轨迹直接擦除）。
    pub fell_back_to_stroke_erase: bool,
}

const TOUCH_ALPHA_MIN: u8 = 16;
const CONN_ALPHA_MIN: u8 = 6;
const ROI_PADDING: usize = 5;
/// 当所有触碰像素的局部内切半径均大于此值时，判定用户在实心大色块/背景层内部操作，
/// 自动回退到常规橡皮擦轨迹擦除，避免把整块背景/铺色清空。
const MAX_LINE_HALF_WIDTH_PX: f32 = 80.0;

#[derive(Debug, Clone)]
struct GraphEdge {
    /// 有序骨架像素索引（ROI 扁平索引 `y * rw + x`），不含两端节点像素（或闭环全部像素）。
    pixels: Vec<usize>,
    /// 两端连接的分叉/端点节点 ID；`None` 表示无节点纯闭环。
    start_node: Option<usize>,
    end_node: Option<usize>,
    /// 与端点节点衔接的端点像素坐标（用于方向与几何延伸）。
    start_anchor_px: Option<usize>,
    end_anchor_px: Option<usize>,
    alive: bool,
}

#[derive(Debug, Clone)]
struct GraphNode {
    pixels: Vec<usize>,
    is_junction: bool,
    alive: bool,
}

#[derive(Debug, Clone)]
struct JunctionCluster {
    pixels: Vec<usize>,
    center_x: f32,
    center_y: f32,
    max_radius: f32,
    /// `(edge_id, is_start_of_edge)`
    incident_edges: Vec<(usize, bool)>,
}

#[derive(Debug, Clone, Copy)]
struct CapsuleSeg {
    ax: f32,
    ay: f32,
    ar: f32,
    bx: f32,
    by: f32,
    br: f32,
    /// `true` 时在终点 `b` 处使用平截端面（超过 `b` 沿切线方向的外推区域不产生圆帽鼓包），
    /// 用于终止于贯通桥中心的斜交单边，彻底消除锐角交点对侧 1px 圆帽台阶。
    flat_cap_b: bool,
    /// 该胶囊对应的保留线实测抗锯齿过渡半宽（0 表示硬边）。
    aa_half: f32,
}

/// 交叉线条擦除只读规划结果（便于先对紧凑脏矩形备份 64×64 瓦片再原子写入）。
#[derive(Debug, Clone, Default)]
pub struct IntersectErasePlan {
    pub result: IntersectEraseResult,
    /// 需要更新的 `(canvas_pixel_index, new_argb)` 像素变更列表。
    pub changes: Vec<(usize, u32)>,
}

/// 在直通 ARGB8888 像素缓冲上原地执行「擦除交叉线条」。
pub fn erase_intersecting_lines_in_place(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    stroke: &[IntersectErasePoint],
    selection_mask: Option<&[u8]>,
    alpha_lock: bool,
) -> IntersectEraseResult {
    let plan = plan_intersecting_lines_erase(pixels, width, height, stroke, selection_mask, alpha_lock);
    for (idx, px) in plan.changes {
        pixels[idx] = px;
    }
    plan.result
}

/// 只读分析并规划「擦除交叉线条」需要修改的像素列表与紧凑脏矩形（不修改输入缓冲）。
pub fn plan_intersecting_lines_erase(
    pixels: &[u32],
    width: u32,
    height: u32,
    stroke: &[IntersectErasePoint],
    selection_mask: Option<&[u8]>,
    alpha_lock: bool,
) -> IntersectErasePlan {
    if alpha_lock || width == 0 || height == 0 || stroke.is_empty() {
        return IntersectErasePlan::default();
    }
    let w = width as usize;
    let h = height as usize;
    if pixels.len() < w.saturating_mul(h) {
        return IntersectErasePlan::default();
    }
    let sel_mask = selection_mask.filter(|m| m.len() >= w * h);

    // 1. 计算橡皮擦轨迹包围盒并找出所有被触碰的前景像素
    let mut s_min_x = f32::INFINITY;
    let mut s_min_y = f32::INFINITY;
    let mut s_max_x = f32::NEG_INFINITY;
    let mut s_max_y = f32::NEG_INFINITY;
    for pt in stroke {
        let r = pt.radius.max(0.75) + 2.0;
        s_min_x = s_min_x.min(pt.x - r);
        s_min_y = s_min_y.min(pt.y - r);
        s_max_x = s_max_x.max(pt.x + r);
        s_max_y = s_max_y.max(pt.y + r);
    }
    let bx0 = (s_min_x.floor() as isize).clamp(0, w as isize) as usize;
    let by0 = (s_min_y.floor() as isize).clamp(0, h as isize) as usize;
    let bx1 = (s_max_x.ceil() as isize).clamp(0, w as isize) as usize;
    let by1 = (s_max_y.ceil() as isize).clamp(0, h as isize) as usize;
    if bx0 >= bx1 || by0 >= by1 {
        return IntersectErasePlan::default();
    }

    let mut touched_canvas_pixels: Vec<(usize, usize)> = Vec::new();
    for y in by0..by1 {
        let py = y as f32 + 0.5;
        let row = y * w;
        for x in bx0..bx1 {
            let idx = row + x;
            let a = (pixels[idx] >> 24) as u8;
            if a < TOUCH_ALPHA_MIN {
                continue;
            }
            if sel_mask.is_some_and(|mask| mask[idx] == 0) {
                continue;
            }
            let px = x as f32 + 0.5;
            if point_hits_stroke(px, py, stroke) {
                touched_canvas_pixels.push((x, y));
            }
        }
    }
    if touched_canvas_pixels.is_empty() {
        return IntersectErasePlan::default();
    }

    // 2. 从触碰像素出发做 8-邻域连通域 BFS，提取紧凑 ROI 与防呆背景检测
    let total_canvas = w * h;
    let mut visited = vec![0u8; total_canvas];
    let mut queue = VecDeque::with_capacity(touched_canvas_pixels.len().min(4096));
    let mut cc_pixels: Vec<usize> = Vec::new();
    let mut cc_min_x = w;
    let mut cc_min_y = h;
    let mut cc_max_x = 0usize;
    let mut cc_max_y = 0usize;
    let mut border_hits = 0usize;

    for &(tx, ty) in &touched_canvas_pixels {
        let idx = ty * w + tx;
        if visited[idx] == 0 && ((pixels[idx] >> 24) as u8) >= CONN_ALPHA_MIN {
            visited[idx] = 1;
            queue.push_back((tx, ty));
        }
    }

    let bg_pixel_limit = (total_canvas * 7) / 10;
    let mut hit_bg_guard = false;
    while let Some((cx, cy)) = queue.pop_front() {
        let idx = cy * w + cx;
        cc_pixels.push(idx);
        cc_min_x = cc_min_x.min(cx);
        cc_min_y = cc_min_y.min(cy);
        cc_max_x = cc_max_x.max(cx);
        cc_max_y = cc_max_y.max(cy);
        if cx == 0 || cy == 0 || cx + 1 == w || cy + 1 == h {
            border_hits += 1;
        }
        if cc_pixels.len() >= bg_pixel_limit
            && border_hits >= (w + h)
        {
            hit_bg_guard = true;
            break;
        }

        let x0 = cx.saturating_sub(1);
        let y0 = cy.saturating_sub(1);
        let x1 = (cx + 1).min(w - 1);
        let y1 = (cy + 1).min(h - 1);
        for ny in y0..=y1 {
            let nrow = ny * w;
            for nx in x0..=x1 {
                let nidx = nrow + nx;
                if visited[nidx] == 0 && ((pixels[nidx] >> 24) as u8) >= CONN_ALPHA_MIN {
                    visited[nidx] = 1;
                    queue.push_back((nx, ny));
                }
            }
        }
    }
    drop(visited);
    drop(queue);

    if hit_bg_guard {
        return plan_fallback_erase_stroke(pixels, width, height, stroke, sel_mask, true);
    }
    if cc_pixels.is_empty() {
        return IntersectErasePlan::default();
    }

    // 紧邻连通域的一圈低 Alpha 边缘也要进入可写区域，外侧再留出
    // ROI_PADDING 圈纯背景供细化和 EDT 使用。
    let rx0 = cc_min_x.saturating_sub(1);
    let ry0 = cc_min_y.saturating_sub(1);
    let inner_w = (cc_max_x + 2).min(w) - rx0;
    let inner_h = (cc_max_y + 2).min(h) - ry0;
    let rw = inner_w + ROI_PADDING * 2;
    let rh = inner_h + ROI_PADDING * 2;
    let rlen = rw * rh;

    let mut roi_alpha = vec![0u8; rlen];
    let mut in_cc = vec![0u8; rlen];
    for &cidx in &cc_pixels {
        let cx = cidx % w;
        let cy = cidx / w;
        let lx = cx - rx0 + ROI_PADDING;
        let ly = cy - ry0 + ROI_PADDING;
        let li = ly * rw + lx;
        in_cc[li] = 1;
        roi_alpha[li] = (pixels[cidx] >> 24) as u8;
    }
    for &cidx in &cc_pixels {
        let cx = cidx % w;
        let cy = cidx / w;
        for ny in cy.saturating_sub(1)..=(cy + 1).min(h - 1) {
            for nx in cx.saturating_sub(1)..=(cx + 1).min(w - 1) {
                let a = (pixels[ny * w + nx] >> 24) as u8;
                if (1..CONN_ALPHA_MIN).contains(&a) {
                    let li = (ny - ry0 + ROI_PADDING) * rw + (nx - rx0 + ROI_PADDING);
                    in_cc[li] = 1;
                    roi_alpha[li] = a;
                }
            }
        }
    }

    // 3. 自动检测抗锯齿特征与代表峰值不透明度
    let (has_aa, aa_half, peak_alpha) = detect_antialias_profile(&roi_alpha, &in_cc, rw, rh);

    // 4. 构建实体核心掩码 `solid`（兼顾 1px 抗锯齿细线连续性与相邻线防粘连）
    let solid = build_solid_mask(&roi_alpha, &in_cc, rw, rh, peak_alpha, has_aa);

    // 5. 计算精确 2D 欧氏距离变换 EDT
    let edt = compute_exact_edt(&solid, rw, rh);

    // 检查触碰像素的局部半径，若全部位于超宽大色块深处，安全回退为常规擦除
    let mut min_touched_edt = f32::INFINITY;
    let mut touched_roi_indices = Vec::with_capacity(touched_canvas_pixels.len());
    for &(tx, ty) in &touched_canvas_pixels {
        if tx >= rx0 && ty >= ry0 {
            let lx = tx - rx0 + ROI_PADDING;
            let ly = ty - ry0 + ROI_PADDING;
            if lx < rw && ly < rh {
                let li = ly * rw + lx;
                if in_cc[li] != 0 {
                    touched_roi_indices.push(li);
                    if solid[li] != 0 {
                        min_touched_edt = min_touched_edt.min(edt[li]);
                    }
                }
            }
        }
    }
    if touched_roi_indices.is_empty() {
        return IntersectErasePlan::default();
    }
    if min_touched_edt.is_finite() && min_touched_edt > MAX_LINE_HALF_WIDTH_PX {
        return plan_fallback_erase_stroke(pixels, width, height, stroke, sel_mask, has_aa);
    }

    // 6. Zhang-Suen 骨架细化 + 保拓扑单像素角点清理
    let mut skel = zhang_suen_thin(&solid, rw, rh);
    prune_redundant_l_corners(&mut skel, rw, rh);

    // 兜底：若实体极小（例如只有 1–2 个像素被细化清空），直接把最大 EDT 像素保留为骨架
    if !skel.iter().any(|&v| v != 0) {
        let mut best_i = None;
        let mut best_d = -1.0f32;
        for (i, &s) in solid.iter().enumerate() {
            if s != 0 && edt[i] > best_d {
                best_d = edt[i];
                best_i = Some(i);
            }
        }
        if let Some(bi) = best_i {
            skel[bi] = 1;
        } else {
            return plan_fallback_erase_stroke(pixels, width, height, stroke, sel_mask, has_aa);
        }
    }

    // 7. 构建骨架拓扑图（节点 + 边 + 独立闭环）
    let (mut nodes, mut edges) = build_skeleton_graph(&skel, rw, rh);

    // 8. 剪除细化假毛刺（仅剪除完全包含在分叉局部内切圆内的伪毛刺，保留真实短出头）
    prune_false_spurs(&mut nodes, &mut edges, &edt, rw);

    // 9. 合并粗线斜交产生的「双 Y 桥」交叉团簇
    let (clusters, edge_endpoints) = build_junction_clusters(&nodes, &edges, &edt, rw);

    // 10. 多源测地距离扩张：将 ROI 内全部 `in_cc` 像素（含 AA 光晕）归属到骨架边或交叉团簇
    let (owner_kind, owner_id) = assign_pixel_owners(&in_cc, &edges, &clusters, rw, rh);

    // 11. 判定哪些边被橡皮擦轨迹触碰
    let mut edge_erased = vec![false; edges.len()];
    let mut touched_clusters = vec![false; clusters.len()];

    for &li in &touched_roi_indices {
        match owner_kind[li] {
            OWNER_EDGE => {
                let eid = owner_id[li] as usize;
                if eid < edges.len() && edges[eid].alive && !edge_erased[eid] {
                    // 防止橡皮擦在交叉点紧邻区域轻微擦边误伤主干线：
                    // 只有当像素离该边连接的任意交叉团簇核心有一定距离，或该边本身很短时才算命中该边。
                    let lx = (li % rw) as f32 + 0.5;
                    let ly = (li / rw) as f32 + 0.5;
                    if !is_inside_incident_cluster_core(
                        lx,
                        ly,
                        &edges[eid],
                        &edge_endpoints[eid],
                        &clusters,
                        rw,
                    ) {
                        edge_erased[eid] = true;
                    }
                }
            }
            OWNER_CLUSTER => {
                let cid = owner_id[li] as usize;
                if cid < clusters.len() {
                    touched_clusters[cid] = true;
                }
            }
            _ => {}
        }
    }

    // 如果橡皮擦擦到的前景像素全部在交点核心区、尚未命中任何边，则温和检查是否确实触及了某条边
    if !edge_erased.iter().any(|&e| e) {
        for &li in &touched_roi_indices {
            if owner_kind[li] == OWNER_EDGE {
                let eid = owner_id[li] as usize;
                if eid < edges.len() && edges[eid].alive {
                    edge_erased[eid] = true;
                }
            }
        }
    }
    if !edge_erased.iter().any(|&e| e) {
        // 如果整个连通域退化为单个纯团簇（无外部边，例如一个小圆点）且被擦中，则整块擦除
        let any_alive_edge = edges.iter().any(|e| e.alive);
        if !any_alive_edge && touched_clusters.iter().any(|&t| t) {
            return plan_erase_entire_cc(
                pixels,
                width,
                height,
                &in_cc,
                rx0,
                ry0,
                rw,
                rh,
                sel_mask,
                has_aa,
                0,
            );
        }
        return IntersectErasePlan::default();
    }

    let erased_edge_count = edge_erased.iter().filter(|&&e| e).count();
    let kept_edge_count = edges
        .iter()
        .enumerate()
        .filter(|(i, e)| e.alive && !edge_erased[*i])
        .count();

    // 快捷路径：所有边都被擦除（例如孤立线段或所有分支均被划过），直接彻底擦除整个连通域！
    if kept_edge_count == 0 {
        return plan_erase_entire_cc(
            pixels,
            width,
            height,
            &in_cc,
            rx0,
            ry0,
            rw,
            rh,
            sel_mask,
            has_aa,
            erased_edge_count,
        );
    }

    // 12. 识别活跃交点团簇（同时连接保留边与被擦除边），并为每个活跃交点重建保留线平滑包络胶囊
    let mut cluster_state = vec![CLUSTER_PURE_KEPT; clusters.len()];
    let mut envelopes = vec![JunctionEnvelopes::default(); clusters.len()];
    let raster = JunctionRaster {
        alpha: &roi_alpha,
        owner_kind: &owner_kind,
        owner_id: &owner_id,
        edt: &edt,
        peak_alpha,
        aa_half,
        rw,
        rh,
    };

    for (cid, cluster) in clusters.iter().enumerate() {
        let mut has_kept = false;
        let mut has_erased = false;
        for &(eid, _) in &cluster.incident_edges {
            if !edges[eid].alive {
                continue;
            }
            if edge_erased[eid] {
                has_erased = true;
            } else {
                has_kept = true;
            }
        }
        if has_kept && has_erased {
            cluster_state[cid] = CLUSTER_ACTIVE;
            envelopes[cid] =
                build_active_junction_envelopes(cluster, &edges, &edge_erased, &raster);
        } else if has_erased && !has_kept {
            cluster_state[cid] = CLUSTER_PURE_ERASED;
        } else {
            cluster_state[cid] = CLUSTER_PURE_KEPT;
        }
    }

    // 建立每条边邻接的活跃团簇映射，便于快速判断某个像素是否受活跃交点包络影响
    let mut edge_active_clusters: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    for (cid, cluster) in clusters.iter().enumerate() {
        if cluster_state[cid] != CLUSTER_ACTIVE {
            continue;
        }
        for &(eid, _) in &cluster.incident_edges {
            if !edge_active_clusters[eid].contains(&cid) {
                edge_active_clusters[eid].push(cid);
            }
        }
    }

    // 13. 逐像素计算目标 Alpha 并收集变更列表
    let mut dirty_min_x = u32::MAX;
    let mut dirty_min_y = u32::MAX;
    let mut dirty_max_x = 0u32;
    let mut dirty_max_y = 0u32;
    let mut changes: Vec<(usize, u32)> = Vec::new();

    for ly in ROI_PADDING..(rh - ROI_PADDING) {
        let cy = ry0 + (ly - ROI_PADDING);
        let row_roi = ly * rw;
        let row_canvas = cy * w;
        for lx in ROI_PADDING..(rw - ROI_PADDING) {
            let li = row_roi + lx;
            if in_cc[li] == 0 {
                continue;
            }
            let orig_a = roi_alpha[li];
            if orig_a == 0 {
                continue;
            }

            let px = lx as f32 + 0.5;
            let py = ly as f32 + 0.5;

            let target_a: u8 = match owner_kind[li] {
                OWNER_EDGE => {
                    let eid = owner_id[li] as usize;
                    let erased = edge_erased[eid];
                    let mut out_a = if erased { 0 } else { orig_a };
                    for &cid in &edge_active_clusters[eid] {
                        let c = &clusters[cid];
                        let d2 = (px - c.center_x).powi(2) + (py - c.center_y).powi(2);
                        if d2 <= envelopes[cid].reach.powi(2) {
                            let a = envelopes[cid].target_alpha(px, py, orig_a, peak_alpha, erased);
                            // 一段线可能连接两个交点。擦除时须保留任一端的贯通线，
                            // 保留时则只裁去两端确实与擦除分支重叠的部分。
                            out_a = if erased { out_a.max(a) } else { out_a.min(a) };
                        }
                    }
                    out_a
                }
                OWNER_CLUSTER => {
                    let cid = owner_id[li] as usize;
                    match cluster_state[cid] {
                        CLUSTER_PURE_KEPT => orig_a,
                        CLUSTER_PURE_ERASED => 0,
                        CLUSTER_ACTIVE => {
                            envelopes[cid].target_alpha(px, py, orig_a, peak_alpha, false)
                        }
                        _ => orig_a,
                    }
                }
                _ => orig_a,
            };

            if target_a >= orig_a {
                continue;
            }
            let cx = rx0 + (lx - ROI_PADDING);
            let cidx = row_canvas + cx;

            let final_a = if let Some(mask) = sel_mask {
                let sel = mask[cidx] as u32;
                if sel == 0 {
                    continue;
                }
                let diff = (orig_a - target_a) as u32;
                let reduced = (diff * sel + 127) / 255;
                orig_a.saturating_sub(reduced as u8)
            } else {
                target_a
            };

            if final_a == orig_a {
                continue;
            }
            let new_px = if final_a == 0 {
                0
            } else {
                (pixels[cidx] & 0x00FF_FFFF) | ((final_a as u32) << 24)
            };
            changes.push((cidx, new_px));
            let ux = cx as u32;
            let uy = cy as u32;
            dirty_min_x = dirty_min_x.min(ux);
            dirty_min_y = dirty_min_y.min(uy);
            dirty_max_x = dirty_max_x.max(ux + 1);
            dirty_max_y = dirty_max_y.max(uy + 1);
        }
    }

    let modified_pixels = changes.len();
    let dirty_rect = if modified_pixels > 0 {
        Some((dirty_min_x, dirty_min_y, dirty_max_x, dirty_max_y))
    } else {
        None
    };

    IntersectErasePlan {
        result: IntersectEraseResult {
            dirty_rect,
            modified_pixels,
            detected_antialias: has_aa,
            erased_edges: erased_edge_count,
            fell_back_to_stroke_erase: false,
        },
        changes,
    }
}

const OWNER_NONE: u8 = 0;
const OWNER_EDGE: u8 = 1;
const OWNER_CLUSTER: u8 = 2;

const CLUSTER_PURE_KEPT: u8 = 0;
const CLUSTER_PURE_ERASED: u8 = 1;
const CLUSTER_ACTIVE: u8 = 2;
