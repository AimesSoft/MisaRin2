use super::*;
use crate::stroke_dynamics::{CanvasBounds, Point2};
use std::f64::consts::PI;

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
