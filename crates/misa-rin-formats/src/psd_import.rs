#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::blend::{
    apply_knockout_argb, blend_argb, blend_argb_with_fill, blend_atop_rgb,
    is_special_fill_opacity_mode,
};
use crate::psd_adjustments::PreparedAdjustment;
use crate::psd_effects::{
    EffectContext, apply_interior_effects_onto_dst, composite_layer_with_effects,
    effects_max_outward_margin, render_pattern_rgba,
};
use crate::psd_icc::PsdIccConverter;
use crate::rin::CanvasLayerBlendMode;

pub struct PsdDocument {
    pub width: i32,
    pub height: i32,
    pub layers: Vec<PsdLayer>,
}

pub struct PsdLayer {
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    pub clipping_mask: bool,
    pub blend_mode_key: String,
    pub bitmap: Vec<u8>, // RGBA8888, tightly packed
    pub bitmap_width: i32,
    pub bitmap_height: i32,
    pub bitmap_left: i32,
    pub bitmap_top: i32,
    pub is_group: bool,
    pub group_id: Option<String>,
    pub parent_group_id: Option<String>,
    pub expanded: bool,
}

/// 内部全画布或局部矩形解码层表示（直通 RGBA8888）。
struct DecodedLayer {
    name: String,
    visible: bool,
    opacity: u8,
    fill_opacity: u8,
    knockout: u8,
    blend_clipped_elements: bool,
    blend_interior_effects_as_group: bool,
    clipping_mask: bool,
    blend_mode_key: String,
    bitmap: Vec<u8>,
    bitmap_width: i32,
    bitmap_height: i32,
    bitmap_left: i32,
    bitmap_top: i32,
    /// 可选后置蒙版（当 `lmgm` 或 `vmgm` 为真时，特效生成后再以此蒙版裁剪）。
    post_fx_mask: Option<Vec<u8>>,
    /// 可选特效形状轮廓 Alpha（用于带渐变/图案内部透明度的矢量形状层，确保描边/投影依据矢量+蒙版轮廓而非渐变内部透明度）。
    fx_shape_alpha: Option<Vec<u8>>,
}

impl DecodedLayer {
    fn into_psd_layer(self) -> PsdLayer {
        let mode = CanvasLayerBlendMode::from_psd_key(&self.blend_mode_key);
        let eff_opacity = if self.fill_opacity < 255 && !is_special_fill_opacity_mode(mode) {
            ((self.opacity as u32 * self.fill_opacity as u32 + 127) / 255) as u8
        } else {
            self.opacity
        };
        PsdLayer {
            name: self.name,
            visible: self.visible,
            opacity: eff_opacity,
            clipping_mask: self.clipping_mask,
            blend_mode_key: self.blend_mode_key,
            bitmap: self.bitmap,
            bitmap_width: self.bitmap_width,
            bitmap_height: self.bitmap_height,
            bitmap_left: self.bitmap_left,
            bitmap_top: self.bitmap_top,
            is_group: false,
            group_id: None,
            parent_group_id: None,
            expanded: true,
        }
    }

    fn to_canvas_argb(&self, width: usize, height: usize) -> Vec<u32> {
        let mut out = vec![0u32; width * height];
        let bw = self.bitmap_width.max(0) as usize;
        let bh = self.bitmap_height.max(0) as usize;
        let left = self.bitmap_left;
        let top = self.bitmap_top;
        for y in 0..bh {
            let cy = y as i32 + top;
            if cy < 0 || cy >= height as i32 {
                continue;
            }
            let src_row = y * bw;
            let dst_row = cy as usize * width;
            for x in 0..bw {
                let cx = x as i32 + left;
                if cx < 0 || cx >= width as i32 {
                    continue;
                }
                let si = (src_row + x) * 4;
                if si + 3 >= self.bitmap.len() {
                    continue;
                }
                let a = self.bitmap[si + 3] as u32;
                if a == 0 {
                    continue;
                }
                let r = self.bitmap[si] as u32;
                let g = self.bitmap[si + 1] as u32;
                let b = self.bitmap[si + 2] as u32;
                out[dst_row + cx as usize] = (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
        out
    }
}

pub fn import_psd(bytes: Vec<u8>) -> Result<PsdDocument, String> {
    let psd = psd::Psd::from_bytes(&bytes).map_err(|e| e.to_string())?;

    let width: i32 =
        i32::try_from(psd.width()).map_err(|_| format!("PSD 宽度超出范围：{}", psd.width()))?;
    let height: i32 =
        i32::try_from(psd.height()).map_err(|_| format!("PSD 高度超出范围：{}", psd.height()))?;
    if width <= 0 || height <= 0 {
        return Err(format!("无效的 PSD 尺寸：{}x{}", width, height));
    }

    let icc = PsdIccConverter::from_psd(&psd);

    // 仅当 PSD/PSB 真正 0 图层（且无组树）时，才解码底部 Image Data Section 作为唯一 "Background" 图层。
    // 当存在图层时，绝不读取底部合成图，严格逐层/逐组解码与自渲染。
    if psd.layers().is_empty() && psd.layer_tree().is_empty() {
        let bitmap =
            decode_image_data_section(&psd, icc.as_ref(), width as usize, height as usize)?;
        return Ok(PsdDocument {
            width,
            height,
            layers: vec![PsdLayer {
                name: "Background".to_string(),
                visible: true,
                opacity: 255,
                clipping_mask: false,
                blend_mode_key: "norm".to_string(),
                bitmap,
                bitmap_width: width,
                bitmap_height: height,
                bitmap_left: 0,
                bitmap_top: 0,
                is_group: false,
                group_id: None,
                parent_group_id: None,
                expanded: true,
            }],
        });
    }

    let w_usize = width as usize;
    let h_usize = height as usize;
    let tree = psd.layer_tree();
    let has_adjustments = tree_has_visible_adjustment(&psd, tree);

    // CMYK 文档包含可见调整图层时：在原生 CMYK 通道空间中执行合成与调整，最后统一经 ICC 转 sRGB。
    if psd.color_mode() == psd::ColorMode::Cmyk && has_adjustments && !tree.is_empty() {
        let canvas = render_cmyk_document_to_argb(&psd, tree, icc.as_ref(), w_usize, h_usize);
        let layers = match argb_buf_to_psd_layer(
            "Composite".to_string(),
            true,
            255,
            false,
            "norm".to_string(),
            &canvas,
            w_usize,
            h_usize,
        ) {
            Some(l) => vec![l],
            None => Vec::new(),
        };
        return Ok(PsdDocument {
            width,
            height,
            layers,
        });
    }

    // 预判定是否需要整文档底图合成（含调整图层），以便 RGB/Grayscale 文档在文档原生色彩空间中做完混合与调整后，再统一经 ICC 转 sRGB。
    let pre_needs_full_doc = has_adjustments || tree_may_require_backdrop_composite(&psd, tree);
    let defer_rgb_gray_icc = pre_needs_full_doc
        && icc.is_some()
        && psd.depth() != psd::PsdDepth::ThirtyTwo
        && matches!(
            psd.color_mode(),
            psd::ColorMode::Rgb | psd::ColorMode::Grayscale | psd::ColorMode::Duotone
        );
    let decode_icc = if defer_rgb_gray_icc {
        None
    } else {
        icc.as_ref()
    };

    // 预先并行解码所有叶子图层（含 SoCo / GdFl / 图层蒙版与羽化）
    let decoded_leaves: Vec<Option<DecodedLayer>> = {
        let src_layers = psd.layers();
        #[cfg(not(target_family = "wasm"))]
        {
            if src_layers.len() >= 5 {
                src_layers
                    .par_iter()
                    .map(|l| decode_single_layer(&psd, l, decode_icc, width, height))
                    .collect()
            } else {
                src_layers
                    .iter()
                    .map(|l| decode_single_layer(&psd, l, decode_icc, width, height))
                    .collect()
            }
        }
        #[cfg(target_family = "wasm")]
        {
            src_layers
                .iter()
                .map(|l| decode_single_layer(&psd, l, decode_icc, width, height))
                .collect()
        }
    };

    if tree.is_empty() {
        // 防御性兜底：若某些极端文件有 layers 但树为空
        let layers = decoded_leaves
            .into_iter()
            .flatten()
            .map(DecodedLayer::into_psd_layer)
            .collect();
        return Ok(PsdDocument {
            width,
            height,
            layers,
        });
    }

    // 检查整棵文档树是否需要依赖底层画布上下文的高级合成（调整图层 / Knockout / 带蒙版或透明度的 PassThrough 组 / Special-8 Fill Opacity / clbl==0 或带 iOpa 的剪贴基底 / 被剪贴 PassThrough 组 / CMYK 禁用混合模式）
    let needs_full_doc_composite = has_adjustments
        || tree_requires_backdrop_composite(&psd, tree, &decoded_leaves)
        || (psd.color_mode() == psd::ColorMode::Cmyk && tree_has_cmyk_black_blend(&psd, tree));

    if needs_full_doc_composite {
        let deep_ko_bg =
            detect_locked_background_argb(&psd, tree, &decoded_leaves, w_usize, h_usize);
        let mut canvas = vec![0u32; w_usize * h_usize];
        render_sibling_nodes_into(
            &psd,
            tree,
            &decoded_leaves,
            decode_icc,
            icc.as_ref().and_then(|c| c.gray_lut()),
            w_usize,
            h_usize,
            &mut canvas,
            deep_ko_bg.as_deref(),
            deep_ko_bg.as_deref(),
        );
        if defer_rgb_gray_icc {
            if let Some(ref conv) = icc {
                conv.convert_argb_in_place(&mut canvas);
            }
        }
        let layers = match argb_buf_to_psd_layer(
            "Composite".to_string(),
            true,
            255,
            false,
            "norm".to_string(),
            &canvas,
            w_usize,
            h_usize,
        ) {
            Some(l) => vec![l],
            None => Vec::new(),
        };
        return Ok(PsdDocument {
            width,
            height,
            layers,
        });
    }

    // 若预判为 defer_rgb_gray_icc 但最终走了独立图层路径，补做逐层 ICC 转换
    let mut decoded_leaves = decoded_leaves;
    if defer_rgb_gray_icc {
        if let Some(ref conv) = icc {
            for slot in decoded_leaves.iter_mut().flatten() {
                conv.convert_rgba_in_place(&mut slot.bitmap);
            }
        }
    }

    // 常规高保真路径：尽量保留独立图层可编辑性；
    // 普通 PassThrough / 标准隔离组尽量保留为原生可编辑图层分组；
    // Artboard/带组蒙版/带特效/特殊剪贴组合精确离屏合成单个图层。
    let mut out_bottom_up: Vec<PsdLayer> = Vec::new();
    emit_nodes_bottom_up(
        &psd,
        tree,
        &decoded_leaves,
        icc.as_ref(),
        w_usize,
        h_usize,
        None,
        &mut out_bottom_up,
    );
    // PsdDocument 约定为自顶向下（顶层在前）
    out_bottom_up.reverse();

    Ok(PsdDocument {
        width,
        height,
        layers: out_bottom_up,
    })
}

/// 判断一个组是否带有生效的组蒙版。
fn group_has_effective_mask(group: &psd::PsdGroup) -> bool {
    let Some(mask) = group.mask_data() else {
        return false;
    };
    let has_m2 = group.has_channel(psd::PsdChannelKind::UserSuppliedLayerMask);
    let has_m3 = group.has_channel(psd::PsdChannelKind::RealUserSuppliedLayerMask);
    if has_m3 {
        let user_enabled = !mask.is_real_disabled();
        let vec_enabled = !group.is_vector_mask_disabled();
        user_enabled || vec_enabled
    } else if has_m2 {
        if mask.is_disabled() {
            return false;
        }
        if group.has_vector_mask()
            && mask.is_from_rendering_other_data()
            && group.is_vector_mask_disabled()
        {
            return false;
        }
        true
    } else {
        !mask.is_disabled() && mask.default_color < 255
    }
}

/// 判断一个图层是否带有生效的图层蒙版。
fn layer_has_effective_mask(layer: &psd::PsdLayer) -> bool {
    let Some(mask) = layer.mask_data() else {
        return false;
    };
    let has_m2 = layer.has_channel(psd::PsdChannelKind::UserSuppliedLayerMask);
    let has_m3 = layer.has_channel(psd::PsdChannelKind::RealUserSuppliedLayerMask);
    if has_m3 {
        let user_enabled = !mask.is_real_disabled();
        let vec_enabled = !layer.is_vector_mask_disabled();
        user_enabled || vec_enabled
    } else if has_m2 {
        if mask.is_disabled() {
            return false;
        }
        if layer.has_vector_mask()
            && mask.is_from_rendering_other_data()
            && layer.is_vector_mask_disabled()
        {
            return false;
        }
        true
    } else {
        !mask.is_disabled() && mask.default_color < 255
    }
}

fn layer_is_adjustment(layer: &psd::PsdLayer) -> bool {
    layer.adjustment().is_some()
}

fn layer_has_active_effects(layer: &psd::PsdLayer) -> bool {
    layer.effects().map_or(false, |fx| fx.has_any_enabled())
}

fn group_has_active_effects(group: &psd::PsdGroup) -> bool {
    group.effects().map_or(false, |fx| fx.has_any_enabled())
}

fn tree_has_visible_adjustment(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
    for node in nodes {
        match node {
            psd::PsdNode::Layer(idx) => {
                if let Some(l) = psd.layers().get(*idx) {
                    if l.visible() && layer_is_adjustment(l) {
                        return true;
                    }
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                let visible = psd.groups().get(group_id).map_or(true, |g| g.visible());
                if visible && tree_has_visible_adjustment(psd, children) {
                    return true;
                }
            }
        }
    }
    false
}

/// 在解码叶子像素前做的轻量判定（用于决定 RGB/Gray ICC 是否延后至全画布合成后一次性执行）。
fn tree_may_require_backdrop_composite(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
    for node in nodes {
        match node {
            psd::PsdNode::Layer(idx) => {
                let Some(l) = psd.layers().get(*idx) else {
                    continue;
                };
                if !l.visible() {
                    continue;
                }
                if layer_is_adjustment(l) || l.knockout() != 0 || layer_has_active_effects(l) {
                    return true;
                }
                if l.fill_opacity() < 255 {
                    let key_bytes = l.blend_mode_key();
                    let key = String::from_utf8_lossy(&key_bytes);
                    if is_special_fill_opacity_mode(CanvasLayerBlendMode::from_psd_key(&key)) {
                        return true;
                    }
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                let Some(group) = psd.groups().get(group_id) else {
                    if tree_may_require_backdrop_composite(psd, children) {
                        return true;
                    }
                    continue;
                };
                if !group.visible() {
                    continue;
                }
                if group.knockout() != 0 || group_has_active_effects(group) {
                    return true;
                }
                let is_pt =
                    group.blend_mode() == psd::BlendMode::PassThrough && group.artboard().is_none();
                if is_pt {
                    if group.opacity() < 255
                        || group.fill_opacity() < 255
                        || group_has_effective_mask(group)
                    {
                        return true;
                    }
                    if tree_may_require_backdrop_composite(psd, children) {
                        return true;
                    }
                } else {
                    if tree_may_require_backdrop_composite(psd, children) {
                        return true;
                    }
                    if group.fill_opacity() < 255 {
                        let key_bytes = group.blend_mode_key();
                        let key = String::from_utf8_lossy(&key_bytes);
                        if is_special_fill_opacity_mode(CanvasLayerBlendMode::from_psd_key(&key)) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn node_has_visible_content(
    psd: &psd::Psd,
    node: &psd::PsdNode,
    decoded_leaves: &[Option<DecodedLayer>],
) -> bool {
    match node {
        psd::PsdNode::Layer(idx) => {
            if let Some(l) = psd.layers().get(*idx) {
                if l.visible() && layer_is_adjustment(l) {
                    return true;
                }
            }
            decoded_leaves
                .get(*idx)
                .and_then(|o| o.as_ref())
                .map_or(false, |d| d.visible)
        }
        psd::PsdNode::Group { group_id, children } => {
            let visible = psd.groups().get(group_id).map_or(true, |g| g.visible());
            if !visible {
                return false;
            }
            if psd
                .groups()
                .get(group_id)
                .and_then(|g| g.artboard())
                .map_or(false, |ab| ab.background_type != 3)
            {
                return true;
            }
            children
                .iter()
                .any(|c| node_has_visible_content(psd, c, decoded_leaves))
        }
    }
}

/// 判断节点子树中是否存在必须读取文档底图上下文才能精准合成的特性：
/// - 任意层/组设置了 Knockout (`knko != 0`)
/// - PassThrough 组带有 opacity < 255 / fill_opacity < 255 / 组蒙版 / 被非空兄弟剪贴
/// - 任意可见层/组带有 Special-8 模式的 fill_opacity < 255
/// - 任意剪贴基底设置了 `clbl == false` 或 `fill_opacity < 255` 且上方有有效剪贴兄弟
fn tree_requires_backdrop_composite(
    psd: &psd::Psd,
    nodes: &[psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
) -> bool {
    // 按自底向上顺序同时检查剪贴组关系（以及被剪贴子节点自身是否带有特效）
    let bottom_up: Vec<&psd::PsdNode> = nodes.iter().rev().collect();
    let mut i = 0usize;
    while i < bottom_up.len() {
        let node = bottom_up[i];
        i += 1;
        if node_is_clipping(psd, node) {
            continue;
        }
        let mut has_effective_clipped = false;
        while i < bottom_up.len() && node_is_clipping(psd, bottom_up[i]) {
            if node_has_visible_content(psd, bottom_up[i], decoded_leaves) {
                has_effective_clipped = true;
            }
            if node_or_descendants_have_effects(psd, bottom_up[i]) {
                return true;
            }
            i += 1;
        }

        match node {
            psd::PsdNode::Layer(idx) => {
                let Some(l) = psd.layers().get(*idx) else {
                    continue;
                };
                if !l.visible() {
                    continue;
                }
                if l.knockout() != 0 || layer_has_active_effects(l) {
                    return true;
                }
                if has_effective_clipped && (!l.blend_clipped_elements() || l.fill_opacity() < 255)
                {
                    return true;
                }
                if l.fill_opacity() < 255 {
                    let key_bytes = l.blend_mode_key();
                    let key = String::from_utf8_lossy(&key_bytes);
                    let mode = CanvasLayerBlendMode::from_psd_key(&key);
                    if is_special_fill_opacity_mode(mode) {
                        return true;
                    }
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                let Some(group) = psd.groups().get(group_id) else {
                    if tree_requires_backdrop_composite(psd, children, decoded_leaves) {
                        return true;
                    }
                    continue;
                };
                if !group.visible() {
                    continue;
                }
                if group.knockout() != 0 || group_has_active_effects(group) {
                    return true;
                }
                if has_effective_clipped
                    && (!group.blend_clipped_elements() || group.fill_opacity() < 255)
                {
                    return true;
                }
                let is_pt =
                    group.blend_mode() == psd::BlendMode::PassThrough && group.artboard().is_none();
                if is_pt {
                    if group.opacity() < 255
                        || group.fill_opacity() < 255
                        || group_has_effective_mask(group)
                        || has_effective_clipped
                    {
                        return true;
                    }
                    if tree_requires_backdrop_composite(psd, children, decoded_leaves) {
                        return true;
                    }
                } else {
                    if tree_requires_backdrop_composite(psd, children, decoded_leaves) {
                        return true;
                    }
                    if group.fill_opacity() < 255 {
                        let key_bytes = group.blend_mode_key();
                        let key = String::from_utf8_lossy(&key_bytes);
                        let mode = CanvasLayerBlendMode::from_psd_key(&key);
                        if is_special_fill_opacity_mode(mode) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn node_or_descendants_have_effects(psd: &psd::Psd, node: &psd::PsdNode) -> bool {
    match node {
        psd::PsdNode::Layer(idx) => psd
            .layers()
            .get(*idx)
            .map_or(false, |l| l.visible() && layer_has_active_effects(l)),
        psd::PsdNode::Group { group_id, children } => {
            if let Some(g) = psd.groups().get(group_id) {
                if !g.visible() {
                    return false;
                }
                if group_has_active_effects(g) {
                    return true;
                }
            }
            children
                .iter()
                .any(|c| node_or_descendants_have_effects(psd, c))
        }
    }
}

/// 检查文档最底层是否为 Photoshop 锁定的 Background 图层（供 Deep Knockout 作为挖空目标底图）。
fn detect_locked_background_argb(
    psd: &psd::Psd,
    top_down_tree: &[psd::PsdNode],
    decoded_leaves: &[Option<DecodedLayer>],
    width: usize,
    height: usize,
) -> Option<Vec<u32>> {
    // 自顶向下的最后一个节点即文档最底层
    let psd::PsdNode::Layer(bottom_idx) = top_down_tree.last()? else {
        return None;
    };
    let layer = psd.layers().get(*bottom_idx)?;
    if !layer.visible() {
        return None;
    }
    let is_locked_bg = (layer.is_transparency_protected()
        && !layer.has_channel(psd::PsdChannelKind::TransparencyMask))
        || (layer.name().eq_ignore_ascii_case("Background")
            && !layer.has_channel(psd::PsdChannelKind::TransparencyMask));
    if !is_locked_bg {
        return None;
    }
    let decoded = decoded_leaves.get(*bottom_idx)?.as_ref()?;
    Some(decoded.to_canvas_argb(width, height))
}

fn node_is_clipping(psd: &psd::Psd, node: &psd::PsdNode) -> bool {
    match node {
        psd::PsdNode::Layer(idx) => psd
            .layers()
            .get(*idx)
            .map_or(false, |l| l.is_clipping_mask()),
        psd::PsdNode::Group { group_id, .. } => psd
            .groups()
            .get(group_id)
            .map_or(false, |g| g.is_clipping_mask()),
    }
}

fn node_is_visible(psd: &psd::Psd, node: &psd::PsdNode) -> bool {
    match node {
        psd::PsdNode::Layer(idx) => psd.layers().get(*idx).map_or(false, |l| l.visible()),
        psd::PsdNode::Group { group_id, .. } => {
            psd.groups().get(group_id).map_or(true, |g| g.visible())
        }
    }
}

/// 按自底向上顺序输出保留独立图层的 `PsdLayer` 列表（无外层 Knockout/PT-Mask/调整层依赖的常规路径）。
fn emit_nodes_bottom_up(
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
fn build_adjustment_mask_plane(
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
fn apply_adjustment_to_argb_buffer(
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
fn fill_artboard_background(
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

fn clip_argb_to_rect(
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
fn render_isolated_node_content(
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
fn apply_clipped_siblings_atop(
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
fn apply_clipped_siblings_atop_masked(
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

/// 判断 PassThrough 组子树内所有可见子图层是否都为普通 Normal 混合（无调整层、无非 Normal 混合、无 Knockout）。
fn subtree_is_pure_normal_visible(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
    for node in nodes {
        match node {
            psd::PsdNode::Layer(idx) => {
                let Some(l) = psd.layers().get(*idx) else {
                    continue;
                };
                if !l.visible() {
                    continue;
                }
                if layer_is_adjustment(l)
                    || l.blend_mode() != psd::BlendMode::Normal
                    || l.knockout() != 0
                {
                    return false;
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                let Some(g) = psd.groups().get(group_id) else {
                    continue;
                };
                if !g.visible() {
                    continue;
                }
                if g.knockout() != 0 {
                    return false;
                }
                match g.blend_mode() {
                    psd::BlendMode::Normal => {}
                    psd::BlendMode::PassThrough => {
                        if !subtree_is_pure_normal_visible(psd, children) {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
        }
    }
    true
}

/// 将被剪贴兄弟节点乘上基底形状 Alpha 后，直接按各自混合模式合成到外层画布 `dst`
/// （用于 `clbl == false`、基底带 `fill_opacity < 255`、基底为调整图层、或被剪贴到 `PassThrough` 组的场景）。
#[allow(clippy::too_many_arguments)]
fn composite_clipped_siblings_direct(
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

fn extract_shape_alpha_u8(argb: &[u32], opacity: f64) -> Vec<u8> {
    let opa = opacity.clamp(0.0, 1.0);
    argb.iter()
        .map(|&px| {
            let a = ((px >> 24) & 0xff) as f64;
            (a * opa).round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

fn extract_shape_alpha_f32(argb: &[u32]) -> Vec<f32> {
    argb.iter()
        .map(|&px| (((px >> 24) & 0xff) as f32) / 255.0)
        .collect()
}

fn subtree_has_off_canvas_layer(
    psd: &psd::Psd,
    nodes: &[psd::PsdNode],
    width: i32,
    height: i32,
) -> bool {
    for node in nodes {
        match node {
            psd::PsdNode::Layer(idx) => {
                if let Some(l) = psd.layers().get(*idx) {
                    if l.visible()
                        && l.width() > 0
                        && l.height() > 0
                        && (l.layer_left() < 0
                            || l.layer_top() < 0
                            || l.layer_right() > width
                            || l.layer_bottom() > height)
                    {
                        return true;
                    }
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                if psd.groups().get(group_id).map_or(true, |g| g.visible())
                    && subtree_has_off_canvas_layer(psd, children, width, height)
                {
                    return true;
                }
            }
        }
    }
    false
}

/// 将带有画布外像素的单个图层解码到带 `pad` 外扩缓冲区的 ARGB 缓冲中（原点偏移 `(+pad, +pad)`）。
fn decode_layer_into_padded_argb(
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
fn render_children_into_padded_argb(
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

fn pad_argb_canvas(src: &[u32], w: usize, h: usize, pad: usize) -> Vec<u32> {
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

fn unpad_argb_canvas(src: &[u32], dst: &mut [u32], w: usize, h: usize, pad: usize) {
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
fn render_sibling_nodes_into(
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
fn is_cmyk_black_blend_mode(mode: CanvasLayerBlendMode) -> bool {
    matches!(
        mode,
        CanvasLayerBlendMode::Difference
            | CanvasLayerBlendMode::Exclusion
            | CanvasLayerBlendMode::Subtract
    )
}

fn tree_has_cmyk_black_blend(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
    for node in nodes {
        match node {
            psd::PsdNode::Layer(idx) => {
                if let Some(l) = psd.layers().get(*idx) {
                    if l.visible()
                        && matches!(
                            l.blend_mode(),
                            psd::BlendMode::Difference
                                | psd::BlendMode::Exclusion
                                | psd::BlendMode::Subtract
                        )
                    {
                        return true;
                    }
                }
            }
            psd::PsdNode::Group { group_id, children } => {
                if let Some(g) = psd.groups().get(group_id) {
                    if !g.visible() {
                        continue;
                    }
                    if matches!(
                        g.blend_mode(),
                        psd::BlendMode::Difference
                            | psd::BlendMode::Exclusion
                            | psd::BlendMode::Subtract
                    ) || tree_has_cmyk_black_blend(psd, children)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Photoshop CMYK 模式下不支持 Difference / Exclusion / Subtract：重叠区域（`sa * da`）按全油墨黑 `(0, 0, 0)` 输出。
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

fn composite_source_normal(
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
fn argb_buf_to_psd_layer(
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

/// 解码单个 `psd::PsdLayer`（处理光栅通道、SoCo 纯色填充、GdFl 渐变填充、图层蒙版与羽化/密度及可选 ICC 转换）。
fn decode_single_layer(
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

/// 将 Photoshop `vmsk`/`vsms` 矢量蒙版（三次贝塞尔子路径 + 布尔运算）栅格化为抗锯齿 8-bit 全画布蒙版。
fn rasterize_vector_mask(vmsk: &psd::VectorMaskData, width: usize, height: usize) -> Vec<u8> {
    let pixel_count = width * height;
    if width == 0 || height == 0 || vmsk.subpaths.is_empty() {
        let init_val: u8 = if vmsk.initial_fill_rule != 0 { 255 } else { 0 };
        let mut acc = vec![init_val; pixel_count];
        if vmsk.invert {
            for v in &mut acc {
                *v = 255 - *v;
            }
        }
        return acc;
    }

    // Photoshop 矢量蒙版语义：即使 `initial_fill_rule == 1`（现代 PS 默认写入），
    // 当首条子路径为 Combine (1) / Intersect (3) / Xor (0) 时，蒙版以该路径形状本身为起点（非全白底）；
    // 仅当首条子路径为 Subtract (2) 时，才等价于从全白背景减去该路径！
    let mut acc = vec![0u8; pixel_count];
    let mut has_started = false;
    for sp in &vmsk.subpaths {
        if sp.knots.len() < 2 {
            continue;
        }
        let sp_mask = rasterize_single_subpath(sp, width, height);
        if !has_started {
            if sp.operation == 2 {
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = 255 - s;
                }
            } else {
                acc.copy_from_slice(&sp_mask);
            }
            has_started = true;
            continue;
        }
        match sp.operation {
            0 => {
                // Exclude overlapping (Xor)
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    let a = *dst as f32 / 255.0;
                    let b = s as f32 / 255.0;
                    let out = (a + b - 2.0 * a * b).clamp(0.0, 1.0);
                    *dst = (out * 255.0).round() as u8;
                }
            }
            2 => {
                // Subtract front shape
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = (*dst).min(255 - s);
                }
            }
            3 => {
                // Intersect shape areas
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = (*dst).min(s);
                }
            }
            _ => {
                // Combine (1 or -1)
                for (dst, &s) in acc.iter_mut().zip(sp_mask.iter()) {
                    *dst = (*dst).max(s);
                }
            }
        }
    }

    if vmsk.invert {
        for v in &mut acc {
            *v = 255 - *v;
        }
    }
    acc
}

fn flatten_cubic_bezier(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    depth: u32,
    out: &mut Vec<(f64, f64)>,
) {
    // 计算控制点到弦的近似偏差（像素单位）
    let dx = p3.0 - p0.0;
    let dy = p3.1 - p0.1;
    let d1 = ((p1.0 - p3.0) * dy - (p1.1 - p3.1) * dx).abs();
    let d2 = ((p2.0 - p3.0) * dy - (p2.1 - p3.1) * dx).abs();
    let len_sq = dx * dx + dy * dy;
    let tol_sq = 0.04; // ~0.2px 精度
    if depth >= 6 || (d1 + d2) * (d1 + d2) <= tol_sq * len_sq.max(1e-6) {
        out.push(p3);
        return;
    }
    let m01 = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
    let m12 = ((p1.0 + p2.0) * 0.5, (p1.1 + p2.1) * 0.5);
    let m23 = ((p2.0 + p3.0) * 0.5, (p2.1 + p3.1) * 0.5);
    let m012 = ((m01.0 + m12.0) * 0.5, (m01.1 + m12.1) * 0.5);
    let m123 = ((m12.0 + m23.0) * 0.5, (m12.1 + m23.1) * 0.5);
    let mid = ((m012.0 + m123.0) * 0.5, (m012.1 + m123.1) * 0.5);
    flatten_cubic_bezier(p0, m01, m012, mid, depth + 1, out);
    flatten_cubic_bezier(mid, m123, m23, p3, depth + 1, out);
}

fn rasterize_single_subpath(sp: &psd::VectorSubpath, width: usize, height: usize) -> Vec<u8> {
    let w_f = width as f64;
    let h_f = height as f64;
    let n = sp.knots.len();
    let mut poly: Vec<(f64, f64)> = Vec::with_capacity(n * 4);

    let first = sp.knots[0].anchor;
    poly.push((first.0 * w_f, first.1 * h_f));

    let seg_count = if sp.closed { n } else { n.saturating_sub(1) };
    for i in 0..seg_count {
        let k0 = &sp.knots[i];
        let k1 = &sp.knots[(i + 1) % n];
        let p0 = (k0.anchor.0 * w_f, k0.anchor.1 * h_f);
        let p1 = (k0.ctrl_out.0 * w_f, k0.ctrl_out.1 * h_f);
        let p2 = (k1.ctrl_in.0 * w_f, k1.ctrl_in.1 * h_f);
        let p3 = (k1.anchor.0 * w_f, k1.anchor.1 * h_f);
        flatten_cubic_bezier(p0, p1, p2, p3, 0, &mut poly);
    }

    if poly.len() < 3 {
        return vec![0u8; width * height];
    }

    // 4x4 超采样扫描线多边形填充（Even-Odd 规则，抗锯齿）
    let mut out = vec![0u8; width * height];
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &(_, y) in &poly {
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    }
    let y_start = (min_y.floor() as isize).clamp(0, height as isize) as usize;
    let y_end = (max_y.ceil() as isize).clamp(0, height as isize) as usize;
    if y_start >= y_end {
        return out;
    }

    // 预构建边表 (x0, y0, x1, y1)
    let mut edges: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(poly.len());
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if (a.1 - b.1).abs() > 1e-9 {
            if a.1 < b.1 {
                edges.push((a.0, a.1, b.0, b.1));
            } else {
                edges.push((b.0, b.1, a.0, a.1));
            }
        }
    }

    let mut xs: Vec<f64> = Vec::with_capacity(32);
    let mut row_cov = vec![0u16; width];
    const SS: usize = 4;
    const SUB_OFFSETS: [f64; SS] = [0.125, 0.375, 0.625, 0.875];

    for y in y_start..y_end {
        row_cov.fill(0);
        for &oy in &SUB_OFFSETS {
            let sy = y as f64 + oy;
            xs.clear();
            for &(x0, y0, x1, y1) in &edges {
                if sy >= y0 && sy < y1 {
                    let t = (sy - y0) / (y1 - y0);
                    xs.push(x0 + t * (x1 - x0));
                }
            }
            if xs.len() < 2 {
                continue;
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let x_lo = pair[0].clamp(0.0, w_f);
                let x_hi = pair[1].clamp(0.0, w_f);
                if x_hi <= x_lo {
                    continue;
                }
                let px_start = (x_lo.floor() as usize).min(width);
                let px_end = (x_hi.ceil() as usize).min(width);
                for x in px_start..px_end {
                    let xf = x as f64;
                    let mut hits = 0u16;
                    for &ox in &SUB_OFFSETS {
                        let sx = xf + ox;
                        if sx >= x_lo && sx < x_hi {
                            hits += 1;
                        }
                    }
                    row_cov[x] += hits;
                }
            }
        }
        let dst_row = y * width;
        for x in 0..width {
            if row_cov[x] > 0 {
                // row_cov[x] in 0..=16 -> 0..=255
                out[dst_row + x] = ((row_cov[x] as u32 * 255 + 8) / 16).min(255) as u8;
            }
        }
    }

    out
}

fn combine_optional_masks(a: Option<Vec<u8>>, b: Option<Vec<u8>>) -> Option<Vec<u8>> {
    match (a, b) {
        (Some(mut ma), Some(mb)) => {
            for (dst, &v) in ma.iter_mut().zip(mb.iter()) {
                *dst = ((*dst as u32 * v as u32 + 127) / 255) as u8;
            }
            Some(ma)
        }
        (Some(ma), None) => Some(ma),
        (None, Some(mb)) => Some(mb),
        (None, None) => None,
    }
}

/// 构造图层的 `(pre_fx_mask, post_fx_mask)` 对：
/// - 分别解析用户光栅蒙版（`-3` 或非渲染来源的 `-2`）与矢量蒙版（`vmsk`/`vsms` 或渲染来源 `-2`），
///   确保双蒙版各自独立施加自己的羽化与密度后再相乘！
/// - 当存在图层样式且 `lmgm`/`vmgm` 为真时，把对应蒙版放入 `post_fx_mask`（特效渲染后再裁切）。
fn build_layer_masks_for_fx(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    canvas_w: usize,
    canvas_h: usize,
    is_generated_fill: bool,
    has_fx: bool,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let ch_m2 = layer.channel_bytes(psd::PsdChannelKind::UserSuppliedLayerMask);
    let ch_m3 = layer.channel_bytes(psd::PsdChannelKind::RealUserSuppliedLayerMask);
    // 预栅格化的形状/填充层（含 cached 像素通道且带 SoCo/GdFl/PtFl 或 CS6+ vstk/vscg）已将矢量轮廓
    // 与矢量描边烘焙进 -1 透明通道，无需在无 -2 蒙版时重复叠加 vmsk（避免裁掉外描边或双次抗锯齿）；
    // 普通像素层、动态生成填充层与组则必须独立栅格化 vmsk。
    let vmsk_baked_in_alpha = !is_generated_fill
        && (layer.solid_color().is_some()
            || layer.gradient_fill().is_some()
            || layer.pattern_fill().is_some()
            || layer.has_vector_shape_content());
    build_masks_split_for_fx(
        layer.mask_data(),
        ch_m2.as_deref(),
        ch_m3.as_deref(),
        layer.vector_mask(),
        layer.has_vector_mask(),
        layer.is_vector_mask_disabled(),
        vmsk_baked_in_alpha,
        has_fx && layer.layer_mask_hides_effects(),
        has_fx && layer.vector_mask_hides_effects(),
        psd.depth(),
        canvas_w,
        canvas_h,
    )
}

fn build_group_masks_for_fx(
    psd: &psd::Psd,
    group: &psd::PsdGroup,
    canvas_w: usize,
    canvas_h: usize,
    has_fx: bool,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let ch_m2 = group.channel_bytes(psd::PsdChannelKind::UserSuppliedLayerMask);
    let ch_m3 = group.channel_bytes(psd::PsdChannelKind::RealUserSuppliedLayerMask);
    build_masks_split_for_fx(
        group.mask_data(),
        ch_m2.as_deref(),
        ch_m3.as_deref(),
        group.vector_mask(),
        group.has_vector_mask(),
        group.is_vector_mask_disabled(),
        false,
        has_fx && group.layer_mask_hides_effects(),
        has_fx && group.vector_mask_hides_effects(),
        psd.depth(),
        canvas_w,
        canvas_h,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_masks_split_for_fx(
    mask_opt: Option<&psd::LayerMaskData>,
    ch_m2: Option<&[u8]>,
    ch_m3: Option<&[u8]>,
    vector_mask: Option<&psd::VectorMaskData>,
    has_vector_mask: bool,
    vector_mask_disabled: bool,
    vmsk_baked_in_alpha: bool,
    layer_mask_hides_fx: bool,
    vector_mask_hides_fx: bool,
    depth: psd::PsdDepth,
    canvas_w: usize,
    canvas_h: usize,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let mut user_plane: Option<Vec<u8>> = None;
    let mut vec_plane: Option<Vec<u8>> = None;

    let vmsk_has_paths = vector_mask.map_or(false, |v| {
        !v.disabled && (!v.subpaths.is_empty() || v.initial_fill_rule != 0)
    });

    if let Some(mask) = mask_opt {
        let has_m3 = ch_m3.is_some() && mask.real_rect.is_some();
        let u_feather = mask.user_mask_feather.unwrap_or(0.0);
        let u_density = mask.user_mask_density.unwrap_or(255);
        let v_feather = mask.vector_mask_feather.unwrap_or(0.0);
        let v_density = mask.vector_mask_density.unwrap_or(255);

        if has_m3 {
            let user_disabled = mask.is_real_disabled();
            let vec_disabled = vector_mask_disabled;
            if !(user_disabled && vec_disabled) {
                let need_split = u_feather > 0.05
                    || u_density < 255
                    || v_feather > 0.05
                    || v_density < 255
                    || user_disabled
                    || vec_disabled
                    || layer_mask_hides_fx
                    || vector_mask_hides_fx;

                if need_split && vmsk_has_paths {
                    if !user_disabled {
                        if let Some((rt, rl, rb, rr)) = mask.real_rect {
                            let rdef = mask.real_default_color.unwrap_or(255);
                            let mut m3 = rasterize_mask_channel(
                                ch_m3,
                                (rt, rl, rb, rr),
                                rdef,
                                mask.is_real_inverted(),
                                depth,
                                canvas_w,
                                canvas_h,
                            );
                            apply_feather_and_density(
                                &mut m3, canvas_w, canvas_h, u_feather, u_density,
                            );
                            user_plane = Some(m3);
                        }
                    }
                    if !vec_disabled {
                        if let Some(vmsk) = vector_mask {
                            let mut vp = rasterize_vector_mask(vmsk, canvas_w, canvas_h);
                            apply_feather_and_density(
                                &mut vp, canvas_w, canvas_h, v_feather, v_density,
                            );
                            vec_plane = Some(vp);
                        }
                    }
                } else {
                    // 回落到原始组合通道逻辑
                    let combined = build_mask_plane(
                        mask,
                        ch_m2,
                        ch_m3,
                        has_vector_mask,
                        vector_mask_disabled,
                        depth,
                        canvas_w,
                        canvas_h,
                    );
                    user_plane = combined;
                }
            }
        } else {
            // 无 -3 通道：判断 -2 是矢量渲染蒙版 (`fl & 0x08`) 还是用户光栅蒙版
            if mask.is_from_rendering_other_data() {
                if !mask.is_disabled() && !(has_vector_mask && vector_mask_disabled) {
                    let mut plane = rasterize_mask_channel(
                        ch_m2,
                        (mask.top, mask.left, mask.bottom, mask.right),
                        mask.default_color,
                        mask.is_inverted(),
                        depth,
                        canvas_w,
                        canvas_h,
                    );
                    let f = mask
                        .vector_mask_feather
                        .or(mask.user_mask_feather)
                        .unwrap_or(0.0);
                    let d = mask
                        .vector_mask_density
                        .or(mask.user_mask_density)
                        .unwrap_or(255);
                    apply_feather_and_density(&mut plane, canvas_w, canvas_h, f, d);
                    vec_plane = Some(plane);
                }
            } else {
                // -2 是纯用户光栅蒙版
                if !mask.is_disabled() {
                    let mut plane = rasterize_mask_channel(
                        ch_m2,
                        (mask.top, mask.left, mask.bottom, mask.right),
                        mask.default_color,
                        mask.is_inverted(),
                        depth,
                        canvas_w,
                        canvas_h,
                    );
                    apply_feather_and_density(&mut plane, canvas_w, canvas_h, u_feather, u_density);
                    user_plane = Some(plane);
                }
                // 若同时携带独立矢量蒙版（-2 为纯用户蒙版且无 -3 时，-2 不包含矢量蒙版），单独栅格化矢量蒙版！
                if vmsk_has_paths
                    && !vector_mask_disabled
                    && (!vmsk_baked_in_alpha
                        || v_feather > 0.05
                        || v_density < 255
                        || vector_mask_hides_fx)
                {
                    if let Some(vmsk) = vector_mask {
                        let mut vp = rasterize_vector_mask(vmsk, canvas_w, canvas_h);
                        apply_feather_and_density(
                            &mut vp, canvas_w, canvas_h, v_feather, v_density,
                        );
                        vec_plane = Some(vp);
                    }
                }
            }
        }
    } else if vmsk_has_paths && !vector_mask_disabled && !vmsk_baked_in_alpha {
        if let Some(vmsk) = vector_mask {
            vec_plane = Some(rasterize_vector_mask(vmsk, canvas_w, canvas_h));
        }
    }

    let mut pre: Option<Vec<u8>> = None;
    let mut post: Option<Vec<u8>> = None;
    if let Some(u) = user_plane {
        if layer_mask_hides_fx {
            post = combine_optional_masks(post, Some(u));
        } else {
            pre = combine_optional_masks(pre, Some(u));
        }
    }
    if let Some(v) = vec_plane {
        if vector_mask_hides_fx {
            post = combine_optional_masks(post, Some(v));
        } else {
            pre = combine_optional_masks(pre, Some(v));
        }
    }
    (pre, post)
}

fn build_layer_mask_plane(
    psd: &psd::Psd,
    layer: &psd::PsdLayer,
    canvas_w: usize,
    canvas_h: usize,
) -> Option<Vec<u8>> {
    let (pre, post) = build_layer_masks_for_fx(psd, layer, canvas_w, canvas_h, false, false);
    combine_optional_masks(pre, post)
}

fn build_group_mask_plane(
    psd: &psd::Psd,
    group: &psd::PsdGroup,
    canvas_w: usize,
    canvas_h: usize,
) -> Option<Vec<u8>> {
    let (pre, post) = build_group_masks_for_fx(psd, group, canvas_w, canvas_h, false);
    combine_optional_masks(pre, post)
}

#[allow(clippy::too_many_arguments)]
fn build_mask_plane(
    mask: &psd::LayerMaskData,
    ch_m2: Option<&[u8]>,
    ch_m3: Option<&[u8]>,
    has_vector_mask: bool,
    vector_mask_disabled: bool,
    depth: psd::PsdDepth,
    canvas_w: usize,
    canvas_h: usize,
) -> Option<Vec<u8>> {
    let has_m3 = ch_m3.is_some() && mask.real_rect.is_some();

    if has_m3 {
        let user_disabled = mask.is_real_disabled();
        let vec_disabled = vector_mask_disabled;
        if user_disabled && vec_disabled {
            return None;
        }

        let u_feather = mask.user_mask_feather.unwrap_or(0.0);
        let u_density = mask.user_mask_density.unwrap_or(255);
        let v_feather = mask.vector_mask_feather.unwrap_or(0.0);
        let v_density = mask.vector_mask_density.unwrap_or(255);

        if vec_disabled {
            let (rt, rl, rb, rr) = mask.real_rect?;
            let rdef = mask.real_default_color.unwrap_or(255);
            let mut m3 = rasterize_mask_channel(
                ch_m3,
                (rt, rl, rb, rr),
                rdef,
                mask.is_real_inverted(),
                depth,
                canvas_w,
                canvas_h,
            );
            apply_feather_and_density(&mut m3, canvas_w, canvas_h, u_feather, u_density);
            return Some(m3);
        }

        if user_disabled {
            let mut m2 = rasterize_mask_channel(
                ch_m2,
                (mask.top, mask.left, mask.bottom, mask.right),
                mask.default_color,
                mask.is_inverted(),
                depth,
                canvas_w,
                canvas_h,
            );
            apply_feather_and_density(&mut m2, canvas_w, canvas_h, v_feather, v_density);
            return Some(m2);
        }

        // 同时启用用户蒙版 (-3) 与矢量蒙版 (已合并到 -2)：
        let mut m2 = rasterize_mask_channel(
            ch_m2,
            (mask.top, mask.left, mask.bottom, mask.right),
            mask.default_color,
            mask.is_inverted(),
            depth,
            canvas_w,
            canvas_h,
        );
        apply_feather_and_density(&mut m2, canvas_w, canvas_h, v_feather, v_density);

        if u_feather > 0.0 || u_density < 255 {
            let (rt, rl, rb, rr) = mask.real_rect?;
            let rdef = mask.real_default_color.unwrap_or(255);
            let mut m3 = rasterize_mask_channel(
                ch_m3,
                (rt, rl, rb, rr),
                rdef,
                mask.is_real_inverted(),
                depth,
                canvas_w,
                canvas_h,
            );
            apply_feather_and_density(&mut m3, canvas_w, canvas_h, u_feather, u_density);
            for (dst, &u) in m2.iter_mut().zip(m3.iter()) {
                *dst = ((*dst as u32 * u as u32 + 127) / 255) as u8;
            }
        }
        return Some(m2);
    }

    // 单蒙版路径（只有 -2 或纯 default_color）
    if mask.is_disabled() {
        return None;
    }
    if has_vector_mask && mask.is_from_rendering_other_data() && vector_mask_disabled {
        return None;
    }

    let mut plane = rasterize_mask_channel(
        ch_m2,
        (mask.top, mask.left, mask.bottom, mask.right),
        mask.default_color,
        mask.is_inverted(),
        depth,
        canvas_w,
        canvas_h,
    );

    let (feather, density) = if mask.is_from_rendering_other_data() {
        (
            mask.vector_mask_feather
                .or(mask.user_mask_feather)
                .unwrap_or(0.0),
            mask.vector_mask_density
                .or(mask.user_mask_density)
                .unwrap_or(255),
        )
    } else {
        (
            mask.user_mask_feather.unwrap_or(0.0),
            mask.user_mask_density.unwrap_or(255),
        )
    };

    apply_feather_and_density(&mut plane, canvas_w, canvas_h, feather, density);
    Some(plane)
}

fn rasterize_mask_channel(
    ch: Option<&[u8]>,
    rect: (i32, i32, i32, i32),
    default_color: u8,
    invert: bool,
    depth: psd::PsdDepth,
    canvas_w: usize,
    canvas_h: usize,
) -> Vec<u8> {
    let mut plane = vec![default_color; canvas_w * canvas_h];
    let (mt, ml, mb, mr) = rect;
    let mw = (mr as i64 - ml as i64).max(0) as usize;
    let mh = (mb as i64 - mt as i64).max(0) as usize;

    if let Some(buf) = ch {
        if mw > 0 && mh > 0 && !buf.is_empty() {
            let row_bytes = depth.row_bytes(mw as u32);
            let cw_i = canvas_w as i32;
            let ch_i = canvas_h as i32;
            let clip_l = ml.clamp(0, cw_i);
            let clip_t = mt.clamp(0, ch_i);
            let clip_r = mr.clamp(0, cw_i);
            let clip_b = mb.clamp(0, ch_i);
            if clip_r > clip_l && clip_b > clip_t {
                let src_ox = (clip_l - ml) as usize;
                let src_oy = (clip_t - mt) as usize;
                let out_w = (clip_r - clip_l) as usize;
                let out_h = (clip_b - clip_t) as usize;
                if depth == psd::PsdDepth::Eight && buf.len() >= mw.saturating_mul(mh) {
                    for y in 0..out_h {
                        let sy = src_oy + y;
                        let cy = clip_t as usize + y;
                        let s_start = sy * mw + src_ox;
                        let d_start = cy * canvas_w + clip_l as usize;
                        plane[d_start..d_start + out_w]
                            .copy_from_slice(&buf[s_start..s_start + out_w]);
                    }
                } else {
                    for y in 0..out_h {
                        let sy = src_oy + y;
                        let cy = clip_t as usize + y;
                        let dst_row = cy * canvas_w + clip_l as usize;
                        for x in 0..out_w {
                            let sx = src_ox + x;
                            plane[dst_row + x] = sample_alpha_u8(buf, sx, sy, mw, row_bytes, depth);
                        }
                    }
                }
            }
        }
    }

    if invert {
        for v in &mut plane {
            *v = 255 - *v;
        }
    }
    plane
}

fn apply_feather_and_density(
    plane: &mut [u8],
    width: usize,
    height: usize,
    feather: f64,
    density: u8,
) {
    if feather > 0.05 && width > 0 && height > 0 {
        gaussian_blur_mask_in_place(plane, width, height, feather);
    }
    if density < 255 {
        let d = density as u32;
        let inv_d = 255 - d;
        for m in plane.iter_mut() {
            *m = ((*m as u32 * d + 255 * inv_d + 127) / 255) as u8;
        }
    }
}

fn apply_mask_plane_to_argb(argb: &mut [u32], mask_plane: &[u8]) {
    for (px, &m) in argb.iter_mut().zip(mask_plane.iter()) {
        let a = (*px >> 24) & 0xff;
        if a == 0 {
            continue;
        }
        let na = (a * m as u32 + 127) / 255;
        *px = (na << 24) | (*px & 0x00FF_FFFF);
    }
}

/// 对单通道 8-bit 蒙版执行 Photoshop 语义的高斯羽化（`sigma = feather_radius`）。
fn gaussian_blur_mask_in_place(plane: &mut [u8], width: usize, height: usize, sigma: f64) {
    let radius = (3.0 * sigma).ceil().max(1.0) as usize;
    let work_est = width.saturating_mul(height).saturating_mul(radius);
    if work_est > 80_000_000 {
        box_blur_3pass_in_place(plane, width, height, sigma);
        return;
    }

    let klen = radius * 2 + 1;
    let mut kernel = vec![0.0f32; klen];
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    let mut sum = 0.0f64;
    for i in 0..klen {
        let d = i as isize - radius as isize;
        let w = (-(d * d) as f64 * inv_2s2).exp();
        kernel[i] = w as f32;
        sum += w;
    }
    let inv_sum = (1.0 / sum) as f32;
    for k in &mut kernel {
        *k *= inv_sum;
    }

    let mut temp = vec![0.0f32; width * height];
    let w_isize = width as isize;
    let h_isize = height as isize;
    let r_isize = radius as isize;

    // Horizontal pass
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut acc = 0.0f32;
            let xi = x as isize;
            for k in -r_isize..=r_isize {
                let sx = (xi + k).clamp(0, w_isize - 1) as usize;
                acc += plane[row + sx] as f32 * kernel[(k + r_isize) as usize];
            }
            temp[row + x] = acc;
        }
    }

    // Vertical pass
    for y in 0..height {
        let yi = y as isize;
        let dst_row = y * width;
        for x in 0..width {
            let mut acc = 0.0f32;
            for k in -r_isize..=r_isize {
                let sy = (yi + k).clamp(0, h_isize - 1) as usize;
                acc += temp[sy * width + x] * kernel[(k + r_isize) as usize];
            }
            plane[dst_row + x] = acc.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// 大尺寸/极大半径兜底：Peter Kovesi 3-pass Box Blur 近似高斯模糊，复杂度 O(W*H)。
fn box_blur_3pass_in_place(plane: &mut [u8], width: usize, height: usize, sigma: f64) {
    let w_ideal = ((12.0 * sigma * sigma / 3.0) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl % 2 == 0 && wl > 1 {
        wl -= 1;
    }
    let wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma - 3.0 * (wl * wl) as f64 - 12.0 * wl as f64 - 9.0)
        / (-4.0 * wl as f64 - 4.0);
    let m = m_ideal.round().clamp(0.0, 3.0) as usize;

    let mut cur: Vec<f32> = plane.iter().map(|&v| v as f32).collect();
    let mut tmp = vec![0.0f32; width * height];

    for pass in 0..3 {
        let box_w = if pass < m { wl } else { wu };
        let r = box_w / 2;
        if r == 0 {
            continue;
        }
        let inv = 1.0 / (2 * r + 1) as f32;
        // Horizontal
        for y in 0..height {
            let row = y * width;
            let first = cur[row];
            let last = cur[row + width - 1];
            let mut acc = first * (r + 1) as f32;
            for i in 1..=r {
                acc += cur[row + i.min(width - 1)];
            }
            for x in 0..width {
                tmp[row + x] = acc * inv;
                let add_x = x + r + 1;
                let sub_x = x as isize - r as isize;
                let add_v = if add_x < width {
                    cur[row + add_x]
                } else {
                    last
                };
                let sub_v = if sub_x >= 0 {
                    cur[row + sub_x as usize]
                } else {
                    first
                };
                acc += add_v - sub_v;
            }
        }
        // Vertical
        for x in 0..width {
            let first = tmp[x];
            let last = tmp[(height - 1) * width + x];
            let mut acc = first * (r + 1) as f32;
            for i in 1..=r {
                acc += tmp[i.min(height - 1) * width + x];
            }
            for y in 0..height {
                cur[y * width + x] = acc * inv;
                let add_y = y + r + 1;
                let sub_y = y as isize - r as isize;
                let add_v = if add_y < height {
                    tmp[add_y * width + x]
                } else {
                    last
                };
                let sub_v = if sub_y >= 0 {
                    tmp[sub_y as usize * width + x]
                } else {
                    first
                };
                acc += add_v - sub_v;
            }
        }
    }

    for (dst, &v) in plane.iter_mut().zip(cur.iter()) {
        *dst = v.round().clamp(0.0, 255.0) as u8;
    }
}

/// 渲染 Photoshop `GdFl` 渐变填充层为全画布 sRGB RGBA8888（原生色彩空间插值 + 32-bit 线性光/ICC 转换）。
fn render_gradient_fill_rgba(
    grad: &psd::GradientFillData,
    color_mode: psd::ColorMode,
    depth: psd::PsdDepth,
    icc: Option<&PsdIccConverter>,
    width: usize,
    height: usize,
) -> Option<Vec<u8>> {
    let pixel_count = width.checked_mul(height)?;
    let mut out = vec![0u8; pixel_count.checked_mul(4)?];
    if width == 0 || height == 0 || grad.color_stops.is_empty() {
        return Some(out);
    }

    let w = width as f64;
    let h = height as f64;
    // Photoshop 渐变填充中心位于整像素 `(floor(W/2), floor(H/2))` + 偏移，
    // 终点向量取射线与包围盒交点按 scale 缩放后的整像素 floor 坐标，并在整像素 `(x, y)` 处求值。
    let cx = (w * 0.5).floor() + (grad.offset_x / 100.0) * w;
    let cy = (h * 0.5).floor() + (grad.offset_y / 100.0) * h;
    let rad = grad.angle.to_radians();
    // Photoshop angle: 0° = right (+x), 90° = up (-y)
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let scale = (grad.scale / 100.0).max(1e-4);
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let (dx_f, dy_f) = if cos_a.abs() * half_h >= sin_a.abs() * half_w {
        let sx = if cos_a >= 0.0 { 1.0 } else { -1.0 };
        let dx = half_w * scale * sx;
        let dy = if cos_a.abs() > 1e-9 {
            -dx * (sin_a / cos_a)
        } else {
            0.0
        };
        (dx, dy)
    } else {
        let sy = if sin_a >= 0.0 { 1.0 } else { -1.0 };
        let dy = -half_h * scale * sy;
        let dx = if sin_a.abs() > 1e-9 {
            -dy * (cos_a / sin_a)
        } else {
            0.0
        };
        (dx, dy)
    };
    let vx = (cx + dx_f).floor() - cx;
    let vy = (cy + dy_f).floor() - cy;
    let v_len_sq = vx * vx + vy * vy;
    let use_int_vec = v_len_sq >= 1e-6;
    let fallback_span = (w * cos_a.abs() + h * sin_a.abs()).max(1.0) * scale;
    let radial_span = (0.5 * (w * w + h * h).sqrt()).max(1.0) * scale;

    // 预计算每个像素的归一化 t 值并填充 alpha 通道
    let mut ts = vec![0.0f64; pixel_count];
    for y in 0..height {
        let py = y as f64 - cy;
        let row_idx = y * width;
        for x in 0..width {
            let px = x as f64 - cx;
            let raw_t = match &grad.gradient_type {
                b"Rdl " => ((px * px + py * py).sqrt() / radial_span).clamp(0.0, 1.0),
                b"Rflc" => {
                    if use_int_vec {
                        ((px * vx + py * vy).abs() / v_len_sq).clamp(0.0, 1.0)
                    } else {
                        ((px * cos_a - py * sin_a).abs() / (0.5 * fallback_span)).clamp(0.0, 1.0)
                    }
                }
                b"Angl" => {
                    let a = (-py).atan2(px) - rad;
                    let norm = ((-a) / std::f64::consts::TAU).rem_euclid(1.0);
                    norm.clamp(0.0, 1.0)
                }
                b"Dmnd" => {
                    let u = (px * cos_a - py * sin_a).abs();
                    let v = (px * sin_a + py * cos_a).abs();
                    let span = if use_int_vec {
                        v_len_sq.sqrt().max(1.0)
                    } else {
                        (0.5 * fallback_span).max(1.0)
                    };
                    ((u + v) / span).clamp(0.0, 1.0)
                }
                _ => {
                    if use_int_vec {
                        (0.5 + (px * vx + py * vy) / (2.0 * v_len_sq)).clamp(0.0, 1.0)
                    } else {
                        (0.5 + (px * cos_a - py * sin_a) / fallback_span).clamp(0.0, 1.0)
                    }
                }
            };
            let t = if grad.reverse { 1.0 - raw_t } else { raw_t };
            let pi = row_idx + x;
            ts[pi] = t;
            let a = sample_gradient_opacity(&grad.opacity_stops, t);
            out[pi * 4 + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    let first_raw = grad.color_stops[0].raw_color;
    match first_raw {
        psd::GradientStopColor::Cmyk(_) => {
            let mut cmyk_ink = Vec::with_capacity(pixel_count * 4);
            for &t in &ts {
                let [c, m, y, k] = sample_gradient_cmyk(&grad.color_stops, t);
                cmyk_ink.push((c.clamp(0.0, 100.0) * 2.55).round() as u8);
                cmyk_ink.push((m.clamp(0.0, 100.0) * 2.55).round() as u8);
                cmyk_ink.push((y.clamp(0.0, 100.0) * 2.55).round() as u8);
                cmyk_ink.push((k.clamp(0.0, 100.0) * 2.55).round() as u8);
            }
            if let Some(rgb) = icc.and_then(|c| c.convert_cmyk_ink_to_rgb(&cmyk_ink)) {
                for (px, s) in out.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                    px[0] = s[0];
                    px[1] = s[1];
                    px[2] = s[2];
                }
            } else {
                for (px, ink) in out.chunks_exact_mut(4).zip(cmyk_ink.chunks_exact(4)) {
                    let c = ink[0] as f64 / 255.0;
                    let m = ink[1] as f64 / 255.0;
                    let y = ink[2] as f64 / 255.0;
                    let k = ink[3] as f64 / 255.0;
                    px[0] = ((1.0 - c) * (1.0 - k) * 255.0).round() as u8;
                    px[1] = ((1.0 - m) * (1.0 - k) * 255.0).round() as u8;
                    px[2] = ((1.0 - y) * (1.0 - k) * 255.0).round() as u8;
                }
            }
        }
        psd::GradientStopColor::Lab(_) => {
            for (px, &t) in out.chunks_exact_mut(4).zip(ts.iter()) {
                let [l, a, b] = sample_gradient_lab(&grad.color_stops, t);
                let (r, g, bl) = lab_d50_to_srgb_u8(l as f32, a as f32, b as f32);
                px[0] = r;
                px[1] = g;
                px[2] = bl;
            }
        }
        psd::GradientStopColor::Gray(_) => {
            if depth == psd::PsdDepth::ThirtyTwo {
                let mut gray_f32 = Vec::with_capacity(pixel_count);
                for &t in &ts {
                    let gry = sample_gradient_gray(&grad.color_stops, t);
                    gray_f32.push((1.0 - gry / 100.0).clamp(0.0, 1.0) as f32);
                }
                if let Some(rgb) = icc.and_then(|c| c.convert_f32_gray_to_srgb_u8(&gray_f32)) {
                    for (px, s) in out.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                        px[0] = s[0];
                        px[1] = s[1];
                        px[2] = s[2];
                    }
                } else {
                    for (px, &g) in out.chunks_exact_mut(4).zip(gray_f32.iter()) {
                        let v = linear_f32_to_srgb_u8(g);
                        px[0] = v;
                        px[1] = v;
                        px[2] = v;
                    }
                }
            } else {
                for (px, &t) in out.chunks_exact_mut(4).zip(ts.iter()) {
                    let gry = sample_gradient_gray(&grad.color_stops, t);
                    let v = ((1.0 - gry / 100.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                    px[0] = v;
                    px[1] = v;
                    px[2] = v;
                }
                if let Some(conv) = icc {
                    conv.convert_rgba_in_place(&mut out);
                }
            }
        }
        psd::GradientStopColor::Rgb(_) => {
            if depth == psd::PsdDepth::ThirtyTwo && color_mode == psd::ColorMode::Rgb {
                let mut rgb_f32 = Vec::with_capacity(pixel_count * 3);
                for &t in &ts {
                    let [r, g, b] = sample_gradient_rgb_f64(&grad.color_stops, t);
                    rgb_f32.push((r / 255.0).clamp(0.0, 1.0) as f32);
                    rgb_f32.push((g / 255.0).clamp(0.0, 1.0) as f32);
                    rgb_f32.push((b / 255.0).clamp(0.0, 1.0) as f32);
                }
                if let Some(rgb) = icc.and_then(|c| c.convert_f32_rgb_to_srgb_u8(&rgb_f32)) {
                    for (px, s) in out.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                        px[0] = s[0];
                        px[1] = s[1];
                        px[2] = s[2];
                    }
                } else {
                    for (px, s) in out.chunks_exact_mut(4).zip(rgb_f32.chunks_exact(3)) {
                        px[0] = linear_f32_to_srgb_u8(s[0]);
                        px[1] = linear_f32_to_srgb_u8(s[1]);
                        px[2] = linear_f32_to_srgb_u8(s[2]);
                    }
                }
            } else {
                for (px, &t) in out.chunks_exact_mut(4).zip(ts.iter()) {
                    let [r, g, b] = sample_gradient_rgb_f64(&grad.color_stops, t);
                    px[0] = r.round().clamp(0.0, 255.0) as u8;
                    px[1] = g.round().clamp(0.0, 255.0) as u8;
                    px[2] = b.round().clamp(0.0, 255.0) as u8;
                }
                if let Some(conv) = icc {
                    conv.convert_rgba_in_place(&mut out);
                }
            }
        }
    }

    Some(out)
}

#[inline]
fn linear_f32_to_srgb_u8(v: f32) -> u8 {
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

fn gradient_bracket(stops: &[psd::GradientColorStop], t: f64) -> (usize, usize, f64) {
    if stops.len() <= 1 || t <= stops[0].location {
        return (0, 0, 0.0);
    }
    let last = stops.len() - 1;
    if t >= stops[last].location {
        return (last, last, 0.0);
    }
    for i in 0..last {
        let a = &stops[i];
        let b = &stops[i + 1];
        if t <= b.location {
            let span = (b.location - a.location).max(1e-6);
            let w = gradient_midpoint_weight((t - a.location) / span, a.midpoint);
            return (i, i + 1, w);
        }
    }
    (last, last, 0.0)
}

fn sample_gradient_rgb_f64(stops: &[psd::GradientColorStop], t: f64) -> [f64; 3] {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_rgb = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Rgb(c) => c,
        _ => [s.color[0] as f64, s.color[1] as f64, s.color[2] as f64],
    };
    let a = to_rgb(&stops[i0]);
    let b = to_rgb(&stops[i1]);
    [
        a[0] * (1.0 - w) + b[0] * w,
        a[1] * (1.0 - w) + b[1] * w,
        a[2] * (1.0 - w) + b[2] * w,
    ]
}

fn sample_gradient_cmyk(stops: &[psd::GradientColorStop], t: f64) -> [f64; 4] {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_cmyk = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Cmyk(c) => c,
        _ => [0.0, 0.0, 0.0, 0.0],
    };
    let a = to_cmyk(&stops[i0]);
    let b = to_cmyk(&stops[i1]);
    [
        a[0] * (1.0 - w) + b[0] * w,
        a[1] * (1.0 - w) + b[1] * w,
        a[2] * (1.0 - w) + b[2] * w,
        a[3] * (1.0 - w) + b[3] * w,
    ]
}

fn sample_gradient_lab(stops: &[psd::GradientColorStop], t: f64) -> [f64; 3] {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_lab = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Lab(c) => c,
        _ => [0.0, 0.0, 0.0],
    };
    let a = to_lab(&stops[i0]);
    let b = to_lab(&stops[i1]);
    [
        a[0] * (1.0 - w) + b[0] * w,
        a[1] * (1.0 - w) + b[1] * w,
        a[2] * (1.0 - w) + b[2] * w,
    ]
}

fn sample_gradient_gray(stops: &[psd::GradientColorStop], t: f64) -> f64 {
    let (i0, i1, w) = gradient_bracket(stops, t);
    let to_gray = |s: &psd::GradientColorStop| match s.raw_color {
        psd::GradientStopColor::Gray(g) => g,
        _ => 100.0 - (s.color[0] as f64 / 255.0) * 100.0,
    };
    let a = to_gray(&stops[i0]);
    let b = to_gray(&stops[i1]);
    a * (1.0 - w) + b * w
}

fn gradient_midpoint_weight(local_t: f64, midpoint_pct: f64) -> f64 {
    let t = local_t.clamp(0.0, 1.0);
    let m = (midpoint_pct / 100.0).clamp(0.05, 0.95);
    let u = if (m - 0.5).abs() < 1e-4 {
        t
    } else if t <= m {
        0.5 * (t / m)
    } else {
        0.5 + 0.5 * ((t - m) / (1.0 - m))
    };
    // Photoshop 渐变默认 100% 平滑度（Intr=4096）：线性与三次 Hermite 的 50/50 混合，
    // 在端点 0/0.5/1 严格保值，在中间段平滑过渡。
    0.5 * u + 0.5 * (u * u * (3.0 - 2.0 * u))
}

fn sample_gradient_opacity(stops: &[psd::GradientOpacityStop], t: f64) -> f64 {
    if stops.is_empty() {
        return 1.0;
    }
    if stops.len() == 1 || t <= stops[0].location {
        return stops[0].opacity;
    }
    let last = &stops[stops.len() - 1];
    if t >= last.location {
        return last.opacity;
    }
    for win in stops.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if t <= b.location {
            let span = (b.location - a.location).max(1e-6);
            let w = gradient_midpoint_weight((t - a.location) / span, a.midpoint);
            return a.opacity * (1.0 - w) + b.opacity * w;
        }
    }
    last.opacity
}

fn decode_image_data_section(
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
fn decode_planes_to_rgba(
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

// ---------------------------------------------------------------------------
// 原生 CMYK 空间合成与调整图层管线（确保 CMYK 调整图层严格按 C/M/Y/K 通道语义生效，
// 最终统一通过内嵌 CMYK ICC -> sRGB 转换输出）
// ---------------------------------------------------------------------------

/// 将包含可见调整图层的 CMYK 文档在原生 CMYK 通道空间合成并转为 sRGB ARGB。
fn render_cmyk_document_to_argb(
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

#[inline]
fn u16_to_u8(v: u16) -> u8 {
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
fn sample_raw_u8(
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
fn sample_alpha_u8(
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
fn lab_d50_to_srgb_u8(l: f32, a: f32, b: f32) -> (u8, u8, u8) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    fn zlib_compress(data: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn build_flat_psd(
        is_psb: bool,
        width: u32,
        height: u32,
        depth: u16,
        color_mode: u16,
        channels: u16,
        color_mode_data: &[u8],
        image_compression: u16,
        image_payload: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"8BPS");
        out.extend_from_slice(&(if is_psb { 2u16 } else { 1u16 }).to_be_bytes());
        out.extend_from_slice(&[0u8; 6]);
        out.extend_from_slice(&channels.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&depth.to_be_bytes());
        out.extend_from_slice(&color_mode.to_be_bytes());
        // Color Mode Data
        out.extend_from_slice(&(color_mode_data.len() as u32).to_be_bytes());
        out.extend_from_slice(color_mode_data);
        // Image Resources (empty)
        out.extend_from_slice(&0u32.to_be_bytes());
        // Layer and Mask Info (empty, 4B for PSD / 8B for PSB)
        if is_psb {
            out.extend_from_slice(&0u64.to_be_bytes());
        } else {
            out.extend_from_slice(&0u32.to_be_bytes());
        }
        // Image Data Section
        out.extend_from_slice(&image_compression.to_be_bytes());
        out.extend_from_slice(image_payload);
        out
    }

    #[test]
    fn flat_0layer_psd_and_psb_zip_and_zip_prediction() {
        // 2x1 RGB 8-bit: pixel0=(10,20,30), pixel1=(100,120,140)
        // ZIP without prediction (compression=2): planar R, G, B
        let raw_planes = vec![10u8, 100, 20, 120, 30, 140];
        let zip_payload = zlib_compress(&raw_planes);
        let psd_bytes = build_flat_psd(false, 2, 1, 8, 3, 3, &[], 2, &zip_payload);
        let doc = import_psd(psd_bytes).expect("ZIP flat PSD should import");
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.layers[0].name, "Background");
        assert_eq!(
            doc.layers[0].bitmap,
            vec![10, 20, 30, 255, 100, 120, 140, 255]
        );

        // ZIP with prediction (compression=3) on PSB v2: delta encoded per row
        let delta_planes = vec![10u8, 90, 20, 100, 30, 110];
        let zip_pred_payload = zlib_compress(&delta_planes);
        let psb_bytes = build_flat_psd(true, 2, 1, 8, 3, 3, &[], 3, &zip_pred_payload);
        let doc2 = import_psd(psb_bytes).expect("ZIP+Pred flat PSB should import");
        assert_eq!(doc2.layers.len(), 1);
        assert_eq!(
            doc2.layers[0].bitmap,
            vec![10, 20, 30, 255, 100, 120, 140, 255]
        );
    }

    #[test]
    fn bitmap_1bit_indexed_cmyk_and_lab_colormodes() {
        // 1. 1-bit Bitmap: 2x1 -> 0b0100_0000 => pixel0=0 (white 255), pixel1=1 (black 0)
        let bmp = build_flat_psd(false, 2, 1, 1, 0, 1, &[], 0, &[0b0100_0000]);
        let doc_bmp = import_psd(bmp).expect("1-bit bitmap should import");
        assert_eq!(
            doc_bmp.layers[0].bitmap,
            vec![255, 255, 255, 255, 0, 0, 0, 255]
        );

        // 2. Indexed 8-bit with 768B LUT
        let mut lut = vec![0u8; 768];
        lut[1] = 200; // R[1]
        lut[256 + 1] = 100; // G[1]
        lut[512 + 1] = 50; // B[1]
        let idx_psd = build_flat_psd(false, 1, 1, 8, 2, 1, &lut, 0, &[1]);
        let doc_idx = import_psd(idx_psd).expect("indexed PSD should import");
        assert_eq!(doc_idx.layers[0].bitmap, vec![200, 100, 50, 255]);

        // 3. CMYK 8-bit (inverted): C=0% (255), M=100% (0), Y=100% (0), K=0% (255) => pure Red (255,0,0)
        let cmyk_psd = build_flat_psd(false, 1, 1, 8, 4, 4, &[], 0, &[255, 0, 0, 255]);
        let doc_cmyk = import_psd(cmyk_psd).expect("CMYK PSD should import");
        assert_eq!(doc_cmyk.layers[0].bitmap, vec![255, 0, 0, 255]);

        // 4. Lab 8-bit: L=255 (100), a=128 (0), b=128 (0) => D50 white -> sRGB white (255,255,255)
        let lab_psd = build_flat_psd(false, 1, 1, 8, 9, 3, &[], 0, &[255, 128, 128]);
        let doc_lab = import_psd(lab_psd).expect("Lab PSD should import");
        assert_eq!(doc_lab.layers[0].bitmap, vec![255, 255, 255, 255]);
    }

    #[test]
    fn truncated_or_corrupt_psd_returns_err_without_panic() {
        for sample in [
            vec![],
            b"8BPS".to_vec(),
            b"8BPS\x00\x01\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00\x01\x00\x08\x00\x03".to_vec(),
            b"8BPS\x00\x01\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x00\x01\x00\x00\x00\x01\x00\x08\x00\x03\xFF\xFF\xFF\xFF".to_vec(),
        ] {
            let res = import_psd(sample);
            assert!(res.is_err());
        }
    }

    #[test]
    fn adjustment_layer_core_math_invert_threshold_posterize_levels_curves_hsl() {
        // 1. Invert
        let inv = PreparedAdjustment::prepare(
            &psd::AdjustmentLayerData::Invert,
            psd::ColorMode::Rgb,
            None,
        );
        assert_eq!(inv.apply_rgb(10, 100, 255), (245, 155, 0));

        // 2. Threshold (RGB & CMYK)
        let thrs_rgb = PreparedAdjustment::prepare(
            &psd::AdjustmentLayerData::Threshold { level: 128 },
            psd::ColorMode::Rgb,
            None,
        );
        assert_eq!(thrs_rgb.apply_rgb(200, 200, 200), (255, 255, 255));
        assert_eq!(thrs_rgb.apply_rgb(50, 50, 50), (0, 0, 0));

        let thrs_cmyk = PreparedAdjustment::prepare(
            &psd::AdjustmentLayerData::Threshold { level: 128 },
            psd::ColorMode::Cmyk,
            None,
        );
        assert_eq!(
            thrs_cmyk.apply_cmyk_psd(255, 255, 255, 255),
            (255, 255, 255, 255)
        );
        assert_eq!(thrs_cmyk.apply_cmyk_psd(50, 50, 50, 50), (255, 255, 255, 0));

        // 3. Posterize (levels = 4 -> 0, 85, 170, 255)
        let post = PreparedAdjustment::prepare(
            &psd::AdjustmentLayerData::Posterize { levels: 4 },
            psd::ColorMode::Rgb,
            None,
        );
        assert_eq!(post.apply_rgb(10, 100, 250), (0, 85, 255));

        // 4. Levels (output clamp + midtone gamma)
        let levl_data = psd::AdjustmentLayerData::Levels {
            records: vec![psd::LevelsChannelRecord {
                in_floor: 0,
                in_ceil: 255,
                out_floor: 50,
                out_ceil: 200,
                gamma: 100,
            }],
        };
        let levl = PreparedAdjustment::prepare(&levl_data, psd::ColorMode::Rgb, None);
        assert_eq!(levl.apply_rgb(0, 128, 255), (50, 125, 200));

        // 5. Curves (LUT direct + 2-point invert)
        let curv_data = psd::AdjustmentLayerData::Curves {
            is_map: false,
            channels: vec![psd::CurveChannel {
                channel_index: 0,
                data: psd::CurveChannelData::Points(vec![(0, 255), (255, 0)]),
            }],
        };
        let curv = PreparedAdjustment::prepare(&curv_data, psd::ColorMode::Rgb, None);
        assert_eq!(curv.apply_rgb(0, 100, 255), (255, 155, 0));

        // 6. Hue/Saturation range lightness (positive -> max(r,g,b), negative -> min(r,g,b))
        let hs_data = psd::AdjustmentLayerData::HueSaturation {
            colorize: false,
            colorization: [0, 0, 0],
            master: [0, 0, 0],
            ranges: vec![psd::HueSatRange {
                range: [315, 345, 15, 45],
                hue: 0,
                saturation: 0,
                lightness: 100,
            }],
        };
        let hs = PreparedAdjustment::prepare(&hs_data, psd::ColorMode::Rgb, None);
        assert_eq!(hs.apply_rgb(180, 100, 100), (180, 180, 180));

        // 7. Black & White 6-sector weights
        let bw_data = psd::AdjustmentLayerData::BlackAndWhite {
            reds: 40,
            yellows: 60,
            greens: 40,
            cyans: 60,
            blues: 20,
            magentas: 80,
            use_tint: false,
            tint_color: [225, 211, 179],
        };
        let bw = PreparedAdjustment::prepare(&bw_data, psd::ColorMode::Rgb, None);
        assert_eq!(bw.apply_rgb(255, 0, 0), (102, 102, 102));
    }

    #[test]
    fn icc_profile_resource_1039_parses_and_converts_via_moxcms() {
        // 构造一个带 Resource ID 1039 (Adobe RGB / Display P3) 的最小 1x1 0-layer PSD
        let p3 = moxcms::ColorProfile::new_display_p3();
        let icc_bytes = p3.encode().expect("encode Display P3 profile");

        let mut res_block = Vec::new();
        res_block.extend_from_slice(b"8BIM");
        res_block.extend_from_slice(&1039i16.to_be_bytes());
        res_block.extend_from_slice(&[0u8, 0u8]); // empty pascal name padded to 2B
        res_block.extend_from_slice(&(icc_bytes.len() as u32).to_be_bytes());
        res_block.extend_from_slice(&icc_bytes);
        if icc_bytes.len() % 2 == 1 {
            res_block.push(0);
        }

        let mut psd_bytes = Vec::new();
        psd_bytes.extend_from_slice(b"8BPS");
        psd_bytes.extend_from_slice(&1u16.to_be_bytes());
        psd_bytes.extend_from_slice(&[0u8; 6]);
        psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd_bytes.extend_from_slice(&1u32.to_be_bytes()); // H=1
        psd_bytes.extend_from_slice(&1u32.to_be_bytes()); // W=1
        psd_bytes.extend_from_slice(&8u16.to_be_bytes()); // 8-bit
        psd_bytes.extend_from_slice(&3u16.to_be_bytes()); // RGB mode
        psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // Color Mode Data
        psd_bytes.extend_from_slice(&(res_block.len() as u32).to_be_bytes());
        psd_bytes.extend_from_slice(&res_block);
        psd_bytes.extend_from_slice(&0u32.to_be_bytes()); // Layer & Mask Info
        psd_bytes.extend_from_slice(&0u16.to_be_bytes()); // Raw compression
        psd_bytes.extend_from_slice(&[50u8, 220u8, 60u8]); // P3 vivid green

        let parsed = psd::Psd::from_bytes(&psd_bytes).expect("parse PSD with ICC");
        assert!(parsed.icc_profile().is_some());

        let doc = import_psd(psd_bytes).expect("import PSD with Display P3 ICC");
        assert_eq!(doc.layers.len(), 1);
        // Display P3 (50, 220, 60) 转 sRGB 时，绿色饱和度超出 sRGB，R/G 分量会发生明显色域映射变化
        let px = &doc.layers[0].bitmap;
        assert_eq!(px[3], 255);
        assert_ne!(&px[0..3], &[50, 220, 60]);
    }

    #[test]
    fn decode_planes_to_rgba_guards_out_of_bounds_offsets_without_panic() {
        let r = [10u8, 20, 30, 40];
        let g = [50u8, 60, 70, 80];
        let b = [90u8, 100, 110, 120];
        let a = [255u8, 200, 150, 100];

        // src_offset_x + out_w > src_w and src_offset_y + out_h > src_h must fall back safely.
        let bmp = decode_planes_to_rgba(
            psd::ColorMode::Rgb,
            psd::PsdDepth::Eight,
            &[],
            None,
            [Some(&r), Some(&g), Some(&b), None],
            Some(&a),
            2,
            2,
            1,
            1,
            2,
            2,
        )
        .expect("out-of-bounds offset should safely fall back without panicking");
        // (0,0) samples source (1,1) -> index 3; out-of-bounds pixels stay transparent zero.
        assert_eq!(&bmp[0..4], &[40, 80, 120, 100]);
        assert_eq!(&bmp[4..16], &[0u8; 12]);

        // Overflowing offsets must also never panic.
        let overflow_bmp = decode_planes_to_rgba(
            psd::ColorMode::Rgb,
            psd::PsdDepth::Eight,
            &[],
            None,
            [Some(&r), Some(&g), Some(&b), None],
            Some(&a),
            2,
            2,
            usize::MAX,
            usize::MAX,
            2,
            2,
        )
        .expect("overflowing offset should safely fall back without panicking");
        assert_eq!(overflow_bmp, vec![0u8; 16]);
    }
}
