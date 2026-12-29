//! Recover hard, one-pixel paths from a flattened layer. The paths are
//! continuous between pixel centres. A diagonal is an edge only if neither
//! adjacent cardinal pixel already connects it (as in the crossing eraser).
//! The remaining surface contains flat regions and continuous-tone paint.
//! The compositor can therefore resample *geometry* independently of colour.

#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::sync::Arc;

mod path;

const SOFT: u8 = 1;
const WIRE: u8 = 2;
const AREA: u8 = 4;
const DIVIDER: u8 = 8;
const ANCHOR: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InkSegment {
    /// Source indices. A single dot has start == end.
    pub start: u32,
    pub end: u32,
    pub color: u32,
    // Local estimates in fifths of a source pixel. Keep the source indices
    // as well, since a gap refers to two specific tips in the drawing.
    offsets: [[i8; 2]; 2],
}

impl InkSegment {
    fn new(start: u32, end: u32, color: u32) -> Self {
        Self {
            start,
            end,
            color,
            offsets: [[0; 2]; 2],
        }
    }

    /// Coordinates before the transform. The centre of the first cell is
    /// (0.5, 0.5). Endpoints and junctions always stay at their centres.
    pub fn endpoints(&self, width: usize) -> [[f64; 2]; 2] {
        let point = |i: usize, d: [i8; 2]| {
            [
                (i % width) as f64 + 0.5 + d[0] as f64 / 5.,
                (i / width) as f64 + 0.5 + d[1] as f64 / 5.,
            ]
        };
        [
            point(self.start as usize, self.offsets[0]),
            point(self.end as usize, self.offsets[1]),
        ]
    }
}

pub struct LineArt {
    /// Unassociated ARGB, with the centre lines lifted off their background.
    pub surface: Arc<Vec<u32>>,
    pub segments: Vec<InkSegment>,
    /// Opposing line ends deliberately separated by a single blank sample.
    pub gaps: Vec<[u32; 2]>,
    /// No background sampling is necessary when every mark became a path.
    pub surface_is_clear: bool,
    /// Some fine strokes separate different flat colours. Their exact
    /// boundary follows the redrawn stroke, not the old sample positions.
    pub has_dividers: bool,
    flags: Vec<u8>,
}

impl LineArt {
    /// Analyse once, independently of the angle and destination resolution.
    pub fn analyse(src: &Arc<Vec<u32>>, w: usize, h: usize) -> Self {
        assert_eq!(w.checked_mul(h), Some(src.len()));
        assert!(src.len() <= u32::MAX as usize);
        let grid = Grid { src, w, h };
        // Opaque paper can form a spurious hairline where a stroke passes
        // within one pixel of the image border. Keep the dominant paper
        // colour on the surface even there.
        let paper = if w > 1 && h > 1 && src.iter().all(|p| p >> 24 == 255) {
            let border = (0..w)
                .flat_map(|x| [src[x], src[(h - 1) * w + x]])
                .chain((1..h - 1).flat_map(|y| [src[y * w], src[y * w + w - 1]]));
            let (candidate, _) = border.clone().fold((0, 0), |(v, n), c| {
                if n == 0 {
                    (c, 1)
                } else if c == v {
                    (c, n + 1)
                } else {
                    (v, n - 1)
                }
            });
            (border.filter(|&p| p == candidate).count() > w + h - 2).then_some(candidate)
        } else {
            None
        };
        let palette = palette_size(src);
        let mut flags = vec![0; src.len()];
        // Classify independent source blocks once. Keep source indices
        // ordered so intersections and palette ties do not depend on
        // worker scheduling. On sparse pages the tracing passes now visit
        // only the marked samples.
        const BLOCK: usize = 32768;
        let classify = |(block, out): (usize, &mut [u8])| {
            let mut paths = Vec::new();
            let mut surface = false;
            let start = block * BLOCK;
            for (k, flag) in out.iter_mut().enumerate() {
                let i = start + k;
                let c = src[i];
                if c >> 24 == 0 {
                    continue;
                }
                *flag = grid.classify(i, c, palette, paper);
                if *flag == WIRE {
                    paths.push(i as u32);
                } else {
                    surface = true;
                }
            }
            (paths, surface)
        };
        #[cfg(not(target_family = "wasm"))]
        let blocks: Vec<_> = if src.len() > BLOCK * 4 {
            flags
                .par_chunks_mut(BLOCK)
                .enumerate()
                .map(classify)
                .collect()
        } else {
            flags.chunks_mut(BLOCK).enumerate().map(classify).collect()
        };
        #[cfg(target_family = "wasm")]
        let blocks: Vec<_> = flags.chunks_mut(BLOCK).enumerate().map(classify).collect();
        let mut clear = !blocks.iter().any(|(_, surface)| *surface);
        if blocks.iter().all(|(path, _)| path.is_empty()) {
            return Self {
                surface: src.clone(),
                segments: vec![],
                gaps: vec![],
                surface_is_clear: clear,
                has_dividers: false,
                flags,
            };
        }
        let wires = || {
            blocks
                .iter()
                .flat_map(|(path, _)| path.iter().map(|&p| p as usize))
        };
        let mut links = vec![0u8; src.len()];
        let mut segments = Vec::new();
        let mut isolated = Vec::new();
        let mut has_dividers = false;
        let blank = clear;
        let mut surface = if blank {
            vec![0; src.len()]
        } else {
            src.as_ref().clone()
        };
        for i in wires() {
            let c = src[i];
            let ring = grid.ring(i);
            let mut background = [0; 8];
            let mut count = 0;
            let mut touches_body = false;
            for k in 0..8 {
                if ring[k] == c {
                    if k & 1 != 0 && (ring[k - 1] == c || ring[(k + 1) & 7] == c) {
                        continue;
                    }
                    let j = step(i, k, w);
                    if flags[j] & WIRE != 0 {
                        links[i] |= 1 << k;
                    } else {
                        touches_body = true;
                    }
                } else if ring[k] == 0 || flags[step(i, k, w)] & WIRE == 0 {
                    background[count] = ring[k];
                    count += 1;
                }
            }
            let degree = links[i].count_ones();
            // Tracing consumes links. Remember every junction before it
            // can look like an ordinary two-neighbour sample.
            if degree != 2 || touches_body {
                flags[i] |= ANCHOR;
            }
            // Isolated contour tips, corners and colour dithering retain
            // their footprints. A dot in empty space is an actual mark.
            if degree == 0 && (touches_body || count == 0) {
                if blank {
                    surface[i] = c;
                    clear = false;
                }
                continue;
            }
            if degree == 0 {
                isolated.push(i as u32);
            } else if count >= 2 && background[1..count].iter().any(|&v| v != background[0]) {
                flags[i] |= DIVIDER;
                has_dividers = true;
            }
            if touches_body {
                // Attach a thin end to the adjoining body, without closing
                // any gap across a pixel of a different colour.
                for k in 0..8 {
                    if ring[k] != c || (k & 1 != 0 && (ring[k - 1] == c || ring[(k + 1) & 7] == c))
                    {
                        continue;
                    }
                    let j = step(i, k, w);
                    if flags[j] & WIRE == 0 {
                        segments.push(InkSegment::new(i as u32, j as u32, c));
                    }
                }
            }
            if !blank {
                surface[i] = mode(&background[..count]);
            }
        }

        // Rotation can quantize the two sides of a one-pixel gap to
        // adjacent samples. Record only aligned, open ends with a plain
        // background between them. A dot, corner, junction or neighbouring
        // hatch is not evidence of a break in a longer stroke.
        let mut gaps = Vec::new();
        for i in wires() {
            let (step, dir) = if links[i] == 1 << 6 && i % w + 2 < w {
                (1, 2)
            } else if links[i] == 1 && i / w + 2 < h {
                (w, 4)
            } else {
                continue;
            };
            let j = i + 2 * step;
            if links[j] != 1 << dir || src[j] != src[i] {
                continue;
            }
            let both = (1 << dir) | (1 << ((dir + 4) & 7));
            if links[i - step] != both || links[j + step] != both {
                continue;
            }
            let bg = src[i + step];
            let bg = if bg >> 24 == 0 { 0 } else { bg };
            if grid
                .ring(i + step)
                .iter()
                .enumerate()
                .all(|(k, &p)| (1 << k) & both != 0 || p == bg)
            {
                gaps.push([i as u32, j as u32]);
            }
        }

        // Trace endpoints and intersections first. Every remaining edge is
        // part of a loop, including an entire closed line without a node.
        let mut trace = path::Trace::default();
        for loops in [false, true] {
            for i in wires() {
                if links[i] == 0 || (!loops && flags[i] & ANCHOR == 0) {
                    continue;
                }
                while links[i] != 0 {
                    trace.chain.clear();
                    trace.chain.push(i);
                    let mut at = i;
                    loop {
                        let k = links[at].trailing_zeros() as usize;
                        let j = step(at, k, w);
                        links[at] &= !(1 << k);
                        links[j] &= !(1 << ((k + 4) & 7));
                        trace.chain.push(j);
                        if flags[j] & ANCHOR != 0 || j == i {
                            break;
                        }
                        at = j;
                    }
                    trace.append(w, src[i], loops, &mut segments);
                }
            }
        }
        // A one-pixel accent and the end of a longer line can quantize
        // to the same destination. Draw the accent last, so its only
        // sample survives without widening the line or adding a colour.
        segments.extend(
            isolated
                .into_iter()
                .map(|i| InkSegment::new(i, i, src[i as usize])),
        );
        Self {
            surface_is_clear: clear,
            has_dividers,
            surface: Arc::new(surface),
            segments,
            gaps,
            flags,
        }
    }

    #[inline]
    pub fn soft(&self, index: usize) -> bool {
        self.flags[index] == SOFT
    }

    #[inline]
    pub fn divider(&self, index: usize) -> bool {
        self.flags[index] & DIVIDER != 0
    }
}

struct Grid<'a> {
    src: &'a [u32],
    w: usize,
    h: usize,
}

impl Grid<'_> {
    #[inline]
    fn classify(&self, i: usize, c: u32, palette: Option<usize>, paper: Option<u32>) -> u8 {
        let indexed = palette.is_some();
        if indexed && paper == Some(c) {
            return AREA;
        }
        let p = self.ring(i);
        if p.iter().all(|&v| v == c) {
            return AREA;
        }
        let soft = if let Some(colors) = palette {
            colors >= 5 && self.on_ramp(i, c, &p)
        } else {
            continuous(c, &p)
        };
        if soft {
            return SOFT;
        }
        // A filled 2x2 square, a dense palette mosaic and a regular dither
        // belong to the surface. Do not decompose them into strokes.
        if paper == Some(c)
            || (0..4).any(|j| p[2 * j] == c && p[2 * j + 1] == c && p[(2 * j + 2) & 7] == c)
            || (p[1] == c && p[3] == c && p[5] == c && p[7] == c)
            || indexed && dense_palette(c, &p)
        {
            AREA
        } else {
            WIRE
        }
    }

    // A greyscale photo or a gradient can also fit into a 256-entry
    // palette. Require a sequence of five consistent, small colour steps.
    // A pair of close swatches or a repeating dither is not a ramp.
    fn on_ramp(&self, i: usize, c: u32, p: &[u32; 8]) -> bool {
        let x = i % self.w;
        let y = i / self.w;
        let ramp = |step: usize, a: u32, b: u32| {
            if a == c || b == c || a == b || p.contains(&0) {
                return false;
            }
            let first: u32 = self.src[i - 2 * step];
            let last: u32 = self.src[i + 2 * step];
            if first >> 24 == 0 || last >> 24 == 0 || first == a || last == b {
                return false;
            }
            [0, 8, 16].into_iter().all(|shift| {
                let ch = |v: u32| ((v >> shift) & 255u32) as i32;
                let [u, v, w, q, r] = [first, a, c, b, last].map(ch);
                let d = r - u;
                d.abs() <= 48
                    && [v - u, w - v, q - w, r - q]
                        .into_iter()
                        .all(|k| k * d >= 0 && (4 * k - d).abs() <= 4)
            })
        };
        (x >= 2 && x + 2 < self.w && ramp(1, p[6], p[2]))
            || (y >= 2 && y + 2 < self.h && ramp(self.w, p[0], p[4]))
    }

    #[inline]
    fn ring(&self, i: usize) -> [u32; 8] {
        let (w, x, y) = (self.w, i % self.w, i / self.w);
        let p = |j| {
            let c: u32 = self.src[j];
            if c >> 24 == 0 {
                0
            } else {
                c
            }
        };
        if x > 0 && x + 1 < w && y > 0 && y + 1 < self.h {
            return [
                p(i - w),
                p(i - w + 1),
                p(i + 1),
                p(i + w + 1),
                p(i + w),
                p(i + w - 1),
                p(i - 1),
                p(i - w - 1),
            ];
        }
        let mut out = [0; 8];
        for (k, (dx, dy)) in [
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ]
        .into_iter()
        .enumerate()
        {
            let xx = x.wrapping_add_signed(dx);
            let yy = y.wrapping_add_signed(dy);
            if xx < w && yy < self.h {
                out[k] = p(yy * w + xx);
            }
        }
        out
    }
}

#[inline]
fn step(i: usize, k: usize, w: usize) -> usize {
    match k {
        0 => i - w,
        1 => i - w + 1,
        2 => i + 1,
        3 => i + w + 1,
        4 => i + w,
        5 => i + w - 1,
        6 => i - 1,
        _ => i - w - 1,
    }
}

fn mode(values: &[u32]) -> u32 {
    if let Some(&first) = values.first() {
        if values.iter().all(|&v| v == first) {
            return first;
        }
    }
    let mut best = 0;
    let mut score = 0;
    for &v in values {
        let n = values.iter().filter(|&&p| p == v).count();
        if n > score || (n == score && v == 0) {
            best = v;
            score = n;
        }
    }
    best
}

// Recognize up to an 8-bit palette at uniform opacity. Most drawings use
// far fewer inks. Only allocate the larger table after the first 32.
fn palette_size(src: &[u32]) -> Option<usize> {
    let mut palette = [0u32; 32];
    let mut more = None;
    let mut n = 0;
    let mut last = 0;
    for &v in src {
        if v == last || v >> 24 == 0 {
            continue;
        }
        if last != 0 && v >> 24 != last >> 24 {
            return None;
        }
        last = v;
        if n == palette.len() {
            let colors = more.get_or_insert_with(|| std::collections::HashSet::from(palette));
            colors.insert(v);
            if colors.len() > 256 {
                return None;
            }
        } else if !palette[..n].contains(&v) {
            palette[n] = v;
            n += 1;
        }
    }
    Some(more.map_or(n, |colors| colors.len()))
}

fn dense_palette(c: u32, p: &[u32; 8]) -> bool {
    let mut varied = [0u32; 3];
    let (mut n, mut count) = (0, 0);
    for &v in p {
        if v == 0 || v == c {
            continue;
        }
        count += 1;
        if n < 3 && !varied[..n].contains(&v) {
            varied[n] = v;
            n += 1;
        }
    }
    count >= 5
        && (n == 3
            || (n == 2
                && varied[..n].iter().all(|&v| {
                    [0, 8, 16]
                        .iter()
                        .all(|&shift| ((v >> shift) & 255u32).abs_diff((c >> shift) & 255u32) < 40)
                })))
}

fn continuous(c: u32, ring: &[u32; 8]) -> bool {
    // An existing alpha ramp (including a single faint antialiased dot)
    // must not be turned into a binary path. A constant translucent band
    // adjacent only to itself and transparent pixels is a hard fill.
    let a = c >> 24;
    if a < 255 && (!ring.contains(&c) || ring.iter().any(|&v| v != 0 && v >> 24 != a)) {
        return true;
    }
    let mut colors = [c; 5];
    let mut n = 1;
    let mut close = 0;
    for &p in ring {
        if p == 0 || p == c {
            continue;
        }
        if p >> 24 != a {
            return true;
        }
        if colors[..n].contains(&p) {
            continue;
        }
        if n == colors.len() {
            return true;
        }
        colors[n] = p;
        n += 1;
        if [0, 8, 16]
            .iter()
            .all(|&s| ((p >> s) & 255u32).abs_diff((c >> s) & 255u32) < 40)
        {
            close += 1;
        }
    }
    // On an opaque background, ramps have multiple neighbouring tones.
    // A simple boundary between two flat colours is always hard.
    close >= 2
}

#[cfg(test)]
mod tests;
