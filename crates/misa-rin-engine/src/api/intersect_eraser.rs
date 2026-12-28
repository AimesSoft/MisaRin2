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

use std::collections::{BinaryHeap, VecDeque};
use std::cmp::Reverse;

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

#[inline]
fn point_hits_stroke(px: f32, py: f32, stroke: &[IntersectErasePoint]) -> bool {
    if stroke.len() == 1 {
        let p = stroke[0];
        let r = p.radius.max(0.75);
        let dx = px - p.x;
        let dy = py - p.y;
        return dx * dx + dy * dy <= r * r;
    }
    for win in stroke.windows(2) {
        let a = win[0];
        let b = win[1];
        let abx = b.x - a.x;
        let aby = b.y - a.y;
        let len2 = abx * abx + aby * aby;
        let t = if len2 > 1e-6 {
            (((px - a.x) * abx + (py - a.y) * aby) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cx = a.x + abx * t;
        let cy = a.y + aby * t;
        let r = (a.radius + (b.radius - a.radius) * t).max(0.75);
        let dx = px - cx;
        let dy = py - cy;
        if dx * dx + dy * dy <= r * r {
            return true;
        }
    }
    false
}

/// 常规笔刷轨迹擦除回退（仅在大片纯色/不透明背景层触发，保护用户画布不被清空）。
fn plan_fallback_erase_stroke(
    pixels: &[u32],
    width: u32,
    height: u32,
    stroke: &[IntersectErasePoint],
    sel_mask: Option<&[u8]>,
    has_aa: bool,
) -> IntersectErasePlan {
    let w = width as usize;
    let h = height as usize;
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

    let mut dirty_min_x = u32::MAX;
    let mut dirty_min_y = u32::MAX;
    let mut dirty_max_x = 0u32;
    let mut dirty_max_y = 0u32;
    let mut changes: Vec<(usize, u32)> = Vec::new();

    for y in by0..by1 {
        let py = y as f32 + 0.5;
        let row = y * w;
        for x in bx0..bx1 {
            let idx = row + x;
            let orig_a = (pixels[idx] >> 24) as u8;
            if orig_a == 0 {
                continue;
            }
            let px = x as f32 + 0.5;
            let s = min_signed_dist_to_stroke(px, py, stroke);
            let erase_cov = if has_aa {
                let t = ((0.75 - s) / 1.5).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            } else if s <= 0.0 {
                1.0
            } else {
                0.0
            };
            if erase_cov <= 0.0 {
                continue;
            }
            let sel_w = sel_mask.map_or(1.0, |m| m[idx] as f32 / 255.0);
            let eff = (erase_cov * sel_w).clamp(0.0, 1.0);
            if eff <= 0.0 {
                continue;
            }
            let new_a = ((orig_a as f32) * (1.0 - eff)).round().clamp(0.0, 255.0) as u8;
            if new_a == orig_a {
                continue;
            }
            let new_px = if new_a == 0 {
                0
            } else {
                (pixels[idx] & 0x00FF_FFFF) | ((new_a as u32) << 24)
            };
            changes.push((idx, new_px));
            let ux = x as u32;
            let uy = y as u32;
            dirty_min_x = dirty_min_x.min(ux);
            dirty_min_y = dirty_min_y.min(uy);
            dirty_max_x = dirty_max_x.max(ux + 1);
            dirty_max_y = dirty_max_y.max(uy + 1);
        }
    }

    let modified_pixels = changes.len();
    IntersectErasePlan {
        result: IntersectEraseResult {
            dirty_rect: (modified_pixels > 0).then_some((
                dirty_min_x,
                dirty_min_y,
                dirty_max_x,
                dirty_max_y,
            )),
            modified_pixels,
            detected_antialias: has_aa,
            erased_edges: 0,
            fell_back_to_stroke_erase: true,
        },
        changes,
    }
}

fn min_signed_dist_to_stroke(px: f32, py: f32, stroke: &[IntersectErasePoint]) -> f32 {
    if stroke.len() == 1 {
        let p = stroke[0];
        return ((px - p.x).hypot(py - p.y)) - p.radius.max(0.75);
    }
    let mut best = f32::INFINITY;
    for win in stroke.windows(2) {
        let a = win[0];
        let b = win[1];
        let abx = b.x - a.x;
        let aby = b.y - a.y;
        let len2 = abx * abx + aby * aby;
        let t = if len2 > 1e-6 {
            (((px - a.x) * abx + (py - a.y) * aby) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cx = a.x + abx * t;
        let cy = a.y + aby * t;
        let r = (a.radius + (b.radius - a.radius) * t).max(0.75);
        let d = (px - cx).hypot(py - cy) - r;
        best = best.min(d);
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn plan_erase_entire_cc(
    pixels: &[u32],
    width: u32,
    _height: u32,
    in_cc: &[u8],
    rx0: usize,
    ry0: usize,
    rw: usize,
    rh: usize,
    sel_mask: Option<&[u8]>,
    has_aa: bool,
    erased_edges: usize,
) -> IntersectErasePlan {
    let w = width as usize;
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
            if in_cc[row_roi + lx] == 0 {
                continue;
            }
            let cx = rx0 + (lx - ROI_PADDING);
            let cidx = row_canvas + cx;
            let orig_a = (pixels[cidx] >> 24) as u8;
            if orig_a == 0 {
                continue;
            }
            let final_a = if let Some(mask) = sel_mask {
                let sel = mask[cidx] as u32;
                if sel == 0 {
                    continue;
                }
                let reduced = (orig_a as u32 * sel + 127) / 255;
                orig_a.saturating_sub(reduced as u8)
            } else {
                0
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
    IntersectErasePlan {
        result: IntersectEraseResult {
            dirty_rect: (modified_pixels > 0).then_some((
                dirty_min_x,
                dirty_min_y,
                dirty_max_x,
                dirty_max_y,
            )),
            modified_pixels,
            detected_antialias: has_aa,
            erased_edges,
            fell_back_to_stroke_erase: false,
        },
        changes,
    }
}

/// 自动检测连通域线稿的抗锯齿特征：返回 `(has_aa, aa_half_width, peak_alpha)`。
fn detect_antialias_profile(
    roi_alpha: &[u8],
    in_cc: &[u8],
    rw: usize,
    rh: usize,
) -> (bool, f32, u8) {
    let mut hist = [0u32; 256];
    let mut total_fg = 0u32;
    let mut edge_total = 0u32;
    let mut edge_semi = 0u32;
    let mut mid_semi = 0u32;

    for y in 1..(rh - 1) {
        let row = y * rw;
        for x in 1..(rw - 1) {
            let i = row + x;
            if in_cc[i] == 0 {
                continue;
            }
            let a = roi_alpha[i];
            if a == 0 {
                continue;
            }
            hist[a as usize] += 1;
            total_fg += 1;

            let touches_bg = roi_alpha[i - 1] == 0
                || roi_alpha[i + 1] == 0
                || roi_alpha[i - rw] == 0
                || roi_alpha[i + rw] == 0;
            if touches_bg {
                edge_total += 1;
                if a <= 245 {
                    edge_semi += 1;
                }
            } else if a > 12 && a <= 235 {
                mid_semi += 1;
            }
        }
    }

    // 计算 90 分位不透明度作为线条代表峰值
    let mut peak_alpha = 255u8;
    if total_fg > 0 {
        let target_rank = ((total_fg as u64) * 90) / 100;
        let mut accum = 0u64;
        for a in 1..=255 {
            accum += hist[a] as u64;
            if accum >= target_rank {
                peak_alpha = a as u8;
                break;
            }
        }
    }
    peak_alpha = peak_alpha.max(32);

    let semi_ratio = if edge_total > 0 {
        edge_semi as f32 / edge_total as f32
    } else {
        0.0
    };
    let has_aa = semi_ratio >= 0.12;

    // 根据第二圈半透明像素比例自适应抗锯齿过渡半宽：
    // 标准锐利 AA（1px 过渡）≈ 0.65px；柔和/高 AA 笔刷（2px+ 过渡）≈ 1.0–1.45px
    let aa_half = if has_aa {
        let soft_ratio = if edge_total > 0 {
            mid_semi as f32 / edge_total as f32
        } else {
            0.0
        };
        (0.65 + (soft_ratio * 0.45)).clamp(0.65, 1.45)
    } else {
        0.0
    };

    (has_aa, aa_half, peak_alpha)
}

/// 构建实体核心掩码 `solid`，兼顾 1px 抗锯齿细线连续性与粗线外晕隔离。
fn build_solid_mask(
    roi_alpha: &[u8],
    in_cc: &[u8],
    rw: usize,
    rh: usize,
    peak_alpha: u8,
    has_aa: bool,
) -> Vec<u8> {
    let mut solid = vec![0u8; rw * rh];
    let core_thresh = if has_aa {
        ((peak_alpha as f32) * 0.42).clamp(24.0, 118.0) as u8
    } else {
        ((peak_alpha as f32) * 0.25).clamp(16.0, 64.0) as u8
    };
    let ridge_thresh = ((peak_alpha as f32) * 0.16).clamp(14.0, 48.0) as u8;

    for y in 1..(rh - 1) {
        let row = y * rw;
        for x in 1..(rw - 1) {
            let i = row + x;
            if in_cc[i] == 0 {
                continue;
            }
            let a = roi_alpha[i];
            if a >= core_thresh {
                solid[i] = 1;
            }
        }
    }

    // 脊线保细：若存在极细的抗锯齿线条（中心 alpha 落在 ridge_thresh..core_thresh），
    // 且不是紧贴在强核心像素外侧的普通光晕，则作为脊线纳入 solid，避免细线断裂。
    if has_aa {
        for y in 1..(rh - 1) {
            let row = y * rw;
            for x in 1..(rw - 1) {
                let i = row + x;
                if in_cc[i] == 0 || solid[i] != 0 {
                    continue;
                }
                let a = roi_alpha[i];
                if a < ridge_thresh {
                    continue;
                }
                let l = roi_alpha[i - 1];
                let r = roi_alpha[i + 1];
                let u = roi_alpha[i - rw];
                let d = roi_alpha[i + rw];
                let is_h_ridge = a >= l && a >= r && (a > l || a > r) && l < core_thresh && r < core_thresh;
                let is_v_ridge = a >= u && a >= d && (a > u || a > d) && u < core_thresh && d < core_thresh;
                if is_h_ridge || is_v_ridge {
                    solid[i] = 1;
                }
            }
        }
    }

    // 填补孤立的 1px 内部空洞，避免粗线内部噪点在骨架上制造伪环
    let snapshot = solid.clone();
    for y in 1..(rh - 1) {
        let row = y * rw;
        for x in 1..(rw - 1) {
            let i = row + x;
            if snapshot[i] == 0
                && snapshot[i - 1] != 0
                && snapshot[i + 1] != 0
                && snapshot[i - rw] != 0
                && snapshot[i + rw] != 0
            {
                solid[i] = 1;
            }
        }
    }

    solid
}

/// Felzenszwalb-Huttenlocher 精确 2D 欧氏距离变换（线性时间 `O(W * H)`）。
/// 背景（`solid == 0`）距离为 0，前景（`solid != 0`）为到最近背景像素中心的精确欧氏距离。
fn compute_exact_edt(solid: &[u8], rw: usize, rh: usize) -> Vec<f32> {
    const INF: f32 = 1e20;
    let n = rw * rh;
    let mut f = vec![0.0f32; n];
    for i in 0..n {
        if solid[i] != 0 {
            f[i] = INF;
        }
    }

    let max_dim = rw.max(rh);
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];
    let mut line = vec![0.0f32; max_dim];
    let mut out = vec![0.0f32; max_dim];

    // 沿列做 1D 距离变换
    for x in 0..rw {
        for y in 0..rh {
            line[y] = f[y * rw + x];
        }
        edt_1d(&line[..rh], &mut out[..rh], &mut v, &mut z);
        for y in 0..rh {
            f[y * rw + x] = out[y];
        }
    }

    // 沿行做 1D 距离变换并开方
    for y in 0..rh {
        let row = y * rw;
        line[..rw].copy_from_slice(&f[row..row + rw]);
        edt_1d(&line[..rw], &mut out[..rw], &mut v, &mut z);
        for x in 0..rw {
            f[row + x] = out[x].sqrt();
        }
    }

    f
}

#[inline]
fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;

    for q in 1..n {
        let fq = f[q];
        if fq >= 1e19 {
            continue;
        }
        loop {
            let vk = v[k];
            let fvk = f[vk];
            let s = if fvk >= 1e19 {
                f32::NEG_INFINITY
            } else {
                ((fq + (q * q) as f32) - (fvk + (vk * vk) as f32)) / (2.0 * (q as f32 - vk as f32))
            };
            if s <= z[k] {
                if k == 0 {
                    v[0] = q;
                    z[0] = f32::NEG_INFINITY;
                    z[1] = f32::INFINITY;
                    break;
                }
                k -= 1;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f32::INFINITY;
                break;
            }
        }
    }

    let mut idx = 0usize;
    for q in 0..n {
        let qf = q as f32;
        while z[idx + 1] < qf {
            idx += 1;
        }
        let vk = v[idx];
        let diff = qf - vk as f32;
        d[q] = diff * diff + f[vk];
    }
}

/// Zhang-Suen 二值骨架细化（仅在 `1..rw-1, 1..rh-1` 内部执行）。
fn zhang_suen_thin(solid: &[u8], rw: usize, rh: usize) -> Vec<u8> {
    thin_ink(solid.to_vec(), rw, rh, usize::MAX, false)
}

/// Only revisit spans whose 3x3 neighbourhood has changed since the same
/// subpass. A thick solid in a bucket reference should not force dozens of
/// full-canvas sweeps. The eraser still thins to convergence.
pub(super) fn thin_ink(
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
fn prune_redundant_l_corners(skel: &mut [u8], rw: usize, rh: usize) {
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
            if (n == 1 && e == 1)
                || (e == 1 && s == 1)
                || (s == 1 && w == 1)
                || (w == 1 && n == 1)
            {
                skel[i] = 0;
            }
        }
    }
}

const NEIGH8_DX: [isize; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
const NEIGH8_DY: [isize; 8] = [-1, -1, 0, 1, 1, 1, 0, -1];

pub(super) fn skeleton_neighbors(skel: &[u8], i: usize, rw: usize) -> [Option<usize>; 8] {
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
fn build_skeleton_graph(skel: &[u8], rw: usize, rh: usize) -> (Vec<GraphNode>, Vec<GraphEdge>) {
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
fn radius_at(edt: &[f32], idx: usize) -> f32 {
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
fn prune_false_spurs(nodes: &mut [GraphNode], edges: &mut [GraphEdge], edt: &[f32], rw: usize) {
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
            let (j_nid, tip_nid) = if nodes[sn].is_junction && !nodes[en].is_junction && inc[en].len() == 1 {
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
fn build_junction_clusters(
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
fn assign_pixel_owners(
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

fn is_inside_incident_cluster_core(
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

/// 交点外侧按分支测量的线宽、方向和截面中心。
#[derive(Debug, Clone)]
struct BranchInfo {
    /// 经法线亚像素质心校准后的锚点坐标
    anchor_x: f32,
    anchor_y: f32,
    /// 指向交点内部的单位切线方向
    in_dx: f32,
    in_dy: f32,
    /// 经法线截面 Alpha 积分校准后的半宽
    clean_radius: f32,
    /// 本分支实测的抗锯齿过渡半宽（硬边为 0）
    branch_aa_half: f32,
    /// 用于估计切线的外侧采样长度
    sample_length: f32,
}

#[derive(Clone, Default)]
struct JunctionEnvelopes {
    kept: Vec<CapsuleSeg>,
    erased: Vec<CapsuleSeg>,
    reach: f32,
}

impl JunctionEnvelopes {
    // 归属交点或保留边的像素只在擦除分支实际覆盖处修边。
    // 交点另一侧的原线（包括抗锯齿边缘）不能按拟合线条重绘。
    fn target_alpha(&self, px: f32, py: f32, alpha: u8, peak: u8, erased: bool) -> u8 {
        let (erased_dist, erased_aa) = min_signed_dist_to_capsules(px, py, &self.erased);
        let outside_erased = erased_dist > erased_aa.max(0.15);
        if !erased && outside_erased {
            return alpha;
        }
        // 粗线边缘有时更靠近细线骨架。此处根据两支线的实际宽度纠正归属。
        let (dist, aa) = min_signed_dist_to_capsules(px, py, &self.kept);
        if outside_erased && dist <= aa.max(0.15) {
            return alpha;
        }
        coverage_to_target_alpha(alpha, peak, dist, aa)
    }
}

/// 为活跃交点计算保留线和擦除分支在交点附近的包络。
fn build_active_junction_envelopes(
    cluster: &JunctionCluster,
    edges: &[GraphEdge],
    edge_erased: &[bool],
    raster: &JunctionRaster<'_>,
) -> JunctionEnvelopes {
    let mut kept_branches = Vec::new();
    let mut erased_branches = Vec::new();
    let mut reach = 0.0f32;

    for &(eid, starts_at_cluster) in &cluster.incident_edges {
        let e = &edges[eid];
        if !e.alive || e.pixels.is_empty() {
            continue;
        }
        // 整理为“从交点出发向外延伸”的点序列
        let ordered: Vec<usize> = if starts_at_cluster {
            e.pixels.clone()
        } else {
            e.pixels.iter().rev().copied().collect()
        };

        let branch = extract_branch_info(&ordered, cluster, raster, eid);
        if edge_erased[eid] {
            let dx = cluster.center_x - branch.anchor_x;
            let dy = cluster.center_y - branch.anchor_y;
            reach = reach.max(dx.hypot(dy) + branch.clean_radius + branch.branch_aa_half.max(0.15));
            erased_branches.push(branch);
        } else {
            kept_branches.push(branch);
        }
    }

    let mut capsules: Vec<CapsuleSeg> = Vec::new();
    let mut bridge_segments: Vec<((f32, f32), (f32, f32))> = Vec::new();

    // 1. 沿截面拟合出的切线连接外侧采样区，避免把骨架台阶当作实际的轮廓。
    for b in &kept_branches {
        capsules.push(CapsuleSeg {
            ax: b.anchor_x,
            ay: b.anchor_y,
            ar: b.clean_radius,
            bx: b.anchor_x - b.in_dx * b.sample_length,
            by: b.anchor_y - b.in_dy * b.sample_length,
            br: b.clean_radius,
            flat_cap_b: false,
            aa_half: b.branch_aa_half,
        });
    }

    // 2. 共线保留边贪心配对 -> 用三次 Hermite 样条构造平滑贯通桥
    let m = kept_branches.len();
    let mut paired = vec![false; m];
    let mut candidates: Vec<(f32, usize, usize)> = Vec::new();
    for i in 0..m {
        for j in (i + 1)..m {
            let bi = &kept_branches[i];
            let bj = &kept_branches[j];
            let dir_dot = bi.in_dx * bj.in_dx + bi.in_dy * bj.in_dy;
            if dir_dot > -0.50 {
                continue;
            }
            let vx = bj.anchor_x - bi.anchor_x;
            let vy = bj.anchor_y - bi.anchor_y;
            let vlen = vx.hypot(vy);
            if vlen < 1e-4 {
                continue;
            }
            let ux = vx / vlen;
            let uy = vy / vlen;
            let align_i = bi.in_dx * ux + bi.in_dy * uy;
            let align_j = -(bj.in_dx * ux + bj.in_dy * uy);
            if align_i < 0.60 || align_j < 0.60 {
                continue;
            }
            let score = (-dir_dot) * 0.5 + (align_i + align_j) * 0.25;
            candidates.push((score, i, j));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));

    for (_, i, j) in candidates {
        if paired[i] || paired[j] {
            continue;
        }
        paired[i] = true;
        paired[j] = true;
        let bi = &kept_branches[i];
        let bj = &kept_branches[j];
        let bridge_aa = (bi.branch_aa_half + bj.branch_aa_half) * 0.5;
        let prev_len = capsules.len();
        append_hermite_capsules(
            &mut capsules,
            (bi.anchor_x, bi.anchor_y),
            (bi.in_dx, bi.in_dy),
            bi.clean_radius,
            (bj.anchor_x, bj.anchor_y),
            (-bj.in_dx, -bj.in_dy),
            bj.clean_radius,
            bridge_aa,
        );
        for seg in &capsules[prev_len..] {
            bridge_segments.push(((seg.ax, seg.ay), (seg.bx, seg.by)));
        }
    }

    // 3. 未配对的保留边：
    //    若本交点存在贯通桥，则精准计算该射线与贯通桥中心线的几何交点，并使用平截端面 `flat_cap_b = true`
    //    在交点中心线处干净截断，避免斜交圆帽从贯通桥对侧凸出 1px 台阶；
    //    若无贯通桥（例如纯 L 拐角），则平滑延伸至交点团簇中心并以圆帽闭合。
    let has_bridge = !bridge_segments.is_empty();
    let extend = |bi: &BranchInfo| {
        let end_pt = if has_bridge {
            ray_intersect_polyline(
                (bi.anchor_x, bi.anchor_y),
                (bi.in_dx, bi.in_dy),
                &bridge_segments,
            )
            .unwrap_or_else(|| {
                let vx = cluster.center_x - bi.anchor_x;
                let vy = cluster.center_y - bi.anchor_y;
                let proj = (vx * bi.in_dx + vy * bi.in_dy).max(0.0);
                (bi.anchor_x + bi.in_dx * proj, bi.anchor_y + bi.in_dy * proj)
            })
        } else {
            let vx = cluster.center_x - bi.anchor_x;
            let vy = cluster.center_y - bi.anchor_y;
            let proj = (vx * bi.in_dx + vy * bi.in_dy).max(0.0);
            let tip_x = bi.anchor_x + bi.in_dx * proj;
            let tip_y = bi.anchor_y + bi.in_dy * proj;
            if (tip_x - cluster.center_x).hypot(tip_y - cluster.center_y)
                <= cluster.max_radius * 0.85
            {
                (tip_x, tip_y)
            } else {
                (cluster.center_x, cluster.center_y)
            }
        };
        CapsuleSeg {
            ax: bi.anchor_x,
            ay: bi.anchor_y,
            ar: bi.clean_radius,
            bx: end_pt.0,
            by: end_pt.1,
            br: bi.clean_radius,
            flat_cap_b: has_bridge,
            aa_half: bi.branch_aa_half,
        }
    };
    for (i, bi) in kept_branches.iter().enumerate() {
        if !paired[i] {
            capsules.push(extend(bi));
        }
    }

    JunctionEnvelopes {
        kept: capsules,
        erased: erased_branches
            .iter()
            .map(|bi| {
                let mut seg = extend(bi);
                // 在整个交点分析范围内沿拟合切线判定覆盖，避免锚点圆帽漏掉外侧。
                seg.ax -= bi.in_dx * reach;
                seg.ay -= bi.in_dy * reach;
                seg
            })
            .collect(),
        reach,
    }
}

/// 求射线 `(origin + t * dir, t >= 0)` 与折线段的最近正向交点。
fn ray_intersect_polyline(
    origin: (f32, f32),
    dir: (f32, f32),
    segments: &[((f32, f32), (f32, f32))],
) -> Option<(f32, f32)> {
    let mut best_t = f32::INFINITY;
    let mut best_pt = None;
    for &(a, b) in segments {
        let sx = b.0 - a.0;
        let sy = b.1 - a.1;
        let denom = dir.0 * sy - dir.1 * sx;
        if denom.abs() < 1e-5 {
            continue;
        }
        let qpx = a.0 - origin.0;
        let qpy = a.1 - origin.1;
        let t = (qpx * sy - qpy * sx) / denom;
        let u = (qpx * dir.1 - qpy * dir.0) / denom;
        if t >= 0.0 && (-0.05..=1.05).contains(&u) && t < best_t {
            best_t = t;
            best_pt = Some((origin.0 + dir.0 * t, origin.1 + dir.1 * t));
        }
    }
    best_pt
}

struct JunctionRaster<'a> {
    alpha: &'a [u8],
    owner_kind: &'a [u8],
    owner_id: &'a [u32],
    edt: &'a [f32],
    peak_alpha: u8,
    aa_half: f32,
    rw: usize,
    rh: usize,
}

impl JunctionRaster<'_> {
    // 线宽和中心只从本支线的像素估计，避免在锐角处把邻线也积进截面。
    fn sample_edge_alpha(&self, eid: usize, fx: f32, fy: f32) -> f32 {
        let (rw, rh) = (self.rw, self.rh);
        let alpha = |i: usize| {
            if self.owner_kind[i] == OWNER_EDGE && self.owner_id[i] as usize == eid {
                self.alpha[i] as f32
            } else {
                0.0
            }
        };
        let u = fx - 0.5;
        let v = fy - 0.5;
        if u < 0.0 || v < 0.0 || u > (rw as f32 - 1.0) || v > (rh as f32 - 1.0) {
            return 0.0;
        }
        let x0 = u.floor() as usize;
        let y0 = v.floor() as usize;
        let x1 = (x0 + 1).min(rw - 1);
        let y1 = (y0 + 1).min(rh - 1);
        let tx = u - x0 as f32;
        let ty = v - y0 as f32;
        let a00 = alpha(y0 * rw + x0);
        let a10 = alpha(y0 * rw + x1);
        let a01 = alpha(y1 * rw + x0);
        let a11 = alpha(y1 * rw + x1);
        let top = a00 + (a10 - a00) * tx;
        let bot = a01 + (a11 - a01) * tx;
        top + (bot - top) * ty
    }
}

/// 沿局部法线方向采样真实 Alpha 截面，返回 `(subpixel_center_offset, exact_half_width, measured_aa_half)`。
/// 直接测量真实线稿的精确亚像素中心与真实积分半宽，彻底消除偶数宽线 0.5px 骨架偏置与 AA 接缝断层。
fn measure_cross_section(
    raster: &JunctionRaster<'_>,
    eid: usize,
    cx: f32,
    cy: f32,
    nx: f32,
    ny: f32,
    approx_r: f32,
) -> Option<(f32, f32, f32)> {
    let step = 0.25f32;
    let max_reach = (approx_r + 4.5).clamp(4.0, 96.0);
    let max_steps = (max_reach / step).ceil() as i32;
    let peak_f = raster.peak_alpha as f32;

    // 分别向 +n 和 -n 两侧扫描直到离开线条（连续 3 步 <= 1.0）
    let mut samples: Vec<(f32, f32)> = Vec::with_capacity((max_steps as usize) * 2 + 1);
    let scan_side = |sign: f32, out: &mut Vec<(f32, f32)>| {
        let mut zero_run = 0u32;
        let start = if sign > 0.0 { 0 } else { 1 };
        for k in start..=max_steps {
            let s = sign * (k as f32) * step;
            let a = raster.sample_edge_alpha(eid, cx + nx * s, cy + ny * s);
            if a <= 1.0 {
                zero_run += 1;
                if zero_run >= 3 {
                    break;
                }
            } else {
                zero_run = 0;
                out.push((s, (a / peak_f).min(1.0)));
            }
        }
    };
    scan_side(1.0, &mut samples);
    scan_side(-1.0, &mut samples);
    if samples.is_empty() {
        return None;
    }

    let mut sum_cov = 0.0f32;
    let mut sum_s_cov = 0.0f32;
    let mut semi_span = 0.0f32;
    for &(s, cov) in &samples {
        sum_cov += cov;
        sum_s_cov += s * cov;
        if cov > 0.04 && cov < 0.94 {
            semi_span += step;
        }
    }
    if sum_cov < 0.5 {
        return None;
    }
    let center_offset = (sum_s_cov / sum_cov).clamp(-1.25, 1.25);
    // 积分总覆盖宽度 = sum_cov * step，真实半宽 = 0.5 * total_width
    let exact_half_width = (sum_cov * step * 0.5).max(0.45);
    // 两侧共有 2 条边缘，单侧半透明过渡带总宽约 `semi_span * 0.5`，过渡半宽 `aa_half` 为其一半
    let single_edge_width = semi_span * 0.5;
    let measured_aa_half = if single_edge_width < 0.35 {
        0.0
    } else {
        (single_edge_width * 0.55).clamp(0.55, 1.55)
    };
    Some((center_offset, exact_half_width, measured_aa_half))
}

fn extract_branch_info(
    ordered: &[usize],
    cluster: &JunctionCluster,
    raster: &JunctionRaster<'_>,
    eid: usize,
) -> BranchInfo {
    let rw = raster.rw;
    let edt = raster.edt;
    let len = ordered.len();
    // 从分叉向外走一个局部线宽，避开两条线混在一起的截面。
    let skip_dist = (cluster.max_radius * 2.0).max(2.0);
    let mut anchor_idx = 0usize;
    let mut accum = 0.0f32;
    for i in 1..len {
        let ax = (ordered[i - 1] % rw) as f32;
        let ay = (ordered[i - 1] / rw) as f32;
        let bx = (ordered[i] % rw) as f32;
        let by = (ordered[i] / rw) as f32;
        accum += (bx - ax).hypot(by - ay);
        if accum >= skip_dist {
            anchor_idx = i;
            break;
        }
    }
    if len <= 2 {
        anchor_idx = 0;
    } else if anchor_idx >= len - 1 {
        anchor_idx = len / 2;
    }

    // 多取几个相邻截面，避免一两级像素台阶左右切线方向。
    let win_len = ((cluster.max_radius * 2.5).ceil() as usize).clamp(8, 12);
    let sample_end = (anchor_idx + win_len).min(len);
    let mut rs: Vec<f32> = ordered[anchor_idx..sample_end]
        .iter()
        .map(|&p| radius_at(edt, p))
        .collect();
    if rs.is_empty() {
        rs.push(radius_at(edt, ordered[anchor_idx]));
    }
    rs.sort_by(|a, b| a.total_cmp(b));
    let approx_radius = rs[rs.len() / 2];

    let raw_anchor_px = ordered[anchor_idx];
    let raw_anchor_x = (raw_anchor_px % rw) as f32 + 0.5;
    let raw_anchor_y = (raw_anchor_px / rw) as f32 + 0.5;

    // 取整个窗口的弦向作为初值。单步方向受像素阶梯影响，不能直接当作切线。
    let last = ordered[sample_end - 1];
    let mut dx = raw_anchor_x - ((last % rw) as f32 + 0.5);
    let mut dy = raw_anchor_y - ((last / rw) as f32 + 0.5);
    if dx == 0.0 && dy == 0.0 {
        dx = cluster.center_x - raw_anchor_x;
        dy = cluster.center_y - raw_anchor_y;
    }
    let len_dir = dx.hypot(dy).max(1e-4);
    let (in_dx, in_dy) = (dx / len_dir, dy / len_dir);

    // 法线单位向量 `(-in_dy, in_dx)`：在锚点外侧多点做亚像素截面精准校准
    let nx = -in_dy;
    let ny = in_dx;
    let mut centers = Vec::new();
    let mut radii = Vec::new();
    let mut aas = Vec::new();
    for &p in &ordered[anchor_idx..sample_end] {
        let px = (p % rw) as f32 + 0.5;
        let py = (p / rw) as f32 + 0.5;
        if let Some((off, exact_r, meas_aa)) =
            measure_cross_section(raster, eid, px, py, nx, ny, approx_radius)
        {
            // 排除仍受交点膨胀影响的异常宽截面
            if exact_r <= approx_radius + 1.75 {
                let (x, y) = (px - raw_anchor_x, py - raw_anchor_y);
                centers.push((x * in_dx + y * in_dy, x * nx + y * ny + off));
                radii.push(exact_r);
                aas.push(meas_aa);
            }
        }
    }

    // 对截面质心做直线拟合，同时校正锚点偏移和切线。不同台阶的法向偏移
    // 参照各自的骨架像素，先统一到锚点坐标系才能一起使用。
    let count = centers.len().max(1) as f32;
    let mean_t = centers.iter().map(|p| p.0).sum::<f32>() / count;
    let mean_s = centers.iter().map(|p| p.1).sum::<f32>() / count;
    let mut variance = 0.0;
    let mut covariance = 0.0;
    for (t, s) in centers {
        variance += (t - mean_t).powi(2);
        covariance += (t - mean_t) * (s - mean_s);
    }
    let slope = if variance > 1.0 {
        covariance / variance
    } else {
        0.0
    };
    let center_shift = (mean_s - slope * mean_t).clamp(-1.25, 1.25);
    let scale = slope.hypot(1.0);
    let in_dx = (in_dx + nx * slope) / scale;
    let in_dy = (in_dy + ny * slope) / scale;
    let (clean_radius, branch_aa_half) = if !radii.is_empty() {
        radii.sort_by(|a, b| a.total_cmp(b));
        aas.sort_by(|a, b| a.total_cmp(b));
        let med_r = radii[radii.len() / 2];
        // 双线性采样本身会拓宽边缘，避免将这部分额外模糊再施加到交点。
        let measured = aas[aas.len() / 2];
        let med_aa = if measured > 0.0 {
            measured.min(raster.aa_half)
        } else {
            raster.aa_half
        };
        (med_r / scale, med_aa)
    } else {
        (approx_radius, raster.aa_half)
    };

    let anchor_x = raw_anchor_x + nx * center_shift;
    let anchor_y = raw_anchor_y + ny * center_shift;

    BranchInfo {
        anchor_x,
        anchor_y,
        in_dx,
        in_dy,
        clean_radius,
        branch_aa_half,
        sample_length: len_dir,
    }
}

/// 采样三次 Hermite 曲线为子像素变半径胶囊序列。
#[allow(clippy::too_many_arguments)]
fn append_hermite_capsules(
    out: &mut Vec<CapsuleSeg>,
    p0: (f32, f32),
    t0_unit: (f32, f32),
    r0: f32,
    p1: (f32, f32),
    t1_unit: (f32, f32),
    r1: f32,
    aa_half: f32,
) {
    let chord = (p1.0 - p0.0).hypot(p1.1 - p0.1);
    if chord < 1e-4 {
        out.push(CapsuleSeg {
            ax: p0.0,
            ay: p0.1,
            ar: r0.max(r1),
            bx: p0.0,
            by: p0.1,
            br: r0.max(r1),
            flat_cap_b: false,
            aa_half,
        });
        return;
    }
    let tangent_scale = chord * 0.45;
    let m0 = (t0_unit.0 * tangent_scale, t0_unit.1 * tangent_scale);
    let m1 = (t1_unit.0 * tangent_scale, t1_unit.1 * tangent_scale);
    let steps = ((chord * 1.5).ceil() as usize).clamp(2, 64);

    let mut prev_x = p0.0;
    let mut prev_y = p0.1;
    let mut prev_r = r0;
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;

        let x = h00 * p0.0 + h10 * m0.0 + h01 * p1.0 + h11 * m1.0;
        let y = h00 * p0.1 + h10 * m0.1 + h01 * p1.1 + h11 * m1.1;
        let r = r0 + (r1 - r0) * t;
        out.push(CapsuleSeg {
            ax: prev_x,
            ay: prev_y,
            ar: prev_r,
            bx: x,
            by: y,
            br: r,
            flat_cap_b: false,
            aa_half,
        });
        prev_x = x;
        prev_y = y;
        prev_r = r;
    }
}

#[inline]
fn min_signed_dist_to_capsules(px: f32, py: f32, capsules: &[CapsuleSeg]) -> (f32, f32) {
    let mut best = f32::INFINITY;
    let mut best_aa = 0.0;
    for c in capsules {
        let abx = c.bx - c.ax;
        let aby = c.by - c.ay;
        let len2 = abx * abx + aby * aby;
        let d = if len2 > 1e-6 {
            let raw_t = ((px - c.ax) * abx + (py - c.ay) * aby) / len2;
            if c.flat_cap_b && raw_t > 1.0 {
                // 平截端面：超出终点 `b` 的正向投影距离与径向距离共同构成方头截止，
                // 避免未配对斜边端头圆帽穿透贯通桥对侧产生 1px 台阶。
                let len = len2.sqrt();
                let axial_over = (raw_t - 1.0) * len;
                let cx = c.bx;
                let cy = c.by;
                let radial = ((px - cx) * (-aby / len) + (py - cy) * (abx / len)).abs() - c.br;
                if radial > 0.0 {
                    axial_over.hypot(radial)
                } else {
                    axial_over
                }
            } else {
                let t = raw_t.clamp(0.0, 1.0);
                let cx = c.ax + abx * t;
                let cy = c.ay + aby * t;
                let r = c.ar + (c.br - c.ar) * t;
                (px - cx).hypot(py - cy) - r
            }
        } else {
            (px - c.ax).hypot(py - c.ay) - c.ar
        };
        if d < best {
            best = d;
            best_aa = c.aa_half;
        }
    }
    (best, best_aa)
}

#[inline]
fn coverage_to_target_alpha(orig_a: u8, peak_alpha: u8, signed_dist: f32, aa_half: f32) -> u8 {
    if aa_half == 0.0 {
        // 硬边线的像素中心沿台阶跳动，给保留线留下小于半像素的取整余量。
        if signed_dist <= 0.30 {
            orig_a
        } else {
            0
        }
    } else {
        if signed_dist <= -aa_half {
            return orig_a;
        }
        if signed_dist >= aa_half {
            return 0;
        }
        let t = ((aa_half - signed_dist) / (2.0 * aa_half)).clamp(0.0, 1.0);
        let cov = t * t * (3.0 - 2.0 * t);
        let cap = ((peak_alpha as f32) * cov).round().clamp(0.0, 255.0) as u8;
        orig_a.min(cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 辅助画线：在直通 ARGB8888 画布上画抗锯齿或硬边圆帽线段。
    fn draw_line(
        buf: &mut [u32],
        w: u32,
        h: u32,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        radius: f32,
        color_rgb: u32,
        aa: bool,
    ) {
        let min_x = (ax.min(bx) - radius - 2.0).floor().max(0.0) as u32;
        let min_y = (ay.min(by) - radius - 2.0).floor().max(0.0) as u32;
        let max_x = (ax.max(bx) + radius + 2.0).ceil().min(w as f32) as u32;
        let max_y = (ay.max(by) + radius + 2.0).ceil().min(h as f32) as u32;
        let abx = bx - ax;
        let aby = by - ay;
        let len2 = abx * abx + aby * aby;
        for y in min_y..max_y {
            let py = y as f32 + 0.5;
            for x in min_x..max_x {
                let px = x as f32 + 0.5;
                let t = if len2 > 1e-6 {
                    (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d = (px - (ax + abx * t)).hypot(py - (ay + aby * t)) - radius;
                let cov = if aa {
                    let u = ((0.65 - d) / 1.3).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                } else if d <= 0.05 {
                    1.0
                } else {
                    0.0
                };
                if cov <= 0.0 {
                    continue;
                }
                let src_a = (cov * 255.0).round().clamp(0.0, 255.0) as u32;
                let idx = (y * w + x) as usize;
                let dst_a = buf[idx] >> 24;
                let out_a = (dst_a + src_a - (dst_a * src_a) / 255).min(255);
                if out_a > 0 {
                    buf[idx] = (out_a << 24) | (color_rgb & 0x00FF_FFFF);
                }
            }
        }
    }

    fn draw_circle_ring(
        buf: &mut [u32],
        w: u32,
        h: u32,
        cx: f32,
        cy: f32,
        ring_r: f32,
        stroke_r: f32,
        aa: bool,
    ) {
        for y in 0..h {
            let py = y as f32 + 0.5;
            for x in 0..w {
                let px = x as f32 + 0.5;
                let d = ((px - cx).hypot(py - cy) - ring_r).abs() - stroke_r;
                let cov = if aa {
                    let u = ((0.65 - d) / 1.3).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                } else if d <= 0.05 {
                    1.0
                } else {
                    0.0
                };
                if cov <= 0.0 {
                    continue;
                }
                let src_a = (cov * 255.0).round().clamp(0.0, 255.0) as u32;
                let idx = (y * w + x) as usize;
                let dst_a = buf[idx] >> 24;
                let out_a = (dst_a + src_a - (dst_a * src_a) / 255).min(255);
                if out_a > 0 {
                    buf[idx] = (out_a << 24) | 0x0018_1820;
                }
            }
        }
    }

    fn alpha_at(buf: &[u32], w: u32, x: u32, y: u32) -> u8 {
        (buf[(y * w + x) as usize] >> 24) as u8
    }

    #[test]
    fn stair_steps_and_diagonals_form_one_unbranched_edge() {
        let w = 32;
        let mut skel = vec![0; w * w];
        for i in 3..=26 {
            skel[i * w + i] = 1;
            if i < 18 {
                skel[i * w + i + 1] = 1;
            }
        }
        let (nodes, edges) = build_skeleton_graph(&skel, w, w);
        assert_eq!(nodes.len(), 2);
        assert!(nodes.iter().all(|n| !n.is_junction));
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].pixels.len(), 37);
    }

    #[test]
    fn large_eraser_on_slanted_tip_preserves_neighboring_hairline() {
        // 画布旋转后看到的横线在像素网格中呈长阶梯。68px 的橡皮只碰到斜线末端。
        let w = 192u32;
        let mut buf = vec![0; (w * w) as usize];
        draw_line(
            &mut buf, w, w, 56.0, 156.0, 136.0, 36.0, 0.7, 0x132431, true,
        );
        draw_line(
            &mut buf, w, w, 84.0, 21.0, 108.0, 171.0, 1.1, 0x132431, true,
        );
        let before = buf.clone();
        let hit = IntersectErasePoint {
            x: 70.91,
            y: 39.3,
            radius: 34.0,
        };
        let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);

        assert_eq!(res.erased_edges, 1);
        for y in 0..w {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if y <= 90 && x < 96 {
                    assert_eq!(buf[i], 0, "目标分支 ({x},{y}) 残留");
                }
                if x >= 98 || y >= 99 {
                    assert_eq!(buf[i], before[i], "保留分支 ({x},{y}) 被修改");
                }
            }
        }
    }

    #[test]
    fn oblique_crossings_only_modify_the_hit_arm_and_its_overlap() {
        let w = 116u32;
        let (cx, cy) = (58.2, 58.15);
        // 包含细线穿过粗线、粗线穿过细线、硬边像素线和极细抗锯齿线。
        for (r, arm_r, aa) in [
            (1.0, 3.0, true),
            (3.5, 1.2, true),
            (0.6, 0.6, false),
            (0.55, 0.55, true),
        ] {
            for angle in [-176.0_f32, -92.0, -56.0, 12.0, 44.0, 52.0, 72.0, 124.0] {
                let (dy, dx) = angle.to_radians().sin_cos();
                let mut bar = vec![0; (w * w) as usize];
                draw_line(
                    &mut bar,
                    w,
                    w,
                    cx - dx * 48.0,
                    cy - dy * 48.0,
                    cx + dx * 48.0,
                    cy + dy * 48.0,
                    r,
                    0x123456,
                    aa,
                );
                for cross in [30.0_f32, 43.0, 90.0, 135.0] {
                    let (ay, ax) = (angle - cross).to_radians().sin_cos();
                    let mut buf = bar.clone();
                    draw_line(
                        &mut buf,
                        w,
                        w,
                        cx - ax * 48.0,
                        cy - ay * 48.0,
                        cx + ax * 48.0,
                        cy + ay * 48.0,
                        arm_r,
                        0x123456,
                        aa,
                    );
                    let hit = IntersectErasePoint {
                        x: cx + ax * 35.0,
                        y: cy + ay * 35.0,
                        radius: 3.5,
                    };
                    let before = buf.clone();
                    let res =
                        erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);
                    assert_eq!(res.erased_edges, 1);
                    // 两线半宽与两侧 AA 边缘沿交角投影，界外不应有任何混合像素。
                    let overlap = (r + arm_r + 1.5) / cross.to_radians().sin();
                    for (i, &px) in before.iter().enumerate() {
                        if px == 0 {
                            continue;
                        }
                        let x = (i as u32 % w) as f32 + 0.5 - cx;
                        let y = (i as u32 / w) as f32 + 0.5 - cy;
                        if x.hypot(y) > overlap {
                            let erased = bar[i] == 0 && x * ax + y * ay > 0.0;
                            assert_eq!(
                                buf[i],
                                if erased { 0 } else { px },
                                "r={r}/{arm_r}, {angle}° 交 {cross}°，相对位置 ({x},{y})"
                            );
                        }
                        // 即使在重叠区，保留线的实心部分也不能被切断。
                        if bar[i] >> 24 == 255 {
                            assert!(
                                buf[i] >> 24 >= 180,
                                "主干变淡 r={r}/{arm_r}, {angle}° 交 {cross}°，相对位置 ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn erase_includes_faint_tip_at_canvas_boundary_but_keeps_unconnected_ink() {
        let w = 32u32;
        let mut buf = vec![0; (w * w) as usize];
        for y in 1..30 {
            buf[(y * w + 16) as usize] = 0xff00_0000;
        }
        buf[16] = 0x0300_0000;
        buf[19] = 0x0300_0000;
        let hit = IntersectErasePoint {
            x: 16.5,
            y: 10.5,
            radius: 2.0,
        };
        let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);
        assert_eq!(buf[16], 0);
        assert_eq!(buf[19], 0x0300_0000);
        assert_eq!(res.dirty_rect, Some((16, 0, 17, 30)));
    }

    #[test]
    fn neighboring_t_junctions_keep_an_independent_middle_segment() {
        let w = 80u32;
        let mut buf = vec![0; (w * w) as usize];
        draw_line(&mut buf, w, w, 8.0, 40.0, 72.0, 40.0, 1.5, 0, true);
        draw_line(&mut buf, w, w, 35.0, 8.0, 35.0, 40.0, 1.5, 0, true);
        draw_line(&mut buf, w, w, 45.0, 40.0, 45.0, 72.0, 1.5, 0, true);
        let hit = IntersectErasePoint {
            x: 40.0,
            y: 40.0,
            radius: 1.0,
        };
        let res = erase_intersecting_lines_in_place(&mut buf, w, w, &[hit], None, false);
        assert_eq!(res.erased_edges, 1);
        assert_eq!(alpha_at(&buf, w, 40, 40), 0);
        for (x, y) in [(35, 20), (45, 60), (25, 40), (55, 40)] {
            assert_eq!(alpha_at(&buf, w, x, y), 255);
        }
    }

    #[test]
    fn hard_1px_cross_erases_only_touched_arm_without_aa_bleed() {
        let (w, h) = (41u32, 41u32);
        let mut buf = vec![0u32; (w * h) as usize];
        // 1px 硬边十字交叉于 (20, 20)
        for x in 4..=36 {
            buf[(20 * w + x) as usize] = 0xFF00_0000;
        }
        for y in 4..=36 {
            buf[(y * w + 20) as usize] = 0xFF00_0000;
        }

        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 20.5,
                y: 10.5,
                radius: 2.0,
            }],
            None,
            false,
        );
        assert!(!res.detected_antialias, "硬边像素线不应误判为抗锯齿");
        assert_eq!(res.erased_edges, 1);

        // 上方支线 (y = 4..=19) 应彻底清零
        for y in 4..=19 {
            assert_eq!(alpha_at(&buf, w, 20, y), 0, "上支线 y={y} 应被彻底擦除");
        }
        // 交点及横线、下方支线应 100% 硬边完整保留
        for x in 4..=36 {
            assert_eq!(alpha_at(&buf, w, x, 20), 255, "横线 x={x} 应完整保留");
        }
        for y in 20..=36 {
            assert_eq!(alpha_at(&buf, w, 20, y), 255, "下支线 y={y} 应完整保留");
        }
        // 不允许引入任何半透明杂点
        for &px in &buf {
            let a = (px >> 24) as u8;
            assert!(a == 0 || a == 255, "硬边模式不得引入半透明像素 alpha={a}");
        }
    }

    #[test]
    fn antialiased_cross_erases_arm_cleanly_and_restores_aa_junction() {
        let (w, h) = (120u32, 120u32);
        let mut expected_kept = vec![0u32; (w * h) as usize];
        // 完整横线 + 下半竖线（作为理想参考）
        draw_line(&mut expected_kept, w, h, 15.0, 60.0, 105.0, 60.0, 3.0, 0x0010_1010, true);
        draw_line(&mut expected_kept, w, h, 60.0, 60.0, 60.0, 105.0, 2.5, 0x0010_1010, true);

        let mut buf = vec![0u32; (w * h) as usize];
        draw_line(&mut buf, w, h, 15.0, 60.0, 105.0, 60.0, 3.0, 0x0010_1010, true);
        draw_line(&mut buf, w, h, 60.0, 15.0, 60.0, 105.0, 2.5, 0x0010_1010, true);

        // 划过上方竖线出头
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[
                IntersectErasePoint { x: 52.0, y: 32.0, radius: 4.0 },
                IntersectErasePoint { x: 68.0, y: 32.0, radius: 4.0 },
            ],
            None,
            false,
        );
        assert!(res.detected_antialias, "应自动检测到抗锯齿线稿");
        assert_eq!(res.erased_edges, 1);

        // 上方出头区域 (y = 10..52) 含所有 AA 光晕必须彻底归零（零灰边残留）
        for y in 10..52 {
            for x in 50..70 {
                assert_eq!(
                    alpha_at(&buf, w, x, y),
                    0,
                    "上方被擦除线条 ({x},{y}) 不得残留任何 AA 灰边"
                );
            }
        }
        // 横线中心线应 100% 完整，无任何缺口
        for x in 18..=102 {
            assert_eq!(alpha_at(&buf, w, x, 60), 255, "横线中心 x={x} 不得被啃出缺口");
        }
        // 下方支线完整保留
        for y in 62..=100 {
            assert_eq!(alpha_at(&buf, w, 60, y), 255, "下支线 y={y} 应完整保留");
        }
        // 交点上缘（横线上边缘 y=56..=58, x=57..=63）应具有平滑抗锯齿过渡，且贴近参考图
        let mut junction_mae = 0u64;
        let mut junction_cnt = 0u64;
        for y in 54..66 {
            for x in 52..68 {
                let da = (alpha_at(&buf, w, x, y) as i32 - alpha_at(&expected_kept, w, x, y) as i32).abs();
                junction_mae += da as u64;
                junction_cnt += 1;
            }
        }
        let avg_err = junction_mae as f32 / junction_cnt as f32;
        assert!(
            avg_err < 14.0,
            "交点区域抗锯齿重建平均误差应很小，实际 avg_err={avg_err:.2}"
        );
    }

    #[test]
    fn acute_30_deg_thick_cross_merges_junction_and_erases_single_arm() {
        let (w, h) = (180u32, 180u32);
        let mut buf = vec![0u32; (w * h) as usize];
        // 水平粗线 (r=4) 与 30° 斜交粗线 (r=3.5) 交于 (90, 90)
        draw_line(&mut buf, w, h, 20.0, 90.0, 160.0, 90.0, 4.0, 0x0010_1010, true);
        let rad = 30.0f32.to_radians();
        let dx = 70.0 * rad.cos();
        let dy = 70.0 * rad.sin();
        draw_line(
            &mut buf,
            w,
            h,
            90.0 - dx,
            90.0 - dy,
            90.0 + dx,
            90.0 + dy,
            3.5,
            0x0010_1010,
            true,
        );

        // 仅擦除右上斜腿（从交点向右下/左上之一：这里擦左上腿 (90-dx*0.6, 90-dy*0.6)）
        let hit_x = 90.0 - dx * 0.65;
        let hit_y = 90.0 - dy * 0.65;
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: hit_x,
                y: hit_y,
                radius: 5.0,
            }],
            None,
            false,
        );
        assert_eq!(res.erased_edges, 1, "30° 粗线斜交应精确只擦除被碰到的 1 条腿");

        // 左上被擦除腿应彻底清空
        assert_eq!(alpha_at(&buf, w, hit_x as u32, hit_y as u32), 0);
        // 其余三条腿（左水平、右水平、右下斜腿）保持完整
        assert_eq!(alpha_at(&buf, w, 40, 90), 255);
        assert_eq!(alpha_at(&buf, w, 140, 90), 255);
        assert_eq!(
            alpha_at(&buf, w, (90.0 + dx * 0.65) as u32, (90.0 + dy * 0.65) as u32),
            255
        );
        // 交点中心水平主干保持完整
        assert_eq!(alpha_at(&buf, w, 90, 90), 255);
    }

    #[test]
    fn hash_grid_middle_segment_erases_between_two_intersections() {
        let (w, h) = (160u32, 160u32);
        let mut buf = vec![0u32; (w * h) as usize];
        // 井字格：两条竖线 x=50, x=110，两条横线 y=50, y=110
        draw_line(&mut buf, w, h, 50.0, 20.0, 50.0, 140.0, 2.5, 0x0000_0000, true);
        draw_line(&mut buf, w, h, 110.0, 20.0, 110.0, 140.0, 2.5, 0x0000_0000, true);
        draw_line(&mut buf, w, h, 20.0, 50.0, 140.0, 50.0, 2.5, 0x0000_0000, true);
        draw_line(&mut buf, w, h, 20.0, 110.0, 140.0, 110.0, 2.5, 0x0000_0000, true);

        // 擦除上横线中间段 (x=50..110, y=50)
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 80.0,
                y: 50.0,
                radius: 4.0,
            }],
            None,
            false,
        );
        assert_eq!(res.erased_edges, 1);
        // 中间段彻底清空
        for x in 56..=104 {
            assert_eq!(alpha_at(&buf, w, x, 50), 0, "中间段 x={x} 应清空");
        }
        // 两侧外伸段与两条竖线完好无损
        assert_eq!(alpha_at(&buf, w, 30, 50), 255);
        assert_eq!(alpha_at(&buf, w, 130, 50), 255);
        assert_eq!(alpha_at(&buf, w, 50, 50), 255);
        assert_eq!(alpha_at(&buf, w, 110, 50), 255);
        assert_eq!(alpha_at(&buf, w, 80, 110), 255);
    }

    #[test]
    fn single_stroke_sweeps_multiple_overhangs() {
        let (w, h) = (180u32, 120u32);
        let mut buf = vec![0u32; (w * h) as usize];
        // 一条水平基线 + 3 条竖直交叉线
        draw_line(&mut buf, w, h, 15.0, 60.0, 165.0, 60.0, 2.5, 0x0000_0000, true);
        for &vx in &[45.0, 90.0, 135.0] {
            draw_line(&mut buf, w, h, vx, 20.0, vx, 100.0, 2.0, 0x0000_0000, true);
        }

        // 一笔横向划过全部 3 根上方出头
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[
                IntersectErasePoint { x: 30.0, y: 35.0, radius: 4.0 },
                IntersectErasePoint { x: 150.0, y: 35.0, radius: 4.0 },
            ],
            None,
            false,
        );
        assert_eq!(res.erased_edges, 3);
        for &vx in &[45u32, 90, 135] {
            assert_eq!(alpha_at(&buf, w, vx, 30), 0, "上方出头 vx={vx} 应清空");
            assert_eq!(alpha_at(&buf, w, vx, 60), 255, "交点 vx={vx} 应保留");
            assert_eq!(alpha_at(&buf, w, vx, 85), 255, "下方线段 vx={vx} 应保留");
        }
    }

    #[test]
    fn circle_bisected_by_diameter_erases_one_semicircle_only() {
        let (w, h) = (140u32, 140u32);
        let mut buf = vec![0u32; (w * h) as usize];
        draw_circle_ring(&mut buf, w, h, 70.0, 70.0, 40.0, 2.5, true);
        draw_line(&mut buf, w, h, 20.0, 70.0, 120.0, 70.0, 2.5, 0x0018_1820, true);

        // 擦除上半圆弧 (70, 30)
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 70.0,
                y: 30.0,
                radius: 4.0,
            }],
            None,
            false,
        );
        assert_eq!(res.erased_edges, 1);
        assert_eq!(alpha_at(&buf, w, 70, 30), 0, "上半圆弧应被擦除");
        assert_eq!(alpha_at(&buf, w, 70, 110), 255, "下半圆弧应完整保留");
        assert_eq!(alpha_at(&buf, w, 70, 70), 255, "直径横线应完整保留");
    }

    #[test]
    fn isolated_line_without_intersection_is_erased_completely() {
        let (w, h) = (100u32, 100u32);
        let mut buf = vec![0u32; (w * h) as usize];
        draw_line(&mut buf, w, h, 15.0, 50.0, 85.0, 50.0, 2.5, 0x0000_0000, true);
        // 另一条不连通的独立线，绝对不能被误伤
        draw_line(&mut buf, w, h, 15.0, 80.0, 85.0, 80.0, 2.5, 0x0000_0000, true);

        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 50.0,
                y: 50.0,
                radius: 4.0,
            }],
            None,
            false,
        );
        assert!(res.modified_pixels > 0);
        for x in 10..90 {
            assert_eq!(alpha_at(&buf, w, x, 50), 0, "孤立线应整条清空");
        }
        assert_eq!(alpha_at(&buf, w, 50, 80), 255, "不连通的另一条线不得受影响");
    }

    #[test]
    fn respects_selection_mask_and_alpha_lock() {
        let (w, h) = (100u32, 100u32);
        let mut buf = vec![0u32; (w * h) as usize];
        draw_line(&mut buf, w, h, 10.0, 50.0, 90.0, 50.0, 2.5, 0x0000_0000, true);

        // 1. alpha_lock 必须完全保护
        let locked = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint { x: 50.0, y: 50.0, radius: 5.0 }],
            None,
            true,
        );
        assert_eq!(locked.modified_pixels, 0);
        assert_eq!(alpha_at(&buf, w, 50, 50), 255);

        // 2. 选区仅包含左半边 (x < 50)
        let mut mask = vec![0u8; (w * h) as usize];
        for y in 0..h {
            for x in 0..50 {
                mask[(y * w + x) as usize] = 255;
            }
        }
        let masked = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint { x: 30.0, y: 50.0, radius: 5.0 }],
            Some(&mask),
            false,
        );
        assert!(masked.modified_pixels > 0);
        assert_eq!(alpha_at(&buf, w, 25, 50), 0, "选区内应被擦除");
        assert_eq!(alpha_at(&buf, w, 70, 50), 255, "选区外必须保留");
    }

    #[test]
    fn solid_filled_background_triggers_safe_stroke_fallback() {
        let (w, h) = (120u32, 120u32);
        let mut buf = vec![0xFFFF_FFFFu32; (w * h) as usize];
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 60.0,
                y: 60.0,
                radius: 6.0,
            }],
            None,
            false,
        );
        assert!(res.fell_back_to_stroke_erase, "纯白满屏背景应触发安全回退");
        assert_eq!(alpha_at(&buf, w, 60, 60), 0, "笔刷中心应被擦除");
        assert_eq!(alpha_at(&buf, w, 10, 10), 255, "远离笔刷的背景绝不能被误清空");
    }

    #[test]
    fn hard_1px_diagonal_45_cross_horizontal_clean() {
        let (w, h) = (41u32, 41u32);
        let mut buf = vec![0u32; (w * h) as usize];
        for x in 4..=36 {
            buf[(20 * w + x) as usize] = 0xFF00_0000;
        }
        for d in 4..=36 {
            buf[(d * w + d) as usize] = 0xFF00_0000;
        }
        // 擦除左上 45° 支线 (10, 10)
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 10.5,
                y: 10.5,
                radius: 2.0,
            }],
            None,
            false,
        );
        assert!(!res.detected_antialias);
        assert_eq!(res.erased_edges, 1);
        for d in 4..=18 {
            assert_eq!(alpha_at(&buf, w, d, d), 0, "左上 45° 支线 ({d},{d}) 应彻底擦除");
        }
        for x in 4..=36 {
            assert_eq!(alpha_at(&buf, w, x, 20), 255, "水平线 x={x} 应完整保留");
        }
        for d in 21..=36 {
            assert_eq!(alpha_at(&buf, w, d, d), 255, "右下 45° 支线 ({d},{d}) 应完整保留");
        }
    }

    #[test]
    fn thick_line_crossed_by_thin_line_preserves_thick_edge_and_erases_short_overhang() {
        let (w, h) = (160u32, 160u32);
        let mut buf = vec![0u32; (w * h) as usize];
        // 12px 粗水平线 (r=6) 于 y=80
        draw_line(&mut buf, w, h, 20.0, 80.0, 140.0, 80.0, 6.0, 0x0010_1010, true);
        // 3px 细竖线 (r=1.5) 于 x=80，上方仅出头 6px（y=68 到粗线上缘 y=74）
        draw_line(&mut buf, w, h, 80.0, 68.0, 80.0, 130.0, 1.5, 0x0010_1010, true);

        // 碰触上方短出头 (80, 69)
        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 80.0,
                y: 69.0,
                radius: 3.0,
            }],
            None,
            false,
        );
        assert_eq!(res.erased_edges, 1, "短出头不应被误剪枝，应成功识别并擦除");
        assert_eq!(alpha_at(&buf, w, 80, 69), 0, "上方短出头应被擦除");
        // 粗线主体 (y=76..=84) 在交点处必须 100% 完整，无任何缺口
        for y in 76..=84 {
            assert_eq!(alpha_at(&buf, w, 80, y), 255, "粗线交点 y={y} 不得被啃缺");
        }
        // 下方细线完整保留
        assert_eq!(alpha_at(&buf, w, 80, 115), 255);
    }

    #[test]
    fn t_junction_erases_stem_leaving_bar_pristine() {
        let (w, h) = (140u32, 140u32);
        let mut ref_bar = vec![0u32; (w * h) as usize];
        draw_line(&mut ref_bar, w, h, 20.0, 70.0, 120.0, 70.0, 3.5, 0x0010_1010, true);

        let mut buf = ref_bar.clone();
        // T 字竖支从横线中心 (70, 70) 向下延伸到 (70, 120)
        draw_line(&mut buf, w, h, 70.0, 70.0, 70.0, 120.0, 3.0, 0x0010_1010, true);

        let res = erase_intersecting_lines_in_place(
            &mut buf,
            w,
            h,
            &[IntersectErasePoint {
                x: 70.0,
                y: 95.0,
                radius: 5.0,
            }],
            None,
            false,
        );
        assert_eq!(res.erased_edges, 1);
        // 竖支彻底清空
        for y in 78..=120 {
            assert_eq!(alpha_at(&buf, w, 70, y), 0, "T 字竖支 y={y} 应清空");
        }
        // 整个横线（含交点处下边缘 AA）与从未画过竖支的参考图高度一致
        let mut total_err = 0u64;
        let mut cnt = 0u64;
        for y in 62..78 {
            for x in 55..85 {
                total_err += (alpha_at(&buf, w, x, y) as i32 - alpha_at(&ref_bar, w, x, y) as i32)
                    .unsigned_abs() as u64;
                cnt += 1;
            }
        }
        let mae = total_err as f32 / cnt as f32;
        assert!(mae < 10.0, "T 字横线还原误差应极低，实际 mae={mae:.2}");
    }
}
