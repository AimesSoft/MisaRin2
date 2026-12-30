//! A crop changes the document coordinate system once, across the entire
//! layer tree. The preview never mutates a layer or captures a history entry.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CropSpec {
    /// Centre in the original document, before rotation.
    pub center: Point2,
    pub width: u32,
    pub height: u32,
    pub angle: f64,
}

impl CropSpec {
    pub fn full(w: u32, h: u32) -> Self {
        Self {
            center: Point2::new(w as f64 * 0.5, h as f64 * 0.5),
            width: w,
            height: h,
            angle: 0.,
        }
    }

    pub fn matrix(self) -> Affine2D {
        normalized(
            Affine2D::translation(self.width as f64 * 0.5, self.height as f64 * 0.5)
                .mul(Affine2D::rotation(self.angle.to_radians()))
                .mul(Affine2D::translation(-self.center.x, -self.center.y)),
        )
    }
}

impl LiveLayer {
    fn crop_pixels(
        &mut self,
        m: Affine2D,
        (ow, oh): (u32, u32),
        (w, h): (u32, u32),
        delete_pixels: bool,
    ) {
        let placement = m.a == 1.
            && m.d == 1.
            && m.b == 0.
            && m.c == 0.
            && m.tx.fract() == 0.
            && m.ty.fract() == 0.;
        // A plain crop of the visible area is a row copy. In particular, do
        // not resample a prior rotation or re-analyse an imported bitmap.
        let inside = placement
            && m.tx <= 0.
            && m.ty <= 0.
            && w as f64 - m.tx <= ow as f64
            && h as f64 - m.ty <= oh as f64;
        let old_source = self.transform_source.is_some() || self.overflow.is_some();
        let mut source = if (inside && delete_pixels) || (placement && !old_source) {
            None
        } else {
            let mut src = TransformSource::prepare(self, ow, oh);
            src.active_selection = None;
            src.pose = normalized(m.mul(src.pose));
            Some(Arc::new(src))
        };
        let pixels = if !inside && let Some(src) = &source {
            // Expansion can reveal content outside the visible bitmap.
            src.project_to_canvas(w, h)
        } else {
            let (dx, dy) = (m.tx as i32, m.ty as i32);
            let x0 = dx.max(0);
            let x1 = (dx + ow as i32).min(w as i32);
            let mut dst = vec![0; w as usize * h as usize];
            if x0 < x1 {
                let n = (x1 - x0) as usize;
                for y in dy.max(0)..(dy + oh as i32).min(h as i32) {
                    let a = (y - dy) as usize * ow as usize + (x0 - dx) as usize;
                    let b = y as usize * w as usize + x0 as usize;
                    dst[b..b + n].copy_from_slice(&self.pixels[a..a + n]);
                }
            }
            if !delete_pixels && !old_source {
                source = TransformSource::from_positioned_bitmap(
                    || Arc::clone(&self.pixels),
                    (ow, oh),
                    (dx, dy),
                    (w, h),
                );
            }
            dst
        };
        self.set_pixels_owned(pixels);
        self.overflow = None;
        if !delete_pixels {
            self.transform_source = source;
        }
        self.thumb_dirty = true;
    }
}

impl LiveDocument {
    pub(crate) fn crop_canvas(
        &mut self,
        spec: CropSpec,
        delete_pixels: bool,
        limit: usize,
    ) -> Result<bool, String> {
        let (w, h) = (spec.width, spec.height);
        if !(1..=16000).contains(&w)
            || !(1..=16000).contains(&h)
            || !spec.center.is_finite()
            || spec.center.x.abs().max(spec.center.y.abs()) > 1e8
            || !spec.angle.is_finite()
            || spec.angle.abs() > 360.
        {
            return Err("裁剪范围无效".into());
        }
        let (ow, oh) = (self.width, self.height);
        let m = spec.matrix();
        if (w, h) == (ow, oh) && m == Affine2D::IDENTITY {
            return Ok(false);
        }
        self.finish_paint_before_transform();
        self.finish_liquify();
        let text_boxes: Vec<_> = self
            .layers
            .iter()
            .map(|layer| self.text_layer_local_box(layer))
            .collect();
        self.push_undo(limit);
        if let Some(HistoryEntry::Full(snap)) = self.undo_stack.back_mut() {
            snap.crop_path = Some(Box::new(self.vector_pen.clone()));
        }
        for anchor in &mut self.vector_pen.anchors {
            anchor.pos = m.transform_point(anchor.pos);
            anchor.handle_in = anchor.handle_in.map(|p| m.transform_point(p));
            anchor.handle_out = anchor.handle_out.map(|p| m.transform_point(p));
        }
        self.vector_pen.hover_pos = None;
        for (layer, text_box) in self.layers.iter_mut().zip(text_boxes) {
            if layer.is_group {
                continue;
            }
            layer.crop_pixels(m, (ow, oh), (w, h), delete_pixels);
            if let (Some(text), Some((_, _, bw, bh, _))) = (layer.text.as_mut(), text_box) {
                let half = Point2::new(bw * 0.5, bh * 0.5);
                let origin = Point2::new(text.origin_x as _, text.origin_y as _);
                let pos = m.transform_point(origin.add(half)).sub(half);
                text.origin_x = pos.x as f32;
                text.origin_y = pos.y as f32;
                text.rotation_deg += spec.angle as f32;
            }
            if let Some(strokes) = &mut layer.vector_strokes {
                for pt in Arc::make_mut(strokes).iter_mut().flatten() {
                    let p = m.transform_point(Point2::new(pt[0] as _, pt[1] as _));
                    *pt = [p.x as f32, p.y as f32];
                }
            }
            if let Some(scene) = &mut layer.scene_3d {
                let camera = &mut scene.params.camera;
                let old = Point2::new(
                    ow as f64 * 0.5 + camera.pan_x as f64,
                    oh as f64 * 0.5 + camera.pan_y as f64,
                );
                let pos = m.transform_point(old);
                camera.pan_x = (pos.x - w as f64 * 0.5) as f32;
                camera.pan_y = (pos.y - h as f64 * 0.5) as f32;
                // The camera's roll rotates the world counter-clockwise on
                // screen. Preserve the focal length in pixels when height changes.
                camera.roll_deg -= spec.angle as f32;
                let tan_half = (camera.fov_deg.to_radians() * 0.5).tan();
                camera.fov_deg = (2. * (tan_half * h as f32 / oh as f32).atan())
                    .to_degrees()
                    .clamp(15., 85.);
                scene.gbuffer = None;
                scene.last_rendered_bbox = None;
            }
        }
        let guide = &mut self.perspective;
        guide.horizon_y = m
            .transform_point(Point2::new(spec.center.x, guide.horizon_y))
            .y;
        guide.vp1 = m.transform_point(guide.vp1);
        guide.vp2 = guide.vp2.map(|p| m.transform_point(p));
        guide.vp3 = guide.vp3.map(|p| m.transform_point(p));
        guide.reset_lock();
        self.width = w;
        self.height = h;
        self.view_auto_fitted = false;
        self.set_selection_mask_owned(None);
        self.compact_inactive_layers();
        self.mark_changed(true);
        self.refresh_thumbnails();
        crate::native_bridge::bump_viewport_revision();
        Ok(true)
    }
}

/// A single preview texture for the retained drawing. The host can reuse it
/// as the frame moves, and clips out the page supplied by the normal renderer.
#[derive(Clone, Copy, serde::Serialize)]
pub(crate) struct CropReveal {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    pub pixel_width: u32,
    pub pixel_height: u32,
    revision: u64,
    monochrome: bool,
}

impl LiveLayer {
    fn hidden_crop_bounds(&self, w: u32, h: u32) -> Option<Rect2D> {
        if !self.visible || self.is_group {
            return None;
        }
        let retained = self
            .transform_source
            .as_ref()
            .and_then(|s| s.bounds().or_else(|| s.painting.as_ref()?.hidden));
        retained
            .or_else(|| {
                self.overflow.as_ref().map(|b| {
                    Rect2D::from_ltwh(
                        b.origin_x as f64,
                        b.origin_y as f64,
                        b.width as f64,
                        b.height as f64,
                    )
                })
            })
            .filter(|&b| outside(b, w, h))
    }
}

impl LiveDocument {
    pub(crate) fn crop_reveal(&self) -> Option<CropReveal> {
        let mut count = 0;
        let bounds = self
            .layers
            .iter()
            .filter_map(|l| l.hidden_crop_bounds(self.width, self.height))
            .inspect(|_| count += 1)
            .reduce(union)?;
        let x = bounds.left.floor();
        let y = bounds.top.floor();
        let width = (bounds.right.ceil() - x).max(1.);
        let height = (bounds.bottom.ceil() - y).max(1.);
        // Limit scratch memory even with many layers or widely separated marks.
        // This only controls preview resolution. Commits use the full sources.
        let scale = (12_000_000. / ((count + 3) as f64 * width * height))
            .sqrt()
            .min(2048. / width.max(height))
            .min(1.);
        Some(CropReveal {
            x,
            y,
            width,
            height,
            pixel_width: (width * scale).round().max(1.) as u32,
            pixel_height: (height * scale).round().max(1.) as u32,
            revision: self.pixel_revision,
            monochrome: self.black_white_preview,
        })
    }

    pub(crate) fn render_crop_reveal(&self, info: CropReveal) -> Vec<u8> {
        let (w, h) = (info.pixel_width, info.pixel_height);
        let matrix = Affine2D::scale(w as f64 / info.width, h as f64 / info.height)
            .mul(Affine2D::translation(-info.x, -info.y));
        let n = (w * h) as usize;
        let blank = Arc::new(vec![0; n]);
        let mut layers = self.layers.clone();
        for layer in &mut layers {
            if layer.is_group {
                continue;
            }
            if layer.hidden_crop_bounds(self.width, self.height).is_some() {
                let mut source = TransformSource::prepare(layer, self.width, self.height);
                source.pose = normalized(matrix.mul(source.pose));
                layer.pixels = Arc::new(source.project_to_canvas(w, h)).into();
            } else {
                // Preserve layer grouping and clipping even for an empty base.
                layer.pixels = blank.clone().into();
            }
            layer.overflow = None;
            layer.scene_3d = None;
        }
        let nodes = Self::prepared_visible_nodes_from(
            &layers,
            &self.selected_layer_id,
            false,
            &None,
            &None,
            w,
            h,
            None,
        );
        let mut rgba = vec![0; n * 4];
        for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            let x = (i % w as usize) as i32;
            let y = (i / w as usize) as i32;
            let [a, r, g, b] = composite_nodes_pixel_argb(&nodes, x, y, i).to_be_bytes();
            if info.monochrome {
                let gray = ((77 * r as u32 + 150 * g as u32 + 29 * b as u32 + 128) >> 8) as u8;
                pixel.copy_from_slice(&[gray, gray, gray, a]);
            } else {
                pixel.copy_from_slice(&[r, g, b, a]);
            }
        }
        rgba
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expansion_preview_matches_the_restored_pixels_and_disregards_hidden_layers() {
        let mut d = LiveDocument::new("preview", 64, 48, 0);
        let pixels = (0..64 * 48).map(|i| 0xff234000u32 + i).collect::<Vec<_>>();
        d.selected_layer_mut()
            .unwrap()
            .set_pixels_owned(pixels.clone());
        let mut hidden = LiveLayer::blank("hidden", 64, 48);
        hidden.visible = false;
        hidden.set_pixels_owned(vec![0xff0000ff; 64 * 48]);
        d.layers.push(hidden);
        assert!(d.crop_reveal().is_none());
        let small = CropSpec {
            center: Point2::new(32., 24.),
            width: 32,
            height: 16,
            angle: 0.,
        };
        d.crop_canvas(small, false, 8).unwrap();
        let preview = d.crop_reveal().unwrap();
        assert_eq!((preview.x, preview.y), (-16., -16.));
        assert_eq!((preview.pixel_width, preview.pixel_height), (64, 48));
        let before = d.pixel_revision;
        let rgba = d.render_crop_reveal(preview);
        assert_eq!(before, d.pixel_revision);
        let full = CropSpec {
            center: Point2::new(16., 8.),
            width: 64,
            height: 48,
            angle: 0.,
        };
        d.crop_canvas(full, false, 8).unwrap();
        assert_eq!(d.composite_argb(), pixels);
        for (argb, part) in pixels.iter().zip(rgba.chunks_exact(4)) {
            let [a, r, g, b] = argb.to_be_bytes();
            assert_eq!(part, [r, g, b, a]);
        }
        d.crop_canvas(small, true, 8).unwrap();
        assert!(d.crop_reveal().is_none());
    }
}
