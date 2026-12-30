use super::{IntersectErasePlan, IntersectErasePoint, IntersectEraseResult, ROI_PADDING};

#[inline]
pub(super) fn point_hits_stroke(px: f32, py: f32, stroke: &[IntersectErasePoint]) -> bool {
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
pub(super) fn plan_fallback_erase_stroke(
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
pub(super) fn plan_erase_entire_cc(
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
pub(super) fn detect_antialias_profile(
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
pub(super) fn build_solid_mask(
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
                let is_h_ridge =
                    a >= l && a >= r && (a > l || a > r) && l < core_thresh && r < core_thresh;
                let is_v_ridge =
                    a >= u && a >= d && (a > u || a > d) && u < core_thresh && d < core_thresh;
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
pub(super) fn compute_exact_edt(solid: &[u8], rw: usize, rh: usize) -> Vec<f32> {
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
