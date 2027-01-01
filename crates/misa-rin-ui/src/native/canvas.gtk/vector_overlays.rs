use super::CanvasState;
use super::chrome::RULER_SIZE;
use bern_gtk::gtk::cairo;

impl CanvasState {
    /// Transparent screen-space vector overlay layer (guides, symmetry, marching ants,
    /// selection/shape/pen/transform/text previews). Hidden whenever empty so steady-state
    /// painting incurs zero full-viewport Cairo rasterization.
    pub(super) fn draw_vector_overlays(&mut self, cr: &cairo::Context, width: i32, height: i32) {
        let vw = width.max(1) as f64;
        let vh = height.max(1) as f64;
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let z = self.zoom.max(0.05);

        let _ = cr.save();
        cr.rectangle(RULER_SIZE, RULER_SIZE, paint_w, paint_h);
        cr.clip();

        // 3. Crisp screen-space Cairo vector overlays
        if let Some(ov) = self.overlay.clone() {
            // 3a. Perspective guide lines & VP handles
            if ov.perspective_visible {
                for &(x0, y0, x1, y1, is_horizon) in &ov.perspective_lines {
                    let (vx0, vy0) = self.canvas_to_view(x0, y0, vw, vh);
                    let (vx1, vy1) = self.canvas_to_view(x1, y1, vw, vh);
                    if is_horizon {
                        cr.set_source_rgba(1.0, 0.68, 0.22, 0.85);
                        cr.set_line_width(1.5);
                    } else {
                        cr.set_source_rgba(0.26, 0.78, 1.0, 0.45);
                        cr.set_line_width(1.0);
                    }
                    cr.move_to(vx0, vy0);
                    cr.line_to(vx1, vy1);
                    let _ = cr.stroke();
                }
                for &(hx, hy) in &ov.perspective_handles {
                    let (vx, vy) = self.canvas_to_view(hx, hy, vw, vh);
                    cr.arc(vx, vy, 7.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.14, 0.66, 1.0, 0.92);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();
                }
            }

            // 3a2. Symmetry axis guide lines & center reticle
            if ov.symmetry_visible && !ov.symmetry_lines.is_empty() {
                let _ = cr.save();
                cr.set_dash(&[6.0, 4.0], 0.0);
                for &(x0, y0, x1, y1) in &ov.symmetry_lines {
                    let (vx0, vy0) = self.canvas_to_view(x0, y0, vw, vh);
                    let (vx1, vy1) = self.canvas_to_view(x1, y1, vw, vh);
                    cr.set_source_rgba(0.04, 0.06, 0.09, 0.25);
                    cr.set_line_width(2.4);
                    cr.move_to(vx0, vy0);
                    cr.line_to(vx1, vy1);
                    let _ = cr.stroke();

                    cr.set_source_rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.78);
                    cr.set_line_width(1.4);
                    cr.move_to(vx0, vy0);
                    cr.line_to(vx1, vy1);
                    let _ = cr.stroke();
                }
                if let Some((ax, ay)) = ov.symmetry_axis {
                    cr.set_dash(&[], 0.0);
                    let (vx, vy) = self.canvas_to_view(ax, ay, vw, vh);
                    cr.arc(vx, vy, 5.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.04, 0.06, 0.09, 0.35);
                    cr.set_line_width(2.6);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.92);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();

                    cr.set_line_width(1.25);
                    cr.move_to(vx - 3.0, vy);
                    cr.line_to(vx + 3.0, vy);
                    cr.move_to(vx, vy - 3.0);
                    cr.line_to(vx, vy + 3.0);
                    let _ = cr.stroke();
                }
                let _ = cr.restore();
            }

            // 3b. Animated marching ants selection polygons
            if !ov.selection_polygons.is_empty() {
                for poly in &ov.selection_polygons {
                    if poly.len() < 2 {
                        continue;
                    }
                    let (fx, fy) = self.canvas_to_view(poly[0].0, poly[0].1, vw, vh);
                    cr.move_to(fx, fy);
                    for &(px, py) in &poly[1..] {
                        let (vx, vy) = self.canvas_to_view(px, py, vw, vh);
                        cr.line_to(vx, vy);
                    }
                    cr.close_path();
                }
                if ov.selection_fill_alpha > 0.0 {
                    cr.set_fill_rule(cairo::FillRule::EvenOdd);
                    cr.set_source_rgba(
                        138.0 / 255.0,
                        43.0 / 255.0,
                        226.0 / 255.0,
                        ov.selection_fill_alpha,
                    );
                    let _ = cr.fill_preserve();
                    cr.set_fill_rule(cairo::FillRule::Winding);
                }
                cr.set_line_width(1.25);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                let _ = cr.stroke_preserve();
                cr.set_dash(&[6.0, 6.0], self.marching_phase);
                cr.set_source_rgba(0.05, 0.05, 0.08, 0.95);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            // 3c. Live selection preview (rectangle / ellipse / polygon / freehand lasso)
            if let Some(ref sp) = ov.selection_preview {
                let mut canvas_pts = sp.points.clone();
                if canvas_pts.len() < 2 && sp.shape != "lasso" {
                    let [min_x, min_y, max_x, max_y] = sp.bounds;
                    if (max_x - min_x).abs() > 0.01 || (max_y - min_y).abs() > 0.01 {
                        if sp.shape == "ellipse" {
                            let cx = (min_x + max_x) * 0.5;
                            let cy = (min_y + max_y) * 0.5;
                            let rx = (max_x - min_x).abs() * 0.5;
                            let ry = (max_y - min_y).abs() * 0.5;
                            for i in 0..48 {
                                let a = (i as f64 / 48.0) * std::f64::consts::TAU;
                                canvas_pts.push((cx + rx * a.cos(), cy + ry * a.sin()));
                            }
                        } else {
                            canvas_pts = vec![
                                (min_x, min_y),
                                (max_x, min_y),
                                (max_x, max_y),
                                (min_x, max_y),
                            ];
                        }
                    }
                }
                if canvas_pts.len() >= 2 {
                    let view_pts: Vec<(f64, f64)> = canvas_pts
                        .iter()
                        .map(|&(px, py)| self.canvas_to_view(px, py, vw, vh))
                        .collect();
                    if sp.fill && view_pts.len() >= 3 {
                        cr.move_to(view_pts[0].0, view_pts[0].1);
                        for &(vx, vy) in &view_pts[1..] {
                            cr.line_to(vx, vy);
                        }
                        cr.close_path();
                        if sp.subtract {
                            cr.set_source_rgba(
                                235.0 / 255.0,
                                68.0 / 255.0,
                                90.0 / 255.0,
                                72.0 / 255.0,
                            );
                        } else {
                            cr.set_source_rgba(
                                138.0 / 255.0,
                                43.0 / 255.0,
                                226.0 / 255.0,
                                85.0 / 255.0,
                            );
                        }
                        let _ = cr.fill();
                    }
                    cr.move_to(view_pts[0].0, view_pts[0].1);
                    for &(vx, vy) in &view_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    if sp.closed {
                        cr.close_path();
                    }
                    let is_lasso = sp.shape == "lasso" || !sp.fill;
                    if sp.subtract {
                        cr.set_line_width(1.35);
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                        let _ = cr.stroke_preserve();
                        cr.set_dash(&[6.0, 6.0], self.marching_phase);
                        cr.set_source_rgba(235.0 / 255.0, 68.0 / 255.0, 90.0 / 255.0, 0.98);
                        let _ = cr.stroke();
                    } else if is_lasso {
                        cr.set_line_width(1.25);
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                        let _ = cr.stroke_preserve();
                        cr.set_dash(&[6.0, 6.0], self.marching_phase);
                        cr.set_source_rgba(0.05, 0.05, 0.08, 0.95);
                        let _ = cr.stroke();
                    } else {
                        cr.set_line_width(1.4);
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.92);
                        let _ = cr.stroke_preserve();
                        cr.set_dash(&[5.0, 5.0], self.marching_phase);
                        cr.set_source_rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 0.98);
                        let _ = cr.stroke();
                    }
                    cr.set_dash(&[], 0.0);

                    if sp.shape == "polygon" && !sp.closed {
                        let vertex_count = if sp.hover.is_some() {
                            view_pts.len().saturating_sub(1)
                        } else {
                            view_pts.len()
                        };
                        for (idx, &(vx, vy)) in view_pts.iter().take(vertex_count).enumerate() {
                            let r = if idx == 0 { 4.5 } else { 3.2 };
                            cr.arc(vx, vy, r, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(138.0 / 255.0, 43.0 / 255.0, 226.0 / 255.0, 1.0);
                            cr.set_line_width(1.3);
                            let _ = cr.stroke();
                        }
                    }
                }
            }

            // 3d. Live shape tool preview (rectangle / ellipse / triangle / line)
            if let Some(ref shp) = ov.shape_preview {
                let mut canvas_pts = shp.points.clone();
                if canvas_pts.len() < 2 {
                    canvas_pts = vec![shp.start, shp.end];
                }
                let view_pts: Vec<(f64, f64)> = canvas_pts
                    .iter()
                    .map(|&(px, py)| self.canvas_to_view(px, py, vw, vh))
                    .collect();
                if view_pts.len() >= 2 {
                    let a = (((shp.color_argb >> 24) & 0xFF) as f64 / 255.0).max(0.45);
                    let r = ((shp.color_argb >> 16) & 0xFF) as f64 / 255.0;
                    let g = ((shp.color_argb >> 8) & 0xFF) as f64 / 255.0;
                    let b = (shp.color_argb & 0xFF) as f64 / 255.0;
                    let is_line = shp.variant == "line";

                    cr.move_to(view_pts[0].0, view_pts[0].1);
                    for &(vx, vy) in &view_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    if !is_line {
                        cr.close_path();
                        if shp.filled {
                            cr.set_source_rgba(r, g, b, (a * 0.72).clamp(0.18, 0.85));
                            let _ = cr.fill_preserve();
                        }
                    }
                    let stroke_w = (shp.stroke_width * z).clamp(1.25, 256.0);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_width(stroke_w);
                    cr.set_source_rgba(r, g, b, a * 0.85);
                    let _ = cr.stroke_preserve();

                    // High-contrast guide hairline so preview remains visible on matching colors
                    cr.set_line_width(1.0);
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.set_source_rgba(0.24, 0.68, 1.0, 0.90);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }
            }

            // 3e. Perspective pen live alignment preview (green when snapped valid, red when invalid)
            if let Some(ref pp) = ov.perspective_pen_preview {
                let (ax, ay) = self.canvas_to_view(pp.anchor.0, pp.anchor.1, vw, vh);
                let (tx, ty) = self.canvas_to_view(pp.target.0, pp.target.1, vw, vh);
                let (sx, sy) = self.canvas_to_view(pp.snapped.0, pp.snapped.1, vw, vh);
                let (lr, lg, lb) = if pp.valid {
                    (0.18, 0.84, 0.42)
                } else {
                    (0.96, 0.28, 0.28)
                };

                if (tx - sx).hypot(ty - sy) > 2.0 {
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.set_line_width(1.0);
                    cr.set_source_rgba(lr, lg, lb, 0.42);
                    cr.move_to(ax, ay);
                    cr.line_to(tx, ty);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }

                // Dark halo + crisp green/red line
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_width(3.2);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                cr.move_to(ax, ay);
                cr.line_to(sx, sy);
                let _ = cr.stroke_preserve();
                cr.set_line_width(1.8);
                cr.set_source_rgba(lr, lg, lb, 0.96);
                let _ = cr.stroke();

                // Anchor node
                cr.arc(ax, ay, 4.5, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(lr, lg, lb, 1.0);
                cr.set_line_width(1.6);
                let _ = cr.stroke();

                // Snapped endpoint node
                cr.arc(sx, sy, 4.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(lr, lg, lb, 0.95);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                cr.set_line_width(1.3);
                let _ = cr.stroke();
            }

            for &[x0, y0, x1, y1, width, alpha] in &ov.crop {
                let (a, b) = self.canvas_to_view(x0, y0, vw, vh);
                let (c, d) = self.canvas_to_view(x1, y1, vw, vh);
                let v = if alpha < 0.0 { 0.0 } else { 1.0 };
                cr.set_source_rgba(v, v, v, alpha.abs());
                if width == 0.0 {
                    cr.rectangle(a, b, c - a, d - b);
                    let _ = cr.fill();
                } else {
                    cr.set_line_width(width);
                    cr.move_to(a, b);
                    cr.line_to(c, d);
                    let _ = cr.stroke();
                }
            }

            // 3f. Free transform quad & handles
            if let Some(corners) = ov.free_transform_corners {
                let pts: Vec<(f64, f64)> = corners
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                cr.set_source_rgba(0.25, 0.62, 1.0, 0.95);
                cr.set_line_width(1.5);
                cr.move_to(pts[0].0, pts[0].1);
                cr.line_to(pts[1].0, pts[1].1);
                cr.line_to(pts[2].0, pts[2].1);
                cr.line_to(pts[3].0, pts[3].1);
                cr.close_path();
                let _ = cr.stroke();

                for &(hx, hy, is_rot) in &ov.free_transform_handles {
                    let (vx, vy) = self.canvas_to_view(hx, hy, vw, vh);
                    if is_rot {
                        cr.arc(vx, vy, 6.0, 0.0, std::f64::consts::TAU);
                    } else {
                        cr.rectangle(vx - 4.5, vy - 4.5, 9.0, 9.0);
                    }
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.16, 0.52, 0.98, 1.0);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();
                }
            }

            // 3f2. 3D Layer Gizmo (X=#FF4D5A, Y=#38D97A, Z=#4DA3FF)
            if let Some(ref gz) = ov.scene3d_gizmo {
                let (cx, cy) = self.canvas_to_view(gz.center.0, gz.center.1, vw, vh);
                let (xx, xy) = self.canvas_to_view(gz.axis_x.0, gz.axis_x.1, vw, vh);
                let (yx, yy) = self.canvas_to_view(gz.axis_y.0, gz.axis_y.1, vw, vh);
                let (zx, zy) = self.canvas_to_view(gz.axis_z.0, gz.axis_z.1, vw, vh);
                let is_scale = gz.mode == "scale";
                let is_translate = gz.mode == "translate";
                let is_rotate = !is_scale && !is_translate;

                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_join(cairo::LineJoin::Round);

                if is_rotate {
                    let rx = (xx - cx).hypot(xy - cy);
                    let ry = (yx - cx).hypot(yy - cy);
                    let rz = (zx - cx).hypot(zy - cy);
                    let ring_r = 24.0_f64.max(rx.max(ry.max(rz)));
                    cr.arc(cx, cy, ring_r, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.45);
                    cr.set_line_width(2.8);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
                    cr.set_line_width(1.25);
                    let _ = cr.stroke();
                }

                let axes = [
                    ("x", (xx, xy), (1.0, 77.0 / 255.0, 90.0 / 255.0)),
                    ("y", (yx, yy), (56.0 / 255.0, 217.0 / 255.0, 122.0 / 255.0)),
                    ("z", (zx, zy), (77.0 / 255.0, 163.0 / 255.0, 1.0)),
                ];
                for &(key, (ex, ey), (r, g, b)) in &axes {
                    let is_active = gz.active_axis.as_deref() == Some(key);
                    let line_w = if is_active { 3.8 } else { 2.2 };
                    let alpha = if is_active { 1.0 } else { 0.90 };

                    cr.move_to(cx, cy);
                    cr.line_to(ex, ey);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.72);
                    cr.set_line_width(line_w + 2.0);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(r, g, b, alpha);
                    cr.set_line_width(line_w);
                    let _ = cr.stroke();

                    let dx = ex - cx;
                    let dy = ey - cy;
                    let len = dx.hypot(dy);
                    let (ux, uy) = if len > 1e-3 {
                        (dx / len, dy / len)
                    } else {
                        (1.0, 0.0)
                    };
                    let (nx, ny) = (-uy, ux);

                    if is_scale {
                        let hs = if is_active { 6.0 } else { 4.5 };
                        cr.rectangle(ex - hs, ey - hs, hs * 2.0, hs * 2.0);
                        cr.set_source_rgba(r, g, b, alpha);
                        let _ = cr.fill_preserve();
                        if is_active {
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        } else {
                            cr.set_source_rgba(0.05, 0.05, 0.08, 0.95);
                        }
                        cr.set_line_width(1.4);
                        let _ = cr.stroke();
                    } else if is_translate {
                        let ah_len = if is_active { 13.0 } else { 10.5 };
                        let ah_hw = if is_active { 5.8 } else { 4.6 };
                        let tip = (ex + ux * (ah_len * 0.45), ey + uy * (ah_len * 0.45));
                        let base_l = (
                            ex - ux * (ah_len * 0.55) + nx * ah_hw,
                            ey - uy * (ah_len * 0.55) + ny * ah_hw,
                        );
                        let base_r = (
                            ex - ux * (ah_len * 0.55) - nx * ah_hw,
                            ey - uy * (ah_len * 0.55) - ny * ah_hw,
                        );
                        cr.move_to(tip.0, tip.1);
                        cr.line_to(base_l.0, base_l.1);
                        cr.line_to(base_r.0, base_r.1);
                        cr.close_path();
                        cr.set_source_rgba(r, g, b, alpha);
                        let _ = cr.fill_preserve();
                        if is_active {
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        } else {
                            cr.set_source_rgba(0.05, 0.05, 0.08, 0.90);
                        }
                        cr.set_line_width(1.25);
                        let _ = cr.stroke();
                    } else {
                        let hr = if is_active { 6.8 } else { 5.2 };
                        cr.arc(ex, ey, hr, 0.0, std::f64::consts::TAU);
                        cr.set_source_rgba(0.06, 0.06, 0.09, 0.85);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(r, g, b, alpha);
                        cr.set_line_width(if is_active { 2.8 } else { 2.1 });
                        let _ = cr.stroke();
                        let dr = if is_active { 2.4 } else { 1.8 };
                        cr.arc(ex, ey, dr, 0.0, std::f64::consts::TAU);
                        if is_active {
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        } else {
                            cr.set_source_rgba(r, g, b, alpha);
                        }
                        let _ = cr.fill();
                    }
                }

                // White origin ring
                cr.arc(cx, cy, 5.5, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(0.05, 0.05, 0.08, 0.82);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                cr.set_line_width(2.0);
                let _ = cr.stroke();
                cr.arc(cx, cy, 1.8, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                let _ = cr.fill();
            }

            // 3f3. Bucket Plaid interactive drag preview guide (Plan B)
            if let Some(ref bp) = ov.bucket_plaid_drag_preview {
                let (ox, oy) = self.canvas_to_view(bp.origin.0, bp.origin.1, vw, vh);
                let (cx, cy) = self.canvas_to_view(bp.current.0, bp.current.1, vw, vh);

                if bp.dragged {
                    let rad = bp.angle_deg.to_radians();
                    let (ux, uy) = (rad.cos(), rad.sin());
                    let (vx, vy) = (-uy, ux);
                    let tile = bp.tile_size.max(4.0);
                    let (u_end_x, u_end_y) = self.canvas_to_view(
                        bp.origin.0 + ux * tile,
                        bp.origin.1 + uy * tile,
                        vw,
                        vh,
                    );
                    let (v_end_x, v_end_y) = self.canvas_to_view(
                        bp.origin.0 + vx * tile,
                        bp.origin.1 + vy * tile,
                        vw,
                        vh,
                    );
                    let (uv_end_x, uv_end_y) = self.canvas_to_view(
                        bp.origin.0 + (ux + vx) * tile,
                        bp.origin.1 + (uy + vy) * tile,
                        vw,
                        vh,
                    );

                    // Subtle dashed opposite edges to frame one exact repeat cell.
                    cr.set_line_cap(cairo::LineCap::Butt);
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.move_to(u_end_x, u_end_y);
                    cr.line_to(uv_end_x, uv_end_y);
                    cr.line_to(v_end_x, v_end_y);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.42);
                    cr.set_line_width(2.0);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.62);
                    cr.set_line_width(1.0);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);

                    // Primary warp/weft unit period bars from origin.
                    cr.set_line_cap(cairo::LineCap::Round);
                    for &(ex, ey) in &[(u_end_x, u_end_y), (v_end_x, v_end_y)] {
                        cr.move_to(ox, oy);
                        cr.line_to(ex, ey);
                        cr.set_source_rgba(0.04, 0.04, 0.06, 0.62);
                        cr.set_line_width(2.6);
                        let _ = cr.stroke_preserve();
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.88);
                        cr.set_line_width(1.3);
                        let _ = cr.stroke();
                    }

                    // Direction guide line from origin to current cursor.
                    cr.move_to(ox, oy);
                    cr.line_to(cx, cy);
                    cr.set_source_rgba(0.04, 0.04, 0.06, 0.68);
                    cr.set_line_width(3.0);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgba(0.24, 0.68, 1.0, 0.96);
                    cr.set_line_width(1.6);
                    let _ = cr.stroke();

                    // Endpoint indicator: solid accent dot when tile scaling is unlocked, hollow white ring when locked.
                    if bp.scale_unlocked {
                        cr.arc(cx, cy, 6.2, 0.0, std::f64::consts::TAU);
                        cr.set_source_rgba(0.04, 0.04, 0.06, 0.78);
                        cr.set_line_width(2.0);
                        let _ = cr.stroke();

                        cr.arc(cx, cy, 5.0, 0.0, std::f64::consts::TAU);
                        cr.set_source_rgba(0.24, 0.68, 1.0, 0.96);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
                        cr.set_line_width(1.4);
                        let _ = cr.stroke();
                    } else {
                        cr.arc(cx, cy, 5.2, 0.0, std::f64::consts::TAU);
                        cr.set_source_rgba(0.04, 0.04, 0.06, 0.78);
                        cr.set_line_width(2.6);
                        let _ = cr.stroke_preserve();
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
                        cr.set_line_width(1.5);
                        let _ = cr.stroke();
                    }
                }

                // Origin dual-contrast anchor ring (visible on both dark and light artwork).
                cr.arc(ox, oy, 6.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(0.04, 0.04, 0.06, 0.78);
                cr.set_line_width(2.8);
                let _ = cr.stroke_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
                cr.set_line_width(1.5);
                let _ = cr.stroke();
                cr.arc(ox, oy, 2.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(0.24, 0.68, 1.0, 0.96);
                let _ = cr.fill();
            }

            // 3g. Curve pen committed nodes & interactive smooth Bezier/quadratic preview
            if !ov.curve_points.is_empty() {
                let pts: Vec<(f64, f64)> = ov
                    .curve_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if pts.len() >= 2 {
                    cr.set_source_rgba(0.98, 0.48, 0.18, 0.72);
                    cr.set_line_width(1.35);
                    cr.move_to(pts[0].0, pts[0].1);
                    for &(vx, vy) in &pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    let _ = cr.stroke();
                }
                for &(vx, vy) in &pts {
                    cr.arc(vx, vy, 3.8, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.98, 0.48, 0.18, 1.0);
                    cr.set_line_width(1.4);
                    let _ = cr.stroke();
                }
            }
            if ov.curve_pen.active
                || ov.curve_pen.placing
                || !ov.curve_pen.preview_points.is_empty()
            {
                let smooth_pts: Vec<(f64, f64)> = ov
                    .curve_pen
                    .preview_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if smooth_pts.len() >= 2 {
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.move_to(smooth_pts[0].0, smooth_pts[0].1);
                    for &(vx, vy) in &smooth_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    cr.set_line_width(3.0);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                    let _ = cr.stroke_preserve();
                    cr.set_line_width(1.8);
                    cr.set_source_rgba(0.98, 0.48, 0.18, 0.96);
                    let _ = cr.stroke();
                }

                let anchor_v = ov
                    .curve_pen
                    .anchor
                    .map(|(x, y)| self.canvas_to_view(x, y, vw, vh));
                let end_v = ov
                    .curve_pen
                    .end
                    .map(|(x, y)| self.canvas_to_view(x, y, vw, vh));
                let ctrl_v = ov
                    .curve_pen
                    .control
                    .map(|(x, y)| self.canvas_to_view(x, y, vw, vh));

                if let Some((cx, cy)) = ctrl_v {
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    cr.set_line_width(1.1);
                    cr.set_source_rgba(0.28, 0.74, 1.0, 0.85);
                    if let Some((ax, ay)) = anchor_v {
                        cr.move_to(ax, ay);
                        cr.line_to(cx, cy);
                        let _ = cr.stroke();
                    }
                    if let Some((ex, ey)) = end_v {
                        cr.move_to(ex, ey);
                        cr.line_to(cx, cy);
                        let _ = cr.stroke();
                    }
                    cr.set_dash(&[], 0.0);

                    // Control handle diamond/circle
                    cr.arc(cx, cy, 4.2, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(0.24, 0.72, 1.0, 0.95);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                    cr.set_line_width(1.4);
                    let _ = cr.stroke();
                }

                for pt in [anchor_v, end_v].into_iter().flatten() {
                    cr.arc(pt.0, pt.1, 4.5, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.98, 0.48, 0.18, 1.0);
                    cr.set_line_width(1.6);
                    let _ = cr.stroke();
                }
            }

            // 3g-2. Photoshop-style vector pen path, Bezier handles, anchors & hover feedback
            if ov.vector_pen.active {
                let _ = cr.save();
                let ps_r = 30.0 / 255.0;
                let ps_g = 136.0 / 255.0;
                let ps_b = 229.0 / 255.0;

                // 1. Main path curve (contrast halo + PS blue solid stroke)
                let curve_pts: Vec<(f64, f64)> = ov
                    .vector_pen
                    .curve_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if curve_pts.len() >= 2 {
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.move_to(curve_pts[0].0, curve_pts[0].1);
                    for &(vx, vy) in &curve_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    cr.set_line_width(2.6);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
                    let _ = cr.stroke_preserve();
                    cr.set_line_width(1.5);
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                    let _ = cr.stroke();
                }

                // 2. Rubber-band live preview curve (dashed PS blue)
                let rubber_pts: Vec<(f64, f64)> = ov
                    .vector_pen
                    .rubber_points
                    .iter()
                    .map(|&(x, y)| self.canvas_to_view(x, y, vw, vh))
                    .collect();
                if rubber_pts.len() >= 2 {
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.set_dash(&[5.0, 4.0], 0.0);
                    cr.move_to(rubber_pts[0].0, rubber_pts[0].1);
                    for &(vx, vy) in &rubber_pts[1..] {
                        cr.line_to(vx, vy);
                    }
                    cr.set_line_width(1.3);
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 0.78);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }

                // 3. Bezier control handles (lines + white/blue knobs)
                let draw_vp_handle = |ax: f64, ay: f64, hx: f64, hy: f64| {
                    cr.set_line_width(1.0);
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 0.85);
                    cr.move_to(ax, ay);
                    cr.line_to(hx, hy);
                    let _ = cr.stroke();

                    cr.arc(hx, hy, 3.2, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                    cr.set_line_width(1.3);
                    let _ = cr.stroke();
                };
                for anc in &ov.vector_pen.anchors {
                    let (ax, ay) = self.canvas_to_view(anc.pos.0, anc.pos.1, vw, vh);
                    if let Some((ix, iy)) = anc.handle_in {
                        let (vx, vy) = self.canvas_to_view(ix, iy, vw, vh);
                        draw_vp_handle(ax, ay, vx, vy);
                    }
                    if let Some((ox, oy)) = anc.handle_out {
                        let (vx, vy) = self.canvas_to_view(ox, oy, vw, vh);
                        draw_vp_handle(ax, ay, vx, vy);
                    }
                }

                // 4. Anchor squares (drawn above control handles)
                cr.set_line_cap(cairo::LineCap::Butt);
                cr.set_line_join(cairo::LineJoin::Miter);
                for anc in &ov.vector_pen.anchors {
                    let (ax, ay) = self.canvas_to_view(anc.pos.0, anc.pos.1, vw, vh);
                    cr.rectangle(ax - 3.0, ay - 3.0, 6.0, 6.0);
                    if anc.selected {
                        cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        cr.set_line_width(1.2);
                        let _ = cr.stroke();
                    } else {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                        cr.set_line_width(1.4);
                        let _ = cr.stroke();
                    }
                }

                // 5. Hover interaction feedback
                if let Some((hcx, hcy)) = ov.vector_pen.hover_point {
                    let (hx, hy) = self.canvas_to_view(hcx, hcy, vw, vh);
                    match ov.vector_pen.hover_kind.as_str() {
                        "close" => {
                            cr.arc(hx, hy, 7.5, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                            cr.set_line_width(1.8);
                            let _ = cr.stroke();
                        }
                        "add" => {
                            cr.arc(hx, hy, 4.5, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 1.0);
                            cr.set_line_width(1.3);
                            let _ = cr.stroke();
                            cr.set_line_cap(cairo::LineCap::Round);
                            cr.set_line_width(1.2);
                            cr.move_to(hx - 2.2, hy);
                            cr.line_to(hx + 2.2, hy);
                            cr.move_to(hx, hy - 2.2);
                            cr.line_to(hx, hy + 2.2);
                            let _ = cr.stroke();
                        }
                        "delete" => {
                            cr.arc(hx, hy, 7.0, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(229.0 / 255.0, 57.0 / 255.0, 53.0 / 255.0, 1.0);
                            cr.set_line_width(1.8);
                            let _ = cr.stroke();
                        }
                        "convert" => {
                            cr.arc(hx, hy, 7.0, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(251.0 / 255.0, 140.0 / 255.0, 0.0, 1.0);
                            cr.set_line_width(1.8);
                            let _ = cr.stroke();
                        }
                        "select" => {
                            cr.arc(hx, hy, 6.5, 0.0, std::f64::consts::TAU);
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 0.28);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(ps_r, ps_g, ps_b, 0.85);
                            cr.set_line_width(1.2);
                            let _ = cr.stroke();
                        }
                        _ => {}
                    }
                }

                let _ = cr.restore();
            }

            // 3h. Text hover highlight border (rotated-aware 1px crisp contrasting solid frame)
            if let Some(ref th) = ov.text_hover {
                let corners = match th.corners {
                    Some([p0, p1, p2, p3]) => [
                        self.canvas_to_view(p0.0, p0.1, vw, vh),
                        self.canvas_to_view(p1.0, p1.1, vw, vh),
                        self.canvas_to_view(p2.0, p2.1, vw, vh),
                        self.canvas_to_view(p3.0, p3.1, vw, vh),
                    ],
                    None => {
                        let [hl, ht, hr, hb] = th.bounds;
                        [
                            self.canvas_to_view(hl, ht, vw, vh),
                            self.canvas_to_view(hr, ht, vw, vh),
                            self.canvas_to_view(hr, hb, vw, vh),
                            self.canvas_to_view(hl, hb, vw, vh),
                        ]
                    }
                };

                cr.move_to(corners[0].0, corners[0].1);
                cr.line_to(corners[1].0, corners[1].1);
                cr.line_to(corners[2].0, corners[2].1);
                cr.line_to(corners[3].0, corners[3].1);
                cr.close_path();
                cr.set_dash(&[], 0.0);
                cr.set_line_join(cairo::LineJoin::Miter);
                cr.set_line_width(2.2);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.72);
                let _ = cr.stroke_preserve();
                cr.set_line_width(1.0);
                cr.set_source_rgba(56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.96);
                let _ = cr.stroke();
            }

            // 3i. Active text session Photoshop-grade vector overlay:
            // creating_box, selection_quads, rotated frame, IME preedit underlines, 8+1 handles, blinking caret.
            // (True text pixels are composited directly by Core `ActiveTextPreview`.)
            if let Some(ref tp) = ov.text_preview {
                if tp.active {
                    let _ = cr.save();

                    // 1. Live rubber-band creation box when dragging to create an area text box
                    if let Some([cx0, cy0, cx1, cy1]) = tp.creating_box {
                        let c_pts = [
                            self.canvas_to_view(cx0, cy0, vw, vh),
                            self.canvas_to_view(cx1, cy0, vw, vh),
                            self.canvas_to_view(cx1, cy1, vw, vh),
                            self.canvas_to_view(cx0, cy1, vw, vh),
                        ];
                        cr.move_to(c_pts[0].0, c_pts[0].1);
                        cr.line_to(c_pts[1].0, c_pts[1].1);
                        cr.line_to(c_pts[2].0, c_pts[2].1);
                        cr.line_to(c_pts[3].0, c_pts[3].1);
                        cr.close_path();
                        cr.set_source_rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.10);
                        let _ = cr.fill_preserve();
                        cr.set_dash(&[], 0.0);
                        cr.set_line_width(2.0);
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.88);
                        let _ = cr.stroke_preserve();
                        cr.set_dash(&[5.0, 4.0], 0.0);
                        cr.set_line_width(1.25);
                        cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.98);
                        let _ = cr.stroke();
                        cr.set_dash(&[], 0.0);
                    }

                    // Resolve 4 view-space corners (prefer rotated `corners`, fallback to `bounds`)
                    let view_corners = match tp.corners {
                        Some([p0, p1, p2, p3]) => [
                            self.canvas_to_view(p0.0, p0.1, vw, vh),
                            self.canvas_to_view(p1.0, p1.1, vw, vh),
                            self.canvas_to_view(p2.0, p2.1, vw, vh),
                            self.canvas_to_view(p3.0, p3.1, vw, vh),
                        ],
                        None => {
                            let [l, t, r, b] = tp.bounds;
                            [
                                self.canvas_to_view(l, t, vw, vh),
                                self.canvas_to_view(r, t, vw, vh),
                                self.canvas_to_view(r, b, vw, vh),
                                self.canvas_to_view(l, b, vw, vh),
                            ]
                        }
                    };

                    // 2. Multi-line / multi-column selection quads (rotated-aware translucent Photoshop blue)
                    if !tp.selection_quads.is_empty() {
                        cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.28);
                        for quad in &tp.selection_quads {
                            let qp0 = self.canvas_to_view(quad[0].0, quad[0].1, vw, vh);
                            let qp1 = self.canvas_to_view(quad[1].0, quad[1].1, vw, vh);
                            let qp2 = self.canvas_to_view(quad[2].0, quad[2].1, vw, vh);
                            let qp3 = self.canvas_to_view(quad[3].0, quad[3].1, vw, vh);
                            cr.move_to(qp0.0, qp0.1);
                            cr.line_to(qp1.0, qp1.1);
                            cr.line_to(qp2.0, qp2.1);
                            cr.line_to(qp3.0, qp3.1);
                            cr.close_path();
                            let _ = cr.fill();
                        }
                    }

                    // 3. Text box boundary frame
                    cr.move_to(view_corners[0].0, view_corners[0].1);
                    cr.line_to(view_corners[1].0, view_corners[1].1);
                    cr.line_to(view_corners[2].0, view_corners[2].1);
                    cr.line_to(view_corners[3].0, view_corners[3].1);
                    cr.close_path();
                    if tp.is_box_mode {
                        cr.set_source_rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.03);
                        let _ = cr.fill_preserve();
                    }
                    cr.set_line_join(cairo::LineJoin::Miter);
                    cr.set_dash(&[], 0.0);
                    cr.set_line_width(if tp.is_box_mode { 2.0 } else { 1.6 });
                    cr.set_source_rgba(1.0, 1.0, 1.0, if tp.is_box_mode { 0.88 } else { 0.80 });
                    let _ = cr.stroke_preserve();
                    if tp.is_box_mode {
                        cr.set_dash(&[6.0, 3.0], 0.0);
                        cr.set_line_width(1.2);
                        cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.96);
                    } else {
                        cr.set_dash(&[4.0, 4.0], 0.0);
                        cr.set_line_width(1.0);
                        cr.set_source_rgba(59.0 / 255.0, 130.0 / 255.0, 246.0 / 255.0, 0.88);
                    }
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);

                    // 4. IME preedit underlines (thin white halo + 2.0px crisp accent line)
                    if !tp.preedit_underlines.is_empty() {
                        cr.set_line_cap(cairo::LineCap::Round);
                        for seg in &tp.preedit_underlines {
                            let u0 = self.canvas_to_view(seg[0].0, seg[0].1, vw, vh);
                            let u1 = self.canvas_to_view(seg[1].0, seg[1].1, vw, vh);
                            cr.move_to(u0.0, u0.1);
                            cr.line_to(u1.0, u1.1);
                            cr.set_line_width(3.2);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.86);
                            let _ = cr.stroke_preserve();
                            cr.set_line_width(2.0);
                            cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.98);
                            let _ = cr.stroke();
                        }
                    }

                    // 5. 8+1 vector transform handles (square scale handles + stalked circular rotation handle)
                    cr.set_dash(&[], 0.0);
                    cr.set_line_cap(cairo::LineCap::Butt);
                    if !tp.handles.is_empty() {
                        let top_mid = (
                            (view_corners[0].0 + view_corners[1].0) * 0.5,
                            (view_corners[0].1 + view_corners[1].1) * 0.5,
                        );
                        if let Some(rot_h) = tp.handles.iter().find(|h| h.kind == "rotate") {
                            let rp = self.canvas_to_view(rot_h.pos.0, rot_h.pos.1, vw, vh);
                            cr.move_to(top_mid.0, top_mid.1);
                            cr.line_to(rp.0, rp.1);
                            cr.set_line_width(2.4);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.84);
                            let _ = cr.stroke_preserve();
                            cr.set_line_width(1.1);
                            cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 0.94);
                            let _ = cr.stroke();
                        }

                        for handle in &tp.handles {
                            let (hx, hy) = self.canvas_to_view(handle.pos.0, handle.pos.1, vw, vh);
                            if handle.kind == "rotate" {
                                cr.arc(hx, hy, 4.5, 0.0, std::f64::consts::TAU);
                                cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                                let _ = cr.fill_preserve();
                                cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                                cr.set_line_width(1.4);
                                let _ = cr.stroke();

                                cr.arc(hx, hy, 1.4, 0.0, std::f64::consts::TAU);
                                cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                                let _ = cr.fill();
                            } else {
                                cr.rectangle(hx - 3.5, hy - 3.5, 7.0, 7.0);
                                cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                                let _ = cr.fill_preserve();
                                cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                                cr.set_line_width(1.3);
                                let _ = cr.stroke();
                            }
                        }
                    } else {
                        for &(hx, hy) in &view_corners {
                            cr.rectangle(hx - 3.5, hy - 3.5, 7.0, 7.0);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                            let _ = cr.fill_preserve();
                            cr.set_source_rgba(37.0 / 255.0, 99.0 / 255.0, 235.0 / 255.0, 1.0);
                            cr.set_line_width(1.3);
                            let _ = cr.stroke();
                        }
                    }

                    // 6. Blinking vector caret (visible when no selection, or during IME preedit)
                    if (!tp.has_selection || tp.has_preedit) && self.caret_visible {
                        if let Some([(x0, y0), (x1, y1)]) = tp.caret {
                            let p0 = self.canvas_to_view(x0, y0, vw, vh);
                            let p1 = self.canvas_to_view(x1, y1, vw, vh);
                            cr.set_line_cap(cairo::LineCap::Round);
                            cr.move_to(p0.0, p0.1);
                            cr.line_to(p1.0, p1.1);
                            cr.set_line_width(3.2);
                            cr.set_source_rgba(1.0, 1.0, 1.0, 0.90);
                            let _ = cr.stroke_preserve();
                            cr.set_line_width(1.8);
                            cr.set_source_rgba(24.0 / 255.0, 92.0 / 255.0, 232.0 / 255.0, 1.0);
                            let _ = cr.stroke();
                        }
                    }

                    let _ = cr.restore();
                }
            }
        }

        let _ = cr.restore(); // End paintable clip
    }
}
