//! PSD 内嵌 ICC Profile（Image Resource ID `1039`）到标准 sRGB 的色彩管理转换（基于 `moxcms`）。

use std::sync::Arc;

use moxcms::{
    ColorProfile, DataColorSpace, Layout, RenderingIntent, Transform8BitExecutor,
    TransformF32Executor, TransformOptions,
};

/// 针对单个 PSD 文档构建的 ICC -> sRGB 转换器。
pub(crate) enum PsdIccConverter {
    /// RGB (或 Indexed 调色板) ICC -> sRGB
    Rgb {
        transform_8: Arc<Transform8BitExecutor>,
        transform_f32: Option<Arc<TransformF32Executor>>,
    },
    /// Grayscale / Duotone ICC -> sRGB（预计算 256 项 LUT + 可选 32-bit 浮点变换）
    Gray {
        lut_8: Box<[[u8; 3]; 256]>,
        transform_f32: Option<Arc<TransformF32Executor>>,
    },
    /// CMYK ICC -> sRGB（输入为标准油墨量 0..255，即 `255 - psd_channel`）
    Cmyk {
        transform_8: Arc<Transform8BitExecutor>,
    },
    /// Lab ICC -> sRGB
    Lab {
        transform_8: Arc<Transform8BitExecutor>,
    },
}

impl PsdIccConverter {
    /// 从 `psd::Psd` 的内嵌 ICC Profile（Resource ID `1039`）构建 sRGB 转换器。
    ///
    /// - 若无 ICC Profile、格式不支持或 Profile 已是标准 sRGB（8/16-bit），返回 `None`。
    /// - 解析或创建变换失败时优雅回落为 `None`，绝不报错或 panic。
    pub(crate) fn from_psd(psd: &psd::Psd) -> Option<Self> {
        let icc_bytes = psd.icc_profile()?;
        if icc_bytes.len() < 128 {
            return None;
        }
        let src_profile = ColorProfile::new_from_slice(icc_bytes).ok()?;
        let dst_srgb = ColorProfile::new_srgb();
        let is_32bit = psd.depth() == psd::PsdDepth::ThirtyTwo;

        let options = TransformOptions {
            rendering_intent: RenderingIntent::RelativeColorimetric,
            ..TransformOptions::default()
        };

        match (psd.color_mode(), src_profile.color_space) {
            (psd::ColorMode::Rgb | psd::ColorMode::Indexed, DataColorSpace::Rgb) => {
                let transform_8 = src_profile
                    .create_transform_8bit(Layout::Rgb, &dst_srgb, Layout::Rgb, options)
                    .ok()?;

                let transform_f32 = if is_32bit {
                    src_profile
                        .create_transform_f32(Layout::Rgb, &dst_srgb, Layout::Rgb, options)
                        .ok()
                } else {
                    None
                };

                // 对非 32-bit 文档，用 9 组探针颜色检测是否已等价于标准 sRGB；
                // 若最大误差 <= 1，直接跳过以保持零舍入漂移。
                if !is_32bit && is_identity_rgb_transform(&*transform_8) {
                    return None;
                }

                Some(PsdIccConverter::Rgb {
                    transform_8,
                    transform_f32,
                })
            }
            (psd::ColorMode::Grayscale | psd::ColorMode::Duotone, DataColorSpace::Gray) => {
                let transform_8 = src_profile
                    .create_transform_8bit(Layout::Gray, &dst_srgb, Layout::Rgb, options)
                    .ok()?;
                let mut src_gray = [0u8; 256];
                for i in 0..256 {
                    src_gray[i] = i as u8;
                }
                let mut dst_rgb = [0u8; 256 * 3];
                transform_8.transform(&src_gray, &mut dst_rgb).ok()?;

                let mut lut_8 = Box::new([[0u8; 3]; 256]);
                let mut max_diff = 0i32;
                for i in 0..256 {
                    let r = dst_rgb[i * 3];
                    let g = dst_rgb[i * 3 + 1];
                    let b = dst_rgb[i * 3 + 2];
                    lut_8[i] = [r, g, b];
                    let iv = i as i32;
                    max_diff = max_diff
                        .max((r as i32 - iv).abs())
                        .max((g as i32 - iv).abs())
                        .max((b as i32 - iv).abs());
                }

                let transform_f32 = if is_32bit {
                    src_profile
                        .create_transform_f32(Layout::Gray, &dst_srgb, Layout::Rgb, options)
                        .ok()
                } else {
                    None
                };

                if !is_32bit && max_diff <= 1 {
                    return None;
                }

                Some(PsdIccConverter::Gray {
                    lut_8,
                    transform_f32,
                })
            }
            (psd::ColorMode::Cmyk, DataColorSpace::Cmyk) => {
                // CMYK 在 moxcms 中使用 Layout::Rgba（4 字节连续：C, M, Y, K）；
                // Perceptual 意图自带黑点映射，可避免无 BPC 时暗部发灰抬升。
                let cmyk_options = TransformOptions {
                    rendering_intent: RenderingIntent::Perceptual,
                    ..TransformOptions::default()
                };
                let transform_8 = src_profile
                    .create_transform_8bit(Layout::Rgba, &dst_srgb, Layout::Rgb, cmyk_options)
                    .ok()?;
                Some(PsdIccConverter::Cmyk { transform_8 })
            }
            (psd::ColorMode::Lab, DataColorSpace::Lab) => {
                let transform_8 = src_profile
                    .create_transform_8bit(Layout::Rgb, &dst_srgb, Layout::Rgb, options)
                    .ok()?;
                Some(PsdIccConverter::Lab { transform_8 })
            }
            _ => None,
        }
    }

    /// 是否支持对 32-bit 浮点通道直接执行 ICC -> sRGB 变换。
    pub(crate) fn has_f32_transform(&self) -> bool {
        match self {
            PsdIccConverter::Rgb { transform_f32, .. }
            | PsdIccConverter::Gray { transform_f32, .. } => transform_f32.is_some(),
            _ => false,
        }
    }

    /// 若当前文档为带 ICC 的灰度文档，返回预计算的 256 项 `raw_gray -> sRGB` 查表。
    pub(crate) fn gray_lut(&self) -> Option<&[[u8; 3]; 256]> {
        match self {
            PsdIccConverter::Gray { lut_8, .. } => Some(lut_8.as_ref()),
            _ => None,
        }
    }

    /// 对 RGBA8888 缓冲区执行原地 ICC -> sRGB 转换（保持 Alpha 通道不变）。
    /// 仅对 `Rgb` / `Gray` 模式生效。
    pub(crate) fn convert_rgba_in_place(&self, rgba: &mut [u8]) {
        let pixel_count = rgba.len() / 4;
        if pixel_count == 0 {
            return;
        }
        match self {
            PsdIccConverter::Rgb { transform_8, .. } => {
                let mut src_rgb = Vec::with_capacity(pixel_count * 3);
                for px in rgba.chunks_exact(4) {
                    src_rgb.push(px[0]);
                    src_rgb.push(px[1]);
                    src_rgb.push(px[2]);
                }
                let mut dst_rgb = vec![0u8; pixel_count * 3];
                if transform_8.transform(&src_rgb, &mut dst_rgb).is_ok() {
                    for (px, out) in rgba.chunks_exact_mut(4).zip(dst_rgb.chunks_exact(3)) {
                        px[0] = out[0];
                        px[1] = out[1];
                        px[2] = out[2];
                    }
                }
            }
            PsdIccConverter::Gray { lut_8, .. } => {
                for px in rgba.chunks_exact_mut(4) {
                    let mapped = lut_8[px[0] as usize];
                    px[0] = mapped[0];
                    px[1] = mapped[1];
                    px[2] = mapped[2];
                }
            }
            PsdIccConverter::Cmyk { .. } | PsdIccConverter::Lab { .. } => {}
        }
    }

    /// 对 ARGB32 缓冲区执行原地 ICC -> sRGB 转换（保持 Alpha 通道不变）。
    pub(crate) fn convert_argb_in_place(&self, argb: &mut [u32]) {
        let pixel_count = argb.len();
        if pixel_count == 0 {
            return;
        }
        match self {
            PsdIccConverter::Rgb { transform_8, .. } => {
                let mut src_rgb = Vec::with_capacity(pixel_count * 3);
                for &px in argb.iter() {
                    src_rgb.push(((px >> 16) & 0xff) as u8);
                    src_rgb.push(((px >> 8) & 0xff) as u8);
                    src_rgb.push((px & 0xff) as u8);
                }
                let mut dst_rgb = vec![0u8; pixel_count * 3];
                if transform_8.transform(&src_rgb, &mut dst_rgb).is_ok() {
                    for (px, out) in argb.iter_mut().zip(dst_rgb.chunks_exact(3)) {
                        let a = *px & 0xFF00_0000;
                        *px = a
                            | ((out[0] as u32) << 16)
                            | ((out[1] as u32) << 8)
                            | (out[2] as u32);
                    }
                }
            }
            PsdIccConverter::Gray { lut_8, .. } => {
                for px in argb.iter_mut() {
                    let a = *px & 0xFF00_0000;
                    let g_idx = ((*px >> 16) & 0xff) as usize;
                    let mapped = lut_8[g_idx];
                    *px = a
                        | ((mapped[0] as u32) << 16)
                        | ((mapped[1] as u32) << 8)
                        | (mapped[2] as u32);
                }
            }
            PsdIccConverter::Cmyk { .. } | PsdIccConverter::Lab { .. } => {}
        }
    }

    /// 批量将标准油墨量 CMYK8 (`[C, M, Y, K, ...]`, `0=0% ink, 255=100% ink`) 转换为 sRGB `[R, G, B, ...]`.
    pub(crate) fn convert_cmyk_ink_to_rgb(&self, cmyk_ink: &[u8]) -> Option<Vec<u8>> {
        let PsdIccConverter::Cmyk { transform_8 } = self else {
            return None;
        };
        let pixel_count = cmyk_ink.len() / 4;
        let mut dst_rgb = vec![0u8; pixel_count * 3];
        transform_8.transform(cmyk_ink, &mut dst_rgb).ok()?;
        Some(dst_rgb)
    }

    /// 批量将 8-bit Lab (`[L, a, b, ...]`) 转换为 sRGB `[R, G, B, ...]`.
    pub(crate) fn convert_lab_u8_to_rgb(&self, lab: &[u8]) -> Option<Vec<u8>> {
        let PsdIccConverter::Lab { transform_8 } = self else {
            return None;
        };
        let pixel_count = lab.len() / 3;
        let mut dst_rgb = vec![0u8; pixel_count * 3];
        transform_8.transform(lab, &mut dst_rgb).ok()?;
        Some(dst_rgb)
    }

    /// 批量将 32-bit 浮点 RGB (`0.0..=1.0`) 通过 ICC 转换为 sRGB 8-bit `[R, G, B, ...]`.
    pub(crate) fn convert_f32_rgb_to_srgb_u8(&self, src_rgb_f32: &[f32]) -> Option<Vec<u8>> {
        let PsdIccConverter::Rgb {
            transform_f32: Some(t),
            ..
        } = self
        else {
            return None;
        };
        let mut dst_f32 = vec![0.0f32; src_rgb_f32.len()];
        t.transform(src_rgb_f32, &mut dst_f32).ok()?;
        Some(
            dst_f32
                .into_iter()
                .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
                .collect(),
        )
    }

    /// 批量将 32-bit 浮点 Gray (`0.0..=1.0`) 通过 ICC 转换为 sRGB 8-bit `[R, G, B, ...]`.
    pub(crate) fn convert_f32_gray_to_srgb_u8(&self, src_gray_f32: &[f32]) -> Option<Vec<u8>> {
        let PsdIccConverter::Gray {
            transform_f32: Some(t),
            ..
        } = self
        else {
            return None;
        };
        let mut dst_f32 = vec![0.0f32; src_gray_f32.len() * 3];
        t.transform(src_gray_f32, &mut dst_f32).ok()?;
        Some(
            dst_f32
                .into_iter()
                .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
                .collect(),
        )
    }
}

fn is_identity_rgb_transform(transform: &Transform8BitExecutor) -> bool {
    const PROBES: [u8; 27] = [
        0, 0, 0, // black
        255, 255, 255, // white
        128, 128, 128, // mid gray
        255, 0, 0, // red
        0, 255, 0, // green
        0, 0, 255, // blue
        64, 128, 192, // sky
        220, 140, 40, // warm orange
        32, 200, 110, // emerald
    ];
    let mut out = [0u8; 27];
    if transform.transform(&PROBES, &mut out).is_err() {
        return true;
    }
    for (&a, &b) in PROBES.iter().zip(out.iter()) {
        if (a as i32 - b as i32).abs() > 1 {
            return false;
        }
    }
    true
}
