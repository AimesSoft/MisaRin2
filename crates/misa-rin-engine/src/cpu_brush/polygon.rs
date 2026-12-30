#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

use super::primitives::*;

#[cfg(test)]
pub(super) fn signed_distance_to_polygon(px: f32, py: f32, vertices: &[(f32, f32)]) -> f32 {
    let count = vertices.len();
    if count < 3 {
        return f32::INFINITY;
    }
    let mut min_dist_sq = f32::INFINITY;
    let mut inside = false;
    for i in 0..count {
        let (ax, ay) = vertices[i];
        let (bx, by) = vertices[(i + 1) % count];
        let abx = bx - ax;
        let aby = by - ay;
        let mut proj = 0.0;
        let denom = abx * abx + aby * aby;
        if denom > 0.0 {
            proj = ((px - ax) * abx + (py - ay) * aby) / denom;
            if proj < 0.0 {
                proj = 0.0;
            } else if proj > 1.0 {
                proj = 1.0;
            }
        }
        let closest_x = ax + abx * proj;
        let closest_y = ay + aby * proj;
        let dx = px - closest_x;
        let dy = py - closest_y;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq < min_dist_sq {
            min_dist_sq = dist_sq;
        }
        if (ay > py) != (by > py) {
            let x = ax + (bx - ax) * (py - ay) / (by - ay);
            if px < x {
                inside = !inside;
            }
        }
    }
    let distance = (min_dist_sq.max(0.0)).sqrt();
    if inside {
        -distance
    } else {
        distance
    }
}

#[cfg(test)]
pub(super) fn polygon_coverage_at_point(
    px: f32,
    py: f32,
    vertices: &[(f32, f32)],
    feather: f32,
) -> f32 {
    let signed_distance = signed_distance_to_polygon(px, py, vertices);
    if !signed_distance.is_finite() {
        return 0.0;
    }
    if feather <= 0.0 {
        return if signed_distance <= 0.0 { 1.0 } else { 0.0 };
    }
    if signed_distance <= -feather {
        return 1.0;
    }
    if signed_distance >= feather {
        return 0.0;
    }
    (feather - signed_distance) / (2.0 * feather)
}

#[derive(Clone, Copy)]
struct PolyEdge {
    ax: f32,
    ay: f32,
    abx: f32,
    aby: f32,
    inv_denom: f32,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    by: f32,
    inv_dy: f32,
}

#[derive(Clone, Copy)]
struct ActiveScanEdge {
    edge_idx: usize,
    ix0: i32,
    ix1: i32,
}

#[inline(always)]
fn sd_to_coverage(signed_distance: f32, feather: f32) -> f32 {
    if !signed_distance.is_finite() {
        return 0.0;
    }
    if feather <= 0.0 {
        return if signed_distance <= 0.0 { 1.0 } else { 0.0 };
    }
    if signed_distance <= -feather {
        return 1.0;
    }
    if signed_distance >= feather {
        return 0.0;
    }
    (feather - signed_distance) / (2.0 * feather)
}

#[inline(always)]
fn dist_sq_to_poly_edge(px: f32, py: f32, e: &PolyEdge) -> f32 {
    let proj = if e.inv_denom > 0.0 {
        (((px - e.ax) * e.abx + (py - e.ay) * e.aby) * e.inv_denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (e.ax + e.abx * proj);
    let dy = py - (e.ay + e.aby * proj);
    dx * dx + dy * dy
}

#[inline(always)]
fn parity_from_sorted_crossings(px: f32, crossings: &[f32]) -> bool {
    let first_gt = crossings.partition_point(|&cx| cx <= px);
    ((crossings.len() - first_gt) & 1) == 1
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn fill_solid_span(
    row_pixels: &mut [u32],
    row_selection: Option<&[u8]>,
    x0: usize,
    x1: usize,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
) {
    if x0 > x1 {
        return;
    }
    let opaque_src = src_a >= 0.9999;
    match row_selection {
        None => {
            let slice = &mut row_pixels[x0..=x1];
            if erase != 0 {
                if opaque_src {
                    slice.fill(0);
                } else {
                    for px in slice {
                        *px = blend_erase(*px, src_a);
                    }
                }
            } else if opaque_src {
                slice.fill(color_argb);
            } else {
                for px in slice {
                    *px = blend_paint(*px, src_r, src_g, src_b, src_a);
                }
            }
        }
        Some(sel) => {
            if erase != 0 {
                for x in x0..=x1 {
                    let s = sel[x];
                    if s == 0 {
                        continue;
                    }
                    if s == 255 && opaque_src {
                        row_pixels[x] = 0;
                    } else {
                        let alpha = src_a * (s as f32 * (1.0 / 255.0));
                        row_pixels[x] = blend_erase(row_pixels[x], alpha);
                    }
                }
            } else {
                for x in x0..=x1 {
                    let s = sel[x];
                    if s == 0 {
                        continue;
                    }
                    if s == 255 && opaque_src {
                        row_pixels[x] = color_argb;
                    } else {
                        let alpha = src_a * (s as f32 * (1.0 / 255.0));
                        row_pixels[x] = blend_paint(row_pixels[x], src_r, src_g, src_b, alpha);
                    }
                }
            }
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn blend_polygon_pixel(
    pixel: &mut u32,
    coverage: f32,
    selected: f32,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
) {
    if coverage <= 0.0 {
        return;
    }
    let alpha = if coverage >= 0.999 {
        src_a
    } else {
        clamp01(coverage * src_a)
    } * selected;
    if alpha <= 0.0 {
        return;
    }
    if alpha >= 0.9999 {
        *pixel = if erase != 0 { 0 } else { color_argb };
    } else {
        let dst = *pixel;
        *pixel = if erase != 0 {
            blend_erase(dst, alpha)
        } else {
            blend_paint(dst, src_r, src_g, src_b, alpha)
        };
    }
}

fn detect_axis_aligned_rect(
    vertices: &[(f32, f32)],
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
) -> Option<(f32, f32, f32, f32)> {
    if vertices.len() != 4 || max_x <= min_x || max_y <= min_y {
        return None;
    }
    const EPS: f32 = 1e-4;
    let mut area2 = 0.0f64;
    for i in 0..4 {
        let (ax, ay) = vertices[i];
        let (bx, by) = vertices[(i + 1) & 3];
        let horiz = (ay - by).abs() <= EPS;
        let vert = (ax - bx).abs() <= EPS;
        if !horiz && !vert {
            return None;
        }
        area2 += (ax as f64) * (by as f64) - (bx as f64) * (ay as f64);
    }
    let expected_area = (max_x - min_x) as f64 * (max_y - min_y) as f64;
    if (area2.abs() * 0.5 - expected_area).abs() > expected_area * 1e-3 + 1e-3 {
        return None;
    }
    Some((min_x, min_y, max_x, max_y))
}

#[inline(always)]
fn rect_coverage_at_point(
    px: f32,
    py: f32,
    rx0: f32,
    ry0: f32,
    rx1: f32,
    ry1: f32,
    feather: f32,
) -> f32 {
    let dx = (rx0 - px).max(px - rx1);
    let dy = (ry0 - py).max(py - ry1);
    let sd = if dx > 0.0 && dy > 0.0 {
        (dx * dx + dy * dy).sqrt()
    } else {
        dx.max(dy)
    };
    sd_to_coverage(sd, feather)
}

#[allow(clippy::too_many_arguments)]
fn fill_axis_aligned_rect_row(
    y: i32,
    row_pixels: &mut [u32],
    row_selection: Option<&[u8]>,
    min_px: i32,
    max_px: i32,
    rx0: f32,
    ry0: f32,
    rx1: f32,
    ry1: f32,
    feather: f32,
    band_radius: f32,
    supersample: i32,
    step: f32,
    start: f32,
    inv_sample_count: f32,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
) {
    let py = y as f32 + 0.5;
    let y_outside = py < ry0 - band_radius || py > ry1 + band_radius;
    if y_outside {
        return;
    }
    let y_strictly_inside = py > ry0 + band_radius && py < ry1 - band_radius;
    let inner_x0 = (rx0 + band_radius).ceil() as i32;
    let inner_x1 = (rx1 - band_radius).floor() as i32;

    let eval_pixel = |x: i32, row_pixels: &mut [u32]| {
        let ux = x as usize;
        let selected = match row_selection {
            Some(sel) => {
                let s = sel[ux];
                if s == 0 {
                    return;
                }
                s as f32 * (1.0 / 255.0)
            }
            None => 1.0,
        };
        let px = x as f32 + 0.5;
        let coverage = if supersample <= 1 {
            rect_coverage_at_point(px, py, rx0, ry0, rx1, ry1, feather)
        } else {
            let mut acc = 0.0f32;
            for sy in 0..supersample {
                let sample_py = py + start + sy as f32 * step;
                for sx in 0..supersample {
                    let sample_px = px + start + sx as f32 * step;
                    acc +=
                        rect_coverage_at_point(sample_px, sample_py, rx0, ry0, rx1, ry1, feather);
                }
            }
            acc * inv_sample_count
        };
        blend_polygon_pixel(
            &mut row_pixels[ux],
            coverage,
            selected,
            color_argb,
            src_r,
            src_g,
            src_b,
            src_a,
            erase,
        );
    };

    if y_strictly_inside && inner_x0 <= inner_x1 {
        let clamped_inner_x0 = inner_x0.max(min_px);
        let clamped_inner_x1 = inner_x1.min(max_px);
        let left_end = (clamped_inner_x0 - 1).min(max_px);
        for x in min_px..=left_end {
            eval_pixel(x, row_pixels);
        }
        if clamped_inner_x0 <= clamped_inner_x1 {
            fill_solid_span(
                row_pixels,
                row_selection,
                clamped_inner_x0 as usize,
                clamped_inner_x1 as usize,
                color_argb,
                src_r,
                src_g,
                src_b,
                src_a,
                erase,
            );
        }
        let right_start = (clamped_inner_x1 + 1).max(min_px);
        for x in right_start..=max_px {
            eval_pixel(x, row_pixels);
        }
    } else {
        for x in min_px..=max_px {
            eval_pixel(x, row_pixels);
        }
    }
}

#[derive(Default)]
struct PolygonScanScratch {
    active: Vec<ActiveScanEdge>,
    x_crossings: Vec<f32>,
    intervals: Vec<(i32, i32)>,
    merged: Vec<(i32, i32)>,
    dist_edges: Vec<usize>,
    sub_crossings: Vec<f32>,
}

#[allow(clippy::too_many_arguments)]
fn fill_polygon_scanline(
    y: i32,
    row_pixels: &mut [u32],
    row_selection: Option<&[u8]>,
    edges: &[PolyEdge],
    min_px: i32,
    max_px: i32,
    feather: f32,
    band_radius: f32,
    band_radius_sq: f32,
    supersample: i32,
    step: f32,
    start: f32,
    inv_sample_count: f32,
    color_argb: u32,
    src_r: f32,
    src_g: f32,
    src_b: f32,
    src_a: f32,
    erase: u8,
    scratch: &mut PolygonScanScratch,
) {
    let py = y as f32 + 0.5;
    scratch.active.clear();
    scratch.x_crossings.clear();
    scratch.intervals.clear();
    scratch.merged.clear();

    for (edge_idx, e) in edges.iter().enumerate() {
        if py < e.min_y - band_radius || py > e.max_y + band_radius {
            continue;
        }
        if (e.ay > py) != (e.by > py) {
            scratch.x_crossings.push(e.ax + (py - e.ay) * e.inv_dy);
        }
        // Exact tight X interval where any point (x, py) can be within `band_radius` of segment AB.
        let (x_lo, x_hi) = if e.aby.abs() < 1e-6 {
            (e.min_x - band_radius, e.max_x + band_radius)
        } else {
            let inv_aby = 1.0 / e.aby;
            let ta = (py - band_radius - e.ay) * inv_aby;
            let tb = (py + band_radius - e.ay) * inv_aby;
            let t0 = ta.min(tb).clamp(0.0, 1.0);
            let t1 = ta.max(tb).clamp(0.0, 1.0);
            let xa = e.ax + e.abx * t0;
            let xb = e.ax + e.abx * t1;
            (xa.min(xb) - band_radius, xa.max(xb) + band_radius)
        };
        let ix0 = (x_lo - 0.5).floor() as i32;
        let ix1 = (x_hi - 0.5).ceil() as i32;
        scratch.active.push(ActiveScanEdge { edge_idx, ix0, ix1 });
        if ix1 >= min_px && ix0 <= max_px {
            scratch.intervals.push((ix0.max(min_px), ix1.min(max_px)));
        }
    }

    if scratch.active.is_empty() && scratch.x_crossings.is_empty() {
        return;
    }

    scratch.x_crossings.sort_unstable_by(|a, b| a.total_cmp(b));

    if !scratch.intervals.is_empty() {
        scratch.intervals.sort_unstable_by_key(|&(a, _)| a);
        let mut cur = scratch.intervals[0];
        for &(a, b) in &scratch.intervals[1..] {
            if a <= cur.1 + 1 {
                if b > cur.1 {
                    cur.1 = b;
                }
            } else {
                scratch.merged.push(cur);
                cur = (a, b);
            }
        }
        scratch.merged.push(cur);
    }

    // Walk [min_px..=max_px], alternating pure spans (exact constant coverage 0 or 1)
    // and narrow boundary band spans.
    let mut cursor = min_px;
    let merged_len = scratch.merged.len();
    for m_idx in 0..=merged_len {
        let pure_end = if m_idx < merged_len {
            scratch.merged[m_idx].0 - 1
        } else {
            max_px
        };
        if cursor <= pure_end {
            let sample_x = cursor as f32 + 0.5;
            if parity_from_sorted_crossings(sample_x, &scratch.x_crossings) {
                fill_solid_span(
                    row_pixels,
                    row_selection,
                    cursor as usize,
                    pure_end as usize,
                    color_argb,
                    src_r,
                    src_g,
                    src_b,
                    src_a,
                    erase,
                );
            }
        }

        if m_idx == merged_len {
            break;
        }
        let (bx0, bx1) = scratch.merged[m_idx];
        for x in bx0..=bx1 {
            let ux = x as usize;
            let selected = match row_selection {
                Some(sel) => {
                    let s = sel[ux];
                    if s == 0 {
                        continue;
                    }
                    s as f32 * (1.0 / 255.0)
                }
                None => 1.0,
            };

            let px = x as f32 + 0.5;
            scratch.dist_edges.clear();
            let mut center_dist_sq = f32::INFINITY;
            for ae in &scratch.active {
                if x >= ae.ix0 && x <= ae.ix1 {
                    scratch.dist_edges.push(ae.edge_idx);
                    let d2 = dist_sq_to_poly_edge(px, py, &edges[ae.edge_idx]);
                    if d2 < center_dist_sq {
                        center_dist_sq = d2;
                    }
                }
            }

            let coverage = if center_dist_sq >= band_radius_sq {
                if parity_from_sorted_crossings(px, &scratch.x_crossings) {
                    1.0
                } else {
                    0.0
                }
            } else if supersample <= 1 {
                let inside = parity_from_sorted_crossings(px, &scratch.x_crossings);
                let dist = center_dist_sq.max(0.0).sqrt();
                let sd = if inside { -dist } else { dist };
                sd_to_coverage(sd, feather)
            } else {
                let x_left = x as f32;
                let mut accumulated = 0.0f32;
                for sy in 0..supersample {
                    let sample_py = py + start + sy as f32 * step;
                    scratch.sub_crossings.clear();
                    for ae in &scratch.active {
                        let e = &edges[ae.edge_idx];
                        if e.max_x >= x_left && (e.ay > sample_py) != (e.by > sample_py) {
                            scratch
                                .sub_crossings
                                .push(e.ax + (sample_py - e.ay) * e.inv_dy);
                        }
                    }
                    for sx in 0..supersample {
                        let sample_px = px + start + sx as f32 * step;
                        let mut min_dist_sq = f32::INFINITY;
                        for &edge_idx in &scratch.dist_edges {
                            let d2 = dist_sq_to_poly_edge(sample_px, sample_py, &edges[edge_idx]);
                            if d2 < min_dist_sq {
                                min_dist_sq = d2;
                            }
                        }
                        let mut inside = false;
                        for &cx in &scratch.sub_crossings {
                            if sample_px < cx {
                                inside = !inside;
                            }
                        }
                        let dist = min_dist_sq.max(0.0).sqrt();
                        let sd = if inside { -dist } else { dist };
                        accumulated += sd_to_coverage(sd, feather);
                    }
                }
                accumulated * inv_sample_count
            };

            blend_polygon_pixel(
                &mut row_pixels[ux],
                coverage,
                selected,
                color_argb,
                src_r,
                src_g,
                src_b,
                src_a,
                erase,
            );
        }
        cursor = bx1 + 1;
    }
}

#[no_mangle]
pub extern "C" fn cpu_brush_fill_polygon(
    pixels_ptr: *mut u32,
    pixels_len: usize,
    width: u32,
    height: u32,
    vertices_ptr: *const f32,
    vertices_len: usize,
    radius: f32,
    color_argb: u32,
    antialias_level: u32,
    softness: f32,
    erase: u8,
    selection_ptr: *const u8,
    selection_len: usize,
) -> u8 {
    if pixels_ptr.is_null() || width == 0 || height == 0 {
        return 0;
    }
    if vertices_ptr.is_null() || vertices_len < 6 {
        return 0;
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pixels_len < pixel_count {
        return 0;
    }

    let vertices_floats = unsafe { std::slice::from_raw_parts(vertices_ptr, vertices_len) };
    let mut vertices: Vec<(f32, f32)> = Vec::with_capacity(vertices_len / 2);
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for chunk in vertices_floats.chunks_exact(2) {
        let x = chunk[0];
        let y = chunk[1];
        if !x.is_finite() || !y.is_finite() {
            return 0;
        }
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
        vertices.push((x, y));
    }
    if vertices.len() < 3 {
        return 0;
    }
    if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
        return 0;
    }

    let src_a = unpack_a(color_argb);
    if src_a <= 0.0 {
        return 1;
    }
    let src_r = unpack_r(color_argb);
    let src_g = unpack_g(color_argb);
    let src_b = unpack_b(color_argb);

    let aa_level = antialias_level.min(9);
    let base_feather = antialias_feather(aa_level);
    let soft = clamp01(softness);
    let softness_feather = radius * soft;
    let feather = if aa_level > 0 {
        base_feather.max(softness_feather)
    } else {
        softness_feather
    };
    let padding = feather + 1.5;
    let min_px = (min_x - padding).floor().max(0.0) as i32;
    let max_px = (max_x + padding).ceil().min((width as f32) - 1.0) as i32;
    let min_py = (min_y - padding).floor().max(0.0) as i32;
    let max_py = (max_y + padding).ceil().min((height as f32) - 1.0) as i32;
    if min_px > max_px || min_py > max_py {
        return 1;
    }

    // Any subpixel sample lies within sqrt(0.5^2 + 0.5^2) <= 0.7072 of pixel center.
    let band_radius = feather + 0.76;
    let band_radius_sq = band_radius * band_radius;

    let mut supersample = 1;
    let mut step = 1.0;
    let mut start = 0.0;
    let mut inv_sample_count = 1.0;
    if aa_level > 0 {
        let requires_supersampling = needs_supersampling(radius, aa_level);
        let adaptive_samples = if requires_supersampling {
            supersample_factor(radius).clamp(1, 6)
        } else {
            1
        };
        let desired_samples = (aa_level + 1) as i32 * 2;
        supersample = adaptive_samples.max(desired_samples).clamp(2, 6);
        // For wide soft feathering (linear ramp >= 8 px wide), subpixel variation is already
        // smooth across a pixel, so 2x2 supersampling is visually identical while 9x faster.
        if feather >= 4.0 && supersample > 2 {
            supersample = 2;
        }
        step = 1.0 / supersample as f32;
        start = -0.5 + step * 0.5;
        inv_sample_count = 1.0 / (supersample * supersample) as f32;
    }

    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels_ptr, pixels_len) };
    let selection = if selection_ptr.is_null() || selection_len < pixel_count {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(selection_ptr, selection_len) })
    };

    let width_usize = width as usize;
    let y0_usize = min_py as usize;
    let y1_excl = (max_py + 1) as usize;
    let bbox_w = (max_px - min_px + 1) as usize;
    let bbox_h = y1_excl - y0_usize;

    // Fast path 1: Axis-aligned rectangle uses closed-form O(1) SDF and interior span fills.
    if let Some((rx0, ry0, rx1, ry1)) =
        detect_axis_aligned_rect(&vertices, min_x, max_x, min_y, max_y)
    {
        #[cfg(not(target_family = "wasm"))]
        if bbox_h >= 32 && bbox_w.saturating_mul(bbox_h) >= PARALLEL_BBOX_PIXEL_THRESHOLD {
            const STRIPE: usize = 16;
            pixels[y0_usize * width_usize..y1_excl * width_usize]
                .par_chunks_mut(STRIPE * width_usize)
                .enumerate()
                .for_each(|(si, stripe)| {
                    let base_y = y0_usize + si * STRIPE;
                    for (dy, row) in stripe.chunks_exact_mut(width_usize).enumerate() {
                        let y = base_y + dy;
                        let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
                        fill_axis_aligned_rect_row(
                            y as i32,
                            row,
                            row_sel,
                            min_px,
                            max_px,
                            rx0,
                            ry0,
                            rx1,
                            ry1,
                            feather,
                            band_radius,
                            supersample,
                            step,
                            start,
                            inv_sample_count,
                            color_argb,
                            src_r,
                            src_g,
                            src_b,
                            src_a,
                            erase,
                        );
                    }
                });
            return 1;
        }

        for y in y0_usize..y1_excl {
            let row = &mut pixels[y * width_usize..(y + 1) * width_usize];
            let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
            fill_axis_aligned_rect_row(
                y as i32,
                row,
                row_sel,
                min_px,
                max_px,
                rx0,
                ry0,
                rx1,
                ry1,
                feather,
                band_radius,
                supersample,
                step,
                start,
                inv_sample_count,
                color_argb,
                src_r,
                src_g,
                src_b,
                src_a,
                erase,
            );
        }
        return 1;
    }

    // General polygon path: precompute edges once, then scanline band-split + local-edge SDF.
    let v_count = vertices.len();
    let mut edges = Vec::with_capacity(v_count);
    for i in 0..v_count {
        let (ax, ay) = vertices[i];
        let (bx, by) = vertices[(i + 1) % v_count];
        let abx = bx - ax;
        let aby = by - ay;
        let denom = abx * abx + aby * aby;
        edges.push(PolyEdge {
            ax,
            ay,
            abx,
            aby,
            inv_denom: if denom > 0.0 { 1.0 / denom } else { 0.0 },
            min_x: ax.min(bx),
            max_x: ax.max(bx),
            min_y: ay.min(by),
            max_y: ay.max(by),
            by,
            inv_dy: if aby != 0.0 { abx / aby } else { 0.0 },
        });
    }

    #[cfg(not(target_family = "wasm"))]
    if bbox_h >= 16 && bbox_w.saturating_mul(bbox_h) >= PARALLEL_BBOX_PIXEL_THRESHOLD {
        const STRIPE: usize = 16;
        pixels[y0_usize * width_usize..y1_excl * width_usize]
            .par_chunks_mut(STRIPE * width_usize)
            .enumerate()
            .for_each(|(si, stripe)| {
                let mut scratch = PolygonScanScratch::default();
                let base_y = y0_usize + si * STRIPE;
                for (dy, row) in stripe.chunks_exact_mut(width_usize).enumerate() {
                    let y = base_y + dy;
                    let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
                    fill_polygon_scanline(
                        y as i32,
                        row,
                        row_sel,
                        &edges,
                        min_px,
                        max_px,
                        feather,
                        band_radius,
                        band_radius_sq,
                        supersample,
                        step,
                        start,
                        inv_sample_count,
                        color_argb,
                        src_r,
                        src_g,
                        src_b,
                        src_a,
                        erase,
                        &mut scratch,
                    );
                }
            });
        return 1;
    }

    let mut scratch = PolygonScanScratch::default();
    for y in y0_usize..y1_excl {
        let row = &mut pixels[y * width_usize..(y + 1) * width_usize];
        let row_sel = selection.map(|s| &s[y * width_usize..(y + 1) * width_usize]);
        fill_polygon_scanline(
            y as i32,
            row,
            row_sel,
            &edges,
            min_px,
            max_px,
            feather,
            band_radius,
            band_radius_sq,
            supersample,
            step,
            start,
            inv_sample_count,
            color_argb,
            src_r,
            src_g,
            src_b,
            src_a,
            erase,
            &mut scratch,
        );
    }

    1
}
