//! Estimate stroke polarity and the amount of expansion in an extracted
//! outline. Work in colour classes, so compositing black ink onto white
//! before applying the filter leaves the decisions unchanged.
use super::{hairline, visible};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

#[derive(Default)]
pub(super) struct Profile {
    pub paper: Option<u32>,
    pub ink: Option<u32>,
    pub ramp_end: Option<u32>,
    pub line_art: f32,
    pub scanned: f32,
    pub wide: bool,
    pub expanded: f32,
    pub starts: Vec<hairline::Start>,
}

// A strict majority, if there is one, is unique and independent of scan order.
fn majority(colors: impl Iterator<Item = u32> + Clone) -> (u32, usize) {
    let mut candidate = 0;
    let mut balance = 0;
    for color in colors.clone() {
        if balance == 0 {
            candidate = color;
        }
        balance += if color == candidate { 1 } else { -1 };
    }
    (candidate, colors.filter(|&c| c == candidate).count())
}

// Use pairs of reflected samples so flipping an even-sized canvas does not
// change its background estimate. Small rasters are sampled exhaustively.
fn sample(i: usize, n: usize, len: usize) -> usize {
    let t = i.min(n - i - 1);
    let pos = ((2 * t + 1) as u64 * len as u64 / (2 * n) as u64) as usize;
    if i < n / 2 {
        pos
    } else {
        len - 1 - pos
    }
}

#[derive(Default)]
struct Evidence {
    stats: super::statistics::Stats,
    area: usize,
    perimeter: usize,
    contours: super::shoulder::Stats,
    starts: Vec<hairline::Start>,
}

impl Evidence {
    #[cfg(not(target_family = "wasm"))]
    fn merge(&mut self, rhs: &mut Self) {
        self.area += rhs.area;
        self.perimeter += rhs.perimeter;
        for (a, b) in self
            .contours
            .histogram
            .iter_mut()
            .zip(&rhs.contours.histogram)
            .chain(self.contours.slopes.iter_mut().zip(&rhs.contours.slopes))
        {
            *a += b;
        }
        for (a, b) in self.stats.0.iter_mut().zip(&rhs.stats.0) {
            *a += b;
        }
        self.starts.append(&mut rhs.starts);
    }

    fn row(&mut self, p: &[u32], width: usize, y: usize, paper: u32) {
        let m = y * width;
        for i in m + 1..m + width - 1 {
            let on = |index: usize| visible(p[index]) != paper;
            if !on(i) {
                continue;
            }
            // The same binary silhouette supplies both the profile
            // histogram and the tip counts, including at ink crossings.
            self.area += 1;
            self.contours.interior(width, p.len() / width, i - m, y);
            let ring = super::statistics::ring(i, width, on);
            if ring == 255 {
                continue;
            }
            if i >= m + 2 && i + 2 < m + width && y >= 2 && i + 2 * width < p.len() {
                self.stats.add(i, width, ring, on);
            }
            let card = (ring & 0x55).count_ones();
            self.perimeter += 4 - card as usize;
            if card == 4 {
                continue;
            }
            self.contours.add(width, p.len() / width, i, y, on);
            let r = ring & 4 != 0;
            let b = ring & 16 != 0;
            if card == 1
                && (r && i + 2 < m + width && on(i + 2)
                    || b && i + 2 * width < p.len() && on(i + 2 * width))
            {
                self.starts.push(hairline::Start {
                    index: i,
                    vertical: b,
                });
            }
        }
    }
}

// Verify the palette exactly before using the cheaper two-colour path.
fn two_colors(pixels: &[u32], bg: u32, ink: u32) -> bool {
    let check = |&c: &u32| {
        let c = visible(c);
        c == bg || c == ink
    };
    #[cfg(not(target_family = "wasm"))]
    if pixels.len() >= 65536 {
        return pixels
            .par_chunks(16384)
            .all(|chunk| chunk.iter().all(check));
    }
    pixels.iter().all(check)
}

// Separate flat strokes may use different inks on one layer. Each connected
// patch must still be uniform. An antialiased edge, gradient or junction
// will have two non-paper neighbours of different colours.
fn separate_inks(pixels: &[u32], width: usize, paper: u32) -> bool {
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        for (x, &p) in row.iter().enumerate() {
            let c = visible(p);
            if c == paper {
                continue;
            }
            let different = |other| {
                let q = visible(other);
                q != c && q != paper
            };
            if x > 0 && different(row[x - 1]) || y > 0 && different(pixels[(y - 1) * width + x]) {
                return false;
            }
        }
    }
    true
}

// An isolated speck or a clipped tip can be just one intermediate shade
// surrounded by paper. Require several distinct samples on the same ramp
// before treating those as existing coverage, not as a second flat ink.
fn ramp_end(samples: impl Iterator<Item = u32> + Clone, paper: u32) -> Option<u32> {
    let far = samples
        .clone()
        .max_by_key(|&c| (super::distance(paper, c), c))?;
    let mut shades = [paper; 4];
    let mut count = 0;
    for c in samples {
        if c != far && !shades.contains(&c) && super::is_ramp(paper, far, c) {
            shades[count] = c;
            count += 1;
            if count == shades.len() {
                return Some(far);
            }
        }
    }
    None
}

pub(super) fn analyze(pixels: &[u32], width: usize, height: usize) -> Option<Profile> {
    let nx = width.min(32);
    let ny = height.min(32);
    let grid = (0..ny).flat_map(|j| {
        let y = sample(j, ny, height);
        (0..nx).map(move |i| (sample(i, nx, width), y))
    });
    let samples = grid.clone().map(|(x, y)| visible(pixels[y * width + x]));
    let (mut paper, mut count) = majority(samples.clone());
    if count * 3 < 2 * nx * ny {
        // A close crop of broad strokes can contain nearly as much ink as
        // paper. Use all four edges as a second, orientation-neutral cue.
        let horizontal = (0..nx).flat_map(|i| {
            let x = sample(i, nx, width);
            [pixels[x], pixels[(height - 1) * width + x]]
        });
        let vertical = (0..ny).flat_map(|j| {
            let row = sample(j, ny, height) * width;
            [pixels[row], pixels[row + width - 1]]
        });
        let (edge, votes) = majority(horizontal.chain(vertical).map(visible));
        if votes * 3 < 4 * (nx + ny) {
            return Some(Profile::default());
        }
        paper = edge;
        count = samples.clone().filter(|&c| c == paper).count();
        if count * 3 < nx * ny {
            return Some(Profile::default());
        }
    }
    let marks = nx * ny - count;
    let mut inks = samples.clone().filter(|&c| c != paper);
    let first = inks
        .next()
        .or_else(|| pixels.iter().map(|&c| visible(c)).find(|&c| c != paper))?;
    let multiple_inks = inks.any(|c| c != first);
    let ink = (!multiple_inks && two_colors(pixels, paper, first)).then_some(first);
    let flat_strokes = ink.is_some() || separate_inks(pixels, width, paper);
    // Several different inks can belong to one drawing. Distinguish a
    // sparse set of thin strokes from broad fills and existing gradients.
    // A sampled boundary surrounded by other inks is a poor pencil cue.
    let mut line_art = 1.;
    if marks >= 4 && multiple_inks && !flat_strokes {
        let mut interior = 0;
        let mut ramp = 0;
        for (x, y) in grid {
            let at = |dx, dy| {
                let x = x.saturating_add_signed(dx).min(width - 1);
                let y = y.saturating_add_signed(dy).min(height - 1);
                visible(pixels[y * width + x])
            };
            let c = at(0, 0);
            if c == paper {
                continue;
            }
            if [(6, 0), (-6, 0), (0, -6), (0, 6)]
                .into_iter()
                .all(|(i, j)| at(i, j) != paper)
            {
                interior += 1;
            }
            if [(1, 0), (-1, 0), (0, -1), (0, 1)]
                .into_iter()
                .any(|(i, j)| {
                    let q = at(i, j);
                    q != paper && q != c
                })
            {
                ramp += 1;
            }
        }
        line_art = ((0.40 - interior as f32 / marks as f32) * 5.).clamp(0., 1.)
            * ((0.50 - ramp as f32 / marks as f32) * 4.).clamp(0., 1.);
    }
    let mut profile = Profile {
        paper: Some(paper),
        ink,
        ramp_end: if flat_strokes {
            None
        } else if marks < 32 {
            // A sparse drawing can fall entirely between the sample rows.
            // Look at the actual inks before treating a faint cut-off tip
            // as a new opaque contour.
            ramp_end(
                pixels.iter().map(|&p| visible(p)).filter(|&c| c != paper),
                paper,
            )
        } else {
            ramp_end(samples, paper)
        },
        line_art,
        scanned: 0.23,
        ..Profile::default()
    };
    if width < 3 || height < 3 || line_art <= 0.95 {
        return Some(profile);
    }
    // Keep the contour histograms off the Rayon reduction stack. A fold
    // may split repeatedly on tall or highly unbalanced layers.
    let fold = |mut e: Box<Evidence>, y| {
        e.row(pixels, width, y, paper);
        e
    };
    let rows = 1..height - 1;
    #[cfg(not(target_family = "wasm"))]
    let e = if pixels.len() >= 65536 {
        rows.into_par_iter()
            .with_min_len((16384 / width).max(4))
            .fold(Box::<Evidence>::default, fold)
            .reduce_with(|mut a, mut b| {
                a.merge(&mut b);
                a
            })
            .unwrap_or_default()
    } else {
        rows.fold(Box::<Evidence>::default(), fold)
    };
    #[cfg(target_family = "wasm")]
    let e = rows.fold(Box::<Evidence>::default(), fold);

    use super::{affine, coefficients::*, ramp};
    let sat = |x: f32| x.clamp(0., 1.);

    let total = e.stats.0.iter().sum::<u64>() as f32;
    let thickness = 2. * e.area as f32 / e.perimeter.max(1) as f32;
    let mut centered = 0.;
    if total > 0. {
        let aligned = e
            .contours
            .slopes
            .windows(2)
            .map(|a| a[0] + a[1])
            .max()
            .unwrap_or(0);
        let count = e.contours.slopes.iter().sum::<u64>();
        if thickness > 4.5 && count > 48 && aligned * 100 >= count * 96 {
            profile.line_art = 0.;
        }
        let mut input = [0.; super::shoulder::SIZE + super::statistics::SIZE];
        let sum = total + e.contours.histogram.iter().sum::<u64>() as f32;
        for (v, n) in input
            .iter_mut()
            .zip(e.contours.histogram.iter().chain(e.stats.0.iter()))
        {
            *v = 15. * (*n as f32 / sum).sqrt();
        }
        let first = affine(&input, &CONTOUR).map(ramp);
        let second = affine(&first, &CLASSIFY).map(ramp);
        let scores = affine(&second, &SOURCE);
        let high = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let p = scores.map(|v| (v - high).exp());
        let norm = p.iter().sum::<f32>();
        let [_, scan, clear, binary] = p.map(|v| v / norm);
        let certainty = sat((total - 55.) / 630.);
        let broad = sat((thickness - 5.) / 3.);
        // Both paper and midpoint cutoffs remove part of the pencil
        // shoulder. Pool their evidence more strongly at large widths.
        // Retain a smooth transition when the mask is ambiguous.
        let weight = |p: f32, lo: f32, hi: f32| sat((p - lo) / (hi - lo));
        let cutoff = scan + binary * (0.28 + 0.72 * broad);
        let scanned = weight(cutoff, 0.28 + 0.10 * broad, 0.80 - 0.06 * broad);
        let expanded = weight(clear, 0.27, 0.77);
        centered = weight(binary, 0.54, 0.84) * certainty;
        profile.scanned += certainty * (scanned - profile.scanned);
        profile.expanded = certainty * expanded;
    }
    // A compact fill has little outline relative to its area. Long thin
    // strokes can use pencil-tip compensation; ordinary shapes only need
    // subpixel coverage. A perfectly axis-aligned face has no grid steps.
    if e.area > 0 {
        let p = e.perimeter as f32;
        let slenderness = p * p / e.area as f32;
        let broad = e.area as f32 > 2.6 * p;
        if broad {
            let weight = sat((slenderness - 25.) / 20.);
            profile.line_art *= weight;
            profile.wide = flat_strokes && profile.line_art > 0.;
        }
    }
    profile.line_art *= 1. - centered;
    profile.starts = e.starts;
    // The 3×3 histogram omits the border. Runs ending at the right and
    // bottom edges were already counted, so also seed the opposite ends.
    for (vertical, length, stride) in [(false, height, width), (true, width, 1)] {
        let step = if vertical { width } else { 1 };
        for t in 1..length - 1 {
            let index = t * stride;
            let color = visible(pixels[index]);
            if color != paper
                && visible(pixels[index + step]) == color
                && visible(pixels[index + 2 * step]) == color
                && visible(pixels[index - stride]) == paper
                && visible(pixels[index + stride]) == paper
            {
                profile.starts.push(hairline::Start { index, vertical });
            }
        }
    }
    Some(profile)
}
