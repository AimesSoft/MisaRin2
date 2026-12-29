//! 透视辅助线与吸附、曲线钢笔、形状生成器与自由变换 10 手柄控制器。
//!
//! 1:1 移植自原 Flutter 项目：
//! - `lib/canvas/perspective_guide.dart`
//! - `lib/app/widgets/painting_board_perspective.dart`
//! - `lib/app/widgets/painting_board_interactions_layer_curve.dart`
//! - `lib/app/widgets/painting_board_shapes.dart`
//! - `lib/app/widgets/painting_board_layer_transform.dart`
//! - `lib/app/widgets/painting_board_layer_transform_models.dart`

use crate::stroke_dynamics::{CanvasBounds, Point2};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

// ============================================================================
// 1. 透视辅助线与角度吸附 (PerspectiveGuide)
// ============================================================================

/// 透视辅助线模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PerspectiveGuideMode {
    #[default]
    Off,
    OnePoint,
    TwoPoint,
    ThreePoint,
}

/// 透视灭点手柄。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PerspectiveHandle {
    Vp1,
    Vp2,
    Vp3,
}

/// 透视吸附预览结果。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PerspectiveSnapResult {
    pub snapped: Point2,
    pub within_tolerance: bool,
    pub matched_direction: Point2,
    pub angle_degrees: f64,
}

/// 辅助线渲染线段。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GuideLineSegment {
    pub start: Point2,
    pub end: Point2,
    /// `true` 表示地平线，`false` 表示灭点放射线。
    pub is_horizon: bool,
    /// 若为灭点放射线，标识所属灭点手柄。
    pub handle: Option<PerspectiveHandle>,
}

/// 透视辅助线控制器（含状态、手柄拖拽与角度吸附）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerspectiveGuide {
    pub mode: PerspectiveGuideMode,
    pub enabled: bool,
    pub visible: bool,
    pub horizon_y: f64,
    pub vp1: Point2,
    pub vp2: Option<Point2>,
    pub vp3: Option<Point2>,
    pub snap_angle_tolerance_degrees: f64,

    #[serde(skip)]
    active_handle: Option<PerspectiveHandle>,
    #[serde(skip)]
    locked_direction: Option<Point2>,
}

impl Default for PerspectiveGuide {
    fn default() -> Self {
        Self::defaults(1920.0, 1080.0)
    }
}

impl PerspectiveGuide {
    pub const DEFAULT_SNAP_TOLERANCE_DEG: f64 = 14.0;
    pub const HANDLE_OUTLINE_RADIUS: f64 = 8.0;

    /// 根据画布尺寸创建默认透视辅助线状态。
    pub fn defaults(canvas_width: f64, canvas_height: f64) -> Self {
        let horizon = canvas_height * 0.5;
        let center = Point2::new(canvas_width * 0.5, horizon);
        Self {
            mode: PerspectiveGuideMode::Off,
            enabled: false,
            visible: false,
            horizon_y: horizon,
            vp1: center,
            vp2: Some(Point2::new(canvas_width * 0.75, horizon)),
            vp3: Some(Point2::new(canvas_width * 0.5, canvas_height * -0.4)),
            snap_angle_tolerance_degrees: Self::DEFAULT_SNAP_TOLERANCE_DEG,
            active_handle: None,
            locked_direction: None,
        }
    }

    pub fn set_mode(&mut self, mode: PerspectiveGuideMode) {
        self.mode = mode;
        if mode == PerspectiveGuideMode::Off {
            self.enabled = false;
            self.visible = false;
            self.active_handle = None;
            self.locked_direction = None;
        } else {
            self.enabled = true;
            self.visible = true;
        }
    }

    pub fn toggle(&mut self) {
        let next = !self.enabled;
        self.enabled = next;
        self.visible = next;
        if next && self.mode == PerspectiveGuideMode::Off {
            self.mode = PerspectiveGuideMode::OnePoint;
        }
        if !next {
            self.active_handle = None;
            self.locked_direction = None;
        }
    }

    /// 移动地平线高度，并同步更新落在原水平线上的 vp1/vp2（可选保持相对偏移）。
    pub fn set_horizon_y(&mut self, horizon_y: f64, sync_horizontal_vps: bool) {
        let dy = horizon_y - self.horizon_y;
        self.horizon_y = horizon_y;
        if sync_horizontal_vps {
            self.vp1.y += dy;
            if let Some(vp2) = &mut self.vp2 {
                vp2.y += dy;
            }
        }
    }

    pub fn reset_lock(&mut self) {
        self.locked_direction = None;
    }

    pub fn active_handle(&self) -> Option<PerspectiveHandle> {
        self.active_handle
    }

    /// 命中检测灭点手柄。
    pub fn hit_test_handle(
        &self,
        board_local: Point2,
        hit_radius: f64,
    ) -> Option<PerspectiveHandle> {
        if !self.visible || self.mode == PerspectiveGuideMode::Off {
            return None;
        }
        let r = hit_radius.max(0.0);
        if board_local.distance(self.vp1) <= r {
            return Some(PerspectiveHandle::Vp1);
        }
        if self.mode != PerspectiveGuideMode::OnePoint {
            if let Some(vp2) = self.vp2 {
                if board_local.distance(vp2) <= r {
                    return Some(PerspectiveHandle::Vp2);
                }
            }
        }
        if self.mode == PerspectiveGuideMode::ThreePoint {
            if let Some(vp3) = self.vp3 {
                if board_local.distance(vp3) <= r {
                    return Some(PerspectiveHandle::Vp3);
                }
            }
        }
        None
    }

    /// 开始拖拽灭点手柄。
    pub fn pointer_down(
        &mut self,
        board_local: Point2,
        hit_radius: f64,
    ) -> Option<PerspectiveHandle> {
        let hit = self.hit_test_handle(board_local, hit_radius)?;
        self.active_handle = Some(hit);
        Some(hit)
    }

    /// 拖拽移动当前激活的灭点手柄。
    pub fn pointer_move(&mut self, board_local: Point2) -> bool {
        let Some(handle) = self.active_handle else {
            return false;
        };
        match handle {
            PerspectiveHandle::Vp1 => self.vp1 = board_local,
            PerspectiveHandle::Vp2 => self.vp2 = Some(board_local),
            PerspectiveHandle::Vp3 => self.vp3 = Some(board_local),
        }
        true
    }

    pub fn pointer_up(&mut self) {
        self.active_handle = None;
    }

    /// 收集当前透视模式下所有有效吸附方向（含水平、垂直以及各激活灭点方向）。
    pub fn collect_directions(&self, anchor: Point2) -> Vec<Point2> {
        let mut dirs = vec![Point2::new(1.0, 0.0), Point2::new(0.0, 1.0)];
        let mut push_vp = |vp: Option<Point2>| {
            if let Some(p) = vp {
                dirs.push(p.sub(anchor));
            }
        };
        match self.mode {
            PerspectiveGuideMode::Off => {}
            PerspectiveGuideMode::OnePoint => {
                push_vp(Some(self.vp1));
            }
            PerspectiveGuideMode::TwoPoint => {
                push_vp(Some(self.vp1));
                push_vp(Some(self.vp2.unwrap_or(self.vp1)));
            }
            PerspectiveGuideMode::ThreePoint => {
                push_vp(Some(self.vp1));
                push_vp(Some(self.vp2.unwrap_or(self.vp1)));
                push_vp(Some(self.vp3.unwrap_or(self.vp1)));
            }
        }
        dirs
    }

    /// 透视笔预览吸附（不锁定方向，保持原始线段长度）。
    pub fn preview_snap(&self, anchor: Point2, target: Point2) -> Option<PerspectiveSnapResult> {
        if self.mode == PerspectiveGuideMode::Off {
            return None;
        }
        let dirs = self.collect_directions(anchor);
        if dirs.is_empty() {
            return None;
        }
        let delta = target.sub(anchor);
        let delta_len = delta.length();
        if delta_len < 1e-9 {
            return Some(PerspectiveSnapResult {
                snapped: anchor,
                within_tolerance: true,
                matched_direction: Point2::new(1.0, 0.0),
                angle_degrees: 0.0,
            });
        }

        let (best_dir, best_angle) = Self::find_best_direction(delta, delta_len, &dirs)?;
        let tolerance = self.snap_angle_tolerance_degrees.clamp(0.0, 180.0);
        let within_tolerance = tolerance >= 179.9 || best_angle <= tolerance;
        let snapped = Self::snap_to_direction_with_distance(anchor, delta, best_dir);
        Some(PerspectiveSnapResult {
            snapped,
            within_tolerance,
            matched_direction: best_dir,
            angle_degrees: best_angle,
        })
    }

    /// 运笔过程中的透视吸附（命中容差后锁定该方向，直到调用 `reset_lock()`）。
    pub fn snap_stroke_point(&mut self, position: Point2, anchor: Option<Point2>) -> Point2 {
        let active = self.enabled && self.visible && self.mode != PerspectiveGuideMode::Off;
        let Some(anchor) = anchor.filter(|_| active) else {
            return position;
        };
        let delta = position.sub(anchor);
        if let Some(locked) = self.locked_direction {
            return Self::project_onto_direction(anchor, delta, locked);
        }
        let delta_len = delta.length();
        if delta_len < 1e-9 {
            return position;
        }
        let dirs = self.collect_directions(anchor);
        let Some((best_dir, best_angle)) = Self::find_best_direction(delta, delta_len, &dirs)
        else {
            return position;
        };
        let tolerance = self.snap_angle_tolerance_degrees.clamp(0.0, 180.0);
        if tolerance < 179.9 && best_angle > tolerance {
            return position;
        }
        self.locked_direction = Some(best_dir);
        Self::project_onto_direction(anchor, delta, best_dir)
    }

    /// 生成透视辅助线渲染线段列表（含地平线与各灭点向画布四角及中心发散的射线）。
    pub fn generate_guide_lines(
        &self,
        canvas_width: f64,
        canvas_height: f64,
    ) -> Vec<GuideLineSegment> {
        if !self.visible || self.mode == PerspectiveGuideMode::Off {
            return Vec::new();
        }
        let mut lines = Vec::new();

        // 地平线
        lines.push(GuideLineSegment {
            start: Point2::new(-canvas_width * 0.5, self.horizon_y),
            end: Point2::new(canvas_width * 1.5, self.horizon_y),
            is_horizon: true,
            handle: None,
        });

        let mut push_vp_rays = |handle: PerspectiveHandle, vp: Point2| {
            let targets = [
                Point2::new(0.0, 0.0),
                Point2::new(canvas_width, 0.0),
                Point2::new(canvas_width, canvas_height),
                Point2::new(0.0, canvas_height),
                Point2::new(canvas_width * 0.5, canvas_height * 0.5),
            ];
            let max_dist = targets
                .iter()
                .map(|t| t.distance(vp))
                .fold(0.0_f64, f64::max);
            let extent = (max_dist * 1.1).max(1.0);
            for target in targets {
                let dir = target.sub(vp);
                let len = dir.length();
                if len < 0.0001 {
                    continue;
                }
                let norm = dir.scale(1.0 / len);
                lines.push(GuideLineSegment {
                    start: vp.sub(norm.scale(extent)),
                    end: vp.add(norm.scale(extent)),
                    is_horizon: false,
                    handle: Some(handle),
                });
            }
        };

        push_vp_rays(PerspectiveHandle::Vp1, self.vp1);
        if self.mode != PerspectiveGuideMode::OnePoint {
            if let Some(vp2) = self.vp2 {
                push_vp_rays(PerspectiveHandle::Vp2, vp2);
            }
        }
        if self.mode == PerspectiveGuideMode::ThreePoint {
            if let Some(vp3) = self.vp3 {
                push_vp_rays(PerspectiveHandle::Vp3, vp3);
            }
        }

        lines
    }

    fn find_best_direction(
        delta: Point2,
        delta_len: f64,
        dirs: &[Point2],
    ) -> Option<(Point2, f64)> {
        let mut best_dir: Option<Point2> = None;
        let mut best_angle = f64::INFINITY;
        for &dir in dirs {
            let len = dir.length();
            if len < 0.0001 {
                continue;
            }
            let norm = dir.scale(1.0 / len);
            let dot = (delta.dot(norm) / delta_len).clamp(-1.0, 1.0).abs();
            let angle = dot.acos() * 180.0 / PI;
            if angle < best_angle {
                best_angle = angle;
                best_dir = Some(norm);
            }
        }
        best_dir.map(|d| (d, best_angle))
    }

    fn project_onto_direction(anchor: Point2, delta: Point2, dir: Point2) -> Point2 {
        let len = dir.length();
        if len < 0.0001 {
            return anchor;
        }
        let norm = dir.scale(1.0 / len);
        anchor.add(norm.scale(delta.dot(norm)))
    }

    fn snap_to_direction_with_distance(anchor: Point2, delta: Point2, dir: Point2) -> Point2 {
        let len = dir.length();
        let delta_len = delta.length();
        if len < 0.0001 || delta_len < 0.0001 {
            return anchor;
        }
        let norm = dir.scale(1.0 / len);
        let sign = if delta.dot(norm) >= 0.0 { 1.0 } else { -1.0 };
        anchor.add(norm.scale(delta_len * sign))
    }
}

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

// ============================================================================
// 3. 形状工具生成器 (ShapeGenerator)
// ============================================================================

/// 形状工具类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ShapeToolVariant {
    #[default]
    Rectangle,
    Ellipse,
    Triangle,
    Line,
}

/// 轴对齐矩形包围盒。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect2D {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect2D {
    pub fn from_points(a: Point2, b: Point2) -> Self {
        Self {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        }
    }

    pub fn from_ltwh(left: f64, top: f64, width: f64, height: f64) -> Self {
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    #[inline]
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    #[inline]
    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    #[inline]
    pub fn center(&self) -> Point2 {
        Point2::new(
            (self.left + self.right) * 0.5,
            (self.top + self.bottom) * 0.5,
        )
    }

    #[inline]
    pub fn top_left(&self) -> Point2 {
        Point2::new(self.left, self.top)
    }

    #[inline]
    pub fn top_right(&self) -> Point2 {
        Point2::new(self.right, self.top)
    }

    #[inline]
    pub fn bottom_right(&self) -> Point2 {
        Point2::new(self.right, self.bottom)
    }

    #[inline]
    pub fn bottom_left(&self) -> Point2 {
        Point2::new(self.left, self.bottom)
    }
}

/// 形状工具描边与填充几何生成器（对应 `painting_board_shapes.dart`）。
pub struct ShapeGenerator;

impl ShapeGenerator {
    pub const ELLIPSE_SEGMENTS: usize = 64;
    /// `sqrt(3) / 2`
    pub const EQUILATERAL_HEIGHT_FACTOR: f64 = 0.866_025_403_784_438_6;

    /// 应用 Shift 键等比/角度约束。
    pub fn apply_shift_constraint(
        start: Point2,
        current: Point2,
        variant: ShapeToolVariant,
    ) -> Point2 {
        match variant {
            ShapeToolVariant::Rectangle | ShapeToolVariant::Ellipse => {
                Self::constrain_to_square(start, current)
            }
            ShapeToolVariant::Triangle => Self::constrain_to_equilateral_triangle(start, current),
            ShapeToolVariant::Line => Self::constrain_line_angle(start, current),
        }
    }

    /// 根据绘制起点模式（左上角/边角 vs 中心）计算实际几何起点。
    ///
    /// 当 `from_center` 为 `true` 时，将 `origin` 视为几何中心，
    /// 返回与 `end` 关于 `origin` 对称的另一端点 `2 * origin - end`。
    #[inline]
    pub fn resolve_start_point(origin: Point2, end: Point2, from_center: bool) -> Point2 {
        if from_center {
            Point2::new(2.0 * origin.x - end.x, 2.0 * origin.y - end.y)
        } else {
            origin
        }
    }

    /// 结合 Shift 约束与绘制起点模式，解析最终用于构建几何的 `(start, end)` 端点对。
    pub fn resolve_endpoints(
        origin: Point2,
        current: Point2,
        variant: ShapeToolVariant,
        shift_constrained: bool,
        from_center: bool,
    ) -> (Point2, Point2) {
        let end = if shift_constrained {
            Self::apply_shift_constraint(origin, current, variant)
        } else {
            current
        };
        let start = Self::resolve_start_point(origin, end, from_center);
        (start, end)
    }

    /// 生成形状描边点列（闭合形状首尾相连）。
    pub fn build_stroke_points(
        start: Point2,
        current: Point2,
        variant: ShapeToolVariant,
        shift_constrained: bool,
    ) -> Vec<Point2> {
        let end = if shift_constrained {
            Self::apply_shift_constraint(start, current, variant)
        } else {
            current
        };
        let bounds = Rect2D::from_points(start, end);
        match variant {
            ShapeToolVariant::Rectangle => {
                if bounds.width().abs() < 0.5 || bounds.height().abs() < 0.5 {
                    return Vec::new();
                }
                vec![
                    bounds.top_left(),
                    bounds.top_right(),
                    bounds.bottom_right(),
                    bounds.bottom_left(),
                    bounds.top_left(),
                ]
            }
            ShapeToolVariant::Ellipse => {
                if bounds.width().abs() < 0.5 || bounds.height().abs() < 0.5 {
                    return Vec::new();
                }
                let mut points = Vec::with_capacity(Self::ELLIPSE_SEGMENTS + 1);
                let center = bounds.center();
                let rx = bounds.width() * 0.5;
                let ry = bounds.height() * 0.5;
                for i in 0..=Self::ELLIPSE_SEGMENTS {
                    let t = (i as f64 / Self::ELLIPSE_SEGMENTS as f64) * 2.0 * PI;
                    points.push(Point2::new(
                        center.x + rx * t.cos(),
                        center.y + ry * t.sin(),
                    ));
                }
                points
            }
            ShapeToolVariant::Triangle => {
                if bounds.width().abs() < 0.5 || bounds.height().abs() < 0.5 {
                    return Vec::new();
                }
                let top = Point2::new(bounds.center().x, bounds.top);
                let bottom_right = Point2::new(bounds.right, bounds.bottom);
                let bottom_left = Point2::new(bounds.left, bounds.bottom);
                vec![top, bottom_right, bottom_left, top]
            }
            ShapeToolVariant::Line => {
                if start.distance(end) < 0.5 {
                    return Vec::new();
                }
                vec![start, end]
            }
        }
    }

    /// 生成实心填充多边形顶点（无重复闭合尾点；直线返回空，需要描边带宽可使用 `build_line_quad`）。
    pub fn build_fill_polygon(
        start: Point2,
        current: Point2,
        variant: ShapeToolVariant,
        shift_constrained: bool,
    ) -> Vec<Point2> {
        let mut pts = Self::build_stroke_points(start, current, variant, shift_constrained);
        match variant {
            ShapeToolVariant::Line => Vec::new(),
            _ => {
                if pts.len() >= 2 {
                    pts.pop();
                }
                pts
            }
        }
    }

    /// 将直线按给定线宽展开为实心四边形顶点。
    pub fn build_line_quad(start: Point2, end: Point2, stroke_width: f64) -> Vec<Point2> {
        let delta = end.sub(start);
        let len = delta.length();
        if len < 0.5 || stroke_width <= 0.0 {
            return Vec::new();
        }
        let half_w = stroke_width * 0.5;
        let nx = -delta.y / len * half_w;
        let ny = delta.x / len * half_w;
        let n = Point2::new(nx, ny);
        vec![start.add(n), end.add(n), end.sub(n), start.sub(n)]
    }

    /// 加密折线线段（防止长直边笔刷印章稀疏，对应 `_densifyStrokePolyline`）。
    pub fn densify_polyline(points: &[Point2], max_segment_length: f64) -> Vec<Point2> {
        if points.len() < 2 || max_segment_length <= 0.0 {
            return points.to_vec();
        }
        let mut out = Vec::with_capacity(points.len() * 2);
        out.push(points[0]);
        for pair in points.windows(2) {
            let a = pair[0];
            let b = pair[1];
            let dist = a.distance(b);
            if dist <= max_segment_length {
                out.push(b);
                continue;
            }
            let steps = (dist / max_segment_length).ceil() as usize;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                out.push(a.lerp(b, t));
            }
        }
        out
    }

    fn constrain_to_square(start: Point2, current: Point2) -> Point2 {
        let dx = current.x - start.x;
        let dy = current.y - start.y;
        let length = dx.abs().max(dy.abs());
        if length == 0.0 {
            return current;
        }
        let sign_x = if dx >= 0.0 { 1.0 } else { -1.0 };
        let sign_y = if dy >= 0.0 { 1.0 } else { -1.0 };
        Point2::new(start.x + length * sign_x, start.y + length * sign_y)
    }

    fn constrain_to_equilateral_triangle(start: Point2, current: Point2) -> Point2 {
        let dx = current.x - start.x;
        let dy = current.y - start.y;
        let mut width = dx.abs();
        let mut height = dy.abs();
        if width == 0.0 && height == 0.0 {
            return current;
        }
        if width == 0.0 {
            width = height / Self::EQUILATERAL_HEIGHT_FACTOR;
        } else if height == 0.0 {
            height = width * Self::EQUILATERAL_HEIGHT_FACTOR;
        } else if height > width * Self::EQUILATERAL_HEIGHT_FACTOR {
            width = height / Self::EQUILATERAL_HEIGHT_FACTOR;
        } else {
            height = width * Self::EQUILATERAL_HEIGHT_FACTOR;
        }
        let sign_x = if dx >= 0.0 { 1.0 } else { -1.0 };
        let sign_y = if dy >= 0.0 { 1.0 } else { -1.0 };
        Point2::new(start.x + width * sign_x, start.y + height * sign_y)
    }

    fn constrain_line_angle(start: Point2, current: Point2) -> Point2 {
        let dx = current.x - start.x;
        let dy = current.y - start.y;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance == 0.0 {
            return current;
        }
        let step = PI / 4.0;
        let angle = dy.atan2(dx);
        let snapped = (angle / step).round() * step;
        Point2::new(
            start.x + snapped.cos() * distance,
            start.y + snapped.sin() * distance,
        )
    }
}

// ============================================================================
// 4. 自由变换 10 手柄控制器 (FreeTransformState)
// ============================================================================

/// 自由变换 10 种控制手柄。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FreeTransformHandle {
    Translate,
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Rotation,
}

impl FreeTransformHandle {
    pub const ALL: [Self; 10] = [
        Self::Translate,
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
        Self::Rotation,
    ];

    pub const fn opposite(self) -> Option<Self> {
        match self {
            Self::TopLeft => Some(Self::BottomRight),
            Self::Top => Some(Self::Bottom),
            Self::TopRight => Some(Self::BottomLeft),
            Self::Right => Some(Self::Left),
            Self::BottomRight => Some(Self::TopLeft),
            Self::Bottom => Some(Self::Top),
            Self::BottomLeft => Some(Self::TopRight),
            Self::Left => Some(Self::Right),
            Self::Translate | Self::Rotation => None,
        }
    }
}

/// 2D 仿射变换矩阵 `[a, b, c, d, tx, ty]`：
/// `x' = a * x + c * y + tx`, `y' = b * x + d * y + ty`。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Affine2D {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Affine2D {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    #[inline]
    pub fn translation(tx: f64, ty: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx,
            ty,
        }
    }

    #[inline]
    pub fn rotation(radians: f64) -> Self {
        let (s, c) = radians.sin_cos();
        Self {
            a: c,
            b: s,
            c: -s,
            d: c,
            tx: 0.0,
            ty: 0.0,
        }
    }

    #[inline]
    pub fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            tx: 0.0,
            ty: 0.0,
        }
    }

    /// 矩阵乘法 `self * rhs`。
    #[inline]
    pub fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            tx: self.a * rhs.tx + self.c * rhs.ty + self.tx,
            ty: self.b * rhs.tx + self.d * rhs.ty + self.ty,
        }
    }

    #[inline]
    pub fn transform_point(self, p: Point2) -> Point2 {
        Point2::new(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    pub fn try_invert(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let inv_det = 1.0 / det;
        let a = self.d * inv_det;
        let b = -self.b * inv_det;
        let c = -self.c * inv_det;
        let d = self.a * inv_det;
        let tx = -(a * self.tx + c * self.ty);
        let ty = -(b * self.tx + d * self.ty);
        Some(Self { a, b, c, d, tx, ty })
    }

    /// 导出列主序 4x4 浮点矩阵（兼容 OpenGL / wgpu / Flutter Matrix4 storage）。
    pub fn to_mat4_col_major_f32(self) -> [f32; 16] {
        [
            self.a as f32,
            self.b as f32,
            0.0,
            0.0,
            self.c as f32,
            self.d as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            self.tx as f32,
            self.ty as f32,
            0.0,
            1.0,
        ]
    }
}

/// 自由变换导出参数（供引擎应用/序列化/撤销记录）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FreeTransformParams {
    pub bounds: Rect2D,
    pub translation: Point2,
    pub rotation: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub pivot_local: Point2,
    pub matrix: Affine2D,
    pub board_to_source_mat4: Option<[f32; 16]>,
}

#[derive(Debug, Clone, Copy)]
struct FreeTransformDragSession {
    handle: FreeTransformHandle,
    pointer_start_board: Point2,
    initial_translation: Point2,
    initial_rotation: f64,
    initial_scale_x: f64,
    initial_scale_y: f64,
    start_inverse: Option<Affine2D>,
    anchor_local: Point2,
    fixed_local: Option<Point2>,
    fixed_board: Option<Point2>,
}

/// 自由变换控制器（1:1 对应 `_LayerTransformStateModel` 与 `_PaintingBoardLayerTransformMixin`）。
#[derive(Debug, Clone)]
pub struct FreeTransformState {
    pub bounds: Rect2D,
    pub image_width: f64,
    pub image_height: f64,
    pub base_translation: Point2,
    pub translation: Point2,
    pub rotation: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub pivot_local: Point2,

    drag_session: Option<FreeTransformDragSession>,
    revision: u64,
}

impl FreeTransformState {
    pub const MIN_SCALE: f64 = 0.02;
    pub const MAX_SCALE: f64 = 64.0;
    pub const HANDLE_HIT_SIZE: f64 = 24.0;
    pub const HANDLE_HIT_MAX_FRACTION: f64 = 0.45;
    pub const ROTATION_HANDLE_DISTANCE: f64 = 36.0;
    pub const ROTATION_HANDLE_DISTANCE_MAX_FRACTION: f64 = 0.6;
    pub const ROTATION_HIT_MAX_FRACTION: f64 = 0.75;

    pub fn new(bounds: Rect2D) -> Self {
        let w = bounds.width().max(1.0);
        let h = bounds.height().max(1.0);
        let top_left = bounds.top_left();
        Self {
            bounds,
            image_width: w,
            image_height: h,
            base_translation: top_left,
            translation: top_left,
            rotation: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            pivot_local: Point2::new(w * 0.5, h * 0.5),
            drag_session: None,
            revision: 0,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn active_handle(&self) -> Option<FreeTransformHandle> {
        self.drag_session.map(|s| s.handle)
    }

    pub fn reset(&mut self) {
        self.translation = self.base_translation;
        self.rotation = 0.0;
        self.scale_x = 1.0;
        self.scale_y = 1.0;
        self.drag_session = None;
        self.revision += 1;
    }

    /// 局部空间 `[0..w, 0..h]` 到画布空间的 2D 仿射矩阵：
    /// `T(translation) * T(pivot) * R(rotation) * S(scale) * T(-pivot)`。
    pub fn matrix(&self) -> Affine2D {
        Affine2D::translation(self.translation.x, self.translation.y)
            .mul(Affine2D::translation(
                self.pivot_local.x,
                self.pivot_local.y,
            ))
            .mul(Affine2D::rotation(self.rotation))
            .mul(Affine2D::scale(self.scale_x, self.scale_y))
            .mul(Affine2D::translation(
                -self.pivot_local.x,
                -self.pivot_local.y,
            ))
    }

    pub fn inverse_matrix(&self) -> Option<Affine2D> {
        self.matrix().try_invert()
    }

    /// 供画布渲染后端采样的 `board -> source` 4x4 列主序矩阵。
    pub fn board_to_source_mat4(&self) -> Option<[f32; 16]> {
        let inv = self.inverse_matrix()?;
        let board_to_source = Affine2D::translation(self.bounds.left, self.bounds.top).mul(inv);
        Some(board_to_source.to_mat4_col_major_f32())
    }

    pub fn transform_point(&self, local: Point2) -> Point2 {
        self.matrix().transform_point(local)
    }

    pub fn to_local(&self, board_point: Point2) -> Point2 {
        self.inverse_matrix()
            .map(|inv| inv.transform_point(board_point))
            .unwrap_or(board_point)
    }

    /// 变换后的四个角点（顺时针：TL, TR, BR, BL）。
    pub fn corners(&self) -> [Point2; 4] {
        let m = self.matrix();
        [
            m.transform_point(Point2::new(0.0, 0.0)),
            m.transform_point(Point2::new(self.image_width, 0.0)),
            m.transform_point(Point2::new(self.image_width, self.image_height)),
            m.transform_point(Point2::new(0.0, self.image_height)),
        ]
    }

    pub fn bounding_box(&self) -> Rect2D {
        let c = self.corners();
        let min_x = c.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = c.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = c.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let max_y = c.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        Rect2D {
            left: min_x,
            top: min_y,
            right: max_x,
            bottom: max_y,
        }
    }

    pub fn local_handle_position(&self, handle: FreeTransformHandle) -> Point2 {
        match handle {
            FreeTransformHandle::TopLeft => Point2::new(0.0, 0.0),
            FreeTransformHandle::Top => Point2::new(self.image_width * 0.5, 0.0),
            FreeTransformHandle::TopRight => Point2::new(self.image_width, 0.0),
            FreeTransformHandle::Right => Point2::new(self.image_width, self.image_height * 0.5),
            FreeTransformHandle::BottomRight => Point2::new(self.image_width, self.image_height),
            FreeTransformHandle::Bottom => Point2::new(self.image_width * 0.5, self.image_height),
            FreeTransformHandle::BottomLeft => Point2::new(0.0, self.image_height),
            FreeTransformHandle::Left => Point2::new(0.0, self.image_height * 0.5),
            FreeTransformHandle::Translate | FreeTransformHandle::Rotation => self.pivot_local,
        }
    }

    pub fn handle_position(
        &self,
        handle: FreeTransformHandle,
        rotation_handle_distance: Option<f64>,
    ) -> Point2 {
        match handle {
            FreeTransformHandle::Rotation => {
                let dist = rotation_handle_distance.unwrap_or(Self::ROTATION_HANDLE_DISTANCE);
                let tl = self.transform_point(Point2::new(0.0, 0.0));
                let tr = self.transform_point(Point2::new(self.image_width, 0.0));
                let tc = self.transform_point(Point2::new(self.image_width * 0.5, 0.0));
                let edge = tr.sub(tl);
                let raw_normal = Point2::new(edge.y, -edge.x);
                let len = raw_normal.length();
                let normal = if len > 0.0001 {
                    raw_normal.scale(1.0 / len)
                } else {
                    Point2::new(0.0, -1.0)
                };
                tc.add(normal.scale(dist))
            }
            FreeTransformHandle::Translate => self.translation.add(self.pivot_local),
            _ => self.transform_point(self.local_handle_position(handle)),
        }
    }

    fn min_extent(&self) -> f64 {
        self.image_width.min(self.image_height).max(1.0)
    }

    fn cap_size(&self, value: f64, fraction: f64) -> f64 {
        let max_val = self.min_extent() * fraction;
        value.min(max_val)
    }

    pub fn handle_hit_radius(&self, board_scale: f64) -> f64 {
        let s = board_scale.abs().max(1e-4);
        self.cap_size(Self::HANDLE_HIT_SIZE / s, Self::HANDLE_HIT_MAX_FRACTION)
    }

    pub fn rotation_handle_distance(&self, board_scale: f64) -> f64 {
        let s = board_scale.abs().max(1e-4);
        self.cap_size(
            Self::ROTATION_HANDLE_DISTANCE / s,
            Self::ROTATION_HANDLE_DISTANCE_MAX_FRACTION,
        )
    }

    pub fn rotation_hit_radius(&self, board_scale: f64) -> f64 {
        let hit_r = self.handle_hit_radius(board_scale);
        let rot_dist = self.rotation_handle_distance(board_scale);
        let base = (hit_r * 2.4).max(rot_dist * 1.1);
        self.cap_size(base, Self::ROTATION_HIT_MAX_FRACTION)
    }

    /// 10 手柄完整命中检测（先检测 8 缩放手柄与顶部旋转手柄，再检测框内平移，最后检测外缘旋转环）。
    pub fn hit_test(&self, board_local: Point2, board_scale: f64) -> Option<FreeTransformHandle> {
        let hit_radius = self.handle_hit_radius(board_scale);
        let rot_dist = self.rotation_handle_distance(board_scale);

        let ordered = [
            FreeTransformHandle::TopLeft,
            FreeTransformHandle::Top,
            FreeTransformHandle::TopRight,
            FreeTransformHandle::Right,
            FreeTransformHandle::BottomRight,
            FreeTransformHandle::Bottom,
            FreeTransformHandle::BottomLeft,
            FreeTransformHandle::Left,
            FreeTransformHandle::Rotation,
        ];
        for handle in ordered {
            let pos = self.handle_position(handle, Some(rot_dist));
            if board_local.distance(pos) <= hit_radius {
                return Some(handle);
            }
        }

        let corners = self.corners();
        if point_in_quad(board_local, &corners) {
            return Some(FreeTransformHandle::Translate);
        }
        let dist_to_edge = distance_to_polygon(board_local, &corners);
        if dist_to_edge <= self.rotation_hit_radius(board_scale) {
            return Some(FreeTransformHandle::Rotation);
        }
        None
    }

    /// 开始交互式拖拽。
    pub fn begin_drag(
        &mut self,
        board_local: Point2,
        board_scale: f64,
    ) -> Option<FreeTransformHandle> {
        let handle = self.hit_test(board_local, board_scale)?;
        self.begin_drag_with_handle(handle, board_local);
        Some(handle)
    }

    /// 使用指定手柄开始拖拽。
    pub fn begin_drag_with_handle(&mut self, handle: FreeTransformHandle, board_local: Point2) {
        let fixed_handle = handle.opposite();
        let (fixed_local, fixed_board) = match fixed_handle {
            Some(fh) => {
                let fl = self.local_handle_position(fh);
                let fb = self.transform_point(fl);
                (Some(fl), Some(fb))
            }
            None => (None, None),
        };
        self.drag_session = Some(FreeTransformDragSession {
            handle,
            pointer_start_board: board_local,
            initial_translation: self.translation,
            initial_rotation: self.rotation,
            initial_scale_x: self.scale_x,
            initial_scale_y: self.scale_y,
            start_inverse: self.inverse_matrix(),
            anchor_local: self.local_handle_position(handle),
            fixed_local,
            fixed_board,
        });
    }

    /// 更新拖拽位置（支持 Shift 等比缩放与 15° 角度步进旋转）。
    pub fn update_drag(&mut self, board_local: Point2, shift_pressed: bool) -> bool {
        let Some(session) = self.drag_session else {
            return false;
        };
        match session.handle {
            FreeTransformHandle::Translate => {
                let delta = board_local.sub(session.pointer_start_board);
                self.translation = session.initial_translation.add(delta);
                self.revision += 1;
                true
            }
            FreeTransformHandle::Rotation => {
                let pivot = self.translation.add(self.pivot_local);
                let start_angle = (session.pointer_start_board.y - pivot.y)
                    .atan2(session.pointer_start_board.x - pivot.x);
                let cur_angle = (board_local.y - pivot.y).atan2(board_local.x - pivot.x);
                let mut delta = cur_angle - start_angle;
                if shift_pressed {
                    let step = PI / 12.0; // 15°
                    delta = (delta / step).round() * step;
                }
                self.rotation = session.initial_rotation + delta;
                self.revision += 1;
                true
            }
            handle => {
                let (Some(inv), Some(fixed_local), Some(fixed_board)) = (
                    session.start_inverse,
                    session.fixed_local,
                    session.fixed_board,
                ) else {
                    return false;
                };
                let local_point = inv.transform_point(board_local);
                let (affect_x, affect_y) = match handle {
                    FreeTransformHandle::Top | FreeTransformHandle::Bottom => (false, true),
                    FreeTransformHandle::Left | FreeTransformHandle::Right => (true, false),
                    _ => (true, true),
                };

                let mut next_sx = self.scale_x;
                let mut next_sy = self.scale_y;
                let base_dx = session.anchor_local.x - fixed_local.x;
                let base_dy = session.anchor_local.y - fixed_local.y;
                if affect_x && base_dx.abs() > 0.0001 {
                    let cur_dx = local_point.x - fixed_local.x;
                    next_sx = (cur_dx / base_dx) * session.initial_scale_x;
                }
                if affect_y && base_dy.abs() > 0.0001 {
                    let cur_dy = local_point.y - fixed_local.y;
                    next_sy = (cur_dy / base_dy) * session.initial_scale_y;
                }
                if shift_pressed {
                    let uniform = if affect_x && affect_y {
                        (next_sx + next_sy) * 0.5
                    } else if affect_x {
                        next_sx
                    } else {
                        next_sy
                    };
                    if affect_x {
                        next_sx = uniform;
                    }
                    if affect_y {
                        next_sy = uniform;
                    }
                }
                next_sx = next_sx.clamp(Self::MIN_SCALE, Self::MAX_SCALE);
                next_sy = next_sy.clamp(Self::MIN_SCALE, Self::MAX_SCALE);

                let without_translation =
                    Affine2D::translation(self.pivot_local.x, self.pivot_local.y)
                        .mul(Affine2D::rotation(session.initial_rotation))
                        .mul(Affine2D::scale(next_sx, next_sy))
                        .mul(Affine2D::translation(
                            -self.pivot_local.x,
                            -self.pivot_local.y,
                        ));
                let fixed_transformed = without_translation.transform_point(fixed_local);
                self.translation = fixed_board.sub(fixed_transformed);
                self.scale_x = next_sx;
                self.scale_y = next_sy;
                self.revision += 1;
                true
            }
        }
    }

    pub fn end_drag(&mut self) {
        self.drag_session = None;
    }

    /// 取消当前拖拽并无损还原拖拽前的平移、旋转与缩放状态。
    pub fn cancel_drag(&mut self) -> bool {
        let Some(session) = self.drag_session.take() else {
            return false;
        };
        self.translation = session.initial_translation;
        self.rotation = session.initial_rotation;
        self.scale_x = session.initial_scale_x;
        self.scale_y = session.initial_scale_y;
        self.revision += 1;
        true
    }

    pub fn export_params(&self) -> FreeTransformParams {
        FreeTransformParams {
            bounds: self.bounds,
            translation: self.translation,
            rotation: self.rotation,
            scale_x: self.scale_x,
            scale_y: self.scale_y,
            pivot_local: self.pivot_local,
            matrix: self.matrix(),
            board_to_source_mat4: self.board_to_source_mat4(),
        }
    }
}

fn point_in_quad(point: Point2, quad: &[Point2; 4]) -> bool {
    let mut inside = false;
    let mut j = 3;
    for i in 0..4 {
        let pi = quad[i];
        let pj = quad[j];
        let intersects = ((pi.y > point.y) != (pj.y > point.y))
            && (point.x < (pj.x - pi.x) * (point.y - pi.y) / (pj.y - pi.y + 1e-18) + pi.x);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn distance_to_polygon(point: Point2, poly: &[Point2; 4]) -> f64 {
    let mut min_dist = f64::INFINITY;
    for i in 0..4 {
        let a = poly[i];
        let b = poly[(i + 1) % 4];
        min_dist = min_dist.min(distance_to_segment(point, a, b));
    }
    min_dist
}

fn distance_to_segment(point: Point2, a: Point2, b: Point2) -> f64 {
    let ab = b.sub(a);
    let len2 = ab.length_squared();
    if len2 <= 1e-6 {
        return point.distance(a);
    }
    let t = (point.sub(a).dot(ab) / len2).clamp(0.0, 1.0);
    let proj = a.add(ab.scale(t));
    point.distance(proj)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_perspective_guide_1_2_3_point_snap_and_lines() {
        let mut guide = PerspectiveGuide::defaults(1000.0, 800.0);
        // 1-point
        guide.set_mode(PerspectiveGuideMode::OnePoint);
        let anchor = Point2::new(200.0, 600.0);
        // Point almost toward vp1 (500, 400): delta = (300, -200) -> perturbed slightly
        let target = Point2::new(350.0, 495.0);
        let snap = guide.preview_snap(anchor, target).unwrap();
        assert!(snap.within_tolerance);
        assert!(snap.angle_degrees <= 14.0);
        let lines_1 = guide.generate_guide_lines(1000.0, 800.0);
        // vp1 位于画布中心时，中心目标与 vp1 重合被跳过：1 条地平线 + 4 条四角射线 = 5
        assert_eq!(lines_1.len(), 5);
        // 拖拽 vp1 偏移中心后应生成 1 地平线 + 5 射线 = 6
        assert_eq!(
            guide.pointer_down(Point2::new(500.0, 400.0), 12.0),
            Some(PerspectiveHandle::Vp1)
        );
        assert!(guide.pointer_move(Point2::new(420.0, 380.0)));
        guide.pointer_up();
        let lines_1_moved = guide.generate_guide_lines(1000.0, 800.0);
        assert_eq!(lines_1_moved.len(), 6);
        guide.vp1 = Point2::new(500.0, 400.0);

        // 2-point
        guide.set_mode(PerspectiveGuideMode::TwoPoint);
        guide.vp2 = Some(Point2::new(900.0, 400.0));
        let target_vp2 = Point2::new(550.0, 505.0);
        let snap2 = guide.preview_snap(anchor, target_vp2).unwrap();
        assert!(snap2.within_tolerance);
        let lines_2 = guide.generate_guide_lines(1000.0, 800.0);
        assert!(lines_2.len() > lines_1.len());

        // 3-point & stroke lock
        guide.set_mode(PerspectiveGuideMode::ThreePoint);
        guide.vp3 = Some(Point2::new(500.0, -300.0));
        let lines_3 = guide.generate_guide_lines(1000.0, 800.0);
        assert!(lines_3.len() > lines_2.len());

        let snapped_h = guide.snap_stroke_point(Point2::new(300.0, 603.0), Some(anchor));
        assert!((snapped_h.y - anchor.y).abs() < 1e-6);
        guide.reset_lock();
    }

    #[test]
    fn test_curve_pen_catmull_rom_and_quadratic() {
        let mut path = CurvePenPath::new(CurveInterpolationMode::CatmullRom);
        path.push_position(Point2::new(0.0, 0.0));
        path.push_position(Point2::new(50.0, 80.0));
        path.push_position(Point2::new(120.0, 20.0));
        path.push_position(Point2::new(200.0, 100.0));

        let sampled = path.sample_path(Some(CanvasBounds::new(300.0, 300.0)));
        assert!(sampled.len() > 20);
        assert_eq!(sampled.first().unwrap().distance, 0.0);
        assert!((sampled.last().unwrap().progress - 1.0).abs() < 1e-9);

        let ctrl = CurvePenPath::compute_quadratic_control_point(
            Point2::new(0.0, 0.0),
            Point2::new(100.0, 0.0),
            Point2::new(0.0, -40.0),
        );
        let quad_pts = CurvePenPath::sample_quadratic_segment(
            Point2::new(0.0, 0.0),
            ctrl,
            Point2::new(100.0, 0.0),
            3.0,
            None,
        );
        assert!(quad_pts.len() >= 10);
        assert!(
            quad_pts.first().unwrap().pressure.abs() < 1e-9,
            "curve start pressure must taper to 0.0"
        );
        assert!(
            quad_pts.last().unwrap().pressure.abs() < 1e-9,
            "curve end pressure must taper to 0.0"
        );
        let peak_p = quad_pts.iter().map(|p| p.pressure).fold(0.0_f64, f64::max);
        assert!(
            peak_p > 0.95,
            "curve midpoint virtual pressure should reach peak ~1.0, got {peak_p}"
        );
    }

    #[test]
    fn test_shape_generator_all_4_variants() {
        let start = Point2::new(10.0, 10.0);
        let end = Point2::new(110.0, 60.0);

        let rect_stroke =
            ShapeGenerator::build_stroke_points(start, end, ShapeToolVariant::Rectangle, false);
        assert_eq!(rect_stroke.len(), 5);
        let rect_fill =
            ShapeGenerator::build_fill_polygon(start, end, ShapeToolVariant::Rectangle, true);
        assert_eq!(rect_fill.len(), 4);
        assert!((rect_fill[2].x - rect_fill[0].x - (rect_fill[2].y - rect_fill[0].y)).abs() < 1e-6);

        let ellipse_stroke =
            ShapeGenerator::build_stroke_points(start, end, ShapeToolVariant::Ellipse, false);
        assert_eq!(ellipse_stroke.len(), ShapeGenerator::ELLIPSE_SEGMENTS + 1);
        let ellipse_fill =
            ShapeGenerator::build_fill_polygon(start, end, ShapeToolVariant::Ellipse, false);
        assert_eq!(ellipse_fill.len(), ShapeGenerator::ELLIPSE_SEGMENTS);

        let tri_stroke =
            ShapeGenerator::build_stroke_points(start, end, ShapeToolVariant::Triangle, true);
        assert_eq!(tri_stroke.len(), 4);
        let tri_fill =
            ShapeGenerator::build_fill_polygon(start, end, ShapeToolVariant::Triangle, true);
        assert_eq!(tri_fill.len(), 3);

        let line_stroke =
            ShapeGenerator::build_stroke_points(start, end, ShapeToolVariant::Line, true);
        assert_eq!(line_stroke.len(), 2);
        let line_quad = ShapeGenerator::build_line_quad(line_stroke[0], line_stroke[1], 4.0);
        assert_eq!(line_quad.len(), 4);
    }

    #[test]
    fn test_shape_generator_center_origin_all_4_variants() {
        let center = Point2::new(100.0, 80.0);
        let drag = Point2::new(140.0, 100.0);

        // Rectangle from center: bounds [60..140] x [60..100]
        let (rs, re) = ShapeGenerator::resolve_endpoints(
            center,
            drag,
            ShapeToolVariant::Rectangle,
            false,
            true,
        );
        assert_eq!(rs, Point2::new(60.0, 60.0));
        assert_eq!(re, Point2::new(140.0, 100.0));
        let rect_pts = ShapeGenerator::build_fill_polygon(rs, re, ShapeToolVariant::Rectangle, false);
        assert_eq!(rect_pts.len(), 4);
        let rect_bounds = Rect2D::from_points(rect_pts[0], rect_pts[2]);
        assert!((rect_bounds.center().x - center.x).abs() < 1e-6);
        assert!((rect_bounds.center().y - center.y).abs() < 1e-6);
        assert!((rect_bounds.width() - 80.0).abs() < 1e-6);
        assert!((rect_bounds.height() - 40.0).abs() < 1e-6);

        // Rectangle from center + Shift (square): half-extent = max(40, 20) = 40 -> 80x80 centered at (100, 80)
        let (sq_s, sq_e) = ShapeGenerator::resolve_endpoints(
            center,
            drag,
            ShapeToolVariant::Rectangle,
            true,
            true,
        );
        assert_eq!(sq_s, Point2::new(60.0, 40.0));
        assert_eq!(sq_e, Point2::new(140.0, 120.0));
        let sq_bounds = Rect2D::from_points(sq_s, sq_e);
        assert!((sq_bounds.center().x - center.x).abs() < 1e-6);
        assert!((sq_bounds.center().y - center.y).abs() < 1e-6);
        assert!((sq_bounds.width() - sq_bounds.height()).abs() < 1e-6);

        // Ellipse from center + negative quadrant drag: still centered at `center`
        let drag_neg = Point2::new(70.0, 65.0);
        let (es, ee) = ShapeGenerator::resolve_endpoints(
            center,
            drag_neg,
            ShapeToolVariant::Ellipse,
            false,
            true,
        );
        let ell_pts = ShapeGenerator::build_fill_polygon(es, ee, ShapeToolVariant::Ellipse, false);
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for p in &ell_pts {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
        assert!(((min_x + max_x) * 0.5 - center.x).abs() < 1e-6);
        assert!(((min_y + max_y) * 0.5 - center.y).abs() < 1e-6);
        assert!(((max_x - min_x) - 60.0).abs() < 1e-6);
        assert!(((max_y - min_y) - 30.0).abs() < 1e-6);

        // Triangle from center + Shift (equilateral): bounding box centered at `center`
        let (ts, te) = ShapeGenerator::resolve_endpoints(
            center,
            drag,
            ShapeToolVariant::Triangle,
            true,
            true,
        );
        let tri_bounds = Rect2D::from_points(ts, te);
        assert!((tri_bounds.center().x - center.x).abs() < 1e-6);
        assert!((tri_bounds.center().y - center.y).abs() < 1e-6);
        assert!(
            (tri_bounds.height() - tri_bounds.width() * ShapeGenerator::EQUILATERAL_HEIGHT_FACTOR)
                .abs()
                < 1e-6
        );

        // Line from center + Shift: midpoint stays at `center` and direction is 45° multiple
        let (ls, le) = ShapeGenerator::resolve_endpoints(
            center,
            Point2::new(140.0, 90.0),
            ShapeToolVariant::Line,
            true,
            true,
        );
        assert!(((ls.x + le.x) * 0.5 - center.x).abs() < 1e-6);
        assert!(((ls.y + le.y) * 0.5 - center.y).abs() < 1e-6);
        assert!((ls.y - le.y).abs() < 1e-6, "near-horizontal line snaps to 0°");
    }

    #[test]
    fn test_free_transform_10_handles_and_limits() {
        let mut tf = FreeTransformState::new(Rect2D::from_ltwh(100.0, 100.0, 200.0, 100.0));
        assert_eq!(FreeTransformHandle::ALL.len(), 10);

        // Hit-test every single handle
        let rot_dist = tf.rotation_handle_distance(1.0);
        for handle in FreeTransformHandle::ALL {
            let pos = tf.handle_position(handle, Some(rot_dist));
            let hit = tf.hit_test(pos, 1.0);
            assert_eq!(hit, Some(handle), "failed hit test for {handle:?}");
        }

        // Translate drag
        tf.begin_drag_with_handle(FreeTransformHandle::Translate, Point2::new(200.0, 150.0));
        tf.update_drag(Point2::new(230.0, 170.0), false);
        tf.end_drag();
        assert!((tf.translation.x - 130.0).abs() < 1e-6);
        assert!((tf.translation.y - 120.0).abs() < 1e-6);

        // Scale drag & clamp to [0.02, 64.0]
        let br = tf.handle_position(FreeTransformHandle::BottomRight, None);
        tf.begin_drag_with_handle(FreeTransformHandle::BottomRight, br);
        tf.update_drag(Point2::new(50000.0, 50000.0), false);
        assert_eq!(tf.scale_x, FreeTransformState::MAX_SCALE);
        assert_eq!(tf.scale_y, FreeTransformState::MAX_SCALE);
        tf.update_drag(Point2::new(130.001, 120.001), false);
        assert_eq!(tf.scale_x, FreeTransformState::MIN_SCALE);
        assert_eq!(tf.scale_y, FreeTransformState::MIN_SCALE);
        tf.end_drag();

        // Rotation with Shift 15° snap
        tf.reset();
        let rot_pos = tf.handle_position(FreeTransformHandle::Rotation, Some(rot_dist));
        tf.begin_drag_with_handle(FreeTransformHandle::Rotation, rot_pos);
        // Move to right side (~90 degrees)
        tf.update_drag(Point2::new(300.0, 150.0), true);
        tf.end_drag();
        let params = tf.export_params();
        assert!(params.board_to_source_mat4.is_some());
        assert!((tf.rotation - PI / 2.0).abs() < 1e-6);

        tf.reset();
        assert_eq!(tf.scale_x, 1.0);
        assert_eq!(tf.rotation, 0.0);
    }
}
