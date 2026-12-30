use crate::stroke_dynamics::Point2;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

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
