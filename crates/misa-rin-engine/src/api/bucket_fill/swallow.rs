//! Swallowing changes the pigment of a connected guide, not its silhouette.
//! Keep the bucket's original region intact until every stroke side is known.
use super::{edge::mix, has_neighbor, INTERIOR};
use std::collections::VecDeque;

const RGB: u32 = 0x00ff_ffff;

pub(super) struct Guides<'a> {
    pub colors: &'a [u32],
    pub pixels: &'a [u32],
    pub samples: &'a [u32],
    pub start: usize,
    pub selection: Option<&'a [u8]>,
}

impl Guides<'_> {
    // Straight ARGB stores the exact guide RGB even for a 1/255 dab. When
    // sampling a white-backed composite prefer that original layer alpha.
    fn at(&self, i: usize) -> Option<(u32, u8)> {
        if self.selection.is_some_and(|s| s[i] == 0) {
            return None;
        }
        let layer = if self.pixels[i] >> 24 != 0 {
            self.pixels
        } else {
            self.samples
        };
        let p = layer[i];
        let base = layer[self.start];
        if p >> 24 == 0 || p == base {
            return None;
        }
        for &guide in self.colors {
            if p & RGB == guide & RGB {
                return Some((guide, (p >> 24) as u8));
            }
        }
        // On flattened artwork a fringe has opaque RGB between paper and
        // guide. Verify all channels instead of using a hue tolerance.
        if p >> 24 == 255 && base >> 24 == 255 {
            for &guide in self.colors {
                if let Some(weight) = flattened_coverage(base, guide, p) {
                    return Some((guide, weight));
                }
            }
        }
        None
    }

    pub(super) fn contains(&self, i: usize) -> bool {
        !self.colors.is_empty() && self.at(i).is_some()
    }

    // A diagonal pencil stroke is eight-connected, while paint is
    // four-connected. Follow the same pigment only, without propagating
    // through a differently coloured guide or a cut in the selection.
    pub(super) fn trace(&self, mask: &mut [u8], width: usize) -> Option<Vec<u8>> {
        if self.colors.is_empty() {
            return None;
        }
        let mut opacity = vec![0; mask.len()];
        let height = mask.len() / width;
        let mut queue = VecDeque::new();
        let mut found = false;
        for seed in 0..mask.len() {
            if opacity[seed] != 0
                || mask[seed] == INTERIOR
                || (mask[seed] == 0 && !has_neighbor(mask, width, seed, INTERIOR))
            {
                continue;
            }
            let Some((guide, alpha)) = self.at(seed) else {
                continue;
            };
            // A flat tint unrelated to the stroke is not a guide seed.
            if mask[seed] == 0 && alpha < 255 && self.pixels[seed] >> 24 == 255 {
                continue;
            }
            found = true;
            opacity[seed] = if mask[seed] != 0 { 255 } else { alpha };
            queue.push_back(seed);
            while let Some(i) = queue.pop_front() {
                let (x, y) = (i % width, i / width);
                for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                        let j = ny * width + nx;
                        if opacity[j] != 0
                            || self.selection.is_some_and(|sel| {
                                sel[y * width + nx] == 0 && sel[ny * width + x] == 0
                            })
                        {
                            continue;
                        }
                        if let Some((color, alpha)) = self.at(j) {
                            if color == guide {
                                opacity[j] = if mask[j] != 0 { 255 } else { alpha };
                                queue.push_back(j);
                            }
                        }
                    }
                }
            }
        }
        if !found {
            return None;
        }
        for (m, &a) in mask.iter_mut().zip(&opacity) {
            if a != 0 {
                *m = INTERIOR;
            }
        }
        Some(opacity)
    }
}

// Invert the rounded 8-bit source-over operation. A channel can admit several
// alpha values on coloured paper. Only accept coverage shared by all three.
fn flattened_coverage(base: u32, guide: u32, pixel: u32) -> Option<u8> {
    let (mut min, mut max) = (1u32, 254u32);
    for shift in [0, 8, 16] {
        let channel = |c: u32| (c >> shift) & 255;
        let (b, g, p) = (channel(base), channel(guide), channel(pixel));
        if p < b.min(g) || p > b.max(g) {
            return None;
        }
        let span = b.abs_diff(g);
        if span != 0 {
            let delta = b.abs_diff(p) * 255;
            min = min.max(delta.saturating_sub(127).div_ceil(span));
            max = max.min((delta + 127) / span);
            if min > max {
                return None;
            }
        }
    }
    Some(min.midpoint(max) as u8)
}

pub(super) fn dye(pixel: u32, base: u32, fill: u32, opacity: u8) -> u32 {
    if fill >> 24 == 0 {
        return if opacity < 255 && pixel >> 24 == 255 {
            mix(base, 0, u32::from(opacity))
        } else {
            0
        };
    }
    let rgb = fill & RGB;
    if opacity < 255 && pixel >> 24 == 255 {
        mix(base, 0xff00_0000 | rgb, u32::from(opacity))
    } else {
        (u32::from(opacity) << 24) | rgb
    }
}
