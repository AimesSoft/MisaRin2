// ============================================================================
// 3. 2D 抗锯齿 Gizmo 叠加图元与软件光栅化器
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseOverlayLine {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub width: f32,
    pub color: [u8; 4],
    pub dashed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoseOverlayPolyline {
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    pub color: [u8; 4],
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseOverlayCircle {
    pub cx: f32,
    pub cy: f32,
    pub radius: f32,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub stroke_width: f32,
}

/// 视口骨骼连线、7 主控 IK 圆球与选中关节合法自由度旋转圆弧叠加层
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimePoseGizmoOverlay {
    pub lines: Vec<PoseOverlayLine>,
    pub polylines: Vec<PoseOverlayPolyline>,
    pub circles: Vec<PoseOverlayCircle>,
}

#[inline]
fn to_u8_clamped(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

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
        dst[c] = to_u8_clamped(oc);
    }
    dst[3] = to_u8_clamped(out_a);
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
    if width == 0 || height == 0 {
        return;
    }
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
    let dash_len = (line_width * 3.2).max(5.5);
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
            let dist = (x - qx).hypot(y - qy);
            let mut cov = (half_w + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            if dashed {
                let s = (dash_phase + t * len) % period;
                if s > dash_len {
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

fn draw_aa_circle(buf: &mut [u8], width: usize, height: usize, c: &PoseOverlayCircle) {
    if width == 0 || height == 0 {
        return;
    }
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
            let dist = (x - c.cx).hypot(y - c.cy);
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

/// 将 `AnimePoseGizmoOverlay` 抗锯齿矢量叠加绘制到 RGBA8 帧缓冲区上
pub fn draw_pose_gizmo_overlay(
    buf: &mut [u8],
    width: u32,
    height: u32,
    overlay: &AnimePoseGizmoOverlay,
) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || buf.len() < w.saturating_mul(h).saturating_mul(4) {
        return;
    }
    for line in &overlay.lines {
        draw_aa_segment(
            buf,
            w,
            h,
            line.x0,
            line.y0,
            line.x1,
            line.y1,
            line.width,
            line.color,
            line.dashed,
            0.0,
        );
    }
    for poly in &overlay.polylines {
        let mut phase = 0.0f32;
        for seg in poly.points.windows(2) {
            let [x0, y0] = seg[0];
            let [x1, y1] = seg[1];
            draw_aa_segment(
                buf,
                w,
                h,
                x0,
                y0,
                x1,
                y1,
                poly.width,
                poly.color,
                poly.dashed,
                phase,
            );
            phase += (x1 - x0).hypot(y1 - y0);
        }
    }
    for circle in &overlay.circles {
        draw_aa_circle(buf, w, h, circle);
    }
}
