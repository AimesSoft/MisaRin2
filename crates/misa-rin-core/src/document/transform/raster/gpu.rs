//! GPU reconstruction of the transformed surface. Keep the stroke graph,
//! snapped endpoints, selection clipping and ambiguous contours on the CPU.
use super::*;
use misa_rin_creative::gpu_compute::{bytemuck, shared, wgpu::Buffer};

const KERNEL: &str = include_str!("surface.wgsl");

pub(super) fn ready() -> bool {
    use crate::document::gpu_pixels::Warmup;
    static WARMUP: Warmup = Warmup::new();
    WARMUP.ready(KERNEL, "surface", 4)
}

// These hidden-RGB values are escaped by the shader if they occur in a
// constant tile. Mixed pixels always have nonzero alpha or zero RGB.
pub(super) const OUTSIDE: u32 = 1;
pub(super) const RECHECK: u32 = 2;

pub(super) struct Input {
    pixels: Weak<Vec<u32>>,
    colors: Buffer,
    flags: Buffer,
}

pub(super) fn sample(
    analysis: &Analysis,
    plane: &Arc<Vec<u32>>,
    art: &LineArt,
    (w, h): (usize, usize),
    (l, t, r, b): (u32, u32, u32, u32),
    inv: Affine2D,
    replace: bool,
) -> Option<Vec<u32>> {
    let gpu = shared()?;
    let (width, height) = (r.checked_sub(l)?, b.checked_sub(t)?);
    let size = u64::from(width.checked_mul(height)?) * 4;
    let upload = std::mem::size_of_val(plane.as_slice()) as u64
        + plane.len().div_ceil(16) as u64 * 4
        + (width as u64 + height as u64) * 16;
    if size == 0
        || 2 * (size + upload) > crate::document::gpu_pixels::MAX_TEMP_BYTES
        || gpu.limits.max_storage_buffers_per_shader_stage < 4
        || size > u64::from(gpu.limits.max_storage_buffer_binding_size)
    {
        return None;
    }
    // Keep the integral and sub-pixel parts separate. Converting a 16K
    // canvas coordinate to f32 directly loses nearly 1/1000 of a texel.
    let mut axes = Vec::with_capacity((width + height) as usize);
    let mut split = |x: f64, y: f64| -> Option<()> {
        if !x.is_finite() || !y.is_finite() || x.abs() > 4_000_000. || y.abs() > 4_000_000. {
            return None;
        }
        axes.push([
            x.floor() as f32,
            y.floor() as f32,
            (x - x.floor()) as f32,
            (y - y.floor()) as f32,
        ]);
        Some(())
    };
    for x in 0..width {
        split(x as f64 * inv.a, x as f64 * inv.b)?;
    }
    for y in t..b {
        let start = inv.transform_point(Point2::new(l as f64 + 0.5, y as f64 + 0.5));
        split(start.x - 0.5, start.y - 0.5)?;
    }
    let mut slot = analysis.1.lock().ok()?;
    if slot
        .as_ref()
        .is_none_or(|s| s.pixels.as_ptr() != Arc::as_ptr(plane))
    {
        let colors = gpu.storage(bytemuck::cast_slice(plane))?;
        let mut flags = vec![0u32; plane.len().div_ceil(16)];
        for (word, chunk) in flags.iter_mut().enumerate() {
            for i in word * 16..((word + 1) * 16).min(plane.len()) {
                let bits = u32::from(art.soft(i)) | (u32::from(art.divider(i)) << 1);
                *chunk |= bits << ((i % 16) * 2);
            }
        }
        *slot = Some(Input {
            pixels: Arc::downgrade(plane),
            colors,
            flags: gpu.storage(bytemuck::cast_slice(&flags))?,
        });
    }
    let source = slot.as_ref()?;
    let dimensions = gpu.uniform(bytemuck::cast_slice(&[
        w as u32,
        h as u32,
        width,
        u32::from(replace),
    ]))?;
    let position = gpu.storage(bytemuck::cast_slice(&axes))?;
    let output = gpu.empty(size)?;
    let pipeline = gpu.pipeline(KERNEL, "surface")?;
    let group = gpu.bind(
        &pipeline,
        &[
            &dimensions,
            &source.colors,
            &source.flags,
            &position,
            &output,
        ],
    )?;
    drop(slot);
    let mut encoder = gpu.encoder();
    gpu.dispatch(
        &mut encoder,
        &pipeline,
        &group,
        [width.div_ceil(8), height.div_ceil(8), 1],
    )?;
    let staging = gpu.readback(size)?;
    encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, size);
    gpu.submit_read(encoder, &staging, |data| {
        #[cfg(test)]
        crate::document::gpu_pixels::compare::DISPATCHED.set(true);
        bytemuck::cast_slice::<u8, u32>(data).to_vec()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_surface_agrees_with_reference_on_soft_and_categorical_pixels() {
        if shared().is_none() {
            return;
        }
        let (w, h) = (239u32, 137u32);
        let pixels = Arc::new(
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    if x < w / 2 {
                        0xff000000 | (x / 12 * 0x110000) | (y / 7 * 0x900)
                    } else {
                        i.wrapping_mul(0x86bd36ab)
                    }
                })
                .collect::<Vec<_>>(),
        );
        let raster = Raster::canvas(pixels, w, h);
        let analysis = Analysis::default();
        let art = analysis.get(&raster);
        let (w, h) = (w as usize, h as usize);
        for (scale, angle) in [(0.86, 0.126), (1.49, -0.3), (1.91, 0.01)] {
            let matrix = Affine2D::translation(9.2, 5.4)
                .mul(Affine2D::rotation(angle))
                .mul(Affine2D::scale(scale, scale));
            let plane = if scale > 1.5 {
                &raster.pixels
            } else {
                &art.surface
            };
            let inv = matrix.try_invert().unwrap();
            let rect = (4, 2, w as u32 - 5, h as u32 - 7);
            let samples =
                sample(&analysis, plane, &art, (w, h), rect, inv, false).expect("GPU transform");
            let mut checked = 0;
            for (i, &v) in samples.iter().enumerate() {
                let x = i % (rect.2 - rect.0) as usize;
                let y = i / (rect.2 - rect.0) as usize;
                let start = inv.transform_point(Point2::new(
                    rect.0 as f64 + 0.5,
                    rect.1 as f64 + y as f64 + 0.5,
                ));
                let sx = start.x + x as f64 * inv.a - 0.5;
                let sy = start.y + x as f64 * inv.b - 0.5;
                if v == RECHECK {
                    continue;
                }
                if sx <= -1. || sy <= -1. || sx >= w as f64 || sy >= h as f64 {
                    assert_eq!(v, OUTSIDE);
                    continue;
                }
                let (u, t) = (sx.floor() as isize, sy.floor() as isize);
                let mut soft = false;
                let colors = [(u, t), (u + 1, t), (u, t + 1), (u + 1, t + 1)].map(|(col, row)| {
                    if col as usize >= w || row as usize >= h {
                        return 0;
                    }
                    let idx = row as usize * w + col as usize;
                    soft |= art.soft(idx);
                    plane[idx]
                });
                let (x, y) = (sx - u as f64, sy - t as f64);
                let weights = [(1. - x) * (1. - y), x * (1. - y), (1. - x) * y, x * y];
                let cpu = if colors.iter().all(|&c| c == colors[0]) {
                    colors[0]
                } else if soft {
                    premultiplied(colors, weights)
                } else {
                    categorical(colors, weights)
                };
                assert_eq!(v, cpu, "sample {i} at ({sx},{sy})");
                checked += 1;
            }
            assert!(checked > 5000);
        }
    }

    #[test]
    fn gpu_transform_draw_retains_exact_pixels_across_a_gesture() {
        use crate::document::gpu_pixels::compare;
        if shared().is_none() {
            return;
        }
        let (w, h) = (577u32, 493u32);
        let pixels = Arc::new(
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    if x < w / 2 {
                        0xff000000 | (x / 25 * 0x110000) | (y / 20 * 0x900)
                    } else {
                        i.wrapping_mul(0x86bd36ab)
                    }
                })
                .collect::<Vec<_>>(),
        );
        let raster = Raster::canvas(pixels, w, h);
        let analysis = Analysis::default();
        for (sx, sy, angle, tx) in [
            (0.88, 1.03, -0.125, 7.25),
            (1.2, 1., 0., 7.25),
            (1.8, 1.6, 0.21, 7.25),
            (1., 1.25, 0., 4.),
        ] {
            let m = Affine2D::translation(tx, -4.)
                .mul(Affine2D::rotation(angle))
                .mul(Affine2D::scale(sx, sy));
            let draw = |enabled| {
                let mut dst = vec![0x12345678; (w * h) as usize];
                let mut target = Target {
                    pixels: &mut dst,
                    w: w as usize,
                    h: h as usize,
                    rect: (3, 5, w - 2, h - 9),
                    page: None,
                };
                compare::run(enabled, || raster.draw(&mut target, m, &analysis));
                dst
            };
            assert_eq!(
                draw(false)
                    .into_iter()
                    .zip(draw(true))
                    .position(|(a, b)| a != b),
                None,
                "scale {sx}, {sy} angle {angle}"
            );
        }
    }
}
