//! 透视辅助线与吸附、曲线钢笔、形状生成器与自由变换 10 手柄控制器。
//!
//! 1:1 移植自原 Flutter 项目：
//! - `lib/canvas/perspective_guide.dart`
//! - `lib/app/widgets/painting_board_perspective.dart`
//! - `lib/app/widgets/painting_board_interactions_layer_curve.dart`
//! - `lib/app/widgets/painting_board_shapes.dart`
//! - `lib/app/widgets/painting_board_layer_transform.dart`
//! - `lib/app/widgets/painting_board_layer_transform_models.dart`

mod curve_pen;
mod free_transform;
mod perspective;
mod shapes;
#[cfg(test)]
mod tests;

pub use curve_pen::{
    CurveControlPoint, CurveInterpolationMode, CurvePenPath, CurveSampledPoint,
};
pub use free_transform::{
    Affine2D, FreeTransformHandle, FreeTransformParams, FreeTransformState,
};
pub use perspective::{
    GuideLineSegment, PerspectiveGuide, PerspectiveGuideMode, PerspectiveHandle,
    PerspectiveSnapResult,
};
pub use shapes::{Rect2D, ShapeGenerator, ShapeToolVariant};
