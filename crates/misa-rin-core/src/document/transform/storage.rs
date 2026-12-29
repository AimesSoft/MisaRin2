//! XFRM v1. The regular .rin bitmap is always a view of the current
//! layer. This optional record holds its earlier source raster(s) and
//! ordered marks. Transforms and bounds use binary f64 so saving never
//! nudges a line across a pixel centre. All counts are big endian.
use super::edits::{Fill, Run, Span};
use super::ink::{Batch, Centerline, Mark, Stroke, Style, Tip};
use super::*;

#[derive(Default)]
struct Writer(Vec<u8>);
impl Writer {
    fn count(&mut self, n: usize) {
        self.0.extend_from_slice(&(n as u32).to_be_bytes());
    }
    fn numbers(&mut self, values: &[f64]) {
        for v in values {
            self.0.extend_from_slice(&v.to_be_bytes());
        }
    }
    fn matrix(&mut self, m: Affine2D) {
        self.numbers(&[m.a, m.b, m.c, m.d, m.tx, m.ty]);
    }
    fn rect(&mut self, b: Rect2D) {
        self.numbers(&[b.left, b.top, b.right, b.bottom]);
    }
    fn raster(&mut self, r: &Raster) {
        self.count(r.w);
        self.count(r.h);
        self.0.extend_from_slice(&r.x.to_be_bytes());
        self.0.extend_from_slice(&r.y.to_be_bytes());
        self.0.reserve(r.pixels.len() * 4);
        for px in r.pixels.iter() {
            self.0.extend_from_slice(&px.to_be_bytes());
        }
    }
    fn option<T>(&mut self, value: Option<T>, write: impl FnOnce(&mut Self, T)) {
        self.0.push(value.is_some() as u8);
        if let Some(v) = value {
            write(self, v);
        }
    }
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(data)
    }
    fn count(&mut self) -> Option<usize> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn flag(&mut self) -> Option<bool> {
        match self.take(1)?[0] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
    fn num(&mut self) -> Option<f64> {
        let value = f64::from_be_bytes(self.take(8)?.try_into().ok()?);
        (value.is_finite() && value.abs() < 1e12).then_some(value)
    }
    fn matrix(&mut self) -> Option<Affine2D> {
        let m = Affine2D {
            a: self.num()?,
            b: self.num()?,
            c: self.num()?,
            d: self.num()?,
            tx: self.num()?,
            ty: self.num()?,
        };
        m.try_invert()?;
        Some(m)
    }
    fn rect(&mut self) -> Option<Rect2D> {
        let rect = Rect2D {
            left: self.num()?,
            top: self.num()?,
            right: self.num()?,
            bottom: self.num()?,
        };
        (rect.width() > 0. && rect.height() > 0.).then_some(rect)
    }
    fn raster(&mut self) -> Option<Raster> {
        let (w, h) = (self.count()?, self.count()?);
        if w == 0 || h == 0 || w > 16000 || h > 16000 {
            return None;
        }
        let x = i32::from_be_bytes(self.take(4)?.try_into().ok()?);
        let y = i32::from_be_bytes(self.take(4)?.try_into().ok()?);
        let raw = self.take(w.checked_mul(h)?.checked_mul(4)?)?;
        let pixels = raw
            .chunks_exact(4)
            .map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]))
            .collect();
        Some(Raster {
            pixels: Arc::new(pixels),
            w,
            h,
            x,
            y,
        })
    }
}

impl TransformSource {
    pub(in crate::document) fn from_layer_data(
        layer: &CanvasLayerData,
        w: u32,
        h: u32,
    ) -> Option<Arc<Self>> {
        if let Some(bytes) = layer.transform_source.as_deref() {
            return Self::decode(bytes, w, h).map(Arc::new);
        }
        let bitmap = layer.bitmap.as_deref()?;
        Self::from_positioned_bitmap(
            || rgba_to_argb(bitmap),
            (layer.bitmap_width?, layer.bitmap_height?),
            (
                layer.bitmap_left.unwrap_or(0),
                layer.bitmap_top.unwrap_or(0),
            ),
            (w, h),
        )
    }

    pub(in crate::document) fn encode(&self, w: u32, h: u32) -> Vec<u8> {
        let mut out = Writer::default();
        out.count(w as usize);
        out.count(h as usize);
        out.matrix(self.pose);
        out.option(self.frame.as_ref(), |out, frame| {
            out.rect(frame.bounds);
            out.0.push(frame.clipped as u8);
            out.raster(&frame.raster);
        });
        out.option(self.painting.as_ref(), |out, scene| {
            out.option(scene.hidden, Writer::rect);
            out.option(scene.base.as_ref(), |out, (bitmap, pose)| {
                out.matrix(*pose);
                out.raster(bitmap);
            });
            out.count(scene.batches.len());
            for batch in &scene.batches {
                out.matrix(batch.matrix);
                out.count(batch.width as usize);
                out.count(batch.height as usize);
                out.count(batch.marks.len());
                for mark in batch.marks.iter() {
                    out.mark(mark);
                }
            }
        });
        out.0
    }

    pub(in crate::document) fn decode(bytes: &[u8], w: u32, h: u32) -> Option<Self> {
        let mut input = Reader(bytes);
        if input.count()? != w as usize || input.count()? != h as usize {
            return None;
        }
        let pose = input.matrix()?;
        let frame = if input.flag()? {
            Some(Arc::new(Frame {
                bounds: input.rect()?,
                clipped: input.flag()?,
                raster: input.raster()?,
            }))
        } else {
            None
        };
        let painting = if input.flag()? {
            let hidden = if input.flag()? {
                Some(input.rect()?)
            } else {
                None
            };
            let base = if input.flag()? {
                let origin = input.matrix()?;
                Some((input.raster()?, origin))
            } else {
                None
            };
            let mut batches = Vec::new();
            let count = input.count()?;
            if count == 0 || count > input.0.len() / 60 {
                return None;
            }
            for _ in 0..count {
                let matrix = input.matrix()?;
                let (width, height) = (input.count()? as u32, input.count()? as u32);
                if width == 0 || height == 0 || width > 16000 || height > 16000 {
                    return None;
                }
                let n = input.count()?;
                if !(1..=64).contains(&n) {
                    return None;
                }
                let mut marks = Vec::with_capacity(n);
                for _ in 0..n {
                    let mark = input.mark()?;
                    if !mark.valid(width, height) {
                        return None;
                    }
                    marks.push(Arc::new(mark));
                }
                batches.push(Batch {
                    matrix,
                    width,
                    height,
                    marks: Arc::new(marks),
                });
            }
            Some(Arc::new(Painting {
                base,
                batches,
                hidden,
            }))
        } else {
            None
        };
        if !input.0.is_empty()
            || (frame.is_none() && (painting.is_none() || pose != Affine2D::IDENTITY))
            || (frame.as_ref().is_some_and(|f| f.clipped) && painting.is_none())
        {
            return None;
        }
        if let Some(f) = &frame {
            validate_placement(pose, f.bounds).ok()?;
        }
        Some(Self {
            pose,
            frame,
            painting,
            active_selection: None,
        })
    }
}

// The enclosing XFRM record is versioned. Keep floats in their original
// binary representation, including the pressure derivatives at a join.
// Most tips need only three f32s (the remaining fields are constants).
const STROKE: u8 = 1;
const REPLACE: u8 = 2;
const FILL: u8 = 3;
const PAGE: u8 = 4;
const SELECTION: u8 = 5;
// A cropped piece is already separate from its backdrop. Its source cut
// is stored independently and must not be repeated at its new position.
const FLOATING: u8 = 6;

impl Writer {
    fn word(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes())
    }
    fn floats(&mut self, values: &[f32]) {
        for value in values {
            self.word(value.to_bits());
        }
    }
    fn spans(&mut self, spans: &[Span]) {
        self.count(spans.len());
        for s in spans {
            self.word(s.x);
            self.word(s.y);
            self.word(s.len);
        }
    }

    fn mark(&mut self, mark: &Mark) {
        match mark {
            Mark::Brush(stroke) => {
                self.0.push(STROKE);
                let s = stroke.style;
                self.word(s.color);
                self.word(s.shape);
                self.word(s.aa);
                let simple = stroke.tips.iter().all(|d| {
                    d.opacity == 1.
                        && d.flow == 1.
                        && d.ratio == 1.
                        && d.angle == 0.
                        && d.softness == 1.
                });
                let flags = [
                    s.pixel,
                    s.erase,
                    s.wash,
                    s.creamy,
                    s.connect,
                    simple,
                    stroke.mask.is_some(),
                ]
                .into_iter()
                .enumerate()
                .fold(0u8, |bits, (k, v)| bits | ((v as u8) << k));
                self.0.extend([flags, s.blend]);
                self.floats(&[s.opacity, s.hfade, s.vfade, s.spacing]);
                self.count(stroke.tips.len());
                for d in &stroke.tips {
                    self.floats(&[d.x, d.y, d.radius]);
                    if !simple {
                        self.floats(&[d.opacity, d.flow, d.ratio, d.angle, d.softness]);
                    }
                }
                self.count(stroke.curves.len());
                for c in &stroke.curves {
                    for p in c.points {
                        self.numbers(&[p.x, p.y]);
                    }
                    self.floats(&c.radii);
                    self.floats(&c.derivatives);
                }
                if let Some(spans) = &stroke.mask {
                    self.spans(spans);
                }
            }
            Mark::Replace(runs) => {
                self.0.push(REPLACE);
                self.count(runs.len());
                for run in runs {
                    self.word(run.x);
                    self.word(run.y);
                    self.count(run.pixels.len());
                    for &color in &run.pixels {
                        self.word(color)
                    }
                }
            }
            Mark::Selection(op) => {
                self.0.push(if op.fragment.floating {
                    FLOATING
                } else {
                    SELECTION
                });
                self.matrix(op.matrix);
                self.raster(&op.fragment.image);
                self.0.extend_from_slice(&op.fragment.mask);
                self.0.push((!op.fragment.snap.is_empty()) as u8);
                self.0.extend_from_slice(&op.fragment.snap);
            }
            Mark::Page(image) => {
                self.0.push(PAGE);
                self.raster(image);
            }
            Mark::Fill(fill) => {
                self.0.push(FILL);
                self.word(fill.from);
                self.word(fill.to);
                self.spans(&fill.spans);
            }
        }
    }
}

impl Reader<'_> {
    fn word(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    fn float(&mut self) -> Option<f32> {
        let v = f32::from_bits(self.word()?);
        v.is_finite().then_some(v)
    }
    fn list<T>(
        &mut self,
        min_bytes: usize,
        mut read: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let n = self.count()?;
        if n > self.0.len() / min_bytes {
            return None;
        }
        let mut values = Vec::new();
        values.try_reserve(n).ok()?;
        for _ in 0..n {
            values.push(read(self)?);
        }
        Some(values)
    }
    fn spans(&mut self) -> Option<Vec<Span>> {
        self.list(12, |r| {
            Some(Span {
                x: r.word()?,
                y: r.word()?,
                len: r.word()?,
            })
        })
    }

    fn mark(&mut self) -> Option<Mark> {
        match self.take(1)?[0] {
            STROKE => {
                let (color, shape, aa) = (self.word()?, self.word()?, self.word()?);
                let flags = self.take(1)?[0];
                if flags & 0x80 != 0 {
                    return None;
                }
                let style = Style {
                    color,
                    shape,
                    aa,
                    pixel: flags & 1 != 0,
                    erase: flags & 2 != 0,
                    wash: flags & 4 != 0,
                    creamy: flags & 8 != 0,
                    connect: flags & 16 != 0,
                    blend: self.take(1)?[0],
                    opacity: self.float()?,
                    hfade: self.float()?,
                    vfade: self.float()?,
                    spacing: self.float()?,
                };
                let simple = flags & 32 != 0;
                let tips = self.list(if simple { 12 } else { 32 }, |r| {
                    let mut tip = Tip {
                        x: r.float()?,
                        y: r.float()?,
                        radius: r.float()?,
                        opacity: 1.,
                        flow: 1.,
                        ratio: 1.,
                        angle: 0.,
                        softness: 1.,
                    };
                    if !simple {
                        tip.opacity = r.float()?;
                        tip.flow = r.float()?;
                        tip.ratio = r.float()?;
                        tip.angle = r.float()?;
                        tip.softness = r.float()?;
                    }
                    Some(tip)
                })?;
                let curves = self.list(80, |r| {
                    let mut points = [Point2::new(0., 0.); 4];
                    for p in &mut points {
                        *p = Point2::new(r.num()?, r.num()?);
                    }
                    Some(Centerline {
                        points,
                        radii: [r.float()?, r.float()?],
                        derivatives: [r.float()?, r.float()?],
                    })
                })?;
                let mask = if flags & 64 != 0 {
                    Some(self.spans()?.into())
                } else {
                    None
                };
                Some(Mark::Brush(Stroke::new(style, tips, curves, mask)))
            }
            tag @ (SELECTION | FLOATING) => {
                let matrix = self.matrix()?;
                let image = self.raster()?;
                let mask = self.take(image.w.checked_mul(image.h)?)?.to_vec();
                let mut fragment = selection::Fragment::new(image, Arc::new(mask));
                fragment.floating = tag == FLOATING;
                if self.flag()? {
                    fragment.snap = self.take(fragment.snap_len())?.to_vec();
                }
                Some(Mark::Selection(selection::Placement {
                    fragment: Arc::new(fragment),
                    matrix,
                }))
            }
            PAGE => Some(Mark::Page(self.raster()?)),
            REPLACE => Some(Mark::Replace(self.list(16, |r| {
                Some(Run {
                    x: r.word()?,
                    y: r.word()?,
                    pixels: r.list(4, Self::word)?,
                })
            })?)),
            FILL => Some(Mark::Fill(Fill {
                from: self.word()?,
                to: self.word()?,
                spans: self.spans()?,
            })),
            _ => None,
        }
    }
}
