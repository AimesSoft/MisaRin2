use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::asset::Scene3dAsset;
use super::color_blend::{clamp_rect_bounds, sample_argb_bilinear_premul};
use super::frame_prep::{
    effective_outline_argb, material_opacity_alpha_u32, prepare_scene3d_frame,
};
use super::raster_binning::{
    SCENE3D_BAND_H, SCENE3D_BAND_SCRATCH, VIS_MISS, VIS_OUTLINE, build_binned_triangles,
    rasterize_band_visibility,
};
use super::shading::{
    clear_bbox_difference, evaluate_surface_pixel, shade_gbuffer_pixel, shade_surface_components,
};
use super::stylized::{render_stylized_lineart_into_canvas, render_stylized_notan_2x_into_canvas};
use super::{
    Scene3dFrameOutput, Scene3dGBuffer, Scene3dGBufferPixel, Scene3dRenderParams,
    Scene3dShadingMode, should_use_stylized_ssaa,
};

/// 完整渲染一帧 3D 图层，并输出紧凑 Surface G-Buffer 与整幅画布 ARGB8888 像素。
pub fn render_scene3d_frame(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
) -> Scene3dFrameOutput {
    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let mut prepared = prepare_scene3d_frame(asset, params, cw, ch, true);
    let surface = prepared.surface.take().unwrap();
    let (_, _, bw, bh) = prepared.bbox;

    // 模型完全在画布外时直接返回空 bbox，零 G-Buffer 分配
    if bw == 0 || bh == 0 {
        let gbuffer = Scene3dGBuffer {
            canvas_w: cw,
            canvas_h: ch,
            bbox: (0, 0, 0, 0),
            pixels: Vec::new(),
            surface,
        };
        return Scene3dFrameOutput {
            canvas_w: cw,
            canvas_h: ch,
            bbox: (0, 0, 0, 0),
            canvas_argb: vec![0u32; (cw as usize) * (ch as usize)],
            gbuffer,
        };
    }

    let bbox = prepared.bbox;
    let binned = build_binned_triangles(asset, &prepared);
    let outline_argb = effective_outline_argb(params);

    // 4. 仅按紧凑 bbox 分配 G-Buffer，并按 Y-band 复用线程局部 L2 驻留 Visibility Buffer 并行光栅化
    let mut gb_pixels = vec![Scene3dGBufferPixel::default(); (bw as usize) * (bh as usize)];

    let band_h = SCENE3D_BAND_H;
    let num_bands = (bh + band_h - 1) / band_h;

    let shade_band_gbuffer = |band_idx: u32, band_gb: &mut [Scene3dGBufferPixel]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels = rasterize_band_visibility(band_idx, &prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            // Pass 3：仅对每个可见像素执行恰好一次着色写入 G-Buffer
            for di in 0..band_pixels {
                let tid = scratch.tri_id[di];
                if tid == VIS_MISS {
                    continue;
                }
                let z = scratch.depth[di];
                if tid == VIS_OUTLINE {
                    let slot = &mut band_gb[di];
                    slot.hit = 1;
                    slot.is_outline = 1;
                    slot.node_index = 0;
                    slot.depth = z;
                    slot.outline_argb = outline_argb;
                    continue;
                }
                let tri = &binned.surf_tris[tid as usize];
                let pdata = &prepared.draw_prims[tri.p_idx as usize];
                let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));
                let bcf = Vec3::new(
                    pdata.base_color_factor[0],
                    pdata.base_color_factor[1],
                    pdata.base_color_factor[2],
                );
                let w0 = scratch.w0[di];
                let w1 = scratch.w1[di];
                let w2 = 1.0 - w0 - w1;
                let (base_rgb, uv, ndotv, n_raw, light_rgb, add_rgb, guide_argb) =
                    evaluate_surface_pixel(
                        asset,
                        params,
                        &prepared,
                        pdata,
                        tex,
                        bcf,
                        tri.i0 as usize,
                        tri.i1 as usize,
                        tri.i2 as usize,
                        w0,
                        w1,
                        w2,
                        tri.normal_sign,
                        true,
                    );
                let slot = &mut band_gb[di];
                slot.hit = 1;
                slot.is_outline = 0;
                slot.node_index = pdata.node_index;
                slot.base_rgb = base_rgb;
                slot.u = uv.x;
                slot.v = uv.y;
                slot.depth = z;
                slot.ndotv = ndotv;
                slot.normal = n_raw.to_array();
                slot.light_rgb = light_rgb;
                slot.add_rgb = add_rgb;
                slot.guide_argb = guide_argb;
                slot.outline_argb = 0;
            }
        });
    };

    let band_len = (band_h as usize) * (bw as usize);
    #[cfg(not(target_family = "wasm"))]
    {
        gb_pixels
            .par_chunks_mut(band_len)
            .enumerate()
            .for_each(|(idx, gb)| {
                shade_band_gbuffer(idx as u32, gb);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let s = idx * band_len;
            let e = (s + band_len).min(gb_pixels.len());
            shade_band_gbuffer(idx as u32, &mut gb_pixels[s..e]);
        }
    }
    let _ = num_bands;

    let gbuffer = Scene3dGBuffer {
        canvas_w: cw,
        canvas_h: ch,
        bbox,
        pixels: gb_pixels,
        surface,
    };

    let mut canvas_argb = vec![0u32; (cw as usize) * (ch as usize)];
    match params.shading_mode {
        Scene3dShadingMode::LineArt => {
            let ss_scale = if should_use_stylized_ssaa(cw, ch) {
                2
            } else {
                1
            };
            render_stylized_lineart_into_canvas(
                &prepared,
                params,
                cw,
                ch,
                ss_scale,
                |_| asset,
                &mut canvas_argb,
            );
        }
        Scene3dShadingMode::Notan if should_use_stylized_ssaa(cw, ch) => {
            let paint_valid = paint_composited.filter(|p| {
                tex_w > 0 && tex_h > 0 && p.len() >= (tex_w as usize).saturating_mul(tex_h as usize)
            });
            render_stylized_notan_2x_into_canvas(
                &prepared,
                params,
                cw,
                |_| asset,
                |_| paint_valid.map(|p| (p, tex_w, tex_h)),
                &mut canvas_argb,
            );
        }
        _ => {
            recomposite_scene3d_from_gbuffer(
                &gbuffer,
                paint_composited,
                tex_w,
                tex_h,
                params,
                &mut canvas_argb,
                None,
            );
        }
    }

    Scene3dFrameOutput {
        canvas_w: cw,
        canvas_h: ch,
        bbox,
        canvas_argb,
        gbuffer,
    }
}

/// 交互旋转/缩放/平移无损快速渲染：
/// - 跳过 `TransformedSurfaceCache` 与 `Scene3dGBuffer` 构建；
/// - 原地复用调用方 `out_canvas_argb`，仅清零 `prev_bbox \ new_bbox` 差集并在每条 Y-band
///   内通过线程局部 L2 驻留 Visibility Buffer 消除 overdraw 着色、直写最终 ARGB8888 像素；
/// - 与 `render_scene3d_frame` 共用完全一致的着色数学，逐像素 100% 无损等价；
/// - 当 `paint_composited` 为 `None` 时完全跳过 UV 自绘层纹理采样；
/// - 返回本帧可见屏幕包围盒 `(x, y, w, h)`。
#[allow(clippy::too_many_arguments)]
pub fn render_scene3d_frame_interactive_into(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    out_canvas_argb: &mut [u32],
    _depth_scratch: &mut Vec<f32>,
) -> (u32, u32, u32, u32) {
    render_interactive(
        asset,
        paint_composited,
        tex_w,
        tex_h,
        params,
        canvas_w,
        canvas_h,
        prev_bbox,
        out_canvas_argb,
        false,
    )
}

/// 单节点拖拽预览。硬件光栅化允许轮廓边缘的亚像素差异，
/// 结束拖拽后仍由完整渲染重建可拾取的 G-Buffer。
#[allow(clippy::too_many_arguments)]
pub fn render_scene3d_frame_preview_into(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    out_canvas_argb: &mut [u32],
) -> (u32, u32, u32, u32) {
    render_interactive(
        asset,
        paint_composited,
        tex_w,
        tex_h,
        params,
        canvas_w,
        canvas_h,
        prev_bbox,
        out_canvas_argb,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_interactive(
    asset: &Scene3dAsset,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    canvas_w: u32,
    canvas_h: u32,
    prev_bbox: Option<(u32, u32, u32, u32)>,
    out_canvas_argb: &mut [u32],
    _preview: bool,
) -> (u32, u32, u32, u32) {
    let cw = canvas_w.max(1);
    let ch = canvas_h.max(1);
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total {
        return (0, 0, 0, 0);
    }

    let prepared = prepare_scene3d_frame(asset, params, cw, ch, false);
    let (bx0, by0, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        clear_bbox_difference(out_canvas_argb, cw, ch, prev_bbox, (0, 0, 0, 0));
        return (0, 0, 0, 0);
    }

    clear_bbox_difference(out_canvas_argb, cw, ch, prev_bbox, prepared.bbox);

    // 线稿模式交互期走 1× 屏幕空间墨线解算，确保拖拽/四视图实时稳定出线稿
    if params.shading_mode == Scene3dShadingMode::LineArt {
        render_stylized_lineart_into_canvas(
            &prepared,
            params,
            cw,
            ch,
            1,
            |_| asset,
            out_canvas_argb,
        );
        return prepared.bbox;
    }

    let binned = build_binned_triangles(asset, &prepared);
    let outline_argb = effective_outline_argb(params);
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = prepared.material_alpha_u32;
    let paint_valid = paint_composited.filter(|p| {
        tex_w > 0 && tex_h > 0 && p.len() >= (tex_w as usize).saturating_mul(tex_h as usize)
    });
    let need_uv = paint_valid.is_some();

    let band_h = SCENE3D_BAND_H;
    let num_bands = (bh + band_h - 1) / band_h;
    let by1 = by0 + bh;
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;
    let bx0_usize = bx0 as usize;

    #[cfg(not(target_family = "wasm"))]
    if _preview
        && super::preview::draw(
            asset,
            params,
            &prepared,
            &binned,
            paint_valid,
            (tex_w, tex_h),
            cw,
            out_canvas_argb,
        )
        .is_some()
    {
        return prepared.bbox;
    }

    let rasterize_band_direct = |band_idx: u32, band_canvas: &mut [u32]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels = rasterize_band_visibility(band_idx, &prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            let rows_in_band = band_pixels / bw_usize;
            let band_tri = &scratch.tri_id[..band_pixels];
            let band_w0 = &scratch.w0[..band_pixels];
            let band_w1 = &scratch.w1[..band_pixels];

            // Pass 3：单遍顺序扫描条带内像素，未命中写 0、描边写描边色、命中仅着色 1 次直写画布
            for r in 0..rows_in_band {
                let local_row = r * bw_usize;
                let out_row =
                    &mut band_canvas[r * cw_usize + bx0_usize..r * cw_usize + bx0_usize + bw_usize];
                for lx in 0..bw_usize {
                    let di = local_row + lx;
                    let tid = band_tri[di];
                    if tid == VIS_MISS {
                        out_row[lx] = 0;
                        continue;
                    }
                    if tid == VIS_OUTLINE {
                        out_row[lx] = outline_argb;
                        continue;
                    }
                    let tri = &binned.surf_tris[tid as usize];
                    let pdata = &prepared.draw_prims[tri.p_idx as usize];
                    let tex = pdata.texture_index.and_then(|ti| asset.textures.get(ti));
                    let bcf = Vec3::new(
                        pdata.base_color_factor[0],
                        pdata.base_color_factor[1],
                        pdata.base_color_factor[2],
                    );
                    let w0 = band_w0[di];
                    let w1 = band_w1[di];
                    let w2 = 1.0 - w0 - w1;
                    let (base_rgb, uv, _ndotv, _n_raw, light_rgb, add_rgb, guide_argb) =
                        evaluate_surface_pixel(
                            asset,
                            params,
                            &prepared,
                            pdata,
                            tex,
                            bcf,
                            tri.i0 as usize,
                            tri.i1 as usize,
                            tri.i2 as usize,
                            w0,
                            w1,
                            w2,
                            tri.normal_sign,
                            need_uv,
                        );
                    let paint_rgba = match paint_valid {
                        Some(p) => sample_argb_bilinear_premul(p, tex_w, tex_h, uv.x, uv.y),
                        None => [0.0; 4],
                    };
                    out_row[lx] = shade_surface_components(
                        base_rgb,
                        light_rgb,
                        add_rgb,
                        guide_argb,
                        paint_rgba,
                        guide_above,
                        opacity_alpha_u32,
                    );
                }
            }
        });
    };

    let canvas_bbox_rows =
        &mut out_canvas_argb[(by0 as usize * cw_usize)..(by1 as usize * cw_usize)];
    let canvas_band_len = (band_h as usize) * cw_usize;

    #[cfg(not(target_family = "wasm"))]
    {
        canvas_bbox_rows
            .par_chunks_mut(canvas_band_len)
            .enumerate()
            .for_each(|(idx, bc)| {
                rasterize_band_direct(idx as u32, bc);
            });
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let cs = idx * canvas_band_len;
            let ce = (cs + canvas_band_len).min(canvas_bbox_rows.len());
            rasterize_band_direct(idx as u32, &mut canvas_bbox_rows[cs..ce]);
        }
    }
    let _ = num_bands;

    prepared.bbox
}

/// 相机未动时，用缓存的紧凑 G-Buffer + 最新 `paint_composited` 微秒级重合成到 `out_canvas_argb`。
///
/// 仅清零并更新 `dirty_canvas_rect`（若为 `None` 则更新全画布，且仅对与 `gbuffer.bbox` 相交区域做着色）。
pub fn recomposite_scene3d_from_gbuffer(
    gbuffer: &Scene3dGBuffer,
    paint_composited: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    out_canvas_argb: &mut [u32],
    dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
) {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    if cw == 0 || ch == 0 || out_canvas_argb.len() < (cw as usize) * (ch as usize) {
        return;
    }

    let (dx0, dy0, dx1, dy1) = clamp_rect_bounds(dirty_canvas_rect, cw, ch);
    if dx0 >= dx1 || dy0 >= dy1 {
        return;
    }

    // 清空脏区
    for py in dy0..dy1 {
        let row = (py as usize) * (cw as usize);
        out_canvas_argb[row + dx0 as usize..row + dx1 as usize].fill(0);
    }

    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0 || bh == 0 || gbuffer.pixels.len() < (bw as usize) * (bh as usize) {
        return;
    }
    let ix0 = dx0.max(bx);
    let iy0 = dy0.max(by);
    let ix1 = dx1.min(bx + bw);
    let iy1 = dy1.min(by + bh);
    if ix0 >= ix1 || iy0 >= iy1 {
        return;
    }

    let paint_valid = paint_composited.filter(|p| {
        tex_w > 0 && tex_h > 0 && p.len() >= (tex_w as usize).saturating_mul(tex_h as usize)
    });
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = material_opacity_alpha_u32(params);
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;

    let shade_row = |py: u32, out_row: &mut [u32]| {
        let gb_row = ((py - by) as usize) * bw_usize;
        if let Some(paint) = paint_valid {
            for px in ix0..ix1 {
                let g = &gbuffer.pixels[gb_row + (px - bx) as usize];
                if g.hit == 0 {
                    continue;
                }
                if g.is_outline != 0 {
                    out_row[px as usize] = g.outline_argb;
                    continue;
                }
                let paint_rgba = sample_argb_bilinear_premul(paint, tex_w, tex_h, g.u, g.v);
                out_row[px as usize] =
                    shade_gbuffer_pixel(g, paint_rgba, guide_above, opacity_alpha_u32);
            }
        } else {
            for px in ix0..ix1 {
                let g = &gbuffer.pixels[gb_row + (px - bx) as usize];
                if g.hit == 0 {
                    continue;
                }
                if g.is_outline != 0 {
                    out_row[px as usize] = g.outline_argb;
                    continue;
                }
                out_row[px as usize] =
                    shade_gbuffer_pixel(g, [0.0; 4], guide_above, opacity_alpha_u32);
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    {
        let area = ((ix1 - ix0) as usize).saturating_mul((iy1 - iy0) as usize);
        if area >= 65_536 {
            let rows_slice =
                &mut out_canvas_argb[(iy0 as usize * cw_usize)..(iy1 as usize * cw_usize)];
            rows_slice
                .par_chunks_mut(cw_usize)
                .enumerate()
                .for_each(|(ri, out_row)| {
                    shade_row(iy0 + ri as u32, out_row);
                });
        } else {
            for py in iy0..iy1 {
                let start = (py as usize) * cw_usize;
                shade_row(py, &mut out_canvas_argb[start..start + cw_usize]);
            }
        }
    }
    #[cfg(target_family = "wasm")]
    {
        for py in iy0..iy1 {
            let start = (py as usize) * cw_usize;
            shade_row(py, &mut out_canvas_argb[start..start + cw_usize]);
        }
    }
}
