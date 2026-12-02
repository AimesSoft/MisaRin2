//! 图层混合模式数学与 CPU 合成管线（与原 Dart `CanvasBlendMath` 与 `CanvasExporter._compositeLayers` 1:1 保持一致）。

use crate::rin::{CanvasLayerBlendMode, CanvasLayerData};

const EPSILON: f64 = 1e-7;

/// 混合两个 ARGB (`0xAARRGGBB`) 像素，返回混合后的 ARGB 像素。
pub fn blend_argb(dst: u32, src: u32, mode: CanvasLayerBlendMode, pixel_index: usize) -> u32 {
    let src_a = (src >> 24) & 0xff;
    if src_a == 0 {
        return dst;
    }

    if mode == CanvasLayerBlendMode::Dissolve {
        return blend_dissolve(dst, src, pixel_index);
    }

    let dst_a = (dst >> 24) & 0xff;
    let sa = src_a as f64 / 255.0;
    let da = dst_a as f64 / 255.0;

    let sr = ((src >> 16) & 0xff) as f64 / 255.0;
    let sg = ((src >> 8) & 0xff) as f64 / 255.0;
    let sb = (src & 0xff) as f64 / 255.0;

    let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
    let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
    let db = (dst & 0xff) as f64 / 255.0;

    let (fr, fg, fb) = match mode {
        CanvasLayerBlendMode::Normal | CanvasLayerBlendMode::Dissolve => (sr, sg, sb),
        CanvasLayerBlendMode::Darken => (sr.min(dr), sg.min(dg), sb.min(db)),
        CanvasLayerBlendMode::Multiply => (sr * dr, sg * dg, sb * db),
        CanvasLayerBlendMode::ColorBurn => (
            color_burn(sr, dr),
            color_burn(sg, dg),
            color_burn(sb, db),
        ),
        CanvasLayerBlendMode::LinearBurn => (
            clamp01(dr + sr - 1.0),
            clamp01(dg + sg - 1.0),
            clamp01(db + sb - 1.0),
        ),
        CanvasLayerBlendMode::DarkerColor => {
            let src_sum = (sr + sg + sb) * sa;
            let dst_sum = (dr + dg + db) * da;
            if src_sum < dst_sum {
                (sr, sg, sb)
            } else {
                (dr, dg, db)
            }
        }
        CanvasLayerBlendMode::Lighten => (sr.max(dr), sg.max(dg), sb.max(db)),
        CanvasLayerBlendMode::Screen => (
            1.0 - (1.0 - sr) * (1.0 - dr),
            1.0 - (1.0 - sg) * (1.0 - dg),
            1.0 - (1.0 - sb) * (1.0 - db),
        ),
        CanvasLayerBlendMode::ColorDodge => (
            color_dodge(sr, dr),
            color_dodge(sg, dg),
            color_dodge(sb, db),
        ),
        CanvasLayerBlendMode::LinearDodge => {
            (clamp01(dr + sr), clamp01(dg + sg), clamp01(db + sb))
        }
        CanvasLayerBlendMode::LighterColor => {
            let src_sum = (sr + sg + sb) * sa;
            let dst_sum = (dr + dg + db) * da;
            if src_sum > dst_sum {
                (sr, sg, sb)
            } else {
                (dr, dg, db)
            }
        }
        CanvasLayerBlendMode::Overlay => (overlay(sr, dr), overlay(sg, dg), overlay(sb, db)),
        CanvasLayerBlendMode::SoftLight => {
            (soft_light(sr, dr), soft_light(sg, dg), soft_light(sb, db))
        }
        CanvasLayerBlendMode::HardLight => {
            (hard_light(sr, dr), hard_light(sg, dg), hard_light(sb, db))
        }
        CanvasLayerBlendMode::VividLight => (
            vivid_light(sr, dr),
            vivid_light(sg, dg),
            vivid_light(sb, db),
        ),
        CanvasLayerBlendMode::LinearLight => (
            clamp01(dr + 2.0 * sr - 1.0),
            clamp01(dg + 2.0 * sg - 1.0),
            clamp01(db + 2.0 * sb - 1.0),
        ),
        CanvasLayerBlendMode::PinLight => {
            (pin_light(sr, dr), pin_light(sg, dg), pin_light(sb, db))
        }
        CanvasLayerBlendMode::HardMix => (hard_mix(sr, dr), hard_mix(sg, dg), hard_mix(sb, db)),
        CanvasLayerBlendMode::Difference => ((dr - sr).abs(), (dg - sg).abs(), (db - sb).abs()),
        CanvasLayerBlendMode::Exclusion => (
            dr + sr - 2.0 * dr * sr,
            dg + sg - 2.0 * dg * sg,
            db + sb - 2.0 * db * sb,
        ),
        CanvasLayerBlendMode::Subtract => {
            ((dr - sr).max(0.0), (dg - sg).max(0.0), (db - sb).max(0.0))
        }
        CanvasLayerBlendMode::Divide => (divide(dr, sr), divide(dg, sg), divide(db, sb)),
        CanvasLayerBlendMode::Hue
        | CanvasLayerBlendMode::Saturation
        | CanvasLayerBlendMode::Color
        | CanvasLayerBlendMode::Luminosity => blend_hsl_modes(sr, sg, sb, dr, dg, db, mode),
    };

    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return 0;
    }

    let rr = (fr * sa + dr * da * (1.0 - sa)) / out_a;
    let rg = (fg * sa + dg * da * (1.0 - sa)) / out_a;
    let rb = (fb * sa + db * da * (1.0 - sa)) / out_a;

    let out_alpha = to_byte(out_a);
    let out_r = to_byte(rr);
    let out_g = to_byte(rg);
    let out_b = to_byte(rb);

    (out_alpha << 24) | (out_r << 16) | (out_g << 8) | out_b
}

fn blend_dissolve(dst: u32, src: u32, pixel_index: usize) -> u32 {
    let src_a = (src >> 24) & 0xff;
    if src_a == 0 {
        return dst;
    }

    let sa = src_a as f64 / 255.0;
    let noise = pseudo_random(pixel_index, src, dst);
    if noise > sa {
        return dst;
    }

    let dst_a = (dst >> 24) & 0xff;
    let effective_alpha = 1.0;
    let da = dst_a as f64 / 255.0;

    let sr = ((src >> 16) & 0xff) as f64 / 255.0;
    let sg = ((src >> 8) & 0xff) as f64 / 255.0;
    let sb = (src & 0xff) as f64 / 255.0;

    let dr = ((dst >> 16) & 0xff) as f64 / 255.0;
    let dg = ((dst >> 8) & 0xff) as f64 / 255.0;
    let db = (dst & 0xff) as f64 / 255.0;

    let out_a = effective_alpha + da * (1.0 - effective_alpha);
    if out_a <= 0.0 {
        return 0;
    }

    let rr = (sr * effective_alpha + dr * da * (1.0 - effective_alpha)) / out_a;
    let rg = (sg * effective_alpha + dg * da * (1.0 - effective_alpha)) / out_a;
    let rb = (sb * effective_alpha + db * da * (1.0 - effective_alpha)) / out_a;

    (to_byte(out_a) << 24) | (to_byte(rr) << 16) | (to_byte(rg) << 8) | to_byte(rb)
}

#[inline]
fn to_byte(value: f64) -> u32 {
    (clamp01(value) * 255.0).round().clamp(0.0, 255.0) as u32
}

#[inline]
fn clamp01(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

fn color_burn(s: f64, d: f64) -> f64 {
    if s <= EPSILON {
        0.0
    } else {
        1.0 - ((1.0 - d) / s).min(1.0)
    }
}

fn color_dodge(s: f64, d: f64) -> f64 {
    if s >= 1.0 - EPSILON {
        1.0
    } else {
        (d / (1.0 - s)).min(1.0)
    }
}

fn overlay(s: f64, d: f64) -> f64 {
    if d <= 0.5 {
        2.0 * s * d
    } else {
        1.0 - 2.0 * (1.0 - s) * (1.0 - d)
    }
}

fn hard_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        2.0 * s * d
    } else {
        1.0 - 2.0 * (1.0 - s) * (1.0 - d)
    }
}

fn soft_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        d - (1.0 - 2.0 * s) * d * (1.0 - d)
    } else {
        d + (2.0 * s - 1.0) * (soft_light_lum(d) - d)
    }
}

fn soft_light_lum(d: f64) -> f64 {
    if d <= 0.25 {
        ((16.0 * d - 12.0) * d + 4.0) * d
    } else {
        d.sqrt()
    }
}

fn vivid_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        if s <= EPSILON {
            0.0
        } else {
            1.0 - ((1.0 - d) / (2.0 * s)).min(1.0)
        }
    } else if s >= 1.0 - EPSILON {
        1.0
    } else {
        (d / (2.0 * (1.0 - s))).min(1.0)
    }
}

fn pin_light(s: f64, d: f64) -> f64 {
    if s <= 0.5 {
        d.min(2.0 * s)
    } else {
        d.max(2.0 * s - 1.0)
    }
}

fn hard_mix(s: f64, d: f64) -> f64 {
    if vivid_light(s, d) < 0.5 {
        0.0
    } else {
        1.0
    }
}

fn divide(d: f64, s: f64) -> f64 {
    if s <= EPSILON {
        1.0
    } else {
        clamp01(d / s)
    }
}

fn rgb_to_hsl(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) * 0.5;
    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if delta == 0.0 {
        0.0
    } else {
        delta / (1.0 - (2.0 * l - 1.0).abs()).max(EPSILON)
    };
    (h, clamp01(s), clamp01(l))
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_prime = ((h % 360.0) + 360.0) % 360.0 / 60.0;
    let x = c * (1.0 - ((h_prime % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if h_prime < 1.0 {
        (c, x, 0.0)
    } else if h_prime < 2.0 {
        (x, c, 0.0)
    } else if h_prime < 3.0 {
        (0.0, c, x)
    } else if h_prime < 4.0 {
        (0.0, x, c)
    } else if h_prime < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c * 0.5;
    (clamp01(r1 + m), clamp01(g1 + m), clamp01(b1 + m))
}

fn blend_hsl_modes(
    sr: f64,
    sg: f64,
    sb: f64,
    dr: f64,
    dg: f64,
    db: f64,
    mode: CanvasLayerBlendMode,
) -> (f64, f64, f64) {
    let (sh, ss, sl) = rgb_to_hsl(sr, sg, sb);
    let (dh, ds, dl) = rgb_to_hsl(dr, dg, db);
    let (h, s, l) = match mode {
        CanvasLayerBlendMode::Hue => (sh, ds, dl),
        CanvasLayerBlendMode::Saturation => (dh, ss, dl),
        CanvasLayerBlendMode::Color => (sh, ss, dl),
        CanvasLayerBlendMode::Luminosity => (dh, ds, sl),
        _ => (dh, ds, dl),
    };
    hsl_to_rgb(h, s, l)
}

fn pseudo_random(index: usize, src: u32, dst: u32) -> f64 {
    let mut hash: u32 = 0x9E37_79B9;
    hash = mix_hash(hash, index as u32);
    hash = mix_hash(hash, src);
    hash = mix_hash(hash, dst);
    hash ^= hash >> 16;
    hash as f64 / (u32::MAX as f64)
}

fn mix_hash(hash: u32, value: u32) -> u32 {
    let mut mixed = hash ^ value;
    mixed = mixed.wrapping_mul(0x7FEB_352D);
    mixed ^= mixed >> 15;
    mixed = mixed.wrapping_mul(0x846C_A68B);
    mixed ^= mixed >> 16;
    mixed
}

/// 将单层扩展为画布全尺寸 ARGB (`u32`) 数组（处理 `bitmap_left`/`bitmap_top` 偏移与 `fill_color`）。
pub fn build_layer_argb(layer: &CanvasLayerData, width: usize, height: usize) -> Vec<u32> {
    let mut pixels = vec![0u32; width * height];
    if let (Some(bitmap), Some(src_w), Some(src_h)) = (
        layer.bitmap.as_deref(),
        layer.bitmap_width,
        layer.bitmap_height,
    ) {
        let src_w = src_w as usize;
        let src_h = src_h as usize;
        let offset_x = layer.bitmap_left.unwrap_or(0);
        let offset_y = layer.bitmap_top.unwrap_or(0);
        for y in 0..src_h {
            let canvas_y = y as i32 + offset_y;
            if canvas_y < 0 || canvas_y >= height as i32 {
                continue;
            }
            let row_offset = y * src_w;
            for x in 0..src_w {
                let canvas_x = x as i32 + offset_x;
                if canvas_x < 0 || canvas_x >= width as i32 {
                    continue;
                }
                let rgba_idx = (row_offset + x) * 4;
                if rgba_idx + 3 >= bitmap.len() {
                    continue;
                }
                let a = bitmap[rgba_idx + 3] as u32;
                if a == 0 {
                    continue;
                }
                let r = bitmap[rgba_idx] as u32;
                let g = bitmap[rgba_idx + 1] as u32;
                let b = bitmap[rgba_idx + 2] as u32;
                pixels[canvas_y as usize * width + canvas_x as usize] =
                    (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
    } else if let Some(fill) = layer.fill_color {
        pixels.fill(fill);
    }
    pixels
}

/// 将单层扩展为画布全尺寸 RGBA8888 字节数组。
pub fn build_layer_rgba(layer: &CanvasLayerData, width: usize, height: usize) -> Vec<u8> {
    let mut output = vec![0u8; width * height * 4];
    if let (Some(bitmap), Some(src_w), Some(src_h)) = (
        layer.bitmap.as_deref(),
        layer.bitmap_width,
        layer.bitmap_height,
    ) {
        let src_w = src_w as usize;
        let src_h = src_h as usize;
        let left = layer.bitmap_left.unwrap_or(0);
        let top = layer.bitmap_top.unwrap_or(0);
        for y in 0..src_h {
            let dest_y = y as i32 + top;
            if dest_y < 0 || dest_y >= height as i32 {
                continue;
            }
            let src_row = y * src_w * 4;
            let (src_x, dest_x) = if left < 0 {
                ((-left) as usize, 0usize)
            } else {
                (0usize, left as usize)
            };
            if src_x >= src_w || dest_x >= width {
                continue;
            }
            let max_pixels = (src_w - src_x).min(width - dest_x);
            if max_pixels == 0 {
                continue;
            }
            let src_start = src_row + src_x * 4;
            let copy_bytes = max_pixels * 4;
            if src_start + copy_bytes > bitmap.len() {
                continue;
            }
            let dest_start = (dest_y as usize * width + dest_x) * 4;
            output[dest_start..dest_start + copy_bytes]
                .copy_from_slice(&bitmap[src_start..src_start + copy_bytes]);
        }
        return output;
    }
    if let Some(fill) = layer.fill_color {
        let r = ((fill >> 16) & 0xff) as u8;
        let g = ((fill >> 8) & 0xff) as u8;
        let b = (fill & 0xff) as u8;
        let a = ((fill >> 24) & 0xff) as u8;
        for px in output.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = a;
        }
    }
    output
}

/// 合成所有可见图层（包含剪贴蒙版与 27 种混合模式），返回 ARGB (`u32`) 画布缓冲。
pub fn composite_layers_argb(
    width: usize,
    height: usize,
    layers: &[CanvasLayerData],
) -> Vec<u32> {
    struct PreparedLayer {
        pixels: Vec<u32>,
        opacity: f64,
        clipping_mask: bool,
        blend_mode: CanvasLayerBlendMode,
    }

    let prepared: Vec<PreparedLayer> = layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| PreparedLayer {
            pixels: build_layer_argb(l, width, height),
            opacity: (l.opacity as f64).clamp(0.0, 1.0),
            clipping_mask: l.clipping_mask,
            blend_mode: l.blend_mode,
        })
        .collect();

    let pixel_count = width * height;
    let mut composite = vec![0u32; pixel_count];

    for index in 0..pixel_count {
        let mut clip_mask: u8 = 0;
        let mut color: u32 = 0;
        let mut initialized = false;
        for layer in &prepared {
            if layer.opacity <= 0.0 {
                if !layer.clipping_mask {
                    clip_mask = 0;
                }
                continue;
            }
            let src = layer.pixels[index];
            let src_a = (src >> 24) & 0xff;
            if !layer.clipping_mask && src_a == 0 {
                clip_mask = 0;
            }
            if src_a == 0 {
                continue;
            }
            let mut total_opacity = layer.opacity;
            if layer.clipping_mask {
                if clip_mask == 0 {
                    continue;
                }
                total_opacity *= clip_mask as f64 / 255.0;
                if total_opacity <= 0.0 {
                    continue;
                }
            }
            let effective_a = (src_a as f64 * total_opacity).round();
            if effective_a <= 0.0 {
                if !layer.clipping_mask {
                    clip_mask = 0;
                }
                continue;
            }
            let effective_a = effective_a.clamp(0.0, 255.0) as u32;
            if !layer.clipping_mask {
                clip_mask = effective_a as u8;
            }
            let effective_color = (effective_a << 24) | (src & 0x00FF_FFFF);
            if !initialized {
                color = effective_color;
                initialized = true;
            } else {
                color = blend_argb(color, effective_color, layer.blend_mode, index);
            }
        }
        composite[index] = if initialized { color } else { 0 };
    }

    composite
}

/// ARGB (`u32`) 缓冲转换为 RGBA8888 字节数组。
pub fn argb_to_rgba(argb: &[u32]) -> Vec<u8> {
    let mut rgba = vec![0u8; argb.len() * 4];
    for (i, &pixel) in argb.iter().enumerate() {
        let offset = i * 4;
        rgba[offset] = ((pixel >> 16) & 0xff) as u8;
        rgba[offset + 1] = ((pixel >> 8) & 0xff) as u8;
        rgba[offset + 2] = (pixel & 0xff) as u8;
        rgba[offset + 3] = ((pixel >> 24) & 0xff) as u8;
    }
    rgba
}

/// RGBA8888 字节数组转换为 ARGB (`u32`) 缓冲。
pub fn rgba_to_argb(rgba: &[u8]) -> Vec<u32> {
    rgba.chunks_exact(4)
        .map(|px| {
            ((px[3] as u32) << 24) | ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32)
        })
        .collect()
}

/// 将预乘 Alpha 的 RGBA 缓冲原地转换为直通（Straight）RGBA。
pub fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
}
