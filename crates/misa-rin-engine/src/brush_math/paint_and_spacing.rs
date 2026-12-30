use super::MIN_DISTANCE_SPACING;

// ============================================================================
// 2. Stroke Painting Mode & Single-Stroke Alpha-Darken Wash Compositing
// ============================================================================

/// Painting compositing mode for dab accumulation:
/// - `Wash`: accumulates into a per-stroke temporary alpha buffer capped by running opacity.
/// - `BuildUp`: composites each dab incrementally onto the destination surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokePaintMode {
    Wash = 0,
    BuildUp = 1,
}

impl StrokePaintMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::BuildUp,
            _ => Self::Wash,
        }
    }
}

/// Exponentially smoothed running opacity ceiling used across overlapping dabs in Wash mode.
/// Rises immediately on heavier strokes and decays smoothly when pressure eases off.
#[inline]
pub fn update_average_opacity(avg_opacity: f32, dab_opacity: f32) -> f32 {
    if avg_opacity < dab_opacity {
        dab_opacity
    } else {
        0.1 * dab_opacity + 0.9 * avg_opacity
    }
}

/// Computes the next temporary stroke-layer alpha in `[0.0, 1.0]` for Wash mode using a
/// Porter-Duff / weighted-opacity-cap alpha-darken model (smooth `creamy` or sharp `hard` flow).
#[inline(always)]
pub fn alpha_darken_wash_alpha(
    dst_alpha: f32,
    msk_alpha: f32,
    opacity_in: f32,
    flow_in: f32,
    avg_opacity_in: f32,
    creamy: bool,
) -> f32 {
    let msk = msk_alpha.clamp(0.0, 1.0);
    if msk <= 0.0 {
        return dst_alpha;
    }
    let flow = flow_in.clamp(0.0, 1.0);

    let (eff_opacity, eff_cap, low_flow_base) = if creamy {
        (
            opacity_in.clamp(0.0, 1.0),
            avg_opacity_in.clamp(0.0, 1.0),
            dst_alpha,
        )
    } else {
        let op = (flow * opacity_in).clamp(0.0, 1.0);
        let cap = (flow * avg_opacity_in).clamp(0.0, 1.0);
        let contrib = msk * op;
        let union = contrib + dst_alpha * (1.0 - contrib);
        (op, cap, union)
    };

    let target_full_flow = if eff_cap > eff_opacity {
        if eff_cap > dst_alpha && eff_cap > 1e-6 {
            let src_a = msk * eff_opacity;
            src_a + (eff_cap - src_a) * (dst_alpha / eff_cap)
        } else {
            dst_alpha
        }
    } else if eff_opacity > dst_alpha {
        dst_alpha + (eff_opacity - dst_alpha) * msk
    } else {
        dst_alpha
    };

    let blended = if flow >= 1.0 - 1e-6 {
        target_full_flow
    } else {
        low_flow_base + flow * (target_full_flow - low_flow_base)
    };
    blended.clamp(0.0, 1.0)
}

// ============================================================================
// 3. Adaptive Square-Root Spacing & Anisotropic Directional Stepping
// ============================================================================

/// Square-root adaptive spacing law: linear below 1 px diameter and proportional to `sqrt(d)` above.
#[inline]
pub fn calc_auto_spacing(diameter: f32, coeff: f32) -> f32 {
    let c = coeff.max(0.01);
    let d = diameter.abs();
    c * if d < 1.0 { d } else { d.sqrt() }
}

/// Compute 2D dab spacing `(sx, sy)` in pixels, each floored at `MIN_DISTANCE_SPACING (0.5 px)`.
#[inline]
pub fn effective_spacing_2d(
    dab_width: f32,
    dab_height: f32,
    use_auto_spacing: bool,
    auto_spacing_coeff: f32,
    manual_spacing: f32,
    isotropic_spacing: bool,
    extra_scale: f32,
) -> (f32, f32) {
    let scale = if extra_scale.is_finite() && extra_scale > 0.0 {
        extra_scale
    } else {
        1.0
    };
    let manual = if manual_spacing.is_finite() {
        manual_spacing.clamp(0.02, 10.0)
    } else {
        0.1
    };
    let (sx, sy) = if isotropic_spacing {
        let major = dab_width.abs().max(dab_height.abs());
        let s = if use_auto_spacing {
            calc_auto_spacing(major, auto_spacing_coeff)
        } else {
            major * manual
        };
        (s * scale, s * scale)
    } else if use_auto_spacing {
        (
            calc_auto_spacing(dab_width, auto_spacing_coeff) * scale,
            calc_auto_spacing(dab_height, auto_spacing_coeff) * scale,
        )
    } else {
        (
            dab_width.abs() * manual * scale,
            dab_height.abs() * manual * scale,
        )
    };
    (sx.max(MIN_DISTANCE_SPACING), sy.max(MIN_DISTANCE_SPACING))
}

/// Scalar step length along stroke direction `(dir_x, dir_y)` projected onto a rotated
/// anisotropic spacing ellipse with semi-axes `(sx, sy)`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn directional_spacing(
    dab_width: f32,
    dab_height: f32,
    use_auto_spacing: bool,
    auto_spacing_coeff: f32,
    manual_spacing: f32,
    isotropic_spacing: bool,
    extra_scale: f32,
    dir_x: f32,
    dir_y: f32,
    rot_sin: f32,
    rot_cos: f32,
) -> f32 {
    let (sx, sy) = effective_spacing_2d(
        dab_width,
        dab_height,
        use_auto_spacing,
        auto_spacing_coeff,
        manual_spacing,
        isotropic_spacing,
        extra_scale,
    );
    if isotropic_spacing || (sx - sy).abs() <= 1e-4 {
        return sx;
    }
    let len = dir_x.hypot(dir_y);
    if !len.is_finite() || len <= 1e-6 {
        return sx.min(sy);
    }
    let ux = dir_x / len;
    let uy = dir_y / len;
    // Rotate unit movement vector into dab local coordinates.
    let lx = ux * rot_cos + uy * rot_sin;
    let ly = -ux * rot_sin + uy * rot_cos;
    let inv_step = (lx / sx).hypot(ly / sy);
    if inv_step > 1e-6 && inv_step.is_finite() {
        (1.0 / inv_step).max(MIN_DISTANCE_SPACING)
    } else {
        sx.min(sy)
    }
}

