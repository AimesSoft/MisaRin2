//! Keep the authoritative inverse map in Rust, including all trigonometry.
//! The GPU performs the expensive 4×4 resampling pass on the original ink.
//! A tap outside the snapshot asks the original CPU sampler for that pixel.
//! The normal selection, alpha-lock, patch and tile installation paths follow.
use super::*;
use misa_rin_creative::gpu_compute::{bytemuck, shared, wgpu};

const KERNEL: &str = include_str!("liquify.wgsl");

pub(super) fn ready() -> bool {
    use crate::document::gpu_pixels::Warmup;
    static WARMUP: Warmup = Warmup::new();
    WARMUP.ready(KERNEL, "deform", 2)
}

pub(super) fn deform(
    field: &Field,
    pixels: &[u32],
    [l, t, r, b]: [usize; 4],
    warp: &Warp,
    output: &mut [Sample],
) -> Option<()> {
    let gpu = shared()?;
    if gpu.limits.max_storage_buffers_per_shader_stage < 2 {
        return None;
    }
    let w = r.checked_sub(l)?;
    let h = b.checked_sub(t)?;
    if w.checked_mul(h)? != output.len() || output.is_empty() {
        return None;
    }
    // A bounded halo normally covers the next brush move and all cubic taps.
    // It never grows to a copy of the whole layer on a long stylus jump.
    let x0 = l.saturating_sub(16);
    let y0 = t.saturating_sub(16);
    let x1 = (r + 16).min(field.width);
    let y1 = (b + 16).min(field.height);
    let stride = x1 - x0;
    let area = stride * (y1 - y0);
    let params = gpu.uniform(bytemuck::cast_slice(&[
        field.width as u32,
        field.height as u32,
        w as u32,
        h as u32,
        x0 as u32,
        y0 as u32,
        stride as u32,
        (y1 - y0) as u32,
    ]))?;
    let input_bytes = area as u64 * 4 + output.len() as u64 * 8;
    let bytes = output.len() as u64 * 4;
    if 2 * (input_bytes + bytes) > crate::document::gpu_pixels::MAX_TEMP_BYTES {
        return None;
    }
    let input = gpu.empty(input_bytes)?;
    {
        let mut upload =
            gpu.queue
                .write_buffer_with(&input, 0, wgpu::BufferSize::new(input_bytes)?)?;
        let (colors, coordinates) = bytemuck::try_cast_slice_mut::<u8, u32>(&mut upload)
            .ok()?
            .split_at_mut(area);
        for y in y0..y1 {
            let mut x = x0;
            while x < x1 {
                let n = (TILE - x % TILE).min(x1 - x);
                let i = (y - y0) * stride + x - x0;
                if let Some(tile) = field.tile(x, y) {
                    let k = y % TILE * TILE + x % TILE;
                    colors[i..i + n].copy_from_slice(&tile.source[k..k + n]);
                } else {
                    let k = y * field.width + x;
                    colors[i..i + n].copy_from_slice(&pixels[k..k + n]);
                }
                x += n;
            }
        }
        // Both paths publish the exact same offsets to the undo tiles.
        // Write the clamped f32 sampling coordinates directly to staging.
        coordinates
            .par_chunks_exact_mut(2 * w)
            .zip(output.par_chunks_exact_mut(w))
            .enumerate()
            .for_each(|(y, (points, row))| {
                let y = y + t;
                for (x, (pair, s)) in points.chunks_exact_mut(2).zip(row).enumerate() {
                    let x = x + l;
                    let prior = field.offset(x, y);
                    let pos = Vec2::new(x as f32, y as f32);
                    s.offset = warp.transform(field, pos, prior);
                    if s.offset == prior {
                        pair.fill(u32::MAX);
                    } else {
                        let at = (pos + s.offset).clamp(Vec2::ZERO, field.max_position());
                        pair[0] = at.x.to_bits();
                        pair[1] = at.y.to_bits();
                    }
                }
            });
    }
    let result = gpu.empty(bytes)?;
    let staging = gpu.readback(bytes)?;
    let kernel = gpu.pipeline(KERNEL, "deform")?;
    let group = gpu.bind(&kernel, &[&params, &input, &result])?;
    let mut encoder = gpu.encoder();
    gpu.dispatch(
        &mut encoder,
        &kernel,
        &group,
        [(w as u32).div_ceil(8), (h as u32).div_ceil(8), 1],
    )?;
    encoder.copy_buffer_to_buffer(&result, 0, &staging, 0, bytes);
    gpu.submit_read(encoder, &staging, |data| {
        #[cfg(test)]
        crate::document::gpu_pixels::compare::DISPATCHED.set(true);
        for (s, &pixel) in output.iter_mut().zip(bytemuck::cast_slice::<u8, u32>(data)) {
            s.pixel = pixel;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_liquify_tracks_original_tiles_and_falls_back_for_outside_samples() {
        if shared().is_none() {
            return;
        }
        let (w, h) = (251, 135);
        let doc = LiveDocument::new("liquify", w, h, 0);
        let (w, h) = (w as usize, h as usize);
        let mut field = Field::new(doc.selected_layer().unwrap(), w, h);
        let pixels = (0..w * h)
            .map(|i| (i as u32).wrapping_mul(0x35adce17))
            .collect::<Vec<u32>>();
        let mut out = vec![Sample::default(); w * h];
        for mode in [
            LiquifyMode::Push,
            LiquifyMode::Expand,
            LiquifyMode::Pinch,
            LiquifyMode::TwirlClockwise,
            LiquifyMode::TwirlCounterclockwise,
            LiquifyMode::Restore,
        ] {
            let warp = Warp {
                mode,
                center: Vec2::new(125.5, 68.25),
                delta: Vec2::new(4.3, -1.7),
                inv_r2: 1.0 / 135f32.powi(2),
                strength: 0.75,
                softness: 0.25,
            };
            deform(&field, &pixels, [0, 0, w, h], &warp, &mut out).expect("GPU warp");
            let mut checked = 0;
            for (i, result) in out.iter_mut().enumerate() {
                let pos = Vec2::new((i % w) as f32, (i / w) as f32);
                let prior = field.offset(i % w, i / w);
                let cpu = warp.transform(&field, pos, prior);
                assert_eq!(result.offset, cpu, "{mode:?} at {i}");
                if result.offset == prior || result.pixel == RECHECK_PIXEL {
                    continue;
                }
                let at = (pos + cpu).clamp(Vec2::ZERO, field.max_position());
                assert_eq!(result.pixel, field.sample(&pixels, at), "{mode:?} at {i}");
                checked += 1;
            }
            assert!(checked > w * h / 2, "{mode:?} only checked {checked}");
            field.install(&pixels, [0, 0, w, h], &out, None);
        }
        // The move reaches valid image data beyond the small uploaded halo.
        let warp = Warp {
            mode: LiquifyMode::Push,
            center: Vec2::new(125., 65.),
            delta: Vec2::new(-80., 0.),
            inv_r2: 1.0 / 110f32.powi(2),
            strength: 1.,
            softness: 0.,
        };
        let mut patch = vec![Sample::default(); 21 * 21];
        deform(&field, &pixels, [115, 55, 136, 76], &warp, &mut patch).unwrap();
        assert_eq!(patch[10 * 21 + 10].pixel, RECHECK_PIXEL);
    }

    #[test]
    fn gpu_liquify_multistroke_commits_identical_maps_and_pixels() {
        use crate::document::gpu_pixels::compare;
        if shared().is_none() {
            return;
        }
        let (w, h) = (409u32, 371u32);
        let make = || {
            let mut doc = LiveDocument::new("multi", w, h, 0);
            for (i, v) in doc
                .selected_layer_mut()
                .unwrap()
                .pixels_mut()
                .iter_mut()
                .enumerate()
            {
                *v = (i as u32).wrapping_mul(0x35adce17);
            }
            doc.selection_mask = Some(Arc::new(
                (0..w * h).map(|i| 128 + (i % 128) as u8).collect(),
            ));
            doc
        };
        let mut cpu = make();
        let mut gpu = make();
        for (i, mode) in [
            LiquifyMode::Push,
            LiquifyMode::Expand,
            LiquifyMode::TwirlClockwise,
            LiquifyMode::Pinch,
            LiquifyMode::TwirlCounterclockwise,
            LiquifyMode::Restore,
        ]
        .into_iter()
        .enumerate()
        {
            for (doc, accelerated) in [(&mut cpu, false), (&mut gpu, true)] {
                let id = doc.selected_layer_id.clone();
                let x = 203.25 + i as f64 * 1.125;
                assert!(doc.begin_tile_undo(&id, 10));
                assert!(compare::run(accelerated, || doc.apply_liquify(
                    &id,
                    Dab {
                        mode,
                        previous: Point2::new(x - 18.2, 180.5),
                        center: Point2::new(x, 185.75),
                        radius: 240.,
                        strength: 0.7,
                        softness: 0.4,
                        mix: 0.,
                        has_symmetry: false,
                    }
                )));
                assert!(doc.commit_tile_undo(10));
            }
            let a = cpu.selected_layer().unwrap().pixels.as_slice();
            let b = gpu.selected_layer().unwrap().pixels.as_slice();
            assert_eq!(a.iter().zip(b).position(|(x, y)| x != y), None, "{mode:?}");
            let before = cpu.liquify.as_ref().unwrap();
            let after = gpu.liquify.as_ref().unwrap();
            for (left, right) in before.tiles.iter().zip(&after.tiles) {
                assert_eq!(
                    left.as_ref().map(|t| &t.offsets),
                    right.as_ref().map(|t| &t.offsets)
                );
            }
        }
    }
}
