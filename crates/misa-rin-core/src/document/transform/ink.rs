//! Persistent brush geometry. Capture after stabilization, pressure,
//! dynamics and symmetry, before coverage is integrated on the pixel grid.
//! A stroke is shared by the layer and its undo entries. Editing after a
//! transform starts another coordinate space without resampling older ink.
use super::edits::{Fill, Run, Span, draw_runs};
use super::raster::Page;
use super::*;

mod gaps;
mod pixel;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Style {
    pub(super) color: u32,
    pub(super) shape: u32,
    pub(super) aa: u32,
    pub(super) pixel: bool,
    pub(super) erase: bool,
    pub(super) wash: bool,
    pub(super) creamy: bool,
    pub(super) opacity: f32,
    pub(super) hfade: f32,
    pub(super) vfade: f32,
    pub(super) blend: u8,
    pub(super) connect: bool,
    pub(super) spacing: f32,
}

#[derive(Clone, Copy)]
pub(in crate::document) struct Tip {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) radius: f32,
    pub(super) opacity: f32,
    pub(super) flow: f32,
    pub(super) ratio: f32,
    pub(super) angle: f32,
    pub(super) softness: f32,
}

impl Tip {
    fn valid(self) -> bool {
        self.angle.is_finite()
            && [self.opacity, self.flow, self.softness]
                .into_iter()
                .all(|v| (0.0..=1.).contains(&v))
            && self.ratio > 0.
            && self.ratio <= 1.
            && self.radius > 0.
            && self.radius <= 1e6
            && self.x.abs() <= 1e9
            && self.y.abs() <= 1e9
    }
}

impl Style {
    fn valid(self) -> bool {
        self.aa <= 9
            && self.shape <= 3
            && self.blend <= 26
            && (0.0..=2.5).contains(&self.spacing)
            && [self.opacity, self.hfade, self.vfade]
                .into_iter()
                .all(|v| (0.0..=1.).contains(&v))
    }
}

// Data for pressure curves and snapped segments can be used independently
// of the discrete spacing sequence (e.g. when a stroke is magnified).
#[derive(Clone, Copy)]
pub(super) struct Centerline {
    pub points: [Point2; 4],
    pub radii: [f32; 2],
    pub derivatives: [f32; 2],
}

pub(super) struct Stroke {
    pub style: Style,
    pub tips: Vec<Tip>,
    pub curves: Vec<Centerline>,
    pub mask: Option<Arc<[Span]>>,
    bounds: Rect2D,
    plain: bool,
    axis: Option<gaps::AxisRun>,
    linear_pixel_path: bool,
}

#[derive(Clone, Default)]
pub(in crate::document) struct Capture {
    style: Option<Style>,
    tips: Vec<Tip>,
    curves: Vec<Centerline>,
    // Native brush samples are interleaved across symmetry axes, but
    // spacing and connectivity belong to each continuous copy separately.
    copies: Vec<Vec<Centerline>>,
    raster: bool,
    pub(in crate::document) flood_from: Option<u32>,
}

impl Capture {
    pub(in crate::document) fn record(
        &mut self,
        p: BrushDrawParams,
        color: u32,
        erase: bool,
        masked: bool,
        samples: impl Iterator<Item = Tip>,
    ) {
        if self.raster {
            return;
        }
        let style = Style {
            color,
            shape: p.shape,
            aa: p.antialias_level,
            pixel: p.snap_to_pixel,
            erase,
            wash: p.use_wash_mode(),
            creamy: p.creamy_alpha_darken,
            opacity: p.opacity,
            hfade: p.hfade,
            vfade: p.vfade,
            blend: if erase { 0 } else { p.blend_mode },
            connect: p.scatter == 0. && p.spacing <= 0.5,
            spacing: p.spacing,
        };
        if !style.valid()
            || masked
            || p.smudge_enabled
            || p.screentone_enabled
            || p.pattern_enabled
            || p.masked_brush_enabled
            || p.is_hollow_active(erase)
            || p.density < 0.99999
            || p.randomness > 0.
            || p.spikes > 2
            || self.style.is_some_and(|s| s != style)
        {
            self.raster = true;
            return;
        }
        self.style = Some(style);
        for tip in samples {
            if !tip.valid() {
                self.raster = true;
                return;
            }
            if p.snap_to_pixel
                && p.antialias_level == 0
                && p.hfade == 1.
                && p.vfade == 1.
                && p.opacity == 1.
                && style.blend == 0
                && self.tips.last().is_some_and(|t| {
                    t.x == tip.x
                        && t.y == tip.y
                        && t.radius == tip.radius
                        && t.angle == tip.angle
                        && t.ratio == tip.ratio
                        && t.opacity == 1.
                        && t.flow == 1.
                        && t.softness == 1.
                })
                && style.color >> 24 == 255
                && tip.opacity == 1.
                && tip.flow == 1.
                && tip.softness == 1.
            {
                continue;
            }
            self.tips.push(tip);
        }
    }

    pub(in crate::document) fn dab(d: &BrushDab) -> Tip {
        Tip {
            x: d.x,
            y: d.y,
            radius: d.diameter * 0.5,
            opacity: d.opacity,
            flow: d.flow,
            ratio: d.ratio,
            angle: d.rot_sin.atan2(d.rot_cos),
            softness: d.softness,
        }
    }

    pub(in crate::document) fn point(d: &StampPoint) -> Tip {
        Tip {
            x: d.x,
            y: d.y,
            radius: d.radius,
            opacity: d.alpha,
            flow: 1.,
            ratio: 1.,
            angle: d.rot_sin.atan2(d.rot_cos),
            softness: 1.,
        }
    }

    fn take_stroke(&mut self) -> Option<Stroke> {
        if self.raster || self.tips.is_empty() {
            return None;
        }
        for mut copy in self.copies.drain(..) {
            self.curves.append(&mut copy);
        }
        Some(Stroke::new(
            self.style?,
            std::mem::take(&mut self.tips),
            std::mem::take(&mut self.curves),
            None,
        ))
    }
}

impl LiveDocument {
    pub(crate) fn record_ink_segment(
        &mut self,
        layer_id: &str,
        a: Point2,
        b: Point2,
        r0: f32,
        r1: f32,
        symmetry: Option<&SymmetryState>,
    ) {
        self.record_ink_curve(
            layer_id,
            [a, a.lerp(b, 1. / 3.), a.lerp(b, 2. / 3.), b],
            [r0, r1],
            [r1 - r0, r1 - r0],
            symmetry,
        );
    }

    pub(crate) fn record_ink_curve(
        &mut self,
        layer_id: &str,
        points: [Point2; 4],
        radii: [f32; 2],
        derivatives: [f32; 2],
        symmetry: Option<&SymmetryState>,
    ) {
        if self.brush_preview.is_some() || layer_id.is_empty() {
            return;
        }
        if let Some(rec) = self
            .tile_undo_recorder
            .as_mut()
            .filter(|r| r.layer_id == layer_id && !r.capture.raster)
        {
            rec.capture.curves.push(Centerline {
                points,
                radii,
                derivatives,
            });
            if let Some(sym) = symmetry.filter(|s| s.enabled && s.mode != SymmetryMode::Off) {
                let paths = points.map(|p| symmetry_transform_points(p, sym));
                for k in 1..paths[0].len() {
                    if rec.capture.copies.len() < k {
                        rec.capture.copies.push(Vec::new());
                    }
                    rec.capture.copies[k - 1].push(Centerline {
                        points: std::array::from_fn(|j| paths[j][k]),
                        radii,
                        derivatives,
                    });
                }
            }
        }
    }
}

/// Raster-only operations (selection clipping, smudge, filled regions,
/// textured tips, etc.) replace just the changed runs, including clear
/// pixels. There is no way to reveal erased ink by rotating the layer.
pub(super) enum Mark {
    Brush(Stroke),
    Replace(Vec<Run>),
    Fill(Fill),
    Page(Raster),
    Selection(selection::Placement),
}

#[derive(Clone)]
pub(super) struct Batch {
    pub matrix: Affine2D,
    pub width: u32,
    pub height: u32,
    pub marks: Arc<Vec<Arc<Mark>>>,
}

#[derive(Clone, Default)]
pub(super) struct Painting {
    pub base: Option<(Raster, Affine2D)>,
    pub batches: Vec<Batch>,
    pub hidden: Option<Rect2D>,
}

impl Painting {
    pub(super) fn from_source(previous: &TransformSource, w: u32, h: u32) -> Self {
        let pose = previous.pose;
        let mut painting = match &previous.painting {
            Some(scene) => (**scene).clone(),
            None => Self {
                base: previous
                    .frame
                    .as_ref()
                    .map(|f| (f.raster.clone(), Affine2D::IDENTITY)),
                ..Self::default()
            },
        };
        if pose != Affine2D::IDENTITY {
            if let Some((_, origin)) = painting.base.as_mut() {
                *origin = normalized(pose.mul(*origin));
            }
            for batch in &mut painting.batches {
                batch.matrix = normalized(pose.mul(batch.matrix));
            }
        }
        if let Some(bounds) = previous.bounds() {
            // Once all the ink fits back on the page, the next edited
            // frame can use its exact pixels and tight visible bounds.
            painting.hidden = outside(bounds, w, h).then_some(bounds);
        }
        painting
    }

    fn into_source(self) -> Arc<TransformSource> {
        Arc::new(TransformSource {
            pose: Affine2D::IDENTITY,
            frame: None,
            painting: Some(Arc::new(self)),
            active_selection: None,
        })
    }

    fn before_edit(layer: &LiveLayer, rec: &StrokeTileRecorder) -> Self {
        if let Some(previous) = rec.before_source.as_ref() {
            return Self::from_source(previous, rec.width, rec.height);
        }
        let mut base = if let Some(buf) = &rec.before_overflow {
            Raster::from_overflow(buf)
        } else if !rec.before_content_bbox_dirty && rec.before_content_bbox.is_none() {
            return Self::default();
        } else {
            // A pre-existing bitmap only needs to be recovered once. Reuse
            // the saved dirty tiles, without pinning the live drawing buffer.
            let mut before = layer.pixels.to_vec();
            visit_rows(rec, |x, y, old| {
                let start = y * rec.width as usize + x;
                before[start..start + old.len()].copy_from_slice(old);
            });
            Raster::canvas(Arc::new(before), rec.width, rec.height)
        };
        let Some(bounds) = base.bounds() else {
            return Self::default();
        };
        // Preserve the origin of a sparse imported layer, so later drags
        // only have to classify and retain its occupied part.
        base.trim(bounds);
        Self {
            hidden: outside(bounds, rec.width, rec.height).then_some(bounds),
            base: Some((base, Affine2D::IDENTITY)),
            batches: vec![],
        }
    }

    pub(super) fn push(&mut self, mark: Mark, w: u32, h: u32) {
        // Chunk the persistent list. Undo copies at most 64 pointers; no
        // earlier pressure samples or image data are duplicated.
        if self.batches.last().is_none_or(|b| {
            b.matrix != Affine2D::IDENTITY || b.width != w || b.height != h || b.marks.len() >= 64
        }) {
            self.batches.push(Batch {
                matrix: Affine2D::IDENTITY,
                width: w,
                height: h,
                marks: Arc::new(Vec::new()),
            });
        }
        Arc::make_mut(&mut self.batches.last_mut().unwrap().marks).push(Arc::new(mark));
    }

    pub fn render(&self, target: &mut Target<'_>, pose: Affine2D, analysis: &Analysis) {
        self.render_scene(target, pose, analysis, false)
    }

    pub(super) fn only_brushes(&self) -> bool {
        self.base.is_none()
            && !self.batches.is_empty()
            && self
                .batches
                .iter()
                .flat_map(|b| b.marks.iter())
                .all(|m| matches!(m.as_ref(), Mark::Brush(_)))
    }

    // A lifted stroke keeps its original tips and pressure curve. Replay
    // only the brush prefix preceding the cut, never the placement itself.
    pub(super) fn render_brushes(
        &self,
        target: &mut Target<'_>,
        pose: Affine2D,
        analysis: &Analysis,
    ) {
        self.render_scene(target, pose, analysis, true)
    }

    fn render_scene(
        &self,
        target: &mut Target<'_>,
        pose: Affine2D,
        analysis: &Analysis,
        brushes_only: bool,
    ) {
        let mut brushes = self.base.is_none();
        if let Some((base, origin)) = &self.base {
            base.draw(target, pose.mul(*origin), analysis);
        }
        for group in self
            .batches
            .chunk_by(|a, b| a.matrix == b.matrix && a.width == b.width && a.height == b.height)
        {
            let first = &group[0];
            let m = normalized(pose.mul(first.matrix));
            // Keep all marks (including masks and pixel edits) on the same
            // lattice when an earlier drawing returns to an orthogonal pose.
            let m = grid_map(m).unwrap_or(m);
            let page = Rect2D::from_ltwh(0., 0., first.width as f64, first.height as f64);
            let breaks = gaps::Breaks::collect(group, m);
            for mark in group.iter().flat_map(|b| b.marks.iter()) {
                if brushes_only && !matches!(mark.as_ref(), Mark::Brush(_)) {
                    return;
                }
                match mark.as_ref() {
                    Mark::Selection(placement) => {
                        let prior = if brushes {
                            first
                                .matrix
                                .try_invert()
                                .map(|inv| (self, normalized(m.mul(placement.matrix).mul(inv))))
                        } else {
                            None
                        };
                        placement.draw(target, m, analysis, prior)
                    }
                    Mark::Brush(stroke) => stroke.draw(target, m, page, &breaks),
                    Mark::Replace(runs) => draw_runs(target, m, runs),
                    Mark::Fill(fill) => fill.draw(target, m, first.width, first.height),
                    Mark::Page(image) => {
                        if let Some(inverse) = m.try_invert() {
                            target.page = Some(Page {
                                inverse,
                                mask: None,
                                bounds: page,
                            });
                            image.draw(target, m, analysis);
                            target.page = None;
                        }
                    }
                }
                brushes &= matches!(mark.as_ref(), Mark::Brush(_));
            }
        }
    }
}

fn visit_rows(rec: &StrokeTileRecorder, mut run: impl FnMut(usize, usize, &[u32])) {
    for tile in &rec.tiles {
        let x = (tile.tx * UNDO_TILE_SIZE) as usize;
        let y = (tile.ty * UNDO_TILE_SIZE) as usize;
        for (i, old) in tile.pixels.chunks_exact(tile.w as usize).enumerate() {
            run(x, y + i, old);
        }
    }
}

// Record only the selected runs in the same tiles as the stroke. This
// clips even the parts of the trajectory that never touched the canvas.
// A feathered mask has fractional coverage baked by the paint kernel,
// and uses the changed-pixel path instead.
fn binary_mask(rec: &StrokeTileRecorder, mask: &[u8]) -> Option<Arc<[Span]>> {
    if mask.len() != rec.width as usize * rec.height as usize {
        return None;
    }
    let mut spans = Vec::new();
    let mut binary = true;
    visit_rows(rec, |x, y, old| {
        if !binary {
            return;
        }
        let offset = y * rec.width as usize + x;
        let row = &mask[offset..offset + old.len()];
        let mut i = 0;
        while i < row.len() {
            if row[i] == 0 {
                i += 1;
                continue;
            }
            if row[i] != 255 {
                binary = false;
                return;
            }
            let start = i;
            while i < row.len() && row[i] == 255 {
                i += 1
            }
            spans.push(Span {
                x: (x + start) as u32,
                y: y as u32,
                len: (i - start) as u32,
            });
        }
    });
    if !binary || spans.is_empty() {
        return None;
    }
    Some(Span::merged(spans).into())
}

pub(in crate::document) fn finish_edit(
    layer: &mut LiveLayer,
    rec: &StrokeTileRecorder,
    mut capture: Capture,
    selection: Option<&[u8]>,
) {
    if layer.is_group || layer.scene_3d.is_some() || layer.text.is_some() {
        return;
    }
    let brush = capture.take_stroke().and_then(|mut stroke| {
        if let Some(selection) = selection {
            stroke.mask = Some(binary_mask(rec, selection)?);
        }
        Some(stroke)
    });
    if rec.before_source.is_none() && rec.before_overflow.is_none() && brush.is_none() {
        layer.transform_source = None;
        return;
    }
    let mut changes = Vec::new();
    let mut fill_from = capture.flood_from;
    let mut changed = false;
    visit_rows(rec, |x, y, old| {
        if brush.is_some() && changed {
            return;
        }
        let offset = y * rec.width as usize + x;
        let after = &layer.pixels[offset..offset + old.len()];
        if after == old {
            return;
        }
        changed = true;
        if brush.is_some() {
            return;
        }
        let mut i = 0;
        while i < old.len() {
            if after[i] == old[i] {
                i += 1;
                continue;
            }
            let start = i;
            while i < old.len() && after[i] != old[i] {
                i += 1;
            }
            fill_from = fill_from.filter(|before| old[start..i].iter().all(|c| c == before));
            changes.push(Run {
                x: (x + start) as _,
                y: y as _,
                pixels: after[start..i].to_vec(),
            });
        }
    });
    if !changed {
        layer.transform_source = rec.before_source.clone();
        layer.overflow = rec.before_overflow.clone();
        return;
    }
    let mut scene = Painting::before_edit(layer, rec);
    let mark = if let Some(stroke) = brush {
        Mark::Brush(stroke)
    } else if let Some(fill) = fill_from.and_then(|before| Fill::from_runs(before, &changes)) {
        Mark::Fill(fill)
    } else {
        Mark::Replace(changes)
    };
    scene.push(mark, rec.width, rec.height);
    layer.transform_source = Some(scene.into_source());
}

impl LiveDocument {
    // Autosave can run between pointer packets. Pair the current pixels
    // with a snapshot of the pending stroke, leaving its live recorder and
    // undo boundary intact. Never store a presentation-only brush tail.
    pub(in crate::document) fn pending_ink_snapshot(&self) -> Option<LiveLayer> {
        let preview = self.brush_preview.as_ref();
        let rec = preview
            .map(|p| &p.base)
            .or(self.tile_undo_recorder.as_ref())?;
        let layer = &self.layers[self.layer_index(&rec.layer_id)?];
        if layer.is_group || layer.scene_3d.is_some() || layer.text.is_some() {
            return None;
        }
        let mut copy = layer.clone();
        if let Some(preview) = preview.filter(|p| !p.restore.is_empty()) {
            let mut target = BrushTarget::from(copy.pixels_mut().as_mut_slice());
            for tile in &preview.restore {
                restore_brush_tile(&mut target, self.width as usize, tile);
            }
        }
        if rec.tiles.is_empty() {
            copy.transform_source = rec.before_source.clone();
        } else {
            finish_edit(
                &mut copy,
                rec,
                rec.capture.clone(),
                self.selection_mask.as_deref().map(Vec::as_slice),
            );
        }
        Some(copy)
    }
}

impl Stroke {
    // The stroke is immutable. Classify it only once on capture or load.
    // A drag can now cull a whole off-page stroke without reading its tips.
    pub(super) fn new(
        s: Style,
        tips: Vec<Tip>,
        curves: Vec<Centerline>,
        mask: Option<Arc<[Span]>>,
    ) -> Self {
        let mut bounds = Rect2D {
            left: f64::INFINITY,
            top: f64::INFINITY,
            right: f64::NEG_INFINITY,
            bottom: f64::NEG_INFINITY,
        };
        let mut plain = s.aa == 0
            && (s.wash && !s.pixel || (s.color >> 24 == 255 || s.erase) && s.opacity == 1.)
            && s.blend == 0
            && s.hfade == 1.
            && s.vfade == 1.
            && (s.shape == 0 || s.pixel && s.shape == 2);
        for tip in &tips {
            let radius = tip.radius as f64;
            let r = radius * 1.5 + 2.;
            bounds = union(
                bounds,
                Rect2D::from_ltwh(tip.x as f64 - r, tip.y as f64 - r, r * 2., r * 2.),
            );
            plain &= tip.opacity == 1.
                && tip.flow == 1.
                && tip.ratio == 1.
                && tip.softness == 1.
                // Reflections can turn a square by 180°. A dot smaller
                // than a grid cell has the same footprint at any angle.
                && (s.shape != 2
                    || tip.radius <= 0.5
                    || (2. * tip.angle).sin().abs() < 1e-6);
        }
        for curve in &curves {
            let r = curve.radii[0].max(curve.radii[1]) as f64 * 1.5 + 2.;
            for point in curve.points {
                bounds = union(
                    bounds,
                    Rect2D::from_ltwh(point.x - r, point.y - r, 2. * r, 2. * r),
                );
            }
        }
        let linear_pixel_path = s.pixel
            && s.shape == 2
            && curves.iter().all(|c| {
                c.points[0].distance(c.points[3]) < 65536.
                    && c.points[1].distance(c.points[0].lerp(c.points[3], 1. / 3.)) < 1e-8
                    && c.points[2].distance(c.points[0].lerp(c.points[3], 2. / 3.)) < 1e-8
            });
        let axis = if plain {
            gaps::AxisRun::detect(s, &tips)
        } else {
            None
        };
        Self {
            style: s,
            tips,
            curves,
            mask,
            bounds,
            plain,
            axis,
            linear_pixel_path,
        }
    }

    fn draw(&self, target: &mut Target<'_>, m: Affine2D, page: Rect2D, breaks: &gaps::Breaks) {
        let bounds = self.bounds;
        let (l, t, r, b) = target.rect;
        let box_px = map_rect(m, bounds);
        if box_px.right + 2. < l as f64
            || box_px.bottom + 2. < t as f64
            || box_px.left - 2. > r as f64
            || box_px.top - 2. > b as f64
        {
            return;
        }
        let Some(inv) = m.try_invert() else { return };
        // Preserve the cut at the edge of the page on which the stroke
        // was painted. A later transform is never itself a permanent cut.
        let clip = breaks.clip(self, page, inv);
        target.page = (self.mask.is_some()
            || bounds.left < clip.left
            || bounds.top < clip.top
            || bounds.right > clip.right
            || bounds.bottom > clip.bottom)
            .then(|| Page {
                inverse: inv,
                mask: self.mask.clone(),
                bounds: clip,
            });
        // An earlier batch can land exactly on its original grid even
        // though the newest drawing has undergone a free rotation. In this
        // case the original dab sequence has the exact coverage, including
        // pressure tapers. Sweeping the curve would subtly thicken them.
        if self.plain && (self.style.pixel || grid_map(m).is_none()) {
            self.hard(target, m, inv, box_px);
        } else {
            self.draw_dabs(target, m);
        }
        target.page = None;
    }

    fn hard(&self, target: &mut Target<'_>, m: Affine2D, inv: Affine2D, bounds: Rect2D) {
        let s = self.style;
        let color = if s.erase { 0 } else { s.color };
        if self.on_pixel_grid(m) {
            self.pixel_path(target, m, color);
            return;
        }
        let alpha = if s.erase { 255 } else { s.color >> 24 };
        let alpha = (alpha as f32 * s.opacity + 0.5) as u32;
        if alpha == 255 {
            self.cover(target.rect, m, inv, |x, y| target.ink(x, y, color));
            return;
        }
        // An opaque hard tip in Wash mode has binary coverage even with
        // translucent ink. Composite once for the union of the swept tips,
        // including self-intersections. Only one bit per sample is needed.
        let (l, t, r, b) = target.rect;
        let x0 = l.max((bounds.left - 2.).floor() as u32);
        let y0 = t.max((bounds.top - 2.).floor() as u32);
        let x1 = r.min((bounds.right + 2.).ceil() as u32);
        let y1 = b.min((bounds.bottom + 2.).ceil() as u32);
        if alpha == 0 || x0 >= x1 || y0 >= y1 {
            return;
        }
        let w = (x1 - x0) as usize;
        let mut seen = vec![0u64; (w * (y1 - y0) as usize).div_ceil(64)];
        let src = (alpha << 24) | (color & 0xff_ffff);
        self.cover((x0, y0, x1, y1), m, inv, |x, y| {
            let i = (y - y0 as usize) * w + x - x0 as usize;
            let bit = 1u64 << (i % 64);
            if seen[i / 64] & bit != 0 {
                return;
            }
            seen[i / 64] |= bit;
            let dst = target.pixels[y * target.w + x];
            let c = if s.erase {
                let a = div_255_round((dst >> 24) * (255 - alpha));
                if a == 0 {
                    0
                } else {
                    (a << 24) | (dst & 0xff_ffff)
                }
            } else {
                blend_normal_fast_argb(dst, src)
            };
            target.ink(x, y, c);
        });
    }

    fn cover(
        &self,
        rect: (u32, u32, u32, u32),
        m: Affine2D,
        inv: Affine2D,
        mut emit: impl FnMut(usize, usize),
    ) {
        let sx = m.a.hypot(m.c);
        let sy = m.b.hypot(m.d);
        let scale = sx.max(sy);
        let mut paint = |a: Point2, b: Point2, r0: f64, r1: f64| {
            let p = m.transform_point(a);
            let q = m.transform_point(b);
            let square = self.style.shape == 2;
            let (r0, r1) = if square {
                (pixel::half_side(r0 as f32), pixel::half_side(r1 as f32))
            } else {
                (r0, r1)
            };
            let radius = r0.max(r1);
            if radius * scale <= 0.65 {
                Target::walk_line(rect, p, q, (false, false), &mut emit);
                return;
            }
            // Minimise |x - (a+t(b-a))|² - r(t)² in source coordinates.
            // With a nonuniform scale this is the swept ellipse, without
            // changing the pressure profile or resampling the bitmap.
            let pad = if square {
                radius * std::f64::consts::SQRT_2
            } else {
                radius
            };
            let (l, t, r, bottom) = rect;
            let x0 = l.max((p.x.min(q.x) - pad * sx).floor() as u32);
            let y0 = t.max((p.y.min(q.y) - pad * sy).floor() as u32);
            let x1 = r.min((p.x.max(q.x) + pad * sx).ceil() as u32);
            let y1 = bottom.min((p.y.max(q.y) + pad * sy).ceil() as u32);
            if x0 >= x1 || y0 >= y1 {
                return;
            }
            let d = b.sub(a);
            let dr = r1 - r0;
            let denom = d.length_squared() - dr * dr;
            for y in y0..y1 {
                let v = inv
                    .transform_point(Point2::new(x0 as f64 + 0.5, y as f64 + 0.5))
                    .sub(a);
                for x in x0..x1 {
                    let rx = v.x + inv.a * (x - x0) as f64;
                    let ry = v.y + inv.b * (x - x0) as f64;
                    if square {
                        if pixel::in_swept_square(rx, ry, d, r0, dr) {
                            emit(x as usize, y as usize);
                        }
                        continue;
                    }
                    let t = if denom > 1e-12 {
                        ((rx * d.x + ry * d.y + r0 * dr) / denom).clamp(0., 1.)
                    } else if dr > 0. {
                        1.
                    } else {
                        0.
                    };
                    let u = rx - t * d.x;
                    let v = ry - t * d.y;
                    let r = r0 + t * dr;
                    if u * u + v * v < r * r {
                        emit(x as usize, y as usize);
                    }
                }
            }
        };
        if self.style.connect && !self.curves.is_empty() {
            for c in &self.curves {
                let [a, u, v, b] = c.points;
                let [r0, r1] = c.radii;
                let [d0, d1] = c.derivatives;
                let extent = (a.distance(u) + u.distance(v) + v.distance(b)) * scale;
                let step = (r0.min(r1) as f64 * scale * 0.6).clamp(1.25, 4.);
                let steps = (extent / step).ceil().clamp(1., 4096.) as usize;
                let (mut last, mut radius) = (a, r0);
                for k in 1..=steps {
                    let f = k as f64 / steps as f64;
                    let next = crate::core_state::cubic_bezier_point(a, u, v, b, f);
                    let nr =
                        crate::core_state::eval_cubic_hermite_radius(r0, r1, d0, d1, 1., f as f32);
                    paint(last, next, radius as f64, nr as f64);
                    last = next;
                    radius = nr;
                }
            }
        } else {
            let mut previous: Option<(Point2, f64)> = None;
            for tip in &self.tips {
                let point = Point2::new(tip.x as _, tip.y as _);
                let radius = tip.radius as f64;
                let (prev, r) = previous
                    .filter(|(p, r)| {
                        self.style.connect && point.distance(*p) <= (radius + *r).max(1.5)
                    })
                    .unwrap_or((point, radius));
                paint(prev, point, r, radius);
                previous = Some((point, radius));
            }
        }
    }
}

impl Tip {
    fn transform(&self, m: Affine2D, s: Style) -> BrushDab {
        let pos = m.transform_point(Point2::new(self.x as f64, self.y as f64));
        let (sin, cos) = (self.angle as f64).sin_cos();
        let x = m.a * cos + m.c * sin;
        let y = m.b * cos + m.d * sin;
        let u = (m.c * cos - m.a * sin) * self.ratio as f64;
        let v = (m.d * cos - m.b * sin) * self.ratio as f64;
        // Principal axes of the transformed tip. Preserve the local angle
        // when it is round, or when the brush has a directional shape.
        let xx = x * x + u * u;
        let yy = y * y + v * v;
        let xy = x * y + u * v;
        let diff = (xx - yy).hypot(2. * xy);
        let (major, minor, angle) = if diff > 1e-9 && s.shape == 0 {
            (
                ((xx + yy + diff) * 0.5).sqrt(),
                ((xx + yy - diff) * 0.5).max(0.).sqrt(),
                (2. * xy).atan2(xx - yy) * 0.5,
            )
        } else {
            (x.hypot(y), u.hypot(v), y.atan2(x))
        };
        let (rot_sin, rot_cos) = (angle as f32).sin_cos();
        BrushDab {
            x: pos.x as f32,
            y: pos.y as f32,
            diameter: 2. * self.radius * major as f32,
            ratio: (minor / major) as f32,
            rot_sin,
            rot_cos,
            opacity: self.opacity,
            flow: self.flow,
            softness: self.softness,
            hfade: s.hfade,
            vfade: s.vfade,
            spikes: 2,
            density: 1.,
            randomness: 0.,
            seed: 0,
        }
    }
}

impl Mark {
    pub(super) fn valid(&self, w: u32, h: u32) -> bool {
        match self {
            Self::Brush(stroke) => {
                !stroke.tips.is_empty()
                    && stroke.style.valid()
                    && stroke.mask.as_deref().is_none_or(|spans| {
                        !spans.is_empty()
                            && spans.is_sorted_by_key(|s| (s.y, s.x))
                            && spans
                                .iter()
                                .all(|s| s.y < h && s.x < w && s.len > 0 && s.len <= w - s.x)
                    })
                    && stroke.tips.iter().all(|tip| tip.valid())
                    && stroke.curves.iter().all(|curve| {
                        curve
                            .points
                            .iter()
                            .all(|p| p.x.abs() <= 1e9 && p.y.abs() <= 1e9)
                            && curve.radii.iter().all(|r| (0.0..=1e6).contains(r))
                            && curve.derivatives.iter().all(|v| v.is_finite())
                    })
            }
            Self::Fill(fill) => fill.valid(w, h),
            Self::Selection(op) => op.valid(w, h),
            Self::Page(image) => {
                image.x == 0 && image.y == 0 && image.w == w as usize && image.h == h as usize
            }
            Self::Replace(runs) => {
                !runs.is_empty()
                    && runs.iter().all(|r| {
                        r.x < w
                            && r.y < h
                            && !r.pixels.is_empty()
                            && r.pixels.len() <= (w - r.x) as usize
                    })
            }
        }
    }
}

// Selection fills and deletes use a full history snapshot instead of the
// brush tile recorder. Store the affected area, including transparent
// pixels, so redrawing a slightly shifted contour cannot undo a cut.
impl LiveLayer {
    pub(in crate::document) fn retain_filtered_page(
        &mut self,
        source: &TransformSource,
        mask: Option<&[u8]>,
        w: u32,
        h: u32,
    ) {
        if let Some(mask) = mask {
            self.retain_masked_edit(source, mask, w, h);
        } else if source.bounds().is_some_and(|r| outside(r, w, h))
            || source.painting.as_ref().is_some_and(|p| p.hidden.is_some())
        {
            // A destructive filter changes only the visible page. Its
            // output must not discard the rest of the original drawing.
            let mut scene = Painting::from_source(source, w, h);
            scene.push(
                Mark::Page(Raster::canvas(Arc::clone(&self.pixels), w, h)),
                w,
                h,
            );
            self.transform_source = Some(scene.into_source());
        }
    }

    pub(in crate::document) fn retain_masked_edit(
        &mut self,
        source: &TransformSource,
        mask: &[u8],
        w: u32,
        h: u32,
    ) {
        let mut scene = Painting::from_source(source, w, h);
        let mut runs = Vec::new();
        for (y, (row, mask)) in self
            .pixels
            .chunks_exact(w as usize)
            .zip(mask.chunks_exact(w as usize))
            .enumerate()
        {
            let mut x = 0;
            while x < row.len() {
                if mask[x] == 0 {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < row.len() && mask[x] != 0 {
                    x += 1;
                }
                runs.push(Run {
                    x: start as _,
                    y: y as _,
                    pixels: row[start..x].to_vec(),
                });
            }
        }
        if runs.is_empty() {
            self.transform_source = Some(Arc::new(source.clone()));
            return;
        }
        scene.push(Mark::Replace(runs), w, h);
        self.transform_source = Some(scene.into_source());
    }
}

// A long diagonal can touch very little of its bounding box. Rasterize
// only occupied horizontal strips and borrow the underlying colour rows
// for Wash. Temporary coverage never needs a second full-size layer.
struct WashStrip<'a> {
    base: &'a [u32],
    stride: usize,
    width: usize,
    height: usize,
    alpha: &'a mut [u16],
    opacity: f32,
}

impl BrushWashTileStore for WashStrip<'_> {
    fn tile_size(&self) -> u32 {
        self.width.max(self.height) as u32
    }
    fn average_opacity_mut(&mut self) -> &mut f32 {
        &mut self.opacity
    }
    fn tile_row_alpha16_mut(&mut self, tx: u32, ty: u32, y: usize) -> Option<(&[u32], &mut [u16])> {
        if tx != 0 || ty != 0 || y >= self.height {
            return None;
        }
        Some((
            &self.base[y * self.stride..y * self.stride + self.width],
            &mut self.alpha[y * self.width..(y + 1) * self.width],
        ))
    }
}

impl Stroke {
    fn draw_dabs(&self, target: &mut Target<'_>, m: Affine2D) {
        const STRIP: usize = 128;
        let s = self.style;
        let dabs = if self.on_pixel_grid(m) {
            self.pixel_dabs(m)
        } else {
            self.tips.iter().map(|tip| tip.transform(m, s)).collect()
        };
        let extras = BrushRenderExtras {
            blend_mode: s.blend,
            ..BrushRenderExtras::default()
        };
        let radius = |d: &BrushDab| {
            if s.shape == 0 {
                d.diameter * 0.5 + 4.
            } else {
                d.diameter + 4.
            }
        };
        let (left, top, right, bottom) = target.rect;
        let (mut y0, mut y1) = (bottom, top);
        for d in &dabs {
            y0 = y0.min((d.y - radius(d)).floor() as u32);
            y1 = y1.max((d.y + radius(d)).ceil() as u32);
        }
        let mut patch = Vec::new();
        let mut alpha = Vec::new();
        let mut local = Vec::new();
        let variable_opacity = s.wash && dabs.iter().any(|d| d.opacity != 1.);
        for start in (y0.max(top) as usize..y1.min(bottom) as usize).step_by(STRIP) {
            let end = (start + STRIP).min(y1.min(bottom) as usize);
            let (mut a, mut b) = (right, left);
            local.clear();
            for &d in &dabs {
                let r = radius(&d);
                let touches = d.y + r >= start as f32 && d.y - r < end as f32;
                if touches {
                    a = a.min((d.x - r).floor() as u32);
                    b = b.max((d.x + r).ceil() as u32);
                }
                // The running-opacity state depends on the complete dab
                // sequence, including off-strip dabs, when opacity varies.
                if touches || variable_opacity {
                    local.push(d);
                }
            }
            let (x0, x1) = (a.max(left) as usize, b.min(right) as usize);
            if x0 >= x1 {
                continue;
            }
            for d in &mut local {
                d.x -= x0 as f32;
                d.y -= start as f32;
            }
            let (w, h) = (x1 - x0, end - start);
            patch.clear();
            patch.reserve(w * h);
            for y in start..end {
                patch.extend_from_slice(&target.pixels[y * target.w + x0..y * target.w + x1]);
            }
            if s.wash {
                alpha.clear();
                alpha.resize(w * h, 0u16);
                let mut wash = WashStrip {
                    base: &target.pixels[start * target.w + x0..],
                    stride: target.w,
                    width: w,
                    height: h,
                    alpha: &mut alpha,
                    opacity: 0.,
                };
                cpu_brush_draw_dabs_wash_ex(
                    patch.as_mut_slice(),
                    w as u32,
                    h as u32,
                    &local,
                    s.color,
                    s.opacity,
                    s.shape,
                    s.aa,
                    s.erase,
                    s.creamy,
                    None,
                    None,
                    false,
                    0.,
                    0.,
                    0.,
                    0.,
                    0,
                    None,
                    &extras,
                    &mut wash,
                );
            } else {
                cpu_brush_draw_dabs_buildup_ex(
                    patch.as_mut_slice(),
                    w as u32,
                    h as u32,
                    &local,
                    s.color,
                    s.opacity,
                    s.shape,
                    s.aa,
                    s.erase,
                    None,
                    None,
                    false,
                    0.,
                    0.,
                    0.,
                    0.,
                    0,
                    None,
                    &extras,
                );
            }
            for (y, row) in (start..end).zip(patch.chunks_exact(w)) {
                let dst = &mut target.pixels[y * target.w + x0..y * target.w + x1];
                if let Some(page) = &target.page {
                    for (x, (v, &p)) in (x0..x1).zip(dst.iter_mut().zip(row)) {
                        if page.contains(x, y) {
                            *v = p;
                        }
                    }
                } else {
                    dst.copy_from_slice(row);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
