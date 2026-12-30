//! Large live preview composites. The existing CPU tier cache remains the
//! source of truth. Reuse its background and upper tiers across active edits.
use super::super::damage::Region;
use super::{
    CanvasLayerBlendMode as Mode, LayerPixelSource, PreparedLayer, ThreeTierCompositeCache,
};
use misa_rin_creative::gpu_compute::{
    Compute, bytemuck, shared,
    wgpu::{self, Buffer},
};

pub(super) struct Stack {
    layers: Buffer,
    scratch: Option<Scratch>,
}

struct Scratch {
    params: Buffer,
    source: Buffer,
    dst: Buffer,
    staging: Buffer,
    bind: wgpu::BindGroup,
    pipeline: wgpu::ComputePipeline,
}

fn spec(layer: &PreparedLayer<'_>, opaque: bool) -> Option<u32> {
    match layer.blend_mode {
        Mode::Normal => (),
        Mode::Multiply
        | Mode::Darken
        | Mode::LinearBurn
        | Mode::Lighten
        | Mode::Screen
        | Mode::LinearDodge
        | Mode::Overlay
        | Mode::HardLight
        | Mode::LinearLight
        | Mode::PinLight
        | Mode::Difference
        | Mode::Exclusion
        | Mode::Subtract
            if opaque =>
        {
            ()
        }
        _ => return None,
    }
    Some(layer.opacity_u8 | ((layer.clipping_mask as u32) << 8) | ((layer.blend_mode as u32) << 16))
}

impl Stack {
    fn new(g: &Compute, cache: &ThreeTierCompositeCache, above: &[&[u32]]) -> Option<Self> {
        let n = cache.below_argb.len();
        let bytes = n as u64 * 4;
        let offset = bytes * (1 + above.len() as u64);
        if above.iter().any(|pixels| pixels.len() < n) {
            return None;
        }
        let layers = g.empty(offset + n as u64)?;
        g.write(&layers, bytemuck::cast_slice(&cache.below_argb))?;
        for (i, src) in above.iter().enumerate() {
            g.queue.write_buffer(
                &layers,
                bytes * (i + 1) as u64,
                bytemuck::cast_slice(&src[..n]),
            );
        }
        let mut clip = g.queue.write_buffer_with(
            &layers,
            offset,
            wgpu::BufferSize::new(layers.size() - offset)?,
        )?;
        clip[..n].copy_from_slice(&cache.below_clip_alpha);
        clip[n..].fill(0);
        drop(clip);
        Some(Self {
            layers,
            scratch: None,
        })
    }

    fn scratch(&mut self, g: &Compute, n: u64, straight: bool) -> Option<&Scratch> {
        let size = n * 4;
        let out_size = if straight { size * 2 } else { size };
        if self
            .scratch
            .as_ref()
            .is_none_or(|s| s.source.size() < size || s.dst.size() < out_size)
        {
            // Release the previous set before growing a large patch.
            self.scratch = None;
            let params = g.uniform(&[0; 64])?;
            let pipeline = g.pipeline(include_str!("stack.wgsl"), "compose")?;
            let source = g.empty(size)?;
            let dst = g.empty(out_size)?;
            let staging = g.readback(out_size)?;
            let bind = g.bind(&pipeline, &[&params, &self.layers, &source, &dst])?;
            self.scratch = Some(Scratch {
                params,
                source,
                dst,
                staging,
                bind,
                pipeline,
            });
        }
        self.scratch.as_ref()
    }
}

impl ThreeTierCompositeCache {
    pub(in crate::document) fn compose_gpu(
        &mut self,
        active: &PreparedLayer<'_>,
        tail: &[PreparedLayer<'_>],
        rect: Region,
        bgra: &mut [u8],
        rgba: &mut [u8],
    ) -> Option<()> {
        let (x0, y0, x1, y1) = rect;
        let width = x1.checked_sub(x0)?;
        let count = width.checked_mul(y1.checked_sub(y0)?)?;
        let canvas = self.width.checked_mul(self.height)?;
        let n = canvas as usize;
        // Avoid a submission for small brush damage and plain source-over on
        // an opaque background (the dedicated CPU kernel already vectorizes).
        if count < 256 * 1024
            || tail.len() > 7
            || (tail.is_empty()
                && self.above_argb.is_none()
                && self.below_opaque
                && active.blend_mode == Mode::Normal
                && active.opacity_u8 == 255
                && !active.clipping_mask)
        {
            return None;
        }
        let (source, brush_rows) = match active.source {
            LayerPixelSource::Direct(source) => (source, None),
            LayerPixelSource::Rows { pixels, rows } => (pixels, Some(rows)),
            _ => return None,
        };
        if source.len() < n {
            return None;
        }
        let mut params = [0u32; 16];
        params[8] = spec(active, self.below_opaque)?;
        let mut above = Vec::new();
        if let Some(upper) = self.above_argb.as_deref() {
            params[9] = 255;
            above.push(upper);
        } else {
            for (i, layer) in tail.iter().enumerate() {
                params[9 + i] = spec(layer, self.below_opaque)?;
                let LayerPixelSource::Direct(pixels) = layer.source else {
                    return None;
                };
                above.push(pixels);
            }
        }
        let straight = !rgba.is_empty();
        let levels = above.len() as u32 + 1;
        // Keep background + scratch + staging below 256 MiB per document.
        // Process wide images in bands, avoiding an extra 4K-sized host copy.
        let fixed = u64::from(canvas) * (4 * u64::from(levels) + 1);
        let budget = (256u64 * 1024 * 1024).checked_sub(fixed)?;
        let per_row = u64::from(width) * if straight { 20 } else { 12 };
        let rows = (budget / per_row).min(u64::from(y1 - y0)) as u32;
        if rows * width < 256 * 1024 {
            return None;
        }
        params[..8].copy_from_slice(&[0, self.width, width, 0, canvas, levels, straight as u32, 0]);
        let g = shared()?;
        if g.limits.max_storage_buffers_per_shader_stage < 3 {
            return None;
        }
        if self.gpu.is_none() {
            self.gpu = Some(Stack::new(g, self, &above)?);
        }
        let scratch = self
            .gpu
            .as_mut()?
            .scratch(g, u64::from(rows * width), straight)?;
        let stride = self.width as usize;
        let row = width as usize;
        for y in (y0..y1).step_by(rows as usize) {
            let start = (y * self.width + x0) as usize;
            let count = width * rows.min(y1 - y);
            let bytes = u64::from(count) * 4;
            let groups = count.div_ceil(128);
            params[0] = start as u32;
            params[3] = count;
            if row == stride && brush_rows.is_none() {
                g.write(
                    &scratch.source,
                    bytemuck::cast_slice(&source[start..start + count as usize]),
                )?;
            } else {
                let mut upload =
                    g.queue
                        .write_buffer_with(&scratch.source, 0, wgpu::BufferSize::new(bytes)?)?;
                for (i, dst) in upload.chunks_exact_mut(row * 4).enumerate() {
                    // During copy-on-write strokes an empty row still refers to
                    // the pre-stroke snapshot. Upload the current pixels only.
                    let j = start + i * stride;
                    let pixels = match brush_rows.and_then(|rows| rows.get(y as usize + i)) {
                        Some(changed) if !changed.is_empty() => {
                            changed.get(x0 as usize..x1 as usize)?
                        }
                        _ => &source[j..j + row],
                    };
                    dst.copy_from_slice(bytemuck::cast_slice(pixels));
                }
            }
            g.write(&scratch.params, bytemuck::cast_slice(&params))?;
            let mut encoder = g.encoder();
            g.dispatch(
                &mut encoder,
                &scratch.pipeline,
                &scratch.bind,
                [groups.min(65535), groups.div_ceil(65535), 1],
            )?;
            let read_size = if straight { bytes * 2 } else { bytes };
            encoder.copy_buffer_to_buffer(&scratch.dst, 0, &scratch.staging, 0, read_size);
            g.submit_read(encoder, &scratch.staging, |data| {
                let (b, r) = data[..read_size as usize].split_at(bytes as usize);
                let copy = |out: &mut [u8], src: &[u8]| {
                    if row == stride {
                        out[start * 4..start * 4 + src.len()].copy_from_slice(src);
                    } else {
                        for (i, src) in src.chunks_exact(row * 4).enumerate() {
                            let j = (start + i * stride) * 4;
                            out[j..j + row * 4].copy_from_slice(src);
                        }
                    }
                };
                copy(bgra, b);
                if straight {
                    copy(rgba, r);
                }
            })?;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{composite_layers_step, write_rgba_and_bgra_premul};
    use super::*;

    fn random_pixels(n: usize, mut seed: u32) -> Vec<u32> {
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed
            })
            .collect()
    }

    fn layer(pixels: &[u32], mode: Mode, opacity: u32, clip: bool) -> PreparedLayer<'_> {
        PreparedLayer {
            opacity_u8: opacity,
            clipping_mask: clip,
            blend_mode: mode,
            source: LayerPixelSource::Direct(pixels),
        }
    }

    #[test]
    fn gpu_composite_matches_cpu_including_clip_and_partial_rows() {
        if !shared().is_some_and(|g| g.limits.max_storage_buffers_per_shader_stage >= 3) {
            return;
        }
        let (w, h) = (525u32, 519u32);
        let n = (w * h) as usize;
        let src = random_pixels(n, 179);
        let upper = random_pixels(n, 64);
        let mut cache = ThreeTierCompositeCache {
            width: w,
            height: h,
            below_argb: random_pixels(n, 279),
            below_clip_alpha: (0..n).map(|v| (v * 83) as u8).collect(),
            ..Default::default()
        };
        let mut bgra = vec![51; n * 4];
        let mut rgba = vec![42; n * 4];
        let patch = (6, 2, 522, 516);
        let check = |c: &ThreeTierCompositeCache,
                     layers: &[PreparedLayer<'_>],
                     bgra: &[u8],
                     rgba: &[u8]| {
            let (x0, y0, x1, y1) = patch;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) as usize;
                    let color = composite_layers_step(
                        layers,
                        x as i32,
                        y as i32,
                        i,
                        c.below_argb[i],
                        c.below_clip_alpha[i],
                    )
                    .0;
                    let (mut b, mut r) = ([0; 4], [0; 4]);
                    write_rgba_and_bgra_premul(&mut r, &mut b, color);
                    assert_eq!(
                        bgra[i * 4..i * 4 + 4],
                        b,
                        "{x} {y} {:?}",
                        layers[0].blend_mode
                    );
                    assert_eq!(
                        rgba[i * 4..i * 4 + 4],
                        r,
                        "{x} {y} {:?}",
                        layers[0].blend_mode
                    );
                }
            }
            assert_eq!(bgra[0], 51);
            assert_eq!(rgba[n * 4 - 1], 42);
        };
        let layers = [
            layer(&src, Mode::Normal, 171, true),
            layer(&upper, Mode::Normal, 255, false),
        ];
        cache.above_argb = Some(upper.clone());
        cache
            .compose_gpu(&layers[0], &[], patch, &mut bgra, &mut rgba)
            .expect("GPU normal");
        check(&cache, &layers, &bgra, &rgba);
        assert!(
            cache
                .compose_gpu(
                    &layer(&src, Mode::Multiply, 255, false),
                    &[],
                    patch,
                    &mut bgra,
                    &mut rgba
                )
                .is_none()
        );
        let mut brush_rows = vec![Vec::new(); h as usize];
        brush_rows[2] = vec![0xfd19aa41; w as usize];
        brush_rows[500] = vec![0x75220172; w as usize];
        let brush = [
            PreparedLayer {
                source: LayerPixelSource::Rows {
                    pixels: &src,
                    rows: &brush_rows,
                },
                ..layer(&src, Mode::Normal, 124, false)
            },
            layer(&upper, Mode::Normal, 255, false),
        ];
        cache
            .compose_gpu(&brush[0], &[], patch, &mut bgra, &mut rgba)
            .expect("GPU brush");
        check(&cache, &brush, &bgra, &rgba);
        cache.above_argb = None;
        cache.gpu = None;
        cache.below_opaque = true;
        cache.below_argb.iter_mut().for_each(|p| *p |= 0xff000000);
        for mode in Mode::ALL {
            let layers = [
                layer(&src, mode, 169, false),
                layer(&upper, Mode::Screen, 115, true),
            ];
            if spec(&layers[0], true).is_none() {
                continue;
            }
            cache
                .compose_gpu(&layers[0], &layers[1..], patch, &mut bgra, &mut rgba)
                .expect("GPU blend");
            check(&cache, &layers, &bgra, &rgba);
        }
        assert!(
            cache
                .compose_gpu(&layers[0], &[], (1, 1, 2, 2), &mut bgra, &mut rgba)
                .is_none()
        );
    }
}

#[cfg(test)]
#[test]
fn gpu_composite_reuses_only_current_background_in_live_document() {
    use crate::document::{BlendMode, LiveDocument};
    use std::sync::Arc;
    if !shared().is_some_and(|g| g.limits.max_storage_buffers_per_shader_stage >= 3) {
        return;
    }
    let mut doc = LiveDocument::blank_document("layers", 768, 768, 0xffeeeeee, "en");
    doc.layers[1].blend_mode = BlendMode::Multiply;
    Arc::make_mut(&mut doc.layers[1].pixels).fill(0x7f274681);
    for (opacity, background) in [(0.25, 0xffeeeeee), (0.8, 0xffeeeeee), (0.8, 0xffef9f53)] {
        doc.layers[1].opacity = opacity;
        if doc.layers[0].pixels[0] != background {
            Arc::make_mut(&mut doc.layers[0].pixels).fill(background);
            doc.mark_changed(false);
        } else {
            doc.mark_active_layer_changed(false);
        }
        doc.ensure_display_cache();
        assert!(
            doc.tier_cache
                .gpu
                .as_ref()
                .and_then(|gpu| gpu.scratch.as_ref())
                .is_some()
        );
        assert!(doc.composite_cache_rgba.is_empty());
        let pixel = doc.sample_composite_argb(0, 0).unwrap();
        assert!(
            doc.composite_cache_bgra_premul
                .chunks_exact(4)
                .all(|p| p == pixel.to_le_bytes())
        );
    }
    doc.layers[1].blend_mode = BlendMode::SoftLight;
    doc.mark_changed(false);
    doc.ensure_display_cache();
    assert!(doc.tier_cache.gpu.is_none());
}
