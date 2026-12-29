//! Shared line filter. A band contains its neighbours as well as the rows it writes.
//! All coordinates in the projection and all image-edge clamps remain frame-relative.
use super::{
    STYLIZED_INK_SRGB, STYLIZED_INK_U8, STYLIZED_PAPER_SRGB, StylizedLineSample,
    StylizedShadingParams, eval_lineart_toon_shade_srgb, linear_to_srgb3, smoothstep,
    srgb_to_linear3, toon_band,
};
use glam::Vec3;
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;

#[derive(Clone, Copy)]
struct Tone {
    srgb: [f32; 3],
    rgba: [u8; 4],
}

fn opaque(linear: Vec3) -> [u8; 4] {
    let [r, g, b] = linear_to_srgb3(linear).map(|v| (v * 255.0 + 0.5) as u8);
    [r, g, b, 255]
}

impl Tone {
    fn new(ndl: f32, visibility: f32, steps: u8) -> Self {
        let srgb = eval_lineart_toon_shade_srgb(ndl, visibility, [1.; 3], steps);
        let rgba = opaque(srgb_to_linear3(STYLIZED_PAPER_SRGB).lerp(srgb_to_linear3(srgb), 0.85));
        Self { srgb, rgba }
    }
}

#[derive(Clone, Copy)]
struct Tap {
    dx: i32,
    dy: i32,
    rim: f32,
    inner: f32,
}

/// Scratch storage for a tile or a row band, including its filter margin.
#[derive(Default)]
pub(crate) struct InkMask {
    points: Vec<Vec3>,
    values: Vec<f32>,
}

pub(crate) struct LineFilter {
    taps: Vec<Tap>,
    pub(crate) border: usize,
    half_w: f32,
    half_h: f32,
    pixel_scale: f32,
    crease_lo: f32,
    crease_hi: f32,
    paper: Vec3,
    ink: Vec3,
    tones: [Tone; 4],
    steps: u8,
    shade: bool,
    transparent: bool,
}

impl LineFilter {
    pub(crate) fn new(
        width: u32,
        height: u32,
        dpr: f32,
        focal_y: f32,
        params: StylizedShadingParams,
        transparent: bool,
    ) -> Self {
        let line_width = params.line_width.clamp(0.4, 6.0) * dpr;
        let mut taps = Vec::<Tap>::with_capacity(16);
        // Traverse opposite directions together. A neighbour shared by the
        // silhouette and crease kernels only needs one visit.
        for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
            let scale = if dx != 0 && dy != 0 {
                std::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            for (rim, radius) in [(true, line_width * 0.5), (false, line_width * 0.35)] {
                let step = radius * scale;
                for (d, w) in [
                    (step.floor() as i32, 1.0),
                    (step.floor() as i32 + 1, step.fract()),
                ] {
                    if d <= 0 || w <= 0.0 || !w.is_finite() {
                        continue;
                    }
                    let (x, y) = (dx * d, dy * d);
                    if let Some(tap) = taps.iter_mut().find(|t| t.dx == x && t.dy == y) {
                        tap.inner = w;
                    } else {
                        taps.push(Tap {
                            dx: x,
                            dy: y,
                            rim: if rim { w } else { 0. },
                            inner: if rim { 0. } else { w },
                        });
                    }
                }
            }
        }
        let border = taps
            .iter()
            .map(|t| t.dx.abs().max(t.dy.abs()) as usize)
            .max()
            .unwrap_or(0);
        let angle = params.line_threshold_deg.clamp(1., 80.);
        let crease_lo = (2.0 - 2.0 * angle.to_radians().cos()).max(1e-5);
        Self {
            taps,
            border,
            half_w: 0.5 * width as f32,
            half_h: 0.5 * height as f32,
            pixel_scale: 2.0 / (focal_y.max(0.1) * height as f32),
            crease_lo,
            crease_hi: (2.0 - 2.0 * (angle + 10.).to_radians().cos()).max(crease_lo + 1e-4),
            paper: srgb_to_linear3(STYLIZED_PAPER_SRGB),
            ink: srgb_to_linear3(STYLIZED_INK_SRGB),
            tones: [
                Tone::new(0.0, 0.0, params.toon_steps),
                Tone::new(0.0, 1.0, params.toon_steps),
                Tone::new(0.5, 1.0, params.toon_steps),
                Tone::new(1.0, 1.0, params.toon_steps),
            ],
            steps: params.toon_steps,
            shade: params.line_shade,
            transparent,
        }
    }

    /// Only penumbrae need continuous shading. The other samples use the
    /// same exact sRGB values as the scalar evaluator at each toon level.
    #[inline]
    pub(crate) fn surface_shade(&self, ndl: f32, vis: f32) -> [f32; 3] {
        if vis == 0. {
            return self.tones[0].srgb;
        }
        if vis == 1. {
            return self.tones[1 + toon_band(ndl.max(0.0), self.steps)].srgb;
        }
        eval_lineart_toon_shade_srgb(ndl, vis, [1.; 3], self.steps)
    }

    #[inline]
    fn point(&self, x: usize, y: usize, z: f32) -> Vec3 {
        let ox = (x as f32 + 0.5 - self.half_w) * self.pixel_scale;
        let oy = (self.half_h - (y as f32 + 0.5)) * self.pixel_scale;
        Vec3::new(ox * z, oy * z, -z)
    }

    #[inline]
    pub(crate) fn color(&self, covered: bool, shade_srgb: [f32; 3], line: f32) -> [u8; 4] {
        if line >= 1.0 {
            return [
                STYLIZED_INK_U8[0],
                STYLIZED_INK_U8[1],
                STYLIZED_INK_U8[2],
                255,
            ];
        }
        if !self.shade || !covered {
            if self.transparent {
                let alpha = (line * 255.0 + 0.5) as u8;
                return if alpha == 0 {
                    [0; 4]
                } else {
                    [
                        STYLIZED_INK_U8[0],
                        STYLIZED_INK_U8[1],
                        STYLIZED_INK_U8[2],
                        alpha,
                    ]
                };
            }
            if line == 0.0 {
                return self.background();
            }
        }
        let base = if self.shade && covered {
            if line == 0.0 {
                for tone in &self.tones {
                    if shade_srgb == tone.srgb {
                        return tone.rgba;
                    }
                }
            }
            self.paper.lerp(srgb_to_linear3(shade_srgb), 0.85)
        } else {
            self.paper
        };
        opaque(base.lerp(self.ink, line))
    }

    #[inline]
    pub(crate) fn background(&self) -> [u8; 4] {
        if self.transparent {
            [0; 4]
        } else {
            let [r, g, b] = STYLIZED_PAPER_SRGB.map(|c| (c * 255. + 0.5) as u8);
            [r, g, b, 255]
        }
    }

    // Silhouettes, part transitions and normal creases are symmetric. The
    // tangent-plane test can only add ink to the more distant of the two samples.
    #[inline]
    fn visit_pair(
        &self,
        tap: &Tap,
        pixels: &[StylizedLineSample],
        points: &[Vec3],
        [i, j]: [usize; 2],
        mut mark: impl FnMut(usize, f32),
    ) {
        let a = &pixels[i];
        let b = &pixels[j];
        if a.covered != b.covered {
            mark(i, tap.rim);
            mark(j, tap.rim);
            return;
        }
        if !a.covered || tap.inner == 0.0 {
            return;
        }
        if (a.part_id - b.part_id).abs() >= 0.625 {
            mark(i, tap.inner);
            mark(j, tap.inner);
            return;
        }
        let na = Vec3::from_array(a.normal_view);
        let nb = Vec3::from_array(b.normal_view);
        let dn = (na - nb).length_squared();
        if dn > self.crease_lo {
            let amount = tap.inner * smoothstep(self.crease_lo, self.crease_hi, dn);
            mark(i, amount);
            mark(j, amount);
        }
        if a.view_z != b.view_z {
            let (far, near, n, z) = if a.view_z > b.view_z {
                (i, j, na, a.view_z)
            } else {
                (j, i, nb, b.view_z)
            };
            let gap = n.dot(points[near] - points[far]);
            let scale = z.max(1e-4) * self.pixel_scale;
            if gap > scale {
                mark(far, tap.inner * smoothstep(1.0, 2.5, gap / scale));
            }
        }
    }

    pub(crate) fn build_mask(&self, image: &LineBand<'_>, mask: &mut InkMask) {
        let (w, h) = (image.width, image.height);
        let pixels = &image.samples[..w * h];
        let InkMask { points, values } = mask;
        values.clear();
        values.resize(w * h, 0.);
        points.clear();
        points.reserve(w * h);
        for (y, row) in pixels.chunks_exact(w).enumerate() {
            points.extend(
                row.iter()
                    .enumerate()
                    .map(|(x, s)| self.point(x + image.x, y + image.y, s.view_z)),
            );
        }
        // For each undirected offset traverse the two overlapping rectangles once.
        for tap in &self.taps {
            let dx = tap.dx.unsigned_abs() as usize;
            let dy = tap.dy as usize;
            if dy >= h || dx >= w {
                continue;
            }
            let shift = if tap.dx < 0 { dy * w - dx } else { dy * w + dx };
            for y in 0..h - dy {
                let start = y * w + if tap.dx < 0 { dx } else { 0 };
                for i in start..start + w - dx {
                    self.visit_pair(tap, pixels, points, [i, i + shift], |k, amount| {
                        values[k] = values[k].max(amount);
                    });
                }
            }
        }
    }

    #[inline]
    pub(crate) fn ink(&self, image: &LineBand<'_>, mask: &InkMask, x: usize, y: usize) -> f32 {
        let (w, h) = (image.width, image.height);
        let i = y * w + x;
        let mut line = mask.values[i];
        if x >= self.border && y >= self.border && x + self.border < w && y + self.border < h {
            return line;
        }
        // At the canvas boundary a clamped tap is no longer symmetric. Only
        // account for the missing direction; the valid pairs are already in the mask.
        for tap in &self.taps {
            for sign in [-1, 1] {
                let nx = x as i32 + tap.dx * sign;
                let ny = y as i32 + tap.dy * sign;
                if (nx as usize) < w && (ny as usize) < h {
                    continue;
                }
                let j = ny.clamp(0, h as i32 - 1) as usize * w + nx.clamp(0, w as i32 - 1) as usize;
                self.visit_pair(tap, image.samples, &mask.points, [i, j], |k, amount| {
                    if k == i {
                        line = line.max(amount);
                    }
                });
            }
        }
        line
    }

    /// Only the requested rectangle is emitted. Its border still participates in the stencil.
    pub(crate) fn resolve(
        &self,
        image: &LineBand<'_>,
        (x0, y0, width, height): (usize, usize, usize, usize),
        scale: usize,
    ) -> Vec<u8> {
        let row_len = width * 4;
        let mut out = vec![0; row_len * height];
        let rows = 32 / scale;
        let process = |mask: &mut InkMask, (band, dst): (usize, &mut [u8])| {
            let start = y0 + band * rows * scale;
            let y = start.saturating_sub(self.border);
            let end = (start + dst.len() / row_len * scale + self.border).min(image.height);
            let region = LineBand {
                samples: &image.samples[y * image.width..end * image.width],
                x: image.x,
                y: image.y + y,
                width: image.width,
                height: end - y,
            };
            self.build_mask(&region, mask);
            for (dy, row) in dst.chunks_exact_mut(row_len).enumerate() {
                self.row(&region, mask, x0, start - y + dy * scale, scale, row);
            }
        };
        #[cfg(not(target_family = "wasm"))]
        out.par_chunks_mut(row_len * rows)
            .enumerate()
            .for_each_init(InkMask::default, process);
        #[cfg(target_family = "wasm")]
        {
            let mut mask = InkMask::default();
            for band in out.chunks_mut(row_len * rows).enumerate() {
                process(&mut mask, band);
            }
        }
        out
    }

    /// Resolve a run of output pixels. Pixel origins are in local sample coordinates.
    pub(crate) fn row(
        &self,
        image: &LineBand<'_>,
        mask: &InkMask,
        x: usize,
        y: usize,
        scale: usize,
        out: &mut [u8],
    ) {
        Self::resolve_run(x, y, scale, out, |sx, sy| {
            let sample = &image.samples[sy * image.width + sx];
            self.color(
                sample.covered,
                sample.shade_srgb,
                self.ink(image, mask, sx, sy),
            )
        });
    }

    /// The same sample order and alpha resolve are used when relighting cached geometry.
    #[inline]
    pub(crate) fn resolve_run(
        mut x: usize,
        y: usize,
        scale: usize,
        out: &mut [u8],
        mut sample: impl FnMut(usize, usize) -> [u8; 4],
    ) {
        for dst in out.as_chunks_mut::<4>().0 {
            let a = sample(x, y);
            let rgba = if scale == 2 {
                let b = sample(x + 1, y);
                let c = sample(x, y + 1);
                let d = sample(x + 1, y + 1);
                if a == b && a == c && a == d {
                    a
                } else {
                    super::premul_box([a, b, c, d])
                }
            } else {
                a
            };
            *dst = rgba;
            x += scale;
        }
    }
}

pub(crate) struct LineBand<'a> {
    pub(crate) samples: &'a [StylizedLineSample],
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stylized_shading::downsample_rgba_2x2_premul;

    #[test]
    fn paired_occlusion_marks_only_the_far_surface_in_both_directions() {
        let filter = LineFilter::new(16, 16, 1.0, 2.5, Default::default(), true);
        for axis in [1, 16] {
            for reversed in [false, true] {
                let samples: Vec<_> = (0..256)
                    .map(|i| StylizedLineSample {
                        covered: true,
                        view_z: if (i / axis % 16 < 8) ^ reversed {
                            1.0
                        } else {
                            2.0
                        },
                        normal_view: [0.0, 0.0, 1.0],
                        ..Default::default()
                    })
                    .collect();
                let frame = LineBand {
                    samples: &samples,
                    x: 0,
                    y: 0,
                    width: 16,
                    height: 16,
                };
                let out = filter.resolve(&frame, (0, 0, 16, 16), 1);
                let center = 8 * 16 + 8;
                let (near, far) = if reversed {
                    (center, center - axis)
                } else {
                    (center - axis, center)
                };
                assert_eq!(out[near * 4 + 3], 0);
                assert_eq!(out[far * 4 + 3], 134);
            }
        }
    }

    #[test]
    fn cropped_filter_matches_full_frame_across_seams_and_canvas_edges() {
        let (w, h) = (150, 66);
        let samples: Vec<_> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                StylizedLineSample {
                    covered: x + y > 10 && (x + 2 * y) % 51 != 0,
                    view_z: if x < 128 { 1.75 } else { 1.61 },
                    normal_view: if y < 32 {
                        [0.0, 0.0, 1.0]
                    } else {
                        [0.0, 0.25, 0.96824586]
                    },
                    part_id: (x / 19) as f32,
                    shade_srgb: [0.52, 0.64, 0.76],
                }
            })
            .collect();
        let frame = LineBand {
            samples: &samples,
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        for (scale, line_width, transparent, line_shade) in [
            (1, 0.4, false, true),
            (2, 1.5, true, false),
            (2, 3.75, true, true),
            (2, 6.0, false, false),
        ] {
            let params = StylizedShadingParams {
                line_width,
                line_shade,
                ..Default::default()
            };
            let filter =
                LineFilter::new(w as u32, h as u32, scale as f32, 2.4, params, transparent);
            let full = filter.resolve(&frame, (0, 0, w, h), 1);
            let (ow, oh) = (w / scale, h / scale);
            let reference = if scale == 2 {
                downsample_rgba_2x2_premul(&full, ow as u32, oh as u32)
            } else {
                full
            };
            // 分块刚好切到深度跳变和折痕，末块延伸至画布边缘。
            let mut actual = vec![0; ow * oh * 4];
            for (left, right) in [(0usize, 128), (128, w)] {
                for (top, bottom) in [(0usize, 32), (32, 64), (64, h)] {
                    let x = left.saturating_sub(filter.border);
                    let y = top.saturating_sub(filter.border);
                    let x1 = (right + filter.border).min(w);
                    let y1 = (bottom + filter.border).min(h);
                    let data: Vec<_> = (y..y1)
                        .flat_map(|row| samples[row * w + x..row * w + x1].iter().copied())
                        .collect();
                    let tile = LineBand {
                        samples: &data,
                        x,
                        y,
                        width: x1 - x,
                        height: y1 - y,
                    };
                    let mut mask = InkMask::default();
                    filter.build_mask(&tile, &mut mask);
                    for row in top / scale..bottom / scale {
                        let start = row * ow + left / scale;
                        let end = row * ow + right / scale;
                        filter.row(
                            &tile,
                            &mask,
                            left - x,
                            row * scale - y,
                            scale,
                            &mut actual[start * 4..end * 4],
                        );
                    }
                }
            }
            assert!(actual == reference, "scale {scale}, width {line_width}");
        }
    }

    #[test]
    fn flat_tones_preserve_srgb_and_thresholds() {
        for steps in [2, 3] {
            let params = StylizedShadingParams {
                line_shade: true,
                toon_steps: steps,
                ..Default::default()
            };
            let filter = LineFilter::new(32, 32, 1.0, 2.0, params, true);
            for dot in [-1.0, 0.0, 1.0 / 3.0, 0.49999, 0.5, 2.0 / 3.0, 1.0] {
                for vis in [0.0, 0.4, 1.0] {
                    let srgb = eval_lineart_toon_shade_srgb(dot, vis, [1.0; 3], steps);
                    assert_eq!(filter.surface_shade(dot, vis), srgb);
                    let lit = filter.paper.lerp(srgb_to_linear3(srgb), 0.85);
                    assert_eq!(filter.color(true, srgb, 0.), opaque(lit));
                }
            }
        }
    }
}
