//! Offline coverage calibration for the level-one filter. No training data is
//! needed to build or run the app. See tools/fit_edge_coverage.py.
#[path = "../src/cpu_filters/edge_coverage/geometry.rs"]
mod geometry;
#[path = "../src/cpu_filters/edge_coverage/shoulder.rs"]
mod shoulder;
#[path = "../src/cpu_filters/edge_coverage/statistics.rs"]
mod statistics;

use misa_rin_engine::brush_math::effective_spacing_2d;
use misa_rin_engine::cpu_brush::{cpu_brush_draw_dabs_wash, BrushDab, FlatBrushWashStore};
#[cfg(not(target_family = "wasm"))]
use rayon::prelude::*;
use std::f32::consts::PI;
use std::io::{BufWriter, Write};

const N: usize = 80;

// Each drawing has a private deterministic stream so parallel scheduling
// cannot change the sample order or the synthetic ink.

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }
    fn u(&mut self) -> f32 {
        (self.next() >> 8) as f32 * (1.0 / 16777216.0)
    }
    fn f(&mut self, l: f32, h: f32) -> f32 {
        l + (h - l) * self.u()
    }
    fn angle(&mut self) -> f32 {
        self.f(-PI, PI)
    }
    fn diam(&mut self) -> f32 {
        match self.next() % 10 {
            0 => self.f(0.7, 2.),
            1..=5 => self.f(1.7, 5.5),
            6..=8 => self.f(5.5, 10.5),
            _ => self.f(10.5, 22.),
        }
    }
}

#[derive(Clone, Copy)]
struct Path {
    x: f32,
    y: f32,
    theta: f32,
    bend: f32,
    diam: f32,
    wave: f32,
    freq: f32,
    phase: f32,
    start: f32,
    end: f32,
}

impl Path {
    fn sample(&self, t: f32) -> (f32, f32, f32) {
        let (s, c) = self.theta.sin_cos();
        let (dx, dy) = if self.bend.abs() < 0.0001 {
            (t, 0.)
        } else {
            let a = self.bend * t;
            (a.sin() / self.bend, (1. - a.cos()) / self.bend)
        };
        let d = self.diam * (1. + self.wave * (self.freq * t + self.phase).sin());
        (
            self.x + dx * c - dy * s,
            self.y + dx * s + dy * c,
            d.max(0.18),
        )
    }

    fn draw(self, dst: &mut [u32], pencil: bool) {
        let mut dabs = Vec::new();
        self.stamps(&mut dabs, pencil);
        paint(dst, N, &dabs, pencil);
    }

    fn stamps(self, dabs: &mut Vec<BrushDab>, pencil: bool) {
        let fade = if pencil { 0.65 } else { 1. };
        let mut t = self.start;
        while t <= self.end {
            let (x, y, d) = self.sample(t);
            let mut p = BrushDab::simple_circle(x, y, d);
            p.hfade = fade;
            p.vfade = fade;
            dabs.push(p);
            t += effective_spacing_2d(d, d, pencil, 0.8, 0.12, false, 1.).0;
        }
    }

    fn rand(r: &mut Rng) -> Self {
        let x = r.f(28., 52.);
        let y = r.f(28., 52.);
        let theta = match r.next() % 10 {
            0 | 1 => r.f(-0.15, 0.15) + ((r.next() % 4) as f32) * PI / 2.,
            2 => r.f(-0.05, 0.05) + PI / 4.,
            _ => r.angle(),
        };
        let bend = match r.next() % 10 {
            0..=3 => 0.,
            4..=7 => r.f(-0.026, 0.026),
            8 => r.f(-0.06, 0.06),
            _ => r.f(-0.128, 0.128),
        };
        let diam = r.diam();
        let wave = if r.u() < 0.48 { 0. } else { r.f(0.1, 0.94) };
        let freq = r.f(0.03, 0.115);
        let phase = r.angle();
        let len = if bend == 0. {
            65.
        } else {
            (PI / bend.abs()).min(65.)
        };
        let start = if r.u() < 0.25 { r.f(-26., 4.) } else { -len };
        let end = if r.u() < 0.25 { r.f(5., 27.) } else { len };
        Self {
            x,
            y,
            theta,
            bend,
            diam,
            wave,
            freq,
            phase,
            start,
            end,
        }
    }
}

// Match the round tips, spacing and Wash compositor of cel.mrb and pencil.mrb.
fn paint(dst: &mut [u32], n: usize, dabs: &[BrushDab], pencil: bool) {
    let mut wash = FlatBrushWashStore::from_pixels(dst, n as u32, n as u32);
    cpu_brush_draw_dabs_wash(
        dst,
        n as u32,
        n as u32,
        dabs,
        0xFF000000,
        1.,
        0,
        pencil as u32,
        false,
        true,
        None,
        None,
        false,
        10.,
        0.6,
        0.,
        0.,
        0,
        &mut wash,
    );
}

fn brush_pair(id: u64) -> Vec<u8> {
    let mut r = Rng(id.wrapping_add(73).wrapping_mul(0xa0761d6478bd642f));
    r.next();
    let mut pencil = [0; N * N];
    let mut cel = [0; N * N];
    let path = Path::rand(&mut r);
    let mut paths = vec![path];
    match r.next() % 10 {
        0 | 1 => {
            paths.push(Path::rand(&mut r));
            if r.u() < 0.35 {
                paths.push(Path::rand(&mut r));
            }
        }
        2 => {
            let p = Path::rand(&mut r);
            let (s, c) = path.theta.sin_cos();
            let gap = (path.diam + p.diam) * 0.5 + r.f(0.5, 6.);
            paths.push(Path {
                x: path.x + s * gap,
                y: path.y - c * gap,
                theta: path.theta + r.f(-0.13, 0.13),
                bend: path.bend,
                ..p
            })
        }
        3 => {
            let p = Path::rand(&mut r);
            paths[0].end = 0.;
            paths.push(Path {
                start: 0.,
                x: path.x,
                y: path.y,
                diam: path.diam,
                wave: path.wave,
                freq: path.freq,
                phase: path.phase,
                ..p
            })
        }
        _ => {}
    }
    for p in paths {
        p.draw(&mut pencil, true);
        p.draw(&mut cel, false);
    }
    let mut result = Vec::with_capacity(2 * N * N);
    result.extend(pencil.iter().chain(cel.iter()).map(|&p| (p >> 24) as u8));
    result
}

// A centred edge needs no pencil-tip compensation. Use 12x12 subpixel
// integration of a band, a ring or a single boundary as its target.
fn area_pair(seed: u64) -> Vec<u8> {
    let mut r = Rng(seed.wrapping_mul(0xd1342543de82ef95));
    let (cx, cy) = (r.f(29., 51.), r.f(29., 51.));
    let (a, b) = (if r.u() < 0.2 {
        r.f(-0.11, 0.11)
    } else {
        r.angle()
    })
    .sin_cos();
    let radius = if r.u() < 0.55 { 0. } else { r.f(8., 150.) };
    let half = if r.u() < 0.35 { 0. } else { r.f(0.45, 5.5) };
    let f = |x: f32, y: f32| {
        let u = x - cx;
        let v = y - cy;
        let d = if radius == 0. {
            a * u + b * v
        } else {
            ((u + a * radius).powi(2) + (v + b * radius).powi(2)).sqrt() - radius
        };
        if half > 0. {
            d.abs() - half
        } else {
            d
        }
    };
    let mut data = vec![0; 2 * N * N];
    for i in 0..N * N {
        let x = (i % N) as f32;
        let y = (i / N) as f32;
        let d = f(x, y);
        let mask = if d < 0. { 255 } else { 0 };
        data[i + N * N] = mask;
        if d.abs() > 0.71 {
            data[i] = mask;
            continue;
        }
        let mut hits = 0;
        for u in 0..12 {
            for v in 0..12 {
                hits += i32::from(f(x + (u as f32 - 5.5) / 12., y + (v as f32 - 5.5) / 12.) < 0.);
            }
        }
        data[i] = ((hits * 255 + 72) / 144) as u8;
    }
    data
}

fn examples(id: u64) -> Vec<u8> {
    // Cel, scan on paper (gray <= 184), scan on transparent ink, alpha
    // binarization at 128, and a point-sampled geometric colour boundary.
    let kind = match id % 16 {
        0..=5 => 0,
        6..=9 => 1,
        10 => 2,
        11..=12 => 3,
        _ => 4,
    };
    let data = if kind == 4 {
        area_pair(id)
    } else {
        brush_pair(id)
    };
    let (reference, cel) = data.split_at(N * N);
    let mask: Vec<_> = (0..N * N)
        .map(|i| match kind {
            1 => reference[i] >= 71,
            2 => reference[i] > 0,
            3 => reference[i] >= 128,
            _ => cel[i] > 0,
        })
        .collect();
    let mut bytes = Vec::new();
    let mut rng = Rng(id + 101);
    for y in 6..N - 6 {
        for x in 6..N - 6 {
            let i = y * N + x;
            if mask[i] == mask[i + 1]
                && mask[i] == mask[i - 1]
                && mask[i] == mask[i + N]
                && mask[i] == mask[i - N]
                && mask[i] == mask[i + N + 1]
                && mask[i] == mask[i + N - 1]
                && mask[i] == mask[i - N + 1]
                && mask[i] == mask[i - N - 1]
            {
                continue;
            }
            if rng.u() > 0.4 {
                continue;
            }
            let differs = |a: i32, b: i32| {
                mask[(y as i32 + b).clamp(0, N as i32 - 1) as usize * N
                    + (x as i32 + a).clamp(0, N as i32 - 1) as usize]
                    != mask[i]
            };
            let (features, _, _) = geometry::describe(differs, differs);
            for value in features {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&[kind, reference[i], mask[i] as u8, 0]);
        }
    }
    bytes
}

// Larger mixed drawings for the source profile estimator. Each trajectory
// yields four histograms in cel, white scan, transparent scan, binary order.
fn profiles(seed: u64) -> Vec<u8> {
    let mut rng = Rng((seed + 4571).wrapping_mul(0x9e3779b97f4a7c15));
    rng.next();
    let size = [192, 256, 384, 512][(rng.next() % 4) as usize];
    let scale = rng.f(0.5, 1.8);
    let family = seed % 14;
    let fixed = rng.f(1., 9.);
    let axis = 9.0 * rng.angle();
    let count = match family {
        0 => 6 + (rng.next() % 14) as usize,
        _ => (rng.f(0.070, 0.24) * size as f32) as usize,
    };
    let mut hard = vec![];
    let mut soft = vec![];
    for _ in 0..count {
        let len = rng.f(0.1, 0.67) * size as f32;
        let diam = match family {
            1 => fixed,
            2 => 1. + (rng.next() % 9) as f32,
            3 => rng.f(1., 2.6),
            4 => rng.f(4.2, 11.),
            5 => rng.f(1., 9.),
            _ => rng.f(1.2, 5.3) * scale,
        };
        let theta = match family {
            6 => axis + rng.f(-0.14, 0.14),
            7 => rng.f(-0.21, 0.21),
            _ => rng.angle(),
        };
        let bend = if rng.u() < 0.2 {
            0.
        } else {
            rng.f(-2.75, 2.75) / len
        };
        let taper = match family {
            1..=5 => 0.,
            8 => rng.f(0.64, 0.93),
            _ => rng.f(0.12, 0.92),
        };
        let path = Path {
            x: rng.u() * size as f32,
            y: rng.u() * size as f32,
            theta,
            bend,
            diam: diam / (1. + taper),
            wave: taper,
            freq: rng.f(3.4, 7.) / len,
            phase: rng.f(0.8, 2.35),
            start: -0.5 * len,
            end: 0.5 * len,
        };
        path.stamps(&mut hard, false);
        path.stamps(&mut soft, true);
    }
    encode(size, &hard, &soft)
}

// Long single strokes, overlapping strips and wide tapers need separate
// calibration: at these scales the full diameter is visible only when
// both contours are followed farther than the 3x3/5x5 stencils.
fn tiny(seed: u64) -> Vec<u8> {
    varied(seed, false)
}
fn shoulders(seed: u64) -> Vec<u8> {
    varied(seed, true)
}
fn varied(seed: u64, wide: bool) -> Vec<u8> {
    let mut rng = Rng((seed + if wide { 819217 } else { 713499 }).wrapping_mul(0xdbe6d5d5fe4cce2f));
    rng.next();
    let size = [224, 256, 320, 448][(rng.next() % 4) as usize];
    let f = seed % 6;

    let fixed = if wide { rng.f(6., 54.) } else { rng.f(1., 9.) };
    let max = if wide {
        rng.f(10., 56.)
    } else {
        rng.f(1., 11.)
    };
    let axis = if rng.u() < 0.5 {
        if rng.u() < 0.5 {
            0.
        } else {
            PI * 0.5
        }
    } else {
        rng.angle()
    };
    let count = match f {
        0 | 1 | 4 => 1,
        2 | 5 => 2 + rng.next() as usize % 4,
        _ => (size as f32 * rng.f(0.36, 1.1) / max).ceil() as usize,
    };
    let mut hard = vec![];
    let mut soft = vec![];
    let uniform = rng.u() < 0.4;
    let parallel = rng.u() < 0.48;
    let round = rng.u() < 0.6;
    for _ in 0..count {
        let len = rng.f(0.38, 0.96) * size as f32;
        let mut diam = match f {
            2 | 3 => fixed,
            0 | 1 | 4 => {
                if wide {
                    rng.f(8., max)
                } else {
                    rng.f(0.75, max)
                }
            }
            _ => rng.f(1.1, max),
        };
        if round {
            diam = diam.round();
        }
        let theta = if parallel {
            axis + rng.f(-0.22, 0.22)
        } else {
            rng.angle()
        };
        let bend = if rng.u() < 0.2 {
            0.
        } else {
            rng.f(-2.2, 2.2) / len
        };
        let taper = if uniform || rng.u() < 0.2 {
            0.
        } else {
            rng.f(0.16, 1.)
        };
        let mid = size as f32 * 0.5;
        let limit = if count == 1 { 0.16 } else { 0.85 } * mid;
        let path = Path {
            x: mid + rng.f(-limit, limit),
            y: mid + rng.f(-limit, limit),
            theta,
            bend,
            diam: diam / (1. + taper),
            wave: taper,
            freq: rng.f(3.4, 6.9) / len,
            phase: rng.f(1., 2.2),
            start: -0.5 * len,
            end: 0.5 * len,
        };
        path.stamps(&mut hard, false);
        path.stamps(&mut soft, true);
    }
    encode(size, &hard, &soft)
}

// Elliptical arcs and changing curvature, including pressure tapers and
// the final pen-up stamp. Walk the curve by distance for both presets.
fn pressure(seed: u64) -> Vec<u8> {
    let mut rng = Rng((seed + 314476).wrapping_mul(0x69ee14ac8453d95b));
    rng.next();
    let size = [224, 320, 360, 448][(rng.next() % 4) as usize];
    let style = seed % 24;
    let broad = matches!(style, 0..=4 | 20..=23);
    let single = matches!(style, 0..=3 | 5..=9 | 16..=18 | 20 | 21);
    let count = if single {
        1
    } else if broad {
        2 + rng.next() % 6
    } else {
        6 + rng.next() % 22
    };
    let pressure_drawing = rng.u() < 0.67;
    let snap = rng.u() < 0.56;
    let mut hard = vec![];
    let mut soft = vec![];
    let fixed = rng.f(1.1, 9.4);
    for _ in 0..count {
        let width = match style {
            0..=4 | 20..=23 => rng.f(9., 55.),
            // Include isolated hairlines at each half-pixel setting.
            16..=19 => 1. + 0.5 * ((seed / 24) % 3) as f32,
            5 | 10 => rng.f(1., 2.),
            6 | 11 => rng.f(1., 4.4),
            7 | 12 => fixed,
            13 | 14 => rng.f(1.2, 7.).powf(1.45),
            _ => rng.f(2., 12.),
        };
        // The editor rounds sizes below 60 px to half-pixel increments.
        let width = if snap && !(16..=19).contains(&style) {
            width.round()
        } else {
            (width * 2.).round() * 0.5
        };
        let d = size as f32;
        let spread = if single { 0.10 } else { 0.40 };
        let x = d * (0.5 + rng.f(-spread, spread));
        let y = d * (0.5 + rng.f(-spread, spread));
        let (s, c) = rng.angle().sin_cos();
        let len = d * if single {
            rng.f(0.50, 1.07)
        } else {
            rng.f(0.12, 0.60)
        };
        let wave = rng.f(-0.18, 0.18);
        let phase = rng.angle();
        let freq = rng.f(2.8, 8.4);
        let arc = rng.u() < 0.25;
        let aspect = rng.f(0.45, 1.05);
        let bend = rng.f(0.06, 0.55);
        let power = rng.f(0.46, 1.35);
        let start = rng.f(0.05, 0.55);
        let end = rng.f(0.06, 0.38);
        let taper = match style {
            20 => false,
            21 => true,
            22 | 23 => rng.u() < 0.5,
            _ => rng.u() < if pressure_drawing { 0.95 } else { 0.12 },
        };
        let path = |t: f32| {
            let a = (t - 0.5) * freq;
            let (u, v) = if arc {
                let (p, q) = (a * 0.56 + phase).sin_cos();
                (0.47 * p, 0.47 * q * aspect)
            } else {
                (t - 0.5, wave * (a + phase).sin() + bend * (t - 0.5).powi(2))
            };
            let low = start + (end - start) * t;
            let diameter = if taper {
                width * (low + (1. - low) * (PI * t).sin().max(0.).powf(power))
            } else {
                width
            };
            (
                x + len * (u * c - v * s),
                y + len * (v * c + u * s),
                diameter,
            )
        };
        let n = (len / 1.75).ceil() as usize;
        for (pencil, dabs) in [(false, &mut hard), (true, &mut soft)] {
            follow_path(dabs, pencil, n, path);
        }
    }
    encode(size, &hard, &soft)
}

// Keep residual distance across successive chords, including short chords
// which do not deposit a dab. Apply the same end-stamp rule as the editor.
fn follow_path(
    dabs: &mut Vec<BrushDab>,
    pencil: bool,
    n: usize,
    path: impl Fn(f32) -> (f32, f32, f32),
) {
    let fade = if pencil { 0.65 } else { 1. };
    let mut stamp = |x, y, d| {
        let mut dab = BrushDab::simple_circle(x, y, d);
        dab.hfade = fade;
        dab.vfade = fade;
        dabs.push(dab);
    };
    let (mut ax, mut ay, mut ad) = path(0.);
    stamp(ax, ay, ad);
    let spacing = |d| effective_spacing_2d(d, d, pencil, 0.8, 0.12, false, 1.).0;
    let mut carry = 0f32;
    for j in 1..=n {
        let (bx, by, bd) = path(j as f32 / n as f32);
        let length = (bx - ax).hypot(by - ay).max(0.0001);
        let mut distance = 0.;
        loop {
            let step = spacing(ad + (bd - ad) * distance / length);
            let next = distance + (step - carry).max(0.);
            if next > length {
                carry += length - distance;
                break;
            }
            let t = next / length;
            stamp(ax + (bx - ax) * t, ay + (by - ay) * t, ad + (bd - ad) * t);
            distance = next;
            carry = 0.;
        }
        (ax, ay, ad) = (bx, by, bd);
    }
    if carry >= (0.25 * spacing(ad)).min(0.5) {
        stamp(ax, ay, ad);
    }
}

fn encode(size: usize, hard: &[BrushDab], soft: &[BrushDab]) -> Vec<u8> {
    let mut cel = vec![0; size * size];
    let mut pencil = cel.clone();
    paint(&mut cel, size, hard, false);
    paint(&mut pencil, size, soft, true);
    let mut bytes = vec![];
    for k in 0..4 {
        let ink = |i: usize| match k {
            0 => cel[i] != 0,
            1 => pencil[i] >> 24 >= 71,
            2 => pencil[i] >> 24 > 0,
            _ => pencil[i] >> 24 >= 128,
        };
        let mut contour = shoulder::Stats::default();
        let mut stats = statistics::Stats::default();
        for y in 2..size - 2 {
            for i in y * size + 2..(y + 1) * size - 2 {
                if ink(i) {
                    let ring = statistics::ring(i, size, ink);
                    contour.interior(size, size, i - y * size, y);
                    if ring & 0x55 != 0x55 {
                        contour.add(size, size, i, y, ink);
                    }
                    if ring != 255 {
                        stats.add(i, size, ring, ink);
                    }
                }
            }
        }
        for n in contour.histogram.into_iter().chain(stats.0) {
            bytes.extend_from_slice(&u32::try_from(n).unwrap().to_le_bytes());
        }
    }
    bytes
}

fn main() -> std::io::Result<()> {
    let (size, generate): (u64, fn(u64) -> Vec<u8>) = match std::env::args().nth(1).as_deref() {
        Some("coverage") => (256, examples),
        Some("tiny") => (64, tiny),
        Some("profiles") => (64, profiles),
        Some("pressure") => (192, pressure),
        Some("shoulders") => (64, shoulders),
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "expected coverage, tiny, profiles, shoulders or pressure",
            ))
        }
    };
    let mut out = BufWriter::new(std::io::stdout().lock());
    for chunk in 0..128 {
        let indices = chunk * size..(chunk + 1) * size;
        #[cfg(not(target_family = "wasm"))]
        let indices = indices.into_par_iter();
        for bytes in indices.map(generate).collect::<Vec<_>>() {
            out.write_all(&bytes)?;
        }
    }
    out.flush()
}
