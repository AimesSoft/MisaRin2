use std::sync::Arc;

use glam::{Mat3, Vec3};

use crate::anime_pose::smoothstep;

use super::color_blend::{
    clamp_rect_bounds, lerp_argb_premul, over_rgba_f32, pack_argb_f32, porter_duff_over_argb,
    sample_argb_bilinear_premul, sample_screen_argb_bilinear_premul, screen_neighborhood_changed,
    unpack_argb_f32,
};
use super::frame_prep::material_opacity_alpha_u32;
use super::shading::shade_gbuffer_pixel;
use super::{
    Scene3dGBuffer, Scene3dProxyMode, Scene3dRenderParams, TransformedPrimitiveCache,
};

// ============================================================================
// 多子层纹理栈与快速重合成
// ============================================================================

/// 3D 模型表面自绘子层（UV 空间 Straight-Alpha ARGB8888 纹理）
#[derive(Debug, Clone)]
pub struct Scene3dPaintSublayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    /// 编辑锁定标志（开启时禁止常规/橡皮擦笔刷修改）
    pub locked: bool,
    /// 角色模板底绘锁定标志（作为模板加载的基准底绘子层标记为 `true`）
    pub base_locked: bool,
    pub width: u32,
    pub height: u32,
    /// ARGB8888 (`0xAARRGGBB`)，默认全透明 `0`
    pub pixels: Arc<Vec<u32>>,
}

impl Scene3dPaintSublayer {
    pub fn new_empty(
        id: impl Into<String>,
        name: impl Into<String>,
        width: u32,
        height: u32,
    ) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            id: id.into(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            base_locked: false,
            width,
            height,
            pixels: Arc::new(vec![0u32; len]),
        }
    }

    /// 构造带锁定的角色模板底绘子层（`locked = true` 且 `base_locked = true`）
    pub fn new_locked_base(
        id: impl Into<String>,
        name: impl Into<String>,
        width: u32,
        height: u32,
        pixels: Arc<Vec<u32>>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: true,
            base_locked: true,
            width,
            height,
            pixels,
        }
    }
}

/// 标准 Straight-Alpha Porter-Duff Over 合成多张自绘子层，支持局部脏区更新。
///
/// `dirty_rect` 格式为 `(x, y, width, height)`；为 `None` 时执行全图合成。
pub fn composite_paint_sublayers(
    layers: &[Scene3dPaintSublayer],
    w: u32,
    h: u32,
    dirty_rect: Option<(u32, u32, u32, u32)>,
    out: &mut Vec<u32>,
) {
    let total = (w as usize).saturating_mul(h as usize);
    if total == 0 {
        out.clear();
        return;
    }

    let full_reset = out.len() != total;
    if full_reset {
        out.clear();
        out.resize(total, 0);
    }

    let (rx, ry, rw, rh) = if full_reset {
        (0, 0, w, h)
    } else if let Some((x, y, rw, rh)) = dirty_rect {
        let x0 = x.min(w);
        let y0 = y.min(h);
        let x1 = x0.saturating_add(rw).min(w);
        let y1 = y0.saturating_add(rh).min(h);
        (x0, y0, x1 - x0, y1 - y0)
    } else {
        (0, 0, w, h)
    };

    if rw == 0 || rh == 0 {
        return;
    }

    // 先清零目标脏区
    if !full_reset {
        for py in ry..(ry + rh) {
            let row = (py as usize) * (w as usize);
            out[row + rx as usize..row + (rx + rw) as usize].fill(0);
        }
    }

    // 按从底到顶顺序做 Porter-Duff Over
    for layer in layers {
        if !layer.visible || layer.opacity <= 1e-4 || layer.width == 0 || layer.height == 0 {
            continue;
        }
        let expected_len = (layer.width as usize).saturating_mul(layer.height as usize);
        if layer.pixels.len() < expected_len {
            continue;
        }
        let op = layer.opacity.clamp(0.0, 1.0);
        let same_size = layer.width == w && layer.height == h;
        let src = layer.pixels.as_slice();

        if same_size {
            for py in ry..(ry + rh) {
                let row = (py as usize) * (w as usize);
                for px in rx..(rx + rw) {
                    let idx = row + px as usize;
                    let s = src[idx];
                    if (s >> 24) == 0 {
                        continue;
                    }
                    let d = out[idx];
                    out[idx] = porter_duff_over_argb(d, s, op);
                }
            }
        } else {
            let sx_scale = layer.width as f32 / w as f32;
            let sy_scale = layer.height as f32 / h as f32;
            for py in ry..(ry + rh) {
                let sy = ((py as f32 + 0.5) * sy_scale).floor() as u32;
                let sy = sy.min(layer.height - 1);
                let srow = (sy as usize) * (layer.width as usize);
                let drow = (py as usize) * (w as usize);
                for px in rx..(rx + rw) {
                    let sx = ((px as f32 + 0.5) * sx_scale).floor() as u32;
                    let sx = sx.min(layer.width - 1);
                    let s = src[srow + sx as usize];
                    if (s >> 24) == 0 {
                        continue;
                    }
                    let idx = drow + px as usize;
                    out[idx] = porter_duff_over_argb(out[idx], s, op);
                }
            }
        }
    }
}


/// 落笔前将当前激活自绘子层的无光照颜色精确投影到画布，作为橡皮擦/涂抹/液化/混色笔刷的代理底图。
pub fn project_paint_sublayer_unlit_to_canvas(
    gbuffer: &Scene3dGBuffer,
    sublayer_pixels: &[u32],
    tex_w: u32,
    tex_h: u32,
    out_canvas_argb: &mut [u32],
) {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total {
        return;
    }
    out_canvas_argb[..total].fill(0);

    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0
        || bh == 0
        || tex_w == 0
        || tex_h == 0
        || sublayer_pixels.len() < (tex_w as usize).saturating_mul(tex_h as usize)
        || gbuffer.pixels.len() < (bw as usize) * (bh as usize)
    {
        return;
    }

    for ly in 0..bh {
        let out_row = ((by + ly) as usize) * (cw as usize);
        let gb_row = (ly as usize) * (bw as usize);
        for lx in 0..bw {
            let g = &gbuffer.pixels[gb_row + lx as usize];
            if g.hit == 0 || g.is_outline != 0 {
                continue;
            }
            let [r, g_c, b, a] =
                sample_argb_bilinear_premul(sublayer_pixels, tex_w, tex_h, g.u, g.v);
            if a > 1e-4 {
                out_canvas_argb[out_row + (bx + lx) as usize] = pack_argb_f32(r, g_c, b, a);
            }
        }
    }
}

/// 落笔期间实时预览合成：将 2D `proxy_argb` 与 G-Buffer 光照、底模、参考线、其他上下自绘子层和描边即时合成。
///
/// - `proxy_mode == Overlay`：调用方把当前激活子层原有内容合并进 `other_below_paint`，`proxy_argb` 为透明底新笔触；
/// - `proxy_mode == Replace`：`proxy_argb` 为修改后的激活子层无光照投影，`other_below_paint` 为其下方的其它子层。
#[allow(clippy::too_many_arguments)]
pub fn composite_stroke_proxy_with_gbuffer(
    gbuffer: &Scene3dGBuffer,
    proxy_argb: &[u32],
    _proxy_mode: Scene3dProxyMode,
    other_below_paint: Option<&[u32]>,
    other_above_paint: Option<&[u32]>,
    tex_w: u32,
    tex_h: u32,
    params: &Scene3dRenderParams,
    out_canvas_argb: &mut [u32],
    dirty_rect: Option<(u32, u32, u32, u32)>,
) {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let total = (cw as usize).saturating_mul(ch as usize);
    if total == 0 || out_canvas_argb.len() < total || proxy_argb.len() < total {
        return;
    }

    let (dx0, dy0, dx1, dy1) = clamp_rect_bounds(dirty_rect, cw, ch);
    if dx0 >= dx1 || dy0 >= dy1 {
        return;
    }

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

    let tex_len = (tex_w as usize).saturating_mul(tex_h as usize);
    let below_valid = other_below_paint.filter(|p| tex_w > 0 && tex_h > 0 && p.len() >= tex_len);
    let above_valid = other_above_paint.filter(|p| tex_w > 0 && tex_h > 0 && p.len() >= tex_len);
    let guide_above = params.guide_above_paint;
    let opacity_alpha_u32 = material_opacity_alpha_u32(params);

    for py in iy0..iy1 {
        let row = (py as usize) * (cw as usize);
        let gb_row = ((py - by) as usize) * (bw as usize);
        for px in ix0..ix1 {
            let g = &gbuffer.pixels[gb_row + (px - bx) as usize];
            if g.hit == 0 {
                continue;
            }
            if g.is_outline != 0 {
                out_canvas_argb[row + px as usize] = g.outline_argb;
                continue;
            }
            let mut paint_rgba = below_valid
                .map(|p| sample_argb_bilinear_premul(p, tex_w, tex_h, g.u, g.v))
                .unwrap_or([0.0; 4]);

            let proxy_px = proxy_argb[row + px as usize];
            if (proxy_px >> 24) != 0 {
                let pr = unpack_argb_f32(proxy_px);
                paint_rgba = over_rgba_f32(paint_rgba, pr);
            }

            if let Some(above) = above_valid {
                let ab = sample_argb_bilinear_premul(above, tex_w, tex_h, g.u, g.v);
                if ab[3] > 1e-4 {
                    paint_rgba = over_rgba_f32(paint_rgba, ab);
                }
            }

            out_canvas_argb[row + px as usize] =
                shade_gbuffer_pixel(g, paint_rgba, guide_above, opacity_alpha_u32);
        }
    }
}


// ============================================================================
// 工业级全笔刷 2D -> 3D UV 投影回投
// ============================================================================

/// 将屏幕 2D 代理画布内容精确投影回投到 3D 模型的目标 UV 自绘子层。
///
/// 特性：
/// - `Overlay` 模式：透明底新笔触按 Straight-Alpha Porter-Duff Over 叠加到目标子层；
/// - `Replace` 模式：对比 `proxy_base_argb`，仅回写真正发生变化的像素，未触碰区域零重采样；
/// - 屏幕脏区三角形裁剪 + G-Buffer 深度遮挡防穿模 + 掠射角 `N·V` 柔和衰减 + 预乘双线性采样；
/// - `symmetry_x`：在 3D 模型归一化局部空间执行 `X -> -X` 精确左右对称回投（任意斜视角有效）；
/// - 2px UV 岛外接缝外扩（Dilation），不污染 UV 岛内部或刚被橡皮擦除的区域；
/// - 返回被修改的 UV 脏矩形 `Option<(x, y, w, h)>`，供上层 64×64 Tile Undo 使用。
#[allow(clippy::too_many_arguments)]
pub fn bake_screen_proxy_to_paint_sublayer(
    gbuffer: &Scene3dGBuffer,
    proxy_argb: &[u32],
    proxy_base_argb: Option<&[u32]>,
    proxy_mode: Scene3dProxyMode,
    dirty_canvas_rect: Option<(u32, u32, u32, u32)>,
    symmetry_x: bool,
    target_pixels: &mut [u32],
    tex_w: u32,
    tex_h: u32,
) -> Option<(u32, u32, u32, u32)> {
    let cw = gbuffer.canvas_w;
    let ch = gbuffer.canvas_h;
    let canvas_len = (cw as usize).saturating_mul(ch as usize);
    let tex_len = (tex_w as usize).saturating_mul(tex_h as usize);
    if canvas_len == 0
        || tex_len == 0
        || proxy_argb.len() < canvas_len
        || target_pixels.len() < tex_len
    {
        return None;
    }
    let (bx, by, bw, bh) = gbuffer.bbox;
    if bw == 0 || bh == 0 {
        return None;
    }

    let (dx0, dy0, dx1, dy1) = clamp_rect_bounds(dirty_canvas_rect, cw, ch);
    // 与模型可见 bbox 求交并外扩 1px 保护双线性采样边界
    let sx_min = dx0.max(bx).saturating_sub(1);
    let sy_min = dy0.max(by).saturating_sub(1);
    let sx_max = dx1.min(bx + bw).saturating_add(1).min(cw);
    let sy_max = dy1.min(by + bh).saturating_add(1).min(ch);
    if sx_min >= sx_max || sy_min >= sy_max {
        return None;
    }
    let dirty_f = (sx_min as f32, sy_min as f32, sx_max as f32, sy_max as f32);

    let proxy_base_valid = proxy_base_argb.filter(|b| b.len() >= canvas_len);
    let surface = &gbuffer.surface;
    let model_mat = surface.model_mat;
    let model_rot = Mat3::from_mat4(model_mat);
    let view_proj = surface.view_proj;
    let cam_pos = surface.cam_pos;
    let wf = cw as f32;
    let hf = ch as f32;
    let tw_m1 = (tex_w - 1).max(1) as f32;
    let th_m1 = (tex_h - 1).max(1) as f32;

    // 防止三角形共享边重复叠加，并追踪 UV 岛覆盖以便 2px 接缝外扩绝不污染岛内/橡皮擦区域
    let mut written_mask = vec![0u8; tex_len];
    let mut min_tx = tex_w;
    let mut min_ty = tex_h;
    let mut max_tx = 0u32;
    let mut max_ty = 0u32;
    let mut any_written = false;

    let project_point_screen = |lp: Vec3| -> Option<(f32, f32, f32)> {
        let wp = model_mat.transform_point3(lp);
        let clip = view_proj * wp.extend(1.0);
        if clip.w <= 1e-5 {
            return None;
        }
        let inv_w = 1.0 / clip.w;
        let ndc_x = clip.x * inv_w;
        let ndc_y = clip.y * inv_w;
        let ndc_z = clip.z * inv_w;
        let sx = (ndc_x * 0.5 + 0.5) * wf - 0.5;
        let sy = (0.5 - ndc_y * 0.5) * hf - 0.5;
        Some((sx, sy, ndc_z))
    };

    // 尝试将局部点/法线（原始或 X 镜像）投影到屏幕并采样代理画布
    let try_sample_proxy =
        |lp: Vec3, ln: Vec3, double_sided: bool, mirror: bool| -> Option<([f32; 4], f32)> {
            let (p_loc, n_loc) = if mirror {
                (Vec3::new(-lp.x, lp.y, lp.z), Vec3::new(-ln.x, ln.y, ln.z))
            } else {
                (lp, ln)
            };
            let wp = model_mat.transform_point3(p_loc);
            let wn = (model_rot * n_loc).normalize_or_zero();
            let view_dir = (cam_pos - wp).normalize_or_zero();
            let raw_ndotv = wn.dot(view_dir);
            let ndotv = if double_sided {
                raw_ndotv.abs()
            } else {
                raw_ndotv
            };
            if ndotv <= 0.08 {
                return None;
            }

            let clip = view_proj * wp.extend(1.0);
            if clip.w <= 1e-5 {
                return None;
            }
            let inv_w = 1.0 / clip.w;
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            let ndc_z = clip.z * inv_w;
            if ndc_z < -1.0 || ndc_z > 1.0 {
                return None;
            }

            let sx = (ndc_x * 0.5 + 0.5) * wf - 0.5;
            let sy = (0.5 - ndc_y * 0.5) * hf - 0.5;
            if sx < dirty_f.0 - 0.5
                || sx > dirty_f.2 + 0.5
                || sy < dirty_f.1 - 0.5
                || sy > dirty_f.3 + 0.5
            {
                return None;
            }
            if sx < 0.0 || sx >= wf || sy < 0.0 || sy >= hf {
                return None;
            }

            // 深度遮挡检查（取中心及紧邻有效 G-Buffer 最小深度，防自遮挡且严格挡住背面遮挡物）
            let cx = sx.round().clamp(0.0, wf - 1.0) as u32;
            let cy = sy.round().clamp(0.0, hf - 1.0) as u32;
            let mut min_gb_depth = f32::INFINITY;
            let mut any_surface_hit = false;
            for oy in -1i32..=1 {
                let ny = cy as i32 + oy;
                if ny < 0 || ny >= ch as i32 {
                    continue;
                }
                for ox in -1i32..=1 {
                    let nx = cx as i32 + ox;
                    if nx < 0 || nx >= cw as i32 {
                        continue;
                    }
                    if let Some(gp) = gbuffer.get(nx as u32, ny as u32) {
                        if gp.hit != 0 && gp.is_outline == 0 {
                            any_surface_hit = true;
                            min_gb_depth = min_gb_depth.min(gp.depth);
                        }
                    }
                }
            }
            if !any_surface_hit {
                return None;
            }
            // 深度容差：允许平面内微小斜率差异，但可靠拦住前方器官/肢体遮挡
            if ndc_z > min_gb_depth + 0.0045 {
                return None;
            }

            let grazing = smoothstep(0.08, 0.28, ndotv);
            if grazing <= 1e-4 {
                return None;
            }

            match proxy_mode {
                Scene3dProxyMode::Overlay => {
                    let rgba = sample_screen_argb_bilinear_premul(proxy_argb, cw, ch, sx, sy);
                    if rgba[3] <= 1e-4 {
                        return None;
                    }
                    Some((rgba, grazing))
                }
                Scene3dProxyMode::Replace => {
                    if let Some(base) = proxy_base_valid {
                        if !screen_neighborhood_changed(proxy_argb, base, cw, ch, sx, sy) {
                            return None;
                        }
                    }
                    let rgba = sample_screen_argb_bilinear_premul(proxy_argb, cw, ch, sx, sy);
                    Some((rgba, grazing))
                }
            }
        };

    for prim in &surface.primitives {
        for tri in prim.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= prim.positions_local.len()
                || i1 >= prim.positions_local.len()
                || i2 >= prim.positions_local.len()
            {
                continue;
            }

            // 路径 A：原始三角形屏幕投影检查
            let s0 = prim.screen_xy[i0];
            let s1 = prim.screen_xy[i1];
            let s2 = prim.screen_xy[i2];
            let s_area = (s1.x - s0.x) * (s2.y - s0.y) - (s2.x - s0.x) * (s1.y - s0.y);
            let front_ok = prim.double_sided || s_area < -1e-4;
            let direct_hit = front_ok && {
                let tmin_x = s0.x.min(s1.x).min(s2.x);
                let tmax_x = s0.x.max(s1.x).max(s2.x);
                let tmin_y = s0.y.min(s1.y).min(s2.y);
                let tmax_y = s0.y.max(s1.y).max(s2.y);
                tmax_x >= dirty_f.0 - 2.0
                    && tmin_x <= dirty_f.2 + 2.0
                    && tmax_y >= dirty_f.1 - 2.0
                    && tmin_y <= dirty_f.3 + 2.0
            };

            // 路径 B：开启 3D 左右对称时，检查镜像三角形（局部 X -> -X）屏幕投影是否与脏区相交
            let mirror_hit = symmetry_x && {
                let p0m = Vec3::new(
                    -prim.positions_local[i0].x,
                    prim.positions_local[i0].y,
                    prim.positions_local[i0].z,
                );
                let p1m = Vec3::new(
                    -prim.positions_local[i1].x,
                    prim.positions_local[i1].y,
                    prim.positions_local[i1].z,
                );
                let p2m = Vec3::new(
                    -prim.positions_local[i2].x,
                    prim.positions_local[i2].y,
                    prim.positions_local[i2].z,
                );
                match (
                    project_point_screen(p0m),
                    project_point_screen(p1m),
                    project_point_screen(p2m),
                ) {
                    (Some((x0, y0, _)), Some((x1, y1, _)), Some((x2, y2, _))) => {
                        let tmin_x = x0.min(x1).min(x2);
                        let tmax_x = x0.max(x1).max(x2);
                        let tmin_y = y0.min(y1).min(y2);
                        let tmax_y = y0.max(y1).max(y2);
                        tmax_x >= dirty_f.0 - 2.0
                            && tmin_x <= dirty_f.2 + 2.0
                            && tmax_y >= dirty_f.1 - 2.0
                            && tmin_y <= dirty_f.3 + 2.0
                    }
                    _ => false,
                }
            };

            if !direct_hit && !mirror_hit {
                continue;
            }

            // 在 UV 空间光栅化该三角形
            let uv0 = prim.uvs[i0];
            let uv1 = prim.uvs[i1];
            let uv2 = prim.uvs[i2];
            let ux0 = uv0.x * tw_m1;
            let uy0 = uv0.y * th_m1;
            let ux1 = uv1.x * tw_m1;
            let uy1 = uv1.y * th_m1;
            let ux2 = uv2.x * tw_m1;
            let uy2 = uv2.y * th_m1;

            let uv_area = (ux1 - ux0) * (uy2 - uy0) - (ux2 - ux0) * (uy1 - uy0);
            if uv_area.abs() < 1e-6 {
                continue;
            }
            let inv_uv_area = 1.0 / uv_area;

            let u_min = ux0.min(ux1).min(ux2).floor() as i32 - 1;
            let u_max = ux0.max(ux1).max(ux2).ceil() as i32 + 1;
            let v_min = uy0.min(uy1).min(uy2).floor() as i32 - 1;
            let v_max = uy0.max(uy1).max(uy2).ceil() as i32 + 1;

            let p0 = prim.positions_local[i0];
            let p1 = prim.positions_local[i1];
            let p2 = prim.positions_local[i2];
            let n0 = prim.normals_local[i0];
            let n1 = prim.normals_local[i1];
            let n2 = prim.normals_local[i2];

            for iv in v_min..=v_max {
                let fy = iv as f32;
                let ty = iv.rem_euclid(tex_h as i32) as u32;
                let row = (ty as usize) * (tex_w as usize);
                for iu in u_min..=u_max {
                    let fx = iu as f32;
                    let w0 = ((ux1 - fx) * (uy2 - fy) - (ux2 - fx) * (uy1 - fy)) * inv_uv_area;
                    let w1 = ((ux2 - fx) * (uy0 - fy) - (ux0 - fx) * (uy2 - fy)) * inv_uv_area;
                    let w2 = 1.0 - w0 - w1;
                    // 轻微容差覆盖 UV 岛边缘半像素，但仍严格要求在三角形内
                    if w0 < -0.015 || w1 < -0.015 || w2 < -0.015 {
                        continue;
                    }
                    let tx = iu.rem_euclid(tex_w as i32) as u32;
                    let idx = row + tx as usize;
                    if written_mask[idx] != 0 {
                        continue;
                    }

                    let cw0 = w0.max(0.0);
                    let cw1 = w1.max(0.0);
                    let cw2 = w2.max(0.0);
                    let csum = (cw0 + cw1 + cw2).max(1e-6);
                    let b0 = cw0 / csum;
                    let b1 = cw1 / csum;
                    let b2 = cw2 / csum;

                    let lp = p0 * b0 + p1 * b1 + p2 * b2;
                    let ln = (n0 * b0 + n1 * b1 + n2 * b2).normalize_or_zero();

                    let sampled = if direct_hit {
                        try_sample_proxy(lp, ln, prim.double_sided, false).or_else(|| {
                            if mirror_hit {
                                try_sample_proxy(lp, ln, prim.double_sided, true)
                            } else {
                                None
                            }
                        })
                    } else if mirror_hit {
                        try_sample_proxy(lp, ln, prim.double_sided, true)
                    } else {
                        None
                    };

                    let Some((rgba, grazing)) = sampled else {
                        continue;
                    };

                    let old_px = target_pixels[idx];
                    let new_px = match proxy_mode {
                        Scene3dProxyMode::Overlay => {
                            let eff_src = pack_argb_f32(rgba[0], rgba[1], rgba[2], rgba[3]);
                            porter_duff_over_argb(old_px, eff_src, grazing)
                        }
                        Scene3dProxyMode::Replace => {
                            if grazing >= 0.999 {
                                pack_argb_f32(rgba[0], rgba[1], rgba[2], rgba[3])
                            } else {
                                lerp_argb_premul(old_px, rgba, grazing)
                            }
                        }
                    };

                    if new_px != old_px {
                        target_pixels[idx] = new_px;
                        written_mask[idx] = 1;
                        any_written = true;
                        min_tx = min_tx.min(tx);
                        min_ty = min_ty.min(ty);
                        max_tx = max_tx.max(tx);
                        max_ty = max_ty.max(ty);
                    }
                }
            }
        }
    }

    if !any_written {
        return None;
    }

    // 2px UV 接缝外扩（Dilation）：仅向 UV 岛外的透明 padding 区域外扩，绝不污染岛内未画区域或橡皮擦区域
    let pad = 3u32;
    let dx0_uv = min_tx.saturating_sub(pad);
    let dy0_uv = min_ty.saturating_sub(pad);
    let dx1_uv = (max_tx + 1 + pad).min(tex_w);
    let dy1_uv = (max_ty + 1 + pad).min(tex_h);
    let dw = (dx1_uv - dx0_uv) as usize;
    let dh = (dy1_uv - dy0_uv) as usize;

    if dw > 0 && dh > 0 {
        let mut uv_island_covered = vec![0u8; dw * dh];
        mark_uv_island_coverage(
            &surface.primitives,
            tex_w,
            tex_h,
            dx0_uv,
            dy0_uv,
            dx1_uv,
            dy1_uv,
            &mut uv_island_covered,
        );

        let mut source_frontier = vec![0u8; dw * dh];
        for ly in 0..dh {
            let ty = dy0_uv as usize + ly;
            let trow = ty * (tex_w as usize);
            let lrow = ly * dw;
            for lx in 0..dw {
                let tx = dx0_uv as usize + lx;
                let idx = trow + tx;
                if written_mask[idx] != 0 && (target_pixels[idx] >> 24) != 0 {
                    source_frontier[lrow + lx] = 1;
                }
            }
        }

        // 执行 2 轮 1px 8-邻域外扩
        for _pass in 0..2 {
            let mut next_writes: Vec<(usize, usize, u32)> = Vec::new();
            for ly in 0..dh {
                let ty = dy0_uv + ly as u32;
                let trow = (ty as usize) * (tex_w as usize);
                for lx in 0..dw {
                    let lidx = ly * dw + lx;
                    // 仅填充位于 UV 岛外且当前完全透明的 padding 纹素
                    if uv_island_covered[lidx] != 0 {
                        continue;
                    }
                    let tx = dx0_uv + lx as u32;
                    let tidx = trow + tx as usize;
                    if (target_pixels[tidx] >> 24) != 0 {
                        continue;
                    }

                    let mut r_sum = 0.0f32;
                    let mut g_sum = 0.0f32;
                    let mut b_sum = 0.0f32;
                    let mut a_sum = 0.0f32;
                    let mut w_sum = 0.0f32;

                    for oy in -1i32..=1 {
                        let nly = ly as i32 + oy;
                        if nly < 0 || nly >= dh as i32 {
                            continue;
                        }
                        for ox in -1i32..=1 {
                            if ox == 0 && oy == 0 {
                                continue;
                            }
                            let nlx = lx as i32 + ox;
                            if nlx < 0 || nlx >= dw as i32 {
                                continue;
                            }
                            let nlidx = (nly as usize) * dw + (nlx as usize);
                            if source_frontier[nlidx] == 0 {
                                continue;
                            }
                            let ntx = dx0_uv + nlx as u32;
                            let nty = dy0_uv + nly as u32;
                            let npx =
                                target_pixels[(nty as usize) * (tex_w as usize) + ntx as usize];
                            let na = ((npx >> 24) & 0xFF) as f32;
                            if na <= 0.0 {
                                continue;
                            }
                            let wt = if ox == 0 || oy == 0 { 1.0 } else { 0.707 };
                            r_sum += (((npx >> 16) & 0xFF) as f32) * wt;
                            g_sum += (((npx >> 8) & 0xFF) as f32) * wt;
                            b_sum += ((npx & 0xFF) as f32) * wt;
                            a_sum += na * wt;
                            w_sum += wt;
                        }
                    }

                    if w_sum > 0.0 {
                        let inv = 1.0 / w_sum;
                        let a = (a_sum * inv).round().clamp(1.0, 255.0) as u32;
                        let r = (r_sum * inv).round().clamp(0.0, 255.0) as u32;
                        let g = (g_sum * inv).round().clamp(0.0, 255.0) as u32;
                        let b = (b_sum * inv).round().clamp(0.0, 255.0) as u32;
                        next_writes.push((lx, ly, (a << 24) | (r << 16) | (g << 8) | b));
                    }
                }
            }

            if next_writes.is_empty() {
                break;
            }
            for (lx, ly, px) in next_writes {
                let tx = dx0_uv + lx as u32;
                let ty = dy0_uv + ly as u32;
                target_pixels[(ty as usize) * (tex_w as usize) + tx as usize] = px;
                source_frontier[ly * dw + lx] = 1;
                min_tx = min_tx.min(tx);
                min_ty = min_ty.min(ty);
                max_tx = max_tx.max(tx);
                max_ty = max_ty.max(ty);
            }
        }
    }

    Some((min_tx, min_ty, max_tx - min_tx + 1, max_ty - min_ty + 1))
}

#[allow(clippy::too_many_arguments)]
fn mark_uv_island_coverage(
    prims: &[TransformedPrimitiveCache],
    tex_w: u32,
    tex_h: u32,
    rx0: u32,
    ry0: u32,
    rx1: u32,
    ry1: u32,
    covered: &mut [u8],
) {
    let dw = (rx1 - rx0) as usize;
    let tw_m1 = (tex_w - 1).max(1) as f32;
    let th_m1 = (tex_h - 1).max(1) as f32;
    let f_rx0 = rx0 as f32;
    let f_ry0 = ry0 as f32;
    let f_rx1 = rx1 as f32;
    let f_ry1 = ry1 as f32;

    for prim in prims {
        for tri in prim.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            if i0 >= prim.uvs.len() || i1 >= prim.uvs.len() || i2 >= prim.uvs.len() {
                continue;
            }
            let ux0 = prim.uvs[i0].x * tw_m1;
            let uy0 = prim.uvs[i0].y * th_m1;
            let ux1 = prim.uvs[i1].x * tw_m1;
            let uy1 = prim.uvs[i1].y * th_m1;
            let ux2 = prim.uvs[i2].x * tw_m1;
            let uy2 = prim.uvs[i2].y * th_m1;

            let min_u = ux0.min(ux1).min(ux2);
            let max_u = ux0.max(ux1).max(ux2);
            let min_v = uy0.min(uy1).min(uy2);
            let max_v = uy0.max(uy1).max(uy2);
            if max_u < f_rx0 || min_u > f_rx1 || max_v < f_ry0 || min_v > f_ry1 {
                continue;
            }

            let area = (ux1 - ux0) * (uy2 - uy0) - (ux2 - ux0) * (uy1 - uy0);
            if area.abs() < 1e-6 {
                continue;
            }
            let inv_area = 1.0 / area;
            let u0 = (min_u.floor() as i32).max(rx0 as i32);
            let u1 = (max_u.ceil() as i32).min(rx1 as i32 - 1);
            let v0 = (min_v.floor() as i32).max(ry0 as i32);
            let v1 = (max_v.ceil() as i32).min(ry1 as i32 - 1);

            for iv in v0..=v1 {
                let fy = iv as f32;
                let lrow = (iv as u32 - ry0) as usize * dw;
                for iu in u0..=u1 {
                    let fx = iu as f32;
                    let w0 = ((ux1 - fx) * (uy2 - fy) - (ux2 - fx) * (uy1 - fy)) * inv_area;
                    let w1 = ((ux2 - fx) * (uy0 - fy) - (ux0 - fx) * (uy2 - fy)) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= -0.015 && w1 >= -0.015 && w2 >= -0.015 {
                        covered[lrow + (iu as u32 - rx0) as usize] = 1;
                    }
                }
            }
        }
    }
}

