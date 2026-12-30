use crate::blend::{blend_argb, blend_argb_with_fill};
use crate::psd_icc::PsdIccConverter;
use crate::rin::CanvasLayerBlendMode;

use super::EffectContext;
use super::field::{
    alpha_bbox, compute_spread_blur_matte, edt_2d, expand_alpha_field, shift_f32_bilinear,
    shrink_alpha_field,
};
use super::fill::{
    render_gradient_for_effect, render_pattern_rgba, sample_gradient_color, sample_gradient_opacity,
};
use super::interior::{
    apply_interior_effects, blend_mode_from_bytes, composite_matte_color_over, compute_bevel_mattes,
    pack_argb,
};

/// Precomputed stroke geometry and RGBA paint buffer for a single `StrokeEffect`.
struct PreparedStroke {
    position: psd::StrokePosition,
    blend_mode: CanvasLayerBlendMode,
    opacity: f64,
    overprint: bool,
    outer: Vec<f32>,
    inner: Vec<f32>,
    paint_rgba: Vec<u8>,
}

fn prepare_strokes(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    shape_alpha: &[f32],
    bounds: (usize, usize, usize, usize),
) -> Vec<PreparedStroke> {
    let w = ctx.width;
    let h = ctx.height;
    let mut out = Vec::new();

    // Reverse order: Photoshop UI index 0 is topmost, so bottom-most stroke is rendered first.
    for st in fx.strokes.iter().rev() {
        if !st.enabled || st.size <= 0.0 || st.opacity <= 0.0 {
            continue;
        }
        let size = st.size as f32;
        let (r_out, r_in) = match st.position {
            psd::StrokePosition::Outside => (size, 0.0f32),
            psd::StrokePosition::Inside => (0.0f32, size),
            psd::StrokePosition::Center => (size * 0.5, size * 0.5),
        };
        let outer = if r_out > 0.0 {
            expand_alpha_field(shape_alpha, w, h, r_out)
        } else {
            shape_alpha.to_vec()
        };
        let inner = if r_in > 0.0 {
            shrink_alpha_field(shape_alpha, w, h, r_in)
        } else {
            shape_alpha.to_vec()
        };

        let paint_rgba = match &st.paint {
            psd::StrokePaint::SolidColor(rgb) => {
                let c = ctx.convert_rgb(*rgb);
                let mut buf = vec![0u8; w * h * 4];
                for px in buf.chunks_exact_mut(4) {
                    px[0] = c[0];
                    px[1] = c[1];
                    px[2] = c[2];
                    px[3] = 255;
                }
                buf
            }
            psd::StrokePaint::Gradient(grad) => {
                if &grad.gradient_type == b"ShpB" {
                    render_shapeburst_stroke_gradient(
                        grad,
                        shape_alpha,
                        &outer,
                        &inner,
                        w,
                        h,
                        size,
                        st.position,
                        ctx.icc,
                    )
                } else {
                    // For gradient strokes, align bounds include stroke expansion!
                    let pad = r_out.ceil() as usize;
                    let sb = (
                        bounds.0.saturating_sub(pad),
                        bounds.1.saturating_sub(pad),
                        (bounds.2 + pad).min(w),
                        (bounds.3 + pad).min(h),
                    );
                    render_gradient_for_effect(grad, w, h, sb, ctx.icc)
                }
            }
            psd::StrokePaint::Pattern(pfill) => {
                if let Some(pat) = ctx
                    .psd
                    .pattern_by_id(&pfill.pattern_id, &pfill.pattern_name)
                {
                    let ox = if pfill.linked {
                        bounds.0 as f64
                    } else {
                        ctx.pad as f64
                    };
                    let oy = if pfill.linked {
                        bounds.1 as f64
                    } else {
                        ctx.pad as f64
                    };
                    render_pattern_rgba(pat, pfill, w, h, ox, oy, ctx.icc)
                        .unwrap_or_else(|| vec![0u8; w * h * 4])
                } else {
                    vec![0u8; w * h * 4]
                }
            }
        };

        out.push(PreparedStroke {
            position: st.position,
            blend_mode: blend_mode_from_bytes(st.blend_mode),
            opacity: st.opacity,
            overprint: st.overprint,
            outer,
            inner,
            paint_rgba,
        });
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn render_shapeburst_stroke_gradient(
    grad: &psd::GradientFillData,
    shape_alpha: &[f32],
    _outer: &[f32],
    _inner: &[f32],
    w: usize,
    h: usize,
    size: f32,
    position: psd::StrokePosition,
    icc: Option<&PsdIccConverter>,
) -> Vec<u8> {
    const INF: f32 = 1e19;
    let mut out_seeds = vec![INF; w * h];
    let mut in_seeds = vec![INF; w * h];
    for i in 0..(w * h) {
        if shape_alpha[i] >= 0.5 {
            out_seeds[i] = 0.0;
        } else {
            in_seeds[i] = 0.0;
        }
    }
    let d_out = edt_2d(&out_seeds, w, h);
    let d_in = edt_2d(&in_seeds, w, h);
    let s = size.max(1.0);

    let mut out = vec![0u8; w * h * 4];
    for i in 0..(w * h) {
        let raw_t = match position {
            psd::StrokePosition::Outside => (d_out[i] / s).clamp(0.0, 1.0) as f64,
            psd::StrokePosition::Inside => ((s - d_in[i]) / s).clamp(0.0, 1.0) as f64,
            psd::StrokePosition::Center => {
                let signed = if shape_alpha[i] >= 0.5 {
                    -d_in[i]
                } else {
                    d_out[i]
                };
                ((signed + s * 0.5) / s).clamp(0.0, 1.0) as f64
            }
        };
        let t = if grad.reverse { 1.0 - raw_t } else { raw_t };
        let [r, g, b] = sample_gradient_color(&grad.color_stops, t);
        let a = sample_gradient_opacity(&grad.opacity_stops, t);
        out[i * 4] = r;
        out[i * 4 + 1] = g;
        out[i * 4 + 2] = b;
        out[i * 4 + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    if let Some(conv) = icc {
        conv.convert_rgba_in_place(&mut out);
    }
    out
}


/// Composite a complete layer (with its effects, `opacity`, `fill_opacity`, `blend_mode`, and
/// optional `post_fx_mask` for `lmgm`/`vmgm`) onto `dst` ARGB buffer!
#[allow(clippy::too_many_arguments)]
pub(crate) fn composite_layer_with_effects(
    ctx: &EffectContext<'_>,
    fx: &psd::LayerEffects,
    dst: &mut [u32],
    body_buf: &[u32],
    shape_alpha: &[f32],
    opacity: f64,
    fill_opacity: f64,
    blend_mode: CanvasLayerBlendMode,
    blend_interior_as_group: bool,
    skip_interior_effects: bool,
    post_fx_mask: Option<&[u8]>,
) {
    if opacity <= 0.0 {
        return;
    }
    let w = ctx.width;
    let h = ctx.height;
    let bounds = alpha_bbox(shape_alpha, w, h);
    if bounds.0 >= bounds.2 || bounds.1 >= bounds.3 {
        return;
    }

    let mut masked_target = post_fx_mask.map(|_| dst.to_vec());
    {
        let target: &mut [u32] = match masked_target.as_deref_mut() {
            Some(buf) => buf,
            None => dst,
        };

        let strokes = prepare_strokes(ctx, fx, shape_alpha, bounds);

        // Precompute stroke silhouette union for Drop Shadow knockout (`layerConceals == true`)
        let mut stroke_union_alpha: Option<Vec<f32>> = None;
        if !strokes.is_empty()
            && fx
                .drop_shadows
                .iter()
                .any(|ds| ds.enabled && ds.layer_conceals)
        {
            let mut union = shape_alpha.to_vec();
            for st in &strokes {
                for (u, &o) in union.iter_mut().zip(st.outer.iter()) {
                    if o > *u {
                        *u = o;
                    }
                }
            }
            stroke_union_alpha = Some(union);
        }

        // 1. Drop Shadows (behind everything, bottom-to-top)
        for ds in fx.drop_shadows.iter().rev() {
            if !ds.enabled || ds.opacity <= 0.0 {
                continue;
            }
            let angle = if ds.use_global_light {
                ctx.global_angle()
            } else {
                ds.angle
            };
            let rad = angle.to_radians();
            let dx = -ds.distance * rad.cos();
            let dy = ds.distance * rad.sin();
            let shifted = shift_f32_bilinear(shape_alpha, w, h, dx, dy, 0.0);
            let mut matte = compute_spread_blur_matte(&shifted, w, h, ds.size, ds.spread, 0.0);
            if ds.layer_conceals {
                let ko = stroke_union_alpha.as_deref().unwrap_or(shape_alpha);
                for (m, &k) in matte.iter_mut().zip(ko.iter()) {
                    *m *= (1.0 - k).clamp(0.0, 1.0);
                }
            }
            let rgb = ctx.convert_rgb(ds.color);
            let mode = blend_mode_from_bytes(ds.blend_mode);
            composite_matte_color_over(target, &matte, rgb, ds.opacity * opacity, mode);
        }

        // 2. Outer Glow (behind body & stroke)
        if let Some(ref og) = fx.outer_glow {
            if og.enabled && og.opacity > 0.0 {
                let raw = if og.technique_precise && og.size > 0.05 {
                    expand_alpha_field(shape_alpha, w, h, og.size as f32)
                } else {
                    compute_spread_blur_matte(shape_alpha, w, h, og.size, og.spread, 0.0)
                };
                let range = (og.range / 50.0).clamp(0.02, 2.0) as f32;
                let mut matte = vec![0.0f32; w * h];
                for i in 0..matte.len() {
                    let v = (raw[i] / range).clamp(0.0, 1.0);
                    matte[i] = v * (1.0 - shape_alpha[i]).clamp(0.0, 1.0);
                }
                let mode = blend_mode_from_bytes(og.blend_mode);
                if let Some(ref grad) = og.gradient {
                    for (idx, dst_px) in target.iter_mut().enumerate() {
                        let m = matte[idx] as f64;
                        if m <= 1e-4 {
                            continue;
                        }
                        let t = (1.0 - m).clamp(0.0, 1.0);
                        let rgb = ctx.convert_rgb(sample_gradient_color(&grad.color_stops, t));
                        let ga = sample_gradient_opacity(&grad.opacity_stops, t);
                        let a_u8 = (m * ga * og.opacity * opacity * 255.0)
                            .round()
                            .clamp(0.0, 255.0) as u32;
                        if a_u8 == 0 {
                            continue;
                        }
                        let src_px = pack_argb(rgb[0], rgb[1], rgb[2], a_u8 as u8);
                        *dst_px = blend_argb(*dst_px, src_px, mode, idx);
                    }
                } else {
                    let rgb = ctx.convert_rgb(og.color);
                    composite_matte_color_over(target, &matte, rgb, og.opacity * opacity, mode);
                }
            }
        }

        // 3. Outer Bevel / Emboss / PillowEmboss exterior halo
        if let Some(ref bev) = fx.bevel_emboss {
            if bev.enabled
                && matches!(
                    bev.style,
                    psd::BevelStyle::OuterBevel
                        | psd::BevelStyle::Emboss
                        | psd::BevelStyle::PillowEmboss
                )
            {
                let (mut hl_m, mut sh_m) = compute_bevel_mattes(ctx, bev, shape_alpha, false);
                for i in 0..hl_m.len() {
                    let ext = (1.0 - shape_alpha[i]).clamp(0.0, 1.0);
                    hl_m[i] *= ext;
                    sh_m[i] *= ext;
                }
                let hl_rgb = ctx.convert_rgb(bev.highlight_color);
                let sh_rgb = ctx.convert_rgb(bev.shadow_color);
                composite_matte_color_over(
                    target,
                    &hl_m,
                    hl_rgb,
                    bev.highlight_opacity * opacity,
                    blend_mode_from_bytes(bev.highlight_mode),
                );
                composite_matte_color_over(
                    target,
                    &sh_m,
                    sh_rgb,
                    bev.shadow_opacity * opacity,
                    blend_mode_from_bytes(bev.shadow_mode),
                );
            }
        }

        // 4. Prepare body with interior effects
        let mut final_body = body_buf.to_vec();
        let apply_int = !skip_interior_effects && fx.has_interior_effects();
        let effective_body_fill = if apply_int {
            apply_interior_effects(
                ctx,
                fx,
                &mut final_body,
                shape_alpha,
                fill_opacity,
                blend_interior_as_group,
            );
            // If `infx == true`, `fill_opacity` scales BOTH body + interior effects together!
            // If `infx == false`, `apply_interior_effects` already attenuated body pixels by
            // `fill_opacity` while keeping interior effects at full opacity.
            if blend_interior_as_group {
                fill_opacity
            } else {
                1.0
            }
        } else {
            fill_opacity
        };

        // 5. Composite Body + Strokes
        if strokes.is_empty() {
            composite_body_over(
                target,
                &final_body,
                opacity,
                effective_body_fill,
                blend_mode,
            );
        } else {
            composite_body_and_strokes(
                target,
                &final_body,
                shape_alpha,
                opacity,
                effective_body_fill,
                blend_mode,
                &strokes,
            );
        }
    }

    // 6. Apply post-FX mask (`lmgm` / `vmgm`) if enabled
    if let (Some(pmask), Some(target_buf)) = (post_fx_mask, masked_target.as_deref()) {
        for idx in 0..dst.len() {
            let m = pmask[idx] as f64 / 255.0;
            if m <= 0.0 {
                continue;
            }
            if m >= 1.0 {
                dst[idx] = target_buf[idx];
            } else {
                dst[idx] = crate::blend::apply_knockout_argb(dst[idx], target_buf[idx], m);
            }
        }
    }
}

fn composite_body_over(
    dst: &mut [u32],
    body: &[u32],
    opacity: f64,
    fill_opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 || fill_opacity <= 0.0 {
        return;
    }
    let use_special = fill_opacity < 1.0 - 1e-6 && crate::blend::is_special_fill_opacity_mode(mode);
    let combined = opacity * fill_opacity;
    for (idx, dst_px) in dst.iter_mut().enumerate() {
        let src = body[idx];
        let src_a = (src >> 24) & 0xff;
        if src_a == 0 {
            continue;
        }
        if use_special {
            *dst_px = blend_argb_with_fill(*dst_px, src, opacity, fill_opacity, mode, idx);
        } else {
            let eff_a = (src_a as f64 * combined).round().clamp(0.0, 255.0) as u32;
            if eff_a == 0 {
                continue;
            }
            let eff_src = (eff_a << 24) | (src & 0x00FF_FFFF);
            *dst_px = blend_argb(*dst_px, eff_src, mode, idx);
        }
    }
}

fn composite_body_and_strokes(
    dst: &mut [u32],
    body: &[u32],
    shape_alpha: &[f32],
    opacity: f64,
    body_fill: f64,
    body_mode: CanvasLayerBlendMode,
    strokes: &[PreparedStroke],
) {
    // Check if we can use the exact disjoint body+stroke premultiplied pass (Normal blend modes,
    // which covers Outside/Inside/Center strokes on feathered edges & mask-density shapes!)
    let all_normal = body_mode == CanvasLayerBlendMode::Normal
        && strokes
            .iter()
            .all(|s| s.blend_mode == CanvasLayerBlendMode::Normal && !s.overprint);

    if all_normal {
        // Compute per-pixel combined layer+stroke premultiplied RGBA, then blend onto dst at `opacity`!
        for (idx, dst_px) in dst.iter_mut().enumerate() {
            let sa = shape_alpha[idx] as f64;
            let bpx = body[idx];
            let ba_raw = ((bpx >> 24) & 0xff) as f64 / 255.0;
            let body_a = ba_raw * body_fill;
            let br = ((bpx >> 16) & 0xff) as f64;
            let bg = ((bpx >> 8) & 0xff) as f64;
            let bb = (bpx & 0xff) as f64;

            // Track remaining uncovered body fraction `rem_body_a` and accumulated premultiplied RGB + total alpha
            let mut acc_r = br * body_a;
            let mut acc_g = bg * body_a;
            let mut acc_b = bb * body_a;
            let mut acc_a = body_a;
            // Track total silhouette coverage already occupied (starts at `sa` for disjoint outside strokes)
            let mut sil_cov = sa;

            for st in strokes {
                let outer = st.outer[idx] as f64;
                let inner = st.inner[idx] as f64;
                let total_cov = (outer - inner).clamp(0.0, 1.0);
                if total_cov <= 1e-4 {
                    continue;
                }
                let si = idx * 4;
                let paint_a = (st.paint_rgba[si + 3] as f64 / 255.0) * st.opacity;
                if paint_a <= 1e-4 {
                    continue;
                }
                let sr = st.paint_rgba[si] as f64;
                let sg = st.paint_rgba[si + 1] as f64;
                let sb = st.paint_rgba[si + 2] as f64;

                // Split stroke into interior part (overlapping `sa`) and exterior part (disjoint from `sa`):
                let in_part = (sa - inner).clamp(0.0, 1.0);
                let out_part = (outer - sa).clamp(0.0, 1.0);

                // 1. Exterior part: sits outside `sa` in the disjoint region `(outer - sa)`.
                //    If multiple outside strokes exist, later (topmost) strokes composite OVER earlier ones!
                if out_part > 1e-4 {
                    // How much of `out_part` is newly uncovered vs overlapping an earlier outside stroke?
                    let prev_out = (sil_cov - sa).clamp(0.0, 1.0);
                    let overlap_out = out_part.min(prev_out);
                    let fresh_out = (out_part - overlap_out).max(0.0);

                    // Over fresh exterior region: disjoint additive (doesn't touch `body_a`!)
                    let add_a = fresh_out * paint_a;
                    acc_r += sr * add_a;
                    acc_g += sg * add_a;
                    acc_b += sb * add_a;
                    acc_a += add_a;

                    // Over already-covered exterior region: Porter-Duff Over
                    if overlap_out > 1e-4 {
                        let ov_a = overlap_out * paint_a;
                        // Blend only the overlapping fraction
                        let scale = 1.0
                            - (ov_a / acc_a.max(1e-6)).min(1.0)
                                * (overlap_out / (acc_a.max(overlap_out)));
                        acc_r = sr * ov_a + acc_r * scale;
                        acc_g = sg * ov_a + acc_g * scale;
                        acc_b = sb * ov_a + acc_b * scale;
                        acc_a = (acc_a + ov_a * (1.0 - (prev_out * paint_a).min(1.0))).min(1.0);
                    }
                    sil_cov = sil_cov.max(outer);
                }

                // 2. Interior part: overlaps `sa`!
                if in_part > 1e-4 {
                    // Within the interior region `sa`, the stroke covers fraction `frac = in_part / sa`
                    // with opacity `paint_a`, replacing/blending over the body!
                    let frac_of_sa = if sa > 1e-4 {
                        (in_part / sa).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let replace_weight = frac_of_sa * paint_a;
                    // Also handle body_fill == 0 (hollow fill, inside stroke still visible at `in_part * paint_a`!)
                    let in_stroke_a = in_part * paint_a;
                    if body_fill >= 1.0 - 1e-4 && acc_a > 1e-4 {
                        // Replace fraction `replace_weight` of the interior coverage with stroke color
                        let keep = 1.0 - replace_weight;
                        // Keep exterior part intact while replacing interior part!
                        let ext_frac = if acc_a > 1e-6 {
                            ((acc_a - sa).max(0.0) / acc_a).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let int_scale = keep * (1.0 - ext_frac) + ext_frac;
                        acc_r = acc_r * int_scale + sr * in_stroke_a;
                        acc_g = acc_g * int_scale + sg * in_stroke_a;
                        acc_b = acc_b * int_scale + sb * in_stroke_a;
                        acc_a = (acc_a * int_scale + in_stroke_a).clamp(0.0, 1.0);
                    } else {
                        // Standard Porter-Duff Source-Over inside shape (handles fill_opacity < 1 cleanly!)
                        acc_r = sr * in_stroke_a + acc_r * (1.0 - in_stroke_a);
                        acc_g = sg * in_stroke_a + acc_g * (1.0 - in_stroke_a);
                        acc_b = sb * in_stroke_a + acc_b * (1.0 - in_stroke_a);
                        acc_a = (in_stroke_a + acc_a * (1.0 - in_stroke_a)).clamp(0.0, 1.0);
                    }
                }
            }

            let out_a = (acc_a * opacity).clamp(0.0, 1.0);
            if out_a <= 1e-4 {
                continue;
            }
            let inv_a = 1.0 / acc_a.max(1e-6);
            let sr = (acc_r * inv_a).round().clamp(0.0, 255.0) as u8;
            let sg = (acc_g * inv_a).round().clamp(0.0, 255.0) as u8;
            let sb = (acc_b * inv_a).round().clamp(0.0, 255.0) as u8;
            let sa_u8 = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            if sa_u8 == 0 {
                continue;
            }
            let src_px = pack_argb(sr, sg, sb, sa_u8);
            *dst_px = blend_argb(*dst_px, src_px, CanvasLayerBlendMode::Normal, idx);
        }
        return;
    }

    // General path for non-Normal blend modes or overprint:
    // 1. Composite body onto dst
    composite_body_over(dst, body, opacity, body_fill, body_mode);

    // 2. Composite each stroke using its own blend mode & opacity
    for st in strokes {
        for (idx, dst_px) in dst.iter_mut().enumerate() {
            let cov = if st.overprint {
                match st.position {
                    psd::StrokePosition::Outside => st.outer[idx] as f64,
                    psd::StrokePosition::Inside => {
                        (shape_alpha[idx] - st.inner[idx]).clamp(0.0, 1.0) as f64
                    }
                    psd::StrokePosition::Center => {
                        (st.outer[idx] - st.inner[idx]).clamp(0.0, 1.0) as f64
                    }
                }
            } else {
                (st.outer[idx] - st.inner[idx]).clamp(0.0, 1.0) as f64
            };
            if cov <= 1e-4 {
                continue;
            }
            let si = idx * 4;
            let a = cov * (st.paint_rgba[si + 3] as f64 / 255.0) * st.opacity * opacity;
            let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            if a_u8 == 0 {
                continue;
            }
            let src_px = pack_argb(
                st.paint_rgba[si],
                st.paint_rgba[si + 1],
                st.paint_rgba[si + 2],
                a_u8,
            );
            *dst_px = blend_argb(*dst_px, src_px, st.blend_mode, idx);
        }
    }
}

/// Maximum outward pixel margin an active `LayerEffects` can extend beyond the source pixels.
pub(crate) fn effects_max_outward_margin(fx: &psd::LayerEffects) -> usize {
    if !fx.master_switch {
        return 0;
    }
    let mut margin = 0.0f64;
    for ds in &fx.drop_shadows {
        if ds.enabled {
            margin = margin.max(ds.distance + ds.size * 2.0);
        }
    }
    if let Some(ref og) = fx.outer_glow {
        if og.enabled {
            margin = margin.max(og.size * 2.0);
        }
    }
    for st in &fx.strokes {
        if st.enabled {
            let ext = match st.position {
                psd::StrokePosition::Outside => st.size,
                psd::StrokePosition::Center => st.size * 0.5,
                psd::StrokePosition::Inside => 0.0,
            };
            margin = margin.max(ext + 1.0);
        }
    }
    if let Some(ref bev) = fx.bevel_emboss {
        if bev.enabled
            && matches!(
                bev.style,
                psd::BevelStyle::OuterBevel
                    | psd::BevelStyle::Emboss
                    | psd::BevelStyle::PillowEmboss
            )
        {
            margin = margin.max(bev.size + bev.soften + 2.0);
        }
    }
    (margin.ceil() as usize).min(64)
}
