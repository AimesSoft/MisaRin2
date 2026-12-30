//! Interactive canvas crop. Keep the crop in source coordinates, and use the
//! existing viewport to show the painting moving underneath a level frame.
use super::*;
use crate::document::CropSpec;
use misa_rin_creative::Affine2D;
use misa_rin_protocol::misarin::{CropGuide, CropRatio, CropViewState};

#[derive(Clone, Copy)]
enum Hit {
    Handle(i8, i8),
    Move,
    Rotate,
    Straighten,
}

#[derive(Clone, Copy)]
struct Drag {
    hit: Hit,
    initial: CropSpec,
    start: Point2,
    pan: Point2,
    anchor: Point2,
    zoom: f64,
    moved: bool,
}

pub(crate) struct CropSession {
    doc_id: String,
    original: CropSpec,
    frame: CropSpec,
    // The user's last explicit frame, before automatic rotation fitting.
    rotation_base: Option<CropSpec>,
    old_pan: Point2,
    old_zoom: f64,
    old_rotation: f64,
    old_mirror: bool,
    old_tile: bool,
    old_auto_fit: bool,
    old_user_adjusted: bool,
    old_tool: CanvasTool,
    ratio: CropRatio,
    ratio_pair: (u32, u32),
    pub(crate) guide: CropGuide,
    pub(crate) straighten: bool,
    pub(crate) delete_pixels: bool,
    drag: Option<Drag>,
    last_click: Option<(Point2, f64)>,
    line: Option<(Point2, Point2)>,
    cursor: &'static str,
}

fn rotate(p: Point2, angle: f64) -> Point2 {
    Affine2D::rotation(angle.to_radians()).transform_point(p)
}

fn size(x: f64) -> u32 {
    x.round().clamp(1., 16000.) as u32
}

fn snap(frame: &mut CropSpec) {
    if frame.angle.abs() < 1e-8 {
        frame.angle = 0.;
        let half = Point2::new(frame.width as f64 * 0.5, frame.height as f64 * 0.5);
        let p = frame.center.sub(half);
        frame.center = half.add(Point2::new(p.x.round(), p.y.round()));
    }
}

fn constrained(w: f64, h: f64, ratio: Option<f64>, by_width: bool) -> (u32, u32) {
    if let Some(r) = ratio {
        let width = (if by_width { w } else { h * r }).clamp(1f64.max(r), 16000f64.min(16000. * r));
        (size(width), size(width / r))
    } else {
        (size(w), size(h))
    }
}

impl CropSession {
    fn new(doc: &LiveDocument, tool: CanvasTool) -> Self {
        let original = CropSpec::full(doc.width, doc.height);
        let sel = doc.selection_state();
        let frame = if sel.has_selection && sel.bounds_w > 0 && sel.bounds_h > 0 {
            CropSpec {
                center: Point2::new(
                    sel.bounds_x as f64 + sel.bounds_w as f64 * 0.5,
                    sel.bounds_y as f64 + sel.bounds_h as f64 * 0.5,
                ),
                width: sel.bounds_w as u32,
                height: sel.bounds_h as u32,
                angle: 0.,
            }
        } else {
            original
        };
        Self {
            doc_id: doc.id.clone(),
            original,
            frame,
            rotation_base: None,
            old_tool: tool,
            old_pan: Point2::new(doc.view_pan_x, doc.view_pan_y),
            old_rotation: doc.view_rotation_deg,
            old_zoom: doc.view_zoom,
            old_mirror: doc.mirror_preview,
            old_tile: doc.tile_preview,
            old_auto_fit: doc.view_auto_fitted,
            old_user_adjusted: doc.view_user_adjusted,
            ratio: CropRatio::Free,
            ratio_pair: (original.width, original.height),
            guide: CropGuide::Thirds,
            straighten: false,
            delete_pixels: false,
            drag: None,
            last_click: None,
            line: None,
            cursor: "crosshair",
        }
    }

    fn restore(&self, doc: &mut LiveDocument) {
        doc.view_rotation_deg = self.old_rotation;
        doc.view_zoom = self.old_zoom;
        doc.view_pan_x = self.old_pan.x;
        doc.view_pan_y = self.old_pan.y;
        doc.mirror_preview = self.old_mirror;
        doc.tile_preview = self.old_tile;
        doc.view_auto_fitted = self.old_auto_fit;
        doc.view_user_adjusted = self.old_user_adjusted;
        doc.mark_overlay_changed();
    }

    fn locked_ratio(&self) -> Option<f64> {
        (self.ratio != CropRatio::Free).then(|| self.ratio_pair.0 as f64 / self.ratio_pair.1 as f64)
    }

    pub(crate) fn set_ratio(&mut self, ratio: CropRatio) {
        self.ratio_pair = match ratio {
            CropRatio::Free => (self.frame.width, self.frame.height),
            CropRatio::Original => (self.original.width, self.original.height),
            CropRatio::Square => (1, 1),
            CropRatio::Photo => (4, 3),
            CropRatio::Wide => (16, 9),
            CropRatio::Custom => {
                let (mut a, mut b) = (self.frame.width, self.frame.height);
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                (self.frame.width / a, self.frame.height / a)
            }
        };
        self.ratio = ratio;
        if let Some(r) = self.locked_ratio() {
            let f = &mut self.frame;
            let (w, h) = (f.width as f64, f.height as f64);
            (f.width, f.height) = constrained(w, h, Some(r), w / h <= r);
        }
    }

    pub(crate) fn custom_ratio(&mut self, width: i64, height: i64) {
        self.ratio_pair = (width.clamp(1, 16000) as u32, height.clamp(1, 16000) as u32);
        self.ratio = CropRatio::Custom;
        let r = self.locked_ratio().unwrap();
        // Refit both fields against the same original area so editing them
        // successively never compounds the temporary first ratio.
        let (w, h) = (self.original.width as f64, self.original.height as f64);
        (self.frame.width, self.frame.height) = constrained(w, h, Some(r), w / h <= r);
        if self.frame.angle != 0. {
            self.rotate_to(self.frame, self.frame.angle);
        }
    }

    pub(crate) fn dimension(&mut self, width: bool, value: i64) {
        let r = self.locked_ratio();
        let f = &mut self.frame;
        if width {
            f.width = value.clamp(1, 16000) as u32;
        } else {
            f.height = value.clamp(1, 16000) as u32;
        }
        (f.width, f.height) = constrained(f.width as _, f.height as _, r, width);
    }

    pub(crate) fn swap(&mut self) {
        std::mem::swap(&mut self.frame.width, &mut self.frame.height);
        if self.locked_ratio().is_some_and(|r| r != 1.) {
            self.ratio_pair = (self.ratio_pair.1, self.ratio_pair.0);
            self.ratio = CropRatio::Custom;
        }
    }

    pub(crate) fn reset(&mut self) {
        self.frame = self.original;
        self.ratio = CropRatio::Free;
        self.straighten = false;
    }

    pub(crate) fn nudge(&mut self, dx: i64, dy: i64) {
        // As with a drag inside the frame, the arrows move the image.
        self.frame.center = self.frame.center.sub(rotate(
            Point2::new(dx.clamp(-16000, 16000) as _, dy.clamp(-16000, 16000) as _),
            -self.frame.angle,
        ));
    }

    fn hit(&self, point: Point2, zoom: f64) -> Hit {
        if self.straighten {
            return Hit::Straighten;
        }
        let p = rotate(point.sub(self.frame.center), self.frame.angle).scale(zoom);
        let (x, y) = (
            self.frame.width as f64 * zoom * 0.5,
            self.frame.height as f64 * zoom * 0.5,
        );
        let side = |v: f64, extent: f64| {
            if (v.abs() - extent).abs() <= (extent * 0.45).clamp(2., 8.) {
                if v < 0. { -1 } else { 1 }
            } else {
                0
            }
        };
        let (sx, sy) = (side(p.x, x), side(p.y, y));
        if (sx != 0 || sy != 0) && p.x.abs() <= x + 8. && p.y.abs() <= y + 8. {
            Hit::Handle(sx, sy)
        } else if p.x.abs() <= x && p.y.abs() <= y {
            Hit::Move
        } else {
            Hit::Rotate
        }
    }

    fn offset(&self) -> Point2 {
        rotate(
            self.frame.center.sub(self.original.center),
            self.frame.angle,
        )
    }

    // Keep the rotated rectangle inside the original image. Solve the two
    // projected half-extent constraints without sampling the image.
    fn rotate_to(&mut self, initial: CropSpec, angle: f64) {
        let mut f = initial;
        f.angle = ((angle + 180.).rem_euclid(360.) - 180.).clamp(-45., 45.);
        let (s, c) = f.angle.to_radians().sin_cos();
        let (w, h) = (f.width as f64, f.height as f64);
        let (ow, oh) = (self.original.width as f64, self.original.height as f64);
        let (sx, sy) = (c.abs() * w + s.abs() * h, s.abs() * w + c.abs() * h);
        let mut scale = (ow / sx).min(oh / sy).min(1.);
        // Preserve an off-centre composition while there is still room.
        let avail_x = 2. * f.center.x.min(ow - f.center.x);
        let avail_y = 2. * f.center.y.min(oh - f.center.y);
        if avail_x >= w - 1e-6 && avail_y >= h - 1e-6 {
            scale = scale.min(avail_x / sx).min(avail_y / sy);
        }
        f.width = size((w * scale + 1e-8).floor());
        f.height = size((h * scale + 1e-8).floor());
        let hx = ((c.abs() * f.width as f64 + s.abs() * f.height as f64) * 0.5).min(ow * 0.5);
        let hy = ((s.abs() * f.width as f64 + c.abs() * f.height as f64) * 0.5).min(oh * 0.5);
        f.center = Point2::new(f.center.x.clamp(hx, ow - hx), f.center.y.clamp(hy, oh - hy));
        self.frame = f;
    }

    fn drag_to(&mut self, d: Drag, current: Point2, modifiers: u32, released: bool) -> Point2 {
        let mut f = d.initial;
        let delta = current.sub(d.start).scale(1. / d.zoom);
        let shift = modifiers & MOD_SHIFT != 0;
        let mut pan = d.pan;
        match d.hit {
            Hit::Handle(sx, sy) => {
                let (x, y) = (sx as f64, sy as f64);
                let (ow, oh) = (f.width as f64, f.height as f64);
                let sym = modifiers & MOD_ALT != 0;
                let k = if sym { 2. } else { 1. };
                let (w, h) = (ow + delta.x * x * k, oh + delta.y * y * k);
                let ratio = self.locked_ratio().or_else(|| shift.then_some(ow / oh));
                let by_width = sy == 0 || (sx != 0 && delta.x.abs() / ow >= delta.y.abs() / oh);
                (f.width, f.height) = constrained(w, h, ratio, by_width);
                if !sym {
                    let move_center = Point2::new(
                        (f.width as f64 - ow) * x * 0.5,
                        (f.height as f64 - oh) * y * 0.5,
                    );
                    f.center = f.center.add(rotate(move_center, -f.angle));
                }
                self.frame = f;
            }
            Hit::Move => {
                let offset = if shift && delta.x.abs() > delta.y.abs() {
                    Point2::new(delta.x, 0.)
                } else if shift {
                    Point2::new(0., delta.y)
                } else {
                    delta
                };
                f.center = f.center.sub(rotate(offset, -f.angle));
                self.frame = f;
            }
            Hit::Rotate => {
                let p = d.start.sub(d.anchor);
                let q = current.sub(d.anchor);
                let mut angle = f.angle + (p.x * q.y - p.y * q.x).atan2(p.dot(q)).to_degrees();
                if shift {
                    angle = (angle / 15.).round() * 15.;
                }
                self.rotate_to(self.rotation_base.unwrap_or(f), angle);
            }
            Hit::Straighten => {
                self.line = (!released).then_some((d.start, current));
                if released && d.start.distance(current) >= 3. {
                    let a = delta.y.atan2(delta.x).to_degrees();
                    self.rotate_to(
                        self.rotation_base.unwrap_or(f),
                        f.angle - ((a + 45.).rem_euclid(90.) - 45.),
                    );
                    self.straighten = false;
                }
            }
        }
        snap(&mut self.frame);
        if !matches!(d.hit, Hit::Handle(..)) {
            pan = d.anchor.sub(self.offset().scale(d.zoom));
        }
        pan
    }

    fn display(&self, doc: &mut LiveDocument, pan: Point2) {
        doc.view_rotation_deg = self.frame.angle;
        doc.view_pan_x = pan.x;
        doc.view_pan_y = pan.y;
        doc.mirror_preview = false;
        doc.tile_preview = false;
        doc.view_user_adjusted = true;
    }

    fn fit(&self, doc: &mut LiveDocument, w: f64, h: f64) {
        if w > 80. && h > 80. {
            doc.view_zoom = doc
                .view_zoom
                .min((w - 64.) / self.frame.width as f64)
                .min((h - 64.) / self.frame.height as f64)
                .max(0.05);
        }
        self.display(doc, self.offset().scale(-doc.view_zoom));
    }
}

impl CoreState {
    pub(crate) fn begin_crop(&mut self) {
        if self.crop.is_some() {
            return;
        }
        self.cancel_incompatible_canvas_previews();
        let crop = CropSession::new(self.active_doc(), self.active_tool.clone());
        self.clear_touch_modifiers();
        self.active_tool = CanvasTool::Crop;
        let (w, h) = (self.canvas_view_w, self.canvas_view_h);
        let doc = self.active_doc_mut();
        doc.selection_preview = None;
        doc.shape_preview = None;
        doc.perspective_pen_preview = None;
        doc.vector_pen.cancel_drag();
        crop.fit(doc, w, h);
        doc.mark_overlay_changed();
        self.crop = Some(crop);
    }

    pub(crate) fn cancel_crop(&mut self) -> bool {
        let Some(crop) = self.crop.take() else {
            return false;
        };
        if let Some(doc) = self.documents.iter_mut().find(|d| d.id == crop.doc_id) {
            crop.restore(doc);
        }
        if self.active_tool == CanvasTool::Crop {
            self.active_tool = crop.old_tool;
        }
        self.bridge_mutated = true;
        true
    }

    pub(crate) fn sync_crop(&mut self) {
        if let Some(crop) = &self.crop {
            let doc = self.active_doc();
            if crop.doc_id != doc.id
                || self.active_tool != CanvasTool::Crop
                || doc.width != crop.original.width
                || doc.height != crop.original.height
                || doc.free_transform.is_some()
                || doc.filter_backup.is_some()
                || doc.color_range.is_some()
            {
                self.cancel_crop();
            } else {
                let angle = crop.frame.angle;
                let doc = self.active_doc_mut();
                doc.view_rotation_deg = angle;
                doc.mirror_preview = false;
                doc.tile_preview = false;
            }
        }
    }

    pub(crate) fn edit_crop(
        &mut self,
        edit: impl FnOnce(&mut CropSession),
    ) -> Result<(), CommandError> {
        let Some(mut crop) = self.crop.take() else {
            return Ok(());
        };
        let before = crop.frame;
        let offset = crop.offset();
        edit(&mut crop);
        crop.drag = None;
        crop.line = None;
        crop.last_click = None;
        snap(&mut crop.frame);
        let (w, h) = (self.canvas_view_w, self.canvas_view_h);
        let doc = self.active_doc_mut();
        if before != crop.frame {
            crop.rotation_base = None;
            if before.width == crop.frame.width
                && before.height == crop.frame.height
                && before.angle == crop.frame.angle
            {
                // An arrow nudge moves the image, even if the handles were
                // previously dragged away from the centre of the viewport.
                let pan = Point2::new(doc.view_pan_x, doc.view_pan_y);
                crop.display(doc, pan.add(offset.sub(crop.offset()).scale(doc.view_zoom)));
            } else {
                crop.fit(doc, w, h);
            }
        }
        doc.mark_overlay_changed();
        self.crop = Some(crop);
        Ok(())
    }

    pub(crate) fn commit_crop_spec(
        &mut self,
        spec: CropSpec,
        delete_pixels: bool,
    ) -> Result<bool, String> {
        let limit = self.prefs.history_limit as usize;
        if !self
            .active_doc_mut()
            .crop_canvas(spec, delete_pixels, limit)?
        {
            return Ok(false);
        }
        self.reset_dangling_interaction_after_history();
        self.sync_after_canvas_dimension_change();
        self.schedule_thumbnail_refresh();
        self.status_notice = format!("裁剪画布 · {} × {} px", spec.width, spec.height);
        self.capture_active_timelapse_commit(
            0,
            None,
            Some(crate::timelapse::make_simple_action_event(
                misa_rin_formats::timelapse::TimelapseActionCategory::Canvas,
                "裁剪画布",
                &format!("{} × {} px", spec.width, spec.height),
                "canvas:crop",
            )),
            true,
        );
        Ok(true)
    }

    pub(crate) fn apply_crop(&mut self) -> Result<(), CommandError> {
        self.sync_crop();
        let Some(crop) = &self.crop else {
            return Ok(());
        };
        let spec = crop.frame;
        let delete_pixels = crop.delete_pixels;
        let zoom = self.active_doc().view_zoom;
        self.cancel_crop();
        if self
            .commit_crop_spec(spec, delete_pixels)
            .map_err(CommandError::invalid_params)?
        {
            let doc = self.active_doc_mut();
            doc.view_zoom = zoom;
            doc.view_pan_x = 0.;
            doc.view_pan_y = 0.;
            self.actions.record_command(
                "misarin.crop_canvas",
                serde_json::json!({"frame":spec,"delete_pixels":delete_pixels}),
                None,
                "裁剪画布",
                format!("{} × {} px", spec.width, spec.height),
                vec![format!("{:.2}°", spec.angle)],
                true,
            );
        }
        Ok(())
    }

    pub(super) fn crop_view(&self) -> CropViewState {
        let doc = self.active_doc();
        let crop = self.crop.as_ref();
        let f = crop
            .map(|c| c.frame)
            .unwrap_or_else(|| CropSpec::full(doc.width, doc.height));
        CropViewState {
            active: crop.is_some(),
            width: f.width as _,
            height: f.height as _,
            ratio_width: crop.map_or(1, |c| c.ratio_pair.0 as i64),
            ratio_height: crop.map_or(1, |c| c.ratio_pair.1 as i64),
            ratio: crop.map(|c| c.ratio.clone()).unwrap_or(CropRatio::Free),
            guide: crop.map(|c| c.guide.clone()).unwrap_or(CropGuide::Thirds),
            delete_pixels: crop.is_some_and(|c| c.delete_pixels),
            straighten: crop.is_some_and(|c| c.straighten),
            size_label: if crop.is_some() {
                format!("{} × {} px  ·  {:.1}°", f.width, f.height, f.angle)
            } else {
                String::new()
            },
        }
    }

    pub(super) fn crop_pointer(
        &mut self,
        kind: u32,
        pt: Point2,
        mods: u32,
        ms: f64,
    ) -> (bool, bool, bool) {
        let Some(mut crop) = self.crop.take() else {
            return (false, false, false);
        };
        let doc = self.active_doc();
        let zoom = doc.view_zoom.max(0.05);
        let pan = Point2::new(doc.view_pan_x, doc.view_pan_y);
        let screen = pan.add(rotate(pt.sub(crop.original.center), crop.frame.angle).scale(zoom));
        let before = crop.frame;
        let mut wake = false;
        let mut changed = false;
        if pt.is_finite() && kind == POINTER_HOVER && crop.drag.is_none() {
            let cursor = match crop.hit(pt, zoom) {
                Hit::Move => "hand",
                Hit::Rotate => "rotate",
                Hit::Handle(0, _) => "resize_ns",
                Hit::Handle(_, 0) => "resize_ew",
                Hit::Handle(x, y) if x == y => "resize_nwse",
                Hit::Handle(..) => "resize_nesw",
                Hit::Straighten => "crosshair",
            };
            changed = cursor != crop.cursor;
            crop.cursor = cursor;
        } else if kind == POINTER_DOWN && pt.is_finite() {
            let hit = crop.hit(pt, zoom);
            if matches!(hit, Hit::Move)
                && crop
                    .last_click
                    .take()
                    .is_some_and(|(p, t)| ms > t && ms - t <= 400. && p.distance(screen) <= 5.)
            {
                self.crop = Some(crop);
                if let Err(err) = self.apply_crop() {
                    self.status_notice = err.to_string();
                }
                return (true, true, true);
            }
            crop.last_click = None;
            crop.drag = Some(Drag {
                hit,
                initial: before,
                start: screen,
                pan,
                anchor: pan.add(crop.offset().scale(zoom)),
                zoom,
                moved: false,
            });
            changed = true;
        } else if let Some(mut d) = crop.drag {
            if kind == POINTER_CANCEL || !pt.is_finite() {
                crop.frame = d.initial;
                crop.display(self.active_doc_mut(), d.pan);
                crop.drag = None;
                crop.line = None;
                changed = true;
                wake = true;
            } else if matches!(kind, POINTER_MOVE | POINTER_UP) {
                let end = kind == POINTER_UP;
                d.moved |= screen.distance(d.start) > 0.5;
                if d.moved {
                    let pan = crop.drag_to(d, screen, mods, end);
                    if end && d.initial != crop.frame {
                        match d.hit {
                            Hit::Rotate | Hit::Straighten => {
                                crop.rotation_base.get_or_insert(d.initial);
                            }
                            Hit::Move | Hit::Handle(..) => crop.rotation_base = None,
                        }
                    }
                    crop.display(self.active_doc_mut(), pan);
                } else if end && matches!(d.hit, Hit::Move) {
                    crop.last_click = Some((screen, ms));
                }
                crop.drag = (!end).then_some(d);
                changed = true;
                wake = end
                    || before.width != crop.frame.width
                    || before.height != crop.frame.height
                    || before.angle != crop.frame.angle;
            }
        }
        if changed {
            self.active_doc_mut().mark_overlay_changed();
        }
        if wake {
            self.bridge_mutated = true;
        }
        self.crop = Some(crop);
        (changed, wake, changed)
    }

    pub(super) fn crop_view_rotation(&self) -> f64 {
        self.crop.as_ref().map_or(0., |c| c.frame.angle)
    }

    pub(super) fn crop_cursor(&self) -> Option<&'static str> {
        self.crop
            .as_ref()
            .map(|c| if c.straighten { "crosshair" } else { c.cursor })
    }
}

impl CoreState {
    /// Only request off-page pixels when the frame actually extends beyond the page.
    pub(super) fn crop_extension(&self) -> Option<serde_json::Value> {
        let frame = self.crop.as_ref()?.frame;
        let doc = self.active_doc();
        let (sin, cos) = frame.angle.to_radians().sin_cos();
        let (w, h) = (frame.width as f64, frame.height as f64);
        let dx = (cos.abs() * w + sin.abs() * h) * 0.5;
        let dy = (sin.abs() * w + cos.abs() * h) * 0.5;
        let p = frame.center;
        if p.x >= dx && p.y >= dy && p.x + dx <= doc.width as f64 && p.y + dy <= doc.height as f64 {
            return None;
        }
        Some(serde_json::json!({
            "cx": p.x, "cy": p.y, "width": w, "height": h,
            "reveal": doc.crop_reveal(),
        }))
    }

    /// Shared geometry for every native renderer, in source canvas coordinates.
    /// [ax, ay, bx, by, width in view points, signed opacity]. Zero width fills
    /// a view-aligned rect. Negative opacity means black, positive means white.
    pub(super) fn crop_overlay(&self) -> Vec<[f64; 6]> {
        let Some(crop) = &self.crop else {
            return vec![];
        };
        let f = crop.frame;
        let doc = self.active_doc();
        let z = doc.view_zoom.max(0.05);
        let (x, y) = (f.width as f64 * z * 0.5, f.height as f64 * z * 0.5);
        let to_doc = |a: f64, b: f64| f.center.add(rotate(Point2::new(a / z, b / z), -f.angle));
        let mut shapes = Vec::with_capacity(64);
        let mut draw = |a: f64, b: f64, c: f64, d: f64, w: f64, alpha: f64| {
            let p = to_doc(a, b);
            let q = to_doc(c, d);
            shapes.push([p.x, p.y, q.x, q.y, w, alpha]);
        };
        let center = crop
            .offset()
            .scale(z)
            .add(Point2::new(doc.view_pan_x, doc.view_pan_y));
        let outer_x = x.max(self.canvas_view_w + center.x.abs() + 64.);
        let outer_y = y.max(self.canvas_view_h + center.y.abs() + 64.);
        draw(-outer_x, -outer_y, outer_x, -y, 0., -0.62);
        draw(-outer_x, y, outer_x, outer_y, 0., -0.62);
        draw(-outer_x, -y, -x, y, 0., -0.62);
        draw(x, -y, outer_x, y, 0., -0.62);
        let divisions: &[f64] = if matches!(
            crop.drag,
            Some(Drag {
                hit: Hit::Rotate,
                ..
            })
        ) {
            &[0., 0.25, 0.5, 0.75]
        } else {
            match crop.guide {
                CropGuide::Thirds => &[1. / 3.],
                CropGuide::Grid => &[0., 0.25, 0.5, 0.75],
                CropGuide::Golden => &[0.2360679775],
                CropGuide::Hidden => &[],
            }
        };
        let mut stroke = |a, b, c, d, width: f64, opacity: f64| {
            draw(a, b, c, d, width + 1.5, -0.48 * opacity);
            draw(a, b, c, d, width, opacity);
        };
        for &r in divisions {
            for s in [-1., 1.] {
                if x > 15. {
                    stroke(s * r * x, -y, s * r * x, y, 0.8, 0.78);
                }
                if y > 15. {
                    stroke(-x, s * r * y, x, s * r * y, 0.8, 0.78);
                }
                if r == 0. {
                    break;
                }
            }
        }
        for s in [-1., 1.] {
            stroke(-x, s * y, x, s * y, 1., 0.98);
            stroke(s * x, -y, s * x, y, 1., 0.98);
        }
        let (lx, ly) = ((x * 0.45).min(17.), (y * 0.45).min(17.));
        for s in [-1., 1.] {
            for t in [-1., 1.] {
                stroke(s * (x + 1.5), t * y, s * (x - lx), t * y, 3.5, 1.);
                stroke(s * x, t * (y + 1.5), s * x, t * (y - ly), 3.5, 1.);
            }
            stroke(-lx * 0.5, s * y, lx * 0.5, s * y, 3.5, 1.);
            stroke(s * x, -ly * 0.5, s * x, ly * 0.5, 3.5, 1.);
        }
        if let Some((start, end)) = crop.line {
            let (p, q) = (start.sub(center), end.sub(center));
            stroke(p.x, p.y, q.x, q.y, 1.6, 1.);
            for pt in [p, q] {
                stroke(pt.x - 5., pt.y, pt.x + 5., pt.y, 1.6, 1.);
                stroke(pt.x, pt.y - 5., pt.x, pt.y + 5., 1.6, 1.);
            }
        }
        shapes
    }
}
