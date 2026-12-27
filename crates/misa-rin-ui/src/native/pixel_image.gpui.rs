// Co-located GPUI native Pixel Thumbnail View (`id: pixel_image`).
// Reads decoded straight RGBA8 pixels via `misa_rin_core::mem_images::read_raw_rgba`,
// rasterizes an exact physical-pixel Straight-BGRA8 `RenderImage` using exact
// premultiplied-alpha Box/Area averaging when downscaling (`src_w > dst_w || src_h > dst_h`)
// and strict nearest-neighbor when upscaling or 1:1, with optional checkerboard
// pre-composition and 1px hairline border, caches by `(src, physical_size, checker,
// checker_cell)`, drops evicted GPU textures via `window.drop_image(old)`, and never
// intercepts mouse events.

use super::{Actions, Props, Theme};
use bern_gpui::gpui::{self, prelude::*};
use misa_rin_core::mem_images;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

const MAX_PHYSICAL_DIM: u32 = 1024;
const MAX_SOURCE_DIM: u32 = 16384;
const MAX_CACHE_ENTRIES: usize = 128;

struct BoxSpan {
    start: usize,
    end: usize,
    w_first: u64,
    w_last: u64,
}

fn build_box_spans(src_len: usize, dst_len: usize) -> Vec<BoxSpan> {
    let sw = src_len as u64;
    let dw = dst_len as u64;
    let mut spans = Vec::with_capacity(dst_len);
    for d in 0..dst_len {
        let p0 = (d as u64) * sw;
        let p1 = ((d + 1) as u64) * sw;
        let start = (p0 / dw) as usize;
        let end = ((p1 - 1) / dw) as usize;
        if start == end {
            spans.push(BoxSpan {
                start,
                end,
                w_first: p1 - p0,
                w_last: 0,
            });
        } else {
            let w_first = ((start as u64) + 1) * dw - p0;
            let w_last = p1 - (end as u64) * dw;
            spans.push(BoxSpan {
                start,
                end,
                w_first,
                w_last,
            });
        }
    }
    spans
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PixelCacheKey {
    src: String,
    phys_w: u32,
    phys_h: u32,
    scale_key: u32,
    checker: bool,
    checker_cell: i64,
}

struct PixelCacheEntry {
    image: Arc<gpui::RenderImage>,
    last_used: u64,
}

#[derive(Default)]
struct PixelImageCache {
    clock: u64,
    entries: HashMap<PixelCacheKey, PixelCacheEntry>,
}

impl PixelImageCache {
    fn get_or_build(
        &mut self,
        window: &mut gpui::Window,
        key: PixelCacheKey,
        scale: f64,
    ) -> Option<Arc<gpui::RenderImage>> {
        self.clock = self.clock.wrapping_add(1);
        let now = self.clock;

        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = now;
            return Some(Arc::clone(&entry.image));
        }

        // Evict stale entries whose in-memory URL has already been rotated out
        let mut dropped = Vec::new();
        self.entries.retain(|k, v| {
            if mem_images::has_url(&k.src) {
                true
            } else {
                dropped.push(Arc::clone(&v.image));
                false
            }
        });
        for old in dropped {
            let _ = window.drop_image(old);
        }

        let (src_w_u32, src_h_u32, src_rgba) = mem_images::read_raw_rgba(&key.src)?;
        if src_w_u32 == 0
            || src_h_u32 == 0
            || src_w_u32 > MAX_SOURCE_DIM
            || src_h_u32 > MAX_SOURCE_DIM
        {
            return None;
        }
        let src_w = src_w_u32 as usize;
        let src_h = src_h_u32 as usize;
        let expected = src_w.saturating_mul(src_h).saturating_mul(4);
        if src_rgba.len() < expected {
            return None;
        }

        let phys_w = key.phys_w;
        let phys_h = key.phys_h;
        let pw_usize = phys_w as usize;
        let ph_usize = phys_h as usize;

        let fit_scale = (phys_w as f64 / src_w as f64).min(phys_h as f64 / src_h as f64);
        let dst_w = ((src_w as f64 * fit_scale).round() as u32).clamp(1, phys_w) as usize;
        let dst_h = ((src_h as f64 * fit_scale).round() as u32).clamp(1, phys_h) as usize;
        let dst_x = pw_usize.saturating_sub(dst_w) / 2;
        let dst_y = ph_usize.saturating_sub(dst_h) / 2;

        let base_cell = key.checker_cell.max(2) as f64;
        let cell = ((base_cell * scale).round() as usize).max(2);
        let checker = key.checker;
        let draw_border = checker && dst_w >= 4 && dst_h >= 4;

        let mut bgra = vec![0u8; pw_usize.saturating_mul(ph_usize).saturating_mul(4)];
        let stride = pw_usize * 4;

        // Straight BGRA8 pixel constants (A = 255)
        const BORDER_BGRA: [u8; 4] = [72, 62, 62, 255];
        const LIGHT_BGRA: [u8; 4] = [252, 252, 252, 255];
        const DARK_BGRA: [u8; 4] = [206, 200, 200, 255];

        let use_box_downscale = src_w > dst_w || src_h > dst_h;
        if use_box_downscale {
            let x_spans = build_box_spans(src_w, dst_w);
            let y_spans = build_box_spans(src_h, dst_h);
            let dw64 = dst_w as u64;
            let dh64 = dst_h as u64;
            let total_w = (src_w as u64) * (src_h as u64);
            let half_total_w = total_w / 2;

            let mut acc_r = vec![0u64; dst_w];
            let mut acc_g = vec![0u64; dst_w];
            let mut acc_b = vec![0u64; dst_w];
            let mut acc_a = vec![0u64; dst_w];

            for (ly, ys) in y_spans.iter().enumerate() {
                let dst_row_off = (dst_y + ly) * stride + dst_x * 4;
                let row_is_border = draw_border && (ly == 0 || ly == dst_h - 1);
                if row_is_border {
                    for lx in 0..dst_w {
                        let d_off = dst_row_off + lx * 4;
                        bgra[d_off..d_off + 4].copy_from_slice(&BORDER_BGRA);
                    }
                    continue;
                }

                acc_r.fill(0);
                acc_g.fill(0);
                acc_b.fill(0);
                acc_a.fill(0);

                for sy in ys.start..=ys.end {
                    let wy = if sy == ys.start {
                        ys.w_first
                    } else if sy == ys.end {
                        ys.w_last
                    } else {
                        dh64
                    };
                    let src_row = &src_rgba[sy * src_w * 4..(sy + 1) * src_w * 4];
                    for (lx, xs) in x_spans.iter().enumerate() {
                        let mut hr = 0u64;
                        let mut hg = 0u64;
                        let mut hb = 0u64;
                        let mut ha = 0u64;

                        let o0 = xs.start * 4;
                        let a0 = src_row[o0 + 3] as u64;
                        if a0 != 0 {
                            let wa = a0 * xs.w_first;
                            hr += (src_row[o0] as u64) * wa;
                            hg += (src_row[o0 + 1] as u64) * wa;
                            hb += (src_row[o0 + 2] as u64) * wa;
                            ha += wa;
                        }

                        if xs.end > xs.start {
                            if xs.end > xs.start + 1 {
                                let mut mr = 0u64;
                                let mut mg = 0u64;
                                let mut mb = 0u64;
                                let mut ma = 0u64;
                                let mid = &src_row[(xs.start + 1) * 4..xs.end * 4];
                                for px in mid.chunks_exact(4) {
                                    let am = px[3] as u64;
                                    if am != 0 {
                                        mr += (px[0] as u64) * am;
                                        mg += (px[1] as u64) * am;
                                        mb += (px[2] as u64) * am;
                                        ma += am;
                                    }
                                }
                                hr += mr * dw64;
                                hg += mg * dw64;
                                hb += mb * dw64;
                                ha += ma * dw64;
                            }
                            let o1 = xs.end * 4;
                            let a1 = src_row[o1 + 3] as u64;
                            if a1 != 0 {
                                let wa = a1 * xs.w_last;
                                hr += (src_row[o1] as u64) * wa;
                                hg += (src_row[o1 + 1] as u64) * wa;
                                hb += (src_row[o1 + 2] as u64) * wa;
                                ha += wa;
                            }
                        }

                        acc_r[lx] += hr * wy;
                        acc_g[lx] += hg * wy;
                        acc_b[lx] += hb * wy;
                        acc_a[lx] += ha * wy;
                    }
                }

                let cy = ly / cell;
                for lx in 0..dst_w {
                    let px_out: [u8; 4] = if draw_border && (lx == 0 || lx == dst_w - 1) {
                        BORDER_BGRA
                    } else {
                        let sum_a = acc_a[lx];
                        let a = ((sum_a + half_total_w) / total_w).min(255) as u32;
                        if a == 0 || sum_a == 0 {
                            if checker {
                                if (((lx / cell) + cy) & 1) == 0 {
                                    LIGHT_BGRA
                                } else {
                                    DARK_BGRA
                                }
                            } else {
                                [0, 0, 0, 0]
                            }
                        } else {
                            let half_a = sum_a / 2;
                            let r = ((acc_r[lx] + half_a) / sum_a).min(255) as u32;
                            let g = ((acc_g[lx] + half_a) / sum_a).min(255) as u32;
                            let b = ((acc_b[lx] + half_a) / sum_a).min(255) as u32;
                            if a == 255 {
                                [b as u8, g as u8, r as u8, 255]
                            } else if checker {
                                let even = (((lx / cell) + cy) & 1) == 0;
                                let (bg_r, bg_g, bg_b) = if even {
                                    (252u32, 252u32, 252u32)
                                } else {
                                    (200u32, 200u32, 206u32)
                                };
                                let inv_a = 255u32 - a;
                                let out_r = ((r * a + bg_r * inv_a + 127) / 255) as u8;
                                let out_g = ((g * a + bg_g * inv_a + 127) / 255) as u8;
                                let out_b = ((b * a + bg_b * inv_a + 127) / 255) as u8;
                                [out_b, out_g, out_r, 255]
                            } else {
                                // Straight BGRA8
                                [b as u8, g as u8, r as u8, a as u8]
                            }
                        }
                    };

                    let d_off = dst_row_off + lx * 4;
                    bgra[d_off..d_off + 4].copy_from_slice(&px_out);
                }
            }
        } else {
            let denom_w = (dst_w as u64) * 2;
            let u_src_w = src_w as u64;
            let mut sx_table = Vec::with_capacity(dst_w);
            for lx in 0..dst_w {
                let sx = (((lx as u64) * 2 + 1) * u_src_w / denom_w).min(u_src_w - 1) as usize;
                sx_table.push(sx);
            }

            let denom_h = (dst_h as u64) * 2;
            let u_src_h = src_h as u64;

            for ly in 0..dst_h {
                let sy = (((ly as u64) * 2 + 1) * u_src_h / denom_h).min(u_src_h - 1) as usize;
                let src_row_off = sy * src_w * 4;
                let dst_row_off = (dst_y + ly) * stride + dst_x * 4;
                let row_is_border = draw_border && (ly == 0 || ly == dst_h - 1);
                let cy = ly / cell;

                for (lx, &sx) in sx_table.iter().enumerate() {
                    let px_out: [u8; 4] =
                        if row_is_border || (draw_border && (lx == 0 || lx == dst_w - 1)) {
                            BORDER_BGRA
                        } else {
                            let s_off = src_row_off + sx * 4;
                            let r = src_rgba[s_off] as u32;
                            let g = src_rgba[s_off + 1] as u32;
                            let b = src_rgba[s_off + 2] as u32;
                            let a = src_rgba[s_off + 3] as u32;

                            if a == 255 {
                                [b as u8, g as u8, r as u8, 255]
                            } else if a == 0 {
                                if checker {
                                    if (((lx / cell) + cy) & 1) == 0 {
                                        LIGHT_BGRA
                                    } else {
                                        DARK_BGRA
                                    }
                                } else {
                                    [0, 0, 0, 0]
                                }
                            } else if checker {
                                let even = (((lx / cell) + cy) & 1) == 0;
                                let (bg_r, bg_g, bg_b) = if even {
                                    (252u32, 252u32, 252u32)
                                } else {
                                    (200u32, 200u32, 206u32)
                                };
                                let inv_a = 255u32 - a;
                                let out_r = ((r * a + bg_r * inv_a + 127) / 255) as u8;
                                let out_g = ((g * a + bg_g * inv_a + 127) / 255) as u8;
                                let out_b = ((b * a + bg_b * inv_a + 127) / 255) as u8;
                                [out_b, out_g, out_r, 255]
                            } else {
                                // Straight BGRA8
                                [b as u8, g as u8, r as u8, a as u8]
                            }
                        };

                    let d_off = dst_row_off + lx * 4;
                    bgra[d_off..d_off + 4].copy_from_slice(&px_out);
                }
            }
        }

        let image = bern_gpui::bgra_render_image(phys_w, phys_h, bgra)?;

        // Bound GPU atlas residency via LRU eviction
        while self.entries.len() >= MAX_CACHE_ENTRIES {
            let oldest_key = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone());
            let Some(oldest_key) = oldest_key else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&oldest_key) {
                let _ = window.drop_image(evicted.image);
            }
        }

        self.entries.insert(
            key,
            PixelCacheEntry {
                image: Arc::clone(&image),
                last_used: now,
            },
        );
        Some(image)
    }
}

thread_local! {
    static CACHE: RefCell<PixelImageCache> = RefCell::new(PixelImageCache::default());
}

pub fn render(props: Props, _actions: Actions, _theme: Theme) -> impl gpui::IntoElement {
    let src = props.src;
    let checker = props.checker;
    let checker_cell = props.checker_cell;

    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if src.is_empty() {
                return;
            }
            let w = f32::from(bounds.size.width) as f64;
            let h = f32::from(bounds.size.height) as f64;
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let scale = (window.scale_factor() as f64).clamp(1.0, 4.0);
            let phys_w = (w * scale).round().clamp(1.0, MAX_PHYSICAL_DIM as f64) as u32;
            let phys_h = (h * scale).round().clamp(1.0, MAX_PHYSICAL_DIM as f64) as u32;
            let key = PixelCacheKey {
                src: src.clone(),
                phys_w,
                phys_h,
                scale_key: (scale * 100.0).round() as u32,
                checker,
                checker_cell,
            };

            let image = CACHE.with(|cell| cell.borrow_mut().get_or_build(window, key, scale));
            if let Some(image) = image {
                let _ = window.paint_image(bounds, bounds, Default::default(), image, 0, false);
            }
        },
    )
    .size_full()
    .overflow_hidden()
}
