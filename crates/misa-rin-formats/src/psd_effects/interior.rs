use crate::blend::{blend_argb, blend_atop_rgb};
use crate::rin::CanvasLayerBlendMode;

use super::EffectContext;
use super::field::{
    alpha_bbox, compute_spread_blur_matte, expand_alpha_field, gaussian_blur_f32,
    shift_f32_bilinear, shrink_alpha_field,
};
use super::fill::{
    render_gradient_for_effect, render_pattern_rgba, sample_gradient_color, sample_gradient_opacity,
};


pub(super) fn blend_mode_from_bytes(key: [u8; 4]) -> CanvasLayerBlendMode {
    let s = std::str::from_utf8(&key).unwrap_or("norm");
    CanvasLayerBlendMode::from_psd_key(s)
}

pub(super) fn pack_argb(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Composite a solid-color matte with opacity & blend mode onto `dst` ARGB buffer.
pub(super) fn composite_matte_color_over(
    dst: &mut [u32],
    matte: &[f32],
    rgb: [u8; 3],
    opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 {
        return;
    }
    let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
    for (idx, dst_px) in dst.iter_mut().enumerate() {
        let a_f = (matte[idx] as f64) * opacity;
        if a_f <= 1e-4 {
            continue;
        }
        let a_u8 = (a_f * 255.0).round().clamp(0.0, 255.0) as u32;
        if a_u8 == 0 {
            continue;
        }
        let src_px = (a_u8 << 24) | rgb_bits;
        *dst_px = blend_argb(*dst_px, src_px, mode, idx);
    }
}

/// Blend an interior effect (solid color + matte) atop `body_buf` (preserving `body_buf` alpha!).
fn blend_interior_matte_color_atop(
    body_buf: &mut [u32],
    matte: &[f32],
    rgb: [u8; 3],
    opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 {
        return;
    }
    let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
    for (idx, dst_px) in body_buf.iter_mut().enumerate() {
        let base_a = (*dst_px >> 24) & 0xff;
        if base_a == 0 {
            continue;
        }
        let m = matte[idx] as f64;
        if m <= 1e-4 {
            continue;
        }
        let m_u8 = (m * 255.0).round().clamp(0.0, 255.0) as u32;
        if m_u8 == 0 {
            continue;
        }
        let dr = ((*dst_px >> 16) & 0xff) as f64 / 255.0;
        let dg = ((*dst_px >> 8) & 0xff) as f64 / 255.0;
        let db = (*dst_px & 0xff) as f64 / 255.0;
        let src_px = (m_u8 << 24) | rgb_bits;
        let (rr, rg, rb) = blend_atop_rgb((dr, dg, db), src_px, opacity, 1.0, mode, idx);
        let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
        let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
        *dst_px = (base_a << 24) | (or << 16) | (og << 8) | ob;
    }
}

/// Blend an interior RGBA buffer atop `body_buf` (preserving `body_buf` alpha!).
fn blend_interior_rgba_atop(
    body_buf: &mut [u32],
    src_rgba: &[u8],
    opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 {
        return;
    }
    for (idx, dst_px) in body_buf.iter_mut().enumerate() {
        let base_a = (*dst_px >> 24) & 0xff;
        if base_a == 0 {
            continue;
        }
        let si = idx * 4;
        let sa = src_rgba[si + 3] as u32;
        if sa == 0 {
            continue;
        }
        let src_px = (sa << 24)
            | ((src_rgba[si] as u32) << 16)
            | ((src_rgba[si + 1] as u32) << 8)
            | (src_rgba[si + 2] as u32);
        let dr = ((*dst_px >> 16) & 0xff) as f64 / 255.0;
        let dg = ((*dst_px >> 8) & 0xff) as f64 / 255.0;
        let db = (*dst_px & 0xff) as f64 / 255.0;
        let (rr, rg, rb) = blend_atop_rgb((dr, dg, db), src_px, opacity, 1.0, mode, idx);
        let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
        let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
        *dst_px = (base_a << 24) | (or << 16) | (og << 8) | ob;
    }
}


/// Apply all interior effects (Pattern/Gradient/Color Overlays, Satin, Inner Glow, Inner Shadow, Inner Bevel)
/// onto `body_buf` (which holds the straight-alpha RGB + shape alpha).
///
/// - `blend_interior_as_group` (`infx`):
///   - When `true`: interior effects blend into `body_buf` at full shape alpha BEFORE `fill_opacity`
///     attenuates the combined (body + interior effects) group.
///   - When `false` (default): `body_buf` is attenuated by `fill_opacity` first, then interior effects
///     are blended on top at full opacity (so e.g. Color Overlay remains 100% opaque even when `iOpa == 0`).
pub(crate) fn apply_interior_effects(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    body_buf: &mut [u32],
    shape_alpha: &[f32],
    fill_opacity: f64,
    blend_interior_as_group: bool,
) {
    if !fx.master_switch || !fx.has_interior_effects() {
        return;
    }
    let w = ctx.width;
    let h = ctx.height;
    let bounds = alpha_bbox(shape_alpha, w, h);
    if bounds.0 >= bounds.2 || bounds.1 >= bounds.3 {
        return;
    }

    let pre_scale_body = !blend_interior_as_group && fill_opacity < 1.0 - 1e-4;
    let mut working_buf: Vec<u32> = if pre_scale_body {
        body_buf
            .iter()
            .map(|&px| {
                let a = ((px >> 24) & 0xff) as f64 * fill_opacity;
                let na = a.round().clamp(0.0, 255.0) as u32;
                (na << 24) | (px & 0x00FF_FFFF)
            })
            .collect()
    } else {
        body_buf.to_vec()
    };

    let apply_rgba = |buf: &mut [u32], src_rgba: &[u8], opa: f64, mode: CanvasLayerBlendMode| {
        if pre_scale_body {
            for (idx, dst_px) in buf.iter_mut().enumerate() {
                let sa_shape = shape_alpha[idx] as f64;
                if sa_shape <= 1e-4 {
                    continue;
                }
                let si = idx * 4;
                let a = (src_rgba[si + 3] as f64 / 255.0) * sa_shape * opa;
                let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                if a_u8 == 0 {
                    continue;
                }
                let src_px = (a_u8 << 24)
                    | ((src_rgba[si] as u32) << 16)
                    | ((src_rgba[si + 1] as u32) << 8)
                    | (src_rgba[si + 2] as u32);
                *dst_px = blend_argb(*dst_px, src_px, mode, idx);
            }
        } else {
            blend_interior_rgba_atop(buf, src_rgba, opa, mode);
        }
    };

    let apply_solid =
        |buf: &mut [u32], matte: &[f32], rgb: [u8; 3], opa: f64, mode: CanvasLayerBlendMode| {
            if pre_scale_body {
                let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
                for (idx, dst_px) in buf.iter_mut().enumerate() {
                    let a = (shape_alpha[idx] as f64) * (matte[idx] as f64) * opa;
                    let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                    if a_u8 == 0 {
                        continue;
                    }
                    let src_px = (a_u8 << 24) | rgb_bits;
                    *dst_px = blend_argb(*dst_px, src_px, mode, idx);
                }
            } else {
                blend_interior_matte_color_atop(buf, matte, rgb, opa, mode);
            }
        };

    // 1. Pattern Overlay (patternFill)
    if let Some(ref po) = fx.pattern_overlay {
        if po.enabled && po.opacity > 0.0 {
            if let Some(pat) = ctx
                .psd
                .pattern_by_id(&po.pattern.pattern_id, &po.pattern.pattern_name)
            {
                let (ox, oy) = if po.pattern.linked {
                    if let Some((rx, ry)) = ctx.reference_point {
                        (rx + ctx.pad as f64, ry + ctx.pad as f64)
                    } else {
                        (bounds.0 as f64, bounds.1 as f64)
                    }
                } else {
                    (ctx.pad as f64, ctx.pad as f64)
                };
                if let Some(pat_rgba) = render_pattern_rgba(pat, &po.pattern, w, h, ox, oy, ctx.icc)
                {
                    apply_rgba(
                        &mut working_buf,
                        &pat_rgba,
                        po.opacity,
                        blend_mode_from_bytes(po.blend_mode),
                    );
                }
            }
        }
    }

    // 2. Gradient Overlays (GrFl / gradientFillMulti, bottom-to-top)
    for go in fx.gradient_overlays.iter().rev() {
        if !go.enabled || go.opacity <= 0.0 {
            continue;
        }
        let grad_rgba = render_gradient_for_effect(&go.gradient, w, h, bounds, ctx.icc);
        apply_rgba(
            &mut working_buf,
            &grad_rgba,
            go.opacity,
            blend_mode_from_bytes(go.blend_mode),
        );
    }

    // 3. Color Overlays (SoFi / solidFillMulti, bottom-to-top)
    for co in fx.color_overlays.iter().rev() {
        if !co.enabled || co.opacity <= 0.0 {
            continue;
        }
        let rgb = ctx.convert_rgb(co.color);
        let full_matte = vec![1.0f32; w * h];
        apply_solid(
            &mut working_buf,
            &full_matte,
            rgb,
            co.opacity,
            blend_mode_from_bytes(co.blend_mode),
        );
    }

    // 4. Satin (ChFX)
    if let Some(ref sat) = fx.satin {
        if sat.enabled && sat.opacity > 0.0 {
            let rad = sat.angle.to_radians();
            let dx = -sat.distance * rad.cos();
            let dy = sat.distance * rad.sin();
            let a_pos = shift_f32_bilinear(shape_alpha, w, h, dx, dy, 0.0);
            let a_neg = shift_f32_bilinear(shape_alpha, w, h, -dx, -dy, 0.0);
            let mut diff = vec![0.0f32; w * h];
            for i in 0..diff.len() {
                let d = (a_pos[i] - a_neg[i]).abs();
                diff[i] = if sat.invert { 1.0 - d } else { d };
            }
            let matte = if sat.size > 0.1 {
                gaussian_blur_f32(
                    &diff,
                    w,
                    h,
                    (sat.size as f32) * 0.45,
                    if sat.invert { 1.0 } else { 0.0 },
                )
            } else {
                diff
            };
            let rgb = ctx.convert_rgb(sat.color);
            apply_solid(
                &mut working_buf,
                &matte,
                rgb,
                sat.opacity,
                blend_mode_from_bytes(sat.blend_mode),
            );
        }
    }

    // 5. Inner Glow (IrGl)
    if let Some(ref ig) = fx.inner_glow {
        if ig.enabled && ig.opacity > 0.0 {
            let matte = compute_inner_glow_matte(shape_alpha, w, h, ig);
            let mode = blend_mode_from_bytes(ig.blend_mode);
            if let Some(ref grad) = ig.gradient {
                let mut rgba = vec![0u8; w * h * 4];
                for i in 0..(w * h) {
                    let m = matte[i];
                    if m <= 1e-4 {
                        continue;
                    }
                    let t = (1.0 - m as f64).clamp(0.0, 1.0);
                    let rgb = ctx.convert_rgb(sample_gradient_color(&grad.color_stops, t));
                    let ga = sample_gradient_opacity(&grad.opacity_stops, t);
                    rgba[i * 4] = rgb[0];
                    rgba[i * 4 + 1] = rgb[1];
                    rgba[i * 4 + 2] = rgb[2];
                    rgba[i * 4 + 3] = ((m as f64 * ga) * 255.0).round().clamp(0.0, 255.0) as u8;
                }
                apply_rgba(&mut working_buf, &rgba, ig.opacity, mode);
            } else {
                let rgb = ctx.convert_rgb(ig.color);
                apply_solid(&mut working_buf, &matte, rgb, ig.opacity, mode);
            }
        }
    }

    // 6. Inner Shadows (IrSh / innerShadowMulti, bottom-to-top)
    for is in fx.inner_shadows.iter().rev() {
        if !is.enabled || is.opacity <= 0.0 {
            continue;
        }
        let angle = if is.use_global_light {
            ctx.global_angle()
        } else {
            is.angle
        };
        let rad = angle.to_radians();
        let dx = -is.distance * rad.cos();
        let dy = is.distance * rad.sin();
        // Invert shape alpha (outside=1.0, inside=0.0), shift, apply choke + blur
        let mut inv = vec![0.0f32; w * h];
        for i in 0..inv.len() {
            inv[i] = 1.0 - shape_alpha[i];
        }
        let shifted = shift_f32_bilinear(&inv, w, h, dx, dy, 1.0);
        let matte = compute_spread_blur_matte(&shifted, w, h, is.size, is.choke, 1.0);
        let rgb = ctx.convert_rgb(is.color);
        apply_solid(
            &mut working_buf,
            &matte,
            rgb,
            is.opacity,
            blend_mode_from_bytes(is.blend_mode),
        );
    }

    // 7. Inner Bevel & Emboss (InnerBevel / Emboss / PillowEmboss interior shading)
    if let Some(ref bev) = fx.bevel_emboss {
        if bev.enabled
            && matches!(
                bev.style,
                psd::BevelStyle::InnerBevel
                    | psd::BevelStyle::Emboss
                    | psd::BevelStyle::PillowEmboss
            )
        {
            let (hl_matte, sh_matte) = compute_bevel_mattes(ctx, bev, shape_alpha, true);
            let hl_rgb = ctx.convert_rgb(bev.highlight_color);
            let sh_rgb = ctx.convert_rgb(bev.shadow_color);
            apply_solid(
                &mut working_buf,
                &hl_matte,
                hl_rgb,
                bev.highlight_opacity,
                blend_mode_from_bytes(bev.highlight_mode),
            );
            apply_solid(
                &mut working_buf,
                &sh_matte,
                sh_rgb,
                bev.shadow_opacity,
                blend_mode_from_bytes(bev.shadow_mode),
            );
        }
    }

    body_buf.copy_from_slice(&working_buf);
}

fn compute_inner_glow_matte(
    shape_alpha: &[f32],
    w: usize,
    h: usize,
    ig: &psd::InnerGlowEffect,
) -> Vec<f32> {
    let mut inv = vec![0.0f32; w * h];
    for i in 0..inv.len() {
        inv[i] = 1.0 - shape_alpha[i];
    }
    let raw = if ig.technique_precise && ig.size > 0.05 {
        // Precise uses distance from edge
        let shrunk = shrink_alpha_field(shape_alpha, w, h, ig.size as f32);
        let mut m = vec![0.0f32; w * h];
        for i in 0..m.len() {
            m[i] = (1.0 - shrunk[i]).clamp(0.0, 1.0);
        }
        m
    } else {
        compute_spread_blur_matte(&inv, w, h, ig.size, ig.choke, 1.0)
    };
    let range = (ig.range / 50.0).clamp(0.02, 2.0) as f32;
    let mut out = vec![0.0f32; w * h];
    for i in 0..out.len() {
        let v = if ig.from_center {
            (1.0 - raw[i]).clamp(0.0, 1.0)
        } else {
            raw[i]
        };
        out[i] = (v / range).clamp(0.0, 1.0);
    }
    out
}

pub(super) fn compute_bevel_mattes(
    ctx: &EffectContext<'_>,
    bev: &psd::BevelEmbossEffect,
    shape_alpha: &[f32],
    interior: bool,
) -> (Vec<f32>, Vec<f32>) {
    let w = ctx.width;
    let h = ctx.height;
    let size = (bev.size as f32).max(1.0);

    // Build smooth height map from shape distance / blurred alpha
    let height_map = if interior {
        let mut hmap = gaussian_blur_f32(shape_alpha, w, h, (size * 0.5).max(0.5), 0.0);
        if bev.soften > 0.1 {
            hmap = gaussian_blur_f32(&hmap, w, h, (bev.soften as f32) * 0.5, 0.0);
        }
        hmap
    } else {
        let expanded = expand_alpha_field(shape_alpha, w, h, size);
        let mut hmap = gaussian_blur_f32(&expanded, w, h, (size * 0.5).max(0.5), 0.0);
        if bev.soften > 0.1 {
            hmap = gaussian_blur_f32(&hmap, w, h, (bev.soften as f32) * 0.5, 0.0);
        }
        hmap
    };

    let angle = if bev.use_global_light {
        ctx.global_angle()
    } else {
        bev.angle
    };
    let alt = if bev.use_global_light {
        ctx.global_altitude()
    } else {
        bev.altitude
    };
    let ang_rad = angle.to_radians();
    let alt_rad = alt.clamp(0.0, 90.0).to_radians();
    let lx = (ang_rad.cos() * alt_rad.cos()) as f32;
    let ly = (-ang_rad.sin() * alt_rad.cos()) as f32;
    let lz = alt_rad.sin() as f32;

    let mut dir_sign = match bev.direction {
        psd::BevelDirection::Up => 1.0f32,
        psd::BevelDirection::Down => -1.0f32,
    };
    if bev.style == psd::BevelStyle::PillowEmboss && !interior {
        dir_sign = -dir_sign;
    }
    let depth_scale = ((bev.depth / 100.0) as f32) * size * 0.8 * dir_sign;

    let mut hl = vec![0.0f32; w * h];
    let mut sh = vec![0.0f32; w * h];

    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        let row = y * w;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let gx = (height_map[row + xp] - height_map[row + xm]) * 0.5 * depth_scale;
            let gy = (height_map[yp * w + x] - height_map[ym * w + x]) * 0.5 * depth_scale;
            if gx.abs() < 1e-4 && gy.abs() < 1e-4 {
                continue;
            }
            let inv_len = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
            let nx = -gx * inv_len;
            let ny = -gy * inv_len;
            let nz = inv_len;
            let dot = nx * lx + ny * ly + nz * lz;
            let delta = dot - lz;
            if delta > 0.0 {
                hl[row + x] = (delta / (1.0 - lz).max(0.15)).clamp(0.0, 1.0);
            } else {
                sh[row + x] = (-delta / (1.0 + lz).max(0.15)).clamp(0.0, 1.0);
            }
        }
    }

    (hl, sh)
}

/// Blend all interior effects directly onto `dst` masked by `shape_alpha * opacity`
/// (used when `clbl == false && infx == false`: clipped layers blend onto `dst` first,
/// then the base layer's interior effects apply on top of the clipped composite!).
pub(crate) fn apply_interior_effects_onto_dst(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    dst: &mut [u32],
    shape_alpha: &[f32],
    opacity: f64,
) {
    if !fx.master_switch || !fx.has_interior_effects() || opacity <= 0.0 {
        return;
    }
    let w = ctx.width;
    let h = ctx.height;
    let bounds = alpha_bbox(shape_alpha, w, h);
    if bounds.0 >= bounds.2 || bounds.1 >= bounds.3 {
        return;
    }

    let mut eff_shape = vec![0.0f32; w * h];
    for (o, &a) in eff_shape.iter_mut().zip(shape_alpha.iter()) {
        *o = (a * opacity as f32).clamp(0.0, 1.0);
    }

    let blend_rgba_masked =
        |target: &mut [u32], src_rgba: &[u8], opa: f64, mode: CanvasLayerBlendMode| {
            if opa <= 0.0 {
                return;
            }
            for (idx, dst_px) in target.iter_mut().enumerate() {
                let sa = eff_shape[idx] as f64;
                if sa <= 1e-4 {
                    continue;
                }
                let si = idx * 4;
                let a_u8 = ((src_rgba[si + 3] as f64 / 255.0) * sa * opa * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u32;
                if a_u8 == 0 {
                    continue;
                }
                let src_px = (a_u8 << 24)
                    | ((src_rgba[si] as u32) << 16)
                    | ((src_rgba[si + 1] as u32) << 8)
                    | (src_rgba[si + 2] as u32);
                *dst_px = blend_argb(*dst_px, src_px, mode, idx);
            }
        };

    let blend_solid_masked =
        |target: &mut [u32], matte: &[f32], rgb: [u8; 3], opa: f64, mode: CanvasLayerBlendMode| {
            if opa <= 0.0 {
                return;
            }
            let rgb_bits = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
            for (idx, dst_px) in target.iter_mut().enumerate() {
                let a = (eff_shape[idx] as f64) * (matte[idx] as f64) * opa;
                let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                if a_u8 == 0 {
                    continue;
                }
                let src_px = (a_u8 << 24) | rgb_bits;
                *dst_px = blend_argb(*dst_px, src_px, mode, idx);
            }
        };

    if let Some(ref po) = fx.pattern_overlay {
        if po.enabled && po.opacity > 0.0 {
            if let Some(pat) = ctx
                .psd
                .pattern_by_id(&po.pattern.pattern_id, &po.pattern.pattern_name)
            {
                let (ox, oy) = if po.pattern.linked {
                    if let Some((rx, ry)) = ctx.reference_point {
                        (rx + ctx.pad as f64, ry + ctx.pad as f64)
                    } else {
                        (bounds.0 as f64, bounds.1 as f64)
                    }
                } else {
                    (ctx.pad as f64, ctx.pad as f64)
                };
                if let Some(pat_rgba) = render_pattern_rgba(pat, &po.pattern, w, h, ox, oy, ctx.icc)
                {
                    blend_rgba_masked(
                        dst,
                        &pat_rgba,
                        po.opacity,
                        blend_mode_from_bytes(po.blend_mode),
                    );
                }
            }
        }
    }
    for go in fx.gradient_overlays.iter().rev() {
        if go.enabled && go.opacity > 0.0 {
            let grad_rgba = render_gradient_for_effect(&go.gradient, w, h, bounds, ctx.icc);
            blend_rgba_masked(
                dst,
                &grad_rgba,
                go.opacity,
                blend_mode_from_bytes(go.blend_mode),
            );
        }
    }
    for co in fx.color_overlays.iter().rev() {
        if co.enabled && co.opacity > 0.0 {
            let rgb = ctx.convert_rgb(co.color);
            let full = vec![1.0f32; w * h];
            blend_solid_masked(
                dst,
                &full,
                rgb,
                co.opacity,
                blend_mode_from_bytes(co.blend_mode),
            );
        }
    }
    if let Some(ref sat) = fx.satin {
        if sat.enabled && sat.opacity > 0.0 {
            let rad = sat.angle.to_radians();
            let dx = -sat.distance * rad.cos();
            let dy = sat.distance * rad.sin();
            let a_pos = shift_f32_bilinear(shape_alpha, w, h, dx, dy, 0.0);
            let a_neg = shift_f32_bilinear(shape_alpha, w, h, -dx, -dy, 0.0);
            let mut diff = vec![0.0f32; w * h];
            for i in 0..diff.len() {
                let d = (a_pos[i] - a_neg[i]).abs();
                diff[i] = if sat.invert { 1.0 - d } else { d };
            }
            let matte = if sat.size > 0.1 {
                gaussian_blur_f32(
                    &diff,
                    w,
                    h,
                    (sat.size as f32) * 0.45,
                    if sat.invert { 1.0 } else { 0.0 },
                )
            } else {
                diff
            };
            blend_solid_masked(
                dst,
                &matte,
                ctx.convert_rgb(sat.color),
                sat.opacity,
                blend_mode_from_bytes(sat.blend_mode),
            );
        }
    }
    if let Some(ref ig) = fx.inner_glow {
        if ig.enabled && ig.opacity > 0.0 {
            let matte = compute_inner_glow_matte(shape_alpha, w, h, ig);
            blend_solid_masked(
                dst,
                &matte,
                ctx.convert_rgb(ig.color),
                ig.opacity,
                blend_mode_from_bytes(ig.blend_mode),
            );
        }
    }
    for is in fx.inner_shadows.iter().rev() {
        if is.enabled && is.opacity > 0.0 {
            let angle = if is.use_global_light {
                ctx.global_angle()
            } else {
                is.angle
            };
            let rad = angle.to_radians();
            let dx = -is.distance * rad.cos();
            let dy = is.distance * rad.sin();
            let inv: Vec<f32> = shape_alpha.iter().map(|&a| 1.0 - a).collect();
            let shifted = shift_f32_bilinear(&inv, w, h, dx, dy, 1.0);
            let matte = compute_spread_blur_matte(&shifted, w, h, is.size, is.choke, 1.0);
            blend_solid_masked(
                dst,
                &matte,
                ctx.convert_rgb(is.color),
                is.opacity,
                blend_mode_from_bytes(is.blend_mode),
            );
        }
    }
    if let Some(ref bev) = fx.bevel_emboss {
        if bev.enabled
            && matches!(
                bev.style,
                psd::BevelStyle::InnerBevel
                    | psd::BevelStyle::Emboss
                    | psd::BevelStyle::PillowEmboss
            )
        {
            let (hl_m, sh_m) = compute_bevel_mattes(ctx, bev, shape_alpha, true);
            blend_solid_masked(
                dst,
                &hl_m,
                ctx.convert_rgb(bev.highlight_color),
                bev.highlight_opacity,
                blend_mode_from_bytes(bev.highlight_mode),
            );
            blend_solid_masked(
                dst,
                &sh_m,
                ctx.convert_rgb(bev.shadow_color),
                bev.shadow_opacity,
                blend_mode_from_bytes(bev.shadow_mode),
            );
        }
    }
}

