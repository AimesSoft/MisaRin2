//! A stroke has two slopes. Only replace the backing on the slope facing
//! the selected region. Never feed partially covered pixels back into the
//! connectivity test, even for a hairline without any fully opaque pixels.
use super::{
    antialias, distance, has_neighbor, neighbors, rgb_distance, swallow::Guides, INTERIOR,
};
use crate::blend_brush_pixel;
use std::collections::VecDeque;

pub(super) struct Boundary<'a> {
    pub width: usize,
    pub height: usize,
    pub samples: &'a [u32],
    pub selection: Option<&'a [u8]>,
    pub base: u32,
    pub tolerance: u8,
}

impl Boundary<'_> {
    pub(super) fn trace(&self, mask: &mut [u8], guides: &Guides<'_>) {
        if (self.tolerance == 255 && guides.colors.is_empty())
            || !matches!(self.base >> 24, 0 | 255)
        {
            return;
        }
        let mut front = VecDeque::new();
        for i in 0..mask.len() {
            if mask[i] == 0 && has_neighbor(mask, self.width, i, INTERIOR) {
                let guide = guides.contains(i);
                let threshold = if guide { 0 } else { self.tolerance };
                if let Some(ink) = self.coverage(mask, i, threshold, guide) {
                    mask[i] = ink;
                    front.push_back(i);
                }
            }
        }
        while let Some(i) = front.pop_front() {
            let previous = distance(self.samples[i], self.base);
            neighbors(i, self.width, mask.len(), |j| {
                if mask[j] == 0 {
                    if let Some(ink) = self.coverage(mask, j, previous, guides.contains(j)) {
                        mask[j] = ink;
                        front.push_back(j);
                    }
                }
            });
        }
    }

    fn coverage(&self, mask: &[u8], i: usize, previous: u8, guide: bool) -> Option<u8> {
        if self.selection.is_some_and(|s| s[i] == 0) {
            return None;
        }
        let pixel = self.samples[i];
        let d = distance(pixel, self.base);
        if d <= previous || d == 255 {
            return None;
        }
        let transparent = self.base >> 24 == 0;
        if !transparent && pixel >> 24 != 255 {
            return None;
        }

        // The 3x3 gradient points towards the stroke ridge. A slightly
        // wider window locates the filled side even two pixels into an AA
        // ramp. Only count the initial region so scan order cannot bias it.
        let x = i % self.width;
        let y = i / self.width;
        let (mut gx, mut gy) = (0, 0);
        let (mut fx, mut fy) = (0, 0);
        let mut peak = d;
        let mut opposite = false;
        for ny in y.saturating_sub(2)..=(y + 2).min(self.height - 1) {
            for nx in x.saturating_sub(2)..=(x + 2).min(self.width - 1) {
                let j = ny * self.width + nx;
                let dx = nx as i32 - x as i32;
                let dy = ny as i32 - y as i32;
                if mask[j] == INTERIOR {
                    fx += dx;
                    fy += dy;
                }
                if dx.abs() <= 1 && dy.abs() <= 1 && j != i {
                    let v = distance(self.samples[j], self.base);
                    // Subtracting the centre also handles clipped windows.
                    gx += dx * (i32::from(v) - i32::from(d));
                    gy += dy * (i32::from(v) - i32::from(d));
                    peak = peak.max(v);
                    if v < d && mask[j] != INTERIOR {
                        opposite = true;
                    }
                }
            }
        }
        if peak == d && !opposite && !guide {
            return None; // a flat area of a different colour
        }
        if (fx != 0 || fy != 0) && gx * fx + gy * fy > 0 {
            return None;
        }

        if transparent {
            Some(d)
        } else {
            self.opaque_ramp(i, d)
        }
    }

    // On a flattened layer the stroke opacity isn't stored separately.
    // Follow increasing contrast to the local ink colour and verify that
    // the sample really is a mixture of that ink and the old background.
    fn opaque_ramp(&self, start: usize, d: u8) -> Option<u8> {
        let mut pos = start;
        let mut contrast = d;
        for _ in 0..8 {
            let x = pos % self.width;
            let y = pos / self.width;
            let last = pos;
            let mut flat = 0;
            let mut graded = false;
            for ny in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                    let j = ny * self.width + nx;
                    let c = self.samples[j];
                    if c == self.samples[last] {
                        flat += 1;
                        continue;
                    }
                    graded |= c != self.base && c >> 24 != 0;
                    if c >> 24 != 255 {
                        continue;
                    }
                    let next = rgb_distance(c, self.base);
                    if next > contrast {
                        contrast = next;
                        pos = j;
                    }
                }
            }
            if pos == last || contrast == 255 {
                if pos == start && (!graded || flat >= 3) {
                    return None;
                }
                let ink = (u32::from(d) * 255 + u32::from(contrast) / 2) / u32::from(contrast);
                let expected = mix(self.base, self.samples[pos], ink);
                if rgb_distance(expected, self.samples[start]) > 1 {
                    return None;
                }
                if contrast == 255 || flat >= 3 {
                    return Some(ink as u8);
                }
                // A subpixel stroke may never reach solid ink. Treating its
                // darkest sample as opaque would retain the previous backing.
                // Find the least ink that keeps every channel in gamut.
                return minimum_ink(self.base, self.samples[start]);
            }
        }
        None // a continuous gradient, not a local line edge
    }
}

fn minimum_ink(base: u32, sample: u32) -> Option<u8> {
    let mut ink = 0;
    for shift in [0, 8, 16] {
        let b = (base >> shift) & 255;
        let p = (sample >> shift) & 255;
        if b != p {
            let range = if p < b { b } else { 255 - b };
            ink = ink.max((255 * p.abs_diff(b)).div_ceil(range));
        }
    }
    (ink < 255).then_some(ink as u8)
}

pub(super) fn underpaint(pixel: u32, base: u32, fill: u32, ink: u8) -> u32 {
    // Reference ink can be on another layer. Don't bake any of its colour
    // into a blank destination, and keep the actual active-layer opacity.
    if pixel == base || pixel >> 24 == 0 {
        return fill;
    }
    if base >> 24 == 0 {
        return blend_brush_pixel(fill, pixel, (pixel >> 24) as f32 / 255., 0, 0, false);
    }
    if base >> 24 != 255 || pixel >> 24 != 255 {
        return pixel;
    }
    // P = ink * foreground + (1-ink) * base. Substitute the new backing
    // in premultiplied space, including when the replacement is transparent.
    let ink = u32::from(ink);
    let backing = ((255 - ink) * (fill >> 24) + 127) / 255;
    let alpha = ink + backing;
    if alpha == 0 {
        return 0;
    }
    let mut out = alpha << 24;
    for shift in [0, 8, 16] {
        let channel = |c: u32| (c >> shift) & 255;
        let value = (channel(pixel) * 255).saturating_sub(channel(base) * (255 - ink))
            + channel(fill) * backing;
        out |= ((value + alpha / 2) / alpha).min(255) << shift;
    }
    out
}

/// Smooth new hard steps only. Existing pencil coverage is already resolved.
/// Never average the composite image or write on the other side of a line.
#[allow(clippy::too_many_arguments)]
pub(super) fn smooth(
    mask: &[u8],
    width: usize,
    height: usize,
    i: usize,
    level: u8,
    pixels: &[u32],
    reference: Option<&[u32]>,
    selection: Option<&[u8]>,
    fill: u32,
) -> u32 {
    let mut other = None;
    let mut hard = true;
    neighbors(i, width, mask.len(), |j| match mask[j] {
        INTERIOR => {}
        0 => {
            let color = pixels[j];
            if other.is_some_and(|c| c != color)
                || !matches!(color >> 24, 0 | 255)
                || selection.is_some_and(|s| s[j] == 0)
                || reference.is_some_and(|s| s[j] != color)
            {
                hard = false;
            }
            other = Some(color);
        }
        _ => hard = false,
    });
    match other {
        Some(color) if hard && color != fill => {
            let weight = antialias::coverage(mask, width, height, i, level);
            mix(color, fill, u32::from(weight))
        }
        _ => fill,
    }
}

pub(super) fn mix(a: u32, b: u32, weight: u32) -> u32 {
    let left = (a >> 24) * (255 - weight);
    let right = (b >> 24) * weight;
    let sum = left + right;
    if sum < 128 {
        return 0;
    }
    let mut out = ((sum + 127) / 255) << 24;
    for shift in [0, 8, 16] {
        let value = ((a >> shift) & 255) * left + ((b >> shift) & 255) * right;
        out |= ((value + sum / 2) / sum) << shift;
    }
    out
}
