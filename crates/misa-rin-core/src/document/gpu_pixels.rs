//! Native ARGB filter passes. One upload, ping-pong for the spatial passes,
//! one readback, then the normal selection merge and undo path.
use super::{FilterKind, FilterRegion, FilterSessionState, filters};
use misa_rin_creative::gpu_compute::wgpu::Buffer;
use misa_rin_creative::gpu_compute::{bytemuck, shared};
use rayon::prelude::*;
use std::sync::{Arc, Mutex, Weak};

// Only the currently active slider can reuse the immutable uploaded layer.
// Use a process slot: graphics handles in thread-local destructors may outlive
// the driver's TLS. Other simultaneous filters can use independent buffers.
struct ColorSession {
    source: Weak<Vec<u32>>,
    input: Buffer,
    output: Buffer,
    readback: Buffer,
}
static COLOR_SOURCE: Mutex<Option<ColorSession>> = Mutex::new(None);
const MAX_CACHED_BYTES: u64 = 24 * 1024 * 1024;

// Include upload staging, both storage buffers and the readback image(s).
// Above this budget the existing software path avoids a large GPU allocation.
pub(super) const MAX_TEMP_BYTES: u64 = 320 * 1024 * 1024;

pub(super) fn finish_slider(original: &Arc<Vec<u32>>) {
    if let Ok(mut slot) = COLOR_SOURCE.try_lock()
        && slot
            .as_ref()
            .is_some_and(|s| s.source.as_ptr() == Arc::as_ptr(original))
    {
        *slot = None;
    }
}

#[cfg(test)]
pub(super) mod compare {
    use std::cell::Cell;
    thread_local! {
        pub(in crate::document) static MODE:Cell<Option<bool>>=const{Cell::new(None)};
        pub(in crate::document) static DISPATCHED:Cell<bool>=const{Cell::new(false)};
    }
    pub(in crate::document) fn run<T>(enabled: bool, f: impl FnOnce() -> T) -> T {
        MODE.set(Some(enabled));
        DISPATCHED.set(false);
        let result = f();
        MODE.set(None);
        assert_eq!(DISPATCHED.get(), enabled, "unexpected CPU fallback");
        result
    }
}

// Pipelines used directly under the gesture lock must not stall the first
// input while a graphics driver compiles them. A failed warmup leaves the
// regular software implementation in place, without retries on each dab.
pub(super) struct Warmup {
    once: std::sync::Once,
    ready: std::sync::atomic::AtomicBool,
}
impl Warmup {
    pub(super) const fn new() -> Self {
        Self {
            once: std::sync::Once::new(),
            ready: std::sync::atomic::AtomicBool::new(false),
        }
    }
    pub(super) fn ready(
        &'static self,
        source: &'static str,
        entry: &'static str,
        buffers: u32,
    ) -> bool {
        #[cfg(test)]
        if let Some(enabled) = compare::MODE.get() {
            return enabled;
        }
        use std::sync::atomic::Ordering;
        self.once.call_once(|| {
            let _ = std::thread::Builder::new()
                .name(format!("gpu-{entry}"))
                .spawn(move || {
                    if shared()
                        .filter(|gpu| gpu.limits.max_storage_buffers_per_shader_stage >= buffers)
                        .and_then(|gpu| gpu.pipeline(source, entry))
                        .is_some()
                    {
                        self.ready.store(true, Ordering::Release);
                    }
                });
        });
        self.ready.load(Ordering::Acquire)
    }
}

const FILTERS: &str = include_str!("gpu_pixels/filters.wgsl");

pub(super) fn filter(
    pixels: &[u32],
    w: u32,
    h: u32,
    session: &FilterSessionState,
    region: FilterRegion,
    original: Option<&Arc<Vec<u32>>>,
) -> Option<Vec<u32>> {
    // A small strip, an empty colour adjustment or a few tiles are cheaper on the CPU.
    let area = u64::from(w) * u64::from(h);
    let min_area = match session.kind {
        FilterKind::GaussianBlur => 65536,
        FilterKind::LineNarrow | FilterKind::FillExpand => 131072,
        FilterKind::HueSaturation | FilterKind::BrightnessContrast => {
            let affected = match region {
                FilterRegion::Full => area,
                FilterRegion::Empty => return None,
                FilterRegion::Rect(l, t, r, b) => {
                    u64::from(r.min(w).saturating_sub(l)) * u64::from(b.min(h).saturating_sub(t))
                }
            };
            if affected < area / 2 {
                return None;
            }
            if session.kind == FilterKind::BrightnessContrast {
                // A single CPU LUT pass is cheaper than sending the entire
                // layer to the device on every edit. Only use the GPU when
                // subsequent slider movements can reuse the source.
                if original.is_none() || area > MAX_CACHED_BYTES / 4 {
                    return None;
                }
                1_048_576
            } else {
                262_144
            }
        }
        _ => return None,
    };
    if area < min_area || filters::filter_is_identity(session) {
        return None;
    }
    render(pixels, w, h, session, region, original)
}

// Same three odd-width boxes as the engine. Rounding at each half pass is
// important, especially for partially transparent ink.
fn blur_radii(radius: f32) -> [u32; 3] {
    let sigma = (radius.clamp(0., 1000.) * 0.5).max(0.1);
    let variance = 12.0 * sigma * sigma;
    let mut lower = (variance / 3. + 1.).sqrt().floor() as i32;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let low = lower as f32;
    let count = ((variance - 3. * low * low - 12. * low - 9.) / (-4. * low - 4.)).round() as usize;
    std::array::from_fn(|i| ((lower - 1) / 2) as u32 + u32::from(i >= count))
}

fn render(
    pixels: &[u32],
    w: u32,
    h: u32,
    s: &FilterSessionState,
    region: FilterRegion,
    original: Option<&Arc<Vec<u32>>>,
) -> Option<Vec<u32>> {
    if w.checked_mul(h)? as usize != pixels.len() || pixels.is_empty() {
        return None;
    }
    let gpu = shared()?;
    let required = if s.kind == FilterKind::BrightnessContrast {
        3
    } else {
        2
    };
    if gpu.limits.max_storage_buffers_per_shader_stage < required {
        return None;
    }
    let bytes = std::mem::size_of_val(pixels) as u64;
    let frames = if matches!(s.kind, FilterKind::LineNarrow | FilterKind::FillExpand) {
        5
    } else {
        4
    };
    if bytes > MAX_TEMP_BYTES / frames {
        return None;
    }
    let mut cache = COLOR_SOURCE.try_lock().ok().filter(|_| {
        original.is_some()
            && bytes <= MAX_CACHED_BYTES
            && matches!(
                s.kind,
                FilterKind::HueSaturation | FilterKind::BrightnessContrast
            )
    });
    let (mut src, mut dst, readback) =
        if let (Some(slot), Some(key)) = (cache.as_deref_mut(), original) {
            if slot
                .as_ref()
                .is_none_or(|c| c.source.as_ptr() != Arc::as_ptr(key))
            {
                *slot = None;
                *slot = Some(ColorSession {
                    source: Arc::downgrade(key),
                    input: gpu.storage(bytemuck::cast_slice(pixels))?,
                    output: gpu.empty(bytes)?,
                    readback: gpu.readback(bytes)?,
                });
            }
            let c = slot.as_ref()?;
            (c.input.clone(), c.output.clone(), Some(&c.readback))
        } else {
            (
                gpu.storage(bytemuck::cast_slice(pixels))?,
                gpu.empty(bytes)?,
                None,
            )
        };
    let mut enc = gpu.encoder();
    let grid = [w.div_ceil(8), h.div_ceil(8), 1];
    let mut run = |kernel: &'static str, args: [u32; 8], groups: [u32; 3]| -> Option<()> {
        let pipeline = gpu.pipeline(FILTERS, kernel)?;
        let params = gpu.uniform(bytemuck::cast_slice(&args))?;
        let binding = if kernel == "brightness" {
            let lut = filters::brightness_lut(s).map(u32::from);
            let values = gpu.storage(bytemuck::cast_slice(&lut))?;
            gpu.bind(&pipeline, &[&params, &src, &dst, &values])?
        } else {
            gpu.bind(&pipeline, &[&params, &src, &dst])?
        };
        gpu.dispatch(&mut enc, &pipeline, &binding, groups)?;
        std::mem::swap(&mut src, &mut dst);
        Some(())
    };
    let mut fraction = 0.0;
    let mut restore_alpha = 0;
    let mut fetch_prior = false;
    match s.kind {
        FilterKind::GaussianBlur => {
            let radii = blur_radii(s.gaussian_blur_radius as f32);
            let first = radii.iter().position(|&r| r != 0)?;
            for (step, &radius) in radii.iter().enumerate().skip(first) {
                for axis in 0..2 {
                    // Each invocation carries a rolling sum over a short row or
                    // column. The work per pixel stays bounded even at 1000px.
                    let (len, lanes) = if axis == 0 { (w, h) } else { (h, w) };
                    let chunk = (radius * 2).clamp(16, 256);
                    let groups = [lanes.div_ceil(64), len.div_ceil(chunk), 1];
                    run(
                        "box_blur",
                        [
                            w,
                            h,
                            radius,
                            axis,
                            chunk,
                            u32::from(step == first && axis == 0),
                            u32::from(step == 2 && axis == 1),
                            0,
                        ],
                        groups,
                    )?;
                }
            }
        }
        FilterKind::LineNarrow | FilterKind::FillExpand => {
            let grow = s.kind == FilterKind::FillExpand;
            let radius = (if grow {
                s.fill_expand_px
            } else {
                s.line_narrow_px
            })
            .clamp(0., 20.) as f32;
            let count = radius.ceil() as u32;
            if count == 0 {
                return None;
            }
            let opaque = u32::from(pixels.iter().all(|&p| p >> 24 == 255));
            fraction = radius.fract();
            restore_alpha = opaque * 0xff000000;
            fetch_prior = fraction > 0. && count > 1;
            for i in 0..count {
                run(
                    "morphology",
                    [
                        w,
                        h,
                        u32::from(grow),
                        opaque,
                        u32::from(i == 0),
                        u32::from(i + 1 == count),
                        0,
                        0,
                    ],
                    grid,
                )?;
            }
        }
        FilterKind::HueSaturation | FilterKind::BrightnessContrast => {
            let (x, y, r, b) = match region {
                FilterRegion::Rect(x, y, r, b) => (x, y, r, b),
                FilterRegion::Full => (0, 0, w, h),
                FilterRegion::Empty => return None,
            };
            // Unchanged pixels outside a tight bounding box must retain any
            // hidden RGB. The shader copies them without running the filter.
            if s.kind == FilterKind::HueSaturation {
                if !s.hue.is_finite()
                    || !s.saturation.is_finite()
                    || !s.lightness.is_finite()
                    || s.hue.abs() > 360.
                {
                    return None;
                }
                run(
                    "hue",
                    [
                        w,
                        (s.hue as f32).to_bits(),
                        (s.saturation as f32 / 100.).to_bits(),
                        (s.lightness as f32 / 100.).to_bits(),
                        x,
                        y,
                        r,
                        b,
                    ],
                    grid,
                )?;
            } else {
                run("brightness", [w, h, 0, 0, x, y, r, b], grid)?;
            }
        }
        _ => return None,
    }
    let transient;
    let staging = if let Some(cached) = readback {
        cached
    } else {
        transient = gpu.readback(if fetch_prior { 2 * bytes } else { bytes })?;
        &transient
    };
    if fetch_prior {
        enc.copy_buffer_to_buffer(&dst, 0, staging, bytes, bytes);
    }
    enc.copy_buffer_to_buffer(&src, 0, staging, 0, bytes);
    let mut output = gpu.submit_read(enc, staging, |data| {
        let data = bytemuck::cast_slice::<u8, u32>(data);
        let (final_pixels, previous) = data.split_at(pixels.len());
        let mut result = final_pixels.to_vec();
        if fraction > 0. {
            // Last fractional iteration must use Rust's f32 rounding. Fused
            // multiply-add or fast GPU division otherwise changes edge pixels.
            let prior = if fetch_prior { previous } else { pixels };
            result
                .par_chunks_mut(4096)
                .zip(prior.par_chunks(4096))
                .for_each(|(row, from)| {
                    for (px, &before) in row.iter_mut().zip(from) {
                        let before = before | restore_alpha;
                        if before != *px {
                            *px = mix_edge(before, *px, fraction);
                        }
                    }
                });
        }
        result
    })?;
    if s.kind == FilterKind::HueSaturation {
        // Half-channel ties can round differently across GPU vendors. The
        // shader flags only these cases with an impossible change in alpha.
        output
            .par_chunks_mut(4096)
            .zip(pixels.par_chunks(4096))
            .for_each(|(row, orig)| {
                for (p, &before) in row.iter_mut().zip(orig) {
                    if *p == 0 && before >> 24 != 0 {
                        *p = filters::adjust_hsv(before, s);
                    }
                }
            });
    }
    Some(output)
}

fn mix_edge(before: u32, after: u32, t: f32) -> u32 {
    let a = (before >> 24) as f32 * (1. - t);
    let b = (after >> 24) as f32 * t;
    let sum = a + b;
    if sum < 0.5 {
        return 0;
    }
    let channel = |shift: u32| -> u32 {
        let c = ((before >> shift) & 255) as f32 * a + ((after >> shift) & 255) as f32 * b;
        (c / sum).round() as u32
    };
    ((sum.round() as u32) << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::LiveDocument;

    #[test]
    fn gpu_filters_preserve_argb_and_fractional_edges() {
        let (w, h) = (257, 137);
        let mut doc = LiveDocument::new("gpu", w, h, 0);
        let mut session = doc.begin_filter_session(FilterKind::GaussianBlur).unwrap();
        let mut pixels = Arc::new(
            (0..w * h)
                .map(|i| i.wrapping_mul(0x52476a79))
                .collect::<Vec<u32>>(),
        );
        assert!(filter(&pixels, w, h, &session, FilterRegion::Full, None).is_none());
        if shared().is_none() {
            return;
        }
        for opaque in [false, true] {
            if opaque {
                Arc::make_mut(&mut pixels)
                    .iter_mut()
                    .for_each(|x| *x |= 0xff000000);
            }
            for (kind, radius) in [
                (FilterKind::GaussianBlur, 4.),
                (FilterKind::GaussianBlur, 1000.),
                (FilterKind::LineNarrow, 0.1),
                (FilterKind::LineNarrow, 2.3),
                (FilterKind::FillExpand, 4.),
                (FilterKind::FillExpand, 1.5),
                (FilterKind::HueSaturation, 0.),
                (FilterKind::BrightnessContrast, 0.),
            ] {
                session.kind = kind.clone();
                session.line_narrow_px = radius;
                session.fill_expand_px = radius;
                session.gaussian_blur_radius = radius;
                session.hue = 163.7;
                session.saturation = -27.;
                session.lightness = 2.3;
                session.brightness = 33.;
                session.contrast = 14.;
                let rect = FilterRegion::Rect(5, 7, w - 5, h - 11);
                let cpu = filters::apply_filter_cpu(&pixels, w, h, &session, rect, None).0;
                let accelerated =
                    render(&pixels, w, h, &session, rect, Some(&pixels)).expect("GPU filter");
                assert_eq!(
                    cpu.iter().zip(accelerated).position(|(&a, b)| a != b),
                    None,
                    "{kind:?} radius {radius}, opaque {opaque}"
                );
            }
        }
    }
}
