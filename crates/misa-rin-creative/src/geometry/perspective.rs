use crate::stroke_dynamics::Point2;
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
