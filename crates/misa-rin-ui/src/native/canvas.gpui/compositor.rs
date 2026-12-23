use bern_gpui::gpui;
use misa_rin_core::native_bridge;
use std::sync::Arc;

/// Maximum pixel dimension along either axis for the CPU viewport composite
/// `RenderImage`, keeping memory bounded and pan/zoom/brush redraws fluid.
const MAX_COMPOSITE_DIM: u32 = 2048;

/// Maximum mip level for box-filtered downscaling (`2^5 = 32x` reduction).
const MAX_MIP_LEVEL: usize = 5;

struct MipLevel {
    width: u32,
    height: u32,
    bgra_premul: Vec<u8>,
    dirty: Option<(u32, u32, u32, u32)>,
    full_dirty: bool,
}

/// Persistent Premultiplied BGRA8 canvas pixel backing updated incrementally
/// from `misa-rin-core` via `misarin_bridge_pull_dirty_bgra_premul`, paired
/// with an incremental 2x box-filtered mip chain for high-quality downscaling.
pub(super) struct SourceCanvasCache {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bgra_premul: Vec<u8>,
    pub(super) has_pixels: bool,
    pub(super) last_pixel_rev: u64,
    dirty_rect: Option<(u32, u32, u32, u32)>,
    dirty_full: bool,
    dirty_buf: Vec<u8>,
    mips: Vec<MipLevel>,
}

impl SourceCanvasCache {
    pub(super) fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            bgra_premul: Vec::new(),
            has_pixels: false,
            last_pixel_rev: 0,
            dirty_rect: None,
            dirty_full: false,
            dirty_buf: Vec::new(),
            mips: Vec::new(),
        }
    }

    /// Pull localized dirty Premultiplied BGRA8 rectangle (or full canvas on
    /// first load / dimension change). Returns `true` when backing pixels updated.
    pub(super) fn pull_dirty_if_needed(&mut self) -> bool {
        let pix_rev = native_bridge::poll_pixel_revision();
        if self.has_pixels && pix_rev == self.last_pixel_rev {
            return false;
        }
        if !self.has_pixels {
            let _ = native_bridge::misarin_bridge_invalidate_present();
        }

        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let mut rx: u32 = 0;
        let mut ry: u32 = 0;
        let mut rw: u32 = 0;
        let mut rh: u32 = 0;
        let mut out_pix_rev: u64 = pix_rev;

        let mut status = self.call_pull_dirty(
            &mut out_w,
            &mut out_h,
            &mut rx,
            &mut ry,
            &mut rw,
            &mut rh,
            &mut out_pix_rev,
        );

        if status == 0 {
            self.last_pixel_rev = out_pix_rev;
            return false;
        }
        if status < 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
            return false;
        }

        let size_changed = !self.has_pixels || self.width != out_w || self.height != out_h;
        if size_changed && status == 1 {
            // Canvas dimensions changed while receiving only a partial rect;
            // invalidate present state and pull a clean full frame.
            let _ = native_bridge::misarin_bridge_invalidate_present();
            status = self.call_pull_dirty(
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            );
            if status <= 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
                return false;
            }
        }

        let Some(total_bytes) = (out_w as usize)
            .checked_mul(out_h as usize)
            .and_then(|px| px.checked_mul(4))
        else {
            return false;
        };

        let reallocated = !self.has_pixels
            || self.width != out_w
            || self.height != out_h
            || self.bgra_premul.len() != total_bytes;
        if reallocated {
            self.bgra_premul.resize(total_bytes, 0);
            self.width = out_w;
            self.height = out_h;
            self.mips.clear();
        }

        let copy_x = (rx as usize).min(out_w as usize);
        let copy_y = (ry as usize).min(out_h as usize);
        let copy_w = (rw as usize).min((out_w as usize).saturating_sub(copy_x));
        let copy_h = (rh as usize).min((out_h as usize).saturating_sub(copy_y));
        let src_stride = (rw as usize) * 4;
        let dst_stride = (out_w as usize) * 4;
        let copy_bytes = copy_w * 4;

        if copy_w > 0 && copy_h > 0 && self.dirty_buf.len() >= copy_h * src_stride {
            for row in 0..copy_h {
                let src_off = row * src_stride;
                let dst_off = (copy_y + row) * dst_stride + copy_x * 4;
                if dst_off + copy_bytes > self.bgra_premul.len() {
                    break;
                }
                self.bgra_premul[dst_off..dst_off + copy_bytes]
                    .copy_from_slice(&self.dirty_buf[src_off..src_off + copy_bytes]);
            }
        }

        self.has_pixels = true;
        self.last_pixel_rev = out_pix_rev;
        if reallocated || status == 2 {
            self.dirty_full = true;
            self.dirty_rect = None;
            self.mark_mips_full_dirty();
        } else if copy_w > 0 && copy_h > 0 {
            let rect = (copy_x as u32, copy_y as u32, copy_w as u32, copy_h as u32);
            if !self.dirty_full {
                self.dirty_rect = Some(match self.dirty_rect {
                    None => rect,
                    Some((ox, oy, ow, oh)) => {
                        let x0 = ox.min(rect.0);
                        let y0 = oy.min(rect.1);
                        let x1 = ox.saturating_add(ow).max(rect.0.saturating_add(rect.2));
                        let y1 = oy.saturating_add(oh).max(rect.1.saturating_add(rect.3));
                        (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
                    }
                });
            }
            self.mark_mips_dirty_rect(copy_x as u32, copy_y as u32, copy_w as u32, copy_h as u32);
        } else if !self.dirty_full && self.dirty_rect.is_none() {
            self.dirty_full = true;
        }
        true
    }

    /// Return and clear the accumulated dirty area since the last presented frame.
    pub(super) fn take_dirty(&mut self) -> Option<(Option<(u32, u32, u32, u32)>, bool)> {
        if !self.dirty_full && self.dirty_rect.is_none() {
            return None;
        }
        let dirty = (self.dirty_rect, self.dirty_full);
        self.dirty_rect = None;
        self.dirty_full = false;
        Some(dirty)
    }

    #[allow(clippy::too_many_arguments)]
    fn call_pull_dirty(
        &mut self,
        out_w: &mut u32,
        out_h: &mut u32,
        rx: &mut u32,
        ry: &mut u32,
        rw: &mut u32,
        rh: &mut u32,
        out_pix_rev: &mut u64,
    ) -> i32 {
        let mut status = if self.dirty_buf.is_empty() {
            native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                std::ptr::null_mut(),
                0,
                out_w,
                out_h,
                rx,
                ry,
                rw,
                rh,
                out_pix_rev,
            )
        } else {
            native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                out_w,
                out_h,
                rx,
                ry,
                rw,
                rh,
                out_pix_rev,
            )
        };
        if status < 0 {
            let required = (-status) as usize;
            if required > self.dirty_buf.len() {
                self.dirty_buf.resize(required, 0);
            }
            status = native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                out_w,
                out_h,
                rx,
                ry,
                rw,
                rh,
                out_pix_rev,
            );
        }
        status
    }

    fn mark_mips_full_dirty(&mut self) {
        for mip in &mut self.mips {
            mip.full_dirty = true;
            mip.dirty = None;
        }
    }

    fn mark_mips_dirty_rect(&mut self, x: u32, y: u32, w: u32, h: u32) {
        let mut cx = x;
        let mut cy = y;
        let mut cw = w;
        let mut ch = h;
        for mip in &mut self.mips {
            let x0 = cx / 2;
            let y0 = cy / 2;
            let x1 = (cx.saturating_add(cw)).div_ceil(2).min(mip.width);
            let y1 = (cy.saturating_add(ch)).div_ceil(2).min(mip.height);
            let mw = x1.saturating_sub(x0);
            let mh = y1.saturating_sub(y0);
            if mw > 0 && mh > 0 && !mip.full_dirty {
                mip.dirty = match mip.dirty {
                    None => Some((x0, y0, mw, mh)),
                    Some((ox, oy, ow, oh)) => {
                        let nx0 = ox.min(x0);
                        let ny0 = oy.min(y0);
                        let nx1 = ox.saturating_add(ow).max(x0.saturating_add(mw));
                        let ny1 = oy.saturating_add(oh).max(y0.saturating_add(mh));
                        Some((nx0, ny0, nx1.saturating_sub(nx0), ny1.saturating_sub(ny0)))
                    }
                };
            }
            cx = x0;
            cy = y0;
            cw = mw;
            ch = mh;
        }
    }

    /// Ensure mip level `1..=MAX_MIP_LEVEL` is allocated and up to date, then
    /// return `(width, height, bgra_premul_slice)`.
    fn ensure_mip_level(&mut self, level: usize) -> Option<(u32, u32, &[u8])> {
        if !self.has_pixels || self.width < 2 || self.height < 2 || level == 0 {
            return None;
        }
        let target = level.min(MAX_MIP_LEVEL);
        while self.mips.len() < target {
            let (pw, ph) = self
                .mips
                .last()
                .map(|m| (m.width, m.height))
                .unwrap_or((self.width, self.height));
            let mw = (pw / 2).max(1);
            let mh = (ph / 2).max(1);
            self.mips.push(MipLevel {
                width: mw,
                height: mh,
                bgra_premul: vec![0u8; (mw as usize) * (mh as usize) * 4],
                dirty: None,
                full_dirty: true,
            });
        }

        for idx in 0..target {
            let (full, rect) = (self.mips[idx].full_dirty, self.mips[idx].dirty);
            if !full && rect.is_none() {
                continue;
            }
            let (dx, dy, dw, dh) = if full {
                (0, 0, self.mips[idx].width, self.mips[idx].height)
            } else {
                rect.unwrap()
            };
            if idx == 0 {
                let src = &self.bgra_premul;
                let sw = self.width;
                let sh = self.height;
                let dst = &mut self.mips[0];
                downsample_box_2x(
                    src,
                    sw,
                    sh,
                    &mut dst.bgra_premul,
                    dst.width,
                    dst.height,
                    dx,
                    dy,
                    dw,
                    dh,
                );
                dst.full_dirty = false;
                dst.dirty = None;
            } else {
                let (left, right) = self.mips.split_at_mut(idx);
                let prev = &left[idx - 1];
                let dst = &mut right[0];
                downsample_box_2x(
                    &prev.bgra_premul,
                    prev.width,
                    prev.height,
                    &mut dst.bgra_premul,
                    dst.width,
                    dst.height,
                    dx,
                    dy,
                    dw,
                    dh,
                );
                dst.full_dirty = false;
                dst.dirty = None;
            }
        }

        let mip = &self.mips[target - 1];
        Some((mip.width, mip.height, mip.bgra_premul.as_slice()))
    }
}

#[allow(clippy::too_many_arguments)]
fn downsample_box_2x(
    src: &[u8],
    sw: u32,
    sh: u32,
    dst: &mut [u8],
    dw: u32,
    dh: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) {
    let sw_us = sw as usize;
    let sh_us = sh as usize;
    let dw_us = dw as usize;
    let x_end = rx.saturating_add(rw).min(dw) as usize;
    let y_end = ry.saturating_add(rh).min(dh) as usize;

    for y in (ry as usize)..y_end {
        let sy0 = (y * 2).min(sh_us - 1);
        let sy1 = (sy0 + 1).min(sh_us - 1);
        let row0 = sy0 * sw_us * 4;
        let row1 = sy1 * sw_us * 4;
        let dst_row = y * dw_us * 4;
        for x in (rx as usize)..x_end {
            let sx0 = (x * 2).min(sw_us - 1);
            let sx1 = (sx0 + 1).min(sw_us - 1);
            let i00 = row0 + sx0 * 4;
            let i10 = row0 + sx1 * 4;
            let i01 = row1 + sx0 * 4;
            let i11 = row1 + sx1 * 4;
            let d = dst_row + x * 4;
            for c in 0..4 {
                let sum = src[i00 + c] as u32
                    + src[i10 + c] as u32
                    + src[i01 + c] as u32
                    + src[i11 + c] as u32;
                dst[d + c] = ((sum + 2) >> 2) as u8;
            }
        }
    }
}

struct MipView<'a> {
    pixels: &'a [u8],
    scale_x: f64,
    scale_y: f64,
    max_x: i32,
    max_y: i32,
    stride: usize,
}

impl<'a> MipView<'a> {
    fn new(pixels: &'a [u8], width: u32, height: u32, cw: f64, ch: f64) -> Option<Self> {
        if width == 0 || height == 0 || cw <= 0.0 || ch <= 0.0 {
            return None;
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))?;
        if pixels.len() < len {
            return None;
        }
        Some(Self {
            pixels,
            scale_x: width as f64 / cw,
            scale_y: height as f64 / ch,
            max_x: width.saturating_sub(1) as i32,
            max_y: height.saturating_sub(1) as i32,
            stride: (width as usize) * 4,
        })
    }

    #[inline]
    fn sample_bilinear(&self, cx: f64, cy: f64) -> (u32, u32, u32, u32) {
        let sx = cx * self.scale_x - 0.5;
        let sy = cy * self.scale_y - 0.5;
        let x_i = sx.floor() as i32;
        let y_i = sy.floor() as i32;
        let fx = ((sx - x_i as f64) * 256.0).clamp(0.0, 256.0) as u32;
        let fy = ((sy - y_i as f64) * 256.0).clamp(0.0, 256.0) as u32;
        let ifx = 256 - fx;
        let ify = 256 - fy;

        let sx0 = x_i.clamp(0, self.max_x) as usize;
        let sx1 = (x_i + 1).clamp(0, self.max_x) as usize;
        let sy0 = y_i.clamp(0, self.max_y) as usize;
        let sy1 = (y_i + 1).clamp(0, self.max_y) as usize;

        let r0 = sy0 * self.stride;
        let r1 = sy1 * self.stride;
        let p00 = r0 + sx0 * 4;
        let p10 = r0 + sx1 * 4;
        let p01 = r1 + sx0 * 4;
        let p11 = r1 + sx1 * 4;

        let w00 = ifx * ify;
        let w10 = fx * ify;
        let w01 = ifx * fy;
        let w11 = fx * fy;
        let pixels = self.pixels;

        let b = ((pixels[p00] as u32 * w00
            + pixels[p10] as u32 * w10
            + pixels[p01] as u32 * w01
            + pixels[p11] as u32 * w11
            + 32768)
            >> 16) as u32;
        let g = ((pixels[p00 + 1] as u32 * w00
            + pixels[p10 + 1] as u32 * w10
            + pixels[p01 + 1] as u32 * w01
            + pixels[p11 + 1] as u32 * w11
            + 32768)
            >> 16) as u32;
        let r = ((pixels[p00 + 2] as u32 * w00
            + pixels[p10 + 2] as u32 * w10
            + pixels[p01 + 2] as u32 * w01
            + pixels[p11 + 2] as u32 * w11
            + 32768)
            >> 16) as u32;
        let a = ((pixels[p00 + 3] as u32 * w00
            + pixels[p10 + 3] as u32 * w10
            + pixels[p01 + 3] as u32 * w01
            + pixels[p11 + 3] as u32 * w11
            + 32768)
            >> 16) as u32;
        (b, g, r, a)
    }

    #[inline]
    fn sample_nearest(&self, cx: f64, cy: f64) -> (u32, u32, u32, u32) {
        let sx = ((cx * self.scale_x).floor() as i32).clamp(0, self.max_x) as usize;
        let sy = ((cy * self.scale_y).floor() as i32).clamp(0, self.max_y) as usize;
        let idx = sy * self.stride + sx * 4;
        (
            self.pixels[idx] as u32,
            self.pixels[idx + 1] as u32,
            self.pixels[idx + 2] as u32,
            self.pixels[idx + 3] as u32,
        )
    }
}

/// Select the two adjacent mip levels and blend weight for trilinear sampling.
/// Returns `(lo, hi, frac)` where `frac` is the weight of `hi`; scales >= 1.0
/// stay on mip 0 with no blend.
fn mip_lod_levels(effective_scale: f64) -> (usize, usize, f64) {
    if !effective_scale.is_finite() || effective_scale <= 0.0 || effective_scale >= 1.0 {
        return (0, 0, 0.0);
    }
    let lod = (1.0 / effective_scale)
        .log2()
        .clamp(0.0, MAX_MIP_LEVEL as f64);
    let lo = lod.floor() as usize;
    let hi = (lo + 1).min(MAX_MIP_LEVEL);
    let frac = lod - lo as f64;
    (lo, hi, frac)
}

fn mip_view_for<'a>(
    source: &'a SourceCanvasCache,
    level: usize,
    cw: f64,
    ch: f64,
) -> Option<MipView<'a>> {
    if level == 0 {
        MipView::new(&source.bgra_premul, source.width, source.height, cw, ch)
    } else {
        let mip = source.mips.get(level - 1)?;
        MipView::new(&mip.bgra_premul, mip.width, mip.height, cw, ch)
    }
}

/// Exact parity with `canvas.gtk.rs::resolve_canvas_filter_tier`:
/// - `0`: Nearest
/// - `1`: Bilinear
/// - `2`: Mip-filtered Bilinear (smooth downscale)
pub(super) fn resolve_canvas_filter_tier(
    mode: i64,
    effective_scale: f64,
    cw: u32,
    ch: u32,
    rotation_deg: f64,
) -> u8 {
    if mode == 2 {
        return 0;
    }
    let rot_rem = ((rotation_deg % 90.0) + 90.0) % 90.0;
    let is_orthogonal = rot_rem < 0.05 || rot_rem > 89.95;
    let is_exact_one_to_one = is_orthogonal && (effective_scale - 1.0).abs() < 0.01;
    if mode == 0 && cw.max(ch) <= 512 {
        return 0;
    }
    if effective_scale >= 2.0 {
        return 0;
    }
    if is_exact_one_to_one {
        return 0;
    }
    if effective_scale < 1.0 {
        return 2;
    }
    1
}

/// Maximum output dimension of a single cached viewport tile.
const TILE_SIZE: u32 = 256;

fn mark_dirty_tile_flags(
    flags: &mut [bool],
    cols: u32,
    rows: u32,
    sx0: u32,
    sy0: u32,
    sx1: u32,
    sy1: u32,
) {
    if cols == 0 || rows == 0 || sx0 >= sx1 || sy0 >= sy1 {
        return;
    }
    let col0 = (sx0 / TILE_SIZE).min(cols - 1) as usize;
    let row0 = (sy0 / TILE_SIZE).min(rows - 1) as usize;
    let col1 = (sx1.saturating_sub(1) / TILE_SIZE).min(cols - 1) as usize;
    let row1 = (sy1.saturating_sub(1) / TILE_SIZE).min(rows - 1) as usize;
    for row in row0..=row1 {
        for col in col0..=col1 {
            if let Some(flag) = flags.get_mut(row * cols as usize + col) {
                *flag = true;
            }
        }
    }
}

/// Pixel dimensions of the CPU viewport composite for a logical paint area.
/// High-DPI or large viewports are uniformly capped to `MAX_COMPOSITE_DIM`, so
/// the effective output scale can be lower than the window scale factor.
pub(super) fn composite_output_dimensions(
    paint_w: f64,
    paint_h: f64,
    scale_factor: f64,
) -> (u32, u32) {
    let raw_w = (paint_w * scale_factor).round().max(1.0);
    let raw_h = (paint_h * scale_factor).round().max(1.0);
    let cap_scale = if raw_w.max(raw_h) > MAX_COMPOSITE_DIM as f64 {
        MAX_COMPOSITE_DIM as f64 / raw_w.max(raw_h)
    } else {
        1.0
    };
    let out_w = (raw_w * cap_scale).round().clamp(1.0, MAX_COMPOSITE_DIM as f64) as u32;
    let out_h = (raw_h * cap_scale).round().clamp(1.0, MAX_COMPOSITE_DIM as f64) as u32;
    (out_w, out_h)
}

/// Map an output-pixel rectangle from the cached composite back into logical
/// paint-area coordinates using the effective per-axis output scale.
/// Width/height are derived from adjacent `f32` boundaries so neighboring tiles
/// share an exact seam under fractional HiDPI or `MAX_COMPOSITE_DIM` capping.
pub(super) fn logical_rect_for_output_rect(
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    paint_w: f64,
    paint_h: f64,
    out_w: u32,
    out_h: u32,
) -> (f32, f32, f32, f32) {
    let scale_x = out_w as f64 / paint_w.max(1.0);
    let scale_y = out_h as f64 / paint_h.max(1.0);
    let x0 = (x as f64 / scale_x) as f32;
    let y0 = (y as f64 / scale_y) as f32;
    let x1 = ((x as f64 + w as f64) / scale_x) as f32;
    let y1 = ((y as f64 + h as f64) / scale_y) as f32;
    (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

fn dirty_output_rect(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(u32, u32, u32, u32)> {
    if rw == 0 || rh == 0 {
        return None;
    }
    let cw = p.canvas_w.max(1) as f64;
    let ch = p.canvas_h.max(1) as f64;
    let z = p.zoom.max(0.05);
    let center_x = p.paint_w * 0.5 + p.pan_x;
    let center_y = p.paint_h * 0.5 + p.pan_y;
    let (rot_sin, rot_cos) = p.rotation_deg.to_radians().sin_cos();
    let dpr_x = out_w as f64 / p.paint_w.max(1.0);
    let dpr_y = out_h as f64 / p.paint_h.max(1.0);

    let canvas_margin = 1.5;
    let x0_c = (rx as f64 - canvas_margin).max(0.0);
    let y0_c = (ry as f64 - canvas_margin).max(0.0);
    let x1_c = (rx as f64 + rw as f64 + canvas_margin).min(cw);
    let y1_c = (ry as f64 + rh as f64 + canvas_margin).min(ch);
    let corners = [(x0_c, y0_c), (x1_c, y0_c), (x1_c, y1_c), (x0_c, y1_c)];
    let mut min_bx = f64::INFINITY;
    let mut min_by = f64::INFINITY;
    let mut max_bx = f64::NEG_INFINITY;
    let mut max_by = f64::NEG_INFINITY;
    for (px, py) in corners {
        let ox = (px - cw * 0.5) * z;
        let oy = (py - ch * 0.5) * z;
        let lx = center_x + (ox * rot_cos - oy * rot_sin);
        let ly = center_y + (ox * rot_sin + oy * rot_cos);
        let bx = lx * dpr_x;
        let by = ly * dpr_y;
        min_bx = min_bx.min(bx);
        min_by = min_by.min(by);
        max_bx = max_bx.max(bx);
        max_by = max_by.max(by);
    }
    let screen_margin = 4.0;
    let sx0 = (min_bx.floor() - screen_margin).clamp(0.0, out_w as f64) as u32;
    let sy0 = (min_by.floor() - screen_margin).clamp(0.0, out_h as f64) as u32;
    let sx1 = (max_bx.ceil() + screen_margin).clamp(0.0, out_w as f64) as u32;
    let sy1 = (max_by.ceil() + screen_margin).clamp(0.0, out_h as f64) as u32;
    if sx0 >= sx1 || sy0 >= sy1 {
        return None;
    }
    Some((sx0, sy0, sx1, sy1))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ViewportBaseKey {
    out_w: u32,
    out_h: u32,
    paint_w_bits: u64,
    paint_h_bits: u64,
    canvas_w: u32,
    canvas_h: u32,
    has_pixels: bool,
    zoom_bits: u64,
    pan_x_bits: u64,
    pan_y_bits: u64,
    rot_bits: u64,
    show_pixel_grid: bool,
    filter_mode: i64,
    is_dark: bool,
    dark_canvas_rgb: u32,
}

pub(super) struct CompositeParams {
    pub(super) paint_w: f64,
    pub(super) paint_h: f64,
    pub(super) scale_factor: f64,
    pub(super) canvas_w: u32,
    pub(super) canvas_h: u32,
    pub(super) zoom: f64,
    pub(super) pan_x: f64,
    pub(super) pan_y: f64,
    pub(super) rotation_deg: f64,
    pub(super) show_pixel_grid: bool,
    pub(super) filter_mode: i64,
    pub(super) is_dark: bool,
    pub(super) dark_canvas_rgb: u32,
}

pub(super) struct PaintTile {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) image: Arc<gpui::RenderImage>,
}

struct CachedTile {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    /// Persistent locally-composited pixels for this tile so a stroke only
    /// repaints the dirty sub-rectangle instead of re-rasterizing all 256x256
    /// pixels with floating-point inverse transforms.
    buf: Vec<u8>,
    image: Arc<gpui::RenderImage>,
}

/// Tiled CPU viewport compositor producing cached opaque Straight BGRA8
/// `Arc<gpui::RenderImage>` tiles for the paintable canvas viewport.
///
/// Stroke updates only rebuild and upload tiles intersecting the dirty canvas
/// rectangle instead of re-rasterizing and uploading the whole viewport every
/// frame. Replaced tiles are dropped from the GPUI sprite atlas via
/// `window.drop_image`.
pub(super) struct ViewportCompositor {
    base_key: Option<ViewportBaseKey>,
    tiles: Vec<CachedTile>,
}

impl ViewportCompositor {
    pub(super) fn new() -> Self {
        Self {
            base_key: None,
            tiles: Vec::new(),
        }
    }

    pub(super) fn ensure_tiles(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        window: &mut gpui::Window,
    ) -> Vec<PaintTile> {
        if p.paint_w < 1.0 || p.paint_h < 1.0 {
            return Vec::new();
        }
        let (out_w, out_h) =
            composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);

        let z = p.zoom.max(0.05);
        let base_key = ViewportBaseKey {
            out_w,
            out_h,
            paint_w_bits: p.paint_w.to_bits(),
            paint_h_bits: p.paint_h.to_bits(),
            canvas_w: p.canvas_w.max(1),
            canvas_h: p.canvas_h.max(1),
            has_pixels: source.has_pixels,
            zoom_bits: z.to_bits(),
            pan_x_bits: p.pan_x.to_bits(),
            pan_y_bits: p.pan_y.to_bits(),
            rot_bits: p.rotation_deg.to_bits(),
            show_pixel_grid: p.show_pixel_grid,
            filter_mode: p.filter_mode,
            is_dark: p.is_dark,
            dark_canvas_rgb: p.dark_canvas_rgb,
        };

        let dirty = source.take_dirty();
        let cols = out_w.div_ceil(TILE_SIZE);
        let rows = out_h.div_ceil(TILE_SIZE);
        let expected_tiles = (cols as usize).saturating_mul(rows as usize);
        let base_changed = self.base_key != Some(base_key);
        let grid_changed = self.tiles.len() != expected_tiles;
        let rebuild_grid = base_changed || grid_changed;

        let mut dirty_flags = vec![false; expected_tiles];
        let mut dirty_full = false;
        let mut dirty_screen_rect = None;
        if rebuild_grid {
            dirty_flags.fill(true);
            dirty_full = true;
        } else if let Some((rect, full)) = dirty {
            if full {
                dirty_flags.fill(true);
                dirty_full = true;
            } else if let Some((rx, ry, rw, rh)) = rect {
                if let Some((sx0, sy0, sx1, sy1)) =
                    dirty_output_rect(p, out_w, out_h, rx, ry, rw, rh)
                {
                    dirty_screen_rect = Some((sx0, sy0, sx1, sy1));
                    mark_dirty_tile_flags(&mut dirty_flags, cols, rows, sx0, sy0, sx1, sy1);
                }
            }
        }

        if rebuild_grid {
            let mut reusable = if !grid_changed {
                std::mem::take(&mut self.tiles)
            } else {
                for old in self.tiles.drain(..) {
                    let _ = window.drop_image(old.image);
                }
                Vec::new()
            };
            let mut reusable_iter = reusable.drain(..);
            self.base_key = Some(base_key);
            self.tiles.reserve(expected_tiles);
            for row in 0..rows {
                for col in 0..cols {
                    let x = col * TILE_SIZE;
                    let y = row * TILE_SIZE;
                    let w = (out_w - x).min(TILE_SIZE);
                    let h = (out_h - y).min(TILE_SIZE);
                    let needed_bytes = w as usize * h as usize * 4;
                    let mut buf = if let Some(mut old) = reusable_iter.next() {
                        let _ = window.drop_image(old.image);
                        old.buf.resize(needed_bytes, 0);
                        old.buf
                    } else {
                        vec![0u8; needed_bytes]
                    };
                    Self::render_tile_region(
                        source,
                        p,
                        out_w,
                        out_h,
                        x,
                        y,
                        w,
                        h,
                        &mut buf,
                        (0, 0, w, h),
                        true,
                    );
                    let Some(image) = bern_gpui::bgra_render_image(w, h, buf.clone()) else {
                        self.base_key = None;
                        continue;
                    };
                    self.tiles.push(CachedTile {
                        x,
                        y,
                        w,
                        h,
                        buf,
                        image,
                    });
                }
            }
            for leftover in reusable_iter {
                let _ = window.drop_image(leftover.image);
            }
        } else {
            for (idx, dirty_tile) in dirty_flags.into_iter().enumerate() {
                if !dirty_tile {
                    continue;
                }
                let row = idx / cols as usize;
                let col = idx % cols as usize;
                let x = col as u32 * TILE_SIZE;
                let y = row as u32 * TILE_SIZE;
                let w = (out_w - x).min(TILE_SIZE);
                let h = (out_h - y).min(TILE_SIZE);
                let Some(tile) = self.tiles.get_mut(idx) else {
                    continue;
                };
                if tile.x != x || tile.y != y || tile.w != w || tile.h != h {
                    continue;
                }
                let region = if dirty_full || dirty_screen_rect.is_none() {
                    (0, 0, w, h)
                } else {
                    let (sx0, sy0, sx1, sy1) = dirty_screen_rect.unwrap();
                    let ix0 = sx0.max(x);
                    let iy0 = sy0.max(y);
                    let ix1 = sx1.min(x + w);
                    let iy1 = sy1.min(y + h);
                    if ix0 >= ix1 || iy0 >= iy1 {
                        continue;
                    }
                    (ix0 - x, iy0 - y, ix1 - ix0, iy1 - iy0)
                };
                Self::render_tile_region(
                    source,
                    p,
                    out_w,
                    out_h,
                    x,
                    y,
                    w,
                    h,
                    &mut tile.buf,
                    region,
                    dirty_full,
                );
                let Some(image) = bern_gpui::bgra_render_image(w, h, tile.buf.clone()) else {
                    self.base_key = None;
                    continue;
                };
                let old = std::mem::replace(&mut tile.image, image);
                let _ = window.drop_image(old);
            }
        }

        self.tiles
            .iter()
            .map(|tile| PaintTile {
                x: tile.x,
                y: tile.y,
                w: tile.w,
                h: tile.h,
                image: Arc::clone(&tile.image),
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tile_region(
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        tx: u32,
        ty: u32,
        tw: u32,
        th: u32,
        buf: &mut [u8],
        region: (u32, u32, u32, u32),
        fill_backdrop: bool,
    ) {
        let tile_w_us = tw as usize;
        let tile_h_us = th as usize;

        // 1. Backdrop & border colors (matching `gl_renderer.rs` / `canvas.gtk.rs`)
        let canvas_gray = (p.dark_canvas_rgb & 0xFF) as u8;
        let backdrop_bgra: [u8; 4] = if p.is_dark {
            [canvas_gray, canvas_gray, canvas_gray, 255]
        } else {
            [239, 236, 236, 255]
        };
        let border_bgra: [u8; 4] = if p.is_dark {
            let fg = canvas_gray.saturating_add(46);
            [fg, fg, fg, 255]
        } else {
            [198, 188, 188, 255]
        };

        // Fast row-based backdrop fill for new/rebuilt tiles. Partial updates
        // retain the already composited pixels outside the dirty region.
        let row_bytes = tile_w_us * 4;
        if fill_backdrop {
            for px in buf[..row_bytes].chunks_exact_mut(4) {
                px.copy_from_slice(&backdrop_bgra);
            }
            for row in 1..tile_h_us {
                let dst_start = row * row_bytes;
                let (first, rest) = buf.split_at_mut(dst_start);
                rest[..row_bytes].copy_from_slice(&first[..row_bytes]);
            }
        }

        let cw = p.canvas_w.max(1) as f64;
        let ch = p.canvas_h.max(1) as f64;
        let z = p.zoom.max(0.05);
        let inv_z = 1.0 / z;

        // Paint-local center (buffer (0,0) maps to view (RULER_SIZE, RULER_SIZE))
        let center_x = p.paint_w * 0.5 + p.pan_x;
        let center_y = p.paint_h * 0.5 + p.pan_y;
        let (rot_sin, rot_cos) = p.rotation_deg.to_radians().sin_cos();

        let dpr_x = out_w as f64 / p.paint_w.max(1.0);
        let dpr_y = out_h as f64 / p.paint_h.max(1.0);
        let inv_dpr_x = 1.0 / dpr_x;
        let inv_dpr_y = 1.0 / dpr_y;

        // Compute screen-space AABB of canvas + shadow + border in output buffer pixels
        let pad_logical = 6.0;
        let pad_c = pad_logical * inv_z;
        let corners_c = [
            (-pad_c, -pad_c),
            (cw + pad_c, -pad_c),
            (cw + pad_c, ch + pad_c + 3.0 * inv_z),
            (-pad_c, ch + pad_c + 3.0 * inv_z),
        ];
        let mut min_bx = f64::INFINITY;
        let mut min_by = f64::INFINITY;
        let mut max_bx = f64::NEG_INFINITY;
        let mut max_by = f64::NEG_INFINITY;
        for (px, py) in corners_c {
            let ox = (px - cw * 0.5) * z;
            let oy = (py - ch * 0.5) * z;
            let lx = center_x + (ox * rot_cos - oy * rot_sin);
            let ly = center_y + (ox * rot_sin + oy * rot_cos);
            let bx = lx * dpr_x;
            let by = ly * dpr_y;
            min_bx = min_bx.min(bx);
            min_by = min_by.min(by);
            max_bx = max_bx.max(bx);
            max_by = max_by.max(by);
        }
        let (rx, ry, rw, rh) = region;
        let region_x0 = tx.saturating_add(rx);
        let region_y0 = ty.saturating_add(ry);
        let region_x1 = region_x0.saturating_add(rw).min(tx + tw);
        let region_y1 = region_y0.saturating_add(rh).min(ty + th);
        let x0 = (min_bx.floor() as isize).clamp(region_x0 as isize, region_x1 as isize) as usize;
        let y0 = (min_by.floor() as isize).clamp(region_y0 as isize, region_y1 as isize) as usize;
        let x1 = (max_bx.ceil() as isize).clamp(region_x0 as isize, region_x1 as isize) as usize;
        let y1 = (max_by.ceil() as isize).clamp(region_y0 as isize, region_y1 as isize) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        // Select filter tier & optional mip level for crisp downscaling
        let effective_scale = z * dpr_x.max(dpr_y);
        let tier = resolve_canvas_filter_tier(
            p.filter_mode,
            effective_scale,
            p.canvas_w.max(1),
            p.canvas_h.max(1),
            p.rotation_deg,
        );
        let mut mip_lo = 0usize;
        let mut mip_hi = 0usize;
        let mut mip_frac = 0.0f64;
        if tier == 2 && source.has_pixels && effective_scale > 0.0 && effective_scale < 1.0 {
            let (lo, hi, frac) = mip_lod_levels(effective_scale);
            if hi > 0 {
                let _ = source.ensure_mip_level(hi);
            }
            if hi == 0 || source.mips.len() >= hi {
                mip_lo = lo;
                mip_hi = hi;
                mip_frac = frac;
            }
        }
        let primary = mip_view_for(source, mip_lo, cw, ch);
        let secondary = if mip_frac > 0.0 && mip_hi > mip_lo {
            mip_view_for(source, mip_hi, cw, ch)
        } else {
            None
        };
        let has_samples = primary.is_some();
        let use_bilinear = tier != 0;
        let hi_weight = (mip_frac * 256.0 + 0.5).clamp(0.0, 256.0) as u32;
        let lo_weight = 256 - hi_weight;

        // Precompute shadow, checker, grid, and border constants
        let pad1 = 4.0 * inv_z;
        let pad2 = 1.5 * inv_z;
        let off_y = 2.5 * inv_z;
        let shadow_keep1: u32 = if p.is_dark { 199 } else { 240 }; // ~ (1 - 0.22) * 255 / (1 - 0.06) * 255
        let shadow_keep2: u32 = if p.is_dark { 168 } else { 230 }; // ~ (1 - 0.34) * 255 / (1 - 0.10) * 255

        let tile_c = (12.0 * inv_z).ceil().max(4.0);
        let inv_tile_c = 1.0 / tile_c;
        let checker_a: [u8; 3] = [245, 242, 242]; // BGRA light (0.95, 0.95, 0.96)
        let checker_b: [u8; 3] = [217, 209, 209]; // BGRA gray  (0.82, 0.82, 0.85)

        let draw_grid = p.show_pixel_grid && z >= 4.0;
        let grid_line_w = inv_z / dpr_x.min(dpr_y).max(1.0);
        let half_cw = cw * 0.5;
        let half_ch = ch * 0.5;
        let border_half = 0.5 * inv_z;

        // Incremental inverse-affine derivatives per output pixel
        let dcx_dx = (rot_cos * inv_z) * inv_dpr_x;
        let dcy_dx = (-rot_sin * inv_z) * inv_dpr_x;
        let dcx_dy = (rot_sin * inv_z) * inv_dpr_y;
        let dcy_dy = (rot_cos * inv_z) * inv_dpr_y;

        let start_lx = (x0 as f64 + 0.5) * inv_dpr_x - center_x;
        let start_ly = (y0 as f64 + 0.5) * inv_dpr_y - center_y;
        let mut row_cx = (start_lx * rot_cos + start_ly * rot_sin) * inv_z + half_cw;
        let mut row_cy = (-start_lx * rot_sin + start_ly * rot_cos) * inv_z + half_ch;

        for by in y0..y1 {
            let mut cx = row_cx;
            let mut cy = row_cy;
            let row_off = (by - ty as usize) * row_bytes;

            for bx in x0..x1 {
                let mut col = [backdrop_bgra[0], backdrop_bgra[1], backdrop_bgra[2]];

                // 2-layer paper shadow outside/behind canvas
                let in_canvas = cx >= 0.0 && cx <= cw && cy >= 0.0 && cy <= ch;
                if !in_canvas {
                    if cx >= -pad1
                        && cx <= cw + pad1
                        && cy >= -pad1 + off_y
                        && cy <= ch + pad1 + off_y
                    {
                        col[0] = ((col[0] as u32 * shadow_keep1) >> 8) as u8;
                        col[1] = ((col[1] as u32 * shadow_keep1) >> 8) as u8;
                        col[2] = ((col[2] as u32 * shadow_keep1) >> 8) as u8;
                    }
                    if cx >= -pad2
                        && cx <= cw + pad2
                        && cy >= -pad2 + off_y * 0.5
                        && cy <= ch + pad2 + off_y * 0.5
                    {
                        col[0] = ((col[0] as u32 * shadow_keep2) >> 8) as u8;
                        col[1] = ((col[1] as u32 * shadow_keep2) >> 8) as u8;
                        col[2] = ((col[2] as u32 * shadow_keep2) >> 8) as u8;
                    }
                } else {
                    // Checkerboard
                    let cell_x = (cx * inv_tile_c).floor() as i32;
                    let cell_y = (cy * inv_tile_c).floor() as i32;
                    let chk = if ((cell_x + cell_y) & 1) == 0 {
                        checker_a
                    } else {
                        checker_b
                    };

                    if let Some(primary) = primary.as_ref() {
                        let (sb, sg, sr, sa) = if use_bilinear {
                            let (b0, g0, r0, a0) = primary.sample_bilinear(cx, cy);
                            if let Some(secondary) = secondary.as_ref() {
                                let (b1, g1, r1, a1) = secondary.sample_bilinear(cx, cy);
                                (
                                    (b0 * lo_weight + b1 * hi_weight + 128) >> 8,
                                    (g0 * lo_weight + g1 * hi_weight + 128) >> 8,
                                    (r0 * lo_weight + r1 * hi_weight + 128) >> 8,
                                    (a0 * lo_weight + a1 * hi_weight + 128) >> 8,
                                )
                            } else {
                                (b0, g0, r0, a0)
                            }
                        } else {
                            primary.sample_nearest(cx, cy)
                        };

                        // Premultiplied BGRA8 source over opaque checkerboard
                        if sa >= 255 {
                            col = [sb.min(255) as u8, sg.min(255) as u8, sr.min(255) as u8];
                        } else if sa == 0 {
                            col = chk;
                        } else {
                            let inv_a = 255 - sa;
                            col[0] = (((chk[0] as u32 * inv_a + 127) / 255) + sb).min(255) as u8;
                            col[1] = (((chk[1] as u32 * inv_a + 127) / 255) + sg).min(255) as u8;
                            col[2] = (((chk[2] as u32 * inv_a + 127) / 255) + sr).min(255) as u8;
                        }
                    } else {
                        col = chk;
                    }

                    // 1-physical-pixel grid when zoomed >= 4x
                    if draw_grid {
                        let fx = cx - cx.floor();
                        let fy = cy - cy.floor();
                        let on_x = cx >= 0.5 && cx <= cw - 0.5 && fx < grid_line_w;
                        let on_y = cy >= 0.5 && cy <= ch - 0.5 && fy < grid_line_w;
                        if on_x || on_y {
                            // Blend 35% of RGB(0.5, 0.5, 0.55) => BGR(140, 128, 128)
                            col[0] = ((col[0] as u32 * 166 + 140 * 89 + 127) >> 8) as u8;
                            col[1] = ((col[1] as u32 * 166 + 128 * 89 + 127) >> 8) as u8;
                            col[2] = ((col[2] as u32 * 166 + 128 * 89 + 127) >> 8) as u8;
                        }
                    }
                }

                // 1-logical-pixel canvas outer border
                let qx = (cx - half_cw).abs() - half_cw;
                let qy = (cy - half_ch).abs() - half_ch;
                let dist_edge = qx.max(qy);
                if dist_edge.abs() <= border_half && qx <= border_half && qy <= border_half {
                    col = [border_bgra[0], border_bgra[1], border_bgra[2]];
                }

                let dst = row_off + (bx - tx as usize) * 4;
                buf[dst] = col[0];
                buf[dst + 1] = col[1];
                buf[dst + 2] = col[2];
                buf[dst + 3] = 255;

                cx += dcx_dx;
                cy += dcy_dx;
            }

            row_cx += dcx_dy;
            row_cy += dcy_dy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> CompositeParams {
        CompositeParams {
            paint_w: 100.0,
            paint_h: 100.0,
            scale_factor: 1.0,
            canvas_w: 100,
            canvas_h: 100,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            filter_mode: 1,
            is_dark: false,
            dark_canvas_rgb: 0,
        }
    }

    #[test]
    fn dirty_output_rect_expands_and_clamps_at_identity() {
        let p = params();
        // Canvas 0..100 centered in 100x100 output; dirty rect + 1.5px canvas
        // margin (floor/ceil -> 8..32) + 4px screen margin -> 4..36.
        assert_eq!(
            dirty_output_rect(&p, 100, 100, 10, 10, 20, 20),
            Some((4, 4, 36, 36))
        );
        assert_eq!(
            dirty_output_rect(&p, 100, 100, 0, 0, 8, 8),
            Some((0, 0, 14, 14))
        );
        assert_eq!(dirty_output_rect(&p, 100, 100, 10, 10, 0, 20), None);
    }

    #[test]
    fn dirty_output_rect_follows_zoom_pan_and_rotation() {
        let mut p = params();
        p.zoom = 0.5;
        // Canvas covers 50x50 at the viewport center (25..75).
        assert_eq!(
            dirty_output_rect(&p, 100, 100, 0, 0, 100, 100),
            Some((21, 21, 79, 79))
        );

        p.zoom = 1.0;
        p.pan_x = 10.0;
        p.pan_y = -5.0;
        assert_eq!(
            dirty_output_rect(&p, 100, 100, 10, 10, 20, 20),
            Some((14, 0, 46, 31))
        );

        let unrotated = dirty_output_rect(&params(), 100, 100, 10, 40, 60, 10)
            .expect("unrotated rect");
        let rotated_p = CompositeParams {
            rotation_deg: 90.0,
            ..params()
        };
        let rotated = dirty_output_rect(&rotated_p, 100, 100, 10, 40, 60, 10)
            .expect("rotated rect");
        assert!(rotated.0 < rotated.2 && rotated.1 < rotated.3);
        assert!(rotated.2 <= 100 && rotated.3 <= 100);
        let (unrotated_w, unrotated_h) = (unrotated.2 - unrotated.0, unrotated.3 - unrotated.1);
        let (rotated_w, rotated_h) = (rotated.2 - rotated.0, rotated.3 - rotated.1);
        // A 90-degree rotation swaps the dirty area's axis-aligned extents.
        assert!(unrotated_w > unrotated_h);
        assert!(rotated_w < rotated_h);
        assert!(rotated_w.abs_diff(unrotated_h) <= 1);
        assert!(rotated_h.abs_diff(unrotated_w) <= 1);
    }

    #[test]
    fn dirty_output_rect_respects_dpr_and_output_bounds() {
        let p = CompositeParams {
            paint_w: 50.0,
            paint_h: 50.0,
            ..params()
        };
        // 2x output backs a 50x50 paint area; canvas overflow is clamped.
        let rect = dirty_output_rect(&p, 100, 100, 0, 0, 100, 100).expect("dpr rect");
        assert_eq!(rect, (0, 0, 100, 100));
    }

    #[test]
    fn capped_high_dpi_output_maps_last_tile_to_full_logical_paint_area() {
        assert_eq!(composite_output_dimensions(800.0, 600.0, 1.0), (800, 600));
        assert_eq!(composite_output_dimensions(800.0, 600.0, 2.0), (1600, 1200));

        // 2560x1440 at 2x would be 5120x2880; the composite is uniformly
        // capped to 2048x1152. Tile coordinates are output pixels, so they
        // must map back with the effective output scale (1.25x), not the
        // window scale factor (2x), or the right/bottom of the viewport is cut.
        let (paint_w, paint_h) = (2560.0, 1440.0);
        let (out_w, out_h) = composite_output_dimensions(paint_w, paint_h, 2.0);
        assert_eq!((out_w, out_h), (2048, 1152));
        let last_x = ((out_w - 1) / TILE_SIZE) * TILE_SIZE;
        let last_y = ((out_h - 1) / TILE_SIZE) * TILE_SIZE;
        let last_w = (out_w - last_x).min(TILE_SIZE);
        let last_h = (out_h - last_y).min(TILE_SIZE);
        let (tx, ty, tw, th) = logical_rect_for_output_rect(
            last_x, last_y, last_w, last_h, paint_w, paint_h, out_w, out_h,
        );
        assert!((tx + tw - paint_w as f32).abs() < 0.01);
        assert!((ty + th - paint_h as f32).abs() < 0.01);

        // Adjacent tiles under fractional HiDPI (1.5x) must share exact f32 edges
        // so no 1px seam opens between neighboring tiles.
        let (frac_w, frac_h) = (1001.0, 667.0);
        let (fout_w, fout_h) = composite_output_dimensions(frac_w, frac_h, 1.5);
        let cols = fout_w.div_ceil(TILE_SIZE);
        for col in 0..cols.saturating_sub(1) {
            let x0 = col * TILE_SIZE;
            let w0 = (fout_w - x0).min(TILE_SIZE);
            let x1 = (col + 1) * TILE_SIZE;
            let w1 = (fout_w - x1).min(TILE_SIZE);
            let (lx0, _, ltw0, _) =
                logical_rect_for_output_rect(x0, 0, w0, TILE_SIZE, frac_w, frac_h, fout_w, fout_h);
            let (lx1, _, _, _) =
                logical_rect_for_output_rect(x1, 0, w1, TILE_SIZE, frac_w, frac_h, fout_w, fout_h);
            assert_eq!(lx0 + ltw0, lx1);
        }
    }

    #[test]
    fn low_zoom_selects_trilinear_mip_blend() {
        // 0.4x minification sits between mip 1 and mip 2.
        let (lo, hi, frac) = mip_lod_levels(0.4);
        assert_eq!((lo, hi), (1, 2));
        assert!((frac - ((1.0 / 0.4f64).log2() - 1.0)).abs() < 1e-12);

        // 0.28x was previously clamped to a single mip level; it must keep a
        // nonzero secondary weight so low-zoom curves do not alias.
        let (lo, hi, frac) = mip_lod_levels(0.28);
        assert_eq!((lo, hi), (1, 2));
        assert!(frac > 0.75 && frac < 1.0);

        // Exact power-of-two minification uses the matching mip only.
        assert_eq!(mip_lod_levels(1.0), (0, 0, 0.0));
        assert_eq!(mip_lod_levels(0.5), (1, 2, 0.0));
        assert_eq!(mip_lod_levels(0.25), (2, 3, 0.0));

        // Very small scales clamp to the deepest mip.
        let (lo, hi, frac) = mip_lod_levels(1.0 / 64.0);
        assert_eq!(lo, MAX_MIP_LEVEL);
        assert_eq!(hi, MAX_MIP_LEVEL);
        assert_eq!(frac, 0.0);
        assert_eq!(mip_lod_levels(0.0), (0, 0, 0.0));
    }

    #[test]
    fn dirty_tile_flags_cover_intersecting_tiles_only() {
        // 2x2 grid of 256px tiles.
        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 0, 0, 1, 1);
        assert_eq!(flags, [true, false, false, false]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 255, 255, 257, 257);
        assert_eq!(flags, [true, true, true, true]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 256, 0, 257, 10);
        assert_eq!(flags, [false, true, false, false]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 400, 400, 500, 500);
        assert_eq!(flags, [false, false, false, true]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 10, 10, 10, 20);
        assert_eq!(flags, [false; 4]);
    }
}
