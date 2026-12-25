//! 1:1 port of `src/garment/SeamTexture.ts`.
//!
//! Generates an anti-aliased `Arc<GrayTexture>` at **`4096 px`** width (adaptive height matching `CutSheet`
//! aspect ratio, ~`2 px/mm` on a 2 m sheet) with exact polygon `clip()` isolation per cut piece:
//! - 3-layer pressed seam `GROOVE` (`[5.0 mm @ 0.10, 2.6 mm @ 0.22, 1.2 mm @ 0.45]`);
//! - 3-layer overlapping `LAP_SHADE` (`[26 mm @ 0.05, 18 mm @ 0.08, 12 mm @ 0.14]`);
//! - `5 mm` inward-offset dashed `STITCH` topstitching (`trough` `2.25 mm @ 0.10` + dashed `thread`
//!   `0.9 mm @ 0.42`, dash `[3.0 mm, 1.2 mm]`);
//! - `HOLE_SHADE` (`0.80`) punched belt holes;
//! - Horizontal Down-jacket `quilting` grooves + stitches.

use std::sync::Arc;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use crate::handref::types::GrayTexture;

use super::cut::{CutOutline, CutSheet, Quilting};

/// Fixed horizontal resolution (`SeamTexture.ts:5`).
pub const SEAM_TEXTURE_WIDTH: u32 = 4096;

/// Pressed seam groove layers: `(width_meters, alpha)` (`SeamTexture.ts:7-11`).
pub const GROOVE_LAYERS: [(f32, f32); 3] = [(0.005, 0.10), (0.0026, 0.22), (0.0012, 0.45)];

/// Under-lap cast shadow layers: `(width_meters, alpha)` (`SeamTexture.ts:13-17`).
pub const LAP_SHADE_LAYERS: [(f32, f32); 3] = [(0.026, 0.05), (0.018, 0.08), (0.012, 0.14)];

/// Topstitch parameters in meters (`SeamTexture.ts:19`).
pub const STITCH_OFFSET: f32 = 0.005;
pub const STITCH_WIDTH: f32 = 0.0009;
pub const STITCH_DASH_ON: f32 = 0.003;
pub const STITCH_DASH_OFF: f32 = 0.0012;
pub const STITCH_TROUGH_ALPHA: f32 = 0.10;
pub const STITCH_THREAD_ALPHA: f32 = 0.42;

/// Belt hole darkening opacity (`SeamTexture.ts:22`).
pub const HOLE_SHADE_ALPHA: f32 = 0.80;

/// Rasterized 4096-px seam & topstitch texture paired with its `[u, v]` meter-to-`[0, 1]` repeat scale.
#[derive(Debug, Clone)]
pub struct RasterizedSeamTexture {
    pub texture: Arc<GrayTexture>,
    /// Multipliers `[1 / sheet_width, scale / tex_height]` matching `SeamTexture.repeat` (`SeamTexture.ts:48`).
    pub uv_repeat: [f32; 2],
}

impl RasterizedSeamTexture {
    /// Converts 2D cut coordinates in meters `[u_m, v_m]` into `[0.0, 1.0]^2` texture UVs.
    #[inline]
    pub fn normalize_uv(&self, uv_meters: [f32; 2]) -> [f32; 2] {
        [
            uv_meters[0] * self.uv_repeat[0],
            uv_meters[1] * self.uv_repeat[1],
        ]
    }
}

struct RenderedPieceBox {
    x0: u32,
    y0: u32,
    width: u32,
    height: u32,
    /// Grayscale values in `[0.0, 1.0]` inside this piece's tight pixel box (`1.0` = untouched white).
    gray: Vec<f32>,
}

/// 1:1 `SeamTexture.draw` (`SeamTexture.ts:35-52`).
pub fn build_seam_texture(sheet: &CutSheet) -> RasterizedSeamTexture {
    let sheet_w = sheet.size[0].max(1e-3);
    let sheet_h = sheet.size[1].max(1e-3);
    let scale = SEAM_TEXTURE_WIDTH as f32 / sheet_w;
    let tex_w = SEAM_TEXTURE_WIDTH;
    let tex_h = ((sheet_h * scale).ceil() as u32).max(1);

    #[cfg(not(target_family = "wasm"))]
    let boxes: Vec<Option<RenderedPieceBox>> = sheet
        .outlines
        .par_iter()
        .map(|outline| render_piece_box(outline, sheet.quilting, scale, tex_w, tex_h))
        .collect();

    #[cfg(target_family = "wasm")]
    let boxes: Vec<Option<RenderedPieceBox>> = sheet
        .outlines
        .iter()
        .map(|outline| render_piece_box(outline, sheet.quilting, scale, tex_w, tex_h))
        .collect();

    let mut data = vec![255u8; (tex_w * tex_h) as usize];
    for piece_box in boxes.into_iter().flatten() {
        for ly in 0..piece_box.height {
            let gy = piece_box.y0 + ly;
            let dst_row = (gy * tex_w + piece_box.x0) as usize;
            let src_row = (ly * piece_box.width) as usize;
            for lx in 0..piece_box.width as usize {
                let g = piece_box.gray[src_row + lx];
                if g < 1.0 {
                    let cur = data[dst_row + lx] as f32 * (1.0 / 255.0);
                    data[dst_row + lx] = ((cur * g).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
    }

    RasterizedSeamTexture {
        texture: Arc::new(GrayTexture {
            width: tex_w,
            height: tex_h,
            data,
        }),
        uv_repeat: [1.0 / sheet_w, scale / tex_h as f32],
    }
}

fn render_piece_box(
    outline: &CutOutline,
    quilting: Option<Quilting>,
    scale: f32,
    tex_w: u32,
    tex_h: u32,
) -> Option<RenderedPieceBox> {
    let n = outline.points.len();
    if n < 3 {
        return None;
    }

    let poly_px: Vec<[f32; 2]> = outline
        .points
        .iter()
        .map(|&[x, y]| [x * scale, y * scale])
        .collect();

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &[px, py] in &poly_px {
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }
    let x0 = (min_x.floor().max(0.0) as u32).min(tex_w - 1);
    let y0 = (min_y.floor().max(0.0) as u32).min(tex_h - 1);
    let x1 = ((max_x.ceil() as u32) + 1).min(tex_w);
    let y1 = ((max_y.ceil() as u32) + 1).min(tex_h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }

    let bw = x1 - x0;
    let bh = y1 - y0;
    let len = (bw * bh) as usize;

    // 1. 4x4 supersampled polygon clip mask matching `context.clip()` (`SeamTexture.ts:60-63`).
    let clip_mask = build_aa_clip_mask(&poly_px, x0, y0, bw, bh);
    let mut gray = vec![1.0f32; len];

    // Signed shoelace orientation `inward` (`SeamTexture.ts:65`).
    let mut area2 = 0.0f32;
    for i in 0..n {
        let p = outline.points[i];
        let q = outline.points[(i + 1) % n];
        area2 += p[0] * q[1] - q[0] * p[1];
    }
    let inward = if area2 > 0.0 {
        1.0
    } else if area2 < 0.0 {
        -1.0
    } else {
        0.0
    };

    let mut ctx = PieceCanvas {
        x0,
        y0,
        bw,
        bh,
        scale,
        clip_mask: &clip_mask,
        gray: &mut gray,
    };

    // 2. Outline runs (`SeamTexture.ts:66-74`)
    for run in &outline.runs {
        if run.fold || run.dart {
            continue;
        }
        let line: Vec<[f32; 2]> = (0..=run.segments)
            .map(|k| outline.points[(run.start + k) % n])
            .collect();
        if !run.lapped {
            ctx.draw_layered(&[line.as_slice()], &GROOVE_LAYERS);
        } else if !run.stitched {
            ctx.draw_layered(&[line.as_slice()], &LAP_SHADE_LAYERS);
        }
        if run.stitched {
            let shifted = offset_polyline(&line, inward * STITCH_OFFSET);
            ctx.draw_stitch(&shifted);
        }
    }

    // 3. Surface marks (`SeamTexture.ts:75-79`)
    for mark in &outline.marks {
        if mark.points.len() < 2 {
            continue;
        }
        if mark.groove {
            ctx.draw_layered(&[mark.points.as_slice()], &GROOVE_LAYERS);
        }
        if mark.stitched {
            ctx.draw_stitch(&mark.points);
        }
    }

    // 4. Down-jacket quilting (`SeamTexture.ts:81-93`)
    if let (Some(q_spec), Some(quilt_base)) = (quilting, outline.quilt) {
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut bottom = f32::INFINITY;
        let mut top = f32::NEG_INFINITY;
        for &[u, v] in &outline.points {
            left = left.min(u);
            right = right.max(u);
            bottom = bottom.min(v);
            top = top.max(v);
        }
        let spacing = q_spec.spacing.max(1e-4);
        let mut k = ((bottom - quilt_base) / spacing).ceil() as i32;
        while quilt_base + k as f32 * spacing < top {
            let y = quilt_base + k as f32 * spacing;
            let line = [[left, y], [right, y]];
            ctx.draw_layered(&[&line], &GROOVE_LAYERS);
            ctx.draw_stitch(&line);
            k += 1;
        }
    }

    // 5. Punched belt holes (`SeamTexture.ts:94-103`)
    if let Some(ref holes) = outline.holes {
        for &center in &holes.centers {
            ctx.fill_circle(center, holes.radius, HOLE_SHADE_ALPHA);
        }
    }

    Some(RenderedPieceBox {
        x0,
        y0,
        width: bw,
        height: bh,
        gray,
    })
}

fn build_aa_clip_mask(poly_px: &[[f32; 2]], x0: u32, y0: u32, bw: u32, bh: u32) -> Vec<f32> {
    let mut counts = vec![0u8; (bw * bh) as usize];
    let n = poly_px.len();
    let mut intersections: Vec<f32> = Vec::with_capacity(32);

    // 4 vertical sub-scanlines per pixel row x 4 horizontal sub-samples per pixel column = 16x AA clip!
    const SUB: usize = 4;
    for ly in 0..bh {
        for sy in 0..SUB {
            let y = y0 as f32 + ly as f32 + (sy as f32 + 0.5) / SUB as f32;
            intersections.clear();
            let mut j = n - 1;
            for i in 0..n {
                let yi = poly_px[i][1];
                let yj = poly_px[j][1];
                if (yi > y) != (yj > y) {
                    let x = poly_px[i][0] + (poly_px[j][0] - poly_px[i][0]) * (y - yi) / (yj - yi);
                    intersections.push(x - x0 as f32);
                }
                j = i;
            }
            if intersections.len() < 2 {
                continue;
            }
            intersections.sort_by(|a, b| a.total_cmp(b));
            let row_base = (ly * bw) as usize;
            for pair in intersections.chunks_exact(2) {
                let xa = pair[0].max(0.0);
                let xb = pair[1].min(bw as f32);
                if xb <= xa {
                    continue;
                }
                let ix0 = (xa.floor() as usize).min(bw as usize - 1);
                let ix1 = (xb.ceil() as usize).min(bw as usize);
                for lx in ix0..ix1 {
                    let px = lx as f32;
                    if px >= xa && px + 1.0 <= xb {
                        counts[row_base + lx] += SUB as u8;
                    } else {
                        for sx in 0..SUB {
                            let sample_x = px + (sx as f32 + 0.5) / SUB as f32;
                            if sample_x >= xa && sample_x < xb {
                                counts[row_base + lx] += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    let inv = 1.0 / (SUB * SUB) as f32;
    counts.into_iter().map(|c| c as f32 * inv).collect()
}

/// 1:1 `offset` (`SeamTexture.ts:129-136`).
pub fn offset_polyline(line: &[[f32; 2]], distance: f32) -> Vec<[f32; 2]> {
    let n = line.len();
    (0..n)
        .map(|i| {
            let [x, y] = line[i];
            let [ax, ay] = line[i.saturating_sub(1)];
            let [bx, by] = line[(i + 1).min(n - 1)];
            let dx = bx - ax;
            let dy = by - ay;
            let len = dx.hypot(dy);
            if len > 1e-12 {
                [x - (dy / len) * distance, y + (dx / len) * distance]
            } else {
                [x, y]
            }
        })
        .collect()
}

fn dash_polyline(line: &[[f32; 2]], on_len: f32, off_len: f32) -> Vec<Vec<[f32; 2]>> {
    let on_d = (on_len as f64).max(1e-5);
    let off_d = (off_len as f64).max(1e-5);
    let period = on_d + off_d;
    let eps = 1e-7_f64;

    let mut dashes: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut cur_dash: Vec<[f32; 2]> = Vec::new();
    let mut s = 0.0_f64;

    for seg in line.windows(2) {
        let p0 = [seg[0][0] as f64, seg[0][1] as f64];
        let p1 = [seg[1][0] as f64, seg[1][1] as f64];
        let seg_len = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
        if seg_len <= eps {
            continue;
        }
        let mut t = 0.0_f64;
        while t < seg_len - eps {
            let mut phase = s.rem_euclid(period);
            if (period - phase) <= eps {
                phase = 0.0;
            }
            if phase < on_d - eps {
                let rem_on = (on_d - phase).max(eps);
                let step = (seg_len - t).min(rem_on).max(eps);
                let a0 = (t / seg_len).clamp(0.0, 1.0);
                let a1 = ((t + step) / seg_len).clamp(0.0, 1.0);
                let start_pt = [
                    (p0[0] + (p1[0] - p0[0]) * a0) as f32,
                    (p0[1] + (p1[1] - p0[1]) * a0) as f32,
                ];
                let end_pt = [
                    (p0[0] + (p1[0] - p0[0]) * a1) as f32,
                    (p0[1] + (p1[1] - p0[1]) * a1) as f32,
                ];
                if cur_dash.is_empty() {
                    cur_dash.push(start_pt);
                }
                cur_dash.push(end_pt);
                t += step;
                s += step;
                if (phase + step) >= on_d - eps && cur_dash.len() >= 2 {
                    dashes.push(std::mem::take(&mut cur_dash));
                }
            } else {
                if cur_dash.len() >= 2 {
                    dashes.push(std::mem::take(&mut cur_dash));
                } else {
                    cur_dash.clear();
                }
                let rem_off = (period - phase).max(eps);
                let step = (seg_len - t).min(rem_off).max(eps);
                t += step;
                s += step;
            }
        }
    }
    if cur_dash.len() >= 2 {
        dashes.push(cur_dash);
    }
    dashes
}

struct PieceCanvas<'a> {
    x0: u32,
    y0: u32,
    bw: u32,
    bh: u32,
    scale: f32,
    clip_mask: &'a [f32],
    gray: &'a mut [f32],
}

impl<'a> PieceCanvas<'a> {
    fn draw_layered(&mut self, polylines: &[&[[f32; 2]]], layers: &[(f32, f32)]) {
        for &(width_m, alpha) in layers {
            self.stroke_polylines(polylines, width_m, alpha);
        }
    }

    fn draw_stitch(&mut self, line: &[[f32; 2]]) {
        self.stroke_polylines(&[line], STITCH_WIDTH * 2.5, STITCH_TROUGH_ALPHA);
        let dashes = dash_polyline(line, STITCH_DASH_ON, STITCH_DASH_OFF);
        let refs: Vec<&[[f32; 2]]> = dashes.iter().map(|d| d.as_slice()).collect();
        if !refs.is_empty() {
            self.stroke_polylines(&refs, STITCH_WIDTH, STITCH_THREAD_ALPHA);
        }
    }

    /// Rasterizes the union of `polylines` with `lineWidth = width_m * scale`, `lineJoin = 'round'`,
    /// `lineCap = 'butt'`, composited once at `alpha` so segment joints never double-darken.
    fn stroke_polylines(&mut self, polylines: &[&[[f32; 2]]], width_m: f32, alpha: f32) {
        let half_w = 0.5 * width_m * self.scale;
        let pad = half_w + 1.0;

        #[derive(Clone, Copy)]
        struct SegPx {
            ax: f32,
            ay: f32,
            ux: f32,
            uy: f32,
            len: f32,
            min_x: f32,
            max_x: f32,
            min_y: f32,
            max_y: f32,
            join_start: bool,
            join_end: bool,
        }

        let mut segs: Vec<SegPx> = Vec::new();
        let mut g_min_x = f32::INFINITY;
        let mut g_min_y = f32::INFINITY;
        let mut g_max_x = f32::NEG_INFINITY;
        let mut g_max_y = f32::NEG_INFINITY;

        for &line in polylines {
            if line.len() < 2 {
                continue;
            }
            let closed = (line[0][0] - line[line.len() - 1][0]).abs() < 1e-6
                && (line[0][1] - line[line.len() - 1][1]).abs() < 1e-6;
            for k in 0..line.len() - 1 {
                let ax = line[k][0] * self.scale;
                let ay = line[k][1] * self.scale;
                let bx = line[k + 1][0] * self.scale;
                let by = line[k + 1][1] * self.scale;
                let dx = bx - ax;
                let dy = by - ay;
                let len = dx.hypot(dy);
                if len <= 1e-5 {
                    continue;
                }
                let s_min_x = ax.min(bx) - pad;
                let s_max_x = ax.max(bx) + pad;
                let s_min_y = ay.min(by) - pad;
                let s_max_y = ay.max(by) + pad;
                g_min_x = g_min_x.min(s_min_x);
                g_max_x = g_max_x.max(s_max_x);
                g_min_y = g_min_y.min(s_min_y);
                g_max_y = g_max_y.max(s_max_y);
                segs.push(SegPx {
                    ax,
                    ay,
                    ux: dx / len,
                    uy: dy / len,
                    len,
                    min_x: s_min_x,
                    max_x: s_max_x,
                    min_y: s_min_y,
                    max_y: s_max_y,
                    join_start: closed || k > 0,
                    join_end: closed || (k + 2 < line.len()),
                });
            }
        }
        if segs.is_empty() {
            return;
        }

        let lx0 = ((g_min_x.floor() as i32) - self.x0 as i32).clamp(0, self.bw as i32) as u32;
        let lx1 = ((g_max_x.ceil() as i32) + 1 - self.x0 as i32).clamp(0, self.bw as i32) as u32;
        let ly0 = ((g_min_y.floor() as i32) - self.y0 as i32).clamp(0, self.bh as i32) as u32;
        let ly1 = ((g_max_y.ceil() as i32) + 1 - self.y0 as i32).clamp(0, self.bh as i32) as u32;
        if lx1 <= lx0 || ly1 <= ly0 {
            return;
        }

        let mut row_segs: Vec<SegPx> = Vec::with_capacity(segs.len());
        for ly in ly0..ly1 {
            let py = (self.y0 + ly) as f32 + 0.5;
            row_segs.clear();
            for &s in &segs {
                if py >= s.min_y && py <= s.max_y {
                    row_segs.push(s);
                }
            }
            if row_segs.is_empty() {
                continue;
            }
            let row_base = (ly * self.bw) as usize;
            for lx in lx0..lx1 {
                let idx = row_base + lx as usize;
                let clip_cov = self.clip_mask[idx];
                if clip_cov <= 0.0 {
                    continue;
                }
                let px = (self.x0 + lx) as f32 + 0.5;
                let mut max_cov = 0.0f32;
                for s in &row_segs {
                    if px < s.min_x || px > s.max_x {
                        continue;
                    }
                    let rx = px - s.ax;
                    let ry = py - s.ay;
                    let along = rx * s.ux + ry * s.uy;
                    let perp = (rx * s.uy - ry * s.ux).abs();
                    if along >= 0.0 && along <= s.len {
                        let cov = (half_w + 0.5 - perp).clamp(0.0, 1.0);
                        max_cov = max_cov.max(cov);
                    } else if along < 0.0 {
                        if s.join_start {
                            let d = rx.hypot(ry);
                            max_cov = max_cov.max((half_w + 0.5 - d).clamp(0.0, 1.0));
                        } else if along > -0.5 {
                            let cap_cov = (along + 0.5).clamp(0.0, 1.0)
                                * (half_w + 0.5 - perp).clamp(0.0, 1.0);
                            max_cov = max_cov.max(cap_cov);
                        }
                    } else if s.join_end {
                        let ex = rx - s.ux * s.len;
                        let ey = ry - s.uy * s.len;
                        let d = ex.hypot(ey);
                        max_cov = max_cov.max((half_w + 0.5 - d).clamp(0.0, 1.0));
                    } else if along < s.len + 0.5 {
                        let cap_cov = (s.len + 0.5 - along).clamp(0.0, 1.0)
                            * (half_w + 0.5 - perp).clamp(0.0, 1.0);
                        max_cov = max_cov.max(cap_cov);
                    }
                    if max_cov >= 1.0 {
                        break;
                    }
                }
                if max_cov > 0.0 {
                    self.gray[idx] *= 1.0 - alpha * max_cov * clip_cov;
                }
            }
        }
    }

    fn fill_circle(&mut self, center_m: [f32; 2], radius_m: f32, alpha: f32) {
        let cx = center_m[0] * self.scale;
        let cy = center_m[1] * self.scale;
        let r = radius_m * self.scale;
        let pad = r + 1.0;
        let lx0 = (((cx - pad).floor() as i32) - self.x0 as i32).clamp(0, self.bw as i32) as u32;
        let lx1 = (((cx + pad).ceil() as i32) + 1 - self.x0 as i32).clamp(0, self.bw as i32) as u32;
        let ly0 = (((cy - pad).floor() as i32) - self.y0 as i32).clamp(0, self.bh as i32) as u32;
        let ly1 = (((cy + pad).ceil() as i32) + 1 - self.y0 as i32).clamp(0, self.bh as i32) as u32;

        for ly in ly0..ly1 {
            let py = (self.y0 + ly) as f32 + 0.5;
            let row_base = (ly * self.bw) as usize;
            for lx in lx0..lx1 {
                let idx = row_base + lx as usize;
                let clip_cov = self.clip_mask[idx];
                if clip_cov <= 0.0 {
                    continue;
                }
                let px = (self.x0 + lx) as f32 + 0.5;
                let d = (px - cx).hypot(py - cy);
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.gray[idx] *= 1.0 - alpha * cov * clip_cov;
                }
            }
        }
    }
}
