use spade::Point2;

pub(super) const EPSILON: f64 = 1e-7;

#[derive(Clone, Copy, Debug)]
pub(super) struct P2 {
    pub(super) x: f64,
    pub(super) y: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct P3 {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) z: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Shape2D {
    pub(super) outer: Vec<P2>,
    pub(super) holes: Vec<Vec<P2>>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds2D {
    pub(super) min: P2,
    pub(super) max: P2,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds3D {
    pub(super) min: P3,
    pub(super) max: P3,
}


pub(super) fn compute_bounds3(positions: &[f32]) -> Bounds3D {
    if positions.len() < 3 {
        return Bounds3D {
            min: p3_zero(),
            max: p3_zero(),
        };
    }
    let mut min = P3 {
        x: f64::MAX,
        y: f64::MAX,
        z: f64::MAX,
    };
    let mut max = P3 {
        x: f64::MIN,
        y: f64::MIN,
        z: f64::MIN,
    };
    for vertex in positions.chunks_exact(3) {
        min.x = min.x.min(vertex[0] as f64);
        min.y = min.y.min(vertex[1] as f64);
        min.z = min.z.min(vertex[2] as f64);
        max.x = max.x.max(vertex[0] as f64);
        max.y = max.y.max(vertex[1] as f64);
        max.z = max.z.max(vertex[2] as f64);
    }
    Bounds3D { min, max }
}

pub(super) fn shapes_bounds(shapes: &[Shape2D]) -> Bounds2D {
    let mut min = P2 {
        x: f64::MAX,
        y: f64::MAX,
    };
    let mut max = P2 {
        x: f64::MIN,
        y: f64::MIN,
    };
    for shape in shapes {
        for point in shape
            .outer
            .iter()
            .chain(shape.holes.iter().flat_map(|hole| hole.iter()))
        {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
        }
    }
    if min.x == f64::MAX {
        min = p2_zero();
        max = p2_zero();
    }
    Bounds2D { min, max }
}

pub(super) fn p2_zero() -> P2 {
    P2 { x: 0.0, y: 0.0 }
}

pub(super) fn p3_zero() -> P3 {
    P3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    }
}

pub(super) fn bounds_center(bounds: Bounds2D) -> P2 {
    P2 {
        x: (bounds.min.x + bounds.max.x) * 0.5,
        y: (bounds.min.y + bounds.max.y) * 0.5,
    }
}

pub(super) fn point_in_polygon(point: P2, polygon: &[P2]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let pi = polygon[i];
        let pj = polygon[j];
        let dy = pj.y - pi.y;
        if ((pi.y > point.y) != (pj.y > point.y))
            && dy.abs() > EPSILON
            && point.x < (pj.x - pi.x) * (point.y - pi.y) / dy + pi.x
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub(super) fn point_in_triangle(p: P2, a: P2, b: P2, c: P2) -> bool {
    let area = cross(a, b, c).abs();
    let a1 = cross(p, a, b).abs();
    let a2 = cross(p, b, c).abs();
    let a3 = cross(p, c, a).abs();
    (a1 + a2 + a3 - area).abs() <= 1e-5
}

pub(super) fn polygon_area(points: &[P2]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area * 0.5
}

pub(super) fn ensure_orientation(points: &mut [P2], ccw: bool) {
    let area = polygon_area(points);
    if (ccw && area < 0.0) || (!ccw && area > 0.0) {
        points.reverse();
    }
}

pub(super) fn contour_probe_point(points: &[P2]) -> P2 {
    points.first().copied().unwrap_or_else(p2_zero)
}

pub(super) fn quadratic_point(a: P2, b: P2, c: P2, t: f64) -> P2 {
    let mt = 1.0 - t;
    P2 {
        x: mt * mt * a.x + 2.0 * mt * t * b.x + t * t * c.x,
        y: mt * mt * a.y + 2.0 * mt * t * b.y + t * t * c.y,
    }
}

pub(super) fn cubic_point(a: P2, b: P2, c: P2, d: P2, t: f64) -> P2 {
    let mt = 1.0 - t;
    P2 {
        x: mt * mt * mt * a.x + 3.0 * mt * mt * t * b.x + 3.0 * mt * t * t * c.x + t * t * t * d.x,
        y: mt * mt * mt * a.y + 3.0 * mt * mt * t * b.y + 3.0 * mt * t * t * c.y + t * t * t * d.y,
    }
}

pub(super) fn p2_from_point(point: Point2<f64>) -> P2 {
    P2 {
        x: point.x,
        y: point.y,
    }
}

pub(super) fn cross(a: P2, b: P2, c: P2) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

pub(super) fn cross3(a: P3, b: P3) -> P3 {
    P3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

pub(super) fn sub3(a: P3, b: P3) -> P3 {
    P3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

pub(super) fn normalize(point: P2) -> P2 {
    let len = (point.x * point.x + point.y * point.y).sqrt();
    if len <= EPSILON {
        P2 { x: 0.0, y: 0.0 }
    } else {
        P2 {
            x: point.x / len,
            y: point.y / len,
        }
    }
}

pub(super) fn normalize3(point: P3) -> P3 {
    let len = (point.x * point.x + point.y * point.y + point.z * point.z).sqrt();
    if len <= EPSILON {
        P3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        }
    } else {
        P3 {
            x: point.x / len,
            y: point.y / len,
            z: point.z / len,
        }
    }
}

pub(super) fn outward_normal(edge: P2, ccw: bool) -> P2 {
    if ccw {
        P2 {
            x: edge.y,
            y: -edge.x,
        }
    } else {
        P2 {
            x: -edge.y,
            y: edge.x,
        }
    }
}

pub(super) fn distance2(a: P2, b: P2) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}
