use bern_gpui::gpui;
use misa_rin_core::native_bridge;
use std::collections::BTreeMap;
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
        if w == 0 || h == 0 {
            return;
        }
        let mut cx = x;
        let mut cy = y;
        let mut cw = w;
        let mut ch = h;
        for mip in &mut self.mips {
            if cw == 0 || ch == 0 {
                break;
            }
            let x0 = (cx.saturating_sub(1) / 2).min(mip.width);
            let y0 = (cy.saturating_sub(1) / 2).min(mip.height);
            let x1 = cx
                .saturating_add(cw)
                .saturating_add(1)
                .div_ceil(2)
                .min(mip.width);
            let y1 = cy
                .saturating_add(ch)
                .saturating_add(1)
                .div_ceil(2)
                .min(mip.height);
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

/// Downsample `[rx..rx+rw, ry..ry+rh)` of `dst` (`dw × dh`) from `src` (`sw × sh`).
/// Uses an exact 2×2 box filter on even dimensions and a pure-integer 3-tap
/// polyphase filter on odd dimensions (`sw = 2*dw + 1`, weights `(dw-x, dw, x+1)`)
/// so `[0, dw)` covers `[0, sw)` with no dropped trailing column/row and
/// premultiplied `C <= A` holds.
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
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || rw == 0 || rh == 0 {
        return;
    }
    let Some(src_len) = (sw as usize)
        .checked_mul(sh as usize)
        .and_then(|px| px.checked_mul(4))
    else {
        return;
    };
    let Some(dst_len) = (dw as usize)
        .checked_mul(dh as usize)
        .and_then(|px| px.checked_mul(4))
    else {
        return;
    };
    if src.len() < src_len || dst.len() < dst_len {
        return;
    }

    let x_start = rx.min(dw);
    let y_start = ry.min(dh);
    let x_end = rx.saturating_add(rw).min(dw);
    let y_end = ry.saturating_add(rh).min(dh);
    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let sw_us = sw as usize;
    let sh_us = sh as usize;
    let dw_us = dw as usize;
    let even_x = sw > 1 && sw % 2 == 0 && sw == dw.saturating_mul(2);
    let even_y = sh > 1 && sh % 2 == 0 && sh == dh.saturating_mul(2);
    if even_x && even_y {
        for y in y_start..y_end {
            let row0 = (y as usize * 2) * sw_us;
            let row1 = row0 + sw_us;
            let dst_row = y as usize * dw_us;
            for x in x_start..x_end {
                let sx0 = x as usize * 2;
                let i00 = (row0 + sx0) * 4;
                let i10 = i00 + 4;
                let i01 = (row1 + sx0) * 4;
                let i11 = i01 + 4;
                let d = (dst_row + x as usize) * 4;
                for c in 0..4 {
                    let sum = src[i00 + c] as u32
                        + src[i10 + c] as u32
                        + src[i01 + c] as u32
                        + src[i11 + c] as u32;
                    dst[d + c] = ((sum + 2) >> 2) as u8;
                }
            }
        }
        return;
    }

    let odd_x = sw > 1 && sw % 2 == 1 && sw == dw.saturating_mul(2).saturating_add(1);
    let odd_y = sh > 1 && sh % 2 == 1 && sh == dh.saturating_mul(2).saturating_add(1);
    for y in y_start..y_end {
        let (sy_taps, sy_count, wy_sum): ([(usize, u64); 3], usize, u64) = if odd_y {
            let base = y as usize * 2;
            (
                [
                    (base, (dh - y) as u64),
                    (base + 1, dh as u64),
                    (base + 2, (y + 1) as u64),
                ],
                3,
                sh as u64,
            )
        } else if sh == 1 {
            ([(0, 1), (0, 0), (0, 0)], 1, 1)
        } else {
            let base = (y as usize * 2).min(sh_us - 1);
            let next = (base + 1).min(sh_us - 1);
            ([(base, 1), (next, 1), (0, 0)], 2, 2)
        };
        let dst_row = y as usize * dw_us;
        for x in x_start..x_end {
            let (sx_taps, sx_count, wx_sum): ([(usize, u64); 3], usize, u64) = if odd_x {
                let base = x as usize * 2;
                (
                    [
                        (base, (dw - x) as u64),
                        (base + 1, dw as u64),
                        (base + 2, (x + 1) as u64),
                    ],
                    3,
                    sw as u64,
                )
            } else if sw == 1 {
                ([(0, 1), (0, 0), (0, 0)], 1, 1)
            } else {
                let base = (x as usize * 2).min(sw_us - 1);
                let next = (base + 1).min(sw_us - 1);
                ([(base, 1), (next, 1), (0, 0)], 2, 2)
            };
            let total_w = wx_sum * wy_sum;
            let half_w = total_w / 2;
            let mut sums = [0u64; 4];
            for &(sy, wy) in &sy_taps[..sy_count] {
                let row_off = sy * sw_us;
                for &(sx, wx) in &sx_taps[..sx_count] {
                    let w_ij = wx * wy;
                    let idx = (row_off + sx) * 4;
                    sums[0] += src[idx] as u64 * w_ij;
                    sums[1] += src[idx + 1] as u64 * w_ij;
                    sums[2] += src[idx + 2] as u64 * w_ij;
                    sums[3] += src[idx + 3] as u64 * w_ij;
                }
            }
            let d = (dst_row + x as usize) * 4;
            dst[d] = ((sums[0] + half_w) / total_w) as u8;
            dst[d + 1] = ((sums[1] + half_w) / total_w) as u8;
            dst[d + 2] = ((sums[2] + half_w) / total_w) as u8;
            dst[d + 3] = ((sums[3] + half_w) / total_w) as u8;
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
        if width == 0 || height == 0 || !cw.is_finite() || !ch.is_finite() || cw <= 0.0 || ch <= 0.0
        {
            return None;
        }
        let max_x = i32::try_from(width - 1).ok()?;
        let max_y = i32::try_from(height - 1).ok()?;
        let stride = (width as usize).checked_mul(4)?;
        let len = stride.checked_mul(height as usize)?;
        if pixels.len() < len {
            return None;
        }
        let scale_x = width as f64 / cw;
        let scale_y = height as f64 / ch;
        if !scale_x.is_finite() || !scale_y.is_finite() {
            return None;
        }
        Some(Self {
            pixels,
            scale_x,
            scale_y,
            max_x,
            max_y,
            stride,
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
        let sx1 = x_i.saturating_add(1).clamp(0, self.max_x) as usize;
        let sy0 = y_i.clamp(0, self.max_y) as usize;
        let sy1 = y_i.saturating_add(1).clamp(0, self.max_y) as usize;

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
/// stay on mip 0 with no blend, and exact power-of-two scales return `(lo, lo, 0.0)`.
fn mip_lod_levels(effective_scale: f64) -> (usize, usize, f64) {
    if !effective_scale.is_finite() || effective_scale <= 0.0 || effective_scale >= 1.0 {
        return (0, 0, 0.0);
    }
    let lod = (1.0 / effective_scale)
        .log2()
        .clamp(0.0, MAX_MIP_LEVEL as f64);
    let lo = lod.floor() as usize;
    let frac = lod - lo as f64;
    if frac <= 1e-9 || lo >= MAX_MIP_LEVEL {
        return (lo, lo, 0.0);
    }
    let hi = (lo + 1).min(MAX_MIP_LEVEL);
    (lo, hi, frac)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MipSamplePlan {
    primary_level: usize,
    secondary_level: Option<usize>,
    hi_weight: u32,
}

fn resolve_mip_sample_plan(effective_scale: f64) -> MipSamplePlan {
    let (lo, hi, frac) = mip_lod_levels(effective_scale);
    let hi_weight = (frac * 256.0 + 0.5).clamp(0.0, 256.0) as u32;
    if hi_weight == 0 || hi <= lo {
        MipSamplePlan {
            primary_level: lo,
            secondary_level: None,
            hi_weight: 0,
        }
    } else if hi_weight >= 256 {
        MipSamplePlan {
            primary_level: hi,
            secondary_level: None,
            hi_weight: 0,
        }
    } else {
        MipSamplePlan {
            primary_level: lo,
            secondary_level: Some(hi),
            hi_weight,
        }
    }
}

fn mip_view_for<'a>(
    source: &'a SourceCanvasCache,
    level: usize,
    cw: f64,
    ch: f64,
) -> Option<MipView<'a>> {
    if !source.has_pixels {
        return None;
    }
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
///
/// 128px tiles keep dirty active-drawing uploads four times smaller than
/// 256px tiles while still covering a 4K-viewport-sized output in ~120 sprites.
const TILE_SIZE: u32 = 128;

/// Bounded tile retention. Keeping recently exposed tiles beyond the visible
/// ring prevents back-and-forth pans from evicting and re-rasterizing the same
/// edge column on every swing, while still capping CPU+GPU cache memory.
const MAX_CACHED_TILES: usize = 256;

#[cfg(test)]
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
    let out_w = (raw_w * cap_scale)
        .round()
        .clamp(1.0, MAX_COMPOSITE_DIM as f64) as u32;
    let out_h = (raw_h * cap_scale)
        .round()
        .clamp(1.0, MAX_COMPOSITE_DIM as f64) as u32;
    (out_w, out_h)
}

/// Map an output-pixel rectangle from the cached composite back into logical
/// paint-area coordinates using the effective per-axis output scale.
/// Width/height are derived from adjacent `f32` boundaries so neighboring tiles
/// share an exact seam under fractional HiDPI or `MAX_COMPOSITE_DIM` capping.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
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
    logical_rect_for_local_output_rect(
        x as i64, y as i64, w, h, paint_w, paint_h, out_w, out_h, 0.0, 0.0,
    )
}

/// Map a signed local-output rectangle plus pan translation into screen-space
/// logical paint coordinates. Adding `pan_x` / `pan_y` in `f64` before casting
/// tile boundaries to `f32` ensures adjacent tiles share bit-identical edges
/// with zero 1-ULP hairline seams.
#[allow(clippy::too_many_arguments)]
fn logical_rect_for_local_output_rect(
    x: i64,
    y: i64,
    w: u32,
    h: u32,
    paint_w: f64,
    paint_h: f64,
    out_w: u32,
    out_h: u32,
    pan_x: f64,
    pan_y: f64,
) -> (f32, f32, f32, f32) {
    let scale_x = out_w as f64 / paint_w.max(1.0);
    let scale_y = out_h as f64 / paint_h.max(1.0);
    let x0 = (x as f64 / scale_x + pan_x) as f32;
    let y0 = (y as f64 / scale_y + pan_y) as f32;
    let x1 = ((x as f64 + w as f64) / scale_x + pan_x) as f32;
    let y1 = ((y as f64 + h as f64) / scale_y + pan_y) as f32;
    (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// Unclamped dirty rectangle in output pixels. Used for the pan-independent
/// local tile cache, where tiles can extend to negative local coordinates.
fn dirty_local_output_rect(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(i64, i64, i64, i64)> {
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
    let sx0 = (min_bx.floor() - screen_margin) as i64;
    let sy0 = (min_by.floor() - screen_margin) as i64;
    let sx1 = (max_bx.ceil() + screen_margin) as i64;
    let sy1 = (max_by.ceil() + screen_margin) as i64;
    if sx0 >= sx1 || sy0 >= sy1 {
        return None;
    }
    Some((sx0, sy0, sx1, sy1))
}

#[cfg(test)]
fn dirty_output_rect(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (sx0, sy0, sx1, sy1) = dirty_local_output_rect(p, out_w, out_h, rx, ry, rw, rh)?;
    let sx0 = sx0.clamp(0, out_w as i64) as u32;
    let sy0 = sy0.clamp(0, out_h as i64) as u32;
    let sx1 = sx1.clamp(0, out_w as i64) as u32;
    let sy1 = sy1.clamp(0, out_h as i64) as u32;
    if sx0 >= sx1 || sy0 >= sy1 {
        return None;
    }
    Some((sx0, sy0, sx1, sy1))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewportBaseKey {
    out_w: u32,
    out_h: u32,
    paint_w_bits: u64,
    paint_h_bits: u64,
    canvas_w: u32,
    canvas_h: u32,
    has_pixels: bool,
    zoom_bits: u64,
    rot_bits: u64,
    show_pixel_grid: bool,
    filter_mode: i64,
    is_dark: bool,
    backdrop_rgb: u32,
    paper_border_rgb: u32,
}

#[derive(Clone, Copy)]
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
    pub(super) backdrop_rgb: u32,
    pub(super) paper_border_rgb: u32,
}

pub(super) struct PaintTile {
    /// Screen-space logical bounds relative to the paintable canvas origin.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) image: Arc<gpui::RenderImage>,
}

/// GPU source-space canvas frame. All zoom/pan scaling happens in GPUI's
/// shader from cached mip-level source textures, so pure zoom frames do no CPU
/// rasterization and no texture uploads.
pub(super) struct GpuFrame {
    pub(super) image: Arc<gpui::RenderImage>,
    pub(super) nearest: bool,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) backdrop_rgb: u32,
    pub(super) paper_border_rgb: u32,
    pub(super) is_dark: bool,
}

pub(super) enum CanvasFrame {
    Cpu(Vec<PaintTile>),
    Gpu(GpuFrame),
}

#[derive(Default)]
struct GpuCanvasCache {
    width: u32,
    height: u32,
    checked: bool,
    checked_rev: u64,
    opaque: bool,
    /// Upper bound learned when the GPU atlas rejects an oversized texture;
    /// dimensions `>= rejected_max_dim` fall back directly to tiled CPU output.
    rejected_max_dim: Option<u32>,
    /// Mip levels are built and uploaded lazily, one level at a time, in a
    /// zero-heap fixed array; each slot tracks the source pixel revision it
    /// was built from so editing pixels only rebuilds the visible level.
    levels: [Option<Arc<gpui::RenderImage>>; MAX_MIP_LEVEL + 1],
    level_revs: [u64; MAX_MIP_LEVEL + 1],
}

impl GpuCanvasCache {
    fn clear_levels(&mut self, window: &mut gpui::Window) {
        for (slot, rev) in self.levels.iter_mut().zip(self.level_revs.iter_mut()) {
            if let Some(image) = slot.take() {
                let _ = window.drop_image(image);
            }
            *rev = 0;
        }
    }

    fn matches_dims(&self, source: &SourceCanvasCache) -> bool {
        self.width == source.width && self.height == source.height
    }

    fn level_is_current(&self, source: &SourceCanvasCache, level: usize) -> bool {
        level < self.levels.len()
            && self.matches_dims(source)
            && self.checked
            && self.checked_rev == source.last_pixel_rev
            && self.opaque
            && self.levels[level].is_some()
            && self.level_revs[level] == source.last_pixel_rev
    }
}

fn viewport_base_key(source: &SourceCanvasCache, p: &CompositeParams) -> ViewportBaseKey {
    let (out_w, out_h) = composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);
    let z = p.zoom.max(0.05);
    ViewportBaseKey {
        out_w,
        out_h,
        paint_w_bits: p.paint_w.to_bits(),
        paint_h_bits: p.paint_h.to_bits(),
        canvas_w: p.canvas_w.max(1),
        canvas_h: p.canvas_h.max(1),
        has_pixels: source.has_pixels,
        zoom_bits: z.to_bits(),
        rot_bits: p.rotation_deg.to_bits(),
        show_pixel_grid: p.show_pixel_grid,
        filter_mode: p.filter_mode,
        is_dark: p.is_dark,
        backdrop_rgb: p.backdrop_rgb,
        paper_border_rgb: p.paper_border_rgb,
    }
}

/// Keep using the already-warm CPU tile cache instead of switching to the GPU
/// path only while there is still a pending dirty update for the exact same
/// view (e.g. incremental brush-stroke or live-filter tile updates). Once
/// `dirty_pending` is false (such as after pen-up), allow switching back to the
/// GPU path to lazily build the visible mip level instead of pinning idle/pan
/// frames to CPU tiles indefinitely.
fn should_prefer_cpu(cache_valid: bool, has_tiles: bool, dirty_pending: bool) -> bool {
    cache_valid && has_tiles && dirty_pending
}

fn choose_gpu_mip_level(tier: u8, effective_scale: f64, width: u32, height: u32) -> usize {
    if tier == 0 || width < 2 || height < 2 {
        return 0;
    }
    if tier == 2 && effective_scale > 0.0 && effective_scale < 1.0 {
        let lod = -effective_scale.log2();
        return (lod.round().max(0.0) as usize).min(MAX_MIP_LEVEL);
    }
    0
}

/// Visible local output tile range for a pan-independent tile cache. The
/// screen always covers `out_w x out_h` output pixels; with pan the local
/// coordinates visible on screen are shifted by `-pan * effective_dpr`.
fn visible_local_tile_range(
    p: &CompositeParams,
    out_w: u32,
    out_h: u32,
) -> Option<(i64, i64, i64, i64)> {
    if out_w == 0
        || out_h == 0
        || !p.paint_w.is_finite()
        || !p.paint_h.is_finite()
        || !p.pan_x.is_finite()
        || !p.pan_y.is_finite()
    {
        return None;
    }
    let dpr_x = out_w as f64 / p.paint_w.max(1.0);
    let dpr_y = out_h as f64 / p.paint_h.max(1.0);
    let x0 = -p.pan_x * dpr_x;
    let y0 = -p.pan_y * dpr_y;
    let x1 = x0 + out_w as f64;
    let y1 = y0 + out_h as f64;
    let max_coord = (i64::MAX / 2) as f64;
    if !x0.is_finite()
        || !y0.is_finite()
        || !x1.is_finite()
        || !y1.is_finite()
        || x0.abs() > max_coord
        || y0.abs() > max_coord
        || x1.abs() > max_coord
        || y1.abs() > max_coord
    {
        return None;
    }
    let tile = TILE_SIZE as i64;
    let col0 = (x0.floor() as i64).div_euclid(tile);
    let row0 = (y0.floor() as i64).div_euclid(tile);
    let col1 = (x1.ceil() as i64).saturating_sub(1).div_euclid(tile);
    let row1 = (y1.ceil() as i64).saturating_sub(1).div_euclid(tile);
    if col0 > col1 || row0 > row1 {
        return None;
    }
    Some((col0, row0, col1, row1))
}

fn evict_lru_entries<V>(
    tiles: &mut BTreeMap<(i64, i64), V>,
    visible_count: usize,
    generation: u64,
    last_used_of: impl Fn(&V) -> u64,
    mut on_evict: impl FnMut(V),
) {
    let max_cached = MAX_CACHED_TILES.max(visible_count.saturating_add(16));
    while tiles.len() > max_cached {
        let Some(oldest_key) = tiles
            .iter()
            .filter(|(_, tile)| last_used_of(tile) < generation)
            .min_by_key(|(_, tile)| last_used_of(tile))
            .map(|(key, _)| *key)
        else {
            break;
        };
        if let Some(tile) = tiles.remove(&oldest_key) {
            on_evict(tile);
        }
    }
}

struct CachedTile {
    col: i64,
    row: i64,
    /// Persistent locally-composited pixels for this tile in pan-independent
    /// local output coordinates so panning only translates the cached image.
    buf: Vec<u8>,
    image: Arc<gpui::RenderImage>,
    /// Monotonic frame usage stamp for bounded LRU retention.
    last_used: u64,
}

/// Tiled CPU viewport compositor producing cached opaque Straight BGRA8
/// `Arc<gpui::RenderImage>` tiles for the paintable canvas viewport.
///
/// Tiles are composited in a pan-independent local output space (always as if
/// `pan == 0`) and only translated on screen. Panning therefore never
/// re-rasterizes or re-uploads tiles: it merely draws the cached images at a
/// shifted position, lazily compositing only newly exposed local tiles.
/// Stroke updates still repaint and upload only cached tiles intersecting the
/// dirty canvas rectangle. Replaced tiles are dropped from the GPUI sprite
/// atlas via `window.drop_image`.
pub(super) struct ViewportCompositor {
    base_key: Option<ViewportBaseKey>,
    tiles: BTreeMap<(i64, i64), CachedTile>,
    generation: u64,
    gpu: GpuCanvasCache,
}

impl ViewportCompositor {
    pub(super) fn new() -> Self {
        Self {
            base_key: None,
            tiles: BTreeMap::new(),
            generation: 0,
            gpu: GpuCanvasCache::default(),
        }
    }

    fn drop_all_tiles(&mut self, window: &mut gpui::Window) {
        for (_, tile) in std::mem::take(&mut self.tiles) {
            let _ = window.drop_image(tile.image);
        }
    }

    fn drop_gpu_levels(&mut self, window: &mut gpui::Window) {
        self.gpu.clear_levels(window);
        self.gpu.checked = false;
        self.gpu.opaque = false;
    }

    /// Build a full-quality canvas frame. Opaque, unrotated, non-grid views use
    /// lazily cached source-space mip textures drawn by the GPU (zoom/pan only
    /// changes sprite bounds). Other views fall back to the tiled CPU compositor.
    pub(super) fn render_frame(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        allow_gpu: bool,
        window: &mut gpui::Window,
    ) -> CanvasFrame {
        let dirty = source.take_dirty();
        let large_enough = p.paint_w >= 1.0 && p.paint_h >= 1.0;
        let max_dim = p
            .canvas_w
            .max(p.canvas_h)
            .max(source.width.max(source.height));
        let under_rejected_limit = self
            .gpu
            .rejected_max_dim
            .is_none_or(|limit| max_dim < limit);
        let viewport_key = large_enough.then(|| viewport_base_key(source, p));
        let cpu_cache_valid = viewport_key.as_ref() == self.base_key.as_ref();
        // When warm CPU tiles already exist for the exact same view and there is
        // still a pending dirty update (e.g. pointer-up final dirty rect right
        // after a brush stroke or live filter preview at fixed zoom), update
        // only the dirty CPU tiles incrementally. Once dirty is cleared and
        // active drawing has ended (`allow_gpu == true`), switch back to GPU.
        let keep_warm_cpu_tiles =
            should_prefer_cpu(cpu_cache_valid, !self.tiles.is_empty(), dirty.is_some());
        let gpu_eligible = allow_gpu
            && !keep_warm_cpu_tiles
            && under_rejected_limit
            && large_enough
            && p.rotation_deg.abs() < 1e-6
            && !(p.show_pixel_grid && p.zoom.max(0.05) >= 4.0)
            && p.canvas_w > 0
            && p.canvas_h > 0
            && p.canvas_w <= 8192
            && p.canvas_h <= 8192
            && source.has_pixels
            && source.width > 0
            && source.height > 0
            && source.width <= 8192
            && source.height <= 8192;
        if gpu_eligible {
            let effective_scale = p.zoom.max(0.05) * p.scale_factor.max(1.0);
            let tier = resolve_canvas_filter_tier(
                p.filter_mode,
                effective_scale,
                p.canvas_w,
                p.canvas_h,
                p.rotation_deg,
            );
            let level = choose_gpu_mip_level(tier, effective_scale, source.width, source.height);
            if let Some(frame) = self.ensure_gpu_frame(source, p, tier, level, window) {
                if dirty.is_some() || !cpu_cache_valid {
                    // Source pixels or viewport changed while the CPU tile cache
                    // was bypassed; drop stale tiles so they are rebuilt cleanly
                    // if CPU compositing is needed again.
                    self.base_key = None;
                    self.drop_all_tiles(window);
                }
                return CanvasFrame::Gpu(frame);
            }
        }
        CanvasFrame::Cpu(self.ensure_tiles_with_dirty(source, p, window, dirty))
    }

    /// Record a GPU atlas allocation failure for `dim` and release cached GPU
    /// textures so subsequent frames fall back cleanly to tiled CPU output.
    pub(super) fn mark_gpu_upload_failed(&mut self, dim: u32, window: &mut gpui::Window) {
        self.drop_gpu_levels(window);
        self.gpu.rejected_max_dim = Some(match self.gpu.rejected_max_dim {
            Some(prev) => prev.min(dim),
            None => dim,
        });
    }

    fn ensure_gpu_frame(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        tier: u8,
        level: usize,
        window: &mut gpui::Window,
    ) -> Option<GpuFrame> {
        let rev = source.last_pixel_rev;
        if !self.gpu.matches_dims(source) {
            self.gpu.clear_levels(window);
            self.gpu.width = source.width;
            self.gpu.height = source.height;
            self.gpu.checked = false;
            self.gpu.opaque = false;
        }
        if !self.gpu.checked || self.gpu.checked_rev != rev {
            self.gpu.clear_levels(window);
            self.gpu.checked = true;
            self.gpu.checked_rev = rev;
            let opaque = source.bgra_premul.chunks_exact(4).all(|px| px[3] == 255);
            self.gpu.opaque = opaque;
            if !opaque {
                return None;
            }
        }
        if !self.gpu.opaque {
            return None;
        }
        if level >= self.gpu.levels.len() {
            return None;
        }
        if !self.gpu.level_is_current(source, level) {
            let built = if level == 0 {
                Some((source.width, source.height, source.bgra_premul.clone()))
            } else {
                source
                    .ensure_mip_level(level)
                    .map(|(w, h, bytes)| (w, h, bytes.to_vec()))
            };
            let Some((w, h, bytes)) = built else {
                self.gpu.opaque = false;
                self.gpu.clear_levels(window);
                return None;
            };
            let Some(image) = bern_gpui::bgra_render_image(w, h, bytes) else {
                self.mark_gpu_upload_failed(w.max(h), window);
                return None;
            };
            if let Some(old) = self.gpu.levels[level].replace(image) {
                let _ = window.drop_image(old);
            }
            self.gpu.level_revs[level] = rev;
        }
        let image = self.gpu.levels[level].as_ref()?.clone();
        let nearest = tier == 0;
        let z = p.zoom.max(0.05);
        let w = p.canvas_w as f64 * z;
        let h = p.canvas_h as f64 * z;
        let x = p.paint_w * 0.5 + p.pan_x - w * 0.5;
        let y = p.paint_h * 0.5 + p.pan_y - h * 0.5;
        Some(GpuFrame {
            image,
            nearest,
            x: x as f32,
            y: y as f32,
            w: w as f32,
            h: h as f32,
            backdrop_rgb: p.backdrop_rgb,
            paper_border_rgb: p.paper_border_rgb,
            is_dark: p.is_dark,
        })
    }

    pub(super) fn ensure_tiles(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        window: &mut gpui::Window,
    ) -> Vec<PaintTile> {
        let dirty = source.take_dirty();
        self.ensure_tiles_with_dirty(source, p, window, dirty)
    }

    fn ensure_tiles_with_dirty(
        &mut self,
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        window: &mut gpui::Window,
        dirty: Option<(Option<(u32, u32, u32, u32)>, bool)>,
    ) -> Vec<PaintTile> {
        if p.paint_w < 1.0 || p.paint_h < 1.0 {
            return Vec::new();
        }
        let (out_w, out_h) = composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);
        let local_p = CompositeParams {
            pan_x: 0.0,
            pan_y: 0.0,
            ..*p
        };

        let base_key = viewport_base_key(source, p);

        Self::prepare_mip_levels(source, &local_p, out_w, out_h);

        if self.base_key != Some(base_key) {
            self.drop_all_tiles(window);
            self.base_key = Some(base_key);
        } else if let Some((rect, full)) = dirty {
            if full {
                self.drop_all_tiles(window);
            } else if let Some((rx, ry, rw, rh)) = rect {
                // Dirty rects are mapped in the same pan-independent local
                // output space used to rasterize the cache.
                let dirty_rect = dirty_local_output_rect(&local_p, out_w, out_h, rx, ry, rw, rh);
                if let Some((dx0, dy0, dx1, dy1)) = dirty_rect {
                    let mut upload_failed = false;
                    for tile in self.tiles.values_mut() {
                        let tx0 = tile.col * TILE_SIZE as i64;
                        let ty0 = tile.row * TILE_SIZE as i64;
                        let tx1 = tx0 + TILE_SIZE as i64;
                        let ty1 = ty0 + TILE_SIZE as i64;
                        let ix0 = dx0.max(tx0);
                        let iy0 = dy0.max(ty0);
                        let ix1 = dx1.min(tx1);
                        let iy1 = dy1.min(ty1);
                        if ix0 >= ix1 || iy0 >= iy1 {
                            continue;
                        }
                        let region = (
                            (ix0 - tx0) as u32,
                            (iy0 - ty0) as u32,
                            (ix1 - ix0) as u32,
                            (iy1 - iy0) as u32,
                        );
                        Self::render_tile_region_shared(
                            source,
                            &local_p,
                            out_w,
                            out_h,
                            tx0,
                            ty0,
                            TILE_SIZE,
                            TILE_SIZE,
                            &mut tile.buf,
                            region,
                            false,
                        );
                        let Some(image) =
                            bern_gpui::bgra_render_image(TILE_SIZE, TILE_SIZE, tile.buf.clone())
                        else {
                            upload_failed = true;
                            continue;
                        };
                        let old = std::mem::replace(&mut tile.image, image);
                        let _ = window.drop_image(old);
                    }
                    if upload_failed {
                        self.base_key = None;
                    }
                }
            }
        }

        let Some((col0, row0, col1, row1)) = visible_local_tile_range(p, out_w, out_h) else {
            return Vec::new();
        };
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;

        let mut missing = Vec::new();
        for row in row0..=row1 {
            for col in col0..=col1 {
                if !self.tiles.contains_key(&(col, row)) {
                    missing.push((col, row));
                }
            }
        }
        if !missing.is_empty() {
            let rendered = Self::render_missing_tiles(source, &local_p, out_w, out_h, &missing);
            for (col, row, buf) in rendered {
                let Some(image) = bern_gpui::bgra_render_image(TILE_SIZE, TILE_SIZE, buf.clone())
                else {
                    self.base_key = None;
                    continue;
                };
                self.tiles.insert(
                    (col, row),
                    CachedTile {
                        col,
                        row,
                        buf,
                        image,
                        last_used: generation,
                    },
                );
            }
        }

        let visible_cols = col1.saturating_sub(col0).saturating_add(1).max(0) as usize;
        let visible_rows = row1.saturating_sub(row0).saturating_add(1).max(0) as usize;
        let visible_count = visible_cols.saturating_mul(visible_rows);
        let mut out = Vec::with_capacity(visible_count);
        for row in row0..=row1 {
            for col in col0..=col1 {
                let Some(tile) = self.tiles.get_mut(&(col, row)) else {
                    continue;
                };
                tile.last_used = generation;
                let tx0 = col * TILE_SIZE as i64;
                let ty0 = row * TILE_SIZE as i64;
                let (x, y, w, h) = logical_rect_for_local_output_rect(
                    tx0, ty0, TILE_SIZE, TILE_SIZE, p.paint_w, p.paint_h, out_w, out_h, p.pan_x,
                    p.pan_y,
                );
                out.push(PaintTile {
                    x,
                    y,
                    w,
                    h,
                    image: Arc::clone(&tile.image),
                });
            }
        }

        evict_lru_entries(
            &mut self.tiles,
            visible_count,
            generation,
            |tile| tile.last_used,
            |tile| {
                let _ = window.drop_image(tile.image);
            },
        );

        out
    }

    #[allow(clippy::too_many_arguments)]
    fn render_missing_tile(
        source: &SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        col: i64,
        row: i64,
    ) -> (i64, i64, Vec<u8>) {
        let tx0 = col * TILE_SIZE as i64;
        let ty0 = row * TILE_SIZE as i64;
        let mut buf = vec![0u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
        Self::render_tile_region_shared(
            source,
            p,
            out_w,
            out_h,
            tx0,
            ty0,
            TILE_SIZE,
            TILE_SIZE,
            &mut buf,
            (0, 0, TILE_SIZE, TILE_SIZE),
            true,
        );
        (col, row, buf)
    }

    fn render_missing_tiles(
        source: &SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        missing: &[(i64, i64)],
    ) -> Vec<(i64, i64, Vec<u8>)> {
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(missing.len())
            .min(16)
            .max(1);
        if workers <= 1 {
            return missing
                .iter()
                .map(|&(col, row)| Self::render_missing_tile(source, p, out_w, out_h, col, row))
                .collect();
        }

        let chunk_size = missing.len().div_ceil(workers);
        let mut slots: Vec<Option<(i64, i64, Vec<u8>)>> =
            (0..missing.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            for (tiles, slot_chunk) in missing.chunks(chunk_size).zip(slots.chunks_mut(chunk_size))
            {
                scope.spawn(move || {
                    for (&(col, row), slot) in tiles.iter().zip(slot_chunk.iter_mut()) {
                        *slot = Some(Self::render_missing_tile(source, p, out_w, out_h, col, row));
                    }
                });
            }
        });
        slots.into_iter().flatten().collect()
    }

    fn prepare_mip_levels(
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
    ) {
        if !source.has_pixels || p.paint_w < 1.0 || p.paint_h < 1.0 {
            return;
        }
        let z = p.zoom.max(0.05);
        let dpr_x = out_w as f64 / p.paint_w.max(1.0);
        let dpr_y = out_h as f64 / p.paint_h.max(1.0);
        let effective_scale = z * dpr_x.max(dpr_y);
        let tier = resolve_canvas_filter_tier(
            p.filter_mode,
            effective_scale,
            p.canvas_w.max(1),
            p.canvas_h.max(1),
            p.rotation_deg,
        );
        if tier == 2 && effective_scale > 0.0 && effective_scale < 1.0 {
            let candidate = resolve_mip_sample_plan(effective_scale);
            let needed = candidate.secondary_level.unwrap_or(candidate.primary_level);
            if needed > 0 {
                let _ = source.ensure_mip_level(needed);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tile_region(
        source: &mut SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        tx: i64,
        ty: i64,
        tw: u32,
        th: u32,
        buf: &mut [u8],
        region: (u32, u32, u32, u32),
        fill_backdrop: bool,
    ) {
        Self::prepare_mip_levels(source, p, out_w, out_h);
        Self::render_tile_region_shared(
            source,
            p,
            out_w,
            out_h,
            tx,
            ty,
            tw,
            th,
            buf,
            region,
            fill_backdrop,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tile_region_shared(
        source: &SourceCanvasCache,
        p: &CompositeParams,
        out_w: u32,
        out_h: u32,
        tx: i64,
        ty: i64,
        tw: u32,
        th: u32,
        buf: &mut [u8],
        region: (u32, u32, u32, u32),
        fill_backdrop: bool,
    ) {
        let tile_w_us = tw as usize;
        let tile_h_us = th as usize;

        // 1. Backdrop & border colors resolved from the active canvas chrome.
        // `backdrop_rgb` / `paper_border_rgb` are packed 0xRRGGBB.
        let backdrop_bgra: [u8; 4] = [
            (p.backdrop_rgb & 0xFF) as u8,
            ((p.backdrop_rgb >> 8) & 0xFF) as u8,
            ((p.backdrop_rgb >> 16) & 0xFF) as u8,
            255,
        ];
        let border_bgra: [u8; 4] = [
            (p.paper_border_rgb & 0xFF) as u8,
            ((p.paper_border_rgb >> 8) & 0xFF) as u8,
            ((p.paper_border_rgb >> 16) & 0xFF) as u8,
            255,
        ];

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
        let region_x0 = tx.saturating_add(rx as i64);
        let region_y0 = ty.saturating_add(ry as i64);
        let region_x1 = region_x0
            .saturating_add(rw as i64)
            .min(tx.saturating_add(tw as i64));
        let region_y1 = region_y0
            .saturating_add(rh as i64)
            .min(ty.saturating_add(th as i64));
        let x0 = (min_bx.floor() as i64).clamp(region_x0, region_x1);
        let y0 = (min_by.floor() as i64).clamp(region_y0, region_y1);
        let x1 = (max_bx.ceil() as i64).clamp(region_x0, region_x1);
        let y1 = (max_by.ceil() as i64).clamp(region_y0, region_y1);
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
        let mut plan = MipSamplePlan {
            primary_level: 0,
            secondary_level: None,
            hi_weight: 0,
        };
        if tier == 2 && source.has_pixels && effective_scale > 0.0 && effective_scale < 1.0 {
            let candidate = resolve_mip_sample_plan(effective_scale);
            let needed = candidate.secondary_level.unwrap_or(candidate.primary_level);
            if needed == 0 || source.mips.len() >= needed {
                plan = candidate;
            }
        }
        let primary = mip_view_for(source, plan.primary_level, cw, ch);
        let secondary = plan
            .secondary_level
            .and_then(|level| mip_view_for(source, level, cw, ch));
        let use_bilinear = tier != 0;
        let hi_weight = plan.hi_weight;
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
        let grid_line_w = inv_z / dpr_x.min(dpr_y).max(0.01);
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
        let checker_at = |x: f64, y: f64| -> [u8; 3] {
            let cell_x = (x * inv_tile_c).floor() as i32;
            let cell_y = (y * inv_tile_c).floor() as i32;
            if ((cell_x + cell_y) & 1) == 0 {
                checker_a
            } else {
                checker_b
            }
        };

        for by in y0..y1 {
            let mut cx = row_cx;
            let mut cy = row_cy;
            let row_off = (by - ty) as usize * row_bytes;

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
                            col = checker_at(cx, cy);
                        } else {
                            let chk = checker_at(cx, cy);
                            let inv_a = 255 - sa;
                            col[0] = (((chk[0] as u32 * inv_a + 127) / 255) + sb).min(255) as u8;
                            col[1] = (((chk[1] as u32 * inv_a + 127) / 255) + sg).min(255) as u8;
                            col[2] = (((chk[2] as u32 * inv_a + 127) / 255) + sr).min(255) as u8;
                        }
                    } else {
                        col = checker_at(cx, cy);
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

                let dst = row_off + (bx - tx) as usize * 4;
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
            backdrop_rgb: 0xECECEF,
            paper_border_rgb: 0xBCBCC6,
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

        let unrotated =
            dirty_output_rect(&params(), 100, 100, 10, 40, 60, 10).expect("unrotated rect");
        let rotated_p = CompositeParams {
            rotation_deg: 90.0,
            ..params()
        };
        let rotated =
            dirty_output_rect(&rotated_p, 100, 100, 10, 40, 60, 10).expect("rotated rect");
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
        assert_eq!(mip_lod_levels(0.5), (1, 1, 0.0));
        assert_eq!(mip_lod_levels(0.25), (2, 2, 0.0));
        assert_eq!(mip_lod_levels(0.125), (3, 3, 0.0));

        // Very small scales clamp to the deepest mip.
        let (lo, hi, frac) = mip_lod_levels(1.0 / 64.0);
        assert_eq!(lo, MAX_MIP_LEVEL);
        assert_eq!(hi, MAX_MIP_LEVEL);
        assert_eq!(frac, 0.0);
        assert_eq!(mip_lod_levels(0.0), (0, 0, 0.0));
    }

    fn make_source(w: u32, h: u32, pixels: Vec<u8>) -> SourceCanvasCache {
        let mut src = SourceCanvasCache::new();
        src.width = w;
        src.height = h;
        src.bgra_premul = pixels;
        src.has_pixels = true;
        src
    }

    fn set_px(buf: &mut [u8], w: u32, x: u32, y: u32, bgra: [u8; 4]) {
        let i = (y as usize * w as usize + x as usize) * 4;
        buf[i..i + 4].copy_from_slice(&bgra);
    }

    #[test]
    fn odd_dimension_downsampling_preserves_trailing_edges_and_alignment() {
        // 5x3 canvas with bright pixels ONLY on the trailing right column (x=4)
        // and trailing bottom row (y=2), which naive 2x2 box filtering drops.
        let (w, h) = (5u32, 3u32);
        let mut base = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            set_px(&mut base, w, w - 1, y, [0, 0, 200, 200]);
        }
        for x in 0..w {
            set_px(&mut base, w, x, h - 1, [0, 180, 0, 180]);
        }
        set_px(&mut base, w, w - 1, h - 1, [200, 200, 200, 240]);

        let mut src = make_source(w, h, base);
        let (m1_w, m1_h, m1) = src.ensure_mip_level(1).expect("mip 1");
        assert_eq!((m1_w, m1_h), (2, 1));
        // Both mip 1 pixels must see the trailing bottom row; pixel (1,0) must
        // also capture the trailing right column (x=4).
        assert!(m1[1] > 0 && m1[3] > 0, "left mip pixel lost bottom row");
        assert!(m1[6] > 0 && m1[7] > 0, "right mip pixel lost right column");
        for px in m1.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }

        let (m2_w, m2_h, m2) = src.ensure_mip_level(2).expect("mip 2");
        assert_eq!((m2_w, m2_h), (1, 1));
        assert!(m2[3] > 0);
        assert!(m2[0] <= m2[3] && m2[1] <= m2[3] && m2[2] <= m2[3]);

        // 19x11 multi-level odd chain: 19x11 -> 9x5 -> 4x2 -> 2x1 -> 1x1.
        let (w19, h11) = (19u32, 11u32);
        let mut edge_only = vec![0u8; (w19 * h11 * 4) as usize];
        set_px(&mut edge_only, w19, w19 - 1, h11 - 1, [255, 128, 64, 255]);
        let mut src19 = make_source(w19, h11, edge_only);
        for level in 1..=4 {
            let (mw, mh, data) = src19.ensure_mip_level(level).expect("mip level");
            let last = ((mh as usize - 1) * mw as usize + (mw as usize - 1)) * 4;
            assert!(
                data[last + 3] > 0,
                "bottom-right corner vanished at mip level {level}"
            );
            for px in data.chunks_exact(4) {
                assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
            }
        }

        // 1000x1000 canvas hits odd halving at level 3 -> 4 (125x125 -> 62x62)
        // and level 4 -> 5 (62x62 -> 31x31). Verify spatial alignment across
        // mip 3 and mip 4 for a bright bar near the right edge.
        let (w1k, h1k) = (1000u32, 1000u32);
        let mut canvas = vec![0u8; (w1k * h1k * 4) as usize];
        for y in 400..600 {
            for x in 960..1000 {
                set_px(&mut canvas, w1k, x, y, [240, 240, 240, 240]);
            }
        }
        let mut src1k = make_source(w1k, h1k, canvas);
        let (m3w, m3h, _) = src1k.ensure_mip_level(3).expect("mip 3");
        assert_eq!((m3w, m3h), (125, 125));
        let (m4w, m4h, _) = src1k.ensure_mip_level(4).expect("mip 4");
        assert_eq!((m4w, m4h), (62, 62));
        let (m5w, m5h, _) = src1k.ensure_mip_level(5).expect("mip 5");
        assert_eq!((m5w, m5h), (31, 31));

        let v3 = mip_view_for(&src1k, 3, w1k as f64, h1k as f64).expect("view 3");
        let v4 = mip_view_for(&src1k, 4, w1k as f64, h1k as f64).expect("view 4");
        // Rightmost canvas edge (cx=999.5, cy=500.0) must remain bright in both
        // mip 3 and mip 4 without right-edge dropout or coordinate drift.
        let (_, _, _, a3_edge) = v3.sample_bilinear(999.5, 500.0);
        let (_, _, _, a4_edge) = v4.sample_bilinear(999.5, 500.0);
        assert_eq!(a3_edge, 240);
        assert_eq!(a4_edge, 240);
        // Far left of the bar (cx=940.0, cy=500.0) must stay transparent in both.
        let (_, _, _, a3_out) = v3.sample_bilinear(940.0, 500.0);
        let (_, _, _, a4_out) = v4.sample_bilinear(940.0, 500.0);
        assert_eq!(a3_out, 0);
        assert_eq!(a4_out, 0);
    }

    #[test]
    fn dirty_rect_mip_updates_match_full_rebuild_on_odd_sizes() {
        for &(w, h) in &[(5u32, 3u32), (19u32, 11u32), (17u32, 17u32)] {
            let mut initial = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let a = (((x * 37 + y * 53) % 200) + 55) as u8;
                    let r = ((x * 29) % (a as u32 + 1)) as u8;
                    let g = ((y * 41) % (a as u32 + 1)) as u8;
                    let b = (((x + y) * 19) % (a as u32 + 1)) as u8;
                    set_px(&mut initial, w, x, y, [b, g, r, a]);
                }
            }
            let mut incremental = make_source(w, h, initial.clone());
            // Materialize all mip levels up front.
            assert!(incremental.ensure_mip_level(MAX_MIP_LEVEL).is_some());

            // Test single-pixel updates at corners, odd/even junctions, and
            // trailing edges, plus a multi-rect stroke before rebuilding.
            let rects = [
                (0, 0, 1, 1),
                (2, 1, 1, 1),
                (w - 1, h - 1, 1, 1),
                (w - 2, 0, 2, 1),
                (w / 2, h / 2, 2.min(w - w / 2), 2.min(h - h / 2)),
            ];
            let mut updated = initial;
            for (step, &(rx, ry, rw, rh)) in rects.iter().enumerate() {
                for dy in 0..rh {
                    for dx in 0..rw {
                        let px = [
                            ((step as u8).wrapping_mul(43)).min(220),
                            ((step as u8).wrapping_mul(71)).min(220),
                            ((step as u8).wrapping_mul(97)).min(220),
                            220,
                        ];
                        set_px(&mut updated, w, rx + dx, ry + dy, px);
                        set_px(&mut incremental.bgra_premul, w, rx + dx, ry + dy, px);
                    }
                }
                incremental.mark_mips_dirty_rect(rx, ry, rw, rh);

                let mut fresh = make_source(w, h, updated.clone());
                assert!(fresh.ensure_mip_level(MAX_MIP_LEVEL).is_some());
                assert!(incremental.ensure_mip_level(MAX_MIP_LEVEL).is_some());
                for level in 1..=MAX_MIP_LEVEL {
                    let (fw, fh, fdata) = fresh.ensure_mip_level(level).expect("fresh mip");
                    let (iw, ih, idata) = incremental
                        .ensure_mip_level(level)
                        .expect("incremental mip");
                    assert_eq!((iw, ih), (fw, fh));
                    assert_eq!(
                        idata, fdata,
                        "mip {level} mismatch on {w}x{h} after dirty rect ({rx},{ry},{rw},{rh})"
                    );
                }
            }
        }
    }

    #[test]
    fn mip_view_validation_and_sampling_boundaries() {
        let empty = SourceCanvasCache::new();
        assert!(mip_view_for(&empty, 0, 10.0, 10.0).is_none());

        // Guard must reject `!has_pixels` even when backing buffers are populated.
        let mut stale = make_source(2, 2, vec![255u8; 16]);
        stale.has_pixels = false;
        assert!(mip_view_for(&stale, 0, 2.0, 2.0).is_none());

        // MipView::new rejects invalid dimensions, non-finite canvas extents, and short buffers.
        let one_px = [10u8, 20, 30, 200];
        assert!(MipView::new(&one_px, 0, 1, 1.0, 1.0).is_none());
        assert!(MipView::new(&one_px, 1, 0, 1.0, 1.0).is_none());
        assert!(MipView::new(&one_px, 1, 1, f64::NAN, 1.0).is_none());
        assert!(MipView::new(&one_px, 1, 1, 1.0, f64::INFINITY).is_none());
        assert!(MipView::new(&one_px, 1, 1, -1.0, 1.0).is_none());
        assert!(MipView::new(&one_px, 1, 1, 0.0, 1.0).is_none());
        assert!(MipView::new(&one_px[..3], 1, 1, 1.0, 1.0).is_none());

        // 1x1 boundary sampling returns the sole pixel everywhere without panic.
        let v1 = MipView::new(&one_px, 1, 1, 10.0, 10.0).expect("1x1 view");
        assert_eq!(v1.sample_nearest(-5.0, -5.0), (10, 20, 30, 200));
        assert_eq!(v1.sample_nearest(5.0, 5.0), (10, 20, 30, 200));
        assert_eq!(v1.sample_nearest(999.0, 999.0), (10, 20, 30, 200));
        assert_eq!(v1.sample_bilinear(-5.0, -5.0), (10, 20, 30, 200));
        assert_eq!(v1.sample_bilinear(5.0, 5.0), (10, 20, 30, 200));
        assert_eq!(v1.sample_bilinear(999.0, 999.0), (10, 20, 30, 200));

        // 2x2 view bilinear midpoint equals exact average of all four texels.
        let two_by_two = [
            0, 0, 0, 0, // (0,0)
            100, 0, 0, 100, // (1,0)
            0, 200, 0, 200, // (0,1)
            100, 200, 200, 200, // (1,1)
        ];
        let v2 = MipView::new(&two_by_two, 2, 2, 2.0, 2.0).expect("2x2 view");
        assert_eq!(v2.sample_nearest(0.25, 0.25), (0, 0, 0, 0));
        assert_eq!(v2.sample_nearest(1.75, 1.75), (100, 200, 200, 200));
        assert_eq!(v2.sample_bilinear(0.5, 0.5), (0, 0, 0, 0));
        assert_eq!(v2.sample_bilinear(1.5, 1.5), (100, 200, 200, 200));
        assert_eq!(v2.sample_bilinear(1.0, 1.0), (50, 100, 50, 125));
    }

    #[test]
    fn trilinear_weight_quantization_boundaries_avoid_redundant_mips() {
        // Exact power-of-two scales snap to single level with hi_weight = 0.
        assert_eq!(
            resolve_mip_sample_plan(0.5),
            MipSamplePlan {
                primary_level: 1,
                secondary_level: None,
                hi_weight: 0,
            }
        );
        assert_eq!(
            resolve_mip_sample_plan(0.25),
            MipSamplePlan {
                primary_level: 2,
                secondary_level: None,
                hi_weight: 0,
            }
        );

        // Just below 1.0: hi_weight quantizes to 0 -> stay on mip 0 only.
        assert_eq!(
            resolve_mip_sample_plan(0.9999),
            MipSamplePlan {
                primary_level: 0,
                secondary_level: None,
                hi_weight: 0,
            }
        );
        // Just below 0.5: hi_weight quantizes to 0 -> stay on mip 1 only.
        assert_eq!(
            resolve_mip_sample_plan(0.4999),
            MipSamplePlan {
                primary_level: 1,
                secondary_level: None,
                hi_weight: 0,
            }
        );

        // Just above 0.5: hi_weight quantizes to 256 -> promote to single mip 1.
        assert_eq!(
            resolve_mip_sample_plan(0.5001),
            MipSamplePlan {
                primary_level: 1,
                secondary_level: None,
                hi_weight: 0,
            }
        );
        // Just above 0.25: hi_weight quantizes to 256 -> promote to single mip 2.
        assert_eq!(
            resolve_mip_sample_plan(0.25005),
            MipSamplePlan {
                primary_level: 2,
                secondary_level: None,
                hi_weight: 0,
            }
        );

        // Intermediate scale blends lo and hi with weight strictly inside 1..=255.
        let mid = resolve_mip_sample_plan(0.4);
        assert_eq!(mid.primary_level, 1);
        assert_eq!(mid.secondary_level, Some(2));
        assert!((1..=255).contains(&mid.hi_weight));

        // Verify render_tile_region respects quantized boundaries when allocating mips:
        // at 0.9999x (hi_weight == 0, lo == 0), zero mip levels are allocated.
        let mut src = make_source(16, 16, vec![200u8; 16 * 16 * 4]);
        let mut tile = vec![0u8; 32 * 32 * 4];
        let mut p = CompositeParams {
            paint_w: 32.0,
            paint_h: 32.0,
            scale_factor: 1.0,
            canvas_w: 16,
            canvas_h: 16,
            zoom: 0.9999,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            filter_mode: 1,
            is_dark: false,
            backdrop_rgb: 0xECECEF,
            paper_border_rgb: 0xBCBCC6,
        };
        ViewportCompositor::render_tile_region(
            &mut src,
            &p,
            32,
            32,
            0,
            0,
            32,
            32,
            &mut tile,
            (0, 0, 32, 32),
            true,
        );
        assert_eq!(src.mips.len(), 0);

        // At 0.5x (exact power of two), only mip 1 is allocated.
        p.zoom = 0.5;
        ViewportCompositor::render_tile_region(
            &mut src,
            &p,
            32,
            32,
            0,
            0,
            32,
            32,
            &mut tile,
            (0, 0, 32, 32),
            true,
        );
        assert_eq!(src.mips.len(), 1);

        // At 0.5001x (hi_weight == 256), mip 1 is allocated and used as primary.
        let mut src_hi = make_source(16, 16, vec![200u8; 16 * 16 * 4]);
        p.zoom = 0.5001;
        ViewportCompositor::render_tile_region(
            &mut src_hi,
            &p,
            32,
            32,
            0,
            0,
            32,
            32,
            &mut tile,
            (0, 0, 32, 32),
            true,
        );
        assert_eq!(src_hi.mips.len(), 1);

        // At 0.4x (1..=255), both mip 1 and mip 2 are materialized.
        p.zoom = 0.4;
        ViewportCompositor::render_tile_region(
            &mut src,
            &p,
            32,
            32,
            0,
            0,
            32,
            32,
            &mut tile,
            (0, 0, 32, 32),
            true,
        );
        assert_eq!(src.mips.len(), 2);
    }

    #[test]
    fn local_tile_range_tracks_pan_without_rescaling_tiles() {
        let mut p = CompositeParams {
            paint_w: 1024.0,
            paint_h: 768.0,
            scale_factor: 1.0,
            canvas_w: 2048,
            canvas_h: 1536,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            filter_mode: 1,
            is_dark: false,
            backdrop_rgb: 0xECECEF,
            paper_border_rgb: 0xBCBCC6,
        };
        let cols = (1024u32 / TILE_SIZE) as i64;
        let rows = (768u32 / TILE_SIZE) as i64;
        assert_eq!(
            visible_local_tile_range(&p, 1024, 768),
            Some((0, 0, cols - 1, rows - 1))
        );

        // Panning shifts which local tiles are visible, including negative
        // local coordinates, without changing the local TILE_SIZE grid.
        let tile = TILE_SIZE as i64;
        p.pan_x = 300.0;
        p.pan_y = -100.0;
        assert_eq!(
            visible_local_tile_range(&p, 1024, 768),
            Some((
                (-300i64).div_euclid(tile),
                (100i64).div_euclid(tile),
                (1024i64 - 300 - 1).div_euclid(tile),
                (768i64 + 100 - 1).div_euclid(tile),
            ))
        );

        p.pan_x = 512.0;
        p.pan_y = 256.0;
        assert_eq!(
            visible_local_tile_range(&p, 1024, 768),
            Some((
                (-512i64).div_euclid(tile),
                (-256i64).div_euclid(tile),
                (1024i64 - 512 - 1).div_euclid(tile),
                (768i64 - 256 - 1).div_euclid(tile),
            ))
        );
    }

    #[test]
    fn dirty_local_output_rect_keeps_signed_coordinates_for_cache_updates() {
        let p = CompositeParams {
            paint_w: 512.0,
            paint_h: 512.0,
            scale_factor: 1.0,
            canvas_w: 1024,
            canvas_h: 1024,
            zoom: 1.0,
            pan_x: 900.0,
            pan_y: 900.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            filter_mode: 1,
            is_dark: false,
            backdrop_rgb: 0xECECEF,
            paper_border_rgb: 0xBCBCC6,
        };
        let local = CompositeParams {
            pan_x: 0.0,
            pan_y: 0.0,
            ..p
        };
        let full = dirty_local_output_rect(&local, 512, 512, 0, 0, 1024, 1024).unwrap();
        let shifted = dirty_local_output_rect(&p, 512, 512, 0, 0, 1024, 1024).unwrap();
        // The dirty canvas rectangle maps through pan in output space, while
        // local rasterization itself stays anchored at pan == 0.
        assert_ne!(full, shifted);
        assert!(full.0 <= -4 && full.2 >= 516);
        assert!(shifted.0 > 300 && shifted.2 > 1400);
        assert_eq!(dirty_local_output_rect(&p, 512, 512, 0, 0, 0, 10), None);
        assert!(logical_rect_for_output_rect(0, 0, 256, 256, 512.0, 512.0, 512, 512).0 == 0.0);
        assert_eq!(
            logical_rect_for_local_output_rect(
                -256, -256, 256, 256, 512.0, 512.0, 512, 512, 0.0, 0.0
            ),
            (-256.0, -256.0, 256.0, 256.0)
        );
    }

    #[test]
    fn render_tile_region_renders_negative_and_zero_crossing_local_tiles() {
        // Canvas (1024x1024) is larger than the 512x512 viewport at zoom=1.0,
        // so its pan-independent local output bounds span [-256, 768) on both
        // axes. Both all-negative tiles (col=-1, row=-1) and zero-crossing
        // regions must rasterize actual canvas content rather than backdrop.
        let canvas_bgra = [24u8, 64, 220, 255];
        let backdrop_bgra = [239u8, 236, 236, 255];
        let mut pixels = vec![0u8; 1024 * 1024 * 4];
        for px in pixels.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&canvas_bgra);
        }
        let mut src = make_source(1024, 1024, pixels);
        let p = CompositeParams {
            paint_w: 512.0,
            paint_h: 512.0,
            scale_factor: 1.0,
            canvas_w: 1024,
            canvas_h: 1024,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation_deg: 0.0,
            show_pixel_grid: false,
            filter_mode: 1,
            is_dark: false,
            backdrop_rgb: 0xECECEF,
            paper_border_rgb: 0xBCBCC6,
        };

        // 1. All-negative tile (first cached tile at tx = -TILE_SIZE).
        let ts = TILE_SIZE as usize;
        let mut neg_tile = vec![0u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
        ViewportCompositor::render_tile_region(
            &mut src,
            &p,
            512,
            512,
            -(TILE_SIZE as i64),
            -(TILE_SIZE as i64),
            TILE_SIZE,
            TILE_SIZE,
            &mut neg_tile,
            (0, 0, TILE_SIZE, TILE_SIZE),
            true,
        );
        let half = ts / 2;
        let center_idx = (half * ts + half) * 4;
        assert_eq!(&neg_tile[center_idx..center_idx + 4], &canvas_bgra);
        assert_ne!(&neg_tile[center_idx..center_idx + 4], &backdrop_bgra);

        // 2. Zero-crossing region centered on the local output origin.
        let mut cross_tile = vec![0u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
        let half_tile = (TILE_SIZE / 2) as i64;
        ViewportCompositor::render_tile_region(
            &mut src,
            &p,
            512,
            512,
            -half_tile,
            -half_tile,
            TILE_SIZE,
            TILE_SIZE,
            &mut cross_tile,
            (0, 0, TILE_SIZE, TILE_SIZE),
            true,
        );
        let quarter = ts / 4;
        let three_quarters = (3 * ts) / 4;
        let neg_quadrant = (quarter * ts + quarter) * 4;
        let pos_quadrant = (three_quarters * ts + three_quarters) * 4;
        assert_eq!(&cross_tile[neg_quadrant..neg_quadrant + 4], &canvas_bgra);
        assert_eq!(&cross_tile[pos_quadrant..pos_quadrant + 4], &canvas_bgra);

        // 3. Partial dirty-region update inside an all-negative tile.
        let updated_bgra = [210u8, 180, 30, 255];
        let src_start = 256 - (3 * TILE_SIZE) / 4;
        for y in src_start..src_start + TILE_SIZE / 2 {
            for x in src_start..src_start + TILE_SIZE / 2 {
                set_px(&mut src.bgra_premul, 1024, x, y, updated_bgra);
            }
        }
        ViewportCompositor::render_tile_region(
            &mut src,
            &p,
            512,
            512,
            -(TILE_SIZE as i64),
            -(TILE_SIZE as i64),
            TILE_SIZE,
            TILE_SIZE,
            &mut neg_tile,
            (TILE_SIZE / 4, TILE_SIZE / 4, TILE_SIZE / 2, TILE_SIZE / 2),
            false,
        );
        assert_eq!(&neg_tile[center_idx..center_idx + 4], &updated_bgra);
        let eighth = ts / 8;
        let untouched_idx = (eighth * ts + eighth) * 4;
        assert_eq!(&neg_tile[untouched_idx..untouched_idx + 4], &canvas_bgra);
    }

    #[test]
    fn lru_eviction_never_drops_active_visible_tiles_past_cache_cap() {
        let mut tiles: BTreeMap<(i64, i64), u64> = BTreeMap::new();
        let current_gen = 10;

        // Seed 30 stale tiles from older frames.
        for i in 0..30i64 {
            tiles.insert((-100 - i, 0), 1 + (i as u64 % 5));
        }
        let side = (MAX_CACHED_TILES as f64).sqrt().ceil() as i64 + 1;
        let active_count = side * side;
        // Populate more active visible tiles than MAX_CACHED_TILES.
        for row in 0..side {
            for col in 0..side {
                tiles.insert((col, row), current_gen);
            }
        }

        let mut evicted = Vec::new();
        evict_lru_entries(
            &mut tiles,
            active_count as usize,
            current_gen,
            |&g| g,
            |g| evicted.push(g),
        );

        // Cache cap rises to active_count + 16, evicting 14 stale tiles only.
        let cap = (active_count as usize + 16).max(MAX_CACHED_TILES);
        assert_eq!(tiles.len(), cap);
        assert_eq!(evicted.len(), 14);
        assert!(evicted.iter().all(|&g| g < current_gen));
        for row in 0..side {
            for col in 0..side {
                assert_eq!(
                    tiles.get(&(col, row)),
                    Some(&current_gen),
                    "active visible tile ({col}, {row}) must never be evicted"
                );
            }
        }

        // Even if every cached tile is active in the current frame and exceeds
        // MAX_CACHED_TILES (e.g. conservative visible_count), active tiles stay pinned.
        let mut active_only: BTreeMap<(i64, i64), u64> = BTreeMap::new();
        let pinned_count = MAX_CACHED_TILES as i64 + 26;
        for i in 0..pinned_count {
            active_only.insert((i, 0), current_gen);
        }
        let mut dropped = 0usize;
        evict_lru_entries(&mut active_only, 0, current_gen, |&g| g, |_| dropped += 1);
        assert_eq!(dropped, 0);
        assert_eq!(active_only.len(), pinned_count as usize);
    }

    #[test]
    fn visible_local_tile_range_rejects_non_finite_and_overflowing_pan() {
        let mut p = params();
        p.pan_x = f64::NAN;
        assert_eq!(visible_local_tile_range(&p, 512, 512), None);
        p.pan_x = f64::INFINITY;
        assert_eq!(visible_local_tile_range(&p, 512, 512), None);
        p.pan_x = 0.0;
        p.pan_y = f64::NEG_INFINITY;
        assert_eq!(visible_local_tile_range(&p, 512, 512), None);
        p.pan_y = 1e30;
        assert_eq!(visible_local_tile_range(&p, 512, 512), None);
    }

    #[test]
    fn panned_adjacent_tiles_share_exact_f32_seams() {
        let (paint_w, paint_h) = (1001.0, 667.0);
        let (out_w, out_h) = composite_output_dimensions(paint_w, paint_h, 1.5);
        let (pan_x, pan_y) = (137.3, 89.7);
        // Same-sign positive range: x0 + w0 == x1 bit-for-bit with zero 1-ULP seam.
        for col in 0..5i64 {
            let (x0, _, w0, _) = logical_rect_for_local_output_rect(
                col * TILE_SIZE as i64,
                0,
                TILE_SIZE,
                TILE_SIZE,
                paint_w,
                paint_h,
                out_w,
                out_h,
                pan_x,
                pan_y,
            );
            let (x1, _, _, _) = logical_rect_for_local_output_rect(
                (col + 1) * TILE_SIZE as i64,
                0,
                TILE_SIZE,
                TILE_SIZE,
                paint_w,
                paint_h,
                out_w,
                out_h,
                pan_x,
                pan_y,
            );
            assert_eq!(x0 + w0, x1);
        }
        // Signed/zero-crossing pan range: boundaries stay within sub-1e-4 logical px.
        let (pan_x, pan_y) = (137.3, -89.7);
        for col in -3..4i64 {
            let (x0, _, w0, _) = logical_rect_for_local_output_rect(
                col * TILE_SIZE as i64,
                0,
                TILE_SIZE,
                TILE_SIZE,
                paint_w,
                paint_h,
                out_w,
                out_h,
                pan_x,
                pan_y,
            );
            let (x1, _, _, _) = logical_rect_for_local_output_rect(
                (col + 1) * TILE_SIZE as i64,
                0,
                TILE_SIZE,
                TILE_SIZE,
                paint_w,
                paint_h,
                out_w,
                out_h,
                pan_x,
                pan_y,
            );
            assert!(((x0 + w0) - x1).abs() <= 1e-4);
        }
        for row in -3..4i64 {
            let (_, y0, _, h0) = logical_rect_for_local_output_rect(
                0,
                row * TILE_SIZE as i64,
                TILE_SIZE,
                TILE_SIZE,
                paint_w,
                paint_h,
                out_w,
                out_h,
                pan_x,
                pan_y,
            );
            let (_, y1, _, _) = logical_rect_for_local_output_rect(
                0,
                (row + 1) * TILE_SIZE as i64,
                TILE_SIZE,
                TILE_SIZE,
                paint_w,
                paint_h,
                out_w,
                out_h,
                pan_x,
                pan_y,
            );
            assert!(((y0 + h0) - y1).abs() <= 1e-4);
        }
    }

    #[test]
    fn dirty_tile_flags_cover_intersecting_tiles_only() {
        // 2x2 grid of TILE_SIZE px tiles.
        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 0, 0, 1, 1);
        assert_eq!(flags, [true, false, false, false]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(
            &mut flags,
            2,
            2,
            TILE_SIZE - 1,
            TILE_SIZE - 1,
            TILE_SIZE + 1,
            TILE_SIZE + 1,
        );
        assert_eq!(flags, [true, true, true, true]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, TILE_SIZE, 0, TILE_SIZE + 1, 10);
        assert_eq!(flags, [false, true, false, false]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 400, 400, 500, 500);
        assert_eq!(flags, [false, false, false, true]);

        let mut flags = [false; 4];
        mark_dirty_tile_flags(&mut flags, 2, 2, 10, 10, 10, 20);
        assert_eq!(flags, [false; 4]);
    }

    #[test]
    fn cpu_cache_is_preferred_only_while_dirty_updates_hit_warm_tiles() {
        // Warm CPU tiles matching the current view keep incremental updates
        // while a dirty region is pending.
        assert!(should_prefer_cpu(true, true, true));
        // Once pen-up clears dirty (`dirty_pending == false`), allow switching
        // back to GPU even if CPU tiles are still warm.
        assert!(!should_prefer_cpu(true, true, false));
        // Empty tile cache or mismatched viewport never blocks the GPU path.
        assert!(!should_prefer_cpu(true, false, true));
        assert!(!should_prefer_cpu(true, false, false));
        assert!(!should_prefer_cpu(false, true, true));
        assert!(!should_prefer_cpu(false, false, false));
    }

    #[test]
    fn viewport_base_key_ignores_pan_and_tracks_view_changes() {
        let source = SourceCanvasCache::new();
        let p = params();
        let key = viewport_base_key(&source, &p);
        let panned = CompositeParams {
            pan_x: 37.5,
            pan_y: -12.25,
            ..p
        };
        assert_eq!(key, viewport_base_key(&source, &panned));

        let zoomed = CompositeParams { zoom: 2.0, ..p };
        assert_ne!(key, viewport_base_key(&source, &zoomed));

        let (out_w, out_h) = composite_output_dimensions(p.paint_w, p.paint_h, p.scale_factor);
        assert_eq!(key.out_w, out_w);
        assert_eq!(key.out_h, out_h);
    }
}
