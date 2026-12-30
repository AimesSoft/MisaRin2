use crate::stroke_dynamics::Point2;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use super::shapes::Rect2D;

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
