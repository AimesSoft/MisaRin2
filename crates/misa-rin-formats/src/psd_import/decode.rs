use crate::psd_effects::render_pattern_rgba;
use crate::psd_icc::PsdIccConverter;

use super::DecodedLayer;
use super::gradient::{linear_f32_to_srgb_u8, render_gradient_fill_rgba};
use super::mask::{apply_feather_and_density, build_layer_masks_for_fx, rasterize_vector_mask};
use super::tree::layer_has_active_effects;

/// 解码单个 `psd::PsdLayer`（处理光栅通道、SoCo 纯色填充、GdFl 渐变填充、图层蒙版与羽化/密度及可选 ICC 转换）。
pub(super) fn decode_single_layer(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    icc: Option<&PsdIccConverter>,
    canvas_w: i32,
    canvas_h: i32,
) -> Option<DecodedLayer> {
    let depth = psd.depth();
    let color_mode = psd.color_mode();
    let color_mode_data = psd.color_mode_data();
    let cw = canvas_w as usize;
    let ch = canvas_h as usize;

    let left: i32 = layer.layer_left();
    let top: i32 = layer.layer_top();
    let layer_width: i32 = i32::try_from(layer.width()).ok()?;
    let layer_height: i32 = i32::try_from(layer.height()).ok()?;

    // 当纯色填充层（SoCo）的蒙版参数会使可见区域溢出 layer_rect 时（矢量蒙版带羽化/低密度，或无矢量蒙版但用户蒙版带羽化/低密度），
    // 必须按全画布生成 SoCo 颜色，才能让羽化外溢与降低的蒙版密度正确显现！
    let soco_force_full_canvas = layer.solid_color().is_some()
        && layer.mask_data().map_or(false, |m| {
            let v_expands = m.vector_mask_feather.map_or(false, |f| f > 0.05)
                || m.vector_mask_density.map_or(false, |d| d < 255);
            let u_expands_no_vmsk = !layer.has_vector_mask()
                && (m.user_mask_feather.map_or(false, |f| f > 0.05)
                    || m.user_mask_density.map_or(false, |d| d < 255));
            v_expands || u_expands_no_vmsk
        });

    let is_generated_fill;
    let (mut bitmap, mut bw, mut bh, mut bleft, mut btop) =
        if !soco_force_full_canvas && layer_width > 0 && layer_height > 0 {
            is_generated_fill = false;
            let right: i32 = left.saturating_add(layer_width);
            let bottom: i32 = top.saturating_add(layer_height);

            let clipped_left = left.clamp(0, canvas_w);
            let clipped_top = top.clamp(0, canvas_h);
            let clipped_right = right.clamp(0, canvas_w);
            let clipped_bottom = bottom.clamp(0, canvas_h);
            let clipped_width = clipped_right - clipped_left;
            let clipped_height = clipped_bottom - clipped_top;
            if clipped_width <= 0 || clipped_height <= 0 {
                return None;
            }

            let src_w = layer_width as usize;
            let src_h = layer_height as usize;
            let src_offset_x = (clipped_left - left).max(0) as usize;
            let src_offset_y = (clipped_top - top).max(0) as usize;
            let out_w = clipped_width as usize;
            let out_h = clipped_height as usize;

            let (c0, c1, c2, c3) = match color_mode {
                psd::ColorMode::Rgb | psd::ColorMode::Lab => (
                    layer.channel_bytes(psd::PsdChannelKind::Red),
                    layer.channel_bytes(psd::PsdChannelKind::Green),
                    layer.channel_bytes(psd::PsdChannelKind::Blue),
                    None,
                ),
                psd::ColorMode::Cmyk => (
                    layer.channel_bytes(psd::PsdChannelKind::Red),
                    layer.channel_bytes(psd::PsdChannelKind::Green),
                    layer.channel_bytes(psd::PsdChannelKind::Blue),
                    layer.channel_bytes(psd::PsdChannelKind::Extra(3)),
                ),
                psd::ColorMode::Grayscale
                | psd::ColorMode::Duotone
                | psd::ColorMode::Bitmap
                | psd::ColorMode::Indexed
                | psd::ColorMode::Multichannel => (
                    layer.channel_bytes(psd::PsdChannelKind::Red),
                    None,
                    None,
                    None,
                ),
            };
            let alpha = layer.channel_bytes(psd::PsdChannelKind::TransparencyMask);

            let bmp = decode_planes_to_rgba(
                color_mode,
                depth,
                color_mode_data,
                icc,
                [c0.as_deref(), c1.as_deref(), c2.as_deref(), c3.as_deref()],
                alpha.as_deref(),
                src_w,
                src_h,
                src_offset_x,
                src_offset_y,
                out_w,
                out_h,
            )?;
            (
                bmp,
                clipped_width,
                clipped_height,
                clipped_left,
                clipped_top,
            )
        } else if let Some([r, g, b]) = layer.solid_color() {
            is_generated_fill = true;
            // SoCo 纯色填充层：生成全画布纯色 RGBA（32-bit 浮点线性 RGB 经 f32 ICC 或 sRGB TRC 编码）
            let pixel_count = cw.checked_mul(ch)?;
            let mut single = [r, g, b, 255];
            if depth == psd::PsdDepth::ThirtyTwo && color_mode == psd::ColorMode::Rgb {
                let rgb_f32 = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
                if let Some(out) = icc.and_then(|c| c.convert_f32_rgb_to_srgb_u8(&rgb_f32)) {
                    single[0] = out[0];
                    single[1] = out[1];
                    single[2] = out[2];
                } else {
                    single[0] = linear_f32_to_srgb_u8(rgb_f32[0]);
                    single[1] = linear_f32_to_srgb_u8(rgb_f32[1]);
                    single[2] = linear_f32_to_srgb_u8(rgb_f32[2]);
                }
            } else if let Some(conv) = icc {
                conv.convert_rgba_in_place(&mut single);
            }
            let mut bmp = vec![0u8; pixel_count.checked_mul(4)?];
            for px in bmp.chunks_exact_mut(4) {
                px[0] = single[0];
                px[1] = single[1];
                px[2] = single[2];
                px[3] = 255;
            }
            (bmp, canvas_w, canvas_h, 0, 0)
        } else if let Some(grad) = layer.gradient_fill() {
            is_generated_fill = true;
            // GdFl 渐变填充层：在文档原生色彩空间与位深下插值并经 ICC 转换为 sRGB RGBA
            let bmp = render_gradient_fill_rgba(grad, color_mode, depth, icc, cw, ch)?;
            (bmp, canvas_w, canvas_h, 0, 0)
        } else if let Some(pfill) = layer.pattern_fill() {
            is_generated_fill = true;
            // PtFl 图案填充层：从文档级 Patt/Pat2/Pat3 查找图案并按比例/相位平铺
            let pat = psd.pattern_by_id(&pfill.pattern_id, &pfill.pattern_name)?;
            let bmp = render_pattern_rgba(pat, pfill, cw, ch, 0.0, 0.0, icc)?;
            (bmp, canvas_w, canvas_h, 0, 0)
        } else {
            return None;
        };

    // 分离构造用户光栅蒙版与矢量蒙版（支持 -3/-2 独立羽化与密度，以及 lmgm/vmgm 蒙版隐藏效果）
    let has_fx = layer_has_active_effects(layer);
    let (pre_mask, post_fx_mask) =
        build_layer_masks_for_fx(psd, layer, cw, ch, is_generated_fill, has_fx);

    // 对于带矢量形状的渐变/图案填充层（GdFl/PtFl + vmsk + 特效），Photoshop 图层样式轮廓由
    // 矢量蒙版 * 前置用户蒙版 决定，不受渐变内部透明度停靠点影响！
    let fx_shape_alpha =
        if has_fx && (layer.gradient_fill().is_some() || layer.pattern_fill().is_some()) {
            if let Some(vmsk) = layer
                .vector_mask()
                .filter(|v| !v.disabled && (!v.subpaths.is_empty() || v.initial_fill_rule != 0))
            {
                let mut sa = rasterize_vector_mask(vmsk, cw, ch);
                if let Some(md) = layer.mask_data() {
                    let vf = md.vector_mask_feather.unwrap_or(0.0);
                    let vd = md.vector_mask_density.unwrap_or(255);
                    apply_feather_and_density(&mut sa, cw, ch, vf, vd);
                }
                if let Some(ref pm) = pre_mask {
                    for (dst, &m) in sa.iter_mut().zip(pm.iter()) {
                        *dst = ((*dst as u32 * m as u32 + 127) / 255) as u8;
                    }
                }
                Some(sa)
            } else {
                None
            }
        } else {
            None
        };

    if let Some(mask_plane) = pre_mask {
        let bw_u = bw as usize;
        let bh_u = bh as usize;
        for y in 0..bh_u {
            let cy = (btop + y as i32) as usize;
            let mask_row = cy * cw;
            let dst_row = y * bw_u * 4;
            for x in 0..bw_u {
                let cx = (bleft + x as i32) as usize;
                let m = mask_plane[mask_row + cx] as u32;
                let ai = dst_row + x * 4 + 3;
                bitmap[ai] = ((bitmap[ai] as u32 * m + 127) / 255) as u8;
            }
        }
        let _ = (&mut bw, &mut bh, &mut bleft, &mut btop);
    }

    Some(DecodedLayer {
        name: layer.name().to_string(),
        visible: layer.visible(),
        opacity: layer.opacity(),
        fill_opacity: layer.fill_opacity(),
        knockout: layer.knockout(),
        blend_clipped_elements: layer.blend_clipped_elements(),
        blend_interior_effects_as_group: layer.blend_interior_effects_as_group(),
        clipping_mask: layer.is_clipping_mask(),
        blend_mode_key: String::from_utf8_lossy(&layer.blend_mode_key()).to_string(),
        bitmap,
        bitmap_width: bw,
        bitmap_height: bh,
        bitmap_left: bleft,
        bitmap_top: btop,
        post_fx_mask,
        fx_shape_alpha,
    })
}


pub(super) fn decode_image_data_section(
    psd: &psd::Psd,
    icc: Option<&PsdIccConverter>,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    let color_mode = psd.color_mode();
    let depth = psd.depth();
    let has_merged_alpha = psd.has_merged_alpha();

    let (c0, c1, c2, c3, alpha) = match color_mode {
        psd::ColorMode::Rgb | psd::ColorMode::Lab => (
            psd.image_data_channel_bytes(0),
            psd.image_data_channel_bytes(1),
            psd.image_data_channel_bytes(2),
            None,
            if has_merged_alpha {
                psd.image_data_channel_bytes(3)
            } else {
                None
            },
        ),
        psd::ColorMode::Cmyk => (
            psd.image_data_channel_bytes(0),
            psd.image_data_channel_bytes(1),
            psd.image_data_channel_bytes(2),
            psd.image_data_channel_bytes(3),
            if has_merged_alpha {
                psd.image_data_channel_bytes(4)
            } else {
                None
            },
        ),
        psd::ColorMode::Grayscale | psd::ColorMode::Duotone => (
            psd.image_data_channel_bytes(0),
            None,
            None,
            None,
            if has_merged_alpha {
                psd.image_data_channel_bytes(1)
            } else {
                None
            },
        ),
        psd::ColorMode::Bitmap => (psd.image_data_channel_bytes(0), None, None, None, None),
        psd::ColorMode::Indexed => (
            psd.image_data_channel_bytes(0),
            None,
            None,
            None,
            if has_merged_alpha {
                psd.image_data_channel_bytes(1)
            } else {
                None
            },
        ),
        psd::ColorMode::Multichannel => (psd.image_data_channel_bytes(0), None, None, None, None),
    };

    decode_planes_to_rgba(
        color_mode,
        depth,
        psd.color_mode_data(),
        icc,
        [c0.as_deref(), c1.as_deref(), c2.as_deref(), c3.as_deref()],
        alpha.as_deref(),
        width,
        height,
        0,
        0,
        width,
        height,
    )
    .ok_or_else(|| "解码 0 图层 Image Data Section 失败（尺寸溢出）".to_string())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn decode_planes_to_rgba(
    color_mode: psd::ColorMode,
    depth: psd::PsdDepth,
    color_mode_data: &[u8],
    icc: Option<&PsdIccConverter>,
    channels: [Option<&[u8]>; 4],
    alpha: Option<&[u8]>,
    src_w: usize,
    src_h: usize,
    src_offset_x: usize,
    src_offset_y: usize,
    out_w: usize,
    out_h: usize,
) -> Option<Vec<u8>> {
    let row_bytes_out = out_w.checked_mul(4)?;
    let dest_len = row_bytes_out.checked_mul(out_h)?;
    let mut bitmap = vec![0u8; dest_len];
    let pixel_count = out_w.checked_mul(out_h)?;
    let src_bounds_ok = src_offset_x
        .checked_add(out_w)
        .map_or(false, |end_x| end_x <= src_w)
        && src_offset_y
            .checked_add(out_h)
            .map_or(false, |end_y| end_y <= src_h);

    // Fast path: 8-bit RGB
    if color_mode == psd::ColorMode::Rgb && depth == psd::PsdDepth::Eight && src_bounds_ok {
        let plane_len = src_w.checked_mul(src_h)?;
        let r_ch = channels[0];
        let g_ch = channels[1];
        let b_ch = channels[2];

        let r_ok = r_ch.map_or(false, |s| s.len() >= plane_len);
        let g_ok = g_ch.map_or(false, |s| s.len() >= plane_len);
        let b_ok = b_ch.map_or(false, |s| s.len() >= plane_len);
        let a_ok = alpha.map_or(true, |s| s.len() >= plane_len);

        if r_ok && g_ok && b_ok && a_ok {
            let red = r_ch.unwrap();
            let green = g_ch.unwrap();
            let blue = b_ch.unwrap();
            for y in 0..out_h {
                let src_row_start = (src_offset_y + y) * src_w + src_offset_x;
                let dst_row = &mut bitmap[y * row_bytes_out..(y + 1) * row_bytes_out];
                match alpha {
                    Some(a_plane) => {
                        for x in 0..out_w {
                            let si = src_row_start + x;
                            let di = x * 4;
                            dst_row[di] = red[si];
                            dst_row[di + 1] = green[si];
                            dst_row[di + 2] = blue[si];
                            dst_row[di + 3] = a_plane[si];
                        }
                    }
                    None => {
                        for x in 0..out_w {
                            let si = src_row_start + x;
                            let di = x * 4;
                            dst_row[di] = red[si];
                            dst_row[di + 1] = green[si];
                            dst_row[di + 2] = blue[si];
                            dst_row[di + 3] = 255;
                        }
                    }
                }
            }
            if let Some(conv) = icc {
                conv.convert_rgba_in_place(&mut bitmap);
            }
            return Some(bitmap);
        }
    }

    let src_row_bytes = depth.row_bytes(src_w as u32);

    // 32-bit 浮点 RGB / Grayscale 带内嵌 ICC 时：直接对原始浮点做 ICC -> sRGB 变换，避免重复 Gamma！
    if depth == psd::PsdDepth::ThirtyTwo && src_bounds_ok {
        if let Some(conv) = icc {
            if conv.has_f32_transform() {
                if color_mode == psd::ColorMode::Rgb {
                    let mut rgb_f32 = Vec::with_capacity(pixel_count * 3);
                    for y in 0..out_h {
                        let sy = src_offset_y + y;
                        let dst_row = &mut bitmap[y * row_bytes_out..(y + 1) * row_bytes_out];
                        for x in 0..out_w {
                            let sx = src_offset_x + x;
                            let a_u8 = match alpha {
                                Some(a_plane) => {
                                    sample_alpha_u8(a_plane, sx, sy, src_w, src_row_bytes, depth)
                                }
                                None => 255,
                            };
                            dst_row[x * 4 + 3] = a_u8;
                            rgb_f32.push(
                                sample_norm_f32(
                                    channels[0],
                                    sx,
                                    sy,
                                    src_w,
                                    src_row_bytes,
                                    depth,
                                    0.0,
                                )
                                .clamp(0.0, 1.0),
                            );
                            rgb_f32.push(
                                sample_norm_f32(
                                    channels[1],
                                    sx,
                                    sy,
                                    src_w,
                                    src_row_bytes,
                                    depth,
                                    0.0,
                                )
                                .clamp(0.0, 1.0),
                            );
                            rgb_f32.push(
                                sample_norm_f32(
                                    channels[2],
                                    sx,
                                    sy,
                                    src_w,
                                    src_row_bytes,
                                    depth,
                                    0.0,
                                )
                                .clamp(0.0, 1.0),
                            );
                        }
                    }
                    if let Some(srgb) = conv.convert_f32_rgb_to_srgb_u8(&rgb_f32) {
                        for (px, out) in bitmap.chunks_exact_mut(4).zip(srgb.chunks_exact(3)) {
                            px[0] = out[0];
                            px[1] = out[1];
                            px[2] = out[2];
                        }
                        return Some(bitmap);
                    }
                } else if matches!(
                    color_mode,
                    psd::ColorMode::Grayscale | psd::ColorMode::Duotone
                ) {
                    let mut gray_f32 = Vec::with_capacity(pixel_count);
                    for y in 0..out_h {
                        let sy = src_offset_y + y;
                        let dst_row = &mut bitmap[y * row_bytes_out..(y + 1) * row_bytes_out];
                        for x in 0..out_w {
                            let sx = src_offset_x + x;
                            let a_u8 = match alpha {
                                Some(a_plane) => {
                                    sample_alpha_u8(a_plane, sx, sy, src_w, src_row_bytes, depth)
                                }
                                None => 255,
                            };
                            dst_row[x * 4 + 3] = a_u8;
                            gray_f32.push(
                                sample_norm_f32(
                                    channels[0],
                                    sx,
                                    sy,
                                    src_w,
                                    src_row_bytes,
                                    depth,
                                    0.0,
                                )
                                .clamp(0.0, 1.0),
                            );
                        }
                    }
                    if let Some(srgb) = conv.convert_f32_gray_to_srgb_u8(&gray_f32) {
                        for (px, out) in bitmap.chunks_exact_mut(4).zip(srgb.chunks_exact(3)) {
                            px[0] = out[0];
                            px[1] = out[1];
                            px[2] = out[2];
                        }
                        return Some(bitmap);
                    }
                }
            }
        }
    }

    // CMYK 带内嵌 ICC Profile 时：批量转为标准油墨量 CMYK8 并经 moxcms ICC -> sRGB 精确转换
    if color_mode == psd::ColorMode::Cmyk && src_bounds_ok {
        if let Some(conv) = icc {
            let mut cmyk_ink = Vec::with_capacity(pixel_count * 4);
            for y in 0..out_h {
                let sy = src_offset_y + y;
                let dst_row = &mut bitmap[y * row_bytes_out..(y + 1) * row_bytes_out];
                for x in 0..out_w {
                    let sx = src_offset_x + x;
                    let a_u8 = match alpha {
                        Some(a_plane) => {
                            sample_alpha_u8(a_plane, sx, sy, src_w, src_row_bytes, depth)
                        }
                        None => 255,
                    };
                    dst_row[x * 4 + 3] = a_u8;
                    let c_psd =
                        sample_raw_u8(channels[0], sx, sy, src_w, src_row_bytes, depth, 255);
                    let m_psd =
                        sample_raw_u8(channels[1], sx, sy, src_w, src_row_bytes, depth, 255);
                    let y_psd =
                        sample_raw_u8(channels[2], sx, sy, src_w, src_row_bytes, depth, 255);
                    let k_psd =
                        sample_raw_u8(channels[3], sx, sy, src_w, src_row_bytes, depth, 255);
                    cmyk_ink.push(255 - c_psd);
                    cmyk_ink.push(255 - m_psd);
                    cmyk_ink.push(255 - y_psd);
                    cmyk_ink.push(255 - k_psd);
                }
            }
            if let Some(srgb) = conv.convert_cmyk_ink_to_rgb(&cmyk_ink) {
                for (px, out) in bitmap.chunks_exact_mut(4).zip(srgb.chunks_exact(3)) {
                    px[0] = out[0];
                    px[1] = out[1];
                    px[2] = out[2];
                }
                return Some(bitmap);
            }
        }
    }

    // Lab 带内嵌 ICC Profile 时：批量经 moxcms ICC -> sRGB 转换
    if color_mode == psd::ColorMode::Lab && src_bounds_ok {
        if let Some(conv) = icc {
            let mut lab_u8 = Vec::with_capacity(pixel_count * 3);
            for y in 0..out_h {
                let sy = src_offset_y + y;
                let dst_row = &mut bitmap[y * row_bytes_out..(y + 1) * row_bytes_out];
                for x in 0..out_w {
                    let sx = src_offset_x + x;
                    let a_u8 = match alpha {
                        Some(a_plane) => {
                            sample_alpha_u8(a_plane, sx, sy, src_w, src_row_bytes, depth)
                        }
                        None => 255,
                    };
                    dst_row[x * 4 + 3] = a_u8;
                    let (l_val, a_val, b_val) =
                        sample_lab(channels[0], channels[1], channels[2], sx, sy, src_w, depth);
                    lab_u8.push((l_val * 2.55).round().clamp(0.0, 255.0) as u8);
                    lab_u8.push((a_val + 128.0).round().clamp(0.0, 255.0) as u8);
                    lab_u8.push((b_val + 128.0).round().clamp(0.0, 255.0) as u8);
                }
            }
            if let Some(srgb) = conv.convert_lab_u8_to_rgb(&lab_u8) {
                for (px, out) in bitmap.chunks_exact_mut(4).zip(srgb.chunks_exact(3)) {
                    px[0] = out[0];
                    px[1] = out[1];
                    px[2] = out[2];
                }
                return Some(bitmap);
            }
        }
    }

    for y in 0..out_h {
        let Some(sy) = src_offset_y.checked_add(y) else {
            continue;
        };
        if sy >= src_h {
            continue;
        }
        let dst_row = &mut bitmap[y * row_bytes_out..(y + 1) * row_bytes_out];

        for x in 0..out_w {
            let Some(sx) = src_offset_x.checked_add(x) else {
                continue;
            };
            if sx >= src_w {
                continue;
            }
            let a_u8 = match alpha {
                Some(a_plane) => sample_alpha_u8(a_plane, sx, sy, src_w, src_row_bytes, depth),
                None => 255,
            };

            let (r, g, b) = match color_mode {
                psd::ColorMode::Rgb => {
                    let r = sample_color_u8(channels[0], sx, sy, src_w, src_row_bytes, depth, 0);
                    let g = sample_color_u8(channels[1], sx, sy, src_w, src_row_bytes, depth, 0);
                    let b = sample_color_u8(channels[2], sx, sy, src_w, src_row_bytes, depth, 0);
                    (r, g, b)
                }
                psd::ColorMode::Grayscale
                | psd::ColorMode::Duotone
                | psd::ColorMode::Multichannel => {
                    let v = sample_color_u8(channels[0], sx, sy, src_w, src_row_bytes, depth, 0);
                    (v, v, v)
                }
                psd::ColorMode::Bitmap => {
                    let v = sample_bitmap_u8(channels[0], sx, sy, src_row_bytes);
                    (v, v, v)
                }
                psd::ColorMode::Indexed => {
                    let idx =
                        sample_raw_u8(channels[0], sx, sy, src_w, src_row_bytes, depth, 0) as usize;
                    if color_mode_data.len() >= 768 {
                        (
                            color_mode_data[idx],
                            color_mode_data[256 + idx],
                            color_mode_data[512 + idx],
                        )
                    } else {
                        let v = idx as u8;
                        (v, v, v)
                    }
                }
                psd::ColorMode::Cmyk => {
                    // PSD CMYK 通道值反相：255(1.0)=0% 油墨，0(0.0)=100% 油墨
                    let ch0 =
                        sample_norm_f32(channels[0], sx, sy, src_w, src_row_bytes, depth, 1.0);
                    let ch1 =
                        sample_norm_f32(channels[1], sx, sy, src_w, src_row_bytes, depth, 1.0);
                    let ch2 =
                        sample_norm_f32(channels[2], sx, sy, src_w, src_row_bytes, depth, 1.0);
                    let ch3 =
                        sample_norm_f32(channels[3], sx, sy, src_w, src_row_bytes, depth, 1.0);
                    let c = 1.0 - ch0;
                    let m = 1.0 - ch1;
                    let y_ink = 1.0 - ch2;
                    let k = 1.0 - ch3;
                    let r = ((1.0 - c) * (1.0 - k)).clamp(0.0, 1.0);
                    let g = ((1.0 - m) * (1.0 - k)).clamp(0.0, 1.0);
                    let b = ((1.0 - y_ink) * (1.0 - k)).clamp(0.0, 1.0);
                    (
                        (r * 255.0).round() as u8,
                        (g * 255.0).round() as u8,
                        (b * 255.0).round() as u8,
                    )
                }
                psd::ColorMode::Lab => {
                    let (l_val, a_val, b_val) =
                        sample_lab(channels[0], channels[1], channels[2], sx, sy, src_w, depth);
                    lab_d50_to_srgb_u8(l_val, a_val, b_val)
                }
            };

            let di = x * 4;
            dst_row[di] = r;
            dst_row[di + 1] = g;
            dst_row[di + 2] = b;
            dst_row[di + 3] = a_u8;
        }
    }

    if let Some(conv) = icc {
        if matches!(
            color_mode,
            psd::ColorMode::Rgb
                | psd::ColorMode::Grayscale
                | psd::ColorMode::Duotone
                | psd::ColorMode::Indexed
        ) {
            conv.convert_rgba_in_place(&mut bitmap);
        }
    }

    Some(bitmap)
}


#[inline]
pub(super) fn u16_to_u8(v: u16) -> u8 {
    (((v as u32) * 255 + 32767) / 65535) as u8
}

#[inline]
fn linear_to_u8(v: f32) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    if v >= 1.0 {
        return 255;
    }
    (v * 255.0).round() as u8
}

#[inline]
fn linear_to_srgb_u8(v: f32) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    if v >= 1.0 {
        return 255;
    }
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn sample_bitmap_u8(ch: Option<&[u8]>, sx: usize, sy: usize, row_bytes: usize) -> u8 {
    let Some(buf) = ch else {
        return 255;
    };
    let byte_idx = sy * row_bytes + (sx >> 3);
    let Some(&byte) = buf.get(byte_idx) else {
        return 255;
    };
    let bit = (byte >> (7 - (sx & 7))) & 1;
    // PSD 1-bit Bitmap: 0 = 白 (255), 1 = 黑 (0)
    if bit == 0 { 255 } else { 0 }
}

#[inline]
fn sample_color_u8(
    ch: Option<&[u8]>,
    sx: usize,
    sy: usize,
    src_w: usize,
    row_bytes: usize,
    depth: psd::PsdDepth,
    default_val: u8,
) -> u8 {
    let Some(buf) = ch else {
        return default_val;
    };
    match depth {
        psd::PsdDepth::One => sample_bitmap_u8(Some(buf), sx, sy, row_bytes),
        psd::PsdDepth::Eight => buf.get(sy * src_w + sx).copied().unwrap_or(default_val),
        psd::PsdDepth::Sixteen => {
            let idx = (sy * src_w + sx) * 2;
            if idx + 1 < buf.len() {
                u16_to_u8(u16::from_be_bytes([buf[idx], buf[idx + 1]]))
            } else {
                default_val
            }
        }
        psd::PsdDepth::ThirtyTwo => {
            let idx = (sy * src_w + sx) * 4;
            if idx + 3 < buf.len() {
                let f = f32::from_be_bytes([buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]);
                linear_to_srgb_u8(f)
            } else {
                default_val
            }
        }
    }
}

#[inline]
pub(super) fn sample_raw_u8(
    ch: Option<&[u8]>,
    sx: usize,
    sy: usize,
    src_w: usize,
    row_bytes: usize,
    depth: psd::PsdDepth,
    default_val: u8,
) -> u8 {
    let Some(buf) = ch else {
        return default_val;
    };
    match depth {
        psd::PsdDepth::One => sample_bitmap_u8(Some(buf), sx, sy, row_bytes),
        psd::PsdDepth::Eight => buf.get(sy * src_w + sx).copied().unwrap_or(default_val),
        psd::PsdDepth::Sixteen => {
            let idx = (sy * src_w + sx) * 2;
            if idx + 1 < buf.len() {
                u16_to_u8(u16::from_be_bytes([buf[idx], buf[idx + 1]]))
            } else {
                default_val
            }
        }
        psd::PsdDepth::ThirtyTwo => {
            let idx = (sy * src_w + sx) * 4;
            if idx + 3 < buf.len() {
                let f = f32::from_be_bytes([buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]);
                linear_to_u8(f)
            } else {
                default_val
            }
        }
    }
}

#[inline]
pub(super) fn sample_alpha_u8(
    buf: &[u8],
    sx: usize,
    sy: usize,
    src_w: usize,
    row_bytes: usize,
    depth: psd::PsdDepth,
) -> u8 {
    match depth {
        psd::PsdDepth::One => sample_bitmap_u8(Some(buf), sx, sy, row_bytes),
        psd::PsdDepth::Eight => buf.get(sy * src_w + sx).copied().unwrap_or(255),
        psd::PsdDepth::Sixteen => {
            let idx = (sy * src_w + sx) * 2;
            if idx + 1 < buf.len() {
                u16_to_u8(u16::from_be_bytes([buf[idx], buf[idx + 1]]))
            } else {
                255
            }
        }
        psd::PsdDepth::ThirtyTwo => {
            let idx = (sy * src_w + sx) * 4;
            if idx + 3 < buf.len() {
                let f = f32::from_be_bytes([buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]);
                // Alpha 通道始终为线性透明度，不做 sRGB gamma 映射
                linear_to_u8(f)
            } else {
                255
            }
        }
    }
}

#[inline]
fn sample_norm_f32(
    ch: Option<&[u8]>,
    sx: usize,
    sy: usize,
    src_w: usize,
    row_bytes: usize,
    depth: psd::PsdDepth,
    default_val: f32,
) -> f32 {
    let Some(buf) = ch else {
        return default_val;
    };
    match depth {
        psd::PsdDepth::One => {
            let v = sample_bitmap_u8(Some(buf), sx, sy, row_bytes);
            (v as f32) / 255.0
        }
        psd::PsdDepth::Eight => buf
            .get(sy * src_w + sx)
            .map(|&v| (v as f32) / 255.0)
            .unwrap_or(default_val),
        psd::PsdDepth::Sixteen => {
            let idx = (sy * src_w + sx) * 2;
            if idx + 1 < buf.len() {
                let v = u16::from_be_bytes([buf[idx], buf[idx + 1]]);
                (v as f32) / 65535.0
            } else {
                default_val
            }
        }
        psd::PsdDepth::ThirtyTwo => {
            let idx = (sy * src_w + sx) * 4;
            if idx + 3 < buf.len() {
                let f = f32::from_be_bytes([buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]);
                if f.is_finite() { f } else { default_val }
            } else {
                default_val
            }
        }
    }
}

#[inline]
fn sample_lab(
    ch_l: Option<&[u8]>,
    ch_a: Option<&[u8]>,
    ch_b: Option<&[u8]>,
    sx: usize,
    sy: usize,
    src_w: usize,
    depth: psd::PsdDepth,
) -> (f32, f32, f32) {
    let pixel = sy * src_w + sx;
    match depth {
        psd::PsdDepth::Eight | psd::PsdDepth::One => {
            let l = ch_l
                .and_then(|b| b.get(pixel).copied())
                .map(|v| (v as f32) * (100.0 / 255.0))
                .unwrap_or(0.0);
            let a = ch_a
                .and_then(|b| b.get(pixel).copied())
                .map(|v| (v as f32) - 128.0)
                .unwrap_or(0.0);
            let b = ch_b
                .and_then(|b| b.get(pixel).copied())
                .map(|v| (v as f32) - 128.0)
                .unwrap_or(0.0);
            (l, a, b)
        }
        psd::PsdDepth::Sixteen => {
            let idx = pixel * 2;
            let read_u16 = |ch: Option<&[u8]>| -> Option<u16> {
                let buf = ch?;
                if idx + 1 < buf.len() {
                    Some(u16::from_be_bytes([buf[idx], buf[idx + 1]]))
                } else {
                    None
                }
            };
            let l = read_u16(ch_l)
                .map(|v| (v as f32 / 65535.0) * 100.0)
                .unwrap_or(0.0);
            // Photoshop 16-bit Lab: a/b 范围 0..65535，中点 32768 对应 0
            let a = read_u16(ch_a)
                .map(|v| (v as f32 / 256.0) - 128.0)
                .unwrap_or(0.0);
            let b = read_u16(ch_b)
                .map(|v| (v as f32 / 256.0) - 128.0)
                .unwrap_or(0.0);
            (l, a, b)
        }
        psd::PsdDepth::ThirtyTwo => {
            let idx = pixel * 4;
            let read_f32 = |ch: Option<&[u8]>| -> Option<f32> {
                let buf = ch?;
                if idx + 3 < buf.len() {
                    let f =
                        f32::from_be_bytes([buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]);
                    if f.is_finite() { Some(f) } else { None }
                } else {
                    None
                }
            };
            (
                read_f32(ch_l).unwrap_or(0.0),
                read_f32(ch_a).unwrap_or(0.0),
                read_f32(ch_b).unwrap_or(0.0),
            )
        }
    }
}

/// D50 CIE Lab -> D50 XYZ -> Bradford chromatic adaptation (D50 -> D65) -> linear sRGB -> sRGB u8.
#[inline]
pub(super) fn lab_d50_to_srgb_u8(l: f32, a: f32, b: f32) -> (u8, u8, u8) {
    const DELTA: f32 = 6.0 / 29.0;
    const DELTA_SQ_3: f32 = 3.0 * DELTA * DELTA;
    const FOUR_29: f32 = 4.0 / 29.0;

    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;

    let f_inv = |t: f32| -> f32 {
        if t > DELTA {
            t * t * t
        } else {
            DELTA_SQ_3 * (t - FOUR_29)
        }
    };

    // D50 reference white (ICC / Photoshop)
    let x50 = 0.964_22 * f_inv(fx);
    let y50 = 1.000_00 * f_inv(fy);
    let z50 = 0.825_21 * f_inv(fz);

    // Bradford chromatic adaptation D50 -> D65
    let x65 = 0.955_576_6 * x50 - 0.023_039_3 * y50 + 0.063_163_6 * z50;
    let y65 = -0.028_289_5 * x50 + 1.009_941_6 * y50 + 0.021_007_7 * z50;
    let z65 = 0.012_298_2 * x50 - 0.020_483_0 * y50 + 1.329_909_8 * z50;

    // D65 XYZ -> linear sRGB
    let rl = 3.240_454_2 * x65 - 1.537_138_5 * y65 - 0.498_531_4 * z65;
    let gl = -0.969_266_0 * x65 + 1.876_010_8 * y65 + 0.041_556_0 * z65;
    let bl = 0.055_643_4 * x65 - 0.204_025_9 * y65 + 1.057_225_2 * z65;

    (
        linear_to_srgb_u8(rl),
        linear_to_srgb_u8(gl),
        linear_to_srgb_u8(bl),
    )
}

