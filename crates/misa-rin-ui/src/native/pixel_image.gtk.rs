// Co-located GTK 4 native Pixel Thumbnail View (`id: pixel_image`).
// Reads decoded RGBA8 pixels once per unique `props.src` via `mem_images::read_raw_rgba`,
// rasterizes an exact physical-pixel Cairo `ImageSurface` (`Format::ARgb32`) using exact
// premultiplied-alpha Box/Area averaging when downscaling (`src_w > dst_w || src_h > dst_h`)
// and strict nearest-neighbor when upscaling or 1:1, then draws 1:1 with
// `cairo::Filter::Nearest` + `cairo::Antialias::None`.

use super::{Actions, Props, Theme};
use bern_gtk::gtk::{self, cairo, prelude::*};
use misa_rin_core::mem_images;
use std::cell::RefCell;
use std::rc::Rc;

const MAX_PHYSICAL_DIM: i32 = 1024;
const MAX_SOURCE_DIM: u32 = 16384;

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

struct PixelImageState {
    last_src: String,
    src_w: u32,
    src_h: u32,
    src_rgba: Vec<u8>,
    src_gen: u64,

    checker: bool,
    checker_cell: i64,

    surface: Option<cairo::ImageSurface>,
    rendered_w: i32,
    rendered_h: i32,
    rendered_scale: i32,
    rendered_checker: bool,
    rendered_checker_cell: i64,
    rendered_gen: u64,
}

impl PixelImageState {
    fn new() -> Self {
        Self {
            last_src: String::new(),
            src_w: 0,
            src_h: 0,
            src_rgba: Vec::new(),
            src_gen: 0,
            checker: true,
            checker_cell: 4,
            surface: None,
            rendered_w: 0,
            rendered_h: 0,
            rendered_scale: 0,
            rendered_checker: false,
            rendered_checker_cell: -1,
            rendered_gen: 0,
        }
    }

    fn load_source_if_needed(&mut self, next_src: &str) -> bool {
        if next_src == self.last_src {
            return false;
        }
        self.last_src.clear();
        self.last_src.push_str(next_src);
        self.src_w = 0;
        self.src_h = 0;
        self.src_rgba.clear();
        self.surface = None;
        self.src_gen = self.src_gen.wrapping_add(1);

        if next_src.is_empty() {
            return true;
        }

        if let Some((w, h, rgba)) = mem_images::read_raw_rgba(next_src) {
            if w > 0 && h > 0 && w <= MAX_SOURCE_DIM && h <= MAX_SOURCE_DIM {
                let actual = (w as usize).saturating_mul(h as usize).saturating_mul(4);
                if rgba.len() >= actual {
                    self.src_w = w;
                    self.src_h = h;
                    self.src_rgba = (*rgba).clone();
                }
            }
        }
        true
    }

    fn ensure_surface(
        &mut self,
        phys_w: i32,
        phys_h: i32,
        scale: i32,
    ) -> Option<&cairo::ImageSurface> {
        let src_w = self.src_w as usize;
        let src_h = self.src_h as usize;
        if src_w == 0
            || src_h == 0
            || self.src_rgba.len() < src_w.saturating_mul(src_h).saturating_mul(4)
        {
            self.surface = None;
            return None;
        }

        let cache_valid = self.surface.is_some()
            && self.rendered_w == phys_w
            && self.rendered_h == phys_h
            && self.rendered_scale == scale
            && self.rendered_checker == self.checker
            && self.rendered_checker_cell == self.checker_cell
            && self.rendered_gen == self.src_gen;
        if cache_valid {
            return self.surface.as_ref();
        }

        let mut surf = cairo::ImageSurface::create(cairo::Format::ARgb32, phys_w, phys_h).ok()?;
        let stride = surf.stride() as usize;

        let fit_scale = (phys_w as f64 / src_w as f64).min(phys_h as f64 / src_h as f64);
        let dst_w = ((src_w as f64 * fit_scale).round() as i32).clamp(1, phys_w) as usize;
        let dst_h = ((src_h as f64 * fit_scale).round() as i32).clamp(1, phys_h) as usize;
        let dst_x = ((phys_w as usize).saturating_sub(dst_w)) / 2;
        let dst_y = ((phys_h as usize).saturating_sub(dst_h)) / 2;

        let base_cell = self.checker_cell.max(2) as f64;
        let cell = ((base_cell * (scale as f64)).round() as usize).max(2);
        let checker = self.checker;
        let draw_border = checker && dst_w >= 4 && dst_h >= 4;

        let use_box_downscale = src_w > dst_w || src_h > dst_h;

        // Native-endian premultiplied ARGB32 pixel constants for Cairo `Format::ARgb32`
        const BORDER_PX: u32 = (255u32 << 24) | (62u32 << 16) | (62u32 << 8) | 72u32;
        const LIGHT_PX: u32 = (255u32 << 24) | (252u32 << 16) | (252u32 << 8) | 252u32;
        const DARK_PX: u32 = (255u32 << 24) | (200u32 << 16) | (200u32 << 8) | 206u32;

        {
            let Ok(mut data) = surf.data() else {
                return None;
            };
            data.fill(0);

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
                            data[d_off..d_off + 4].copy_from_slice(&BORDER_PX.to_ne_bytes());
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
                        let src_row = &self.src_rgba[sy * src_w * 4..(sy + 1) * src_w * 4];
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
                        let argb: u32 = if draw_border && (lx == 0 || lx == dst_w - 1) {
                            BORDER_PX
                        } else {
                            let sum_a = acc_a[lx];
                            let a = ((sum_a + half_total_w) / total_w).min(255) as u32;
                            if a == 0 || sum_a == 0 {
                                if checker {
                                    if (((lx / cell) + cy) & 1) == 0 {
                                        LIGHT_PX
                                    } else {
                                        DARK_PX
                                    }
                                } else {
                                    0u32
                                }
                            } else {
                                let half_a = sum_a / 2;
                                let r = ((acc_r[lx] + half_a) / sum_a).min(255) as u32;
                                let g = ((acc_g[lx] + half_a) / sum_a).min(255) as u32;
                                let b = ((acc_b[lx] + half_a) / sum_a).min(255) as u32;
                                if a == 255 {
                                    (255u32 << 24) | (r << 16) | (g << 8) | b
                                } else if checker {
                                    let even = (((lx / cell) + cy) & 1) == 0;
                                    let (bg_r, bg_g, bg_b) = if even {
                                        (252u32, 252u32, 252u32)
                                    } else {
                                        (200u32, 200u32, 206u32)
                                    };
                                    let inv_a = 255u32 - a;
                                    let out_r = (r * a + bg_r * inv_a + 127) / 255;
                                    let out_g = (g * a + bg_g * inv_a + 127) / 255;
                                    let out_b = (b * a + bg_b * inv_a + 127) / 255;
                                    (255u32 << 24) | (out_r << 16) | (out_g << 8) | out_b
                                } else {
                                    let out_r = (r * a + 127) / 255;
                                    let out_g = (g * a + 127) / 255;
                                    let out_b = (b * a + 127) / 255;
                                    (a << 24) | (out_r << 16) | (out_g << 8) | out_b
                                }
                            }
                        };

                        let d_off = dst_row_off + lx * 4;
                        data[d_off..d_off + 4].copy_from_slice(&argb.to_ne_bytes());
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
                        let argb: u32 =
                            if row_is_border || (draw_border && (lx == 0 || lx == dst_w - 1)) {
                                BORDER_PX
                            } else {
                                let s_off = src_row_off + sx * 4;
                                let r = self.src_rgba[s_off] as u32;
                                let g = self.src_rgba[s_off + 1] as u32;
                                let b = self.src_rgba[s_off + 2] as u32;
                                let a = self.src_rgba[s_off + 3] as u32;

                                if a == 255 {
                                    (255u32 << 24) | (r << 16) | (g << 8) | b
                                } else if a == 0 {
                                    if checker {
                                        if (((lx / cell) + cy) & 1) == 0 {
                                            LIGHT_PX
                                        } else {
                                            DARK_PX
                                        }
                                    } else {
                                        0u32
                                    }
                                } else if checker {
                                    let even = (((lx / cell) + cy) & 1) == 0;
                                    let (bg_r, bg_g, bg_b) = if even {
                                        (252u32, 252u32, 252u32)
                                    } else {
                                        (200u32, 200u32, 206u32)
                                    };
                                    let inv_a = 255u32 - a;
                                    let out_r = (r * a + bg_r * inv_a + 127) / 255;
                                    let out_g = (g * a + bg_g * inv_a + 127) / 255;
                                    let out_b = (b * a + bg_b * inv_a + 127) / 255;
                                    (255u32 << 24) | (out_r << 16) | (out_g << 8) | out_b
                                } else {
                                    let out_r = (r * a + 127) / 255;
                                    let out_g = (g * a + 127) / 255;
                                    let out_b = (b * a + 127) / 255;
                                    (a << 24) | (out_r << 16) | (out_g << 8) | out_b
                                }
                            };

                        let d_off = dst_row_off + lx * 4;
                        data[d_off..d_off + 4].copy_from_slice(&argb.to_ne_bytes());
                    }
                }
            }
        }

        surf.mark_dirty();
        self.surface = Some(surf);
        self.rendered_w = phys_w;
        self.rendered_h = phys_h;
        self.rendered_scale = scale;
        self.rendered_checker = checker;
        self.rendered_checker_cell = self.checker_cell;
        self.rendered_gen = self.src_gen;
        self.surface.as_ref()
    }
}

pub fn build(props: Props, _actions: Actions, _theme: Theme) -> impl IsA<gtk::Widget> {
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_overflow(gtk::Overflow::Hidden);
    area.set_can_target(false);

    let state = Rc::new(RefCell::new(PixelImageState::new()));

    {
        let state = state.clone();
        area.set_draw_func(move |da, cr, width, height| {
            if width <= 0 || height <= 0 {
                return;
            }
            let scale = da.scale_factor().max(1);
            let phys_w = ((width as f64) * (scale as f64))
                .round()
                .clamp(1.0, MAX_PHYSICAL_DIM as f64) as i32;
            let phys_h = ((height as f64) * (scale as f64))
                .round()
                .clamp(1.0, MAX_PHYSICAL_DIM as f64) as i32;

            let mut st = state.borrow_mut();
            let Some(surf) = st.ensure_surface(phys_w, phys_h, scale) else {
                return;
            };

            let _ = cr.save();
            cr.set_antialias(cairo::Antialias::None);
            let inv_scale = 1.0 / (scale as f64);
            cr.scale(inv_scale, inv_scale);
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            cr.source().set_filter(cairo::Filter::Nearest);
            let _ = cr.paint();
            let _ = cr.restore();
        });
    }

    {
        let area_c = area.clone();
        area.connect_notify_local(Some("scale-factor"), move |_, _| {
            area_c.queue_draw();
        });
    }

    {
        let state = state.clone();
        let area_c = area.clone();
        bern_gtk::reactive::effect(move || {
            let next_src = (props.src)();
            let next_checker = (props.checker)();
            let next_cell = (props.checker_cell)();

            let mut st = state.borrow_mut();
            let src_changed = st.load_source_if_needed(&next_src);
            let opt_changed = st.checker != next_checker || st.checker_cell != next_cell;
            st.checker = next_checker;
            st.checker_cell = next_cell;
            if opt_changed {
                st.surface = None;
            }
            if src_changed || opt_changed {
                area_c.queue_draw();
            }
        });
    }

    area
}
