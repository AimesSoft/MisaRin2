use std::f64::consts::PI;

// ============================================================================
// 4. Analytical Elliptical / Star-Sector Tip Coverage Mask
// ============================================================================

/// Analytical brush tip coverage generator for elliptical and star-symmetric shapes.
///
/// - Outer boundary is the ellipse `(x / rx)^2 + (y / ry)^2 = 1` where `rx = diameter / 2`
///   and `ry = diameter * ratio / 2`.
/// - Inner solid plateau ratios are `(hfade * softness, vfade * softness)` in `[0, 1]`.
/// - When `hfade == 0.0 && vfade == 0.0` (fully soft airbrush / Gaussian-like tip), the inner
///   plateau collapses smoothly to a single peak at the center (`coverage(0, 0) = 1.0`) and
///   decays via a C¹ cubic Hermite falloff to `0.0` at the outer boundary, never producing
///   `NaN` or collapsing to zero at any diameter.
/// - Small tips (`< 10 px` or `< 1 px`) automatically enable 3×3 or 6×6 subpixel supersampling
///   when `antialias_edges` is set. For hard, axis-aligned tips narrower than one pixel,
///   integrate the ellipse area to avoid visible steps as the center crosses a grid line.
#[derive(Clone, Copy, Debug)]
pub struct EllipticalTipMask {
    pub effective_w: f32,
    pub effective_h: f32,
    inv_rx: f32,
    inv_ry: f32,
    inner_ratio_x: f32,
    inner_ratio_y: f32,
    aa_edge_width: f32,
    pub spikes: u32,
    half_sector_angle: f32,
    pub antialias_edges: bool,
    pub supersample: u32,
    empty: bool,
}

impl EllipticalTipMask {
    #[inline]
    pub fn new(
        diameter: f32,
        ratio: f32,
        hfade: f32,
        vfade: f32,
        softness: f32,
        spikes: u32,
        antialias_edges: bool,
    ) -> Self {
        let d = if diameter.is_finite() && diameter > 0.0 {
            diameter
        } else {
            0.0
        };
        let r = if ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let empty = d <= 0.0 || r <= 0.0;
        let eff_w = d;
        let eff_h = d * r;
        let inv_rx = if eff_w > 1e-6 { 2.0 / eff_w } else { 0.0 };
        let inv_ry = if eff_h > 1e-6 { 2.0 / eff_h } else { 0.0 };

        let hf = if hfade.is_finite() {
            hfade.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let vf = if vfade.is_finite() {
            vfade.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let soft = if softness.is_finite() {
            softness.clamp(0.01, 1.0)
        } else {
            1.0
        };

        let inner_ratio_x = (hf * soft).clamp(0.0, 1.0);
        let inner_ratio_y = (vf * soft).clamp(0.0, 1.0);

        let sp = spikes.max(2);
        let half_sector_angle = (PI / (sp as f64)) as f32;

        let supersample = if antialias_edges && (eff_w < 10.0 || eff_h < 10.0) {
            if eff_w < 1.0 || eff_h < 1.0 {
                6
            } else {
                3
            }
        } else {
            1
        };

        // For non-supersampled tips with antialiasing enabled, reserve a 1-pixel smooth edge
        // transition in normalized radial units so hard tips still anti-alias cleanly.
        let aa_edge_width = if antialias_edges && supersample == 1 {
            let min_radius = (eff_w.min(eff_h) * 0.5).max(1e-4);
            (1.0 / min_radius).clamp(0.0, 0.5)
        } else {
            0.0
        };

        Self {
            effective_w: eff_w,
            effective_h: eff_h,
            inv_rx,
            inv_ry,
            inner_ratio_x,
            inner_ratio_y,
            aa_edge_width,
            spikes: sp,
            half_sector_angle,
            antialias_edges,
            supersample,
            empty,
        }
    }

    #[inline(always)]
    fn fold_star_sector(&self, x: f32, y: f32) -> (f32, f32) {
        if self.spikes <= 2 {
            return (x, y);
        }
        let sector = 2.0 * self.half_sector_angle;
        let angle = y.atan2(x);
        let k = (angle / sector).round();
        let folded = angle - k * sector;
        let dist = x.hypot(y);
        (dist * folded.cos(), dist * folded.sin())
    }

    /// Evaluate analytical coverage in `[0.0, 1.0]` at local tip coordinates `(x, y)`.
    #[inline(always)]
    pub fn coverage_at_point(&self, x: f32, y: f32) -> f32 {
        if self.empty {
            return 0.0;
        }
        let (xr, yr) = self.fold_star_sector(x, y);
        let nx = xr * self.inv_rx;
        let ny = yr * self.inv_ry;
        let r2 = nx * nx + ny * ny;
        if r2 >= 1.0 {
            return 0.0;
        }
        if r2 <= 1e-12 {
            return 1.0;
        }
        let r = r2.sqrt();

        // Compute normalized inner plateau radius along the ray through (nx, ny).
        // With a hard tip the edge ramp clamps the plateau below any
        // rounding error in the directional radius. Keep the same ramp
        // calculation, including its exact floating-point endpoints.
        let mut r_inner = if self.inner_ratio_x == 1.0
            && self.inner_ratio_y == 1.0
            && self.aa_edge_width > 16.0 * f32::EPSILON
        {
            1.0
        } else if self.inner_ratio_x <= 1e-5 && self.inner_ratio_y <= 1e-5 {
            0.0
        } else {
            let cx = self.inner_ratio_x.max(1e-4);
            let cy = self.inner_ratio_y.max(1e-4);
            // Ray unit vector in normalized ellipse space: (ux, uy) = (nx / r, ny / r).
            // Inner ellipse boundary along ray: (r_in * ux / cx)^2 + (r_in * uy / cy)^2 = 1.
            let inv_r_in = ((nx / cx).hypot(ny / cy)) / r;
            if inv_r_in.is_finite() && inv_r_in > 1e-6 {
                (1.0 / inv_r_in).min(1.0)
            } else {
                1.0
            }
        };

        // Ensure at least a 1-pixel anti-aliased edge ramp for hard tips when AA is enabled.
        if self.aa_edge_width > 0.0 {
            let max_plateau = (1.0 - self.aa_edge_width).max(0.0);
            if r_inner > max_plateau {
                r_inner = max_plateau;
            }
        }

        if r <= r_inner {
            return 1.0;
        }
        let span = 1.0 - r_inner;
        if span <= 1e-6 {
            return 0.0;
        }
        let t = ((r - r_inner) / span).clamp(0.0, 1.0);
        // C¹ cubic Hermite smoothstep falloff: 1 at t=0, 0 at t=1, zero slope at both ends.
        let smooth = t * t * (3.0 - 2.0 * t);
        (1.0 - smooth).clamp(0.0, 1.0)
    }

    // Hard, unrotated ellipses have binary subpixel coverage. Reuse the
    // squared x projection across rows, retaining the original sample grid
    // and the general calculation within rounding distance of the edge.
    #[inline]
    fn hard_grid<const N: usize>(&self, dx: f32, dy: f32) -> f32 {
        if dx.abs() > self.effective_w * 0.5 + 0.5 || dy.abs() > self.effective_h * 0.5 + 0.5 {
            return 0.0;
        }
        let inv = 1.0 / N as f32;
        let x0 = dx - 0.5 + 0.5 * inv;
        let y0 = dy - 0.5 + 0.5 * inv;
        let xs: [f32; N] = std::array::from_fn(|i| {
            let nx = (x0 + i as f32 * inv) * self.inv_rx;
            nx * nx
        });
        const INTERIOR: f32 = 1.0 - 16.0 * f32::EPSILON;
        if N == 3 {
            // A convex ellipse covers the grid if it covers all four corners.
            let xx = xs[0].max(xs[N - 1]);
            let ny = y0.abs().max((y0 + (N - 1) as f32 * inv).abs()) * self.inv_ry;
            if xx + ny * ny < INTERIOR {
                return 1.0;
            }
        }
        let mut count = 0;
        let mut boundary = false;
        for j in 0..N {
            let ny = (y0 + j as f32 * inv) * self.inv_ry;
            let yy = ny * ny;
            for xx in xs {
                let r2 = xx + yy;
                count += (r2 < 1.0) as u32;
                boundary |= r2 > INTERIOR && r2 < 1.0;
            }
        }
        // Keep the hot loop vectorizable. Only re-evaluate the original
        // point samples if rounding could have changed the coverage.
        if boundary {
            let mut result = 0.0;
            for j in 0..N {
                for i in 0..N {
                    result += self.coverage_at_point(x0 + i as f32 * inv, y0 + j as f32 * inv);
                }
            }
            return result / (N * N) as f32;
        }
        count as f32 / (N * N) as f32
    }

    // The footprint is narrower than one pixel on both axes. After
    // reflecting the center into the first quadrant only the two nearer
    // pixel edges can clip its normalized disk. Each edge removes a
    // circular segment. Account for their intersection once.
    #[inline]
    fn subpixel_area(&self, dx: f32, dy: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI};

        let x = (dx.abs() - 0.5) * self.inv_rx;
        let y = (dy.abs() - 0.5) * self.inv_ry;
        if x >= 1.0 || y >= 1.0 {
            return 0.0;
        }
        #[inline]
        fn segment(d: f32) -> f32 {
            if d >= 1.0 {
                0.0
            } else {
                d.acos() - d * (1.0 - d * d).sqrt()
            }
        }
        let a = segment(x.abs());
        let b = segment(y.abs());
        let corner = if x * x + y * y < 1.0 {
            0.5 * (a + b - FRAC_PI_2) + (x * y).abs()
        } else {
            0.0
        };
        let unit_area = match (x < 0.0, y < 0.0) {
            (true, true) => PI - a - b + corner,
            (true, false) => b - corner,
            (false, true) => a - corner,
            (false, false) => corner,
        };
        unit_area.clamp(0.0, PI) * (self.effective_w * self.effective_h * 0.25)
    }

    /// Evaluate pixel coverage using the exact subpixel area or the configured sample grid.
    #[inline(always)]
    pub fn pixel_coverage(&self, dx: f32, dy: f32, rot_sin: f32, rot_cos: f32) -> f32 {
        if self.empty {
            return 0.0;
        }
        if self.supersample == 1 {
            let mx = rot_cos * dx - rot_sin * dy;
            let my = rot_sin * dx + rot_cos * dy;
            return self.coverage_at_point(mx, my);
        }
        let ss = self.supersample;
        if rot_sin == 0.0
            && rot_cos == 1.0
            && self.spikes == 2
            && self.inner_ratio_x == 1.0
            && self.inner_ratio_y == 1.0
            && self.inv_rx > 0.0
            && self.inv_ry > 0.0
        {
            if ss == 3 {
                return self.hard_grid::<3>(dx, dy);
            }
            if ss == 6 {
                if self.effective_w < 1.0 {
                    return self.subpixel_area(dx, dy);
                }
                return self.hard_grid::<6>(dx, dy);
            }
        }
        let inv_ss = 1.0 / (ss as f32);
        let base_x = dx - 0.5 + 0.5 * inv_ss;
        let base_y = dy - 0.5 + 0.5 * inv_ss;
        let mut acc = 0.0f32;
        for sy in 0..ss {
            let y_off = base_y + (sy as f32) * inv_ss;
            for sx in 0..ss {
                let x_off = base_x + (sx as f32) * inv_ss;
                let mx = rot_cos * x_off - rot_sin * y_off;
                let my = rot_sin * x_off + rot_cos * y_off;
                acc += self.coverage_at_point(mx, my);
            }
        }
        (acc / ((ss * ss) as f32)).clamp(0.0, 1.0)
    }
}

/// Deterministic fast 2D integer hash returning a uniform value in `[0.0, 1.0)`.
#[inline(always)]
pub fn pixel_rand01(x: u32, y: u32, seed: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Apply per-pixel `randomness` attenuation and stochastic `density` dropout to mask coverage.
#[inline(always)]
pub fn apply_randomness_and_density(
    cov: f32,
    randomness: f32,
    density: f32,
    x: u32,
    y: u32,
    seed: u32,
) -> f32 {
    if cov <= 0.0 {
        return 0.0;
    }
    let mut out = cov;
    if randomness > 1e-6 {
        let r = pixel_rand01(x, y, seed);
        out *= (1.0 - randomness) + randomness * r;
    }
    if density < 1.0 - 1e-6 && out > 0.0 {
        let r = pixel_rand01(x, y, seed ^ 0x51F1_5EAB);
        if !(density >= r) {
            return 0.0;
        }
    }
    out.clamp(0.0, 1.0)
}

