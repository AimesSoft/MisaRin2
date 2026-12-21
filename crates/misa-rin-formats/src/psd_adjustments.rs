//! Photoshop 调整图层像素级渲染引擎（支持 RGB / Grayscale / CMYK 语义与预计算 LUT 加速）。

use psd::{AdjustmentLayerData, ColorMode, CurveChannelData, GradientColorStop, HueSatRange};

/// 预计算后的调整图层求值器（对单通道/分通道调整预生成 256 项 LUT，逐像素 O(1)）。
pub(crate) enum PreparedAdjustment<'a> {
    /// RGB / Grayscale 独立三通道 LUT `[lut_r, lut_g, lut_b]`
    RgbLut([[u8; 256]; 3]),
    /// CMYK 四通道 LUT `[lut_c, lut_m, lut_y, lut_k]`（作用于 PSD 原始反相通道值 `0..=255`）
    CmykLut([[u8; 256]; 4]),
    /// 阈值（按灰度/亮度比较）
    Threshold { level: u8, is_grayscale: bool },
    /// 梯度映射（预计算 256 项灰度 -> RGB 查表）
    GradientMapLut([[u8; 3]; 256]),
    /// 需多通道耦合计算的调整类型（Hue/Sat, ColorBalance, B&W, ChannelMixer, PhotoFilter, Vibrance, SelectiveColor）
    Dynamic(&'a AdjustmentLayerData),
}

impl<'a> PreparedAdjustment<'a> {
    pub(crate) fn prepare(
        adj: &'a AdjustmentLayerData,
        color_mode: ColorMode,
        gray_icc_lut: Option<&[[u8; 3]; 256]>,
    ) -> Self {
        let is_gray = matches!(color_mode, ColorMode::Grayscale | ColorMode::Duotone);
        let is_cmyk = color_mode == ColorMode::Cmyk;

        match adj {
            AdjustmentLayerData::Invert => {
                let mut lut = [0u8; 256];
                for i in 0..256 {
                    lut[i] = (255 - i) as u8;
                }
                if is_cmyk {
                    PreparedAdjustment::CmykLut([lut, lut, lut, lut])
                } else {
                    PreparedAdjustment::RgbLut([lut, lut, lut])
                }
            }
            AdjustmentLayerData::Threshold { level } => PreparedAdjustment::Threshold {
                level: (*level).clamp(1, 255) as u8,
                is_grayscale: is_gray,
            },
            AdjustmentLayerData::Posterize { levels } => {
                let lut = build_posterize_lut(*levels);
                if is_cmyk {
                    PreparedAdjustment::CmykLut([lut, lut, lut, lut])
                } else {
                    PreparedAdjustment::RgbLut([lut, lut, lut])
                }
            }
            AdjustmentLayerData::BrightnessContrast {
                brightness,
                contrast,
                mean,
                use_legacy,
                ..
            } => {
                let lut = build_brightness_contrast_lut(*brightness, *contrast, *mean, *use_legacy);
                if is_cmyk {
                    // CMYK 通道值在 PSD 中为反相（255 = 0% 油墨/最亮，0 = 100% 油墨/最暗），
                    // 直接与亮度方向一致！
                    PreparedAdjustment::CmykLut([lut, lut, lut, lut])
                } else {
                    PreparedAdjustment::RgbLut([lut, lut, lut])
                }
            }
            AdjustmentLayerData::Exposure {
                exposure,
                offset,
                gamma,
            } => {
                let lut = build_exposure_lut(*exposure, *offset, *gamma, is_gray, gray_icc_lut);
                if is_cmyk {
                    PreparedAdjustment::CmykLut([lut, lut, lut, lut])
                } else {
                    PreparedAdjustment::RgbLut([lut, lut, lut])
                }
            }
            AdjustmentLayerData::Levels { records } => {
                let master_lut = records
                    .first()
                    .map(build_levels_record_lut)
                    .unwrap_or_else(identity_lut);
                if is_cmyk {
                    let c_lut = compose_luts(
                        &records
                            .get(1)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    let m_lut = compose_luts(
                        &records
                            .get(2)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    let y_lut = compose_luts(
                        &records
                            .get(3)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    let k_lut = compose_luts(
                        &records
                            .get(4)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    PreparedAdjustment::CmykLut([c_lut, m_lut, y_lut, k_lut])
                } else if is_gray {
                    // Photoshop Grayscale Levels 将灰度记录放在 record[1]，record[0] 为恒等或叠加
                    let g_rec = records
                        .get(1)
                        .map(build_levels_record_lut)
                        .unwrap_or_else(identity_lut);
                    let lut = compose_luts(&g_rec, &master_lut);
                    PreparedAdjustment::RgbLut([lut, lut, lut])
                } else {
                    let r_lut = compose_luts(
                        &records
                            .get(1)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    let g_lut = compose_luts(
                        &records
                            .get(2)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    let b_lut = compose_luts(
                        &records
                            .get(3)
                            .map(build_levels_record_lut)
                            .unwrap_or_else(identity_lut),
                        &master_lut,
                    );
                    PreparedAdjustment::RgbLut([r_lut, g_lut, b_lut])
                }
            }
            AdjustmentLayerData::Curves { channels, .. } => {
                let mut ch_luts: [Option<[u8; 256]>; 5] = [None, None, None, None, None];
                for ch in channels {
                    let idx = ch.channel_index as usize;
                    if idx < ch_luts.len() {
                        ch_luts[idx] = Some(build_curve_lut(&ch.data));
                    }
                }
                let master = ch_luts[0].unwrap_or_else(identity_lut);
                if is_cmyk {
                    let c_lut = compose_luts(&ch_luts[1].unwrap_or_else(identity_lut), &master);
                    let m_lut = compose_luts(&ch_luts[2].unwrap_or_else(identity_lut), &master);
                    let y_lut = compose_luts(&ch_luts[3].unwrap_or_else(identity_lut), &master);
                    let k_lut = compose_luts(&ch_luts[4].unwrap_or_else(identity_lut), &master);
                    PreparedAdjustment::CmykLut([c_lut, m_lut, y_lut, k_lut])
                } else if is_gray {
                    let g_lut = compose_luts(&ch_luts[1].unwrap_or_else(identity_lut), &master);
                    PreparedAdjustment::RgbLut([g_lut, g_lut, g_lut])
                } else {
                    let r_lut = compose_luts(&ch_luts[1].unwrap_or_else(identity_lut), &master);
                    let g_lut = compose_luts(&ch_luts[2].unwrap_or_else(identity_lut), &master);
                    let b_lut = compose_luts(&ch_luts[3].unwrap_or_else(identity_lut), &master);
                    PreparedAdjustment::RgbLut([r_lut, g_lut, b_lut])
                }
            }
            AdjustmentLayerData::GradientMap {
                reverse,
                color_stops,
                ..
            } => {
                let mut lut = [[0u8; 3]; 256];
                for i in 0..256 {
                    let mut t = i as f64 / 255.0;
                    if *reverse {
                        t = 1.0 - t;
                    }
                    lut[i] = sample_gradient_color_stops(color_stops, t);
                }
                PreparedAdjustment::GradientMapLut(lut)
            }
            _ => PreparedAdjustment::Dynamic(adj),
        }
    }

    /// 对 RGB / Grayscale 像素执行调整。
    #[inline]
    pub(crate) fn apply_rgb(&self, r: u8, g: u8, b: u8) -> (u8, u8, u8) {
        match self {
            PreparedAdjustment::RgbLut([lr, lg, lb]) => {
                (lr[r as usize], lg[g as usize], lb[b as usize])
            }
            PreparedAdjustment::CmykLut([lc, lm, ly, _]) => {
                (lc[r as usize], lm[g as usize], ly[b as usize])
            }
            PreparedAdjustment::Threshold {
                level,
                is_grayscale,
            } => {
                let lum = if *is_grayscale {
                    r
                } else {
                    // Photoshop RGB Threshold 灰度加权 (Rec.601 / NTSC)
                    ((0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64).round() as u32)
                        .min(255) as u8
                };
                if lum >= *level {
                    (255, 255, 255)
                } else {
                    (0, 0, 0)
                }
            }
            PreparedAdjustment::GradientMapLut(lut) => {
                let lum = ((0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64).round()
                    as usize)
                    .min(255);
                let c = lut[lum];
                (c[0], c[1], c[2])
            }
            PreparedAdjustment::Dynamic(adj) => apply_dynamic_rgb(adj, r, g, b),
        }
    }

    /// 对原生 CMYK PSD 通道值（`0 = 100% ink`, `255 = 0% ink`）执行调整。
    #[inline]
    pub(crate) fn apply_cmyk_psd(&self, c: u8, m: u8, y: u8, k: u8) -> (u8, u8, u8, u8) {
        match self {
            PreparedAdjustment::CmykLut([lc, lm, ly, lk]) => (
                lc[c as usize],
                lm[m as usize],
                ly[y as usize],
                lk[k as usize],
            ),
            PreparedAdjustment::Threshold { level, .. } => {
                // CMYK 近似亮度：先算 (1-ink_c)*(1-ink_k) -> Rec.601 灰度，与阈值比较；
                // Photoshop CMYK Threshold 输出纯白 (0% 油墨: 255,255,255,255) 或纯 K 黑 (100% K: 255,255,255,0)。
                let kf = k as f64 / 255.0;
                let r = c as f64 * kf;
                let g = m as f64 * kf;
                let b = y as f64 * kf;
                let lum = (0.299 * r + 0.587 * g + 0.114 * b)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                if lum >= *level {
                    (255, 255, 255, 255)
                } else {
                    (255, 255, 255, 0)
                }
            }
            _ => {
                // 其他以 RGB 定义的调整：临时转为 RGB 调整后再映射回 CMYK
                let kf = k as f64 / 255.0;
                let r = (c as f64 * kf).round().clamp(0.0, 255.0) as u8;
                let g = (m as f64 * kf).round().clamp(0.0, 255.0) as u8;
                let b = (y as f64 * kf).round().clamp(0.0, 255.0) as u8;
                let (nr, ng, nb) = self.apply_rgb(r, g, b);
                rgb_to_cmyk_psd(nr, ng, nb)
            }
        }
    }
}

#[inline]
fn rgb_to_cmyk_psd(r: u8, g: u8, b: u8) -> (u8, u8, u8, u8) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max_c = rf.max(gf).max(bf);
    if max_c <= 1e-6 {
        return (255, 255, 255, 0);
    }
    let c_psd = (rf / max_c * 255.0).round().clamp(0.0, 255.0) as u8;
    let m_psd = (gf / max_c * 255.0).round().clamp(0.0, 255.0) as u8;
    let y_psd = (bf / max_c * 255.0).round().clamp(0.0, 255.0) as u8;
    let k_psd = (max_c * 255.0).round().clamp(0.0, 255.0) as u8;
    (c_psd, m_psd, y_psd, k_psd)
}

#[inline]
fn identity_lut() -> [u8; 256] {
    let mut lut = [0u8; 256];
    for i in 0..256 {
        lut[i] = i as u8;
    }
    lut
}

#[inline]
fn compose_luts(first: &[u8; 256], second: &[u8; 256]) -> [u8; 256] {
    let mut out = [0u8; 256];
    for i in 0..256 {
        out[i] = second[first[i] as usize];
    }
    out
}

fn build_posterize_lut(levels: u16) -> [u8; 256] {
    let l = (levels as u32).clamp(2, 255);
    let mut lut = [0u8; 256];
    for i in 0..256u32 {
        let bucket = (i * l) / 256;
        let val = (bucket * 255 + (l - 1) / 2) / (l - 1);
        lut[i as usize] = val.min(255) as u8;
    }
    lut
}

fn build_brightness_contrast_lut(
    brightness: i16,
    contrast: i16,
    mean: i16,
    use_legacy: bool,
) -> [u8; 256] {
    let mut lut = [0u8; 256];
    if use_legacy {
        // Photoshop Legacy Brightness/Contrast：
        // Brightness ∈ [-100..100] 线性平移（每 1 单位 ≈ 1/100 满量程？实际 Photoshop Legacy 为 brightness / 255 * 255 = brightness/100 * 100，
        // 即 brightness=100 抬升 +100/255 ≈ 0.392，contrast 按斜率围绕中点 127.5 缩放）
        let b_shift = brightness as f64 / 255.0;
        let c = (contrast as f64).clamp(-100.0, 100.0) / 100.0;
        let slope = if c >= 0.0 {
            if c >= 0.999 { 1000.0 } else { 1.0 / (1.0 - c) }
        } else {
            1.0 + c
        };
        let pivot = (mean as f64 / 255.0).clamp(0.0, 1.0);
        for i in 0..256 {
            let x = i as f64 / 255.0;
            let mut y = x + b_shift;
            y = (y - pivot) * slope + pivot;
            lut[i] = (y.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    } else {
        // Photoshop Modern Brightness/Contrast (CS3+ / CgEd):
        // - Brightness ∈ [-150..150]: 固定黑/白端点的幂曲线 `1 - (1 - x)^(2^(B/80))`
        // - Contrast ∈ [-50..100]: 固定黑/白端点的正弦 S 曲线 `v - (C/100) * 0.115 * sin(2πv)`
        let p = 2.0_f64.powf((brightness as f64).clamp(-150.0, 150.0) / 80.0);
        let c = (contrast as f64).clamp(-50.0, 100.0) / 100.0;

        for i in 0..256 {
            let x = i as f64 / 255.0;
            let mut y = 1.0 - (1.0 - x).powf(p);
            if c.abs() > 1e-6 {
                y = (y - c * 0.115 * (std::f64::consts::TAU * y).sin()).clamp(0.0, 1.0);
            }
            lut[i] = (y.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    lut
}

fn build_exposure_lut(
    exposure: f32,
    offset: f32,
    gamma: f32,
    is_grayscale: bool,
    gray_icc_lut: Option<&[[u8; 3]; 256]>,
) -> [u8; 256] {
    let mut lut = [0u8; 256];
    let mult = 2.0_f64.powf(exposure as f64);
    let off = offset as f64;
    let inv_gamma = 1.0 / (gamma as f64).max(0.01);

    // 若灰度文档带有内嵌 ICC（如 Dot Gain 20%），构造单调反向映射 `srgb -> raw_gray`，
    // 使 Exposure 在真实 ICC 线性光空间中计算后再映射回文档灰度空间。
    let gray_srgb_vals: Option<[f64; 256]> = if is_grayscale {
        gray_icc_lut.map(|gl| {
            let mut arr = [0.0f64; 256];
            for i in 0..256 {
                arr[i] = gl[i][0] as f64 / 255.0;
            }
            arr
        })
    } else {
        None
    };

    for i in 0..256 {
        let s = match gray_srgb_vals {
            Some(ref arr) => arr[i],
            None => i as f64 / 255.0,
        };
        // Photoshop 8/16-bit Exposure：
        // - 带内嵌 ICC 的灰度文档：gray_srgb_vals 已由 ICC 转入标准 sRGB，需用精确 sRGB TRC 往返线性光；
        // - RGB 文档：Photoshop Exposure 在纯 Gamma 2.2 空间计算（无 sRGB 12.92 暗部折角）。
        let (lin, out_srgb) = if is_grayscale {
            let lin = srgb_to_linear_f64(s);
            let adjusted = (lin * mult + off).max(0.0).powf(inv_gamma);
            (lin, linear_to_srgb_f64(adjusted).clamp(0.0, 1.0))
        } else {
            let lin = s.clamp(0.0, 1.0).powf(2.2);
            let adjusted = (lin * mult + off).max(0.0).powf(inv_gamma);
            (lin, adjusted.clamp(0.0, 1.0).powf(1.0 / 2.2))
        };
        let _ = lin;

        if let Some(ref arr) = gray_srgb_vals {
            // 在单调递增表 arr[0..256] 中反查最接近 out_srgb 的原始灰度索引
            let mut best_idx = 0usize;
            let mut best_dist = (arr[0] - out_srgb).abs();
            for j in 1..256 {
                let d = (arr[j] - out_srgb).abs();
                if d < best_dist {
                    best_dist = d;
                    best_idx = j;
                }
            }
            lut[i] = best_idx as u8;
        } else {
            lut[i] = (out_srgb * 255.0).round() as u8;
        }
    }
    lut
}

fn build_levels_record_lut(rec: &psd::LevelsChannelRecord) -> [u8; 256] {
    let in_lo = (rec.in_floor as f64).clamp(0.0, 255.0);
    let in_hi = (rec.in_ceil as f64).clamp(0.0, 255.0);
    let out_lo = (rec.out_floor as f64).clamp(0.0, 255.0);
    let out_hi = (rec.out_ceil as f64).clamp(0.0, 255.0);
    let gamma = (rec.gamma as f64 / 100.0).clamp(0.01, 10.0);
    let inv_gamma = 1.0 / gamma;
    let span = (in_hi - in_lo).max(1.0);

    let mut lut = [0u8; 256];
    for i in 0..256 {
        let t = ((i as f64 - in_lo) / span).clamp(0.0, 1.0);
        let g = t.powf(inv_gamma);
        let out = out_lo + g * (out_hi - out_lo);
        lut[i] = out.round().clamp(0.0, 255.0) as u8;
    }
    lut
}

fn build_curve_lut(data: &CurveChannelData) -> [u8; 256] {
    match data {
        CurveChannelData::Lut(lut) => *lut,
        CurveChannelData::Points(raw_pts) => {
            if raw_pts.is_empty() {
                return identity_lut();
            }
            let mut pts: Vec<(f64, f64)> = raw_pts
                .iter()
                .map(|&(x, y)| {
                    (
                        (x as f64 / 255.0).clamp(0.0, 1.0),
                        (y as f64 / 255.0).clamp(0.0, 1.0),
                    )
                })
                .collect();
            pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            // 去除重复的 x 节点（保留最后一个，防止除零）
            let mut dedup: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
            for p in pts {
                if let Some(last) = dedup.last_mut() {
                    if (p.0 - last.0).abs() < 1e-6 {
                        last.1 = p.1;
                        continue;
                    }
                }
                dedup.push(p);
            }
            let mut lut = [0u8; 256];
            for i in 0..256 {
                let x = i as f64 / 255.0;
                let y = eval_natural_cubic_spline(&dedup, x);
                lut[i] = (y.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            lut
        }
    }
}

/// Photoshop 风格的自然三次样条插值（端点二阶导数为 0，区间外平坦钳制）。
fn eval_natural_cubic_spline(pts: &[(f64, f64)], x: f64) -> f64 {
    let n = pts.len();
    if n == 0 {
        return x;
    }
    if n == 1 || x <= pts[0].0 {
        return pts[0].1;
    }
    if x >= pts[n - 1].0 {
        return pts[n - 1].1;
    }
    if n == 2 {
        let t = (x - pts[0].0) / (pts[1].0 - pts[0].0).max(1e-9);
        return pts[0].1 + t * (pts[1].1 - pts[0].1);
    }

    // 求解三对角方程得到各节点二阶导数 y2
    let mut h = vec![0.0f64; n - 1];
    for i in 0..n - 1 {
        h[i] = (pts[i + 1].0 - pts[i].0).max(1e-9);
    }

    let mut u = vec![0.0f64; n - 1];
    let mut y2 = vec![0.0f64; n];
    for i in 1..n - 1 {
        let sig = h[i - 1] / (h[i - 1] + h[i]);
        let p = sig * y2[i - 1] + 2.0;
        y2[i] = (sig - 1.0) / p;
        let dy = (pts[i + 1].1 - pts[i].1) / h[i] - (pts[i].1 - pts[i - 1].1) / h[i - 1];
        u[i] = (6.0 * dy / (h[i - 1] + h[i]) - sig * u[i - 1]) / p;
    }
    for k in (0..n - 1).rev() {
        y2[k] = y2[k] * y2[k + 1] + u[k];
    }

    // 查找区间
    let mut lo = 0usize;
    let mut hi = n - 1;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if pts[mid].0 > x {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let dx = (pts[hi].0 - pts[lo].0).max(1e-9);
    let a = (pts[hi].0 - x) / dx;
    let b = (x - pts[lo].0) / dx;
    a * pts[lo].1
        + b * pts[hi].1
        + ((a * a * a - a) * y2[lo] + (b * b * b - b) * y2[hi]) * (dx * dx) / 6.0
}

#[inline]
fn srgb_to_linear_f64(s: f64) -> f64 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb_f64(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        return 0.0;
    }
    if v >= 1.0 {
        return 1.0;
    }
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn sample_gradient_color_stops(stops: &[GradientColorStop], t: f64) -> [u8; 3] {
    if stops.is_empty() {
        let v = (t.clamp(0.0, 1.0) * 255.0).round() as u8;
        return [v, v, v];
    }
    if stops.len() == 1 || t <= stops[0].location {
        return stops[0].color;
    }
    let last = &stops[stops.len() - 1];
    if t >= last.location {
        return last.color;
    }
    for win in stops.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if t <= b.location {
            let span = (b.location - a.location).max(1e-6);
            let local_t = ((t - a.location) / span).clamp(0.0, 1.0);
            let m = (a.midpoint / 100.0).clamp(0.05, 0.95);
            let w = if (m - 0.5).abs() < 1e-4 {
                local_t
            } else if local_t <= m {
                0.5 * (local_t / m)
            } else {
                0.5 + 0.5 * ((local_t - m) / (1.0 - m))
            };
            return [
                (a.color[0] as f64 * (1.0 - w) + b.color[0] as f64 * w)
                    .round()
                    .clamp(0.0, 255.0) as u8,
                (a.color[1] as f64 * (1.0 - w) + b.color[1] as f64 * w)
                    .round()
                    .clamp(0.0, 255.0) as u8,
                (a.color[2] as f64 * (1.0 - w) + b.color[2] as f64 * w)
                    .round()
                    .clamp(0.0, 255.0) as u8,
            ];
        }
    }
    last.color
}

fn apply_dynamic_rgb(adj: &AdjustmentLayerData, r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;

    let (nr, ng, nb) = match adj {
        AdjustmentLayerData::HueSaturation {
            colorize,
            colorization,
            master,
            ranges,
        } => apply_hue_saturation(rf, gf, bf, *colorize, *colorization, *master, ranges),
        AdjustmentLayerData::ColorBalance {
            shadows,
            midtones,
            highlights,
            preserve_luminosity,
        } => apply_color_balance(
            rf,
            gf,
            bf,
            *shadows,
            *midtones,
            *highlights,
            *preserve_luminosity,
        ),
        AdjustmentLayerData::BlackAndWhite {
            reds,
            yellows,
            greens,
            cyans,
            blues,
            magentas,
            use_tint,
            tint_color,
        } => apply_black_and_white(
            rf,
            gf,
            bf,
            *reds,
            *yellows,
            *greens,
            *cyans,
            *blues,
            *magentas,
            *use_tint,
            *tint_color,
        ),
        AdjustmentLayerData::ChannelMixer {
            monochrome,
            channels,
        } => apply_channel_mixer(rf, gf, bf, *monochrome, channels),
        AdjustmentLayerData::PhotoFilter {
            color,
            density,
            preserve_luminosity,
        } => apply_photo_filter(rf, gf, bf, *color, *density, *preserve_luminosity),
        AdjustmentLayerData::Vibrance {
            vibrance,
            saturation,
        } => apply_vibrance(rf, gf, bf, *vibrance, *saturation),
        AdjustmentLayerData::SelectiveColor {
            absolute,
            corrections,
        } => apply_selective_color(rf, gf, bf, *absolute, corrections),
        _ => (rf, gf, bf),
    };

    (
        (nr.clamp(0.0, 1.0) * 255.0).round() as u8,
        (ng.clamp(0.0, 1.0) * 255.0).round() as u8,
        (nb.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

#[inline]
fn rgb_to_hsl(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let l = 0.5 * (max_c + min_c);
    let d = max_c - min_c;
    if d <= 1e-7 {
        return (0.0, 0.0, l);
    }
    let s = if l < 0.5 {
        d / (max_c + min_c)
    } else {
        d / (2.0 - max_c - min_c).max(1e-7)
    };
    let mut h = if (max_c - r).abs() <= 1e-9 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max_c - g).abs() <= 1e-9 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h = (h * 60.0).rem_euclid(360.0);
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

#[inline]
fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s <= 1e-7 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hk = h.rem_euclid(360.0) / 360.0;
    let hue_to_rgb = |mut t: f64| -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        hue_to_rgb(hk + 1.0 / 3.0),
        hue_to_rgb(hk),
        hue_to_rgb(hk - 1.0 / 3.0),
    )
}

/// 计算像素色相 `h`（0..360）落在 Photoshop `hue2` 梯形色彩范围 `[r0, r1, r2, r3]` 内的权重 `0..=1`。
fn hue_range_weight(h: f64, r: [i16; 4]) -> f64 {
    let a = (r[0] as f64).rem_euclid(360.0);
    let b = (r[1] as f64).rem_euclid(360.0);
    let c = (r[2] as f64).rem_euclid(360.0);
    let d = (r[3] as f64).rem_euclid(360.0);

    // 将 4 个边界展开为单调递增角度（处理跨越 360°/0° 的红色区间如 [315, 345, 15, 45]）
    let mut b_u = b;
    while b_u < a {
        b_u += 360.0;
    }
    let mut c_u = c;
    while c_u < b_u {
        c_u += 360.0;
    }
    let mut d_u = d;
    while d_u < c_u {
        d_u += 360.0;
    }

    let mut hu = h;
    if hu < a {
        hu += 360.0;
    }
    if hu < a || hu > d_u {
        // 尝试 +360
        let hu2 = h + 360.0;
        if hu2 >= a && hu2 <= d_u {
            hu = hu2;
        } else {
            return 0.0;
        }
    }

    if hu >= b_u && hu <= c_u {
        1.0
    } else if hu < b_u {
        let span = b_u - a;
        if span <= 1e-6 {
            1.0
        } else {
            ((hu - a) / span).clamp(0.0, 1.0)
        }
    } else {
        let span = d_u - c_u;
        if span <= 1e-6 {
            1.0
        } else {
            ((d_u - hu) / span).clamp(0.0, 1.0)
        }
    }
}

fn apply_photoshop_lightness_rgb(r: f64, g: f64, b: f64, light: f64) -> (f64, f64, f64) {
    if light > 0.0 {
        let t = light.clamp(0.0, 1.0);
        (r + (1.0 - r) * t, g + (1.0 - g) * t, b + (1.0 - b) * t)
    } else if light < 0.0 {
        let t = (1.0 + light).clamp(0.0, 1.0);
        (r * t, g * t, b * t)
    } else {
        (r, g, b)
    }
}

fn hue_sat_delta_multiplier(sat_pct: i16) -> f64 {
    let ds = (sat_pct as f64 / 100.0).clamp(-1.0, 1.0);
    if ds >= 0.0 {
        if ds >= 0.999 { 1e6 } else { ds / (1.0 - ds) }
    } else {
        ds
    }
}

fn apply_hue_saturation(
    r: f64,
    g: f64,
    b: f64,
    colorize: bool,
    colorization: [i16; 3],
    master: [i16; 3],
    ranges: &[HueSatRange],
) -> (f64, f64, f64) {
    if colorize {
        // Photoshop Hue/Saturation Colorize:
        // hue2 中 colorization[0] 若为负数按 +360 折返至 [0, 360)
        let target_h = (colorization[0] as f64).rem_euclid(360.0);
        let target_s = (colorization[1] as f64 / 100.0).clamp(0.0, 1.0);
        let light_shift = (colorization[2] as f64 / 100.0).clamp(-1.0, 1.0);
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let mut l = 0.5 * (max_c + min_c);
        if light_shift > 0.0 {
            l = l + (1.0 - l) * light_shift;
        } else if light_shift < 0.0 {
            l = l * (1.0 + light_shift);
        }
        return hsl_to_rgb(target_h, target_s, l);
    }

    // 1. 基于原始 RGB 色相累加 6 个局部色彩范围的色相偏移、饱和度乘子增量与局部明度
    let (h0, _, s0) = rgb_to_hsl(r, g, b);
    let mut range_dh = 0.0f64;
    let mut range_dm = 0.0f64;
    let mut range_dl = 0.0f64;
    if s0 > 1e-6 {
        for rng in ranges {
            if rng.hue == 0 && rng.saturation == 0 && rng.lightness == 0 {
                continue;
            }
            let w = hue_range_weight(h0, rng.range);
            if w > 0.0 {
                range_dh += w * rng.hue as f64;
                // Photoshop 重叠色彩范围对饱和度累加的是每段乘子增量：
                // 正值贡献 `w * (s / (1 - s))`，负值贡献 `w * s`
                range_dm += w * hue_sat_delta_multiplier(rng.saturation);
                range_dl += w * (rng.lightness as f64 / 100.0);
            }
        }
    }

    // 2. 先施加 Master 明度调整（向白/黑线性混合），再施加局部色彩范围明度（向 max/min 推进），
    //    确保后续饱和度提升在调整后的新明度 L 上展开（与 Photoshop 一致）。
    let master_dl = (master[2] as f64 / 100.0).clamp(-1.0, 1.0);
    let (mut nr, mut ng, mut nb) = if master_dl.abs() > 1e-6 {
        apply_photoshop_lightness_rgb(r, g, b, master_dl)
    } else {
        (r, g, b)
    };

    if range_dl > 1e-6 {
        let t = range_dl.clamp(0.0, 1.0);
        let mx = nr.max(ng).max(nb);
        nr += (mx - nr) * t;
        ng += (mx - ng) * t;
        nb += (mx - nb) * t;
    } else if range_dl < -1e-6 {
        let t = (-range_dl).clamp(0.0, 1.0);
        let mn = nr.min(ng).min(nb);
        nr += (mn - nr) * t;
        ng += (mn - ng) * t;
        nb += (mn - nb) * t;
    }

    // 3. 在新 RGB 的 HSL 上依次施加 Master 饱和度乘子 -> 局部色彩范围饱和度乘子，以及总色相偏移
    let (_, mut s, l) = rgb_to_hsl(nr, ng, nb);
    let h = (h0 + master[0] as f64 + range_dh).rem_euclid(360.0);
    if master[1] != 0 {
        let m_mult = (1.0 + hue_sat_delta_multiplier(master[1])).max(0.0);
        s = (s * m_mult).clamp(0.0, 1.0);
    }
    if range_dm.abs() > 1e-9 {
        let r_mult = (1.0 + range_dm).max(0.0);
        s = (s * r_mult).clamp(0.0, 1.0);
    }

    hsl_to_rgb(h, s, l)
}

fn apply_color_balance(
    r: f64,
    g: f64,
    b: f64,
    shadows: [i16; 3],
    midtones: [i16; 3],
    highlights: [i16; 3],
    preserve_luminosity: bool,
) -> (f64, f64, f64) {
    let (_, _, orig_l) = rgb_to_hsl(r, g, b);
    let a = 0.25;
    let b_param = 0.333;
    let scale = 0.7;

    let transfer = |v: f64, idx: usize| -> f64 {
        let sw = ((v - b_param) / -a + 0.5).clamp(0.0, 1.0) * scale;
        let mw = ((v - b_param) / a + 0.5).clamp(0.0, 1.0)
            * ((v + b_param - 1.0) / -a + 0.5).clamp(0.0, 1.0)
            * scale;
        let hw = ((v + b_param - 1.0) / a + 0.5).clamp(0.0, 1.0) * scale;
        let delta = (shadows[idx] as f64 / 100.0) * sw
            + (midtones[idx] as f64 / 100.0) * mw
            + (highlights[idx] as f64 / 100.0) * hw;
        (v + delta).clamp(0.0, 1.0)
    };

    let nr = transfer(r, 0);
    let ng = transfer(g, 1);
    let nb = transfer(b, 2);

    if preserve_luminosity {
        let (nh, ns, _) = rgb_to_hsl(nr, ng, nb);
        hsl_to_rgb(nh, ns, orig_l)
    } else {
        (nr, ng, nb)
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_black_and_white(
    r: f64,
    g: f64,
    b: f64,
    reds: i32,
    yellows: i32,
    greens: i32,
    cyans: i32,
    blues: i32,
    magentas: i32,
    use_tint: bool,
    tint_color: [u8; 3],
) -> (f64, f64, f64) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let mid_c = r + g + b - max_c - min_c;

    let (w_primary, w_secondary) = if r >= g && r >= b {
        if g >= b {
            (reds as f64, yellows as f64)
        } else {
            (reds as f64, magentas as f64)
        }
    } else if g >= r && g >= b {
        if r >= b {
            (greens as f64, yellows as f64)
        } else {
            (greens as f64, cyans as f64)
        }
    } else if r >= g {
        (blues as f64, magentas as f64)
    } else {
        (blues as f64, cyans as f64)
    };

    let gray =
        (min_c + (mid_c - min_c) * (w_secondary / 100.0) + (max_c - mid_c) * (w_primary / 100.0))
            .clamp(0.0, 1.0);

    if use_tint {
        let (th, ts, _) = rgb_to_hsl(
            tint_color[0] as f64 / 255.0,
            tint_color[1] as f64 / 255.0,
            tint_color[2] as f64 / 255.0,
        );
        hsl_to_rgb(th, ts, gray)
    } else {
        (gray, gray, gray)
    }
}

fn apply_channel_mixer(
    r: f64,
    g: f64,
    b: f64,
    monochrome: bool,
    channels: &[[i16; 5]],
) -> (f64, f64, f64) {
    if channels.is_empty() {
        return (r, g, b);
    }
    if monochrome {
        let c = channels[0];
        let v = (r * c[0] as f64 + g * c[1] as f64 + b * c[2] as f64 + c[4] as f64) / 100.0;
        let v = v.clamp(0.0, 1.0);
        return (v, v, v);
    }
    let eval = |idx: usize, fallback: f64| -> f64 {
        let Some(c) = channels.get(idx) else {
            return fallback;
        };
        ((r * c[0] as f64 + g * c[1] as f64 + b * c[2] as f64 + c[4] as f64) / 100.0)
            .clamp(0.0, 1.0)
    };
    (eval(0, r), eval(1, g), eval(2, b))
}

fn rgb_srgb_to_lab_d50(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let rl = srgb_to_linear_f64(r);
    let gl = srgb_to_linear_f64(g);
    let bl = srgb_to_linear_f64(b);
    let x = 0.436_074_7 * rl + 0.385_064_9 * gl + 0.143_080_4 * bl;
    let y = 0.222_504_5 * rl + 0.716_878_6 * gl + 0.060_616_9 * bl;
    let z = 0.013_932_2 * rl + 0.097_104_5 * gl + 0.714_173_3 * bl;
    let f = |t: f64| -> f64 {
        if t > 0.008_856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x / 0.964_22);
    let fy = f(y);
    let fz = f(z / 0.825_21);
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

fn lab_d50_to_rgb_srgb(l: f64, a: f64, b: f64) -> (f64, f64, f64) {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let fi = |t: f64| -> f64 {
        if t > 0.206_893 {
            t * t * t
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    };
    let x = 0.964_22 * fi(fx);
    let y = fi(fy);
    let z = 0.825_21 * fi(fz);
    let rl = 3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z;
    let gl = -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454_0 * z;
    let bl = 0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z;
    (
        linear_to_srgb_f64(rl),
        linear_to_srgb_f64(gl),
        linear_to_srgb_f64(bl),
    )
}

fn apply_photo_filter(
    r: f64,
    g: f64,
    b: f64,
    color: [u8; 3],
    density: u32,
    preserve_luminosity: bool,
) -> (f64, f64, f64) {
    let d = (density as f64 / 100.0).clamp(0.0, 1.0);
    if d <= 0.0 {
        return (r, g, b);
    }
    let fr = color[0] as f64 / 255.0;
    let fg = color[1] as f64 / 255.0;
    let fb = color[2] as f64 / 255.0;

    // Photoshop Photo Filter：在物理线性光下按 density 混合滤镜乘法，再按 CIE L* 保持原明度
    let rl = srgb_to_linear_f64(r);
    let gl = srgb_to_linear_f64(g);
    let bl = srgb_to_linear_f64(b);
    let flr = srgb_to_linear_f64(fr);
    let flg = srgb_to_linear_f64(fg);
    let flb = srgb_to_linear_f64(fb);

    let mr = linear_to_srgb_f64(rl * (1.0 - d + d * flr));
    let mg = linear_to_srgb_f64(gl * (1.0 - d + d * flg));
    let mb = linear_to_srgb_f64(bl * (1.0 - d + d * flb));

    if preserve_luminosity {
        let (orig_l, _, _) = rgb_srgb_to_lab_d50(r, g, b);
        let (_, fa, fb_lab) = rgb_srgb_to_lab_d50(mr, mg, mb);
        let (tr, tg, tb) = lab_d50_to_rgb_srgb(orig_l, fa, fb_lab);
        (tr.clamp(0.0, 1.0), tg.clamp(0.0, 1.0), tb.clamp(0.0, 1.0))
    } else {
        (mr.clamp(0.0, 1.0), mg.clamp(0.0, 1.0), mb.clamp(0.0, 1.0))
    }
}

fn apply_vibrance(r: f64, g: f64, b: f64, vibrance: i32, saturation: i32) -> (f64, f64, f64) {
    let mut nr = r;
    let mut ng = g;
    let mut nb = b;

    if vibrance != 0 {
        let vib = (vibrance as f64 / 100.0).clamp(-1.0, 1.0);
        let max_c = nr.max(ng).max(nb);
        let avg = (nr + ng + nb) / 3.0;
        let sat_est = (max_c - avg).abs() * 2.0;
        let amt = -vib * (1.0 - sat_est).clamp(0.0, 1.0) * 0.5;
        nr = (nr + (max_c - nr) * amt).clamp(0.0, 1.0);
        ng = (ng + (max_c - ng) * amt).clamp(0.0, 1.0);
        nb = (nb + (max_c - nb) * amt).clamp(0.0, 1.0);
    }

    if saturation != 0 {
        let sat = (saturation as f64 / 100.0).clamp(-1.0, 1.0);
        let (h, mut s, l) = rgb_to_hsl(nr, ng, nb);
        if sat < 0.0 {
            s = (s * (1.0 + sat)).clamp(0.0, 1.0);
        } else {
            s = (s + (1.0 - s) * sat).clamp(0.0, 1.0);
        }
        let (sr, sg, sb) = hsl_to_rgb(h, s, l);
        nr = sr;
        ng = sg;
        nb = sb;
    }

    (nr, ng, nb)
}

fn apply_selective_color(
    r: f64,
    g: f64,
    b: f64,
    absolute: bool,
    corrections: &[[i16; 4]],
) -> (f64, f64, f64) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let weights: [f64; 10] = [
        0.0,                                                        // 0: unused
        (r - g.max(b)).max(0.0),                                    // 1: Reds
        (r.min(g) - b).max(0.0),                                    // 2: Yellows
        (g - r.max(b)).max(0.0),                                    // 3: Greens
        (g.min(b) - r).max(0.0),                                    // 4: Cyans
        (b - r.max(g)).max(0.0),                                    // 5: Blues
        (r.min(b) - g).max(0.0),                                    // 6: Magentas
        ((min_c - 0.5) * 2.0).max(0.0),                             // 7: Whites
        (1.0 - (max_c - 0.5).abs() - (min_c - 0.5).abs()).max(0.0), // 8: Neutrals
        ((0.5 - max_c) * 2.0).max(0.0),                             // 9: Blacks
    ];

    let mut nr = r;
    let mut ng = g;
    let mut nb = b;

    for (idx, corr) in corrections.iter().enumerate().take(10) {
        let w = weights[idx];
        if w <= 1e-6 || *corr == [0, 0, 0, 0] {
            continue;
        }
        let dc = corr[0] as f64 / 100.0;
        let dm = corr[1] as f64 / 100.0;
        let dy = corr[2] as f64 / 100.0;
        let dk = corr[3] as f64 / 100.0;

        let adjust_ch = |v: f64, d_ink: f64| -> f64 {
            // RGB v = 1 - ink
            let ink = 1.0 - v;
            let total_d = if absolute {
                d_ink + dk * (1.0 + d_ink)
            } else {
                (d_ink + dk * (1.0 + d_ink)) * ink
            };
            let next_ink = (ink + total_d * w).clamp(0.0, 1.0);
            1.0 - next_ink
        };

        nr = adjust_ch(nr, dc);
        ng = adjust_ch(ng, dm);
        nb = adjust_ch(nb, dy);
    }

    (nr, ng, nb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_saturation_overlapping_ranges_sum_multiplier_deltas() {
        // Overlapping +89 and -92 on [188,195,286,294] yields net multiplier ~1 + 0.89/0.11 - 0.92 ≈ 8.17
        let ranges = vec![
            HueSatRange {
                range: [188, 195, 286, 294],
                hue: 0,
                saturation: 89,
                lightness: 0,
            },
            HueSatRange {
                range: [188, 195, 286, 294],
                hue: 0,
                saturation: -92,
                lightness: 0,
            },
        ];
        let (r, g, b) = apply_hue_saturation(
            113.0 / 255.0,
            126.0 / 255.0,
            142.0 / 255.0,
            false,
            [0, 0, 0],
            [0, 0, 0],
            &ranges,
        );
        let r8 = (r * 255.0).round() as i32;
        let g8 = (g * 255.0).round() as i32;
        let b8 = (b * 255.0).round() as i32;
        // Photoshop GT for (113,126,142) is (13,115,241)
        assert!((r8 - 13).abs() <= 10, "r8={r8}");
        assert!((g8 - 115).abs() <= 10, "g8={g8}");
        assert!((b8 - 241).abs() <= 10, "b8={b8}");
    }

    #[test]
    fn hue_saturation_master_lightness_applied_before_saturation() {
        // (134, 132, 138) with master (+122, +100, -37): L drops below 0.5 before S=+100 -> min channel hits 0
        let (r, g, b) = apply_hue_saturation(
            134.0 / 255.0,
            132.0 / 255.0,
            138.0 / 255.0,
            false,
            [0, 0, 0],
            [122, 100, -37],
            &[],
        );
        let min_ch = r.min(g).min(b);
        let max_ch = (r.max(g).max(b) * 255.0).round() as i32;
        assert!(min_ch < 0.01, "expected min channel near 0, got {min_ch}");
        assert!(
            (max_ch - 170).abs() <= 2,
            "expected max channel ~170, got {max_ch}"
        );
    }

    #[test]
    fn exposure_rgb_uses_gamma_22_in_shadows() {
        // Input 43 with exposure -3.53 should map to ~14 in Photoshop RGB (not ~7 from sRGB toe)
        let lut = build_exposure_lut(-3.53, 0.0, 1.0, false, None);
        assert!((lut[43] as i32 - 14).abs() <= 1, "got {}", lut[43]);
    }
}
