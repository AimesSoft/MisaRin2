use super::CanvasState;
use super::cairo_mip::MAX_CANVAS_MIP_LEVEL;
use super::chrome::{LeftRulerKey, RULER_SIZE, SyncDirty, TopRulerKey, resolve_canvas_filter_tier};
use super::gl_crop::resolve_gl_framebuffer_and_dpr;
use super::overlay_model::OverlayData;
use bern_gtk::gtk::cairo;
use misa_rin_core::native_bridge;
use std::time::Instant;

impl CanvasState {
    pub(super) fn select_ruler_step(zoom: f64) -> f64 {
        const STEPS: [f64; 16] = [
            1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 400.0, 500.0, 800.0, 1000.0,
            2000.0, 4000.0, 8000.0,
        ];
        let z = zoom.max(0.05);
        for step in STEPS {
            if step * z >= 72.0 {
                return step;
            }
        }
        8000.0
    }

    pub(super) fn ruler_colors(&self) -> ([f64; 3], [f64; 3], [f64; 3], [f64; 3], [f64; 3]) {
        let rgb = |c: [u8; 3]| {
            [
                c[0] as f64 / 255.0,
                c[1] as f64 / 255.0,
                c[2] as f64 / 255.0,
            ]
        };
        (
            rgb(self.chrome.ruler_bg),
            rgb(self.chrome.ruler_border),
            rgb(self.chrome.ruler_major),
            rgb(self.chrome.ruler_minor),
            rgb(self.chrome.ruler_text),
        )
    }

    pub(super) fn ruler_indicator_view_pos(&self, vw: f64, vh: f64) -> Option<(f64, f64)> {
        if self.modal_open {
            return None;
        }
        self.hover_view_pos.or_else(|| {
            self.overlay.as_ref().and_then(|ov| {
                if ov.cursor_visible {
                    Some(self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
                } else {
                    None
                }
            })
        })
    }

    pub(super) fn draw_top_ruler(
        &mut self,
        cr: &cairo::Context,
        width: i32,
        scale_factor: i32,
        total_vh: f64,
    ) {
        let vw = width.max(1) as f64;
        if vw <= RULER_SIZE {
            return;
        }
        let scale = scale_factor.max(1);
        let z = self.zoom.max(0.05);
        let (bg, bd, mj, mn, tx) = self.ruler_colors();
        let key = TopRulerKey {
            width,
            scale,
            zoom_bits: z.to_bits(),
            pan_x_bits: self.pan_x.to_bits(),
            canvas_w: self.canvas_width,
            mirror: self.mirror_preview,
            is_dark: self.is_dark,
            chrome: self.chrome,
        };

        if self.ruler_cache.top_key != Some(key) || self.ruler_cache.top_surface.is_none() {
            let phys_w = (width.max(1)).saturating_mul(scale);
            let phys_h = (RULER_SIZE as i32).saturating_mul(scale);
            if let Ok(surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, phys_w, phys_h) {
                surf.set_device_scale(scale as f64, scale as f64);
                if let Ok(ccr) = cairo::Context::new(&surf) {
                    let paint_w = (vw - RULER_SIZE).max(1.0);
                    let step = Self::select_ruler_step(z);
                    let sub_count: usize = if step >= 4.0 {
                        if (step as i64) % 4 == 0 { 4 } else { 5 }
                    } else {
                        1
                    };
                    let sub_step = step / sub_count as f64;
                    let origin_x = RULER_SIZE + paint_w * 0.5 + self.pan_x
                        - self.canvas_width as f64 * 0.5 * z;

                    ccr.select_font_face(
                        "monospace",
                        cairo::FontSlant::Normal,
                        cairo::FontWeight::Normal,
                    );
                    ccr.set_font_size(8.5);
                    ccr.set_line_width(1.0);

                    // Top ruler strip
                    let _ = ccr.save();
                    ccr.rectangle(RULER_SIZE, 0.0, paint_w, RULER_SIZE);
                    ccr.clip();
                    ccr.set_source_rgb(bg[0], bg[1], bg[2]);
                    let _ = ccr.paint();

                    let min_cx = (RULER_SIZE - origin_x) / z;
                    let max_cx = (vw - origin_x) / z;
                    let mut cx_val = (min_cx / step).floor() * step - step;
                    let end_cx = (max_cx / step).ceil() * step + step;
                    while cx_val <= end_cx {
                        for s in 0..sub_count {
                            let tc = cx_val + s as f64 * sub_step;
                            let sx = (origin_x + tc * z).round() + 0.5;
                            if sx < RULER_SIZE - 1.0 || sx > vw + 1.0 {
                                continue;
                            }
                            let is_major = s == 0;
                            let is_mid = !is_major && sub_count == 4 && s == 2;
                            let tick_h = if is_major {
                                7.0
                            } else if is_mid {
                                5.0
                            } else {
                                3.0
                            };
                            if is_major {
                                ccr.set_source_rgb(mj[0], mj[1], mj[2]);
                            } else {
                                ccr.set_source_rgb(mn[0], mn[1], mn[2]);
                            }
                            ccr.move_to(sx, RULER_SIZE - tick_h);
                            ccr.line_to(sx, RULER_SIZE);
                            let _ = ccr.stroke();
                            if is_major {
                                let display_val = if self.mirror_preview {
                                    self.canvas_width as f64 - tc
                                } else {
                                    tc
                                };
                                ccr.set_source_rgb(tx[0], tx[1], tx[2]);
                                ccr.move_to(sx + 2.5, 9.5);
                                let _ = ccr.show_text(&format!("{}", display_val.round() as i64));
                            }
                        }
                        cx_val += step;
                    }
                    ccr.set_source_rgb(bd[0], bd[1], bd[2]);
                    ccr.move_to(RULER_SIZE, RULER_SIZE - 0.5);
                    ccr.line_to(vw, RULER_SIZE - 0.5);
                    let _ = ccr.stroke();
                    let _ = ccr.restore();

                    // Top-left 18x18 corner box with micro "px"
                    ccr.set_source_rgb(bg[0], bg[1], bg[2]);
                    ccr.rectangle(0.0, 0.0, RULER_SIZE, RULER_SIZE);
                    let _ = ccr.fill();
                    ccr.set_source_rgb(bd[0], bd[1], bd[2]);
                    ccr.move_to(RULER_SIZE - 0.5, 0.0);
                    ccr.line_to(RULER_SIZE - 0.5, RULER_SIZE - 0.5);
                    ccr.line_to(0.0, RULER_SIZE - 0.5);
                    let _ = ccr.stroke();
                    ccr.set_source_rgb(tx[0], tx[1], tx[2]);
                    ccr.set_font_size(8.0);
                    ccr.move_to(3.5, 11.5);
                    let _ = ccr.show_text("px"); // bern-ignore-l10n
                }
                self.ruler_cache.top_surface = Some(surf);
                self.ruler_cache.top_key = Some(key);
            }
        }

        if let Some(ref surf) = self.ruler_cache.top_surface {
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            let _ = cr.paint();
        }

        if let Some((hx, _)) = self.ruler_indicator_view_pos(vw, total_vh.max(RULER_SIZE + 1.0)) {
            if hx >= RULER_SIZE && hx <= vw {
                if self.is_dark {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.94);
                } else {
                    cr.set_source_rgba(17.0 / 255.0, 17.0 / 255.0, 21.0 / 255.0, 0.92);
                }
                cr.set_line_width(1.0);
                let ix = hx.round() + 0.5;
                cr.move_to(ix, 0.0);
                cr.line_to(ix, RULER_SIZE);
                let _ = cr.stroke();
            }
        }
    }

    pub(super) fn draw_left_ruler(
        &mut self,
        cr: &cairo::Context,
        height: i32,
        scale_factor: i32,
        total_vw: f64,
    ) {
        let paint_h = height.max(0) as f64;
        if paint_h < 1.0 {
            return;
        }
        let scale = scale_factor.max(1);
        let z = self.zoom.max(0.05);
        let (bg, bd, mj, mn, tx) = self.ruler_colors();
        let key = LeftRulerKey {
            height,
            scale,
            zoom_bits: z.to_bits(),
            pan_y_bits: self.pan_y.to_bits(),
            canvas_h: self.canvas_height,
            is_dark: self.is_dark,
            chrome: self.chrome,
        };

        if self.ruler_cache.left_key != Some(key) || self.ruler_cache.left_surface.is_none() {
            let phys_w = (RULER_SIZE as i32).saturating_mul(scale);
            let phys_h = (height.max(1)).saturating_mul(scale);
            if let Ok(surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, phys_w, phys_h) {
                surf.set_device_scale(scale as f64, scale as f64);
                if let Ok(ccr) = cairo::Context::new(&surf) {
                    let step = Self::select_ruler_step(z);
                    let sub_count: usize = if step >= 4.0 {
                        if (step as i64) % 4 == 0 { 4 } else { 5 }
                    } else {
                        1
                    };
                    let sub_step = step / sub_count as f64;
                    let origin_y_local =
                        paint_h * 0.5 + self.pan_y - self.canvas_height as f64 * 0.5 * z;

                    ccr.select_font_face(
                        "monospace",
                        cairo::FontSlant::Normal,
                        cairo::FontWeight::Normal,
                    );
                    ccr.set_font_size(8.5);
                    ccr.set_line_width(1.0);
                    ccr.set_source_rgb(bg[0], bg[1], bg[2]);
                    let _ = ccr.paint();

                    let min_cy = -origin_y_local / z;
                    let max_cy = (paint_h - origin_y_local) / z;
                    let mut cy_val = (min_cy / step).floor() * step - step;
                    let end_cy = (max_cy / step).ceil() * step + step;
                    while cy_val <= end_cy {
                        for s in 0..sub_count {
                            let tc = cy_val + s as f64 * sub_step;
                            let sy = (origin_y_local + tc * z).round() + 0.5;
                            if sy < -1.0 || sy > paint_h + 1.0 {
                                continue;
                            }
                            let is_major = s == 0;
                            let is_mid = !is_major && sub_count == 4 && s == 2;
                            let tick_w = if is_major {
                                7.0
                            } else if is_mid {
                                5.0
                            } else {
                                3.0
                            };
                            if is_major {
                                ccr.set_source_rgb(mj[0], mj[1], mj[2]);
                            } else {
                                ccr.set_source_rgb(mn[0], mn[1], mn[2]);
                            }
                            ccr.move_to(RULER_SIZE - tick_w, sy);
                            ccr.line_to(RULER_SIZE, sy);
                            let _ = ccr.stroke();
                            if is_major {
                                let _ = ccr.save();
                                ccr.translate(9.5, sy - 2.5);
                                ccr.rotate(-std::f64::consts::FRAC_PI_2);
                                ccr.set_source_rgb(tx[0], tx[1], tx[2]);
                                ccr.move_to(0.0, 0.0);
                                let _ = ccr.show_text(&format!("{}", tc.round() as i64));
                                let _ = ccr.restore();
                            }
                        }
                        cy_val += step;
                    }
                    ccr.set_source_rgb(bd[0], bd[1], bd[2]);
                    ccr.move_to(RULER_SIZE - 0.5, 0.0);
                    ccr.line_to(RULER_SIZE - 0.5, paint_h);
                    let _ = ccr.stroke();
                }
                self.ruler_cache.left_surface = Some(surf);
                self.ruler_cache.left_key = Some(key);
            }
        }

        if let Some(ref surf) = self.ruler_cache.left_surface {
            let _ = cr.set_source_surface(surf, 0.0, 0.0);
            let _ = cr.paint();
        }

        let total_vh = paint_h + RULER_SIZE;
        if let Some((_, hy)) =
            self.ruler_indicator_view_pos(total_vw.max(RULER_SIZE + 1.0), total_vh)
        {
            if hy >= RULER_SIZE && hy <= total_vh {
                if self.is_dark {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.94);
                } else {
                    cr.set_source_rgba(17.0 / 255.0, 17.0 / 255.0, 21.0 / 255.0, 0.92);
                }
                cr.set_line_width(1.0);
                let iy = (hy - RULER_SIZE).round() + 0.5;
                cr.move_to(0.0, iy);
                cr.line_to(RULER_SIZE, iy);
                let _ = cr.stroke();
            }
        }
    }

    pub(super) fn has_vector_overlay(&self) -> bool {
        let Some(ref ov) = self.overlay else {
            return false;
        };
        (ov.perspective_visible
            && (!ov.perspective_lines.is_empty() || !ov.perspective_handles.is_empty()))
            || (ov.symmetry_visible
                && (ov.symmetry_axis.is_some() || !ov.symmetry_lines.is_empty()))
            || !ov.selection_polygons.is_empty()
            || ov.selection_preview.is_some()
            || ov.shape_preview.is_some()
            || ov.perspective_pen_preview.is_some()
            || !ov.crop.is_empty()
            || ov.free_transform_corners.is_some()
            || !ov.free_transform_handles.is_empty()
            || !ov.curve_points.is_empty()
            || ov.curve_pen.active
            || ov.vector_pen.active
            || ov.text_hover.is_some()
            || ov.text_preview.is_some()
            || ov.scene3d_gizmo.is_some()
            || ov.bucket_plaid_drag_preview.is_some()
    }

    pub(super) fn cursor_view_pos(&self, ov: &OverlayData, vw: f64, vh: f64) -> Option<(f64, f64)> {
        if self.modal_open {
            return None;
        }
        self.hover_view_pos
            .filter(|_| !ov.cursor_resizing)
            .or_else(|| {
                ov.cursor_visible
                    .then(|| self.canvas_to_view(ov.cursor_x, ov.cursor_y, vw, vh))
            })
    }

    pub(super) fn cursor_shader_params(&self, vw: f64, vh: f64) -> ((f32, f32), f32, f32) {
        if self.view_panning || self.view_rotating || self.space_pressed {
            return ((0.0, 0.0), 0.0, 0.0);
        }
        let Some(ref ov) = self.overlay else {
            return ((0.0, 0.0), 0.0, 0.0);
        };
        let Some((vx, vy)) = self.cursor_view_pos(ov, vw, vh) else {
            return ((0.0, 0.0), 0.0, 0.0);
        };
        if ov.cursor_kind == "brush" {
            let z = self.zoom.max(0.05);
            let live_diam = native_bridge::live_brush_cursor_diameter() as f64;
            let eff_diam = if live_diam.is_finite() && live_diam > 0.0 {
                live_diam
            } else {
                ov.cursor_diameter
            };
            let screen_diam = if eff_diam.is_finite() && eff_diam > 0.0 {
                eff_diam * z
            } else {
                1.0
            };
            let r = (screen_diam * 0.5).max(0.5);
            ((vx as f32, vy as f32), r as f32, 1.0)
        } else if matches!(
            ov.cursor_kind.as_str(),
            "crosshair" | "eyedropper" | "bucket" | "wand"
        ) {
            ((vx as f32, vy as f32), 0.0, 2.0)
        } else {
            ((0.0, 0.0), 0.0, 0.0)
        }
    }

    /// Synchronize metadata (`overlay_json`, zero-copy `viewport`, palette, marching ants)
    /// and check whether canvas pixels changed, returning per-layer dirty flags.
    /// In GL mode, pixel pulling & `glTexSubImage2D` happen once directly inside
    /// `GLArea::connect_render` with zero intermediate Cairo copy.
    pub(super) fn sync_metadata_from_bridge(&mut self, force: bool) -> SyncDirty {
        let mut dirty = SyncDirty::default();
        let rev = native_bridge::current_revision();
        let pix_rev = native_bridge::poll_pixel_revision();
        let ov_rev = native_bridge::current_overlay_revision();
        let vp_rev = native_bridge::current_viewport_revision();
        let palette_changed = false;

        let has_ants = self
            .overlay
            .as_ref()
            .is_some_and(|o| !o.selection_polygons.is_empty() || o.selection_preview.is_some());
        let now = Instant::now();
        if has_ants {
            let dt = now
                .saturating_duration_since(self.marching_last_tick)
                .as_secs_f64()
                .min(0.1);
            self.marching_last_tick = now;
            self.marching_phase = (self.marching_phase + dt * 14.0) % 12.0;
            let quant = (self.marching_phase * 2.0).floor() as i32;
            if quant != self.last_marching_quant {
                self.last_marching_quant = quant;
                dirty.overlay = true;
            }
        } else {
            self.marching_last_tick = now;
            self.last_marching_quant = -1;
        }

        let has_canvas_backing = if self.gl_active {
            self.gl_renderer.as_ref().is_some_and(|r| r.has_pixels)
        } else {
            self.surface.is_some()
        };
        let pixels_need_pull = !has_canvas_backing || pix_rev != self.last_pixel_rev;
        if pixels_need_pull {
            dirty.canvas = true;
        }

        if !force
            && !palette_changed
            && !pixels_need_pull
            && rev == self.last_bridge_rev
            && ov_rev == self.last_overlay_rev
            && vp_rev == self.last_viewport_rev
        {
            self.pending_dirty.merge(dirty);
            return dirty;
        }

        if !self.gl_active && pixels_need_pull {
            if self.sync_canvas_pixels_if_dirty() {
                dirty.canvas = true;
            }
        }

        let prev_has_overlay = self.has_vector_overlay();
        let overlay_updated = self.sync_overlay_if_dirty(force);
        let viewport_updated = self.sync_viewport_if_dirty(force);
        let cur_has_overlay = self.has_vector_overlay();
        self.last_bridge_rev = rev;

        if overlay_updated {
            dirty.canvas = true;
            if prev_has_overlay || cur_has_overlay {
                dirty.overlay = true;
            }
            dirty.rulers = true;
        }
        if viewport_updated {
            dirty.canvas = true;
            dirty.rulers = true;
            if cur_has_overlay {
                dirty.overlay = true;
            }
        }
        if force {
            dirty = SyncDirty::ALL;
        }

        self.pending_dirty.merge(dirty);
        dirty
    }

    /// Synchronize authoritative zero-copy viewport transform (`zoom`, `pan_x`, `pan_y`,
    /// `rotation_deg`, and display flags) gated by `viewport_revision`.
    pub(super) fn sync_viewport_if_dirty(&mut self, force: bool) -> bool {
        let vp_rev = native_bridge::current_viewport_revision();
        if !force && vp_rev == self.last_viewport_rev {
            return false;
        }
        let Some(vp) = native_bridge::read_viewport() else {
            return false;
        };
        self.zoom = vp.zoom.max(0.05);
        self.pan_x = vp.pan_x;
        self.pan_y = vp.pan_y;
        self.rotation_deg = vp.rotation_deg;
        if vp.canvas_w > 0 && vp.canvas_h > 0 {
            self.canvas_width = vp.canvas_w;
            self.canvas_height = vp.canvas_h;
        }
        self.show_pixel_grid = (vp.flags & native_bridge::VIEWPORT_FLAG_SHOW_PIXEL_GRID) != 0;
        self.mirror_preview = (vp.flags & native_bridge::VIEWPORT_FLAG_MIRROR_PREVIEW) != 0;
        self.monochrome_preview =
            (vp.flags & native_bridge::VIEWPORT_FLAG_BLACK_WHITE_PREVIEW) != 0;
        self.last_viewport_rev = vp.viewport_rev;
        true
    }

    pub(super) fn ensure_checker_surface(&mut self) -> Option<&cairo::ImageSurface> {
        if self.checker_surface.is_none() {
            if let Ok(surf) = cairo::ImageSurface::create(cairo::Format::Rgb24, 24, 24) {
                if let Ok(cr) = cairo::Context::new(&surf) {
                    cr.set_source_rgb(0.95, 0.95, 0.96);
                    let _ = cr.paint();
                    cr.set_source_rgb(0.82, 0.82, 0.85);
                    cr.rectangle(12.0, 0.0, 12.0, 12.0);
                    cr.rectangle(0.0, 12.0, 12.0, 12.0);
                    let _ = cr.fill();
                }
                self.checker_surface = Some(surf);
            }
        }
        self.checker_surface.as_ref()
    }

    /// Synchronize overlay JSON only when `overlay_revision` advances (or forced).
    pub(super) fn sync_overlay_if_dirty(&mut self, force: bool) -> bool {
        let ov_rev = native_bridge::current_overlay_revision();
        if !force && self.overlay.is_some() && ov_rev == self.last_overlay_rev {
            return false;
        }
        let json = native_bridge::overlay_json_string();
        if json.is_empty() {
            return false;
        }
        if let Some(ov) = OverlayData::parse_json(&json) {
            self.zoom = ov.zoom.max(0.05);
            self.pan_x = ov.pan_x;
            self.pan_y = ov.pan_y;
            self.rotation_deg = ov.rotation_deg;
            self.mirror_preview = ov.mirror_preview;
            self.monochrome_preview = ov.black_white_preview;
            if ov.canvas_width > 0 && ov.canvas_height > 0 {
                self.canvas_width = ov.canvas_width;
                self.canvas_height = ov.canvas_height;
            }
            self.overlay = Some(ov);
            self.last_overlay_rev = ov_rev;
            true
        } else {
            false
        }
    }

    /// Pull localized dirty rectangle as Premultiplied BGRA8 and write directly into the
    /// Cairo `ARgb32` surface with zero RGBA->BGRA swizzle and zero full-canvas copy.
    pub(super) fn sync_canvas_pixels_if_dirty(&mut self) -> bool {
        let pix_rev = native_bridge::poll_pixel_revision();
        if self.surface.is_some() && pix_rev == self.last_pixel_rev {
            return false;
        }
        if self.surface.is_none() {
            let _ = native_bridge::misarin_bridge_invalidate_present();
        }

        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let mut rx: u32 = 0;
        let mut ry: u32 = 0;
        let mut rw: u32 = 0;
        let mut rh: u32 = 0;
        let mut out_pix_rev: u64 = pix_rev;

        let mut status = unsafe {
            if self.dirty_buf.is_empty() {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    std::ptr::null_mut(),
                    0,
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            } else {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            }
        };
        if status < 0 {
            let required = (-status) as usize;
            if required > self.dirty_buf.len() {
                self.dirty_buf.resize(required, 0);
            }
            status = unsafe {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            };
        }

        if status == 0 {
            self.last_pixel_rev = out_pix_rev;
            return false;
        }
        if status < 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
            return false;
        }

        let size_changed =
            self.surface.is_none() || self.surface_w != out_w || self.surface_h != out_h;
        if size_changed && status == 1 {
            // Surface dimensions changed; request full canvas upload so new surface is completely populated.
            let _ = native_bridge::misarin_bridge_invalidate_present();
            status = unsafe {
                native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                )
            };
            if status < 0 {
                let required = (-status) as usize;
                if required > self.dirty_buf.len() {
                    self.dirty_buf.resize(required, 0);
                }
                status = unsafe {
                    native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                        self.dirty_buf.as_mut_ptr(),
                        self.dirty_buf.len(),
                        &mut out_w,
                        &mut out_h,
                        &mut rx,
                        &mut ry,
                        &mut rw,
                        &mut rh,
                        &mut out_pix_rev,
                    )
                };
            }
            if status <= 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
                return false;
            }
        }

        self.canvas_width = out_w;
        self.canvas_height = out_h;
        self.upload_cairo_dirty_bgra_premul(out_w, out_h, rx, ry, rw, rh, status == 2);
        self.last_pixel_rev = out_pix_rev;
        true
    }

    pub(super) fn upload_cairo_dirty_bgra_premul(
        &mut self,
        w: u32,
        h: u32,
        rx: u32,
        ry: u32,
        rw: u32,
        rh: u32,
        is_full: bool,
    ) {
        let needs_new = self.surface.is_none() || self.surface_w != w || self.surface_h != h;
        if needs_new {
            self.surface =
                cairo::ImageSurface::create(cairo::Format::ARgb32, w as i32, h as i32).ok();
            self.surface_w = w;
            self.surface_h = h;
            if self.surface.is_none() {
                self.cairo_mip.clear();
                return;
            }
        }
        let Some(ref mut surface) = self.surface else {
            self.cairo_mip.clear();
            return;
        };
        let stride = surface.stride() as usize;
        let Ok(mut data) = surface.data() else {
            if needs_new {
                self.cairo_mip.clear();
            }
            return;
        };

        let copy_x = (rx as usize).min(w as usize);
        let copy_y = (ry as usize).min(h as usize);
        let copy_w = (rw as usize).min((w as usize).saturating_sub(copy_x));
        let copy_h = (rh as usize).min((h as usize).saturating_sub(copy_y));
        let src_stride = (rw as usize) * 4;
        let copy_bytes = copy_w * 4;

        if copy_w > 0 && copy_h > 0 && self.dirty_buf.len() >= copy_h * src_stride {
            for row in 0..copy_h {
                let src_off = row * src_stride;
                let dst_off = (copy_y + row) * stride + copy_x * 4;
                if dst_off + copy_bytes > data.len() {
                    break;
                }
                let src_row = &self.dirty_buf[src_off..src_off + copy_bytes];
                let dst_row = &mut data[dst_off..dst_off + copy_bytes];
                // On little-endian targets, Cairo ARgb32 memory layout is premultiplied BGRA8,
                // matching `misarin_bridge_pull_dirty_bgra_premul` byte-for-byte.
                #[cfg(target_endian = "little")]
                {
                    dst_row.copy_from_slice(src_row);
                }
                #[cfg(target_endian = "big")]
                {
                    for (src, dst) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                        dst[0] = src[3];
                        dst[1] = src[2];
                        dst[2] = src[1];
                        dst[3] = src[0];
                    }
                }
            }
        }
        drop(data);
        if needs_new || is_full {
            surface.mark_dirty();
            self.cairo_mip.invalidate();
        } else if copy_w > 0 && copy_h > 0 {
            surface.mark_dirty_rectangle(
                copy_x as i32,
                copy_y as i32,
                copy_w as i32,
                copy_h as i32,
            );
            self.cairo_mip.mark_dirty(Some((
                copy_x as u32,
                copy_y as u32,
                copy_w as u32,
                copy_h as u32,
            )));
        }
    }

    /// Pull localized dirty BGRA8 Premul pixels directly from `misa-rin-core` and
    /// upload them straight into VRAM via `glTexSubImage2D` (zero Cairo copy).
    pub(super) fn sync_canvas_pixels_gl(&mut self) -> Result<bool, String> {
        let Some((has_pixels, tex_w, tex_h)) = self
            .gl_renderer
            .as_ref()
            .map(|r| (r.has_pixels, r.tex_w, r.tex_h))
        else {
            return Ok(false);
        };

        let pix_rev = native_bridge::poll_pixel_revision();
        if has_pixels && pix_rev == self.last_pixel_rev {
            return Ok(false);
        }
        if !has_pixels {
            let _ = native_bridge::misarin_bridge_invalidate_present();
        }

        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let mut rx: u32 = 0;
        let mut ry: u32 = 0;
        let mut rw: u32 = 0;
        let mut rh: u32 = 0;
        let mut out_pix_rev: u64 = pix_rev;

        let mut status = if self.dirty_buf.is_empty() {
            native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                std::ptr::null_mut(),
                0,
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            )
        } else {
            native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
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
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            );
        }

        if status == 0 {
            self.last_pixel_rev = out_pix_rev;
            return Ok(false);
        }
        if status < 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
            return Ok(false);
        }

        let size_changed = !has_pixels || tex_w != out_w || tex_h != out_h;
        if size_changed && status == 1 {
            let _ = native_bridge::misarin_bridge_invalidate_present();
            status = native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                self.dirty_buf.as_mut_ptr(),
                self.dirty_buf.len(),
                &mut out_w,
                &mut out_h,
                &mut rx,
                &mut ry,
                &mut rw,
                &mut rh,
                &mut out_pix_rev,
            );
            if status < 0 {
                let required = (-status) as usize;
                if required > self.dirty_buf.len() {
                    self.dirty_buf.resize(required, 0);
                }
                status = native_bridge::misarin_bridge_pull_dirty_bgra_premul(
                    self.dirty_buf.as_mut_ptr(),
                    self.dirty_buf.len(),
                    &mut out_w,
                    &mut out_h,
                    &mut rx,
                    &mut ry,
                    &mut rw,
                    &mut rh,
                    &mut out_pix_rev,
                );
            }
            if status <= 0 || out_w == 0 || out_h == 0 || rw == 0 || rh == 0 {
                return Ok(false);
            }
        }

        if let Some(ref mut renderer) = self.gl_renderer {
            renderer.upload_dirty_bgra_premul(
                out_w,
                out_h,
                rx,
                ry,
                rw,
                rh,
                &self.dirty_buf,
                status == 2,
            )?;
        }
        self.canvas_width = out_w;
        self.canvas_height = out_h;
        self.last_pixel_rev = out_pix_rev;
        Ok(true)
    }

    /// Render the base canvas (backdrop, shadow, checkerboard, GPU-sampled canvas texture,
    /// O(1) pixel grid, border, and GPU brush/crosshair cursor) inside `GLArea::connect_render`.
    /// Returns `Ok(true)` when `maybe_auto_fit_viewport` updated the viewport mid-render so
    /// the caller can schedule a geometry sync + redraw for the cropped `GLArea`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_gl(
        &mut self,
        full_w: i32,
        full_h: i32,
        origin_x: f32,
        origin_y: f32,
        area_w: i32,
        area_h: i32,
        scale_factor: i32,
    ) -> Result<bool, String> {
        let vw = full_w.max(1) as f64;
        let vh = full_h.max(1) as f64;
        let (fb_w, fb_h, dpr_x, dpr_y) = resolve_gl_framebuffer_and_dpr(
            area_w,
            area_h,
            self.gl_fb_w,
            self.gl_fb_h,
            scale_factor,
        );

        self.sync_canvas_pixels_gl()?;
        let auto_fit_changed = self.maybe_auto_fit_viewport(vw, vh);
        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let cw = self.canvas_width.max(1);
        let ch = self.canvas_height.max(1);
        let z = self.zoom.max(0.05);
        let center_x = (RULER_SIZE + paint_w * 0.5 + self.pan_x) as f32;
        let center_y = (RULER_SIZE + paint_h * 0.5 + self.pan_y) as f32;
        let (rot_sin, rot_cos) = self.rotation_deg.to_radians().sin_cos();

        let backdrop = self.chrome.backdrop.map(|v| v as f32 / 255.0);
        let border = self.chrome.paper_border.map(|v| v as f32 / 255.0);
        let show_grid =
            self.show_pixel_grid || self.overlay.as_ref().is_some_and(|o| o.pixel_grid_visible);
        let effective_scale = z * dpr_x.max(dpr_y);
        let filter_tier = resolve_canvas_filter_tier(
            self.canvas_filter_mode,
            effective_scale,
            cw,
            ch,
            self.rotation_deg,
        );
        let (cursor_pos, cursor_radius, cursor_kind) = self.cursor_shader_params(vw, vh);

        if let Some(ref mut renderer) = self.gl_renderer {
            renderer.render_frame(
                fb_w,
                fb_h,
                dpr_x as f32,
                dpr_y as f32,
                origin_x,
                origin_y,
                cw as f32,
                ch as f32,
                center_x,
                center_y,
                z as f32,
                rot_sin as f32,
                rot_cos as f32,
                backdrop,
                border,
                self.is_dark,
                show_grid,
                filter_tier,
                cursor_pos,
                cursor_radius,
                cursor_kind,
            );
        }
        Ok(auto_fit_changed)
    }

    /// Automatic software Cairo fallback base layer (used only when OpenGL/GLES is
    /// unavailable or canvas dimensions exceed `GL_MAX_TEXTURE_SIZE`).
    pub(super) fn draw_fallback_base(
        &mut self,
        cr: &cairo::Context,
        width: i32,
        height: i32,
        scale_factor: f64,
    ) {
        if self.surface.is_none() {
            self.sync_canvas_pixels_if_dirty();
        }
        let vw = width.max(1) as f64;
        let vh = height.max(1) as f64;
        self.maybe_auto_fit_viewport(vw, vh);

        // 1. Canvas backdrop synced from the resolved native theme chrome.
        let backdrop = self.chrome.backdrop;
        cr.set_source_rgb(
            backdrop[0] as f64 / 255.0,
            backdrop[1] as f64 / 255.0,
            backdrop[2] as f64 / 255.0,
        );
        let _ = cr.paint();

        let paint_w = (vw - RULER_SIZE).max(1.0);
        let paint_h = (vh - RULER_SIZE).max(1.0);
        let cw = self.canvas_width.max(1) as f64;
        let ch = self.canvas_height.max(1) as f64;
        let z = self.zoom.max(0.05);

        // Clip canvas inside paintable region (right/below 18px rulers)
        let _ = cr.save();
        cr.rectangle(RULER_SIZE, RULER_SIZE, paint_w, paint_h);
        cr.clip();

        // 2. Canvas transform space
        let _ = cr.save();
        cr.translate(
            RULER_SIZE + paint_w * 0.5 + self.pan_x,
            RULER_SIZE + paint_h * 0.5 + self.pan_y,
        );
        cr.rotate(self.rotation_deg.to_radians());
        cr.scale(z, z);
        cr.translate(-cw * 0.5, -ch * 0.5);

        // Clip & checkerboard (repeating cached 24x24 pattern scaled to 12px screen tiles)
        cr.rectangle(0.0, 0.0, cw, ch);
        cr.clip();
        if let Some(checker) = self.ensure_checker_surface() {
            let pattern = cairo::SurfacePattern::create(checker);
            pattern.set_extend(cairo::Extend::Repeat);
            pattern.set_filter(cairo::Filter::Nearest);
            pattern.set_matrix(cairo::Matrix::new(z, 0.0, 0.0, z, 0.0, 0.0));
            let _ = cr.set_source(&pattern);
            let _ = cr.paint();
        } else {
            cr.set_source_rgb(0.95, 0.95, 0.96);
            let _ = cr.paint();
        }

        // Composited RGBA canvas image (Smart / Smooth / Nearest viewport filtering)
        let canvas_surface = self.surface.clone();
        if let Some(surface) = canvas_surface {
            let effective_scale = z * scale_factor.max(1.0);
            let tier = resolve_canvas_filter_tier(
                self.canvas_filter_mode,
                effective_scale,
                self.canvas_width.max(1),
                self.canvas_height.max(1),
                self.rotation_deg,
            );
            let mut painted = false;
            // Quality downscaling for the Cairo fallback: sample a cached box-filtered
            // mip so the remaining scale stays in [0.5, 1.0). Using `Filter::Good` here
            // makes cairo/pixman rebuild its own pyramid whenever the source is dirty.
            if tier == 2 && effective_scale > 0.0 {
                let mut level = 0u32;
                let mut remaining = effective_scale;
                while remaining <= 0.5 && level < MAX_CANVAS_MIP_LEVEL {
                    remaining *= 2.0;
                    level += 1;
                }
                if level > 0 {
                    if let Some(mip) =
                        self.cairo_mip
                            .ensure_level(&surface, self.surface_w, self.surface_h, level)
                    {
                        let inv = 1.0 / f64::from(1u32 << level);
                        let pattern = cairo::SurfacePattern::create(&mip);
                        pattern.set_extend(cairo::Extend::Pad);
                        pattern.set_filter(cairo::Filter::Bilinear);
                        pattern.set_matrix(cairo::Matrix::new(inv, 0.0, 0.0, inv, 0.0, 0.0));
                        let _ = cr.set_source(&pattern);
                        let _ = cr.paint();
                        painted = true;
                    }
                }
            }
            if !painted {
                let filter = match tier {
                    0 => cairo::Filter::Nearest,
                    2 => cairo::Filter::Good,
                    _ => cairo::Filter::Bilinear,
                };
                let _ = cr.set_source_surface(&surface, 0.0, 0.0);
                let pattern = cr.source();
                pattern.set_filter(filter);
                let _ = cr.paint();
            }
        }

        // Viewport-culled pixel grid when zoomed >= 4x
        let show_grid =
            self.show_pixel_grid || self.overlay.as_ref().is_some_and(|o| o.pixel_grid_visible);
        if show_grid && z >= 4.0 {
            let corners = [
                self.view_to_canvas(RULER_SIZE, RULER_SIZE, vw, vh),
                self.view_to_canvas(vw, RULER_SIZE, vw, vh),
                self.view_to_canvas(RULER_SIZE, vh, vw, vh),
                self.view_to_canvas(vw, vh, vw, vh),
            ];
            let min_x = corners
                .iter()
                .map(|c| c.0)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(1.0) as u32;
            let max_x = corners
                .iter()
                .map(|c| c.0)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min(self.canvas_width as f64) as u32;
            let min_y = corners
                .iter()
                .map(|c| c.1)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(1.0) as u32;
            let max_y = corners
                .iter()
                .map(|c| c.1)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min(self.canvas_height as f64) as u32;
            if min_x < max_x || min_y < max_y {
                let y0 = (min_y.saturating_sub(1)) as f64;
                let y1 = max_y.min(self.canvas_height) as f64;
                let x0 = (min_x.saturating_sub(1)) as f64;
                let x1 = max_x.min(self.canvas_width) as f64;
                cr.set_source_rgba(0.5, 0.5, 0.55, 0.35);
                cr.set_line_width(1.0 / z);
                for gx in min_x..max_x.min(self.canvas_width) {
                    cr.move_to(gx as f64, y0);
                    cr.line_to(gx as f64, y1);
                }
                for gy in min_y..max_y.min(self.canvas_height) {
                    cr.move_to(x0, gy as f64);
                    cr.line_to(x1, gy as f64);
                }
                let _ = cr.stroke();
            }
        }

        // Canvas border
        cr.reset_clip();
        let border = self.chrome.paper_border;
        cr.set_source_rgba(
            border[0] as f64 / 255.0,
            border[1] as f64 / 255.0,
            border[2] as f64 / 255.0,
            1.0,
        );
        cr.set_line_width(1.0 / z);
        cr.rectangle(0.0, 0.0, cw, ch);
        let _ = cr.stroke();
        let _ = cr.restore();

        // Fallback Cairo cursor (in GL mode the cursor is rendered directly on GPU)
        self.draw_cairo_cursor(cr, vw, vh);
        let _ = cr.restore();
    }

    pub(super) fn draw_cairo_cursor(&self, cr: &cairo::Context, vw: f64, vh: f64) {
        let Some(ref ov) = self.overlay else {
            return;
        };
        let z = self.zoom.max(0.05);
        if let Some((vx, vy)) = self.cursor_view_pos(ov, vw, vh) {
            if !self.view_panning && !self.view_rotating && !self.space_pressed {
                if ov.cursor_kind == "brush" {
                    let live_diam = native_bridge::live_brush_cursor_diameter() as f64;
                    let eff_diam = if live_diam.is_finite() && live_diam > 0.0 {
                        live_diam
                    } else {
                        ov.cursor_diameter
                    };
                    let screen_diam = if eff_diam.is_finite() && eff_diam > 0.0 {
                        eff_diam * z
                    } else {
                        1.0
                    };
                    let r = (screen_diam * 0.5).max(0.5);
                    let outer_r = r + 1.0;
                    let inner_r = (r - 1.0).max(0.0);
                    cr.set_line_width(1.0);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                    cr.arc(vx, vy, outer_r, 0.0, std::f64::consts::TAU);
                    let _ = cr.stroke();
                    cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
                    cr.arc(vx, vy, r, 0.0, std::f64::consts::TAU);
                    let _ = cr.stroke();
                    if inner_r > 0.0 {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        cr.arc(vx, vy, inner_r, 0.0, std::f64::consts::TAU);
                        let _ = cr.stroke();
                    } else {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                        cr.rectangle(vx - 0.5, vy - 0.5, 1.0, 1.0);
                        let _ = cr.fill();
                    }
                } else if matches!(
                    ov.cursor_kind.as_str(),
                    "crosshair" | "eyedropper" | "bucket" | "wand"
                ) {
                    let gap = 3.0;
                    let arm = 10.0;
                    for (r, g, b, a, w) in [(0.0, 0.0, 0.0, 0.78, 2.5), (1.0, 1.0, 1.0, 0.96, 1.1)]
                    {
                        cr.set_source_rgba(r, g, b, a);
                        cr.set_line_width(w);
                        cr.move_to(vx - arm, vy);
                        cr.line_to(vx - gap, vy);
                        cr.move_to(vx + gap, vy);
                        cr.line_to(vx + arm, vy);
                        cr.move_to(vx, vy - arm);
                        cr.line_to(vx, vy - gap);
                        cr.move_to(vx, vy + gap);
                        cr.line_to(vx, vy + arm);
                        let _ = cr.stroke();
                    }
                    cr.arc(vx, vy, 1.25, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
                    let _ = cr.fill();
                }
            }
        }
    }
}
