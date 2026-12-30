use crate::blend::is_special_fill_opacity_mode;
use crate::rin::CanvasLayerBlendMode;

use super::DecodedLayer;

/// 判断一个组是否带有生效的组蒙版。
pub(super) fn group_has_effective_mask(group: &psd::PsdGroup) -> bool {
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
pub(super) fn layer_has_effective_mask(layer: &psd::PsdLayer) -> bool {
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

pub(super) fn layer_is_adjustment(layer: &psd::PsdLayer) -> bool {
    layer.adjustment().is_some()
}

pub(super) fn layer_has_active_effects(layer: &psd::PsdLayer) -> bool {
    layer.effects().map_or(false, |fx| fx.has_any_enabled())
}

pub(super) fn group_has_active_effects(group: &psd::PsdGroup) -> bool {
    group.effects().map_or(false, |fx| fx.has_any_enabled())
}

pub(super) fn tree_has_visible_adjustment(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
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
pub(super) fn tree_may_require_backdrop_composite(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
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

pub(super) fn node_has_visible_content(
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
pub(super) fn tree_requires_backdrop_composite(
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

pub(super) fn node_or_descendants_have_effects(psd: &psd::Psd, node: &psd::PsdNode) -> bool {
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
pub(super) fn detect_locked_background_argb(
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

pub(super) fn node_is_clipping(psd: &psd::Psd, node: &psd::PsdNode) -> bool {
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

pub(super) fn node_is_visible(psd: &psd::Psd, node: &psd::PsdNode) -> bool {
    match node {
        psd::PsdNode::Layer(idx) => psd.layers().get(*idx).map_or(false, |l| l.visible()),
        psd::PsdNode::Group { group_id, .. } => {
            psd.groups().get(group_id).map_or(true, |g| g.visible())
        }
    }
}

/// 按自底向上顺序输出保留独立图层的 `PsdLayer` 列表（无外层 Knockout/PT-Mask/调整层依赖的常规路径）。

/// 判断 PassThrough 组子树内所有可见子图层是否都为普通 Normal 混合（无调整层、无非 Normal 混合、无 Knockout）。
pub(super) fn subtree_is_pure_normal_visible(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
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

pub(super) fn subtree_has_off_canvas_layer(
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

pub(super) fn is_cmyk_black_blend_mode(mode: CanvasLayerBlendMode) -> bool {
    matches!(
        mode,
        CanvasLayerBlendMode::Difference
            | CanvasLayerBlendMode::Exclusion
            | CanvasLayerBlendMode::Subtract
    )
}

pub(super) fn tree_has_cmyk_black_blend(psd: &psd::Psd, nodes: &[psd::PsdNode]) -> bool {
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
