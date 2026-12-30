use crate::brush_math::{
    alpha_darken_wash_alpha, apply_randomness_and_density, update_average_opacity,
    EllipticalTipMask,
};

use super::dab_resources::*;
use super::primitives::*;

/// Rasterize brush dabs in 16-bit Wash mode (smooth or hard alpha-darken cap).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_wash(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    creamy_alpha_darken: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    wash: &mut dyn BrushWashTileStore,
) -> bool {
    cpu_brush_draw_dabs_wash_ex(
        pixels,
        width,
        height,
        dabs,
        color_argb,
        stroke_opacity,
        brush_shape,
        antialias_level,
        erase,
        creamy_alpha_darken,
        custom_mask,
        selection,
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
        None,
        &BrushRenderExtras::default(),
        wash,
    )
}

/// Rasterize brush dabs in 16-bit Wash mode with optional per-dab colors (HSV jitter),
/// 27 blend modes, Alpha Lock, Masked Brush dual tip, and Pattern paper texture.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_wash_ex<'a>(
    pixels: impl Into<BrushTarget<'a>>,
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    creamy_alpha_darken: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    dab_colors: Option<&[u32]>,
    extras: &BrushRenderExtras<'_>,
    wash: &mut dyn BrushWashTileStore,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut pixels = pixels.into();
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let color_a = if erase { 1.0 } else { unpack_a(color_argb) };
    let final_stroke_opacity = (color_a * stroke_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if final_stroke_opacity <= 0.0 {
        return true;
    }
    let selection = selection.filter(|s| s.len() >= pixel_count);
    let custom_mask_view = custom_mask
        .and_then(|(cw, ch, data)| custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len()));
    let screentone = screentone_settings_from_params(
        u8::from(screentone_enabled),
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );
    let aa_level = antialias_level.min(9);
    let aa_edges = aa_level > 0;
    let use_screentone = screentone.enabled;
    let rgba_tip_view = if !erase {
        extras
            .rgba_tip
            .and_then(|(tw, th, tpx)| RgbaTipView::from_tuple(tw, th, tpx))
    } else {
        None
    };
    let extra_frames = extras.extra_masks.filter(|f| f.len() > 1);
    let has_any_custom_tip =
        rgba_tip_view.is_some() || extra_frames.is_some() || custom_mask_view.is_some();
    let is_elliptical_tip = brush_shape == 0 && !has_any_custom_tip && !use_screentone;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;
    let fast_blend = blend_mode == 0 && !alpha_lock;
    let has_per_dab_color = !erase && (dab_colors.is_some() || rgba_tip_view.is_some());

    let tile_size = wash.tile_size().max(1);
    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for (dab_idx, dab) in dabs.iter().enumerate() {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let dab_op = dab.opacity.clamp(0.0, 1.0);
        let dab_flow = dab.flow.clamp(0.0, 1.0);
        if dab_op <= 0.0 || dab_flow <= 0.0 {
            continue;
        }
        let dab_color = dab_colors
            .and_then(|cols| cols.get(dab_idx).copied())
            .unwrap_or(color_argb);
        let sr = (dab_color >> 16) & 0xff;
        let sg = (dab_color >> 8) & 0xff;
        let sb = dab_color & 0xff;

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

        let avg_op = {
            let avg = wash.average_opacity_mut();
            *avg = update_average_opacity(*avg, dab_op);
            *avg
        };
        let radius = dab.diameter * 0.5;
        let bound = if is_elliptical_tip || rgba_tip_view.is_some() || dab_custom_mask.is_some() {
            radius + 2.0
        } else {
            let soft = (1.0 - dab.hfade.min(dab.vfade)).clamp(0.0, 1.0);
            radius + antialias_feather(aa_level).max(radius * soft) + 2.0
        };
        let (min_x, max_x, min_y, max_y) = dab_bounds(dab, is_elliptical_tip, bound, w_i32, h_i32);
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
        let general_samples = if is_elliptical_tip {
            1u32
        } else {
            general_samples_for_dab(dab, dab_custom_mask.is_some(), use_screentone, aa_level)
        };
        let inv_gen_samples = 1.0 / (general_samples as f32);
        let total_gen_samples = (general_samples * general_samples) as f32;
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let max_reachable_a = if creamy_alpha_darken {
            dab_op.max(avg_op)
        } else {
            1.0
        };
        let max_reachable_u16 = (max_reachable_a * 65535.0 + 0.5) as u16;
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        let plain_tip = circle_mask.as_ref().filter(|_| {
            fast_blend
                && !has_per_dab_color
                && !has_rand_or_density
                && selection.is_none()
                && masked_tip.is_none()
                && pattern_ref.is_none()
        });
        let update_alpha = |alpha: &mut u16, cov: f32, per_dab_color: bool| {
            let old_a16 = *alpha;
            let dst_a = (old_a16 as f32) * (1.0 / 65535.0);
            let new_a =
                alpha_darken_wash_alpha(dst_a, cov, dab_op, dab_flow, avg_op, creamy_alpha_darken);
            let new_a16 = (new_a * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16;
            if !per_dab_color && new_a16 == old_a16 {
                return 0.0;
            }
            *alpha = new_a16;
            (new_a * final_stroke_opacity).clamp(0.0, 1.0)
        };
        let paint = |dst: &mut u32, pre: u32, paint_a_f: f32| {
            let paint_a = (paint_a_f * 255.0 + 0.5) as u32;
            if paint_a == 0 {
                return;
            }
            *dst = if erase {
                blend_erase_u8(pre, paint_a)
            } else {
                blend_paint_u8(pre, sr, sg, sb, paint_a)
            };
        };

        for y in (min_y as usize)..=(max_y as usize) {
            let py = (y as f32) + 0.5;
            let dy = py - dab.y;
            let row_offset = y * w_usize;
            let row_px = pixels.row(y, w_usize);
            let row_sel = selection.map(|s| &s[row_offset..(y + 1) * w_usize]);

            let ty = (y as u32) / tile_size;
            let ly = ((y as u32) - ty * tile_size) as usize;
            let tx_start = (min_x as u32) / tile_size;
            let tx_end = (max_x as u32) / tile_size;

            for tx in tx_start..=tx_end {
                let Some((before_row, alpha16_row)) = wash.tile_row_alpha16_mut(tx, ty, ly) else {
                    continue;
                };
                let tile_x0 = (tx * tile_size) as i32;
                let span_x0 = min_x.max(tile_x0);
                let span_x1 = max_x.min(tile_x0 + before_row.len() as i32 - 1);
                // Plain ellipse spans can skip the per-pixel texture, selection
                // and blend mode dispatch. Both loops use the same wash math.
                if let Some(mask) = plain_tip {
                    for x in span_x0..=span_x1 {
                        let lx = (x - tile_x0) as usize;
                        let alpha = &mut alpha16_row[lx];
                        if creamy_alpha_darken
                            && *alpha >= max_reachable_u16
                            && max_reachable_u16 > 0
                        {
                            continue;
                        }
                        let dx = x as f32 + 0.5 - dab.x;
                        let cov = mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos);
                        if cov > 0.0 {
                            let a = update_alpha(alpha, cov, false);
                            paint(&mut row_px[x as usize], before_row[lx], a);
                        }
                    }
                    continue;
                }
                for x in span_x0..=span_x1 {
                    let xi = x as usize;
                    let selected = selection_alpha(row_sel, xi);
                    if selected == 0.0 {
                        continue;
                    }
                    let lx = (x - tile_x0) as usize;
                    let old_a16 = alpha16_row[lx];
                    if !has_per_dab_color
                        && creamy_alpha_darken
                        && old_a16 >= max_reachable_u16
                        && max_reachable_u16 > 0
                    {
                        continue;
                    }
                    let px = (x as f32) + 0.5;
                    let dx = px - dab.x;

                    let (px_color, mut cov) = if let Some(ref tip) = rgba_tip_view {
                        let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                        let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                        let (tip_rgb, mut c) = tip.sample(rx, ry_scaled, radius);
                        if use_screentone && c > 0.0 {
                            c *= screentone_mask_at(px, py, screentone, aa_level);
                        }
                        (tip_rgb, c)
                    } else if let Some(ref mask) = circle_mask {
                        (
                            dab_color,
                            mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                        )
                    } else if general_samples == 1 {
                        let c = if let Some(ref cm) = dab_custom_mask {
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
                        let c = if use_screentone {
                            c * screentone_mask_at(px, py, screentone, aa_level)
                        } else {
                            c
                        };
                        (dab_color, c)
                    } else {
                        let mut acc = 0.0f32;
                        for sy in 0..general_samples {
                            let oy = (sy as f32 + 0.5) * inv_gen_samples - 0.5;
                            let sample_y = py + oy;
                            for sx in 0..general_samples {
                                let ox = (sx as f32 + 0.5) * inv_gen_samples - 0.5;
                                let sample_x = px + ox;
                                let mut c = if let Some(ref cm) = dab_custom_mask {
                                    let (rx, ry) = rotate_to_brush_space(
                                        sample_x - dab.x,
                                        sample_y - dab.y,
                                        dab.rot_sin,
                                        dab.rot_cos,
                                    );
                                    let ry_scaled =
                                        if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                    cm.sample(rx, ry_scaled, radius, soft_legacy)
                                } else {
                                    let dist = shape_distance_to_point(
                                        sample_x,
                                        sample_y,
                                        dab.x,
                                        dab.y,
                                        radius,
                                        dab.rot_sin,
                                        dab.rot_cos,
                                        brush_shape,
                                    );
                                    brush_alpha(dist, radius, soft_legacy, aa_level)
                                };
                                if use_screentone {
                                    c *= screentone_mask_at(
                                        sample_x, sample_y, screentone, aa_level,
                                    );
                                }
                                acc += c;
                            }
                        }
                        (dab_color, (acc / total_gen_samples).clamp(0.0, 1.0))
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

                    // Apply the selection after wash accumulation so repeated
                    // dabs cannot build past the edge's fractional coverage.
                    let paint_a_f =
                        update_alpha(&mut alpha16_row[lx], cov, has_per_dab_color) * selected;
                    if paint_a_f <= 0.0 {
                        continue;
                    }
                    let pre = before_row[lx];
                    if has_per_dab_color {
                        let target = composite_brush_pixel(
                            pre,
                            px_color,
                            paint_a_f,
                            false,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                        row_px[xi] = if old_a16 == 0 {
                            target
                        } else {
                            let mix_t = (cov * dab_flow).clamp(0.0, 1.0);
                            lerp_rgb_keep_target_alpha(row_px[xi], target, mix_t)
                        };
                    } else if fast_blend {
                        paint(&mut row_px[xi], pre, paint_a_f);
                    } else {
                        row_px[xi] = composite_brush_pixel(
                            pre,
                            px_color,
                            paint_a_f,
                            erase,
                            blend_mode,
                            alpha_lock,
                            row_offset + xi,
                        );
                    }
                }
            }
        }
    }

    true
}

/// Rasterize brush dabs in BuildUp mode (each dab composites directly onto destination).
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_buildup(
    pixels: &mut [u32],
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
) -> bool {
    cpu_brush_draw_dabs_buildup_ex(
        pixels,
        width,
        height,
        dabs,
        color_argb,
        stroke_opacity,
        brush_shape,
        antialias_level,
        erase,
        custom_mask,
        selection,
        screentone_enabled,
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
        None,
        &BrushRenderExtras::default(),
    )
}

/// Rasterize brush dabs in BuildUp mode with optional per-dab colors (HSV jitter),
/// 27 blend modes, Alpha Lock, Masked Brush dual tip, and Pattern paper texture.
#[allow(clippy::too_many_arguments)]
pub fn cpu_brush_draw_dabs_buildup_ex<'a>(
    pixels: impl Into<BrushTarget<'a>>,
    width: u32,
    height: u32,
    dabs: &[BrushDab],
    color_argb: u32,
    stroke_opacity: f32,
    brush_shape: u32,
    antialias_level: u32,
    erase: bool,
    custom_mask: Option<(u32, u32, &[u8])>,
    selection: Option<&[u8]>,
    screentone_enabled: bool,
    screentone_spacing: f32,
    screentone_dot_size: f32,
    screentone_rotation: f32,
    screentone_softness: f32,
    screentone_shape: u32,
    dab_colors: Option<&[u32]>,
    extras: &BrushRenderExtras<'_>,
) -> bool {
    if dabs.is_empty() || width == 0 || height == 0 {
        return false;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut pixels = pixels.into();
    if pixel_count == 0 || !pixels.fits(pixel_count, height) {
        return false;
    }
    let color_a = if erase { 1.0 } else { unpack_a(color_argb) };
    let final_stroke_opacity = (color_a * stroke_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if final_stroke_opacity <= 0.0 {
        return true;
    }
    let selection = selection.filter(|s| s.len() >= pixel_count);
    let custom_mask_view = custom_mask
        .and_then(|(cw, ch, data)| custom_mask_view_from_params(cw, ch, data.as_ptr(), data.len()));
    let screentone = screentone_settings_from_params(
        u8::from(screentone_enabled),
        screentone_spacing,
        screentone_dot_size,
        screentone_rotation,
        screentone_softness,
        screentone_shape,
    );
    let aa_level = antialias_level.min(9);
    let aa_edges = aa_level > 0;
    let use_screentone = screentone.enabled;
    let rgba_tip_view = if !erase {
        extras
            .rgba_tip
            .and_then(|(tw, th, tpx)| RgbaTipView::from_tuple(tw, th, tpx))
    } else {
        None
    };
    let extra_frames = extras.extra_masks.filter(|f| f.len() > 1);
    let has_any_custom_tip =
        rgba_tip_view.is_some() || extra_frames.is_some() || custom_mask_view.is_some();
    let is_elliptical_tip = brush_shape == 0 && !has_any_custom_tip && !use_screentone;
    let pattern = extras.pattern.as_ref().and_then(PreparedPattern::new);
    let pattern_ref = pattern.as_ref();
    let blend_mode = extras.blend_mode;
    let alpha_lock = extras.alpha_lock;
    let fast_blend = blend_mode == 0 && !alpha_lock;

    let w_usize = width as usize;
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for (dab_idx, dab) in dabs.iter().enumerate() {
        if !dab.x.is_finite()
            || !dab.y.is_finite()
            || !dab.diameter.is_finite()
            || dab.diameter <= 0.0
        {
            continue;
        }
        let dab_alpha =
            (dab.opacity.clamp(0.0, 1.0) * dab.flow.clamp(0.0, 1.0) * final_stroke_opacity)
                .clamp(0.0, 1.0);
        if dab_alpha <= 0.0 {
            continue;
        }
        let dab_color = dab_colors
            .and_then(|cols| cols.get(dab_idx).copied())
            .unwrap_or(color_argb);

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
        let bound = radius + 2.5;
        let (min_x, max_x, min_y, max_y) = dab_bounds(dab, is_elliptical_tip, bound, w_i32, h_i32);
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
        let general_samples = if is_elliptical_tip {
            1u32
        } else {
            general_samples_for_dab(dab, dab_custom_mask.is_some(), use_screentone, aa_level)
        };
        let inv_gen_samples = 1.0 / (general_samples as f32);
        let total_gen_samples = (general_samples * general_samples) as f32;
        let soft_legacy = (1.0 - dab.hfade.min(dab.vfade) * dab.softness).clamp(0.0, 1.0);
        let has_rand_or_density = dab.randomness > 1e-6 || dab.density < 1.0 - 1e-6;

        for y in (min_y as usize)..=(max_y as usize) {
            let py = (y as f32) + 0.5;
            let dy = py - dab.y;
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
                let (px_color, mut cov) = if let Some(ref tip) = rgba_tip_view {
                    let (rx, ry) = rotate_to_brush_space(dx, dy, dab.rot_sin, dab.rot_cos);
                    let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                    let (tip_rgb, mut c) = tip.sample(rx, ry_scaled, radius);
                    if use_screentone && c > 0.0 {
                        c *= screentone_mask_at(px, py, screentone, aa_level);
                    }
                    (tip_rgb, c)
                } else if let Some(ref mask) = circle_mask {
                    (
                        dab_color,
                        mask.pixel_coverage(dx, dy, dab.rot_sin, dab.rot_cos),
                    )
                } else if general_samples == 1 {
                    let c = if let Some(ref cm) = dab_custom_mask {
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
                    let c = if use_screentone {
                        c * screentone_mask_at(px, py, screentone, aa_level)
                    } else {
                        c
                    };
                    (dab_color, c)
                } else {
                    let mut acc = 0.0f32;
                    for sy in 0..general_samples {
                        let oy = (sy as f32 + 0.5) * inv_gen_samples - 0.5;
                        let sample_y = py + oy;
                        for sx in 0..general_samples {
                            let ox = (sx as f32 + 0.5) * inv_gen_samples - 0.5;
                            let sample_x = px + ox;
                            let mut c = if let Some(ref cm) = dab_custom_mask {
                                let (rx, ry) = rotate_to_brush_space(
                                    sample_x - dab.x,
                                    sample_y - dab.y,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                );
                                let ry_scaled = if dab.ratio > 1e-4 { ry / dab.ratio } else { ry };
                                cm.sample(rx, ry_scaled, radius, soft_legacy)
                            } else {
                                let dist = shape_distance_to_point(
                                    sample_x,
                                    sample_y,
                                    dab.x,
                                    dab.y,
                                    radius,
                                    dab.rot_sin,
                                    dab.rot_cos,
                                    brush_shape,
                                );
                                brush_alpha(dist, radius, soft_legacy, aa_level)
                            };
                            if use_screentone {
                                c *= screentone_mask_at(sample_x, sample_y, screentone, aa_level);
                            }
                            acc += c;
                        }
                    }
                    (dab_color, (acc / total_gen_samples).clamp(0.0, 1.0))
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
                let eff_a = (cov * dab_alpha * selected).clamp(0.0, 1.0);
                if eff_a <= 0.0 {
                    continue;
                }
                let dst = row_px[xi];
                row_px[xi] = if fast_blend {
                    let paint_a = (eff_a * 255.0 + 0.5) as u32;
                    if paint_a == 0 {
                        continue;
                    }
                    if erase {
                        blend_erase_u8(dst, paint_a)
                    } else {
                        let sr = (px_color >> 16) & 0xff;
                        let sg = (px_color >> 8) & 0xff;
                        let sb = px_color & 0xff;
                        blend_paint_u8(dst, sr, sg, sb, paint_a)
                    }
                } else {
                    composite_brush_pixel(
                        dst,
                        px_color,
                        eff_a,
                        erase,
                        blend_mode,
                        alpha_lock,
                        row_offset + xi,
                    )
                };
            }
        }
    }
    true
}
