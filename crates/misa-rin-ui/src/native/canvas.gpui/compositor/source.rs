use misa_rin_core::native_bridge;

/// Maximum mip level for box-filtered downscaling (`2^5 = 32x` reduction).
pub(super) const MAX_MIP_LEVEL: usize = 5;

pub(super) struct MipLevel {
    width: u32,
    height: u32,
    bgra_premul: Vec<u8>,
    dirty: Option<(u32, u32, u32, u32)>,
    full_dirty: bool,
}

/// Persistent Premultiplied BGRA8 canvas pixel backing updated incrementally
/// from `misa-rin-core` via `misarin_bridge_pull_dirty_bgra_premul`, paired
/// with an incremental 2x box-filtered mip chain for high-quality downscaling.
pub struct SourceCanvasCache {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
    pub has_pixels: bool,
    pub last_pixel_rev: u64,
    dirty_rect: Option<(u32, u32, u32, u32)>,
    dirty_full: bool,
    dirty_buf: Vec<u8>,
    pub(super) mips: Vec<MipLevel>,
}

impl SourceCanvasCache {
    pub fn new() -> Self {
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
    pub fn pull_dirty_if_needed(&mut self) -> bool {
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
    pub fn take_dirty(&mut self) -> Option<(Option<(u32, u32, u32, u32)>, bool)> {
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

    pub(super) fn mark_mips_dirty_rect(&mut self, x: u32, y: u32, w: u32, h: u32) {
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
    pub(super) fn ensure_mip_level(&mut self, level: usize) -> Option<(u32, u32, &[u8])> {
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

pub(super) struct MipView<'a> {
    pixels: &'a [u8],
    scale_x: f64,
    scale_y: f64,
    max_x: i32,
    max_y: i32,
    stride: usize,
}

impl<'a> MipView<'a> {
    pub(super) fn new(pixels: &'a [u8], width: u32, height: u32, cw: f64, ch: f64) -> Option<Self> {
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
    pub(super) fn sample_bilinear(&self, cx: f64, cy: f64) -> (u32, u32, u32, u32) {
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
    pub(super) fn sample_nearest(&self, cx: f64, cy: f64) -> (u32, u32, u32, u32) {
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
pub(super) fn mip_lod_levels(effective_scale: f64) -> (usize, usize, f64) {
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
pub(super) struct MipSamplePlan {
    pub(super) primary_level: usize,
    pub(super) secondary_level: Option<usize>,
    pub(super) hi_weight: u32,
}

pub(super) fn resolve_mip_sample_plan(effective_scale: f64) -> MipSamplePlan {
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

pub(super) fn mip_view_for<'a>(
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

