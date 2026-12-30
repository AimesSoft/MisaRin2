//! 3D 局部正交 Shadow Map 自阴影引擎（512×512，紧凑世界包围盒 + 法线偏移 + 2×2 PCF 柔边）。

use glam::{Mat4, Vec3, Vec4};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

pub(crate) const SHADOW_MAP_SIZE: u32 = 512;

/// 紧凑包围盒正交深度阴影贴图
#[derive(Debug, Clone)]
pub(crate) struct Scene3dShadowMap {
    size: u32,
    light_vp: Mat4,
    texel_world_size: f32,
    depths: Vec<f32>,
}

impl Scene3dShadowMap {
    /// Read-only shadow data for GPU preview sampling (same bias and PCF as CPU).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn preview_data(&self) -> (Mat4, f32, u32, &[f32]) {
        (
            self.light_vp,
            self.texel_world_size,
            self.size,
            &self.depths,
        )
    }

    /// 基于已变换到世界空间的全部三角形构建默认 512×512 正交 Shadow Map。
    pub(crate) fn build_from_world_bounds_and_tris<I>(
        world_min: Vec3,
        world_max: Vec3,
        light_dir: Vec3,
        tri_iter: I,
    ) -> Option<Self>
    where
        I: Iterator<Item = (Vec3, Vec3, Vec3)>,
    {
        Self::build_from_world_bounds_and_tris_with_size(
            world_min,
            world_max,
            light_dir,
            SHADOW_MAP_SIZE,
            tri_iter,
        )
    }

    /// 基于已变换到世界空间的全部三角形构建指定分辨率（如 512 / 1024）正交 Shadow Map。
    ///
    /// `tri_iter` 逐个产出世界空间三角形的三个顶点 `(p0, p1, p2)`。
    pub(crate) fn build_from_world_bounds_and_tris_with_size<I>(
        world_min: Vec3,
        world_max: Vec3,
        light_dir: Vec3,
        map_size: u32,
        tri_iter: I,
    ) -> Option<Self>
    where
        I: Iterator<Item = (Vec3, Vec3, Vec3)>,
    {
        if !world_min.is_finite() || !world_max.is_finite() {
            return None;
        }
        let ldir = light_dir.try_normalize()?;
        let center = (world_min + world_max) * 0.5;
        let half_ext = ((world_max - world_min) * 0.5).max(Vec3::splat(0.05));
        let radius = half_ext.length().max(0.1);

        let up_ref = if ldir.y.abs() > 0.94 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let eye = center + ldir * (radius * 2.5);
        let light_view = Mat4::look_at_rh(eye, center, up_ref);

        // 将世界包围盒 8 个角点投影至光视图空间，构造紧贴模型的正交视锥
        let mut lmin = Vec3::splat(f32::INFINITY);
        let mut lmax = Vec3::splat(f32::NEG_INFINITY);
        for sx in [-1.0f32, 1.0] {
            for sy in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    let corner =
                        center + Vec3::new(half_ext.x * sx, half_ext.y * sy, half_ext.z * sz);
                    let lp = light_view.transform_point3(corner);
                    lmin = lmin.min(lp);
                    lmax = lmax.max(lp);
                }
            }
        }
        let pad_xy = ((lmax.x - lmin.x).max(lmax.y - lmin.y) * 0.05).max(0.03);
        let pad_z = ((lmax.z - lmin.z) * 0.12).max(0.08);
        let left = lmin.x - pad_xy;
        let right = lmax.x + pad_xy;
        let bottom = lmin.y - pad_xy;
        let top = lmax.y + pad_xy;
        // glam::Mat4::orthographic_rh 接受正数 near/far，对应视图空间 -z
        let near = (-lmax.z - pad_z).max(0.05);
        let far = (-lmin.z + pad_z).max(near + 0.1);

        let light_proj = Mat4::orthographic_rh(left, right, bottom, top, near, far);
        let light_vp = light_proj * light_view;
        let size = map_size.clamp(256, 2048);
        let sf = size as f32;
        let world_span = (right - left).max(top - bottom).max(0.1);
        let texel_world_size = world_span / sf;

        let mut depths = vec![1.0f32; (size * size) as usize];

        // 分条带并行写入深度。投影和三角形排序每帧只做一次，各行仍然从同一
        // 个 min_x 开始累加重心坐标，保证窄投影和掠射角的深度结果不变。
        const ROWS: usize = 32;
        struct Projected {
            x: [f32; 3],
            y: [f32; 3],
            z: [f32; 3],
            inv_area: f32,
            min_x: i32,
            max_x: i32,
            min_y: i32,
            max_y: i32,
        }
        let mut projected = Vec::with_capacity(tri_iter.size_hint().0);
        let mut bins = vec![Vec::new(); (size as usize).div_ceil(ROWS)];
        for (p0, p1, p2) in tri_iter {
            let c0 = light_vp * Vec4::new(p0.x, p0.y, p0.z, 1.0);
            let c1 = light_vp * Vec4::new(p1.x, p1.y, p1.z, 1.0);
            let c2 = light_vp * Vec4::new(p2.x, p2.y, p2.z, 1.0);

            let sx0 = (c0.x * 0.5 + 0.5) * sf;
            let sy0 = (0.5 - c0.y * 0.5) * sf;
            let sx1 = (c1.x * 0.5 + 0.5) * sf;
            let sy1 = (0.5 - c1.y * 0.5) * sf;
            let sx2 = (c2.x * 0.5 + 0.5) * sf;
            let sy2 = (0.5 - c2.y * 0.5) * sf;
            let d0 = c0.z;
            let d1 = c1.z;
            let d2 = c2.z;

            let area = (sx1 - sx0) * (sy2 - sy0) - (sx2 - sx0) * (sy1 - sy0);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = (sx0.min(sx1).min(sx2).floor() as i32).max(0);
            let max_x = (sx0.max(sx1).max(sx2).ceil() as i32).min(size as i32 - 1);
            if min_x > max_x {
                continue;
            }
            let min_y = (sy0.min(sy1).min(sy2).floor() as i32).max(0);
            let max_y = (sy0.max(sy1).max(sy2).ceil() as i32).min(size as i32 - 1);
            if min_y > max_y {
                continue;
            }

            let id = projected.len();
            projected.push(Projected {
                x: [sx0, sx1, sx2],
                y: [sy0, sy1, sy2],
                z: [d0, d1, d2],
                inv_area: 1. / area,
                min_x,
                max_x,
                min_y,
                max_y,
            });
            for bin in &mut bins[min_y as usize / ROWS..=max_y as usize / ROWS] {
                bin.push(id);
            }
        }
        let draw = |(band, depths): (usize, &mut [f32])| {
            let start = (band * ROWS) as i32;
            for &id in &bins[band] {
                let Projected {
                    x: [sx0, sx1, sx2],
                    y: [sy0, sy1, sy2],
                    z: [d0, d1, d2],
                    inv_area,
                    min_x,
                    max_x,
                    min_y,
                    max_y,
                } = projected[id];

                let dw0_dx = (sy1 - sy2) * inv_area;
                let dw1_dx = (sy2 - sy0) * inv_area;
                let fx_start = min_x as f32 + 0.5;

                for py in min_y.max(start)..=max_y.min(start + ROWS as i32 - 1) {
                    let fy = py as f32 + 0.5;
                    let row = ((py - start) as usize) * (size as usize);
                    let mut w0 =
                        ((sx1 - fx_start) * (sy2 - fy) - (sx2 - fx_start) * (sy1 - fy)) * inv_area;
                    let mut w1 =
                        ((sx2 - fx_start) * (sy0 - fy) - (sx0 - fx_start) * (sy2 - fy)) * inv_area;
                    let mut entered = false;

                    for px in min_x..=max_x {
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                            entered = true;
                            let z = w0 * d0 + w1 * d1 + w2 * d2;
                            if (0.0..=1.0).contains(&z) {
                                let idx = row + px as usize;
                                if z < depths[idx] {
                                    depths[idx] = z;
                                }
                            }
                        } else if entered {
                            break;
                        }
                        w0 += dw0_dx;
                        w1 += dw1_dx;
                    }
                }
            }
        };
        #[cfg(not(target_family = "wasm"))]
        depths
            .par_chunks_mut(size as usize * ROWS)
            .enumerate()
            .for_each(draw);
        #[cfg(target_family = "wasm")]
        depths
            .chunks_mut(size as usize * ROWS)
            .enumerate()
            .for_each(draw);

        Some(Self {
            size,
            light_vp,
            texel_world_size,
            depths,
        })
    }

    /// 采样 2×2 PCF 阴影可见度（`1.0` = 完全受光，`0.0` = 完全被遮挡）。
    ///
    /// 内置斜率自适应法线偏移（Normal Bias）与深度偏移防止 Shadow Acne。
    #[inline]
    pub(crate) fn sample_visibility_pcf2x2(
        &self,
        world_pos: Vec3,
        world_normal: Vec3,
        light_dir: Vec3,
        shadow_softness: f32,
    ) -> f32 {
        let ndl = world_normal.dot(light_dir).clamp(0.0, 1.0);
        // 沿法线和光向轻微外推，有效消除倾斜自阴影条纹
        let slope = 1.0 - ndl;
        let biased_pos = world_pos
            + world_normal * (self.texel_world_size * (1.25 + 1.65 * slope))
            + light_dir * (self.texel_world_size * 0.45);
        let clip = self.light_vp * Vec4::new(biased_pos.x, biased_pos.y, biased_pos.z, 1.0);
        let u = clip.x * 0.5 + 0.5;
        let v = 0.5 - clip.y * 0.5;
        let z = clip.z;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || !(0.0..=1.0).contains(&z) {
            return 1.0;
        }

        let sf = self.size as f32;
        let s_max = (self.size - 1) as i32;
        let depth_bias = 0.0022 + 0.0038 * slope;
        let z_cmp = z - depth_bias;

        let fx = u * sf;
        let fy = v * sf;
        let rad = (shadow_softness.clamp(0.0, 3.0) * 0.75).max(0.25);
        let offsets = [(-rad, -rad), (rad, -rad), (-rad, rad), (rad, rad)];

        let mut lit = 0.0f32;
        let stride = self.size as usize;
        for (ox, oy) in offsets {
            let sx = ((fx + ox).floor() as i32).clamp(0, s_max) as usize;
            let sy = ((fy + oy).floor() as i32).clamp(0, s_max) as usize;
            let sm_z = self.depths[sy * stride + sx];
            if z_cmp <= sm_z {
                lit += 1.0;
            }
        }
        lit * 0.25
    }

    /// 商业级亚纹素双线性 3×3 高斯 PCF 阴影采样（用于 Notan 二分与 LineArt 叠加明暗，彻底消除自阴影条纹）。
    #[inline]
    pub(crate) fn sample_visibility_pcf_bilinear(
        &self,
        world_pos: Vec3,
        world_normal: Vec3,
        light_dir: Vec3,
        radius_texels: f32,
    ) -> f32 {
        let ndl = world_normal.dot(light_dir).clamp(0.0, 1.0);
        let slope = 1.0 - ndl;
        let biased_pos = world_pos
            + world_normal * (self.texel_world_size * (1.35 + 1.85 * slope))
            + light_dir * (self.texel_world_size * 0.35);
        let clip = self.light_vp * Vec4::new(biased_pos.x, biased_pos.y, biased_pos.z, 1.0);
        let u = clip.x * 0.5 + 0.5;
        let v = 0.5 - clip.y * 0.5;
        let z = clip.z;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || !(0.0..=1.0).contains(&z) {
            return 1.0;
        }

        let sf = self.size as f32;
        let s_max = (self.size - 1) as i32;
        let stride = self.size as usize;
        let z_cmp = z - (0.0014 + 0.0028 * slope);
        let fx_center = u * sf - 0.5;
        let fy_center = v * sf - 0.5;
        let step = radius_texels.clamp(0.5, 2.5);

        // 常用半径下 9 个双线性采样都在 5×5 内。整块同明暗时，归一化
        // 权重的结果必为 0 或 1，只有半影、贴图边界及大半径需要完整插值。
        let x = (fx_center - step) as usize;
        let y = (fy_center - step) as usize;
        if step <= 1.25 && x + 5 <= stride && y + 5 <= stride {
            let mut lo = Vec4::ONE;
            let mut hi = Vec4::ZERO;
            for row in y..y + 5 {
                let i = row * stride + x;
                let span = &self.depths[i..i + 5];
                let a = Vec4::from_slice(span);
                let b = Vec4::from_slice(&span[1..]);
                lo = lo.min(a.min(b));
                hi = hi.max(a.max(b));
            }
            if z_cmp <= lo.min_element() {
                return 1.0;
            }
            if z_cmp > hi.max_element() {
                return 0.0;
            }
        }

        // 3×3 双线性采样只需要三组 X 和三组 Y。保留原来的采样点、比较
        // 顺序及运算顺序，避免明暗阈值附近的像素随优化改变色阶。
        let axis = |center: f32| {
            [center - step, center, center + step].map(|pos| {
                let a = (pos.floor() as i32).clamp(0, s_max);
                let b = (a + 1).min(s_max);
                (a as usize, b as usize, (pos - a as f32).clamp(0.0, 1.0))
            })
        };
        let xs = axis(fx_center);
        let ys = axis(fy_center);
        const W: [f32; 3] = [0.25, 0.5, 0.25];
        let mut acc = 0.0;
        for ((y0, y1, ty), wy) in ys.into_iter().zip(W) {
            let top = &self.depths[y0 * stride..][..stride];
            let bot = &self.depths[y1 * stride..][..stride];
            for ((x0, x1, tx), wx) in xs.into_iter().zip(W) {
                let cmp = |v: f32| if z_cmp <= v { 1.0f32 } else { 0.0 };
                let a = cmp(top[x0]) * (1. - tx) + cmp(top[x1]) * tx;
                let b = cmp(bot[x0]) * (1. - tx) + cmp(bot[x1]) * tx;
                acc += (wx * wy) * (a * (1. - ty) + b * ty);
            }
        }
        acc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_visibility_matches_nine_independent_comparisons() {
        let map = Scene3dShadowMap {
            size: 16,
            light_vp: Mat4::IDENTITY,
            texel_world_size: 0.0,
            depths: (0..256)
                .map(|i| {
                    if i % 16 < 8 {
                        0.3
                    } else {
                        0.6 + (i / 16) as f32 * 0.015
                    }
                })
                .collect(),
        };
        // 独立按原 9 个位置计算，覆盖全明、全暗、半影、边缘钳位和大半径。
        for radius in [0.5, 1.0, 1.25, 2.5] {
            for y in [0.0, 2.125, 8.625, 12.25, 16.0] {
                for x in [0.0, 0.125, 3.75, 7.49, 8.0, 10.05, 14.75, 16.0] {
                    for z in [0.25, 0.5, 0.72, 0.92] {
                        let p = Vec3::new(x / 8.0 - 1.0, 1.0 - y / 8.0, z);
                        let actual =
                            map.sample_visibility_pcf_bilinear(p, Vec3::Z, Vec3::Z, radius);
                        let axis = |at: f32| {
                            let a = (at.floor() as i32).clamp(0, 15) as usize;
                            (a, (a + 1).min(15), (at - a as f32).clamp(0., 1.))
                        };
                        let lit = |x: usize, y: usize| {
                            if z - 0.0014 <= map.depths[y * 16 + x] {
                                1.0f32
                            } else {
                                0.0
                            }
                        };
                        let mut expected = 0.;
                        let offsets = [(-radius, 0.25), (0., 0.5), (radius, 0.25)];
                        for (dy, wy) in offsets {
                            for (dx, wx) in offsets {
                                let (x0, x1, tx) = axis((p.x * 0.5 + 0.5) * 16. - 0.5 + dx);
                                let (y0, y1, ty) = axis((0.5 - p.y * 0.5) * 16. - 0.5 + dy);
                                let line = |r| lit(x0, r) * (1. - tx) + lit(x1, r) * tx;
                                expected += wy * wx * (line(y0) * (1. - ty) + line(y1) * ty);
                            }
                        }
                        assert_eq!(actual, expected);
                    }
                }
            }
        }
    }
}
