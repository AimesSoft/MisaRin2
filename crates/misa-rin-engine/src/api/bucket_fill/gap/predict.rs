//! Find actual stroke ends on a thinned copy of the ink, then fit short
//! continuations on the original raster. No operation here changes the artwork.
use crate::api::intersect_eraser::{skeleton_neighbors, thin_ink};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Point(f64, f64);

impl Point {
    fn delta(self, other: Self) -> Self {
        Self(self.0 - other.0, self.1 - other.1)
    }
    fn along(self, dir: Self, d: f64) -> Self {
        Self(self.0 + d * dir.0, self.1 + d * dir.1)
    }
    fn dot(self, other: Self) -> f64 {
        self.0 * other.0 + self.1 * other.1
    }
    fn length(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn span(self) -> f64 {
        self.0.abs().max(self.1.abs())
    }
    fn unit(self) -> Self {
        let len = self.length();
        Self(self.0 / len, self.1 / len)
    }
    fn index(self, width: usize, height: usize) -> Option<usize> {
        let (x, y) = (self.0.round() as usize, self.1.round() as usize);
        if self.0 <= -0.5 || self.1 <= -0.5 || x >= width || y >= height {
            return None;
        }
        Some(y * width + x)
    }
}

struct Tip {
    pos: Point,
    dir: Point,
    support: usize,
    partner: Option<(usize, f64)>,
    parallel: bool,
}

struct Drawing<'a> {
    mask: &'a [u8],
    w: usize,
    h: usize,
    reach: usize,
}

impl Drawing<'_> {
    fn tips(&self) -> Vec<Tip> {
        // A transparent rim lets the skeleton code inspect edge pixels too.
        let stride = self.w + 2;
        let mut ink = vec![0; stride * (self.h + 2)];
        for (y, row) in self.mask.chunks_exact(self.w).enumerate() {
            let first = (y + 1) * stride + 1;
            for (p, &m) in ink[first..first + self.w].iter_mut().zip(row) {
                *p = u8::from(m == 0);
            }
        }
        let skel = thin_ink(ink, stride, self.h + 2, 32, true);
        let point = |i: usize| Point((i % stride - 1) as f64, (i / stride - 1) as f64);
        let mut tips = Vec::new();
        for (i, &v) in skel.iter().enumerate() {
            // Thick solids left after the bounded thinning pass cannot
            // contain a tip where two cardinal neighbours remain.
            if v == 0 || skel[i - 1] + skel[i + 1] + skel[i - stride] + skel[i + stride] >= 2 {
                continue;
            }
            let mut adjacent = skeleton_neighbors(&skel, i, stride).into_iter().flatten();
            let Some(mut at) = adjacent.next() else {
                continue;
            };
            if adjacent.next().is_some() {
                continue;
            }
            // Estimate the outgoing tangent over several steps, stopping at a
            // junction or sharp turn so a nearby corner cannot rotate the tip.
            let start = point(i);
            let mut previous = i;
            let mut support = 1;
            while support < 10 {
                let mut next = skeleton_neighbors(&skel, at, stride)
                    .into_iter()
                    .flatten()
                    .filter(|&j| j != previous);
                let Some(j) = next.next() else { break };
                if next.next().is_some()
                    || point(at).delta(start).dot(point(j).delta(point(at))) <= 0.
                {
                    break;
                }
                previous = at;
                at = j;
                support += 1;
            }
            let dir = start.delta(point(at)).unit();
            // Thinning shortens thick strokes. Measure the gap from the ink cap,
            // not the skeleton endpoint.
            let mut pos = start;
            for d in 1..=64 {
                let p = start.along(dir, d as f64 / dir.span());
                let Some(j) = p.index(self.w, self.h) else {
                    break;
                };
                if self.mask[j] != 0 {
                    break;
                }
                pos = Point((j % self.w) as f64, (j / self.w) as f64);
            }
            if pos
                .along(dir, 1. / dir.span())
                .index(self.w, self.h)
                .is_some()
            {
                tips.push(Tip {
                    pos,
                    dir,
                    support,
                    partner: None,
                    parallel: false,
                });
            }
        }
        tips
    }

    // Hermite interpolation preserves the tangent of each end. Sampling at
    // four points per pixel keeps the barrier 8-connected for a 4-way fill.
    fn bridge(&self, a: &Tip, b: &Tip, path: &mut Vec<usize>) -> bool {
        path.clear();
        let v = b.pos.delta(a.pos);
        let len = v.length();
        let n = (len * 4.).ceil() as usize;
        for k in 1..n {
            let t = k as f64 / n as f64;
            let p = a
                .pos
                .along(v, t * t * (3. - 2. * t))
                .along(a.dir, len * t * (1. - t) * (1. - t))
                .along(b.dir, len * t * t * (1. - t));
            let Some(i) = p.index(self.w, self.h) else {
                return false;
            };
            if self.mask[i] == 0 {
                if p.delta(a.pos).span() > 1. && p.delta(b.pos).span() > 1. {
                    return false;
                }
            } else if path.last() != Some(&i) {
                path.push(i);
            }
        }
        !path.is_empty()
    }

    // A lone tip may meet the side of a continuous stroke. Require ink on
    // both sides of the ray, rejecting isolated dots and grazing contacts.
    fn extend(&self, tip: &Tip, edge: bool, path: &mut Vec<usize>) -> bool {
        path.clear();
        if tip.support < 2 {
            return false;
        }
        for step in 1..=self.reach {
            let p = tip.pos.along(tip.dir, step as f64 / tip.dir.span());
            let Some(i) = p.index(self.w, self.h) else {
                // Only close into the rim, never sideways along it. The
                // skeleton of a clipped solid can graze the canvas edge.
                let crosses_x = p.0 <= -0.5 || p.0 >= self.w as f64 - 0.5;
                let normal = if crosses_x { tip.dir.0 } else { tip.dir.1 };
                return edge && !tip.parallel && !path.is_empty() && normal.abs() >= 0.5;
            };
            if self.mask[i] == 0 {
                if path.is_empty() {
                    return false;
                }
                let normal = Point(-tip.dir.1, tip.dir.0);
                let mut sides = [false; 2];
                let (x, y) = (i % self.w, i / self.w);
                for yy in y.saturating_sub(2)..=(y + 2).min(self.h - 1) {
                    for xx in x.saturating_sub(2)..=(x + 2).min(self.w - 1) {
                        if self.mask[yy * self.w + xx] == 0 {
                            let off = Point(xx as f64 - x as f64, yy as f64 - y as f64).dot(normal);
                            if off.abs() >= 1. {
                                sides[usize::from(off > 0.)] = true;
                            }
                        }
                    }
                }
                return sides == [true, true];
            }
            path.push(i);
        }
        false
    }
}

pub(super) fn connect(
    mask: &[u8],
    w: usize,
    h: usize,
    gap: usize,
    edge: bool,
    mut mark: impl FnMut(usize),
) {
    let reach = gap + 1;
    let drawing = Drawing { mask, w, h, reach };
    let mut tips = drawing.tips();
    let mut bins = HashMap::<(i32, i32), Vec<usize>>::new();
    let mut path = Vec::new();
    // Rank facing pairs by tangent continuity and distance. Search just the
    // surrounding bins and accept mutual best matches only.
    for i in 0..tips.len() {
        let (earlier, now) = tips.split_at_mut(i);
        let a = &mut now[0];
        let cell = (
            (a.pos.0 as usize / reach) as i32,
            (a.pos.1 as usize / reach) as i32,
        );
        for y in cell.1 - 1..=cell.1 + 1 {
            for x in cell.0 - 1..=cell.0 + 1 {
                let Some(indices) = bins.get(&(x, y)) else {
                    continue;
                };
                for &j in indices {
                    let b = &mut earlier[j];
                    let v = b.pos.delta(a.pos);
                    if v.span() > reach as f64 || v.span() < 2. {
                        continue;
                    }
                    let unit = v.unit();
                    let (da, db) = (a.dir.dot(unit), -b.dir.dot(unit));
                    if a.dir.dot(b.dir) > 0.8 && da.abs() < 0.65 {
                        a.parallel = true;
                        b.parallel = true;
                    }
                    let short_corner = v.span() == 2. && da.max(db) > 0.98 && da.min(db) >= 0.;
                    if !short_corner && (da.min(db) < 0.40 || da + db < 1.30) {
                        continue;
                    }
                    let score = v.length() * (1. + (2. - da - db) * 2.);
                    if a.partner.is_some_and(|(_, s)| s <= score)
                        && b.partner.is_some_and(|(_, s)| s <= score)
                    {
                        continue;
                    }
                    if !drawing.bridge(a, b, &mut path) {
                        continue;
                    }
                    if a.partner.is_none_or(|(_, s)| score < s) {
                        a.partner = Some((j, score));
                    }
                    if b.partner.is_none_or(|(_, s)| score < s) {
                        b.partner = Some((i, score));
                    }
                }
            }
        }
        bins.entry(cell).or_default().push(i);
    }
    for (i, a) in tips.iter().enumerate() {
        if let Some((j, _)) = a.partner {
            let b = &tips[j];
            if b.partner.is_some_and(|(id, _)| id == i) {
                if i > j && drawing.bridge(a, b, &mut path) {
                    path.iter().copied().for_each(&mut mark);
                }
                continue;
            }
        }
        if drawing.extend(a, edge, &mut path) {
            path.iter().copied().for_each(&mut mark);
        }
    }
}
