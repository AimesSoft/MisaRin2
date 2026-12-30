//! TFLite F32 operator kernel implementations.

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::{Activation, Padding};

// ---------------------------------------------------------------------------
// Operator implementations
// ---------------------------------------------------------------------------

#[inline]
pub(super) fn compute_pad_before(
    padding: Padding,
    in_size: usize,
    filter_size: usize,
    stride: usize,
    dilation: usize,
    out_size: usize,
) -> isize {
    match padding {
        Padding::Valid => 0,
        Padding::Same => {
            let eff = (filter_size - 1) * dilation + 1;
            let needed = (out_size.saturating_sub(1)) * stride + eff;
            (needed.saturating_sub(in_size) / 2) as isize
        }
    }
}

#[inline(always)]
fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let mut s0 = 0.0f32;
    let mut s1 = 0.0f32;
    let mut s2 = 0.0f32;
    let mut s3 = 0.0f32;
    let chunks_a = a.chunks_exact(4);
    let chunks_b = b.chunks_exact(4);
    let rem_a = chunks_a.remainder();
    let rem_b = chunks_b.remainder();
    for (ca, cb) in chunks_a.zip(chunks_b) {
        s0 += ca[0] * cb[0];
        s1 += ca[1] * cb[1];
        s2 += ca[2] * cb[2];
        s3 += ca[3] * cb[3];
    }
    let mut sum = (s0 + s1) + (s2 + s3);
    for (&xa, &xb) in rem_a.iter().zip(rem_b.iter()) {
        sum += xa * xb;
    }
    sum
}

#[allow(clippy::too_many_arguments)]
pub(super) fn exec_conv2d(
    inp: &[f32],
    inp_shape: &[usize],
    weight: &[f32],
    w_shape: &[usize],
    bias: Option<&[f32]>,
    out_shape: &[usize],
    padding: Padding,
    stride_h: usize,
    stride_w: usize,
    dilation_h: usize,
    dilation_w: usize,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || w_shape.len() != 4 || out_shape.len() != 4 {
        return Err("CONV_2D expects 4D NHWC tensors".to_string());
    }
    let (batch, ih, iw, ic) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (oc, kh, kw, w_ic) = (w_shape[0], w_shape[1], w_shape[2], w_shape[3]);
    let (ob, oh, ow, o_oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if batch != 1 || ob != 1 || ic != w_ic || oc != o_oc {
        return Err(format!(
            "CONV_2D shape mismatch: in={inp_shape:?}, w={w_shape:?}, out={out_shape:?}"
        ));
    }

    let mut out = vec![0.0f32; oh * ow * oc];
    let pad_top = compute_pad_before(padding, ih, kh, stride_h, dilation_h, oh);
    let pad_left = compute_pad_before(padding, iw, kw, stride_w, dilation_w, ow);
    let row_stride_out = ow * oc;

    if kh == 1 && kw == 1 && dilation_h == 1 && dilation_w == 1 && pad_top == 0 && pad_left == 0 {
        // Fast path for 1x1 pointwise convolutions (dominant in MobileNet/BlazePalm).
        let process_row = |(oy, out_row): (usize, &mut [f32])| {
            let iy = oy * stride_h;
            for ox in 0..ow {
                let ix = ox * stride_w;
                let x = &inp[(iy * iw + ix) * ic..(iy * iw + ix + 1) * ic];
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];

                let mut c = 0;
                while c + 4 <= oc {
                    let w0 = &weight[c * ic..(c + 1) * ic];
                    let w1 = &weight[(c + 1) * ic..(c + 2) * ic];
                    let w2 = &weight[(c + 2) * ic..(c + 3) * ic];
                    let w3 = &weight[(c + 3) * ic..(c + 4) * ic];
                    let mut a0 = bias.map_or(0.0, |b| b[c]);
                    let mut a1 = bias.map_or(0.0, |b| b[c + 1]);
                    let mut a2 = bias.map_or(0.0, |b| b[c + 2]);
                    let mut a3 = bias.map_or(0.0, |b| b[c + 3]);
                    for k in 0..ic {
                        let xv = x[k];
                        a0 += xv * w0[k];
                        a1 += xv * w1[k];
                        a2 += xv * w2[k];
                        a3 += xv * w3[k];
                    }
                    out_px[c] = activation.apply(a0);
                    out_px[c + 1] = activation.apply(a1);
                    out_px[c + 2] = activation.apply(a2);
                    out_px[c + 3] = activation.apply(a3);
                    c += 4;
                }
                while c < oc {
                    let w = &weight[c * ic..(c + 1) * ic];
                    let acc = bias.map_or(0.0, |b| b[c]) + dot_f32(x, w);
                    out_px[c] = activation.apply(acc);
                    c += 1;
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        out.par_chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
        #[cfg(target_family = "wasm")]
        out.chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
    } else {
        // General KxK convolution using a per-pixel im2col patch so dot products are contiguous.
        let patch_len = kh * kw * ic;
        let process_row = |(oy, out_row): (usize, &mut [f32])| {
            let mut patch = vec![0.0f32; patch_len];
            for ox in 0..ow {
                patch.fill(0.0);
                for ky in 0..kh {
                    let iy = (oy * stride_h) as isize + (ky * dilation_h) as isize - pad_top;
                    if iy < 0 || iy >= ih as isize {
                        continue;
                    }
                    let iy_u = iy as usize;
                    for kx in 0..kw {
                        let ix = (ox * stride_w) as isize + (kx * dilation_w) as isize - pad_left;
                        if ix < 0 || ix >= iw as isize {
                            continue;
                        }
                        let ix_u = ix as usize;
                        let src = &inp[(iy_u * iw + ix_u) * ic..(iy_u * iw + ix_u + 1) * ic];
                        let dst_off = (ky * kw + kx) * ic;
                        patch[dst_off..dst_off + ic].copy_from_slice(src);
                    }
                }
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];
                for c in 0..oc {
                    let w = &weight[c * patch_len..(c + 1) * patch_len];
                    let acc = bias.map_or(0.0, |b| b[c]) + dot_f32(&patch, w);
                    out_px[c] = activation.apply(acc);
                }
            }
        };

        #[cfg(not(target_family = "wasm"))]
        out.par_chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
        #[cfg(target_family = "wasm")]
        out.chunks_mut(row_stride_out)
            .enumerate()
            .for_each(process_row);
    }

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn exec_depthwise_conv2d(
    inp: &[f32],
    inp_shape: &[usize],
    weight: &[f32],
    w_shape: &[usize],
    bias: Option<&[f32]>,
    out_shape: &[usize],
    padding: Padding,
    stride_h: usize,
    stride_w: usize,
    depth_multiplier: usize,
    dilation_h: usize,
    dilation_w: usize,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || w_shape.len() != 4 || out_shape.len() != 4 {
        return Err("DEPTHWISE_CONV_2D expects 4D NHWC tensors".to_string());
    }
    let (batch, ih, iw, ic) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (kh, kw, oc) = (w_shape[1], w_shape[2], w_shape[3]);
    let (ob, oh, ow, o_oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if batch != 1 || ob != 1 || oc != o_oc || ic * depth_multiplier != oc {
        return Err(format!(
            "DEPTHWISE_CONV_2D shape mismatch: in={inp_shape:?}, w={w_shape:?}, out={out_shape:?}, dm={depth_multiplier}"
        ));
    }

    let mut out = vec![0.0f32; oh * ow * oc];
    let pad_top = compute_pad_before(padding, ih, kh, stride_h, dilation_h, oh);
    let pad_left = compute_pad_before(padding, iw, kw, stride_w, dilation_w, ow);
    let row_stride_out = ow * oc;

    let process_row = |(oy, out_row): (usize, &mut [f32])| {
        if depth_multiplier == 1 {
            for ox in 0..ow {
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];
                if let Some(b) = bias {
                    out_px.copy_from_slice(b);
                } else {
                    out_px.fill(0.0);
                }
                for ky in 0..kh {
                    let iy = (oy * stride_h) as isize + (ky * dilation_h) as isize - pad_top;
                    if iy < 0 || iy >= ih as isize {
                        continue;
                    }
                    let iy_u = iy as usize;
                    for kx in 0..kw {
                        let ix = (ox * stride_w) as isize + (kx * dilation_w) as isize - pad_left;
                        if ix < 0 || ix >= iw as isize {
                            continue;
                        }
                        let ix_u = ix as usize;
                        let inp_px = &inp[(iy_u * iw + ix_u) * ic..(iy_u * iw + ix_u + 1) * ic];
                        let w_px = &weight[(ky * kw + kx) * oc..(ky * kw + kx + 1) * oc];
                        for ch in 0..oc {
                            out_px[ch] += inp_px[ch] * w_px[ch];
                        }
                    }
                }
                if activation != Activation::None {
                    for v in out_px.iter_mut() {
                        *v = activation.apply(*v);
                    }
                }
            }
        } else {
            for ox in 0..ow {
                let out_px = &mut out_row[ox * oc..(ox + 1) * oc];
                if let Some(b) = bias {
                    out_px.copy_from_slice(b);
                } else {
                    out_px.fill(0.0);
                }
                for ky in 0..kh {
                    let iy = (oy * stride_h) as isize + (ky * dilation_h) as isize - pad_top;
                    if iy < 0 || iy >= ih as isize {
                        continue;
                    }
                    let iy_u = iy as usize;
                    for kx in 0..kw {
                        let ix = (ox * stride_w) as isize + (kx * dilation_w) as isize - pad_left;
                        if ix < 0 || ix >= iw as isize {
                            continue;
                        }
                        let ix_u = ix as usize;
                        let inp_px = &inp[(iy_u * iw + ix_u) * ic..(iy_u * iw + ix_u + 1) * ic];
                        let w_px = &weight[(ky * kw + kx) * oc..(ky * kw + kx + 1) * oc];
                        for c_in in 0..ic {
                            let x = inp_px[c_in];
                            let base = c_in * depth_multiplier;
                            for m in 0..depth_multiplier {
                                out_px[base + m] += x * w_px[base + m];
                            }
                        }
                    }
                }
                if activation != Activation::None {
                    for v in out_px.iter_mut() {
                        *v = activation.apply(*v);
                    }
                }
            }
        }
    };

    #[cfg(not(target_family = "wasm"))]
    out.par_chunks_mut(row_stride_out)
        .enumerate()
        .for_each(process_row);
    #[cfg(target_family = "wasm")]
    out.chunks_mut(row_stride_out)
        .enumerate()
        .for_each(process_row);

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn exec_max_pool2d(
    inp: &[f32],
    inp_shape: &[usize],
    out_shape: &[usize],
    padding: Padding,
    stride_h: usize,
    stride_w: usize,
    filter_h: usize,
    filter_w: usize,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || out_shape.len() != 4 {
        return Err("MAX_POOL_2D expects 4D NHWC tensors".to_string());
    }
    let (_, ih, iw, c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (_, oh, ow, oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if c != oc {
        return Err("MAX_POOL_2D channel mismatch".to_string());
    }
    let pad_top = compute_pad_before(padding, ih, filter_h, stride_h, 1, oh);
    let pad_left = compute_pad_before(padding, iw, filter_w, stride_w, 1, ow);
    let mut out = vec![f32::NEG_INFINITY; oh * ow * c];

    for oy in 0..oh {
        for ox in 0..ow {
            let out_px = &mut out[(oy * ow + ox) * c..(oy * ow + ox + 1) * c];
            for fy in 0..filter_h {
                let iy = (oy * stride_h) as isize + fy as isize - pad_top;
                if iy < 0 || iy >= ih as isize {
                    continue;
                }
                let iy_u = iy as usize;
                for fx in 0..filter_w {
                    let ix = (ox * stride_w) as isize + fx as isize - pad_left;
                    if ix < 0 || ix >= iw as isize {
                        continue;
                    }
                    let ix_u = ix as usize;
                    let inp_px = &inp[(iy_u * iw + ix_u) * c..(iy_u * iw + ix_u + 1) * c];
                    for ch in 0..c {
                        if inp_px[ch] > out_px[ch] {
                            out_px[ch] = inp_px[ch];
                        }
                    }
                }
            }
            if activation != Activation::None {
                for v in out_px.iter_mut() {
                    *v = activation.apply(*v);
                }
            }
        }
    }
    Ok(out)
}

fn broadcast_strides(shape: &[usize], out_rank: usize) -> Vec<usize> {
    let mut strides = vec![0usize; out_rank];
    let pad = out_rank.saturating_sub(shape.len());
    let mut s = 1usize;
    for i in (0..shape.len()).rev() {
        let dim = shape[i];
        strides[pad + i] = if dim == 1 { 0 } else { s };
        s *= dim;
    }
    strides
}

pub(super) fn exec_add(
    a: &[f32],
    a_shape: &[usize],
    b: &[f32],
    b_shape: &[usize],
    out_shape: &[usize],
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if a_shape == b_shape && a.len() == b.len() {
        let mut out = vec![0.0f32; a.len()];
        for i in 0..a.len() {
            out[i] = activation.apply(a[i] + b[i]);
        }
        return Ok(out);
    }

    let rank = out_shape.len();
    let total: usize = out_shape.iter().product();
    let sa = broadcast_strides(a_shape, rank);
    let sb = broadcast_strides(b_shape, rank);
    let mut out = vec![0.0f32; total];
    let mut coord = vec![0usize; rank];

    for val in &mut out {
        let mut ia = 0usize;
        let mut ib = 0usize;
        for d in 0..rank {
            ia += coord[d] * sa[d];
            ib += coord[d] * sb[d];
        }
        *val = activation.apply(a[ia] + b[ib]);
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < out_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    Ok(out)
}

pub(super) fn exec_prelu(
    inp: &[f32],
    inp_shape: &[usize],
    alpha: &[f32],
    alpha_shape: &[usize],
) -> Result<Vec<f32>, String> {
    let mut out = vec![0.0f32; inp.len()];
    if let Some(&c) = inp_shape.last() {
        if alpha.len() == c {
            // Common BlazePalm case: input [1, H, W, C], alpha [1, 1, C]
            for (dst_px, src_px) in out.chunks_exact_mut(c).zip(inp.chunks_exact(c)) {
                for ch in 0..c {
                    let x = src_px[ch];
                    dst_px[ch] = if x >= 0.0 { x } else { x * alpha[ch] };
                }
            }
            return Ok(out);
        }
    }

    let rank = inp_shape.len();
    let s_alpha = broadcast_strides(alpha_shape, rank);
    let mut coord = vec![0usize; rank];
    for (idx, &x) in inp.iter().enumerate() {
        let mut ia = 0usize;
        for d in 0..rank {
            ia += coord[d] * s_alpha[d];
        }
        out[idx] = if x >= 0.0 { x } else { x * alpha[ia] };
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < inp_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    Ok(out)
}

pub(super) fn exec_pad(
    inp: &[f32],
    inp_shape: &[usize],
    paddings: &[i32],
    out_shape: &[usize],
) -> Result<Vec<f32>, String> {
    let rank = inp_shape.len();
    if paddings.len() != rank * 2 || out_shape.len() != rank {
        return Err(format!(
            "PAD rank mismatch: in={inp_shape:?}, pad_len={}, out={out_shape:?}",
            paddings.len()
        ));
    }
    let total: usize = out_shape.iter().product();
    let mut out = vec![0.0f32; total];

    if rank == 4 {
        let (in_n, in_h, in_w, in_c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
        let (_on, oh, ow, oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
        let (pn, ph, pw, pc) = (
            paddings[0] as usize,
            paddings[2] as usize,
            paddings[4] as usize,
            paddings[6] as usize,
        );
        for n in 0..in_n {
            for y in 0..in_h {
                for x in 0..in_w {
                    let src_off = ((n * in_h + y) * in_w + x) * in_c;
                    let dst_off = (((n + pn) * oh + (y + ph)) * ow + (x + pw)) * oc + pc;
                    out[dst_off..dst_off + in_c].copy_from_slice(&inp[src_off..src_off + in_c]);
                }
            }
        }
        return Ok(out);
    }

    // Generic N-D zero padding
    let mut out_strides = vec![1usize; rank];
    for d in (0..rank.saturating_sub(1)).rev() {
        out_strides[d] = out_strides[d + 1] * out_shape[d + 1];
    }
    let mut coord = vec![0usize; rank];
    for &v in inp {
        let mut dst = 0usize;
        for d in 0..rank {
            dst += (coord[d] + paddings[d * 2] as usize) * out_strides[d];
        }
        out[dst] = v;
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < inp_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    Ok(out)
}

pub(super) fn exec_resize_bilinear(
    inp: &[f32],
    inp_shape: &[usize],
    out_shape: &[usize],
    align_corners: bool,
    half_pixel_centers: bool,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || out_shape.len() != 4 {
        return Err("RESIZE_BILINEAR expects 4D NHWC tensors".to_string());
    }
    let (_, ih, iw, c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let (_, oh, ow, oc) = (out_shape[0], out_shape[1], out_shape[2], out_shape[3]);
    if c != oc {
        return Err("RESIZE_BILINEAR channel mismatch".to_string());
    }

    let scale_h = if align_corners && oh > 1 {
        (ih - 1) as f32 / (oh - 1) as f32
    } else {
        ih as f32 / oh as f32
    };
    let scale_w = if align_corners && ow > 1 {
        (iw - 1) as f32 / (ow - 1) as f32
    } else {
        iw as f32 / ow as f32
    };

    let mut out = vec![0.0f32; oh * ow * c];
    let max_y = (ih - 1) as isize;
    let max_x = (iw - 1) as isize;

    for oy in 0..oh {
        let in_y = if half_pixel_centers {
            (oy as f32 + 0.5) * scale_h - 0.5
        } else {
            oy as f32 * scale_h
        };
        let yf = in_y.floor();
        let y0 = (yf as isize).clamp(0, max_y) as usize;
        let y1 = (in_y.ceil() as isize).clamp(0, max_y) as usize;
        let ly = in_y - yf;
        let wy0 = 1.0 - ly;
        let wy1 = ly;

        for ox in 0..ow {
            let in_x = if half_pixel_centers {
                (ox as f32 + 0.5) * scale_w - 0.5
            } else {
                ox as f32 * scale_w
            };
            let xf = in_x.floor();
            let x0 = (xf as isize).clamp(0, max_x) as usize;
            let x1 = (in_x.ceil() as isize).clamp(0, max_x) as usize;
            let lx = in_x - xf;
            let wx0 = 1.0 - lx;
            let wx1 = lx;

            let p00 = &inp[(y0 * iw + x0) * c..(y0 * iw + x0 + 1) * c];
            let p01 = &inp[(y0 * iw + x1) * c..(y0 * iw + x1 + 1) * c];
            let p10 = &inp[(y1 * iw + x0) * c..(y1 * iw + x0 + 1) * c];
            let p11 = &inp[(y1 * iw + x1) * c..(y1 * iw + x1 + 1) * c];
            let dst = &mut out[(oy * ow + ox) * c..(oy * ow + ox + 1) * c];
            for ch in 0..c {
                let top = p00[ch] * wx0 + p01[ch] * wx1;
                let bot = p10[ch] * wx0 + p11[ch] * wx1;
                dst[ch] = top * wy0 + bot * wy1;
            }
        }
    }
    Ok(out)
}

pub(super) fn exec_concat(
    inputs: &[(&[f32], &[usize])],
    out_shape: &[usize],
    axis: i32,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    let rank = out_shape.len();
    let ax = if axis < 0 {
        (rank as i32 + axis) as usize
    } else {
        axis as usize
    };
    if ax >= rank {
        return Err(format!(
            "CONCATENATION axis {axis} out of range for rank {rank}"
        ));
    }
    let outer: usize = out_shape[..ax].iter().product();
    let inner: usize = out_shape[ax + 1..].iter().product();
    let out_ax = out_shape[ax];
    let mut out = vec![0.0f32; outer * out_ax * inner];

    let mut ax_offset = 0usize;
    for &(data, shape) in inputs {
        let in_ax = shape[ax];
        let chunk = in_ax * inner;
        for o in 0..outer {
            let src = &data[o * chunk..(o + 1) * chunk];
            let dst_start = (o * out_ax + ax_offset) * inner;
            let dst = &mut out[dst_start..dst_start + chunk];
            if activation == Activation::None {
                dst.copy_from_slice(src);
            } else {
                for (d, &s) in dst.iter_mut().zip(src.iter()) {
                    *d = activation.apply(s);
                }
            }
        }
        ax_offset += in_ax;
    }
    Ok(out)
}

pub(super) fn exec_mean(
    inp: &[f32],
    inp_shape: &[usize],
    axes: &[i32],
    out_shape: &[usize],
) -> Result<Vec<f32>, String> {
    let rank = inp_shape.len();
    let mut reduced = vec![false; rank];
    for &a in axes {
        let ax = if a < 0 {
            (rank as i32 + a) as usize
        } else {
            a as usize
        };
        if ax >= rank {
            return Err(format!("MEAN axis {a} out of bounds for rank {rank}"));
        }
        reduced[ax] = true;
    }

    // Fast path for global spatial average pooling [1, H, W, C] over axes [1, 2]
    if rank == 4 && inp_shape[0] == 1 && !reduced[0] && reduced[1] && reduced[2] && !reduced[3] {
        let spatial = inp_shape[1] * inp_shape[2];
        let c = inp_shape[3];
        let mut out = vec![0.0f32; c];
        for px in inp.chunks_exact(c) {
            for ch in 0..c {
                out[ch] += px[ch];
            }
        }
        let inv = 1.0 / spatial as f32;
        for v in &mut out {
            *v *= inv;
        }
        return Ok(out);
    }

    let out_total: usize = out_shape.iter().product();
    let mut out = vec![0.0f32; out_total];
    let mut reduce_count = 1usize;
    let mut kept_dims = Vec::new();
    for (d, &sz) in inp_shape.iter().enumerate() {
        if reduced[d] {
            reduce_count *= sz;
        } else {
            kept_dims.push((d, sz));
        }
    }
    let mut out_strides = vec![1usize; kept_dims.len()];
    for i in (0..kept_dims.len().saturating_sub(1)).rev() {
        out_strides[i] = out_strides[i + 1] * kept_dims[i + 1].1;
    }
    let mut coord = vec![0usize; rank];
    for &v in inp {
        let mut oi = 0usize;
        for (k, &(d, _)) in kept_dims.iter().enumerate() {
            oi += coord[d] * out_strides[k];
        }
        out[oi] += v;
        for d in (0..rank).rev() {
            coord[d] += 1;
            if coord[d] < inp_shape[d] {
                break;
            }
            coord[d] = 0;
        }
    }
    let inv = 1.0 / reduce_count as f32;
    for v in &mut out {
        *v *= inv;
    }
    Ok(out)
}

pub(super) fn exec_fully_connected(
    inp: &[f32],
    _inp_shape: &[usize],
    weight: &[f32],
    w_shape: &[usize],
    bias: Option<&[f32]>,
    activation: Activation,
) -> Result<Vec<f32>, String> {
    if w_shape.len() != 2 {
        return Err(format!(
            "FULLY_CONNECTED weight must be 2D, got {w_shape:?}"
        ));
    }
    let out_dim = w_shape[0];
    let in_dim = w_shape[1];
    if inp.len() % in_dim != 0 {
        return Err(format!(
            "FULLY_CONNECTED input len {} not divisible by in_dim {in_dim}",
            inp.len()
        ));
    }
    let batches = inp.len() / in_dim;
    let mut out = vec![0.0f32; batches * out_dim];
    for b in 0..batches {
        let x = &inp[b * in_dim..(b + 1) * in_dim];
        for o in 0..out_dim {
            let w = &weight[o * in_dim..(o + 1) * in_dim];
            let acc = bias.map_or(0.0, |bs| bs[o]) + dot_f32(x, w);
            out[b * out_dim + o] = activation.apply(acc);
        }
    }
    Ok(out)
}

pub(super) fn exec_depth_to_space(
    inp: &[f32],
    inp_shape: &[usize],
    out_shape: &[usize],
    block_size: usize,
) -> Result<Vec<f32>, String> {
    if inp_shape.len() != 4 || out_shape.len() != 4 {
        return Err("DEPTH_TO_SPACE expects 4D NHWC tensors".to_string());
    }
    if block_size == 0 {
        return Err("DEPTH_TO_SPACE block_size must be >= 1".to_string());
    }
    let (batch, in_h, in_w, in_c) = (inp_shape[0], inp_shape[1], inp_shape[2], inp_shape[3]);
    let b2 = block_size * block_size;
    if in_c % b2 != 0 {
        return Err(format!(
            "DEPTH_TO_SPACE input channels {in_c} not divisible by block_size^2 ({b2})"
        ));
    }
    let out_c = in_c / b2;
    let out_h = in_h * block_size;
    let out_w = in_w * block_size;
    if out_shape != [batch, out_h, out_w, out_c] {
        return Err(format!(
            "DEPTH_TO_SPACE output shape mismatch: expected {:?}, got {out_shape:?}",
            [batch, out_h, out_w, out_c]
        ));
    }

    let mut out = vec![0.0f32; batch * out_h * out_w * out_c];
    for n in 0..batch {
        for y in 0..in_h {
            for x in 0..in_w {
                let in_px_base = ((n * in_h + y) * in_w + x) * in_c;
                for by in 0..block_size {
                    let oy = y * block_size + by;
                    for bx in 0..block_size {
                        let ox = x * block_size + bx;
                        let src_off = in_px_base + (by * block_size + bx) * out_c;
                        let dst_off = ((n * out_h + oy) * out_w + ox) * out_c;
                        out[dst_off..dst_off + out_c]
                            .copy_from_slice(&inp[src_off..src_off + out_c]);
                    }
                }
            }
        }
    }
    Ok(out)
}
