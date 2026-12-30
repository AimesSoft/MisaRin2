use crate::handref::types::{OverlayCircle, OverlayLine, OverlayPolyline, ViewportOverlay};
use super::camera::to_u8;

// ───────────────────────────── Anti-Aliased 2D Overlay Rasterizer ─────────────────────────────

#[inline]
fn blend_pixel_over(dst: &mut [u8], src_rgba: [u8; 4], coverage: f32) {
    let sa = (src_rgba[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if sa <= 1e-4 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        return;
    }
    let inv_a = 1.0 / out_a;
    for c in 0..3 {
        let sc = src_rgba[c] as f32 / 255.0;
        let dc = dst[c] as f32 / 255.0;
        let oc = (sc * sa + dc * da * (1.0 - sa)) * inv_a;
        dst[c] = to_u8(oc);
    }
    dst[3] = to_u8(out_a);
}

fn draw_aa_segment(
    buf: &mut [u8],
    width: usize,
    height: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    line_width: f32,
    color: [u8; 4],
    dashed: bool,
    dash_phase: f32,
) {
    let half_w = (line_width * 0.5).max(0.5);
    let pad = half_w + 1.5;
    let min_x = x0.min(x1) - pad;
    let max_x = x0.max(x1) + pad;
    let min_y = y0.min(y1) - pad;
    let max_y = y0.max(y1) + pad;
    if max_x < 0.0 || max_y < 0.0 || min_x >= width as f32 || min_y >= height as f32 {
        return;
    }
    let ix0 = min_x.floor().max(0.0) as usize;
    let ix1 = max_x.ceil().min((width - 1) as f32) as usize;
    let iy0 = min_y.floor().max(0.0) as usize;
    let iy1 = max_y.ceil().min((height - 1) as f32) as usize;

    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = dx * dx + dy * dy;
    let len = len_sq.sqrt();
    let dash_len = (line_width * 3.5).max(6.0);
    let gap_len = (line_width * 2.2).max(4.0);
    let period = dash_len + gap_len;

    for py in iy0..=iy1 {
        let y = py as f32 + 0.5;
        let row = py * width * 4;
        for px in ix0..=ix1 {
            let x = px as f32 + 0.5;
            let t = if len_sq > 1e-6 {
                (((x - x0) * dx + (y - y0) * dy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let qx = x0 + dx * t;
            let qy = y0 + dy * t;
            let dist = ((x - qx) * (x - qx) + (y - qy) * (y - qy)).sqrt();
            let mut cov = (half_w + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            if dashed {
                let s = (dash_phase + t * len) % period;
                if s > dash_len {
                    // Smooth dash edges
                    let edge = (s - dash_len).min(period - s);
                    cov *= (0.5 - edge).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        continue;
                    }
                }
            }
            let off = row + px * 4;
            blend_pixel_over(&mut buf[off..off + 4], color, cov);
        }
    }
}

fn draw_aa_circle(buf: &mut [u8], width: usize, height: usize, c: &OverlayCircle) {
    let outer = c.radius + c.stroke_width * 0.5 + 1.5;
    let min_x = c.cx - outer;
    let max_x = c.cx + outer;
    let min_y = c.cy - outer;
    let max_y = c.cy + outer;
    if max_x < 0.0 || max_y < 0.0 || min_x >= width as f32 || min_y >= height as f32 {
        return;
    }
    let ix0 = min_x.floor().max(0.0) as usize;
    let ix1 = max_x.ceil().min((width - 1) as f32) as usize;
    let iy0 = min_y.floor().max(0.0) as usize;
    let iy1 = max_y.ceil().min((height - 1) as f32) as usize;
    let half_sw = c.stroke_width * 0.5;

    for py in iy0..=iy1 {
        let y = py as f32 + 0.5;
        let row = py * width * 4;
        for px in ix0..=ix1 {
            let x = px as f32 + 0.5;
            let dist = ((x - c.cx) * (x - c.cx) + (y - c.cy) * (y - c.cy)).sqrt();
            let off = row + px * 4;
            if c.fill[3] > 0 {
                let fill_cov = (c.radius + 0.5 - dist).clamp(0.0, 1.0);
                if fill_cov > 0.0 {
                    blend_pixel_over(&mut buf[off..off + 4], c.fill, fill_cov);
                }
            }
            if c.stroke[3] > 0 && c.stroke_width > 0.0 {
                let ring_dist = (dist - c.radius).abs();
                let stroke_cov = (half_sw + 0.5 - ring_dist).clamp(0.0, 1.0);
                if stroke_cov > 0.0 {
                    blend_pixel_over(&mut buf[off..off + 4], c.stroke, stroke_cov);
                }
            }
        }
    }
}

/// Draw anti-aliased 2D overlay primitives directly onto an RGBA8 framebuffer.
pub fn draw_overlay(buf: &mut [u8], width: usize, height: usize, overlay: &ViewportOverlay) {
    for line in &overlay.lines {
        let &OverlayLine {
            x0,
            y0,
            x1,
            y1,
            width: w,
            color,
            dashed,
        } = line;
        draw_aa_segment(buf, width, height, x0, y0, x1, y1, w, color, dashed, 0.0);
    }
    for poly in &overlay.polylines {
        let OverlayPolyline {
            points,
            width: w,
            color,
            dashed,
        } = poly;
        let mut phase = 0.0f32;
        for seg in points.windows(2) {
            let [x0, y0] = seg[0];
            let [x1, y1] = seg[1];
            draw_aa_segment(
                buf, width, height, x0, y0, x1, y1, *w, *color, *dashed, phase,
            );
            phase += ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        }
    }
    for circle in &overlay.circles {
        draw_aa_circle(buf, width, height, circle);
    }
}
