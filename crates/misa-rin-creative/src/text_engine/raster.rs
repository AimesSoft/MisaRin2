use swash::FontRef;
use swash::scale::{Render, Source};
use swash::zeno::{Format, Transform};

use super::layout_geometry::TextLayoutGeometry;
use super::{CanvasTextData, RenderedTextBitmap, SYNTH_ITALIC_SHEAR, TextEngine, TextEngineError};

impl TextEngine {
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rasterize_glyph(
        &mut self,
        face_id: fontdb::ID,
        glyph_id: u16,
        font_size: f32,
        antialias: bool,
        synth_bold: bool,
        synth_italic: bool,
        render_bitmap: bool,
    ) -> Option<RasterizedGlyph> {
        self.rasterize_glyph_for_char(
            face_id,
            None,
            glyph_id,
            font_size,
            antialias,
            synth_bold,
            synth_italic,
            render_bitmap,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rasterize_glyph_for_char(
        &mut self,
        face_id: fontdb::ID,
        ch: Option<char>,
        glyph_id: u16,
        font_size: f32,
        antialias: bool,
        synth_bold: bool,
        synth_italic: bool,
        render_bitmap: bool,
    ) -> Option<RasterizedGlyph> {
        let cached = self.load_face_data(face_id)?;
        if !cached.has_swash_outlines {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                return self.apple_ct.rasterize_glyph(
                    &self.db,
                    face_id,
                    &cached.data,
                    ch,
                    glyph_id,
                    font_size,
                    antialias,
                    synth_bold,
                    synth_italic,
                    render_bitmap,
                );
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                let _ = (
                    ch,
                    glyph_id,
                    font_size,
                    antialias,
                    synth_bold,
                    synth_italic,
                    render_bitmap,
                );
                return None;
            }
        }
        let font = FontRef::from_index(&cached.data, cached.index as usize)?;
        let mut advance = font
            .glyph_metrics(&[])
            .scale(font_size)
            .advance_width(glyph_id);
        let bold_radius = synth_bold_radius(font_size);
        if synth_bold {
            advance += bold_radius * 0.5;
        }

        if !render_bitmap {
            return Some(RasterizedGlyph {
                advance,
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                alpha: Vec::new(),
            });
        }

        let mut scaler = self
            .scale_ctx
            .builder(font)
            .size(font_size)
            .hint(antialias && !synth_italic)
            .build();
        let mut render = Render::new(&[Source::Outline]);
        render.format(Format::Alpha);
        if synth_italic {
            render.transform(Some(Transform::new(
                1.0,
                0.0,
                SYNTH_ITALIC_SHEAR,
                1.0,
                0.0,
                0.0,
            )));
        }
        let image = render.render(&mut scaler, glyph_id);

        match image {
            Some(img) => {
                let (width, height, alpha) =
                    if synth_bold && img.placement.width > 0 && img.placement.height > 0 {
                        apply_synthetic_bold_alpha(
                            &img.data,
                            img.placement.width,
                            img.placement.height,
                            bold_radius,
                            antialias,
                        )
                    } else {
                        (img.placement.width, img.placement.height, img.data)
                    };
                Some(RasterizedGlyph {
                    advance,
                    left: img.placement.left,
                    top: img.placement.top,
                    width,
                    height,
                    alpha,
                })
            }
            None => Some(RasterizedGlyph {
                advance,
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                alpha: Vec::new(),
            }),
        }
    }

    /// 排版并栅格化文本，返回带包围盒和 RGBA8 像素的 `RenderedTextBitmap`。
    pub fn rasterize(
        &mut self,
        data: &CanvasTextData,
    ) -> Result<RenderedTextBitmap, TextEngineError> {
        self.rasterize_with_geometry(data).map(|(bmp, _)| bmp)
    }

    /// 仅计算文本交互布局几何（空文本及无字体库环境下亦永不失败）。
    pub fn layout_geometry(&mut self, data: &CanvasTextData) -> TextLayoutGeometry {
        self.compute_layout(data, false).geometry
    }

    /// 同时返回栅格化 RGBA8 位图与完整交互布局几何（保证渲染与交互坐标 100% 一致）。
    pub fn rasterize_with_geometry(
        &mut self,
        data: &CanvasTextData,
    ) -> Result<(RenderedTextBitmap, TextLayoutGeometry), TextEngineError> {
        if self.all_face_ids.is_empty() {
            return Err(TextEngineError::NoAvailableFont);
        }

        let placed = self.compute_layout(data, true);
        let geom = placed.geometry;

        if data.text.is_empty() {
            let w = (geom.box_width.ceil() as u32).max(1);
            let h = (geom.box_height.ceil() as u32).max(1);
            return Ok((
                RenderedTextBitmap {
                    width: w,
                    height: h,
                    left: data.origin_x.floor() as i32,
                    top: data.origin_y.floor() as i32,
                    baseline_y: geom.ascent,
                    bounds_width: geom.box_width,
                    bounds_height: geom.box_height,
                    pixels: vec![0u8; (w * h * 4) as usize],
                },
                geom,
            ));
        }

        let stroke_pad = if data.stroke_enabled {
            data.clamped_stroke_width().ceil() as i32 + 2
        } else {
            1
        };

        // 计算覆盖所有实际字形位图 + 装饰线 + 排版逻辑框 + 描边扩展的安全像素包围盒
        let mut min_x = 0.0_f32;
        let mut min_y = 0.0_f32;
        let mut max_x = geom.box_width.max(1.0);
        let mut max_y = geom.box_height.max(1.0);

        for g in &placed.glyphs {
            if g.width > 0 && g.height > 0 {
                min_x = min_x.min(g.x as f32);
                min_y = min_y.min(g.y as f32);
                max_x = max_x.max((g.x + g.width as i32) as f32);
                max_y = max_y.max((g.y + g.height as i32) as f32);
            }
        }
        for d in &placed.decorations {
            if d[2] > 0.0 && d[3] > 0.0 {
                min_x = min_x.min(d[0]);
                min_y = min_y.min(d[1]);
                max_x = max_x.max(d[0] + d[2]);
                max_y = max_y.max(d[1] + d[3]);
            }
        }

        let box_left = min_x.floor() as i32 - stroke_pad;
        let box_top = min_y.floor() as i32 - stroke_pad;
        let box_right = max_x.ceil() as i32 + stroke_pad;
        let box_bottom = max_y.ceil() as i32 + stroke_pad;
        let width = (box_right - box_left).max(1) as u32;
        let height = (box_bottom - box_top).max(1) as u32;
        let pixel_count = (width as usize) * (height as usize);

        // 1. 栅格化正文填充 Alpha 蒙版（含字形与下划线/删除线）
        let mut fill_mask = vec![0u8; pixel_count];
        for g in &placed.glyphs {
            if g.width == 0 || g.height == 0 {
                continue;
            }
            let dst_x0 = g.x - box_left;
            let dst_y0 = g.y - box_top;
            for gy in 0..g.height as i32 {
                let dy = dst_y0 + gy;
                if dy < 0 || dy >= height as i32 {
                    continue;
                }
                let src_row = (gy as usize) * (g.width as usize);
                let dst_row = (dy as usize) * (width as usize);
                for gx in 0..g.width as i32 {
                    let dx = dst_x0 + gx;
                    if dx < 0 || dx >= width as i32 {
                        continue;
                    }
                    let mut a = g.alpha[src_row + gx as usize];
                    if !data.antialias {
                        a = if a >= 128 { 255 } else { 0 };
                    }
                    if a == 0 {
                        continue;
                    }
                    let idx = dst_row + dx as usize;
                    // Max/union 合并防止字距为负时相邻字形重叠产生暗边
                    if a > fill_mask[idx] {
                        fill_mask[idx] = a;
                    }
                }
            }
        }

        for rect in &placed.decorations {
            rasterize_rect_into_mask(
                &mut fill_mask,
                width as usize,
                height as usize,
                rect[0] - box_left as f32,
                rect[1] - box_top as f32,
                rect[2],
                rect[3],
                data.antialias,
            );
        }

        // 2. 若启用描边，基于正文 Alpha 蒙版（含装饰线）做精准圆盘距离场膨胀，先铺描边层再叠正文填充层
        let mut pixels = vec![0u8; pixel_count * 4];
        if data.stroke_enabled {
            let stroke_radius = data.clamped_stroke_width();
            let stroke_mask = dilate_alpha_disk(
                &fill_mask,
                width as usize,
                height as usize,
                stroke_radius,
                data.antialias,
            );
            composite_fill_and_stroke(
                &mut pixels,
                &fill_mask,
                Some(&stroke_mask),
                data.color,
                data.stroke_color,
            );
        } else {
            composite_fill_and_stroke(&mut pixels, &fill_mask, None, data.color, data.stroke_color);
        }

        let base_left = data.origin_x.floor() as i32 + box_left;
        let base_top = data.origin_y.floor() as i32 + box_top;
        let rotation_deg = data.clamped_rotation_deg();

        if rotation_deg.abs() < 1e-4 {
            return Ok((
                RenderedTextBitmap {
                    width,
                    height,
                    left: base_left,
                    top: base_top,
                    baseline_y: placed.first_baseline_y - box_top as f32,
                    bounds_width: geom.box_width,
                    bounds_height: geom.box_height,
                    pixels,
                },
                geom,
            ));
        }

        // 3. 非零旋转：围绕局部中心高质量旋转渲染后的 RGBA 位图
        let pivot_x = data.origin_x + geom.box_width * 0.5;
        let pivot_y = data.origin_y + geom.box_height * 0.5;
        let (rot_left, rot_top, rot_w, rot_h, rot_pixels) = rotate_rgba_around_pivot(
            &pixels,
            width,
            height,
            base_left,
            base_top,
            pivot_x,
            pivot_y,
            rotation_deg,
            data.antialias,
        );
        let baseline_canvas = geom.local_to_canvas(0.0, placed.first_baseline_y);

        Ok((
            RenderedTextBitmap {
                width: rot_w,
                height: rot_h,
                left: rot_left,
                top: rot_top,
                baseline_y: baseline_canvas[1] - rot_top as f32,
                bounds_width: geom.box_width,
                bounds_height: geom.box_height,
                pixels: rot_pixels,
            },
            geom,
        ))
    }
}

pub(super) struct RasterizedGlyph {
    pub(super) advance: f32,
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) alpha: Vec<u8>,
}

pub(super) fn synth_bold_radius(font_size: f32) -> f32 {
    (font_size * 0.028).clamp(0.6, 3.0)
}

/// 合成粗体：按字号自适应半径做水平偏置 max-union 叠加（无暗边，抗锯齿平滑）。
pub(super) fn apply_synthetic_bold_alpha(
    src: &[u8],
    width: u32,
    height: u32,
    radius: f32,
    antialias: bool,
) -> (u32, u32, Vec<u8>) {
    let extra_w = radius.ceil() as u32;
    let new_w = width + extra_w;
    let mut dst = vec![0u8; (new_w * height) as usize];
    let full_steps = if antialias {
        radius.floor() as u32
    } else {
        radius.round().max(1.0) as u32
    };
    let frac = if antialias {
        (radius - radius.floor()).clamp(0.0, 1.0)
    } else {
        0.0
    };

    for y in 0..height {
        let s_row = (y * width) as usize;
        let d_row = (y * new_w) as usize;
        for x in 0..width {
            let a = src[s_row + x as usize];
            if a == 0 {
                continue;
            }
            for step in 0..=full_steps {
                let dx = x + step;
                if dx < new_w {
                    let idx = d_row + dx as usize;
                    if a > dst[idx] {
                        dst[idx] = a;
                    }
                }
            }
            if frac > 1e-4 {
                let dx = x + full_steps + 1;
                if dx < new_w {
                    let contrib = ((a as f32) * frac).round().clamp(0.0, 255.0) as u8;
                    let idx = d_row + dx as usize;
                    if contrib > dst[idx] {
                        dst[idx] = contrib;
                    }
                }
            }
        }
    }

    (new_w, height, dst)
}

#[allow(clippy::too_many_arguments)]
fn rasterize_rect_into_mask(
    mask: &mut [u8],
    mask_w: usize,
    mask_h: usize,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    antialias: bool,
) {
    if rw <= 0.0 || rh <= 0.0 {
        return;
    }
    let rx2 = rx + rw;
    let ry2 = ry + rh;
    let x_start = (rx.floor() as isize).max(0) as usize;
    let x_end = (rx2.ceil() as isize).min(mask_w as isize).max(0) as usize;
    let y_start = (ry.floor() as isize).max(0) as usize;
    let y_end = (ry2.ceil() as isize).min(mask_h as isize).max(0) as usize;

    for y in y_start..y_end {
        let py0 = y as f32;
        let py1 = py0 + 1.0;
        let cov_y = (py1.min(ry2) - py0.max(ry)).clamp(0.0, 1.0);
        if cov_y <= 0.0 {
            continue;
        }
        let row = y * mask_w;
        for x in x_start..x_end {
            let px0 = x as f32;
            let px1 = px0 + 1.0;
            let cov_x = (px1.min(rx2) - px0.max(rx)).clamp(0.0, 1.0);
            let cov = cov_x * cov_y;
            let a = if antialias {
                (cov * 255.0).round().clamp(0.0, 255.0) as u8
            } else if cov >= 0.5 {
                255
            } else {
                0
            };
            if a > mask[row + x] {
                mask[row + x] = a;
            }
        }
    }
}

/// 围绕画布空间支点 `(pivot_x, pivot_y)` 旋转 Straight RGBA8 位图。
/// 抗锯齿模式在预乘 Alpha 空间做双线性插值（杜绝半透明黑边）；非抗锯齿模式使用最近邻采样（保持二值 Alpha）。
#[allow(clippy::too_many_arguments)]
fn rotate_rgba_around_pivot(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    src_left: i32,
    src_top: i32,
    pivot_x: f32,
    pivot_y: f32,
    rotation_deg: f32,
    antialias: bool,
) -> (i32, i32, u32, u32, Vec<u8>) {
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let x0 = src_left as f32;
    let y0 = src_top as f32;
    let x1 = x0 + src_w as f32;
    let y1 = y0 + src_h as f32;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (cx, cy) in corners {
        let dx = cx - pivot_x;
        let dy = cy - pivot_y;
        let rx = pivot_x + dx * cos - dy * sin;
        let ry = pivot_y + dx * sin + dy * cos;
        min_x = min_x.min(rx);
        min_y = min_y.min(ry);
        max_x = max_x.max(rx);
        max_y = max_y.max(ry);
    }

    let pad = if antialias { 1 } else { 0 };
    let dst_left = min_x.floor() as i32 - pad;
    let dst_top = min_y.floor() as i32 - pad;
    let dst_right = max_x.ceil() as i32 + pad;
    let dst_bottom = max_y.ceil() as i32 + pad;
    let dst_w = (dst_right - dst_left).max(1) as u32;
    let dst_h = (dst_bottom - dst_top).max(1) as u32;
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];

    let sw_i = src_w as i32;
    let sh_i = src_h as i32;
    let sample_premul = |ix: i32, iy: i32| -> [f32; 4] {
        if ix < 0 || iy < 0 || ix >= sw_i || iy >= sh_i {
            return [0.0; 4];
        }
        let idx = ((iy as usize) * (src_w as usize) + (ix as usize)) * 4;
        let a = src[idx + 3] as f32 / 255.0;
        [
            src[idx] as f32 * a,
            src[idx + 1] as f32 * a,
            src[idx + 2] as f32 * a,
            a,
        ]
    };

    for dy in 0..dst_h {
        let pcy = (dst_top + dy as i32) as f32 + 0.5;
        let ry = pcy - pivot_y;
        for dx in 0..dst_w {
            let pcx = (dst_left + dx as i32) as f32 + 0.5;
            let rx = pcx - pivot_x;

            // 逆旋转回原图画布空间
            let scx = pivot_x + rx * cos + ry * sin;
            let scy = pivot_y - rx * sin + ry * cos;
            let fx = scx - x0 - 0.5;
            let fy = scy - y0 - 0.5;

            let dst_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
            if !antialias {
                let ix = fx.round() as i32;
                let iy = fy.round() as i32;
                if ix >= 0 && iy >= 0 && ix < sw_i && iy < sh_i {
                    let s_idx = ((iy as usize) * (src_w as usize) + (ix as usize)) * 4;
                    dst[dst_idx..dst_idx + 4].copy_from_slice(&src[s_idx..s_idx + 4]);
                }
            } else {
                let x_lo = fx.floor() as i32;
                let y_lo = fy.floor() as i32;
                if x_lo + 1 < 0 || y_lo + 1 < 0 || x_lo >= sw_i || y_lo >= sh_i {
                    continue;
                }
                let tx = fx - x_lo as f32;
                let ty = fy - y_lo as f32;
                let w00 = (1.0 - tx) * (1.0 - ty);
                let w10 = tx * (1.0 - ty);
                let w01 = (1.0 - tx) * ty;
                let w11 = tx * ty;

                let p00 = sample_premul(x_lo, y_lo);
                let p10 = sample_premul(x_lo + 1, y_lo);
                let p01 = sample_premul(x_lo, y_lo + 1);
                let p11 = sample_premul(x_lo + 1, y_lo + 1);

                let a = p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11;
                if a <= 1e-6 {
                    continue;
                }
                let inv_a = 1.0 / a;
                let r = (p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11) * inv_a;
                let g = (p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11) * inv_a;
                let b = (p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11) * inv_a;

                dst[dst_idx] = r.round().clamp(0.0, 255.0) as u8;
                dst[dst_idx + 1] = g.round().clamp(0.0, 255.0) as u8;
                dst[dst_idx + 2] = b.round().clamp(0.0, 255.0) as u8;
                dst[dst_idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    (dst_left, dst_top, dst_w, dst_h, dst)
}

/// 将单通道 Alpha 位图顺时针旋转 90°。
pub(super) fn rotate_alpha_90_cw(src: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let new_w = h;
    let new_h = w;
    let mut dst = vec![0u8; (new_w * new_h) as usize];
    for y in 0..h {
        for x in 0..w {
            let val = src[(y * w + x) as usize];
            let nx = h - 1 - y;
            let ny = x;
            dst[(ny * new_w + nx) as usize] = val;
        }
    }
    (new_w, new_h, dst)
}

/// 精准圆盘距离场膨胀（支持亚像素半径与抗锯齿柔边）。
fn dilate_alpha_disk(
    src: &[u8],
    width: usize,
    height: usize,
    radius: f32,
    antialias: bool,
) -> Vec<u8> {
    let r_ceil = radius.ceil() as isize;
    let mut kernel: Vec<(isize, isize, f32)> = Vec::new();
    let max_d = if antialias { radius + 0.75 } else { radius };
    for dy in -r_ceil..=r_ceil {
        for dx in -r_ceil..=r_ceil {
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            if dist <= max_d {
                let weight = if antialias {
                    (radius + 0.5 - dist).clamp(0.0, 1.0)
                } else if dist <= radius {
                    1.0
                } else {
                    0.0
                };
                if weight > 0.0 {
                    kernel.push((dx, dy, weight));
                }
            }
        }
    }

    let mut dst = vec![0u8; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let s = src[row + x];
            if s == 0 {
                continue;
            }
            let s_f = s as f32;
            for &(dx, dy, w) in &kernel {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                    continue;
                }
                let contrib = (s_f * w).round().clamp(0.0, 255.0) as u8;
                let n_idx = (ny as usize) * width + (nx as usize);
                if contrib > dst[n_idx] {
                    dst[n_idx] = contrib;
                }
            }
        }
    }
    if !antialias {
        for v in &mut dst {
            *v = if *v >= 128 { 255 } else { 0 };
        }
    }
    dst
}

/// 先绘制描边层，再用 Porter-Duff `src-over` 合成正文填充层到 Straight RGBA8 缓冲。
fn composite_fill_and_stroke(
    out_rgba: &mut [u8],
    fill_mask: &[u8],
    stroke_mask: Option<&[u8]>,
    fill_color: [u8; 4],
    stroke_color: [u8; 4],
) {
    let f_alpha_mul = fill_color[3] as f32 / 255.0;
    let s_alpha_mul = stroke_color[3] as f32 / 255.0;

    for i in 0..fill_mask.len() {
        let fa = (fill_mask[i] as f32 / 255.0) * f_alpha_mul;
        let sa = stroke_mask
            .map(|m| (m[i] as f32 / 255.0) * s_alpha_mul)
            .unwrap_or(0.0);

        if fa <= 0.0 && sa <= 0.0 {
            continue;
        }

        // 先底色 = stroke，再前景 = fill 覆盖在 stroke 之上
        let out_a = fa + sa * (1.0 - fa);
        if out_a <= 1e-6 {
            continue;
        }
        let inv_out_a = 1.0 / out_a;
        let r = (fill_color[0] as f32 * fa + stroke_color[0] as f32 * sa * (1.0 - fa)) * inv_out_a;
        let g = (fill_color[1] as f32 * fa + stroke_color[1] as f32 * sa * (1.0 - fa)) * inv_out_a;
        let b = (fill_color[2] as f32 * fa + stroke_color[2] as f32 * sa * (1.0 - fa)) * inv_out_a;

        let base = i * 4;
        out_rgba[base] = r.round().clamp(0.0, 255.0) as u8;
        out_rgba[base + 1] = g.round().clamp(0.0, 255.0) as u8;
        out_rgba[base + 2] = b.round().clamp(0.0, 255.0) as u8;
        out_rgba[base + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}
