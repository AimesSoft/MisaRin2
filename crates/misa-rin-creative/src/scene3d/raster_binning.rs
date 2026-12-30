use glam::{Vec2, Vec3};

use super::asset::Scene3dAsset;
use super::frame_prep::{PrimDrawData, PreparedScene3dFrame};

#[derive(Clone, Copy, Default)]
pub(crate) struct RasterVert {
    pub(crate) view_pos: Vec3,
    pub(crate) screen_xy: Vec2,
    pub(crate) inv_w: f32,
    pub(crate) depth: f32,
    pub(crate) local_pos: Vec3,
    pub(crate) world_pos: Vec3,
    pub(crate) world_normal: Vec3,
    pub(crate) uv: Vec2,
    pub(crate) head_norm_pos: Vec3,
    pub(crate) head_mask: f32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OutlineRasterVert {
    pub(crate) screen_xy: Vec2,
    pub(crate) depth: f32,
    pub(crate) mask: f32,
}

pub(crate) const SCENE3D_BAND_H: u32 = 16;

pub(crate) const VIS_MISS: u32 = u32::MAX;
pub(crate) const VIS_OUTLINE: u32 = u32::MAX - 1;

pub(crate) struct BandVisScratch {
    pub(crate) depth: Vec<f32>,
    pub(crate) tri_id: Vec<u32>,
    pub(crate) w0: Vec<f32>,
    pub(crate) w1: Vec<f32>,
}

impl BandVisScratch {
    pub(crate) fn new() -> Self {
        Self {
            depth: Vec::new(),
            tri_id: Vec::new(),
            w0: Vec::new(),
            w1: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn reset(&mut self, len: usize) {
        if self.depth.len() < len {
            self.depth.resize(len, f32::INFINITY);
            self.tri_id.resize(len, VIS_MISS);
            self.w0.resize(len, 0.0);
            self.w1.resize(len, 0.0);
        }
        self.depth[..len].fill(f32::INFINITY);
        self.tri_id[..len].fill(VIS_MISS);
    }
}

thread_local! {
    pub(crate) static SCENE3D_BAND_SCRATCH: std::cell::RefCell<BandVisScratch> =
        std::cell::RefCell::new(BandVisScratch::new());
}

/// 填充单个 Y-band 的 L2 驻留 Visibility Buffer：
/// Pass 1 正面表面深度+可见性（零着色开销），Pass 2 Inverted-Hull 描边 Early-Z。
#[inline]
pub(crate) fn rasterize_band_visibility(
    band_idx: u32,
    prepared: &PreparedScene3dFrame,
    binned: &BinnedSceneTriangles,
    scratch: &mut BandVisScratch,
) -> usize {
    rasterize_band_visibility_bbox(band_idx, prepared.bbox, prepared, binned, scratch)
}

/// 在指定 `bbox`（支持 `1×` 或 `2×` 超采样坐标空间）内填充单个 Y-band Visibility Buffer。
#[inline]
pub(crate) fn rasterize_band_visibility_bbox(
    band_idx: u32,
    bbox: (u32, u32, u32, u32),
    prepared: &PreparedScene3dFrame,
    binned: &BinnedSceneTriangles,
    scratch: &mut BandVisScratch,
) -> usize {
    let (bx0, by0, bw, bh) = bbox;
    let ly_start = band_idx * SCENE3D_BAND_H;
    let ly_end = (ly_start + SCENE3D_BAND_H).min(bh);
    if ly_start >= ly_end {
        return 0;
    }
    let rows_in_band = (ly_end - ly_start) as usize;
    let band_pixels = rows_in_band * (bw as usize);
    scratch.reset(band_pixels);

    let py_start = by0 + ly_start;
    let py_end = by0 + ly_end;
    let band_depth = &mut scratch.depth[..band_pixels];
    let band_tri = &mut scratch.tri_id[..band_pixels];
    let band_w0 = &mut scratch.w0[..band_pixels];
    let band_w1 = &mut scratch.w1[..band_pixels];

    // Pass 1：正面表面深度与可见性写入（零着色开销）
    for &tri_idx in &binned.surf_bins[band_idx as usize] {
        let tri = &binned.surf_tris[tri_idx as usize];
        let vs = &prepared.draw_prims[tri.p_idx as usize].verts;
        let d0 = vs[tri.i0 as usize].depth;
        let d1 = vs[tri.i1 as usize].depth;
        let d2 = vs[tri.i2 as usize].depth;

        let y0_c = tri.min_y.max(py_start as i32);
        let y1_c = tri.max_y.min(py_end as i32 - 1);
        let fx_start = tri.min_x as f32 + 0.5;

        for py in y0_c..=y1_c {
            let fy = py as f32 + 0.5;
            let local_row = (py as u32 - py_start) * bw;
            let mut w0 = ((tri.sx1 - fx_start) * (tri.sy2 - fy)
                - (tri.sx2 - fx_start) * (tri.sy1 - fy))
                * tri.inv_area;
            let mut w1 = ((tri.sx2 - fx_start) * (tri.sy0 - fy)
                - (tri.sx0 - fx_start) * (tri.sy2 - fy))
                * tri.inv_area;
            let mut entered = false;

            for px in tri.min_x..=tri.max_x {
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    entered = true;
                    let z = w0 * d0 + w1 * d1 + w2 * d2;
                    if z >= -1.0 && z <= 1.0 {
                        let di = (local_row + (px as u32 - bx0)) as usize;
                        if z < band_depth[di] {
                            band_depth[di] = z;
                            band_tri[di] = tri_idx;
                            band_w0[di] = w0;
                            band_w1[di] = w1;
                        }
                    }
                } else if entered {
                    break;
                }
                w0 += tri.dw0_dx;
                w1 += tri.dw1_dx;
            }
        }
    }

    // Pass 2：Inverted-Hull 描边（利用正面深度 Early-Z 拒绝 95%+ 内部像素）
    if prepared.outline_px > 0.05 {
        for &tri_idx in &binned.outline_bins[band_idx as usize] {
            let tri = &binned.outline_tris[tri_idx as usize];
            let y0_c = tri.min_y.max(py_start as i32);
            let y1_c = tri.max_y.min(py_end as i32 - 1);
            let fx_start = tri.min_x as f32 + 0.5;

            for py in y0_c..=y1_c {
                let fy = py as f32 + 0.5;
                let local_row = (py as u32 - py_start) * bw;
                let mut w0 = ((tri.sx1 - fx_start) * (tri.sy2 - fy)
                    - (tri.sx2 - fx_start) * (tri.sy1 - fy))
                    * tri.inv_area;
                let mut w1 = ((tri.sx2 - fx_start) * (tri.sy0 - fy)
                    - (tri.sx0 - fx_start) * (tri.sy2 - fy))
                    * tri.inv_area;
                let mut entered = false;

                for px in tri.min_x..=tri.max_x {
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                        entered = true;
                        let z = w0 * tri.d0 + w1 * tri.d1 + w2 * tri.d2;
                        if z >= -1.0 && z <= 1.0 {
                            let di = (local_row + (px as u32 - bx0)) as usize;
                            if z < band_depth[di] {
                                band_depth[di] = z;
                                band_tri[di] = VIS_OUTLINE;
                            }
                        }
                    } else if entered {
                        break;
                    }
                    w0 += tri.dw0_dx;
                    w1 += tri.dw1_dx;
                }
            }
        }
    }

    band_pixels
}


#[derive(Clone, Copy)]
pub(crate) struct BinnedSurfTri {
    pub(crate) p_idx: u32,
    pub(crate) i0: u32,
    pub(crate) i1: u32,
    pub(crate) i2: u32,
    pub(crate) sx0: f32,
    pub(crate) sy0: f32,
    pub(crate) sx1: f32,
    pub(crate) sy1: f32,
    pub(crate) sx2: f32,
    pub(crate) sy2: f32,
    pub(crate) inv_area: f32,
    pub(crate) dw0_dx: f32,
    pub(crate) dw1_dx: f32,
    pub(crate) normal_sign: f32,
    pub(crate) min_x: i32,
    pub(crate) max_x: i32,
    pub(crate) min_y: i32,
    pub(crate) max_y: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct BinnedOutlineTri {
    pub(crate) sx0: f32,
    pub(crate) sy0: f32,
    pub(crate) sx1: f32,
    pub(crate) sy1: f32,
    pub(crate) sx2: f32,
    pub(crate) sy2: f32,
    pub(crate) d0: f32,
    pub(crate) d1: f32,
    pub(crate) d2: f32,
    pub(crate) inv_area: f32,
    pub(crate) dw0_dx: f32,
    pub(crate) dw1_dx: f32,
    pub(crate) min_x: i32,
    pub(crate) max_x: i32,
    pub(crate) min_y: i32,
    pub(crate) max_y: i32,
}

pub(crate) struct BinnedSceneTriangles {
    pub(crate) surf_tris: Vec<BinnedSurfTri>,
    pub(crate) surf_bins: Vec<Vec<u32>>,
    pub(crate) outline_tris: Vec<BinnedOutlineTri>,
    pub(crate) outline_bins: Vec<Vec<u32>>,
}


/// 单遍预处理全部可见三角形并按 16px Y-band 分桶（支持单资产或多节点场景图索引查找）。
pub(crate) fn build_binned_triangles_with<'a, F>(
    prepared: &PreparedScene3dFrame,
    indices_for: F,
) -> BinnedSceneTriangles
where
    F: Fn(&PrimDrawData) -> &'a [u32],
{
    build_binned_triangles_scaled(prepared, 1, prepared.bbox, indices_for)
}

/// 在指定整数倍超采样尺度（`ss_scale = 1` 或 `2`）与对应 `ss_bbox` 下预处理三角形并按 Y-band 分桶。
/// 复用已变换的 1× 顶点（仅缩放 `screen_xy * ss_scale`），避免重复 Morph、矩阵变换与阴影贴图构建。
pub(crate) fn build_binned_triangles_scaled<'a, F>(
    prepared: &PreparedScene3dFrame,
    ss_scale: u32,
    ss_bbox: (u32, u32, u32, u32),
    indices_for: F,
) -> BinnedSceneTriangles
where
    F: Fn(&PrimDrawData) -> &'a [u32],
{
    let (bx0, by0, bw, bh) = ss_bbox;
    let bx1 = bx0 + bw;
    let by1 = by0 + bh;
    let num_bands = ((bh + SCENE3D_BAND_H - 1) / SCENE3D_BAND_H) as usize;
    let outline_enabled = prepared.outline_px > 0.05 && ss_scale == 1;
    let scale_f = ss_scale as f32;

    let total_tris: usize = prepared
        .draw_prims
        .iter()
        .map(|p| indices_for(p).len() / 3)
        .sum();
    let mut surf_tris = Vec::with_capacity(total_tris / 2 + 16);
    let mut surf_bins = vec![Vec::<u32>::new(); num_bands];
    let mut outline_tris = if outline_enabled {
        Vec::with_capacity(total_tris / 2 + 16)
    } else {
        Vec::new()
    };
    let mut outline_bins = if outline_enabled {
        vec![Vec::<u32>::new(); num_bands]
    } else {
        Vec::new()
    };

    for (p_idx, pdata) in prepared.draw_prims.iter().enumerate() {
        let indices = indices_for(pdata);
        let vs = &pdata.verts;
        let ovs = &pdata.outline_verts;
        let double_sided = pdata.double_sided;

        for tri in indices.chunks_exact(3) {
            let i0 = tri[0];
            let i1 = tri[1];
            let i2 = tri[2];

            // 1. 表面三角形预处理 + Y-band 分桶
            let v0 = &vs[i0 as usize];
            let v1 = &vs[i1 as usize];
            let v2 = &vs[i2 as usize];
            if v0.view_pos.z < -0.02 && v1.view_pos.z < -0.02 && v2.view_pos.z < -0.02 {
                let sx0 = v0.screen_xy.x * scale_f;
                let sy0 = v0.screen_xy.y * scale_f;
                let sx1 = v1.screen_xy.x * scale_f;
                let sy1 = v1.screen_xy.y * scale_f;
                let sx2 = v2.screen_xy.x * scale_f;
                let sy2 = v2.screen_xy.y * scale_f;

                let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                let is_backface = area > 0.0;
                if area.abs() > 1e-4 && (!is_backface || double_sided) {
                    let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(bx0 as i32);
                    let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(bx1 as i32 - 1);
                    if min_x <= max_x {
                        let min_y = (sy0.min(sy1).min(sy2).floor() as i32).max(by0 as i32);
                        let max_y = (sy0.max(sy1).max(sy2).ceil() as i32).min(by1 as i32 - 1);
                        if min_y <= max_y {
                            let inv_area = 1.0 / area;
                            let dw0_dx = (sy1 - sy2) * inv_area;
                            let dw1_dx = (sy2 - sy0) * inv_area;
                            let tri_idx = surf_tris.len() as u32;
                            surf_tris.push(BinnedSurfTri {
                                p_idx: p_idx as u32,
                                i0,
                                i1,
                                i2,
                                sx0,
                                sy0,
                                sx1,
                                sy1,
                                sx2,
                                sy2,
                                inv_area,
                                dw0_dx,
                                dw1_dx,
                                normal_sign: if is_backface { -1.0 } else { 1.0 },
                                min_x,
                                max_x,
                                min_y,
                                max_y,
                            });
                            let b0 = ((min_y as u32) - by0) / SCENE3D_BAND_H;
                            let b1 = ((max_y as u32) - by0) / SCENE3D_BAND_H;
                            for bin in &mut surf_bins[b0 as usize..=b1 as usize] {
                                bin.push(tri_idx);
                            }
                        }
                    }
                }
            }

            // 2. Inverted-Hull 描边三角形预处理 + Y-band 分桶
            if outline_enabled {
                let ov0 = ovs[i0 as usize];
                let ov1 = ovs[i1 as usize];
                let ov2 = ovs[i2 as usize];
                if ov0.mask + ov1.mask + ov2.mask >= 0.05 {
                    let sx0 = ov0.screen_xy.x;
                    let sy0 = ov0.screen_xy.y;
                    let sx1 = ov1.screen_xy.x;
                    let sy1 = ov1.screen_xy.y;
                    let sx2 = ov2.screen_xy.x;
                    let sy2 = ov2.screen_xy.y;

                    // 屏幕 Y 向下：CCW 正面 area < 0，背面（Inverted Hull）area > 0
                    let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
                    if area > 1e-4 {
                        let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(bx0 as i32);
                        let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(bx1 as i32 - 1);
                        if min_x <= max_x {
                            let min_y = (sy0.min(sy1).min(sy2).floor() as i32).max(by0 as i32);
                            let max_y = (sy0.max(sy1).max(sy2).ceil() as i32).min(by1 as i32 - 1);
                            if min_y <= max_y {
                                let inv_area = 1.0 / area;
                                let dw0_dx = (sy1 - sy2) * inv_area;
                                let dw1_dx = (sy2 - sy0) * inv_area;
                                let tri_idx = outline_tris.len() as u32;
                                outline_tris.push(BinnedOutlineTri {
                                    sx0,
                                    sy0,
                                    sx1,
                                    sy1,
                                    sx2,
                                    sy2,
                                    d0: ov0.depth,
                                    d1: ov1.depth,
                                    d2: ov2.depth,
                                    inv_area,
                                    dw0_dx,
                                    dw1_dx,
                                    min_x,
                                    max_x,
                                    min_y,
                                    max_y,
                                });
                                let b0 = ((min_y as u32) - by0) / SCENE3D_BAND_H;
                                let b1 = ((max_y as u32) - by0) / SCENE3D_BAND_H;
                                for bin in &mut outline_bins[b0 as usize..=b1 as usize] {
                                    bin.push(tri_idx);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    BinnedSceneTriangles {
        surf_tris,
        surf_bins,
        outline_tris,
        outline_bins,
    }
}

pub(super) fn build_binned_triangles(
    asset: &Scene3dAsset,
    prepared: &PreparedScene3dFrame,
) -> BinnedSceneTriangles {
    build_binned_triangles_with(prepared, |pdata| {
        &asset.primitives[pdata.prim_index].indices
    })
}

