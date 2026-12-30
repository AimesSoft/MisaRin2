use crate::psd_adjustments::PreparedAdjustment;
use crate::psd_icc::PsdIccConverter;

use super::decode::{sample_alpha_u8, sample_raw_u8};
use super::emit::build_adjustment_mask_plane;
use super::mask::build_group_mask_plane;
use super::tree::{layer_is_adjustment, node_is_clipping, node_is_visible};

// ---------------------------------------------------------------------------
// 原生 CMYK 空间合成与调整图层管线（确保 CMYK 调整图层严格按 C/M/Y/K 通道语义生效，
// 最终统一通过内嵌 CMYK ICC -> sRGB 转换输出）
// ---------------------------------------------------------------------------

/// 将包含可见调整图层的 CMYK 文档在原生 CMYK 通道空间合成并转为 sRGB ARGB。
pub(super) fn render_cmyk_document_to_argb(
    psd: &psd::Psd,
    tree: &[psd::PsdNode],
    icc: Option<&PsdIccConverter>,
    width: usize,
    height: usize,
) -> Vec<u32> {
    let pixel_count = width * height;
    // 每个像素 5 字节：[c_psd, m_psd, y_psd, k_psd, alpha]，其中 255 = 0% ink, 0 = 100% ink
    let mut canvas = vec![0u8; pixel_count * 5];
    render_cmyk_siblings_into(psd, tree, width, height, &mut canvas);

    let mut out = vec![0u32; pixel_count];
    if let Some(conv) = icc {
        let mut cmyk_ink = Vec::with_capacity(pixel_count * 4);
        for px in canvas.chunks_exact(5) {
            cmyk_ink.push(255 - px[0]);
            cmyk_ink.push(255 - px[1]);
            cmyk_ink.push(255 - px[2]);
            cmyk_ink.push(255 - px[3]);
        }
        if let Some(srgb) = conv.convert_cmyk_ink_to_rgb(&cmyk_ink) {
            for (i, (px, rgb)) in canvas.chunks_exact(5).zip(srgb.chunks_exact(3)).enumerate() {
                let a = px[4] as u32;
                if a == 0 {
                    continue;
                }
                out[i] =
                    (a << 24) | ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
            }
            return out;
        }
    }

    // 无 ICC 或转换失败时的数学公式回落
    for (i, px) in canvas.chunks_exact(5).enumerate() {
        let a = px[4] as u32;
        if a == 0 {
            continue;
        }
        let kf = px[3] as f64 / 255.0;
        let r = (px[0] as f64 * kf).round().clamp(0.0, 255.0) as u32;
        let g = (px[1] as f64 * kf).round().clamp(0.0, 255.0) as u32;
        let b = (px[2] as f64 * kf).round().clamp(0.0, 255.0) as u32;
        out[i] = (a << 24) | (r << 16) | (g << 8) | b;
    }
    out
}

fn decode_cmyk_layer_canvas(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    width: usize,
    height: usize,
) -> Option<Vec<u8>> {
    let depth = psd.depth();
    let lw = i32::try_from(layer.width()).ok()?;
    let lh = i32::try_from(layer.height()).ok()?;
    let mut buf = vec![0u8; width * height * 5];

    if lw > 0 && lh > 0 {
        let left = layer.layer_left();
        let top = layer.layer_top();
        let right = left.saturating_add(lw);
        let bottom = top.saturating_add(lh);
        let cl = left.clamp(0, width as i32);
        let ct = top.clamp(0, height as i32);
        let cr = right.clamp(0, width as i32);
        let cb = bottom.clamp(0, height as i32);
        if cr <= cl || cb <= ct {
            return None;
        }
        let src_w = lw as usize;
        let src_row_bytes = depth.row_bytes(src_w as u32);
        let c0 = layer.channel_bytes(psd::PsdChannelKind::Red);
        let c1 = layer.channel_bytes(psd::PsdChannelKind::Green);
        let c2 = layer.channel_bytes(psd::PsdChannelKind::Blue);
        let c3 = layer.channel_bytes(psd::PsdChannelKind::Extra(3));
        let alpha = layer.channel_bytes(psd::PsdChannelKind::TransparencyMask);

        for cy in ct..cb {
            let sy = (cy - top) as usize;
            let dst_row = (cy as usize) * width;
            for cx in cl..cr {
                let sx = (cx - left) as usize;
                let a = match alpha.as_deref() {
                    Some(ap) => sample_alpha_u8(ap, sx, sy, src_w, src_row_bytes, depth),
                    None => 255,
                };
                if a == 0 {
                    continue;
                }
                let di = (dst_row + cx as usize) * 5;
                buf[di] = sample_raw_u8(c0.as_deref(), sx, sy, src_w, src_row_bytes, depth, 255);
                buf[di + 1] =
                    sample_raw_u8(c1.as_deref(), sx, sy, src_w, src_row_bytes, depth, 255);
                buf[di + 2] =
                    sample_raw_u8(c2.as_deref(), sx, sy, src_w, src_row_bytes, depth, 255);
                buf[di + 3] =
                    sample_raw_u8(c3.as_deref(), sx, sy, src_w, src_row_bytes, depth, 255);
                buf[di + 4] = a;
            }
        }
    } else if let Some([r, g, b]) = layer.solid_color() {
        let rf = r as f64 / 255.0;
        let gf = g as f64 / 255.0;
        let bf = b as f64 / 255.0;
        let max_c = rf.max(gf).max(bf);
        let (c_psd, m_psd, y_psd, k_psd) = if max_c <= 1e-6 {
            (255u8, 255u8, 255u8, 0u8)
        } else {
            (
                (rf / max_c * 255.0).round().clamp(0.0, 255.0) as u8,
                (gf / max_c * 255.0).round().clamp(0.0, 255.0) as u8,
                (bf / max_c * 255.0).round().clamp(0.0, 255.0) as u8,
                (max_c * 255.0).round().clamp(0.0, 255.0) as u8,
            )
        };
        for px in buf.chunks_exact_mut(5) {
            px[0] = c_psd;
            px[1] = m_psd;
            px[2] = y_psd;
            px[3] = k_psd;
            px[4] = 255;
        }
    } else {
        return None;
    }

    if let Some(mask_plane) = build_adjustment_mask_plane(psd, layer, width, height) {
        for (px, &m) in buf.chunks_exact_mut(5).zip(mask_plane.iter()) {
            px[4] = ((px[4] as u32 * m as u32 + 127) / 255) as u8;
        }
    }

    Some(buf)
}

fn composite_cmyk_over(dst: &mut [u8], src: &[u8], opacity: f64) {
    if opacity <= 0.0 {
        return;
    }
    for (d, s) in dst.chunks_exact_mut(5).zip(src.chunks_exact(5)) {
        let sa = (s[4] as f64 / 255.0) * opacity;
        if sa <= 0.0 {
            continue;
        }
        let da = d[4] as f64 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            continue;
        }
        for ch in 0..4 {
            let v = (s[ch] as f64 * sa + d[ch] as f64 * da * (1.0 - sa)) / out_a;
            d[ch] = v.round().clamp(0.0, 255.0) as u8;
        }
        d[4] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

fn apply_cmyk_adjustment(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    buf: &mut [u8],
    width: usize,
    height: usize,
) {
    let Some(adj) = layer.adjustment() else {
        return;
    };
    if !layer.visible() {
        return;
    }
    let opa = (layer.opacity() as f64 / 255.0) * (layer.fill_opacity() as f64 / 255.0);
    if opa <= 0.0 {
        return;
    }
    let prep = PreparedAdjustment::prepare(adj, psd::ColorMode::Cmyk, None);
    let mask_plane = build_adjustment_mask_plane(psd, layer, width, height);

    for (idx, px) in buf.chunks_exact_mut(5).enumerate() {
        if px[4] == 0 {
            continue;
        }
        let m = mask_plane.as_ref().map_or(1.0, |mp| mp[idx] as f64 / 255.0);
        let t = (opa * m).clamp(0.0, 1.0);
        if t <= 0.0 {
            continue;
        }
        let (ac, am, ay, ak) = prep.apply_cmyk_psd(px[0], px[1], px[2], px[3]);
        if t >= 1.0 - 1e-6 {
            px[0] = ac;
            px[1] = am;
            px[2] = ay;
            px[3] = ak;
        } else {
            let inv = 1.0 - t;
            px[0] = (px[0] as f64 * inv + ac as f64 * t)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[1] = (px[1] as f64 * inv + am as f64 * t)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[2] = (px[2] as f64 * inv + ay as f64 * t)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[3] = (px[3] as f64 * inv + ak as f64 * t)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

fn render_cmyk_siblings_into(
    psd: &psd::Psd,
    top_down_nodes: &[psd::PsdNode],
    width: usize,
    height: usize,
    dst: &mut [u8],
) {
    let bottom_up: Vec<&psd::PsdNode> = top_down_nodes.iter().rev().collect();
    let mut i = 0usize;
    while i < bottom_up.len() {
        let base_node = bottom_up[i];
        i += 1;
        if node_is_clipping(psd, base_node) {
            continue;
        }
        let mut clipped_siblings: Vec<&psd::PsdNode> = Vec::new();
        while i < bottom_up.len() && node_is_clipping(psd, bottom_up[i]) {
            if node_is_visible(psd, bottom_up[i]) {
                clipped_siblings.push(bottom_up[i]);
            }
            i += 1;
        }
        if !node_is_visible(psd, base_node) {
            continue;
        }

        match base_node {
            psd::PsdNode::Group { group_id, children } => {
                let Some(group) = psd.groups().get(group_id) else {
                    render_cmyk_siblings_into(psd, children, width, height, dst);
                    continue;
                };
                let is_pt = group.blend_mode() == psd::BlendMode::PassThrough;
                let group_opa =
                    (group.opacity() as f64 / 255.0) * (group.fill_opacity() as f64 / 255.0);
                let group_mask = build_group_mask_plane(psd, group, width, height);

                if is_pt {
                    if group_opa >= 1.0 - 1e-6 && group_mask.is_none() {
                        render_cmyk_siblings_into(psd, children, width, height, dst);
                    } else {
                        let mut pt_buf = dst.to_vec();
                        render_cmyk_siblings_into(psd, children, width, height, &mut pt_buf);
                        for (idx, (d, p)) in dst
                            .chunks_exact_mut(5)
                            .zip(pt_buf.chunks_exact(5))
                            .enumerate()
                        {
                            let m = group_mask.as_ref().map_or(1.0, |mp| mp[idx] as f64 / 255.0);
                            let t = (group_opa * m).clamp(0.0, 1.0);
                            if t >= 1.0 - 1e-6 {
                                d.copy_from_slice(p);
                            } else if t > 0.0 {
                                let inv = 1.0 - t;
                                for ch in 0..5 {
                                    d[ch] = (d[ch] as f64 * inv + p[ch] as f64 * t)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8;
                                }
                            }
                        }
                    }
                } else {
                    let mut gbuf = vec![0u8; width * height * 5];
                    render_cmyk_siblings_into(psd, children, width, height, &mut gbuf);
                    if let Some(ref mp) = group_mask {
                        for (px, &m) in gbuf.chunks_exact_mut(5).zip(mp.iter()) {
                            px[4] = ((px[4] as u32 * m as u32 + 127) / 255) as u8;
                        }
                    }
                    for &cnode in &clipped_siblings {
                        if let psd::PsdNode::Layer(cidx) = cnode {
                            if let Some(clayer) = psd.layers().get(*cidx) {
                                if layer_is_adjustment(clayer) {
                                    apply_cmyk_adjustment(psd, clayer, &mut gbuf, width, height);
                                }
                            }
                        }
                    }
                    composite_cmyk_over(dst, &gbuf, group_opa);
                }
            }
            psd::PsdNode::Layer(idx) => {
                let Some(layer) = psd.layers().get(*idx) else {
                    continue;
                };
                if layer_is_adjustment(layer) {
                    apply_cmyk_adjustment(psd, layer, dst, width, height);
                    continue;
                }
                let Some(mut lbuf) = decode_cmyk_layer_canvas(psd, layer, width, height) else {
                    continue;
                };
                for &cnode in &clipped_siblings {
                    if let psd::PsdNode::Layer(cidx) = cnode {
                        if let Some(clayer) = psd.layers().get(*cidx) {
                            if layer_is_adjustment(clayer) {
                                apply_cmyk_adjustment(psd, clayer, &mut lbuf, width, height);
                            } else if let Some(cbuf) =
                                decode_cmyk_layer_canvas(psd, clayer, width, height)
                            {
                                let copa = (clayer.opacity() as f64 / 255.0)
                                    * (clayer.fill_opacity() as f64 / 255.0);
                                for (d, s) in lbuf.chunks_exact_mut(5).zip(cbuf.chunks_exact(5)) {
                                    if d[4] == 0 {
                                        continue;
                                    }
                                    let sa = (s[4] as f64 / 255.0) * copa;
                                    if sa <= 0.0 {
                                        continue;
                                    }
                                    let inv = 1.0 - sa;
                                    for ch in 0..4 {
                                        d[ch] = (d[ch] as f64 * inv + s[ch] as f64 * sa)
                                            .round()
                                            .clamp(0.0, 255.0)
                                            as u8;
                                    }
                                }
                            }
                        }
                    }
                }
                let opa = (layer.opacity() as f64 / 255.0) * (layer.fill_opacity() as f64 / 255.0);
                composite_cmyk_over(dst, &lbuf, opa);
            }
        }
    }
}

