use super::skeleton::radius_at;
use super::{CapsuleSeg, GraphEdge, JunctionCluster, OWNER_EDGE};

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
pub(super) struct JunctionEnvelopes {
    pub(super) kept: Vec<CapsuleSeg>,
    pub(super) erased: Vec<CapsuleSeg>,
    pub(super) reach: f32,
}

impl JunctionEnvelopes {
    // 归属交点或保留边的像素只在擦除分支实际覆盖处修边。
    // 交点另一侧的原线（包括抗锯齿边缘）不能按拟合线条重绘。
    pub(super) fn target_alpha(&self, px: f32, py: f32, alpha: u8, peak: u8, erased: bool) -> u8 {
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
pub(super) fn build_active_junction_envelopes(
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

pub(super) struct JunctionRaster<'a> {
    pub(super) alpha: &'a [u8],
    pub(super) owner_kind: &'a [u8],
    pub(super) owner_id: &'a [u32],
    pub(super) edt: &'a [f32],
    pub(super) peak_alpha: u8,
    pub(super) aa_half: f32,
    pub(super) rw: usize,
    pub(super) rh: usize,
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
