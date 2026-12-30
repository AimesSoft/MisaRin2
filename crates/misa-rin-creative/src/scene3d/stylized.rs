use glam::{Mat3, Vec3};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::stylized_shading::{
    LineBand, LineFilter, StylizedLineSample, downsample_rgba_2x2_premul, eval_notan_srgb,
};

use super::asset::Scene3dAsset;
use super::color_blend::{
    porter_duff_over_argb, rgba8_to_argb_u32, sample_argb_bilinear_premul,
};
use super::frame_prep::PreparedScene3dFrame;
use super::raster_binning::{
    SCENE3D_BAND_H, SCENE3D_BAND_SCRATCH, VIS_MISS, VIS_OUTLINE, build_binned_triangles_scaled,
    rasterize_band_visibility_bbox,
};
use super::shading::{
    apply_normal_strength_cold, compute_pixel_guide_argb, shade_surface_components,
};
use super::{Scene3dGuideMode, Scene3dRenderParams};

/// 商业级二分（Notan）`2×` 超采样光栅化 + 预乘 Alpha `2×2` 降采样，支持单节点与多节点场景图。
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stylized_notan_2x_into_canvas<'a, FA, FP>(
    prepared: &PreparedScene3dFrame,
    params: &Scene3dRenderParams,
    cw: u32,
    asset_for: FA,
    paint_for: FP,
    out_canvas_argb: &mut [u32],
) where
    FA: Fn(u16) -> &'a Scene3dAsset + Sync,
    FP: Fn(u16) -> Option<(&'a [u32], u32, u32)> + Sync,
{
    let (bx, by, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        return;
    }
    let ss_bbox = (bx * 2, by * 2, bw * 2, bh * 2);
    let sbw = bw * 2;
    let sbh = bh * 2;
    let binned = build_binned_triangles_scaled(prepared, 2, ss_bbox, |pdata| {
        &asset_for(pdata.node_index).primitives[pdata.prim_index].indices
    });

    let want_guide = params.guide_mode != Scene3dGuideMode::Off && prepared.guide_opacity > 1e-4;
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = prepared.material_alpha_u32;
    let dual = &prepared.dual_lights;
    let threshold = params.notan_threshold;

    let mut ss_rgba = vec![0u8; (sbw as usize) * (sbh as usize) * 4];
    let band_h = SCENE3D_BAND_H;
    let band_rgba_len = (band_h as usize) * (sbw as usize) * 4;
    let num_bands = (sbh + band_h - 1) / band_h;

    let shade_band = |band_idx: u32, band_rgba: &mut [u8]| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels =
                rasterize_band_visibility_bbox(band_idx, ss_bbox, prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            for di in 0..band_pixels {
                let tid = scratch.tri_id[di];
                if tid == VIS_MISS || tid == VIS_OUTLINE {
                    continue;
                }
                let tri = &binned.surf_tris[tid as usize];
                let pdata = &prepared.draw_prims[tri.p_idx as usize];
                let asset = asset_for(pdata.node_index);
                let vs = &pdata.verts;
                let v0 = &vs[tri.i0 as usize];
                let v1 = &vs[tri.i1 as usize];
                let v2 = &vs[tri.i2 as usize];

                let w0 = scratch.w0[di];
                let w1 = scratch.w1[di];
                let w2 = 1.0 - w0 - w1;
                let pw0 = w0 * v0.inv_w;
                let pw1 = w1 * v1.inv_w;
                let pw2 = w2 * v2.inv_w;
                let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                let b0 = pw0 * inv_pw;
                let b1 = pw1 * inv_pw;
                let b2 = pw2 * inv_pw;

                let wpos = v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2;
                let n_geom = ((v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                    * tri.normal_sign)
                    .normalize_or_zero();
                let n_raw = if prepared.has_normal_strength {
                    let view_v = (prepared.cam.cam_pos - wpos).normalize_or_zero();
                    apply_normal_strength_cold(
                        asset.head_info.has_head,
                        prepared.head_center_world,
                        wpos,
                        view_v,
                        n_geom,
                        params.material.normal_strength,
                    )
                } else {
                    n_geom
                };

                let ndl = if dual.key_enabled {
                    n_raw.dot(dual.key_dir)
                } else {
                    -1.0
                };
                let vis = if let Some(ref sm) = prepared.shadow_map {
                    sm.sample_visibility_pcf_bilinear(wpos, n_geom, dual.key_dir, 1.25)
                } else {
                    1.0
                };
                let srgb = eval_notan_srgb(ndl, vis, threshold);
                let base_rgb = [
                    (srgb[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                    (srgb[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                    (srgb[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                ];
                let guide_argb = if want_guide {
                    compute_pixel_guide_argb(
                        asset, params, prepared, pdata, v0, v1, v2, b0, b1, b2, n_raw,
                    )
                } else {
                    0
                };
                let paint_rgba = if let Some((p, tw, th)) = paint_for(pdata.node_index) {
                    let uv = v0.uv * b0 + v1.uv * b1 + v2.uv * b2;
                    sample_argb_bilinear_premul(p, tw, th, uv.x, uv.y)
                } else {
                    [0.0; 4]
                };
                let argb = shade_surface_components(
                    base_rgb,
                    [1.0, 1.0, 1.0],
                    [0.0, 0.0, 0.0],
                    guide_argb,
                    paint_rgba,
                    guide_above,
                    opacity_alpha_u32,
                );
                let dst = di * 4;
                band_rgba[dst] = ((argb >> 16) & 0xFF) as u8;
                band_rgba[dst + 1] = ((argb >> 8) & 0xFF) as u8;
                band_rgba[dst + 2] = (argb & 0xFF) as u8;
                band_rgba[dst + 3] = ((argb >> 24) & 0xFF) as u8;
            }
        });
    };

    #[cfg(not(target_family = "wasm"))]
    {
        ss_rgba
            .par_chunks_mut(band_rgba_len)
            .enumerate()
            .for_each(|(idx, br)| shade_band(idx as u32, br));
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let s = idx * band_rgba_len;
            let e = (s + band_rgba_len).min(ss_rgba.len());
            shade_band(idx as u32, &mut ss_rgba[s..e]);
        }
    }
    let _ = num_bands;

    let resolved = downsample_rgba_2x2_premul(&ss_rgba, bw, bh);
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;
    for ly in 0..bh as usize {
        let py = by as usize + ly;
        let out_row = &mut out_canvas_argb
            [py * cw_usize + bx as usize..py * cw_usize + bx as usize + bw_usize];
        let src_row = ly * bw_usize;
        for lx in 0..bw_usize {
            let si = (src_row + lx) * 4;
            out_row[lx] = rgba8_to_argb_u32(
                resolved[si],
                resolved[si + 1],
                resolved[si + 2],
                resolved[si + 3],
            );
        }
    }
}

/// 商业级屏幕空间线稿（LineArt）`1×` / `2×` 光栅化与墨线解算，支持单节点与多节点场景图。
/// 透明底输出（`transparent_bg = true`），并支持可选 2/3 阶明暗与参考线叠加。
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stylized_lineart_into_canvas<'a, FA>(
    prepared: &PreparedScene3dFrame,
    params: &Scene3dRenderParams,
    cw: u32,
    ch: u32,
    ss_scale: u32,
    asset_for: FA,
    out_canvas_argb: &mut [u32],
) where
    FA: Fn(u16) -> &'a Scene3dAsset + Sync,
{
    let (bx, by, bw, bh) = prepared.bbox;
    if bw == 0 || bh == 0 {
        return;
    }
    let ss_scale = ss_scale.clamp(1, 2);
    let ss_w = cw * ss_scale;
    let ss_h = ch * ss_scale;
    let ss_bbox = (bx * ss_scale, by * ss_scale, bw * ss_scale, bh * ss_scale);
    let (sbx, sby, sbw, sbh) = ss_bbox;
    let binned = build_binned_triangles_scaled(prepared, ss_scale, ss_bbox, |pdata| {
        &asset_for(pdata.node_index).primitives[pdata.prim_index].indices
    });

    let want_guide = params.guide_mode != Scene3dGuideMode::Off && prepared.guide_opacity > 1e-4;
    let use_shade = params.line_shade;
    // 轮廓解析保持整幅画布的投影坐标，只为可见区域及滤镜边缘分配采样点。
    let focal_y = 1.0 / (prepared.cam.fov_rad * 0.5).tan().max(1e-4);
    let filter = LineFilter::new(
        ss_w,
        ss_h,
        ss_scale as f32,
        focal_y,
        params.stylized_params(),
        true,
    );
    let margin = filter.border as u32;
    let x0 = sbx.saturating_sub(margin);
    let y0 = sby.saturating_sub(margin);
    let stride = ((sbx + sbw + margin).min(ss_w) - x0) as usize;
    let rows = ((sby + sbh + margin).min(ss_h) - y0) as usize;
    let local_x = (sbx - x0) as usize;
    let local_y = (sby - y0) as usize;
    let view_rot = Mat3::from_mat4(prepared.cam.view);
    let dual = &prepared.dual_lights;

    let mut samples = vec![StylizedLineSample::default(); stride * rows];
    let mut ss_guide_rgba = if want_guide {
        vec![0u8; (sbw as usize) * (sbh as usize) * 4]
    } else {
        Vec::new()
    };

    let band_h = SCENE3D_BAND_H;
    let num_bands = (sbh + band_h - 1) / band_h;
    let sbw_usize = sbw as usize;
    let sample_band_len = (band_h as usize) * stride;
    let guide_band_len = (band_h as usize) * sbw_usize * 4;

    let fill_band = |band_idx: u32,
                     band_samples: &mut [StylizedLineSample],
                     mut band_guide: Option<&mut [u8]>| {
        SCENE3D_BAND_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let band_pixels =
                rasterize_band_visibility_bbox(band_idx, ss_bbox, prepared, &binned, &mut scratch);
            if band_pixels == 0 {
                return;
            }
            let rows_in_band = band_pixels / sbw_usize;
            for r in 0..rows_in_band {
                let local_row = r * sbw_usize;
                let dst_row =
                    &mut band_samples[r * stride + local_x..r * stride + local_x + sbw_usize];
                for lx in 0..sbw_usize {
                    let di = local_row + lx;
                    let tid = scratch.tri_id[di];
                    if tid == VIS_MISS || tid == VIS_OUTLINE {
                        continue;
                    }
                    let tri = &binned.surf_tris[tid as usize];
                    let pdata = &prepared.draw_prims[tri.p_idx as usize];
                    let asset = asset_for(pdata.node_index);
                    let vs = &pdata.verts;
                    let v0 = &vs[tri.i0 as usize];
                    let v1 = &vs[tri.i1 as usize];
                    let v2 = &vs[tri.i2 as usize];

                    let w0 = scratch.w0[di];
                    let w1 = scratch.w1[di];
                    let w2 = 1.0 - w0 - w1;
                    let pw0 = w0 * v0.inv_w;
                    let pw1 = w1 * v1.inv_w;
                    let pw2 = w2 * v2.inv_w;
                    let inv_pw = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                    let b0 = pw0 * inv_pw;
                    let b1 = pw1 * inv_pw;
                    let b2 = pw2 * inv_pw;

                    let view_pos = v0.view_pos * b0 + v1.view_pos * b1 + v2.view_pos * b2;
                    let view_z = (-view_pos.z).max(1e-4);
                    let n_geom =
                        ((v0.world_normal * b0 + v1.world_normal * b1 + v2.world_normal * b2)
                            * tri.normal_sign)
                            .normalize_or_zero();
                    let wpos = if use_shade || prepared.has_normal_strength {
                        v0.world_pos * b0 + v1.world_pos * b1 + v2.world_pos * b2
                    } else {
                        Vec3::ZERO
                    };
                    let mut n_raw = if prepared.has_normal_strength {
                        let view_v = (prepared.cam.cam_pos - wpos).normalize_or_zero();
                        apply_normal_strength_cold(
                            asset.head_info.has_head,
                            prepared.head_center_world,
                            wpos,
                            view_v,
                            n_geom,
                            params.material.normal_strength,
                        )
                    } else {
                        n_geom
                    };
                    let mut n_view = (view_rot * n_raw).normalize_or_zero();
                    if n_view.length_squared() < 1e-6 {
                        n_view = Vec3::Z;
                    } else if pdata.double_sided && n_view.dot(-view_pos) < 0.0 {
                        n_view = -n_view;
                        n_raw = -n_raw;
                    }

                    let part_id = ((pdata.node_index as usize) * 16 + pdata.prim_index) as f32;
                    let shade_srgb = if use_shade {
                        let ndl = if dual.key_enabled {
                            n_raw.dot(dual.key_dir)
                        } else {
                            0.0
                        };
                        let vis = if let Some(ref sm) = prepared.shadow_map {
                            sm.sample_visibility_pcf_bilinear(wpos, n_geom, dual.key_dir, 1.25)
                        } else {
                            1.0
                        };
                        filter.surface_shade(ndl, vis)
                    } else {
                        [1.0, 1.0, 1.0]
                    };

                    dst_row[lx] = StylizedLineSample {
                        covered: true,
                        view_z,
                        normal_view: n_view.to_array(),
                        part_id,
                        shade_srgb,
                    };

                    if let Some(ref mut g_slice) = band_guide {
                        let g_argb = compute_pixel_guide_argb(
                            asset, params, prepared, pdata, v0, v1, v2, b0, b1, b2, n_raw,
                        );
                        if (g_argb >> 24) != 0 {
                            let gi = di * 4;
                            g_slice[gi] = ((g_argb >> 16) & 0xFF) as u8;
                            g_slice[gi + 1] = ((g_argb >> 8) & 0xFF) as u8;
                            g_slice[gi + 2] = (g_argb & 0xFF) as u8;
                            g_slice[gi + 3] = ((g_argb >> 24) & 0xFF) as u8;
                        }
                    }
                }
            }
        });
    };

    let sample_rows = &mut samples[local_y * stride..(local_y + sbh as usize) * stride];
    #[cfg(not(target_family = "wasm"))]
    {
        if want_guide {
            sample_rows
                .par_chunks_mut(sample_band_len)
                .zip(ss_guide_rgba.par_chunks_mut(guide_band_len))
                .enumerate()
                .for_each(|(idx, (bs, bg))| fill_band(idx as u32, bs, Some(bg)));
        } else {
            sample_rows
                .par_chunks_mut(sample_band_len)
                .enumerate()
                .for_each(|(idx, bs)| fill_band(idx as u32, bs, None));
        }
    }
    #[cfg(target_family = "wasm")]
    {
        for idx in 0..num_bands as usize {
            let ss0 = idx * sample_band_len;
            let se0 = (ss0 + sample_band_len).min(sample_rows.len());
            if want_guide {
                let gs0 = idx * guide_band_len;
                let ge0 = (gs0 + guide_band_len).min(ss_guide_rgba.len());
                fill_band(
                    idx as u32,
                    &mut sample_rows[ss0..se0],
                    Some(&mut ss_guide_rgba[gs0..ge0]),
                );
            } else {
                fill_band(idx as u32, &mut sample_rows[ss0..se0], None);
            }
        }
    }
    let _ = num_bands;

    let image = LineBand {
        samples: &samples,
        x: x0 as usize,
        y: y0 as usize,
        width: stride,
        height: rows,
    };
    let resolved_rgba = filter.resolve(
        &image,
        (local_x, local_y, bw as usize, bh as usize),
        ss_scale as usize,
    );

    let guide_out_rgba = if want_guide {
        if ss_scale == 2 {
            Some(downsample_rgba_2x2_premul(&ss_guide_rgba, bw, bh))
        } else {
            Some(ss_guide_rgba)
        }
    } else {
        None
    };

    let opacity = params.material.opacity.clamp(0.0, 1.0);
    let scale_alpha = opacity < 0.999;
    let cw_usize = cw as usize;
    let bw_usize = bw as usize;

    for ly in 0..bh as usize {
        let py = by as usize + ly;
        let out_row = &mut out_canvas_argb
            [py * cw_usize + bx as usize..py * cw_usize + bx as usize + bw_usize];
        for lx in 0..bw_usize {
            let si = (ly * bw_usize + lx) * 4;
            let mut a = resolved_rgba[si + 3];
            if scale_alpha && a > 0 {
                a = ((a as f32) * opacity + 0.5).clamp(0.0, 255.0) as u8;
            }
            let mut argb = rgba8_to_argb_u32(
                resolved_rgba[si],
                resolved_rgba[si + 1],
                resolved_rgba[si + 2],
                a,
            );
            if let Some(ref g_buf) = guide_out_rgba {
                let gi = (ly * bw_usize + lx) * 4;
                let ga = g_buf[gi + 3];
                if ga > 0 {
                    let g_argb = rgba8_to_argb_u32(g_buf[gi], g_buf[gi + 1], g_buf[gi + 2], ga);
                    argb = porter_duff_over_argb(argb, g_argb, 1.0);
                }
            }
            out_row[lx] = argb;
        }
    }
}

