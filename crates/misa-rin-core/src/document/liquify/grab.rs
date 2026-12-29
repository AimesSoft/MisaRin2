//! A grab is one continuous deformation from contact to the current pointer.
//! Only the endpoint changes during the gesture, never its source pixels.
use super::{Deformation, Field, LiveDocument, Point2, TILE, Vec2};

struct Pull {
    origin: Vec2,
    axis: Vec2,
    distance: f32,
    radius: f32,
}

impl Pull {
    fn new(origin: Point2, target: Point2, radius: f64) -> Option<Self> {
        let origin = Vec2::new(origin.x as f32, origin.y as f32);
        let target = Vec2::new(target.x as f32, target.y as f32);
        let delta = target - origin;
        let distance = delta.length();
        if !radius.is_finite() || !distance.is_finite() || distance < 0.0001 {
            return None;
        }
        // Let the shoulders widen on a long pull, so the stretched part
        // stays connected instead of becoming a narrow streak.
        let r = radius.clamp(4.0, 250.0) as f32;
        Some(Self {
            origin,
            axis: delta / distance,
            distance,
            radius: r.hypot(0.27 * (distance - r).max(0.0)),
        })
    }

    /// Inverse displacement on a line parallel to the drag. The grabbed
    /// point follows the pointer exactly. The two ends of the support stay
    /// fixed, with zero slope at both joins and at the grabbed point.
    #[inline]
    fn displacement(&self, pos: Vec2) -> Vec2 {
        let local = pos - self.origin;
        let across = self.axis.perp_dot(local) / self.radius;
        let f = 1.0 - across * across;
        if f <= 0.0 {
            return Vec2::ZERO;
        }
        let travel = self.distance * f * f;
        let half = self.radius * f.sqrt();
        let along = local.dot(self.axis) - travel;
        // The trailing part gains the entire distance travelled. Its
        // maximum displacement gradient is travel / (travel + .55 * half)
        // < 1, so even a pull far beyond the circle cannot fold the image.
        let span = if along < 0.0 { half + travel } else { half };
        if along.abs() >= span {
            return Vec2::ZERO;
        }
        let t = along.abs() / span;
        let edge = 0.45 * half / span;
        let weight = if t < edge {
            1.0 - t * t / (2.0 * edge * (1.0 - edge))
        } else if t > 1.0 - edge {
            (1.0 - t) * (1.0 - t) / (2.0 * edge * (1.0 - edge))
        } else {
            (1.0 - t - 0.5 * edge) / (1.0 - edge)
        };
        -self.axis * (travel * weight)
    }
}

impl Deformation for Pull {
    #[inline]
    fn transform(&self, field: &Field, pos: Vec2, prior: Vec2) -> Vec2 {
        field.advect(pos, prior, self.displacement(pos))
    }

    fn bands(&self, bounds @ [left, top, right, bottom]: [usize; 4]) -> Vec<[usize; 4]> {
        if (right - left) * (bottom - top) <= 4 * TILE * TILE {
            return vec![bounds];
        }
        // Long diagonal pulls touch only a fraction of their bounding box.
        // Project each tile onto the two drag axes and reject it only if the
        // entire tile lies outside the maximum reach of that transverse slice.
        let mut bands = Vec::with_capacity((bottom - top).div_ceil(TILE) + 1);
        let extent = 0.5 * TILE as f32 * (self.axis.x.abs() + self.axis.y.abs());
        for ty in top / TILE..bottom.div_ceil(TILE) {
            let y = ty * TILE;
            let mut lo = right;
            let mut hi = left;
            for tx in left / TILE..right.div_ceil(TILE) {
                let x = tx * TILE;
                let local = Vec2::new((x + TILE / 2) as f32, (y + TILE / 2) as f32) - self.origin;
                let near = (self.axis.perp_dot(local).abs() - extent).max(0.0) / self.radius;
                if near >= 1.0 {
                    continue;
                }
                let f = 1.0 - near * near;
                let axial = self.axis.dot(local);
                let reach = self.radius * f.sqrt() + extent;
                if axial >= -reach && axial <= reach + self.distance * f * f {
                    lo = lo.min(x);
                    hi = hi.max(x + TILE);
                }
            }
            if lo < hi {
                bands.push([
                    lo.max(left),
                    y.max(top),
                    hi.min(right),
                    (y + TILE).min(bottom),
                ]);
            }
        }
        bands
    }
}

impl LiveDocument {
    pub(crate) fn apply_grab(
        &mut self,
        layer_id: &str,
        origin: Point2,
        target: Point2,
        radius: f64,
        has_symmetry: bool,
    ) -> bool {
        let Some(pull) = Pull::new(origin, target, radius) else {
            return false;
        };
        let end = Vec2::new(target.x as f32, target.y as f32);
        self.render_deformation(
            layer_id,
            [
                pull.origin.min(end) - pull.radius,
                pull.origin.max(end) + pull.radius,
            ],
            has_symmetry,
            false,
            0,
            pull,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_motion_or_invalid_input_has_no_deformation() {
        let p = Point2::new(42.0, 50.0);
        assert!(Pull::new(p, p, 43.0).is_none());
        assert!(Pull::new(p, Point2::new(f64::NAN, 0.0), 43.0).is_none());
        assert!(Pull::new(p, Point2::ZERO, f64::INFINITY).is_none());
    }

    #[test]
    fn center_is_pinned_and_inverse_map_never_folds() {
        for (distance, radius) in [(0.25, 4.0), (38.0, 43.0), (900.0, 4.0), (2500.0, 250.0)] {
            let end = Point2::new(distance, 0.0);
            let pull = Pull::new(Point2::ZERO, end, radius).unwrap();
            let at = Vec2::new(distance as f32, 0.0);
            assert_eq!(at + pull.displacement(at), Vec2::ZERO);
            for offset in [0.0, 0.25, 0.5, 0.9, 1.0] {
                let y = pull.radius * offset;
                let mut previous = f32::NEG_INFINITY;
                for k in 0..=2048 {
                    let x = -pull.radius + (2.0 * pull.radius + pull.distance) * k as f32 / 2048.0;
                    let pos = Vec2::new(x, y);
                    let from = pos + pull.displacement(pos);
                    assert_eq!(from.y, y);
                    assert!(from.x > previous, "fold at {pos} on a {distance}px pull");
                    previous = from.x;
                }
            }
        }
    }

    #[test]
    fn grab_obeys_layer_locks_and_soft_selection_coverage() {
        let mut doc = LiveDocument::new("grab-locks", 24, 2, 0);
        let id = doc.selected_layer_id.clone();
        let layer = doc.selected_layer_mut().unwrap();
        for row in layer.pixels_mut().chunks_exact_mut(24) {
            row[..10].fill(0xffff_0000);
            row[10..].fill(0x8000_00ff);
            row[14] = 0;
        }
        layer.locked = true;
        let origin = Point2::new(6.0, 0.0);
        let target = Point2::new(12.0, 0.0);
        assert!(!doc.apply_grab(&id, origin, target, 20., false));
        let layer = doc.selected_layer_mut().unwrap();
        layer.locked = false;
        layer.alpha_lock = true;
        let mut selection = vec![0; 48];
        selection[11] = 128;
        selection[12..15].fill(255);
        doc.set_selection_mask_owned(Some(selection));
        assert!(doc.apply_grab(&id, origin, target, 20., false));
        let pixels = &doc.selected_layer().unwrap().pixels;
        assert_eq!(pixels[10], 0x8000_00ff);
        assert_eq!(pixels[11], 0x8080_007f);
        assert_eq!(pixels[12], 0x80ff_0000);
        assert_eq!(pixels[14], 0);
        assert_eq!(pixels[24 + 12], 0x8000_00ff);
    }

    #[test]
    fn cropped_bands_cover_every_moved_pixel_in_both_directions() {
        let [left, top, right, bottom] = [3, 11, 533, 361];
        for ((x0, y0), (x1, y1), radius) in [
            ((7.0, 13.0), (524.0, 334.0), 4.0),
            ((512.0, 19.0), (15.0, 357.0), 43.0),
            ((63.5, 348.0), (64.1, 0.0), 65.0),
            ((539.0, 127.0), (-31.0, 128.0), 43.0),
            ((240.0, 320.0), (239.0, -1.0), 250.0),
        ] {
            let pull = Pull::new(Point2::new(x0, y0), Point2::new(x1, y1), radius).unwrap();
            let bands = pull.bands([left, top, right, bottom]);
            assert!(bands.windows(2).all(|pair| pair[0][3] <= pair[1][1]));
            for y in top..bottom {
                let row = bands.iter().find(|&&[_, t, _, b]| t <= y && y < b);
                for x in left..right {
                    if pull.displacement(Vec2::new(x as f32, y as f32)) != Vec2::ZERO {
                        assert!(
                            row.is_some_and(|&[l, _, r, _]| l <= x && x < r),
                            "missing pixel ({x}, {y}) on ({x0}, {y0}) → ({x1}, {y1})"
                        );
                    }
                }
            }
        }
    }
}
