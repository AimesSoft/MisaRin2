//! A selection is lifted once. A drag projects the original fragment over
//! the cut page. The page and the outline each keep their own coordinate
//! system, so an opaque destination can neither punch a hole in the lifted
//! content nor travel with it on the next adjustment.
use super::ink::Mark;
use super::*;
use std::sync::Weak;

type Bounds = (u32, u32, u32, u32);

/// Persistent, tightly cropped image and coverage in the document grid at
/// the time of the cut. The image already includes the mask's alpha.
pub(super) struct Fragment {
    pub image: Raster,
    pub mask: Arc<Vec<u8>>,
    pub snap: Vec<u8>,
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
}

#[derive(Clone)]
pub(super) struct SelectionEdit {
    pub original: Arc<Vec<u8>>,
    lift: Arc<Lift>,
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
                (mask.clone(), layer.pixels.clone())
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
                before: layer.pixels.clone(),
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
            },
            source,
        ))
    }

    /// Reuse the live page and outline during a drag. Restore only the
    /// previous projection from the unmodified original, then reapply its
    /// cut before drawing the next projection.
    pub fn preview(
        &self,
        layer: &mut LiveLayer,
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
            layer.set_pixels_arc(lift.before.clone());
        }
        let coverage = Arc::make_mut(selection);
        let original_pose = normalized(pose.mul(lift.original.pose));
        let mut page = Target {
            pixels: layer.pixels_mut(),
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
            if pose == Affine2D::IDENTITY {
                // Restores exact pre-cut bytes, including a feathered edge
                // that source-over compositing cannot otherwise reverse.
                let im = &piece.image;
                for row in 0..im.h {
                    let i = (im.y as usize + row) * width + im.x as usize;
                    page.pixels[i..i + im.w].copy_from_slice(&lift.before[i..i + im.w]);
                    coverage[i..i + im.w]
                        .copy_from_slice(&piece.mask[row * im.w..(row + 1) * im.w]);
                }
            } else if let Some(scene) = &lift.scene {
                let ink = lift.native.then_some((scene, pose));
                piece.project(&mut page, pose, analysis, ink, Some(coverage));
            } else {
                // Compose directly with the source pose. Fully selected art
                // keeps its exact source, including when re-opened and turned
                // back with no selection and no undo history.
                lift.original.render(&mut page, original_pose, analysis);
                piece.project_outline(&page, pose, coverage);
            }
        }

        let mut result =
            if let Some(mut scene) = lift.scene.clone().filter(|_| pose != Affine2D::IDENTITY) {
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
                    pose: original_pose,
                    ..lift.original.clone()
                }
            };
        result.active_selection = Some(Arc::new(ActiveSelection {
            lift: self.lift.clone(),
            pose,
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

    fn cut(&self, page: &mut Target<'_>, matrix: Affine2D) {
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

    fn project_outline(&self, page: &Target<'_>, pose: Affine2D, mask: &mut [u8]) {
        let Some(inv) = grid_map(pose).unwrap_or(pose).try_invert() else {
            return;
        };
        let (l, t, r, b) = page.rect;
        for y in t..b {
            for x in l..r {
                let i = y as usize * page.w + x as usize;
                let p = inv.transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
                mask[i] = if !self.soft && page.pixels[i] >> 24 != 0 {
                    255
                } else {
                    self.coverage(p)
                };
            }
        }
    }

    fn project(
        &self,
        target: &mut Target<'_>,
        matrix: Affine2D,
        analysis: &Analysis,
        ink: Option<(&Painting, Affine2D)>,
        mut selection: Option<&mut [u8]>,
    ) {
        let exact = grid_map(matrix);
        let matrix = exact.unwrap_or(matrix);
        let Some(inv) = matrix.try_invert() else {
            return;
        };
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
        let native = ink.filter(|_| exact.is_none());
        if let Some((scene, transform)) = native {
            scene.render_brushes(&mut patch, normalized(origin.mul(transform)), analysis);
        } else {
            self.image
                .draw(&mut patch, normalized(origin.mul(matrix)), analysis);
        }
        for (y, row) in (t..b).zip(pixels.chunks_exact(width as usize)) {
            for (x, &pixel) in (l..r).zip(row) {
                let idx = (y as usize) * target.w + x as usize;
                let mut color = pixel;
                if native.is_some() || selection.is_some() {
                    let p = inv.transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
                    let coverage = self.coverage(p);
                    if native.is_some() && !self.owns_sample(p) {
                        color = mix_selected_argb(0, pixel, coverage);
                    }
                    if let Some(mask) = selection.as_deref_mut() {
                        // A reconstructed one-pixel contour may snap to the
                        // neighbouring cell. Keep it inside the moving outline.
                        mask[idx] = if !self.soft && color >> 24 != 0 {
                            255
                        } else {
                            coverage
                        };
                    }
                }
                target.pixels[idx] = blend_normal_fast_argb(target.pixels[idx], color);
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
        if self.matrix == Affine2D::IDENTITY {
            return;
        }
        self.fragment.cut(page, matrix);
        self.fragment.project(
            page,
            normalized(matrix.mul(self.matrix)),
            analysis,
            prior,
            None,
        );
    }
}
