use crate::stroke_dynamics::{CanvasBounds, Point2};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

// ============================================================================
// 2. 曲线钢笔 (CurvePenPath)
// ============================================================================

/// 曲线钢笔插值模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CurveInterpolationMode {
    /// 二次贝塞尔（逐段控制点，与原 Flutter 曲线钢笔拖拽交互 1:1 一致）。
    QuadraticBezier,
    /// 平滑 Catmull-Rom 样条插值。
    #[default]
    CatmullRom,
    /// 三次贝塞尔（显式入/出控制柄）。
    CubicBezier,
}

/// 曲线钢笔控制点。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurveControlPoint {
    pub position: Point2,
    /// 可选入控制柄（相对或绝对坐标：此处为绝对画布坐标）。
    pub handle_in: Option<Point2>,
    /// 可选出控制柄（绝对画布坐标）。
    pub handle_out: Option<Point2>,
    /// 可选节点压感权重 `[0.0, 1.0]`。
    pub pressure: f64,
}

impl CurveControlPoint {
    pub fn new(position: Point2) -> Self {
        Self {
            position,
            handle_in: None,
            handle_out: None,
            pressure: 1.0,
        }
    }

    pub fn with_pressure(position: Point2, pressure: f64) -> Self {
        Self {
            position,
            handle_in: None,
            handle_out: None,
            pressure: pressure.clamp(0.0, 1.0),
        }
    }
}

/// 曲线采样输出点（携带累计弧长、归一化进度与平滑压感）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurveSampledPoint {
    pub position: Point2,
    pub distance: f64,
    pub progress: f64,
    pub pressure: f64,
}

/// 交互式曲线钢笔路径管理器。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CurvePenPath {
    points: Vec<CurveControlPoint>,
    pub mode: CurveInterpolationMode,
    pub closed: bool,
    /// 基准采样间距（像素）。
    pub base_spacing: f64,
    /// Catmull-Rom 张力系数（默认 0.5 为向心/标准 Catmull-Rom）。
    pub tension: f64,
}

impl CurvePenPath {
    pub fn new(mode: CurveInterpolationMode) -> Self {
        Self {
            points: Vec::new(),
            mode,
            closed: false,
            base_spacing: 2.5,
            tension: 0.5,
        }
    }

    pub fn points(&self) -> &[CurveControlPoint] {
        &self.points
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn add_point(&mut self, point: CurveControlPoint) -> usize {
        self.points.push(point);
        self.points.len() - 1
    }

    pub fn push_position(&mut self, position: Point2) -> usize {
        self.add_point(CurveControlPoint::new(position))
    }

    pub fn move_point(&mut self, index: usize, position: Point2) -> bool {
        let Some(pt) = self.points.get_mut(index) else {
            return false;
        };
        let delta = position.sub(pt.position);
        pt.position = position;
        if let Some(h) = &mut pt.handle_in {
            *h = h.add(delta);
        }
        if let Some(h) = &mut pt.handle_out {
            *h = h.add(delta);
        }
        true
    }

    pub fn set_handles(
        &mut self,
        index: usize,
        handle_in: Option<Point2>,
        handle_out: Option<Point2>,
    ) -> bool {
        let Some(pt) = self.points.get_mut(index) else {
            return false;
        };
        pt.handle_in = handle_in;
        pt.handle_out = handle_out;
        true
    }

    pub fn remove_point(&mut self, index: usize) -> Option<CurveControlPoint> {
        if index < self.points.len() {
            Some(self.points.remove(index))
        } else {
            None
        }
    }

    pub fn hit_test_control_point(&self, pos: Point2, hit_radius: f64) -> Option<usize> {
        let r2 = hit_radius * hit_radius;
        self.points
            .iter()
            .enumerate()
            .find(|(_, p)| p.position.distance_squared(pos) <= r2)
            .map(|(i, _)| i)
    }

    /// 根据起止点与拖拽偏移计算二次贝塞尔控制点（1:1 对应 `_computeCurveControlPoint`）。
    pub fn compute_quadratic_control_point(
        start: Point2,
        end: Point2,
        drag_delta: Point2,
    ) -> Point2 {
        if drag_delta.length_squared() < 1e-6 {
            Point2::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5)
        } else {
            end.sub(drag_delta)
        }
    }

    /// 1:1 对应 `_curveSampleSpacing`：两端加密、中段稀疏，配合压感模拟器生成自然笔锋。
    pub fn variable_spacing(base_spacing: f64, progress: f64) -> f64 {
        let base = base_spacing.max(0.25);
        let normalized = progress.clamp(0.0, 1.0);
        let sine = (normalized * PI).sin().abs();
        let eased = sine.powf(0.72).clamp(0.0, 1.0);
        let scale = 0.52 + (2.35 - 0.52) * eased;
        (base * scale).clamp(base * 0.48, base * 2.6)
    }

    /// 计算曲线在弧长 `distance`（总长 `total_len`）处的虚拟压感包络：
    /// 起点（`0.0`）与终点（`total_len`）精确收尖至 `0.0`，中段顺滑过渡至 `1.0`。
    pub fn virtual_pressure_at(distance: f64, total_len: f64) -> f64 {
        if !total_len.is_finite() || total_len <= 1e-6 {
            return 0.0;
        }
        let d = distance.clamp(0.0, total_len);
        let taper_span = (total_len * 0.45).min(200.0).max(1e-6);
        let entry_t = (d / taper_span).clamp(0.0, 1.0);
        let exit_t = ((total_len - d) / taper_span).clamp(0.0, 1.0);
        let t = entry_t.min(exit_t);
        (t * (PI * 0.5)).sin().clamp(0.0, 1.0)
    }

    /// 采样单段二次贝塞尔曲线（与原 Flutter `_sampleQuadraticCurvePoints` 一致）。
    pub fn sample_quadratic_segment(
        start: Point2,
        control: Point2,
        end: Point2,
        base_spacing: f64,
        canvas_bounds: Option<CanvasBounds>,
    ) -> Vec<CurveSampledPoint> {
        let clamp = |p: Point2| match canvas_bounds {
            Some(b) => b.clamp(p),
            None => p,
        };
        // 先高密度构建弧长查找表
        const LUT_STEPS: usize = 128;
        let mut lut_pts = Vec::with_capacity(LUT_STEPS + 1);
        let mut lut_dist = Vec::with_capacity(LUT_STEPS + 1);
        let mut accum = 0.0;
        let mut prev = eval_quadratic(start, control, end, 0.0);
        lut_pts.push(prev);
        lut_dist.push(0.0);
        for i in 1..=LUT_STEPS {
            let t = i as f64 / LUT_STEPS as f64;
            let cur = eval_quadratic(start, control, end, t);
            accum += cur.distance(prev);
            lut_pts.push(cur);
            lut_dist.push(accum);
            prev = cur;
        }
        let total_len = accum;
        let mut out = vec![CurveSampledPoint {
            position: clamp(start),
            distance: 0.0,
            progress: 0.0,
            pressure: 0.0,
        }];
        if total_len <= 1e-6 {
            return out;
        }

        let spacing = base_spacing.max(0.25);
        let mut dist = Self::variable_spacing(spacing, 0.0);
        while dist < total_len {
            let pos = clamp(sample_lut(&lut_pts, &lut_dist, dist));
            let progress = (dist / total_len).clamp(0.0, 1.0);
            let pressure = Self::virtual_pressure_at(dist, total_len);
            out.push(CurveSampledPoint {
                position: pos,
                distance: dist,
                progress,
                pressure,
            });
            dist += Self::variable_spacing(spacing, progress);
        }

        let clamped_end = clamp(end);
        if out
            .last()
            .map(|p| p.position.distance(clamped_end) > 0.01)
            .unwrap_or(true)
        {
            out.push(CurveSampledPoint {
                position: clamped_end,
                distance: total_len,
                progress: 1.0,
                pressure: 0.0,
            });
        } else if out.len() >= 2
            && let Some(last) = out.last_mut()
        {
            last.position = clamped_end;
            last.distance = total_len;
            last.progress = 1.0;
            last.pressure = 0.0;
        }
        out
    }

    /// 将整个曲线路径按当前模式采样为带弧长与压感的点列。
    pub fn sample_path(&self, canvas_bounds: Option<CanvasBounds>) -> Vec<CurveSampledPoint> {
        let n = self.points.len();
        if n == 0 {
            return Vec::new();
        }
        let clamp = |p: Point2| match canvas_bounds {
            Some(b) => b.clamp(p),
            None => p,
        };
        if n == 1 {
            return vec![CurveSampledPoint {
                position: clamp(self.points[0].position),
                distance: 0.0,
                progress: 0.0,
                pressure: self.points[0].pressure,
            }];
        }

        // 先构造稠密折线 + 对应压感
        let mut dense_pts: Vec<(Point2, f64)> = Vec::new();
        let seg_count = if self.closed { n } else { n - 1 };
        const SUB_STEPS: usize = 32;

        for seg in 0..seg_count {
            let i0 = seg;
            let i1 = (seg + 1) % n;
            let p1 = self.points[i0];
            let p2 = self.points[i1];

            let start_k = if seg == 0 { 0 } else { 1 };
            match self.mode {
                CurveInterpolationMode::CatmullRom => {
                    let p0_pos = if i0 == 0 {
                        if self.closed {
                            self.points[n - 1].position
                        } else {
                            p1.position.scale(2.0).sub(p2.position)
                        }
                    } else {
                        self.points[i0 - 1].position
                    };
                    let p3_pos = if i1 + 1 >= n {
                        if self.closed {
                            self.points[(i1 + 1) % n].position
                        } else {
                            p2.position.scale(2.0).sub(p1.position)
                        }
                    } else {
                        self.points[i1 + 1].position
                    };
                    for k in start_k..=SUB_STEPS {
                        let t = k as f64 / SUB_STEPS as f64;
                        let pos = eval_catmull_rom(
                            p0_pos,
                            p1.position,
                            p2.position,
                            p3_pos,
                            t,
                            self.tension,
                        );
                        let pressure = p1.pressure + (p2.pressure - p1.pressure) * t;
                        dense_pts.push((pos, pressure));
                    }
                }
                CurveInterpolationMode::QuadraticBezier => {
                    let ctrl = p1.handle_out.or(p2.handle_in).unwrap_or_else(|| {
                        Point2::new(
                            (p1.position.x + p2.position.x) * 0.5,
                            (p1.position.y + p2.position.y) * 0.5,
                        )
                    });
                    for k in start_k..=SUB_STEPS {
                        let t = k as f64 / SUB_STEPS as f64;
                        let pos = eval_quadratic(p1.position, ctrl, p2.position, t);
                        let pressure = p1.pressure + (p2.pressure - p1.pressure) * t;
                        dense_pts.push((pos, pressure));
                    }
                }
                CurveInterpolationMode::CubicBezier => {
                    let c1 = p1
                        .handle_out
                        .unwrap_or_else(|| p1.position.lerp(p2.position, 1.0 / 3.0));
                    let c2 = p2
                        .handle_in
                        .unwrap_or_else(|| p1.position.lerp(p2.position, 2.0 / 3.0));
                    for k in start_k..=SUB_STEPS {
                        let t = k as f64 / SUB_STEPS as f64;
                        let pos = eval_cubic(p1.position, c1, c2, p2.position, t);
                        let pressure = p1.pressure + (p2.pressure - p1.pressure) * t;
                        dense_pts.push((pos, pressure));
                    }
                }
            }
        }

        if dense_pts.is_empty() {
            return Vec::new();
        }

        // 基于弧长重采样
        let mut cum_dist = Vec::with_capacity(dense_pts.len());
        let mut pts_only = Vec::with_capacity(dense_pts.len());
        let mut pressures = Vec::with_capacity(dense_pts.len());
        let mut total_len = 0.0;
        for (idx, &(pt, pr)) in dense_pts.iter().enumerate() {
            if idx > 0 {
                total_len += pt.distance(dense_pts[idx - 1].0);
            }
            cum_dist.push(total_len);
            pts_only.push(pt);
            pressures.push(pr);
        }

        let spacing = self.base_spacing.max(0.25);
        let mut out = vec![CurveSampledPoint {
            position: clamp(pts_only[0]),
            distance: 0.0,
            progress: 0.0,
            pressure: pressures[0],
        }];
        if total_len <= 1e-6 {
            return out;
        }

        let mut dist = spacing;
        while dist < total_len {
            let (pos, pr) = sample_lut_with_pressure(&pts_only, &pressures, &cum_dist, dist);
            let progress = (dist / total_len).clamp(0.0, 1.0);
            out.push(CurveSampledPoint {
                position: clamp(pos),
                distance: dist,
                progress,
                pressure: pr,
            });
            dist += Self::variable_spacing(spacing, progress);
        }

        let end_pt = clamp(*pts_only.last().unwrap());
        let end_pr = *pressures.last().unwrap();
        if out
            .last()
            .map(|p| p.position.distance(end_pt) > 0.01)
            .unwrap_or(true)
        {
            out.push(CurveSampledPoint {
                position: end_pt,
                distance: total_len,
                progress: 1.0,
                pressure: end_pr,
            });
        }
        out
    }
}

fn eval_quadratic(p0: Point2, p1: Point2, p2: Point2, t: f64) -> Point2 {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    Point2::new(
        uu * p0.x + 2.0 * u * t * p1.x + tt * p2.x,
        uu * p0.y + 2.0 * u * t * p1.y + tt * p2.y,
    )
}

fn eval_cubic(p0: Point2, p1: Point2, p2: Point2, p3: Point2, t: f64) -> Point2 {
    let u = 1.0 - t;
    let uu = u * u;
    let uuu = uu * u;
    let tt = t * t;
    let ttt = tt * t;
    Point2::new(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

fn eval_catmull_rom(
    p0: Point2,
    p1: Point2,
    p2: Point2,
    p3: Point2,
    t: f64,
    tension: f64,
) -> Point2 {
    let t2 = t * t;
    let t3 = t2 * t;
    let s = tension.clamp(0.0, 1.0);
    let m1x = s * (p2.x - p0.x);
    let m1y = s * (p2.y - p0.y);
    let m2x = s * (p3.x - p1.x);
    let m2y = s * (p3.y - p1.y);

    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;

    Point2::new(
        h00 * p1.x + h10 * m1x + h01 * p2.x + h11 * m2x,
        h00 * p1.y + h10 * m1y + h01 * p2.y + h11 * m2y,
    )
}

fn sample_lut(pts: &[Point2], dists: &[f64], target: f64) -> Point2 {
    let idx = dists.partition_point(|&d| d < target);
    if idx == 0 {
        return pts[0];
    }
    if idx >= pts.len() {
        return *pts.last().unwrap();
    }
    let d0 = dists[idx - 1];
    let d1 = dists[idx];
    let span = d1 - d0;
    let alpha = if span > 1e-9 {
        ((target - d0) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    pts[idx - 1].lerp(pts[idx], alpha)
}

fn sample_lut_with_pressure(
    pts: &[Point2],
    pressures: &[f64],
    dists: &[f64],
    target: f64,
) -> (Point2, f64) {
    let idx = dists.partition_point(|&d| d < target);
    if idx == 0 {
        return (pts[0], pressures[0]);
    }
    if idx >= pts.len() {
        return (*pts.last().unwrap(), *pressures.last().unwrap());
    }
    let d0 = dists[idx - 1];
    let d1 = dists[idx];
    let span = d1 - d0;
    let alpha = if span > 1e-9 {
        ((target - d0) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (
        pts[idx - 1].lerp(pts[idx], alpha),
        pressures[idx - 1] + (pressures[idx] - pressures[idx - 1]) * alpha,
    )
}
