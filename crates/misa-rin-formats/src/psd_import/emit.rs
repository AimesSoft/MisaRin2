use crate::blend::{blend_atop_rgb, is_special_fill_opacity_mode};
use crate::psd_adjustments::PreparedAdjustment;
use crate::psd_effects::{EffectContext, composite_layer_with_effects};
use crate::psd_icc::PsdIccConverter;
use crate::rin::CanvasLayerBlendMode;

use super::composite::{
    argb_buf_to_psd_layer, composite_source_normal, extract_shape_alpha_f32,
    render_sibling_nodes_into,
};
use super::decode::decode_planes_to_rgba;
use super::mask::{
    apply_feather_and_density, apply_mask_plane_to_argb, build_group_masks_for_fx,
    build_layer_mask_plane, rasterize_vector_mask,
};
use super::tree::{
    group_has_active_effects, group_has_effective_mask, layer_has_effective_mask,
    layer_is_adjustment, node_has_visible_content, node_is_clipping, node_is_visible,
};
use super::{DecodedLayer, PsdLayer};

pub(super) fn emit_nodes_bottom_up(
    psd: &psd::Psd,
    top_down_nodes: &[psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    width: usize,
    height: usize,
    parent_group_id: Option<&str>,
    out: &mut Vec<PsdLayer>,
) {
    // 转为自底向上顺序，便于按 Photoshop 剪贴组（base + 后续 clipping 节点）分组
    let bottom_up: Vec<&psd::PsdNode> = top_down_nodes.iter().rev().collect();
    let mut i = 0usize;
    while i < bottom_up.len() {
        let base_node = bottom_up[i];
        i += 1;

        if node_is_clipping(psd, base_node) {
            // 位于所有基底层之前的孤立剪贴节点，跳过
            continue;
        }

        // 收集紧随其上方的所有 clipping 兄弟节点
        let mut clipped_siblings: Vec<&psd::PsdNode> = Vec::new();
        while i < bottom_up.len() && node_is_clipping(psd, bottom_up[i]) {
            clipped_siblings.push(bottom_up[i]);
            i += 1;
        }

        match base_node {
            psd::PsdNode::Layer(idx) => {
                // 普通图层作为基底：若无组被剪贴到它上面，直接保留原图层和被剪贴子图层
                // （含 visible == false 的图层以保持工程往返编辑性；合成器会自动隐藏不可见基底及其剪贴层）
                let has_clipped_group = clipped_siblings
                    .iter()
                    .any(|n| matches!(n, psd::PsdNode::Group { .. }));
                if !has_clipped_group {
                    if let Some(Some(decoded)) = decoded_leaves.get(*idx) {
                        let mut l = clone_decoded_as_psd_layer(decoded);
                        l.parent_group_id = parent_group_id.map(str::to_string);
                        out.push(l);
                    } else {
                        // 基底层本身为空像素但有被剪贴层 -> 整个剪贴组不可见，跳过
                        continue;
                    }
                    for &cnode in &clipped_siblings {
                        if let psd::PsdNode::Layer(cidx) = cnode {
                            if let Some(Some(cdec)) = decoded_leaves.get(*cidx) {
                                let mut l = clone_decoded_as_psd_layer(cdec);
                                l.parent_group_id = parent_group_id.map(str::to_string);
                                out.push(l);
                            }
                        }
                    }
                } else if node_is_visible(psd, base_node) {
                    // 罕见情况：有 Group 剪贴到一个可见 Layer 上 -> 离屏渲染剪贴组为单层
                    if let Some(mut layer) = render_clip_unit_to_psd_layer(
                        psd,
                        base_node,
                        &clipped_siblings,
                        decoded_leaves,
                        icc,
                        width,
                        height,
                    ) {
                        layer.parent_group_id = parent_group_id.map(str::to_string);
                        out.push(layer);
                    }
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                let Some(group) = psd.groups().get(group_id) else {
                    emit_nodes_bottom_up(
                        psd,
                        children,
                        decoded_leaves,
                        icc,
                        width,
                        height,
                        parent_group_id,
                        out,
                    );
                    continue;
                };

                let has_effective_clipped = clipped_siblings
                    .iter()
                    .any(|n| node_has_visible_content(psd, n, decoded_leaves));

                let can_preserve_native_group = group.artboard().is_none()
                    && group.fill_opacity() == 255
                    && !group_has_effective_mask(group)
                    && !group_has_active_effects(group)
                    && !has_effective_clipped;

                if can_preserve_native_group {
                    // 保留为原生图层分组：先按自底向上输出子孙，最后输出组头记录
                    let gid = format!("psd_group_{group_id}");
                    emit_nodes_bottom_up(
                        psd,
                        children,
                        decoded_leaves,
                        icc,
                        width,
                        height,
                        Some(gid.as_str()),
                        out,
                    );
                    let blend_mode_key = if group.blend_mode() == psd::BlendMode::PassThrough {
                        "pass".to_string()
                    } else {
                        String::from_utf8_lossy(&group.blend_mode_key()).to_string()
                    };
                    out.push(PsdLayer {
                        name: group.name().to_string(),
                        visible: group.visible(),
                        opacity: group.opacity(),
                        clipping_mask: group.is_clipping_mask(),
                        blend_mode_key,
                        bitmap: Vec::new(),
                        bitmap_width: 0,
                        bitmap_height: 0,
                        bitmap_left: 0,
                        bitmap_top: 0,
                        is_group: true,
                        group_id: Some(gid),
                        parent_group_id: parent_group_id.map(str::to_string),
                        expanded: true,
                    });
                } else if node_is_visible(psd, base_node) {
                    // 需要特殊隔离/特效/蒙版的组：离屏精准合成整个组（及其剪贴兄弟节点）为一个输出图层
                    if let Some(mut layer) = render_clip_unit_to_psd_layer(
                        psd,
                        base_node,
                        &clipped_siblings,
                        decoded_leaves,
                        icc,
                        width,
                        height,
                    ) {
                        layer.parent_group_id = parent_group_id.map(str::to_string);
                        out.push(layer);
                    }
                }
            }
        }
    }
}

fn clone_decoded_as_psd_layer(d: &DecodedLayer) -> PsdLayer {
    let mode = CanvasLayerBlendMode::from_psd_key(&d.blend_mode_key);
    let eff_opacity = if d.fill_opacity < 255 && !is_special_fill_opacity_mode(mode) {
        ((d.opacity as u32 * d.fill_opacity as u32 + 127) / 255) as u8
    } else {
        d.opacity
    };
    PsdLayer {
        name: d.name.clone(),
        visible: d.visible,
        opacity: eff_opacity,
        clipping_mask: d.clipping_mask,
        blend_mode_key: d.blend_mode_key.clone(),
        bitmap: d.bitmap.clone(),
        bitmap_width: d.bitmap_width,
        bitmap_height: d.bitmap_height,
        bitmap_left: d.bitmap_left,
        bitmap_top: d.bitmap_top,
        is_group: false,
        group_id: None,
        parent_group_id: None,
        expanded: true,
    }
}

/// 构造调整图层的综合蒙版平面（合并图层蒙版 `-2`/`-3` 与未栅格化矢量蒙版 `vmsk`/`vsms`）。
/// 返回 `None` 表示全画布 255（无蒙版裁剪）。
pub(super) fn build_adjustment_mask_plane(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    width: usize,
    height: usize,
) -> Option<Vec<u8>> {
    let mut plane = if layer_has_effective_mask(layer) {
        build_layer_mask_plane(psd, layer, width, height)
    } else {
        None
    };

    let vmsk_already_in_m2 = layer.has_channel(psd::PsdChannelKind::UserSuppliedLayerMask)
        && layer
            .mask_data()
            .map_or(false, |m| m.is_from_rendering_other_data());
    if !vmsk_already_in_m2 {
        if let Some(vmsk) = layer.vector_mask() {
            if !vmsk.disabled {
                let mut vplane = rasterize_vector_mask(vmsk, width, height);
                if let Some(md) = layer.mask_data() {
                    let vf = md.vector_mask_feather.unwrap_or(0.0);
                    let vd = md.vector_mask_density.unwrap_or(255);
                    apply_feather_and_density(&mut vplane, width, height, vf, vd);
                }
                match plane.as_mut() {
                    Some(existing) => {
                        for (dst, &v) in existing.iter_mut().zip(vplane.iter()) {
                            *dst = ((*dst as u32 * v as u32 + 127) / 255) as u8;
                        }
                    }
                    None => plane = Some(vplane),
                }
            }
        }
    }

    plane
}

/// 将单个调整图层按 Photoshop 语义应用到目标 ARGB 底图缓冲 `buf`（保持 `buf` 自身 Alpha 不变）。
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_adjustment_to_argb_buffer(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
    buf: &mut [u32],
    width: usize,
    height: usize,
    extra_clip_alpha: Option<&[u8]>,
) {
    let Some(adj) = layer.adjustment() else {
        return;
    };
    if !layer.visible() {
        return;
    }
    let opa = layer.opacity() as f64 / 255.0;
    let fill = layer.fill_opacity() as f64 / 255.0;
    if opa <= 0.0 || fill <= 0.0 {
        return;
    }

    let prep = PreparedAdjustment::prepare(adj, psd.color_mode(), gray_icc_lut);
    let mask_plane = build_adjustment_mask_plane(psd, layer, width, height);
    let key_bytes = layer.blend_mode_key();
    let key_str = String::from_utf8_lossy(&key_bytes);
    let mode = CanvasLayerBlendMode::from_psd_key(&key_str);

    for (idx, dst_px) in buf.iter_mut().enumerate() {
        let dst_a = (*dst_px >> 24) & 0xff;
        if dst_a == 0 {
            continue;
        }
        let m_u8 = mask_plane.as_ref().map_or(255u8, |mp| mp[idx]);
        if m_u8 == 0 {
            continue;
        }
        let c_u8 = extra_clip_alpha.map_or(255u8, |ca| ca[idx]);
        if c_u8 == 0 {
            continue;
        }
        let eff_mask = if m_u8 == 255 && c_u8 == 255 {
            255u32
        } else {
            (m_u8 as u32 * c_u8 as u32 + 127) / 255
        };
        if eff_mask == 0 {
            continue;
        }

        let dr_u8 = ((*dst_px >> 16) & 0xff) as u8;
        let dg_u8 = ((*dst_px >> 8) & 0xff) as u8;
        let db_u8 = (*dst_px & 0xff) as u8;
        let (ar, ag, ab) = prep.apply_rgb(dr_u8, dg_u8, db_u8);

        if mode == CanvasLayerBlendMode::Normal
            && opa >= 1.0 - 1e-6
            && fill >= 1.0 - 1e-6
            && eff_mask == 255
        {
            *dst_px = (dst_a << 24) | ((ar as u32) << 16) | ((ag as u32) << 8) | (ab as u32);
        } else {
            let dr = dr_u8 as f64 / 255.0;
            let dg = dg_u8 as f64 / 255.0;
            let db = db_u8 as f64 / 255.0;
            let adj_src = (eff_mask << 24) | ((ar as u32) << 16) | ((ag as u32) << 8) | (ab as u32);
            let (rr, rg, rb) = blend_atop_rgb((dr, dg, db), adj_src, opa, fill, mode, idx);
            let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
            let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
            let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
            *dst_px = (dst_a << 24) | (or << 16) | (og << 8) | ob;
        }
    }
}

/// 将 Artboard 背景色填充与矩形裁剪边界应用到隔离组缓冲中。
pub(super) fn fill_artboard_background(
    ab: &psd::ArtboardData,
    icc: Option<&PsdIccConverter>,
    buf: &mut [u32],
    width: usize,
    height: usize,
) -> (usize, usize, usize, usize) {
    let x0 = ab.left.round().clamp(0.0, width as f64) as usize;
    let y0 = ab.top.round().clamp(0.0, height as f64) as usize;
    let x1 = ab.right.round().clamp(0.0, width as f64) as usize;
    let y1 = ab.bottom.round().clamp(0.0, height as f64) as usize;

    let bg_px: u32 = match ab.background_type {
        1 => 0xFFFF_FFFF, // White
        2 => 0xFF00_0000, // Black
        3 => 0x0000_0000, // Transparent
        4 => {
            let mut rgba = match ab.background_color {
                Some([r, g, b]) => [r, g, b, 255],
                None => [255, 255, 255, 255],
            };
            if let Some(conv) = icc {
                conv.convert_rgba_in_place(&mut rgba);
            }
            0xFF00_0000 | ((rgba[0] as u32) << 16) | ((rgba[1] as u32) << 8) | (rgba[2] as u32)
        }
        _ => 0xFFFF_FFFF,
    };

    if bg_px != 0 && x0 < x1 && y0 < y1 {
        for y in y0..y1 {
            let row = y * width;
            for x in x0..x1 {
                buf[row + x] = bg_px;
            }
        }
    }
    (x0, y0, x1, y1)
}

pub(super) fn clip_argb_to_rect(
    buf: &mut [u32],
    width: usize,
    height: usize,
    rect: (usize, usize, usize, usize),
) {
    let (x0, y0, x1, y1) = rect;
    for y in 0..height {
        let row = y * width;
        if y < y0 || y >= y1 {
            buf[row..row + width].fill(0);
        } else {
            if x0 > 0 {
                buf[row..row + x0].fill(0);
            }
            if x1 < width {
                buf[row + x1..row + width].fill(0);
            }
        }
    }
}

/// 将单个独立节点（通常是隔离组或 Artboard）以及剪贴到其上的兄弟节点离屏合成为一个 `PsdLayer`。
fn render_clip_unit_to_psd_layer(
    psd: &psd::Psd,
    base_node: &psd::PsdNode,
    clipped_siblings: &[&psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    width: usize,
    height: usize,
) -> Option<PsdLayer> {
    let (mut base_buf, name, opacity, fill_opacity, blend_key) =
        render_isolated_node_content(psd, base_node, decoded_leaves, icc, None, width, height)?;

    // 若有兄弟节点剪贴到该节点（例如图层剪贴到组），按 Source-Atop 混合到 base_buf，
    // 严格保持 base_buf 的 Alpha！
    if !clipped_siblings.is_empty() {
        apply_clipped_siblings_atop(
            psd,
            &mut base_buf,
            clipped_siblings,
            decoded_leaves,
            icc,
            None,
            width,
            height,
        );
    }

    let eff_mode_key = if blend_key == "pass" {
        "norm".to_string()
    } else {
        blend_key
    };
    let mode = CanvasLayerBlendMode::from_psd_key(&eff_mode_key);
    let eff_opacity = if fill_opacity < 255 && !is_special_fill_opacity_mode(mode) {
        ((opacity as u32 * fill_opacity as u32 + 127) / 255) as u8
    } else {
        opacity
    };

    argb_buf_to_psd_layer(
        name,
        true,
        eff_opacity,
        false,
        eff_mode_key,
        &base_buf,
        width,
        height,
    )
}

/// 将一个节点渲染为隔离的 ARGB 画布缓冲（不含该节点自身的 opacity/fill_opacity/blend_mode，但已含其蒙版与 Artboard 背景/裁剪）。
#[allow(clippy::too_many_arguments)]
pub(super) fn render_isolated_node_content(
    psd: &psd::Psd,
    node: &psd::PsdNode,
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
    width: usize,
    height: usize,
) -> Option<(Vec<u32>, String, u8, u8, String)> {
    match node {
        psd::PsdNode::Layer(idx) => {
            let decoded = decoded_leaves.get(*idx)?.as_ref()?;
            if !decoded.visible {
                return None;
            }
            let raw_buf = decoded.to_canvas_argb(width, height);
            if let Some(layer) = psd.layers().get(*idx) {
                if let Some(fx) = layer.effects().filter(|fx| fx.has_any_enabled()) {
                    let shape_alpha = match decoded.fx_shape_alpha.as_deref() {
                        Some(sa) if sa.len() == width * height => {
                            sa.iter().map(|&v| v as f32 / 255.0).collect()
                        }
                        _ => extract_shape_alpha_f32(&raw_buf),
                    };
                    let ctx = EffectContext {
                        psd,
                        icc,
                        width,
                        height,
                        pad: 0,
                        reference_point: layer.reference_point(),
                    };
                    let mut out_buf = vec![0u32; width * height];
                    composite_layer_with_effects(
                        &ctx,
                        fx,
                        &mut out_buf,
                        &raw_buf,
                        &shape_alpha,
                        1.0,
                        decoded.fill_opacity as f64 / 255.0,
                        CanvasLayerBlendMode::Normal,
                        decoded.blend_interior_effects_as_group,
                        false,
                        decoded.post_fx_mask.as_deref(),
                    );
                    return Some((
                        out_buf,
                        decoded.name.clone(),
                        decoded.opacity,
                        255,
                        decoded.blend_mode_key.clone(),
                    ));
                }
            }
            Some((
                raw_buf,
                decoded.name.clone(),
                decoded.opacity,
                decoded.fill_opacity,
                decoded.blend_mode_key.clone(),
            ))
        }
        psd::PsdNode::Group { group_id, children } => {
            let group = psd.groups().get(group_id)?;
            if !group.visible() {
                return None;
            }
            let mut buf = vec![0u32; width * height];
            let ab_rect = group
                .artboard()
                .map(|ab| fill_artboard_background(ab, icc, &mut buf, width, height));
            // 隔离组内部：Shallow 与 Deep Knockout 均停在本隔离组底图
            render_sibling_nodes_into(
                psd,
                children,
                decoded_leaves,
                icc,
                gray_icc_lut,
                width,
                height,
                &mut buf,
                None,
                None,
            );
            if let Some(rect) = ab_rect {
                clip_argb_to_rect(&mut buf, width, height, rect);
            }
            let group_fx = group.effects().filter(|fx| fx.has_any_enabled());
            let (pre_mask, post_mask) =
                build_group_masks_for_fx(psd, group, width, height, group_fx.is_some());
            if let Some(mask_plane) = pre_mask {
                apply_mask_plane_to_argb(&mut buf, &mask_plane);
            }
            if let Some(fx) = group_fx {
                let shape_alpha = extract_shape_alpha_f32(&buf);
                let ctx = EffectContext {
                    psd,
                    icc,
                    width,
                    height,
                    pad: 0,
                    reference_point: group.reference_point(),
                };
                let mut out_buf = vec![0u32; width * height];
                composite_layer_with_effects(
                    &ctx,
                    fx,
                    &mut out_buf,
                    &buf,
                    &shape_alpha,
                    1.0,
                    group.fill_opacity() as f64 / 255.0,
                    CanvasLayerBlendMode::Normal,
                    group.blend_interior_effects_as_group(),
                    false,
                    post_mask.as_deref(),
                );
                let blend_key = String::from_utf8_lossy(&group.blend_mode_key()).to_string();
                return Some((
                    out_buf,
                    group.name().to_string(),
                    group.opacity(),
                    255,
                    blend_key,
                ));
            }
            let blend_key = String::from_utf8_lossy(&group.blend_mode_key()).to_string();
            Some((
                buf,
                group.name().to_string(),
                group.opacity(),
                group.fill_opacity(),
                blend_key,
            ))
        }
    }
}

/// 将被剪贴兄弟节点依次以 Source-Atop 混合到基底缓冲 `base_buf`（严格锁定 `base_buf` Alpha）。
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_clipped_siblings_atop(
    psd: &psd::Psd,
    base_buf: &mut [u32],
    clipped_siblings: &[&psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
    width: usize,
    height: usize,
) {
    apply_clipped_siblings_atop_masked(
        psd,
        base_buf,
        None,
        clipped_siblings,
        decoded_leaves,
        icc,
        gray_icc_lut,
        width,
        height,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_clipped_siblings_atop_masked(
    psd: &psd::Psd,
    base_buf: &mut [u32],
    extra_mask: Option<&[u8]>,
    clipped_siblings: &[&psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
    width: usize,
    height: usize,
) {
    for &cnode in clipped_siblings {
        // 被剪贴的调整图层：直接调整 base_buf（base_buf 仅在基底层 Alpha > 0 处有像素！）
        if let psd::PsdNode::Layer(cidx) = cnode {
            if let Some(clayer) = psd.layers().get(*cidx) {
                if clayer.visible() && layer_is_adjustment(clayer) {
                    apply_adjustment_to_argb_buffer(
                        psd,
                        clayer,
                        gray_icc_lut,
                        base_buf,
                        width,
                        height,
                        extra_mask,
                    );
                    continue;
                }
            }
        }

        let Some((mut cbuf, _name, copa, cfill, cblend_key)) = render_isolated_node_content(
            psd,
            cnode,
            decoded_leaves,
            icc,
            gray_icc_lut,
            width,
            height,
        ) else {
            continue;
        };
        if let Some(mp) = extra_mask {
            apply_mask_plane_to_argb(&mut cbuf, mp);
        }
        let opa = copa as f64 / 255.0;
        let fill = cfill as f64 / 255.0;
        let mode = CanvasLayerBlendMode::from_psd_key(&cblend_key);
        if opa <= 0.0 || fill <= 0.0 {
            continue;
        }
        for (idx, dst_px) in base_buf.iter_mut().enumerate() {
            let base_a = (*dst_px >> 24) & 0xff;
            if base_a == 0 {
                continue;
            }
            let src_px = cbuf[idx];
            if (src_px >> 24) & 0xff == 0 {
                continue;
            }
            let dr = ((*dst_px >> 16) & 0xff) as f64 / 255.0;
            let dg = ((*dst_px >> 8) & 0xff) as f64 / 255.0;
            let db = (*dst_px & 0xff) as f64 / 255.0;
            let (rr, rg, rb) = blend_atop_rgb((dr, dg, db), src_px, opa, fill, mode, idx);
            let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
            let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
            let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
            *dst_px = (base_a << 24) | (or << 16) | (og << 8) | ob;
        }
    }
}


#[allow(clippy::too_many_arguments)]
pub(super) fn composite_clipped_siblings_direct(
    psd: &psd::Psd,
    dst: &mut [u32],
    base_shape_alpha: &[u8],
    clipped_siblings: &[&psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
    width: usize,
    height: usize,
) {
    for &cnode in clipped_siblings {
        if let psd::PsdNode::Layer(cidx) = cnode {
            if let Some(clayer) = psd.layers().get(*cidx) {
                if clayer.visible() && layer_is_adjustment(clayer) {
                    apply_adjustment_to_argb_buffer(
                        psd,
                        clayer,
                        gray_icc_lut,
                        dst,
                        width,
                        height,
                        Some(base_shape_alpha),
                    );
                    continue;
                }
            }
        }

        let Some((mut cbuf, _name, copa, cfill, cblend_key)) = render_isolated_node_content(
            psd,
            cnode,
            decoded_leaves,
            icc,
            gray_icc_lut,
            width,
            height,
        ) else {
            continue;
        };
        let opa = copa as f64 / 255.0;
        let fill = cfill as f64 / 255.0;
        if opa <= 0.0 || fill <= 0.0 {
            continue;
        }
        apply_mask_plane_to_argb(&mut cbuf, base_shape_alpha);
        let eff_key = if cblend_key == "pass" {
            "norm"
        } else {
            cblend_key.as_str()
        };
        let mode = CanvasLayerBlendMode::from_psd_key(eff_key);
        composite_source_normal(dst, &cbuf, opa, fill, mode);
    }
}


pub(super) fn decode_layer_into_padded_argb(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    icc: Option<&PsdIccConverter>,
    canvas_w: usize,
    canvas_h: usize,
    pad: usize,
) -> Vec<u32> {
    let pw = canvas_w + pad * 2;
    let ph = canvas_h + pad * 2;
    let mut out = vec![0u32; pw * ph];

    let lw = layer.width() as i32;
    let lh = layer.height() as i32;
    if lw <= 0 || lh <= 0 {
        return out;
    }

    let left = layer.layer_left() + pad as i32;
    let top = layer.layer_top() + pad as i32;
    let right = left.saturating_add(lw);
    let bottom = top.saturating_add(lh);

    let cl = left.clamp(0, pw as i32);
    let ct = top.clamp(0, ph as i32);
    let cr = right.clamp(0, pw as i32);
    let cb = bottom.clamp(0, ph as i32);
    if cr <= cl || cb <= ct {
        return out;
    }

    let src_ox = (cl - left) as usize;
    let src_oy = (ct - top) as usize;
    let out_w = (cr - cl) as usize;
    let out_h = (cb - ct) as usize;

    let color_mode = psd.color_mode();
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
        _ => (
            layer.channel_bytes(psd::PsdChannelKind::Red),
            None,
            None,
            None,
        ),
    };
    let alpha = layer.channel_bytes(psd::PsdChannelKind::TransparencyMask);
    let Some(bmp) = decode_planes_to_rgba(
        color_mode,
        psd.depth(),
        psd.color_mode_data(),
        icc,
        [c0.as_deref(), c1.as_deref(), c2.as_deref(), c3.as_deref()],
        alpha.as_deref(),
        lw as usize,
        lh as usize,
        src_ox,
        src_oy,
        out_w,
        out_h,
    ) else {
        return out;
    };

    for y in 0..out_h {
        let dy = ct as usize + y;
        let dst_row = dy * pw + cl as usize;
        let src_row = y * out_w * 4;
        for x in 0..out_w {
            let si = src_row + x * 4;
            let a = bmp[si + 3] as u32;
            if a == 0 {
                continue;
            }
            out[dst_row + x] = (a << 24)
                | ((bmp[si] as u32) << 16)
                | ((bmp[si + 1] as u32) << 8)
                | (bmp[si + 2] as u32);
        }
    }
    out
}

/// 将组子树直接渲染到带 `pad` 外扩像素的 ARGB 缓冲中（用于带 `lfxs` 特效且含画布外子图层的组）。
pub(super) fn render_children_into_padded_argb(
    psd: &psd::Psd,
    children: &[psd::PsdNode],
    icc: Option<&PsdIccConverter>,
    canvas_w: usize,
    canvas_h: usize,
    pad: usize,
    dst: &mut [u32],
) {
    let pw = canvas_w + pad * 2;
    let ph = canvas_h + pad * 2;
    for node in children.iter().rev() {
        match node {
            psd::PsdNode::Layer(idx) => {
                let Some(l) = psd.layers().get(*idx) else {
                    continue;
                };
                if !l.visible() {
                    continue;
                }
                let buf = decode_layer_into_padded_argb(psd, l, icc, canvas_w, canvas_h, pad);
                let opa = l.opacity() as f64 / 255.0;
                let fill = l.fill_opacity() as f64 / 255.0;
                let key = String::from_utf8_lossy(&l.blend_mode_key()).to_string();
                let mode = CanvasLayerBlendMode::from_psd_key(&key);
                if let Some(fx) = l.effects().filter(|fx| fx.has_any_enabled()) {
                    let sa = extract_shape_alpha_f32(&buf);
                    let ctx = EffectContext {
                        psd,
                        icc,
                        width: pw,
                        height: ph,
                        pad,
                        reference_point: l.reference_point(),
                    };
                    composite_layer_with_effects(
                        &ctx,
                        fx,
                        dst,
                        &buf,
                        &sa,
                        opa,
                        fill,
                        mode,
                        l.blend_interior_effects_as_group(),
                        false,
                        None,
                    );
                } else {
                    composite_source_normal(dst, &buf, opa, fill, mode);
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                if let Some(g) = psd.groups().get(group_id) {
                    if !g.visible() {
                        continue;
                    }
                }
                render_children_into_padded_argb(psd, children, icc, canvas_w, canvas_h, pad, dst);
            }
        }
    }
}

