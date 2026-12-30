//! A selection is lifted once. A drag projects the original fragment over
//! the cut page. The page and the outline each keep their own coordinate
//! system, so an opaque destination can neither punch a hole in the lifted
//! content nor travel with it on the next adjustment.
use super::ink::Mark;
use super::*;
use std::sync::Weak;

type Bounds = (u32, u32, u32, u32);

fn integer_translation(m: Affine2D) -> Option<(i64, i64)> {
    (m == Affine2D::translation(m.tx.round(), m.ty.round())).then_some((m.tx as i64, m.ty as i64))
}

/// Persistent, tightly cropped image and coverage in the document grid at
/// the time of the cut. The image already includes the mask's alpha.
pub(super) struct Fragment {
    pub image: Raster,
    pub mask: Arc<Vec<u8>>,
    pub snap: Vec<u8>,
    /// The original cut has already been baked into the backdrop.
    pub floating: bool,
    soft: bool,
}

/// Stored as one paint operation. Later whole-layer transforms move the
/// cut and its contents together, including the portion outside the page.
pub(super) struct Placement {
    pub fragment: Arc<Fragment>,
    pub matrix: Affine2D,
}

// Shared with undo snapshots. Kept only by the current transform source,
// never by a persisted mark or by the following edit's painting.
struct Lift {
    before: Arc<Vec<u32>>,
    original: TransformSource,
    // No cut operation is needed if the selection contains every mark.
    scene: Option<Painting>,
    native: bool,
    fragment: Arc<Fragment>,
    vectors: Option<Arc<Vec<Vec<[f32; 2]>>>>,
}

pub(super) struct ActiveSelection {
    mask: Weak<Vec<u8>>,
    lift: Arc<Lift>,
    pose: Affine2D,
    sampling_pose: Affine2D,
}

#[derive(Clone)]
pub(super) struct SelectionEdit {
    pub original: Arc<Vec<u8>>,
    lift: Arc<Lift>,
    projection: Projection,
}

/// Keep rasterization tied to the grid on which the selection was last
/// rotated or scaled. Re-evaluating a floating point inverse at x + dx
/// can change the winner of an exact pixel tie. Integer moves only copy
/// the projected foreground and its coverage, never the backdrop.
#[derive(Clone)]
struct Projection {
    pose: Affine2D,
    windows: Vec<((i64, i64), Arc<Fragment>)>,
}

impl Projection {
    fn new(pose: Affine2D) -> Self {
        Self {
            pose,
            windows: Vec::new(),
        }
    }

    fn offset(&mut self, pose: Affine2D) -> (i64, i64) {
        let (dx, dy) = (pose.tx - self.pose.tx, pose.ty - self.pose.ty);
        if (self.pose.a, self.pose.b, self.pose.c, self.pose.d) == (pose.a, pose.b, pose.c, pose.d)
            && (dx - dx.round()).abs() < 1e-9
            && (dy - dy.round()).abs() < 1e-9
        {
            (dx.round() as i64, dy.round() as i64)
        } else {
            *self = Self::new(pose);
            (0, 0)
        }
    }

    fn draw(
        &mut self,
        lift: &Lift,
        target: &mut Target<'_>,
        mut mask: Option<&mut [u8]>,
        offset: (i64, i64),
        size: (u32, u32),
        analysis: &Analysis,
    ) {
        // A 64x selection can be much bigger than the page. Anchor the
        // windows to the projection, clipping only the final row copies.
        // At most two windows per axis intersect a canvas-sized viewport.
        let (x0, y0, x1, y1) = projection_bounds(self.pose, lift.fragment.bounds());
        let (w, h) = (size.0 as i64, size.1 as i64);
        let (dx, dy) = offset;
        let (l, t, r, b) = target.rect;
        let left = x0.max(l as i64 - dx);
        let top = y0.max(t as i64 - dy);
        let right = x1.min(r as i64 - dx);
        let bottom = y1.min(b as i64 - dy);
        if left >= right || top >= bottom {
            return;
        }
        self.windows
            .retain(|&((x, y), _)| x < right && x + w > left && y < bottom && y + h > top);
        let x_start = x0 + (left - x0) / w * w;
        let y_start = y0 + (top - y0) / h * h;
        for y in (y_start..bottom).step_by(h as usize) {
            for x in (x_start..right).step_by(w as usize) {
                let window = if let Some((_, window)) =
                    self.windows.iter().find(|(origin, _)| *origin == (x, y))
                {
                    window
                } else {
                    let local =
                        normalized(Affine2D::translation(-x as f64, -y as f64).mul(self.pose));
                    let width = (x1 - x).min(w) as usize;
                    let height = (y1 - y).min(h) as usize;
                    let image = lift.projected_window(width, height, local, analysis);
                    self.windows.push(((x, y), Arc::new(image)));
                    &self.windows.last().unwrap().1
                };
                window.translate(target, (x + dx, y + dy), mask.as_deref_mut());
            }
        }
    }
}

impl Lift {
    fn projected_window(
        &self,
        w: usize,
        h: usize,
        local: Affine2D,
        analysis: &Analysis,
    ) -> Fragment {
        let mut pixels = vec![0; w * h];
        let mut mask = vec![0; w * h];
        let mut target = Target {
            pixels: &mut pixels,
            w,
            h,
            rect: (0, 0, w as u32, h as u32),
            page: None,
        };
        if let Some(scene) = &self.scene {
            let ink = self.native.then_some((scene, local));
            self.fragment
                .render_foreground(&mut target, local, analysis, ink, Some(&mut mask));
        } else {
            // Fully selected art can still use the layer's exact source.
            self.original.render(
                &mut target,
                normalized(local.mul(self.original.pose)),
                analysis,
            );
            self.fragment
                .apply_coverage(&mut target, local, false, Some(&mut mask));
        }
        Fragment::new(
            Raster::canvas(Arc::new(pixels), w as u32, h as u32),
            Arc::new(mask),
        )
    }
}

/// Translation uses the same lifted fragment as free transform, but the
/// compositor reads a private preview until the pointer is released.
#[derive(Clone)]
pub(in crate::document) struct SelectionMove {
    edit: SelectionEdit,
    start: Affine2D,
    pose: Affine2D,
    original_pixels: Arc<Vec<u32>>,
    preview: Arc<Vec<u32>>,
    analysis: Analysis,
    region: Option<Bounds>,
}

impl std::fmt::Debug for SelectionMove {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectionMove")
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

impl SelectionMove {
    pub fn begin(doc: &LiveDocument, layer: &LiveLayer) -> Option<Self> {
        let (edit, source) = SelectionEdit::begin(doc, layer, doc.selection_mask.as_ref()?).ok()?;
        Some(Self {
            edit,
            start: source.pose,
            pose: source.pose,
            original_pixels: Arc::clone(&layer.pixels),
            preview: Arc::clone(&layer.pixels),
            analysis: Analysis::default(),
            region: source.footprint(source.pose, doc.width, doc.height),
        })
    }

    pub fn pixels(&self) -> &[u32] {
        &self.preview
    }

    pub fn is_current(&self, layer: &LiveLayer) -> bool {
        Arc::ptr_eq(&self.original_pixels, &layer.pixels)
    }

    pub fn original_mask(&self) -> Arc<Vec<u8>> {
        self.edit.original.clone()
    }

    pub fn region(&self) -> Option<Bounds> {
        self.region
    }

    pub fn dirty_rect(&self) -> Option<(i32, i32, i32, i32)> {
        self.region
            .map(|(l, t, r, b)| (l as _, t as _, r as _, b as _))
    }

    pub fn update(
        &mut self,
        mask: &mut Option<Arc<Vec<u8>>>,
        (w, h): (u32, u32),
        dx: i32,
        dy: i32,
    ) {
        let pose = normalized(Affine2D::translation(dx as f64, dy as f64).mul(self.start));
        let next = footprint(pose, self.edit.lift.fragment.bounds(), w, h);
        if dx == 0 && dy == 0 {
            self.preview = self.original_pixels.clone();
            *mask = Some(self.original_mask());
        } else {
            self.edit.preview(
                &mut self.preview,
                mask,
                (w, h),
                pose,
                self.region,
                next,
                &self.analysis,
            );
        }
        self.pose = pose;
        self.region = next;
    }

    pub fn commit(
        self,
        layer: &mut LiveLayer,
        size: (u32, u32),
        crop: Option<SelectionState>,
        mask: &Arc<Vec<u8>>,
    ) {
        let bounds = map_rect(self.pose, self.edit.lift.fragment.bounds());
        if let Some(area) = crop.filter(|_| outside(bounds, size.0, size.1)) {
            self.crop(layer, size, mask, area);
        } else {
            layer.set_pixels_arc(self.preview);
            self.edit.place(layer, mask, size, self.pose);
        }
        layer.thumb_dirty = true;
    }

    /// Crop only on release. Keep the cut page and the surviving foreground
    /// separate, even if opaque paint sits underneath the remaining pixels.
    fn crop(
        mut self,
        layer: &mut LiveLayer,
        (w, h): (u32, u32),
        mask: &Arc<Vec<u8>>,
        area: SelectionState,
    ) {
        let lift = &self.edit.lift;
        let piece = &lift.fragment;
        layer.overflow = None;
        layer.set_pixels_arc(lift.before.clone());
        let original = if piece.floating {
            lift.original.clone()
        } else {
            let mut cut = vec![0; w as usize * h as usize];
            let im = &piece.image;
            for row in 0..im.h {
                let i = (im.y as usize + row) * w as usize + im.x as usize;
                cut[i..i + im.w].copy_from_slice(&piece.mask[row * im.w..(row + 1) * im.w]);
            }
            piece.cut(
                &mut Target {
                    page: None,
                    pixels: layer.pixels_mut(),
                    w: w as usize,
                    h: h as usize,
                    rect: (0, 0, w, h),
                },
                Affine2D::IDENTITY,
            );
            layer.retain_masked_edit(&lift.original, &cut, w, h);
            layer.transform_source.take().unwrap().as_ref().clone()
        };
        let before = Arc::clone(&layer.pixels);
        layer.set_pixels_arc(self.preview);
        let vectors = lift
            .vectors
            .as_ref()
            .map(|paths| piece.move_paths(paths, self.pose));
        if !area.has_selection {
            layer.transform_source = Some(Arc::new(original));
            layer.vector_strokes = vectors;
            return;
        }

        let (x, y) = (area.bounds_x as usize, area.bounds_y as usize);
        let (width, height) = (area.bounds_w as usize, area.bounds_h as usize);
        let mut pixels = vec![0; width * height];
        let mut coverage = Vec::with_capacity(pixels.len());
        for row in 0..height {
            let i = (y + row) * w as usize + x;
            coverage.extend_from_slice(&mask[i..i + width]);
            if lift.scene.is_none() {
                pixels[row * width..(row + 1) * width].copy_from_slice(&layer.pixels[i..i + width]);
            }
        }
        if lift.scene.is_some() {
            let mut target = Target {
                page: None,
                pixels: &mut pixels,
                w: width,
                h: height,
                rect: (0, 0, width as _, height as _),
            };
            if let Some((dx, dy)) = integer_translation(self.pose) {
                piece.translate(&mut target, (dx - x as i64, dy - y as i64), None);
            } else {
                let (dx, dy) = self.edit.projection.offset(self.pose);
                self.edit.projection.draw(
                    lift,
                    &mut target,
                    None,
                    (dx - x as i64, dy - y as i64),
                    (w, h),
                    &self.analysis,
                );
            }
        }
        let image = Raster {
            x: x as _,
            y: y as _,
            w: width,
            h: height,
            pixels: Arc::new(pixels),
        };
        let mut fragment = Fragment::new(image, Arc::new(coverage));
        fragment.floating = true;
        let rebased = SelectionEdit {
            original: mask.clone(),
            projection: Projection::new(Affine2D::IDENTITY),
            lift: Arc::new(Lift {
                before,
                scene: Some(Painting::from_source(&original, w, h)),
                original,
                native: false,
                fragment: Arc::new(fragment),
                vectors,
            }),
        };
        rebased.place(layer, mask, (w, h), Affine2D::IDENTITY);
    }
}

impl SelectionEdit {
    pub fn begin(
        doc: &LiveDocument,
        layer: &LiveLayer,
        mask: &Arc<Vec<u8>>,
    ) -> Result<(Self, TransformSource), String> {
        let (w, h) = (doc.width, doc.height);
        if mask.len() != w as usize * h as usize {
            return Err("选区尺寸与画布不一致".into());
        }
        // Only a still-live selection can continue a lift. Deselecting,
        // reselecting even the same rectangle, or painting starts a new cut.
        let active = layer
            .transform_source
            .as_ref()
            .and_then(|s| s.active_selection.as_ref())
            .filter(|s| s.mask.as_ptr() == Arc::as_ptr(mask));
        let anchor = active.map_or(Affine2D::IDENTITY, |prev| prev.sampling_pose);
        let (lift, pose) = if let Some(prev) = active {
            (prev.lift.clone(), prev.pose)
        } else {
            let area = doc.selection_state();
            if !area.has_selection {
                return Err("选区为空，无法自由变换".into());
            }
            let x = area.bounds_x as usize;
            let y = area.bounds_y as usize;
            let width = area.bounds_w as usize;
            let height = area.bounds_h as usize;
            let full =
                width == w as usize && height == h as usize && mask.iter().all(|&a| a == 255);
            let (coverage, pixels) = if full {
                (mask.clone(), Arc::clone(&layer.pixels))
            } else {
                let mut coverage = Vec::with_capacity(width * height);
                let mut pixels = Vec::with_capacity(width * height);
                for row in y..y + height {
                    let start = row * w as usize + x;
                    let selected = &mask[start..start + width];
                    coverage.extend_from_slice(selected);
                    pixels.extend(
                        layer.pixels[start..start + width]
                            .iter()
                            .zip(selected)
                            .map(|(&px, &a)| mix_selected_argb(0, px, a)),
                    );
                }
                (Arc::new(coverage), Arc::new(pixels))
            };
            if !pixels.iter().any(|p| p >> 24 != 0) {
                return Err("当前图层在选区内没有可变换的内容".into());
            }
            let image = Raster {
                pixels,
                w: width,
                h: height,
                x: x as i32,
                y: y as i32,
            };
            let mut original = TransformSource::prepare(layer, w, h);
            original.active_selection = None;
            // A selection is page-relative, even Select All. Preserve any
            // unselected ink outside the frame in its original position.
            let whole = original.bounds().is_some_and(|r| !outside(r, w, h))
                && !original.frame.as_ref().unwrap().clipped
                && (full
                    || layer
                        .pixels
                        .iter()
                        .zip(mask.iter())
                        .all(|(&p, &a)| p == 0 || a == 255));
            let scene = (!whole).then(|| Painting::from_source(&original, w, h));
            let mut fragment = Fragment::new(image, coverage);
            if !whole {
                fragment.track_edges(&layer.pixels, mask, w as usize, h as usize);
            }
            let lift = Lift {
                before: Arc::clone(&layer.pixels),
                original,
                native: scene.as_ref().is_some_and(Painting::only_brushes),
                scene,
                fragment: Arc::new(fragment),
                vectors: layer.vector_strokes.clone(),
            };
            (Arc::new(lift), Affine2D::IDENTITY)
        };
        let source = TransformSource {
            pose,
            frame: Some(Arc::new(Frame {
                bounds: lift.fragment.bounds(),
                raster: lift.fragment.image.clone(),
                clipped: false,
            })),
            painting: None,
            active_selection: None,
        };
        Ok((
            Self {
                original: mask.clone(),
                lift,
                projection: Projection::new(anchor),
            },
            source,
        ))
    }

    /// Reuse the live page and outline during a drag. Restore only the
    /// previous projection from the unmodified original, then reapply its
    /// cut before drawing the next projection.
    pub fn preview(
        &mut self,
        pixels: &mut Arc<Vec<u32>>,
        mask: &mut Option<Arc<Vec<u8>>>,
        size: (u32, u32),
        pose: Affine2D,
        previous: Option<Bounds>,
        next: Option<Bounds>,
        analysis: &Analysis,
    ) {
        let (w, h) = size;
        let lift = &self.lift;
        let piece = &lift.fragment;
        let (width, height) = (w as usize, h as usize);
        let selection = mask.get_or_insert_with(|| Arc::new(vec![0; width * height]));
        let first = Arc::ptr_eq(selection, &self.original);
        if first {
            *selection = Arc::new(vec![0; width * height]);
            *pixels = lift.before.clone();
        }
        let coverage = Arc::make_mut(selection);
        let mut page = Target {
            pixels: Arc::make_mut(pixels).as_mut_slice(),
            w: width,
            h: height,
            rect: (0, 0, w, h),
            page: None,
        };
        if first {
            piece.cut(&mut page, Affine2D::IDENTITY);
        } else if let Some((x, y, r, b)) = previous {
            for row in y..b {
                let range = (row * w + x) as usize..(row * w + r) as usize;
                page.pixels[range.clone()].copy_from_slice(&lift.before[range.clone()]);
                coverage[range].fill(0);
            }
            page.rect = (x, y, r, b);
            piece.cut(&mut page, Affine2D::IDENTITY);
        }
        if let Some(rect) = next {
            page.rect = rect;
            if pose == Affine2D::IDENTITY && !piece.floating {
                // Restores exact pre-cut bytes, including a feathered edge
                // that source-over compositing cannot otherwise reverse.
                let im = &piece.image;
                for row in 0..im.h {
                    let i = (im.y as usize + row) * width + im.x as usize;
                    page.pixels[i..i + im.w].copy_from_slice(&lift.before[i..i + im.w]);
                    coverage[i..i + im.w]
                        .copy_from_slice(&piece.mask[row * im.w..(row + 1) * im.w]);
                }
            } else if let Some(offset) = integer_translation(pose) {
                piece.translate(&mut page, offset, Some(coverage));
            } else {
                let offset = self.projection.offset(pose);
                self.projection
                    .draw(lift, &mut page, Some(coverage), offset, size, analysis);
            }
        }
    }

    // Move previews need only pixels and the outline. Rebuild retained
    // paint and vector paths once on release, regardless of drag length.
    pub fn place(
        &self,
        layer: &mut LiveLayer,
        selection: &Arc<Vec<u8>>,
        (w, h): (u32, u32),
        pose: Affine2D,
    ) {
        let lift = &self.lift;
        let piece = &lift.fragment;
        let mut result = if let Some(mut scene) = lift
            .scene
            .clone()
            .filter(|_| pose != Affine2D::IDENTITY || piece.floating)
        {
            let bounds = map_rect(pose, piece.bounds());
            if outside(bounds, w, h) {
                scene.hidden = Some(scene.hidden.map_or(bounds, |b| union(b, bounds)));
            }
            scene.push(
                Mark::Selection(Placement {
                    fragment: piece.clone(),
                    matrix: pose,
                }),
                w,
                h,
            );
            TransformSource {
                pose: Affine2D::IDENTITY,
                frame: None,
                painting: Some(Arc::new(scene)),
                active_selection: None,
            }
        } else {
            TransformSource {
                pose: normalized(pose.mul(lift.original.pose)),
                ..lift.original.clone()
            }
        };
        result.active_selection = Some(Arc::new(ActiveSelection {
            lift: self.lift.clone(),
            pose,
            sampling_pose: self.projection.pose,
            mask: Arc::downgrade(selection),
        }));
        layer.overflow = None;
        layer.transform_source = Some(Arc::new(result));
        layer.vector_strokes = lift
            .vectors
            .as_ref()
            .map(|paths| piece.move_paths(paths, pose));
    }
}

impl Fragment {
    pub fn new(image: Raster, mask: Arc<Vec<u8>>) -> Self {
        let soft = mask.iter().any(|&v| v != 0 && v != 255);
        Self {
            image,
            mask,
            soft,
            floating: false,
            snap: Vec::new(),
        }
    }

    /// A re-rasterized centreline can land just across a cell boundary.
    /// Associate neighbouring *empty* cells with that line, but only when
    /// there is no unselected ink competing for them. This does not grow
    /// the selection. Both the cut and the lift test the same ownership
    /// when an actual ink sample lands there, even after saving the layer.
    fn track_edges(&mut self, before: &[u32], mask: &[u8], w: usize, h: usize) {
        if self.soft {
            return;
        }
        let im = &self.image;
        let x0 = im.x as usize;
        let y0 = im.y as usize;
        for y in y0.saturating_sub(1)..(y0 + im.h + 1).min(h) {
            'cell: for x in x0.saturating_sub(1)..(x0 + im.w + 1).min(w) {
                if mask[y * w + x] != 0 || before[y * w + x] >> 24 != 0 {
                    continue;
                }
                let mut belongs = false;
                for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                        let i = yy * w + xx;
                        if before[i] >> 24 == 0 {
                            continue;
                        }
                        if mask[i] == 0 {
                            continue 'cell;
                        }
                        belongs = true;
                    }
                }
                if belongs {
                    if self.snap.is_empty() {
                        self.snap.resize(self.snap_len(), 0);
                    }
                    let i = (y + 1 - y0) * (im.w + 2) + x + 1 - x0;
                    self.snap[i / 8] |= 1 << (i % 8);
                }
            }
        }
    }

    pub fn snap_len(&self) -> usize {
        ((self.image.w + 2) * (self.image.h + 2)).div_ceil(8)
    }

    fn owns_sample(&self, p: Point2) -> bool {
        if self.snap.is_empty() {
            return false;
        }
        let x = p.x.floor() - self.image.x as f64 + 1.;
        let y = p.y.floor() - self.image.y as f64 + 1.;
        let stride = self.image.w + 2;
        if x < 0. || y < 0. || x >= stride as f64 || y >= (self.image.h + 2) as f64 {
            return false;
        }
        let i = y as usize * stride + x as usize;
        self.snap[i / 8] & (1 << (i % 8)) != 0
    }

    fn bounds(&self) -> Rect2D {
        let r = &self.image;
        Rect2D::from_ltwh(r.x as _, r.y as _, r.w as _, r.h as _)
    }

    fn at(&self, x: isize, y: isize) -> u8 {
        if (x as usize) < self.image.w && (y as usize) < self.image.h {
            self.mask[y as usize * self.image.w + x as usize]
        } else {
            0
        }
    }

    fn coverage(&self, p: Point2) -> u8 {
        let x = p.x - self.image.x as f64;
        let y = p.y - self.image.y as f64;
        if !self.soft {
            return self.at(x.floor() as isize, y.floor() as isize);
        }
        if x < -0.5 || y < -0.5 || x >= self.image.w as f64 + 0.5 || y >= self.image.h as f64 + 0.5
        {
            return 0;
        }
        let (u, v) = ((x - 0.5).floor() as isize, (y - 0.5).floor() as isize);
        let (fx, fy) = (x - 0.5 - u as f64, y - 0.5 - v as f64);
        let sample = |j| self.at(u, j) as f64 * (1. - fx) + self.at(u + 1, j) as f64 * fx;
        (sample(v) * (1. - fy) + sample(v + 1) * fy).round() as u8
    }

    // Integer drags are exact row operations. Avoid a temporary raster,
    // inverse mapping and two coverage lookups for every selected pixel.
    fn translated_rows(
        &self,
        target: &mut Target<'_>,
        (dx, dy): (i64, i64),
        mut row: impl FnMut(&mut [u32], usize, usize),
    ) {
        let im = &self.image;
        let (x, y) = (im.x as i64 + dx, im.y as i64 + dy);
        let (l, t, r, b) = target.rect;
        let left = x.max(l as i64);
        let right = (x + im.w as i64).min(r as i64);
        if left < right {
            for j in y.max(t as i64)..(y + im.h as i64).min(b as i64) {
                let src = (j - y) as usize * im.w + (left - x) as usize;
                let dst = j as usize * target.w + left as usize;
                row(
                    &mut target.pixels[dst..dst + (right - left) as usize],
                    src,
                    dst,
                );
            }
        }
    }

    fn cut(&self, page: &mut Target<'_>, matrix: Affine2D) {
        if self.floating {
            return;
        }
        if let Some(offset) = integer_translation(matrix) {
            self.translated_rows(page, offset, |row, src, _| {
                let mask = &self.mask[src..src + row.len()];
                if mask.iter().all(|&a| a == 255) {
                    row.fill(0);
                } else {
                    for (p, &a) in row.iter_mut().zip(mask) {
                        *p = mix_selected_argb(*p, 0, a);
                    }
                }
            });
            return;
        }
        let Some(inv) = matrix.try_invert() else {
            return;
        };
        let Some((l, t, r, b)) = self.intersect(page.rect, matrix) else {
            return;
        };
        let redrawn = grid_map(matrix).is_none();
        for y in t..b {
            for x in l..r {
                let pos = inv.transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
                let out = &mut page.pixels[(y as usize) * page.w + x as usize];
                if redrawn && *out >> 24 != 0 && self.owns_sample(pos) {
                    *out = 0;
                } else {
                    *out = mix_selected_argb(*out, 0, self.coverage(pos));
                }
            }
        }
    }

    fn intersect(&self, (l, t, r, b): Bounds, matrix: Affine2D) -> Option<Bounds> {
        let a = footprint(matrix, self.bounds(), r, b)?;
        (l < a.2 && t < a.3).then_some((l.max(a.0), t.max(a.1), a.2, a.3))
    }

    fn apply_coverage(
        &self,
        page: &mut Target<'_>,
        pose: Affine2D,
        clip_brushes: bool,
        mut selection: Option<&mut [u8]>,
    ) {
        if !clip_brushes && selection.is_none() {
            return;
        }
        let Some(inv) = grid_map(pose).unwrap_or(pose).try_invert() else {
            return;
        };
        let (l, t, r, b) = page.rect;
        for y in t..b {
            for x in l..r {
                let i = y as usize * page.w + x as usize;
                let p = inv.transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
                let coverage = self.coverage(p);
                if clip_brushes && !self.owns_sample(p) {
                    page.pixels[i] = mix_selected_argb(0, page.pixels[i], coverage);
                }
                if let Some(mask) = selection.as_deref_mut() {
                    // Keep reconstructed one-pixel contours inside the outline.
                    mask[i] = if !self.soft && page.pixels[i] >> 24 != 0 {
                        255
                    } else {
                        coverage
                    };
                }
            }
        }
    }

    /// Render into a transparent window, without allocating a second
    /// copy of the projected foreground or sampling the destination.
    fn render_foreground(
        &self,
        target: &mut Target<'_>,
        matrix: Affine2D,
        analysis: &Analysis,
        ink: Option<(&Painting, Affine2D)>,
        selection: Option<&mut [u8]>,
    ) {
        let native = ink.filter(|_| grid_map(matrix).is_none());
        if let Some((scene, transform)) = native {
            scene.render_brushes(target, transform, analysis);
        } else {
            self.image.draw(target, matrix, analysis);
        }
        self.apply_coverage(target, matrix, native.is_some(), selection);
    }

    fn translate(
        &self,
        target: &mut Target<'_>,
        offset: (i64, i64),
        mut selection: Option<&mut [u8]>,
    ) {
        self.translated_rows(target, offset, |row, src, dst| {
            let end = src + row.len();
            if let Some(mask) = selection.as_deref_mut() {
                mask[dst..dst + row.len()].copy_from_slice(&self.mask[src..end]);
            }
            for (out, &pixel) in row.iter_mut().zip(&self.image.pixels[src..end]) {
                *out = blend_normal_fast_argb(*out, pixel);
            }
        });
    }

    fn project(
        &self,
        target: &mut Target<'_>,
        matrix: Affine2D,
        analysis: &Analysis,
        ink: Option<(&Painting, Affine2D)>,
    ) {
        let matrix = grid_map(matrix).unwrap_or(matrix);
        if let Some(offset) = integer_translation(matrix) {
            return self.translate(target, offset, None);
        }
        let Some((l, t, r, b)) = self.intersect(target.rect, matrix) else {
            return;
        };
        // Work in a bounded local patch, even at 64x or far off the page.
        let origin = Affine2D::translation(-(l as f64), -(t as f64));
        let (width, height) = (r - l, b - t);
        let mut pixels = vec![0; width as usize * height as usize];
        let mut patch = Target {
            pixels: &mut pixels,
            w: width as _,
            h: height as _,
            rect: (0, 0, width, height),
            page: None,
        };
        self.render_foreground(
            &mut patch,
            normalized(origin.mul(matrix)),
            analysis,
            ink.map(|(scene, transform)| (scene, normalized(origin.mul(transform)))),
            None,
        );
        for (y, row) in (t..b).zip(pixels.chunks_exact(width as usize)) {
            let start = y as usize * target.w + l as usize;
            for (out, &color) in target.pixels[start..start + row.len()].iter_mut().zip(row) {
                *out = blend_normal_fast_argb(*out, color);
            }
        }
    }

    fn move_paths(&self, paths: &[Vec<[f32; 2]>], pose: Affine2D) -> Arc<Vec<Vec<[f32; 2]>>> {
        let mut result = Vec::new();
        for path in paths {
            let mut previous = None;
            for &[x, y] in path {
                let p = Point2::new(x as _, y as _);
                let selected = self.coverage(p) >= 128;
                if previous != Some(selected) {
                    result.push(Vec::new());
                    previous = Some(selected);
                }
                let q = if selected { pose.transform_point(p) } else { p };
                result.last_mut().unwrap().push([q.x as f32, q.y as f32]);
            }
        }
        Arc::new(result)
    }
}

impl Placement {
    pub fn valid(&self, w: u32, h: u32) -> bool {
        let r = &self.fragment.image;
        r.x >= 0
            && r.y >= 0
            && r.x as usize + r.w <= w as usize
            && r.y as usize + r.h <= h as usize
            && self.fragment.mask.len() == r.w * r.h
            && self.fragment.mask.iter().any(|&v| v != 0)
            && validate_placement(self.matrix, self.fragment.bounds()).is_ok()
    }
    pub fn draw(
        &self,
        page: &mut Target<'_>,
        matrix: Affine2D,
        analysis: &Analysis,
        prior: Option<(&Painting, Affine2D)>,
    ) {
        if self.matrix == Affine2D::IDENTITY && !self.fragment.floating {
            return;
        }
        self.fragment.cut(page, matrix);
        self.fragment.project(
            page,
            normalized(matrix.mul(self.matrix)),
            analysis,
            prior.filter(|_| !self.fragment.floating),
        );
    }
}
