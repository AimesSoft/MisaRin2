//! Raster source and pixel-grid reconstruction. Coordinates denote the
//! edges of pixels. Every destination sample is taken at its centre.
use super::*;
use misa_rin_engine::api::line_art::LineArt;
use std::collections::HashMap;

mod faces;
#[cfg(not(target_family = "wasm"))]
mod gpu;

/// Only the active gesture owns these caches. A clipped page replacement
/// and the retained off-page source may be different rasters.
#[derive(Clone, Default)]
pub(super) struct Analysis(
    Arc<Mutex<HashMap<usize, Arc<LineArt>>>>,
    #[cfg(not(target_family = "wasm"))] Arc<Mutex<Option<gpu::Input>>>,
);

impl Analysis {
    fn get(&self, r: &Raster) -> Arc<LineArt> {
        let key = Arc::as_ptr(&r.pixels) as usize;
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(key)
            .or_insert_with(|| Arc::new(LineArt::analyse(&r.pixels, r.w, r.h)))
            .clone()
    }
}

#[derive(Clone)]
pub(super) struct Raster {
    pub pixels: Arc<Vec<u32>>,
    pub w: usize,
    pub h: usize,
    pub x: i32,
    pub y: i32,
}

impl Raster {
    pub fn canvas(pixels: Arc<Vec<u32>>, w: u32, h: u32) -> Self {
        Self {
            pixels,
            w: w as usize,
            h: h as usize,
            x: 0,
            y: 0,
        }
    }

    pub fn from_overflow(buf: &LayerOverflowBuffer) -> Self {
        Self {
            pixels: buf.pixels.clone(),
            w: buf.width as usize,
            h: buf.height as usize,
            x: buf.origin_x,
            y: buf.origin_y,
        }
    }

    pub fn bounds(&self) -> Option<Rect2D> {
        let (x, y, r, b) =
            LiveDocument::non_transparent_bounds_wh(&self.pixels, self.w as _, self.h as _)?;
        Some(Rect2D::from_ltwh(
            x as f64 + self.x as f64,
            y as f64 + self.y as f64,
            (r - x) as f64,
            (b - y) as f64,
        ))
    }

    // A sparse layer should not require a full-page line graph or extra
    // bitmap at save time. Preserve a transparent neighbour on each side.
    pub fn trim(&mut self, rect: Rect2D) {
        let left = ((rect.left - self.x as f64) as usize).saturating_sub(1);
        let top = ((rect.top - self.y as f64) as usize).saturating_sub(1);
        let right = (rect.right - self.x as f64 + 1.).min(self.w as f64) as usize;
        let bottom = (rect.bottom - self.y as f64 + 1.).min(self.h as f64) as usize;
        let (w, h) = (right - left, bottom - top);
        if w * h >= self.pixels.len() / 2 {
            return;
        }
        // Transparent RGB is immaterial to sampling but must survive an
        // exact round trip as well. Keep the original when it is present.
        if self.pixels.iter().any(|&c| c != 0 && c >> 24 == 0) {
            return;
        }
        let mut pixels = Vec::with_capacity(w * h);
        for row in self.pixels.chunks_exact(self.w).take(bottom).skip(top) {
            pixels.extend_from_slice(&row[left..right]);
        }
        self.pixels = Arc::new(pixels);
        self.w = w;
        self.h = h;
        self.x = self.x.saturating_add(left as i32);
        self.y = self.y.saturating_add(top as i32);
    }

    pub fn draw(&self, target: &mut Target<'_>, matrix: Affine2D, analysis: &Analysis) {
        let matrix = normalized(matrix.mul(Affine2D::translation(self.x as _, self.y as _)));
        let w = self.w;
        let h = self.h;
        if w == 0 || h == 0 || self.pixels.len() != w * h {
            return;
        }
        if let Some(grid) = grid_map(matrix) {
            // Lattice isometries are permutations, including 90° for a
            // rectangle with odd/even sides and a half-pixel pivot.
            let inv = grid.try_invert().unwrap();
            let (sx, sy) = (inv.a as i64, inv.b as i64);
            let (dx, dy) = (inv.c as i64, inv.d as i64);
            let (x0, y0) = (
                (inv.tx + (inv.a + inv.c - 1.) * 0.5) as i64,
                (inv.ty + (inv.b + inv.d - 1.) * 0.5) as i64,
            );
            target.rows(&mut [], |row, x, y, _| {
                let mut u = x0 + sx * x as i64 + dx * y as i64;
                let mut v = y0 + sy * x as i64 + dy * y as i64;
                for pixel in row {
                    if (u as usize) < w && (v as usize) < h {
                        *pixel = self.pixels[v as usize * w + u as usize];
                    }
                    u += sx;
                    v += sy;
                }
            });
            return;
        }
        let Some(inv) = matrix.try_invert() else {
            return;
        };
        let art = analysis.get(self);
        // A pixel enlarged to several destination samples has its own
        // footprint. At normal size rotate the centreline instead.
        let expand = matrix.a.hypot(matrix.b).max(matrix.c.hypot(matrix.d)) > 1.5;
        let replace = target.page.is_some();
        let (l, t, r, b) = target.rect;
        let mut band = if art.has_dividers && !expand {
            vec![0; (r - l) as usize * (b - t) as usize]
        } else {
            Vec::new()
        };
        if replace || expand || !art.surface_is_clear {
            let plane = if expand { &self.pixels } else { &art.surface };
            #[cfg(not(target_family = "wasm"))]
            let surface = if (r - l) as usize * (b - t) as usize >= 262_144 && gpu::ready() {
                gpu::sample(analysis, plane, &art, (w, h), target.rect, inv, replace)
            } else {
                None
            };
            target.rows(&mut band, |row, x, y, edge| {
                let start = inv.transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
                #[cfg(not(target_family = "wasm"))]
                let projected = surface
                    .as_ref()
                    .map(|buf| &buf[(y - t as usize) * row.len()..]);
                for (k, out) in row.iter_mut().enumerate() {
                    #[cfg(not(target_family = "wasm"))]
                    if let Some(projected) = projected {
                        match projected[k] {
                            gpu::OUTSIDE => continue,
                            gpu::RECHECK => {}
                            pixel => {
                                *out = pixel;
                                continue;
                            }
                        }
                    }
                    let sx = start.x + k as f64 * inv.a - 0.5;
                    let sy = start.y + k as f64 * inv.b - 0.5;
                    if sx <= -1. || sy <= -1. || sx >= w as f64 || sy >= h as f64 {
                        continue;
                    }
                    if replace
                        && (sx < -0.5 || sy < -0.5 || sx >= w as f64 - 0.5 || sy >= h as f64 - 0.5)
                    {
                        continue;
                    }
                    let ix = sx.floor() as isize;
                    let iy = sy.floor() as isize;
                    let at = |col: isize, r: isize| {
                        if (col as usize) < w && (r as usize) < h {
                            let i = r as usize * w + col as usize;
                            (plane[i], art.soft(i), art.divider(i))
                        } else {
                            (0, false, false)
                        }
                    };
                    let a = at(ix, iy);
                    let b = at(ix + 1, iy);
                    let c = at(ix, iy + 1);
                    let d = at(ix + 1, iy + 1);
                    let soft = a.1 || b.1 || c.1 || d.1;
                    if !edge.is_empty() && !soft && (a.2 || b.2 || c.2 || d.2) {
                        edge[k] = faces::BAND;
                    }
                    if a.0 == b.0 && a.0 == c.0 && a.0 == d.0 {
                        *out = a.0;
                        continue;
                    }
                    let fx = sx - ix as f64;
                    let fy = sy - iy as f64;
                    let weights = [
                        (1. - fx) * (1. - fy),
                        fx * (1. - fy),
                        (1. - fx) * fy,
                        fx * fy,
                    ];
                    let colors = [a.0, b.0, c.0, d.0];
                    *out = if soft {
                        premultiplied(colors, weights)
                    } else {
                        // Reconstruct the boundary as the equal-weight contour
                        // of adjacent labels, never mixing their ARGB channels.
                        categorical(colors, weights)
                    };
                }
            });
        }
        let center = |idx: u32| {
            let i = idx as usize;
            matrix.transform_point(Point2::new((i % w) as f64 + 0.5, (i / w) as f64 + 0.5))
        };
        // Preserve an intentional one-cell break only when the quantized
        // endpoints would actually touch. Omit the cap closer to the gap
        // centre. Leave the surface underneath and other strokes intact.
        let mut omit = Vec::new();
        if matrix.a.hypot(matrix.b).min(matrix.c.hypot(matrix.d)) >= 1. - 1e-9 {
            for &[i, j] in &art.gaps {
                let a = center(i);
                let b = center(j);
                let snap = |p: Point2| Point2::new(p.x.floor() + 0.5, p.y.floor() + 0.5);
                let (u, v) = (snap(a), snap(b));
                if (u.x - v.x).abs() <= 1. && (u.y - v.y).abs() <= 1. {
                    let mid = a.lerp(b, 0.5);
                    omit.push(
                        if u.sub(mid).length_squared() <= v.sub(mid).length_squared() {
                            i
                        } else {
                            j
                        },
                    );
                }
            }
            omit.sort_unstable();
        }
        for path in &art.segments {
            let trim = |k| !omit.is_empty() && omit.binary_search(&k).is_ok();
            let [a, b] = path
                .endpoints(w)
                .map(|[x, y]| matrix.transform_point(Point2::new(x, y)));
            Target::walk_line(
                target.rect,
                a,
                b,
                (trim(path.start), trim(path.end)),
                |x, y| {
                    target.ink(x, y, path.color);
                    if !band.is_empty() {
                        band[(y - t as usize) * (r - l) as usize + x - l as usize] = faces::WALL;
                    }
                },
            );
        }
        if !band.is_empty() {
            faces::resolve(target, &mut band);
        }
    }
}

#[inline]
fn categorical(mut colors: [u32; 4], mut weights: [f64; 4]) -> u32 {
    for c in &mut colors {
        if *c >> 24 == 0 {
            *c = 0
        }
    }
    for i in 1..4 {
        for j in 0..i {
            if colors[i] == colors[j] {
                weights[j] += weights[i];
                weights[i] = 0.;
                break;
            }
        }
    }
    let mut best = 0;
    for k in 1..4 {
        if weights[k] > weights[best]
            || (weights[k] == weights[best] && colors[k] >> 24 > colors[best] >> 24)
        {
            best = k;
        }
    }
    colors[best]
}

#[inline]
fn premultiplied(colors: [u32; 4], weights: [f64; 4]) -> u32 {
    let mut a = 0.;
    let mut rgb = [0.; 3];
    for (c, w) in colors.into_iter().zip(weights) {
        let weight = w * (c >> 24) as f64;
        a += weight;
        for (j, sum) in rgb.iter_mut().enumerate() {
            *sum += weight * ((c >> (j * 8)) & 255) as f64;
        }
    }
    if a < 0.5 {
        return 0;
    }
    let mut result = (a.round() as u32) << 24;
    for (j, sum) in rgb.into_iter().enumerate() {
        result |= ((sum / a).round() as u32) << (j * 8);
    }
    result
}

pub(super) struct Page {
    pub mask: Option<Arc<[super::edits::Span]>>,
    pub inverse: Affine2D,
    pub bounds: Rect2D,
}

impl Page {
    pub fn contains(&self, x: usize, y: usize) -> bool {
        let p = self
            .inverse
            .transform_point(Point2::new(x as f64 + 0.5, y as f64 + 0.5));
        if !(self.bounds.left..self.bounds.right).contains(&p.x)
            || !(self.bounds.top..self.bounds.bottom).contains(&p.y)
        {
            return false;
        }
        let Some(mask) = &self.mask else { return true };
        let (x, y) = (p.x as u32, p.y as u32);
        let n = mask.partition_point(|s| (s.y, s.x) <= (y, x));
        n != 0 && mask[n - 1].y == y && x - mask[n - 1].x < mask[n - 1].len
    }
}

pub(super) struct Target<'a> {
    pub pixels: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub rect: (u32, u32, u32, u32),
    pub page: Option<Page>,
}

impl Target<'_> {
    #[inline]
    pub fn ink(&mut self, x: usize, y: usize, color: u32) {
        if self.page.as_ref().is_none_or(|p| p.contains(x, y)) {
            self.pixels[y * self.w + x] = color;
        }
    }

    fn rows(&mut self, band: &mut [u8], draw: impl Fn(&mut [u32], usize, usize, &mut [u8]) + Sync) {
        debug_assert_eq!(self.pixels.len(), self.w * self.h);
        let (x, y, r, b) = self.rect;
        let stride = self.w;
        let dst = &mut self.pixels[y as usize * stride..b as usize * stride];
        let width = (r - x) as usize;
        let run = |(i, row): (usize, &mut [u32]), edge: &mut [u8]| {
            draw(
                &mut row[x as usize..r as usize],
                x as usize,
                y as usize + i,
                edge,
            )
        };
        #[cfg(not(target_family = "wasm"))]
        if parallel_dirty_region((r - x) as usize, (b - y) as usize) {
            let rows = dst.par_chunks_mut(stride).enumerate();
            if band.is_empty() {
                rows.for_each(|row| run(row, &mut []));
            } else {
                rows.zip(band.par_chunks_mut(width))
                    .for_each(|(row, edge)| run(row, edge));
            }
            return;
        }
        let rows = dst.chunks_mut(stride).enumerate();
        if band.is_empty() {
            rows.for_each(|row| run(row, &mut []));
        } else {
            rows.zip(band.chunks_mut(width))
                .for_each(|(row, edge)| run(row, edge));
        }
    }

    // Integer major-axis rasterization with exact shared endpoints. Clip
    // the *iteration range*, not the line, to keep the same pixel phase
    // when a stroke is translated across the canvas boundary.
    pub fn hairline(&mut self, a: Point2, b: Point2, color: u32) {
        Self::walk_line(self.rect, a, b, (false, false), |x, y| {
            self.ink(x, y, color)
        });
    }

    pub fn walk_line(
        (left, top, right, bottom): (u32, u32, u32, u32),
        mut a: Point2,
        mut b: Point2,
        (mut trim_start, mut trim_end): (bool, bool),
        mut emit: impl FnMut(usize, usize),
    ) {
        let steep = (b.y.floor() - a.y.floor()).abs() > (b.x.floor() - a.x.floor()).abs();
        let (lo, hi) = if steep {
            std::mem::swap(&mut a.x, &mut a.y);
            std::mem::swap(&mut b.x, &mut b.y);
            (top, bottom)
        } else {
            (left, right)
        };
        if a.x > b.x {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut trim_start, &mut trim_end);
        }
        let (x0, y0) = (a.x.floor(), a.y.floor());
        let (x1, y1) = (b.x.floor(), b.y.floor());
        let from = x0 + u8::from(trim_start) as f64;
        let to = x1 - u8::from(trim_end) as f64;
        if to < lo as f64 || from >= hi as f64 || from > to {
            return;
        }
        // Sample the actual segment at cell centres. Rounding both
        // vertices first would amplify a small error at every curve knot.
        // When snapping changes the major axis, use the lattice chord.
        let (origin, slope) = if x0 == x1 {
            (y0, 0.)
        } else if b.x - a.x >= (b.y - a.y).abs() {
            let slope = (b.y - a.y) / (b.x - a.x);
            (a.y + (x0 + 0.5 - a.x) * slope, slope)
        } else {
            (y0 + 0.5, (y1 - y0) / (x1 - x0))
        };
        for u in (from as u32).max(lo)..=(to as u32).min(hi - 1) {
            // Each step must still be able to reach both snapped tips
            // with at most one row of movement per column. This also
            // makes consecutive segments meet at the very same pixel.
            let (da, db) = (u as f64 - x0, x1 - u as f64);
            let v = (origin + da * slope)
                .floor()
                .max(y0 - da)
                .min(y0 + da)
                .max(y1 - db)
                .min(y1 + db) as i64;
            let (x, y) = if steep { (v, u as i64) } else { (u as i64, v) };
            if (left as i64..right as i64).contains(&x) && (top as i64..bottom as i64).contains(&y)
            {
                emit(x as usize, y as usize);
            }
        }
    }
}
