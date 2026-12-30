//! Layer and navigator thumbnail downsampling, checkerboard framing, and refresh.

use super::*;

impl LiveDocument {
    pub(crate) fn sample_navigator(&mut self) -> (u32, u32, Vec<u8>) {
        // Small pixel art needs exact straight colors. On larger canvases
        // accumulate the premultiplied samples before dividing by alpha.
        if !self.composite_cache_rgba.is_empty()
            || self.width.max(self.height) <= NAV_THUMB_MAX_SIDE
        {
            self.ensure_composite_cache_rgba();
            sample_rgba_raw_nearest(
                &self.composite_cache_rgba,
                self.width,
                self.height,
                NAV_THUMB_MAX_SIDE,
            )
        } else {
            self.ensure_display_cache();
            sample_display::<true>(
                &self.composite_cache_bgra_premul,
                self.width,
                self.height,
                NAV_THUMB_MAX_SIDE,
            )
        }
    }

    /// Immediately render and publish a single layer's thumbnail so newly created blank
    /// transparent layers display a bright checkerboard immediately instead of flashing
    /// a 1×1 placeholder until the async debounce fires.
    pub fn refresh_layer_thumbnail(&mut self, idx: usize) {
        let Some(layer) = self.layers.get_mut(idx) else {
            return;
        };
        if layer.is_group {
            layer.thumb_dirty = false;
            return;
        }
        let (raw_w, raw_h, raw_rgba) = layer.pixels.thumbnail(self.width, self.height);
        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
            &raw_rgba,
            raw_w,
            raw_h,
            LAYER_THUMB_MAX_SIDE,
            LAYER_THUMB_CHECKER_CELL,
        );
        layer.thumbnail_url = mem_images::put_pixel_thumbnail(
            &format!("layer/{}/{}", self.id, layer.id),
            &raw_rgba,
            raw_w,
            raw_h,
            &fb_rgba,
            fb_w,
            fb_h,
        );
        layer.thumb_dirty = false;
    }

    pub fn refresh_thumbnails(&mut self) {
        let w = self.width;
        let h = self.height;
        let doc_id = self.id.clone();
        for layer in &mut self.layers {
            if layer.is_group {
                layer.thumb_dirty = false;
                continue;
            }
            if layer.thumb_dirty {
                let (raw_w, raw_h, raw_rgba) = layer.pixels.thumbnail(w, h);
                let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    LAYER_THUMB_MAX_SIDE,
                    LAYER_THUMB_CHECKER_CELL,
                );
                layer.thumbnail_url = mem_images::put_pixel_thumbnail(
                    &format!("layer/{doc_id}/{}", layer.id),
                    &raw_rgba,
                    raw_w,
                    raw_h,
                    &fb_rgba,
                    fb_w,
                    fb_h,
                );
                layer.thumb_dirty = false;
            }
        }
        let (raw_w, raw_h, raw_rgba) = self.sample_navigator();
        let (fb_w, fb_h, fb_rgba) = render_fallback_thumbnail_from_raw(
            &raw_rgba,
            raw_w,
            raw_h,
            NAV_THUMB_MAX_SIDE,
            NAV_THUMB_CHECKER_CELL,
        );
        self.navigator_thumbnail_url = mem_images::put_pixel_thumbnail(
            &format!("navigator/{doc_id}"),
            &raw_rgba,
            raw_w,
            raw_h,
            &fb_rgba,
            fb_w,
            fb_h,
        );
        self.thumb_synced_revision = self.thumb_content_revision;
        self.thumb_scheduled_signature = self.thumb_dirty_signature();
    }
}
pub(crate) const LAYER_THUMB_MAX_SIDE: u32 = 128;
pub(crate) const NAV_THUMB_MAX_SIDE: u32 = 512;
pub(crate) const PROJECT_PREVIEW_MAX_SIDE: u32 = 256;

/// Compute crisp nearest-neighbor thumbnail dimensions for `(src_w, src_h)` against `target_max_side`:
/// - When `src_max > target_max_side`: downscale proportionally so the longest side equals `target_max_side` (min 1px).
/// - When `src_max < target_max_side`: integer-upscale by `scale = (target_max_side / src_max).max(1)` so small
///   pixel-art canvases (e.g. 16×16 / 32×32 / 64×64) stay razor-sharp on HiDPI displays without system bilinear blur.
pub(crate) fn thumbnail_dimensions_nearest(
    src_w: u32,
    src_h: u32,
    target_max_side: u32,
) -> (u32, u32) {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let target_max_side = target_max_side.max(1);
    let src_max = sw.max(sh);
    if src_max > target_max_side {
        let scale = target_max_side as f64 / src_max as f64;
        (
            ((sw as f64 * scale).round() as u32).max(1),
            ((sh as f64 * scale).round() as u32).max(1),
        )
    } else if src_max < target_max_side {
        let scale = (target_max_side / src_max).max(1);
        (sw.saturating_mul(scale), sh.saturating_mul(scale))
    } else {
        (sw, sh)
    }
}

pub(crate) const LAYER_THUMB_CHECKER_CELL: u32 = 16;
pub(crate) const NAV_THUMB_CHECKER_CELL: u32 = 16;

#[inline]
fn effective_checker_cell(dst_w: u32, dst_h: u32, checker_cell: u32) -> u32 {
    checker_cell.min((dst_w.min(dst_h) / 2).max(2)).max(2)
}

#[inline]
fn blend_over_transparent_checker(
    r: f64,
    g: f64,
    b: f64,
    a: f64,
    x: u32,
    y: u32,
    cell: u32,
) -> [u8; 4] {
    let cell = cell.max(2);
    let checker_light = ((x / cell) + (y / cell)) & 1 == 0;
    let (bg_r, bg_g, bg_b) = if checker_light {
        (252.0, 252.0, 252.0)
    } else {
        (200.0, 200.0, 206.0)
    };
    let alpha = (a / 255.0).clamp(0.0, 1.0);
    let inv = 1.0 - alpha;
    [
        (r * alpha + bg_r * inv).round().clamp(0.0, 255.0) as u8,
        (g * alpha + bg_g * inv).round().clamp(0.0, 255.0) as u8,
        (b * alpha + bg_b * inv).round().clamp(0.0, 255.0) as u8,
        255,
    ]
}

fn apply_thumbnail_border(rgba: &mut [u8], w: u32, h: u32) {
    let w_us = w as usize;
    let h_us = h as usize;
    if w_us < 2 || h_us < 2 || rgba.len() < w_us * h_us * 4 {
        return;
    }
    const BORDER: [u8; 4] = [62, 62, 72, 255];
    for x in 0..w_us {
        let top = x * 4;
        rgba[top..top + 4].copy_from_slice(&BORDER);
        let bot = ((h_us - 1) * w_us + x) * 4;
        rgba[bot..bot + 4].copy_from_slice(&BORDER);
    }
    for y in 0..h_us {
        let left = (y * w_us) * 4;
        rgba[left..left + 4].copy_from_slice(&BORDER);
        let right = (y * w_us + (w_us - 1)) * 4;
        rgba[right..right + 4].copy_from_slice(&BORDER);
    }
}

/// Nearest-neighbor sample ARGB layer pixels into an opaque framed RGBA8 thumbnail
/// (integer-upscaled for small canvases, composited over a bright gray-white transparency
/// checkerboard with a crisp 1px border).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render_argb_thumbnail_rgba(
    pixels: &[u32],
    src_w: u32,
    src_h: u32,
    max_side: u32,
    checker_cell: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let cell = effective_checker_cell(dst_w, dst_h, checker_cell);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || pixels.len() < sw * sh {
        for y in 0..dh {
            for x in 0..dw {
                let px =
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell);
                let idx = (y * dw + x) * 4;
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
        apply_thumbnail_border(&mut out, dst_w, dst_h);
        return (dst_w, dst_h, out);
    }

    let sw64 = sw as u64;
    let sh64 = sh as u64;
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let mut x_map: Vec<usize> = Vec::with_capacity(dw);
    for x in 0..dw {
        let sx = ((((x as u64) * 2 + 1) * sw64) / (dw64 * 2)) as usize;
        x_map.push(sx.min(sw - 1));
    }

    for y in 0..dh {
        let sy = ((((y as u64) * 2 + 1) * sh64) / (dh64 * 2)) as usize;
        let src_row = sy.min(sh - 1) * sw;
        let dst_row = y * dw * 4;
        for (x, &sx) in x_map.iter().enumerate() {
            let p = pixels[src_row + sx];
            let a = ((p >> 24) & 0xff) as u8;
            let idx = dst_row + x * 4;
            if a == 255 {
                out[idx] = ((p >> 16) & 0xff) as u8;
                out[idx + 1] = ((p >> 8) & 0xff) as u8;
                out[idx + 2] = (p & 0xff) as u8;
                out[idx + 3] = 255;
            } else {
                let px = if a == 0 {
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell)
                } else {
                    blend_over_transparent_checker(
                        ((p >> 16) & 0xff) as f64,
                        ((p >> 8) & 0xff) as f64,
                        (p & 0xff) as f64,
                        a as f64,
                        x as u32,
                        y as u32,
                        cell,
                    )
                };
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }
    apply_thumbnail_border(&mut out, dst_w, dst_h);
    (dst_w, dst_h, out)
}

/// Nearest-neighbor sample composited RGBA8 pixels into an opaque framed RGBA8 thumbnail
/// for the Navigator panel (integer-upscaled for small canvases).
pub(crate) fn render_rgba_thumbnail_rgba(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
    checker_cell: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let cell = effective_checker_cell(dst_w, dst_h, checker_cell);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || src_rgba.len() < sw * sh * 4 {
        for y in 0..dh {
            for x in 0..dw {
                let px =
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell);
                let idx = (y * dw + x) * 4;
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
        apply_thumbnail_border(&mut out, dst_w, dst_h);
        return (dst_w, dst_h, out);
    }

    let sw64 = sw as u64;
    let sh64 = sh as u64;
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let mut x_map: Vec<usize> = Vec::with_capacity(dw);
    for x in 0..dw {
        let sx = ((((x as u64) * 2 + 1) * sw64) / (dw64 * 2)) as usize;
        x_map.push(sx.min(sw - 1) * 4);
    }

    for y in 0..dh {
        let sy = ((((y as u64) * 2 + 1) * sh64) / (dh64 * 2)) as usize;
        let src_row = sy.min(sh - 1) * sw * 4;
        let dst_row = y * dw * 4;
        for (x, &sx_off) in x_map.iter().enumerate() {
            let s = src_row + sx_off;
            let a = src_rgba[s + 3];
            let idx = dst_row + x * 4;
            if a == 255 {
                out[idx..idx + 4].copy_from_slice(&src_rgba[s..s + 4]);
            } else {
                let px = if a == 0 {
                    blend_over_transparent_checker(0.0, 0.0, 0.0, 0.0, x as u32, y as u32, cell)
                } else {
                    blend_over_transparent_checker(
                        src_rgba[s] as f64,
                        src_rgba[s + 1] as f64,
                        src_rgba[s + 2] as f64,
                        a as f64,
                        x as u32,
                        y as u32,
                        cell,
                    )
                };
                out[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }
    apply_thumbnail_border(&mut out, dst_w, dst_h);
    (dst_w, dst_h, out)
}

/// Ultra-fast nearest-neighbor strided sampling of composited RGBA8 into a target thumbnail grid
/// (supports both proportional downscale and integer upscale for small pixel canvases) so
/// background thumbnail workers never clone the full 8–32MB composite buffer under lock.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn sample_rgba_thumbnail_strided(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut sampled = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || src_rgba.len() < sw * sh * 4 {
        return (dst_w, dst_h, sampled);
    }
    let sw64 = sw as u64;
    let sh64 = sh as u64;
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let mut x_map: Vec<usize> = Vec::with_capacity(dw);
    for x in 0..dw {
        let sx = ((((x as u64) * 2 + 1) * sw64) / (dw64 * 2)) as usize;
        x_map.push(sx.min(sw - 1) * 4);
    }
    for y in 0..dh {
        let sy = ((((y as u64) * 2 + 1) * sh64) / (dh64 * 2)) as usize;
        let src_row = sy.min(sh - 1) * sw * 4;
        let dst_row = y * dw * 4;
        for (x, &sx_off) in x_map.iter().enumerate() {
            let s = src_row + sx_off;
            let d = dst_row + x * 4;
            sampled[d..d + 4].copy_from_slice(&src_rgba[s..s + 4]);
        }
    }
    (dst_w, dst_h, sampled)
}

/// Compute raw thumbnail dimensions that strictly downscale large canvases (`src_max > max_side`)
/// and NEVER upscale small pixel-art canvases (`src_max <= max_side`).
#[inline]
fn raw_thumbnail_dimensions_nearest(src_w: u32, src_h: u32, max_side: u32) -> (u32, u32) {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let max_side = max_side.max(1);
    let src_max = sw.max(sh);
    if src_max > max_side {
        let scale = max_side as f64 / src_max as f64;
        (
            ((sw as f64 * scale).round() as u32).max(1),
            ((sh as f64 * scale).round() as u32).max(1),
        )
    } else {
        (sw, sh)
    }
}

struct BoxSpan {
    start: usize,
    end: usize,
    w_first: u64,
    w_last: u64,
}

/// Precompute exact rational 1D box-filter spans mapping `[0..dst_len)` onto `[0..src_len)`.
/// Each span covers source indices `start..=end` with integer weights scaled by `dst_len`:
/// - `start` has weight `w_first`
/// - interior indices `(start + 1)..end` each have weight `dst_len`
/// - `end` (when `end > start`) has weight `w_last`
/// The sum of weights for every destination index is identically `src_len`.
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

/// Raw RGBA8 thumbnail sampler from straight ARGB32 layer pixels:
/// - Small canvases (`src_w.max(src_h) <= max_side`, `dw == sw && dh == sh`): exact 1:1 copy
///   (preserves razor-sharp pixel art with zero interpolation).
/// - Large canvases (`dw < sw || dh < sh`): exact premultiplied-alpha Box/Area averaging filter
///   so 1px fine lines remain continuous without broken gaps or alpha fringing.
/// - Preserves full straight Alpha channel without baking any checkerboard or border.
pub(crate) fn sample_argb_raw_nearest(
    pixels: &[u32],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    sample_argb_rows(pixels, None, src_w, src_h, max_side)
}

impl LayerPixels {
    pub(crate) fn thumbnail(&self, w: u32, h: u32) -> (u32, u32, Vec<u8>) {
        if w.max(h) > LAYER_THUMB_MAX_SIDE
            && let Some(tiles) = self.tiles(w, h)
        {
            sample_argb_rows(&[], Some(tiles), w, h, LAYER_THUMB_MAX_SIDE)
        } else {
            sample_argb_raw_nearest(self, w, h, LAYER_THUMB_MAX_SIDE)
        }
    }
}

fn sample_argb_rows(
    pixels: &[u32],
    tiles: Option<&sparse_pixels::Tiles>,
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = raw_thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || tiles.is_none() && pixels.len() < sw * sh {
        return (dst_w, dst_h, out);
    }
    if dw == sw && dh == sh {
        for (i, &p) in pixels[..sw * sh].iter().enumerate() {
            let off = i * 4;
            out[off] = ((p >> 16) & 0xff) as u8;
            out[off + 1] = ((p >> 8) & 0xff) as u8;
            out[off + 2] = (p & 0xff) as u8;
            out[off + 3] = ((p >> 24) & 0xff) as u8;
        }
        return (dst_w, dst_h, out);
    }

    let mut scratch = if tiles.is_some() {
        vec![0; sw]
    } else {
        Vec::new()
    };
    let x_spans = build_box_spans(sw, dw);
    let y_spans = build_box_spans(sh, dh);
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let total_w = (sw as u64) * (sh as u64);
    let half_total_w = total_w / 2;

    let mut acc_r = vec![0u64; dw];
    let mut acc_g = vec![0u64; dw];
    let mut acc_b = vec![0u64; dw];
    let mut acc_a = vec![0u64; dw];

    for (dy, ys) in y_spans.iter().enumerate() {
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
            let src_row = if let Some(t) = tiles {
                t.row(sy, &mut scratch);
                &scratch[..]
            } else {
                &pixels[sy * sw..(sy + 1) * sw]
            };
            for (dx, xs) in x_spans.iter().enumerate() {
                let mut hr = 0u64;
                let mut hg = 0u64;
                let mut hb = 0u64;
                let mut ha = 0u64;

                let p0 = src_row[xs.start];
                let a0 = ((p0 >> 24) & 0xff) as u64;
                if a0 != 0 {
                    let wa = a0 * xs.w_first;
                    hr += (((p0 >> 16) & 0xff) as u64) * wa;
                    hg += (((p0 >> 8) & 0xff) as u64) * wa;
                    hb += ((p0 & 0xff) as u64) * wa;
                    ha += wa;
                }

                if xs.end > xs.start {
                    if xs.end > xs.start + 1 {
                        let mut mr = 0u64;
                        let mut mg = 0u64;
                        let mut mb = 0u64;
                        let mut ma = 0u64;
                        for &p in &src_row[(xs.start + 1)..xs.end] {
                            let a = ((p >> 24) & 0xff) as u64;
                            if a != 0 {
                                mr += (((p >> 16) & 0xff) as u64) * a;
                                mg += (((p >> 8) & 0xff) as u64) * a;
                                mb += ((p & 0xff) as u64) * a;
                                ma += a;
                            }
                        }
                        hr += mr * dw64;
                        hg += mg * dw64;
                        hb += mb * dw64;
                        ha += ma * dw64;
                    }
                    let p1 = src_row[xs.end];
                    let a1 = ((p1 >> 24) & 0xff) as u64;
                    if a1 != 0 {
                        let wa = a1 * xs.w_last;
                        hr += (((p1 >> 16) & 0xff) as u64) * wa;
                        hg += (((p1 >> 8) & 0xff) as u64) * wa;
                        hb += ((p1 & 0xff) as u64) * wa;
                        ha += wa;
                    }
                }

                acc_r[dx] += hr * wy;
                acc_g[dx] += hg * wy;
                acc_b[dx] += hb * wy;
                acc_a[dx] += ha * wy;
            }
        }

        let dst_row = dy * dw * 4;
        for dx in 0..dw {
            let sum_a = acc_a[dx];
            let out_a = ((sum_a + half_total_w) / total_w).min(255) as u8;
            let off = dst_row + dx * 4;
            if out_a == 0 || sum_a == 0 {
                out[off] = 0;
                out[off + 1] = 0;
                out[off + 2] = 0;
                out[off + 3] = 0;
            } else {
                let half_a = sum_a / 2;
                out[off] = ((acc_r[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 1] = ((acc_g[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 2] = ((acc_b[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 3] = out_a;
            }
        }
    }
    (dst_w, dst_h, out)
}

/// Raw RGBA8 thumbnail sampler from composited straight RGBA8 pixels:
/// - Small canvases (`src_w.max(src_h) <= max_side`, `dw == sw && dh == sh`): exact 1:1 copy
///   (preserves razor-sharp pixel art with zero interpolation).
/// - Large canvases (`dw < sw || dh < sh`): exact premultiplied-alpha Box/Area averaging filter
///   so 1px fine lines remain continuous without broken gaps or alpha fringing.
/// - Preserves full straight Alpha channel without baking any checkerboard or border.
pub(crate) fn sample_rgba_raw_nearest(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    sample_display::<false>(src_rgba, src_w, src_h, max_side)
}

fn sample_display<const BGRA_PREMUL: bool>(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_side: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = raw_thumbnail_dimensions_nearest(src_w, src_h, max_side);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if sw == 0 || sh == 0 || src_rgba.len() < sw * sh * 4 {
        return (dst_w, dst_h, vec![0u8; dw * dh * 4]);
    }
    if !BGRA_PREMUL && dw == sw && dh == sh {
        return (dst_w, dst_h, src_rgba[..sw * sh * 4].to_vec());
    }

    let mut out = vec![0u8; dw * dh * 4];
    let x_spans = build_box_spans(sw, dw);
    let y_spans = build_box_spans(sh, dh);
    let dw64 = dw as u64;
    let dh64 = dh as u64;
    let total_w = (sw as u64) * (sh as u64);
    let half_total_w = total_w / 2;

    let mut acc_r = vec![0u64; dw];
    let mut acc_g = vec![0u64; dw];
    let mut acc_b = vec![0u64; dw];
    let mut acc_a = vec![0u64; dw];

    for (dy, ys) in y_spans.iter().enumerate() {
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
            let src_row = &src_rgba[sy * sw * 4..(sy + 1) * sw * 4];
            for (dx, xs) in x_spans.iter().enumerate() {
                let mut hr = 0u64;
                let mut hg = 0u64;
                let mut hb = 0u64;
                let mut ha = 0u64;

                let o0 = xs.start * 4;
                let a0 = src_row[o0 + 3] as u64;
                if a0 != 0 {
                    let wa = (if BGRA_PREMUL { 255 } else { a0 }) * xs.w_first;
                    hr += (src_row[o0] as u64) * wa;
                    hg += (src_row[o0 + 1] as u64) * wa;
                    hb += (src_row[o0 + 2] as u64) * wa;
                    ha += a0 * xs.w_first;
                }

                if xs.end > xs.start {
                    if xs.end > xs.start + 1 {
                        let mut mr = 0u64;
                        let mut mg = 0u64;
                        let mut mb = 0u64;
                        let mut ma = 0u64;
                        let mid = &src_row[(xs.start + 1) * 4..xs.end * 4];
                        for px in mid.chunks_exact(4) {
                            let a = px[3] as u64;
                            if a != 0 {
                                let alpha = if BGRA_PREMUL { 255 } else { a };
                                mr += (px[0] as u64) * alpha;
                                mg += (px[1] as u64) * alpha;
                                mb += (px[2] as u64) * alpha;
                                ma += a;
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
                        let wa = (if BGRA_PREMUL { 255 } else { a1 }) * xs.w_last;
                        hr += (src_row[o1] as u64) * wa;
                        hg += (src_row[o1 + 1] as u64) * wa;
                        hb += (src_row[o1 + 2] as u64) * wa;
                        ha += a1 * xs.w_last;
                    }
                }

                acc_r[dx] += hr * wy;
                acc_g[dx] += hg * wy;
                acc_b[dx] += hb * wy;
                acc_a[dx] += ha * wy;
            }
        }

        let dst_row = dy * dw * 4;
        for dx in 0..dw {
            let sum_a = acc_a[dx];
            let out_a = ((sum_a + half_total_w) / total_w).min(255) as u8;
            let off = dst_row + dx * 4;
            if out_a == 0 || sum_a == 0 {
                out[off] = 0;
                out[off + 1] = 0;
                out[off + 2] = 0;
                out[off + 3] = 0;
            } else {
                let half_a = sum_a / 2;
                out[off + if BGRA_PREMUL { 2 } else { 0 }] =
                    ((acc_r[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 1] = ((acc_g[dx] + half_a) / sum_a).min(255) as u8;
                out[off + if BGRA_PREMUL { 0 } else { 2 }] =
                    ((acc_b[dx] + half_a) / sum_a).min(255) as u8;
                out[off + 3] = out_a;
            }
        }
    }
    (dst_w, dst_h, out)
}

/// Build an opaque framed fallback thumbnail (checkerboard + 1px border, integer-upscaled for
/// small pixel art) directly from pre-sampled raw RGBA pixels without re-reading the full canvas.
pub(crate) fn render_fallback_thumbnail_from_raw(
    raw_rgba: &[u8],
    raw_w: u32,
    raw_h: u32,
    max_side: u32,
    checker_cell: u32,
) -> (u32, u32, Vec<u8>) {
    let (fb_w, fb_h) = thumbnail_dimensions_nearest(raw_w, raw_h, max_side);
    if fb_w == raw_w && fb_h == raw_h {
        let mut fb_rgba = raw_rgba.to_vec();
        finalize_sampled_rgba_thumbnail(&mut fb_rgba, fb_w, fb_h, checker_cell);
        (fb_w, fb_h, fb_rgba)
    } else {
        render_rgba_thumbnail_rgba(raw_rgba, raw_w, raw_h, max_side, checker_cell)
    }
}

/// Composite bright transparency checkerboard + 1px crisp border onto a pre-sampled thumbnail grid
/// completely outside any `CoreState` lock.
pub(crate) fn finalize_sampled_rgba_thumbnail(
    sampled: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    checker_cell: u32,
) {
    let cell = effective_checker_cell(dst_w, dst_h, checker_cell);
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if sampled.len() < dw * dh * 4 {
        return;
    }
    for y in 0..dh {
        let row = y * dw * 4;
        for x in 0..dw {
            let off = row + x * 4;
            let a = sampled[off + 3];
            if a == 255 {
                continue;
            }
            let px = blend_over_transparent_checker(
                sampled[off] as f64,
                sampled[off + 1] as f64,
                sampled[off + 2] as f64,
                a as f64,
                x as u32,
                y as u32,
                cell,
            );
            sampled[off..off + 4].copy_from_slice(&px);
        }
    }
    apply_thumbnail_border(sampled, dst_w, dst_h);
}
