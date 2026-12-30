use crate::brush_math::{apply_randomness_and_density, EllipticalTipMask};

use super::dab_resources::*;
use super::primitives::*;

pub(super) const MAX_SMUDGE_BUFFER_DIM: u32 = 128;

/// Rasterize Color Smudge dabs (Smearing & Dulling modes, optional cross-layer
/// `overlay_backdrop`, foreground `color_rate` mixing, full mask/gih/RGBA-tip/pattern/
/// masked-brush/selection/blend-mode/Alpha-Lock support).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_smudge(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    extras: &BrushRenderExtras<'_>,
    smudge: SmudgeBrushParams,
    overlay_backdrop: Option<&[u32]>,
    state: &mut SmudgeStrokeState,
) -> bool {
    let count = (width as usize).saturating_mul(height as usize);
    let backdrop = overlay_backdrop
        .filter(|data| data.len() >= count)
        .map(|data| move |x, y| data[y * width as usize + x]);
    cpu_brush_draw_smudge_ex(
        BrushTarget::Direct(pixels),
        width,
        height,
        dabs,
        color_argb,
        stroke_opacity,
        brush_shape,
        antialias_level,
        custom_mask,
        selection,
        extras,
        smudge,
        backdrop,
        state,
    )
}

/// Sample the pre-batch composite in canvas coordinates. Without a backdrop,
/// each dab samples the current target, including any rows just painted.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_smudge_ex(
    mut pixels: BrushTarget<'_>,
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    extras: &BrushRenderExtras<'_>,
    smudge: SmudgeBrushParams,
    overlay_backdrop: Option<impl Fn(usize, usize) -> u32>,
    state: &mut SmudgeStrokeState,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let stroke_op = clamp01(stroke_opacity);
    if stroke_op <= 0.0 {
        return true;
    }
    let color_a = unpack_a(color_argb);
    let smudge_rate = clamp01(smudge.smudge_rate);
    let color_rate = (clamp01(smudge.color_rate) * color_a).clamp(0.0, 1.0);
    if smudge_rate <= 0.0 && color_rate <= 0.0 {
        return true;
    }
    let fg_color = 0xFF00_0000 | (color_argb & 0x00FF_FFFF);
    let w_smudge = smudge_rate * (1.0 - color_rate);
    let w_color = color_rate;

    let selection = selection.filter(|s| s.len() >= pixel_count);
    let overlay_src = if smudge.overlay {
        overlay_backdrop
    } else {
        None
    };
    let custom_mask_view = custom_mask
        .and_then(|(cw, ch, data)| custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len()));
    let rgba_tip_view = extras
        .rgba_tip
        .and_then(|(tw, th, tpx)| RgbaTipView::from_tuple(tw, th, tpx));
    let extra_frames = extras.extra_masks.filter(|f| f.len() > 1);
    let has_any_custom_tip =
        rgba_tip_view.is_some() || extra_frames.is_some() || custom_mask_view.is_some();

    let aa_level = antialias_level.min(9);
    let aa_edges = aa_level > 0;
    let is_elliptical_tip = brush_shape == 0 && !has_any_custom_tip;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;

    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    // Reusable scratch buffers across dabs to avoid per-dab heap churn.
    let mut mask_buf: Vec<f32> = Vec::new();
    let mut fg_buf: Vec<u32> = Vec::new();
    let mut patch_buf: Vec<u32> = Vec::new();
    let mut next_buf: Vec<u32> = Vec::new();

    for (dab_idx, dab) in dabs.iter().enumerate() {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let base_dab_alpha =
            (dab.opacity.clamp(0.0, 1.0) * dab.flow.clamp(0.0, 1.0) * stroke_op).clamp(0.0, 1.0);
        if base_dab_alpha <= 0.0 {
            continue;
        }

        let dab_custom_mask: Option<MaskedCustomMask<'_>> = if rgba_tip_view.is_some() {
            None
        } else {
            extra_frames
                .and_then(|frames| {
                    let fidx = select_gih_frame_index(
                        dab_idx,
                        dab,
                        frames.len(),
                        extras.frame_selection_mode,
                    );
                    let (fw, fh, fdata) = frames[fidx];
                    MaskedCustomMask::from_tuple(fw, fh, fdata)
                })
                .or_else(|| custom_mask_view.map(MaskedCustomMask::TwoChannel))
        };

        let radius = dab.diameter * 0.5;
        let bound = if is_elliptical_tip || rgba_tip_view.is_some() || dab_custom_mask.is_some() {
            radius + 2.0
        } else {
            let soft = (1.0 - dab.hfade.min(dab.vfade)).clamp(0.0, 1.0);
            radius + antialias_feather(aa_level).max(radius * soft) + 2.0
        };
        let min_x = (dab.x - bound).floor().max(0.0) as i32;
        let max_x = (dab.x + bound).ceil().min((w_i32 - 1) as f32) as i32;
        let min_y = (dab.y - bound).floor().max(0.0) as i32;
        let max_y = (dab.y + bound).ceil().min((h_i32 - 1) as f32) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let circle_mask = if is_elliptical_tip {
            Some(EllipticalTipMask::new(
                dab.diameter,
                dab.ratio,
                dab.hfade,
                dab.vfade,
                dab.softness,
                dab.spikes,
                aa_edges,
            ))
        } else {
            None
        };
        let masked_tip = extras.masked_brush.as_ref().and_then(|tip| {
            PreparedMaskedTip::new(
                tip,
                dab.x,
                dab.y,
                dab.diameter,
                dab.rot_sin,
                dab.rot_cos,
                dab.seed,
                aa_level,
            )
        });
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        let bw = (max_x - min_x + 1) as usize;
        let bh = (max_y - min_y + 1) as usize;

        let sample = |x, y| match &overlay_src {
            Some(backdrop) => backdrop(x, y),
            None => pixels.pixel(x, y, w_usize),
        };
        if smudge.dulling {
            // --- Dulling mode: compute mask-weighted average color under dab, then stamp tip ---
            let bbox_len = bw * bh;
            mask_buf.clear();
            mask_buf.resize(bbox_len, 0.0);
            let use_rgba_fg = rgba_tip_view.is_some();
            if use_rgba_fg {
                fg_buf.clear();
                fg_buf.resize(bbox_len, fg_color);
            }

            let mut w_total = 0.0f32;
            let mut a_sum = 0.0f32;
            let mut r_pre_sum = 0.0f32;
            let mut g_pre_sum = 0.0f32;
            let mut b_pre_sum = 0.0f32;

            for ly in 0..bh {
                let y = min_y as usize + ly;
                let py = (y as f32) + 0.5;
                let dy = py - dab.y;
                let row_offset = y * w_usize;
                let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
                let mask_row = &mut mask_buf[ly * bw..(ly + 1) * bw];
                let mut fg_row = if use_rgba_fg {
                    Some(&mut fg_buf[ly * bw..(ly + 1) * bw])
                } else {
                    None
                };

                for lx in 0..bw {
                    let x = min_x + lx as i32;
                    let xi = x as usize;
                    let selected = selection_alpha(row_sel, xi);
                    if selected == 0.0 {
                        continue;
                    }
                    let px = (x as f32) + 0.5;
                    let dx = px - dab.x;
                    let mut cov = if let Some(ref tip) = rgba_tip_view {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        let (tip_rgb, c) = tip.sample(rx, ry_scaled, radius);
                        if let Some(ref mut fgr) = fg_row {
                            fgr[lx] = tip_rgb;
                        }
                        c
                    } else if let Some(ref mask) = circle_mask {
                        mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos)
                    } else if let Some(ref cm) = dab_custom_mask {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        cm.sample(rx, ry_scaled, radius, soft_legacy)
                    } else {
                        let dist = shape_distance_to_point(
                            px,
                            py,
                            dab.x,
                            dab.y,
                            radius,
                            dab.rot_sin,
                            dab.rot_cos,
                            brush_shape,
                        );
                        brush_alpha(dist, radius, soft_legacy, aa_level)
                    };
                    if cov <= 0.0 {
                        continue;
                    }
                    if let Some(ref mt) = masked_tip {
                        cov = mt.modulate(cov, px, py);
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    if let Some(pat) = pattern_ref {
                        cov = pat.modulate(cov, px, py);
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    if has_rand_or_density {
                        cov = apply_randomness_and_density(
                            cov,
                            dab.randomness,
                            dab.density,
                            x as u32,
                            y as u32,
                            dab.seed,
                        );
                        if cov <= 0.0 {
                            continue;
                        }
                    }
                    cov *= selected;
                    mask_row[lx] = cov;
                    w_total += cov;
                    let spx = sample(xi, y);
                    let sa = ((spx >> 24) & 0xff) as f32 * (1.0 / 255.0);
                    if sa > EPS {
                        let w_sa = cov * sa;
                        a_sum += w_sa;
                        r_pre_sum += w_sa * (((spx >> 16) & 0xff) as f32);
                        g_pre_sum += w_sa * (((spx >> 8) & 0xff) as f32);
                        b_pre_sum += w_sa * ((spx & 0xff) as f32);
                    }
                }
            }

            if w_total <= EPS {
                continue;
            }
            let sampled_avg = if a_sum > EPS {
                let avg_a = (a_sum / w_total).clamp(0.0, 1.0);
                let inv_a_sum = 1.0 / a_sum;
                let r = (r_pre_sum * inv_a_sum + 0.5).clamp(0.0, 255.0) as u32;
                let g = (g_pre_sum * inv_a_sum + 0.5).clamp(0.0, 255.0) as u32;
                let b = (b_pre_sum * inv_a_sum + 0.5).clamp(0.0, 255.0) as u32;
                let a_u8 = (avg_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
                (a_u8 << 24) | (r << 16) | (g << 8) | b
            } else {
                0
            };

            if !state.initialized {
                state.dull_color = if a_sum > EPS {
                    sampled_avg
                } else if color_rate > 0.0 {
                    fg_color
                } else {
                    0
                };
                state.initialized = true;
            } else if (state.dull_color >> 24) == 0 && a_sum > EPS {
                state.dull_color = sampled_avg;
            } else {
                state.dull_color =
                    lerp_argb_premul(sampled_avg, state.dull_color, smudge_rate.min(0.92));
            }

            let carried = state.dull_color;
            if !use_rgba_fg {
                let (paint_rgb, out_a) = mix_smudge_and_fg(carried, fg_color, w_smudge, w_color);
                if out_a <= EPS {
                    continue;
                }
                let dab_eff_scale = base_dab_alpha * out_a;
                for ly in 0..bh {
                    let y = min_y as usize + ly;
                    let row_offset = y * w_usize;
                    let row_px = pixels.row(y, w_usize);
                    let mask_row = &mask_buf[ly * bw..(ly + 1) * bw];
                    for lx in 0..bw {
                        let cov = mask_row[lx];
                        if cov <= 0.0 {
                            continue;
                        }
                        let eff_a = (cov * dab_eff_scale).clamp(0.0, 1.0);
                        if eff_a <= 0.0 {
                            continue;
                        }
                        let xi = (min_x + lx as i32) as usize;
                        row_px[xi] = composite_brush_pixel(
                            row_px[xi],
                            paint_rgb,
                            eff_a,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }
            } else {
                for ly in 0..bh {
                    let y = min_y as usize + ly;
                    let row_offset = y * w_usize;
                    let row_px = pixels.row(y, w_usize);
                    let mask_row = &mask_buf[ly * bw..(ly + 1) * bw];
                    let fg_row = &fg_buf[ly * bw..(ly + 1) * bw];
                    for lx in 0..bw {
                        let cov = mask_row[lx];
                        if cov <= 0.0 {
                            continue;
                        }
                        let (paint_rgb, out_a) =
                            mix_smudge_and_fg(carried, fg_row[lx], w_smudge, w_color);
                        let eff_a = (cov * base_dab_alpha * out_a).clamp(0.0, 1.0);
                        if eff_a <= 0.0 {
                            continue;
                        }
                        let xi = (min_x + lx as i32) as usize;
                        row_px[xi] = composite_brush_pixel(
                            row_px[xi],
                            paint_rgb,
                            eff_a,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }
            }
        } else {
            // --- Smearing mode: carry local pixel patch (capped at 128x128) along stroke ---
            let sample_half = bound.max(1.0);
            let sample_span = sample_half * 2.0;
            let buf_dim = (sample_span.ceil() as u32).clamp(1, MAX_SMUDGE_BUFFER_DIM);
            let buf_len = (buf_dim as usize) * (buf_dim as usize);
            let inv_dim_m1 = if buf_dim > 1 {
                1.0 / ((buf_dim - 1) as f32)
            } else {
                0.0
            };

            // Sample pre-dab source canvas into `patch_buf`.
            patch_buf.clear();
            patch_buf.resize(buf_len, 0);
            {
                for by in 0..buf_dim {
                    let v = if buf_dim > 1 {
                        (by as f32) * inv_dim_m1
                    } else {
                        0.5
                    };
                    let sy = dab.y + (v - 0.5) * sample_span - 0.5;
                    let row_off = (by as usize) * (buf_dim as usize);
                    for bx in 0..buf_dim {
                        let u = if buf_dim > 1 {
                            (bx as f32) * inv_dim_m1
                        } else {
                            0.5
                        };
                        let sx = dab.x + (u - 0.5) * sample_span - 0.5;
                        patch_buf[row_off + bx as usize] =
                            sample_argb_bilinear(sample, width, height, sx, sy);
                    }
                }
            }

            let state_valid = state.initialized
                && state.width > 0
                && state.height > 0
                && state.buffer.len()
                    >= (state.width as usize).saturating_mul(state.height as usize);

            if !state_valid {
                // First dab: load bristles from canvas; if foreground paint or overlay is active,
                // immediately deposit paint on dab 0 (ensuring transparent canvas + color_rate > 0 paints).
                state.buffer.clear();
                state.buffer.extend_from_slice(&patch_buf);
                state.width = buf_dim;
                state.height = buf_dim;
                state.initialized = true;

                if color_rate > 0.0 || overlay_src.is_some() {
                    let inv_span = 1.0 / sample_span;
                    for y in (min_y as usize)..=(max_y as usize) {
                        let py = (y as f32) + 0.5;
                        let dy = py - dab.y;
                        let v = (dy * inv_span + 0.5).clamp(0.0, 1.0);
                        let row_offset = y * w_usize;
                        let row_px = pixels.row(y, w_usize);
                        let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
                        for x in min_x..=max_x {
                            let xi = x as usize;
                            let selected = selection_alpha(row_sel, xi);
                            if selected == 0.0 {
                                continue;
                            }
                            let px = (x as f32) + 0.5;
                            let dx = px - dab.x;
                            let (px_fg, mut cov) = if let Some(ref tip) = rgba_tip_view {
                                let (rx, ry) =
                                    rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                                let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                tip.sample(rx, ry_scaled, radius)
                            } else if let Some(ref mask) = circle_mask {
                                (
                                    fg_color,
                                    mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                                )
                            } else if let Some(ref cm) = dab_custom_mask {
                                let (rx, ry) =
                                    rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                                let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                (fg_color, cm.sample(rx, ry_scaled, radius, soft_legacy))
                            } else {
                                let dist = shape_distance_to_point(
                                    px,
                                    py,
                                    dab.x,
                                    dab.y,
                                    radius,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                    brush_shape,
                                );
                                (fg_color, brush_alpha(dist, radius, soft_legacy, aa_level))
                            };
                            if cov <= 0.0 {
                                continue;
                            }
                            if let Some(ref mt) = masked_tip {
                                cov = mt.modulate(cov, px, py);
                                if cov <= 0.0 {
                                    continue;
                                }
                            }
                            if let Some(pat) = pattern_ref {
                                cov = pat.modulate(cov, px, py);
                                if cov <= 0.0 {
                                    continue;
                                }
                            }
                            if has_rand_or_density {
                                cov = apply_randomness_and_density(
                                    cov,
                                    dab.randomness,
                                    dab.density,
                                    x as u32,
                                    y as u32,
                                    dab.seed,
                                );
                                if cov <= 0.0 {
                                    continue;
                                }
                            }
                            let u = (dx * inv_span + 0.5).clamp(0.0, 1.0);
                            let carried =
                                sample_patch_uv(state.width, state.height, &state.buffer, u, v);
                            let (paint_rgb, out_a) =
                                mix_smudge_and_fg(carried, px_fg, w_smudge, w_color);
                            let eff_a = (cov * base_dab_alpha * out_a * selected).clamp(0.0, 1.0);
                            if eff_a <= 0.0 {
                                continue;
                            }
                            row_px[xi] = composite_brush_pixel(
                                row_px[xi],
                                paint_rgb,
                                eff_a,
                                false,
                                blend_mode,
                                alpha_lock,
                                row_offset + xi,
                            );
                        }
                    }

                    if color_rate > 0.0 {
                        for px in &mut state.buffer {
                            *px = lerp_argb_premul(*px, fg_color, color_rate);
                        }
                    }
                }
            } else {
                // Subsequent dab: paint carried `state.buffer` (bilinearly resampled) + fg onto canvas.
                let inv_span = 1.0 / sample_span;
                for y in (min_y as usize)..=(max_y as usize) {
                    let py = (y as f32) + 0.5;
                    let dy = py - dab.y;
                    let v = (dy * inv_span + 0.5).clamp(0.0, 1.0);
                    let row_offset = y * w_usize;
                    let row_px = pixels.row(y, w_usize);
                    let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);
                    for x in min_x..=max_x {
                        let xi = x as usize;
                        let selected = selection_alpha(row_sel, xi);
                        if selected == 0.0 {
                            continue;
                        }
                        let px = (x as f32) + 0.5;
                        let dx = px - dab.x;
                        let (px_fg, mut cov) = if let Some(ref tip) = rgba_tip_view {
                            let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                            let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                            tip.sample(rx, ry_scaled, radius)
                        } else if let Some(ref mask) = circle_mask {
                            (
                                fg_color,
                                mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                            )
                        } else if let Some(ref cm) = dab_custom_mask {
                            let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                            let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                            (fg_color, cm.sample(rx, ry_scaled, radius, soft_legacy))
                        } else {
                            let dist = shape_distance_to_point(
                                px,
                                py,
                                dab.x,
                                dab.y,
                                radius,
                                dab.rot_sin,
                                dab.rot_cos,
                                brush_shape,
                            );
                            (fg_color, brush_alpha(dist, radius, soft_legacy, aa_level))
                        };
                        if cov <= 0.0 {
                            continue;
                        }
                        if let Some(ref mt) = masked_tip {
                            cov = mt.modulate(cov, px, py);
                            if cov <= 0.0 {
                                continue;
                            }
                        }
                        if let Some(pat) = pattern_ref {
                            cov = pat.modulate(cov, px, py);
                            if cov <= 0.0 {
                                continue;
                            }
                        }
                        if has_rand_or_density {
                            cov = apply_randomness_and_density(
                                cov,
                                dab.randomness,
                                dab.density,
                                x as u32,
                                y as u32,
                                dab.seed,
                            );
                            if cov <= 0.0 {
                                continue;
                            }
                        }
                        let u = (dx * inv_span + 0.5).clamp(0.0, 1.0);
                        let carried =
                            sample_patch_uv(state.width, state.height, &state.buffer, u, v);
                        let (paint_rgb, out_a) =
                            mix_smudge_and_fg(carried, px_fg, w_smudge, w_color);
                        let eff_a = (cov * base_dab_alpha * out_a * selected).clamp(0.0, 1.0);
                        if eff_a <= 0.0 {
                            continue;
                        }
                        row_px[xi] = composite_brush_pixel(
                            row_px[xi],
                            paint_rgb,
                            eff_a,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }

                // Update carried buffer for next dab: blend pre-dab canvas sample with previous carried patch.
                next_buf.clear();
                next_buf.resize(buf_len, 0);
                for by in 0..buf_dim {
                    let v = if buf_dim > 1 {
                        (by as f32) * inv_dim_m1
                    } else {
                        0.5
                    };
                    let row_off = (by as usize) * (buf_dim as usize);
                    for bx in 0..buf_dim {
                        let u = if buf_dim > 1 {
                            (bx as f32) * inv_dim_m1
                        } else {
                            0.5
                        };
                        let idx = row_off + bx as usize;
                        let old_px =
                            sample_patch_uv(state.width, state.height, &state.buffer, u, v);
                        let src_px = patch_buf[idx];
                        let mut updated = if (old_px >> 24) == 0 && (src_px >> 24) > 0 {
                            src_px
                        } else {
                            lerp_argb_premul(src_px, old_px, smudge_rate.min(0.92))
                        };
                        if color_rate > 0.0 {
                            updated = lerp_argb_premul(updated, fg_color, color_rate);
                        }
                        next_buf[idx] = updated;
                    }
                }
                std::mem::swap(&mut state.buffer, &mut next_buf);
                state.width = buf_dim;
                state.height = buf_dim;
            }
        }
    }

    true
}
