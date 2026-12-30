//! Row-local shortcuts for common dabs. Keep the original coverage function
//! at the edge and the original order for overlapping, partially opaque dabs.
use super::dab_resources::{general_samples_for_dab, BrushDab, MaskedCustomMask};
use super::primitives::*;
use std::ops::Range;

// A hard, axis-aligned two-channel stamp only reads its first channel.
// Precompute one bilinear coordinate per column and one per row. Preserve
// the sampler's f32 operation order, including at the outermost texels.
#[derive(Clone, Copy)]
struct Tap {
    lo: usize,
    hi: usize,
    t: f32,
}

#[derive(Default)]
pub(super) struct StampColumns {
    columns: Vec<Option<Tap>>,
    height: usize,
    half_h: f32,
    stride: usize,
    left: i32,
}

impl StampColumns {
    fn tap(d: f32, half: f32, n: usize, stride: usize) -> Option<Tap> {
        let u = d / half * 0.5 + 0.5;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let pos = u * (n - 1) as f32;
        let lo = pos.floor() as usize;
        Some(Tap {
            lo: lo * stride,
            hi: (lo + 1).min(n - 1) * stride,
            t: pos - lo as f32,
        })
    }

    pub(super) fn prepare(
        &mut self,
        mask: &CustomMaskView<'_>,
        dab: &BrushDab,
        left: i32,
        right: i32,
    ) {
        let w = mask.width as f32;
        let h = mask.height as f32;
        let radius = dab.diameter * 0.5;
        let half_w = radius * (w / w.max(h));
        self.height = mask.height as usize;
        self.half_h = radius * (h / w.max(h));
        self.stride = mask.width as usize * 2;
        self.left = left;
        self.columns.clear();
        self.columns.extend(
            (left..=right)
                .map(|x| Self::tap(x as f32 + 0.5 - dab.x, half_w, mask.width as usize, 2)),
        );
    }

    pub(super) fn row<'a>(&'a self, data: &'a [u8], dy: f32) -> Option<impl Fn(i32) -> f32 + 'a> {
        let y = Self::tap(dy, self.half_h, self.height, self.stride)?;
        let top = &data[y.lo..y.lo + self.stride];
        let bottom = &data[y.hi..y.hi + self.stride];
        Some(move |x| {
            let Some(col) = self.columns[(x - self.left) as usize] else {
                return 0.;
            };
            let lerp = |line: &[u8]| {
                let a = line[col.lo] as f32;
                a + (line[col.hi] as f32 - a) * col.t
            };
            let a = lerp(top);
            (a + (lerp(bottom) - a) * y.t) * (1. / 255.)
        })
    }
}

pub(super) struct Circle {
    x: f32,
    outer: f32,
    inner: f32,
}

impl Circle {
    pub(super) fn new(d: &BrushDab) -> Option<Self> {
        if d.spikes != 2
            || d.ratio != 1.
            || d.rot_cos != 1.
            || d.rot_sin != 0.
            || !(6.0..=4096.).contains(&d.diameter)
            || d.hfade != d.vfade
            || !(0.5..=1.).contains(&d.hfade)
            || d.softness != 1.
            || d.x.abs() > 65536.
            || d.y.abs() > 65536.
        {
            return None;
        }
        let r = d.diameter * 0.5;
        // Below 10 px the 3×3 grid reaches sqrt(2)/3 px from the pixel
        // center. Keep the whole boundary band on the original sampler.
        // Larger circles use a one-pixel inner AA ramp instead.
        let (outer, inner) = if d.diameter < 10. {
            (r + 0.5, r * d.hfade - 0.5)
        } else {
            (r + 0.125, (r * d.hfade).min(r - 1.) - 0.125)
        };
        Some(Self {
            x: d.x - 0.5,
            outer,
            inner,
        })
    }

    #[inline]
    pub(super) fn spans(&self, dy: f32, x0: i32, x1: i32) -> Option<(Range<i32>, Range<i32>)> {
        let chord = |r: f32| (r * r - dy * dy).max(0.).sqrt();
        let w = chord(self.outer);
        let start = x0.max((self.x - w).ceil() as i32);
        let end = x1.min((self.x + w).floor() as i32) + 1;
        if start >= end {
            return None;
        }
        let solid = if dy.abs() < self.inner {
            let i = chord(self.inner);
            let a = ((self.x - i).ceil() as i32).clamp(start, end);
            let b = (((self.x + i).floor() as i32) + 1).clamp(a, end);
            a..b
        } else {
            start..start
        };
        Some((start..end, solid))
    }
}

/// A single batch-local floating point coverage map. Do not quantize pressure,
/// center phase or angle to increase hits. Flow, color, selection, secondary
/// tips, paper and randomness are still evaluated per dab in canvas space.
pub(super) struct RepeatedTip {
    half: i32,
    side: usize,
    coverage: Vec<f32>,
}

impl RepeatedTip {
    pub(super) fn prepare(
        dabs: &[BrushDab],
        view: Option<CustomMaskView<'_>>,
        aa: u32,
    ) -> Option<Self> {
        let mask = MaskedCustomMask::TwoChannel(view?);
        let d = dabs.first()?;
        if dabs.len() < 3
            || !(8.0..=1024.0).contains(&d.diameter)
            || !dabs.iter().all(|p| {
                p.x.abs() <= 65536.
                    && p.y.abs() <= 65536.
                    && p.x - p.x.floor() == d.x - d.x.floor()
                    && p.y - p.y.floor() == d.y - d.y.floor()
                    && p.diameter == d.diameter
                    && p.ratio == d.ratio
                    && p.hfade == d.hfade
                    && p.vfade == d.vfade
                    && p.softness == d.softness
                    && p.rot_sin == d.rot_sin
                    && p.rot_cos == d.rot_cos
            })
        {
            return None;
        }
        let r = d.diameter * 0.5;
        let half = r.ceil() as i32 + 4;
        let side = 2 * half as usize + 1;
        let n = general_samples_for_dab(d, true, false, aa);
        // With non-binary subsample steps absolute canvas rounding can
        // differ between stamps. In this case use the ordinary sampler.
        if !n.is_power_of_two() {
            return None;
        }
        let mut coverage = vec![0.; side * side];
        let inv = 1. / n as f32;
        let soft = (1. - d.hfade.min(d.vfade) * d.softness).clamp(0., 1.);
        for (y, row) in coverage.chunks_exact_mut(side).enumerate() {
            let dy = (y as i32 - half) as f32 + 0.5 - (d.y - d.y.floor());
            for (x, v) in row.iter_mut().enumerate() {
                let dx = (x as i32 - half) as f32 + 0.5 - (d.x - d.x.floor());
                for j in 0..n {
                    for i in 0..n {
                        let (u, vv) = rotate_to_brush_space(
                            dx + ((i as f32 + 0.5) * inv - 0.5),
                            dy + ((j as f32 + 0.5) * inv - 0.5),
                            d.rot_sin,
                            d.rot_cos,
                        );
                        *v +=
                            mask.sample(u, if d.ratio > 1e-4 { vv / d.ratio } else { vv }, r, soft);
                    }
                }
                *v /= (n * n) as f32;
            }
        }
        Some(Self {
            half,
            side,
            coverage,
        })
    }
    #[inline]
    pub(super) fn at(&self, d: &BrushDab, x: i32, y: usize) -> f32 {
        let row = y as i32 - d.y.floor() as i32 + self.half;
        let col = x - d.x.floor() as i32 + self.half;
        self.coverage[row as usize * self.side + col as usize]
    }
}

#[inline]
pub(super) fn solid_span(dst: &mut [u32], color: u32, a: u32, erase: bool) {
    if a == 0 {
        return;
    }
    if a == 255 && !erase {
        dst.fill(color | 0xff000000);
        return;
    }
    if erase {
        for p in dst {
            *p = blend_erase_u8(*p, a);
        }
        return;
    }
    let src = color | 0xff000000;
    let scalar =
        |p: &mut u32| *p = blend_paint_u8(*p, (src >> 16) & 255, (src >> 8) & 255, src & 255, a);
    // On other targets the same scalar blend remains available.
    #[cfg(all(
        target_arch = "aarch64",
        target_feature = "neon",
        target_endian = "little"
    ))]
    let dst = {
        use std::arch::aarch64::*;
        let mut chunks = dst.chunks_exact_mut(4);
        // SAFETY: NEON is enabled and each unaligned load/store stays within
        // exactly four owned pixels. Each lane sums to at most 255*255+383.
        unsafe {
            let bias = vmull_u8(vreinterpret_u8_u32(vdup_n_u32(src)), vdup_n_u8(a as u8));
            let inv = vdup_n_u8((255 - a) as u8);
            let blend = |u| {
                let v = vaddq_u16(vmlal_u8(bias, u, inv), vdupq_n_u16(128));
                vshrn_n_u16::<8>(vaddq_u16(v, vshrq_n_u16::<8>(v)))
            };
            for chunk in &mut chunks {
                let raw = vld1q_u32(chunk.as_ptr());
                if vminvq_u32(raw) < 0xff000000 {
                    chunk.iter_mut().for_each(scalar);
                    continue;
                }
                let b = vreinterpretq_u8_u32(raw);
                let result = vcombine_u8(blend(vget_low_u8(b)), blend(vget_high_u8(b)));
                vst1q_u32(chunk.as_mut_ptr(), vreinterpretq_u32_u8(result));
            }
        }
        chunks.into_remainder()
    };
    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    let dst = {
        use std::arch::x86_64::*;
        let mut chunks = dst.chunks_exact_mut(4);
        // SAFETY: SSE2 is enabled. Each unaligned load and store is exactly
        // one four-pixel chunk. Only blend opaque destinations in parallel.
        unsafe {
            let zero = _mm_setzero_si128();
            let ones = _mm_set1_epi32(-1);
            let bias = _mm_mullo_epi16(
                _mm_unpacklo_epi8(_mm_set1_epi32(src as i32), zero),
                _mm_set1_epi16(a as i16),
            );
            let inv = _mm_set1_epi16((255 - a) as i16);
            let blend = |u| {
                let v = _mm_add_epi16(
                    _mm_add_epi16(bias, _mm_mullo_epi16(u, inv)),
                    _mm_set1_epi16(128),
                );
                _mm_srli_epi16::<8>(_mm_add_epi16(v, _mm_srli_epi16::<8>(v)))
            };
            for chunk in &mut chunks {
                let raw = _mm_loadu_si128(chunk.as_ptr().cast());
                if _mm_movemask_epi8(_mm_cmpeq_epi8(raw, ones)) & 0x8888 != 0x8888 {
                    chunk.iter_mut().for_each(scalar);
                    continue;
                }
                let result = _mm_packus_epi16(
                    blend(_mm_unpacklo_epi8(raw, zero)),
                    blend(_mm_unpackhi_epi8(raw, zero)),
                );
                _mm_storeu_si128(chunk.as_mut_ptr().cast(), result);
            }
        }
        chunks.into_remainder()
    };
    dst.iter_mut().for_each(scalar);
}

// A busy pool can delay every dab in a smudge chain. Measure the start
// of stripe zero instead of the time spent painting its pixels. Back off
// only on the submitting thread, then probe again on a later batch.
#[cfg(not(target_family = "wasm"))]
mod dispatch {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    thread_local! {
        static RETRY: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    pub(crate) struct Dispatch {
        submitted: Instant,
        late: AtomicBool,
    }
    impl Dispatch {
        pub(crate) fn begin() -> Option<Self> {
            let submitted = Instant::now();
            if RETRY.get().is_some_and(|t| t > submitted) {
                return None;
            }
            Some(Self {
                submitted,
                late: AtomicBool::new(false),
            })
        }
        #[inline]
        pub(crate) fn started(&self, stripe: usize) {
            if stripe == 0 && self.submitted.elapsed() > Duration::from_micros(150) {
                self.late.store(true, Ordering::Relaxed);
            }
        }
    }
    impl Drop for Dispatch {
        fn drop(&mut self) {
            if *self.late.get_mut() {
                RETRY.set(Some(Instant::now() + Duration::from_millis(100)));
            }
        }
    }

    #[test]
    fn a_delayed_worker_only_defers_parallel_dispatch_temporarily() {
        RETRY.set(None);
        let mut job = Dispatch::begin().unwrap();
        job.submitted -= Duration::from_millis(1);
        job.started(0);
        drop(job);
        assert!(Dispatch::begin().is_none());
        RETRY.set(Some(Instant::now()));
        assert!(Dispatch::begin().is_some());
        RETRY.set(None);
    }
}
#[cfg(not(target_family = "wasm"))]
pub(super) use dispatch::Dispatch;

#[cfg(not(target_family = "wasm"))]
pub(super) fn stripes(
    dabs: &[BrushDab],
    width: usize,
    height: usize,
    complex: bool,
    supersampled_mask: bool,
) -> Option<(Range<usize>, usize, Dispatch)> {
    let threshold = if complex { 32 * 1024 } else { 96 * 1024 };
    if dabs.len() > 512 || dabs.is_empty() {
        return None;
    }
    if !supersampled_mask
        && dabs.len() <= 8
        && dabs
            .iter()
            .all(|d| d.diameter < if complex { 32. } else { 96. })
    {
        return None;
    }
    let mut work = 0usize;
    let (mut start, mut end) = (height, 0usize);
    for d in dabs {
        if !d.diameter.is_finite() || d.diameter <= 0. || !d.x.is_finite() || !d.y.is_finite() {
            continue;
        }
        let r = d.diameter * 0.5 + 4.;
        let lo = ((d.y - r) as usize).min(height);
        let hi = ((d.y + r).ceil() as usize).min(height);
        start = start.min(lo);
        end = end.max(hi);
        let cols = ((d.x + r).ceil() as usize)
            .min(width)
            .saturating_sub((d.x - r) as usize);
        let samples = if supersampled_mask {
            general_samples_for_dab(d, true, false, 1) as usize
        } else {
            1
        };
        work = work.saturating_add(
            cols.saturating_mul(hi.saturating_sub(lo))
                .saturating_mul(samples * samples),
        );
    }
    if work < threshold || end.saturating_sub(start) < if supersampled_mask { 24 } else { 32 } {
        return None;
    }
    let count = rayon::current_num_threads().min(4);
    if count < 2 {
        return None;
    }
    let rows = (end - start).div_ceil(count * 2).max(12);
    Some((start..end, rows, Dispatch::begin()?))
}
