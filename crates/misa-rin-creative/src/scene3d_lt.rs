//! G-Buffer 驱动的 LT 转换引擎（Line & Tone：线稿提取 + 矢量折线拟合 + 半调漫画网点）。
//!
//! 输入为 `Scene3dGBuffer`（包含紧凑 bbox 内的深度 `depth`、世界法线 `normal`、轮廓掩码 `is_outline`
//! 与线性光照亮度 `light_rgb` / `add_rgb`），输出可直接落入 MisaRin2 栅格/矢量图层的：
//! - `line_argb_pixels`：抗锯齿可控粗细线稿像素；
//! - `vector_polylines`：经 Zhang-Suen 细化 + 8 邻域追踪 + Douglas-Peucker 简化后的矢量折线；
//! - `tone_argb_pixels`：支持圆点/线网/交叉网、可调 LPI / 角度 / 阶数 / 不透明度的漫画网点层。

use std::f32::consts::PI;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::scene3d::{Scene3dGBuffer, Scene3dRenderParams};

fn default_edge_threshold() -> f32 {
    0.28
}
fn default_normal_threshold() -> f32 {
    0.35
}
fn default_depth_threshold() -> f32 {
    0.015
}
fn default_line_width() -> f32 {
    1.5
}
fn default_line_argb() -> u32 {
    0xFF1A_1A22
}
fn default_true_lt() -> bool {
    true
}
fn default_tone_levels() -> u8 {
    3
}
fn default_tone_lpi() -> f32 {
    60.0
}
fn default_tone_angle() -> f32 {
    45.0
}
fn default_tone_opacity() -> f32 {
    0.85
}

/// 漫画网点几何形状样式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Scene3dToneDotStyle {
    /// 经典圆点网屏
    #[default]
    Circle,
    /// 平行斜线网屏
    Line,
    /// 交叉网线（Cross-Hatching）
    Cross,
}

/// G-Buffer LT 转换参数
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scene3dLtParams {
    /// 综合边缘强度阈值（`0.05..=0.95`，默认 `0.28`）
    #[serde(default = "default_edge_threshold")]
    pub edge_threshold: f32,
    /// 法线折痕阈值 `1 - dot(n0, n1)`（默认 `0.35`，约 49° 折角）
    #[serde(default = "default_normal_threshold")]
    pub normal_threshold: f32,
    /// 深度跳变阈值（NDC 深度差，默认 `0.015`）
    #[serde(default = "default_depth_threshold")]
    pub depth_threshold: f32,
    /// 栅格线稿线宽（像素，默认 `1.5`）
    #[serde(default = "default_line_width")]
    pub line_width: f32,
    /// 线稿颜色 ARGB8888（默认 `0xFF1A1A22`）
    #[serde(default = "default_line_argb")]
    pub line_argb: u32,
    /// 是否执行骨架细化并提取 `vector_polylines`
    #[serde(default = "default_true_lt")]
    pub extract_vector_lines: bool,
    /// 是否生成半调漫画网点层 `tone_argb_pixels`
    #[serde(default = "default_true_lt")]
    pub extract_tone: bool,
    /// 网点明暗量化阶数（`2..=6`，默认 `3`）
    #[serde(default = "default_tone_levels")]
    pub tone_levels: u8,
    /// 网点线数 LPI（`15.0..=180.0`，默认 `60.0`）
    #[serde(default = "default_tone_lpi")]
    pub tone_lpi: f32,
    /// 网点旋转角度（度，默认 `45.0`）
    #[serde(default = "default_tone_angle")]
    pub tone_angle_deg: f32,
    /// 网点点型（圆点 / 线网 / 交叉网）
    #[serde(default)]
    pub tone_dot_style: Scene3dToneDotStyle,
    /// 网点层不透明度（`0.0..=1.0`，默认 `0.85`）
    #[serde(default = "default_tone_opacity")]
    pub tone_opacity: f32,
}

impl Default for Scene3dLtParams {
    fn default() -> Self {
        Self {
            edge_threshold: default_edge_threshold(),
            normal_threshold: default_normal_threshold(),
            depth_threshold: default_depth_threshold(),
            line_width: default_line_width(),
            line_argb: default_line_argb(),
            extract_vector_lines: true,
            extract_tone: true,
            tone_levels: default_tone_levels(),
            tone_lpi: default_tone_lpi(),
            tone_angle_deg: default_tone_angle(),
            tone_dot_style: Scene3dToneDotStyle::Circle,
            tone_opacity: default_tone_opacity(),
        }
    }
}

/// LT 转换输出结果（全画布尺寸的线稿层、矢量折线组与漫画网点层）
#[derive(Debug, Clone)]
pub struct Scene3dLtOutput {
    pub width: u32,
    pub height: u32,
    /// 全画布透明底线稿 ARGB8888 像素（长度 = `width * height`）
    pub line_argb_pixels: Vec<u32>,
    /// 经骨架细化与 Douglas-Peucker 简化后的矢量折线（画布像素坐标 `[x, y]`）
    pub vector_polylines: Vec<Vec<[f32; 2]>>,
    /// 全画布透明底漫画网点 ARGB8888 像素（长度 = `width * height`）
    pub tone_argb_pixels: Vec<u32>,
}

/// 基于 `Scene3dGBuffer` 执行 LT 转换：提取抗锯齿线稿、矢量折线与旋转半调漫画网点。
pub fn extract_scene3d_lt_layers(
    gbuffer: &Scene3dGBuffer,
    _params: &Scene3dRenderParams,
    lt_params: &Scene3dLtParams,
) -> Scene3dLtOutput {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let total = (cw as usize).saturating_mul(ch as usize);
    let mut line_argb_pixels = vec![0u32; total];
    let mut tone_argb_pixels = vec![0u32; total];

    let (bx, by, bw, bh) = gbuffer.bbox;
    if cw == 0
        || ch == 0
        || bw == 0
        || bh == 0
        || gbuffer.pixels.len() < (bw as usize) * (bh as usize)
    {
        return Scene3dLtOutput {
            width: cw,
            height: ch,
            line_argb_pixels,
            vector_polylines: Vec::new(),
            tone_argb_pixels,
        };
    }

    // 在 bbox 外扩 1px 的局部工作区域计算边缘强度，避免全画布 4K 扫描
    let rx0 = bx.saturating_sub(1);
    let ry0 = by.saturating_sub(1);
    let rx1 = (bx + bw + 1).min(cw);
    let ry1 = (by + bh + 1).min(ch);
    let rw = (rx1 - rx0) as usize;
    let rh = (ry1 - ry0) as usize;

    let edge_thr = lt_params.edge_threshold.clamp(0.05, 0.95);
    let normal_thr = lt_params.normal_threshold.clamp(0.05, 1.95);
    let depth_thr = lt_params.depth_threshold.clamp(0.0005, 0.5);
    let line_rgb = lt_params.line_argb & 0x00FF_FFFF;
    let line_alpha_scale = (((lt_params.line_argb >> 24) & 0xFF) as f32 / 255.0).clamp(0.0, 1.0);

    // 1. 三源融合边缘强度图（深度跳变 + 法线夹角 + 外轮廓/is_outline）
    let mut edge_strength = vec![0.0f32; rw * rh];
    for ly in 0..rh {
        let py = ry0 + ly as u32;
        let row = ly * rw;
        for lx in 0..rw {
            let px = rx0 + lx as u32;
            let cur = gbuffer.get(px, py);
            let cur_hit = cur.is_some_and(|p| p.hit != 0);
            if !cur_hit {
                continue;
            }
            let p = cur.unwrap();
            if p.is_outline != 0 {
                edge_strength[row + lx] = 1.0;
                continue;
            }

            let n0 = Vec3::from_array(p.normal);
            let n0_valid = n0.length_squared() > 0.25;
            let d0 = p.depth;

            let mut silhouette_edge = 0.0f32;
            let mut max_depth_jump = 0.0f32;
            let mut max_normal_diff = 0.0f32;

            // 检查 4 邻域外轮廓、深度跳变与法线折痕
            let dirs: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
            let mut d_neighbors = [d0; 4];
            let mut surf_neighbors = [false; 4];
            for (k, (ox, oy)) in dirs.iter().enumerate() {
                let nx = px as i32 + ox;
                let ny = py as i32 + oy;
                if nx < 0 || ny < 0 || nx >= cw as i32 || ny >= ch as i32 {
                    silhouette_edge = 1.0;
                    continue;
                }
                match gbuffer.get(nx as u32, ny as u32) {
                    None => silhouette_edge = 1.0,
                    Some(np) if np.hit == 0 => silhouette_edge = 1.0,
                    Some(np) if np.is_outline != 0 => {
                        silhouette_edge = silhouette_edge.max(0.85);
                    }
                    Some(np) => {
                        surf_neighbors[k] = true;
                        d_neighbors[k] = np.depth;
                        let dd = (d0 - np.depth).abs();
                        max_depth_jump = max_depth_jump.max(dd);
                        if n0_valid {
                            let n1 = Vec3::from_array(np.normal);
                            if n1.length_squared() > 0.25 {
                                let ndiff = (1.0 - n0.dot(n1).clamp(-1.0, 1.0)).max(0.0);
                                max_normal_diff = max_normal_diff.max(ndiff);
                            }
                        }
                    }
                }
            }

            // 二阶深度拉普拉斯（对平滑斜平面为 0，仅在真正深度折痕/自遮挡边界显著响应）
            let mut depth_lap = 0.0f32;
            if surf_neighbors[0] && surf_neighbors[1] {
                depth_lap = depth_lap.max(((d_neighbors[0] + d_neighbors[1]) * 0.5 - d0).abs());
            }
            if surf_neighbors[2] && surf_neighbors[3] {
                depth_lap = depth_lap.max(((d_neighbors[2] + d_neighbors[3]) * 0.5 - d0).abs());
            }

            // 深度项取二阶拉普拉斯与大跨度一阶跳变中的主导项
            let depth_score = (depth_lap / depth_thr)
                .max((max_depth_jump / (depth_thr * 2.4)).min(1.0))
                .clamp(0.0, 1.0);
            let normal_score = (max_normal_diff / normal_thr).clamp(0.0, 1.0);
            edge_strength[row + lx] = silhouette_edge.max(depth_score).max(normal_score);
        }
    }

    // 2. 栅格线稿输出（支持可控 line_width 抗锯齿膨胀）
    let radius_f = ((lt_params.line_width.clamp(0.5, 8.0) - 1.0) * 0.5).max(0.0);
    let radius_i = radius_f.ceil() as i32;
    let cw_usize = cw as usize;
    for ly in 0..rh {
        let py = ry0 + ly as u32;
        let out_row = (py as usize) * cw_usize;
        for lx in 0..rw {
            let mut strength = edge_strength[ly * rw + lx];
            if radius_i > 0 {
                for oy in -radius_i..=radius_i {
                    let ny = ly as i32 + oy;
                    if ny < 0 || ny >= rh as i32 {
                        continue;
                    }
                    for ox in -radius_i..=radius_i {
                        let nx = lx as i32 + ox;
                        if nx < 0 || nx >= rw as i32 {
                            continue;
                        }
                        let dist = ((ox * ox + oy * oy) as f32).sqrt();
                        if dist <= radius_f + 0.75 {
                            let s = edge_strength[ny as usize * rw + nx as usize];
                            if s > edge_thr * 0.6 {
                                let falloff =
                                    (1.0 - ((dist - radius_f).max(0.0) / 0.75)).clamp(0.0, 1.0);
                                strength = strength.max(s * falloff);
                            }
                        }
                    }
                }
            }

            if strength >= edge_thr {
                let norm_a = ((strength - edge_thr * 0.65) / (1.0 - edge_thr * 0.65).max(1e-3))
                    .clamp(0.0, 1.0);
                let a = (norm_a * line_alpha_scale * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
                if a > 0 {
                    line_argb_pixels[out_row + (rx0 + lx as u32) as usize] = (a << 24) | line_rgb;
                }
            }
        }
    }

    // 3. Zhang-Suen 骨架细化 + 8 邻域连通路径追踪 + Douglas-Peucker 矢量折线简化
    let vector_polylines = if lt_params.extract_vector_lines {
        let mut binary = vec![0u8; rw * rh];
        for i in 0..(rw * rh) {
            if edge_strength[i] >= edge_thr {
                binary[i] = 1;
            }
        }
        zhang_suen_thin(&mut binary, rw, rh);
        trace_and_simplify_polylines(&binary, rw, rh, rx0 as f32, ry0 as f32, 0.85)
    } else {
        Vec::new()
    };

    // 4. 基于光照亮度 `light_rgb` 与标准旋转半调网屏生成漫画网点像素层
    if lt_params.extract_tone && lt_params.tone_opacity > 1e-4 {
        let levels = lt_params.tone_levels.clamp(2, 6) as f32;
        let cell = (300.0 / lt_params.tone_lpi.clamp(15.0, 180.0)).clamp(3.0, 16.0);
        let inv_cell = 1.0 / cell;
        let angle_rad = lt_params.tone_angle_deg.to_radians();
        let (sin_a, cos_a) = angle_rad.sin_cos();
        let tone_op = lt_params.tone_opacity.clamp(0.0, 1.0);
        let bw_usize = bw as usize;

        for ly in 0..bh {
            let py = by + ly;
            let py_f = py as f32 + 0.5;
            let gb_row = (ly as usize) * bw_usize;
            let out_row = (py as usize) * cw_usize;
            for lx in 0..bw {
                let g = &gbuffer.pixels[gb_row + lx as usize];
                if g.hit == 0 || g.is_outline != 0 {
                    continue;
                }
                let luma = (0.2126 * (g.light_rgb[0] + g.add_rgb[0])
                    + 0.7152 * (g.light_rgb[1] + g.add_rgb[1])
                    + 0.0722 * (g.light_rgb[2] + g.add_rgb[2]))
                    .clamp(0.0, 1.0);
                // 高光区域留白，阴影区将 [tone_start, 1.0] 均匀量化到 1..=levels 阶非零漫画网点密度
                const TONE_START: f32 = 0.12;
                let raw_dark = (1.0 - luma).clamp(0.0, 1.0);
                if raw_dark <= TONE_START {
                    continue;
                }
                let norm_dark = ((raw_dark - TONE_START) / (1.0 - TONE_START)).clamp(0.0, 1.0);
                let band = (norm_dark * levels).ceil().clamp(1.0, levels);
                let q = (band / (levels + 0.35)).clamp(0.12, 0.90);

                let px = bx + lx;
                let px_f = px as f32 + 0.5;
                let rx = (px_f * cos_a - py_f * sin_a) * inv_cell;
                let ry = (px_f * sin_a + py_f * cos_a) * inv_cell;
                let u = rx.rem_euclid(1.0) - 0.5;
                let v = ry.rem_euclid(1.0) - 0.5;
                let aa = (inv_cell * 0.65).clamp(0.04, 0.18);

                let coverage = match lt_params.tone_dot_style {
                    Scene3dToneDotStyle::Circle => {
                        let target_r = ((q / PI).sqrt() * 0.92).clamp(0.08, 0.68);
                        let dist = u.hypot(v);
                        ((target_r + aa - dist) / (2.0 * aa)).clamp(0.0, 1.0)
                    }
                    Scene3dToneDotStyle::Line => {
                        let half_w = (q * 0.48).clamp(0.04, 0.48);
                        let dist = v.abs();
                        ((half_w + aa - dist) / (2.0 * aa)).clamp(0.0, 1.0)
                    }
                    Scene3dToneDotStyle::Cross => {
                        let half_w = (q * 0.34).clamp(0.03, 0.42);
                        let dist = u.abs().min(v.abs());
                        ((half_w + aa - dist) / (2.0 * aa)).clamp(0.0, 1.0)
                    }
                };

                let a = (coverage * tone_op * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
                if a > 0 {
                    tone_argb_pixels[out_row + px as usize] = (a << 24) | 0x0014_141A;
                }
            }
        }
    }

    Scene3dLtOutput {
        width: cw,
        height: ch,
        line_argb_pixels,
        vector_polylines,
        tone_argb_pixels,
    }
}

/// 标准 Zhang-Suen 二值骨架细化（限制最大迭代 16 轮防止极端粗区域耗时过久）
fn zhang_suen_thin(img: &mut [u8], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let mut to_remove = Vec::with_capacity(256);
    for _iter in 0..16 {
        let mut changed = false;
        for step in 0..2 {
            to_remove.clear();
            for y in 1..(h - 1) {
                let r_up = (y - 1) * w;
                let r_mid = y * w;
                let r_dn = (y + 1) * w;
                for x in 1..(w - 1) {
                    if img[r_mid + x] == 0 {
                        continue;
                    }
                    let p2 = img[r_up + x];
                    let p3 = img[r_up + x + 1];
                    let p4 = img[r_mid + x + 1];
                    let p5 = img[r_dn + x + 1];
                    let p6 = img[r_dn + x];
                    let p7 = img[r_dn + x - 1];
                    let p8 = img[r_mid + x - 1];
                    let p9 = img[r_up + x - 1];

                    let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let a = (p2 == 0 && p3 == 1) as u8
                        + (p3 == 0 && p4 == 1) as u8
                        + (p4 == 0 && p5 == 1) as u8
                        + (p5 == 0 && p6 == 1) as u8
                        + (p6 == 0 && p7 == 1) as u8
                        + (p7 == 0 && p8 == 1) as u8
                        + (p8 == 0 && p9 == 1) as u8
                        + (p9 == 0 && p2 == 1) as u8;
                    if a != 1 {
                        continue;
                    }
                    let cond = if step == 0 {
                        (p2 & p4 & p6) == 0 && (p4 & p6 & p8) == 0
                    } else {
                        (p2 & p4 & p8) == 0 && (p2 & p6 & p8) == 0
                    };
                    if cond {
                        to_remove.push(r_mid + x);
                    }
                }
            }
            if !to_remove.is_empty() {
                changed = true;
                for &idx in &to_remove {
                    img[idx] = 0;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// 8 邻域连通骨架追踪 + Douglas-Peucker 折线简化
fn trace_and_simplify_polylines(
    skel: &[u8],
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    epsilon: f32,
) -> Vec<Vec<[f32; 2]>> {
    const N8: [(i32, i32); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];

    let mut visited = vec![0u8; w * h];
    let mut polylines = Vec::new();

    let count_neighbors = |x: usize, y: usize| -> u8 {
        let mut c = 0u8;
        for (dx, dy) in N8 {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                if skel[ny as usize * w + nx as usize] != 0 {
                    c += 1;
                }
            }
        }
        c
    };

    // 两轮扫描：第 0 轮优先从端点（度数 == 1）起笔，第 1 轮回收剩余闭合环路
    for pass in 0..2 {
        for y in 0..h {
            for x in 0..w {
                let start_idx = y * w + x;
                if skel[start_idx] == 0 || visited[start_idx] != 0 {
                    continue;
                }
                if pass == 0 && count_neighbors(x, y) != 1 {
                    continue;
                }

                let mut raw_pts: Vec<[f32; 2]> = Vec::with_capacity(32);
                let mut cx = x;
                let mut cy = y;
                let mut prev_dir: Option<(i32, i32)> = None;

                loop {
                    let cidx = cy * w + cx;
                    visited[cidx] = 1;
                    raw_pts.push([ox + cx as f32 + 0.5, oy + cy as f32 + 0.5]);

                    // 优先选择与当前方向夹角最小的未访问邻域像素（保持折线顺滑不拐弯）
                    let mut best: Option<(usize, usize, i32, (i32, i32))> = None;
                    for (dx, dy) in N8 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        let nux = nx as usize;
                        let nuy = ny as usize;
                        let nidx = nuy * w + nux;
                        if skel[nidx] == 0 || visited[nidx] != 0 {
                            continue;
                        }
                        let score = match prev_dir {
                            Some((pdx, pdy)) => pdx * dx + pdy * dy,
                            None => {
                                // 首步优先 4 邻域直连
                                if dx == 0 || dy == 0 { 2 } else { 1 }
                            }
                        };
                        if best.map_or(true, |b| score > b.2) {
                            best = Some((nux, nuy, score, (dx, dy)));
                        }
                    }

                    if let Some((nx, ny, _, dir)) = best {
                        cx = nx;
                        cy = ny;
                        prev_dir = Some(dir);
                    } else {
                        break;
                    }
                }

                if raw_pts.len() >= 3 {
                    // 闭合环检测：若尾点与首点相邻则闭合
                    let first = raw_pts[0];
                    let last = *raw_pts.last().unwrap();
                    if pass == 1
                        && (first[0] - last[0]).abs() <= 1.5
                        && (first[1] - last[1]).abs() <= 1.5
                    {
                        raw_pts.push(first);
                    }
                    let simplified = douglas_peucker(&raw_pts, epsilon);
                    if simplified.len() >= 2 && polyline_length(&simplified) >= 2.5 {
                        polylines.push(simplified);
                    }
                }
            }
        }
    }

    polylines
}

fn polyline_length(pts: &[[f32; 2]]) -> f32 {
    let mut sum = 0.0f32;
    for w in pts.windows(2) {
        sum += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    }
    sum
}

fn point_to_segment_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-8 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / len2).clamp(0.0, 1.0);
    let px = a[0] + vx * t;
    let py = a[1] + vy * t;
    (p[0] - px).hypot(p[1] - py)
}

fn douglas_peucker(pts: &[[f32; 2]], epsilon: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;

    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let a = pts[start];
        let b = pts[end];
        let mut max_d = -1.0f32;
        let mut split = start;
        for (i, &p) in pts.iter().enumerate().take(end).skip(start + 1) {
            let d = point_to_segment_dist(p, a, b);
            if d > max_d {
                max_d = d;
                split = i;
            }
        }
        if max_d > epsilon {
            keep[split] = true;
            stack.push((start, split));
            stack.push((split, end));
        }
    }

    pts.iter()
        .enumerate()
        .filter_map(|(i, &p)| if keep[i] { Some(p) } else { None })
        .collect()
}
