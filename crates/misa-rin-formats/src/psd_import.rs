mod cmyk;
mod composite;
mod decode;
mod emit;
mod gradient;
mod mask;
#[cfg(test)]
mod tests;
mod tree;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::blend::is_special_fill_opacity_mode;
use crate::psd_icc::PsdIccConverter;
use crate::rin::CanvasLayerBlendMode;

use cmyk::render_cmyk_document_to_argb;
use composite::{argb_buf_to_psd_layer, render_sibling_nodes_into};
use decode::{decode_image_data_section, decode_single_layer};
use emit::emit_nodes_bottom_up;
use tree::{
    detect_locked_background_argb, tree_has_cmyk_black_blend, tree_has_visible_adjustment,
    tree_may_require_backdrop_composite, tree_requires_backdrop_composite,
};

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
pub(super) struct DecodedLayer {
    pub(super) name: String,
    pub(super) visible: bool,
    pub(super) opacity: u8,
    pub(super) fill_opacity: u8,
    pub(super) knockout: u8,
    pub(super) blend_clipped_elements: bool,
    pub(super) blend_interior_effects_as_group: bool,
    pub(super) clipping_mask: bool,
    pub(super) blend_mode_key: String,
    pub(super) bitmap: Vec<u8>,
    pub(super) bitmap_width: i32,
    pub(super) bitmap_height: i32,
    pub(super) bitmap_left: i32,
    pub(super) bitmap_top: i32,
    /// 可选后置蒙版（当 `lmgm` 或 `vmgm` 为真时，特效生成后再以此蒙版裁剪）。
    pub(super) post_fx_mask: Option<Vec<u8>>,
    /// 可选特效形状轮廓 Alpha（用于带渐变/图案内部透明度的矢量形状层，确保描边/投影依据矢量+蒙版轮廓而非渐变内部透明度）。
    pub(super) fx_shape_alpha: Option<Vec<u8>>,
}

impl DecodedLayer {
    pub(super) fn into_psd_layer(self) -> PsdLayer {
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

    pub(super) fn to_canvas_argb(&self, width: usize, height: usize) -> Vec<u32> {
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

