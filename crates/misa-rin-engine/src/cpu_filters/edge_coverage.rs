//! Pencil coverage reconstruction for flat-colour cel art (edge softening 1–9).
//!
//! Estimate how much of a boundary pixel belongs to the other side. Geometry
//! uses colour equality, not luminance, so an alpha step and two opaque inks
//! can use the same estimator. All reads are from the unmodified raster.
use super::Antialias;
use std::sync::{Arc, OnceLock};
mod coefficients;

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

mod footprint;
mod geometry;
mod guide;
mod hairline;
mod profiles;
mod shoulder;
mod statistics;
mod wide;
use geometry::{describe, Features, AXES};

#[inline]
fn visible(c: u32) -> u32 {
    if c >> 24 == 0 {
        0
    } else {
        c
    }
}

#[derive(Clone, Copy)]
struct Raster<'a> {
    pixels: &'a [u32],
    width: usize,
    height: usize,
    paper: Option<u32>,
    backdrop: Option<u32>,
    ramp_end: Option<u32>,
    line_art: f32,
    expanded: f32,
    scanned: f32,
}

impl Raster<'_> {
    #[inline]
    fn pigment(self, c: u32) -> u32 {
        if self.backdrop == Some(c) {
            0
        } else {
            visible(c)
        }
    }

    // Keep ink coverage separate until the last step at every strength.
    // This is the same operation as flattening the finished layer onto paper.
    #[inline]
    fn resolve(self, p: u32) -> u32 {
        let Some(bg) = self.backdrop else {
            return p;
        };
        let alpha = p >> 24;
        if alpha == 255 {
            return p;
        }
        let channel = |bit: u32| {
            (((p >> bit) & 255) * alpha + ((bg >> bit) & 255) * (255 - alpha) + 127) / 255
        };
        0xff00_0000 | (channel(16) << 16) | (channel(8) << 8) | channel(0)
    }

    fn blend<const N: usize>(self, colors: [u32; N], weights: [u32; N], scale: u32) -> u32 {
        let color = composite(colors.map(|p| self.pigment(p)), weights, scale);
        // Keep zero coverage identical to untouched paper. A rounded-away
        // contribution must not enable a new pair in the footprint.
        if color == 0 {
            self.backdrop.unwrap_or(0)
        } else {
            color
        }
    }

    fn mix(self, a: u32, b: u32, t: u32) -> u32 {
        self.blend([a, b], [255 - t, t], 255)
    }

    #[inline]
    fn at(self, x: usize, y: usize, dx: i32, dy: i32) -> u32 {
        let x = (x as isize + dx as isize).clamp(0, self.width as isize - 1) as usize;
        let y = (y as isize + dy as isize).clamp(0, self.height as isize - 1) as usize;
        visible(self.pixels[y * self.width + x])
    }

    fn pixel<const TWO_COLORS: bool>(self, x: usize, y: usize) -> u32 {
        self.estimate::<TWO_COLORS>(x, y, |a, b| self.at(x, y, a, b))
    }

    fn estimate<const TWO_COLORS: bool>(
        self,
        x: usize,
        y: usize,
        sample: impl Fn(i32, i32) -> u32,
    ) -> u32 {
        let raw = self.pixels[y * self.width + x];
        let center = visible(raw);
        let face = if !TWO_COLORS && self.paper == Some(0) && self.line_art < 0.5 {
            paint_face(center, &sample)
        } else {
            None
        };
        let sample = |x, y| {
            let c = sample(x, y);
            if let Some(peer) = face {
                if c != center && c != peer && c >> 24 == 255 {
                    if channel_delta(c, center) <= 2 {
                        return center;
                    }
                    if channel_delta(c, peer) <= 2 {
                        return peer;
                    }
                }
            }
            c
        };
        // Classify the immediate boundary, including a third flat colour at
        // a junction. Never smooth a gradient or textured patch.
        let mut other = [center; 2];
        let mut weights = [0; 2];
        let mut first = (0, 0);
        let mut offset = (0, 0);
        let mut count = 0;
        for j in -1..=1 {
            for i in -1..=1 {
                let c = sample(i, j);
                if c == center {
                    continue;
                }
                if TWO_COLORS {
                    other[0] = c;
                } else {
                    let slot = (other[0] != center && other[0] != c) as usize;
                    if other[slot] != center && other[slot] != c {
                        return raw;
                    }
                    other[slot] = c;
                    weights[slot] += if i == 0 || j == 0 { 3 } else { 1 };
                }
                if count == 0 {
                    first = (i, j);
                }
                offset = (i, j);
                count += 1;
            }
        }
        if count == 0 {
            return raw;
        }
        let [opposite, third] = other;
        let junction = !TWO_COLORS && third != center;
        let isolated = |(i, j): (i32, i32), diagonal: bool| {
            let separate = |&(dx, dy): &(i32, i32)| sample(i + dx, j + dy) != opposite;
            AXES.iter().all(separate)
                && (!diagonal || [(-1, -1), (-1, 1), (1, -1), (1, 1)].iter().all(separate))
        };
        // Do not mistake consecutive diagonal pixels for separate dots.
        let gap = count == 2
            && !junction
            && self.paper == Some(center)
            && (first == (-offset.0, -offset.1) || isolated(first, true) && isolated(offset, true));
        if count == 8 || count == 1 && isolated(offset, false) || gap {
            // Most dots and disjoint caps should stay untouched. A cel
            // taper can also leave isolated samples of a single faint line.
            if !junction && self.line_art > 0.5 && self.expanded < 0.3 && self.ramp_end.is_none() {
                let (ink, paper) = if count == 8 {
                    (center, opposite)
                } else {
                    (opposite, center)
                };
                if self.paper == Some(paper) {
                    if let Some(c) = hairline::sparse_tip(self, x, y, ink, paper) {
                        return keep_hidden(raw, c);
                    }
                }
            }
            return raw;
        }
        if junction && is_ramp(center, opposite, third) {
            return raw;
        }
        if !TWO_COLORS && !junction {
            if let (Some(paper), Some(solid)) = (self.paper, self.ramp_end) {
                let shade = if paper == center { opposite } else { center };
                if (paper == center || paper == opposite)
                    && distance(paper, shade) < distance(paper, solid)
                    && is_ramp(paper, solid, shade)
                {
                    return raw;
                }
            }
        }
        // On the outside of an antialiased line a 3x3 neighbourhood
        // can see the fringe but miss the solid core by one pixel.
        if !TWO_COLORS {
            for t in -2..2 {
                for (a, b) in [(t, -2), (2, t), (-t, 2), (-2, -t)] {
                    let color = sample(a, b);
                    if color != center
                        && color != opposite
                        && color != third
                        && (junction || is_ramp(center, opposite, color))
                    {
                        return raw;
                    }
                }
            }
        }
        let paper = self.paper;
        // On a long flat stretch an existing antialias transition may
        // first appear at a far-away corner. Do not treat that fringe as
        // the start of a stair step, even if the central 5x5 is two-tone.
        let ramp_found = std::cell::Cell::new(false);
        let differs = |a, b| {
            let c = sample(a, b);
            if !TWO_COLORS
                && c != center
                && c != opposite
                && c != third
                && !ramp_found.get()
                && (is_ramp(center, opposite, c) || junction && is_ramp(center, third, c))
            {
                ramp_found.set(true);
            }
            c != center
        };
        // Most two-colour edges are far from the canvas boundary. Only
        // the long step trace can leave this window and needs clamping.
        let r = geometry::LOCAL_RADIUS;
        let (shape, activity, normal) =
            if TWO_COLORS && x >= r && y >= r && x + r < self.width && y + r < self.height {
                let here = (y * self.width + x) as isize;
                describe(
                    |a, b| {
                        visible(
                            self.pixels
                                [(here + a as isize + b as isize * self.width as isize) as usize],
                        ) != center
                    },
                    differs,
                )
            } else {
                describe(differs, differs)
            };
        if activity == 0. || ramp_found.get() {
            return raw;
        }
        // Several isolated dots can be visible only through the corners
        // of the window. They provide no continuous face to interpolate.
        if !junction
            && count > 1
            && shape[0] == 0.
            && ![(-1, -1), (1, -1), (-1, 1), (1, 1)].iter().any(|&(i, j)| {
                sample(i, j) == opposite
                    && (sample(i * 2, j) == opposite || sample(i, j * 2) == opposite)
            })
        {
            return raw;
        }
        let [neutral, exterior, interior, ex_paper, in_paper, fringe, expanded] = coverage(&shape);
        let ink = if junction {
            neutral.min(0.42)
        } else if self.line_art > 0. && (paper == Some(center) || paper == Some(opposite)) {
            let ink_inside = paper == Some(opposite);
            let (base, scan) = if ink_inside {
                (interior, expanded)
            } else {
                (exterior, fringe)
            };
            let paper = if ink_inside { in_paper } else { ex_paper };
            let base = base + self.scanned * (paper - base);
            let predicted = base + self.expanded * (scan - base);
            let narrow = line_weight(&shape, normal, ink_inside, differs);
            neutral + self.line_art * narrow * (predicted - neutral)
        } else {
            neutral
        };
        let mut blend =
            (activity * ink.clamp(0., 0.86 + self.expanded * 0.12) * 255.).round() as u32;
        if blend == 0 {
            return raw;
        }
        // Opposite faces sharing a single paper pixel are distinct strokes.
        // Keep the gap on the paper side of the half-coverage threshold.
        if blend > 112
            && paper == Some(center)
            && shape[0] >= 0.5
            && (sample(-1, 0) == opposite && sample(1, 0) == opposite
                || sample(0, -1) == opposite && sample(0, 1) == opposite)
        {
            blend = 112;
        }
        let value = if junction {
            let sum = weights[0] + weights[1];
            self.blend(
                [center, opposite, third],
                [(255 - blend) * sum, blend * weights[0], blend * weights[1]],
                255 * sum,
            )
        } else {
            self.mix(center, opposite, blend)
        };
        keep_hidden(raw, value)
    }
}

// Opposite faces of a diagonal are farther apart horizontally than
// along their common normal. Estimate the normal from an existing ring
// moment, then look through the ink for the opposite edge. Fade to
// centred coverage on large flat fills, which have no pencil-tip bias.
fn line_weight(
    shape: &Features,
    normal: (i32, i32),
    inside: bool,
    differs: impl Fn(i32, i32) -> bool,
) -> f32 {
    // Short axial depths are already an upper bound on the line width.
    let axial = if inside { shape[31] } else { shape[32] };
    if shape[0] > 0. && axial < shape[0] * 2. {
        return 1.;
    }
    let (x, y) = normal;
    let length = ((x * x + y * y) as f32).sqrt();
    if length == 0. {
        return 1.;
    }
    let sign = if inside { -1. } else { 1. };
    let (dx, dy) = (sign * x as f32 / length, sign * y as f32 / length);
    for step in 2..=22 {
        let x = (dx * step as f32).round() as i32;
        let y = (dy * step as f32).round() as i32;
        if differs(x, y) == inside {
            let width = if inside { step } else { step - 1 };
            return ((21. - width as f32) / 5.).clamp(0., 1.);
        }
    }
    0.
}

// Expand signed fixed-point tables at compile time. Every scale is a power of two.
const fn unpack<const N: usize, const M: usize>(
    scale: f32,
    coeffs: [[i16; M]; N],
) -> [[f32; M]; N] {
    let mut rows = [[0.0; M]; N];
    let mut i = 0;
    while i < N {
        let mut j = 0;
        while j < M {
            rows[i][j] = coeffs[i][j] as f32 / scale;
            j += 1;
        }
        i += 1;
    }
    rows
}

#[inline]
fn affine<const N: usize>(x: &[f32], weights: &[[f32; N]]) -> [f32; N] {
    let mut out = weights[x.len()];
    for (&v, row) in x.iter().zip(weights) {
        for (p, k) in out.iter_mut().zip(row) {
            *p += v * k;
        }
    }
    out
}
// Quadratic interpolation between zero and the linear part avoids
// abrupt opacity changes as a tip changes width.
#[inline]
fn ramp(v: f32) -> f32 {
    if v.abs() < 0.25 {
        (v + 0.25).powi(2)
    } else {
        v.max(0.)
    }
}

// A centred edge plus the exterior and interior responses for each of
// three input profiles (cel, paper extraction, transparent extraction).
#[inline]
fn coverage(shape: &Features) -> [f32; 7] {
    use coefficients::*;
    let a = affine(shape, &SHAPE).map(ramp);
    let b = affine(&a, &PROFILE).map(ramp);
    affine(&b, &COVERAGE)
}

// A small amount of shading inside a cel fill is not a pre-existing AA
// ramp across two faces. Require a distinct jump between opaque paints.
// Keep the actual centre and an actual facing sample for reconstruction.
fn paint_face(center: u32, sample: &impl Fn(i32, i32) -> u32) -> Option<u32> {
    if center >> 24 != 255 {
        return None;
    }
    let mut far = (0, center);
    for j in -1..=1 {
        for i in -1..=1 {
            let c = sample(i, j);
            if c >> 24 != 255 {
                return None;
            }
            far = far.max((channel_delta(center, c), c));
        }
    }
    (far.0 >= 24).then_some(far.1)
}

fn channel_delta(a: u32, b: u32) -> u32 {
    let d = |k: u32| ((a >> k) & 255).abs_diff((b >> k) & 255);
    d(0).max(d(8)).max(d(16))
}

fn vector(p: u32) -> [f32; 4] {
    let t = (p >> 24) as f32;
    [
        t,
        ((p >> 16) & 255) as f32 * t / 255.,
        ((p >> 8) & 255) as f32 * t / 255.,
        (p & 255) as f32 * t / 255.,
    ]
}

fn distance(a: u32, b: u32) -> u32 {
    vector(a)
        .into_iter()
        .zip(vector(b))
        .map(|(v, w)| (v - w).powi(2))
        .sum::<f32>()
        .round() as u32
}

// Three nearly collinear colours describe an existing transition. Account for
// the alpha channel before comparing the two vectors.
fn is_ramp(a: u32, b: u32, c: u32) -> bool {
    let (u, v, w) = (vector(a), vector(b), vector(c));
    let (mut pp, mut qq, mut pq) = (0., 0., 0.);
    for i in 0..4 {
        let p = v[i] - u[i];
        let q = w[i] - u[i];
        pp += p * p;
        qq += q * q;
        pq += p * q;
    }
    pp * qq - pq * pq < 16. * (pp + qq).max(1.)
}

// A tiny contribution may round to zero alpha. Leave the original RGB in
// place in this case as well as when the pixel is never visited.
fn keep_hidden(original: u32, result: u32) -> u32 {
    if (original | result) >> 24 == 0 {
        original
    } else {
        result
    }
}

// Blend in premultiplied space, returning straight ARGB. Hidden RGB must
// never affect a coloured edge. Rounding once keeps three-colour junctions
// independent of the order in which neighbours are encountered.
fn composite<const N: usize>(colors: [u32; N], weights: [u32; N], scale: u32) -> u32 {
    let w: [u32; N] = std::array::from_fn(|i| (colors[i] >> 24) * weights[i]);
    let sum = w.iter().sum::<u32>();
    let alpha = (sum + scale / 2) / scale;
    if alpha == 0 {
        return 0;
    }
    let channel = |bit: u32| {
        (colors
            .iter()
            .zip(w)
            .map(|(&p, k)| ((p >> bit) & 255) * k)
            .sum::<u32>()
            + sum / 2)
            / sum
    };
    (alpha << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Immutable source and lazily reconstructed pencil edge for one live filter
/// session. Selections are applied afterwards, never baked into the contour.
pub struct EdgeSofteningPreview {
    original: Arc<Vec<u32>>,
    width: u32,
    height: u32,
    overlays: Vec<Arc<Vec<u32>>>,
    contour: OnceLock<Option<Contour>>,
}

struct Contour {
    profile: profiles::Profile,
    guide: guide::Guide,
    coverage: Vec<u32>,
    backdrop: Option<u32>,
}

impl EdgeSofteningPreview {
    pub fn new(original: Arc<Vec<u32>>, width: u32, height: u32) -> Self {
        Self {
            original,
            width,
            height,
            overlays: Vec::new(),
            contour: OnceLock::new(),
        }
    }

    /// Supply the visible, independently occluding layers above a paint layer.
    /// Only their alpha channels are read. Reconstruction remains lazy.
    pub fn with_overlays(mut self, overlays: Vec<Arc<Vec<u32>>>) -> Self {
        self.overlays = overlays;
        self.contour = OnceLock::new();
        self
    }

    pub fn matches(&self, original: &Arc<Vec<u32>>, width: u32, height: u32) -> bool {
        self.width == width && self.height == height && Arc::ptr_eq(&self.original, original)
    }

    pub fn render(&self, level: u32) -> Vec<u32> {
        let pixels = self.original.as_slice();
        let (w, h) = (self.width, self.height);
        if level == 0 || pixels.is_empty() || u64::from(w) * u64::from(h) != pixels.len() as u64 {
            return pixels.to_vec();
        }
        let (w, h) = (w as usize, h as usize);
        let Some(c) = self
            .contour
            .get_or_init(|| prepare(pixels, w, h, false, &self.overlays).ok())
        else {
            return pixels.to_vec();
        };
        let mut out = c.coverage.clone();
        footprint::sample(c.raster(pixels, w, h), &mut out, level.min(9), &c.guide);
        out
    }
}

impl Contour {
    fn raster<'a>(&self, pixels: &'a [u32], width: usize, height: usize) -> Raster<'a> {
        Raster {
            pixels,
            width,
            height,
            paper: self.profile.paper,
            backdrop: self.backdrop,
            ramp_end: self.profile.ramp_end,
            line_art: self.profile.line_art,
            scanned: self.profile.scanned,
            expanded: self.profile.expanded,
        }
    }
}

// Both the single-use filter and the live preview build the same contour.
// Drop the run starts as soon as the hairlines have been drawn.
fn prepare(
    pixels: &[u32],
    width: usize,
    height: usize,
    preview_only: bool,
    overlays: &[Arc<Vec<u32>>],
) -> Result<Contour, Antialias> {
    let profile = profiles::analyze(pixels, width, height).ok_or(Antialias::Unchanged)?;
    // On opaque paper, keep alpha available for the footprint integration
    // and composite the background only once, after all contributions.
    let backdrop = profile
        .paper
        .filter(|&p| p >> 24 == 255 && pixels.iter().all(|p| p >> 24 == 255));
    let mut contour = Contour {
        profile,
        guide: guide::Guide::new(overlays, pixels, width, height),
        backdrop,
        coverage: Vec::new(),
    };
    let src = contour.raster(pixels, width, height);
    let profile = &contour.profile;
    let base = if profile.ink.is_some() {
        render::<true>(
            src,
            preview_only,
            &profile.starts,
            profile.wide,
            &contour.guide,
        )
    } else {
        render::<false>(
            src,
            preview_only,
            &profile.starts,
            profile.wide,
            &contour.guide,
        )
    };
    let Antialias::Rendered(out) = base else {
        return Err(base);
    };
    contour.profile.starts = Vec::new();
    contour.coverage = out;
    Ok(contour)
}

pub(super) fn apply(
    pixels: &[u32],
    width: usize,
    height: usize,
    level: u32,
    preview_only: bool,
) -> Antialias {
    let mut contour = match prepare(pixels, width, height, preview_only && level == 1, &[]) {
        Ok(c) => c,
        Err(result) => return result,
    };
    let src = contour.raster(pixels, width, height);
    footprint::sample(src, &mut contour.coverage, level, &contour.guide);
    if (level > 1 || src.backdrop.is_some()) && contour.coverage == pixels {
        return Antialias::Unchanged;
    }
    if preview_only {
        Antialias::WouldChange
    } else {
        Antialias::Rendered(contour.coverage)
    }
}

fn render<const TWO_COLORS: bool>(
    src: Raster<'_>,
    preview_only: bool,
    starts: &[hairline::Start],
    wide: bool,
    guide: &guide::Guide,
) -> Antialias {
    let Raster {
        pixels,
        width,
        height,
        expanded,
        ..
    } = src;
    if preview_only && !wide && (starts.is_empty() || expanded >= 0.3) {
        return if pixels
            .iter()
            .enumerate()
            .any(|(i, &p)| src.resolve(src.pixel::<TWO_COLORS>(i % width, i / width)) != p)
        {
            Antialias::WouldChange
        } else {
            Antialias::Unchanged
        };
    }
    let mut out = pixels.to_vec();
    let render = |(y, row): (usize, &mut [u32])| {
        let rows = [y.saturating_sub(1), y, (y + 1).min(height - 1)]
            .map(|i| &src.pixels[i * width..(i + 1) * width]);
        for (x, dst) in row.iter_mut().enumerate() {
            if x > 0
                && x + 1 < width
                && rows
                    .iter()
                    .all(|r| r[x - 1] == *dst && r[x] == *dst && r[x + 1] == *dst)
            {
                continue;
            }
            if !guide.active(y * width + x) {
                *dst = src.pixel::<TWO_COLORS>(x, y);
            }
        }
    };
    #[cfg(not(target_family = "wasm"))]
    if pixels.len() >= 65536 {
        out.par_chunks_mut(width).enumerate().for_each(render);
    } else {
        out.chunks_mut(width).enumerate().for_each(render);
    }
    #[cfg(target_family = "wasm")]
    out.chunks_mut(width).enumerate().for_each(render);
    if expanded < 0.3 {
        hairline::render(src, starts, &mut out);
    }
    if wide {
        wide::render(src, &mut out);
    }
    // Reconstruct contacts last so a crossing hairline or wide-tip correction
    // cannot reintroduce a sample from the far side of the upper stroke.
    guide.reconstruct(src, &mut out);
    if out == pixels {
        Antialias::Unchanged
    } else {
        Antialias::Rendered(out)
    }
}
