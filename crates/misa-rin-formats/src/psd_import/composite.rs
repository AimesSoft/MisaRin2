use crate::blend::{
    apply_knockout_argb, blend_argb, blend_argb_with_fill, is_special_fill_opacity_mode,
};
use crate::psd_effects::{
    EffectContext, apply_interior_effects_onto_dst, composite_layer_with_effects,
    effects_max_outward_margin,
};
use crate::psd_icc::PsdIccConverter;
use crate::rin::CanvasLayerBlendMode;

use super::emit::{
    apply_adjustment_to_argb_buffer, apply_clipped_siblings_atop,
    apply_clipped_siblings_atop_masked, build_adjustment_mask_plane, clip_argb_to_rect,
    composite_clipped_siblings_direct, decode_layer_into_padded_argb, fill_artboard_background,
    render_children_into_padded_argb, render_isolated_node_content,
};
use super::mask::{
    apply_mask_plane_to_argb, build_group_mask_plane, build_group_masks_for_fx,
};
use super::tree::{
    group_has_effective_mask, is_cmyk_black_blend_mode, layer_has_effective_mask,
    layer_is_adjustment, node_has_visible_content, node_is_clipping, node_is_visible,
    subtree_has_off_canvas_layer, subtree_is_pure_normal_visible, tree_has_visible_adjustment,
};
use super::{DecodedLayer, PsdLayer};

pub(super) fn extract_shape_alpha_u8(argb: &[u32], opacity: f64) -> Vec<u8> {
    let opa = opacity.clamp(0.0, 1.0);
    argb.iter()
        .map(|&px| {
            let a = ((px >> 24) & 0xff) as f64;
            (a * opa).round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

pub(super) fn extract_shape_alpha_f32(argb: &[u32]) -> Vec<f32> {
    argb.iter()
        .map(|&px| (((px >> 24) & 0xff) as f32) / 255.0)
        .collect()
}


pub(super) fn pad_argb_canvas(src: &[u32], w: usize, h: usize, pad: usize) -> Vec<u32> {
    let pw = w + pad * 2;
    let ph = h + pad * 2;
    let mut out = vec![0u32; pw * ph];
    for y in 0..h {
        let s_row = y * w;
        let d_row = (y + pad) * pw + pad;
        out[d_row..d_row + w].copy_from_slice(&src[s_row..s_row + w]);
    }
    out
}

pub(super) fn unpad_argb_canvas(src: &[u32], dst: &mut [u32], w: usize, h: usize, pad: usize) {
    let pw = w + pad * 2;
    for y in 0..h {
        let s_row = (y + pad) * pw + pad;
        let d_row = y * w;
        dst[d_row..d_row + w].copy_from_slice(&src[s_row..s_row + w]);
    }
}

/// 高保真递归合成同级节点列表（自顶向下输入，内部自底向上合成）到目标画布 `dst`。
///
/// - `shallow_ko_bg`: Shallow Knockout (`knko == 1`) 挖空目标底图（`None` 表示全透明 `0`）。
/// - `deep_ko_bg`: Deep Knockout (`knko == 2`) 挖空目标底图（在非 PassThrough 隔离组内为 `None`，在 PassThrough 组内继承外层文档锁底）。
#[allow(clippy::too_many_arguments)]
pub(super) fn render_sibling_nodes_into(
    psd: &psd::Psd,
    top_down_nodes: &[psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    icc: Option<&PsdIccConverter>,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
    width: usize,
    height: usize,
    dst: &mut [u32],
    shallow_ko_bg: Option<&[u32]>,
    deep_ko_bg: Option<&[u32]>,
) {
    let bottom_up: Vec<&psd::PsdNode> = top_down_nodes.iter().rev().collect();
    let mut i = 0usize;
    while i < bottom_up.len() {
        let base_node = bottom_up[i];
        i += 1;

        if node_is_clipping(psd, base_node) {
            continue;
        }

        let mut has_any_clipped_sibling = false;
        let mut clipped_siblings: Vec<&psd::PsdNode> = Vec::new();
        while i < bottom_up.len() && node_is_clipping(psd, bottom_up[i]) {
            has_any_clipped_sibling = true;
            if node_has_visible_content(psd, bottom_up[i], decoded_leaves) {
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
                    render_sibling_nodes_into(
                        psd,
                        children,
                        decoded_leaves,
                        icc,
                        gray_icc_lut,
                        width,
                        height,
                        dst,
                        shallow_ko_bg,
                        deep_ko_bg,
                    );
                    continue;
                };

                // Photoshop 真实隔离规则：当 PassThrough 组内含调整图层且设置了 fill_opacity < 255，
                // 或其上方挂载了任意剪贴图层（即使该剪贴图层为空像素），或组本身带有激活的图层样式 (`lfxs`) 且不含调整图层时，
                // 隔离该组以便样式作用在组的合并轮廓上。
                let has_child_adj = tree_has_visible_adjustment(psd, children);
                let group_fx = group.effects().filter(|fx| fx.has_any_enabled());
                let is_passthrough = group.blend_mode() == psd::BlendMode::PassThrough
                    && group.artboard().is_none()
                    && !(has_child_adj && (group.fill_opacity() < 255 || has_any_clipped_sibling))
                    && !(group_fx.is_some() && !has_child_adj);
                let group_ko = group.knockout();
                let group_opa = group.opacity() as f64 / 255.0;
                let group_fill = group.fill_opacity() as f64 / 255.0;
                let group_mask = build_group_mask_plane(psd, group, width, height);

                if is_passthrough {
                    // PassThrough 组：保留子层与调整图层对当前底图 dst 的直接作用语义；
                    // 若存在有效 clipped_siblings，再按组的合并形状 Alpha 裁剪并直接合成！
                    if group_ko != 0 {
                        let mut group_content = vec![0u32; width * height];
                        render_sibling_nodes_into(
                            psd,
                            children,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                            &mut group_content,
                            None,
                            None,
                        );
                        if let Some(ref mp) = group_mask {
                            apply_mask_plane_to_argb(&mut group_content, mp);
                        }
                        let target_ko = match group_ko {
                            1 => shallow_ko_bg,
                            2 => deep_ko_bg,
                            _ => None,
                        };
                        composite_source_with_knockout(
                            dst,
                            &group_content,
                            group_opa,
                            group_fill,
                            CanvasLayerBlendMode::Normal,
                            target_ko,
                        );
                        if !clipped_siblings.is_empty() {
                            let shape_alpha = extract_shape_alpha_u8(&group_content, group_opa);
                            composite_clipped_siblings_direct(
                                psd,
                                dst,
                                &shape_alpha,
                                &clipped_siblings,
                                decoded_leaves,
                                icc,
                                gray_icc_lut,
                                width,
                                height,
                            );
                        }
                    } else if group_opa >= 1.0 - 1e-6
                        && group_fill >= 1.0 - 1e-6
                        && group_mask.is_none()
                    {
                        if !clipped_siblings.is_empty()
                            && group.blend_clipped_elements()
                            && subtree_is_pure_normal_visible(psd, children)
                        {
                            if let Some((mut group_buf, _, _, _, _)) = render_isolated_node_content(
                                psd,
                                base_node,
                                decoded_leaves,
                                icc,
                                gray_icc_lut,
                                width,
                                height,
                            ) {
                                apply_clipped_siblings_atop(
                                    psd,
                                    &mut group_buf,
                                    &clipped_siblings,
                                    decoded_leaves,
                                    icc,
                                    gray_icc_lut,
                                    width,
                                    height,
                                );
                                composite_source_normal(
                                    dst,
                                    &group_buf,
                                    1.0,
                                    1.0,
                                    CanvasLayerBlendMode::Normal,
                                );
                            }
                        } else {
                            let entry_snapshot = dst.to_vec();
                            render_sibling_nodes_into(
                                psd,
                                children,
                                decoded_leaves,
                                icc,
                                gray_icc_lut,
                                width,
                                height,
                                dst,
                                Some(&entry_snapshot),
                                deep_ko_bg,
                            );
                            if !clipped_siblings.is_empty() {
                                if let Some((group_shape_buf, _, _, _, _)) =
                                    render_isolated_node_content(
                                        psd,
                                        base_node,
                                        decoded_leaves,
                                        icc,
                                        gray_icc_lut,
                                        width,
                                        height,
                                    )
                                {
                                    let shape_alpha = extract_shape_alpha_u8(&group_shape_buf, 1.0);
                                    composite_clipped_siblings_direct(
                                        psd,
                                        dst,
                                        &shape_alpha,
                                        &clipped_siblings,
                                        decoded_leaves,
                                        icc,
                                        gray_icc_lut,
                                        width,
                                        height,
                                    );
                                }
                            }
                        }
                    } else {
                        // 带组蒙版或组透明度的 PassThrough 组
                        let entry_snapshot = dst.to_vec();
                        let mut pt_buf = entry_snapshot.clone();
                        render_sibling_nodes_into(
                            psd,
                            children,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                            &mut pt_buf,
                            Some(&entry_snapshot),
                            deep_ko_bg,
                        );
                        let base_factor = group_opa * group_fill;
                        for idx in 0..dst.len() {
                            let m = group_mask.as_ref().map_or(1.0, |mp| mp[idx] as f64 / 255.0);
                            let t = (base_factor * m).clamp(0.0, 1.0);
                            if t <= 0.0 {
                                continue;
                            }
                            if t >= 1.0 {
                                dst[idx] = pt_buf[idx];
                            } else {
                                dst[idx] = apply_knockout_argb(dst[idx], pt_buf[idx], t);
                            }
                        }
                        if !clipped_siblings.is_empty() {
                            if let Some((group_shape_buf, _, _, _, _)) =
                                render_isolated_node_content(
                                    psd,
                                    base_node,
                                    decoded_leaves,
                                    icc,
                                    gray_icc_lut,
                                    width,
                                    height,
                                )
                            {
                                let shape_alpha =
                                    extract_shape_alpha_u8(&group_shape_buf, group_opa);
                                composite_clipped_siblings_direct(
                                    psd,
                                    dst,
                                    &shape_alpha,
                                    &clipped_siblings,
                                    decoded_leaves,
                                    icc,
                                    gray_icc_lut,
                                    width,
                                    height,
                                );
                            }
                        }
                    }
                } else {
                    // 隔离组（非 PassThrough / Artboard / 带 Fill Opacity 或 lfxs 样式的组）
                    if let Some(fx) = group_fx {
                        let eff_key = if group.blend_mode() == psd::BlendMode::PassThrough {
                            "norm".to_string()
                        } else {
                            String::from_utf8_lossy(&group.blend_mode_key()).to_string()
                        };
                        let mode = CanvasLayerBlendMode::from_psd_key(&eff_key);
                        let opa = group.opacity() as f64 / 255.0;
                        let fill = group.fill_opacity() as f64 / 255.0;

                        // 当组含画布外子图层（如 group-stroke-off-canvas.psd）且无复杂组蒙版/剪贴时，
                        // 在带外扩边界的缓冲中渲染组样式，避免在画布边缘产生虚假描边！
                        let needs_pad = clipped_siblings.is_empty()
                            && !group_has_effective_mask(group)
                            && group.artboard().is_none()
                            && subtree_has_off_canvas_layer(
                                psd,
                                children,
                                width as i32,
                                height as i32,
                            );

                        if needs_pad {
                            let pad = effects_max_outward_margin(fx).max(16).min(64);
                            let pw = width + pad * 2;
                            let ph = height + pad * 2;
                            let mut padded_group = vec![0u32; pw * ph];
                            render_children_into_padded_argb(
                                psd,
                                children,
                                icc,
                                width,
                                height,
                                pad,
                                &mut padded_group,
                            );
                            let sa = extract_shape_alpha_f32(&padded_group);
                            let mut padded_dst = pad_argb_canvas(dst, width, height, pad);
                            let ctx = EffectContext {
                                psd,
                                icc,
                                width: pw,
                                height: ph,
                                pad,
                                reference_point: group.reference_point(),
                            };
                            composite_layer_with_effects(
                                &ctx,
                                fx,
                                &mut padded_dst,
                                &padded_group,
                                &sa,
                                opa,
                                fill,
                                mode,
                                group.blend_interior_effects_as_group(),
                                false,
                                None,
                            );
                            unpad_argb_canvas(&padded_dst, dst, width, height, pad);
                            continue;
                        }

                        let mut group_buf = vec![0u32; width * height];
                        let ab_rect = group.artboard().map(|ab| {
                            fill_artboard_background(ab, icc, &mut group_buf, width, height)
                        });
                        render_sibling_nodes_into(
                            psd,
                            children,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                            &mut group_buf,
                            None,
                            None,
                        );
                        if let Some(rect) = ab_rect {
                            clip_argb_to_rect(&mut group_buf, width, height, rect);
                        }
                        let (pre_mask, post_mask) =
                            build_group_masks_for_fx(psd, group, width, height, true);
                        if let Some(ref mp) = pre_mask {
                            apply_mask_plane_to_argb(&mut group_buf, mp);
                        }
                        let sa = extract_shape_alpha_f32(&group_buf);
                        let ctx = EffectContext {
                            psd,
                            icc,
                            width,
                            height,
                            pad: 0,
                            reference_point: group.reference_point(),
                        };
                        let split_clip = !clipped_siblings.is_empty()
                            && (!group.blend_clipped_elements() || group.fill_opacity() < 255);
                        let defer_interior_after_clip = split_clip
                            && !group.blend_interior_effects_as_group()
                            && fx.has_interior_effects();
                        if !clipped_siblings.is_empty() && !split_clip {
                            apply_clipped_siblings_atop(
                                psd,
                                &mut group_buf,
                                &clipped_siblings,
                                decoded_leaves,
                                icc,
                                gray_icc_lut,
                                width,
                                height,
                            );
                        }
                        composite_layer_with_effects(
                            &ctx,
                            fx,
                            dst,
                            &group_buf,
                            &sa,
                            opa,
                            fill,
                            mode,
                            group.blend_interior_effects_as_group(),
                            defer_interior_after_clip,
                            post_mask.as_deref(),
                        );
                        if split_clip {
                            let shape_alpha = extract_shape_alpha_u8(&group_buf, opa);
                            composite_clipped_siblings_direct(
                                psd,
                                dst,
                                &shape_alpha,
                                &clipped_siblings,
                                decoded_leaves,
                                icc,
                                gray_icc_lut,
                                width,
                                height,
                            );
                            if defer_interior_after_clip {
                                apply_interior_effects_onto_dst(&ctx, fx, dst, &sa, opa);
                            }
                        }
                        continue;
                    }

                    let Some((mut group_buf, _name, opa_u8, fill_u8, blend_key)) =
                        render_isolated_node_content(
                            psd,
                            base_node,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                        )
                    else {
                        continue;
                    };
                    let eff_key = if blend_key == "pass" {
                        "norm"
                    } else {
                        blend_key.as_str()
                    };
                    let mode = CanvasLayerBlendMode::from_psd_key(eff_key);
                    let opa = opa_u8 as f64 / 255.0;
                    let fill = fill_u8 as f64 / 255.0;
                    let split_clip = !clipped_siblings.is_empty()
                        && (!group.blend_clipped_elements() || fill_u8 < 255);

                    if !clipped_siblings.is_empty() && !split_clip {
                        apply_clipped_siblings_atop(
                            psd,
                            &mut group_buf,
                            &clipped_siblings,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                        );
                    }
                    if group_ko != 0 {
                        let target_ko = match group_ko {
                            1 => shallow_ko_bg,
                            2 => deep_ko_bg,
                            _ => None,
                        };
                        composite_source_with_knockout(dst, &group_buf, opa, fill, mode, target_ko);
                    } else if psd.color_mode() == psd::ColorMode::Cmyk
                        && is_cmyk_black_blend_mode(mode)
                    {
                        composite_cmyk_black_overlap(dst, &group_buf, opa, fill);
                    } else {
                        composite_source_normal(dst, &group_buf, opa, fill, mode);
                    }
                    if split_clip {
                        let shape_alpha = extract_shape_alpha_u8(&group_buf, opa);
                        composite_clipped_siblings_direct(
                            psd,
                            dst,
                            &shape_alpha,
                            &clipped_siblings,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                        );
                    }
                }
            }
            psd::PsdNode::Layer(idx) => {
                // 调整图层作为非剪贴层（自身也可作为其他剪贴图层的基底！）
                if let Some(layer) = psd.layers().get(*idx) {
                    if layer_is_adjustment(layer) {
                        if !layer.visible() {
                            continue;
                        }
                        apply_adjustment_to_argb_buffer(
                            psd,
                            layer,
                            gray_icc_lut,
                            dst,
                            width,
                            height,
                            None,
                        );
                        if !clipped_siblings.is_empty() {
                            // 剪贴到调整图层的兄弟层：按调整图层自身蒙版与不透明度约束，
                            // 并以 atop 方式混合到当前底图上（严格保持底图 Alpha 不被叠加抬升！）
                            let adj_mask = build_adjustment_mask_plane(psd, layer, width, height);
                            let adj_opa = layer.opacity() as u32;
                            let mask_plane: Option<Vec<u8>> = if adj_mask.is_some() || adj_opa < 255
                            {
                                let mut mp = vec![0u8; width * height];
                                for (p, out_m) in mp.iter_mut().enumerate() {
                                    let m = adj_mask.as_ref().map_or(255u32, |am| am[p] as u32);
                                    *out_m = ((m * adj_opa + 127) / 255) as u8;
                                }
                                Some(mp)
                            } else {
                                None
                            };
                            apply_clipped_siblings_atop_masked(
                                psd,
                                dst,
                                mask_plane.as_deref(),
                                &clipped_siblings,
                                decoded_leaves,
                                icc,
                                gray_icc_lut,
                                width,
                                height,
                            );
                        }
                        continue;
                    }
                }

                let Some(Some(decoded)) = decoded_leaves.get(*idx) else {
                    continue;
                };
                if !decoded.visible {
                    continue;
                }
                let mut layer_buf = decoded.to_canvas_argb(width, height);
                let opa = decoded.opacity as f64 / 255.0;
                let fill = decoded.fill_opacity as f64 / 255.0;
                let mode = CanvasLayerBlendMode::from_psd_key(&decoded.blend_mode_key);
                let split_clip = !clipped_siblings.is_empty()
                    && (!decoded.blend_clipped_elements || decoded.fill_opacity < 255);

                let active_fx = psd
                    .layers()
                    .get(*idx)
                    .and_then(|l| l.effects())
                    .filter(|fx| fx.has_any_enabled());

                if let Some(fx) = active_fx {
                    // 单图层像素超出画布边缘（如 stroke-effect-transparent-shape.psd 的 rect=(-2,-2,34,34)）且无剪贴/复杂蒙版时，
                    // 在外扩缓冲中渲染图层样式，避免在画布边界处被截断导致虚假内/外描边！
                    let raw_layer = psd.layers().get(*idx);
                    let layer_off_canvas = raw_layer.map_or(false, |l| {
                        l.width() > 0
                            && l.height() > 0
                            && (l.layer_left() < 0
                                || l.layer_top() < 0
                                || l.layer_right() > width as i32
                                || l.layer_bottom() > height as i32)
                            && !layer_has_effective_mask(l)
                            && decoded.fx_shape_alpha.is_none()
                    });
                    if layer_off_canvas
                        && clipped_siblings.is_empty()
                        && decoded.post_fx_mask.is_none()
                    {
                        if let Some(l) = raw_layer {
                            let pad = effects_max_outward_margin(fx).max(16).min(64);
                            let pw = width + pad * 2;
                            let ph = height + pad * 2;
                            let padded_body =
                                decode_layer_into_padded_argb(psd, l, icc, width, height, pad);
                            let sa = extract_shape_alpha_f32(&padded_body);
                            let mut padded_dst = pad_argb_canvas(dst, width, height, pad);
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
                                &mut padded_dst,
                                &padded_body,
                                &sa,
                                opa,
                                fill,
                                mode,
                                decoded.blend_interior_effects_as_group,
                                false,
                                None,
                            );
                            unpad_argb_canvas(&padded_dst, dst, width, height, pad);
                            continue;
                        }
                    }

                    let shape_alpha = match decoded.fx_shape_alpha.as_deref() {
                        Some(sa) if sa.len() == width * height => {
                            sa.iter().map(|&v| v as f32 / 255.0).collect()
                        }
                        _ => extract_shape_alpha_f32(&layer_buf),
                    };
                    let ctx = EffectContext {
                        psd,
                        icc,
                        width,
                        height,
                        pad: 0,
                        reference_point: raw_layer.and_then(|l| l.reference_point()),
                    };
                    let defer_interior_after_clip = split_clip
                        && !decoded.blend_interior_effects_as_group
                        && fx.has_interior_effects();
                    if !clipped_siblings.is_empty() && !split_clip {
                        apply_clipped_siblings_atop(
                            psd,
                            &mut layer_buf,
                            &clipped_siblings,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                        );
                    }
                    composite_layer_with_effects(
                        &ctx,
                        fx,
                        dst,
                        &layer_buf,
                        &shape_alpha,
                        opa,
                        fill,
                        mode,
                        decoded.blend_interior_effects_as_group,
                        defer_interior_after_clip,
                        decoded.post_fx_mask.as_deref(),
                    );
                    if split_clip {
                        let shape_alpha_u8 = extract_shape_alpha_u8(&layer_buf, opa);
                        composite_clipped_siblings_direct(
                            psd,
                            dst,
                            &shape_alpha_u8,
                            &clipped_siblings,
                            decoded_leaves,
                            icc,
                            gray_icc_lut,
                            width,
                            height,
                        );
                        if defer_interior_after_clip {
                            apply_interior_effects_onto_dst(&ctx, fx, dst, &shape_alpha, opa);
                        }
                    }
                    continue;
                }

                if !clipped_siblings.is_empty() && !split_clip {
                    apply_clipped_siblings_atop(
                        psd,
                        &mut layer_buf,
                        &clipped_siblings,
                        decoded_leaves,
                        icc,
                        gray_icc_lut,
                        width,
                        height,
                    );
                }
                if decoded.knockout != 0 {
                    let target_ko = match decoded.knockout {
                        1 => shallow_ko_bg,
                        2 => deep_ko_bg,
                        _ => None,
                    };
                    composite_source_with_knockout(dst, &layer_buf, opa, fill, mode, target_ko);
                } else if psd.color_mode() == psd::ColorMode::Cmyk && is_cmyk_black_blend_mode(mode)
                {
                    composite_cmyk_black_overlap(dst, &layer_buf, opa, fill);
                } else {
                    composite_source_normal(dst, &layer_buf, opa, fill, mode);
                }
                if split_clip {
                    let shape_alpha = extract_shape_alpha_u8(&layer_buf, opa);
                    composite_clipped_siblings_direct(
                        psd,
                        dst,
                        &shape_alpha,
                        &clipped_siblings,
                        decoded_leaves,
                        icc,
                        gray_icc_lut,
                        width,
                        height,
                    );
                }
            }
        }
    }
}

#[inline]

fn composite_cmyk_black_overlap(dst: &mut [u32], src_buf: &[u32], opacity: f64, fill_opacity: f64) {
    let combined_opa = (opacity * fill_opacity).clamp(0.0, 1.0);
    if combined_opa <= 0.0 {
        return;
    }
    for (dst_px, &src) in dst.iter_mut().zip(src_buf.iter()) {
        let src_a = (src >> 24) & 0xff;
        if src_a == 0 {
            continue;
        }
        let sa = (src_a as f64 / 255.0) * combined_opa;
        let da = ((*dst_px >> 24) & 0xff) as f64 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.0 {
            continue;
        }
        let sr = ((src >> 16) & 0xff) as f64 / 255.0;
        let sg = ((src >> 8) & 0xff) as f64 / 255.0;
        let sb = (src & 0xff) as f64 / 255.0;
        let dr = ((*dst_px >> 16) & 0xff) as f64 / 255.0;
        let dg = ((*dst_px >> 8) & 0xff) as f64 / 255.0;
        let db = (*dst_px & 0xff) as f64 / 255.0;
        let rr = (sa * (1.0 - da) * sr + da * (1.0 - sa) * dr) / out_a;
        let rg = (sa * (1.0 - da) * sg + da * (1.0 - sa) * dg) / out_a;
        let rb = (sa * (1.0 - da) * sb + da * (1.0 - sa) * db) / out_a;
        let oa = (out_a.clamp(0.0, 1.0) * 255.0).round() as u32;
        let or = (rr.clamp(0.0, 1.0) * 255.0).round() as u32;
        let og = (rg.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ob = (rb.clamp(0.0, 1.0) * 255.0).round() as u32;
        *dst_px = (oa << 24) | (or << 16) | (og << 8) | ob;
    }
}

pub(super) fn composite_source_normal(
    dst: &mut [u32],
    src_buf: &[u32],
    opacity: f64,
    fill_opacity: f64,
    mode: CanvasLayerBlendMode,
) {
    if opacity <= 0.0 || fill_opacity <= 0.0 {
        return;
    }
    let use_special = fill_opacity < 1.0 - 1e-6 && is_special_fill_opacity_mode(mode);
    let combined_opa = opacity * fill_opacity;
    for (idx, dst_px) in dst.iter_mut().enumerate() {
        let src = src_buf[idx];
        let src_a = (src >> 24) & 0xff;
        if src_a == 0 {
            continue;
        }
        if use_special {
            *dst_px = blend_argb_with_fill(*dst_px, src, opacity, fill_opacity, mode, idx);
        } else {
            let eff_a = (src_a as f64 * combined_opa).round().clamp(0.0, 255.0) as u32;
            if eff_a == 0 {
                continue;
            }
            let eff_src = (eff_a << 24) | (src & 0x00FF_FFFF);
            *dst_px = blend_argb(*dst_px, eff_src, mode, idx);
        }
    }
}

fn composite_source_with_knockout(
    dst: &mut [u32],
    src_buf: &[u32],
    opacity: f64,
    fill_opacity: f64,
    mode: CanvasLayerBlendMode,
    knockout_bg: Option<&[u32]>,
) {
    if opacity <= 0.0 {
        return;
    }
    for (idx, dst_px) in dst.iter_mut().enumerate() {
        let src = src_buf[idx];
        let src_a = (src >> 24) & 0xff;
        if src_a == 0 {
            continue;
        }
        // Knockout 挖空形状仅由 pixel_alpha * opacity 决定，不受 fill_opacity 缩小！
        let shape_a = (src_a as f64 / 255.0) * opacity;
        let ko_px = knockout_bg.map_or(0u32, |bg| bg[idx]);
        let after_ko = apply_knockout_argb(*dst_px, ko_px, shape_a);
        *dst_px = if fill_opacity > 0.0 {
            blend_argb_with_fill(after_ko, src, opacity, fill_opacity, mode, idx)
        } else {
            after_ko
        };
    }
}

/// 将 ARGB 画布缓冲裁切为紧凑非零外接矩形并打包为 `PsdLayer`。
pub(super) fn argb_buf_to_psd_layer(
    name: String,
    visible: bool,
    opacity: u8,
    clipping_mask: bool,
    blend_mode_key: String,
    argb: &[u32],
    width: usize,
    height: usize,
) -> Option<PsdLayer> {
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0usize;
    let mut max_y = 0usize;

    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            if (argb[row + x] >> 24) & 0xff != 0 {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x + 1 > max_x {
                    max_x = x + 1;
                }
                if y + 1 > max_y {
                    max_y = y + 1;
                }
            }
        }
    }

    if min_x >= max_x || min_y >= max_y {
        return None;
    }

    let out_w = max_x - min_x;
    let out_h = max_y - min_y;
    let mut bitmap = vec![0u8; out_w * out_h * 4];
    for y in 0..out_h {
        let src_row = (min_y + y) * width + min_x;
        let dst_row = y * out_w * 4;
        for x in 0..out_w {
            let px = argb[src_row + x];
            let di = dst_row + x * 4;
            bitmap[di] = ((px >> 16) & 0xff) as u8;
            bitmap[di + 1] = ((px >> 8) & 0xff) as u8;
            bitmap[di + 2] = (px & 0xff) as u8;
            bitmap[di + 3] = ((px >> 24) & 0xff) as u8;
        }
    }

    Some(PsdLayer {
        name,
        visible,
        opacity,
        clipping_mask,
        blend_mode_key,
        bitmap,
        bitmap_width: out_w as i32,
        bitmap_height: out_h as i32,
        bitmap_left: min_x as i32,
        bitmap_top: min_y as i32,
        is_group: false,
        group_id: None,
        parent_group_id: None,
        expanded: true,
    })
}

